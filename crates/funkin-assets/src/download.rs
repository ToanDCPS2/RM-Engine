//! Download the game's files from The Funkin' Crew's own public repository,
//! [FunkinCrew/Funkin.assets](https://github.com/FunkinCrew/Funkin.assets),
//! so a player needs nothing but RM Engine.
//!
//! RM Engine never ships or hosts those files: their licence doesn't allow
//! anyone but their owners to distribute them. The player reads that licence
//! and agrees to it before anything is downloaded (the setup screen and
//! `RMEngine setup --download` both show it), and the files come straight
//! from GitHub to their computer.
//!
//! The download is pinned to the commit the official [`ASSETS_VERSION`]
//! release was built from, so it always matches what the engine expects. Only
//! the files a desktop build ships are fetched (no `.mp3`s, which are for the
//! web build, and no Spaghetti, which RM Engine leaves out), about 800 MB.
//! Files are checked against the repository's checksums and kept in a staging
//! folder until everything is there, so an interrupted download picks up
//! where it stopped. Then they're converted into `game/`
//! next to the executable, like an import.
//!
//! With them come Psych Engine's dialogue box files ([`PSYCH_FILES`]), from
//! its public repository, for the dialogue of converted Psych mods.

use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use sha1::{Digest, Sha1};

use crate::convert::ConvertReport;
use crate::marker::{game_dir, InstallMarker};
use crate::paths;

/// The repository the files come from.
pub const REPO: &str = "FunkinCrew/Funkin.assets";
/// Its web page, for the agreement screen.
pub const REPO_URL: &str = "https://github.com/FunkinCrew/Funkin.assets";
/// The Funkin' release the files are from.
pub const ASSETS_VERSION: &str = "0.8.6";
/// The commit of [`REPO`] that release was built from (the `assets` submodule
/// of FunkinCrew/Funkin at tag `v0.8.6`).
pub const COMMIT: &str = "9300719cb261d23f72344807055be6d109c9949c";
/// Psych Engine's repository, for its dialogue box ([`PSYCH_FILES`]).
pub const PSYCH_REPO: &str = "ShadowMario/FNF-PsychEngine";
/// Its `0.7.3` tag.
pub const PSYCH_COMMIT: &str = "2dfa27773a3668e0c1b043a3fb4348942c8a6fb3";
/// Psych Engine's dialogue box (`DialogueBoxPsych`): the speech bubble, its
/// sounds and the default portraits, its chart editor's event icon, and the
/// note sheet its Hurt Notes are recoloured from. (repository path, size, git checksum);
/// they go in the `psych/` library. The setup screen lists what's
/// downloaded before the player agrees (`PSYCH_ROW` in `setup_screen.rs`):
/// add anything new from Psych Engine to that row's text too.
pub const PSYCH_FILES: &[(&str, u64, &str)] = &[
    ("assets/shared/images/speech_bubble.png", 189234, "2322f40ff5652c04f42c19afa9ee63f62a45e2ed"),
    ("assets/shared/images/speech_bubble.xml", 9686, "9d96d57bda1f16a3fb82e73f7f7b2e17b1f98daf"),
    ("assets/shared/sounds/dialogue.ogg", 6531, "1dac75b75d03c931d8ba3418105fb7da2f0e4d88"),
    ("assets/shared/sounds/dialogueClose.ogg", 19818, "c871e480368a1ee412ab90411e411c6dbf2a2679"),
    ("assets/shared/images/dialogue/bf.json", 987, "4dc20e1246c615db4172d6f5b251c1b07da52097"),
    ("assets/shared/images/dialogue/BF_Dialogue.png", 540363, "ba452f1e35d04356e7f8fc9b289f7027430ff2ac"),
    ("assets/shared/images/dialogue/BF_Dialogue.xml", 4980, "8ce0762b4b0d5d70b787660401ab0efa8a12ace3"),
    ("assets/shared/images/dialogue/gf.json", 807, "26ace75596bc1f55d1fd5419cb4397e0892d2a6b"),
    ("assets/shared/images/dialogue/GF_Dialogue.png", 396276, "423ca5a0ec7ba23b75d6ae329c1cd0cb8d31bca0"),
    ("assets/shared/images/dialogue/GF_Dialogue.xml", 5287, "77c7fb2d458d559a457ad73c36266a68a4ea8e57"),
    // The chart editor's event icon, for converted Psych events.
    ("assets/shared/images/eventArrow.png", 8264, "d048c4cd14d89ff0b26dd8bb4333983e8f77f23d"),
    // Its RGB-coded note sheet: Hurt Notes are drawn from it, recoloured
    // (`notestyle::psych_hurt_notes`).
    ("assets/shared/images/noteSkins/NOTE_assets.png", 653659, "355f6af64f1b37db93da53417b5e338e09f290fa"),
    ("assets/shared/images/noteSkins/NOTE_assets.xml", 4913, "0b0f27813bba367931139d155aab6c71616c1f49"),
    // Its other note skins, for Options > NOTE SKIN (with the sheet above).
    ("assets/shared/images/noteSkins/NOTE_assets-future.png", 571497, "393d0e0ec8e98da5d85fedfbc9ed58c382a0791d"),
    ("assets/shared/images/noteSkins/NOTE_assets-future.xml", 4929, "f1c236e5b610d24f0e57e25b2ab202a67a671c55"),
    ("assets/shared/images/noteSkins/NOTE_assets-chip.png", 169067, "7520009fb22c4fbf6712cb2eadc89dad546e9f94"),
    ("assets/shared/images/noteSkins/NOTE_assets-chip.xml", 4866, "60015e236e460cb0ceeac23ef4f3f84819eb0221"),
];

/// Roughly how much is downloaded, for text shown before the file list is in.
pub const APPROX_MB: u64 = 800;

/// Downloads running at once.
const WORKERS: usize = 8;
/// Tries per file before the download gives up.
const ATTEMPTS: u32 = 4;

/// One file to fetch.
#[derive(Debug, Clone)]
pub struct RemoteFile {
    /// Path in the repository.
    pub path: String,
    /// Path under the game's `assets/`.
    pub key: String,
    pub size: u64,
    /// Git's blob checksum.
    pub sha: String,
    /// Where to get it.
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Getting the file list.
    Listing,
    Downloading,
    /// Making the `game/` folder.
    Converting,
}

#[derive(Debug, Clone, Copy)]
pub struct DownloadProgress {
    pub stage: Stage,
    pub files_done: u64,
    pub files_total: u64,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("couldn't download {what}: {why}")]
    Network { what: String, why: String },
    #[error("GitHub sent something unexpected: {0}")]
    Unexpected(String),
    #[error("I/O error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the downloaded files failed a check: {0}")]
    Check(String),
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> DownloadError + '_ {
    move |source| DownloadError::Io { path: path.to_owned(), source }
}

fn net_err(what: &str) -> impl FnOnce(ureq::Error) -> DownloadError + '_ {
    move |e| DownloadError::Network { what: what.to_owned(), why: e.to_string() }
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    // ring, not aws-lc-rs: it builds without cmake or nasm. (Its missing
    // post-quantum key exchange doesn't matter for downloading public files.)
    #[allow(deprecated)]
    AGENT.get_or_init(|| {
        let tls = ureq::tls::TlsConfig::builder()
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent(concat!("RM-Engine/", env!("CARGO_PKG_VERSION")))
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .timeout_recv_body(Some(Duration::from_secs(30 * 60)))
            .build()
            .into()
    })
}

/// Percent-encode a repository path for a URL (some names have spaces).
fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn raw_url(path: &str) -> String {
    format!("https://raw.githubusercontent.com/{REPO}/{COMMIT}/{}", encode_path(path))
}

fn get_text(url: &str, what: &str) -> Result<String, DownloadError> {
    let mut resp = agent().get(url).header("Accept", "application/vnd.github+json").call().map_err(net_err(what))?;
    resp.body_mut().with_config().limit(64 << 20).read_to_string().map_err(net_err(what))
}

/// The licence the files are under (`LICENSE.md` of the pinned commit), for
/// the player to read before agreeing.
pub fn fetch_license() -> Result<String, DownloadError> {
    get_text(&raw_url("LICENSE.md"), "the licence")
}

/// Where a repository file goes under `assets/`, or `None` to leave it out.
///
/// `preload/` is the root of a desktop build's `assets/`; every other library
/// folder keeps its name. Left out: repository files, docs, the web build's
/// `.mp3`s, editor layouts under `exclude/` (except the credits, which a
/// desktop build has built in), and Spaghetti. Fonts are renamed later, from
/// their family names.
pub fn map_repo_path(path: &str) -> Option<String> {
    if !path.contains('/') || path.split('/').any(|s| s.starts_with('.')) {
        return None;
    }
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".mp3") || lower.ends_with(".md") || funkin_core::song::is_dropped_asset(path) {
        return None;
    }
    if let Some(rest) = path.strip_prefix("exclude/") {
        return (rest == "data/credits.json").then(|| rest.to_owned());
    }
    if path.starts_with("fonts/") {
        return (lower.ends_with(".ttf") || lower.ends_with(".otf")).then(|| path.to_owned());
    }
    Some(path.strip_prefix("preload/").unwrap_or(path).to_owned())
}

/// The files to download, from GitHub's listing of the pinned commit.
pub fn list_files() -> Result<Vec<RemoteFile>, DownloadError> {
    let url = format!("https://api.github.com/repos/{REPO}/git/trees/{COMMIT}?recursive=1");
    let text = get_text(&url, "the file list")?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| DownloadError::Unexpected(e.to_string()))?;
    if v["truncated"].as_bool() != Some(false) {
        return Err(DownloadError::Unexpected("the file list was incomplete".into()));
    }
    let tree = v["tree"].as_array().ok_or_else(|| DownloadError::Unexpected("no file list".into()))?;
    let mut out: Vec<RemoteFile> = tree
        .iter()
        .filter(|e| e["type"] == "blob")
        .filter_map(|e| {
            let path = e["path"].as_str()?;
            Some(RemoteFile {
                key: map_repo_path(path)?,
                path: path.to_owned(),
                size: e["size"].as_u64()?,
                sha: e["sha"].as_str()?.to_owned(),
                url: raw_url(path),
            })
        })
        .collect();
    out.extend(psych_files());
    out.sort_by(|a, b| a.key.cmp(&b.key));
    if !out.iter().any(|f| f.key == "data/songs/tutorial/tutorial-metadata.json") {
        return Err(DownloadError::Unexpected("the file list has no song data".into()));
    }
    Ok(out)
}

/// The game's own scripts from the pinned commit, as (path under `assets/`,
/// source): a game set up before its scripts were converted to the Mixtape
/// API gets them again (see [`crate::game_scripts`]).
pub fn fetch_scripts() -> Result<Vec<(String, String)>, DownloadError> {
    let files: Vec<RemoteFile> = list_files()?.into_iter().filter(|f| f.key.starts_with("scripts/") && f.key.ends_with(".hxc")).collect();
    let queue = Mutex::new(VecDeque::from(files));
    let out = Mutex::new(vec![]);
    let failure = Mutex::new(None);
    std::thread::scope(|s| {
        for _ in 0..WORKERS {
            s.spawn(|| loop {
                if failure.lock().unwrap().is_some() {
                    break;
                }
                let Some(f) = queue.lock().unwrap().pop_front() else { break };
                let got = get_text(&f.url, &f.path).and_then(|t| {
                    let mut h = blob_hasher(t.len() as u64);
                    h.update(t.as_bytes());
                    if hex(&h.finalize()) == f.sha { Ok(t) } else { Err(DownloadError::Unexpected(format!("{} arrived damaged", f.path))) }
                });
                match got {
                    Ok(t) => out.lock().unwrap().push((f.key, t)),
                    Err(e) => {
                        failure.lock().unwrap().get_or_insert(e);
                    }
                }
            });
        }
    });
    if let Some(e) = failure.into_inner().unwrap() {
        return Err(e);
    }
    let mut out = out.into_inner().unwrap();
    out.sort();
    Ok(out)
}

/// Psych Engine's dialogue box files, as downloads into the `psych/` library.
pub fn psych_files() -> Vec<RemoteFile> {
    PSYCH_FILES
        .iter()
        .map(|&(path, size, sha)| RemoteFile {
            key: format!("psych/{}", path.strip_prefix("assets/shared/").unwrap_or(path)),
            path: path.to_owned(),
            size,
            sha: sha.to_owned(),
            url: format!("https://raw.githubusercontent.com/{PSYCH_REPO}/{PSYCH_COMMIT}/{}", encode_path(path)),
        })
        .collect()
}

/// Where files wait until the download is complete.
pub fn staging_dir() -> PathBuf {
    paths::data_dir().join("download").join(&COMMIT[..12])
}

/// Where the fonts wait: beside the rest, as the converter gets them by name.
fn staged_fonts(dir: &Path) -> PathBuf {
    let mut name = dir.file_name().unwrap_or_default().to_owned();
    name.push("-fonts");
    dir.with_file_name(name)
}

fn staged_path(dir: &Path, f: &RemoteFile) -> PathBuf {
    match f.key.strip_prefix("fonts/") {
        Some(name) => staged_fonts(dir).join(name),
        None => f.key.split('/').fold(dir.to_owned(), |p, s| p.join(s)),
    }
}

/// Git's checksum of a file's bytes: SHA-1 of `blob <len>\0<bytes>`.
fn blob_hasher(len: u64) -> Sha1 {
    let mut h = Sha1::new();
    h.update(format!("blob {len}\0").as_bytes());
    h
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A file from an earlier, interrupted download that is already right.
fn already_staged(path: &Path, f: &RemoteFile) -> bool {
    let Ok(data) = fs::read(path) else { return false };
    if data.len() as u64 != f.size {
        return false;
    }
    let mut h = blob_hasher(f.size);
    h.update(&data);
    hex(&h.finalize()) == f.sha
}

enum Msg {
    /// Bytes received (negative: a failed try's bytes, taken back).
    Bytes(i64),
    FileDone,
    Failed(DownloadError),
}

/// Fetch one file into `to`, checking its size and checksum.
fn fetch(f: &RemoteFile, to: &Path, tx: &std::sync::mpsc::Sender<Msg>, abort: &AtomicBool) -> Result<(), DownloadError> {
    // (The whole name: `x.png` and `x.xml` may arrive at the same time.)
    let mut tmp = to.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    let mut resp = agent().get(&f.url).call().map_err(net_err(&f.path))?;
    let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
    let mut out = io::BufWriter::new(fs::File::create(&tmp).map_err(io_err(&tmp))?);
    let mut h = blob_hasher(f.size);
    let mut buf = vec![0u8; 64 * 1024];
    let mut got = 0u64;
    let result = loop {
        if abort.load(Ordering::Relaxed) {
            break Err(DownloadError::Unexpected("stopped".into()));
        }
        let n = match reader.read(&mut buf) {
            Ok(0) => break Ok(()),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => break Err(DownloadError::Network { what: f.path.clone(), why: e.to_string() }),
        };
        if let Err(e) = out.write_all(&buf[..n]) {
            break Err(io_err(&tmp)(e));
        }
        h.update(&buf[..n]);
        got += n as u64;
        let _ = tx.send(Msg::Bytes(n as i64));
    };
    let result = result.and_then(|()| out.flush().map_err(io_err(&tmp)));
    drop(out);
    let result = result.and_then(|()| {
        if got != f.size || hex(&h.finalize()) != f.sha {
            Err(DownloadError::Check(format!("{} arrived damaged", f.path)))
        } else {
            fs::rename(&tmp, to).map_err(io_err(to))
        }
    });
    if result.is_err() {
        let _ = tx.send(Msg::Bytes(-(got as i64)));
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Download the files (resuming an earlier try), convert them into
/// `game/`, and write the first-boot marker. Call only after the player
/// has agreed to the licence ([`fetch_license`]).
pub fn download_assets(mut progress: impl FnMut(DownloadProgress)) -> Result<InstallMarker, DownloadError> {
    let mut p = DownloadProgress { stage: Stage::Listing, files_done: 0, files_total: 0, bytes_done: 0, bytes_total: 0 };
    progress(p);
    let files = list_files()?;
    let dir = staging_dir();
    fs::create_dir_all(&dir).map_err(io_err(&dir))?;
    p.stage = Stage::Downloading;
    p.files_total = files.len() as u64;
    p.bytes_total = files.iter().map(|f| f.size).sum();

    let mut todo = VecDeque::new();
    for f in &files {
        let to = staged_path(&dir, f);
        if already_staged(&to, f) {
            p.files_done += 1;
            p.bytes_done += f.size;
        } else {
            // Big files first, so the last few minutes aren't one slow video.
            todo.push_back(f.clone());
        }
    }
    todo.make_contiguous().sort_by(|a, b| b.size.cmp(&a.size));
    progress(p);

    if !todo.is_empty() {
        let queue = Mutex::new(todo);
        let abort = AtomicBool::new(false);
        let (tx, rx) = channel::<Msg>();
        let mut failure = None;
        std::thread::scope(|s| {
            for _ in 0..WORKERS {
                let tx = tx.clone();
                let (queue, abort, dir) = (&queue, &abort, &dir);
                s.spawn(move || {
                    while !abort.load(Ordering::Relaxed) {
                        let Some(f) = queue.lock().unwrap().pop_front() else { break };
                        let to = staged_path(dir, &f);
                        if let Some(parent) = to.parent() {
                            if let Err(e) = fs::create_dir_all(parent) {
                                let _ = tx.send(Msg::Failed(io_err(parent)(e)));
                                abort.store(true, Ordering::Relaxed);
                                break;
                            }
                        }
                        let mut last = None;
                        for attempt in 0..ATTEMPTS {
                            if attempt > 0 {
                                std::thread::sleep(Duration::from_secs(1 << attempt));
                            }
                            match fetch(&f, &to, &tx, abort) {
                                Ok(()) => {
                                    last = None;
                                    break;
                                }
                                Err(e) => {
                                    log::warn!("download {} (try {}): {e}", f.path, attempt + 1);
                                    last = Some(e);
                                    if abort.load(Ordering::Relaxed) {
                                        break;
                                    }
                                }
                            }
                        }
                        match last {
                            None => {
                                let _ = tx.send(Msg::FileDone);
                            }
                            Some(e) => {
                                if !abort.swap(true, Ordering::Relaxed) {
                                    let _ = tx.send(Msg::Failed(e));
                                }
                                break;
                            }
                        }
                    }
                });
            }
            drop(tx);
            // Report from this thread as the workers go; ends when they all have.
            let mut last_report = std::time::Instant::now();
            for m in rx {
                match m {
                    Msg::Bytes(n) => p.bytes_done = p.bytes_done.saturating_add_signed(n),
                    Msg::FileDone => p.files_done += 1,
                    Msg::Failed(e) => {
                        failure.get_or_insert(e);
                    }
                }
                if last_report.elapsed() >= Duration::from_millis(50) {
                    last_report = std::time::Instant::now();
                    progress(p);
                }
            }
        });
        progress(p);
        if let Some(e) = failure {
            return Err(e);
        }
    }

    p.stage = Stage::Converting;
    p.files_done = 0;
    p.bytes_done = 0;
    progress(p);
    let game = game_dir();
    let report = convert_staged(&dir, &files, &game, |done, total| {
        p.files_done = done;
        p.files_total = total;
        progress(p);
    })?;
    if let Err(e) = fs::remove_dir_all(paths::data_dir().join("download")) {
        log::warn!("could not remove the download folder: {e}");
    }
    crate::import::finish(game, &report, PathBuf::new(), Some(format!("Funkin' {ASSETS_VERSION} files from {REPO}"))).map_err(io_err(&paths::marker_path()))
}

/// Remove what isn't in the download (half files of a try that was cut off),
/// so it doesn't end up in the game.
fn clear_strays(dir: &Path, wanted: &HashSet<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            clear_strays(&p, wanted);
        } else if !wanted.contains(&p) {
            let _ = fs::remove_file(&p);
        }
    }
}

/// Convert the complete download in `dir` into the game folder `game`.
fn convert_staged(dir: &Path, files: &[RemoteFile], game: &Path, mut progress: impl FnMut(u64, u64)) -> Result<ConvertReport, DownloadError> {
    clear_strays(dir, &files.iter().map(|f| staged_path(dir, f)).collect());
    // Only playable songs may replace a game folder.
    let registry = funkin_core::song::SongRegistry::new(dir);
    let meta = registry
        .load_metadata("tutorial", funkin_core::constants::DEFAULT_VARIATION)
        .map_err(|e| DownloadError::Check(e.to_string()))?;
    if !registry.inst_path("tutorial", &meta.play_data.characters.instrumental).is_file() {
        return Err(DownloadError::Check("Tutorial has no music".into()));
    }
    // Fonts go in under the names the executable's copies get.
    let mut fonts = vec![];
    for f in files.iter().filter(|f| f.key.starts_with("fonts/")) {
        let from = staged_path(dir, f);
        match crate::fonts::font_file_name_of(&fs::read(&from).map_err(io_err(&from))?) {
            Some(name) => fonts.push((format!("shared/fonts/{name}"), from)),
            None => log::warn!("{}: not a font this engine reads", f.path),
        }
    }
    crate::convert::convert_base(dir, None, game, &fonts, |c| progress(c.done as u64, c.total as u64)).map_err(io_err(game))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_repository_paths() {
        assert_eq!(map_repo_path("preload/data/songs/bopeebo/bopeebo-chart.json").as_deref(), Some("data/songs/bopeebo/bopeebo-chart.json"));
        assert_eq!(map_repo_path("songs/bopeebo/Inst.ogg").as_deref(), Some("songs/bopeebo/Inst.ogg"));
        assert_eq!(map_repo_path("shared/images/ui/a b.png").as_deref(), Some("shared/images/ui/a b.png"));
        assert_eq!(map_repo_path("exclude/data/credits.json").as_deref(), Some("data/credits.json"));
        assert_eq!(map_repo_path("fonts/vcr.ttf").as_deref(), Some("fonts/vcr.ttf"));
        for skip in [
            "LICENSE.md",
            ".github/labeler.yml",
            "preload/scripts/README.md",
            "preload/music/freakyMenu/freakyMenu.mp3",
            "exclude/data/ui/chart-editor/main-view.xml",
            "fonts/OFL.txt",
            "songs/spaghetti/Inst.ogg",
            "sserafim/images/x.png",
            "preload/.gitignore",
        ] {
            assert_eq!(map_repo_path(skip), None, "{skip}");
        }
    }

    #[test]
    fn encodes_urls() {
        assert_eq!(encode_path("sounds/static loop.ogg"), "sounds/static%20loop.ogg");
    }

    #[test]
    fn git_checksum() {
        // `git hash-object` of "hello\n".
        let mut h = blob_hasher(6);
        h.update(b"hello\n");
        assert_eq!(hex(&h.finalize()), "ce013625030ba8dba906f756967f9e9ca394464a");
    }

    /// Needs a V-Slice `assets/` tree laid out like a finished download:
    /// `RM_TEST_STAGED=<folder>` (fonts in `<folder>-fonts`), `RM_TEST_GAME=<new folder>`.
    #[test]
    #[ignore]
    fn converts_a_finished_download() {
        let (Some(dir), Some(game)) = (std::env::var_os("RM_TEST_STAGED"), std::env::var_os("RM_TEST_GAME")) else { return };
        let (dir, game) = (PathBuf::from(dir), PathBuf::from(game));
        let mut files = vec![];
        let mut stack = vec![(dir.clone(), String::new()), (staged_fonts(&dir), "fonts/".to_owned())];
        while let Some((d, at)) = stack.pop() {
            for e in fs::read_dir(d).unwrap().flatten() {
                let key = format!("{at}{}", e.file_name().to_string_lossy());
                if e.path().is_dir() {
                    stack.push((e.path(), format!("{key}/")));
                } else {
                    files.push(RemoteFile { path: key.clone(), key, size: 0, sha: String::new(), url: String::new() });
                }
            }
        }
        // Left by a try that was cut off.
        let stray = dir.join("images").join("half.png.part");
        fs::write(&stray, b"x").unwrap();
        let t = std::time::Instant::now();
        let mut last = (0, 0);
        let r = convert_staged(&dir, &files, &game, |a, b| {
            if last.1 == 0 {
                println!("first progress after {:?}", t.elapsed());
            }
            last = (a, b)
        })
        .unwrap();
        println!("{} songs, {} files, {} notes, {:?}", r.songs, r.files, r.notes.len(), t.elapsed());
        assert!(crate::convert::is_game_dir(&game) && !stray.exists() && last.0 == last.1);
    }
}
