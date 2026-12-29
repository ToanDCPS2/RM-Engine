//! Installing a mod from GameBanana (the launcher's mod browser): download
//! the file, unpack it safely, find the mod folder(s) in it, convert them
//! into RM Engine mods, move them into the mods folder and delete everything
//! downloaded. Runs on a worker thread; [`Install`] is shared with the UI.
//!
//! Nothing from a download is ever run: programs are left out when it's
//! unpacked, and scripts are translated to Mixtape by the converters.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;

use funkin_assets::gamebanana::archive::{self, ArchiveError, Limits};
use funkin_assets::gamebanana::classify::{self, Engine, ModRoot, Verdict};
use funkin_assets::gamebanana::fetch::{self, FetchError};
use funkin_assets::gamebanana::offsite::{self, Link};
use funkin_assets::gamebanana::{GbFile, ModProfile};

use crate::menus::mods::{self, ModKind};
use crate::psych::Progress;

/// What an installed mod remembers about where it came from.
pub const RECORD: &str = "gamebanana.json";

/// The steps, in order, as the progress list names them.
pub const STEPS: [&str; 5] = ["Download", "Unpack", "Look at the files", "Convert to an RM Engine mod", "Install and clean up"];

/// Shared with the launcher while an install runs.
#[derive(Default)]
pub struct Install {
    step: AtomicU8,
    pub bytes: AtomicU64,
    pub bytes_total: AtomicU64,
    pub entries: AtomicU64,
    pub entries_total: AtomicU64,
    pub convert: Progress,
    pub abort: AtomicBool,
    note: Mutex<String>,
}

impl Install {
    pub fn step(&self) -> usize {
        self.step.load(Ordering::Relaxed) as usize
    }

    fn set_step(&self, s: usize, note: &str) {
        self.step.store(s as u8, Ordering::Relaxed);
        self.set_note(note);
    }

    fn set_note(&self, note: &str) {
        if let Ok(mut n) = self.note.lock() {
            *n = note.to_owned();
        }
    }

    pub fn note(&self) -> String {
        self.note.lock().map(|n| n.clone()).unwrap_or_default()
    }

    /// How far the current step is (0..1).
    pub fn step_fraction(&self) -> f32 {
        let ratio = |a: &AtomicU64, b: &AtomicU64| {
            let t = b.load(Ordering::Relaxed);
            if t == 0 {
                0.0
            } else {
                (a.load(Ordering::Relaxed) as f32 / t as f32).min(1.0)
            }
        };
        match self.step() {
            // (A shared folder: by its files, their sizes aren't known.)
            0 if self.bytes_total.load(Ordering::Relaxed) == 0 => ratio(&self.entries, &self.entries_total),
            0 => ratio(&self.bytes, &self.bytes_total),
            1 => ratio(&self.entries, &self.entries_total),
            3 => self.convert.fraction(),
            _ => 0.0,
        }
    }

    /// The whole bar (0..1): each step weighted by how long it usually takes.
    pub fn fraction(&self) -> f32 {
        const W: [f32; 5] = [0.6, 0.15, 0.02, 0.18, 0.05];
        let s = self.step().min(4);
        W[..s].iter().sum::<f32>() + W[s] * self.step_fraction()
    }

    pub fn cancel(&self) {
        self.abort.store(true, Ordering::Relaxed);
    }

    fn cancelled(&self) -> bool {
        self.abort.load(Ordering::Relaxed)
    }
}

/// How it ended (an `Err` is a failure, with why).
#[derive(Debug)]
pub enum Outcome {
    Installed {
        /// The new folders in the mods folder.
        folders: Vec<String>,
        /// Files left out (programs, unsafe names).
        skipped: Vec<String>,
        /// Things worth telling (what a conversion left out).
        notes: Vec<String>,
    },
    /// Nothing installable in it: why, and links found in its notes.
    NotAMod { verdict: Verdict, links: Vec<String> },
    Cancelled,
}

/// A mod installed from GameBanana.
#[derive(Debug, Clone)]
pub struct Installed {
    pub folder: String,
    pub file: u64,
    pub file_added: u64,
    pub name: String,
    pub version: String,
    /// When it was installed (Unix seconds).
    pub installed: u64,
    /// The mod's card from the browser (`summary` in the record), if saved.
    pub summary: Option<serde_json::Value>,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct Record {
    #[serde(rename = "mod")]
    mod_id: u64,
    file: u64,
    name: String,
    version: String,
    file_name: String,
    file_added: u64,
    md5: String,
    url: String,
    installed: u64,
    /// The browser's card for the mod (name, thumbnail, ...), for its Installed tab.
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<serde_json::Value>,
}

/// Mods installed from GameBanana, by GameBanana mod id. One page can have
/// more than one mod (a part 1 and a part 2): the newest install is first.
pub fn installed() -> HashMap<u64, Vec<Installed>> {
    let mut out: HashMap<u64, Vec<Installed>> = HashMap::new();
    let Ok(rd) = fs::read_dir(mods::mods_dir()) else { return out };
    for e in rd.flatten() {
        let Ok(text) = fs::read_to_string(e.path().join(RECORD)) else { continue };
        let Ok(r) = serde_json::from_str::<Record>(&text) else { continue };
        if r.mod_id != 0 {
            out.entry(r.mod_id).or_default().push(
                Installed { folder: e.file_name().to_string_lossy().into_owned(), file: r.file, file_added: r.file_added, name: r.name, version: r.version, installed: r.installed, summary: r.summary },
            );
        }
    }
    for all in out.values_mut() {
        all.sort_by(|a, b| b.installed.cmp(&a.installed).then_with(|| a.folder.cmp(&b.folder)));
    }
    out
}

/// Keep the browser's card for the mod installed as `folder` in its record.
pub fn save_summary(folder: &str, summary: &serde_json::Value) {
    if folder.is_empty() || folder.contains(['/', '\\']) || folder == ".." {
        return;
    }
    let path = mods::mods_dir().join(folder).join(RECORD);
    let Ok(text) = fs::read_to_string(&path) else { return };
    let Ok(mut r) = serde_json::from_str::<Record>(&text) else { return };
    r.summary = Some(summary.clone());
    if let Err(e) = fs::write(&path, serde_json::to_string_pretty(&r).unwrap_or_default()) {
        log::warn!("{}: {e}", path.display());
    }
}

/// A folder name Windows and Linux both accept, from a mod's name.
pub fn folder_name(name: &str) -> String {
    let mut s: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut s: String = s.chars().take(64).collect();
    while s.ends_with(['.', ' ']) {
        s.pop();
    }
    let s = s.trim_start_matches('.').trim().to_owned();
    let stem = s.split('.').next().unwrap_or("").to_ascii_lowercase();
    if s.is_empty() || ["con", "prn", "aux", "nul"].contains(&stem.as_str()) || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.ends_with(|c: char| c.is_ascii_digit())) {
        return "GameBanana mod".into();
    }
    s
}

/// Move a folder, across drives if it has to.
fn move_dir(from: &Path, to: &Path) -> Result<(), String> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_dir(from, to)?;
    let _ = fs::remove_dir_all(from);
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for e in fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?.flatten() {
        let ft = e.file_type().map_err(|e| e.to_string())?;
        let dst = to.join(e.file_name());
        if ft.is_dir() {
            copy_dir(&e.path(), &dst)?;
        } else if ft.is_file() {
            fs::copy(e.path(), &dst).map_err(|err| format!("{}: {err}", dst.display()))?;
        }
    }
    Ok(())
}

/// Text in a download's notes, for links ("get it on Google Drive").
fn links_in(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    let mut read = 0usize;
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let ext = p.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let small = e.metadata().map(|m| m.len() <= 256 * 1024).unwrap_or(false);
            if small && ["txt", "md", "url", "html", "htm", "webloc", "desktop", "rtf", ""].contains(&ext.as_str()) && read < 64 {
                read += 1;
                if let Ok(bytes) = fs::read(&p) {
                    for l in classify::find_links(&String::from_utf8_lossy(&bytes)) {
                        if !out.contains(&l) {
                            out.push(l);
                        }
                    }
                }
            }
        }
    }
    out
}

/// Deletes the download folder however the install ends.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        if let Err(e) = fs::remove_dir_all(&self.0) {
            if self.0.exists() {
                log::warn!("install: couldn't delete {}: {e}", self.0.display());
            }
        }
        // The downloads folder itself, once nothing else is in it.
        let _ = fs::remove_dir(staging_root());
    }
}

/// Where downloads are unpacked (deleted afterwards).
pub fn staging_root() -> PathBuf {
    crate::settings::data_dir().join("downloads")
}

/// Steps 1 and 2 for a mod kept as loose files in a shared folder: every
/// file in it, put in `folder` (a mod right at the top gets a folder of its
/// own later, named after the mod). `None` when cancelled.
fn fetch_folder(link: &Link, folder: &str, dir: &Path, files_dir: &Path, st: &Install) -> Result<Option<archive::Extracted>, String> {
    let ended = |e: FetchError| match e {
        FetchError::Cancelled => Ok(None),
        e => Err(e.to_string()),
    };
    st.set_step(0, folder);
    st.bytes_total.store(0, Ordering::Relaxed);
    let mut files = match offsite::walk(link, &st.entries, &st.abort) {
        Ok(f) => f,
        Err(e) => return ended(e),
    };
    if !folder.is_empty() {
        files.iter_mut().for_each(|(p, _)| *p = format!("{}/{p}", folder.replace(['/', '\\'], "_")));
    }
    st.entries.store(0, Ordering::Relaxed);
    st.entries_total.store(files.len() as u64, Ordering::Relaxed);
    let parts = dir.join("parts");
    let _ = fs::remove_dir_all(&parts);
    let (got, programs) = match fetch::download_all(files, &parts, &st.entries, &st.bytes, &st.abort) {
        Ok(x) => x,
        Err(e) => return ended(e),
    };
    st.set_step(1, "");
    st.entries.store(0, Ordering::Relaxed);
    let x = archive::collect(&got, files_dir, Limits::for_archive(st.bytes.load(Ordering::Relaxed)), &st.abort, &st.entries);
    let _ = fs::remove_dir_all(&parts);
    match x {
        Ok(mut x) => {
            x.skipped.extend(programs);
            Ok(Some(x))
        }
        Err(ArchiveError::Cancelled) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Install `file` of mod `profile`. `assets_root` is the game's files (the
/// Psych converter reads the base game's characters from it).
pub fn run(profile: &ModProfile, file: &GbFile, assets_root: &Path, st: &Install) -> Result<Outcome, String> {
    let staging = Staging(staging_root().join(format!("{}-{}", profile.id, file.id)));
    let dir = &staging.0;
    let _ = fs::remove_dir_all(dir.join("files"));
    let _ = fs::remove_dir_all(dir.join("nested"));
    let _ = fs::remove_dir_all(dir.join("mods"));
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;

    let files_dir = dir.join("files");
    let unpack = |from: &Path, name: &str, to: &Path| {
        // (What was downloaded, for an archive inside it too.)
        let size = st.bytes.load(Ordering::Relaxed);
        match archive::extract(from, name, to, Limits::for_archive(size), &st.abort, &st.entries) {
            Ok(x) => Ok(Some(x)),
            Err(ArchiveError::Cancelled) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    };
    let got = match (&file.offsite, &file.loose) {
        (Some(link), Some(folder)) => fetch_folder(link, folder, dir, &files_dir, st)?,
        _ => {
            // 1. Download.
            st.set_step(0, &file.name);
            st.bytes_total.store(file.size, Ordering::Relaxed);
            let archive_path = dir.join("download.bin");
            let mut tries = 0;
            loop {
                match fetch::download(file, &archive_path, &st.bytes, &st.abort) {
                    Ok(()) => break,
                    Err(FetchError::Cancelled) => return Ok(Outcome::Cancelled),
                    Err(FetchError::Damaged) if tries == 0 => {
                        tries += 1;
                        log::warn!("install: {} arrived damaged, downloading again", file.name);
                    }
                    Err(e) => return Err(e.to_string()),
                }
            }

            // 2. Unpack.
            st.set_step(1, "");
            st.entries_total.store(archive::count_entries(&archive_path).unwrap_or(0) as u64, Ordering::Relaxed);
            let got = unpack(&archive_path, &file.name, &files_dir)?;
            let _ = fs::remove_file(&archive_path);
            got
        }
    };
    let Some(mut extracted) = got else { return Ok(Outcome::Cancelled) };

    // 3. Look at what's in it.
    st.set_step(2, "");
    let paths: Vec<&str> = extracted.entries.iter().map(|(p, _)| p.as_str()).collect();
    let mut verdict = classify::classify(&paths);
    let mut base = files_dir.clone();
    if let Verdict::Nested(inner) = &verdict {
        let inner_path: PathBuf = inner.split('/').fold(files_dir.clone(), |p, c| p.join(c));
        if inner_path.is_file() {
            st.set_step(1, inner);
            st.entries.store(0, Ordering::Relaxed);
            st.entries_total.store(archive::count_entries(&inner_path).unwrap_or(0) as u64, Ordering::Relaxed);
            let nested = dir.join("nested");
            let name = inner.rsplit('/').next().unwrap_or(inner).to_owned();
            let Some(x) = unpack(&inner_path, &name, &nested)? else { return Ok(Outcome::Cancelled) };
            st.set_step(2, "");
            let skipped = std::mem::take(&mut extracted.skipped);
            extracted = x;
            extracted.skipped.extend(skipped);
            let paths: Vec<&str> = extracted.entries.iter().map(|(p, _)| p.as_str()).collect();
            verdict = match classify::classify(&paths) {
                // Only one level of nesting.
                Verdict::Nested(_) => Verdict::Unknown,
                v => v,
            };
            base = nested;
        }
    }
    let roots = match verdict {
        Verdict::Mods(roots) => roots,
        // Files to copy over the game's own: the whole download is one mod.
        Verdict::ReplacesAssets if crate::psych::loose::find(&base).is_some() => vec![ModRoot { dir: String::new(), engine: Engine::Psych }],
        verdict => {
            let mut links = links_in(&base);
            for (url, _) in &profile.mirrors {
                if !links.contains(url) {
                    links.push(url.clone());
                }
            }
            return Ok(Outcome::NotAMod { verdict, links });
        }
    };
    if st.cancelled() {
        return Ok(Outcome::Cancelled);
    }

    // 4. Convert each mod folder.
    st.set_step(3, "");
    let staged_mods = dir.join("mods");
    fs::create_dir_all(&staged_mods).map_err(|e| format!("{}: {e}", staged_mods.display()))?;
    let mut ready: Vec<(PathBuf, String)> = Vec::new();
    let mut notes = Vec::new();
    for (k, root) in roots.iter().enumerate() {
        let src: PathBuf = root.dir.split('/').filter(|c| !c.is_empty()).fold(base.clone(), |p, c| p.join(c));
        // The mod's own folder name, else the GameBanana title.
        let name = match root.name() {
            Some(n) => folder_name(n),
            None if roots.len() > 1 => folder_name(&format!("{} ({})", profile.name, k + 1)),
            None => folder_name(&profile.name),
        };
        let mut staged = staged_mods.join(&name);
        let mut n = 2;
        while staged.exists() {
            staged = staged_mods.join(format!("{name} ({n})"));
            n += 1;
        }
        move_dir(&src, &staged)?;
        let kind = mods::read_mod(&staged).kind;
        st.set_note(&name);
        let out = match (kind, root.engine) {
            (ModKind::Rm, _) => staged.clone(),
            (ModKind::OldConverted, _) => return Err(format!("{name} was converted by an older RM Engine: install the original mod instead")),
            (ModKind::VSlice | ModKind::OldRm, _) => crate::rm_mod::convert_vslice(&staged, &st.convert).map_err(|e| format!("converting {name}: {e}"))?.dir,
            (ModKind::CopyOver, _) => {
                let o = crate::psych::convert_mod(&staged, assets_root, &st.convert).map_err(|e| format!("converting {name}: {e}"))?;
                notes.push(format!("{name} was made to replace the game's own files: its characters and songs were added as new ones instead (see conversion-report.txt in the mod)."));
                o.dir
            }
            (ModKind::Psych, _) | (ModKind::Unknown, Engine::Psych) => {
                let o = crate::psych::convert_mod(&staged, assets_root, &st.convert).map_err(|e| format!("converting {name}: {e}"))?;
                notes.push(format!("{name} was converted from Psych Engine: conversion-report.txt in the mod lists what was translated and what was left out."));
                if let bugs @ 1.. = o.mod_bugs {
                    notes.push(format!("{name} has {} of its own that need an update from its developer: they're listed in conversion-report.txt.", if bugs == 1 { "an issue".to_owned() } else { format!("{bugs} issues") }));
                }
                o.dir
            }
            (ModKind::Codename, _) => {
                let o = crate::codename::convert_mod(&staged, assets_root, &st.convert).map_err(|e| format!("converting {name}: {e}"))?;
                notes.push(format!("{name} was converted from Codename Engine: conversion-report.txt in the mod lists what was translated and what was left out."));
                o.dir
            }
            (ModKind::Unknown, Engine::VSlice | Engine::Codename) => return Err(format!("{name} isn't a mod RM Engine can read")),
        };
        if out != staged {
            // The converted copy replaces the original.
            let _ = fs::remove_dir_all(&staged);
        }
        let record = Record {
            mod_id: profile.id,
            file: file.id,
            name: profile.name.clone(),
            version: if file.version.is_empty() { profile.version.clone() } else { file.version.clone() },
            file_name: file.name.clone(),
            file_added: file.added,
            md5: file.md5.clone(),
            url: profile.page(),
            installed: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            summary: None,
        };
        let json = serde_json::to_string_pretty(&record).unwrap_or_default();
        fs::write(out.join(RECORD), json).map_err(|e| format!("{}: {e}", out.display()))?;
        ready.push((out, name));
        if st.cancelled() {
            return Ok(Outcome::Cancelled);
        }
    }

    // 5. Into the mods folder. A mod installed from the same GameBanana page
    // with the same folder name is replaced (an update or reinstall).
    st.set_step(4, "");
    let mods_dir = mods::mods_dir();
    fs::create_dir_all(&mods_dir).map_err(|e| format!("{}: {e}", mods_dir.display()))?;
    let previous = installed();
    let mut folders = Vec::new();
    for (out, name) in ready {
        let mut target = mods_dir.join(&name);
        let same_mod = previous.get(&profile.id).is_some_and(|all| all.iter().any(|p| p.folder.eq_ignore_ascii_case(&name)));
        if target.exists() && same_mod {
            let old = mods_dir.join(format!(".{name}.old"));
            let _ = fs::remove_dir_all(&old);
            fs::rename(&target, &old).map_err(|e| format!("{}: {e} (is the mod open somewhere?)", target.display()))?;
            if let Err(e) = move_dir(&out, &target) {
                let _ = fs::rename(&old, &target);
                return Err(e);
            }
            let _ = fs::remove_dir_all(&old);
        } else {
            let mut n = 2;
            while target.exists() {
                target = mods_dir.join(format!("{name} ({n})"));
                n += 1;
            }
            move_dir(&out, &target)?;
        }
        let folder = target.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or(name);
        log::info!("install: {} (GameBanana {}) installed as {folder}", profile.name, profile.id);
        folders.push(folder);
    }
    Ok(Outcome::Installed { folders, skipped: extracted.skipped, notes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names() {
        assert_eq!(folder_name("QT: Rewired"), "QT Rewired");
        assert_eq!(folder_name("  ...hidden  "), "hidden");
        assert_eq!(folder_name("a/b\\c?"), "a b c");
        assert_eq!(folder_name("CON"), "GameBanana mod");
        assert_eq!(folder_name("com1.txt"), "GameBanana mod");
        assert_eq!(folder_name("Mod."), "Mod");
        assert_eq!(folder_name(""), "GameBanana mod");
    }
}
