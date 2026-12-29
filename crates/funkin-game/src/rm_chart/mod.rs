//! The RM chart editor: edits a song's `song.json` (the RM song format) in
//! the glass theme, with design cues from V-Slice's and Codename's editors.
//!
//! Every edit goes through [`RmChartEditor::edit`], which snapshots the song
//! for undo. Notes and events are stored in beats, so tempo changes never
//! knock them off the grid.

mod settings;
mod view;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use funkin_core::rmformat::song::{Event, Note, Song, Tempo, TempoMap};
use funkin_core::rmformat::Source;
use funkin_core::song::SongRegistry;
use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::audio::{Audio, Pcm, Track};
use crate::gfx::{Gfx, TexId};
use crate::glass::Glass;
use crate::health_icon::HealthIcon;
use crate::notestyle::NoteSkin;

pub enum Outcome {
    Quit,
    Playtest(Box<PlaytestRequest>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Draw,
    Select,
    Erase,
}

/// What a mouse drag is doing.
#[derive(Debug, Clone)]
pub(crate) enum Drag {
    None,
    /// Drawing a hold on a just-placed note.
    Hold { line: String, idx: usize },
    /// Moving the selected notes: where the grab started (beat, lane), and
    /// each note's start.
    Move { beat0: f64, lane0: i32, line: String, orig: Vec<(usize, f64, u32)>, moved: bool },
    /// Box selection from a corner (canvas x, beat).
    Box { x0: f32, b0: f64, add: bool },
    /// Moving an event.
    Event { idx: usize, beat0: f64, orig: f64, moved: bool },
    /// Scrubbing the minimap.
    Scrub,
}

pub(crate) enum Modal {
    None,
    Settings(settings::SettingsState),
    Open { filter: String },
    Keys,
    NewDifficulty { name: String },
    /// Picking a mod's own event (or naming a new kind).
    ModEvents { filter: String, list: Option<Vec<String>> },
}

/// The FNF art behind the glass: sharp, and blurred for the panels.
pub(crate) struct Backdrop {
    pub sharp: TexId,
    pub blur: (TexId, f32, f32),
    pub logo: Option<TexId>,
}

pub(crate) struct Tracks {
    pub inst: Option<Arc<Track>>,
    pub voices: Vec<(bool, Arc<Track>)>,
}

/// Song kinds the palette offers, with their icon and label.
pub(crate) const KINDS: [(&str, crate::glass::Icon, &str); 7] = [
    ("", crate::glass::Icon::Circle, "Normal"),
    ("alt", crate::glass::Icon::Star, "Alt anim"),
    ("hurt", crate::glass::Icon::Hurt, "Hurt"),
    ("spectator", crate::glass::Icon::Heart, "GF sings"),
    ("no_anim", crate::glass::Icon::NoAnim, "No anim"),
    ("bomb", crate::glass::Icon::Bomb, "Bomb"),
    (crate::world::HEY_NOTE, crate::glass::Icon::Hand, "Hey!"),
];

pub(crate) const SNAPS: [u32; 9] = [4, 8, 12, 16, 24, 32, 48, 64, 0];

pub struct RmChartEditor {
    pub(crate) g: Glass,
    pub(crate) bg: Option<Backdrop>,
    pub(crate) song_id: String,
    pub(crate) song: Song,
    pub(crate) var: String,
    pub(crate) diff: String,
    pub(crate) dirty: bool,
    pub(crate) saved_at: Option<Instant>,
    pub(crate) save_path: Option<PathBuf>,
    pub(crate) status: Option<(String, f32, bool)>,
    undo: Vec<Song>,
    redo: Vec<Song>,
    pub(crate) tool: Tool,
    pub(crate) snap: u32,
    pub(crate) zoom: f32,
    pub(crate) beat: f64,
    pub(crate) playing: bool,
    pub(crate) speed: f32,
    pub(crate) tracks: Option<Tracks>,
    /// Waveforms: the player's voices, the opponent's.
    pub(crate) waves: [Option<Wave>; 2],
    /// The song has one vocal track (shown on the player's waveform).
    pub(crate) one_voice: bool,
    pub(crate) song_ms: f64,
    pub(crate) sel: Vec<(String, usize)>,
    pub(crate) sel_event: Option<usize>,
    pub(crate) kind: String,
    pub(crate) hold_default: f64,
    pub(crate) drag: Drag,
    pub(crate) insp: usize,
    pub(crate) modal: Modal,
    pub(crate) icons: HashMap<String, Option<HealthIcon>>,
    /// Smooth (mipmapped) copies of the game art drawn small here, by texture index.
    pub(crate) mips: HashMap<usize, Option<TexId>>,
    sfx: HashMap<&'static str, Arc<Pcm>>,
    pub(crate) metronome: bool,
    pub(crate) hitsounds: bool,
    /// The editor music while idle.
    pub(crate) music: crate::glass::EditorMusic,
    pub(crate) voices_off: bool,
    pub(crate) tip: bool,
    last_beat: f64,
    pub(crate) song_list: Vec<String>,
    pub(crate) hidden: HashSet<String>,
    clipboard: Vec<(String, Note)>,
    pub(crate) art: Option<TexId>,
    /// The playable characters: id and name.
    pub(crate) players: Vec<(String, String)>,
    pub(crate) stages: Vec<String>,
    pub(crate) characters: Vec<String>,
    /// Setup > Song sets only the open difficulty's cast, stage and skin.
    pub(crate) set_scope: bool,
    /// The song's 3D stage's own cameras, if it plays on one.
    pub(crate) cameras3d: Vec<String>,
    pub(crate) audio_files: Vec<String>,
    /// The event kind the Events column places.
    pub(crate) event_kind: String,
    tex_mark: usize,
    pending_load: Option<(String, String, String)>,
    quit: bool,
}

fn decode(path: &std::path::Path) -> Option<Pcm> {
    if !funkin_core::vfs::is_file(path) {
        return None;
    }
    Pcm::load_ogg(path).map_err(|e| log::warn!("chart editor: {}: {e}", path.display())).ok()
}

/// Build the FNF art backdrop: the desaturated menu art, tinted purple to
/// blue to pink, with the stage multiplied in; then a blurred copy.
pub(crate) fn backdrop(gfx: &mut Gfx, assets: &Assets) -> Option<Backdrop> {
    let load = |spec: &str| -> Option<image::RgbaImage> {
        let p = assets.image_path(spec);
        let bytes = funkin_core::vfs::read(&p).ok()?;
        image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8())
    };
    let cover = |img: &image::RgbaImage, w: u32, h: u32| -> image::RgbaImage {
        let s = (w as f32 / img.width() as f32).max(h as f32 / img.height() as f32);
        let (rw, rh) = ((img.width() as f32 * s).ceil() as u32, (img.height() as f32 * s).ceil() as u32);
        let r = image::imageops::resize(img, rw.max(w), rh.max(h), image::imageops::FilterType::Triangle);
        image::imageops::crop_imm(&r, (rw.max(w) - w) / 2, (rh.max(h) - h) / 3, w, h).to_image()
    };
    let (w, h) = (640u32, 360u32);
    let base = load("menuDesat").map(|i| cover(&i, w, h))?;
    let stage = load("stageback").map(|i| cover(&i, w, h));
    let mut out = image::RgbaImage::new(w, h);
    let stops = [(0.0f32, [60.0, 20.0, 120.0, 0.70]), (0.55, [10.0, 60.0, 130.0, 0.55]), (1.0, [200.0, 40.0, 120.0, 0.45])];
    for y in 0..h {
        for x in 0..w {
            // The 135° gradient.
            let t = ((x as f32 / w as f32) + (y as f32 / h as f32)) / 2.0;
            let (a, b) = if t < stops[1].0 { (stops[0], stops[1]) } else { (stops[1], stops[2]) };
            let f = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
            let g: [f32; 4] = std::array::from_fn(|i| a.1[i] + (b.1[i] - a.1[i]) * f);
            let st = stage.as_ref().map(|s| s.get_pixel(x, y).0).unwrap_or([128, 128, 128, 255]);
            // The gradient over the stage, then that layer (at 92%) multiplied onto the menu art.
            let layer: [f32; 3] = std::array::from_fn(|i| (g[i] / 255.0) * g[3] + (st[i] as f32 / 255.0) * (1.0 - g[3]));
            let px = base.get_pixel(x, y).0;
            let o: [u8; 3] = std::array::from_fn(|i| {
                let m = 1.0 - 0.92 + 0.92 * layer[i];
                ((px[i] as f32 / 255.0) * m * 255.0).clamp(0.0, 255.0) as u8
            });
            out.put_pixel(x, y, image::Rgba([o[0], o[1], o[2], 255]));
        }
    }
    let mut small = image::imageops::resize(&out, 160, 90, image::imageops::FilterType::Triangle);
    small = image::imageops::blur(&small, 3.0);
    // A touch of saturation, like `saturate(140%)`.
    for p in small.pixels_mut() {
        let l = 0.3 * p[0] as f32 + 0.59 * p[1] as f32 + 0.11 * p[2] as f32;
        for i in 0..3 {
            p[i] = (l + (p[i] as f32 - l) * 1.4).clamp(0.0, 255.0) as u8;
        }
    }
    let sharp = gfx.upload_rgba(w, h, out.as_raw());
    let blur = gfx.upload_rgba(160, 90, small.as_raw());
    let logo = assets.texture(gfx, "logoBumpin").ok();
    Some(Backdrop { sharp, blur: (blur, 160.0, 90.0), logo })
}

impl RmChartEditor {
    pub fn new(gfx: &mut Gfx, assets: &Assets, registry: &SongRegistry, audio: &Audio, song: Option<(&str, &str, &str)>) -> Self {
        let tex_mark = gfx.texture_mark();
        let mut sfx = HashMap::new();
        for n in ["metronome1", "metronome2", "hitNotePlayer", "hitNoteOpponent", "noteLay", "noteErase", "undo", "ClickDown"] {
            if let Some(p) = assets.sound(&format!("chartingSounds/{n}")) {
                sfx.insert(n, p);
            }
        }
        let mut song_list = registry.list_song_ids();
        song_list.sort_by_key(|s| s.to_lowercase());
        let mut stages = list_stages(registry);
        stages.extend(crate::stage3d::scene::list(registry.root()).into_iter().map(|s| format!("{}{s}", crate::stage3d::format::PREFIX)));
        let mut ed = Self {
            g: Glass::new(gfx),
            bg: backdrop(gfx, assets),
            song_id: String::new(),
            song: empty_song(),
            var: "default".into(),
            diff: "normal".into(),
            dirty: false,
            saved_at: None,
            save_path: None,
            status: None,
            undo: vec![],
            redo: vec![],
            tool: Tool::Draw,
            snap: 16,
            zoom: 1.0,
            beat: 0.0,
            playing: false,
            speed: 1.0,
            tracks: None,
            waves: [None, None],
            one_voice: false,
            song_ms: 60_000.0,
            sel: vec![],
            sel_event: None,
            kind: String::new(),
            hold_default: 0.0,
            drag: Drag::None,
            insp: 0,
            modal: Modal::None,
            icons: HashMap::new(),
            mips: HashMap::new(),
            sfx,
            metronome: true,
            hitsounds: true,
            music: Default::default(),
            voices_off: false,
            tip: true,
            last_beat: 0.0,
            song_list,
            hidden: HashSet::new(),
            clipboard: vec![],
            art: assets.texture(gfx, "menuBG").ok(),
            players: crate::menus::players::list_players(assets).into_iter().map(|p| (p.id, p.name)).collect(),
            stages,
            characters: crate::rm_char::list_chars(registry.root()),
            set_scope: false,
            cameras3d: vec![],
            audio_files: vec![],
            event_kind: "cam.focus".into(),
            tex_mark,
            pending_load: None,
            quit: false,
        };
        match song {
            Some((id, diff, var)) => ed.load(gfx, assets, registry, audio, id, diff, var),
            None => ed.modal = Modal::Open { filter: String::new() },
        }
        ed
    }

    pub fn window_title(&self) -> String {
        let name = if self.song.title.is_empty() { "New song".to_owned() } else { self.song.title.clone() };
        format!("RM Engine - Chart Editor - {name}{}", if self.dirty { " *" } else { "" })
    }

    pub fn cursor_icon(&self) -> winit::window::CursorIcon {
        self.g.cursor
    }

    // ------------------------------------------------------------------
    // Input from the app
    // ------------------------------------------------------------------

    pub fn on_key(&mut self, code: KeyCode, pressed: bool, _repeat: bool, text: Option<&str>) {
        self.g.input.on_key(code, pressed, text);
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.g.input.mouse = (x, y);
    }

    pub fn on_mouse_button(&mut self, b: usize, pressed: bool) {
        if b <= 2 {
            self.g.input.on_button(b, pressed);
        }
    }

    pub fn on_wheel(&mut self, notches: f32) {
        self.g.input.wheel += notches;
    }

    pub fn focus_lost(&mut self) {
        self.g.input.focus_lost();
    }

    /// Back from a playtest.
    pub fn resume(&mut self, audio: &Audio) {
        self.music.yield_audio();
        audio.set_pitch(1.0);
        self.playing = false;
        self.g.input.focus_lost();
    }

    /// Leaving the editor.
    pub fn close(&mut self, gfx: &mut Gfx, audio: &Audio) {
        self.music.stop(audio);
        audio.stop();
        audio.set_pitch(1.0);
        gfx.release_textures(self.tex_mark);
    }

    // ------------------------------------------------------------------
    // Loading and saving
    // ------------------------------------------------------------------

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn load(&mut self, gfx: &mut Gfx, assets: &Assets, registry: &SongRegistry, audio: &Audio, id: &str, diff: &str, var: &str) {
        self.stop(audio);
        let song = match registry.rm_song(id) {
            Some(Ok(s)) => Ok(s),
            Some(Err(e)) => Err(e.to_string()),
            None => registry.load_song(id).map_err(|e| e.to_string()).and_then(|s| {
                let mut parts = vec![];
                if let Some(d) = s.variations.get("default") {
                    parts.push((d.metadata.clone(), d.chart.clone()));
                }
                for (k, v) in &s.variations {
                    if k != "default" {
                        parts.push((v.metadata.clone(), v.chart.clone()));
                    }
                }
                Song::from_vslice(&parts, Source::VSlice)
            }),
        };
        let song = match song {
            Ok(s) => s,
            Err(e) => {
                self.flash(&format!("Couldn't open {id}: {e}"), true);
                return;
            }
        };
        self.song = song;
        self.song_id = id.to_owned();
        self.var = if self.song.variations.get(var).is_some() { var.to_owned() } else { self.song.variations.0.first().map(|v| v.0.clone()).unwrap_or_else(|| "default".into()) };
        let v = self.song.variations.get(&self.var);
        self.diff = match v {
            Some(v) if v.difficulties.get(diff).is_some() => diff.to_owned(),
            Some(v) => v.difficulties.0.iter().find(|d| d.0 == "normal").or(v.difficulties.0.first()).map(|d| d.0.clone()).unwrap_or_else(|| "normal".into()),
            None => "normal".into(),
        };
        self.undo.clear();
        self.redo.clear();
        self.dirty = false;
        self.sel.clear();
        self.sel_event = None;
        self.beat = 0.0;
        self.hidden.clear();
        // Saving goes next to the song's own files: its mod, if one supplies it.
        let probe = [registry.rm_song_path(id), registry.chart_path(id, "default"), registry.metadata_path(id, "default")];
        self.save_path = probe.iter().find_map(|p| funkin_core::vfs::from_mod(p)).map(|m| m.join("songs").join(id).join("song.json"));
        self.audio_files = list_audio(registry, id);
        self.load_audio(registry);
        self.icons.clear();
        self.mips.clear();
        let actors: Vec<String> = self.variation().map(|v| v.actors.0.iter().map(|a| a.1.clone()).collect()).unwrap_or_default();
        for c in actors {
            let icon = HealthIcon::load(gfx, assets, &c, false);
            self.icons.insert(c, icon);
        }
        self.modal = Modal::None;
        self.flash(&format!("Opened {}", self.song.title), false);
    }

    /// Decode the current variation's instrumental and voices.
    pub(crate) fn load_audio(&mut self, registry: &SongRegistry) {
        self.tracks = None;
        self.waves = [None, None];
        self.one_voice = false;
        let Some((meta, _)) = self.song.to_runtime(&self.var) else { return };
        let inst = decode(&registry.inst_path(&self.song_id, &meta.play_data.characters.instrumental)).map(Track::new);
        let player: Vec<Pcm> = registry.player_voices(&self.song_id, &meta).iter().filter_map(|p| decode(p)).collect();
        let opponent: Vec<Pcm> = registry.opponent_voices(&self.song_id, &meta).iter().filter_map(|p| decode(p)).collect();
        let mut voices = vec![];
        if player.is_empty() && opponent.is_empty() {
            // One vocal track for everyone: shown on the player's waveform.
            if let Some(p) = registry.voice_list(&self.song_id, &meta).first().and_then(|p| decode(p)) {
                self.one_voice = true;
                self.waves[0] = Some(Wave::new(&p));
                voices.push((true, Track::new(p)));
            }
        } else {
            if let Some(p) = player.first() {
                self.waves[0] = Some(Wave::new(p));
            }
            if let Some(p) = opponent.first() {
                self.waves[1] = Some(Wave::new(p));
            }
            voices.extend(player.into_iter().map(|p| (true, Track::new(p))));
            voices.extend(opponent.into_iter().map(|p| (false, Track::new(p))));
        }
        self.song_ms = match &inst {
            Some(t) => t.pcm.duration_ms(),
            None => {
                let t = self.tempo();
                let end = self.notes_all().map(|n| n.beat + n.length).fold(0.0, f64::max);
                TempoMap::new(&t).ms(end + 16.0).max(60_000.0)
            }
        };
        self.tracks = Some(Tracks { inst, voices });
        self.apply_volumes();
    }

    pub(crate) fn apply_volumes(&self) {
        if let Some(t) = &self.tracks {
            for (_, v) in &t.voices {
                v.set_volume(if self.voices_off { 0.0 } else { 1.0 });
            }
        }
    }

    pub(crate) fn save(&mut self, pick: bool) {
        let path = match (&self.save_path, pick) {
            (Some(p), false) => Some(p.clone()),
            _ => crate::file_dialog::save_dialog("song.json", "RM song", &["json"]),
        };
        let Some(path) = path else { return };
        // Notes and events are kept in time order on disk.
        let mut song = self.song.clone();
        for (_, v) in song.variations.0.iter_mut() {
            v.events.sort_by(|a, b| a.beat.total_cmp(&b.beat));
            for (_, d) in v.difficulties.0.iter_mut() {
                for (_, n) in d.notes.0.iter_mut() {
                    n.sort_by(|a, b| a.beat.total_cmp(&b.beat).then(a.lane.cmp(&b.lane)));
                }
            }
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match std::fs::write(&path, song.to_pretty()) {
            Ok(()) => {
                self.dirty = false;
                self.saved_at = Some(Instant::now());
                self.save_path = Some(path.clone());
                self.flash(&format!("Saved {}", path.display()), false);
                self.g.sound(crate::glass::UiSound::Notify);
            }
            Err(e) => self.flash(&format!("Couldn't save: {e}"), true),
        }
    }

    pub(crate) fn flash(&mut self, msg: &str, error: bool) {
        if error {
            log::warn!("chart editor: {msg}");
            self.g.sound(crate::glass::UiSound::Ding);
        }
        self.status = Some((msg.to_owned(), 5.0, error));
    }

    // ------------------------------------------------------------------
    // Song access
    // ------------------------------------------------------------------

    pub(crate) fn variation(&self) -> Option<&funkin_core::rmformat::song::Variation> {
        self.song.variations.get(&self.var)
    }

    pub(crate) fn tempo(&self) -> Vec<Tempo> {
        self.variation().and_then(|v| v.tempo.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| self.song.tempo.clone())
    }

    pub(crate) fn ms_of(&self, beat: f64) -> f64 {
        let t = self.tempo();
        TempoMap::new(&t).ms(beat)
    }

    pub(crate) fn beat_of(&self, ms: f64) -> f64 {
        let t = self.tempo();
        TempoMap::new(&t).beat(ms)
    }

    pub(crate) fn song_beats(&self) -> f64 {
        self.beat_of(self.song_ms).max(4.0)
    }

    /// Beats per bar at `beat`.
    pub(crate) fn bar_len(&self, beat: f64) -> f64 {
        let t = self.tempo();
        t.iter().rev().find(|x| x.beat <= beat + 1e-9).or(t.first()).map_or(4.0, |x| x.sig[0].max(1) as f64 * 4.0 / x.sig[1].max(1) as f64)
    }

    pub(crate) fn notes(&self, line: &str) -> &[Note] {
        self.variation().and_then(|v| v.difficulties.get(&self.diff)).and_then(|d| d.notes.get(line)).map(Vec::as_slice).unwrap_or(&[])
    }

    fn notes_all(&self) -> impl Iterator<Item = &Note> {
        self.variation().and_then(|v| v.difficulties.get(&self.diff)).into_iter().flat_map(|d| d.notes.0.iter().flat_map(|(_, n)| n.iter()))
    }

    pub(crate) fn note_count(&self) -> usize {
        self.notes_all().count()
    }

    pub(crate) fn events(&self) -> &[Event] {
        self.variation().map(|v| v.events.as_slice()).unwrap_or(&[])
    }

    /// Make a change, keeping an undo step.
    pub(crate) fn edit(&mut self, f: impl FnOnce(&mut Song, &str, &str)) {
        self.checkpoint();
        let (v, d) = (self.var.clone(), self.diff.clone());
        f(&mut self.song, &v, &d);
    }

    /// An undo step without changing anything yet (before a drag).
    pub(crate) fn checkpoint(&mut self) {
        self.undo.push(self.song.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub(crate) fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.song, s));
            self.dirty = true;
            self.fix_selection();
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.song, s));
            self.dirty = true;
            self.fix_selection();
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn fix_selection(&mut self) {
        let sel = std::mem::take(&mut self.sel);
        self.sel = sel.into_iter().filter(|(l, i)| *i < self.notes(l).len()).collect();
        if self.sel_event.is_some_and(|i| i >= self.events().len()) {
            self.sel_event = None;
        }
    }

    pub(crate) fn notes_mut<'a>(song: &'a mut Song, var: &str, diff: &str, line: &str) -> Option<&'a mut Vec<Note>> {
        let d = song.variations.get_mut(var)?.difficulties.get_mut(diff)?;
        if d.notes.get(line).is_none() {
            d.notes.insert(line, Vec::new());
        }
        d.notes.get_mut(line)
    }

    // ------------------------------------------------------------------
    // Editing commands
    // ------------------------------------------------------------------

    pub(crate) fn snap_step(&self) -> f64 {
        if self.snap == 0 {
            1.0 / 192.0
        } else {
            4.0 / self.snap as f64
        }
    }

    /// The cell a beat falls in (V-Slice places notes in the cell clicked).
    pub(crate) fn snap_floor(&self, beat: f64) -> f64 {
        let s = self.snap_step();
        ((beat / s + 1e-9).floor() * s).max(0.0)
    }

    pub(crate) fn place_note(&mut self, line: &str, beat: f64, lane: u32) -> usize {
        let kind = (!self.kind.is_empty()).then(|| self.kind.clone());
        let len = self.hold_default;
        let line_s = line.to_owned();
        let mut idx = 0;
        self.edit(|s, v, d| {
            if let Some(n) = Self::notes_mut(s, v, d, &line_s) {
                n.push(Note { beat, lane, length: len, kind, params: Default::default() });
                idx = n.len() - 1;
            }
        });
        self.sel = vec![(line.to_owned(), idx)];
        self.sel_event = None;
        self.sfx_play("noteLay");
        idx
    }

    pub(crate) fn delete_notes(&mut self, which: &[(String, usize)]) {
        if which.is_empty() {
            return;
        }
        let mut by_line: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (l, i) in which {
            by_line.entry(l.clone()).or_default().push(*i);
        }
        self.edit(|s, v, d| {
            for (l, mut idx) in by_line {
                idx.sort_unstable();
                idx.dedup();
                if let Some(n) = Self::notes_mut(s, v, d, &l) {
                    for i in idx.into_iter().rev() {
                        if i < n.len() {
                            n.remove(i);
                        }
                    }
                }
            }
        });
        self.sel.clear();
        self.sfx_play("noteErase");
    }

    pub(crate) fn delete_selection(&mut self) {
        if !self.sel.is_empty() {
            let s = self.sel.clone();
            self.delete_notes(&s);
        } else if let Some(i) = self.sel_event.take() {
            self.edit(|s, v, _| {
                if let Some(var) = s.variations.get_mut(v) {
                    if i < var.events.len() {
                        var.events.remove(i);
                    }
                }
            });
            self.sfx_play("noteErase");
        }
    }

    /// Change every selected note.
    pub(crate) fn edit_selected(&mut self, f: impl Fn(&mut Note)) {
        let sel = self.sel.clone();
        self.edit(|s, v, d| {
            for (l, i) in &sel {
                if let Some(n) = Self::notes_mut(s, v, d, l).and_then(|n| n.get_mut(*i)) {
                    f(n);
                }
            }
        });
    }

    pub(crate) fn mirror_selection(&mut self) {
        let keys: HashMap<String, u32> = self.variation().map(|v| v.lines.iter().map(|l| (l.id.clone(), l.keys.max(1))).collect()).unwrap_or_default();
        let sel = self.sel.clone();
        self.edit(|s, v, d| {
            for (l, i) in &sel {
                let k = keys.get(l).copied().unwrap_or(4);
                if let Some(n) = Self::notes_mut(s, v, d, l).and_then(|n| n.get_mut(*i)) {
                    n.lane = k - 1 - n.lane.min(k - 1);
                }
            }
        });
    }

    /// Copy the selection a bar later.
    pub(crate) fn duplicate_selection(&mut self) {
        if self.sel.is_empty() {
            return;
        }
        let items: Vec<(String, Note)> = self.sel.iter().filter_map(|(l, i)| self.notes(l).get(*i).map(|n| (l.clone(), n.clone()))).collect();
        let first = items.iter().map(|(_, n)| n.beat).fold(f64::MAX, f64::min);
        let last = items.iter().map(|(_, n)| n.beat).fold(f64::MIN, f64::max);
        let shift = ((last - first) / 4.0).floor() * 4.0 + 4.0;
        self.paste_items(items, shift);
    }

    fn paste_items(&mut self, items: Vec<(String, Note)>, shift: f64) {
        let mut new_sel = vec![];
        self.edit(|s, v, d| {
            for (l, mut n) in items {
                n.beat += shift;
                if let Some(list) = Self::notes_mut(s, v, d, &l) {
                    list.push(n);
                    new_sel.push((l, list.len() - 1));
                }
            }
        });
        self.sel = new_sel;
    }

    pub(crate) fn copy(&mut self) {
        self.clipboard = self.sel.iter().filter_map(|(l, i)| self.notes(l).get(*i).map(|n| (l.clone(), n.clone()))).collect();
        if !self.clipboard.is_empty() {
            self.flash(&format!("Copied {} notes", self.clipboard.len()), false);
        }
    }

    pub(crate) fn paste(&mut self) {
        if self.clipboard.is_empty() {
            return;
        }
        let first = self.clipboard.iter().map(|(_, n)| n.beat).fold(f64::MAX, f64::min);
        let shift = self.snap_floor(self.beat) - first;
        let items = self.clipboard.clone();
        self.paste_items(items, shift);
    }

    pub(crate) fn select_all(&mut self) {
        let lines: Vec<String> = self.variation().map(|v| v.lines.iter().map(|l| l.id.clone()).collect()).unwrap_or_default();
        self.sel = lines.iter().flat_map(|l| (0..self.notes(l).len()).map(move |i| (l.clone(), i))).collect();
    }

    pub(crate) fn add_event(&mut self, beat: f64, kind: &str) {
        let params = default_params(kind);
        let kind = kind.to_owned();
        let mut idx = 0;
        self.edit(|s, v, _| {
            if let Some(var) = s.variations.get_mut(v) {
                var.events.push(Event { beat, kind, params, only: vec![] });
                idx = var.events.len() - 1;
            }
        });
        self.sel_event = Some(idx);
        self.sel.clear();
        self.insp = 1;
        self.sfx_play("noteLay");
    }

    pub(crate) fn set_diff(&mut self, d: &str) {
        self.diff = d.to_owned();
        self.sel.clear();
    }

    pub(crate) fn add_difficulty(&mut self, name: &str) {
        let name = name.trim().to_lowercase();
        if name.is_empty() || self.variation().is_some_and(|v| v.difficulties.get(&name).is_some()) {
            return;
        }
        let speed = self.variation().and_then(|v| v.difficulties.get(&self.diff)).map_or(1.0, |d| d.speed);
        let n2 = name.clone();
        self.edit(|s, v, _| {
            if let Some(var) = s.variations.get_mut(v) {
                var.difficulties.insert(n2, funkin_core::rmformat::song::Difficulty { speed, ..Default::default() });
            }
        });
        self.set_diff(&name);
    }

    // ------------------------------------------------------------------
    // Playback
    // ------------------------------------------------------------------

    fn sfx_play(&self, _name: &str) {}

    fn sound(&self, audio: &Audio, name: &str, vol: f32) {
        if let Some(p) = self.sfx.get(name) {
            audio.play_sfx(p.clone(), vol);
        }
    }

    pub(crate) fn play(&mut self, audio: &Audio) {
        let Some(t) = &self.tracks else { return };
        let mut list: Vec<Arc<Track>> = t.inst.iter().cloned().collect();
        list.extend(t.voices.iter().map(|v| v.1.clone()));
        if list.is_empty() {
            return;
        }
        self.music.yield_audio();
        audio.set_pitch(self.speed);
        audio.play(list, self.ms_of(self.beat).max(0.0));
        self.playing = true;
        self.last_beat = self.beat;
    }

    pub(crate) fn stop(&mut self, audio: &Audio) {
        if self.playing {
            audio.stop();
        }
        self.playing = false;
    }

    pub(crate) fn toggle_play(&mut self, audio: &Audio) {
        if self.playing {
            self.stop(audio);
        } else {
            self.play(audio);
        }
    }

    /// Move the playhead (restarting the audio there if playing).
    pub(crate) fn seek(&mut self, beat: f64, audio: &Audio) {
        let b = beat.clamp(0.0, self.song_beats());
        self.beat = b;
        if self.playing {
            self.stop(audio);
            self.play(audio);
        }
    }

    fn update_playback(&mut self, audio: &Audio) {
        if !self.playing {
            return;
        }
        let ms = audio.song_time_at(Instant::now());
        if ms >= self.song_ms {
            self.stop(audio);
            return;
        }
        let b = self.beat_of(ms);
        let prev = self.last_beat;
        if b > prev {
            if self.hitsounds {
                let lines: Vec<(String, bool)> = self.variation().map(|v| v.lines.iter().map(|l| (l.id.clone(), l.side != "cpu")).collect()).unwrap_or_default();
                let mut player = false;
                let mut opp = false;
                for (l, p) in &lines {
                    if self.hidden.contains(l) {
                        continue;
                    }
                    if self.notes(l).iter().any(|n| n.beat > prev && n.beat <= b) {
                        if *p {
                            player = true;
                        } else {
                            opp = true;
                        }
                    }
                }
                if player {
                    self.sound(audio, "hitNotePlayer", 0.7);
                }
                if opp {
                    self.sound(audio, "hitNoteOpponent", 0.7);
                }
            }
            if self.metronome && b.floor() > prev.floor() {
                let beat = b.floor();
                let bar = self.bar_len(beat);
                self.sound(audio, if (beat / bar).fract().abs() < 1e-6 { "metronome1" } else { "metronome2" }, 0.5);
            }
        }
        self.last_beat = b;
        self.beat = b;
    }

    // ------------------------------------------------------------------
    // Playtest
    // ------------------------------------------------------------------

    pub(crate) fn playtest(&mut self, audio: &Audio, from_here: bool, botplay: bool) -> Option<Outcome> {
        self.stop(audio);
        let mut variations = BTreeMap::new();
        for (name, _) in self.song.variations.iter() {
            if let Some((metadata, chart)) = self.song.to_runtime(name) {
                variations.insert(name.to_string(), funkin_core::song::SongVariation { metadata, chart });
            }
        }
        if variations.is_empty() {
            self.flash("Nothing to play yet", true);
            return None;
        }
        let t = self.tracks.as_ref();
        let inst = t.and_then(|t| t.inst.as_ref()).map(|t| t.pcm.clone());
        let pv = t.map(|t| t.voices.iter().filter(|v| v.0).map(|v| v.1.pcm.clone()).collect()).unwrap_or_default();
        let ov = t.map(|t| t.voices.iter().filter(|v| !v.0).map(|v| v.1.pcm.clone()).collect()).unwrap_or_default();
        let playtest = crate::play::Playtest {
            song: funkin_core::song::Song { id: self.song_id.clone(), variations },
            inst,
            player_voices: pv,
            opponent_voices: ov,
            preview: false,
            minimal: false,
            song_scripts: true,
            volumes: None,
        };
        let request = funkin_core::state::PlayRequest {
            song_id: self.song_id.clone(),
            difficulty: self.diff.clone(),
            variation: self.var.clone(),
            playlist: vec![],
            is_story: false,
            level_id: None,
            instrumental: None,
        };
        let start_ms = if from_here { self.ms_of(self.beat).max(0.0) } else { 0.0 };
        crate::play::set_player_options(Some(self.song.player_options_for(&self.var, &self.diff)));
        Some(Outcome::Playtest(Box::new(PlaytestRequest { request, playtest, practice: false, botplay, start_ms })))
    }

    // ------------------------------------------------------------------
    // The frame
    // ------------------------------------------------------------------

    pub fn frame(&mut self, dt: f32, gfx: &mut Gfx, skin: &NoteSkin, assets: &Assets, registry: &SongRegistry, audio: &Audio) -> Option<Outcome> {
        if let Some((id, d, v)) = self.pending_load.take() {
            self.load(gfx, assets, registry, audio, &id, &d, &v);
        }
        let stage = self.song.variations.get(&self.var).map(|v| v.difficulties.get(&self.diff).and_then(|d| d.stage.clone()).unwrap_or_else(|| v.stage.clone())).unwrap_or_default();
        self.cameras3d = crate::stage3d::scene::cameras_for(registry.root(), registry, &self.song_id, &self.diff, &stage);
        self.g.begin(gfx, dt);
        self.update_playback(audio);
        if let Some(s) = &mut self.status {
            s.1 -= dt;
            if s.1 <= 0.0 {
                self.status = None;
            }
        }
        gfx.begin([0.08, 0.05, 0.16, 1.0]);
        let out = self.draw_all(gfx, skin, registry, audio);
        let out = out.or_else(|| self.keys(audio));
        self.g.finish(gfx, dt);
        self.g.play_sounds(audio);
        self.music.update(audio, assets, dt, self.playing);
        gfx.set_tex_override(&[]);
        if self.quit {
            self.quit = false;
            return Some(Outcome::Quit);
        }
        out
    }

    pub(crate) fn request_load(&mut self, id: &str, diff: &str, var: &str) {
        self.pending_load = Some((id.to_owned(), diff.to_owned(), var.to_owned()));
    }

    pub(crate) fn request_quit(&mut self) {
        self.quit = true;
    }

    /// Keyboard shortcuts (when no field has the keyboard).
    fn keys(&mut self, audio: &Audio) -> Option<Outcome> {
        if self.g.typing() {
            return None;
        }
        let keys = self.g.input.keys.clone();
        let (ctrl, shift) = (self.g.input.ctrl, self.g.input.shift);
        // Esc closes an open menu or dropdown first.
        if self.g.overlay_open() {
            if keys.contains(&KeyCode::Escape) {
                self.g.close_overlay();
            }
            return None;
        }
        if !matches!(self.modal, Modal::None) {
            if keys.contains(&KeyCode::Escape) {
                if !matches!(self.modal, Modal::Open { .. }) || !self.song_id.is_empty() {
                    self.modal = Modal::None;
                }
            }
            return None;
        }
        for k in keys {
            match k {
                KeyCode::Space => self.toggle_play(audio),
                KeyCode::Enter | KeyCode::NumpadEnter => return self.playtest(audio, !ctrl, shift),
                KeyCode::KeyS if ctrl => self.save(shift),
                KeyCode::KeyZ if ctrl && shift => self.redo(),
                KeyCode::KeyZ if ctrl => self.undo(),
                KeyCode::KeyY if ctrl => self.redo(),
                KeyCode::KeyA if ctrl => self.select_all(),
                KeyCode::KeyC if ctrl => self.copy(),
                KeyCode::KeyX if ctrl => {
                    self.copy();
                    self.delete_selection();
                }
                KeyCode::KeyV if ctrl => self.paste(),
                KeyCode::KeyD if ctrl => self.duplicate_selection(),
                KeyCode::KeyO if ctrl => self.modal = Modal::Open { filter: String::new() },
                KeyCode::KeyM if ctrl => self.mirror_selection(),
                KeyCode::Delete | KeyCode::Backspace => self.delete_selection(),
                KeyCode::Digit1 => self.tool = Tool::Draw,
                KeyCode::Digit2 => self.tool = Tool::Select,
                KeyCode::Digit3 => self.tool = Tool::Erase,
                KeyCode::KeyQ => self.step_snap(-1),
                KeyCode::KeyE => self.step_snap(1),
                KeyCode::ArrowUp | KeyCode::KeyW => {
                    let b = self.snap_floor(self.beat - self.snap_step() + 1e-6);
                    self.seek(b, audio);
                }
                KeyCode::ArrowDown | KeyCode::KeyS => {
                    let b = self.snap_floor(self.beat + self.snap_step() + 1e-6);
                    self.seek(b, audio);
                }
                KeyCode::PageUp => {
                    let bar = self.bar_len(self.beat);
                    self.seek(((self.beat - 1e-6) / bar).floor() * bar - if (self.beat / bar).fract() < 1e-6 { bar } else { 0.0 }, audio);
                }
                KeyCode::PageDown => {
                    let bar = self.bar_len(self.beat);
                    self.seek(((self.beat + 1e-6) / bar).floor() * bar + bar, audio);
                }
                KeyCode::Home => self.seek(0.0, audio),
                KeyCode::End => {
                    let b = self.song_beats();
                    self.seek(b, audio);
                }
                KeyCode::Escape => {
                    if !self.sel.is_empty() || self.sel_event.is_some() {
                        self.sel.clear();
                        self.sel_event = None;
                    }
                }
                KeyCode::F1 => self.modal = Modal::Keys,
                _ => {}
            }
        }
        None
    }

    pub(crate) fn step_snap(&mut self, d: i32) {
        let i = SNAPS.iter().position(|&s| s == self.snap).unwrap_or(3) as i32;
        let n = (i + d).clamp(0, SNAPS.len() as i32 - 2);
        self.snap = SNAPS[n as usize];
    }
}

fn empty_song() -> Song {
    Song::parse(r#"{"format":"rm-chart","title":"","tempo":[{"beat":0,"bpm":100}],"variations":{"default":{"actors":{"player":"bf","opponent":"dad","spectator":"gf"},"lines":[{"id":"opponent","actor":"opponent","side":"cpu"},{"id":"player","actor":"player","side":"player"},{"id":"spectator","actor":"spectator","side":"cpu","visible":false}],"difficulties":{"normal":{"speed":1.0,"notes":{}}}}}}"#).expect("empty song")
}

/// Defaults for a new event of `kind`.
pub(crate) fn default_params(kind: &str) -> serde_json::Value {
    use serde_json::json;
    match kind {
        "cam.focus" => json!({ "target": "player" }),
        "cam.zoom" => json!({ "zoom": 1.3, "mode": "stage", "beats": 1.0, "ease": "sineInOut" }),
        "actor.play" => json!({ "actor": "player", "anim": "hey", "force": true }),
        "scroll.speed" => json!({ "scroll": 1.0, "beats": 0.0 }),
        "actor.change" => json!({ "actor": "opponent", "id": "dad" }),
        "stage.lights" => json!({ "color": "random", "seconds": 1.0 }),
        _ => json!({}),
    }
}

/// Stage ids from `data/stages` and the RM `stages/` folders.
fn list_stages(registry: &SongRegistry) -> Vec<String> {
    let root = registry.root().to_path_buf();
    let mut out = vec![];
    for dir in [root.join("data").join("stages"), root.join("stages")] {
        if let Ok(list) = funkin_core::vfs::read_dir(&dir) {
            for e in list {
                let p = e.path;
                let id = if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json")) {
                    p.file_stem().map(|s| s.to_string_lossy().into_owned())
                } else if funkin_core::vfs::is_file(&p.join("stage.json")) {
                    p.file_name().map(|s| s.to_string_lossy().into_owned())
                } else {
                    None
                };
                if let Some(id) = id {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
        }
    }
    out.sort();
    out
}

/// The song's audio files (`Inst*`, `Voices*`: `.ogg` or `.mp3`).
fn list_audio(registry: &SongRegistry, id: &str) -> Vec<String> {
    let dir = registry.root().join("songs").join(id.to_lowercase());
    let mut out: Vec<String> = funkin_core::vfs::read_dir(&dir)
        .map(|l| l.into_iter().filter_map(|e| e.path.file_name().map(|n| n.to_string_lossy().into_owned())).filter(|n| [".ogg", ".mp3"].iter().any(|e| n.to_lowercase().ends_with(e))).collect())
        .unwrap_or_default();
    out.sort();
    out
}

/// A song to play from the editor, and how.
pub struct PlaytestRequest {
    pub request: funkin_core::state::PlayRequest,
    pub playtest: crate::play::Playtest,
    pub practice: bool,
    pub botplay: bool,
    pub start_ms: f64,
}

/// Frames per [`Wave`] bucket.
const WAVE_BUCKET: usize = 64;

/// A vocal track's waveform: min/max of channel 0 per bucket of frames.
pub(crate) struct Wave {
    rate: f64,
    buckets: Vec<(f32, f32)>,
}

impl Wave {
    pub(crate) fn new(pcm: &crate::audio::Pcm) -> Self {
        let frames = pcm.frames();
        let mut buckets = Vec::with_capacity(frames / WAVE_BUCKET + 1);
        let mut i = 0;
        while i < frames {
            let end = (i + WAVE_BUCKET).min(frames);
            let (mut lo, mut hi) = (0.0f32, 0.0f32);
            for f in i..end {
                let v = pcm.samples[f * 2];
                lo = lo.min(v);
                hi = hi.max(v);
            }
            buckets.push((lo, hi));
            i = end;
        }
        Self { rate: pcm.rate as f64 / WAVE_BUCKET as f64, buckets }
    }

    /// Min and max over `[a, b)` seconds.
    pub(crate) fn range(&self, a: f64, b: f64) -> Option<(f32, f32)> {
        let i0 = (a * self.rate).floor().max(0.0) as usize;
        let i1 = ((b * self.rate).floor() as usize).max(i0 + 1).min(self.buckets.len());
        if i0 >= i1 {
            return None;
        }
        Some(self.buckets[i0..i1].iter().fold((0.0f32, 0.0f32), |(lo, hi), &(l, h)| (lo.min(l), hi.max(h))))
    }
}
