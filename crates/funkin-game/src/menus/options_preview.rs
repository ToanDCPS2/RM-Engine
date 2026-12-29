//! The options menu's live preview: a small song on the Main Stage (Boyfriend,
//! Girlfriend and Daddy Dearest) running in a corner of the menu with the
//! player's settings as they are now, so changing an option changes the
//! picture straight away.
//!
//! It is the song code itself ([`PlayScene`]) with a silent clock of its own,
//! so what it shows is what a song does. Options about the window, screenshots
//! or cutscenes play a short scene around it ([`Demo`]).

use std::cell::RefCell;
use std::time::Instant;

use funkin_core::play::NoteDirection;
use funkin_core::scoring::Tallies;
use funkin_core::song::SongRegistry;

use crate::assets::Assets;
use crate::audio::{Audio, Pcm};
use crate::gfx::ttf::TtfFont;
use crate::gfx::{Affine, Gfx, MaskOp, TexId, VIEW_H, VIEW_W, WHITE};
use crate::overlay::{DebugOverlay, PREVIEW_FADE_IN, PREVIEW_FADE_OUT, PREVIEW_HOLD, PREVIEW_INITIAL_DELAY, TRAY_SCALE};
use crate::play::{NoteSkin, PlayPrefs, PlayScene, Playtest};
use crate::settings::{Lighting3d, Settings};
use crate::stage3d::format::Stage3d;
use crate::stage3d::scene::{Eye, Scene};

use super::Fonts;

const BPM: f64 = 100.0;
const BEAT_MS: f64 = 60_000.0 / BPM;
/// The song's length, and where the preview starts in it (so the time bar has
/// something to show).
const LENGTH_MS: f64 = 180_000.0;
const START_MS: f64 = 64.0 * BEAT_MS;

/// One singer's four beats: beat, lane, hold (beats). Beats, halves, thirds
/// and quarters, so Quant Notes shows its colours; a chord for Drum Mode.
const PHRASE: [(f64, i32, f64); 10] = [
    (0.0, 0, 0.0),
    (0.5, 2, 0.0),
    (1.0, 1, 0.0),
    (4.0 / 3.0, 3, 0.0),
    (5.0 / 3.0, 0, 0.0),
    (2.0, 1, 0.0),
    (2.0, 2, 0.0),
    (2.25, 0, 0.0),
    (2.5, 3, 0.0),
    (3.0, 1, 0.75),
];

/// What the preview plays besides the song.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Demo {
    #[default]
    Song,
    /// The player hits notes all the time (splashes, note colours).
    Hits,
    /// A close-up of the stats line under the health bar.
    Stats,
    /// A close-up of the judgement counter.
    Judgements,
    /// These receptors ([player, opponent]) are marked (a lane; none: all four).
    Lanes([bool; 2], Option<usize>),
    /// A close-up of the picture's own pixels.
    Lens,
    /// [`Demo::Lens`] on a slanted edge (the note highway's).
    Edge,
    /// A small 3D room, and [`Demo::Lens`] on it.
    Room,
    Lens3d,
    Subtitle,
    /// A flash on every bar.
    Flash,
    /// Presses with no note to hit.
    GhostTap,
    /// The R key.
    Reset,
    Naughty,
    Video,
    Fullscreen,
    Unfocus,
    Launcher,
    Screenshot,
    Volume,
    /// The measured frame rate.
    Fps,
    Debug,
    /// The global offset, on a time line.
    Offset,
}

pub struct LivePreview {
    scene: Option<PlayScene>,
    /// Setting the song up failed: not tried again until an option changes.
    failed: bool,
    /// Silent; its clock is the preview's song time.
    audio: Audio,
    /// The options the song was set up with.
    asked: PlayPrefs,
    /// The note skin it plays with, when it isn't the game's current one.
    skin: Option<NoteSkin>,
    /// Song time (ms).
    song: f64,
    demo: Demo,
    /// Seconds since the demo began.
    t: f32,
    /// A stray press being held, and until when (song ms).
    stray: Option<(usize, f64)>,
    last_stray: i64,
    /// How the song being played was made.
    turns: Turns,
    /// Frames and seconds counted, and the frame rate last worked out.
    fps: (u32, f32, f32),
    tray: Option<(TexId, Vec<TexId>)>,
    /// The 3D options' room, once one is looked at.
    room: RefCell<Option<Scene>>,
    /// The texture scope of what it loads besides the song.
    scope: usize,
}

fn sample_tallies() -> Tallies {
    Tallies { sick: 96, good: 4, combo: 100, max_combo: 100, total_notes_hit: 100, ..Default::default() }
}
const SAMPLE_SCORE: f64 = 12400.0;
const SAMPLE_HEALTH: f64 = 1.2;

/// Who sings when.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Turns {
    /// A bar each.
    Each,
    /// Both, every bar.
    Both,
    /// The player only every fourth bar (long waits, for Ghost Tapping).
    Waits,
}

impl Turns {
    fn of(demo: Demo) -> Self {
        match demo {
            Demo::Hits => Self::Both,
            Demo::GhostTap => Self::Waits,
            _ => Self::Each,
        }
    }

    /// (player, opponent) in bar `bar`.
    fn who(self, bar: i32) -> (bool, bool) {
        match self {
            Self::Each => (bar % 2 == 1, bar % 2 == 0),
            Self::Both => (true, true),
            Self::Waits => (bar % 4 == 3, bar % 4 != 3),
        }
    }
}

/// The preview's song.
fn song(turns: Turns) -> Option<funkin_core::song::Song> {
    let meta = serde_json::json!({
        "version": "2.2.0", "songName": "Bopeebo", "artist": "Kawai Sprite",
        "timeChanges": [{ "t": 0, "bpm": BPM }],
        "playData": {
            "difficulties": ["normal"], "songVariations": [],
            "characters": { "player": "bf", "girlfriend": "gf", "opponent": "dad" },
            "stage": "mainStage", "noteStyle": "funkin"
        }
    });
    let mut notes = Vec::new();
    let bars = (LENGTH_MS / BEAT_MS / 4.0) as i32 - 1;
    for bar in 0..bars {
        let (player, opponent) = turns.who(bar);
        for (b, lane, hold) in PHRASE {
            // Every other turn mirrored.
            let lane = if bar % 4 >= 2 { 3 - lane } else { lane };
            for (sings, first) in [(player, 0), (opponent, 4)] {
                if sings {
                    notes.push(serde_json::json!({ "t": (bar as f64 * 4.0 + b) * BEAT_MS, "d": lane + first, "l": hold * BEAT_MS }));
                }
            }
        }
    }
    let chart = serde_json::json!({ "version": "2.0.0", "scrollSpeed": { "default": 1.8 }, "events": [], "notes": { "normal": notes } });
    let metadata: funkin_core::song::SongMetadata = serde_json::from_value(meta).map_err(|e| log::warn!("options preview: {e}")).ok()?;
    let chart: funkin_core::song::SongChartData = serde_json::from_value(chart).map_err(|e| log::warn!("options preview: {e}")).ok()?;
    let v = funkin_core::song::SongVariation { metadata, chart };
    Some(funkin_core::song::Song { id: "optionspreview".into(), variations: [("default".to_owned(), v)].into_iter().collect() })
}

impl LivePreview {
    pub fn new(gfx: &mut Gfx, assets: &Assets) -> Self {
        let scope = gfx.new_scope();
        let tray = gfx.with_scope(scope, |gfx| {
            let b = assets.texture(gfx, "default:soundtray/volumebox").ok()?;
            Some((b, (1..=10).filter_map(|i| assets.texture(gfx, &format!("default:soundtray/bars_{i}")).ok()).collect()))
        });
        Self {
            scene: None,
            failed: false,
            audio: Audio::detached(),
            asked: PlayPrefs::default(),
            skin: None,
            song: START_MS,
            demo: Demo::Song,
            t: 0.0,
            stray: None,
            last_stray: 0,
            turns: Turns::Each,
            fps: (0, 0.0, 0.0),
            tray,
            room: RefCell::new(None),
            scope,
        }
    }

    /// Free the art it loaded (the menu is closing).
    pub fn release(&mut self, gfx: &mut Gfx) {
        self.drop_scene(gfx);
        self.room.replace(None);
        gfx.release_textures(self.scope);
    }

    fn drop_scene(&mut self, gfx: &mut Gfx) {
        if let Some(mut s) = self.scene.take() {
            s.unload_scripts(gfx, &self.audio);
            gfx.release_textures(s.tex_mark);
        }
    }

    /// Set the song up with `prefs`, going on from where it was.
    fn build(&mut self, gfx: &mut Gfx, assets: &Assets, registry: &SongRegistry, skin: &NoteSkin, prefs: PlayPrefs) {
        let began = Instant::now();
        self.asked = prefs.clone();
        self.stray = None;
        let kept = self.scene.as_ref().map(|s| s.preview_state());
        // The old run's art is taken over, not read again.
        let old = self.scene.take().map_or(0, |mut s| {
            s.unload_scripts(gfx, &self.audio);
            s.tex_mark
        });
        gfx.adopt_from(old);
        self.audio.set_time(self.song);
        self.turns = Turns::of(self.demo);
        let Some(song) = song(self.turns) else {
            self.failed = true;
            return;
        };
        // A silent track, at a rate low enough to weigh nothing.
        let rate = 100;
        let inst = Pcm { samples: vec![0.0; (LENGTH_MS / 1000.0) as usize * rate as usize * 2], rate };
        crate::play::set_playtest(Some(Playtest { song, inst: Some(inst), player_voices: vec![], opponent_voices: vec![], preview: true, minimal: false, song_scripts: false, volumes: None }));
        let request = funkin_core::state::PlayRequest {
            song_id: "optionspreview".into(),
            difficulty: "normal".into(),
            variation: "default".into(),
            playlist: vec![],
            is_story: false,
            level_id: None,
            instrumental: None,
        };
        let prefs = PlayPrefs { skip_ms: self.song, restart: true, ..prefs };
        // (The song opens a texture scope; the menu's comes back after.)
        let audio = &self.audio;
        let made = gfx.with_scope(0, |gfx| PlayScene::new(gfx, assets, registry, audio, request, 0.0, false, prefs, false));
        crate::play::set_playtest(None);
        match made {
            Ok(mut s) => {
                let (tallies, score, health) = kept.unwrap_or((sample_tallies(), SAMPLE_SCORE, SAMPLE_HEALTH));
                let focus = s.preview_focus();
                s.preview_begin(focus, "Beep bop skee dah!", tallies, score, health);
                if s.note_style == skin.id {
                    self.skin = None;
                } else if self.skin.as_ref().is_none_or(|k| k.id != s.note_style) {
                    let style = s.note_style.clone();
                    self.skin = gfx.with_scope(self.scope, |gfx| NoteSkin::load(gfx, assets, &style)).map_err(|e| log::warn!("options preview: {e}")).ok();
                }
                self.scene = Some(s);
                self.failed = false;
            }
            Err(e) => {
                log::warn!("options preview: {e}");
                self.failed = true;
            }
        }
        gfx.release_textures(old);
        log::debug!("options preview: set up in {:?}", began.elapsed());
    }

    /// Run a frame of the song and of `demo`.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, dt: f32, gfx: &mut Gfx, assets: &Assets, registry: &SongRegistry, skin: &NoteSkin, settings: &Settings, demo: Demo) {
        self.fps.0 += 1;
        self.fps.1 += dt;
        if self.fps.1 >= 0.5 {
            self.fps = (0, 0.0, self.fps.0 as f32 / self.fps.1);
        }
        if demo != self.demo {
            // Misses from stray presses don't stay for the next option.
            if self.demo == Demo::GhostTap {
                if let Some(s) = &mut self.scene {
                    s.preview_stats(sample_tallies(), SAMPLE_SCORE, SAMPLE_HEALTH);
                }
            }
            self.demo = demo;
            self.t = 0.0;
        }
        self.t += dt;
        if let Some(r) = self.room.get_mut() {
            r.update(dt, (BEAT_MS / 4.0) as f32);
        }
        let mut prefs = PlayPrefs::of(settings);
        prefs.subtitles &= demo == Demo::Subtitle;
        if demo == Demo::Edge {
            prefs.note_highway = true;
            prefs.drum = false;
        }
        if !self.held(settings) {
            self.song += dt.min(0.05) as f64 * 1000.0;
        }
        let over = self.song >= LENGTH_MS - 5000.0;
        if over {
            self.song = START_MS;
        }
        let tuned = match &mut self.scene {
            Some(s) => s.preview_tune(&self.asked, &prefs),
            None => self.failed && self.asked == prefs,
        };
        // The miss just shown isn't the new setting's doing: start afresh.
        if demo == Demo::GhostTap && self.asked.ghost_tapping != prefs.ghost_tapping {
            if let Some(s) = &mut self.scene {
                s.preview_stats(sample_tallies(), SAMPLE_SCORE, SAMPLE_HEALTH);
            }
            self.build(gfx, assets, registry, skin, prefs);
        } else if over || !tuned || (self.turns != Turns::of(demo) && !self.failed) {
            self.build(gfx, assets, registry, skin, prefs);
        } else {
            self.asked = prefs;
        }
        let Some(s) = &mut self.scene else { return };
        self.audio.set_time(self.song);
        let now = Instant::now();
        for (lane, down) in s.performer_keys(0) {
            let dir = NoteDirection::from_index(lane).expect("four lanes");
            if down {
                // Right on the note, however long this frame took.
                self.audio.set_time(s.preview_due(lane).unwrap_or(self.song));
                s.key_down(&self.audio, dir, now);
                self.audio.set_time(self.song);
            } else if self.stray.is_none_or(|(l, _)| l != lane) {
                s.key_up(dir);
            }
        }
        // Ghost Tapping: a press on each beat of the opponent's turn.
        if let Some((lane, _)) = self.stray.filter(|(_, until)| self.song >= *until) {
            s.key_up(NoteDirection::from_index(lane).expect("four lanes"));
            self.stray = None;
        }
        let beat = (self.song / BEAT_MS).floor() as i64;
        if demo == Demo::GhostTap && beat != self.last_stray && s.preview_stray() {
            self.last_stray = beat;
            let lane = beat.rem_euclid(4) as usize;
            s.key_down(&self.audio, NoteDirection::from_index(lane).expect("four lanes"), now);
            self.stray = Some((lane, self.song + 220.0));
        }
        s.update(gfx, &self.audio, self.skin.as_ref().unwrap_or(skin));
        // It never dies, and never fills the bar: both sides' colours show.
        let (tallies, score, health) = s.preview_state();
        let kept = health.clamp(0.3, SAMPLE_HEALTH + 0.1);
        if health != kept {
            s.preview_stats(tallies, score, kept);
        }
    }

    /// Where in its loop of `len` seconds the demo is.
    fn at(&self, len: f32) -> f32 {
        self.t % len
    }

    /// The song stands still.
    fn held(&self, settings: &Settings) -> bool {
        match self.demo {
            // (So the picture taken is the one on screen.)
            Demo::Screenshot => true,
            Demo::Unfocus => settings.auto_pause && self.at(6.0) >= 2.5 && self.at(6.0) < 5.2,
            _ => false,
        }
    }

    /// The song's screen, into `at` of the rectangle being drawn.
    fn draw_song(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, at: [f32; 4]) {
        // A window in the picture: nothing of the song outside it.
        let part = at[2] < VIEW_W;
        if part {
            clip_begin(gfx, at);
        }
        let base = gfx.base;
        let to = fit(at);
        gfx.base = Some(base.map_or(to, |b| b.then(&to)));
        match &self.scene {
            Some(s) => {
                s.draw(gfx, self.skin.as_ref().unwrap_or(skin), &fonts.bold, fonts.vcr.as_ref());
                s.draw_subtitles(gfx, fonts.vcr.as_ref());
            }
            None => gfx.begin([0.16, 0.12, 0.2, 1.0]),
        }
        gfx.set_transform(Affine::IDENTITY);
        gfx.base = base;
        if part {
            clip_end(gfx, at);
        }
    }

    /// Draw the preview into `rect` (x, y, w, h; 16:9), clipped to it.
    /// Returns a line saying what is going on, for under it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings, rect: [f32; 4], debug: &DebugOverlay) -> String {
        const FULL: [f32; 4] = [0.0, 0.0, VIEW_W, VIEW_H];
        clip_begin(gfx, rect);
        gfx.base = Some(fit(rect));
        let vcr = fonts.vcr.as_ref();
        let mut note = String::new();
        match self.demo {
            Demo::Fullscreen | Demo::Unfocus | Demo::Launcher => note = self.draw_window_demo(gfx, fonts, skin, settings),
            Demo::Video if settings.video_cutscenes && self.at(7.0) < 3.5 => {
                draw_video(gfx, vcr, self.at(7.0) / 3.5);
                note = "The song's cutscene plays first.".into();
            }
            Demo::Room | Demo::Lens3d => self.draw_room(gfx, rect),
            _ => self.draw_song(gfx, fonts, skin, FULL),
        }
        match self.demo {
            Demo::Stats => {
                let y = self.scene.as_ref().map_or(678.0, |s| s.preview_stats_y());
                self.draw_closeup(gfx, fonts, skin, [240.0, y - 10.0, 800.0, 44.0], [0.0, 325.0, VIEW_W, 70.4]);
            }
            Demo::Judgements => self.draw_closeup(gfx, fonts, skin, [0.0, 304.0, 130.0, 112.0], [420.0, 170.0, 440.0, 379.0]),
            Demo::Lanes(sides, lane) => self.draw_marks(gfx, settings, sides, lane),
            Demo::Subtitle if !settings.subtitles => note = "No subtitles.".into(),
            Demo::Flash => {
                let k = (self.song / BEAT_MS).rem_euclid(4.0) as f32 / 0.35;
                // (Off, the menus and the songs that look at it don't flash.)
                if k < 1.0 && settings.flashing_lights {
                    gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [1.0, 1.0, 1.0, 0.85 * (1.0 - k)]);
                }
                note = if settings.flashing_lights { "Flashes are shown." } else { "No flashes in menus, or in songs that check this." }.into();
            }
            Demo::GhostTap => {
                let on = settings.ghost_tapping;
                if self.stray.is_some() {
                    let c = if on { [0.6, 1.0, 0.6, 1.0] } else { [1.0, 0.4, 0.4, 1.0] };
                    label(gfx, vcr, if on { "Pressed: no harm" } else { "Pressed: a miss!" }, VIEW_H / 2.0 - 30.0, 46.0, c);
                }
                note = if on { "A press with no note to hit does nothing." } else { "A press with no note to hit counts as a miss." }.into();
            }
            Demo::Reset => {
                let t = self.at(5.0);
                let off = settings.no_reset;
                if !off && t >= 2.4 {
                    gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 1.0]);
                    label(gfx, vcr, "GAME OVER", VIEW_H / 2.0 - 40.0, 80.0, [1.0, 0.3, 0.3, 1.0]);
                }
                if (1.6..2.4).contains(&t) {
                    draw_key(gfx, vcr, "R", VIEW_W / 2.0, VIEW_H / 2.0, true);
                }
                note = if off { "Pressing R in a song does nothing." } else { "Pressing R in a song is an instant game over." }.into();
            }
            Demo::Naughty => {
                let t = if settings.naughtyness { "\"What the hell was that?!\"" } else { "\"What the **** was that?!\"" };
                label(gfx, vcr, t, VIEW_H / 2.0 - 30.0, 46.0, WHITE);
                note = if settings.naughtyness { "Swearing and rough scenes are left in." } else { "Swearing and rough scenes are toned down." }.into();
            }
            Demo::Video if !settings.video_cutscenes => note = "Straight to the song, no cutscene.".into(),
            Demo::Video if note.is_empty() => note = "Then the song starts.".into(),
            Demo::Screenshot => note = self.draw_screenshot(gfx, fonts, skin, settings),
            Demo::Volume => {
                if let Some((b, bars)) = &self.tray {
                    let k = 2.2;
                    let (w, _) = gfx.texture_size(*b);
                    let x = (VIEW_W - w * TRAY_SCALE * k) / 2.0;
                    gfx.sprite(*b, x, 20.0, TRAY_SCALE * k, WHITE);
                    let level = if settings.muted { 0 } else { settings.volume.clamp(0, 10) as usize };
                    let (bx, by) = (x + 9.0 * k, 20.0 + 5.0 * k);
                    if let Some(&back) = bars.last() {
                        gfx.sprite(back, bx, by, TRAY_SCALE * k, [1.0, 1.0, 1.0, 0.4]);
                    }
                    for &bar in bars.iter().take(level) {
                        gfx.sprite(bar, bx, by, TRAY_SCALE * k, WHITE);
                    }
                }
                note = if settings.muted { "Muted.".into() } else { format!("Volume {}%", settings.volume.clamp(0, 10) * 10) };
            }
            Demo::Fps => {
                let t = format!("{:.0} FPS", self.fps.2);
                label(gfx, vcr, &t, VIEW_H / 2.0 - 40.0, 64.0, [1.0, 0.9, 0.5, 1.0]);
                note = "The frame rate you are getting now.".into();
            }
            Demo::Debug => {
                // Twice its size, to be read in the small picture.
                gfx.set_transform(Affine::scale(2.0, 2.0));
                debug.draw(gfx, settings.debug_display, settings.debug_display_bg as f32 / 100.0);
                gfx.set_transform(Affine::IDENTITY);
                if settings.debug_display == crate::settings::DebugDisplay::Off {
                    note = "Nothing extra on screen.".into();
                }
            }
            Demo::Room => {
                note = match settings.lighting_3d {
                    Lighting3d::Maps => "Only the sun casts shadows; the lamp shines through things.",
                    Lighting3d::Screen => "Shadows from what's on screen.",
                    Lighting3d::Rays => "True shadows, and colour bouncing off the walls.",
                }
                .into()
            }
            Demo::Offset => note = self.draw_offset(gfx, vcr, settings),
            _ => {}
        }
        gfx.base = None;
        clip_end(gfx, rect);
        // The smoothing options: the finished picture's own pixels, magnified.
        if matches!(self.demo, Demo::Lens | Demo::Edge | Demo::Lens3d) {
            let z = 156.0;
            let zoom = 6.0;
            let to = [rect[0] + rect[2] - z - 12.0, rect[1] + 12.0, z, z];
            // Boyfriend's face, or the board's slanted edge.
            let [cx, cy] = if self.demo == Demo::Lens3d {
                [rect[0] + rect[2] * 0.76, rect[1] + rect[3] * 0.37]
            } else if self.demo == Demo::Edge { [rect[0] + rect[2] * 0.56, rect[1] + rect[3] * 0.73] } else { [rect[0] + rect[2] * 0.665, rect[1] + rect[3] * 0.56] };
            let from = [cx - z / zoom / 2.0, cy - z / zoom / 2.0, z / zoom, z / zoom];
            for (r, w) in [(to, 3.0), (from, 1.5)] {
                gfx.rect(r[0] - w, r[1] - w, r[2] + 2.0 * w, w, WHITE);
                gfx.rect(r[0] - w, r[1] + r[3], r[2] + 2.0 * w, w, WHITE);
                gfx.rect(r[0] - w, r[1], w, r[3], WHITE);
                gfx.rect(r[0] + r[2], r[1], w, r[3], WHITE);
            }
            gfx.lens = Some((from, to));
            note = if self.demo == Demo::Edge { "Smooths slanted edges (the Note Highway's). x6 zoom." } else { "Zoomed in x6." }.into();
        }
        note
    }

    /// The 3D options' room, at the size it's seen at.
    fn draw_room(&self, gfx: &mut Gfx, rect: [f32; 4]) {
        let mut room = self.room.borrow_mut();
        if room.is_none() {
            match Stage3d::parse(include_str!("../stage3d/preview_room.json")) {
                Ok(doc) => *room = Some(Scene::new(gfx, Default::default(), doc, self.scope)),
                Err(e) => log::warn!("options preview: {e}"),
            }
        }
        let Some(r) = room.as_mut() else { return };
        let k = gfx.canvas_scale();
        let eye = Eye { pos: [2.2, 2.5, 6.0], look: [-0.25, 1.05, -0.6], fov: 0.68 };
        let (w, h) = ((rect[2] * k).round().max(1.0), (rect[3] * k).round().max(1.0));
        let t = r.render(gfx, None, &eye, w as u32, h as u32, false, false);
        gfx.image(t, [0.0, 0.0, w, h], 0.0, 0.0, VIEW_W, VIEW_H, WHITE);
    }

    /// Part of the song's screen (`from`), bigger, in a frame at `to`.
    fn draw_closeup(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, from: [f32; 4], to: [f32; 4]) {
        gfx.rect(to[0] - 6.0, to[1] - 6.0, to[2] + 12.0, to[3] + 12.0, WHITE);
        clip_begin(gfx, to);
        let k = to[2] / from[2];
        self.draw_song(gfx, fonts, skin, [to[0] - from[0] * k, to[1] - from[1] * k, VIEW_W * k, VIEW_H * k]);
        clip_end(gfx, to);
    }

    /// Frames around the receptors a control or position option is about.
    fn draw_marks(&self, gfx: &mut Gfx, settings: &Settings, sides: [bool; 2], lane: Option<usize>) {
        let Some(s) = &self.scene else { return };
        let a = 0.7 + 0.3 * (self.t * 6.0).sin();
        for side in 0..2 {
            if !sides[side] || (side == 1 && settings.hide_opponent_notes) {
                continue;
            }
            for l in 0..4 {
                if lane.is_some_and(|x| x != l) {
                    continue;
                }
                let [x, y, w, h] = s.preview_receptor(side, l);
                let (p, t) = (4.0, 7.0);
                let c = [1.0, 0.9, 0.3, a];
                gfx.rect(x - p, y - p, w + 2.0 * p, t, c);
                gfx.rect(x - p, y + h + p - t, w + 2.0 * p, t, c);
                gfx.rect(x - p, y - p + t, t, h + 2.0 * (p - t), c);
                gfx.rect(x + w + p - t, y - p + t, t, h + 2.0 * (p - t), c);
            }
        }
    }

    /// The game's window on a desktop.
    fn draw_window_demo(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings) -> String {
        let vcr = fonts.vcr.as_ref();
        for i in 0..24 {
            let k = i as f32 / 23.0;
            gfx.rect(0.0, i as f32 * 30.0, VIEW_W, 30.0, [0.1 + 0.12 * k, 0.38 + 0.25 * k, 0.72 + 0.05 * k, 1.0]);
        }
        let bar = |gfx: &mut Gfx| {
            gfx.rect(0.0, VIEW_H - 44.0, VIEW_W, 44.0, [0.06, 0.09, 0.14, 0.95]);
            gfx.rect(14.0, VIEW_H - 34.0, 24.0, 24.0, [0.45, 0.8, 1.0, 1.0]);
        };
        let game = [210.0, 80.0, 860.0, 483.75];
        match self.demo {
            Demo::Fullscreen => {
                let t = self.at(6.0);
                bar(gfx);
                if t < 1.2 {
                    return "Starting the game...".into();
                }
                if settings.auto_fullscreen {
                    self.draw_song(gfx, fonts, skin, [0.0, 0.0, VIEW_W, VIEW_H]);
                    "It starts filling the whole screen.".into()
                } else {
                    window(gfx, vcr, game, "RM Engine", true);
                    self.draw_song(gfx, fonts, skin, game);
                    "It starts in a window.".into()
                }
            }
            Demo::Launcher => {
                let t = self.at(7.0);
                bar(gfx);
                if t < 1.0 {
                    return "Starting the game...".into();
                }
                if settings.show_launcher && t < 4.0 {
                    let r = [340.0, 120.0, 600.0, 400.0];
                    window(gfx, vcr, r, "RM Engine Launcher", true);
                    gfx.rect(r[0], r[1], r[2], r[3], [0.86, 0.93, 0.98, 1.0]);
                    for i in 0..4 {
                        gfx.rect(r[0] + 24.0, r[1] + 24.0 + i as f32 * 64.0, r[2] - 48.0, 52.0, [1.0, 1.0, 1.0, 1.0]);
                        gfx.rect(r[0] + 34.0, r[1] + 34.0 + i as f32 * 64.0, 32.0, 32.0, [0.35, 0.65, 0.9, 1.0]);
                        gfx.rect(r[0] + 80.0, r[1] + 44.0 + i as f32 * 64.0, 220.0 - 30.0 * (i % 3) as f32, 12.0, [0.55, 0.62, 0.7, 1.0]);
                    }
                    let press = t > 3.6;
                    gfx.rect(r[0] + 200.0, r[1] + 312.0, 200.0, 60.0, if press { [0.2, 0.5, 0.25, 1.0] } else { [0.35, 0.75, 0.4, 1.0] });
                    if let Some(f) = vcr {
                        let w = f.width(gfx, "PLAY", 34.0);
                        f.draw(gfx, "PLAY", r[0] + 300.0 - w / 2.0, r[1] + 324.0, 34.0, WHITE);
                    }
                    return "The launcher opens first (mods and updates).".into();
                }
                window(gfx, vcr, game, "RM Engine", true);
                self.draw_song(gfx, fonts, skin, game);
                if settings.show_launcher { "Then the game." } else { "Straight into the game." }.into()
            }
            _ => {
                let t = self.at(6.0);
                let away = (2.5..5.2).contains(&t);
                bar(gfx);
                window(gfx, vcr, game, "RM Engine", !away);
                self.draw_song(gfx, fonts, skin, game);
                if away {
                    let r = [560.0, 250.0, 600.0, 360.0];
                    window(gfx, vcr, r, "Another program", true);
                    gfx.rect(r[0], r[1], r[2], r[3], [0.97, 0.97, 0.98, 1.0]);
                    for i in 0..7 {
                        gfx.rect(r[0] + 26.0, r[1] + 30.0 + i as f32 * 44.0, 520.0 - 70.0 * (i % 3) as f32, 14.0, [0.7, 0.73, 0.78, 1.0]);
                    }
                }
                match (away, settings.auto_pause) {
                    (false, _) => "Playing.",
                    (true, true) => "Another window is in front: the game waits.",
                    (true, false) => "Another window is in front: the game goes on.",
                }
                .into()
            }
        }
    }

    /// A screenshot being taken: the pointer, the flash and the small picture.
    fn draw_screenshot(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings) -> String {
        let t = self.at(6.0) - 1.2;
        let pointer = [760.0, 330.0];
        let hidden = settings.screenshot_hide_mouse && (0.0..0.5).contains(&t);
        if !hidden {
            draw_pointer(gfx, pointer, 3.0);
        }
        if settings.flashing_lights && (0.0..0.15).contains(&t) {
            gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [1.0, 1.0, 1.0, 1.0 - t / 0.15]);
        }
        // The picture shows up at once, or after the file is written.
        let late = if settings.screenshot_preview_on_save { 0.9 } else { 0.0 };
        let e = t - late - PREVIEW_INITIAL_DELAY;
        let end = PREVIEW_FADE_IN + PREVIEW_HOLD + PREVIEW_FADE_OUT;
        if settings.screenshot_fancy_preview && (0.0..end).contains(&e) {
            let (a, dy) = if e < PREVIEW_FADE_IN {
                let k = funkin_core::camera::ease("quartOut", (e / PREVIEW_FADE_IN) as f64) as f32;
                (k, -10.0 * (1.0 - k))
            } else if e < PREVIEW_FADE_IN + PREVIEW_HOLD {
                (1.0, 0.0)
            } else {
                let k = funkin_core::camera::ease("quartInOut", ((e - PREVIEW_FADE_IN - PREVIEW_HOLD) / PREVIEW_FADE_OUT) as f64) as f32;
                (1.0 - k, 10.0 * k)
            };
            // Bigger than the real one (a fifth of the screen), to be seen here.
            let (w, h) = (VIEW_W * 0.36, VIEW_H * 0.36);
            let (x, y) = (12.0, 12.0 + dy);
            gfx.rect(x, y, w + 16.0, h + 16.0, [1.0, 1.0, 1.0, a]);
            if a > 0.5 {
                self.draw_song(gfx, fonts, skin, [x + 8.0, y + 8.0, w, h]);
                if !settings.screenshot_hide_mouse {
                    draw_pointer(gfx, [x + 8.0 + pointer[0] * 0.36, y + 8.0 + pointer[1] * 0.36], 3.0 * 0.36 * 1.6);
                }
            }
        }
        if t < 0.0 {
            "Taking a screenshot...".into()
        } else if t < late && settings.screenshot_fancy_preview {
            "Saving the file...".into()
        } else {
            match (settings.screenshot_fancy_preview, settings.screenshot_hide_mouse) {
                (false, true) => "Saved. No picture is shown; the pointer isn't in it.",
                (false, false) => "Saved. No picture is shown; the pointer is in it.",
                (true, true) => "Saved. The pointer isn't in the picture.",
                (true, false) => "Saved. The pointer is in the picture.",
            }
            .into()
        }
    }

    /// The beat heard and the note's moment, on a time line.
    fn draw_offset(&self, gfx: &mut Gfx, vcr: Option<&TtfFont>, settings: &Settings) -> String {
        let ms = settings.global_offset as f32;
        let (cx, y) = (VIEW_W / 2.0, VIEW_H / 2.0);
        gfx.rect(140.0, y - 110.0, VIEW_W - 280.0, 220.0, [0.0, 0.0, 0.0, 0.72]);
        gfx.rect(180.0, y - 3.0, VIEW_W - 360.0, 6.0, [1.0, 1.0, 1.0, 0.6]);
        // The song's position runs `offset` ahead of what is heard.
        let x = cx - (ms * 1.2).clamp(-440.0, 440.0);
        gfx.rect(cx - 5.0, y - 50.0, 10.0, 100.0, [0.45, 0.8, 1.0, 1.0]);
        gfx.rect(x - 5.0, y - 36.0, 10.0, 72.0, [1.0, 0.85, 0.3, 1.0]);
        if let Some(f) = vcr {
            for (s, x, y, c) in [("BEAT YOU HEAR", cx, y - 92.0, [0.45, 0.8, 1.0, 1.0]), ("NOTE", x, y + 62.0, [1.0, 0.85, 0.3, 1.0])] {
                let w = f.width(gfx, s, 32.0);
                f.draw(gfx, s, x - w / 2.0, y, 32.0, c);
            }
        }
        match settings.global_offset {
            0 => "Notes line up with the music as it is.".into(),
            n if n > 0 => format!("Notes come {n} ms before the beat you hear."),
            n => format!("Notes come {} ms after the beat you hear.", -n),
        }
    }
}

/// Outlined text in the middle of the screen.
fn label(gfx: &mut Gfx, f: Option<&TtfFont>, t: &str, y: f32, size: f32, c: [f32; 4]) {
    let Some(f) = f else { return };
    let w = f.width(gfx, t, size);
    gfx.rect((VIEW_W - w) / 2.0 - 20.0, y - 8.0, w + 40.0, size + 20.0, [0.0, 0.0, 0.0, 0.65]);
    f.draw(gfx, t, (VIEW_W - w) / 2.0, y, size, c);
}

/// A key cap around (cx, cy).
fn draw_key(gfx: &mut Gfx, f: Option<&TtfFont>, t: &str, cx: f32, cy: f32, down: bool) {
    let s = 120.0;
    let d = if down { 8.0 } else { 0.0 };
    gfx.rect(cx - s / 2.0, cy - s / 2.0 + 14.0, s, s, [0.3, 0.33, 0.4, 1.0]);
    gfx.rect(cx - s / 2.0, cy - s / 2.0 + d, s, s, [0.92, 0.94, 0.97, 1.0]);
    if let Some(f) = f {
        let w = f.width(gfx, t, 70.0);
        f.draw(gfx, t, cx - w / 2.0, cy - 40.0 + d, 70.0, [0.12, 0.14, 0.2, 1.0]);
    }
}

/// A mouse pointer with its tip at `p`.
fn draw_pointer(gfx: &mut Gfx, p: [f32; 2], k: f32) {
    let white = gfx.white();
    for (grow, c) in [(1.6, [0.0, 0.0, 0.0, 1.0]), (0.0, WHITE)] {
        let g = grow * k;
        let q = |x: f32, y: f32| [p[0] + x * k, p[1] + y * k];
        let (a, b, d, e) = (q(0.0, 0.0), q(12.0, 12.0), q(5.0, 12.5), q(0.0, 17.0));
        let out = |v: [f32; 2], x: f32, y: f32| [v[0] + x * g, v[1] + y * g];
        gfx.quad(white, [0.0, 0.0, 1.0, 1.0], [out(a, -0.7, -1.6), out(b, 1.6, 0.7), out(d, 0.0, 0.8), out(e, -0.7, 1.8)], c);
    }
}

/// A window's frame and title bar around `r`.
fn window(gfx: &mut Gfx, f: Option<&TtfFont>, r: [f32; 4], title: &str, active: bool) {
    gfx.rect(r[0] + 8.0, r[1] - 28.0, r[2] + 6.0, r[3] + 46.0, [0.0, 0.0, 0.0, 0.3]);
    gfx.rect(r[0] - 4.0, r[1] - 40.0, r[2] + 8.0, r[3] + 44.0, if active { [0.75, 0.88, 0.97, 1.0] } else { [0.6, 0.65, 0.7, 1.0] });
    if let Some(f) = f {
        f.draw(gfx, title, r[0] + 8.0, r[1] - 33.0, 24.0, if active { [0.1, 0.15, 0.25, 1.0] } else { [0.35, 0.38, 0.42, 1.0] });
    }
    gfx.rect(r[0] + r[2] - 40.0, r[1] - 34.0, 38.0, 26.0, if active { [0.85, 0.3, 0.3, 1.0] } else { [0.5, 0.5, 0.52, 1.0] });
}

/// A made-up cutscene, `k` of the way through.
fn draw_video(gfx: &mut Gfx, f: Option<&TtfFont>, k: f32) {
    gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 1.0]);
    // A slow pan over a night sky, letterboxed.
    gfx.rect(0.0, 90.0, VIEW_W, 540.0, [0.12, 0.1, 0.3, 1.0]);
    for i in 0..14 {
        let x = (i as f32 * 173.0 - k * 120.0).rem_euclid(VIEW_W);
        gfx.rect(x, 120.0 + (i * 71 % 250) as f32, 5.0, 5.0, WHITE);
    }
    gfx.rect(0.0, 480.0, VIEW_W, 150.0, [0.05, 0.05, 0.14, 1.0]);
    for i in 0..9 {
        let h = 90.0 + (i * 53 % 140) as f32;
        gfx.rect(i as f32 * 170.0 - k * 200.0, 480.0 - h, 120.0, h, [0.05, 0.05, 0.14, 1.0]);
    }
    if let Some(f) = f {
        let w = f.width(gfx, "CUTSCENE", 64.0);
        f.draw(gfx, "CUTSCENE", (VIEW_W - w) / 2.0, 300.0, 64.0, [1.0, 1.0, 1.0, 0.9]);
    }
    gfx.rect(0.0, VIEW_H - 14.0, VIEW_W * k, 14.0, [0.9, 0.25, 0.25, 1.0]);
}

/// What the stats line and judgement counter show.
pub struct Stats {
    pub score: i64,
    pub sick: u32,
    pub good: u32,
    pub bad: u32,
    pub shit: u32,
    pub missed: u32,
    pub combo: u32,
    pub nps: u32,
    pub botplay: bool,
}

impl Stats {
    fn judged(&self) -> u32 {
        self.sick + self.good + self.bad + self.shit + self.missed
    }

    /// Hit percentage: sick 1, good 0.67, bad 0.34, shit 0 of every note
    /// judged (0..=1); `None` before the first.
    pub fn accuracy(&self) -> Option<f64> {
        let n = self.judged();
        (n > 0).then(|| ((self.sick as f64 + self.good as f64 * 0.67 + self.bad as f64 * 0.34) / n as f64).clamp(0.0, 1.0))
    }

    pub fn rating(&self) -> &'static str {
        let Some(a) = self.accuracy() else { return "?" };
        const NAMES: [(&str, f64); 9] = [("You Suck!", 0.2), ("Shit", 0.4), ("Bad", 0.5), ("Bruh", 0.6), ("Meh", 0.69), ("Nice", 0.7), ("Good", 0.8), ("Great", 0.9), ("Sick!", 1.0)];
        NAMES.iter().find(|(_, max)| a < *max).map_or("Perfect!!", |(n, _)| n)
    }

    /// SFC, GFC, FC, SDCB or Clear ("" before the first note).
    pub fn fc(&self) -> &'static str {
        if self.judged() == 0 {
            ""
        } else if self.missed == 0 {
            if self.bad > 0 || self.shit > 0 {
                "FC"
            } else if self.good > 0 {
                "GFC"
            } else {
                "SFC"
            }
        } else if self.missed < 10 {
            "SDCB"
        } else {
            "Clear"
        }
    }
}

/// Which stats the HUD options put under the health bar.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StatShow {
    pub score: bool,
    pub misses: bool,
    pub accuracy: bool,
    pub rating: bool,
    pub fc: bool,
    pub combo: bool,
    pub nps: bool,
    pub judgements: bool,
}

impl StatShow {
    pub fn of(s: &Settings) -> Self {
        Self {
            score: s.hud_score,
            misses: s.hud_misses,
            accuracy: s.hud_accuracy,
            rating: s.hud_rating,
            fc: s.hud_fc,
            combo: s.hud_combo,
            nps: s.hud_nps,
            judgements: s.judgement_counter,
        }
    }
}

/// The stats line under the health bar: the parts the HUD options turn on,
/// joined with " | " ("" with none on).
pub fn stats_line(s: &StatShow, st: &Stats) -> String {
    let mut parts = Vec::new();
    if s.score {
        parts.push(if st.botplay { "Bot Play".to_owned() } else { format!("Score: {}", thousands(st.score)) });
    }
    if s.misses {
        parts.push(format!("Misses: {}", st.missed));
    }
    if s.accuracy {
        parts.push(format!("Accuracy: {}", st.accuracy().map_or("?".to_owned(), |a| format!("{:.2}%", (a * 10000.0).floor() / 100.0))));
    }
    if s.rating {
        parts.push(st.rating().to_owned());
    }
    if s.fc && !st.fc().is_empty() {
        parts.push(st.fc().to_owned());
    }
    if s.combo {
        parts.push(format!("Combo: {}", st.combo));
    }
    if s.nps {
        parts.push(format!("NPS: {}", st.nps));
    }
    parts.join(" | ")
}

/// The judgement counter's lines.
pub fn judgement_lines(st: &Stats) -> [String; 5] {
    [format!("Sick: {}", st.sick), format!("Good: {}", st.good), format!("Bad: {}", st.bad), format!("Shit: {}", st.shit), format!("Misses: {}", st.missed)]
}

fn thousands(n: i64) -> String {
    let d = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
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

/// Clip what's drawn next to `r` (screen coordinates).
pub fn clip_begin(gfx: &mut Gfx, r: [f32; 4]) {
    gfx.mask(MaskOp::Begin);
    gfx.rect(r[0], r[1], r[2], r[3], [1.0; 4]);
    gfx.mask(MaskOp::Content);
}

pub fn clip_end(gfx: &mut Gfx, r: [f32; 4]) {
    gfx.mask(MaskOp::End);
    gfx.rect(r[0], r[1], r[2], r[3], [1.0; 4]);
    gfx.mask(MaskOp::Done);
}

/// The transform that draws the 1280 × 720 screen into `r`.
pub fn fit(r: [f32; 4]) -> Affine {
    let k = r[2] / VIEW_W;
    Affine::translate(r[0], r[1]).then(&Affine::scale(k, r[3] / VIEW_H))
}
