//! Stage and character data (`data/stages/*.json`, `data/characters/*.json`).
//! Ports of `StageData.hx` and `CharacterData.hx`.

use serde::{Deserialize, Deserializer, Serialize};
use std::path::{Path, PathBuf};

use crate::song::{read_json, SongError};

fn one() -> f64 {
    1.0
}
fn ones() -> [f64; 2] {
    [1.0, 1.0]
}
fn fps24() -> f64 {
    24.0
}
fn sing_time() -> f64 {
    8.0
}
fn sparrow() -> String {
    "sparrow".to_owned()
}

/// Accepts either `1.5` or `[1.5, 1.5]`.
fn scale_pair<'de, D: Deserializer<'de>>(d: D) -> Result<[f64; 2], D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum S {
        One(f64),
        Two([f64; 2]),
    }
    Ok(match S::deserialize(d)? {
        S::One(v) => [v, v],
        S::Two(v) => v,
    })
}

/// One animation of a character or prop (`AnimationData`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationData {
    pub name: String,
    #[serde(default)]
    pub prefix: String,
    /// Per-animation atlas (multi-atlas characters).
    #[serde(default)]
    pub asset_path: Option<String>,
    #[serde(default)]
    pub offsets: [f64; 2],
    #[serde(default)]
    pub looped: bool,
    #[serde(default = "fps24")]
    pub frame_rate: f64,
    #[serde(default)]
    pub frame_indices: Vec<i32>,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    /// Texture atlases: `framelabel` (default) or `symbol`.
    #[serde(default)]
    pub anim_type: Option<String>,
    /// RM: the offset used instead when the character is mirrored (`other_side: mirror`).
    #[serde(default, rename = "rmOffsetMirrored", skip_serializing_if = "Option::is_none")]
    pub offsets_mirrored: Option<[f64; 2]>,
}

/// Port of `CharacterData`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterData {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub name: String,
    /// `sparrow`, `multisparrow`, `animateatlas`, `multianimateatlas`, `packer`.
    #[serde(default = "sparrow")]
    pub render_type: String,
    pub asset_path: String,
    #[serde(default = "one")]
    pub scale: f64,
    /// Global offsets.
    #[serde(default)]
    pub offsets: [f64; 2],
    #[serde(default)]
    pub camera_offsets: [f64; 2],
    #[serde(default)]
    pub is_pixel: bool,
    #[serde(default = "one")]
    pub dance_every: f64,
    /// Steps a sing animation is held before returning to idle.
    #[serde(default = "sing_time")]
    pub sing_time: f64,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub starting_animation: Option<String>,
    #[serde(default)]
    pub animations: Vec<AnimationData>,
    /// Game over camera settings (`CharacterDeathData`).
    #[serde(default)]
    pub death: Option<DeathData>,
    /// RM Engine: a Codename Engine character's texture atlas, placed the way
    /// Codename places it (from the converter): `stage` (`applyStageMatrix`, its
    /// default) or `bounds`; empty for other characters.
    #[serde(default)]
    pub codename_atlas: String,
    /// From an RM `character.json`: `mirror` or `keep` (the default) on the
    /// side the art doesn't face.
    #[serde(default = "keep_side", rename = "rmOtherSide")]
    pub rm_other_side: String,
    /// From an RM `character.json`: which way the art faces, if it says.
    #[serde(default, rename = "rmFaces")]
    pub rm_faces: Option<String>,
    /// From an RM `character.json`: camera drift (scroll factor).
    #[serde(default = "ones", rename = "rmParallax")]
    pub rm_parallax: [f64; 2],
    /// RM `sing.interrupts`: a sung note cuts off an animation still playing.
    #[serde(default, rename = "rmSingInterrupts")]
    pub rm_sing_interrupts: bool,
    /// RM `hitbox`: corner from the feet, then size.
    #[serde(default, rename = "rmHitbox")]
    pub rm_hitbox: Option<[f64; 4]>,
    #[serde(skip)]
    pub id: String,
}

fn keep_side() -> String {
    "keep".into()
}

/// Port of `CharacterDeathData`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeathData {
    #[serde(default)]
    pub camera_offsets: [f64; 2],
    #[serde(default = "one")]
    pub camera_zoom: f64,
    /// Seconds between the death and the game over screen.
    #[serde(default)]
    pub pre_transition_delay: f64,
}

impl Default for DeathData {
    fn default() -> Self {
        Self { camera_offsets: [0.0, 0.0], camera_zoom: 1.0, pre_transition_delay: 0.0 }
    }
}

/// A character slot on a stage.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageCharacter {
    #[serde(default)]
    pub z_index: i32,
    /// Position of the character's feet.
    #[serde(default)]
    pub position: [f64; 2],
    #[serde(default)]
    pub camera_offsets: [f64; 2],
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(default = "ones")]
    pub scroll: [f64; 2],
    /// From an RM `stage.json`: the slot's camera node, when it's a fixed
    /// point rather than the character's middle plus `camera_offsets`.
    #[serde(default, rename = "rmCameraNode", skip_serializing_if = "Option::is_none")]
    pub rm_camera_node: Option<[f64; 2]>,
}

/// A camera node an RM stage adds (beyond `player`/`opponent`/`spectator`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CameraNode {
    pub name: String,
    pub x: f64,
    pub y: f64,
}

fn zoom_return() -> [f64; 2] {
    [crate::rmformat::stage::ZOOM_RETURN_VSLICE; 2]
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StageCharacters {
    #[serde(default)]
    pub bf: Option<StageCharacter>,
    #[serde(default)]
    pub dad: Option<StageCharacter>,
    #[serde(default)]
    pub gf: Option<StageCharacter>,
}

/// A stage prop (`StageDataProp`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageProp {
    #[serde(default)]
    pub name: String,
    /// Image key, or `#RRGGBB` for a solid colour block.
    pub asset_path: String,
    #[serde(default)]
    pub position: [f64; 2],
    #[serde(default)]
    pub z_index: i32,
    #[serde(default)]
    pub is_pixel: bool,
    #[serde(default = "ones", deserialize_with = "scale_pair")]
    pub scale: [f64; 2],
    #[serde(default = "one")]
    pub alpha: f64,
    #[serde(default)]
    pub dance_every: f64,
    #[serde(default = "ones")]
    pub scroll: [f64; 2],
    #[serde(default = "sparrow")]
    pub anim_type: String,
    #[serde(default)]
    pub starting_animation: Option<String>,
    #[serde(default)]
    pub animations: Vec<AnimationData>,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub angle: f64,
    /// Tint, e.g. `#FFFFFF`.
    #[serde(default)]
    pub color: Option<String>,
    /// RM Engine: a blend mode (`add`, `multiply`, `screen`, `subtract`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<String>,
    /// RM Engine: Codename's skew in degrees (`skewx`, `skewy`).
    #[serde(default, skip_serializing_if = "is_zero_pair")]
    pub skew: [f64; 2],
    /// RM Engine: Codename's `zoomfactor` (how much camera zoom the prop takes; 1 = all).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub zoom_factor: f64,
    /// RM Engine: drawn upside down.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip_y: bool,
    /// Texture atlas options.
    #[serde(default)]
    pub atlas_settings: AtlasSettings,
}

/// `atlasSettings` of a texture-atlas prop.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtlasSettings {
    /// Draw the atlas where it sits in Animate (its stage instance's matrix).
    #[serde(default)]
    pub apply_stage_matrix: bool,
}

/// Port of `StageData`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageData {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "one")]
    pub camera_zoom: f64,
    #[serde(default)]
    pub props: Vec<StageProp>,
    #[serde(default)]
    pub characters: StageCharacters,
    /// Asset library for the stage's images (e.g. `week1`).
    #[serde(default)]
    pub directory: Option<String>,
    /// RM stage camera options: follow speed (1 = normal), whether it speeds
    /// up with the song, how fast world and HUD zoom ease back (per second),
    /// and the stage's own camera nodes.
    #[serde(default = "one", rename = "rmFollowSpeed")]
    pub rm_follow_speed: f64,
    #[serde(default, rename = "rmFollowScalesWithRate")]
    pub rm_follow_scales_with_rate: bool,
    #[serde(default = "zoom_return", rename = "rmZoomReturn")]
    pub rm_zoom_return: [f64; 2],
    #[serde(default, rename = "rmCameraNodes")]
    pub rm_camera_nodes: Vec<CameraNode>,
    /// An RM stage's camera bop (none: the engine's usual bop).
    #[serde(default, rename = "rmCameraBop", skip_serializing_if = "Option::is_none")]
    pub rm_camera_bop: Option<crate::rmformat::stage::Bop>,
    #[serde(skip)]
    pub id: String,
}

/// An image named in a thing's file: in the thing's own folder (`dir`) if
/// it's there, as a root path (`/stages/x/bg`); otherwise as written (a root
/// path already, or a key in `shared/images/`).
fn own_path(asset_root: &Path, dir: &str, image: &str) -> String {
    if image.starts_with('/') || image.starts_with('#') || image.is_empty() {
        return image.to_owned();
    }
    let key = image.split_once(':').map_or(image, |(_, k)| k);
    let at = asset_root.join(dir).join(key);
    if crate::vfs::is_file(&at.with_extension("png")) || crate::vfs::is_file(&PathBuf::from(format!("{}.png", at.display()))) || crate::vfs::is_dir(&at) {
        format!("/{dir}/{key}")
    } else {
        image.to_owned()
    }
}

/// Where an RM stage file would be: `stages/<id>/stage.json`.
pub fn rm_stage_path(asset_root: &Path, id: &str) -> std::path::PathBuf {
    asset_root.join("stages").join(id).join("stage.json")
}

thread_local! {
    /// A stage being edited, played in place of another (the stage editor's
    /// "Test with song"): the stage id it stands in for, its own id, and the stage.
    static STAGE_OVERRIDE: std::cell::RefCell<Option<(String, String, crate::rmformat::stage::Stage)>> = const { std::cell::RefCell::new(None) };
}

/// Load `stage` (stage `own_id`) whenever stage `instead_of` is loaded, until cleared.
pub fn set_stage_override(o: Option<(String, String, crate::rmformat::stage::Stage)>) {
    STAGE_OVERRIDE.with(|s| *s.borrow_mut() = o);
}

/// An RM stage as the runtime reads it (V-Slice-shaped JSON), with bare image
/// names found in the stage's own folder.
pub fn rm_stage_runtime(asset_root: &Path, id: &str, stage: &crate::rmformat::stage::Stage) -> serde_json::Value {
    let mut s = stage.clone();
    let dir = format!("stages/{id}");
    for l in &mut s.layers {
        for it in &mut l.items {
            if let Some(img) = &mut it.image {
                *img = own_path(asset_root, &dir, img);
            }
        }
    }
    s.to_runtime()
}

/// [`rm_stage_runtime`] as stage data.
pub fn rm_stage_data(asset_root: &Path, id: &str, stage: &crate::rmformat::stage::Stage) -> Result<StageData, String> {
    let mut d: StageData = serde_json::from_value(rm_stage_runtime(asset_root, id, stage)).map_err(|e| e.to_string())?;
    d.id = id.to_owned();
    Ok(d)
}

/// A stage's data as the runtime reads it, from `stages/<id>/stage.json`
/// (RM format) when there is one, else `data/stages/<id>.json`.
pub fn stage_json(asset_root: &Path, id: &str) -> Result<serde_json::Value, SongError> {
    if let Some(v) = STAGE_OVERRIDE.with(|s| s.borrow().as_ref().filter(|(i, ..)| i == id).map(|(_, own, st)| rm_stage_runtime(asset_root, own, st))) {
        return Ok(v);
    }
    let rm = rm_stage_path(asset_root, id);
    if crate::vfs::exists(&rm) {
        let text = crate::vfs::read_to_string(&rm).map_err(|source| SongError::Io { path: rm.clone(), source })?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let s = crate::rmformat::stage::Stage::parse(text).map_err(|message| SongError::Format { path: rm.clone(), message })?;
        return Ok(rm_stage_runtime(asset_root, id, &s));
    }
    read_json(&asset_root.join("data").join("stages").join(format!("{id}.json")))
}

/// Load a stage (RM `stage.json` or V-Slice `data/stages/<id>.json`).
pub fn load_stage(asset_root: &Path, id: &str) -> Result<StageData, SongError> {
    let v = stage_json(asset_root, id)?;
    let mut s: StageData = serde_json::from_value(v).map_err(|e| SongError::Format { path: id.into(), message: e.to_string() })?;
    s.id = id.to_owned();
    Ok(s)
}

/// Where an RM character file would be: `characters/<id>/character.json`.
pub fn rm_character_path(asset_root: &Path, id: &str) -> std::path::PathBuf {
    asset_root.join("characters").join(id).join("character.json")
}

/// A character's data as the runtime reads it (V-Slice-shaped JSON), from
/// `characters/<id>/character.json` (RM format) when there is one, else
/// `data/characters/<id>.json`.
pub fn character_json(asset_root: &Path, id: &str) -> Result<serde_json::Value, SongError> {
    if let Some(v) = CHARACTER_OVERRIDE.with(|s| s.borrow().as_ref().filter(|(i, ..)| i == id).map(|(_, own, c)| rm_character_runtime(asset_root, own, c))) {
        return Ok(v);
    }
    let rm = rm_character_path(asset_root, id);
    if crate::vfs::exists(&rm) {
        let text = crate::vfs::read_to_string(&rm).map_err(|source| SongError::Io { path: rm.clone(), source })?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let c = crate::rmformat::character::Character::parse(text).map_err(|message| SongError::Format { path: rm.clone(), message })?;
        return Ok(rm_character_runtime(asset_root, id, &c));
    }
    read_json(&asset_root.join("data").join("characters").join(format!("{id}.json")))
}

thread_local! {
    /// A character being edited, played in place of another (the character
    /// editor's "Test with song"): the id it stands in for, its own id, and the character.
    static CHARACTER_OVERRIDE: std::cell::RefCell<Option<(String, String, crate::rmformat::character::Character)>> = const { std::cell::RefCell::new(None) };
}

/// Load `character` (id `own_id`) whenever character `instead_of` is loaded, until cleared.
pub fn set_character_override(o: Option<(String, String, crate::rmformat::character::Character)>) {
    CHARACTER_OVERRIDE.with(|s| *s.borrow_mut() = o);
}

/// An RM character as the runtime reads it (V-Slice-shaped JSON), with bare
/// sheet names found in the character's own folder.
pub fn rm_character_runtime(asset_root: &Path, id: &str, c: &crate::rmformat::character::Character) -> serde_json::Value {
    let mut c = c.clone();
    let dir = format!("characters/{id}");
    for sh in &mut c.sheets {
        sh.image = own_path(asset_root, &dir, &sh.image);
    }
    c.to_runtime()
}

/// Load a character (RM `character.json` or V-Slice `data/characters/<id>.json`).
pub fn load_character(asset_root: &Path, id: &str) -> Result<CharacterData, SongError> {
    let v = character_json(asset_root, id)?;
    let mut c: CharacterData = serde_json::from_value(v).map_err(|e| SongError::Format { path: id.into(), message: e.to_string() })?;
    c.id = id.to_owned();
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_prop_scale_forms() {
        let p: StageProp = serde_json::from_str(r##"{"assetPath":"x","scale":1.5}"##).unwrap();
        assert_eq!(p.scale, [1.5, 1.5]);
        let p: StageProp = serde_json::from_str(r##"{"assetPath":"#000000","scale":[2,3]}"##).unwrap();
        assert_eq!(p.scale, [2.0, 3.0]);
        assert_eq!(p.scroll, [1.0, 1.0]);
    }
}

#[cfg(test)]
mod asset_tests {
    use super::*;

    /// Parses every stage and character in a real install (set FUNKIN_ASSETS).
    #[test]
    #[ignore]
    fn parse_all_installed() {
        let root = std::path::PathBuf::from(std::env::var("FUNKIN_ASSETS").expect("FUNKIN_ASSETS"));
        let mut bad = Vec::new();
        for (dir, is_stage) in [("stages", true), ("characters", false)] {
            for e in std::fs::read_dir(root.join("data").join(dir)).unwrap() {
                let p = e.unwrap().path();
                if p.extension().and_then(|x| x.to_str()) != Some("json") {
                    continue;
                }
                let id = p.file_stem().unwrap().to_string_lossy().to_string();
                let r = if is_stage { load_stage(&root, &id).map(|_| ()) } else { load_character(&root, &id).map(|_| ()) };
                if let Err(e) = r {
                    bad.push(format!("{dir}/{id}: {e}"));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}

fn is_zero_pair(v: &[f64; 2]) -> bool {
    *v == [0.0, 0.0]
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}
