//! RM Engine modcharts: keyframes that move a song's arrows (receptors), made
//! in the modchart editor and played by the engine. A mod keeps them in
//! `data/modcharts/<song>.json` (or `<song>-<variation>.json`).
//!
//! Each of the eight lanes (0-3 the player's, 4-7 the opponent's) has its own
//! keys. At a beat, a lane's values are its last key's, eased toward its next
//! key's by that key's ease; before its first key it's at rest.

use serde::{Deserialize, Serialize};

pub const LANES: usize = 8;

/// The eases the editor offers, in its order.
pub const EASES: [&str; 14] = [
    "linear", "quadIn", "quadOut", "quadInOut", "cubeInOut", "sineIn", "sineOut", "sineInOut", "expoOut", "circOut", "backOut", "elasticOut", "bounceOut", "instant",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    pub beat: f64,
    /// Offset from the arrow's own place, in pixels.
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    /// Degrees.
    #[serde(default)]
    pub angle: f32,
    #[serde(default = "one")]
    pub alpha: f32,
    /// Times the arrow's normal size.
    #[serde(default = "one")]
    pub scale: f32,
    /// How the lane gets here from its previous key.
    #[serde(default = "linear")]
    pub ease: String,
}

fn one() -> f32 {
    1.0
}
fn linear() -> String {
    "linear".into()
}

impl Key {
    pub fn rest(beat: f64) -> Self {
        Key { beat, x: 0.0, y: 0.0, angle: 0.0, alpha: 1.0, scale: 1.0, ease: linear() }
    }
}

/// A lane's values at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub alpha: f32,
    pub scale: f32,
}

impl Pose {
    pub const REST: Pose = Pose { x: 0.0, y: 0.0, angle: 0.0, alpha: 1.0, scale: 1.0 };
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Modchart {
    #[serde(default = "version")]
    pub version: String,
    /// Notes go where their arrow goes (on by default).
    #[serde(default = "yes")]
    pub notes_follow: bool,
    /// Per lane, sorted by beat.
    #[serde(default)]
    pub lanes: [Vec<Key>; LANES],
}

fn version() -> String {
    "1.0.0".into()
}
fn yes() -> bool {
    true
}

pub fn ease(name: &str, t: f64) -> f64 {
    match name {
        "linear" => t.clamp(0.0, 1.0),
        "instant" => {
            if t >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        other => funkin_core::camera::ease(other, t),
    }
}

impl Modchart {
    pub fn new() -> Self {
        Modchart { version: version(), notes_follow: true, lanes: Default::default() }
    }

    pub fn is_empty(&self) -> bool {
        self.lanes.iter().all(Vec::is_empty)
    }

    /// Lane `lane` at `beat`.
    pub fn pose(&self, lane: usize, beat: f64) -> Pose {
        let keys = &self.lanes[lane];
        let next = keys.partition_point(|k| k.beat <= beat);
        let at = |k: &Key| Pose { x: k.x, y: k.y, angle: k.angle, alpha: k.alpha, scale: k.scale };
        if next == keys.len() {
            return keys.last().map(at).unwrap_or(Pose::REST);
        }
        let to = &keys[next];
        let (from, from_beat) = if next == 0 { (Pose::REST, f64::NEG_INFINITY) } else { (at(&keys[next - 1]), keys[next - 1].beat) };
        if next == 0 {
            // Before the first key: at rest.
            return Pose::REST;
        }
        let span = to.beat - from_beat;
        let k = if span <= 0.0 { 1.0 } else { ease(&to.ease, (beat - from_beat) / span) as f32 };
        let l = |a: f32, b: f32| a + (b - a) * k;
        Pose { x: l(from.x, to.x), y: l(from.y, to.y), angle: l(from.angle, to.angle), alpha: l(from.alpha, to.alpha), scale: l(from.scale, to.scale) }
    }

    /// The key at `beat` in `lane` (within half a sixteenth), if any.
    pub fn key_at(&self, lane: usize, beat: f64) -> Option<usize> {
        self.lanes[lane].iter().position(|k| (k.beat - beat).abs() < 1.0 / 32.0)
    }

    /// Put `key` in its lane (replacing one at the same beat), keeping order.
    pub fn set_key(&mut self, lane: usize, key: Key) -> usize {
        if let Some(i) = self.key_at(lane, key.beat) {
            self.lanes[lane][i] = key;
            return i;
        }
        let keys = &mut self.lanes[lane];
        let i = keys.partition_point(|k| k.beat < key.beat);
        keys.insert(i, key);
        i
    }

    pub fn last_beat(&self) -> f64 {
        self.lanes.iter().filter_map(|l| l.last()).map(|k| k.beat).fold(0.0, f64::max)
    }

    pub fn sort(&mut self) {
        for l in &mut self.lanes {
            l.sort_by(|a, b| a.beat.total_cmp(&b.beat));
        }
    }
}

/// The file names a song's modchart may have, most specific first.
pub fn file_names(song: &str, variation: &str) -> Vec<String> {
    let mut v = Vec::new();
    if !variation.is_empty() && variation != "default" {
        v.push(format!("{song}-{variation}.json"));
    }
    v.push(format!("{song}.json"));
    v
}

/// The modchart for a song, from the game's files and enabled mods.
pub fn load(root: &std::path::Path, song: &str, variation: &str) -> Option<Modchart> {
    for name in file_names(song, variation) {
        let path = root.join("shared/data/modcharts").join(&name);
        let Ok(bytes) = funkin_core::vfs::read(&path) else { continue };
        match serde_json::from_slice::<Modchart>(&bytes) {
            Ok(mut m) => {
                m.sort();
                return Some(m);
            }
            Err(e) => log::warn!("modchart {name}: {e}"),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poses_ease_between_keys() {
        let mut m = Modchart::new();
        m.set_key(0, Key { x: 100.0, ..Key::rest(4.0) });
        m.set_key(0, Key { x: 0.0, ease: "instant".into(), ..Key::rest(8.0) });
        assert_eq!(m.pose(0, 0.0), Pose::REST);
        assert_eq!(m.pose(0, 4.0).x, 100.0);
        assert_eq!(m.pose(0, 7.9).x, 100.0);
        assert_eq!(m.pose(0, 8.0).x, 0.0);
        assert_eq!(m.pose(0, 20.0).x, 0.0);
        assert_eq!(m.pose(1, 5.0), Pose::REST);
        let mut m = Modchart::new();
        m.set_key(2, Key::rest(0.0));
        m.set_key(2, Key { angle: 360.0, ..Key::rest(2.0) });
        assert!((m.pose(2, 1.0).angle - 180.0).abs() < 1e-3);
        let json = serde_json::to_string(&m).unwrap();
        assert_eq!(serde_json::from_str::<Modchart>(&json).unwrap(), m);
    }
}
