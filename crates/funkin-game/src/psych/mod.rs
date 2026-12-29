//! Psych Engine mod → RM Engine mod converter.
//!
//! Makes a second mod folder next to the Psych one with what's needed to
//! play its songs here: charts and audio, characters, stages (Psych 1.0
//! JSON objects or the layout of a Lua stage), story weeks, and replaced
//! menu art (title logo and girlfriend, main menu buttons), and Lua scripts
//! (translated to Mixtape by `lua2tape`, see [`lua`]). HScript, shaders and
//! what the Lua translation can't do are left out; `conversion-report.txt`
//! in the new mod lists it.
//!
//! Psych places a character's top-left at the stage slot plus its
//! `position`; V-Slice centres the feet on the slot. The converted stage
//! moves each slot by the gap between the two engines' base stages
//! ([`SLOT_SHIFT`]), so the base game's own characters still stand where
//! Psych would put them, and a converted character's `position`, scale and
//! hitbox are baked into its animation offsets against that shift.

pub(crate) mod chart;
pub(crate) mod character;
pub(crate) mod hscript;
pub mod loose;
mod lua;
pub(crate) mod menus;
mod settings;
pub(crate) mod stage;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use serde_json::Value;

pub(crate) use chart::{num, text};

/// V-Slice `mainStage` slot minus Psych `stage.json` slot (bf, dad, gf).
pub const SLOT_SHIFT: [[f64; 2]; 3] = [[219.5, 785.0], [235.0, 785.0], [351.5, 657.0]];

/// Which side of the song a character is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Player = 0,
    Opponent = 1,
    Girlfriend = 2,
}

/// Shared with the menu while a conversion runs on another thread.
#[derive(Default)]
pub struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
    label: Mutex<String>,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Ordering::Relaxed).max(1);
        (self.done.load(Ordering::Relaxed) as f32 / t as f32).min(1.0)
    }

    pub fn label(&self) -> String {
        self.label.lock().map(|l| l.clone()).unwrap_or_default()
    }

    pub(crate) fn set(&self, label: impl Into<String>) {
        if let Ok(mut l) = self.label.lock() {
            *l = label.into();
        }
    }

    pub(crate) fn add_total(&self, n: usize) {
        self.total.fetch_add(n, Ordering::Relaxed);
    }

    pub(crate) fn tick(&self) {
        self.done.fetch_add(1, Ordering::Relaxed);
    }
}

/// What a finished conversion made.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// The new mod's folder.
    pub dir: PathBuf,
    pub songs: usize,
    pub characters: usize,
    pub stages: usize,
    pub weeks: usize,
    /// Scripts translated to Mixtape.
    pub scripts: usize,
    /// What it was converted from ("Psych Engine", "V-Slice").
    pub from: &'static str,
    /// The mod's own mistakes found (the report lists them).
    pub mod_bugs: usize,
    /// Lines of `conversion-report.txt` worth showing.
    pub notes: Vec<String>,
}

/// A Psych mod folder: `pack.json`, or the folders only Psych mods have.
pub fn is_psych_mod(dir: &Path) -> bool {
    if dir.join("_polymod_meta.json").is_file() {
        return false;
    }
    if dir.join("pack.json").is_file() || dir.join("weeks").is_dir() || (dir.join("characters").is_dir() && dir.join("stages").is_dir()) {
        return true;
    }
    // Script-only mods (a global `scripts/*.lua`, custom events or note types).
    let has_lua = |d: &str| fs::read_dir(dir.join(d)).map(|rd| rd.flatten().any(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lua")))).unwrap_or(false);
    has_lua("scripts") || has_lua("custom_events") || has_lua("custom_notetypes")
}

/// `pack.json` text with the trailing commas Psych's parser allows removed.
pub fn tolerant_json(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}');
    if serde_json::from_str::<Value>(text).is_ok() { text.to_owned() } else { strip_trailing_commas(text) }
}

/// `Paths.formatToSongPath`.
pub fn song_path(name: &str) -> String {
    let dash = |c: char| if c.is_whitespace() || matches!(c, '~' | '&' | ';' | ':' | '<' | '>' | '#') { '-' } else { c };
    // Psych drops the first seven; the rest can't be in a file name.
    name.trim().to_lowercase().chars().map(dash).filter(|c| !matches!(c, '.' | ',' | '\'' | '"' | '%' | '?' | '!' | '\\' | '/' | '*' | '|')).collect()
}

/// Read a JSON file, tolerating a BOM and trailing commas Psych's parser allows.
pub(crate) fn read_json(path: &Path) -> Option<Value> {
    let text = fs::read_to_string(path).ok()?;
    parse_json(&text).ok()
}

/// JSON as loosely as Psych reads it: a BOM, comments, and trailing or missing commas.
pub(crate) fn parse_json(text: &str) -> Result<Value, String> {
    let text = text.trim_start_matches('\u{feff}');
    serde_json::from_str(text).or_else(|e| serde_json::from_str(&strip_trailing_commas(&add_missing_commas(&strip_comments(text)))).map_err(|_| e.to_string()))
}

/// A comma wherever one value ends and another starts without one.
fn add_missing_commas(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let mut it = s.chars().peekable();
    let mut ended = false;
    while let Some(c) = it.next() {
        if c.is_whitespace() {
            out.push(c);
            continue;
        }
        let word = |c: char| c.is_alphanumeric() || matches!(c, '-' | '+' | '.' | '_');
        if ended && (matches!(c, '"' | '{' | '[') || word(c)) {
            out.push(',');
        }
        out.push(c);
        ended = match c {
            '"' => {
                while let Some(c) = it.next() {
                    out.push(c);
                    match c {
                        '\\' => out.extend(it.next()),
                        '"' => break,
                        _ => {}
                    }
                }
                true
            }
            '}' | ']' => true,
            c if word(c) => {
                while let Some(c) = it.next_if(|c| word(*c)) {
                    out.push(c);
                }
                true
            }
            _ => false,
        };
    }
    out
}

/// JSON without `//` and `/* */` comments (Psych reads files that have them).
fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    let mut in_str = false;
    while let Some(c) = it.next() {
        match (in_str, c, it.peek()) {
            (true, '\\', _) => {
                out.push(c);
                out.extend(it.next());
                continue;
            }
            (_, '"', _) => in_str = !in_str,
            (false, '/', Some('/')) => {
                while it.peek().is_some_and(|c| *c != '\n') {
                    it.next();
                }
                continue;
            }
            (false, '/', Some('*')) => {
                it.next();
                let mut last = ' ';
                for c in it.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

fn strip_trailing_commas(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_str = false;
    let mut esc = false;
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if in_str {
            esc = !esc && c == '\\';
            if c == '"' && !esc {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
        } else if c == ',' && chars[i + 1..].iter().find(|c| !c.is_whitespace()).is_some_and(|n| *n == '}' || *n == ']') {
            continue;
        }
        if c != '\\' {
            esc = false;
        }
        out.push(c);
    }
    out
}

pub(crate) fn write_json(path: &Path, v: &Value) -> Result<(), String> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(p) = to.parent() {
        fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    fs::copy(from, to).map(|_| ()).map_err(|e| format!("{}: {e}", from.display()))
}

/// Every file under `dir`, as paths relative to it ('/'-separated).
pub(crate) fn walk(dir: &Path) -> Vec<String> {
    fn go(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            if p.is_dir() {
                go(base, &p, out);
            } else if let Ok(rel) = p.strip_prefix(base) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = vec![];
    go(dir, dir, &mut out);
    out
}

/// The names (no extension) of the files in a folder.
fn stems(dir: &Path) -> Vec<String> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    files.filter_map(|e| Some(e.path().file_stem()?.to_string_lossy().into_owned())).collect()
}

/// A name as its file has it, capitals and all.
fn real_case(name: &mut Option<String>, files: &[String]) {
    let Some(n) = name else { return };
    if !files.contains(n) {
        if let Some(f) = files.iter().find(|f| f.to_lowercase() == n.to_lowercase()) {
            *n = f.clone();
        }
    }
}

pub(crate) fn json_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
        .collect();
    out.sort();
    out
}

/// The conversion's working state.
pub(crate) struct Ctx<'a> {
    pub src: &'a Path,
    pub out: PathBuf,
    /// The base game's asset root (read only).
    pub base: &'a Path,
    pub title: String,
    /// Image keys (no extension) the Psych mod supplies.
    pub mod_images: HashSet<String>,
    /// Character ids written to `data/characters`.
    pub characters: BTreeMap<String, character::Converted>,
    /// Report lines, by section.
    pub report: BTreeMap<&'static str, BTreeSet<String>>,
    /// The mod has Lua scripts: charts keep the events they might handle.
    pub lua_events: bool,
    /// Its scripts move the camera: every section takes it back, as in Psych.
    pub lua_camera: bool,
    /// V-Slice events its scripts copy, which the engine has itself (see [`hscript::copied_events`]).
    pub copied_events: BTreeSet<&'static str>,
    /// Characters whose sprite is one of Psych's own base-game sheets that the
    /// V-Slice game no longer has: the base game's own character stands in.
    pub stand_ins: HashMap<String, &'static str>,
    /// The Freeplay album for songs that don't come with one.
    pub album: &'static str,
    /// Files made for the RM mod directly (converted scripts), at their RM place.
    pub rm_writes: Vec<(String, Vec<u8>)>,
}

impl Ctx<'_> {
    pub fn note(&mut self, section: &'static str, line: impl Into<String>) {
        self.report.entry(section).or_default().insert(line.into());
    }

    /// A base game file (`shared/images/x.png`, ...).
    /// A base game file by its V-Slice path, found where the converted base game
    /// (`game/`) keeps it now.
    pub fn base_file(&self, rel: &str) -> Option<PathBuf> {
        let p = self.base.join(rel);
        if funkin_core::vfs::is_file(&p) {
            return Some(p);
        }
        let l = rel.to_lowercase();
        let moved = if let Some(id) = l.strip_prefix("data/characters/").and_then(|r| r.strip_suffix(".json")) {
            Some(format!("characters/{id}/character.json"))
        } else if let Some(r) = l.strip_prefix("data/levels/") {
            Some(format!("weeks/{r}"))
        } else if l.starts_with("music/") || l.starts_with("sounds/") || l.starts_with("images/") {
            Some(format!("shared/{rel}"))
        } else {
            // `<library>/images/<key>` → the shared images, then by file name anywhere.
            l.split_once("/images/").map(|(_, k)| format!("shared/images/{k}"))
        };
        if let Some(m) = moved {
            let p = self.base.join(&m);
            if funkin_core::vfs::is_file(&p) {
                return Some(p);
            }
        }
        // An image or sheet by its file name: a character's or stage's own art now.
        if l.contains("images/") {
            let name = l.rsplit('/').next().unwrap_or(&l).to_owned();
            // (A character's sheet is no story menu prop that shares its name.)
            let character = l.contains("images/characters/");
            return base_index(self.base).get(&name).filter(|p| !character || p.starts_with(self.base.join("characters"))).cloned();
        }
        None
    }

    /// The Psych mod's image `key` with `ext`, if it has one.
    pub fn mod_image(&self, key: &str, ext: &str) -> Option<PathBuf> {
        let p = self.src.join("images").join(format!("{key}.{ext}"));
        p.is_file().then_some(p)
    }

    /// An image (with `ext`) from the mod, else from the base game: the
    /// stage `directory` library, then `shared`, then the root.
    pub fn any_image(&self, key: &str, ext: &str, library: Option<&str>) -> Option<PathBuf> {
        self.mod_image(key, ext).or_else(|| {
            library.into_iter().chain(["shared", ""]).find_map(|l| {
                let rel = if l.is_empty() { format!("images/{key}.{ext}") } else { format!("{l}/images/{key}.{ext}") };
                self.base_file(&rel)
            })
        })
    }

    pub fn base_character(&self, id: &str) -> bool {
        self.base_file(&format!("data/characters/{id}.json")).is_some()
    }
}

/// The converted base game's files by file name (lower case), characters' and
/// stages' own first. Built once per base folder.
fn base_index(base: &Path) -> HashMap<String, PathBuf> {
    static CACHE: Mutex<Option<(PathBuf, HashMap<String, PathBuf>)>> = Mutex::new(None);
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((b, m)) = c.as_ref() {
        if b == base {
            return m.clone();
        }
    }
    let mut files: Vec<String> = walk(base);
    files.sort_by_key(|f| (!(f.starts_with("characters/") || f.starts_with("stages/")), f.clone()));
    let mut m = HashMap::new();
    for f in files {
        let name = f.rsplit('/').next().unwrap_or(&f).to_lowercase();
        m.entry(name).or_insert_with(|| base.join(&f));
    }
    *c = Some((base.to_owned(), m.clone()));
    m
}

/// The base-game character drawn by one of Psych's own base sheets
/// (`characters/Pico_FNF_assetss`), for a mod character still using it.
pub(crate) fn psych_base_sheet(image: &str) -> Option<&'static str> {
    let key = image.trim().trim_start_matches("shared:").trim_start_matches("characters/").to_ascii_lowercase();
    Some(match key.as_str() {
        "boyfriend" | "bf_assets" => "bf",
        "gf_assets" => "gf",
        "daddy_dearest" => "dad",
        "pico_fnf_assetss" | "pico_fnf_assets" => "pico",
        "spooky_kids_assets" => "spooky",
        "mom_assets" | "momcar" => "mom-car",
        "monster_assets" => "monster",
        "monsterchristmas" => "monster-christmas",
        "mom_dad_christmas_assets" => "parents-christmas",
        "bfcar" => "bf-car",
        "gfcar" => "gf-car",
        "bfchristmas" => "bf-christmas",
        "gfchristmas" => "gf-christmas",
        "bfpixel" => "bf-pixel",
        "gfpixel" => "gf-pixel",
        "senpai" => "senpai",
        "spirit" => "spirit",
        "tankmancaptain" => "tankman",
        "bfandgf" => "bf-holding-gf",
        "darnell" => "darnell",
        "nene" => "nene",
        _ => return None,
    })
}

/// Psych's built-in characters, by the V-Slice id that plays them.
pub(crate) fn base_alias(id: &str) -> Option<&'static str> {
    Some(match id {
        "bf" | "boyfriend" => "bf",
        "gf" | "girlfriend" => "gf",
        "dad" => "dad",
        "pico" => "pico",
        "pico-player" | "pico-playable" | "pico-dead" => "pico-playable",
        // Game over characters: the living one has the death animations here.
        "bf-dead" => "bf",
        "bf-pixel-dead" => "bf-pixel",
        "bf-holding-gf-dead" => "bf-holding-gf",
        "spooky" => "spooky",
        "mom" | "mom-car" => "mom-car",
        "monster" => "monster",
        "monster-christmas" => "monster-christmas",
        "parents-christmas" => "parents-christmas",
        "bf-car" => "bf-car",
        "bf-christmas" => "bf-christmas",
        "gf-car" => "gf-car",
        "gf-christmas" => "gf-christmas",
        "senpai" => "senpai",
        "senpai-angry" => "senpai-angry",
        "spirit" => "spirit",
        "bf-pixel" | "bf-pixel-opponent" => "bf-pixel",
        "gf-pixel" => "gf-pixel",
        "tankman" | "tankman-player" => "tankman",
        "bf-holding-gf" => "bf-holding-gf",
        "gf-tankmen" => "gf-tankmen",
        "pico-speaker" => "pico-speaker",
        _ => return None,
    })
}

/// Convert the Psych mod at `src` into a new mod folder next to it.
pub fn convert_mod(src: &Path, base: &Path, progress: &Progress) -> Result<Outcome, String> {
    convert_with_album(src, base, "psych-mod", progress)
}

fn convert_with_album(src: &Path, base: &Path, album: &'static str, progress: &Progress) -> Result<Outcome, String> {
    let parent = src.parent().ok_or("the mod has no parent folder")?;
    let folder = src.file_name().map(|f| f.to_string_lossy().into_owned()).ok_or("bad mod folder")?;
    if let Some(assets) = (!is_psych_mod(src)).then(|| loose::find(src)).flatten() {
        return convert_loose(&assets, parent, &folder, base, progress);
    }
    let pack = read_json(&src.join("pack.json"));
    let title = pack.as_ref().and_then(|p| p.get("name")).map(text).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| folder.clone());
    let mut dst_name = format!("{folder} (RM Engine)");
    let mut n = 2;
    while parent.join(&dst_name).exists() {
        dst_name = format!("{folder} (RM Engine {n})");
        n += 1;
    }
    // Psych's data is read into the engine's in-memory shapes and staged here,
    // then laid out as an RM mod (one folder per song, character and stage)
    // with Psych's defaults, by the same writer the base game goes through.
    let tmp = parent.join(format!(".{dst_name}.staging"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let mut ctx = Ctx {
        src,
        out: tmp.clone(),
        base,
        title: title.clone(),
        mod_images: HashSet::new(),
        characters: BTreeMap::new(),
        report: BTreeMap::new(),
        lua_events: false,
        lua_camera: false,
        copied_events: Default::default(),
        stand_ins: HashMap::new(),
        album,
        rm_writes: vec![],
    };
    let result = run(&mut ctx, pack.as_ref(), progress).and_then(|mut outcome| {
        progress.set("Laying out the RM mod");
        let dst = parent.join(&dst_name);
        let meta = read_json(&tmp.join("_polymod_meta.json")).unwrap_or_else(|| serde_json::json!({ "title": title }));
        // `runsGlobally`: the mod's `scripts/` run in every song, not only its own.
        let everywhere = pack.as_ref().and_then(|p| p.get("runsGlobally")).and_then(|v| v.as_bool()).unwrap_or(false);
        let mut info = serde_json::json!({
            "id": folder,
            "title": meta.get("title").cloned().unwrap_or(Value::Null),
            "description": meta.get("description").cloned().unwrap_or(Value::Null),
            "version": "1.0.0",
            "converted_from": "psych",
            "scripts_run_in": if everywhere { "every_song" } else { "own_songs" },
            "converted_by": format!("RM Engine {}", env!("CARGO_PKG_VERSION")),
        });
        crate::rm_mod::mark(&mut info);
        let report = funkin_assets::convert::convert_mod_tree(&tmp, None, Some(base), &dst, funkin_core::rmformat::Source::Psych, &info, &[], &ctx.rm_writes, |_| {}).map_err(|e| format!("{}: {e}", dst.display()))?;
        for n in report.notes {
            outcome.notes.push(format!("Layout: {n}"));
        }
        outcome.dir = dst;
        Ok(outcome)
    });
    let _ = fs::remove_dir_all(&tmp);
    result
}

/// Convert a mod made of files to copy over the game's own.
fn convert_loose(assets: &Path, parent: &Path, folder: &str, base: &Path, progress: &Progress) -> Result<Outcome, String> {
    let work = parent.join(format!(".{folder}.assets"));
    let _ = fs::remove_dir_all(&work);
    let done = (|| {
        progress.set("Taking out what the mod uses");
        let laid = work.join(folder);
        let notes = loose::lay_out(assets, folder, &laid)?;
        let mut o = convert_with_album(&laid, base, "fnf-mod", progress)?;
        let report = o.dir.join("conversion-report.txt");
        let text = fs::read_to_string(&report).unwrap_or_default().replacen("the Psych Engine mod", "the copy-over mod", 1);
        write_text(&report, &format!("{text}\nMade new, next to the game's own:\n{}", notes.iter().map(|n| format!("  - {n}\n")).collect::<String>()))?;
        o.notes.extend(notes);
        let mut dst = parent.join(format!("{folder} (RM Engine)"));
        let mut n = 2;
        while dst.exists() {
            dst = parent.join(format!("{folder} (RM Engine {n})"));
            n += 1;
        }
        fs::rename(&o.dir, &dst).map_err(|e| format!("{}: {e}", dst.display()))?;
        o.dir = dst;
        Ok(o)
    })();
    let _ = fs::remove_dir_all(&work);
    done
}

fn run(ctx: &mut Ctx, pack: Option<&Value>, progress: &Progress) -> Result<Outcome, String> {
    let src = ctx.src;
    // Plan the work so the bar moves evenly.
    let copy_dirs = ["images", "songs", "sounds", "music", "fonts", "videos"];
    let copies: Vec<(String, String)> = copy_dirs.iter().flat_map(|d| walk(&src.join(d)).into_iter().map(move |f| (d.to_string(), f))).collect();
    let chars = json_files(&src.join("characters"));
    let stages = json_files(&src.join("stages"));
    let weeks = json_files(&src.join("weeks"));
    let song_dirs: Vec<PathBuf> = fs::read_dir(src.join("data"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && json_files(p).iter().any(|(_, f)| chart::looks_like_chart(f)))
        .collect();
    progress.add_total(copies.len() + chars.len() + stages.len() + weeks.len() + song_dirs.len() * 4 + 6);

    progress.set("Copying files");
    for (dir, rel) in &copies {
        let from = src.join(dir).join(rel);
        if rel.to_lowercase().ends_with("readme.txt") || rel.to_lowercase().ends_with("-goes-here.txt") {
            progress.tick();
            continue;
        }
        // Videos go where the engine plays them from (`videos/videos/`).
        let to = if *dir == "videos" { ctx.out.join("videos/videos").join(rel) } else { ctx.out.join(dir).join(rel) };
        copy_file(&from, &to)?;
        if dir == "images" {
            let key = rel.rsplit_once('.').map_or(rel.as_str(), |(k, _)| k).to_owned();
            // Base `shared` art wins over the root for a bare key, so a
            // replacement for it goes there too.
            if ctx.base_file(&format!("shared/images/{rel}")).is_some() {
                copy_file(&from, &ctx.out.join("shared/images").join(rel))?;
            }
            ctx.mod_images.insert(key);
        }
        progress.tick();
    }

    // P-Slice's albums, which are V-Slice's own files.
    let albums = "ui/freeplay/albums";
    for (id, path) in json_files(&src.join("registry").join(albums)) {
        copy_file(&path, &ctx.out.join("data").join(albums).join(format!("{id}.json")))?;
        ctx.note("Songs", format!("the Freeplay album {id}, from the mod"));
    }

    // Weeks first: they give song names and difficulties.
    progress.set("Reading weeks");
    let mut week_data = vec![];
    for (id, path) in &weeks {
        match read_json(path) {
            Some(w) => week_data.push((id.clone(), w)),
            None => ctx.note("Skipped", format!("weeks/{id}.json: not valid JSON")),
        }
    }
    let mut song_names: HashMap<String, String> = HashMap::new();
    let mut song_diffs: HashMap<String, Vec<String>> = HashMap::new();
    for (_, w) in &week_data {
        let diffs = menus::week_difficulties(w);
        for s in w.get("songs").and_then(Value::as_array).into_iter().flatten() {
            if let Some(name) = s.get(0).map(text) {
                let id = song_path(&name);
                song_names.entry(id.clone()).or_insert(name);
                song_diffs.entry(id).or_insert_with(|| diffs.clone());
            }
        }
    }

    // Read every chart to learn which characters and stages are used, and how.
    progress.set("Reading charts");
    let character_names = stems(&src.join("characters"));
    let stage_names = stems(&src.join("stages"));
    let mut songs = vec![];
    for dir in &song_dirs {
        let id = dir.file_name().unwrap().to_string_lossy().to_lowercase();
        match chart::read_song(dir, &id, song_diffs.get(&song_path(&id)).map(Vec::as_slice)) {
            Ok(mut s) => {
                // Windows takes `alley` for `Alley.json`, and so do Psych's mods.
                for c in std::iter::once(&mut s.reference).chain(s.charts.iter_mut().map(|(_, c)| c)) {
                    for name in [&mut c.player1, &mut c.player2, &mut c.gf] {
                        real_case(name, &character_names);
                    }
                    real_case(&mut c.stage, &stage_names);
                }
                songs.push(s);
            }
            Err(e) => ctx.note("Skipped", format!("song {id}: {e}")),
        }
        // Psych dialogue files (`startDialogue('dialogue')` reads `data/<song>/dialogue.json`):
        // kept as they are, in `data/psych/<song>/`, for the engine's Psych dialogue box.
        for (name, path) in json_files(dir) {
            let is_dialogue = read_json(&path).is_some_and(|v| v.get("dialogue").is_some_and(Value::is_array));
            if is_dialogue {
                copy_file(&path, &ctx.out.join("data/psych").join(&id).join(format!("{name}.json")))?;
            }
        }
        progress.tick();
    }
    let lua_scripts = lua::find(src, &songs);
    let hx_scripts = lua::find_ext(src, &songs, ".hx");
    ctx.lua_events = !lua_scripts.is_empty() || !hx_scripts.is_empty();
    ctx.lua_camera = lua_scripts.iter().chain(&hx_scripts).any(|(rel, _)| {
        let text = String::from_utf8_lossy(&std::fs::read(src.join(rel)).unwrap_or_default()).into_owned();
        ["cameraSetTarget", "camFollow", "Camera Follow Pos", "moveCamera", "onMoveCamera"].iter().any(|w| text.contains(w))
    });
    ctx.copied_events = hx_scripts.iter().flat_map(|(rel, _)| hscript::copied_events(&String::from_utf8_lossy(&fs::read(src.join(rel)).unwrap_or_default()))).copied().collect();
    progress.add_total(lua_scripts.len());
    // Text files the scripts read (`getTextFromFile`), at the same place in the mod.
    let reads_text = lua_scripts.iter().any(|(rel, _)| {
        let text = String::from_utf8_lossy(&fs::read(src.join(rel)).unwrap_or_default()).into_owned();
        ["getTextFromFile", "File.getContent"].iter().any(|w| text.contains(w))
    });
    if reads_text {
        let own = ["characters", "stages", "scripts", "shaders", "custom_events", "custom_notetypes"];
        for e in fs::read_dir(src).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
            let dir = e.file_name().to_string_lossy().into_owned();
            if copy_dirs.contains(&dir.as_str()) || own.contains(&dir.as_str()) || dir.starts_with('.') {
                continue;
            }
            for rel in walk(&e.path()).into_iter().filter(|r| r.to_lowercase().ends_with(".txt") && !r.to_lowercase().ends_with("readme.txt")) {
                copy_file(&e.path().join(&rel), &ctx.out.join(&dir).join(&rel))?;
            }
        }
    }
    let mut roles: HashMap<String, BTreeMap<Role, usize>> = HashMap::new();
    for s in &songs {
        let r = &s.reference;
        // Characters a Change Character event brings in, by the slot they take.
        for (_, name, v1, v2) in s.charts.iter().flat_map(|(_, c)| c.events.iter()).chain(s.events.iter().flat_map(|e| e.events.iter())) {
            if name == "Change Character" && !v2.trim().is_empty() {
                let role = [Role::Player, Role::Opponent, Role::Girlfriend][chart::change_character_slot(v1)];
                *roles.entry(v2.trim().to_owned()).or_default().entry(role).or_default() += 1;
            }
        }
        for (c, role) in [(&r.player1, Role::Player), (&r.player2, Role::Opponent), (&r.gf, Role::Girlfriend), (&r.game_over[0], Role::Player)] {
            if let Some(c) = c {
                *roles.entry(c.clone()).or_default().entry(role).or_default() += 1;
            }
        }
        // Characters only some difficulties have.
        for (_, d) in &s.charts {
            for (c, was, role) in [(&d.player1, &r.player1, Role::Player), (&d.player2, &r.player2, Role::Opponent), (&d.gf, &r.gf, Role::Girlfriend)] {
                if let Some(c) = c.as_ref().filter(|_| c != was) {
                    *roles.entry(c.clone()).or_default().entry(role).or_default() += 1;
                }
            }
        }
    }
    // Characters only the Lua brings in: `addCharacterToList(name, type)` and the
    // game over's `characterName` (which takes the player's place).
    for (rel, _) in &lua_scripts {
        let Ok(text) = fs::read_to_string(src.join(rel)) else { continue };
        for (name, role) in lua::character_roles(&text) {
            *roles.entry(name).or_default().entry(role).or_default() += 1;
        }
    }

    progress.set("Converting characters");
    for (id, path) in &chars {
        match read_json(path) {
            Some(json) => {
                let role = roles.iter().find(|(k, _)| k.eq_ignore_ascii_case(id)).map(|(_, m)| m).and_then(|m| m.iter().max_by_key(|(_, n)| **n).map(|(r, _)| *r));
                if let Err(e) = character::convert(ctx, id, &json, role) {
                    // Psych's own sheet for a base character, gone from V-Slice:
                    // that character as the base game has it now.
                    let img = json.get("image").and_then(|v| v.as_str()).unwrap_or("").split(',').next().unwrap_or("").to_owned();
                    match psych_base_sheet(&img).filter(|b| ctx.base_character(b)) {
                        Some(b) => {
                            // Pico has a character of his own for playing as.
                            let b = if b == "pico" && role == Some(Role::Player) { "pico-playable" } else { b };
                            ctx.note("Characters", format!("{id}: uses Psych's old \"{img}\" sheet; the base game's {b} stands in"));
                            match character::moved_stand_in(ctx, id, &json, &img, b, role) {
                                Some(c) => {
                                    ctx.rm_writes.push((format!("characters/{id}/character.json"), c));
                                    ctx.characters.insert(id.to_owned(), character::Converted::read(&json));
                                }
                                None => {
                                    ctx.stand_ins.insert(id.to_owned(), b);
                                }
                            }
                        }
                        None => ctx.note("Characters", format!("{id}: {e}")),
                    }
                }
            }
            None => ctx.note("Skipped", format!("characters/{id}.json: not valid JSON")),
        }
        progress.tick();
    }

    progress.set("Converting stages");
    let mut stage_ids = HashMap::new();
    let mut pixel_stages = HashSet::new();
    for (id, path) in &stages {
        let json = read_json(path);
        let lua = fs::read_to_string(src.join("stages").join(format!("{id}.lua"))).ok();
        match stage::convert(ctx, id, json.as_ref(), lua.as_deref()) {
            Ok(pixel) => {
                stage_ids.insert(id.clone(), id.clone());
                if pixel {
                    pixel_stages.insert(id.clone());
                }
            }
            Err(e) => ctx.note("Stages", format!("{id}: {e}")),
        }
        progress.tick();
    }

    progress.set("Converting songs");
    let mut converted_songs = vec![];
    for s in &songs {
        let mut set = |c: &chart::PsychChart| {
            let mut char_id = |c: &Option<String>, role: Role| resolve_character(ctx, c.as_deref(), role);
            let who = [char_id(&c.player1, Role::Player), char_id(&c.gf, Role::Girlfriend), char_id(&c.player2, Role::Opponent)];
            let (stage, pixel) = match c.stage.as_deref() {
                Some(st) if stage_ids.contains_key(st) => (st.to_owned(), pixel_stages.contains(st)),
                other => {
                    let (id, px) = stage::base_stage(other.unwrap_or("stage"));
                    (id.to_owned(), px)
                }
            };
            (who, stage, pixel)
        };
        let ([player, gf, opponent], stage_id, pixel) = set(&s.reference);
        let sets = s.charts.iter().map(|(d, c)| (d.clone(), set(c))).map(|(d, (who, stage, px))| (d, who, stage, px)).collect();
        // The chart's name when it's the same song better written: a week may
        // only have the folder's (`safety-lullaby`), and scripts go by the chart's.
        let own = s.reference.name.trim();
        let display = song_names.get(&s.id).map(String::as_str).map(|w| {
            let plain = |n: &str| !n.contains(' ') && (n.contains('-') || n.to_lowercase() == n);
            if song_path(own) == song_path(w) && plain(w) && !plain(own) { own } else { w }
        });
        let diffs = song_diffs.get(&s.id).cloned();
        match chart::write_song(ctx, s, display, diffs, [&player, &gf, &opponent], &stage_id, pixel, sets) {
            Ok(()) => converted_songs.push(s.id.clone()),
            Err(e) => ctx.note("Skipped", format!("song {}: {e}", s.id)),
        }
        for _ in 0..3 {
            progress.tick();
        }
    }

    progress.set("Converting weeks");
    let mut levels = 0;
    let mut in_levels = HashSet::new();
    for (id, w) in &week_data {
        match menus::convert_week(ctx, id, w, &converted_songs) {
            Ok(songs) => {
                levels += 1;
                in_levels.extend(songs);
            }
            Err(e) => ctx.note("Weeks", format!("{id}: {e}")),
        }
        progress.tick();
    }
    // Every song needs a level, so songs without a week get a hidden one.
    let loose: Vec<String> = converted_songs.iter().filter(|s| !in_levels.contains(*s)).cloned().collect();
    if !loose.is_empty() {
        menus::hidden_level(ctx, &loose, in_levels.is_empty())?;
        if !in_levels.is_empty() {
            ctx.note("Songs", format!("in no week, so not in freeplay (as in Psych): {}", loose.join(", ")));
        }
    }

    progress.set("Translating Lua scripts");
    let scripts = lua::convert(ctx, &lua_scripts) + hscript::convert(ctx, &hx_scripts);
    settings::convert(ctx);
    // Shaders (`shaders/*.frag` / `.vert`): Lua scripts load them by name.
    let shaders = walk(&src.join("shaders"));
    for rel in &shaders {
        if let Err(e) = copy_file(&src.join("shaders").join(rel), &ctx.out.join("shaders").join(rel)) {
            ctx.note("Shaders", format!("{rel}: {e}"));
        }
    }
    if !shaders.is_empty() {
        ctx.note("Shaders", format!("{} shader files kept for the Lua scripts", shaders.len()));
    }
    for _ in &lua_scripts {
        progress.tick();
    }

    progress.set("Converting menus");
    menus::convert_menu_assets(ctx);
    progress.tick();
    menus::pixel_icons(ctx, &converted_songs);
    progress.tick();

    // Polymod metadata.
    let desc = pack.and_then(|p| p.get("description")).map(text).unwrap_or_default();
    let mut meta = serde_json::json!({
        "title": ctx.title.clone(),
        "description": if desc.trim().is_empty() { format!("Converted from the Psych Engine mod \"{}\".", ctx.title) } else { format!("{}\n\nConverted from Psych Engine by RM Engine.", desc.trim()) },
        "api_version": crate::setup_screen::BASED_ON,
        "mod_version": "1.0.0",
        "license": "",
    });
    crate::rm_mod::mark(&mut meta);
    write_json(&ctx.out.join("_polymod_meta.json"), &meta)?;
    menus::mod_icon(ctx);
    progress.tick();

    let outcome = Outcome {
        dir: PathBuf::new(),
        songs: converted_songs.len(),
        characters: ctx.characters.len(),
        stages: stage_ids.len(),
        weeks: levels,
        mod_bugs: ctx.report.get(MOD_BUGS).map_or(0, |l| l.len()),
        scripts,
        from: "Psych Engine",
        notes: ctx.report.iter().flat_map(|(k, v)| v.iter().map(move |l| format!("{k}: {l}"))).collect(),
    };
    write_report(ctx, &outcome)?;
    progress.tick();
    progress.set("Done");
    Ok(outcome)
}

/// The V-Slice character to use for a Psych character id.
pub(crate) fn resolve_character(ctx: &mut Ctx, id: Option<&str>, role: Role) -> String {
    let Some(id) = id.filter(|i| !i.is_empty()) else {
        return if role == Role::Girlfriend { String::new() } else { ["bf", "dad", "gf"][role as usize].to_owned() };
    };
    if ctx.characters.contains_key(id) {
        return id.to_owned();
    }
    // Windows finds `QT.json` as `qt.json` too.
    if let Some(own) = ctx.characters.keys().find(|k| k.eq_ignore_ascii_case(id)) {
        return own.clone();
    }
    if let Some(b) = ctx.stand_ins.get(id) {
        return (*b).to_owned();
    }
    if let Some(a) = base_alias(id).filter(|a| ctx.base_character(a)) {
        return a.to_owned();
    }
    if ctx.base_character(id) {
        return id.to_owned();
    }
    let fallback = ["bf", "dad", "gf"][role as usize];
    ctx.note("Characters", format!("\"{id}\" isn't in the mod or the base game; {fallback} stands in"));
    fallback.to_owned()
}

/// The report's list of the mod's own mistakes, which aren't worked around.
pub(crate) const MOD_BUGS: &str = "Original mod issues (these need an update from the mod's developer)";

fn write_report(ctx: &Ctx, o: &Outcome) -> Result<(), String> {
    let mut s = format!(
        "Converted from the Psych Engine mod \"{}\" by RM Engine.\n\n{} songs, {} characters, {} stages, {} story weeks, {} Lua scripts.\n\n\
         Lua scripts are translated to the Mixtape API, next to what they belong to\n\
         (songs/, stages/, characters/, events/, notes/, shared/scripts/). Anything\n\
         they use that RM Engine has no name for yet is listed below; those lines\n\
         are left as comments in the scripts.\n",
        ctx.title, o.songs, o.characters, o.stages, o.weeks, o.scripts
    );
    // The mod's own mistakes first.
    let own = ctx.report.get_key_value(MOD_BUGS);
    for (section, lines) in own.into_iter().chain(ctx.report.iter().filter(|r| *r.0 != MOD_BUGS)) {
        s.push_str(&format!("\n{section}:\n"));
        for l in lines {
            s.push_str(&format!("  - {l}\n"));
        }
    }
    write_text(&ctx.out.join("conversion-report.txt"), &s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn song_paths_match_psych() {
        assert_eq!(song_path("Pissy Rivals"), "pissy-rivals");
        assert_eq!(song_path("Tutorial Remix?"), "tutorial-remix");
        assert_eq!(song_path("scene 4ever! :3"), "scene-4ever--3");
    }

    #[test]
    fn trailing_commas_are_tolerated() {
        assert_eq!(strip_trailing_commas(r#"{"a": [1, 2,], "b": "x,]",}"#), r#"{"a": [1, 2], "b": "x,]"}"#);
    }
}
