//! The `install.json` marker that lets later launches skip setup.

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::paths;

pub const MARKER_SCHEMA: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallMarker {
    pub schema: u32,
    /// The installed game it was made from; empty when it was downloaded.
    pub source_install_dir: PathBuf,
    /// The directory gameplay reads from.
    pub asset_root: PathBuf,
    pub imported_at_unix: u64,
    pub file_count: u64,
    pub total_bytes: u64,
    pub song_count: usize,
    pub version_hint: Option<String>,
}

/// Outcome of the boot-time asset check.
#[derive(Debug, Clone)]
pub enum AssetStatus {
    /// Assets are present; play from this root.
    Ready(InstallMarker),
    /// Setup must run. The string explains why, for display to the user.
    SetupRequired(String),
}

pub fn write_marker(marker: &InstallMarker) -> io::Result<()> {
    let path = paths::marker_path();
    let json = serde_json::to_string_pretty(marker).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(tmp, path)
}

pub fn load_marker() -> Option<InstallMarker> {
    let text = std::fs::read_to_string(paths::marker_path()).ok()?;
    serde_json::from_str(&text).ok()
}

/// Delete the marker (forces setup on next launch).
pub fn clear_marker() -> io::Result<()> {
    match std::fs::remove_file(paths::marker_path()) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        r => r,
    }
}

/// The base game's folder next to the executable: `game/`.
pub fn game_dir() -> PathBuf {
    paths::exe_dir().join(crate::convert::GAME_DIR)
}

fn ready(game: PathBuf, from: Option<InstallMarker>) -> AssetStatus {
    let m = from.unwrap_or(InstallMarker {
        schema: MARKER_SCHEMA,
        source_install_dir: PathBuf::new(),
        asset_root: PathBuf::new(),
        imported_at_unix: 0,
        file_count: 0,
        total_bytes: 0,
        song_count: 0,
        version_hint: None,
    });
    AssetStatus::Ready(InstallMarker { asset_root: game, ..m })
}

/// Run on every boot: decide whether gameplay may start. The game plays from
/// `game/` next to the executable. When that is missing but the installed game
/// it was once made from is still there, it's made again from that.
pub fn resolve_asset_root() -> AssetStatus {
    let game = game_dir();
    let marker = load_marker();
    if crate::convert::is_game_dir(&game) {
        crate::game_scripts::bring_up_to_date(&game, marker.as_ref());
        return ready(game, marker);
    }
    if let Some(m) = marker.filter(|m| !m.source_install_dir.as_os_str().is_empty()) {
        match crate::import::import_installation(&m.source_install_dir, |_| {}) {
            Ok(m) => return AssetStatus::Ready(m),
            Err(e) => log::info!("base game: {e}"),
        }
    }
    AssetStatus::SetupRequired(
        "No game assets have been set up yet. RM Engine does not include any of the game's art, \
         music or sounds: download them, or point it at your own copy of Friday Night Funkin'."
            .into(),
    )
}
