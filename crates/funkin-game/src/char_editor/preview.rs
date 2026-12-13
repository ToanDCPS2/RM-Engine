//! The character editor's live preview: the character on the main stage,
//! built from the document being edited, plus the atlas facts the panels
//! need (the prefixes an image has) and the health icon.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use funkin_core::camera::GameCamera;
use funkin_core::chardoc::CharDoc;
use funkin_core::stage::{AnimationData, StageCharacter};

use crate::actor::{Actor, Pose};
use crate::assets::Assets;
use crate::gfx::Gfx;
use crate::health_icon::{HealthIcon, IconData};

/// Which stage slot the character stands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Opponent,
    Player,
    Girlfriend,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Opponent, Role::Player, Role::Girlfriend];

    pub fn label(self) -> &'static str {
        match self {
            Role::Opponent => "Opponent (left)",
            Role::Player => "Player (right)",
            Role::Girlfriend => "Girlfriend (middle)",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Role::Opponent => "opponent",
            Role::Player => "player",
            Role::Girlfriend => "girlfriend",
        }
    }

    pub fn from_key(k: &str) -> Self {
        match k {
            "player" => Role::Player,
            "girlfriend" => Role::Girlfriend,
            _ => Role::Opponent,
        }
    }
}

/// One choosable prefix of an image: what to type, its frame count, and
/// whether it is an Animate symbol (else a Sparrow prefix or frame label).
#[derive(Debug, Clone)]
pub struct PrefixInfo {
    pub prefix: String,
    pub frames: usize,
    pub symbol: bool,
}

/// Where an image key's files are: the source's own folder first (a mod or
/// a Psych mod), then the game with its enabled mods.
pub fn image_file(assets: &Assets, image_root: Option<&Path>, spec: &str, ext: &str) -> Option<PathBuf> {
    if let Some(root) = image_root {
        let local = Assets::new(root);
        let p = local.level_image(spec, None, ext);
        if funkin_core::vfs::exists(&p) {
            return Some(p);
        }
    }
    let p = assets.level_image(spec, None, ext);
    funkin_core::vfs::exists(&p).then_some(p)
}

/// The prefixes of a Sparrow / packer sheet: frame names without their
/// trailing frame number, in sheet order, with frame counts.
pub fn sheet_prefixes(frames: &[crate::gfx::atlas::Frame]) -> Vec<PrefixInfo> {
    let mut out: Vec<PrefixInfo> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    for f in frames {
        let p = f.name.trim_end_matches(|c: char| c.is_ascii_digit()).to_owned();
        match at.get(&p) {
            Some(&i) => out[i].frames += 1,
            None => {
                at.insert(p.clone(), out.len());
                out.push(PrefixInfo { prefix: p, frames: 1, symbol: false });
            }
        }
    }
    out
}

pub struct Preview {
    pub actor: Option<Actor>,
    /// Why the character couldn't be shown.
    pub error: Option<String>,
    key: String,
    prefix_key: String,
    /// By image key ("" = the main image).
    pub prefixes: HashMap<String, Vec<PrefixInfo>>,
    /// Images that weren't found (by key).
    pub missing_images: Vec<String>,
    stage: Vec<Actor>,
    slots: [StageCharacter; 3],
    /// Zoom and the world point at the centre of the view.
    pub zoom: f32,
    pub center: [f32; 2],
    /// Show the view fitted to the character on the next sync.
    pub refit: bool,
    pub icon: Option<HealthIcon>,
    icon_key: String,
    pub icon_missing: bool,
    /// The animation shown, and whether time stands still.
    pub anim: String,
    pub paused: bool,
}

fn slot(x: f64, y: f64, cam: [f64; 2]) -> StageCharacter {
    StageCharacter { z_index: 0, position: [x, y], camera_offsets: cam, scale: 1.0, scroll: [1.0, 1.0] }
}

impl Preview {
    pub fn new(gfx: &mut Gfx, assets: &Assets) -> Self {
        // The main stage, as a backdrop (when the game has it).
        let mut stage = vec![];
        let mut slots = [slot(335.0, 885.0, [150.0, -100.0]), slot(989.5, 885.0, [-100.0, -100.0]), slot(751.5, 787.0, [0.0, 0.0])];
        if let Ok(st) = funkin_core::stage::load_stage(&assets.root, "mainStage") {
            for (i, c) in [&st.characters.dad, &st.characters.bf, &st.characters.gf].into_iter().enumerate() {
                if let Some(c) = c {
                    slots[i] = c.clone();
                }
            }
            let mut props = st.props.clone();
            props.sort_by_key(|p| p.z_index);
            for p in props.iter().filter(|p| !p.asset_path.starts_with('#') && p.animations.is_empty()) {
                if let Ok(mut a) = Actor::image(gfx, assets, &p.name, &p.asset_path, st.directory.as_deref(), !p.is_pixel) {
                    a.x = p.position[0] as f32;
                    a.y = p.position[1] as f32;
                    a.scale = [p.scale[0] as f32, p.scale[1] as f32];
                    a.update_hitbox();
                    a.scroll = [p.scroll[0] as f32, p.scroll[1] as f32];
                    a.alpha = p.alpha as f32;
                    stage.push(a);
                }
            }
        }
        Self {
            actor: None,
            error: None,
            key: String::new(),
            prefix_key: String::new(),
            prefixes: HashMap::new(),
            missing_images: vec![],
            stage,
            slots,
            zoom: 0.6,
            center: [640.0, 500.0],
            refit: true,
            icon: None,
            icon_key: String::new(),
            icon_missing: false,
            anim: String::new(),
            paused: false,
        }
    }

    pub fn slot(&self, role: Role) -> &StageCharacter {
        &self.slots[match role {
            Role::Opponent => 0,
            Role::Player => 1,
            Role::Girlfriend => 2,
        }]
    }

    /// Forget the built character (the images may have changed on disk).
    pub fn invalidate(&mut self) {
        self.key.clear();
        self.prefix_key.clear();
        self.icon_key.clear();
    }

    /// Bring the preview up to date with `doc`.
    pub fn sync(&mut self, gfx: &mut Gfx, assets: &Assets, doc: &CharDoc, image_root: Option<&Path>, id: &str, role: Role) {
        let anims_key: String = doc
            .animations
            .iter()
            .map(|a| format!("{}|{}|{}|{:?}|{}|{}|{}|{}|{}", a.name, a.prefix, a.asset_path, a.frame_indices, a.frame_rate, a.looped, a.flip_x, a.flip_y, a.anim_type))
            .collect::<Vec<_>>()
            .join(";");
        let root_key = image_root.map(|p| p.display().to_string()).unwrap_or_default();
        let key = format!("{}|{}|{}|{}|{}", doc.render_type, doc.asset_path, doc.is_pixel, root_key, anims_key);
        if key != self.key {
            self.key = key;
            self.rebuild(gfx, assets, doc, image_root);
        }
        let mut specs: Vec<String> = vec![doc.asset_path.clone()];
        if doc.is_multi() {
            for a in &doc.animations {
                if !a.asset_path.is_empty() && !specs.contains(&a.asset_path) {
                    specs.push(a.asset_path.clone());
                }
            }
        }
        let pkey = format!("{}|{}|{}", doc.render_type, root_key, specs.join(";"));
        if pkey != self.prefix_key {
            self.prefix_key = pkey;
            self.read_prefixes(gfx, assets, doc, image_root, &specs);
        }
        self.place(doc, role);
        self.sync_icon(gfx, assets, doc, image_root, id, role);
    }

    fn rebuild(&mut self, gfx: &mut Gfx, assets: &Assets, doc: &CharDoc, image_root: Option<&Path>) {
        self.error = None;
        let prev_anim = self.anim.clone();
        if doc.asset_path.trim().is_empty() {
            self.actor = None;
            self.error = Some("Pick an image to see the character.".into());
            return;
        }
        let anims: Vec<AnimationData> = doc
            .animations
            .iter()
            .filter(|a| !a.name.is_empty() && !a.prefix.is_empty())
            .map(|a| AnimationData {
                name: a.name.clone(),
                prefix: a.prefix.clone(),
                asset_path: (!a.asset_path.is_empty()).then(|| a.asset_path.clone()),
                offsets: a.offsets,
                looped: a.looped,
                frame_rate: a.frame_rate.max(0.0),
                frame_indices: a.frame_indices.clone(),
                flip_x: a.flip_x,
                flip_y: a.flip_y,
                anim_type: (!a.anim_type.is_empty()).then(|| a.anim_type.clone()),
            })
            .collect();
        let smooth = !doc.is_pixel;
        let mut tries: Vec<Assets> = vec![];
        if let Some(r) = image_root {
            tries.push(Assets::new(r));
        }
        tries.push(assets.clone());
        let mut last_err = String::new();
        let mut built = None;
        for a in &tries {
            match Actor::animated(gfx, a, "character-editor", &doc.render_type, &doc.asset_path, None, &anims, smooth) {
                Ok(actor) => {
                    built = Some(actor);
                    break;
                }
                Err(e) => last_err = e,
            }
        }
        let Some(mut actor) = built else {
            self.actor = None;
            self.error = Some(format!("Couldn't load the image \"{}\": {}", doc.asset_path, short_err(&last_err)));
            return;
        };
        actor.should_bop = false;
        actor.set_swf_mode(true);
        actor.pixelated = doc.is_pixel;
        // `resetCharacter`: the idle sets the hitbox the character is placed by.
        actor.bop(true);
        actor.update_hitbox();
        if doc.render_type == "multisparrow" {
            actor.first_frame_hitbox();
        }
        if actor.has_anim(&prev_anim) {
            actor.play(&prev_anim, true, false);
        } else {
            self.anim = actor.current().to_owned();
        }
        actor.paused = self.paused;
        self.actor = Some(actor);
    }

    fn read_prefixes(&mut self, gfx: &mut Gfx, assets: &Assets, doc: &CharDoc, image_root: Option<&Path>, specs: &[String]) {
        self.prefixes.clear();
        self.missing_images.clear();
        for (i, spec) in specs.iter().enumerate() {
            if spec.trim().is_empty() {
                continue;
            }
            let key = if i == 0 { String::new() } else { spec.clone() };
            let list = if doc.is_animate() {
                match image_file(assets, image_root, spec, "") {
                    Some(dir) if funkin_core::vfs::is_dir(&dir) => match crate::gfx::animate::AnimateAtlas::load(gfx, &dir, !doc.is_pixel) {
                        Ok(atlas) => {
                            let labels = atlas.all_labels();
                            let mut out: Vec<PrefixInfo> = labels.get("").map(|l| l.iter().map(|(n, _, d)| PrefixInfo { prefix: n.clone(), frames: *d as usize, symbol: false }).collect()).unwrap_or_default();
                            let mut syms: Vec<&String> = labels.keys().filter(|k| !k.is_empty()).collect();
                            syms.sort();
                            for s in syms {
                                let n = atlas.symbol(s).map(|r| r.len as usize).unwrap_or(1);
                                out.push(PrefixInfo { prefix: s.clone(), frames: n, symbol: true });
                            }
                            out
                        }
                        Err(_) => {
                            self.missing_images.push(spec.clone());
                            vec![]
                        }
                    },
                    _ => {
                        self.missing_images.push(spec.clone());
                        vec![]
                    }
                }
            } else if let Some(xml) = image_file(assets, image_root, spec, "xml") {
                funkin_core::vfs::read_to_string(&xml).map(|t| sheet_prefixes(&crate::gfx::atlas::parse_sparrow(&t))).unwrap_or_default()
            } else if let Some(txt) = image_file(assets, image_root, spec, "txt") {
                funkin_core::vfs::read_to_string(&txt).map(|t| sheet_prefixes(&crate::gfx::atlas::parse_packer(&t))).unwrap_or_default()
            } else {
                self.missing_images.push(spec.clone());
                vec![]
            };
            self.prefixes.insert(key, list);
        }
    }

    /// Scale, flip, offsets and position from the document (no rebuild needed).
    fn place(&mut self, doc: &CharDoc, role: Role) {
        let slot = self.slot(role).clone();
        let Some(a) = self.actor.as_mut() else { return };
        for an in &doc.animations {
            a.set_anim_offsets(&an.name, an.offsets[0] as f32, an.offsets[1] as f32);
        }
        a.refresh_offsets();
        a.global_offsets = [doc.offsets[0] as f32, doc.offsets[1] as f32];
        a.flip_x = if role == Role::Player { !doc.flip_x } else { doc.flip_x };
        let s = (doc.scale.max(0.01) * slot.scale) as f32;
        a.scale = [s, s];
        let [w, h] = a.size();
        a.x = slot.position[0] as f32 - w / 2.0 + a.global_offsets[0];
        a.y = slot.position[1] as f32 - h + a.global_offsets[1];
        if self.refit {
            self.refit = false;
            let zoom = (560.0 / h.max(1.0)).min(520.0 / w.max(1.0)).clamp(0.15, 2.0);
            self.zoom = (zoom * 20.0).floor() / 20.0;
            self.center = [a.x + w / 2.0, a.y + h / 2.0 - 10.0 / self.zoom];
        }
    }

    /// Where the camera looks when this character is in focus, and on its game over.
    pub fn focus(&self, doc: &CharDoc, role: Role) -> Option<([f32; 2], [f32; 2])> {
        let a = self.actor.as_ref()?;
        let slot = self.slot(role);
        let [w, h] = a.size();
        let f = [
            (a.x + w / 2.0) as f64 + doc.camera_offsets[0] + slot.camera_offsets[0],
            (a.y + h / 2.0) as f64 + doc.camera_offsets[1] + slot.camera_offsets[1],
        ];
        let d = doc.death.clone().unwrap_or_default();
        let df = [
            f[0] - doc.camera_offsets[0].trunc() - slot.camera_offsets[0].trunc() + d.camera_offsets[0],
            f[1] - doc.camera_offsets[1].trunc() - slot.camera_offsets[1].trunc() + d.camera_offsets[1],
        ];
        Some(([f[0] as f32, f[1] as f32], [df[0] as f32, df[1] as f32]))
    }

    fn sync_icon(&mut self, gfx: &mut Gfx, assets: &Assets, doc: &CharDoc, image_root: Option<&Path>, id: &str, role: Role) {
        let h = doc.health_icon.clone().unwrap_or_default();
        let icon_id = if h.id.is_empty() { id.to_owned() } else { h.id.clone() };
        // Without its own `isPixel`, the icon goes by the character's.
        let pixel = h.is_pixel || doc.is_pixel;
        let key = format!("{icon_id}|{pixel}|{}|{}|{:?}|{:?}|{:?}", h.flip_x, h.scale, h.offsets, image_root, role);
        if key == self.icon_key {
            return;
        }
        self.icon_key = key;
        let spec = format!("default:icons/icon-{icon_id}");
        let data = || IconData::new(&icon_id, h.scale as f32, h.flip_x, pixel, [h.offsets[0] as f32, h.offsets[1] as f32]);
        let local = image_root.map(Assets::new).filter(|a| funkin_core::vfs::is_file(&a.image_path(&spec)));
        self.icon_missing = local.is_none() && !funkin_core::vfs::is_file(&assets.image_path(&spec));
        let player = role == Role::Player;
        self.icon = match &local {
            Some(a) => HealthIcon::load_data(gfx, a, data(), player),
            None => HealthIcon::load_data(gfx, assets, data(), player),
        };
    }

    /// The game camera for the view.
    pub fn camera(&self) -> GameCamera {
        let mut c = GameCamera::new(1.0, 1280.0, 720.0);
        c.current_zoom = self.zoom as f64;
        c.scroll = [(self.center[0] - 640.0) as f64, (self.center[1] - 360.0) as f64];
        c
    }

    /// World → screen.
    pub fn to_screen(&self, p: [f32; 2]) -> [f32; 2] {
        [(p[0] - self.center[0]) * self.zoom + 640.0, (p[1] - self.center[1]) * self.zoom + 360.0]
    }

    pub fn to_world(&self, p: [f32; 2]) -> [f32; 2] {
        [(p[0] - 640.0) / self.zoom + self.center[0], (p[1] - 360.0) / self.zoom + self.center[1]]
    }

    /// Zoom by `factor` keeping the world point under `at` (screen) still.
    pub fn zoom_at(&mut self, factor: f32, at: [f32; 2]) {
        let before = self.to_world(at);
        self.zoom = (self.zoom * factor).clamp(0.1, 4.0);
        let after = self.to_world(at);
        self.center[0] += before[0] - after[0];
        self.center[1] += before[1] - after[1];
    }

    pub fn play(&mut self, name: &str) {
        self.anim = name.to_owned();
        self.paused = false;
        if let Some(a) = &mut self.actor {
            if a.has_anim(name) {
                a.play(name, true, false);
                a.paused = false;
            }
        }
    }

    /// Step the shown animation by `d` frames (and pause it).
    pub fn step(&mut self, d: i32) {
        self.paused = true;
        if let Some(a) = &mut self.actor {
            a.paused = true;
            let n = a.frame_count().max(1) as i32;
            let f = (a.frame_number() as i32 + d).rem_euclid(n);
            a.set_frame_number(f as usize);
        }
    }

    pub fn toggle_pause(&mut self) {
        if let Some(a) = &mut self.actor {
            if !self.paused && a.finished() {
                let n = self.anim.clone();
                a.play(&n, true, false);
                return;
            }
        }
        self.paused = !self.paused;
        if let Some(a) = &mut self.actor {
            a.paused = self.paused;
        }
    }

    pub fn update(&mut self, dt: f32) {
        if let Some(a) = &mut self.actor {
            a.update(dt);
        }
        if let Some(i) = &mut self.icon {
            i.update(dt, 1.0, true, crate::health_icon::EngineBop::Base);
        }
    }

    /// (frame, frames) of the shown animation.
    pub fn frame_info(&self) -> Option<(usize, usize)> {
        let a = self.actor.as_ref()?;
        Some((a.frame_number() + 1, a.frame_count()))
    }

    /// The character's box on screen.
    pub fn screen_box(&self) -> Option<[f32; 4]> {
        let a = self.actor.as_ref()?;
        let [w, h] = a.size();
        let p = self.to_screen([a.x, a.y]);
        Some([p[0], p[1], w * self.zoom, h * self.zoom])
    }

    pub fn draw(&self, gfx: &mut Gfx, ghost: Option<&str>, role: Role) {
        let cam = self.camera();
        for p in &self.stage {
            p.draw(gfx, &cam);
        }
        // Floor line under the slot (where the feet go).
        let slot = self.slot(role);
        let f = self.to_screen([slot.position[0] as f32, slot.position[1] as f32]);
        gfx.rect(f[0] - 60.0, f[1] - 1.0, 120.0, 2.0, [1.0, 1.0, 1.0, 0.35]);
        let Some(a) = &self.actor else { return };
        if let Some(g) = ghost.filter(|g| *g != a.current()) {
            if let Some(pose) = a.pose_of(g) {
                draw_ghost(gfx, a, &cam, &pose);
            }
        }
        a.draw(gfx, &cam);
    }
}

fn draw_ghost(gfx: &mut Gfx, a: &Actor, cam: &GameCamera, pose: &Pose) {
    a.draw_pose(gfx, cam, pose, 0.35);
}

fn short_err(e: &str) -> String {
    let e = e.replace('\\', "/");
    if e.contains("os error 2") || e.to_lowercase().contains("not found") || e.contains("cannot find") {
        "the file isn't there".into()
    } else if e.len() > 90 {
        format!("{}...", &e[..e.char_indices().nth(90).map(|(i, _)| i).unwrap_or(e.len())])
    } else {
        e
    }
}
