//! `songs/<id>/song.json` (docs/mixtape-api-spec.md 4.1).
//!
//! One file for the whole song: every variation and difficulty, notes and
//! events in beats (so tempo edits don't move them off the beat), any number
//! of strumlines, and the song's game rules (health, timing windows, score),
//! which the engines disagree on.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{Ordered, Source};
use crate::song::{
    DifficultySet,
    NoteParamData, SongChartData, SongCharacterData, SongEventData, SongMetadata, SongNoteData, SongOffsets, SongPlayData, SongTimeChange,
    SongTimeFormat,
};

pub const FORMAT: &str = "rm-chart";
pub const VERSION: &str = "1.0";

fn format_name() -> String {
    FORMAT.into()
}
fn version() -> String {
    VERSION.into()
}

/// A tempo change at a beat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tempo {
    pub beat: f64,
    pub bpm: f64,
    #[serde(default = "sig", skip_serializing_if = "is_sig")]
    pub sig: [u32; 2],
}

fn sig() -> [u32; 2] {
    [4, 4]
}
fn is_sig(s: &[u32; 2]) -> bool {
    *s == [4, 4]
}

/// Beats ↔ milliseconds through a tempo map (sorted by beat, first at 0).
pub struct TempoMap<'a>(&'a [Tempo]);

impl<'a> TempoMap<'a> {
    pub fn new(t: &'a [Tempo]) -> Self {
        Self(t)
    }

    fn segments(&self) -> impl Iterator<Item = (f64, f64, f64)> + '_ {
        // (start beat, start ms, bpm)
        let mut ms = 0.0;
        let mut prev: Option<&Tempo> = None;
        self.0.iter().map(move |t| {
            if let Some(p) = prev {
                ms += (t.beat - p.beat) * 60_000.0 / p.bpm;
            }
            prev = Some(t);
            (t.beat, ms, t.bpm)
        })
    }

    pub fn ms(&self, beat: f64) -> f64 {
        let mut cur = (0.0, 0.0, self.0.first().map_or(100.0, |t| t.bpm));
        for s in self.segments() {
            if s.0 > beat {
                break;
            }
            cur = s;
        }
        cur.1 + (beat - cur.0) * 60_000.0 / cur.2
    }

    pub fn beat(&self, ms: f64) -> f64 {
        let mut cur = (0.0, 0.0, self.0.first().map_or(100.0, |t| t.bpm));
        for s in self.segments() {
            if s.1 > ms {
                break;
            }
            cur = s;
        }
        cur.0 + (ms - cur.1) * cur.2 / 60_000.0
    }
}

/// Values per rating.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PerRating {
    pub sick: f64,
    pub good: f64,
    pub bad: f64,
    pub shit: f64,
}

impl PerRating {
    pub fn array(&self) -> [f64; 4] {
        [self.sick, self.good, self.bad, self.shit]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Health {
    /// Health at the start (out of 2).
    pub start: f64,
    pub hit: PerRating,
    /// Lost on a missed note.
    pub miss: f64,
    /// Lost on a press with nothing to hit.
    pub press_miss: f64,
    /// Gained per second while holding.
    #[serde(default)]
    pub hold_per_second: f64,
    /// Gained per hold piece (Psych counts every piece of a hold).
    #[serde(default)]
    pub hold_tick: f64,
}

fn solid() -> f64 {
    1.0
}

fn is_solid(v: &f64) -> bool {
    *v == 1.0
}

/// A song's game rules.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    pub health: Health,
    /// Timing windows in ms; none: V-Slice's scoring system decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows_ms: Option<PerRating>,
    /// Score per rating (and `miss`); none: V-Slice's timing-based score.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<Score>,
    /// How solid hold trails are drawn: 1 is fully, 0 invisible.
    #[serde(default = "solid", skip_serializing_if = "is_solid")]
    pub hold_alpha: f64,
    /// Which engine's rules these started from (`rm`, `vslice`, `psych`, `codename`).
    #[serde(default)]
    pub came_from: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Score {
    pub sick: i32,
    pub good: i32,
    pub bad: i32,
    pub shit: i32,
    pub miss: i32,
}

impl Rules {
    /// Each engine's rules.
    pub fn of(source: Source) -> Self {
        let h = crate::constants::HEALTH_MAX;
        match source {
            Source::Psych => Rules {
                health: Health {
                    start: 1.0,
                    hit: PerRating { sick: 0.02, good: 0.02, bad: 0.02, shit: 0.02 },
                    miss: 0.1,
                    press_miss: 0.05,
                    hold_per_second: 0.0,
                    hold_tick: 0.02,
                },
                windows_ms: Some(PerRating { sick: 45.0, good: 90.0, bad: 135.0, shit: 166.67 }),
                score: Some(Score { sick: 350, good: 200, bad: 100, shit: 50, miss: -10 }),
                hold_alpha: 0.6,
                came_from: "psych".into(),
            },
            Source::Codename => Rules {
                health: Health {
                    start: 1.0,
                    hit: PerRating { sick: 0.023, good: 0.015, bad: 0.0, shit: -0.05 },
                    miss: 0.0475,
                    press_miss: 0.04,
                    hold_per_second: 0.0,
                    hold_tick: 0.0,
                },
                windows_ms: Some(PerRating { sick: 37.8, good: 75.6, bad: 113.4, shit: 180.0 }),
                score: Some(Score { sick: 300, good: 200, bad: 100, shit: 50, miss: -10 }),
                hold_alpha: 0.6,
                came_from: "codename".into(),
            },
            Source::Rm | Source::VSlice => Rules {
                health: Health {
                    start: h / 2.0,
                    hit: PerRating {
                        sick: crate::constants::HEALTH_SICK_BONUS,
                        good: crate::constants::HEALTH_GOOD_BONUS,
                        bad: crate::constants::HEALTH_BAD_BONUS,
                        shit: crate::constants::HEALTH_SHIT_BONUS,
                    },
                    miss: -crate::constants::HEALTH_MISS_PENALTY,
                    press_miss: -crate::constants::HEALTH_GHOST_MISS_PENALTY,
                    hold_per_second: crate::constants::HEALTH_HOLD_BONUS_PER_SECOND,
                    hold_tick: 0.0,
                },
                windows_ms: None,
                score: None,
                hold_alpha: 1.0,
                came_from: if source == Source::Rm { "rm" } else { "vslice" }.into(),
            },
        }
    }

    /// The rules as the play session uses them.
    pub fn to_session(&self) -> crate::scoring::SongRules {
        crate::scoring::SongRules {
            start: self.health.start,
            hit: self.health.hit.array(),
            miss: self.health.miss,
            press_miss: self.health.press_miss,
            hold_per_second: self.health.hold_per_second,
            windows: self.windows_ms.map(|w| w.array()),
            score: self.score.map(|s| [s.sick, s.good, s.bad, s.shit, s.miss]),
        }
    }
}

impl Default for Rules {
    fn default() -> Self {
        Self::of(Source::Rm)
    }
}

/// A strumline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    #[serde(default = "four")]
    pub keys: u32,
    /// The slot whose character sings its notes.
    pub actor: String,
    /// `player`, `cpu` or `both`.
    pub side: String,
    /// Shown in game (Codename's `visible`). Girlfriend's line is hidden by
    /// default: she sings its notes, but no arrows appear.
    #[serde(default = "super::yes", skip_serializing_if = "super::is_true")]
    pub visible: bool,
}

fn four() -> u32 {
    4
}

/// Note kinds that make Girlfriend sing (Psych's `GF Sing`, Codename's `GF Sing Note`, RM's `spectator`).
pub fn is_gf_kind(k: &str) -> bool {
    let k = k.trim().to_ascii_lowercase().replace(['_', '-'], " ");
    matches!(k.as_str(), "gf sing" | "gf sing note" | "gf" | "gf note" | "girlfriend sing" | "spectator" | "gf sings")
}

/// Girlfriend's strumline: the CPU plays it, hidden in game.
pub fn spectator_line() -> Line {
    Line { id: "spectator".into(), keys: 4, actor: "spectator".into(), side: "cpu".into(), visible: false }
}

/// A note: `[beat, lane, length?, kind?, params?]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub beat: f64,
    pub lane: u32,
    /// In beats.
    pub length: f64,
    pub kind: Option<String>,
    pub params: Map<String, Value>,
}

impl Serialize for Note {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut a = vec![json!(round(self.beat)), json!(self.lane)];
        if self.length != 0.0 || self.kind.is_some() || !self.params.is_empty() {
            a.push(json!(round(self.length)));
        }
        if self.kind.is_some() || !self.params.is_empty() {
            a.push(json!(self.kind.clone().unwrap_or_default()));
        }
        if !self.params.is_empty() {
            a.push(Value::Object(self.params.clone()));
        }
        a.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Note {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let a: Vec<Value> = Vec::deserialize(d)?;
        let num = |i: usize| a.get(i).and_then(|v| v.as_f64());
        let beat = num(0).ok_or_else(|| serde::de::Error::custom("a note starts with its beat"))?;
        let lane = num(1).ok_or_else(|| serde::de::Error::custom("a note's second value is its lane"))? as u32;
        Ok(Note {
            beat,
            lane,
            length: num(2).unwrap_or(0.0),
            kind: a.get(3).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_owned),
            params: a.get(4).and_then(|v| v.as_object()).cloned().unwrap_or_default(),
        })
    }
}

/// Beats are written to 6 places (ms → beats leaves float noise).
fn round(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// An event: `[beat, kind, params]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub beat: f64,
    pub kind: String,
    pub params: Value,
    /// The difficulties it plays in; empty: all of them.
    pub only: Vec<String>,
}

impl Serialize for Event {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut a = vec![json!(round(self.beat)), json!(self.kind)];
        if !self.params.is_null() || !self.only.is_empty() {
            a.push(self.params.clone());
        }
        if !self.only.is_empty() {
            a.push(json!(self.only));
        }
        a.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Event {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let a: Vec<Value> = Vec::deserialize(d)?;
        Ok(Event {
            beat: a.first().and_then(|v| v.as_f64()).ok_or_else(|| serde::de::Error::custom("an event starts with its beat"))?,
            kind: a.get(1).and_then(|v| v.as_str()).ok_or_else(|| serde::de::Error::custom("an event's second value is its kind"))?.to_owned(),
            params: a.get(2).cloned().unwrap_or(Value::Null),
            only: a.get(3).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Difficulty {
    #[serde(default = "super::one")]
    pub speed: f64,
    /// The difficulty's star rating in Freeplay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rating: Option<i32>,
    /// Notes per line id.
    #[serde(default)]
    pub notes: Ordered<Vec<Note>>,
    /// Player options locked for this difficulty only (see [`Song::player_options`]).
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub player_options: Map<String, Value>,
    /// Its own stage; none: the variation's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Characters it swaps, per slot; the others are the variation's.
    #[serde(default, skip_serializing_if = "Ordered::is_empty")]
    pub actors: Ordered<String>,
    /// Its own note skin; none: the variation's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Audio {
    /// The instrumental's file name in the song folder, without extension.
    #[serde(default = "inst")]
    pub inst: String,
    /// Other instrumentals Freeplay can pick.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alt_insts: Vec<String>,
    /// Voice files per slot (several are mixed).
    #[serde(default, skip_serializing_if = "Ordered::is_empty")]
    pub voices: Ordered<Vec<String>>,
    /// Shift in ms per file name (`inst`, a voice).
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub offsets: Map<String, Value>,
}

fn inst() -> String {
    "Inst".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Variation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    /// Its own tempo map; none: the song's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo: Option<Vec<Tempo>>,
    #[serde(default)]
    pub audio: Audio,
    #[serde(default)]
    pub stage: String,
    /// Character per slot (`player`, `opponent`, `spectator`, ...).
    #[serde(default)]
    pub actors: Ordered<String>,
    /// The note skin.
    #[serde(default)]
    pub skin: String,
    #[serde(default)]
    pub lines: Vec<Line>,
    #[serde(default)]
    pub difficulties: Ordered<Difficulty>,
    #[serde(default)]
    pub events: Vec<Event>,
    /// Its own rules; none: the song's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<Rules>,
    /// Freeplay: the album, preview start/end (ms) and so on.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub freeplay: Map<String, Value>,
    /// Arrow motion, lyrics, dialogue.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub tracks: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Song {
    #[serde(default = "format_name")]
    pub format: String,
    #[serde(default = "version")]
    pub version: String,
    pub title: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub charter: String,
    pub tempo: Vec<Tempo>,
    #[serde(default)]
    pub rules: Rules,
    /// The player's own options this song locks, set before the song and its
    /// scripts load: option id → `true`/`false` (forced on/off) or a value
    /// (`"time_bar": "Song Name"`, `"strumline_background": 40`). Options not listed
    /// stay the player's choice.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub player_options: Map<String, Value>,
    pub variations: Ordered<Variation>,
    /// Note kinds the song declares.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub kinds: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub custom_events: Map<String, Value>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// V-Slice's character slots in its `d` numbering: line 0 is the player's.
const VS_LINES: [(&str, &str); 2] = [("player", "player"), ("opponent", "cpu")];

impl Song {
    /// Read a song file. A variation with `extends` gets every field it
    /// leaves out from the one it names (difficulties are merged by name).
    pub fn parse(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if v.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
            return Err(format!("not a song file (format {})", v.get("format").cloned().unwrap_or(Value::Null)));
        }
        // Typed straight from the text, so every object keeps its order;
        // the Value only says which fields each variation wrote.
        let mut s: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let written = |n: &str| -> Vec<String> {
            v.get("variations").and_then(|x| x.get(n)).and_then(|x| x.as_object()).map(|o| o.keys().cloned().collect()).unwrap_or_default()
        };
        let names: Vec<String> = s.variations.iter().map(|(n, _)| n.to_owned()).collect();
        for _ in 0..names.len() {
            for n in &names {
                let Some(parent) = s.variations.get(n).and_then(|x| x.extends.clone()) else { continue };
                let Some(p) = s.variations.get(&parent).cloned() else {
                    return Err(format!("variation \"{n}\" extends \"{parent}\", which isn't in the file"));
                };
                if p.extends.is_some() {
                    continue; // its parent first
                }
                let has = written(n);
                let has = |k: &str| has.iter().any(|h| h == k);
                let c = s.variations.get_mut(n).unwrap();
                if !has("tempo") {
                    c.tempo = p.tempo;
                }
                if !has("audio") {
                    c.audio = p.audio;
                }
                if !has("stage") {
                    c.stage = p.stage;
                }
                if !has("actors") {
                    c.actors = p.actors;
                }
                if !has("skin") {
                    c.skin = p.skin;
                }
                if !has("lines") {
                    c.lines = p.lines;
                }
                if !has("events") {
                    c.events = p.events;
                }
                if !has("rules") {
                    c.rules = p.rules;
                }
                if !has("freeplay") {
                    c.freeplay = p.freeplay;
                }
                if !has("tracks") {
                    c.tracks = p.tracks;
                }
                for (dk, dv) in p.difficulties.0 {
                    if c.difficulties.get(&dk).is_none() {
                        c.difficulties.insert(dk, dv);
                    }
                }
                c.extends = None;
            }
        }
        if s.tempo.is_empty() {
            return Err("the song has no tempo".into());
        }
        Ok(s)
    }

    pub fn to_pretty(&self) -> String {
        super::pretty(self)
    }

    fn variation_tempo(&self, var: &Variation) -> Vec<Tempo> {
        var.tempo.clone().unwrap_or_else(|| self.tempo.clone())
    }

    /// Import a V-Slice song: its variations' metadata and charts.
    pub fn from_vslice(parts: &[(SongMetadata, SongChartData)], source: Source) -> Result<Self, String> {
        let (meta0, _) = parts.first().ok_or("no variations")?;
        let tempo_of = |m: &SongMetadata| -> Vec<Tempo> {
            let mut out: Vec<Tempo> = Vec::new();
            let mut changes = m.time_changes.clone();
            changes.sort_by(|a, b| a.time_stamp.total_cmp(&b.time_stamp));
            for c in changes {
                let beat = match out.last() {
                    None => 0.0,
                    Some(_) => c.beat_time.unwrap_or_else(|| TempoMap::new(&out).beat(c.time_stamp)),
                };
                out.push(Tempo { beat: round(beat), bpm: c.bpm, sig: [c.time_signature_num, c.time_signature_den] });
            }
            if out.is_empty() {
                out.push(Tempo { beat: 0.0, bpm: 100.0, sig: sig() });
            }
            out
        };
        let song_tempo = tempo_of(meta0);
        let mut variations = Ordered::default();
        for (meta, chart) in parts {
            let tempo = tempo_of(meta);
            let map = TempoMap::new(&tempo);
            let to_beat = |ms: f64| round(map.beat(ms));
            let pd = &meta.play_data;
            let c = &pd.characters;
            let mut actors = Ordered::default();
            actors.insert("player", c.player.clone());
            actors.insert("opponent", c.opponent.clone());
            if !c.girlfriend.is_empty() {
                actors.insert("spectator", c.girlfriend.clone());
            }
            let mut voices = Ordered::default();
            if let Some(v) = &c.player_vocals {
                voices.insert("player", v.clone());
            }
            if let Some(v) = &c.opponent_vocals {
                voices.insert("opponent", v.clone());
            }
            let mut offsets = Map::new();
            if let Some(o) = &meta.offsets {
                if o.instrumental != 0.0 {
                    offsets.insert("inst".into(), json!(o.instrumental));
                }
                for (k, v) in &o.alt_instrumentals {
                    offsets.insert(format!("inst:{k}"), json!(v));
                }
                for (k, v) in &o.vocals {
                    offsets.insert(format!("voices:{k}"), json!(v));
                }
                if !o.alt_vocals.is_empty() {
                    offsets.insert("alt_vocals".into(), serde_json::to_value(&o.alt_vocals).unwrap_or_default());
                }
            }
            let audio = Audio {
                inst: if c.instrumental.is_empty() { "Inst".into() } else { format!("Inst-{}", c.instrumental) },
                alt_insts: c.alt_instrumentals.clone(),
                voices,
                offsets,
            };
            let mut difficulties = Ordered::default();
            let mut diffs = pd.difficulties.clone();
            for d in chart.notes.keys() {
                if !diffs.contains(d) {
                    diffs.push(d.clone());
                }
            }
            for d in diffs {
                let mut notes: Ordered<Vec<Note>> = Ordered::default();
                for (id, _) in VS_LINES {
                    notes.insert(id, Vec::new());
                }
                notes.insert("spectator", Vec::new());
                for n in chart.notes.get(&d).map(Vec::as_slice).unwrap_or(&[]) {
                    let line = n.data.div_euclid(4);
                    let Some((id, _)) = VS_LINES.get(line as usize) else { continue };
                    let beat = to_beat(n.time);
                    let length = if n.length > 0.0 { round(to_beat(n.time + n.length) - beat) } else { 0.0 };
                    let params: Map<String, Value> = n.params.iter().map(|p| (p.name.clone(), p.value.clone())).collect();
                    let mut kind = n.kind().map(str::to_owned);
                    let mut id = *id;
                    if kind.as_deref().is_some_and(is_gf_kind) {
                        if id == "opponent" {
                            // Girlfriend's notes go on her own strumline.
                            id = "spectator";
                            kind = None;
                        } else {
                            // The player still hits these; Girlfriend sings them.
                            kind = Some("spectator".into());
                        }
                    }
                    notes.get_mut(id).expect("line").push(Note { beat, lane: n.data.rem_euclid(4) as u32, length, kind, params });
                }
                let own = pd.sets.get(&d).cloned().unwrap_or_default();
                let speed = chart.scroll_speed.get(&d).copied().unwrap_or_else(|| chart.scroll_speed(&d));
                difficulties.insert(d.clone(), Difficulty {
                    speed,
                    rating: pd.ratings.get(&d).copied(),
                    notes,
                    stage: own.stage,
                    skin: own.note_style,
                    actors: Ordered([("player", own.player), ("opponent", own.opponent), ("spectator", own.girlfriend)].into_iter().filter_map(|(k, v)| Some((k.to_owned(), v?))).collect()),
                    ..Default::default()
                });
            }
            let events = chart.events.iter().map(|e| event_from_vslice(e, &map)).collect();
            let mut freeplay = Map::new();
            if let Some(a) = &pd.album {
                freeplay.insert("album".into(), json!(a));
            }
            freeplay.insert("preview".into(), json!([pd.preview_start, pd.preview_end]));
            if let Some(s) = &pd.sticker_pack {
                freeplay.insert("stickers".into(), json!(s));
            }
            if let Some(s) = &pd.freeplay_player {
                freeplay.insert("player".into(), json!(s));
            }
            if let Some(s) = &pd.discord_rpc_image {
                freeplay.insert("discord_image".into(), json!(s));
            }
            let mut extra = Map::new();
            if meta.looped {
                extra.insert("looped".into(), json!(true));
            }
            if let Some(d) = meta.divisions {
                extra.insert("divisions".into(), json!(d));
            }
            // Opponent on the left, player on the right, like V-Slice's editor.
            let mut lines: Vec<Line> = VS_LINES
                .iter()
                .rev()
                .map(|(id, side)| Line { id: (*id).into(), keys: 4, actor: (*id).into(), side: (*side).into(), visible: true })
                .collect();
            lines.push(spectator_line());
            let name = if meta.variation.is_empty() { "default".to_owned() } else { meta.variation.clone() };
            variations.insert(
                name,
                Variation {
                    extends: None,
                    tempo: (tempo != song_tempo).then_some(tempo),
                    audio,
                    stage: pd.stage.clone(),
                    actors,
                    skin: pd.note_style.clone(),
                    lines,
                    difficulties,
                    events,
                    rules: None,
                    freeplay,
                    tracks: Map::new(),
                    extra,
                },
            );
        }
        Ok(Song {
            format: FORMAT.into(),
            version: VERSION.into(),
            title: meta0.song_name.clone(),
            artist: meta0.artist.clone(),
            charter: meta0.charter.clone().unwrap_or_default(),
            tempo: song_tempo,
            rules: Rules::of(source),
            player_options: Map::new(),
            variations,
            kinds: Map::new(),
            custom_events: Map::new(),
            extra: Map::new(),
        })
    }

    /// The player options a difficulty locks: the song's, then the difficulty's on top.
    pub fn player_options_for(&self, variation: &str, difficulty: &str) -> Map<String, Value> {
        let mut m = self.player_options.clone();
        if let Some(d) = self.variations.get(variation).and_then(|v| v.difficulties.get(difficulty)) {
            m.extend(d.player_options.clone());
        }
        m
    }

    /// The rules a variation plays by.
    pub fn rules_for(&self, variation: &str) -> &Rules {
        self.variations.get(variation).and_then(|v| v.rules.as_ref()).unwrap_or(&self.rules)
    }

    /// One variation as the engine's runtime data, in memory only.
    pub fn to_runtime(&self, variation: &str) -> Option<(SongMetadata, SongChartData)> {
        let var = self.variations.get(variation)?;
        let tempo = self.variation_tempo(var);
        let map = TempoMap::new(&tempo);
        let ms = |b: f64| map.ms(b);
        let time_changes = tempo
            .iter()
            .map(|t| {
                let mut c = SongTimeChange::new(ms(t.beat), t.bpm);
                c.beat_time = Some(t.beat);
                c.time_signature_num = t.sig[0];
                c.time_signature_den = t.sig[1];
                c
            })
            .collect();
        let actor = |k: &str| var.actors.get(k).cloned().unwrap_or_default();
        let a = &var.audio;
        let instrumental = a.inst.strip_prefix("Inst-").map(str::to_owned).unwrap_or_default();
        let num = |k: &str| a.offsets.get(k).and_then(|v| v.as_f64());
        let mut offsets = SongOffsets { instrumental: num("inst").unwrap_or(0.0), ..Default::default() };
        for (k, v) in &a.offsets {
            if let (Some(n), Some(x)) = (k.strip_prefix("inst:"), v.as_f64()) {
                offsets.alt_instrumentals.insert(n.into(), x);
            }
            if let (Some(n), Some(x)) = (k.strip_prefix("voices:"), v.as_f64()) {
                offsets.vocals.insert(n.into(), x);
            }
        }
        if let Some(av) = a.offsets.get("alt_vocals") {
            offsets.alt_vocals = serde_json::from_value(av.clone()).unwrap_or_default();
        }
        let fp = |k: &str| var.freeplay.get(k).and_then(|v| v.as_str()).map(str::to_owned);
        let preview = var.freeplay.get("preview").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let meta = SongMetadata {
            version: crate::song::SONG_METADATA_VERSION.into(),
            song_name: self.title.clone(),
            artist: self.artist.clone(),
            charter: (!self.charter.is_empty()).then(|| self.charter.clone()),
            divisions: var.extra.get("divisions").and_then(|v| v.as_i64()).map(|d| d as i32),
            looped: var.extra.get("looped").and_then(|v| v.as_bool()).unwrap_or(false),
            offsets: Some(offsets),
            play_data: SongPlayData {
                song_variations: if variation == "default" {
                    self.variations.iter().map(|(n, _)| n.to_owned()).filter(|n| n != "default").collect()
                } else {
                    Vec::new()
                },
                difficulties: var.difficulties.iter().map(|(n, _)| n.to_owned()).collect(),
                characters: SongCharacterData {
                    player: actor("player"),
                    girlfriend: actor("spectator"),
                    opponent: actor("opponent"),
                    instrumental,
                    alt_instrumentals: a.alt_insts.clone(),
                    opponent_vocals: a.voices.get("opponent").cloned(),
                    player_vocals: a.voices.get("player").cloned(),
                },
                stage: var.stage.clone(),
                note_style: var.skin.clone(),
                ratings: var.difficulties.iter().map(|(n, d)| (n.to_owned(), d.rating.unwrap_or(0))).collect(),
                album: fp("album"),
                discord_rpc_image: fp("discord_image"),
                sticker_pack: fp("stickers"),
                freeplay_player: fp("player"),
                preview_start: preview.first().and_then(|v| v.as_f64()).unwrap_or(0.0),
                preview_end: preview.get(1).and_then(|v| v.as_f64()).unwrap_or(crate::constants::DEFAULT_PREVIEW_END_TIME),
                sets: var
                    .difficulties
                    .iter()
                    .filter(|(_, d)| d.stage.is_some() || d.skin.is_some() || !d.actors.is_empty())
                    .map(|(n, d)| {
                        let a = |k: &str| d.actors.get(k).cloned();
                        (n.to_owned(), DifficultySet { player: a("player"), girlfriend: a("spectator"), opponent: a("opponent"), stage: d.stage.clone(), note_style: d.skin.clone() })
                    })
                    .collect(),
            },
            generated_by: crate::song::default_generated_by(),
            time_format: SongTimeFormat::default(),
            time_changes,
            variation: variation.to_owned(),
        };
        let mut notes = std::collections::HashMap::new();
        let mut speeds = std::collections::HashMap::new();
        for (d, diff) in var.difficulties.iter() {
            let mut out = Vec::new();
            // The runtime plays the player's and opponent's lines; a hidden
            // CPU line whose singer is Girlfriend plays as GF-sing notes on
            // the opponent's side.
            let runtime_lines = VS_LINES.iter().enumerate().filter_map(|(li, (id, _))| var.lines.iter().find(|l| l.id == *id).map(|l| (li, l, false))).chain(var.lines.iter().filter(|l| l.actor == "spectator" && l.side == "cpu" && !VS_LINES.iter().any(|(id, _)| *id == l.id)).map(|l| (1, l, true)));
            for (li, line, gf) in runtime_lines {
                for n in diff.notes.get(&line.id).map(Vec::as_slice).unwrap_or(&[]) {
                    let t = ms(n.beat);
                    let kind = if gf { Some("GF Sing".to_owned()) } else if n.kind.as_deref() == Some("spectator") { Some("GF Sing".to_owned()) } else { n.kind.clone() };
                    out.push(SongNoteData {
                        time: t,
                        data: (n.lane % 4) as i32 + 4 * li as i32,
                        length: if n.length > 0.0 { ms(n.beat + n.length) - t } else { 0.0 },
                        kind,
                        params: n.params.iter().map(|(k, v)| NoteParamData { name: k.clone(), value: v.clone() }).collect(),
                    });
                }
            }
            out.sort_by(|a, b| a.time.total_cmp(&b.time));
            notes.insert(d.to_owned(), out);
            speeds.insert(d.to_owned(), diff.speed);
        }
        let mut events: Vec<SongEventData> = var.events.iter().map(|e| event_to_vslice(e, &map)).collect();
        events.sort_by(|a, b| a.time.total_cmp(&b.time));
        let chart = SongChartData {
            version: crate::song::SONG_CHART_DATA_VERSION.into(),
            scroll_speed: speeds,
            events,
            notes,
            generated_by: crate::song::default_generated_by(),
            variation: variation.to_owned(),
        };
        Some((meta, chart))
    }
}

const SLOTS: [&str; 3] = ["player", "opponent", "spectator"];

/// V-Slice events with a Mixtape API name get it (durations in steps become beats).
fn event_from_vslice(e: &SongEventData, map: &TempoMap) -> Event {
    let beat = round(map.beat(e.time));
    let m = |k: &str| e.value_as_struct(k);
    let steps_to_beats = |o: &mut Map<String, Value>| {
        if let Some(d) = o.remove("duration").and_then(|v| v.as_f64()) {
            o.insert("beats".into(), json!(d / 4.0));
        }
    };
    let (kind, params) = match e.event_kind.as_str() {
        "FocusCamera" => {
            let mut o = m("char");
            let named = o.remove("camera");
            let target = match o.remove("char").and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))) {
                Some(c) if (0.0..3.0).contains(&c) => json!(SLOTS[c as usize]),
                _ => named.unwrap_or_else(|| json!("point")),
            };
            o.insert("target".into(), target);
            steps_to_beats(&mut o);
            ("cam.focus", Value::Object(o))
        }
        "ZoomCamera" => {
            let mut o = m("zoom");
            steps_to_beats(&mut o);
            ("cam.zoom", Value::Object(o))
        }
        "SetCameraBop" => {
            let mut o = m("rate");
            if let Some(r) = o.remove("rate") {
                o.insert("every".into(), r);
            }
            ("cam.bop", Value::Object(o))
        }
        "PlayAnimation" => {
            let mut o = m("anim");
            if let Some(t) = o.remove("target") {
                let t = match t.as_str() {
                    Some("boyfriend" | "bf" | "player") => json!("player"),
                    Some("dad" | "opponent") => json!("opponent"),
                    Some("girlfriend" | "gf" | "spectator") => json!("spectator"),
                    _ => t,
                };
                o.insert("actor".into(), t);
            }
            ("actor.play", Value::Object(o))
        }
        "ScrollSpeed" => ("scroll.speed", Value::Object(m("scroll"))),
        k => return Event { beat, kind: k.to_owned(), params: e.value.clone(), only: e.only.clone() },
    };
    Event { beat, kind: kind.into(), params, only: e.only.clone() }
}

fn event_to_vslice(e: &Event, map: &TempoMap) -> SongEventData {
    let time = map.ms(e.beat);
    let mut o = e.params.as_object().cloned().unwrap_or_default();
    let beats_to_steps = |o: &mut Map<String, Value>| {
        if let Some(b) = o.remove("beats").and_then(|v| v.as_f64()) {
            o.insert("duration".into(), json!(b * 4.0));
        }
    };
    let kind = match e.kind.as_str() {
        "cam.focus" => {
            let target = o.remove("target").and_then(|v| v.as_str().map(str::to_owned));
            let c = match &target {
                Some(t) => SLOTS.iter().position(|s| *s == t).map_or(-1, |i| i as i64),
                None => -1,
            };
            // A 3D stage's own camera.
            if let Some(n) = target.filter(|t| c < 0 && t != "point") {
                o.insert("camera".into(), json!(n));
            }
            o.insert("char".into(), json!(c));
            beats_to_steps(&mut o);
            "FocusCamera"
        }
        "cam.zoom" => {
            beats_to_steps(&mut o);
            "ZoomCamera"
        }
        "cam.bop" => {
            if let Some(r) = o.remove("every") {
                o.insert("rate".into(), r);
            }
            "SetCameraBop"
        }
        "actor.play" => {
            if let Some(t) = o.remove("actor") {
                let t = match t.as_str() {
                    Some("player") => json!("boyfriend"),
                    Some("opponent") => json!("dad"),
                    Some("spectator") => json!("girlfriend"),
                    _ => t,
                };
                o.insert("target".into(), t);
            }
            "PlayAnimation"
        }
        "scroll.speed" => "ScrollSpeed",
        k => return SongEventData { time, event_kind: k.to_owned(), value: e.params.clone(), only: e.only.clone() },
    };
    SongEventData { time, event_kind: kind.into(), value: Value::Object(o), only: e.only.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_difficulty_can_have_its_own_cast_and_events() {
        let text = r#"{ "format": "rm-chart", "title": "T", "tempo": [{ "beat": 0, "bpm": 60 }], "variations": { "default": {
            "stage": "a", "skin": "funkin", "actors": { "player": "bf", "opponent": "dad", "spectator": "gf" }, "lines": [],
            "difficulties": { "easy": { "notes": {} }, "hard": { "notes": {}, "stage": "b", "skin": "pixel", "actors": { "opponent": "pico" } } },
            "events": [[1, "X", { "v": 1 }], [2, "Y", null, ["hard"]]] } } }"#;
        let song = Song::parse(text).unwrap();
        let again = Song::parse(&song.to_pretty()).unwrap();
        assert_eq!(again.variations, song.variations);
        let (metadata, chart) = song.to_runtime("default").unwrap();
        let back = Song::from_vslice(&[(metadata.clone(), chart.clone())], Source::VSlice).unwrap();
        assert_eq!(back.variations.get("default").unwrap().difficulties, { let mut d = song.variations.get("default").unwrap().difficulties.clone(); d.0.iter_mut().for_each(|x| { x.1.rating = Some(0); x.1.notes = back.variations.get("default").unwrap().difficulties.get(&x.0).unwrap().notes.clone(); }); d });
        let v = crate::song::SongVariation { metadata, chart };
        let (easy, hard) = (v.for_difficulty("easy"), v.for_difficulty("hard"));
        let set = |v: &crate::song::SongVariation| { let p = &v.metadata.play_data; [p.stage.clone(), p.note_style.clone(), p.characters.player.clone(), p.characters.opponent.clone()] };
        assert_eq!(set(&easy), ["a", "funkin", "bf", "dad"]);
        assert_eq!(set(&hard), ["b", "pixel", "bf", "pico"]);
        assert_eq!((easy.chart.events.len(), hard.chart.events.len()), (1, 2));
    }

    fn vslice() -> (SongMetadata, SongChartData) {
        let meta: SongMetadata = serde_json::from_str(
            r#"{ "version": "2.2.4", "songName": "Test", "artist": "Someone",
                 "playData": { "difficulties": ["easy", "hard"], "characters": { "player": "bf", "girlfriend": "gf", "opponent": "dad" },
                               "stage": "mainStage", "noteStyle": "funkin", "ratings": { "easy": 1, "hard": 3 } },
                 "timeChanges": [ { "t": 0, "bpm": 120 }, { "t": 2000, "bpm": 60 } ] }"#,
        )
        .unwrap();
        let chart: SongChartData = serde_json::from_str(
            r#"{ "version": "2.0.0", "scrollSpeed": { "easy": 1.2, "hard": 2.0 },
                 "events": [ { "t": 0, "e": "FocusCamera", "v": { "char": 1 } }, { "t": 2500, "e": "ZoomCamera", "v": { "zoom": 1.2, "duration": 8, "ease": "linear" } },
                             { "t": 3000, "e": "MyEvent", "v": { "a": 1 } } ],
                 "notes": { "easy": [ { "t": 500, "d": 0 } ],
                            "hard": [ { "t": 500, "d": 1, "l": 500 }, { "t": 3000, "d": 6, "k": "alt" } ] } }"#,
        )
        .unwrap();
        (meta, chart)
    }

    #[test]
    fn tempo_map_converts() {
        let t = vec![Tempo { beat: 0.0, bpm: 120.0, sig: sig() }, Tempo { beat: 4.0, bpm: 60.0, sig: sig() }];
        let m = TempoMap::new(&t);
        assert_eq!(m.ms(4.0), 2000.0);
        assert_eq!(m.ms(5.0), 3000.0);
        assert_eq!(m.beat(3000.0), 5.0);
        assert_eq!(m.beat(500.0), 1.0);
    }

    #[test]
    fn vslice_round_trips() {
        let (meta, chart) = vslice();
        let s = Song::from_vslice(&[(meta.clone(), chart.clone())], Source::VSlice).unwrap();
        let hard = s.variations.get("default").unwrap().difficulties.get("hard").unwrap();
        let opp = hard.notes.get("opponent").unwrap();
        assert_eq!((opp[0].beat, opp[0].lane, opp[0].kind.as_deref()), (5.0, 2, Some("alt")));
        assert_eq!(hard.notes.get("player").unwrap()[0].length, 1.0);
        let ev = &s.variations.get("default").unwrap().events;
        assert_eq!(ev[0].kind, "cam.focus");
        assert_eq!(ev[0].params["target"], json!("opponent"));
        assert_eq!(ev[1].params["beats"], json!(2.0));
        assert_eq!(ev[2].kind, "MyEvent");
        let back = Song::parse(&s.to_pretty()).unwrap();
        assert_eq!(back, s);
        let (m2, c2) = back.to_runtime("default").unwrap();
        assert_eq!(m2.play_data.characters, meta.play_data.characters);
        assert_eq!(m2.play_data.difficulties, ["easy", "hard"]);
        assert_eq!(m2.time_changes.len(), 2);
        assert_eq!(m2.time_changes[1].time_stamp, 2000.0);
        let n = c2.notes("hard").unwrap();
        assert_eq!((n[0].time, n[0].data, n[0].length), (500.0, 1, 500.0));
        assert_eq!((n[1].time, n[1].data), (3000.0, 6));
        assert_eq!(c2.events[0].event_kind, "FocusCamera");
        assert_eq!(c2.events[0].value["char"], json!(1));
        assert_eq!(c2.events[1].value["duration"], json!(8.0));
        assert_eq!(c2.scroll_speed("easy"), 1.2);
    }

    #[test]
    fn gf_notes_get_her_own_line() {
        let (meta, mut chart) = vslice();
        let notes = chart.notes.get_mut("hard").unwrap();
        notes.push(crate::song::SongNoteData { time: 4000.0, data: 5, length: 0.0, kind: Some("GF Sing".into()), params: vec![] });
        notes.push(crate::song::SongNoteData { time: 4500.0, data: 2, length: 0.0, kind: Some("GF Sing".into()), params: vec![] });
        let s = Song::from_vslice(&[(meta, chart)], Source::Psych).unwrap();
        let v = s.variations.get("default").unwrap();
        let gf = v.lines.iter().find(|l| l.id == "spectator").unwrap();
        assert!(!gf.visible && gf.side == "cpu");
        let hard = v.difficulties.get("hard").unwrap();
        let line = hard.notes.get("spectator").unwrap();
        assert_eq!((line.len(), line[0].lane, line[0].kind.as_deref()), (1, 1, None));
        // A player-side GF note stays for the player to hit.
        assert!(hard.notes.get("player").unwrap().iter().any(|n| n.kind.as_deref() == Some("spectator")));
        let back = Song::parse(&s.to_pretty()).unwrap();
        assert_eq!(back, s);
        let (_, c) = back.to_runtime("default").unwrap();
        let n = c.notes("hard").unwrap();
        assert!(n.iter().any(|n| n.time == 4000.0 && n.data == 5 && n.kind.as_deref() == Some("GF Sing")));
        assert!(n.iter().any(|n| n.time == 4500.0 && n.data == 2 && n.kind.as_deref() == Some("GF Sing")));
    }

    #[test]
    fn variations_extend() {
        let (meta, chart) = vslice();
        let s = Song::from_vslice(&[(meta, chart)], Source::Psych).unwrap();
        assert_eq!(s.rules.came_from, "psych");
        let mut v: Value = serde_json::from_str(&s.to_pretty()).unwrap();
        v["variations"]["erect"] = json!({ "extends": "default", "stage": "mainStageErect", "difficulties": { "erect": { "speed": 2.5, "notes": {} } } });
        let s2 = Song::parse(&v.to_string()).unwrap();
        let e = s2.variations.get("erect").unwrap();
        assert_eq!(e.stage, "mainStageErect");
        assert_eq!(e.actors.get("player").map(String::as_str), Some("bf"));
        assert_eq!(e.difficulties.len(), 3);
        let (m, _) = s2.to_runtime("default").unwrap();
        assert_eq!(m.play_data.song_variations, ["erect"]);
    }
}

/// `RM_SONG_ROOT=<assets folder> RM_SONG_ID=<id> RM_IMPORT_OUT=<song.json>
/// cargo test -p funkin-core import_song -- --ignored`: import one V-Slice song
/// (a developer tool for trying the format).
#[cfg(test)]
#[test]
#[ignore]
fn import_song() {
    let root = std::env::var("RM_SONG_ROOT").expect("RM_SONG_ROOT");
    let id = std::env::var("RM_SONG_ID").expect("RM_SONG_ID");
    let out = std::env::var("RM_IMPORT_OUT").expect("RM_IMPORT_OUT");
    let reg = crate::song::SongRegistry::new(root);
    let song = reg.load_song(&id).unwrap();
    let mut parts: Vec<_> = song.variations.values().map(|v| (v.metadata.clone(), v.chart.clone())).collect();
    parts.sort_by_key(|(m, _)| m.variation != "default");
    let s = Song::from_vslice(&parts, Source::VSlice).unwrap();
    std::fs::write(out, s.to_pretty()).unwrap();
}
