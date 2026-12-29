//! The RM Engine's 3D stage file, `stages3d/<id>/stage3d.json`. Its models
//! and pictures sit in the same folder. One unit is about a metre, y is up.

use serde::{Deserialize, Serialize};

use super::math::V3;

pub const FORMAT: &str = "rm-stage-3d";
pub const FILE: &str = "stage3d.json";
/// A song's stage named this way (`3d:<id>`) is a 3D one.
pub const PREFIX: &str = "3d:";

fn yes() -> bool {
    true
}
fn one() -> f32 {
    1.0
}
fn ones() -> V3 {
    [1.0; 3]
}
fn white() -> String {
    "#ffffff".into()
}
fn is_yes(b: &bool) -> bool {
    *b
}
fn is_no(b: &bool) -> bool {
    !*b
}
fn is_one(v: &f32) -> bool {
    *v == 1.0
}
fn is_zero(v: &f32) -> bool {
    *v == 0.0
}
fn is_ones(v: &V3) -> bool {
    *v == [1.0; 3]
}
fn is_zeros(v: &V3) -> bool {
    *v == [0.0; 3]
}
fn is_white(s: &str) -> bool {
    s.eq_ignore_ascii_case("#ffffff")
}
fn is_still(m: &Motion) -> bool {
    m.kind == Move3::Still
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum What {
    #[default]
    Model,
    Shape,
    Light,
    /// A flat picture standing in the scene.
    Picture,
    Smoke,
    /// Holds other objects, so they move together.
    Folder,
}

pub const SHAPES: [&str; 8] = ["box", "plane", "sphere", "cylinder", "cone", "hill", "mountain", "ground"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lamp {
    Sun,
    #[default]
    Point,
    Spot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightDef {
    pub kind: Lamp,
    pub power: f32,
    /// How far it reaches.
    pub range: f32,
    /// A spot light's cone, edge to edge, in degrees.
    pub angle: f32,
    pub shadows: bool,
    /// How much brighter it gets on each beat, fading until the next.
    #[serde(skip_serializing_if = "is_zero")]
    pub beat: f32,
}

impl Default for LightDef {
    fn default() -> Self {
        Self { kind: Lamp::Point, power: 1.0, range: 10.0, angle: 45.0, shadows: true, beat: 0.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Move3 {
    #[default]
    Still,
    /// Turns on the spot.
    Spin,
    /// Drives round in a circle, facing the way it goes.
    Circle,
    /// Hops on the beat.
    Hop,
    /// Floats up and down.
    Float,
    /// Slides along x and starts over.
    Drift,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Motion {
    pub kind: Move3,
    /// Degrees a second (spin, circle), units a second (drift), times a second (float).
    pub speed: f32,
    /// The circle's radius, the hop's or float's height, how far it drifts.
    pub size: f32,
    /// Beats between hops.
    pub every: f32,
    /// Where in its movement it starts, 0 to 1.
    pub start: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self { kind: Move3::Still, speed: 1.0, size: 1.0, every: 1.0, start: 0.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Obj {
    pub id: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub what: What,
    /// The folder it's in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
    #[serde(default, skip_serializing_if = "is_zeros")]
    pub pos: V3,
    /// Degrees.
    #[serde(default, skip_serializing_if = "is_zeros")]
    pub rot: V3,
    #[serde(default = "ones", skip_serializing_if = "is_ones")]
    pub scale: V3,
    /// The model, picture or shape, from the stage's folder.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
    /// A shape's picture, and how many times it repeats.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub skin: String,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub tile: f32,
    #[serde(default = "white", skip_serializing_if = "is_white_s")]
    pub color: String,
    /// Shines by itself.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub glow: f32,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub alpha: f32,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub shadow: bool,
    /// The model's animation, and how fast it plays.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub anim: String,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub anim_speed: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub light: Option<LightDef>,
    #[serde(default, skip_serializing_if = "is_still")]
    pub motion: Motion,
    /// A picture always turns to the camera.
    #[serde(default, skip_serializing_if = "is_no")]
    pub face_camera: bool,
    #[serde(default, skip_serializing_if = "is_no")]
    pub hidden: bool,
    /// Can't be picked in the editor's view.
    #[serde(default, skip_serializing_if = "is_no")]
    pub locked: bool,
}

fn is_white_s(s: &String) -> bool {
    is_white(s)
}

impl Obj {
    pub fn new(id: u32, what: What, name: &str) -> Self {
        let mut o: Self = serde_json::from_value(serde_json::json!({ "id": id })).expect("an object");
        o.what = what;
        o.name = name.into();
        o
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stand {
    pub pos: V3,
    /// Which way it faces, in degrees about the up axis (0: +z).
    pub turn: f32,
    pub scale: f32,
    /// How much the stage's lights change it (0: not at all).
    pub lit: f32,
    pub shadow: bool,
    /// The 3D character shown here instead of the song's 2D one, when it
    /// takes that one's place (empty: always the 2D one).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
}

impl Default for Stand {
    fn default() -> Self {
        Self { pos: [0.0; 3], turn: 0.0, scale: 1.0, lit: 0.6, shadow: true, model: String::new() }
    }
}

/// A camera standing anywhere in the stage. The first three are the ones
/// songs use for the player, opponent and spectator (they have nothing to do
/// with where those stand); others are used when a chart or script asks for
/// them by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shot {
    pub name: String,
    pub pos: V3,
    pub look: V3,
    /// Up and down, in degrees.
    pub fov: f32,
}

impl Default for Shot {
    fn default() -> Self {
        Self { name: String::new(), pos: [0.0, 2.4, 9.0], look: [0.0, 1.6, 0.0], fov: 40.0 }
    }
}

/// A stage's cameras; always at least the first three.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct Shots(pub Vec<Shot>);

impl Shots {
    pub fn get(&self, i: usize) -> &Shot {
        &self.0[i.min(self.0.len() - 1)]
    }
    pub fn get_mut(&mut self, i: usize) -> &mut Shot {
        let n = self.0.len() - 1;
        &mut self.0[i.min(n)]
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// The first three in their places, made if the file left them out.
    fn settle(&mut self) {
        for (i, n) in SPOTS.iter().enumerate() {
            let c = match self.0.iter().position(|c| c.name == *n) {
                Some(k) => self.0.remove(k),
                None => Shot { name: n.to_string(), ..Default::default() },
            };
            self.0.insert(i, c);
        }
    }
}

/// The three spots characters stand on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Three<T: Default> {
    pub player: T,
    pub opponent: T,
    pub spectator: T,
}

pub const SPOTS: [&str; 3] = ["player", "opponent", "spectator"];

impl<T: Default> Three<T> {
    pub fn get(&self, i: usize) -> &T {
        [&self.player, &self.opponent, &self.spectator][i.min(2)]
    }
    pub fn get_mut(&mut self, i: usize) -> &mut T {
        match i {
            0 => &mut self.player,
            1 => &mut self.opponent,
            _ => &mut self.spectator,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct World3 {
    pub sky_top: String,
    pub sky_middle: String,
    pub sky_bottom: String,
    /// Light that comes from everywhere: how much, from above and below.
    pub ambient: f32,
    pub ambient_top: String,
    pub ambient_bottom: String,
    pub fog: bool,
    pub fog_color: String,
    pub fog_start: f32,
    pub fog_end: f32,
    /// 0 smooth shading, 1 cel shading.
    pub toon: f32,
    pub brightness: f32,
    /// How far from the middle the sun's shadows reach.
    pub shadow_range: f32,
}

impl Default for World3 {
    fn default() -> Self {
        Self {
            sky_top: "#3f7fd6".into(),
            sky_middle: "#cfe6ff".into(),
            sky_bottom: "#8a8f99".into(),
            ambient: 0.55,
            ambient_top: "#cfe0ff".into(),
            ambient_bottom: "#6b6460".into(),
            fog: false,
            fog_color: "#cfe6ff".into(),
            fog_start: 20.0,
            fog_end: 80.0,
            toon: 0.7,
            brightness: 1.0,
            shadow_range: 14.0,
        }
    }
}

/// Who made something in the stage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Credit {
    pub title: String,
    pub author: String,
    pub license: String,
    pub link: String,
    /// The files it's about, as objects name them.
    pub files: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stage3d {
    pub format: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub name: String,
    /// Songs that play here instead of on their own stage (the game's own
    /// songs, or ones from the same mod): `song`, or `song/difficulty`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub songs: Vec<String>,
    #[serde(default)]
    pub world: World3,
    #[serde(default)]
    pub spots: Three<Stand>,
    #[serde(default)]
    pub cameras: Shots,
    /// How far the 2D characters' camera bops zoom, times the usual.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub bop: f32,
    #[serde(default)]
    pub objects: Vec<Obj>,
    #[serde(default)]
    pub credits: Vec<Credit>,
}

impl Stage3d {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut s: Self = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        if s.format != FORMAT {
            return Err(format!("not a 3D stage file (format \"{}\")", s.format));
        }
        s.cameras.settle();
        Ok(s)
    }

    pub fn to_pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    pub fn empty(name: &str) -> Self {
        let stand = |x: f32, z: f32| Stand { pos: [x, 0.0, z], ..Default::default() };
        let mut sun = Obj::new(1, What::Light, "Sun");
        sun.pos = [-4.0, 9.0, 6.0];
        sun.rot = [-50.0, -35.0, 0.0];
        sun.color = "#fff2d8".into();
        sun.light = Some(LightDef { kind: Lamp::Sun, power: 1.1, ..Default::default() });
        let mut floor = Obj::new(2, What::Shape, "Floor");
        floor.file = "box".into();
        floor.pos = [0.0, -0.25, 0.0];
        floor.scale = [20.0, 0.5, 14.0];
        floor.color = "#9aa3ad".into();
        Self {
            format: FORMAT.into(),
            version: "1.0".into(),
            name: name.into(),
            songs: vec![],
            world: World3::default(),
            spots: Three { player: stand(2.6, 0.0), opponent: stand(-2.6, 0.0), spectator: stand(0.0, -1.6) },
            cameras: Shots(vec![
                Shot { name: "player".into(), pos: [1.4, 2.3, 8.2], look: [1.6, 1.6, 0.0], fov: 38.0 },
                Shot { name: "opponent".into(), pos: [-1.4, 2.3, 8.2], look: [-1.6, 1.8, 0.0], fov: 38.0 },
                Shot { name: "spectator".into(), pos: [0.0, 2.5, 9.0], look: [0.0, 1.7, 0.0], fov: 38.0 },
            ]),
            bop: 1.0,
            objects: vec![sun, floor],
            credits: vec![],
        }
    }

    pub fn wants(&self, song: &str, difficulty: &str) -> bool {
        self.songs.iter().any(|s| match s.split_once('/') {
            Some((s, d)) => s.eq_ignore_ascii_case(song) && d.eq_ignore_ascii_case(difficulty),
            None => s.eq_ignore_ascii_case(song),
        })
    }

    pub fn find(&self, id: u32) -> Option<&Obj> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn find_mut(&mut self, id: u32) -> Option<&mut Obj> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    pub fn next_id(&self) -> u32 {
        self.objects.iter().map(|o| o.id).max().unwrap_or(0) + 1
    }

    /// The files its objects use that nobody is credited for.
    pub fn uncredited(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for o in &self.objects {
            for f in [&o.file, &o.skin] {
                let made_here = f.is_empty() || (o.what == What::Shape && f == &o.file);
                if !made_here && !out.contains(f) && !self.credits.iter().any(|c| !c.author.trim().is_empty() && c.files.contains(f)) {
                    out.push(f.clone());
                }
            }
        }
        out
    }

    /// The credits as a text file, for beside the stage.
    pub fn credits_text(&self) -> String {
        let mut s = format!("{}\nMade in RM Engine's 3D stage editor. It uses work by:\n", if self.name.is_empty() { "3D stage" } else { &self.name });
        for c in &self.credits {
            s += &format!("\n{} by {}\n", c.title, c.author);
            if !c.license.is_empty() {
                s += &format!("  License: {}\n", c.license);
            }
            if !c.link.is_empty() {
                s += &format!("  {}\n", c.link);
            }
            for f in &c.files {
                s += &format!("  - {f}\n");
            }
        }
        for f in self.uncredited() {
            s += &format!("\nNo credit written yet: {f}\n");
        }
        s
    }
}

/// `#rrggbb` as linear light.
pub fn linear(hex: &str) -> V3 {
    let h = u32::from_str_radix(hex.trim().trim_start_matches('#'), 16).unwrap_or(0xffffff);
    [16, 8, 0].map(|s| (((h >> s) & 0xff) as f32 / 255.0).powf(2.2))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Stage3d::empty("Test");
        let mut o = Obj::new(s.next_id(), What::Model, "Crate");
        o.file = "models/crate.glb".into();
        s.objects.push(o);
        let t = s.to_pretty();
        assert_eq!(Stage3d::parse(&t).unwrap(), s);
        assert!(Stage3d::parse("{\"format\":\"rm-stage\"}").is_err());
        assert_eq!(s.uncredited(), ["models/crate.glb"]);
        s.songs = vec!["ugh".into(), "bopeebo/nightmare".into()];
        assert!(s.wants("Ugh", "easy") && s.wants("bopeebo", "nightmare") && !s.wants("bopeebo", "hard") && !s.wants("guns", "hard"));
        // Cameras in any order, or left out.
        let c = Stage3d::parse("{\"format\":\"rm-stage-3d\",\"cameras\":[{\"name\":\"tower\"},{\"name\":\"opponent\"}]}").unwrap();
        assert_eq!(c.cameras.0.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["player", "opponent", "spectator", "tower"]);
        s.credits.push(Credit { title: "Crates".into(), author: "Someone".into(), files: vec!["models/crate.glb".into()], ..Default::default() });
        assert!(s.uncredited().is_empty() && s.credits_text().contains("Crates by Someone"));
    }
}
