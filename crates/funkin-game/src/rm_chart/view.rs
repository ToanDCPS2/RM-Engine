//! The chart editor's screen: menu bar, toolbar, the song and strumline
//! panel, the chart, the inspector, the playbar and the status bar.

use funkin_core::rmformat::song::{Line, Note, TempoMap};
use serde_json::{json, Value};

use super::*;
use crate::glass::{fmt_num, rgba, Btn, Icon, MenuItem, Surf, ACCENT, ACCENT2, DIM, EDGE_DIM, FONT, SMALL, TEXT, WHITE};

const MENU: [f32; 4] = [8.0, 8.0, 1264.0, 28.0];
const TOOLS: [f32; 4] = [8.0, 42.0, 1264.0, 36.0];
const LEFT: [f32; 4] = [8.0, 84.0, 216.0, 548.0];
const CENTER: [f32; 4] = [230.0, 84.0, 774.0, 548.0];
const RIGHT: [f32; 4] = [1010.0, 84.0, 262.0, 548.0];
const PLAY: [f32; 4] = [8.0, 638.0, 1264.0, 46.0];
const STATUS: [f32; 4] = [8.0, 690.0, 1264.0, 22.0];
const HEAD_H: f32 = 106.0;
const EV_W: f32 = 96.0;
// Strumlines sit edge to edge, split by a dark divider line.
const GAP: f32 = 0.0;

/// Where the chart's columns are this frame.
pub(crate) struct Geo {
    pub grid: [f32; 4],
    pub ev_x: f32,
    pub lane_w: f32,
    pub ppb: f64,
    pub anchor: f32,
    /// Visible strumlines: (line, x).
    pub cols: Vec<(Line, f32)>,
}

impl Geo {
    pub fn y(&self, beat: f64, at: f64) -> f32 {
        self.anchor + ((beat - at) * self.ppb) as f32
    }
    pub fn beat(&self, y: f32, at: f64) -> f64 {
        at + (y - self.anchor) as f64 / self.ppb
    }
    pub fn cell(&self) -> f32 {
        (self.ppb / 4.0) as f32
    }
}

#[allow(dead_code)]
pub(crate) fn kind_label(k: &str) -> String {
    super::KINDS.iter().find(|x| x.0 == k).map(|x| x.2.to_owned()).unwrap_or_else(|| k.to_owned())
}

pub(crate) fn event_title(kind: &str) -> &str {
    match kind {
        "cam.focus" => "Camera focus",
        "cam.zoom" => "Camera zoom",
        "cam.bop" => "Camera bop",
        "actor.play" => "Play animation",
        "actor.change" => "Change character",
        "scroll.speed" => "Scroll speed",
        "stage.lights" => "Stage lights",
        k => k,
    }
}

fn is_cam(kind: &str) -> bool {
    kind.starts_with("cam.")
}

fn side_label(side: &str) -> &'static str {
    match side {
        "player" => "You",
        "both" => "Both",
        _ => "CPU",
    }
}

fn title_case(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn rules_name(from: &str) -> &'static str {
    match from {
        "psych" => "Psych",
        "codename" => "Codename",
        "rm" => "RM Engine",
        _ => "V-Slice",
    }
}

impl RmChartEditor {
    pub(crate) fn draw_all(&mut self, gfx: &mut Gfx, skin: &NoteSkin, registry: &SongRegistry, audio: &Audio) -> Option<Outcome> {
        self.smooth_art(gfx, skin);
        if let Some(b) = &self.bg {
            let (vw, vh) = (crate::gfx::VIEW_W, crate::gfx::VIEW_H);
            gfx.image(b.sharp, [0.0, 0.0, 640.0, 360.0], 0.0, 0.0, vw, vh, WHITE);
            if let Some(l) = b.logo {
                let (lw, lh) = gfx.texture_size(l);
                let s = 520.0 / lw.max(1.0);
                gfx.image(l, [0.0, 0.0, lw, lh], vw - 400.0, vh - 380.0, lw * s, lh * s, [1.0, 1.0, 1.0, 0.10]);
            }
        }
        let modal = !matches!(self.modal, Modal::None);
        self.g.set_live(!modal);
        let mut out = self.menu_bar(gfx, audio);
        if out.is_none() {
            out = self.toolbar(gfx, audio);
        }
        self.left_panel(gfx, skin);
        self.center(gfx, skin, audio);
        self.inspector(gfx, skin);
        self.playbar(gfx, audio);
        self.status_bar(gfx);
        if modal {
            self.draw_modal(gfx, registry, audio);
        }
        out
    }

    /// Note, receptor, hold and health icon art is drawn at a fraction of its
    /// size here: draw it through mipmapped copies so it stays smooth.
    /// Pixel art keeps its sharp texture.
    fn smooth_art(&mut self, gfx: &mut Gfx, skin: &NoteSkin) {
        let mut src = vec![];
        if !skin.hold_pixel {
            src.extend([skin.notes.texture, skin.strum.texture, skin.hold]);
        }
        src.extend(self.art);
        for icon in self.icons.values().flatten() {
            let (t, pixel) = icon.textures();
            if !pixel {
                src.extend(t);
            }
        }
        let mut pairs = vec![];
        for t in src {
            let m = *self.mips.entry(t.index()).or_insert_with(|| gfx.mipmapped(t));
            if let Some(m) = m {
                pairs.push((t, m));
            }
        }
        gfx.set_tex_override(&pairs);
    }

    fn blur(&self) -> Option<(TexId, f32, f32)> {
        self.bg.as_ref().map(|b| b.blur)
    }

    // ------------------------------------------------------------------
    // Menu bar and toolbar
    // ------------------------------------------------------------------

    fn menu_bar(&mut self, gfx: &mut Gfx, audio: &Audio) -> Option<Outcome> {
        let blur = self.blur();
        self.g.panel(gfx, MENU, blur);
        let cy = MENU[1] + MENU[3] / 2.0;
        self.g.icon(gfx, Icon::Logo, MENU[0] + 10.0, cy - 8.0, 16.0, WHITE);
        let mut x = MENU[0] + 32.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "RM Engine · Chart Editor", TEXT, true) + 16.0;
        let speeds = [0.5f32, 0.75, 1.0, 1.25, 1.5];
        let menus: Vec<(&str, Vec<MenuItem>)> = vec![
            ("File", vec![MenuItem::new("Open song…").hint("Ctrl+O"), MenuItem::new("Save").hint("Ctrl+S"), MenuItem::new("Save as…").hint("Ctrl+Shift+S"), MenuItem::new("Back to the main menu").sep()]),
            (
                "Edit",
                vec![
                    MenuItem::new("Undo").hint("Ctrl+Z").enabled(self.can_undo()),
                    MenuItem::new("Redo").hint("Ctrl+Y").enabled(self.can_redo()),
                    MenuItem::new("Cut").hint("Ctrl+X").sep(),
                    MenuItem::new("Copy").hint("Ctrl+C"),
                    MenuItem::new("Paste at the playhead").hint("Ctrl+V"),
                    MenuItem::new("Duplicate a bar later").hint("Ctrl+D"),
                    MenuItem::new("Mirror").hint("Ctrl+M"),
                    MenuItem::new("Delete").hint("Del"),
                    MenuItem::new("Select all").hint("Ctrl+A").sep(),
                    MenuItem::new("Select none").hint("Esc"),
                ],
            ),
            ("View", vec![MenuItem::new("Zoom in").hint("Ctrl+Wheel"), MenuItem::new("Zoom out"), MenuItem::new("Reset zoom"), MenuItem::new("Finer snap").hint("E").sep(), MenuItem::new("Coarser snap").hint("Q"), MenuItem::new("Show the tip").checked(self.tip).sep()]),
            (
                "Chart",
                vec![
                    MenuItem::new("Song settings…"),
                    MenuItem::new("Player options…"),
                    MenuItem::new("Game rules…"),
                    MenuItem::new("Strumlines…"),
                    MenuItem::new("Add a difficulty…").sep(),
                    MenuItem::new("Add a tempo change at the playhead"),
                ],
            ),
            ("Audio", {
                let mut v = vec![
                    MenuItem::new(if self.playing { "Pause" } else { "Play" }).hint("Space"),
                    MenuItem::new("Metronome").checked(self.metronome).sep(),
                    MenuItem::new("Hit sounds").checked(self.hitsounds),
                    MenuItem::new("Voices off").checked(self.voices_off),
                ];
                for (i, s) in speeds.iter().enumerate() {
                    let it = MenuItem::new(&format!("Speed {}×", fmt_num(*s as f64, 2))).checked((self.speed - s).abs() < 1e-3);
                    v.push(if i == 0 { it.sep() } else { it });
                }
                v
            }),
            ("Test", vec![MenuItem::new("Test from here").hint("Enter"), MenuItem::new("Test from the start").hint("Ctrl+Enter"), MenuItem::new("Test with botplay").hint("Shift+Enter")]),
            ("Help", vec![MenuItem::new("Keyboard shortcuts").hint("F1")]),
        ];
        let mut out = None;
        for (name, items) in menus {
            let w = self.g.menu_w(name);
            let r = [x, MENU[1] + 3.0, w, MENU[3] - 6.0];
            if let Some(i) = self.g.menu(gfx, &format!("menu.{name}"), r, name, items) {
                out = out.or(self.menu_action(name, i, audio));
            }
            x += w + 2.0;
        }
        // Editing Bopeebo · variation default · hard · saved 2 min ago
        let saved = match (self.dirty, self.saved_at) {
            (true, _) => "unsaved changes".to_owned(),
            (false, Some(t)) => {
                let m = t.elapsed().as_secs() / 60;
                if m == 0 {
                    "saved just now".into()
                } else {
                    format!("saved {m} min ago")
                }
            }
            (false, None) => "no changes".into(),
        };
        let parts: [(&str, bool); 6] = [("Editing ", false), (self.song.title.as_str(), true), (" · variation ", false), (self.var.as_str(), true), (" · ", false), (self.diff.as_str(), false)];
        let tail = format!(" · {saved}");
        let w: f32 = parts.iter().map(|(s, b)| self.g.measure(s, FONT, *b)).sum::<f32>() + self.g.measure(&tail, FONT, false);
        let mut tx = MENU[0] + MENU[2] - 12.0 - w;
        for (s, b) in parts {
            tx += self.g.text_mid(gfx, tx, cy, FONT, s, if b { TEXT } else { DIM }, b);
        }
        self.g.text_mid(gfx, tx, cy, FONT, &tail, if self.dirty { rgba(0xffd36b, 1.0) } else { DIM }, false);
        out
    }

    fn menu_action(&mut self, menu: &str, i: usize, audio: &Audio) -> Option<Outcome> {
        match (menu, i) {
            ("File", 0) => self.modal = Modal::Open { filter: String::new() },
            ("File", 1) => self.save(false),
            ("File", 2) => self.save(true),
            ("File", 3) => self.request_quit(),
            ("Edit", 0) => self.undo(),
            ("Edit", 1) => self.redo(),
            ("Edit", 2) => {
                self.copy();
                self.delete_selection();
            }
            ("Edit", 3) => self.copy(),
            ("Edit", 4) => self.paste(),
            ("Edit", 5) => self.duplicate_selection(),
            ("Edit", 6) => self.mirror_selection(),
            ("Edit", 7) => self.delete_selection(),
            ("Edit", 8) => self.select_all(),
            ("Edit", 9) => {
                self.sel.clear();
                self.sel_event = None;
            }
            ("View", 0) => self.zoom = (self.zoom * 1.25).min(2.5),
            ("View", 1) => self.zoom = (self.zoom / 1.25).max(0.3),
            ("View", 2) => self.zoom = 1.0,
            ("View", 3) => self.step_snap(1),
            ("View", 4) => self.step_snap(-1),
            ("View", 5) => self.tip = !self.tip,
            ("Chart", 0) => self.open_settings(0),
            ("Chart", 1) => self.open_settings(4),
            ("Chart", 2) => self.open_settings(2),
            ("Chart", 3) => self.open_settings(3),
            ("Chart", 4) => self.modal = Modal::NewDifficulty { name: String::new() },
            ("Chart", 5) => self.add_tempo_here(),
            ("Audio", 0) => self.toggle_play(audio),
            ("Audio", 1) => self.metronome = !self.metronome,
            ("Audio", 2) => self.hitsounds = !self.hitsounds,
            ("Audio", 3) => {
                self.voices_off = !self.voices_off;
                self.apply_volumes();
            }
            ("Audio", n) if (4..9).contains(&n) => {
                self.speed = [0.5, 0.75, 1.0, 1.25, 1.5][n - 4];
                if self.playing {
                    self.stop(audio);
                    self.play(audio);
                }
            }
            ("Test", 0) => return self.playtest(audio, true, false),
            ("Test", 1) => return self.playtest(audio, false, false),
            ("Test", 2) => return self.playtest(audio, true, true),
            ("Help", 0) => self.modal = Modal::Keys,
            _ => {}
        }
        None
    }

    pub(crate) fn add_tempo_here(&mut self) {
        let beat = self.snap_floor(self.beat);
        let t = self.tempo();
        let cur = t.iter().rev().find(|x| x.beat <= beat + 1e-9).cloned().or(t.first().cloned());
        let Some(mut cur) = cur else { return };
        if (cur.beat - beat).abs() < 1e-9 {
            return;
        }
        cur.beat = beat;
        let has_own = self.variation().is_some_and(|v| v.tempo.is_some());
        self.edit(|s, v, _| {
            let list = if has_own { s.variations.get_mut(v).and_then(|x| x.tempo.as_mut()) } else { Some(&mut s.tempo) };
            if let Some(l) = list {
                l.push(cur);
                l.sort_by(|a, b| a.beat.total_cmp(&b.beat));
            }
        });
        self.insp = 2;
    }

    #[allow(unused_assignments)]
    fn toolbar(&mut self, gfx: &mut Gfx, audio: &Audio) -> Option<Outcome> {
        let blur = self.blur();
        self.g.panel(gfx, TOOLS, blur);
        let y = TOOLS[1] + 5.0;
        let h = TOOLS[3] - 10.0;
        let mut x = TOOLS[0] + 8.0;
        let mut out = None;
        macro_rules! btn {
            ($id:expr, $icon:expr, $label:expr, $style:expr, $hint:expr, $on:expr, $tip:expr) => {{
                let w = self.g.button_w(Some($icon), $label, $hint);
                let r = [x, y, w, h];
                let c = self.g.button(gfx, $id, r, Some($icon), $label, $style, $hint, $on);
                self.g.tooltip($id, r, $tip);
                x += w + 6.0;
                c
            }};
        }
        let sep = |gfx: &mut Gfx, x: &mut f32| {
            gfx.rect(*x + 2.0, y + 2.0, 1.0, h - 4.0, EDGE_DIM);
            *x += 11.0;
        };
        if btn!("undo", Icon::Undo, "Undo", Btn::Normal, None, false, "Undo (Ctrl+Z)") {
            self.undo();
        }
        if btn!("redo", Icon::Redo, "Redo", Btn::Normal, None, false, "Redo (Ctrl+Y)") {
            self.redo();
        }
        sep(gfx, &mut x);
        if btn!("draw", Icon::Pencil, "Draw", Btn::Normal, Some("1"), self.tool == Tool::Draw, "Place notes and events (1)") {
            self.tool = Tool::Draw;
        }
        if btn!("select", Icon::Select, "Select", Btn::Normal, Some("2"), self.tool == Tool::Select, "Select and move: drag a box around notes (2)") {
            self.tool = Tool::Select;
        }
        if btn!("erase", Icon::Eraser, "Erase", Btn::Normal, Some("3"), self.tool == Tool::Erase, "Click notes and events to delete them (3)") {
            self.tool = Tool::Erase;
        }
        sep(gfx, &mut x);
        let cy = y + h / 2.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "Snap", DIM, false) + 6.0;
        let snaps: Vec<String> = SNAPS.iter().map(|&s| if s == 0 { "Off".into() } else { format!("1/{s}") }).collect();
        let cur = SNAPS.iter().position(|&s| s == self.snap);
        let r = [x, y, 70.0, h];
        if let Some(i) = self.g.dropdown(gfx, "snap", r, &snaps, cur, true) {
            self.snap = SNAPS[i];
        }
        self.g.tooltip("snap", r, "How finely notes snap to the beat (Q / E)");
        x += 78.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "Zoom", DIM, false) + 10.0;
        let mut z = self.zoom;
        if self.g.slider(gfx, "zoom", [x, y, 110.0, h], &mut z, 0.3, 2.5) {
            self.zoom = z;
        }
        x += 124.0;
        sep(gfx, &mut x);
        if btn!("settings", Icon::Gear, "Song settings", Btn::Normal, None, false, "Song settings: title, audio, game rules, strumlines, player options") {
            self.open_settings(0);
        }
        if btn!("open", Icon::Folder, "Open", Btn::Normal, None, false, "Open another song (Ctrl+O)") {
            self.modal = Modal::Open { filter: String::new() };
        }
        // Right side.
        let sw = self.g.button_w(Some(Icon::Save), "Save", None);
        let tw = self.g.button_w(Some(Icon::Play), "Test from here", Some("Enter"));
        let sr = [TOOLS[0] + TOOLS[2] - 8.0 - sw, y, sw, h];
        let tr = [sr[0] - 6.0 - tw, y, tw, h];
        if self.g.button(gfx, "test", tr, Some(Icon::Play), "Test from here", Btn::Pink, Some("Enter"), false) {
            out = self.playtest(audio, true, false);
        }
        self.g.tooltip("test", tr, "Play from the playhead in the game (Enter). Ctrl+Enter plays from the start; Shift+Enter with botplay.");
        if self.g.button(gfx, "save", sr, Some(Icon::Save), "Save", Btn::Primary, None, false) {
            self.save(false);
        }
        self.g.tooltip("save", sr, "Save song.json (Ctrl+S)");
        out
    }

    // ------------------------------------------------------------------
    // Left: song card, difficulties, strumlines, note kinds, tip
    // ------------------------------------------------------------------

    fn left_panel(&mut self, gfx: &mut Gfx, skin: &NoteSkin) {
        let _ = skin;
        let blur = self.blur();
        // Song card.
        let diffs: Vec<String> = self.variation().map(|v| v.difficulties.0.iter().map(|d| d.0.clone()).collect()).unwrap_or_default();
        let mut chip_rows = 1;
        {
            let mut cx = 0.0;
            for d in diffs.iter().map(String::as_str).chain(["+"]) {
                let w = if d == "+" { 30.0 } else { self.g.chip_w(d) };
                if cx + w > LEFT[2] - 24.0 {
                    chip_rows += 1;
                    cx = 0.0;
                }
                cx += w + 6.0;
            }
        }
        let song_h = 30.0 + 64.0 + chip_rows as f32 * 30.0 + 6.0;
        let sr = [LEFT[0], LEFT[1], LEFT[2], song_h];
        self.g.panel(gfx, sr, blur);
        let y = self.g.heading(gfx, sr, Icon::Note, "Song");
        let art = [sr[0] + 12.0, y + 10.0, 48.0, 48.0];
        if let Some(t) = self.art {
            let (tw, th) = gfx.texture_size(t);
            let s = th.min(tw);
            gfx.image(t, [(tw - s) / 2.0, (th - s) / 2.0, s, s], art[0], art[1], art[2], art[3], WHITE);
        }
        self.g.surface_tinted(gfx, Surf::Chip, art, 8.0, [1.0, 1.0, 1.0, 1.0]);
        let tx = art[0] + 58.0;
        let title = self.g.fit(&self.song.title, 13.5, true, LEFT[2] - 84.0);
        self.g.text_base(gfx, tx, art[1] + 15.0, 13.5, &title, TEXT, true);
        let bpm = self.tempo().first().map_or(100.0, |t| t.bpm);
        let sig = self.tempo().first().map_or([4, 4], |t| t.sig);
        let sub = format!("{} · {} BPM · {}/{}", if self.song.artist.is_empty() { "Unknown artist" } else { &self.song.artist }, fmt_num(bpm, 2), sig[0], sig[1]);
        self.g.paragraph(gfx, tx, art[1] + 19.0, LEFT[2] - 84.0, SMALL, &sub, DIM);
        let (mut cx, mut cy) = (sr[0] + 12.0, y + 66.0);
        for d in &diffs {
            let w = self.g.chip_w(d);
            if cx + w > sr[0] + sr[2] - 12.0 {
                cx = sr[0] + 12.0;
                cy += 30.0;
            }
            if self.g.chip(gfx, [cx, cy, w, 24.0], d, None, *d == self.diff) {
                let d = d.clone();
                self.set_diff(&d);
            }
            cx += w + 6.0;
        }
        if cx + 30.0 > sr[0] + sr[2] - 12.0 {
            cx = sr[0] + 12.0;
            cy += 30.0;
        }
        let pr = [cx, cy, 30.0, 24.0];
        if self.g.chip(gfx, pr, "", Some(Icon::Plus), false) {
            self.modal = Modal::NewDifficulty { name: String::new() };
        }
        self.g.tooltip("adddiff", pr, "Add a difficulty");
        // Tip.
        let tip_h = if self.tip { 86.0 } else { 0.0 };
        let lines_top = sr[1] + sr[3] + 6.0;
        let lines_bottom = LEFT[1] + LEFT[3] - if self.tip { tip_h + 6.0 } else { 0.0 };
        let lr = [LEFT[0], lines_top, LEFT[2], lines_bottom - lines_top];
        self.g.panel(gfx, lr, blur);
        let y = self.g.heading(gfx, lr, Icon::Mic, "Strumlines");
        let lines: Vec<Line> = self.variation().map(|v| v.lines.clone()).unwrap_or_default();
        let actors: HashMap<String, String> = self.variation().map(|v| v.actors.0.iter().cloned().collect()).unwrap_or_default();
        let content_h = lines.len() as f32 * 52.0 + 40.0 + 34.0 + ((KINDS.len() + 1) / 2) as f32 * 32.0 + 10.0;
        let area = [lr[0] + 6.0, y + 4.0, lr[2] - 10.0, lr[3] - (y - lr[1]) - 8.0];
        let mut yy = self.g.begin_scroll(gfx, "lines", area, content_h);
        for l in &lines {
            let r = [area[0] + 2.0, yy, area[2] - 12.0, 48.0];
            let hidden = self.hidden.contains(&l.id);
            let hot = self.g.hot(r);
            if !hidden {
                self.g.surface(gfx, Surf::ItemOn, r, 8.0);
            } else if hot {
                self.g.surface(gfx, Surf::Hover, r, 8.0);
            }
            let ch = actors.get(&l.actor).cloned().unwrap_or_default();
            if let Some(Some(icon)) = self.icons.get(&ch) {
                let (iw, _) = icon.size();
                let mul = 38.0 / iw.max(1.0);
                icon.draw_scaled(gfx, r[0] + 5.0, r[1] + 5.0, mul, Some(false));
            }
            let name = title_case(&l.id);
            self.g.text_base(gfx, r[0] + 50.0, r[1] + 20.0, FONT, &name, TEXT, true);
            let count = self.notes(&l.id).len();
            let mut sub = format!("{} · {} keys · {}", if ch.is_empty() { "nobody" } else { &ch }, l.keys, side_label(&l.side));
            if count == 0 {
                sub = format!("{} · no notes yet", if ch.is_empty() { "nobody" } else { &ch });
            }
            if !l.visible {
                sub.push_str(" · hidden in game");
            }
            let sub = self.g.fit(&sub, SMALL, false, r[2] - 80.0);
            self.g.text_base(gfx, r[0] + 50.0, r[1] + 36.0, SMALL, &sub, DIM, false);
            let er = [r[0] + r[2] - 26.0, r[1] + 14.0, 20.0, 20.0];
            self.g.icon(gfx, Icon::Eye, er[0] + 2.0, er[1] + 2.0, 16.0, [1.0, 1.0, 1.0, if hidden { 0.3 } else { 0.75 }]);
            self.g.tooltip(&format!("eye.{}", l.id), er, if hidden { "Show this strumline in the editor" } else { "Hide this strumline in the editor" });
            if self.g.clicked(er) || self.g.clicked(r) {
                if hidden {
                    self.hidden.remove(&l.id);
                } else {
                    self.hidden.insert(l.id.clone());
                }
            }
            yy += 52.0;
        }
        let ar = [area[0] + 2.0, yy + 2.0, area[2] - 12.0, 28.0];
        if self.g.button(gfx, "addline", ar, Some(Icon::Plus), "Add strumline", Btn::Normal, None, false) {
            self.add_line();
        }
        self.g.tooltip("addline", ar, "Add a strumline: duets, extra singers, more keys");
        yy += 40.0;
        yy = self.g.group(gfx, area[0] + 2.0, yy, area[2] - 12.0, "Note kind");
        let cw = (area[2] - 18.0) / 2.0;
        for (i, (k, icon, label)) in KINDS.iter().enumerate() {
            let r = [area[0] + 2.0 + (i % 2) as f32 * (cw + 6.0), yy + (i / 2) as f32 * 32.0, cw, 27.0];
            let on = self.kind == *k;
            let hot = self.g.hot(r);
            if self.g.clicked(r) {
                self.kind = (*k).to_owned();
            }
            self.g.surface(gfx, if on { Surf::ItemOn } else if hot { Surf::Hover } else { Surf::Item }, r, 7.0);
            self.g.icon(gfx, *icon, r[0] + 8.0, r[1] + 6.5, 14.0, WHITE);
            self.g.text_mid(gfx, r[0] + 28.0, r[1] + r[3] / 2.0, FONT, label, TEXT, false);
        }
        self.g.end_scroll(gfx);
        if self.tip {
            let tr = [LEFT[0], LEFT[1] + LEFT[3] - tip_h, LEFT[2], tip_h];
            self.g.surface(gfx, Surf::Tip, tr, 10.0);
            self.g.text_base(gfx, tr[0] + 12.0, tr[1] + 20.0, FONT, "New here?", TEXT, true);
            self.g.paragraph(gfx, tr[0] + 12.0, tr[1] + 24.0, tr[2] - 24.0, 11.0, "Click a lane to place a note, drag down to make it a hold, right-click to delete. Press **Space** to listen, **Enter** to play it.", TEXT);
            let xr = [tr[0] + tr[2] - 24.0, tr[1] + 6.0, 18.0, 18.0];
            self.g.icon(gfx, Icon::Close, xr[0] + 3.0, xr[1] + 3.0, 12.0, [1.0, 1.0, 1.0, 0.75]);
            if self.g.clicked(xr) {
                self.tip = false;
            }
        }
    }

    fn add_line(&mut self) {
        let n = self.variation().map_or(0, |v| v.lines.len());
        let id = format!("line{}", n + 1);
        let id2 = id.clone();
        self.edit(|s, v, _| {
            if let Some(var) = s.variations.get_mut(v) {
                var.lines.push(Line { id: id2, keys: 4, actor: "spectator".into(), side: "cpu".into(), visible: true });
            }
        });
        self.open_settings(3);
    }

    // ------------------------------------------------------------------
    // The chart
    // ------------------------------------------------------------------

    pub(crate) fn geo(&self) -> Geo {
        let lines: Vec<Line> = self.variation().map(|v| v.lines.iter().filter(|l| !self.hidden.contains(&l.id)).cloned().collect()).unwrap_or_default();
        let keys: u32 = lines.iter().map(|l| l.keys.max(1)).sum();
        let avail = CENTER[2] - 56.0 - EV_W - GAP * lines.len() as f32;
        let lane_w = (avail / keys.max(1) as f32).clamp(14.0, 40.0).floor();
        let total = EV_W + lines.iter().map(|l| GAP + l.keys.max(1) as f32 * lane_w).sum::<f32>();
        let ev_x = (CENTER[0] + (CENTER[2] - total) / 2.0 + 14.0).floor();
        let mut x = ev_x + EV_W + GAP;
        let mut cols = vec![];
        for l in lines {
            let w = l.keys.max(1) as f32 * lane_w;
            cols.push((l, x));
            x += w + GAP;
        }
        let grid = [CENTER[0] + 1.0, CENTER[1] + HEAD_H, CENTER[2] - 2.0, CENTER[3] - HEAD_H - 1.0];
        Geo { grid, ev_x, lane_w, ppb: (lane_w * 4.0 * self.zoom) as f64, anchor: grid[1] + 6.0, cols }
    }

    fn center(&mut self, gfx: &mut Gfx, skin: &NoteSkin, audio: &Audio) {
        let blur = self.blur();
        self.g.panel(gfx, CENTER, blur);
        let geo = self.geo();
        let actors: HashMap<String, String> = self.variation().map(|v| v.actors.0.iter().cloned().collect()).unwrap_or_default();
        // Headers.
        let hy = CENTER[1] + 10.0;
        let ecx = geo.ev_x + EV_W / 2.0;
        let w = self.g.measure("Events", FONT, true) + 20.0;
        self.g.icon(gfx, Icon::Flag, ecx - w / 2.0, hy + 10.0, 14.0, WHITE);
        self.g.text_mid(gfx, ecx - w / 2.0 + 20.0, hy + 17.0, FONT, "Events", TEXT, true);
        let sub = "camera, animations…";
        let sw = self.g.measure(sub, SMALL, false);
        self.g.text_mid(gfx, ecx - sw / 2.0, hy + 40.0, SMALL, sub, DIM, false);
        for (l, x) in &geo.cols {
            let lw = l.keys.max(1) as f32 * geo.lane_w;
            let cx = x + lw / 2.0;
            let ch = actors.get(&l.actor).cloned().unwrap_or_default();
            let name = title_case(&l.id);
            let nw = self.g.measure(&name, FONT, true) + 38.0;
            if let Some(Some(icon)) = self.icons.get(&ch) {
                let (iw, _) = icon.size();
                icon.draw_scaled(gfx, cx - nw / 2.0, hy, 32.0 / iw.max(1.0), Some(false));
            }
            self.g.text_mid(gfx, cx - nw / 2.0 + 38.0, hy + 17.0, FONT, &name, TEXT, true);
            let cw = self.g.measure(&ch, SMALL, false);
            self.g.text_mid(gfx, cx - cw / 2.0, hy + 40.0, SMALL, &ch, DIM, false);
            // Receptors below the names, each sized from its own frame so it
            // stays inside its lane with a gap.
            // Full lane-width receptors, below the names.
            let scale = geo.lane_w / skin.strum_size.0.max(1.0) * 0.95;
            for k in 0..l.keys.max(1) {
                let rcx = x + (k as f32 + 0.5) * geo.lane_w;
                if let Some(f) = skin.statics[k as usize % 4].frames.first().copied() {
                    skin.strum.draw_centered(gfx, f, rcx, hy + 74.0, scale, [1.0, 1.0, 1.0, 0.95]);
                }
            }
        }
        gfx.rect(CENTER[0] + 1.0, CENTER[1] + HEAD_H - 1.0, CENTER[2] - 2.0, 1.0, EDGE_DIM);
        self.g.push_clip(gfx, geo.grid);
        self.draw_grid(gfx, skin, &geo);
        self.g.pop_clip(gfx);
        self.grid_input(&geo, audio);
    }

    fn draw_grid(&mut self, gfx: &mut Gfx, skin: &NoteSkin, geo: &Geo) {
        let tempo = self.tempo();
        let map = TempoMap::new(&tempo);
        let at = self.beat;
        let cell = geo.cell();
        let g = geo.grid;
        let b0 = geo.beat(g[1], at).max(0.0);
        let b1 = geo.beat(g[1] + g[3], at).min(self.song_beats() + 0.001);
        let r0 = (b0 * 4.0).floor() as i64;
        let r1 = (b1 * 4.0).ceil() as i64;
        let top = geo.y(0.0, at).max(g[1]);
        let bottom = geo.y(self.song_beats(), at).min(g[1] + g[3]);
        // Events column: one-step rows.
        for r in r0..r1 {
            let y = geo.y(r as f64 / 4.0, at);
            let c = if r % 2 == 0 { rgba(0x4e3a56, 0.80) } else { rgba(0x34263c, 0.80) };
            gfx.rect(geo.ev_x, y, EV_W, cell, c);
        }
        gfx.rect(geo.ev_x - 2.0, top, 2.0, bottom - top, [0.0, 0.0, 0.0, 0.35]);
        gfx.rect(geo.ev_x + EV_W, top, 2.0, bottom - top, [0.0, 0.0, 0.0, 0.35]);
        // Note columns: V-Slice's checkerboard, then the waveform.
        for (l, x) in &geo.cols {
            let keys = l.keys.max(1);
            let lw = keys as f32 * geo.lane_w;
            for r in r0..r1 {
                let y = geo.y(r as f64 / 4.0, at);
                for k in 0..keys {
                    let c = if (r + k as i64) % 2 == 0 { rgba(0x464652, 0.78) } else { rgba(0x2e2e3a, 0.78) };
                    gfx.rect(x + k as f32 * geo.lane_w, y, geo.lane_w, cell, c);
                }
            }
            gfx.rect(x - 2.0, top, 2.0, bottom - top, [0.0, 0.0, 0.0, 0.35]);
            gfx.rect(x + lw, top, 2.0, bottom - top, [0.0, 0.0, 0.0, 0.35]);
            gfx.rect(x - 0.5, top, 1.0, bottom - top, EDGE_DIM);
            gfx.rect(x + lw - 0.5, top, 1.0, bottom - top, EDGE_DIM);
            // The strumline's own voices.
            let (wave, col) = match l.actor.as_str() {
                "player" => (self.waves[0].as_ref(), rgba(0x31b0d1, 0.34)),
                "opponent" if !self.one_voice => (self.waves[1].as_ref(), rgba(0xaf66ce, 0.34)),
                _ => (None, [0.0; 4]),
            };
            if let Some(w) = wave {
                let step = 3.0;
                let mut y = top;
                while y < bottom {
                    let ba = geo.beat(y, at);
                    let bb = geo.beat(y + step, at);
                    if let Some((lo, hi)) = w.range(map.ms(ba) / 1000.0, map.ms(bb) / 1000.0) {
                        let a = lo.abs().max(hi.abs()).min(1.0);
                        let half = a * lw * 0.46;
                        gfx.rect(x + lw / 2.0 - half, y, half * 2.0, step, col);
                    }
                    y += step;
                }
            } else if l.actor == "opponent" && self.one_voice {
                let mut b = (b0 / 4.0).floor() * 4.0 + 1.0;
                while b < b1 {
                    let label = "No voices (on Player)";
                    let tw = self.g.measure(label, SMALL, false) + 16.0;
                    let pr = [x + lw / 2.0 - tw / 2.0, geo.y(b, at), tw, 18.0];
                    self.g.surface_tinted(gfx, Surf::Solid, pr, 9.0, [0.0, 0.0, 0.0, 0.55]);
                    self.g.text_center(gfx, pr, SMALL, label, TEXT, false);
                    b += 4.0;
                }
            }
        }
        // Beat and bar dividers, snap guides.
        let span_x0 = geo.ev_x - 2.0;
        let span_x1 = geo.cols.last().map_or(geo.ev_x + EV_W, |(l, x)| x + l.keys.max(1) as f32 * geo.lane_w) + 2.0;
        let draw_row = |gfx: &mut Gfx, y: f32, h: f32, c: [f32; 4]| {
            gfx.rect(geo.ev_x, y, EV_W, h, c);
            for (l, x) in &geo.cols {
                gfx.rect(*x, y, l.keys.max(1) as f32 * geo.lane_w, h, c);
            }
        };
        if self.snap > 16 {
            let st = self.snap_step();
            let mut b = (b0 / st).floor() * st;
            while b < b1 {
                if ((b * 4.0) - (b * 4.0).round()).abs() > 1e-6 {
                    let y = geo.y(b, at);
                    for (l, x) in &geo.cols {
                        let lw = l.keys.max(1) as f32 * geo.lane_w;
                        let mut dx = 0.0;
                        while dx < lw {
                            gfx.rect(x + dx, y, 3.0, 1.0, [1.0, 1.0, 1.0, 0.12]);
                            dx += 6.0;
                        }
                    }
                }
                b += st;
            }
        }
        let mut b = b0.floor();
        while b <= b1 + 1e-9 {
            let y = geo.y(b, at);
            let bar = self.bar_len(b);
            if ((b / bar) - (b / bar).round()).abs() < 1e-6 {
                self.g.glow(gfx, [span_x0, y - 1.0, span_x1 - span_x0, 2.0], 5.0, rgba(0x4fb3ff, 0.25));
                draw_row(gfx, y - 2.0, 4.0, rgba(0x0a0a0f, 1.0));
                let n = format!("{}", (b / bar).round() as i64 + 1);
                let nw = self.g.measure(&n, SMALL, false);
                self.g.text_mid(gfx, geo.ev_x - 10.0 - nw, y, SMALL, &n, DIM, false);
            } else {
                draw_row(gfx, y - 1.0, 2.0, [0.0, 0.0, 0.0, 0.65]);
            }
            b += 1.0;
        }
        // Events.
        let events: Vec<(usize, f64, String)> = self.events().iter().enumerate().filter(|(_, e)| e.beat >= b0 - 1.0 && e.beat <= b1).map(|(i, e)| (i, e.beat, e.kind.clone())).collect();
        // Events on the same beat share its row side by side.
        let mut slot: HashMap<i64, (usize, usize)> = HashMap::new();
        for (_, eb, _) in &events {
            slot.entry((eb * 1000.0).round() as i64).or_insert((0, 0)).1 += 1;
        }
        for (i, eb, kind) in events {
            let y = geo.y(eb, at);
            let h = cell.min(22.0);
            let (n, of) = {
                let e = slot.get_mut(&((eb * 1000.0).round() as i64)).expect("counted");
                e.0 += 1;
                (e.0 - 1, e.1)
            };
            let w = (EV_W - 8.0 - 3.0 * (of as f32 - 1.0)) / of as f32;
            let r = [geo.ev_x + 4.0 + n as f32 * (w + 3.0), y + (cell - h) / 2.0, w, h];
            let sel = self.sel_event == Some(i);
            if sel {
                self.g.glow(gfx, r, 6.0, [1.0, 1.0, 1.0, 0.6]);
            }
            self.g.surface(gfx, if is_cam(&kind) { Surf::CamPill } else { Surf::EventPill }, r, 6.0);
            let ic = if is_cam(&kind) { Icon::Camera } else { Icon::Flag };
            let tc = if is_cam(&kind) { rgba(0x03253f, 1.0) } else { rgba(0x3a2300, 1.0) };
            self.g.icon(gfx, ic, r[0] + 5.0, r[1] + h / 2.0 - 6.0, 12.0, tc);
            let label = self.g.fit(&kind, 10.0, true, r[2] - 26.0);
            self.g.text_mid(gfx, r[0] + 21.0, r[1] + h / 2.0, 10.0, &label, tc, true);
            self.g.tooltip(&format!("ev{i}"), r, event_title(&kind));
            if sel {
                self.g.surface_tinted(gfx, Surf::Chip, [r[0] - 1.0, r[1] - 1.0, r[2] + 2.0, r[3] + 2.0], 7.0, [1.0, 1.0, 1.0, 1.0]);
            }
        }
        // Notes: holds first, then heads.
        let sel: HashSet<(String, usize)> = self.sel.iter().cloned().collect();
        for (l, x) in &geo.cols {
            let notes: Vec<(usize, Note)> = self.notes(&l.id).iter().cloned().enumerate().filter(|(_, n)| n.beat + n.length >= b0 - 0.5 && n.beat <= b1 + 0.5).collect();
            for (_, n) in &notes {
                if n.length > 0.0 {
                    let lane = n.lane.min(l.keys.max(1) - 1);
                    let cx = x + (lane as f32 + 0.5) * geo.lane_w;
                    let y0 = geo.y(n.beat, at) + cell / 2.0;
                    let len = (n.length * geo.ppb) as f32;
                    draw_hold(gfx, skin, lane as usize % 4, cx, y0, len, geo.lane_w * 0.36, kind_alpha(n));
                }
            }
            for (i, n) in &notes {
                let lane = n.lane.min(l.keys.max(1) - 1);
                let r = [x + lane as f32 * geo.lane_w, geo.y(n.beat, at), geo.lane_w, cell];
                let is_sel = sel.contains(&(l.id.clone(), *i));
                self.draw_note(gfx, skin, lane as usize % 4, r, n.kind.as_deref(), is_sel, 1.0);
            }
        }
        // Ghost of the note a click would place.
        if self.tool == Tool::Draw && matches!(self.drag, Drag::None) && self.g.hot(geo.grid) && self.g.is_live() {
            let m = self.g.input.mouse;
            if let Some((li, lane)) = col_at(geo, m.0) {
                let (l, x) = &geo.cols[li];
                let b = self.snap_floor(geo.beat(m.1, at));
                if self.note_at(geo, m).is_none() && b <= self.song_beats() {
                    let r = [x + lane as f32 * geo.lane_w, geo.y(b, at), geo.lane_w, cell];
                    let _ = l;
                    let k = if self.kind.is_empty() { None } else { Some(self.kind.clone()) };
                    self.draw_note(gfx, skin, lane as usize % 4, r, k.as_deref(), false, 0.45);
                }
            }
        }
        // Box selection.
        if let Drag::Box { x0, b0, .. } = self.drag {
            let m = self.g.input.mouse;
            let y0 = geo.y(b0, at);
            let r = [x0.min(m.0), y0.min(m.1), (m.0 - x0).abs(), (m.1 - y0).abs()];
            gfx.rect(r[0], r[1], r[2], r[3], rgba(0x4fb3ff, 0.18));
            for e in [[r[0], r[1], r[2], 1.0], [r[0], r[1] + r[3] - 1.0, r[2], 1.0], [r[0], r[1], 1.0, r[3]], [r[0] + r[2] - 1.0, r[1], 1.0, r[3]]] {
                gfx.rect(e[0], e[1], e[2], e[3], ACCENT);
            }
        }
        // Playhead.
        let y = geo.anchor;
        let x0 = span_x0 - 40.0;
        let x1 = span_x1 + 40.0;
        self.g.glow(gfx, [x0 + 30.0, y - 1.5, x1 - x0 - 60.0, 3.0], 6.0, rgba(0xff4fa3, 0.6));
        gfx.rect(x0 + 20.0, y - 1.5, x1 - x0 - 40.0, 3.0, ACCENT2);
        let label = format!("beat {:.2}", self.beat);
        let lw = self.g.measure(&label, SMALL, false) + 10.0;
        let lr = [span_x0 - lw - 4.0, y - 9.0, lw, 17.0];
        self.g.surface_tinted(gfx, Surf::Solid, lr, 4.0, ACCENT2);
        self.g.text_center(gfx, lr, SMALL, &label, WHITE, false);
    }

    /// A note head filling cell `r` (V-Slice: the note sits inside its step's square).
    fn draw_note(&mut self, gfx: &mut Gfx, skin: &NoteSkin, lane: usize, r: [f32; 4], kind: Option<&str>, sel: bool, alpha: f32) {
        let fi = skin.note_frames[lane % 4];
        let Some(fr) = skin.notes.frames.get(fi) else { return };
        let fw = if fr.frame_w > 0.0 { fr.frame_w } else { fr.w };
        let fh = if fr.frame_h > 0.0 { fr.frame_h } else { fr.h };
        let size = (r[2] - 2.0).min(r[3]).max(4.0);
        let sc = size / fw.max(fh).max(1.0);
        let (cx, cy) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let hurt = kind.is_some_and(|k| k.to_ascii_lowercase().contains("hurt"));
        if sel {
            self.g.glow(gfx, [cx - size / 2.0, cy - size / 2.0, size, size], 9.0, rgba(0x4fb3ff, 0.9 * alpha));
            self.g.glow(gfx, [cx - size / 2.0 + 3.0, cy - size / 2.0 + 3.0, size - 6.0, size - 6.0], 5.0, [1.0, 1.0, 1.0, 0.9 * alpha]);
        }
        if hurt {
            self.g.glow(gfx, [cx - size / 3.0, cy - size / 3.0, size / 1.5, size / 1.5], 6.0, [1.0, 0.2, 0.2, 0.6 * alpha]);
        }
        let col = if hurt { [0.5, 0.42, 0.42, alpha] } else { [1.0, 1.0, 1.0, alpha] };
        skin.notes.draw_centered(gfx, fi, cx, cy, sc, col);
        let Some(k) = kind.filter(|k| !k.is_empty()) else { return };
        let (text, icon) = match k {
            "alt" => ("ALT", None),
            "spectator" => ("GF", None),
            "bomb" => ("", Some(Icon::Bomb)),
            "no_anim" => ("", Some(Icon::NoAnim)),
            k if k.to_ascii_lowercase().contains("hurt") => ("", Some(Icon::Hurt)),
            _ => ("", None),
        };
        let custom: String = if text.is_empty() && icon.is_none() { k.chars().filter(|c| c.is_alphanumeric()).take(3).collect::<String>().to_uppercase() } else { text.to_owned() };
        let tw = if icon.is_some() { 13.0 } else { self.g.measure(&custom, 8.5, true) + 7.0 };
        let tr = [r[0] + r[2] - tw + 3.0, r[1] + r[3] - 10.0, tw, 13.0];
        self.g.surface_tinted(gfx, Surf::Solid, tr, 4.0, [0.07, 0.07, 0.07, alpha]);
        self.g.surface_tinted(gfx, Surf::Chip, tr, 4.0, [1.0, 1.0, 1.0, alpha * 3.0]);
        match icon {
            Some(i) => self.g.icon(gfx, i, tr[0] + 2.0, tr[1] + 2.0, 9.0, [1.0, 1.0, 1.0, alpha]),
            None => self.g.text_center(gfx, tr, 8.5, &custom, [1.0, 1.0, 1.0, alpha], true),
        }
    }

    /// The note under the mouse: (line id, index).
    pub(crate) fn note_at(&self, geo: &Geo, m: (f32, f32)) -> Option<(String, usize)> {
        let (li, lane) = col_at(geo, m.0)?;
        let l = &geo.cols[li].0;
        let cell = geo.cell();
        let mut best = None;
        for (i, n) in self.notes(&l.id).iter().enumerate() {
            if n.lane.min(l.keys.max(1) - 1) != lane {
                continue;
            }
            let y = geo.y(n.beat, self.beat);
            let tail = (n.length * geo.ppb) as f32;
            if m.1 >= y && m.1 < y + cell.max(cell / 2.0 + tail) {
                best = Some((l.id.clone(), i));
                if m.1 < y + cell {
                    break;
                }
            }
        }
        best
    }

    fn event_at(&self, geo: &Geo, m: (f32, f32)) -> Option<usize> {
        if m.0 < geo.ev_x || m.0 >= geo.ev_x + EV_W {
            return None;
        }
        let cell = geo.cell();
        let hits: Vec<usize> = self
            .events()
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let y = geo.y(e.beat, self.beat);
                m.1 >= y && m.1 < y + cell.max(10.0)
            })
            .map(|(i, _)| i)
            .collect();
        // Same-beat events sit side by side, in list order.
        let first = *hits.first()?;
        let row: Vec<usize> = self.events().iter().enumerate().filter(|(_, e)| ((e.beat - self.events()[first].beat) * 1000.0).round() == 0.0).map(|(i, _)| i).collect();
        let w = (EV_W - 8.0) / row.len().max(1) as f32;
        let n = (((m.0 - geo.ev_x - 4.0) / w).floor().max(0.0) as usize).min(row.len() - 1);
        Some(row[n])
    }

    fn grid_input(&mut self, geo: &Geo, audio: &Audio) {
        let m = self.g.input.mouse;
        let at = self.beat;
        // Wheel: scroll; Ctrl zooms.
        let w = self.g.wheel_over(geo.grid);
        if w != 0.0 {
            if self.g.input.ctrl {
                self.zoom = (self.zoom * if w > 0.0 { 1.15 } else { 1.0 / 1.15 }).clamp(0.3, 2.5);
            } else {
                let step = if self.g.input.shift { 4.0 } else { 0.5 } / self.zoom as f64;
                let b = self.beat - w as f64 * step;
                self.seek(b, audio);
            }
        }
        let hot = self.g.hot(geo.grid);
        let mb = geo.beat(m.1, at);
        if hot && !self.g.taken && self.g.input.pressed[1] {
            self.g.taken = true;
            if let Some(n) = self.note_at(geo, m) {
                self.delete_notes(&[n]);
            } else if let Some(e) = self.event_at(geo, m) {
                self.sel_event = Some(e);
                self.sel.clear();
                self.delete_selection();
            }
        }
        if hot && !self.g.taken && self.g.input.pressed[0] {
            self.g.taken = true;
            let shift = self.g.input.shift;
            if m.0 >= geo.ev_x && m.0 < geo.ev_x + EV_W {
                if let Some(e) = self.event_at(geo, m) {
                    if self.tool == Tool::Erase {
                        self.sel_event = Some(e);
                        self.delete_selection();
                    } else {
                        self.sel_event = Some(e);
                        self.sel.clear();
                        self.insp = 1;
                        let orig = self.events()[e].beat;
                        self.drag = Drag::Event { idx: e, beat0: mb, orig, moved: false };
                    }
                } else if self.tool == Tool::Draw && mb >= 0.0 && mb <= self.song_beats() {
                    let b = self.snap_floor(mb);
                    let k = self.event_kind.clone();
                    self.add_event(b, &k);
                }
            } else if let Some((li, lane)) = col_at(geo, m.0) {
                let line = geo.cols[li].0.id.clone();
                match self.note_at(geo, m) {
                    Some(n) if self.tool == Tool::Erase => self.delete_notes(&[n]),
                    Some(n) => {
                        if shift {
                            if let Some(p) = self.sel.iter().position(|s| *s == n) {
                                self.sel.remove(p);
                            } else {
                                self.sel.push(n.clone());
                            }
                        } else if !self.sel.contains(&n) {
                            self.sel = vec![n.clone()];
                        }
                        self.sel_event = None;
                        self.insp = 0;
                        let orig: Vec<(usize, f64, u32)> = self.sel.iter().filter(|s| s.0 == line).filter_map(|(_, i)| self.notes(&line).get(*i).map(|x| (*i, x.beat, x.lane))).collect();
                        self.drag = Drag::Move { beat0: mb, lane0: lane as i32, line, orig, moved: false };
                    }
                    None if self.tool == Tool::Draw => {
                        if mb >= 0.0 && mb <= self.song_beats() {
                            let b = self.snap_floor(mb);
                            let idx = self.place_note(&line, b, lane);
                            self.insp = 0;
                            self.drag = Drag::Hold { line, idx };
                        }
                    }
                    None => {
                        if !shift {
                            self.sel.clear();
                        }
                        self.sel_event = None;
                        self.drag = Drag::Box { x0: m.0, b0: mb, add: shift };
                    }
                }
            } else {
                self.sel.clear();
                self.sel_event = None;
                if self.tool != Tool::Erase {
                    self.drag = Drag::Box { x0: m.0, b0: mb, add: shift };
                }
            }
        }
        if hot {
            self.g.cursor = match self.tool {
                Tool::Draw => winit::window::CursorIcon::Crosshair,
                Tool::Select => winit::window::CursorIcon::Default,
                Tool::Erase => winit::window::CursorIcon::NotAllowed,
            };
        }
        // Drags.
        let down = self.g.input.down[0];
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.drag = match drag {
            Drag::Hold { line, idx } if down => {
                let start = self.notes(&line).get(idx).map_or(0.0, |n| n.beat);
                let len = (self.snap_floor(mb) - start).max(0.0);
                let (v, d) = (self.var.clone(), self.diff.clone());
                if let Some(n) = Self::notes_mut(&mut self.song, &v, &d, &line).and_then(|n| n.get_mut(idx)) {
                    n.length = len;
                }
                Drag::Hold { line, idx }
            }
            Drag::Move { beat0, lane0, line, orig, moved } if down => {
                let st = self.snap_step();
                let db = ((mb - beat0) / st).round() * st;
                let lane_now = col_at(geo, m.0).filter(|(li, _)| geo.cols[*li].0.id == line).map_or(lane0, |(_, l)| l as i32);
                let dl = lane_now - lane0;
                let mut moved = moved;
                if db != 0.0 || dl != 0 {
                    if !moved {
                        self.checkpoint();
                        moved = true;
                    }
                }
                if moved {
                    let keys = geo.cols.iter().find(|c| c.0.id == line).map_or(4, |c| c.0.keys.max(1)) as i32;
                    let (v, d) = (self.var.clone(), self.diff.clone());
                    if let Some(list) = Self::notes_mut(&mut self.song, &v, &d, &line) {
                        for (i, b, l) in &orig {
                            if let Some(n) = list.get_mut(*i) {
                                n.beat = (b + db).max(0.0);
                                n.lane = (*l as i32 + dl).clamp(0, keys - 1) as u32;
                            }
                        }
                    }
                }
                Drag::Move { beat0, lane0, line, orig, moved }
            }
            Drag::Event { idx, beat0, orig, moved } if down => {
                let st = self.snap_step();
                let db = ((mb - beat0) / st).round() * st;
                let mut moved = moved;
                if db != 0.0 && !moved {
                    self.checkpoint();
                    moved = true;
                }
                if moved {
                    if let Some(e) = self.song.variations.get_mut(&self.var).and_then(|v| v.events.get_mut(idx)) {
                        e.beat = (orig + db).max(0.0);
                    }
                }
                Drag::Event { idx, beat0, orig, moved }
            }
            Drag::Box { x0, b0, add } if down => Drag::Box { x0, b0, add },
            Drag::Box { x0, b0, add } => {
                // Released: pick the notes in the box.
                let (xa, xb) = (x0.min(m.0), x0.max(m.0));
                let (ba, bb) = (b0.min(mb), b0.max(mb));
                if !add {
                    self.sel.clear();
                }
                let cell_b = 0.25 / self.zoom as f64;
                for (l, x) in &geo.cols {
                    let list = self.notes(&l.id).to_vec();
                    for (i, n) in list.iter().enumerate() {
                        let nx = x + (n.lane.min(l.keys.max(1) - 1) as f32 + 0.5) * geo.lane_w;
                        if nx >= xa && nx <= xb && n.beat + cell_b >= ba && n.beat <= bb {
                            let key = (l.id.clone(), i);
                            if !self.sel.contains(&key) {
                                self.sel.push(key);
                            }
                        }
                    }
                }
                Drag::None
            }
            Drag::Scrub if down => Drag::Scrub,
            _ => Drag::None,
        };
    }

    // ------------------------------------------------------------------
    // Inspector
    // ------------------------------------------------------------------

    fn inspector(&mut self, gfx: &mut Gfx, skin: &NoteSkin) {
        let blur = self.blur();
        self.g.panel(gfx, RIGHT, blur);
        let tr = [RIGHT[0] + 8.0, RIGHT[1] + 8.0, RIGHT[2] - 16.0, 28.0];
        if let Some(i) = self.g.tabs(gfx, tr, &["Selection", "Events", "Song"], self.insp) {
            self.insp = i;
        }
        let area = [RIGHT[0] + 10.0, tr[1] + tr[3] + 10.0, RIGHT[2] - 14.0, RIGHT[3] - (tr[3] + 26.0)];
        let content = self.inspector_height(area[2] - 14.0);
        let y = self.g.begin_scroll(gfx, "insp", area, content);
        let w = area[2] - 14.0;
        match self.insp {
            0 => self.insp_selection(gfx, skin, area[0], y, w),
            1 => self.insp_events(gfx, area[0], y, w),
            _ => self.insp_song(gfx, area[0], y, w),
        };
        self.g.end_scroll(gfx);
    }

    fn inspector_height(&self, w: f32) -> f32 {
        match self.insp {
            0 if self.sel.is_empty() => 200.0,
            0 => 400.0,
            1 => 150.0 + self.g.paragraph_h(w, 11.0, "Events change the camera, characters and more as the song plays. Click one in the Events column, or add one at the playhead.") + if self.sel_event.is_some() { 300.0 } else { 40.0 },
            _ => 696.0 + self.tempo().len() as f32 * 30.0,
        }
    }

    /// A form row: label on the left; returns the field's rect.
    fn row(&self, gfx: &mut Gfx, x: f32, y: f32, w: f32, label: &str) -> [f32; 4] {
        self.g.text_mid(gfx, x, y + 13.0, FONT, label, DIM, false);
        [x + 86.0, y, w - 86.0, 26.0]
    }

    fn insp_selection(&mut self, gfx: &mut Gfx, skin: &NoteSkin, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y;
        let kinds: Vec<String> = KINDS.iter().map(|k| k.2.to_owned()).collect();
        if self.sel.is_empty() {
            y += self.g.paragraph(gfx, x, y, w, 11.0, "Nothing selected. Click a note to edit it, or **Shift+click** to pick several.", DIM) + 10.0;
            y = self.g.group(gfx, x, y, w, "Placing notes");
            let r = self.row(gfx, x, y, w, "Next note");
            let cur = KINDS.iter().position(|k| k.0 == self.kind);
            if let Some(i) = self.g.dropdown(gfx, "nextkind", r, &kinds, cur, true) {
                self.kind = KINDS[i].0.to_owned();
            }
            y += 34.0;
            let r = self.row(gfx, x, y, w, "Hold length");
            let mut h = self.hold_default;
            if self.g.number(gfx, "holddef", [r[0], r[1], 70.0, r[3]], &mut h, 0.25, 3, 0.0, 64.0) {
                self.hold_default = h;
            }
            y += 34.0;
            y += self.g.paragraph(gfx, x, y, w, 11.0, "Tip: drag down after clicking to draw a hold.", DIM);
            return y;
        }
        let Some((line, idx)) = self.sel.first().cloned() else { return y };
        let Some(n) = self.notes(&line).get(idx).cloned() else { return y };
        let lines: Vec<Line> = self.variation().map(|v| v.lines.clone()).unwrap_or_default();
        let names: Vec<String> = lines.iter().map(|l| title_case(&l.id)).collect();
        let r = self.row(gfx, x, y, w, "Strumline");
        let cur = lines.iter().position(|l| l.id == line);
        if let Some(i) = self.g.dropdown(gfx, "selline", r, &names, cur, true) {
            self.move_selection_to(&lines[i].id);
        }
        y += 34.0;
        let r = self.row(gfx, x, y, w, "Beat");
        let mut b = n.beat;
        if self.g.number(gfx, "selbeat", [r[0], r[1], 80.0, r[3]], &mut b, self.snap_step(), 4, 0.0, 1e6) {
            let d = b - n.beat;
            self.edit_selected(move |x| x.beat = (x.beat + d).max(0.0));
        }
        y += 34.0;
        self.g.text_mid(gfx, x, y + 16.0, FONT, "Lane", DIM, false);
        let keys = lines.iter().find(|l| l.id == line).map_or(4, |l| l.keys.max(1));
        let sz = ((w - 86.0) / keys as f32 - 4.0).min(32.0);
        for k in 0..keys {
            let r = [x + 86.0 + k as f32 * (sz + 4.0), y, sz, sz];
            let on = k == n.lane;
            if self.g.clicked(r) {
                self.edit_selected(move |x| x.lane = k);
            }
            let fi = skin.note_frames[k as usize % 4];
            if let Some(fr) = skin.notes.frames.get(fi) {
                let fw = if fr.frame_w > 0.0 { fr.frame_w } else { fr.w };
                if on {
                    self.g.glow(gfx, [r[0] + 4.0, r[1] + 4.0, sz - 8.0, sz - 8.0], 6.0, [1.0, 1.0, 1.0, 0.7]);
                }
                skin.notes.draw_centered(gfx, fi, r[0] + sz / 2.0, r[1] + sz / 2.0, sz / fw.max(1.0), [1.0, 1.0, 1.0, if on { 1.0 } else { 0.35 }]);
            }
        }
        y += sz + 8.0;
        let r = self.row(gfx, x, y, w, "Hold");
        let mut h = n.length;
        if self.g.number(gfx, "sellen", [r[0], r[1], 80.0, r[3]], &mut h, self.snap_step(), 4, 0.0, 1e4) {
            self.edit_selected(move |x| x.length = h);
        }
        y += 34.0;
        let r = self.row(gfx, x, y, w, "Kind");
        let mut kind_items = kinds.clone();
        let nk = n.kind.clone().unwrap_or_default();
        let cur = match KINDS.iter().position(|k| k.0 == nk) {
            Some(i) => Some(i),
            None => {
                kind_items.push(nk.clone());
                Some(kind_items.len() - 1)
            }
        };
        if let Some(i) = self.g.dropdown(gfx, "selkind", r, &kind_items, cur, true) {
            if i < KINDS.len() {
                let k = KINDS[i].0.to_owned();
                self.edit_selected(move |x| x.kind = (!k.is_empty()).then(|| k.clone()));
            }
        }
        y += 34.0;
        let help = if self.sel.len() > 1 { format!("**{} notes selected.** Changes apply to all of them.", self.sel.len()) } else { "Beats and hold lengths are in beats, so changing the tempo never knocks notes off the beat.".to_owned() };
        y += self.g.paragraph(gfx, x, y, w, 11.0, &help, DIM) + 8.0;
        // Kind settings (shared by every note of that kind).
        if !nk.is_empty() {
            y = self.g.group(gfx, x, y, w, "Kind settings");
            let ks = self.song.kinds.get(&nk).cloned().unwrap_or(json!({}));
            let hurt = nk.to_ascii_lowercase().contains("hurt");
            let mut hit = ks.get("health").and_then(Value::as_f64).unwrap_or(if hurt { -0.25 } else { 0.03 });
            let r = self.row(gfx, x, y, w, "Hit health");
            if self.g.number(gfx, "kindhealth", [r[0], r[1], 80.0, r[3]], &mut hit, 0.005, 4, -2.0, 2.0) {
                self.set_kind_field(&nk, "health", json!(hit));
            }
            y += 34.0;
            let yesno = vec!["Yes".to_owned(), "No".to_owned()];
            let cpu = ks.get("cpu_hits").and_then(Value::as_bool).unwrap_or(!hurt);
            let r = self.row(gfx, x, y, w, "CPU hits it");
            if let Some(i) = self.g.dropdown(gfx, "kindcpu", r, &yesno, Some(if cpu { 0 } else { 1 }), true) {
                self.set_kind_field(&nk, "cpu_hits", json!(i == 0));
            }
            y += 34.0;
            let free = ks.get("miss_free").and_then(Value::as_bool).unwrap_or(hurt);
            let r = self.row(gfx, x, y, w, "Miss is free");
            if let Some(i) = self.g.dropdown(gfx, "kindfree", r, &yesno, Some(if free { 0 } else { 1 }), true) {
                self.set_kind_field(&nk, "miss_free", json!(i == 0));
            }
            y += 38.0;
        }
        gfx.rect(x, y, w, 1.0, EDGE_DIM);
        y += 10.0;
        let bw = (w - 12.0) / 3.0;
        if self.g.button(gfx, "dup", [x, y, bw, 28.0], Some(Icon::Copy), "Duplicate", Btn::Normal, None, false) {
            self.duplicate_selection();
        }
        if self.g.button(gfx, "mirror", [x + bw + 6.0, y, bw, 28.0], Some(Icon::Mirror), "Mirror", Btn::Normal, None, false) {
            self.mirror_selection();
        }
        if self.g.button(gfx, "del", [x + 2.0 * (bw + 6.0), y, bw, 28.0], Some(Icon::Trash), "Delete", Btn::Normal, None, false) {
            self.delete_selection();
        }
        y + 36.0
    }

    fn set_kind_field(&mut self, kind: &str, key: &str, v: Value) {
        let (kind, key) = (kind.to_owned(), key.to_owned());
        self.edit(|s, _, _| {
            let e = s.kinds.entry(kind).or_insert_with(|| json!({}));
            if !e.is_object() {
                *e = json!({});
            }
            e[key] = v;
        });
    }

    fn move_selection_to(&mut self, target: &str) {
        let sel = self.sel.clone();
        if sel.iter().all(|s| s.0 == target) {
            return;
        }
        let target = target.to_owned();
        let mut new_sel = vec![];
        self.edit(|s, v, d| {
            let mut moving = vec![];
            let mut by_line: BTreeMap<String, Vec<usize>> = BTreeMap::new();
            for (l, i) in &sel {
                by_line.entry(l.clone()).or_default().push(*i);
            }
            for (l, mut idx) in by_line {
                if l == target {
                    continue;
                }
                idx.sort_unstable();
                if let Some(list) = Self::notes_mut(s, v, d, &l) {
                    for i in idx.into_iter().rev() {
                        if i < list.len() {
                            moving.push(list.remove(i));
                        }
                    }
                }
            }
            if let Some(list) = Self::notes_mut(s, v, d, &target) {
                for n in moving {
                    list.push(n);
                    new_sel.push((target.clone(), list.len() - 1));
                }
            }
        });
        self.sel = new_sel;
    }

    fn insp_events(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Events change the camera, characters and more as the song plays. Click one in the Events column, or add one at the playhead.", DIM) + 10.0;
        let palette: [(&str, Icon, &str); 6] = [
            ("cam.focus", Icon::Camera, "Camera focus"),
            ("cam.zoom", Icon::Zoom, "Camera zoom"),
            ("actor.play", Icon::Person, "Play animation"),
            ("scroll.speed", Icon::Fast, "Scroll speed"),
            ("actor.change", Icon::Swap, "Change character"),
            ("", Icon::Flag, "Mod events…"),
        ];
        let cw = (w - 6.0) / 2.0;
        for (i, (k, icon, label)) in palette.iter().enumerate() {
            let r = [x + (i % 2) as f32 * (cw + 6.0), y + (i / 2) as f32 * 32.0, cw, 27.0];
            let on = !k.is_empty() && self.event_kind == *k;
            let hot = self.g.hot(r);
            if self.g.clicked(r) {
                if k.is_empty() {
                    self.modal = Modal::ModEvents { filter: String::new(), list: None };
                } else {
                    self.event_kind = (*k).to_owned();
                    let b = self.snap_floor(self.beat);
                    self.add_event(b, k);
                }
            }
            self.g.surface(gfx, if on { Surf::ItemOn } else if hot { Surf::Hover } else { Surf::Item }, r, 7.0);
            self.g.icon(gfx, *icon, r[0] + 8.0, r[1] + 6.5, 14.0, WHITE);
            let t = self.g.fit(label, FONT, false, r[2] - 34.0);
            self.g.text_mid(gfx, r[0] + 28.0, r[1] + r[3] / 2.0, FONT, &t, TEXT, false);
            self.g.tooltip(&format!("evp{i}"), r, if k.is_empty() { "Events from this mod's events folder, or a new kind" } else { "Add this event at the playhead; clicking the Events column then places this kind" });
        }
        y += 3.0 * 32.0 + 8.0;
        y = self.g.group(gfx, x, y, w, "Event");
        let Some(i) = self.sel_event.filter(|&i| i < self.events().len()) else {
            return y + self.g.paragraph(gfx, x, y, w, 11.0, "No event selected.", DIM);
        };
        let e = self.events()[i].clone();
        let r = self.row(gfx, x, y, w, "Beat");
        let mut b = e.beat;
        if self.g.number(gfx, "evbeat", [r[0], r[1], 80.0, r[3]], &mut b, self.snap_step(), 4, 0.0, 1e6) {
            self.set_event(i, |ev| ev.beat = b);
        }
        y += 34.0;
        let mut kinds: Vec<String> = ["cam.focus", "cam.zoom", "cam.bop", "actor.play", "actor.change", "scroll.speed", "stage.lights"].iter().map(|s| s.to_string()).collect();
        for k in self.events().iter().map(|e| e.kind.clone()).chain(self.song.custom_events.keys().cloned()) {
            if !kinds.contains(&k) {
                kinds.push(k);
            }
        }
        let labels: Vec<String> = kinds.iter().map(|k| event_title(k).to_owned()).collect();
        let r = self.row(gfx, x, y, w, "Event");
        if let Some(k) = self.g.dropdown(gfx, "evkind", r, &labels, kinds.iter().position(|k| *k == e.kind), true) {
            let nk = kinds[k].clone();
            self.set_event(i, |ev| {
                ev.params = default_params(&nk);
                ev.kind = nk.clone();
            });
        }
        y += 34.0;
        let targets: Vec<String> = ["player", "opponent", "spectator"].iter().map(|s| s.to_string()).collect();
        let target_labels: Vec<String> = targets.iter().map(|t| title_case(t)).collect();
        let eases: Vec<String> = ["follow", "instant", "linear", "sineInOut", "quadOut", "cubeInOut", "expoOut", "elasticOut"].iter().map(|s| s.to_string()).collect();
        let ease_labels: Vec<String> = ["Follow (smooth)", "Instant", "Linear", "Sine in-out", "Quad out", "Cube in-out", "Expo out", "Elastic out"].iter().map(|s| s.to_string()).collect();
        let p = e.params.clone();
        let s = |k: &str, d: &str| p.get(k).and_then(Value::as_str).unwrap_or(d).to_owned();
        let f = |k: &str, d: f64| p.get(k).and_then(Value::as_f64).unwrap_or(d);
        match e.kind.as_str() {
            "cam.focus" => {
                let r = self.row(gfx, x, y, w, "Aim at");
                let t = s("target", "player");
                let mut items = target_labels.clone();
                let mut keys = targets.clone();
                for c in &self.cameras3d {
                    keys.push(c.clone());
                    items.push(format!("3D camera: {c}"));
                }
                if !keys.contains(&t) {
                    keys.push(t.clone());
                    items.push(format!("Camera node: {t}"));
                }
                if let Some(k) = self.g.dropdown(gfx, "evtarget", r, &items, keys.iter().position(|x| *x == t), true) {
                    let v = keys[k].clone();
                    self.set_param(i, "target", json!(v));
                }
                y += 34.0;
                if t == "spectator" {
                    let r = self.row(gfx, x, y, w, "Whose turn");
                    let sides = ["Opponent's".to_owned(), "Player's".to_owned()];
                    if let Some(k) = self.g.dropdown(gfx, "evturn", r, &sides, Some((s("turn", "opponent") == "player") as usize), true) {
                        self.set_param(i, "turn", json!(["opponent", "player"][k]));
                    }
                    y += 34.0;
                }
                let r = self.row(gfx, x, y, w, "Move over");
                let mut b = f("beats", 0.0);
                if self.g.number(gfx, "evbeats", [r[0], r[1], 70.0, r[3]], &mut b, 0.25, 3, 0.0, 64.0) {
                    self.set_param(i, "beats", json!(b));
                }
                y += 34.0;
                let r = self.row(gfx, x, y, w, "Ease");
                let ez = s("ease", "follow");
                if let Some(k) = self.g.dropdown(gfx, "evease", r, &ease_labels, eases.iter().position(|x| *x == ez), true) {
                    self.set_param(i, "ease", json!(eases[k]));
                }
                y += 34.0;
                y += self.g.paragraph(gfx, x, y, w, 11.0, "Camera nodes are made in the stage editor.", DIM);
            }
            "cam.zoom" => {
                let r = self.row(gfx, x, y, w, "Zoom");
                let mut z = f("zoom", 1.0);
                if self.g.number(gfx, "evzoom", [r[0], r[1], 70.0, r[3]], &mut z, 0.05, 3, 0.05, 10.0) {
                    self.set_param(i, "zoom", json!(z));
                }
                y += 34.0;
                let r = self.row(gfx, x, y, w, "Mode");
                let modes = vec!["Times the stage zoom".to_owned(), "Exact zoom".to_owned()];
                let direct = s("mode", "stage") == "direct";
                if let Some(k) = self.g.dropdown(gfx, "evmode", r, &modes, Some(direct as usize), true) {
                    self.set_param(i, "mode", json!(if k == 1 { "direct" } else { "stage" }));
                }
                y += 34.0;
                let r = self.row(gfx, x, y, w, "Beats");
                let mut b = f("beats", 1.0);
                if self.g.number(gfx, "evzbeats", [r[0], r[1], 70.0, r[3]], &mut b, 0.25, 3, 0.0, 64.0) {
                    self.set_param(i, "beats", json!(b));
                }
                y += 34.0;
                let r = self.row(gfx, x, y, w, "Ease");
                let ez = s("ease", "linear");
                if let Some(k) = self.g.dropdown(gfx, "evzease", r, &ease_labels, eases.iter().position(|x| *x == ez), true) {
                    self.set_param(i, "ease", json!(eases[k]));
                }
                y += 34.0;
            }
            "actor.play" => {
                let r = self.row(gfx, x, y, w, "Character");
                let t = s("actor", "player");
                if let Some(k) = self.g.dropdown(gfx, "evactor", r, &target_labels, targets.iter().position(|x| *x == t), true) {
                    self.set_param(i, "actor", json!(targets[k]));
                }
                y += 34.0;
                let r = self.row(gfx, x, y, w, "Animation");
                if let Some(t) = self.g.field(gfx, "evanim", r, &s("anim", ""), "hey", true) {
                    self.set_param(i, "anim", json!(t));
                }
                y += 34.0;
                let r = self.row(gfx, x, y, w, "Force");
                let yesno = vec!["Yes".to_owned(), "No".to_owned()];
                let force = p.get("force").and_then(Value::as_bool).unwrap_or(true);
                if let Some(k) = self.g.dropdown(gfx, "evforce", r, &yesno, Some(if force { 0 } else { 1 }), true) {
                    self.set_param(i, "force", json!(k == 0));
                }
                y += 34.0;
            }
            _ => {
                if e.kind == "stage.lights" {
                    y += self.g.paragraph(gfx, x, y, w, 11.0, "The stage goes dark and the characters take the colour. A colour like **#31A2FD**, or **random**; empty turns the lights off.", DIM) + 6.0;
                }
                // Any other event: its parameters as fields.
                let obj = p.as_object().cloned().unwrap_or_default();
                if obj.is_empty() {
                    y += self.g.paragraph(gfx, x, y, w, 11.0, "This event has no settings.", DIM);
                }
                for (k, v) in obj {
                    let r = self.row(gfx, x, y, w, &self.g.fit(&k, FONT, false, 80.0));
                    let id = format!("evp.{k}");
                    match &v {
                        Value::Number(_) => {
                            let mut n = v.as_f64().unwrap_or(0.0);
                            if self.g.number(gfx, &id, [r[0], r[1], 80.0, r[3]], &mut n, 0.05, 4, -1e9, 1e9) {
                                self.set_param(i, &k, json!(n));
                            }
                        }
                        Value::Bool(b) => {
                            let yesno = vec!["Yes".to_owned(), "No".to_owned()];
                            if let Some(c) = self.g.dropdown(gfx, &id, r, &yesno, Some(if *b { 0 } else { 1 }), true) {
                                self.set_param(i, &k, json!(c == 0));
                            }
                        }
                        Value::String(t) => {
                            if let Some(t) = self.g.field(gfx, &id, r, t, "", true) {
                                self.set_param(i, &k, json!(t));
                            }
                        }
                        other => {
                            let t = other.to_string();
                            if let Some(t) = self.g.field(gfx, &id, r, &t, "", true) {
                                if let Ok(v) = serde_json::from_str::<Value>(&t) {
                                    self.set_param(i, &k, v);
                                }
                            }
                        }
                    }
                    y += 34.0;
                }
            }
        }
        // The difficulties it plays in.
        let diffs: Vec<String> = self.variation().map(|v| v.difficulties.iter().map(|d| d.0.to_owned()).collect()).unwrap_or_default();
        if diffs.len() > 1 {
            self.g.text_mid(gfx, x, y + 13.0, FONT, "Plays in", DIM, false);
            let mut cx = x + 86.0;
            for d in &diffs {
                let cw = self.g.chip_w(d);
                if cx + cw > x + w && cx > x + 86.0 {
                    cx = x + 86.0;
                    y += 28.0;
                }
                let on = e.only.is_empty() || e.only.contains(d);
                if self.g.chip(gfx, [cx, y + 1.0, cw, 24.0], d, None, on) {
                    let mut only: Vec<String> = diffs.iter().filter(|x| (e.only.is_empty() || e.only.contains(x)) != (*x == d)).cloned().collect();
                    if only.len() == diffs.len() {
                        only.clear();
                    }
                    // It has to play in one of them.
                    if !(only.is_empty() && on) {
                        self.set_event(i, |ev| ev.only = only);
                    }
                }
                cx += cw + 6.0;
            }
            y += 34.0;
        }
        y += 6.0;
        if self.g.button(gfx, "evdel", [x, y, 110.0, 28.0], Some(Icon::Trash), "Delete", Btn::Normal, None, false) {
            self.sel.clear();
            self.delete_selection();
        }
        y + 36.0
    }

    fn set_event(&mut self, i: usize, f: impl FnOnce(&mut Event)) {
        self.edit(|s, v, _| {
            if let Some(e) = s.variations.get_mut(v).and_then(|v| v.events.get_mut(i)) {
                f(e);
            }
        });
    }

    fn set_param(&mut self, i: usize, k: &str, v: Value) {
        let k = k.to_owned();
        self.set_event(i, move |e| {
            if !e.params.is_object() {
                e.params = json!({});
            }
            e.params[k] = v;
        });
    }

    fn insp_song(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y;
        for (label, id) in [("Title", "title"), ("Artist", "artist"), ("Charter", "charter")] {
            let r = self.row(gfx, x, y, w, label);
            let cur = match id {
                "title" => self.song.title.clone(),
                "artist" => self.song.artist.clone(),
                _ => self.song.charter.clone(),
            };
            if let Some(t) = self.g.field(gfx, &format!("song.{id}"), r, &cur, "", true) {
                if t != cur {
                    self.edit(|s, _, _| match id {
                        "title" => s.title = t,
                        "artist" => s.artist = t,
                        _ => s.charter = t,
                    });
                }
            }
            y += 34.0;
        }
        // The cast, stage and note skin: the whole variation's, or only the
        // open difficulty's own.
        let r = self.row(gfx, x, y, w, "Set for");
        let scopes = vec!["Every difficulty".to_owned(), format!("Only {}", self.diff)];
        if let Some(i) = self.g.dropdown(gfx, "song.scope", r, &scopes, Some(self.set_scope as usize), true) {
            self.set_scope = i == 1;
        }
        self.g.tooltip("song.scope.tip", r, "Give this difficulty its own stage, characters or note skin");
        y += 34.0;
        let own = self.set_scope;
        let (skins, chars) = (["funkin".to_owned(), "pixel".to_owned()].to_vec(), self.characters.clone());
        for (label, key) in [("Stage", "stage"), ("Player", "player"), ("Opponent", "opponent"), ("Girlfriend", "spectator"), ("Note skin", "skin")] {
            let all = self.variation().map(|v| match key {
                "stage" => v.stage.clone(),
                "skin" => v.skin.clone(),
                k => v.actors.get(k).cloned().unwrap_or_default(),
            });
            let all = all.unwrap_or_default();
            let mine = self.variation().and_then(|v| v.difficulties.get(&self.diff)).and_then(|d| match key {
                "stage" => d.stage.clone(),
                "skin" => d.skin.clone(),
                k => d.actors.get(k).cloned(),
            });
            let cur = if own { mine.clone().unwrap_or_default() } else { all.clone() };
            let mut items = match key {
                "stage" => self.stages.clone(),
                "skin" => skins.clone(),
                _ => chars.clone(),
            };
            for x in [&cur, &all] {
                if !x.is_empty() && !items.contains(x) {
                    items.insert(0, x.clone());
                }
            }
            if own || (cur.is_empty() && key != "skin") {
                items.insert(0, String::new());
            }
            let labels: Vec<String> = items.iter().map(|i| if !i.is_empty() { i.clone() } else if own { format!("Same ({all})") } else { "None".into() }).collect();
            let r = self.row(gfx, x, y, w, label);
            let pos = items.iter().position(|s| *s == cur).or(Some(0));
            if let Some(i) = self.g.dropdown(gfx, &format!("song.{key}"), r, &labels, pos, true) {
                let new = items[i].clone();
                self.edit(|s, v, d| {
                    let Some(v) = s.variations.get_mut(v) else { return };
                    if own {
                        let Some(d) = v.difficulties.get_mut(d) else { return };
                        let new = (!new.is_empty()).then_some(new);
                        match (key, new) {
                            ("stage", n) => d.stage = n,
                            ("skin", n) => d.skin = n,
                            (k, Some(n)) => d.actors.insert(k, n),
                            (k, None) => d.actors.0.retain(|a| a.0 != k),
                        }
                    } else {
                        match key {
                            "stage" => v.stage = new,
                            "skin" => v.skin = new,
                            k => v.actors.insert(k, new),
                        }
                    }
                });
            }
            y += 34.0;
        }
        let r = self.row(gfx, x, y, w, "Scroll speed");
        let mut sp = self.variation().and_then(|v| v.difficulties.get(&self.diff)).map_or(1.0, |d| d.speed);
        if self.g.number(gfx, "song.speed", [r[0], r[1], 70.0, r[3]], &mut sp, 0.1, 2, 0.1, 10.0) {
            self.edit(|s, v, d| {
                if let Some(d) = s.variations.get_mut(v).and_then(|v| v.difficulties.get_mut(d)) {
                    d.speed = sp;
                }
            });
        }
        y += 38.0;
        // Tempo.
        y = self.g.group(gfx, x, y, w, "Tempo");
        self.g.text_mid(gfx, x, y + 6.0, SMALL, "Beat", DIM, false);
        self.g.text_mid(gfx, x + 70.0, y + 6.0, SMALL, "BPM", DIM, false);
        self.g.text_mid(gfx, x + 140.0, y + 6.0, SMALL, "Time sig.", DIM, false);
        y += 16.0;
        let tempo = self.tempo();
        let own = self.variation().is_some_and(|v| v.tempo.is_some());
        let mut change: Option<(usize, funkin_core::rmformat::song::Tempo)> = None;
        let mut remove = None;
        for (i, t) in tempo.iter().enumerate() {
            let mut tb = t.beat;
            let mut bpm = t.bpm;
            if self.g.number(gfx, &format!("tb{i}"), [x, y, 62.0, 26.0], &mut tb, 1.0, 3, 0.0, 1e6) && i > 0 {
                change = Some((i, funkin_core::rmformat::song::Tempo { beat: tb, ..t.clone() }));
            }
            if self.g.number(gfx, &format!("tbpm{i}"), [x + 70.0, y, 62.0, 26.0], &mut bpm, 1.0, 3, 1.0, 2000.0) {
                change = Some((i, funkin_core::rmformat::song::Tempo { bpm, ..t.clone() }));
            }
            let sig = format!("{}/{}", t.sig[0], t.sig[1]);
            if let Some(s) = self.g.field(gfx, &format!("tsig{i}"), [x + 140.0, y, 50.0, 26.0], &sig, "4/4", true) {
                let p: Vec<u32> = s.split('/').filter_map(|x| x.trim().parse().ok()).collect();
                if p.len() == 2 && p[0] > 0 && p[1] > 0 {
                    change = Some((i, funkin_core::rmformat::song::Tempo { sig: [p[0], p[1]], ..t.clone() }));
                }
            }
            if i > 0 {
                let r = [x + 198.0, y + 3.0, 20.0, 20.0];
                self.g.icon(gfx, Icon::Close, r[0] + 3.0, r[1] + 3.0, 13.0, DIM);
                if self.g.clicked(r) {
                    remove = Some(i);
                }
            }
            y += 30.0;
        }
        if change.is_some() || remove.is_some() {
            self.edit(|s, v, _| {
                let list = if own { s.variations.get_mut(v).and_then(|x| x.tempo.as_mut()) } else { Some(&mut s.tempo) };
                if let Some(l) = list {
                    if let Some((i, t)) = change {
                        if i < l.len() {
                            l[i] = t;
                        }
                    }
                    if let Some(i) = remove {
                        if i < l.len() {
                            l.remove(i);
                        }
                    }
                    l.sort_by(|a, b| a.beat.total_cmp(&b.beat));
                }
            });
        }
        let bw = self.g.button_w(Some(Icon::Plus), "Tempo change at playhead", None);
        if self.g.button(gfx, "addtempo", [x, y + 2.0, bw.min(w), 28.0], Some(Icon::Plus), "Tempo change at playhead", Btn::Normal, None, false) {
            self.add_tempo_here();
        }
        y += 40.0;
        // Player options and rules summaries.
        let opts = self.song.player_options_for(&self.var, &self.diff);
        y = self.g.group(gfx, x, y, w, "Player options");
        let badge = format!("{} locked", opts.len());
        let bw = self.g.measure(&badge, 10.0, false) + 14.0;
        let br = [x + w - bw, y - 22.0, bw, 16.0];
        self.g.surface(gfx, Surf::Badge, br, 8.0);
        self.g.text_center(gfx, br, 10.0, &badge, WHITE, false);
        let summary = if opts.is_empty() { "Every option is the player's choice.".to_owned() } else { settings::options_summary(&opts) };
        y += self.g.paragraph(gfx, x, y, w, 11.0, &summary, DIM) + 6.0;
        let bw = self.g.button_w(None, "Edit player options…", None);
        if self.g.button(gfx, "editopts", [x, y, bw, 28.0], None, "Edit player options…", Btn::Normal, None, false) {
            self.open_settings(4);
        }
        y += 40.0;
        y = self.g.group(gfx, x, y, w, "Game rules");
        let badge = format!("from {}", rules_name(&self.song.rules_for(&self.var).came_from));
        let bw = self.g.measure(&badge, 10.0, false) + 14.0;
        let br = [x + w - bw, y - 22.0, bw, 16.0];
        self.g.surface(gfx, Surf::Badge, br, 8.0);
        self.g.text_center(gfx, br, 10.0, &badge, WHITE, false);
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Health, timing windows and score for this song.", DIM) + 6.0;
        let bw = self.g.button_w(None, "Edit game rules…", None);
        if self.g.button(gfx, "editrules", [x, y, bw, 28.0], None, "Edit game rules…", Btn::Normal, None, false) {
            self.open_settings(2);
        }
        y + 40.0
    }

    // ------------------------------------------------------------------
    // Playbar and status bar
    // ------------------------------------------------------------------

    fn playbar(&mut self, gfx: &mut Gfx, audio: &Audio) {
        let blur = self.blur();
        self.g.panel(gfx, PLAY, blur);
        let cy = PLAY[1] + PLAY[3] / 2.0;
        let pr = [PLAY[0] + 10.0, cy - 17.0, 34.0, 34.0];
        let hot = self.g.hot(pr);
        if hot {
            self.g.glow(gfx, pr, 8.0, rgba(0x4fb3ff, 0.7));
        }
        self.g.surface(gfx, Surf::Round, pr, 17.0);
        self.g.icon(gfx, if self.playing { Icon::Pause } else { Icon::Play }, pr[0] + 9.0, pr[1] + 9.0, 16.0, WHITE);
        if self.g.clicked(pr) {
            self.toggle_play(audio);
        }
        self.g.tooltip("play", pr, "Play / pause (Space)");
        let s = self.ms_of(self.beat).max(0.0) / 1000.0;
        let t = format!("{}:{:05.2}", (s / 60.0).floor() as i64, s % 60.0);
        let bar = self.bar_len(self.beat);
        self.g.text_base(gfx, pr[0] + 46.0, cy + 1.0, 15.0, &t, TEXT, true);
        self.g.text_base(gfx, pr[0] + 46.0, cy + 15.0, SMALL, &format!("beat {:.2} · bar {}", self.beat, (self.beat / bar).floor() as i64 + 1), DIM, false);
        // Right side controls first, so the minimap takes the rest.
        let mut rx = PLAY[0] + PLAY[2] - 12.0;
        let mut vo = self.voices_off;
        let w = 40.0 + self.g.measure("Voices off", FONT, false);
        rx -= w;
        if self.g.toggle(gfx, rx, cy, "Voices off", &mut vo).0 {
            self.voices_off = vo;
            self.apply_volumes();
        }
        let mut hs = self.hitsounds;
        let w = 40.0 + self.g.measure("Hit sounds", FONT, false);
        rx -= w + 14.0;
        if self.g.toggle(gfx, rx, cy, "Hit sounds", &mut hs).0 {
            self.hitsounds = hs;
        }
        let mut mt = self.metronome;
        let w = 40.0 + self.g.measure("Metronome", FONT, false);
        rx -= w + 14.0;
        if self.g.toggle(gfx, rx, cy, "Metronome", &mut mt).0 {
            self.metronome = mt;
        }
        let speeds = [0.5f32, 0.75, 1.0, 1.25, 1.5];
        let items: Vec<String> = speeds.iter().map(|s| format!("{}×", fmt_num(*s as f64, 2))).collect();
        rx -= 74.0;
        let r = [rx, cy - 13.0, 60.0, 26.0];
        if let Some(i) = self.g.dropdown(gfx, "speed", r, &items, speeds.iter().position(|s| (s - self.speed).abs() < 1e-3), true) {
            self.speed = speeds[i];
            if self.playing {
                self.stop(audio);
                self.play(audio);
            }
        }
        self.g.tooltip("speed", r, "Playback speed while editing");
        let lw = self.g.measure("Speed", FONT, false);
        self.g.text_mid(gfx, rx - lw - 6.0, cy, FONT, "Speed", DIM, false);
        // Minimap.
        let tx = pr[0] + 46.0 + 150.0;
        let track = [tx, cy - 16.0, rx - lw - 18.0 - tx, 32.0];
        self.g.surface(gfx, Surf::Track, track, 8.0);
        let total = self.song_beats();
        let bar_len = self.bar_len(0.0);
        let bars = (total / bar_len).ceil() as i64;
        let every = ((bars as f32 * 40.0 / track[2]).ceil() as i64).max(1);
        for b in (0..bars).step_by(every as usize) {
            let x = track[0] + (b as f64 * bar_len / total) as f32 * track[2];
            let mut yy = track[1] + 3.0;
            while yy < track[1] + track[3] - 3.0 {
                gfx.rect(x, yy, 1.0, 2.0, [1.0, 1.0, 1.0, 0.15]);
                yy += 4.0;
            }
            // Labels that would run past the strip's end are left out.
            let label = format!("bar {}", b + 1);
            if x + 3.0 + self.g.measure(&label, 8.5, false) <= track[0] + track[2] - 4.0 {
                self.g.text_mid(gfx, x + 3.0, track[1] + 8.0, 8.5, &label, DIM, false);
            }
        }
        let colors = [rgba(0xc24b99, 1.0), rgba(0x00ffff, 1.0), rgba(0x12fa05, 1.0), rgba(0xf9393f, 1.0)];
        let lines: Vec<Line> = self.variation().map(|v| v.lines.clone()).unwrap_or_default();
        let shown: Vec<&Line> = lines.iter().filter(|l| !self.notes(&l.id).is_empty()).collect();
        let rows = shown.len().max(1) as f32;
        let rh = ((track[3] - 14.0) / rows).min(10.0);
        for (ri, l) in shown.iter().enumerate() {
            for n in self.notes(&l.id) {
                let x = track[0] + (n.beat / total) as f32 * track[2];
                gfx.rect(x, track[1] + 12.0 + ri as f32 * (rh + 1.0), 2.0, rh, colors[n.lane as usize % 4]);
            }
        }
        let kx = track[0] + (self.beat / total).clamp(0.0, 1.0) as f32 * track[2];
        self.g.glow(gfx, [kx - 1.0, track[1], 3.0, track[3]], 5.0, rgba(0xff4fa3, 0.6));
        gfx.rect(kx - 1.0, track[1], 3.0, track[3], ACCENT2);
        if self.g.clicked(track) {
            self.drag = Drag::Scrub;
        }
        if matches!(self.drag, Drag::Scrub) && self.g.input.down[0] {
            let f = ((self.g.input.mouse.0 - track[0]) / track[2]).clamp(0.0, 1.0) as f64;
            let b = self.snap_floor(f * total);
            if (b - self.beat).abs() > 1e-9 {
                self.seek(b, audio);
            }
        }
    }

    fn status_bar(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, STATUS, blur);
        let cy = STATUS[1] + STATUS[3] / 2.0;
        let mut x = STATUS[0] + 12.0;
        let hover = {
            let geo = self.geo();
            let m = self.g.input.mouse;
            if crate::glass::inside(geo.grid, m) {
                let b = geo.beat(m.1, self.beat);
                fmt_num(self.snap_floor(b), 3)
            } else {
                "—".into()
            }
        };
        let snap = if self.snap == 0 { "off".to_owned() } else { format!("1/{}", self.snap) };
        let rules = rules_name(&self.song.rules_for(&self.var).came_from).to_owned();
        let items = [("Notes ", self.note_count().to_string()), ("Selected ", self.sel.len().to_string()), ("Snap ", snap), ("Rules ", rules), ("Hover: beat ", hover)];
        for (label, v) in items {
            x += self.g.text_mid(gfx, x, cy, 11.0, label, DIM, false);
            x += self.g.text_mid(gfx, x, cy, 11.0, &v, TEXT, true) + 18.0;
        }
        let (msg, col, icon) = match &self.status {
            Some((m, _, true)) => (m.clone(), rgba(0xff9c9c, 1.0), Icon::Warn),
            Some((m, _, false)) => (m.clone(), TEXT, Icon::Check),
            None => match self.problems() {
                0 => ("No problems found".to_owned(), crate::glass::OK, Icon::Check),
                n => (format!("{n} stacked notes (same beat and lane)"), rgba(0xffd36b, 1.0), Icon::Warn),
            },
        };
        let msg = self.g.fit(&msg, 11.0, false, 560.0);
        let w = self.g.measure(&msg, 11.0, false);
        let rx = STATUS[0] + STATUS[2] - 12.0 - w;
        self.g.icon(gfx, icon, rx - 18.0, cy - 6.5, 13.0, col);
        self.g.text_mid(gfx, rx, cy, 11.0, &msg, col, false);
    }

    /// Notes sharing a beat and lane with another.
    fn problems(&self) -> usize {
        let Some(v) = self.variation() else { return 0 };
        let Some(d) = v.difficulties.get(&self.diff) else { return 0 };
        let mut n = 0;
        for (_, list) in d.notes.iter() {
            let mut seen = HashSet::new();
            for x in list {
                if !seen.insert(((x.beat * 192.0).round() as i64, x.lane)) {
                    n += 1;
                }
            }
        }
        n
    }
}

fn kind_alpha(_n: &Note) -> f32 {
    0.95
}

/// The strumline column and lane under canvas x.
pub(crate) fn col_at(geo: &Geo, x: f32) -> Option<(usize, u32)> {
    for (i, (l, cx)) in geo.cols.iter().enumerate() {
        let w = l.keys.max(1) as f32 * geo.lane_w;
        if x >= *cx && x < cx + w {
            return Some((i, ((x - cx) / geo.lane_w) as u32));
        }
    }
    None
}

/// A hold trail from `y0` down `len`, `w` wide, in the skin's hold art: the
/// piece repeated, the end cap at the bottom.
#[allow(clippy::too_many_arguments)]
fn draw_hold(gfx: &mut Gfx, skin: &NoteSkin, lane: usize, cx: f32, y0: f32, len: f32, w: f32, alpha: f32) {
    if len <= 0.0 {
        return;
    }
    let (tw, th) = gfx.texture_size(skin.hold);
    let [b0, b1, c0, c1] = skin.hold_u[lane];
    let [bv0, bv1, cv0, cv1] = skin.hold_v[lane];
    let col_w = (b1 - b0) * tw;
    let zoom = w / col_w.max(1.0);
    let x0 = cx - w / 2.0;
    let x1 = cx + w / 2.0;
    let color = [1.0, 1.0, 1.0, alpha];
    let cap_h = ((cv1 - cv0) * th * zoom).min(len);
    let body = len - cap_h;
    let mut seg = |u0: f32, u1: f32, v0: f32, v1: f32, a: f32, b: f32| {
        gfx.quad(skin.hold, [u0 * tw, v0 * th, (u1 - u0) * tw, (v1 - v0) * th], [[x0, a], [x1, a], [x1, b], [x0, b]], color);
    };
    if body > 0.0 {
        if skin.hold_stretch {
            seg(b0, b1, bv0, bv1, y0, y0 + body + 1.0);
        } else {
            let tile = ((bv1 - bv0) * th * zoom).max(1.0);
            let mut y = y0;
            while y < y0 + body {
                let h = tile.min(y0 + body - y);
                seg(b0, b1, bv0, bv0 + (bv1 - bv0) * (h / tile), y, y + h + 0.5);
                y += tile;
            }
        }
    }
    let shown = cap_h / ((cv1 - cv0) * th * zoom).max(1e-3);
    seg(c0, c1, cv1 - (cv1 - cv0) * shown, cv1, y0 + body, y0 + len);
}
