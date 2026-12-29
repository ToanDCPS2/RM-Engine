//! New: the player's own note skin (Options > NOTE SKIN), in the spirit of
//! Psych Engine's note skin option and note colour menu.
//!
//! With the override on, every song uses the chosen skin instead of the note
//! style the song (V-Slice) or its mod picks. A skin is one of:
//! - Psych Engine's own sheets (`Default`, `Future`, `Chip`), from the
//!   game-files download (`psych/images/noteSkins/`);
//! - a Psych-style sheet in an enabled mod (`images/noteSkins/*.png` + `.xml`);
//! - any note style of the game or an enabled mod (`skins/<id>/skin.json`).
//!
//! Sheets drawn for Psych's RGB shader take the player's colours (Psych's
//! `arrowRGB`); other skins keep their own colours. A sheet is played as it
//! is: a small note style (`rm-user-<hash>`) in the user layer
//! (`<data>/note-skin`, see `vfs::set_user_layer`) names it and the colours,
//! and the engine reads the sheet itself (see `skin_convert`).

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::assets::Assets;
use crate::settings::Settings;

/// Psych Engine's note skins (`images/noteSkins/list.txt` plus Default):
/// (name, file suffix).
pub const PSYCH_SKINS: [(&str, &str); 3] = [("Default", ""), ("Future", "-future"), ("Chip", "-chip")];

/// The generated styles' prefix.
const USER_PREFIX: &str = "rm-user-";

/// One skin the player can pick.
#[derive(Clone, Debug)]
pub struct SkinEntry {
    pub id: String,
    pub name: String,
    /// Where it comes from: "Psych Engine", "Base game", or the mod's title.
    pub from: String,
    pub source: Source,
}

#[derive(Clone, Debug)]
pub enum Source {
    /// A Sparrow sheet (`.png` with its `.xml`) and its image key;
    /// `rgb`: drawn for Psych's RGB shader.
    Sheet { png: PathBuf, key: String, rgb: bool },
    /// A note style id.
    Style(String),
}

impl SkinEntry {
    pub fn rgb(&self) -> bool {
        matches!(self.source, Source::Sheet { rgb: true, .. })
    }
}

/// Where the player's generated note style lives (layered over the assets).
pub fn user_dir() -> PathBuf {
    crate::settings::data_dir().join("note-skin")
}

/// Layer [`user_dir`] over the assets (once the asset root is known).
pub fn mount(assets: &Assets) {
    funkin_core::vfs::set_user_layer(assets.root(), &[user_dir()]);
}

/// A mod folder's title (its metadata's), else its folder name.
fn mod_title(dir: &Path) -> String {
    crate::rm_mod::info(dir)
        .get("title")
        .and_then(|t| t.as_str().map(str::to_owned))
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default())
}

fn sheet_is_rgb(png: &Path) -> bool {
    let (Ok(bytes), Ok(xml)) = (funkin_core::vfs::read(png), funkin_core::vfs::read_to_string(&png.with_extension("xml"))) else { return false };
    crate::skin_convert::is_rgb_sheet(&xml, &bytes)
}

/// Psych Engine's skin `NOTE_assets<suffix>`: its image key and file.
fn psych_sheet(assets: &Assets, suffix: &str) -> Option<(String, PathBuf)> {
    let key = format!("psych:noteSkins/NOTE_assets{suffix}");
    let png = assets.image_path(&key);
    (funkin_core::vfs::is_file(&png) && funkin_core::vfs::is_file(&png.with_extension("xml"))).then_some((key, png))
}

/// Every skin there is now (the enabled mods' too), Psych's first.
pub fn list(assets: &Assets) -> Vec<SkinEntry> {
    let mut out = vec![];
    for (name, suffix) in PSYCH_SKINS {
        if let Some((key, png)) = psych_sheet(assets, suffix) {
            out.push(SkinEntry { id: format!("psych:{name}"), name: name.to_owned(), from: "Psych Engine".into(), source: Source::Sheet { png, key, rgb: true } });
        }
    }
    // Psych-style sheets in the enabled mods.
    for m in funkin_core::vfs::mods() {
        // (`images/`: a mod installed before the new layout.)
        let Some((rd, lib)) = [("shared/images/noteSkins", "shared:"), ("images/noteSkins", "")].iter().find_map(|(d, lib)| Some((std::fs::read_dir(m.join(d)).ok()?, *lib))) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) && p.with_extension("xml").is_file()).collect();
        files.sort();
        let title = mod_title(&m);
        let folder = m.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        for png in files {
            let stem = png.file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            // Psych names `NOTE_assets-future` "Future".
            let name = match stem.strip_prefix("NOTE_assets") {
                Some("") => "Default".to_owned(),
                Some(rest) => rest.trim_start_matches(['-', '_']).replace('_', " "),
                None => stem.clone(),
            };
            let rgb = sheet_is_rgb(&png);
            let key = format!("{lib}noteSkins/{stem}");
            out.push(SkinEntry { id: format!("sheet:{folder}/{stem}"), name, from: title.clone(), source: Source::Sheet { png, key, rgb } });
        }
    }
    // Note styles: the game's and the enabled mods'.
    let dir = assets.root().join("skins");
    let mut styles: Vec<(String, PathBuf)> = funkin_core::vfs::read_dir(&dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir)
        .map(|e| (e.name, e.path.join("skin.json")))
        .filter(|(_, p)| funkin_core::vfs::is_file(p))
        .filter(|(id, _)| !id.starts_with(USER_PREFIX))
        .collect();
    styles.sort();
    for (id, path) in styles {
        let v: Option<Value> = funkin_core::vfs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok());
        let name = v.as_ref().and_then(|v| v.get("name")?.as_str().map(str::to_owned)).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| id.clone());
        let from = match funkin_core::vfs::from_mod(&path) {
            Some(file) => file.ancestors().nth(3).map(mod_title).unwrap_or_else(|| "Mod".into()),
            None => "Base game".into(),
        };
        out.push(SkinEntry { id: format!("style:{id}"), name, from, source: Source::Style(id) });
    }
    out
}

/// A note style's file under `root`.
fn skin_file(root: &Path, id: &str) -> PathBuf {
    root.join("skins").join(id).join("skin.json")
}

/// The note style a song plays with: the player's skin (`over` from
/// [`override_style`]), unless it's missing, or the song is a pixel song and
/// the player keeps pixel songs' own notes.
pub fn song_style(assets: &Assets, song: String, over: Option<&(String, bool)>) -> String {
    let Some((id, pixel_too)) = over else { return song };
    if !funkin_core::vfs::is_file(&skin_file(assets.root(), id)) {
        return song;
    }
    if !pixel_too && style_is_pixel(assets, &song) {
        return song;
    }
    id.clone()
}

/// Is a note style's note art pixel art (`assets.note.isPixel`, from the
/// first style along its `fallback` chain that has note art)?
pub fn style_is_pixel(assets: &Assets, id: &str) -> bool {
    let mut id = id.to_owned();
    for _ in 0..8 {
        let p = skin_file(assets.root(), &id);
        let Some(v) = funkin_core::vfs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()) else { return false };
        if let Some(note) = v.pointer("/assets/note").filter(|n| !n.is_null()) {
            return note.get("isPixel").and_then(|b| b.as_bool()).unwrap_or(false);
        }
        match v.get("fallback").and_then(|f| f.as_str()) {
            Some(f) if f != id => id = f.to_owned(),
            _ => return false,
        }
    }
    false
}

/// The style the player's choice plays as, and whether pixel songs take it
/// too; `None` with the override off.
pub fn override_style(s: &Settings) -> Option<(String, bool)> {
    let p = &s.note_skin;
    if !p.override_on {
        return None;
    }
    let id = match p.skin.strip_prefix("style:") {
        Some(style) => style.to_owned(),
        None => std::fs::read_to_string(user_dir().join("style.txt")).ok()?.trim().to_owned(),
    };
    (!id.is_empty()).then_some((id, p.pixel_songs))
}

/// The note colours in use: the player's, unless Quant Notes picks them (then
/// plain red, white and dark red, which its recolouring turns into exactly the
/// quant's colour). Drum Mode's red and blue say which key to press, so there
/// the notes keep the default colours.
pub fn colours(s: &Settings) -> [[u32; 3]; 4] {
    if s.quant_notes && s.drum_mode {
        crate::settings::PSYCH_ARROW_RGB
    } else if s.quant_notes {
        [[0xFF0000, 0xFFFFFF, 0x500000]; 4]
    } else {
        s.note_skin.colors
    }
}

/// What a generated style is made from: changes when the skin, its file or
/// (for RGB sheets) the colours do.
fn stamp(entry: &SkinEntry, colours: [[u32; 3]; 4]) -> String {
    let Source::Sheet { png, rgb, .. } = &entry.source else { return String::new() };
    let size = funkin_core::vfs::read(png).map(|b| b.len()).unwrap_or(0);
    let colours = if *rgb { format!("{colours:?}") } else { String::new() };
    format!("{}|{size}|{colours}", entry.id)
}

/// FNV-1a, for a short stable style id.
fn hash(s: &str) -> u32 {
    s.bytes().fold(0x811c9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193))
}

/// Make the player's note style for a chosen sheet (in [`user_dir`]), if it
/// isn't made already. Nothing to do for a note style or with the override off.
pub fn prepare(assets: &Assets, s: &Settings) -> Result<(), String> {
    let p = &s.note_skin;
    if !p.override_on || p.skin.starts_with("style:") {
        return Ok(());
    }
    let entries = list(assets);
    let entry = entries.iter().find(|e| e.id == p.skin).ok_or_else(|| format!("note skin {} isn't installed (is its mod on?)", p.skin))?;
    let Source::Sheet { png, key, rgb } = &entry.source else { return Ok(()) };
    let st = stamp(entry, colours(s));
    let style = format!("{USER_PREFIX}{:08x}", hash(&st));
    let dir = user_dir();
    let made = std::fs::read_to_string(dir.join("style.txt")).ok().map(|t| t.trim().to_owned());
    if made.as_deref() == Some(style.as_str()) && skin_file(&dir, &style).is_file() {
        return Ok(());
    }
    let xml = funkin_core::vfs::read_to_string(&png.with_extension("xml")).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    crate::skin_convert::user_style(&dir, &style, &entry.name, key, &xml, rgb.then_some(colours(s)))?;
    std::fs::write(dir.join("style.txt"), &style).map_err(|e| e.to_string())?;
    log::info!("note skin: {} as {style}", entry.id);
    Ok(())
}

/// [`prepare`], logging a failure (the songs then keep their own styles).
pub fn prepare_or_warn(assets: &Assets, s: &Settings) {
    if let Err(e) = prepare(assets, s) {
        log::warn!("note skin: {e}");
        let _ = std::fs::remove_file(user_dir().join("style.txt"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hash_is_stable() {
        assert_eq!(super::hash(""), 0x811c9dc5);
        assert_ne!(super::hash("a"), super::hash("b"));
    }
}
