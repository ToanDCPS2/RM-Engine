//! Codename songs (`songs/<song>/meta.json`, `charts/<difficulty>.json`,
//! `events.json`, `song/Inst.ogg`) → V-Slice song metadata and chart data.
//!
//! A Codename chart (`"codenameChart": true`) has strum lines, each with a
//! side (`type`: 0 opponent, 1 player, 2 additional), a stage slot
//! (`position`), characters and notes (ms times, lanes 0-3). The first
//! player and opponent lines become V-Slice's two; a line of the
//! girlfriend's slot gives the girlfriend. Older charts (`{"song": ...}`,
//! the legacy FNF format Codename also reads) go through the Psych reader.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use funkin_core::song::{SongEventData, SongNoteData, SongTimeChange};
use serde_json::{json, Value};

use crate::psych::{num, text, Ctx, Role};

/// A note: time (ms), lane (0-3), type index, hold length (ms).
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub time: f64,
    pub id: i64,
    pub ty: usize,
    pub len: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StrumLine {
    pub characters: Vec<String>,
    /// 0 opponent, 1 player, 2 additional.
    pub ty: i64,
    pub position: String,
    pub notes: Vec<Note>,
    pub key_count: i64,
    pub vocals_suffix: String,
    /// Where the chart puts the line's strums (`strumLinePos`, `strumPos`,
    /// `strumScale`), for the Codename layer; `null` without any.
    pub place: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub time: f64,
    pub name: String,
    pub params: Vec<Value>,
}

/// One chart file.
#[derive(Debug, Clone)]
pub enum Chart {
    Codename(CneChart),
    Legacy(Box<crate::psych::chart::PsychChart>),
}

#[derive(Debug, Clone, Default)]
pub struct CneChart {
    pub strum_lines: Vec<StrumLine>,
    pub events: Vec<Event>,
    pub stage: Option<String>,
    pub scroll_speed: f64,
    pub note_types: Vec<String>,
    /// The chart's own `meta` (overrides `meta.json`).
    pub meta: Option<Value>,
}

/// Codename's event names by the old numeric `type`.
fn old_event_name(t: i64) -> &'static str {
    match t {
        -1 => "HScript Call",
        1 => "Camera Movement",
        2 => "BPM Change",
        3 => "Alt Animation Toggle",
        _ => "Unknown",
    }
}

fn events_of(v: Option<&Value>) -> Vec<Event> {
    let mut out = vec![];
    for e in v.and_then(Value::as_array).into_iter().flatten() {
        let name = match e.get("name") {
            Some(n) if !n.is_null() => text(n),
            _ => e.get("type").and_then(Value::as_i64).map(old_event_name).unwrap_or("Unknown").to_owned(),
        };
        out.push(Event {
            time: e.get("time").and_then(num).unwrap_or(0.0),
            name,
            params: e.get("params").and_then(Value::as_array).cloned().unwrap_or_default(),
        });
    }
    out
}

/// Parse a chart file.
pub fn parse(input: &str) -> Result<Chart, String> {
    let input = input.trim_start_matches('\u{feff}');
    let v: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let cne = v.get("codenameChart").is_some_and(|c| c == &json!(true) || c == &json!("true"));
    if !cne {
        if v.get("version").is_some() && v.get("scrollSpeed").is_some() {
            return Err("a V-Slice chart (Codename needs these imported in its editor)".into());
        }
        return crate::psych::chart::parse(input).map(|c| Chart::Legacy(Box::new(c)));
    }
    let mut strum_lines = vec![];
    for s in v.get("strumLines").and_then(Value::as_array).into_iter().flatten() {
        let notes = s
            .get("notes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|n| {
                Some(Note {
                    time: n.get("time").and_then(num)?,
                    id: n.get("id").and_then(num)? as i64,
                    ty: n.get("type").and_then(num).unwrap_or(0.0).max(0.0) as usize,
                    len: n.get("sLen").and_then(num).unwrap_or(0.0).max(0.0),
                })
            })
            .collect();
        strum_lines.push(StrumLine {
            characters: s.get("characters").and_then(Value::as_array).map(|a| a.iter().map(text).collect()).unwrap_or_default(),
            ty: s.get("type").and_then(num).unwrap_or(0.0) as i64,
            position: s.get("position").map(text).unwrap_or_default().to_lowercase(),
            notes,
            key_count: s.get("keyCount").and_then(num).unwrap_or(4.0) as i64,
            vocals_suffix: s.get("vocalsSuffix").map(text).unwrap_or_default(),
            place: {
                let mut p = serde_json::Map::new();
                for k in ["strumLinePos", "strumPos", "strumScale"] {
                    if let Some(v) = s.get(k) {
                        p.insert(k.to_owned(), v.clone());
                    }
                }
                if p.is_empty() { Value::Null } else { Value::Object(p) }
            },
        });
    }
    Ok(Chart::Codename(CneChart {
        strum_lines,
        events: events_of(v.get("events")),
        stage: v.get("stage").map(text).filter(|s| !s.trim().is_empty()),
        scroll_speed: v.get("scrollSpeed").and_then(num).filter(|s| *s > 0.0).unwrap_or(2.0),
        note_types: v.get("noteTypes").and_then(Value::as_array).map(|a| a.iter().map(text).collect()).unwrap_or_default(),
        meta: v.get("meta").filter(|m| m.is_object()).cloned(),
    }))
}

/// The V-Slice slot (0 player, 1 opponent, 2 girlfriend) of a stage position name.
fn slot_of_position(p: &str) -> usize {
    match p {
        "boyfriend" | "bf" | "player" => 0,
        "girlfriend" | "gf" => 2,
        _ => 1,
    }
}

/// How a Codename chart's strum lines map onto V-Slice's two.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// Strum line index of the player's and the opponent's line.
    pub player: Option<usize>,
    pub opponent: Option<usize>,
    /// Characters: player, opponent, girlfriend.
    pub chars: [Option<String>; 3],
    /// Per strum line: the V-Slice character slot it stands for (camera, animations).
    pub slots: Vec<usize>,
}

pub fn layout(c: &CneChart) -> Layout {
    let player = c.strum_lines.iter().position(|s| s.ty == 1);
    let opponent = c.strum_lines.iter().position(|s| s.ty == 0);
    let first = |i: Option<usize>| i.and_then(|i| c.strum_lines[i].characters.first().cloned()).filter(|n| !n.trim().is_empty());
    let gf_line = c.strum_lines.iter().enumerate().position(|(i, s)| Some(i) != player && Some(i) != opponent && slot_of_position(&s.position) == 2);
    let slots = c
        .strum_lines
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if Some(i) == player {
                0
            } else if Some(i) == opponent {
                1
            } else {
                slot_of_position(&s.position)
            }
        })
        .collect();
    Layout { player, opponent, chars: [first(player), first(opponent), first(gf_line)], slots }
}

/// What a song's conversion needs from its meta.json (and the chart's `meta`).
#[derive(Debug, Clone)]
pub struct Meta {
    pub display_name: Option<String>,
    pub bpm: f64,
    pub beats_per_measure: f64,
    pub steps_per_beat: f64,
    pub needs_voices: bool,
    pub difficulties: Vec<String>,
    pub vocals_suffix: String,
    pub inst_suffix: String,
}

pub fn meta(v: Option<&Value>, chart_meta: Option<&Value>) -> Meta {
    let get = |k: &str| chart_meta.and_then(|m| m.get(k)).filter(|x| !x.is_null()).or_else(|| v.and_then(|m| m.get(k)).filter(|x| !x.is_null()));
    Meta {
        display_name: get("displayName").map(text).filter(|s| !s.trim().is_empty()),
        bpm: get("bpm").and_then(num).filter(|b| *b > 0.0).unwrap_or(100.0),
        beats_per_measure: get("beatsPerMeasure").and_then(num).filter(|b| *b > 0.0).unwrap_or(4.0),
        steps_per_beat: get("stepsPerBeat").and_then(num).filter(|b| *b > 0.0).unwrap_or(4.0),
        needs_voices: get("needsVoices").and_then(Value::as_bool).unwrap_or(true),
        difficulties: get("difficulties").and_then(Value::as_array).map(|a| a.iter().map(|d| text(d).trim().to_lowercase()).filter(|d| !d.is_empty()).collect()).unwrap_or_default(),
        vocals_suffix: get("vocalsSuffix").map(text).unwrap_or_default(),
        inst_suffix: get("instSuffix").map(text).unwrap_or_default(),
    }
}

/// The song's time changes: the meta's BPM and signature, then BPM and
/// time signature change events.
pub fn time_changes(m: &Meta, events: &[Event]) -> Vec<SongTimeChange> {
    let sig = |num: f64, den: f64| (num.max(1.0).round() as u32, den.max(1.0).round() as u32);
    let mut first = SongTimeChange::new(0.0, m.bpm);
    (first.time_signature_num, first.time_signature_den) = sig(m.beats_per_measure, 16.0 / m.steps_per_beat);
    let mut out = vec![first];
    let mut evs: Vec<&Event> = events.iter().filter(|e| matches!(e.name.as_str(), "BPM Change" | "Continuous BPM Change" | "Time Signature Change")).collect();
    evs.sort_by(|a, b| a.time.total_cmp(&b.time));
    for e in evs {
        let mut tc = out.last().unwrap().clone();
        tc.time_stamp = e.time.max(0.0);
        tc.beat_time = None;
        match e.name.as_str() {
            "Time Signature Change" => {
                let n = e.params.first().and_then(num).unwrap_or(4.0);
                let d = e.params.get(1).and_then(num).unwrap_or(4.0);
                let d = if e.params.get(2).and_then(Value::as_bool).unwrap_or(false) { 16.0 / d.max(1.0) } else { d };
                (tc.time_signature_num, tc.time_signature_den) = sig(n, d);
            }
            _ => match e.params.first().and_then(num).filter(|b| *b > 0.0) {
                Some(b) => tc.bpm = b,
                None => continue,
            },
        }
        let last = out.last_mut().unwrap();
        if tc.time_stamp <= last.time_stamp {
            *last = tc;
        } else if (tc.bpm, tc.time_signature_num, tc.time_signature_den) != (last.bpm, last.time_signature_num, last.time_signature_den) {
            out.push(tc);
        }
    }
    out
}

/// The V-Slice kind of a Codename note type name (`None`: a plain note).
fn note_kind(name: &str) -> Option<String> {
    match name.trim() {
        "" | "Default Note" => None,
        "Alt Anim Note" | "Alt Animation" | "Alt Note" | "Alt Anim" => Some("alt".into()),
        other => Some(other.to_owned()),
    }
}

/// What converting one chart's notes dropped, for the report.
#[derive(Debug, Default)]
pub struct NoteStats {
    /// Note types that need scripts, by name.
    pub types: HashMap<String, usize>,
    /// Notes on strum lines V-Slice has no room for.
    pub extra_lines: usize,
    pub odd_keys: usize,
    pub extra_chars: bool,
}

/// The playable notes in V-Slice lanes (0-3 player, 4-7 opponent).
pub fn notes(c: &CneChart, lay: &Layout, stats: &mut NoteStats) -> Vec<SongNoteData> {
    // Alt Animation Toggle, per strum line: (time, on).
    let mut alt: HashMap<usize, Vec<(f64, bool)>> = HashMap::new();
    for e in c.events.iter().filter(|e| e.name == "Alt Animation Toggle") {
        let line = e.params.get(2).and_then(num).unwrap_or(0.0) as usize;
        let on = e.params.first().map(|v| v.as_bool().unwrap_or(v == &json!("true"))).unwrap_or(true);
        alt.entry(line).or_default().push((e.time, on));
    }
    for v in alt.values_mut() {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    let alt_at = |line: usize, t: f64| alt.get(&line).and_then(|v| v.iter().rev().find(|(et, _)| *et <= t)).is_some_and(|(_, on)| *on);
    let mut out = vec![];
    for (i, s) in c.strum_lines.iter().enumerate() {
        let base = if Some(i) == lay.player {
            0
        } else if Some(i) == lay.opponent {
            4
        } else {
            // (Sung by the girlfriend's spot instead: `convert_events`.)
            if !(s.key_count == 4 && lay.slots.get(i) == Some(&2) && lay.chars[2].is_some()) {
                stats.extra_lines += s.notes.len();
            }
            continue;
        };
        if s.characters.len() > 1 {
            stats.extra_chars = true;
        }
        if s.key_count != 4 {
            stats.odd_keys += s.notes.len();
            continue;
        }
        for n in &s.notes {
            if !(0..4).contains(&n.id) {
                continue;
            }
            let named = if n.ty == 0 { None } else { c.note_types.get(n.ty - 1).cloned().or_else(|| Some(format!("type {}", n.ty))) };
            let mut kind = named.as_deref().and_then(note_kind);
            if let Some(k) = &kind {
                if k != "alt" && k != "Hurt Note" {
                    *stats.types.entry(k.clone()).or_default() += 1;
                }
            }
            if kind.is_none() && alt_at(i, n.time) {
                kind = Some("alt".into());
            }
            out.push(SongNoteData { time: n.time, data: base + n.id as i32, length: n.len, kind, params: vec![] });
        }
    }
    out.sort_by(|a, b| a.time.total_cmp(&b.time).then(a.data.cmp(&b.data)));
    out
}

/// A Codename tween ease and type as a V-Slice event's `ease` / `easeDir`,
/// or `None` for no tween.
fn ease(tween: Option<&Value>, ease: Option<&Value>, ty: Option<&Value>, default: &str) -> (String, Option<String>) {
    if tween.and_then(Value::as_bool) == Some(false) {
        return ("INSTANT".into(), None);
    }
    let e = ease.map(text).filter(|e| !e.is_empty()).unwrap_or_else(|| default.to_owned());
    if e == "CLASSIC" || e == "linear" {
        return (e, None);
    }
    (e, Some(ty.map(text).filter(|t| !t.is_empty()).unwrap_or_else(|| "In".into())))
}

fn p<'a>(e: &'a Event, i: usize) -> Option<&'a Value> {
    e.params.get(i).filter(|v| !v.is_null())
}

fn f(e: &Event, i: usize, d: f64) -> f64 {
    p(e, i).and_then(num).unwrap_or(d)
}

fn b(e: &Event, i: usize, d: bool) -> bool {
    p(e, i).map(|v| v.as_bool().unwrap_or(v == &json!("true"))).unwrap_or(d)
}

/// Built-in Codename events as V-Slice events. `resolve` maps a Codename
/// character id for a slot to ours; events that need scripts are counted
/// in `skipped`, and partly converted ones noted in `notes`.
pub fn convert_events(
    c: &CneChart,
    lay: &Layout,
    beats_per_measure: f64,
    skipped: &mut BTreeMap<String, usize>,
    notes: &mut Vec<String>,
    resolve: &mut dyn FnMut(&str, usize) -> String,
) -> Vec<SongEventData> {
    let slot = |line: f64| lay.slots.get(line.max(0.0) as usize).copied();
    let target = |s: usize| ["bf", "dad", "gf"][s.min(2)];
    let mut out = vec![];
    let mut push = |t: f64, kind: &str, value: Value| out.push(SongEventData { time: t, event_kind: kind.into(), value, only: vec![] });
    let mut focused_at_start = false;
    for e in &c.events {
        let t = e.time;
        match e.name.as_str() {
            "Camera Movement" => {
                let Some(s) = slot(f(e, 0, 0.0)) else { continue };
                if t < 10.0 {
                    focused_at_start = true;
                }
                let (ease, dir) = ease(p(e, 1), p(e, 3), p(e, 4), "CLASSIC");
                // `cneLine`: Codename's own strum line, for its scripts' `curCameraTarget`.
                let mut v = json!({ "char": s, "ease": ease, "cneLine": f(e, 0, 0.0).max(0.0) as i64 });
                let (x, y) = (f(e, 5, 0.0), f(e, 6, 0.0));
                if x != 0.0 || y != 0.0 {
                    v["x"] = json!(x);
                    v["y"] = json!(y);
                }
                if let Some(d) = dir {
                    v["easeDir"] = json!(d);
                    v["duration"] = json!(f(e, 2, 4.0));
                }
                push(t, "FocusCamera", v);
            }
            "Camera Position" => {
                if b(e, 6, false) {
                    notes.push("Camera Position \"Is Offset?\" (moved from the target as a fixed point)".into());
                }
                let (ease, dir) = ease(p(e, 2), p(e, 4), p(e, 5), "CLASSIC");
                let mut v = json!({ "char": -1, "x": f(e, 0, 0.0), "y": f(e, 1, 0.0), "ease": ease });
                if let Some(d) = dir {
                    v["easeDir"] = json!(d);
                    v["duration"] = json!(f(e, 3, 4.0));
                }
                push(t, "FocusCamera", v);
            }
            "Add Camera Zoom" => {
                let a = f(e, 0, 0.05);
                let hud = p(e, 1).map(text).as_deref() == Some("camHUD");
                push(t, "AddCameraZoom", json!({ "game": if hud { 0.0 } else { a }, "hud": if hud { a } else { 0.0 } }));
            }
            "Camera Bop" => {
                let a = f(e, 0, 0.1);
                push(t, "AddCameraZoom", json!({ "game": a, "hud": a }));
            }
            "Camera Zoom" => {
                if p(e, 2).map(text).as_deref() == Some("camHUD") {
                    *skipped.entry("Camera Zoom (camHUD)".into()).or_default() += 1;
                    continue;
                }
                if b(e, 7, false) {
                    notes.push("Camera Zoom \"Multiplicative?\" (set as a plain zoom)".into());
                }
                let (mut ease, mut dir) = ease(p(e, 0), p(e, 4), p(e, 5), "linear");
                if ease == "CLASSIC" {
                    // The camera eases to the new default zoom.
                    (ease, dir) = ("expo".into(), Some("Out".into()));
                }
                let mode = p(e, 6).map(text).filter(|m| m == "stage").unwrap_or_else(|| "direct".into());
                let mut v = json!({ "zoom": f(e, 1, 1.0), "mode": mode, "ease": ease, "duration": f(e, 3, 4.0) });
                if let Some(d) = dir {
                    v["easeDir"] = json!(d);
                }
                push(t, "ZoomCamera", v);
            }
            "Camera Modulo Change" => {
                let interval = f(e, 0, 4.0);
                let rate = match p(e, 2).map(|v| text(v).to_uppercase()).as_deref() {
                    Some("STEP") => interval / 4.0,
                    Some("MEASURE") => interval * beats_per_measure,
                    _ => interval,
                };
                push(t, "SetCameraBop", json!({ "rate": rate, "intensity": f(e, 1, 1.0), "offset": f(e, 3, 0.0) }));
            }
            "Scroll Speed Change" => {
                let (ease, dir) = ease(p(e, 0), p(e, 3), p(e, 4), "linear");
                let mut v = json!({ "scroll": f(e, 1, 1.0), "absolute": !b(e, 5, false), "ease": ease, "duration": f(e, 2, 4.0) });
                if let Some(d) = dir {
                    v["easeDir"] = json!(d);
                }
                push(t, "ScrollSpeed", v);
            }
            // Codename's own, and the "Change Character" event scripts mods ship
            // with the same params (strum line, character index, new character).
            "Character Change" | "Change Character" if e.name == "Character Change" || (p(e, 0).is_some_and(Value::is_number) && p(e, 2).is_some_and(Value::is_string)) => {
                let Some(s) = slot(f(e, 0, 0.0)) else { continue };
                if f(e, 1, 0.0) != 0.0 {
                    *skipped.entry("Character Change (not the line's first character)".into()).or_default() += 1;
                    continue;
                }
                let new = p(e, 2).map(text).unwrap_or_default();
                let id = resolve(new.trim(), s);
                if !id.is_empty() {
                    push(t, "ChangeCharacter", json!({ "char": s, "id": id }));
                }
            }
            "Play Animation" => {
                let Some(s) = slot(f(e, 0, 0.0)) else { continue };
                let anim = p(e, 1).map(text).unwrap_or_default();
                push(t, "PlayAnimation", json!({ "target": target(s), "anim": anim, "force": b(e, 2, true) }));
            }
            "Continuous BPM Change" => notes.push("Continuous BPM Change (changes the BPM at once)".into()),
            // Time changes and note kinds.
            "BPM Change" | "Time Signature Change" | "Alt Animation Toggle" | "Unknown" | "" => {}
            // Run by the Codename layer (codename/CodenameScript.tape): a flash, and
            // a call to a function of the mod's scripts.
            "Camera Flash" | "HScript Call" => push(t, "CodenameEvent", json!({ "name": e.name, "params": e.params })),
            other => {
                // The mod's event script for it gets it (`onEvent`), if it has one.
                push(t, "CodenameEvent", json!({ "name": other, "params": e.params }));
                *skipped.entry(other.to_owned()).or_default() += 1;
            }
        }
    }
    // Codename looks at strum line 0 until a camera event says otherwise.
    if !focused_at_start {
        if let Some(&s) = lay.slots.first() {
            out.insert(0, SongEventData { time: 0.0, event_kind: "FocusCamera".into(), value: json!({ "char": s, "cneLine": 0 }), only: vec![] });
        }
    }
    // An extra strum line whose character stands in the girlfriend's spot
    // (a duet partner, often a hidden line): V-Slice has two strum lines, so its
    // notes become that character's sing animations.
    let mut sung = 0;
    for (i, l) in c.strum_lines.iter().enumerate() {
        if Some(i) == lay.player || Some(i) == lay.opponent || l.key_count != 4 || lay.slots.get(i) != Some(&2) || lay.chars[2].is_none() {
            continue;
        }
        for n in l.notes.iter().filter(|n| n.id >= 0) {
            let dir = ["LEFT", "DOWN", "UP", "RIGHT"][(n.id % 4) as usize];
            out.push(SongEventData { time: n.time, event_kind: "PlayAnimation".into(), value: json!({ "target": "gf", "anim": format!("sing{dir}"), "force": true }), only: vec![] });
            sung += 1;
        }
    }
    if sung > 0 {
        notes.push(format!("{sung} notes of an extra strum line sung by the girlfriend's spot (no strums of its own)"));
        out.sort_by(|a, b| a.time.total_cmp(&b.time));
    }
    out
}

/// One song folder.
pub struct SongSource {
    /// The V-Slice id (`Paths.formatToSongPath` of the folder name).
    pub id: String,
    pub dir: std::path::PathBuf,
    pub meta_json: Option<Value>,
    /// (difficulty, chart), the meta's order first.
    pub charts: Vec<(String, Chart)>,
    /// `events.json`.
    pub global_events: Vec<Event>,
}

impl SongSource {
    /// The Normal chart, else the first: characters, stage, BPM, events.
    pub fn reference(&self) -> &Chart {
        &self.charts.iter().find(|(d, _)| d == "normal").unwrap_or(&self.charts[0]).1
    }

    pub fn meta(&self) -> Meta {
        let cm = match self.reference() {
            Chart::Codename(c) => c.meta.as_ref(),
            Chart::Legacy(_) => None,
        };
        meta(self.meta_json.as_ref(), cm)
    }
}

/// Read `songs/<folder>/`.
pub fn read_song(dir: &Path, notes: &mut Vec<String>) -> Result<SongSource, String> {
    let folder = dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let id = crate::psych::song_path(&folder);
    let meta_json = crate::psych::read_json(&dir.join("meta.json"));
    let mut charts = vec![];
    for (stem, path) in crate::psych::json_files(&dir.join("charts")) {
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        match parse(&text) {
            Ok(c) => charts.push((stem.trim().to_lowercase(), c)),
            Err(e) => notes.push(format!("{id}: charts/{stem}.json skipped: {e}")),
        }
    }
    if charts.is_empty() {
        return Err("no charts".into());
    }
    let order: Vec<String> = meta(meta_json.as_ref(), None).difficulties;
    let rank = |d: &str| {
        order.iter().position(|x| x == d).unwrap_or(usize::MAX - 100 + funkin_core::constants::DEFAULT_DIFFICULTY_LIST_FULL.iter().position(|x| *x == d).unwrap_or(99))
    };
    charts.sort_by(|(a, _), (b, _)| rank(a).cmp(&rank(b)).then(a.cmp(b)));
    for sub in std::fs::read_dir(dir.join("charts")).into_iter().flatten().flatten() {
        if sub.path().is_dir() {
            notes.push(format!("{id}: variation \"{}\" isn't converted", sub.file_name().to_string_lossy()));
        }
    }
    let global_events = crate::psych::read_json(&dir.join("events.json")).map(|v| events_of(v.get("events"))).unwrap_or_default();
    Ok(SongSource { id, dir: dir.to_path_buf(), meta_json, charts, global_events })
}

/// The characters (player, opponent, girlfriend) and stage a song names.
pub fn cast(s: &SongSource) -> ([Option<String>; 3], Option<String>) {
    match s.reference() {
        Chart::Codename(c) => (layout(c).chars, c.stage.clone()),
        Chart::Legacy(c) => {
            // Codename's legacy reader: a player2 named gf* stands in the girlfriend's slot.
            let gf = c.gf.clone().filter(|g| g != "none" && !c.player2.as_deref().is_some_and(|p| p.starts_with("gf")));
            ([c.player1.clone(), c.player2.clone(), gf], c.stage.clone())
        }
    }
}

/// Characters Character Change events bring in, with their slot.
pub fn changed_characters(s: &SongSource) -> Vec<(String, Role)> {
    let mut out = vec![];
    if let Chart::Codename(c) = s.reference() {
        let lay = layout(c);
        for e in c.events.iter().chain(s.global_events.iter()).filter(|e| e.name == "Character Change") {
            if let (Some(sl), Some(name)) = (lay.slots.get(f(e, 0, 0.0) as usize), p(e, 2).map(text)) {
                out.push((name, [Role::Player, Role::Opponent, Role::Girlfriend][*sl]));
            }
        }
    }
    out
}

/// Write `data/songs/<id>/` and the audio for a song.
pub fn write_song(ctx: &mut Ctx, s: &SongSource, [player, gf, opponent]: [&String; 3], stage: &str, pixel: bool) -> Result<(), String> {
    let id = &s.id;
    let m = s.meta();
    // Audio: `song/Inst.ogg` and `song/Voices*.ogg` → `songs/<id>/`.
    let audio_src = s.dir.join("song");
    let audio = ctx.out.join("songs").join(id);
    let inst = audio_src.join(format!("Inst{}.ogg", m.inst_suffix));
    if !inst.is_file() {
        let mp3 = audio_src.join(format!("Inst{}.mp3", m.inst_suffix)).is_file();
        return Err(if mp3 { "its audio is MP3 only (RM Engine plays OGG)".into() } else { "no song/Inst.ogg".into() });
    }
    crate::psych::copy_file(&inst, &audio.join("Inst.ogg"))?;
    for e in std::fs::read_dir(&audio_src).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".ogg") && n.contains('-') && (n.starts_with("Inst-") || n.starts_with("Voices-")) && m.inst_suffix.is_empty() {
            let stem = n.trim_end_matches(".ogg");
            if s.charts.iter().any(|(d, _)| stem.ends_with(&format!("-{d}"))) {
                ctx.note("Songs", format!("{id}: per-difficulty audio {n} isn't used"));
            }
        }
    }

    let mut stats = NoteStats::default();
    let mut notes_by_diff = HashMap::new();
    let mut speeds = HashMap::new();
    let mut legacy_stats = HashMap::new();
    for (d, c) in &s.charts {
        match c {
            Chart::Codename(c) => {
                notes_by_diff.insert(d.clone(), notes(c, &layout(c), &mut stats));
                speeds.insert(d.clone(), c.scroll_speed);
            }
            Chart::Legacy(c) => {
                notes_by_diff.insert(d.clone(), c.notes(&mut legacy_stats));
                speeds.insert(d.clone(), c.speed);
            }
        }
    }
    for (k, n) in legacy_stats {
        *stats.types.entry(k).or_default() += n;
    }
    let mut skipped = BTreeMap::new();
    let mut partial = vec![];
    let (events, tcs, vocal_lines) = match s.reference() {
        Chart::Codename(c) => {
            let mut c = c.clone();
            c.events.extend(s.global_events.iter().cloned());
            c.events.sort_by(|a, b| a.time.total_cmp(&b.time));
            let lay = layout(&c);
            // The strum lines as Codename scripts see them (`strumLines.members[i]`).
            // `own`: the line's character is the engine's one in that slot (the
            // player's and opponent's lines, and the first girlfriend line);
            // the others' characters aren't in the song.
            let mut gf_taken = false;
            let lines: Vec<Value> = c
                .strum_lines
                .iter()
                .zip(&lay.slots)
                .enumerate()
                .map(|(i, (l, slot))| {
                    let main = Some(i) == lay.player || Some(i) == lay.opponent;
                    let own = main || (*slot == 2 && lay.chars[2].is_some() && !std::mem::replace(&mut gf_taken, true));
                    json!({ "slot": slot, "type": l.ty, "own": own, "place": l.place })
                })
                .collect();
            write_strum_lines(ctx, &s.id, lines)?;
            let mut resolve = |name: &str, slot: usize| crate::psych::resolve_character(ctx, Some(name), [Role::Player, Role::Opponent, Role::Girlfriend][slot.min(2)]);
            let ev = convert_events(&c, &lay, m.beats_per_measure, &mut skipped, &mut partial, &mut resolve);
            let suffix = |i: Option<usize>| i.map(|i| c.strum_lines[i].vocals_suffix.clone()).unwrap_or_default();
            (ev, time_changes(&m, &c.events), (suffix(lay.player), suffix(lay.opponent)))
        }
        Chart::Legacy(c) => {
            // Codename reads a legacy chart as opponent, player and girlfriend lines.
            write_strum_lines(ctx, &s.id, vec![json!({ "slot": 1, "type": 0, "own": true }), json!({ "slot": 0, "type": 1, "own": true }), json!({ "slot": 2, "type": 2, "own": true })])?;
            let tcs = c.time_changes();
            let mut ev = c.camera_events(&[], false);
            let mut sk = HashMap::new();
            let mut resolve = |name: &str, slot: usize| crate::psych::resolve_character(ctx, Some(name), [Role::Player, Role::Opponent, Role::Girlfriend][slot.min(2)]);
            ev.extend(crate::psych::chart::convert_events(&c.events, &tcs, &mut sk, c.player2.as_deref().is_some_and(|p| p.starts_with("gf")), &mut resolve));
            skipped.extend(sk);
            (ev, tcs, (String::new(), String::new()))
        }
    };

    // Vocals: `Voices<meta suffix>.ogg` for everyone, plus each line's `Voices<line suffix>.ogg`.
    let shared = audio_src.join(format!("Voices{}.ogg", m.vocals_suffix));
    let own = |suffix: &str, tag: &str| -> Result<Option<String>, String> {
        if suffix.is_empty() {
            return Ok(None);
        }
        let src = audio_src.join(format!("Voices{suffix}.ogg"));
        if !src.is_file() {
            return Ok(None);
        }
        crate::psych::copy_file(&src, &audio.join(format!("Voices-{tag}.ogg")))?;
        Ok(Some(tag.to_owned()))
    };
    let mut pv: Vec<String> = own(&vocal_lines.0, "Player")?.into_iter().collect();
    let mut ov: Vec<String> = own(&vocal_lines.1, "Opponent")?.into_iter().collect();
    if m.needs_voices && shared.is_file() {
        if pv.is_empty() && ov.is_empty() {
            crate::psych::copy_file(&shared, &audio.join("Voices.ogg"))?;
        } else {
            // Shared vocals alongside a line's own: on the side without one.
            let tag = if pv.is_empty() { "Player" } else { "Opponent" };
            crate::psych::copy_file(&shared, &audio.join(format!("Voices-{tag}.ogg")))?;
            if pv.is_empty() { &mut pv } else { &mut ov }.push(tag.to_owned());
        }
    }

    let mut meta_out = funkin_core::editor::new_metadata("default");
    meta_out.song_name = m.display_name.clone().unwrap_or_else(|| s.dir.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_else(|| id.clone()));
    meta_out.artist = s.meta_json.as_ref().and_then(|v| v.get("customValues")).and_then(|c| c.get("artist").or_else(|| c.get("composer"))).map(text).unwrap_or_else(|| ctx.title.clone());
    meta_out.time_changes = tcs;
    meta_out.generated_by = "RM Engine Codename Engine converter".into();
    let diffs: Vec<String> = s.charts.iter().map(|(d, _)| d.clone()).collect();
    meta_out.play_data.difficulties = diffs.clone();
    meta_out.play_data.ratings = diffs.iter().map(|d| (d.clone(), 0)).collect();
    meta_out.play_data.stage = stage.to_owned();
    meta_out.play_data.note_style = if pixel { "pixel".into() } else { "funkin".into() };
    let c = &mut meta_out.play_data.characters;
    c.player = player.clone();
    c.girlfriend = gf.clone();
    c.opponent = opponent.clone();
    // A strum line's own vocals play whatever `needsVoices` says (it's about the shared track).
    c.player_vocals = Some(pv);
    c.opponent_vocals = Some(ov);

    let mut chart = crate::psych::chart::chart(notes_by_diff, speeds, events);
    chart.generated_by = "RM Engine Codename Engine converter".into();
    let dir = ctx.out.join("data/songs").join(id);
    crate::psych::write_text(&dir.join(format!("{id}-metadata.json")), &meta_out.serialize_json())?;
    crate::psych::write_text(&dir.join(format!("{id}-chart.json")), &chart.serialize_json())?;

    // Note types the mod has a note script for run it (`data/notes/<type>.hx`).
    let note_script = |k: &str| ["hx", "hscript", "hxs", "hsc"].iter().any(|e| ctx.src.join("data/notes").join(format!("{k}.{e}")).is_file());
    let (mut scripted, mut types): (Vec<String>, Vec<String>) = (vec![], vec![]);
    for (k, n) in &stats.types {
        if note_script(k) { &mut scripted } else { &mut types }.push(format!("{n} \"{k}\" notes"));
    }
    types.sort();
    scripted.sort();
    if !scripted.is_empty() {
        ctx.note("Songs", format!("{id}: note types run by the mod's note scripts: {}", scripted.join(", ")));
    }
    if !types.is_empty() {
        ctx.note("Songs", format!("{id}: note types that need scripts (they play as plain notes without one): {}", types.join(", ")));
    }
    if stats.extra_lines > 0 {
        ctx.note("Songs", format!("{id}: {} notes on extra strum lines left out (V-Slice has two)", stats.extra_lines));
    }
    if stats.odd_keys > 0 {
        ctx.note("Songs", format!("{id}: {} notes on strum lines without 4 keys left out", stats.odd_keys));
    }
    if stats.extra_chars {
        ctx.note("Songs", format!("{id}: strum lines with several characters keep only the first"));
    }
    // Events the mod has an event script for go to that script.
    let scripted = |k: &str| ["hx", "hscript", "hxs", "hsc", "HX", "pack"].iter().any(|e| ctx.src.join("data/events").join(format!("{k}.{e}")).is_file());
    let (by_script, left): (Vec<_>, Vec<_>) = skipped.iter().partition(|(k, _)| scripted(k));
    let list = |v: &[(&String, &usize)]| v.iter().map(|(k, n)| format!("{k} x{n}")).collect::<Vec<_>>().join(", ");
    if !by_script.is_empty() {
        ctx.note("Songs", format!("{id}: events for the mod's event scripts: {}", list(&by_script)));
    }
    if !left.is_empty() {
        ctx.note("Songs", format!("{id}: events not converted: {}", list(&left)));
    }
    partial.sort();
    partial.dedup();
    for p in partial {
        ctx.note("Songs", format!("{id}: {p}"));
    }
    Ok(())
}

/// `data/codename/<song>.json`: the song's strum lines (`slot`: the V-Slice
/// character they stand for; `type`: 0 opponent, 1 player, 2 additional),
/// for the translated scripts' `strumLines` and `curCameraTarget`.
fn write_strum_lines(ctx: &Ctx, id: &str, lines: Vec<Value>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&json!({ "strumLines": lines })).map_err(|e| e.to_string())?;
    crate::psych::write_text(&ctx.out.join("data/codename").join(format!("{id}.json")), &text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHART: &str = r##"{"codenameChart":true,"scrollSpeed":1.3,"stage":"stage","noteTypes":["No Anim Note","Alt Anim Note"],
        "strumLines":[
            {"characters":["dad"],"type":0,"position":"dad","notes":[{"time":0,"id":2,"type":0,"sLen":0},{"time":600,"id":3,"type":2,"sLen":600},{"time":900,"id":1,"type":0,"sLen":0}]},
            {"characters":["bf"],"type":1,"position":"boyfriend","notes":[{"time":2400,"id":2,"type":1,"sLen":0}],"vocalsSuffix":"-bf"},
            {"characters":["gf"],"type":2,"position":"girlfriend","notes":[{"time":5,"id":0,"type":0,"sLen":0}],"visible":false}],
        "events":[{"time":0,"name":"Camera Movement","params":[1]},{"time":800,"type":3,"params":[true,false,0]},
            {"time":1000,"name":"Camera Movement","params":[0,true,8,"quad","Out",10,0]},
            {"time":1200,"name":"Play Animation","params":[2,"cheer",true]},
            {"time":1500,"name":"BPM Change","params":[150]},
            {"time":1600,"name":"Camera Zoom","params":[true,1.2,"camGame",4,"sine","InOut","stage",false]},
            {"time":1700,"name":"Scroll Speed Change","params":[false,2.5]},
            {"time":1800,"name":"Camera Flash","params":[false,"#FFFFFF",4,"camHUD"]},
            {"time":1900,"name":"Character Change","params":[0,0,"pico"]}]}"##;

    #[test]
    fn strum_lines_become_two_sides() {
        let Chart::Codename(c) = parse(CHART).unwrap() else { panic!("not read as Codename") };
        let lay = layout(&c);
        assert_eq!((lay.player, lay.opponent), (Some(1), Some(0)));
        assert_eq!(lay.chars, [Some("bf".into()), Some("dad".into()), Some("gf".into())]);
        assert_eq!(lay.slots, [1, 0, 2]);
        let mut stats = NoteStats::default();
        let n = notes(&c, &lay, &mut stats);
        let got: Vec<_> = n.iter().map(|n| (n.time, n.data, n.kind.clone())).collect();
        assert_eq!(
            got,
            [(0.0, 6, None), (600.0, 7, Some("alt".into())), (900.0, 5, Some("alt".into())), (2400.0, 2, Some("No Anim Note".into()))]
        );
        assert_eq!(n[1].length, 600.0);
        // The extra line stands in the girlfriend's spot: she sings its note.
        assert_eq!(stats.extra_lines, 0);
        assert_eq!(stats.types.get("No Anim Note"), Some(&1));
    }

    #[test]
    fn events_and_time_changes() {
        let Chart::Codename(c) = parse(CHART).unwrap() else { panic!() };
        // The old numeric type 3 is an Alt Animation Toggle.
        assert_eq!(c.events[1].name, "Alt Animation Toggle");
        let lay = layout(&c);
        let (mut skipped, mut notes) = (BTreeMap::new(), vec![]);
        let ev = convert_events(&c, &lay, 4.0, &mut skipped, &mut notes, &mut |id, _| id.to_owned());
        let kinds: Vec<_> = ev.iter().map(|e| (e.time, e.event_kind.as_str())).collect();
        assert_eq!(
            kinds,
            [(0.0, "FocusCamera"), (5.0, "PlayAnimation"), (1000.0, "FocusCamera"), (1200.0, "PlayAnimation"), (1600.0, "ZoomCamera"), (1700.0, "ScrollSpeed"), (1800.0, "CodenameEvent"), (1900.0, "ChangeCharacter")]
        );
        assert_eq!(ev[1].value["target"], json!("gf"));
        let ev: Vec<_> = ev.into_iter().filter(|e| e.time != 5.0).collect();
        // Line 1 is the player's (slot 0); line 0 the opponent's.
        assert_eq!(ev[0].value, json!({ "char": 0, "ease": "CLASSIC", "cneLine": 1 }));
        assert_eq!(ev[1].value, json!({ "char": 1, "ease": "quad", "easeDir": "Out", "duration": 8.0, "x": 10.0, "y": 0.0, "cneLine": 0 }));
        assert_eq!(ev[2].value["target"], json!("gf"));
        assert_eq!(ev[3].value, json!({ "zoom": 1.2, "mode": "stage", "ease": "sine", "easeDir": "InOut", "duration": 4.0 }));
        assert_eq!(ev[4].value["ease"], json!("INSTANT"));
        assert_eq!(ev[4].value["absolute"], json!(true));
        // Camera Flash is run by the Codename layer.
        assert_eq!(ev[5].value, json!({ "name": "Camera Flash", "params": [false, "#FFFFFF", 4, "camHUD"] }));
        assert_eq!(ev[6].value, json!({ "char": 1, "id": "pico" }));
        assert!(skipped.is_empty(), "{skipped:?}");
        let m = meta(Some(&json!({ "bpm": 100, "displayName": "Bopeebo" })), None);
        let tc = time_changes(&m, &c.events);
        assert_eq!(tc.iter().map(|t| (t.time_stamp, t.bpm)).collect::<Vec<_>>(), [(0.0, 100.0), (1500.0, 150.0)]);
        assert_eq!(m.display_name.as_deref(), Some("Bopeebo"));
    }

    #[test]
    fn legacy_charts_read_through_psych() {
        let c = parse(r#"{"song":{"song":"T","bpm":120,"speed":2,"player1":"bf","player2":"gf","notes":[{"mustHitSection":true,"sectionNotes":[[0,1,0]]}]}}"#).unwrap();
        assert!(matches!(c, Chart::Legacy(_)));
        let s = SongSource { id: "t".into(), dir: "t".into(), meta_json: None, charts: vec![("normal".into(), c)], global_events: vec![] };
        // A gf opponent takes the girlfriend's place.
        assert_eq!(cast(&s).0, [Some("bf".into()), Some("gf".into()), None]);
    }
}
