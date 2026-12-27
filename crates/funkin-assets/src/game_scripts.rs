//! The game's own scripts (`.hxc`), converted to Mixtape API scripts: all at
//! once, since they build on each other. Setup and V-Slice mods go through
//! [`translate`]; [`bring_up_to_date`] does it for a game folder made by an
//! older version, whose scripts were translated class by class.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::Mutex;

use crate::convert::rewrite_literals;
use crate::marker::InstallMarker;

/// How the game folder's scripts were converted (`script_version` in its
/// `mod.json`). Raise it when the converter changes what they should say:
/// existing games are then converted again.
pub const VERSION: u64 = 1;

/// Where scripts a player may have changed go when the game's are converted again.
pub const OLD_DIR: &str = "old-scripts";

/// One converted script.
pub struct Converted {
    pub tape: String,
    /// Why it isn't a Mixtape API script but the older class-by-class translation.
    pub kept: Option<String>,
}

fn words(src: &str) -> HashSet<&str> {
    src.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).collect()
}

fn class_names(src: &str) -> Vec<&str> {
    let mut v = vec![];
    let mut it = src.split_whitespace();
    while let Some(w) = it.next() {
        if w == "class" {
            v.extend(it.next().map(|n| n.trim_end_matches('{')));
        }
    }
    v
}

/// Convert `sources` (path under `assets/`, source), one result each, in order.
pub fn translate(sources: &[(String, String)]) -> Vec<Result<Converted, String>> {
    let clean = |s: &str| s.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    // The converter names files from `scripts/` down.
    let list: Vec<_> = sources.iter().map(|(p, s)| lua2tape::vslice::Source { path: p.strip_prefix("scripts/").unwrap_or(p).to_owned(), text: clean(s) }).collect();
    let outs = lua2tape::vslice::translate_all(&list);
    let mut kept: Vec<Option<String>> = outs.iter().map(|o| (!o.unsupported.is_empty()).then(|| o.unsupported.iter().cloned().collect::<Vec<_>>().join("; "))).collect();
    // A script that keeps its classes needs the ones it shares with others kept too.
    let names: Vec<Vec<&str>> = list.iter().map(|s| class_names(&s.text)).collect();
    let used: Vec<HashSet<&str>> = list.iter().map(|s| words(&s.text)).collect();
    loop {
        let mut more = None;
        'find: for a in (0..list.len()).filter(|i| kept[*i].is_some()) {
            for b in (0..list.len()).filter(|i| kept[*i].is_none()) {
                if names[a].iter().any(|n| used[b].contains(n)) || names[b].iter().any(|n| used[a].contains(n)) {
                    more = Some((b, a));
                    break 'find;
                }
            }
        }
        let Some((b, a)) = more else { break };
        kept[b] = Some(format!("shares a class with {}", list[a].path));
    }
    outs.into_iter()
        .zip(kept)
        .zip(sources.iter().zip(&list))
        .map(|((o, kept), ((path, _), src))| match kept {
            None => Ok(Converted { tape: o.tape, kept: None }),
            Some(why) => hx2tape::translate(&src.text, path).map(|tape| Converted { tape, kept: Some(why) }).map_err(|e| e.to_string()),
        })
        .collect()
}

/// What [`bring_up_to_date`] has to tell the player, once.
static NEWS: Mutex<Option<String>> = Mutex::new(None);

pub fn take_news() -> Option<String> {
    NEWS.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn read_meta(game: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&fs::read_to_string(game.join("mod.json")).ok()?).ok()
}

/// Convert the scripts of a game folder made by an older version again, from
/// the player's own copy of the game, or downloaded afresh. If neither can be
/// had now, the folder stays as it is and the next start tries again.
pub fn bring_up_to_date(game: &Path, marker: Option<&InstallMarker>) {
    let Some(meta) = read_meta(game).filter(|m| m["base_game"] == true) else { return };
    if meta["script_version"].as_u64().unwrap_or(0) >= VERSION {
        return;
    }
    let local = marker.map(|m| m.source_install_dir.join("assets")).filter(|d| d.is_absolute()).map(|d| installed_scripts(&d)).filter(|v| !v.is_empty());
    let sources = match local {
        Some(v) => v,
        None => match crate::download::fetch_scripts() {
            Ok(v) => v,
            Err(e) => {
                log::warn!("the game's scripts stay as they are for now: {e}");
                return;
            }
        },
    };
    match replace(game, &sources) {
        Ok(r) => {
            log::info!("converted the game's {} scripts to the Mixtape API ({} older ones kept in {OLD_DIR})", r.0, r.1);
            let mut text = "The game's scripts were converted to the Mixtape API".to_owned();
            if r.1 > 0 {
                text += &format!("; {} that may have your changes are kept in game/{OLD_DIR}", r.1);
            }
            *NEWS.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
        }
        Err(e) => log::warn!("converting the game's scripts: {e}"),
    }
}

/// The `.hxc` files under an installed game's `assets/scripts/`.
fn installed_scripts(assets: &Path) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut stack = vec!["scripts".to_owned()];
    while let Some(rel) = stack.pop() {
        let Ok(rd) = fs::read_dir(assets.join(&rel)) else { continue };
        for e in rd.flatten() {
            let r = format!("{rel}/{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                stack.push(r);
            } else if r.ends_with(".hxc") && !funkin_core::song::is_dropped_asset(&r) {
                if let Ok(t) = fs::read_to_string(e.path()) {
                    out.push((r, t));
                }
            }
        }
    }
    out.sort();
    out
}

/// Every file under `dir`, `/`-separated, relative to it.
fn files_in(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    let mut stack = vec![String::new()];
    while let Some(rel) = stack.pop() {
        let Ok(rd) = fs::read_dir(dir.join(&rel)) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            if e.path().is_dir() {
                stack.push(r);
            } else {
                out.push(r);
            }
        }
    }
    out.sort();
    out
}

/// Where the game's pictures went when it was laid out, worked out from the
/// folder itself: old key (lower case, no extension) → root path.
fn moved_art(files: &[String]) -> HashMap<String, String> {
    let mut m: HashMap<String, String> = HashMap::new();
    for group in ["characters", "stages", "skins"] {
        for f in files {
            let mut parts = f.splitn(3, '/');
            let (Some(g), Some(id), Some(below)) = (parts.next(), parts.next(), parts.next()) else { continue };
            if g != group {
                continue;
            }
            let key = match below.strip_suffix(".png") {
                Some(k) => k,
                // An Animate atlas is its folder.
                None => match below.strip_suffix("/Animation.json") {
                    Some(k) => k,
                    None => continue,
                },
            };
            let old = match (group, key) {
                ("characters", "icon") => format!("icons/icon-{id}"),
                ("characters", _) => format!("characters/{key}"),
                _ => key.to_owned(),
            };
            if group == "characters" && key.contains('/') {
                m.entry(key.to_lowercase()).or_insert_with(|| format!("/{group}/{id}/{key}"));
            }
            m.entry(old.to_lowercase()).or_insert_with(|| format!("/{group}/{id}/{key}"));
        }
    }
    m
}

fn same(a: &str, b: &str) -> bool {
    a.lines().map(str::trim_end).eq(b.lines().map(str::trim_end))
}

/// Put the scripts converted from `sources` in place of the game folder's.
/// Returns how many there are and how many old ones were kept aside.
fn replace(game: &Path, sources: &[(String, String)]) -> io::Result<(usize, usize)> {
    let files = files_in(game);
    let moved = moved_art(&files);
    let lookup = |s: &str| {
        if s.starts_with('/') || s.len() < 3 {
            return None;
        }
        moved.get(&s.split_once(':').map_or(s, |(_, k)| k).to_lowercase()).cloned()
    };
    // Each script's place next to what it belongs to, by (group, name).
    let mut at: BTreeMap<(&str, &str), &String> = BTreeMap::new();
    for f in &files {
        if let (Some((group, _)), Some((_, name))) = (f.split_once('/'), f.rsplit_once('/')) {
            if let Some(stem) = name.strip_suffix(".tape").or_else(|| name.strip_suffix(".hxc")) {
                at.entry((group, stem)).or_insert(f);
            }
        }
    }
    let mut writes = vec![];
    let mut aside = vec![];
    for ((path, src), out) in sources.iter().zip(translate(sources)) {
        let below = path.trim_start_matches("scripts/").trim_end_matches(".hxc");
        let shared = format!("shared/scripts/{below}");
        let (group, stem) = below.split_once('/').unwrap_or(("", below));
        let group = if group == "notekinds" { "notes" } else { group };
        let old = [format!("{shared}.tape"), format!("{shared}.hxc")].into_iter().find(|p| files.contains(p)).or_else(|| at.get(&(group, stem)).map(|p| (*p).clone()));
        let out = out.map_err(|e| io::Error::other(format!("{path}: {e}")))?;
        let dst = old.as_ref().map_or(shared, |p| p.trim_end_matches(".tape").trim_end_matches(".hxc").to_owned()) + ".tape";
        if let Some(old) = old {
            let was = fs::read_to_string(game.join(&old))?;
            let plain = hx2tape::translate(src.trim_start_matches('\u{feff}'), path).map(|t| rewrite_literals(&t, &lookup)).unwrap_or_default();
            if old.ends_with(".tape") && !same(&was, &plain) && !same(&was, &rewrite_literals(&out.tape, &lookup)) && !game.join(OLD_DIR).join(&old).exists() {
                aside.push((old.clone(), was));
            }
            if old != dst {
                writes.push((old, None));
            }
        }
        writes.push((dst, Some(rewrite_literals(&out.tape, &lookup))));
    }
    let put = |rel: &str, text: &str| -> io::Result<()> {
        let p = game.join(rel);
        fs::create_dir_all(p.parent().unwrap_or(game))?;
        let tmp = p.with_extension("new");
        fs::write(&tmp, text)?;
        fs::rename(&tmp, &p)
    };
    for (rel, text) in &aside {
        put(&format!("{OLD_DIR}/{rel}"), text)?;
    }
    for (rel, text) in &writes {
        match text {
            Some(t) => put(rel, t)?,
            None => fs::remove_file(game.join(rel))?,
        }
    }
    // Last, so an upgrade cut short is done again.
    let mut meta = read_meta(game).ok_or_else(|| io::Error::other("mod.json isn't readable"))?;
    meta["script_version"] = VERSION.into();
    meta["converted_by"] = format!("RM Engine {}", env!("CARGO_PKG_VERSION")).into();
    put("mod.json", &serde_json::to_string_pretty(&meta)?)?;
    Ok((sources.len(), aside.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(path: &str, text: &str) -> (String, String) {
        (path.to_owned(), text.to_owned())
    }

    #[test]
    fn scripts_sharing_a_class_stay_together() {
        // A class on a base the converter doesn't know keeps the old way, and
        // so does what uses it; the rest converts.
        let out = translate(&[
            src("scripts/modules/Odd.hxc", "class Odd extends SomethingElse { function new() { super('x'); } }"),
            src("scripts/songs/a.hxc", "class A extends Song { var o; function new() { super('a'); } function onUpdate(e) { o = new Odd(); } }"),
            src("scripts/songs/b.hxc", "class B extends Song { var n = 0; function new() { super('b'); } function onBeatHit(e) { n = n + 1; } }"),
        ]);
        let kept: Vec<bool> = out.iter().map(|o| o.as_ref().is_ok_and(|c| c.kept.is_some())).collect();
        assert_eq!(kept, [true, true, false]);
        assert!(out[2].as_ref().is_ok_and(|c| c.tape.contains("on beat")));
    }

    #[test]
    fn an_older_game_folder_is_converted_again() {
        let game = std::env::temp_dir().join(format!("rm-old-game-{}", std::process::id()));
        let _ = fs::remove_dir_all(&game);
        let put = |rel: &str, text: &str| {
            let p = game.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        let a = "class A extends Song { var n = 0; function new() { super('tune'); } function onBeatHit(e) { n = n + 1; } }";
        let k = "class K extends NoteKind { function new() { super('tune', 'Tune note'); } }";
        put("mod.json", r#"{ "base_game": true }"#);
        put("songs/tune/tune.tape", &format!("{}// my edit\n", hx2tape::translate(a, "scripts/songs/tune.hxc").unwrap()));
        put("notes/tune/tune.tape", &hx2tape::translate(k, "scripts/notekinds/tune.hxc").unwrap());
        let sources = [src("scripts/notekinds/tune.hxc", k), src("scripts/songs/tune.hxc", a)];
        assert_eq!(replace(&game, &sources).unwrap(), (2, 1));
        // The changed one is kept aside; both are the new kind now, each in its place.
        assert!(fs::read_to_string(game.join("old-scripts/songs/tune/tune.tape")).unwrap().contains("my edit"));
        assert!(fs::read_to_string(game.join("songs/tune/tune.tape")).unwrap().contains("on beat"));
        assert!(fs::read_to_string(game.join("notes/tune/tune.tape")).unwrap().contains("note.define"));
        assert_eq!(read_meta(&game).unwrap()["script_version"], VERSION);
        let _ = fs::remove_dir_all(&game);
    }

    #[test]
    fn finds_where_pictures_went() {
        let files = ["characters/bf/icon.png", "characters/bf/bf/Animation.json", "characters/otis/otis/flash.png", "stages/philly/philly/train.png"].map(str::to_owned);
        let m = moved_art(&files);
        assert_eq!(m["icons/icon-bf"], "/characters/bf/icon");
        assert_eq!(m["characters/bf"], "/characters/bf/bf");
        assert_eq!(m["characters/otis/flash"], "/characters/otis/otis/flash");
        assert_eq!(m["philly/train"], "/stages/philly/philly/train");
    }
}
