//! RM Engine mods, and converting a V-Slice mod into one.
//!
//! An RM Engine mod is a folder with a `mod.json` (`"rm_engine"`: the version
//! that made it) in RM Engine's own layout: a folder per song, character,
//! stage, skin and week, everything else in `shared/`, scripts in Mixtape
//! (`.tape`). Only RM Engine mods load; every other kind is converted once,
//! into a new folder next to the original.
//!
//! Mods from before 0.7.0 keep the old layout (`_polymod_meta.json`, `data/`,
//! `scripts/`, `images/`), which no longer loads: see [`old_layout`].

use std::fs;
use std::path::{Path, PathBuf};

use crate::psych::{Outcome, Progress};

/// The `_polymod_meta.json` key that makes a folder an RM Engine mod (its
/// value is the RM Engine version that made it).
pub const META_KEY: &str = "rm_engine";

/// Is `dir` an RM Engine mod? (Its `mod.json`, or the older `_polymod_meta.json`, says so.)
pub fn is_rm_mod(dir: &Path) -> bool {
    ["mod.json", "_polymod_meta.json"].iter().any(|f| {
        fs::read_to_string(dir.join(f))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
            .is_some_and(|j| j.get(META_KEY).is_some_and(|v| !v.is_null()))
    })
}

/// A mod's metadata: its `mod.json`, with whatever only the older
/// `_polymod_meta.json` says filled in.
pub fn info(dir: &Path) -> serde_json::Map<String, serde_json::Value> {
    let mut out = serde_json::Map::new();
    for f in ["_polymod_meta.json", "mod.json"] {
        if let Ok(serde_json::Value::Object(o)) = fs::read_to_string(dir.join(f)).map(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).unwrap_or_default()) {
            out.extend(o.into_iter().filter(|(_, v)| !v.is_null()));
        }
    }
    out
}

/// What to do with an RM Engine mod from before 0.7.0, whose files are in the
/// old layout and don't load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OldLayout {
    /// Written for RM Engine (or converted from V-Slice): converting moves its files.
    Update,
    /// Converted from Psych or Codename Engine by 0.6.0 or older: its scripts
    /// need a layer that's gone, so the original is converted again.
    ConvertOriginal,
}

/// Is the RM Engine mod in `dir` still in the layout from before 0.7.0?
pub fn old_layout(dir: &Path) -> Option<OldLayout> {
    if !is_rm_mod(dir) || dir.join("mod.json").is_file() || !["data", "scripts", "songs", "images"].iter().any(|d| dir.join(d).is_dir()) {
        return None;
    }
    let report = fs::read_to_string(dir.join("conversion-report.txt")).unwrap_or_default();
    let other = ["Converted from the Psych Engine mod", "Converted from the Codename Engine mod"].iter().any(|s| report.starts_with(s));
    Some(if other { OldLayout::ConvertOriginal } else { OldLayout::Update })
}

/// Was `dir` converted from a Codename Engine mod? (Its `mod.json` says so;
/// one from before that key, its conversion report.)
pub fn from_codename(dir: &Path) -> bool {
    let from = fs::read_to_string(dir.join("mod.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|j| Some(j.get("converted_from")?.as_str()?.to_owned()));
    match from {
        Some(f) => f == "codename",
        None => is_rm_mod(dir) && fs::read_to_string(dir.join("conversion-report.txt")).is_ok_and(|t| t.starts_with("Converted from the Codename Engine mod")),
    }
}

/// Mark metadata as an RM Engine mod's.
pub fn mark(meta: &mut serde_json::Value) {
    if let Some(o) = meta.as_object_mut() {
        o.insert(META_KEY.into(), serde_json::Value::String(env!("CARGO_PKG_VERSION").into()));
    }
}

/// Every file under `dir`, relative to it.
#[cfg(test)]
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![PathBuf::new()];
    while let Some(rel) = stack.pop() {
        let Ok(rd) = fs::read_dir(dir.join(&rel)) else { continue };
        for e in rd.flatten() {
            let r = rel.join(e.file_name());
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

/// A free folder name next to `src`: `<folder> (RM Engine)`, then numbered.
fn target_name(parent: &Path, folder: &str) -> String {
    let base = folder.trim_end_matches(" (V-Slice)").to_owned();
    let mut name = format!("{base} (RM Engine)");
    let mut n = 2;
    while parent.join(&name).exists() {
        name = format!("{base} (RM Engine {n})");
        n += 1;
    }
    name
}

/// Convert the V-Slice mod at `src` into a new RM Engine mod next to it.
/// The original is left as it is.
pub fn convert_vslice(src: &Path, progress: &Progress) -> Result<Outcome, String> {
    let parent = src.parent().ok_or("the mod has no parent folder")?;
    let folder = src.file_name().map(|f| f.to_string_lossy().into_owned()).ok_or("bad mod folder")?;
    let dst_name = target_name(parent, &folder);
    let tmp = parent.join(format!(".{dst_name}.converting"));
    let _ = fs::remove_dir_all(&tmp);
    let result = convert_into(src, &tmp, progress);
    match result {
        Ok(mut outcome) => {
            let dst = parent.join(&dst_name);
            fs::rename(&tmp, &dst).map_err(|e| {
                let _ = fs::remove_dir_all(&tmp);
                format!("{}: {e}", dst.display())
            })?;
            outcome.dir = dst;
            Ok(outcome)
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            Err(e)
        }
    }
}

fn convert_into(src: &Path, out: &Path, progress: &Progress) -> Result<Outcome, String> {
    progress.set("Converting the mod");
    progress.add_total(1);
    let folder = src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let mut meta: serde_json::Value = fs::read_to_string(src.join("_polymod_meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({ "title": folder, "api_version": crate::setup_screen::BASED_ON, "mod_version": "1.0.0" }));
    mark(&mut meta);
    let mut info = serde_json::json!({
        "id": folder,
        "title": meta.get("title").cloned().unwrap_or(serde_json::Value::Null),
        "description": meta.get("description").cloned().unwrap_or(serde_json::Value::Null),
        "version": meta.get("mod_version").cloned().unwrap_or(serde_json::Value::Null),
        "converted_from": "vslice",
        "converted_by": format!("RM Engine {}", env!("CARGO_PKG_VERSION")),
    });
    mark(&mut info);
    for k in ["contributors", "author", "license", "off_by_default"] {
        let v = meta.get(k).or_else(|| meta.get(&format!("rm_engine_{k}")));
        if let (Some(v), Some(o)) = (v.cloned(), info.as_object_mut()) {
            o.insert(k.into(), v);
        }
    }
    let writes = vec![("_polymod_meta.json".to_owned(), serde_json::to_string_pretty(&meta).unwrap_or_default().into_bytes())];
    let r = funkin_assets::convert::convert_tree(src, None, out, funkin_core::rmformat::Source::VSlice, &info, &[], &writes, |_| {}).map_err(|e| format!("{}: {e}", out.display()))?;
    let mut report = format!("Converted from a V-Slice mod into an RM Engine mod by RM Engine {}.\n\n", env!("CARGO_PKG_VERSION"));
    for n in &r.notes {
        report.push_str(&format!("  - {n}\n"));
    }
    fs::write(out.join("conversion-report.txt"), report).map_err(|e| e.to_string())?;
    progress.tick();
    Ok(Outcome {
        mod_bugs: 0,
        dir: PathBuf::new(),
        songs: r.songs,
        characters: r.characters,
        stages: r.stages,
        weeks: r.weeks,
        scripts: r.scripts,
        from: "V-Slice",
        notes: r.notes.iter().map(|f| format!("Layout: {f}")).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_a_vslice_mod() {
        let root = std::env::temp_dir().join(format!("rm-convert-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let src = root.join("Cool Mod");
        fs::create_dir_all(src.join("scripts/songs")).unwrap();
        fs::create_dir_all(src.join("data/songs/tune")).unwrap();
        fs::write(src.join("_polymod_meta.json"), r#"{"title":"Cool","api_version":"0.7.0"}"#).unwrap();
        fs::write(src.join("scripts/songs/tune.hxc"), "class TuneSong extends Song { function new() { super('tune'); } }").unwrap();
        fs::write(src.join("data/songs/tune/x.json"), "{}").unwrap();
        assert!(!is_rm_mod(&src));
        let o = convert_vslice(&src, &Progress::default()).unwrap();
        assert_eq!(o.dir, root.join("Cool Mod (RM Engine)"));
        assert!(is_rm_mod(&o.dir));
        assert!(o.dir.join("mod.json").is_file());
        assert!(o.dir.join("shared/scripts/songs/tune.tape").is_file(), "{:?}", walk(&o.dir));
        assert!(!o.dir.join("scripts/songs/tune.hxc").exists());
        // The original is untouched.
        assert!(src.join("scripts/songs/tune.hxc").is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
