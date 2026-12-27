//! RM Engine's modchart editor (debug menu > MODCHART EDITOR): keyframes for
//! a song's eight arrows on a beat timeline, previewed with the song's notes
//! and music, saved as `data/modcharts/<song>.json` for the engine to play.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use funkin_core::conductor::Conductor;
use funkin_core::song::SongRegistry;
use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::audio::{Audio, Pcm, Track};
use crate::gfx::ttf::TtfFont;
use crate::gfx::{Color, Gfx};
use crate::modchart::{Key, Modchart, Pose, EASES, LANES};
use crate::notestyle::NoteSkin;

const VIEW_W: f32 = 1280.0;
/// Where the preview ends and the timeline starts.
const PANEL_Y: f32 = 470.0;
const RULER_H: f32 = 22.0;
const ROW_H: f32 = 26.0;
const LABEL_W: f32 = 96.0;
const STRUMLINE_SIZE: f32 = 104.0;
const NOTE_SPACING: f32 = STRUMLINE_SIZE + 8.0;
const RECEPTOR_Y: f32 = 24.0 - 0.275 * STRUMLINE_SIZE + STRUMLINE_SIZE / 2.0;
const SNAPS: [f64; 5] = [1.0, 0.5, 0.25, 0.125, 2.0];
const LANE_NAMES: [&str; LANES] = ["BF  LEFT", "BF  DOWN", "BF  UP", "BF  RIGHT", "DAD LEFT", "DAD DOWN", "DAD UP", "DAD RIGHT"];
const LANE_COLORS: [Color; 4] = [[0.76, 0.29, 0.6, 1.0], [0.0, 1.0, 1.0, 1.0], [0.07, 0.98, 0.02, 1.0], [0.98, 0.22, 0.25, 1.0]];
const WHITE: Color = [1.0, 1.0, 1.0, 1.0];
const DIM: Color = [0.7, 0.7, 0.78, 1.0];
const ACCENT: Color = [0.62, 0.38, 1.0, 1.0];

pub enum ModchartOutcome {
    Quit,
}

struct SongEntry {
    id: String,
    variation: String,
    name: String,
    difficulties: Vec<String>,
}

/// The song being edited.
struct Session {
    id: String,
    variation: String,
    name: String,
    difficulties: Vec<String>,
    diff: usize,
    notes: Vec<(f64, usize, f64)>,
    speed: f64,
    conductor: Conductor,
    tracks: Vec<Arc<Track>>,
    length_ms: f64,
    chart: Modchart,
    saved: Modchart,
    file: PathBuf,
    undo: Vec<Modchart>,
    redo: Vec<Modchart>,
}

pub struct ModchartEditor {
    songs: Vec<SongEntry>,
    filter: String,
    picked: usize,
    s: Option<Session>,
    /// The playhead, in beats (while stopped).
    beat: f64,
    playing: Option<(f64, Instant)>,
    snap: usize,
    px_per_beat: f32,
    view_start: f64,
    cursor_lane: usize,
    selected: [bool; LANES],
    clipboard: Vec<(usize, Key)>,
    mouse: (f32, f32),
    /// Dragging receptors: lane grabbed, mouse start, each selected lane's start pose.
    drag: Option<(usize, (f32, f32), Vec<(usize, Pose)>)>,
    ctrl: bool,
    shift: bool,
    message: Option<(String, f32)>,
    time: f32,
    quit_armed: bool,
    /// Keys since the last update (handled there, with the registry and audio).
    pending: Vec<(KeyCode, Option<String>, bool, bool)>,
    /// The picked song was clicked again: open it.
    clicked_open: bool,
}

/// A lane's arrow's middle at rest.
fn home(lane: usize) -> (f32, f32) {
    let base = if lane < 4 { VIEW_W / 2.0 + 48.0 } else { 48.0 };
    (base + (lane % 4) as f32 * NOTE_SPACING + STRUMLINE_SIZE / 2.0, RECEPTOR_Y)
}

/// Where a lane's file goes: the song's own mod, or a "Modcharts" mod for
/// the game's songs.
fn save_path(assets: &Assets, registry: &SongRegistry, id: &str, variation: &str) -> PathBuf {
    let name = crate::modchart::file_names(id, variation).remove(0);
    let chart = registry.chart_path(id, variation);
    let dir = match funkin_core::vfs::from_mod(&chart) {
        Some(m) => m,
        None => crate::menus::mods::mods_dir().join("Modcharts"),
    };
    let _ = assets;
    dir.join("shared/data/modcharts").join(name)
}

impl ModchartEditor {
    pub fn new(registry: &SongRegistry) -> Self {
        let mut songs = Vec::new();
        for id in registry.list_song_ids() {
            let Ok(meta) = registry.load_metadata(&id, "default") else { continue };
            let mut vars = vec!["default".to_owned()];
            vars.extend(meta.play_data.song_variations.iter().cloned());
            for v in vars {
                let Ok(m) = (if v == "default" { Ok(meta.clone()) } else { registry.load_metadata(&id, &v) }) else { continue };
                songs.push(SongEntry { id: id.clone(), name: m.song_name.clone(), difficulties: m.play_data.difficulties.clone(), variation: v });
            }
        }
        ModchartEditor {
            songs,
            filter: String::new(),
            picked: 0,
            s: None,
            beat: 0.0,
            playing: None,
            snap: 0,
            px_per_beat: 40.0,
            view_start: -2.0,
            cursor_lane: 0,
            selected: [true, false, false, false, false, false, false, false],
            clipboard: Vec::new(),
            mouse: (0.0, 0.0),
            drag: None,
            ctrl: false,
            shift: false,
            message: None,
            time: 0.0,
            quit_armed: false,
            pending: Vec::new(),
            clicked_open: false,
        }
    }

    fn filtered(&self) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        (0..self.songs.len()).filter(|&i| f.is_empty() || self.songs[i].name.to_lowercase().contains(&f) || self.songs[i].id.contains(&f) || self.songs[i].variation.contains(&f)).collect()
    }

    fn say(&mut self, m: impl Into<String>) {
        self.message = Some((m.into(), 3.0));
    }

    pub fn window_title(&self) -> String {
        match &self.s {
            Some(s) => format!("RM Engine - Modchart Editor - {}{}", s.name, if s.chart != s.saved { " *" } else { "" }),
            None => "RM Engine - Modchart Editor".into(),
        }
    }

    pub fn cursor_icon(&self) -> winit::window::CursorIcon {
        if self.drag.is_some() {
            winit::window::CursorIcon::Grabbing
        } else if self.s.is_some() && self.receptor_at(self.mouse).is_some() {
            winit::window::CursorIcon::Grab
        } else {
            winit::window::CursorIcon::Default
        }
    }

    fn open(&mut self, assets: &Assets, registry: &SongRegistry, audio: &Audio, i: usize) {
        let e = &self.songs[i];
        let song = match registry.load_song(&e.id) {
            Ok(s) => s,
            Err(err) => return self.say(format!("Couldn't load {}: {err}", e.id)),
        };
        let Some(var) = song.variation(&e.variation) else { return self.say("That variation didn't load") };
        let meta = &var.metadata;
        let mut conductor = Conductor::new();
        conductor.map_time_changes(&meta.time_changes);
        let diffs: Vec<String> = if e.difficulties.is_empty() { var.chart.notes.keys().cloned().collect() } else { e.difficulties.clone() };
        let diff = ["nightmare", "hard", "erect", "normal"].iter().find_map(|d| diffs.iter().position(|x| x == d)).unwrap_or(0);
        let mut tracks = Vec::new();
        let inst = registry.inst_path(&e.id, &meta.play_data.characters.instrumental);
        let mut length_ms = 0.0;
        match Pcm::load_ogg(&inst) {
            Ok(p) => {
                length_ms = p.duration_ms();
                tracks.push(Track::new(p));
            }
            Err(err) => log::warn!("modchart editor: {}: {err}", inst.display()),
        }
        let mut voices = registry.player_voices(&e.id, meta);
        voices.extend(registry.opponent_voices(&e.id, meta));
        if voices.is_empty() {
            voices = registry.voice_list(&e.id, meta).into_iter().filter(|p| funkin_core::vfs::is_file(p)).collect();
        }
        for v in voices {
            if let Ok(p) = Pcm::load_ogg(&v) {
                tracks.push(Track::new(p));
            }
        }
        let chart = crate::modchart::load(assets.root(), &e.id, &e.variation).unwrap_or_else(Modchart::new);
        let mut s = Session {
            id: e.id.clone(),
            variation: e.variation.clone(),
            name: e.name.clone(),
            difficulties: diffs,
            diff,
            notes: Vec::new(),
            speed: 1.0,
            conductor,
            tracks,
            length_ms,
            saved: chart.clone(),
            chart,
            file: save_path(assets, registry, &e.id, &e.variation),
            undo: Vec::new(),
            redo: Vec::new(),
        };
        load_notes(&mut s, &var.chart);
        self.s = Some(s);
        self.beat = 0.0;
        self.view_start = -2.0;
        self.playing = None;
        audio.stop();
        self.say("Space plays the song. Drag an arrow to put a key at the playhead.");
    }

    fn change_diff(&mut self, registry: &SongRegistry) {
        let Some(s) = &mut self.s else { return };
        if s.difficulties.is_empty() {
            return;
        }
        s.diff = (s.diff + 1) % s.difficulties.len();
        if let Ok(song) = registry.load_song(&s.id) {
            if let Some(v) = song.variation(&s.variation) {
                load_notes(s, &v.chart);
            }
        }
        let d = s.difficulties[s.diff].clone();
        self.say(format!("Showing {d} notes"));
    }

    fn beat_ms(&self, beat: f64) -> f64 {
        self.s.as_ref().map(|s| s.conductor.step_time_in_ms(beat * 4.0)).unwrap_or(0.0)
    }

    fn ms_beat(&self, ms: f64) -> f64 {
        self.s.as_ref().map(|s| s.conductor.time_in_steps(ms) / 4.0).unwrap_or(0.0)
    }

    /// The playhead now, in beats.
    fn now_beat(&self, audio: &Audio) -> f64 {
        match self.playing {
            Some((start_ms, at)) => {
                // Until the audio thread has started, hold at the start.
                let _ = at;
                self.ms_beat(audio.song_time_at(Instant::now()).max(start_ms))
            }
            None => self.beat,
        }
    }

    fn snap_beat(&self, b: f64) -> f64 {
        let step = SNAPS[self.snap];
        (b / step).round() * step
    }

    fn toggle_play(&mut self, audio: &Audio) {
        if self.playing.is_some() {
            let b = self.now_beat(audio);
            audio.stop();
            self.playing = None;
            self.beat = self.snap_beat(b);
        } else if let Some(s) = &self.s {
            let ms = self.beat_ms(self.beat).max(0.0);
            audio.set_paused(false);
            audio.play(s.tracks.clone(), ms);
            self.playing = Some((ms, Instant::now()));
        }
    }

    fn selected_lanes(&self) -> Vec<usize> {
        (0..LANES).filter(|&l| self.selected[l]).collect()
    }

    fn checkpoint(&mut self) {
        if let Some(s) = &mut self.s {
            s.undo.push(s.chart.clone());
            if s.undo.len() > 200 {
                s.undo.remove(0);
            }
            s.redo.clear();
        }
    }

    /// Change the key at the playhead in every selected lane (made from the
    /// lane's pose there first, if it has none).
    fn edit_keys(&mut self, f: impl Fn(&mut Key)) {
        self.checkpoint();
        let beat = self.beat;
        let lanes = self.selected_lanes();
        let Some(s) = &mut self.s else { return };
        for lane in lanes {
            let mut key = match s.chart.key_at(lane, beat) {
                Some(i) => s.chart.lanes[lane][i].clone(),
                None => {
                    let p = s.chart.pose(lane, beat);
                    Key { beat, x: p.x, y: p.y, angle: p.angle, alpha: p.alpha, scale: p.scale, ease: "quadInOut".into() }
                }
            };
            f(&mut key);
            s.chart.set_key(lane, key);
        }
    }

    fn receptor_at(&self, (x, y): (f32, f32)) -> Option<usize> {
        let s = self.s.as_ref()?;
        if y >= PANEL_Y {
            return None;
        }
        (0..LANES).rev().find(|&l| {
            let p = s.chart.pose(l, self.beat);
            let (hx, hy) = home(l);
            let r = 52.0 * p.scale.max(0.3);
            (x - hx - p.x).abs() < r && (y - hy - p.y).abs() < r
        })
    }

    fn save(&mut self) {
        let Some(s) = &mut self.s else { return };
        if let Some(dir) = s.file.parent() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                return self.message = Some((format!("Couldn't save: {e}"), 4.0));
            }
        }
        // A new "Modcharts" mod gets its metadata.
        let modchart_mod = crate::menus::mods::mods_dir().join("Modcharts");
        if s.file.starts_with(&modchart_mod) && !modchart_mod.join("_polymod_meta.json").exists() {
            let mut meta = serde_json::json!({ "title": "Modcharts", "description": "Modcharts made in RM Engine's modchart editor for the game's songs.", "api_version": "0.5.0", "mod_version": "1.0.0" });
            crate::rm_mod::mark(&mut meta);
            let _ = std::fs::write(modchart_mod.join("_polymod_meta.json"), serde_json::to_string_pretty(&meta).unwrap_or_default());
        }
        match serde_json::to_string_pretty(&s.chart).map_err(|e| e.to_string()).and_then(|t| std::fs::write(&s.file, t).map_err(|e| e.to_string())) {
            Ok(()) => {
                s.saved = s.chart.clone();
                let shown = s.file.display().to_string();
                self.message = Some((format!("Saved {shown}"), 4.0));
            }
            Err(e) => self.message = Some((format!("Couldn't save: {e}"), 4.0)),
        }
    }

    pub fn on_key(&mut self, code: KeyCode, pressed: bool, _repeat: bool, text: Option<&str>) {
        match code {
            KeyCode::ControlLeft | KeyCode::ControlRight => self.ctrl = pressed,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => self.shift = pressed,
            _ => {}
        }
        if pressed {
            // With Ctrl and Shift as they are now, not when it's handled.
            self.pending.push((code, text.map(str::to_owned), self.ctrl, self.shift));
        }
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        if let (Some((lane, start, poses)), Some(s)) = (&self.drag, &mut self.s) {
            let (dx, dy) = (x - start.0, y - start.1);
            let _ = lane;
            let beat = self.beat;
            for (l, p) in poses.clone() {
                let mut key = match s.chart.key_at(l, beat) {
                    Some(i) => s.chart.lanes[l][i].clone(),
                    None => Key { beat, x: p.x, y: p.y, angle: p.angle, alpha: p.alpha, scale: p.scale, ease: "quadInOut".into() },
                };
                key.x = (p.x + dx).round();
                key.y = (p.y + dy).round();
                s.chart.set_key(l, key);
            }
        }
    }

    pub fn on_mouse_button(&mut self, button: usize, pressed: bool) {
        if button != 0 {
            return;
        }
        if !pressed {
            self.drag = None;
            return;
        }
        let (x, y) = self.mouse;
        if self.s.is_none() {
            // The song list: click a row to open it.
            let list = self.filtered();
            let row = ((y - 120.0) / 28.0).floor();
            if row >= 0.0 {
                let i = self.list_top() + row as usize;
                if i < list.len() {
                    if self.picked == i {
                        self.clicked_open = true;
                    }
                    self.picked = i;
                }
            }
            return;
        }
        if self.playing.is_some() {
            return;
        }
        if let Some(lane) = self.receptor_at((x, y)) {
            if !self.selected[lane] {
                self.selected = [false; LANES];
                self.selected[lane] = true;
            }
            self.cursor_lane = lane;
            self.checkpoint();
            let s = self.s.as_ref().unwrap();
            let poses = self.selected_lanes().into_iter().map(|l| (l, s.chart.pose(l, self.beat))).collect();
            self.drag = Some((lane, (x, y), poses));
            return;
        }
        if y >= PANEL_Y + RULER_H && x >= LABEL_W {
            // The timeline: pick a lane and move the playhead (clicking a key selects it).
            let lane = ((y - PANEL_Y - RULER_H) / ROW_H) as usize;
            if lane < LANES {
                self.cursor_lane = lane;
                if !self.ctrl {
                    self.selected = [false; LANES];
                }
                self.selected[lane] = true;
            }
            let b = self.view_start + ((x - LABEL_W) / self.px_per_beat) as f64;
            self.beat = self.snap_beat(b.max(0.0));
        } else if y >= PANEL_Y && y < PANEL_Y + RULER_H && x >= LABEL_W {
            let b = self.view_start + ((x - LABEL_W) / self.px_per_beat) as f64;
            self.beat = self.snap_beat(b.max(0.0));
        } else if y >= PANEL_Y + RULER_H && x < LABEL_W {
            let lane = ((y - PANEL_Y - RULER_H) / ROW_H) as usize;
            if lane < LANES {
                if self.ctrl {
                    self.selected[lane] = !self.selected[lane];
                } else {
                    self.selected = [false; LANES];
                    self.selected[lane] = true;
                }
                self.cursor_lane = lane;
            }
        }
    }

    pub fn on_wheel(&mut self, notches: f32) {
        if self.s.is_none() {
            let n = self.filtered().len();
            if n > 0 {
                self.picked = (self.picked as i64 - notches.signum() as i64 * 3).clamp(0, n as i64 - 1) as usize;
            }
            return;
        }
        if self.ctrl {
            self.px_per_beat = (self.px_per_beat * if notches > 0.0 { 1.2 } else { 1.0 / 1.2 }).clamp(6.0, 240.0);
        } else if self.playing.is_none() {
            self.beat = self.snap_beat((self.beat - notches.signum() as f64 * SNAPS[self.snap]).max(0.0));
        }
    }

    fn list_top(&self) -> usize {
        self.picked.saturating_sub(10)
    }

    pub fn update(&mut self, dt: f32, gfx: &mut Gfx, assets: &Assets, registry: &SongRegistry, audio: &Audio) -> Option<ModchartOutcome> {
        let _ = gfx;
        self.time += dt;
        if let Some((_, t)) = &mut self.message {
            *t -= dt;
            if *t <= 0.0 {
                self.message = None;
            }
        }
        if std::mem::take(&mut self.clicked_open) {
            let list = self.filtered();
            if let Some(&i) = list.get(self.picked) {
                self.open(assets, registry, audio, i);
            }
        }
        for (code, text, ctrl, shift) in std::mem::take(&mut self.pending) {
            let held = (self.ctrl, self.shift);
            (self.ctrl, self.shift) = (ctrl, shift);
            let out = self.key(code, text.as_deref(), assets, registry, audio);
            (self.ctrl, self.shift) = held;
            if out.is_some() {
                return out;
            }
        }
        // While playing: the playhead follows the song, and the view the playhead.
        if self.playing.is_some() {
            let b = self.now_beat(audio);
            let end = self.s.as_ref().map(|s| self.ms_beat(s.length_ms)).unwrap_or(0.0);
            if end > 0.0 && b >= end {
                self.toggle_play(audio);
            }
        }
        let b = self.now_beat(audio);
        let width_beats = ((VIEW_W - LABEL_W) / self.px_per_beat) as f64;
        if b < self.view_start + width_beats * 0.1 || b > self.view_start + width_beats * 0.75 {
            self.view_start = b - width_beats * 0.3;
        }
        None
    }

    fn key(&mut self, code: KeyCode, text: Option<&str>, assets: &Assets, registry: &SongRegistry, audio: &Audio) -> Option<ModchartOutcome> {
        if code != KeyCode::Escape {
            self.quit_armed = false;
        }
        // The song list.
        if self.s.is_none() {
            let list = self.filtered();
            match code {
                KeyCode::Escape => return Some(ModchartOutcome::Quit),
                KeyCode::ArrowUp => self.picked = self.picked.saturating_sub(1),
                KeyCode::ArrowDown => self.picked = (self.picked + 1).min(list.len().saturating_sub(1)),
                KeyCode::PageUp => self.picked = self.picked.saturating_sub(10),
                KeyCode::PageDown => self.picked = (self.picked + 10).min(list.len().saturating_sub(1)),
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    if let Some(&i) = list.get(self.picked) {
                        self.open(assets, registry, audio, i);
                    }
                }
                KeyCode::Backspace => {
                    self.filter.pop();
                    self.picked = 0;
                }
                _ => {
                    if let Some(t) = text.filter(|_| !self.ctrl) {
                        self.filter.extend(t.chars().filter(|c| !c.is_control()));
                        self.picked = 0;
                    }
                }
            }
            return None;
        }
        let step = SNAPS[self.snap];
        let fine = if self.shift { 10.0 } else { 1.0 };
        match code {
            KeyCode::Escape => {
                let dirty = self.s.as_ref().is_some_and(|s| s.chart != s.saved);
                if dirty && !self.quit_armed {
                    self.quit_armed = true;
                    self.say("Unsaved changes: Ctrl+S saves, Esc again leaves without saving");
                } else {
                    audio.stop();
                    self.playing = None;
                    self.s = None;
                    self.quit_armed = false;
                }
            }
            KeyCode::Space => self.toggle_play(audio),
            _ if self.playing.is_some() => {}
            KeyCode::KeyS if self.ctrl => self.save(),
            KeyCode::KeyZ if self.ctrl => {
                if let Some(s) = &mut self.s {
                    if let Some(prev) = s.undo.pop() {
                        s.redo.push(std::mem::replace(&mut s.chart, prev));
                    }
                }
            }
            KeyCode::KeyY if self.ctrl => {
                if let Some(s) = &mut self.s {
                    if let Some(next) = s.redo.pop() {
                        s.undo.push(std::mem::replace(&mut s.chart, next));
                    }
                }
            }
            KeyCode::KeyA if self.ctrl => self.selected = [true; LANES],
            KeyCode::KeyC if self.ctrl => {
                let beat = self.beat;
                let lanes = self.selected_lanes();
                if let Some(s) = &self.s {
                    self.clipboard = lanes.into_iter().filter_map(|l| s.chart.key_at(l, beat).map(|i| (l, s.chart.lanes[l][i].clone()))).collect();
                }
                let n = self.clipboard.len();
                self.say(format!("Copied {n} key{}", if n == 1 { "" } else { "s" }));
            }
            KeyCode::KeyV if self.ctrl => {
                if !self.clipboard.is_empty() {
                    self.checkpoint();
                    let beat = self.beat;
                    let keys = self.clipboard.clone();
                    if let Some(s) = &mut self.s {
                        for (l, k) in keys {
                            s.chart.set_key(l, Key { beat, ..k });
                        }
                    }
                }
            }
            KeyCode::KeyM if self.ctrl => {
                // Mirror: the keys at the playhead swap sides (x flipped).
                self.edit_keys(|k| k.x = -k.x);
            }
            KeyCode::ArrowLeft => self.beat = self.snap_beat((self.beat - if self.shift { 4.0 } else { step }).max(0.0)),
            KeyCode::ArrowRight => self.beat = self.snap_beat(self.beat + if self.shift { 4.0 } else { step }),
            KeyCode::Home => self.beat = 0.0,
            KeyCode::End => self.beat = self.s.as_ref().map(|s| s.chart.last_beat()).unwrap_or(0.0),
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                let l = if code == KeyCode::ArrowUp { (self.cursor_lane + LANES - 1) % LANES } else { (self.cursor_lane + 1) % LANES };
                self.cursor_lane = l;
                if !self.shift {
                    self.selected = [false; LANES];
                }
                self.selected[l] = true;
            }
            KeyCode::KeyP => self.selected = [true, true, true, true, false, false, false, false],
            KeyCode::KeyO => self.selected = [false, false, false, false, true, true, true, true],
            KeyCode::BracketLeft => self.snap = (self.snap + SNAPS.len() - 1) % SNAPS.len(),
            KeyCode::BracketRight => self.snap = (self.snap + 1) % SNAPS.len(),
            KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::KeyK => self.edit_keys(|_| {}),
            KeyCode::Delete | KeyCode::Backspace => {
                self.checkpoint();
                let beat = self.beat;
                let lanes = self.selected_lanes();
                if let Some(s) = &mut self.s {
                    for l in lanes {
                        if let Some(i) = s.chart.key_at(l, beat) {
                            s.chart.lanes[l].remove(i);
                        }
                    }
                }
            }
            KeyCode::KeyI => self.edit_keys(move |k| k.y -= fine),
            KeyCode::KeyJ => self.edit_keys(move |k| k.x -= fine),
            KeyCode::KeyL => self.edit_keys(move |k| k.x += fine),
            KeyCode::KeyU => self.edit_keys(move |k| k.y += fine),
            KeyCode::KeyR => self.edit_keys(move |k| k.angle += if fine > 1.0 { 1.0 } else { 15.0 }),
            KeyCode::KeyF => self.edit_keys(move |k| k.angle -= if fine > 1.0 { 1.0 } else { 15.0 }),
            KeyCode::KeyT => self.edit_keys(|k| k.alpha = ((k.alpha + 0.1) * 10.0).round() / 10.0),
            KeyCode::KeyG => self.edit_keys(|k| k.alpha = (((k.alpha - 0.1) * 10.0).round() / 10.0).max(0.0)),
            KeyCode::KeyY => self.edit_keys(|k| k.scale = ((k.scale + 0.1) * 10.0).round() / 10.0),
            KeyCode::KeyH => self.edit_keys(|k| k.scale = (((k.scale - 0.1) * 10.0).round() / 10.0).max(0.1)),
            KeyCode::KeyZ => self.edit_keys(|k| *k = Key { beat: k.beat, ease: k.ease.clone(), ..Key::rest(k.beat) }),
            KeyCode::KeyE => {
                let back = self.shift;
                self.edit_keys(move |k| {
                    let i = EASES.iter().position(|e| *e == k.ease).unwrap_or(0);
                    let n = EASES.len();
                    k.ease = EASES[if back { (i + n - 1) % n } else { (i + 1) % n }].to_owned();
                });
            }
            KeyCode::KeyN => {
                self.checkpoint();
                if let Some(s) = &mut self.s {
                    s.chart.notes_follow = !s.chart.notes_follow;
                    let on = s.chart.notes_follow;
                    self.say(if on { "Notes follow their arrows" } else { "Notes stay in their lanes" });
                }
            }
            KeyCode::Tab => self.change_diff(registry),
            _ => {}
        }
        None
    }

    pub fn draw(&mut self, gfx: &mut Gfx, skin: &NoteSkin, font: Option<&TtfFont>, audio: &Audio) {
        gfx.begin([0.06, 0.04, 0.1, 1.0]);
        let Some(f) = font else { return };
        if self.s.is_none() {
            self.draw_list(gfx, f);
        } else {
            self.draw_edit(gfx, skin, f, audio);
        }
        if let Some((m, t)) = &self.message {
            let a = t.min(1.0);
            let w = f.width(gfx, m, 18.0);
            gfx.rect((VIEW_W - w) / 2.0 - 12.0, PANEL_Y - 40.0, w + 24.0, 28.0, [0.0, 0.0, 0.0, 0.8 * a]);
            f.draw(gfx, m, (VIEW_W - w) / 2.0, PANEL_Y - 36.0, 18.0, [1.0, 0.9, 0.4, a]);
        }
    }

    fn draw_list(&self, gfx: &mut Gfx, f: &TtfFont) {
        f.draw(gfx, "MODCHART EDITOR", 40.0, 30.0, 40.0, WHITE);
        f.draw(gfx, "Pick a song (type to search, Enter or double-click opens, Esc leaves)", 40.0, 78.0, 18.0, DIM);
        let shown = format!("> {}_", self.filter);
        f.draw(gfx, &shown, 820.0, 78.0, 18.0, ACCENT);
        let list = self.filtered();
        let top = self.list_top();
        for (row, &i) in list.iter().enumerate().skip(top).take(20) {
            let y = 120.0 + (row - top) as f32 * 28.0;
            let e = &self.songs[i];
            if row == self.picked {
                gfx.rect(30.0, y - 3.0, VIEW_W - 60.0, 27.0, [0.35, 0.2, 0.6, 0.6]);
            }
            let var = if e.variation == "default" { String::new() } else { format!("  [{}]", e.variation) };
            f.draw(gfx, &format!("{}{var}", e.name), 44.0, y, 20.0, WHITE);
            f.draw(gfx, &e.difficulties.join(" "), 700.0, y + 2.0, 16.0, DIM);
        }
        if list.is_empty() {
            f.draw(gfx, "No songs match.", 44.0, 120.0, 20.0, DIM);
        }
    }

    fn draw_edit(&mut self, gfx: &mut Gfx, skin: &NoteSkin, f: &TtfFont, audio: &Audio) {
        let beat = self.now_beat(audio);
        let s = self.s.as_ref().unwrap();
        let pos = s.conductor.step_time_in_ms(beat * 4.0);
        let px_per_ms = 0.45 * s.speed as f32;
        // Notes, under their arrows; then the arrows.
        let poses: Vec<Pose> = (0..LANES).map(|l| s.chart.pose(l, beat)).collect();
        for &(t, lane, len) in &s.notes {
            if t + len < pos - 200.0 {
                continue;
            }
            let dy = ((t - pos) as f32) * px_per_ms;
            if dy > PANEL_Y + 60.0 {
                break;
            }
            let (hx, hy) = home(lane);
            let p = if s.chart.notes_follow { poses[lane] } else { Pose::REST };
            let (cx, cy) = (hx + p.x, hy + p.y + dy);
            if len > 0.0 {
                let top = cy.max(hy + p.y);
                let bottom = (cy + len as f32 * px_per_ms).min(PANEL_Y);
                if bottom > top {
                    let c = LANE_COLORS[lane % 4];
                    gfx.rect(cx - 8.0, top, 16.0, bottom - top, [c[0], c[1], c[2], 0.7 * p.alpha]);
                }
            }
            if t >= pos && cy < PANEL_Y + 40.0 {
                skin.draw_note(gfx, lane % 4, cx, cy, p.alpha);
            }
        }
        for l in 0..LANES {
            let p = poses[l];
            let (hx, hy) = home(l);
            let hit = s.notes.iter().any(|&(t, nl, len)| nl == l && pos >= t && pos <= t + len.max(120.0));
            let anim = if hit && self.playing.is_some() { &skin.confirms[l % 4] } else { &skin.statics[l % 4] };
            if let Some(fr) = anim.frame_at(0.05, 24.0, false) {
                let sc = skin.strum_scale * p.scale;
                skin.strum.draw_centered_xf(gfx, fr, hx + p.x, hy + p.y, sc, sc, p.angle, [1.0, 1.0, 1.0, p.alpha.max(0.0)]);
            }
            if self.selected[l] && self.playing.is_none() {
                let r = 56.0 * p.scale;
                outline(gfx, hx + p.x - r, hy + p.y - r, r * 2.0, r * 2.0, if l == self.cursor_lane { ACCENT } else { [0.6, 0.6, 0.8, 0.7] });
            }
        }
        // The info line.
        let snap = match self.snap {
            0 => "1 beat",
            1 => "1/2",
            2 => "1/4",
            3 => "1/8",
            _ => "2 beats",
        };
        let diff = s.difficulties.get(s.diff).cloned().unwrap_or_default();
        let info = format!("{}  ({})   beat {:.2}   snap {snap}   {}", s.name, diff, beat, if s.chart.notes_follow { "notes follow" } else { "notes stay" });
        f.draw(gfx, &info, 14.0, PANEL_Y - 70.0, 18.0, WHITE);
        // The selected key's values.
        let lane = self.cursor_lane;
        let key = s.chart.key_at(lane, self.beat).map(|i| s.chart.lanes[lane][i].clone());
        let line = match &key {
            Some(k) => format!("{}  key @ {:.2}:  x {:.0}  y {:.0}  angle {:.0}  alpha {:.1}  scale {:.1}  ease {}", LANE_NAMES[lane], k.beat, k.x, k.y, k.angle, k.alpha, k.scale, k.ease),
            None => {
                let p = s.chart.pose(lane, self.beat);
                format!("{}  (no key here):  x {:.0}  y {:.0}  angle {:.0}  alpha {:.1}  scale {:.1}", LANE_NAMES[lane], p.x, p.y, p.angle, p.alpha, p.scale)
            }
        };
        f.draw(gfx, &line, 14.0, PANEL_Y - 48.0, 16.0, if key.is_some() { [0.7, 1.0, 0.7, 1.0] } else { DIM });
        self.draw_timeline(gfx, f, beat);
    }

    fn draw_timeline(&self, gfx: &mut Gfx, f: &TtfFont, beat: f64) {
        let s = self.s.as_ref().unwrap();
        gfx.rect(0.0, PANEL_Y, VIEW_W, 720.0 - PANEL_Y, [0.1, 0.08, 0.16, 1.0]);
        gfx.rect(0.0, PANEL_Y, VIEW_W, 2.0, ACCENT);
        let x_of = |b: f64| LABEL_W + ((b - self.view_start) as f32) * self.px_per_beat;
        let width_beats = ((VIEW_W - LABEL_W) / self.px_per_beat) as f64;
        // Rows.
        for l in 0..LANES {
            let y = PANEL_Y + RULER_H + l as f32 * ROW_H;
            let bg = if self.selected[l] { [0.25, 0.16, 0.4, 1.0] } else if l % 2 == 0 { [0.13, 0.1, 0.2, 1.0] } else { [0.11, 0.09, 0.17, 1.0] };
            gfx.rect(0.0, y, VIEW_W, ROW_H - 1.0, bg);
            let c = LANE_COLORS[l % 4];
            gfx.rect(0.0, y, 5.0, ROW_H - 1.0, c);
            f.draw(gfx, LANE_NAMES[l], 10.0, y + 5.0, 15.0, if l == self.cursor_lane { WHITE } else { DIM });
        }
        // Beat lines and numbers (a bar every 4).
        let every = if self.px_per_beat < 12.0 { 8 } else if self.px_per_beat < 24.0 { 4 } else { 1 };
        let first = self.view_start.max(0.0).floor() as i64;
        for b in first..=(self.view_start + width_beats).ceil() as i64 {
            if b % every != 0 {
                continue;
            }
            let x = x_of(b as f64);
            if x < LABEL_W {
                continue;
            }
            let bar = b % 4 == 0;
            gfx.rect(x, PANEL_Y + RULER_H, 1.0, ROW_H * LANES as f32, if bar { [1.0, 1.0, 1.0, 0.18] } else { [1.0, 1.0, 1.0, 0.07] });
            if bar || every > 1 {
                f.draw(gfx, &b.to_string(), x + 3.0, PANEL_Y + 3.0, 14.0, DIM);
            }
        }
        // Keys: a diamond each, joined to the next by a bar while they differ.
        for l in 0..LANES {
            let y = PANEL_Y + RULER_H + l as f32 * ROW_H + ROW_H / 2.0;
            let keys = &s.chart.lanes[l];
            for (i, k) in keys.iter().enumerate() {
                let x = x_of(k.beat);
                if let Some(n) = keys.get(i + 1) {
                    let x2 = x_of(n.beat);
                    if x2 > LABEL_W && x < VIEW_W {
                        let changes = (n.x, n.y, n.angle, n.alpha, n.scale) != (k.x, k.y, k.angle, k.alpha, k.scale);
                        if changes {
                            gfx.rect(x.max(LABEL_W), y - 2.0, (x2 - x.max(LABEL_W)).max(0.0), 4.0, [0.62, 0.38, 1.0, 0.55]);
                        }
                    }
                }
                if x < LABEL_W - 6.0 || x > VIEW_W + 6.0 {
                    continue;
                }
                let at_head = (k.beat - self.beat).abs() < 1.0 / 32.0 && self.selected[l];
                let c = if at_head { [1.0, 0.9, 0.3, 1.0] } else { WHITE };
                diamond(gfx, x, y, 7.0, c);
            }
        }
        // The playhead.
        let x = x_of(beat);
        if x >= LABEL_W {
            gfx.rect(x - 1.0, PANEL_Y, 2.0, 720.0 - PANEL_Y, [1.0, 0.3, 0.4, 1.0]);
        }
        // The end of the song.
        let end = s.conductor.time_in_steps(s.length_ms) / 4.0;
        let xe = x_of(end);
        if xe > LABEL_W && xe < VIEW_W {
            gfx.rect(xe, PANEL_Y + RULER_H, VIEW_W - xe, ROW_H * LANES as f32, [0.0, 0.0, 0.0, 0.5]);
        }
        let help = "Space play  Left/Right move  Up/Down lane (Shift adds)  P/O/Ctrl+A sides  drag arrows  J L I U nudge  R/F angle  T/G alpha  Y/H size  E ease  Enter key  Del  Ctrl+C/V/Z/Y/S  Tab diff  N notes";
        f.draw(gfx, help, 8.0, 720.0 - 4.0 - 14.0, 11.0, [0.65, 0.6, 0.8, 1.0]);
    }
}

fn load_notes(s: &mut Session, chart: &funkin_core::song::SongChartData) {
    let diff = s.difficulties.get(s.diff).cloned().unwrap_or_default();
    s.speed = chart.scroll_speed(&diff);
    s.notes = chart
        .notes(&diff)
        .map(|n| {
            n.iter()
                .map(|n| {
                    // Lanes 0-3 are the player's (chart strumline 0), 4-7 the opponent's.
                    let lane = n.direction() + if n.must_hit() { 0 } else { 4 };
                    (n.time, lane, n.length)
                })
                .collect()
        })
        .unwrap_or_default();
}

fn outline(gfx: &mut Gfx, x: f32, y: f32, w: f32, h: f32, c: Color) {
    gfx.rect(x, y, w, 2.0, c);
    gfx.rect(x, y + h - 2.0, w, 2.0, c);
    gfx.rect(x, y, 2.0, h, c);
    gfx.rect(x + w - 2.0, y, 2.0, h, c);
}

fn diamond(gfx: &mut Gfx, x: f32, y: f32, r: f32, c: Color) {
    // Stacked bars make a small diamond.
    let steps = r as i32;
    for i in -steps..=steps {
        let w = (r - i.abs() as f32) * 2.0;
        gfx.rect(x - w / 2.0, y + i as f32, w, 1.0, c);
    }
}

/// A key by its winit name (`KeyA`, `ArrowLeft`, `Space`, `Enter`, ...), for
/// `RUSTED_MIC_DEV` steps.
pub fn key_code(name: &str) -> Option<KeyCode> {
    use KeyCode::*;
    let letters = [KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ];
    if let Some(c) = name.strip_prefix("Key").and_then(|c| c.chars().next()).filter(|c| c.is_ascii_uppercase()) {
        return Some(letters[(c as u8 - b'A') as usize]);
    }
    Some(match name {
        "ArrowLeft" => ArrowLeft,
        "ArrowRight" => ArrowRight,
        "ArrowUp" => ArrowUp,
        "ArrowDown" => ArrowDown,
        "Space" => Space,
        "Enter" => Enter,
        "Escape" => Escape,
        "Delete" => Delete,
        "Backspace" => Backspace,
        "Tab" => Tab,
        "Home" => Home,
        "End" => End,
        "BracketLeft" => BracketLeft,
        "BracketRight" => BracketRight,
        _ => return None,
    })
}
