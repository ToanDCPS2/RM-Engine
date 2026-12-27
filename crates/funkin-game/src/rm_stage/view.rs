//! The stage editor's screen: menu bar, toolbar, layers and camera nodes,
//! the stage canvas, the inspector, the bop preview bar and the status bar.

use funkin_core::camera::GameCamera;
use funkin_core::rmformat::stage::{Item, FIXED};

use super::*;
use crate::glass::{fmt_num, inside, rgba, Btn, Icon, MenuItem, Surf, ACCENT, ACCENT2, DIM, EDGE_DIM, FONT, TEXT, WHITE};

const MENU: [f32; 4] = [8.0, 8.0, 1264.0, 28.0];
const TOOLS: [f32; 4] = [8.0, 42.0, 1264.0, 36.0];
const LEFT: [f32; 4] = [8.0, 84.0, 230.0, 548.0];
const CENTER: [f32; 4] = [244.0, 84.0, 704.0, 548.0];
const RIGHT: [f32; 4] = [954.0, 84.0, 318.0, 548.0];
const PLAY: [f32; 4] = [8.0, 638.0, 1264.0, 46.0];
const STATUS: [f32; 4] = [8.0, 690.0, 1264.0, 22.0];
const BAR_H: f32 = 30.0;
const SNAPS: [f64; 5] = [0.0, 1.0, 5.0, 10.0, 50.0];
const BLENDS: [&str; 6] = ["normal", "add", "multiply", "screen", "lighten", "darken"];

/// The canvas inside the center panel.
fn viewport() -> [f32; 4] {
    [CENTER[0] + 1.0, CENTER[1] + BAR_H + 1.0, CENTER[2] - 2.0, CENTER[3] - BAR_H - 2.0]
}

fn outline(gfx: &mut Gfx, r: [f32; 4], t: f32, c: [f32; 4]) {
    gfx.rect(r[0] - t, r[1] - t, r[2] + 2.0 * t, t, c);
    gfx.rect(r[0] - t, r[1] + r[3], r[2] + 2.0 * t, t, c);
    gfx.rect(r[0] - t, r[1], t, r[3], c);
    gfx.rect(r[0] + r[2], r[1], t, r[3], c);
}

impl RmStageEditor {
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
        if out.is_none() {
            out = self.playbar(gfx);
        }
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
        x += self.g.text_mid(gfx, x, cy, FONT, "RM Engine · Stage Editor", TEXT, true) + 16.0;
        let menus: Vec<(&str, Vec<MenuItem>)> = vec![
            ("File", vec![MenuItem::new("New stage…"), MenuItem::new("Open stage…").hint("Ctrl+O"), MenuItem::new("Save").hint("Ctrl+S").sep(), MenuItem::new("Save as…").hint("Ctrl+Shift+S"), MenuItem::new("Back to the main menu").sep()]),
            (
                "Edit",
                vec![
                    MenuItem::new("Undo").hint("Ctrl+Z").enabled(self.can_undo()),
                    MenuItem::new("Redo").hint("Ctrl+Y").enabled(self.can_redo()),
                    MenuItem::new("Duplicate").hint("Ctrl+D").sep(),
                    MenuItem::new("Delete").hint("Del"),
                    MenuItem::new("Bring forward").hint("]").sep(),
                    MenuItem::new("Send back").hint("["),
                    MenuItem::new("Select none").hint("Esc").sep(),
                ],
            ),
            (
                "View",
                vec![
                    MenuItem::new("Fit the stage").hint("F"),
                    MenuItem::new("Zoom in"),
                    MenuItem::new("Zoom out"),
                    MenuItem::new("Camera frame").checked(self.show_frame).sep(),
                    MenuItem::new("Parallax preview").checked(self.parallax),
                    MenuItem::new("Feet markers").checked(self.show_feet),
                    MenuItem::new("Camera nodes").checked(self.show_nodes),
                    MenuItem::new("Low quality preview").checked(self.low_quality),
                    MenuItem::new("Show the tip").checked(self.tip).sep(),
                ],
            ),
            ("Stage", vec![MenuItem::new("Add item…"), MenuItem::new("Add layer"), MenuItem::new("Add camera node"), MenuItem::new("Camera options…").sep(), MenuItem::new("Stage settings…")]),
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
        let file = format!(" · stages/{}/stage.json", self.id);
        let tail = format!(" · {saved}");
        let w = self.g.measure("Editing ", FONT, false) + self.g.measure(&name, FONT, true) + self.g.measure(&file, FONT, false) + self.g.measure(&tail, FONT, false);
        let mut tx = MENU[0] + MENU[2] - 12.0 - w;
        tx += self.g.text_mid(gfx, tx, cy, FONT, "Editing ", DIM, false);
        tx += self.g.text_mid(gfx, tx, cy, FONT, &name, TEXT, true);
        tx += self.g.text_mid(gfx, tx, cy, FONT, &file, DIM, false);
        self.g.text_mid(gfx, tx, cy, FONT, &tail, if self.dirty { rgba(0xffd36b, 1.0) } else { DIM }, false);
        out
    }

    fn menu_action(&mut self, menu: &str, i: usize) -> Option<Outcome> {
        match (menu, i) {
            ("File", 0) => self.modal = Modal::NewStage { name: String::new() },
            ("File", 1) => self.modal = Modal::Open { filter: String::new() },
            ("File", 2) => self.save(false),
            ("File", 3) => self.save(true),
            ("File", 4) => self.request_quit(),
            ("Edit", 0) => self.undo(),
            ("Edit", 1) => self.redo(),
            ("Edit", 2) => self.duplicate_selection(),
            ("Edit", 3) => self.delete_selection(),
            ("Edit", 4) => self.reorder(1),
            ("Edit", 5) => self.reorder(-1),
            ("Edit", 6) => self.sel = Sel::None,
            ("View", 0) => self.fit_view(viewport()),
            ("View", 1) => self.zoom = (self.zoom * 1.25).min(4.0),
            ("View", 2) => self.zoom = (self.zoom / 1.25).max(0.05),
            ("View", 3) => self.show_frame = !self.show_frame,
            ("View", 4) => self.parallax = !self.parallax,
            ("View", 5) => self.show_feet = !self.show_feet,
            ("View", 6) => self.show_nodes = !self.show_nodes,
            ("View", 7) => self.low_quality = !self.low_quality,
            ("View", 8) => self.tip = !self.tip,
            ("Stage", 0) => self.open_add_item(),
            ("Stage", 1) => self.add_layer(),
            ("Stage", 2) => self.add_node(),
            ("Stage", 3) => self.insp = 1,
            ("Stage", 4) => self.insp = 2,
            ("Test", 0) => return self.test(),
            ("Help", 0) => self.modal = Modal::Keys,
            _ => {}
        }
        None
    }

    pub(crate) fn open_add_item(&mut self) {
        self.modal = Modal::AddItem { kind: 0, image: String::new(), name: "newItem".into(), size: [400.0, 300.0], color: "#000000".into() };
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
        if btn!("undo", Icon::Undo, "Undo", Btn::Normal, None, false, "Undo (Ctrl+Z)") {
            self.undo();
        }
        if btn!("redo", Icon::Redo, "Redo", Btn::Normal, None, false, "Redo (Ctrl+Y)") {
            self.redo();
        }
        sep(gfx, &mut x);
        if btn!("move", Icon::Move, "Move", Btn::Normal, Some("V"), !self.pan_tool, "Select and move things (V)") {
            self.pan_tool = false;
        }
        if btn!("pan", Icon::Hand, "Pan", Btn::Normal, Some("H"), self.pan_tool, "Pan the view (H, or hold Space)") {
            self.pan_tool = true;
        }
        sep(gfx, &mut x);
        if btn!("additem", Icon::Plus, "Add item", Btn::Normal, None, false, "Add an image, animated sheet or solid colour") {
            self.open_add_item();
        }
        if btn!("addnode", Icon::Node, "Add camera node", Btn::Normal, None, false, "Add a camera node the chart's camera event can aim at") {
            self.add_node();
        }
        sep(gfx, &mut x);
        let cy = y + h / 2.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "Snap", DIM, false) + 6.0;
        let snaps: Vec<String> = SNAPS.iter().map(|&s| if s == 0.0 { "Off".into() } else { format!("{} px", s) }).collect();
        let cur = SNAPS.iter().position(|&s| s == self.snap);
        let r = [x, y, 70.0, h];
        if let Some(i) = self.g.dropdown(gfx, "snap", r, &snaps, cur, true) {
            self.snap = SNAPS[i];
        }
        self.g.tooltip("snap", r, "Snap moved things to a grid");
        x += 82.0;
        let (_, w) = self.g.toggle(gfx, x, cy, "Camera frame", &mut self.show_frame);
        x += w + 14.0;
        let (_, _w) = self.g.toggle(gfx, x, cy, "Parallax preview", &mut self.parallax);
        let sw = self.g.button_w(Some(Icon::Save), "Save", None);
        let tw = self.g.button_w(Some(Icon::Play), "Test with song", Some("Enter"));
        let sr = [TOOLS[0] + TOOLS[2] - 8.0 - sw, y, sw, h];
        let tr = [sr[0] - 6.0 - tw, y, tw, h];
        if self.g.button(gfx, "test", tr, Some(Icon::Play), "Test with song", Btn::Pink, Some("Enter"), false) {
            out = self.test();
        }
        self.g.tooltip("test", tr, "Play the song picked in the bottom bar on this stage, as it is now (Enter)");
        if self.g.button(gfx, "save", sr, Some(Icon::Save), "Save", Btn::Primary, None, false) {
            self.save(false);
        }
        self.g.tooltip("save", sr, "Save stage.json (Ctrl+S)");
        out
    }

    // ------------------------------------------------------------------
    // Left: layers, camera nodes, tip
    // ------------------------------------------------------------------

    fn left_panel(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        let tip_h = if self.tip { 92.0 } else { 0.0 };
        let nodes_h = 64.0 + self.stage.camera.nodes.len().min(5) as f32 * 26.0;
        let layers_h = LEFT[3] - nodes_h - tip_h - if self.tip { 12.0 } else { 6.0 };
        // Layers.
        let lr = [LEFT[0], LEFT[1], LEFT[2], layers_h];
        self.g.panel(gfx, lr, blur);
        let y0 = self.g.heading(gfx, lr, Icon::Layers, "Layers");
        self.g.text_mid(gfx, lr[0] + lr[2] - 12.0 - self.g.measure("top draws in front", 10.5, false), lr[1] + 15.0, 10.5, "top draws in front", DIM, false);
        let rows: usize = self.stage.layers.iter().map(|l| 1 + l.items.len() + l.slots.len()).sum();
        let area = [lr[0] + 8.0, y0 + 6.0, lr[2] - 10.0, layers_h - (y0 - lr[1]) - 46.0];
        let mut y = self.g.begin_scroll(gfx, "layers", area, rows as f32 * 26.0 + 4.0);
        let w = area[2] - 12.0;
        let mut click: Option<Sel> = None;
        let mut toggle_hide = None;
        let mut toggle_lock = None;
        for li in (0..self.stage.layers.len()).rev() {
            let layer = self.stage.layers[li].clone();
            let r = [area[0], y, w, 24.0];
            let on = self.sel == Sel::Layer(li);
            if on {
                self.g.surface(gfx, Surf::ItemOn, r, 6.0);
            } else if self.g.hot(r) {
                self.g.surface(gfx, Surf::Hover, r, 6.0);
            }
            self.g.icon(gfx, if layer.slots.is_empty() { Icon::Layers } else { Icon::Person }, r[0] + 6.0, r[1] + 5.0, 13.0, WHITE);
            let lname = if layer.slots.is_empty() { layer.id.clone() } else { "Characters".to_owned() };
            let tx = r[0] + 26.0 + self.g.text_mid(gfx, r[0] + 26.0, r[1] + 12.0, FONT, &lname, TEXT, true) + 8.0;
            let pill = fmt_num(layer.parallax[0], 2);
            let pw = self.g.measure(&pill, 10.0, false) + 26.0;
            let pr = [tx, r[1] + 4.0, pw, 16.0];
            self.g.surface(gfx, Surf::Chip, pr, 8.0);
            self.g.icon(gfx, Icon::Parallax, pr[0] + 5.0, pr[1] + 2.0, 11.0, DIM);
            self.g.text_mid(gfx, pr[0] + 19.0, pr[1] + 8.0, 10.0, &pill, DIM, false);
            self.g.tooltip(&format!("par{li}"), pr, "Parallax: how fast this layer moves with the camera");
            if self.g.clicked(r) {
                click = Some(Sel::Layer(li));
            }
            y += 26.0;
            for ii in (0..layer.items.len()).rev() {
                let it = &layer.items[ii];
                let r = [area[0], y, w, 24.0];
                let on = self.sel == Sel::Item(li, ii);
                if on {
                    self.g.surface(gfx, Surf::ItemOn, r, 6.0);
                } else if self.g.hot(r) {
                    self.g.surface(gfx, Surf::Hover, r, 6.0);
                }
                let icon = if it.solid.is_some() {
                    Icon::Square
                } else if it.kind.is_some() || !it.anims.is_empty() {
                    Icon::Film
                } else {
                    Icon::Image
                };
                let failed = matches!(self.built.get(self.flat(li, ii)), Some(Err(_)));
                self.g.icon(gfx, if failed { Icon::Warn } else { icon }, r[0] + 22.0, r[1] + 5.0, 13.0, if failed { rgba(0xffd36b, 1.0) } else { DIM });
                let name = self.g.fit(&it.name, FONT, false, w - 92.0);
                self.g.text_mid(gfx, r[0] + 42.0, r[1] + 12.0, FONT, &name, TEXT, false);
                let hidden = self.hidden.contains(&(li, ii));
                let locked = self.locked.contains(&(li, ii));
                let er = [r[0] + w - 42.0, r[1] + 3.0, 18.0, 18.0];
                let kr = [r[0] + w - 22.0, r[1] + 3.0, 18.0, 18.0];
                self.g.icon(gfx, Icon::Eye, er[0] + 2.0, er[1] + 2.0, 14.0, [1.0, 1.0, 1.0, if hidden { 0.25 } else { 0.8 }]);
                self.g.icon(gfx, if locked { Icon::Lock } else { Icon::Unlock }, kr[0] + 2.0, kr[1] + 2.0, 14.0, [1.0, 1.0, 1.0, if locked { 0.9 } else { 0.25 }]);
                self.g.tooltip(&format!("eye{li}.{ii}"), er, "Hide while editing (the game still shows it)");
                self.g.tooltip(&format!("lock{li}.{ii}"), kr, "Lock: can't be picked or moved on the canvas");
                if self.g.clicked(er) {
                    toggle_hide = Some((li, ii));
                } else if self.g.clicked(kr) {
                    toggle_lock = Some((li, ii));
                } else if self.g.clicked(r) {
                    click = Some(Sel::Item(li, ii));
                }
                y += 26.0;
            }
            for s in layer.slots.iter().rev() {
                let r = [area[0], y, w, 24.0];
                let on = self.sel == Sel::Slot(s.clone());
                if on {
                    self.g.surface(gfx, Surf::ItemOn, r, 6.0);
                } else if self.g.hot(r) {
                    self.g.surface(gfx, Surf::Hover, r, 6.0);
                }
                self.g.icon(gfx, Icon::Person, r[0] + 22.0, r[1] + 5.0, 13.0, DIM);
                let nx = r[0] + 42.0 + self.g.text_mid(gfx, r[0] + 42.0, r[1] + 12.0, FONT, s, TEXT, false) + 6.0;
                let who = slot_index(s).map(|i| self.cast[i].clone()).unwrap_or_default();
                self.g.text_mid(gfx, nx, r[1] + 12.0, 10.5, &who, DIM, false);
                if self.g.clicked(r) {
                    click = Some(Sel::Slot(s.clone()));
                }
                y += 26.0;
            }
        }
        self.g.end_scroll(gfx);
        if let Some(k) = toggle_hide {
            if !self.hidden.remove(&k) {
                self.hidden.insert(k);
            }
        }
        if let Some(k) = toggle_lock {
            if !self.locked.remove(&k) {
                self.locked.insert(k);
            }
        }
        if let Some(s) = click {
            self.sel = s;
            self.insp = 0;
        }
        // Layer buttons.
        let by = lr[1] + lr[3] - 38.0;
        let mut bx = lr[0] + 10.0;
        let items: [(&str, Icon, &str, &str); 4] = [("lyr.add", Icon::Layers, "Layer", "Add a layer"), ("lyr.item", Icon::Plus, "Item", "Add an item to the selected layer"), ("lyr.dup", Icon::Dup, "", "Duplicate (Ctrl+D)"), ("lyr.del", Icon::Trash, "", "Delete (Del)")];
        for (id, icon, label, tip) in items {
            let bw = self.g.button_w(Some(icon), label, None);
            let r = [bx, by, bw, 28.0];
            if self.g.button(gfx, id, r, Some(icon), label, Btn::Normal, None, false) {
                match id {
                    "lyr.add" => self.add_layer(),
                    "lyr.item" => self.open_add_item(),
                    "lyr.dup" => self.duplicate_selection(),
                    _ => self.delete_selection(),
                }
            }
            self.g.tooltip(id, r, tip);
            bx += bw + 6.0;
        }
        // Camera nodes.
        let nr = [LEFT[0], lr[1] + lr[3] + 6.0, LEFT[2], nodes_h];
        self.g.panel(gfx, nr, blur);
        let y0 = self.g.heading(gfx, nr, Icon::Node, "Camera nodes");
        let nodes: Vec<(String, bool)> = self.stage.camera.nodes.iter().map(|(k, n)| (k.to_string(), n.on_actor || FIXED.contains(&k))).collect();
        let area = [nr[0] + 8.0, y0 + 4.0, nr[2] - 10.0, nodes_h - 30.0 - 40.0];
        let mut y = self.g.begin_scroll(gfx, "nodes", area, nodes.len() as f32 * 26.0);
        let w = area[2] - 12.0;
        let mut pick = None;
        let mut delete = None;
        for (i, (id, fixed)) in nodes.iter().enumerate() {
            let r = [area[0], y, w, 24.0];
            if self.sel == Sel::Node(id.clone()) {
                self.g.surface(gfx, Surf::ItemOn, r, 6.0);
            } else if self.g.hot(r) {
                self.g.surface(gfx, Surf::Hover, r, 6.0);
            }
            let c = node_color(id, i);
            self.g.disc(gfx, r[0] + 13.0, r[1] + 12.0, 6.0, c);
            self.g.disc(gfx, r[0] + 13.0, r[1] + 12.0, 3.5, [0.1, 0.1, 0.2, 1.0]);
            let nx = r[0] + 26.0 + self.g.text_mid(gfx, r[0] + 26.0, r[1] + 12.0, FONT, id, TEXT, false) + 6.0;
            if *fixed {
                self.g.text_mid(gfx, nx, r[1] + 12.0, 10.5, "follows the character", DIM, false);
                self.g.icon(gfx, Icon::Lock, r[0] + w - 20.0, r[1] + 5.0, 13.0, [1.0, 1.0, 1.0, 0.6]);
            } else {
                let dr = [r[0] + w - 22.0, r[1] + 3.0, 18.0, 18.0];
                self.g.icon(gfx, Icon::Trash, dr[0] + 2.0, dr[1] + 2.0, 13.0, [1.0, 1.0, 1.0, 0.7]);
                if self.g.clicked(dr) {
                    delete = Some(id.clone());
                }
            }
            if self.g.clicked(r) {
                pick = Some(id.clone());
            }
            y += 26.0;
        }
        self.g.end_scroll(gfx);
        if let Some(id) = delete {
            self.sel = Sel::Node(id);
            self.delete_selection();
        } else if let Some(id) = pick {
            self.from = id.clone();
            self.sel = Sel::Node(id);
            self.insp = 0;
        }
        let ar = [nr[0] + 10.0, nr[1] + nr[3] - 36.0, nr[2] - 20.0, 28.0];
        if self.g.button(gfx, "node.add", ar, Some(Icon::Plus), "Add camera node", Btn::Normal, None, false) {
            self.add_node();
        }
        if self.tip {
            let tr = [LEFT[0], LEFT[1] + LEFT[3] - tip_h, LEFT[2], tip_h];
            self.g.surface(gfx, Surf::Tip, tr, 10.0);
            self.g.text_base(gfx, tr[0] + 12.0, tr[1] + 20.0, FONT, "New here?", TEXT, true);
            self.g.paragraph(gfx, tr[0] + 12.0, tr[1] + 24.0, tr[2] - 24.0, 11.0, "Drag things on the stage to move them. Scroll to zoom, hold **Space** and drag to look around. Click a camera node to see what the camera shows from there.", TEXT);
            let xr = [tr[0] + tr[2] - 24.0, tr[1] + 6.0, 18.0, 18.0];
            self.g.icon(gfx, Icon::Close, xr[0] + 3.0, xr[1] + 3.0, 12.0, [1.0, 1.0, 1.0, 0.75]);
            if self.g.clicked(xr) {
                self.tip = false;
            }
        }
    }

    // ------------------------------------------------------------------
    // The canvas
    // ------------------------------------------------------------------

    fn vp_center(vp: [f32; 4]) -> [f32; 2] {
        [vp[0] + vp[2] / 2.0, vp[1] + vp[3] / 2.0]
    }

    pub(crate) fn to_screen(&self, p: [f64; 2]) -> [f32; 2] {
        let c = Self::vp_center(viewport());
        [c[0] + (p[0] as f32 - self.center[0]) * self.zoom, c[1] + (p[1] as f32 - self.center[1]) * self.zoom]
    }

    pub(crate) fn to_world(&self, s: (f32, f32)) -> [f32; 2] {
        let c = Self::vp_center(viewport());
        [(s.0 - c[0]) / self.zoom + self.center[0], (s.1 - c[1]) / self.zoom + self.center[1]]
    }

    fn view_cam(&self) -> GameCamera {
        let vp = viewport();
        let c = Self::vp_center(vp);
        let z = self.zoom as f64;
        let mut cam = GameCamera::new(1.0, 1280.0, 720.0);
        cam.current_zoom = z;
        cam.bop_multiplier = 1.0;
        cam.scroll = [self.center[0] as f64 - 640.0 + (640.0 - c[0] as f64) / z, self.center[1] as f64 - 360.0 + (360.0 - c[1] as f64) / z];
        cam
    }

    /// How far something with parallax `sf` shifts in the parallax preview.
    fn shift(&self, sf: [f32; 2]) -> [f32; 2] {
        if !self.parallax {
            return [0.0, 0.0];
        }
        let n = self.node_pos(&self.from).unwrap_or([640.0, 360.0]);
        let s = [(n[0] - 640.0) as f32, (n[1] - 360.0) as f32];
        [s[0] * (1.0 - sf[0]), s[1] * (1.0 - sf[1])]
    }

    /// An actor's box on screen, as the preview draws it.
    fn actor_box(&self, a: &crate::actor::Actor) -> [f32; 4] {
        let b = if a.tile.is_some() { [a.x, a.y, a.size()[0], a.size()[1]] } else { a.drawn_box() };
        let sh = self.shift(a.scroll);
        let p = self.to_screen([(b[0] + sh[0]) as f64, (b[1] + sh[1]) as f64]);
        [p[0], p[1], b[2] * self.zoom, b[3] * self.zoom]
    }

    /// The item a prop index belongs to.
    fn item_of_prop(&self, j: usize) -> Option<(usize, usize)> {
        let k = self.built.iter().position(|b| b.as_ref().ok() == Some(&j))?;
        let mut k = k;
        for (l, layer) in self.stage.layers.iter().enumerate() {
            if k < layer.items.len() {
                return Some((l, k));
            }
            k -= layer.items.len();
        }
        None
    }

    fn low_hidden(it: &Item) -> bool {
        it.extra.get("low_quality").and_then(|v| v.as_str()) == Some("hide")
    }

    /// Props not drawn: hidden while editing, or low quality.
    fn hidden_props(&self) -> Vec<usize> {
        let mut out = vec![];
        for (l, layer) in self.stage.layers.iter().enumerate() {
            for (i, it) in layer.items.iter().enumerate() {
                if self.hidden.contains(&(l, i)) || (self.low_quality && Self::low_hidden(it)) {
                    if let Some(Ok(j)) = self.built.get(self.flat(l, i)) {
                        out.push(*j);
                    }
                }
            }
        }
        out
    }

    fn draw_world(&mut self, gfx: &mut Gfx) {
        let cam = self.view_cam();
        let hide = self.hidden_props();
        let shifts: Vec<[f32; 2]> = self.world.as_ref().map(|w| w.props.iter().map(|a| self.shift(a.scroll)).collect()).unwrap_or_default();
        let cshifts: Vec<[f32; 2]> = self.world.as_ref().map(|w| w.chars.iter().map(|c| c.as_ref().map_or([0.0; 2], |c| self.shift(c.actor.scroll))).collect()).unwrap_or_default();
        let Some(w) = self.world.as_mut() else { return };
        let mut saved = vec![];
        for (i, a) in w.props.iter_mut().enumerate() {
            saved.push((a.x, a.y, a.scroll, a.visible));
            let sh = shifts.get(i).copied().unwrap_or([0.0; 2]);
            a.x += sh[0];
            a.y += sh[1];
            a.scroll = [1.0, 1.0];
            if hide.contains(&i) {
                a.visible = false;
            }
        }
        let mut csaved = vec![];
        for (i, c) in w.chars.iter_mut().enumerate() {
            if let Some(c) = c {
                csaved.push(Some((c.actor.x, c.actor.y, c.actor.scroll)));
                let sh = cshifts.get(i).copied().unwrap_or([0.0; 2]);
                c.actor.x += sh[0];
                c.actor.y += sh[1];
                c.actor.scroll = [1.0, 1.0];
            } else {
                csaved.push(None);
            }
        }
        w.camera = cam;
        w.draw(gfx);
        for (a, s) in w.props.iter_mut().zip(saved) {
            a.x = s.0;
            a.y = s.1;
            a.scroll = s.2;
            a.visible = s.3;
        }
        for (c, s) in w.chars.iter_mut().zip(csaved) {
            if let (Some(c), Some(s)) = (c, s) {
                c.actor.x = s.0;
                c.actor.y = s.1;
                c.actor.scroll = s.2;
            }
        }
    }

    /// What's under the mouse: nodes first, then things front to back.
    fn pick(&self, m: (f32, f32)) -> Sel {
        if self.show_nodes {
            for (id, _) in self.stage.camera.nodes.iter().collect::<Vec<_>>().into_iter().rev() {
                if let Some(p) = self.node_pos(id) {
                    let s = self.to_screen(p);
                    if (s[0] - m.0).hypot(s[1] - m.1) < 16.0 {
                        return Sel::Node(id.to_string());
                    }
                }
            }
        }
        let Some(w) = &self.world else { return Sel::None };
        let hide = self.hidden_props();
        for (is_char, i) in w.draw_items().into_iter().rev() {
            if is_char {
                if let Some(c) = w.chars.get(i).and_then(|c| c.as_ref()) {
                    if inside(self.actor_box(&c.actor), m) {
                        return Sel::Slot(FIXED[i].to_owned());
                    }
                }
            } else if let Some((l, it)) = self.item_of_prop(i) {
                let a = &w.props[i];
                if hide.contains(&i) || self.locked.contains(&(l, it)) || !a.visible || a.alpha < 0.02 {
                    continue;
                }
                if inside(self.actor_box(a), m) {
                    return Sel::Item(l, it);
                }
            }
        }
        Sel::None
    }

    fn center(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, CENTER, blur);
        // The bar over the canvas.
        let cy = CENTER[1] + BAR_H / 2.0;
        let mut x = CENTER[0] + 10.0;
        self.g.icon(gfx, Icon::Camera, x, cy - 7.0, 14.0, WHITE);
        x += 20.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "Preview from", DIM, false) + 8.0;
        let nodes: Vec<String> = self.stage.camera.nodes.iter().map(|(k, _)| k.to_string()).collect();
        let cur = nodes.iter().position(|n| *n == self.from);
        let r = [x, CENTER[1] + 4.0, 110.0, BAR_H - 8.0];
        if let Some(i) = self.g.dropdown(gfx, "from", r, &nodes, cur, true) {
            self.from = nodes[i].clone();
        }
        self.g.tooltip("from", r, "The camera node the frame and the parallax preview look from");
        x += 122.0;
        let z = self.stage.zoom * self.bop_z;
        let (fw, fh) = (1280.0 / z, 720.0 / z);
        x += self.g.text_mid(gfx, x, cy, FONT, "Stage zoom ", DIM, false);
        x += self.g.text_mid(gfx, x, cy, FONT, &fmt_num(self.stage.zoom, 2), TEXT, true) + 14.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "Camera shows ", DIM, false);
        self.g.text_mid(gfx, x, cy, FONT, &format!("{} × {} px", fw.round(), fh.round()), TEXT, true);
        let vp = viewport();
        let cur = if inside(vp, self.g.input.mouse) {
            let p = self.to_world(self.g.input.mouse);
            format!("{}, {}", p[0].round(), p[1].round())
        } else {
            "—".into()
        };
        let cw = self.g.measure(&cur, FONT, true);
        let cx = CENTER[0] + CENTER[2] - 12.0 - cw;
        self.g.text_mid(gfx, cx, cy, FONT, &cur, TEXT, true);
        self.g.text_mid(gfx, cx - 6.0 - self.g.measure("Cursor", FONT, false), cy, FONT, "Cursor", DIM, false);
        gfx.rect(CENTER[0] + 1.0, CENTER[1] + BAR_H, CENTER[2] - 2.0, 1.0, EDGE_DIM);

        // The canvas: a checkerboard, then the stage.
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
        self.draw_world(gfx);
        self.overlays(gfx, vp);
        self.g.pop_clip(gfx);
        if self.id.is_empty() {
            self.g.text_center(gfx, vp, 14.0, "Open a stage, or make a new one, from the File menu.", DIM, false);
        }
        self.zoom_hud(gfx, vp);
        self.canvas_input(vp);
    }

    fn overlays(&mut self, gfx: &mut Gfx, vp: [f32; 4]) {
        // The camera frame, with everything outside it dimmed.
        if self.show_frame {
            if let Some(n) = self.node_pos(&self.from) {
                let z = self.stage.zoom.max(0.01) * self.bop_z;
                let (fw, fh) = (1280.0 / z, 720.0 / z);
                let a = self.to_screen([n[0] - fw / 2.0, n[1] - fh / 2.0]);
                let fr = [a[0], a[1], fw as f32 * self.zoom, fh as f32 * self.zoom];
                let dim = rgba(0x050814, 0.55);
                gfx.rect(vp[0], vp[1], vp[2], (fr[1] - vp[1]).max(0.0), dim);
                gfx.rect(vp[0], fr[1] + fr[3], vp[2], (vp[1] + vp[3] - fr[1] - fr[3]).max(0.0), dim);
                gfx.rect(vp[0], fr[1], (fr[0] - vp[0]).max(0.0), fr[3], dim);
                gfx.rect(fr[0] + fr[2], fr[1], (vp[0] + vp[2] - fr[0] - fr[2]).max(0.0), fr[3], dim);
                for k in 1..3 {
                    let t = k as f32 / 3.0;
                    gfx.rect(fr[0] + fr[2] * t, fr[1], 1.0, fr[3], [1.0, 1.0, 1.0, 0.22]);
                    gfx.rect(fr[0], fr[1] + fr[3] * t, fr[2], 1.0, [1.0, 1.0, 1.0, 0.22]);
                }
                self.g.glow_ring(gfx, fr, 10.0, rgba(0xff4fa3, 0.35));
                outline(gfx, fr, 2.5, ACCENT2);
                let label = format!("Camera at {} · zoom {}", self.from, fmt_num(z, 3));
                let lw = self.g.measure(&label, 11.0, true) + 30.0;
                let lr = [fr[0] - 2.5, fr[1] - 22.0, lw, 20.0];
                gfx.rect(lr[0], lr[1], lr[2], lr[3], ACCENT2);
                self.g.icon(gfx, Icon::Camera, lr[0] + 7.0, lr[1] + 4.0, 12.0, WHITE);
                self.g.text_mid(gfx, lr[0] + 23.0, lr[1] + 10.0, 11.0, &label, WHITE, true);
            }
        }
        // The selection.
        let sel_box = match &self.sel {
            Sel::Item(l, i) => self.built.get(self.flat(*l, *i)).and_then(|b| b.as_ref().ok()).and_then(|j| self.world.as_ref()?.props.get(*j)).map(|a| self.actor_box(a)),
            Sel::Slot(s) => slot_index(s).and_then(|i| self.world.as_ref()?.chars[i].as_ref()).map(|c| self.actor_box(&c.actor)),
            _ => None,
        };
        if let Some(b) = sel_box {
            self.g.glow_ring(gfx, b, 8.0, rgba(0x4fb3ff, 0.5));
            outline(gfx, b, 2.0, ACCENT);
            for (hx, hy) in [(b[0], b[1]), (b[0] + b[2], b[1]), (b[0], b[1] + b[3]), (b[0] + b[2], b[1] + b[3])] {
                gfx.rect(hx - 5.0, hy - 5.0, 10.0, 10.0, ACCENT);
                gfx.rect(hx - 3.0, hy - 3.0, 6.0, 6.0, WHITE);
            }
        }
        // Feet.
        if self.show_feet {
            let gold = rgba(0xffd36b, 1.0);
            let slots: Vec<(String, [f64; 2], [f64; 2])> = self.stage.slots.iter().map(|(k, s)| (k.to_string(), [s.x, s.y], s.parallax)).collect();
            for (name, p, par) in slots {
                let sh = self.shift([par[0] as f32, par[1] as f32]);
                let s = self.to_screen([p[0] + sh[0] as f64, p[1] + sh[1] as f64]);
                gfx.rect(s[0] - 11.0, s[1] - 1.0, 22.0, 2.0, [0.0, 0.0, 0.0, 0.6]);
                gfx.rect(s[0] - 10.0, s[1] - 1.0, 20.0, 2.0, gold);
                gfx.rect(s[0] - 1.0, s[1] - 10.0, 2.0, 20.0, gold);
                let label = format!("{name} feet");
                let lw = self.g.measure(&label, 10.5, true);
                self.g.text_mid(gfx, s[0] - lw / 2.0 + 1.0, s[1] + 19.0, 10.5, &label, [0.0, 0.0, 0.0, 0.7], true);
                self.g.text_mid(gfx, s[0] - lw / 2.0, s[1] + 18.0, 10.5, &label, gold, true);
            }
        }
        // Camera nodes.
        if self.show_nodes {
            let nodes: Vec<(String, bool)> = self.stage.camera.nodes.iter().map(|(k, n)| (k.to_string(), n.on_actor)).collect();
            for (i, (id, fixed)) in nodes.iter().enumerate() {
                let Some(p) = self.node_pos(id) else { continue };
                let s = self.to_screen(p);
                let c = node_color(id, i);
                let sel = self.sel == Sel::Node(id.clone());
                if sel {
                    self.g.disc(gfx, s[0], s[1], 21.0, rgba(0x4fb3ff, 0.55));
                }
                self.g.disc(gfx, s[0], s[1], 15.0, [0.0, 0.0, 0.0, 0.45]);
                self.g.icon(gfx, Icon::Node, s[0] - 15.0, s[1] - 15.0, 30.0, c);
                let lw = self.g.measure(id, 11.0, true) + if *fixed { 26.0 } else { 14.0 };
                let lr = [s[0] - lw / 2.0, s[1] + 18.0, lw, 18.0];
                self.g.surface_tinted(gfx, Surf::Solid, lr, 6.0, c);
                let mut tx = lr[0] + 7.0;
                if *fixed {
                    self.g.icon(gfx, Icon::Lock, tx - 1.0, lr[1] + 3.0, 11.0, WHITE);
                    tx += 12.0;
                }
                self.g.text_mid(gfx, tx, lr[1] + 9.0, 11.0, id, WHITE, true);
            }
        }
    }

    fn zoom_hud(&mut self, gfx: &mut Gfx, vp: [f32; 4]) {
        let r = [vp[0] + vp[2] - 168.0, vp[1] + vp[3] - 42.0, 158.0, 32.0];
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
            self.fit_view(vp);
        }
        self.g.tooltip("zfit", fr, "Fit the stage (F)");
    }

    fn canvas_input(&mut self, vp: [f32; 4]) {
        let m = self.g.input.mouse;
        let over = self.g.hot(vp);
        // Zoom around the mouse.
        let wheel = if over { self.g.wheel_over(vp) } else { 0.0 };
        if wheel != 0.0 {
            let before = self.to_world(m);
            self.zoom = (self.zoom * 1.15f32.powf(wheel)).clamp(0.05, 4.0);
            let after = self.to_world(m);
            self.center[0] += before[0] - after[0];
            self.center[1] += before[1] - after[1];
        }
        let space = self.g.input.held.contains(&KeyCode::Space);
        if over && (self.g.input.pressed[2] || (self.g.input.pressed[0] && (self.pan_tool || space))) {
            let _ = self.g.clicked(vp);
            self.drag = Drag::Pan { m0: m, c0: self.center };
        } else if over && self.g.input.pressed[0] && self.g.clicked(vp) {
            let hit = self.pick(m);
            self.sel = hit.clone();
            if !matches!(hit, Sel::None) {
                self.insp = 0;
                if let Sel::Node(n) = &hit {
                    self.from = n.clone();
                }
            }
            match self.pos_of(&hit) {
                Some(orig) => self.drag = Drag::Thing { sel: hit, m0: m, orig, moved: false },
                None => self.drag = Drag::Pan { m0: m, c0: self.center },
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
            Drag::Thing { sel, m0, orig, mut moved } => {
                if held {
                    let (dx, dy) = ((m.0 - m0.0) / self.zoom, (m.1 - m0.1) / self.zoom);
                    if moved || dx.abs() * self.zoom > 3.0 || dy.abs() * self.zoom > 3.0 {
                        if !moved {
                            self.checkpoint();
                            moved = true;
                        }
                        let snap = |v: f64| if self.snap > 0.0 { (v / self.snap).round() * self.snap } else { v.round() };
                        self.set_pos(&sel, [snap(orig[0] + dx as f64), snap(orig[1] + dy as f64)]);
                        self.g.cursor = winit::window::CursorIcon::Move;
                    }
                    self.drag = Drag::Thing { sel, m0, orig, moved };
                }
            }
        }
        if over && matches!(self.drag, Drag::None) && (self.pan_tool || space) {
            self.g.cursor = winit::window::CursorIcon::Grab;
        }
    }

    // ------------------------------------------------------------------
    // Inspector
    // ------------------------------------------------------------------

    fn inspector(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, RIGHT, blur);
        let tr = [RIGHT[0] + 8.0, RIGHT[1] + 8.0, RIGHT[2] - 16.0, 28.0];
        if let Some(i) = self.g.tabs(gfx, tr, &["Selection", "Camera", "Stage"], self.insp) {
            self.insp = i;
        }
        let area = [RIGHT[0] + 10.0, tr[1] + tr[3] + 10.0, RIGHT[2] - 14.0, RIGHT[3] - (tr[3] + 26.0)];
        let w = area[2] - 14.0;
        let content = match (self.insp, &self.sel) {
            (0, Sel::Item(..)) => 800.0,
            (0, Sel::Node(_)) => 300.0,
            (0, _) => 320.0,
            (1, _) => 690.0,
            _ => 380.0,
        };
        let y = self.g.begin_scroll(gfx, "insp", area, content);
        match self.insp {
            0 => self.insp_selection(gfx, area[0], y, w),
            1 => self.insp_camera(gfx, area[0], y, w),
            _ => self.insp_stage(gfx, area[0], y, w),
        };
        self.g.end_scroll(gfx);
    }

    fn row(&self, gfx: &mut Gfx, x: f32, y: f32, label: &str) -> f32 {
        self.g.text_mid(gfx, x, y + 13.0, FONT, label, DIM, false);
        x + 86.0
    }

    /// A number field; the new value when it changed.
    #[allow(clippy::too_many_arguments)]
    fn num(&mut self, gfx: &mut Gfx, id: &str, r: [f32; 4], v: f64, step: f64, dec: usize, min: f64, max: f64) -> Option<f64> {
        let mut x = v;
        self.g.number(gfx, id, r, &mut x, step, dec, min, max).then_some(x)
    }

    /// Two number fields labelled `a` and `b`.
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

    fn insp_selection(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        match self.sel.clone() {
            Sel::Item(l, i) => self.insp_item(gfx, l, i, x, y, w),
            Sel::Slot(s) => self.insp_slot(gfx, &s, x, y, w),
            Sel::Node(n) => self.insp_node(gfx, &n, x, y, w),
            Sel::Layer(l) => self.insp_layer(gfx, l, x, y, w),
            Sel::None => {
                let mut y = y;
                y += self.g.paragraph(gfx, x, y, w, 11.0, "Nothing selected. Click something on the stage, or a row in **Layers**, to edit it.", DIM) + 12.0;
                y = self.g.group(gfx, x, y, w, "Quick start");
                for line in ["**Add item** puts a picture, an animated sheet or a solid colour on the stage.", "Drag the yellow crosses to move where characters stand.", "**Camera** sets the zoom, the beat bop and how the camera follows.", "**Test with song** plays a song on this stage as it is now."] {
                    y += self.g.paragraph(gfx, x, y, w, 11.0, line, DIM) + 8.0;
                }
                y
            }
        }
    }

    fn insp_item(&mut self, gfx: &mut Gfx, l: usize, i: usize, x: f32, y: f32, w: f32) -> f32 {
        let Some(it) = self.item(l, i).cloned() else { return y };
        let mut y = y;
        macro_rules! set {
            ($f:expr) => {{
                let f = $f;
                self.edit(|s| {
                    if let Some(it) = s.layers.get_mut(l).and_then(|x| x.items.get_mut(i)) {
                        f(it);
                    }
                })
            }};
        }
        if let Some(Some(Err(e))) = Some(self.built.get(self.flat(l, i))) {
            let msg = format!("Can't show this item: {e}");
            y += self.g.paragraph(gfx, x, y, w, 11.0, &msg, rgba(0xffd36b, 1.0)) + 10.0;
        }
        let fx = self.row(gfx, x, y, "Name");
        if let Some(t) = self.g.field(gfx, "it.name", [fx, y, x + w - fx, 26.0], &it.name, "name", true) {
            set!(move |it: &mut Item| it.name = t);
        }
        y += 34.0;
        let kind = if it.solid.is_some() { 2 } else if it.kind.is_some() || !it.anims.is_empty() { 1 } else { 0 };
        let fx = self.row(gfx, x, y, "Kind");
        let (k, _) = self.g.seg(gfx, fx, y + 2.0, 22.0, &["Image", "Animated", "Solid"], kind, &[]);
        if let Some(k) = k.filter(|k| *k != kind) {
            set!(move |it: &mut Item| match k {
                0 => {
                    it.kind = None;
                    it.solid = None;
                    if it.image.is_none() {
                        it.image = Some(String::new());
                    }
                }
                1 => {
                    it.kind = Some("sparrow".into());
                    it.solid = None;
                    if it.image.is_none() {
                        it.image = Some(String::new());
                    }
                }
                _ => {
                    it.solid = Some((400.0, 300.0, "#000000".into()));
                    it.image = None;
                    it.kind = None;
                }
            });
        }
        y += 34.0;
        if let Some((sw, sh, col)) = it.solid.clone() {
            let fx = self.row(gfx, x, y, "Size");
            if let Some(v) = self.pair(gfx, "it.size", fx, y, x + w - fx, ["W", "H"], [sw, sh], 10.0, 0) {
                set!(move |it: &mut Item| if let Some(s) = &mut it.solid {
                    s.0 = v[0].max(1.0);
                    s.1 = v[1].max(1.0);
                });
            }
            y += 34.0;
            let fx = self.row(gfx, x, y, "Colour");
            if let Some(t) = self.g.field(gfx, "it.solidc", [fx, y, x + w - fx, 26.0], &col, "#000000", true) {
                set!(move |it: &mut Item| if let Some(s) = &mut it.solid {
                    s.2 = t;
                });
            }
            y += 34.0;
        } else {
            let fx = self.row(gfx, x, y, "Picture");
            let img = it.image.clone().unwrap_or_default();
            if let Some(t) = self.g.field(gfx, "it.img", [fx, y, x + w - fx - 34.0, 26.0], &img, "picture name", true) {
                set!(move |it: &mut Item| it.image = Some(t));
            }
            let br = [x + w - 28.0, y, 28.0, 26.0];
            if self.g.button(gfx, "it.browse", br, Some(Icon::Folder), "", Btn::Normal, None, false) {
                if let Some(name) = self.pick_picture() {
                    set!(move |it: &mut Item| it.image = Some(name));
                }
            }
            self.g.tooltip("it.browse", br, "Pick a picture; one from outside the stage's folder is copied into it");
            y += 34.0;
            if kind == 1 {
                let fx = self.row(gfx, x, y, "Animation");
                let names: Vec<String> = it.anims.iter().map(|(k, _)| k.to_string()).collect();
                if names.is_empty() {
                    self.g.text_mid(gfx, fx, y + 13.0, 11.0, "plays the whole sheet", DIM, false);
                } else {
                    let cur = it.anim.as_ref().and_then(|a| names.iter().position(|n| n == a));
                    if let Some(k) = self.g.dropdown(gfx, "it.anim", [fx, y, x + w - fx, 26.0], &names, cur, true) {
                        let n = names[k].clone();
                        set!(move |it: &mut Item| it.anim = Some(n));
                    }
                }
                y += 34.0;
                let fx = self.row(gfx, x, y, "Bop every");
                if let Some(v) = self.num(gfx, "it.dance", [fx, y, 70.0, 26.0], it.dance_every, 1.0, 0, 0.0, 64.0) {
                    set!(move |it: &mut Item| it.dance_every = v);
                }
                self.g.text_mid(gfx, fx + 78.0, y + 13.0, FONT, "beats (0: never)", DIM, false);
                y += 34.0;
            }
        }
        let fx = self.row(gfx, x, y, "Position");
        if let Some(v) = self.pair(gfx, "it.pos", fx, y, x + w - fx, ["X", "Y"], [it.x, it.y], 1.0, 1) {
            set!(move |it: &mut Item| {
                it.x = v[0];
                it.y = v[1];
            });
        }
        y += 34.0;
        if it.solid.is_none() {
            let fx = self.row(gfx, x, y, "Scale");
            if let Some(v) = self.pair(gfx, "it.scale", fx, y, x + w - fx, ["W", "H"], it.scale, 0.05, 2) {
                set!(move |it: &mut Item| it.scale = v);
            }
            y += 34.0;
        }
        let fx = self.row(gfx, x, y, "Angle");
        if let Some(v) = self.num(gfx, "it.angle", [fx, y, 80.0, 26.0], it.angle, 1.0, 1, -360.0, 360.0) {
            set!(move |it: &mut Item| it.angle = v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Skew");
        if let Some(v) = self.pair(gfx, "it.skew", fx, y, x + w - fx, ["X", "Y"], it.skew, 1.0, 1) {
            set!(move |it: &mut Item| it.skew = v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Opacity");
        let mut a = it.alpha as f32;
        if self.g.slider(gfx, "it.alpha", [fx, y + 9.0, x + w - fx - 44.0, 8.0], &mut a, 0.0, 1.0) {
            set!(move |it: &mut Item| it.alpha = (a as f64 * 100.0).round() / 100.0);
        }
        self.g.text_mid(gfx, x + w - 36.0, y + 13.0, FONT, &format!("{}%", (it.alpha * 100.0).round()), TEXT, false);
        y += 34.0;
        let fx = self.row(gfx, x, y, "Blend");
        let blends: Vec<String> = BLENDS.iter().map(|b| { let mut c = b.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default() }).collect();
        let cur = BLENDS.iter().position(|b| Some(*b) == it.blend.as_deref().or(Some("normal")));
        if let Some(k) = self.g.dropdown(gfx, "it.blend", [fx, y, x + w - fx, 26.0], &blends, cur, true) {
            set!(move |it: &mut Item| it.blend = (k > 0).then(|| BLENDS[k].to_owned()));
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Tint");
        let tint = it.color.clone().unwrap_or_default();
        if let Some(t) = self.g.field(gfx, "it.tint", [fx, y, x + w - fx, 26.0], &tint, "none (#rrggbb)", true) {
            set!(move |it: &mut Item| it.color = (!t.trim().is_empty()).then(|| t.trim().to_owned()));
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Flip");
        let (mut fl, mut fly) = (it.flip, it.flip_y);
        let (c1, _) = self.g.toggle(gfx, fx, y + 13.0, "Sideways", &mut fl);
        y += 26.0;
        let (c2, _) = self.g.toggle(gfx, fx, y + 13.0, "Upside down", &mut fly);
        if c1 || c2 {
            set!(move |it: &mut Item| {
                it.flip = fl;
                it.flip_y = fly;
            });
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Smooth");
        let mut sm = it.smooth;
        if self.g.toggle(gfx, fx, y + 13.0, "Smooth scaling", &mut sm).0 {
            set!(move |it: &mut Item| it.smooth = sm);
        }
        y += 34.0;
        y = self.g.group(gfx, x, y, w, "Depth");
        let fx = self.row(gfx, x, y, "Layer");
        let layers: Vec<(usize, String)> = self.stage.layers.iter().enumerate().filter(|(_, l)| l.slots.is_empty()).map(|(k, l)| (k, format!("{} (parallax {})", l.id, fmt_num(l.parallax[0], 2)))).collect();
        let names: Vec<String> = layers.iter().map(|x| x.1.clone()).collect();
        let cur = layers.iter().position(|x| x.0 == l);
        if let Some(k) = self.g.dropdown(gfx, "it.layer", [fx, y, x + w - fx, 26.0], &names, cur, true) {
            let to = layers[k].0;
            if to != l {
                let item = it.clone();
                self.edit(|s| {
                    s.layers[l].items.remove(i);
                    s.layers[to].items.push(item);
                });
                self.hidden.clear();
                self.locked.clear();
                self.sel = Sel::Item(to, self.stage.layers[to].items.len() - 1);
                return y;
            }
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Own parallax");
        let mut own = it.parallax.is_some();
        if self.g.toggle(gfx, fx, y + 13.0, "", &mut own).0 {
            let lp = self.stage.layers[l].parallax;
            set!(move |it: &mut Item| it.parallax = own.then_some(lp));
        }
        if let Some(p) = it.parallax {
            if let Some(v) = self.pair(gfx, "it.par", fx + 44.0, y, x + w - fx - 44.0, ["X", "Y"], p, 0.05, 2) {
                set!(move |it: &mut Item| it.parallax = Some(v));
            }
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Zoom factor");
        if let Some(v) = self.num(gfx, "it.zf", [fx, y, 70.0, 26.0], it.zoom_factor, 0.1, 2, 0.0, 4.0) {
            set!(move |it: &mut Item| it.zoom_factor = v);
        }
        y += 34.0;
        let lp = it.parallax.unwrap_or(self.stage.layers[l].parallax)[0];
        let hint = format!("Parallax {}: {}. Zoom factor 0 keeps the item the same size when the camera zooms.", fmt_num(lp, 2), if lp < 1.0 { "moves slower than the camera, so it looks further away" } else if lp > 1.0 { "moves faster than the camera, so it looks close to the screen" } else { "moves with the camera" });
        y += self.g.paragraph(gfx, x, y, w, 11.0, &hint, DIM) + 10.0;
        y = self.g.group(gfx, x, y, w, "Low quality");
        let hide = Self::low_hidden(&it);
        let (k, _) = self.g.seg(gfx, x, y, 22.0, &["Keep", "Hide"], hide as usize, &[]);
        if let Some(k) = k.filter(|k| (*k == 1) != hide) {
            set!(move |it: &mut Item| {
                if k == 1 {
                    it.extra.insert("low_quality".into(), serde_json::json!("hide"));
                } else {
                    it.extra.remove("low_quality");
                }
            });
        }
        y += 30.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Hidden when the player turns on Low quality, to save memory on slower PCs.", DIM);
        y
    }

    fn insp_slot(&mut self, gfx: &mut Gfx, name: &str, x: f32, y: f32, w: f32) -> f32 {
        let Some(s) = self.stage.slots.get(name).cloned() else { return y };
        let mut y = y;
        let n = name.to_owned();
        macro_rules! set {
            ($f:expr) => {{
                let f = $f;
                let n = n.clone();
                self.edit(|st| {
                    if let Some(s) = st.slots.get_mut(&n) {
                        f(s);
                    }
                })
            }};
        }
        let note = "A **slot** is where a character stands. The cross is the feet: every character stands on it, whatever its art size.";
        let h = self.g.paragraph_h(w - 30.0, 11.0, note) + 16.0;
        self.g.surface(gfx, Surf::BadgeBlue, [x, y, w, h], 8.0);
        self.g.icon(gfx, Icon::Person, x + 8.0, y + 8.0, 13.0, WHITE);
        self.g.paragraph(gfx, x + 26.0, y + 8.0, w - 32.0, 11.0, note, TEXT);
        y += h + 10.0;
        let fx = self.row(gfx, x, y, "Slot");
        self.g.field(gfx, "sl.name", [fx, y, x + w - fx, 26.0], name, "", false);
        y += 34.0;
        let fx = self.row(gfx, x, y, "Feet");
        if let Some(v) = self.pair(gfx, "sl.pos", fx, y, x + w - fx, ["X", "Y"], [s.x, s.y], 1.0, 1) {
            set!(move |s: &mut funkin_core::rmformat::stage::Slot| {
                s.x = v[0];
                s.y = v[1];
            });
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Faces");
        let cur = match s.faces.as_deref() {
            Some("left") => 1,
            Some("right") => 2,
            _ => 0,
        };
        let (k, _) = self.g.seg(gfx, fx, y + 2.0, 22.0, &["Usual", "Left", "Right"], cur, &[]);
        if let Some(k) = k.filter(|k| *k != cur) {
            set!(move |s: &mut funkin_core::rmformat::stage::Slot| s.faces = [None, Some("left".into()), Some("right".into())][k].clone());
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Scale");
        if let Some(v) = self.num(gfx, "sl.scale", [fx, y, 70.0, 26.0], s.scale, 0.05, 2, 0.05, 10.0) {
            set!(move |s: &mut funkin_core::rmformat::stage::Slot| s.scale = v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Parallax");
        if let Some(v) = self.pair(gfx, "sl.par", fx, y, x + w - fx, ["X", "Y"], s.parallax, 0.05, 2) {
            set!(move |s: &mut funkin_core::rmformat::stage::Slot| s.parallax = v);
        }
        y += 34.0;
        if let Some(ci) = slot_index(name) {
            let fx = self.row(gfx, x, y, "Preview with");
            let cur = self.char_list.iter().position(|c| *c == self.cast[ci]);
            let list = self.char_list.clone();
            if let Some(k) = self.g.dropdown(gfx, "sl.cast", [fx, y, x + w - fx, 26.0], &list, cur, true) {
                self.cast[ci] = list[k].clone();
            }
            y += 34.0;
        }
        y += self.g.paragraph(gfx, x, y, w, 11.0, "The preview character is only for placing things here; the song picks who stands in the slot. A character's own camera drift setting wins over this slot's parallax.", DIM);
        y
    }

    fn insp_node(&mut self, gfx: &mut Gfx, id: &str, x: f32, y: f32, w: f32) -> f32 {
        let Some(n) = self.stage.camera.nodes.get(id).cloned() else { return y };
        let mut y = y;
        let fixed = FIXED.contains(&id);
        if fixed {
            let note = format!("**{id}** is one of the three nodes every stage has, so it can't be deleted. It follows the {id}'s camera point, so a taller or shorter character is still aimed at properly; drag it to add an offset.");
            let h = self.g.paragraph_h(w - 30.0, 11.0, &note) + 16.0;
            self.g.surface(gfx, Surf::BadgeBlue, [x, y, w, h], 8.0);
            self.g.icon(gfx, Icon::Lock, x + 8.0, y + 8.0, 13.0, WHITE);
            self.g.paragraph(gfx, x + 26.0, y + 8.0, w - 32.0, 11.0, &note, TEXT);
            y += h + 10.0;
        }
        let fx = self.row(gfx, x, y, "Name");
        if let Some(t) = self.g.field(gfx, "nd.name", [fx, y, x + w - fx, 26.0], id, "name", !fixed) {
            let t = t.trim().replace(' ', "_");
            if !t.is_empty() && t != id && self.stage.camera.nodes.get(&t).is_none() {
                let old = id.to_owned();
                let t2 = t.clone();
                self.edit(|s| {
                    for (k, _) in s.camera.nodes.0.iter_mut() {
                        if *k == old {
                            *k = t2.clone();
                        }
                    }
                });
                if self.from == id {
                    self.from = t.clone();
                }
                self.sel = Sel::Node(t);
                return y;
            }
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, if n.on_actor { "Offset" } else { "Position" });
        let v = if n.on_actor { n.offset } else { [n.x, n.y] };
        if let Some(v) = self.pair(gfx, "nd.pos", fx, y, x + w - fx, ["X", "Y"], v, 1.0, 1) {
            let sel = Sel::Node(id.to_owned());
            self.checkpoint();
            self.set_pos(&sel, v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Colour");
        let i = self.stage.camera.nodes.iter().position(|(k, _)| k == id).unwrap_or(0);
        self.g.surface_tinted(gfx, Surf::Solid, [fx, y + 3.0, 28.0, 20.0], 5.0, node_color(id, i));
        y += 34.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "In the chart editor, the **Camera focus** event can lock onto this node by name.", DIM) + 10.0;
        let bw = self.g.button_w(Some(Icon::Camera), "Preview from here", None);
        if self.g.button(gfx, "nd.view", [x, y, bw, 28.0], Some(Icon::Camera), "Preview from here", Btn::Normal, None, false) {
            self.from = id.to_owned();
        }
        if !fixed {
            let dw = self.g.button_w(Some(Icon::Trash), "Delete", None);
            if self.g.button(gfx, "nd.del", [x + bw + 8.0, y, dw, 28.0], Some(Icon::Trash), "Delete", Btn::Normal, None, false) {
                self.delete_selection();
            }
        }
        y + 36.0
    }

    fn insp_layer(&mut self, gfx: &mut Gfx, l: usize, x: f32, y: f32, w: f32) -> f32 {
        let Some(layer) = self.stage.layers.get(l).cloned() else { return y };
        let mut y = y;
        let fx = self.row(gfx, x, y, "Name");
        if let Some(t) = self.g.field(gfx, "ly.name", [fx, y, x + w - fx, 26.0], &layer.id, "name", true) {
            self.edit(|s| s.layers[l].id = t);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Parallax");
        if let Some(v) = self.pair(gfx, "ly.par", fx, y, x + w - fx, ["X", "Y"], layer.parallax, 0.05, 2) {
            self.edit(|s| s.layers[l].parallax = v);
        }
        y += 34.0;
        let bw = self.g.button_w(None, "Bring forward", None);
        if self.g.button(gfx, "ly.up", [x, y, bw, 28.0], None, "Bring forward", Btn::Normal, None, false) {
            self.reorder(1);
        }
        let sw = self.g.button_w(None, "Send back", None);
        if self.g.button(gfx, "ly.down", [x + bw + 8.0, y, sw, 28.0], None, "Send back", Btn::Normal, None, false) {
            self.reorder(-1);
        }
        y += 38.0;
        let hint = if layer.slots.is_empty() {
            "Below 1 moves slower than the camera (far away); above 1 moves faster (close to the screen, like curtains). Turn on **Parallax preview** and pick another camera node to see it."
        } else {
            "The characters stand in this layer: layers above it draw in front of them, layers below draw behind."
        };
        y += self.g.paragraph(gfx, x, y, w, 11.0, hint, DIM);
        y
    }

    fn insp_camera(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        let c = self.stage.camera.clone();
        let mut y = y;
        let fx = self.row(gfx, x, y, "Stage zoom");
        if let Some(v) = self.num(gfx, "cam.zoom", [fx, y, 80.0, 26.0], self.stage.zoom, 0.05, 2, 0.05, 10.0) {
            self.edit(|s| s.zoom = v);
        }
        y += 34.0;
        y = self.g.group(gfx, x, y, w, "Following");
        let fx = self.row(gfx, x, y, "Follow speed");
        if let Some(v) = self.num(gfx, "cam.follow", [fx, y, 80.0, 26.0], c.follow_speed, 0.1, 2, 0.0, 20.0) {
            self.edit(|s| s.camera.follow_speed = v);
        }
        y += 34.0;
        let mut sc = c.follow_scales_with_rate;
        if self.g.toggle(gfx, x, y + 13.0, "Faster when the song is sped up", &mut sc).0 {
            self.edit(|s| s.camera.follow_scales_with_rate = sc);
        }
        y += 30.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "How quickly the camera glides to the node it's aiming at. 1.0 is the usual speed.", DIM) + 10.0;
        y = self.g.group(gfx, x, y, w, "Beat bop");
        let b = c.bop.clone();
        let fx = self.row(gfx, x, y, "Every");
        if let Some(v) = self.num(gfx, "bop.every", [fx, y, 70.0, 26.0], b.every, 1.0, 0, 0.0, 64.0) {
            self.edit(|s| s.camera.bop.every = v);
        }
        self.g.text_mid(gfx, fx + 78.0, y + 13.0, FONT, "beats (0: never)", DIM, false);
        y += 34.0;
        let fx = self.row(gfx, x, y, "World zoom");
        if let Some(v) = self.num(gfx, "bop.world", [fx, y, 80.0, 26.0], b.world, 0.005, 3, 0.0, 1.0) {
            self.edit(|s| s.camera.bop.world = v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "HUD zoom");
        if let Some(v) = self.num(gfx, "bop.hud", [fx, y, 80.0, 26.0], b.hud, 0.005, 3, 0.0, 1.0) {
            self.edit(|s| s.camera.bop.hud = v);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Starts");
        let cur = (b.starts == "first_hit") as usize;
        let (k, _) = self.g.seg(gfx, fx, y + 2.0, 22.0, &["At the start", "First note hit"], cur, &[]);
        if let Some(k) = k.filter(|k| *k != cur) {
            self.edit(|s| s.camera.bop.starts = if k == 1 { "first_hit".into() } else { "start".into() });
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Mode");
        let cur = (b.mode == "multiply") as usize;
        let (k, _) = self.g.seg(gfx, fx, y + 2.0, 22.0, &["Add", "Multiply"], cur, &[]);
        if let Some(k) = k.filter(|k| *k != cur) {
            self.edit(|s| s.camera.bop.mode = if k == 1 { "multiply".into() } else { "add".into() });
        }
        y += 34.0;
        if b.mode == "add" {
            let mut hold = b.holds_zoom;
            if self.g.toggle(gfx, x, y + 11.0, "Zooms stay until the next one", &mut hold).0 {
                self.edit(|s| s.camera.bop.holds_zoom = hold);
            }
            y += 30.0;
        }
        let fx = self.row(gfx, x, y, "Limit");
        let kinds = ["absolute", "relative", "plus"];
        let names = vec!["Zoom at most".to_owned(), "Times stage zoom".to_owned(), "Stage zoom plus".to_owned()];
        let cur = kinds.iter().position(|k| *k == b.cap.kind);
        if let Some(k) = self.g.dropdown(gfx, "bop.cap", [fx, y, x + w - fx - 66.0, 26.0], &names, cur, true) {
            self.edit(|s| s.camera.bop.cap.kind = kinds[k].into());
        }
        if let Some(v) = self.num(gfx, "bop.capz", [x + w - 60.0, y, 60.0, 26.0], b.cap.zoom, 0.05, 2, 0.0, 10.0) {
            self.edit(|s| s.camera.bop.cap.zoom = v);
        }
        y += 34.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "**Add** puts the amount on top of the zoom; **Multiply** grows it by a percentage, so zoomed-in stages bop a bit more. The limit stops scripts piling bops too far. Press play in the bottom bar to see it.", DIM) + 10.0;
        y = self.g.group(gfx, x, y, w, "Settling after a bop");
        let fx = self.row(gfx, x, y, "World");
        if let Some(v) = self.num(gfx, "zr.world", [fx, y, 80.0, 26.0], c.zoom_return.speed, 0.1, 2, 0.1, 50.0) {
            self.edit(|s| s.camera.zoom_return.speed = v);
        }
        self.g.text_mid(gfx, fx + 88.0, y + 13.0, FONT, "per second", DIM, false);
        y += 34.0;
        let fx = self.row(gfx, x, y, "HUD");
        if let Some(v) = self.num(gfx, "zr.hud", [fx, y, 80.0, 26.0], c.zoom_return.hud_speed, 0.1, 2, 0.1, 50.0) {
            self.edit(|s| s.camera.zoom_return.hud_speed = v);
        }
        self.g.text_mid(gfx, fx + 88.0, y + 13.0, FONT, "per second", DIM, false);
        y += 34.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "How fast the zoom eases back after each bop. The same at any frame rate.", DIM) + 10.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Imported stages fill these in with their engine's own values, so they feel the same as before.", DIM);
        y
    }

    fn insp_stage(&mut self, gfx: &mut Gfx, x: f32, y: f32, w: f32) -> f32 {
        let mut y = y;
        let fx = self.row(gfx, x, y, "Name");
        let name = self.stage.name.clone();
        if let Some(t) = self.g.field(gfx, "st.name", [fx, y, x + w - fx, 26.0], &name, "shown in menus", true) {
            self.edit(|s| s.name = t);
        }
        y += 34.0;
        let fx = self.row(gfx, x, y, "Folder");
        let folder = format!("stages/{}/", self.id);
        self.g.field(gfx, "st.folder", [fx, y, x + w - fx, 26.0], &folder, "", false);
        y += 34.0;
        let fx = self.row(gfx, x, y, "Pixel art");
        let all_pixel = self.stage.layers.iter().flat_map(|l| l.items.iter()).all(|it| !it.smooth) && self.stage.layers.iter().any(|l| !l.items.is_empty());
        let mut px = all_pixel;
        if self.g.toggle(gfx, fx, y + 13.0, "Pixel stage", &mut px).0 {
            self.edit(|s| {
                for l in s.layers.iter_mut() {
                    for it in l.items.iter_mut() {
                        it.smooth = !px;
                    }
                }
            });
        }
        y += 30.0;
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Turns smoothing off for every item, for sharp pixel art.", DIM) + 10.0;
        y = self.g.group(gfx, x, y, w, "Scripts");
        let dir = self.stage_dir();
        let scripts: Vec<String> = funkin_core::vfs::read_dir(&dir)
            .map(|l| l.into_iter().filter_map(|e| e.path.file_name().map(|n| n.to_string_lossy().into_owned())).filter(|n| n.ends_with(".tape") || n.ends_with(".hxc") || n.ends_with(".lua")).collect())
            .unwrap_or_default();
        for s in &scripts {
            self.g.icon(gfx, Icon::Note, x + 2.0, y + 6.0, 13.0, WHITE);
            self.g.text_mid(gfx, x + 22.0, y + 12.0, FONT, s, TEXT, false);
            y += 26.0;
        }
        if scripts.is_empty() {
            self.g.text_mid(gfx, x, y + 10.0, 11.0, "No stage scripts yet.", DIM, false);
            y += 24.0;
        }
        y += self.g.paragraph(gfx, x, y, w, 11.0, "Scripts in this stage's folder run whenever a song uses it.", DIM) + 8.0;
        let bw = self.g.button_w(Some(Icon::Plus), "New stage script", None);
        if self.g.button(gfx, "st.script", [x, y, bw, 28.0], Some(Icon::Plus), "New stage script", Btn::Normal, None, false) {
            let p = dir.join(format!("{}.tape", self.id));
            if p.exists() {
                self.flash(&format!("{} already exists", p.display()), true);
            } else {
                let _ = std::fs::create_dir_all(&dir);
                let body = "// Runs whenever a song uses this stage.\n\non beat(e) {\n    // if e.beat % 4 == 0 { cam.bop(); }\n}\n";
                match std::fs::write(&p, body) {
                    Ok(()) => self.flash(&format!("Made {}", p.display()), false),
                    Err(e) => self.flash(&format!("Couldn't make the script: {e}"), true),
                }
            }
        }
        y += 38.0;
        y = self.g.group(gfx, x, y, w, "Check");
        let failed: Vec<String> = self.built.iter().filter_map(|b| b.as_ref().err().cloned()).collect();
        if failed.is_empty() {
            let msg = format!("All pictures found · {} slots · {} camera nodes", self.stage.slots.len(), self.stage.camera.nodes.len());
            self.g.icon(gfx, Icon::Check, x, y + 1.0, 13.0, crate::glass::OK);
            y += self.g.paragraph(gfx, x + 18.0, y, w - 18.0, 11.0, &msg, DIM);
        } else {
            for f in failed.iter().take(6) {
                self.g.icon(gfx, Icon::Warn, x, y + 1.0, 13.0, rgba(0xffd36b, 1.0));
                y += self.g.paragraph(gfx, x + 18.0, y, w - 18.0, 11.0, f, DIM) + 4.0;
            }
        }
        y
    }

    /// Pick a picture file: one inside the game folder is used where it is;
    /// one from outside is copied into the stage's folder.
    fn pick_picture(&mut self) -> Option<String> {
        let p = crate::file_dialog::open_dialog("Pictures", &["png"])?;
        let stem = p.file_stem()?.to_string_lossy().into_owned();
        let dir = self.stage_dir();
        if p.parent() == Some(dir.as_path()) {
            return Some(stem);
        }
        if let Ok(rel) = p.strip_prefix(&self.root) {
            let rel = rel.with_extension("");
            return Some(format!("/{}", rel.to_string_lossy().replace('\\', "/")));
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
        self.flash(&format!("Copied {stem} into stages/{}/", self.id), false);
        self.key.clear();
        Some(stem)
    }

    // ------------------------------------------------------------------
    // Bottom bars
    // ------------------------------------------------------------------

    fn playbar(&mut self, gfx: &mut Gfx) -> Option<Outcome> {
        let blur = self.blur();
        self.g.panel(gfx, PLAY, blur);
        let cy = PLAY[1] + PLAY[3] / 2.0;
        let pr = [PLAY[0] + 10.0, cy - 17.0, 34.0, 34.0];
        if self.g.hot(pr) {
            self.g.glow(gfx, pr, 8.0, rgba(0x4fb3ff, 0.7));
        }
        self.g.surface(gfx, Surf::Round, pr, 17.0);
        self.g.icon(gfx, if self.bop_on { Icon::Pause } else { Icon::Play }, pr[0] + 9.0, pr[1] + 9.0, 16.0, WHITE);
        if self.g.clicked(pr) {
            self.toggle_bop();
        }
        self.g.tooltip("bop", pr, "Preview the camera bop at this tempo");
        let mut x = pr[0] + 46.0;
        if self.bop_on {
            self.g.text_mid(gfx, x, cy - 7.0, 14.0, &format!("Beat {}", self.bop_beat), TEXT, true);
            let b = &self.stage.camera.bop;
            let sub = format!("bops every {} beats · {}", fmt_num(b.every, 0), b.mode);
            self.g.text_mid(gfx, x, cy + 9.0, 11.0, &sub, DIM, false);
        } else {
            self.g.text_mid(gfx, x, cy - 7.0, 14.0, "Bop preview", TEXT, true);
            self.g.text_mid(gfx, x, cy + 9.0, 11.0, "press play to see the beat zoom", DIM, false);
        }
        x += 190.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "Tempo", DIM, false) + 8.0;
        if let Some(v) = self.num(gfx, "bpm", [x, cy - 13.0, 64.0, 26.0], self.bpm, 5.0, 0, 20.0, 400.0) {
            self.bpm = v;
        }
        x += 70.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "BPM", DIM, false) + 14.0;
        gfx.rect(x, cy - 12.0, 1.0, 24.0, EDGE_DIM);
        x += 14.0;
        let (_, w) = self.g.toggle(gfx, x, cy, "Feet markers", &mut self.show_feet);
        x += w + 14.0;
        let (_, w) = self.g.toggle(gfx, x, cy, "Camera nodes", &mut self.show_nodes);
        x += w + 14.0;
        let (_, _) = self.g.toggle(gfx, x, cy, "Low quality", &mut self.low_quality);
        // Right: the song to test with.
        let names: Vec<String> = self.songs.iter().map(|(s, st)| if *st == self.id { format!("{s} (this stage)") } else { s.clone() }).collect();
        let dr = [PLAY[0] + PLAY[2] - 230.0, cy - 13.0, 220.0, 26.0];
        if let Some(k) = self.g.dropdown(gfx, "testsong", dr, &names, Some(self.test_song), !names.is_empty()) {
            self.test_song = k;
        }
        self.g.tooltip("testsong", dr, "The song Test with song plays on this stage");
        self.g.text_mid(gfx, dr[0] - 8.0 - self.g.measure("Test song", FONT, false), cy, FONT, "Test song", DIM, false);
        None
    }

    fn status_bar(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, STATUS, blur);
        let cy = STATUS[1] + STATUS[3] / 2.0;
        let mut x = STATUS[0] + 12.0;
        let items_n: usize = self.stage.layers.iter().map(|l| l.items.len()).sum();
        let sel = match &self.sel {
            Sel::None => "—".to_owned(),
            Sel::Layer(l) => format!("{} layer", self.stage.layers.get(*l).map_or("", |x| x.id.as_str())),
            Sel::Item(l, i) => self.item(*l, *i).map_or(String::new(), |it| it.name.clone()),
            Sel::Slot(s) => format!("{s} slot"),
            Sel::Node(n) => format!("{n} camera node"),
        };
        let items = [("Items ", items_n.to_string()), ("Layers ", self.stage.layers.len().to_string()), ("Slots ", self.stage.slots.len().to_string()), ("Nodes ", self.stage.camera.nodes.len().to_string()), ("Selected ", sel)];
        for (label, v) in items {
            x += self.g.text_mid(gfx, x, cy, 11.0, label, DIM, false);
            x += self.g.text_mid(gfx, x, cy, 11.0, &v, TEXT, true) + 18.0;
        }
        let failed = self.built.iter().filter(|b| b.is_err()).count();
        let (msg, col, icon) = match &self.status {
            Some((m, _, true)) => (m.clone(), rgba(0xff9c9c, 1.0), Icon::Warn),
            Some((m, _, false)) => (m.clone(), TEXT, Icon::Check),
            None if failed > 0 => (format!("{failed} items can't be shown (see Stage > Check)"), rgba(0xffd36b, 1.0), Icon::Warn),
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
                let close = self.g.modal(gfx, r, Icon::Folder, "Open a stage", blur);
                let fr = [r[0] + 14.0, r[1] + 48.0, r[2] - 28.0, 28.0];
                if let Some(t) = self.g.field(gfx, "open.filter", fr, &filter, "Search stages…", true) {
                    filter = t;
                }
                let list: Vec<String> = self.stage_list.iter().filter(|s| filter.is_empty() || s.to_lowercase().contains(&filter.to_lowercase())).cloned().collect();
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
                    self.g.icon(gfx, Icon::Layers, ir[0] + 8.0, ir[1] + 7.0, 13.0, WHITE);
                    self.g.text_mid(gfx, ir[0] + 30.0, ir[1] + 13.5, FONT, id, TEXT, false);
                    if self.g.clicked(ir) {
                        pick = Some(id.clone());
                    }
                    y += 30.0;
                }
                if list.is_empty() {
                    self.g.text_mid(gfx, area[0] + 8.0, area[1] + 14.0, FONT, "No stages match.", DIM, false);
                }
                self.g.end_scroll(gfx);
                let nw = self.g.button_w(Some(Icon::Plus), "New stage…", None);
                let nr = [r[0] + 14.0, r[1] + r[3] - 44.0, nw, 30.0];
                let new = self.g.button(gfx, "open.new", nr, Some(Icon::Plus), "New stage…", Btn::Normal, None, false);
                if let Some(id) = pick {
                    self.request_load(&id);
                } else if new {
                    self.modal = Modal::NewStage { name: String::new() };
                } else if close && self.id.is_empty() {
                    self.request_quit();
                } else if !close {
                    self.modal = Modal::Open { filter };
                }
            }
            Modal::NewStage { mut name } => {
                let r = [450.0, 240.0, 380.0, 180.0];
                let close = self.g.modal(gfx, r, Icon::Plus, "New stage", blur);
                self.g.text_mid(gfx, r[0] + 14.0, r[1] + 58.0, FONT, "Name", DIM, false);
                let fr = [r[0] + 70.0, r[1] + 45.0, r[2] - 84.0, 28.0];
                let mut done = false;
                if let Some(t) = self.g.field(gfx, "newstage", fr, &name, "myStage", true) {
                    name = t;
                    done = !name.trim().is_empty();
                }
                self.g.paragraph(gfx, r[0] + 14.0, r[1] + 82.0, r[2] - 28.0, 11.0, "Starts with a back layer, the three character slots and the three camera nodes. Saved in stages/<name>/.", DIM);
                let ar = [r[0] + r[2] - 14.0 - 100.0, r[1] + r[3] - 44.0, 100.0, 30.0];
                if self.g.button(gfx, "newstage.make", ar, Some(Icon::Plus), "Make it", Btn::Primary, None, false) || done {
                    self.new_stage(&name);
                } else if !close {
                    self.modal = Modal::NewStage { name };
                } else if self.id.is_empty() {
                    self.modal = Modal::Open { filter: String::new() };
                }
            }
            Modal::AddItem { mut kind, mut image, mut name, mut size, mut color } => {
                let target = self.stage.layers.get(self.target_layer()).map(|l| l.id.clone()).unwrap_or_default();
                let r = [340.0, 170.0, 600.0, 380.0];
                let close = self.g.modal(gfx, r, Icon::Plus, &format!("Add an item to {target}"), blur);
                let tiles: [(Icon, &str, &str); 3] = [(Icon::Image, "Image", "A still picture: sky, floor, props"), (Icon::Film, "Animated sheet", "Sparrow or Animate art; can bop to the beat"), (Icon::Square, "Solid colour", "A coloured box, no art needed")];
                let tw = (r[2] - 28.0 - 16.0) / 3.0;
                for (k, (icon, title, sub)) in tiles.iter().enumerate() {
                    let tr = [r[0] + 14.0 + k as f32 * (tw + 8.0), r[1] + 50.0, tw, 92.0];
                    let on = kind == k;
                    self.g.surface(gfx, if on { Surf::ItemOn } else if self.g.hot(tr) { Surf::Hover } else { Surf::Item }, tr, 8.0);
                    if on {
                        self.g.glow(gfx, tr, 8.0, rgba(0x4fb3ff, 0.4));
                    }
                    self.g.icon(gfx, *icon, tr[0] + tw / 2.0 - 13.0, tr[1] + 12.0, 26.0, WHITE);
                    self.g.text_center(gfx, [tr[0], tr[1] + 42.0, tw, 18.0], FONT, title, TEXT, true);
                    self.g.paragraph(gfx, tr[0] + 8.0, tr[1] + 60.0, tw - 16.0, 10.5, sub, DIM);
                    if self.g.clicked(tr) {
                        kind = k;
                    }
                }
                let mut y = r[1] + 156.0;
                let fx = r[0] + 110.0;
                let fw = r[2] - 124.0;
                if kind < 2 {
                    self.g.text_mid(gfx, r[0] + 14.0, y + 14.0, FONT, "Picture", DIM, false);
                    if let Some(t) = self.g.field(gfx, "add.img", [fx, y, fw - 100.0, 28.0], &image, "a picture in the stage's folder", true) {
                        image = t;
                    }
                    if self.g.button(gfx, "add.browse", [fx + fw - 94.0, y, 94.0, 28.0], Some(Icon::Folder), "Browse", Btn::Normal, None, false) {
                        if let Some(p) = self.pick_picture() {
                            if name == "newItem" {
                                name = p.rsplit('/').next().unwrap_or(&p).to_owned();
                            }
                            image = p;
                        }
                    }
                } else {
                    self.g.text_mid(gfx, r[0] + 14.0, y + 14.0, FONT, "Size", DIM, false);
                    if let Some(v) = self.pair(gfx, "add.size", fx, y, 220.0, ["W", "H"], size, 10.0, 0) {
                        size = v;
                    }
                    self.g.text_mid(gfx, fx + 240.0, y + 14.0, FONT, "Colour", DIM, false);
                    if let Some(t) = self.g.field(gfx, "add.color", [fx + 290.0, y, fw - 290.0, 28.0], &color, "#000000", true) {
                        color = t;
                    }
                }
                y += 40.0;
                self.g.text_mid(gfx, r[0] + 14.0, y + 14.0, FONT, "Name", DIM, false);
                if let Some(t) = self.g.field(gfx, "add.name", [fx, y, fw, 28.0], &name, "name", true) {
                    name = t;
                }
                y += 40.0;
                let note = format!("It goes in the middle of the camera view. Pictures picked from outside the game folder are copied into **stages/{}/**, so the stage folder has everything it needs.", self.id);
                self.g.paragraph(gfx, r[0] + 14.0, y, r[2] - 28.0, 11.0, &note, DIM);
                let ar = [r[0] + r[2] - 14.0 - 110.0, r[1] + r[3] - 44.0, 110.0, 30.0];
                let cw = self.g.button_w(None, "Cancel", None);
                let cr = [ar[0] - 8.0 - cw, ar[1], cw, 30.0];
                let cancel = self.g.button(gfx, "add.cancel", cr, None, "Cancel", Btn::Normal, None, false);
                if self.g.button(gfx, "add.ok", ar, Some(Icon::Plus), "Add item", Btn::Primary, None, false) {
                    let mut it: Item = serde_json::from_value(serde_json::json!({ "name": name })).expect("item");
                    match kind {
                        2 => it.solid = Some((size[0].max(1.0), size[1].max(1.0), if color.trim().is_empty() { "#000000".into() } else { color.trim().to_owned() })),
                        k => {
                            it.image = Some(image.trim().to_owned());
                            if k == 1 {
                                it.kind = Some("sparrow".into());
                            }
                        }
                    }
                    self.add_item(it);
                } else if !(close || cancel) {
                    self.modal = Modal::AddItem { kind, image, name, size, color };
                }
            }
            Modal::Keys => {
                let r = [400.0, 130.0, 480.0, 440.0];
                let close = self.g.modal(gfx, r, Icon::Gear, "Keyboard shortcuts", blur);
                let keys = [
                    ("V / H", "Move tool / pan tool"),
                    ("Space + drag", "Look around"),
                    ("Middle drag", "Look around"),
                    ("Wheel", "Zoom at the mouse"),
                    ("F", "Fit the stage"),
                    ("Arrows", "Nudge by 1 (Shift: 10)"),
                    ("[ / ]", "Send back / bring forward"),
                    ("Ctrl+D", "Duplicate"),
                    ("Del", "Delete"),
                    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                    ("Ctrl+S", "Save"),
                    ("Ctrl+O", "Open a stage"),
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
