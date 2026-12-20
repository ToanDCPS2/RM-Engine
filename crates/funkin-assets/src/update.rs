//! New: checking GitHub for a newer RM Engine release, and updating to it.
//!
//! [`check`] lists the project's releases (pre-releases too: every RM Engine
//! release so far is one) and returns the newest if it's newer than this
//! build. [`install`] downloads that release's archive for this platform
//! (`RMEngine-<v>-windows-x64.zip` / `-linux-x64.tar.gz`), takes the game
//! binary out of it and puts it in place of the running one: the running
//! binary is renamed aside (`RMEngine.old.exe`, which Windows allows while it
//! runs) and removed on the next start by [`clean_up`]. Nothing else in the
//! game folder is touched.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::gamebanana::{agent, GbError};

/// The project's GitHub repository.
pub const REPO: &str = "ToanDCPS2/RM-Engine";

/// This build's version, as its tags write it (`0.5.4-c` → `0.5.4c`).
pub fn current_version() -> String {
    // Dev: `RUSTED_MIC_PRETEND_VERSION=0.5.4` to see the update line.
    match std::env::var("RUSTED_MIC_PRETEND_VERSION") {
        Ok(v) if !v.trim().is_empty() => normalise(&v),
        _ => normalise(env!("CARGO_PKG_VERSION")),
    }
}

/// `v0.5.4c`, `0.5.4-c` → `0.5.4c`.
fn normalise(v: &str) -> String {
    v.trim().trim_start_matches(['v', 'V']).replace('-', "").to_lowercase()
}

/// A version's numbers and its letter (`0.5.4c` → `[0, 5, 4], "c"`), for
/// ordering: `0.5.4` < `0.5.4b` < `0.5.4c` < `0.5.5`.
fn version_key(v: &str) -> (Vec<u64>, String) {
    let v = normalise(v);
    let split = v.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(v.len());
    let nums = v[..split].split('.').filter(|s| !s.is_empty()).map(|s| s.parse().unwrap_or(0)).collect();
    (nums, v[split..].to_owned())
}

/// Is `a` a newer version than `b`?
pub fn is_newer(a: &str, b: &str) -> bool {
    let (mut na, la) = version_key(a);
    let (mut nb, lb) = version_key(b);
    let n = na.len().max(nb.len());
    na.resize(n, 0);
    nb.resize(n, 0);
    (na, la) > (nb, lb)
}

/// A release newer than this build.
#[derive(Clone, Debug)]
pub struct Release {
    /// `0.5.5`.
    pub version: String,
    pub title: String,
    /// Its GitHub page.
    pub page: String,
    /// This platform's archive: name, size, download address.
    pub asset: Option<(String, u64, String)>,
}

/// This platform's archive suffix.
fn platform_suffix() -> &'static str {
    if cfg!(windows) {
        "-windows-x64.zip"
    } else {
        "-linux-x64.tar.gz"
    }
}

/// The newest release, if it's newer than this build.
pub fn check() -> Result<Option<Release>, GbError> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=10");
    let mut resp = agent().get(&url).header("Accept", "application/vnd.github+json").call().map_err(crate::gamebanana::net_error)?;
    let text = resp.body_mut().with_config().limit(4 << 20).read_to_string().map_err(|e| GbError::Offline(e.to_string()))?;
    let list: Value = serde_json::from_str(&text).map_err(|e| GbError::Bad(e.to_string()))?;
    let newest = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| !r.get("draft").and_then(|d| d.as_bool()).unwrap_or(false))
        .filter_map(|r| Some((r, r.get("tag_name")?.as_str()?)))
        .max_by(|(_, a), (_, b)| if is_newer(a, b) { std::cmp::Ordering::Greater } else if is_newer(b, a) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Equal });
    let Some((r, tag)) = newest else { return Ok(None) };
    if !is_newer(tag, &current_version()) {
        return Ok(None);
    }
    let s = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_owned();
    let asset = r.get("assets").and_then(|a| a.as_array()).into_iter().flatten().find_map(|a| {
        let name = a.get("name")?.as_str()?;
        let url = a.get("browser_download_url")?.as_str()?;
        name.ends_with(platform_suffix()).then(|| (name.to_owned(), a.get("size").and_then(|s| s.as_u64()).unwrap_or(0), url.to_owned()))
    });
    Ok(Some(Release { version: normalise(tag), title: s("name"), page: s("html_url"), asset }))
}

/// The game binary's file name in a release archive.
fn binary_name() -> &'static str {
    if cfg!(windows) {
        "RMEngine.exe"
    } else {
        "RMEngine"
    }
}

/// Where the running binary goes while the new one takes its place.
fn old_path(exe: &Path) -> PathBuf {
    if cfg!(windows) {
        exe.with_extension("old.exe")
    } else {
        exe.with_extension("old")
    }
}

/// Remove the binary an update left behind (call on start).
pub fn clean_up() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_path(&exe);
        if old.exists() {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// The game binary out of a release archive's bytes.
fn binary_from_archive(name: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let want = binary_name();
    let is_it = |path: &str| path.replace('\\', "/").rsplit('/').next() == Some(want);
    let mut out = Vec::new();
    if name.ends_with(".zip") {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| e.to_string())?;
            if f.is_file() && is_it(f.name()) {
                f.read_to_end(&mut out).map_err(|e| e.to_string())?;
                return Ok(out);
            }
        }
    } else {
        let mut t = tar::Archive::new(flate2::read::GzDecoder::new(bytes));
        for e in t.entries().map_err(|e| e.to_string())? {
            let mut e = e.map_err(|e| e.to_string())?;
            let path = e.path().map_err(|e| e.to_string())?.to_string_lossy().into_owned();
            if e.header().entry_type().is_file() && is_it(&path) {
                e.read_to_end(&mut out).map_err(|e| e.to_string())?;
                return Ok(out);
            }
        }
    }
    Err(format!("{name} has no {want}"))
}

/// Download `release`'s archive and put its binary in place of the running
/// one. `progress(done, total)` as bytes arrive. Restart the game after.
pub fn install(release: &Release, mut progress: impl FnMut(u64, u64)) -> Result<(), String> {
    let (name, size, url) = release.asset.clone().ok_or("This release has no download for this system")?;
    let mut resp = agent().get(&url).call().map_err(|e| e.to_string())?;
    let mut reader = resp.body_mut().with_config().limit(512 << 20).reader();
    let mut bytes = Vec::with_capacity(size as usize);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.to_string()),
        };
        bytes.extend_from_slice(&buf[..n]);
        progress(bytes.len() as u64, size);
    }
    if size > 0 && bytes.len() as u64 != size {
        return Err(format!("{name} arrived incomplete"));
    }
    let binary = binary_from_archive(&name, &bytes)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_extension("new");
    std::fs::write(&new, &binary).map_err(|e| format!("{}: {e}", new.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o755));
    }
    let old = old_path(&exe);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("{}: {e}", exe.display()))?;
    if let Err(e) = std::fs::rename(&new, &exe) {
        // Put the running one back.
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("{}: {e}", exe.display()));
    }
    log::info!("updated to {} ({name})", release.version);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_order() {
        assert!(is_newer("v0.5.4c", "0.5.4b"));
        assert!(is_newer("v0.5.5", "0.5.4c"));
        assert!(is_newer("v0.5.4b", "0.5.4"));
        assert!(is_newer("0.6", "0.5.9z"));
        assert!(!is_newer("v0.5.4c", "0.5.4-c"));
        assert!(!is_newer("v0.5.4", "0.5.4c"));
        assert_eq!(normalise("0.5.4-c"), "0.5.4c");
    }

    #[test]
    fn finds_the_binary_in_a_zip() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            z.start_file("README.md", o).unwrap();
            std::io::Write::write_all(&mut z, b"readme").unwrap();
            z.start_file(format!("RMEngine-9.9.9/{}", binary_name()), o).unwrap();
            std::io::Write::write_all(&mut z, b"binary").unwrap();
            z.finish().unwrap();
        }
        assert_eq!(binary_from_archive("x-windows-x64.zip", buf.get_ref()).unwrap(), b"binary");
    }
}
