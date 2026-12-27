//! RM Engine's dialogue editor (debug menu > DIALOGUE EDITOR): V-Slice
//! conversations (`data/dialogue/conversations/<id>.json`) and Psych dialogue
//! (`data/psych/<song>/<file>.json`), line by line, over a preview drawn the
//! way the game draws them. Files are kept as JSON, so fields the editor
//! doesn't know about survive a save.

use std::path::PathBuf;

use serde_json::{json, Value};
use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::audio::Audio;
use crate::dialogue::VsPreview;
use crate::gfx::ttf::TtfFont;
use crate::gfx::{Color, Gfx};
use crate::psych_dialogue::PsychDialogue;

const VIEW_W: f32 = 1280.0;
const LIST_W: f32 = 270.0;
const PANEL_X: f32 = 290.0;
const PANEL_Y: f32 = 470.0;
const WHITE: Color = [1.0, 1.0, 1.0, 1.0];
const DIM: Color = [0.7, 0.7, 0.78, 1.0];
const ACCENT: Color = [0.62, 0.38, 1.0, 1.0];
const PANEL_BG: Color = [0.05, 0.03, 0.09, 0.86];

pub enum DialogueOutcome {
    Quit,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    VSlice,
    Psych,
}

struct FileEntry {
    kind: Kind,
    /// V-Slice: the conversation id. Psych: `<song>/<file>`.
    name: String,
    path: PathBuf,
}

#[derive(Clone)]
enum FieldKind {
    Text,
    Choice(Vec<String>),
    Number,
}

#[derive(Clone)]
struct Field {
    label: String,
    /// The key in the line (or the file, on the settings row): `a.b` nests,
    /// `text.2` is an array's item.
    key: String,
    kind: FieldKind,
}

struct Doc {
    kind: Kind,
    name: String,
    json: Value,
    saved: Value,
    file: PathBuf,
    undo: Vec<Value>,
    redo: Vec<Value>,
}

enum Playing {
    VSlice { entry: usize, page: usize, shown: usize, t: f32 },
    Psych(Box<PsychDialogue>),
}

pub struct DialogueEditor {
    files: Vec<FileEntry>,
    filter: String,
    picked: usize,
    doc: Option<Doc>,
    /// The line being edited; `None` is the file's own settings (V-Slice).
    entry: Option<usize>,
    field: usize,
    speakers: Vec<String>,
    boxes: Vec<String>,
    portraits: Vec<String>,
    vs: Option<VsPreview>,
    psych: Option<Box<PsychDialogue>>,
    /// The preview needs rebuilding (in this many seconds: Psych rebuilds wait
    /// for typing to pause).
    stale: Option<f32>,
    playing: Option<Playing>,
    scope: usize,
    ctrl: bool,
    shift: bool,
    pending: Vec<(KeyCode, Option<String>, bool, bool)>,
    message: Option<(String, f32)>,
    quit_armed: bool,
    time: f32,
    /// (kind, id, animation names) for speakers, boxes and Psych portraits.
    anim_cache: Vec<(String, String, Vec<String>)>,
    root: PathBuf,
    /// F1: the panels are hidden, showing the whole preview.
    hide_panels: bool,
}

fn list_json(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = funkin_core::vfs::read_dir(dir).map(|d| d.into_iter().filter(|e| !e.is_dir && e.name.ends_with(".json")).map(|e| e.name.trim_end_matches(".json").to_owned()).collect()).unwrap_or_default();
    v.sort();
    v.dedup();
    v
}

/// `a.b.2` inside a JSON value.
fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(v, |v, k| match k.parse::<usize>() {
        Ok(i) => v.get(i),
        Err(_) => v.get(k),
    })
}

fn get_str(v: &Value, key: &str) -> String {
    match get(v, key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn set(v: &mut Value, key: &str, value: Value) {
    let parts: Vec<&str> = key.split('.').collect();
    let mut cur = v;
    for (i, k) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        if let Ok(n) = k.parse::<usize>() {
            if !cur.is_array() {
                *cur = json!([]);
            }
            let arr = cur.as_array_mut().unwrap();
            while arr.len() <= n {
                arr.push(Value::String(String::new()));
            }
            if last {
                arr[n] = value;
                return;
            }
            cur = &mut arr[n];
        } else {
            if !cur.is_object() {
                *cur = json!({});
            }
            let obj = cur.as_object_mut().unwrap();
            if last {
                if value.is_null() {
                    obj.remove(*k);
                } else {
                    obj.insert((*k).to_owned(), value);
                }
                return;
            }
            cur = obj.entry((*k).to_owned()).or_insert(json!({}));
        }
    }
}

fn new_doc_json(kind: Kind) -> Value {
    match kind {
        Kind::VSlice => json!({
            "version": "1.0.0",
            "backdrop": { "type": "solid", "color": "#B3DFD8", "fadeTime": 0.83 },
            "outro": { "type": "fade", "fadeTime": 1.0 },
            "dialogue": [ { "speaker": "boyfriend", "speakerAnimation": "idle", "box": "speech", "boxAnimation": "enter", "text": ["Beep!"] } ]
        }),
        Kind::Psych => json!({ "dialogue": [ { "portrait": "bf", "expression": "talk", "text": "Beep!", "boxState": "normal", "speed": 0.05 } ] }),
    }
}

impl DialogueEditor {
    pub fn new(gfx: &mut Gfx, assets: &Assets) -> Self {
        let root = assets.root();
        let mut files = Vec::new();
        let conv_dir = root.join("shared/data/dialogue/conversations");
        for id in list_json(&conv_dir) {
            files.push(FileEntry { kind: Kind::VSlice, path: conv_dir.join(format!("{id}.json")), name: id });
        }
        let psych_dir = root.join("shared/data/psych");
        if let Ok(songs) = funkin_core::vfs::read_dir(&psych_dir) {
            for song in songs.into_iter().filter(|e| e.is_dir) {
                for f in list_json(&song.path) {
                    let path = song.path.join(format!("{f}.json"));
                    // Only files that hold a `dialogue` list.
                    let is_dialogue = funkin_core::vfs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()).is_some_and(|v| v.get("dialogue").is_some_and(Value::is_array));
                    if is_dialogue {
                        files.push(FileEntry { kind: Kind::Psych, name: format!("{}/{f}", song.name), path });
                    }
                }
            }
        }
        let mut portraits = list_json(&root.join("images/dialogue"));
        portraits.extend(list_json(&root.join("shared/images/dialogue")));
        portraits.sort();
        portraits.dedup();
        let scope = gfx.texture_mark();
        gfx.end_scope();
        Self {
            files,
            filter: String::new(),
            picked: 0,
            doc: None,
            entry: Some(0),
            field: 0,
            speakers: list_json(&root.join("shared/data/dialogue/speakers")),
            boxes: list_json(&root.join("shared/data/dialogue/boxes")),
            portraits,
            vs: None,
            psych: None,
            stale: None,
            playing: None,
            scope,
            ctrl: false,
            shift: false,
            pending: Vec::new(),
            message: None,
            quit_armed: false,
            time: 0.0,
            anim_cache: Vec::new(),
            root: root.to_owned(),
            hide_panels: false,
        }
    }

    fn filtered(&self) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        (0..self.files.len()).filter(|&i| f.is_empty() || self.files[i].name.to_lowercase().contains(&f)).collect()
    }

    fn say(&mut self, m: impl Into<String>) {
        self.message = Some((m.into(), 3.5));
    }

    pub fn window_title(&self) -> String {
        match &self.doc {
            Some(d) => format!("RM Engine - Dialogue Editor - {}{}", d.name, if d.json != d.saved { " *" } else { "" }),
            None => "RM Engine - Dialogue Editor".into(),
        }
    }

    /// Release the preview's art (leaving the editor).
    pub fn close(&mut self, gfx: &mut Gfx) {
        self.vs = None;
        self.psych = None;
        self.playing = None;
        gfx.release_textures(self.scope);
    }

    fn lines(&self) -> &[Value] {
        self.doc.as_ref().and_then(|d| d.json.get("dialogue")).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
    }

    fn line(&self) -> Option<&Value> {
        self.entry.and_then(|i| self.lines().get(i))
    }

    fn fields(&self) -> Vec<Field> {
        let Some(d) = &self.doc else { return Vec::new() };
        let f = |label: &str, key: &str, kind: FieldKind| Field { label: label.into(), key: key.into(), kind };
        match (d.kind, self.entry) {
            (Kind::VSlice, None) => vec![
                f("Backdrop colour", "backdrop.color", FieldKind::Text),
                f("Backdrop fade (s)", "backdrop.fadeTime", FieldKind::Number),
                f("Music", "music.asset", FieldKind::Text),
                f("Music fade (s)", "music.fadeTime", FieldKind::Number),
                f("Outro fade (s)", "outro.fadeTime", FieldKind::Number),
            ],
            (Kind::Psych, None) => Vec::new(),
            (Kind::VSlice, Some(_)) => {
                let line = self.line().cloned().unwrap_or(Value::Null);
                let speaker = get_str(&line, "speaker");
                let dbox = get_str(&line, "box");
                let mut v = vec![
                    f("Speaker", "speaker", FieldKind::Choice(self.speakers.clone())),
                    f("Speaker animation", "speakerAnimation", FieldKind::Choice(self.vs_anims("speakers", &speaker))),
                    f("Box", "box", FieldKind::Choice(self.boxes.clone())),
                    f("Box animation", "boxAnimation", FieldKind::Choice(self.vs_anims("boxes", &dbox))),
                ];
                let pages = line.get("text").and_then(Value::as_array).map(Vec::len).unwrap_or(0).max(1);
                for i in 0..pages {
                    v.push(f(&format!("Text {}", i + 1), &format!("text.{i}"), FieldKind::Text));
                }
                v
            }
            (Kind::Psych, Some(_)) => {
                let line = self.line().cloned().unwrap_or(Value::Null);
                let portrait = get_str(&line, "portrait");
                vec![
                    f("Portrait", "portrait", FieldKind::Choice(self.portraits.clone())),
                    f("Expression", "expression", FieldKind::Choice(self.psych_expressions(&portrait))),
                    f("Text", "text", FieldKind::Text),
                    f("Box", "boxState", FieldKind::Choice(vec!["normal".into(), "angry".into()])),
                    f("Speed (s per letter)", "speed", FieldKind::Number),
                    f("Sound", "sound", FieldKind::Text),
                ]
            }
        }
    }

    fn vs_anims(&self, kind: &str, id: &str) -> Vec<String> {
        self.anim_cache.iter().filter(|(k, i, _)| k == kind && i == id).flat_map(|(_, _, a)| a.clone()).collect()
    }

    fn psych_expressions(&self, portrait: &str) -> Vec<String> {
        self.anim_cache.iter().filter(|(k, i, _)| k == "psych" && i == portrait).flat_map(|(_, _, a)| a.clone()).collect()
    }

    /// Fill the animation lists for the current line's parts (cached).
    fn cache_anims(&mut self, assets: &Assets) {
        let Some(line) = self.line().cloned() else { return };
        let Some(kind) = self.doc.as_ref().map(|d| d.kind) else { return };
        let wanted: Vec<(&str, String)> = match kind {
            Kind::VSlice => vec![("speakers", get_str(&line, "speaker")), ("boxes", get_str(&line, "box"))],
            Kind::Psych => vec![("psych", get_str(&line, "portrait"))],
        };
        for (k, id) in wanted {
            if self.anim_cache.iter().any(|(ck, ci, _)| ck == k && *ci == id) {
                continue;
            }
            let anims = if k == "psych" {
                let root = assets.root();
                [root.join(format!("images/dialogue/{id}.json")), root.join(format!("shared/images/dialogue/{id}.json"))]
                    .iter()
                    .find_map(|p| funkin_core::vfs::read_to_string(p).ok())
                    .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
                    .and_then(|v| v.get("animations").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.get("anim").and_then(Value::as_str).map(str::to_owned)).collect()))
                    .unwrap_or_default()
            } else {
                crate::dialogue::vs_part_anims(assets, k, &id)
            };
            self.anim_cache.push((k.to_owned(), id, anims));
        }
    }

    fn open(&mut self, i: usize) {
        let f = &self.files[i];
        let json = match funkin_core::vfs::read_to_string(&f.path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(e) => return self.say(format!("Couldn't open {}: {e}", f.name)),
        };
        let file = match funkin_core::vfs::from_mod(&f.path) {
            Some(m) => {
                let rel = f.path.strip_prefix(self.root.as_path()).map(|p| p.to_owned()).unwrap_or_default();
                m.join(rel)
            }
            None => crate::menus::mods::mods_dir().join("Dialogue").join(f.path.strip_prefix(self.root.as_path()).unwrap_or(&f.path)),
        };
        self.doc = Some(Doc { kind: f.kind, name: f.name.clone(), saved: json.clone(), json, file, undo: Vec::new(), redo: Vec::new() });
        self.after_open();
    }

    fn create(&mut self, kind: Kind) {
        let name = self.filter.trim().replace(' ', "-").to_lowercase();
        if name.is_empty() {
            return self.say(match kind {
                Kind::VSlice => "Type the new conversation's id first (like senpai-intro), then Ctrl+N",
                Kind::Psych => "Type the song's id first (like my-song), then Ctrl+Shift+N",
            });
        }
        let rel = match kind {
            Kind::VSlice => PathBuf::from(format!("data/dialogue/conversations/{name}.json")),
            Kind::Psych => PathBuf::from(format!("data/psych/{name}/dialogue.json")),
        };
        let json = new_doc_json(kind);
        let file = crate::menus::mods::mods_dir().join("Dialogue").join(&rel);
        let shown = if kind == Kind::Psych { format!("{name}/dialogue") } else { name };
        self.doc = Some(Doc { kind, name: shown, saved: Value::Null, json, file, undo: Vec::new(), redo: Vec::new() });
        self.after_open();
    }

    fn after_open(&mut self) {
        self.entry = Some(0);
        self.field = 0;
        self.vs = None;
        self.psych = None;
        self.playing = None;
        self.stale = Some(0.0);
        self.say("Up/Down pick a field, Left/Right change it, type to edit. F5 plays it. Ctrl+S saves.");
    }

    fn checkpoint(&mut self) {
        if let Some(d) = &mut self.doc {
            d.undo.push(d.json.clone());
            if d.undo.len() > 300 {
                d.undo.remove(0);
            }
            d.redo.clear();
        }
    }

    fn line_key(&self, key: &str) -> String {
        match self.entry {
            Some(i) => format!("dialogue.{i}.{key}"),
            None => key.to_owned(),
        }
    }

    fn set_field(&mut self, key: &str, value: Value) {
        let full = self.line_key(key);
        if let Some(d) = &mut self.doc {
            set(&mut d.json, &full, value);
        }
        self.stale = Some(if self.doc.as_ref().is_some_and(|d| d.kind == Kind::Psych) { 0.35 } else { 0.0 });
    }

    fn field_value(&self, key: &str) -> String {
        let Some(d) = &self.doc else { return String::new() };
        get_str(&d.json, &self.line_key(key))
    }

    fn save(&mut self) {
        let Some(d) = &mut self.doc else { return };
        if let Some(dir) = d.file.parent() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                return self.message = Some((format!("Couldn't save: {e}"), 4.0));
            }
        }
        let dmod = crate::menus::mods::mods_dir().join("Dialogue");
        if d.file.starts_with(&dmod) && !dmod.join("_polymod_meta.json").exists() {
            let mut meta = json!({ "title": "Dialogue", "description": "Dialogue made in RM Engine's dialogue editor.", "api_version": "0.5.0", "mod_version": "1.0.0" });
            crate::rm_mod::mark(&mut meta);
            let _ = std::fs::write(dmod.join("_polymod_meta.json"), serde_json::to_string_pretty(&meta).unwrap_or_default());
        }
        match serde_json::to_string_pretty(&d.json).map_err(|e| e.to_string()).and_then(|t| std::fs::write(&d.file, t).map_err(|e| e.to_string())) {
            Ok(()) => {
                d.saved = d.json.clone();
                let shown = d.file.display().to_string();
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
            self.pending.push((code, text.map(str::to_owned), self.ctrl, self.shift));
        }
    }

    pub fn on_wheel(&mut self, notches: f32) {
        if self.doc.is_none() {
            let n = self.filtered().len();
            if n > 0 {
                self.picked = (self.picked as i64 - notches.signum() as i64 * 3).clamp(0, n as i64 - 1) as usize;
            }
        } else {
            let n = self.lines().len();
            if n > 0 {
                let cur = self.entry.unwrap_or(0) as i64;
                self.entry = Some((cur - notches.signum() as i64).clamp(0, n as i64 - 1) as usize);
                self.field = 0;
                self.stale = Some(0.0);
            }
        }
    }

    pub fn update(&mut self, dt: f32, gfx: &mut Gfx, assets: &Assets, audio: &Audio) -> Option<DialogueOutcome> {
        self.time += dt;
        if let Some((_, t)) = &mut self.message {
            *t -= dt;
            if *t <= 0.0 {
                self.message = None;
            }
        }
        for (code, text, ctrl, shift) in std::mem::take(&mut self.pending) {
            let held = (self.ctrl, self.shift);
            (self.ctrl, self.shift) = (ctrl, shift);
            let out = self.key(code, text.as_deref(), gfx, assets, audio);
            (self.ctrl, self.shift) = held;
            if out.is_some() {
                return out;
            }
        }
        if self.doc.is_none() {
            return None;
        }
        self.cache_anims(assets);
        // Playing.
        match &mut self.playing {
            Some(Playing::Psych(d)) => {
                d.update(dt as f64, audio);
                if d.finished {
                    self.stop_playing(audio);
                }
                return None;
            }
            Some(Playing::VSlice { shown, t, .. }) => {
                *t += dt;
                while *t >= 0.05 {
                    *t -= 0.05;
                    *shown += 1;
                }
            }
            None => {}
        }
        if let Some(vs) = &mut self.vs {
            vs.update(dt);
        }
        if let Some(p) = &mut self.psych {
            p.update(dt as f64, audio);
        }
        if let Some(wait) = &mut self.stale {
            *wait -= dt;
            if *wait <= 0.0 {
                self.stale = None;
                self.rebuild(gfx, assets, audio);
            }
        }
        None
    }

    /// Show the current line in the preview.
    fn rebuild(&mut self, gfx: &mut Gfx, assets: &Assets, audio: &Audio) {
        let Some(kind) = self.doc.as_ref().map(|d| d.kind) else { return };
        let line = self.line().cloned().or_else(|| self.lines().first().cloned()).unwrap_or(Value::Null);
        match kind {
            Kind::VSlice => {
                let vs = self.vs.get_or_insert_with(|| VsPreview::new(assets));
                let sa = line.get("speakerAnimation").and_then(Value::as_str).map(str::to_owned);
                let ba = line.get("boxAnimation").and_then(Value::as_str).map(str::to_owned);
                let scope = self.scope;
                gfx.with_scope(scope, |g| vs.set(g, assets, &get_str(&line, "speaker"), sa.as_deref(), &get_str(&line, "box"), ba.as_deref()));
            }
            Kind::Psych => {
                self.psych = self.psych_from(gfx, assets, audio, vec![line], true).map(|mut d| {
                    // Past the opening and the typing.
                    for _ in 0..240 {
                        d.update(1.0 / 60.0, audio);
                    }
                    d
                });
            }
        }
    }

    fn psych_from(&mut self, gfx: &mut Gfx, assets: &Assets, audio: &Audio, lines: Vec<Value>, silent: bool) -> Option<Box<PsychDialogue>> {
        let path = crate::settings::data_dir().join("dialogue-editor-preview.json");
        let _ = std::fs::create_dir_all(crate::settings::data_dir());
        if let Err(e) = std::fs::write(&path, json!({ "dialogue": lines }).to_string()) {
            self.say(format!("Preview: {e}"));
            return None;
        }
        match PsychDialogue::new(gfx, assets, self.scope, audio, &path, "", false) {
            Ok(mut d) => {
                d.silent = silent;
                Some(Box::new(d))
            }
            Err(e) => {
                self.say(format!("Preview: {e}"));
                None
            }
        }
    }

    fn start_playing(&mut self, gfx: &mut Gfx, assets: &Assets, audio: &Audio) {
        let from = self.entry.unwrap_or(0);
        let Some(kind) = self.doc.as_ref().map(|d| d.kind) else { return };
        match kind {
            Kind::VSlice => {
                self.playing = Some(Playing::VSlice { entry: from, page: 0, shown: 0, t: 0.0 });
                self.show_vs_entry(gfx, assets, from);
            }
            Kind::Psych => {
                let lines: Vec<Value> = self.lines().iter().skip(from).cloned().collect();
                if let Some(d) = self.psych_from(gfx, assets, audio, lines, false) {
                    self.playing = Some(Playing::Psych(d));
                }
            }
        }
    }

    fn show_vs_entry(&mut self, gfx: &mut Gfx, assets: &Assets, i: usize) {
        let line = self.lines().get(i).cloned().unwrap_or(Value::Null);
        let vs = self.vs.get_or_insert_with(|| VsPreview::new(assets));
        let sa = line.get("speakerAnimation").and_then(Value::as_str).map(str::to_owned);
        let ba = line.get("boxAnimation").and_then(Value::as_str).map(str::to_owned);
        let scope = self.scope;
        gfx.with_scope(scope, |g| vs.set(g, assets, &get_str(&line, "speaker"), sa.as_deref(), &get_str(&line, "box"), ba.as_deref()));
    }

    fn stop_playing(&mut self, audio: &Audio) {
        if matches!(self.playing, Some(Playing::Psych(_))) {
            audio.set_overlay(None);
        }
        self.playing = None;
        self.stale = Some(0.0);
    }

    /// The accept key while playing.
    fn advance(&mut self, gfx: &mut Gfx, assets: &Assets, audio: &Audio) {
        match &mut self.playing {
            Some(Playing::Psych(d)) => d.accept(audio, assets),
            Some(Playing::VSlice { entry, page, shown, .. }) => {
                let lines = self.doc.as_ref().and_then(|d| d.json.get("dialogue")).and_then(Value::as_array).cloned().unwrap_or_default();
                let pages: Vec<String> = lines.get(*entry).and_then(|l| l.get("text")).and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_str().unwrap_or("").to_owned()).collect()).unwrap_or_default();
                let full = pages.get(*page).map(|p| p.chars().count()).unwrap_or(0);
                if *shown < full {
                    *shown = usize::MAX / 2;
                } else if *page + 1 < pages.len() {
                    *page += 1;
                    *shown = 0;
                } else if *entry + 1 < lines.len() {
                    *entry += 1;
                    *page = 0;
                    *shown = 0;
                    let e = *entry;
                    self.show_vs_entry(gfx, assets, e);
                } else {
                    self.stop_playing(audio);
                }
            }
            None => {}
        }
    }

    fn key(&mut self, code: KeyCode, text: Option<&str>, gfx: &mut Gfx, assets: &Assets, audio: &Audio) -> Option<DialogueOutcome> {
        if code != KeyCode::Escape {
            self.quit_armed = false;
        }
        // The file list.
        if self.doc.is_none() {
            let list = self.filtered();
            match code {
                KeyCode::Escape => return Some(DialogueOutcome::Quit),
                KeyCode::ArrowUp => self.picked = self.picked.saturating_sub(1),
                KeyCode::ArrowDown => self.picked = (self.picked + 1).min(list.len().saturating_sub(1)),
                KeyCode::PageUp => self.picked = self.picked.saturating_sub(12),
                KeyCode::PageDown => self.picked = (self.picked + 12).min(list.len().saturating_sub(1)),
                KeyCode::KeyN if self.ctrl => self.create(if self.shift { Kind::Psych } else { Kind::VSlice }),
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    if let Some(&i) = list.get(self.picked) {
                        self.open(i);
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
        // Playing: Enter goes on, Esc stops.
        if self.playing.is_some() {
            match code {
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => self.advance(gfx, assets, audio),
                KeyCode::Escape | KeyCode::F5 => self.stop_playing(audio),
                _ => {}
            }
            return None;
        }
        let fields = self.fields();
        let n_lines = self.lines().len();
        let kind = self.doc.as_ref().map(|d| d.kind).unwrap_or(Kind::VSlice);
        let has_settings = kind == Kind::VSlice;
        match code {
            KeyCode::Escape => {
                let dirty = self.doc.as_ref().is_some_and(|d| d.json != d.saved);
                if dirty && !self.quit_armed {
                    self.quit_armed = true;
                    self.say("Unsaved changes: Ctrl+S saves, Esc again leaves without saving");
                } else {
                    self.doc = None;
                    self.vs = None;
                    self.psych = None;
                    self.quit_armed = false;
                }
            }
            KeyCode::F5 => self.start_playing(gfx, assets, audio),
            KeyCode::F1 => self.hide_panels = !self.hide_panels,
            KeyCode::KeyS if self.ctrl => self.save(),
            KeyCode::KeyZ if self.ctrl => {
                if let Some(d) = &mut self.doc {
                    if let Some(prev) = d.undo.pop() {
                        d.redo.push(std::mem::replace(&mut d.json, prev));
                    }
                }
                self.clamp_entry();
                self.stale = Some(0.0);
            }
            KeyCode::KeyY if self.ctrl => {
                if let Some(d) = &mut self.doc {
                    if let Some(next) = d.redo.pop() {
                        d.undo.push(std::mem::replace(&mut d.json, next));
                    }
                }
                self.clamp_entry();
                self.stale = Some(0.0);
            }
            // Lines: Ctrl+Up/Down (or PageUp/PageDown) pick, Ctrl+Shift+Up/Down move,
            // Ctrl+N adds after, Ctrl+D duplicates, Ctrl+Delete removes.
            KeyCode::ArrowUp | KeyCode::ArrowDown if self.ctrl && self.shift => {
                if let Some(i) = self.entry {
                    let j = if code == KeyCode::ArrowUp { i.checked_sub(1) } else { Some(i + 1).filter(|&j| j < n_lines) };
                    if let Some(j) = j {
                        self.checkpoint();
                        if let Some(arr) = self.doc.as_mut().and_then(|d| d.json.get_mut("dialogue")).and_then(Value::as_array_mut) {
                            arr.swap(i, j);
                        }
                        self.entry = Some(j);
                    }
                }
            }
            KeyCode::ArrowUp | KeyCode::PageUp if self.ctrl || code == KeyCode::PageUp => {
                self.entry = match self.entry {
                    Some(0) if has_settings => None,
                    Some(i) => Some(i.saturating_sub(1)),
                    None => None,
                };
                self.field = 0;
                self.stale = Some(0.0);
            }
            KeyCode::ArrowDown | KeyCode::PageDown if self.ctrl || code == KeyCode::PageDown => {
                self.entry = match self.entry {
                    None => Some(0).filter(|_| n_lines > 0),
                    Some(i) => Some((i + 1).min(n_lines.saturating_sub(1))),
                };
                self.field = 0;
                self.stale = Some(0.0);
            }
            KeyCode::KeyN | KeyCode::KeyD if self.ctrl => {
                self.checkpoint();
                let at = self.entry.map(|i| i + 1).unwrap_or(0);
                let base = self.line().cloned().unwrap_or_else(|| new_doc_json(kind)["dialogue"][0].clone());
                let mut new = base.clone();
                if code == KeyCode::KeyN {
                    match kind {
                        Kind::VSlice => set(&mut new, "text", json!([""])),
                        Kind::Psych => set(&mut new, "text", json!("")),
                    }
                }
                if let Some(arr) = self.doc.as_mut().and_then(|d| d.json.get_mut("dialogue")).and_then(Value::as_array_mut) {
                    arr.insert(at.min(arr.len()), new);
                }
                self.entry = Some(at);
                self.field = fields.iter().position(|f| f.key.starts_with("text")).unwrap_or(0);
                self.stale = Some(0.0);
            }
            KeyCode::Delete if self.ctrl => {
                if let Some(i) = self.entry.filter(|_| n_lines > 1) {
                    self.checkpoint();
                    if let Some(arr) = self.doc.as_mut().and_then(|d| d.json.get_mut("dialogue")).and_then(Value::as_array_mut) {
                        arr.remove(i);
                    }
                    self.clamp_entry();
                    self.stale = Some(0.0);
                }
            }
            // Fields.
            KeyCode::ArrowUp => self.field = self.field.saturating_sub(1),
            KeyCode::ArrowDown | KeyCode::Tab => self.field = (self.field + 1).min(fields.len().saturating_sub(1)),
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                let Some(f) = fields.get(self.field).cloned() else { return None };
                let cur = self.field_value(&f.key);
                let back = code == KeyCode::ArrowLeft;
                match &f.kind {
                    FieldKind::Choice(opts) if !opts.is_empty() => {
                        let i = opts.iter().position(|o| *o == cur);
                        let n = opts.len();
                        let next = match i {
                            Some(i) if back => (i + n - 1) % n,
                            Some(i) => (i + 1) % n,
                            None => 0,
                        };
                        self.checkpoint();
                        self.set_field(&f.key, Value::String(opts[next].clone()));
                        self.stale = Some(0.0);
                    }
                    FieldKind::Number => {
                        let v: f64 = cur.parse().unwrap_or(0.0);
                        let step = if f.key == "speed" { 0.01 } else if self.shift { 1.0 } else { 0.1 };
                        let nv = ((v + if back { -step } else { step }) * 1000.0).round() / 1000.0;
                        self.checkpoint();
                        self.set_field(&f.key, json!(nv.max(0.0)));
                    }
                    _ => {}
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                // On a V-Slice text field: a new page after it.
                let Some(f) = fields.get(self.field).cloned() else { return None };
                if kind == Kind::VSlice && f.key.starts_with("text.") {
                    let i: usize = f.key[5..].parse().unwrap_or(0);
                    self.checkpoint();
                    let full = self.line_key("text");
                    if let Some(arr) = self.doc.as_mut().and_then(|d| get_mut(&mut d.json, &full)).and_then(Value::as_array_mut) {
                        arr.insert(i + 1, Value::String(String::new()));
                    }
                    self.field += 1;
                    self.stale = Some(0.0);
                }
            }
            KeyCode::Backspace => {
                let Some(f) = fields.get(self.field).cloned() else { return None };
                let mut cur = self.field_value(&f.key);
                if cur.is_empty() && kind == Kind::VSlice && f.key.starts_with("text.") && fields.iter().filter(|x| x.key.starts_with("text.")).count() > 1 {
                    // An empty page goes.
                    let i: usize = f.key[5..].parse().unwrap_or(0);
                    self.checkpoint();
                    let full = self.line_key("text");
                    if let Some(arr) = self.doc.as_mut().and_then(|d| get_mut(&mut d.json, &full)).and_then(Value::as_array_mut) {
                        arr.remove(i);
                    }
                    self.field = self.field.saturating_sub(1);
                    self.stale = Some(0.0);
                    return None;
                }
                if self.ctrl {
                    let t = cur.trim_end().to_owned();
                    cur = t.rfind(' ').map(|i| t[..=i].to_owned()).unwrap_or_default();
                } else {
                    cur.pop();
                }
                self.checkpoint();
                self.set_value(&f, cur);
            }
            KeyCode::KeyV if self.ctrl => {
                let Some(f) = fields.get(self.field).cloned() else { return None };
                if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                    let cur = self.field_value(&f.key) + t.replace(['\r', '\n'], " ").as_str();
                    self.checkpoint();
                    self.set_value(&f, cur);
                }
            }
            _ => {
                let Some(t) = text.filter(|_| !self.ctrl) else { return None };
                let t: String = t.chars().filter(|c| !c.is_control()).collect();
                if t.is_empty() {
                    return None;
                }
                let Some(f) = fields.get(self.field).cloned() else { return None };
                let cur = self.field_value(&f.key) + &t;
                // One undo step per word typed.
                if t == " " || self.doc.as_ref().is_some_and(|d| d.undo.is_empty()) {
                    self.checkpoint();
                }
                self.set_value(&f, cur);
            }
        }
        None
    }

    /// Store a typed value: numbers as numbers (when they parse), an empty
    /// optional field removed.
    fn set_value(&mut self, f: &Field, v: String) {
        let value = match f.kind {
            FieldKind::Number => match v.parse::<f64>() {
                Ok(n) if !v.ends_with('.') => json!(n),
                _ if v.is_empty() => Value::Null,
                _ => Value::String(v),
            },
            _ if v.is_empty() && !f.key.starts_with("text") && !matches!(f.key.as_str(), "speaker" | "box" | "portrait") => Value::Null,
            _ => Value::String(v),
        };
        self.set_field(&f.key, value);
    }

    fn clamp_entry(&mut self) {
        let n = self.lines().len();
        if let Some(i) = self.entry {
            self.entry = Some(i.min(n.saturating_sub(1)));
        }
        let nf = self.fields().len();
        self.field = self.field.min(nf.saturating_sub(1));
    }

    pub fn draw(&mut self, gfx: &mut Gfx, font: Option<&TtfFont>) {
        gfx.begin([0.06, 0.04, 0.1, 1.0]);
        let Some(f) = font else { return };
        if self.doc.is_none() {
            self.draw_list(gfx, f);
        } else {
            self.draw_preview(gfx);
            if self.playing.is_none() && !self.hide_panels {
                self.draw_panels(gfx, f);
            } else {
                f.draw(gfx, "Playing: Enter goes on, Esc stops", 12.0, 10.0, 16.0, [1.0, 1.0, 1.0, 0.8]);
            }
        }
        if let Some((m, t)) = &self.message {
            let a = t.min(1.0);
            let w = f.width(gfx, m, 17.0);
            let y = PANEL_Y - 34.0;
            gfx.rect((VIEW_W - w) / 2.0 - 12.0, y - 4.0, w + 24.0, 27.0, [0.0, 0.0, 0.0, 0.85 * a]);
            f.draw(gfx, m, (VIEW_W - w) / 2.0, y, 17.0, [1.0, 0.9, 0.4, a]);
        }
    }

    fn draw_list(&self, gfx: &mut Gfx, f: &TtfFont) {
        f.draw(gfx, "DIALOGUE EDITOR", 40.0, 30.0, 40.0, WHITE);
        f.draw(gfx, "Type to search, Enter opens, Esc leaves.  New: type an id, then Ctrl+N (V-Slice) or Ctrl+Shift+N (Psych)", 40.0, 78.0, 16.0, DIM);
        let shown = format!("> {}_", self.filter);
        f.draw(gfx, &shown, 40.0, 100.0, 18.0, ACCENT);
        let list = self.filtered();
        let top = self.picked.saturating_sub(10);
        for (row, &i) in list.iter().enumerate().skip(top).take(19) {
            let y = 134.0 + (row - top) as f32 * 30.0;
            let e = &self.files[i];
            if row == self.picked {
                gfx.rect(30.0, y - 3.0, VIEW_W - 60.0, 28.0, [0.35, 0.2, 0.6, 0.6]);
            }
            let (tag, col) = match e.kind {
                Kind::VSlice => ("V-SLICE", [0.4, 0.8, 1.0, 1.0]),
                Kind::Psych => ("PSYCH", [1.0, 0.6, 0.3, 1.0]),
            };
            f.draw(gfx, tag, 44.0, y + 2.0, 15.0, col);
            f.draw(gfx, &e.name, 150.0, y, 20.0, WHITE);
            let from = funkin_core::vfs::from_mod(&e.path).and_then(|m| m.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "base game".into());
            f.draw(gfx, &from, 860.0, y + 2.0, 15.0, DIM);
        }
        if list.is_empty() {
            f.draw(gfx, "No dialogue files match.", 44.0, 134.0, 20.0, DIM);
        }
    }

    fn draw_preview(&self, gfx: &mut Gfx) {
        let Some(d) = &self.doc else { return };
        match (&self.playing, d.kind) {
            (Some(Playing::Psych(p)), _) => p.draw(gfx),
            (Some(Playing::VSlice { entry, page, shown, .. }), _) => {
                if let Some(vs) = &self.vs {
                    let text = self.lines().get(*entry).map(|l| get_str(l, &format!("text.{page}"))).unwrap_or_default();
                    vs.draw(gfx, &text, *shown, self.backdrop().as_deref());
                }
            }
            (None, Kind::Psych) => {
                if let Some(p) = &self.psych {
                    p.draw(gfx);
                }
            }
            (None, Kind::VSlice) => {
                if let Some(vs) = &self.vs {
                    // The page being edited (else the first), all typed.
                    let page = self.fields().get(self.field).and_then(|f| f.key.strip_prefix("text.").map(str::to_owned)).unwrap_or_else(|| "0".into());
                    let text = self.line().map(|l| get_str(l, &format!("text.{page}"))).unwrap_or_default();
                    vs.draw(gfx, &text, usize::MAX / 2, self.backdrop().as_deref());
                }
            }
        }
    }

    fn backdrop(&self) -> Option<String> {
        let d = self.doc.as_ref()?;
        let c = get_str(&d.json, "backdrop.color");
        (get_str(&d.json, "backdrop.type") == "solid" && !c.is_empty()).then_some(c)
    }

    fn draw_panels(&self, gfx: &mut Gfx, f: &TtfFont) {
        let Some(d) = &self.doc else { return };
        // The lines, on the left.
        gfx.rect(0.0, 0.0, LIST_W, 720.0, PANEL_BG);
        let tag = if d.kind == Kind::VSlice { "V-SLICE" } else { "PSYCH" };
        f.draw(gfx, &format!("{tag}  {}", d.name), 10.0, 8.0, 15.0, ACCENT);
        let mut y = 34.0;
        if d.kind == Kind::VSlice {
            if self.entry.is_none() {
                gfx.rect(4.0, y - 2.0, LIST_W - 8.0, 22.0, [0.35, 0.2, 0.6, 0.8]);
            }
            f.draw(gfx, "Conversation settings", 10.0, y, 15.0, if self.entry.is_none() { WHITE } else { DIM });
            y += 26.0;
        }
        let lines = self.lines();
        let sel = self.entry.unwrap_or(usize::MAX);
        let rows = ((720.0 - y - 30.0) / 24.0) as usize;
        let top = if sel == usize::MAX { 0 } else { sel.saturating_sub(rows / 2) };
        for (i, l) in lines.iter().enumerate().skip(top).take(rows) {
            if i == sel {
                gfx.rect(4.0, y - 2.0, LIST_W - 8.0, 22.0, [0.35, 0.2, 0.6, 0.8]);
            }
            let (who, text) = match d.kind {
                Kind::VSlice => (get_str(l, "speaker"), get_str(l, "text.0")),
                Kind::Psych => (get_str(l, "portrait"), get_str(l, "text")),
            };
            let mut s = format!("{:>2} {who}: {text}", i + 1);
            while s.chars().count() > 3 && f.width(gfx, &s, 14.0) > LIST_W - 16.0 {
                s.pop();
            }
            f.draw(gfx, &s, 10.0, y, 14.0, if i == sel { WHITE } else { DIM });
            y += 24.0;
        }
        f.draw(gfx, &format!("{} lines", lines.len()), 10.0, 694.0, 14.0, DIM);
        // The fields, bottom right.
        let fields = self.fields();
        let h = 720.0 - PANEL_Y;
        gfx.rect(PANEL_X - 10.0, PANEL_Y, VIEW_W - PANEL_X + 10.0, h, PANEL_BG);
        gfx.rect(PANEL_X - 10.0, PANEL_Y, VIEW_W - PANEL_X + 10.0, 2.0, ACCENT);
        let mut y = PANEL_Y + 10.0;
        if fields.is_empty() {
            f.draw(gfx, "Pick a line (Ctrl+Up/Down)", PANEL_X, y, 16.0, DIM);
        }
        let row_h = ((h - 40.0) / fields.len().max(1) as f32).min(30.0);
        for (i, fl) in fields.iter().enumerate() {
            let on = i == self.field;
            if on {
                gfx.rect(PANEL_X - 6.0, y - 3.0, VIEW_W - PANEL_X - 4.0, row_h - 2.0, [0.35, 0.2, 0.6, 0.7]);
            }
            f.draw(gfx, &fl.label, PANEL_X, y, 15.0, if on { WHITE } else { DIM });
            let mut v = self.field_value(&fl.key);
            let missing = match &fl.kind {
                FieldKind::Choice(o) => !v.is_empty() && !o.is_empty() && !o.contains(&v),
                _ => false,
            };
            if on && (self.time * 2.0).fract() < 0.5 {
                v.push('_');
            }
            let x = PANEL_X + 190.0;
            let mut shown = v.clone();
            while shown.chars().count() > 1 && f.width(gfx, &shown, 16.0) > VIEW_W - x - 20.0 {
                shown.remove(0);
            }
            let col = if missing { [1.0, 0.5, 0.5, 1.0] } else { WHITE };
            f.draw(gfx, &shown, x, y, 16.0, col);
            if on {
                if let FieldKind::Choice(o) = &fl.kind {
                    if !o.is_empty() {
                        let hint = format!("< {} options >", o.len());
                        let w = f.width(gfx, &hint, 13.0);
                        f.draw(gfx, &hint, VIEW_W - w - 16.0, y + 2.0, 13.0, ACCENT);
                    }
                }
            }
            y += row_h;
        }
        let help = "Up/Down field  Left/Right change  type to edit  Enter new page  Ctrl+Up/Down line  Ctrl+Shift+Up/Down move  Ctrl+N new  Ctrl+D copy  Ctrl+Del remove  F1 hide  F5 play  Ctrl+S/Z/Y";
        f.draw(gfx, help, PANEL_X - 4.0, 702.0, 11.0, [0.65, 0.6, 0.8, 1.0]);
    }
}

fn get_mut<'a>(v: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    key.split('.').try_fold(v, |v, k| match k.parse::<usize>() {
        Ok(i) => v.get_mut(i),
        Err(_) => v.get_mut(k),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_paths_set_and_get() {
        let mut v = json!({ "dialogue": [ { "text": ["a"] } ] });
        set(&mut v, "dialogue.0.text.2", json!("c"));
        assert_eq!(get_str(&v, "dialogue.0.text.1"), "");
        assert_eq!(get_str(&v, "dialogue.0.text.2"), "c");
        set(&mut v, "backdrop.color", json!("#FFFFFF"));
        assert_eq!(get_str(&v, "backdrop.color"), "#FFFFFF");
        set(&mut v, "backdrop.color", Value::Null);
        assert!(get(&v, "backdrop.color").is_none());
    }
}
