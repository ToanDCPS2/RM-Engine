//! Make the game folder from a validated installation.
//!
//! The installation's `assets/`, the TrueType fonts and the few files its
//! executable embeds are converted straight into `game/` next to this program
//! (see [`crate::convert`]). The installation itself is only read.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::convert::{convert_base, ConvertReport};
use crate::marker::{game_dir, write_marker, InstallMarker, MARKER_SCHEMA};
use crate::paths;
use crate::validate::{validate_installation, ValidationError};

/// Progress callback payload.
#[derive(Debug, Clone, Copy)]
pub struct ImportProgress {
    pub files_done: u64,
    pub files_total: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error(transparent)]
    Invalid(#[from] ValidationError),
    #[error("I/O error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> ImportError + '_ {
    move |source| ImportError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Validate `source`, convert it into `game/`, and write the first-boot marker.
pub fn import_installation(source: &Path, mut progress: impl FnMut(ImportProgress)) -> Result<InstallMarker, ImportError> {
    let inst = validate_installation(source)?;
    let data_dir = paths::data_dir();
    fs::create_dir_all(&data_dir).map_err(io_err(&data_dir))?;

    // What the executable embeds: fonts, audio and the credits.
    let work = data_dir.join("importing");
    let _ = fs::remove_dir_all(&work);
    let (fonts_dir, embedded) = (work.join("fonts"), work.join("embedded"));
    match crate::fonts::extract_embedded_fonts(&inst.executable, &fonts_dir) {
        Ok(n) => log::info!("extracted {n} fonts from {}", inst.executable.display()),
        Err(e) => log::warn!("could not extract fonts: {e}"),
    }
    crate::embedded::extract_all(&inst.install_dir, &embedded);
    let extra: Vec<(String, PathBuf)> = fs::read_dir(&fonts_dir)
        .map(|rd| rd.flatten().map(|e| (format!("shared/fonts/{}", e.file_name().to_string_lossy()), e.path())).collect())
        .unwrap_or_default();

    let game = game_dir();
    let overlay = embedded.is_dir().then_some(embedded.as_path());
    let result = convert_base(&inst.asset_root, overlay, &game, &extra, |p| progress(ImportProgress { files_done: p.done as u64, files_total: p.total as u64 }));
    let _ = fs::remove_dir_all(&work);
    let report = result.map_err(io_err(&game))?;
    finish(game, &report, inst.install_dir.clone(), inst.version_hint.clone()).map_err(io_err(&paths::marker_path()))
}

/// Log a finished conversion and write the marker for it.
pub(crate) fn finish(game: PathBuf, report: &ConvertReport, source_install_dir: PathBuf, version_hint: Option<String>) -> io::Result<InstallMarker> {
    log::info!(
        "made {}: {} songs, {} characters, {} stages, {} files ({} notes)",
        game.display(),
        report.songs,
        report.characters,
        report.stages,
        report.files,
        report.notes.len()
    );
    let marker = InstallMarker {
        schema: MARKER_SCHEMA,
        source_install_dir,
        asset_root: game,
        imported_at_unix: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        file_count: report.files as u64,
        total_bytes: report.bytes,
        song_count: report.songs,
        version_hint,
    };
    write_marker(&marker)?;
    Ok(marker)
}
