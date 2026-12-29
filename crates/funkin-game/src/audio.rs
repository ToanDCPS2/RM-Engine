//! Audio output with a sample-accurate song clock.
//!
//! Songs are decoded to PCM up front (OGG Vorbis via `lewton`) and mixed in
//! the cpal callback. The callback publishes how many frames it has rendered
//! and when, plus the device's reported output latency. From that, the game
//! thread computes the song position for any `Instant`, which is far more
//! precise than polling a player's position (what `FlxSound.time` does).

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// Decoded audio: interleaved stereo `f32` at `rate` Hz.
#[derive(Clone)]
pub struct Pcm {
    pub samples: Vec<f32>,
    pub rate: u32,
}

/// The Vorbis pages of an Ogg file that starts with something else (a video
/// saved as a sound), or `None` when it's plain sound.
fn vorbis_only(b: &[u8]) -> Option<Vec<u8>> {
    // (start, header, end, serial number)
    let page = |at: usize| {
        let h = b.get(at..at + 27).filter(|h| h.starts_with(b"OggS"))?;
        let sizes = b.get(at + 27..at + 27 + h[26] as usize)?;
        let body = at + 27 + sizes.len();
        let end = body + sizes.iter().map(|&s| s as usize).sum::<usize>();
        (end <= b.len()).then(|| (body, end, [h[14], h[15], h[16], h[17]]))
    };
    let vorbis = |body: usize| b[body..].starts_with(b"\x01vorbis");
    if page(0).is_none_or(|p| vorbis(p.0)) {
        return None;
    }
    let (mut at, mut serial, mut out) = (0, None, Vec::new());
    while let Some((body, end, id)) = page(at) {
        if serial.is_none() && vorbis(body) {
            serial = Some(id);
        }
        if serial == Some(id) {
            out.extend_from_slice(&b[at..end]);
        }
        at = end;
    }
    serial.map(|_| out)
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }
    pub fn duration_ms(&self) -> f64 {
        self.frames() as f64 / self.rate as f64 * 1000.0
    }

    /// Decode an OGG Vorbis or MP3 file.
    pub fn load_ogg(path: &Path) -> Result<Self, String> {
        let bytes = funkin_core::vfs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_ogg_bytes(bytes).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Decode MP3 bytes, without the silence the format puts round a track.
    fn from_mp3_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        use symphonia::core::{audio::SampleBuffer, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
        let err = |e: symphonia::core::errors::Error| format!("MP3: {e}");
        let stream = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
        let options = FormatOptions { enable_gapless: true, ..Default::default() };
        let mut format = symphonia::default::get_probe().format(Hint::new().with_extension("mp3"), stream, &options, &MetadataOptions::default()).map_err(err)?.format;
        let track = format.default_track().ok_or("MP3: no sound in it")?;
        let (id, rate) = (track.id, track.codec_params.sample_rate.unwrap_or(44100));
        let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &Default::default()).map_err(err)?;
        let mut samples = Vec::new();
        // (The end of the file shows as an error too.)
        while let Ok(packet) = format.next_packet() {
            if packet.track_id() != id {
                continue;
            }
            // A damaged frame is a moment of silence, so the rest stays in time.
            let Ok(buf) = dec.decode(&packet) else {
                samples.resize(samples.len() + packet.dur as usize * 2, 0.0);
                continue;
            };
            let spec = *buf.spec();
            let mut sb = SampleBuffer::<f32>::new(buf.capacity() as u64, spec);
            sb.copy_interleaved_ref(buf);
            for frame in sb.samples().chunks(spec.channels.count().max(1)) {
                samples.extend([frame[0], frame[frame.len().min(2) - 1]]);
            }
        }
        if samples.is_empty() {
            return Err("MP3: no sound in it".into());
        }
        Ok(Self { samples, rate })
    }

    /// Decode OGG Vorbis (or MP3) bytes (a chart file's audio).
    pub fn from_ogg_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.starts_with(b"ID3") || matches!(bytes[..], [0xff, b, ..] if b & 0xe6 == 0xe2) {
            return Self::from_mp3_bytes(bytes);
        }
        let bytes = vorbis_only(&bytes).unwrap_or(bytes);
        let mut reader = lewton::inside_ogg::OggStreamReader::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let rate = reader.ident_hdr.audio_sample_rate;
        let channels = reader.ident_hdr.audio_channels as usize;
        let mut samples = Vec::new();
        while let Some(packet) = reader.read_dec_packet_itl().map_err(|e| e.to_string())? {
            for frame in packet.chunks(channels.max(1)) {
                let l = frame[0] as f32 / 32768.0;
                let r = if channels > 1 { frame[1] as f32 / 32768.0 } else { l };
                samples.push(l);
                samples.push(r);
            }
        }
        Ok(Self { samples, rate })
    }
}

/// A track in the song mix with a live-adjustable volume.
pub struct Track {
    pub pcm: Pcm,
    volume: AtomicU32,
    /// Silent whatever its volume (`song.player_voice` / `song.opponent_voice` off).
    muted: AtomicBool,
}

impl Track {
    pub fn new(pcm: Pcm) -> Arc<Self> {
        Arc::new(Self {
            pcm,
            volume: AtomicU32::new(1.0f32.to_bits()),
            muted: AtomicBool::new(false),
        })
    }
    pub fn set_muted(&self, m: bool) {
        self.muted.store(m, Ordering::Relaxed);
    }
    /// What the mixer plays it at.
    fn gain(&self) -> f32 {
        if self.muted.load(Ordering::Relaxed) { 0.0 } else { self.volume() }
    }
    pub fn set_volume(&self, v: f32) {
        self.volume.store(v.to_bits(), Ordering::Relaxed);
    }
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }
}

enum Command {
    Play {
        tracks: Vec<Arc<Track>>,
        start_ms: f64,
        looped: Option<(f64, f64)>,
    },
    Stop,
    Sfx(Arc<Pcm>, f32, u64),
    /// A sound effect starting `f64` source frames in.
    SfxAt(Arc<Pcm>, f32, u64, f64),
    StopSfx(u64),
    SfxVolume(u64, f32),
    /// Hold (or continue) one sound effect where it is.
    SfxPaused(u64, bool),
    /// Freeze (or continue) the song tracks; sound effects and the overlay keep playing.
    Pause(bool),
    /// A second looping track over everything (the pause menu's music).
    Overlay(Option<(Arc<Track>, f64)>),
}

/// Clock state published by the audio thread.
struct Clock {
    /// Song position (device frames) at the start of the last callback. May be negative (pre-roll).
    frame: AtomicI64,
    /// When the last callback ran, in ns since `epoch()`.
    callback_ns: AtomicU64,
    /// Callback → DAC latency in ns.
    latency_ns: AtomicU64,
    playing: AtomicBool,
    paused: AtomicBool,
    /// Master gain (f32 bits).
    master: AtomicU32,
    /// Everything stands still and silent (the window lost focus: flixel's
    /// `autoPause` pauses every sound, the pause music included).
    frozen: AtomicBool,
    /// Song playback rate (f32 bits): flixel's `music.pitch`, speed and pitch together.
    pitch: AtomicU32,
    /// How many `Play` commands the audio thread has applied; `frame` belongs
    /// to the latest once this matches [`Audio::play`]'s return value.
    generation: AtomicU64,
}

/// Stops sound effects from wherever it is kept (see [`Audio::sfx_handle`]).
#[derive(Clone)]
pub struct SfxHandle(Sender<Command>);

impl SfxHandle {
    pub fn stop(&self, id: u64) {
        let _ = self.0.send(Command::StopSfx(id));
    }
}

/// Ids for [`Audio::play_sfx_tracked`].
static NEXT_SFX: AtomicU64 = AtomicU64::new(1);

fn epoch() -> Instant {
    static E: OnceLock<Instant> = OnceLock::new();
    *E.get_or_init(Instant::now)
}

pub struct Audio {
    /// None: [`Audio::detached`], whose clock is set by hand.
    output: Option<Sender<Output>>,
    tx: Sender<Command>,
    clock: Arc<Clock>,
    rate: u32,
    /// `Play` commands sent so far.
    plays: AtomicU64,
}

/// What the thread that owns the sound output waits for.
enum Output {
    /// This output (counted from 0) is gone; `None` is whichever one plays now.
    Lost(Option<u32>),
    End,
}

struct Mixer {
    rx: Receiver<Command>,
    clock: Arc<Clock>,
    /// The frames the song is counted in: the first output's, whatever plays it now.
    rate: u32,
    /// The current output's.
    out_rate: u32,
    channels: usize,
    tracks: Vec<Arc<Track>>,
    frame: i64,
    /// The part of a frame the song has advanced past `frame` (pitch != 1).
    frac: f64,
    /// Loop region `[start, end)` in ms; the clock keeps counting through it.
    looped: Option<(f64, f64)>,
    /// (sound, position, volume, id, paused)
    sfx: Vec<(Arc<Pcm>, f64, f32, u64, bool)>,
    paused: bool,
    overlay: Option<(Arc<Track>, f64)>,
    generation: u64,
}

impl Mixer {
    fn fill(&mut self, out: &mut [f32], info: &cpal::OutputCallbackInfo) {
        let now = Instant::now();
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                Command::Play { tracks, start_ms, looped } => {
                    self.tracks = tracks;
                    self.looped = looped.filter(|(a, b)| b > a);
                    self.frame = (start_ms / 1000.0 * self.rate as f64).round() as i64;
                    self.frac = 0.0;
                    self.generation += 1;
                    self.clock.playing.store(true, Ordering::Release);
                }
                Command::Stop => {
                    self.tracks.clear();
                    self.clock.playing.store(false, Ordering::Release);
                }
                Command::Sfx(pcm, vol, id) => self.sfx.push((pcm, 0.0, vol, id, false)),
                Command::SfxAt(pcm, vol, id, at) => self.sfx.push((pcm, at, vol, id, false)),
                Command::StopSfx(id) => self.sfx.retain(|s| s.3 != id),
                Command::SfxVolume(id, v) => {
                    for s in self.sfx.iter_mut().filter(|s| s.3 == id) {
                        s.2 = v;
                    }
                }
                Command::SfxPaused(id, p) => {
                    for s in self.sfx.iter_mut().filter(|s| s.3 == id) {
                        s.4 = p;
                    }
                }
                Command::Pause(p) => {
                    self.paused = p;
                    self.clock.paused.store(p, Ordering::Release);
                }
                Command::Overlay(t) => self.overlay = t,
            }
        }
        let ts = info.timestamp();
        let latency = ts.playback.saturating_duration_since(ts.callback);
        self.clock
            .latency_ns
            .store(latency.as_nanos() as u64, Ordering::Relaxed);
        self.clock.frame.store(self.frame, Ordering::Relaxed);
        self.clock.callback_ns.store(
            now.duration_since(epoch()).as_nanos() as u64,
            Ordering::Release,
        );
        self.clock.generation.store(self.generation, Ordering::Release);

        let ch = self.channels.max(1);
        let rate = self.rate as f64;
        let out_rate = self.out_rate as f64;
        let master = f32::from_bits(self.clock.master.load(Ordering::Relaxed));
        let paused = self.paused;
        let pitch = f32::from_bits(self.clock.pitch.load(Ordering::Relaxed)).max(0.0) as f64;
        if self.clock.frozen.load(Ordering::Relaxed) {
            out.iter_mut().for_each(|s| *s = 0.0);
            return;
        }
        for frame in out.chunks_mut(ch) {
            let (mut l, mut r) = (0.0f32, 0.0f32);
            if self.frame >= 0 && !paused {
                let mut ms = (self.frame as f64 + self.frac) / rate * 1000.0;
                if let Some((a, b)) = self.looped {
                    if ms >= b {
                        ms = a + (ms - a).rem_euclid(b - a);
                    }
                }
                for t in &self.tracks {
                    let src = ms / 1000.0 * t.pcm.rate as f64;
                    let (sl, sr) = sample(&t.pcm, src);
                    let v = t.gain();
                    l += sl * v;
                    r += sr * v;
                }
            }
            for (pcm, pos, vol, _, held) in &mut self.sfx {
                if *held {
                    continue;
                }
                let (sl, sr) = sample(pcm, *pos);
                l += sl * *vol;
                r += sr * *vol;
                *pos += pcm.rate as f64 / out_rate;
            }
            if let Some((t, pos)) = &mut self.overlay {
                if *pos as usize >= t.pcm.frames() {
                    *pos = 0.0;
                }
                let (sl, sr) = sample(&t.pcm, *pos);
                let v = t.gain();
                l += sl * v;
                r += sr * v;
                *pos += t.pcm.rate as f64 / out_rate;
            }
            if !self.tracks.is_empty() && !paused {
                self.frac += pitch * rate / out_rate;
                let whole = self.frac.floor();
                self.frame += whole as i64;
                self.frac -= whole;
            }
            frame[0] = (l * master).clamp(-1.0, 1.0);
            if ch > 1 {
                frame[1] = (r * master).clamp(-1.0, 1.0);
                for s in &mut frame[2..] {
                    *s = 0.0;
                }
            }
        }
        self.sfx
            .retain(|(pcm, pos, _, _, _)| (*pos as usize) < pcm.frames());
    }
}

/// Linear-interpolated stereo sample at fractional source frame `pos`.
#[inline]
fn sample(pcm: &Pcm, pos: f64) -> (f32, f32) {
    let i = pos as usize;
    let n = pcm.frames();
    if i + 1 >= n {
        return if i < n {
            (pcm.samples[i * 2], pcm.samples[i * 2 + 1])
        } else {
            (0.0, 0.0)
        };
    }
    let t = (pos - i as f64) as f32;
    let s = &pcm.samples[i * 2..i * 2 + 4];
    (s[0] + (s[2] - s[0]) * t, s[1] + (s[3] - s[1]) * t)
}

/// Play the mixer on the system's default output; `n` tells its errors from
/// those of the outputs before it.
fn open_output(mixer: &Arc<Mutex<Mixer>>, lost: &Sender<Output>, n: u32) -> Result<cpal::Stream, String> {
    let device = cpal::default_host().default_output_device().ok_or("no audio output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    {
        let mut m = mixer.lock().unwrap_or_else(|e| e.into_inner());
        m.out_rate = supported.sample_rate();
        m.channels = supported.channels() as usize;
        if m.rate == 0 {
            m.rate = m.out_rate;
        }
    }
    let (mixer, lost) = (mixer.clone(), lost.clone());
    let stream = device
        .build_output_stream::<f32, _, _>(
            supported.into(),
            move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                mixer.lock().unwrap_or_else(|e| e.into_inner()).fill(data, info)
            },
            move |e| {
                if matches!(e.kind(), cpal::ErrorKind::StreamInvalidated | cpal::ErrorKind::DeviceNotAvailable) {
                    let _ = lost.send(Output::Lost(Some(n)));
                } else {
                    log::error!("audio stream error: {e}");
                }
            },
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

impl Drop for Audio {
    fn drop(&mut self) {
        if let Some(o) = &self.output {
            let _ = o.send(Output::End);
        }
    }
}

impl Audio {
    /// Open the sound output again, as when the system changes it (dev step `losesound`).
    pub fn reopen(&self) {
        if let Some(o) = &self.output {
            let _ = o.send(Output::Lost(None));
        }
    }

    pub fn new() -> Result<Self, String> {
        let (tx, rx) = channel();
        let clock = Arc::new(Clock {
            frame: AtomicI64::new(0),
            callback_ns: AtomicU64::new(0),
            latency_ns: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            master: AtomicU32::new(1.0f32.to_bits()),
            frozen: AtomicBool::new(false),
            pitch: AtomicU32::new(1.0f32.to_bits()),
            generation: AtomicU64::new(0),
        });
        let _ = epoch();
        let mixer = Arc::new(Mutex::new(Mixer {
            rx,
            clock: clock.clone(),
            rate: 0,
            out_rate: 0,
            channels: 0,
            tracks: Vec::new(),
            frame: 0,
            frac: 0.0,
            looped: None,
            sfx: Vec::new(),
            paused: false,
            overlay: None,
            generation: 0,
        }));
        let (output, lost) = channel();
        let mut stream = Some(open_output(&mixer, &output, 0)?);
        let rate = mixer.lock().unwrap().rate;
        let again = output.clone();
        std::thread::spawn(move || {
            let mut n = 0;
            while let Ok(Output::Lost(which)) = lost.recv() {
                if which.is_some_and(|w| w != n) {
                    continue;
                }
                stream = None;
                n += 1;
                // Headphones pulled out, another device chosen: go on with
                // the current default, waiting for one if there is none.
                while stream.is_none() {
                    match open_output(&mixer, &again, n) {
                        Ok(s) => stream = Some(s),
                        Err(e) => {
                            log::debug!("no sound output yet: {e}");
                            if let Ok(Output::End) | Err(RecvTimeoutError::Disconnected) = lost.recv_timeout(Duration::from_millis(500)) {
                                return;
                            }
                        }
                    }
                }
                log::info!("sound output changed; playing on the new one");
            }
        });
        Ok(Self {
            output: Some(output),
            tx,
            clock,
            rate,
            plays: AtomicU64::new(0),
        })
    }

    /// Silent, with a clock moved by [`Audio::set_time`]: a song that runs by
    /// itself beside the music playing (the options menu's live preview).
    pub fn detached() -> Self {
        Self {
            output: None,
            tx: channel().0,
            clock: Arc::new(Clock {
                frame: AtomicI64::new(0),
                callback_ns: AtomicU64::new(0),
                latency_ns: AtomicU64::new(0),
                playing: AtomicBool::new(false),
                paused: AtomicBool::new(false),
                master: AtomicU32::new(0),
                frozen: AtomicBool::new(false),
                pitch: AtomicU32::new(1.0f32.to_bits()),
                generation: AtomicU64::new(u64::MAX),
            }),
            rate: 1_000_000,
            plays: AtomicU64::new(0),
        }
    }

    /// Put a detached clock at `ms`.
    pub fn set_time(&self, ms: f64) {
        self.clock.frame.store((ms * 1000.0) as i64, Ordering::Relaxed);
    }

    /// Start a song so that song time `start_ms` (negative = pre-roll silence) is
    /// at the head of the next buffer.
    /// Returns an id for [`Audio::started`].
    pub fn play(&self, tracks: Vec<Arc<Track>>, start_ms: f64) -> u64 {
        self.set_pitch(1.0);
        let _ = self.tx.send(Command::Play { tracks, start_ms, looped: None });
        self.plays.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Whether the audio thread has switched to the song [`Audio::play`]
    /// returned `id` for. Until then the clock still shows whatever played
    /// before (the menu music's position).
    pub fn started(&self, id: u64) -> bool {
        self.clock.generation.load(Ordering::Acquire) >= id
    }

    /// Start looping music: plays from `start_ms`, wrapping `[loop_start, loop_end)`.
    /// The clock (`song_time_at`) keeps increasing across loops.
    pub fn play_looped(&self, tracks: Vec<Arc<Track>>, start_ms: f64, loop_start: f64, loop_end: f64) -> u64 {
        self.set_pitch(1.0);
        let _ = self.tx.send(Command::Play { tracks, start_ms, looped: Some((loop_start, loop_end)) });
        self.plays.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Command::Stop);
    }

    /// Freeze or continue the song (the clock stops with it).
    pub fn set_paused(&self, paused: bool) {
        // Publish immediately so the clock stops extrapolating this frame.
        self.clock.paused.store(paused, Ordering::Release);
        let _ = self.tx.send(Command::Pause(paused));
    }

    pub fn paused(&self) -> bool {
        self.clock.paused.load(Ordering::Acquire)
    }

    /// Loop `track` (from source frame `start`) over everything else; None stops it.
    pub fn set_overlay(&self, track: Option<(Arc<Track>, f64)>) {
        let _ = self.tx.send(Command::Overlay(track));
    }

    /// The song's playback rate (`FlxG.sound.music.pitch`).
    pub fn set_pitch(&self, pitch: f32) {
        self.clock.pitch.store(pitch.to_bits(), Ordering::Relaxed);
    }

    /// Hold every sound where it is, silent, until unfrozen.
    pub fn set_frozen(&self, frozen: bool) {
        self.clock.frozen.store(frozen, Ordering::Relaxed);
    }

    /// Master volume for everything (0..1, already curved).
    pub fn set_master(&self, gain: f32) {
        self.clock.master.store(gain.to_bits(), Ordering::Relaxed);
    }

    pub fn play_sfx(&self, pcm: Arc<Pcm>, volume: f32) {
        self.play_sfx_tracked(pcm, volume);
    }

    /// A sound effect that can be stopped early with [`Audio::stop_sfx`].
    pub fn play_sfx_tracked(&self, pcm: Arc<Pcm>, volume: f32) -> u64 {
        let id = NEXT_SFX.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(Command::Sfx(pcm, volume, id));
        id
    }

    /// [`Audio::play_sfx_tracked`] from `start_secs` into the sound.
    pub fn play_sfx_from(&self, pcm: Arc<Pcm>, volume: f32, start_secs: f64) -> u64 {
        let id = NEXT_SFX.fetch_add(1, Ordering::Relaxed);
        let at = (start_secs.max(0.0) * pcm.rate as f64).floor();
        let _ = self.tx.send(Command::SfxAt(pcm, volume, id, at));
        id
    }

    /// Change a playing sound effect's volume.
    pub fn set_sfx_volume(&self, id: u64, volume: f32) {
        let _ = self.tx.send(Command::SfxVolume(id, volume));
    }

    pub fn stop_sfx(&self, id: u64) {
        let _ = self.tx.send(Command::StopSfx(id));
    }

    /// Hold a sound effect where it is (`true`) or let it go on.
    pub fn set_sfx_paused(&self, id: u64, paused: bool) {
        let _ = self.tx.send(Command::SfxPaused(id, paused));
    }

    /// A handle that can stop sound effects later, without the `Audio` (on drop).
    pub fn sfx_handle(&self) -> SfxHandle {
        SfxHandle(self.tx.clone())
    }

    /// The song position (ms) that is audible at `at`.
    pub fn song_time_at(&self, at: Instant) -> f64 {
        let cb_ns = self.clock.callback_ns.load(Ordering::Acquire);
        let frame = self.clock.frame.load(Ordering::Relaxed);
        let latency_ms = self.clock.latency_ns.load(Ordering::Relaxed) as f64 / 1e6;
        let base_ms = frame as f64 / self.rate as f64 * 1000.0;
        if self.output.is_none() {
            return base_ms;
        }
        let at_ns = at.saturating_duration_since(epoch()).as_nanos() as f64;
        // Never extrapolate further than ~100ms past the last callback (e.g. a stalled device).
        let since_ms = if self.clock.paused.load(Ordering::Acquire) {
            0.0
        } else {
            ((at_ns - cb_ns as f64) / 1e6).clamp(-100.0, 100.0)
        };
        let pitch = f32::from_bits(self.clock.pitch.load(Ordering::Relaxed)) as f64;
        base_ms + (since_ms - latency_ms) * pitch
    }
}

#[cfg(test)]
mod ogg_tests {
    use super::*;

    fn page(serial: u8, body: &[u8]) -> Vec<u8> {
        let mut p = b"OggS".to_vec();
        p.extend([0; 10]);
        p.extend([serial, 0, 0, 0]);
        p.extend([0; 8]);
        p.extend([1, body.len() as u8]);
        p.extend(body);
        p
    }

    /// A video saved as `.ogg`: only its sound is kept.
    #[test]
    fn a_videos_sound() {
        let (v, a, v2, a2) = (page(1, b"\x80theora"), page(2, b"\x01vorbis"), page(1, b"frame"), page(2, b"sound"));
        assert_eq!(vorbis_only(&[v, a.clone(), v2, a2.clone()].concat()), Some([a.clone(), a2].concat()));
        assert_eq!(vorbis_only(&a), None);
        assert_eq!(vorbis_only(b"nothing"), None);
    }

    /// Decode `$RM_OGG` (a look at a real file).
    #[test]
    #[ignore]
    fn decode_one() {
        let p = Pcm::load_ogg(Path::new(&std::env::var("RM_OGG").unwrap())).unwrap();
        println!("{} samples, loudest {}", p.samples.len(), p.samples.iter().fold(0.0f32, |m, s| m.max((*s).into())));
    }
}
