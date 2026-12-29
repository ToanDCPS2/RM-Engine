//! The gameplay screen (port of the visual side of `PlayState` / `Strumline`):
//! strumlines, scrolling notes and holds, countdown, rating popups, health bar.

use std::sync::Arc;
use std::time::Instant;

use funkin_core::constants::*;
use funkin_core::play::*;
use funkin_core::scoring::Judgement;
use funkin_core::song::SongRegistry;
use funkin_core::state::PlayRequest;

use crate::assets::Assets;
use crate::audio::{Audio, Pcm, Track};
use crate::gfx::text::Font;
use crate::gfx::atlas::Anim;
use crate::notestyle::SplashSkin;
use crate::gfx::{Affine, Gfx, TexId, VIEW_H, VIEW_W, WHITE};
use crate::gfx::ttf::TtfFont;
use crate::health_icon::{HealthIcon, IconData};
use funkin_script::Value;
use crate::world::{CharType, World};

// Layout constants from Strumline.hx / Constants.hx.
const STRUMLINE_SIZE: f32 = 104.0;
const NOTE_SPACING: f32 = STRUMLINE_SIZE + 8.0;
/// Forever Engine's receptor frame widths (`arrowLEFT0000`, DOWN, UP, RIGHT).
const STRUMLINE_X_OFFSET: f32 = 48.0;
/// Psych's `STRUM_X + 50`: its opponent's first arrow.
const PSYCH_STRUM_X: f32 = 92.0;
const STRUMLINE_Y_OFFSET: f32 = 24.0;
/// `Strumline.NUDGE`: notes sit 2 px left of the lane centre.
const NOTE_NUDGE: f32 = 2.0;
const ANIM_FPS: f32 = 24.0;
/// `Strumline.INITIAL_OFFSET`.
const RECEPTOR_INITIAL_OFFSET: f32 = -0.275 * STRUMLINE_SIZE;
/// Options > Note Highway: the screen y of the highway's horizon, and the
/// scales where notes far up it fade out.
const HIGHWAY_HORIZON_Y: f32 = 150.0;
const HIGHWAY_FADE: [f32; 2] = [0.24, 0.12];
/// Options > Drum Mode: the lane's middle (from the top, or the bottom in
/// downscroll), its height, and the hit target's x.
const DRUM_Y: f32 = 190.0;
const DRUM_H: f32 = 150.0;
const DRUM_TARGET_X: f32 = 230.0;
/// Drum Mode's notes: the centre (red) ones wear the right arrow, turned to
/// point at the target; the rim (blue) ones the down arrow.
const DRUM_ART: [(usize, f32); 2] = [(3, 180.0), (1, 90.0)];
/// A big note (a chord of one pair) is this much bigger.
const DRUM_BIG: f32 = 1.35;
/// Drum Mode: the opponent's lane, as a share of the player's size and alpha.
const DRUM_OPP_SCALE: f32 = 0.6;
const DRUM_OPP_ALPHA: f32 = 0.6;
/// Drum Mode: the four-key drum left of the target (centre x, spacing, scale).
const DRUM_PAD_X: f32 = 104.0;
const DRUM_PAD_GAP: f32 = 58.0;
const DRUM_PAD_SCALE: f32 = 0.42;
/// Drum Mode: the width of the white ring on the right hand's notes.
const DRUM_RING: f32 = 5.0;
/// Drum Mode: a balloon's radius before it's hit.
const DRUM_BALLOON_R: f32 = 36.0;

/// Drum Mode: a filled circle, in strips.
fn drum_disc(gfx: &mut Gfx, cx: f32, cy: f32, r: f32, color: crate::gfx::Color) {
    let step = 2.0;
    let mut y = -r;
    while y < r {
        let m = y + step / 2.0;
        let w = (r * r - m * m).max(0.0).sqrt();
        gfx.rect(cx - w, cy + y, w * 2.0, step, color);
        y += step;
    }
}

/// Drum Mode: a balloon (a red-orange disc with a dark edge, a shine and a
/// knot) of radius `r` centred at `(x, y)`, its knot pointing left.
fn drum_balloon(gfx: &mut Gfx, x: f32, y: f32, r: f32, a: f32) {
    drum_disc(gfx, x, y, r + 3.0, [0.12, 0.05, 0.05, a]);
    drum_disc(gfx, x, y, r, [0.95, 0.32, 0.12, a]);
    drum_disc(gfx, x + r * 0.12, y + r * 0.12, r * 0.78, [1.0, 0.45, 0.18, a]);
    drum_disc(gfx, x - r * 0.38, y - r * 0.38, r * 0.2, [1.0, 0.9, 0.8, 0.85 * a]);
    // The knot.
    let kx = x - r - 2.0;
    gfx.rect(kx - r * 0.18, y - r * 0.12, r * 0.22, r * 0.24, [0.12, 0.05, 0.05, a]);
}

/// Drum Mode: Up and Right are the right hand's keys (Left and Down the left's).
fn drum_right_hand(lane: usize) -> bool {
    lane >= 2
}

/// Drum Mode: draw a note (or receptor) frame, with a white ring `ring` px
/// wide around its outline (the frame's silhouette drawn white all round it,
/// under a thin dark edge) when given.
#[allow(clippy::too_many_arguments)]
fn drum_ringed(gfx: &mut Gfx, atlas: &crate::gfx::atlas::Atlas, frame: usize, x: f32, y: f32, s: f32, angle: f32, a: f32, ring: Option<(f32, crate::gfx::Color)>) {
    if let Some((r, rc)) = ring {
        let dirs = (0..12).map(|i| {
            let t = i as f32 * std::f32::consts::TAU / 12.0;
            (t.cos(), t.sin())
        });
        for (dx, dy) in dirs.clone() {
            let d = r + 2.0;
            atlas.draw_centered_xf(gfx, frame, x + dx * d, y + dy * d, s, s, angle, crate::gfx::fill([0.1, 0.1, 0.15, a]));
        }
        for (dx, dy) in dirs {
            atlas.draw_centered_xf(gfx, frame, x + dx * r, y + dy * r, s, s, angle, crate::gfx::fill([rc[0], rc[1], rc[2], a]));
        }
    }
    atlas.draw_centered_xf(gfx, frame, x, y, s, s, angle, [1.0, 1.0, 1.0, a]);
}

/// A camera flash with `k` of it left, as strong as its colour is solid (one
/// without any alpha counts as solid, as in Flixel).
fn draw_flash(gfx: &mut Gfx, c: [f32; 4], k: f32) {
    if k > 0.0 {
        gfx.set_transform(Affine::IDENTITY);
        gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [c[0], c[1], c[2], k * if c[3] > 0.0 { c[3] } else { 1.0 }]);
    }
}

/// `zoomIntoResultsScreen`'s fade to black.
const RESULTS_FADE_SECS: f64 = 0.6;

pub use crate::notestyle::NoteSkin;

/// Display preferences that shape the gameplay HUD.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayPrefs {
    pub downscroll: bool,
    pub middlescroll: bool,
    pub hide_opponent: bool,
    /// Key presses with no note to hit aren't penalized.
    pub ghost_tapping: bool,
    /// Options > HUD > Time Bar: 0 off, 1 time left, 2 song name. With it
    /// on, the strumlines sit lower so it fits above them.
    pub time_bar: u8,
    /// Options > HUD > Time Bar Length (share of the screen's width).
    pub time_bar_length: f32,
    /// Options > HUD > Colored Health Bar.
    pub colored_health_bar: bool,
    /// What the stats line and judgement counter show.
    pub stats: crate::menus::options_preview::StatShow,
    /// Options > Strumline Position.
    pub strum_offsets: crate::settings::StrumOffsets,
    /// Notes drawn down tilted 3D highways (see [`Gfx::set_warp`]): one per
    /// strumline, or only the player's with middlescroll.
    pub note_highway: bool,
    /// Options > Angled Highway Notes: receptors and notes lie flat on the
    /// highway instead of facing the camera.
    pub angled_notes: bool,
    /// Options > Drum Mode: the player's notes on one sideways drum lane
    /// (see [`PlayConfig::drum`](funkin_core::play::PlayConfig)).
    pub drum: bool,
    /// Strumline background opacity, 0..1.
    pub strumline_bg: f32,
    /// `Strumline.showNotesplash`.
    pub note_splashes: bool,
    /// Options > Quant Notes.
    pub quant_notes: bool,
    /// Options > Note Splash Opacity, 0..1.
    pub splash_alpha: f32,
    /// Options > Video Cutscenes (off: cutscene videos finish at once).
    pub video_cutscenes: bool,
    /// Options > NOTE SKIN: the note style that replaces the song's (and
    /// whether pixel songs take it too), when the player overrides it.
    pub skin_override: Option<(String, bool)>,
    pub zoom_camera: bool,
    pub subtitles: bool,
    /// `Preferences.naughtyness` (uncensored cutscenes).
    pub naughty: bool,
    /// Start this far into the song (ms), with no countdown or starting cutscene.
    pub skip_ms: f64,
    /// The first CUTSCENE_ADVANCE key, as the controls menu names it.
    pub advance_key: &'static str,
    /// A restart of the song being played (pause menu, difficulty change, retry):
    /// `resetPlayState` instead of a fresh `PlayState`.
    pub restart: bool,
    /// `cameraFollowPoint` carried over from the previous song of a week.
    pub camera_follow: Option<[f64; 2]>,
}

impl PlayPrefs {
    /// The player's settings, as a song uses them.
    pub fn of(s: &crate::settings::Settings) -> Self {
        Self {
            downscroll: s.downscroll,
            middlescroll: s.middlescroll,
            hide_opponent: s.hide_opponent_notes,
            ghost_tapping: s.ghost_tapping,
            time_bar: s.time_bar,
            time_bar_length: s.time_bar_length as f32 / 100.0,
            colored_health_bar: s.colored_health_bar,
            stats: crate::menus::options_preview::StatShow::of(s),
            strum_offsets: s.strum_offset,
            note_highway: s.note_highway,
            angled_notes: s.highway_angled_notes,
            drum: s.drum_mode && !s.note_highway,
            strumline_bg: s.strumline_background as f32 / 100.0,
            note_splashes: s.note_splashes,
            quant_notes: s.quant_notes,
            splash_alpha: s.note_splash_opacity as f32 / 100.0,
            video_cutscenes: s.video_cutscenes,
            skin_override: crate::note_skins::override_style(s),
            zoom_camera: s.zoom_camera,
            subtitles: s.subtitles,
            naughty: s.naughtyness,
            skip_ms: 0.0,
            advance_key: s.controls.keys(crate::settings::Control::CutsceneAdvance).first().map_or("?", |&k| crate::settings::key_label(k)),
            restart: false,
            camera_follow: None,
        }
    }
}

/// The decoded audio of the song being played, kept so a restart doesn't
/// decode it again (by file; dropped when another song starts or play ends).
static SONG_AUDIO: std::sync::Mutex<Vec<(std::path::PathBuf, Arc<Track>)>> = std::sync::Mutex::new(Vec::new());

/// A song track: the kept one on a restart (at full volume again), else decoded and kept.
fn song_track(path: &std::path::Path) -> Result<Arc<Track>, String> {
    if let Some((_, t)) = SONG_AUDIO.lock().unwrap().iter().find(|(k, _)| k == path) {
        t.set_volume(1.0);
        return Ok(t.clone());
    }
    let t = Track::new(Pcm::load_ogg(path)?);
    SONG_AUDIO.lock().unwrap().push((path.to_owned(), t.clone()));
    Ok(t)
}

/// Drop the kept song audio (another song starts, or play ends).
pub fn forget_song_audio() {
    SONG_AUDIO.lock().unwrap().clear();
}

/// One SRT subtitle (`SubtitleEntry`).
pub(crate) struct Subtitle {
    pub(crate) start: f64,
    pub(crate) end: f64,
    pub(crate) text: String,
}

/// `SRTParser.parseFromString`, with markup tags dropped.
pub(crate) fn parse_srt(s: &str) -> Vec<Subtitle> {
    let s = s.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let time = |t: &str| -> Option<f64> {
        let t = t.trim().replace(',', ".");
        let mut parts = t.split(':');
        let h: f64 = parts.next()?.trim().parse().ok()?;
        let m: f64 = parts.next()?.trim().parse().ok()?;
        let sec: f64 = parts.next()?.trim().parse().ok()?;
        Some(((h * 60.0 + m) * 60.0 + sec) * 1000.0)
    };
    let strip = |l: &str| {
        let mut out = String::new();
        let mut depth = 0;
        for c in l.chars() {
            match c {
                '<' | '{' => depth += 1,
                '>' | '}' if depth > 0 => depth -= 1,
                _ if depth == 0 => out.push(c),
                _ => {}
            }
        }
        out
    };
    let mut out = Vec::new();
    for block in s.split("\n\n") {
        let lines: Vec<&str> = block.trim().lines().collect();
        let Some(ti) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let Some((a, b)) = lines[ti].split_once("-->") else { continue };
        let (Some(start), Some(end)) = (time(a), time(b)) else { continue };
        let text = lines[ti + 1..].iter().map(|l| strip(l)).collect::<Vec<_>>().join("\n");
        out.push(Subtitle { start, end, text });
    }
    out
}

/// Receptor animation state (`StrumlineNote`).
#[derive(Clone, Copy, PartialEq)]
enum StrumAnim {
    Static,
    Press,
    Confirm { since: f64 },
    /// `confirm-hold`: the confirm frames replayed once, then held, while sustaining.
    ConfirmHold { since: f64 },
}

/// `PlayState.resetPlayState`'s `vwooshDelay`, in ms.
const VWOOSH_DELAY_MS: f64 = 500.0;

/// `Strumline.fadeInArrow` for lane `i`, `t` s into the song: (alpha, y offset).
/// `y - 10 → y` and alpha `0 → 1` over 1 s (`circOut`) after `0.5 + 0.2 i` s.
fn arrow_fade(t: f32, i: usize) -> (f32, f32) {
    let k = ((t - 0.5 - 0.2 * i as f32) / 1.0).clamp(0.0, 1.0);
    let e = (1.0 - (k - 1.0) * (k - 1.0)).max(0.0).sqrt();
    (e, -10.0 * (1.0 - e))
}

/// `Strumline.vwooshInNotes`: `yOffset` 200 → 0 over 0.5 s (`expoOut`), `t` s after it began.
fn vwoosh_in(t: f32) -> f32 {
    let k = (t / 0.5).clamp(0.0, 1.0);
    let e = if k >= 1.0 { 1.0 } else { 1.0 - 2f32.powf(-10.0 * k) };
    200.0 * (1.0 - e)
}

/// `Strumline.vwooshNotes`: notes go a screen height away over 0.5 s (`expoIn`).
fn vwoosh_out(t: f32) -> f32 {
    let k = (t / 0.5).clamp(0.0, 1.0);
    let e = if k <= 0.0 { 0.0 } else { 2f32.powf(10.0 * (k - 1.0)) };
    VIEW_H * e
}

/// `StrumlineNote.CONFIRM_HOLD_TIME`, in ms.
const CONFIRM_HOLD_MS: f64 = 150.0;

#[derive(Clone, Copy, PartialEq)]
enum CoverPhase {
    Start,
    Hold,
    End,
}

/// A `NoteSplash` playing over a receptor.
#[derive(Clone)]
struct Splash {
    lane: usize,
    variant: usize,
    fps: f32,
    since: f64,
    /// The quant of the note hit (Quant Notes colours it).
    quant: usize,
    /// A splash a script built and placed (`constructNoteSplash`).
    art: Option<SplashArt>,
}

#[derive(Clone)]
struct SplashArt {
    anim: Anim,
    /// Top-left, `offset` and scale, as the script left them.
    x: f32,
    y: f32,
    off: [f32; 2],
    scale: f32,
}

impl Splash {
    fn anim<'a>(&'a self, sp: &'a SplashSkin) -> Option<&'a Anim> {
        match &self.art {
            Some(a) => Some(&a.anim),
            None => sp.anims[self.lane % 4].get(self.variant),
        }
    }
}

/// A quant's colour, for `COLOURIZE_SHADER`.
fn quant_tint(q: usize) -> crate::gfx::shader::ShaderParams {
    let mut p = crate::gfx::shader::ShaderParams::default();
    p.set("col", crate::notestyle::quant_colour(q).iter().map(|v| *v as f64).collect());
    p
}

/// Draw something with a note's own colour change (Psych's `ColorSwap`), if it has one.
fn shift_draw(gfx: &mut Gfx, shift: Option<&[f32; 3]>, draw: impl FnOnce(&mut Gfx)) {
    let Some((s, id)) = shift.filter(|s| **s != [0.0; 3]).and_then(|s| Some((s, gfx.shader_program(crate::gfx::builtin_shaders::HSV_SHADER, false).ok()?))) else {
        return draw(gfx);
    };
    let mut p = crate::gfx::shader::ShaderParams::default();
    for (name, v) in [("hue", s[0].fract()), ("sat", 1.0 + s[1]), ("val", 1.0 + s[2])] {
        p.set(name, vec![v as f64]);
    }
    gfx.set_shader(Some((id, &p, Default::default())));
    draw(gfx);
    gfx.set_shader(None);
}

/// Draw something in a quant's colour (none: as it is).
fn quant_draw(gfx: &mut Gfx, quant: Option<usize>, draw: impl FnOnce(&mut Gfx)) {
    let Some(id) = quant.and_then(|_| gfx.shader_program(crate::gfx::builtin_shaders::COLOURIZE_SHADER, false).ok()) else {
        return draw(gfx);
    };
    let params = quant_tint(quant.unwrap_or(0));
    gfx.set_shader(Some((id, &params, Default::default())));
    draw(gfx);
    gfx.set_shader(None);
}

/// Each lane's note graphics and spot for the song's key count: the note
/// style's own four, or what a note style / strumline script builds (the
/// multikey addon's six or nine lanes).
struct Lanes {
    note_frames: Vec<usize>,
    note_h: Vec<f32>,
    note_scale: f32,
    statics: Vec<Anim>,
    presses: Vec<Anim>,
    confirms: Vec<Anim>,
    strum_scale: f32,
    strum_off: [f32; 2],
    strum_size: (f32, f32),
    hold_scale: f32,
    hold_off: [f32; 2],
    /// How far left of the lane's middle a note's middle is.
    nudge: f32,
    /// `strum.pixel_size` against the skin's own.
    pixel: f32,
    /// The hold graphic's columns (0..1): body start, end; end cap start, end.
    hold_u: Vec<[f32; 4]>,
    /// `Strumline.getXPos` per side and lane.
    xpos: [Vec<f32>; 2],
}

/// A chart note for scripts building a lane's sprites.
fn lane_note(lane: usize, length: f64) -> Value {
    Value::object(vec![
        ("time", Value::Float(0.0)),
        ("data", Value::Int(lane as i64)),
        ("length", Value::Float(length)),
        ("kind", Value::Null),
        ("getDirection", Value::native(move |_, _, _, _| Ok(Value::Int((lane % 4) as i64)))),
        ("getMustHitNote", Value::native(|_, _, _, _| Ok(Value::Bool(true)))),
    ])
}

/// `Strumline.NOTE_SPLASH_CAP`.
const NOTE_SPLASH_CAP: usize = 6;

/// A `NoteHoldCover` glowing over a receptor while a sustain is held.
#[derive(Clone, Copy)]
struct Cover {
    phase: CoverPhase,
    since: f64,
}

/// One `PopUpStuff` sprite (a rating or a combo digit): Flixel motion, then
/// an alpha tween to 0 over 0.2 s after `delay`.
struct Popup {
    tex: TexId,
    scale: f32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    ay: f32,
    age: f32,
    delay: f32,
    /// Pixel styles: a two-step fade (`EaseUtil.stepped(2)`) and whole-pixel positions.
    pixel: bool,
}

/// `EaseUtil.stepped(steps)`.
fn stepped(t: f32, steps: f32) -> f32 {
    (t * steps).floor() / steps
}

impl Popup {
    fn alpha(&self) -> f32 {
        let k = ((self.age - self.delay) / 0.2).clamp(0.0, 1.0);
        1.0 - if self.pixel { stepped(k, 2.0) } else { k }
    }

    /// `FlxObject.updateMotion` (half the acceleration before and after the move).
    fn update(&mut self, dt: f32) {
        self.age += dt;
        let dv = 0.5 * self.ay * dt;
        self.vy += dv;
        self.x += self.vx * dt;
        self.y += self.vy * dt;
        self.vy += dv;
    }
}

/// How a play session ended.
pub enum PlayOutcome {
    Running,
    Finished,
    Died,
    /// A script restarted the song (Psych's `restartSong`).
    Restart,
    /// A script went to another song (Psych's `loadSong`): its id and difficulty
    /// (a name, a place in its list, or empty for the one playing now).
    Load(String, String),
    /// A script left the song for the menus (Psych's `exitSong`).
    Exit,
}

/// A `tweenScrollSpeed` in progress (song ms).
#[derive(Clone)]
struct ScrollTween {
    from: f64,
    to: f64,
    start: f64,
    dur: f64,
    ease: String,
}

impl ScrollTween {
    fn hold(v: f64) -> Self {
        Self { from: v, to: v, start: 0.0, dur: 0.0, ease: "linear".into() }
    }
    fn at(&self, pos: f64) -> f64 {
        if self.dur <= 0.0 || pos >= self.start + self.dur {
            return self.to;
        }
        let k = funkin_core::camera::ease(&self.ease, ((pos - self.start) / self.dur).clamp(0.0, 1.0));
        self.from + (self.to - self.from) * k
    }
}

/// A chart being playtested from the chart editor (`ChartEditorState.testSongInPlayState`):
/// PlayScene plays this instead of the registry's song.
pub struct Playtest {
    pub song: funkin_core::song::Song,
    pub inst: Option<Pcm>,
    pub player_voices: Vec<Pcm>,
    pub opponent_voices: Vec<Pcm>,
    /// The options menu's live preview: no scripts.
    pub preview: bool,
    /// `minimalMode`: no stage, characters or scripts' visuals.
    pub minimal: bool,
    /// `playtestSongScripts`: run the song's own script.
    pub song_scripts: bool,
    /// `playtestAudioSettings`: the editor's volumes (inst, player, opponent), 0-1.
    pub volumes: Option<[f32; 3]>,
}

thread_local! {
    static PLAYTEST: std::cell::RefCell<Option<Playtest>> = const { std::cell::RefCell::new(None) };
}

/// Whether the chart editor's playtest is running.
pub fn is_playtest() -> bool {
    PLAYTEST.with(|t| t.borrow().is_some())
}

/// Play `p` instead of registry songs until cleared with `None`.
pub fn set_playtest(p: Option<Playtest>) {
    PLAYTEST.with(|t| *t.borrow_mut() = p);
}

thread_local! {
    static PLAYER_OPTIONS: std::cell::RefCell<Option<serde_json::Map<String, serde_json::Value>>> = const { std::cell::RefCell::new(None) };
}
static OPTIONS_LOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The chart editor's player options for its playtest (instead of the song file's).
pub fn set_player_options(o: Option<serde_json::Map<String, serde_json::Value>>) {
    PLAYER_OPTIONS.with(|t| *t.borrow_mut() = o);
}

/// The options a song locks: the editor's while playtesting, else the song file's.
pub fn player_options(registry: &funkin_core::song::SongRegistry, req: &PlayRequest) -> serde_json::Map<String, serde_json::Value> {
    if let Some(o) = PLAYER_OPTIONS.with(|t| t.borrow().clone()) {
        if PLAYTEST.with(|t| t.borrow().is_some()) {
            return o;
        }
    }
    match registry.rm_song(&req.song_id) {
        Some(Ok(song)) => song.player_options_for(if req.variation.is_empty() { "default" } else { &req.variation }, &req.difficulty),
        _ => Default::default(),
    }
}

/// The mod a song is from, by the name its saves go under.
pub fn song_mod(registry: &funkin_core::song::SongRegistry, song: &str) -> Option<String> {
    let name = funkin_core::vfs::from_mod(&registry.rm_song_path(song))?.file_name()?.to_string_lossy().into_owned();
    Some(name.strip_suffix(" (RM Engine)").map(str::to_owned).unwrap_or(name))
}

/// The player's settings with a song's locks on top (`player_options` in song.json).
/// Flashing lights can only be locked off, never forced on.
pub fn locked_settings(s: &crate::settings::Settings, o: &serde_json::Map<String, serde_json::Value>) -> crate::settings::Settings {
    let mut s = s.clone();
    let b = |k: &str| o.get(k).and_then(|v| v.as_bool());
    let n = |k: &str| o.get(k).and_then(|v| v.as_f64());
    macro_rules! lock {
        ($($key:literal => $field:ident),* $(,)?) => { $( if let Some(v) = b($key) { s.$field = v; } )* };
    }
    lock! {
        "downscroll" => downscroll,
        "middlescroll" => middlescroll,
        "hide_opponent_notes" => hide_opponent_notes,
        "ghost_tapping" => ghost_tapping,
        "drum_mode" => drum_mode,
        "quant_notes" => quant_notes,
        "note_highway" => note_highway,
        "highway_angled_notes" => highway_angled_notes,
        "note_splashes" => note_splashes,
        "zoom_camera" => zoom_camera,
        "video_cutscenes" => video_cutscenes,
        "subtitles" => subtitles,
        "naughtyness" => naughtyness,
        "colored_health_bar" => colored_health_bar,
        "hud_score" => hud_score,
        "hud_misses" => hud_misses,
        "hud_accuracy" => hud_accuracy,
        "hud_rating" => hud_rating,
        "hud_fc" => hud_fc,
        "hud_combo" => hud_combo,
        "hud_nps" => hud_nps,
        "judgement_counter" => judgement_counter,
        "antialiasing" => antialiasing,
        "performance_mode" => performance_mode,
    }
    if b("flashing_lights") == Some(false) {
        s.flashing_lights = false;
    }
    if let Some(v) = n("strumline_background") {
        s.strumline_background = v.clamp(0.0, 100.0).round() as _;
    }
    if let Some(v) = n("note_splash_opacity") {
        s.note_splash_opacity = v.clamp(0.0, 100.0).round() as _;
    }
    if let Some(t) = o.get("time_bar").and_then(|v| v.as_str()) {
        if let Some(i) = crate::settings::TIME_BAR_NAMES.iter().position(|n| n.eq_ignore_ascii_case(t)) {
            s.time_bar = i as u8;
        }
    }
    if let Some(v) = n("time_bar_length") {
        s.time_bar_length = v.clamp(20.0, 100.0).round() as _;
    }
    if let Some(k) = o.get("note_skin").and_then(|v| v.as_str()) {
        match k {
            "Funkin'" | "Pixel" => {
                s.note_skin.override_on = true;
                s.note_skin.skin = if k == "Pixel" { "style:pixel".into() } else { "style:funkin".into() };
                s.note_skin.pixel_songs = true;
                s.quant_notes = false;
            }
            "Quant" => {
                s.note_skin.override_on = false;
                s.quant_notes = true;
            }
            _ => s.note_skin.override_on = false,
        }
    }
    s
}

/// Note that a song's locks are on (scripts see them), so they come off after.
pub fn mark_options_locked(on: bool) {
    OPTIONS_LOCKED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether locks were on, clearing the mark.
pub fn take_options_locked() -> bool {
    OPTIONS_LOCKED.swap(false, std::sync::atomic::Ordering::Relaxed)
}

pub struct PlayScene {
    pub request: PlayRequest,
    pub session: PlaySession,
    events: Vec<PlayEvent>,
    player_voices: Vec<Arc<Track>>,
    /// The player vocals' full volume (the chart editor's, when playtesting with its audio settings).
    player_vocal_volume: f32,
    opponent_voices: Vec<Arc<Track>>,
    /// Both voices' full volume before `song.voices_volume`, and what that is now.
    voices_base: [f32; 2],
    /// The instrumental's own volume, what scripts scaled it by, and their
    /// fade: from, to, time so far, length (s).
    inst_base: f32,
    inst_scale: f32,
    inst_fade: Option<[f32; 4]>,
    voices_scale: f32,
    /// Sides scripts silenced (`song.player_voice`, `song.opponent_voice`).
    voices_off: [bool; 2],
    song_length_ms: f64,
    offset_ms: f64,
    scroll_speed: f64,
    /// Per strumline (player, opponent): `ScrollSpeed` events tween these.
    scroll: [ScrollTween; 2],
    /// Icons for `SetHealthIcon` events, loaded with the song (by event index).
    icon_swaps: std::collections::HashMap<usize, (usize, HealthIcon)>,
    /// `ChangeCharacter` events: (slot, the character), loaded with the song.
    char_swaps: std::collections::HashMap<usize, (usize, crate::world::Character)>,
    beat_ms: f64,
    song_pos: f64,
    strums: [[StrumAnim; MAX_KEY_COUNT]; 2],
    /// `confirmHoldTimer` start (song ms), per receptor.
    strum_timer: [[Option<f64>; MAX_KEY_COUNT]; 2],
    covers: [[Option<Cover>; MAX_KEY_COUNT]; 2],
    /// The quant of the last note hit in each lane: Quant Notes lights the
    /// strumline up in its colour.
    quant_hit: [[usize; MAX_KEY_COUNT]; 2],
    /// `Strumline.KEY_COUNT` (a multikey script may change it), and each lane's look.
    keys: usize,
    lanes: Option<Lanes>,
    /// Key presses / releases for scripts' precise input signals.
    precise: Vec<(i64, bool, Instant)>,
    /// `doesNotesplash` for the next `onNoteHit`.
    /// The next note event's own fields (`healthChange`, `score`, `isComboBreak`, ...).
    event_extra: Vec<(&'static str, Value)>,
    /// `Strumline.noteSplashes` per side.
    splashes: [Vec<Splash>; 2],
    keys_held: [bool; MAX_KEY_COUNT],
    world: Option<World>,
    /// Instrumental, sampled for the A-Bot visualizer.
    inst: Arc<Track>,
    /// Textures loaded after this belong to the song (stage, characters).
    pub tex_mark: usize,
    /// [`Audio::play`]'s id for this song, and the time it starts from.
    audio_id: u64,
    /// The song's tracks, to restart them (`Countdown.skipCountdown`).
    song_tracks: Vec<Arc<Track>>,
    start_ms: f64,
    last_step: i64,
    /// Steps already told to scripts for each held note (side, note).
    hold_ticks: std::collections::HashMap<(usize, usize), u32>,
    /// The player's missed or dropped trails still going by: the note, its next
    /// step's time and its end.
    lost_trails: Vec<(usize, f64, f64)>,
    /// Where a Psych song's camera was headed before this frame's section, and
    /// where that section turns it.
    camera_was: Option<[f64; 2]>,
    camera_next: Option<[f64; 2]>,
    /// Note keys pressed (true) and let go since the last frame, for scripts.
    key_events: Vec<(usize, bool)>,
    /// The camera was sent to a character: scripts hear about it this frame.
    camera_moved: bool,
    /// `iconP1` / `iconP2`.
    icons: [Option<HealthIcon>; 2],
    /// The health bar's displayed value (`PlayState.healthLerp`).
    health_lerp: f64,
    icon_step: i64,
    /// The next note per side to send `onNoteIncoming` for.
    incoming: [usize; 2],
    /// Whether a side has notes that fly out of the receptors.
    fly_outs: [bool; 2],
    last_frame: Option<Instant>,
    /// Live rating/combo popups, oldest first.
    popups: Vec<Popup>,
    /// The combo before this frame's events (for the combo-break \"000\").
    popup_combo: u32,
    last_countdown_beat: i64,
    /// A script cancelled a countdown step: no more steps show or sound.
    countdown_paused: bool,
    /// Boyfriend's `tempVocals`: the forced animation keeping his voice on.
    temp_vocals: Option<String>,
    /// `toggleOldIcon` (the 9 key): the other player icon, swapped in and out.
    old_icon: Option<HealthIcon>,
    countdown_shown: Option<(usize, f64)>,
    /// A converted song's HUD uses its mod's own `vcr.ttf`, as in Psych.
    hud_font: Option<TtfFont>,
    /// The game over screen, once the player has died.
    death: Option<crate::game_over::GameOver>,
    /// `getDeathPreTransitionDelay()`: seconds left before the game over opens.
    death_wait: Option<f64>,
    /// Retrying after a game over: the game camera fades in from black
    /// (elapsed seconds, and whether in RetroCameraFade's 10 steps).
    intro_fade: Option<(f32, bool)>,
    /// `zoomIntoResultsScreen`: seconds since the song ended into the results
    /// (the camera drifts up past GF while the HUD and screen fade out).
    results_zoom: Option<f64>,
    /// Seconds of play since the scene opened (stops while paused).
    scene_time: f32,
    /// When (in `scene_time`) the arrows began to fade in.
    arrows_from: f32,
    /// When the player's notes were hit in the last second (for notes per second).
    hit_times: std::collections::VecDeque<f32>,
    /// `resetPlayState`: notes vwoosh in, the arrows don't fade in again.
    restart: bool,
    /// The vwoosh-in started: notes up to this time (ms) were on screen.
    vwoosh_cut: Option<f64>,
    /// Psych Hurt Note heads (`notestyle::psych_hurt_notes`); loaded the first
    /// update when a strumline has one.
    hurt_notes: Option<Option<(crate::gfx::atlas::Atlas, [usize; 4])>>,
    /// Note kinds with a note style of their own (`NoteKind.noteStyleId`): its notes and trails.
    kind_skins: Option<std::collections::HashMap<String, NoteSkin>>,
    /// Atlases scripts gave single notes (`note.frames = ...`).
    art_atlases: std::collections::HashMap<std::path::PathBuf, Option<crate::gfx::atlas::Atlas>>,
    /// Options > Quant Notes: Psych's RGB note sheet (`notestyle::psych_rgb_notes`),
    /// loaded the first update.
    quant_notes: Option<Option<(crate::gfx::atlas::Atlas, [usize; 4])>>,
    /// `vwooshNotes`: this is the song being restarted, kept only to draw its
    /// notes falling away; seconds since that began.
    ghost: Option<f32>,
    rng: u64,
    pub title: String,
    pub song_name: String,
    pub artist: String,
    pub charter: Option<String>,
    /// The song's note style (`playData.noteStyle`).
    pub note_style: String,
    /// The chart's `stickerPack`, if any.
    pub sticker_pack: Option<String>,
    /// The player character id.
    pub player: String,
    /// Difficulties of this variation (pause menu).
    pub difficulties: Vec<String>,
    inst_offset_ms: f64,
    /// Where the opponent's first arrow starts: V-Slice's 48, or Psych's 92
    /// (`STRUM_X + 50`) for songs imported from Psych, whose scripts move
    /// arrows relative to Psych's spots.
    strum_x: f32,
    /// The song's `rules.hold_alpha`.
    hold_alpha: f32,
    prefs: PlayPrefs,
    subtitles: Vec<Subtitle>,
    /// RESET was pressed: die on the next update.
    reset: bool,
    /// The song's stage, song and character scripts (`.tape`).
    scripts: crate::scripting::Scripts,
    /// `onCountdownStart` / `onSongStart` have been sent.
    script_started: [bool; 2],
    /// A cutscene video a script started (`VideoCutscene.play`).
    video: Option<crate::video::Video>,
    /// The cutscene video's key, for "Restart Cutscene".
    video_key: Option<String>,
    /// `VideoCutscene.finishVideo`'s 0.5 s fade out of the black screen: (time, cutscene type).
    video_fade: Option<(f64, u8)>,
    /// A script cancelled `onSongEnd` (an ending cutscene): the song waits for `endSong`.
    song_end_held: bool,
    /// A script cancelled the countdown: the song holds (audio paused) until
    /// `startCountdown` (or the cutscene video ending).
    held: bool,
    /// A pop-up screen paused the song last frame.
    screen_paused: bool,
    /// The accept key was pressed during a conversation.
    advance_dialogue: bool,
    /// From the pause menu: skip (false) or restart (true) the conversation.
    dialogue_cmd: Option<bool>,
    /// A camera flash a script asked for: colour, duration (s), start (song ms).
    script_flash: Option<([f32; 4], f32, f64)>,
    /// One a script started on the game over screen: colour, length, seconds so far.
    death_flash: Option<([f32; 4], f32, f32)>,
    /// The song's modchart (`data/modcharts/`), if it has one.
    modchart: Option<crate::modchart::Modchart>,
}

/// The note direction for a lane (0 = left .. 3 = right).
pub fn lane_direction(lane: usize) -> NoteDirection {
    [NoteDirection::Left, NoteDirection::Down, NoteDirection::Up, NoteDirection::Right][lane.min(3)]
}

impl PlayScene {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        gfx: &mut Gfx,
        assets: &Assets,
        registry: &SongRegistry,
        audio: &Audio,
        request: PlayRequest,
        global_offset_ms: f64,
        botplay: bool,
        mut prefs: PlayPrefs,
        practice: bool,
    ) -> Result<Self, String> {
        let playtest = PLAYTEST.with(|p| p.borrow().as_ref().map(|p| (p.song.clone(), p.inst.clone(), p.player_voices.clone(), p.opponent_voices.clone(), p.minimal)));
        let (song_scripts, volumes, preview) = PLAYTEST.with(|p| p.borrow().as_ref().map(|p| (p.song_scripts, p.volumes, p.preview)).unwrap_or((true, None, false)));
        let song = match &playtest {
            Some((song, ..)) => song.clone(),
            None => registry.load_song(&request.song_id).map_err(|e| e.to_string())?,
        };
        let var = song
            .variation_for_difficulty(&request.difficulty, Some(&request.variation))
            .ok_or_else(|| format!("{} has no {} chart", request.song_id, request.difficulty))?;
        // With what the difficulty has of its own (cast, stage, skin, events).
        let var = &var.for_difficulty(&request.difficulty);
        let meta = &var.metadata;
        let notes = var
            .chart
            .notes(&request.difficulty)
            .ok_or("no notes for difficulty")?;
        let scroll_speed = var.chart.scroll_speed(&request.difficulty);
        let modchart = crate::modchart::load(assets.root(), &request.song_id, &var.metadata.variation).filter(|m| !m.is_empty());
        // The song's note style, or the player's own (Options > NOTE SKIN).
        let note_style = {
            let song = if meta.play_data.note_style.is_empty() { "funkin".to_owned() } else { meta.play_data.note_style.clone() };
            crate::note_skins::song_style(assets, song, prefs.skin_override.as_ref())
        };

        let rm_song = registry.rm_song(&request.song_id).and_then(Result::ok);
        let from_psych = rm_song.as_ref().is_some_and(|s| s.rules_for(&var.metadata.variation).came_from == "psych");
        let strum_x = if from_psych { PSYCH_STRUM_X } else { STRUMLINE_X_OFFSET };
        let hold_alpha = rm_song.as_ref().map_or(1.0, |s| s.rules_for(&var.metadata.variation).hold_alpha as f32);
        let botplay_own = botplay;
        let config = PlayConfig {
            scroll_speed,
            botplay,
            practice,
            ghost_tapping: prefs.ghost_tapping,
            // An RM song's own rules (health, timing windows, score).
            rules: rm_song.as_ref().map(|s| s.rules_for(&var.metadata.variation).to_session()),
            ..Default::default()
        };
        let session =
            PlaySession::new(config, &meta.time_changes, notes, &var.chart.events, note_flags);

        let inst_id = request.instrumental.as_ref().filter(|i| !i.is_empty()).unwrap_or(&meta.play_data.characters.instrumental);
        // Without music (a mod's menu made as a song) it's silent, and only a
        // script ends it.
        let mut silent = false;
        let inst = match &playtest {
            Some((_, Some(pcm), ..)) => Track::new(pcm.clone()),
            Some((_, None, ..)) => Track::new(Pcm { samples: vec![0.0; 2], rate: 44100 }),
            None => {
                let path = registry.inst_path(&request.song_id, inst_id);
                silent = !funkin_core::vfs::exists(&path);
                if silent {
                    Track::new(Pcm { samples: vec![0.0; 2], rate: 44100 })
                } else {
                    song_track(&path)?
                }
            }
        };
        let song_length_ms = if silent { 0.0 } else { inst.pcm.duration_ms() };
        let inst_track = inst.clone();
        let load = |paths: Vec<std::path::PathBuf>| -> Result<Vec<Arc<Track>>, String> {
            paths
                .iter()
                .map(|p| song_track(p))
                .collect()
        };
        let (mut player_voices, opponent_voices) = match &playtest {
            Some((_, _, p, o, _)) => (p.iter().cloned().map(Track::new).collect(), o.iter().cloned().map(Track::new).collect()),
            None => (load(registry.player_voices(&request.song_id, meta))?, load(registry.opponent_voices(&request.song_id, meta))?),
        };
        if playtest.is_none() && player_voices.is_empty() && opponent_voices.is_empty() {
            // No per-character vocals: one shared `Voices.ogg` (older charts), as the player's.
            let shared: Vec<_> = registry.voice_list(&request.song_id, meta).into_iter().filter(|p| funkin_core::vfs::is_file(p)).collect();
            player_voices = load(shared)?;
        }

        // Stage and characters (art only; failures leave a plain background).
        let tex_mark = gfx.texture_mark();
        let chars = &meta.play_data.characters;
        let icons = [
            HealthIcon::load(gfx, assets, &chars.player, true),
            HealthIcon::load(gfx, assets, &chars.opponent, false),
        ];
        // SetHealthIcon: load the icons now, since nothing loads mid-song.
        let mut icon_swaps = std::collections::HashMap::new();
        for (i, ev) in var.chart.events.iter().enumerate() {
            if ev.event_kind == "SetHealthIcon" {
                let v = ev.value_as_struct("id");
                let side = v.get("char").and_then(|c| c.as_i64()).unwrap_or(0);
                if side == 0 || side == 1 {
                    if let Some(icon) = HealthIcon::load_data(gfx, assets, IconData::from_event(&v), side == 0) {
                        icon_swaps.insert(i, (side as usize, icon));
                    }
                }
            }
        }
        let minimal = playtest.as_ref().is_some_and(|p| p.4);
        // A 3D stage may want this song (`stages3d/`); else it's the song's own.
        let mut stage_id = crate::stage3d::scene::for_song(assets.root(), registry, &request.song_id, &request.difficulty, &meta.play_data.stage);
        // A minimal playtest has no stage or characters.
        let mut world = if minimal { None } else { match World::load(
            gfx,
            assets,
            &stage_id,
            &chars.player,
            &chars.opponent,
            &chars.girlfriend,
        ) {
            Ok(w) => Some(w),
            Err(e) => {
                log::warn!("stage {stage_id}: {e}");
                // A broken 3D stage: the song's own one instead.
                let own = &meta.play_data.stage;
                if stage_id == *own {
                    None
                } else {
                    stage_id = own.clone();
                    World::load(gfx, assets, own, &chars.player, &chars.opponent, &chars.girlfriend).map_err(|e| log::warn!("stage {own}: {e}")).ok()
                }
            }
        } };

        if let Some(w) = &mut world {
            w.psych = from_psych;
            w.ported_sings = from_psych || rm_song.as_ref().is_some_and(|s| s.rules_for(&var.metadata.variation).came_from == "codename");
            if w.ported_sings {
                for c in w.chars.iter_mut().flatten() {
                    c.use_ported_sings();
                }
            }
            if w.psych {
                w.use_psych_rules();
            }
        }

        // ChangeCharacter (from converted Psych charts): load each now, as Psych
        // preloads them, so the swap mid-song doesn't stall.
        let mut char_swaps = std::collections::HashMap::new();
        if let Some(w) = &world {
            for (i, ev) in var.chart.events.iter().enumerate() {
                if ev.event_kind == "ChangeCharacter" {
                    let v = ev.value_as_struct("id");
                    let slot = v.get("char").and_then(|c| c.as_i64().or_else(|| c.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0).clamp(0, 2) as usize;
                    let Some(id) = v.get("id").and_then(|c| c.as_str()).filter(|s| !s.is_empty()) else { continue };
                    match w.load_for_slot(gfx, assets, slot, id) {
                        Ok(c) => {
                            char_swaps.insert(i, (slot, c));
                        }
                        Err(e) => log::warn!("ChangeCharacter {id}: {e}"),
                    }
                }
            }
        }
        if let Some(w) = &mut world {
            w.zoom_camera = prefs.zoom_camera;
            // `previousCameraFollowPoint`, before the stage's scripts run;
            // `resetCamera` then snaps to it.
            if let Some(p) = prefs.camera_follow {
                w.camera.follow_point = p;
                w.camera.snap();
            }
            // Psych starts on the girlfriend and goes to the first section's
            // singer during the countdown.
            if w.psych {
                if prefs.camera_follow.is_none() {
                    w.camera.follow_point = w.chars[2].as_ref().map_or([0.0; 2], |c| c.focus);
                    w.camera.snap();
                }
                if let Some(ev) = var.chart.events.iter().find(|e| e.event_kind == "FocusCamera").filter(|e| e.time <= 0.0) {
                    w.handle_event(ev, 0.0);
                }
            }
        }
        let scripts = {
            let st = crate::scripting::HostState {
                song_id: request.song_id.clone(),
                // Known before the song starts: scripts time things to it as they load.
                song_length: Some(song_length_ms),
                preview,
                no_song_script: !song_scripts,
                stage_id: stage_id.clone(),
                chart_meta: Some(meta.clone()),
                is_story: request.is_story,
                restart: prefs.restart,
                botplay_own,
                naughty: prefs.naughty,
                difficulty: request.difficulty.clone(),
                variation: request.variation.clone(),
                beat_ms: session.conductor.beat_length_ms(),
                step_ms: session.conductor.step_length_ms(),
                bpm: 60_000.0 / session.conductor.beat_length_ms(),
                health: session.health,
                advance_key: prefs.advance_key.to_owned(),
                song_event_kinds: session.events.iter().map(|e| e.event_kind.clone()).collect(),
                note_style_id: note_style.clone(),
                pixel_notes: crate::notestyle::is_pixel_style(assets, &note_style),
                strum_note_data: [side_note_data(&session.player.notes, true), side_note_data(&session.opponent.notes, false)],
                coming: coming_notes(&session.player.notes, &session.opponent.notes),
                chart_notes: std::rc::Rc::new(notes.to_vec()),
                chart_events: std::rc::Rc::new(session.events.clone()),
                scroll_speed,
                has_voices: !player_voices.is_empty() || !opponent_voices.is_empty(),
                ..Default::default()
            };
            let mut st = st;
            seed_places(&mut st, assets, &note_style, &prefs, strum_x);
            // Scripts that measure the bar or icons as they load read real sizes;
            // the bar's own spot is left open, for a script that swaps its picture.
            if let Ok(bar) = assets.texture(gfx, "shared:healthBar") {
                seed_hud(&st.hud, gfx, bar, prefs.downscroll, &icons, HEALTH_STARTING, world.as_ref().is_some_and(|w| w.psych));
                st.hud[crate::scripting::HUD_BAR_BG].rect.set([0.0; 4]);
            }
            let mut s = crate::scripting::Scripts::load(gfx, assets, audio, world.as_mut(), st, tex_mark);
            // The switch into PlayState (multikey sets its key count and strumlines here).
            s.state_change(gfx, world.as_mut(), audio, true);
            // Before any script event runs: a level whose scripts draw their own
            // health bar, or move the strumlines, plays without the Psych
            // Engine health bar / time bar (which would fight them).
            let hud = s.hud_takeover();
            if hud.strumlines && prefs.time_bar != 0 {
                log::info!("scripts move the strumlines: time bar off for this song");
                prefs.time_bar = 0;
            }
            if prefs.drum && (hud.strumlines || s.key_count() != 4) {
                log::info!("scripts move the strumlines (or the song isn't 4-key): Drum Mode off for this song");
                prefs.drum = false;
            }
            if prefs.note_highway {
                if hud.strumlines || s.key_count() != 4 {
                    log::info!("scripts move the strumlines (or the song isn't 4-key): note highway off for this song");
                    prefs.note_highway = false;
                } else {
                    // The highway runs toward the receptors at the bottom.
                    // Middlescroll gives the player one board in the middle;
                    // otherwise each strumline has its own, side by side.
                    prefs.downscroll = true;
                }
            }
            // Stage scripts lay out around `healthBarBG` in `create`, so give
            // the HUD its spots first.
            if let Ok(bar) = assets.texture(gfx, "shared:healthBar") {
                seed_hud(&s.state.hud, gfx, bar, prefs.downscroll, &icons, HEALTH_STARTING, world.as_ref().is_some_and(|w| w.psych));
            }
            s.create(gfx, world.as_mut(), audio);
            s.state_change(gfx, world.as_mut(), audio, false);
            s
        };
        let keys = scripts.key_count();
        // Subtitles: `songs/<id>/subtitles/song-lyrics[-<variation>].srt`.
        let subtitles = if prefs.subtitles {
            let suffix = if request.variation.is_empty() || request.variation == "default" { String::new() } else { format!("-{}", request.variation) };
            let p = assets.root().join("songs").join(&request.song_id).join("subtitles").join(format!("song-lyrics{suffix}.srt"));
            funkin_core::vfs::read_to_string(&p).map(|s| parse_srt(&s)).unwrap_or_default()
        } else {
            Vec::new()
        };
        let difficulties = meta.play_data.difficulties.clone();
        let inst_offset_ms = meta.instrumental_offset(Some(inst_id).filter(|s| !s.is_empty()).map(|s| s.as_str()));

        let beat_ms = session.conductor.beat_length_ms();
        let [inst_vol, player_vol, opponent_vol] = volumes.unwrap_or([1.0; 3]);
        inst.set_volume(inst_vol);
        for t in &player_voices {
            t.set_volume(player_vol);
        }
        for t in &opponent_voices {
            t.set_volume(opponent_vol);
        }
        let mut tracks = vec![inst];
        tracks.extend(player_voices.iter().cloned());
        tracks.extend(opponent_voices.iter().cloned());
        // Five beats of lead-in for the countdown, as in `PlayState.startCountdown`.
        // `--start`: notes before the skip point are dropped; chart events
        // before it all fire on the first update, so the stage catches up.
        let skip_ms = prefs.skip_ms.max(0.0);
        let mut session = session;
        session.set_drum(prefs.drum);
        if skip_ms > 0.0 {
            session.player.skip_to(skip_ms);
            session.opponent.skip_to(skip_ms);
        }
        // resetPlayState holds the song back another `vwooshDelay` (0.5 s).
        let start_ms = if skip_ms > 0.0 {
            skip_ms
        } else if prefs.restart {
            -beat_ms * 5.0 - VWOOSH_DELAY_MS
        } else {
            -beat_ms * 5.0
        };
        let song_tracks = tracks.clone();
        let audio_id = audio.play(tracks, start_ms);

        let title = format!(
            "{} ({}) - {}",
            meta.song_name, request.difficulty, meta.artist
        );
        Ok(Self {
            modchart,
            request,
            session,
            events: Vec::new(),
            player_voices,
            player_vocal_volume: player_vol,
            opponent_voices,
            voices_base: [player_vol, opponent_vol],
            inst_base: inst_vol,
            inst_scale: 1.0,
            inst_fade: None,
            voices_scale: 1.0,
            voices_off: [false; 2],
            song_length_ms,
            offset_ms: inst_offset_ms + global_offset_ms,
            scroll_speed,
            scroll: [ScrollTween::hold(scroll_speed), ScrollTween::hold(scroll_speed)],
            icon_swaps,
            char_swaps,
            beat_ms,
            song_pos: start_ms,
            strums: [[StrumAnim::Static; MAX_KEY_COUNT]; 2],
            strum_timer: [[None; MAX_KEY_COUNT]; 2],
            covers: [[None; MAX_KEY_COUNT]; 2],
            quant_hit: [[0; MAX_KEY_COUNT]; 2],
            keys,
            lanes: None,
            precise: Vec::new(),
            event_extra: Vec::new(),
            splashes: [vec![], vec![]],
            keys_held: [false; MAX_KEY_COUNT],
            world,
            inst: inst_track,
            tex_mark,
            audio_id,
            song_tracks,
            start_ms,
            last_step: i64::MIN,
            hold_ticks: Default::default(),
            lost_trails: vec![],
            camera_was: None,
            camera_next: None,
            key_events: vec![],
            camera_moved: false,
            icons,
            health_lerp: HEALTH_STARTING,
            icon_step: i64::MIN,
            incoming: [0; 2],
            fly_outs: [false; 2],
            last_frame: None,
            popups: Vec::new(),
            popup_combo: 0,
            last_countdown_beat: i64::MIN,
            countdown_paused: false,
            temp_vocals: None,
            old_icon: HealthIcon::load_data(gfx, assets, IconData::old_bf(), true),
            countdown_shown: None,
            hud_font: from_psych.then(|| assets.ttf_path("vcr.ttf")).flatten().and_then(|p| TtfFont::load(&p).map_err(|e| log::warn!("{e}")).ok()),
            death: None,
            death_wait: None,
            intro_fade: None,
            results_zoom: None,
            scene_time: 0.0,
            arrows_from: 0.0,
            hit_times: Default::default(),
            restart: prefs.restart,
            vwoosh_cut: None,
            hurt_notes: None,
            kind_skins: None,
            art_atlases: Default::default(),
            quant_notes: None,
            ghost: None,
            rng: 0x9E37_79B9_7F4A_7C15,
            title,
            song_name: meta.song_name.clone(),
            artist: meta.artist.clone(),
            charter: meta.charter.clone(),
            note_style: note_style.clone(),
            sticker_pack: meta.play_data.sticker_pack.clone(),
            player: chars.player.clone(),
            difficulties,
            inst_offset_ms,
            strum_x,
            hold_alpha,
            prefs,
            subtitles,
            reset: false,
            scripts,
            script_started: [false; 2],
            video: None,
            video_key: None,
            video_fade: None,
            song_end_held: false,
            held: false,
            screen_paused: false,
            advance_dialogue: false,
            dialogue_cmd: None,
            script_flash: None,
            death_flash: None,
        })
    }

    /// The player died: open the game over screen. False if there's no stage
    /// to show it on (the plain game over screen is used then).
    pub fn start_death(&mut self, gfx: &mut Gfx, assets: &Assets, audio: &Audio, naughty: bool) -> bool {
        let _ = (assets, naughty);
        if self.world.is_none() {
            return false;
        }
        self.popups.clear();
        // Psych stops every tween and timer when the player dies.
        if self.world.as_ref().is_some_and(|w| w.psych) {
            self.scripts.stop_motion();
        }
        let st = |s: &crate::scripting::Scripts, f: &str| s.class_static_str("GameOverSubState", f).unwrap_or_default();
        // A converted Psych mod's `GameOverSubstate.characterName`: the player is
        // replaced by that character for the death, as Psych's game over does.
        let psych = |s: &crate::scripting::Scripts, f: &str| s.class_static_str("GameOverSubState", f).filter(|v| !v.trim().is_empty());
        // One of Psych's own dead characters named by a script: ours, framed as there.
        let mut built_in = None;
        if let (Some(id), Some(w)) = (psych(&self.scripts, "characterName"), self.world.as_mut()) {
            if w.chars[0].as_ref().is_some_and(|c| c.id != id) {
                if let Err(e) = w.swap_character(gfx, assets, 0, &id, None) {
                    let look = crate::psych::chart::dead_look(&id).filter(|_| w.psych);
                    match (look, crate::psych::base_alias(&id)) {
                        (Some(look), Some(ours)) => {
                            if w.chars[0].as_ref().is_some_and(|c| c.id != ours) {
                                if let Err(e) = w.swap_character(gfx, assets, 0, ours, None) {
                                    log::warn!("game over character {ours}: {e}");
                                }
                            }
                            let nene = w.chars[2].as_ref().is_some_and(|c| c.id == "nene");
                            built_in = Some((look, id == "pico-dead" && !nene));
                        }
                        _ => log::warn!("game over character {id}: {e}"),
                    }
                }
            }
        }
        let has_bf = self.world.as_ref().is_some_and(|w| w.chars[0].is_some());
        let mut cfg = crate::game_over::DeathCfg {
            music_suffix: st(&self.scripts, "musicSuffix"),
            blue_ball_suffix: st(&self.scripts, "blueBallSuffix"),
            anim_suffix: st(&self.scripts, "animationSuffix"),
            sound: psych(&self.scripts, "deathSoundName"),
            loop_music: psych(&self.scripts, "loopSoundName"),
            end_music: psych(&self.scripts, "endSoundName"),
            cam_from_feet: self.scripts.game_over_point("cameraFromFeet"),
            cam_speed: self.scripts.game_over_value("cameraSpeed").map(|v| v.f()),
            no_extras: self.scripts.game_over_value("extras").is_some_and(|v| !v.truthy()),
            ..Default::default()
        };
        if let Some((look, alone)) = built_in {
            cfg.cam_from_feet = Some(look);
            cfg.no_extras |= alone;
        }
        self.scripts.go_begin([0.0; 2]);
        if has_bf {
            let o = self.scripts.char_call(gfx, self.world.as_mut(), audio, 0, "getDeathCameraOffsets", vec![]);
            if let Value::Array(a) = &o {
                let a = a.borrow();
                cfg.cam_offsets = Some([a.first().map(|v| v.f()).unwrap_or(0.0), a.get(1).map(|v| v.f()).unwrap_or(0.0)]);
            }
            let z = self.scripts.char_call(gfx, self.world.as_mut(), audio, 0, "getDeathCameraZoom", vec![]);
            cfg.cam_zoom = (!z.is_null()).then(|| z.f());
            cfg.has_quote = !self.scripts.char_call(gfx, self.world.as_mut(), audio, 0, "getDeathQuote", vec![]).is_null();
        }
        let Some(w) = &mut self.world else { return false };
        let d = crate::game_over::GameOver::new(w, cfg);
        self.scripts.go_set_follow(d.follow);
        self.death = Some(d);
        self.scripts.rm_after(gfx, self.world.as_mut(), audio, "onGameOver", &crate::scripting::event(vec![]));
        // A video started by dying, over the game over screen (as in Psych before 1.0).
        if let Some(key) = self.scripts.state.video_request.take().filter(|_| self.prefs.video_cutscenes) {
            self.video_fade = None;
            match self.open_video(&key) {
                Ok(v) => self.video = Some(v),
                Err(e) => log::warn!("game over video {key}: {e}"),
            }
        }
        true
    }

    /// A video of the song's or mod's, by its key.
    fn open_video(&self, key: &str) -> Result<crate::video::Video, String> {
        let file = if key.contains('.') { key.to_owned() } else { format!("{key}.mp4") };
        let file = file.rsplit(':').next().unwrap_or(&file).trim_start_matches("videos/");
        let path = self.scripts.assets().shared("videos").join("videos").join(file);
        funkin_core::vfs::read(&path).map_err(|e| e.to_string()).and_then(crate::video::Video::open)
    }

    /// Drop the video over the game over screen; `false` if there's none.
    pub fn death_skip_video(&mut self) -> bool {
        self.video.take().is_some()
    }

    /// Run what the game over and its scripts asked of each other.
    fn death_pump(&mut self, gfx: &mut Gfx, audio: &Audio, assets: &Assets, mut reqs: Vec<crate::game_over::Req>) {
        use crate::game_over::Req;
        use crate::scripting::GoCmd;
        for _ in 0..16 {
            let (cmds, follow) = self.scripts.go_take();
            if reqs.is_empty() && cmds.is_empty() && follow.is_none() {
                break;
            }
            let Some(d) = self.death.as_mut() else { return };
            if let Some(p) = follow {
                d.follow = p;
            }
            let mut quote = false;
            for c in cmds {
                match c {
                    GoCmd::Music(v, force) => d.start_music(audio, assets, v, force, false),
                    GoCmd::Quote => quote = true,
                    GoCmd::ResetZoom => {
                        if let Some(w) = self.world.as_mut() {
                            d.reset_zoom(w);
                        }
                    }
                    GoCmd::BlueBall => d.blue_balled(audio, assets),
                }
            }
            let mut next = Vec::new();
            for r in std::mem::take(&mut reqs).into_iter().chain(quote.then_some(Req::Quote)) {
                match r {
                    Req::Play(name, restart, ignore) => self.scripts.char_play(gfx, self.world.as_mut(), audio, 0, &name, restart, ignore),
                    Req::Quote => {
                        let key = self.scripts.char_call(gfx, self.world.as_mut(), audio, 0, "getDeathQuote", vec![]);
                        if key.is_null() {
                            continue;
                        }
                        let ctl = self.scripts.go_ctl();
                        if let (Some(pcm), Some(d)) = (self.scripts.load_sound(self.world.as_mut(), audio, &key.to_string()), self.death.as_mut()) {
                            d.play_quote(audio, assets, &ctl, pcm, &mut next);
                        }
                    }
                }
            }
            reqs = next;
        }
    }

    /// How long the game over screen has been up.
    pub fn death_secs(&self) -> f64 {
        self.death.as_ref().map_or(0.0, |d| d.time as f64)
    }

    pub fn death_update(&mut self, gfx: &mut Gfx, dt: f32, audio: &Audio, assets: &Assets) -> crate::game_over::DeathAction {
        if self.video.as_mut().is_some_and(|v| v.update(dt, gfx, audio)) {
            self.video = None;
        }
        let (Some(d), Some(w)) = (&mut self.death, &mut self.world) else { return crate::game_over::DeathAction::None };
        let mut ctl = self.scripts.go_ctl();
        let added = self.scripts.go_added().to_vec();
        let mut reqs = Vec::new();
        let was_ending = ctl.is_ending;
        let action = d.update(dt, w, audio, assets, &mut ctl, &added, &mut reqs);
        let confirmed = ctl.is_ending && !was_ending;
        self.scripts.set_go_ctl(ctl);
        if confirmed {
            self.scripts.dispatch(gfx, self.world.as_mut(), audio, "rmRetry", crate::scripting::event(vec![]));
        }
        self.death_pump(gfx, audio, assets, reqs);
        self.scripts.death_tick(gfx, self.world.as_mut(), audio, dt as f64);
        self.death_pump(gfx, audio, assets, Vec::new());
        if let Some((_, _, t)) = &mut self.death_flash {
            *t += dt;
        }
        if let Some((c, d)) = self.scripts.camera_flash() {
            self.death_flash = Some((c, d, 0.0));
        }
        action
    }

    pub fn death_confirm(&mut self) {
        if let Some(d) = &mut self.death {
            d.confirm();
        }
    }

    /// Whether Back may leave the game over screen (`goBack`'s checks).
    pub fn death_can_go_back(&self) -> bool {
        let ctl = self.scripts.go_ctl();
        self.death.as_ref().is_none_or(|d| d.can_go_back(&ctl))
    }

    pub fn death_stop(&mut self, audio: &Audio) {
        if let Some(d) = &mut self.death {
            d.stop(audio);
        }
    }

    pub fn has_death(&self) -> bool {
        self.death.is_some()
    }

    pub fn draw_death(&self, gfx: &mut Gfx) {
        if let (Some(d), Some(w)) = (&self.death, &self.world) {
            d.draw(gfx, w, self.scripts.go_added());
            if let Some((c, d, t)) = self.death_flash {
                draw_flash(gfx, c, 1.0 - t / d.max(1e-3));
            }
        }
        if let Some(v) = &self.video {
            gfx.set_transform(Affine::IDENTITY);
            gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 1.0]);
            v.draw(gfx);
        }
    }

    /// `vwooshNotes`: from now on this scene only draws its notes leaving.
    pub fn into_ghost(&mut self) {
        self.ghost = Some(0.0);
    }

    /// Advance the vwoosh; false once the notes are gone.
    pub fn ghost_tick(&mut self, dt: f32) -> bool {
        match &mut self.ghost {
            Some(t) => {
                *t += dt;
                *t < 0.5
            }
            None => false,
        }
    }

    /// The leaving notes (both strumlines, on the HUD camera).
    pub fn draw_ghost(&self, gfx: &mut Gfx, skin: &NoteSkin) {
        for side in [1, 0] {
            if self.scripts.state.strum[side].cam < 3 {
                self.draw_strumline(gfx, skin, side);
            }
        }
    }

    /// Where the camera is headed (`cameraFollowPoint`).
    pub fn camera_follow(&self) -> Option<[f64; 2]> {
        self.world.as_ref().map(|w| w.camera.follow_point)
    }

    /// `iconP1.toggleOldIcon()` (the 9 key): Boyfriend's old icon, or back.
    pub fn toggle_old_icon(&mut self) {
        if let Some(old) = self.old_icon.take() {
            self.old_icon = self.icons[0].replace(old);
        }
    }

    /// `PlayState.zoomIntoResultsScreen`: the song is over and the results
    /// come next. Camera bops and tweens stop, the camera follows GF (BF with
    /// no GF, or the opponent when the opponent is GF) with lerp 0.05, aimed
    /// 350 px above and 20 px right of her middle, and the HUD and the whole
    /// screen fade out over 0.6 s; `update` then reports the song finished.
    pub fn zoom_into_results(&mut self) {
        self.results_zoom = Some(0.0);
        // cancelScrollSpeedTweens.
        let pos = self.song_pos;
        for t in &mut self.scroll {
            *t = ScrollTween::hold(t.at(pos));
        }
        let Some(w) = &mut self.world else { return };
        let target_dad = w.chars[1].as_ref().is_some_and(|c| c.id == "gf");
        let target_bf = w.chars[2].is_none() && !target_dad;
        let slot = if target_bf { 0 } else if target_dad { 1 } else { 2 };
        let cam = &mut w.camera;
        cam.zoom_rate = 0.0;
        cam.cancel_tweens();
        if let Some(c) = w.chars[slot].as_ref() {
            // `FlxCamera.follow(sprite)`: the sprite's midpoint.
            let [cw, ch] = c.actor.size();
            cam.follow_point = [(c.actor.x + cw / 2.0) as f64, (c.actor.y + ch / 2.0) as f64];
            cam.follow_rate = 0.05;
        }
        cam.target_offset[1] -= 350.0;
        cam.target_offset[0] += 20.0;
    }

    /// Whether the song is already fading into the results.
    pub fn zooming_into_results(&self) -> bool {
        self.results_zoom.is_some()
    }

    /// Fade the game camera in from black (after a retry).
    pub fn fade_in(&mut self, pixel: bool) {
        self.intro_fade = Some((0.0, pixel));
    }

    /// The global offset changed (pause menu): applies immediately.
    pub fn set_global_offset(&mut self, ms: f64) {
        self.offset_ms = self.inst_offset_ms + ms;
    }

    /// Botplay switched on or off mid-song (the - and = shortcut).
    pub fn set_botplay(&mut self, on: bool) {
        self.session.config.botplay = on;
    }

    /// Practice mode from the pause menu: no more deaths.
    pub fn set_practice(&mut self, on: bool) {
        self.session.config.practice = on;
    }

    pub fn practice(&self) -> bool {
        self.session.config.practice
    }

    /// RESET: die straight away (`PlayState`: health = HEALTH_MIN).
    pub fn reset_death(&mut self) {
        self.reset |= !self.scripts.state.no_reset;
    }

    fn layout(&self, _skin: &NoteSkin) -> ([[Option<f32>; MAX_KEY_COUNT]; 2], [f32; 2]) {
        let xpos = |side: usize, i: usize| self.lanes.as_ref().and_then(|l| l.xpos[side].get(i).copied()).unwrap_or(i as f32 * NOTE_SPACING);
        lane_layout(&self.prefs, self.keys, self.strum_x, &xpos)
    }

    /// The strumlines' y (`PlayState`): `STRUMLINE_Y_OFFSET` from the top, or
    /// in downscroll `height - strumline.height - STRUMLINE_Y_OFFSET - offsets[1]`,
    /// where the strumline's height is its receptors' hitbox height.
    ///
    /// With the time bar on, the receptors move away from it: their top at
    /// 50, or `height - 190` in downscroll (the bar is at the bottom then).
    fn strum_y(&self, skin: &NoteSkin) -> f32 {
        let (off, size) = self.lanes.as_ref().map_or((skin.strum_off, skin.strum_size), |l| (l.strum_off, l.strum_size));
        strum_y_of(&self.prefs, self.psych(), off, size)
    }

    /// A song converted from Psych Engine.
    fn psych(&self) -> bool {
        self.strum_x == PSYCH_STRUM_X
    }

    fn song_time(&self, audio: &Audio, at: Instant) -> f64 {
        // Until the audio thread picks the song up, hold at the start.
        if !audio.started(self.audio_id) {
            return self.start_ms + self.offset_ms;
        }
        audio.song_time_at(at) + self.offset_ms
    }

    pub fn key_down(&mut self, audio: &Audio, dir: NoteDirection, at: Instant) {
        if self.scripts.state.keys_locked {
            return;
        }
        if self.keys != 4 {
            return;
        }
        let t = self.song_time(audio, at);
        self.session.press(dir, t);
        self.keys_held[dir.index()] = true;
        self.key_events.push((dir.index(), true));
        self.strums[0][dir.index()] = StrumAnim::Press;
        self.strum_timer[0][dir.index()] = None;
    }

    pub fn key_up(&mut self, dir: NoteDirection) {
        if self.keys != 4 {
            return;
        }
        self.session.release(dir);
        self.key_events.push((dir.index(), false));
        self.keys_held[dir.index()] = false;
        self.strums[0][dir.index()] = StrumAnim::Static;
        self.strum_timer[0][dir.index()] = None;
    }

    /// A Psych song's dialogue is on screen.
    pub fn in_dialogue(&self) -> bool {
        self.scripts.state.psych_dialogue.is_some()
    }

    /// Dev-only `perform`: the keys a player would press or let go of right now
    /// (lane, pressed), skipping every `miss`th note (0: none).
    pub fn performer_keys(&self, miss: usize) -> Vec<(usize, bool)> {
        let pos = self.session.conductor.song_position;
        let line = &self.session.player;
        let mut out = vec![];
        for lane in 0..4 {
            let due = line.notes.iter().enumerate().skip(line.cursor()).take_while(|(_, n)| n.strum_time() <= pos).any(|(i, n)| {
                n.direction.index() == lane && !n.has_been_hit && !n.has_missed && !n.flags.ignore && !n.flags.hit_causes_miss && (miss == 0 || (i + 1) % miss != 0)
            });
            let held = self.keys_held[lane];
            if held && (due || !self.hold_active(0, lane, pos)) {
                out.push((lane, false));
            }
            if due {
                out.push((lane, true));
            }
        }
        out
    }

    /// Is a sustain currently being held in `lane` on `side` (0 = player)?
    fn hold_active(&self, side: usize, lane: usize, pos: f64) -> bool {
        let line = if side == 0 { &self.session.player } else { &self.session.opponent };
        line.notes[line.cursor()..]
            .iter()
            .take_while(|n| n.strum_time() <= pos)
            .any(|n| {
                n.direction.index() == lane
                    && n.hold.as_ref().is_some_and(|h| h.alive && h.hit_note && !h.missed_note)
            })
    }

    /// Girlfriend is singing a hold (hers, not its side's character's).
    fn gf_holding(&self, pos: f64) -> bool {
        [&self.session.player, &self.session.opponent].into_iter().any(|line| {
            line.notes[line.cursor()..].iter().take_while(|n| n.strum_time() <= pos).any(|n| {
                n.hold.as_ref().is_some_and(|h| h.alive && h.hit_note && !h.missed_note) && gf_sings(n)
            })
        })
    }

    /// Tell scripts about something in a lane.
    fn lane_event(&mut self, gfx: &mut Gfx, audio: &Audio, hook: &str, lane: usize) {
        let ev = crate::scripting::event(vec![("dir", Value::Int(lane as i64))]);
        self.scripts.dispatch(gfx, self.world.as_mut(), audio, hook, ev);
    }

    /// `unload`: the song is being left.
    pub fn unload_scripts(&mut self, gfx: &mut Gfx, audio: &Audio) {
        self.scripts.dispatch(gfx, self.world.as_mut(), audio, "rmUnload", crate::scripting::event(vec![]));
        // Their music and sounds end with the song.
        self.scripts.stop_sounds(audio);
        funkin_core::vfs::set_first(None);
    }

    /// `resume`: the pause menu closed and the song goes on.
    pub fn script_resume(&mut self, gfx: &mut Gfx, audio: &Audio) {
        self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onResume", crate::scripting::event(vec![]));
    }

    /// `hold_tick`: once per step of a hold's length while it's held.
    fn tick_holds(&mut self, gfx: &mut Gfx, audio: &Audio, pos: f64, step_ms: f64) {
        let mut due = Vec::new();
        for (side, line) in [&self.session.player, &self.session.opponent].into_iter().enumerate() {
            let from = line.cursor();
            for (i, n) in line.notes[from..].iter().enumerate().take_while(|(_, n)| n.strum_time() <= pos) {
                let Some(h) = n.hold.as_ref().filter(|h| h.alive && h.hit_note && !h.missed_note) else { continue };
                let all = (h.full_sustain_length / step_ms).round() as u32;
                let now = (((pos - n.strum_time()) / step_ms).floor() as u32 + 1).min(all);
                let told = self.hold_ticks.entry((side, from + i)).or_insert(0);
                due.extend((*told..now).map(|_| (side, from + i)));
                *told = now.max(*told);
            }
        }
        for (side, i) in due {
            // Psych's sustain pieces sing and light their arrow again, one a step.
            let suffix = self.note_suffix(side, i);
            if let Some(w) = self.world.as_mut().filter(|w| w.psych) {
                let n = &(if side == 0 { &self.session.player } else { &self.session.opponent }).notes[i];
                let lane = n.direction.index();
                self.strums[side][lane] = StrumAnim::Confirm { since: pos };
                self.strum_timer[side][lane] = (side == 1 || self.session.config.botplay).then_some(pos);
                let kind = n.data.kind.as_deref().unwrap_or_default();
                if !n.flags.no_animation && !self.scripts.note_kind_no_anim(kind) {
                    w.hold_tick(side == 0, n.direction, kind, gf_sings(n), suffix.as_deref());
                }
            }
            self.take_script_health();
            self.scripts.state.health = self.session.health;
            let ev = self.note_event_ref(side, i, None);
            self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onNoteHoldTick", ev);
        }
        // Each step of a trail that got away, once it's too late to hold.
        let late = pos - funkin_core::constants::HIT_WINDOW_MS;
        let mut gone = vec![];
        self.lost_trails.retain_mut(|(i, next, end)| {
            while *next < *end - step_ms * 0.5 && *next < late {
                gone.push(*i);
                *next += step_ms;
            }
            *next < *end - step_ms * 0.5
        });
        for i in gone {
            let ev = self.note_event_ref(0, i, None);
            self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onNoteHoldMiss", ev);
        }
    }

    /// The lanes scripts added: their keys hold, their receptors light up with
    /// hits, and where they are for the notes.
    fn update_extra_lanes(&mut self) {
        self.session.more_lanes = (self.keys, self.scripts.state.strum[0].extra.iter().filter(|x| x.like.is_some()).count());
        for side in 0..2 {
            let keys = self.keys;
            for l in 0..self.scripts.state.strum[side].extra.len() {
                let x = self.scripts.state.strum[side].extra[l].clone();
                if let (0, Some(k), Some(d)) = (side, x.key, NoteDirection::from_index(keys + l)) {
                    if self.scripts.state.keys_down.contains(&k) {
                        self.session.player.press_key(d);
                    } else {
                        self.session.player.release_key(d);
                    }
                }
                if let (0, Some(k), Some(d)) = (side, x.like, NoteDirection::from_index(keys + l)) {
                    let down = self.keys_held[k] && !self.session.config.botplay;
                    if down {
                        self.session.player.press_key(d);
                    } else {
                        self.session.player.release_key(d);
                    }
                    // Lit for as long as its key is down, like the lane it goes with.
                    if !self.session.config.botplay {
                        self.strum_timer[0][keys + l] = None;
                        let s = &mut self.strums[0][keys + l];
                        match (down, *s) {
                            (true, StrumAnim::Static) => *s = StrumAnim::Press,
                            (false, _) => *s = StrumAnim::Static,
                            _ => {}
                        }
                    }
                }
                let lit = match self.strums[side][keys + l] {
                    StrumAnim::Confirm { since } | StrumAnim::ConfirmHold { since } => Some(since),
                    _ => None,
                };
                let Some(a) = self.world.as_mut().and_then(|w| w.props.get_mut(x.sprite as usize)) else { continue };
                if a.no_picture() {
                    let at = [a.x, a.y, if a.visible { a.alpha } else { 0.0 }];
                    let e = &mut self.scripts.state.strum[side].extra[l];
                    (e.skin, e.at) = (true, at);
                    continue;
                }
                if lit != x.lit {
                    a.play(if lit.is_some() { "confirm" } else { "static" }, true, false);
                }
                // `centerOffsets` / `centerOrigin`: each pose about the middle of its box.
                let (b, f) = (a.unscaled_size(), a.frame_size());
                a.offset = Some([0, 1].map(|i| (f[i] - b[i] * a.scale[i]) / 2.0));
                a.origin = Some([f[0] / 2.0, f[1] / 2.0]);
                let e = &mut self.scripts.state.strum[side].extra[l];
                e.lit = lit;
                e.at = [a.x, a.y, if a.visible { a.alpha } else { 0.0 }];
            }
        }
    }

    /// A note on a lane a script added, in its own art (its top left corner on
    /// the lane's, a Psych sheet's 0.7 size) with its trail.
    fn draw_extra_note(&self, gfx: &mut Gfx, side: usize, idx: usize, sign: f32, px_per_ms: f32, alpha: f32) {
        let ss = &self.scripts.state.strum[side];
        let n = &(if side == 0 { &self.session.player } else { &self.session.opponent }).notes[idx];
        let Some(x) = ss.extra.get(n.direction.index() - self.keys) else { return };
        let ([lx, ly, la], pos) = (x.at, self.song_pos);
        let shown = |art: Option<&crate::scripting::NoteArt>, end: Option<bool>| {
            let (p, anims, play) = art?;
            let at = self.art_atlases.get(p)?.as_ref()?;
            let (_, prefix, fps) = anims.iter().find(|(n, ..)| end.map_or(Some(n) == play.as_ref(), |e| n.ends_with("end") == e))?;
            let s = at.prefix(prefix);
            let f = *s.frames.get((self.scene_time.max(0.0) * fps) as usize % s.frames.len().max(1))?;
            let w = at.frames.first()?.frame_w;
            Some((at, f, (w * 0.7).floor() / w))
        };
        let dist = |t: f64| ((t - pos) as f32) * px_per_ms;
        if let Some(h) = n.hold.as_ref().filter(|h| h.alive && !(h.hit_note && h.missed_note) && h.full_sustain_length > 0.0 && ss.hold_visible.get(&idx).copied().unwrap_or(true)) {
            let [ox, oy] = ss.trail_off.get(&idx).copied().unwrap_or_default().map(|o| o.unwrap_or(0.0));
            let a = alpha * la * ss.hold_alpha.get(&idx).copied().unwrap_or(self.hold_alpha);
            let (body, cap) = (shown(ss.trail_art.get(&idx), Some(false)), shown(ss.trail_art.get(&idx), Some(true)));
            // From the middle of its note to where the hold ends.
            let first = dist(n.strum_time()) + STRUMLINE_SIZE / 2.0;
            let end = first + h.full_sustain_length as f32 * px_per_ms;
            let last = (end - cap.map_or(0.0, |(at, f, s)| at.frames[f].h * s)).max(first);
            // While held it's cut at the middle of an arrow.
            let from = if h.hit_note { STRUMLINE_SIZE / 2.0 } else { f32::MIN };
            let base = if sign < 0.0 { ly + STRUMLINE_SIZE } else { ly } + oy;
            // From d0 to d1 along the trail: the body stretched (inside its
            // edges, so none of the clear pixels round it), the end cut to size.
            let mut part = |(at, f, s): (&crate::gfx::atlas::Atlas, usize, f32), d0: f32, d1: f32, body: bool| {
                let (near, f) = (d0.max(from), &at.frames[f]);
                if d1 <= near || a <= 0.0 {
                    return;
                }
                let src = if body { [f.x, f.y + 1.0, f.w, f.h - 2.0] } else { [f.x, f.y + (near - d0) / s, f.w, f.h - (near - d0) / s] };
                let (x0, x1) = (lx + ox, lx + ox + f.w * s);
                let (y0, y1) = (base + sign * near, base + sign * d1);
                gfx.quad(at.texture, src, [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], [1.0, 1.0, 1.0, a]);
            };
            if let Some(b) = body {
                // A little under the end, so no seam shows where they meet.
                part(b, first, (last + 2.0).min(end), true);
            }
            if let Some(c) = cap {
                part(c, last, end, false);
            }
        }
        if n.has_been_hit || !ss.note_visible.get(&idx).copied().unwrap_or(true) {
            return;
        }
        if let Some((at, f, s)) = shown(ss.note_art.get(&idx), None) {
            let [ox, oy] = ss.note_off.get(&idx).copied().unwrap_or_default();
            let [sx, sy] = ss.note_scale.get(&idx).copied().unwrap_or([s; 2]);
            let (w, h) = (at.frames[f].frame_w * sx, at.frames[f].frame_h * sy);
            let a = alpha * la * ss.note_alpha.get(&idx).copied().unwrap_or(1.0);
            let y = ly + oy + ss.dy.get(&idx).copied().unwrap_or(0.0) + sign * dist(n.strum_time());
            at.draw_centered_xf(gfx, f, lx + ox + w / 2.0, y + h / 2.0, sx, sy, ss.note_angle.get(&idx).copied().unwrap_or(0.0), [1.0, 1.0, 1.0, a]);
        }
    }

    /// `Strumline.playNoteSplash` + `NoteSplash.play`: a random variant at a
    /// slightly varied framerate; at the cap, a random splash is reused.
    fn play_note_splash(&mut self, skin: &NoteSkin, lane: usize, pos: f64) {
        if !self.prefs.note_splashes {
            return;
        }
        let Some(sp) = &skin.splash else { return };
        let (n, fps0, var) = (sp.anims[lane % 4].len(), sp.framerate, sp.variance);
        if n == 0 {
            return;
        }
        let variant = (self.rand() % n as u64) as usize;
        let fps = (fps0 + self.rand_int(-var, var)).max(1.0);
        self.add_splash(sp, 0, Splash { lane, variant, fps, since: pos, quant: self.quant_hit[0][lane], art: None });
    }

    fn add_splash(&mut self, sp: &SplashSkin, side: usize, new: Splash) {
        let pos = self.song_pos;
        // Finished splashes are killed (`onAnimationFinished`).
        self.splashes[side].retain(|s| s.anim(sp).is_some_and(|a| ((pos - s.since) / 1000.0) as f32 <= a.duration(s.fps)));
        if self.splashes[side].len() < NOTE_SPLASH_CAP {
            self.splashes[side].push(new);
        } else {
            let i = (self.rand() % NOTE_SPLASH_CAP as u64) as usize;
            self.splashes[side][i] = new;
        }
    }

    /// Splashes scripts built (`constructNoteSplash` + `playAnimation`).
    fn take_script_splashes(&mut self, skin: &NoteSkin) {
        let new = std::mem::take(&mut self.scripts.state.new_splashes);
        let Some(sp) = &skin.splash else { return };
        if !self.prefs.note_splashes {
            return;
        }
        for (side, id) in new {
            let Some(p) = self.scripts.state.proxies.get(id) else { continue };
            let Some(ra) = p.played_anim() else { continue };
            let anim = if ra.indices.is_empty() {
                sp.atlas.prefix(&ra.prefix)
            } else {
                sp.atlas.indices(&ra.prefix, &ra.indices.iter().map(|&i| i as i32).collect::<Vec<_>>())
            };
            if anim.frames.is_empty() {
                continue;
            }
            let fps = (p.fps.unwrap_or(ra.fps) as f32).max(1.0);
            let art = SplashArt {
                anim,
                x: p.num("x").unwrap_or(0.0) as f32,
                y: p.num("y").unwrap_or(0.0) as f32,
                off: [p.offset[0] as f32, p.offset[1] as f32],
                scale: p.scale as f32,
            };
            let since = self.song_pos;
            self.add_splash(sp, side & 1, Splash { lane: 0, variant: 0, fps, since, quant: self.quant_hit[side & 1][0], art: Some(art) });
        }
    }

    /// What strumline scripts asked for since last frame (multikey's input
    /// handler: key presses, receptor animations, hits and ghost misses).
    fn apply_strum_actions(&mut self, skin: &NoteSkin, events: &mut Vec<PlayEvent>) {
        use crate::scripting::StrumAction;
        let pos = self.song_pos;
        for a in std::mem::take(&mut self.scripts.state.strum_actions) {
            match a {
                StrumAction::Key(side, lane, down) => {
                    let Some(d) = NoteDirection::from_index(lane) else { continue };
                    if side == 0 {
                        if down {
                            self.session.player.press_key(d);
                        } else {
                            self.session.player.release_key(d);
                        }
                        self.keys_held[lane] = down;
                    }
                }
                StrumAction::Anim(side, lane, k) => {
                    if lane < MAX_KEY_COUNT {
                        self.strums[side & 1][lane] = match k {
                            0 => StrumAnim::Static,
                            1 => StrumAnim::Press,
                            _ => StrumAnim::Confirm { since: pos },
                        };
                        self.strum_timer[side & 1][lane] = None;
                    }
                }
                StrumAction::Splash(side, lane) => {
                    if side == 0 {
                        self.play_note_splash(skin, lane, pos);
                    }
                }
                StrumAction::Hit(idx, t) => self.session.script_note_hit(idx, t, events),
                StrumAction::GhostMiss(lane, has) => {
                    if let Some(d) = NoteDirection::from_index(lane) {
                        self.session.script_ghost_miss(d, has, events);
                    }
                }
                StrumAction::ApplyNotes(side, notes) => {
                    let keys = self.keys;
                    self.session.apply_note_data(side == 0, notes.into_iter().map(|n| {
                        let f = note_flags(&n);
                        (n, f)
                    }).collect(), keys);
                    self.incoming[side & 1] = 0;
                    // The strumline's `noteData` follows its new notes, so
                    // `event.note.noteData` is the note that was hit.
                    if self.script_started[0] {
                        self.build_side_note_data(side & 1);
                    }
                }
            }
        }
        if std::mem::take(&mut self.scripts.state.input_taken) {
            self.session.clear_inputs();
        }
    }

    /// The lanes' look: the note style's own, then whatever its script and the
    /// strumline scripts change (scales, offsets, animations, hold columns, x).
    fn build_lanes(&mut self, gfx: &mut Gfx, audio: &Audio, skin: &NoteSkin) -> Lanes {
        let keys = self.keys;
        let mut ln = Lanes {
            note_frames: (0..MAX_KEY_COUNT).map(|l| skin.note_frames[l % 4]).collect(),
            note_h: vec![],
            note_scale: skin.note_scale,
            statics: (0..MAX_KEY_COUNT).map(|l| skin.statics[l % 4].clone()).collect(),
            presses: (0..MAX_KEY_COUNT).map(|l| skin.presses[l % 4].clone()).collect(),
            confirms: (0..MAX_KEY_COUNT).map(|l| skin.confirms[l % 4].clone()).collect(),
            strum_scale: skin.strum_scale,
            strum_off: skin.strum_off,
            strum_size: skin.strum_size,
            hold_scale: skin.hold_scale,
            hold_off: skin.hold_off,
            nudge: NOTE_NUDGE,
            pixel: 1.0,
            hold_u: (0..MAX_KEY_COUNT).map(|l| skin.hold_u[l % 4]).collect(),
            xpos: [0, 1].map(|s| (0..keys).map(|l| l as f32 * NOTE_SPACING * self.scripts.state.strum[s].spacing).collect()),
        };
        if self.psych() {
            (ln.strum_off, ln.strum_size) = psych_box(skin.strum_off, skin.strum_size, skin.strum_art);
        }
        if skin.hold_pixel && self.psych() {
            // Psych's pixel arrows and notes share their left edge, whatever
            // their size, with the trail down the note's middle.
            let k = Some(self.scripts.state.pixel_size / 6.0).filter(|k| *k > 0.0).unwrap_or(1.0);
            ln.pixel = k;
            ln.note_scale *= k;
            ln.strum_scale *= k;
            ln.hold_scale *= k;
            ln.strum_size = (ln.strum_size.0 * k, ln.strum_size.1 * k);
            ln.strum_off[0] = -RECEPTOR_INITIAL_OFFSET;
            let w = ln.note_frames.first().and_then(|&f| skin.notes.frames.get(f)).map_or(0.0, |f| f.frame_w) * ln.note_scale;
            ln.nudge = STRUMLINE_SIZE / 2.0 - w / 2.0;
            ln.hold_off[0] = ln.nudge;
        }
        self.scripts.state.hold_tex = Some(skin.hold);
        let splash_size = skin.splash.as_ref().and_then(|sp| sp.atlas.frames.first()).map_or((0.0, 0.0), |f| (f.frame_w, f.frame_h));
        let look = |sp: &SplashSkin, s: f32| crate::scripting::SplashLook { fps: sp.framerate, variance: sp.variance, size: [splash_size.0 * s, splash_size.1 * s], scale: s };
        self.scripts.state.splash_look = skin.splash.as_ref().map(|sp| look(sp, sp.scale));
        if self.scripts.lanes_scripted() {
            macro_rules! ns {
                ($m:expr, $a:expr) => {
                    self.scripts.note_style_override(gfx, self.world.as_mut(), audio, $m, $a)
                };
            }
            macro_rules! st {
                ($side:expr, $m:expr, $a:expr) => {
                    self.scripts.strum_override(gfx, self.world.as_mut(), audio, $side, $m, $a)
                };
            }
            let num = |v: Option<Value>| v.map(|v| v.f() as f32).filter(|f| f.is_finite());
            let pair = |v: Option<Value>| match v {
                Some(Value::Array(a)) => {
                    let a = a.borrow();
                    (a.len() >= 2).then(|| [a[0].f() as f32, a[1].f() as f32])
                }
                _ => None,
            };
            if let Some(v) = num(ns!("getNoteScale", vec![])) {
                ln.note_scale = v;
            }
            if let Some(v) = num(ns!("getStrumlineScale", vec![])) {
                ln.strum_scale = v;
            }
            if let Some(v) = num(ns!("fetchHoldNoteScale", vec![])) {
                ln.hold_scale = v;
            }
            if let Some(v) = pair(ns!("getStrumlineOffsets", vec![])) {
                ln.strum_off = v;
            }
            if let Some(v) = pair(ns!("getHoldNoteOffsets", vec![])) {
                ln.hold_off = v;
            }
            if let (Some(sp), Some(s)) = (&skin.splash, num(ns!("getSplashScale", vec![]))) {
                self.scripts.state.splash_look = Some(look(sp, s));
            }
            if let Some(f) = skin.strum.frames.first() {
                ln.strum_size = (f.frame_w * ln.strum_scale, f.frame_h * ln.strum_scale);
            }
            // Receptor animations (`getStrumlineAnimationData`: static, press, confirm).
            for lane in 0..keys {
                let Some(Value::Array(a)) = ns!("getStrumlineAnimationData", vec![Value::Int(lane as i64)]) else { continue };
                for d in a.borrow().iter() {
                    let name = d.field("name").map(|v| v.to_string()).unwrap_or_default();
                    let Some(prefix) = d.field("prefix").and_then(|v| v.as_str().map(str::to_owned)) else { continue };
                    let an = skin.strum.prefix(&prefix);
                    if an.frames.is_empty() {
                        continue;
                    }
                    match name.as_str() {
                        "static" => ln.statics[lane] = an,
                        "press" => ln.presses[lane] = an,
                        "confirm" => ln.confirms[lane] = an,
                        _ => {}
                    }
                }
            }
            // Notes: the style's `buildNoteAnimations`, then the animation the
            // strumline's `buildNoteSprite` plays for each lane.
            let rec = self.scripts.new_proxy();
            ns!("buildNoteAnimations", vec![rec.clone()]);
            let named: Vec<(String, String)> = self.scripts.proxy_of(&rec).map(|p| p.anims.iter().map(|a| (a.name.clone(), a.prefix.clone())).collect()).unwrap_or_default();
            if !named.is_empty() {
                for lane in 0..keys {
                    let Some(sprite) = st!(0, "buildNoteSprite", vec![lane_note(lane, 0.0)]) else { break };
                    let played = self.scripts.proxy_of(&sprite).and_then(|p| p.played.clone());
                    let Some(prefix) = played.and_then(|n| named.iter().rev().find(|(a, _)| *a == n).map(|(_, p)| p.clone())) else { continue };
                    if let Some(&f) = skin.notes.prefix(&prefix).frames.first() {
                        ln.note_frames[lane] = f;
                    }
                }
            }
            // Hold trails: the columns `buildHoldNoteSprite` maps (`setUVTData`).
            for lane in 0..keys {
                let Some(sprite) = st!(0, "buildHoldNoteSprite", vec![lane_note(lane, 1000.0)]) else { break };
                if let Some(uv) = self.scripts.proxy_of(&sprite).and_then(|p| p.uvs.clone()) {
                    if uv.len() >= 12 {
                        ln.hold_u[lane] = [uv[0] as f32, uv[2] as f32, uv[8] as f32, uv[10] as f32];
                    }
                }
            }
            for side in 0..2 {
                for lane in 0..keys {
                    if let Some(v) = num(st!(side, "getXPos", vec![Value::Int(lane as i64)])) {
                        ln.xpos[side][lane] = v;
                    }
                }
            }
            log::info!("{keys} lanes from scripts: note scale {}, notes {:?}", ln.note_scale, ln.note_frames);
        }
        ln.note_h = ln.note_frames.iter().map(|&f| skin.notes.frames.get(f).map_or(0.0, |fr| fr.frame_h) * ln.note_scale).collect();
        ln
    }

    fn rand(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    fn rand_int(&mut self, lo: i32, hi: i32) -> f32 {
        (lo + (self.rand() % (hi - lo + 1) as u64) as i32) as f32
    }

    fn rand_float(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (self.rand() >> 40) as f32 / (1u64 << 24) as f32 * (hi - lo)
    }

    /// `applyScore` with `isComboBreak`: a broken combo of 10+ shows "000".
    fn combo_break(&mut self, gfx: &Gfx, skin: &NoteSkin) {
        if self.popup_combo >= 10 {
            self.display_combo(gfx, skin, 0);
        }
        self.popup_combo = 0;
    }

    /// `PopUpStuff.displayRating`.
    fn display_rating(&mut self, skin: &NoteSkin, j: Judgement) {
        let idx = match j {
            Judgement::Sick => 0,
            Judgement::Good => 1,
            Judgement::Bad => 2,
            Judgement::Shit | Judgement::Miss => 3,
        };
        let tex = skin.ratings[idx];
        let (w, h) = skin.rating_sizes[idx];
        let psych = self.world.as_ref().is_some_and(|w| w.psych);
        // Psych's sizes: 0.7, or 0.85 of its pixel zoom.
        let scale = if psych { if skin.popup_pixel { 5.1 } else { 0.7 } } else { skin.rating_scale };
        let (raw_h, w, h) = (h, (w * scale).abs(), (h * scale).abs());
        let vy = -self.rand_int(140, 175);
        let vx = -self.rand_int(0, 10);
        let off = self.scripts.state.popup_offsets;
        let so = skin.rating_off[idx];
        let (x, y) = (VIEW_W * 0.474 - w / 2.0 + off[0] + so[0], VIEW_H * 0.45 - 60.0 - h / 2.0 + off[1] + so[1]);
        // Its corner in Psych: centred before it's scaled, then 60 up.
        let (x, y) = if psych { (VIEW_W * 0.35 - 40.0 + off[0], (VIEW_H - raw_h) / 2.0 - 60.0 + off[1]) } else { (x, y) };
        self.popups.push(Popup {
            tex,
            scale,
            x,
            y,
            vx,
            vy,
            ay: 550.0,
            age: 0.0,
            delay: (self.beat_ms * 0.001) as f32,
            pixel: skin.popup_pixel,
        });
    }

    /// `PopUpStuff.displayCombo`: at least three digits, ones digit rightmost.
    fn display_combo(&mut self, gfx: &Gfx, skin: &NoteSkin, combo: u32) {
        let psych = self.world.as_ref().is_some_and(|w| w.psych);
        let mut digits = Vec::new();
        let mut c = combo;
        while c != 0 {
            digits.push((c % 10) as usize);
            c /= 10;
        }
        while digits.len() < 3 {
            digits.push(0);
        }
        let off = self.scripts.state.popup_offsets;
        let count = digits.len();
        for (i, d) in digits.into_iter().enumerate() {
            let ay = if psych { self.rand_int(200, 300) } else { self.rand_int(250, 300) };
            let vy = -if psych { self.rand_int(140, 160) } else { self.rand_int(130, 150) };
            let vx = self.rand_float(-5.0, 5.0);
            let (scale, x, y) = (skin.digit_scale, VIEW_W * 0.507 - 36.0 * (i + 1) as f32 - 65.0 + off[0] + skin.digit_off[d][0], VIEW_H * 0.44 + off[1] + skin.digit_off[d][1]);
            let (scale, x, y) = if psych {
                // Psych's: 43 apart from the left, centred before they're scaled, then 80 down.
                let h = gfx.texture_size(skin.digits[d]).1;
                (if skin.popup_pixel { 6.0 } else { 0.5 }, VIEW_W * 0.35 - 90.0 + 43.0 * (count - 1 - i) as f32 + off[0], (VIEW_H - h) / 2.0 + 80.0 + off[1])
            } else {
                (scale, x, y)
            };
            self.popups.push(Popup {
                tex: skin.digits[d],
                scale,
                x,
                y,
                vx,
                vy,
                ay,
                age: 0.0,
                delay: (self.beat_ms * 0.002) as f32,
                pixel: skin.popup_pixel,
            });
        }
    }

    fn miss_sound(&mut self, skin: &NoteSkin, audio: &Audio, lo: f32, hi: f32) {
        if skin.miss_sfx.is_empty() {
            return;
        }
        let r = self.rand();
        let pcm = skin.miss_sfx[(r % skin.miss_sfx.len() as u64) as usize].clone();
        let vol = lo + (hi - lo) * ((r >> 32) % 1000) as f32 / 1000.0;
        audio.play_sfx(pcm, vol);
    }

    /// `PlayAnimation` with `force` sets the character's `tempVocals`: a muted
    /// player voice comes back for that animation, and goes quiet again when
    /// it finishes (another animation starting first leaves it on).
    fn start_temp_vocals(&mut self, i: usize) {
        let m = self.session.events[i].value_as_struct("anim");
        let force = m.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
        let target = m.get("target").and_then(|v| v.as_str()).unwrap_or("boyfriend");
        // Only the player's voice is ever muted (the opponent's stays at 1).
        if !force || crate::world::char_slot(target) != Some(0) {
            return;
        }
        if self.player_voices.first().is_some_and(|t| t.volume() == 0.0) {
            self.set_player_vocals(1.0);
            self.temp_vocals = self.world.as_ref().and_then(|w| w.char_anim(0)).map(|(a, _)| a);
            log::debug!("tempVocals: player voice on for {:?}", self.temp_vocals);
        }
    }

    fn update_temp_vocals(&mut self) {
        let Some(anim) = &self.temp_vocals else { return };
        match self.world.as_ref().and_then(|w| w.char_anim(0)) {
            Some((cur, done)) if cur == *anim && !done => {}
            Some((cur, true)) if cur == *anim => {
                if self.player_voices.first().is_some_and(|t| t.volume() == self.player_vocal_volume) {
                    log::debug!("tempVocals: {anim} finished, player voice off");
                    self.set_player_vocals(0.0);
                }
                self.temp_vocals = None;
            }
            _ => self.temp_vocals = None,
        }
    }

    /// `sound.music_track.volume` and its fades, on the instrumental.
    fn apply_music_volume(&mut self, dt: f32) {
        let was = self.inst_scale;
        if let Some(v) = self.scripts.state.music_volume_set.take() {
            self.inst_scale = v;
            self.inst_fade = None;
        }
        if let Some((from, to, dur)) = self.scripts.take_music_fade() {
            self.inst_fade = Some([from.unwrap_or(self.inst_scale), to, 0.0, dur]);
        }
        if let Some([from, to, t, dur]) = &mut self.inst_fade {
            *t += dt;
            let k = if *dur > 0.0 { (*t / *dur).min(1.0) } else { 1.0 };
            self.inst_scale = (*from + (*to - *from) * k).clamp(0.0, 1.0);
            if k >= 1.0 {
                self.inst_fade = None;
            }
        }
        if self.inst_scale != was {
            self.scripts.state.music_volume = Some(self.inst_scale);
            if let Some(inst) = self.song_tracks.first() {
                inst.set_volume(self.inst_base * self.inst_scale);
            }
        }
    }

    /// `song.voices_volume`: both sides' voices, a muted one staying muted.
    fn apply_voices_volume(&mut self) {
        if let Some([player, opponent]) = self.scripts.state.voices_off.filter(|v| *v != self.voices_off) {
            self.voices_off = [player, opponent];
            self.player_voices.iter().for_each(|t| t.set_muted(player));
            self.opponent_voices.iter().for_each(|t| t.set_muted(opponent));
        }
        let Some(v) = self.scripts.state.voices_volume.filter(|v| *v != self.voices_scale) else { return };
        let on = self.player_voices.first().is_some_and(|t| t.volume() > 0.0) || self.player_vocal_volume == 0.0;
        self.voices_scale = v;
        self.player_vocal_volume = self.voices_base[0] * v;
        if on {
            self.set_player_vocals(1.0);
        }
        for t in &self.opponent_voices {
            t.set_volume(self.voices_base[1] * v);
        }
    }

    fn set_player_vocals(&self, v: f32) {
        if v == 0.0 && self.scripts.state.keep_voices {
            return;
        }
        for t in &self.player_voices {
            t.set_volume(v * self.player_vocal_volume);
        }
    }

    /// What each step since the last frame does: dances, camera bops, scripts.
    fn run_steps(&mut self, gfx: &mut Gfx, audio: &Audio) {
        let step = self.session.conductor.current_step;
        if let Some(w) = &mut self.world {
            if self.last_step == i64::MIN {
                self.last_step = step - 1;
            }
            let from = (self.last_step + 1).max(step - 16);
            for s in from..=step {
                w.on_step(s);
                let st = &mut self.scripts.state;
                st.step = s;
                st.beat = s.div_euclid(4);
                let ev = |s: i64| crate::scripting::event(vec![("step", Value::Int(s)), ("beat", Value::Int(s.div_euclid(4)))]);
                self.scripts.dispatch(gfx, Some(&mut *w), audio, "onStepHit", ev(s));
                if s.rem_euclid(4) == 0 {
                    self.scripts.dispatch(gfx, Some(&mut *w), audio, "onBeatHit", ev(s));
                }
                // Psych aims the camera again at every section, moved or not,
                // until the song ends (a cutscene has the camera then).
                self.camera_was.get_or_insert(w.camera.follow_point);
                if s >= 0 && s.rem_euclid(16) == 0 && !self.song_end_held && w.refocus() {
                    self.camera_moved = true;
                }
            }
        }
    }

    pub fn update(&mut self, gfx: &mut Gfx, audio: &Audio, skin: &NoteSkin) -> PlayOutcome {
        self.seed_hud_rects(gfx, skin);
        if self.hurt_notes.is_none() {
            let any = [&self.session.player, &self.session.opponent].iter().any(|l| l.notes.iter().any(|n| n.data.kind() == Some(HURT_NOTE)));
            self.hurt_notes = Some(if any {
                let h = crate::notestyle::psych_hurt_notes(gfx, self.scripts.assets());
                if h.is_none() {
                    log::warn!("Hurt Notes: no psych/images/noteSkins/NOTE_assets (download the game files again); drawn as plain notes");
                }
                h
            } else {
                None
            });
        }
        for side in 0..2 {
            let st = &self.scripts.state.strum[side];
            let paths: Vec<std::path::PathBuf> = st.note_art.values().chain(st.trail_art.values()).map(|a| a.0.clone()).filter(|p| !self.art_atlases.contains_key(p)).collect();
            for p in paths {
                let at = crate::gfx::atlas::Atlas::load(gfx, &p).map_err(|e| log::warn!("note art: {e}")).ok();
                self.art_atlases.insert(p, at);
            }
        }
        if self.kind_skins.is_none() {
            let mut map = std::collections::HashMap::new();
            for (kind, style) in self.scripts.note_kind_styles() {
                let used = [&self.session.player, &self.session.opponent].iter().any(|l| l.notes.iter().any(|n| n.data.kind() == Some(kind.as_str())));
                let exists = funkin_core::vfs::exists(&self.scripts.assets().root().join("skins").join(&style).join("skin.json"));
                if !used || !exists || style == skin.id {
                    continue;
                }
                match NoteSkin::load(gfx, self.scripts.assets(), &style) {
                    Ok(s) => {
                        map.insert(kind, s);
                    }
                    Err(e) => log::warn!("note kind {kind}: note style {style}: {e}"),
                }
            }
            self.kind_skins = Some(map);
        }
        if self.quant_notes.is_none() {
            // Pixel note styles keep their own notes.
            // (The player's own note skin is recoloured as it is.)
            self.quant_notes = Some(if self.prefs.quant_notes && !skin.hold_pixel && self.prefs.skin_override.is_none() {
                let q = crate::notestyle::psych_rgb_notes(gfx, self.scripts.assets());
                if q.is_none() {
                    log::warn!("Quant Notes: no psych/images/noteSkins/NOTE_assets (download the game files again)");
                }
                q
            } else {
                None
            });
        }
        if self.scripts.state.screen_pauses {
            return self.update_under_screen(gfx, audio, skin);
        }
        if std::mem::take(&mut self.screen_paused) && !self.held {
            audio.set_paused(false);
        }
        let now = Instant::now();
        // `song.time = x`: a script holds the song there for this frame.
        self.song_pos = self.scripts.state.song_time_set.take().unwrap_or_else(|| self.song_time(audio, now));
        let pos = self.song_pos;

        // Countdown (beats -4..-1 before the song starts).
        if pos < 0.0 {
            let beat = (pos / self.beat_ms).floor() as i64;
            if beat != self.last_countdown_beat && (-4..=-1).contains(&beat) {
                self.last_countdown_beat = beat;
                let step = (beat + 4) as usize;
                // A script cancelling a step (`pauseCountdown`) stops the rest.
                if !self.countdown_paused {
                    if let Some(s) = &skin.countdown_sfx[step] {
                        audio.play_sfx(s.clone(), 0.6);
                    }
                    self.countdown_shown = (step > 0).then_some((step - 1, pos));
                    self.scripts.state.countdown_picture = step.checked_sub(1);
                    self.scripts.state.hud[crate::scripting::HUD_COUNTDOWN] = Default::default();
                    let name = ["THREE", "TWO", "ONE", "GO"][step];
                    let ev = crate::scripting::event(vec![("step", Value::str(name))]);
                    self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onCountdownStep", ev.clone());
                    if ev.field("eventCanceled").is_some_and(|v| v.truthy()) {
                        self.countdown_paused = true;
                    }
                }
            }
        } else if (-4..=-1).contains(&self.last_countdown_beat) && !self.countdown_paused {
            // countdownStep == AFTER.
            self.last_countdown_beat = 0;
            self.scripts.state.countdown_picture = None;
            let ev = crate::scripting::event(vec![("step", Value::str("AFTER"))]);
            self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onCountdownEnd", ev);
        }

        self.apply_voices_volume();
        self.update_temp_vocals();
        let mut events = std::mem::take(&mut self.events);
        if self.lanes.is_none() {
            self.lanes = Some(self.build_lanes(gfx, audio, skin));
        }
        self.apply_strum_actions(skin, &mut events);
        self.update_extra_lanes();
        self.session.update(pos, &mut events);
        // Psych's steps, beats and sections come before that frame's notes and events.
        if self.world.as_ref().is_some_and(|w| w.psych) {
            self.run_steps(gfx, audio);
        }
        let mut outcome = PlayOutcome::Running;
        if std::mem::take(&mut self.reset) {
            outcome = PlayOutcome::Died;
        }
        let botplay = self.session.config.botplay;
        let step_ms = self.session.conductor.step_length_ms();
        for e in events.drain(..) {
            match e {
                PlayEvent::NoteHit { side, index, direction, judgement, combo_count, score, health_change, combo_break, scoreable, timing_ms } => {
                    let s = if side == Side::Player { 0 } else { 1 };
                    let lane = direction.index();
                    self.strums[s][lane] = StrumAnim::Confirm { since: pos };
                    let line = if s == 0 { &self.session.player } else { &self.session.opponent };
                    self.quant_hit[s][lane] = self.quant_of(line.notes[index].strum_time());
                    // A `first_hit` stage's camera bop starts with the first note.
                    // (in Psych, the opponent's first note).
                    if let Some(w) = self.world.as_mut().filter(|w| !w.psych || s == 1) {
                        w.camera.bops_started = true;
                    }
                    // playConfirm: the opponent (and botplay) release after a timer.
                    self.strum_timer[s][lane] = (s == 1 || botplay).then_some(pos);
                    let line = if s == 0 { &self.session.player } else { &self.session.opponent };
                    // The Note Splashes pref also hides hold covers and their end splash.
                    // A trail too short to show from behind its note, or hidden by a script, gets no cover.
                    let least = if self.world.as_ref().is_some_and(|w| w.psych) { STRUMLINE_SIZE as f64 / 2.0 / (PIXELS_PER_MS * self.scroll[s].at(pos)).abs().max(1e-3) } else { 0.0 };
                    let shown = self.scripts.state.strum[s].hold_visible.get(&index).copied().unwrap_or(true);
                    if self.keys == 4 && lane < 4 && self.prefs.note_splashes && shown && line.notes[index].hold.as_ref().is_some_and(|h| h.full_sustain_length > least) {
                        self.covers[s][lane] = Some(Cover { phase: CoverPhase::Start, since: pos });
                    }
                    let line = if s == 0 { &self.session.player } else { &self.session.opponent };
                    let kind = line.notes[index].data.kind.clone().unwrap_or_default();
                    let psych = self.world.as_ref().is_some_and(|w| w.psych);
                    // Opponent and botplay hits are a 'perfect' with nothing to score.
                    let jname = judgement.map_or("perfect", |j| ["sick", "good", "bad", "shit", "miss"][j as usize]);
                    let rated = judgement.map_or("sick", |_| jname);
                    self.scripts.state.note_ratings.insert((side as u64) << 32 | index as u64, Value::str(rated));
                    let params = line.notes[index].data.params.clone();
                    // A script gave this note its own health.
                    let health_change = self.scripts.state.strum[s].hit_health.get(&index).copied().filter(|_| scoreable).unwrap_or(health_change);
                    // goodNoteHit's HitNoteScriptEvent: `doesNotesplash` only on a sick.
                    self.event_extra = vec![
                        ("healthChange", Value::Float(health_change)),
                        ("score", Value::Float(score as f64)),
                        ("isComboBreak", Value::Bool(combo_break)),
                        ("comboCount", Value::Int(combo_count as i64)),
                        ("hitDiff", Value::Float(timing_ms as f64)),
                        // (Psych's botplay hits are all sicks.)
                        ("doesNotesplash", Value::Bool(judgement == Some(Judgement::Sick) || (s == 0 && botplay && judgement.is_none() && psych))),
                        ("playSound", Value::Bool(true)),
                    ];
                    let ev = self.note_script(gfx, audio, "onNoteHit", Some((s, index)), &kind, direction, s == 0, Some(jname), &params);
                    let cancelled = ev.field("eventCanceled").is_some_and(|v| v.truthy());
                    let plain = self.scripts.state.note_flag_vals.get(&(index as u64, "noSplash".to_owned())).is_some_and(|v| v.truthy());
                    if s == 0 && !plain && lane < self.keys && !cancelled && ev.field("doesNotesplash").is_some_and(|v| v.truthy()) {
                        let lane_v = vec![Value::Int((lane % 4) as i64)];
                        if self.scripts.strum_override(gfx, self.world.as_mut(), audio, 0, "playNoteSplash", lane_v).is_none() {
                            self.play_note_splash(skin, lane, pos);
                        }
                    }
                    // BaseCharacter.onNoteHit: GF cheers a sick/good combo, or
                    // reacts to a bad/shit dropping one.
                    let ev_judgement = ev.field("judgement").map(|v| v.to_string()).unwrap_or_default();
                    let ev_combo = ev.field("comboCount").map_or(combo_count as i64, |v| v.i()).max(0) as u32;
                    if let (Some(w), true) = (&mut self.world, judgement.is_some()) {
                        if s == 0 && !cancelled {
                            if let Some(gf) = w.char_mut(CharType::Gf) {
                                match ev_judgement.as_str() {
                                    "sick" | "good" => gf.combo(ev_combo),
                                    _ => gf.combo_drop(ev_combo),
                                }
                            }
                        }
                    }
                    if s == 0 && !cancelled {
                        self.set_player_vocals(1.0);
                        if judgement.is_some() && scoreable {
                            // goodNoteHit: applyScore and popUpScore with the event's values.
                            let j = match ev_judgement.as_str() {
                                "sick" => Some(Judgement::Sick),
                                "good" => Some(Judgement::Good),
                                "bad" => Some(Judgement::Bad),
                                "shit" => Some(Judgement::Shit),
                                "miss" => Some(Judgement::Miss),
                                _ => None,
                            };
                            let f = |k: &str, d: f64| ev.field(k).map_or(d, |v| v.f());
                            let brk = ev.field("isComboBreak").map_or(combo_break, |v| v.truthy());
                            self.session.tallies.total_notes_hit += 1;
                            self.session.apply_score(f("score", score as f64), j, f("healthChange", health_change), brk);
                            if brk {
                                self.combo_break(gfx, skin);
                            }
                            let combo = self.session.tallies.combo;
                            if let Some(j) = j.filter(|j| *j != Judgement::Miss) {
                                if !self.scripts.state.hide_ratings {
                                    self.display_rating(skin, j);
                                }
                                // Psych counts from the first note, the base game from 10.
                                if (combo >= 10 || psych) && !self.scripts.state.hide_combo {
                                    self.display_combo(gfx, skin, combo);
                                }
                                while self.hit_times.front().is_some_and(|&h| self.scene_time - h >= 1.0) {
                                    self.hit_times.pop_front();
                                }
                                self.hit_times.push_back(self.scene_time);
                            }
                            self.popup_combo = combo;
                        } else if botplay && judgement.is_none() && psych {
                            // Psych's botplay pops up a Sick for every note, and gains its health.
                            // (Counted, but with no score, as Psych does.)
                            let t = &mut self.session.tallies;
                            t.combo += 1;
                            t.max_combo = t.max_combo.max(t.combo);
                            t.sick += 1;
                            self.popup_combo = t.combo;
                            let gain = self.session.config.rules.as_ref().map_or(0.02, |r| r.hit[0]);
                            self.session.health += self.scripts.state.strum[s].hit_health.get(&index).copied().unwrap_or(gain);
                            if !self.scripts.state.hide_ratings {
                                self.display_rating(skin, Judgement::Sick);
                            }
                            if !self.scripts.state.hide_combo {
                                self.display_combo(gfx, skin, self.popup_combo);
                            }
                        }
                    }
                    self.note_after(gfx, audio, "onNoteHit", &ev);
                }
                PlayEvent::NoteMiss { index, direction, combo_count, health_change } => {
                    let n = &self.session.player.notes[index];
                    if n.data.length > 0.0 {
                        self.lost_trails.push((index, n.strum_time(), n.strum_time() + n.data.length));
                    }
                    let kind = self.session.player.notes[index].data.kind.clone().unwrap_or_default();
                    let params = self.session.player.notes[index].data.params.clone();
                    self.event_extra = vec![
                        ("healthChange", Value::Float(health_change)),
                        ("comboCount", Value::Int(combo_count as i64)),
                        ("playSound", Value::Bool(true)),
                    ];
                    let ev = self.note_script(gfx, audio, "onNoteMiss", Some((0, index)), &kind, direction, true, None, &params);
                    if !ev.field("eventCanceled").is_some_and(|v| v.truthy()) {
                        self.gf_drop(combo_count);
                        // onNoteMiss (not in botplay): applyScore, then the sound.
                        if !botplay {
                            self.session.score_miss(ev.field("healthChange").map_or(health_change, |v| v.f()));
                            self.combo_break(gfx, skin);
                            if ev.field("playSound").map_or(true, |v| v.truthy()) {
                                self.set_player_vocals(0.0);
                                self.miss_sound(skin, audio, 0.5, 0.6);
                            }
                        }
                    }
                    self.note_after(gfx, audio, "onNoteMiss", &ev);
                }
                PlayEvent::GhostMiss { direction, penalized: true, has_possible_notes, health_change, score_change } => {
                    self.event_extra = vec![
                        ("healthChange", Value::Float(health_change)),
                        ("scoreChange", Value::Float(score_change)),
                        ("hasPossibleNotes", Value::Bool(has_possible_notes)),
                        ("playSound", Value::Bool(true)),
                        ("playAnim", Value::Bool(true)),
                    ];
                    let ev = self.note_script(gfx, audio, "onNoteGhostMiss", None, "", direction, true, None, &[]);
                    // ghostNoteMiss: no combo break, just the penalty and the sound.
                    if !ev.field("eventCanceled").is_some_and(|v| v.truthy()) {
                        self.session.health += ev.field("healthChange").map_or(health_change, |v| v.f());
                        self.session.song_score += ev.field("scoreChange").map_or(score_change, |v| v.f());
                        if ev.field("playSound").map_or(true, |v| v.truthy()) {
                            self.set_player_vocals(0.0);
                            self.miss_sound(skin, audio, 0.1, 0.2);
                        }
                    }
                    self.note_after(gfx, audio, "onNoteGhostMiss", &ev);
                }
                PlayEvent::GhostMiss { direction, .. } => self.lane_event(gfx, audio, "rmGhostTap", direction.index()),
                PlayEvent::HoldDropped { index, direction, penalized, combo_count, health_change, score_change, .. } => {
                    let n = &self.session.player.notes[index];
                    if n.has_been_hit {
                        let (from, end) = (n.strum_time(), n.strum_time() + n.data.length);
                        self.lost_trails.push((index, from + ((pos - from) / step_ms).ceil().max(0.0) * step_ms, end));
                    }
                    self.covers[0][direction.index()] = None;
                    if penalized {
                        // onNoteHoldDrop: BF's miss animation, GF's drop; then the penalty.
                        let kind = self.session.player.notes[index].data.kind.clone().unwrap_or_default();
                        let params = self.session.player.notes[index].data.params.clone();
                        self.event_extra = vec![
                            ("healthChange", Value::Float(health_change)),
                            ("score", Value::Float(score_change)),
                            ("isComboBreak", Value::Bool(true)),
                            ("comboCount", Value::Int(combo_count as i64)),
                            ("playSound", Value::Bool(true)),
                        ];
                        let ev = self.note_script(gfx, audio, "onNoteHoldDrop", Some((0, index)), &kind, direction, true, None, &params);
                        if !ev.field("eventCanceled").is_some_and(|v| v.truthy()) {
                            if ev.field("isComboBreak").is_none_or(|v| v.truthy()) {
                                self.gf_drop(combo_count);
                            }
                            let f = |k: &str, d: f64| ev.field(k).map_or(d, |v| v.f());
                            let brk = ev.field("isComboBreak").is_none_or(|v| v.truthy());
                            self.session.apply_score(f("score", score_change), None, f("healthChange", health_change), brk);
                            if brk {
                                self.combo_break(gfx, skin);
                            }
                            if ev.field("playSound").map_or(true, |v| v.truthy()) {
                                self.set_player_vocals(0.0);
                                self.miss_sound(skin, audio, 0.5, 0.6);
                            }
                        }
                        self.note_after(gfx, audio, "onNoteHoldDrop", &ev);
                    }
                }
                PlayEvent::DrumRoll { direction, popped, .. } => {
                    self.session.resolve(&e);
                    // Each hit flashes the target; a popped balloon splashes.
                    let lane = direction.index();
                    self.strums[0][lane] = StrumAnim::Confirm { since: pos };
                    self.strum_timer[0][lane] = botplay.then_some(pos);
                    if popped {
                        self.play_note_splash(skin, lane, pos);
                    }
                }
                PlayEvent::HoldFinished { side, direction, .. } => {
                    let lane = direction.index();
                    let s = if side == Side::Player { 0 } else { 1 };
                    // (Psych's arrow stays lit until its timer ends or the key is let go.)
                    if !self.world.as_ref().is_some_and(|w| w.psych) {
                        self.strums[s][lane] = if s == 0 && !botplay && self.keys_held[lane] {
                            StrumAnim::Press
                        } else {
                            StrumAnim::Static
                        };
                        self.strum_timer[s][lane] = None;
                    }
                    // The player cover plays its end animation; the CPU one just vanishes.
                    if s == 0 {
                        if let Some(c) = &mut self.covers[0][lane] {
                            *c = Cover { phase: CoverPhase::End, since: pos };
                        }
                    } else {
                        self.covers[1][lane] = None;
                    }
                }
                PlayEvent::ChartEvent(i) => {
                    // `PlayState.processSongEvents`.
                    let ev = &self.session.events[i];
                    let kind = ev.event_kind.clone();
                    let scripted = self.scripts.song_event_handler(&kind);
                    // An event over a second late is dropped, unless its handler
                    // sets `processOldEvents` (or there is no handler at all).
                    let old_ok = scripted.unwrap_or_else(|| BUILTIN_EVENTS.iter().any(|(k, old)| *k == kind && *old));
                    let known = scripted.is_some() || BUILTIN_EVENTS.iter().any(|(k, _)| *k == kind);
                    if pos - ev.time > 1000.0 && (!known || !old_ok) {
                        continue;
                    }
                    let data = crate::scripting::song_event_data(&kind, ev.time, &ev.value);
                    let sev = crate::scripting::event(vec![("eventData", data.clone())]);
                    self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onSongEvent", sev.clone());
                    // `event.cancelEvent()` skips it.
                    if sev.field("eventCanceled").is_some_and(|v| v.truthy()) {
                        continue;
                    }
                    // A scripted event of the same id replaces the built-in one.
                    let value = self.session.events[i].value.clone();
                    if self.scripts.song_event(gfx, self.world.as_mut(), audio, &kind, data) || self.scripts.prop_event(gfx, self.world.as_mut(), audio, &kind, &value) {
                        self.scripts.rm_after(gfx, self.world.as_mut(), audio, "onSongEvent", &sev);
                        continue;
                    }
                    self.camera_moved |= kind == "FocusCamera";
                    self.handle_event(i, step_ms);
                    if let Some(w) = &mut self.world {
                        if let Some((slot, c)) = self.char_swaps.remove(&i) {
                            // Already there (a script was first): it stays where it is.
                            if !w.chars[slot].as_ref().is_some_and(|was| was.id == c.id) {
                                w.put_character(slot, c);
                            }
                            // Psych's bar takes the characters' colours again.
                            if w.psych {
                                self.scripts.state.hud_bar_tint = None;
                                self.scripts.state.hud_bar_colors = None;
                            }
                        }
                        w.handle_event(&self.session.events[i], step_ms);
                    }
                    if kind == "PlayAnimation" {
                        self.start_temp_vocals(i);
                    }
                    self.scripts.rm_after(gfx, self.world.as_mut(), audio, "onSongEvent", &sev);
                }
                PlayEvent::Died => outcome = PlayOutcome::Died,
                _ => {}
            }
        }
        self.events = events;
        for (lane, down) in std::mem::take(&mut self.key_events) {
            if !self.session.config.botplay {
                self.lane_event(gfx, audio, if down { "rmKeyPress" } else { "rmKeyRelease" }, lane);
            }
        }

        // Receptors (`Strumline.holdConfirm` / `StrumlineNote.update`).
        let confirm_len = self.lanes.as_ref().map_or(&skin.confirms[0], |l| &l.confirms[0]).duration(ANIM_FPS) as f64 * 1000.0;
        let psych = self.world.as_ref().is_some_and(|w| w.psych);
        for side in 0..2 {
            for lane in 0..(self.keys + self.scripts.state.strum[side].extra.len()).min(MAX_KEY_COUNT) {
                if psych {
                    // (Hits and `tick_holds` light it, the timer or the key puts it out.)
                } else if self.hold_active(side, lane, pos) {
                    match self.strums[side][lane] {
                        StrumAnim::ConfirmHold { .. } => {}
                        StrumAnim::Confirm { since } => {
                            if pos - since >= confirm_len {
                                self.strums[side][lane] = StrumAnim::ConfirmHold { since: pos };
                                self.strum_timer[side][lane] = None;
                            }
                        }
                        _ => self.strums[side][lane] = StrumAnim::Confirm { since: pos },
                    }
                } else if let StrumAnim::Confirm { since } = self.strums[side][lane] {
                    // onAnimationFinished starts the player release timer.
                    if side == 0 && self.strum_timer[0][lane].is_none() && pos - since >= confirm_len {
                        self.strum_timer[0][lane] = Some(since + confirm_len);
                    }
                }
                if let Some(t) = self.strum_timer[side][lane] {
                    // (1.25 steps in Psych.)
                    let lit = if psych { self.beat_ms as f64 / 4.0 * 1.25 } else { CONFIRM_HOLD_MS };
                    if pos - t >= lit {
                        self.strum_timer[side][lane] = None;
                        self.strums[side][lane] = StrumAnim::Static;
                    }
                }
                // Hold covers advance start -> hold, and vanish after the end animation.
                if let (Some(c), Some((_, anims))) = (self.covers[side][lane], skin.covers.get(lane)) {
                    let age = ((pos - c.since) / 1000.0) as f32;
                    match c.phase {
                        CoverPhase::Start if age >= anims[0].duration(ANIM_FPS) => {
                            self.covers[side][lane] = Some(Cover { phase: CoverPhase::Hold, since: pos });
                        }
                        CoverPhase::End if age >= anims[2].duration(ANIM_FPS) => {
                            self.covers[side][lane] = None;
                        }
                        _ => {}
                    }
                }
            }
        }

        // World: characters dance on every step, camera bops, animations advance.
        let elapsed = self
            .last_frame
            .map(|t| now.duration_since(t).as_secs_f64().min(0.1))
            .unwrap_or(0.0);
        self.last_frame = Some(now);
        self.scene_time += elapsed as f32;
        self.apply_music_volume(elapsed as f32);
        if self.restart && self.vwoosh_cut.is_none() && self.scene_time >= (VWOOSH_DELAY_MS / 1000.0) as f32 {
            // vwooshTimer: the notes now on screen come in from 200 px out.
            let px_per_ms = PIXELS_PER_MS * self.scroll[0].at(pos).max(self.scroll[1].at(pos));
            self.vwoosh_cut = Some(pos + 720.0 / px_per_ms);
        }
        if let Some((t, _)) = &mut self.intro_fade {
            *t += elapsed as f32;
            if *t >= 1.0 {
                self.intro_fade = None;
            }
        }
        for p in &mut self.popups {
            p.update(elapsed as f32);
        }
        self.popups.retain(|p| p.age < p.delay + 0.2);
        // (Psych's botplay counts its own, see the hits above.)
        if !(self.session.config.botplay && self.world.as_ref().is_some_and(|w| w.psych)) {
            self.popup_combo = self.session.tallies.combo;
        }
        let step = self.session.conductor.current_step;
        let holding = [
            (0..self.keys).any(|l| self.hold_active(0, l, pos)),
            (0..self.keys).any(|l| self.hold_active(1, l, pos)),
            self.gf_holding(pos),
        ];
        self.tick_holds(gfx, audio, pos, step_ms);
        if !self.world.as_ref().is_some_and(|w| w.psych) {
            self.run_steps(gfx, audio);
        }
        if let Some(w) = self.world.as_mut().filter(|w| w.psych && self.camera_moved && !w.cam_locked) {
            // Psych eases its camera before it turns to a section's singer, and a
            // script's `onUpdate` comes between the two: this frame goes on to
            // where the camera was headed.
            let (to, from) = (w.camera.follow_point, self.camera_was.take());
            w.camera.follow_point = from.unwrap_or(to);
            self.camera_next = from.map(|_| to);
        }
        if let Some(w) = &mut self.world {
            if std::mem::take(&mut self.camera_moved) && !w.cam_locked {
                if let Some(t) = ["player", "opponent", "spectator"].get(w.focus_char.max(0) as usize).filter(|_| w.focus_char >= 0) {
                    let ev = crate::scripting::event(vec![("target", Value::str(t))]);
                    self.scripts.dispatch(gfx, Some(&mut *w), audio, "onCameraFocus", ev);
                }
            }
            w.update(elapsed, step_ms, holding, self.keys_held.iter().any(|&k| k));
            if let Some(to) = self.camera_next.take() {
                w.camera.follow_point = to;
            }
            self.scripts.update_vis(w, &self.inst.pcm, pos);
        }
        // Scripts: the countdown and song start, then tweens, timers and `onUpdate`.
        self.scripts.state.song_pos = pos;
        self.scripts.state.song_length = Some(self.song_length_ms);
        // The modchart moves its lanes' arrows (scripts may move them after).
        if let Some(m) = &self.modchart {
            let beat = self.session.conductor.time_in_steps(pos) / 4.0;
            for lane in 0..crate::modchart::LANES.min(self.keys * 2) {
                let (side, l) = (lane / 4, lane % 4);
                if m.lanes[lane].is_empty() || l >= self.keys {
                    continue;
                }
                let p = m.pose(lane, beat);
                let s = &mut self.scripts.state.strum[side];
                s.lane_off[l] = [p.x, p.y];
                s.lane_angle[l] = p.angle;
                s.lane_alpha[l] = p.alpha;
                s.lane_zoom[l] = p.scale;
                s.notes_follow |= m.notes_follow;
            }
        }
        // Health icons scripts asked for (`initHealthIcon` on a fetched character).
        if let Some(w) = self.world.as_mut() {
            for (slot, id) in std::mem::take(&mut w.swapped) {
                if slot < 2 {
                    let assets = self.scripts.assets();
                    if let Some(icon) = gfx.with_scope(self.tex_mark, |g| HealthIcon::load(g, assets, &id, slot == 0)) {
                        self.icons[slot] = Some(icon);
                    }
                }
            }
        }
        if let Some(on) = self.scripts.state.botplay_set.take() {
            self.session.config.botplay = on;
        }
        self.scripts.state.botplay = self.session.config.botplay;
        self.scripts.state.practice = self.session.config.practice;
        self.take_script_health();
        self.scripts.state.health = self.session.health;
        // Before `onCountdownStart`, so `playerStrumline.x` reads its real spot.
        let incoming = self.publish_strums(gfx, skin);
        if !self.script_started[0] {
            self.script_started[0] = true;
            self.build_strum_note_data();
            if self.start_ms < 0.0 {
                self.start_countdown(gfx, audio);
            } else {
                // Starting part-way in (`--start`): scripts still get `onCountdownStart`,
                // where many set up their HUD, as in V-Slice's playtest from a time.
                let ev = crate::scripting::event(vec![]);
                self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onCountdownStart", ev.clone());
                self.scripts.rm_after(gfx, self.world.as_mut(), audio, "onCountdownStart", &ev);
                self.scripts.state.hud_hidden = false;
            }
        }
        if !self.script_started[1] && pos >= 0.0 {
            self.script_started[1] = true;
            self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onSongStart", crate::scripting::event(vec![]));
        }
        for (side, idx) in incoming {
            let ev = self.note_event_ref(side, idx, None);
            self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onNoteIncoming", ev);
        }
        self.apply_note_flags();
        for (id, hold) in std::mem::take(&mut self.scripts.state.gone_notes) {
            let line = if id >> 32 == 0 { &mut self.session.player } else { &mut self.session.opponent };
            let Some(n) = line.notes.get_mut((id & 0xFFFF_FFFF) as usize) else { continue };
            if !hold {
                (n.has_been_hit, n.handled_miss, n.kept) = (true, true, false);
            }
            if let Some(h) = &mut n.hold {
                (h.alive, h.handled_miss) = (false, true);
            }
        }
        if std::mem::take(&mut self.scripts.state.clear_notes) {
            for n in self.session.player.notes.iter_mut().chain(&mut self.session.opponent.notes) {
                (n.has_been_hit, n.handled_miss, n.kept) = (true, true, false);
                if let Some(h) = &mut n.hold {
                    (h.alive, h.handled_miss) = (false, true);
                }
            }
            self.covers = Default::default();
        }
        // `onKeyDownPrecise` / `onKeyUpPrecise`: (key code, modifier, timestamp in ns).
        for (code, down, at) in std::mem::take(&mut self.precise) {
            let t = self.song_time(audio, at);
            let which = if down { crate::scripting::SIG_KEY_DOWN } else { crate::scripting::SIG_KEY_UP };
            self.scripts.fire_signal(gfx, self.world.as_mut(), audio, which, vec![Value::Int(code), Value::Int(0), Value::Int((t * 1e6) as i64)]);
        }
        let t0 = std::time::Instant::now();
        self.scripts.update(gfx, self.world.as_mut(), audio, elapsed);
        crate::app::frame_time(3, t0);
        self.update_script_sub_state(gfx, audio, elapsed);
        self.take_script_splashes(skin);
        // Only meaningful inside a cancelled `onCountdownStart`.
        self.scripts.state.in_countdown_set = false;
        if std::mem::take(&mut self.scripts.state.stop_countdown) {
            self.countdown_paused = true;
            self.countdown_shown = None;
        }
        if let Some(p) = self.scripts.state.pause_countdown.take() {
            self.countdown_paused = p;
        }
        // `song.skip_countdown`, once nothing holds the song (a cutscene plays first).
        if self.scripts.state.countdown_started && !self.held && std::mem::take(&mut self.scripts.state.no_countdown) {
            self.scripts.state.skip_countdown = true;
        }
        // `Countdown.skipCountdown()`: the song starts now.
        if std::mem::take(&mut self.scripts.state.skip_countdown) && self.song_pos < 0.0 {
            // Until the audio thread switches over, the clock holds at the new start.
            self.start_ms = 0.0;
            self.audio_id = audio.play(self.song_tracks.clone(), 0.0);
            // Psych's arrows only fade in during a countdown.
            if self.world.as_ref().is_some_and(|w| w.psych) {
                self.scripts.state.skip_strum_intro = true;
            }
            // (An offset can put that a moment before 0: no "GO!" then.)
            self.countdown_paused = true;
            self.countdown_shown = None;
            // A script that cancelled the countdown and started the song itself
            // (`PlayState.instance.startSong()`): nothing holds it any more.
            if self.held {
                self.held = false;
                audio.set_paused(false);
            }
            self.scripts.state.hud_hidden = false;
        }
        self.take_script_health();
        self.scripts.state.cutscene_advance = false;
        self.scripts.state.keys_pressed.clear();
        self.scripts.state.keys_released.clear();
        self.scripts.state.pad_pressed.clear();
        self.scripts.state.pad_released.clear();
        if std::mem::take(&mut self.advance_dialogue) {
            self.scripts.advance_dialogue(gfx, self.world.as_mut(), audio);
        }
        if let Some(restart) = self.dialogue_cmd.take() {
            self.scripts.dialogue_command(gfx, self.world.as_mut(), audio, restart);
        }
        self.update_cutscene(gfx, audio, elapsed);
        if let Some((c, d)) = self.scripts.camera_flash() {
            self.script_flash = Some((c, d, pos));
        }
        self.last_step = self.last_step.max(step);
        // Health bar: `updateHealthBar` (a per-frame lerp, as in the original) and the icons.
        // (Psych's bar shows the health as it is.)
        self.health_lerp = match self.world.as_ref().is_some_and(|w| w.psych) {
            true => self.session.health,
            false if botplay => HEALTH_MAX,
            false => self.health_lerp + (self.session.health - self.health_lerp) * 0.15,
        };
        if self.icon_step == i64::MIN {
            self.icon_step = step - 1;
        }
        let from = (self.icon_step + 1).max(step - 16);
        // Icons scripts picked by name; the bar keeps its colours.
        for (k, slot) in self.icons.iter_mut().enumerate() {
            let Some(name) = self.scripts.state.hud[crate::scripting::HUD_ICON_P1 + k].icon_want.take() else { continue };
            if slot.as_ref().is_some_and(|i| i.id == name) {
                continue;
            }
            let data = IconData::new(&name, 1.0, false, name.ends_with("-pixel"), [0.0; 2]);
            let assets = self.scripts.assets();
            if let Some(mut new) = gfx.with_scope(self.tex_mark, |g| HealthIcon::load_data(g, assets, data, k == 0)) {
                if let Some(old) = slot.as_ref() {
                    new.color = old.color;
                }
                *slot = Some(new);
            }
        }
        let st = &mut self.scripts.state;
        st.hud_health = self.health_lerp;
        st.score_text = if self.session.config.botplay { "Bot Play Enabled".to_owned() } else { format!("Score: {}", format_thousands(self.session.score())) };
        for (k, slot) in self.icons.iter_mut().enumerate() {
            let e = &mut st.hud[crate::scripting::HUD_ICON_P1 + k];
            // A script swapped the icon's frames.
            if std::mem::take(&mut e.frames_dirty) {
                if let (Some(base), Some(old)) = (&e.frames, slot.as_ref()) {
                    if let Some(new) = old.from_sparrow(gfx, base, &e.prefixes) {
                        *slot = Some(new);
                    }
                }
            }
            let Some(icon) = slot else { continue };
            if let Some(o) = e.offset {
                icon.set_offset(o);
            }
            e.face = icon.face().to_owned();
            if e.icon != icon.id {
                e.icon.clone_from(&icon.id);
            }
            icon.bop_every = e.bop_every;
            icon.bop_angle = e.bop_angle;
            icon.ease_out = psych;
            // (Before the beat, which kicks it up again.)
            if let Some(s) = e.icon_scale.take().filter(|_| psych) {
                icon.rescale(s);
                e.scale = [1.0; 2];
            }
            for s in from..=step {
                icon.on_step(s, step_ms, None);
            }
            if let Some(face) = e.anim.take() {
                icon.set_face(&face);
            }
            // (Psych has no winning icon: it shows the first of a sheet's frames.)
            let held = e.icon_frame.take();
            if let Some(f) = held {
                icon.set_face(["idle", "losing", "winning"].get(f.max(0) as usize).copied().unwrap_or("idle"));
            }
            icon.update(elapsed as f32, self.session.health, e.auto_update && held.is_none(), !psych);
            if let Some(h) = e.size[1] {
                icon.hold_height(h);
            }
        }
        self.icon_step = self.icon_step.max(step);
        // `onSongEnd`: a script may cancel it (an ending cutscene) and call `endSong` later.
        if let Some(t) = &mut self.death_wait {
            // Dying: the song is held until the delay is over.
            *t -= elapsed;
            outcome = if *t <= 0.0 { PlayOutcome::Died } else { PlayOutcome::Running };
            if *t <= 0.0 {
                self.death_wait = None;
            }
        } else if matches!(outcome, PlayOutcome::Died) {
            // `GAME_OVER`: a script may cancel the death.
            let ev = crate::scripting::event(vec![("cancelable", Value::Bool(true))]);
            // A cutscene video goes with the player; one started by dying plays over the game over.
            let video = self.video.take();
            self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onGameOver", ev.clone());
            if ev.field("eventCanceled").is_some_and(|v| v.truthy()) {
                self.video = video;
                outcome = PlayOutcome::Running;
            } else {
                self.scripts.state.game_over = true;
                if self.world.as_ref().is_some_and(|w| w.chars[0].is_some()) {
                    let delay = self.scripts.char_call(gfx, self.world.as_mut(), audio, 0, "getDeathPreTransitionDelay", vec![]).f();
                    if delay > 0.0 {
                        audio.set_paused(true);
                        self.death_wait = Some(delay);
                        outcome = PlayOutcome::Running;
                    }
                }
            }
        }
        // Zooming into the results: the song has ended; done once faded out.
        if let Some(t) = &mut self.results_zoom {
            *t += elapsed;
            return if *t >= RESULTS_FADE_SECS { PlayOutcome::Finished } else { PlayOutcome::Running };
        }
        if matches!(outcome, PlayOutcome::Running) && self.song_length_ms > 0.0 && pos > self.song_length_ms && !self.song_end_held {
            if self.song_end(gfx, audio) {
                outcome = PlayOutcome::Finished;
            } else {
                self.song_end_held = true;
            }
        }
        if std::mem::take(&mut self.scripts.state.end_song) && matches!(outcome, PlayOutcome::Running) && self.song_end(gfx, audio) {
            outcome = PlayOutcome::Finished;
        }
        // A Psych script's `triggerEvent` of an event the play scene handles.
        for ev in std::mem::take(&mut self.scripts.state.script_events) {
            let step = self.session.conductor.step_length_ms();
            self.handle_event_data(&ev, None, step);
        }
        if matches!(outcome, PlayOutcome::Running) {
            if std::mem::take(&mut self.scripts.state.quit_song) {
                outcome = PlayOutcome::Exit;
            } else if let Some((id, d)) = self.scripts.state.load_song.take() {
                outcome = PlayOutcome::Load(id, d);
            } else if std::mem::take(&mut self.scripts.state.restart_song) {
                outcome = PlayOutcome::Restart;
            }
        }
        outcome
    }

    /// A frame with the song paused under a pop-up screen (`screen.open(name,
    /// #{ pause: true })`): the notes, the music and what was running stand still.
    fn update_under_screen(&mut self, gfx: &mut Gfx, audio: &Audio, skin: &NoteSkin) -> PlayOutcome {
        // (Each frame: the pause menu may have started the music again.)
        audio.set_paused(true);
        self.screen_paused = true;
        let now = Instant::now();
        let dt = self.last_frame.map_or(0.0, |t| now.duration_since(t).as_secs_f64().min(0.1));
        self.last_frame = Some(now);
        self.precise.clear();
        if self.scripts.state.screen_moves {
            let step_ms = self.session.conductor.step_length_ms();
            if let Some(w) = &mut self.world {
                w.update(dt, step_ms, [false; 3], false);
            }
        }
        self.take_script_health();
        self.scripts.state.health = self.session.health;
        self.publish_strums(gfx, skin);
        if self.scripts.state.screen_moves {
            // The stage goes on under it, its scripts too.
            self.scripts.update(gfx, self.world.as_mut(), audio, dt);
        } else {
            self.scripts.update_screen(gfx, self.world.as_mut(), audio, dt);
        }
        let st = &mut self.scripts.state;
        st.keys_pressed.clear();
        st.keys_released.clear();
        st.pad_pressed.clear();
        st.pad_released.clear();
        self.take_script_health();
        let st = &mut self.scripts.state;
        if std::mem::take(&mut st.quit_song) {
            PlayOutcome::Exit
        } else if let Some((id, d)) = st.load_song.take() {
            PlayOutcome::Load(id, d)
        } else if std::mem::take(&mut st.restart_song) {
            PlayOutcome::Restart
        } else if std::mem::take(&mut st.end_song) && self.song_end(gfx, audio) {
            PlayOutcome::Finished
        } else {
            PlayOutcome::Running
        }
    }

    /// A script sub state (`FlxG.state.openSubState(ScriptedMusicBeatSubState.init(...))`,
    /// e.g. a mod's credits roll): `create()` when it opens, `update(elapsed)`
    /// each frame, drawn over everything until it `close()`s.
    fn update_script_sub_state(&mut self, gfx: &mut Gfx, audio: &Audio, elapsed: f64) {
        if let Some(sub) = self.scripts.state.open_sub.take() {
            if matches!(sub, Value::Instance(_)) {
                self.scripts.state.close_sub = false;
                self.scripts.state.sub_state = Some(sub.clone());
                self.scripts.call_in(Some(&mut *gfx), self.world.as_mut(), audio, &sub, "create", vec![]);
            }
        }
        if let Some(sub) = self.scripts.state.sub_state.clone() {
            self.scripts.call_in(Some(&mut *gfx), self.world.as_mut(), audio, &sub, "update", vec![Value::Float(elapsed)]);
        }
        if std::mem::take(&mut self.scripts.state.close_sub) {
            if let Some(sub) = self.scripts.state.sub_state.take() {
                self.scripts.call_in(Some(&mut *gfx), self.world.as_mut(), audio, &sub, "destroy", vec![]);
            }
        }
    }

    /// Note hooks: scripts first, then the engine's sing for characters
    /// without a script that handles it.
    #[allow(clippy::too_many_arguments)]
    fn note_script(
        &mut self,
        gfx: &mut Gfx,
        audio: &Audio,
        name: &str,
        at: Option<(usize, usize)>,
        kind: &str,
        dir: NoteDirection,
        must_hit: bool,
        judgement: Option<&str>,
        params: &[funkin_core::song::NoteParamData],
    ) -> Value {
        let ev = self.note_script_engine(gfx, audio, name, at, kind, dir, must_hit, judgement, params);
        // What they set counts before the engine adds this note's own.
        self.take_script_health();
        ev
    }

    /// ... then the RM scripts' `after` blocks, once the engine has scored it:
    /// they see the new combo, score and health.
    fn note_after(&mut self, gfx: &mut Gfx, audio: &Audio, name: &str, ev: &Value) {
        self.take_script_health();
        self.scripts.state.health = self.session.health;
        self.scripts.rm_after(gfx, self.world.as_mut(), audio, name, ev);
        self.take_script_health();
    }

    #[allow(clippy::too_many_arguments)]
    fn note_script_engine(
        &mut self,
        gfx: &mut Gfx,
        audio: &Audio,
        name: &str,
        at: Option<(usize, usize)>,
        kind: &str,
        dir: NoteDirection,
        must_hit: bool,
        judgement: Option<&str>,
        params: &[funkin_core::song::NoteParamData],
    ) -> Value {
        self.take_script_health();
        self.scripts.state.health = self.session.health;
        let ev = match at {
            Some((side, idx)) => self.note_event_ref(side, idx, judgement),
            None => crate::scripting::note_event_params(kind, dir.index(), must_hit, judgement, params),
        };
        for (k, v) in std::mem::take(&mut self.event_extra) {
            ev.set_field(k, v);
        }
        let handled = self.scripts.dispatch_note(gfx, self.world.as_mut(), audio, name, ev.clone());
        // A `noAnim` note kind's script plays the characters' animations itself.
        // `rmNoAnim`: a Codename note script's `cancelAnim()` (the hit still counts).
        if ev.field("eventCanceled").is_some_and(|v| v.truthy()) || ev.field("rmNoAnim").is_some_and(|v| v.truthy()) || self.scripts.note_kind_no_anim(kind) {
            return ev;
        }
        // Psych's `noAnimation` / `noMissAnimation` on the note.
        let mut gf = sung_by_gf(kind, params);
        if let Some((side, idx)) = at {
            let line = if side == 0 { &self.session.player } else { &self.session.opponent };
            if let Some(n) = line.notes.get(idx) {
                if if name == "onNoteHit" { n.flags.no_animation } else { n.flags.no_miss_animation } {
                    return ev;
                }
                gf = n.flags.spectator.unwrap_or(gf);
            }
        }
        let suffix = at.and_then(|(side, idx)| self.note_suffix(side, idx));
        if let Some(w) = &mut self.world {
            let psych = w.psych;
            for (slot, ct) in [(1, CharType::Dad), (0, CharType::Bf), (2, CharType::Gf)] {
                if !handled[slot] {
                    if let Some(c) = w.char_mut(ct) {
                        c.on_note(name == "onNoteHit", must_hit, dir, kind, psych, gf, suffix.as_deref());
                    }
                }
            }
            let but = std::mem::take(&mut self.scripts.state.no_anim_props);
            w.singers_note(name == "onNoteHit", must_hit, dir, kind, &but);
        }
        ev
    }

    /// The ending a script gave this note's sing animation (`note.anim_suffix`).
    fn note_suffix(&self, side: usize, idx: usize) -> Option<String> {
        let id = (side as u64) << 32 | idx as u64;
        self.scripts.state.note_flag_vals.get(&(id, "animSuffix".to_owned())).map(|v| if v.is_null() { String::new() } else { v.to_string() })
    }

    /// `BaseCharacter.playComboDropAnimation` for GF.
    fn gf_drop(&mut self, combo_count: u32) {
        if let Some(gf) = self.world.as_mut().and_then(|w| w.char_mut(CharType::Gf)) {
            gf.combo_drop(combo_count);
        }
    }

    pub fn draw(&self, gfx: &mut Gfx, skin: &NoteSkin, font: &Font, vcr: Option<&TtfFont>) {
        let vcr = self.hud_font.as_ref().or(vcr);
        match &self.world {
            Some(w) => {
                let [r, g, b] = self.scripts.state.world_back.unwrap_or([0.0; 3]);
                gfx.begin([r, g, b, 1.0]);
                // Script cameras listed before camGame draw under it.
                for c in w.extra_cams_around_game(true) {
                    self.draw_cam(gfx, w, c, skin);
                }
                // Narrowed by a script: its shaders work on its own picture alone.
                let narrow = self.scripts.state.game_view.filter(|_| !self.scripts.state.filters_off[0] && !self.scripts.state.cam_filters.is_empty()).map(|r| r.map(|v| v as f32));
                if let Some([x, y, cw, ch]) = narrow {
                    gfx.begin_layer();
                    gfx.rect(x, y, cw, ch, [r, g, b, 1.0]);
                }
                if !self.scripts.state.game_hidden {
                    // `camGame.angle` / `camGame.x, y` from scripts.
                    let (a, [ox, oy]) = (w.camera.angle as f32, w.camera.offset);
                    if a != 0.0 || ox != 0.0 || oy != 0.0 {
                        gfx.set_transform(Affine::translate(ox as f32, oy as f32).then(&Affine::rotate_about(a, VIEW_W / 2.0, VIEW_H / 2.0)));
                    }
                    w.draw(gfx);
                    self.scripts.draw_stage_texts(gfx, &w.camera);
                    gfx.set_transform(Affine::IDENTITY);
                }
                if let Some((c, d, at)) = self.script_flash {
                    let k = 1.0 - ((self.song_pos - at) / 1000.0) as f32 / d.max(1e-3);
                    draw_flash(gfx, c, k);
                }
                if let Some((t, pixel)) = self.intro_fade {
                    // FlxG.camera.fade(BLACK, 1, true) after a retry.
                    let k = if pixel { (t * 10.0).floor() / 10.0 } else { t };
                    gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 1.0 - k.clamp(0.0, 1.0)]);
                }
                // `FlxG.camera.filters = [new ShaderFilter(shader)]`.
                if narrow.is_some() {
                    with_filters(gfx, &self.scripts.state.cam_filters, |gfx, chain| gfx.end_layer_in(chain, narrow));
                } else if !self.scripts.state.filters_off[0] {
                    with_filters(gfx, &self.scripts.state.cam_filters, |gfx, chain| gfx.post_filters(chain));
                }
                self.scripts.draw_fade(gfx, 0);
                self.scripts.draw_flx_fade(gfx, 0);
                gfx.set_transform(Affine::IDENTITY);
                if self.scripts.state.game_fade > 0.0 {
                    gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, self.scripts.state.game_fade]);
                }
                // camGame narrowed by a script (`camGame.width = 800`): black outside it.
                if let Some([x, y, cw, ch]) = self.scripts.state.game_view {
                    let (x, y, cw, ch) = (x as f32, y as f32, cw as f32, ch as f32);
                    let black = [0.0, 0.0, 0.0, 1.0];
                    gfx.rect(0.0, 0.0, x.max(0.0), VIEW_H, black);
                    gfx.rect(x + cw, 0.0, (VIEW_W - x - cw).max(0.0), VIEW_H, black);
                    gfx.rect(0.0, 0.0, VIEW_W, y.max(0.0), black);
                    gfx.rect(0.0, y + ch, VIEW_W, (VIEW_H - y - ch).max(0.0), black);
                }
                for c in w.extra_cams_around_game(false) {
                    self.draw_cam(gfx, w, c, skin);
                }
                let z = w.camera.hud_zoom as f32;
                let [sx, sy] = w.camera.hud_shake_offset;
                let [ox, oy] = w.camera.hud_offset;
                let a = w.camera.hud_angle as f32;
                gfx.set_transform(
                    Affine::translate((sx + ox) as f32, (sy + oy) as f32)
                        .then(&Affine::rotate_about(a, VIEW_W / 2.0, VIEW_H / 2.0))
                        .then(&Affine::zoom_about(z, VIEW_W / 2.0, VIEW_H / 2.0)),
                );
            }
            None => gfx.begin([0.1, 0.1, 0.12, 1.0]),
        }
        // zoomIntoResultsScreen: camHUD's alpha tweens to 0, and camTransition
        // fades to black, both over 0.6 s.
        let results_k = self.results_zoom.map_or(0.0, |t| (t / RESULTS_FADE_SECS).min(1.0) as f32);
        if !self.scripts.state.hud_hidden && self.scripts.state.hud_fade < 1.0 && results_k < 1.0 {
            // `camHUD.filters`: the HUD is filtered as a layer of its own.
            let hud_filtered = !self.scripts.state.filters_off[1] && !self.scripts.state.hud_filters.is_empty();
            if hud_filtered {
                gfx.begin_layer();
            }
            // (A Psych mod may cover its stage from the HUD: that stays up under the fade.)
            let fading = if self.world.as_ref().is_some_and(|w| w.psych) { 0.0 } else { results_k };
            gfx.alpha_mul = (1.0 - self.scripts.state.hud_fade) * (1.0 - fading);
            self.draw_hud_layer(gfx, skin, font, vcr);
            gfx.alpha_mul = 1.0;
            if hud_filtered {
                with_filters(gfx, &self.scripts.state.hud_filters, |gfx, chain| gfx.end_layer(chain));
            }
        }
        self.scripts.draw_flx_fade(gfx, 1);
        gfx.set_transform(Affine::IDENTITY);
        if let Some(w) = &self.world {
            for c in w.extra_cams_above_hud() {
                self.draw_cam(gfx, w, c, skin);
            }
        }
        // camCutscene: script sprites, the conversation, the cutscene fade, then videos.
        let top_filters = self.scripts.state.other_filters.get(&2).filter(|f| !f.is_empty());
        if top_filters.is_some() {
            gfx.begin_layer();
        }
        let prev = gfx.alpha_mul;
        if let Some(w) = &self.world {
            gfx.set_transform(w.top.transform());
            gfx.alpha_mul *= w.top.alpha as f32;
            if !w.top.hidden {
                w.draw_screen(gfx);
            }
        }
        if !self.world.as_ref().is_some_and(|w| w.top.hidden) {
            self.scripts.draw_texts(gfx);
        }
        gfx.alpha_mul = prev;
        gfx.set_transform(Affine::IDENTITY);
        if let Some(f) = top_filters {
            with_filters(gfx, f, |gfx, chain| gfx.end_layer(chain));
        }
        self.scripts.draw_dialogue(gfx);
        self.scripts.draw_fade(gfx, 1);
        self.scripts.draw_flx_fade(gfx, 2);
        gfx.set_transform(Affine::IDENTITY);
        // VideoCutscene: the black screen, then the video.
        let st = &self.scripts.state;
        if let Some(v) = &self.video {
            if st.video_black {
                gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 1.0]);
            }
            if !st.video_hidden {
                v.draw(gfx);
            }
        } else if let Some((t, _)) = self.video_fade {
            if st.video_black {
                let a = 1.0 - funkin_core::camera::ease("quadInOut", (t / 0.5).min(1.0)) as f32;
                gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, a]);
            }
        }
        if results_k > 0.0 {
            gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, results_k]);
        }
        // A script sub state (Sonic Jam's credits) draws over the whole play
        // state, which stops drawing under it (`persistentDraw = false`).
        if let (Some(sub), Some(w)) = (&self.scripts.state.sub_state, &self.world) {
            self.scripts.draw_group(gfx, w, sub);
        }
        // `FlxG.game.setFilters(...)`: over everything.
        with_filters(gfx, &self.scripts.state.game_filters, |gfx, chain| gfx.post_filters(chain));
    }

    /// A script FlxCamera: strumlines moved onto it (in world space), then its sprites.
    fn draw_cam(&self, gfx: &mut Gfx, w: &World, cam: u64, skin: &NoteSkin) {
        if w.extra_cam_view(cam).is_none() {
            return;
        }
        // A camera smaller than the screen shows only inside its rectangle.
        let rect = w.extra_cam_rect(cam);
        let filters = self.scripts.state.other_filters.get(&cam).filter(|f| !f.is_empty());
        // (Filtered, it is a picture of its own size: nothing to cut.)
        let clip = rect.filter(|_| filters.is_none());
        if let Some([x, y, cw, ch]) = clip {
            gfx.set_transform(Affine::IDENTITY);
            gfx.mask(crate::gfx::MaskOp::Begin);
            gfx.rect(x, y, cw, ch, [1.0; 4]);
            gfx.mask(crate::gfx::MaskOp::Content);
        }
        if filters.is_some() {
            gfx.begin_layer();
        }
        self.draw_cam_content(gfx, w, cam, skin);
        if let Some(f) = filters {
            with_filters(gfx, f, |gfx, chain| gfx.end_layer_in(chain, rect));
        }
        if let Some([x, y, cw, ch]) = clip {
            gfx.set_transform(Affine::IDENTITY);
            gfx.mask(crate::gfx::MaskOp::End);
            gfx.rect(x, y, cw, ch, [1.0; 4]);
            gfx.mask(crate::gfx::MaskOp::Done);
        }
    }

    fn draw_cam_content(&self, gfx: &mut Gfx, w: &World, cam: u64, skin: &NoteSkin) {
        if let Some((m, alpha)) = w.extra_cam_view(cam) {
            for side in [1, 0] {
                if self.scripts.state.strum[side].cam == cam {
                    gfx.set_transform(m);
                    let prev = gfx.alpha_mul;
                    gfx.alpha_mul *= alpha;
                    self.draw_strumline(gfx, skin, side);
                    gfx.alpha_mul = prev;
                    gfx.set_transform(Affine::IDENTITY);
                }
            }
        }
        w.draw_extra_cam(gfx, cam);
        if let Some((m, alpha)) = w.extra_cam_view(cam) {
            gfx.set_transform(m);
            let prev = gfx.alpha_mul;
            gfx.alpha_mul *= alpha;
            self.scripts.draw_cam_texts(gfx, cam);
            gfx.alpha_mul = prev;
            gfx.set_transform(Affine::IDENTITY);
        }
    }

    fn draw_hud_layer(&self, gfx: &mut Gfx, skin: &NoteSkin, font: &Font, vcr: Option<&TtfFont>) {
        // camHUD in zIndex order: health bar 800, icons 850, combo popups 900,
        // strumlines 1000 (opponent) and 1001 (player), and the scripts' sprites.
        enum Item {
            Health,
            Icon(usize),
            Stats,
            Botplay,
            Popup,
            Strum(usize),
            Prop(usize),
        }
        let hud = &self.scripts.state.hud;
        let z = |i: usize, d: i32| hud[i].z.unwrap_or(d);
        let mut items = vec![
            (z(crate::scripting::HUD_BAR_BG, 800), Item::Health),
            (z(crate::scripting::HUD_ICON_P1, 850), Item::Icon(0)),
            (z(crate::scripting::HUD_ICON_P2, 850), Item::Icon(1)),
            // The stats line over the icons, so they never hide it.
            (z(crate::scripting::HUD_SCORE, 860), Item::Stats),
            (900, Item::Popup),
            (1000, Item::Strum(1)),
            (1001, Item::Strum(0)),
            // Over the arrows, as in Psych 0.6.
            (z(crate::scripting::HUD_BOTPLAY, 1002), Item::Botplay),
        ];
        if let Some(w) = &self.world {
            items.extend(w.props_on(1).into_iter().map(|(z, i)| (z, Item::Prop(i))));
        }
        items.sort_by_key(|(z, _)| *z);
        for (_, it) in items {
            match it {
                Item::Health => self.draw_hud(gfx, skin, font, vcr),
                Item::Icon(k) => self.draw_icon(gfx, k),
                Item::Stats => {
                    let [bx, by, bw, _] = hud[crate::scripting::HUD_BAR_BG].rect.get();
                    self.draw_stats(gfx, font, vcr, bx, by, bw);
                }
                Item::Botplay => self.draw_botplay(gfx, vcr),
                Item::Popup => self.draw_popup(gfx, skin),
                Item::Strum(side) if self.scripts.state.strum[side].cam < 3 => self.draw_strumline(gfx, skin, side),
                Item::Strum(_) => {}
                Item::Prop(i) => {
                    if let Some(w) = &self.world {
                        w.draw_screen_prop(gfx, i);
                    }
                }
            }
        }
        self.scripts.draw_hud_texts(gfx);
        if self.prefs.drum {
            self.draw_drum_counter(gfx, font, vcr);
        }
        self.draw_countdown(gfx, skin);
    }

    /// Which quant a note at `ms` falls on (4th, 8th, 12th, ...).
    fn quant_of(&self, ms: f64) -> usize {
        crate::notestyle::quant_of(self.session.conductor.time_in_steps(ms) / 4.0, self.session.conductor.beat_length_ms())
    }

    /// One strumline: its background, receptors, notes and hold covers.
    fn draw_strumline(&self, gfx: &mut Gfx, skin: &NoteSkin, side: usize) {
        if self.prefs.drum {
            // Drum Mode: both sideways lanes are drawn with the player's.
            if side == 0 {
                self.draw_drum(gfx, skin);
            }
            return;
        }
        self.draw_strumline_parts(gfx, skin, side);
        gfx.set_warp(None);
    }

    /// Options > Drum Mode: one lane across the screen, notes moving right to
    /// left into a hit target near the left edge. Down / Up notes are the
    /// centre (red) ones, Left / Right the rim (blue) ones, drawn with the
    /// note style's red and blue arrows turned to point at the target; a
    /// chord of one pair is one bigger note, and holds are drumroll bars.
    fn draw_drum(&self, gfx: &mut Gfx, skin: &NoteSkin) {
        let Some(ln) = self.lanes.as_ref() else { return };
        let ss = &self.scripts.state.strum[0];
        if !ss.visible || ss.alpha <= 0.0 || self.ghost.is_some() {
            return;
        }
        let fade = |side: usize| if self.restart || self.scripts.state.skip_strum_intro { 1.0 } else { self.arrow_intro(0).0 } * self.scripts.state.strum[side].alpha;
        let a0 = fade(0);
        let cy = if self.prefs.downscroll { VIEW_H - DRUM_Y } else { DRUM_Y } + ss.off[1];

        // Go-go time: the lane glows while the camera bops faster than once a
        // measure, pulsing on each beat.
        let gogo = self.world.as_ref().is_some_and(|w| {
            let r = w.camera.zoom_rate;
            r > 0.0 && r < funkin_core::camera::DEFAULT_ZOOM_RATE
        });
        if gogo {
            let beat = self.session.conductor.time_in_steps(self.song_pos) / 4.0;
            let pulse = (1.0 - beat.rem_euclid(1.0)) as f32;
            let a = (0.22 + 0.2 * pulse) * a0;
            for k in 0..6 {
                let grow = 6.0 + 7.0 * k as f32;
                let fa = a * (1.0 - k as f32 / 6.0) * 0.5;
                gfx.rect(0.0, cy - DRUM_H / 2.0 - grow, VIEW_W, 7.0, [1.0, 0.55, 0.1, fa]);
                gfx.rect(0.0, cy + DRUM_H / 2.0 + grow - 7.0, VIEW_W, 7.0, [1.0, 0.55, 0.1, fa]);
            }
        }
        self.draw_drum_lane(gfx, skin, 0, cy, 1.0, a0, gogo);

        // The opponent's lane: thinner and faded, toward the middle of the
        // screen, unless Hide Opponent Notes is on.
        let os = &self.scripts.state.strum[1];
        if !self.prefs.hide_opponent && os.visible && os.alpha > 0.0 {
            let k = DRUM_OPP_SCALE;
            let gap = DRUM_H / 2.0 + 14.0 + DRUM_H * k / 2.0;
            let ocy = if self.prefs.downscroll { cy - gap } else { cy + gap };
            self.draw_drum_lane(gfx, skin, 1, ocy, k, fade(1) * DRUM_OPP_ALPHA, false);
        }

        // The drum: the four keys as small receptors left of the target, the
        // rims (Left / Right) on top and the centres (Down / Up) below, one
        // hand on each side.
        let strum_scale = ss.scale.unwrap_or([ln.strum_scale; 2]);
        let pos = self.song_pos;
        for (lane, col, row) in [(0usize, 0.0f32, -1.0f32), (1, 0.0, 1.0), (2, 1.0, 1.0), (3, 1.0, -1.0)] {
            let (x, y) = (DRUM_PAD_X + ss.off[0] + (col - 0.5) * DRUM_PAD_GAP, cy + row * DRUM_PAD_GAP * 0.62);
            let (anim, t) = match self.strums[0][lane] {
                StrumAnim::Static => (&ln.statics[lane], 0.0),
                StrumAnim::Press => (&ln.presses[lane], 0.0),
                StrumAnim::Confirm { since } | StrumAnim::ConfirmHold { since } => (&ln.confirms[lane], ((pos - since) / 1000.0).max(0.0) as f32),
            };
            if let Some(f) = anim.frame_at(t, ANIM_FPS, false) {
                let ring = drum_right_hand(lane).then_some((DRUM_RING * 0.6, [1.0; 4]));
                drum_ringed(gfx, &skin.strum, f, x, y, strum_scale[0] * DRUM_PAD_SCALE, 0.0, a0, ring);
            }
        }
    }

    /// Drum Mode: what's left to hit on balloon `i` while it is up (from a
    /// little before it arrives until it pops or runs out).
    fn drum_balloon_left(&self, i: usize, pos: f64) -> Option<u32> {
        let need = self.session.balloon_hits(i)?;
        let n = &self.session.player.notes[i];
        let h = n.hold.as_ref()?;
        let hits = self.session.rolls.get(&i).copied().unwrap_or(0);
        (hits < need && pos <= n.strum_time() + h.full_sustain_length).then_some(need - hits)
    }

    /// Drum Mode: the hit counter over a balloon that is at the target.
    fn draw_drum_counter(&self, gfx: &mut Gfx, font: &Font, vcr: Option<&TtfFont>) {
        let pos = self.song_pos;
        let line = &self.session.player;
        let ss = &self.scripts.state.strum[0];
        if !ss.visible || self.ghost.is_some() {
            return;
        }
        // The hit head may already be behind the line's cursor: look back.
        let end = line.notes.partition_point(|n| n.strum_time() <= pos);
        let Some(left) = (end.saturating_sub(24)..end).rev().find_map(|i| self.drum_balloon_left(i, pos))
        else {
            return;
        };
        let cy = if self.prefs.downscroll { VIEW_H - DRUM_Y } else { DRUM_Y } + ss.off[1];
        let text = left.to_string();
        let a = ss.alpha;
        let (cx, y) = (DRUM_TARGET_X + ss.off[0], cy - DRUM_H / 2.0 - 64.0);
        match vcr {
            Some(v) => {
                let size = 56.0;
                let x = cx - v.width(gfx, &text, size) / 2.0;
                for (dx, dy) in [(-3.0, 0.0), (3.0, 0.0), (0.0, -3.0), (0.0, 3.0), (3.0, 3.0)] {
                    v.draw(gfx, &text, x + dx, y + dy, size, [0.0, 0.0, 0.0, a]);
                }
                v.draw(gfx, &text, x, y, size, [1.0, 0.86, 0.3, a]);
            }
            None => {
                let scale = 0.9;
                let x = cx - font.width(&text, scale) / 2.0;
                font.draw(gfx, &text, x, y, scale, [1.0, 1.0, 1.0, a]);
            }
        }
    }

    /// One Drum Mode lane: `side`'s notes running into its target, `k` times
    /// the player's size.
    #[allow(clippy::too_many_arguments)]
    fn draw_drum_lane(&self, gfx: &mut Gfx, skin: &NoteSkin, side: usize, cy: f32, k: f32, a0: f32, gogo: bool) {
        use funkin_core::play::drum_group;
        let Some(ln) = self.lanes.as_ref() else { return };
        let ss = &self.scripts.state.strum[side];
        let pos = self.song_pos;
        let tx = DRUM_TARGET_X + ss.off[0];
        let px_per_ms = (PIXELS_PER_MS * self.scroll[side].at(pos)) as f32;
        let lane_h = DRUM_H * k;
        let (top, bottom) = (cy - lane_h / 2.0, cy + lane_h / 2.0);

        // The lane, its edges, and the target's end a shade lighter.
        let bg = 0.72 + 0.28 * self.prefs.strumline_bg;
        gfx.rect(0.0, top, VIEW_W, lane_h, [0.04, 0.03, 0.06, bg * a0]);
        if gogo {
            gfx.rect(0.0, top, VIEW_W, lane_h, [0.55, 0.22, 0.02, 0.35 * a0]);
        }
        gfx.rect(0.0, top, tx + 75.0 * k, lane_h, [1.0, 1.0, 1.0, 0.07 * a0]);
        let edge = if gogo { [1.0, 0.7, 0.25, 0.8 * a0] } else { [0.85, 0.85, 0.95, 0.5 * a0] };
        for y in [top - 2.0, bottom - 2.0] {
            gfx.rect(0.0, y, VIEW_W, 4.0, edge);
        }
        // A line at each measure, moving with the notes.
        {
            let c = &self.session.conductor;
            let mut m = c.time_in_measures(pos - 300.0).ceil().max(0.0);
            for _ in 0..64 {
                let x = tx + (c.measure_time_in_ms(m) - pos) as f32 * px_per_ms;
                if x > VIEW_W {
                    break;
                }
                if x > 0.0 {
                    gfx.rect(x - 1.0, top, 2.0, lane_h, [1.0, 1.0, 1.0, 0.35 * a0]);
                }
                m += 1.0;
            }
        }

        // The target: the left receptor (already pointing at the notes), with
        // the red or blue arrow's press / confirm flashing over it.
        let strum_scale = ss.scale.unwrap_or([ln.strum_scale; 2]);
        let (sx, sy) = (strum_scale[0] * k, strum_scale[1] * k);
        if let Some(f) = ln.statics[0].frame_at(0.0, ANIM_FPS, false) {
            skin.strum.draw_centered_xf(gfx, f, tx, cy, sx, sy, 0.0, [1.0, 1.0, 1.0, a0]);
        }
        for (g, &(art, angle)) in DRUM_ART.iter().enumerate() {
            // The group's latest press or confirm.
            let mut best: Option<(&Anim, f32, f64)> = None;
            for lane in (0..4).filter(|&l| drum_group(l) == g) {
                let (anim, since) = match self.strums[side][lane] {
                    StrumAnim::Static => continue,
                    StrumAnim::Press => (&ln.presses[art], f64::MIN),
                    StrumAnim::Confirm { since } | StrumAnim::ConfirmHold { since } => (&ln.confirms[art], since),
                };
                if best.is_none_or(|b| since > b.2) {
                    best = Some((anim, ((pos - since) / 1000.0).max(0.0) as f32, since));
                }
            }
            if let Some((anim, t, since)) = best {
                let t = if since == f64::MIN { 0.0 } else { t };
                if let Some(f) = anim.frame_at(t, ANIM_FPS, false) {
                    skin.strum.draw_centered_xf(gfx, f, tx, cy, sx, sy, angle, [1.0, 1.0, 1.0, a0]);
                }
            }
        }

        // Notes, drumrolls and balloons, far ones first so the nearest are on top.
        let line = if side == 0 { &self.session.player } else { &self.session.opponent };
        let start = line.cursor().min(line.notes.partition_point(|n| n.strum_time() < pos - 1000.0));
        let horizon = pos + ((VIEW_W - tx + 200.0) / px_per_ms) as f64;
        let shown: Vec<usize> = (start..line.notes.len()).take_while(|&i| line.notes[i].strum_time() <= horizon).collect();
        let mut absorbed = std::collections::HashSet::new();
        // (note, big, the other pair's note at the same time and whether it's big)
        let mut draw: Vec<(usize, bool, Option<(usize, bool)>)> = vec![];
        let plain = |n: &funkin_core::play::PlayNote| !n.has_been_hit && n.hold.is_none();
        for (j0, &i) in shown.iter().enumerate() {
            if absorbed.contains(&i) {
                continue;
            }
            let n = &line.notes[i];
            let g = drum_group(n.direction.index());
            // A chord of one pair: one big note. A chord of both pairs (a
            // centre and a rim at once): one note split in half, rim on top
            // and centre below, as on the drum. Drumrolls, balloons and notes
            // already hit stay apart.
            let mut big = false;
            let mut other: Option<(usize, bool)> = None;
            for &j in &shown[j0 + 1..] {
                let m = &line.notes[j];
                if (m.strum_time() - n.strum_time()).abs() >= 2.0 {
                    break;
                }
                if absorbed.contains(&j) {
                    continue;
                }
                if drum_group(m.direction.index()) == g {
                    absorbed.insert(j);
                    big = true;
                } else if plain(n) && plain(m) && drum_group(m.direction.index()) < 2 {
                    absorbed.insert(j);
                    other = Some(match other {
                        None => (j, false),
                        Some((o, _)) => (o, true),
                    });
                }
            }
            draw.push((i, big, other));
        }
        let (tw, th) = gfx.texture_size(skin.hold);
        let mut balloons: Vec<(usize, f32, f32, f32, f32)> = vec![];
        for &(i, big, other) in draw.iter().rev() {
            let n = &line.notes[i];
            let g = drum_group(n.direction.index()).min(1);
            let (art, angle) = DRUM_ART[g];
            let x = tx + (n.strum_time() - pos) as f32 * px_per_ms;
            let size = if big { DRUM_BIG } else { 1.0 } * k;
            // Up and Right (the right hand's keys) wear a white ring; a big
            // note is both hands at once and wears none.
            let ring = !big && drum_right_hand(n.direction.index());
            // A balloon: the note waits at the target and swells with each
            // hit until it pops or runs out.
            let balloon = if side == 0 { self.session.balloon_hits(i) } else { None };
            if let Some(need) = balloon {
                if let Some(left) = self.drum_balloon_left(i, pos) {
                    let hits = need - left;
                    let bx = x.max(tx);
                    let swell = 1.0 + 0.6 * hits as f32 / need as f32;
                    // A faint trail to where it runs out.
                    let far = tx + (n.strum_time() + n.hold.as_ref().map_or(0.0, |h| h.full_sustain_length) - pos) as f32 * px_per_ms;
                    if far > bx {
                        gfx.rect(bx, cy - 6.0 * k, far - bx, 12.0 * k, [1.0, 0.85, 0.3, 0.35 * a0]);
                        gfx.rect(far - 3.0, cy - 20.0 * k, 6.0, 40.0 * k, [1.0, 0.85, 0.3, 0.6 * a0]);
                    }
                    balloons.push((art, bx, size, angle, swell));
                }
                continue;
            }
            if let Some(h) = &n.hold {
                let dropped = h.hit_note && h.missed_note;
                if h.alive && !dropped {
                    // A drumroll: the hold trail of the note's colour, lying
                    // along the lane from the note to its end.
                    let near = if h.hit_note { tx.max(x) } else { x };
                    let far = tx + (n.strum_time() + h.full_sustain_length - pos) as f32 * px_per_ms;
                    if far > near {
                        let [b0, b1, c0, c1] = ln.hold_u[art];
                        let [bv0, bv1, cv0, cv1] = skin.hold_v[art % 4];
                        let w = tw * (b1 - b0) * ln.hold_scale * size;
                        // V-Slice's end is the top half of its column; a Psych end is all of its frame.
                        let cv1 = if skin.hold_stretch { cv1 } else { cv0 + (cv1 - cv0) * 0.5 };
                        let cap = (th * (cv1 - cv0) * ln.hold_scale).min(far - near);
                        let (y0, y1) = (cy - w / 2.0, cy + w / 2.0);
                        let col = [1.0, 1.0, 1.0, a0];
                        let body_end = far - cap;
                        if body_end > near {
                            gfx.quad(skin.hold, [b0 * tw, bv0 * th, (b1 - b0) * tw, (bv1 - bv0) * th], [[near, y1], [near, y0], [body_end, y0], [body_end, y1]], col);
                        }
                        gfx.quad(skin.hold, [c0 * tw, cv0 * th, (c1 - c0) * tw, (cv1 - cv0) * th], [[body_end, y1], [body_end, y0], [far, y0], [far, y1]], col);
                    }
                }
            }
            if n.has_been_hit || x < -150.0 {
                continue;
            }
            let s = ln.note_scale * size;
            if let Some((j, other_big)) = other {
                // Half of each: the rim note's top half over the centre
                // note's bottom half, each with its own size and ring.
                let halves = [(n.direction.index(), big), (line.notes[j].direction.index(), other_big)];
                let half_r = 120.0 * DRUM_BIG * k;
                for (lane, hbig) in halves {
                    let hg = drum_group(lane).min(1);
                    let (hart, hangle) = DRUM_ART[hg];
                    let hs = ln.note_scale * if hbig { DRUM_BIG } else { 1.0 } * k;
                    let hring = (!hbig && drum_right_hand(lane)).then_some((DRUM_RING * k, [1.0; 4]));
                    // Rims (group 1) on top, centres below.
                    let (y0, y1) = if hg == 1 { (cy - half_r, cy) } else { (cy, cy + half_r) };
                    let clip = |gfx: &mut Gfx| gfx.rect(x - half_r, y0, half_r * 2.0, y1 - y0, [1.0; 4]);
                    gfx.mask(crate::gfx::MaskOp::Begin);
                    clip(gfx);
                    gfx.mask(crate::gfx::MaskOp::Content);
                    drum_ringed(gfx, &skin.notes, ln.note_frames[hart], x, cy, hs, hangle, a0, hring);
                    gfx.mask(crate::gfx::MaskOp::End);
                    clip(gfx);
                    gfx.mask(crate::gfx::MaskOp::Done);
                }
                // The seam between the halves.
                let fw = skin.notes.frames.get(ln.note_frames[art]).map_or(150.0, |f| f.frame_w);
                let w = fw * ln.note_scale * if big || other_big { DRUM_BIG } else { 1.0 } * k * 0.4;
                gfx.rect(x - w, cy - 2.0 * k, w * 2.0, 4.0 * k, [0.1, 0.1, 0.15, a0]);
                gfx.rect(x - w, cy - 0.75 * k, w * 2.0, 1.5 * k, [1.0, 1.0, 1.0, 0.85 * a0]);
                continue;
            }
            drum_ringed(gfx, &skin.notes, ln.note_frames[art], x, cy, s, angle, a0, ring.then_some((DRUM_RING * k, [1.0; 4])));
        }
        // Balloons go over everything else on the lane, far ones first: a
        // gold-ringed note with a balloon tied on behind it that inflates
        // with each hit.
        for &(art, bx, size, angle, swell) in &balloons {
            let r = DRUM_BALLOON_R * size * swell;
            let (bx2, by) = (bx + 72.0 * size + r, cy - 4.0 * size);
            gfx.rect(bx, cy - 1.5, bx2 - r - bx, 3.0, [0.12, 0.05, 0.05, a0]);
            drum_balloon(gfx, bx2, by, r, a0);
            let s = ln.note_scale * size;
            drum_ringed(gfx, &skin.notes, ln.note_frames[art], bx, cy, s, angle, a0, Some((DRUM_RING * size, [1.0, 0.78, 0.15, 1.0])));
        }

        // Note splashes at the target, in the colour of what was hit.
        if side != 0 {
            return;
        }
        if let Some(sp) = skin.splash.as_ref() {
            let (fw, fh) = sp.atlas.frames.first().map_or((0.0, 0.0), |f| (f.frame_w, f.frame_h));
            gfx.set_blend(sp.blend);
            for p in &self.splashes[0] {
                let art = DRUM_ART[drum_group(p.lane).min(1)].0;
                let Some(anim) = sp.anims[art].get(p.variant) else { continue };
                let t = ((pos - p.since) / 1000.0) as f32;
                if t > anim.duration(p.fps) {
                    continue;
                }
                let Some(f) = anim.frame_at(t, p.fps, false) else { continue };
                let s = sp.scale;
                sp.atlas.draw(gfx, f, tx - fw * s / 2.0, cy - fh * s / 2.0, s, [1.0, 1.0, 1.0, sp.alpha * self.prefs.splash_alpha * a0]);
            }
            gfx.set_blend(crate::gfx::Blend::Normal);
        }
    }

    /// The highway's board under the player's lanes: a dark lane strip with
    /// rails, lane dividers and lines on each beat (brighter on each measure)
    /// that run toward the receptors with the notes.
    #[allow(clippy::too_many_arguments)]
    fn draw_highway_board(&self, gfx: &mut Gfx, warp: crate::gfx::Warp, left: f32, right: f32, px_per_ms: f32, alpha: f32) {
        let mut flat = warp;
        flat.billboard = false;
        gfx.set_warp(Some(flat));
        let far = warp.reach(warp.fade[1]);
        let bottom = warp.hit_y + 90.0;
        let (x0, x1) = (left - 20.0, right + 20.0);
        let a = alpha * (0.72 + 0.28 * self.prefs.strumline_bg);
        let lane_w = (right - left) / 4.0;
        // In slices, so the fade toward the horizon is worked out along the
        // way rather than spread across one long quad.
        let cuts: Vec<f32> = (0..=16).map(|i| {
            let s = warp.scale_at(bottom) + (warp.fade[1] - warp.scale_at(bottom)) * (i as f32 / 16.0);
            warp.hit_y - warp.reach(s)
        }).collect();
        for k in cuts.windows(2) {
            let (yb, yt) = (k[0], k[1]);
            gfx.rect(x0, yt, x1 - x0, yb - yt, [0.03, 0.03, 0.05, a]);
            // Rails at the edges, dividers between the lanes.
            for x in [x0, x1 - 5.0] {
                gfx.rect(x, yt, 5.0, yb - yt, [0.85, 0.85, 0.95, 0.5 * alpha]);
            }
            for i in 1..4 {
                gfx.rect(left + lane_w * i as f32 - 1.0, yt, 2.0, yb - yt, [1.0, 1.0, 1.0, 0.12 * alpha]);
            }
        }
        // Beat lines from just behind the receptors up to the horizon.
        let c = &self.session.conductor;
        let pos = self.song_pos;
        let first = (c.time_in_steps(pos - 150.0) / 4.0).ceil();
        let mut beat = first.max(0.0);
        for _ in 0..512 {
            let t = c.step_time_in_ms(beat * 4.0);
            let d = (t - pos) as f32 * px_per_ms;
            if d > far {
                break;
            }
            let m = c.time_in_measures(t);
            let measure = (m - m.round()).abs() < 1e-3;
            let (h, la) = if measure { (6.0, 0.42) } else { (3.0, 0.18) };
            let y = warp.hit_y - d;
            if y - h / 2.0 < bottom {
                gfx.rect(x0, y - h / 2.0, x1 - x0, h, [1.0, 1.0, 1.0, la * alpha]);
            }
            beat += 1.0;
        }
        gfx.set_warp(Some(warp));
    }

    fn draw_strumline_parts(&self, gfx: &mut Gfx, skin: &NoteSkin, side: usize) {
        let mut kept_params = crate::gfx::shader::ShaderParams::default();
        kept_params.set("hue", vec![0.0]);
        kept_params.set("sat", vec![0.2]);
        kept_params.set("val", vec![1.0]);
        let pos = self.song_pos;
        let Some(ln) = self.lanes.as_ref() else { return };
        let (xs, side_alpha) = self.layout(skin);
        let ss = &self.scripts.state.strum[side];
        if !ss.visible || ss.alpha <= 0.0 {
            return;
        }
        let side_alpha = {
            let mut a = side_alpha;
            a[side] *= ss.alpha;
            a
        };
        // Options > Strumline Position: the whole strumline, then each lane.
        let user = self.prefs.strum_offsets;
        let [ox, oy] = [ss.off[0] + user.side[side][0], ss.off[1] + user.side[side][1]];
        let user_lane = |lane: usize| user.lanes[side].get(lane).copied().unwrap_or([0.0; 2]);
        let sign = if self.prefs.downscroll { -1.0 } else { 1.0 };
        let ghost = self.ghost.is_some();
        let ghost_dy = self.ghost.map_or(0.0, |t| sign * vwoosh_out(t));
        let sy = self.strum_y(skin) + oy;
        // `Strumline.getXPos` + the strumline's x: each lane's left edge.
        let lane_x = |cx: f32| cx - STRUMLINE_SIZE / 2.0;
        let mut xs = xs.map(|l| l.map(|c| c.map(|c| c + ox)));
        // Lanes a script added that are the skin's own arrows: where their sprite is.
        for (l, x) in ss.extra.iter().enumerate().filter(|(l, x)| x.skin && self.keys + l < MAX_KEY_COUNT) {
            xs[side][self.keys + l] = Some(x.at[0] - RECEPTOR_INITIAL_OFFSET - ln.strum_off[0] + STRUMLINE_SIZE / 2.0);
        }
        let skin_lane = |lane: usize| lane.checked_sub(self.keys).and_then(|l| ss.extra.get(l)).filter(|x| x.skin).map(|x| [x.at[1] - sy - ln.strum_off[1], x.at[2]]);
        let lanes = (self.keys + ss.extra.len()).min(MAX_KEY_COUNT);

        // Strumline backgrounds (`Strumline.background`, 16 px padding).
        // Options > Note Highway: the player's board, and the opponent's
        // beside it unless middlescroll puts the player alone in the middle.
        let highway = self.prefs.note_highway && (side == 0 || !self.prefs.middlescroll);
        if self.prefs.strumline_bg > 0.0 && ss.part_visible[crate::scripting::SG_BG] && !ghost && !highway {
            'bg: {
                let k = self.keys.max(1);
                let (Some(first), Some(last)) = (xs[side][0], xs[side][k - 1]) else { break 'bg };
                if last - first > k as f32 * NOTE_SPACING {
                    break 'bg; // split middlescroll lanes
                }
                let x = first - STRUMLINE_SIZE / 2.0 - 16.0;
                let w = ss.bg_w.unwrap_or(last - first + NOTE_SPACING + 32.0);
                let a = self.prefs.strumline_bg * side_alpha[side] * ss.part_alpha[crate::scripting::SG_BG];
                gfx.rect(x, 0.0, w, VIEW_H, [0.0, 0.0, 0.0, a]);
            }
        }

        // StrumlineNote: placed at INITIAL_OFFSET + the style's offsets; every
        // animation is centred on the hitbox (`centerOffsets`).
        let (rw, rh) = ln.strum_size;
        let receptor_cy = sy + ln.strum_off[1] + rh / 2.0;
        let receptor_dx = RECEPTOR_INITIAL_OFFSET + ln.strum_off[0] + rw / 2.0;
        let px_per_ms = (PIXELS_PER_MS * self.scroll[side].at(pos)) as f32;

        // Options > Note Highway: everything below is drawn through the warp.
        let warp = match (highway, xs[side][0], xs[side][self.keys.max(1) - 1]) {
            (true, Some(first), Some(last)) => {
                let mid = (lane_x(first) + lane_x(last)) / 2.0 + receptor_dx;
                let w = crate::gfx::Warp {
                    hit_y: receptor_cy,
                    from_x: mid,
                    to_x: mid,
                    depth: (receptor_cy - HIGHWAY_HORIZON_Y).max(100.0),
                    billboard: true,
                    fade: HIGHWAY_FADE,
                    grid: 1,
                    lean: 0.0,
                };
                if !ghost && ss.part_visible[crate::scripting::SG_BG] {
                    let a = side_alpha[side] * ss.part_alpha[crate::scripting::SG_BG];
                    self.draw_highway_board(gfx, w, lane_x(first), lane_x(last) + STRUMLINE_SIZE, px_per_ms, a);
                }
                Some(w)
            }
            _ => None,
        };
        let psych = self.world.as_ref().is_some_and(|w| w.psych);
        // Receptors and notes: upright, or (Angled Highway Notes) lying on
        // the board like the hold trails.
        let lying = warp.map(|w| crate::gfx::Warp { billboard: false, grid: 4, ..w });
        let upright = if self.prefs.angled_notes { warp.map(|w| crate::gfx::Warp { billboard: false, grid: 4, lean: 0.75, ..w }) } else { warp };
        gfx.set_warp(upright);
        // Quant Notes (pixel note styles keep their own colours).
        let quant = self.prefs.quant_notes && !skin.hold_pixel;

        {
            let line = if side == 0 {
                &self.session.player
            } else {
                &self.session.opponent
            };
            let sa = side_alpha[side];

            // Receptors.
            let strums_on = ss.part_visible[crate::scripting::SG_STRUMS];
            let strum_scale = ss.scale.unwrap_or([ln.strum_scale; 2]);
            for lane in 0..lanes {
                let Some(cx) = xs[side][lane] else { continue };
                if !strums_on || !ss.lane_visible[lane] || ghost {
                    continue;
                }
                let mut lo = ss.lane_off[lane];
                let ul = user_lane(lane);
                lo = [lo[0] + ul[0], lo[1] + ul[1]];
                let mut la = sa * ss.lane_alpha[lane] * ss.part_alpha[crate::scripting::SG_STRUMS];
                if let Some([dy, a]) = skin_lane(lane) {
                    la *= a;
                    lo[1] += dy;
                } else if !self.restart && !self.scripts.state.skip_strum_intro {
                    let (fa, fy) = self.arrow_intro(lane);
                    la *= fa;
                    lo[1] += fy;
                }
                let (anim, t) = match self.strums[side][lane] {
                    StrumAnim::Static => (&ln.statics[lane], 0.0),
                    StrumAnim::Press => (&ln.presses[lane], 0.0),
                    StrumAnim::Confirm { since } | StrumAnim::ConfirmHold { since } => {
                        (&ln.confirms[lane], ((pos - since) / 1000.0) as f32)
                    }
                };
                if let Some(f) = anim.frame_at(t, ANIM_FPS, false) {
                    let [scx, scy] = ss.lane_scale[lane].unwrap_or(strum_scale).map(|v| v * ss.lane_zoom[lane]);
                    let lf = ss.lane_fit[lane];
                    // Quant Notes: lit in the colour of the note it hit.
                    let lit = quant && !matches!(self.strums[side][lane], StrumAnim::Static);
                    quant_draw(gfx, lit.then_some(self.quant_hit[side][lane]), |gfx| {
                        skin.strum.draw_centered_xf(gfx, f, lane_x(cx) + receptor_dx + lo[0] + lf[0], receptor_cy + lo[1] + lf[1], scx, scy, ss.lane_angle[lane], [1.0, 1.0, 1.0, la]);
                    });
                }
            }

            // Lanes a script added.
            for x in ss.extra.iter().filter(|x| strums_on && !ghost && !x.skin) {
                if let Some(a) = self.world.as_ref().and_then(|w| w.props.get(x.sprite as usize)) {
                    a.draw_alpha(gfx, &funkin_core::camera::GameCamera::new(1.0, VIEW_W as f64, VIEW_H as f64), sa);
                }
            }

            // Notes and hold trails within the visible window (on the
            // highway, up to where they fade out).
            let reach = warp.map_or(720.0, |w| w.reach(w.fade[1]) + 100.0);
            let horizon = pos + (reach / px_per_ms) as f64;
            let start = line.cursor().min(
                line.notes
                    .partition_point(|n| n.strum_time() < pos - 1000.0),
            );
            let hold_tex_w = gfx.texture_size(skin.hold).0;
            for (i, n) in line.notes[start..].iter().enumerate().take_while(|(_, n)| n.strum_time() <= horizon) {
                let idx = start + i;
                let lane = n.direction.index();
                if lane >= self.keys && lane - self.keys < ss.extra.len() && !ss.extra[lane - self.keys].skin {
                    self.draw_extra_note(gfx, side, idx, sign, px_per_ms, sa * ss.part_alpha[crate::scripting::SG_NOTES]);
                    continue;
                }
                if lane >= ln.note_frames.len() {
                    continue;
                }
                if n.flags.flies_out {
                    continue;
                }
                let hold_w = hold_tex_w * (ln.hold_u[lane][1] - ln.hold_u[lane][0]) * ln.hold_scale;
                let Some(cx) = xs[side][lane] else { continue };
                let [fx, fy] = if ss.notes_follow { [ss.lane_off[lane][0] + ss.lane_fit[lane][0], ss.lane_off[lane][1] + ss.lane_fit[lane][1]] } else { [0.0, 0.0] };
                let sa = if ss.notes_fade { sa * ss.lane_alpha[lane] } else { sa };
                let ul = user_lane(lane);
                let (cx, sy) = (cx + fx + ul[0], sy + fy + ul[1]);
                let (sa, sy) = skin_lane(lane).map_or((sa, sy), |[dy, a]| (sa * a, sy + dy));
                // A lane a script turned round (the note highway keeps its one way).
                let sign = match ss.lane_down[lane] {
                    Some(down) if warp.is_none() => if down { -1.0 } else { 1.0 },
                    _ => sign,
                };
                // A speed of its own; under nothing, it comes from the other side.
                let own = ss.note_speed.get(&idx).copied().unwrap_or(1.0);
                let (sign, px_per_ms) = (if own < 0.0 { -sign } else { sign }, px_per_ms * own.abs());
                let dist = |t: f64| ((t - pos) as f32) * px_per_ms;
                let vw = match self.vwoosh_cut {
                    Some(cut) if n.strum_time() <= cut => sign * vwoosh_in(self.scene_time - (VWOOSH_DELAY_MS / 1000.0) as f32),
                    _ => 0.0,
                } + ghost_dy;

                if let Some(h) = &n.hold {
                    // A dropped hold is hidden completely (`holdNote.alpha = 0`).
                    let dropped = h.hit_note && h.missed_note;
                    if h.alive && !dropped && ss.part_visible[crate::scripting::SG_HOLDS] && ss.hold_visible.get(&idx).copied().unwrap_or(true) {
                        let end_t = n.strum_time() + h.full_sustain_length;
                        let near = if h.hit_note { dist(n.strum_time()).max(0.0) } else { dist(n.strum_time()) };
                        // Every song's trails end where the hold does.
                        let far = dist(end_t);
                        if far > near {
                            // Strumline: y = strum.y - INITIAL_OFFSET + noteY + STRUMLINE_SIZE / 2
                            // (the trail's near end), drawn at minus the style's offsets.
                            let near_y = sy - RECEPTOR_INITIAL_OFFSET + sign * near + STRUMLINE_SIZE / 2.0 - ln.hold_off[1] + ss.hold_dy.get(&idx).copied().unwrap_or(0.0) + vw;
                            let mut x = match ss.hold_x.get(&idx) {
                                Some(&x) => x + hold_w / 2.0,
                                None => cx - ln.hold_off[0],
                            };
                            let wide = ss.trail_scale.get(&idx).map_or(1.0, |s| s[0] / ln.note_scale.max(1e-3));
                            // Placed by a script: from the note's left edge (its middle is where it goes otherwise).
                            let [ox, oy] = ss.trail_off.get(&idx).copied().unwrap_or_default();
                            if let Some(ox) = ox {
                                let note_w = skin.notes.frames[ln.note_frames[lane]].frame_w * ss.note_scale.get(&idx).map_or(ln.note_scale, |s| s[0]);
                                x += ox - (note_w - hold_w * wide) / 2.0;
                            }
                            // What a script moved past the receptor is cut there while it's
                            // held (the opponent's, always).
                            let oy = oy.unwrap_or(0.0);
                            let cut = if h.hit_note || (psych && side == 1) { (-near - sign * oy).clamp(0.0, far - near) } else { 0.0 };
                            let (near_y, long) = (near_y + oy + sign * cut, far - near - cut);
                            let a = sa * ss.hold_alpha.get(&idx).copied().unwrap_or(self.hold_alpha) * ss.part_alpha[crate::scripting::SG_HOLDS];
                            // Quant Notes: the trail in its note's colour.
                            let mut quant_params = crate::gfx::shader::ShaderParams::default();
                            let quant_shader = if quant {
                                quant_params = quant_tint(self.quant_of(n.strum_time()));
                                gfx.shader_program(crate::gfx::builtin_shaders::COLOURIZE_SHADER, false).ok()
                            } else {
                                None
                            };
                            if let Some(id) = quant_shader {
                                gfx.set_shader(Some((id, &quant_params, Default::default())));
                            }
                            let hold_skin = n.data.kind().and_then(|k| self.kind_skins.as_ref()?.get(k)).unwrap_or(skin);
                            if warp.is_some() {
                                // A trail lies on the highway: every corner projected.
                                gfx.set_warp(lying);
                                draw_hold(gfx, hold_skin, ln, lane, x, near_y, long, sign, a, wide);
                                gfx.set_warp(upright);
                            } else {
                                shift_draw(gfx, ss.note_shift.get(&idx).filter(|_| quant_shader.is_none()), |gfx| draw_hold(gfx, hold_skin, ln, lane, x, near_y, long, sign, a, wide));
                            }
                            if quant_shader.is_some() {
                                gfx.set_shader(None);
                            }
                        }
                    }
                }
                if (!n.has_been_hit || n.kept) && ss.part_visible[crate::scripting::SG_NOTES] && ss.note_visible.get(&idx).copied().unwrap_or(true) {
                    // NoteSprite: centred on the lane minus NUDGE, top at strum.y - INITIAL_OFFSET + noteY.
                    let [nox, noy] = ss.note_off.get(&idx).copied().unwrap_or_default();
                    let y = noy + sy - RECEPTOR_INITIAL_OFFSET + sign * dist(n.strum_time()) + ln.note_h[lane] / 2.0 + ss.dy.get(&idx).copied().unwrap_or(0.0) + vw;
                    let x = match ss.note_x.get(&idx) {
                        // A script's x is the sprite's left edge (hitbox at the skin's scale).
                        Some(&x) => x + skin.notes.frames[ln.note_frames[lane]].frame_w * ln.note_scale / 2.0,
                        None => cx - ln.nudge + nox,
                    };
                    let [nsx, nsy] = ss.note_scale.get(&idx).copied().unwrap_or([ln.note_scale; 2]);
                    let [fx, fy] = ss.note_flip.get(&idx).copied().unwrap_or_default();
                    let (nsx, nsy) = (if fx { -nsx } else { nsx }, if fy { -nsy } else { nsy });
                    let angle = ss.note_angle.get(&idx).copied().unwrap_or(0.0);
                    let a = sa * ss.note_alpha.get(&idx).copied().unwrap_or(1.0) * ss.part_alpha[crate::scripting::SG_NOTES];
                    let hurt = (n.data.kind() == Some(HURT_NOTE)).then(|| self.hurt_notes.as_ref().and_then(|h| h.as_ref())).flatten();
                    if y > -400.0 - reach && y < VIEW_H + 400.0 {
                        if let Some((atlas, dirs)) = hurt {
                            atlas.draw_centered_xf(gfx, dirs[lane % 4], x, y, nsx, nsy, angle, [1.0, 1.0, 1.0, a]);
                        } else if n.has_been_hit {
                            // A combo-break hit stays: `alpha = 0.5`, `desaturate()` (saturation 0.2).
                            let shader = gfx.shader_program(crate::gfx::builtin_shaders::HSV_SHADER, false).ok();
                            if let Some(id) = shader {
                                gfx.set_shader(Some((id, &kept_params, Default::default())));
                            }
                            skin.notes.draw_centered_xf(gfx, ln.note_frames[lane], x, y, nsx, nsy, angle, [1.0, 1.0, 1.0, a * 0.5]);
                            if shader.is_some() {
                                gfx.set_shader(None);
                            }
                        } else if let Some((atlas, f, by)) = ss.note_art.get(&idx).and_then(|(p, anims, play)| {
                            let at = self.art_atlases.get(p)?.as_ref()?;
                            if anims.is_empty() {
                                // Laid out from the corner, as Psych does: a bigger picture reaches further right and down.
                                let f = *at.prefix(["purple0", "blue0", "green0", "red0"][lane % 4]).frames.first()?;
                                let (new, own) = (&at.frames[f], &skin.notes.frames[ln.note_frames[lane]]);
                                return Some((at, f, [(new.frame_w - own.frame_w) * ln.note_scale / 2.0, (new.frame_h - own.frame_h) * ln.note_scale / 2.0]));
                            }
                            let prefix = &anims.iter().find(|(n, ..)| Some(n) == play.as_ref())?.1;
                            Some((at, *at.prefix(prefix).frames.first()?, [0.0; 2]))
                        }) {
                            let (x, y) = (x + by[0], y + by[1]);
                            atlas.draw_centered_xf(gfx, f, x, y, nsx, nsy, angle, [1.0, 1.0, 1.0, a]);
                        } else if let Some(ks) = n.data.kind().and_then(|k| self.kind_skins.as_ref()?.get(k)) {
                            let k = ks.note_scale / ln.note_scale.max(0.01) * if ks.hold_pixel { ln.pixel } else { 1.0 };
                            ks.notes.draw_centered_xf(gfx, ks.note_frames[lane % 4], x, y, nsx * k, nsy * k, angle, [1.0, 1.0, 1.0, a]);
                        } else if let Some((atlas, dirs)) = self.quant_notes.as_ref().and_then(|q| q.as_ref()) {
                            let pal = crate::notestyle::quant_palette(self.quant_of(n.strum_time()));
                            let mut params = crate::gfx::shader::ShaderParams::default();
                            for (name, c) in ["rCol", "gCol", "bCol"].iter().zip(pal) {
                                params.set(name, c.iter().map(|v| *v as f64).collect());
                            }
                            let shader = gfx.shader_program(crate::gfx::builtin_shaders::RGB_PALETTE_SHADER, false).ok();
                            if let Some(id) = shader {
                                gfx.set_shader(Some((id, &params, Default::default())));
                            }
                            // Psych's sheet is drawn at its own 0.7, scaled as the skin's notes are.
                            let k = 0.7 / ln.note_scale.max(0.01);
                            atlas.draw_centered_xf(gfx, dirs[lane % 4], x, y, nsx * k, nsy * k, angle, [1.0, 1.0, 1.0, a]);
                            if shader.is_some() {
                                gfx.set_shader(None);
                            }
                        } else {
                            let shift = ss.note_shift.get(&idx).filter(|_| !quant);
                            shift_draw(gfx, shift, |gfx| {
                                quant_draw(gfx, quant.then(|| self.quant_of(n.strum_time())), |gfx| {
                                    skin.notes.draw_centered_xf(gfx, ln.note_frames[lane], x, y, nsx, nsy, angle, [1.0, 1.0, 1.0, a]);
                                });
                            });
                        }
                    }
                }
            }
        }

        if self.fly_outs[side] && warp.is_none() {
            self.draw_fly_outs(gfx, skin, ln, side, &xs[side], sy, sign, side_alpha[side], px_per_ms);
        }

        // Covers and splashes stand up off the highway.
        gfx.set_warp(warp);

        // Hold covers above the strumlines (`noteHoldCovers.zIndex = 40`).
        if ss.part_visible[crate::scripting::SG_COVERS] && !ghost {
            #[allow(clippy::needless_range_loop)]
            for lane in 0..self.keys {
                let (Some(c), Some((atlas, anims)), Some(cx)) = (self.covers[side][lane], skin.covers.get(lane), xs[side][lane]) else {
                    continue;
                };
                let (anim, looped) = match c.phase {
                    CoverPhase::Start => (&anims[0], false),
                    CoverPhase::Hold => (&anims[1], true),
                    CoverPhase::End => (&anims[2], false),
                };
                let t = ((pos - c.since) / 1000.0) as f32;
                let Some(f) = anim.frame_at(t, ANIM_FPS, looped) else { continue };
                // Strumline.playNoteHoldCover (the cover's top-left).
                let [fx, fy] = if ss.notes_follow { [ss.lane_off[lane][0] + ss.lane_fit[lane][0], ss.lane_off[lane][1] + ss.lane_fit[lane][1]] } else { [0.0, 0.0] };
                let ul = user_lane(lane);
                let (cx, sy) = (cx + fx + ul[0], sy + fy + ul[1]);
                let s = skin.cover_scale;
                let w = atlas.frames[0].frame_w * s;
                let x = lane_x(cx) + STRUMLINE_SIZE / 2.0 - w / 2.0 + skin.cover_off[0] * s - 12.0;
                let y = sy + RECEPTOR_INITIAL_OFFSET + STRUMLINE_SIZE / 2.0 + skin.cover_off[1] * s - 96.0;
                let fade = if ss.notes_fade { ss.lane_alpha[lane] } else { 1.0 };
                quant_draw(gfx, quant.then_some(self.quant_hit[side][lane]), |gfx| {
                    atlas.draw(gfx, f, x, y, s, [1.0, 1.0, 1.0, self.prefs.splash_alpha * side_alpha[side] * fade]);
                });
            }
        }

        // Note splashes above the hold covers (`noteSplashes.zIndex = 50`).
        if let Some(sp) = skin.splash.as_ref().filter(|_| ss.part_visible[crate::scripting::SG_SPLASHES] && !ghost) {
            let s = sp.scale;
            let (fw, fh) = sp.atlas.frames.first().map_or((0.0, 0.0), |f| (f.frame_w, f.frame_h));
            gfx.set_blend(sp.blend);
            for p in &self.splashes[side] {
                if let Some(a) = &p.art {
                    let t = ((pos - p.since) / 1000.0) as f32;
                    let Some(f) = a.anim.frame_at(t, p.fps, false).filter(|_| t <= a.anim.duration(p.fps)) else { continue };
                    let s = a.scale;
                    let dx = a.x - a.off[0] + fw / 2.0 * (1.0 - s);
                    let dy = a.y - a.off[1] + fh / 2.0 * (1.0 - s);
                    sp.atlas.draw(gfx, f, dx, dy, s, [1.0, 1.0, 1.0, sp.alpha * self.prefs.splash_alpha * side_alpha[side]]);
                    continue;
                }
                let (Some(anim), Some(cx)) = (sp.anims[p.lane % 4].get(p.variant), xs[side][p.lane]) else { continue };
                let t = ((pos - p.since) / 1000.0) as f32;
                if t > anim.duration(p.fps) {
                    continue;
                }
                let Some(f) = anim.frame_at(t, p.fps, false) else { continue };
                let [fx, fy] = if ss.notes_follow { ss.lane_off[p.lane % ss.lane_off.len()] } else { [0.0, 0.0] };
                let ul = user_lane(p.lane);
                let (cx, sy) = (cx + fx + ul[0], sy + fy + ul[1]);
                // x/y as playNoteSplash sets them; drawn less `offset` (30% of the
                // hitbox), scaled about the frame's centre.
                let x = lane_x(cx) + RECEPTOR_INITIAL_OFFSET + sp.offsets[0] * s;
                let y = sy - RECEPTOR_INITIAL_OFFSET + sp.offsets[1] * s;
                let dx = x - fw * s * 0.3 + fw / 2.0 * (1.0 - s);
                let dy = y - fh * s * 0.3 + fh / 2.0 * (1.0 - s);
                let (dx, dy) = match sp.corners[p.lane % 4].get(p.variant) {
                    // From the middle of the arrow, scaled about the frame's own middle.
                    Some(Some(c)) => {
                        let mid = [lane_x(cx) + RECEPTOR_INITIAL_OFFSET + skin.strum_off[0] + skin.strum_size.0 / 2.0, sy + skin.strum_off[1] + skin.strum_size.1 / 2.0];
                        (mid[0] + c[0] + fw / 2.0 * (1.0 - s), mid[1] + c[1] + fh / 2.0 * (1.0 - s))
                    }
                    _ => (dx, dy),
                };
                quant_draw(gfx, quant.then_some(p.quant), |gfx| {
                    sp.atlas.draw(gfx, f, dx, dy, s, [1.0, 1.0, 1.0, sp.alpha * self.prefs.splash_alpha * side_alpha[side]]);
                });
            }
            gfx.set_blend(crate::gfx::Blend::Normal);
        }

    }

    /// `PauseSubState.musicSuffix`, if the player's script set it.
    pub fn pause_music_suffix(&self) -> Option<String> {
        self.scripts.class_static_str("PauseSubState", "musicSuffix")
    }

    pub fn in_conversation(&self) -> bool {
        self.scripts.in_dialogue()
    }

    /// A CUTSCENE_ADVANCE press, for scripts (`controls.CUTSCENE_ADVANCE`).
    /// `PlayState.instance.health = x` from a script.
    /// Psych's per-note gameplay fields scripts set on notes (`ignoreNote`, ...).
    fn apply_note_flags(&mut self) {
        // (note, whose side it goes to)
        let mut moved: Vec<(usize, usize, usize)> = vec![];
        for (id, field, v) in std::mem::take(&mut self.scripts.state.note_flag_sets) {
            let (side, idx) = ((id >> 32) as usize & 1, (id & 0xFFFF_FFFF) as usize);
            let line = if side == 0 { &mut self.session.player } else { &mut self.session.opponent };
            let Some(n) = line.notes.get_mut(idx) else { continue };
            let f = &mut n.flags;
            match field.as_str() {
                "ignoreNote" => f.ignore = v.truthy(),
                "hitCausesMiss" => f.hit_causes_miss = v.truthy(),
                "missHealth" => f.miss_health = if v.is_null() { None } else { Some(v.f()) },
                "lowPriority" => f.low_priority = v.truthy(),
                "noAnimation" => f.no_animation = v.truthy(),
                "noMissAnimation" => f.no_miss_animation = v.truthy(),
                "blockHit" => f.blocked = v.truthy(),
                "lane" => {
                    if let Some(d) = NoteDirection::from_index(v.i().max(0) as usize) {
                        n.direction = d;
                    }
                }
                // A script judged it itself: hit, with nothing scored.
                "hit" if v.truthy() && !n.has_been_hit && !n.has_missed => {
                    let lane = n.direction.index();
                    line.hit_note(idx, self.song_pos);
                    // (On a lane a script added, that's what lights it.)
                    if lane >= self.keys && lane < self.keys + self.scripts.state.strum[side].extra.len() {
                        self.strums[side][lane] = StrumAnim::Confirm { since: self.song_pos };
                        self.strum_timer[side][lane] = Some(self.song_pos);
                    }
                }
                "fliesOut" => {
                    f.flies_out = v.truthy();
                    self.fly_outs[side] |= f.flies_out;
                }
                "gfNote" => f.spectator = Some(v.truthy()),
                "kind" => {
                    // (Psych: an alt note stays one, whatever type it's given after.)
                    if n.data.kind() == Some("alt") && self.world.as_ref().is_some_and(|w| w.psych) {
                        self.scripts.state.note_flag_vals.entry((id, "animSuffix".to_owned())).or_insert_with(|| Value::str("-alt"));
                    }
                    n.data.kind = Some(v.to_string()).filter(|k| !v.is_null() && !k.is_empty());
                }
                "player" => moved.push((side, idx, usize::from(!v.truthy()))),
                _ => {}
            }
        }
        moved.retain(|m| m.0 != m.2);
        if !moved.is_empty() || self.scripts.state.made_notes.iter().any(|m| m.added) {
            self.rebuild_notes(moved);
        }
    }

    /// Take in the notes scripts made and the ones they gave to the other side:
    /// every note gets its number again, and what's kept by number follows.
    fn rebuild_notes(&mut self, moved: Vec<(usize, usize, usize)>) {
        use std::collections::HashMap;
        let to: HashMap<(usize, usize), usize> = moved.into_iter().map(|(s, i, t)| ((s, i), t)).collect();
        let came = self.incoming;
        // (its number before, the note), per side.
        let mut sides: [Vec<(Option<u64>, funkin_core::play::PlayNote)>; 2] = [vec![], vec![]];
        for side in 0..2 {
            let line = if side == 0 { &mut self.session.player } else { &mut self.session.opponent };
            for (i, mut n) in std::mem::take(&mut line.notes).into_iter().enumerate() {
                let t = to.get(&(side, i)).copied().unwrap_or(side);
                if t != side {
                    n.data.data = n.data.data.rem_euclid(4) + 4 * t as i32;
                }
                sides[t].push((Some((side as u64) << 32 | i as u64), n));
            }
        }
        let st = &mut self.scripts.state;
        let mut lanes: Vec<(u64, usize)> = vec![];
        let mut flags = vec![];
        for (k, m) in st.made_notes.iter_mut().enumerate().filter(|(_, m)| m.added) {
            let side = usize::from(!m.player);
            let data = funkin_core::song::SongNoteData { time: m.time_ms, data: (m.lane % 4 + 4 * side) as i32, length: m.length_ms, kind: m.kind.clone(), params: vec![] };
            let f = note_flags(&data);
            let mut n = funkin_core::play::PlayNote::new(data, f);
            n.direction = NoteDirection::from_index(m.lane).unwrap_or(n.direction);
            let id = 1 << 32 | (crate::scripting::MADE_NOTE + k as u64);
            lanes.push((id, m.lane));
            flags.extend(std::mem::take(&mut m.flags).into_iter().map(|(f, v)| (id, f, v)));
            sides[side].push((Some(id), n));
        }
        let mut ids: HashMap<u64, u64> = HashMap::new();
        for (side, mut l) in sides.into_iter().enumerate() {
            l.sort_by(|a, b| a.1.strum_time().total_cmp(&b.1.strum_time()));
            for (i, (old, _)) in l.iter().enumerate() {
                if let Some(old) = old {
                    ids.insert(*old, (side as u64) << 32 | i as u64);
                }
            }
            // The last that already came into view, where it is now.
            self.incoming[side] = l.iter().rposition(|(old, _)| old.is_some_and(|o| (o & 0xFFFF_FFFF) < came[(o >> 32) as usize & 1] as u64)).map_or(0, |i| i + 1);
            let line = if side == 0 { &mut self.session.player } else { &mut self.session.opponent };
            line.replace_notes(l.into_iter().map(|(_, n)| n).collect());
        }
        let now = |id: u64| ids.get(&id).copied();
        st.note_flag_vals = std::mem::take(&mut st.note_flag_vals).into_iter().filter(|((_, f), _)| f != "player").filter_map(|((id, f), v)| Some(((now(id)?, f), v))).collect();
        for (id, lane) in lanes {
            if let Some(id) = now(id).filter(|_| lane >= 4) {
                st.note_flag_vals.insert((id, "lane".into()), Value::Int(lane as i64));
            }
        }
        for (id, f, v) in flags {
            if let Some(id) = now(id) {
                st.note_flag_vals.insert((id, f.clone()), v.clone());
                st.note_flag_sets.push((id, f, v));
            }
        }
        st.note_info = std::mem::take(&mut st.note_info).into_iter().filter_map(|(id, v)| Some((now(id)?, v))).collect();
        st.note_ratings = std::mem::take(&mut st.note_ratings).into_iter().filter_map(|(id, v)| Some((now(id)?, v))).collect();
        macro_rules! follow {
            ($($f:ident),*) => {$({
                let mut new = [HashMap::new(), HashMap::new()];
                for side in 0..2 {
                    for (i, v) in std::mem::take(&mut st.strum[side].$f) {
                        if let Some(id) = now((side as u64) << 32 | i as u64) {
                            new[(id >> 32) as usize].insert((id & 0xFFFF_FFFF) as usize, v);
                        }
                    }
                }
                let [a, b] = new;
                (st.strum[0].$f, st.strum[1].$f) = (a, b);
            })*};
        }
        follow!(note_x, note_scale, note_alpha, note_angle, note_visible, note_art, note_flip, note_off, note_speed, note_shift, hold_x, hold_alpha, hold_visible, trail_art, trail_off, trail_scale, hit_health);
        self.hold_ticks = std::mem::take(&mut self.hold_ticks)
            .into_iter()
            .filter_map(|((s, i), v)| now((s as u64) << 32 | i as u64).map(|id| (((id >> 32) as usize, (id & 0xFFFF_FFFF) as usize), v)))
            .collect();
        self.lost_trails = std::mem::take(&mut self.lost_trails).into_iter().filter_map(|(i, a, b)| now(i as u64).filter(|id| id >> 32 == 0).map(|id| (id as usize, a, b))).collect();
        // (Kept as empty places, so the numbers scripts still hold stay right.)
        for m in st.made_notes.iter_mut().filter(|m| m.added) {
            m.added = false;
        }
        let incoming = self.incoming;
        st.coming = coming_notes(&self.session.player.notes, &self.session.opponent.notes);
        st.coming.retain(|(id, _)| (id & 0xFFFF_FFFF) as usize >= incoming[(id >> 32) as usize & 1]);
        self.session.tallies.total_notes = self.session.player.notes.iter().filter(|n| n.flags.scoreable).count() as u32;
        self.build_strum_note_data();
    }

    fn take_script_health(&mut self) {
        if std::mem::take(&mut self.scripts.state.health_set) {
            self.session.health = self.scripts.state.health.min(HEALTH_MAX);
        }
        // `PlayState.instance.songScore += ...` (Sonic Jam's taunt bonus).
        if std::mem::take(&mut self.scripts.state.score_set) {
            self.session.song_score = self.scripts.state.song_score;
        }
        if let Some([s, g, b, x]) = self.scripts.state.tallies_set.take() {
            let t = &mut self.session.tallies;
            (t.sick, t.good, t.bad, t.shit) = (s, g, b, x);
        }
        self.scripts.state.song_score = self.session.song_score;
        if let Some(c) = self.scripts.state.combo_set.take() {
            let t = &mut self.session.tallies;
            t.combo = c;
            t.max_combo = t.max_combo.max(c);
        }
        self.scripts.state.tallies = self.session.tallies;
    }

    /// The song script's `getStickerPackId` override, if any (the results screen's pack).
    pub fn song_sticker_pack(&mut self, audio: &Audio) -> Option<Option<String>> {
        let (d, v) = (self.request.difficulty.clone(), self.request.variation.clone());
        self.scripts.song_sticker_pack(audio, &d, &v)
    }

    /// `currentConversation.pause()` / `resume()` (the pause menu opening/closing).
    pub fn pause_conversation(&mut self, audio: &Audio, paused: bool) {
        if self.scripts.in_dialogue() {
            self.scripts.pause_dialogue(self.world.as_mut(), audio, paused);
        }
    }

    /// "Skip Dialogue" / "Restart Dialogue" (done on the next update).
    pub fn conversation_command(&mut self, restart: bool) {
        if self.scripts.in_dialogue() {
            self.dialogue_cmd = Some(restart);
        }
    }

    /// A key for `FlxG.keys` (Flixel code).
    /// A gamepad button (`FlxGamepadInputID`) for `FlxG.gamepads`.
    pub fn script_pad(&mut self, id: i64, pressed: bool) {
        let st = &mut self.scripts.state;
        if pressed {
            if st.pad_down.insert(id) {
                st.pad_pressed.insert(id);
            }
        } else if st.pad_down.remove(&id) {
            st.pad_released.insert(id);
        }
    }

    pub fn set_pad_connected(&mut self, on: bool) {
        self.scripts.state.pad_connected = on;
    }

    pub fn script_key(&mut self, code: i64, pressed: bool) {
        let st = &mut self.scripts.state;
        if pressed {
            if st.keys_down.insert(code) {
                st.keys_pressed.insert(code);
                self.precise.push((code, true, Instant::now()));
            }
        } else if st.keys_down.remove(&code) {
            st.keys_released.insert(code);
            self.precise.push((code, false, Instant::now()));
        }
    }

    /// A script cancelled the countdown (a cutscene): the song's audio stays paused.
    /// The song position (ms) as last updated.
    pub fn song_pos_ms(&self) -> f64 {
        self.song_pos
    }

    pub fn song_held(&self) -> bool {
        self.held
    }

    /// A `VideoCutscene` is up (the pause menu then offers Skip / Restart Cutscene).
    pub fn video_playing(&self) -> bool {
        self.video.is_some()
    }

    /// Hold the cutscene video's sound while the game is paused.
    pub fn pause_video(&mut self, audio: &Audio, paused: bool) {
        if let Some(v) = &mut self.video {
            v.set_paused(audio, paused);
        }
    }

    /// "Skip Cutscene": `VideoCutscene.finishVideo()`, as if it had ended.
    pub fn skip_video(&mut self) {
        if self.video.is_some() {
            self.scripts.state.video_finish = true;
        }
    }

    /// "Restart Cutscene": open the same video again from the start.
    pub fn restart_video(&mut self) {
        if self.video.is_some() {
            self.video = None;
            self.scripts.state.video_request = self.video_key.clone();
        }
    }

    pub fn cutscene_advance(&mut self) {
        self.scripts.state.cutscene_advance = true;
    }

    /// `onPause` for scripts. True when one cancelled it to show its own
    /// pause screen (a script substate), or one is already up.
    pub fn script_pause(&mut self, gfx: &mut Gfx, audio: &Audio) -> bool {
        // A dialogue has the game's own pause menu (with its Skip Dialogue).
        if self.scripts.state.psych_dialogue.is_some() {
            return false;
        }
        if self.scripts.state.sub_state.is_some() || self.scripts.state.open_sub.is_some() {
            return true;
        }
        // The song stands still under a script's pausing screen: its own keys work there.
        if self.scripts.state.screen_pauses {
            return true;
        }
        let was_open = self.scripts.state.rm_screen.is_some();
        let ev = crate::scripting::event(vec![("gitaroo", Value::Bool(false))]);
        self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onPause", ev.clone());
        let cancelled = ev.field("eventCanceled").is_some_and(|v| v.truthy());
        if !cancelled {
            self.scripts.rm_after(gfx, self.world.as_mut(), audio, "onPause", &ev);
        }
        // A screen that opened starts on the next frame: the press that opened
        // it isn't one made in it (Enter would choose its first item at once).
        if !was_open && self.scripts.state.rm_screen.is_some() {
            self.scripts.state.keys_pressed.clear();
            self.scripts.state.pad_pressed.clear();
        }
        cancelled
    }

    /// A script has set `isInCutscene` (its own cutscene or dialogue is up).
    pub fn script_cutscene(&self) -> bool {
        self.scripts.state.in_cutscene
    }

    /// `PlayState.mayPauseGame` (a script's cutscene may forbid pausing).
    pub fn may_pause(&self) -> bool {
        // (Psych has no pause until the countdown starts: a script's own screen may be up.)
        !self.scripts.state.no_pause && !(self.held && self.psych())
    }

    /// `CUTSCENE_ADVANCE` during a conversation.
    pub fn advance_conversation(&mut self) {
        self.advance_dialogue = true;
    }

    /// `PlayState.startCountdown`: tell the scripts; one may cancel it (for a
    /// cutscene), which holds the song until it calls `startCountdown` again.
    /// A note event whose `note` is the live note (`side` 0 = player), so scripts
    /// can move it (`event.note.x = ...`) as well as read its chart data.
    fn note_event_ref(&mut self, side: usize, idx: usize, judgement: Option<&str>) -> funkin_script::Value {
        let line = if side == 0 { &self.session.player } else { &self.session.opponent };
        let n = &line.notes[idx];
        let kind = n.data.kind.clone().unwrap_or_default();
        let ev = crate::scripting::note_event_params(&kind, n.direction.index(), side == 0, judgement, &n.data.params);
        let r = crate::scripting::note_ref(side, idx);
        if let (Some(plain), funkin_script::Value::Host(h)) = (ev.field("note"), &r) {
            // The strumline's own `SongNoteData` (so `noteData.indexOf(note.noteData)` finds it).
            let shared = match &self.scripts.state.strum_note_data[side] {
                funkin_script::Value::Array(a) => a.borrow().get(idx).cloned(),
                _ => None,
            };
            match shared {
                Some(d) => {
                    plain.set_field("noteData", d);
                }
                None => {
                    if let Some(d) = plain.field("noteData") {
                        fill_note_data(&d, n);
                    }
                }
            }
            self.scripts.state.note_info.insert(h.id, plain);
        }
        ev.set_field("note", r);
        ev
    }

    /// Each strumline's notes as `SongNoteData`, for `strumline.noteData`.
    fn build_strum_note_data(&mut self) {
        for side in 0..2 {
            self.build_side_note_data(side);
        }
    }

    fn build_side_note_data(&mut self, side: usize) {
        {
            let line = if side == 0 { &self.session.player } else { &self.session.opponent };
            self.scripts.state.strum_note_data[side] = side_note_data(&line.notes, side == 0);
        }
    }

    /// The notes that fly away from the receptors (`note.flies_out`), from the
    /// moment each is hit until it's off the screen.
    #[allow(clippy::too_many_arguments)]
    fn draw_fly_outs(&self, gfx: &mut Gfx, skin: &NoteSkin, ln: &Lanes, side: usize, xs: &[Option<f32>; MAX_KEY_COUNT], sy: f32, sign: f32, sa: f32, px_per_ms: f32) {
        let ss = &self.scripts.state.strum[side];
        let line = if side == 0 { &self.session.player } else { &self.session.opponent };
        let pos = self.song_pos;
        let quant = self.prefs.quant_notes && !skin.hold_pixel;
        for n in line.notes.iter().take_while(|n| n.strum_time() <= pos).filter(|n| n.flags.flies_out) {
            let lane = n.direction.index();
            // (A held one is let go of from its start: its end comes last, with the arrow.)
            let end = n.strum_time() + n.hold.as_ref().map_or(0.0, |h| h.full_sustain_length);
            let gone = |t: f64| (pos - t) as f32 * px_per_ms;
            let (near, far) = (gone(end), gone(n.strum_time()));
            let Some(cx) = xs.get(lane).copied().flatten().filter(|_| lane < ln.note_frames.len() && near < VIEW_H + 200.0) else { continue };
            let [fx, fy] = if ss.notes_follow { [ss.lane_off[lane][0] + ss.lane_fit[lane][0], ss.lane_off[lane][1] + ss.lane_fit[lane][1]] } else { [0.0, 0.0] };
            let ul = self.prefs.strum_offsets.lanes[side].get(lane).copied().unwrap_or([0.0; 2]);
            let (cx, sy) = (cx + fx + ul[0], sy + fy + ul[1]);
            let sign = ss.lane_down[lane].map_or(sign, |down| if down { -1.0 } else { 1.0 });
            let a = if ss.notes_fade { sa * ss.lane_alpha[lane] } else { sa };
            quant_draw(gfx, quant.then(|| self.quant_of(n.strum_time())), |gfx| {
                if end > n.strum_time() {
                    let y = sy - RECEPTOR_INITIAL_OFFSET + sign * near.max(0.0) + STRUMLINE_SIZE / 2.0 - ln.hold_off[1];
                    draw_hold(gfx, skin, ln, lane, cx - ln.hold_off[0], y, far - near.max(0.0), sign, a * self.hold_alpha, 1.0);
                }
                if near >= 0.0 {
                    let y = sy - RECEPTOR_INITIAL_OFFSET + sign * near + ln.note_h[lane] / 2.0;
                    skin.notes.draw_centered_xf(gfx, ln.note_frames[lane], cx - ln.nudge, y, ln.note_scale, ln.note_scale, 0.0, [1.0, 1.0, 1.0, a]);
                }
            });
        }
    }

    /// Tell scripts where the strumlines and their notes are this frame
    /// (`strumline.x`, `strumlineNotes.members`, `notes`, `holdNotes`), and drop
    /// last frame's note `y` changes. Returns the notes that just came into view.
    fn publish_strums(&mut self, gfx: &Gfx, skin: &NoteSkin) -> Vec<(usize, usize)> {
        use crate::scripting::NoteView;
        let pos = self.song_pos;
        let (xs, _) = self.layout(skin);
        let sign = if self.prefs.downscroll { -1.0 } else { 1.0 };
        let sy = self.strum_y(skin);
        let Some(ln) = self.lanes.take() else { return vec![] };
        let keys = self.keys.max(1);
        self.scripts.state.may_hit = self.session.player.notes_may_hit(pos);
        self.scripts.state.may_ghost_tap = self.session.player.may_ghost_tap(pos);
        let (rw, rh) = ln.strum_size;
        let lane_x = |cx: f32| cx - STRUMLINE_SIZE / 2.0;
        let hold_tex_w = gfx.texture_size(skin.hold).0;
        let mut incoming = vec![];
        let psych = self.psych();
        for side in 0..2 {
            let line = if side == 0 { &self.session.player } else { &self.session.opponent };
            let st = &mut self.scripts.state.strum[side];
            let fallback = if side == 0 { VIEW_W / 2.0 + self.strum_x } else { self.strum_x };
            let cxs: [f32; MAX_KEY_COUNT] = std::array::from_fn(|l| xs[side][l].unwrap_or(fallback + ln.xpos[side].get(l).copied().unwrap_or(l as f32 * NOTE_SPACING) + STRUMLINE_SIZE / 2.0));
            st.keys = keys;
            st.base = [lane_x(cxs[0]), sy];
            st.width = cxs[keys - 1] - cxs[0] + STRUMLINE_SIZE;
            st.height = rh;
            st.skin_scale = [ln.strum_scale, ln.note_scale];
            st.trail_from = Some(if skin.hold_pixel && psych {
                30.0
            } else {
                let note_w = ln.note_frames.first().and_then(|&f| skin.notes.frames.get(f)).map_or(0.0, |f| f.frame_w) * ln.note_scale;
                (note_w - hold_tex_w * (ln.hold_u[0][1] - ln.hold_u[0][0]) * ln.hold_scale) / 2.0
            });
            st.downscroll = self.prefs.downscroll;
            st.speed = self.scroll[side].at(pos) as f32;
            for lane in 0..keys {
                st.receptors[lane] = [lane_x(cxs[lane]) + RECEPTOR_INITIAL_OFFSET + ln.strum_off[0], sy + ln.strum_off[1], rw, rh];
                st.anims[lane] = match self.strums[side][lane] {
                    StrumAnim::Static => "static",
                    StrumAnim::Press => "press",
                    StrumAnim::Confirm { .. } => "confirm",
                    StrumAnim::ConfirmHold { .. } => "confirm-hold",
                };
                st.key_held[lane] = NoteDirection::from_index(lane).is_some_and(|d| line.is_key_held(d));
            }
            st.dy.clear();
            st.hold_dy.clear();
            st.notes.clear();
            st.holds.clear();
            let px_per_ms = (PIXELS_PER_MS * self.scroll[side].at(pos)) as f32;
            let horizon = pos + (720.0 / px_per_ms.max(1e-3) as f64);
            let start = line.cursor().min(line.notes.partition_point(|n| n.strum_time() < pos - 1000.0));
            let (ox, oy) = (st.off[0], st.off[1]);
            for (idx, n) in line.notes.iter().enumerate().skip(start).take_while(|(_, n)| n.strum_time() <= horizon) {
                let real = n.direction.index();
                let extra = real.checked_sub(keys).and_then(|l| st.extra.get(l)).map(|x| {
                    let [ax, ay, a] = x.at;
                    if x.skin { [ax - RECEPTOR_INITIAL_OFFSET - ln.strum_off[0], ay - ln.strum_off[1], a] } else { x.at }
                });
                // (A lane a script added is measured as an arrow's.)
                let lane = if extra.is_some() { real % keys } else { real };
                if lane >= ln.note_frames.len() {
                    continue;
                }
                let hold_w = hold_tex_w * (ln.hold_u[lane][1] - ln.hold_u[lane][0]) * ln.hold_scale;
                let (cx, sy) = extra.map_or((cxs[lane], sy), |[x, y, _]| (x + STRUMLINE_SIZE / 2.0, y));
                let sign = st.lane_down[lane].map_or(sign, |down| if down { -1.0 } else { 1.0 });
                let dist = ((n.strum_time() - pos) as f32) * px_per_ms;
                let f = &skin.notes.frames[ln.note_frames[lane]];
                let (w, h) = (f.frame_w * ln.note_scale, f.frame_h * ln.note_scale);
                let mut v = NoteView {
                    idx,
                    dir: real,
                    x: cx - ln.nudge - w / 2.0 + ox,
                    y: sy - RECEPTOR_INITIAL_OFFSET + sign * dist + oy,
                    w,
                    h,
                    hit: n.has_been_hit,
                    missed: n.has_missed,
                    strum_time: n.strum_time(),
                    ..Default::default()
                };
                if let Some(hd) = &n.hold {
                    let near = if hd.hit_note { dist.max(0.0) } else { dist };
                    v.has_hold = hd.full_sustain_length > 0.0;
                    v.hold_w = hold_w;
                    v.hold_x = cx - ln.hold_off[0] - hold_w / 2.0 + ox;
                    v.hold_y = sy - RECEPTOR_INITIAL_OFFSET + sign * near + STRUMLINE_SIZE / 2.0 - ln.hold_off[1] + oy;
                    v.sustain = hd.sustain_length;
                    v.full_sustain = hd.full_sustain_length;
                    v.hit = hd.hit_note || n.has_been_hit;
                    v.missed = hd.missed_note || n.has_missed;
                    if v.has_hold && hd.alive {
                        st.holds.push(v.clone());
                    }
                }
                if !n.has_been_hit {
                    st.notes.push(v);
                }
                if idx >= self.incoming[side] {
                    self.incoming[side] = idx + 1;
                    let id = (side as u64) << 32 | idx as u64;
                    self.scripts.state.coming.retain(|(i, _)| *i != id);
                    if !n.has_been_hit {
                        incoming.push((side, idx));
                    }
                }
            }
        }
        self.lanes = Some(ln);
        incoming
    }

    /// Before the HUD's first draw, give `healthBarBG.y` etc. their spots so
/// scripts that lay out around them in `onCountdownStart` read real values.
fn seed_hud_rects(&self, gfx: &Gfx, skin: &NoteSkin) {
    seed_hud(&self.scripts.state.hud, gfx, skin.health_bar, self.prefs.downscroll, &self.icons, self.health_lerp, self.world.as_ref().is_some_and(|w| w.psych));
}

/// An arrow's fade-in (alpha, y). Psych makes the arrows when the countdown
/// starts, so none show while a script holds it.
fn arrow_intro(&self, lane: usize) -> (f32, f32) {
    if self.held && self.world.as_ref().is_some_and(|w| w.psych) {
        return (0.0, 0.0);
    }
    arrow_fade(self.scene_time - self.arrows_from, lane)
}

fn start_countdown(&mut self, gfx: &mut Gfx, audio: &Audio) {
    // `song.on_start`: the script's own opening, instead of the countdown.
    let own = std::mem::take(&mut self.scripts.state.rm_on_start);
    if !own.is_null() {
        self.held = true;
        audio.set_paused(true);
        self.scripts.state.start_countdown = false;
        self.scripts.run_callback(gfx, self.world.as_mut(), audio, &own);
        return;
    }
    let ev = crate::scripting::event(vec![]);
    self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onCountdownStart", ev.clone());
    let mut cancelled = ev.field("eventCanceled").is_some_and(|v| v.truthy());
    // Cancelled, but the script set `isInCountdown = true` (and the Conductor to
    // the song's start): PlayState runs the clock on and starts the song with
    // no countdown shown. QT Rewired's Go Go Go does this after its intro.
    if std::mem::take(&mut self.scripts.state.in_countdown_set) && cancelled {
        cancelled = false;
        self.countdown_paused = true;
        self.countdown_shown = None;
        self.scripts.state.skip_countdown = true;
    }
    if !cancelled {
        self.scripts.state.countdown_started = true;
        self.scripts.state.hud_hidden = false;
    }
    if cancelled != self.held {
        if !cancelled && self.world.as_ref().is_some_and(|w| w.psych) {
            self.arrows_from = self.scene_time;
        }
        self.held = cancelled;
        audio.set_paused(cancelled);
    }
    if !cancelled {
        self.scripts.rm_after(gfx, self.world.as_mut(), audio, "onCountdownStart", &ev);
    }
}

/// Script cutscene requests: videos and restarting the countdown.
/// Dispatch `onSongEnd`; `false` if a script cancelled it.
fn song_end(&mut self, gfx: &mut Gfx, audio: &Audio) -> bool {
    self.scripts.state.ending = true;
    // `song.on_end`: the script's own ending first.
    let own = std::mem::take(&mut self.scripts.state.rm_on_end);
    if !own.is_null() {
        self.scripts.run_callback(gfx, self.world.as_mut(), audio, &own);
        return false;
    }
    let ev = crate::scripting::event(vec![]);
    self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onSongEnd", ev.clone());
    let cancelled = ev.field("eventCanceled").is_some_and(|v| v.truthy());
    if !cancelled {
        self.scripts.rm_after(gfx, self.world.as_mut(), audio, "onSongEnd", &ev);
    }
    !cancelled
}

/// `VideoCutscene`: open requested videos, play them, then fade out and run
/// the cutscene's follow-up (`onCutsceneFinish`).
fn update_cutscene(&mut self, gfx: &mut Gfx, audio: &Audio, elapsed: f64) {
    if let Some(i) = self.scripts.state.video_signal_fire.take() {
        self.scripts.video_signal(gfx, self.world.as_mut(), audio, i);
    }
    // A script's pauseVideo / resumeVideo / restartVideo (and its signal).
    let mut restarted = false;
    if let Some(ctl) = self.scripts.state.video_ctl.take() {
        if let Some(v) = &mut self.video {
            match ctl {
                0 | 1 => {
                    v.set_paused(audio, ctl == 0);
                    self.scripts.video_signal(gfx, self.world.as_mut(), audio, 1 + ctl as usize);
                }
                _ => {
                    self.video = None;
                    self.scripts.state.video_request = self.video_key.clone();
                    restarted = true;
                }
            }
        }
    }
    // A restarted song skips its intro video (STARTING cutscenes): straight to
    // what follows it, as when the video ends.
    if self.restart && !restarted && self.scripts.state.video_type == 0 && self.scripts.state.video_request.take().is_some() {
        self.scripts.state.video_finish = true;
    }
    // Options > Video Cutscenes off: every cutscene video finishes at once.
    if !self.prefs.video_cutscenes && self.scripts.state.video_request.take().is_some() {
        self.scripts.state.video_finish = true;
    }
    if let Some(key) = self.scripts.state.video_request.take() {
        self.video_key = Some(key.clone());
        self.video = None;
        self.video_fade = None;
        match self.open_video(&key) {
            Ok(v) => {
                self.video = Some(v);
                self.scripts.state.video_playing = true;
                self.scripts.video_signal(gfx, self.world.as_mut(), audio, if restarted { 3 } else { 0 });
            }
            Err(e) => {
                // As when a video can't play in the original: finish at once.
                log::warn!("cutscene {key}: {e}");
                self.scripts.state.video_finish = true;
            }
        }
    }
    if std::mem::take(&mut self.scripts.state.video_destroy) {
        self.video = None;
        self.video_fade = None;
        self.scripts.state.video_playing = false;
        self.scripts.state.video_finish = false;
    }
    let ended = self.video.as_mut().is_some_and(|v| v.update(elapsed as f32, gfx, audio));
    if ended || std::mem::take(&mut self.scripts.state.video_finish) {
        // `finishVideo`: drop the video, show the HUD, fade the black screen out.
        self.video = None;
        self.scripts.state.video_playing = false;
        self.scripts.state.hud_hidden = false;
        self.video_fade = Some((0.0, self.scripts.state.video_type));
    }
    if let Some((t, kind)) = &mut self.video_fade {
        *t += elapsed;
        if *t >= 0.5 {
            let kind = *kind;
            self.video_fade = None;
            self.scripts.dispatch(gfx, self.world.as_mut(), audio, "onVideoEnd", crate::scripting::event(vec![]));
            self.scripts.video_signal(gfx, self.world.as_mut(), audio, 4);
            match kind {
                0 => self.scripts.state.start_countdown = true,
                1 => self.scripts.state.end_song = true,
                _ => {}
            }
        }
    }
    if std::mem::take(&mut self.scripts.state.start_countdown) && self.held {
        self.start_countdown(gfx, audio);
    }
}

/// `Subtitles`: lines active at the instrumental's time, VCR 30 on a
/// half-transparent box, 139 px from the bottom (or the top in downscroll).
pub fn draw_subtitles(&self, gfx: &mut Gfx, vcr: Option<&crate::gfx::ttf::TtfFont>) {
    let Some(vcr) = vcr else { return };
    let t = self.song_pos - self.offset_ms;
    let script = if self.prefs.subtitles { self.scripts.state.script_subtitles() } else { None };
    let mut lines: Vec<&str> = Vec::new();
    if let Some(s) = &script {
        lines = s.iter().map(String::as_str).collect();
    } else {
        for s in self.subtitles.iter().filter(|s| t >= s.start && t <= s.end) {
            for (i, l) in s.text.lines().enumerate() {
                lines.insert(i, l);
            }
        }
    }
    if lines.is_empty() {
        return;
    }
    let line_h = 34.0;
    let h = lines.len() as f32 * line_h + 4.0;
    let w = lines.iter().map(|l| vcr.width(gfx, l, 30.0)).fold(0.0, f32::max) + 4.0;
    let y = if self.prefs.downscroll { 139.0 } else { VIEW_H - h - 139.0 };
    let x = (VIEW_W - w) / 2.0;
    gfx.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.5]);
    for (i, l) in lines.iter().enumerate() {
        let lw = vcr.width(gfx, l, 30.0);
        vcr.draw(gfx, l, (VIEW_W - lw) / 2.0 - 2.0, y + i as f32 * line_h, 30.0, WHITE);
    }
}

fn draw_popup(&self, gfx: &mut Gfx, _skin: &NoteSkin) {
    for p in &self.popups {
        let a = p.alpha();
        if a > 0.0 {
            let (x, y) = if p.pixel { (p.x.round(), p.y.round()) } else { (p.x, p.y) };
            gfx.sprite(p.tex, x, y, p.scale, [1.0, 1.0, 1.0, a]);
        }
    }
}

fn draw_countdown(&self, gfx: &mut Gfx, skin: &NoteSkin) {
    let Some((i, shown_at)) = self.countdown_shown else {
        return;
    };
    let age = (self.song_pos - shown_at) / self.beat_ms;
    if !(0.0..1.0).contains(&age) {
        return;
    }
    if let Some(t) = skin.countdown[i] {
        // screenCenter() on the scaled sprite; pixel styles fade in 8 steps.
        let (w, h) = gfx.texture_size(t);
        let s = skin.countdown_scale;
        let fade = if skin.countdown_pixel { stepped(age as f32, 8.0) } else { cube_in_out(age as f32) };
        let o = skin.countdown_off[i];
        let (x, y) = ((VIEW_W - w * s) / 2.0 + o[0], (VIEW_H - h * s) / 2.0 + o[1]);
        let e = &self.scripts.state.hud[crate::scripting::HUD_COUNTDOWN];
        e.rect.set([x, y, w * s, h * s]);
        if e.visible && !e.removed {
            gfx.sprite(t, e.pos[0].unwrap_or(x), e.pos[1].unwrap_or(y), s, [1.0, 1.0, 1.0, (1.0 - fade) * e.alpha]);
        }
    }
}

/// Options > HUD > Time Bar: a bar filling white with the song's progress,
/// with the time left (or the song's name) in VCR 32 over it, at the top
/// (bottom in downscroll). It fades in over 0.5 s when the song starts.
fn draw_time_bar(&self, gfx: &mut Gfx, vcr: Option<&TtfFont>) {
    let pos = self.song_pos;
    if pos < 0.0 || self.song_length_ms <= 0.0 {
        return;
    }
    let t = (pos / 500.0).min(1.0) as f32;
    let alpha = (1.0 - (t - 1.0) * (t - 1.0)).sqrt();
    let txt_y = if self.prefs.downscroll { VIEW_H - 44.0 } else { 19.0 };
    let txt_h = vcr.map(|v| v.text_height(32.0, 1)).unwrap_or(40.0);
    let (bw, bh) = ((VIEW_W * self.prefs.time_bar_length).floor(), 19.0);
    let bx = ((VIEW_W - bw) / 2.0).floor();
    let by = (txt_y + txt_h / 4.0).floor();
    let k = (pos / self.song_length_ms).clamp(0.0, 1.0) as f32;
    // Scripts may move, scale, recolour or hide the bar and its text.
    let hud = &self.scripts.state.hud;
    let (be, te) = (&hud[crate::scripting::HUD_TIME_BAR], &hud[crate::scripting::HUD_TIME_TEXT]);
    let (cw, ch) = (bw * be.scale[0], bh * be.scale[1]);
    let bx = be.pos[0].unwrap_or(bx);
    let by = be.pos[1].unwrap_or(by);
    be.rect.set([bx, by, bw, bh]);
    if be.visible && !be.removed {
        let a = alpha * be.alpha;
        let (x, y) = (bx + (bw - cw) / 2.0, by + (bh - ch) / 2.0);
        let (fill, empty) = self.scripts.state.hud_time_colors.unwrap_or(([1.0; 3], [0.0; 3]));
        gfx.rect(x, y, cw, ch, [0.0, 0.0, 0.0, a]);
        gfx.rect(x + 3.0, y + 3.0, cw - 6.0, ch - 6.0, [empty[0], empty[1], empty[2], a]);
        gfx.rect(x + 3.0, y + 3.0, ((cw - 6.0) * k).round(), ch - 6.0, [fill[0], fill[1], fill[2], a]);
    }
    let Some(v) = te.font.as_deref().or(vcr) else { return };
    let text = if let Some(t) = &te.text {
        t.clone()
    } else if self.prefs.time_bar == 2 {
        self.song_name.clone()
    } else {
        let left = ((self.song_length_ms - pos) / 1000.0).floor().max(0.0) as u64;
        format!("{}:{:02}", left / 60, left % 60)
    };
    let size = 32.0 * te.scale[1];
    let w = v.width(gfx, &text, size);
    let (tx, ty) = (te.pos[0].unwrap_or((VIEW_W - w) / 2.0), te.pos[1].unwrap_or(txt_y));
    te.rect.set([tx, ty, w, v.text_height(size, 1)]);
    if te.visible && !te.removed {
        crate::menus::options::draw_outlined_alpha(gfx, v, &text, tx, ty, size, 2.0, alpha * te.alpha);
    }
}

/// Psych's `botplayTxt`: 480 wide in the middle, under the time bar (over it in
/// downscroll) as in 0.6 and 0.7, fading in and out while botplay is on.
fn draw_botplay(&self, gfx: &mut Gfx, vcr: Option<&TtfFont>) {
    let hud = &self.scripts.state.hud;
    let e = &hud[crate::scripting::HUD_BOTPLAY];
    let Some(v) = e.font.as_deref().or(vcr) else { return };
    if !self.psych() || !self.session.config.botplay || !e.visible || e.removed {
        return;
    }
    let y = e.pos[1].unwrap_or(if self.prefs.downscroll { VIEW_H - 114.0 } else { 83.0 });
    let (x, w, size) = (e.pos[0].unwrap_or(400.0), 480.0, 32.0 * e.scale[1]);
    let lines: Vec<String> = e.text.as_deref().unwrap_or("BOTPLAY").split('\n').flat_map(|l| crate::menus::mods::wrap(gfx, v, l, size, w)).collect();
    e.rect.set([x, y, w, v.text_height(size, lines.len().max(1))]);
    let alpha = (1.0 - (self.scene_time * std::f32::consts::PI).sin()).clamp(0.0, 1.0) * e.alpha;
    for (i, l) in lines.iter().enumerate() {
        let lx = (x + (w - v.width(gfx, l, size)) / 2.0).floor();
        crate::menus::options::draw_outlined_alpha(gfx, v, l, lx, y + i as f32 * v.line_height(size), size, 1.25, alpha);
    }
}

/// The stats line under the health bar and the judgement counter, as the HUD
/// options set them. Only the score: the base game's spot at the bar's right.
fn draw_stats(&self, gfx: &mut Gfx, font: &Font, vcr: Option<&TtfFont>, bx: f32, by: f32, bw: f32) {
    use crate::menus::options_preview::{judgement_lines, stats_line, Stats};
    let t = &self.session.tallies;
    let now = self.scene_time;
    let nps = self.hit_times.iter().filter(|&&h| now - h < 1.0).count() as u32;
    let st = Stats { score: self.session.score() as i64, sick: t.sick, good: t.good, bad: t.bad, shit: t.shit, missed: t.missed, combo: t.combo, nps, botplay: self.session.config.botplay };
    let show = self.prefs.stats;
    let only_score = show.score && !(show.misses || show.accuracy || show.rating || show.fc || show.combo || show.nps);
    let text = if only_score && st.botplay { "Bot Play Enabled".to_owned() } else { stats_line(&show, &st) };
    let hud = &self.scripts.state.hud;
    let se = &hud[crate::scripting::HUD_SCORE];
    let text = se.text.clone().unwrap_or(text);
    let vcr = se.font.as_deref().or(vcr);
    if !text.is_empty() {
        let w = vcr.map_or(380.0, |v| text_w(gfx, v, &text));
        let (sx, sy) = if only_score { (bx + bw - 190.0, by + 30.0) } else { (((VIEW_W - w) / 2.0).floor(), by + 30.0) };
        let (sx, sy) = (se.pos[0].unwrap_or(sx), se.pos[1].unwrap_or(sy));
        se.rect.set([sx, sy, w.max(380.0), 20.0]);
        if se.visible && !se.removed && se.alpha > 0.0 {
            match vcr {
                Some(v) => draw_score_text(gfx, v, &text, sx, sy, se.alpha),
                None => {
                    font.draw(gfx, &text.to_uppercase(), sx, sy, 0.35, [1.0, 1.0, 1.0, se.alpha]);
                }
            }
        }
    }
    if show.judgements {
        if let Some(v) = vcr {
            let lines = judgement_lines(&st);
            let lh = v.line_height(16.0);
            let top = ((VIEW_H - lh * lines.len() as f32) / 2.0).floor();
            for (i, l) in lines.iter().enumerate() {
                draw_score_text(gfx, v, l, 4.0, top + i as f32 * lh, 1.0);
            }
        }
    }
}

/// `healthBarBG`, `healthBar` (an `FlxBar`, RIGHT_TO_LEFT, 100 divisions),
/// `scoreText` and the two health icons.
fn draw_hud(&self, gfx: &mut Gfx, skin: &NoteSkin, font: &Font, vcr: Option<&TtfFont>) {
    if self.prefs.time_bar != 0 {
        self.draw_time_bar(gfx, vcr);
    }
    let colored = self.prefs.colored_health_bar;
    let (bw, bh) = gfx.texture_size(skin.health_bar);
    let frac = (self.health_lerp / HEALTH_MAX).clamp(0.0, 1.0) as f32;
    let (bx, by, _, _, _) = {
        let hud = &self.scripts.state.hud;
        let (bg, bar) = (&hud[crate::scripting::HUD_BAR_BG], &hud[crate::scripting::HUD_BAR]);
        // A script's `healthBarBG.loadGraphic(..)`, position and bar size win.
        let (tex, bw, bh) = match bg.graphic {
            Some(t) => {
                let (w, h) = gfx.texture_size(t);
                (t, w, h)
            }
            None => (skin.health_bar, bw, bh),
        };
        let (tw, th) = (bw, bh);
        // Hitbox (placement) and drawn size: `setGraphicSize` scales about the
        // hitbox's centre until `updateHitbox` makes the new size the hitbox.
        let (bw, bh) = match (bg.gsize, bg.fit) {
            (Some(g), true) => (g[0], g[1]),
            _ => (bw, bh),
        };
        let (dw, dh) = bg.gsize.map_or((tw, th), |g| (g[0], g[1]));
        // A script putting the backing image over the bar (a frame with a hole).
        let bg_front = bg.z.unwrap_or(800) > bar.z.unwrap_or(801);
        let by = bg.pos[1].unwrap_or(bar_y(self.prefs.downscroll, self.world.as_ref().is_some_and(|w| w.psych)));
        let bx = bg.pos[0].unwrap_or(((1280.0 - bw) / 2.0).floor());
        bg.rect.set([bx, by, bw, bh]);
        let ix = bar.pos[0].unwrap_or(bx + 4.0);
        let iy = bar.pos[1].unwrap_or(by + 4.0);
        let iw = bar.size[0].unwrap_or((tw - 8.0).floor());
        let ih = bar.size[1].unwrap_or((th - 8.0).floor());
        bar.rect.set([ix, iy, iw, ih]);
        // The bar's drawn rectangle.
        let (fw, fh) = bar.gsize.filter(|_| !bar.fit).map_or((iw, ih), |g| (g[0].floor(), g[1].floor()));
        let (fx, fy) = (ix + ((iw - fw) / 2.0).round(), iy + ((ih - fh) / 2.0).round());
        bar.drawn_x.set(bar.gsize.is_some().then_some([fx, fw]));
        let draw_bg = |gfx: &mut Gfx| {
            if bg.visible && !bg.removed {
                let (x, y) = (bx + (bw - dw) / 2.0, by + (bh - dh) / 2.0);
                if bg.gsize.is_some() {
                    gfx.quad(tex, [0.0, 0.0, tw, th], [[x, y], [x + dw, y], [x + dw, y + dh], [x, y + dh]], [1.0, 1.0, 1.0, bg.alpha]);
                } else {
                    gfx.sprite(tex, bx, by, 1.0, [1.0, 1.0, 1.0, bg.alpha]);
                }
            }
        };
        if !bg_front {
            draw_bg(gfx);
        }
        if bar.visible && !bar.removed {
            // Colored Health Bar: the opponent's colour on the left, the player's on the
            // right, or the two a script picked. Off, it's red and green for mods too.
            let (empty, fill) = if let Some(c) = self.scripts.state.hud_bar_tint {
                (c, c)
            } else if let Some(c) = self.scripts.state.hud_bar_colors.filter(|_| colored) {
                c
            } else if colored {
                let color = |i: usize| self.icons[i].as_ref().map(|c| c.color).unwrap_or([161.0 / 255.0; 3]);
                let (p, o) = (color(0), color(1));
                ([o[0], o[1], o[2]], [p[0], p[1], p[2]])
            } else {
                ([1.0, 0.0, 0.0], [0.4, 1.0, 0.2])
            };
            let st = &self.scripts.state;
            let low = if st.hud_bar_tint.is_none() && st.hud_bar_colors.is_some() && colored { st.hud_bar_low } else { [None; 2] };
            // One side, fading to `low` at the bottom.
            let side = |gfx: &mut Gfx, x: f32, w: f32, c: [f32; 3], low: Option<[f32; 3]>| {
                let Some(l) = low else { return gfx.rect(x, fy, w, fh, [c[0], c[1], c[2], bar.alpha]) };
                let n = fh.round().max(1.0);
                for i in 0..n as usize {
                    let t = i as f32 / (n - 1.0).max(1.0);
                    let m = |k: usize| c[k] + (l[k] - c[k]) * t;
                    gfx.rect(x, fy + i as f32 * fh / n, w, fh / n, [m(0), m(1), m(2), bar.alpha]);
                }
            };
            side(gfx, fx, fw, empty, low[0]);
            let green = ((frac * 100.0).floor() * fw / 100.0).round();
            // A flipped bar (`healthBar.flipX`): the player's side fills from the left.
            let gx = if bar.flip == Some(true) { fx } else { fx + fw - green };
            side(gfx, gx, green, fill, low[1]);
        }
        if bg_front {
            draw_bg(gfx);
        }
        (bx, by, ix, iy, iw)
    };

    let _ = (bx, by, font);
}

/// `iconP1` (k = 0) / `iconP2` on the health bar, or where a script put it.
fn draw_icon(&self, gfx: &mut Gfx, k: usize) {
    let Some(icon) = &self.icons[k] else { return };
    let hud = &self.scripts.state.hud;
    let [ix, iy, iw, _] = hud[crate::scripting::HUD_BAR].rect.get();
    // A resized bar: the icons ride on what's drawn.
    let [ix, iw] = hud[crate::scripting::HUD_BAR].drawn_x.get().unwrap_or([ix, iw]);
    let e = &hud[crate::scripting::HUD_ICON_P1 + k];
    let mut r = icon.place(ix, iy, iw, self.health_lerp, self.world.as_ref().is_some_and(|w| w.psych));
    // In a song from Psych, scripts read and set the spot Psych has for it, which
    // the icon is drawn around.
    let spot = self.world.as_ref().is_some_and(|w| w.psych).then(|| icon.psych_spot(ix, iy, iw, self.health_lerp));
    let from = spot.map_or([0.0; 2], |p| [r[0] - p[0], r[1] - p[1]]);
    e.icon_at.set(spot);
    // A script's position sticks while `autoUpdate` is off.
    if !e.auto_update || e.pos.iter().any(Option::is_some) {
        r[0] = e.pos[0].map_or(r[0], |x| x + from[0]);
        r[1] = e.pos[1].map_or(r[1], |y| y + from[1]);
    }
    e.rect.set(r);
    if e.visible && !e.removed && e.alpha > 0.0 {
        icon.draw_at(gfx, r[0], r[1], [e.color[0], e.color[1], e.color[2], e.alpha], e.flip);
    }
}
}

/// Port of `SustainTrail.updateClipping` + `draw`: a hold trail `len` px long
/// from `near_y` (the end at the note), extending down (`sign` 1, upscroll) or
/// up (-1, downscroll), centred on `cx`.
///
/// The graphic holds 8 columns, (body, end cap) per direction. The body tiles
/// along the trail ending flush with the cap; the cap starts `endOffset` of the
/// graphic's height before the trail's end and runs on to `bottomClip`. Pixel
/// styles use `endOffset = bottomClip = 1`, the others 0.5 and 0.9.
#[allow(clippy::too_many_arguments)]
/// Psych Engine's note type for notes to avoid, kept by the mod converter.
pub const HURT_NOTE: &str = "Hurt Note";

/// How a note kind plays: Psych's Hurt Note is a note to avoid.
fn note_flags(n: &funkin_core::song::SongNoteData) -> NoteKindFlags {
    if n.kind() == Some("No Animation") {
        return NoteKindFlags { no_animation: true, no_miss_animation: true, ..Default::default() };
    }
    if n.kind() == Some(HURT_NOTE) {
        NoteKindFlags { scoreable: false, low_priority: true, ignore: true, hit_causes_miss: true, miss_health: Some(0.3), ..Default::default() }
    } else {
        NoteKindFlags::default()
    }
}

fn draw_hold(gfx: &mut Gfx, skin: &NoteSkin, ln: &Lanes, lane: usize, cx: f32, near_y: f32, len: f32, sign: f32, alpha: f32, wide: f32) {
let (tw, th) = gfx.texture_size(skin.hold);
let zoom = ln.hold_scale;
let [b0, b1, c0, c1] = ln.hold_u[lane];
let [bv0, bv1, cv0, cv1] = skin.hold_v[lane % 4];
let w = tw * (b1 - b0) * zoom * wide;
let color = [1.0, 1.0, 1.0, alpha];
let (x0, x1) = (cx - w / 2.0, cx + w / 2.0);
let (u_body, u_cap) = ((b0 * tw, (b1 - b0) * tw), (c0 * tw, (c1 - c0) * tw));
// From distance d0 to d1 along the trail, showing texture rows v0..v1 (0..1).
let mut seg = |(u, cw): (f32, f32), d0: f32, d1: f32, v0: f32, v1: f32| {
    let (y0, y1) = (near_y + sign * d0, near_y + sign * d1);
    gfx.quad(skin.hold, [u, v0 * th, cw, (v1 - v0) * th], [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], color);
};
if skin.hold_stretch {
    // Psych: the piece stretched along the trail, the end at its own height
    // (cut from its near side when the trail is shorter).
    let cap_h = (cv1 - cv0) * th * zoom;
    let body = len - cap_h;
    if body > 0.0 {
        // Run a pixel under the end, so no seam shows where they meet.
        seg(u_body, 0.0, (body + 1.5).min(len), bv0, bv1);
    }
    let shown = (len / cap_h.max(1e-3)).min(1.0);
    seg(u_cap, body.max(0.0), len, cv1 - (cv1 - cv0) * shown, cv1);
    return;
}
let (end_offset, bottom_clip) = if skin.hold_pixel { (1.0, 1.0) } else { (0.5, 0.9) };
let tile = th * zoom;
let bottom_h = tile * end_offset;
let part = len - bottom_h;
if part > 0.0 {
    // v = -(part - d) / tile with wrapping: whole tiles counted back from the cap.
    let mut end = part;
    while end > 0.0 {
        let start = (end - tile).max(0.0);
        seg(u_body, start, end, 1.0 - (end - start) / tile, 1.0);
        end = start;
    }
}
let cap_v0 = if part > 0.0 { 0.0 } else { (bottom_h - len) / tile };
seg(u_cap, part.max(0.0), len + tile * (bottom_clip - end_offset), cap_v0, bottom_clip);
}

/// Each strumline's lane centres (none: hidden) and opacity.
fn lane_layout(p: &PlayPrefs, keys: usize, ox: f32, xpos: &dyn Fn(usize, usize) -> f32) -> ([[Option<f32>; MAX_KEY_COUNT]; 2], [f32; 2]) {
    let lane = |base: f32, i: usize| base + i as f32 * NOTE_SPACING + STRUMLINE_SIZE / 2.0;
    let mut xs = [[None; MAX_KEY_COUNT]; 2];
    let mut alpha = [1.0, 1.0];
    if keys != 4 {
        for i in 0..keys {
            xs[0][i] = Some(VIEW_W / 2.0 + ox + xpos(0, i) + STRUMLINE_SIZE / 2.0);
            xs[1][i] = Some(ox + xpos(1, i) + STRUMLINE_SIZE / 2.0);
        }
    } else if p.middlescroll {
        let base = (VIEW_W - 4.0 * NOTE_SPACING) / 2.0;
        for i in 0..4 {
            xs[0][i] = Some(lane(base, i));
            // The opponent's lanes split to either side.
            xs[1][i] = Some(if i < 2 {
                lane(STRUMLINE_X_OFFSET, i)
            } else {
                lane(VIEW_W - STRUMLINE_X_OFFSET - 4.0 * NOTE_SPACING, i)
            });
        }
        alpha[1] = 0.35;
    } else {
        for i in 0..4 {
            xs[0][i] = Some(VIEW_W / 2.0 + ox + xpos(0, i) + STRUMLINE_SIZE / 2.0);
            xs[1][i] = Some(ox + xpos(1, i) + STRUMLINE_SIZE / 2.0);
        }
    }
    if p.hide_opponent {
        xs[1] = [None; MAX_KEY_COUNT];
    }
    (xs, alpha)
}

/// The strumlines' y (see [`PlayScene::strum_y`]). Psych songs have it where
/// Psych does, whatever the HUD shows: their scripts count on it.
fn strum_y_of(p: &PlayPrefs, psych: bool, off: [f32; 2], size: (f32, f32)) -> f32 {
    if psych {
        return if p.downscroll { VIEW_H - 150.0 } else { 50.0 } - off[1];
    }
    if p.time_bar != 0 {
        return if p.downscroll { VIEW_H - 190.0 } else { 50.0 } - off[1];
    }
    if p.downscroll {
        VIEW_H - size.1 - STRUMLINE_Y_OFFSET - off[1]
    } else {
        STRUMLINE_Y_OFFSET
    }
}

/// Psych's receptor hitbox is the arrow itself: the same middle, without the
/// room V-Slice's sheets leave around it.
fn psych_box(off: [f32; 2], size: (f32, f32), art: (f32, f32)) -> ([f32; 2], (f32, f32)) {
    ([off[0] + (size.0 - art.0) / 2.0, off[1] + (size.1 - art.1) / 2.0], art)
}

/// Where the receptors and the time bar will be, for scripts that read it as
/// they load, before the first frame places them.
fn seed_places(st: &mut crate::scripting::HostState, assets: &Assets, style: &str, p: &PlayPrefs, strum_x: f32) {
    let psych = strum_x == PSYCH_STRUM_X;
    if let Some((off, size, art, scale)) = crate::notestyle::receptor_box(assets, style) {
        let (off, size) = if psych { psych_box(off, size, art) } else { (off, size) };
        let off = if psych && st.pixel_notes { [-RECEPTOR_INITIAL_OFFSET, off[1]] } else { off };
        let sy = strum_y_of(p, psych, off, size);
        let (xs, _) = lane_layout(p, 4, strum_x, &|_, i| i as f32 * NOTE_SPACING);
        for (side, s) in st.strum.iter_mut().enumerate() {
            let line_x = if side == 0 { VIEW_W / 2.0 + strum_x } else { strum_x };
            let x = |l: usize| xs[side][l].map_or(line_x + l as f32 * NOTE_SPACING, |cx| cx - STRUMLINE_SIZE / 2.0);
            s.base = [x(0), sy];
            s.width = x(3) - x(0) + STRUMLINE_SIZE;
            s.height = size.1;
            s.skin_scale = scale;
            s.downscroll = p.downscroll;
            for l in 0..4 {
                s.receptors[l] = [x(l) + RECEPTOR_INITIAL_OFFSET + off[0], sy + off[1], size.0, size.1];
            }
        }
    }
    let text_y = if p.downscroll { VIEW_H - 44.0 } else { 19.0 };
    let w = (VIEW_W * p.time_bar_length).floor();
    st.hud[crate::scripting::HUD_TIME_BAR].rect.set([((VIEW_W - w) / 2.0).floor(), text_y + 10.0, w, 19.0]);
    st.hud[crate::scripting::HUD_TIME_TEXT].rect.set([(VIEW_W - 400.0) / 2.0, text_y, 400.0, 40.0]);
    st.hud[crate::scripting::HUD_BOTPLAY].rect.set([400.0, if p.downscroll { VIEW_H - 114.0 } else { 83.0 }, 480.0, 40.0]);
}

impl PlayScene {
    /// The script console (~): run a line of Mixtape in this song's scripts.
    pub fn console_eval(&mut self, gfx: &mut Gfx, audio: &Audio, src: &str) -> Result<Value, String> {
        self.scripts.console_eval(Some(gfx), self.world.as_mut(), audio, src)
    }
}

impl PlayScene {
/// Song events PlayState itself handles (`ScrollSpeed`, `SetHealthIcon`).
fn handle_event(&mut self, i: usize, step_ms: f64) {
    let ev = self.session.events[i].clone();
    self.handle_event_data(&ev, Some(i), step_ms);
}

/// [`Self::handle_event`] for an event that may not be in the chart (`i` None):
/// a Psych script's `triggerEvent`.
fn handle_event_data(&mut self, ev: &funkin_core::song::SongEventData, i: Option<usize>, step_ms: f64) {
    match ev.event_kind.as_str() {
        "ScrollSpeed" => {
            let m = ev.value_as_struct("scroll");
            let num = |k: &str| m.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
            let text = |k: &str| m.get(k).and_then(|v| v.as_str()).map(str::to_owned);
            let mut scroll = num("scroll").unwrap_or(1.0);
            if !m.get("absolute").and_then(|v| v.as_bool()).unwrap_or(false) {
                scroll *= self.scroll_speed;
            }
            let ease = text("ease").unwrap_or_else(|| "linear".into());
            let has_dir = ["in", "out", "inout"].iter().any(|d| ease.to_lowercase().ends_with(d));
            let dir = if has_dir || ease == "linear" || ease == "INSTANT" { String::new() } else { text("easeDir").unwrap_or_else(|| "In".into()) };
            if ease != "INSTANT" && !funkin_core::camera::ease_exists(&format!("{ease}{dir}")) {
                log::warn!("ScrollSpeed: invalid ease {ease}{dir}");
                return;
            }
            let dur = if ease == "INSTANT" { 0.0 } else { step_ms * num("duration").unwrap_or(4.0) };
            let sides: &[usize] = match text("strumline").as_deref().unwrap_or("both") {
                "player" => &[0],
                "opponent" => &[1],
                _ => &[0, 1],
            };
            let pos = self.song_pos;
            // tweenScrollSpeed: the last event's tweens jump to their targets first.
            for t in &mut self.scroll {
                *t = ScrollTween::hold(t.to);
            }
            for &s in sides {
                let from = self.scroll[s].at(pos);
                self.scroll[s] = ScrollTween { from, to: scroll, start: pos, dur, ease: format!("{ease}{dir}") };
            }
        }
        "SetHealthIcon" => {
            if let Some((side, icon)) = i.and_then(|i| self.icon_swaps.remove(&i)) {
                self.icons[side] = Some(icon);
            }
        }
        _ => {}
    }
}
}

/// `scoreText`: an `FlxBitmapText` in `vcr-bmp` (VCR at 16 px, whole-pixel
/// advances) with `letterSpacing = -1` and a 1 px black outline. Drawn from
/// the TrueType VCR, which sits a pixel right of and below the bitmap glyphs.
/// The health bar's y: 90% down (10% in downscroll); a percent higher
/// (lower) in a converted Psych song, as there.
fn bar_y(downscroll: bool, psych: bool) -> f32 {
    let edge = if psych { 0.11 } else { 0.1 };
    720.0 * if downscroll { edge } else { 1.0 - edge }
}

/// How wide `draw_score_text` draws `text`.
fn text_w(gfx: &mut Gfx, v: &TtfFont, text: &str) -> f32 {
    let mut buf = [0u8; 4];
    text.chars().map(|ch| v.width(gfx, ch.encode_utf8(&mut buf), 16.0).ceil() - 1.0).sum()
}

fn draw_score_text(gfx: &mut Gfx, v: &TtfFont, text: &str, x: f32, y: f32, alpha: f32) {
if alpha <= 0.0 {
    return;
}
let (x, y) = (x - 1.0, y - 1.0);
let mut xs = Vec::new();
let mut cx = x;
let mut buf = [0u8; 4];
for ch in text.chars() {
    let s: &str = ch.encode_utf8(&mut buf);
    xs.push((cx, ch));
    cx += v.width(gfx, s, 16.0).ceil() - 1.0;
}
// The outline first (all of it), then the white text over it.
for (dx, dy) in [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)] {
    for &(gx, ch) in &xs {
        v.draw(gfx, ch.encode_utf8(&mut buf), gx + dx, y + dy, 16.0, [0.0, 0.0, 0.0, alpha]);
    }
}
for &(gx, ch) in &xs {
    v.draw(gfx, ch.encode_utf8(&mut buf), gx, y, 16.0, [1.0, 1.0, 1.0, alpha]);
}
}

/// [`sung_by_gf`], unless a script changed it.
fn gf_sings(n: &funkin_core::play::PlayNote) -> bool {
    n.flags.spectator.unwrap_or_else(|| sung_by_gf(n.data.kind().unwrap_or(""), &n.data.params))
}

/// Girlfriend sings this note instead of its side's own character.
fn sung_by_gf(kind: &str, params: &[funkin_core::song::NoteParamData]) -> bool {
    funkin_core::rmformat::song::is_gf_kind(kind) || params.iter().any(|p| p.name == "gf" && p.value.as_bool() == Some(true))
}

/// The base game's song events, and whether each sets `processOldEvents`.
const BUILTIN_EVENTS: [(&str, bool); 14] = [
("stage.lights", true),
("AddCameraZoom", false),
("AltIdleAnimation", true),
("Alt Idle Animation", true),
("ScreenShake", false),
("FocusCamera", true),
("ZoomCamera", true),
("SetCameraBop", true),
("ScrollSpeed", true),
("SetHealthIcon", true),
("PlayAnimation", false),
("SetTargetBopSpeed", false),
("ChangeCharacter", true),
("prop.set", true),
];

/// `FlxStringUtil.formatMoney(n, false, true)`: 1234567 -> "1,234,567".
pub(crate) fn format_thousands(n: i64) -> String {
let digits = n.unsigned_abs().to_string();
let mut out = String::new();
for (i, c) in digits.chars().enumerate() {
    if i > 0 && (digits.len() - i) % 3 == 0 {
        out.push(',');
    }
    out.push(c);
}
if n < 0 {
    format!("-{out}")
} else {
    out
}
}

#[cfg(test)]
mod hud_tests {
use super::format_thousands;

#[test]
fn score_commas() {
    assert_eq!(format_thousands(0), "0");
    assert_eq!(format_thousands(999), "999");
    assert_eq!(format_thousands(1000), "1,000");
    assert_eq!(format_thousands(1234567), "1,234,567");
    assert_eq!(format_thousands(-12345), "-12,345");
}
}

/// `FlxEase.cubeInOut`.
fn cube_in_out(t: f32) -> f32 {
let t = t * 2.0;
if t < 1.0 {
    t * t * t / 2.0
} else {
    let t = t - 2.0;
    (t * t * t + 2.0) / 2.0
}
}

/// Compile `filters` and hand their (program, params) chain to `f`.
fn with_filters(gfx: &mut Gfx, filters: &[std::rc::Rc<std::cell::RefCell<crate::shaders::ShaderInst>>], f: impl FnOnce(&mut Gfx, &[(crate::gfx::shader::ShaderId, &crate::gfx::shader::ShaderParams)])) {
if filters.is_empty() {
    return;
}
// One at a time: a list may hold the same shader twice.
let ids: Vec<_> = filters.iter().map(|f| f.borrow_mut().program(gfx)).collect();
let held: Vec<_> = filters.iter().map(|f| f.borrow()).collect();
let chain: Vec<_> = held.iter().zip(ids).filter_map(|(f, id)| Some((id?, &f.params))).collect();
f(gfx, &chain);
}

/// Before the HUD's first draw, give `healthBarBG.y` etc. their spots so
/// scripts that lay out around them in `onCountdownStart` read real values.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn seed_hud(hud: &[crate::scripting::HudElem], gfx: &Gfx, bar_tex: TexId, downscroll: bool, icons: &[Option<HealthIcon>; 2], health: f64, psych: bool) {
    use crate::scripting::{HUD_BAR, HUD_BAR_BG, HUD_ICON_P1, HUD_SCORE};
    // Unplaced until it has a spot (`loadGraphic` may have set its size).
    if hud[HUD_BAR_BG].rect.get()[1] != 0.0 {
        return;
    }
    let (bw, bh) = gfx.texture_size(hud[HUD_BAR_BG].graphic.unwrap_or(bar_tex));
    let by = bar_y(downscroll, psych);
    let bx = ((1280.0 - bw) / 2.0).floor();
    let (bg, bar) = ([bx, by, bw, bh], [bx + 4.0, by + 4.0, (bw - 8.0).floor(), (bh - 8.0).floor()]);
    hud[HUD_BAR_BG].rect.set(bg);
    hud[HUD_BAR].rect.set(bar);
    hud[HUD_SCORE].rect.set([bg[0] + bg[2] - 190.0, bg[1] + 30.0, 380.0, 20.0]);
    for (k, icon) in icons.iter().enumerate() {
        if let Some(icon) = icon {
            hud[HUD_ICON_P1 + k].rect.set(icon.place(bar[0], bar[1], bar[2], health, psych));
            hud[HUD_ICON_P1 + k].icon_at.set(psych.then(|| icon.psych_spot(bar[0], bar[1], bar[2], health)));
        }
    }
}

/// A note's chart data as scripts read it (`noteData.time` / `length` / `data`).
/// A strumline's notes as `SongNoteData`.
fn side_note_data(notes: &[funkin_core::play::PlayNote], player: bool) -> Value {
    Value::array(
        notes
            .iter()
            .map(|n| {
                let kind = n.data.kind.clone().unwrap_or_default();
                let ev = crate::scripting::note_event_params(&kind, n.direction.index(), player, None, &n.data.params);
                let d = ev.field("note").and_then(|p| p.field("noteData")).unwrap_or(Value::Null);
                fill_note_data(&d, n);
                d
            })
            .collect(),
    )
}

/// Every note by its time, a hold's trail right after it (`strum.coming`).
/// Notes at the same time go by strumline and lane.
fn coming_notes(player: &[funkin_core::play::PlayNote], opponent: &[funkin_core::play::PlayNote]) -> Vec<(u64, bool)> {
    let mut all: Vec<(f64, u64, bool)> = [player, opponent]
        .iter()
        .enumerate()
        .flat_map(|(side, l)| l.iter().enumerate().map(move |(i, n)| ((n.strum_time() * 100.0).round(), (side as u64) << 32 | i as u64, n.hold.is_some() && n.data.length > 0.0)))
        .collect();
    let lane = |id: u64| [player, opponent][(id >> 32) as usize][(id & 0xFFFF_FFFF) as usize].direction.index();
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| (a.1 >> 32, lane(a.1)).cmp(&(b.1 >> 32, lane(b.1)))));
    all.into_iter().flat_map(|(_, id, hold)| std::iter::once((id, false)).chain(hold.then_some((id, true)))).collect()
}

fn fill_note_data(d: &funkin_script::Value, n: &funkin_core::play::PlayNote) {
    d.set_field("length", funkin_script::Value::Float(n.data.length));
    d.set_field("time", funkin_script::Value::Float(n.strum_time()));
    // The chart's own column: multikey scripts tell the sides apart by `data / KEY_COUNT`.
    d.set_field("data", funkin_script::Value::Int(n.data.data as i64));
}

/// The options menu's live preview (`menus::options_preview`): this same song
/// code, playing by itself in a corner of the menu.
impl PlayScene {
    /// Look at `focus` (world space) and take over the stats of the run it replaces.
    pub(crate) fn preview_begin(&mut self, focus: Option<[f64; 2]>, subtitle: &str, tallies: funkin_core::scoring::Tallies, score: f64, health: f64) {
        if let (Some(w), Some(p)) = (&mut self.world, focus) {
            w.camera.follow_point = p;
            w.camera.snap();
        }
        if let Some(w) = &mut self.world {
            w.camera.bops_started = true;
        }
        if self.prefs.subtitles && !subtitle.is_empty() {
            self.subtitles = vec![Subtitle { start: 0.0, end: f64::MAX, text: subtitle.to_owned() }];
        }
        self.preview_stats(tallies, score, health);
        self.health_lerp = health;
    }

    pub(crate) fn preview_stats(&mut self, tallies: funkin_core::scoring::Tallies, score: f64, health: f64) {
        self.popup_combo = tallies.combo;
        self.session.tallies = tallies;
        self.session.song_score = score;
        self.session.health = health;
    }

    pub(crate) fn preview_state(&self) -> (funkin_core::scoring::Tallies, f64, f64) {
        (self.session.tallies.clone(), self.session.song_score, self.session.health)
    }

    /// When the note `performer_keys` wants pressed in `lane` is due.
    pub(crate) fn preview_due(&self, lane: usize) -> Option<f64> {
        let line = &self.session.player;
        line.notes.iter().skip(line.cursor()).find(|n| n.direction.index() == lane && !n.has_been_hit && !n.has_missed).map(|n| n.strum_time())
    }

    /// A stray press now is one Ghost Tapping forgives (none of the player's
    /// notes are on screen).
    pub(crate) fn preview_stray(&self) -> bool {
        self.session.player.may_ghost_tap(self.song_pos)
    }

    /// Where the stats line is.
    pub(crate) fn preview_stats_y(&self) -> f32 {
        self.scripts.state.hud[crate::scripting::HUD_BAR_BG].rect.get()[1] + 30.0
    }

    /// The middle of the player and the opponent (world space).
    pub(crate) fn preview_focus(&self) -> Option<[f64; 2]> {
        let w = self.world.as_ref()?;
        let [a, b] = [0, 1].map(|i| w.chars[i].as_ref().map(|c| c.focus));
        let (a, b) = (a?, b?);
        Some([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0 + 40.0])
    }

    fn tune(p: &mut PlayPrefs, new: &PlayPrefs) {
        p.strumline_bg = new.strumline_bg;
        p.splash_alpha = new.splash_alpha;
        p.note_splashes = new.note_splashes;
        p.colored_health_bar = new.colored_health_bar;
        p.stats = new.stats;
        p.zoom_camera = new.zoom_camera;
        p.time_bar_length = new.time_bar_length;
        p.angled_notes = new.angled_notes;
        p.hide_opponent = new.hide_opponent;
        p.ghost_tapping = new.ghost_tapping;
        p.strum_offsets = new.strum_offsets;
    }

    /// Go from the options `asked` for to `new`: those that only change how
    /// things are drawn take effect as they are. False: the song needs setting
    /// up again.
    pub(crate) fn preview_tune(&mut self, asked: &PlayPrefs, new: &PlayPrefs) -> bool {
        let old = self.prefs.clone();
        Self::tune(&mut self.prefs, new);
        let mut same = asked.clone();
        Self::tune(&mut same, new);
        self.session.config.ghost_tapping = new.ghost_tapping;
        if let Some(w) = &mut self.world {
            w.zoom_camera = new.zoom_camera;
        }
        if old.note_splashes && !new.note_splashes {
            self.splashes = [vec![], vec![]];
            self.covers = [[None; MAX_KEY_COUNT]; 2];
        }
        same == *new
    }

    /// Where a receptor is drawn (x, y, w, h); Drum Mode: the drum's target.
    pub(crate) fn preview_receptor(&self, side: usize, lane: usize) -> [f32; 4] {
        if self.prefs.drum {
            let cy = if self.prefs.downscroll { VIEW_H - DRUM_Y } else { DRUM_Y };
            return [DRUM_TARGET_X - DRUM_H / 2.0, cy - DRUM_H / 2.0, DRUM_H, DRUM_H];
        }
        let st = &self.scripts.state.strum[side];
        let [x, y, w, h] = st.receptors[lane];
        let [ox, oy] = self.prefs.strum_offsets.lane(side, lane);
        // (Its frame is bigger than the arrow.)
        let s = STRUMLINE_SIZE;
        [x + ox + (w - s) / 2.0, y + oy + (h - s) / 2.0, s, s]
    }
}
