//! The stage editor's live preview: a [`World`] built from the document by
//! the same code the game loads stages with, so what you see is what a song
//! shows. Placement edits (position, scale, scroll, alpha, zIndex, slots) are
//! applied in place; anything that needs new images rebuilds the world.

use std::path::Path;

use funkin_core::camera::GameCamera;
use funkin_core::stage::StageData;
use funkin_core::stagedoc::StageDoc;

use crate::assets::Assets;
use crate::gfx::Gfx;
use crate::world::World;

/// What the editor has selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sel {
    None,
    Prop(usize),
    /// A character slot: 0 bf, 1 dad, 2 gf.
    Slot(usize),
}

/// Beats per minute of the preview's bopping.
const PREVIEW_BPM: f32 = 100.0;

pub struct Preview {
    pub world: Option<World>,
    /// Per prop of the document: its index in `world.props`, or why it failed.
    pub built: Vec<Result<usize, String>>,
    /// Per slot: why its character couldn't be shown.
    pub char_errors: [Option<String>; 3],
    /// Why the document can't be read as stage data (shouldn't happen).
    pub error: Option<String>,
    key: String,
    zs: Vec<i32>,
    pub zoom: f32,
    pub center: [f32; 2],
    pub refit: bool,
    step_t: f32,
    step: i64,
}

impl Preview {
    pub fn new() -> Self {
        Self { world: None, built: vec![], char_errors: [None, None, None], error: None, key: String::new(), zs: vec![], zoom: 0.5, center: [640.0, 360.0], refit: true, step_t: 0.0, step: 0 }
    }

    /// Forget the built world (images may have changed on disk).
    pub fn invalidate(&mut self) {
        self.key.clear();
    }

    /// The parts of the data that need the world rebuilt when they change.
    fn structure_key(data: &StageData, chars: &[String; 3], images: Option<&Path>) -> String {
        let props: Vec<serde_json::Value> = data
            .props
            .iter()
            .map(|p| {
                serde_json::json!([
                    p.asset_path,
                    p.is_pixel,
                    p.anim_type,
                    serde_json::to_value(&p.animations).unwrap_or_default(),
                    p.starting_animation,
                    if p.asset_path.starts_with('#') { serde_json::json!(p.scale) } else { serde_json::Value::Null },
                    p.color,
                    p.name,
                ])
            })
            .collect();
        let slots = [data.characters.bf.is_some(), data.characters.dad.is_some(), data.characters.gf.is_some()];
        serde_json::json!([data.directory, props, slots, chars, images.map(|p| p.display().to_string())]).to_string()
    }

    /// Bring the preview up to date with `doc`. `chars`: the bf, dad and gf to show.
    pub fn sync(&mut self, gfx: &mut Gfx, assets: &Assets, images: Option<&Path>, doc: &StageDoc, id: &str, chars: &[String; 3]) {
        let data = match doc.to_stage_data(id) {
            Ok(d) => d,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        self.error = None;
        let key = Self::structure_key(&data, chars, images);
        if key != self.key || self.world.is_none() {
            self.key = key;
            let local = images.map(Assets::new);
            let (mut w, built) = World::from_data(gfx, assets, local.as_ref(), data.clone(), &chars[0], &chars[1], &chars[2]);
            w.zoom_camera = false;
            let slots = [&data.characters.bf, &data.characters.dad, &data.characters.gf];
            for i in 0..3 {
                self.char_errors[i] = None;
                if slots[i].is_some() && w.chars[i].is_none() {
                    let why = if chars[i].is_empty() {
                        "no character picked".to_owned()
                    } else {
                        match funkin_core::stage::load_character(&assets.root, &chars[i]) {
                            Err(e) => e.to_string(),
                            Ok(_) => "its images couldn't be loaded".to_owned(),
                        }
                    };
                    self.char_errors[i] = Some(format!("Can't show \"{}\": {why}", chars[i]));
                }
            }
            self.world = Some(w);
            self.built = built;
            self.zs = data.props.iter().map(|p| p.z_index).collect();
            if self.refit {
                self.refit = false;
                self.fit(doc);
            }
            return;
        }
        let Some(w) = self.world.as_mut() else { return };
        for (i, p) in data.props.iter().enumerate() {
            if let Some(Ok(j)) = self.built.get(i) {
                if let Some(a) = w.props.get_mut(*j) {
                    crate::world::apply_prop(a, p);
                }
            }
        }
        let slots = [&data.characters.bf, &data.characters.dad, &data.characters.gf];
        let mut zs: Vec<i32> = data.props.iter().map(|p| p.z_index).collect();
        for (i, s) in slots.iter().enumerate() {
            if let (Some(c), Some(s)) = (w.chars[i].as_mut(), s) {
                c.place(s);
            }
            zs.push(s.as_ref().map_or(0, |s| s.z_index));
        }
        if zs != self.zs {
            self.zs = zs;
            w.reorder_as_loaded();
        }
        w.stage = data;
        if self.refit {
            self.refit = false;
            self.fit(doc);
        }
    }

    /// Show the whole stage around the characters.
    pub fn fit(&mut self, doc: &StageDoc) {
        let foci: Vec<[f64; 2]> = self.world.as_ref().map(|w| w.chars.iter().flatten().map(|c| c.focus).collect()).unwrap_or_default();
        if foci.is_empty() {
            self.center = [640.0, 360.0];
            self.zoom = 0.5;
            return;
        }
        let n = foci.len() as f64;
        let cx = foci.iter().map(|f| f[0]).sum::<f64>() / n;
        let cy = foci.iter().map(|f| f[1]).sum::<f64>() / n;
        self.center = [cx as f32, cy as f32];
        self.zoom = ((doc.camera_zoom as f32) * 0.45).clamp(0.1, 2.0);
    }

    /// Where the game camera looks when slot `i`'s character is in focus.
    pub fn focus(&self, i: usize) -> Option<[f32; 2]> {
        let c = self.world.as_ref()?.chars.get(i)?.as_ref()?;
        Some([c.focus[0] as f32, c.focus[1] as f32])
    }

    /// Look exactly as the game camera does with slot `i` in focus.
    pub fn game_view(&mut self, i: usize, camera_zoom: f64) -> bool {
        match self.focus(i) {
            Some(f) => {
                self.center = f;
                self.zoom = camera_zoom as f32;
                true
            }
            None => false,
        }
    }

    pub fn camera(&self) -> GameCamera {
        let mut c = GameCamera::new(1.0, 1280.0, 720.0);
        c.current_zoom = self.zoom as f64;
        c.scroll = [(self.center[0] - 640.0) as f64, (self.center[1] - 360.0) as f64];
        c
    }

    /// World point (scroll factor 1) → screen.
    pub fn to_screen(&self, p: [f32; 2]) -> [f32; 2] {
        [(p[0] - self.center[0]) * self.zoom + 640.0, (p[1] - self.center[1]) * self.zoom + 360.0]
    }

    pub fn to_world(&self, p: [f32; 2]) -> [f32; 2] {
        [(p[0] - 640.0) / self.zoom + self.center[0], (p[1] - 360.0) / self.zoom + self.center[1]]
    }

    pub fn zoom_at(&mut self, factor: f32, at: [f32; 2]) {
        let before = self.to_world(at);
        self.zoom = (self.zoom * factor).clamp(0.05, 4.0);
        let after = self.to_world(at);
        self.center[0] += before[0] - after[0];
        self.center[1] += before[1] - after[1];
    }

    fn actor_rect(&self, a: &crate::actor::Actor) -> [f32; 4] {
        let cam = self.camera();
        let [x, y, w, h] = if a.tile.is_some() { [a.x, a.y, a.size()[0], a.size()[1]] } else { a.drawn_box() };
        let p = cam.world_to_screen(x as f64, y as f64, [a.scroll[0] as f64, a.scroll[1] as f64]);
        [p[0] as f32, p[1] as f32, w * self.zoom, h * self.zoom]
    }

    /// A prop's box on screen (doc index).
    pub fn prop_rect(&self, i: usize) -> Option<[f32; 4]> {
        let j = *self.built.get(i)?.as_ref().ok()?;
        Some(self.actor_rect(self.world.as_ref()?.props.get(j)?))
    }

    /// A slot's character box on screen.
    pub fn slot_rect(&self, i: usize) -> Option<[f32; 4]> {
        let c = self.world.as_ref()?.chars.get(i)?.as_ref()?;
        Some(self.actor_rect(&c.actor))
    }

    /// What's under the mouse, front first. `chars`: characters can be picked.
    pub fn pick(&self, m: [f32; 2], chars: bool) -> Sel {
        let Some(w) = &self.world else { return Sel::None };
        let inside = |r: [f32; 4]| m[0] >= r[0] && m[1] >= r[1] && m[0] <= r[0] + r[2] && m[1] <= r[1] + r[3];
        for (is_char, i) in w.draw_items().into_iter().rev() {
            if is_char {
                if chars && self.slot_rect(i).is_some_and(inside) {
                    return Sel::Slot(i);
                }
            } else if let Some(doc_i) = self.built.iter().position(|b| b.as_ref().ok() == Some(&i)) {
                let a = &w.props[i];
                if a.visible && a.alpha > 0.02 && inside(self.actor_rect(a)) {
                    return Sel::Prop(doc_i);
                }
            }
        }
        Sel::None
    }

    pub fn update(&mut self, dt: f32) {
        let step_s = 60.0 / PREVIEW_BPM / 4.0;
        let Some(w) = self.world.as_mut() else { return };
        self.step_t += dt;
        while self.step_t >= step_s {
            self.step_t -= step_s;
            self.step += 1;
            w.on_step(self.step);
        }
        w.update(dt as f64, (step_s * 1000.0) as f64, [false, false], false);
    }

    /// Draw the stage through the view camera. `chars`: show the characters.
    pub fn draw(&mut self, gfx: &mut Gfx, chars: bool) {
        let cam = self.camera();
        let Some(w) = self.world.as_mut() else { return };
        w.camera = cam;
        if chars {
            w.draw(gfx);
        } else {
            let hidden: Vec<bool> = w.chars.iter().map(|c| c.as_ref().is_some_and(|c| c.actor.visible)).collect();
            for c in w.chars.iter_mut().flatten() {
                c.actor.visible = false;
            }
            w.draw(gfx);
            for (c, v) in w.chars.iter_mut().zip(hidden) {
                if let Some(c) = c {
                    c.actor.visible = v;
                }
            }
        }
    }
}
