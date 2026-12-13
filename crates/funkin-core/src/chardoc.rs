//! The character editor's document: a V-Slice character file
//! (`data/characters/<id>.json`, `CharacterData.hx`) that round-trips.
//!
//! Every field the game knows is typed, so the editor can change it; every
//! other key (a newer engine's, a mod's own) is kept as it was. A known key
//! is written back when the source had it or when it no longer holds its
//! default, so a file that was opened and saved without changes means the
//! same thing as before.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

/// The defaults `CharacterDataParser` fills in.
pub const DEFAULT_VERSION: &str = "1.0.0";
pub const DEFAULT_RENDER_TYPE: &str = "sparrow";
pub const DEFAULT_SING_TIME: f64 = 8.0;
pub const DEFAULT_FRAME_RATE: f64 = 24.0;
pub const DEFAULT_STARTING_ANIMATION: &str = "idle";

/// The render types (`CharacterRenderType`).
pub const RENDER_TYPES: [&str; 5] = ["sparrow", "multisparrow", "animateatlas", "multianimateatlas", "packer"];

/// The four sing animations every singer needs.
pub const SING_ANIMS: [&str; 4] = ["singLEFT", "singDOWN", "singUP", "singRIGHT"];

/// One animation (`AnimationData`).
#[derive(Debug, Clone, PartialEq)]
pub struct AnimDoc {
    pub name: String,
    /// The Sparrow prefix, or the Animate frame label / symbol.
    pub prefix: String,
    /// A per-animation atlas (multi-atlas characters); empty for none.
    pub asset_path: String,
    pub offsets: [f64; 2],
    pub looped: bool,
    pub frame_rate: f64,
    pub frame_indices: Vec<i32>,
    pub flip_x: bool,
    pub flip_y: bool,
    /// `framelabel` / `symbol` (texture atlases); empty for the default.
    pub anim_type: String,
    has: BTreeSet<String>,
    extra: Vec<(String, Value)>,
}

impl AnimDoc {
    pub fn new(name: &str, prefix: &str) -> Self {
        Self {
            name: name.into(),
            prefix: prefix.into(),
            asset_path: String::new(),
            offsets: [0.0, 0.0],
            looped: false,
            frame_rate: DEFAULT_FRAME_RATE,
            frame_indices: vec![],
            flip_x: false,
            flip_y: false,
            anim_type: String::new(),
            has: ["name", "prefix"].into_iter().map(String::from).collect(),
            extra: vec![],
        }
    }

    pub(crate) fn from_value(v: &Value) -> Option<Self> {
        let mut m = v.as_object()?.clone();
        let mut has = BTreeSet::new();
        let mut a = Self::new("", "");
        a.has.clear();
        a.name = take(&mut m, &mut has, "name", str_of).unwrap_or_default();
        a.prefix = take(&mut m, &mut has, "prefix", str_of).unwrap_or_default();
        a.asset_path = take(&mut m, &mut has, "assetPath", str_of).unwrap_or_default();
        a.offsets = take(&mut m, &mut has, "offsets", pair_of).unwrap_or([0.0, 0.0]);
        a.looped = take(&mut m, &mut has, "looped", Value::as_bool).unwrap_or(false);
        a.frame_rate = take(&mut m, &mut has, "frameRate", Value::as_f64).unwrap_or(DEFAULT_FRAME_RATE);
        a.frame_indices = take(&mut m, &mut has, "frameIndices", ints_of).unwrap_or_default();
        a.flip_x = take(&mut m, &mut has, "flipX", Value::as_bool).unwrap_or(false);
        a.flip_y = take(&mut m, &mut has, "flipY", Value::as_bool).unwrap_or(false);
        a.anim_type = take(&mut m, &mut has, "animType", str_of).unwrap_or_default();
        a.has = has;
        a.extra = m.into_iter().collect();
        Some(a)
    }

    pub(crate) fn to_node(&self) -> Node {
        let mut o = Obj::new(&self.has);
        o.put("name", Value::from(self.name.clone()), false);
        o.put("prefix", Value::from(self.prefix.clone()), self.prefix.is_empty());
        o.put("assetPath", Value::from(self.asset_path.clone()), self.asset_path.is_empty());
        o.put("animType", Value::from(self.anim_type.clone()), self.anim_type.is_empty());
        o.put("offsets", pair(self.offsets), self.offsets == [0.0, 0.0]);
        o.put("looped", Value::from(self.looped), !self.looped);
        o.put("frameRate", num(self.frame_rate), self.frame_rate == DEFAULT_FRAME_RATE);
        o.put("frameIndices", Value::from(self.frame_indices.clone()), self.frame_indices.is_empty());
        o.put("flipX", Value::from(self.flip_x), !self.flip_x);
        o.put("flipY", Value::from(self.flip_y), !self.flip_y);
        o.finish(&self.extra)
    }

    /// The keys this file has that the editor doesn't know (kept as they are).
    pub fn extra_keys(&self) -> Vec<String> {
        self.extra.iter().map(|(k, _)| k.clone()).collect()
    }
}

/// `HealthIconData`.
#[derive(Debug, Clone, PartialEq)]
pub struct IconDoc {
    /// Empty: the character's own id.
    pub id: String,
    pub scale: f64,
    pub flip_x: bool,
    pub is_pixel: bool,
    pub offsets: [f64; 2],
    has: BTreeSet<String>,
    extra: Vec<(String, Value)>,
}

impl Default for IconDoc {
    fn default() -> Self {
        Self { id: String::new(), scale: 1.0, flip_x: false, is_pixel: false, offsets: [0.0, 0.0], has: BTreeSet::new(), extra: vec![] }
    }
}

impl IconDoc {
    fn from_value(v: &Value) -> Option<Self> {
        let mut m = v.as_object()?.clone();
        let mut has = BTreeSet::new();
        let mut d = Self::default();
        d.id = take(&mut m, &mut has, "id", str_of).unwrap_or_default();
        d.scale = take(&mut m, &mut has, "scale", Value::as_f64).unwrap_or(1.0);
        d.flip_x = take(&mut m, &mut has, "flipX", Value::as_bool).unwrap_or(false);
        d.is_pixel = take(&mut m, &mut has, "isPixel", Value::as_bool).unwrap_or(false);
        d.offsets = take(&mut m, &mut has, "offsets", pair_of).unwrap_or([0.0, 0.0]);
        d.has = has;
        d.extra = m.into_iter().collect();
        Some(d)
    }

    fn to_node(&self) -> Node {
        let mut o = Obj::new(&self.has);
        o.put("id", Value::from(self.id.clone()), self.id.is_empty());
        o.put("scale", num(self.scale), self.scale == 1.0);
        o.put("flipX", Value::from(self.flip_x), !self.flip_x);
        o.put("isPixel", Value::from(self.is_pixel), !self.is_pixel);
        o.put("offsets", pair(self.offsets), self.offsets == [0.0, 0.0]);
        o.finish(&self.extra)
    }
}

/// `CharacterDeathData`.
#[derive(Debug, Clone, PartialEq)]
pub struct DeathDoc {
    pub camera_offsets: [f64; 2],
    pub camera_zoom: f64,
    /// Seconds between the death and the game over screen.
    pub pre_transition_delay: f64,
    has: BTreeSet<String>,
    extra: Vec<(String, Value)>,
}

impl Default for DeathDoc {
    fn default() -> Self {
        Self { camera_offsets: [0.0, 0.0], camera_zoom: 1.0, pre_transition_delay: 0.0, has: BTreeSet::new(), extra: vec![] }
    }
}

impl DeathDoc {
    fn from_value(v: &Value) -> Option<Self> {
        let mut m = v.as_object()?.clone();
        let mut has = BTreeSet::new();
        let mut d = Self::default();
        d.camera_offsets = take(&mut m, &mut has, "cameraOffsets", pair_of).unwrap_or([0.0, 0.0]);
        d.camera_zoom = take(&mut m, &mut has, "cameraZoom", Value::as_f64).unwrap_or(1.0);
        d.pre_transition_delay = take(&mut m, &mut has, "preTransitionDelay", Value::as_f64).unwrap_or(0.0);
        d.has = has;
        d.extra = m.into_iter().collect();
        Some(d)
    }

    fn to_node(&self) -> Node {
        let mut o = Obj::new(&self.has);
        o.put("cameraOffsets", pair(self.camera_offsets), self.camera_offsets == [0.0, 0.0]);
        o.put("cameraZoom", num(self.camera_zoom), self.camera_zoom == 1.0);
        o.put("preTransitionDelay", num(self.pre_transition_delay), self.pre_transition_delay == 0.0);
        o.finish(&self.extra)
    }
}

/// A character file (`CharacterData`).
#[derive(Debug, Clone, PartialEq)]
pub struct CharDoc {
    pub version: String,
    pub name: String,
    pub render_type: String,
    pub asset_path: String,
    pub scale: f64,
    /// Global offsets.
    pub offsets: [f64; 2],
    pub camera_offsets: [f64; 2],
    /// Pixel art: drawn without smoothing (antialiasing off).
    pub is_pixel: bool,
    pub dance_every: f64,
    pub sing_time: f64,
    pub flip_x: bool,
    /// Empty: the default (`idle`).
    pub starting_animation: String,
    pub health_icon: Option<IconDoc>,
    pub death: Option<DeathDoc>,
    pub animations: Vec<AnimDoc>,
    has: BTreeSet<String>,
    extra: Vec<(String, Value)>,
}

impl Default for CharDoc {
    fn default() -> Self {
        Self {
            version: DEFAULT_VERSION.into(),
            name: String::new(),
            render_type: DEFAULT_RENDER_TYPE.into(),
            asset_path: String::new(),
            scale: 1.0,
            offsets: [0.0, 0.0],
            camera_offsets: [0.0, 0.0],
            is_pixel: false,
            dance_every: 1.0,
            sing_time: DEFAULT_SING_TIME,
            flip_x: false,
            starting_animation: String::new(),
            health_icon: None,
            death: None,
            animations: vec![],
            has: ["version", "name", "renderType", "assetPath", "animations"].into_iter().map(String::from).collect(),
            extra: vec![],
        }
    }
}

/// How serious a [`Problem`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The game will still load it, but something probably looks wrong.
    Warning,
    /// The character won't work in a song.
    Error,
}

/// A validation message; `anim` points at the animation it is about.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub severity: Severity,
    pub anim: Option<usize>,
    pub text: String,
}

impl CharDoc {
    /// A new character with the usual animations, ready for prefixes.
    pub fn starter(name: &str) -> Self {
        let mut d = Self { name: name.into(), ..Default::default() };
        d.animations = ["idle", "singLEFT", "singDOWN", "singUP", "singRIGHT"].iter().map(|n| AnimDoc::new(n, "")).collect();
        d
    }

    /// Parse a character file (a BOM is fine).
    pub fn parse(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("not valid JSON: {e}"))?;
        Self::from_value(&v)
    }

    pub fn from_value(v: &Value) -> Result<Self, String> {
        let mut m = v.as_object().ok_or("a character file is a JSON object ({ ... })")?.clone();
        let mut has = BTreeSet::new();
        let mut d = Self::default();
        d.version = take(&mut m, &mut has, "version", str_of).unwrap_or_else(|| DEFAULT_VERSION.into());
        d.name = take(&mut m, &mut has, "name", str_of).unwrap_or_default();
        d.render_type = take(&mut m, &mut has, "renderType", str_of).unwrap_or_else(|| DEFAULT_RENDER_TYPE.into());
        d.asset_path = take(&mut m, &mut has, "assetPath", str_of).unwrap_or_default();
        d.scale = take(&mut m, &mut has, "scale", Value::as_f64).unwrap_or(1.0);
        d.offsets = take(&mut m, &mut has, "offsets", pair_of).unwrap_or([0.0, 0.0]);
        d.camera_offsets = take(&mut m, &mut has, "cameraOffsets", pair_of).unwrap_or([0.0, 0.0]);
        d.is_pixel = take(&mut m, &mut has, "isPixel", Value::as_bool).unwrap_or(false);
        d.dance_every = take(&mut m, &mut has, "danceEvery", Value::as_f64).unwrap_or(1.0);
        d.sing_time = take(&mut m, &mut has, "singTime", Value::as_f64).unwrap_or(DEFAULT_SING_TIME);
        d.flip_x = take(&mut m, &mut has, "flipX", Value::as_bool).unwrap_or(false);
        d.starting_animation = take(&mut m, &mut has, "startingAnimation", str_of).unwrap_or_default();
        d.health_icon = take(&mut m, &mut has, "healthIcon", IconDoc::from_value);
        d.death = take(&mut m, &mut has, "death", DeathDoc::from_value);
        // Animations: all of them must parse, or the whole list stays as it was.
        if let Some(list) = m.get("animations").and_then(Value::as_array) {
            let parsed: Option<Vec<AnimDoc>> = list.iter().map(AnimDoc::from_value).collect();
            if let Some(p) = parsed {
                d.animations = p;
                m.remove("animations");
                has.insert("animations".into());
            }
        }
        d.has = has;
        d.extra = m.into_iter().collect();
        Ok(d)
    }

    fn to_node(&self) -> Node {
        let mut o = Obj::new(&self.has);
        o.put("version", Value::from(self.version.clone()), self.version == DEFAULT_VERSION);
        o.put("name", Value::from(self.name.clone()), self.name.is_empty());
        o.put("renderType", Value::from(self.render_type.clone()), self.render_type == DEFAULT_RENDER_TYPE);
        o.put("assetPath", Value::from(self.asset_path.clone()), false);
        o.put("scale", num(self.scale), self.scale == 1.0);
        o.put("isPixel", Value::from(self.is_pixel), !self.is_pixel);
        o.put("flipX", Value::from(self.flip_x), !self.flip_x);
        o.put("danceEvery", num(self.dance_every), self.dance_every == 1.0);
        o.put("singTime", num(self.sing_time), self.sing_time == DEFAULT_SING_TIME);
        o.put("startingAnimation", Value::from(self.starting_animation.clone()), self.starting_animation.is_empty());
        o.put("offsets", pair(self.offsets), self.offsets == [0.0, 0.0]);
        o.put("cameraOffsets", pair(self.camera_offsets), self.camera_offsets == [0.0, 0.0]);
        if let Some(h) = &self.health_icon {
            o.node("healthIcon", h.to_node());
        }
        if let Some(d) = &self.death {
            o.node("death", d.to_node());
        }
        // Unknown keys go before the animation list, which reads best last.
        let anims = Node::Arr(self.animations.iter().map(AnimDoc::to_node).collect());
        let keep_anims = o.has.contains("animations") || !self.animations.is_empty();
        let extra: Vec<(String, Value)> = self.extra.iter().filter(|(k, _)| !(keep_anims && k == "animations")).cloned().collect();
        let mut node = o.finish(&extra);
        if keep_anims {
            if let Node::Obj(v) = &mut node {
                v.push(("animations".into(), anims));
            }
        }
        node
    }

    /// The file as JSON.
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

    /// The keys this file has that the editor doesn't know (kept as they are).
    pub fn extra_keys(&self) -> Vec<String> {
        self.extra.iter().map(|(k, _)| k.clone()).collect()
    }

    pub fn is_multi(&self) -> bool {
        self.render_type.starts_with("multi")
    }

    pub fn is_animate(&self) -> bool {
        self.render_type.contains("animate")
    }

    pub fn anim(&self, name: &str) -> Option<&AnimDoc> {
        self.animations.iter().find(|a| a.name == name)
    }

    /// The animation the character idles in (`idle`, else `danceRight`).
    pub fn idle_name(&self) -> Option<&str> {
        ["idle", "danceRight", "danceLeft"].into_iter().find(|n| self.anim(n).is_some())
    }

    /// A name not used by any animation yet: `base`, `base2`, `base3`, ...
    pub fn free_anim_name(&self, base: &str) -> String {
        let base = if base.is_empty() { "anim" } else { base };
        if self.anim(base).is_none() {
            return base.into();
        }
        (2..).map(|i| format!("{base}{i}")).find(|n| self.anim(n).is_none()).unwrap_or_default()
    }

    /// Plain-English problems (atlas checks are the frontend's).
    pub fn problems(&self) -> Vec<Problem> {
        let mut out = vec![];
        let mut err = |anim: Option<usize>, text: String| out.push(Problem { severity: Severity::Error, anim, text });
        if self.asset_path.trim().is_empty() {
            err(None, "No image (asset path) yet: pick the character's sprite sheet.".into());
        }
        if !RENDER_TYPES.contains(&self.render_type.as_str()) {
            err(None, format!("Unknown render type \"{}\".", self.render_type));
        }
        if self.scale <= 0.0 {
            err(None, "Scale must be more than 0.".into());
        }
        if self.idle_name().is_none() {
            err(None, "No idle animation: add one named \"idle\" (or \"danceLeft\" + \"danceRight\" for a dancer).".into());
        }
        let mut seen = std::collections::HashSet::new();
        for (i, a) in self.animations.iter().enumerate() {
            if a.name.trim().is_empty() {
                err(Some(i), format!("Animation #{} has no name.", i + 1));
            } else if !seen.insert(a.name.as_str()) {
                err(Some(i), format!("Two animations are called \"{}\"; the second one is ignored.", a.name));
            }
            if a.prefix.trim().is_empty() {
                err(Some(i), format!("\"{}\" has no prefix: pick which frames it plays.", a.name));
            }
            if a.frame_rate <= 0.0 {
                err(Some(i), format!("\"{}\" has a frame rate of {}; it needs more than 0.", a.name, a.frame_rate));
            }
        }
        let mut warn = |anim: Option<usize>, text: String| out.push(Problem { severity: Severity::Warning, anim, text });
        let dancer = self.anim("danceLeft").is_some() || self.anim("danceRight").is_some();
        if dancer && (self.anim("danceLeft").is_none() || self.anim("danceRight").is_none()) {
            warn(None, "Dancers need both \"danceLeft\" and \"danceRight\".".into());
        }
        let missing: Vec<&str> = SING_ANIMS.into_iter().filter(|n| self.anim(n).is_none()).collect();
        if !missing.is_empty() && missing.len() < 4 {
            warn(None, format!("Missing sing animation{}: {}.", if missing.len() > 1 { "s" } else { "" }, missing.join(", ")));
        } else if missing.len() == 4 && !dancer {
            warn(None, "No sing animations (singLEFT, singDOWN, singUP, singRIGHT): this character can't sing.".into());
        }
        if !self.starting_animation.is_empty() && self.anim(&self.starting_animation).is_none() {
            warn(None, format!("Starting animation \"{}\" isn't in the list.", self.starting_animation));
        }
        if self.sing_time <= 0.0 {
            warn(None, "Sing time is 0: sing poses snap back to idle at once.".into());
        }
        if self.is_multi() {
            for (i, a) in self.animations.iter().enumerate() {
                if a.asset_path.is_empty() {
                    continue;
                }
                if a.asset_path == self.asset_path {
                    warn(Some(i), format!("\"{}\" names the main image as its own; you can leave its image empty.", a.name));
                }
            }
        } else if self.animations.iter().any(|a| !a.asset_path.is_empty()) {
            warn(None, "Some animations have their own image, but the render type isn't a multi-atlas one, so those images are ignored.".into());
        }
        out.sort_by(|a, b| b.severity.cmp(&a.severity));
        out
    }
}

// ----------------------------------------------------------------------
// Reading
// ----------------------------------------------------------------------

/// Remove `key` from `m` if `f` reads it (a value of the wrong type stays in `m`, kept as is).
pub(crate) fn take<T>(m: &mut Map<String, Value>, has: &mut BTreeSet<String>, key: &str, f: impl Fn(&Value) -> Option<T>) -> Option<T> {
    let v = f(m.get(key)?)?;
    m.remove(key);
    has.insert(key.to_owned());
    Some(v)
}

pub(crate) fn str_of(v: &Value) -> Option<String> {
    v.as_str().map(str::to_owned)
}

pub(crate) fn pair_of(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array()?;
    if a.len() != 2 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?])
}

fn ints_of(v: &Value) -> Option<Vec<i32>> {
    v.as_array()?.iter().map(|x| x.as_i64().map(|i| i as i32)).collect()
}

// ----------------------------------------------------------------------
// Writing
// ----------------------------------------------------------------------

/// A number, whole numbers without a `.0`.
pub fn num(v: f64) -> Value {
    if !v.is_finite() {
        return Value::from(0);
    }
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Value::from(v as i64)
    } else {
        Value::from(v)
    }
}

pub(crate) fn pair(p: [f64; 2]) -> Value {
    Value::Array(vec![num(p[0]), num(p[1])])
}

/// Keys in writing order.
pub(crate) enum Node {
    Leaf(Value),
    Obj(Vec<(String, Node)>),
    Arr(Vec<Node>),
}

pub(crate) struct Obj<'a> {
    pub(crate) has: &'a BTreeSet<String>,
    out: Vec<(String, Node)>,
}

impl<'a> Obj<'a> {
    pub(crate) fn new(has: &'a BTreeSet<String>) -> Self {
        Self { has, out: vec![] }
    }

    /// Write `key` if the source had it or it isn't the default.
    pub(crate) fn put(&mut self, key: &str, v: Value, is_default: bool) {
        if self.has.contains(key) || !is_default {
            self.out.push((key.into(), Node::Leaf(v)));
        }
    }

    pub(crate) fn node(&mut self, key: &str, n: Node) {
        self.out.push((key.into(), n));
    }

    pub(crate) fn finish(mut self, extra: &[(String, Value)]) -> Node {
        for (k, v) in extra {
            if !self.out.iter().any(|(o, _)| o == k) {
                self.out.push((k.clone(), Node::Leaf(v.clone())));
            }
        }
        Node::Obj(self.out)
    }
}

impl Node {
    pub(crate) fn to_value(&self) -> Value {
        match self {
            Node::Leaf(v) => v.clone(),
            Node::Arr(a) => Value::Array(a.iter().map(Node::to_value).collect()),
            Node::Obj(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), v.to_value())).collect()),
        }
    }

    pub(crate) fn write(&self, s: &mut String, depth: usize) {
        match self {
            Node::Leaf(v) => write_value(v, s, depth),
            Node::Arr(a) => write_list(a.iter().map(|n| n as &dyn Writable).collect(), s, depth),
            Node::Obj(o) => write_obj(o.iter().map(|(k, v)| (k.as_str(), v as &dyn Writable)).collect(), s, depth),
        }
    }
}

trait Writable {
    fn put(&self, s: &mut String, depth: usize);
    fn scalar(&self) -> bool;
}

impl Writable for Node {
    fn put(&self, s: &mut String, depth: usize) {
        self.write(s, depth)
    }
    fn scalar(&self) -> bool {
        matches!(self, Node::Leaf(v) if !v.is_object() && !v.is_array())
    }
}

impl Writable for Value {
    fn put(&self, s: &mut String, depth: usize) {
        write_value(self, s, depth)
    }
    fn scalar(&self) -> bool {
        !self.is_object() && !self.is_array()
    }
}

fn indent(s: &mut String, depth: usize) {
    for _ in 0..depth {
        s.push_str("  ");
    }
}

fn write_value(v: &Value, s: &mut String, depth: usize) {
    match v {
        Value::Array(a) => write_list(a.iter().map(|n| n as &dyn Writable).collect(), s, depth),
        Value::Object(o) => write_obj(o.iter().map(|(k, v)| (k.as_str(), v as &dyn Writable)).collect(), s, depth),
        other => s.push_str(&serde_json::to_string(other).unwrap_or_default()),
    }
}

fn write_list(items: Vec<&dyn Writable>, s: &mut String, depth: usize) {
    if items.is_empty() {
        s.push_str("[]");
        return;
    }
    if items.iter().all(|i| i.scalar()) {
        s.push('[');
        for (i, it) in items.iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            it.put(s, depth);
        }
        s.push(']');
        return;
    }
    s.push_str("[\n");
    for (i, it) in items.iter().enumerate() {
        indent(s, depth + 1);
        it.put(s, depth + 1);
        if i + 1 < items.len() {
            s.push(',');
        }
        s.push('\n');
    }
    indent(s, depth);
    s.push(']');
}

fn write_obj(items: Vec<(&str, &dyn Writable)>, s: &mut String, depth: usize) {
    if items.is_empty() {
        s.push_str("{}");
        return;
    }
    s.push_str("{\n");
    for (i, (k, v)) in items.iter().enumerate() {
        indent(s, depth + 1);
        s.push_str(&serde_json::to_string(k).unwrap_or_default());
        s.push_str(": ");
        v.put(s, depth + 1);
        if i + 1 < items.len() {
            s.push(',');
        }
        s.push('\n');
    }
    indent(s, depth);
    s.push('}');
}

/// `a` and `b` mean the same JSON (numbers compared by value, keys in any order).
pub fn same_json(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same_json(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same_json(v, w))),
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(text: &str) {
        let src: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
        let doc = CharDoc::parse(text).unwrap();
        let out = doc.to_pretty();
        let back: Value = serde_json::from_str(&out).unwrap();
        assert!(same_json(&src, &back), "round trip changed the data:\n--- in\n{text}\n--- out\n{out}");
        // And again: stable.
        let doc2 = CharDoc::parse(&out).unwrap();
        assert_eq!(doc, doc2);
        assert_eq!(out, doc2.to_pretty());
    }

    #[test]
    fn keeps_unknown_and_odd_fields() {
        round_trip(
            r#"{
  "version": "1.0.0",
  "name": "Test",
  "assetPath": "characters/test",
  "scale": 1,
  "singTime": 8,
  "flipX": false,
  "offsets": [0, 0],
  "atlasSettings": { "useRenderTexture": true },
  "someModThing": [1, {"a": null}],
  "healthIcon": { "id": "dad", "isPixel": false, "weird": 3 },
  "death": { "cameraZoom": 1.2 },
  "scale2": "x",
  "animations": [
    { "name": "idle", "prefix": "Idle", "frameRate": 24, "looped": false, "offsets": [1.5, -2], "renderType": "foo" },
    { "name": "singLEFT", "prefix": "Left", "frameIndices": [0, 1, 2], "animType": "symbol", "assetPath": "x:y" }
  ]
}"#,
        );
    }

    #[test]
    fn wrong_types_are_kept_not_dropped() {
        round_trip(r#"{ "name": "x", "assetPath": "a", "scale": "big", "offsets": [1, 2, 3], "animations": "nope" }"#);
        round_trip(r#"{ "name": "x", "assetPath": "a", "animations": [ { "name": "idle", "prefix": "a", "looped": "yes" } ] }"#);
        round_trip(r#"{ "assetPath": "a" }"#);
    }

    #[test]
    fn new_fields_are_written_only_when_set() {
        let mut d = CharDoc::starter("New");
        d.asset_path = "characters/new".into();
        let v = d.to_value();
        assert!(v.get("scale").is_none());
        assert!(v.get("singTime").is_none());
        assert_eq!(v["animations"][0], serde_json::json!({ "name": "idle", "prefix": "" }));
        d.scale = 0.5;
        d.animations[0].offsets = [3.0, -4.0];
        d.animations[0].looped = true;
        let v = d.to_value();
        assert_eq!(v["scale"], serde_json::json!(0.5));
        assert_eq!(v["animations"][0]["offsets"], serde_json::json!([3, -4]));
        assert_eq!(v["animations"][0]["looped"], serde_json::json!(true));
        // The written file parses as the game's own type.
        let gd: crate::stage::CharacterData = serde_json::from_value(v).unwrap();
        assert_eq!(gd.scale, 0.5);
        assert_eq!(gd.animations[0].offsets, [3.0, -4.0]);
    }

    #[test]
    fn number_lists_stay_on_one_line() {
        let mut d = CharDoc::starter("A");
        d.asset_path = "a".into();
        d.animations[0].frame_indices = vec![0, 1, 2];
        let s = d.to_pretty();
        assert!(s.contains("\"frameIndices\": [0, 1, 2]"), "{s}");
    }

    #[test]
    fn problems_in_plain_english() {
        let d = CharDoc::default();
        let p = d.problems();
        assert!(p.iter().any(|p| p.text.contains("No image")));
        assert!(p.iter().any(|p| p.text.contains("No idle animation")));
        let mut d = CharDoc::starter("A");
        d.asset_path = "a".into();
        for a in &mut d.animations {
            a.prefix = "x".into();
        }
        assert!(d.problems().iter().all(|p| p.severity == Severity::Warning), "{:?}", d.problems());
        d.animations.push(AnimDoc::new("idle", "y"));
        assert!(d.problems().iter().any(|p| p.text.contains("Two animations")));
    }

    /// Every base-game character: parse → write → the same data.
    /// Needs the real game: `RUSTED_MIC_TEST_ASSETS=<install>/assets`.
    #[test]
    fn base_game_characters_round_trip() {
        let Some(root) = std::env::var_os("RUSTED_MIC_TEST_ASSETS") else { return };
        let dir = std::path::PathBuf::from(root).join("data").join("characters");
        let mut n = 0;
        for e in crate::vfs::read_dir(&dir).expect("characters folder") {
            let p = dir.join(&e.name);
            if !e.name.ends_with(".json") {
                continue;
            }
            let text = crate::vfs::read_to_string(&p).unwrap();
            round_trip(&text);
            // What the editor writes, the game reads the same way.
            let ours: crate::stage::CharacterData = serde_json::from_str(&text).unwrap();
            let written: crate::stage::CharacterData = serde_json::from_str(&CharDoc::parse(&text).unwrap().to_pretty()).unwrap();
            assert_eq!(format!("{ours:?}"), format!("{written:?}"), "{}", e.name);
            n += 1;
        }
        assert!(n > 10, "only {n} characters found");
    }
}
