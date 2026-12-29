//! The 3D stage editor's screen: menu bar, toolbar, the stage's contents and
//! the shelf of things to add, the 3D view with its handles, and the
//! inspector.

use winit::keyboard::KeyCode;

use super::editor::*;
use super::format::*;
use super::math::*;
use super::rows::*;
use crate::gfx::Gfx;
use crate::glass::{inside, rgba, Btn, Icon, MenuItem, Surf, ACCENT, DIM, EDGE_DIM, FONT, SMALL, TEXT, WHITE};

const MENU: [f32; 4] = [8.0, 8.0, 1264.0, 28.0];
const TOOLS: [f32; 4] = [8.0, 42.0, 1264.0, 36.0];
const LEFT: [f32; 4] = [8.0, 84.0, 230.0, 340.0];
const SHELF: [f32; 4] = [8.0, 430.0, 230.0, 254.0];
const RIGHT: [f32; 4] = [954.0, 84.0, 318.0, 600.0];
const STATUS: [f32; 4] = [8.0, 690.0, 1264.0, 22.0];
const SNAPS: [f32; 6] = [0.0, 0.05, 0.1, 0.25, 0.5, 1.0];
const TURNS: [f32; 5] = [0.0, 5.0, 15.0, 45.0, 90.0];
const MOVES: [(Move3, &str); 6] =
    [(Move3::Still, "Stays still"), (Move3::Spin, "Spins"), (Move3::Circle, "Drives in a circle"), (Move3::Hop, "Hops on the beat"), (Move3::Float, "Floats up and down"), (Move3::Drift, "Drifts across")];

fn spot_name(i: usize) -> &'static str {
    ["Player", "Opponent", "Spectator"][i.min(2)]
}

fn cam_name(d: &Stage3d, i: usize) -> String {
    if i < 3 {
        format!("{} camera", spot_name(i))
    } else {
        d.cameras.get(i).name.clone()
    }
}

impl RowKit for Stage3dEditor {
    fn g(&mut self) -> &mut crate::glass::Glass {
        &mut self.g
    }
}

impl Stage3dEditor {
    fn blur(&self) -> Option<(crate::gfx::TexId, f32, f32)> {
        self.bg.as_ref().map(|b| b.blur)
    }

    pub(super) fn draw_all(&mut self, gfx: &mut Gfx, dt: f32) -> Option<Outcome> {
        if let Some(b) = &self.bg {
            gfx.image(b.sharp, [0.0, 0.0, 640.0, 360.0], 0.0, 0.0, crate::gfx::VIEW_W, crate::gfx::VIEW_H, WHITE);
        }
        let modal = !matches!(self.modal, Modal::None);
        self.g.set_live(!modal);
        let mut out = self.menu_bar(gfx);
        out = out.or(self.toolbar(gfx));
        self.contents(gfx);
        self.shelf(gfx);
        self.center(gfx, dt);
        self.inspector(gfx);
        self.status_bar(gfx);
        if modal {
            self.draw_modal(gfx);
        }
        out
    }

    // ------------------------------------------------------------------
    // Bars
    // ------------------------------------------------------------------

    fn menu_bar(&mut self, gfx: &mut Gfx) -> Option<Outcome> {
        let blur = self.blur();
        self.g.panel(gfx, MENU, blur);
        let cy = MENU[1] + MENU[3] / 2.0;
        self.g.icon(gfx, Icon::Logo, MENU[0] + 10.0, cy - 8.0, 16.0, WHITE);
        let mut x = MENU[0] + 32.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "RM Engine · 3D Stage Editor", TEXT, true) + 16.0;
        let some = matches!(self.sel, Sel::Obj(_));
        let menus: Vec<(&str, Vec<MenuItem>)> = vec![
            (
                "File",
                vec![
                    MenuItem::new("New 3D stage…"),
                    MenuItem::new("Open 3D stage…").hint("Ctrl+O"),
                    MenuItem::new("Save").hint("Ctrl+S").sep(),
                    MenuItem::new("Bring in a model…").sep(),
                    MenuItem::new("Open the stage's folder"),
                    MenuItem::new("Back to the main menu").sep(),
                ],
            ),
            (
                "Edit",
                vec![
                    MenuItem::new("Undo").hint("Ctrl+Z").enabled(!self.undo.is_empty()),
                    MenuItem::new("Redo").hint("Ctrl+Y").enabled(!self.redo.is_empty()),
                    MenuItem::new("Duplicate").hint("Ctrl+D").enabled(some).sep(),
                    MenuItem::new("Copy").hint("Ctrl+C").enabled(some),
                    MenuItem::new("Paste").hint("Ctrl+V").enabled(self.clip.is_some()),
                    MenuItem::new("Put in a folder").hint("Ctrl+G").enabled(some),
                    MenuItem::new("Drop to the floor").hint("End").enabled(some),
                    MenuItem::new("Delete").hint("Del").enabled(some),
                ],
            ),
            (
                "View",
                vec![
                    MenuItem::new("Look at the selection").hint("F"),
                    MenuItem::new("Back to the start").hint("Home"),
                    MenuItem::new("Floor grid").hint("G").checked(self.grid).sep(),
                    MenuItem::new("Lights and cameras").checked(self.marks),
                    MenuItem::new("Movement plays").hint("P").checked(self.playing),
                ],
            ),
            ("Help", vec![MenuItem::new("Keyboard and mouse").hint("F1")]),
        ];
        for (name, items) in menus {
            let w = self.g.menu_w(name);
            if let Some(i) = self.g.menu(gfx, &format!("menu.{name}"), [x, MENU[1] + 3.0, w, MENU[3] - 6.0], name, items) {
                match (name, i) {
                    ("File", 0) => self.modal = Modal::New { name: String::new() },
                    ("File", 1) => self.modal = Modal::Open { filter: String::new() },
                    ("File", 2) => self.save(),
                    ("File", 3) => self.pick_model(),
                    ("File", 4) if !self.id.is_empty() => crate::file_dialog::open_folder(&self.dir),
                    ("File", 5) => self.leave(),
                    ("Edit", 0) => self.step_undo(true),
                    ("Edit", 1) => self.step_undo(false),
                    ("Edit", 2) => self.duplicate(),
                    ("Edit", 3) => {
                        if let Sel::Obj(id) = self.sel {
                            self.clip = self.doc.find(id).cloned();
                        }
                    }
                    ("Edit", 4) => self.paste(),
                    ("Edit", 5) => self.group(),
                    ("Edit", 6) => self.to_floor(),
                    ("Edit", 7) => self.delete(),
                    ("View", 0) => self.focus(),
                    ("View", 1) => self.home(),
                    ("View", 2) => self.grid = !self.grid,
                    ("View", 3) => self.marks = !self.marks,
                    ("View", 4) => self.playing = !self.playing,
                    ("Help", _) => self.modal = Modal::Keys,
                    _ => {}
                }
            }
            x += w + 2.0;
        }
        let saved = match (self.dirty, self.saved_at) {
            (true, _) => "unsaved changes".to_owned(),
            (false, Some(t)) if t.elapsed().as_secs() >= 60 => format!("saved {} min ago", t.elapsed().as_secs() / 60),
            (false, Some(_)) => "saved just now".into(),
            (false, None) => "no changes".into(),
        };
        let (name, tail) = (self.title(), format!(" · {saved}"));
        let mut tx = MENU[0] + MENU[2] - 12.0 - self.g.measure(&name, FONT, true) - self.g.measure(&tail, FONT, false);
        tx += self.g.text_mid(gfx, tx, cy, FONT, &name, TEXT, true);
        self.g.text_mid(gfx, tx, cy, FONT, &tail, if self.dirty { rgba(0xffd36b, 1.0) } else { DIM }, false);
        None
    }

    fn toolbar(&mut self, gfx: &mut Gfx) -> Option<Outcome> {
        let blur = self.blur();
        self.g.panel(gfx, TOOLS, blur);
        let (y, h, cy) = (TOOLS[1] + 5.0, 26.0, TOOLS[1] + TOOLS[3] / 2.0);
        let mut x = TOOLS[0] + 8.0;
        for (id, icon, tip) in [("t.undo", Icon::Undo, "Undo (Ctrl+Z)"), ("t.redo", Icon::Redo, "Redo (Ctrl+Y)"), ("t.save", Icon::Save, "Save (Ctrl+S)")] {
            let r = [x, y, 32.0, h];
            if self.g.button(gfx, id, r, Some(icon), "", Btn::Normal, None, false) {
                match id {
                    "t.undo" => self.step_undo(true),
                    "t.redo" => self.step_undo(false),
                    _ => self.save(),
                }
            }
            self.g.tooltip(id, r, tip);
            x += 36.0;
        }
        x += 6.0;
        let tools = [(Tool::Select, "Select"), (Tool::Move, "Move"), (Tool::Scale, "Scale"), (Tool::Turn, "Turn")];
        let cur = tools.iter().position(|t| t.0 == self.tool).unwrap_or(0);
        let (pick, w) = self.g.seg(gfx, x, y + 2.0, 22.0, &tools.map(|t| t.1), cur, &[]);
        self.g.tooltip("t.tool", [x, y, w, h], "What dragging the handles does (keys 1 to 4)");
        if let Some(i) = pick {
            self.tool = tools[i].0;
        }
        x += w + 12.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "Snap", DIM, false) + 6.0;
        let names = SNAPS.map(|s| if s == 0.0 { "off".to_owned() } else { format!("{s}") });
        let r = [x, y + 2.0, 62.0, 22.0];
        if let Some(i) = self.g.dropdown(gfx, "t.snap", r, &names, SNAPS.iter().position(|s| *s == self.snap), true) {
            self.snap = SNAPS[i];
        }
        self.g.tooltip("t.snap", r, "How far things jump when moved (hold Alt: freely)");
        x += 68.0;
        let names = TURNS.map(|s| if s == 0.0 { "off".to_owned() } else { format!("{s}°") });
        let r = [x, y + 2.0, 62.0, 22.0];
        if let Some(i) = self.g.dropdown(gfx, "t.turn", r, &names, TURNS.iter().position(|s| *s == self.turn_snap), true) {
            self.turn_snap = TURNS[i];
        }
        self.g.tooltip("t.turn", r, "How far things jump when turned");
        x += 74.0;
        for (id, icon, tip) in [("t.dup", Icon::Dup, "Duplicate (Ctrl+D)"), ("t.folder", Icon::Folder, "Put in a folder (Ctrl+G)"), ("t.del", Icon::Trash, "Delete (Del)")] {
            let r = [x, y, 32.0, h];
            if self.g.button(gfx, id, r, Some(icon), "", Btn::Normal, None, false) {
                match id {
                    "t.dup" => self.duplicate(),
                    "t.folder" => self.group(),
                    _ => self.delete(),
                }
            }
            self.g.tooltip(id, r, tip);
            x += 36.0;
        }
        x += 6.0;
        let mut v = self.playing;
        x += self.g.toggle(gfx, x, cy, "Movement", &mut v).1 + 12.0;
        self.playing = v;
        x += self.g.text_mid(gfx, x, cy, FONT, "BPM", DIM, false) + 6.0;
        self.g.number(gfx, "t.bpm", [x, y + 2.0, 46.0, 22.0], &mut self.bpm, 5.0, 0, 20.0, 400.0);
        // The test song.
        let w = self.g.button_w(Some(Icon::Play), "Test", None);
        let bx = TOOLS[0] + TOOLS[2] - 8.0 - w;
        let songs = std::mem::take(&mut self.songs);
        let r = [bx - 176.0, y + 2.0, 170.0, 22.0];
        if let Some(i) = self.g.dropdown(gfx, "t.song", r, &songs, Some(self.test_song), !songs.is_empty()) {
            self.test_song = i;
        }
        self.songs = songs;
        self.g.tooltip("t.song", r, "The song to try the stage with");
        if self.g.button(gfx, "t.test", [bx, y, w, h], Some(Icon::Play), "Test", Btn::Primary, None, false) {
            return self.test();
        }
        None
    }

    fn status_bar(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, STATUS, blur);
        let cy = STATUS[1] + STATUS[3] / 2.0;
        let mut x = STATUS[0] + 12.0;
        let n = self.doc.objects.len().to_string();
        let lamps = self.doc.objects.iter().filter(|o| o.what == What::Light).count().to_string();
        for (label, v) in [("Objects ", n), ("Lights ", lamps)] {
            x += self.g.text_mid(gfx, x, cy, 11.0, label, DIM, false);
            x += self.g.text_mid(gfx, x, cy, 11.0, &v, TEXT, true) + 18.0;
        }
        self.g.text_mid(gfx, x, cy, 11.0, "WASD flies, right-drag looks, wheel goes closer", DIM, false);
        let broken = self.world.as_ref().and_then(|w| w.scene3d.as_ref()).and_then(|s| s.borrow().models.iter().find_map(|(f, m)| m.as_ref().err().map(|e| format!("{f}: {e}"))).or_else(|| s.borrow().figure_error()));
        let missing = self.doc.uncredited().len();
        let warn = rgba(0xffd36b, 1.0);
        let (msg, col, icon) = match (&self.status, broken) {
            (Some((m, _, true)), _) => (m.clone(), rgba(0xff9c9c, 1.0), Icon::Warn),
            (Some((m, _, false)), _) => (m.clone(), TEXT, Icon::Check),
            (None, Some(b)) => (b, warn, Icon::Warn),
            (None, None) if missing > 0 => (format!("{missing} file(s) need a credit"), warn, Icon::Warn),
            _ => ("No problems found".to_owned(), crate::glass::OK, Icon::Check),
        };
        let msg = self.g.fit(&msg, 11.0, false, 640.0);
        let rx = STATUS[0] + STATUS[2] - 12.0 - self.g.measure(&msg, 11.0, false);
        self.g.icon(gfx, icon, rx - 18.0, cy - 6.5, 13.0, col);
        self.g.text_mid(gfx, rx, cy, 11.0, &msg, col, false);
    }

    // ------------------------------------------------------------------
    // What's in the stage, and what can be added
    // ------------------------------------------------------------------

    /// Every object, with how deep in folders it is.
    fn tree(&self) -> Vec<(u32, usize)> {
        fn walk(d: &Stage3d, up: Option<u32>, deep: usize, out: &mut Vec<(u32, usize)>) {
            for o in d.objects.iter().filter(|o| o.parent.filter(|p| d.find(*p).is_some()) == up) {
                out.push((o.id, deep));
                if o.what == What::Folder && deep < 12 {
                    walk(d, Some(o.id), deep + 1, out);
                }
            }
        }
        let mut out = vec![];
        walk(&self.doc, None, 0, &mut out);
        out
    }

    fn contents(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, LEFT, blur);
        let top = self.g.heading(gfx, LEFT, Icon::Layers, "In the stage") + 4.0;
        let tree = self.tree();
        let area = [LEFT[0] + 6.0, top, LEFT[2] - 8.0, LEFT[1] + LEFT[3] - top - 6.0];
        let row = 22.0;
        let mut y = self.g.begin_scroll(gfx, "tree", area, (tree.len() + 3 + self.doc.cameras.len()) as f32 * row + 8.0);
        let mut pick = None;
        for i in 0..3 + self.doc.cameras.len() {
            let (s, icon, name) = if i < 3 { (Sel::Spot(i), Icon::Person, spot_name(i).to_owned()) } else { (Sel::Shot(i - 3), Icon::Camera, cam_name(&self.doc, i - 3)) };
            let r = [area[0], y, area[2] - 12.0, row - 1.0];
            let on = self.sel == s || (i >= 3 && self.sel == Sel::Look(i - 3));
            if self.row(gfx, r, 0, icon, &name, on, false) {
                pick = Some(s);
            }
            y += row;
        }
        gfx.rect(area[0] + 4.0, y + 3.0, area[2] - 20.0, 1.0, EDGE_DIM);
        y += 8.0;
        let mut flip: Option<(u32, bool)> = None;
        for (id, deep) in tree {
            if y > area[1] - row && y < area[1] + area[3] {
                let Some(o) = self.doc.find(id).cloned() else { continue };
                let icon = match o.what {
                    What::Model => Icon::Node,
                    What::Shape => Icon::Square,
                    What::Light => Icon::Star,
                    What::Picture => Icon::Image,
                    What::Smoke => Icon::Circle,
                    What::Folder => Icon::Folder,
                };
                let r = [area[0], y, area[2] - 12.0, row - 1.0];
                for (k, (icon, on, tip)) in [(Icon::Eye, o.hidden, "Show or hide"), (if o.locked { Icon::Lock } else { Icon::Unlock }, o.locked, "Lock: the view can't pick it")].into_iter().enumerate() {
                    let b = [r[0] + r[2] - 38.0 + k as f32 * 18.0, r[1] + 2.0, 17.0, 17.0];
                    if self.g.clicked(b) {
                        flip = Some((id, k == 0));
                    }
                    self.g.tooltip(&format!("tree.{id}.{k}"), b, tip);
                    let shown = if k == 0 { !on } else { on };
                    self.g.icon(gfx, icon, b[0] + 2.0, b[1] + 2.0, 12.0, if shown { WHITE } else { [1.0, 1.0, 1.0, 0.25] });
                }
                if self.row(gfx, [r[0], r[1], r[2] - 40.0, r[3]], deep, icon, &o.name, self.sel == Sel::Obj(id), o.hidden) {
                    pick = Some(Sel::Obj(id));
                }
            }
            y += row;
        }
        self.g.end_scroll(gfx);
        if let Some(s) = pick {
            self.sel = s;
            self.insp = 0;
            if self.g.input.double {
                self.focus();
            }
        }
        if let Some((id, eye)) = flip {
            self.edit(|d| {
                if let Some(o) = d.find_mut(id) {
                    if eye {
                        o.hidden = !o.hidden;
                    } else {
                        o.locked = !o.locked;
                    }
                }
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, gfx: &mut Gfx, r: [f32; 4], deep: usize, icon: Icon, name: &str, on: bool, faint: bool) -> bool {
        if on {
            self.g.surface(gfx, Surf::ItemOn, r, 5.0);
        } else if self.g.hot(r) {
            self.g.surface(gfx, Surf::Hover, r, 5.0);
        }
        let x = r[0] + 6.0 + deep as f32 * 12.0;
        let cy = r[1] + r[3] / 2.0;
        let c = if faint { [1.0, 1.0, 1.0, 0.4] } else { TEXT };
        self.g.icon(gfx, icon, x, cy - 6.0, 12.0, c);
        let s = self.g.fit(name, FONT, false, r[0] + r[2] - x - 20.0);
        self.g.text_mid(gfx, x + 18.0, cy, FONT, &s, c, false);
        self.g.clicked(r)
    }

    fn shelf(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, SHELF, blur);
        if let Some(i) = self.g.tabs(gfx, [SHELF[0] + 4.0, SHELF[1] + 4.0, SHELF[2] - 8.0, 26.0], &["Models", "Shapes", "Lights", "More"], self.shelf) {
            self.shelf = i;
        }
        let mut top = SHELF[1] + 36.0;
        if self.shelf == 0 {
            let r = [SHELF[0] + 8.0, top, SHELF[2] - 16.0, 24.0];
            if self.g.button(gfx, "shelf.in", r, Some(Icon::Plus), "Bring in a model…", Btn::Normal, None, false) {
                self.pick_model();
            }
            self.g.tooltip("shelf.in", r, "Blender's .glb, or .gltf, .obj or a picture. It's copied into the stage's folder");
            top += 30.0;
        }
        let items: Vec<(Icon, String)> = match self.shelf {
            0 => self.files.iter().map(|f| (if is_model(f) { Icon::Node } else { Icon::Image }, f.rsplit('/').next().unwrap_or(f).to_owned())).collect(),
            1 => SHAPES.iter().map(|s| (Icon::Square, s.to_string())).collect(),
            2 => ["Sun", "Point light", "Spot light"].iter().map(|s| (Icon::Star, s.to_string())).collect(),
            _ => vec![(Icon::Camera, "Camera".into()), (Icon::Circle, "Smoke".into()), (Icon::Folder, "Folder".into())],
        };
        let area = [SHELF[0] + 6.0, top, SHELF[2] - 8.0, SHELF[1] + SHELF[3] - top - 6.0];
        let mut y = self.g.begin_scroll(gfx, &format!("shelf{}", self.shelf), area, items.len() as f32 * 23.0);
        let mut add = None;
        for (i, (icon, name)) in items.iter().enumerate() {
            if y > area[1] - 23.0 && y < area[1] + area[3] && self.row(gfx, [area[0], y, area[2] - 12.0, 22.0], 0, *icon, name, false, false) {
                add = Some(i);
            }
            y += 23.0;
        }
        self.g.end_scroll(gfx);
        if items.is_empty() {
            self.g.paragraph(gfx, area[0] + 8.0, area[1] + 14.0, area[2] - 20.0, SMALL, "No models here yet. Bring one in, or drop a file on the window.", DIM);
        }
        if let Some(i) = add.filter(|_| !self.id.is_empty()) {
            match self.shelf {
                0 => self.add_file(&self.files[i].clone()),
                1 => self.add_shape(SHAPES[i]),
                2 => self.add_light([Lamp::Sun, Lamp::Point, Lamp::Spot][i]),
                _ if i == 0 => self.add_camera(),
                _ => self.add_other([What::Smoke, What::Folder][i - 1]),
            }
        }
    }

    // ------------------------------------------------------------------
    // The 3D view
    // ------------------------------------------------------------------

    fn center(&mut self, gfx: &mut Gfx, dt: f32) {
        let blur = self.blur();
        self.g.panel(gfx, CENTER, blur);
        let cy = CENTER[1] + BAR_H / 2.0;
        let mut x = CENTER[0] + 10.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "View", DIM, false) + 8.0;
        let names: Vec<String> = std::iter::once("Free".to_owned()).chain((0..self.doc.cameras.len()).map(|i| cam_name(&self.doc, i))).collect();
        let (r, w) = ([x, CENTER[1] + 5.0, 170.0, 20.0], 170.0);
        let pick = self.g.dropdown(gfx, "view.from", r, &names, Some(self.through.map_or(0, |i| i + 1)), true);
        self.g.tooltip("view.from", r, "Look around freely, or through one of the cameras");
        match pick {
            Some(0) => self.free(),
            Some(i) => {
                self.through = Some(i - 1);
                self.sel = Sel::Shot(i - 1);
            }
            None => {}
        }
        x += w + 14.0;
        if let (None, Sel::Shot(i) | Sel::Look(i)) = (self.through, self.sel) {
            let label = format!("Move {} here", cam_name(&self.doc, i));
            let r = [x, CENTER[1] + 4.0, self.g.button_w(Some(Icon::Camera), &label, None), 22.0];
            if self.g.button(gfx, "view.set", r, Some(Icon::Camera), &label, Btn::Normal, None, false) {
                self.shot_from_view(i);
            }
            self.g.tooltip("view.set", r, "Put this camera where you're looking from now");
        }
        gfx.rect(CENTER[0] + 1.0, CENTER[1] + BAR_H, CENTER[2] - 2.0, 1.0, EDGE_DIM);

        let vp = viewport();
        self.fly(vp, dt);
        let eye = self.view_eye();
        let k = gfx.canvas_scale().clamp(0.5, 3.0);
        let (pw, ph) = ((vp[2] * k) as u32, (vp[3] * k) as u32);
        let tex = self.world.as_ref().and_then(|w| w.scene3d.as_ref().map(|s| s.borrow_mut().render(gfx, Some(w), &eye, pw, ph, self.grid && self.through.is_none(), false)));
        // What the selected camera sees.
        let seen = match (self.through, self.sel) {
            (None, Sel::Shot(i) | Sel::Look(i)) => {
                let r = [vp[0] + vp[2] - 268.0, vp[1] + vp[3] - 156.0, 256.0, 144.0];
                let (e, w, h) = (super::scene::Eye::of(self.doc.cameras.get(i)), (r[2] * k) as u32, (r[3] * k) as u32);
                self.world.as_ref().and_then(|wd| wd.scene3d.as_ref().map(|s| s.borrow_mut().render(gfx, Some(wd), &e, w, h, false, true))).map(|t| (t, r, w as f32, h as f32, i))
            }
            _ => None,
        };
        self.g.push_clip(gfx, vp);
        if let Some(t) = tex {
            gfx.image(t, [0.0, 0.0, pw as f32, ph as f32], vp[0], vp[1], vp[2], vp[3], WHITE);
        }
        let m = eye.view(vp[2] / vp[3]);
        let lens = Lens { inv: m.inverse(), m, eye: eye.pos };
        self.overlays(gfx, &lens);
        if let Some((t, r, w, h, i)) = seen {
            self.g.glow(gfx, r, 8.0, [0.0, 0.0, 0.0, 0.5]);
            gfx.rect(r[0] - 2.0, r[1] - 2.0, r[2] + 4.0, r[3] + 4.0, ACCENT);
            gfx.image(t, [0.0, 0.0, w, h], r[0], r[1], r[2], r[3], WHITE);
            let name = cam_name(&self.doc, i);
            gfx.rect(r[0], r[1], self.g.measure(&name, SMALL, true) + 14.0, 18.0, [0.0, 0.0, 0.0, 0.6]);
            self.g.text_mid(gfx, r[0] + 7.0, r[1] + 9.0, SMALL, &name, TEXT, true);
        }
        if let Some(i) = self.through {
            // The song shows 16:9 of it.
            let h = vp[2] * 9.0 / 16.0;
            let y = vp[1] + (vp[3] - h) / 2.0;
            for r in [[vp[0], vp[1], vp[2], y - vp[1]], [vp[0], y + h, vp[2], vp[1] + vp[3] - y - h]] {
                gfx.rect(r[0], r[1], r[2], r[3], [0.0, 0.0, 0.0, 0.55]);
            }
            self.g.text_mid(gfx, vp[0] + 12.0, vp[1] + 16.0, FONT, &cam_name(&self.doc, i), TEXT, true);
        }
        if self.id.is_empty() {
            self.g.text_center(gfx, vp, 14.0, "Open a 3D stage, or make a new one, from the File menu.", TEXT, false);
        }
        self.g.pop_clip(gfx);
    }

    fn fly(&mut self, vp: [f32; 4], dt: f32) {
        let m = self.g.input.mouse;
        if self.g.hot(vp) && matches!(self.drag, Drag::None) {
            if self.g.input.pressed[2] || self.g.input.pressed[1] {
                self.free();
                // (Button 1 is the right one, 2 the middle.)
                self.drag = if self.g.input.pressed[1] { Drag::Fly { last: m } } else { Drag::Slide { last: m } };
            }
        }
        let wheel = self.g.wheel_over(vp);
        if wheel != 0.0 {
            if matches!(self.drag, Drag::Fly { .. }) {
                self.speed = (self.speed * 1.2f32.powf(wheel)).clamp(0.5, 60.0);
            } else {
                self.free();
                self.eye = add(self.eye, mul(self.ahead(), wheel * 0.9));
            }
        }
        // The letters fly at any time, unless they're being typed or used with Ctrl.
        if self.g.is_live() && !self.g.typing() && !self.g.overlay_open() && !self.g.input.ctrl {
            let held = |k| self.g.input.held.contains(&k) as i32 as f32;
            let [on, side, up] = [(KeyCode::KeyW, KeyCode::KeyS), (KeyCode::KeyD, KeyCode::KeyA), (KeyCode::KeyE, KeyCode::KeyQ)].map(|(a, b)| held(a) - held(b));
            if on != 0.0 || side != 0.0 || up != 0.0 {
                self.free();
                let ahead = self.ahead();
                let v = add(add(mul(ahead, on), mul(norm(cross(ahead, [0.0, 1.0, 0.0])), side)), [0.0, up, 0.0]);
                let fast = if self.g.input.shift { 3.0 } else { 1.0 };
                if len(v) > 0.001 {
                    self.eye = add(self.eye, mul(norm(v), self.speed * fast * dt));
                }
            }
        }
        let ahead = self.ahead();
        let right = norm(cross(ahead, [0.0, 1.0, 0.0]));
        match self.drag {
            Drag::Fly { last } => {
                self.yaw -= (m.0 - last.0) * 0.005;
                self.pitch = (self.pitch - (m.1 - last.1) * 0.005).clamp(-1.54, 1.54);
                self.drag = if self.g.input.down[1] { Drag::Fly { last: m } } else { Drag::None };
            }
            Drag::Slide { last } => {
                let up = cross(right, ahead);
                self.eye = add(self.eye, add(mul(right, -(m.0 - last.0) * 0.02), mul(up, (m.1 - last.1) * 0.02)));
                self.drag = if self.g.input.down[2] { Drag::Slide { last: m } } else { Drag::None };
            }
            _ => {}
        }
    }

    /// The selected thing's handles: each with its lines on the screen.
    fn handles(&self, l: &Lens) -> Vec<(usize, Vec<[[f32; 2]; 2]>)> {
        let Some(at) = self.pos_of(self.sel) else { return vec![] };
        let reach = (len(sub(at, l.eye)) * 0.16).max(0.05);
        let axes = self.axes();
        let spot = matches!(self.sel, Sel::Spot(_));
        let point = matches!(self.sel, Sel::Shot(_) | Sel::Look(_));
        match self.tool {
            Tool::Select => vec![],
            Tool::Turn if matches!(self.sel, Sel::Look(_)) => vec![],
            Tool::Turn => (0..3)
                .filter(|k| (!spot || *k == 1) && (!point || *k < 2))
                .map(|k| {
                    let (u, v) = (axes[(k + 1) % 3], axes[(k + 2) % 3]);
                    // The rings needn't be square to each other: make this one round.
                    let u = norm(sub(u, mul(axes[k], dot(u, axes[k]))));
                    let v = if len(u) > 0.5 { cross(axes[k], u) } else { v };
                    let p = |i: usize| {
                        let (s, c) = (i as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
                        add(at, mul(add(mul(u, c), mul(v, s)), reach))
                    };
                    (k, (0..48).filter_map(|i| l.line(p(i), p(i + 1))).collect())
                })
                .collect(),
            Tool::Scale if point => vec![],
            Tool::Scale if spot => vec![(1, l.line(at, add(at, [0.0, reach, 0.0])).into_iter().collect())],
            _ => {
                let mut v: Vec<_> = (0..3).map(|k| (k, l.line(at, add(at, mul(axes[k], reach))).into_iter().collect::<Vec<_>>())).collect();
                if let Some(c) = l.screen(at) {
                    v.push((3, vec![[[c[0] - 4.0, c[1]], [c[0] + 4.0, c[1]]]]));
                }
                v
            }
        }
    }

    fn overlays(&mut self, gfx: &mut Gfx, l: &Lens) {
        let white = self.g.white();
        let vp = viewport();
        let mouse = self.g.input.mouse;
        let mut marks: Vec<(Sel, [f32; 2], Icon, [f32; 4])> = vec![];
        if self.marks && self.through.is_none() {
            for o in &self.doc.objects {
                let sel = self.sel == Sel::Obj(o.id);
                if o.what != What::Light && !(sel && o.what == What::Folder) {
                    continue;
                }
                let Some(at) = self.pos_of(Sel::Obj(o.id)) else { continue };
                if let Some(p) = l.screen(at) {
                    marks.push((Sel::Obj(o.id), p, if o.what == What::Light { Icon::Star } else { Icon::Folder }, hex_color(&o.color).unwrap_or(WHITE)));
                }
                if let (true, Some(d)) = (sel, &o.light) {
                    // Which way it shines, and how far.
                    let m = self.parent_matrix(o.id).mul(&Mat4::trs(o.pos, euler(o.rot), [1.0; 3]));
                    let c = [1.0, 0.9, 0.5, 0.8];
                    let reach = if d.kind == Lamp::Sun { 2.5 } else { d.range };
                    if d.kind == Lamp::Point {
                        for k in 0..3 {
                            for i in 0..36 {
                                let p = |i: usize| {
                                    let (s, c) = (i as f32 / 36.0 * std::f32::consts::TAU).sin_cos();
                                    let mut v = [0.0; 3];
                                    (v[k], v[(k + 1) % 3]) = (s * reach, c * reach);
                                    add(m.pos(), v)
                                };
                                if let Some(s) = l.line(p(i), p(i + 1)) {
                                    line(gfx, white, s[0], s[1], 1.0, [1.0, 0.9, 0.5, 0.35]);
                                }
                            }
                        }
                    } else {
                        let r = if d.kind == Lamp::Spot { reach * (d.angle / 2.0).clamp(1.0, 85.0).to_radians().tan() } else { 0.0 };
                        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                            if let Some(s) = l.line(m.pos(), m.point([dx * r, dy * r, -reach])) {
                                line(gfx, white, s[0], s[1], 1.5, c);
                            }
                        }
                    }
                }
            }
            for i in 0..self.doc.cameras.len() {
                let c = self.doc.cameras.get(i).clone();
                let on = self.sel == Sel::Shot(i) || self.sel == Sel::Look(i);
                let col = if on { ACCENT } else { [1.0, 1.0, 1.0, 0.55] };
                if let Some(p) = l.screen(c.pos) {
                    marks.push((Sel::Shot(i), p, Icon::Camera, col));
                }
                // What it takes in.
                let d = norm(sub(c.look, c.pos));
                let side = norm(cross(d, [0.0, 1.0, 0.0]));
                let (up, t, far) = (cross(side, d), (c.fov.to_radians() / 2.0).tan(), if on { 2.0 } else { 0.8 });
                let corner = |x: f32, y: f32| add(c.pos, mul(add(d, add(mul(side, x * t * 16.0 / 9.0), mul(up, y * t))), far));
                let q = [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
                for k in 0..4 {
                    for s in [l.line(c.pos, q[k]), l.line(q[k], q[(k + 1) % 4])].into_iter().flatten() {
                        line(gfx, white, s[0], s[1], 1.2, col);
                    }
                }
                if on {
                    if let Some(p) = l.screen(c.look) {
                        marks.push((Sel::Look(i), p, Icon::Eye, col));
                    }
                    if let Some(s) = l.line(c.pos, c.look) {
                        line(gfx, white, s[0], s[1], 1.0, col);
                    }
                }
            }
        }
        // Its box.
        if let Sel::Obj(id) = self.sel {
            if let Some(b) = self.box_of(id).filter(|_| self.doc.find(id).is_some_and(|o| !matches!(o.what, What::Light | What::Folder))) {
                for i in 0..8usize {
                    for k in [1, 2, 4] {
                        if i & k == 0 {
                            if let Some(s) = l.line(b[i], b[i | k]) {
                                line(gfx, white, s[0], s[1], 1.2, [0.31, 0.7, 1.0, 0.8]);
                            }
                        }
                    }
                }
            }
        }
        let mut over = None;
        for (s, p, icon, c) in &marks {
            let r = [p[0] - 10.0, p[1] - 10.0, 20.0, 20.0];
            if inside(r, mouse) {
                over = Some(*s);
            }
            self.g.disc(gfx, p[0], p[1], 10.0, if self.sel == *s { rgba(0x1b4f8a, 0.95) } else { rgba(0x141a28, 0.75) });
            self.g.icon(gfx, *icon, p[0] - 6.5, p[1] - 6.5, 13.0, *c);
        }
        // Its handles, over everything.
        let grabbed = if let Drag::Handle { axis, .. } = self.drag { Some(axis) } else { None };
        let handles = self.handles(l);
        let near = handles
            .iter()
            .flat_map(|(k, ls)| ls.iter().map(move |s| (*k, near_line(mouse, s[0], s[1]) - if *k == 3 { 5.0 } else { 0.0 })))
            .filter(|h| h.1 < 7.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|h| h.0);
        for (k, ls) in &handles {
            let hot = grabbed == Some(*k) || (grabbed.is_none() && near == Some(*k));
            let c = if hot { WHITE } else { AXES[*k] };
            if *k == 3 {
                for s in ls {
                    let m = [(s[0][0] + s[1][0]) / 2.0, s[0][1]];
                    self.g.disc(gfx, m[0], m[1], if hot { 7.0 } else { 6.0 }, c);
                }
                continue;
            }
            for s in ls {
                line(gfx, white, s[0], s[1], if hot { 4.0 } else { 3.0 }, c);
            }
            if self.tool != Tool::Turn {
                if let Some(s) = ls.first() {
                    self.g.disc(gfx, s[1][0], s[1][1], 5.0, c);
                }
            }
        }
        // The mouse.
        let (o, d) = l.ray(mouse);
        if matches!(self.drag, Drag::Handle { .. }) {
            if self.g.input.down[0] {
                self.drag_handle(o, d);
            } else {
                self.drop_handle();
            }
        } else if self.g.clicked(vp) && matches!(self.drag, Drag::None) {
            match (near, over) {
                (Some(k), _) => self.grab(k, o, d),
                (_, Some(s)) => self.sel = s,
                _ => self.sel = self.pick(o, d),
            }
            if near.is_none() && self.sel != Sel::None {
                self.insp = 0;
            }
        }
    }

    // ------------------------------------------------------------------
    // The inspector
    // ------------------------------------------------------------------

    fn inspector(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, RIGHT, blur);
        if let Some(i) = self.g.tabs(gfx, [RIGHT[0] + 4.0, RIGHT[1] + 4.0, RIGHT[2] - 8.0, 26.0], &["Selected", "World", "Cameras", "Credits"], self.insp) {
            self.insp = i;
        }
        let area = [RIGHT[0] + 12.0, RIGHT[1] + 36.0, RIGHT[2] - 16.0, RIGHT[3] - 44.0];
        let y = self.g.begin_scroll(gfx, &format!("insp{}", self.insp), area, self.insp_h[self.insp]);
        let mut r = Rows { x: area[0], y: y + 2.0, w: area[2] - 14.0, hit: None };
        let mut d = self.doc.clone();
        if !self.id.is_empty() {
            match self.insp {
                0 => self.selected(gfx, &mut r, &mut d),
                1 => self.world_tab(gfx, &mut r, &mut d),
                2 => self.cameras_tab(gfx, &mut r, &mut d),
                _ => self.credits_tab(gfx, &mut r, &mut d),
            }
        }
        self.insp_h[self.insp] = r.y - y + 8.0;
        self.g.end_scroll(gfx);
        if let Some(k) = r.hit {
            self.commit(&k, d);
        }
    }

    fn selected(&mut self, gfx: &mut Gfx, r: &mut Rows, d: &mut Stage3d) {
        match self.sel {
            Sel::None => self.note(gfx, r, "Click something in the view or the list to change it. Add things from the shelf at the bottom left."),
            Sel::Shot(i) | Sel::Look(i) => {
                let name = cam_name(d, i);
                self.g.text_mid(gfx, r.x, r.y + 12.0, 14.0, &name, TEXT, true);
                r.y += 28.0;
                self.camera(gfx, r, d, i);
                self.note(gfx, r, if i < 3 { "Songs go to this camera when they turn to that character. It isn't tied to where the character stands." } else { "Used when a chart's camera event or a script's cam.focus names it." });
            }
            Sel::Spot(i) => {
                let s = d.spots.get_mut(i);
                self.g.text_mid(gfx, r.x, r.y + 12.0, 14.0, &format!("{} spot", spot_name(i)), TEXT, true);
                r.y += 28.0;
                self.v3(gfx, r, "spot.pos", "Position", &mut s.pos, 0.1);
                self.amount(gfx, r, "spot.turn", "Faces", &mut s.turn, -180.0, 180.0, "Which way it faces, in degrees (0: at the front)");
                self.amount(gfx, r, "spot.scale", "Size", &mut s.scale, 0.1, 3.0, "");
                let mut names = vec!["The song's 2D character".to_owned()];
                names.extend(self.figures.iter().map(|f| format!("3D: {f}")));
                let cur = if s.model.is_empty() { Some(0) } else { self.figures.iter().position(|f| *f == s.model).map(|k| k + 1) };
                if let Some(k) = self.choose(gfx, r, "spot.model", "Shows", &names, cur) {
                    s.model = if k == 0 { String::new() } else { self.figures[k - 1].clone() };
                }
                self.part(gfx, r, "How it looks");
                self.amount(gfx, r, "spot.lit", "Light", &mut s.lit, 0.0, 1.0, "How much the stage's lights change its colours");
                self.switch(gfx, r, "spot.shadow", "Casts a shadow", &mut s.shadow);
                self.part(gfx, r, "Shown here in the editor");
                let chars = std::mem::take(&mut self.chars);
                let cur = chars.iter().position(|c| *c == self.cast[i]);
                let b = [r.x, r.y, r.w, 22.0];
                if let Some(k) = self.g.dropdown(gfx, "spot.cast", b, &chars, cur, true) {
                    self.recast(i, &chars[k]);
                }
                self.chars = chars;
                r.y += 26.0;
            }
            Sel::Obj(id) => self.object(gfx, r, d, id),
        }
    }

    fn object(&mut self, gfx: &mut Gfx, r: &mut Rows, d: &mut Stage3d, id: u32) {
        let folders: Vec<(Option<u32>, String)> =
            std::iter::once((None, "(none)".to_owned())).chain(d.objects.iter().filter(|o| o.what == What::Folder && o.id != id).map(|o| (Some(o.id), o.name.clone()))).collect();
        let Some(o) = d.find_mut(id) else { return };
        self.words(gfx, r, "o.name", "Name", &mut o.name, "Name");
        let names: Vec<String> = folders.iter().map(|f| f.1.clone()).collect();
        if folders.len() > 1 {
            self.label(gfx, r, "Folder");
            let b = [r.x + LABEL, r.y + 1.0, r.w - LABEL, 22.0];
            if let Some(k) = self.g.dropdown(gfx, "o.parent", b, &names, folders.iter().position(|f| f.0 == o.parent), true) {
                self.set_parent(id, folders[k].0);
                return;
            }
            r.y += 26.0;
        }
        self.v3(gfx, r, "o.pos", "Position", &mut o.pos, 0.1);
        self.v3(gfx, r, "o.rot", "Turn", &mut o.rot, 5.0);
        if o.what != What::Light {
            self.v3(gfx, r, "o.scale", "Size", &mut o.scale, 0.1);
        }
        match o.what {
            What::Folder => {}
            What::Light => {
                self.part(gfx, r, "Light");
                let l = o.light.get_or_insert_with(Default::default);
                let kinds = [Lamp::Sun, Lamp::Point, Lamp::Spot];
                if let Some(k) = self.choose(gfx, r, "o.lamp", "Kind", &["Sun".into(), "Point".into(), "Spot".into()], kinds.iter().position(|k| *k == l.kind)) {
                    l.kind = kinds[k];
                }
                self.amount(gfx, r, "o.power", "Brightness", &mut l.power, 0.0, 8.0, "");
                if l.kind != Lamp::Sun {
                    self.amount(gfx, r, "o.range", "Reach", &mut l.range, 0.5, 50.0, "How far its light goes");
                }
                if l.kind == Lamp::Spot {
                    self.amount(gfx, r, "o.angle", "Width", &mut l.angle, 2.0, 160.0, "How wide the cone is, in degrees");
                }
                self.amount(gfx, r, "o.beat", "On the beat", &mut l.beat, 0.0, 4.0, "How much brighter it flashes on each beat");
                self.switch(gfx, r, "o.sunshadow", "Casts shadows", &mut l.shadows);
                self.color(gfx, r, "o.color", "Colour", &mut o.color, true);
            }
            _ => {
                self.part(gfx, r, "Look");
                let files = self.files.clone();
                match o.what {
                    What::Model => {
                        let all: Vec<String> = files.into_iter().filter(|f| is_model(f)).collect();
                        if let Some(k) = self.choose(gfx, r, "o.file", "Model", &all, all.iter().position(|f| *f == o.file)) {
                            o.file = all[k].clone();
                            o.anim.clear();
                        }
                    }
                    What::Picture => {
                        let all: Vec<String> = files.into_iter().filter(|f| !is_model(f)).collect();
                        if let Some(k) = self.choose(gfx, r, "o.file", "Picture", &all, all.iter().position(|f| *f == o.file)) {
                            o.file = all[k].clone();
                        }
                        self.switch(gfx, r, "o.faces", "Always faces the camera", &mut o.face_camera);
                    }
                    What::Shape => {
                        if let Some(k) = self.choose(gfx, r, "o.file", "Shape", &SHAPES.map(String::from), SHAPES.iter().position(|s| *s == o.file)) {
                            o.file = SHAPES[k].into();
                        }
                        let mut all = vec!["(none)".to_owned()];
                        all.extend(files.into_iter().filter(|f| !is_model(f)));
                        if all.len() > 1 {
                            let cur = if o.skin.is_empty() { Some(0) } else { all.iter().position(|f| *f == o.skin) };
                            if let Some(k) = self.choose(gfx, r, "o.skin", "Picture", &all, cur) {
                                o.skin = if k == 0 { String::new() } else { all[k].clone() };
                            }
                        }
                        if !o.skin.is_empty() {
                            self.amount(gfx, r, "o.tile", "Repeats", &mut o.tile, 1.0, 40.0, "How many times the picture repeats");
                        }
                    }
                    _ => {}
                }
                self.color(gfx, r, "o.color", "Colour", &mut o.color, true);
                if o.what != What::Smoke {
                    self.amount(gfx, r, "o.glow", "Glow", &mut o.glow, 0.0, 3.0, "Shines by itself, even in the dark");
                }
                self.amount(gfx, r, "o.alpha", "See-through", &mut o.alpha, 0.0, 1.0, "1: solid, 0: invisible");
                o.alpha = o.alpha.min(1.0);
                if o.what == What::Smoke {
                    self.amount(gfx, r, "o.speed", "Speed", &mut o.anim_speed, 0.0, 4.0, "");
                } else {
                    self.switch(gfx, r, "o.shadow", "Casts a shadow", &mut o.shadow);
                }
                if o.what == What::Model {
                    let anims: Vec<String> = self
                        .world
                        .as_ref()
                        .and_then(|w| w.scene3d.as_ref())
                        .and_then(|s| s.borrow().models.get(&o.file).and_then(|m| m.as_ref().ok()).map(|m| m.model.anims.iter().map(|a| a.name.clone()).collect()))
                        .unwrap_or_default();
                    if !anims.is_empty() {
                        self.part(gfx, r, "Animation");
                        let all: Vec<String> = std::iter::once("(none)".to_owned()).chain(anims).collect();
                        let cur = if o.anim.is_empty() { Some(0) } else { all.iter().position(|a| *a == o.anim) };
                        if let Some(k) = self.choose(gfx, r, "o.anim", "Plays", &all, cur) {
                            o.anim = if k == 0 { String::new() } else { all[k].clone() };
                        }
                        self.amount(gfx, r, "o.speed", "Speed", &mut o.anim_speed, 0.0, 4.0, "");
                    }
                }
            }
        }
        if o.what == What::Smoke {
            return;
        }
        self.part(gfx, r, "Movement");
        let m = &mut o.motion;
        if let Some(k) = self.choose(gfx, r, "m.kind", "Moves", &MOVES.map(|m| m.1.to_owned()), MOVES.iter().position(|k| k.0 == m.kind)) {
            m.kind = MOVES[k].0;
            (m.speed, m.size) = match m.kind {
                Move3::Spin => (45.0, 1.0),
                Move3::Circle => (12.0, 10.0),
                Move3::Hop => (1.0, 0.15),
                Move3::Float => (0.4, 0.3),
                Move3::Drift => (1.0, 40.0),
                Move3::Still => (1.0, 1.0),
            };
        }
        match m.kind {
            Move3::Still => {}
            Move3::Spin => self.amount(gfx, r, "m.speed", "Speed", &mut m.speed, -360.0, 360.0, "Degrees a second"),
            Move3::Circle => {
                self.amount(gfx, r, "m.speed", "Speed", &mut m.speed, -90.0, 90.0, "Degrees a second");
                self.amount(gfx, r, "m.size", "Radius", &mut m.size, 0.0, 60.0, "How far from the middle it drives");
            }
            Move3::Hop => {
                self.amount(gfx, r, "m.size", "Height", &mut m.size, 0.0, 2.0, "");
                self.amount(gfx, r, "m.every", "Every", &mut m.every, 1.0, 8.0, "Beats between hops");
            }
            Move3::Float => {
                self.amount(gfx, r, "m.speed", "Speed", &mut m.speed, 0.0, 4.0, "Times a second");
                self.amount(gfx, r, "m.size", "Height", &mut m.size, 0.0, 5.0, "");
            }
            Move3::Drift => {
                self.amount(gfx, r, "m.speed", "Speed", &mut m.speed, -20.0, 20.0, "Units a second");
                self.amount(gfx, r, "m.size", "How far", &mut m.size, 1.0, 200.0, "It starts over after this far");
            }
        }
        if !matches!(m.kind, Move3::Still | Move3::Hop) {
            self.amount(gfx, r, "m.start", "Starts at", &mut m.start, 0.0, 1.0, "Where in its movement it starts");
        }
    }

    fn world_tab(&mut self, gfx: &mut Gfx, r: &mut Rows, d: &mut Stage3d) {
        self.words(gfx, r, "w.name", "Name", &mut d.name, "The stage's name");
        let mut songs = d.songs.join(", ");
        self.words(gfx, r, "w.songs", "Songs", &mut songs, "none");
        if r.hit.as_deref() == Some("w.songs") {
            d.songs = songs.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
        }
        self.note(gfx, r, "Songs that play here instead of on their own stage, by folder name, with commas between. For one difficulty only: song/hard.");
        let w = &mut d.world;
        self.part(gfx, r, "World light");
        const LEVELS: [(&str, f32); 5] = [("Lights only", 0.0), ("Dark", 0.12), ("Dim", 0.3), ("Day", 0.55), ("Bright", 1.0)];
        let at = LEVELS.iter().position(|l| (l.1 - w.ambient).abs() < 0.005);
        let names: Vec<String> = LEVELS.iter().map(|l| l.0).chain(at.is_none().then_some("Custom")).map(str::to_owned).collect();
        if let Some(k) = self.choose(gfx, r, "w.level", "Level", &names, Some(at.unwrap_or(LEVELS.len()))).filter(|k| *k < LEVELS.len()) {
            w.ambient = LEVELS[k].1;
            // Characters that keep some of their own brightness would stand
            // out in the dark.
            if k == 0 {
                for s in [&mut d.spots.player, &mut d.spots.opponent, &mut d.spots.spectator] {
                    s.lit = 1.0;
                }
            }
        }
        self.amount(gfx, r, "w.amb", "Brightness", &mut w.ambient, 0.0, 2.0, "Light that's everywhere. At 0, only the stage's own lights shine");
        self.color(gfx, r, "w.ambtop", "From above", &mut w.ambient_top, false);
        self.color(gfx, r, "w.amblow", "From below", &mut w.ambient_bottom, false);
        self.part(gfx, r, "Sky");
        self.color(gfx, r, "w.top", "Top", &mut w.sky_top, false);
        self.color(gfx, r, "w.mid", "Skyline", &mut w.sky_middle, false);
        self.color(gfx, r, "w.low", "Below", &mut w.sky_bottom, false);
        self.part(gfx, r, "Fog");
        self.switch(gfx, r, "w.fog", "Fog", &mut w.fog);
        if w.fog {
            self.color(gfx, r, "w.fogc", "Colour", &mut w.fog_color, false);
            self.amount(gfx, r, "w.fog0", "Starts", &mut w.fog_start, 0.0, 100.0, "How far away it begins");
            self.amount(gfx, r, "w.fog1", "Full", &mut w.fog_end, 1.0, 300.0, "How far away it hides everything");
        }
        self.part(gfx, r, "Style");
        self.amount(gfx, r, "w.toon", "Cartoon", &mut w.toon, 0.0, 1.0, "0: smooth shading, 1: flat cartoon bands");
        self.amount(gfx, r, "w.bright", "Brightness", &mut w.brightness, 0.2, 2.0, "");
        self.amount(gfx, r, "w.shade", "Shadow area", &mut w.shadow_range, 4.0, 60.0, "How far from the characters shadows reach. Smaller is sharper");
        self.amount(gfx, r, "w.bop", "Camera bops", &mut d.bop, 0.0, 3.0, "How strongly the camera bumps on the beat");
    }

    fn camera(&mut self, gfx: &mut Gfx, r: &mut Rows, d: &mut Stage3d, i: usize) {
        if i >= 3 {
            let mut name = d.cameras.get(i).name.clone();
            let id = format!("c{i}.name");
            self.words(gfx, r, &id, "Name", &mut name, "Name");
            if r.hit.as_deref() == Some(&id) {
                let name = name.trim().to_owned();
                if name.is_empty() || name == "point" || d.cameras.0.iter().any(|c| c.name == name) {
                    r.hit = None;
                    self.flash("Another camera has that name", true);
                } else {
                    d.cameras.get_mut(i).name = name;
                }
            }
        }
        let c = d.cameras.get_mut(i);
        self.v3(gfx, r, &format!("c{i}.pos"), "Position", &mut c.pos, 0.1);
        self.v3(gfx, r, &format!("c{i}.look"), "Looks at", &mut c.look, 0.1);
        self.amount(gfx, r, &format!("c{i}.fov"), "Width", &mut c.fov, 10.0, 100.0, "How wide the view is, in degrees. Smaller is closer");
        c.fov = c.fov.clamp(5.0, 140.0);
        let w = (r.w - 6.0) / 2.0;
        let on = self.through == Some(i);
        if self.g.button(gfx, &format!("c{i}.see"), [r.x, r.y, w, 24.0], Some(Icon::Eye), "Look through", Btn::Normal, None, on) {
            if on {
                self.free();
            } else {
                self.through = Some(i);
            }
        }
        if self.g.button(gfx, &format!("c{i}.set"), [r.x + w + 6.0, r.y, w, 24.0], Some(Icon::Camera), "Set from view", Btn::Normal, None, false) {
            self.shot_from_view(i);
            *d = self.doc.clone();
        }
        r.y += 30.0;
    }

    fn cameras_tab(&mut self, gfx: &mut Gfx, r: &mut Rows, d: &mut Stage3d) {
        self.note(gfx, r, "Cameras stand wherever you put them, apart from the characters. Songs go to the first three when they turn to that character; charts and scripts can use the others by name.");
        if self.g.button(gfx, "cam.add", [r.x, r.y, r.w, 24.0], Some(Icon::Plus), "Add a camera", Btn::Normal, None, false) {
            self.add_camera();
            *d = self.doc.clone();
        }
        r.y += 28.0;
        for i in 0..d.cameras.len() {
            let name = cam_name(d, i);
            self.part(gfx, r, &name);
            self.camera(gfx, r, d, i);
        }
    }

    fn credits_tab(&mut self, gfx: &mut Gfx, r: &mut Rows, d: &mut Stage3d) {
        self.note(gfx, r, "Who made the models and pictures here. Saved with the stage, and as CREDITS.txt beside it.");
        let missing = d.uncredited();
        if !missing.is_empty() {
            self.part(gfx, r, "Still need a credit");
            for f in missing {
                self.g.icon(gfx, Icon::Warn, r.x, r.y + 5.0, 13.0, rgba(0xffd36b, 1.0));
                let s = self.g.fit(&f, FONT, false, r.w - 80.0);
                self.g.text_mid(gfx, r.x + 18.0, r.y + 12.0, FONT, &s, TEXT, false);
                if self.g.button(gfx, &format!("cr.add.{f}"), [r.x + r.w - 54.0, r.y + 1.0, 54.0, 22.0], None, "Add", Btn::Normal, None, false) {
                    let credit = Credit { title: f.rsplit('/').next().unwrap_or(&f).to_owned(), files: vec![f.clone()], ..Default::default() };
                    self.modal = Modal::Credit { file: f, credit };
                }
                r.y += 26.0;
            }
        }
        let mut gone = None;
        for i in 0..d.credits.len() {
            let c = &mut d.credits[i];
            self.part(gfx, r, if c.title.is_empty() { "Credit" } else { &c.title }.to_owned().as_str());
            self.words(gfx, r, &format!("cr{i}.title"), "Title", &mut c.title, "What it's called");
            self.words(gfx, r, &format!("cr{i}.author"), "Made by", &mut c.author, "Who made it");
            self.words(gfx, r, &format!("cr{i}.license"), "Licence", &mut c.license, "CC0, CC BY 4.0…");
            self.words(gfx, r, &format!("cr{i}.link"), "Link", &mut c.link, "Where it's from");
            let mut files = c.files.join(", ");
            self.words(gfx, r, &format!("cr{i}.files"), "Files", &mut files, "models/…");
            if r.hit.as_deref() == Some(&format!("cr{i}.files")) {
                c.files = files.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
            }
            if self.g.button(gfx, &format!("cr{i}.del"), [r.x + r.w - 84.0, r.y, 84.0, 22.0], Some(Icon::Trash), "Remove", Btn::Normal, None, false) {
                gone = Some(i);
            }
            r.y += 28.0;
        }
        if let Some(i) = gone {
            d.credits.remove(i);
            r.hit = Some("cr.del".into());
        }
    }

    // ------------------------------------------------------------------
    // Windows
    // ------------------------------------------------------------------

    fn draw_modal(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        match std::mem::replace(&mut self.modal, Modal::None) {
            Modal::None => {}
            Modal::Open { mut filter } => {
                let r = [410.0, 120.0, 460.0, 460.0];
                let close = self.g.modal(gfx, r, Icon::Folder, "Open a 3D stage", blur);
                if let Some(t) = self.g.field(gfx, "open.filter", [r[0] + 14.0, r[1] + 48.0, r[2] - 28.0, 28.0], &filter, "Search…", true) {
                    filter = t;
                }
                let list: Vec<String> = self.stages.iter().filter(|s| s.to_lowercase().contains(&filter.to_lowercase())).cloned().collect();
                let area = [r[0] + 14.0, r[1] + 88.0, r[2] - 20.0, r[3] - 140.0];
                let mut y = self.g.begin_scroll(gfx, "open.list", area, list.len() as f32 * 28.0);
                let mut pick = None;
                for id in &list {
                    if self.row(gfx, [area[0], y, area[2] - 14.0, 26.0], 0, Icon::Layers, id, *id == self.id, false) {
                        pick = Some(id.clone());
                    }
                    y += 28.0;
                }
                self.g.end_scroll(gfx);
                if list.is_empty() {
                    self.g.text_center(gfx, area, FONT, "No 3D stages here yet.", DIM, false);
                }
                let w = self.g.button_w(Some(Icon::Plus), "New 3D stage", None);
                let new = self.g.button(gfx, "open.new", [r[0] + 14.0, r[1] + r[3] - 40.0, w, 28.0], Some(Icon::Plus), "New 3D stage", Btn::Primary, None, false);
                if new {
                    self.modal = Modal::New { name: String::new() };
                } else if let Some(id) = pick {
                    if self.dirty {
                        self.flash("Save this stage first (Ctrl+S), or undo your changes", true);
                    } else {
                        self.open(&id);
                    }
                } else if !close {
                    self.modal = Modal::Open { filter };
                } else if self.id.is_empty() {
                    self.quit = true;
                }
            }
            Modal::New { mut name } => {
                let r = [440.0, 260.0, 400.0, 150.0];
                let close = self.g.modal(gfx, r, Icon::Plus, "New 3D stage", blur);
                if let Some(t) = self.g.field(gfx, "new.name", [r[0] + 14.0, r[1] + 52.0, r[2] - 28.0, 28.0], &name, "Its name", true) {
                    name = t;
                }
                let make = self.g.button(gfx, "new.ok", [r[0] + r[2] - 104.0, r[1] + r[3] - 42.0, 90.0, 28.0], None, "Make it", Btn::Primary, None, false);
                if make && self.dirty {
                    self.flash("Save this stage first (Ctrl+S)", true);
                } else if make && !name.trim().is_empty() {
                    self.new_stage(&name);
                } else if !close {
                    self.modal = Modal::New { name };
                }
            }
            Modal::Credit { file, mut credit } => {
                let r = [420.0, 210.0, 440.0, 272.0];
                let close = self.g.modal(gfx, r, Icon::Heart, "Who made this?", blur);
                let s = self.g.fit(&file, SMALL, false, r[2] - 28.0);
                self.g.text_mid(gfx, r[0] + 14.0, r[1] + 50.0, SMALL, &s, DIM, false);
                let mut rows = Rows { x: r[0] + 14.0, y: r[1] + 64.0, w: r[2] - 28.0, hit: None };
                self.words(gfx, &mut rows, "nc.title", "Title", &mut credit.title, "What it's called");
                self.words(gfx, &mut rows, "nc.author", "Made by", &mut credit.author, "Who made it (you, if you did)");
                self.words(gfx, &mut rows, "nc.license", "Licence", &mut credit.license, "CC0, CC BY 4.0…");
                self.words(gfx, &mut rows, "nc.link", "Link", &mut credit.link, "Where it's from");
                let ok = self.g.button(gfx, "nc.ok", [r[0] + r[2] - 104.0, r[1] + r[3] - 42.0, 90.0, 28.0], None, "Save", Btn::Primary, None, false);
                let later = self.g.button(gfx, "nc.later", [r[0] + r[2] - 200.0, r[1] + r[3] - 42.0, 90.0, 28.0], None, "Later", Btn::Normal, None, false);
                if ok && !credit.author.trim().is_empty() {
                    self.edit(|d| match d.credits.iter_mut().find(|c| c.title == credit.title && c.author == credit.author) {
                        Some(c) => c.files.extend(credit.files),
                        None => d.credits.push(credit),
                    });
                } else if !(close || later) {
                    if ok {
                        self.flash("Write who made it, or choose Later", true);
                    }
                    self.modal = Modal::Credit { file, credit };
                }
            }
            Modal::Keys => {
                let rows = [
                    ("Right-drag", "Look around"),
                    ("W A S D, Q E", "Fly around, down and up (Shift: faster)"),
                    ("Wheel", "Go closer or further"),
                    ("Middle-drag", "Slide the view"),
                    ("F", "Look at what's selected"),
                    ("1 2 3 4", "Select, move, scale, turn"),
                    ("Alt", "Move freely, without snapping"),
                    ("End", "Drop to the floor"),
                    ("Ctrl+D, Ctrl+G", "Duplicate, put in a folder"),
                    ("Click again", "Pick the thing inside a folder"),
                    ("G, P", "Floor grid, movement"),
                    ("Enter", "Test with the song"),
                ];
                let r = [430.0, 130.0, 420.0, 60.0 + rows.len() as f32 * 26.0];
                let close = self.g.modal(gfx, r, Icon::Gear, "Keyboard and mouse", blur);
                for (i, (k, what)) in rows.iter().enumerate() {
                    let y = r[1] + 58.0 + i as f32 * 26.0;
                    self.g.text_mid(gfx, r[0] + 16.0, y, FONT, k, TEXT, true);
                    self.g.text_mid(gfx, r[0] + 136.0, y, FONT, what, DIM, false);
                }
                if !close {
                    self.modal = Modal::Keys;
                }
            }
            Modal::Leave => {
                let r = [430.0, 270.0, 420.0, 140.0];
                let close = self.g.modal(gfx, r, Icon::Warn, "Leave without saving?", blur);
                self.g.text_mid(gfx, r[0] + 16.0, r[1] + 62.0, FONT, "This stage has changes that aren't saved.", TEXT, false);
                let y = r[1] + r[3] - 42.0;
                let save = self.g.button(gfx, "lv.save", [r[0] + r[2] - 144.0, y, 130.0, 28.0], None, "Save and leave", Btn::Primary, None, false);
                let drop = self.g.button(gfx, "lv.drop", [r[0] + r[2] - 254.0, y, 104.0, 28.0], None, "Don't save", Btn::Normal, None, false);
                if save {
                    self.save();
                    self.quit = !self.dirty;
                } else if drop {
                    self.quit = true;
                } else if !close {
                    self.modal = Modal::Leave;
                }
            }
        }
    }
}
