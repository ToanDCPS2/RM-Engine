//! Convert the base game (the V-Slice `assets/` tree) into RM Engine's `game/` folder, laid out like an RM
//! mod (one folder per thing):
//!
//! ```text
//! game/
//!   mod.json
//!   songs/<id>/        song.json, audio, the song's scripts
//!   characters/<id>/   character.json, its sheets, icon.png, its scripts
//!   stages/<id>/       stage.json, its art (kept at its old relative path), scripts
//!   skins/<id>/        skin.json (the note style) and its art
//!   weeks/<id>.json    story mode weeks
//!   notes/<kind>/      note kind scripts
//!   shared/            images/ sounds/ music/ data/ scripts/ shaders/ videos/ fonts/
//! ```
//!
//! Every asset library (`shared`, `week1`, ...) merges into `shared/` at the
//! same key, so `"week3:philly/train"` is `shared/images/philly/train.png`.
//! Art that moves into a thing's folder gets a root path (`/stages/philly/...`):
//! the converter rewrites every reference to it in data and scripts.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use funkin_core::rmformat::{character::Character, song::Song, stage::Stage, Source};
use funkin_core::vfs;
use serde_json::{json, Value};

/// What the conversion did, for the log and the setup screen.
#[derive(Debug, Default, Clone)]
pub struct ConvertReport {
    pub songs: usize,
    pub characters: usize,
    pub stages: usize,
    pub skins: usize,
    pub weeks: usize,
    pub scripts: usize,
    /// Scripts that came as Mixtape already, from before setup kept the originals.
    pub old_scripts: usize,
    pub files: usize,
    pub bytes: u64,
    /// Things that didn't convert cleanly (the conversion still finishes).
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct ConvertProgress {
    pub done: usize,
    pub total: usize,
}

/// The name of the base game's folder next to the executable.
pub const GAME_DIR: &str = "game";

const KINDS: [&str; 3] = ["images", "sounds", "music"];
/// Top-level folders that aren't asset libraries.
const NOT_LIBS: [&str; 8] = ["data", "songs", "scripts", "shaders", "videos", "images", "sounds", "music"];

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

/// Every file under `root` (through the VFS),
/// as `/`-separated paths relative to it.
fn list_all(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![String::new()];
    while let Some(rel) = stack.pop() {
        let dir = if rel.is_empty() { root.to_owned() } else { root.join(&rel) };
        let Ok(entries) = vfs::read_dir(&dir) else { continue };
        for e in entries {
            let r = if rel.is_empty() { e.name.clone() } else { format!("{rel}/{}", e.name) };
            if e.is_dir {
                stack.push(r);
            } else {
                out.push(r);
            }
        }
    }
    out.sort();
    out
}

fn read_json(root: &Path, rel: &str) -> Option<Value> {
    let t = vfs::read_to_string(&root.join(rel)).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

/// A file of the source, as one of the asset kinds: (kind, library, key with extension).
fn as_asset(rel: &str) -> Option<(&'static str, String, String)> {
    let parts: Vec<&str> = rel.splitn(3, '/').collect();
    for k in KINDS {
        if parts.first() == Some(&k) && parts.len() >= 2 {
            return Some((k, String::new(), rel[k.len() + 1..].to_owned()));
        }
        if parts.len() == 3 && parts[1] == k && !NOT_LIBS.contains(&parts[0]) {
            return Some((k, parts[0].to_owned(), parts[2].to_owned()));
        }
    }
    None
}

struct Converter<'a> {
    src: &'a Path,
    /// The engine the tree's data came from (its defaults go in the RM files).
    source: Source,
    /// For a mod: the base game's images by file name (lower case, no extension) →
    /// their root path, for art the mod uses but doesn't have.
    base_images: HashMap<String, String>,
    files: Vec<String>,
    /// lower-case (kind, key with extension) → source path, in library priority.
    assets: HashMap<(String, String), String>,
    /// lower-case source path → its real spelling.
    lower: HashMap<String, String>,
    /// Asset libraries (`""` is the default one), in shared-namespace priority.
    libs: Vec<String>,
    /// Source files already moved into a thing's folder → their root path.
    taken: HashMap<String, String>,
    /// source path → destination path (relative to game/).
    out: BTreeMap<String, String>,
    /// lower-case image key (no extension) → its new root path (`/characters/bf/BOYFRIEND`).
    moved: HashMap<String, String>,
    /// destination path → contents written by the converter.
    writes: BTreeMap<String, Vec<u8>>,
    /// Source files read and replaced by a write (data files, scripts).
    used: HashSet<String>,
    report: ConvertReport,
}

impl<'a> Converter<'a> {
    fn new(src: &'a Path, overlay: Option<&Path>, source: Source, base_game: bool) -> Self {
        let mut files = list_all(src);
        // Files the official build keeps in its executable (extracted to a
        // folder the VFS serves under the root): part of the base game too.
        if let Some(o) = overlay {
            vfs::set_overlay(src, o);
            let have: HashSet<String> = files.iter().map(|f| f.to_lowercase()).collect();
            for f in list_all(o) {
                if !f.starts_with('.') && !have.contains(&f.to_lowercase()) {
                    files.push(f);
                }
            }
            files.sort();
        }
        // The songs setup leaves out (a mod may well have one of that name).
        if base_game {
            files.retain(|f| !funkin_core::song::is_dropped_asset(f));
        }
        // Library priority for the shared namespace: shared, the default one, then weeks.
        let prio = |lib: &str| match lib {
            "shared" => 0,
            "" => 1,
            _ => 2,
        };
        let mut found: Vec<(i32, String, String, String)> = files.iter().filter_map(|f| as_asset(f).map(|(k, lib, key)| (prio(&lib), k.to_owned(), key, f.clone()))).collect();
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.3.cmp(&b.3)));
        let mut assets = HashMap::new();
        let mut libs: Vec<(i32, String)> = vec![];
        for (p, k, key, f) in found {
            if let Some((_, lib, _)) = as_asset(&f) {
                if !libs.iter().any(|(_, l)| *l == lib) {
                    libs.push((p, lib));
                }
            }
            assets.entry((k, key.to_lowercase())).or_insert(f);
        }
        libs.sort();
        let lower = files.iter().map(|f| (f.to_lowercase(), f.clone())).collect();
        Self {
            src,
            source,
            base_images: HashMap::new(),
            files,
            assets,
            lower,
            libs: libs.into_iter().map(|(_, l)| l).collect(),
            taken: HashMap::new(),
            out: BTreeMap::new(),
            moved: HashMap::new(),
            writes: BTreeMap::new(),
            used: HashSet::new(),
            report: ConvertReport::default(),
        }
    }

    /// Strip a `lib:` prefix.
    fn key(spec: &str) -> String {
        spec.split_once(':').map_or(spec, |(_, k)| k).trim_start_matches('/').to_owned()
    }

    /// Move an image (and its sheet, or its Animate folder) into `folder`,
    /// at `name` (no extension). Returns the root path to write in data, or
    /// `None` when there's no such image. An image already moved keeps its
    /// first place (its root path is returned).
    fn take_image(&mut self, spec: &str, folder: &str, name: &str, lib: Option<&str>) -> Option<String> {
        // The base game's own, by its place there.
        if spec.starts_with("/characters/") {
            return Some(spec.to_owned());
        }
        let key = Self::key(spec);
        let lk = key.to_lowercase();
        // The library it's in: the one named, the thing's own, then shared priority.
        let named = spec.split_once(':').map(|(l, _)| if l == "default" || l == "preload" { "" } else { l });
        let mut order: Vec<String> = named.into_iter().chain(lib).map(str::to_owned).collect();
        order.extend(self.libs.iter().cloned());
        let base_of = |l: &str| if l.is_empty() { "images/".to_owned() } else { format!("{}/images/", l.to_lowercase()) };
        let found = order.iter().find_map(|l| {
            let b = base_of(l);
            let file = format!("{b}{lk}.png");
            let dir = format!("{b}{lk}/");
            (self.lower.contains_key(&file) || self.lower.keys().any(|k| k.starts_with(&dir))).then_some(b)
        });
        let Some(found) = found else {
            // Not in the mod: the base game's art of that name, where it now lives.
            let name = lk.rsplit('/').next().unwrap_or(&lk);
            return self.base_images.get(name).cloned();
        };
        let first = format!("{found}{lk}.png");
        if let Some(root) = self.taken.get(&first).or_else(|| self.taken.get(&format!("{found}{lk}/"))) {
            return Some(root.clone());
        }
        let mut srcs: Vec<(String, String)> = vec![];
        for ext in ["png", "xml", "txt", "json"] {
            if let Some(s) = self.lower.get(&format!("{found}{lk}.{ext}")) {
                srcs.push((s.clone(), format!("{folder}/{name}.{ext}")));
            }
        }
        // An Animate atlas folder: its files keep their place below it.
        let dir = format!("{found}{lk}/");
        for (l, s) in &self.lower {
            if let Some(below) = l.strip_prefix(&dir) {
                let real_below = &s[s.len() - below.len()..];
                srcs.push((s.clone(), format!("{folder}/{name}/{real_below}")));
            }
        }
        for (s, d) in srcs {
            self.out.entry(s).or_insert(d);
        }
        let root = format!("/{folder}/{name}");
        self.taken.insert(first, root.clone());
        self.taken.insert(dir, root.clone());
        self.moved.entry(lk).or_insert_with(|| root.clone());
        Some(root)
    }

    fn write_json(&mut self, dst: &str, v: &Value) {
        let text = serde_json::to_string_pretty(v).unwrap_or_default();
        self.writes.insert(dst.to_owned(), text.into_bytes());
    }

    fn songs(&mut self) {
        let reg = funkin_core::song::SongRegistry::new(self.src);
        for id in reg.list_song_ids() {
            let song = match reg.load_song(&id) {
                Ok(s) => s,
                Err(e) => {
                    self.report.notes.push(format!("song {id}: {e}"));
                    continue;
                }
            };
            let mut parts = vec![];
            if let Some(d) = song.variations.get("default") {
                parts.push((d.metadata.clone(), d.chart.clone()));
            }
            for (k, v) in &song.variations {
                if k != "default" {
                    parts.push((v.metadata.clone(), v.chart.clone()));
                }
            }
            match Song::from_vslice(&parts, self.source) {
                Ok(s) => {
                    self.writes.insert(format!("songs/{id}/song.json"), s.to_pretty().into_bytes());
                    self.report.songs += 1;
                }
                Err(e) => self.report.notes.push(format!("song {id}: {e}")),
            }
            // Its charts and metadata are in song.json; anything else in the
            // folder (subtitles) moves next to it.
            let dir = format!("data/songs/{id}/").to_lowercase();
            for f in self.files.clone() {
                let l = f.to_lowercase();
                let Some(below) = l.strip_prefix(&dir) else { continue };
                let name = below.rsplit('/').next().unwrap_or(below);
                if !below.contains('/') && name.ends_with(".json") && (name.contains("-chart") || name.contains("-metadata")) {
                    self.used.insert(f);
                } else {
                    let real = &f[dir.len()..];
                    self.out.insert(f.clone(), format!("songs/{id}/{real}"));
                }
            }
        }
        // Audio: songs/<id>/<file> stays where it is.
        for f in self.files.clone() {
            if f.to_lowercase().starts_with("songs/") {
                self.out.insert(f.clone(), f);
            }
        }
    }

    fn characters(&mut self) {
        let list: Vec<String> = self.files.iter().filter(|f| f.to_lowercase().starts_with("data/characters/") && f.ends_with(".json")).cloned().collect();
        for f in list {
            let id = f["data/characters/".len()..f.len() - 5].to_owned();
            let Some(v) = read_json(self.src, &f) else {
                self.report.notes.push(format!("character {id}: not readable JSON"));
                continue;
            };
            let mut c = match Character::from_vslice(&v, self.source) {
                Ok(c) => c,
                Err(e) => {
                    self.report.notes.push(format!("character {id}: {e}"));
                    continue;
                }
            };
            let folder = format!("characters/{id}");
            for sh in &mut c.sheets {
                let key = Self::key(&sh.image);
                let name = key.strip_prefix("characters/").unwrap_or(&key).to_owned();
                match self.take_image(&sh.image, &folder, &name, None) {
                    // Its own art is written by its name; another's by root path.
                    Some(root) if root == format!("/{folder}/{name}") => sh.image = name,
                    Some(root) => sh.image = root,
                    None => self.report.notes.push(format!("character {id}: no image {}", sh.image)),
                }
            }
            // Its health icon, if the icon is named after it.
            let icon_id = c.icon.as_ref().and_then(|i| i.image.clone()).unwrap_or_else(|| id.clone());
            if icon_id == id {
                // An animated icon's sheet comes with it.
                self.take_image(&format!("icons/icon-{id}"), &folder, "icon", None);
            }
            self.writes.insert(format!("{folder}/character.json"), c.to_pretty().into_bytes());
            self.used.insert(f);
            self.report.characters += 1;
        }
    }

    fn stages(&mut self) {
        let list: Vec<String> = self.files.iter().filter(|f| f.to_lowercase().starts_with("data/stages/") && f.ends_with(".json")).cloned().collect();
        for f in list {
            let id = f["data/stages/".len()..f.len() - 5].to_owned();
            let Some(v) = read_json(self.src, &f) else {
                self.report.notes.push(format!("stage {id}: not readable JSON"));
                continue;
            };
            let mut s = match Stage::from_vslice(&v, self.source) {
                Ok(s) => s,
                Err(e) => {
                    self.report.notes.push(format!("stage {id}: {e}"));
                    continue;
                }
            };
            let folder = format!("stages/{id}");
            let lib = s.library.clone();
            for l in &mut s.layers {
                for it in &mut l.items {
                    let Some(img) = it.image.clone() else { continue };
                    let key = Self::key(&img);
                    match self.take_image(&img, &folder, &key, lib.as_deref()) {
                        Some(root) if root == format!("/{folder}/{key}") => it.image = Some(key),
                        Some(root) => it.image = Some(root),
                        None => self.report.notes.push(format!("stage {id}: no image {img}")),
                    }
                }
            }
            // Its art now sits in its own folder.
            s.library = None;
            self.writes.insert(format!("{folder}/stage.json"), s.to_pretty().into_bytes());
            self.used.insert(f);
            self.report.stages += 1;
        }
    }

    /// Note styles: every image an `assetPath` names moves into the skin's folder.
    fn skins(&mut self) {
        let list: Vec<String> = self.files.iter().filter(|f| f.to_lowercase().starts_with("data/notestyles/") && f.ends_with(".json")).cloned().collect();
        for f in list {
            let id = f["data/notestyles/".len()..f.len() - 5].to_owned();
            let Some(mut v) = read_json(self.src, &f) else { continue };
            let folder = format!("skins/{id}");
            let mut paths = vec![];
            collect_asset_paths(&v, &mut paths);
            let mut map = HashMap::new();
            for p in paths {
                let key = Self::key(&p);
                if key.is_empty() {
                    continue;
                }
                if let Some(root) = self.take_image(&p, &folder, &key, None) {
                    map.insert(p, root);
                }
            }
            rewrite_strings(&mut v, &|s| map.get(s).cloned());
            self.write_json(&format!("{folder}/skin.json"), &v);
            self.used.insert(f);
            self.report.skins += 1;
        }
    }

    fn weeks(&mut self) {
        let list: Vec<String> = self.files.iter().filter(|f| f.to_lowercase().starts_with("data/levels/") && f.ends_with(".json")).cloned().collect();
        for f in list {
            let id = f["data/levels/".len()..f.len() - 5].to_owned();
            if let Some(v) = read_json(self.src, &f) {
                self.write_json(&format!("weeks/{id}.json"), &v);
                self.used.insert(f);
                self.report.weeks += 1;
            }
        }
    }

    /// Where a script goes: next to the thing it belongs to, else `shared/scripts/`.
    fn script_dest(&self, rel: &str, songs: &HashSet<String>) -> String {
        let below = &rel["scripts/".len()..];
        let stem_of = |p: &str| p.rsplit('/').next().unwrap_or(p).split('.').next().unwrap_or("").to_owned();
        let (group, rest) = below.split_once('/').unwrap_or(("", below));
        let stem = stem_of(rest);
        let exists = |p: String| self.writes.contains_key(&p);
        let to = match group {
            "songs" => songs.iter().filter(|s| stem == **s || stem.starts_with(&format!("{s}-"))).max_by_key(|s| s.len()).map(|s| format!("songs/{s}/{stem}.tape")),
            "characters" if !rest.contains('/') && exists(format!("characters/{stem}/character.json")) => Some(format!("characters/{stem}/{stem}.tape")),
            "stages" if !rest.contains('/') && exists(format!("stages/{stem}/stage.json")) => Some(format!("stages/{stem}/{stem}.tape")),
            "notekinds" if !rest.contains('/') => Some(format!("notes/{stem}/{stem}.tape")),
            _ => None,
        };
        to.unwrap_or_else(|| {
            let p = format!("shared/scripts/{below}");
            match p.strip_suffix(".hxc") {
                Some(s) => format!("{s}.tape"),
                None => p,
            }
        })
    }

    fn scripts(&mut self) {
        let mut sources = vec![];
        let songs: HashSet<String> = self.writes.keys().filter_map(|k| k.strip_prefix("songs/").and_then(|r| r.strip_suffix("/song.json")).map(str::to_owned)).collect();
        let list: Vec<String> = self.files.iter().filter(|f| f.to_lowercase().starts_with("scripts/")).cloned().collect();
        for f in list {
            let dst = self.script_dest(&f, &songs);
            if f.ends_with(".tape") {
                // Already Mixtape: read it so its paths can be rewritten.
                if let Ok(t) = vfs::read(&self.src.join(&f)) {
                    self.writes.insert(dst, t);
                    self.used.insert(f);
                    self.report.scripts += 1;
                    self.report.old_scripts += 1;
                }
                continue;
            }
            if !f.ends_with(".hxc") {
                self.out.insert(f.clone(), dst);
                continue;
            }
            let Ok(src) = vfs::read_to_string(&self.src.join(&f)) else { continue };
            self.used.insert(f.clone());
            sources.push((f, dst, src));
        }
        let list: Vec<(String, String)> = sources.iter().map(|(f, _, s)| (f.clone(), s.clone())).collect();
        for ((f, dst, src), tape) in sources.into_iter().zip(crate::game_scripts::translate(&list)) {
            match tape {
                Ok(t) => {
                    if let Some(why) = t.kept {
                        self.report.notes.push(format!("{f}: not fully in the Mixtape API yet: {why}"));
                    }
                    self.writes.insert(dst, t.tape.into_bytes());
                    self.report.scripts += 1;
                }
                Err(e) => {
                    // Kept for a later version to convert; nothing runs it.
                    self.report.notes.push(format!("{f}: {e}"));
                    self.writes.insert(dst.trim_end_matches(".tape").to_owned() + ".hxc", src.into_bytes());
                }
            }
        }
    }

    /// Every other file: assets into `shared/<kind>/<key>`, data into
    /// `shared/data/`, the rest under `shared/`.
    fn rest(&mut self) {
        for f in self.files.clone() {
            if self.used.contains(&f) || self.out.contains_key(&f) {
                continue;
            }
            // A mod's own root files (its metadata, icon and report) stay at the root.
            let l = f.to_lowercase();
            if !l.contains('/') && (l.starts_with("_polymod") || l == "pack.json" || l == "conversion-report.txt") {
                self.out.insert(f.clone(), f);
                continue;
            }
            // A sheet's frame list without its picture is for the other engine's
            // picture (a Psych mod's `NOTE_assets.xml` for Psych's own arrows):
            // with this engine's picture its frames would cut the wrong parts.
            if l.ends_with(".xml") && as_asset(&f).is_some_and(|(k, _, _)| k == "images") {
                let png = format!("{}.png", &l[..l.len() - 4]);
                if !self.lower.contains_key(&png) {
                    self.report.notes.push(format!("{f}: a frame list without its picture; left out"));
                    continue;
                }
            }
            let dst = if let Some((k, _, key)) = as_asset(&f) {
                // The highest-priority library's copy wins the shared key.
                let winner = self.assets.get(&(k.to_owned(), key.to_lowercase()));
                if winner != Some(&f) {
                    // (A second copy of the same file is no loss.)
                    let read = |p: &String| vfs::read(&self.src.join(p)).ok();
                    if winner.is_some_and(|w| read(w).is_some_and(|b| Some(b) == read(&f))) {
                        continue;
                    }
                    if k == "images" && key.ends_with(".png") {
                        self.report.notes.push(format!("{f}: no stage or character uses it, and another library has a file of that name; left out"));
                        continue;
                    }
                    self.report.notes.push(format!("{f}: another library's file has the same name; left out"));
                    continue;
                }
                format!("shared/{k}/{key}")
            } else if let Some(r) = f.strip_prefix("data/") {
                format!("shared/data/{r}")
            } else if let Some(r) = f.strip_prefix("shaders/") {
                format!("shared/shaders/{r}")
            } else if let Some(r) = f.strip_prefix("videos/") {
                format!("shared/videos/{r}")
            } else if let Some(r) = f.strip_prefix("fonts/") {
                format!("shared/fonts/{r}")
            } else {
                format!("shared/misc/{f}")
            };
            self.out.insert(f, dst);
        }
    }

    /// Point every reference to moved art at its new place: data files and scripts.
    fn rewrite_refs(&mut self) {
        let moved = self.moved.clone();
        // Where moved files went (lowercase, no extension), to check a path
        // inside a moved folder really moved with it.
        let placed: HashSet<String> = self.out.values().map(|d| d.rsplit_once('.').map_or(d.as_str(), |(p, _)| p).to_lowercase()).collect();
        let lookup = |s: &str| -> Option<String> {
            if s.starts_with('/') || s.len() < 3 {
                return None;
            }
            let key = s.split_once(':').map_or(s, |(_, k)| k).to_lowercase();
            if let Some(r) = moved.get(&key) {
                return Some(r.clone());
            }
            // A file inside a moved Animate folder (Otis's muzzle flashes sit
            // in `characters/otis/`, which moved whole into his folder).
            let mut at = key.len();
            while let Some(i) = key[..at].rfind('/') {
                if let Some(root) = moved.get(&key[..i]) {
                    let real = s.split_once(':').map_or(s, |(_, k)| k);
                    let new = format!("{root}{}", &real[i..]);
                    if placed.contains(&new[1..].to_lowercase()) {
                        return Some(new);
                    }
                    return None;
                }
                at = i;
            }
            None
        };
        let keys: Vec<String> = self.writes.keys().cloned().collect();
        for k in keys {
            let data = self.writes.get(&k).cloned().unwrap_or_default();
            if k.ends_with(".json") && (k.starts_with("weeks/") || k.starts_with("shared/data/")) {
                if let Ok(mut v) = serde_json::from_slice::<Value>(&data) {
                    if rewrite_strings(&mut v, &lookup) {
                        self.write_json(&k, &v);
                    }
                }
            } else if k.ends_with(".tape") {
                if let Ok(text) = String::from_utf8(data) {
                    let new = rewrite_literals(&text, &lookup);
                    if new != text {
                        self.writes.insert(k, new.into_bytes());
                    }
                }
            }
        }
        // Copied data files that name moved art become writes too.
        let copied: Vec<(String, String)> = self.out.iter().filter(|(_, d)| d.starts_with("shared/data/") && d.ends_with(".json")).map(|(s, d)| (s.clone(), d.clone())).collect();
        for (s, d) in copied {
            let Some(mut v) = read_json(self.src, &s) else { continue };
            if rewrite_strings(&mut v, &lookup) {
                self.out.remove(&s);
                self.write_json(&d, &v);
            }
        }
    }
}

fn collect_asset_paths(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                if k == "assetPath" {
                    if let Some(s) = x.as_str() {
                        out.push(s.to_owned());
                    }
                }
                collect_asset_paths(x, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_asset_paths(x, out)),
        _ => {}
    }
}

/// Replace every string `f` maps; true if anything changed.
fn rewrite_strings(v: &mut Value, f: &dyn Fn(&str) -> Option<String>) -> bool {
    match v {
        Value::String(s) => match f(s) {
            Some(n) => {
                *s = n;
                true
            }
            None => false,
        },
        Value::Object(m) => m.values_mut().fold(false, |acc, x| rewrite_strings(x, f) | acc),
        Value::Array(a) => a.iter_mut().fold(false, |acc, x| rewrite_strings(x, f) | acc),
        _ => false,
    }
}

/// Replace whole string literals (`"..."` or `'...'`) in script source.
pub(crate) fn rewrite_literals(src: &str, f: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(i) = rest.find(['"', '\'']) {
        let q = rest.as_bytes()[i] as char;
        out.push_str(&rest[..=i]);
        rest = &rest[i + 1..];
        match rest.find([q, '\n']) {
            Some(j) if rest.as_bytes()[j] as char == q && !rest[..j].contains('\\') && !rest[..j].contains('{') => {
                // A name with no folder (`"stageback"`) could be anything (a
                // prop's name): only rewritten when an image loader takes it.
                let lit = &rest[..j];
                let mut from = out.len().saturating_sub(48);
                while !out.is_char_boundary(from) {
                    from += 1;
                }
                let before = &out[from..out.len() - 1];
                let call = before.rsplit_once('(').map(|(c, args)| (c, args)).filter(|(_, args)| args.trim().is_empty() || args.trim_end().ends_with(','));
                let loader = call.is_some_and(|(c, _)| {
                    let c = c.to_lowercase();
                    ["image", "atlas", "sparrow", "graphic", "texture", "frames", "load", "tiled"].iter().any(|w| c.ends_with(w) || c.ends_with(&format!("{w}s")))
                });
                match (lit.contains('/') || loader).then(|| f(lit)).flatten() {
                    Some(n) => out.push_str(&n),
                    None => out.push_str(&rest[..j]),
                }
                out.push(q);
                rest = &rest[j + 1..];
            }
            _ => {}
        }
    }
    out.push_str(rest);
    out
}

/// Convert the base game at `src` into
/// `dst` (normally `game/` next to the executable). `extra` adds files from
/// outside the tree (the fonts taken from the original executable) as
/// (destination, source on disk). The folder is built under a temporary name
/// and swapped in when complete, so a failed conversion leaves nothing half done.
pub fn convert_base(src: &Path, overlay: Option<&Path>, dst: &Path, extra: &[(String, PathBuf)], progress: impl FnMut(ConvertProgress)) -> io::Result<ConvertReport> {
    let meta = json!({
        "id": "funkin",
        "title": "Friday Night Funkin'",
        "authors": ["The Funkin' Crew"],
        "base_game": true,
        "converted_by": format!("RM Engine {}", env!("CARGO_PKG_VERSION")),
    });
    convert_tree(src, overlay, dst, Source::VSlice, &meta, extra, &[], progress)
}

/// Convert a V-Slice-shaped tree at `src` into an RM folder at `dst`, with
/// `source`'s defaults in the RM files (a Psych or Codename mod's data goes
/// through the importer's reader first). `meta` becomes `mod.json`; `writes`
/// adds files the caller made (converted scripts, at their RM place), whose
/// art paths are pointed at the art's new place like the tree's own.
#[allow(clippy::too_many_arguments)]
pub fn convert_tree(src: &Path, overlay: Option<&Path>, dst: &Path, source: Source, meta: &Value, extra: &[(String, PathBuf)], writes: &[(String, Vec<u8>)], progress: impl FnMut(ConvertProgress)) -> io::Result<ConvertReport> {
    convert_mod_tree(src, overlay, None, dst, source, meta, extra, writes, progress)
}

/// `convert_tree` for a mod: art it uses but doesn't have is found in the
/// converted base game at `base` (`game/`) and named by its root path there.
#[allow(clippy::too_many_arguments)]
pub fn convert_mod_tree(src: &Path, overlay: Option<&Path>, base: Option<&Path>, dst: &Path, source: Source, meta: &Value, extra: &[(String, PathBuf)], writes: &[(String, Vec<u8>)], mut progress: impl FnMut(ConvertProgress)) -> io::Result<ConvertReport> {
    let mut c = Converter::new(src, overlay, source, meta["base_game"] == true);
    if let Some(base) = base {
        // Characters' and stages' own art first, then the shared images.
        let mut files = list_all(base);
        files.sort_by_key(|f| (!(f.starts_with("characters/") || f.starts_with("stages/")), f.clone()));
        for f in files {
            if let Some(stem) = f.strip_suffix(".png") {
                let name = stem.rsplit('/').next().unwrap_or(stem).to_lowercase();
                c.base_images.entry(name).or_insert_with(|| format!("/{stem}"));
            }
        }
    }
    if c.files.is_empty() && writes.is_empty() {
        return Err(bad(format!("{} holds no files", src.display())));
    }
    c.songs();
    c.characters();
    c.stages();
    c.skins();
    c.weeks();
    c.scripts();
    c.rest();
    for (d, data) in writes {
        if d.ends_with(".tape") {
            c.report.scripts += 1;
        }
        c.writes.insert(d.clone(), data.clone());
    }
    c.rewrite_refs();
    let mut meta = meta.clone();
    if meta["base_game"] == true && c.report.old_scripts == 0 {
        meta["script_version"] = json!(crate::game_scripts::VERSION);
    }
    c.writes.insert("mod.json".into(), serde_json::to_string_pretty(&meta).unwrap_or_default().into_bytes());

    let tmp = dst.with_file_name(format!("{}.converting", dst.file_name().and_then(|n| n.to_str()).unwrap_or(GAME_DIR)));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    let total = c.out.len() + c.writes.len() + extra.len();
    let mut done = 0;
    let put = |rel: &str, data: &[u8]| -> io::Result<()> {
        let p = tmp.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d)?;
        }
        fs::write(&p, data)
    };
    for (s, d) in &c.out {
        if c.writes.contains_key(d) {
            continue;
        }
        let data = vfs::read(&src.join(s)).map_err(|e| bad(format!("{s}: {e}")))?;
        c.report.bytes += data.len() as u64;
        put(d, &data)?;
        done += 1;
        if done % 64 == 0 {
            progress(ConvertProgress { done, total });
        }
    }
    for (d, data) in &c.writes {
        c.report.bytes += data.len() as u64;
        put(d, data)?;
        done += 1;
    }
    for (d, s) in extra {
        let data = fs::read(s)?;
        c.report.bytes += data.len() as u64;
        put(d, &data)?;
        done += 1;
    }
    progress(ConvertProgress { done: total, total });
    c.report.files = done;
    let mut notes = c.report.notes.join("\n");
    notes.push('\n');
    // What an earlier step (the Psych or Codename importer) had to say comes first.
    if let Some(first) = c.files.iter().find(|f| f.eq_ignore_ascii_case("conversion-report.txt")).and_then(|f| vfs::read(&src.join(f)).ok()) {
        notes = format!("{}\nLaying out the files:\n{notes}", String::from_utf8_lossy(&first));
    }
    put("conversion-report.txt", notes.as_bytes())?;
    if dst.exists() {
        let old = dst.with_file_name(format!("{}.old", dst.file_name().and_then(|n| n.to_str()).unwrap_or(GAME_DIR)));
        if old.exists() {
            fs::remove_dir_all(&old)?;
        }
        fs::rename(dst, &old)?;
        fs::rename(&tmp, dst)?;
        let _ = fs::remove_dir_all(&old);
    } else {
        fs::rename(&tmp, dst)?;
    }
    Ok(c.report)
}

/// Is `dir` a converted base game folder?
pub fn is_game_dir(dir: &Path) -> bool {
    dir.join("mod.json").is_file() && dir.join("songs").is_dir() && dir.join("shared").is_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals() {
        let f = |s: &str| (s == "philly/train").then(|| "/stages/philly/philly/train".to_owned());
        assert_eq!(rewrite_literals(r#"a = "philly/train"; b = 'philly/train'; c = "x{y}""#, &f), r#"a = "/stages/philly/philly/train"; b = '/stages/philly/philly/train'; c = "x{y}""#);
        let g = |s: &str| (s == "pile").then(|| "/stages/x/pile".to_owned());
        assert_eq!(rewrite_literals(r#"getNamedProp("pile"); Paths::image("pile"); load(Paths.image('pile', 'week3'))"#, &g), r#"getNamedProp("pile"); Paths::image("/stages/x/pile"); load(Paths.image('/stages/x/pile', 'week3'))"#);
    }

    #[test]
    fn asset_kinds() {
        assert_eq!(as_asset("week3/images/philly/train.png"), Some(("images", "week3".into(), "philly/train.png".into())));
        assert_eq!(as_asset("images/icons/icon-bf.png"), Some(("images", String::new(), "icons/icon-bf.png".into())));
        assert_eq!(as_asset("data/songs/x.json"), None);
    }
}
