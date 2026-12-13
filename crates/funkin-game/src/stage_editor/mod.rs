//! The stage editor: a beginner-friendly editor for V-Slice stage files
//! (`data/stages/<id>.json`).
//!
//! The document ([`StageDoc`]) lives in `funkin_core::stagedoc` and
//! round-trips whatever it doesn't know. The preview ([`preview`]) is a
//! [`crate::world::World`] built from the document by the game's own stage
//! loader, so it matches a song exactly. The panels ([`panels`]) use the
//! chart editor's HaxeUI stand-in; the music and UI sounds are the chart
//! editor's (`chartEditorLoop`, `chartingSounds/*`).

mod panels;
pub mod preview;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use funkin_core::chardoc::{Problem, Severity};
use funkin_core::stagedoc::{PropDoc, SlotDoc, StageDoc};
use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::audio::{Audio, Pcm, Track};
use crate::chart_editor::ui::{self, Cmd, Input, Mods, UiState, Window};
use crate::gfx::ttf::TtfFont;
use crate::gfx::{Gfx, TexId};
pub use preview::Sel;
use preview::Preview;

const AUTOSAVE_EVERY: f32 = 20.0;
const UNDO_MERGE_SECS: f32 = 1.0;
const MAX_UNDO: usize = 200;
const NOTICE_SECS: f32 = 4.0;

/// The chart editor's UI sounds (`chartingSounds/<name>`).
const SOUNDS: [&str; 9] = ["ClickDown", "ClickUp", "noteLay", "noteErase", "undo", "stretch1_UI", "stretch2_UI", "stretchSNAP_UI", "openWindow"];
const SOUND_EXIT: &str = "exitWindow";

/// Friendly names of the slots, in [`funkin_core::stagedoc::SLOT_KEYS`] order.
pub const SLOT_NAMES: [&str; 3] = ["Player (bf)", "Opponent (dad)", "Girlfriend (gf)"];

pub enum StageOutcome {
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Source {
    /// The file Save writes; `None` asks where (a new stage or a base-game one).
    pub path: Option<PathBuf>,
    pub id: String,
    /// The mod folder the stage comes from (its images are found there too).
    pub image_root: Option<PathBuf>,
    pub origin: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub file: PathBuf,
    pub source: Source,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    Start,
    Edit,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pending {
    Quit,
    Start,
    Open(Box<Entry>),
    New,
}

#[derive(Debug, Clone)]
pub(crate) struct SaveForm {
    pub targets: Vec<PathBuf>,
    pub id: String,
    pub target: usize,
    pub new_mod: String,
    pub custom: Option<PathBuf>,
}

pub(crate) enum Modal {
    Open { filter: String, entries: Vec<Entry> },
    Save(SaveForm),
    Unsaved(Pending),
    Help,
    NewStage { id: String, name: String },
}

pub(crate) struct ModalWin {
    pub kind: Modal,
    pub win: Window,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drag {
    Prop(usize),
    Slot(usize),
    Camera(usize),
    Pan,
}

pub struct StageEditor {
    pub(crate) assets: Assets,
    pub(crate) input: Input,
    pub(crate) ui: UiState,
    pub(crate) pick: Option<(String, usize)>,
    pub(crate) cmds: Vec<Cmd>,
    pub(crate) ui_font: Option<Rc<TtfFont>>,
    pub(crate) title_font: Option<Rc<TtfFont>>,
    bg: Option<TexId>,
    pub(crate) screen: Screen,
    pub(crate) modal: Option<ModalWin>,
    pub(crate) wins: [Window; 2],

    pub(crate) doc: StageDoc,
    committed: StageDoc,
    pub(crate) saved: StageDoc,
    undo: Vec<StageDoc>,
    redo: Vec<StageDoc>,
    last_edit: (String, f32),
    pub(crate) edit_kind: String,
    pub(crate) src: Source,
    pub(crate) sel: Sel,
    /// The selected animation of the selected prop.
    pub(crate) anim_sel: usize,

    pub(crate) pv: Preview,
    /// The characters shown in the bf, dad and gf spots.
    pub(crate) chars: [String; 3],
    pub(crate) show_chars: bool,
    pub(crate) show_camera: bool,
    pub(crate) lock_ratio: bool,
    pub(crate) dark: bool,
    pub(crate) show_problems: bool,
    drag: Option<(Drag, [f32; 2], [f64; 2], bool)>,

    pub(crate) notices: Vec<(String, f32, bool)>,
    autosave_t: f32,
    autosaved: Option<StageDoc>,
    pub(crate) recovery: Option<(Entry, StageDoc, i64)>,
    pub(crate) clock: f32,
    outcome: Option<StageOutcome>,
    pub(crate) problems: Vec<Problem>,
    /// Character ids that can be shown (read once).
    pub(crate) char_ids: Vec<String>,
    /// Image keys of the stage's library (by library), read when first needed.
    pub(crate) image_cache: HashMap<String, Vec<String>>,

    sfx: HashMap<&'static str, Arc<Pcm>>,
    pub(crate) sounds: Vec<&'static str>,
    theme_music: bool,
    music: Option<Arc<Track>>,
    music_t: f32,
}

fn prefs_path() -> PathBuf {
    crate::settings::data_dir().join("stage_editor.json")
}

fn autosave_path() -> PathBuf {
    crate::settings::data_dir().join("backups").join("stages").join("autosave.json")
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Every stage that can be opened: the base game's, then each mod's.
pub(crate) fn list_entries(assets: &Assets) -> Vec<Entry> {
    let mut out = vec![];
    let dir = assets.root.join("data").join("stages");
    let mut base: Vec<Entry> = funkin_core::vfs::read_dir(&dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !e.is_dir && e.name.to_lowercase().ends_with(".json"))
        .map(|e| {
            let p = dir.join(&e.name);
            let id = e.name[..e.name.len() - 5].to_owned();
            let name = read_name(&p).unwrap_or_else(|| id.clone());
            Entry { file: p, name, source: Source { path: None, id, image_root: None, origin: "Base game".into() } }
        })
        .collect();
    base.sort_by(|a, b| a.source.id.to_lowercase().cmp(&b.source.id.to_lowercase()));
    out.extend(base);
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(crate::menus::mods::mods_dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for m in dirs {
        let folder = folder_name(&m);
        let sdir = m.join("data").join("stages");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&sdir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json"))).collect();
        files.sort();
        for f in files {
            let id = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let name = read_name(&f).unwrap_or_else(|| id.clone());
            out.push(Entry { file: f.clone(), name, source: Source { path: Some(f), id, image_root: Some(m.clone()), origin: format!("Mod: {folder}") } });
        }
    }
    out
}

fn read_name(p: &Path) -> Option<String> {
    let t = funkin_core::vfs::read_to_string(p).ok()?;
    let v: serde_json::Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()?;
    v.get("name").and_then(|n| n.as_str()).filter(|n| !n.is_empty()).map(str::to_owned)
}

pub(crate) fn folder_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

/// An id usable as a file name. Stage ids are camelCase in the base game, so case is kept.
pub(crate) fn clean_id(s: &str) -> String {
    let s: String = s.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let s = s.trim_matches('-').to_owned();
    let mut out = String::new();
    for c in s.chars() {
        if !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    out
}

impl StageEditor {
    /// `open`: a stage id to open straight away (dev hooks), else the start screen.
    pub fn new(gfx: &mut Gfx, assets: &Assets, open: Option<&str>) -> Self {
        let chart_prefs: serde_json::Value = std::fs::read_to_string(crate::settings::data_dir().join("chart_editor.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let mut sfx = HashMap::new();
        for n in SOUNDS.iter().copied().chain([SOUND_EXIT]) {
            if let Some(p) = assets.sound(&format!("chartingSounds/{n}")) {
                sfx.insert(n, p);
            }
        }
        let mut char_ids: Vec<String> = crate::char_editor::list_entries(assets).into_iter().map(|e| e.source.id).collect();
        char_ids.sort();
        char_ids.dedup();
        let mut ed = Self {
            assets: assets.clone(),
            input: Input::default(),
            ui: UiState::default(),
            pick: None,
            cmds: vec![],
            ui_font: ui::load_ui_font(assets).map(Rc::new),
            title_font: assets.ttf_path("VCR_OSD_Mono.ttf").and_then(|p| TtfFont::load(&p).ok()).map(Rc::new),
            bg: assets.texture(gfx, "menuDesat").ok(),
            screen: Screen::Start,
            modal: None,
            wins: [Window::new(6.0, 44.0, 300.0, 670.0), Window::new(974.0, 44.0, 300.0, 670.0)],
            doc: StageDoc::default(),
            committed: StageDoc::default(),
            saved: StageDoc::default(),
            undo: vec![],
            redo: vec![],
            last_edit: (String::new(), -10.0),
            edit_kind: String::new(),
            src: Source { path: None, id: "newStage".into(), image_root: None, origin: "New".into() },
            sel: Sel::None,
            anim_sel: 0,
            pv: Preview::new(),
            chars: ["bf".into(), "dad".into(), "gf".into()],
            show_chars: true,
            show_camera: true,
            lock_ratio: true,
            dark: chart_prefs.get("theme").and_then(|t| t.as_str()) != Some("light"),
            show_problems: true,
            drag: None,
            notices: vec![],
            autosave_t: 0.0,
            autosaved: None,
            recovery: None,
            clock: 0.0,
            outcome: None,
            problems: vec![],
            char_ids,
            image_cache: HashMap::new(),
            sfx,
            sounds: vec![],
            theme_music: chart_prefs.get("themeMusic").and_then(|t| t.as_bool()).unwrap_or(true),
            music: None,
            music_t: 0.0,
        };
        for w in &mut ed.wins {
            w.open = true;
        }
        ed.load_prefs();
        ed.load_recovery();
        if let Some(id) = open {
            if let Some(e) = list_entries(assets).into_iter().find(|e| e.source.id == id) {
                ed.open_entry(&e);
            } else {
                ed.notice(&format!("No stage \"{id}\"."), true);
            }
        }
        ed
    }

    fn load_prefs(&mut self) {
        let v: serde_json::Value = std::fs::read_to_string(prefs_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if let Some(a) = v.get("characters").and_then(|c| c.as_array()) {
            for (i, c) in a.iter().take(3).enumerate() {
                if let Some(s) = c.as_str() {
                    self.chars[i] = s.to_owned();
                }
            }
        }
        self.show_chars = v.get("showCharacters").and_then(|x| x.as_bool()).unwrap_or(true);
        self.show_camera = v.get("showCamera").and_then(|x| x.as_bool()).unwrap_or(true);
        self.lock_ratio = v.get("lockRatio").and_then(|x| x.as_bool()).unwrap_or(true);
    }

    pub(crate) fn save_prefs(&self) {
        let v = serde_json::json!({
            "characters": self.chars,
            "showCharacters": self.show_chars,
            "showCamera": self.show_camera,
            "lockRatio": self.lock_ratio,
        });
        let _ = std::fs::create_dir_all(crate::settings::data_dir());
        if let Err(e) = std::fs::write(prefs_path(), serde_json::to_string_pretty(&v).unwrap_or_default()) {
            log::warn!("stage editor prefs: {e}");
        }
    }

    // ------------------------------------------------------------------
    // Opening and saving
    // ------------------------------------------------------------------

    pub(crate) fn dirty(&self) -> bool {
        self.screen == Screen::Edit && self.doc != self.saved
    }

    fn start_editing(&mut self, doc: StageDoc, src: Source, saved: StageDoc) {
        self.doc = doc;
        self.committed = self.doc.clone();
        self.saved = saved;
        self.undo.clear();
        self.redo.clear();
        self.src = src;
        self.sel = Sel::None;
        self.anim_sel = 0;
        self.screen = Screen::Edit;
        self.modal = None;
        self.ui.focus = None;
        self.pv.invalidate();
        self.pv.refit = true;
        self.autosaved = None;
        self.autosave_t = 0.0;
        for w in &mut self.wins {
            w.scroll = 0.0;
        }
    }

    pub(crate) fn open_entry(&mut self, e: &Entry) {
        match funkin_core::vfs::read_to_string(&e.file).map_err(|err| err.to_string()).and_then(|t| StageDoc::parse(&t)) {
            Ok(doc) => {
                self.start_editing(doc.clone(), e.source.clone(), doc);
                self.notice(&format!("Opened {} ({}). Drag things around in the middle; click one to edit it.", self.display_name(), e.source.origin), false);
            }
            Err(err) => self.notice(&format!("Couldn't open {}: {err}", e.file.display()), true),
        }
    }

    pub(crate) fn new_stage(&mut self, id: &str, name: &str) {
        let id = clean_id(id);
        let id = if id.is_empty() { "newStage".to_owned() } else { id };
        let doc = StageDoc::starter(if name.trim().is_empty() { &id } else { name.trim() });
        self.start_editing(doc, Source { path: None, id, image_root: None, origin: "New".into() }, StageDoc::default());
        self.notice("New stage: add images with \"+ Image\" on the left, then drag them into place.", false);
    }

    /// A stage .json dropped on the window.
    pub fn on_file_drop(&mut self, path: PathBuf) {
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
            self.notice("Drop a stage .json file here to open it.", true);
            return;
        }
        if self.dirty() {
            self.notice("Save or undo your changes first, then drop the file again.", true);
            return;
        }
        let id = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        // `<mod>/data/stages/<id>.json`: images are in `<mod>`.
        let root = path.parent().and_then(|p| p.parent()).and_then(|p| p.parent()).map(Path::to_owned);
        let e = Entry { file: path.clone(), name: id.clone(), source: Source { path: Some(path.clone()), id, image_root: root, origin: "File".into() } };
        self.open_entry(&e);
    }

    pub(crate) fn display_name(&self) -> String {
        if self.doc.name.is_empty() {
            self.src.id.clone()
        } else {
            self.doc.name.clone()
        }
    }

    pub(crate) fn save(&mut self) {
        match self.src.path.clone() {
            Some(p) => {
                let root = p.parent().and_then(|p| p.parent()).and_then(|p| p.parent()).map(Path::to_owned);
                self.write_to(&p, root.as_deref(), false);
            }
            None => self.open_save_dialog(),
        }
    }

    pub(crate) fn open_save_dialog(&mut self) {
        let targets = crate::char_editor::save_targets();
        let target = self.src.path.as_ref().and_then(|p| targets.iter().position(|t| p.starts_with(t))).or_else(|| self.src.image_root.as_ref().and_then(|r| targets.iter().position(|t| t == r))).unwrap_or(if targets.is_empty() { usize::MAX } else { 0 });
        let form = SaveForm { targets: targets.clone(), id: self.src.id.clone(), target: target.min(targets.len()), new_mod: "My Stages".into(), custom: None };
        self.show_modal(Modal::Save(form), 520.0, 380.0);
    }

    pub(crate) fn save_root(form: &SaveForm) -> Option<PathBuf> {
        if let Some(c) = &form.custom {
            return Some(c.clone());
        }
        match form.targets.get(form.target) {
            Some(p) => Some(p.clone()),
            None => {
                let name = form.new_mod.trim();
                (!name.is_empty()).then(|| crate::menus::mods::mods_dir().join(name))
            }
        }
    }

    pub(crate) fn save_form(&mut self, form: &SaveForm) {
        let id = clean_id(&form.id);
        if id.is_empty() {
            self.notice("Give the stage an id (its file name) first.", true);
            return;
        }
        let Some(root) = Self::save_root(form) else {
            self.notice("Pick a mod to save into, or name a new one.", true);
            return;
        };
        if form.custom.is_none() && !root.join("_polymod_meta.json").is_file() {
            let mut meta = serde_json::json!({
                "title": folder_name(&root),
                "description": "Stages made with the RM Engine stage editor.",
                "contributors": [],
                "api_version": "0.7.0",
                "mod_version": "1.0.0",
                "license": "",
            });
            crate::rm_mod::mark(&mut meta);
            if let Err(e) = std::fs::create_dir_all(&root).and_then(|_| std::fs::write(root.join("_polymod_meta.json"), serde_json::to_string_pretty(&meta).unwrap_or_default())) {
                self.notice(&format!("Couldn't make the mod folder: {e}"), true);
                return;
            }
        }
        let file = root.join("data").join("stages").join(format!("{id}.json"));
        self.src.id = id;
        self.write_to(&file, Some(&root), true);
        self.modal = None;
    }

    /// Write the stage to `file` (dev hooks and Save).
    pub fn write_to(&mut self, file: &Path, root: Option<&Path>, moved: bool) {
        let text = self.doc.to_pretty();
        let r = file.parent().map(std::fs::create_dir_all).unwrap_or(Ok(())).and_then(|_| std::fs::write(file, &text));
        match r {
            Ok(()) => {
                self.saved = self.doc.clone();
                self.src.path = Some(file.to_owned());
                if moved {
                    if let Some(root) = root {
                        self.src.image_root = Some(root.to_owned());
                        self.src.origin = format!("Mod: {}", folder_name(root));
                    }
                }
                let _ = std::fs::remove_file(autosave_path());
                self.recovery = None;
                self.autosaved = None;
                let live = root.is_some_and(|r| funkin_core::vfs::mods().iter().any(|m| m == r));
                let hint = if live || root.is_none() { "" } else { " Turn the mod on (and restart) to use it in songs." };
                self.notice(&format!("Saved to {}.{hint}", file.display()), false);
            }
            Err(e) => self.notice(&format!("Couldn't save {}: {e}", file.display()), true),
        }
    }

    // ------------------------------------------------------------------
    // Autosave and recovery
    // ------------------------------------------------------------------

    fn load_recovery(&mut self) {
        let Some(v) = std::fs::read_to_string(autosave_path()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { return };
        let Some(doc) = v.get("doc").and_then(|d| StageDoc::from_value(d).ok()) else { return };
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
        let path = s("path").map(PathBuf::from);
        let source = Source { path: path.clone(), id: s("id").unwrap_or_else(|| "recovered".into()), image_root: s("imageRoot").map(PathBuf::from), origin: s("origin").unwrap_or_else(|| "Recovered".into()) };
        let e = Entry { file: path.unwrap_or_default(), name: doc.name.clone(), source };
        self.recovery = Some((e, doc, v.get("time").and_then(|t| t.as_i64()).unwrap_or(0)));
    }

    pub(crate) fn recover(&mut self) {
        let Some((e, doc, _)) = self.recovery.take() else { return };
        let saved = e.source.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| StageDoc::parse(&t).ok()).unwrap_or_default();
        self.start_editing(doc, e.source, saved);
        self.notice("Recovered your unsaved work. Save it to keep it.", false);
    }

    pub(crate) fn discard_recovery(&mut self) {
        self.recovery = None;
        let _ = std::fs::remove_file(autosave_path());
    }

    fn write_autosave(&mut self) {
        if !self.dirty() || self.autosaved.as_ref() == Some(&self.doc) {
            return;
        }
        let v = serde_json::json!({
            "id": self.src.id,
            "path": self.src.path.as_ref().map(|p| p.display().to_string()),
            "imageRoot": self.src.image_root.as_ref().map(|p| p.display().to_string()),
            "origin": self.src.origin,
            "time": now_secs(),
            "doc": self.doc.to_value(),
        });
        let p = autosave_path();
        let r = p.parent().map(std::fs::create_dir_all).unwrap_or(Ok(())).and_then(|_| std::fs::write(&p, serde_json::to_string_pretty(&v).unwrap_or_default()));
        match r {
            Ok(()) => self.autosaved = Some(self.doc.clone()),
            Err(e) => log::warn!("stage editor autosave: {e}"),
        }
    }

    pub fn on_window_close(&mut self) {
        self.write_autosave();
        self.save_prefs();
    }

    // ------------------------------------------------------------------
    // Undo
    // ------------------------------------------------------------------

    fn track_changes(&mut self) {
        if self.doc == self.committed {
            self.edit_kind.clear();
            return;
        }
        let kind = if self.edit_kind.is_empty() { "edit".to_owned() } else { std::mem::take(&mut self.edit_kind) };
        let merging = self.drag.is_some_and(|d| d.3) || (kind == self.last_edit.0 && self.clock - self.last_edit.1 < UNDO_MERGE_SECS && kind != "edit");
        if !merging {
            self.undo.push(self.committed.clone());
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
        }
        if let Some(d) = &mut self.drag {
            d.3 = true;
        }
        self.redo.clear();
        self.last_edit = (kind, self.clock);
        self.committed = self.doc.clone();
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn undo(&mut self) {
        if let Some(d) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.doc, d));
            self.after_history();
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(d) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.doc, d));
            self.after_history();
        }
    }

    fn after_history(&mut self) {
        self.committed = self.doc.clone();
        self.last_edit = (String::new(), -10.0);
        self.ui.focus = None;
        self.sounds.push("undo");
        self.clamp_sel();
    }

    fn clamp_sel(&mut self) {
        match self.sel {
            Sel::Prop(i) if i >= self.doc.props.len() => self.sel = if self.doc.props.is_empty() { Sel::None } else { Sel::Prop(self.doc.props.len() - 1) },
            Sel::Slot(i) if self.doc.slots[i].is_none() => self.sel = Sel::None,
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // Props
    // ------------------------------------------------------------------

    pub(crate) fn select(&mut self, s: Sel) {
        if s != self.sel {
            self.sel = s;
            self.anim_sel = 0;
            self.ui.focus = None;
        }
    }

    /// A prop in front of everything there now (unless `z` is given), in the middle of the view.
    pub(crate) fn add_prop(&mut self, mut p: PropDoc) {
        p.name = self.doc.free_prop_name(&p.name);
        if p.position == [0.0, 0.0] {
            let c = self.pv.center;
            p.position = [(c[0] - 150.0).round() as f64, (c[1] - 150.0).round() as f64];
        }
        let at = self.doc.props.len();
        self.doc.props.push(p);
        self.edit_kind = "add".into();
        self.sounds.push("noteLay");
        self.select(Sel::Prop(at));
    }

    pub(crate) fn add_image_prop(&mut self) {
        let z = self.doc.props.iter().map(|p| p.z_index).max().unwrap_or(0) + 10;
        let mut p = PropDoc::new("prop", "");
        p.z_index = z;
        self.add_prop(p);
        self.notice("Added a prop: now pick its image on the right (Image).", false);
    }

    pub(crate) fn add_color_prop(&mut self) {
        let mut p = PropDoc::new("colorBox", "#000000");
        p.scale = [300.0, 300.0];
        p.z_index = self.doc.props.iter().map(|p| p.z_index).min().unwrap_or(10) - 10;
        self.add_prop(p);
        self.notice("Added a colour box behind everything; its scale is its size in pixels.", false);
    }

    pub(crate) fn duplicate(&mut self) {
        let Sel::Prop(i) = self.sel else { return };
        let Some(mut p) = self.doc.props.get(i).cloned() else { return };
        p.name = self.doc.free_prop_name(&p.name);
        p.position[0] += 40.0;
        p.position[1] += 40.0;
        self.doc.props.insert(i + 1, p);
        self.edit_kind = "add".into();
        self.sounds.push("noteLay");
        self.select(Sel::Prop(i + 1));
    }

    pub(crate) fn delete(&mut self) {
        match self.sel {
            Sel::Prop(i) if i < self.doc.props.len() => {
                let gone = self.doc.props.remove(i).name;
                self.edit_kind = "delete".into();
                self.sounds.push("noteErase");
                self.sel = Sel::None;
                self.notice(&format!("Deleted \"{gone}\" (Ctrl+Z brings it back)."), false);
            }
            Sel::Slot(i) => {
                self.doc.slots[i] = None;
                self.edit_kind = "delete".into();
                self.sounds.push("noteErase");
                self.sel = Sel::None;
                self.notice(&format!("Removed the {} spot (Ctrl+Z brings it back).", SLOT_NAMES[i]), false);
            }
            _ => {}
        }
    }

    /// The selection's zIndex.
    pub(crate) fn sel_z(&self) -> Option<i32> {
        match self.sel {
            Sel::Prop(i) => self.doc.props.get(i).map(|p| p.z_index),
            Sel::Slot(i) => self.doc.slots[i].as_ref().map(|s| s.z_index),
            Sel::None => None,
        }
    }

    fn set_sel_z(&mut self, z: i32) {
        match self.sel {
            Sel::Prop(i) => {
                if let Some(p) = self.doc.props.get_mut(i) {
                    p.z_index = z;
                }
            }
            Sel::Slot(i) => {
                if let Some(s) = self.doc.slots[i].as_mut() {
                    s.z_index = z;
                }
            }
            Sel::None => {}
        }
        self.edit_kind = "layer".into();
    }

    /// Every layer (zIndex) in use, other than the selection's.
    fn other_zs(&self) -> Vec<i32> {
        let mut v: Vec<i32> = self.doc.props.iter().enumerate().filter(|(i, _)| self.sel != Sel::Prop(*i)).map(|(_, p)| p.z_index).collect();
        v.extend(self.doc.slots.iter().enumerate().filter(|(i, _)| self.sel != Sel::Slot(*i)).filter_map(|(_, s)| s.as_ref().map(|s| s.z_index)));
        v
    }

    /// Bring forward (`d` > 0) or send back past the next thing on stage.
    pub(crate) fn step_layer(&mut self, d: i32) {
        let Some(z) = self.sel_z() else { return };
        let zs = self.other_zs();
        let next = if d > 0 { zs.iter().filter(|o| **o >= z).min().map(|o| o + 1) } else { zs.iter().filter(|o| **o <= z).max().map(|o| o - 1) };
        match next {
            Some(n) => self.set_sel_z(n),
            None => self.notice(if d > 0 { "It's already in front of everything." } else { "It's already behind everything." }, false),
        }
    }

    pub(crate) fn nudge(&mut self, dx: f64, dy: f64, camera: bool) {
        match self.sel {
            Sel::Prop(i) => {
                if let Some(p) = self.doc.props.get_mut(i) {
                    p.position[0] += dx;
                    p.position[1] += dy;
                }
            }
            Sel::Slot(i) => {
                if let Some(s) = self.doc.slots[i].as_mut() {
                    let t = if camera { &mut s.camera_offsets } else { &mut s.position };
                    t[0] += dx;
                    t[1] += dy;
                }
            }
            Sel::None => return,
        }
        self.edit_kind = "nudge".into();
    }

    pub(crate) fn add_slot(&mut self, i: usize) {
        if self.doc.slots[i].is_none() {
            self.doc.slots[i] = Some(SlotDoc::default_for(i));
            self.edit_kind = "add".into();
            self.sounds.push("noteLay");
            self.select(Sel::Slot(i));
        }
    }

    // ------------------------------------------------------------------
    // Leaving
    // ------------------------------------------------------------------

    pub(crate) fn guarded(&mut self, p: Pending, audio: &Audio) {
        if self.dirty() {
            self.show_modal(Modal::Unsaved(p), 460.0, 200.0);
        } else {
            self.run_pending(p, audio);
        }
    }

    pub(crate) fn run_pending(&mut self, p: Pending, audio: &Audio) {
        self.modal = None;
        match p {
            Pending::Quit => {
                self.save_prefs();
                self.stop_music(audio);
                self.outcome = Some(StageOutcome::Quit);
            }
            Pending::Start => {
                self.screen = Screen::Start;
                self.load_recovery();
            }
            Pending::Open(e) => self.open_entry(&e),
            Pending::New => self.show_modal(Modal::NewStage { id: "myStage".into(), name: "My Stage".into() }, 440.0, 240.0),
        }
    }

    pub(crate) fn discard(&mut self) {
        self.doc = self.saved.clone();
        self.committed = self.doc.clone();
        let _ = std::fs::remove_file(autosave_path());
        self.recovery = None;
    }

    pub(crate) fn show_modal(&mut self, kind: Modal, w: f32, h: f32) {
        let mut win = Window::centered(w, h);
        win.show();
        self.ui.focus = None;
        self.sounds.push("openWindow");
        self.modal = Some(ModalWin { kind, win });
    }

    pub(crate) fn show_open(&mut self) {
        let entries = list_entries(&self.assets);
        self.show_modal(Modal::Open { filter: String::new(), entries }, 640.0, 560.0);
    }

    pub(crate) fn notice(&mut self, text: &str, error: bool) {
        if error {
            log::warn!("stage editor: {text}");
        }
        self.notices.push((text.to_owned(), NOTICE_SECS + text.len() as f32 / 40.0, error));
        if self.notices.len() > 4 {
            self.notices.remove(0);
        }
    }

    // ------------------------------------------------------------------
    // Music and sounds: the chart editor's
    // ------------------------------------------------------------------

    fn update_music(&mut self, dt: f32, audio: &Audio) {
        if !self.theme_music {
            return;
        }
        self.music_t += dt;
        if self.music.is_none() && self.music_t >= 0.5 {
            let p = self.assets.music_path("chartEditorLoop");
            match Pcm::load_ogg(&p) {
                Ok(pcm) => {
                    let len = pcm.duration_ms();
                    let track = Track::new(pcm);
                    track.set_volume(0.0);
                    audio.play_looped(vec![track.clone()], 0.0, 0.0, len);
                    audio.set_pitch(1.0);
                    self.music = Some(track);
                }
                Err(e) => {
                    log::debug!("stage editor music: {e}");
                    self.theme_music = false;
                }
            }
        }
        if let Some(t) = &self.music {
            t.set_volume(((self.music_t - 0.5) / 3.0).clamp(0.0, 1.0));
        }
    }

    fn stop_music(&mut self, audio: &Audio) {
        if self.music.take().is_some() {
            audio.stop();
        }
    }

    /// Whether the chart editor's loop is playing (dev checks).
    pub fn music_playing(&self) -> bool {
        self.music.is_some()
    }

    fn play_sounds(&mut self, audio: &Audio) {
        for n in std::mem::take(&mut self.sounds) {
            if let Some(p) = self.sfx.get(n) {
                audio.play_sfx(p.clone(), 1.0);
            }
        }
    }

    // ------------------------------------------------------------------
    // Input
    // ------------------------------------------------------------------

    pub fn on_key(&mut self, code: KeyCode, pressed: bool, repeat: bool, text: Option<&str>) {
        if pressed {
            self.input.keys.push((code, repeat));
            if !self.input.held.contains(&code) {
                self.input.held.push(code);
            }
            if let Some(t) = text {
                self.input.text.push_str(t);
            }
        } else {
            self.input.held.retain(|k| *k != code);
            self.input.up.push(code);
        }
        self.update_mods();
    }

    fn update_mods(&mut self) {
        let held: Vec<KeyCode> = self.input.held.iter().copied().chain(self.input.keys.iter().map(|(k, _)| *k)).collect();
        self.input.mods = Mods {
            ctrl: held.iter().any(|k| matches!(k, KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::SuperLeft | KeyCode::SuperRight)),
            shift: held.iter().any(|k| matches!(k, KeyCode::ShiftLeft | KeyCode::ShiftRight)),
            alt: held.iter().any(|k| matches!(k, KeyCode::AltLeft | KeyCode::AltRight)),
        };
    }

    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.input.mouse = (x, y);
    }

    pub fn on_mouse_button(&mut self, button: usize, pressed: bool) {
        if button > 2 {
            return;
        }
        if pressed {
            self.input.pressed[button] = true;
            self.input.down[button] = true;
        } else {
            self.input.released[button] = true;
            self.input.down[button] = false;
        }
    }

    pub fn on_wheel(&mut self, notches: f32) {
        self.input.wheel += notches;
    }

    pub fn focus_lost(&mut self) {
        self.input.down = [false; 3];
        self.input.held.clear();
        self.input.mods = Mods::default();
        self.drag = None;
    }

    pub fn window_title(&self) -> String {
        match self.screen {
            Screen::Start => "RM Engine - Stage Editor".into(),
            Screen::Edit => format!("RM Engine - Stage Editor - {}{}", self.src.id, if self.dirty() { "*" } else { "" }),
        }
    }

    pub fn cursor_icon(&self) -> winit::window::CursorIcon {
        match self.drag {
            Some((Drag::Pan, ..)) => winit::window::CursorIcon::Grabbing,
            Some(_) => winit::window::CursorIcon::Move,
            None => winit::window::CursorIcon::Default,
        }
    }

    // ------------------------------------------------------------------
    // The frame
    // ------------------------------------------------------------------

    pub fn update(&mut self, dt: f32, gfx: &mut Gfx, audio: &Audio) -> Option<StageOutcome> {
        self.clock += dt;
        self.update_mods();
        self.update_music(dt, audio);
        // The chart editor clicks on every left press and release.
        if self.input.pressed[0] {
            self.sounds.push("ClickDown");
        }
        if self.input.released[0] {
            self.sounds.push("ClickUp");
        }
        if self.screen == Screen::Edit {
            let root = self.src.image_root.clone();
            let id = self.src.id.clone();
            let chars = self.chars.clone();
            self.pv.sync(gfx, &self.assets, root.as_deref(), &self.doc, &id, &chars);
            self.pv.update(dt);
            self.problems = self.all_problems();
        }
        let had_modal = self.modal.is_some();
        let used = panels::run(self, dt, audio);
        if had_modal && self.modal.is_none() {
            self.sounds.push(SOUND_EXIT);
        }
        let typing = self.ui.focus.is_some();
        if self.modal.is_none() && !typing {
            self.handle_keys(audio);
        }
        if self.screen == Screen::Edit && self.modal.is_none() {
            self.handle_preview_mouse(used);
        } else {
            self.drag = None;
        }
        if self.screen == Screen::Edit {
            self.clamp_sel();
            self.track_changes();
            self.autosave_t += dt;
            if self.autosave_t >= AUTOSAVE_EVERY {
                self.autosave_t = 0.0;
                self.write_autosave();
            }
        }
        for n in &mut self.notices {
            n.1 -= dt;
        }
        self.notices.retain(|n| n.1 > 0.0);
        self.play_sounds(audio);
        self.input.next_frame();
        self.outcome.take()
    }

    fn all_problems(&self) -> Vec<Problem> {
        let mut out = self.doc.problems();
        if let Some(e) = &self.pv.error {
            out.insert(0, Problem { severity: Severity::Error, anim: None, text: format!("The game couldn't read this stage: {e}") });
        }
        for (i, b) in self.pv.built.iter().enumerate() {
            if let (Err(e), Some(p)) = (b, self.doc.props.get(i)) {
                if !p.asset_path.trim().is_empty() {
                    let e = e.replace('\\', "/");
                    let why = if e.contains("os error 2") || e.to_lowercase().contains("not found") || e.contains("cannot find") { "the image file isn't there".to_owned() } else { e };
                    out.push(Problem { severity: Severity::Error, anim: Some(i), text: format!("\"{}\": couldn't load \"{}\" ({why}). The game skips it.", p.name, p.asset_path) });
                }
            }
        }
        for e in self.pv.char_errors.iter().flatten() {
            out.push(Problem { severity: Severity::Warning, anim: None, text: format!("{e} (only the preview; pick another character at the top).") });
        }
        out.sort_by(|a, b| b.severity.cmp(&a.severity));
        out
    }

    fn handle_keys(&mut self, audio: &Audio) {
        let i = &self.input;
        let ctrl = i.mods.ctrl;
        let shift = i.mods.shift;
        let alt = i.mods.alt;
        let once = |k| i.key_once(k);
        let pressed = |k: KeyCode| i.keys.iter().any(|(c, _)| *c == k);
        if once(KeyCode::F1) || (shift && once(KeyCode::Slash)) {
            self.show_modal(Modal::Help, 640.0, 560.0);
            return;
        }
        if self.screen == Screen::Start {
            if once(KeyCode::Escape) {
                self.run_pending(Pending::Quit, audio);
            } else if ctrl && once(KeyCode::KeyN) {
                self.run_pending(Pending::New, audio);
            } else if ctrl && once(KeyCode::KeyO) {
                self.show_open();
            }
            return;
        }
        if ctrl && once(KeyCode::KeyS) {
            if shift {
                self.open_save_dialog();
            } else {
                self.save();
            }
            return;
        }
        if ctrl && (pressed(KeyCode::KeyY) || (shift && pressed(KeyCode::KeyZ))) {
            self.redo();
            return;
        }
        if ctrl && pressed(KeyCode::KeyZ) {
            self.undo();
            return;
        }
        if ctrl && once(KeyCode::KeyD) {
            self.duplicate();
            return;
        }
        if ctrl && once(KeyCode::KeyN) {
            self.add_image_prop();
            return;
        }
        if ctrl && once(KeyCode::KeyO) {
            self.guarded(Pending::Start, audio);
            return;
        }
        if once(KeyCode::Escape) {
            if self.sel != Sel::None {
                self.select(Sel::None);
            } else {
                self.guarded(Pending::Start, audio);
            }
            return;
        }
        if once(KeyCode::Delete) {
            self.delete();
            return;
        }
        let step = if shift { 10.0 } else { 1.0 };
        let mut d = [0.0, 0.0];
        for (k, _) in self.input.keys.clone() {
            match k {
                KeyCode::ArrowLeft => d[0] -= step,
                KeyCode::ArrowRight => d[0] += step,
                KeyCode::ArrowUp => d[1] -= step,
                KeyCode::ArrowDown => d[1] += step,
                _ => {}
            }
        }
        if d != [0.0, 0.0] && !ctrl {
            self.nudge(d[0], d[1], alt);
        }
        let i = &self.input;
        let once = |k| i.key_once(k);
        if once(KeyCode::PageUp) {
            self.step_layer(1);
        } else if once(KeyCode::PageDown) {
            self.step_layer(-1);
        } else if once(KeyCode::KeyH) {
            self.show_chars = !self.show_chars;
            self.save_prefs();
        } else if once(KeyCode::KeyC) && !ctrl {
            self.show_camera = !self.show_camera;
            self.save_prefs();
        } else if once(KeyCode::KeyF) {
            self.pv.fit(&self.doc);
        } else if once(KeyCode::Digit1) || once(KeyCode::Digit2) || once(KeyCode::Digit3) {
            let n = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3].iter().position(|k| self.input.key_once(*k)).unwrap_or(0);
            // 1 opponent, 2 player, 3 girlfriend (as on screen, left to right).
            let slot = [1, 0, 2][n];
            let z = self.doc.camera_zoom;
            if !self.pv.game_view(slot, z) {
                self.notice(&format!("No {} to look at.", SLOT_NAMES[slot]), true);
            }
        } else if once(KeyCode::Equal) || once(KeyCode::NumpadAdd) {
            self.pv.zoom_at(1.2, [640.0, 360.0]);
        } else if once(KeyCode::Minus) || once(KeyCode::NumpadSubtract) {
            self.pv.zoom_at(1.0 / 1.2, [640.0, 360.0]);
        }
    }

    /// Mouse in the preview: pick and drag props, characters and camera points; pan; zoom.
    fn handle_preview_mouse(&mut self, over_ui: bool) {
        let m = [self.input.mouse.0, self.input.mouse.1];
        if let Some((what, start, v0, _)) = self.drag {
            let still = match what {
                Drag::Pan => self.input.down[1] || self.input.down[2],
                _ => self.input.down[0],
            };
            if !still {
                if self.drag.is_some_and(|d| d.3) && what != Drag::Pan {
                    self.sounds.push("stretchSNAP_UI");
                }
                self.drag = None;
                self.last_edit.1 = -10.0;
                return;
            }
            let z = self.pv.zoom.max(0.01) as f64;
            let dx = (m[0] - start[0]) as f64 / z;
            let dy = (m[1] - start[1]) as f64 / z;
            // Shift: move in steps of 10.
            let snap = |v: f64| if self.input.mods.shift { (v / 10.0).round() * 10.0 } else { v.round() };
            let n = [snap(v0[0] + dx), snap(v0[1] + dy)];
            match what {
                Drag::Pan => self.pv.center = [v0[0] as f32 - dx as f32, v0[1] as f32 - dy as f32],
                Drag::Prop(i) => {
                    if let Some(p) = self.doc.props.get_mut(i) {
                        if p.position != n {
                            p.position = n;
                            self.edit_kind = "drag".into();
                        }
                    }
                }
                Drag::Slot(i) | Drag::Camera(i) => {
                    if let Some(s) = self.doc.slots[i].as_mut() {
                        let t = if matches!(what, Drag::Camera(_)) { &mut s.camera_offsets } else { &mut s.position };
                        if *t != n {
                            *t = n;
                            self.edit_kind = "drag".into();
                        }
                    }
                }
            }
            return;
        }
        if over_ui {
            return;
        }
        if self.input.wheel != 0.0 {
            self.pv.zoom_at(1.15f32.powf(self.input.wheel), m);
            self.input.wheel = 0.0;
        }
        if self.input.pressed[1] || self.input.pressed[2] {
            self.drag = Some((Drag::Pan, m, [self.pv.center[0] as f64, self.pv.center[1] as f64], false));
            return;
        }
        if !self.input.pressed[0] {
            return;
        }
        // Camera points first (they're small), then whatever is in front.
        if self.show_camera && self.show_chars {
            for i in 0..3 {
                if let (Some(f), Some(s)) = (self.pv.focus(i), self.doc.slots[i].as_ref()) {
                    let p = self.pv.to_screen(f);
                    if (p[0] - m[0]).abs() < 14.0 && (p[1] - m[1]).abs() < 14.0 {
                        self.drag = Some((Drag::Camera(i), m, s.camera_offsets, false));
                        self.select(Sel::Slot(i));
                        return;
                    }
                }
            }
        }
        // Alt-click: pick what's behind the selection.
        let mut hit = self.pv.pick(m, self.show_chars);
        if self.input.mods.alt && hit == self.sel && hit != Sel::None {
            hit = Sel::None;
        }
        self.select(hit);
        match hit {
            Sel::Prop(i) => {
                if let Some(p) = self.doc.props.get(i) {
                    self.drag = Some((Drag::Prop(i), m, p.position, false));
                }
            }
            Sel::Slot(i) => {
                if let Some(s) = &self.doc.slots[i] {
                    self.drag = Some((Drag::Slot(i), m, s.position, false));
                }
            }
            Sel::None => self.drag = Some((Drag::Pan, m, [self.pv.center[0] as f64, self.pv.center[1] as f64], false)),
        }
    }

    // ------------------------------------------------------------------
    // Drawing
    // ------------------------------------------------------------------

    pub fn draw(&mut self, gfx: &mut Gfx) {
        gfx.begin([0.0, 0.0, 0.0, 1.0]);
        let tint = if self.dark { ui::argb(0xFF2A1B4A) } else { ui::argb(0xFF5E3BA8) };
        match self.bg {
            Some(bg) => {
                let (w, h) = gfx.texture_size(bg);
                let sc = 1280.0 * 1.1 / w;
                gfx.sprite(bg, (1280.0 - w * sc) / 2.0, (720.0 - h * sc) / 2.0, sc, tint);
            }
            None => gfx.rect(0.0, 0.0, 1280.0, 720.0, tint),
        }
        if self.screen == Screen::Edit {
            self.pv.draw(gfx, self.show_chars);
            // Outlines: the selection solid, the rest faint while hovering.
            let m = [self.input.mouse.0, self.input.mouse.1];
            let hover = if self.drag.is_none() { self.pv.pick(m, self.show_chars) } else { Sel::None };
            let rect = |s: Sel| match s {
                Sel::Prop(i) => self.pv.prop_rect(i),
                Sel::Slot(i) => self.pv.slot_rect(i),
                Sel::None => None,
            };
            if hover != self.sel {
                if let Some(r) = rect(hover) {
                    outline(gfx, r, [1.0, 1.0, 1.0, 0.35]);
                }
            }
            if let Some(r) = rect(self.sel) {
                outline(gfx, r, [0.3, 0.85, 1.0, 1.0]);
            }
            // The feet marks and camera points of the character spots.
            if self.show_chars {
                for i in 0..3 {
                    let Some(s) = &self.doc.slots[i] else { continue };
                    let f = self.pv.to_screen([s.position[0] as f32, s.position[1] as f32]);
                    let c = if self.sel == Sel::Slot(i) { [0.3, 0.85, 1.0, 0.9] } else { [1.0, 1.0, 1.0, 0.4] };
                    gfx.rect(f[0] - 40.0, f[1] - 1.0, 80.0, 2.0, c);
                    if self.show_camera {
                        if let Some(p) = self.pv.focus(i) {
                            let col = [[0.35, 0.75, 1.0, 1.0], [1.0, 0.45, 0.45, 1.0], [1.0, 0.8, 0.3, 1.0]][i];
                            marker(gfx, self.pv.to_screen(p), col);
                        }
                    }
                }
            }
        }
        let font = self.ui_font.as_deref().or(self.title_font.as_deref());
        let title = self.title_font.as_deref().or(font);
        ui::draw_cmds(gfx, font, &self.cmds, &mut |gfx, id, r| {
            if id == panels::CUSTOM_TITLE {
                if let Some(f) = title {
                    f.draw(gfx, "STAGE EDITOR", r[0], r[1], 34.0, [1.0, 1.0, 1.0, 1.0]);
                }
            }
        });
    }
}

fn marker(gfx: &mut Gfx, p: [f32; 2], c: [f32; 4]) {
    let shadow = [0.0, 0.0, 0.0, 0.6];
    for (o, col) in [(1.0, shadow), (0.0, c)] {
        gfx.rect(p[0] - 12.0 + o, p[1] - 1.0 + o, 24.0, 2.0, col);
        gfx.rect(p[0] - 1.0 + o, p[1] - 12.0 + o, 2.0, 24.0, col);
        outline(gfx, [p[0] - 7.0 + o, p[1] - 7.0 + o, 14.0, 14.0], col);
    }
}

fn outline(gfx: &mut Gfx, r: [f32; 4], c: [f32; 4]) {
    gfx.rect(r[0], r[1], r[2], 1.5, c);
    gfx.rect(r[0], r[1] + r[3] - 1.5, r[2], 1.5, c);
    gfx.rect(r[0], r[1], 1.5, r[3], c);
    gfx.rect(r[0] + r[2] - 1.5, r[1], 1.5, r[3], c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_keep_case() {
        assert_eq!(clean_id(" my Stage!! "), "my-Stage");
        assert_eq!(clean_id("mainStage"), "mainStage");
    }
}
