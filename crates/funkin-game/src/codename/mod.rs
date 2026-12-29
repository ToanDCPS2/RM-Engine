//! Codename Engine mod → RM Engine mod converter (data only, for now).
//!
//! Makes a second mod folder next to the Codename one with what's needed to
//! play its songs here: charts and audio (`songs/<song>/`), characters and
//! stages (`data/characters/*.xml`, `data/stages/*.xml`), story weeks
//! (`data/weeks/weeks/*.xml`) and the built-in chart events. Its HScript
//! (`data/global.hx`, `data/states/`, song, character, stage, note and event
//! scripts), shaders and extra strum lines are left out;
//! `conversion-report.txt` in the new mod lists them.
//!
//! Codename lays characters and stages out like Psych (top-left on the
//! slot, Psych's default slots), so its XML is read into Psych's JSON and
//! the Psych converter's character and stage code does the rest (see
//! [`character`] and [`stage`]). Reference: Codename Engine 1.1.0
//! (CodenameCrew/CodenameEngine, chart format 1.6.0).

pub(crate) mod chart;
mod character;
pub(crate) mod hscript;
mod menus;
mod stage;
pub(crate) mod xml;

use std::collections::BTreeSet;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use crate::psych::{copy_file, song_path, walk, write_json, Ctx, Outcome, Progress, Role};

/// HScript file extensions Codename runs.
const SCRIPT_EXTS: [&str; 4] = ["hx", "hscript", "hxs", "hsc"];
/// Event scripts can also come packed with their params (`.pack`).
const EVENT_EXTS: [&str; 5] = ["hx", "hscript", "hxs", "hsc", "pack"];

fn files_with_ext(dir: &Path, exts: &[&str]) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x))))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p)))
        .collect();
    out.sort();
    out
}

/// Song folders: `songs/<song>/` with a `charts/` folder.
fn song_dirs(src: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(src.join("songs")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("charts").is_dir()).collect();
    out.sort();
    out
}

/// A Codename mod folder: XML characters, stages or weeks, songs with a
/// `charts/` folder, or Codename's script entry points.
pub fn is_codename_mod(dir: &Path) -> bool {
    if dir.join("_polymod_meta.json").is_file() || dir.join("pack.json").is_file() {
        return false;
    }
    let data = dir.join("data");
    !files_with_ext(&data.join("characters"), &["xml"]).is_empty()
        || !files_with_ext(&data.join("stages"), &["xml"]).is_empty()
        || data.join("weeks/weeks").is_dir()
        || data.join("global.hx").is_file()
        || data.join("states").is_dir()
        || !song_dirs(dir).is_empty()
}

/// `data/config/modpack.ini`'s `MOD_NAME` and `MOD_DESCRIPTION` (any section).
pub fn modpack(dir: &Path) -> (Option<String>, Option<String>) {
    let Ok(text) = fs::read_to_string(dir.join("data/config/modpack.ini")) else { return (None, None) };
    let get = |key: &str| {
        text.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned()).filter(|v| !v.is_empty())
        })
    };
    (get("MOD_NAME"), get("MOD_DESCRIPTION"))
}

/// Codename's built-in stages, as V-Slice stages (id, pixel).
fn base_stage(id: &str) -> (&'static str, bool) {
    let psych = match id {
        "mall-evil" => "mallEvil",
        "school-evil" => "schoolEvil",
        other => other,
    };
    crate::psych::stage::base_stage(psych)
}

/// Convert the Codename mod at `src` into a new mod folder next to it.
pub fn convert_mod(src: &Path, base: &Path, progress: &Progress) -> Result<Outcome, String> {
    let parent = src.parent().ok_or("the mod has no parent folder")?;
    let folder = src.file_name().map(|f| f.to_string_lossy().into_owned()).ok_or("bad mod folder")?;
    let mut dst_name = format!("{folder} (RM Engine)");
    let mut n = 2;
    while parent.join(&dst_name).exists() {
        dst_name = format!("{folder} (RM Engine {n})");
        n += 1;
    }
    // Staged in the engine's in-memory shapes, then laid out as an RM mod with
    // Codename's defaults (see `psych::convert_mod`).
    let tmp = parent.join(format!(".{dst_name}.staging"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let mut ctx = Ctx {
        src,
        out: tmp.clone(),
        base,
        title: modpack(src).0.unwrap_or_else(|| folder.clone()),
        mod_images: HashSet::new(),
        characters: BTreeMap::new(),
        report: BTreeMap::new(),
        lua_events: false,
        lua_camera: false,
        copied_events: Default::default(),
        stand_ins: HashMap::new(),
        album: "fnf-mod",
        rm_writes: vec![],
    };
    let result = run(&mut ctx, progress).and_then(|mut outcome| {
        progress.set("Laying out the RM mod");
        let dst = parent.join(&dst_name);
        let meta = crate::psych::read_json(&tmp.join("_polymod_meta.json")).unwrap_or_else(|| serde_json::json!({ "title": ctx.title }));
        let mut info = serde_json::json!({
            "id": folder,
            "title": meta.get("title").cloned().unwrap_or(serde_json::Value::Null),
            "description": meta.get("description").cloned().unwrap_or(serde_json::Value::Null),
            "version": "1.0.0",
            "converted_from": "codename",
            "converted_by": format!("RM Engine {}", env!("CARGO_PKG_VERSION")),
        });
        crate::rm_mod::mark(&mut info);
        let report = funkin_assets::convert::convert_mod_tree(&tmp, None, Some(base), &dst, funkin_core::rmformat::Source::Codename, &info, &[], &ctx.rm_writes, |_| {}).map_err(|e| format!("{}: {e}", dst.display()))?;
        for n in report.notes {
            outcome.notes.push(format!("Layout: {n}"));
        }
        outcome.dir = dst;
        Ok(outcome)
    });
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn run(ctx: &mut Ctx, progress: &Progress) -> Result<Outcome, String> {
    let src = ctx.src;
    let copy_dirs = ["images", "sounds", "music", "fonts", "videos", "shaders"];
    let copies: Vec<(String, String)> = copy_dirs.iter().flat_map(|d| walk(&src.join(d)).into_iter().map(move |f| (d.to_string(), f))).collect();
    let chars = files_with_ext(&src.join("data/characters"), &["xml"]);
    let stages = files_with_ext(&src.join("data/stages"), &["xml"]);
    let weeks = files_with_ext(&src.join("data/weeks/weeks"), &["xml"]);
    let dirs = song_dirs(src);
    progress.add_total(copies.len() + chars.len() + stages.len() + weeks.len() + dirs.len() * 2 + 4);

    progress.set("Copying files");
    for (dir, rel) in &copies {
        let from = src.join(dir).join(rel);
        let to = if *dir == "videos" { ctx.out.join("videos/videos").join(rel) } else { ctx.out.join(dir).join(rel) };
        copy_file(&from, &to)?;
        if dir == "images" {
            let key = rel.rsplit_once('.').map_or(rel.as_str(), |(k, _)| k).to_owned();
            if ctx.base_file(&format!("shared/images/{rel}")).is_some() {
                copy_file(&from, &ctx.out.join("shared/images").join(rel))?;
            }
            // Codename's health bar image (`game/healthBar`) is the engine's `healthBar`.
            if rel.eq_ignore_ascii_case("game/healthBar.png") {
                copy_file(&from, &ctx.out.join("shared/images/healthBar.png"))?;
                ctx.note("Menus", "health bar image replaced");
            }
            ctx.mod_images.insert(key);
        }
        progress.tick();
    }

    progress.set("Reading songs");
    let mut songs = vec![];
    for dir in &dirs {
        let mut notes = vec![];
        match chart::read_song(dir, &mut notes) {
            Ok(s) => songs.push(s),
            Err(e) => ctx.note("Skipped", format!("song {}: {e}", dir.file_name().unwrap_or_default().to_string_lossy())),
        }
        for n in notes {
            ctx.note("Songs", n);
        }
        progress.tick();
    }
    // Which side each character plays on, for its camera and offsets.
    let mut roles: HashMap<String, BTreeMap<Role, usize>> = HashMap::new();
    for s in &songs {
        let (cast, _) = chart::cast(s);
        for (c, role) in cast.iter().zip([Role::Player, Role::Opponent, Role::Girlfriend]) {
            if let Some(c) = c {
                *roles.entry(c.clone()).or_default().entry(role).or_default() += 1;
            }
        }
        for (c, role) in chart::changed_characters(s) {
            *roles.entry(c).or_default().entry(role).or_default() += 1;
        }
    }

    progress.set("Converting characters");
    for (id, path) in &chars {
        match fs::read_to_string(path) {
            Ok(text) => {
                let role = roles.get(id).and_then(|m| m.iter().max_by_key(|(_, n)| **n).map(|(r, _)| *r));
                if let Err(e) = character::convert(ctx, id, &text, role) {
                    ctx.note("Characters", format!("{id}: {e}"));
                }
            }
            Err(e) => ctx.note("Skipped", format!("data/characters/{id}.xml: {e}")),
        }
        progress.tick();
    }

    // Freeplay's pixel icons, made from the health icons (as for Psych mods).
    crate::psych::menus::pixel_icons(ctx, &[]);
    menus::convert_menu_assets(ctx);

    progress.set("Converting stages");
    let mut stage_ids = HashSet::new();
    let mut pixel_stages = HashSet::new();
    for (id, path) in &stages {
        match fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| stage::convert(ctx, id, &t)) {
            Ok(pixel) => {
                stage_ids.insert(id.clone());
                if pixel {
                    pixel_stages.insert(id.clone());
                }
            }
            Err(e) => ctx.note("Stages", format!("{id}: {e}")),
        }
        progress.tick();
    }

    progress.set("Converting songs");
    let mut converted = vec![];
    for s in &songs {
        let (cast, stage) = chart::cast(s);
        let player = crate::psych::resolve_character(ctx, cast[0].as_deref(), Role::Player);
        let opponent = crate::psych::resolve_character(ctx, cast[1].as_deref(), Role::Opponent);
        let gf = match cast[2].as_deref() {
            Some(g) => crate::psych::resolve_character(ctx, Some(g), Role::Girlfriend),
            None => String::new(),
        };
        let stage = stage.unwrap_or_else(|| "stage".into());
        // Codename finds `CAVE` in `Cave.xml` on Windows: the mod's own stage, any case.
        let stage = if stage_ids.contains(&stage) {
            stage
        } else {
            stage_ids.iter().find(|s| s.eq_ignore_ascii_case(&stage)).cloned().unwrap_or(stage)
        };
        // A stage built only by its HScript: Codename shows an empty stage (default zoom and
        // character slots) before the script draws anything, so that stands in, not Week 1's.
        let script_only = !stage_ids.contains(&stage) && SCRIPT_EXTS.iter().any(|e| src.join(format!("data/stages/{stage}.{e}")).is_file());
        if script_only && stage::convert(ctx, &stage, "<stage/>").is_ok() {
            ctx.note("Stages", format!("\"{stage}\" has no XML (its HScript builds it); an empty stage stands in"));
            stage_ids.insert(stage.clone());
        }
        let (stage_id, pixel) = if stage_ids.contains(&stage) {
            (stage.clone(), pixel_stages.contains(&stage))
        } else {
            let (id, px) = base_stage(&stage);
            if id == "mainStage" && stage != "stage" {
                ctx.note("Stages", format!("\"{stage}\" isn't in the mod or the base game; the main stage stands in"));
            }
            (id.to_owned(), px)
        };
        match chart::write_song(ctx, s, [&player, &gf, &opponent], &stage_id, pixel) {
            Ok(()) => converted.push(s.id.clone()),
            Err(e) => ctx.note("Skipped", format!("song {}: {e}", s.id)),
        }
        progress.tick();
    }

    progress.set("Converting weeks");
    let mut levels = 0;
    let mut in_levels = HashSet::new();
    for (id, path) in &weeks {
        match fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| convert_week(ctx, id, &t, &converted)) {
            Ok(songs) => {
                levels += 1;
                in_levels.extend(songs);
            }
            Err(e) => ctx.note("Weeks", format!("{id}: {e}")),
        }
        progress.tick();
    }
    let loose: Vec<String> = converted.iter().filter(|s| !in_levels.contains(*s)).cloned().collect();
    if !loose.is_empty() {
        crate::psych::menus::hidden_level(ctx, &loose, true)?;
    }

    progress.set("Translating scripts");
    let scripts = script_list(src, &songs, &converted);
    hscript::convert(ctx, &scripts);
    note_skins(ctx, src, &songs, &converted);
    list_left_out(ctx, &songs);
    progress.tick();

    let mut meta = json!({
        "title": ctx.title.clone(),
        "description": match modpack(src).1 {
            Some(d) => format!("{d}\n\nConverted from Codename Engine by RM Engine."),
            None => format!("Converted from the Codename Engine mod \"{}\".", ctx.title),
        },
        "api_version": crate::setup_screen::BASED_ON,
        "mod_version": "1.0.0",
        "license": "",
    });
    crate::rm_mod::mark(&mut meta);
    write_json(&ctx.out.join("_polymod_meta.json"), &meta)?;
    for icon in ["icon.png", "pack.png"] {
        if src.join(icon).is_file() {
            copy_file(&src.join(icon), &ctx.out.join("_polymod_icon.png"))?;
            break;
        }
    }
    progress.tick();

    let outcome = Outcome {
        mod_bugs: 0,
        dir: PathBuf::new(),
        songs: converted.len(),
        characters: ctx.characters.len(),
        stages: stage_ids.len(),
        weeks: levels,
        scripts: 0,
        from: "Codename Engine",
        notes: ctx.report.iter().flat_map(|(k, v)| v.iter().map(move |l| format!("{k}: {l}"))).collect(),
    };
    write_report(ctx, &outcome)?;
    progress.tick();
    progress.set("Done");
    Ok(outcome)
}

/// Codename's story menu characters, by the V-Slice prop name.
fn base_menu_name(name: &str) -> &str {
    match name {
        "parents-christmas" => "parents-xmas",
        other => other,
    }
}

/// `data/weeks/weeks/<id>.xml` → `data/levels/<id>.json`. Returns its songs.
fn convert_week(ctx: &mut Ctx, id: &str, text: &str, converted: &[String]) -> Result<Vec<String>, String> {
    let w = xml::parse(text)?;
    let all: Vec<String> = w.elements("song").map(|s| s.text.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    let songs: Vec<String> = all.iter().map(|s| song_path(s)).filter(|s| converted.contains(s)).collect();
    if songs.is_empty() {
        return Err("none of its songs could be converted".into());
    }
    let sprite = w.attr("sprite").unwrap_or(id);
    let title_key = format!("menus/storymenu/weeks/{sprite}");
    let title = if ctx.mod_images.contains(&title_key) {
        title_key
    } else {
        ctx.note("Weeks", format!("{id}: no images/{title_key}.png title"));
        String::new()
    };
    let background = w.attr("bgColor").and_then(character::color_rgb).map(|[r, g, b]| format!("#{r:02X}{g:02X}{b:02X}")).unwrap_or_else(|| "#F9CF51".into());
    let mut props = vec![];
    for (slot, name) in w.attr("chars").unwrap_or("").split(',').map(str::trim).enumerate() {
        if name.is_empty() || name == "none" || name == "null" {
            continue;
        }
        let index = props.len();
        // The mod's own `data/weeks/characters/<name>.xml`, else the base game's.
        let prop = menus::week_prop(ctx, name, slot, index).or_else(|| {
            crate::psych::menus::base_menu_prop(ctx, base_menu_name(name)).map(|mut p| {
                if let Some(x) = p.pointer_mut("/offsets/0") {
                    *x = json!(x.as_f64().unwrap_or(0.0) + 320.0 * (slot as f64 - index as f64));
                }
                p
            })
        });
        match prop {
            Some(p) => props.push(p),
            None => ctx.note("Weeks", format!("{id}: story menu character \"{name}\" not found")),
        }
    }
    let level = json!({
        "version": "1.0.0",
        "name": w.attr("name").filter(|n| !n.trim().is_empty()).unwrap_or(id),
        "titleAsset": title,
        "songs": songs,
        "visible": true,
        "background": background,
        "props": props,
        "clearProps": true,
    });
    write_json(&ctx.out.join("data/levels").join(format!("{id}.json")), &level)?;
    Ok(songs)
}

/// The scripts the Codename layer can run: each song's `scripts/`, the
/// stages' and `songs/*.hx` (every song of the mod).
/// The named sprites of `data/stages/<id>.xml` (a stage script's vars).
fn stage_sprite_names(src: &Path, id: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let Ok(text) = fs::read_to_string(src.join("data/stages").join(format!("{id}.xml"))) else { return out };
    let Ok(x) = xml::parse(&text) else { return out };
    fn walk(e: &xml::Element, out: &mut std::collections::BTreeSet<String>) {
        for c in &e.children {
            if !matches!(c.name.as_str(), "boyfriend" | "bf" | "dad" | "opponent" | "girlfriend" | "gf" | "character" | "char" | "anim" | "property") {
                if let Some(n) = c.attr("name").filter(|n| !n.is_empty() && n.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')) {
                    out.insert(n.to_owned());
                }
            }
            walk(c, out);
        }
    }
    walk(&x, &mut out);
    out
}

/// Every file under `dir` with a script extension (folders too, as Codename reads them).
fn scripts_under(dir: &Path) -> Vec<PathBuf> {
    walk(dir).into_iter().filter(|r| SCRIPT_EXTS.iter().any(|e| r.to_lowercase().ends_with(&format!(".{e}")))).map(|r| dir.join(r)).collect()
}

/// The chart event names a song uses (any difficulty, and its `events.json`).
fn song_event_names(s: &chart::SongSource) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = s.global_events.iter().map(|e| e.name.clone()).collect();
    for (_, c) in &s.charts {
        if let chart::Chart::Codename(c) = c {
            out.extend(c.events.iter().map(|e| e.name.clone()));
        }
    }
    out
}

/// The note types a song's charts name.
fn song_note_types(s: &chart::SongSource) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (_, c) in &s.charts {
        if let chart::Chart::Codename(c) = c {
            out.extend(c.note_types.iter().map(|t| t.trim().to_owned()));
        }
    }
    out
}

fn script_list(src: &Path, songs: &[chart::SongSource], converted: &[String]) -> Vec<hscript::Script> {
    let rel = |p: &Path| p.strip_prefix(src).unwrap_or(p).to_string_lossy().replace('\\', "/");
    let mut out = vec![];
    let on: Vec<&chart::SongSource> = songs.iter().filter(|s| converted.contains(&s.id)).collect();
    // Global scripts (`data/global.hx`, `data/globals/`): Codename runs them
    // everywhere; here, in every song of the mod.
    let mut globals: Vec<PathBuf> = SCRIPT_EXTS.iter().map(|e| src.join(format!("data/global.{e}"))).filter(|p| p.is_file()).collect();
    globals.extend(scripts_under(&src.join("data/globals")).into_iter().filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("LIB_"))));
    for p in globals {
        out.push(hscript::Script { rel: rel(&p), scope: "song", target: converted.join(","), stage_names: Default::default() });
    }
    // Event scripts: in the songs whose charts have that event (as Codename loads them).
    for (name, p) in files_with_ext(&src.join("data/events"), &EVENT_EXTS) {
        let target: Vec<String> = on.iter().filter(|s| song_event_names(s).contains(&name)).map(|s| s.id.clone()).collect();
        if !target.is_empty() {
            out.push(hscript::Script { rel: rel(&p), scope: "song", target: target.join(","), stage_names: Default::default() });
        }
    }
    // Note type scripts: in the songs whose charts have that note type.
    for (name, p) in files_with_ext(&src.join("data/notes"), &SCRIPT_EXTS) {
        let target: Vec<String> = on.iter().filter(|s| song_note_types(s).contains(name.trim())).map(|s| s.id.clone()).collect();
        if !target.is_empty() {
            out.push(hscript::Script { rel: rel(&p), scope: "song", target: target.join(","), stage_names: Default::default() });
        }
    }
    for s in songs.iter().filter(|s| converted.contains(&s.id)) {
        for (_, p) in files_with_ext(&s.dir.join("scripts"), &SCRIPT_EXTS) {
            out.push(hscript::Script { rel: rel(&p), scope: "song", target: s.id.clone(), stage_names: Default::default() });
        }
    }
    for (id, p) in files_with_ext(&src.join("data/stages"), &SCRIPT_EXTS) {
        out.push(hscript::Script { rel: rel(&p), scope: "stage", stage_names: stage_sprite_names(src, &id), target: id });
    }
    for (_, p) in files_with_ext(&src.join("songs"), &SCRIPT_EXTS) {
        out.push(hscript::Script { rel: rel(&p), scope: "song", target: converted.join(","), stage_names: Default::default() });
    }
    out
}

/// Report what this converter leaves out: scripts, shaders, dialogue.
fn list_left_out(ctx: &mut Ctx, songs: &[chart::SongSource]) {
    let src = ctx.src.to_path_buf();
    let scripts = |dir: &Path| files_with_ext(dir, &SCRIPT_EXTS);
    for (name, _) in scripts(&src.join("data")) {
        if name != "global" {
            ctx.note("Scripts", format!("data/{name}: script not converted (Codename doesn't run it by itself)"));
        }
    }
    let used_events: BTreeSet<String> = songs.iter().flat_map(song_event_names).collect();
    let used_types: BTreeSet<String> = songs.iter().flat_map(song_note_types).collect();
    for (name, _) in files_with_ext(&src.join("data/events"), &EVENT_EXTS) {
        if !used_events.contains(&name) {
            ctx.note("Scripts", format!("data/events/{name}: event script not translated (no song uses the event)"));
        }
    }
    for (name, _) in scripts(&src.join("data/notes")) {
        if !used_types.contains(name.trim()) {
            ctx.note("Scripts", format!("data/notes/{name}: note type script not translated (no song uses the note type)"));
        }
    }
    // `data/scripts/` files some script imports (translated with it).
    let mut imports = BTreeSet::new();
    for p in walk(&src).iter().filter(|p| SCRIPT_EXTS.iter().any(|e| p.to_lowercase().ends_with(&format!(".{e}")))) {
        if let Ok(t) = fs::read(src.join(p)) {
            imports.extend(hscript::imported_scripts(&String::from_utf8_lossy(&t)));
        }
    }
    let imported: BTreeSet<String> = walk(&src.join("data/scripts"))
        .into_iter()
        .filter(|r| imports.contains(&format!("data/scripts/{}", r.rsplit_once('.').map_or(r.as_str(), |(s, _)| s))))
        .collect();
    for (label, dir) in [("state script", "data/states"), ("script that nothing imports (stage and character XML <script> nodes aren't supported yet)", "data/scripts"), ("script", "scripts")] {
        for rel in walk(&src.join(dir)) {
            if SCRIPT_EXTS.iter().any(|e| rel.to_lowercase().ends_with(&format!(".{e}"))) {
                if dir == "data/scripts" && imported.contains(&rel) {
                    continue;
                } else if dir == "data/states" {
                    // Custom scripted menus are out of scope: only in-level scripts run.
                    ctx.note("Scripts", format!("{dir}/{rel}: custom menu script (not supported)"));
                } else {
                    ctx.note("Scripts", format!("{dir}/{rel}: {label} not converted yet"));
                }
            }
        }
    }
    let shaders = walk(&src.join("shaders"));
    if !shaders.is_empty() {
        ctx.note("Shaders", format!("{} shader files copied (scripts use them)", shaders.len()));
    }
    if !walk(&src.join("data/dialogue")).is_empty() || songs.iter().any(|s| s.dir.join("dialogue.xml").is_file()) {
        ctx.note("Skipped", "dialogue (data/dialogue, songs/*/dialogue.xml) isn't converted");
    }
}

/// A string literal assigned to `field` (`e.noteSprite = "game/notes/x"`).
fn assigned_literal(text: &str, field: &str) -> Option<String> {
    let mut rest = text;
    while let Some(i) = rest.find(field) {
        let after = rest[i + field.len()..].trim_start();
        let before_ok = i == 0 || !rest.as_bytes()[i - 1].is_ascii_alphanumeric();
        if before_ok && after.starts_with('=') && !after.starts_with("==") {
            let v = after[1..].trim_start();
            if let Some(q) = v.chars().next().filter(|c| *c == '"' || *c == '\'') {
                if let Some(end) = v[1..].find(q) {
                    return Some(v[1..1 + end].to_owned());
                }
            }
        }
        rest = &rest[i + field.len()..];
    }
    None
}

/// Custom note skins: the mod's replacement for `game/notes/default`, and
/// scripts that set `noteSprite` / a strum's `sprite` to a sheet in
/// `onNoteCreation` / `onStrumCreation`, for the songs they run in.
fn note_skins(ctx: &mut Ctx, src: &Path, songs: &[chart::SongSource], converted: &[String]) {
    let mut per_song: std::collections::BTreeMap<String, (String, Option<String>)> = Default::default();
    let has_sheet = |k: &str| src.join(format!("images/{k}.png")).is_file() && src.join(format!("images/{k}.xml")).is_file();
    if has_sheet("game/notes/default") {
        for id in converted {
            per_song.insert(id.clone(), ("game/notes/default".into(), None));
        }
    }
    for s in script_list(src, songs, converted) {
        let Ok(text) = fs::read_to_string(src.join(&s.rel)) else { continue };
        let note = text.contains("onNoteCreation").then(|| assigned_literal(&text, "noteSprite")).flatten();
        let strum = text.contains("onStrumCreation").then(|| assigned_literal(&text, ".sprite")).flatten();
        let Some(key) = note.clone().or(strum.clone()).map(|k| k.trim_end_matches(".png").to_owned()) else { continue };
        if !has_sheet(&key) {
            ctx.note("Skipped", format!("{}: note skin {key} isn't in the mod's images", s.rel));
            continue;
        }
        let strum = strum.map(|k| k.trim_end_matches(".png").to_owned()).filter(|k| *k != key && has_sheet(k));
        for id in s.target.split(',').filter(|t| !t.is_empty()) {
            per_song.insert(id.to_owned(), (key.clone(), strum.clone()));
        }
    }
    let mut made: std::collections::BTreeMap<(String, Option<String>), Option<String>> = Default::default();
    for (id, (key, strum)) in per_song {
        let style = made
            .entry((key.clone(), strum.clone()))
            .or_insert_with(|| match crate::skin_convert::sparrow_style_with(&ctx.out, &key, &key, strum.as_deref(), false) {
                Ok(st) => Some(st),
                Err(e) => {
                    ctx.note("Skipped", format!("note skin {key}: {e}"));
                    None
                }
            })
            .clone();
        let Some(style) = style else { continue };
        let path = ctx.out.join(format!("data/songs/{id}/{id}-metadata.json"));
        let Some(mut v) = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { continue };
        let pd = &mut v["playData"];
        if pd.get("noteStyle").and_then(|n| n.as_str()) == Some("pixel") {
            continue;
        }
        pd["noteStyle"] = json!(style);
        if write_json(&path, &v).is_ok() {
            ctx.note("Songs", format!("{id}: note skin {key}"));
        }
    }
}

fn write_report(ctx: &Ctx, o: &Outcome) -> Result<(), String> {
    let mut s = format!(
        "Converted from the Codename Engine mod \"{}\" by RM Engine.\n\n{} songs, {} characters, {} stages, {} story weeks.\n\n\
         This conversion carries the mod's data: songs, charts and their built-in events,\n\
         characters, stages and weeks. Its song and stage HScript is translated to Mixtape\n\
         (see Scripts below), along with its global, event and note type scripts; its state\n\
         and character scripts aren't converted yet.\n",
        ctx.title, o.songs, o.characters, o.stages, o.weeks
    );
    for (section, lines) in &ctx.report {
        s.push_str(&format!("\n{section}:\n"));
        for l in lines {
            s.push_str(&format!("  - {l}\n"));
        }
    }
    crate::psych::write_text(&ctx.out.join("conversion-report.txt"), &s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_codename_mods() {
        let d = std::env::temp_dir().join(format!("rm-cne-detect-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("songs/Philly Nice/charts")).unwrap();
        assert!(is_codename_mod(&d));
        fs::write(d.join("pack.json"), "{}").unwrap();
        assert!(!is_codename_mod(&d));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("data/characters")).unwrap();
        fs::write(d.join("data/characters/bf.json"), "{}").unwrap();
        assert!(!is_codename_mod(&d));
        fs::write(d.join("data/characters/pico.xml"), "<character/>").unwrap();
        assert!(is_codename_mod(&d));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn base_stages() {
        assert_eq!(base_stage("school-evil"), ("schoolEvil", true));
        assert_eq!(base_stage("stage"), ("mainStage", false));
    }
}
