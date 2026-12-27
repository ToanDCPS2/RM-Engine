//! The RM stage editor: edits a stage's `stage.json` (the RM stage format) in
//! the glass theme. The stage is drawn by the same code the game loads stages
//! with, so what you see is what a song shows: layers with their parallax,
//! the characters standing on their slots, the camera nodes, and a frame
//! showing what the camera sees from a node.

mod view;

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

use funkin_core::rmformat::stage::{Item, Layer, Node, Slot, Stage, FIXED};
use funkin_core::rmformat::{Ordered, Source};
use funkin_core::song::SongRegistry;
use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::gfx::Gfx;
use crate::glass::Glass;
use crate::rm_chart::Backdrop;
use crate::world::World;

pub enum Outcome {
    Quit,
    /// Play a song with the stage as it is in the editor.
    Test(Box<funkin_core::state::PlayRequest>),
}

/// What is selected.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Sel {
    None,
    Layer(usize),
    Item(usize, usize),
    Slot(String),
    Node(String),
}

pub(crate) enum Drag {
    None,
    Pan { m0: (f32, f32), c0: [f32; 2] },
    /// Moving something: where the mouse started, its position then.
    Thing { sel: Sel, m0: (f32, f32), orig: [f64; 2], moved: bool },
}

pub(crate) enum Modal {
    None,
    Open { filter: String },
    /// Adding an item: 0 image, 1 animated sheet, 2 solid colour.
    AddItem { kind: usize, image: String, name: String, size: [f64; 2], color: String },
    NewStage { name: String },
    Keys,
}

/// Colours for camera nodes: the fixed three, then the rest in turn.
pub(crate) fn node_color(id: &str, i: usize) -> [f32; 4] {
    use crate::glass::rgba;
    match id {
        "player" => rgba(0x31b0ff, 1.0),
        "opponent" => rgba(0xb05cff, 1.0),
        "spectator" => rgba(0xff4fa3, 1.0),
        _ => [rgba(0xffd36b, 1.0), rgba(0x5cf0a0, 1.0), rgba(0xff8a5c, 1.0), rgba(0x9fe0ff, 1.0)][i % 4],
    }
}

/// The world character slot a stage slot shows: 0 player, 1 opponent, 2 spectator.
pub(crate) fn slot_index(name: &str) -> Option<usize> {
    FIXED.iter().position(|s| *s == name)
}

pub struct RmStageEditor {
    pub(crate) g: Glass,
    pub(crate) bg: Option<Backdrop>,
    pub(crate) root: PathBuf,
    pub(crate) id: String,
    pub(crate) stage: Stage,
    pub(crate) dirty: bool,
    pub(crate) saved_at: Option<Instant>,
    pub(crate) save_path: Option<PathBuf>,
    pub(crate) status: Option<(String, f32, bool)>,
    undo: Vec<Stage>,
    redo: Vec<Stage>,
    pub(crate) pan_tool: bool,
    pub(crate) sel: Sel,
    pub(crate) insp: usize,
    pub(crate) modal: Modal,
    /// The view: the world point in the middle of the canvas, and its zoom.
    pub(crate) center: [f32; 2],
    pub(crate) zoom: f32,
    pub(crate) refit: bool,
    /// The camera node the frame and parallax preview look from.
    pub(crate) from: String,
    pub(crate) show_frame: bool,
    pub(crate) parallax: bool,
    pub(crate) show_feet: bool,
    pub(crate) show_nodes: bool,
    pub(crate) low_quality: bool,
    /// The characters shown in the player, opponent and spectator slots.
    pub(crate) cast: [String; 3],
    pub(crate) world: Option<World>,
    /// Per item (in layer order): its prop in the world, or why it failed.
    pub(crate) built: Vec<Result<usize, String>>,
    key: String,
    zs: Vec<i32>,
    pub(crate) drag: Drag,
    /// Items hidden or locked while editing (layer, item).
    pub(crate) hidden: HashSet<(usize, usize)>,
    pub(crate) locked: HashSet<(usize, usize)>,
    /// The bop preview.
    pub(crate) bop_on: bool,
    pub(crate) bpm: f64,
    bop_t: f32,
    pub(crate) bop_beat: i64,
    /// The bop's zoom multiplier on the frame (1: none).
    pub(crate) bop_z: f64,
    step_t: f32,
    step: i64,
    pub(crate) tip: bool,
    pub(crate) stage_list: Vec<String>,
    pub(crate) char_list: Vec<String>,
    /// Songs to test with (id, the stage it uses), this stage's first.
    pub(crate) songs: Vec<(String, String)>,
    pub(crate) test_song: usize,
    pub(crate) snap: f64,
    tex_mark: usize,
    pending: Option<String>,
    quit: bool,
    music: crate::glass::EditorMusic,
}

impl RmStageEditor {
    pub fn new(gfx: &mut Gfx, assets: &Assets, registry: &SongRegistry, open: Option<&str>) -> Self {
        let tex_mark = gfx.texture_mark();
        let root = assets.root().to_path_buf();
        let mut ed = Self {
            g: Glass::new(gfx),
            bg: crate::rm_chart::backdrop(gfx, assets),
            root: root.clone(),
            id: String::new(),
            stage: empty_stage(""),
            dirty: false,
            saved_at: None,
            save_path: None,
            status: None,
            undo: vec![],
            redo: vec![],
            pan_tool: false,
            sel: Sel::None,
            insp: 0,
            modal: Modal::None,
            center: [640.0, 360.0],
            zoom: 0.4,
            refit: true,
            from: "opponent".into(),
            show_frame: true,
            parallax: true,
            show_feet: true,
            show_nodes: true,
            low_quality: false,
            cast: ["bf".into(), "dad".into(), "gf".into()],
            world: None,
            built: vec![],
            key: String::new(),
            zs: vec![],
            drag: Drag::None,
            hidden: HashSet::new(),
            locked: HashSet::new(),
            bop_on: false,
            bpm: 100.0,
            bop_t: 0.0,
            bop_beat: 0,
            bop_z: 1.0,
            step_t: 0.0,
            step: 0,
            tip: true,
            stage_list: list_dirs(&root.join("stages"), "stage.json"),
            char_list: list_dirs(&root.join("characters"), "character.json"),
            songs: song_stages(registry),
            test_song: 0,
            snap: 5.0,
            tex_mark,
            pending: None,
            quit: false,
            music: Default::default(),
        };
        match open {
            Some(id) => ed.load(id),
            None => ed.modal = Modal::Open { filter: String::new() },
        }
        ed
    }

    pub fn window_title(&self) -> String {
        let name = if self.stage.name.is_empty() { self.id.clone() } else { self.stage.name.clone() };
        format!("RM Engine - Stage Editor - {name}{}", if self.dirty { " *" } else { "" })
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
    }

    /// Back from a test.
    pub fn resume(&mut self) {
        self.music.yield_audio();
        funkin_core::stage::set_stage_override(None);
        self.g.input.focus_lost();
        // The test may have changed images or settings: rebuild.
        self.key.clear();
    }

    pub fn close(&mut self, gfx: &mut Gfx, audio: &crate::audio::Audio) {
        self.music.stop(audio);
        funkin_core::stage::set_stage_override(None);
        gfx.release_textures(self.tex_mark);
    }

    // ------------------------------------------------------------------
    // Loading and saving
    // ------------------------------------------------------------------

    pub(crate) fn load(&mut self, id: &str) {
        let rm = funkin_core::stage::rm_stage_path(&self.root, id);
        let stage = if funkin_core::vfs::exists(&rm) {
            funkin_core::vfs::read_to_string(&rm).map_err(|e| e.to_string()).and_then(|t| Stage::parse(t.strip_prefix('\u{feff}').unwrap_or(&t)))
        } else {
            funkin_core::stage::stage_json(&self.root, id).map_err(|e| e.to_string()).and_then(|v| Stage::from_vslice(&v, Source::VSlice))
        };
        match stage {
            Ok(s) => {
                self.stage = s;
                self.id = id.to_owned();
                self.save_path = Some(funkin_core::vfs::from_mod(&rm).map(|m| m.join("stages").join(id).join("stage.json")).unwrap_or(rm));
                self.after_load();
                self.flash(&format!("Opened {}", self.display_name()), false);
            }
            Err(e) => self.flash(&format!("Couldn't open {id}: {e}"), true),
        }
    }

    fn after_load(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.dirty = false;
        self.saved_at = None;
        self.sel = Sel::None;
        self.hidden.clear();
        self.locked.clear();
        self.key.clear();
        self.refit = true;
        self.from = "opponent".into();
        self.modal = Modal::None;
        // Songs on this stage first, for "Test with song".
        let id = self.id.clone();
        self.songs.sort_by_key(|(s, st)| (st != &id, s.clone()));
        self.test_song = 0;
    }

    pub(crate) fn new_stage(&mut self, name: &str) {
        let id = name.trim().replace(' ', "-");
        if id.is_empty() {
            return;
        }
        self.stage = empty_stage(name.trim());
        self.id = id.clone();
        self.save_path = Some(self.root.join("stages").join(&id).join("stage.json"));
        self.after_load();
        self.dirty = true;
        self.flash(&format!("New stage {id}: add items, then save"), false);
    }

    pub(crate) fn display_name(&self) -> String {
        if self.stage.name.is_empty() {
            self.id.clone()
        } else {
            self.stage.name.clone()
        }
    }

    pub(crate) fn save(&mut self, pick: bool) {
        let path = match (&self.save_path, pick) {
            (Some(p), false) => Some(p.clone()),
            _ => crate::file_dialog::save_dialog("stage.json", "RM stage", &["json"]),
        };
        let Some(path) = path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match std::fs::write(&path, self.stage.to_pretty()) {
            Ok(()) => {
                self.dirty = false;
                self.saved_at = Some(Instant::now());
                self.save_path = Some(path.clone());
                if !self.stage_list.contains(&self.id) {
                    self.stage_list.push(self.id.clone());
                    self.stage_list.sort();
                }
                self.flash(&format!("Saved {}", path.display()), false);
                self.g.sound(crate::glass::UiSound::Notify);
            }
            Err(e) => self.flash(&format!("Couldn't save: {e}"), true),
        }
    }

    /// The stage's own folder (where its pictures and scripts go).
    pub(crate) fn stage_dir(&self) -> PathBuf {
        self.save_path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| self.root.join("stages").join(&self.id))
    }

    pub(crate) fn flash(&mut self, msg: &str, error: bool) {
        if error {
            log::warn!("stage editor: {msg}");
            self.g.sound(crate::glass::UiSound::Ding);
        }
        self.status = Some((msg.to_owned(), 5.0, error));
    }

    // ------------------------------------------------------------------
    // Editing
    // ------------------------------------------------------------------

    /// Make a change, keeping an undo step.
    pub(crate) fn edit(&mut self, f: impl FnOnce(&mut Stage)) {
        self.checkpoint();
        f(&mut self.stage);
    }

    pub(crate) fn checkpoint(&mut self) {
        self.undo.push(self.stage.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub(crate) fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.stage, s));
            self.dirty = true;
            self.fix_selection();
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.stage, s));
            self.dirty = true;
            self.fix_selection();
        }
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn fix_selection(&mut self) {
        let ok = match &self.sel {
            Sel::None => true,
            Sel::Layer(l) => *l < self.stage.layers.len(),
            Sel::Item(l, i) => self.stage.layers.get(*l).is_some_and(|x| *i < x.items.len()),
            Sel::Slot(s) => self.stage.slots.get(s).is_some(),
            Sel::Node(n) => self.stage.camera.nodes.get(n).is_some(),
        };
        if !ok {
            self.sel = Sel::None;
        }
        if self.stage.camera.nodes.get(&self.from).is_none() {
            self.from = "opponent".into();
        }
    }

    pub(crate) fn item(&self, l: usize, i: usize) -> Option<&Item> {
        self.stage.layers.get(l)?.items.get(i)
    }

    /// The layer new items go in: the selected one, or the selected item's.
    pub(crate) fn target_layer(&self) -> usize {
        let has_items = |l: usize| self.stage.layers.get(l).is_some_and(|x| x.slots.is_empty());
        match self.sel {
            Sel::Layer(l) | Sel::Item(l, _) if has_items(l) => l,
            _ => (0..self.stage.layers.len()).find(|&l| has_items(l)).unwrap_or(0),
        }
    }

    pub(crate) fn add_item(&mut self, mut it: Item) {
        if self.stage.layers.iter().all(|l| !l.slots.is_empty()) {
            self.edit(|s| s.layers.insert(0, Layer { id: "back".into(), parallax: [1.0, 1.0], items: vec![], slots: vec![] }));
        }
        let l = self.target_layer();
        // In the middle of the camera view.
        let c = self.node_pos(&self.from.clone()).unwrap_or([640.0, 360.0]);
        if it.x == 0.0 && it.y == 0.0 {
            it.x = (c[0] - 200.0).round();
            it.y = (c[1] - 150.0).round();
        }
        let mut idx = 0;
        self.edit(|s| {
            if let Some(layer) = s.layers.get_mut(l) {
                layer.items.push(it);
                idx = layer.items.len() - 1;
            }
        });
        self.sel = Sel::Item(l, idx);
        self.insp = 0;
    }

    pub(crate) fn add_layer(&mut self) {
        let mut n = 1;
        while self.stage.layers.iter().any(|l| l.id == format!("layer{n}")) {
            n += 1;
        }
        let at = match self.sel {
            Sel::Layer(l) | Sel::Item(l, _) => l + 1,
            _ => self.stage.layers.len(),
        };
        self.edit(|s| s.layers.insert(at.min(s.layers.len()), Layer { id: format!("layer{n}"), parallax: [1.0, 1.0], items: vec![], slots: vec![] }));
        self.sel = Sel::Layer(at.min(self.stage.layers.len() - 1));
    }

    pub(crate) fn add_node(&mut self) {
        let mut n = 1;
        while self.stage.camera.nodes.get(&format!("node{n}")).is_some() {
            n += 1;
        }
        let id = format!("node{n}");
        let c = self.node_pos(&self.from.clone()).unwrap_or([640.0, 360.0]);
        let node = Node { x: (c[0] + 120.0).round(), y: (c[1] - 80.0).round(), on_actor: false, offset: [0.0; 2] };
        let id2 = id.clone();
        self.edit(|s| s.camera.nodes.insert(id2, node));
        self.sel = Sel::Node(id.clone());
        self.from = id;
        self.insp = 0;
    }

    pub(crate) fn delete_selection(&mut self) {
        match self.sel.clone() {
            Sel::Item(l, i) => {
                self.edit(|s| {
                    if let Some(x) = s.layers.get_mut(l) {
                        if i < x.items.len() {
                            x.items.remove(i);
                        }
                    }
                });
                self.hidden.clear();
                self.locked.clear();
                self.sel = Sel::None;
            }
            Sel::Layer(l) => {
                if self.stage.layers.get(l).is_some_and(|x| !x.slots.is_empty()) {
                    self.flash("The characters' layer can't be deleted", true);
                    return;
                }
                self.edit(|s| {
                    s.layers.remove(l);
                });
                self.hidden.clear();
                self.locked.clear();
                self.sel = Sel::None;
            }
            Sel::Node(n) if !FIXED.contains(&n.as_str()) => {
                let n2 = n.clone();
                self.edit(|s| {
                    s.camera.nodes.0.retain(|(k, _)| *k != n2);
                });
                self.sel = Sel::None;
                self.fix_selection();
            }
            Sel::Node(_) => self.flash("Player, opponent and spectator nodes can't be deleted", true),
            Sel::Slot(_) => self.flash("Slots can't be deleted; hide one by moving it off the stage", true),
            Sel::None => {}
        }
    }

    pub(crate) fn duplicate_selection(&mut self) {
        if let Sel::Item(l, i) = self.sel {
            let Some(mut it) = self.item(l, i).cloned() else { return };
            it.name = format!("{}Copy", it.name);
            it.x += 40.0;
            it.y += 40.0;
            let mut idx = 0;
            self.edit(|s| {
                if let Some(x) = s.layers.get_mut(l) {
                    x.items.insert(i + 1, it);
                    idx = i + 1;
                }
            });
            self.sel = Sel::Item(l, idx);
        }
    }

    /// Move the selected item or layer one step to the front (`+1`) or back (`-1`).
    pub(crate) fn reorder(&mut self, d: i32) {
        match self.sel.clone() {
            Sel::Item(l, i) => {
                let n = self.stage.layers.get(l).map_or(0, |x| x.items.len());
                let j = i as i32 + d;
                if j >= 0 && (j as usize) < n {
                    let j = j as usize;
                    self.edit(|s| s.layers[l].items.swap(i, j));
                    for it in self.stage.layers[l].items.iter_mut() {
                        it.depth = None;
                    }
                    self.sel = Sel::Item(l, j);
                }
            }
            Sel::Layer(l) => {
                let j = l as i32 + d;
                if j >= 0 && (j as usize) < self.stage.layers.len() {
                    let j = j as usize;
                    self.edit(|s| s.layers.swap(l, j));
                    self.clear_depths();
                    self.sel = Sel::Layer(j);
                }
            }
            _ => {}
        }
    }

    /// Draw order from the layers alone (after reordering by hand).
    fn clear_depths(&mut self) {
        for l in self.stage.layers.iter_mut() {
            for it in l.items.iter_mut() {
                it.depth = None;
            }
        }
        for (_, s) in self.stage.slots.0.iter_mut() {
            s.depth = None;
        }
    }

    /// Where something is now, for dragging.
    pub(crate) fn pos_of(&self, sel: &Sel) -> Option<[f64; 2]> {
        match sel {
            Sel::Item(l, i) => self.item(*l, *i).map(|it| [it.x, it.y]),
            Sel::Slot(s) => self.stage.slots.get(s).map(|s| [s.x, s.y]),
            Sel::Node(n) => self.stage.camera.nodes.get(n).map(|n| if n.on_actor { n.offset } else { [n.x, n.y] }),
            _ => None,
        }
    }

    pub(crate) fn set_pos(&mut self, sel: &Sel, p: [f64; 2]) {
        match sel {
            Sel::Item(l, i) => {
                if let Some(it) = self.stage.layers.get_mut(*l).and_then(|x| x.items.get_mut(*i)) {
                    it.x = p[0];
                    it.y = p[1];
                }
            }
            Sel::Slot(s) => {
                if let Some(s) = self.stage.slots.get_mut(s) {
                    s.x = p[0];
                    s.y = p[1];
                }
            }
            Sel::Node(n) => {
                if let Some(n) = self.stage.camera.nodes.get_mut(n) {
                    if n.on_actor {
                        n.offset = p;
                    } else {
                        n.x = p[0];
                        n.y = p[1];
                    }
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------
    // The preview world
    // ------------------------------------------------------------------

    /// Bring the world up to date with the stage.
    fn sync(&mut self, gfx: &mut Gfx, assets: &Assets) {
        if self.id.is_empty() {
            return;
        }
        let data = match funkin_core::stage::rm_stage_data(&self.root, &self.id, &self.stage) {
            Ok(d) => d,
            Err(e) => {
                self.flash(&format!("Can't show the stage: {e}"), true);
                return;
            }
        };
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
        let key = serde_json::json!([props, slots, self.cast]).to_string();
        if key != self.key || self.world.is_none() {
            self.key = key;
            let (mut w, built) = World::from_data(gfx, assets, None, data.clone(), &self.cast[0], &self.cast[1], &self.cast[2]);
            w.zoom_camera = false;
            self.zs = data.props.iter().map(|p| p.z_index).collect();
            self.world = Some(w);
            self.built = built;
        } else if let Some(w) = self.world.as_mut() {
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
        }
        if self.refit {
            self.refit = false;
            self.fit_view([0.0, 0.0, 702.0, 516.0]);
        }
    }

    /// The flat index of item (l, i) among all items (its prop in `built`).
    pub(crate) fn flat(&self, l: usize, i: usize) -> usize {
        self.stage.layers.iter().take(l).map(|x| x.items.len()).sum::<usize>() + i
    }

    /// Where camera node `id` is in the world.
    pub(crate) fn node_pos(&self, id: &str) -> Option<[f64; 2]> {
        let n = self.stage.camera.nodes.get(id)?;
        if !n.on_actor {
            return Some([n.x, n.y]);
        }
        let i = slot_index(id)?;
        if let Some(c) = self.world.as_ref().and_then(|w| w.chars[i].as_ref()) {
            return Some(c.focus);
        }
        let s = self.stage.slots.get(id)?;
        Some([s.x + n.offset[0], s.y - 300.0 + n.offset[1]])
    }

    /// Show the whole stage (`vp`: the canvas size).
    pub(crate) fn fit_view(&mut self, vp: [f32; 4]) {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        if let Some(w) = &self.world {
            for a in w.props.iter().chain(w.chars.iter().flatten().map(|c| &c.actor)) {
                let r = a.drawn_box();
                if r[2] > 0.0 && r[3] > 0.0 && r[2] < 20000.0 && r[3] < 20000.0 {
                    b = [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[0] + r[2]), b[3].max(r[1] + r[3])];
                }
            }
        }
        if b[0] > b[2] {
            self.center = [640.0, 360.0];
            self.zoom = 0.4;
            return;
        }
        self.center = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        self.zoom = ((vp[2] - 40.0) / (b[2] - b[0])).min((vp[3] - 40.0) / (b[3] - b[1])).clamp(0.05, 2.0);
    }

    // ------------------------------------------------------------------
    // Test with a song
    // ------------------------------------------------------------------

    pub(crate) fn test(&mut self) -> Option<Outcome> {
        let Some((song, stage)) = self.songs.get(self.test_song).cloned() else {
            self.flash("No songs to test with", true);
            return None;
        };
        let instead = if stage.is_empty() { "mainStage".to_owned() } else { stage };
        funkin_core::stage::set_stage_override(Some((instead, self.id.clone(), self.stage.clone())));
        let request = funkin_core::state::PlayRequest {
            song_id: song,
            difficulty: "normal".into(),
            variation: "default".into(),
            playlist: vec![],
            is_story: false,
            level_id: None,
            instrumental: None,
        };
        Some(Outcome::Test(Box::new(request)))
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
        self.sync(gfx, assets);
        self.update_preview(dt);
        gfx.begin([0.08, 0.05, 0.16, 1.0]);
        let out = self.draw_all(gfx, assets);
        let out = out.or_else(|| self.keys());
        self.g.finish(gfx, dt);
        self.g.play_sounds(audio);
        if matches!(out, Some(Outcome::Test(_))) {
            self.music.stop(audio);
        } else {
            self.music.update(audio, assets, dt, false);
        }
        if self.quit {
            self.quit = false;
            return Some(Outcome::Quit);
        }
        out
    }

    /// The characters bop at the preview tempo; the frame bops when the
    /// bop preview plays.
    fn update_preview(&mut self, dt: f32) {
        let bpm = self.bpm.clamp(20.0, 400.0) as f32;
        let step_s = 60.0 / bpm / 4.0;
        if let Some(w) = self.world.as_mut() {
            self.step_t += dt;
            while self.step_t >= step_s {
                self.step_t -= step_s;
                self.step += 1;
                w.on_step(self.step);
            }
            w.update(dt as f64, (step_s * 1000.0) as f64, [false; 3], false);
        }
        if self.bop_on {
            let spb = 60.0 / bpm;
            self.bop_t += dt;
            while self.bop_t >= spb {
                self.bop_t -= spb;
                self.bop_beat += 1;
                let b = &self.stage.camera.bop;
                if b.every > 0.0 && (self.bop_beat as f64 % b.every.max(1.0)).abs() < 1e-9 {
                    let z = self.stage.zoom.max(0.01);
                    self.bop_z = if b.mode == "add" { (z * self.bop_z + b.world) / z } else { self.bop_z * (1.0 + b.world) };
                }
            }
        }
        let k = (-(dt as f64) * self.stage.camera.zoom_return.speed).exp();
        self.bop_z = 1.0 + (self.bop_z - 1.0) * k;
    }

    pub(crate) fn toggle_bop(&mut self) {
        self.bop_on = !self.bop_on;
        self.bop_t = 0.0;
        self.bop_beat = 0;
    }

    pub(crate) fn request_load(&mut self, id: &str) {
        self.pending = Some(id.to_owned());
    }

    pub(crate) fn request_quit(&mut self) {
        self.quit = true;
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
            if keys.contains(&KeyCode::Escape) && (!matches!(self.modal, Modal::Open { .. }) || !self.id.is_empty()) {
                self.modal = Modal::None;
            }
            return None;
        }
        for k in keys {
            match k {
                KeyCode::Enter | KeyCode::NumpadEnter => return self.test(),
                KeyCode::KeyS if ctrl => self.save(shift),
                KeyCode::KeyZ if ctrl && shift => self.redo(),
                KeyCode::KeyZ if ctrl => self.undo(),
                KeyCode::KeyY if ctrl => self.redo(),
                KeyCode::KeyD if ctrl => self.duplicate_selection(),
                KeyCode::KeyO if ctrl => self.modal = Modal::Open { filter: String::new() },
                KeyCode::Delete | KeyCode::Backspace => self.delete_selection(),
                KeyCode::KeyV => self.pan_tool = false,
                KeyCode::KeyH => self.pan_tool = true,
                KeyCode::KeyF => self.fit_view([0.0, 0.0, 702.0, 516.0]),
                KeyCode::BracketRight => self.reorder(1),
                KeyCode::BracketLeft => self.reorder(-1),
                KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::ArrowUp | KeyCode::ArrowDown => {
                    let step = if shift { 10.0 } else { 1.0 };
                    let d = match k {
                        KeyCode::ArrowLeft => [-step, 0.0],
                        KeyCode::ArrowRight => [step, 0.0],
                        KeyCode::ArrowUp => [0.0, -step],
                        _ => [0.0, step],
                    };
                    let sel = self.sel.clone();
                    if let Some(p) = self.pos_of(&sel) {
                        self.checkpoint();
                        self.set_pos(&sel, [p[0] + d[0], p[1] + d[1]]);
                    }
                }
                KeyCode::Escape => self.sel = Sel::None,
                KeyCode::F1 => self.modal = Modal::Keys,
                _ => {}
            }
        }
        None
    }
}

/// A new stage: a back layer, the characters, and the three camera nodes.
fn empty_stage(name: &str) -> Stage {
    let mut slots = Ordered::default();
    for (n, x, y) in [("spectator", 751.5, 787.0), ("opponent", 335.0, 885.0), ("player", 989.5, 885.0)] {
        slots.insert(n, Slot { x, y, depth: None, scale: 1.0, parallax: [1.0, 1.0], flip_y: false, faces: None });
    }
    let mut camera = funkin_core::rmformat::stage::Camera::default();
    camera.nodes = Ordered::default();
    for (n, off) in [("player", [-100.0, -100.0]), ("opponent", [150.0, -100.0]), ("spectator", [0.0, 0.0])] {
        camera.nodes.insert(n, Node::on_actor(off));
    }
    Stage {
        format: funkin_core::rmformat::stage::FORMAT.into(),
        version: funkin_core::rmformat::stage::VERSION.into(),
        name: name.to_owned(),
        zoom: 1.0,
        library: None,
        camera,
        layers: vec![
            Layer { id: "back".into(), parallax: [1.0, 1.0], items: vec![], slots: vec![] },
            Layer { id: "characters".into(), parallax: [1.0, 1.0], items: vec![], slots: vec!["spectator".into(), "opponent".into(), "player".into()] },
        ],
        slots,
        extra: Default::default(),
    }
}

/// Folders of `dir` that hold `file`.
fn list_dirs(dir: &std::path::Path, file: &str) -> Vec<String> {
    let mut out: Vec<String> = funkin_core::vfs::read_dir(dir)
        .map(|l| l.into_iter().filter(|e| funkin_core::vfs::is_file(&e.path.join(file))).filter_map(|e| e.path.file_name().map(|n| n.to_string_lossy().into_owned())).collect())
        .unwrap_or_default();
    out.sort_by_key(|s| s.to_lowercase());
    out.dedup();
    out
}

/// Every song with the stage it uses.
fn song_stages(registry: &SongRegistry) -> Vec<(String, String)> {
    let mut out = vec![];
    for id in registry.list_song_ids() {
        let stage = match registry.rm_song(&id) {
            Some(Ok(s)) => s.to_runtime("default").map(|(m, _)| m.play_data.stage).unwrap_or_default(),
            _ => registry.load_song(&id).ok().and_then(|s| s.variations.get("default").map(|v| v.metadata.play_data.stage.clone())).unwrap_or_default(),
        };
        out.push((id, stage));
    }
    out.sort();
    out
}
