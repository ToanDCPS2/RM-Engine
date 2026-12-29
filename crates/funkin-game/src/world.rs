//! The game world behind the HUD: a stage (`Stage.hx`), its three characters
//! (`BaseCharacter.hx`), and the game camera driven by song events.

use std::collections::HashMap;
use funkin_core::camera::GameCamera;
use funkin_core::play::NoteDirection;
use funkin_core::song::SongEventData;
use funkin_core::stage::{load_character, load_stage, StageCharacter, StageData, StageProp};

use crate::actor::Actor;
use crate::assets::Assets;
use crate::gfx::Gfx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharType {
    Bf,
    Dad,
    Gf,
}

/// A finished animation goes on into its `<name>-hold`, or its `<name>-loop`
/// (Psych Engine's name for it), when the character has one.
fn play_follow_up(a: &mut Actor) {
    let cur = a.current();
    if !a.finished() || cur.ends_with("-hold") || cur.ends_with("-loop") {
        return;
    }
    if let Some(next) = ["-hold", "-loop"].map(|e| format!("{cur}{e}")).into_iter().find(|n| a.has_anim(n)) {
        a.play(&next, false, false);
    }
}

pub struct Character {
    pub actor: Actor,
    pub kind: CharType,
    sing_time_steps: f64,
    /// A sung note cuts off an animation still playing (`hey`, `ugh`); false:
    /// that one finishes first, as in the base game.
    pub sing_interrupts: bool,
    pub(crate) hold_timer: f64,
    pub focus: [f64; 2],
    /// The stage slot's camera offsets (kept for [`Character::psych_focus`]).
    pub slot_cam: [f64; 2],
    /// The character id (`characterId`).
    pub id: String,
    /// `getDeathCameraOffsets`, `getDeathCameraZoom`, `getDeathPreTransitionDelay`.
    pub death: funkin_core::stage::DeathData,
    /// Where the game over camera looks (`GameOverSubState.setCameraTarget`).
    pub death_focus: [f64; 2],
    /// Where the stage put the feet, from the character's own x and y.
    pub feet: [f32; 2],
    /// `Bopper.originalPosition`: where the stage put the character
    /// (`resetPosition` returns it there).
    pub original: [f32; 2],
    /// The character file's scale and camera offsets (for [`Character::place`]).
    pub data_scale: f64,
    pub data_cam: [f64; 2],
    /// The character file's `hitbox`: corner from the feet, then size.
    pub hitbox: Option<[f64; 4]>,
    /// RM `other_side: mirror` on the side its art doesn't face: drawn
    /// flipped, with left and right sings swapped.
    pub mirrored: bool,
    /// RM camera drift from the character file (`None`: the slot's).
    parallax: Option<[f64; 2]>,
    /// In a converted Psych song: poses restart on every step of a hold and
    /// end by Psych's timing ([`Character::hold_tick`]).
    psych: bool,
    /// The game's own character, not one a mod brought.
    built_in: bool,
}

/// `sing_duration` of Psych's own characters, for the ones both games have.
fn psych_sing_steps(id: &str) -> f64 {
    let d = match id {
        "dad" | "darnell" | "darnell-blazin" | "nene" => 6.1,
        "pico-blazin" => 999.0,
        _ => 4.0,
    };
    1.1 * d
}

fn dir_upper(d: NoteDirection) -> &'static str {
    ["LEFT", "DOWN", "UP", "RIGHT"][d.index() % 4]
}

/// Psych Engine's note kind whose singer does their "hey" (Girlfriend: "cheer") instead.
pub const HEY_NOTE: &str = "Hey!";

impl Character {
    /// The sing direction as drawn: a mirrored character's left is its right.
    fn sing_dir(&self, d: NoteDirection) -> &'static str {
        match (self.mirrored, dir_upper(d)) {
            (true, "LEFT") => "RIGHT",
            (true, "RIGHT") => "LEFT",
            (_, x) => x,
        }
    }
}

/// A character's `codenameAtlas`: `Some(true)` through its stage matrix,
/// `Some(false)` from its bounds' corner, `None` for other characters.
fn cne_atlas_mode(mode: &str) -> Option<bool> {
    match mode {
        "stage" => Some(true),
        "bounds" => Some(false),
        _ => None,
    }
}

/// `CharacterDataParser.fetchCharacter(id)`: a character on its own, not in a
/// stage slot (scripts place it), scaled and flipped by its data and in its idle.
pub fn character_actor(gfx: &mut Gfx, assets: &Assets, id: &str) -> Result<Actor, String> {
    let data = load_character(&assets.root, id).map_err(|e| e.to_string())?;
    let mut actor = Actor::animated(gfx, assets, id, &data.render_type, &data.asset_path, None, &data.animations, !data.is_pixel)?;
    actor.should_bop = false;
    actor.cne_atlas = cne_atlas_mode(&data.codename_atlas);
    actor.char_dance = true;
    actor.set_swf_mode(true);
    actor.dance_every = data.dance_every;
    actor.global_offsets = [data.offsets[0] as f32, data.offsets[1] as f32];
    actor.flip_x = data.flip_x;
    actor.bop(true);
    actor.update_hitbox();
    let s = data.scale as f32;
    actor.scale = [s, s];
    Ok(actor)
}

impl Character {

    /// `fresh`: a character a script fetched and added mid-song, whose hitbox
    /// V-Slice takes before its idle frame shows (the sheet's first frame).
    fn load(gfx: &mut Gfx, assets: &Assets, id: &str, kind: CharType, slot: &StageCharacter, fresh: bool) -> Result<Self, String> {
        let data = load_character(&assets.root, id).map_err(|e| e.to_string())?;
        let mut actor = Actor::animated(
            gfx,
            assets,
            id,
            &data.render_type,
            &data.asset_path,
            None,
            &data.animations,
            !data.is_pixel,
        )?;
        actor.should_bop = false;
        actor.cne_atlas = cne_atlas_mode(&data.codename_atlas);
        actor.set_swf_mode(true);
        actor.dance_every = data.dance_every;
        actor.global_offsets = [data.offsets[0] as f32, data.offsets[1] as f32];
        actor.flip_x = if kind == CharType::Bf { !data.flip_x } else { data.flip_x };

        // resetCharacter: dance into the idle, then updateHitbox against it.
        actor.bop(true);
        actor.update_hitbox();
        // No idle to dance into (a death-only character): the sheet's first frame.
        if actor.current().is_empty() {
            actor.sheet_hitbox();
        }
        // MultiSparrowCharacter: the combined sheet's hitbox stays on its first
        // frame for placement (Indie Cross's bf offsets rely on it), as does a
        // fresh character's.
        if fresh || data.render_type == "multisparrow" {
            actor.first_frame_hitbox();
        }

        let death = data.death.clone().unwrap_or_default();
        let mut c = Self {
            actor,
            kind,
            sing_time_steps: data.sing_time,
            sing_interrupts: data.rm_sing_interrupts,
            hold_timer: 0.0,
            focus: [0.0, 0.0],
            slot_cam: [0.0, 0.0],
            id: id.to_owned(),
            death,
            death_focus: [0.0, 0.0],
            feet: [0.0, 0.0],
            original: [0.0, 0.0],
            data_scale: data.scale,
            data_cam: data.camera_offsets,
            hitbox: data.rm_hitbox,
            mirrored: false,
            parallax: (data.rm_parallax != [1.0, 1.0]).then_some(data.rm_parallax),
            psych: false,
            built_in: funkin_core::vfs::from_mod(&funkin_core::stage::rm_character_path(&assets.root, id)).is_none(),
        };
        // `other_side: mirror`: the player's side faces left, the opponent's right.
        let side_faces = match kind {
            CharType::Bf => Some("left"),
            CharType::Dad => Some("right"),
            CharType::Gf => None,
        };
        if let (true, Some(f), Some(want)) = (data.rm_other_side == "mirror", data.rm_faces.as_deref(), side_faces) {
            if f != want {
                c.mirrored = true;
                c.actor.flip_x = !c.actor.flip_x;
                // Animations with their own offset for the mirrored side.
                for an in data.animations.iter() {
                    if let Some(o) = an.offsets_mirrored {
                        c.actor.set_anim_offsets(&an.name, o[0] as f32, o[1] as f32);
                    }
                }
                c.actor.refresh_offsets();
            }
        }
        c.place(slot);
        if let Some(a) = &data.starting_animation {
            c.actor.play(a, true, false);
        }
        log::debug!("character {id}: size {:?} pos ({}, {}) focus {:?}", c.actor.size(), c.actor.x, c.actor.y, c.focus);
        Ok(c)
    }

    /// `Stage.addCharacter` + `BaseCharacter.setScale`: feet on the slot's
    /// position, scale, scroll, zIndex, and the camera points from the slot.
    /// (The stage editor calls it again when a slot moves.)
    pub fn place(&mut self, slot: &StageCharacter) {
        let actor = &mut self.actor;
        let s = (self.data_scale * slot.scale) as f32;
        actor.scale = [s, s];
        let [w, h] = actor.size();
        actor.x = slot.position[0] as f32 - w / 2.0 + actor.global_offsets[0];
        actor.y = slot.position[1] as f32 - h + actor.global_offsets[1];
        self.feet = [w / 2.0 - actor.global_offsets[0], h - actor.global_offsets[1]];
        let scroll = self.parallax.unwrap_or(slot.scroll);
        actor.scroll = [scroll[0] as f32, scroll[1] as f32];
        actor.z_index = slot.z_index;
        let dc = self.data_cam;
        self.slot_cam = slot.camera_offsets;
        self.focus = match slot.rm_camera_node {
            // An RM stage's fixed camera node for this slot.
            Some(n) => n,
            None => [(actor.x + w / 2.0) as f64 + dc[0] + slot.camera_offsets[0], (actor.y + h / 2.0) as f64 + dc[1] + slot.camera_offsets[1]],
        };
        self.death_focus = [
            self.focus[0] - dc[0].trunc() - slot.camera_offsets[0].trunc() + self.death.camera_offsets[0],
            self.focus[1] - dc[1].trunc() - slot.camera_offsets[1].trunc() + self.death.camera_offsets[1],
        ];
        self.original = [actor.x, actor.y];
    }

    fn is_singing(&self) -> bool {
        let c = self.actor.current();
        c.starts_with("sing") && !c.ends_with("-end")
    }

    /// `BaseCharacter.dance`.
    pub fn dance(&mut self, force: bool) {
        // Its scripts have an `on dance` block: they take it from here.
        if let Some(l) = &mut self.actor.dance_log {
            l.push(force);
            return;
        }
        if self.actor.no_dance || self.actor.held {
            return;
        }
        if !force {
            if self.is_singing() {
                return;
            }
            let c = self.actor.current();
            if !c.starts_with("dance") && !c.starts_with("idle") && !self.actor.finished() {
                return;
            }
        }
        self.actor.bop(false);
    }

    /// Play a sing animation, over one still playing if the character file
    /// says so ([`Character::sing_interrupts`]).
    fn play_sing(&mut self, name: &str) {
        if self.sing_interrupts && self.actor.has_anim(name) {
            self.actor.unlock();
        }
        self.actor.play(name, true, false);
    }

    /// In a song from Psych or Codename the game's own characters are
    /// interrupted too, as theirs are.
    pub fn use_ported_sings(&mut self) {
        if self.built_in {
            self.sing_interrupts = true;
        }
    }

    pub fn sing(&mut self, dir: NoteDirection, miss: bool) {
        let name = format!("sing{}{}", self.sing_dir(dir), if miss { "miss" } else { "" });
        self.play_sing(&name);
        self.hold_timer = 0.0;
    }

    /// Psych's `moveCamera` point for the character where it stands now:
    /// `getMidpoint()` (after any `scaleObject`) plus its camera offsets.
    pub fn psych_focus(&self) -> [f64; 2] {
        let [w, h] = self.actor.size();
        // Rescaled by a script: Psych's x/y are half the size change off the
        // engine's (it shrinks about the middle, the engine about the feet).
        let [sx, sy] = self.actor.scale;
        let [s0x, s0y] = self.actor.psych_scale0.unwrap_or(self.actor.scale);
        let ex = if sx != 0.0 { w / sx / 2.0 * (sx - s0x) } else { 0.0 };
        let ey = if sy != 0.0 { h / sy / 2.0 * (sy - s0y) } else { 0.0 };
        [
            (self.actor.x + w / 2.0 + ex) as f64 + self.data_cam[0] + self.slot_cam[0],
            (self.actor.y + h / 2.0 + ey) as f64 + self.data_cam[1] + self.slot_cam[1],
        ]
    }

    /// `BaseCharacter.playSingAnimation(dir, miss, suffix)`.
    pub fn sing_suffix(&mut self, dir: NoteDirection, miss: bool, suffix: &str) {
        let suffix = if suffix.is_empty() { String::new() } else { format!("-{suffix}") };
        let name = format!("sing{}{}{suffix}", self.sing_dir(dir), if miss { "miss" } else { "" });
        self.play_sing(&name);
        self.hold_timer = 0.0;
    }

    /// `BaseCharacter.onNoteHit` / `onNoteMiss` (also ghost misses, `must_hit` true):
    /// the player's notes make BF sing, the opponent's the dad. In a converted
    /// Psych chart (`psych`) an `alt` note sings the `-alt` animation, as
    /// Psych's Alt Animation notes and alt sections do.
    /// `gf`: Girlfriend sings this one, and its side's character doesn't.
    pub fn on_note(&mut self, hit: bool, must_hit: bool, dir: NoteDirection, kind: &str, psych: bool, gf: bool, suffix: Option<&str>) {
        let mine = match self.kind {
            CharType::Bf => must_hit && !gf,
            CharType::Dad => !must_hit && !gf,
            CharType::Gf => gf,
        };
        if mine && !(hit && kind == "noanim") {
            if let Some(s) = suffix {
                // A script's own ending, as written (`-sad`).
                let name = format!("sing{}{}{s}", self.sing_dir(dir), if hit { "" } else { "miss" });
                self.play_sing(&name);
                self.hold_timer = 0.0;
            } else if psych && kind == "alt" {
                self.sing_suffix(dir, !hit, "alt");
            } else if !(hit && kind == HEY_NOTE && self.hey()) {
                self.sing(dir, !hit);
            }
        }
    }

    /// A [`HEY_NOTE`]'s pose, for as long as in Psych. False: the character has none.
    fn hey(&mut self) -> bool {
        let name = if self.kind == CharType::Gf { "cheer" } else { "hey" };
        if !self.actor.has_anim(name) {
            return false;
        }
        self.actor.play(name, true, true);
        self.hold_timer = 0.0;
        self.actor.pose_time = 0.6;
        true
    }

    pub fn on_step(&mut self, step: i64) {
        let de = self.actor.dance_every;
        if de > 0.0 && (step as f64).rem_euclid(de * 4.0) == 0.0 {
            self.dance(false);
        }
    }

    /// Follow Psych's rules, for a converted song.
    pub fn use_psych_rules(&mut self) {
        self.psych = true;
        self.actor.psych_scale0 = Some(self.actor.scale);
        if self.built_in {
            self.sing_time_steps = psych_sing_steps(&self.id);
            // An idle plays every second beat, a left and right dance every beat.
            let sways = self.actor.has_anim("danceLeft") && self.actor.has_anim("danceRight");
            self.actor.dance_every = if sways { 1.0 } else { 2.0 };
            self.stand_as_psych();
        }
    }

    /// Put one of the game's own characters exactly where Psych's stands,
    /// pose by pose, with Psych's camera point.
    fn stand_as_psych(&mut self) {
        use crate::psych::Role;
        let role = [Role::Player, Role::Opponent, Role::Girlfriend][self.kind as usize];
        let hit = self.actor.unscaled_size().map(f64::from);
        let Some(s) = crate::psych::character::stand(&self.id, role, self.data_scale, hit, self.actor.flip_x, &self.actor.stances()) else { return };
        for (name, o) in &s.offsets {
            self.actor.set_anim_offsets(name, o[0] as f32, o[1] as f32);
        }
        self.actor.refresh_offsets();
        let [w, h] = self.actor.size();
        let mid = |c: &Self| [(c.actor.x + w / 2.0) as f64, (c.actor.y + h / 2.0) as f64];
        let was = mid(self);
        // Aimed at itself, not at a fixed point of the stage's.
        let aimed = [0, 1].map(|i| (self.focus[i] - was[i] - self.data_cam[i] - self.slot_cam[i]).abs() < 0.5);
        let g = std::mem::take(&mut self.actor.global_offsets);
        self.actor.x -= g[0];
        self.actor.y -= g[1];
        self.original = [self.actor.x, self.actor.y];
        self.feet = [w / 2.0, h];
        self.data_cam = s.camera;
        self.hitbox = Some(s.hitbox);
        let now = mid(self);
        if aimed == [true; 2] {
            self.focus = [0, 1].map(|i| now[i] + self.data_cam[i] + self.slot_cam[i]);
        }
        self.death_focus = [0, 1].map(|i| self.death_focus[i] + now[i] - was[i]);
    }

    /// Psych's sustain pieces are notes of their own: each sings the pose
    /// again, unless the mod gave the character a `-hold` pose, which plays once.
    fn hold_tick(&mut self, dir: NoteDirection, suffix: &str) {
        let name = format!("sing{}{suffix}", self.sing_dir(dir));
        let hold = format!("{name}-hold");
        if self.built_in || self.actor.current() != hold {
            let name = if !self.built_in && self.actor.has_anim(&hold) { hold } else { name };
            self.play_sing(&name);
        }
        self.hold_timer = 0.0;
    }

    /// `BaseCharacter.onUpdate`. `sustaining`: this side is holding a sustain note;
    /// `keys_held`: the player is holding any note key (`isHoldingNote`).
    pub fn update(&mut self, elapsed: f64, step_ms: f64, sustaining: bool, keys_held: bool) {
        let was_finished = self.actor.finished();
        self.actor.update(elapsed as f32);
        // A held animation is over: back to dancing, a frame after its last so
        // scripts can see it finished (and change the idle first).
        if self.actor.held && was_finished && self.actor.pose_time <= 0.0 {
            self.actor.held = false;
            self.hold_timer = 0.0;
            self.dance(true);
        }
        let cur = self.actor.current().to_owned();
        // Psych's `heyTimer`: then a "hey" or "cheer" is over.
        if self.actor.pose_time > 0.0 {
            self.actor.pose_time -= elapsed;
            if self.actor.pose_time <= 0.0 && matches!(cur.as_str(), "hey" | "cheer") {
                self.actor.unlock();
                self.dance(true);
            }
        }
        // onAnimationFinished: back to the idle straight after an `-end`, combo or drop animation.
        if !was_finished
            && self.actor.finished()
            && ((cur.ends_with("-end") && !cur.starts_with("idle") && !cur.starts_with("dance")) || cur.starts_with("combo") || cur.starts_with("drop"))
        {
            self.dance(true);
        }
        play_follow_up(&mut self.actor);
        // PlayState zeroes the hold timer while a sustain is held: always for
        // the opponent, for BF only in botplay (no keys down while it sustains).
        if sustaining && !self.psych && (self.kind != CharType::Bf || !keys_held) {
            self.hold_timer = 0.0;
        }
        if self.is_singing() {
            self.hold_timer += elapsed;
            let mut sing_sec = self.sing_time_steps * step_ms / 1000.0;
            if self.actor.current().ends_with("miss") {
                if self.psych {
                    // Psych's miss poses last as long as their animation.
                    if self.actor.finished() {
                        self.hold_timer = 0.0;
                        self.dance(true);
                        return;
                    }
                    if self.kind == CharType::Bf {
                        return;
                    }
                } else {
                    sing_sec *= 2.0;
                }
            }
            let should_stop = if self.kind == CharType::Bf { !keys_held } else { true };
            if self.hold_timer > sing_sec && should_stop {
                self.hold_timer = 0.0;
                let cur = self.actor.current().to_owned();
                let base = cur.strip_suffix("-hold").or_else(|| cur.strip_suffix("-loop")).unwrap_or(&cur);
                let end = format!("{base}-end");
                if self.actor.has_anim(&end) {
                    self.actor.play(&end, false, false);
                } else {
                    self.dance(true);
                }
            }
        } else {
            self.hold_timer = 0.0;
        }
    }

    /// GF reacting to the player's combo (`playComboAnimation`).
    pub fn combo(&mut self, combo: u32) {
        let n = format!("combo{combo}");
        if self.actor.has_anim(&n) {
            self.actor.play(&n, true, true);
        }
    }

    /// `playComboDropAnimation`: the highest `drop{n}` with n <= the combo lost.
    pub fn combo_drop(&mut self, combo: u32) {
        let best = self
            .actor
            .anim_names()
            .filter_map(|n| n.strip_prefix("drop").and_then(|c| c.parse::<u32>().ok()))
            .filter(|&c| combo >= c)
            .max();
        if let Some(c) = best {
            self.actor.play(&format!("drop{c}"), true, true);
        }
    }
}

/// What Psych's play screen lists after the characters: its messages, time
/// bar (3), strums, splashes, camera point, health bar (2), icons and texts (2).
const PSYCH_HUD_PARTS: usize = 13;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Slot {
    Prop(usize),
    Char(usize),
    Trail(usize),
}

/// Whose copies a trail leaves: a character's (index into `chars`) or a sprite's (into `props`).
#[derive(Clone, Copy)]
pub enum TrailOf {
    Char(usize),
    Prop(usize),
}

/// The `stage.lights` event: the stage in the dark behind the characters, who
/// take the lights' colour (Psych 0.5's "Blammed Lights").
#[derive(Default)]
struct StageLights {
    /// How dark the stage is: now, and the fade's start and end.
    dark: [f32; 3],
    /// The characters' colours at the start of the fade, and the one they fade to.
    from: [[f32; 3]; 3],
    to: [f32; 3],
    /// Seconds into the fade, and how long it is; none: no fade.
    fade: Option<(f32, f32)>,
    /// The colour on now; none: the lights are off.
    on: Option<[f32; 3]>,
}

/// The colours "random" picks from.
const LIGHTS: [&str; 5] = ["#31A2FD", "#31FD8C", "#F794F7", "#F96D63", "#FBA633"];

/// `FunkTrail` / `FlxTrail`: fading copies of a character's recent frames
/// (Spirit's `evilTrail`), made by a script and drawn once `add`ed.
struct Trail {
    owner: TrailOf,
    tint: [f32; 3],
    z: i32,
    /// Seconds between saved frames.
    delay: f32,
    length: usize,
    alpha: f32,
    diff: f32,
    timer: f32,
    /// Newest first.
    poses: std::collections::VecDeque<crate::actor::Pose>,
}

/// A script's `FlxCamera`: its own scroll and zoom (the script usually copies
/// `camGame`'s), optionally following the game's follow point.
pub(crate) struct ExtraCam {
    pub cam: GameCamera,
    /// Its rectangle's corner on screen (`x, y`).
    pub pos: [f64; 2],
    /// `follow(point, LOCKON, lerp)`: track `camGame`'s follow point.
    pub follow: Option<f64>,
    pub alpha: f32,
    pub visible: bool,
}

impl ExtraCam {
    pub fn new(w: f64, h: f64, zoom: f64) -> Self {
        Self { cam: GameCamera::new(zoom, w, h), pos: [0.0, 0.0], follow: None, alpha: 1.0, visible: true }
    }
}

/// A character a script fetched (a prop) and gave a `characterType`: it sings
/// that side's notes like a `BaseCharacter`.
pub(crate) struct PropSinger {
    pub prop: usize,
    pub kind: CharType,
    hold: f64,
    sing_steps: f64,
}

/// Added to the order of sprites that cover the whole HUD (its parts are at 800 to 1001).
const OVER_HUD: i32 = 1_000_000;

/// How the camera over everything is moved by scripts.
pub struct TopCam {
    pub zoom: f64,
    pub angle: f64,
    pub offset: [f64; 2],
    pub alpha: f64,
    pub hidden: bool,
    /// Strength and seconds left, and this frame's offset.
    pub shake: Option<(f64, f64)>,
    shake_offset: [f64; 2],
    rng: u64,
}

impl Default for TopCam {
    fn default() -> Self {
        Self { zoom: 1.0, angle: 0.0, offset: [0.0; 2], alpha: 1.0, hidden: false, shake: None, shake_offset: [0.0; 2], rng: 0x9E37_79B9_7F4A_7C15 }
    }
}

impl TopCam {
    fn update(&mut self, elapsed: f64) {
        self.shake_offset = [0.0; 2];
        let Some((power, left)) = self.shake else { return };
        self.shake = (left > 0.0).then_some((power, left - elapsed));
        if left > 0.0 {
            for (i, size) in [crate::gfx::VIEW_W, crate::gfx::VIEW_H].into_iter().enumerate() {
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 7;
                self.rng ^= self.rng << 17;
                let r = (self.rng >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0;
                self.shake_offset[i] = r * power * size as f64 * self.zoom;
            }
        }
    }

    pub fn transform(&self) -> crate::gfx::Affine {
        use crate::gfx::{Affine, VIEW_H, VIEW_W};
        let at = |i: usize| (self.offset[i] + self.shake_offset[i]) as f32;
        Affine::translate(at(0), at(1)).then(&Affine::rotate_about(self.angle as f32, VIEW_W / 2.0, VIEW_H / 2.0)).then(&Affine::zoom_about(self.zoom as f32, VIEW_W / 2.0, VIEW_H / 2.0))
    }
}

pub struct World {
    #[allow(dead_code)]
    pub stage: StageData,
    pub(crate) props: Vec<Actor>,
    /// Props a script put on a camera other than `camGame`, with the camera:
    /// 1 `camHUD`, 2 `camCutscene`, 3+ a script's own `FlxCamera` (see `extra_cams`).
    pub(crate) screen: Vec<(usize, u64)>,
    /// Cameras scripts made (`new FlxCamera()`), camera id `3 + index`.
    pub(crate) extra_cams: Vec<ExtraCam>,
    /// The sprite the world camera follows (`camera.track`) and how fast, and
    /// the part of the picture it may move in first.
    pub(crate) tracked: Option<(usize, f64)>,
    pub(crate) still_box: Option<[f64; 4]>,
    /// The camera over everything (`camCutscene`, Psych's `camOther`).
    pub top: TopCam,
    /// `FlxG.cameras.list` order by camera id (0 game, 1 HUD, 2 cutscene, 3+ extra).
    pub(crate) cam_order: Vec<u64>,
    /// Indexed by `CharType as usize` order: bf, dad, gf.
    pub chars: [Option<Character>; 3],
    order: Vec<Slot>,
    /// When each slot was last added: equal zIndexes draw in add order, as
    /// Flixel's stable `sort(byZIndex)` over `members` keeps them.
    added: std::collections::HashMap<Slot, u64>,
    next_added: u64,
    /// HUD icons to swap in (`addCharacter` as bf / dad, or a fetched
    /// character's `initHealthIcon(isOpponent)`): side (0 player, 1 opponent)
    /// and character id.
    pub swapped: Vec<(usize, String)>,
    pub camera: GameCamera,
    /// Camera bops on the beat (`Preferences.zoomCamera`).
    pub zoom_camera: bool,
    trails: Vec<Trail>,
    lights: StageLights,
    pub(crate) singers: Vec<PropSinger>,
    /// How long characters scripts spawned have held their sing pose.
    pub(crate) spawn_holds: HashMap<usize, f64>,
    /// Sing times scripts gave spawned characters, in steps.
    spawn_sings: HashMap<usize, f64>,
    /// The last `FocusCamera` target (0 player, 1 opponent, 2 girlfriend, -1 a point).
    pub focus_char: i64,
    /// It's the player's turn: the camera was last sent to the player, or to
    /// the girlfriend on the player's side (`turn`).
    pub player_turn: bool,
    /// `cam.lock(true)` (Mixtape API): chart camera events leave the camera alone.
    pub cam_locked: bool,
    /// That event's `x`/`y` offset from the character's focus point.
    focus_offset: [f64; 2],
    /// The last `FocusCamera` event, for [`World::refocus`].
    last_focus: Option<SongEventData>,
    /// A script's camera move that section aims don't take back
    /// (`cam.focus` with `hold`), until the chart's next camera event of its own.
    pub focus_held: bool,
    /// Script sprites in front of the whole HUD (`stage.add`'s `over_hud`).
    over_hud: Vec<usize>,
    /// A converted Psych chart: the camera re-aims when the character it's on
    /// moves (Psych's `moveCameraSection` aims at where it stands), and `alt`
    /// notes sing `-alt` animations.
    pub psych: bool,
    /// The song came from Psych or Codename ([`Character::use_ported_sings`]).
    pub ported_sings: bool,
    /// The 3D stage this song plays on, if it's one.
    pub scene3d: Option<Box<std::cell::RefCell<crate::stage3d::scene::Scene>>>,
}

impl World {
    /// A script moved character `slot` by `d`: its camera point goes along
    /// (`BaseCharacter.set_x/set_y`). In a Psych song, a camera aimed at it
    /// follows too, as Psych's `moveCameraSection` aims at where it stands.
    pub fn char_moved(&mut self, slot: usize, d: [f64; 2]) {
        let Some(c) = self.chars.get_mut(slot).and_then(Option::as_mut) else { return };
        let aimed = [c.focus[0] + self.focus_offset[0], c.focus[1] + self.focus_offset[1]];
        c.focus = [c.focus[0] + d[0], c.focus[1] + d[1]];
        let fp = self.camera.follow_point;
        if self.psych && self.focus_char == slot as i64 && (fp[0] - aimed[0]).abs() < 0.5 && (fp[1] - aimed[1]).abs() < 0.5 {
            self.camera.follow_point = [fp[0] + d[0], fp[1] + d[1]];
        }
    }
}

/// Is this `FocusCamera` one the chart has of its own? The ones made from a
/// Psych song's sections (`moveCameraSection`) have no ease.
fn own_focus(ev: &SongEventData) -> bool {
    ev.value.get("ease").is_some()
}

/// `Stage.buildStage` for one prop: the sprite, with [`apply_prop`]'s fields.
pub fn prop_actor(gfx: &mut Gfx, assets: &Assets, p: &StageProp, level: Option<&str>) -> Result<Actor, String> {
    let smooth = !p.is_pixel;
    let mut a = if p.asset_path.starts_with('#') {
        let c = parse_color(&p.asset_path).unwrap_or([0.0, 0.0, 0.0, 1.0]);
        Actor::solid(&p.name, c, p.scale[0].trunc() as f32, p.scale[1].trunc() as f32)
    } else if !p.animations.is_empty() {
        Actor::animated(gfx, assets, &p.name, &p.anim_type, &p.asset_path, level, &p.animations, smooth)?
    } else {
        Actor::image(gfx, assets, &p.name, &p.asset_path, level, smooth)?
    };
    apply_prop(&mut a, p);
    if let Some(s) = &p.starting_animation {
        a.play(s, false, false);
    }
    Ok(a)
}

/// A prop's placement and look from its data (everything a rebuild isn't needed for).
pub fn apply_prop(a: &mut Actor, p: &StageProp) {
    if !p.asset_path.starts_with('#') {
        a.scale = [p.scale[0] as f32, p.scale[1] as f32];
        if let Some(c) = p.color.as_deref().and_then(parse_color) {
            a.color = c;
        }
    }
    a.x = p.position[0] as f32;
    a.y = p.position[1] as f32;
    a.alpha = p.alpha as f32;
    a.scroll = [p.scroll[0] as f32, p.scroll[1] as f32];
    a.angle = p.angle as f32;
    a.z_index = p.z_index;
    a.flip_x = p.flip_x;
    a.flip_y = p.flip_y;
    a.skew = [p.skew[0] as f32, p.skew[1] as f32];
    a.zoom_factor = p.zoom_factor as f32;
    a.blend = match p.blend.as_deref().map(str::to_ascii_lowercase).as_deref() {
        Some("add") => crate::gfx::Blend::Add,
        Some("multiply") => crate::gfx::Blend::Multiply,
        Some("screen") => crate::gfx::Blend::Screen,
        Some("subtract") => crate::gfx::Blend::Subtract,
        _ => crate::gfx::Blend::Normal,
    };
    a.apply_stage_matrix = p.atlas_settings.apply_stage_matrix;
    a.dance_every = p.dance_every;
}

fn parse_color(s: &str) -> Option<[f32; 4]> {
    let h = s.trim().trim_start_matches('#').trim_start_matches("0x");
    let v = u32::from_str_radix(h, 16).ok()?;
    let (a, rgb) = if h.len() > 6 { ((v >> 24) as f32 / 255.0, v & 0xFF_FFFF) } else { (1.0, v) };
    Some([((rgb >> 16) & 255) as f32 / 255.0, ((rgb >> 8) & 255) as f32 / 255.0, (rgb & 255) as f32 / 255.0, a])
}

impl World {
    pub fn load(gfx: &mut Gfx, assets: &Assets, stage_id: &str, bf: &str, dad: &str, gf: &str) -> Result<Self, String> {
        if let Some(id) = stage_id.strip_prefix(crate::stage3d::format::PREFIX) {
            return crate::stage3d::scene::load_world(gfx, assets, id, [bf, dad, gf]);
        }
        let stage = load_stage(&assets.root, stage_id).map_err(|e| e.to_string())?;
        Ok(Self::from_data(gfx, assets, None, stage, bf, dad, gf).0)
    }

    /// The world for stage data already read (the stage editor's preview),
    /// with which prop of the data each built prop is (`None`: it failed;
    /// the error, as the game logs it).
    /// `images`: a folder whose images props use before the game's (a mod
    /// that isn't turned on).
    pub fn from_data(gfx: &mut Gfx, assets: &Assets, images: Option<&Assets>, stage: StageData, bf: &str, dad: &str, gf: &str) -> (Self, Vec<Result<usize, String>>) {
        let stage_id = stage.id.clone();
        let level = stage.directory.clone();
        let level = level.as_deref();
        let mut props = Vec::new();
        let mut built = Vec::new();
        for p in &stage.props {
            let local = images.and_then(|a| prop_actor(gfx, a, p, level).ok());
            match local.map(Ok).unwrap_or_else(|| prop_actor(gfx, assets, p, level)) {
                Ok(a) => {
                    built.push(Ok(props.len()));
                    props.push(a);
                }
                Err(e) => {
                    log::warn!("stage {stage_id}: prop {}: {e}", p.name);
                    built.push(Err(e));
                }
            }
        }

        let mut chars: [Option<Character>; 3] = [None, None, None];
        let slots = [
            (CharType::Bf, bf, stage.characters.bf.as_ref()),
            (CharType::Dad, dad, stage.characters.dad.as_ref()),
            (CharType::Gf, gf, stage.characters.gf.as_ref()),
        ];
        for (i, (kind, id, slot)) in slots.into_iter().enumerate() {
            let (Some(slot), false) = (slot, id.is_empty()) else { continue };
            match Character::load(gfx, assets, id, kind, slot, false) {
                Ok(c) => chars[i] = Some(c),
                Err(e) => log::warn!("character {id}: {e}"),
            }
        }

        let order = Self::stage_order(&props, &chars);

        let mut camera = GameCamera::new(stage.camera_zoom, 1280.0, 720.0);
        // An RM stage's camera options.
        camera.follow_rate = funkin_core::camera::DEFAULT_CAMERA_FOLLOW_RATE * stage.rm_follow_speed.max(0.0);
        camera.follow_scales_with_rate = stage.rm_follow_scales_with_rate;
        camera.zoom_return = stage.rm_zoom_return[0];
        camera.hud_zoom_return = stage.rm_zoom_return[1];
        if let Some(b) = &stage.rm_camera_bop {
            camera.apply_bop(b);
        }
        // PlayState starts on the opponent, then snaps.
        if let Some(c) = chars[1].as_ref().or(chars[2].as_ref()).or(chars[0].as_ref()) {
            camera.follow_point = c.focus;
        }
        camera.snap();

        let added: std::collections::HashMap<Slot, u64> = order.iter().enumerate().map(|(n, s)| (*s, n as u64)).collect();
        let next_added = order.len() as u64;
        (Self { stage, props, screen: Vec::new(), extra_cams: Vec::new(), tracked: None, still_box: None, top: TopCam::default(), cam_order: vec![0, 1, 2], chars, order, added, next_added, swapped: Vec::new(), camera, zoom_camera: true, trails: Vec::new(), lights: StageLights::default(), singers: Vec::new(), spawn_holds: HashMap::new(), spawn_sings: HashMap::new(), focus_char: 0, player_turn: true, cam_locked: false, focus_offset: [0.0; 2], last_focus: None, focus_held: false, psych: false, ported_sings: false, over_hud: Vec::new(), scene3d: None }, built)
    }

    /// The draw order a stage loads in: props in file order, then the
    /// characters, sorted (stably) by zIndex.
    fn stage_order(props: &[Actor], chars: &[Option<Character>; 3]) -> Vec<Slot> {
        let mut order: Vec<(i32, Slot)> = props.iter().enumerate().map(|(i, p)| (p.z_index, Slot::Prop(i))).collect();
        for (i, c) in chars.iter().enumerate() {
            if let Some(c) = c {
                order.push((c.actor.z_index, Slot::Char(i)));
            }
        }
        order.sort_by_key(|(z, _)| *z);
        order.into_iter().map(|(_, s)| s).collect()
    }

    /// What draws, back to front: `(true, slot)` a character, `(false, i)` a prop.
    pub fn draw_items(&self) -> Vec<(bool, usize)> {
        self.order
            .iter()
            .filter_map(|s| match s {
                Slot::Prop(i) => Some((false, *i)),
                Slot::Char(i) => Some((true, *i)),
                Slot::Trail(_) => None,
            })
            .collect()
    }

    /// After zIndexes changed (the stage editor): the order the stage would load in.
    pub fn reorder_as_loaded(&mut self) {
        self.order = Self::stage_order(&self.props, &self.chars);
        self.added = self.order.iter().enumerate().map(|(n, s)| (*s, n as u64)).collect();
        self.next_added = self.order.len() as u64;
    }

    /// No stage: a container for sprites outside a song (the results screen).
    pub fn empty() -> Self {
        let stage: StageData = serde_json::from_value(serde_json::json!({})).expect("empty stage data");
        Self {
            stage,
            props: Vec::new(),
            screen: Vec::new(),
            extra_cams: Vec::new(),
            tracked: None,
            still_box: None,
            top: TopCam::default(),
            cam_order: vec![0, 1, 2],
            chars: [None, None, None],
            order: Vec::new(),
            added: std::collections::HashMap::new(),
            next_added: 0,
            swapped: Vec::new(),
            camera: GameCamera::new(1.0, 1280.0, 720.0),
            zoom_camera: false,
            trails: Vec::new(),
            lights: StageLights::default(),
            singers: Vec::new(),
            spawn_holds: HashMap::new(),
            spawn_sings: HashMap::new(),
            focus_char: 0,
            player_turn: true,
            cam_locked: false,
            focus_offset: [0.0; 2],
            last_focus: None,
            focus_held: false,
            over_hud: Vec::new(),
            psych: false,
            ported_sings: false,
            scene3d: None,
        }
    }

    /// `Stage.refresh`: re-sort by zIndex (stable, so equal ones keep their order).
    pub fn refresh(&mut self) {
        let z = |s: &Slot, w: &World| match s {
            Slot::Prop(i) => w.props[*i].z_index,
            Slot::Char(i) => w.chars[*i].as_ref().map(|c| c.actor.z_index).unwrap_or(0),
            Slot::Trail(i) => w.trails[*i].z,
        };
        let mut order = std::mem::take(&mut self.order);
        order.sort_by_key(|s| (z(s, self), self.added.get(s).copied().unwrap_or(0)));
        self.order = order;
    }

    /// Where a script's sprite goes once added: in front of everything here, or
    /// just behind the characters. One already showing, or with an order of its
    /// own, stays where it is.
    pub fn layer_prop(&mut self, i: usize, front: bool) {
        if self.order.contains(&Slot::Prop(i)) || self.props.get(i).is_none_or(|p| p.z_index != 0) {
            return;
        }
        self.props[i].z_index = self.layer_z(front);
    }

    /// The order that puts something new in front of everything on the stage,
    /// or just behind the characters.
    pub fn layer_z(&self, front: bool) -> i32 {
        let chars = self.chars.iter().flatten().map(|c| c.actor.z_index);
        if front {
            let shown = self.order.iter().filter_map(|s| if let Slot::Prop(i) = s { Some(self.props[*i].z_index) } else { None });
            chars.chain(shown).max().map_or(0, |z| z.saturating_add(1))
        } else {
            chars.min().map_or(0, |z| z.saturating_sub(1))
        }
    }

    /// `sprite.place(n)`: a sprite (or a character) as number `n` of what's
    /// shown, counted from the back; past the end, in front of it all.
    pub fn place(&mut self, i: usize, character: bool, n: usize) {
        let me = if character { Slot::Char(i) } else { Slot::Prop(i) };
        let z = |s: &Slot, w: &World| match s {
            Slot::Prop(i) => w.props[*i].z_index,
            Slot::Char(i) => w.chars[*i].as_ref().map_or(0, |c| c.actor.z_index),
            Slot::Trail(i) => w.trails[*i].z,
        };
        let others: Vec<(Slot, i32)> = self.order.iter().filter(|s| **s != me).map(|s| (*s, z(s, self))).collect();
        // In a song from Psych, its list has the places of a hidden girlfriend and
        // of the HUD's own parts too, straight after the characters.
        let mut n = n;
        if let (true, Some(last)) = (self.psych, others.iter().rposition(|(s, _)| matches!(s, Slot::Char(_)))) {
            if n > last {
                let hidden = self.chars.len() - others.iter().filter(|(s, _)| matches!(s, Slot::Char(_))).count();
                n = n.saturating_sub(hidden + PSYCH_HUD_PARTS).max(last + 1);
            }
        }
        let mut at = match others.get(n) {
            Some((_, front)) => {
                if n > 0 && others[n - 1].1 >= front - 1 {
                    // No room between the two: the front ones move up.
                    for (s, z) in &others[n..] {
                        let z = z.saturating_add(2);
                        match s {
                            Slot::Prop(i) => self.props[*i].z_index = z,
                            Slot::Char(i) => {
                                if let Some(c) = &mut self.chars[*i] {
                                    c.actor.z_index = z;
                                }
                            }
                            Slot::Trail(i) => self.trails[*i].z = z,
                        }
                    }
                    front + 1
                } else {
                    front - 1
                }
            }
            None => others.last().map_or(1, |(_, z)| z.saturating_add(1)),
        };
        // (A sprite at 0 has no order of its own yet.)
        if at == 0 && !character {
            let room = n == 0 || others.get(n - 1).is_none_or(|(_, z)| *z < -1);
            at = if room { -1 } else { 0 };
        }
        match me {
            Slot::Char(i) => {
                if let Some(c) = &mut self.chars[i] {
                    c.actor.z_index = at;
                }
            }
            Slot::Prop(i) => {
                if let Some(p) = self.props.get_mut(i) {
                    p.z_index = at;
                }
            }
            Slot::Trail(_) => {}
        }
        self.refresh();
    }

    /// `props[i]` behind everything on the stage.
    pub fn layer_back(&mut self, i: usize) {
        let chars = self.chars.iter().flatten().map(|c| c.actor.z_index);
        let shown = self.order.iter().filter_map(|s| if let Slot::Prop(j) = s { (*j != i).then(|| self.props[*j].z_index) } else { None });
        let z = chars.chain(shown).min().map_or(0, |z| z.saturating_sub(1));
        if let Some(p) = self.props.get_mut(i) {
            p.z_index = z;
        }
    }

    /// On the HUD's camera, `props[i]` goes in front of the notes and bars too.
    pub fn set_over_hud(&mut self, i: usize, over: bool) {
        self.over_hud.retain(|&j| j != i);
        if over {
            self.over_hud.push(i);
        }
    }

    pub fn is_over_hud(&self, i: usize) -> bool {
        self.over_hud.contains(&i)
    }

    /// A sprite a script made (`new FlxSprite()`): it isn't drawn until added.
    pub fn new_prop(&mut self, a: Actor) -> usize {
        self.props.push(a);
        self.props.len() - 1
    }

    /// `new FunkTrail(character, null, length, delay, alpha, diff)`: drawn once
    /// [`World::show_trail`] adds it.
    pub fn new_trail(&mut self, owner: TrailOf, length: usize, delay: f32, alpha: f32, diff: f32) -> usize {
        let z = trail_actor(&self.chars, &self.props, owner).map_or(0, |a| a.z_index);
        self.trails.push(Trail { owner, tint: [1.0; 3], z, delay, length, alpha, diff, timer: 0.0, poses: Default::default() });
        self.trails.len() - 1
    }

    /// `trail.color`: every copy's tint.
    pub fn trail_tint(&mut self, i: usize) -> Option<&mut [f32; 3]> {
        self.trails.get_mut(i).map(|t| &mut t.tint)
    }

    pub fn trail_z(&self, i: usize) -> Option<i32> {
        self.trails.get(i).map(|t| t.z)
    }

    pub fn set_trail_z(&mut self, i: usize, z: i32) {
        if let Some(t) = self.trails.get_mut(i) {
            t.z = z;
            self.refresh();
        }
    }

    /// `add(trail)` / `remove(trail)`.
    pub fn show_trail(&mut self, i: usize, show: bool) {
        let listed = self.order.iter().any(|s| matches!(s, Slot::Trail(j) if *j == i));
        if show && !listed && i < self.trails.len() {
            self.order.push(Slot::Trail(i));
            self.added.insert(Slot::Trail(i), self.next_added);
            self.next_added += 1;
            self.refresh();
        } else if !show {
            self.order.retain(|s| !matches!(s, Slot::Trail(j) if *j == i));
        }
    }

    /// `currentStage.addCharacter(character, type)` with a character a script
    /// fetched: it takes over that slot, placed by the stage's data for it, and
    /// the one there before leaves the stage. `prop` is the fetched sprite,
    /// which stops drawing on its own.
    pub fn swap_character(&mut self, gfx: &mut Gfx, assets: &Assets, slot: usize, id: &str, prop: Option<usize>) -> Result<(), String> {
        let c = self.load_for_slot(gfx, assets, slot, id)?;
        self.put_character(slot, c);
        if let Some(p) = prop {
            self.remove_prop(p);
        }
        Ok(())
    }

    /// A character placed by the stage's data for a slot (0 bf, 1 dad, 2 gf),
    /// not on stage yet: [`World::put_character`] puts it there.
    pub fn load_for_slot(&self, gfx: &mut Gfx, assets: &Assets, slot: usize, id: &str) -> Result<Character, String> {
        let kind = [CharType::Bf, CharType::Dad, CharType::Gf][slot.min(2)];
        let stage_slot = match kind {
            CharType::Bf => self.stage.characters.bf.clone(),
            CharType::Dad => self.stage.characters.dad.clone(),
            CharType::Gf => self.stage.characters.gf.clone(),
        }
        .unwrap_or_else(|| serde_json::from_value(serde_json::json!({})).expect("default stage slot"));
        // (Psych places every character by the box in its file.)
        Character::load(gfx, assets, id, kind, &stage_slot, !self.psych)
    }

    /// Psych's girlfriend as the opponent (Tutorial): they stand on the
    /// girlfriend's own spot and that one hides, or two would show. `first`:
    /// at the start of a song, where Psych also leaves out the `position` in
    /// their file.
    fn girlfriend_opponent(&mut self, first: bool) {
        use crate::psych::SLOT_SHIFT;
        let spot = |s: &Option<funkin_core::stage::StageCharacter>, k: usize| s.as_ref().map(|s| [s.position[0] - SLOT_SHIFT[k][0], s.position[1] - SLOT_SHIFT[k][1]]);
        let (gf, dad) = (spot(&self.stage.characters.gf, 2), spot(&self.stage.characters.dad, 1));
        let Some(c) = self.chars[1].as_mut().filter(|c| c.id.starts_with("gf")) else { return };
        if let (Some(gf), Some(dad)) = (gf, dad) {
            let own = c.hitbox.filter(|_| first).map_or([0.0; 2], |h| [h[0] + SLOT_SHIFT[1][0], h[1] + SLOT_SHIFT[1][1]]);
            let d = [0, 1].map(|i| gf[i] - dad[i] - own[i]);
            for i in 0..2 {
                c.focus[i] += d[i];
                c.death_focus[i] += d[i];
                c.feet[i] += d[i] as f32;
                c.original[i] += d[i] as f32;
            }
            c.actor.x += d[0] as f32;
            c.actor.y += d[1] as f32;
        }
        c.actor.scroll = [0.95, 0.95];
        c.actor.dance_every = 2.0;
        if let Some(gf) = self.chars[2].as_mut() {
            gf.actor.visible = false;
        }
    }

    /// From here on the song plays by Psych's rules.
    pub fn use_psych_rules(&mut self) {
        self.psych = true;
        for c in self.chars.iter_mut().flatten() {
            c.use_psych_rules();
        }
        self.girlfriend_opponent(true);
        // At the same depth, Psych's player is in front of the opponent.
        let (bf, dad) = (self.added.get(&Slot::Char(0)).copied().unwrap_or(0), self.added.get(&Slot::Char(1)).copied().unwrap_or(0));
        if bf <= dad {
            self.added.insert(Slot::Char(0), dad.max(1));
            self.added.insert(Slot::Char(1), bf.min(dad.max(1) - 1));
            self.refresh();
        }
    }

    /// Put a character in a slot, replacing the one there (and its health icon).
    pub fn put_character(&mut self, slot: usize, mut c: Character) {
        if self.psych {
            // The girlfriend shows again once the opponent isn't one.
            let is_gf = |id: &str| id == "gf" || id.starts_with("gf-");
            if slot == 1 && !is_gf(&c.id) && self.chars[1].as_ref().is_some_and(|was| is_gf(&was.id)) {
                if let Some(gf) = self.chars[2].as_mut() {
                    gf.actor.visible = true;
                }
            }
            c.use_psych_rules();
            // `Change Character` keeps `lastAlpha`.
            if let Some(was) = &self.chars[slot] {
                c.actor.alpha = was.actor.alpha;
            }
        }
        if self.ported_sings {
            c.use_ported_sings();
        }
        let id = c.id.clone();
        let listed = self.order.iter().any(|s| matches!(s, Slot::Char(j) if *j == slot));
        self.chars[slot] = Some(c);
        if self.psych && slot == 1 {
            self.girlfriend_opponent(false);
        }
        if !listed {
            self.order.push(Slot::Char(slot));
        }
        // (Psych's take the place in the drawing order of the one before.)
        if !(self.psych && listed) {
            self.added.insert(Slot::Char(slot), self.next_added);
            self.next_added += 1;
        }
        // Stage.addCharacter calls initHealthIcon for bf and dad.
        if slot < 2 {
            self.swapped.push((slot, id));
        }
        self.refresh();
    }

    /// `add(sprite)`: draw a script-made prop (sorted in by zIndex).
    pub fn add_prop(&mut self, i: usize) {
        if i < self.props.len() && !self.order.iter().any(|s| matches!(s, Slot::Prop(j) if *j == i)) {
            self.order.push(Slot::Prop(i));
            self.added.insert(Slot::Prop(i), self.next_added);
            self.next_added += 1;
            self.refresh();
        }
    }

    /// `remove(sprite)`.
    pub fn remove_prop(&mut self, i: usize) {
        self.order.retain(|s| !matches!(s, Slot::Prop(j) if *j == i));
    }

    /// How long a character holds a sing pose, in steps (`id`: `CHAR | slot`, or a prop).
    pub fn sing_steps(&self, id: u64) -> Option<f64> {
        if id & crate::scripting::CHAR != 0 {
            return self.chars.get((id & 0xFF) as usize)?.as_ref().map(|c| c.sing_time_steps);
        }
        self.spawn_sings.get(&(id as usize)).copied()
    }

    pub fn set_sing_steps(&mut self, id: u64, steps: f64) {
        if id & crate::scripting::CHAR != 0 {
            if let Some(Some(c)) = self.chars.get_mut((id & 0xFF) as usize) {
                c.sing_time_steps = steps;
            }
        } else {
            self.spawn_sings.insert(id as usize, steps);
        }
    }

    /// `character.characterType = t` on a fetched character.
    pub fn set_singer(&mut self, prop: usize, kind: CharType, sing_steps: f64) {
        match self.singers.iter_mut().find(|s| s.prop == prop) {
            Some(s) => s.kind = kind,
            None => self.singers.push(PropSinger { prop, kind, hold: 0.0, sing_steps }),
        }
    }

    /// A fetched character's `characterType` (OTHER until a script sets one).
    pub fn singer_kind(&self, prop: usize) -> Option<CharType> {
        self.singers.iter().find(|s| s.prop == prop).map(|s| s.kind)
    }

    /// Note hits and misses for [`PropSinger`]s (`BaseCharacter.onNoteHit`).
    /// The engine's answer to a note for one singer, whoever's note it was.
    pub fn singer_note(&mut self, prop: usize, hit: bool, dir: NoteDirection) {
        if let Some(a) = self.props.get_mut(prop) {
            a.play(&format!("sing{}{}", dir_upper(dir), if hit { "" } else { "miss" }), true, false);
        }
        if let Some(s) = self.singers.iter_mut().find(|s| s.prop == prop) {
            s.hold = 0.0;
        }
    }

    /// `but`: the singers whose own scripts answered it.
    pub fn singers_note(&mut self, hit: bool, must_hit: bool, dir: NoteDirection, kind: &str, but: &[usize]) {
        for s in self.singers.iter_mut().filter(|s| !but.contains(&s.prop)) {
            let mine = match s.kind {
                CharType::Bf => must_hit,
                CharType::Dad => !must_hit,
                CharType::Gf => false,
            };
            let Some(a) = self.props.get_mut(s.prop) else { continue };
            if mine && a.visible && !(hit && kind == "noanim") {
                a.play(&format!("sing{}{}", dir_upper(dir), if hit { "" } else { "miss" }), true, false);
                s.hold = 0.0;
            }
        }
    }

    /// A converted Psych song's section start: aim at the section's character
    /// again (a script may have moved or held the camera). True if it did.
    /// A camera event of the chart's own isn't one to repeat: its slide goes on.
    pub fn refocus(&mut self) -> bool {
        if !self.psych || self.cam_locked || self.focus_held {
            return false;
        }
        let Some(ev) = self.last_focus.clone().filter(|e| !own_focus(e)) else { return false };
        self.handle_event(&ev, 0.0);
        true
    }

    pub fn char_mut(&mut self, kind: CharType) -> Option<&mut Character> {
        self.chars[kind as usize].as_mut()
    }

    /// One step of a held note in a converted Psych song: its singer's pose again.
    pub fn hold_tick(&mut self, player: bool, dir: NoteDirection, kind: &str, gf: bool, suffix: Option<&str>) {
        let who = if gf { CharType::Gf } else if player { CharType::Bf } else { CharType::Dad };
        if kind == "noanim" {
            return;
        }
        if let Some(c) = self.char_mut(who) {
            if kind == HEY_NOTE && c.hey() {
                return;
            }
            c.hold_tick(dir, suffix.unwrap_or(if kind == "alt" { "-alt" } else { "" }));
        }
    }

    pub fn on_step(&mut self, step: i64) {
        // `Preferences.zoomCamera` gates the beat bops.
        if self.zoom_camera {
            self.camera.on_step(step);
        }
        for p in &mut self.props {
            p.on_step(step);
        }
        for c in self.chars.iter_mut().flatten() {
            c.on_step(step);
        }
        if let Some(s) = &self.scene3d {
            s.borrow_mut().on_step(step);
        }
    }

    pub fn update(&mut self, elapsed: f64, step_ms: f64, holding: [bool; 3], keys_held: bool) {
        self.fade_lights(elapsed as f32);
        if let Some(s) = &self.scene3d {
            s.borrow_mut().update(elapsed as f32, step_ms as f32);
        }
        // A Psych song aims at where the character stands and how big it is now
        // (a script's `scaleObject` or move), as `moveCameraSection` does.
        if self.psych {
            for slot in 0..3 {
                let Some(c) = self.chars[slot].as_ref() else { continue };
                let now = c.psych_focus();
                let d = [now[0] - c.focus[0], now[1] - c.focus[1]];
                if d[0].abs() > 0.01 || d[1].abs() > 0.01 {
                    self.char_moved(slot, d);
                }
            }
        }
        self.camera.update(elapsed);
        self.camera.keep_in_limits();
        if let Some((i, rate)) = self.tracked {
            if let Some(p) = self.props.get(i) {
                let [w, h] = p.size().map(f64::from);
                let [pw, ph] = self.camera.picture;
                // (Without one: its own size, a little above the middle.)
                let still = self.still_box.unwrap_or([(pw - w) / 2.0, (ph - h) / 2.0 - h * 0.25, w, h]);
                self.camera.track([p.x as f64, p.y as f64, w, h], still, rate, elapsed);
                self.camera.follow_point = [self.camera.scroll[0] + self.camera.view_w / 2.0, self.camera.scroll[1] + self.camera.view_h / 2.0];
            }
        }
        self.top.update(elapsed);
        for c in &mut self.extra_cams {
            if let Some(rate) = c.follow {
                c.cam.follow_point = self.camera.follow_point;
                c.cam.update_follow(elapsed, rate);
            }
            c.cam.update_shake(elapsed);
        }
        for p in &mut self.props {
            let was_finished = p.finished();
            p.update(elapsed as f32);
            // A spawned character's `hold_anim` ends with the animation, as the slots' own do.
            if p.held && p.char_dance && was_finished {
                p.held = false;
                p.bop(true);
            }
            if p.char_dance {
                play_follow_up(p);
            }
        }
        for (i, t) in &mut self.spawn_holds {
            *t = if self.props.get(*i).is_some_and(|a| a.current().starts_with("sing")) { *t + elapsed } else { 0.0 };
        }
        for s in &mut self.singers {
            let Some(a) = self.props.get(s.prop) else { continue };
            let cur = a.current();
            if !(cur.starts_with("sing") && !cur.ends_with("-end")) {
                s.hold = 0.0;
                continue;
            }
            s.hold += elapsed;
            let mut sec = s.sing_steps * step_ms / 1000.0;
            if cur.ends_with("miss") {
                sec *= 2.0;
            }
            let held = match s.kind {
                CharType::Bf => holding[0] || keys_held,
                CharType::Dad => holding[1],
                CharType::Gf => false,
            };
            if s.hold > sec && !held {
                s.hold = 0.0;
                let end = format!("{}-end", cur.strip_suffix("-hold").unwrap_or(cur));
                let a = &mut self.props[s.prop];
                if a.has_anim(&end) {
                    a.play(&end, false, false);
                } else {
                    a.bop(false);
                }
            }
        }
        // PlayState keeps `getBoyfriend()` / `getDad()` singing through a
        // sustain by slot, whatever their `characterType` (multikey sets OTHER).
        for (slot, c) in self.chars.iter_mut().enumerate() {
            let Some(c) = c else { continue };
            let h = match slot {
                0 => holding[0],
                1 => holding[1],
                2 => holding[2],
                _ => false,
            };
            c.update(elapsed, step_ms, h, keys_held && c.kind == CharType::Bf);
        }
        // FlxTrail: save the owner's frame every `delay`.
        for t in &mut self.trails {
            t.timer += elapsed as f32;
            if t.timer >= t.delay {
                t.timer = 0.0;
                if let Some(a) = trail_actor(&self.chars, &self.props, t.owner) {
                    t.poses.push_front(a.trail_pose(t.tint));
                    t.poses.truncate(t.length);
                }
            }
        }
    }

    /// Song events that affect the world (`FocusCamera`, `ZoomCamera`,
    /// `SetCameraBop`, `PlayAnimation`, `SetTargetBopSpeed`).
    pub fn handle_event(&mut self, ev: &SongEventData, step_ms: f64) {
        let num = |m: &serde_json::Map<String, serde_json::Value>, k: &str| {
            m.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
        };
        let text = |m: &serde_json::Map<String, serde_json::Value>, k: &str| m.get(k).and_then(|v| v.as_str()).map(str::to_owned);
        let ease_name = |m: &serde_json::Map<String, serde_json::Value>, default: &str| {
            let ease = text(m, "ease").unwrap_or_else(|| default.to_owned());
            let has_dir = ["In", "Out", "InOut"].iter().any(|d| ease.to_lowercase().ends_with(&d.to_lowercase()));
            let dir = if has_dir || ease == "linear" { String::new() } else { text(m, "easeDir").unwrap_or_else(|| "In".to_owned()) };
            (ease.clone(), format!("{ease}{dir}"))
        };
        if ev.event_kind == "FocusCamera" {
            let m = ev.value_as_struct("char");
            match num(&m, "char").unwrap_or(0.0) as i64 {
                0 => self.player_turn = true,
                1 => self.player_turn = false,
                2 => self.player_turn = text(&m, "turn").as_deref() == Some("player"),
                _ => {}
            }
        }
        match ev.event_kind.as_str() {
            "FocusCamera" if self.cam_locked || (self.psych && self.focus_held && !own_focus(ev)) => {
                // Whose turn it is goes on under a script's own camera (`mustHitSection`).
                if let Some(c) = num(&ev.value_as_struct("char"), "char").filter(|c| (0.0..=2.0).contains(c)) {
                    self.focus_char = c as i64;
                }
                self.last_focus = Some(ev.clone());
            }
            "FocusCamera" => {
                self.focus_held = false;
                self.last_focus = Some(ev.clone());
                let m = ev.value_as_struct("char");
                let (x, y) = (num(&m, "x").unwrap_or(0.0), num(&m, "y").unwrap_or(0.0));
                let target = num(&m, "char").unwrap_or(0.0) as i64;
                self.focus_char = target;
                let base = match target {
                    0 => self.chars[0].as_ref().map(|c| c.focus),
                    1 => self.chars[1].as_ref().map(|c| c.focus),
                    2 => self.chars[2].as_ref().map(|c| c.focus),
                    _ => Some([0.0, 0.0]),
                };
                // One of a 3D stage's own cameras.
                let named = text(&m, "camera").filter(|_| self.scene3d.is_some()).and_then(|c| self.stage.rm_camera_nodes.iter().find(|n| n.name == c)).map(|n| [n.x, n.y]);
                let Some(base) = named.or(base) else { return };
                self.focus_offset = [x, y];
                let (tx, ty) = (base[0] + x, base[1] + y);
                let (ease, full) = ease_name(&m, "CLASSIC");
                match ease.as_str() {
                    "CLASSIC" => self.camera.focus(tx, ty, None, ""),
                    "INSTANT" => self.camera.focus(tx, ty, Some(0.0), ""),
                    _ if !funkin_core::camera::ease_exists(&full) => log::warn!("FocusCamera: invalid ease {full}"),
                    _ => {
                        let dur = step_ms * num(&m, "duration").unwrap_or(4.0) / 1000.0;
                        self.camera.focus(tx, ty, Some(dur), &full);
                    }
                }
            }
            "ZoomCamera" => {
                let m = ev.value_as_struct("zoom");
                let zoom = num(&m, "zoom").unwrap_or(1.0);
                let direct = text(&m, "mode").as_deref().unwrap_or("direct") == "direct";
                let (ease, full) = ease_name(&m, "linear");
                if ease != "INSTANT" && !funkin_core::camera::ease_exists(&full) {
                    log::warn!("ZoomCamera: invalid ease {full}");
                    return;
                }
                let dur = if ease == "INSTANT" { 0.0 } else { step_ms * num(&m, "duration").unwrap_or(4.0) / 1000.0 };
                self.camera.zoom_to(zoom, direct, dur, &full);
            }
            "SetCameraBop" => {
                let m = ev.value_as_struct("rate");
                self.camera.set_bop(
                    num(&m, "rate").unwrap_or(funkin_core::camera::DEFAULT_ZOOM_RATE),
                    num(&m, "offset").unwrap_or(0.0),
                    num(&m, "intensity").unwrap_or(1.0),
                );
            }
            "PlayAnimation" => {
                let m = ev.value_as_struct("anim");
                let anim = text(&m, "anim").unwrap_or_else(|| "idle".to_owned());
                let force = m.get("force").and_then(|v| v.as_bool()).unwrap_or(false);
                let target = text(&m, "target").unwrap_or_else(|| "boyfriend".to_owned());
                match char_slot(&target) {
                    Some(i) => {
                        if let Some(c) = &mut self.chars[i] {
                            c.actor.play(&anim, force, force);
                        }
                    }
                    None => {
                        if let Some(p) = self.props.iter_mut().find(|p| p.name == target) {
                            p.play(&anim, force, false);
                        }
                    }
                }
            }
            // Psych Engine's `Alt Idle Animation`: the character's `idleSuffix`
            // (`-alt` gives an idle like Mario's knife pose). `char` 0 bf, 1 dad,
            // 2 gf; mods converted before this keep Psych's name and values.
            "AltIdleAnimation" | "Alt Idle Animation" => {
                let m = ev.value_as_struct("suffix");
                let (slot, suffix) = if ev.event_kind == "AltIdleAnimation" {
                    (num(&m, "char").unwrap_or(1.0) as usize, text(&m, "suffix").unwrap_or_default())
                } else {
                    (crate::psych::chart::alt_idle_slot(&text(&m, "value1").unwrap_or_default()), text(&m, "value2").unwrap_or_default())
                };
                if let Some(c) = self.chars.get_mut(slot).and_then(Option::as_mut) {
                    c.actor.idle_suffix = suffix;
                }
            }
            // Psych Engine's `Add Camera Zoom` (from converted Psych charts): a
            // bump of the game camera's zoom (`game`, 0.015) and the HUD's (`hud`, 0.03).
            "AddCameraZoom" => {
                let m = ev.value_as_struct("game");
                if self.zoom_camera && self.camera.zoom() < 1.35 {
                    let zoom = self.camera.zoom().max(0.01);
                    self.camera.bop_multiplier += num(&m, "game").unwrap_or(0.015) / zoom;
                    self.camera.hud_zoom += num(&m, "hud").unwrap_or(0.03);
                }
            }
            // Psych Engine's `Screen Shake`: `game` / `hud` are [duration s, intensity].
            "ScreenShake" => {
                let m = ev.value_as_struct("game");
                let pair = |k: &str| -> Option<(f64, f64)> {
                    let a = m.get(k)?.as_array()?;
                    Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?))
                };
                if let Some((d, i)) = pair("game").filter(|(d, i)| *d > 0.0 && *i != 0.0) {
                    self.camera.shake(i, d);
                }
                if let Some((d, i)) = pair("hud").filter(|(d, i)| *d > 0.0 && *i != 0.0) {
                    self.camera.shake_hud(i, d);
                }
            }
            "stage.lights" => {
                let m = ev.value_as_struct("color");
                self.stage_lights(text(&m, "color").as_deref().unwrap_or(""), num(&m, "seconds").unwrap_or(1.0) as f32);
            }
            "SetTargetBopSpeed" => {
                let m = ev.value_as_struct("target");
                let target = text(&m, "target").unwrap_or_else(|| "boyfriend".to_owned());
                let rate = num(&m, "rate").unwrap_or(1.0);
                match char_slot(&target) {
                    Some(i) => {
                        if let Some(c) = &mut self.chars[i] {
                            c.actor.dance_every = rate;
                        }
                    }
                    // Only `Bopper` props (a stage prop with a `danceEvery`) bop.
                    None => {
                        if let Some(p) = self.props.iter_mut().find(|p| p.name == target && p.dance_every != 0.0) {
                            p.dance_every = rate;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Turn the stage lights to a colour ("#RRGGBB" or "random"), or off (empty).
    /// The dark fades in; with the lights already on, the colour changes at once.
    fn stage_lights(&mut self, color: &str, seconds: f32) {
        let pick = |s: &str| crate::rm_char::hex(s).map(|c| [c[0], c[1], c[2]]);
        let color = if color.trim().eq_ignore_ascii_case("random") {
            use std::hash::{BuildHasher, Hasher};
            let n = std::collections::hash_map::RandomState::new().build_hasher().finish() as usize;
            let others: Vec<[f32; 3]> = LIGHTS.iter().filter_map(|c| pick(c)).filter(|c| Some(*c) != self.lights.on).collect();
            Some(others[n % others.len()])
        } else {
            pick(color.trim())
        };
        let l = &mut self.lights;
        let was_dark = l.dark[0] > 0.0;
        l.on = color;
        l.to = color.unwrap_or([1.0; 3]);
        l.dark = [l.dark[0], l.dark[0], if color.is_some() { 1.0 } else { 0.0 }];
        for (from, c) in l.from.iter_mut().zip(&self.chars) {
            *from = c.as_ref().map_or([1.0; 3], |c| [c.actor.color[0], c.actor.color[1], c.actor.color[2]]);
        }
        let now = color.is_some() && was_dark;
        l.fade = Some((0.0, if now { 0.0 } else { seconds.max(0.0) }));
        self.fade_lights(0.0);
    }

    fn fade_lights(&mut self, elapsed: f32) {
        let l = &mut self.lights;
        let Some((t, len)) = l.fade.as_mut() else { return };
        *t += elapsed;
        let x = if *len > 0.0 { (*t / *len).min(1.0) } else { 1.0 };
        // quadInOut
        let e = if x < 0.5 { 2.0 * x * x } else { 1.0 - (2.0 - 2.0 * x) * (2.0 - 2.0 * x) / 2.0 };
        l.dark[0] = l.dark[1] + (l.dark[2] - l.dark[1]) * e;
        for (from, c) in l.from.iter().zip(&mut self.chars) {
            if let Some(c) = c {
                for i in 0..3 {
                    c.actor.color[i] = from[i] + (l.to[i] - from[i]) * e;
                }
            }
        }
        if x >= 1.0 {
            l.fade = None;
        }
    }

    /// The playing animation of a character slot, and whether it has finished.
    pub fn char_anim(&self, slot: usize) -> Option<(String, bool)> {
        self.chars.get(slot)?.as_ref().map(|c| (c.actor.current().to_owned(), c.actor.finished()))
    }

    /// Script props on the cutscene camera: screen space, no zoom.
    /// Draw a stage actor, with the sprite a script put inside its atlas (lip sync).
    fn draw_actor(&self, gfx: &mut Gfx, a: &Actor) {
        let (zoom, host) = (self.camera.zoom() as f32, a.linear_matrix());
        let fs: Vec<(&str, Box<dyn Fn(&mut Gfx, &crate::gfx::Affine, f32) + '_>)> = a
            .mouth
            .iter()
            .filter_map(|(kw, p)| {
                let inner = self.props.get(*p)?;
                let f: Box<dyn Fn(&mut Gfx, &crate::gfx::Affine, f32) + '_> = Box::new(move |g: &mut Gfx, m: &crate::gfx::Affine, alpha: f32| inner.draw_nested(g, m, alpha, zoom, &host));
                Some((kw.as_str(), f))
            })
            .collect();
        if fs.is_empty() {
            a.draw(gfx, &self.camera);
        } else {
            let list: Vec<(&str, crate::gfx::animate::Inject)> = fs.iter().map(|(k, f)| (*k, f.as_ref() as crate::gfx::animate::Inject)).collect();
            a.draw_with(gfx, &self.camera, &list);
        }
    }

    /// The camera a prop is on (0 = `camGame`).
    pub fn prop_cam(&self, i: usize) -> u64 {
        self.screen.iter().find(|(j, _)| *j == i).map_or(0, |(_, c)| *c)
    }

    /// Props shown on camera `cam`, in draw (zIndex) order, with their zIndex.
    pub fn props_on(&self, cam: u64) -> Vec<(i32, usize)> {
        self.order
            .iter()
            .filter_map(|s| match s {
                Slot::Prop(i) if self.prop_cam(*i) == cam => {
                    let z = self.props[*i].z_index;
                    Some((if self.over_hud.contains(i) { z.saturating_add(OVER_HUD) } else { z }, *i))
                }
                _ => None,
            })
            .collect()
    }

    /// A prop on a screen camera (`camHUD` / `camCutscene`): screen space.
    pub fn draw_screen_prop(&self, gfx: &mut Gfx, i: usize) {
        let cam = GameCamera::new(1.0, crate::gfx::VIEW_W as f64, crate::gfx::VIEW_H as f64);
        if let Some(p) = self.props.get(i) {
            p.draw(gfx, &cam);
        }
    }

    /// `camCutscene`'s script sprites.
    pub fn draw_screen(&self, gfx: &mut Gfx) {
        for (_, i) in self.props_on(2) {
            self.draw_screen_prop(gfx, i);
        }
    }

    /// The script cameras listed before (`below`) or after `camGame`, in list order.
    pub fn extra_cams_around_game(&self, below: bool) -> Vec<u64> {
        let game = self.cam_order.iter().position(|&c| c == 0).unwrap_or(0);
        let hud = self.cam_order.iter().position(|&c| c == 1).unwrap_or(self.cam_order.len());
        self.cam_order
            .iter()
            .enumerate()
            .filter(|&(k, &c)| c >= 3 && if below { k < game } else { k > game && k < hud })
            .map(|(_, &c)| c)
            .collect()
    }

    /// The script cameras listed after `camHUD`.
    pub fn extra_cams_above_hud(&self) -> Vec<u64> {
        let hud = self.cam_order.iter().position(|&c| c == 1).unwrap_or(self.cam_order.len());
        self.cam_order.iter().enumerate().filter(|&(k, &c)| c >= 3 && k > hud).map(|(_, &c)| c).collect()
    }

    /// Draw a script camera's sprites through that camera.
    /// Script camera `id`'s world-to-screen transform and alpha, when it shows.
    pub fn extra_cam_view(&self, id: u64) -> Option<(crate::gfx::Affine, f32)> {
        let c = self.extra_cams.get(id.checked_sub(3)? as usize)?;
        if !c.visible || c.alpha <= 0.0 {
            return None;
        }
        let o = c.cam.world_to_screen(0.0, 0.0, [1.0, 1.0]);
        let e = c.cam.world_to_screen(1.0, 1.0, [1.0, 1.0]);
        Some((crate::gfx::Affine([(e[0] - o[0]) as f32, 0.0, 0.0, (e[1] - o[1]) as f32, (o[0] + c.pos[0]) as f32, (o[1] + c.pos[1]) as f32]), c.alpha))
    }

    /// Script camera `id`'s rectangle on screen, when it isn't the whole
    /// screen (Flixel shows a camera only inside it).
    pub fn extra_cam_rect(&self, id: u64) -> Option<[f32; 4]> {
        let c = self.extra_cams.get(id.checked_sub(3)? as usize)?;
        let r = [c.pos[0] as f32, c.pos[1] as f32, c.cam.view_w as f32, c.cam.view_h as f32];
        (r != [0.0, 0.0, 1280.0, 720.0]).then_some(r)
    }

    pub fn draw_extra_cam(&self, gfx: &mut Gfx, id: u64) {
        let Some(c) = self.extra_cams.get((id - 3) as usize) else { return };
        if !c.visible || c.alpha <= 0.0 {
            return;
        }
        let prev = gfx.alpha_mul;
        gfx.alpha_mul *= c.alpha;
        let moved = c.pos != [0.0, 0.0];
        if moved {
            gfx.set_transform(crate::gfx::Affine::translate(c.pos[0] as f32, c.pos[1] as f32));
        }
        for (_, i) in self.props_on(id) {
            self.props[i].draw(gfx, &c.cam);
        }
        if moved {
            gfx.set_transform(crate::gfx::Affine::IDENTITY);
        }
        gfx.alpha_mul = prev;
    }

    pub fn draw(&self, gfx: &mut Gfx) {
        if let Some(s) = &self.scene3d {
            // The characters stand in the 3D scene; sprites from scripts go over it.
            s.borrow_mut().draw(gfx, self);
        }
        let mut dark = self.lights.dark[0];
        for s in &self.order {
            // Behind whoever stands furthest back.
            if dark > 0.0 && matches!(s, Slot::Char(_)) {
                gfx.rect(-1280.0, -720.0, 3840.0, 2160.0, [0.0, 0.0, 0.0, dark]);
                dark = 0.0;
            }
            match s {
                Slot::Char(_) | Slot::Trail(_) if self.scene3d.is_some() => {}
                Slot::Prop(i) if self.prop_cam(*i) != 0 => {}
                Slot::Prop(i) => match (&self.props[*i].ghost, &self.props[*i]) {
                    (Some(g), p) => {
                        if let (true, Some(c)) = (p.visible, self.chars.get(g.owner).and_then(|c| c.as_ref())) {
                            c.actor.draw_ghost(gfx, &self.camera, &g.pose, p.alpha, p.scale);
                        }
                    }
                    (None, p) => self.draw_actor(gfx, p),
                },
                Slot::Char(i) => {
                    if let Some(c) = &self.chars[*i] {
                        self.draw_actor(gfx, &c.actor)
                    }
                }
                Slot::Trail(i) => {
                    let t = &self.trails[*i];
                    if let Some(a) = trail_actor(&self.chars, &self.props, t.owner) {
                        // Oldest (faintest) first, so newer copies sit on top.
                        for (n, pose) in t.poses.iter().enumerate().rev() {
                            a.draw_pose(gfx, &self.camera, pose, t.alpha - t.diff * n as f32);
                        }
                    }
                }
            }
        }
    }
}

fn trail_actor<'a>(chars: &'a [Option<Character>], props: &'a [Actor], owner: TrailOf) -> Option<&'a Actor> {
    match owner {
        TrailOf::Char(i) => chars.get(i)?.as_ref().map(|c| &c.actor),
        TrailOf::Prop(i) => props.get(i),
    }
}

/// A song event's `target`: the character slot it names, or `None` for a prop.
pub fn char_slot(target: &str) -> Option<usize> {
    match target {
        "boyfriend" | "bf" | "player" => Some(0),
        "dad" | "opponent" => Some(1),
        "girlfriend" | "gf" => Some(2),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_lights_fade_in_and_switch_at_once() {
        let mut w = World::empty();
        let ev = |c: &str| SongEventData { time: 0.0, event_kind: "stage.lights".into(), value: serde_json::json!({ "color": c }), only: vec![] };
        w.handle_event(&ev("#31A2FD"), 100.0);
        assert_eq!(w.lights.dark[0], 0.0);
        w.fade_lights(0.5);
        assert_eq!(w.lights.dark[0], 0.5);
        w.fade_lights(0.6);
        assert_eq!(w.lights.dark[0], 1.0);
        w.handle_event(&ev("random"), 100.0);
        assert!(w.lights.fade.is_none() && w.lights.on.is_some() && w.lights.on != crate::rm_char::hex("#31A2FD").map(|c| [c[0], c[1], c[2]]));
        w.handle_event(&ev(""), 100.0);
        w.fade_lights(1.0);
        assert_eq!((w.lights.dark[0], w.lights.on), (0.0, None));
    }

    /// A Psych song's sections aim the camera again, but not over a camera
    /// event of the chart's own or a move a script holds.
    #[test]
    fn sections_leave_other_camera_moves_alone() {
        let aim = |x: f64, ease: Option<&str>| {
            let mut v = serde_json::json!({ "char": -1, "x": x, "y": 0.0 });
            if let Some(e) = ease {
                v["ease"] = e.into();
                v["duration"] = 4.0.into();
            }
            SongEventData { time: 0.0, event_kind: "FocusCamera".into(), value: v, only: vec![] }
        };
        let mut w = World::empty();
        w.psych = true;
        w.handle_event(&aim(10.0, None), 100.0);
        // A script's plain move lasts until the next section.
        w.camera.focus(50.0, 0.0, None, "");
        assert!(w.refocus());
        assert_eq!(w.camera.follow_point[0], 10.0);
        // One it holds stays, whatever the sections say.
        w.camera.focus(50.0, 0.0, None, "");
        w.focus_held = true;
        assert!(!w.refocus());
        w.handle_event(&aim(20.0, None), 100.0);
        assert_eq!(w.camera.follow_point[0], 50.0);
        // The chart's own event takes the camera, and sections let its slide go on.
        w.handle_event(&aim(30.0, Some("quartOut")), 100.0);
        assert_eq!(w.camera.follow_point[0], 30.0);
        assert!(!w.refocus());
        // Then sections have it again.
        w.handle_event(&aim(40.0, None), 100.0);
        assert!(w.refocus());
    }
}
