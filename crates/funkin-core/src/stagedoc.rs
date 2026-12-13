//! The stage editor's document: a V-Slice stage file (`data/stages/<id>.json`,
//! `StageData.hx`) that round-trips.
//!
//! Like [`crate::chardoc`]: every field the game reads is typed so the editor
//! can change it, every other key is kept as it was, and a known key is
//! written back when the source had it or when it no longer holds its
//! default, so opening and saving a file without changes keeps its meaning.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::chardoc::{num, pair, pair_of, str_of, take, AnimDoc, Node, Obj, Problem, Severity};

pub const DEFAULT_VERSION: &str = "1.0.0";
pub const DEFAULT_ANIM_TYPE: &str = "sparrow";

/// The three character slots, in file order: `bf`, `dad`, `gf`.
pub const SLOT_KEYS: [&str; 3] = ["bf", "dad", "gf"];

/// A prop (`StageDataProp`).
#[derive(Debug, Clone, PartialEq)]
pub struct PropDoc {
    pub name: String,
    /// An image key, or `#RRGGBB` for a solid colour box (then `scale` is its size).
    pub asset_path: String,
    pub position: [f64; 2],
    pub z_index: i32,
    pub is_pixel: bool,
    pub scale: [f64; 2],
    /// The source wrote `scale` as one number.
    scale_single: bool,
    pub alpha: f64,
    pub dance_every: f64,
    pub scroll: [f64; 2],
    pub anim_type: String,
    /// Empty: none.
    pub starting_animation: String,
    pub animations: Vec<AnimDoc>,
    pub flip_x: bool,
    pub angle: f64,
    has: BTreeSet<String>,
    extra: Vec<(String, Value)>,
}

impl PropDoc {
    /// A new image prop, with the keys every base-game prop has.
    pub fn new(name: &str, asset_path: &str) -> Self {
        Self {
            name: name.into(),
            asset_path: asset_path.into(),
            position: [0.0, 0.0],
            z_index: 0,
            is_pixel: false,
            scale: [1.0, 1.0],
            scale_single: false,
            alpha: 1.0,
            dance_every: 0.0,
            scroll: [1.0, 1.0],
            anim_type: DEFAULT_ANIM_TYPE.into(),
            starting_animation: String::new(),
            animations: vec![],
            flip_x: false,
            angle: 0.0,
            has: ["name", "assetPath", "position", "zIndex", "scale", "scroll", "isPixel", "danceEvery", "animType", "animations"].into_iter().map(String::from).collect(),
            extra: vec![],
        }
    }

    pub fn is_solid(&self) -> bool {
        self.asset_path.starts_with('#')
    }

    pub fn is_animate(&self) -> bool {
        self.anim_type.contains("animate")
    }

    fn from_value(v: &Value) -> Option<Self> {
        let mut m = v.as_object()?.clone();
        let mut has = BTreeSet::new();
        let mut p = Self::new("", "");
        p.name = take(&mut m, &mut has, "name", str_of).unwrap_or_default();
        p.asset_path = take(&mut m, &mut has, "assetPath", str_of).unwrap_or_default();
        p.position = take(&mut m, &mut has, "position", pair_of).unwrap_or([0.0, 0.0]);
        p.z_index = take(&mut m, &mut has, "zIndex", |v| v.as_i64().map(|i| i as i32)).unwrap_or(0);
        p.is_pixel = take(&mut m, &mut has, "isPixel", Value::as_bool).unwrap_or(false);
        match m.get("scale").and_then(Value::as_f64) {
            Some(s) => {
                m.remove("scale");
                has.insert("scale".into());
                p.scale = [s, s];
                p.scale_single = true;
            }
            None => p.scale = take(&mut m, &mut has, "scale", pair_of).unwrap_or([1.0, 1.0]),
        }
        p.alpha = take(&mut m, &mut has, "alpha", Value::as_f64).unwrap_or(1.0);
        p.dance_every = take(&mut m, &mut has, "danceEvery", Value::as_f64).unwrap_or(0.0);
        p.scroll = take(&mut m, &mut has, "scroll", pair_of).unwrap_or([1.0, 1.0]);
        p.anim_type = take(&mut m, &mut has, "animType", str_of).unwrap_or_else(|| DEFAULT_ANIM_TYPE.into());
        p.starting_animation = take(&mut m, &mut has, "startingAnimation", str_of).unwrap_or_default();
        p.flip_x = take(&mut m, &mut has, "flipX", Value::as_bool).unwrap_or(false);
        p.angle = take(&mut m, &mut has, "angle", Value::as_f64).unwrap_or(0.0);
        p.animations = vec![];
        if let Some(list) = m.get("animations").and_then(Value::as_array) {
            let parsed: Option<Vec<AnimDoc>> = list.iter().map(AnimDoc::from_value).collect();
            if let Some(a) = parsed {
                p.animations = a;
                m.remove("animations");
                has.insert("animations".into());
            }
        }
        p.has = has;
        p.extra = m.into_iter().collect();
        Some(p)
    }

    fn to_node(&self) -> Node {
        let mut o = Obj::new(&self.has);
        o.put("name", Value::from(self.name.clone()), self.name.is_empty());
        o.put("assetPath", Value::from(self.asset_path.clone()), self.asset_path.is_empty());
        o.put("position", pair(self.position), self.position == [0.0, 0.0]);
        o.put("zIndex", Value::from(self.z_index), self.z_index == 0);
        let scale = if self.scale_single && self.scale[0] == self.scale[1] { num(self.scale[0]) } else { pair(self.scale) };
        o.put("scale", scale, self.scale == [1.0, 1.0]);
        o.put("alpha", num(self.alpha), self.alpha == 1.0);
        o.put("scroll", pair(self.scroll), self.scroll == [1.0, 1.0]);
        o.put("angle", num(self.angle), self.angle == 0.0);
        o.put("flipX", Value::from(self.flip_x), !self.flip_x);
        o.put("isPixel", Value::from(self.is_pixel), !self.is_pixel);
        o.put("danceEvery", num(self.dance_every), self.dance_every == 0.0);
        o.put("animType", Value::from(self.anim_type.clone()), self.anim_type == DEFAULT_ANIM_TYPE);
        o.put("startingAnimation", Value::from(self.starting_animation.clone()), self.starting_animation.is_empty());
        let keep_anims = o.has.contains("animations") || !self.animations.is_empty();
        if keep_anims {
            o.node("animations", Node::Arr(self.animations.iter().map(AnimDoc::to_node).collect()));
        }
        let extra: Vec<(String, Value)> = self.extra.iter().filter(|(k, _)| !(keep_anims && k == "animations")).cloned().collect();
        o.finish(&extra)
    }

    /// The keys this prop has that the editor doesn't know (kept as they are).
    pub fn extra_keys(&self) -> Vec<String> {
        self.extra.iter().map(|(k, _)| k.clone()).collect()
    }

    pub fn anim(&self, name: &str) -> Option<&AnimDoc> {
        self.animations.iter().find(|a| a.name == name)
    }

    /// A name not used by any animation yet.
    pub fn free_anim_name(&self, base: &str) -> String {
        let base = if base.is_empty() { "anim" } else { base };
        if self.anim(base).is_none() {
            return base.into();
        }
        (2..).map(|i| format!("{base}{i}")).find(|n| self.anim(n).is_none()).unwrap_or_default()
    }
}

/// A character slot (`StageDataCharacter`).
#[derive(Debug, Clone, PartialEq)]
pub struct SlotDoc {
    pub z_index: i32,
    /// Where the character's feet go (the bottom middle of its idle frame).
    pub position: [f64; 2],
    pub camera_offsets: [f64; 2],
    pub scale: f64,
    pub scroll: [f64; 2],
    has: BTreeSet<String>,
    extra: Vec<(String, Value)>,
}

impl SlotDoc {
    pub fn new(position: [f64; 2], z_index: i32) -> Self {
        Self {
            z_index,
            position,
            camera_offsets: [0.0, 0.0],
            scale: 1.0,
            scroll: [1.0, 1.0],
            has: ["zIndex", "position", "cameraOffsets"].into_iter().map(String::from).collect(),
            extra: vec![],
        }
    }

    /// The defaults for a slot a stage lacks: as the main stage has them.
    pub fn default_for(slot: usize) -> Self {
        match slot {
            0 => Self::new([989.5, 885.0], 300),
            1 => Self::new([335.0, 885.0], 200),
            _ => Self::new([751.5, 787.0], 100),
        }
    }

    fn from_value(v: &Value) -> Option<Self> {
        let mut m = v.as_object()?.clone();
        let mut has = BTreeSet::new();
        let mut s = Self::new([0.0, 0.0], 0);
        s.z_index = take(&mut m, &mut has, "zIndex", |v| v.as_i64().map(|i| i as i32)).unwrap_or(0);
        s.position = take(&mut m, &mut has, "position", pair_of).unwrap_or([0.0, 0.0]);
        s.camera_offsets = take(&mut m, &mut has, "cameraOffsets", pair_of).unwrap_or([0.0, 0.0]);
        s.scale = take(&mut m, &mut has, "scale", Value::as_f64).unwrap_or(1.0);
        s.scroll = take(&mut m, &mut has, "scroll", pair_of).unwrap_or([1.0, 1.0]);
        s.has = has;
        s.extra = m.into_iter().collect();
        Some(s)
    }

    fn to_node(&self) -> Node {
        let mut o = Obj::new(&self.has);
        o.put("zIndex", Value::from(self.z_index), self.z_index == 0);
        o.put("position", pair(self.position), self.position == [0.0, 0.0]);
        o.put("cameraOffsets", pair(self.camera_offsets), self.camera_offsets == [0.0, 0.0]);
        o.put("scale", num(self.scale), self.scale == 1.0);
        o.put("scroll", pair(self.scroll), self.scroll == [1.0, 1.0]);
        o.finish(&self.extra)
    }
}

/// A stage file (`StageData`).
#[derive(Debug, Clone, PartialEq)]
pub struct StageDoc {
    pub version: String,
    pub name: String,
    pub camera_zoom: f64,
    /// The asset library its images are in (`week1`); empty for none.
    pub directory: String,
    pub props: Vec<PropDoc>,
    /// `bf`, `dad`, `gf` (see [`SLOT_KEYS`]); `None`: the stage has no such slot.
    pub slots: [Option<SlotDoc>; 3],
    has: BTreeSet<String>,
    /// Unknown keys of `characters`.
    chars_extra: Vec<(String, Value)>,
    /// A `characters` value that isn't an object (kept as it is).
    chars_raw: Option<Value>,
    extra: Vec<(String, Value)>,
}

impl Default for StageDoc {
    fn default() -> Self {
        Self {
            version: DEFAULT_VERSION.into(),
            name: String::new(),
            camera_zoom: 1.0,
            directory: String::new(),
            props: vec![],
            slots: [None, None, None],
            has: ["version", "name", "cameraZoom", "props", "characters"].into_iter().map(String::from).collect(),
            chars_extra: vec![],
            chars_raw: None,
            extra: vec![],
        }
    }
}

impl StageDoc {
    /// A new stage: the three usual slots, nothing else.
    pub fn starter(name: &str) -> Self {
        Self { name: name.into(), slots: [Some(SlotDoc::default_for(0)), Some(SlotDoc::default_for(1)), Some(SlotDoc::default_for(2))], ..Default::default() }
    }

    /// Parse a stage file (a BOM is fine).
    pub fn parse(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("not valid JSON: {e}"))?;
        Self::from_value(&v)
    }

    pub fn from_value(v: &Value) -> Result<Self, String> {
        let mut m = v.as_object().ok_or("a stage file is a JSON object ({ ... })")?.clone();
        let mut has = BTreeSet::new();
        let mut d = Self::default();
        d.version = take(&mut m, &mut has, "version", str_of).unwrap_or_else(|| DEFAULT_VERSION.into());
        d.name = take(&mut m, &mut has, "name", str_of).unwrap_or_default();
        d.camera_zoom = take(&mut m, &mut has, "cameraZoom", Value::as_f64).unwrap_or(1.0);
        d.directory = take(&mut m, &mut has, "directory", str_of).unwrap_or_default();
        if let Some(list) = m.get("props").and_then(Value::as_array) {
            let parsed: Option<Vec<PropDoc>> = list.iter().map(PropDoc::from_value).collect();
            if let Some(p) = parsed {
                d.props = p;
                m.remove("props");
                has.insert("props".into());
            }
        }
        match m.remove("characters") {
            Some(Value::Object(mut c)) => {
                has.insert("characters".into());
                for (i, k) in SLOT_KEYS.iter().enumerate() {
                    if let Some(s) = c.get(*k).and_then(SlotDoc::from_value) {
                        c.remove(*k);
                        d.slots[i] = Some(s);
                    }
                }
                d.chars_extra = c.into_iter().collect();
            }
            Some(other) => {
                has.insert("characters".into());
                d.chars_raw = Some(other);
            }
            None => {}
        }
        d.has = has;
        d.extra = m.into_iter().collect();
        Ok(d)
    }

    fn to_node(&self) -> Node {
        let mut o = Obj::new(&self.has);
        o.put("version", Value::from(self.version.clone()), self.version == DEFAULT_VERSION);
        o.put("name", Value::from(self.name.clone()), self.name.is_empty());
        o.put("cameraZoom", num(self.camera_zoom), self.camera_zoom == 1.0);
        o.put("directory", Value::from(self.directory.clone()), self.directory.is_empty());
        if let Some(raw) = &self.chars_raw {
            o.put("characters", raw.clone(), false);
        } else if o.has.contains("characters") || self.slots.iter().any(Option::is_some) {
            let empty = BTreeSet::new();
            let mut c = Obj::new(&empty);
            for (i, k) in SLOT_KEYS.iter().enumerate() {
                if let Some(s) = &self.slots[i] {
                    c.node(k, s.to_node());
                }
            }
            o.node("characters", c.finish(&self.chars_extra));
        }
        // Unknown keys before the prop list, which reads best last.
        let keep_props = o.has.contains("props") || !self.props.is_empty();
        let extra: Vec<(String, Value)> = self.extra.iter().filter(|(k, _)| !(keep_props && k == "props")).cloned().collect();
        let mut node = o.finish(&extra);
        if keep_props {
            if let Node::Obj(v) = &mut node {
                v.push(("props".into(), Node::Arr(self.props.iter().map(PropDoc::to_node).collect())));
            }
        }
        node
    }

    pub fn to_value(&self) -> Value {
        self.to_node().to_value()
    }

    /// The file as text: two-space indents, number lists on one line.
    pub fn to_pretty(&self) -> String {
        let mut s = String::new();
        self.to_node().write(&mut s, 0);
        s.push('\n');
        s
    }

    /// What the game reads from this document (`None` if it wouldn't parse).
    pub fn to_stage_data(&self, id: &str) -> Result<crate::stage::StageData, String> {
        let mut s: crate::stage::StageData = serde_json::from_value(self.to_value()).map_err(|e| e.to_string())?;
        s.id = id.to_owned();
        Ok(s)
    }

    pub fn extra_keys(&self) -> Vec<String> {
        let mut v: Vec<String> = self.extra.iter().map(|(k, _)| k.clone()).collect();
        v.extend(self.chars_extra.iter().map(|(k, _)| format!("characters.{k}")));
        v
    }

    /// A prop name not used yet: `base`, `base2`, ...
    pub fn free_prop_name(&self, base: &str) -> String {
        let base = if base.trim().is_empty() { "prop" } else { base.trim() };
        let used = |n: &str| self.props.iter().any(|p| p.name == n);
        if !used(base) {
            return base.into();
        }
        let stem = base.trim_end_matches(|c: char| c.is_ascii_digit());
        let stem = if stem.is_empty() { base } else { stem };
        (2..).map(|i| format!("{stem}{i}")).find(|n| !used(n)).unwrap_or_default()
    }

    /// Plain-English problems (`anim` is the prop index here); image checks are the frontend's.
    pub fn problems(&self) -> Vec<Problem> {
        let mut out = vec![];
        let mut err = |p: Option<usize>, text: String| out.push(Problem { severity: Severity::Error, anim: p, text });
        if self.camera_zoom <= 0.0 {
            err(None, "Camera zoom must be more than 0.".into());
        }
        for (i, p) in self.props.iter().enumerate() {
            let n = if p.name.is_empty() { format!("Prop #{}", i + 1) } else { format!("\"{}\"", p.name) };
            if p.asset_path.trim().is_empty() {
                err(Some(i), format!("{n} has no image: pick one (or type #RRGGBB for a colour box)."));
            }
            if p.is_solid() && (p.scale[0].trunc() <= 0.0 || p.scale[1].trunc() <= 0.0) {
                err(Some(i), format!("{n} is a colour box; its scale is its size in pixels, so it needs to be at least 1 x 1."));
            }
            for a in &p.animations {
                if a.frame_rate <= 0.0 {
                    err(Some(i), format!("{n}: animation \"{}\" needs a frame rate above 0.", a.name));
                }
            }
        }
        let mut warn = |p: Option<usize>, text: String| out.push(Problem { severity: Severity::Warning, anim: p, text });
        if self.slots.iter().all(Option::is_none) {
            warn(None, "No character spots: the characters won't show up.".into());
        } else {
            for (i, k) in ["Player (bf)", "Opponent (dad)", "Girlfriend (gf)"].iter().enumerate() {
                if self.slots[i].is_none() {
                    warn(None, format!("No {k} spot: that character won't show up on this stage."));
                }
            }
        }
        let mut seen = std::collections::HashSet::new();
        for (i, p) in self.props.iter().enumerate() {
            let n = if p.name.is_empty() { format!("Prop #{}", i + 1) } else { format!("\"{}\"", p.name) };
            if p.name.trim().is_empty() {
                warn(Some(i), format!("{n} has no name; scripts and events find props by name."));
            } else if !seen.insert(p.name.as_str()) {
                warn(Some(i), format!("Two props are called {n}; scripts will only find the first."));
            }
            if !p.is_solid() && (p.scale[0] == 0.0 || p.scale[1] == 0.0) {
                warn(Some(i), format!("{n} has a scale of 0, so it's invisible."));
            }
            if p.alpha <= 0.0 {
                warn(Some(i), format!("{n} is fully transparent (alpha 0)."));
            }
            if !p.starting_animation.is_empty() && p.anim(&p.starting_animation).is_none() {
                warn(Some(i), format!("{n}: starting animation \"{}\" isn't in its list.", p.starting_animation));
            }
            if !p.animations.is_empty() && p.starting_animation.is_empty() && p.dance_every == 0.0 {
                warn(Some(i), format!("{n} has animations but no starting animation and doesn't bop, so it may not animate."));
            }
            if p.is_solid() && !is_hex_color(&p.asset_path) {
                warn(Some(i), format!("{n}: \"{}\" isn't a colour like #FF0000; it shows black.", p.asset_path));
            }
        }
        out.sort_by(|a, b| b.severity.cmp(&a.severity));
        out
    }
}

pub fn is_hex_color(s: &str) -> bool {
    let h = s.trim().trim_start_matches('#').trim_start_matches("0x");
    (h.len() == 6 || h.len() == 8) && u32::from_str_radix(h, 16).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chardoc::same_json;

    fn round_trip(text: &str) {
        let src: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
        let doc = StageDoc::parse(text).unwrap();
        let out = doc.to_pretty();
        let back: Value = serde_json::from_str(&out).unwrap();
        assert!(same_json(&src, &back), "round trip changed the data:\n--- in\n{text}\n--- out\n{out}");
        let doc2 = StageDoc::parse(&out).unwrap();
        assert_eq!(doc, doc2);
        assert_eq!(out, doc2.to_pretty());
    }

    #[test]
    fn keeps_unknown_and_odd_fields() {
        round_trip(
            r##"{
  "version": "1.0.1",
  "name": "Test",
  "cameraZoom": 0.9,
  "directory": "week5",
  "modThing": {"a": [1, 2]},
  "characters": {
    "bf": { "zIndex": 300, "position": [1, 2], "cameraOffsets": [-100, -100], "scale": 1.2, "custom": true },
    "gf": { "position": [3.5, 4] },
    "extraSlot": { "position": [0, 0] }
  },
  "props": [
    { "name": "a", "assetPath": "x/y", "scale": 1.5, "atlasSettings": {"applyStageMatrix": true}, "color": "#FF0000" },
    { "name": "b", "assetPath": "#000000", "scale": [100, 50], "alpha": 0.5, "zIndex": -5,
      "animations": [ { "name": "idle", "prefix": "Idle", "frameIndices": [0, 1] } ], "startingAnimation": "idle" }
  ]
}"##,
        );
    }

    #[test]
    fn wrong_types_are_kept() {
        round_trip(r#"{ "name": "x", "cameraZoom": "big", "props": "nope", "characters": 3 }"#);
        round_trip(r#"{ "props": [ { "assetPath": "a", "position": [1, 2, 3], "zIndex": "high" } ] }"#);
        round_trip(r#"{}"#);
    }

    #[test]
    fn edits_reach_the_game_type() {
        let mut d = StageDoc::starter("New");
        let mut p = PropDoc::new("back", "stageback");
        p.position = [-600.0, -200.0];
        p.scale = [1.1, 1.1];
        p.scroll = [0.9, 0.9];
        p.alpha = 0.5;
        d.props.push(p);
        d.camera_zoom = 1.05;
        d.slots[0].as_mut().unwrap().position = [1000.0, 900.0];
        let s = d.to_stage_data("t").unwrap();
        assert_eq!(s.camera_zoom, 1.05);
        assert_eq!(s.props[0].position, [-600.0, -200.0]);
        assert_eq!(s.props[0].scale, [1.1, 1.1]);
        assert_eq!(s.props[0].alpha, 0.5);
        assert_eq!(s.characters.bf.unwrap().position, [1000.0, 900.0]);
        assert!(d.to_pretty().contains("\"position\": [-600, -200]"));
    }

    #[test]
    fn names_and_problems() {
        let mut d = StageDoc::starter("A");
        d.props.push(PropDoc::new("prop", "a"));
        assert_eq!(d.free_prop_name("prop"), "prop2");
        d.props.push(PropDoc::new("prop", ""));
        let p = d.problems();
        assert!(p.iter().any(|p| p.severity == Severity::Error && p.text.contains("no image")));
        assert!(p.iter().any(|p| p.text.contains("Two props")));
    }

    /// Every base-game stage: parse → write → the same data, read the same by the game.
    /// Needs the real game: `RUSTED_MIC_TEST_ASSETS=<install>/assets`.
    #[test]
    fn base_game_stages_round_trip() {
        let Some(root) = std::env::var_os("RUSTED_MIC_TEST_ASSETS") else { return };
        let dir = std::path::PathBuf::from(root).join("data").join("stages");
        let mut n = 0;
        for e in crate::vfs::read_dir(&dir).expect("stages folder") {
            if !e.name.ends_with(".json") {
                continue;
            }
            let text = crate::vfs::read_to_string(&dir.join(&e.name)).unwrap();
            round_trip(&text);
            let ours: crate::stage::StageData = serde_json::from_str(&text).unwrap();
            let written: crate::stage::StageData = serde_json::from_str(&StageDoc::parse(&text).unwrap().to_pretty()).unwrap();
            assert_eq!(format!("{ours:?}"), format!("{written:?}"), "{}", e.name);
            n += 1;
        }
        assert!(n > 10, "only {n} stages found");
    }
}
