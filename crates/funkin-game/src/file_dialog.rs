//! System file pickers and "open this folder", shared by the editors and the launcher.

use std::path::{Path, PathBuf};

/// Open a folder in the system file browser (made first if it's missing).
pub(crate) fn open_folder(p: &Path) {
    let _ = std::fs::create_dir_all(p);
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(p).spawn();
    #[cfg(not(windows))]
    let r = std::process::Command::new("xdg-open").arg(p).spawn();
    if let Err(e) = r {
        log::warn!("open {}: {e}", p.display());
    }
}

#[cfg(feature = "dialog")]
pub(crate) fn open_dialog(desc: &str, ext: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(desc, ext).pick_file()
}

#[cfg(feature = "dialog")]
pub(crate) fn save_dialog(name: &str, desc: &str, ext: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(desc, ext).set_file_name(name).save_file()
}

#[cfg(not(feature = "dialog"))]
pub(crate) fn open_dialog(_desc: &str, _ext: &[&str]) -> Option<PathBuf> {
    log::warn!("built without file dialogs");
    None
}

#[cfg(not(feature = "dialog"))]
pub(crate) fn save_dialog(_name: &str, _desc: &str, _ext: &[&str]) -> Option<PathBuf> {
    log::warn!("built without file dialogs");
    None
}
