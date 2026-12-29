//! A tiny virtual file system: game files are read from disk, through layers.
//!
//! An overlay folder can stand in for files the asset root lacks (audio the
//! official build embeds in its executable; see [`set_overlay`]).
//!
//! Mods ([`set_mods`]) sit on top, like Polymod: a mod's `images/x.png`
//! replaces `<root>/images/x.png`, directory listings include every layer, a
//! mod's `_append/<path>` is added to the end of a text file and
//! `_merge/<path>` patches a JSON file (a JSON Patch array, as Polymod reads).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_owned())
}

/// (asset root, folder): files missing under the root are looked up in the folder.
static OVERLAY: RwLock<Option<(PathBuf, PathBuf)>> = RwLock::new(None);

/// Serve `dir/<rel>` as `root/<rel>` when the root has no such file.
pub fn set_overlay(root: &Path, dir: &Path) {
    *OVERLAY.write().unwrap() = Some((root.to_owned(), dir.to_owned()));
}

/// (asset root, mod folders lowest priority first).
static MODS: RwLock<Option<(PathBuf, Vec<PathBuf>)>> = RwLock::new(None);

/// Layer these mod folders over `root` (later ones win).
pub fn set_mods(root: &Path, mods: Vec<PathBuf>) {
    *MODS.write().unwrap() = if mods.is_empty() { None } else { Some((root.to_owned(), mods)) };
}

/// The mod folders currently layered over the assets.
pub fn mods() -> Vec<PathBuf> {
    MODS.read().unwrap().as_ref().map(|(_, m)| m.clone()).unwrap_or_default()
}

/// The mod that goes over all the others for now: the one the song being
/// played is from, so two mods' own files of the same name don't mix.
static FIRST: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Put `m` (one of the mods in use) over the other mods, or none.
pub fn set_first(m: Option<PathBuf>) {
    *FIRST.write().unwrap() = m;
}

/// (asset root, folders): files the engine keeps for the player (their own
/// note skin, Psych Engine's note skins fetched later), layered under every mod.
static USER_LAYER: RwLock<Option<(PathBuf, Vec<PathBuf>)>> = RwLock::new(None);

/// Layer `dirs` over `root`, below the mods (their files have names no mod uses).
pub fn set_user_layer(root: &Path, dirs: &[PathBuf]) {
    *USER_LAYER.write().unwrap() = Some((root.to_owned(), dirs.to_vec()));
}

/// `path` relative to the mods' asset root, and the mod folders (the user
/// layer first, lowest).
fn mod_rel(path: &Path) -> Option<(PathBuf, Vec<PathBuf>)> {
    let user = USER_LAYER.read().unwrap().clone();
    let guard = MODS.read().unwrap();
    let (root, mods) = match (guard.as_ref(), &user) {
        (Some((root, mods)), Some((uroot, udirs))) if uroot == root => {
            let mut all = udirs.clone();
            all.extend(mods.iter().cloned());
            (root.clone(), all)
        }
        (Some((root, mods)), _) => (root.clone(), mods.clone()),
        (None, Some((uroot, udirs))) => (uroot.clone(), udirs.clone()),
        (None, None) => return None,
    };
    let rel = path.strip_prefix(&root).ok()?.to_owned();
    let mut mods = mods;
    if let Some(i) = FIRST.read().unwrap().as_ref().and_then(|f| mods.iter().position(|m| m == f)) {
        mods[i..].rotate_left(1);
    }
    Some((rel, mods))
}

/// The highest mod's own copy of `path`.
fn mod_file(path: &Path) -> Option<PathBuf> {
    let (rel, mods) = mod_rel(path)?;
    if rel.as_os_str().is_empty() {
        return None;
    }
    mods.iter().rev().map(|m| m.join(&rel)).find(|p| p.is_file())
}

/// Mods' `_append` and `_merge` edits to the file at `path`.
fn apply_mod_edits(path: &Path, data: Vec<u8>) -> Vec<u8> {
    let Some((rel, mods)) = mod_rel(path) else { return data };
    let mut data = data;
    for m in &mods {
        let append = m.join("_append").join(&rel);
        if let Ok(extra) = std::fs::read(&append) {
            if !data.ends_with(b"\n") && !data.is_empty() {
                data.push(b'\n');
            }
            data.extend_from_slice(&extra);
        }
        if rel.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
            let merge = m.join("_merge").join(&rel);
            if let Ok(patch) = std::fs::read(&merge) {
                match json_merge(&data, &patch) {
                    Ok(d) => data = d,
                    Err(e) => log::warn!("{}: {e}", merge.display()),
                }
            }
        }
    }
    data
}

fn parse_json(b: &[u8]) -> Result<serde_json::Value, String> {
    let text = String::from_utf8_lossy(b);
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
}

/// Polymod JSON merge: a JSON Patch array (`add`, `remove`, `replace`,
/// `move`, `copy`, `test`), or an object merged key by key. An array inside
/// the list is a group applied all or nothing: a failed `test` (or any
/// error) in it leaves the document as it was. A failed `test` at the top
/// level stops the rest of the list.
fn json_merge(base: &[u8], patch: &[u8]) -> Result<Vec<u8>, String> {
    use serde_json::Value;
    let mut doc = parse_json(base)?;
    match parse_json(patch)? {
        Value::Array(ops) => {
            for op in ops {
                match op {
                    Value::Array(group) => {
                        let mut trial = doc.clone();
                        match group.iter().try_for_each(|op| json_patch_op(&mut trial, op)) {
                            Ok(()) => doc = trial,
                            Err(e) if e.starts_with(TEST_FAILED) => log::debug!("json patch group skipped: {e}"),
                            Err(e) => log::warn!("json patch group {}: {e}", Value::Array(group)),
                        }
                    }
                    op => match json_patch_op(&mut doc, &op) {
                        Ok(()) => {}
                        Err(e) if e.starts_with(TEST_FAILED) => {
                            log::debug!("json patch stopped: {e}");
                            break;
                        }
                        Err(e) => log::warn!("json patch {op}: {e}"),
                    },
                }
            }
        }
        p @ Value::Object(_) => merge_objects(&mut doc, p),
        _ => return Err("merge file is neither a patch list nor an object".into()),
    }
    serde_json::to_vec(&doc).map_err(|e| e.to_string())
}

fn merge_objects(doc: &mut serde_json::Value, patch: serde_json::Value) {
    match (doc, patch) {
        (serde_json::Value::Object(d), serde_json::Value::Object(p)) => {
            for (k, v) in p {
                merge_objects(d.entry(k).or_insert(serde_json::Value::Null), v);
            }
        }
        (d, p) => *d = p,
    }
}

fn pointer_parts(ptr: &str) -> Vec<String> {
    ptr.split('/').skip(1).map(|p| p.replace("~1", "/").replace("~0", "~")).collect()
}

/// The value at a split JSON pointer.
fn walk<'a>(doc: &'a mut serde_json::Value, parts: &[String]) -> Result<&'a mut serde_json::Value, String> {
    use serde_json::Value;
    let mut cur = doc;
    for p in parts {
        cur = match cur {
            Value::Object(m) => m.get_mut(p).ok_or_else(|| format!("no key {p}"))?,
            Value::Array(a) => a.get_mut(p.parse::<usize>().map_err(|_| format!("bad index {p}"))?).ok_or_else(|| format!("no index {p}"))?,
            _ => return Err(format!("{p}: not a container")),
        };
    }
    Ok(cur)
}

/// Insert / set at a JSON pointer (`-` appends to an array).
fn json_add(doc: &mut serde_json::Value, ptr: &str, value: serde_json::Value, replace: bool) -> Result<(), String> {
    use serde_json::Value;
    let parts = pointer_parts(ptr);
    let Some((last, parents)) = parts.split_last() else {
        *doc = value;
        return Ok(());
    };
    match walk(doc, parents)? {
        Value::Object(m) => {
            m.insert(last.clone(), value);
        }
        Value::Array(a) if last == "-" => a.push(value),
        Value::Array(a) => {
            let i: usize = last.parse().map_err(|_| format!("bad index {last}"))?;
            if replace {
                *a.get_mut(i).ok_or("index out of range")? = value;
            } else if i <= a.len() {
                a.insert(i, value);
            } else {
                return Err("index out of range".into());
            }
        }
        _ => return Err("not a container".into()),
    }
    Ok(())
}

fn json_remove(doc: &mut serde_json::Value, ptr: &str) -> Result<serde_json::Value, String> {
    use serde_json::Value;
    let parts = pointer_parts(ptr);
    let (last, parents) = parts.split_last().ok_or("can't remove the root")?;
    match walk(doc, parents)? {
        Value::Object(m) => m.remove(last).ok_or_else(|| "no such key".into()),
        Value::Array(a) => {
            let i: usize = last.parse().map_err(|_| "bad index".to_string())?;
            (i < a.len()).then(|| a.remove(i)).ok_or_else(|| "index out of range".into())
        }
        _ => Err("not a container".into()),
    }
}

const TEST_FAILED: &str = "test failed:";

fn json_patch_op(doc: &mut serde_json::Value, op: &serde_json::Value) -> Result<(), String> {
    let kind = op.get("op").and_then(|v| v.as_str()).ok_or("no op")?;
    let path = op.get("path").and_then(|v| v.as_str()).ok_or("no path")?;
    let value = || op.get("value").cloned().ok_or("no value");
    match kind {
        "add" => json_add(doc, path, value()?, false),
        "replace" => json_add(doc, path, value()?, true),
        "remove" => json_remove(doc, path).map(|_| ()),
        "move" | "copy" => {
            let from = op.get("from").and_then(|v| v.as_str()).ok_or("no from")?;
            let v = if kind == "move" { json_remove(doc, from)? } else { doc.pointer(from).cloned().ok_or("no such path")? };
            json_add(doc, path, v, false)
        }
        "test" => {
            let found = doc.pointer(path);
            let pass = match op.get("value") {
                Some(v) => found == Some(v),
                None => found.is_some(),
            };
            let inverse = op.get("inverse").and_then(|v| v.as_bool()).unwrap_or(false);
            if pass != inverse {
                Ok(())
            } else {
                Err(format!("{TEST_FAILED} {path}"))
            }
        }
        _ => Err(format!("unknown op {kind}")),
    }
}

/// Where `path` would be in the overlay folder.
fn overlay(path: &Path) -> Option<PathBuf> {
    let guard = OVERLAY.read().unwrap();
    let (root, dir) = guard.as_ref()?;
    let rel = path.strip_prefix(root).ok()?;
    Some(dir.join(rel))
}

pub fn read(path: &Path) -> io::Result<Vec<u8>> {
    let data = match mod_file(path) {
        Some(m) => std::fs::read(m)?,
        None => read_base(path)?,
    };
    Ok(apply_mod_edits(path, data))
}

/// The file without any mod's changes.
fn read_base(path: &Path) -> io::Result<Vec<u8>> {
    if !path.is_file() {
        if let Some(o) = overlay(path).filter(|o| o.is_file()) {
            return std::fs::read(o);
        }
    }
    std::fs::read(path)
}

pub fn read_to_string(path: &Path) -> io::Result<String> {
    String::from_utf8(read(path)?).map_err(|_| bad("file is not UTF-8"))
}

pub fn is_file(path: &Path) -> bool {
    path.is_file() || overlay(path).is_some_and(|o| o.is_file()) || mod_file(path).is_some()
}

/// The mod supplying the file at `path`, if one replaces or adds it.
pub fn from_mod(path: &Path) -> Option<PathBuf> {
    let (rel, mods) = mod_rel(path)?;
    mods.iter().rev().find(|m| m.join(&rel).is_file()).cloned()
}

pub fn is_dir(path: &Path) -> bool {
    path.is_dir() || overlay(path).is_some_and(|o| o.is_dir()) || mod_rel(path).is_some_and(|(rel, mods)| mods.iter().any(|m| m.join(&rel).is_dir()))
}

pub fn exists(path: &Path) -> bool {
    is_file(path) || is_dir(path)
}

/// A directory listing entry.
#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

pub fn read_dir(path: &Path) -> io::Result<Vec<DirEntry>> {
    let base = read_dir_base(path);
    let Some((rel, mods)) = mod_rel(path) else { return base };
    // Every layer's entries, by name (case-insensitively).
    let found_base = base.is_ok();
    let mut out = base.unwrap_or_default();
    let mut found = found_base;
    let mut seen: std::collections::HashSet<String> = out.iter().map(|e| e.name.to_lowercase()).collect();
    for m in &mods {
        let Ok(rd) = std::fs::read_dir(m.join(&rel)) else { continue };
        found = true;
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if rel.as_os_str().is_empty() && name.starts_with('_') {
                // `_merge`, `_append`, `_polymod_meta.json`: not assets.
                continue;
            }
            if seen.insert(name.to_lowercase()) {
                out.push(DirEntry { path: path.join(&name), is_dir: e.file_type().map(|t| t.is_dir()).unwrap_or(false), name });
            }
        }
    }
    if found {
        Ok(out)
    } else {
        Err(io::ErrorKind::NotFound.into())
    }
}

fn read_dir_base(path: &Path) -> io::Result<Vec<DirEntry>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(path)? {
        let e = e?;
        out.push(DirEntry {
            name: e.file_name().to_string_lossy().into_owned(),
            path: e.path(),
            is_dir: e.file_type().map(|t| t.is_dir()).unwrap_or(false),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_songs_own_mod_goes_first() {
        let root = std::env::temp_dir().join(format!("rm_vfs_first_{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        for (m, text) in [(&a, "a"), (&b, "b")] {
            std::fs::create_dir_all(m).unwrap();
            std::fs::write(m.join("x.txt"), text).unwrap();
        }
        let x = root.join("game").join("x.txt");
        set_mods(&root.join("game"), vec![a.clone(), b]);
        assert_eq!(read_to_string(&x).unwrap(), "b");
        set_first(Some(a));
        assert_eq!(read_to_string(&x).unwrap(), "a");
        set_first(None);
        assert_eq!(read_to_string(&x).unwrap(), "b");
        set_mods(&root, vec![]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn patch_groups_and_tests() {
        let base = br#"{"pd":{"c":{}}}"#;
        let patch = br#"[
            [{"op":"test","path":"/pd/c/alt","inverse":true},{"op":"add","path":"/pd/c/alt","value":[]}],
            [{"op":"add","path":"/pd/c/alt/-","value":"sonic"}],
            [{"op":"test","path":"/pd/c/alt","inverse":true},{"op":"add","path":"/pd/c/alt","value":["lost"]}],
            [{"op":"test","path":"/pd/c/alt/0","value":"sonic"},{"op":"add","path":"/pd/ok","value":1}]
        ]"#;
        let out: serde_json::Value = serde_json::from_slice(&json_merge(base, patch).unwrap()).unwrap();
        assert_eq!(out, serde_json::json!({"pd":{"c":{"alt":["sonic"]},"ok":1}}));
    }
}
