//! Path resolution for the game's files.
//!
//! The base game lives in `game/` next to the executable, laid out like an RM
//! mod (see `funkin_assets::convert`): every asset library is merged into
//! `shared/`, so `"week3:philly/train"` is `shared/images/philly/train.png`,
//! and a key that starts with `/` is a path from the root
//! (`"/stages/philly/train"` is `stages/philly/train.png`): art kept in a
//! song's, character's or stage's own folder.


use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::audio::Pcm;
use crate::gfx::atlas::Atlas;
use crate::gfx::text::Font;
use crate::gfx::{Gfx, TexId};

#[derive(Clone)]
pub struct Assets {
    pub root: PathBuf,
}

impl Assets {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Every library is `shared/` now.
    fn lib_dir(&self, _lib: &str) -> PathBuf {
        self.root.join("shared")
    }

    /// A shared folder: `shared/<sub>` (`images`, `sounds`, `music`,
    /// `shaders`, `videos`, `fonts`, `scripts`).
    pub fn shared(&self, sub: &str) -> PathBuf {
        self.root.join("shared").join(sub)
    }

    /// A data file that isn't a song, character, stage, skin or week
    /// (`ui/freeplay/albums/x.json`, `players/bf.json`, `dialogue/...`):
    /// `shared/data/<rel>`.
    pub fn data(&self, rel: &str) -> PathBuf {
        let base = self.root.join("shared").join("data");
        if rel.is_empty() {
            base
        } else {
            base.join(rel)
        }
    }

    /// A health icon by id (no extension): `characters/<id>/icon` when the
    /// character of that id keeps it, else `shared/images/icons/icon-<id>`.
    pub fn icon_path(&self, id: &str) -> PathBuf {
        let own = self.root.join("characters").join(id).join("icon.png");
        if funkin_core::vfs::is_file(&own) {
            return own;
        }
        self.image_path(&format!("icons/icon-{id}"))
    }

    /// A file by a path from the old asset tree (`shaders/x.frag`,
    /// `week3/sounds/x.ogg`, `data/ui/x.json`): where it is now. Tries the
    /// path from the root, then under `shared/` (a library's folder dropped).
    pub fn file(&self, rel: &str) -> PathBuf {
        let rel = rel.trim_start_matches('/');
        let direct = self.root.join(rel);
        if funkin_core::vfs::exists(&direct) {
            return direct;
        }
        let mut rest = rel;
        if let Some((first, after)) = rel.split_once('/') {
            if ["images/", "sounds/", "music/"].iter().any(|d| after.starts_with(d)) {
                rest = after;
            } else if first == "shared" {
                rest = after;
            }
        }
        let shared = self.root.join("shared").join(rest);
        // A mod's own folders are kept in `shared/misc`.
        let misc = self.root.join("shared/misc").join(rel);
        if !funkin_core::vfs::exists(&shared) && funkin_core::vfs::exists(&misc) {
            return misc;
        }
        shared
    }

    /// The data folder for [`Assets::data`] files.
    pub fn data_dir(&self) -> PathBuf {
        self.data("")
    }

    /// A path from the root for a `/`-led key (`/stages/x/bg` + `png`).
    fn rooted(&self, key: &str, ext: &str) -> Option<PathBuf> {
        let k = key.strip_prefix('/')?;
        Some(if ext.is_empty() { self.root.join(k) } else { self.root.join(format!("{k}.{ext}")) })
    }

    /// Resolve `"lib:key"` (or bare `key`, searched in `shared` then `default`).
    fn resolve(&self, spec: &str, sub: &str, ext: &str) -> PathBuf {
        let (lib, key) = spec.split_once(':').unwrap_or(("", spec));
        if let Some(p) = self.rooted(key, ext) {
            return p;
        }
        let try_lib = |l: &str| self.lib_dir(l).join(sub).join(format!("{key}.{ext}"));
        if lib.is_empty() {
            let shared = try_lib("shared");
            if funkin_core::vfs::exists(&shared) {
                return shared;
            }
        }
        try_lib(lib)
    }

    /// `Paths.image` with `Paths.currentLevel`: a bare key is looked up in the
    /// level library (a stage `directory`), then `shared`, then `default`.
    /// An empty `ext` returns the folder path (Animate atlases).
    pub fn level_image(&self, spec: &str, level: Option<&str>, ext: &str) -> PathBuf {
        let (lib, key) = spec.split_once(':').unwrap_or(("", spec));
        if let Some(p) = self.rooted(key, ext) {
            return p;
        }
        let file = if ext.is_empty() { key.to_owned() } else { format!("{key}.{ext}") };
        let at = |l: &str| self.lib_dir(l).join("images").join(&file);
        if !lib.is_empty() {
            return at(lib);
        }
        for l in level.into_iter().chain(["shared"]) {
            let c = at(l);
            if funkin_core::vfs::exists(&c) {
                return c;
            }
        }
        let own = at("");
        if ext == "png" && !funkin_core::vfs::exists(&own) {
            if let Some(p) = self.play_picture(key) {
                return p;
            }
        }
        own
    }

    /// The base game's ratings, combo numbers and countdown, by the plain
    /// names older engines gave them (`sick`, `num0`, `ready`).
    fn play_picture(&self, key: &str) -> Option<PathBuf> {
        let kind = match key {
            "ready" | "set" | "go" => "countdown",
            "sick" | "good" | "bad" | "shit" => "popup",
            _ if key.strip_prefix("num").is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit()) => "popup",
            _ => return None,
        };
        let p = self.root.join(format!("skins/funkin/ui/{kind}/funkin/{key}.png"));
        funkin_core::vfs::exists(&p).then_some(p)
    }

    pub fn image_path(&self, spec: &str) -> PathBuf {
        self.resolve(spec, "images", "png")
    }

    pub fn sound_path(&self, spec: &str) -> PathBuf {
        let path = self.resolve(spec, "sounds", "ogg");
        if funkin_core::vfs::exists(&path) {
            return path;
        }
        // The base game's own, by the plain name older engines gave it.
        let key = spec.split_once(':').map_or(spec, |(_, k)| k);
        let own = match key {
            "intro3" => "gameplay/countdown/funkin/introTHREE".to_owned(),
            "intro2" => "gameplay/countdown/funkin/introTWO".to_owned(),
            "intro1" => "gameplay/countdown/funkin/introONE".to_owned(),
            "introGo" => "gameplay/countdown/funkin/introGO".to_owned(),
            _ => format!("gameplay/gameover/{key}"),
        };
        let own = self.lib_dir("shared").join("sounds").join(format!("{own}.ogg"));
        if funkin_core::vfs::exists(&own) { own } else { path }
    }

    pub fn texture(&self, gfx: &mut Gfx, spec: &str) -> Result<TexId, String> {
        gfx.load_texture(&self.image_path(spec))
    }

    /// A texture with nearest-neighbour filtering when `smooth` is false (pixel art).
    pub fn texture_filtered(&self, gfx: &mut Gfx, spec: &str, smooth: bool) -> Result<TexId, String> {
        gfx.load_texture_filtered(&self.image_path(spec), smooth)
    }

    pub fn atlas_filtered(&self, gfx: &mut Gfx, spec: &str, smooth: bool) -> Result<Atlas, String> {
        Atlas::load_filtered(gfx, &self.image_path(spec).with_extension(""), smooth)
    }

    pub fn atlas(&self, gfx: &mut Gfx, spec: &str) -> Result<Atlas, String> {
        Atlas::load(gfx, &self.image_path(spec).with_extension(""))
    }

    /// An `AtlasText` font from `images/fonts/<name>`.
    pub fn font(&self, gfx: &mut Gfx, name: &str, upper: bool) -> Result<Font, String> {
        Font::load(gfx, &self.image_path(&format!("default:fonts/{name}")).with_extension(""), upper)
    }

    /// A TrueType font extracted at import: `<data>/fonts/<file>` (next to the
    /// copied assets, or in `%LOCALAPPDATA%\RM Engine\fonts`), or `assets/fonts/<file>`.
    pub fn ttf_path(&self, file: &str) -> Option<PathBuf> {
        let mut dirs = vec![self.root.join("shared").join("fonts")];
        if let Some(p) = self.root.parent() {
            dirs.push(p.join("fonts"));
        }
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(l).join("RM Engine").join("fonts"));
        }
        dirs.into_iter().map(|d| d.join(file)).find(|p| funkin_core::vfs::is_file(p))
    }

    /// `Paths.music(id/id)`.
    pub fn music_path(&self, id: &str) -> PathBuf {
        self.root.join("shared").join("music").join(id).join(format!("{id}.ogg"))
    }

    pub fn sound(&self, spec: &str) -> Option<Arc<Pcm>> {
        let p = self.sound_path(spec);
        match Pcm::load_ogg(&p) {
            Ok(pcm) => Some(Arc::new(pcm)),
            Err(e) => {
                log::warn!("sound: {e}");
                None
            }
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
}
