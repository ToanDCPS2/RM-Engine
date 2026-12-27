//! `characters/<id>/character.json` (docs/mixtape-api-spec.md 4.2).
//!
//! Offsets are measured from the feet: the engine stands a character's feet
//! (the bottom centre of its frame) on the slot, then shifts it by `anchor`,
//! and each animation by its `offset`. V-Slice data already works this way in
//! RM Engine, so the importer copies its offsets straight across, and Psych
//! and Codename characters reach here through their V-Slice conversion.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{is_false, is_one, is_ones, is_true, is_zero2, one, ones, yes, Ordered, Source};

pub const FORMAT: &str = "rm-character";
pub const VERSION: &str = "1.0";

fn format_name() -> String {
    FORMAT.into()
}
fn version() -> String {
    VERSION.into()
}
fn keep() -> String {
    "keep".into()
}
fn fps24() -> f64 {
    24.0
}
fn is_fps24(v: &f64) -> bool {
    *v == 24.0
}
fn sing8() -> f64 {
    8.0
}

/// One image the character's animations come from.
/// (A character can have several, of different types: a sprite sheet beside an atlas.)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub id: String,
    /// The image path without extension (`characters/BOYFRIEND`); its sheet
    /// (`.xml`, `.txt`) or Animate folder sits next to it.
    pub image: String,
    /// `sparrow`, `packer` or `atlas` (an Adobe Animate texture atlas).
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anim {
    /// The frame name prefix (Sparrow/packer), or the frame label or symbol (atlas).
    pub prefix: String,
    /// Another sheet's id; none: the first sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    #[serde(default = "fps24", skip_serializing_if = "is_fps24")]
    pub fps: f64,
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub offset: [f64; 2],
    #[serde(default, rename = "loop", skip_serializing_if = "is_false")]
    pub looped: bool,
    /// Only these frame numbers, in this order (empty: every frame).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<i32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_y: bool,
    /// Atlas animations: `symbol` when `prefix` names a symbol, not a frame label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub atlas_by: Option<String>,
    /// The offset used instead when the character is mirrored on the other side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_mirrored: Option<[f64; 2]>,
}

impl Anim {
    pub fn new(prefix: &str) -> Self {
        Self { prefix: prefix.into(), sheet: None, fps: 24.0, offset: [0.0; 2], looped: false, frames: vec![], flip: false, flip_y: false, atlas_by: None, offset_mirrored: None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dance {
    /// Beats between dance steps.
    #[serde(default = "one")]
    pub every: f64,
    /// The animation it starts in; none: `idle` (or `danceRight`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

impl Default for Dance {
    fn default() -> Self {
        Self { every: 1.0, start: None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sing {
    /// Steps a sing pose is held before going back to dancing.
    #[serde(default = "sing8")]
    pub time: f64,
    /// A sung note cuts off an animation that is still playing (`hey`, `ugh`),
    /// as in Psych and Codename. False: that one finishes first, as in the
    /// base game.
    #[serde(default)]
    pub interrupts: bool,
}

impl Default for Sing {
    fn default() -> Self {
        Self { time: 8.0, interrupts: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Icon {
    /// The icon's id (`icons/icon-<id>`); none: the character's own id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub smooth: bool,
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub offset: [f64; 2],
    /// The health bar colour (`#rrggbb`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Death {
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub camera: [f64; 2],
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub zoom: f64,
    /// Seconds between the death and the game over screen.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub delay: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Character {
    #[serde(default = "format_name")]
    pub format: String,
    #[serde(default = "version")]
    pub version: String,
    #[serde(default)]
    pub name: String,
    pub sheets: Vec<Sheet>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
    /// False for pixel art (no smoothing).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub smooth: bool,
    /// Draw the art mirrored.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    /// Which way the art faces (`left`/`right`); none: not said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faces: Option<String>,
    /// On the side it doesn't face: `mirror` (flip the art, swap left/right
    /// sings) or `keep` (leave it as drawn).
    #[serde(default = "keep")]
    pub other_side: String,
    /// Camera drift: 1 moves with the world, less drifts like a background.
    #[serde(default = "ones", skip_serializing_if = "is_ones")]
    pub parallax: [f64; 2],
    /// Shift from the feet on the slot.
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub anchor: [f64; 2],
    /// The box scripts measure from (`actor.left`, `top`, `width`, `height`,
    /// `midpoint()`): its corner from the feet, then its size. None: the frame
    /// of the first pose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hitbox: Option<[f64; 4]>,
    pub anims: Ordered<Anim>,
    #[serde(default)]
    pub dance: Dance,
    #[serde(default)]
    pub sing: Sing,
    /// Named points (`camera`, `mouth`, ...), from the feet.
    #[serde(default, skip_serializing_if = "Ordered::is_empty")]
    pub points: Ordered<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub death: Option<Death>,
    /// Keys from the file it was imported from that this format has no field
    /// for (a mod's own, a newer engine's): kept so nothing is lost.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Character {
    pub fn parse(text: &str) -> Result<Self, String> {
        let c: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if c.format != FORMAT {
            return Err(format!("not a character file (format \"{}\")", c.format));
        }
        if c.sheets.is_empty() {
            return Err("a character needs at least one sheet".into());
        }
        Ok(c)
    }

    pub fn to_pretty(&self) -> String {
        super::pretty(self)
    }

    /// The first sheet's id.
    fn main_sheet(&self) -> &str {
        self.sheets.first().map(|s| s.id.as_str()).unwrap_or("main")
    }

    /// Import a V-Slice character file (`data/characters/<id>.json`).
    /// `source` is the engine the character first came from (Psych and
    /// Codename characters arrive converted to V-Slice): it sets the
    /// `other_side` behaviour that engine had.
    pub fn from_vslice(v: &Value, source: Source) -> Result<Self, String> {
        let Value::Object(m) = v else { return Err("a character file is a JSON object".into()) };
        let mut m = m.clone();
        let s = |m: &mut Map<String, Value>, k: &str| m.remove(k).and_then(|v| v.as_str().map(str::to_owned));
        let f = |m: &mut Map<String, Value>, k: &str| m.remove(k).and_then(|v| v.as_f64());
        let b = |m: &mut Map<String, Value>, k: &str| m.remove(k).and_then(|v| v.as_bool()).unwrap_or(false);
        let pair = |v: Option<Value>| -> Option<[f64; 2]> {
            let a = v?;
            let a = a.as_array()?;
            Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?])
        };
        m.remove("version");
        let name = s(&mut m, "name").unwrap_or_default();
        let render = s(&mut m, "renderType").unwrap_or_else(|| "sparrow".into());
        let kind = match render.as_str() {
            "packer" => "packer",
            "animateatlas" | "multianimateatlas" => "atlas",
            _ => "sparrow",
        };
        let asset = s(&mut m, "assetPath").ok_or("the character has no assetPath")?;
        let mut sheets = vec![Sheet { id: "main".into(), image: asset.clone(), kind: kind.into() }];
        let mut anims = Ordered::default();
        if let Some(Value::Array(list)) = m.remove("animations") {
            for a in list {
                let Value::Object(mut a) = a else { continue };
                let Some(n) = s(&mut a, "name") else { continue };
                let mut an = Anim::new(&s(&mut a, "prefix").unwrap_or_default());
                // A converted character's extra sheet of another type than the first.
                let kind = s(&mut a, "rmSheetType").unwrap_or_else(|| kind.to_owned());
                if let Some(p) = s(&mut a, "assetPath").filter(|p| !p.is_empty() && *p != asset) {
                    let id = match sheets.iter().find(|sh| sh.image == p) {
                        Some(sh) => sh.id.clone(),
                        None => {
                            let id = format!("sheet{}", sheets.len() + 1);
                            sheets.push(Sheet { id: id.clone(), image: p, kind });
                            id
                        }
                    };
                    an.sheet = Some(id);
                }
                an.offset = pair(a.remove("offsets")).unwrap_or([0.0; 2]);
                an.looped = b(&mut a, "looped");
                an.fps = f(&mut a, "frameRate").unwrap_or(24.0);
                if let Some(Value::Array(ix)) = a.remove("frameIndices") {
                    an.frames = ix.iter().filter_map(|i| i.as_i64()).map(|i| i as i32).collect();
                }
                an.flip = b(&mut a, "flipX");
                an.flip_y = b(&mut a, "flipY");
                an.atlas_by = s(&mut a, "animType").filter(|t| t != "framelabel");
                an.offset_mirrored = pair(a.remove("rmOffsetMirrored"));
                anims.insert(n, an);
            }
        }
        let mut points = Ordered::default();
        if let Some(c) = pair(m.remove("cameraOffsets")).filter(|c| *c != [0.0; 2]) {
            points.insert("camera", c);
        }
        let icon = match m.remove("healthIcon") {
            Some(Value::Object(mut h)) => Some(Icon {
                image: s(&mut h, "id").filter(|i| !i.is_empty()),
                scale: f(&mut h, "scale").unwrap_or(1.0),
                flip: b(&mut h, "flipX"),
                smooth: !b(&mut h, "isPixel"),
                offset: pair(h.remove("offsets")).unwrap_or([0.0; 2]),
                color: None,
            }),
            _ => None,
        };
        let death = match m.remove("death") {
            Some(Value::Object(mut d)) => Some(Death {
                camera: pair(d.remove("cameraOffsets")).unwrap_or([0.0; 2]),
                zoom: f(&mut d, "cameraZoom").unwrap_or(1.0),
                delay: f(&mut d, "preTransitionDelay").unwrap_or(0.0),
            }),
            _ => None,
        };
        let mut c = Character {
            format: FORMAT.into(),
            version: VERSION.into(),
            name,
            sheets,
            scale: f(&mut m, "scale").unwrap_or(1.0),
            smooth: !b(&mut m, "isPixel"),
            flip: b(&mut m, "flipX"),
            faces: s(&mut m, "rmFaces"),
            other_side: s(&mut m, "rmOtherSide").unwrap_or_else(keep),
            parallax: pair(m.remove("rmParallax")).unwrap_or([1.0, 1.0]),
            anchor: pair(m.remove("offsets")).unwrap_or([0.0; 2]),
            hitbox: m.remove("rmHitbox").and_then(|v| serde_json::from_value(v).ok()),
            anims,
            dance: Dance { every: f(&mut m, "danceEvery").unwrap_or(1.0), start: s(&mut m, "startingAnimation").filter(|a| !a.is_empty()) },
            sing: Sing {
                time: f(&mut m, "singTime").unwrap_or(8.0),
                interrupts: m.remove("rmSingInterrupts").and_then(|v| v.as_bool()).unwrap_or(matches!(source, Source::Psych | Source::Codename)),
            },
            points,
            icon,
            death,
            extra: Map::new(),
        };
        // A health bar colour some converters leave beside the data.
        if let Some(col) = s(&mut m, "rmHealthColor").or_else(|| s(&mut m, "healthbarColor")) {
            c.icon.get_or_insert(Icon { image: None, scale: 1.0, flip: false, smooth: true, offset: [0.0; 2], color: None }).color = Some(col);
        }
        // Codename characters face the way `isPlayer` says and mirror on the
        // other side; Psych and V-Slice ones keep their art (spec C2).
        if source == Source::Codename && c.other_side == "keep" && !m.contains_key("rmOtherSide") {
            c.other_side = "mirror".into();
        }
        c.extra = m;
        Ok(c)
    }

    /// The data the engine's runtime loads, in memory only: today's runtime
    /// reads V-Slice-shaped data, so this builds that shape (RM-only settings
    /// travel as `rm*` keys). It never writes a file: RM Engine has no
    /// converter from its formats to V-Slice mods.
    pub fn to_runtime(&self) -> Value {
        let main = self.main_sheet().to_owned();
        let sheet_of = |id: Option<&str>| self.sheets.iter().find(|s| s.id == id.unwrap_or(&main)).or(self.sheets.first());
        let base = self.sheets.first();
        let multi = self.anims.iter().any(|(_, a)| a.sheet.as_deref().is_some_and(|s| s != main));
        let render = match (base.map(|s| s.kind.as_str()), multi) {
            (Some("packer"), _) => "packer",
            (Some("atlas"), false) => "animateatlas",
            (Some("atlas"), true) => "multianimateatlas",
            (_, true) => "multisparrow",
            _ => "sparrow",
        };
        let anims: Vec<Value> = self
            .anims
            .iter()
            .map(|(n, a)| {
                let mut o = json!({ "name": n, "prefix": a.prefix, "offsets": a.offset, "looped": a.looped, "frameRate": a.fps });
                if let Some(sh) = a.sheet.as_deref().filter(|s| *s != main).and_then(|s| sheet_of(Some(s))) {
                    o["assetPath"] = json!(sh.image);
                }
                if !a.frames.is_empty() {
                    o["frameIndices"] = json!(a.frames);
                }
                if a.flip {
                    o["flipX"] = json!(true);
                }
                if a.flip_y {
                    o["flipY"] = json!(true);
                }
                if let Some(t) = &a.atlas_by {
                    o["animType"] = json!(t);
                }
                if let Some(m) = a.offset_mirrored {
                    o["rmOffsetMirrored"] = json!(m);
                }
                o
            })
            .collect();
        let mut o = json!({
            "version": "1.0.0",
            "name": self.name,
            "renderType": render,
            "assetPath": base.map(|s| s.image.clone()).unwrap_or_default(),
            "scale": self.scale,
            "offsets": self.anchor,
            "cameraOffsets": self.points.get("camera").copied().unwrap_or([0.0; 2]),
            "isPixel": !self.smooth,
            "danceEvery": self.dance.every,
            "singTime": self.sing.time,
            "rmSingInterrupts": self.sing.interrupts,
            "flipX": self.flip,
            "animations": anims,
            "rmOtherSide": self.other_side,
            "rmParallax": self.parallax,
            "rmHitbox": self.hitbox,
        });
        if let Some(st) = &self.dance.start {
            o["startingAnimation"] = json!(st);
        }
        if let Some(fc) = &self.faces {
            o["rmFaces"] = json!(fc);
        }
        if let Some(i) = &self.icon {
            let mut h = json!({ "scale": i.scale, "flipX": i.flip, "isPixel": !i.smooth, "offsets": i.offset });
            if let Some(id) = &i.image {
                h["id"] = json!(id);
            }
            o["healthIcon"] = h;
            if let Some(c) = &i.color {
                o["rmHealthColor"] = json!(c);
            }
        }
        if let Some(d) = &self.death {
            o["death"] = json!({ "cameraOffsets": d.camera, "cameraZoom": d.zoom, "preTransitionDelay": d.delay });
        }
        if let Value::Object(m) = &mut o {
            for (k, v) in &self.extra {
                m.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BF: &str = r#"{
        "version": "1.0.0", "name": "Boyfriend", "renderType": "sparrow", "assetPath": "characters/BOYFRIEND",
        "scale": 1, "offsets": [0, 0], "cameraOffsets": [-100, -100], "isPixel": false, "danceEvery": 1, "singTime": 8,
        "flipX": false, "healthIcon": { "id": "bf", "scale": 1, "flipX": false, "isPixel": false, "offsets": [0, 0] },
        "death": { "cameraOffsets": [0, -200], "cameraZoom": 1, "preTransitionDelay": 0.5 },
        "animations": [
            { "name": "idle", "prefix": "BF idle dance", "offsets": [-5, 0] },
            { "name": "singLEFT", "prefix": "BF NOTE LEFT0", "offsets": [5, -6] },
            { "name": "hey", "prefix": "BF HEY", "assetPath": "characters/bfExtra", "offsets": [-3, 5], "frameIndices": [0, 1, 2] }
        ],
        "aModsOwnKey": 7
    }"#;

    #[test]
    fn vslice_round_trips() {
        let v: Value = serde_json::from_str(BF).unwrap();
        let c = Character::from_vslice(&v, Source::VSlice).unwrap();
        assert_eq!(c.sheets.len(), 2);
        assert_eq!(c.anims.get("hey").unwrap().sheet.as_deref(), Some("sheet2"));
        assert_eq!(c.points.get("camera"), Some(&[-100.0, -100.0]));
        assert_eq!(c.other_side, "keep");
        assert_eq!(c.extra.get("aModsOwnKey"), Some(&json!(7)));
        // The file reads back the same.
        let text = c.to_pretty();
        let back = Character::parse(&text).unwrap();
        assert_eq!(back, c);
        // And the engine gets what it had.
        let vs = back.to_runtime();
        assert_eq!(vs["renderType"], "multisparrow");
        assert_eq!(vs["animations"][2]["assetPath"], "characters/bfExtra");
        assert_eq!(vs["animations"][0]["offsets"], json!([-5.0, 0.0]));
        assert_eq!(vs["death"]["preTransitionDelay"], json!(0.5));
        assert_eq!(vs["aModsOwnKey"], json!(7));
        let data: crate::stage::CharacterData = serde_json::from_value(vs).unwrap();
        assert_eq!(data.animations.len(), 3);
        assert_eq!(data.rm_other_side, "keep");
    }

    #[test]
    fn sings_interrupt_as_in_the_source_engine() {
        let v: Value = serde_json::from_str(BF).unwrap();
        for (source, want) in [(Source::VSlice, false), (Source::Rm, false), (Source::Psych, true), (Source::Codename, true)] {
            let c = Character::from_vslice(&v, source).unwrap();
            assert_eq!(c.sing.interrupts, want, "{source:?}");
            // Kept in the file, and given to the engine.
            let back = Character::parse(&c.to_pretty()).unwrap();
            assert_eq!(back.sing.interrupts, want);
            let data: crate::stage::CharacterData = serde_json::from_value(back.to_runtime()).unwrap();
            assert_eq!(data.rm_sing_interrupts, want);
        }
    }

    #[test]
    fn codename_characters_mirror() {
        let v: Value = serde_json::from_str(BF).unwrap();
        assert_eq!(Character::from_vslice(&v, Source::Codename).unwrap().other_side, "mirror");
    }
}

/// `RM_IMPORT_IN=<V-Slice character json> RM_IMPORT_OUT=<character.json>
/// cargo test -p funkin-core import_one -- --ignored`: import one file (a
/// developer tool for trying the format).
#[cfg(test)]
#[test]
#[ignore]
fn import_one() {
    let inp = std::env::var("RM_IMPORT_IN").expect("RM_IMPORT_IN");
    let out = std::env::var("RM_IMPORT_OUT").expect("RM_IMPORT_OUT");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(inp).unwrap()).unwrap();
    let text = if v.get("props").is_some() {
        crate::rmformat::stage::Stage::from_vslice(&v, Source::VSlice).unwrap().to_pretty()
    } else {
        Character::from_vslice(&v, Source::VSlice).unwrap().to_pretty()
    };
    std::fs::write(out, text).unwrap();
}
