//! The chart editor's windows: Song settings (general, audio, game rules,
//! strumlines, player options), opening a song, adding a difficulty and the
//! keyboard shortcuts.

use funkin_core::rmformat::song::{Line, Rules};
use funkin_core::rmformat::Source;
use serde_json::{json, Map, Value};

use super::*;
use crate::glass::{fmt_num, Btn, Icon, Surf, DIM, EDGE_DIM, FONT, SMALL, TEXT, WHITE};

pub(crate) struct SettingsState {
    pub tab: usize,
    pub draft: Song,
    /// The variation the editor shows after saving.
    pub var: String,
    /// Player options apply to every difficulty (0) or only the current one (1).
    pub opt_scope: usize,
    pub new_var: String,
}

#[derive(Clone, Copy)]
enum OptKind {
    Bool,
    Choice(&'static [&'static str]),
    Number(f64),
}

struct Opt {
    id: &'static str,
    name: &'static str,
    kind: OptKind,
    help: &'static str,
}

/// Every gameplay option a song can lock, by group.
const OPTS: &[(&str, &[Opt])] = &[
    (
        "Gameplay",
        &[
            Opt { id: "downscroll", name: "Downscroll", kind: OptKind::Bool, help: "Notes come from the top and fall down." },
            Opt { id: "middlescroll", name: "Middlescroll", kind: OptKind::Bool, help: "The player's notes in the middle of the screen." },
            Opt { id: "hide_opponent_notes", name: "Hide opponent notes", kind: OptKind::Bool, help: "Only the player's strumline is shown." },
            Opt { id: "ghost_tapping", name: "Ghost tapping", kind: OptKind::Bool, help: "Pressing with no note to hit isn't a miss." },
            Opt { id: "drum_mode", name: "Drum mode", kind: OptKind::Bool, help: "Two keys per pair of lanes, like a drum kit." },
        ],
    ),
    (
        "HUD",
        &[
            Opt { id: "time_bar", name: "Time bar", kind: OptKind::Choice(&["Off", "Time Left", "Song Name"]), help: "A bar that fills as the song plays, with the time left or the song's name." },
            Opt { id: "time_bar_length", name: "Time bar length", kind: OptKind::Number(35.0), help: "How wide the time bar is (20–100% of the screen)." },
            Opt { id: "colored_health_bar", name: "Colored health bar", kind: OptKind::Bool, help: "The health bar in the characters' colours." },
            Opt { id: "hud_score", name: "Show score", kind: OptKind::Bool, help: "Score under the health bar." },
            Opt { id: "hud_misses", name: "Show misses", kind: OptKind::Bool, help: "Misses under the health bar." },
            Opt { id: "hud_accuracy", name: "Show accuracy", kind: OptKind::Bool, help: "Accuracy under the health bar." },
            Opt { id: "hud_rating", name: "Show rating", kind: OptKind::Bool, help: "Rating word under the health bar." },
            Opt { id: "hud_fc", name: "Show FC status", kind: OptKind::Bool, help: "SFC, GFC, FC, SDCB or Clear under the health bar." },
            Opt { id: "hud_combo", name: "Show combo", kind: OptKind::Bool, help: "Combo under the health bar." },
            Opt { id: "hud_nps", name: "Show notes per second", kind: OptKind::Bool, help: "Notes per second under the health bar." },
            Opt { id: "judgement_counter", name: "Judgement counter", kind: OptKind::Bool, help: "Sick/Good/Bad/Shit/Miss counts down the left side." },
        ],
    ),
    (
        "Notes",
        &[
            Opt { id: "note_skin", name: "Note skin", kind: OptKind::Choice(&["Song's skin", "Funkin'", "Pixel", "Quant"]), help: "Overrides the player's note skin." },
            Opt { id: "quant_notes", name: "Quant notes", kind: OptKind::Bool, help: "Colour notes by their beat division." },
            Opt { id: "note_highway", name: "Note highway", kind: OptKind::Bool, help: "Lanes tilt back into the screen." },
            Opt { id: "highway_angled_notes", name: "Angled notes on the highway", kind: OptKind::Bool, help: "Notes tilt with the highway." },
            Opt { id: "strumline_background", name: "Strumline background", kind: OptKind::Number(0.0), help: "Darkens behind the lanes (0–100%)." },
            Opt { id: "note_splashes", name: "Note splashes", kind: OptKind::Bool, help: "Splash effect on sick hits." },
            Opt { id: "note_splash_opacity", name: "Splash opacity", kind: OptKind::Number(60.0), help: "How see-through splashes are (0–100%)." },
        ],
    ),
    (
        "Visuals",
        &[
            Opt { id: "flashing_lights", name: "Flashing lights", kind: OptKind::Bool, help: "Flashes and strobes. Only lock this off: never force flashes on." },
            Opt { id: "zoom_camera", name: "Camera zoom on beat", kind: OptKind::Bool, help: "The camera bops with the music." },
            Opt { id: "video_cutscenes", name: "Video cutscenes", kind: OptKind::Bool, help: "Play the song's videos." },
            Opt { id: "subtitles", name: "Subtitles", kind: OptKind::Bool, help: "Show lyrics and dialogue subtitles." },
            Opt { id: "naughtyness", name: "Naughtiness", kind: OptKind::Bool, help: "Swearing and gore." },
            Opt { id: "antialiasing", name: "Antialiasing", kind: OptKind::Bool, help: "Smooth edges on art." },
            Opt { id: "performance_mode", name: "Performance mode", kind: OptKind::Bool, help: "Fewer effects for slower PCs." },
        ],
    ),
];

/// "Middlescroll forced off, ghost tapping forced on."
pub(crate) fn options_summary(opts: &Map<String, Value>) -> String {
    let mut parts = vec![];
    for (_, list) in OPTS {
        for o in *list {
            if let Some(v) = opts.get(o.id) {
                let what = match v {
                    Value::Bool(true) => "forced on".to_owned(),
                    Value::Bool(false) => "forced off".to_owned(),
                    Value::String(s) => format!("set to {s}"),
                    v => format!("set to {v}"),
                };
                parts.push(format!("{} {what}", o.name));
            }
        }
    }
    let mut s = parts.join(", ");
    if let Some(f) = s.get(0..1) {
        s = f.to_uppercase() + &s[1..];
    }
    s + "."
}

const WIN: [f32; 4] = [310.0, 92.0, 660.0, 540.0];

impl RmChartEditor {
    pub(crate) fn open_settings(&mut self, tab: usize) {
        self.modal = Modal::Settings(SettingsState { tab, draft: self.song.clone(), var: self.var.clone(), opt_scope: 0, new_var: String::new() });
    }

    pub(crate) fn draw_modal(&mut self, gfx: &mut Gfx, registry: &SongRegistry, audio: &Audio) {
        let blur = self.bg.as_ref().map(|b| b.blur);
        match std::mem::replace(&mut self.modal, Modal::None) {
            Modal::None => {}
            Modal::Settings(mut st) => {
                let title = format!("Song settings — {}", self.song.title);
                let close = self.g.modal(gfx, WIN, Icon::Gear, &title, blur);
                let tr = [WIN[0] + 14.0, WIN[1] + 44.0, WIN[2] - 28.0, 28.0];
                if let Some(t) = self.g.tabs(gfx, tr, &["General", "Audio", "Game rules", "Strumlines", "Player options"], st.tab) {
                    st.tab = t;
                }
                let area = [WIN[0] + 14.0, tr[1] + tr[3] + 10.0, WIN[2] - 24.0, WIN[3] - 44.0 - 28.0 - 10.0 - 56.0];
                match st.tab {
                    0 => self.tab_general(gfx, &mut st, area),
                    1 => self.tab_audio(gfx, &mut st, area),
                    2 => self.tab_rules(gfx, &mut st, area),
                    3 => self.tab_lines(gfx, &mut st, area),
                    _ => self.tab_options(gfx, &mut st, area),
                }
                // Footer.
                let fy = WIN[1] + WIN[3] - 46.0;
                gfx.rect(WIN[0] + 1.0, fy - 6.0, WIN[2] - 2.0, 1.0, EDGE_DIM);
                let sw = self.g.button_w(None, "Save settings", None);
                let cw = self.g.button_w(None, "Cancel", None);
                let sr = [WIN[0] + WIN[2] - 14.0 - sw, fy + 4.0, sw, 30.0];
                let cr = [sr[0] - 8.0 - cw, fy + 4.0, cw, 30.0];
                let cancel = self.g.button(gfx, "set.cancel", cr, None, "Cancel", Btn::Normal, None, false);
                let save = self.g.button(gfx, "set.save", sr, None, "Save settings", Btn::Primary, None, false);
                if save {
                    let draft = st.draft;
                    let var_changed = st.var != self.var;
                    self.checkpoint();
                    self.song = draft;
                    if self.song.variations.get(&st.var).is_some() {
                        self.var = st.var;
                    }
                    if self.variation().is_some_and(|v| v.difficulties.get(&self.diff).is_none()) {
                        let first = self.variation().and_then(|v| v.difficulties.0.first().map(|d| d.0.clone())).unwrap_or_default();
                        self.diff = first;
                    }
                    self.sel.clear();
                    self.sel_event = None;
                    self.stop(audio);
                    let _ = var_changed;
                    self.load_audio(registry);
                    self.flash("Song settings saved", false);
                } else if !(close || cancel) {
                    self.modal = Modal::Settings(st);
                }
            }
            Modal::Open { mut filter } => {
                let r = [390.0, 110.0, 500.0, 500.0];
                let close = self.g.modal(gfx, r, Icon::Folder, "Open a song", blur);
                let fr = [r[0] + 14.0, r[1] + 48.0, r[2] - 28.0, 28.0];
                if let Some(t) = self.g.field(gfx, "open.filter", fr, &filter, "Search songs…", true) {
                    filter = t;
                }
                let list: Vec<String> = self.song_list.iter().filter(|s| filter.is_empty() || s.to_lowercase().contains(&filter.to_lowercase())).cloned().collect();
                let area = [r[0] + 14.0, fr[1] + 38.0, r[2] - 20.0, r[3] - 100.0];
                let mut y = self.g.begin_scroll(gfx, "open.list", area, list.len() as f32 * 30.0);
                let mut pick = None;
                for id in &list {
                    let ir = [area[0], y, area[2] - 14.0, 27.0];
                    let hot = self.g.hot(ir);
                    if hot {
                        self.g.surface(gfx, Surf::Hover, ir, 6.0);
                    }
                    if *id == self.song_id {
                        self.g.surface(gfx, Surf::ItemOn, ir, 6.0);
                    }
                    self.g.icon(gfx, Icon::Note, ir[0] + 8.0, ir[1] + 7.0, 13.0, WHITE);
                    self.g.text_mid(gfx, ir[0] + 30.0, ir[1] + 13.5, FONT, id, TEXT, false);
                    if self.g.clicked(ir) {
                        pick = Some(id.clone());
                    }
                    y += 30.0;
                }
                if list.is_empty() {
                    self.g.text_mid(gfx, area[0] + 8.0, area[1] + 14.0, FONT, "No songs match.", DIM, false);
                }
                self.g.end_scroll(gfx);
                if let Some(id) = pick {
                    let (d, v) = (self.diff.clone(), "default".to_owned());
                    self.request_load(&id, &d, &v);
                } else if close && !self.song_id.is_empty() {
                } else if close {
                    self.request_quit();
                } else {
                    self.modal = Modal::Open { filter };
                }
            }
            Modal::NewDifficulty { mut name } => {
                let r = [470.0, 250.0, 340.0, 170.0];
                let close = self.g.modal(gfx, r, Icon::Plus, "Add a difficulty", blur);
                self.g.text_mid(gfx, r[0] + 14.0, r[1] + 58.0, FONT, "Name", DIM, false);
                let fr = [r[0] + 70.0, r[1] + 45.0, r[2] - 84.0, 28.0];
                let mut done = false;
                if let Some(t) = self.g.field(gfx, "newdiff", fr, &name, "erect, nightmare…", true) {
                    name = t;
                    done = !name.trim().is_empty();
                }
                self.g.paragraph(gfx, r[0] + 14.0, r[1] + 80.0, r[2] - 28.0, 11.0, "Starts empty, with the current difficulty's scroll speed.", DIM);
                let ar = [r[0] + r[2] - 14.0 - 90.0, r[1] + r[3] - 44.0, 90.0, 30.0];
                if self.g.button(gfx, "newdiff.add", ar, Some(Icon::Plus), "Add", Btn::Primary, None, false) || done {
                    self.add_difficulty(&name);
                } else if !close {
                    self.modal = Modal::NewDifficulty { name };
                }
            }
            Modal::ModEvents { mut filter, list } => {
                // The mod's events (`events/<kind>/`), the song's own kinds and
                // its custom events, built-in kinds left out.
                let list = list.unwrap_or_else(|| {
                    const BUILT_IN: [&str; 7] = ["cam.focus", "cam.zoom", "cam.bop", "actor.play", "actor.change", "scroll.speed", "stage.lights"];
                    let mut v: Vec<String> = vec![];
                    if let Ok(rd) = funkin_core::vfs::read_dir(&registry.root().join("events")) {
                        v.extend(rd.into_iter().filter(|e| e.is_dir).map(|e| e.name));
                    }
                    for var in self.song.variations.0.iter() {
                        v.extend(var.1.events.iter().map(|e| e.kind.clone()));
                    }
                    v.extend(self.song.custom_events.keys().cloned());
                    v.retain(|k| !BUILT_IN.contains(&k.as_str()));
                    v.sort_by_key(|k| k.to_lowercase());
                    v.dedup();
                    v
                });
                let r = [420.0, 130.0, 440.0, 460.0];
                let close = self.g.modal(gfx, r, Icon::Flag, "Mod events", blur);
                let fr = [r[0] + 14.0, r[1] + 48.0, r[2] - 28.0, 28.0];
                let mut typed = None;
                if let Some(t) = self.g.field(gfx, "modev.filter", fr, &filter, "Search, or type a new event name…", true) {
                    if t != filter {
                        filter = t;
                    } else if !t.trim().is_empty() {
                        // Enter on an unchanged name: use it.
                        typed = Some(t.trim().to_owned());
                    }
                }
                let shown: Vec<&String> = list.iter().filter(|k| filter.is_empty() || k.to_lowercase().contains(&filter.to_lowercase())).collect();
                let area = [r[0] + 14.0, fr[1] + 38.0, r[2] - 20.0, r[3] - 150.0];
                let mut y = self.g.begin_scroll(gfx, "modev.list", area, shown.len() as f32 * 30.0);
                let mut pick = None;
                for k in &shown {
                    let ir = [area[0], y, area[2] - 14.0, 27.0];
                    if self.g.hot(ir) {
                        self.g.surface(gfx, Surf::Hover, ir, 6.0);
                    }
                    self.g.icon(gfx, Icon::Flag, ir[0] + 8.0, ir[1] + 7.0, 13.0, WHITE);
                    self.g.text_mid(gfx, ir[0] + 30.0, ir[1] + 13.5, FONT, k, TEXT, false);
                    if self.g.clicked(ir) {
                        pick = Some((*k).clone());
                    }
                    y += 30.0;
                }
                if shown.is_empty() {
                    let msg = if list.is_empty() { "This mod has no events of its own yet." } else { "No events match." };
                    self.g.text_mid(gfx, area[0] + 8.0, area[1] + 14.0, FONT, msg, DIM, false);
                }
                self.g.end_scroll(gfx);
                let fy = r[1] + r[3] - 62.0;
                self.g.paragraph(gfx, r[0] + 14.0, fy - 14.0, r[2] - 150.0, SMALL, "Events come from the mod's **events** folder. A new name adds that kind; its script decides what it does.", DIM);
                let can_add = self.g.typing() || (!filter.trim().is_empty() && !list.iter().any(|k| k.eq_ignore_ascii_case(filter.trim())));
                let ar = [r[0] + r[2] - 14.0 - 110.0, fy + 2.0, 110.0, 30.0];
                if can_add && self.g.button(gfx, "modev.add", ar, Some(Icon::Plus), "Add new", Btn::Primary, None, false) {
                    typed = Some(filter.trim().to_owned());
                }
                if let Some(k) = pick.or(typed) {
                    self.event_kind = k.clone();
                    let b = self.snap_floor(self.beat);
                    self.add_event(b, &k);
                    // The event's parameters with their defaults, from its event.json.
                    let defaults = event_defaults(&registry.root().join("events").join(&k).join("event.json"));
                    if !defaults.is_empty() {
                        if let Some(i) = self.sel_event {
                            if let Some(e) = self.song.variations.get_mut(&self.var).and_then(|v| v.events.get_mut(i)) {
                                e.params = Value::Object(defaults);
                            }
                        }
                    }
                    self.insp = 1;
                } else if !close {
                    self.modal = Modal::ModEvents { filter, list: Some(list) };
                }
            }
            Modal::Keys => {
                let r = [360.0, 90.0, 560.0, 540.0];
                let close = self.g.modal(gfx, r, Icon::Gear, "Keyboard shortcuts", blur);
                let keys: [(&str, &str); 22] = [
                    ("Space", "Play / pause"),
                    ("Enter", "Test from the playhead"),
                    ("Ctrl+Enter", "Test from the start"),
                    ("Shift+Enter", "Test with botplay"),
                    ("Mouse wheel", "Scroll (Shift: faster)"),
                    ("Ctrl+wheel", "Zoom"),
                    ("Up / Down, W / S", "Move the playhead one snap"),
                    ("Page Up / Down", "Move the playhead one bar"),
                    ("Home / End", "Start / end of the song"),
                    ("1 / 2 / 3", "Draw / Select / Erase"),
                    ("Q / E", "Coarser / finer snap"),
                    ("Click, drag down", "Place a note, draw a hold"),
                    ("Right-click", "Delete a note or event"),
                    ("Shift+click", "Add to the selection"),
                    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                    ("Ctrl+C / X / V", "Copy / cut / paste at the playhead"),
                    ("Ctrl+D", "Duplicate a bar later"),
                    ("Ctrl+M", "Mirror"),
                    ("Ctrl+A", "Select all"),
                    ("Delete", "Delete the selection"),
                    ("Ctrl+S", "Save (Ctrl+Shift+S: save as)"),
                    ("Ctrl+O", "Open another song"),
                ];
                let mut y = r[1] + 50.0;
                for (k, d) in keys {
                    let kw = self.g.measure(k, SMALL, true) + 12.0;
                    let kr = [r[0] + 20.0, y, kw, 18.0];
                    self.g.surface(gfx, Surf::Chip, kr, 4.0);
                    self.g.text_center(gfx, kr, SMALL, k, TEXT, true);
                    self.g.text_mid(gfx, r[0] + 170.0, y + 9.0, FONT, d, DIM, false);
                    y += 21.5;
                }
                if !close {
                    self.modal = Modal::Keys;
                }
            }
        }
    }

    fn row2(&self, gfx: &mut Gfx, x: f32, y: f32, w: f32, label: &str) -> [f32; 4] {
        self.g.text_mid(gfx, x, y + 14.0, FONT, label, DIM, false);
        [x + 120.0, y, w - 120.0, 28.0]
    }

    fn tab_general(&mut self, gfx: &mut Gfx, st: &mut SettingsState, a: [f32; 4]) {
        let (x, w) = (a[0], a[2] - 10.0);
        let mut y = a[1];
        for (label, id) in [("Title", 0), ("Artist", 1), ("Charter", 2)] {
            let r = self.row2(gfx, x, y, w, label);
            let cur = match id {
                0 => st.draft.title.clone(),
                1 => st.draft.artist.clone(),
                _ => st.draft.charter.clone(),
            };
            if let Some(t) = self.g.field(gfx, &format!("gen.{id}"), r, &cur, "", true) {
                match id {
                    0 => st.draft.title = t,
                    1 => st.draft.artist = t,
                    _ => st.draft.charter = t,
                }
            }
            y += 36.0;
        }
        let var = st.var.clone();
        if let Some(v) = st.draft.variations.get_mut(&var) {
            let r = self.row2(gfx, x, y, w, "Album");
            let album = v.freeplay.get("album").and_then(Value::as_str).unwrap_or("").to_owned();
            // The stars are the difficulty's that's open.
            let ar = [r[0], r[1], r[2] - 190.0, r[3]];
            if let Some(t) = self.g.field(gfx, "gen.album", ar, &album, "volume1", true) {
                v.freeplay.insert("album".into(), json!(t));
            }
            if let Some(d) = v.difficulties.get_mut(&self.diff) {
                let sx = ar[0] + ar[2] + 12.0;
                self.g.text_mid(gfx, sx, y + 14.0, FONT, "Stars (0-15)", DIM, false);
                let mut stars = f64::from(d.rating.unwrap_or(0));
                if self.g.number(gfx, "gen.stars", [sx + 98.0, y, 80.0, 28.0], &mut stars, 1.0, 0, 0.0, 15.0) {
                    d.rating = Some(stars as i32);
                }
            }
            y += 36.0;
            let r = self.row2(gfx, x, y, w, "Freeplay list");
            let mut items = vec!["Whoever plays the song".to_owned()];
            items.extend(self.players.iter().map(|p| p.1.clone()));
            let cur = v.freeplay.get("player").and_then(Value::as_str).and_then(|id| self.players.iter().position(|p| p.0 == id)).map_or(0, |i| i + 1);
            if let Some(i) = self.g.dropdown(gfx, "gen.player", r, &items, Some(cur), true) {
                match i.checked_sub(1).and_then(|i| self.players.get(i)) {
                    Some(p) => v.freeplay.insert("player".into(), json!(p.0)),
                    None => v.freeplay.remove("player"),
                };
            }
            y += 36.0;
            let r = self.row2(gfx, x, y, w, "Preview");
            let p = v.freeplay.get("preview").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut a0 = p.first().and_then(Value::as_f64).unwrap_or(0.0);
            let mut a1 = p.get(1).and_then(Value::as_f64).unwrap_or(15000.0);
            let c0 = self.g.number(gfx, "gen.p0", [r[0], r[1], 90.0, 28.0], &mut a0, 500.0, 0, 0.0, 1e8);
            self.g.text_mid(gfx, r[0] + 98.0, r[1] + 14.0, FONT, "to", DIM, false);
            let c1 = self.g.number(gfx, "gen.p1", [r[0] + 120.0, r[1], 90.0, 28.0], &mut a1, 500.0, 0, 0.0, 1e8);
            self.g.text_mid(gfx, r[0] + 218.0, r[1] + 14.0, FONT, "ms (the Freeplay preview)", DIM, false);
            if c0 || c1 {
                v.freeplay.insert("preview".into(), json!([a0, a1]));
            }
            y += 36.0;
        }
        self.g.text_mid(gfx, x, y + 14.0, FONT, "Variations", DIM, false);
        let names: Vec<String> = st.draft.variations.0.iter().map(|v| v.0.clone()).collect();
        let mut cx = x + 120.0;
        for n in &names {
            let cw = self.g.chip_w(n);
            if self.g.chip(gfx, [cx, y + 2.0, cw, 24.0], n, None, *n == st.var) {
                st.var = n.clone();
            }
            cx += cw + 6.0;
        }
        y += 36.0;
        let r = [x + 120.0, y, 160.0, 28.0];
        if let Some(t) = self.g.field(gfx, "gen.newvar", r, &st.new_var, "new variation name", true) {
            st.new_var = t;
        }
        let br = [r[0] + r[2] + 8.0, y, 150.0, 28.0];
        if self.g.button(gfx, "gen.addvar", br, Some(Icon::Plus), "Copy as variation", Btn::Normal, None, false) {
            let name = st.new_var.trim().to_lowercase();
            if !name.is_empty() && st.draft.variations.get(&name).is_none() {
                if let Some(v) = st.draft.variations.get(&st.var).cloned() {
                    st.draft.variations.insert(name.clone(), v);
                    st.var = name;
                    st.new_var.clear();
                }
            }
        }
        y += 40.0;
        self.g.paragraph(gfx, x, y, w, 11.0, "A variation is a remix of the song (like **erect** or **pico**): its own audio, stage, characters and difficulties. The editor switches to the picked variation when you save.", DIM);
    }

    fn tab_audio(&mut self, gfx: &mut Gfx, st: &mut SettingsState, a: [f32; 4]) {
        let (x, w) = (a[0], a[2] - 10.0);
        let mut y = a[1];
        let var = st.var.clone();
        let files = self.audio_files.clone();
        let Some(v) = st.draft.variations.get_mut(&var) else { return };
        let suffix = if var == "default" { String::new() } else { format!("-{var}") };
        let insts: Vec<String> = files.iter().filter(|f| f.to_lowercase().starts_with("inst")).cloned().collect();
        let r = self.row2(gfx, x, y, w, "Instrumental");
        let cur_inst = format!("{}.ogg", v.audio.inst);
        let mut items = insts.clone();
        if !items.contains(&cur_inst) {
            items.insert(0, cur_inst.clone());
        }
        if let Some(i) = self.g.dropdown(gfx, "aud.inst", r, &items, items.iter().position(|f| *f == cur_inst), true) {
            v.audio.inst = items[i].trim_end_matches(".ogg").to_owned();
        }
        y += 36.0;
        let voices: Vec<String> = files.iter().filter(|f| f.to_lowercase().starts_with("voices")).cloned().collect();
        // A file name back to the character id the format stores.
        let to_id = |f: &str| -> Option<String> {
            let stem = f.trim_end_matches(".ogg");
            let id = stem.strip_prefix("Voices-")?;
            Some(id.strip_suffix(&suffix).unwrap_or(id).to_owned())
        };
        for (slot, label, none) in [("player", "Player voices", false), ("opponent", "Opponent voices", true)] {
            let r = self.row2(gfx, x, y, w, label);
            let mut items: Vec<String> = vec![];
            let mut ids: Vec<Option<Vec<String>>> = vec![];
            for f in &voices {
                match to_id(f) {
                    Some(id) => {
                        items.push(f.clone());
                        ids.push(Some(vec![id]));
                    }
                    None => {
                        items.push(format!("{f} (one track for everyone)"));
                        ids.push(Some(vec![]));
                    }
                }
            }
            if none {
                items.push("None".into());
                ids.push(None);
            }
            let cur = v.audio.voices.get(slot).cloned();
            let sel = ids.iter().position(|x| *x == cur).or_else(|| if cur.is_none() { None } else { Some(0) });
            if let Some(i) = self.g.dropdown(gfx, &format!("aud.{slot}"), r, &items, sel, true) {
                match &ids[i] {
                    Some(list) => v.audio.voices.insert(slot, list.clone()),
                    None => {
                        v.audio.voices.remove(slot);
                    }
                }
            }
            y += 36.0;
        }
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Each strumline shows its own voices as a waveform. A song with one vocal track shows it on the Player's waveform.", DIM) + 10.0;
        let r = self.row2(gfx, x, y, w, "Offset");
        let mut off = v.audio.offsets.get("inst").and_then(Value::as_f64).unwrap_or(0.0);
        if self.g.number(gfx, "aud.off", [r[0], r[1], 90.0, 28.0], &mut off, 1.0, 1, -10_000.0, 10_000.0) {
            if off == 0.0 {
                v.audio.offsets.remove("inst");
            } else {
                v.audio.offsets.insert("inst".into(), json!(off));
            }
        }
        self.g.text_mid(gfx, r[0] + 98.0, r[1] + 14.0, FONT, "ms (moves the instrumental)", DIM, false);
    }

    fn tab_rules(&mut self, gfx: &mut Gfx, st: &mut SettingsState, a: [f32; 4]) {
        let (x, w) = (a[0], a[2] - 10.0);
        let mut y = a[1];
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Engines score songs differently. Start from one and change anything. Imported songs start with their own engine's rules.", DIM) + 8.0;
        let presets = [(Source::Rm, "RM Engine", "the default", "rm"), (Source::VSlice, "V-Slice", "base game", "vslice"), (Source::Psych, "Psych", "0.6 – 1.0", "psych"), (Source::Codename, "Codename", "1.x", "codename")];
        let pw = (w - 24.0) / 4.0;
        let rules = &mut st.draft.rules;
        for (i, (src, name, sub, id)) in presets.iter().enumerate() {
            let r = [x + i as f32 * (pw + 8.0), y, pw, 46.0];
            let on = rules.came_from == *id || (rules.came_from.is_empty() && *id == "vslice");
            let hot = self.g.hot(r);
            if on {
                self.g.glow(gfx, r, 8.0, crate::glass::rgba(0x4fb3ff, 0.4));
            }
            self.g.surface(gfx, if on { Surf::ItemOn } else if hot { Surf::Hover } else { Surf::Item }, r, 8.0);
            self.g.text_center(gfx, [r[0], r[1] + 4.0, r[2], 20.0], FONT, name, TEXT, true);
            self.g.text_center(gfx, [r[0], r[1] + 23.0, r[2], 18.0], SMALL, sub, DIM, false);
            if self.g.clicked(r) {
                *rules = Rules::of(*src);
            }
        }
        y += 58.0;
        let col = (w - 20.0) / 2.0;
        let lx = x;
        let rx = x + col + 20.0;
        let mut ly = self.g.group(gfx, lx, y, col, "Health");
        let field = |g: &mut crate::glass::Glass, gfx: &mut Gfx, id: &str, label: &str, x: f32, y: f32, v: &mut f64, step: f64| -> bool {
            g.text_mid(gfx, x, y + 13.0, FONT, label, DIM, false);
            g.number(gfx, id, [x + 96.0, y, 90.0, 26.0], v, step, 4, -10.0, 1e5)
        };
        field(&mut self.g, gfx, "r.start", "Start", lx, ly, &mut rules.health.start, 0.05);
        ly += 31.0;
        for (i, label) in ["Sick hit", "Good hit", "Bad hit", "Shit hit"].iter().enumerate() {
            let v = match i {
                0 => &mut rules.health.hit.sick,
                1 => &mut rules.health.hit.good,
                2 => &mut rules.health.hit.bad,
                _ => &mut rules.health.hit.shit,
            };
            field(&mut self.g, gfx, &format!("r.hit{i}"), label, lx, ly, v, 0.005);
            ly += 31.0;
        }
        field(&mut self.g, gfx, "r.miss", "Miss", lx, ly, &mut rules.health.miss, 0.005);
        ly += 31.0;
        field(&mut self.g, gfx, "r.press", "Wrong press", lx, ly, &mut rules.health.press_miss, 0.005);
        ly += 31.0;
        field(&mut self.g, gfx, "r.hold", "Hold / sec", lx, ly, &mut rules.health.hold_per_second, 0.01);
        ly += 31.0;
        if field(&mut self.g, gfx, "r.holda", "Hold opacity", lx, ly, &mut rules.hold_alpha, 0.05) {
            rules.hold_alpha = rules.hold_alpha.clamp(0.0, 1.0);
        }
        ly += 31.0;
        self.g.paragraph(gfx, lx, ly, col, SMALL, "Health runs from 0 to 2. Losses are positive numbers.", DIM);
        let mut ry = self.g.group(gfx, rx, y, col, "Timing windows (ms)");
        match &mut rules.windows_ms {
            Some(wm) => {
                for (i, label) in ["Sick", "Good", "Bad", "Shit"].iter().enumerate() {
                    let v = match i {
                        0 => &mut wm.sick,
                        1 => &mut wm.good,
                        2 => &mut wm.bad,
                        _ => &mut wm.shit,
                    };
                    field(&mut self.g, gfx, &format!("r.win{i}"), label, rx, ry, v, 1.0);
                    ry += 31.0;
                }
            }
            None => {
                ry += self.g.paragraph(gfx, rx, ry, col, 11.0, "Uses V-Slice's timing-based scoring.", DIM) + 4.0;
                let bw = self.g.button_w(None, "Use fixed windows", None);
                if self.g.button(gfx, "r.fixed", [rx, ry, bw, 26.0], None, "Use fixed windows", Btn::Normal, None, false) {
                    rules.windows_ms = Rules::of(Source::Psych).windows_ms;
                }
                ry += 34.0;
            }
        }
        ry += 6.0;
        ry = self.g.group(gfx, rx, ry, col, "Score");
        match &mut rules.score {
            Some(sc) => {
                for (i, label) in ["Sick", "Good", "Bad", "Shit", "Miss"].iter().enumerate() {
                    let v = match i {
                        0 => &mut sc.sick,
                        1 => &mut sc.good,
                        2 => &mut sc.bad,
                        3 => &mut sc.shit,
                        _ => &mut sc.miss,
                    };
                    let mut f = *v as f64;
                    if field(&mut self.g, gfx, &format!("r.sc{i}"), label, rx, ry, &mut f, 10.0) {
                        *v = f.round() as i32;
                    }
                    ry += 31.0;
                }
            }
            None => {
                self.g.paragraph(gfx, rx, ry, col, 11.0, "Score depends on how close each hit is (V-Slice).", DIM);
            }
        }
    }

    fn tab_lines(&mut self, gfx: &mut Gfx, st: &mut SettingsState, a: [f32; 4]) {
        let (x, w) = (a[0], a[2] - 10.0);
        let mut y = a[1];
        let var = st.var.clone();
        let Some(v) = st.draft.variations.get_mut(&var) else { return };
        let slots: Vec<String> = v.actors.0.iter().map(|a| a.0.clone()).collect();
        let slot_labels: Vec<String> = v.actors.0.iter().map(|a| format!("{} ({})", title_case_s(&a.0), a.1)).collect();
        let cols = [("Name", 0.0), ("Keys", 150.0), ("Character", 220.0), ("Played by", 420.0), ("Show in game", 520.0)];
        for (l, cx) in cols {
            self.g.text_mid(gfx, x + cx, y + 6.0, SMALL, l, DIM, false);
        }
        y += 18.0;
        let keys: Vec<String> = [1, 2, 3, 4, 5, 6, 7, 8, 9].iter().map(|k| k.to_string()).collect();
        let sides = ["cpu", "player", "both"];
        let side_labels: Vec<String> = ["CPU", "Player", "Both"].iter().map(|s| s.to_string()).collect();
        let mut remove = None;
        let n = v.lines.len();
        for i in 0..n {
            let l = &mut v.lines[i];
            if let Some(t) = self.g.field(gfx, &format!("ln.name{i}"), [x, y, 140.0, 28.0], &l.id, "", true) {
                let t = t.trim().to_lowercase().replace(' ', "_");
                if !t.is_empty() {
                    let old = l.id.clone();
                    l.id = t.clone();
                    for (_, d) in v.difficulties.0.iter_mut() {
                        if let Some(p) = d.notes.0.iter_mut().find(|p| p.0 == old) {
                            p.0 = t.clone();
                        }
                    }
                }
            }
            let l = &mut v.lines[i];
            if let Some(k) = self.g.dropdown(gfx, &format!("ln.keys{i}"), [x + 150.0, y, 60.0, 28.0], &keys, Some((l.keys.clamp(1, 9) - 1) as usize), true) {
                l.keys = k as u32 + 1;
            }
            if let Some(k) = self.g.dropdown(gfx, &format!("ln.actor{i}"), [x + 220.0, y, 190.0, 28.0], &slot_labels, slots.iter().position(|s| *s == l.actor), true) {
                l.actor = slots[k].clone();
            }
            if let Some(k) = self.g.dropdown(gfx, &format!("ln.side{i}"), [x + 420.0, y, 90.0, 28.0], &side_labels, sides.iter().position(|s| *s == l.side), true) {
                l.side = sides[k].to_owned();
            }
            let mut vis = l.visible;
            if self.g.toggle(gfx, x + 520.0, y + 14.0, "", &mut vis).0 {
                l.visible = vis;
            }
            let dr = [x + w - 22.0, y + 4.0, 20.0, 20.0];
            self.g.icon(gfx, Icon::Trash, dr[0] + 2.0, dr[1] + 2.0, 15.0, DIM);
            self.g.tooltip(&format!("ln.del{i}"), dr, "Remove this strumline (and its notes)");
            if self.g.clicked(dr) && n > 1 {
                remove = Some(i);
            }
            y += 36.0;
        }
        if let Some(i) = remove {
            let id = v.lines.remove(i).id;
            for (_, d) in v.difficulties.0.iter_mut() {
                d.notes.remove(&id);
            }
        }
        let bw = self.g.button_w(Some(Icon::Plus), "Add strumline", None);
        if self.g.button(gfx, "ln.add", [x, y + 4.0, bw, 28.0], Some(Icon::Plus), "Add strumline", Btn::Normal, None, false) {
            let id = format!("line{}", v.lines.len() + 1);
            v.lines.push(Line { id, keys: 4, actor: "spectator".into(), side: "cpu".into(), visible: true });
        }
        y += 44.0;
        self.g.paragraph(
            gfx,
            x,
            y,
            w,
            11.0,
            "**Show in game** draws the strumline's arrows in play (like Codename's visible strumlines). Girlfriend's line is hidden by default: she sings its notes, but no arrows show. Every HUD style has to place a shown strumline, so extra shown lines need the game's support for each HUD.",
            DIM,
        );
    }

    fn tab_options(&mut self, gfx: &mut Gfx, st: &mut SettingsState, a: [f32; 4]) {
        let (x, w) = (a[0], a[2] - 10.0);
        let mut y = a[1];
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Lock the player's own settings for this song. Locked options are set **before the song and its scripts load**, and the player sees \"set by this song\" next to them. Leave an option on **Player's choice** to keep their setting.", DIM) + 8.0;
        let (var, diff) = (st.var.clone(), self.diff.clone());
        let scope = st.opt_scope;
        let opts: Map<String, Value> = if scope == 0 { st.draft.player_options.clone() } else { st.draft.variations.get(&var).and_then(|v| v.difficulties.get(&diff)).map(|d| d.player_options.clone()).unwrap_or_default() };
        let badge = format!("{} locked", opts.len());
        let bw = self.g.measure(&badge, 10.5, false) + 16.0;
        let br = [x, y + 5.0, bw, 18.0];
        self.g.surface(gfx, Surf::BadgeBlue, br, 9.0);
        self.g.text_center(gfx, br, 10.5, &badge, WHITE, false);
        let rw = self.g.button_w(None, "Reset all to Player's choice", None);
        let reset = self.g.button(gfx, "opt.reset", [x + bw + 8.0, y, rw, 28.0], None, "Reset all to Player's choice", Btn::Normal, None, false);
        let scopes = vec!["Every difficulty".to_owned(), format!("Only {diff}")];
        let sr = [x + w - 150.0, y, 150.0, 28.0];
        let lw = self.g.measure("Applies to", FONT, false);
        self.g.text_mid(gfx, sr[0] - lw - 8.0, y + 14.0, FONT, "Applies to", DIM, false);
        if let Some(i) = self.g.dropdown(gfx, "opt.scope", sr, &scopes, Some(scope), true) {
            st.opt_scope = i;
        }
        y += 36.0;
        let mut new = opts.clone();
        if reset {
            new.clear();
        }
        let area = [x, y, a[2], a[1] + a[3] - y];
        let content: f32 = OPTS.iter().map(|(_, l)| 30.0 + l.len() as f32 * 44.0).sum();
        let mut yy = self.g.begin_scroll(gfx, "opt.list", area, content);
        let iw = a[2] - 16.0;
        for (group, list) in OPTS {
            let up = group.to_uppercase();
            self.g.text_mid(gfx, x, yy + 18.0, 10.5, &up, DIM, true);
            yy += 30.0;
            for o in *list {
                self.g.text_base(gfx, x + 4.0, yy + 17.0, FONT, o.name, TEXT, true);
                self.g.text_base(gfx, x + 4.0, yy + 32.0, SMALL, o.help, DIM, false);
                let cur = new.get(o.id).cloned();
                match o.kind {
                    OptKind::Bool => {
                        let sel = match cur {
                            Some(Value::Bool(true)) => 1,
                            Some(Value::Bool(false)) => 2,
                            _ => 0,
                        };
                        let labels = ["Player's choice", "Force on", "Force off"];
                        let sw: f32 = labels.iter().map(|l| self.g.measure(l, 11.0, false) + 16.0).sum();
                        let (pick, _) = self.g.seg(gfx, x + iw - sw, yy + 8.0, 24.0, &labels, sel, &[Surf::SegOn, Surf::SegForce, Surf::SegOff]);
                        match pick {
                            Some(0) => {
                                new.remove(o.id);
                            }
                            Some(1) => {
                                new.insert(o.id.into(), json!(true));
                            }
                            Some(2) => {
                                new.insert(o.id.into(), json!(false));
                            }
                            _ => {}
                        }
                    }
                    OptKind::Choice(choices) => {
                        let set = cur.is_some();
                        let labels = ["Player's choice", "Set to"];
                        let sw: f32 = labels.iter().map(|l| self.g.measure(l, 11.0, false) + 16.0).sum();
                        let dx = x + iw - 120.0;
                        let (pick, _) = self.g.seg(gfx, dx - 8.0 - sw, yy + 8.0, 24.0, &labels, set as usize, &[Surf::SegOn, Surf::SegForce]);
                        let items: Vec<String> = choices.iter().map(|s| s.to_string()).collect();
                        let ci = cur.as_ref().and_then(Value::as_str).and_then(|s| items.iter().position(|x| x == s)).unwrap_or(0);
                        if let Some(i) = self.g.dropdown(gfx, &format!("opt.{}", o.id), [dx, yy + 6.0, 120.0, 28.0], &items, Some(ci), set) {
                            new.insert(o.id.into(), json!(items[i]));
                        }
                        match pick {
                            Some(0) => {
                                new.remove(o.id);
                            }
                            Some(1) if !set => {
                                new.insert(o.id.into(), json!(items[0]));
                            }
                            _ => {}
                        }
                    }
                    OptKind::Number(def) => {
                        let set = cur.is_some();
                        let labels = ["Player's choice", "Set to"];
                        let sw: f32 = labels.iter().map(|l| self.g.measure(l, 11.0, false) + 16.0).sum();
                        let dx = x + iw - 70.0;
                        let (pick, _) = self.g.seg(gfx, dx - 8.0 - sw, yy + 8.0, 24.0, &labels, set as usize, &[Surf::SegOn, Surf::SegForce]);
                        let mut v = cur.as_ref().and_then(Value::as_f64).unwrap_or(def);
                        if set {
                            if self.g.number(gfx, &format!("opt.{}", o.id), [dx, yy + 6.0, 70.0, 28.0], &mut v, 5.0, 0, 0.0, 100.0) {
                                new.insert(o.id.into(), json!(v));
                            }
                        } else {
                            self.g.surface_tinted(gfx, Surf::Field, [dx, yy + 6.0, 70.0, 28.0], 6.0, [1.0, 1.0, 1.0, 0.5]);
                            self.g.text_mid(gfx, dx + 8.0, yy + 20.0, FONT, &fmt_num(def, 0), DIM, false);
                        }
                        match pick {
                            Some(0) => {
                                new.remove(o.id);
                            }
                            Some(1) if !set => {
                                new.insert(o.id.into(), json!(def));
                            }
                            _ => {}
                        }
                    }
                }
                gfx.rect(x, yy + 43.0, iw, 1.0, [1.0, 1.0, 1.0, 0.07]);
                yy += 44.0;
            }
        }
        self.g.end_scroll(gfx);
        if new != opts {
            if scope == 0 {
                st.draft.player_options = new;
            } else if let Some(d) = st.draft.variations.get_mut(&var).and_then(|v| v.difficulties.get_mut(&diff)) {
                d.player_options = new;
            }
        }
    }
}

/// A mod event's parameters and defaults from its `event.json`: `params` as
/// a list of `{ "name", "default" }` (or `"type"` for a blank default) or as
/// an object of name to default.
fn event_defaults(path: &std::path::Path) -> Map<String, Value> {
    let Ok(text) = funkin_core::vfs::read_to_string(path) else { return Map::new() };
    let Ok(v) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return Map::new() };
    match v.get("params") {
        Some(Value::Object(o)) => o.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|p| {
                let name = p.get("name")?.as_str()?.to_owned();
                let d = p.get("default").cloned().unwrap_or_else(|| match p.get("type").and_then(Value::as_str) {
                    Some("number" | "float" | "int") => json!(0),
                    Some("bool") => json!(false),
                    _ => json!(""),
                });
                Some((name, d))
            })
            .collect(),
        _ => Map::new(),
    }
}

fn title_case_s(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
