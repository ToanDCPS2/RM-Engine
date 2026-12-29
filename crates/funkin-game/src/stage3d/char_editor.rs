//! The 3D character editor: bring in a model with bones, and give it the
//! animations songs ask for, from clips made in Blender or from poses made
//! here by turning its bones. It edits `characters3d/<id>/character3d.json`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use winit::keyboard::KeyCode;

use super::character::{self, Act3, Bend, Character3d, Key3, Pose3, FILE, USUAL};
use super::editor::{beside, ray_plane, tidy, title, Outcome};
use super::format::{Credit, Stage3d};
use super::math::*;
use super::rows::*;
use super::scene::{Eye, Figure, Puppet, Scene};
use crate::assets::Assets;
use crate::gfx::Gfx;
use crate::glass::{inside, rgba, Btn, Glass, Icon, MenuItem, ACCENT, DIM, EDGE_DIM, FONT, SMALL, TEXT, WHITE};
use crate::rm_chart::Backdrop;

const MENU: [f32; 4] = [8.0, 8.0, 1264.0, 28.0];
const TOOLS: [f32; 4] = [8.0, 42.0, 1264.0, 36.0];
const ANIMS: [f32; 4] = [8.0, 84.0, 230.0, 270.0];
const BONES: [f32; 4] = [8.0, 360.0, 230.0, 324.0];
const RIGHT: [f32; 4] = [954.0, 84.0, 318.0, 600.0];
const STATUS: [f32; 4] = [8.0, 690.0, 1264.0, 22.0];
/// How near two moments are to be the same pose.
const SAME: f32 = 0.004;

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Turn,
    Move,
    Stretch,
}

enum Drag {
    None,
    Orbit { last: (f32, f32) },
    Slide { last: (f32, f32) },
    /// A bone's handle: which way, that way in the view, where it was taken
    /// hold of, and how the bone was.
    Handle { axis: usize, along: V3, from: V3, at: V3, was: Bend },
    Scrub,
    /// A pose moved along the timeline.
    Key { i: usize, moved: bool },
}

enum Modal {
    None,
    Open { filter: String },
    New { name: String },
    AddAnim { name: String },
    Credit { credit: Credit },
    Keys,
    Leave,
}

pub struct Char3dEditor {
    g: Glass,
    bg: Option<Backdrop>,
    root: PathBuf,
    id: String,
    dir: PathBuf,
    doc: Character3d,
    dirty: bool,
    saved_at: Option<Instant>,
    status: Option<(String, f32, bool)>,
    undo: Vec<Character3d>,
    redo: Vec<Character3d>,
    last_edit: Option<(String, Instant)>,
    scene: Scene,
    figure: Option<Result<Arc<Figure>, String>>,
    list: Vec<String>,
    act: usize,
    /// Where in the animation, in seconds.
    t: f32,
    playing: bool,
    bone: Option<String>,
    tool: Tool,
    skeleton: bool,
    grid: bool,
    bpm: f64,
    insp: usize,
    insp_h: [f32; 4],
    modal: Modal,
    drag: Drag,
    target: V3,
    yaw: f32,
    pitch: f32,
    dist: f32,
    copied: Option<Key3>,
    look_t: f32,
    tex_mark: usize,
    pending: Option<String>,
    quit: bool,
    music: crate::glass::EditorMusic,
}

impl RowKit for Char3dEditor {
    fn g(&mut self) -> &mut Glass {
        &mut self.g
    }
}

/// The pose at a moment, with every bone the poses around it name.
fn sample(a: &Act3, t: f32) -> Key3 {
    let mut out = Key3 { at: t, ..Default::default() };
    let n = a.keys.partition_point(|k| k.at <= t);
    let (Some(x), Some(y)) = (a.keys.get(n.saturating_sub(1)), a.keys.get(n).or(a.keys.last())) else { return out };
    let k = if y.at > x.at { ((t - x.at) / (y.at - x.at)).clamp(0.0, 1.0) } else { 0.0 };
    let k = if a.smooth { k * k * (3.0 - 2.0 * k) } else { k };
    for name in x.bones.keys().chain(y.bones.keys()) {
        let (p, q) = (x.bones.get(name).copied().unwrap_or_default(), y.bones.get(name).copied().unwrap_or_default());
        out.bones.insert(name.clone(), Bend { turn: tidy(lerp(p.turn, q.turn, k)), shift: tidy(lerp(p.shift, q.shift, k)), size: tidy(lerp(p.size, q.size, k)) });
    }
    for name in x.faces.keys().chain(y.faces.keys()) {
        let (p, q) = (x.faces.get(name).copied().unwrap_or(0.0), y.faces.get(name).copied().unwrap_or(0.0));
        out.faces.insert(name.clone(), p + (q - p) * k);
    }
    out
}

/// The bone on the other side, by its name (`Left arm`, `arm.L`, `arm_r`).
fn other_side(name: &str) -> String {
    for (a, b) in [("Left", "Right"), ("left", "right"), ("LEFT", "RIGHT")] {
        if name.contains(a) {
            return name.replacen(a, b, 1);
        }
        if name.contains(b) {
            return name.replacen(b, a, 1);
        }
    }
    for s in [".", "_", "-"] {
        for (a, b) in [("L", "R"), ("l", "r")] {
            for (a, b) in [(a, b), (b, a)] {
                if let Some(n) = name.strip_suffix(&format!("{s}{a}")) {
                    return format!("{n}{s}{b}");
                }
            }
        }
    }
    name.to_owned()
}

fn mirrored(k: &Key3) -> Key3 {
    let flip = |b: &Bend| Bend { turn: [b.turn[0], -b.turn[1], -b.turn[2]], shift: [-b.shift[0], b.shift[1], b.shift[2]], size: b.size };
    Key3 { at: k.at, bones: k.bones.iter().map(|(n, b)| (other_side(n), flip(b))).collect(), faces: k.faces.iter().map(|(n, v)| (other_side(n), *v)).collect() }
}

/// The room the character stands in here.
fn room() -> Stage3d {
    let mut s = Stage3d::empty("");
    if let Some(f) = s.find_mut(2) {
        f.color = "#7d8794".into();
    }
    s.world.sky_top = "#4b5a78".into();
    s.world.sky_middle = "#8d9cb5".into();
    s
}

impl Char3dEditor {
    pub fn new(gfx: &mut Gfx, assets: &Assets, open: Option<&str>) -> Self {
        let tex_mark = gfx.texture_mark();
        let root = assets.root().to_path_buf();
        let scene = gfx.with_scope(tex_mark, |g| {
            let scope = g.scope();
            Scene::new(g, root.join("characters3d").join("-"), room(), scope)
        });
        Self {
            g: Glass::new(gfx),
            bg: crate::rm_chart::backdrop(gfx, assets),
            list: character::list(&root),
            dir: root.join("characters3d"),
            root,
            id: String::new(),
            doc: Character3d::empty(""),
            dirty: false,
            saved_at: None,
            status: None,
            undo: vec![],
            redo: vec![],
            last_edit: None,
            scene,
            figure: None,
            act: 0,
            t: 0.0,
            playing: true,
            bone: None,
            tool: Tool::Turn,
            skeleton: true,
            grid: true,
            bpm: 100.0,
            insp: 0,
            insp_h: [0.0; 4],
            modal: if open.is_none() { Modal::Open { filter: String::new() } } else { Modal::None },
            drag: Drag::None,
            target: [0.0, 1.0, 0.0],
            yaw: 0.35,
            pitch: 0.12,
            dist: 5.0,
            copied: None,
            look_t: 0.0,
            tex_mark,
            pending: open.map(str::to_owned),
            quit: false,
            music: Default::default(),
        }
    }

    pub fn window_title(&self) -> String {
        format!("RM Engine - 3D Character Editor - {}{}", self.title(), if self.dirty { " *" } else { "" })
    }
    fn title(&self) -> String {
        if self.doc.name.is_empty() {
            self.id.clone()
        } else {
            self.doc.name.clone()
        }
    }
    pub fn cursor_icon(&self) -> winit::window::CursorIcon {
        self.g.cursor
    }
    pub fn on_key(&mut self, code: KeyCode, pressed: bool, _repeat: bool, text: Option<&str>) {
        self.g.input.on_key(code, pressed, text);
    }
    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        self.g.input.mouse = (x, y);
    }
    pub fn on_mouse_button(&mut self, b: usize, pressed: bool) {
        if b <= 2 {
            self.g.input.on_button(b, pressed);
        }
    }
    pub fn on_wheel(&mut self, notches: f32) {
        self.g.input.wheel += notches;
    }
    pub fn focus_lost(&mut self) {
        self.g.input.focus_lost();
        self.drag = Drag::None;
    }
    pub fn resume(&mut self) {
        self.music.yield_audio();
        self.focus_lost();
    }
    pub fn close(&mut self, gfx: &mut Gfx, audio: &crate::audio::Audio) {
        self.music.stop(audio);
        self.scene.puppet = None;
        gfx.release_textures(self.tex_mark);
    }

    fn flash(&mut self, msg: &str, error: bool) {
        if error {
            log::warn!("3D character editor: {msg}");
        }
        self.status = Some((msg.to_owned(), if error { 8.0 } else { 4.0 }, error));
    }

    // ------------------------------------------------------------------
    // Files
    // ------------------------------------------------------------------

    fn load(&mut self, id: &str) {
        match character::read(&self.root, id) {
            Ok(d) => {
                let at = character::folder(&self.root, id);
                self.dir = funkin_core::vfs::from_mod(&at.join(FILE)).map_or(at, |m| m.join("characters3d").join(id));
                self.opened(id, d);
                self.flash(&format!("Opened {}", self.title()), false);
            }
            Err(e) => self.flash(&format!("Couldn't open {id}: {e}"), true),
        }
    }

    fn opened(&mut self, id: &str, d: Character3d) {
        self.id = id.to_owned();
        self.doc = d;
        self.undo.clear();
        self.redo.clear();
        self.dirty = false;
        self.saved_at = None;
        self.modal = Modal::None;
        self.figure = None;
        self.act = 0;
        self.t = 0.0;
        self.bone = None;
    }

    fn new_character(&mut self, name: &str) {
        let id: String = name.trim().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
        if id.is_empty() {
            return;
        }
        if self.list.iter().any(|s| s.eq_ignore_ascii_case(&id)) {
            return self.flash(&format!("There's already a 3D character called {id}"), true);
        }
        self.dir = character::folder(&self.root, &id);
        self.opened(&id, Character3d::empty(name.trim()));
        self.dirty = true;
        self.insp = 2;
        self.flash(&format!("New 3D character {id}: bring in its model"), false);
    }

    fn save(&mut self) {
        if self.id.is_empty() {
            return;
        }
        let done = std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(self.dir.join(FILE), self.doc.to_pretty())).and_then(|_| if self.doc.credits.is_empty() { Ok(()) } else { std::fs::write(self.dir.join("CREDITS.txt"), self.doc.credits_text()) });
        match done {
            Ok(()) => {
                self.dirty = false;
                self.saved_at = Some(Instant::now());
                if !self.list.contains(&self.id) {
                    self.list.push(self.id.clone());
                    self.list.sort();
                }
                let more = if self.doc.credited() { "" } else { " - its model still needs a credit" };
                self.flash(&format!("Saved characters3d/{}{more}", self.id), false);
                self.g.sound(crate::glass::UiSound::Notify);
            }
            Err(e) => self.flash(&format!("Couldn't save: {e}"), true),
        }
    }

    fn pick_model(&mut self) {
        if let Some(p) = crate::file_dialog::open_dialog("3D models", &["glb", "gltf", "obj"]) {
            self.on_file_drop(p);
        }
    }

    /// Copy a model into the character's folder, stand it on the floor at a
    /// fitting size, and ask who made it.
    pub fn on_file_drop(&mut self, p: PathBuf) {
        let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
        if self.id.is_empty() {
            return self.flash("Open or make a character first", true);
        }
        if !super::editor::is_model(&name) {
            return self.flash("Models are .glb, .gltf or .obj files: in Blender, File > Export > glTF 2.0", true);
        }
        let model = match super::model::Model::load(&p) {
            Ok(m) => m,
            Err(e) => return self.flash(&format!("Couldn't read {name}: {e}"), true),
        };
        if p.parent() != Some(self.dir.as_path()) {
            if let Err(e) = self.copy_in(&p, &name) {
                return self.flash(&format!("Couldn't bring in {name}: {e}"), true);
            }
        }
        self.checkpoint();
        let tall = (model.max[1] - model.min[1]).max(1e-4);
        let k = if (0.8..4.0).contains(&tall) { 1.0 } else { 2.0 / tall };
        let mid = |a: usize| -(model.min[a] + model.max[a]) / 2.0 * k;
        self.doc.scale = k;
        self.doc.pos = tidy([if mid(0).abs() < 0.2 { 0.0 } else { mid(0) }, -model.min[1] * k, if mid(2).abs() < 0.5 { 0.0 } else { mid(2) }]);
        self.doc.file = name.clone();
        // Clips named like the game's animations are used for them.
        for c in &model.anims {
            if let Some(a) = self.doc.anims.iter_mut().find(|a| a.name.eq_ignore_ascii_case(&c.name)) {
                a.clip = c.name.clone();
            }
        }
        self.doc.credits.clear();
        self.figure = None;
        self.dirty = true;
        self.modal = Modal::Credit { credit: Credit { title: title(&name), files: vec![name], ..Default::default() } };
        if model.bones().len() < 2 {
            self.flash("This model has no bones, so it can only move as a whole", true);
        }
    }

    fn copy_in(&self, p: &Path, name: &str) -> Result<(), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        for f in std::iter::once(name.to_owned()).chain(beside(p)) {
            let (a, b) = (p.with_file_name(&f), self.dir.join(&f));
            if b.exists() && std::fs::read(&a).ok() != std::fs::read(&b).ok() {
                return Err(format!("the character already has a different {f}"));
            }
            if let Some(d) = b.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            std::fs::copy(&a, &b).map_err(|e| format!("{f}: {e}"))?;
        }
        Ok(())
    }

    // ------------------------------------------------------------------
    // Editing
    // ------------------------------------------------------------------

    fn checkpoint(&mut self) {
        self.undo.push(self.doc.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// A change that can come many times in a row (a slider): one undo step.
    fn checkpoint_once(&mut self, key: &str) {
        let key = format!("{key} {} {:?}", self.act, self.bone);
        if !self.last_edit.as_ref().is_some_and(|(k, t)| *k == key && t.elapsed().as_secs_f32() < 0.8) {
            self.checkpoint();
        }
        self.last_edit = Some((key, Instant::now()));
        self.dirty = true;
    }

    fn step_undo(&mut self, back: bool) {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(d) = from.pop() {
            if d.file != self.doc.file {
                self.figure = None;
            }
            to.push(std::mem::replace(&mut self.doc, d));
            self.act = self.act.min(self.doc.anims.len().saturating_sub(1));
            self.last_edit = None;
            self.dirty = true;
        }
    }

    fn figure(&self) -> Option<&Arc<Figure>> {
        self.figure.as_ref().and_then(|f| f.as_ref().ok())
    }

    fn length(&self) -> f32 {
        match (self.figure(), self.doc.anims.get(self.act)) {
            (Some(f), Some(_)) => self.doc.length(self.act, &f.body.model),
            (None, Some(a)) => a.length.max(0.01),
            _ => 1.0,
        }
    }

    /// The pose at the playhead, making one there if there isn't.
    fn key_here(&mut self) -> Option<&mut Key3> {
        let t = (self.t * 1000.0).round() / 1000.0;
        let a = self.doc.anims.get_mut(self.act)?;
        let i = match a.keys.iter().position(|k| (k.at - t).abs() < SAME) {
            Some(i) => i,
            None => {
                let k = sample(a, t);
                let n = a.keys.partition_point(|k| k.at < t);
                a.keys.insert(n, k);
                n
            }
        };
        self.playing = false;
        self.dirty = true;
        a.keys.get_mut(i)
    }

    fn set_bend(&mut self, name: &str, b: Bend) {
        if let Some(k) = self.key_here() {
            if b == Bend::default() {
                k.bones.remove(name);
            } else {
                k.bones.insert(name.to_owned(), b);
            }
        }
    }

    fn bend_now(&self, name: &str) -> Bend {
        self.doc.anims.get(self.act).and_then(|a| sample(a, self.t).bones.get(name).copied()).unwrap_or_default()
    }

    fn put_pose(&mut self, k: Key3) {
        self.checkpoint();
        if let Some(h) = self.key_here() {
            (h.bones, h.faces) = (k.bones, k.faces);
        }
    }

    fn delete_pose(&mut self) {
        let t = self.t;
        let Some(i) = self.doc.anims.get(self.act).and_then(|a| a.keys.iter().position(|k| (k.at - t).abs() < SAME)) else {
            return self.flash("Go to a pose on the timeline to delete it", true);
        };
        self.checkpoint();
        self.doc.anims[self.act].keys.remove(i);
        self.dirty = true;
    }

    fn select_act(&mut self, i: usize) {
        self.act = i;
        self.t = 0.0;
    }

    fn add_anim(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(i) = self.doc.anims.iter().position(|a| a.name.eq_ignore_ascii_case(name)) {
            return self.select_act(i);
        }
        self.checkpoint();
        let mut a = Act3::new(name);
        a.clip = self.figure().and_then(|f| f.body.model.anims.iter().find(|c| c.name.eq_ignore_ascii_case(name))).map(|c| c.name.clone()).unwrap_or_default();
        self.doc.anims.push(a);
        self.dirty = true;
        self.select_act(self.doc.anims.len() - 1);
        self.insp = 1;
    }

    fn delete_anim(&mut self) {
        if self.act < self.doc.anims.len() {
            self.checkpoint();
            self.doc.anims.remove(self.act);
            self.dirty = true;
            self.select_act(self.act.min(self.doc.anims.len().saturating_sub(1)));
        }
    }

    fn leave(&mut self) {
        if self.dirty {
            self.modal = Modal::Leave;
        } else {
            self.quit = true;
        }
    }

    // ------------------------------------------------------------------
    // The frame
    // ------------------------------------------------------------------

    pub fn frame(&mut self, dt: f32, gfx: &mut Gfx, assets: &Assets, audio: &crate::audio::Audio) -> Option<Outcome> {
        if let Some(id) = self.pending.take() {
            self.load(&id);
        }
        self.g.begin(gfx, dt);
        if let Some(s) = &mut self.status {
            s.1 -= dt;
            if s.1 <= 0.0 {
                self.status = None;
            }
        }
        // The model again when its file changed (exported again from Blender).
        self.look_t += dt;
        if self.look_t > 1.0 {
            self.look_t = 0.0;
            if self.figure().is_some_and(|f| f.body.changed(&self.dir.join(&self.doc.file))) {
                if let Ok(f) = self.read_figure(gfx) {
                    self.figure = Some(Ok(f));
                    self.flash("Loaded the model again: its file changed", false);
                }
            }
        }
        if self.figure.is_none() && !self.doc.file.is_empty() {
            let r = self.read_figure(gfx);
            if let Err(e) = &r {
                self.flash(&format!("{}: {e}", self.doc.file), true);
            }
            self.figure = Some(r);
            self.home();
        }
        let length = self.length();
        if let Some(a) = self.doc.anims.get(self.act).filter(|_| self.playing) {
            let pace = if a.beats > 0.0 { length / (a.beats * 60.0 / self.bpm.max(20.0) as f32) } else { a.speed };
            self.t += dt * pace;
            // (One that doesn't loop holds its end a moment before again.)
            let whole = if a.loops { length } else { length + 0.5 };
            if self.t >= whole {
                self.t = self.t.rem_euclid(whole);
            }
        }
        let pose = self.pose();
        self.scene.puppet = self.figure().cloned().zip(pose).map(|(figure, pose)| Puppet { figure, doc: self.doc.clone(), pose });
        self.scene.update(dt, 150.0);
        gfx.begin([0.08, 0.05, 0.16, 1.0]);
        self.draw_all(gfx);
        self.keys();
        self.g.finish(gfx, dt);
        self.g.play_sounds(audio);
        self.music.update(audio, assets, dt, false);
        std::mem::take(&mut self.quit).then_some(Outcome::Quit)
    }

    fn read_figure(&self, gfx: &mut Gfx) -> Result<Arc<Figure>, String> {
        gfx.with_scope(self.tex_mark, |g| self.scene.figure(g, &self.dir, self.doc.clone())).map(Arc::new)
    }

    fn pose(&self) -> Option<Pose3> {
        let m = &self.figure()?.body.model;
        Some(self.doc.pose((self.act < self.doc.anims.len()).then_some(self.act), self.t.min(self.length() - 1e-4), m))
    }

    fn keys(&mut self) {
        if self.g.typing() {
            return;
        }
        let keys = self.g.input.keys.clone();
        let (ctrl, shift) = (self.g.input.ctrl, self.g.input.shift);
        if self.g.overlay_open() {
            if keys.contains(&KeyCode::Escape) {
                self.g.close_overlay();
            }
            return;
        }
        if !matches!(self.modal, Modal::None) {
            if keys.contains(&KeyCode::Escape) && !self.id.is_empty() {
                self.modal = Modal::None;
            }
            return;
        }
        for k in keys {
            match k {
                KeyCode::KeyS if ctrl => self.save(),
                KeyCode::KeyZ if ctrl => self.step_undo(!shift),
                KeyCode::KeyY if ctrl => self.step_undo(false),
                KeyCode::KeyO if ctrl => self.modal = Modal::Open { filter: String::new() },
                KeyCode::KeyC if ctrl => self.copy_pose(),
                KeyCode::KeyV if ctrl => self.paste_pose(false),
                KeyCode::KeyM if ctrl => self.paste_pose(true),
                _ if ctrl => {}
                KeyCode::Digit1 => self.tool = Tool::Turn,
                KeyCode::Digit2 => self.tool = Tool::Move,
                KeyCode::Digit3 => self.tool = Tool::Stretch,
                KeyCode::Space => self.toggle_play(),
                KeyCode::KeyB => self.skeleton = !self.skeleton,
                KeyCode::KeyG => self.grid = !self.grid,
                KeyCode::KeyR => self.rest_bone(),
                KeyCode::Comma => self.jump(false),
                KeyCode::Period => self.jump(true),
                KeyCode::Home => self.home(),
                KeyCode::Delete | KeyCode::Backspace => self.delete_pose(),
                KeyCode::Escape => self.bone = None,
                KeyCode::F1 => self.modal = Modal::Keys,
                _ => {}
            }
        }
    }

    fn toggle_play(&mut self) {
        self.playing = !self.playing;
        self.t = self.t.min(self.length());
    }

    /// To the next pose, or the one before.
    fn jump(&mut self, on: bool) {
        self.playing = false;
        let Some(a) = self.doc.anims.get(self.act) else { return };
        let to = if on { a.keys.iter().map(|k| k.at).find(|t| *t > self.t + SAME) } else { a.keys.iter().rev().map(|k| k.at).find(|t| *t < self.t - SAME) };
        self.t = to.unwrap_or(if on { self.t } else { 0.0 });
    }

    fn copy_pose(&mut self) {
        self.copied = self.doc.anims.get(self.act).map(|a| sample(a, self.t));
        self.flash("Pose copied", false);
    }

    fn paste_pose(&mut self, mirror: bool) {
        if let Some(k) = self.copied.clone() {
            self.put_pose(if mirror { mirrored(&k) } else { k });
        }
    }

    fn rest_bone(&mut self) {
        if let Some(b) = self.bone.clone() {
            self.checkpoint();
            self.set_bend(&b, Bend::default());
        }
    }

    fn home(&mut self) {
        // (As far as it takes to see all of it.)
        let tall = self.figure().map_or(2.0, |f| (f.body.model.max[1] - f.body.model.min[1]) * self.doc.scale).clamp(0.5, 20.0);
        (self.target, self.yaw, self.pitch, self.dist) = ([0.0, tall * 0.44, 0.0], 0.35, 0.12, tall * 1.8 + 1.4);
    }

    fn blur(&self) -> Option<(crate::gfx::TexId, f32, f32)> {
        self.bg.as_ref().map(|b| b.blur)
    }

    fn draw_all(&mut self, gfx: &mut Gfx) {
        if let Some(b) = &self.bg {
            gfx.image(b.sharp, [0.0, 0.0, 640.0, 360.0], 0.0, 0.0, crate::gfx::VIEW_W, crate::gfx::VIEW_H, WHITE);
        }
        let modal = !matches!(self.modal, Modal::None);
        self.g.set_live(!modal);
        self.menu_bar(gfx);
        self.toolbar(gfx);
        self.anim_list(gfx);
        self.bone_list(gfx);
        self.center(gfx);
        self.inspector(gfx);
        self.status_bar(gfx);
        if modal {
            self.draw_modal(gfx);
        }
    }

    fn menu_bar(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, MENU, blur);
        let cy = MENU[1] + MENU[3] / 2.0;
        self.g.icon(gfx, Icon::Logo, MENU[0] + 10.0, cy - 8.0, 16.0, WHITE);
        let mut x = MENU[0] + 32.0;
        x += self.g.text_mid(gfx, x, cy, FONT, "RM Engine · 3D Character Editor", TEXT, true) + 16.0;
        let open = !self.id.is_empty();
        let menus: Vec<(&str, Vec<MenuItem>)> = vec![
            (
                "File",
                vec![
                    MenuItem::new("New 3D character…"),
                    MenuItem::new("Open 3D character…").hint("Ctrl+O"),
                    MenuItem::new("Save").hint("Ctrl+S").enabled(open).sep(),
                    MenuItem::new("Bring in a model…").enabled(open).sep(),
                    MenuItem::new("Open the character's folder").enabled(open),
                    MenuItem::new("Back to the main menu").sep(),
                ],
            ),
            (
                "Edit",
                vec![
                    MenuItem::new("Undo").hint("Ctrl+Z").enabled(!self.undo.is_empty()),
                    MenuItem::new("Redo").hint("Ctrl+Y").enabled(!self.redo.is_empty()),
                    MenuItem::new("Copy pose").hint("Ctrl+C").sep(),
                    MenuItem::new("Paste pose").hint("Ctrl+V").enabled(self.copied.is_some()),
                    MenuItem::new("Paste pose mirrored").hint("Ctrl+M").enabled(self.copied.is_some()),
                    MenuItem::new("Put the bone back").hint("R").enabled(self.bone.is_some()),
                    MenuItem::new("Delete this pose").hint("Del"),
                ],
            ),
            ("View", vec![MenuItem::new("Back to the front").hint("Home"), MenuItem::new("Bones").hint("B").checked(self.skeleton).sep(), MenuItem::new("Floor grid").hint("G").checked(self.grid)]),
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
                    ("File", 4) => {
                        let _ = std::fs::create_dir_all(&self.dir);
                        crate::file_dialog::open_folder(&self.dir);
                    }
                    ("File", _) => self.leave(),
                    ("Edit", 0) => self.step_undo(true),
                    ("Edit", 1) => self.step_undo(false),
                    ("Edit", 2) => self.copy_pose(),
                    ("Edit", 3) => self.paste_pose(false),
                    ("Edit", 4) => self.paste_pose(true),
                    ("Edit", 5) => self.rest_bone(),
                    ("Edit", _) => self.delete_pose(),
                    ("View", 0) => self.home(),
                    ("View", 1) => self.skeleton = !self.skeleton,
                    ("View", _) => self.grid = !self.grid,
                    _ => self.modal = Modal::Keys,
                }
            }
            x += w + 2.0;
        }
        let saved = match (self.dirty, self.saved_at) {
            (true, _) => "unsaved changes",
            (false, Some(_)) => "saved",
            (false, None) => "no changes",
        };
        let (name, tail) = (self.title(), format!(" · {saved}"));
        let mut tx = MENU[0] + MENU[2] - 12.0 - self.g.measure(&name, FONT, true) - self.g.measure(&tail, FONT, false);
        tx += self.g.text_mid(gfx, tx, cy, FONT, &name, TEXT, true);
        self.g.text_mid(gfx, tx, cy, FONT, &tail, if self.dirty { rgba(0xffd36b, 1.0) } else { DIM }, false);
    }

    fn toolbar(&mut self, gfx: &mut Gfx) {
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
        let tools = [Tool::Turn, Tool::Move, Tool::Stretch];
        let (pick, w) = self.g.seg(gfx, x, y + 2.0, 22.0, &["Turn", "Move", "Stretch"], tools.iter().position(|t| *t == self.tool).unwrap_or(0), &[]);
        self.g.tooltip("t.tool", [x, y, w, h], "What dragging a bone's handles does (keys 1 to 3)");
        if let Some(i) = pick {
            self.tool = tools[i];
        }
        x += w + 14.0;
        for (id, icon, label, tip) in [("t.copy", Icon::Copy, "Copy pose", "Copy the pose shown (Ctrl+C)"), ("t.paste", Icon::Dup, "Paste", "Paste it here (Ctrl+V)"), ("t.mirror", Icon::Mirror, "Mirrored", "Paste it with left and right swapped (Ctrl+M)")] {
            let r = [x, y, self.g.button_w(Some(icon), label, None), h];
            if self.g.button(gfx, id, r, Some(icon), label, Btn::Normal, None, false) {
                match id {
                    "t.copy" => self.copy_pose(),
                    "t.paste" => self.paste_pose(false),
                    _ => self.paste_pose(true),
                }
            }
            self.g.tooltip(id, r, tip);
            x += r[2] + 4.0;
        }
        x += 8.0;
        let mut v = self.skeleton;
        x += self.g.toggle(gfx, x, cy, "Bones", &mut v).1 + 14.0;
        self.skeleton = v;
        x += self.g.text_mid(gfx, x, cy, FONT, "BPM", DIM, false) + 6.0;
        let r = [x, y + 2.0, 46.0, 22.0];
        self.g.number(gfx, "t.bpm", r, &mut self.bpm, 5.0, 0, 20.0, 400.0);
        self.g.tooltip("t.bpm", r, "The song speed to preview animations fitted to the beat");
        let w = self.g.button_w(Some(Icon::Plus), "Bring in a model", None);
        if self.g.button(gfx, "t.model", [TOOLS[0] + TOOLS[2] - 8.0 - w, y, w, h], Some(Icon::Plus), "Bring in a model", if self.doc.file.is_empty() { Btn::Primary } else { Btn::Normal }, None, false) {
            if self.id.is_empty() {
                self.modal = Modal::New { name: String::new() };
            } else {
                self.pick_model();
            }
        }
    }

    fn status_bar(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, STATUS, blur);
        let cy = STATUS[1] + STATUS[3] / 2.0;
        self.g.text_mid(gfx, STATUS[0] + 12.0, cy, 11.0, "Click a bone to pick it, then drag its rings. Right-drag looks around, the wheel goes closer.", DIM, false);
        let warn = rgba(0xffd36b, 1.0);
        let (msg, col, icon) = match &self.status {
            Some((m, _, true)) => (m.clone(), rgba(0xff9c9c, 1.0), Icon::Warn),
            Some((m, _, false)) => (m.clone(), TEXT, Icon::Check),
            None if !self.doc.credited() => ("The model needs a credit".to_owned(), warn, Icon::Warn),
            None => ("No problems found".to_owned(), crate::glass::OK, Icon::Check),
        };
        let msg = self.g.fit(&msg, 11.0, false, 600.0);
        let rx = STATUS[0] + STATUS[2] - 12.0 - self.g.measure(&msg, 11.0, false);
        self.g.icon(gfx, icon, rx - 18.0, cy - 6.5, 13.0, col);
        self.g.text_mid(gfx, rx, cy, 11.0, &msg, col, false);
    }

    fn row(&mut self, gfx: &mut Gfx, r: [f32; 4], deep: usize, icon: Icon, name: &str, on: bool, faint: bool) -> bool {
        if on {
            gfx.rect(r[0], r[1], r[2], r[3], [ACCENT[0], ACCENT[1], ACCENT[2], 0.35]);
        } else if self.g.hot(r) {
            gfx.rect(r[0], r[1], r[2], r[3], [1.0, 1.0, 1.0, 0.08]);
        }
        let x = r[0] + 6.0 + deep as f32 * 9.0;
        self.g.icon(gfx, icon, x, r[1] + r[3] / 2.0 - 6.0, 12.0, if faint { DIM } else { TEXT });
        let s = self.g.fit(name, FONT, on, r[0] + r[2] - x - 22.0);
        self.g.text_mid(gfx, x + 18.0, r[1] + r[3] / 2.0, FONT, &s, if faint { DIM } else { TEXT }, on);
        self.g.clicked(r)
    }

    fn anim_list(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, ANIMS, blur);
        self.g.heading(gfx, ANIMS, Icon::Film, "Animations");
        let area = [ANIMS[0] + 6.0, ANIMS[1] + 32.0, ANIMS[2] - 8.0, ANIMS[3] - 68.0];
        let mut y = self.g.begin_scroll(gfx, "anims", area, self.doc.anims.len() as f32 * 24.0);
        let rows: Vec<(String, bool)> = self.doc.anims.iter().map(|a| (a.name.clone(), a.clip.is_empty() && a.keys.iter().all(|k| k.bones.is_empty() && k.faces.is_empty()))).collect();
        for (i, (name, empty)) in rows.iter().enumerate() {
            if self.row(gfx, [area[0], y, area[2] - 12.0, 23.0], 0, Icon::Person, name, i == self.act, *empty) {
                self.select_act(i);
                self.playing = true;
            }
            y += 24.0;
        }
        self.g.end_scroll(gfx);
        let y = ANIMS[1] + ANIMS[3] - 32.0;
        let mut items: Vec<String> = USUAL.iter().filter(|u| !self.doc.anims.iter().any(|a| a.name.eq_ignore_ascii_case(u))).map(|s| s.to_string()).collect();
        items.push("Another name…".into());
        let r = [ANIMS[0] + 8.0, y, ANIMS[2] - 52.0, 24.0];
        if let Some(i) = self.g.dropdown(gfx, "anim.add", r, &items, None, !self.id.is_empty()) {
            if i + 1 == items.len() {
                self.modal = Modal::AddAnim { name: String::new() };
            } else {
                self.add_anim(&items[i]);
            }
        }
        self.g.text_mid(gfx, r[0] + 10.0, y + 12.0, FONT, "Add an animation", DIM, false);
        let r = [ANIMS[0] + ANIMS[2] - 40.0, y, 32.0, 24.0];
        if self.g.button(gfx, "anim.del", r, Some(Icon::Trash), "", Btn::Normal, None, false) {
            self.delete_anim();
        }
        self.g.tooltip("anim.del", r, "Delete this animation");
    }

    fn bone_list(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, BONES, blur);
        self.g.heading(gfx, BONES, Icon::Node, "Bones");
        let area = [BONES[0] + 6.0, BONES[1] + 32.0, BONES[2] - 8.0, BONES[3] - 40.0];
        let Some(f) = self.figure().cloned() else {
            return self.g.text_center(gfx, area, FONT, "No model yet", DIM, false);
        };
        let bones = f.body.model.bones();
        let used: Vec<String> = self.doc.anims.get(self.act).into_iter().flat_map(|a| a.keys.iter().flat_map(|k| k.bones.keys().cloned())).collect();
        let mut y = self.g.begin_scroll(gfx, "bones", area, bones.len() as f32 * 21.0);
        for (i, deep) in bones {
            let name = &f.body.model.nodes[i].name;
            let on = self.bone.as_ref() == Some(name);
            if self.row(gfx, [area[0], y, area[2] - 12.0, 20.0], deep.min(8), Icon::Node, name, on, !used.contains(name)) {
                self.bone = Some(name.clone());
                self.insp = 0;
            }
            y += 21.0;
        }
        self.g.end_scroll(gfx);
    }

    // ------------------------------------------------------------------
    // The view
    // ------------------------------------------------------------------

    fn eye(&self) -> Eye {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Eye { pos: add(self.target, mul([sy * cp, sp, cy * cp], self.dist)), look: self.target, fov: 40f32.to_radians() }
    }

    fn timeline(&self) -> [f32; 4] {
        let v = viewport();
        [v[0] + 10.0, v[1] + v[3] - 66.0, v[2] - 20.0, 56.0]
    }

    fn center(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, CENTER, blur);
        let cy = CENTER[1] + BAR_H / 2.0;
        let name = self.doc.anims.get(self.act).map_or(String::new(), |a| a.name.clone());
        let w = self.g.text_mid(gfx, CENTER[0] + 10.0, cy, FONT, &name, TEXT, true);
        if let Some(b) = self.bone.clone() {
            self.g.text_mid(gfx, CENTER[0] + 22.0 + w, cy, FONT, &format!("moving {b}"), DIM, false);
        }
        gfx.rect(CENTER[0] + 1.0, CENTER[1] + BAR_H, CENTER[2] - 2.0, 1.0, EDGE_DIM);
        let vp = viewport();
        self.look_around(vp);
        let eye = self.eye();
        let k = gfx.canvas_scale().clamp(0.5, 3.0);
        let (pw, ph) = ((vp[2] * k) as u32, (vp[3] * k) as u32);
        let tex = self.scene.render(gfx, None, &eye, pw, ph, self.grid, false);
        self.g.push_clip(gfx, vp);
        gfx.image(tex, [0.0, 0.0, pw as f32, ph as f32], vp[0], vp[1], vp[2], vp[3], WHITE);
        let m = eye.view(vp[2] / vp[3]);
        let lens = Lens { inv: m.inverse(), m, eye: eye.pos };
        if self.figure().is_some() {
            self.skeleton(gfx, &lens);
        } else {
            let s = if self.id.is_empty() { "Open a 3D character, or make a new one, from the File menu." } else { "Drop a .glb model here, or use Bring in a model." };
            self.g.text_center(gfx, [vp[0], vp[1], vp[2], vp[3] - 80.0], 14.0, s, TEXT, false);
        }
        self.draw_timeline(gfx);
        self.g.pop_clip(gfx);
    }

    fn look_around(&mut self, vp: [f32; 4]) {
        let m = self.g.input.mouse;
        let here = self.g.hot(vp) && !inside(self.timeline(), m);
        if here && matches!(self.drag, Drag::None) {
            if self.g.input.pressed[1] {
                self.drag = Drag::Orbit { last: m };
            } else if self.g.input.pressed[2] {
                self.drag = Drag::Slide { last: m };
            }
        }
        let wheel = self.g.wheel_over(vp);
        if wheel != 0.0 {
            self.dist = (self.dist * 0.88f32.powf(wheel)).clamp(0.4, 60.0);
        }
        match self.drag {
            Drag::Orbit { last } => {
                self.yaw -= (m.0 - last.0) * 0.008;
                self.pitch = (self.pitch + (m.1 - last.1) * 0.008).clamp(-1.5, 1.5);
                self.drag = if self.g.input.down[1] { Drag::Orbit { last: m } } else { Drag::None };
            }
            Drag::Slide { last } => {
                let e = self.eye();
                let ahead = norm(sub(e.look, e.pos));
                let right = norm(cross(ahead, [0.0, 1.0, 0.0]));
                let k = self.dist * 0.0012;
                self.target = add(self.target, add(mul(right, -(m.0 - last.0) * k), mul(cross(right, ahead), (m.1 - last.1) * k)));
                self.drag = if self.g.input.down[2] { Drag::Slide { last: m } } else { Drag::None };
            }
            _ => {}
        }
    }

    /// The bones over the character, and the picked one's handles.
    fn skeleton(&mut self, gfx: &mut Gfx, l: &Lens) {
        let (Some(f), Some(pose)) = (self.figure().cloned(), self.pose()) else { return };
        let model = &f.body.model;
        let place = Mat4::trs(self.doc.pos, euler([0.0, self.doc.turn, 0.0]), [self.doc.scale; 3]);
        let world = model.placed(&pose.bones);
        let at = |i: usize| place.point(world[i].pos());
        let bones = model.bones();
        let (white, mouse, vp) = (self.g.white(), self.g.input.mouse, viewport());
        let free = matches!(self.drag, Drag::None) && self.g.hot(vp) && !inside(self.timeline(), mouse);
        let picked = self.bone.as_ref().and_then(|n| model.bone(n));

        // The handles come first: the ones under the mouse beat other bones.
        let mut handles: Vec<(usize, V3, Vec<[[f32; 2]; 2]>)> = vec![];
        if let Some(i) = picked {
            let c = at(i);
            let reach = (len(sub(c, l.eye)) * 0.13).max(0.02);
            for (k, a) in self.axes(model, &world, &place, i).into_iter().enumerate() {
                let lines = if self.tool == Tool::Turn {
                    let side = norm(if a[1].abs() < 0.9 { cross(a, [0.0, 1.0, 0.0]) } else { cross(a, [1.0, 0.0, 0.0]) });
                    let up = cross(a, side);
                    let p = |n: usize| {
                        let (s, co) = (n as f32 / 40.0 * std::f32::consts::TAU).sin_cos();
                        add(c, add(mul(side, co * reach), mul(up, s * reach)))
                    };
                    (0..40).filter_map(|n| l.line(p(n), p(n + 1))).collect()
                } else {
                    l.line(c, add(c, mul(a, reach * 1.2))).into_iter().collect()
                };
                handles.push((k, a, lines));
            }
        }
        let near = handles
            .iter()
            .map(|(k, _, ls)| (*k, ls.iter().map(|s| near_line(mouse, s[0], s[1])).fold(f32::MAX, f32::min)))
            .filter(|h| h.1 < 7.0 && free)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|h| h.0);
        let mut over: Option<(f32, usize)> = None;
        if self.skeleton {
            for &(i, _) in &bones {
                let Some(p) = l.screen(at(i)) else { continue };
                let up = std::iter::successors(model.nodes[i].parent, |p| model.nodes[*p].parent).find(|p| bones.iter().any(|b| b.0 == *p));
                let on = picked == Some(i);
                if let Some(s) = up.and_then(|u| l.line(at(u), at(i))) {
                    line(gfx, white, s[0], s[1], 2.0, [0.55, 0.85, 1.0, 0.55]);
                }
                let far = ((p[0] - mouse.0).powi(2) + (p[1] - mouse.1).powi(2)).sqrt();
                if far < 12.0 && over.is_none_or(|o| far < o.0) {
                    over = Some((far, i));
                }
                self.g.disc(gfx, p[0], p[1], if on { 6.0 } else { 4.5 }, [0.0, 0.0, 0.0, 0.6]);
                self.g.disc(gfx, p[0], p[1], if on { 4.5 } else { 3.0 }, if on { rgba(0xffe066, 1.0) } else { [0.7, 0.92, 1.0, 1.0] });
            }
        }
        let held = if let Drag::Handle { axis, .. } = self.drag { Some(axis) } else { None };
        for (k, _, ls) in &handles {
            let lit = held == Some(*k) || (held.is_none() && near == Some(*k));
            let mut c = if lit { rgba(0xffe066, 1.0) } else { AXES[*k] };
            if held.is_some() && !lit {
                c[3] = 0.25;
            }
            for s in ls {
                line(gfx, white, s[0], s[1], if lit { 4.0 } else { 2.5 }, c);
            }
            if self.tool != Tool::Turn {
                if let Some(s) = ls.last() {
                    self.g.disc(gfx, s[1][0], s[1][1], 5.0, c);
                }
            }
        }
        if let Some((_, i)) = over.filter(|_| free && near.is_none()) {
            let (n, (mx, my)) = (&model.nodes[i].name, mouse);
            let w = self.g.measure(n, SMALL, true) + 14.0;
            gfx.rect(mx + 14.0, my - 9.0, w, 18.0, [0.0, 0.0, 0.0, 0.7]);
            self.g.text_mid(gfx, mx + 21.0, my, SMALL, n, TEXT, true);
        }

        let (o, d) = l.ray(mouse);
        if let Drag::Handle { axis, along, from, at: c, was } = self.drag {
            if self.g.input.down[0] {
                self.drag_handle(axis, along, from, c, was, o, d);
            } else {
                self.drag = Drag::None;
            }
        } else if free && self.g.clicked(vp) {
            if let (Some(k), Some(i), Some(name)) = (near, picked, self.bone.clone()) {
                let (a, c) = (handles[k].1, at(i));
                if let Some(from) = grip(self.tool, a, c, o, d) {
                    self.checkpoint();
                    self.playing = false;
                    self.t = self.t.min(self.length());
                    self.drag = Drag::Handle { axis: k, along: a, from, at: c, was: self.bend_now(&name) };
                }
            } else {
                self.bone = over.map(|o| model.nodes[o.1].name.clone());
                if self.bone.is_some() {
                    self.insp = 0;
                }
            }
        }
    }

    /// The ways a bone turns or moves, as they are in the view: its parent's
    /// pose carries them along.
    fn axes(&self, m: &super::model::Model, world: &[Mat4], place: &Mat4, i: usize) -> [V3; 3] {
        let carried = m.nodes[i].parent.map_or(Mat4::IDENTITY, |p| world[p].mul(&m.rest_of(p).inverse()));
        let all = place.mul(&carried);
        let b = self.bend_now(&m.nodes[i].name);
        let way = |q: Quat, a: V3| norm(all.dir(Mat4::trs([0.0; 3], q, [1.0; 3]).point(a)));
        let none = euler([0.0; 3]);
        // (Each ring changes one of the three angles.)
        let (qx, qz) = if self.tool == Tool::Turn { (euler([0.0, b.turn[1], b.turn[2]]), euler([0.0, b.turn[1], 0.0])) } else { (none, none) };
        [way(qx, [1.0, 0.0, 0.0]), way(none, [0.0, 1.0, 0.0]), way(qz, [0.0, 0.0, 1.0])]
    }

    #[allow(clippy::too_many_arguments)]
    fn drag_handle(&mut self, axis: usize, along: V3, from: V3, c: V3, was: Bend, o: V3, d: V3) {
        let (Some(now), Some(name)) = (grip(self.tool, along, c, o, d), self.bone.clone()) else { return };
        let mut b = was;
        match self.tool {
            Tool::Turn => {
                let (p, q) = (norm(sub(from, c)), norm(sub(now, c)));
                let a = dot(cross(p, q), along).atan2(dot(p, q)).to_degrees();
                let v = was.turn[axis] + a;
                b.turn[axis] = if self.g.input.shift { (v / 15.0).round() * 15.0 } else { v.round() };
            }
            Tool::Move => b.shift[axis] = was.shift[axis] + dot(sub(now, from), along) / self.doc.scale.max(1e-4),
            Tool::Stretch => {
                let (p, q) = (dot(sub(from, c), along), dot(sub(now, c), along));
                b.size[axis] = (was.size[axis] * if p.abs() > 1e-4 { q / p } else { 1.0 }).clamp(0.05, 10.0);
            }
        }
        (b.shift, b.size) = (tidy(b.shift), tidy(b.size));
        self.set_bend(&name, b);
    }

    fn draw_timeline(&mut self, gfx: &mut Gfx) {
        let r = self.timeline();
        let blur = self.blur();
        self.g.panel(gfx, r, blur);
        let Some(a) = self.doc.anims.get(self.act).cloned() else { return };
        let length = self.length();
        let icon = if self.playing { Icon::Pause } else { Icon::Play };
        let b = [r[0] + 8.0, r[1] + 14.0, 34.0, 28.0];
        if self.g.button(gfx, "tl.play", b, Some(icon), "", Btn::Primary, None, false) {
            self.toggle_play();
        }
        self.g.tooltip("tl.play", b, "Play or stop (Space)");
        let (add_r, del_r) = ([r[0] + r[2] - 76.0, r[1] + 14.0, 32.0, 28.0], [r[0] + r[2] - 40.0, r[1] + 14.0, 32.0, 28.0]);
        if self.g.button(gfx, "tl.add", add_r, Some(Icon::Plus), "", Btn::Normal, None, false) {
            self.checkpoint();
            self.key_here();
        }
        self.g.tooltip("tl.add", add_r, "Keep the pose here (moving a bone does it too)");
        if self.g.button(gfx, "tl.del", del_r, Some(Icon::Trash), "", Btn::Normal, None, false) {
            self.delete_pose();
        }
        self.g.tooltip("tl.del", del_r, "Delete the pose here (Del)");
        let s = format!("{:.2} / {length:.2} s", self.t.min(length));
        self.g.text_mid(gfx, r[0] + 50.0, r[1] + 28.0, SMALL, &s, TEXT, false);
        let track = [r[0] + 142.0, r[1] + 14.0, r[2] - 232.0, 28.0];
        let mid = track[1] + track[3] / 2.0;
        gfx.rect(track[0], mid - 2.0, track[2], 4.0, [1.0, 1.0, 1.0, 0.22]);
        let x_of = |t: f32| track[0] + (t / length).clamp(0.0, 1.0) * track[2];
        let mouse = self.g.input.mouse;
        let t_of = |x: f32| ((((x - track[0]) / track[2]).clamp(0.0, 1.0) * length) * 100.0).round() / 100.0;
        let over = a.keys.iter().position(|k| (x_of(k.at) - mouse.0).abs() < 8.0 && (mouse.1 - mid).abs() < 13.0);
        for (i, k) in a.keys.iter().enumerate() {
            let (x, here) = (x_of(k.at), (k.at - self.t).abs() < SAME);
            let s = if over == Some(i) { 8.0 } else { 6.5 };
            let c = if here { rgba(0xffe066, 1.0) } else { rgba(0x8fdcff, 1.0) };
            gfx.quad(self.g.white(), [0.0, 0.0, 1.0, 1.0], [[x, mid - s], [x + s, mid], [x, mid + s], [x - s, mid]], c);
        }
        let x = x_of(self.t);
        gfx.rect(x - 1.0, track[1], 2.0, track[3], rgba(0xffe066, 1.0));
        let wide = [track[0] - 8.0, track[1], track[2] + 16.0, track[3]];
        if matches!(self.drag, Drag::None) && self.g.clicked(wide) {
            self.playing = false;
            self.drag = match over {
                Some(i) => {
                    self.t = a.keys[i].at;
                    Drag::Key { i, moved: false }
                }
                None => Drag::Scrub,
            };
        }
        if !self.g.input.down[0] && matches!(self.drag, Drag::Scrub | Drag::Key { .. }) {
            self.drag = Drag::None;
        }
        match self.drag {
            Drag::Scrub => self.t = t_of(mouse.0),
            Drag::Key { i, moved } => {
                let to = t_of(mouse.0);
                // (Poses keep their order.)
                let ks = &a.keys;
                let (lo, hi) = (if i > 0 { ks[i - 1].at + 0.01 } else { 0.0 }, ks.get(i + 1).map_or(length, |k| k.at - 0.01));
                if (moved || (x_of(ks[i].at) - mouse.0).abs() > 8.0) && lo <= hi {
                    if !moved {
                        self.checkpoint();
                    }
                    self.drag = Drag::Key { i, moved: true };
                    let to = to.clamp(lo, hi);
                    self.doc.anims[self.act].keys[i].at = to;
                    self.t = to;
                    self.dirty = true;
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // The inspector
    // ------------------------------------------------------------------

    fn inspector(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        self.g.panel(gfx, RIGHT, blur);
        if let Some(i) = self.g.tabs(gfx, [RIGHT[0] + 4.0, RIGHT[1] + 4.0, RIGHT[2] - 8.0, 26.0], &["Pose", "Animation", "Character", "Credits"], self.insp) {
            self.insp = i;
        }
        let area = [RIGHT[0] + 12.0, RIGHT[1] + 36.0, RIGHT[2] - 16.0, RIGHT[3] - 44.0];
        let y = self.g.begin_scroll(gfx, &format!("insp{}", self.insp), area, self.insp_h[self.insp]);
        let mut r = Rows { x: area[0], y: y + 2.0, w: area[2] - 14.0, hit: None };
        if !self.id.is_empty() {
            let mut d = self.doc.clone();
            match self.insp {
                0 => self.pose_tab(gfx, &mut r),
                1 => self.anim_tab(gfx, &mut r, &mut d),
                2 => self.character_tab(gfx, &mut r, &mut d),
                _ => self.credits_tab(gfx, &mut r, &mut d),
            }
            if let Some(k) = r.hit.take() {
                self.checkpoint_once(&k);
                self.doc = d;
            }
        }
        self.insp_h[self.insp] = r.y - y + 8.0;
        self.g.end_scroll(gfx);
    }

    fn pose_tab(&mut self, gfx: &mut Gfx, r: &mut Rows) {
        if let Some(name) = self.bone.clone() {
            self.g.text_mid(gfx, r.x, r.y + 12.0, 14.0, &name, TEXT, true);
            r.y += 28.0;
            let mut b = self.bend_now(&name);
            for (k, (id, label, tip)) in [("p.x", "Lean", "Ahead and back, in degrees"), ("p.y", "Turn", "Left and right"), ("p.z", "Tilt", "Sideways")].into_iter().enumerate() {
                self.amount(gfx, r, id, label, &mut b.turn[k], -180.0, 180.0, tip);
            }
            self.v3(gfx, r, "p.shift", "Moved", &mut b.shift, 0.02);
            self.v3(gfx, r, "p.size", "Size", &mut b.size, 0.05);
            if let Some(k) = r.hit.take() {
                self.checkpoint_once(&k);
                self.set_bend(&name, b);
            }
            if self.g.button(gfx, "p.rest", [r.x, r.y + 2.0, r.w, 24.0], Some(Icon::Undo), "Put this bone back", Btn::Normal, None, false) {
                self.rest_bone();
            }
            r.y += 34.0;
        } else {
            self.note(gfx, r, "Click a bone in the view or in the list, then drag its rings to pose it. The pose is kept where the timeline is.");
        }
        let faces = self.figure().map(|f| f.body.model.faces.clone()).unwrap_or_default();
        if !faces.is_empty() {
            self.part(gfx, r, "Face shapes");
            let now = self.doc.anims.get(self.act).map(|a| sample(a, self.t).faces).unwrap_or_default();
            for f in faces {
                let mut v = now.get(&f).copied().unwrap_or(0.0);
                self.amount(gfx, r, &format!("f.{f}"), &f, &mut v, 0.0, 1.0, &f);
                if let Some(k) = r.hit.take() {
                    self.checkpoint_once(&k);
                    if let Some(h) = self.key_here() {
                        h.faces.insert(f, v);
                    }
                }
            }
        }
    }

    fn anim_tab(&mut self, gfx: &mut Gfx, r: &mut Rows, d: &mut Character3d) {
        let clips: Vec<String> = self.figure().map(|f| f.body.model.anims.iter().map(|a| a.name.clone()).collect()).unwrap_or_default();
        let Some(a) = d.anims.get_mut(self.act) else { return self.note(gfx, r, "Add an animation on the left.") };
        self.words(gfx, r, "a.name", "Name", &mut a.name, "singLEFT, idle…");
        let mut items = vec!["None: only the poses here".to_owned()];
        items.extend(clips.iter().cloned());
        let cur = if a.clip.is_empty() { Some(0) } else { clips.iter().position(|c| *c == a.clip).map(|i| i + 1) };
        if let Some(i) = self.choose(gfx, r, "a.clip", "From Blender", &items, cur) {
            a.clip = if i == 0 { String::new() } else { clips[i - 1].clone() };
        }
        if a.clip.is_empty() {
            self.amount(gfx, r, "a.len", "Length", &mut a.length, 0.1, 4.0, "In seconds");
            a.length = a.length.max(0.05);
        }
        self.switch(gfx, r, "a.loop", "Starts over at the end", &mut a.loops);
        if a.loops {
            self.amount(gfx, r, "a.beats", "Beats", &mut a.beats, 0.0, 8.0, "Fitted to this many beats of the song (0: at its own pace)");
        }
        if !a.loops || a.beats <= 0.0 {
            self.amount(gfx, r, "a.speed", "Speed", &mut a.speed, 0.1, 3.0, "");
        }
        self.switch(gfx, r, "a.smooth", "Poses ease into each other", &mut a.smooth);
        self.note(gfx, r, "Songs play idle, singLEFT, singDOWN, singUP and singRIGHT. Without its own, a miss is the same pose shown darker, and anything else is the idle.");
    }

    fn character_tab(&mut self, gfx: &mut Gfx, r: &mut Rows, d: &mut Character3d) {
        self.words(gfx, r, "c.name", "Name", &mut d.name, "What it's called");
        let mut who = d.plays.join(", ");
        self.words(gfx, r, "c.for", "In place of", &mut who, "anyone");
        if r.hit.as_deref() == Some("c.for") {
            d.plays = who.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
        }
        self.note(gfx, r, "The 2D characters it replaces on a 3D stage's spot that shows it, like: bf, bf-christmas. Leave it empty for anyone.");
        self.part(gfx, r, "Model");
        let s = if d.file.is_empty() { "None yet".to_owned() } else { d.file.clone() };
        self.label(gfx, r, "File");
        let s = self.g.fit(&s, FONT, false, r.w - LABEL);
        self.g.text_mid(gfx, r.x + LABEL, r.y + 12.0, FONT, &s, TEXT, false);
        r.y += 26.0;
        self.amount(gfx, r, "c.scale", "Size", &mut d.scale, 0.1, 3.0, "");
        self.amount(gfx, r, "c.turn", "Faces", &mut d.turn, -180.0, 180.0, "Which way the model is turned, if it wasn't made facing the front");
        self.v3(gfx, r, "c.pos", "Moved", &mut d.pos, 0.05);
        self.part(gfx, r, "Line around it");
        let mut thick = d.outline * 100.0;
        self.amount(gfx, r, "c.line", "Thickness", &mut thick, 0.0, 6.0, "A drawn line like the 2D characters have (0: none)");
        d.outline = thick / 100.0;
        self.color(gfx, r, "c.line.c", "Colour", &mut d.outline_color, false);
        self.part(gfx, r, "Movement");
        self.amount(gfx, r, "c.blend", "Changes in", &mut d.blend, 0.0, 0.5, "Seconds from one animation into the next");
    }

    fn credits_tab(&mut self, gfx: &mut Gfx, r: &mut Rows, d: &mut Character3d) {
        self.note(gfx, r, "Who made the model. Saved with the character, and as CREDITS.txt beside it.");
        let mut gone = None;
        for i in 0..d.credits.len() {
            let c = &mut d.credits[i];
            self.part(gfx, r, "Credit");
            self.words(gfx, r, &format!("cr{i}.title"), "Title", &mut c.title, "What it's called");
            self.words(gfx, r, &format!("cr{i}.author"), "Made by", &mut c.author, "Who made it");
            self.words(gfx, r, &format!("cr{i}.license"), "Licence", &mut c.license, "CC0, CC BY 4.0…");
            self.words(gfx, r, &format!("cr{i}.link"), "Link", &mut c.link, "Where it's from");
            if self.g.button(gfx, &format!("cr{i}.del"), [r.x + r.w - 84.0, r.y, 84.0, 22.0], Some(Icon::Trash), "Remove", Btn::Normal, None, false) {
                gone = Some(i);
            }
            r.y += 28.0;
        }
        if let Some(i) = gone {
            d.credits.remove(i);
            r.hit = Some("cr.del".into());
        }
        if self.g.button(gfx, "cr.add", [r.x, r.y + 6.0, 110.0, 24.0], Some(Icon::Plus), "Add a credit", Btn::Normal, None, false) {
            self.modal = Modal::Credit { credit: Credit { title: title(&d.file), files: vec![d.file.clone()], ..Default::default() } };
        }
        r.y += 36.0;
    }

    // ------------------------------------------------------------------
    // Windows
    // ------------------------------------------------------------------

    /// A window asking for one name: what was typed, and if it's done.
    #[allow(clippy::too_many_arguments)]
    fn ask(&mut self, gfx: &mut Gfx, head: &str, hint: &str, name: &mut String) -> (bool, bool) {
        let blur = self.blur();
        let r = [440.0, 260.0, 400.0, 150.0];
        let close = self.g.modal(gfx, r, Icon::Plus, head, blur);
        if let Some(t) = self.g.field(gfx, "ask.name", [r[0] + 14.0, r[1] + 52.0, r[2] - 28.0, 28.0], name, hint, true) {
            *name = t;
        }
        (self.g.button(gfx, "ask.ok", [r[0] + r[2] - 104.0, r[1] + r[3] - 42.0, 90.0, 28.0], None, "Make it", Btn::Primary, None, false), close)
    }

    fn draw_modal(&mut self, gfx: &mut Gfx) {
        let blur = self.blur();
        match std::mem::replace(&mut self.modal, Modal::None) {
            Modal::None => {}
            Modal::Open { mut filter } => {
                let r = [410.0, 120.0, 460.0, 460.0];
                let close = self.g.modal(gfx, r, Icon::Folder, "Open a 3D character", blur);
                if let Some(t) = self.g.field(gfx, "open.filter", [r[0] + 14.0, r[1] + 48.0, r[2] - 28.0, 28.0], &filter, "Search…", true) {
                    filter = t;
                }
                let list: Vec<String> = self.list.iter().filter(|s| s.to_lowercase().contains(&filter.to_lowercase())).cloned().collect();
                let area = [r[0] + 14.0, r[1] + 88.0, r[2] - 20.0, r[3] - 140.0];
                let mut y = self.g.begin_scroll(gfx, "open.list", area, list.len() as f32 * 28.0);
                let mut pick = None;
                for id in &list {
                    if self.row(gfx, [area[0], y, area[2] - 14.0, 26.0], 0, Icon::Person, id, *id == self.id, false) {
                        pick = Some(id.clone());
                    }
                    y += 28.0;
                }
                self.g.end_scroll(gfx);
                if list.is_empty() {
                    self.g.text_center(gfx, area, FONT, "No 3D characters here yet.", DIM, false);
                }
                let w = self.g.button_w(Some(Icon::Plus), "New 3D character", None);
                if self.g.button(gfx, "open.new", [r[0] + 14.0, r[1] + r[3] - 40.0, w, 28.0], Some(Icon::Plus), "New 3D character", Btn::Primary, None, false) {
                    self.modal = Modal::New { name: String::new() };
                } else if let Some(id) = pick {
                    if self.dirty {
                        self.flash("Save this character first (Ctrl+S), or undo your changes", true);
                    } else {
                        self.pending = Some(id);
                    }
                } else if !close {
                    self.modal = Modal::Open { filter };
                } else if self.id.is_empty() {
                    self.quit = true;
                }
            }
            Modal::New { mut name } => {
                let (ok, close) = self.ask(gfx, "New 3D character", "Its name", &mut name);
                if ok && self.dirty {
                    self.flash("Save this character first (Ctrl+S)", true);
                } else if ok && !name.trim().is_empty() {
                    self.new_character(&name);
                } else if !close {
                    self.modal = Modal::New { name };
                }
            }
            Modal::AddAnim { mut name } => {
                let (ok, close) = self.ask(gfx, "Add an animation", "The name songs play it by", &mut name);
                if ok && !name.trim().is_empty() {
                    self.add_anim(&name);
                } else if !close {
                    self.modal = Modal::AddAnim { name };
                }
            }
            Modal::Credit { mut credit } => {
                let r = [420.0, 210.0, 440.0, 250.0];
                let close = self.g.modal(gfx, r, Icon::Heart, "Who made this model?", blur);
                let mut rows = Rows { x: r[0] + 14.0, y: r[1] + 50.0, w: r[2] - 28.0, hit: None };
                self.words(gfx, &mut rows, "nc.title", "Title", &mut credit.title, "What it's called");
                self.words(gfx, &mut rows, "nc.author", "Made by", &mut credit.author, "Who made it (you, if you did)");
                self.words(gfx, &mut rows, "nc.license", "Licence", &mut credit.license, "CC0, CC BY 4.0…");
                self.words(gfx, &mut rows, "nc.link", "Link", &mut credit.link, "Where it's from");
                let ok = self.g.button(gfx, "nc.ok", [r[0] + r[2] - 104.0, r[1] + r[3] - 42.0, 90.0, 28.0], None, "Save", Btn::Primary, None, false);
                let later = self.g.button(gfx, "nc.later", [r[0] + r[2] - 200.0, r[1] + r[3] - 42.0, 90.0, 28.0], None, "Later", Btn::Normal, None, false);
                if ok && !credit.author.trim().is_empty() {
                    self.checkpoint();
                    self.doc.credits.push(credit);
                    self.dirty = true;
                } else if !(close || later) {
                    if ok {
                        self.flash("Write who made it, or choose Later", true);
                    }
                    self.modal = Modal::Credit { credit };
                }
            }
            Modal::Keys => {
                let rows = [
                    ("Click a bone", "Pick it"),
                    ("Drag a ring", "Pose it (Shift: in steps of 15°)"),
                    ("1 2 3", "Turn, move, stretch"),
                    ("R", "Put the bone back"),
                    ("Space", "Play or stop"),
                    (", and .", "To the pose before or after"),
                    ("Del", "Delete the pose here"),
                    ("Ctrl+C, V, M", "Copy, paste, paste mirrored"),
                    ("Right-drag", "Look around"),
                    ("Middle-drag", "Slide the view"),
                    ("Wheel", "Closer or further"),
                    ("B, G, Home", "Bones, grid, back to the front"),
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
                self.g.text_mid(gfx, r[0] + 16.0, r[1] + 62.0, FONT, "This character has changes that aren't saved.", TEXT, false);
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

/// Where the mouse is on a handle: on its ring's plane, or along its line.
fn grip(tool: Tool, a: V3, c: V3, o: V3, d: V3) -> Option<V3> {
    if tool == Tool::Turn {
        // (Seen edge on, the ring has no plane to speak of: use the view's.)
        let n = if dot(norm(d), a).abs() < 0.12 { return None } else { a };
        ray_plane(o, d, c, n)
    } else {
        Some(add(c, mul(a, super::editor::along(o, d, c, a))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_by_name() {
        assert_eq!(other_side("Left arm"), "Right arm");
        assert_eq!(other_side("hand.R"), "hand.L");
        assert_eq!(other_side("foot_l"), "foot_r");
        assert_eq!(other_side("Head"), "Head");
        let mut k = Key3::default();
        k.bones.insert("Left arm".into(), Bend { turn: [1.0, 2.0, 3.0], shift: [4.0, 5.0, 6.0], ..Default::default() });
        let m = mirrored(&k);
        assert_eq!(m.bones["Right arm"].turn, [1.0, -2.0, -3.0]);
        assert_eq!(mirrored(&m), k);
    }

    #[test]
    fn a_new_pose_starts_from_what_shows() {
        let mut a = Act3 { smooth: false, ..Act3::new("singLEFT") };
        let mut k = Key3 { at: 0.4, ..Default::default() };
        k.bones.insert("Head".into(), Bend { turn: [0.0, 20.0, 0.0], ..Default::default() });
        a.keys.push(k);
        assert_eq!(sample(&a, 0.2).bones["Head"].turn, [0.0, 10.0, 0.0]);
    }
}
