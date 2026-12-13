//! The character editor: a friendlier take on Psych Engine's, writing V-Slice
//! character files (`data/characters/<id>.json`).
//!
//! The document ([`CharDoc`]) lives in `funkin_core::chardoc` and round-trips
//! whatever it doesn't know. This is the frontend: a start screen (recent
//! characters, open, new, Psych import, recovery), the live preview on the
//! main stage ([`preview`]), the panels ([`panels`], built with the chart
//! editor's HaxeUI stand-in), undo/redo, autosave, saving into a mod and
//! testing the character in a song.

pub(crate) mod panels;
pub mod preview;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use funkin_core::chardoc::{AnimDoc, CharDoc, Problem, Severity};
use funkin_core::song::SongRegistry;
use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::audio::{Audio, Pcm, Track};
use crate::chart_editor::ui::{self, Cmd, Input, Mods, UiState, Window};
use crate::gfx::ttf::TtfFont;
use crate::gfx::{Gfx, TexId};
use preview::{Preview, Role};

/// Seconds between autosaves while there are unsaved changes.
const AUTOSAVE_EVERY: f32 = 20.0;
/// Edits of one kind closer together than this undo as one.
const UNDO_MERGE_SECS: f32 = 1.0;
const MAX_UNDO: usize = 200;
const MAX_RECENT: usize = 12;
/// How long a notice stays up.
const NOTICE_SECS: f32 = 4.0;

/// What the app should do after an editor frame.
pub enum CharOutcome {
    /// Leave for the main menu.
    Quit,
    /// Play a song with the character in it.
    Test(Box<CharTest>),
}

pub struct CharTest {
    pub request: funkin_core::state::PlayRequest,
    pub playtest: crate::play::Playtest,
    pub botplay: bool,
    /// The mod folders to layer over the game during the test (the
    /// character's own folder and the edited file on top of the user's mods).
    pub layers: Vec<PathBuf>,
}

/// Where the document came from and where Save writes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Source {
    /// The file Save writes; `None` asks where (a new character, an import,
    /// or a base-game file, which is never overwritten).
    pub path: Option<PathBuf>,
    /// The character id (the file name).
    pub id: String,
    /// A folder searched for images before the game's (a mod's or a Psych mod's).
    pub image_root: Option<PathBuf>,
    /// "Base game", "Mod: X", "Psych import", "New".
    pub origin: String,
}

/// A character that can be opened.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Entry {
    pub file: PathBuf,
    pub source: Source,
    pub name: String,
}

/// A recently edited character.
#[derive(Debug, Clone)]
pub(crate) struct Recent {
    pub file: PathBuf,
    pub id: String,
    pub name: String,
    pub image_root: Option<PathBuf>,
    pub origin: String,
    pub writable: bool,
    pub time: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    Start,
    Edit,
}

/// What waits on the unsaved-changes prompt.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pending {
    Quit,
    Start,
    Open(Box<Entry>),
    New,
}

/// The save dialog's choices.
#[derive(Debug, Clone)]
pub(crate) struct SaveForm {
    /// The mods Save can write into.
    pub targets: Vec<PathBuf>,
    pub id: String,
    /// Index into [`save_targets`]; past the end: a new mod.
    pub target: usize,
    pub new_mod: String,
    pub copy_images: bool,
    /// A folder picked with the system dialog.
    pub custom: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub(crate) struct TestForm {
    pub songs: Vec<String>,
    pub song: usize,
    pub difficulty: usize,
    pub role: Role,
    pub botplay: bool,
}

pub(crate) const DIFFICULTIES: [&str; 3] = ["easy", "normal", "hard"];

pub(crate) enum Modal {
    Open { filter: String, entries: Vec<Entry> },
    Save(SaveForm),
    Unsaved(Pending),
    Test(TestForm),
    Help,
    NewChar { id: String, name: String },
}

pub(crate) struct ModalWin {
    pub kind: Modal,
    pub win: Window,
}

pub struct CharacterEditor {
    pub(crate) assets: Assets,
    pub(crate) input: Input,
    pub(crate) ui: UiState,
    pub(crate) pick: Option<(String, usize)>,
    pub(crate) cmds: Vec<Cmd>,
    pub(crate) ui_font: Option<Rc<TtfFont>>,
    pub(crate) title_font: Option<Rc<TtfFont>>,
    pub(crate) bg: Option<TexId>,
    pub(crate) screen: Screen,
    pub(crate) modal: Option<ModalWin>,
    pub(crate) wins: [Window; 3],

    // The document.
    pub(crate) doc: CharDoc,
    committed: CharDoc,
    pub(crate) saved: CharDoc,
    undo: Vec<CharDoc>,
    redo: Vec<CharDoc>,
    /// The last change's kind and when it happened (for merging undo steps).
    last_edit: (String, f32),
    /// What the code changing `doc` this frame calls the change.
    pub(crate) edit_kind: String,
    pub(crate) src: Source,
    pub(crate) sel: usize,
    pub(crate) list_scroll: f32,

    // The preview.
    pub(crate) pv: Preview,
    pub(crate) role: Role,
    pub(crate) ghost: bool,
    pub(crate) show_camera: bool,
    pub(crate) dark: bool,
    pub(crate) show_problems: bool,
    /// A drag in the preview: what, the mouse at its start, the values then.
    drag: Option<(Drag, [f32; 2], [f64; 2])>,

    pub(crate) recent: Vec<Recent>,
    pub(crate) notices: Vec<(String, f32, bool)>,
    autosave_t: f32,
    autosaved: Option<CharDoc>,
    pub(crate) recovery: Option<(Entry, CharDoc, i64)>,
    pub(crate) clock: f32,
    pub(crate) outcome: Option<CharOutcome>,
    pub(crate) problems: Vec<Problem>,
    /// Health icon ids there are images for (read when first needed).
    pub(crate) icons_cache: Option<Vec<String>>,

    // Music (the chart editor's loop).
    theme_music: bool,
    music: Option<Arc<Track>>,
    music_t: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drag {
    Offsets,
    Camera,
    DeathCamera,
    Pan,
}

fn prefs_path() -> PathBuf {
    crate::settings::data_dir().join("character_editor.json")
}

/// `backups/characters`: the autosave.
fn autosave_path() -> PathBuf {
    crate::settings::data_dir().join("backups").join("characters").join("autosave.json")
}

fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// "just now", "5 min ago", "3 h ago", "2 days ago".
pub(crate) fn ago(t: i64) -> String {
    let d = (now_secs() - t).max(0);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86399 => format!("{} h ago", d / 3600),
        _ => format!("{} days ago", d / 86400),
    }
}

/// An id the game can use as a file name: lower case, no spaces or odd characters.
pub(crate) fn clean_id(s: &str) -> String {
    let s: String = s.trim().to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let s = s.trim_matches('-').to_owned();
    let mut out = String::new();
    for c in s.chars() {
        if !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    out
}

/// Every character that can be opened: the base game's, then each mod's.
pub(crate) fn list_entries(assets: &Assets) -> Vec<Entry> {
    let mut out = vec![];
    let dir = assets.root.join("data").join("characters");
    let mut base: Vec<Entry> = funkin_core::vfs::read_dir(&dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !e.is_dir && e.name.to_lowercase().ends_with(".json"))
        .filter_map(|e| {
            let p = dir.join(&e.name);
            // Files a mod puts there are listed under the mod.
            if funkin_core::vfs::from_mod(&p).is_some() && !funkin_core::vfs::exists(&p.with_extension("json")) {
                return None;
            }
            let id = e.name[..e.name.len() - 5].to_owned();
            let name = read_name(&p).unwrap_or_else(|| id.clone());
            Some(Entry { file: p, name, source: Source { path: None, id, image_root: None, origin: "Base game".into() } })
        })
        .collect();
    base.sort_by(|a, b| a.source.id.cmp(&b.source.id));
    out.extend(base);
    let mods = crate::menus::mods::mods_dir();
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&mods).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for m in dirs {
        let folder = m.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let cdir = m.join("data").join("characters");
        let mut files: Vec<PathBuf> = std::fs::read_dir(&cdir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json"))).collect();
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

/// The mod folders Save can write into (RM Engine mods in the mods folder).
pub(crate) fn save_targets() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(crate::menus::mods::mods_dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| crate::rm_mod::is_rm_mod(p))
        .collect();
    dirs.sort();
    dirs
}

pub(crate) fn folder_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

impl CharacterEditor {
    /// `open`: a character id to open straight away (dev hooks), else the start screen.
    pub fn new(gfx: &mut Gfx, assets: &Assets, open: Option<&str>) -> Self {
        let chart_prefs: serde_json::Value = std::fs::read_to_string(crate::settings::data_dir().join("chart_editor.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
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
            wins: [Window::new(6.0, 44.0, 318.0, 670.0), Window::new(956.0, 44.0, 318.0, 292.0), Window::new(956.0, 342.0, 318.0, 372.0)],
            doc: CharDoc::default(),
            committed: CharDoc::default(),
            saved: CharDoc::default(),
            undo: vec![],
            redo: vec![],
            last_edit: (String::new(), -10.0),
            edit_kind: String::new(),
            src: Source { path: None, id: "new-character".into(), image_root: None, origin: "New".into() },
            sel: 0,
            list_scroll: 0.0,
            pv: Preview::new(gfx, assets),
            role: Role::Opponent,
            ghost: true,
            show_camera: true,
            dark: chart_prefs.get("theme").and_then(|t| t.as_str()) != Some("light"),
            show_problems: true,
            drag: None,
            recent: vec![],
            notices: vec![],
            autosave_t: 0.0,
            autosaved: None,
            recovery: None,
            clock: 0.0,
            outcome: None,
            problems: vec![],
            icons_cache: None,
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
                ed.notice(&format!("No character \"{id}\"."), true);
            }
        }
        ed
    }

    fn load_prefs(&mut self) {
        let v: serde_json::Value = std::fs::read_to_string(prefs_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        self.role = Role::from_key(v.get("previewRole").and_then(|x| x.as_str()).unwrap_or(""));
        self.ghost = v.get("ghost").and_then(|x| x.as_bool()).unwrap_or(true);
        self.show_camera = v.get("showCamera").and_then(|x| x.as_bool()).unwrap_or(true);
        self.recent = v
            .get("recent")
            .and_then(|r| r.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|r| {
                        Some(Recent {
                            file: PathBuf::from(r.get("file")?.as_str()?),
                            id: r.get("id")?.as_str()?.to_owned(),
                            name: r.get("name").and_then(|x| x.as_str()).unwrap_or("").to_owned(),
                            image_root: r.get("imageRoot").and_then(|x| x.as_str()).map(PathBuf::from),
                            origin: r.get("origin").and_then(|x| x.as_str()).unwrap_or("").to_owned(),
                            writable: r.get("writable").and_then(|x| x.as_bool()).unwrap_or(false),
                            time: r.get("time").and_then(|x| x.as_i64()).unwrap_or(0),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.recent.sort_by(|a, b| b.time.cmp(&a.time));
    }

    pub(crate) fn save_prefs(&self) {
        let v = serde_json::json!({
            "previewRole": self.role.key(),
            "ghost": self.ghost,
            "showCamera": self.show_camera,
            "recent": self.recent.iter().map(|r| serde_json::json!({
                "file": r.file.display().to_string(),
                "id": r.id,
                "name": r.name,
                "imageRoot": r.image_root.as_ref().map(|p| p.display().to_string()),
                "origin": r.origin,
                "writable": r.writable,
                "time": r.time,
            })).collect::<Vec<_>>(),
        });
        let _ = std::fs::create_dir_all(crate::settings::data_dir());
        if let Err(e) = std::fs::write(prefs_path(), serde_json::to_string_pretty(&v).unwrap_or_default()) {
            log::warn!("character editor prefs: {e}");
        }
    }

    fn remember(&mut self) {
        let Some(file) = self.src.path.clone().or_else(|| {
            // A base-game character: reopened from the game's files.
            (self.src.origin == "Base game").then(|| self.assets.root.join("data").join("characters").join(format!("{}.json", self.src.id)))
        }) else {
            return;
        };
        self.recent.retain(|r| r.file != file);
        self.recent.insert(
            0,
            Recent {
                file,
                id: self.src.id.clone(),
                name: self.doc.name.clone(),
                image_root: self.src.image_root.clone(),
                origin: self.src.origin.clone(),
                writable: self.src.path.is_some(),
                time: now_secs(),
            },
        );
        self.recent.truncate(MAX_RECENT);
        self.save_prefs();
    }

    pub(crate) fn recent_entry(r: &Recent) -> Entry {
        Entry {
            file: r.file.clone(),
            name: r.name.clone(),
            source: Source { path: r.writable.then(|| r.file.clone()), id: r.id.clone(), image_root: r.image_root.clone(), origin: r.origin.clone() },
        }
    }

    // ------------------------------------------------------------------
    // Opening and saving
    // ------------------------------------------------------------------

    pub(crate) fn dirty(&self) -> bool {
        self.screen == Screen::Edit && self.doc != self.saved
    }

    /// Start editing `doc` from `src`; `saved`: the doc as it is on disk.
    fn start_editing(&mut self, doc: CharDoc, src: Source, saved: CharDoc) {
        self.doc = doc;
        self.committed = self.doc.clone();
        self.saved = saved;
        self.undo.clear();
        self.redo.clear();
        self.src = src;
        self.sel = self.doc.animations.iter().position(|a| Some(a.name.as_str()) == self.doc.idle_name()).unwrap_or(0);
        self.list_scroll = 0.0;
        self.screen = Screen::Edit;
        self.modal = None;
        self.ui.focus = None;
        self.pv.invalidate();
        self.icons_cache = None;
        self.pv.refit = true;
        self.pv.anim = self.doc.animations.get(self.sel).map(|a| a.name.clone()).unwrap_or_default();
        self.pv.paused = false;
        self.autosaved = None;
        self.autosave_t = 0.0;
        for w in &mut self.wins {
            w.scroll = 0.0;
        }
    }

    pub(crate) fn open_entry(&mut self, e: &Entry) {
        match funkin_core::vfs::read_to_string(&e.file).map_err(|err| err.to_string()).and_then(|t| CharDoc::parse(&t)) {
            Ok(doc) => {
                self.start_editing(doc.clone(), e.source.clone(), doc);
                self.remember();
                self.notice(&format!("Opened {} ({}).", self.display_name(), e.source.origin), false);
            }
            Err(err) => self.notice(&format!("Couldn't open {}: {err}", e.file.display()), true),
        }
    }

    pub(crate) fn new_character(&mut self, id: &str, name: &str) {
        let id = clean_id(id);
        let id = if id.is_empty() { "new-character".to_owned() } else { id };
        let doc = CharDoc::starter(if name.trim().is_empty() { &id } else { name.trim() });
        let blank = CharDoc::default();
        self.start_editing(doc, Source { path: None, id, image_root: None, origin: "New".into() }, blank);
        self.notice("New character: pick its image (Image field on the left), then a prefix for each animation.", false);
    }

    /// Import a Psych Engine character file.
    pub(crate) fn import_psych(&mut self, path: &Path) {
        match crate::psych::character::import_file(path, &self.assets.root).and_then(|(v, root)| CharDoc::from_value(&v).map(|d| (d, root))) {
            Ok((doc, root)) => {
                let id = clean_id(&path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
                self.start_editing(doc, Source { path: None, id, image_root: Some(root), origin: "Psych import".into() }, CharDoc::default());
                self.notice("Imported from Psych Engine. Check the offsets, then Save into a mod.", false);
            }
            Err(e) => self.notice(&format!("Couldn't import {}: {e}", path.display()), true),
        }
    }

    /// A file dropped on the window: a V-Slice or Psych character.
    pub fn on_file_drop(&mut self, path: PathBuf) {
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
            self.notice("Drop a character .json file here to open it.", true);
            return;
        }
        let psych = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok()).is_some_and(|v| v.get("image").is_some() && v.get("assetPath").is_none());
        if self.dirty() {
            self.notice("Save or undo your changes first, then drop the file again.", true);
            return;
        }
        if psych {
            self.import_psych(&path);
        } else {
            let id = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            // `<mod>/data/characters/<id>.json`: images are in `<mod>`.
            let root = path.parent().and_then(|p| p.parent()).and_then(|p| p.parent()).map(Path::to_owned);
            let e = Entry { file: path.clone(), name: id.clone(), source: Source { path: Some(path.clone()), id, image_root: root, origin: "File".into() } };
            self.open_entry(&e);
        }
    }

    pub(crate) fn display_name(&self) -> String {
        if self.doc.name.is_empty() {
            self.src.id.clone()
        } else {
            self.doc.name.clone()
        }
    }

    /// Ctrl+S: write where it came from, or ask where.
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
        let targets = save_targets();
        let target = self.src.path.as_ref().and_then(|p| targets.iter().position(|t| p.starts_with(t))).or_else(|| self.src.image_root.as_ref().and_then(|r| targets.iter().position(|t| t == r))).unwrap_or(if targets.is_empty() { usize::MAX } else { 0 });
        let form = SaveForm { targets: targets.clone(), id: self.src.id.clone(), target: target.min(targets.len()), new_mod: "My Characters".into(), copy_images: true, custom: None };
        self.show_modal(Modal::Save(form), 520.0, 420.0);
    }

    /// The folder (a mod's root) the save dialog points at.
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
            self.notice("Give the character an id (its file name) first.", true);
            return;
        }
        let Some(root) = Self::save_root(form) else {
            self.notice("Pick a mod to save into, or name a new one.", true);
            return;
        };
        if form.custom.is_none() && !root.join("_polymod_meta.json").is_file() {
            // A new mod folder.
            let title = folder_name(&root);
            let mut meta = serde_json::json!({
                "title": title,
                "description": "Characters made with the RM Engine character editor.",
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
        let file = root.join("data").join("characters").join(format!("{id}.json"));
        if file.is_file() && self.src.path.as_deref() != Some(file.as_path()) {
            log::info!("character editor: replacing {}", file.display());
        }
        let old_root = self.src.image_root.clone();
        self.src.id = id;
        if form.copy_images {
            self.copy_images(old_root.as_deref(), &root);
        }
        self.write_to(&file, Some(&root), true);
        self.modal = None;
    }

    /// Copy the character's images (and icon) into `dest` when they come
    /// from another folder (a Psych mod, another mod) and `dest` lacks them.
    fn copy_images(&mut self, from: Option<&Path>, dest: &Path) {
        let Some(from) = from.filter(|f| *f != dest) else { return };
        let mut specs = vec![self.doc.asset_path.clone()];
        specs.extend(self.doc.animations.iter().filter(|a| !a.asset_path.is_empty()).map(|a| a.asset_path.clone()));
        specs.sort();
        specs.dedup();
        let local = Assets::new(from);
        let target = Assets::new(dest);
        let mut copied = 0;
        let mut copy = |src: &Path, dst: &Path| -> std::io::Result<()> {
            if dst.exists() || !src.exists() {
                return Ok(());
            }
            if src.is_dir() {
                std::fs::create_dir_all(dst)?;
                for e in std::fs::read_dir(src)?.flatten() {
                    if e.path().is_file() {
                        std::fs::copy(e.path(), dst.join(e.file_name()))?;
                        copied += 1;
                    }
                }
                return Ok(());
            }
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p)?;
            }
            std::fs::copy(src, dst)?;
            copied += 1;
            Ok(())
        };
        let mut errs = vec![];
        for spec in specs.iter().filter(|s| !s.is_empty()) {
            let exts: &[&str] = if self.doc.is_animate() { &[""] } else { &["png", "xml", "txt"] };
            for ext in exts {
                let src = local.level_image(spec, None, ext);
                let key = spec.split_once(':').map(|(_, k)| k).unwrap_or(spec);
                let dst = target.level_image(&format!("default:{key}"), None, ext);
                if let Err(e) = copy(&src, &dst) {
                    errs.push(e.to_string());
                }
            }
        }
        // The health icon: `icons/icon-<id>.png` (or Psych's `icons/<id>.png`).
        let icon = self.doc.health_icon.as_ref().map(|h| h.id.clone()).filter(|i| !i.is_empty()).unwrap_or_else(|| self.src.id.clone());
        let dst = dest.join("images").join("icons").join(format!("icon-{icon}.png"));
        for src in [from.join("images").join("icons").join(format!("icon-{icon}.png")), from.join("images").join("icons").join(format!("{icon}.png"))] {
            if src.is_file() {
                if let Err(e) = copy(&src, &dst) {
                    errs.push(e.to_string());
                }
                break;
            }
        }
        if !errs.is_empty() {
            self.notice(&format!("Some images couldn't be copied: {}", errs[0]), true);
        } else if copied > 0 {
            self.notice(&format!("Copied {copied} image file{} into the mod.", if copied == 1 { "" } else { "s" }), false);
        }
    }

    fn write_to(&mut self, file: &Path, root: Option<&Path>, moved: bool) {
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
                self.remember();
                self.pv.invalidate();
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
        let Some(doc) = v.get("doc").and_then(|d| CharDoc::from_value(d).ok()) else { return };
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
        let path = s("path").map(PathBuf::from);
        let source = Source { path: path.clone(), id: s("id").unwrap_or_else(|| "recovered".into()), image_root: s("imageRoot").map(PathBuf::from), origin: s("origin").unwrap_or_else(|| "Recovered".into()) };
        let e = Entry { file: path.unwrap_or_default(), name: doc.name.clone(), source };
        self.recovery = Some((e, doc, v.get("time").and_then(|t| t.as_i64()).unwrap_or(0)));
    }

    pub(crate) fn recover(&mut self) {
        let Some((e, doc, _)) = self.recovery.take() else { return };
        // What's on disk (if anything) counts as saved, so the recovered edits show as unsaved.
        let saved = e.source.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| CharDoc::parse(&t).ok()).unwrap_or_default();
        self.start_editing(doc, e.source, saved);
        self.notice("Recovered your unsaved work. Save it to keep it.", false);
    }

    pub(crate) fn discard_recovery(&mut self) {
        self.recovery = None;
        let _ = std::fs::remove_file(autosave_path());
    }

    fn write_autosave(&mut self) {
        if !self.dirty() {
            return;
        }
        if self.autosaved.as_ref() == Some(&self.doc) {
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
            Err(e) => log::warn!("character editor autosave: {e}"),
        }
    }

    /// The window is closing: keep unsaved work for next time.
    pub fn on_window_close(&mut self) {
        self.write_autosave();
        self.save_prefs();
    }

    // ------------------------------------------------------------------
    // Undo
    // ------------------------------------------------------------------

    /// After each frame: record a change of `doc` as an undo step.
    fn track_changes(&mut self) {
        if self.doc == self.committed {
            self.edit_kind.clear();
            return;
        }
        let kind = if self.edit_kind.is_empty() { "edit".to_owned() } else { std::mem::take(&mut self.edit_kind) };
        let merging = self.drag.is_some() || (kind == self.last_edit.0 && self.clock - self.last_edit.1 < UNDO_MERGE_SECS && kind != "edit");
        if !merging {
            self.undo.push(self.committed.clone());
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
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
        self.sel = self.sel.min(self.doc.animations.len().saturating_sub(1));
    }

    // ------------------------------------------------------------------
    // Animations
    // ------------------------------------------------------------------

    pub(crate) fn select(&mut self, i: usize) {
        if i < self.doc.animations.len() {
            self.sel = i;
            let n = self.doc.animations[i].name.clone();
            self.pv.play(&n);
            self.ui.focus = None;
        }
    }

    pub(crate) fn add_anim(&mut self, name: &str, prefix: &str) {
        let name = self.doc.free_anim_name(name);
        let at = (self.sel + 1).min(self.doc.animations.len());
        self.doc.animations.insert(at, AnimDoc::new(&name, prefix));
        self.edit_kind = "add".into();
        self.select(at);
    }

    pub(crate) fn duplicate_anim(&mut self) {
        let Some(a) = self.doc.animations.get(self.sel).cloned() else { return };
        let mut b = a.clone();
        b.name = self.doc.free_anim_name(&format!("{}-copy", a.name));
        self.doc.animations.insert(self.sel + 1, b);
        self.edit_kind = "add".into();
        self.select(self.sel + 1);
    }

    pub(crate) fn delete_anim(&mut self) {
        if self.sel < self.doc.animations.len() {
            let gone = self.doc.animations.remove(self.sel).name;
            self.sel = self.sel.min(self.doc.animations.len().saturating_sub(1));
            self.edit_kind = "delete".into();
            self.notice(&format!("Deleted \"{gone}\" (Ctrl+Z brings it back)."), false);
            if let Some(a) = self.doc.animations.get(self.sel) {
                let n = a.name.clone();
                self.pv.play(&n);
            }
        }
    }

    pub(crate) fn move_anim(&mut self, d: i32) {
        let j = self.sel as i32 + d;
        if j < 0 || j as usize >= self.doc.animations.len() {
            return;
        }
        self.doc.animations.swap(self.sel, j as usize);
        self.sel = j as usize;
        self.edit_kind = "move".into();
    }

    /// Add whichever of the usual animations are missing (no prefixes yet).
    pub(crate) fn add_missing_standard(&mut self) {
        let dancer = self.doc.anim("danceLeft").is_some() || self.doc.anim("danceRight").is_some();
        let mut want: Vec<&str> = if dancer { vec!["danceLeft", "danceRight"] } else { vec!["idle"] };
        want.extend(funkin_core::chardoc::SING_ANIMS);
        let mut added = 0;
        for n in want {
            if self.doc.anim(n).is_none() {
                self.doc.animations.push(AnimDoc::new(n, &self.guess_prefix(n)));
                added += 1;
            }
        }
        self.edit_kind = "add".into();
        self.notice(&if added == 0 { "All the usual animations are already there.".to_owned() } else { format!("Added {added} animation{}; pick their prefixes.", if added == 1 { "" } else { "s" }) }, false);
    }

    /// A likely prefix for animation `name` from the image's prefixes.
    pub(crate) fn guess_prefix(&self, name: &str) -> String {
        let list = self.pv.prefixes.get("").cloned().unwrap_or_default();
        let word = name.trim_start_matches("sing").to_lowercase();
        let (word, miss) = match word.strip_suffix("miss") {
            Some(w) => (w.to_owned(), true),
            None => (word, false),
        };
        let word = if word == "idle" || word.starts_with("dance") { "idle".to_owned() } else { word };
        list.iter()
            .find(|p| {
                let l = p.prefix.to_lowercase();
                l.contains(&word) && (l.contains("miss") == miss)
            })
            .map(|p| p.prefix.clone())
            .unwrap_or_default()
    }

    pub(crate) fn nudge_offsets(&mut self, dx: f64, dy: f64) {
        if let Some(a) = self.doc.animations.get_mut(self.sel) {
            a.offsets[0] += dx;
            a.offsets[1] += dy;
            self.edit_kind = "nudge".into();
        }
    }

    // ------------------------------------------------------------------
    // Testing in a song
    // ------------------------------------------------------------------

    pub(crate) fn open_test_dialog(&mut self, registry: &SongRegistry) {
        let mut songs = registry.list_song_ids();
        songs.sort();
        if songs.is_empty() {
            self.notice("No songs to test with.", true);
            return;
        }
        let song = songs.iter().position(|s| s == "bopeebo").or_else(|| songs.iter().position(|s| s == "tutorial")).unwrap_or(0);
        let form = TestForm { songs, song, difficulty: 1, role: self.role, botplay: true };
        self.show_modal(Modal::Test(form), 460.0, 330.0);
    }

    pub(crate) fn start_test(&mut self, form: &TestForm, registry: &SongRegistry, audio: &Audio) {
        let errors: Vec<&Problem> = self.problems.iter().filter(|p| p.severity == Severity::Error).collect();
        if let Some(p) = errors.first() {
            self.notice(&format!("Fix this first: {}", p.text), true);
            return;
        }
        let song_id = form.songs[form.song].clone();
        let mut song = match registry.load_song(&song_id) {
            Ok(s) => s,
            Err(e) => {
                self.notice(&format!("Couldn't load {song_id}: {e}"), true);
                return;
            }
        };
        let diff = DIFFICULTIES[form.difficulty].to_owned();
        let has = |v: &funkin_core::song::SongVariation| v.metadata.play_data.difficulties.iter().any(|d| *d == diff);
        let variation = if song.variations.get("default").is_some_and(has) { Some("default".to_owned()) } else { song.variations.iter().find(|(_, v)| has(v)).map(|(k, _)| k.clone()) };
        let Some(variation) = variation else {
            self.notice(&format!("{song_id} has no {diff} chart."), true);
            return;
        };
        let meta = song.variations[&variation].metadata.clone();
        // Audio by the song's own characters (vocals are named after them).
        let inst = Pcm::load_ogg(&registry.inst_path(&song_id, &meta.play_data.characters.instrumental)).ok();
        let load = |ps: Vec<PathBuf>| ps.iter().filter_map(|p| Pcm::load_ogg(p).ok()).collect::<Vec<_>>();
        let mut player_voices = load(registry.player_voices(&song_id, &meta));
        let opponent_voices = load(registry.opponent_voices(&song_id, &meta));
        if player_voices.is_empty() && opponent_voices.is_empty() {
            player_voices = load(registry.voice_list(&song_id, &meta).into_iter().filter(|p| funkin_core::vfs::is_file(p)).collect());
        }
        // The character, written where the test layer finds it.
        let test_dir = crate::settings::data_dir().join("character-editor-test");
        let _ = std::fs::remove_dir_all(&test_dir);
        let id = clean_id(&self.src.id);
        let id = if id.is_empty() { "character-editor-test".to_owned() } else { id };
        let file = test_dir.join("data").join("characters").join(format!("{id}.json"));
        if let Err(e) = file.parent().map(std::fs::create_dir_all).unwrap_or(Ok(())).and_then(|_| std::fs::write(&file, self.doc.to_pretty())) {
            self.notice(&format!("Couldn't write the test character: {e}"), true);
            return;
        }
        for v in song.variations.values_mut() {
            let c = &mut v.metadata.play_data.characters;
            match form.role {
                Role::Player => c.player = id.clone(),
                Role::Opponent => c.opponent = id.clone(),
                Role::Girlfriend => c.girlfriend = id.clone(),
            }
        }
        let mut layers = funkin_core::vfs::mods();
        if let Some(r) = &self.src.image_root {
            layers.retain(|m| m != r);
            layers.push(r.clone());
        }
        layers.push(test_dir);
        self.write_autosave();
        self.stop_music(audio);
        self.modal = None;
        self.outcome = Some(CharOutcome::Test(Box::new(CharTest {
            request: funkin_core::state::PlayRequest { song_id, difficulty: diff, variation, playlist: vec![], is_story: false, level_id: None, instrumental: None },
            playtest: crate::play::Playtest { song, inst, player_voices, opponent_voices, minimal: false, song_scripts: false, volumes: None },
            botplay: form.botplay,
            layers,
        })));
    }

    /// The test song didn't start (the log says why).
    pub fn test_failed(&mut self) {
        self.notice("The song couldn't start with this character; see the log (RUST_LOG=warn).", true);
    }

    /// Back from a test.
    pub fn resume(&mut self) {
        self.input = Input::default();
        self.music = None;
        self.music_t = 0.0;
        self.pv.invalidate();
    }

    // ------------------------------------------------------------------
    // Leaving
    // ------------------------------------------------------------------

    /// Do `p`, asking first when there are unsaved changes.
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
                self.outcome = Some(CharOutcome::Quit);
            }
            Pending::Start => {
                self.screen = Screen::Start;
                self.load_recovery();
            }
            Pending::Open(e) => self.open_entry(&e),
            Pending::New => self.show_modal(Modal::NewChar { id: "my-character".into(), name: "My Character".into() }, 440.0, 240.0),
        }
    }

    /// "Don't save": drop the changes (and their autosave).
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
        self.modal = Some(ModalWin { kind, win });
    }

    pub(crate) fn notice(&mut self, text: &str, error: bool) {
        if error {
            log::warn!("character editor: {text}");
        }
        self.notices.push((text.to_owned(), NOTICE_SECS + text.len() as f32 / 40.0, error));
        if self.notices.len() > 4 {
            self.notices.remove(0);
        }
    }

    // ------------------------------------------------------------------
    // Music: the chart editor's loop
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
                    log::debug!("character editor music: {e}");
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
        // Held now, or pressed this frame (a quick tap still counts).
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
            Screen::Start => "RM Engine - Character Editor".into(),
            Screen::Edit => format!("RM Engine - Character Editor - {}{}", self.src.id, if self.dirty() { "*" } else { "" }),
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

    pub fn update(&mut self, dt: f32, gfx: &mut Gfx, registry: &SongRegistry, audio: &Audio) -> Option<CharOutcome> {
        self.clock += dt;
        self.update_mods();
        self.update_music(dt, audio);
        if self.screen == Screen::Edit {
            let root = self.src.image_root.clone();
            let id = self.src.id.clone();
            self.pv.sync(gfx, &self.assets, &self.doc, root.as_deref(), &id, self.role);
            self.pv.update(dt);
            self.problems = self.all_problems();
        }
        let (used, _clicked) = panels::run(self, dt, registry, audio);
        let typing = self.ui.focus.is_some();
        if self.modal.is_none() && !typing {
            self.handle_keys(registry, audio);
        }
        if self.screen == Screen::Edit && self.modal.is_none() {
            self.handle_preview_mouse(used);
        } else {
            self.drag = None;
        }
        if self.screen == Screen::Edit {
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
        self.input.next_frame();
        self.outcome.take()
    }

    /// Document problems plus what only the loaded image can tell.
    fn all_problems(&self) -> Vec<Problem> {
        let mut out = self.doc.problems();
        if let Some(e) = &self.pv.error {
            if !self.doc.asset_path.trim().is_empty() {
                out.insert(0, Problem { severity: Severity::Error, anim: None, text: e.clone() });
            }
        }
        if let Some(a) = &self.pv.actor {
            for (i, an) in self.doc.animations.iter().enumerate() {
                if !an.name.is_empty() && !an.prefix.is_empty() && !a.has_anim(&an.name) {
                    let what = if self.doc.is_animate() { "label or symbol" } else { "prefix" };
                    out.push(Problem { severity: Severity::Error, anim: Some(i), text: format!("\"{}\": the image has no {what} \"{}\" (or those frame indices).", an.name, an.prefix) });
                }
            }
        }
        if self.pv.icon_missing {
            let h = self.doc.health_icon.as_ref().map(|h| h.id.clone()).filter(|i| !i.is_empty()).unwrap_or_else(|| self.src.id.clone());
            out.push(Problem { severity: Severity::Warning, anim: None, text: format!("No icon image icons/icon-{h}.png: the game shows the face icon.") });
        }
        out.sort_by(|a, b| b.severity.cmp(&a.severity));
        out
    }

    fn handle_keys(&mut self, registry: &SongRegistry, audio: &Audio) {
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
        let mut act: Option<fn(&mut Self)> = None;
        if ctrl && once(KeyCode::KeyS) {
            if shift {
                self.open_save_dialog();
            } else {
                self.save();
            }
            return;
        }
        if ctrl && (pressed(KeyCode::KeyY) || (shift && pressed(KeyCode::KeyZ))) {
            act = Some(Self::redo);
        } else if ctrl && pressed(KeyCode::KeyZ) {
            act = Some(Self::undo);
        } else if ctrl && once(KeyCode::KeyD) {
            act = Some(Self::duplicate_anim);
        } else if ctrl && once(KeyCode::KeyN) {
            act = Some(|e: &mut Self| e.add_anim("anim", ""));
        } else if ctrl && once(KeyCode::KeyO) {
            self.guarded(Pending::Start, audio);
            return;
        }
        if let Some(f) = act {
            f(self);
            return;
        }
        if once(KeyCode::Escape) {
            self.guarded(Pending::Start, audio);
            return;
        }
        if once(KeyCode::F5) {
            self.open_test_dialog(registry);
            return;
        }
        let step = if shift { 10.0 } else { 1.0 };
        let mut d = [0.0, 0.0];
        for (k, _) in self.input.keys.clone() {
            match k {
                KeyCode::ArrowLeft => d[0] += step,
                KeyCode::ArrowRight => d[0] -= step,
                KeyCode::ArrowUp => d[1] += step,
                KeyCode::ArrowDown => d[1] -= step,
                _ => {}
            }
        }
        if d != [0.0, 0.0] && !ctrl {
            if alt {
                // Alt + arrows: the camera point (it moves the way the arrow points).
                self.doc.camera_offsets[0] -= d[0];
                self.doc.camera_offsets[1] -= d[1];
                self.edit_kind = "camera".into();
            } else {
                self.nudge_offsets(d[0], d[1]);
            }
        }
        let i = &self.input;
        let once = |k| i.key_once(k);
        let pressed = |k: KeyCode| i.keys.iter().any(|(c, _)| *c == k);
        let (w, s) = (pressed(KeyCode::KeyW), pressed(KeyCode::KeyS));
        if !ctrl && (w || s) && !self.doc.animations.is_empty() {
            let n = self.doc.animations.len();
            let j = if w { (self.sel + n - 1) % n } else { (self.sel + 1) % n };
            self.select(j);
        } else if once(KeyCode::Space) {
            let n = self.doc.animations.get(self.sel).map(|a| a.name.clone()).unwrap_or_default();
            if self.pv.anim == n && !self.pv.paused {
                self.pv.play(&n);
            } else if self.pv.anim == n {
                self.pv.toggle_pause();
            } else {
                self.pv.play(&n);
            }
        } else if pressed(KeyCode::Comma) {
            self.pv.step(-1);
        } else if pressed(KeyCode::Period) {
            self.pv.step(1);
        } else if once(KeyCode::KeyG) {
            self.ghost = !self.ghost;
        } else if once(KeyCode::KeyC) && !ctrl {
            self.show_camera = !self.show_camera;
        } else if once(KeyCode::KeyF) {
            self.pv.refit = true;
        } else if once(KeyCode::Equal) || once(KeyCode::NumpadAdd) {
            self.pv.zoom_at(1.2, [640.0, 360.0]);
        } else if once(KeyCode::Minus) || once(KeyCode::NumpadSubtract) {
            self.pv.zoom_at(1.0 / 1.2, [640.0, 360.0]);
        } else if once(KeyCode::Tab) {
            let i = Role::ALL.iter().position(|r| *r == self.role).unwrap_or(0);
            self.role = Role::ALL[(i + 1) % 3];
            self.pv.refit = true;
        }
    }

    /// Mouse in the preview: drag offsets or the camera point, pan, zoom.
    fn handle_preview_mouse(&mut self, over_ui: bool) {
        let m = [self.input.mouse.0, self.input.mouse.1];
        if let Some((what, start, v0)) = self.drag {
            let still = match what {
                Drag::Pan => self.input.down[1] || self.input.down[2],
                _ => self.input.down[0],
            };
            if !still {
                self.drag = None;
                self.last_edit.1 = -10.0;
                return;
            }
            let z = self.pv.zoom.max(0.01) as f64;
            let dx = (m[0] - start[0]) as f64 / z;
            let dy = (m[1] - start[1]) as f64 / z;
            match what {
                Drag::Pan => {
                    self.pv.center = [v0[0] as f32 - dx as f32, v0[1] as f32 - dy as f32];
                }
                Drag::Offsets => {
                    let s = self.doc.scale.max(0.01);
                    if let Some(a) = self.doc.animations.get_mut(self.sel) {
                        let nx = (v0[0] - dx / s).round();
                        let ny = (v0[1] - dy / s).round();
                        if a.offsets != [nx, ny] {
                            a.offsets = [nx, ny];
                            self.edit_kind = "drag".into();
                        }
                    }
                }
                Drag::Camera => {
                    let n = [(v0[0] + dx).round(), (v0[1] + dy).round()];
                    if self.doc.camera_offsets != n {
                        self.doc.camera_offsets = n;
                        self.edit_kind = "drag".into();
                    }
                }
                Drag::DeathCamera => {
                    let n = [(v0[0] + dx).round(), (v0[1] + dy).round()];
                    let d = self.doc.death.get_or_insert_with(Default::default);
                    if d.camera_offsets != n {
                        d.camera_offsets = n;
                        self.edit_kind = "drag".into();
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
            self.drag = Some((Drag::Pan, m, [self.pv.center[0] as f64, self.pv.center[1] as f64]));
            return;
        }
        if self.input.pressed[0] {
            // The camera markers first, then the character.
            if self.show_camera {
                if let Some((f, df)) = self.pv.focus(&self.doc, self.role) {
                    let near = |p: [f32; 2]| {
                        let s = self.pv.to_screen(p);
                        (s[0] - m[0]).abs() < 14.0 && (s[1] - m[1]).abs() < 14.0
                    };
                    if near(f) {
                        self.drag = Some((Drag::Camera, m, self.doc.camera_offsets));
                        return;
                    }
                    if self.doc.death.is_some() && near(df) {
                        let d = self.doc.death.clone().unwrap_or_default();
                        self.drag = Some((Drag::DeathCamera, m, d.camera_offsets));
                        return;
                    }
                }
            }
            if let Some(a) = self.doc.animations.get(self.sel) {
                self.drag = Some((Drag::Offsets, m, a.offsets));
                // Show the animation being moved.
                if self.pv.anim != a.name {
                    let n = a.name.clone();
                    self.pv.play(&n);
                }
            }
        }
    }

    pub(crate) fn show_open(&mut self) {
        let entries = list_entries(&self.assets);
        self.show_modal(Modal::Open { filter: String::new(), entries }, 640.0, 560.0);
    }

    // ------------------------------------------------------------------
    // Drawing
    // ------------------------------------------------------------------

    pub fn draw(&self, gfx: &mut Gfx) {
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
            let ghost = (self.ghost).then(|| self.doc.idle_name()).flatten();
            self.pv.draw(gfx, ghost, self.role);
            if let Some(r) = self.pv.screen_box().filter(|_| self.drag.is_some_and(|d| d.0 == Drag::Offsets)) {
                outline(gfx, r, [1.0, 1.0, 1.0, 0.5]);
            }
            if self.show_camera {
                if let Some((f, df)) = self.pv.focus(&self.doc, self.role) {
                    let s = self.pv.to_screen(f);
                    marker(gfx, s, [0.3, 0.85, 1.0, 1.0]);
                    if self.doc.death.is_some() {
                        let s = self.pv.to_screen(df);
                        marker(gfx, s, [1.0, 0.35, 0.35, 1.0]);
                    }
                }
            }
        }
        let font = self.ui_font.as_deref().or(self.title_font.as_deref());
        let title = self.title_font.as_deref().or(font);
        ui::draw_cmds(gfx, font, &self.cmds, &mut |gfx, id, r| match id {
            panels::CUSTOM_ICON => {
                if let Some(ic) = &self.pv.icon {
                    let (w, h) = ic.size();
                    let k = (r[2] / w.max(1.0)).min(r[3] / h.max(1.0)).min(1.0);
                    ic.draw_scaled(gfx, r[0] + (r[2] - w * k) / 2.0, r[1] + (r[3] - h * k) / 2.0, k, None);
                }
            }
            panels::CUSTOM_TITLE => {
                if let Some(f) = title {
                    f.draw(gfx, "CHARACTER EDITOR", r[0], r[1], 34.0, [1.0, 1.0, 1.0, 1.0]);
                }
            }
            _ => {}
        });
    }
}

/// A crosshair with a ring (the camera point).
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
