//! The RM character editor: edits a character's `character.json` (the RM
//! character format) in the glass theme. The character is built by the same
//! code the game loads characters with, so what you see is what a song shows:
//! its animations with their offsets, its feet on the slot, which way it faces
//! on each side, its camera and mouth points, and its health icon and colour.

pub mod preview;
mod view;

use std::path::PathBuf;
use std::time::Instant;

use funkin_core::chardoc::CharDoc;
use funkin_core::rmformat::character::{Anim, Character, Death, Icon as CharIcon, Sheet};
use funkin_core::rmformat::Ordered;
use funkin_core::song::SongRegistry;
use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::rm_char::preview::{Preview, Role};
use crate::gfx::Gfx;
use crate::glass::Glass;
use crate::rm_chart::Backdrop;

pub enum Outcome {
    Quit,
    /// Play a song with the character as it is in the editor.
    Test(Box<funkin_core::state::PlayRequest>),
}

pub(crate) enum Drag {
    None,
    Pan { m0: (f32, f32), c0: [f32; 2] },
    /// Moving the shown animation's offset (or the whole character with Shift).
    Offset { m0: (f32, f32), orig: [f64; 2], whole: bool, moved: bool },
    /// Moving a point.
    Point { name: String, m0: (f32, f32), orig: [f64; 2], moved: bool },
}

pub(crate) enum Modal {
    None,
    Open { filter: String },
    NewChar { name: String, image: String },
    AddAnim { name: String, prefix: String, sheet: usize },
    AddPoint { name: String },
    Keys,
}

/// The tools on the canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Tool {
    Offset,
    Point,
    Pan,
}

/// Animation groups in the list.
pub(crate) fn anim_group(name: &str) -> usize {
    if name == "idle" || name.starts_with("dance") {
        0
    } else if name.starts_with("sing") {
        1
    } else {
        2
    }
}

/// Point colours: the camera point, the mouth point, then the rest in turn.
pub(crate) fn point_color(name: &str, i: usize) -> [f32; 4] {
    use crate::glass::rgba;
    match name {
        "camera" => rgba(0xff4fa3, 1.0),
        "mouth" => rgba(0x5cf0a0, 1.0),
        _ => [rgba(0xffd36b, 1.0), rgba(0x9fe0ff, 1.0), rgba(0xff8a5c, 1.0), rgba(0xb05cff, 1.0)][i % 4],
    }
}

/// `#rrggbb` as a colour.
pub(crate) fn hex(s: &str) -> Option<[f32; 4]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([((n >> 16) & 255) as f32 / 255.0, ((n >> 8) & 255) as f32 / 255.0, (n & 255) as f32 / 255.0, 1.0])
}

pub struct RmCharEditor {
    pub(crate) g: Glass,
    pub(crate) bg: Option<Backdrop>,
    pub(crate) root: PathBuf,
    pub(crate) id: String,
    pub(crate) ch: Character,
    pub(crate) dirty: bool,
    pub(crate) saved_at: Option<Instant>,
    pub(crate) save_path: Option<PathBuf>,
    pub(crate) status: Option<(String, f32, bool)>,
    undo: Vec<Character>,
    redo: Vec<Character>,
    pub(crate) preview: Preview,
    key: String,
    /// The animation being edited.
    pub(crate) anim: String,
    pub(crate) tool: Tool,
    pub(crate) insp: usize,
    /// How tall the Character tab's settings came out, for its scroll bar.
    char_h: f32,
    pub(crate) modal: Modal,
    /// The view: the world point in the middle of the canvas, and its zoom.
    pub(crate) center: [f32; 2],
    pub(crate) zoom: f32,
    pub(crate) refit: bool,
    /// 0: shown as the opponent (left), 1: as the player (right).
    pub(crate) side: usize,
    pub(crate) ghost: bool,
    pub(crate) onion: bool,
    pub(crate) show_feet: bool,
    pub(crate) show_box: bool,
    pub(crate) show_health: bool,
    pub(crate) show_points: bool,
    /// The dance preview.
    pub(crate) dance_on: bool,
    pub(crate) bpm: f64,
    dance_t: f32,
    pub(crate) dance_beat: i64,
    pub(crate) drag: Drag,
    pub(crate) tip: bool,
    pub(crate) char_list: Vec<String>,
    /// Songs to test with: id and its (player, opponent, spectator).
    pub(crate) songs: Vec<(String, [String; 3])>,
    pub(crate) test_song: usize,
    /// The frame names each sheet has (by sheet index), for the prefix pickers.
    pub(crate) sel_point: Option<String>,
    tex_mark: usize,
    pending: Option<String>,
    quit: bool,
    music: crate::glass::EditorMusic,
}

impl RmCharEditor {
    pub fn new(gfx: &mut Gfx, assets: &Assets, registry: &SongRegistry, open: Option<&str>) -> Self {
        let tex_mark = gfx.texture_mark();
        let root = assets.root().to_path_buf();
        let mut ed = Self {
            g: Glass::new(gfx),
            bg: crate::rm_chart::backdrop(gfx, assets),
            root: root.clone(),
            id: String::new(),
            ch: empty_character(""),
            dirty: false,
            saved_at: None,
            save_path: None,
            status: None,
            undo: vec![],
            redo: vec![],
            preview: Preview::new(assets),
            key: String::new(),
            anim: String::new(),
            tool: Tool::Offset,
            insp: 0,
            char_h: 1000.0,
            modal: Modal::None,
            center: [640.0, 500.0],
            zoom: 0.5,
            refit: true,
            side: 0,
            ghost: true,
            onion: false,
            show_feet: true,
            show_box: false,
            show_health: true,
            show_points: true,
            dance_on: false,
            bpm: 120.0,
            dance_t: 0.0,
            dance_beat: 0,
            drag: Drag::None,
            tip: true,
            char_list: list_chars(&root),
            songs: song_casts(registry),
            test_song: 0,
            sel_point: None,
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
        format!("RM Engine - Character Editor - {}{}", self.display_name(), if self.dirty { " *" } else { "" })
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
        funkin_core::stage::set_character_override(None);
        self.g.input.focus_lost();
        self.key.clear();
        self.preview.invalidate();
    }

    pub fn close(&mut self, gfx: &mut Gfx, audio: &crate::audio::Audio) {
        self.music.stop(audio);
        funkin_core::stage::set_character_override(None);
        gfx.release_textures(self.tex_mark);
    }

    // ------------------------------------------------------------------
    // Loading and saving
    // ------------------------------------------------------------------

    pub(crate) fn load(&mut self, id: &str) {
        let rm = funkin_core::stage::rm_character_path(&self.root, id);
        let ch = if funkin_core::vfs::exists(&rm) {
            funkin_core::vfs::read_to_string(&rm).map_err(|e| e.to_string()).and_then(|t| Character::parse(t.strip_prefix('\u{feff}').unwrap_or(&t)))
        } else {
            funkin_core::stage::character_json(&self.root, id).map_err(|e| e.to_string()).and_then(|v| Character::from_vslice(&v, funkin_core::rmformat::Source::VSlice))
        };
        match ch {
            Ok(c) => {
                self.ch = c;
                self.id = id.to_owned();
                self.save_path = Some(funkin_core::vfs::from_mod(&rm).map(|m| m.join("characters").join(id).join("character.json")).unwrap_or(rm));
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
        self.key.clear();
        self.preview.invalidate();
        self.preview.anim.clear();
        self.refit = true;
        self.modal = Modal::None;
        self.sel_point = None;
        self.anim = self.idle_name();
        self.dance_on = false;
        // Songs this character is in first, for "Test with song".
        let id = self.id.clone();
        self.songs.sort_by_key(|(s, c)| (!c.contains(&id), s.clone()));
        self.test_song = 0;
        if let Some((_, c)) = self.songs.first() {
            if c[0] == id {
                self.side = 1;
            } else if c[1] == id {
                self.side = 0;
            }
        }
    }

    /// The animation the character rests in.
    pub(crate) fn idle_name(&self) -> String {
        if let Some(s) = &self.ch.dance.start {
            if self.ch.anims.get(s).is_some() {
                return s.clone();
            }
        }
        for n in ["idle", "danceRight", "danceLeft"] {
            if self.ch.anims.get(n).is_some() {
                return n.into();
            }
        }
        self.ch.anims.iter().next().map(|(k, _)| k.to_string()).unwrap_or_default()
    }

    pub(crate) fn new_char(&mut self, name: &str, image: &str) {
        let id = name.trim().replace(' ', "-");
        if id.is_empty() {
            return;
        }
        self.ch = empty_character(name.trim());
        if !image.trim().is_empty() {
            let image = image.trim();
            let at = match image.strip_prefix('/') {
                Some(rel) => self.root.join(rel),
                None => self.root.join("characters").join(&id).join(image),
            };
            self.ch.sheets[0].image = image.to_owned();
            if at.join("Animation.json").is_file() {
                self.ch.sheets[0].kind = "atlas".into();
            }
        }
        self.id = id.clone();
        self.save_path = Some(self.root.join("characters").join(&id).join("character.json"));
        self.after_load();
        self.dirty = true;
        self.flash(&format!("New character {id}: pick a sheet and the frames for each animation, then save"), false);
    }

    /// A file dropped on the window: a Psych Engine character is imported.
    pub fn on_file_drop(&mut self, path: std::path::PathBuf) {
        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
            self.import_psych(&path);
        } else {
            self.flash("Drop a Psych Engine character (.json) to import it", true);
        }
    }

    /// Import a Psych Engine character file as a new RM character in
    /// `characters/<id>/`, copying its sheets and health icon in.
    pub(crate) fn import_psych(&mut self, path: &std::path::Path) {
        let (v, src) = match crate::psych::character::import_file(path, &self.root) {
            Ok(x) => x,
            Err(e) => return self.flash(&format!("Couldn't import: {e}"), true),
        };
        let mut ch = match Character::from_vslice(&v, funkin_core::rmformat::Source::Psych) {
            Ok(c) => c,
            Err(e) => return self.flash(&format!("Couldn't import: {e}"), true),
        };
        let id = path.file_stem().map(|s| s.to_string_lossy().trim().replace(' ', "-")).unwrap_or_default();
        if id.is_empty() {
            return;
        }
        let dir = self.root.join("characters").join(&id);
        if dir.join("character.json").exists() {
            return self.flash(&format!("characters/{id}/ already exists: rename the Psych file first"), true);
        }
        let _ = std::fs::create_dir_all(&dir);
        // A Psych mod keeps images in `images/` (some under `shared/images/`).
        let find = |spec: &str, ext: &str| -> Option<std::path::PathBuf> {
            ["images", "shared/images"].iter().map(|d| src.join(d).join(format!("{spec}.{ext}"))).find(|p| p.exists()).or_else(|| {
                let p = src.join("images").join(spec);
                (ext.is_empty() && p.is_dir()).then_some(p)
            })
        };
        let mut missing = vec![];
        for sh in ch.sheets.iter_mut() {
            let stem = sh.image.rsplit('/').next().unwrap_or(&sh.image).to_owned();
            let mut found = false;
            for ext in ["png", "xml", "txt", "json"] {
                if let Some(p) = find(&sh.image, ext).filter(|p| p.is_file()) {
                    found |= std::fs::copy(&p, dir.join(format!("{stem}.{ext}"))).is_ok();
                }
            }
            // An Animate atlas is a folder.
            if let Some(folder) = find(&sh.image, "") {
                found |= copy_dir(&folder, &dir.join(&stem)).is_ok();
            }
            if found {
                sh.image = stem;
            } else {
                missing.push(sh.image.clone());
            }
        }
        let icon_id = ch.icon.as_ref().and_then(|i| i.image.clone()).unwrap_or_else(|| id.clone());
        let icon = find(&format!("icons/icon-{icon_id}"), "png").or_else(|| find(&format!("icons/{icon_id}"), "png"));
        if icon.is_some_and(|i| std::fs::copy(&i, dir.join("icon.png")).is_ok()) {
            if let Some(i) = ch.icon.as_mut() {
                i.image = None;
            }
        }
        self.checkpoint();
        self.ch = ch;
        self.id = id.clone();
        self.save_path = Some(dir.join("character.json"));
        self.after_load();
        self.dirty = true;
        if missing.is_empty() {
            self.flash(&format!("Imported {id} from Psych Engine: check the offsets, then save"), false);
        } else {
            self.flash(&format!("Imported {id}, but these sheets weren't found: {}", missing.join(", ")), true);
        }
    }

    pub(crate) fn display_name(&self) -> String {
        if self.ch.name.is_empty() {
            self.id.clone()
        } else {
            self.ch.name.clone()
        }
    }

    pub(crate) fn save(&mut self, pick: bool) {
        let path = match (&self.save_path, pick) {
            (Some(p), false) => Some(p.clone()),
            _ => crate::file_dialog::save_dialog("character.json", "RM character", &["json"]),
        };
        let Some(path) = path else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match std::fs::write(&path, self.ch.to_pretty()) {
            Ok(()) => {
                self.dirty = false;
                self.saved_at = Some(Instant::now());
                self.save_path = Some(path.clone());
                if !self.char_list.contains(&self.id) {
                    self.char_list.push(self.id.clone());
                    self.char_list.sort_by_key(|s| s.to_lowercase());
                }
                self.flash(&format!("Saved {}", path.display()), false);
                self.g.sound(crate::glass::UiSound::Notify);
            }
            Err(e) => self.flash(&format!("Couldn't save: {e}"), true),
        }
    }

    /// The character's own folder (where its sheets, icon and scripts go).
    pub(crate) fn char_dir(&self) -> PathBuf {
        self.save_path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| self.root.join("characters").join(&self.id))
    }

    pub(crate) fn flash(&mut self, msg: &str, error: bool) {
        if error {
            log::warn!("character editor: {msg}");
            self.g.sound(crate::glass::UiSound::Ding);
        }
        self.status = Some((msg.to_owned(), 5.0, error));
    }

    // ------------------------------------------------------------------
    // Editing
    // ------------------------------------------------------------------

    /// Make a change, keeping an undo step.
    pub(crate) fn edit(&mut self, f: impl FnOnce(&mut Character)) {
        self.checkpoint();
        f(&mut self.ch);
    }

    /// Change the shown animation.
    pub(crate) fn edit_anim(&mut self, f: impl FnOnce(&mut Anim)) {
        let n = self.anim.clone();
        self.checkpoint();
        if let Some(a) = self.ch.anims.get_mut(&n) {
            f(a);
        }
    }

    pub(crate) fn checkpoint(&mut self) {
        self.undo.push(self.ch.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    pub(crate) fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.ch, s));
            self.dirty = true;
            self.fix_selection();
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.ch, s));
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
        if self.ch.anims.get(&self.anim).is_none() {
            self.anim = self.idle_name();
        }
        if self.sel_point.as_ref().is_some_and(|p| self.ch.points.get(p).is_none()) {
            self.sel_point = None;
        }
    }

    pub(crate) fn select_anim(&mut self, name: &str) {
        self.anim = name.to_owned();
        self.dance_on = false;
        self.preview.play(name);
    }

    pub(crate) fn add_anim(&mut self, name: &str, prefix: &str, sheet: usize) {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        if self.ch.anims.get(&name).is_some() {
            self.flash(&format!("There is already an animation called {name}"), true);
            return;
        }
        let mut a = Anim::new(prefix.trim());
        if sheet > 0 {
            a.sheet = self.ch.sheets.get(sheet).map(|s| s.id.clone());
        }
        let n = name.clone();
        self.edit(|c| c.anims.insert(n, a));
        self.select_anim(&name);
        self.insp = 0;
    }

    pub(crate) fn delete_anim(&mut self) {
        let n = self.anim.clone();
        if n.is_empty() {
            return;
        }
        self.edit(|c| c.anims.0.retain(|(k, _)| *k != n));
        self.fix_selection();
        let a = self.anim.clone();
        self.select_anim(&a);
    }

    pub(crate) fn duplicate_anim(&mut self) {
        let Some(a) = self.ch.anims.get(&self.anim).cloned() else { return };
        let mut n = format!("{}-copy", self.anim);
        let mut k = 2;
        while self.ch.anims.get(&n).is_some() {
            n = format!("{}-copy{k}", self.anim);
            k += 1;
        }
        let n2 = n.clone();
        self.edit(|c| c.anims.insert(n2, a));
        self.select_anim(&n);
    }

    pub(crate) fn rename_anim(&mut self, to: &str) {
        let to = to.trim().to_owned();
        let from = self.anim.clone();
        if to.is_empty() || to == from || self.ch.anims.get(&to).is_some() {
            return;
        }
        let t2 = to.clone();
        self.edit(|c| {
            for (k, _) in c.anims.0.iter_mut() {
                if *k == from {
                    *k = t2.clone();
                }
            }
            if c.dance.start.as_deref() == Some(from.as_str()) {
                c.dance.start = Some(t2);
            }
        });
        self.anim = to;
    }

    pub(crate) fn add_point(&mut self, name: &str) {
        let name = name.trim().to_owned();
        if name.is_empty() || self.ch.points.get(&name).is_some() {
            return;
        }
        let n = name.clone();
        let at = if name == "camera" { [0.0, 0.0] } else { [0.0, -200.0] };
        self.edit(|c| c.points.insert(n, at));
        self.sel_point = Some(name);
        self.insp = 2;
    }

    pub(crate) fn delete_point(&mut self, name: &str) {
        let n = name.to_owned();
        self.edit(|c| c.points.0.retain(|(k, _)| *k != n));
        self.fix_selection();
    }

    /// Nudge the shown animation's offset (or the anchor with `whole`).
    pub(crate) fn nudge(&mut self, d: [f64; 2], whole: bool) {
        if whole {
            self.edit(|c| {
                c.anchor[0] += d[0];
                c.anchor[1] += d[1];
            });
        } else if let Some(sel) = self.sel_point.clone() {
            self.edit(|c| {
                if let Some(p) = c.points.get_mut(&sel) {
                    p[0] += d[0];
                    p[1] += d[1];
                }
            });
        } else {
            // Moving the drawn character right is a smaller x offset.
            let m = self.editing_mirrored();
            self.edit_anim(|a| {
                let o = if m { a.offset_mirrored.get_or_insert(a.offset) } else { &mut a.offset };
                o[0] -= d[0];
                o[1] -= d[1];
            });
        }
    }

    /// Whether the shown offset is the animation's mirrored one (the
    /// character is mirrored here and the animation has its own offset for it).
    pub(crate) fn editing_mirrored(&self) -> bool {
        self.mirrored_on(self.side) && self.ch.anims.get(&self.anim).is_some_and(|a| a.offset_mirrored.is_some())
    }

    /// The shown animation's offset as drawn now.
    pub(crate) fn shown_offset(&self) -> Option<[f64; 2]> {
        let a = self.ch.anims.get(&self.anim)?;
        Some(if self.editing_mirrored() { a.offset_mirrored.unwrap_or(a.offset) } else { a.offset })
    }

    // ------------------------------------------------------------------
    // The preview
    // ------------------------------------------------------------------

    pub(crate) fn role(&self) -> Role {
        if self.side == 1 {
            Role::Player
        } else {
            Role::Opponent
        }
    }

    /// Whether the character is mirrored on the side it's shown on.
    pub(crate) fn mirrored_on(&self, side: usize) -> bool {
        let want = if side == 1 { "left" } else { "right" };
        self.ch.other_side == "mirror" && self.ch.faces.as_deref().is_some_and(|f| f != want)
    }

    fn sync(&mut self, gfx: &mut Gfx, assets: &Assets) {
        if self.id.is_empty() {
            return;
        }
        let v = funkin_core::stage::rm_character_runtime(&self.root, &self.id, &self.ch);
        let doc = match CharDoc::from_value(&v) {
            Ok(d) => d,
            Err(e) => {
                self.preview.error = Some(e);
                return;
            }
        };
        let role = self.role();
        let key = format!("{}|{}", v, self.side);
        let changed = key != self.key;
        self.key = key;
        if changed {
            self.preview.sync(gfx, assets, &doc, None, &self.id, role);
            if let Some(a) = self.preview.actor.as_mut() {
                // `other_side: mirror` flips the art on the side it doesn't face.
                if self.ch.other_side == "mirror" {
                    let want = if self.side == 1 { "left" } else { "right" };
                    if self.ch.faces.as_deref().is_some_and(|f| f != want) {
                        a.flip_x = !a.flip_x;
                        for (n, an) in self.ch.anims.iter() {
                            if let Some(o) = an.offset_mirrored {
                                a.set_anim_offsets(n, o[0] as f32, o[1] as f32);
                            }
                        }
                        a.refresh_offsets();
                    }
                }
                if self.preview.anim.is_empty() || !a.has_anim(&self.anim) {
                    if a.has_anim(&self.anim) {
                        a.play(&self.anim, true, false);
                        self.preview.anim = self.anim.clone();
                    }
                } else if self.preview.anim != self.anim {
                    a.play(&self.anim, true, false);
                    self.preview.anim = self.anim.clone();
                }
            }
        }
        if self.refit {
            self.refit = false;
            self.fit_view();
        }
    }

    /// Where the feet stand in the world.
    pub(crate) fn feet(&self) -> [f32; 2] {
        let s = self.preview.slot(self.role());
        [s.position[0] as f32, s.position[1] as f32]
    }

    /// The character's middle in the world (what the camera point is measured from).
    pub(crate) fn middle(&self) -> Option<[f32; 2]> {
        let a = self.preview.actor.as_ref()?;
        let [w, h] = a.size();
        Some([a.x + w / 2.0, a.y + h / 2.0])
    }

    /// Where point `name` is in the world: the camera point from the
    /// character's middle (as the game aims the camera), others from the feet.
    pub(crate) fn point_pos(&self, name: &str) -> Option<[f32; 2]> {
        let p = self.ch.points.get(name)?;
        let base = if name == "camera" { self.middle()? } else { self.feet() };
        let sign = if name != "camera" && self.preview.actor.as_ref().is_some_and(|a| a.flip_x != self.ch.flip) { -1.0 } else { 1.0 };
        Some([base[0] + p[0] as f32 * sign, base[1] + p[1] as f32])
    }

    /// Show the whole character.
    pub(crate) fn fit_view(&mut self) {
        let vp = view::viewport();
        let Some(a) = self.preview.actor.as_ref() else {
            self.center = self.feet();
            self.zoom = 0.5;
            return;
        };
        let [w, h] = a.size();
        self.zoom = ((vp[2] - 80.0) / w.max(1.0)).min((vp[3] - 120.0) / h.max(1.0)).clamp(0.05, 3.0);
        self.center = [a.x + w / 2.0, a.y + h / 2.0 + 20.0 / self.zoom];
    }

    // ------------------------------------------------------------------
    // Test with a song
    // ------------------------------------------------------------------

    pub(crate) fn test(&mut self) -> Option<Outcome> {
        let Some((song, cast)) = self.songs.get(self.test_song).cloned() else {
            self.flash("No songs to test with", true);
            return None;
        };
        let slot = if self.side == 1 { 0 } else { 1 };
        let instead = if cast[slot].is_empty() { if slot == 0 { "bf" } else { "dad" }.to_owned() } else { cast[slot].clone() };
        funkin_core::stage::set_character_override(Some((instead, self.id.clone(), self.ch.clone())));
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

    fn update_preview(&mut self, dt: f32) {
        if self.dance_on {
            let spb = 60.0 / self.bpm.clamp(20.0, 400.0) as f32;
            self.dance_t += dt;
            while self.dance_t >= spb {
                self.dance_t -= spb;
                self.dance_beat += 1;
                let every = self.ch.dance.every.max(0.25);
                if (self.dance_beat as f64 % every).abs() < 1e-9 || every < 1.0 {
                    if let Some(a) = self.preview.actor.as_mut() {
                        a.bop(true);
                        self.preview.anim = a.current().to_owned();
                    }
                }
            }
            if let Some(a) = self.preview.actor.as_ref() {
                self.anim = a.current().to_owned();
            }
        }
        self.preview.update(dt);
    }

    pub(crate) fn toggle_dance(&mut self) {
        self.dance_on = !self.dance_on;
        self.dance_t = 0.0;
        self.dance_beat = 0;
        if let Some(a) = self.preview.actor.as_mut() {
            a.paused = false;
            if self.dance_on {
                a.bop(true);
            }
        }
        self.preview.paused = false;
        if !self.dance_on {
            let n = self.anim.clone();
            self.select_anim(&n);
        }
    }

    pub(crate) fn request_load(&mut self, id: &str) {
        self.pending = Some(id.to_owned());
    }

    pub(crate) fn request_quit(&mut self) {
        self.quit = true;
    }

    /// Step through the shown animation's list (`d`: +1 next, -1 previous).
    fn step_anim(&mut self, d: i32) {
        let names = self.anim_order();
        if names.is_empty() {
            return;
        }
        let i = names.iter().position(|n| *n == self.anim).unwrap_or(0) as i32;
        let j = (i + d).rem_euclid(names.len() as i32) as usize;
        let n = names[j].clone();
        self.select_anim(&n);
    }

    /// Animation names in list order (grouped).
    pub(crate) fn anim_order(&self) -> Vec<String> {
        let mut out = vec![];
        for g in 0..3 {
            for (k, _) in self.ch.anims.iter() {
                if anim_group(k) == g {
                    out.push(k.to_string());
                }
            }
        }
        out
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
                KeyCode::KeyD if ctrl => self.duplicate_anim(),
                KeyCode::KeyO if ctrl => self.modal = Modal::Open { filter: String::new() },
                KeyCode::Delete => self.delete_anim(),
                KeyCode::KeyV => self.tool = Tool::Offset,
                KeyCode::KeyP => self.tool = Tool::Point,
                KeyCode::KeyH => self.tool = Tool::Pan,
                KeyCode::KeyF => self.fit_view(),
                KeyCode::KeyG => self.ghost = !self.ghost,
                KeyCode::KeyO => self.onion = !self.onion,
                KeyCode::Space => self.preview.toggle_pause(),
                KeyCode::Comma => self.preview.step(-1),
                KeyCode::Period => self.preview.step(1),
                KeyCode::KeyW => self.step_anim(-1),
                KeyCode::KeyS => self.step_anim(1),
                KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::ArrowUp | KeyCode::ArrowDown => {
                    let step = if shift { 10.0 } else { 1.0 };
                    let d = match k {
                        KeyCode::ArrowLeft => [-step, 0.0],
                        KeyCode::ArrowRight => [step, 0.0],
                        KeyCode::ArrowUp => [0.0, -step],
                        _ => [0.0, step],
                    };
                    self.nudge(d, ctrl);
                }
                KeyCode::Escape => self.sel_point = None,
                KeyCode::F1 => self.modal = Modal::Keys,
                _ => {}
            }
        }
        None
    }
}

/// A new character: one sheet and the usual animations.
/// Copy a folder and everything in it.
fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let t = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &t)?;
        } else {
            std::fs::copy(e.path(), t)?;
        }
    }
    Ok(())
}

fn empty_character(name: &str) -> Character {
    let mut anims = Ordered::default();
    for (n, p) in [("idle", "idle"), ("singLEFT", "left"), ("singDOWN", "down"), ("singUP", "up"), ("singRIGHT", "right")] {
        anims.insert(n, Anim::new(p));
    }
    let mut points = Ordered::default();
    points.insert("camera", [0.0, 0.0]);
    Character {
        format: funkin_core::rmformat::character::FORMAT.into(),
        version: funkin_core::rmformat::character::VERSION.into(),
        name: name.to_owned(),
        sheets: vec![Sheet { id: "main".into(), image: String::new(), kind: "sparrow".into() }],
        scale: 1.0,
        smooth: true,
        flip: false,
        faces: Some("right".into()),
        other_side: "keep".into(),
        parallax: [1.0, 1.0],
        anchor: [0.0, 0.0],
        hitbox: None,
        anims,
        dance: Default::default(),
        sing: Default::default(),
        points,
        icon: Some(CharIcon { image: None, scale: 1.0, flip: false, smooth: true, offset: [0.0; 2], color: None }),
        death: Some(Death { camera: [0.0; 2], zoom: 1.0, delay: 0.0 }),
        extra: Default::default(),
    }
}

/// Character folders (`characters/<id>/character.json`).
pub(crate) fn list_chars(root: &std::path::Path) -> Vec<String> {
    let dir = root.join("characters");
    let mut out: Vec<String> = funkin_core::vfs::read_dir(&dir)
        .map(|l| l.into_iter().filter(|e| funkin_core::vfs::is_file(&e.path.join("character.json"))).filter_map(|e| e.path.file_name().map(|n| n.to_string_lossy().into_owned())).collect())
        .unwrap_or_default();
    out.sort_by_key(|s| s.to_lowercase());
    out.dedup();
    out
}

/// Every song with its player, opponent and spectator.
fn song_casts(registry: &SongRegistry) -> Vec<(String, [String; 3])> {
    let mut out = vec![];
    for id in registry.list_song_ids() {
        let chars = match registry.rm_song(&id) {
            Some(Ok(s)) => s.to_runtime("default").map(|(m, _)| m.play_data.characters),
            _ => registry.load_song(&id).ok().and_then(|s| s.variations.get("default").map(|v| v.metadata.play_data.characters.clone())),
        };
        if let Some(c) = chars {
            out.push((id, [c.player.clone(), c.opponent.clone(), c.girlfriend.clone()]));
        }
    }
    out.sort();
    out
}
