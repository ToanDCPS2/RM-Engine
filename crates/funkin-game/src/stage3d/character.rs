//! The RM Engine's 3D character file, `characters3d/<id>/character3d.json`,
//! and how it moves: a model with bones (its file sits in the same folder),
//! and for each of the 2D game's animations a clip made in Blender, poses made
//! in the character editor, or both.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::format::Credit;
use super::math::*;
use super::model::{Model, Trs};

pub const FORMAT: &str = "rm-character-3d";
pub const FILE: &str = "character3d.json";

/// The animations songs ask for, for the editor to offer.
pub const USUAL: [&str; 10] = ["idle", "singLEFT", "singDOWN", "singUP", "singRIGHT", "singLEFTmiss", "singDOWNmiss", "singUPmiss", "singRIGHTmiss", "hey"];

fn yes() -> bool {
    true
}
fn is_yes(b: &bool) -> bool {
    *b
}
fn is_no(b: &bool) -> bool {
    !*b
}
fn one() -> f32 {
    1.0
}
fn is_one(v: &f32) -> bool {
    *v == 1.0
}
fn is_zero(v: &f32) -> bool {
    *v == 0.0
}
fn ones() -> V3 {
    [1.0; 3]
}
fn is_ones(v: &V3) -> bool {
    *v == [1.0; 3]
}
fn is_zeros(v: &V3) -> bool {
    *v == [0.0; 3]
}

/// What one bone does in a pose, from how it is in the model. All three go by
/// the character's own directions (x to its left, y up, z ahead), whichever
/// way the bone was made.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bend {
    /// Degrees: leaning ahead, turning, tilting sideways.
    #[serde(default, skip_serializing_if = "is_zeros")]
    pub turn: V3,
    #[serde(default, skip_serializing_if = "is_zeros")]
    pub shift: V3,
    #[serde(default = "ones", skip_serializing_if = "is_ones")]
    pub size: V3,
}

impl Default for Bend {
    fn default() -> Self {
        Self { turn: [0.0; 3], shift: [0.0; 3], size: [1.0; 3] }
    }
}

/// A pose at one moment of an animation. Bones it doesn't name stay as they are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Key3 {
    /// Seconds from the start.
    pub at: f32,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub bones: BTreeMap<String, Bend>,
    /// The model's face shapes (Blender's shape keys), 0 to 1.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub faces: BTreeMap<String, f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Act3 {
    pub name: String,
    /// The model's own animation, played under the poses.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub clip: String,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub speed: f32,
    #[serde(default, rename = "loop", skip_serializing_if = "is_no")]
    pub loops: bool,
    /// Seconds, for one without a clip.
    #[serde(default = "one")]
    pub length: f32,
    /// Fitted to this many beats of the song (0: plays at its own pace).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub beats: f32,
    /// Poses ease into each other instead of moving evenly.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub smooth: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Key3>,
}

impl Act3 {
    pub fn new(name: &str) -> Self {
        let idle = name == "idle";
        Self { name: name.into(), clip: String::new(), speed: 1.0, loops: idle, length: if idle { 1.0 } else { 0.4 }, beats: if idle { 2.0 } else { 0.0 }, smooth: true, keys: vec![Key3::default()] }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Character3d {
    pub format: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub name: String,
    /// The model, from this folder.
    #[serde(default)]
    pub file: String,
    /// The 2D characters it takes the place of on a spot that shows it
    /// (none: whoever stands there).
    #[serde(default, rename = "for", skip_serializing_if = "Vec::is_empty")]
    pub plays: Vec<String>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn: f32,
    #[serde(default, skip_serializing_if = "is_zeros")]
    pub pos: V3,
    /// A drawn line around it, this thick (0: none).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub outline: f32,
    #[serde(default = "black")]
    pub outline_color: String,
    /// Seconds from one animation into the next.
    #[serde(default = "blend")]
    pub blend: f32,
    #[serde(default)]
    pub anims: Vec<Act3>,
    #[serde(default)]
    pub credits: Vec<Credit>,
}

fn black() -> String {
    "#000000".into()
}
fn blend() -> f32 {
    0.07
}

pub fn folder(root: &Path, id: &str) -> PathBuf {
    root.join("characters3d").join(id)
}

/// Every 3D character there is.
pub fn list(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = funkin_core::vfs::read_dir(&root.join("characters3d"))
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir && funkin_core::vfs::is_file(&e.path.join(FILE)))
        .map(|e| e.name)
        .collect();
    v.sort();
    v
}

pub fn read(root: &Path, id: &str) -> Result<Character3d, String> {
    Character3d::parse(&funkin_core::vfs::read_to_string(&folder(root, id).join(FILE)).map_err(|e| e.to_string())?)
}

impl Character3d {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut c: Self = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        if c.format != FORMAT {
            return Err(format!("not a 3D character file (format \"{}\")", c.format));
        }
        c.settle();
        Ok(c)
    }

    /// Poses in the order they come.
    pub fn settle(&mut self) {
        for a in &mut self.anims {
            a.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
        }
    }

    pub fn to_pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    pub fn empty(name: &str) -> Self {
        Self {
            format: FORMAT.into(),
            version: "1.0".into(),
            name: name.into(),
            file: String::new(),
            plays: vec![],
            scale: 1.0,
            turn: 0.0,
            pos: [0.0; 3],
            outline: 0.0,
            outline_color: black(),
            blend: blend(),
            anims: USUAL[..5].iter().map(|n| Act3::new(n)).collect(),
            credits: vec![],
        }
    }

    pub fn stands_for(&self, id: &str) -> bool {
        self.plays.is_empty() || self.plays.iter().any(|p| p.eq_ignore_ascii_case(id))
    }

    pub fn credited(&self) -> bool {
        self.file.is_empty() || self.credits.iter().any(|c| !c.author.trim().is_empty())
    }

    /// The animation to show for one of the 2D character's, and whether it's a
    /// miss without a pose of its own (shown darker).
    pub fn find(&self, name: &str) -> (Option<usize>, bool) {
        let at = |n: &str| self.anims.iter().position(|a| a.name.eq_ignore_ascii_case(n));
        if let Some(i) = at(name) {
            return (Some(i), false);
        }
        let mut n = name;
        let mut missed = false;
        loop {
            if let Some(b) = n.strip_suffix("miss") {
                (n, missed) = (b, true);
            } else if let Some(k) = n.rfind('-') {
                n = &n[..k];
            } else {
                return (at("idle"), false);
            }
            if let Some(i) = at(n) {
                return (Some(i), missed);
            }
        }
    }

    /// How long an animation is, in seconds at its own pace.
    pub fn length(&self, i: usize, m: &Model) -> f32 {
        let a = &self.anims[i];
        let l = m.anims.iter().find(|c| c.name == a.clip).map_or(a.length, |c| c.length);
        l.max(0.01)
    }

    /// The credits as a text file, for beside the character.
    pub fn credits_text(&self) -> String {
        let mut s = format!("{}\nMade in RM Engine's 3D character editor. It uses work by:\n", if self.name.is_empty() { "3D character" } else { &self.name });
        for c in &self.credits {
            s += &format!("\n{} by {}\n", c.title, c.author);
            for l in [&c.license, &c.link] {
                if !l.is_empty() {
                    s += &format!("  {l}\n");
                }
            }
        }
        s
    }

    /// How the model stands `t` seconds into an animation: its bones, and how
    /// much of each face shape shows.
    pub fn pose(&self, i: Option<usize>, t: f32, m: &Model) -> Pose3 {
        let Some(a) = i.and_then(|i| self.anims.get(i)) else { return Pose3::rest(m) };
        let length = self.length(i.unwrap_or(0), m);
        let t = if a.loops { t.rem_euclid(length) } else { t.clamp(0.0, length) };
        let clip = m.anims.iter().position(|c| c.name == a.clip);
        // (A hair before the end: a clip at its full length is at its start.)
        let mut p = Pose3 { bones: m.locals(clip.map(|c| (c, t.min(length - 1e-4)))), faces: vec![0.0; m.faces.len()] };
        let (k0, k1, k) = between(a, t, length);
        let Some((k0, k1)) = k0.zip(k1) else { return p };
        let none = Bend::default();
        for name in k0.bones.keys().chain(k1.bones.keys().filter(|n| !k0.bones.contains_key(*n))) {
            let Some(b) = m.bone(name) else { continue };
            let (x, y) = (k0.bones.get(name).unwrap_or(&none), k1.bones.get(name).unwrap_or(&none));
            m.bend(&mut p.bones, b, slerp(euler(x.turn), euler(y.turn), k), lerp(x.shift, y.shift, k), lerp(x.size, y.size, k));
        }
        for (n, f) in m.faces.iter().zip(&mut p.faces) {
            let (x, y) = (k0.faces.get(n).copied().unwrap_or(0.0), k1.faces.get(n).copied().unwrap_or(0.0));
            *f = x + (y - x) * k;
        }
        p
    }
}

/// The poses before and after a moment, and how far it is between them.
fn between(a: &Act3, t: f32, length: f32) -> (Option<&Key3>, Option<&Key3>, f32) {
    let Some(last) = a.keys.len().checked_sub(1) else { return (None, None, 0.0) };
    let n = a.keys.partition_point(|k| k.at <= t);
    let (x, y, from, to) = match n {
        // Before the first: a loop comes from its last.
        0 if a.loops && last > 0 => (&a.keys[last], &a.keys[0], a.keys[last].at - length, a.keys[0].at),
        0 => return (Some(&a.keys[0]), Some(&a.keys[0]), 0.0),
        n if n <= last => (&a.keys[n - 1], &a.keys[n], a.keys[n - 1].at, a.keys[n].at),
        _ if a.loops && last > 0 => (&a.keys[last], &a.keys[0], a.keys[last].at, a.keys[0].at + length),
        _ => return (Some(&a.keys[last]), Some(&a.keys[last]), 0.0),
    };
    let k = ((t - from) / (to - from).max(1e-5)).clamp(0.0, 1.0);
    (Some(x), Some(y), if a.smooth { k * k * (3.0 - 2.0 * k) } else { k })
}

/// Every part's place, and how much of each face shape shows.
#[derive(Debug, Clone, Default)]
pub struct Pose3 {
    pub bones: Vec<Trs>,
    pub faces: Vec<f32>,
}

impl Pose3 {
    pub fn rest(m: &Model) -> Self {
        Self { bones: m.locals(None), faces: vec![0.0; m.faces.len()] }
    }

    pub fn mix(&self, to: &Pose3, k: f32) -> Pose3 {
        if self.bones.len() != to.bones.len() || self.faces.len() != to.faces.len() {
            return to.clone();
        }
        Pose3 {
            bones: self.bones.iter().zip(&to.bones).map(|(a, b)| Trs { t: lerp(a.t, b.t, k), r: slerp(a.r, b.r, k), s: lerp(a.s, b.s, k) }).collect(),
            faces: self.faces.iter().zip(&to.faces).map(|(a, b)| a + (b - a) * k).collect(),
        }
    }
}

/// A 3D character playing along with the 2D one on its spot.
#[derive(Default)]
pub struct Player3 {
    id: String,
    anim: String,
    /// The 2D animation's clock when last looked at.
    clock: f32,
    /// Where it was when this animation started, and how it's shown now.
    from: Option<Pose3>,
    shown: Option<Pose3>,
    since: f32,
}

impl Player3 {
    /// Its pose now. `clock`: seconds into the 2D animation; `beat`: beats
    /// since the song's start; `dt`: seconds since the last picture.
    #[allow(clippy::too_many_arguments)]
    pub fn follow(&mut self, id: &str, c: &Character3d, m: &Model, anim: &str, clock: f32, beat: f32, dt: f32) -> (Pose3, bool) {
        if self.id != id {
            *self = Self { id: id.to_owned(), ..Default::default() };
        }
        let (at, missed) = c.find(anim);
        let fitted = at.is_some_and(|i| c.anims[i].beats > 0.0 && c.anims[i].loops);
        // One fitted to the beat goes on when the 2D one starts again.
        if self.anim != anim || (clock < self.clock && !fitted) {
            if at.is_none() || c.find(&self.anim).0 != at || !fitted {
                self.from = self.shown.take();
                self.since = 0.0;
            }
            self.anim = anim.to_owned();
        }
        self.clock = clock;
        self.since += dt;
        let t = match at {
            Some(i) if fitted => (beat / c.anims[i].beats).rem_euclid(1.0) * c.length(i, m),
            Some(i) => clock * c.anims[i].speed,
            None => 0.0,
        };
        let mut p = c.pose(at, t, m);
        if let Some(f) = &self.from {
            let k = if c.blend > 0.0 { self.since / c.blend } else { 1.0 };
            if k < 1.0 {
                p = f.mix(&p, k * k * (3.0 - 2.0 * k));
            } else {
                self.from = None;
            }
        }
        self.shown = Some(p.clone());
        (p, missed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_names() {
        let mut c = Character3d::empty("Test");
        c.plays = vec!["bf".into()];
        c.anims[1].keys[0].bones.insert("Head".into(), Bend { turn: [0.0, 20.0, 0.0], ..Default::default() });
        assert_eq!(Character3d::parse(&c.to_pretty()).unwrap(), c);
        assert!(Character3d::parse("{\"format\":\"rm-character\"}").is_err());
        assert!(c.stands_for("BF") && !c.stands_for("pico"));
        assert_eq!(c.find("singLEFT"), (Some(1), false));
        assert_eq!(c.find("singLEFTmiss"), (Some(1), true));
        assert_eq!(c.find("singUP-alt"), (Some(3), false));
        assert_eq!(c.find("singUPmiss-alt"), (Some(3), true));
        assert_eq!(c.find("danceLeft"), (Some(0), false));
    }

    #[test]
    fn poses_follow_their_times() {
        let key = |at| Key3 { at, ..Default::default() };
        let mut a = Act3 { keys: vec![key(0.0), key(0.5)], smooth: false, loops: true, ..Act3::new("idle") };
        let near = |a: &Act3, t: f32| {
            let (x, y, k) = between(a, t, 1.0);
            (x.unwrap().at, y.unwrap().at, (k * 100.0).round() / 100.0)
        };
        assert_eq!(near(&a, 0.25), (0.0, 0.5, 0.5));
        // A loop goes back to its first pose; the rest hold their last.
        assert_eq!(near(&a, 0.75), (0.5, 0.0, 0.5));
        a.loops = false;
        assert_eq!(near(&a, 0.75), (0.5, 0.5, 0.0));
    }
}
