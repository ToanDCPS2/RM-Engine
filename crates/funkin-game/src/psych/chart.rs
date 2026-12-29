//! Psych Engine charts (`data/<song>/<song>[-<difficulty>].json`, plus an
//! optional `events.json`) into V-Slice song metadata and chart data.
//!
//! Both chart layouts are read: the old one (`{"song": {...}}`, lanes 0-3
//! belong to whoever the section is on, `mustHitSection`) and Psych 1.0's
//! (`"format": "psych_v1..."` at the top level, lanes 0-3 always the player).

use std::collections::HashMap;

use funkin_core::rmformat::song::is_gf_kind;
use funkin_core::song::{DifficultySet, NoteParamData, SongChartData, SongEventData, SongMetadata, SongNoteData, SongTimeChange};
use serde_json::{json, Value};

/// Haxe's `Std.parseFloat`: the number the text starts with ("670s" is 670).
pub(crate) fn float_of(s: &str) -> Option<f64> {
    let s = s.trim();
    let sign = s.starts_with(['-', '+']) as usize;
    let digits = |from: usize| s[from..].bytes().take_while(u8::is_ascii_digit).count();
    let mut end = sign + digits(sign);
    let mut any = end > sign;
    if s[end..].starts_with('.') {
        let n = digits(end + 1);
        any |= n > 0;
        end += 1 + n;
    }
    if !any {
        return None;
    }
    if s[end..].starts_with(['e', 'E']) {
        let from = end + 1 + s[end + 1..].starts_with(['-', '+']) as usize;
        let n = digits(from);
        if n > 0 {
            end = from + n;
        }
    }
    s[..end].parse().ok()
}

/// A number that Psych may have written as a string.
pub(crate) fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

pub(crate) fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// One `notes` section (`SwagSection`).
#[derive(Debug, Clone)]
struct Section {
    beats: f64,
    must_hit: bool,
    gf: bool,
    alt: bool,
    /// `changeBPM` with its `bpm`.
    bpm: Option<f64>,
    notes: Vec<Value>,
}

/// A parsed Psych chart (`SwagSong`).
#[derive(Debug, Clone)]
pub struct PsychChart {
    pub name: String,
    pub player1: Option<String>,
    pub player2: Option<String>,
    pub gf: Option<String>,
    pub stage: Option<String>,
    pub bpm: f64,
    pub speed: f64,
    pub needs_voices: bool,
    pub artist: Option<String>,
    pub charter: Option<String>,
    /// Psych 1.0 lanes: 0-3 the player, 4-7 the opponent, whatever the section.
    absolute_lanes: bool,
    /// `threeLanes`: 0-3 the opponent, 4-7 Girlfriend's spot, 8-11 the player,
    /// whatever the section.
    three_lanes: bool,
    sections: Vec<Section>,
    /// (time, name, value 1, value 2).
    pub events: Vec<(f64, String, String, String)>,
    /// `arrowSkin`: a custom note sheet under `images/`.
    pub arrow_skin: Option<String>,
    /// `splashSkin`: the song's own note splashes, under `images/`.
    pub splash_skin: Option<String>,
    /// `disableNoteRGB`, when the chart has it (Psych 0.7 and later).
    pub disable_rgb: Option<bool>,
    /// `gameOverChar`, `gameOverSound`, `gameOverLoop`, `gameOverEnd`.
    pub game_over: [Option<String>; 4],
}

/// (time, name, value 1, value 2).
pub type PsychEvent = (f64, String, String, String);

/// Read a chart file (or `events.json`, which has only events).
pub fn parse(input: &str) -> Result<PsychChart, String> {
    let input = input.trim_start_matches('\u{feff}');
    let root: Value = super::parse_json(input)?;
    let s = match root.get("song") {
        Some(inner @ Value::Object(_)) => inner,
        _ => &root,
    };
    let opt = |k: &str| s.get(k).map(text).map(|t| t.trim().to_owned()).filter(|t| !t.is_empty() && t != "null");
    let absolute_lanes = s.get("format").and_then(Value::as_str).is_some_and(|f| f.starts_with("psych_v1"));
    let mut sections = vec![];
    for sec in s.get("notes").and_then(Value::as_array).into_iter().flatten() {
        let beats = sec.get("sectionBeats").and_then(num).or_else(|| sec.get("lengthInSteps").and_then(num).map(|st| st / 4.0)).filter(|b| *b > 0.0).unwrap_or(4.0);
        let flag = |k: &str| sec.get(k).and_then(Value::as_bool).unwrap_or(false);
        let bpm = if flag("changeBPM") { sec.get("bpm").and_then(num).filter(|b| *b > 0.0) } else { None };
        let notes = sec.get("sectionNotes").and_then(Value::as_array).cloned().unwrap_or_default();
        sections.push(Section { beats, must_hit: flag("mustHitSection"), gf: flag("gfSection"), alt: flag("altAnim"), bpm, notes });
    }
    let mut events = vec![];
    for e in s.get("events").and_then(Value::as_array).into_iter().flatten() {
        let Some(t) = e.get(0).and_then(num) else { continue };
        for sub in e.get(1).and_then(Value::as_array).into_iter().flatten() {
            let get = |i: usize| sub.get(i).map(text).unwrap_or_default();
            events.push((t, get(0), get(1), get(2)));
        }
    }
    // Old charts keep events as notes on lane -1: [time, -1, name, v1, v2].
    for sec in &sections {
        for n in &sec.notes {
            if n.get(1).and_then(num).is_some_and(|d| d < 0.0) {
                let get = |i: usize| n.get(i).map(text).unwrap_or_default();
                events.push((n.get(0).and_then(num).unwrap_or(0.0), get(2), get(3), get(4)));
            }
        }
    }
    Ok(PsychChart {
        name: opt("song").unwrap_or_default(),
        player1: opt("player1"),
        player2: opt("player2"),
        gf: opt("gfVersion").or_else(|| opt("player3")),
        stage: opt("stage"),
        bpm: s.get("bpm").and_then(num).filter(|b| *b > 0.0).unwrap_or(100.0),
        speed: s.get("speed").and_then(num).filter(|v| *v > 0.0).unwrap_or(1.0),
        needs_voices: s.get("needsVoices").and_then(Value::as_bool).unwrap_or(true),
        artist: opt("artist").filter(|a| a != "Unknown"),
        charter: opt("charter").filter(|a| a != "Unknown"),
        absolute_lanes,
        three_lanes: s.get("threeLanes").and_then(Value::as_bool).unwrap_or(false) && sections.iter().flat_map(|s: &Section| &s.notes).any(|n| n.get(1).and_then(num).is_some_and(|d| d >= 8.0)),
        sections,
        events,
        arrow_skin: opt("arrowSkin"),
        splash_skin: opt("splashSkin"),
        disable_rgb: s.get("disableNoteRGB").and_then(Value::as_bool),
        game_over: ["gameOverChar", "gameOverSound", "gameOverLoop", "gameOverEnd"].map(opt),
    })
}

impl PsychChart {
    /// Each section's start time (`Conductor.mapBPMChanges`) and the BPM in it.
    fn section_times(&self) -> Vec<(f64, f64)> {
        let mut out = Vec::with_capacity(self.sections.len());
        let (mut t, mut bpm) = (0.0, self.bpm);
        for s in &self.sections {
            if let Some(b) = s.bpm {
                bpm = b;
            }
            out.push((t, bpm));
            t += s.beats * 60_000.0 / bpm;
        }
        out
    }

    /// `rebuildTimeChanges`: the song BPM, then each section's `changeBPM`.
    pub fn time_changes(&self) -> Vec<SongTimeChange> {
        let mut out = vec![SongTimeChange::new(0.0, self.bpm)];
        for ((t, bpm), s) in self.section_times().into_iter().zip(&self.sections) {
            if s.bpm.is_some() && out.last().is_some_and(|l| l.bpm != bpm) {
                if t <= 0.0 {
                    out[0].bpm = bpm;
                } else {
                    out.push(SongTimeChange::new(t, bpm));
                }
            }
        }
        out
    }

    /// The named note types the chart uses.
    pub fn note_types(&self) -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        for s in &self.sections {
            for n in &s.notes {
                if let Some(Value::String(t)) = n.get(3) {
                    if !t.trim().is_empty() {
                        out.insert(t.trim().to_owned());
                    }
                }
            }
        }
        out
    }

    /// The playable notes, in V-Slice lanes (0-3 player, 4-7 opponent).
    /// `stats` counts what was dropped or changed, by note type.
    pub fn notes(&self, stats: &mut HashMap<String, usize>) -> Vec<SongNoteData> {
        let mut out: Vec<SongNoteData> = vec![];
        // Each note's type as the chart has it, next to `out`.
        let mut types: Vec<String> = vec![];
        for s in &self.sections {
            for (i, n) in s.notes.iter().enumerate() {
                let (Some(time), Some(data)) = (n.get(0).and_then(num), n.get(1).and_then(num)) else { continue };
                if data < 0.0 {
                    continue;
                }
                let third = self.three_lanes && (4..8).contains(&(data as i32));
                let mut d = data as i32 % 8;
                if self.three_lanes {
                    d = data as i32 % 4 + if data < 8.0 { 4 } else { 0 };
                } else if !self.absolute_lanes && !s.must_hit {
                    d = (d + 4) % 8;
                }
                let length = n.get(2).and_then(num).unwrap_or(0.0).max(0.0);
                // Note type: a name (Psych 0.5+), or old charts' `true` for an alt animation.
                let ty = match n.get(3) {
                    Some(Value::String(t)) => t.trim().to_owned(),
                    Some(Value::Bool(true)) => "Alt Animation".to_owned(),
                    _ => String::new(),
                };
                let ty = if third { "GF Sing".to_owned() } else { ty };
                let opponent = d >= 4;
                // A girlfriend section's own notes are hers to sing.
                let gf = s.gf && opponent != s.must_hit;
                let mut params = vec![];
                if gf && !ty.is_empty() && !is_gf_kind(&ty) {
                    params.push(NoteParamData { name: "gf".into(), value: json!(true) });
                }
                if self.three_lanes {
                    params.push(NoteParamData { name: "column".into(), value: json!(data as i32) });
                }
                let kind = match ty.as_str() {
                    "" if gf => Some("GF Sing".to_owned()),
                    // The engine has these.
                    "GF Sing" | "No Animation" | "Hey!" => Some(ty.clone()),
                    "" if s.alt && opponent => Some("alt".to_owned()),
                    "" => None,
                    // A note to avoid: the engine plays this kind as one (`play::HURT_NOTE`).
                    "Hurt Note" => Some(ty.clone()),
                    "Alt Animation" => Some("alt".to_owned()),
                    other => {
                        *stats.entry(other.to_owned()).or_default() += 1;
                        Some(other.to_owned())
                    }
                };
                // Psych drops a note that a later one repeats (same time, lane and
                // type), unless the later one is the first of its section.
                if i != 0 {
                    while let Some(j) = (0..out.len()).rev().find(|&j| out[j].data == d && (out[j].time - time).abs() < 1e-7 && types[j] == ty) {
                        out.remove(j);
                        types.remove(j);
                    }
                }
                out.push(SongNoteData { time, data: d, length, kind, params });
                types.push(ty);
            }
        }
        // Psych puts each note it spawns at the front of its list, so a chord is played
        // from the chart's last note to its first (whose pose is the one that stays).
        out.reverse();
        out.sort_by(|a, b| a.time.total_cmp(&b.time));
        out
    }

    /// `moveCameraSection` at each section start, as FocusCamera events
    /// (0 the player, 1 the opponent, 2 the girlfriend) when the target
    /// changes, with Camera Follow Pos (`follow`, see [`follow_points`]):
    /// a fixed point holds the camera until it's released, and the next
    /// section start moves it again.
    /// `every`: at every section start, for a mod whose scripts move the camera too.
    pub fn camera_events(&self, follow: &[(f64, Option<[f64; 2]>)], every: bool) -> Vec<SongEventData> {
        let mut out = vec![];
        let mut last = None;
        let mut locked = false;
        let mut follow = follow.iter().peekable();
        let apply = |f: &(f64, Option<[f64; 2]>), locked: &mut bool, last: &mut Option<(i64, bool)>, out: &mut Vec<SongEventData>| match f.1 {
            Some([x, y]) => {
                *locked = true;
                out.push(SongEventData { time: f.0, event_kind: "FocusCamera".into(), value: json!({ "char": -1, "x": x, "y": y }), only: vec![] });
            }
            None => {
                if *locked {
                    *locked = false;
                    *last = None;
                }
            }
        };
        for ((t, _), s) in self.section_times().into_iter().zip(&self.sections) {
            while let Some(f) = follow.next_if(|f| f.0 <= t) {
                apply(f, &mut locked, &mut last, &mut out);
            }
            let target = if s.gf { 2 } else if s.must_hit { 0 } else { 1 };
            // A girlfriend section is on the player's side or the opponent's too.
            let value = if s.gf && s.must_hit { json!({ "char": 2, "turn": "player" }) } else { json!({ "char": target }) };
            let target = (target, s.must_hit);
            if !locked && (every || last != Some(target)) {
                last = Some(target);
                out.push(SongEventData { time: t, event_kind: "FocusCamera".into(), value, only: vec![] });
            }
        }
        for f in follow {
            apply(f, &mut locked, &mut last, &mut out);
        }
        out
    }
}

/// The step length (ms) at `time`.
fn step_ms(tcs: &[SongTimeChange], time: f64) -> f64 {
    let bpm = tcs.iter().rev().find(|t| t.time_stamp <= time).or(tcs.first()).map(|t| t.bpm).unwrap_or(100.0);
    15_000.0 / bpm
}

/// Camera Follow Pos events: a point, or `None` to let sections move the camera again.
pub fn follow_points(events: &[(f64, String, String, String)]) -> Vec<(f64, Option<[f64; 2]>)> {
    let mut out: Vec<_> = events
        .iter()
        .filter(|e| e.1 == "Camera Follow Pos")
        .map(|(t, _, v1, v2)| {
            let (x, y) = (float_of(v1), float_of(v2));
            (*t, (x.is_some() || y.is_some()).then(|| [x.unwrap_or(0.0), y.unwrap_or(0.0)]))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Psych's Change Character target: 0 the player, 1 the opponent, 2 the girlfriend.
pub fn change_character_slot(v1: &str) -> usize {
    match v1.trim().to_lowercase().as_str() {
        "gf" | "girlfriend" => 2,
        "dad" | "opponent" => 1,
        other => match other.parse::<i64>() {
            Ok(1) => 1,
            Ok(2) => 2,
            _ => 0,
        },
    }
}

/// `Alt Idle Animation`'s `value1`: the opponent unless it names bf / gf
/// (or is 1 / 2), as in Psych's `triggerEvent`.
pub fn alt_idle_slot(v1: &str) -> usize {
    match v1.trim().to_lowercase().as_str() {
        "gf" | "girlfriend" => 2,
        "boyfriend" | "bf" => 0,
        other => match other.parse::<i64>() {
            Ok(1) => 0,
            Ok(2) => 2,
            _ => 1,
        },
    }
}

/// A V-Slice event as the scripts that copy them write it, for the engine's own
/// (see [`super::hscript::copied_events`]): values in order, split by commas.
/// `None`: no values, which goes back to Psych's own behaviour.
pub fn copied_event(name: &str, v1: &str, v2: &str) -> Option<Value> {
    if v1.trim().is_empty() && v2.trim().is_empty() {
        return None;
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (v1.split(',').map(str::trim).collect(), v2.split(',').map(str::trim).collect());
    let text = |v: &[&str], i: usize| v.get(i).copied().filter(|s| !s.is_empty()).map(str::to_owned);
    let num = |v: &[&str], i: usize, d: f64| v.get(i).and_then(|s| float_of(s)).filter(|x| x.is_finite()).unwrap_or(d);
    let ease = |v: &[&str], i: usize, d: &str| {
        let e = text(v, i).unwrap_or_else(|| d.to_owned());
        if e.eq_ignore_ascii_case("classic") || e.eq_ignore_ascii_case("instant") { e.to_uppercase() } else { e }
    };
    Some(match name {
        "FocusCamera" => {
            let who = match text(&b, 0).unwrap_or_default().to_lowercase().as_str() {
                "gf" | "girlfriend" | "2" => 2,
                "dad" | "opponent" | "1" => 1,
                "bf" | "boyfriend" | "0" => 0,
                _ => -1,
            };
            json!({ "char": who, "x": num(&a, 0, 0.0), "y": num(&a, 1, 0.0), "duration": num(&b, 1, 4.0), "ease": ease(&b, 2, "CLASSIC") })
        }
        "ZoomCamera" => json!({ "zoom": num(&a, 0, 1.0), "duration": num(&b, 0, 4.0), "ease": ease(&b, 1, "linear"), "mode": text(&b, 2).unwrap_or_else(|| "direct".into()) }),
        "SetCameraBop" => json!({ "rate": num(&a, 0, 4.0), "intensity": num(&b, 0, 1.0) }),
        "ScrollSpeed" => json!({ "scroll": num(&a, 0, 1.0), "duration": num(&b, 0, 4.0), "ease": ease(&b, 1, "linear"), "absolute": text(&b, 2).is_some_and(|s| s == "true") }),
        "SetHealthIcon" => {
            let who = if matches!(text(&a, 0).unwrap_or_default().to_lowercase().as_str(), "dad" | "opponent" | "1") { 1 } else { 0 };
            let yes = |i: usize| text(&b, i).is_some_and(|s| s == "true");
            json!({ "char": who, "id": text(&a, 1)?, "isPixel": yes(0), "flipX": yes(1), "offsetX": num(&b, 2, 0.0), "offsetY": num(&b, 3, 0.0), "scale": num(&b, 4, 1.0) })
        }
        _ => return None,
    })
}

/// Psych events that V-Slice has a built-in event for, and Change
/// Character (as `ChangeCharacter`, which this game adds; `resolve` maps a
/// Psych character id for a slot to ours). The rest are counted in
/// `skipped` (they need scripts). Camera Follow Pos is in [`PsychChart::camera_events`].
pub fn convert_events(
    events: &[(f64, String, String, String)],
    tcs: &[SongTimeChange],
    skipped: &mut HashMap<String, usize>,
    gf_opponent: bool,
    resolve: &mut dyn FnMut(&str, usize) -> String,
) -> Vec<SongEventData> {
    let mut out = vec![];
    let play = |t: f64, target: &str, anim: &str| SongEventData { time: t, event_kind: "PlayAnimation".into(), value: json!({ "target": target, "anim": anim, "force": true }), only: vec![] };
    for (t, name, v1, v2) in events {
        let (t, v1l, v2l) = (*t, v1.trim().to_lowercase(), v2.trim().to_lowercase());
        match name.as_str() {
            "Hey!" => {
                // `value1`: bf / gf, or both.
                let who = match v1l.as_str() {
                    "bf" | "boyfriend" | "0" => 0,
                    "gf" | "girlfriend" | "1" => 1,
                    _ => 2,
                };
                if who != 1 {
                    out.push(play(t, "bf", "hey"));
                }
                if who != 0 {
                    // (An opponent girlfriend cheers instead of the hidden one.)
                    out.push(play(t, if gf_opponent { "dad" } else { "gf" }, "cheer"));
                }
            }
            "Play Animation" => {
                let target = match v2l.as_str() {
                    "bf" | "boyfriend" | "1" => "bf",
                    "gf" | "girlfriend" | "2" => "gf",
                    _ => "dad",
                };
                out.push(play(t, target, v1.trim()));
            }
            "Change Scroll Speed" => {
                // An empty duration changes it at once.
                let mult = float_of(v1).unwrap_or(1.0);
                let secs = float_of(v2).unwrap_or(0.0);
                let value = if secs <= 0.0 {
                    json!({ "scroll": mult, "ease": "INSTANT" })
                } else {
                    json!({ "scroll": mult, "duration": secs * 1000.0 / step_ms(tcs, t), "ease": "linear" })
                };
                out.push(SongEventData { time: t, event_kind: "ScrollSpeed".into(), value, only: vec![] });
            }
            "Set GF Speed" => {
                let speed = float_of(v1).unwrap_or(1.0).max(1.0);
                out.push(SongEventData { time: t, event_kind: "SetTargetBopSpeed".into(), value: json!({ "target": "gf", "rate": speed }), only: vec![] });
            }
            "Change Character" => {
                let slot = change_character_slot(v1);
                let id = resolve(v2.trim(), slot);
                if !id.is_empty() {
                    out.push(SongEventData { time: t, event_kind: "ChangeCharacter".into(), value: json!({ "char": slot, "id": id }), only: vec![] });
                }
            }
            "Alt Idle Animation" => {
                out.push(SongEventData { time: t, event_kind: "AltIdleAnimation".into(), value: json!({ "char": alt_idle_slot(v1), "suffix": v2.trim() }), only: vec![] });
            }
            "Add Camera Zoom" => {
                let num = |v: &str, d: f64| float_of(v).filter(|x| !x.is_nan()).unwrap_or(d);
                out.push(SongEventData { time: t, event_kind: "AddCameraZoom".into(), value: json!({ "game": num(v1, 0.015), "hud": num(v2, 0.03) }), only: vec![] });
            }
            "Screen Shake" => {
                // "duration, intensity" for the game camera (value 1) and the HUD (value 2).
                let pair = |v: &str| {
                    let mut p = v.split(',').map(|x| float_of(x).filter(|x| !x.is_nan()).unwrap_or(0.0));
                    json!([p.next().unwrap_or(0.0), p.next().unwrap_or(0.0)])
                };
                out.push(SongEventData { time: t, event_kind: "ScreenShake".into(), value: json!({ "game": pair(v1), "hud": pair(v2) }), only: vec![] });
            }
            "Set Property" => {
                let v = v2.trim();
                let value = match (v, v.parse::<f64>()) {
                    ("true", _) => json!(true),
                    ("false", _) => json!(false),
                    (_, Ok(n)) if n.is_finite() => json!(n),
                    _ => json!(v),
                };
                out.push(SongEventData { time: t, event_kind: "prop.set".into(), value: json!({ "path": lua2tape::property_path(v1.trim()), "value": value }), only: vec![] });
            }
            // Moves the camera (see `camera_events`); scripts still hear of it.
            "Camera Follow Pos" => {}
            // Nothing by itself, but scripts can look for its values.
            "" => {}
            other => *skipped.entry(other.to_owned()).or_default() += 1,
        }
    }
    out
}

/// Fill in metadata from the reference chart.
pub fn metadata(id: &str, reference: &PsychChart, display_name: Option<&str>, mod_title: &str) -> SongMetadata {
    let mut m = funkin_core::editor::new_metadata("default");
    m.song_name = display_name.map(str::to_owned).or_else(|| (!reference.name.is_empty()).then(|| reference.name.clone())).unwrap_or_else(|| id.to_owned());
    m.artist = reference.artist.clone().unwrap_or_else(|| mod_title.to_owned());
    m.charter = reference.charter.clone();
    m.time_changes = reference.time_changes();
    m.generated_by = "RM Engine Psych Engine converter".into();
    m
}

/// Is this song a Pico mix? Psych has one Freeplay list for everyone, so a mod
/// only says so by the song's name ("Sky (Pico Mix)", `dadbattle-pico`) or by
/// having you play as V-Slice's playable Pico.
fn is_pico_mix(id: &str, name: &str, player: &str) -> bool {
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let player = player.to_lowercase();
    player.starts_with("pico-playable")
        || [id, name].into_iter().map(words).any(|w| {
            w.iter().any(|w| w == "picomix" || w == "picoremix")
                || w.windows(2).any(|p| p[0] == "pico" && (p[1] == "mix" || p[1] == "remix"))
                // Only "... Pico" could also be a song about him: he has to be played.
                || (w.len() > 1 && w.last().is_some_and(|l| l == "pico") && player.contains("pico"))
        })
}

/// The chart file of all difficulties.
pub fn chart(notes: HashMap<String, Vec<SongNoteData>>, speeds: HashMap<String, f64>, mut events: Vec<SongEventData>) -> SongChartData {
    events.sort_by(|a, b| a.time.total_cmp(&b.time));
    SongChartData {
        version: funkin_core::song::SONG_CHART_DATA_VERSION.to_owned(),
        scroll_speed: speeds,
        events,
        notes,
        generated_by: "RM Engine Psych Engine converter".into(),
        variation: "default".into(),
    }
}

/// Does this JSON file hold a Psych chart (not dialogue or events alone)?
pub fn looks_like_chart(path: &std::path::Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else { return false };
    let Ok(v) = super::parse_json(&text) else { return false };
    let s = match v.get("song") {
        Some(inner @ Value::Object(_)) => inner,
        _ => &v,
    };
    s.get("notes").is_some_and(Value::is_array) && s.get("bpm").is_some()
}

/// One song folder of `data/`.
pub struct SongSource {
    pub id: String,
    /// The Normal chart, else the first one: characters, stage, BPM, events.
    pub reference: PsychChart,
    /// (difficulty id, chart).
    pub charts: Vec<(String, PsychChart)>,
    /// `events.json`.
    pub events: Option<PsychChart>,
}

/// Read `data/<song>/`.
/// `week`: the difficulties its week has. Charts of others are leftovers the
/// player can't pick in Psych, often with other characters.
pub fn read_song(dir: &std::path::Path, id: &str, week: Option<&[String]>) -> Result<SongSource, String> {
    let mut charts: Vec<(String, PsychChart)> = vec![];
    // Psych's Normal is `<song>.json`; it never reads `<song>-normal.json` when both are there.
    let plain = super::json_files(dir).iter().any(|(s, _)| s.to_lowercase() == id);
    let mut events = None;
    for (stem, path) in super::json_files(dir) {
        let lower = stem.to_lowercase();
        if lower == "events" {
            events = std::fs::read_to_string(&path).ok().and_then(|t| parse(&t).ok());
            continue;
        }
        if !looks_like_chart(&path) {
            continue;
        }
        let diff = if lower == id {
            "normal".to_owned()
        } else if let Some(d) = lower.strip_prefix(&format!("{id}-")).filter(|d| !(plain && *d == "normal")) {
            d.to_owned()
        } else {
            continue;
        };
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        charts.push((diff, parse(&text).map_err(|e| format!("{stem}.json: {e}"))?));
    }
    if charts.is_empty() {
        return Err("no charts".into());
    }
    if let Some(w) = week.filter(|w| charts.iter().any(|(d, _)| w.contains(d))) {
        charts.retain(|(d, _)| w.contains(d));
        charts.sort_by_key(|(d, _)| w.iter().position(|x| x == d));
    }
    let reference = charts.iter().find(|(d, _)| d == "normal").unwrap_or(&charts[0]).1.clone();
    Ok(SongSource { id: id.to_owned(), reference, charts, events })
}

fn diff_rank(d: &str) -> (usize, String) {
    let i = funkin_core::constants::DEFAULT_DIFFICULTY_LIST_FULL.iter().position(|x| *x == d).unwrap_or(usize::MAX);
    (i, d.to_owned())
}

/// The events of a song and the difficulties that have each (none: all of
/// them). Every difficulty has its own; `events.json` is for all of them.
fn song_events(s: &SongSource, main: &str) -> (Vec<PsychEvent>, Vec<Vec<String>>) {
    let mut raw: Vec<PsychEvent> = s.reference.events.clone();
    let mut only: Vec<Vec<String>> = vec![vec![main.to_owned()]; raw.len()];
    for (d, c) in s.charts.iter().filter(|(d, _)| d != main) {
        for e in &c.events {
            match raw.iter().position(|x| x == e) {
                Some(_) => raw.iter().zip(&mut only).filter(|(x, o)| *x == e && !o.contains(d)).for_each(|(_, o)| o.push(d.clone())),
                None => {
                    raw.push(e.clone());
                    only.push(vec![d.clone()]);
                }
            }
        }
    }
    for e in s.events.iter().flat_map(|e| e.events.iter()) {
        match raw.iter().position(|x| x == e) {
            Some(_) => raw.iter().zip(&mut only).filter(|(x, _)| *x == e).for_each(|(_, o)| o.clear()),
            None => {
                raw.push(e.clone());
                only.push(vec![]);
            }
        }
    }
    only.iter_mut().filter(|o| o.len() == s.charts.len()).for_each(Vec::clear);
    (raw, only)
}

/// Write `data/songs/<id>/` for a song, sorting out its vocal tracks.
pub fn write_song(
    ctx: &mut super::Ctx,
    s: &SongSource,
    display: Option<&str>,
    week_diffs: Option<Vec<String>>,
    [player, gf, opponent]: [&String; 3],
    stage: &str,
    pixel: bool,
    sets: Vec<(String, [String; 3], String, bool)>,
) -> Result<(), String> {
    let id = &s.id;
    let audio = find_song_audio(&ctx.out, id, &s.reference.name).unwrap_or_else(|| ctx.out.join("songs").join(id));
    let track = |n: &str| ["ogg", "mp3"].iter().map(|e| audio.join(format!("{n}.{e}"))).find(|p| p.is_file());
    if track("Inst").is_none() {
        // Psych plays it in silence: a menu made as a song, when it has a script.
        let scripted = std::fs::read_dir(ctx.src.join("data")).into_iter().flatten().flatten().filter(|d| super::song_path(&d.file_name().to_string_lossy()) == *id)
            .any(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten().any(|f| f.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lua"))));
        let staged = s.reference.stage.as_deref().is_some_and(|st| ctx.src.join("stages").join(format!("{st}.lua")).is_file());
        if !scripted && !staged {
            return Err("no Inst.ogg".into());
        }
        ctx.note("Songs", format!("{id}: no Inst.ogg, so it plays in silence, as in Psych (a script ends it)"));
    }
    // Difficulties: the week's order, then any other charts.
    let mut diffs: Vec<String> = week_diffs.unwrap_or_default().into_iter().map(|d| d.trim().to_lowercase()).filter(|d| s.charts.iter().any(|(c, _)| c == d)).collect();
    let mut rest: Vec<String> = s.charts.iter().map(|(d, _)| d.clone()).filter(|d| !diffs.contains(d)).collect();
    rest.sort_by_key(|d| diff_rank(d));
    diffs.extend(rest);

    let mut stats = HashMap::new();
    let mut notes = HashMap::new();
    let mut speeds = HashMap::new();
    for d in &diffs {
        let c = &s.charts.iter().find(|(x, _)| x == d).unwrap().1;
        notes.insert(d.clone(), c.notes(&mut stats));
        speeds.insert(d.clone(), c.speed);
    }
    let r = &s.reference;
    let tcs = r.time_changes();
    let main = s.charts.iter().find(|(d, _)| d == "normal").map_or_else(|| s.charts[0].0.clone(), |(d, _)| d.clone());
    let (raw, only) = song_events(s, &main);
    let all = |o: &mut Vec<String>| {
        if o.len() == diffs.len() {
            o.clear();
        }
    };
    let mut skipped = HashMap::new();
    let mut camera: Vec<SongEventData> = vec![];
    for d in std::iter::once(&main).chain(diffs.iter().filter(|d| **d != main)) {
        let c = if *d == main { r } else { &s.charts.iter().find(|(x, _)| x == d).unwrap().1 };
        let own: Vec<PsychEvent> = raw.iter().zip(&only).filter(|(_, o)| o.is_empty() || o.contains(d)).map(|(e, _)| e.clone()).collect();
        for e in c.camera_events(&follow_points(&own), ctx.lua_camera) {
            match camera.iter_mut().find(|x| x.time == e.time && x.event_kind == e.event_kind && x.value == e.value && !x.only.contains(d)) {
                Some(x) => x.only.push(d.clone()),
                None => camera.push(SongEventData { only: vec![d.clone()], ..e }),
            }
        }
    }
    camera.iter_mut().for_each(|e| all(&mut e.only));
    let copied = ctx.copied_events.clone();
    if copied.contains("FocusCamera") {
        // From its first FocusCamera to one without values, sections don't move the camera.
        let mut own: Vec<(f64, bool)> = raw.iter().filter(|e| e.1 == "FocusCamera").map(|e| (e.0, !(e.2.trim().is_empty() && e.3.trim().is_empty()))).collect();
        own.sort_by(|a, b| a.0.total_cmp(&b.0));
        camera.retain(|c| !own.iter().rev().find(|(t, _)| *t <= c.time + 2.0).is_some_and(|(_, on)| *on));
    }
    let mut events = vec![];
    let gf_opponent = r.player2.as_deref().is_some_and(|p| p.starts_with("gf"));
    let ctx_events = ctx.lua_events;
    // Psych's own until 0.5 (0.7 charts have `disableNoteRGB`); a mod's script by its name comes first.
    let blammed = r.disable_rgb.is_none() && !ctx.src.join("custom_events/Blammed Lights.lua").is_file();
    let mut resolve = |id: &str, slot: usize| super::resolve_character(ctx, Some(id), [super::Role::Player, super::Role::Opponent, super::Role::Girlfriend][slot.min(2)]);
    for (e, only) in raw.iter().zip(&only) {
        if copied.contains(e.1.as_str()) {
            let value = copied_event(&e.1, &e.2, &e.3).or_else(|| match e.1.as_str() {
                "ZoomCamera" => Some(json!({ "zoom": 1.0, "duration": 4.0, "ease": "expoOut", "mode": "stage" })),
                "SetCameraBop" => Some(json!({ "rate": 4.0, "intensity": 1.0 })),
                "ScrollSpeed" => Some(json!({ "scroll": 1.0, "ease": "INSTANT" })),
                _ => None,
            });
            events.extend(value.map(|value| SongEventData { time: e.0, event_kind: e.1.clone(), value, only: only.clone() }));
            continue;
        }
        if blammed && e.1 == "Blammed Lights" {
            let color = match e.2.trim().parse::<i64>().unwrap_or(0) {
                n if n < 1 => "",
                n => ["#31A2FD", "#31FD8C", "#F794F7", "#F96D63", "#FBA633"].get(n as usize - 1).copied().unwrap_or("random"),
            };
            events.push(SongEventData { time: e.0, event_kind: "stage.lights".into(), value: json!({ "color": color, "seconds": 1.0 }), only: only.clone() });
            continue;
        }
        let mut made = convert_events(std::slice::from_ref(e), &tcs, &mut skipped, gf_opponent, &mut resolve);
        let (t, name, v1, v2) = e;
        if ctx_events {
            // The mod's scripts look for the event by its own name and values.
            let was = json!({ "name": name, "value1": v1, "value2": v2 });
            if let Some(o) = made.first_mut().and_then(|m| m.value.as_object_mut()) {
                o.insert("as".into(), was);
            } else if name == "Camera Follow Pos" || (name.is_empty() && !(v1.is_empty() && v2.is_empty())) {
                made.push(SongEventData { time: *t, event_kind: name.clone(), value: json!({ "value1": v1, "value2": v2 }), only: vec![] });
            }
        }
        made.iter_mut().for_each(|m| m.only = only.clone());
        events.extend(made);
    }
    // A section moves the camera a frame after the events at its start.
    let sections = |events: &mut Vec<SongEventData>| {
        for c in &camera {
            let at = events.iter().map(|e| e.time).filter(|t| (t - c.time).abs() < 2.0).fold(c.time, f64::max);
            events.push(SongEventData { time: at, ..c.clone() });
        }
    };
    // Events the engine has no built-in for: kept under their Psych name for
    // the mod's Lua scripts (`onEvent(name, value1, value2)`).
    let mut kept: Vec<String> = vec![];
    if ctx.lua_events {
        for ((t, name, v1, v2), only) in raw.iter().zip(&only) {
            if skipped.contains_key(name) {
                events.push(SongEventData { time: *t, event_kind: name.clone(), value: json!({ "value1": v1, "value2": v2 }), only: only.clone() });
            }
        }
        kept = std::mem::take(&mut skipped).into_iter().map(|(k, n)| format!("{k} x{n}")).collect();
        kept.sort();
    }
    sections(&mut events);
    if !kept.is_empty() {
        ctx.note("Songs", format!("{id}: events kept for the Lua scripts (they do nothing without one that handles them): {}", kept.join(", ")));
    }

    let mut meta = metadata(id, r, display, &ctx.title);
    if is_pico_mix(id, &meta.song_name, r.player1.as_deref().unwrap_or("")) {
        meta.play_data.freeplay_player = Some("pico".into());
        ctx.note("Songs", format!("{id}: a Pico mix, so it's in Pico's Freeplay"));
    }
    meta.play_data.difficulties = diffs.clone();
    // P-Slice's own album and stars come first.
    let slice = super::read_json(&ctx.src.join("data").join(id).join("metadata.json"));
    let own = slice.as_ref().and_then(|m| m.get("songRating")).and_then(Value::as_i64).filter(|r| *r >= 0);
    meta.play_data.ratings = diffs.iter().map(|d| (d.clone(), own.map_or_else(|| stars(&notes[d]), |r| r as i32))).collect();
    let own = slice.as_ref().and_then(|m| m.get("albumId")).and_then(Value::as_str).map(str::trim).filter(|a| !a.is_empty());
    let there = |a: &&str| {
        let file = format!("data/ui/freeplay/albums/{a}.json");
        ctx.out.join(&file).is_file() || ctx.base_file(&format!("shared/{file}")).is_some()
    };
    meta.play_data.album = Some(own.filter(there).unwrap_or(ctx.album).to_owned());
    if let Some(a) = own.filter(|a| !there(a)) {
        ctx.note("Songs", format!("{id}: its Freeplay album \"{a}\" isn't in the mod or the game, so it has the default one"));
    }
    meta.play_data.stage = stage.to_owned();
    meta.play_data.note_style = note_style(ctx, id, r, pixel);
    let c = &mut meta.play_data.characters;
    c.player = player.clone();
    c.girlfriend = gf.clone();
    c.opponent = opponent.clone();
    // Difficulties with their own characters, stage or arrows.
    let look = |c: &PsychChart| (c.arrow_skin.clone(), c.splash_skin.clone(), c.disable_rgb);
    for (d, [p, g, o], st, px) in sets {
        let Some((_, chart)) = s.charts.iter().find(|(x, _)| *x == d) else { continue };
        let style = if px == pixel && look(chart) == look(r) { meta.play_data.note_style.clone() } else { note_style(ctx, id, chart, px) };
        let own = |new: String, was: &str| (new != was).then_some(new);
        let set = DifficultySet { player: own(p, player), girlfriend: own(g, gf), opponent: own(o, opponent), stage: own(st, stage), note_style: own(style, &meta.play_data.note_style) };
        if set != DifficultySet::default() {
            meta.play_data.sets.insert(d, set);
        }
    }
    let c = &mut meta.play_data.characters;

    // Vocals: Psych plays `Voices-Player.ogg` (or the character's
    // `vocals_file`), falling back to `Voices.ogg`, and `Voices-Opponent.ogg`.
    let has = |n: &str| track(&format!("Voices-{n}")).is_some();
    let vocals_file = |psych_id: &Option<String>| psych_id.as_ref().and_then(|i| ctx.characters.iter().find(|(k, _)| k.eq_ignore_ascii_case(i)).map(|(_, c)| c)).and_then(|c| c.vocals_file.clone());
    let pick = |own: Option<String>, generic: &str| own.filter(|v| has(v)).or_else(|| has(generic).then(|| generic.to_owned()));
    let mut pv = pick(vocals_file(&r.player1), "Player");
    let ov = pick(vocals_file(&r.player2), "Opponent");
    let shared = track("Voices");
    if !r.needs_voices {
        c.player_vocals = Some(vec![]);
        c.opponent_vocals = Some(vec![]);
    } else {
        if let (None, Some(_), Some(shared)) = (&pv, &ov, &shared) {
            // One side has its own track: the shared one becomes the player's.
            super::copy_file(shared, &shared.with_file_name(format!("Voices-Player.{}", shared.extension().unwrap_or_default().to_string_lossy())))?;
            pv = Some("Player".into());
        }
        c.player_vocals = Some(pv.into_iter().collect());
        c.opponent_vocals = Some(ov.into_iter().collect());
    }

    // The chart's own game over, set before the mod's scripts can change it.
    let mut lines = String::new();
    // Left out, it's Psych's plain one (Boyfriend's, whoever was playing), except on
    // the stages Psych gives their own.
    let own = matches!(r.stage.as_deref().unwrap_or(""), "school" | "schoolEvil" | "phillyStreets" | "phillyBlazin");
    for ((value, field), plain) in r.game_over.iter().zip(["character", "sound", "music", "end_sound"]).zip(["bf-dead", "sounds/fnf_loss_sfx", "music/gameOver", "music/gameOverEnd"]) {
        let v = match value {
            Some(v) if field == "character" => super::resolve_character(ctx, Some(v), super::Role::Player),
            Some(v) => v.clone(),
            None if own => continue,
            None if field == "character" => super::resolve_character(ctx, Some(plain), super::Role::Player),
            None => {
                let (_, key) = plain.split_once('/').unwrap_or(("", plain));
                if ctx.src.join(format!("{plain}.ogg")).is_file() { key.to_owned() } else { format!("gameplay/gameover/{key}") }
            }
        };
        lines.push_str(&format!("song.game_over_{field} = {};\n", serde_json::Value::from(v)));
    }
    // Psych's own dead characters: ours are other pictures, so where the camera
    // looks comes from Psych's (position + half the first frame + camera_position,
    // from the feet).
    let dead = r.game_over[0].as_deref().or((!own).then_some("bf-dead")).filter(|d| !ctx.characters.keys().any(|k| k.eq_ignore_ascii_case(d)));
    if let Some([x, y]) = dead.and_then(dead_look) {
        lines.push_str(&format!("song.game_over_camera = [{x:?}, {y:?}];\n"));
    }
    // Its camera takes its time.
    lines.push_str("song.game_over_camera_speed = 0.01;\n");
    if dead == Some("pico-dead") && r.gf.as_deref() != Some("nene") {
        // Nene only throws her knife when she's the one on the speakers.
        lines.push_str("song.game_over_extras = false;\n");
    }
    if !lines.is_empty() {
        ctx.rm_writes.push((format!("songs/{id}/_game over.tape"), format!("// This song's game over, from its chart.\n{lines}").into_bytes()));
    }

    let dir = ctx.out.join("data/songs").join(id);
    super::write_text(&dir.join(format!("{id}-metadata.json")), &meta.serialize_json())?;
    super::write_text(&dir.join(format!("{id}-chart.json")), &chart(notes, speeds, events).serialize_json())?;

    let mut lost: Vec<String> = stats.iter().map(|(k, n)| format!("{n} \"{k}\" notes")).collect();
    lost.sort();
    if !lost.is_empty() {
        ctx.note("Songs", format!("{id}: note types that need scripts (they play as plain notes without one): {}", lost.join(", ")));
    }
    let mut ev: Vec<String> = skipped.iter().map(|(k, n)| format!("{k} x{n}")).collect();
    ev.sort();
    if !ev.is_empty() {
        ctx.note("Songs", format!("{id}: events not converted: {}", ev.join(", ")));
    }
    Ok(())
}

/// The note skin a chart plays with: its `arrowSkin` and `splashSkin`, converted.
fn note_style(ctx: &mut super::Ctx, id: &str, r: &PsychChart, pixel: bool) -> String {
    let mut out = if pixel { "pixel" } else { "funkin" }.to_owned();
    // A custom `arrowSkin`, or the mod's own replacement for Psych's default
    // sheet (`noteSkins/NOTE_assets` from 0.7, `NOTE_assets` before).
    let explicit = r.arrow_skin.as_deref().map(|k| k.trim().trim_end_matches(".png").replace('\\', "/")).filter(|k| {
        let base = k.rsplit('/').next().unwrap_or(k).to_lowercase();
        !k.is_empty() && base != "note_assets"
    });
    let default_key = if r.disable_rgb.is_some() { "noteSkins/NOTE_assets" } else { "NOTE_assets" };
    let replaced = ctx.mod_images.iter().find(|k| k.eq_ignore_ascii_case(default_key)).cloned()
        // (A frame list left behind without its picture replaces nothing.)
        .filter(|k| ctx.out.join("images").join(format!("{k}.png")).is_file());
    if let Some(skin) = explicit.or(replaced) {
        if pixel && ctx.out.join(format!("images/pixelUI/{skin}ENDS.png")).is_file() {
            match crate::skin_convert::pixel_style(&ctx.out, &skin, &skin, r.disable_rgb == Some(false)) {
                Ok(style) => {
                    ctx.note("Songs", format!("{id}: pixel note skin {skin}"));
                    out = style;
                }
                Err(e) => ctx.note("Songs", format!("{id}: note skin {skin} not converted: {e}")),
            }
        } else if !pixel {
            // Psych 0.7+ colours an `arrowSkin` sheet with its RGB shader unless the chart turns it off.
            let rgb = r.disable_rgb == Some(false);
            match crate::skin_convert::sparrow_style(&ctx.out, &skin, &skin, rgb) {
                Ok(style) => {
                    ctx.note("Songs", format!("{id}: note skin {skin}"));
                    out = style;
                }
                Err(e) => ctx.note("Songs", format!("{id}: note skin {skin} not converted: {e}")),
            }
        }
    }
    // The song's own splashes (`splashSkin`), if the mod has the picture.
    let splash = r.splash_skin.as_deref().map(|k| k.trim().replace('\\', "/")).filter(|k| !k.is_empty());
    if let Some(key) = splash.and_then(|k| ctx.mod_images.iter().find(|m| m.eq_ignore_ascii_case(&k)).cloned()) {
        let own = out.starts_with("rm-skin-").then(|| out.clone());
        // Psych 0.7+ colours splashes with its RGB shader unless the chart turns it off.
        let rgb = r.disable_rgb == Some(false);
        match crate::skin_convert::splash_style(&ctx.out, own.as_deref(), &out, &key, rgb) {
            Ok(style) => {
                ctx.note("Songs", format!("{id}: note splashes {key}"));
                out = style;
            }
            Err(e) => ctx.note("Songs", format!("{id}: note splashes {key} not converted: {e}")),
        }
    }
    out
}

/// Freeplay's stars for a difficulty, which Psych doesn't have: one for every 75
/// notes the player hits (about what the game's own songs have), 1 to 15.
fn stars(notes: &[SongNoteData]) -> i32 {
    let hits = notes.iter().filter(|n| (0..4).contains(&n.data) && n.kind.as_deref() != Some("Hurt Note")).count();
    ((hits as f64 / 75.0).round() as i32).clamp(1, 15)
}

/// Where the camera looks for Psych's own dead characters, from the feet.
pub(crate) fn dead_look(id: &str) -> Option<[f64; 2]> {
    Some(match id {
        "bf-dead" => [0.0, -212.5],
        "bf-pixel-dead" => [-124.5, -454.5],
        "bf-holding-gf-dead" => [76.0, -191.0],
        "pico-dead" => [326.0, -142.5],
        _ => return None,
    })
}

/// `songs/<id>/` in the new mod: the folder Psych finds by the name in the
/// chart (`After_Hours`), else by the song's id. The folder and its tracks get
/// the names the engine looks for, whatever case the mod wrote them in.
fn find_song_audio(out: &std::path::Path, id: &str, name: &str) -> Option<std::path::PathBuf> {
    let songs = out.join("songs");
    let exact = songs.join(id);
    let folder = |want: &str| {
        std::fs::read_dir(&songs).ok()?.flatten().map(|e| e.path()).find(|p| p.is_dir() && p.file_name().is_some_and(|n| super::song_path(&n.to_string_lossy()) == want))
    };
    let found = Some(super::song_path(name)).filter(|n| !n.is_empty()).and_then(|n| folder(&n)).or_else(|| folder(id))?;
    if found != exact {
        if exact.is_dir() && !found.file_name().is_some_and(|n| n.eq_ignore_ascii_case(id)) {
            // Another folder has the id's name, but Psych plays this one.
            std::fs::remove_dir_all(&exact).ok()?;
        }
        std::fs::rename(&found, &exact).ok()?;
    }
    for e in std::fs::read_dir(&exact).ok()?.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let l = n.to_lowercase();
        let right = match l.as_str() {
            "inst.ogg" => "Inst.ogg".to_owned(),
            "voices.ogg" => "Voices.ogg".to_owned(),
            "voices-player.ogg" => "Voices-Player.ogg".to_owned(),
            "voices-opponent.ogg" => "Voices-Opponent.ogg".to_owned(),
            "inst.mp3" => "Inst.mp3".to_owned(),
            "voices.mp3" => "Voices.mp3".to_owned(),
            _ => continue,
        };
        if n != right {
            std::fs::rename(e.path(), exact.join(right)).ok()?;
        }
    }
    Some(exact)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stars_follow_the_note_count() {
        let notes = |n: usize, lane: i32, kind: Option<&str>| (0..n).map(|i| SongNoteData { time: i as f64, data: lane, length: 0.0, kind: kind.map(str::to_owned), params: vec![] }).collect::<Vec<_>>();
        assert_eq!(stars(&notes(0, 0, None)), 1);
        assert_eq!(stars(&notes(300, 1, None)), 4);
        assert_eq!(stars(&notes(5000, 1, None)), 15);
        // The opponent's and the ones to avoid don't count.
        assert_eq!(stars(&[notes(300, 1, None), notes(900, 5, None), notes(900, 2, Some("Hurt Note"))].concat()), 4);
    }

    #[test]
    fn finds_pico_mixes() {
        for (id, name, player) in [
            ("sky-(pico-mix)", "Sky (Pico Mix)", "pico-playable-sky"),
            ("sky-p", "Sky [PICO MIX]", "bf"),
            ("sky-picomix", "sky", "someone"),
            ("dadbattle-pico", "Dadbattle Pico", "pico-player"),
            ("scene", "Scene", "pico-playable"),
        ] {
            assert!(is_pico_mix(id, name, player), "{id}");
        }
        for (id, name, player) in [
            ("pico", "Pico", "bf"),
            ("vs-pico", "Vs Pico", "bf"),
            ("sky-(mobile-mix)", "Sky (Mobile Mix)", "bf-sky"),
            ("backstreet-bounce", "Backstreet Bounce", "pico-player"),
            ("picos-mixtape", "Pico's Mixtape", "bf"),
        ] {
            assert!(!is_pico_mix(id, name, player), "{id}");
        }
    }

    #[test]
    fn old_format_swaps_by_section() {
        let c = parse(r#"{"song":{"song":"Test","bpm":120,"speed":2,"player1":"bf","player2":"dad","notes":[
            {"mustHitSection":true,"sectionNotes":[[0,1,0],[100,5,0]]},
            {"mustHitSection":false,"sectionNotes":[[2000,1,300,"Alt Animation"],[2100,5,0,"Hurt Note"],[2200,-1,"Hey!","bf",""]],"changeBPM":true,"bpm":60}
        ]}}"#)
        .unwrap();
        let mut stats = HashMap::new();
        let n = c.notes(&mut stats);
        assert_eq!(n.iter().map(|n| (n.time, n.data)).collect::<Vec<_>>(), [(0.0, 1), (100.0, 5), (2000.0, 5), (2100.0, 1)]);
        assert_eq!(n[2].kind.as_deref(), Some("alt"));
        assert_eq!(n[3].kind.as_deref(), Some("Hurt Note"));
        assert_eq!(stats.get("Hurt Note"), None);
        // Section 2 starts after 4 beats at 120 BPM.
        let tc = c.time_changes();
        assert_eq!(tc.len(), 2);
        assert_eq!((tc[1].time_stamp, tc[1].bpm), (2000.0, 60.0));
        let cam = c.camera_events(&[], false);
        assert_eq!(cam.iter().map(|e| (e.time, e.value["char"].as_i64().unwrap())).collect::<Vec<_>>(), [(0.0, 0), (2000.0, 1)]);
        assert_eq!(c.events, [(2200.0, "Hey!".into(), "bf".into(), String::new())]);
    }

    #[test]
    fn repeated_notes_are_dropped() {
        let c = parse(r#"{"song":"T","format":"psych_v1","bpm":100,"speed":1,"notes":[
            {"mustHitSection":true,"sectionNotes":[[0,1,0],[0,1,300],[0,2,0],[0,1,0,"Hurt Note"],[50,3,0]]},
            {"mustHitSection":true,"sectionNotes":[[50,3,0]]}]}"#)
        .unwrap();
        let mut n: Vec<_> = c.notes(&mut HashMap::new()).iter().map(|n| (n.time, n.data, n.length)).collect();
        n.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(n, [(0.0, 1, 0.0), (0.0, 1, 300.0), (0.0, 2, 0.0), (50.0, 3, 0.0), (50.0, 3, 0.0)]);
    }

    #[test]
    fn psych_v1_lanes_are_absolute() {
        let c = parse(r#"{"song":"Test","format":"psych_v1_convert","bpm":100,"speed":1,"notes":[
            {"mustHitSection":false,"sectionNotes":[[0,1,0],[10,6,0]]}],
            "events":[[500,[["Change Scroll Speed","1.5","1"],["Change Character","dad","pico"]]]]}"#)
        .unwrap();
        let n = c.notes(&mut HashMap::new());
        assert_eq!(n.iter().map(|n| n.data).collect::<Vec<_>>(), [1, 6]);
        let mut skipped = HashMap::new();
        let ev = convert_events(&c.events, &c.time_changes(), &mut skipped, false, &mut |id, _| id.to_owned());
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0].event_kind, "ScrollSpeed");
        // V-Slice's events, copied into Psych by a script.
        let f = copied_event("FocusCamera", "10, -5", "1, 32, cubeOut").unwrap();
        assert_eq!((f["char"].as_i64(), f["x"].as_f64(), f["y"].as_f64(), f["duration"].as_f64(), f["ease"].as_str()), (Some(1), Some(10.0), Some(-5.0), Some(32.0), Some("cubeOut")));
        assert_eq!(copied_event("FocusCamera", "", "0").unwrap()["ease"], "CLASSIC");
        assert_eq!(copied_event("ZoomCamera", "1.2", "4, instant, stage").unwrap()["ease"], "INSTANT");
        assert!(copied_event("FocusCamera", "", "").is_none());
        // 1 s at 100 BPM is 6.67 steps.
        assert!((ev[0].value["duration"].as_f64().unwrap() - 1000.0 / 150.0).abs() < 1e-9);
        assert_eq!(ev[1].event_kind, "ChangeCharacter");
        assert_eq!(ev[1].value, json!({ "char": 1, "id": "pico" }));
        assert!(skipped.is_empty());
    }

    #[test]
    fn camera_follow_pos_holds_the_camera() {
        let c = parse(r#"{"song":{"song":"T","bpm":60,"speed":1,"notes":[
            {"mustHitSection":true,"sectionNotes":[]},{"mustHitSection":true,"sectionNotes":[]},
            {"mustHitSection":false,"sectionNotes":[]},{"mustHitSection":false,"sectionNotes":[]}],
            "events":[[1000,[["Camera Follow Pos","100","200"]]],[9000,[["Camera Follow Pos","",""]]]]}}"#)
        .unwrap();
        let every = c.camera_events(&[], true);
        assert_eq!(every.iter().map(|e| e.time).collect::<Vec<_>>(), [0.0, 4000.0, 8000.0, 12000.0]);
        let cam = c.camera_events(&follow_points(&c.events), false);
        let got: Vec<_> = cam.iter().map(|e| (e.time, e.value["char"].as_i64().unwrap())).collect();
        // Sections every 4 s: bf at 0, the fixed point at 1 s holds through
        // the dad section at 8 s, released at 9 s, dad again at 12 s.
        assert_eq!(got, [(0.0, 0), (1000.0, -1), (12000.0, 1)]);
        assert_eq!(cam[1].value["x"], json!(100.0));
        assert_eq!(change_character_slot("bf"), 0);
        assert_eq!(change_character_slot("1"), 1);
        assert_eq!(change_character_slot("Girlfriend"), 2);
    }

    #[test]
    fn difficulties_keep_their_own_events() {
        let chart = |ev: &str| parse(&format!(r#"{{ "song": {{ "song": "a", "bpm": 100, "speed": 1, "notes": [], "events": [{ev}] }} }}"#)).unwrap();
        let (a, b, c) = (r#"[0, [["A", "", ""]]]"#, r#"[5, [["B", "1", ""]]]"#, r#"[9, [["C", "", ""]]]"#);
        let (easy, hard) = (chart(&format!("{a},{b}")), chart(&format!("{a},{c}")));
        let s = SongSource { id: "a".into(), reference: hard.clone(), charts: vec![("easy".into(), easy), ("hard".into(), hard)], events: Some(chart(c)) };
        let (raw, only) = song_events(&s, "hard");
        let got: Vec<_> = raw.iter().zip(&only).map(|(e, o)| (e.1.as_str(), o.join(","))).collect();
        assert_eq!(got, [("A", String::new()), ("C", String::new()), ("B", "easy".into())]);
    }

    #[test]
    fn an_opponent_girlfriend_cheers() {
        let hey = [(0.0, "Hey!".to_owned(), "gf".to_owned(), String::new())];
        let who = |gf| convert_events(&hey, &[], &mut HashMap::new(), gf, &mut |id, _| id.to_owned())[0].value["target"].clone();
        assert_eq!((who(false), who(true)), (json!("gf"), json!("dad")));
    }

    #[test]
    fn girlfriend_sections_and_set_property() {
        let c = parse(r#"{"song":{"song":"T","bpm":60,"speed":1 "gameOverChar":"pico-dead","notes":[
            {"mustHitSection":false,"gfSection":true,"sectionNotes":[[0,0,0],[10,4,0],[20,1,0,"Alt Animation"],[30,2,0,"No Animation"]]}],
            "events":[[1000,[["Set Property","cameraSpeed","1.2"],["Set Property","boyfriend.visible","false"]]]]}}"#)
        .unwrap();
        assert_eq!(c.game_over[0].as_deref(), Some("pico-dead"));
        let mut stats = HashMap::new();
        let n = c.notes(&mut stats);
        let kinds: Vec<_> = n.iter().map(|n| (n.data, n.kind.as_deref(), n.params.len())).collect();
        assert_eq!(kinds, [(4, Some("GF Sing"), 0), (0, None, 0), (5, Some("alt"), 1), (6, Some("No Animation"), 1)]);
        assert!(stats.is_empty());
        let ev = convert_events(&c.events, &c.time_changes(), &mut HashMap::new(), false, &mut |id, _| id.to_owned());
        assert_eq!(ev[0].value, json!({ "path": "cam.speed", "value": 1.2 }));
        assert_eq!(ev[1].value, json!({ "path": "player.visible", "value": false }));
    }

    #[test]
    fn girlfriend_sections_keep_their_side() {
        let c = parse(r#"{"song":{"song":"T","bpm":60,"speed":1,"notes":[
            {"mustHitSection":true,"gfSection":true,"sectionNotes":[]},{"mustHitSection":false,"gfSection":true,"sectionNotes":[]},
            {"mustHitSection":true,"sectionNotes":[]}]}}"#)
        .unwrap();
        let got: Vec<_> = c.camera_events(&[], false).into_iter().map(|e| e.value).collect();
        assert_eq!(got, [json!({ "char": 2, "turn": "player" }), json!({ "char": 2 }), json!({ "char": 0 })]);
    }

    #[test]
    fn plays_the_charts_the_week_has() {
        let dir = std::env::temp_dir().join(format!("rm-read-song-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (file, who) in [("tune", "a"), ("tune-normal", "b"), ("tune-hard", "c")] {
            std::fs::write(dir.join(format!("{file}.json")), format!(r#"{{"song":{{"song":"Tune","bpm":100,"player2":"{who}","notes":[]}}}}"#)).unwrap();
        }
        let who = |week: Option<&[String]>| {
            let s = read_song(&dir, "tune", week).unwrap();
            (s.charts.len(), s.reference.player2.unwrap())
        };
        let got = (who(None), who(Some(&["hard".to_owned()])));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(got, ((2, "a".to_owned()), (1, "c".to_owned())));
    }

    #[test]
    fn numbers_read_as_haxe_does() {
        for (s, n) in [("670s", Some(670.0)), (" -1.5 ", Some(-1.5)), (".5", Some(0.5)), ("3.", Some(3.0)), ("2e3x", Some(2000.0)), ("1e", Some(1.0)), ("", None), ("bf", None), ("-", None), ("ünter", None)] {
            assert_eq!(float_of(s), n, "{s}");
        }
    }
}
