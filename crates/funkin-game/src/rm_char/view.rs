//! The character editor's screen: menu bar, toolbar, the animations and
//! sheets, the character canvas, the inspector, the frame strip with the
//! dance preview, and the status bar.

use funkin_core::camera::GameCamera;

use super::*;
use crate::glass::{fmt_num, inside, rgba, Btn, Icon, MenuItem, Surf, ACCENT, DIM, EDGE_DIM, FONT, TEXT, WHITE};

const MENU: [f32; 4] = [8.0, 8.0, 1264.0, 28.0];
const TOOLS: [f32; 4] = [8.0, 42.0, 1264.0, 36.0];
const LEFT: [f32; 4] = [8.0, 84.0, 250.0, 548.0];
const CENTER: [f32; 4] = [264.0, 84.0, 676.0, 548.0];
const RIGHT: [f32; 4] = [946.0, 84.0, 326.0, 548.0];
const PLAY: [f32; 4] = [8.0, 638.0, 1264.0, 46.0];
const STATUS: [f32; 4] = [8.0, 690.0, 1264.0, 22.0];
const BAR_H: f32 = 30.0;
const GOLD: u32 = 0xffd36b;

/// The canvas inside the center panel.
pub(crate) fn viewport() -> [f32; 4] {
    [CENTER[0] + 1.0, CENTER[1] + BAR_H + 1.0, CENTER[2] - 2.0, CENTER[3] - BAR_H - 2.0]
}

fn outline(gfx: &mut Gfx, r: [f32; 4], t: f32, c: [f32; 4]) {
    gfx.rect(r[0] - t, r[1] - t, r[2] + 2.0 * t, t, c);
    gfx.rect(r[0] - t, r[1] + r[3], r[2] + 2.0 * t, t, c);
    gfx.rect(r[0] - t, r[1], t, r[3], c);
    gfx.rect(r[0] + r[2], r[1], t, r[3], c);
}

/// A camera showing world point `wc` at screen point `sc`, at zoom `z`.
fn cam_at(wc: [f32; 2], sc: [f32; 2], z: f32) -> GameCamera {
    let z = z as f64;
    let mut cam = GameCamera::new(1.0, 1280.0, 720.0);
    cam.current_zoom = z;
    cam.bop_multiplier = 1.0;
    cam.scroll = [wc[0] as f64 - 640.0 + (640.0 - sc[0] as f64) / z, wc[1] as f64 - 360.0 + (360.0 - sc[1] as f64) / z];
    cam
}

/// The sheet prefix an animation's prefix picks: the same name, else the
/// longest one it starts with (`spooky dance idle0` picks `spooky dance idle`).
fn prefix_match(list: &[crate::rm_char::preview::PrefixInfo], prefix: &str) -> Option<usize> {
    if prefix.is_empty() {
        return None;
    }
    list.iter().position(|p| p.prefix == prefix).or_else(|| {
        list.iter().enumerate().filter(|(_, p)| prefix.starts_with(&p.prefix) || p.prefix.starts_with(prefix)).max_by_key(|(_, p)| p.prefix.len()).map(|(i, _)| i)
    })
}

/// What an animation name does in a song.
fn used_for(name: &str) -> String {
    let (base, alt) = match name.strip_suffix("-alt") {
        Some(b) => (b, " (alt notes and alt sections)"),
        None => (name, ""),
    };
    let lane = |s: &str| s.to_lowercase();
    if base == "idle" {
        return "Plays on the beat while the character isn't singing.".into();
    }
    if base == "danceLeft" || base == "danceRight" {
        return "Dancing: danceLeft and danceRight take turns on the beat.".into();
    }
    if let Some(d) = base.strip_prefix("sing") {
        if let Some(d) = d.strip_suffix("miss") {
            return format!("Plays when the player misses a {} note{alt}.", lane(d));
        }
        if let Some(d) = d.strip_suffix("-end") {
            return format!("Plays after a {} hold note ends{alt}.", lane(d));
        }
        return format!("Plays when a {} note is hit{alt}.", lane(d));
    }
    match base {
        "hey" | "cheer" => "Played by the Hey! event and some songs' scripts.".into(),
        "firstDeath" => "Game over: the death pose.".into(),
        "deathLoop" => "Game over: loops while waiting.".into(),
        "deathConfirm" => "Game over: plays when the player retries.".into(),
        "scared" => "Played by scripts (for example in the spooky songs).".into(),
        _ => "Played by events or scripts by this name.".into(),
    }
}

impl RmCharEditor {
    fn blur(&self) -> Option<(crate::gfx::TexId, f32, f32)> {
        self.bg.as_ref().map(|b| b.blur)
    }

    pub(crate) fn draw_all(&mut self, gfx: &mut Gfx, _assets: &Assets) -> Option<Outcome> {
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
        let mut out = self.menu_bar(gfx);
        if out.is_none() {
            out = self.toolbar(gfx);
        }
        self.left_panel(gfx);
        self.center(gfx);
        self.inspector(gfx);
        self.playbar(gfx);
        self.status_bar(gfx);
        if modal {
            self.draw_modal(gfx);
        }
        out
    }

    // ------------------------------------------------------------------
    // Menu bar and toolbar
    // ------------------------------------------------------------------

    fn menu_bar(&mut self, gfx: &mut Gfx) -> Option<Outcome> {
        let blur = self.blur();
        self.g.panel(gfx, MENU, blur);
        let cy = MENU[1] + MENU[3] / 2.0;
        self.g.icon(gfx, Icon::Logo, MENU[0] + 10.0, cy - 8.0, 16.0, WHITE);
        let mut x = MENU[0] + 32.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "RM Engine · Character Editor", TEXT, true) + 16.0;
        let menus: Vec<(&str, Vec<MenuItem>)> = vec![
            ("File", vec![MenuItem::new("New character…"), MenuItem::new("Open character…").hint("Ctrl+O"), MenuItem::new("Import Psych character…"), MenuItem::new("Save").hint("Ctrl+S").sep(), MenuItem::new("Save as…").hint("Ctrl+Shift+S"), MenuItem::new("Back to the main menu").sep()]),
            (
                "Edit",
                vec![
                    MenuItem::new("Undo").hint("Ctrl+Z").enabled(self.can_undo()),
                    MenuItem::new("Redo").hint("Ctrl+Y").enabled(self.can_redo()),
                    MenuItem::new("Duplicate animation").hint("Ctrl+D").sep(),
                    MenuItem::new("Delete animation").hint("Del"),
                ],
            ),
            (
                "View",
                vec![
                    MenuItem::new("Fit the character").hint("F"),
                    MenuItem::new("Zoom in"),
                    MenuItem::new("Zoom out"),
                    MenuItem::new("Ghost idle").hint("G").checked(self.ghost).sep(),
                    MenuItem::new("Onion skin").hint("O").checked(self.onion),
                    MenuItem::new("Feet marker").checked(self.show_feet),
                    MenuItem::new("Frame box").checked(self.show_box),
                    MenuItem::new("Health bar").checked(self.show_health),
                    MenuItem::new("Points").checked(self.show_points),
                    MenuItem::new("Show the tip").checked(self.tip).sep(),
                ],
            ),
            ("Character", vec![MenuItem::new("Add animation…"), MenuItem::new("Add point…"), MenuItem::new("Character settings…").sep(), MenuItem::new("Icon & death…")]),
            ("Test", vec![MenuItem::new("Test with song").hint("Enter")]),
            ("Help", vec![MenuItem::new("Keyboard shortcuts").hint("F1")]),
        ];
        let mut out = None;
        for (name, items) in menus {
            let w = self.g.menu_w(name);
            let r = [x, MENU[1] + 3.0, w, MENU[3] - 6.0];
            if let Some(i) = self.g.menu(gfx, &format!("menu.{name}"), r, name, items) {
                out = out.or(self.menu_action(name, i));
            }
            x += w + 2.0;
        }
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
        let name = self.display_name();
        let file = format!(" · characters/{}/character.json", self.id);
        let tail = format!(" · {saved}");
        let w = self.g.measure("Editing ", FONT, false) + self.g.measure(&name, FONT, true) + self.g.measure(&file, FONT, false) + self.g.measure(&tail, FONT, false);
        let mut tx = MENU[0] + MENU[2] - 12.0 - w;
        tx += self.g.text_mid(gfx, tx, cy, FONT, "Editing ", DIM, false);
        tx += self.g.text_mid(gfx, tx, cy, FONT, &name, TEXT, true);
        tx += self.g.text_mid(gfx, tx, cy, FONT, &file, DIM, false);
        self.g.text_mid(gfx, tx, cy, FONT, &tail, if self.dirty { rgba(GOLD, 1.0) } else { DIM }, false);
        out
    }

    fn menu_action(&mut self, menu: &str, i: usize) -> Option<Outcome> {
        match (menu, i) {
            ("File", 0) => self.modal = Modal::NewChar { name: String::new(), image: String::new() },
            ("File", 1) => self.modal = Modal::Open { filter: String::new() },
            ("File", 2) => {
                if let Some(p) = crate::file_dialog::open_dialog("Psych Engine character", &["json"]) {
                    self.import_psych(&p);
                }
            }
            ("File", 3) => self.save(false),
            ("File", 4) => self.save(true),
            ("File", 5) => self.request_quit(),
            ("Edit", 0) => self.undo(),
            ("Edit", 1) => self.redo(),
            ("Edit", 2) => self.duplicate_anim(),
            ("Edit", 3) => self.delete_anim(),
            ("View", 0) => self.fit_view(),
            ("View", 1) => self.zoom = (self.zoom * 1.25).min(4.0),
            ("View", 2) => self.zoom = (self.zoom / 1.25).max(0.05),
            ("View", 3) => self.ghost = !self.ghost,
            ("View", 4) => self.onion = !self.onion,
            ("View", 5) => self.show_feet = !self.show_feet,
            ("View", 6) => self.show_box = !self.show_box,
            ("View", 7) => self.show_health = !self.show_health,
            ("View", 8) => self.show_points = !self.show_points,
            ("View", 9) => self.tip = !self.tip,
            ("Character", 0) => self.open_add_anim(),
            ("Character", 1) => self.modal = Modal::AddPoint { name: String::new() },
            ("Character", 2) => self.insp = 1,
            ("Character", 3) => self.insp = 3,
            ("Test", 0) => return self.test(),
            ("Help", 0) => self.modal = Modal::Keys,
            _ => {}
        }
        None
    }

    pub(crate) fn open_add_anim(&mut self) {
        self.modal = Modal::AddAnim { name: String::new(), prefix: String::new(), sheet: 0 };
    }

    #[allow(unused_assignments)]
    fn toolbar(&mut self, gfx: &mut Gfx) -> Option<Outcome> {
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
        if btn!("undo", Icon::Undo, "", Btn::Normal, None, false, "Undo (Ctrl+Z)") {
            self.undo();
        }
        if btn!("redo", Icon::Redo, "", Btn::Normal, None, false, "Redo (Ctrl+Y)") {
            self.redo();
        }
        sep(gfx, &mut x);
        if btn!("t.off", Icon::Move, "Offset", Btn::Normal, Some("V"), self.tool == Tool::Offset, "Drag the character to set the shown animation's offset (V). Hold Shift to move every animation.") {
            self.tool = Tool::Offset;
        }
        if btn!("t.pt", Icon::Node, "Points", Btn::Normal, Some("P"), self.tool == Tool::Point, "Drag the camera and mouth points (P)") {
            self.tool = Tool::Point;
        }
        if btn!("t.pan", Icon::Hand, "Pan", Btn::Normal, Some("H"), self.tool == Tool::Pan, "Pan the view (H, or drag with the middle button)") {
            self.tool = Tool::Pan;
        }
        sep(gfx, &mut x);
        let cy = y + h / 2.0;
        let (_, w) = self.g.toggle(gfx, x, cy, "Ghost idle", &mut self.ghost);
        x += w + 12.0;
        let (_, w) = self.g.toggle(gfx, x, cy, "Onion skin", &mut self.onion);
        x += w + 12.0;
        let (_, w) = self.g.toggle(gfx, x, cy, "Feet", &mut self.show_feet);
        x += w + 12.0;
        let (_, w) = self.g.toggle(gfx, x, cy, "Frame box", &mut self.show_box);
        x += w + 12.0;
        let (_, w) = self.g.toggle(gfx, x, cy, "Health bar", &mut self.show_health);
        x += w + 12.0;
        sep(gfx, &mut x);
        x += self.g.text_mid(gfx, x, cy, FONT, "Shown as", DIM, false) + 6.0;
        let (k, _) = self.g.seg(gfx, x, y + 2.0, h - 4.0, &["Opponent", "Player"], self.side, &[]);
        if let Some(k) = k.filter(|k| *k != self.side) {
            self.side = k;
            self.key.clear();
            self.refit = true;
        }
        let sw = self.g.button_w(Some(Icon::Save), "Save", None);
        let tw = self.g.button_w(Some(Icon::Play), "Test", Some("Enter"));
        let sr = [TOOLS[0] + TOOLS[2] - 8.0 - sw, y, sw, h];
        let tr = [sr[0] - 6.0 - tw, y, tw, h];
        if self.g.button(gfx, "test", tr, Some(Icon::Play), "Test", Btn::Pink, Some("Enter"), false) {
            out = self.test();
        }
        self.g.tooltip("test", tr, "Play the song picked in the bottom bar with this character, as it is now (Enter)");
        if self.g.button(gfx, "save", sr, Some(Icon::Save), "Save", Btn::Primary, None, false) {
            self.save(false);
        }
        self.g.tooltip("save", sr, "Save character.json (Ctrl+S)");
        out
    }

    // ------------------------------------------------------------------
    // Left: animations, sheets, tip
    // ------------------------------------------------------------------

    /// The frame-name prefixes sheet `i` has (empty when unknown).
    pub(crate) fn sheet_prefixes(&self, i: usize) -> Vec<crate::rm_char::preview::PrefixInfo> {
        if i == 0 {
            return self.preview.prefixes.get("").cloned().unwrap_or_default();
        }
        let Some(sh) = self.ch.sheets.get(i) else { return vec![] };
        self.preview.prefixes.iter().find(|(k, _)| !k.is_empty() && (k.ends_with(&format!("/{}", sh.image)) || **k == sh.image)).map(|(_, v)| v.clone()).unwrap_or_default()
    }

    fn sheet_index(&self, a: &Anim) -> usize {
        a.sheet.as_ref().and_then(|s| self.ch.sheets.iter().position(|x| x.id == *s)).unwrap_or(0)
    }

    /// Whether animation `a`'s prefix matches frames on its sheet (None: the sheet wasn't read).
    pub(crate) fn prefix_found(&self, a: &Anim) -> Option<bool> {
        let list = self.sheet_prefixes(self.sheet_index(a));
        if list.is_empty() {
            return None;
        }
        Some(list.iter().any(|p| p.prefix.starts_with(&a.prefix) || a.prefix.starts_with(&p.prefix)))
    }

    fn left_panel(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        let tip_h = if self.tip { 86.0 } else { 0.0 };
        let sheets_h = 64.0 + self.ch.sheets.len().min(3) as f32 * 26.0;
        let anims_h = LEFT[3] - sheets_h - tip_h - if self.tip { 12.0 } else { 6.0 };
        let ar = [LEFT[0], LEFT[1], LEFT[2], anims_h];
        self.g.panel(gfx, ar, blur);
        let y0 = self.g.heading(gfx, ar, Icon::Film, "Animations");
        let count = format!("{}", self.ch.anims.len());
        self.g.text_mid(gfx, ar[0] + ar[2] - 12.0 - self.g.measure(&count, 10.5, false), ar[1] + 15.0, 10.5, &count, DIM, false);
        let order = self.anim_order();
        let groups: Vec<usize> = (0..3).filter(|g| order.iter().any(|n| anim_group(n) == *g)).collect();
        let rows = order.len() as f32 * 34.0 + groups.len() as f32 * 22.0 + 4.0;
        let area = [ar[0] + 8.0, y0 + 4.0, ar[2] - 10.0, anims_h - (y0 - ar[1]) - 44.0];
        let mut y = self.g.begin_scroll(gfx, "anims", area, rows);
        let w = area[2] - 12.0;
        let mut pick = None;
        for g in groups {
            let title = ["Dancing", "Singing", "Other"][g];
            self.g.text_mid(gfx, area[0] + 4.0, y + 11.0, 10.5, title, DIM, true);
            gfx.rect(area[0] + 10.0 + self.g.measure(title, 10.5, true), y + 11.0, w - 14.0 - self.g.measure(title, 10.5, true), 1.0, EDGE_DIM);
            y += 22.0;
            for n in order.iter().filter(|n| anim_group(n) == g) {
                let Some(a) = self.ch.anims.get(n).cloned() else { continue };
                let r = [area[0], y, w, 32.0];
                if *n == self.anim {
                    self.g.surface(gfx, Surf::ItemOn, r, 6.0);
                } else if self.g.hot(r) {
                    self.g.surface(gfx, Surf::Hover, r, 6.0);
                }
                let missing = self.prefix_found(&a) == Some(false);
                let icon = if missing { Icon::Warn } else if a.looped { Icon::Swap } else { Icon::Film };
                self.g.icon(gfx, icon, r[0] + 7.0, r[1] + 9.0, 13.0, if missing { rgba(GOLD, 1.0) } else { DIM });
                let name = self.g.fit(n, FONT, true, w - 110.0);
                self.g.text_mid(gfx, r[0] + 27.0, r[1] + 10.0, FONT, &name, TEXT, true);
                let pre = self.g.fit(&a.prefix, 10.0, false, w - 34.0);
                self.g.text_mid(gfx, r[0] + 27.0, r[1] + 23.0, 10.0, &pre, DIM, false);
                let off = format!("{}, {}", fmt_num(a.offset[0], 0), fmt_num(a.offset[1], 0));
                let ow = self.g.measure(&off, 10.0, false);
                self.g.text_mid(gfx, r[0] + w - 8.0 - ow, r[1] + 10.0, 10.0, &off, DIM, false);
                if missing {
                    self.g.tooltip(&format!("miss.{n}"), r, "No frames on the sheet start with this prefix");
                }
                if self.g.clicked(r) {
                    pick = Some(n.clone());
                }
                y += 34.0;
            }
        }
        self.g.end_scroll(gfx);
        if let Some(n) = pick {
            self.select_anim(&n);
            self.insp = 0;
        }
        let by = ar[1] + ar[3] - 38.0;
        let mut bx = ar[0] + 10.0;
        let items: [(&str, Icon, &str, &str); 3] = [("an.add", Icon::Plus, "Animation", "Add an animation"), ("an.dup", Icon::Dup, "", "Duplicate (Ctrl+D)"), ("an.del", Icon::Trash, "", "Delete (Del)")];
        for (id, icon, label, tip) in items {
            let bw = self.g.button_w(Some(icon), label, None);
            let r = [bx, by, bw, 28.0];
            if self.g.button(gfx, id, r, Some(icon), label, Btn::Normal, None, false) {
                match id {
                    "an.add" => self.open_add_anim(),
                    "an.dup" => self.duplicate_anim(),
                    _ => self.delete_anim(),
                }
            }
            self.g.tooltip(id, r, tip);
            bx += bw + 6.0;
        }
        // Sheets.
        let sr = [LEFT[0], ar[1] + ar[3] + 6.0, LEFT[2], sheets_h];
        self.g.panel(gfx, sr, blur);
        let y0 = self.g.heading(gfx, sr, Icon::Image, "Sheets");
        let area = [sr[0] + 8.0, y0 + 4.0, sr[2] - 10.0, sheets_h - 30.0 - 40.0];
        let sheets = self.ch.sheets.clone();
        let mut y = self.g.begin_scroll(gfx, "sheets", area, sheets.len() as f32 * 26.0);
        let w = area[2] - 12.0;
        let missing = self.preview.missing_images.clone();
        let mut del = None;
        for (i, sh) in sheets.iter().enumerate() {
            let r = [area[0], y, w, 24.0];
            if self.g.hot(r) {
                self.g.surface(gfx, Surf::Hover, r, 6.0);
            }
            let bad = missing.iter().any(|m| m.ends_with(&sh.image));
            self.g.icon(gfx, if bad { Icon::Warn } else { Icon::Image }, r[0] + 6.0, r[1] + 5.0, 13.0, if bad { rgba(GOLD, 1.0) } else { DIM });
            let label = if sh.image.is_empty() { "(no image yet)".to_owned() } else { sh.image.clone() };
            let label = self.g.fit(&label, FONT, false, w - 96.0);
            self.g.text_mid(gfx, r[0] + 26.0, r[1] + 12.0, FONT, &label, TEXT, false);
            let kind = match sh.kind.as_str() {
                "atlas" => "Animate",
                "packer" => "Packer",
                _ => "Sparrow",
            };
            let kw = self.g.measure(kind, 10.0, false);
            self.g.text_mid(gfx, r[0] + w - 26.0 - kw, r[1] + 12.0, 10.0, kind, DIM, false);
            if i > 0 {
                let dr = [r[0] + w - 20.0, r[1] + 3.0, 18.0, 18.0];
                self.g.icon(gfx, Icon::Trash, dr[0] + 2.0, dr[1] + 2.0, 13.0, [1.0, 1.0, 1.0, 0.7]);
                if self.g.clicked(dr) {
                    del = Some(i);
                }
            }
            if bad {
                self.g.tooltip(&format!("sh{i}"), r, "This picture or its frame file wasn't found");
            }
            y += 26.0;
        }
        self.g.end_scroll(gfx);
        if let Some(i) = del {
            let id = self.ch.sheets[i].id.clone();
            self.edit(|c| {
                c.sheets.remove(i);
                for (_, a) in c.anims.0.iter_mut() {
                    if a.sheet.as_deref() == Some(id.as_str()) {
                        a.sheet = None;
                    }
                }
            });
        }
        let br = [sr[0] + 10.0, sr[1] + sr[3] - 36.0, sr[2] - 20.0, 28.0];
        if self.g.button(gfx, "sheet.add", br, Some(Icon::Plus), "Add sheet", Btn::Normal, None, false) {
            if let Some((stem, kind)) = self.pick_sheet() {
                let id = (2..).map(|n| format!("sheet{n}")).find(|id| self.ch.sheets.iter().all(|s| s.id != *id)).unwrap_or_default();
                self.edit(|c| c.sheets.push(Sheet { id, image: stem, kind }));
            }
        }
        self.g.tooltip("sheet.add", br, "Add another sprite sheet or Animate atlas (pick its spritemap1.png); any animation can use its frames");
        if self.tip {
            let tr = [LEFT[0], LEFT[1] + LEFT[3] - tip_h, LEFT[2], tip_h];
            self.g.surface(gfx, Surf::Tip, tr, 10.0);
            self.g.text_base(gfx, tr[0] + 12.0, tr[1] + 20.0, FONT, "New here?", TEXT, true);
            self.g.paragraph(gfx, tr[0] + 12.0, tr[1] + 24.0, tr[2] - 24.0, 11.0, "Pick an animation, then drag the character (or use the arrow keys) until it lines up with the faint idle pose behind it.", TEXT);
            let xr = [tr[0] + tr[2] - 24.0, tr[1] + 6.0, 18.0, 18.0];
            self.g.icon(gfx, Icon::Close, xr[0] + 3.0, xr[1] + 3.0, 12.0, [1.0, 1.0, 1.0, 0.75]);
            if self.g.clicked(xr) {
                self.tip = false;
            }
        }
    }

    /// Pick a sprite sheet picture: one in the character's folder is used by
    /// name; one from elsewhere is copied in (with its frame file). A picture of
    /// an Animate atlas stands for its folder. Returns the sheet and its type.
    pub(crate) fn pick_sheet(&mut self) -> Option<(String, String)> {
        let p = crate::file_dialog::open_dialog("Sprite sheets", &["png"])?;
        self.take_sheet(&p)
    }

    pub(crate) fn take_sheet(&mut self, p: &std::path::Path) -> Option<(String, String)> {
        let atlas = p.parent().filter(|d| d.join("Animation.json").is_file()).map(|d| d.to_path_buf());
        let kind = if atlas.is_some() {
            "atlas"
        } else if !p.with_extension("xml").is_file() && p.with_extension("txt").is_file() {
            "packer"
        } else {
            "sparrow"
        }
        .to_owned();
        // What the sheet is called by: the picture without `.png`, or the atlas's folder.
        let named = atlas.clone().unwrap_or_else(|| p.with_extension(""));
        let stem = named.file_name()?.to_string_lossy().into_owned();
        let dir = self.char_dir();
        if named.parent() == Some(dir.as_path()) {
            return Some((stem, kind));
        }
        if let Ok(rel) = named.strip_prefix(&self.root) {
            return Some((format!("/{}", rel.to_string_lossy().replace('\\', "/")), kind));
        }
        if let Some(from) = atlas {
            let to = dir.join(&stem);
            let copied = std::fs::create_dir_all(&to).and_then(|_| {
                for f in std::fs::read_dir(&from)?.flatten().filter(|f| f.path().is_file()) {
                    let ext = f.path().extension().map(|x| x.to_string_lossy().to_lowercase());
                    if matches!(ext.as_deref(), Some("png" | "json")) {
                        std::fs::copy(f.path(), to.join(f.file_name()))?;
                    }
                }
                Ok(())
            });
            if let Err(e) = copied {
                self.flash(&format!("Couldn't copy {}: {e}", from.display()), true);
                return None;
            }
            self.flash(&format!("Copied {stem} into characters/{}/", self.id), false);
            self.preview.invalidate();
            self.key.clear();
            return Some((stem, kind));
        }
        let _ = std::fs::create_dir_all(&dir);
        for ext in ["png", "xml", "txt", "json"] {
            let src = p.with_extension(ext);
            if src.is_file() {
                if let Err(e) = std::fs::copy(&src, dir.join(format!("{stem}.{ext}"))) {
                    self.flash(&format!("Couldn't copy {}: {e}", src.display()), true);
                    return None;
                }
            }
        }
        self.flash(&format!("Copied {stem} into characters/{}/", self.id), false);
        self.preview.invalidate();
        self.key.clear();
        Some((stem, kind))
    }

    // ------------------------------------------------------------------
    // The canvas
    // ------------------------------------------------------------------

    fn vp_center(vp: [f32; 4]) -> [f32; 2] {
        [vp[0] + vp[2] / 2.0, vp[1] + vp[3] / 2.0]
    }

    pub(crate) fn to_screen(&self, p: [f32; 2]) -> [f32; 2] {
        let c = Self::vp_center(viewport());
        [c[0] + (p[0] - self.center[0]) * self.zoom, c[1] + (p[1] - self.center[1]) * self.zoom]
    }

    pub(crate) fn to_world(&self, s: (f32, f32)) -> [f32; 2] {
        let c = Self::vp_center(viewport());
        [(s.0 - c[0]) / self.zoom + self.center[0], (s.1 - c[1]) / self.zoom + self.center[1]]
    }

    fn view_cam(&self) -> GameCamera {
        cam_at(self.center, Self::vp_center(viewport()), self.zoom)
    }

    /// The character's drawn box on screen.
    fn char_box(&self) -> Option<[f32; 4]> {
        let a = self.preview.actor.as_ref()?;
        let b = a.drawn_box();
        let p = self.to_screen([b[0], b[1]]);
        Some([p[0], p[1], b[2] * self.zoom, b[3] * self.zoom])
    }

    fn center(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, CENTER, blur);
        let cy = CENTER[1] + BAR_H / 2.0;
        let mut x = CENTER[0] + 10.0;
        self.g.icon(gfx, Icon::Film, x, cy - 7.0, 14.0, WHITE);
        x += 20.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "Animation ", DIM, false);
        let shown = if self.anim.is_empty() { "—".to_owned() } else { self.anim.clone() };
        x += self.g.text_mid(gfx, x, cy, FONT, &shown, TEXT, true) + 14.0;
        if let Some((f, n)) = self.preview.frame_info() {
            x += self.g.text_mid(gfx, x, cy, FONT, "Frame ", DIM, false);
            x += self.g.text_mid(gfx, x, cy, FONT, &format!("{f} / {n}"), TEXT, true) + 14.0;
        }
        x += self.g.text_mid(gfx, x, cy, FONT, "Side ", DIM, false);
        let side = if self.side == 1 { "player (right)" } else { "opponent (left)" };
        x += self.g.text_mid(gfx, x, cy, FONT, side, TEXT, true);
        if self.mirrored_on(self.side) {
            self.g.text_mid(gfx, x + 6.0, cy, FONT, "· mirrored", rgba(GOLD, 1.0), true);
        }
        let vp = viewport();
        let cur = if inside(vp, self.g.input.mouse) {
            let p = self.to_world(self.g.input.mouse);
            let f = self.feet();
            format!("{}, {}", (p[0] - f[0]).round(), (p[1] - f[1]).round())
        } else {
            "—".into()
        };
        let cw = self.g.measure(&cur, FONT, true);
        let cx = CENTER[0] + CENTER[2] - 12.0 - cw;
        self.g.text_mid(gfx, cx, cy, FONT, &cur, TEXT, true);
        self.g.text_mid(gfx, cx - 6.0 - self.g.measure("From feet", FONT, false), cy, FONT, "From feet", DIM, false);
        gfx.rect(CENTER[0] + 1.0, CENTER[1] + BAR_H, CENTER[2] - 2.0, 1.0, EDGE_DIM);

        self.g.push_clip(gfx, vp);
        gfx.rect(vp[0], vp[1], vp[2], vp[3], rgba(0x1b2233, 1.0));
        let cell = 32.0;
        let mut yy = 0;
        let mut y = vp[1];
        while y < vp[1] + vp[3] {
            let mut x = vp[0] + if yy % 2 == 0 { 0.0 } else { cell };
            while x < vp[0] + vp[2] {
                gfx.rect(x, y, cell, cell, rgba(0x222a3d, 1.0));
                x += cell * 2.0;
            }
            y += cell;
            yy += 1;
        }
        self.draw_character(gfx);
        self.overlays(gfx, vp);
        self.g.pop_clip(gfx);
        if self.id.is_empty() {
            self.g.text_center(gfx, vp, 14.0, "Open a character, or make a new one, from the File menu.", DIM, false);
        } else if let Some(e) = self.preview.error.clone() {
            self.g.text_center(gfx, [vp[0] + 20.0, vp[1] + vp[3] / 2.0 - 20.0, vp[2] - 40.0, 40.0], 13.0, &e, rgba(0xff9c9c, 1.0), false);
        }
        self.offset_hud(gfx, vp);
        self.zoom_hud(gfx, vp);
        self.canvas_input(vp);
    }

    fn draw_character(&mut self, gfx: &mut Gfx) {
        let cam = self.view_cam();
        let idle = self.idle_name();
        let anim = self.anim.clone();
        let (ghost, onion) = (self.ghost, self.onion);
        let Some(a) = self.preview.actor.as_ref() else { return };
        // The idle pose behind, faint, to line the others up with.
        if ghost && !anim.is_empty() && anim != idle && a.current() != idle {
            if let Some(p) = a.pose_of(&idle) {
                a.draw_pose(gfx, &cam, &p, 0.32);
            }
        }
        if onion && a.has_anim(&anim) {
            let n = a.frames_of(&anim);
            let f = a.frame_number();
            if f > 0 {
                if let Some(p) = a.pose_at(&anim, f - 1) {
                    a.draw_pose(gfx, &cam, &p, 0.28);
                }
            }
            if f + 1 < n {
                if let Some(p) = a.pose_at(&anim, f + 1) {
                    a.draw_pose(gfx, &cam, &p, 0.16);
                }
            }
        }
        a.draw(gfx, &cam);
    }

    fn overlays(&mut self, gfx: &mut Gfx, vp: [f32; 4]) {
        if self.show_box {
            if let Some(b) = self.char_box() {
                outline(gfx, b, 1.0, [1.0, 1.0, 1.0, 0.55]);
                let label = format!("{} × {} px", (b[2] / self.zoom).round(), (b[3] / self.zoom).round());
                self.g.text_mid(gfx, b[0] + 4.0, b[1] - 9.0, 10.5, &label, [1.0, 1.0, 1.0, 0.8], false);
            }
        }
        if self.show_feet {
            let gold = rgba(GOLD, 1.0);
            let s = self.to_screen(self.feet());
            gfx.rect(s[0] - 90.0, s[1], 180.0, 1.0, [1.0, 1.0, 1.0, 0.25]);
            gfx.rect(s[0] - 13.0, s[1] - 1.0, 26.0, 2.0, gold);
            gfx.rect(s[0] - 1.0, s[1] - 12.0, 2.0, 24.0, gold);
            let label = "feet";
            let lw = self.g.measure(label, 10.5, true);
            self.g.text_mid(gfx, s[0] - lw / 2.0, s[1] + 20.0, 10.5, label, gold, true);
        }
        if self.show_points {
            let pts: Vec<String> = self.ch.points.iter().map(|(k, _)| k.to_string()).collect();
            for (i, n) in pts.iter().enumerate() {
                let Some(p) = self.point_pos(n) else { continue };
                let s = self.to_screen(p);
                let c = point_color(n, i);
                if self.sel_point.as_deref() == Some(n.as_str()) {
                    self.g.disc(gfx, s[0], s[1], 15.0, rgba(0x4fb3ff, 0.55));
                }
                self.g.disc(gfx, s[0], s[1], 10.0, [0.0, 0.0, 0.0, 0.5]);
                self.g.icon(gfx, if n == "camera" { Icon::Camera } else { Icon::Circle }, s[0] - 8.0, s[1] - 8.0, 16.0, c);
                let lw = self.g.measure(n, 10.5, true) + 12.0;
                let lr = [s[0] - lw / 2.0, s[1] + 13.0, lw, 16.0];
                self.g.surface_tinted(gfx, Surf::Solid, lr, 5.0, c);
                self.g.text_mid(gfx, lr[0] + 6.0, lr[1] + 8.0, 10.5, n, WHITE, true);
            }
        }
        if self.show_health {
            self.health_preview(gfx, vp);
        }
    }

    /// The health bar under the character, with its icon and colour.
    fn health_preview(&mut self, gfx: &mut Gfx, vp: [f32; 4]) {
        let bw = 380.0;
        let bx = vp[0] + (vp[2] - bw) / 2.0;
        let by = vp[1] + vp[3] - 30.0;
        let col = self.bar_color();
        let other = rgba(0x66ff33, 1.0);
        gfx.rect(bx - 3.0, by - 3.0, bw + 6.0, 16.0, [0.0, 0.0, 0.0, 0.85]);
        // This character's side of the bar.
        let half = bw / 2.0;
        if self.side == 1 {
            gfx.rect(bx, by, half, 10.0, rgba(0xff0000, 1.0));
            gfx.rect(bx + half, by, half, 10.0, col.unwrap_or(other));
        } else {
            gfx.rect(bx, by, half, 10.0, col.unwrap_or(rgba(0xff0000, 1.0)));
            gfx.rect(bx + half, by, half, 10.0, other);
        }
        if let Some(icon) = &self.preview.icon {
            let (iw, ih) = icon.size();
            let mul = 0.6;
            let x = bx + half - iw * mul / 2.0 + if self.side == 1 { iw * mul * 0.45 } else { -iw * mul * 0.45 };
            icon.draw_scaled(gfx, x, by + 5.0 - ih * mul / 2.0, mul, None);
        }
    }

    /// The health bar colour: the file's, else the icon's main colour.
    pub(crate) fn bar_color(&self) -> Option<[f32; 4]> {
        if let Some(c) = self.ch.icon.as_ref().and_then(|i| i.color.as_deref()).and_then(hex) {
            return Some(c);
        }
        self.preview.icon.as_ref().map(|i| [i.color[0], i.color[1], i.color[2], 1.0])
    }

    fn offset_hud(&mut self, gfx: &mut Gfx, vp: [f32; 4]) {
        let Some(off) = self.shown_offset() else { return };
        let r = [vp[0] + 10.0, vp[1] + 10.0, 170.0, 46.0];
        self.g.surface(gfx, Surf::Menu, r, 9.0);
        self.g.text_mid(gfx, r[0] + 10.0, r[1] + 14.0, 10.5, if self.editing_mirrored() { "Mirrored offset" } else { "Offset" }, DIM, false);
        let v = format!("{}, {}", fmt_num(off[0], 1), fmt_num(off[1], 1));
        self.g.text_mid(gfx, r[0] + 10.0, r[1] + 32.0, 14.0, &v, TEXT, true);
        self.g.text_mid(gfx, r[0] + 100.0, r[1] + 14.0, 10.5, "Arrows: 1px", DIM, false);
        self.g.text_mid(gfx, r[0] + 100.0, r[1] + 30.0, 10.5, "Shift: 10px", DIM, false);
    }

    fn zoom_hud(&mut self, gfx: &mut Gfx, vp: [f32; 4]) {
        let r = [vp[0] + vp[2] - 168.0, vp[1] + 10.0, 158.0, 32.0];
        self.g.surface(gfx, Surf::Menu, r, 9.0);
        let b = |x: f32| [x, r[1] + 3.0, 30.0, 26.0];
        if self.g.button(gfx, "zout", b(r[0] + 4.0), Some(Icon::Minus), "", Btn::Normal, None, false) {
            self.zoom = (self.zoom / 1.2).max(0.05);
        }
        let pct = format!("{}%", (self.zoom * 100.0).round());
        self.g.text_center(gfx, [r[0] + 36.0, r[1], 50.0, r[3]], FONT, &pct, TEXT, true);
        if self.g.button(gfx, "zin", b(r[0] + 88.0), Some(Icon::Plus), "", Btn::Normal, None, false) {
            self.zoom = (self.zoom * 1.2).min(4.0);
        }
        let fr = b(r[0] + 122.0);
        if self.g.button(gfx, "zfit", fr, Some(Icon::Frame), "", Btn::Normal, None, false) {
            self.fit_view();
        }
        self.g.tooltip("zfit", fr, "Fit the character (F)");
    }

    /// The point under the mouse.
    fn pick_point(&self, m: (f32, f32)) -> Option<String> {
        if !self.show_points {
            return None;
        }
        for (k, _) in self.ch.points.iter().collect::<Vec<_>>().into_iter().rev() {
            if let Some(p) = self.point_pos(k) {
                let s = self.to_screen(p);
                if (s[0] - m.0).hypot(s[1] - m.1) < 14.0 {
                    return Some(k.to_string());
                }
            }
        }
        None
    }

    fn canvas_input(&mut self, vp: [f32; 4]) {
        let m = self.g.input.mouse;
        let over = self.g.hot(vp);
        let wheel = if over { self.g.wheel_over(vp) } else { 0.0 };
        if wheel != 0.0 {
            let before = self.to_world(m);
            self.zoom = (self.zoom * 1.15f32.powf(wheel)).clamp(0.05, 4.0);
            let after = self.to_world(m);
            self.center[0] += before[0] - after[0];
            self.center[1] += before[1] - after[1];
        }
        if over && (self.g.input.pressed[2] || (self.g.input.pressed[0] && self.tool == Tool::Pan)) {
            let _ = self.g.clicked(vp);
            self.drag = Drag::Pan { m0: m, c0: self.center };
        } else if over && self.g.input.pressed[0] && self.g.clicked(vp) {
            if let Some(p) = self.pick_point(m) {
                let orig = self.ch.points.get(&p).copied().unwrap_or([0.0; 2]);
                self.sel_point = Some(p.clone());
                self.drag = Drag::Point { name: p, m0: m, orig, moved: false };
            } else if self.tool == Tool::Point {
                self.sel_point = None;
                self.drag = Drag::Pan { m0: m, c0: self.center };
            } else if let Some(off) = self.shown_offset() {
                self.sel_point = None;
                let whole = self.g.input.shift;
                let orig = if whole { self.ch.anchor } else { off };
                self.drag = Drag::Offset { m0: m, orig, whole, moved: false };
            } else {
                self.drag = Drag::Pan { m0: m, c0: self.center };
            }
        }
        let held = self.g.input.down[0] || self.g.input.down[2];
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::None => {}
            Drag::Pan { m0, c0 } => {
                if held {
                    self.center = [c0[0] - (m.0 - m0.0) / self.zoom, c0[1] - (m.1 - m0.1) / self.zoom];
                    self.g.cursor = winit::window::CursorIcon::Grabbing;
                    self.drag = Drag::Pan { m0, c0 };
                }
            }
            Drag::Offset { m0, orig, whole, mut moved } => {
                if held {
                    let (dx, dy) = ((m.0 - m0.0) / self.zoom, (m.1 - m0.1) / self.zoom);
                    if moved || dx.abs() * self.zoom > 2.0 || dy.abs() * self.zoom > 2.0 {
                        if !moved {
                            self.checkpoint();
                            moved = true;
                        }
                        let (dx, dy) = (dx.round() as f64, dy.round() as f64);
                        if whole {
                            self.ch.anchor = [orig[0] + dx, orig[1] + dy];
                        } else {
                            let n = self.anim.clone();
                            let m = self.editing_mirrored();
                            if let Some(a) = self.ch.anims.get_mut(&n) {
                                let v = [orig[0] - dx, orig[1] - dy];
                                if m {
                                    a.offset_mirrored = Some(v);
                                } else {
                                    a.offset = v;
                                }
                            }
                        }
                        self.g.cursor = winit::window::CursorIcon::Move;
                    }
                    self.drag = Drag::Offset { m0, orig, whole, moved };
                }
            }
            Drag::Point { name, m0, orig, mut moved } => {
                if held {
                    let (dx, dy) = ((m.0 - m0.0) / self.zoom, (m.1 - m0.1) / self.zoom);
                    if moved || dx.abs() * self.zoom > 2.0 || dy.abs() * self.zoom > 2.0 {
                        if !moved {
                            self.checkpoint();
                            moved = true;
                        }
                        let sign = if name != "camera" && self.preview.actor.as_ref().is_some_and(|a| a.flip_x != self.ch.flip) { -1.0 } else { 1.0 };
                        if let Some(p) = self.ch.points.get_mut(&name) {
                            *p = [orig[0] + (dx.round() as f64) * sign, orig[1] + dy.round() as f64];
                        }
                        self.g.cursor = winit::window::CursorIcon::Move;
                    }
                    self.drag = Drag::Point { name, m0, orig, moved };
                }
            }
        }
        if over && matches!(self.drag, Drag::None) {
            if self.tool == Tool::Pan {
                self.g.cursor = winit::window::CursorIcon::Grab;
            } else if self.pick_point(m).is_some() || (self.tool == Tool::Offset && self.char_box().is_some_and(|b| inside(b, m))) {
                self.g.cursor = winit::window::CursorIcon::Move;
            }
        }
    }

    // ------------------------------------------------------------------
    // Inspector
    // ------------------------------------------------------------------

    fn inspector(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, RIGHT, blur);
        let tr = [RIGHT[0] + 8.0, RIGHT[1] + 8.0, RIGHT[2] - 16.0, 28.0];
        if let Some(i) = self.g.tabs(gfx, tr, &["Animation", "Character", "Points", "Icon & Death"], self.insp) {
            self.insp = i;
        }
        let area = [RIGHT[0] + 10.0, tr[1] + tr[3] + 10.0, RIGHT[2] - 14.0, RIGHT[3] - (tr[3] + 26.0)];
        let w = area[2] - 14.0;
        let content = match self.insp {
            0 => 720.0,
            1 => self.char_h,
            2 => 140.0 + self.ch.points.len() as f32 * 40.0,
            _ => 700.0,
        };
        let y = self.g.begin_scroll(gfx, "insp", area, content);
        match self.insp {
            0 => self.insp_anim(gfx, area[0], y, w),
            1 => {
                let end = self.insp_char(gfx, area[0], y, w);
                self.char_h = end - y + 10.0;
                end
            }
            2 => self.insp_points(gfx, area[0], y, w),
            _ => self.insp_icon(gfx, area[0], y, w),
        };
        self.g.end_scroll(gfx);
    }

    fn row(&self, gfx: &mut Gfx, x: f32, y: f32, label: &str) -> f32 {
        self.g.text_mid(gfx, x, y + 13.0, FONT, label, DIM, false);
        x + 92.0
    }

    #[allow(clippy::too_many_arguments)]
    fn num(&mut self, gfx: &mut Gfx, id: &str, r: [f32; 4], v: f64, step: f64, dec: usize, min: f64, max: f64) -> Option<f64> {
        let mut x = v;
        self.g.number(gfx, id, r, &mut x, step, dec, min, max).then_some(x)
    }

    #[allow(clippy::too_many_arguments)]
    fn pair(&mut self, gfx: &mut Gfx, id: &str, x: f32, y: f32, w: f32, labels: [&str; 2], v: [f64; 2], step: f64, dec: usize) -> Option<[f64; 2]> {
        let half = (w - 8.0) / 2.0;
        let mut out = None;
        for k in 0..2 {
            let bx = x + k as f32 * (half + 8.0);
            self.g.text_mid(gfx, bx, y + 13.0, FONT, labels[k], DIM, false);
            let r = [bx + 14.0, y, half - 14.0, 26.0];
            if let Some(n) = self.num(gfx, &format!("{id}.{k}"), r, v[k], step, dec, -1e6, 1e6) {
                let mut nv = v;
                nv[k] = n;
                out = Some(nv);
            }
        }
        out
    }

    fn insp_anim(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y;
        let Some(a) = self.ch.anims.get(&self.anim).cloned() else {
            return y + self.g.paragraph(gfx, x, y, w, 11.0, "No animation selected. Pick one on the left, or add one with **+ Animation**.", DIM);
        };
        let fx = self.row(gfx, x, y, "Name");
        let name = self.anim.clone();
        if let Some(t) = self.g.field(gfx, "an.name", [fx, y, x + w - fx, 26.0], &name, "name", true) {
            self.rename_anim(&t);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Sheet");
        let sheets: Vec<String> = self.ch.sheets.iter().map(|s| if s.image.is_empty() { s.id.clone() } else { s.image.rsplit('/').next().unwrap_or(&s.image).to_owned() }).collect();
        let si = self.sheet_index(&a);
        if let Some(k) = self.g.dropdown(gfx, "an.sheet", [fx, y, x + w - fx, 26.0], &sheets, Some(si), sheets.len() > 1) {
            let id = (k > 0).then(|| self.ch.sheets[k].id.clone());
            self.edit_anim(|a| a.sheet = id);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Frames");
        let prefixes = self.sheet_prefixes(si);
        if prefixes.is_empty() {
            if let Some(t) = self.g.field(gfx, "an.prefix", [fx, y, x + w - fx, 26.0], &a.prefix, "frame name prefix", true) {
                self.edit_anim(|a| a.prefix = t);
            }
        } else {
            let items: Vec<String> = prefixes.iter().map(|p| format!("{} ({} frames)", p.prefix.trim_end(), p.frames)).collect();
            let cur = prefix_match(&prefixes, &a.prefix);
            if let Some(k) = self.g.dropdown(gfx, "an.prefix.pick", [fx, y, x + w - fx, 26.0], &items, cur, true) {
                let p = prefixes[k].prefix.clone();
                let sym = prefixes[k].symbol;
                self.edit_anim(|a| {
                    a.prefix = p;
                    a.atlas_by = sym.then(|| "symbol".to_owned());
                });
            }
            y += 30.0;
            if let Some(t) = self.g.field(gfx, "an.prefix", [fx, y, x + w - fx, 26.0], &a.prefix, "or type a prefix", true) {
                self.edit_anim(|a| a.prefix = t);
            }
        }
        y += 34.0;
        if self.prefix_found(&a) == Some(false) {
            self.g.icon(gfx, Icon::Warn, x, y + 1.0, 13.0, rgba(GOLD, 1.0));
            y += self.g.paragraph(gfx, x + 18.0, y, w - 18.0, 11.0, "No frames on this sheet start with this name. Pick one from the list.", rgba(GOLD, 1.0)) + 8.0;
        }
        let fx = self.row(gfx, x, y, "Frame numbers");
        let list = a.frames.iter().map(|f| f.to_string()).collect::<Vec<_>>().join(", ");
        if let Some(t) = self.g.field(gfx, "an.frames", [fx, y, x + w - fx, 26.0], &list, "all, in order", true) {
            let frames: Vec<i32> = t.split([',', ' ']).filter_map(|s| s.trim().parse().ok()).collect();
            self.edit_anim(|a| a.frames = frames);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Speed");
        if let Some(v) = self.num(gfx, "an.fps", [fx, y, 70.0, 26.0], a.fps, 1.0, 0, 1.0, 120.0) {
            self.edit_anim(|a| a.fps = v);
        }
        self.g.text_mid(gfx, fx + 78.0, y + 13.0, FONT, "frames per second", DIM, false);
        y += 34.0;
        let fx = self.row(gfx, x, y, "Loop");
        let mut lp = a.looped;
        if self.g.toggle(gfx, fx, y + 13.0, "Repeat while it plays", &mut lp).0 {
            self.edit_anim(|a| a.looped = lp);
        }
        y += 34.0;
        y = self.g.group(gfx, x, y, w, "Offset");
        let fx = self.row(gfx, x, y, "Offset");
        if let Some(v) = self.pair(gfx, "an.off", fx, y, x + w - fx, ["X", "Y"], a.offset, 1.0, 1) {
            self.edit_anim(|a| a.offset = v);
        }
        y += 34.0;
        // Nudge buttons.
        let bx = x + 92.0;
        let mut nudge = None;
        for (id, icon_dx, r, d) in [
            ("nu.up", 0, [bx + 30.0, y, 28.0, 24.0], [0.0, -1.0]),
            ("nu.left", 1, [bx, y + 27.0, 28.0, 24.0], [-1.0, 0.0]),
            ("nu.down", 2, [bx + 30.0, y + 27.0, 28.0, 24.0], [0.0, 1.0]),
            ("nu.right", 3, [bx + 60.0, y + 27.0, 28.0, 24.0], [1.0, 0.0]),
        ] {
            let label = ["Up", "Left", "Down", "Right"][icon_dx];
            if self.g.button(gfx, id, r, None, &label[..1], Btn::Normal, None, false) {
                nudge = Some(d);
            }
            self.g.tooltip(id, r, &format!("Move the drawn character {} 1 px (Shift: 10)", label.to_lowercase()));
        }
        if let Some(d) = nudge {
            let s = if self.g.input.shift { 10.0 } else { 1.0 };
            self.nudge([d[0] * s, d[1] * s], false);
        }
        let rr = [bx + 100.0, y + 27.0, x + w - bx - 100.0, 24.0];
        if self.g.button(gfx, "an.zero", rr, None, "Reset", Btn::Normal, None, false) {
            self.edit_anim(|a| a.offset = [0.0, 0.0]);
        }
        y += 60.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Drag the character on the canvas, or use the arrow keys, until it lines up with the faint idle pose.", DIM) + 10.0;
        let fx = self.row(gfx, x, y, "When mirrored");
        let mut own = a.offset_mirrored.is_some();
        if self.g.toggle(gfx, fx, y + 13.0, "Its own offset", &mut own).0 {
            self.edit_anim(|a| a.offset_mirrored = own.then_some(a.offset));
        }
        y += 30.0;
        if let Some(om) = a.offset_mirrored {
            if let Some(v) = self.pair(gfx, "an.offm", fx, y, x + w - fx, ["X", "Y"], om, 1.0, 1) {
                self.edit_anim(|a| a.offset_mirrored = Some(v));
            }
            y += 34.0;
        }
        let note = if self.ch.other_side != "mirror" {
            "Only used when the character is set to Mirror on the other side (Character tab)."
        } else if self.mirrored_on(self.side) {
            "The character is mirrored here: dragging edits the mirrored offset when it has one."
        } else {
            "Switch Shown as to the other side to see and drag the mirrored pose."
        };
        y += self.g.paragraph(gfx, x, y, w, 11.0, note, DIM) + 10.0;
        y = self.g.group(gfx, x, y, w, "Flip");
        let (mut fl, mut fly) = (a.flip, a.flip_y);
        let (c1, _) = self.g.toggle(gfx, x, y + 13.0, "Sideways", &mut fl);
        let (c2, _) = self.g.toggle(gfx, x + 120.0, y + 13.0, "Upside down", &mut fly);
        if c1 || c2 {
            self.edit_anim(|a| {
                a.flip = fl;
                a.flip_y = fly;
            });
        }
        y += 34.0;
        y = self.g.group(gfx, x, y, w, "Used for");
        y += self.g.paragraph(gfx, x, y, w, 11.0, &used_for(&self.anim), DIM) + 8.0;
        let sings = ["singLEFT", "singDOWN", "singUP", "singRIGHT"];
        if self.anim.starts_with("sing") && !self.anim.contains("miss") && sings.iter().all(|s| self.ch.anims.get(&format!("{s}miss")).is_none()) {
            self.g.icon(gfx, Icon::Warn, x, y + 1.0, 13.0, rgba(GOLD, 1.0));
            y += self.g.paragraph(gfx, x + 18.0, y, w - 18.0, 11.0, "This character has no miss poses (singLEFTmiss and so on), so misses show the sing pose.", DIM) + 6.0;
        }
        y
    }

    fn insp_char(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y;
        let c = self.ch.clone();
        let fx = self.row(gfx, x, y, "Name");
        if let Some(t) = self.g.field(gfx, "ch.name", [fx, y, x + w - fx, 26.0], &c.name, "shown in menus", true) {
            self.edit(|c| c.name = t);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Folder");
        let folder = format!("characters/{}/", self.id);
        self.g.field(gfx, "ch.folder", [fx, y, x + w - fx, 26.0], &folder, "", false);
        y += 34.0;
        let fx = self.row(gfx, x, y, "Scale");
        if let Some(v) = self.num(gfx, "ch.scale", [fx, y, 80.0, 26.0], c.scale, 0.05, 2, 0.05, 20.0) {
            self.edit(|c| c.scale = v);
            self.refit = true;
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Pixel art");
        let mut px = !c.smooth;
        if self.g.toggle(gfx, fx, y + 13.0, "No smoothing", &mut px).0 {
            self.edit(|c| c.smooth = !px);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Flip art");
        let mut fl = c.flip;
        if self.g.toggle(gfx, fx, y + 13.0, "Draw it mirrored", &mut fl).0 {
            self.edit(|c| c.flip = fl);
        }
        y += 34.0;
        y = self.g.group(gfx, x, y, w, "Facing and sides");
        let fx = self.row(gfx, x, y, "Drawn facing");
        let cur = match c.faces.as_deref() {
            Some("left") => 0,
            Some("right") => 1,
            _ => 2,
        };
        let (k, _) = self.g.seg(gfx, fx, y + 2.0, 22.0, &["Left", "Right", "Not set"], cur, &[]);
        if let Some(k) = k.filter(|k| *k != cur) {
            self.edit(|c| c.faces = [Some("left".to_owned()), Some("right".to_owned()), None][k].clone());
        }
        y += 34.0;
        self.g.text_mid(gfx, x, y + 8.0, FONT, "On the side it wasn't drawn for", DIM, false);
        y += 20.0;
        let mirror = c.other_side == "mirror";
        let (k, _) = self.g.seg(gfx, x, y, 24.0, &["Keep as drawn", "Mirror"], mirror as usize, &[]);
        if let Some(k) = k.filter(|k| (*k == 1) != mirror) {
            self.edit(|c| c.other_side = if k == 1 { "mirror" } else { "keep" }.to_owned());
        }
        y += 32.0;
        let help = if mirror {
            "Mirror: on the other side the art is flipped and left and right sings swap, so the character always faces the middle."
        } else {
            "Keep as drawn: the art stays the way it was drawn on either side (Psych and V-Slice behaviour)."
        };
        y += self.g.paragraph(gfx, x, y, w, 11.0, help, DIM) + 8.0;
        if c.faces.is_none() && mirror {
            self.g.icon(gfx, Icon::Warn, x, y + 1.0, 13.0, rgba(GOLD, 1.0));
            y += self.g.paragraph(gfx, x + 18.0, y, w - 18.0, 11.0, "Set which way the art faces, or Mirror can't tell which side to flip on.", rgba(GOLD, 1.0)) + 8.0;
        }
        y = self.mirror_previews(gfx, x, y, w) + 10.0;
        y = self.g.group(gfx, x, y, w, "Placement");
        let fx = self.row(gfx, x, y, "Feet shift");
        if let Some(v) = self.pair(gfx, "ch.anchor", fx, y, x + w - fx, ["X", "Y"], c.anchor, 1.0, 1) {
            self.edit(|c| c.anchor = v);
        }
        y += 34.0;
        let hb = c.hitbox.unwrap_or([0.0; 4]);
        let fx = self.row(gfx, x, y, "Hitbox corner");
        if let Some(v) = self.pair(gfx, "ch.hitat", fx, y, x + w - fx, ["X", "Y"], [hb[0], hb[1]], 1.0, 1) {
            self.edit(|c| c.hitbox = Some([v[0], v[1], hb[2], hb[3]]));
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Hitbox size");
        if let Some(v) = self.pair(gfx, "ch.hitsize", fx, y, x + w - fx, ["W", "H"], [hb[2], hb[3]], 1.0, 1) {
            let size = [v[0].max(0.0), v[1].max(0.0)];
            // No size: no hitbox of its own.
            self.edit(|c| c.hitbox = (size != [0.0; 2]).then_some([hb[0], hb[1], size[0], size[1]]));
        }
        y += 34.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Hitbox: the box scripts read the character's position and middle from, with its top left corner measured from the feet. Size 0 uses the first pose's frame.", DIM) + 10.0;
        let fx = self.row(gfx, x, y, "Camera drift");
        if let Some(v) = self.pair(gfx, "ch.par", fx, y, x + w - fx, ["X", "Y"], c.parallax, 0.05, 2) {
            self.edit(|c| c.parallax = v);
        }
        y += 34.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Camera drift: how much the character moves when the camera moves. 1 moves with the stage floor; less drifts like the background. The stage's slot sets it unless this is changed.", DIM) + 10.0;
        y = self.g.group(gfx, x, y, w, "Dancing and singing");
        let fx = self.row(gfx, x, y, "Dance every");
        if let Some(v) = self.num(gfx, "ch.every", [fx, y, 70.0, 26.0], c.dance.every, 0.25, 2, 0.25, 16.0) {
            self.edit(|c| c.dance.every = v);
        }
        self.g.text_mid(gfx, fx + 78.0, y + 13.0, FONT, "beats", DIM, false);
        y += 34.0;
        let fx = self.row(gfx, x, y, "Starts with");
        let mut names: Vec<String> = vec!["(the idle)".into()];
        names.extend(self.anim_order());
        let cur = c.dance.start.as_ref().and_then(|s| names.iter().position(|n| n == s)).unwrap_or(0);
        if let Some(k) = self.g.dropdown(gfx, "ch.start", [fx, y, x + w - fx, 26.0], &names, Some(cur), true) {
            let v = (k > 0).then(|| names[k].clone());
            self.edit(|c| c.dance.start = v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Hold a sing");
        if let Some(v) = self.num(gfx, "ch.sing", [fx, y, 70.0, 26.0], c.sing.time, 1.0, 1, 1.0, 64.0) {
            self.edit(|c| c.sing.time = v);
        }
        self.g.text_mid(gfx, fx + 78.0, y + 13.0, FONT, "steps, then dance", DIM, false);
        y += 34.0;
        self.g.text_mid(gfx, x, y + 8.0, FONT, "A note is sung during another animation", DIM, false);
        y += 20.0;
        let cuts = c.sing.interrupts;
        let (k, _) = self.g.seg(gfx, x, y, 24.0, &["Finish it first", "Interrupt it"], cuts as usize, &[]);
        if let Some(k) = k.filter(|k| (*k == 1) != cuts) {
            self.edit(|c| c.sing.interrupts = k == 1);
        }
        y += 32.0;
        let help = if cuts {
            "Interrupt it: singing a note cuts off animations like \"hey\" or \"ugh\" right away (Psych and Codename behaviour)."
        } else {
            "Finish it first: animations like \"hey\" or \"ugh\" play to the end, and notes sung meanwhile don't move the character (base game behaviour)."
        };
        y += self.g.paragraph(gfx, x, y, w, 11.0, help, DIM) + 10.0;
        y
    }

    /// Two small pictures: the character singing a LEFT note as the opponent
    /// and as the player, as the game would show it.
    fn mirror_previews(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        let tw = (w - 8.0) / 2.0;
        let th = 96.0;
        let base_flip = self.ch.flip;
        let mirrors = [self.mirrored_on(0), self.mirrored_on(1)];
        let Some(a) = self.preview.actor.as_mut() else { return y };
        let was = a.flip_x;
        for side in 0..2 {
            let r = [x + side as f32 * (tw + 8.0), y, tw, th];
            gfx.rect(r[0], r[1], r[2], r[3], [0.0, 0.0, 0.0, 0.3]);
            outline(gfx, r, 1.0, EDGE_DIM);
            // V-Slice turns the player's character around; Mirror turns it back.
            let mut flip = base_flip ^ (side == 1);
            if mirrors[side] {
                flip = !flip;
            }
            let swap = mirrors[side];
            let name = if swap { "singRIGHT" } else { "singLEFT" };
            let pose = a.pose_of(name).or_else(|| a.pose_of(a.current()).or(None));
            a.flip_x = flip;
            if let Some(p) = pose {
                let [aw, ah] = a.size();
                let z = ((tw - 10.0) / aw.max(1.0)).min((th - 22.0) / ah.max(1.0));
                let cam = cam_at([a.x + aw / 2.0, a.y + ah / 2.0], [r[0] + tw / 2.0, r[1] + (th - 14.0) / 2.0], z);
                let clip = [r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0];
                self.g.push_clip(gfx, clip);
                a.draw_pose(gfx, &cam, &p, 1.0);
                self.g.pop_clip(gfx);
            }
            let label = format!("As {} · LEFT plays {}", if side == 1 { "player" } else { "opponent" }, if swap { "RIGHT" } else { "LEFT" });
            let label = self.g.fit(&label, 10.0, false, tw - 8.0);
            self.g.text_mid(gfx, r[0] + 5.0, r[1] + th - 8.0, 10.0, &label, DIM, false);
        }
        a.flip_x = was;
        y + th
    }

    fn insp_points(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Named spots on the character. Drag them on the canvas with the **Points** tool, or type them here.", DIM) + 10.0;
        let pts: Vec<(String, [f64; 2])> = self.ch.points.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let mut del = None;
        for (i, (n, p)) in pts.iter().enumerate() {
            let r = [x, y, w, 34.0];
            let on = self.sel_point.as_deref() == Some(n.as_str());
            self.g.surface(gfx, if on { Surf::ItemOn } else { Surf::Item }, r, 7.0);
            self.g.disc(gfx, r[0] + 12.0, r[1] + 17.0, 5.5, point_color(n, i));
            let nm = self.g.fit(n, FONT, true, 60.0);
            self.g.text_mid(gfx, r[0] + 24.0, r[1] + 17.0, FONT, &nm, TEXT, true);
            let fw = w - 92.0 - 26.0;
            if let Some(v) = self.pair(gfx, &format!("pt.{n}"), r[0] + 88.0, r[1] + 4.0, fw, ["X", "Y"], *p, 1.0, 0) {
                let n2 = n.clone();
                self.edit(|c| {
                    if let Some(pp) = c.points.get_mut(&n2) {
                        *pp = v;
                    }
                });
            }
            if n != "camera" {
                let dr = [r[0] + w - 24.0, r[1] + 8.0, 18.0, 18.0];
                self.g.icon(gfx, Icon::Trash, dr[0] + 2.0, dr[1] + 2.0, 13.0, [1.0, 1.0, 1.0, 0.7]);
                if self.g.clicked(dr) {
                    del = Some(n.clone());
                }
            }
            if self.g.clicked([r[0], r[1], 86.0, r[3]]) {
                self.sel_point = Some(n.clone());
            }
            y += 40.0;
        }
        if let Some(n) = del {
            self.delete_point(&n);
        }
        if pts.iter().all(|(n, _)| n != "camera") {
            let bw = self.g.button_w(Some(Icon::Camera), "Add camera point", None);
            if self.g.button(gfx, "pt.cam", [x, y, bw, 28.0], Some(Icon::Camera), "Add camera point", Btn::Normal, None, false) {
                self.add_point("camera");
            }
            y += 36.0;
        }
        let bw = self.g.button_w(Some(Icon::Plus), "Add point", None);
        if self.g.button(gfx, "pt.add", [x, y, bw, 28.0], Some(Icon::Plus), "Add point", Btn::Normal, None, false) {
            self.modal = Modal::AddPoint { name: String::new() };
        }
        y += 38.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "**camera** is measured from the character's middle: it moves where the camera aims when this character sings, on top of the stage's camera node. Other points (like **mouth**) are measured from the feet, for scripts.", DIM);
        y
    }

    fn insp_icon(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y;
        let icon = self.ch.icon.clone().unwrap_or(CharIcon { image: None, scale: 1.0, flip: false, smooth: true, offset: [0.0; 2], color: None });
        macro_rules! set_icon {
            ($f:expr) => {{
                let f = $f;
                self.edit(|c| {
                    let i = c.icon.get_or_insert(CharIcon { image: None, scale: 1.0, flip: false, smooth: true, offset: [0.0; 2], color: None });
                    f(i);
                })
            }};
        }
        // The two faces.
        let fw = 96.0;
        let gap = (w - fw * 2.0) / 3.0;
        for (k, face) in ["Normal", "Losing"].iter().enumerate() {
            let r = [x + gap + k as f32 * (fw + gap), y, fw, fw];
            gfx.rect(r[0], r[1], r[2], r[3], [0.0, 0.0, 0.0, 0.3]);
            outline(gfx, r, 1.0, EDGE_DIM);
            if let Some(ic) = self.preview.icon.as_mut() {
                ic.set_face(if k == 0 { "normal" } else { "losing" });
                let (iw, ih) = ic.size();
                let mul = (fw - 8.0) / iw.max(ih).max(1.0);
                ic.draw_scaled(gfx, r[0] + (fw - iw * mul) / 2.0, r[1] + (fw - ih * mul) / 2.0, mul, Some(false));
                ic.set_face("normal");
            }
            self.g.text_center(gfx, [r[0], r[1] + fw + 2.0, fw, 16.0], 10.5, face, DIM, false);
        }
        if self.preview.icon.is_none() {
            self.g.text_center(gfx, [x, y + fw / 2.0 - 8.0, w, 16.0], 11.0, "No icon found", rgba(GOLD, 1.0), false);
        }
        y += fw + 26.0;
        let fx = self.row(gfx, x, y, "Icon");
        let img = icon.image.clone().unwrap_or_default();
        if let Some(t) = self.g.field(gfx, "ic.img", [fx, y, x + w - fx, 26.0], &img, &format!("{} (its own icon.png)", self.id), true) {
            set_icon!(move |i: &mut CharIcon| i.image = (!t.trim().is_empty()).then(|| t.trim().to_owned()));
            self.preview.invalidate();
            self.key.clear();
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Scale");
        if let Some(v) = self.num(gfx, "ic.scale", [fx, y, 80.0, 26.0], icon.scale, 0.05, 2, 0.05, 10.0) {
            set_icon!(move |i: &mut CharIcon| i.scale = v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Offset");
        if let Some(v) = self.pair(gfx, "ic.off", fx, y, x + w - fx, ["X", "Y"], icon.offset, 1.0, 0) {
            set_icon!(move |i: &mut CharIcon| i.offset = v);
        }
        y += 34.0;
        let (mut fl, mut px) = (icon.flip, !icon.smooth);
        let (c1, _) = self.g.toggle(gfx, fx, y + 13.0, "Flip", &mut fl);
        let (c2, _) = self.g.toggle(gfx, fx + 80.0, y + 13.0, "Pixel art", &mut px);
        if c1 || c2 {
            set_icon!(move |i: &mut CharIcon| {
                i.flip = fl;
                i.smooth = !px;
            });
        }
        y += 34.0;
        y = self.g.group(gfx, x, y, w, "Health bar colour");
        let col = icon.color.clone().unwrap_or_default();
        let sw = [x, y, 34.0, 26.0];
        let shown = self.bar_color().unwrap_or([0.3, 0.3, 0.3, 1.0]);
        gfx.rect(sw[0], sw[1], sw[2], sw[3], shown);
        outline(gfx, sw, 1.0, [1.0, 1.0, 1.0, 0.5]);
        if let Some(t) = self.g.field(gfx, "ic.color", [x + 42.0, y, 96.0, 26.0], &col, "from the icon", true) {
            let t = t.trim().to_owned();
            let v = (!t.is_empty()).then(|| if t.starts_with('#') { t.clone() } else { format!("#{t}") });
            set_icon!(move |i: &mut CharIcon| i.color = v);
        }
        let pw = self.g.button_w(None, "Pick from icon", None);
        if self.g.button(gfx, "ic.pick", [x + 146.0, y, pw, 26.0], None, "Pick from icon", Btn::Normal, None, false) {
            if let Some(ic) = &self.preview.icon {
                let c = ic.color;
                let v = format!("#{:02x}{:02x}{:02x}", (c[0] * 255.0).round() as u8, (c[1] * 255.0).round() as u8, (c[2] * 255.0).round() as u8);
                set_icon!(move |i: &mut CharIcon| i.color = Some(v));
            }
        }
        y += 34.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Used by the **Colored Health Bar** option. Left empty, the game uses the icon's main colour.", DIM) + 10.0;
        y = self.g.group(gfx, x, y, w, "Game over");
        let d = self.ch.death.clone().unwrap_or(Death { camera: [0.0; 2], zoom: 1.0, delay: 0.0 });
        macro_rules! set_death {
            ($f:expr) => {{
                let f = $f;
                self.edit(|c| {
                    let d = c.death.get_or_insert(Death { camera: [0.0; 2], zoom: 1.0, delay: 0.0 });
                    f(d);
                })
            }};
        }
        let fx = self.row(gfx, x, y, "Camera shift");
        if let Some(v) = self.pair(gfx, "de.cam", fx, y, x + w - fx, ["X", "Y"], d.camera, 1.0, 0) {
            set_death!(move |d: &mut Death| d.camera = v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Camera zoom");
        if let Some(v) = self.num(gfx, "de.zoom", [fx, y, 80.0, 26.0], d.zoom, 0.05, 2, 0.1, 5.0) {
            set_death!(move |d: &mut Death| d.zoom = v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Wait");
        if let Some(v) = self.num(gfx, "de.delay", [fx, y, 80.0, 26.0], d.delay, 0.1, 2, 0.0, 10.0) {
            set_death!(move |d: &mut Death| d.delay = v);
        }
        self.g.text_mid(gfx, fx + 88.0, y + 13.0, FONT, "seconds", DIM, false);
        y += 34.0;
        let has_death = ["firstDeath", "deathLoop", "deathConfirm"].iter().all(|n| self.ch.anims.get(n).is_some());
        let msg = if has_death { "This character has its own death animations (firstDeath, deathLoop, deathConfirm)." } else { "No death animations: the game over uses the stage's or Boyfriend's dead character." };
        y += self.g.paragraph(gfx, x, y, w, 11.0, msg, DIM) + 10.0;
        y = self.g.group(gfx, x, y, w, "Scripts");
        let dir = self.char_dir();
        let scripts: Vec<String> = funkin_core::vfs::read_dir(&dir)
            .map(|l| l.into_iter().filter_map(|e| e.path.file_name().map(|n| n.to_string_lossy().into_owned())).filter(|n| n.ends_with(".tape") || n.ends_with(".hxc") || n.ends_with(".lua")).collect())
            .unwrap_or_default();
        for s in &scripts {
            self.g.icon(gfx, Icon::Note, x + 2.0, y + 6.0, 13.0, WHITE);
            self.g.text_mid(gfx, x + 22.0, y + 12.0, FONT, s, TEXT, false);
            y += 26.0;
        }
        if scripts.is_empty() {
            self.g.text_mid(gfx, x, y + 10.0, 11.0, "No character scripts yet.", DIM, false);
            y += 24.0;
        }
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Scripts in this character's folder run whenever it's in a song; **self** is the character.", DIM) + 8.0;
        let bw = self.g.button_w(Some(Icon::Plus), "New character script", None);
        if self.g.button(gfx, "ch.script", [x, y, bw, 28.0], Some(Icon::Plus), "New character script", Btn::Normal, None, false) {
            let p = dir.join(format!("{}.tape", self.id));
            if p.exists() {
                self.flash(&format!("{} already exists", p.display()), true);
            } else {
                let _ = std::fs::create_dir_all(&dir);
                let body = "// Runs whenever this character is in a song. `self` is the character.\n\nafter note_hit(e) {\n    // if e.note.lane == 0 { self.play(\"hey\"); }\n}\n";
                match std::fs::write(&p, body) {
                    Ok(()) => self.flash(&format!("Made {}", p.display()), false),
                    Err(e) => self.flash(&format!("Couldn't make the script: {e}"), true),
                }
            }
        }
        y + 36.0
    }

    // ------------------------------------------------------------------
    // Bottom bars
    // ------------------------------------------------------------------

    fn playbar(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, PLAY, blur);
        let cy = PLAY[1] + PLAY[3] / 2.0;
        let pr = [PLAY[0] + 10.0, cy - 17.0, 34.0, 34.0];
        if self.g.hot(pr) {
            self.g.glow(gfx, pr, 8.0, rgba(0x4fb3ff, 0.7));
        }
        self.g.surface(gfx, Surf::Round, pr, 17.0);
        let playing = !self.preview.paused;
        self.g.icon(gfx, if playing { Icon::Pause } else { Icon::Play }, pr[0] + 9.0, pr[1] + 9.0, 16.0, WHITE);
        if self.g.clicked(pr) {
            self.preview.toggle_pause();
        }
        self.g.tooltip("playanim", pr, "Play or pause the animation (Space)");
        // The frame strip.
        let sx = pr[0] + 46.0;
        let strip_w = 600.0;
        let cell = 36.0;
        let anim = self.anim.clone();
        let cur = self.preview.actor.as_ref().filter(|a| a.current() == anim).map(|a| a.frame_number());
        let n = self.preview.actor.as_ref().map_or(0, |a| a.frames_of(&anim));
        let fit = ((strip_w / (cell + 4.0)) as usize).max(1);
        let first = cur.map_or(0, |c| c.saturating_sub(fit / 2)).min(n.saturating_sub(fit));
        let mut click = None;
        if let Some(a) = self.preview.actor.as_ref() {
            let [aw, ah] = a.size();
            let z = (cell - 4.0) / aw.max(ah).max(1.0);
            for (k, f) in (first..n.min(first + fit)).enumerate() {
                let r = [sx + k as f32 * (cell + 4.0), cy - cell / 2.0, cell, cell];
                let on = cur == Some(f);
                gfx.rect(r[0], r[1], r[2], r[3], if on { rgba(0x4fb3ff, 0.35) } else { [0.0, 0.0, 0.0, 0.35] });
                outline(gfx, r, 1.0, if on { ACCENT } else { EDGE_DIM });
                if let Some(p) = a.pose_at(&anim, f) {
                    let cam = cam_at([a.x + aw / 2.0, a.y + ah / 2.0], [r[0] + cell / 2.0, r[1] + cell / 2.0], z);
                    self.g.push_clip(gfx, r);
                    a.draw_pose(gfx, &cam, &p, 1.0);
                    self.g.pop_clip(gfx);
                }
                if self.g.clicked(r) {
                    click = Some(f);
                }
            }
        }
        if n == 0 {
            self.g.text_mid(gfx, sx, cy, 11.0, "No frames to show", DIM, false);
        }
        if let Some(f) = click {
            self.preview.paused = true;
            if let Some(a) = self.preview.actor.as_mut() {
                if a.current() != anim {
                    a.play(&anim, true, false);
                }
                a.paused = true;
                a.set_frame_number(f);
            }
        }
        let mut x = sx + strip_w + 8.0;
        gfx.rect(x, cy - 12.0, 1.0, 24.0, EDGE_DIM);
        x += 12.0;
        let dw = self.g.button_w(Some(Icon::Beat), "Dance preview", None);
        let dr = [x, cy - 14.0, dw, 28.0];
        if self.g.button(gfx, "dance", dr, Some(Icon::Beat), "Dance preview", Btn::Normal, None, self.dance_on) {
            self.toggle_dance();
        }
        self.g.tooltip("dance", dr, "Dance on the beat at this tempo, as in a song");
        x += dw + 10.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "at", DIM, false) + 6.0;
        if let Some(v) = self.num(gfx, "bpm", [x, cy - 13.0, 60.0, 26.0], self.bpm, 5.0, 0, 20.0, 400.0) {
            self.bpm = v;
        }
        x += 66.0;
        self.g.text_mid(gfx, x, cy, FONT, "BPM", DIM, false);
        // Right: the song to test with.
        let names: Vec<String> = self.songs.iter().map(|(s, c)| if c.contains(&self.id) { format!("{s} (has {})", self.id) } else { s.clone() }).collect();
        let dr = [PLAY[0] + PLAY[2] - 200.0, cy - 13.0, 190.0, 26.0];
        if let Some(k) = self.g.dropdown(gfx, "testsong", dr, &names, Some(self.test_song), !names.is_empty()) {
            self.test_song = k;
        }
        self.g.tooltip("testsong", dr, "The song Test plays; the character takes the side it's shown as");
        self.g.text_mid(gfx, dr[0] - 8.0 - self.g.measure("Test song", FONT, false), cy, FONT, "Test song", DIM, false);
    }

    fn status_bar(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, STATUS, blur);
        let cy = STATUS[1] + STATUS[3] / 2.0;
        let mut x = STATUS[0] + 12.0;
        let missing_prefix = self.ch.anims.iter().filter(|(_, a)| self.prefix_found(a) == Some(false)).count();
        let items = [
            ("Animations ", self.ch.anims.len().to_string()),
            ("Sheets ", self.ch.sheets.len().to_string()),
            ("Points ", self.ch.points.len().to_string()),
            ("Scale ", fmt_num(self.ch.scale, 2)),
            ("Other side ", if self.ch.other_side == "mirror" { "mirror".to_owned() } else { "keep".to_owned() }),
        ];
        for (label, v) in items {
            x += self.g.text_mid(gfx, x, cy, 11.0, label, DIM, false);
            x += self.g.text_mid(gfx, x, cy, 11.0, &v, TEXT, true) + 18.0;
        }
        let (msg, col, icon) = match &self.status {
            Some((m, _, true)) => (m.clone(), rgba(0xff9c9c, 1.0), Icon::Warn),
            Some((m, _, false)) => (m.clone(), TEXT, Icon::Check),
            None if !self.preview.missing_images.is_empty() => (format!("Missing: {}", self.preview.missing_images.join(", ")), rgba(GOLD, 1.0), Icon::Warn),
            None if missing_prefix > 0 => (format!("{missing_prefix} animations name frames the sheet doesn't have"), rgba(GOLD, 1.0), Icon::Warn),
            None => ("No problems found".to_owned(), crate::glass::OK, Icon::Check),
        };
        let msg = self.g.fit(&msg, 11.0, false, 560.0);
        let w = self.g.measure(&msg, 11.0, false);
        let rx = STATUS[0] + STATUS[2] - 12.0 - w;
        self.g.icon(gfx, icon, rx - 18.0, cy - 6.5, 13.0, col);
        self.g.text_mid(gfx, rx, cy, 11.0, &msg, col, false);
    }

    // ------------------------------------------------------------------
    // Windows
    // ------------------------------------------------------------------

    fn draw_modal(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        match std::mem::replace(&mut self.modal, Modal::None) {
            Modal::None => {}
            Modal::Open { mut filter } => {
                let r = [390.0, 110.0, 500.0, 500.0];
                let close = self.g.modal(gfx, r, Icon::Folder, "Open a character", blur);
                let fr = [r[0] + 14.0, r[1] + 48.0, r[2] - 28.0, 28.0];
                if let Some(t) = self.g.field(gfx, "open.filter", fr, &filter, "Search characters…", true) {
                    filter = t;
                }
                let list: Vec<String> = self.char_list.iter().filter(|s| filter.is_empty() || s.to_lowercase().contains(&filter.to_lowercase())).cloned().collect();
                let area = [r[0] + 14.0, fr[1] + 38.0, r[2] - 20.0, r[3] - 140.0];
                let mut y = self.g.begin_scroll(gfx, "open.list", area, list.len() as f32 * 30.0);
                let mut pick = None;
                for id in &list {
                    let ir = [area[0], y, area[2] - 14.0, 27.0];
                    if self.g.hot(ir) {
                        self.g.surface(gfx, Surf::Hover, ir, 6.0);
                    }
                    if *id == self.id {
                        self.g.surface(gfx, Surf::ItemOn, ir, 6.0);
                    }
                    self.g.icon(gfx, Icon::Person, ir[0] + 8.0, ir[1] + 7.0, 13.0, WHITE);
                    self.g.text_mid(gfx, ir[0] + 30.0, ir[1] + 13.5, FONT, id, TEXT, false);
                    if self.g.clicked(ir) {
                        pick = Some(id.clone());
                    }
                    y += 30.0;
                }
                if list.is_empty() {
                    self.g.text_mid(gfx, area[0] + 8.0, area[1] + 14.0, FONT, "No characters match.", DIM, false);
                }
                self.g.end_scroll(gfx);
                let nw = self.g.button_w(Some(Icon::Plus), "New character…", None);
                let nr = [r[0] + 14.0, r[1] + r[3] - 44.0, nw, 30.0];
                let new = self.g.button(gfx, "open.new", nr, Some(Icon::Plus), "New character…", Btn::Normal, None, false);
                if let Some(id) = pick {
                    self.request_load(&id);
                } else if new {
                    self.modal = Modal::NewChar { name: String::new(), image: String::new() };
                } else if close && self.id.is_empty() {
                    self.request_quit();
                } else if !close {
                    self.modal = Modal::Open { filter };
                }
            }
            Modal::NewChar { mut name, mut image } => {
                let r = [430.0, 220.0, 420.0, 230.0];
                let close = self.g.modal(gfx, r, Icon::Plus, "New character", blur);
                let fx = r[0] + 90.0;
                let fw = r[2] - 104.0;
                self.g.text_mid(gfx, r[0] + 14.0, r[1] + 58.0, FONT, "Name", DIM, false);
                if let Some(t) = self.g.field(gfx, "newchar", [fx, r[1] + 45.0, fw, 28.0], &name, "myCharacter", true) {
                    name = t;
                }
                self.g.text_mid(gfx, r[0] + 14.0, r[1] + 96.0, FONT, "Sheet", DIM, false);
                if let Some(t) = self.g.field(gfx, "newchar.img", [fx, r[1] + 83.0, fw - 100.0, 28.0], &image, "sprite sheet picture", true) {
                    image = t;
                }
                if self.g.button(gfx, "newchar.browse", [fx + fw - 94.0, r[1] + 83.0, 94.0, 28.0], Some(Icon::Folder), "Browse", Btn::Normal, None, false) {
                    if let Some((p, _)) = self.pick_sheet() {
                        image = p;
                    }
                }
                self.g.paragraph(gfx, r[0] + 14.0, r[1] + 122.0, r[2] - 28.0, 11.0, "Starts with idle and the four sing animations. Saved in characters/<name>/ with its sheet, icon and scripts.", DIM);
                let ar = [r[0] + r[2] - 14.0 - 100.0, r[1] + r[3] - 44.0, 100.0, 30.0];
                if self.g.button(gfx, "newchar.make", ar, Some(Icon::Plus), "Make it", Btn::Primary, None, false) && !name.trim().is_empty() {
                    self.new_char(&name, &image);
                } else if !close {
                    self.modal = Modal::NewChar { name, image };
                } else if self.id.is_empty() {
                    self.modal = Modal::Open { filter: String::new() };
                }
            }
            Modal::AddAnim { mut name, mut prefix, mut sheet } => {
                let r = [400.0, 150.0, 480.0, 400.0];
                let close = self.g.modal(gfx, r, Icon::Film, "Add an animation", blur);
                let fx = r[0] + 90.0;
                let fw = r[2] - 104.0;
                let mut y = r[1] + 48.0;
                self.g.text_mid(gfx, r[0] + 14.0, y + 14.0, FONT, "Name", DIM, false);
                if let Some(t) = self.g.field(gfx, "add.name", [fx, y, fw, 28.0], &name, "singLEFT, idle, hey…", true) {
                    name = t;
                }
                y += 36.0;
                let common = ["idle", "danceLeft", "danceRight", "singLEFT", "singDOWN", "singUP", "singRIGHT", "singLEFTmiss", "singDOWNmiss", "singUPmiss", "singRIGHTmiss", "hey", "firstDeath", "deathLoop", "deathConfirm"];
                let mut cx = fx;
                let mut cyy = y;
                for c in common.iter().filter(|c| self.ch.anims.get(c).is_none()) {
                    let cw = self.g.chip_w(c);
                    if cx + cw > fx + fw {
                        cx = fx;
                        cyy += 26.0;
                    }
                    if self.g.chip(gfx, [cx, cyy, cw, 22.0], c, None, name == *c) {
                        name = c.to_string();
                    }
                    cx += cw + 6.0;
                }
                y = cyy + 34.0;
                self.g.text_mid(gfx, r[0] + 14.0, y + 14.0, FONT, "Sheet", DIM, false);
                let sheets: Vec<String> = self.ch.sheets.iter().map(|s| if s.image.is_empty() { s.id.clone() } else { s.image.clone() }).collect();
                if let Some(k) = self.g.dropdown(gfx, "add.sheet", [fx, y, fw, 28.0], &sheets, Some(sheet), sheets.len() > 1) {
                    sheet = k;
                }
                y += 36.0;
                self.g.text_mid(gfx, r[0] + 14.0, y + 14.0, FONT, "Frames", DIM, false);
                let pre = self.sheet_prefixes(sheet);
                if !pre.is_empty() {
                    let items: Vec<String> = pre.iter().map(|p| format!("{} ({} frames)", p.prefix.trim_end(), p.frames)).collect();
                    let cur = prefix_match(&pre, &prefix);
                    if let Some(k) = self.g.dropdown(gfx, "add.pick", [fx, y, fw, 28.0], &items, cur, true) {
                        prefix = pre[k].prefix.clone();
                    }
                    y += 34.0;
                }
                if let Some(t) = self.g.field(gfx, "add.prefix", [fx, y, fw, 28.0], &prefix, "frame name prefix", true) {
                    prefix = t;
                }
                let ar = [r[0] + r[2] - 14.0 - 130.0, r[1] + r[3] - 44.0, 130.0, 30.0];
                let cw = self.g.button_w(None, "Cancel", None);
                let cr = [ar[0] - 8.0 - cw, ar[1], cw, 30.0];
                let cancel = self.g.button(gfx, "add.cancel", cr, None, "Cancel", Btn::Normal, None, false);
                if self.g.button(gfx, "add.ok", ar, Some(Icon::Plus), "Add animation", Btn::Primary, None, false) && !name.trim().is_empty() {
                    self.add_anim(&name, &prefix, sheet);
                } else if !(close || cancel) {
                    self.modal = Modal::AddAnim { name, prefix, sheet };
                }
            }
            Modal::AddPoint { mut name } => {
                let r = [450.0, 250.0, 380.0, 190.0];
                let close = self.g.modal(gfx, r, Icon::Node, "Add a point", blur);
                self.g.text_mid(gfx, r[0] + 14.0, r[1] + 58.0, FONT, "Name", DIM, false);
                let mut done = false;
                if let Some(t) = self.g.field(gfx, "addpt", [r[0] + 70.0, r[1] + 45.0, r[2] - 84.0, 28.0], &name, "mouth, hand…", true) {
                    name = t;
                    done = !name.trim().is_empty();
                }
                let mut cx = r[0] + 70.0;
                for c in ["camera", "mouth", "hand", "head"].iter().filter(|c| self.ch.points.get(c).is_none()) {
                    let cw = self.g.chip_w(c);
                    if self.g.chip(gfx, [cx, r[1] + 82.0, cw, 22.0], c, None, name == *c) {
                        name = c.to_string();
                    }
                    cx += cw + 6.0;
                }
                let ar = [r[0] + r[2] - 14.0 - 100.0, r[1] + r[3] - 44.0, 100.0, 30.0];
                if (self.g.button(gfx, "addpt.ok", ar, Some(Icon::Plus), "Add point", Btn::Primary, None, false) || done) && !name.trim().is_empty() {
                    self.add_point(&name);
                } else if !close {
                    self.modal = Modal::AddPoint { name };
                }
            }
            Modal::Keys => {
                let r = [400.0, 120.0, 480.0, 470.0];
                let close = self.g.modal(gfx, r, Icon::Gear, "Keyboard shortcuts", blur);
                let keys = [
                    ("V / P / H", "Offset / points / pan tool"),
                    ("Middle drag", "Look around"),
                    ("Wheel", "Zoom at the mouse"),
                    ("F", "Fit the character"),
                    ("Arrows", "Nudge the offset by 1 (Shift: 10)"),
                    ("Ctrl + arrows", "Move every animation (feet shift)"),
                    ("W / S", "Previous / next animation"),
                    ("Space", "Play or pause"),
                    (", / .", "Previous / next frame"),
                    ("G / O", "Ghost idle / onion skin"),
                    ("Ctrl+D / Del", "Duplicate / delete animation"),
                    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                    ("Ctrl+S", "Save"),
                    ("Enter", "Test with song"),
                ];
                let mut y = r[1] + 50.0;
                for (k, d) in keys {
                    self.g.text_mid(gfx, r[0] + 20.0, y + 10.0, FONT, k, TEXT, true);
                    self.g.text_mid(gfx, r[0] + 180.0, y + 10.0, FONT, d, DIM, false);
                    y += 28.0;
                }
                if !close {
                    self.modal = Modal::Keys;
                }
            }
        }
    }
}
