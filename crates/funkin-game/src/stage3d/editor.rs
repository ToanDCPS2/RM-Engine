//! The 3D stage editor: fly around the stage, put models, shapes and lights in
//! it, move them with handles, place the characters and the cameras, and try
//! it with a song. It edits `stages3d/<id>/stage3d.json` and is drawn by the
//! same code songs use. Its screen is in `view.rs`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use funkin_core::song::SongRegistry;
use winit::keyboard::KeyCode;

use super::format::*;
use super::math::*;
use super::scene::{self, Eye};
use crate::assets::Assets;
use crate::gfx::Gfx;
use crate::glass::Glass;
use crate::rm_chart::Backdrop;
use crate::world::World;

pub enum Outcome {
    Quit,
    /// Play a song on the stage as it is in the editor.
    Test(Box<funkin_core::state::PlayRequest>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Sel {
    None,
    Obj(u32),
    /// A character spot, a camera, and the point that camera looks at
    /// (0 player, 1 opponent, 2 spectator).
    Spot(usize),
    Shot(usize),
    Look(usize),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Tool {
    Select,
    Move,
    Turn,
    Scale,
}

#[derive(Debug, Clone)]
pub(super) enum Drag {
    None,
    /// Looking around (right button) or sliding the view (middle).
    Fly { last: (f32, f32) },
    Slide { last: (f32, f32) },
    /// A handle: its axis (3: every way, or the floor), where the grab
    /// started along it, and how the thing was then.
    Handle { axis: usize, from: V3, pos: V3, rot: V3, scale: V3, moved: bool },
}

pub(super) enum Modal {
    None,
    Open { filter: String },
    New { name: String },
    /// Who made a model that was just brought in.
    Credit { file: String, credit: Credit },
    Keys,
    /// Leaving with changes.
    Leave,
}

pub struct Stage3dEditor {
    pub(super) g: Glass,
    pub(super) bg: Option<Backdrop>,
    pub(super) root: PathBuf,
    pub(super) id: String,
    pub(super) doc: Stage3d,
    /// The folder it's saved in.
    pub(super) dir: PathBuf,
    pub(super) dirty: bool,
    pub(super) saved_at: Option<Instant>,
    pub(super) status: Option<(String, f32, bool)>,
    pub(super) undo: Vec<Stage3d>,
    pub(super) redo: Vec<Stage3d>,
    pub(super) world: Option<World>,
    /// The scene needs the document again, or the world its characters.
    changed: bool,
    recast: bool,
    pub(super) sel: Sel,
    pub(super) tool: Tool,
    pub(super) insp: usize,
    pub(super) shelf: usize,
    pub(super) modal: Modal,
    pub(super) drag: Drag,
    pub(super) eye: V3,
    pub(super) yaw: f32,
    pub(super) pitch: f32,
    pub(super) speed: f32,
    /// Looking through one of the stage's cameras.
    pub(super) through: Option<usize>,
    pub(super) grid: bool,
    pub(super) marks: bool,
    pub(super) playing: bool,
    pub(super) snap: f32,
    pub(super) turn_snap: f32,
    pub(super) bpm: f64,
    step: i64,
    step_t: f32,
    pub(super) cast: [String; 3],
    pub(super) chars: Vec<String>,
    pub(super) songs: Vec<String>,
    pub(super) test_song: usize,
    pub(super) stages: Vec<String>,
    /// The 3D characters there are.
    pub(super) figures: Vec<String>,
    /// Models and pictures in the stage's folder.
    pub(super) files: Vec<String>,
    pub(super) clip: Option<Obj>,
    /// How tall each inspector tab's contents were.
    pub(super) insp_h: [f32; 4],
    /// What the inspector changed last: dragging a slider is one undo step.
    last_edit: Option<(String, Instant)>,
    look_t: f32,
    tex_mark: usize,
    pending: Option<String>,
    pub(super) quit: bool,
    music: crate::glass::EditorMusic,
}

/// Files under `dir` a stage can use, as its objects name them.
fn usable(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                todo.push(p);
            } else if p.extension().is_some_and(|x| ["glb", "gltf", "obj", "png", "jpg", "jpeg"].iter().any(|k| x.eq_ignore_ascii_case(k))) {
                if let Ok(r) = p.strip_prefix(dir) {
                    out.push(r.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    out.sort_by_key(|s| s.to_lowercase());
    out
}

pub(super) fn is_model(f: &str) -> bool {
    let f = f.to_lowercase();
    f.ends_with(".glb") || f.ends_with(".gltf") || f.ends_with(".obj")
}

/// A tidy name for an object made from a file.
pub(super) fn title(file: &str) -> String {
    let stem = file.rsplit('/').next().unwrap_or(file).rsplit_once('.').map_or(file, |s| s.0);
    stem.replace(['_', '-'], " ")
}

/// Where a ray meets the plane through `p` facing `n`.
pub(super) fn ray_plane(o: V3, d: V3, p: V3, n: V3) -> Option<V3> {
    let k = dot(d, n);
    if k.abs() < 1e-5 {
        return None;
    }
    let t = dot(sub(p, o), n) / k;
    (t > 0.0).then(|| add(o, mul(d, t)))
}

/// How far along the line `p + t·a` it comes closest to a ray.
pub(super) fn along(o: V3, d: V3, p: V3, a: V3) -> f32 {
    let w = sub(p, o);
    let (b, dd) = (dot(a, d), dot(d, d));
    let den = dot(a, a) * dd - b * b;
    if den.abs() < 1e-6 {
        return 0.0;
    }
    (b * dot(d, w) - dd * dot(a, w)) / den
}

fn snapped(v: f32, s: f32) -> f32 {
    if s > 0.0 {
        (v / s).round() * s
    } else {
        v
    }
}

/// Numbers a person would write, not `0.30000001`.
pub(super) fn tidy(v: V3) -> V3 {
    v.map(|x| (x * 1000.0).round() / 1000.0)
}

impl Stage3dEditor {
    pub fn new(gfx: &mut Gfx, assets: &Assets, registry: &SongRegistry, open: Option<&str>) -> Self {
        let tex_mark = gfx.texture_mark();
        let root = assets.root().to_path_buf();
        let mut chars: Vec<String> = funkin_core::vfs::read_dir(&root.join("characters")).unwrap_or_default().into_iter().filter(|e| funkin_core::vfs::is_file(&e.path.join("character.json"))).map(|e| e.name).collect();
        chars.sort();
        let mut songs = registry.list_song_ids();
        songs.sort();
        let mut ed = Self {
            g: Glass::new(gfx),
            bg: crate::rm_chart::backdrop(gfx, assets),
            stages: scene::list(&root),
            figures: super::character::list(&root),
            dir: root.join("stages3d"),
            root,
            id: String::new(),
            doc: Stage3d::empty(""),
            dirty: false,
            saved_at: None,
            status: None,
            undo: vec![],
            redo: vec![],
            world: None,
            changed: true,
            recast: true,
            sel: Sel::None,
            tool: Tool::Move,
            insp: 0,
            shelf: 0,
            modal: Modal::None,
            drag: Drag::None,
            eye: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            speed: 6.0,
            through: None,
            grid: true,
            marks: true,
            playing: true,
            snap: 0.25,
            turn_snap: 15.0,
            bpm: 100.0,
            step: 0,
            step_t: 0.0,
            cast: ["bf".into(), "dad".into(), "gf".into()],
            chars,
            songs,
            test_song: 0,
            files: vec![],
            clip: None,
            insp_h: [0.0; 4],
            last_edit: None,
            look_t: 0.0,
            tex_mark,
            pending: None,
            quit: false,
            music: Default::default(),
        };
        ed.home();
        match open {
            Some(id) => ed.load(id),
            None => ed.modal = Modal::Open { filter: String::new() },
        }
        ed
    }

    pub fn window_title(&self) -> String {
        format!("RM Engine - 3D Stage Editor - {}{}", self.title(), if self.dirty { " *" } else { "" })
    }

    pub(super) fn title(&self) -> String {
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

    /// Back from a test.
    pub fn resume(&mut self) {
        self.music.yield_audio();
        scene::set_override(None);
        self.focus_lost();
        self.recast = true;
    }

    pub fn close(&mut self, gfx: &mut Gfx, audio: &crate::audio::Audio) {
        self.music.stop(audio);
        scene::set_override(None);
        self.world = None;
        gfx.release_textures(self.tex_mark);
    }

    pub(super) fn flash(&mut self, msg: &str, error: bool) {
        if error {
            log::warn!("3D stage editor: {msg}");
        }
        self.status = Some((msg.to_owned(), if error { 8.0 } else { 4.0 }, error));
    }

    // ------------------------------------------------------------------
    // Files
    // ------------------------------------------------------------------

    fn load(&mut self, id: &str) {
        match scene::read(&self.root, id) {
            Ok(d) => {
                let at = scene::folder(&self.root, id);
                self.dir = funkin_core::vfs::from_mod(&at.join(FILE)).map_or(at, |m| m.join("stages3d").join(id));
                self.opened(id, d);
                self.flash(&format!("Opened {}", self.title()), false);
            }
            Err(e) => self.flash(&format!("Couldn't open {id}: {e}"), true),
        }
    }

    fn opened(&mut self, id: &str, d: Stage3d) {
        self.id = id.to_owned();
        self.doc = d;
        self.undo.clear();
        self.redo.clear();
        self.dirty = false;
        self.saved_at = None;
        self.sel = Sel::None;
        self.modal = Modal::None;
        self.recast = true;
        self.files = usable(&self.dir);
        if let Some(i) = self.doc.songs.first().and_then(|s| self.songs.iter().position(|x| x == s.split('/').next().unwrap_or(s))) {
            self.test_song = i;
        }
        self.home();
    }

    pub(super) fn new_stage(&mut self, name: &str) {
        let id: String = name.trim().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
        if id.is_empty() {
            return;
        }
        if self.stages.iter().any(|s| s.eq_ignore_ascii_case(&id)) {
            self.flash(&format!("There's already a 3D stage called {id}"), true);
            return;
        }
        self.dir = scene::folder(&self.root, &id);
        self.opened(&id, Stage3d::empty(name.trim()));
        self.dirty = true;
        self.flash(&format!("New 3D stage {id}"), false);
    }

    pub(super) fn save(&mut self) {
        if self.id.is_empty() {
            return;
        }
        let done = std::fs::create_dir_all(&self.dir).and_then(|_| std::fs::write(self.dir.join(FILE), self.doc.to_pretty())).and_then(|_| {
            if self.doc.credits.is_empty() && self.doc.uncredited().is_empty() {
                Ok(())
            } else {
                std::fs::write(self.dir.join("CREDITS.txt"), self.doc.credits_text())
            }
        });
        match done {
            Ok(()) => {
                self.dirty = false;
                self.saved_at = Some(Instant::now());
                if !self.stages.contains(&self.id) {
                    self.stages.push(self.id.clone());
                    self.stages.sort();
                }
                let missing = self.doc.uncredited().len();
                let more = if missing > 0 { format!(" - {missing} file(s) still need a credit") } else { String::new() };
                self.flash(&format!("Saved stages3d/{}{more}", self.id), false);
                self.g.sound(crate::glass::UiSound::Notify);
            }
            Err(e) => self.flash(&format!("Couldn't save: {e}"), true),
        }
    }

    pub(super) fn pick_model(&mut self) {
        if let Some(p) = crate::file_dialog::open_dialog("3D models and pictures", &["glb", "gltf", "obj", "png", "jpg"]) {
            self.bring_in(&p);
        }
    }

    pub fn on_file_drop(&mut self, p: PathBuf) {
        self.bring_in(&p);
    }

    /// Copy a model into the stage's folder (with the files it names), add it,
    /// and ask who made it.
    fn bring_in(&mut self, p: &Path) {
        let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
        if self.id.is_empty() {
            return self.flash("Open or make a stage first", true);
        }
        let file = match p.strip_prefix(&self.dir) {
            Ok(r) => r.to_string_lossy().replace('\\', "/"),
            Err(_) => {
                let to = self.dir.join("models");
                let r = std::fs::create_dir_all(&to).map_err(|e| e.to_string()).and_then(|_| {
                    for f in std::iter::once(name.clone()).chain(beside(p)) {
                        let (a, b) = (p.with_file_name(&f), to.join(&f));
                        if b.exists() && std::fs::read(&a).ok() != std::fs::read(&b).ok() {
                            return Err(format!("the stage already has a different {f}"));
                        }
                        if let Some(d) = b.parent() {
                            let _ = std::fs::create_dir_all(d);
                        }
                        std::fs::copy(&a, &b).map_err(|e| format!("{f}: {e}"))?;
                    }
                    Ok(())
                });
                if let Err(e) = r {
                    return self.flash(&format!("Couldn't bring in {name}: {e}"), true);
                }
                format!("models/{name}")
            }
        };
        self.files = usable(&self.dir);
        self.add_file(&file);
        if self.doc.uncredited().contains(&file) {
            self.modal = Modal::Credit { credit: Credit { title: title(&file), files: vec![file.clone()], ..Default::default() }, file };
        }
    }

    // ------------------------------------------------------------------
    // Editing
    // ------------------------------------------------------------------

    pub(super) fn checkpoint(&mut self) {
        self.undo.push(self.doc.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub(super) fn edit(&mut self, f: impl FnOnce(&mut Stage3d)) {
        self.checkpoint();
        f(&mut self.doc);
        self.touch();
    }

    /// A change made in the inspector.
    pub(super) fn commit(&mut self, key: &str, d: Stage3d) {
        let key = format!("{key} {:?}", self.sel);
        if !self.last_edit.as_ref().is_some_and(|(k, t)| *k == key && t.elapsed().as_secs_f32() < 0.8) {
            self.checkpoint();
        }
        self.last_edit = Some((key, Instant::now()));
        self.doc = d;
        self.touch();
    }

    pub(super) fn paste(&mut self) {
        if let Some(mut o) = self.clip.clone() {
            (o.parent, o.pos) = (None, [0.0; 3]);
            self.add(o);
        }
    }

    pub(super) fn touch(&mut self) {
        self.dirty = true;
        self.changed = true;
    }

    pub(super) fn step_undo(&mut self, back: bool) {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some(d) = from.pop() {
            to.push(std::mem::replace(&mut self.doc, d));
            if matches!(self.sel, Sel::Obj(id) if self.doc.find(id).is_none()) {
                self.sel = Sel::None;
            }
            let n = self.doc.cameras.len();
            if matches!(self.sel, Sel::Shot(i) | Sel::Look(i) if i >= n) {
                self.sel = Sel::None;
            }
            self.through = self.through.filter(|i| *i < n);
            self.touch();
        }
    }

    /// In front of the view, on the floor if it's in sight.
    fn drop_point(&self) -> V3 {
        let e = self.view_eye();
        let d = norm(sub(e.look, e.pos));
        let p = ray_plane(e.pos, d, [0.0; 3], [0.0, 1.0, 0.0]).filter(|p| len(sub(*p, e.pos)) < 14.0).unwrap_or_else(|| add(e.pos, mul(d, 8.0)));
        tidy(p.map(|v| snapped(v, self.snap)))
    }

    pub(super) fn add(&mut self, mut o: Obj) {
        o.id = self.doc.next_id();
        if o.pos == [0.0; 3] {
            o.pos = self.drop_point();
        }
        let id = o.id;
        self.edit(|d| d.objects.push(o));
        self.sel = Sel::Obj(id);
        self.insp = 0;
    }

    pub(super) fn add_file(&mut self, file: &str) {
        let mut o = Obj::new(0, if is_model(file) { What::Model } else { What::Picture }, &title(file));
        o.file = file.to_owned();
        self.add(o);
    }

    pub(super) fn add_shape(&mut self, shape: &str) {
        let mut o = Obj::new(0, What::Shape, shape);
        o.file = shape.to_owned();
        o.color = "#b8c0c8".into();
        let p = self.drop_point();
        o.pos = if matches!(shape, "box" | "sphere" | "cylinder" | "cone") { add(p, [0.0, 0.5, 0.0]) } else { p };
        o.scale = match shape {
            "hill" => [6.0, 1.5, 6.0],
            "mountain" => [20.0, 9.0, 20.0],
            "ground" => [60.0, 1.5, 60.0],
            "plane" => [4.0, 1.0, 4.0],
            _ => [1.0; 3],
        };
        self.add(o);
    }

    pub(super) fn add_light(&mut self, kind: Lamp) {
        let (name, power, y) = match kind {
            Lamp::Sun => ("Sun", 1.1, 8.0),
            Lamp::Point => ("Point light", 1.5, 2.5),
            Lamp::Spot => ("Spot light", 3.0, 5.0),
        };
        let mut o = Obj::new(0, What::Light, name);
        o.light = Some(LightDef { kind, power, ..Default::default() });
        o.rot = if kind == Lamp::Point { [0.0; 3] } else { [-60.0, 0.0, 0.0] };
        o.color = "#ffe9c4".into();
        let p = self.drop_point();
        o.pos = [p[0], y, p[2]];
        self.add(o);
    }

    pub(super) fn add_other(&mut self, what: What) {
        let mut o = Obj::new(0, what, if what == What::Smoke { "Smoke" } else { "Folder" });
        if what == What::Smoke {
            o.scale = [3.0, 6.0, 3.0];
            o.color = "#55504c".into();
            o.alpha = 0.6;
        }
        self.add(o);
    }

    /// An object and everything in it.
    fn family(&self, id: u32) -> Vec<u32> {
        let mut out = vec![id];
        let mut i = 0;
        while i < out.len() {
            out.extend(self.doc.objects.iter().filter(|o| o.parent == Some(out[i]) && !out.contains(&o.id)).map(|o| o.id).collect::<Vec<_>>());
            i += 1;
        }
        out
    }

    pub(super) fn add_camera(&mut self) {
        let e = self.view_eye();
        let mut n = 1;
        while self.doc.cameras.0.iter().any(|c| c.name == format!("camera{n}")) {
            n += 1;
        }
        let look = tidy(add(e.pos, mul(norm(sub(e.look, e.pos)), 6.0)));
        self.edit(|d| d.cameras.0.push(Shot { name: format!("camera{n}"), pos: tidy(e.pos), look, fov: 40.0 }));
        // Step back, so it's in sight.
        self.eye = sub(self.eye, mul(self.ahead(), 3.0));
        self.sel = Sel::Shot(self.doc.cameras.len() - 1);
        self.insp = 0;
        self.flash("A new camera where you were looking from. Charts and scripts can use it by name", false);
    }

    pub(super) fn delete(&mut self) {
        if let Sel::Shot(i) | Sel::Look(i) = self.sel {
            if i < 3 {
                return self.flash("Songs need this camera: it can be moved, not deleted", true);
            }
            self.free();
            self.edit(|d| {
                d.cameras.0.remove(i);
            });
            self.sel = Sel::None;
        }
        if let Sel::Obj(id) = self.sel {
            let gone = self.family(id);
            self.edit(|d| d.objects.retain(|o| !gone.contains(&o.id)));
            self.sel = Sel::None;
        }
    }

    pub(super) fn duplicate(&mut self) {
        if let Sel::Shot(_) = self.sel {
            return self.add_camera();
        }
        let Sel::Obj(id) = self.sel else { return };
        let all = self.family(id);
        let mut next = self.doc.next_id();
        let ids: Vec<(u32, u32)> = all
            .iter()
            .map(|&o| {
                next += 1;
                (o, next - 1)
            })
            .collect();
        let copies: Vec<Obj> = all
            .iter()
            .filter_map(|&o| {
                let mut c = self.doc.find(o)?.clone();
                let new = |i: u32| ids.iter().find(|x| x.0 == i).map(|x| x.1);
                c.id = new(o)?;
                if o == id {
                    c.pos[0] += if self.snap > 0.0 { self.snap.max(0.5) } else { 0.5 };
                } else {
                    c.parent = c.parent.and_then(new);
                }
                Some(c)
            })
            .collect();
        let first = ids[0].1;
        self.edit(|d| d.objects.extend(copies));
        self.sel = Sel::Obj(first);
    }

    /// Put the selected object in a new folder of its own.
    pub(super) fn group(&mut self) {
        let Sel::Obj(id) = self.sel else { return };
        let Some(o) = self.doc.find(id) else { return };
        let mut f = Obj::new(self.doc.next_id(), What::Folder, "Folder");
        (f.parent, f.pos) = (o.parent, o.pos);
        let fid = f.id;
        self.edit(|d| {
            d.objects.push(f);
            if let Some(o) = d.find_mut(id) {
                o.parent = Some(fid);
                o.pos = [0.0; 3];
            }
        });
        self.sel = Sel::Obj(fid);
    }

    /// Move an object to another folder without it moving in the stage
    /// (turned or stretched folders: as near as it gets).
    pub(super) fn set_parent(&mut self, id: u32, to: Option<u32>) {
        if to.is_some_and(|t| self.family(id).contains(&t)) {
            return self.flash("A folder can't go inside itself", true);
        }
        let Some(at) = self.pos_of(Sel::Obj(id)) else { return };
        self.edit(|d| {
            if let Some(o) = d.find_mut(id) {
                o.parent = to;
            }
        });
        self.sync_doc();
        let p = self.parent_matrix(id).inverse().point(at);
        if let Some(o) = self.doc.find_mut(id) {
            o.pos = tidy(p);
        }
        self.touch();
    }

    fn sync_doc(&mut self) {
        if let Some(s) = self.world.as_ref().and_then(|w| w.scene3d.as_ref()) {
            s.borrow_mut().doc = self.doc.clone();
        }
    }

    pub(super) fn parent_matrix(&self, id: u32) -> Mat4 {
        let up = self.doc.find(id).and_then(|o| o.parent).and_then(|p| self.doc.find(p));
        match (up, self.world.as_ref().and_then(|w| w.scene3d.as_ref())) {
            (Some(p), Some(s)) => s.borrow().place(p, false).0,
            _ => Mat4::IDENTITY,
        }
    }

    /// Where a thing is in the stage (not counting its movement).
    pub(super) fn pos_of(&self, s: Sel) -> Option<V3> {
        Some(match s {
            Sel::None => return None,
            Sel::Obj(id) => self.parent_matrix(id).point(self.doc.find(id)?.pos),
            Sel::Spot(i) => self.doc.spots.get(i).pos,
            Sel::Shot(i) => self.doc.cameras.get(i).pos,
            Sel::Look(i) => self.doc.cameras.get(i).look,
        })
    }

    pub(super) fn set_pos(&mut self, s: Sel, p: V3) {
        let p = match s {
            Sel::Obj(id) => self.parent_matrix(id).inverse().point(p),
            _ => p,
        };
        let p = tidy(p);
        match s {
            Sel::None => {}
            Sel::Obj(id) => {
                if let Some(o) = self.doc.find_mut(id) {
                    o.pos = p;
                }
            }
            Sel::Spot(i) => self.doc.spots.get_mut(i).pos = p,
            // It keeps looking the same way.
            Sel::Shot(i) => {
                let c = self.doc.cameras.get_mut(i);
                c.look = tidy(add(c.look, sub(p, c.pos)));
                c.pos = p;
            }
            Sel::Look(i) => self.doc.cameras.get_mut(i).look = p,
        }
        self.touch();
    }

    /// Stand the selected object on the floor.
    pub(super) fn to_floor(&mut self) {
        let (Sel::Obj(id), Some(at)) = (self.sel, self.pos_of(self.sel)) else { return };
        let Some(low) = self.box_of(id).map(|b| b.iter().map(|p| p[1]).fold(f32::MAX, f32::min)) else { return };
        self.checkpoint();
        self.set_pos(self.sel, [at[0], at[1] - low, at[2]]);
    }

    /// The corners of the box around an object.
    pub(super) fn box_of(&self, id: u32) -> Option<[V3; 8]> {
        let o = self.doc.find(id)?;
        let s = self.world.as_ref()?.scene3d.as_ref()?.borrow();
        let ((lo, hi), (m, _)) = (s.bounds(o), s.place(o, self.playing));
        Some(std::array::from_fn(|i| m.point([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }])))
    }

    // ------------------------------------------------------------------
    // The view
    // ------------------------------------------------------------------

    pub(super) fn home(&mut self) {
        let s = self.doc.cameras.get(2).clone();
        let d = norm(sub(s.look, s.pos));
        self.through = None;
        self.eye = add(s.pos, add(mul(d, -2.0), [0.0, 0.8, 0.0]));
        self.aim(s.look);
    }

    fn aim(&mut self, at: V3) {
        let d = norm(sub(at, self.eye));
        self.yaw = (-d[0]).atan2(-d[2]);
        self.pitch = d[1].clamp(-0.999, 0.999).asin();
    }

    pub(super) fn ahead(&self) -> V3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        [-sy * cp, sp, -cy * cp]
    }

    pub(super) fn view_eye(&self) -> Eye {
        match self.through {
            Some(i) => Eye::of(self.doc.cameras.get(i)),
            None => Eye { pos: self.eye, look: add(self.eye, self.ahead()), fov: 55f32.to_radians() },
        }
    }

    /// Leave a stage camera, staying where it was.
    pub(super) fn free(&mut self) {
        if let Some(i) = self.through.take() {
            let c = self.doc.cameras.get(i).clone();
            self.eye = c.pos;
            self.aim(c.look);
        }
    }

    /// Bring what's selected into view.
    pub(super) fn focus(&mut self) {
        let Some(at) = self.pos_of(self.sel) else { return self.home() };
        self.free();
        let (mid, size) = match self.sel {
            Sel::Obj(id) => match self.box_of(id) {
                Some(b) => {
                    let mid = mul(b.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / 8.0);
                    (mid, b.iter().map(|p| len(sub(*p, mid))).fold(0.0, f32::max))
                }
                None => (at, 1.0),
            },
            Sel::Spot(_) => (add(at, [0.0, 1.0, 0.0]), 1.4),
            _ => (at, 1.0),
        };
        self.eye = sub(mid, mul(self.ahead(), (size * 2.4).clamp(1.5, 80.0)));
    }

    /// Point the camera of a character at what the view shows now.
    pub(super) fn shot_from_view(&mut self, i: usize) {
        let (e, reach) = (self.view_eye(), len(sub(self.doc.cameras.get(i).look, self.doc.cameras.get(i).pos)).max(1.0));
        let look = tidy(add(e.pos, mul(norm(sub(e.look, e.pos)), reach)));
        self.edit(|d| {
            let c = d.cameras.get_mut(i);
            (c.pos, c.look) = (tidy(e.pos), look);
        });
        self.flash(&format!("The {} camera now looks from here", self.doc.cameras.get(i).name), false);
    }

    // ------------------------------------------------------------------
    // The frame
    // ------------------------------------------------------------------

    pub(super) fn test(&mut self) -> Option<Outcome> {
        let Some(song) = self.songs.get(self.test_song).cloned() else {
            self.flash("No songs to test with", true);
            return None;
        };
        if self.id.is_empty() {
            return None;
        }
        // (On the difficulty the stage is for, if it names one.)
        let difficulty = self.doc.songs.iter().filter_map(|s| s.split_once('/')).find(|s| s.0 == song).map_or("normal", |s| s.1).to_owned();
        scene::set_override(Some((self.id.clone(), self.doc.clone())));
        Some(Outcome::Test(Box::new(funkin_core::state::PlayRequest {
            song_id: song,
            difficulty,
            variation: "default".into(),
            playlist: vec![],
            is_story: false,
            level_id: None,
            instrumental: None,
        })))
    }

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
        if self.recast {
            self.recast = false;
            self.changed = false;
            let time = self.world.as_ref().and_then(|w| w.scene3d.as_ref()).map(|s| s.borrow().time);
            let c = self.cast.clone();
            let w = gfx.with_scope(self.tex_mark, |g| scene::world_of(g, assets, &self.id, self.doc.clone(), [&c[0], &c[1], &c[2]]));
            if let (Some(t), Some(s)) = (time, &w.scene3d) {
                s.borrow_mut().time = t;
            }
            self.world = Some(w);
        }
        if let Some(w) = &mut self.world {
            let mut said = vec![];
            if let Some(s) = &w.scene3d {
                let mut s = s.borrow_mut();
                if std::mem::take(&mut self.changed) {
                    s.doc = self.doc.clone();
                    s.load(gfx);
                }
                self.look_t += dt;
                if self.look_t > 1.0 {
                    self.look_t = 0.0;
                    said = s.refresh(gfx);
                }
            }
            let step_s = 15.0 / self.bpm.clamp(20.0, 400.0) as f32;
            if self.playing {
                self.step_t += dt;
                while self.step_t >= step_s {
                    self.step_t -= step_s;
                    self.step += 1;
                    w.on_step(self.step);
                }
                w.update(dt as f64, (step_s * 1000.0) as f64, [false; 3], false);
            }
            if !said.is_empty() {
                self.flash(&format!("Loaded {} again: the file changed", said.join(", ")), false);
            }
        }
        gfx.begin([0.08, 0.05, 0.16, 1.0]);
        let out = self.draw_all(gfx, dt);
        let out = out.or_else(|| self.keys());
        self.g.finish(gfx, dt);
        self.g.play_sounds(audio);
        if matches!(out, Some(Outcome::Test(_))) {
            self.music.stop(audio);
        } else {
            self.music.update(audio, assets, dt, false);
        }
        if std::mem::take(&mut self.quit) {
            return Some(Outcome::Quit);
        }
        out
    }

    pub(super) fn recast(&mut self, i: usize, id: &str) {
        self.cast[i] = id.to_owned();
        self.recast = true;
    }

    pub(super) fn open(&mut self, id: &str) {
        self.pending = Some(id.to_owned());
    }

    pub(super) fn leave(&mut self) {
        if self.dirty {
            self.modal = Modal::Leave;
        } else {
            self.quit = true;
        }
    }

    fn keys(&mut self) -> Option<Outcome> {
        if self.g.typing() {
            return None;
        }
        let keys = self.g.input.keys.clone();
        let (ctrl, shift) = (self.g.input.ctrl, self.g.input.shift);
        if self.g.overlay_open() {
            if keys.contains(&KeyCode::Escape) {
                self.g.close_overlay();
            }
            return None;
        }
        if !matches!(self.modal, Modal::None) {
            if keys.contains(&KeyCode::Escape) && (!matches!(self.modal, Modal::Open { .. } | Modal::New { .. }) || !self.id.is_empty()) {
                self.modal = Modal::None;
            }
            return None;
        }
        // While flying the letters fly.
        if matches!(self.drag, Drag::Fly { .. }) {
            return None;
        }
        for k in keys {
            match k {
                KeyCode::Enter | KeyCode::NumpadEnter => return self.test(),
                KeyCode::KeyS if ctrl => self.save(),
                KeyCode::KeyZ if ctrl => self.step_undo(!shift),
                KeyCode::KeyY if ctrl => self.step_undo(false),
                KeyCode::KeyD if ctrl => self.duplicate(),
                KeyCode::KeyG if ctrl => self.group(),
                KeyCode::KeyO if ctrl => self.modal = Modal::Open { filter: String::new() },
                KeyCode::KeyC if ctrl => {
                    if let Sel::Obj(id) = self.sel {
                        self.clip = self.doc.find(id).cloned();
                    }
                }
                KeyCode::KeyV if ctrl => self.paste(),
                _ if ctrl => {}
                KeyCode::Digit1 => self.tool = Tool::Select,
                KeyCode::Digit2 => self.tool = Tool::Move,
                KeyCode::Digit3 => self.tool = Tool::Scale,
                KeyCode::Digit4 => self.tool = Tool::Turn,
                KeyCode::KeyF => self.focus(),
                KeyCode::KeyG => self.grid = !self.grid,
                KeyCode::KeyP => self.playing = !self.playing,
                KeyCode::End => self.to_floor(),
                KeyCode::Home => self.home(),
                KeyCode::Delete | KeyCode::Backspace => self.delete(),
                KeyCode::Escape => self.sel = Sel::None,
                KeyCode::F1 => self.modal = Modal::Keys,
                _ => {}
            }
        }
        None
    }

    /// What a ray from the view meets first.
    pub(super) fn pick(&self, from: V3, dir: V3) -> Sel {
        let Some(w) = &self.world else { return Sel::None };
        let Some(s) = &w.scene3d else { return Sel::None };
        let s = s.borrow();
        let mut best = (f32::MAX, Sel::None);
        for o in &self.doc.objects {
            // (Lamps and folders are picked by their marks.)
            if o.locked || matches!(o.what, What::Light | What::Folder) {
                continue;
            }
            if let Some(t) = s.hit(o, from, dir).filter(|t| *t < best.0) {
                best = (t, Sel::Obj(o.id));
            }
        }
        for i in 0..3 {
            if w.chars[i].is_some() {
                if let Some(t) = s.hit_stand(i, from, dir).filter(|t| *t < best.0) {
                    best = (t, Sel::Spot(i));
                }
            }
        }
        // A thing in a folder picks the folder first, then (picked again) itself.
        if let Sel::Obj(id) = best.1 {
            let mut chain = vec![id];
            while let Some(p) = chain.last().and_then(|&i| self.doc.find(i)).and_then(|o| o.parent).filter(|p| !chain.contains(p)) {
                chain.push(p);
            }
            if let Sel::Obj(cur) = self.sel {
                if let Some(at) = chain.iter().position(|&c| c == cur) {
                    return Sel::Obj(chain[at.saturating_sub(1)]);
                }
            }
            return Sel::Obj(chain[chain.len() - 1]);
        }
        best.1
    }

    /// The axes a handle moves along or turns about, in the stage.
    pub(super) fn axes(&self) -> [V3; 3] {
        let plain = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        if let (Sel::Shot(i), Tool::Turn) = (self.sel, self.tool) {
            let c = self.doc.cameras.get(i);
            return [norm(cross(sub(c.look, c.pos), plain[1])), plain[1], plain[2]];
        }
        let Sel::Obj(id) = self.sel else { return plain };
        let Some(o) = self.doc.find(id) else { return plain };
        let up = self.parent_matrix(id);
        match self.tool {
            Tool::Move | Tool::Select => plain,
            // Each ring changes one of its three angles.
            Tool::Turn => {
                let y = euler([0.0, o.rot[1], 0.0]);
                let turn = |q: Quat, a: V3| norm(up.dir(Mat4::trs([0.0; 3], q, [1.0; 3]).point(a)));
                [turn(euler([0.0, o.rot[1], o.rot[2]]), plain[0]), norm(up.dir(plain[1])), turn(y, plain[2])]
            }
            Tool::Scale => plain.map(|a| norm(up.dir(Mat4::trs([0.0; 3], euler(o.rot), [1.0; 3]).point(a)))),
        }
    }

    /// Start dragging handle `axis` with the mouse ray `o`, `d`.
    pub(super) fn grab(&mut self, axis: usize, o: V3, d: V3) {
        let Some(pos) = self.pos_of(self.sel) else { return };
        let Some(from) = self.grip(axis, pos, o, d) else { return };
        let (rot, scale) = match self.sel {
            Sel::Obj(id) => self.doc.find(id).map_or(([0.0; 3], [1.0; 3]), |o| (o.rot, o.scale)),
            Sel::Spot(i) => ([0.0, self.doc.spots.get(i).turn, 0.0], [self.doc.spots.get(i).scale; 3]),
            // (A camera's: the way it looks.)
            Sel::Shot(i) => ([0.0; 3], sub(self.doc.cameras.get(i).look, pos)),
            _ => ([0.0; 3], [1.0; 3]),
        };
        self.checkpoint();
        self.drag = Drag::Handle { axis, from, pos, rot, scale, moved: false };
    }

    /// Where the mouse is on a handle: along its line, or on its plane.
    fn grip(&self, axis: usize, pos: V3, o: V3, d: V3) -> Option<V3> {
        match self.tool {
            Tool::Turn => ray_plane(o, d, pos, self.axes()[axis.min(2)]),
            _ if axis < 3 => {
                let a = self.axes()[axis];
                Some(add(pos, mul(a, along(o, d, pos, a))))
            }
            Tool::Scale => {
                let e = self.view_eye();
                ray_plane(o, d, pos, norm(sub(e.look, e.pos)))
            }
            _ => ray_plane(o, d, pos, [0.0, 1.0, 0.0]),
        }
    }

    pub(super) fn drag_handle(&mut self, o: V3, d: V3) {
        let Drag::Handle { axis, from, pos, rot, scale, moved } = self.drag.clone() else { return };
        let Some(now) = self.grip(axis, pos, o, d) else { return };
        let delta = sub(now, from);
        if !moved && len(delta) < 1e-3 {
            return;
        }
        self.drag = Drag::Handle { axis, from, pos, rot, scale, moved: true };
        let snap = if self.g.input.alt { 0.0 } else { self.snap };
        match self.tool {
            Tool::Move | Tool::Select => {
                let mut p = add(pos, delta);
                for k in 0..3 {
                    // Only the way it's being pulled.
                    if (axis < 3 && k == axis) || (axis == 3 && k != 1) {
                        p[k] = snapped(p[k], snap);
                    }
                }
                self.set_pos(self.sel, p);
            }
            Tool::Turn => {
                let a = self.axes()[axis.min(2)];
                let (u, v) = (sub(from, pos), sub(now, pos));
                let deg = dot(cross(u, v), a).atan2(dot(u, v)).to_degrees();
                let k = axis.min(2);
                let new = snapped(rot[k] + deg, if self.g.input.alt { 0.0 } else { self.turn_snap });
                let new = (new + 180.0).rem_euclid(360.0) - 180.0;
                match self.sel {
                    Sel::Obj(id) => {
                        if let Some(o) = self.doc.find_mut(id) {
                            o.rot[k] = tidy([new; 3])[0];
                        }
                    }
                    Sel::Spot(i) => self.doc.spots.get_mut(i).turn = new,
                    Sel::Shot(i) => {
                        let r = Mat4::trs([0.0; 3], axis_angle(a, new.to_radians()), [1.0; 3]).point(scale);
                        // (Straight up or down it couldn't tell which way is up.)
                        if norm(r)[1].abs() < 0.995 {
                            self.doc.cameras.get_mut(i).look = tidy(add(pos, r));
                        }
                    }
                    _ => {}
                }
                self.touch();
            }
            Tool::Scale => {
                let e = self.view_eye();
                let reach = (len(sub(pos, e.pos)) * 0.16).max(0.05);
                let k = if axis < 3 {
                    dot(delta, self.axes()[axis]) / reach
                } else {
                    let right = norm(cross(sub(e.look, e.pos), [0.0, 1.0, 0.0]));
                    (dot(delta, right) + delta[1]) / reach
                };
                let k = (1.0 + k).max(0.02);
                let new: V3 = std::array::from_fn(|i| if axis == 3 || axis == i { scale[i] * k } else { scale[i] });
                match self.sel {
                    Sel::Obj(id) => {
                        if let Some(o) = self.doc.find_mut(id) {
                            o.scale = tidy(new).map(|v| if v.abs() < 0.001 { 0.001 } else { v });
                        }
                    }
                    Sel::Spot(i) => self.doc.spots.get_mut(i).scale = tidy(new)[axis.min(2)].clamp(0.05, 20.0),
                    _ => {}
                }
                self.touch();
            }
        }
    }

    pub(super) fn drop_handle(&mut self) {
        // A drag that changed nothing (too short for the snap) is no step.
        if matches!(self.drag, Drag::Handle { .. }) && self.undo.last() == Some(&self.doc) {
            self.undo.pop();
        }
        self.drag = Drag::None;
    }
}

/// The files a `.gltf` or `.obj` names, beside it.
pub(super) fn beside(p: &Path) -> Vec<String> {
    let text = |p: &Path| std::fs::read_to_string(p).unwrap_or_default();
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut out: Vec<String> = vec![];
    match ext.as_str() {
        "gltf" => {
            let v: serde_json::Value = serde_json::from_str(&text(p)).unwrap_or_default();
            for k in ["buffers", "images"] {
                for b in v.get(k).and_then(|b| b.as_array()).into_iter().flatten() {
                    out.extend(b.get("uri").and_then(|u| u.as_str()).filter(|u| !u.starts_with("data:")).map(|u| u.replace("%20", " ")));
                }
            }
        }
        "obj" => {
            for l in text(p).lines().filter_map(|l| l.trim().strip_prefix("mtllib ")) {
                let l = l.trim().to_owned();
                out.extend(text(&p.with_file_name(&l)).lines().filter_map(|t| t.trim().strip_prefix("map_Kd ")).map(|t| t.trim().to_owned()));
                out.push(l);
            }
        }
        _ => {}
    }
    out.retain(|f| !f.contains("..") && !f.contains(':') && !f.starts_with(['/', '\\']) && p.with_file_name(f).is_file());
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles() {
        // Straight down on the x axis at x = 3.
        assert!((along([3.0, 5.0, 0.0], [0.0, -1.0, 0.0], [0.0; 3], [1.0, 0.0, 0.0]) - 3.0).abs() < 1e-4);
        assert_eq!(ray_plane([1.0, 2.0, 3.0], [0.0, -1.0, 0.0], [0.0; 3], [0.0, 1.0, 0.0]), Some([1.0, 0.0, 3.0]));
        assert_eq!(snapped(0.37, 0.25), 0.25);
        assert_eq!(snapped(0.37, 0.0), 0.37);
        assert_eq!(title("models/oil_drum-red.glb"), "oil drum red");
    }
}
