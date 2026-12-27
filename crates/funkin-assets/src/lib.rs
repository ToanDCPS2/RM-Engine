//! # funkin-assets
//!
//! First-boot setup for the port. This crate never contains game assets. It:
//!
//! 1. [`detect`]: scans common Windows install locations (Steam libraries, itch,
//!    Program Files, ...) for an official Funkin' installation.
//! 2. [`validate`]: checks that a folder really looks like an official
//!    distribution (executable, `assets/` layout, parsable song data, audio).
//! 3. [`import`]: converts the installation into the `game/` folder next to the
//!    executable ([`convert`]). Or [`download`] fetches the files from The
//!    Funkin' Crew's public repository, after the player agrees to their
//!    licence, and converts those.
//! 4. [`marker`]: writes `install.json` so later launches skip setup, and
//!    re-checks it on every boot.
//!
//! The whole crate is optional. The game binary only uses it behind the
//! `importer` cargo feature, and gameplay code only ever sees an asset root path.

pub mod convert;
pub mod credits;
pub mod detect;
pub mod download;
pub mod embedded;
pub mod fonts;
pub mod gamebanana;
pub mod import;
pub mod game_scripts;
pub mod marker;
pub mod update;
pub mod paths;
pub mod validate;

pub use detect::scan_common_locations;
pub use download::{download_assets, fetch_license, DownloadError, DownloadProgress};
pub use import::{import_installation, ImportProgress};
pub use marker::{load_marker, resolve_asset_root, AssetStatus, InstallMarker};
pub use validate::{validate_installation, Installation, ValidationError};
