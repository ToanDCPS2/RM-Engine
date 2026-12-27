//! The glass editors' own UI sounds: soft, glassy clicks and chimes, made
//! here from sine partials (no sound files), in the spirit of a desktop UI.

use std::sync::{Arc, OnceLock};

use crate::audio::{Audio, Pcm};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiSound {
    /// A button, switch, tab or list pick.
    Click,
    /// A window opens.
    Open,
    /// A window closes.
    Close,
    /// Something went wrong.
    Ding,
    /// Saved, or another good result.
    Notify,
}

const RATE: u32 = 44_100;

/// A bell-like tone: a sine with a few inharmonic partials, a 2 ms attack and
/// an exponential decay, mixed into `buf` (mono) from `at` seconds.
fn bell(buf: &mut [f32], at: f32, freq: f32, amp: f32, decay: f32) {
    let start = (at * RATE as f32) as usize;
    let partials = [(1.0, 1.0), (2.76, 0.22), (5.40, 0.07), (8.93, 0.025)];
    for (i, s) in buf.iter_mut().enumerate().skip(start) {
        let t = (i - start) as f32 / RATE as f32;
        let env = (t / 0.002).min(1.0) * (-t / decay).exp();
        if env < 1e-4 && t > 0.01 {
            break;
        }
        let mut v = 0.0;
        for (k, (m, a)) in partials.iter().enumerate() {
            // Higher partials fade faster, like glass.
            let pe = (-t / (decay / (1.0 + k as f32 * 1.5))).exp();
            v += (std::f32::consts::TAU * freq * m * t).sin() * a * pe;
        }
        *s += v * env * amp;
    }
}

/// A short glassy tick.
fn tick(buf: &mut [f32]) {
    let mut seed = 0x1234_5678u32;
    let mut lp = 0.0f32;
    for (i, s) in buf.iter_mut().enumerate() {
        let t = i as f32 / RATE as f32;
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let n = (seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
        lp += (n - lp) * 0.35;
        let env = (t / 0.0008).min(1.0) * (-t / 0.007).exp();
        *s += ((std::f32::consts::TAU * 2100.0 * t).sin() * 0.55 + (std::f32::consts::TAU * 4300.0 * t).sin() * 0.18 + lp * 0.25) * env * 0.45;
    }
}

fn render(kind: UiSound) -> Pcm {
    let secs = match kind {
        UiSound::Click => 0.06,
        UiSound::Open | UiSound::Close => 0.5,
        UiSound::Ding => 1.4,
        UiSound::Notify => 0.9,
    };
    let mut m = vec![0.0f32; (secs * RATE as f32) as usize];
    match kind {
        UiSound::Click => tick(&mut m),
        // E6 then B6, rising.
        UiSound::Open => {
            bell(&mut m, 0.0, 1318.5, 0.16, 0.10);
            bell(&mut m, 0.055, 1975.5, 0.13, 0.13);
        }
        // B6 then E6, falling and softer.
        UiSound::Close => {
            bell(&mut m, 0.0, 1975.5, 0.10, 0.08);
            bell(&mut m, 0.05, 1318.5, 0.10, 0.10);
        }
        // A rounder warning bell: C6 with a soft fifth.
        UiSound::Ding => {
            bell(&mut m, 0.0, 1046.5, 0.26, 0.38);
            bell(&mut m, 0.0, 1568.0, 0.07, 0.25);
        }
        // C6 E6 G6, a bright arpeggio.
        UiSound::Notify => {
            bell(&mut m, 0.0, 1046.5, 0.15, 0.22);
            bell(&mut m, 0.07, 1318.5, 0.14, 0.22);
            bell(&mut m, 0.14, 1568.0, 0.14, 0.30);
        }
    }
    // A touch of width: the right channel a few samples late.
    let d = 9;
    let mut samples = Vec::with_capacity(m.len() * 2);
    for i in 0..m.len() {
        let l = m[i];
        let r = if i >= d { m[i - d] } else { 0.0 };
        samples.push(l.clamp(-1.0, 1.0));
        samples.push(r.clamp(-1.0, 1.0));
    }
    Pcm { samples, rate: RATE }
}

fn bank() -> &'static [Arc<Pcm>; 5] {
    static BANK: OnceLock<[Arc<Pcm>; 5]> = OnceLock::new();
    BANK.get_or_init(|| [UiSound::Click, UiSound::Open, UiSound::Close, UiSound::Ding, UiSound::Notify].map(|k| Arc::new(render(k))))
}

pub fn play(audio: &Audio, s: UiSound) {
    let i = match s {
        UiSound::Click => 0,
        UiSound::Open => 1,
        UiSound::Close => 2,
        UiSound::Ding => 3,
        UiSound::Notify => 4,
    };
    audio.play_sfx(bank()[i].clone(), 0.8);
}

/// The chart editor music (V-Slice's `chartEditorLoop`), faded in while the
/// editor is idle and stopped while a song plays.
#[derive(Default)]
pub struct EditorMusic {
    track: Option<Arc<crate::audio::Track>>,
    idle: f32,
    vol: f32,
    /// Off: never plays.
    pub off: bool,
}

impl EditorMusic {
    /// Call each frame; `busy`: something else is using the song audio.
    pub fn update(&mut self, audio: &Audio, assets: &crate::assets::Assets, dt: f32, busy: bool) {
        if busy || self.off {
            if self.track.take().is_some() && !busy {
                audio.stop();
            }
            self.idle = 0.0;
            return;
        }
        self.idle += dt;
        if self.track.is_none() && self.idle > 0.8 {
            match Pcm::load_ogg(&assets.music_path("chartEditorLoop")) {
                Ok(pcm) => {
                    let len = pcm.duration_ms();
                    let t = crate::audio::Track::new(pcm);
                    t.set_volume(0.0);
                    audio.play_looped(vec![t.clone()], 0.0, 0.0, len);
                    audio.set_pitch(1.0);
                    self.track = Some(t);
                    self.vol = 0.0;
                }
                Err(e) => {
                    log::warn!("editor music: {e}");
                    self.off = true;
                }
            }
        }
        if let Some(t) = &self.track {
            self.vol = (self.vol + dt / 2.0).min(0.6);
            t.set_volume(self.vol);
        }
    }

    /// Something else is about to take the song audio (the music just forgets
    /// its track; the caller's `play` replaces it).
    pub fn yield_audio(&mut self) {
        self.track = None;
        self.idle = 0.0;
    }

    pub fn stop(&mut self, audio: &Audio) {
        if self.track.take().is_some() {
            audio.stop();
        }
        self.idle = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_audible_and_never_clip() {
        for k in [UiSound::Click, UiSound::Open, UiSound::Close, UiSound::Ding, UiSound::Notify] {
            let p = render(k);
            let peak = p.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.05 && peak < 0.95, "{k:?} peak {peak}");
            // Fades out to silence at the end.
            assert!(p.samples.iter().rev().take(64).all(|s| s.abs() < 0.01), "{k:?} ends abruptly");
        }
    }
}
