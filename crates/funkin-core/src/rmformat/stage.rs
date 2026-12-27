//! `stages/<id>/stage.json` (docs/mixtape-api-spec.md 4.3).
//!
//! A stage is layers of items drawn back to front, the character slots (feet
//! points) between them, camera nodes the camera can aim at, and the camera
//! options the engines disagree on (follow speed, whether it speeds up with
//! the song, how fast the zoom eases back after a bop).

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{is_false, is_one, is_ones, is_true, is_zero2, one, ones, yes, Ordered, Source};
use crate::rmformat::character::Anim;

pub const FORMAT: &str = "rm-stage";
pub const VERSION: &str = "1.0";

/// The slots and camera nodes every stage has.
pub const FIXED: [&str; 3] = ["player", "opponent", "spectator"];

/// How fast the zoom eases back after a bop, per second, in each engine
/// (V-Slice: ×0.95 per 60 fps frame; Psych: `exp(-elapsed × 3.125)`).
pub const ZOOM_RETURN_VSLICE: f64 = 3.077_597_663_253;
pub const ZOOM_RETURN_PSYCH: f64 = 3.125;

fn format_name() -> String {
    FORMAT.into()
}
fn version() -> String {
    VERSION.into()
}
fn zr() -> f64 {
    ZOOM_RETURN_VSLICE
}

/// A camera node: a fixed point, or (`on_actor`) the middle of whoever stands
/// in the slot of the same name plus `offset` (how V-Slice, Psych and Codename
/// aim, so imported stages aim where they did).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub on_actor: bool,
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub offset: [f64; 2],
}

impl Node {
    pub fn on_actor(offset: [f64; 2]) -> Self {
        Self { x: 0.0, y: 0.0, on_actor: true, offset }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoomReturn {
    /// World camera, per second.
    #[serde(default = "zr")]
    pub speed: f64,
    /// HUD camera, per second.
    #[serde(default = "zr")]
    pub hud_speed: f64,
}

impl Default for ZoomReturn {
    fn default() -> Self {
        Self { speed: ZOOM_RETURN_VSLICE, hud_speed: ZOOM_RETURN_VSLICE }
    }
}

/// When a bop stops growing the zoom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BopCap {
    /// `absolute` (a zoom), `relative` (times the stage zoom) or `plus`
    /// (the stage zoom plus an amount).
    pub kind: String,
    pub zoom: f64,
}

/// The camera bop on the beat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bop {
    /// Beats between bops (0: never).
    pub every: f64,
    /// How much the world and HUD zoom jump.
    pub world: f64,
    pub hud: f64,
    /// `start` (from the song's start) or `first_hit` (after the first note).
    pub starts: String,
    /// `multiply` (the zoom grows by `world` of itself) or `add` (by `world`).
    pub mode: String,
    pub cap: BopCap,
    /// With `add`: a zoom the chart or a script sets stays, instead of easing
    /// back to the stage's once bops have started.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub holds_zoom: bool,
}

impl Bop {
    /// Each engine's bop.
    pub fn of(source: Source) -> Self {
        let b = |starts: &str, mode: &str, kind: &str, zoom: f64| Bop {
            every: 4.0,
            world: 0.015,
            hud: 0.03,
            starts: starts.into(),
            mode: mode.into(),
            cap: BopCap { kind: kind.into(), zoom },
            holds_zoom: false,
        };
        match source {
            Source::Psych => b("first_hit", "add", "absolute", 1.35),
            Source::Codename => b("start", "multiply", "plus", 0.15),
            Source::Rm | Source::VSlice => b("start", "multiply", "relative", 1.35),
        }
    }
}

impl Default for Bop {
    fn default() -> Self {
        Self::of(Source::Rm)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    /// How fast the camera catches up (1 = the normal speed).
    #[serde(default = "one")]
    pub follow_speed: f64,
    /// Catch up faster when the song plays faster (Psych does; V-Slice doesn't).
    #[serde(default)]
    pub follow_scales_with_rate: bool,
    #[serde(default)]
    pub zoom_return: ZoomReturn,
    #[serde(default)]
    pub bop: Bop,
    /// `player`, `opponent`, `spectator`, and any the stage adds.
    pub nodes: Ordered<Node>,
}

impl Default for Camera {
    fn default() -> Self {
        let mut nodes = Ordered::default();
        for n in FIXED {
            nodes.insert(n, Node::on_actor([0.0; 2]));
        }
        Self { follow_speed: 1.0, follow_scales_with_rate: false, zoom_return: ZoomReturn::default(), bop: Bop::default(), nodes }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    /// An image path (without extension); its sheet sits next to it if it's animated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// A plain rectangle instead of an image: `[width, height, "#rrggbb"]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solid: Option<(f64, f64, String)>,
    /// `sparrow`, `packer` or `atlas` for animated images.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    /// Draw order (higher on top); none: its place in the layers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<i32>,
    #[serde(default = "ones", skip_serializing_if = "is_ones")]
    pub scale: [f64; 2],
    /// Its own parallax, when it differs from its layer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallax: Option<[f64; 2]>,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub smooth: bool,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub alpha: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero2")]
    pub skew: [f64; 2],
    /// How much of the camera's zoom it takes (1 = all).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub zoom_factor: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_y: bool,
    /// Beats between bops (0: doesn't bop).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dance_every: f64,
    #[serde(default, skip_serializing_if = "Ordered::is_empty")]
    pub anims: Ordered<Anim>,
    /// The animation it starts in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anim: Option<String>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: String,
    #[serde(default = "ones", skip_serializing_if = "is_ones")]
    pub parallax: [f64; 2],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
    /// Character slots drawn at this point, back to front.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// Where the feet go.
    pub x: f64,
    pub y: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<i32>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
    #[serde(default = "ones", skip_serializing_if = "is_ones")]
    pub parallax: [f64; 2],
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip_y: bool,
    /// Which way a character standing here faces (`left` or `right`; none:
    /// the usual way for the slot).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faces: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    #[serde(default = "format_name")]
    pub format: String,
    #[serde(default = "version")]
    pub version: String,
    #[serde(default)]
    pub name: String,
    /// The world zoom the camera returns to.
    #[serde(default = "one")]
    pub zoom: f64,
    /// The asset library its images are in (`week1`); none: the shared one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    #[serde(default)]
    pub camera: Camera,
    pub layers: Vec<Layer>,
    pub slots: Ordered<Slot>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

const VS_SLOTS: [(&str, &str); 3] = [("bf", "player"), ("dad", "opponent"), ("gf", "spectator")];

impl Stage {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut s: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if s.format != FORMAT {
            return Err(format!("not a stage file (format \"{}\")", s.format));
        }
        // The three fixed nodes are always there.
        for n in FIXED {
            if s.camera.nodes.get(n).is_none() {
                s.camera.nodes.insert(n, Node::on_actor([0.0; 2]));
            }
        }
        Ok(s)
    }

    pub fn to_pretty(&self) -> String {
        super::pretty(self)
    }

    /// Import a V-Slice stage file (`data/stages/<id>.json`). Props keep their
    /// draw order (`depth`) and are grouped into layers by parallax, split
    /// where character slots come between them.
    pub fn from_vslice(v: &Value, source: Source) -> Result<Self, String> {
        let Value::Object(m) = v else { return Err("a stage file is a JSON object".into()) };
        let mut m = m.clone();
        let s = |m: &mut Map<String, Value>, k: &str| m.remove(k).and_then(|v| v.as_str().map(str::to_owned));
        let f = |m: &mut Map<String, Value>, k: &str| m.remove(k).and_then(|v| v.as_f64());
        let b = |m: &mut Map<String, Value>, k: &str| m.remove(k).and_then(|v| v.as_bool()).unwrap_or(false);
        let pair = |v: Option<Value>| -> Option<[f64; 2]> {
            match v? {
                Value::Number(n) => n.as_f64().map(|x| [x, x]),
                Value::Array(a) => Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]),
                _ => None,
            }
        };
        m.remove("version");
        let name = s(&mut m, "name").unwrap_or_default();
        let zoom = f(&mut m, "cameraZoom").unwrap_or(1.0);
        let library = s(&mut m, "directory");
        // Every drawn thing with its depth, in file order (props, then slots
        // as the engine adds them), sorted stably: the engine's draw order.
        enum Thing {
            Prop(Item, [f64; 2]),
            Slot(String),
        }
        let mut things: Vec<(i32, Thing)> = Vec::new();
        if let Some(Value::Array(props)) = m.remove("props") {
            for p in props {
                let Value::Object(mut p) = p else { continue };
                let asset = s(&mut p, "assetPath").unwrap_or_default();
                let pos = pair(p.remove("position")).unwrap_or([0.0; 2]);
                let depth = p.remove("zIndex").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
                let scale = pair(p.remove("scale")).unwrap_or([1.0, 1.0]);
                let scroll = pair(p.remove("scroll")).unwrap_or([1.0, 1.0]);
                let mut anims = Ordered::default();
                if let Some(Value::Array(list)) = p.remove("animations") {
                    for a in list {
                        let Value::Object(mut a) = a else { continue };
                        let Some(n) = s(&mut a, "name") else { continue };
                        let mut an = Anim::new(&s(&mut a, "prefix").unwrap_or_default());
                        an.offset = pair(a.remove("offsets")).unwrap_or([0.0; 2]);
                        an.looped = b(&mut a, "looped");
                        an.fps = f(&mut a, "frameRate").unwrap_or(24.0);
                        if let Some(Value::Array(ix)) = a.remove("frameIndices") {
                            an.frames = ix.iter().filter_map(|i| i.as_i64()).map(|i| i as i32).collect();
                        }
                        an.flip = b(&mut a, "flipX");
                        an.flip_y = b(&mut a, "flipY");
                        an.atlas_by = s(&mut a, "animType").filter(|t| t != "framelabel");
                        anims.insert(n, an);
                    }
                }
                let anim_type = s(&mut p, "animType");
                let (image, solid, kind) = if asset.starts_with('#') {
                    // V-Slice draws a 1×1 pixel of the colour, scaled.
                    (None, Some((scale[0], scale[1], asset.clone())), None)
                } else {
                    let kind = match anim_type.as_deref() {
                        Some("packer") => Some("packer".to_owned()),
                        Some("animateatlas") => Some("atlas".to_owned()),
                        _ if !anims.is_empty() => Some("sparrow".to_owned()),
                        _ => None,
                    };
                    (Some(asset.clone()), None, kind)
                };
                let item = Item {
                    name: s(&mut p, "name").unwrap_or_default(),
                    image,
                    kind,
                    x: pos[0],
                    y: pos[1],
                    depth: Some(depth),
                    scale: if solid.is_some() { [1.0, 1.0] } else { scale },
                    solid,
                    parallax: None,
                    smooth: !b(&mut p, "isPixel"),
                    alpha: f(&mut p, "alpha").unwrap_or(1.0),
                    angle: f(&mut p, "angle").unwrap_or(0.0),
                    color: s(&mut p, "color"),
                    blend: s(&mut p, "blend"),
                    skew: pair(p.remove("skew")).unwrap_or([0.0; 2]),
                    zoom_factor: f(&mut p, "zoomFactor").unwrap_or(1.0),
                    flip: b(&mut p, "flipX"),
                    flip_y: b(&mut p, "flipY"),
                    dance_every: f(&mut p, "danceEvery").unwrap_or(0.0),
                    anims,
                    anim: s(&mut p, "startingAnimation"),
                    extra: p,
                };
                things.push((depth, Thing::Prop(item, scroll)));
            }
        }
        let mut slots = Ordered::default();
        let mut nodes = Ordered::default();
        let chars = match m.remove("characters") {
            Some(Value::Object(c)) => c,
            _ => Map::new(),
        };
        // The engine adds gf, then dad, then bf.
        for (vs, rm) in [VS_SLOTS[2], VS_SLOTS[1], VS_SLOTS[0]] {
            let Some(Value::Object(c)) = chars.get(vs) else { continue };
            let mut c = c.clone();
            let pos = pair(c.remove("position")).unwrap_or([0.0; 2]);
            let depth = c.remove("zIndex").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let cam = pair(c.remove("cameraOffsets")).unwrap_or([0.0; 2]);
            slots.insert(
                rm,
                Slot {
                    x: pos[0],
                    y: pos[1],
                    depth: Some(depth),
                    scale: f(&mut c, "scale").unwrap_or(1.0),
                    parallax: pair(c.remove("scroll")).unwrap_or([1.0, 1.0]),
                    flip_y: b(&mut c, "flipY"),
                    faces: None,
                },
            );
            nodes.insert(rm, Node::on_actor(cam));
            things.push((depth, Thing::Slot(rm.to_owned())));
        }
        for n in FIXED {
            if nodes.get(n).is_none() {
                nodes.insert(n, Node::on_actor([0.0; 2]));
            }
        }
        // Keep the fixed nodes first, in their usual order.
        let mut ordered = Ordered::default();
        for n in FIXED {
            if let Some(v) = nodes.remove(n) {
                ordered.insert(n, v);
            }
        }
        things.sort_by_key(|(d, _)| *d);
        // Layers: a run of props with the same parallax; slots get their own.
        let mut layers: Vec<Layer> = Vec::new();
        for (_, t) in things {
            match t {
                Thing::Prop(it, scroll) => match layers.last_mut() {
                    Some(l) if l.slots.is_empty() && l.parallax == scroll => l.items.push(it),
                    _ => {
                        let id = format!("layer{}", layers.len() + 1);
                        layers.push(Layer { id, parallax: scroll, items: vec![it], slots: vec![] });
                    }
                },
                Thing::Slot(n) => match layers.last_mut() {
                    Some(l) if l.items.is_empty() && !l.slots.is_empty() => l.slots.push(n),
                    _ => {
                        let id = if layers.iter().any(|l| l.id == "actors") { format!("actors{}", layers.len() + 1) } else { "actors".into() };
                        layers.push(Layer { id, parallax: [1.0, 1.0], items: vec![], slots: vec![n] });
                    }
                },
            }
        }
        let mut camera = Camera { nodes: ordered, bop: Bop::of(source), ..Camera::default() };
        if source == Source::Psych {
            camera.follow_scales_with_rate = true;
            camera.zoom_return = ZoomReturn { speed: ZOOM_RETURN_PSYCH, hud_speed: ZOOM_RETURN_PSYCH };
        }
        camera.bop.holds_zoom = m.remove("rmHoldsZoom").and_then(|v| v.as_bool()).unwrap_or(false);
        if let Some(sp) = f(&mut m, "rmFollowSpeed").or_else(|| f(&mut m, "cameraSpeed")) {
            camera.follow_speed = sp;
        }
        Ok(Stage { format: FORMAT.into(), version: VERSION.into(), name, zoom, library, camera, layers, slots, extra: m })
    }

    /// The data the engine's runtime loads, in memory only (see
    /// [`crate::rmformat`]): V-Slice-shaped, with RM-only settings as `rm*` keys.
    pub fn to_runtime(&self) -> Value {
        let mut props = Vec::new();
        let mut chars = Map::new();
        // Draw order for things without a depth: their place in the layers.
        let mut next = 0i32;
        for l in &self.layers {
            for it in &l.items {
                next = it.depth.unwrap_or(next + 10).max(next);
                let depth = it.depth.unwrap_or(next);
                let scroll = it.parallax.unwrap_or(l.parallax);
                let (asset, scale) = match &it.solid {
                    Some((w, h, c)) => (c.clone(), [*w, *h]),
                    None => (it.image.clone().unwrap_or_default(), it.scale),
                };
                let anims: Vec<Value> = it
                    .anims
                    .iter()
                    .map(|(n, a)| {
                        let mut o = json!({ "name": n, "prefix": a.prefix, "offsets": a.offset, "looped": a.looped, "frameRate": a.fps });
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
                        o
                    })
                    .collect();
                let mut o = json!({
                    "name": it.name, "assetPath": asset, "position": [it.x, it.y], "zIndex": depth,
                    "isPixel": !it.smooth, "scale": scale, "alpha": it.alpha, "scroll": scroll,
                    "danceEvery": it.dance_every, "animations": anims, "angle": it.angle,
                    "flipX": it.flip, "flipY": it.flip_y,
                });
                let anim_type = match it.kind.as_deref() {
                    Some("packer") => "packer",
                    Some("atlas") => "animateatlas",
                    _ => "sparrow",
                };
                o["animType"] = json!(anim_type);
                if let Some(a) = &it.anim {
                    o["startingAnimation"] = json!(a);
                }
                if let Some(c) = &it.color {
                    o["color"] = json!(c);
                }
                if let Some(bl) = &it.blend {
                    o["blend"] = json!(bl);
                }
                if it.skew != [0.0; 2] {
                    o["skew"] = json!(it.skew);
                }
                if it.zoom_factor != 1.0 {
                    o["zoomFactor"] = json!(it.zoom_factor);
                }
                if let Value::Object(om) = &mut o {
                    for (k, v) in &it.extra {
                        om.entry(k.clone()).or_insert_with(|| v.clone());
                    }
                }
                props.push(o);
            }
            for sname in &l.slots {
                let Some(sl) = self.slots.get(sname) else { continue };
                next = sl.depth.unwrap_or(next + 10).max(next);
                let depth = sl.depth.unwrap_or(next);
                let vs = VS_SLOTS.iter().find(|(_, r)| r == sname).map(|(v, _)| *v);
                let Some(vs) = vs else { continue };
                let node = self.camera.nodes.get(sname);
                let mut c = json!({
                    "zIndex": depth, "position": [sl.x, sl.y], "scale": sl.scale, "scroll": sl.parallax,
                    "cameraOffsets": node.filter(|n| n.on_actor).map(|n| n.offset).unwrap_or([0.0; 2]),
                });
                if sl.flip_y {
                    c["flipY"] = json!(true);
                }
                if let Some(n) = node.filter(|n| !n.on_actor) {
                    c["rmCameraNode"] = json!([n.x, n.y]);
                }
                chars.insert(vs.into(), c);
            }
        }
        // Slots no layer draws still stand somewhere (on top).
        for (sname, sl) in self.slots.iter() {
            let Some((vs, _)) = VS_SLOTS.iter().find(|(_, r)| *r == sname) else { continue };
            if chars.contains_key(*vs) {
                continue;
            }
            next += 10;
            let node = self.camera.nodes.get(sname);
            chars.insert(
                (*vs).into(),
                json!({ "zIndex": sl.depth.unwrap_or(next), "position": [sl.x, sl.y], "scale": sl.scale, "scroll": sl.parallax,
                        "cameraOffsets": node.filter(|n| n.on_actor).map(|n| n.offset).unwrap_or([0.0; 2]) }),
            );
        }
        let custom: Vec<Value> = self.camera.nodes.iter().filter(|(n, _)| !FIXED.contains(n)).map(|(n, nd)| json!({ "name": n, "x": nd.x, "y": nd.y })).collect();
        let mut o = json!({
            "version": "1.0.0",
            "name": self.name,
            "cameraZoom": self.zoom,
            "props": props,
            "characters": chars,
            "rmFollowSpeed": self.camera.follow_speed,
            "rmFollowScalesWithRate": self.camera.follow_scales_with_rate,
            "rmZoomReturn": [self.camera.zoom_return.speed, self.camera.zoom_return.hud_speed],
            "rmCameraNodes": custom,
            "rmCameraBop": self.camera.bop,
        });
        if let Some(lib) = &self.library {
            o["directory"] = json!(lib);
        }
        if let Value::Object(om) = &mut o {
            for (k, v) in &self.extra {
                om.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: &str = r##"{
        "version": "1.0.0", "name": "Main Stage", "cameraZoom": 1.1,
        "props": [
            { "zIndex": 10, "position": [-600, -200], "scale": [1, 1], "name": "stageBack", "assetPath": "stageback", "scroll": [0.9, 0.9] },
            { "zIndex": 20, "position": [-650, 600], "scale": [1.1, 1.1], "name": "stageFront", "assetPath": "stagefront", "scroll": [0.9, 0.9] },
            { "zIndex": 30, "position": [-500, -300], "scale": [0.9, 0.9], "name": "stageCurtains", "assetPath": "stagecurtains", "scroll": [1.3, 1.3] },
            { "zIndex": 400, "position": [0, 0], "scale": [1280, 40], "name": "bar", "assetPath": "#000000" }
        ],
        "characters": {
            "bf": { "zIndex": 300, "position": [989.5, 885], "cameraOffsets": [-100, -100] },
            "dad": { "zIndex": 200, "position": [335, 885], "cameraOffsets": [150, -100] },
            "gf": { "zIndex": 100, "position": [751.5, 787], "cameraOffsets": [0, 0], "scroll": [0.95, 0.95] }
        },
        "directory": "week1"
    }"##;

    #[test]
    fn vslice_round_trips() {
        let v: Value = serde_json::from_str(STAGE).unwrap();
        let st = Stage::from_vslice(&v, Source::VSlice).unwrap();
        let ids: Vec<&str> = st.layers.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["layer1", "layer2", "actors", "layer4"]);
        assert_eq!(st.layers[2].slots, ["spectator", "opponent", "player"]);
        assert_eq!(st.camera.nodes.get("player").unwrap().offset, [-100.0, -100.0]);
        assert_eq!(st.layers[3].items[0].solid, Some((1280.0, 40.0, "#000000".into())));
        let back = Stage::parse(&st.to_pretty()).unwrap();
        assert_eq!(back, st);
        let rt = back.to_runtime();
        let data: crate::stage::StageData = serde_json::from_value(rt.clone()).unwrap();
        assert_eq!(data.props.len(), 4);
        assert_eq!(data.props[3].scale, [1280.0, 40.0]);
        assert_eq!(data.characters.bf.as_ref().unwrap().camera_offsets, [-100.0, -100.0]);
        assert_eq!(data.characters.gf.as_ref().unwrap().scroll, [0.95, 0.95]);
        assert_eq!(data.directory.as_deref(), Some("week1"));
        assert_eq!(rt["rmFollowScalesWithRate"], json!(false));
    }

    #[test]
    fn psych_stages_get_psych_camera() {
        let v: Value = serde_json::from_str(STAGE).unwrap();
        let st = Stage::from_vslice(&v, Source::Psych).unwrap();
        assert!(st.camera.follow_scales_with_rate);
        assert_eq!(st.camera.zoom_return.speed, ZOOM_RETURN_PSYCH);
        assert_eq!(st.camera.bop.mode, "add");
        let data: crate::stage::StageData = serde_json::from_value(st.to_runtime()).unwrap();
        assert_eq!(data.rm_camera_bop.unwrap().starts, "first_hit");
    }
}
