//! A 3D stage being shown: its models, lights and movement, with the song's
//! 2D characters standing in it as cutouts.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use funkin_core::camera::GameCamera;

use super::character::{self, Character3d, Player3, Pose3};
use super::format::*;
use super::math::*;
use super::model::{skin_dir, skin_matrix, skin_point, Model};
use super::shapes;
use crate::assets::Assets;
use crate::gfx::three::{Cut, Env, Item, Kind, Light, Mesh, Target, Tex, Three as Draw3, Vert, MAX_LIGHTS};
use crate::gfx::{Gfx, TexId};
use crate::world::World;

fn base(mesh: &Arc<Mesh>, model: Mat4) -> Item {
    Item { mesh: mesh.clone(), model, tex: None, color: [1.0; 4], glow: [0.0; 3], kind: Kind::Lit, lit: 1.0, cutoff: 0.0, blend: false, shadow: true, near: 0.0 }
}

/// A 3D character in its pose, with the line around it.
fn put_figure(items: &mut Vec<Item>, gfx: &Gfx, f: &Figure, d: &Character3d, pose: &Pose3, at: &Mat4, how: &Shown) {
    let l = &f.body;
    let world = l.model.placed(&pose.bones);
    let line = linear(&d.outline_color);
    let thick = d.outline / d.scale.max(0.001);
    for (part, (p, out)) in l.parts.iter().zip(&f.out).enumerate() {
        let prim = &l.model.meshes[p.at.0][p.at.1];
        let Some(mat) = l.model.materials.get(prim.material) else { continue };
        let bones = match p.mesh {
            Some(_) => None,
            None => l.model.nodes[p.node].skin.and_then(|s| l.model.skins.get(s)).map(|s| s.matrices(&world)),
        };
        let faces: Vec<(f32, &Vec<V3>)> = prim.shapes.iter().map(|(k, d)| (pose.faces.get(*k).copied().unwrap_or(0.0), d)).filter(|s| s.0.abs() > 0.001).collect();
        // (Everything ends up in the model's own space.)
        let m = &world[p.node];
        let lined = d.outline > 0.0 && !(mat.blend || how.tint[3] < 0.999);
        let n = prim.pos.len();
        let (mut v, mut o) = (Vec::with_capacity(n), Vec::with_capacity(if lined { n } else { 0 }));
        for i in 0..n {
            let m = bones.as_ref().map_or(*m, |b| skin_matrix(b, prim.joints[i], prim.weights[i]));
            let at = faces.iter().fold(prim.pos[i], |a, (k, d)| add(a, mul(d[i], *k)));
            let c = Vert { pos: m.point(at), nrm: norm(m.dir(prim.nrm[i])), uv: prim.uv[i], color: prim.color[i] };
            if lined {
                o.push(Vert { pos: add(c.pos, mul(norm(m.dir(out[i])), thick)), ..c });
            }
            v.push(c);
        }
        let c = std::array::from_fn(|k| mat.color[k] * how.tint[k]);
        let blend = mat.blend || how.tint[3] < 0.999;
        items.push(Item {
            tex: mat.image.and_then(|i| l.tex.get(i)).cloned(),
            color: c,
            glow: if mat.emissive_image.is_some() { [0.0; 3] } else { mat.emissive },
            kind: if mat.unlit { Kind::Unlit } else { Kind::Lit },
            lit: how.lit,
            cutoff: mat.cutoff,
            blend,
            shadow: how.shadow,
            ..base(&f.mesh(gfx, how.slot, part, false, &v, &prim.idx), *at)
        });
        if lined {
            items.push(Item { color: [line[0], line[1], line[2], 1.0], kind: Kind::Outline, shadow: false, ..base(&f.mesh(gfx, how.slot, part, true, &o, &prim.idx), *at) });
        }
    }
}

/// Where the 2D side thinks the characters' feet are (player, opponent,
/// spectator), and the points its camera goes to for each.
const HOME: [[f64; 2]; 3] = [[989.5, 885.0], [335.0, 885.0], [751.5, 787.0]];
const AIM: [[f64; 2]; 3] = [[900.0, 400.0], [400.0, 400.0], [650.0, 350.0]];

/// The part of the 2D world a cutout shows: this wide and high, with this
/// much of it under the feet.
const CUT: [f32; 2] = [1820.0, 1024.0];
const UNDER: f32 = 90.0;
/// 3D units per 2D pixel.
const UNIT: f32 = 1.0 / 200.0;

pub struct Part {
    node: usize,
    at: (usize, usize),
    /// `None`: bent by bones, so made anew each frame.
    mesh: Option<Arc<Mesh>>,
}

pub struct Loaded {
    pub model: Model,
    parts: Vec<Part>,
    tex: Vec<Tex>,
    stamp: Option<SystemTime>,
}

impl Loaded {
    /// Was the model's file written again since?
    pub fn changed(&self, path: &Path) -> bool {
        let now = stamp(path);
        now.is_some() && now != self.stamp
    }
}

/// A 3D character's file and model.
pub struct Figure {
    pub doc: Character3d,
    pub body: Arc<Loaded>,
    /// Which way each part's corners go for the line around it.
    out: Vec<Vec<V3>>,
    /// Its meshes on each spot, part by part, with the lines around them:
    /// kept, and given new corners each frame.
    kept: RefCell<HashMap<(usize, usize, bool), Arc<Mesh>>>,
}

impl Figure {
    fn mesh(&self, gfx: &Gfx, slot: usize, part: usize, line: bool, v: &[Vert], idx: &[u32]) -> Arc<Mesh> {
        match self.kept.borrow_mut().entry((slot, part, line)) {
            std::collections::hash_map::Entry::Occupied(m) => {
                Draw3::again(gfx, m.get(), v);
                m.get().clone()
            }
            std::collections::hash_map::Entry::Vacant(e) => e.insert(Draw3::moving(gfx, v, idx)).clone(),
        }
    }
}

/// The 3D character editor's character, stood as it is there now.
pub struct Puppet {
    pub figure: Arc<Figure>,
    pub doc: Character3d,
    pub pose: Pose3,
}

/// How a character is shown on its spot.
struct Shown {
    /// Which spot (3: the editor's).
    slot: usize,
    lit: f32,
    shadow: bool,
    tint: [f32; 4],
}

/// What the picture is taken with.
#[derive(Debug, Clone, Copy)]
pub struct Eye {
    pub pos: V3,
    pub look: V3,
    /// In radians, up and down.
    pub fov: f32,
}

impl Eye {
    pub fn of(s: &Shot) -> Self {
        Self { pos: s.pos, look: s.look, fov: s.fov.clamp(5.0, 140.0).to_radians() }
    }
    pub fn view(&self, aspect: f32) -> Mat4 {
        Mat4::perspective(self.fov, aspect, 0.05, 600.0).mul(&Mat4::look_at(self.pos, self.look, [0.0, 1.0, 0.0]))
    }
}

/// The song's camera on its way to one of the stage's.
#[derive(Debug, Clone, Copy)]
struct Trip {
    shot: usize,
    from: Eye,
    /// Where the 2D camera was, and goes.
    start: [f64; 2],
    to: [f64; 2],
    there: bool,
    last: Eye,
}

/// The 2D point that stands for a camera: the player's, opponent's and
/// spectator's, then the others far off to the side.
fn aim(shot: usize) -> [f64; 2] {
    AIM.get(shot).copied().unwrap_or([650.0 + 4000.0 * (shot as f64 - 2.0), 350.0])
}

pub struct Scene {
    trip: Option<Trip>,
    pub doc: Stage3d,
    /// The stage's folder (read through the mods).
    pub dir: PathBuf,
    three: Draw3,
    pub models: HashMap<String, Result<Arc<Loaded>, String>>,
    pictures: HashMap<String, Result<(Tex, f32), String>>,
    /// By shape, and how often its picture repeats.
    shapes: HashMap<(String, u32), Arc<Mesh>>,
    card: Arc<Mesh>,
    flat: Arc<Mesh>,
    cuts: [Option<Cut>; 3],
    figures: HashMap<String, Result<Arc<Figure>, String>>,
    players: [Player3; 3],
    pub puppet: Option<Puppet>,
    /// When the last picture was made, by `time`.
    drawn: f32,
    /// The picture, and the editor's little one of a camera.
    out: [Option<Target>; 2],
    scope: usize,
    pub time: f32,
    beat: i64,
    since: f32,
    beat_len: f32,
}

thread_local! {
    /// The 3D stage editor's stage, as it is now, for its test song.
    static OVERRIDE: RefCell<Option<(String, Stage3d)>> = const { RefCell::new(None) };
}

pub fn set_override(v: Option<(String, Stage3d)>) {
    OVERRIDE.with(|o| *o.borrow_mut() = v);
}

pub fn folder(root: &Path, id: &str) -> PathBuf {
    root.join("stages3d").join(id)
}

/// Every 3D stage there is.
pub fn list(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = funkin_core::vfs::read_dir(&root.join("stages3d"))
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir && funkin_core::vfs::is_file(&e.path.join(FILE)))
        .map(|e| e.name)
        .collect();
    v.sort();
    v
}

pub fn read(root: &Path, id: &str) -> Result<Stage3d, String> {
    Stage3d::parse(&funkin_core::vfs::read_to_string(&folder(root, id).join(FILE)).map_err(|e| e.to_string())?)
}

/// The stage a song plays on: its own, unless a 3D stage asks for the song.
/// A stage from a mod only gets that mod's songs and the game's own.
pub fn for_song(root: &Path, registry: &funkin_core::song::SongRegistry, song: &str, difficulty: &str, stage: &str) -> String {
    if let Some(id) = OVERRIDE.with(|o| o.borrow().as_ref().map(|o| o.0.clone())) {
        return format!("{PREFIX}{id}");
    }
    let from = funkin_core::vfs::from_mod(&registry.rm_song_path(song));
    for id in list(root) {
        if from.is_some() && funkin_core::vfs::from_mod(&folder(root, &id).join(FILE)) != from {
            continue;
        }
        match read(root, &id) {
            Ok(s) if s.wants(song, difficulty) => return format!("{PREFIX}{id}"),
            Ok(_) => {}
            Err(e) => log::warn!("3D stage {id}: {e}"),
        }
    }
    stage.to_owned()
}

/// The cameras a song's 3D stage adds, for the chart editor. (Asked every
/// frame there, so looked up again only now and then.)
pub fn cameras_for(root: &Path, registry: &funkin_core::song::SongRegistry, song: &str, difficulty: &str, stage: &str) -> Vec<String> {
    type Seen = (String, std::time::Instant, Vec<String>);
    thread_local!(static SEEN: RefCell<Option<Seen>> = const { RefCell::new(None) });
    let key = format!("{song}/{difficulty}/{stage}");
    SEEN.with(|s| {
        let mut s = s.borrow_mut();
        if !s.as_ref().is_some_and(|(k, t, _)| *k == key && t.elapsed().as_secs() < 3) {
            let at = for_song(root, registry, song, difficulty, stage);
            let names = at.strip_prefix(PREFIX).and_then(|id| read(root, id).ok()).map(|d| d.cameras.0.into_iter().skip(3).map(|c| c.name).collect()).unwrap_or_default();
            *s = Some((key, std::time::Instant::now(), names));
        }
        s.as_ref().map(|s| s.2.clone()).unwrap_or_default()
    })
}

/// The 2D world a 3D stage's song runs in: the characters and the camera,
/// with no pictures of its own.
fn flat_stage(id: &str, doc: &Stage3d) -> funkin_core::stage::StageData {
    let slot = |i: usize| serde_json::json!({ "zIndex": 100 + i, "position": HOME[i], "rmCameraNode": AIM[i] });
    let more: Vec<_> = doc.cameras.0.iter().enumerate().skip(3).map(|(i, c)| serde_json::json!({ "name": c.name, "x": aim(i)[0], "y": aim(i)[1] })).collect();
    let mut s: funkin_core::stage::StageData = serde_json::from_value(serde_json::json!({
        "name": doc.name, "cameraZoom": 1.0, "rmCameraNodes": more,
        "characters": { "bf": slot(0), "dad": slot(1), "gf": slot(2) }
    }))
    .expect("a flat stage");
    s.id = format!("{PREFIX}{id}");
    s
}

/// The world for `id` (without the `3d:`), its 3D scene inside.
pub fn load_world(gfx: &mut Gfx, assets: &Assets, id: &str, cast: [&str; 3]) -> Result<World, String> {
    let doc = match OVERRIDE.with(|o| o.borrow().as_ref().filter(|o| o.0 == id).map(|o| o.1.clone())) {
        Some(d) => d,
        None => read(assets.root(), id)?,
    };
    Ok(world_of(gfx, assets, id, doc, cast))
}

pub fn world_of(gfx: &mut Gfx, assets: &Assets, id: &str, doc: Stage3d, cast: [&str; 3]) -> World {
    let (mut w, _) = World::from_data(gfx, assets, None, flat_stage(id, &doc), cast[0], cast[1], cast[2]);
    for c in w.chars.iter_mut().flatten() {
        c.actor.scroll = [1.0, 1.0];
        // Dying shows the character alone, in 2D: look at them, not at the
        // point that stands for the 3D camera.
        let mid = c.actor.size().map(|v| v as f64 / 2.0);
        c.death_focus = [0, 1].map(|i| [c.actor.x, c.actor.y][i] as f64 + mid[i] + c.death.camera_offsets[i]);
    }
    let scope = gfx.scope();
    w.scene3d = Some(Box::new(RefCell::new(Scene::new(gfx, folder(assets.root(), id), doc, scope))));
    // One picture now, so its shaders are ready before the song's clock runs.
    if let Some(s) = &w.scene3d {
        let mut s = s.borrow_mut();
        let eye = Eye::of(&s.doc.cameras.0[0]);
        s.render(gfx, Some(&w), &eye, 64, 36, false, false);
        gfx.wait();
    }
    w
}

/// A name from a stage file, kept inside the stage's folder.
fn inside(dir: &Path, file: &str) -> Result<PathBuf, String> {
    let f = file.replace('\\', "/");
    if f.is_empty() || f.starts_with('/') || f.contains(':') || f.split('/').any(|p| p == "..") {
        return Err(format!("\"{file}\" isn't in the stage's folder"));
    }
    Ok(dir.join(f))
}

fn stamp(p: &Path) -> Option<SystemTime> {
    let real = match funkin_core::vfs::from_mod(p) {
        // (The same file inside the mod's folder.)
        Some(m) => m.join(p.components().skip_while(|c| c.as_os_str() != "stages3d" && c.as_os_str() != "characters3d").collect::<PathBuf>()),
        None => p.to_path_buf(),
    };
    std::fs::metadata(real).ok()?.modified().ok()
}

impl Scene {
    pub fn new(gfx: &mut Gfx, dir: PathBuf, doc: Stage3d, scope: usize) -> Self {
        let made = |v: (Vec<Vert>, Vec<u32>)| Draw3::mesh(gfx, &v.0, &v.1);
        let card = made(shapes::card(CUT[0] * UNIT, CUT[1] * UNIT));
        let flat = made(shapes::build("plane"));
        let mut s = Self {
            trip: None,
            doc,
            dir,
            three: Draw3::new(gfx),
            models: HashMap::new(),
            pictures: HashMap::new(),
            shapes: HashMap::new(),
            card,
            flat,
            cuts: [None, None, None],
            figures: HashMap::new(),
            players: Default::default(),
            puppet: None,
            drawn: 0.0,
            out: [None, None],
            scope,
            time: 0.0,
            beat: 0,
            since: 0.0,
            beat_len: 0.6,
        };
        s.load(gfx);
        s
    }

    /// Load what the stage names and isn't loaded yet.
    pub fn load(&mut self, gfx: &Gfx) {
        let want: Vec<(What, String, String, f32)> = self.doc.objects.iter().map(|o| (o.what, o.file.clone(), o.skin.clone(), o.tile)).collect();
        for (what, file, skin, tile) in want {
            match what {
                What::Model if !file.is_empty() => self.model(gfx, &file),
                What::Picture if !file.is_empty() => self.picture(gfx, &file),
                What::Shape => {
                    self.shapes.entry((file.clone(), tile.to_bits())).or_insert_with(|| {
                        let (mut v, i) = shapes::build(&file);
                        v.iter_mut().for_each(|v| v.uv = v.uv.map(|u| u * tile));
                        Draw3::mesh(gfx, &v, &i)
                    });
                    if !skin.is_empty() {
                        self.picture(gfx, &skin);
                    }
                }
                _ => {}
            }
        }
        for i in 0..3 {
            let id = self.doc.spots.get(i).model.clone();
            if !id.is_empty() && !self.figures.contains_key(&id) {
                let r = match self.dir.parent().and_then(|p| p.parent()) {
                    Some(root) => character::read(root, &id).and_then(|doc| self.figure(gfx, &character::folder(root, &id), doc)),
                    None => Err("no folder".into()),
                };
                if let Err(e) = &r {
                    log::warn!("3D character {id}: {e}");
                }
                self.figures.insert(id, r.map(Arc::new));
            }
        }
    }

    /// A 3D character's model, ready to draw.
    pub fn figure(&self, gfx: &Gfx, dir: &Path, doc: Character3d) -> Result<Figure, String> {
        if doc.file.is_empty() {
            return Err("it has no model yet".into());
        }
        let body = self.read_model(gfx, &inside(dir, &doc.file)?)?;
        // Corners at the same place go the same way, so the line has no gaps.
        let out = body
            .parts
            .iter()
            .map(|p| {
                let prim = &body.model.meshes[p.at.0][p.at.1];
                let key = |v: &V3| v.map(|c| (c * 1e5).round() as i64);
                let mut sum: HashMap<[i64; 3], V3> = HashMap::new();
                for (v, n) in prim.pos.iter().zip(&prim.nrm) {
                    let s = sum.entry(key(v)).or_default();
                    *s = add(*s, *n);
                }
                prim.pos.iter().map(|v| norm(sum[&key(v)])).collect()
            })
            .collect();
        Ok(Figure { doc, body: Arc::new(body), out, kept: Default::default() })
    }

    /// Why a spot's 3D character isn't there, if it couldn't be read.
    pub fn figure_error(&self) -> Option<String> {
        self.figures.iter().find_map(|(id, f)| f.as_ref().err().map(|e| format!("3D character {id}: {e}")))
    }

    fn picture(&mut self, gfx: &Gfx, file: &str) {
        if self.pictures.contains_key(file) {
            return;
        }
        let r = inside(&self.dir, file).and_then(|p| funkin_core::vfs::read(&p).map_err(|e| e.to_string())).and_then(|b| image::load_from_memory(&b).map_err(|e| e.to_string())).map(|i| {
            let i = i.to_rgba8();
            (self.three.texture(gfx, &i, false), i.width() as f32 / i.height().max(1) as f32)
        });
        if let Err(e) = &r {
            log::warn!("3D stage: {file}: {e}");
        }
        self.pictures.insert(file.to_owned(), r);
    }

    pub fn model(&mut self, gfx: &Gfx, file: &str) {
        if self.models.contains_key(file) {
            return;
        }
        let r = inside(&self.dir, file).and_then(|p| self.read_model(gfx, &p)).map(Arc::new);
        if let Err(e) = &r {
            log::warn!("3D stage: {file}: {e}");
        }
        self.models.insert(file.to_owned(), r);
    }

    fn read_model(&self, gfx: &Gfx, path: &Path) -> Result<Loaded, String> {
        Model::load(path).map(|m| (m, stamp(path))).map(|(model, stamp)| {
            let mut near = vec![false; model.images.len()];
            for m in model.materials.iter().filter(|m| m.nearest) {
                if let Some(n) = m.image.and_then(|i| near.get_mut(i)) {
                    *n = true;
                }
            }
            let tex = model.images.iter().zip(near).map(|(i, n)| self.three.texture(gfx, i, n)).collect();
            let mut parts = vec![];
            for (n, node) in model.nodes.iter().enumerate() {
                let Some(m) = node.mesh.filter(|&m| m < model.meshes.len()) else { continue };
                for (k, p) in model.meshes[m].iter().enumerate() {
                    let bent = node.skin.is_some() && !p.joints.is_empty();
                    let v: Vec<Vert> = (0..p.pos.len()).map(|i| Vert { pos: p.pos[i], nrm: p.nrm[i], uv: p.uv[i], color: p.color[i] }).collect();
                    parts.push(Part { node: n, at: (m, k), mesh: (!bent).then(|| Draw3::mesh(gfx, &v, &p.idx)) });
                }
            }
            Loaded { model, parts, tex, stamp }
        })
    }

    /// Load models again whose file changed (exported again from Blender).
    pub fn refresh(&mut self, gfx: &Gfx) -> Vec<String> {
        let changed: Vec<String> = self
            .models
            .iter()
            .filter(|(f, m)| {
                let now = inside(&self.dir, f).ok().and_then(|p| stamp(&p));
                now.is_some() && now != m.as_ref().ok().and_then(|m| m.stamp)
            })
            .map(|(f, _)| f.clone())
            .collect();
        for f in &changed {
            let old = self.models.remove(f);
            self.model(gfx, f);
            // Half written still: keep the one there was and look again later.
            if let (Some(Err(_)), Some(Ok(o))) = (self.models.get(f), old) {
                self.models.insert(f.clone(), Ok(o));
            }
        }
        changed
    }

    pub fn update(&mut self, dt: f32, step_ms: f32) {
        self.beat_len = (step_ms * 4.0 / 1000.0).clamp(0.05, 5.0);
        self.time += dt;
        self.since += dt;
    }

    pub fn on_step(&mut self, step: i64) {
        if step.rem_euclid(4) == 0 {
            self.beat = step.div_euclid(4);
            self.since = 0.0;
        }
    }

    fn local(&self, o: &Obj, moving: bool) -> Mat4 {
        let m = &o.motion;
        let (mut pos, mut rot) = (o.pos, o.rot);
        if moving {
            match m.kind {
                Move3::Still => {}
                Move3::Spin => rot[1] += m.speed * self.time + m.start * 360.0,
                Move3::Circle => {
                    let a = m.speed * self.time + m.start * 360.0;
                    pos = add(pos, Mat4::trs([0.0; 3], euler([0.0, a, 0.0]), [1.0; 3]).point([m.size, 0.0, 0.0]));
                    // Forward along the circle.
                    rot[1] += a + if m.speed >= 0.0 { 180.0 } else { 0.0 };
                }
                Move3::Hop => {
                    let t = (self.since / self.beat_len).clamp(0.0, 1.0);
                    if m.every <= 1.0 || (self.beat as f32).rem_euclid(m.every.round()) == 0.0 {
                        pos[1] += m.size * 4.0 * t * (1.0 - t);
                    }
                }
                Move3::Float => pos[1] += ((self.time * m.speed + m.start) * std::f32::consts::TAU).sin() * m.size,
                Move3::Drift => {
                    let w = m.size.abs().max(0.01);
                    pos[0] += (m.speed * self.time + m.start * w).rem_euclid(w) - w / 2.0;
                }
            }
        }
        Mat4::trs(pos, euler(rot), o.scale)
    }

    /// Where an object is, with the folders it's in; `None` when it's hidden.
    pub fn place(&self, o: &Obj, moving: bool) -> (Mat4, bool) {
        let mut m = self.local(o, moving);
        let mut shown = !o.hidden;
        let mut up = o.parent;
        for _ in 0..32 {
            let Some(p) = up.and_then(|id| self.doc.find(id)) else { break };
            m = self.local(p, moving).mul(&m);
            shown &= !p.hidden;
            up = p.parent;
        }
        (m, shown)
    }

    /// The box an object fills before it's placed.
    pub fn bounds(&self, o: &Obj) -> (V3, V3) {
        match o.what {
            What::Model => match self.models.get(&o.file) {
                Some(Ok(m)) => (m.model.min, m.model.max),
                _ => ([-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]),
            },
            What::Shape => match o.file.as_str() {
                "plane" => ([-0.5, -0.01, -0.5], [0.5, 0.01, 0.5]),
                "hill" | "mountain" | "ground" => ([-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]),
                _ => ([-0.5; 3], [0.5; 3]),
            },
            What::Picture => {
                let a = self.pictures.get(&o.file).and_then(|p| p.as_ref().ok()).map_or(1.0, |p| p.1);
                ([-a / 2.0, 0.0, -0.02], [a / 2.0, 1.0, 0.02])
            }
            What::Smoke => ([-0.4, 0.0, -0.4], [0.4, 1.0, 0.4]),
            What::Light | What::Folder => ([-0.18; 3], [0.18; 3]),
        }
    }

    /// How far along a ray it first meets an object.
    pub fn hit(&self, o: &Obj, from: V3, dir: V3) -> Option<f32> {
        let (m, shown) = self.place(o, true);
        if !shown {
            return None;
        }
        let inv = m.inverse();
        let (f, d) = (inv.point(from), inv.dir(dir));
        let (lo, hi) = self.bounds(o);
        // The box first.
        let (mut a, mut b) = (0.0f32, f32::MAX);
        for k in 0..3 {
            if d[k].abs() < 1e-9 {
                if f[k] < lo[k] || f[k] > hi[k] {
                    return None;
                }
            } else {
                let (t0, t1) = ((lo[k] - f[k]) / d[k], (hi[k] - f[k]) / d[k]);
                a = a.max(t0.min(t1));
                b = b.min(t0.max(t1));
            }
        }
        if a > b {
            return None;
        }
        let mut best: Option<f32> = None;
        let mut near = |t: Option<f32>| {
            if let Some(t) = t {
                best = Some(best.map_or(t, |b| b.min(t)));
            }
        };
        match (o.what, self.models.get(&o.file)) {
            (What::Model, Some(Ok(l))) => {
                let pose = l.model.pose(None);
                for p in &l.parts {
                    let prim = &l.model.meshes[p.at.0][p.at.1];
                    if p.mesh.is_none() {
                        // Bones move it about: its box will do.
                        near(Some(a));
                        continue;
                    }
                    for t in prim.idx.chunks_exact(3) {
                        near(ray_triangle(f, d, [0, 1, 2].map(|k| pose[p.node].point(prim.pos[t[k] as usize]))));
                    }
                }
            }
            (What::Shape, _) => {
                let (v, i) = shapes::build(&o.file);
                for t in i.chunks_exact(3) {
                    near(ray_triangle(f, d, [0, 1, 2].map(|k| v[t[k] as usize].pos)));
                }
            }
            _ => near(Some(a)),
        }
        best
    }

    /// How a character's cutout stands: as placed, wherever it's seen from.
    fn stand(&self, i: usize) -> Mat4 {
        let s = self.doc.spots.get(i);
        Mat4::trs(s.pos, euler([0.0, s.turn, 0.0]), [s.scale; 3])
    }

    /// Does a ray hit about where a character stands?
    pub fn hit_stand(&self, i: usize, from: V3, dir: V3) -> Option<f32> {
        let inv = self.stand(i).inverse();
        let (f, d) = (inv.point(from), inv.dir(dir));
        let t = -f[2] / d[2];
        let p = add(f, mul(d, t));
        (t > 0.0 && p[0].abs() < 1.0 && p[1] > -0.1 && p[1] < 2.4).then_some(t)
    }

    /// The song's camera. Songs and scripts move the 2D camera as always; the
    /// 3D one goes from camera to camera at the same pace, and slides when the
    /// 2D one is aimed beside its usual point.
    pub fn song_eye(&mut self, cam: &GameCamera) -> Eye {
        let now = [cam.scroll[0] + cam.view_w / 2.0, cam.scroll[1] + cam.view_h / 2.0];
        let to = cam.aimed_at();
        let far = |a: [f64; 2], b: [f64; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
        let shot = (0..self.doc.cameras.len()).min_by(|a, b| far(aim(*a), to).total_cmp(&far(aim(*b), to))).unwrap_or(0);
        let trip = match self.trip.take() {
            Some(t) if t.shot == shot && (t.there || far(t.to, to) < 0.5) => t,
            // Somewhere new: from what's shown now.
            Some(t) => Trip { shot, from: t.last, start: now, to, there: false, last: t.last },
            None => {
                let e = Eye::of(self.doc.cameras.get(shot));
                Trip { shot, from: e, start: now, to, there: true, last: e }
            }
        };
        let way = [trip.to[0] - trip.start[0], trip.to[1] - trip.start[1]];
        let long = way[0] * way[0] + way[1] * way[1];
        let p = if trip.there || long < 1.0 { 1.0 } else { ((now[0] - trip.start[0]) * way[0] + (now[1] - trip.start[1]) * way[1]) / long };
        let there = trip.there || (p - 1.0).abs() < 1e-3 && cam.settled();
        let end = Eye::of(self.doc.cameras.get(shot));
        let k = p as f32;
        let (mut pos, mut look, fov) = (lerp(trip.from.pos, end.pos, k), lerp(trip.from.look, end.look, k), trip.from.fov + (end.fov - trip.from.fov) * k);
        // Beside its point: slide that way.
        let home = aim(shot);
        let off = |i: usize| if there { now[i] - home[i] } else { p * (trip.to[i] - home[i]) + now[i] - (trip.start[i] + way[i] * p) };
        let slide = [off(0), -off(1)].map(|v| (v as f32 * UNIT).clamp(-4.0, 4.0));
        let side = norm(cross(sub(look, pos), [0.0, 1.0, 0.0]));
        let slide = add(mul(side, slide[0]), [0.0, slide[1], 0.0]);
        pos = add(pos, slide);
        look = add(look, slide);
        self.trip = Some(Trip { there, last: Eye { pos, look, fov }, ..trip });
        let base = cam.stage_zoom.max(0.01);
        let zoom = ((cam.current_zoom / base) * (1.0 + (cam.bop_multiplier - 1.0) * self.doc.bop as f64)).clamp(0.1, 10.0) as f32;
        let fov = 2.0 * ((fov / 2.0).tan() / zoom).atan();
        // Shakes swing the view as far as they'd move the picture.
        let ahead = sub(look, pos);
        let right = norm(cross(ahead, [0.0, 1.0, 0.0]));
        let up = cross(right, norm(ahead));
        let k = 2.0 * len(ahead) * (fov / 2.0).tan() / 720.0;
        look = add(look, add(mul(right, -cam.shake_offset[0] as f32 * k), mul(up, cam.shake_offset[1] as f32 * k)));
        Eye { pos, look, fov }
    }

    /// Draw the scene `w`×`h` big. `edit`: the editor's floor grid; `small`:
    /// into the editor's little picture.
    pub fn render(&mut self, gfx: &mut Gfx, world: Option<&World>, eye: &Eye, w: u32, h: u32, edit: bool, small: bool) -> TexId {
        let doc = &self.doc;
        let back = norm(sub(eye.pos, eye.look));
        let right = norm(cross([0.0, 1.0, 0.0], back));
        let up = cross(back, right);
        let mut items: Vec<Item> = vec![];

        // The surroundings.
        let e = &doc.world;
        let v4 = |c: V3, a: f32| [c[0], c[1], c[2], a];
        let lit = |hex: &str, k: f32| v4(mul(linear(hex), k), 0.0);
        let aspect = w as f32 / h.max(1) as f32;
        let tan = (eye.fov / 2.0).tan();
        let mut env = Env {
            view: eye.view(aspect).0,
            sun_view: Mat4::IDENTITY.0,
            eye: v4(eye.pos, 1.0),
            right: v4(mul(right, tan * aspect), 0.0),
            up: v4(mul(up, tan), 0.0),
            ahead: v4(mul(back, -1.0), 0.0),
            sky_top: lit(&e.sky_top, 1.0),
            sky_mid: lit(&e.sky_middle, 1.0),
            sky_low: lit(&e.sky_bottom, 1.0),
            amb_up: lit(&e.ambient_top, e.ambient),
            amb_down: lit(&e.ambient_bottom, e.ambient),
            fog: v4(linear(&e.fog_color), if e.fog { 1.0 } else { 0.0 }),
            look: [e.fog_start, e.fog_end, e.toon, e.brightness],
            sun_dir: [0.0, -1.0, 0.0, 0.0],
            sun: [0.0; 4],
            counts: [0.0; 4],
            lights: [Light::default(); MAX_LIGHTS],
        };
        let pulse = (1.0 - self.since / self.beat_len).clamp(0.0, 1.0).powi(2);
        let (mut lamps, mut sunny) = (0, false);

        for o in &doc.objects {
            let (m, shown) = self.place(o, true);
            if !shown {
                continue;
            }
            let c = linear(&o.color);
            let color = v4(c, o.alpha);
            match o.what {
                What::Folder => {}
                What::Light => {
                    let Some(l) = &o.light else { continue };
                    let power = l.power * (1.0 + l.beat * pulse);
                    let dir = norm(m.dir([0.0, 0.0, -1.0]));
                    if l.kind == Lamp::Sun {
                        if sunny {
                            continue;
                        }
                        sunny = true;
                        env.sun = v4(mul(c, power), 0.0);
                        env.sun_dir = v4(dir, if l.shadows { 0.85 } else { 0.0 });
                        let r = e.shadow_range.clamp(2.0, 200.0);
                        let mid = mul(add(doc.spots.player.pos, doc.spots.opponent.pos), 0.5);
                        env.sun_view = Mat4::ortho(r, 0.1, r * 6.0).mul(&Mat4::look_at(sub(mid, mul(dir, r * 3.0)), mid, [0.0, 1.0, 0.0])).0;
                    } else if lamps < MAX_LIGHTS {
                        let half = (l.angle / 2.0).clamp(1.0, 89.0).to_radians();
                        env.lights[lamps] = Light {
                            pos: v4(m.pos(), l.range.max(0.01)),
                            color: v4(mul(c, power * 2.0), 0.0),
                            dir: v4(dir, if l.kind == Lamp::Spot { half.cos() } else { -1.0 }),
                            cone: [(half * 0.8).cos(), if l.shadows { 1.0 } else { 0.0 }, 0.0, 0.0],
                        };
                        lamps += 1;
                    }
                }
                What::Shape => {
                    let Some(mesh) = self.shapes.get(&(o.file.clone(), o.tile.to_bits())) else { continue };
                    items.push(Item {
                        tex: self.pictures.get(&o.skin).and_then(|p| p.as_ref().ok()).map(|p| p.0.clone()),
                        color,
                        glow: mul(c, o.glow),
                        blend: o.alpha < 0.999,
                        shadow: o.shadow,
                        ..base(mesh, m)
                    });
                }
                What::Picture => {
                    let Some(Ok((tex, wide))) = self.pictures.get(&o.file) else { continue };
                    let turned = if o.face_camera {
                        let to = sub(eye.pos, m.pos());
                        Mat4::trs(m.pos(), euler([0.0, to[0].atan2(to[2]).to_degrees(), 0.0]), o.scale)
                    } else {
                        m
                    };
                    // The card is as wide as a cutout: back to one unit high.
                    let fit = Mat4::trs([0.0; 3], euler([0.0; 3]), [wide / (CUT[0] * UNIT), 1.0 / (CUT[1] * UNIT), 1.0]);
                    items.push(Item { tex: Some(tex.clone()), color, glow: mul(c, o.glow), blend: true, shadow: o.shadow, ..base(&self.card, turned.mul(&fit)) });
                }
                What::Smoke => {
                    let n = 14;
                    let size = len(m.dir([1.0, 0.0, 0.0]));
                    for i in 0..n {
                        let p = (self.time * 0.09 * o.anim_speed + i as f32 / n as f32).rem_euclid(1.0);
                        let sway = ((i * 7) as f32 + p * 3.0).sin() * 0.16 * p + 0.25 * p * p;
                        let at = m.point([sway, p, ((i * 5) as f32).cos() * 0.1 * p]);
                        let s = size * (0.22 + 0.75 * p);
                        let q = Mat4([v4(mul(right, s), 0.0), v4(mul(back, s), 0.0), v4(mul(up, -s), 0.0), v4(at, 1.0)]);
                        let a = (p * std::f32::consts::PI).sin().powf(0.8) * o.alpha;
                        items.push(Item { color: v4(c, a), kind: Kind::Smoke, blend: true, shadow: false, ..base(&self.flat, q) });
                    }
                }
                What::Model => {
                    let Some(Ok(l)) = self.models.get(&o.file) else { continue };
                    let a = (!o.anim.is_empty()).then(|| l.model.anims.iter().position(|a| a.name == o.anim)).flatten();
                    let pose = l.model.pose(a.map(|a| (a, self.time * o.anim_speed + o.motion.start * l.model.anims[a].length)));
                    for p in &l.parts {
                        let prim = &l.model.meshes[p.at.0][p.at.1];
                        let Some(mat) = l.model.materials.get(prim.material) else { continue };
                        let (mesh, at) = match &p.mesh {
                            Some(k) => (k.clone(), m.mul(&pose[p.node])),
                            None => {
                                let Some(s) = l.model.nodes[p.node].skin.and_then(|s| l.model.skins.get(s)) else { continue };
                                let b = s.matrices(&pose);
                                let v: Vec<Vert> = (0..prim.pos.len())
                                    .map(|i| Vert { pos: skin_point(&b, prim.joints[i], prim.weights[i], prim.pos[i]), nrm: skin_dir(&b, prim.joints[i], prim.weights[i], prim.nrm[i]), uv: prim.uv[i], color: prim.color[i] })
                                    .collect();
                                (Draw3::moving(gfx, &v, &prim.idx), m)
                            }
                        };
                        let k = [mat.color[0] * c[0], mat.color[1] * c[1], mat.color[2] * c[2], mat.color[3] * o.alpha];
                        let shine = if mat.emissive_image.is_some() { [0.0; 3] } else { mat.emissive };
                        items.push(Item {
                            tex: mat.image.and_then(|i| l.tex.get(i)).cloned(),
                            color: k,
                            glow: add(shine, mul([k[0], k[1], k[2]], o.glow)),
                            kind: if mat.unlit { Kind::Unlit } else { Kind::Lit },
                            cutoff: mat.cutoff,
                            blend: mat.blend || o.alpha < 0.999,
                            shadow: o.shadow,
                            ..base(&mesh, at)
                        });
                    }
                }
            }
        }
        env.counts[0] = lamps as f32;

        if let Some(p) = &self.puppet {
            let at = Mat4::trs(p.doc.pos, euler([0.0, p.doc.turn, 0.0]), [p.doc.scale; 3]);
            put_figure(&mut items, gfx, &p.figure, &p.doc, &p.pose, &at, &Shown { slot: 3, lit: 0.6, shadow: true, tint: [1.0; 4] });
        }
        let dt = (self.time - self.drawn).clamp(0.0, 0.25);
        self.drawn = self.time;
        let beat = self.beat as f32 + (self.since / self.beat_len).clamp(0.0, 1.0);

        // The characters, each drawn by the 2D side into a picture of its own.
        for i in 0..3 {
            let Some(c) = world.and_then(|w| w.chars[i].as_ref()) else { continue };
            if !c.actor.visible || c.actor.alpha <= 0.0 {
                continue;
            }
            let s = doc.spots.get(i);
            let feet = [(c.actor.x + c.feet[0]) as f64, (c.actor.y + c.feet[1]) as f64];
            // Moved by a script: along the ground, and up.
            let moved = [(feet[0] - HOME[i][0]) as f32 * UNIT, -(feet[1] - HOME[i][1]) as f32 * UNIT];
            let st = self.stand(i);
            let figure = self.figures.get(&s.model).and_then(|f| f.as_ref().ok()).filter(|f| f.doc.stands_for(&c.id));
            if let Some(f) = figure {
                let (pose, missed) = self.players[i].follow(&s.model, &f.doc, &f.body.model, c.actor.current(), c.actor.clock(), beat, dt);
                let d = &f.doc;
                let at = st.mul(&Mat4::trs(add(d.pos, [moved[0], moved[1], 0.0]), euler([0.0, d.turn, 0.0]), [d.scale; 3]));
                let k = c.actor.color;
                let dark = if missed { [0.30, 0.22, 0.55] } else { [1.0; 3] };
                let tint = [k[0] * dark[0], k[1] * dark[1], k[2] * dark[2], c.actor.alpha];
                put_figure(&mut items, gfx, f, d, &pose, &at, &Shown { slot: i, lit: s.lit, shadow: s.shadow, tint });
            }
            let shade = |items: &mut Vec<Item>| {
                if s.shadow {
                    let at = st.point([moved[0], 0.02, 0.0]);
                    let k = (1.0 - moved[1].max(0.0) * 0.4).clamp(0.2, 1.0) * s.scale;
                    items.push(Item { color: [0.0, 0.0, 0.0, 0.5], kind: Kind::Blob, blend: true, shadow: false, near: 0.1, ..base(&self.flat, Mat4::trs(at, euler([0.0; 3]), [2.2 * k, 1.0, 1.1 * k])) });
                }
            };
            if figure.is_some() {
                shade(&mut items);
                continue;
            }
            let mut cam = GameCamera::new(1280.0 / CUT[0] as f64, 1280.0, 720.0);
            cam.follow_point = [feet[0], feet[1] + UNDER as f64 - CUT[1] as f64 / 2.0];
            cam.snap();
            let cut = self.cuts[i].get_or_insert_with(|| self.three.cut(gfx, CUT[0] as u32, CUT[1] as u32));
            gfx.draw_into(cut, |g| c.actor.draw(g, &cam));
            let m = st.mul(&Mat4::translate([moved[0], moved[1] - UNDER * UNIT, 0.0]));
            items.push(Item { tex: Some(cut.tex.clone()), kind: Kind::Cutout, lit: s.lit, blend: true, shadow: s.shadow, near: 0.35 * s.scale, ..base(&self.card, m) });
            shade(&mut items);
        }
        if edit {
            let at = [eye.pos[0].round(), 0.004, eye.pos[2].round()];
            items.push(Item { kind: Kind::Grid, blend: true, shadow: false, near: 0.03, ..base(&self.flat, Mat4::trs(at, euler([0.0; 3]), [160.0, 1.0, 160.0])) });
        }

        self.three.target(gfx, &mut self.out[small as usize], w, h, self.scope);
        let out = self.out[small as usize].as_mut().expect("a 3D picture");
        self.three.draw(gfx, out, &env, &items);
        out.tex
    }

    /// Draw the song's view over the whole 1280x720 canvas.
    pub fn draw(&mut self, gfx: &mut Gfx, world: &World) {
        let eye = self.song_eye(&world.camera);
        let k = gfx.canvas_scale().min(3.0);
        let (w, h) = ((crate::gfx::VIEW_W * k) as u32, (crate::gfx::VIEW_H * k) as u32);
        let t = self.render(gfx, Some(world), &eye, w, h, false, false);
        gfx.image(t, [0.0, 0.0, w as f32, h as f32], 0.0, 0.0, crate::gfx::VIEW_W, crate::gfx::VIEW_H, crate::gfx::WHITE);
    }
}
