//! RM Engine mods, and converting a V-Slice mod into one.
//!
//! An RM Engine mod is a Polymod-style folder (`_polymod_meta.json`, the same
//! asset layout) whose scripts are Mixtape (`.tape`) and whose metadata says
//! so (`"rm_engine"`). Only RM Engine mods load. A V-Slice mod is converted:
//! a new folder next to it gets a copy of every file, each `.hxc` script
//! translated to `.tape` by `hx2tape`, and the metadata marked.

use std::fs;
use std::path::{Path, PathBuf};

use crate::psych::{Outcome, Progress};

/// The `_polymod_meta.json` key that makes a folder an RM Engine mod (its
/// value is the RM Engine version that made it).
pub const META_KEY: &str = "rm_engine";

/// Is `dir` an RM Engine mod?
pub fn is_rm_mod(dir: &Path) -> bool {
    fs::read_to_string(dir.join("_polymod_meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
        .is_some_and(|j| j.get(META_KEY).is_some_and(|v| !v.is_null()))
}

/// Mark metadata as an RM Engine mod's.
pub fn mark(meta: &mut serde_json::Value) {
    if let Some(o) = meta.as_object_mut() {
        o.insert(META_KEY.into(), serde_json::Value::String(env!("CARGO_PKG_VERSION").into()));
    }
}

/// Every file under `dir`, relative to it.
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
    progress.set("Reading the mod");
    let files = walk(src);
    progress.add_total(files.len() + 1);
    let mut translated = 0;
    let mut failed: Vec<String> = Vec::new();
    let unix = |p: &Path| p.to_string_lossy().replace('\\', "/");
    for rel in &files {
        let from = src.join(rel);
        let name = unix(rel);
        let lower = name.to_lowercase();
        let write = |to: &Path, bytes: Option<&[u8]>| -> Result<(), String> {
            if let Some(p) = to.parent() {
                fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
            }
            match bytes {
                Some(b) => fs::write(to, b).map(|_| ()),
                None => fs::copy(&from, to).map(|_| ()),
            }
            .map_err(|e| format!("{}: {e}", to.display()))
        };
        if lower.ends_with(".hxc") {
            progress.set(format!("Translating {name}"));
            let text = fs::read(&from).map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_owned()).map_err(|e| format!("{}: {e}", from.display()))?;
            match hx2tape::translate(&text, &name) {
                Ok(tape) => {
                    write(&out.join(rel).with_extension("tape"), Some(tape.as_bytes()))?;
                    translated += 1;
                }
                Err(e) => {
                    // Kept as it is, for whoever fixes it by hand; it won't run.
                    write(&out.join(rel), None)?;
                    // The first line, plus the compiler's own error line when that
                    // is all it says ("the translation doesn't compile:").
                    let mut lines = e.lines().map(str::trim).filter(|l| !l.is_empty());
                    let first = lines.next().unwrap_or("");
                    let why = if first.ends_with(':') { format!("{first} {}", lines.next().unwrap_or("").trim_start_matches("error: ")) } else { first.to_owned() };
                    failed.push(format!("{name}: {why}"));
                }
            }
        } else if lower == "_polymod_meta.json" {
            let text = fs::read_to_string(&from).map_err(|e| format!("{}: {e}", from.display()))?;
            let mut meta: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_else(|_| serde_json::json!({}));
            if !meta.is_object() {
                meta = serde_json::json!({});
            }
            mark(&mut meta);
            write(&out.join(rel), Some(serde_json::to_string_pretty(&meta).unwrap_or_default().as_bytes()))?;
        } else {
            if files.len() < 2000 || progress.fraction() < 1.0 {
                progress.set(format!("Copying {name}"));
            }
            write(&out.join(rel), None)?;
        }
        progress.tick();
    }
    if !out.join("_polymod_meta.json").is_file() {
        let mut meta = serde_json::json!({ "title": src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(), "api_version": crate::setup_screen::BASED_ON, "mod_version": "1.0.0" });
        mark(&mut meta);
        fs::write(out.join("_polymod_meta.json"), serde_json::to_string_pretty(&meta).unwrap_or_default()).map_err(|e| e.to_string())?;
    }
    let count = |dir: &str, ext: &str| fs::read_dir(out.join(dir)).into_iter().flatten().flatten().filter(|e| ext.is_empty() && e.path().is_dir() || !ext.is_empty() && e.path().extension().is_some_and(|x| x == ext)).count();
    let mut report = format!(
        "Converted from a V-Slice mod into an RM Engine mod by RM Engine {}.\n\n{translated} of {} scripts translated to Mixtape (.tape).\n",
        env!("CARGO_PKG_VERSION"),
        translated + failed.len()
    );
    if !failed.is_empty() {
        report.push_str("\nScripts that didn't translate (kept as .hxc; they don't run):\n");
        for f in &failed {
            report.push_str(&format!("  - {f}\n"));
        }
    }
    fs::write(out.join("conversion-report.txt"), report).map_err(|e| e.to_string())?;
    progress.tick();
    Ok(Outcome {
        dir: PathBuf::new(),
        songs: count("data/songs", ""),
        characters: count("data/characters", "json"),
        stages: count("data/stages", "json"),
        weeks: count("data/levels", "json"),
        scripts: translated,
        from: "V-Slice",
        notes: failed.iter().map(|f| format!("Scripts: {f}")).collect(),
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
        assert!(o.dir.join("scripts/songs/tune.tape").is_file());
        assert!(!o.dir.join("scripts/songs/tune.hxc").exists());
        assert!(o.dir.join("data/songs/tune/x.json").is_file());
        assert_eq!((o.scripts, o.songs), (1, 1));
        // The original is untouched.
        assert!(src.join("scripts/songs/tune.hxc").is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
