//! The Mixtape API names the base game's own scripts need: characters as
//! actors with animation events (`on play`, `on dance`, `on fade`,
//! `on anim_done`, `on anim_frame`), characters a script brings in
//! (`actor.spawn`), the game over screen, shaders by what they do, timer
//! groups, clocks, and sprite and group classes (`class X: sprite`).
//!
//! `api_bind` asks here first, so a character in a slot and one a script
//! spawned answer to the same names.


use std::rc::Rc;

use funkin_core::play::NoteDirection;
use funkin_script::{Host, HostRef, Interp, ModuleScript, Value};

use super::api_bind::{color_of, opt, K_RM_ACTOR, K_RM_CAM, K_RM_LINE, K_RM_SPRITE, K_RM_VOICE};
use super::{arg, Ctx, GoCmd, CHAR, K_CAMERA, K_CAMPT, K_FILTER, K_GOFOLLOW, K_GROUP, K_MATRIX, K_PLAYSTATE, K_SHADER, K_SNAP, K_SOUND, K_SPRITE, K_SUBS, NO_FILTER};
use crate::shaders::Class;

/// A group a script class is (`class X: group`; `id` indexes the host's groups).
pub(super) const K_RM_GROUP: u32 = 99;
/// Timers held together (`timer.group()`; `id` indexes the host's `rm_timers`).
pub(super) const K_RM_TIMERS: u32 = 100;

/// Timers a `timer.group()` started, and whether they wait.
#[derive(Default)]
pub(crate) struct TimerGroup {
    pub ids: Vec<u64>,
    pub paused: bool,
}

/// A character's own plain scripts and what they said about it.
#[derive(Default)]
pub(crate) struct ActorMods {
    pub mods: Vec<Rc<ModuleScript>>,
    /// The animation and frame its scripts last heard about.
    seen: Option<(String, usize)>,
    /// How often a spawned character danced, before a script put it on the stage.
    dance_every: f64,
}

fn f(v: f32) -> Value {
    Value::Float(v as f64)
}
fn pair(x: f64, y: f64) -> Value {
    Value::array(vec![Value::Float(x), Value::Float(y)])
}
fn at(v: &Value, i: usize) -> f64 {
    match v {
        Value::Array(a) => a.borrow().get(i).map_or(0.0, |v| v.f()),
        v => v.f(),
    }
}
fn yes(o: &Value, k: &str) -> bool {
    opt(o, k).truthy()
}

/// The engine sprite an actor or sprite of the API's stands for.
pub(super) fn id_of(h: HostRef) -> Option<u64> {
    match h.kind {
        K_RM_ACTOR => Some(CHAR | h.id),
        K_RM_SPRITE => Some(h.id),
        _ => None,
    }
}

/// A spawned character's corner from the spot it stands on.
pub(super) fn spawn_shift(a: &crate::actor::Actor) -> [f32; 2] {
    let ([w, h], g, k) = (a.size(), a.global_offsets, crate::psych::SLOT_SHIFT[1]);
    [k[0] as f32 - w / 2.0 + g[0], k[1] as f32 - h + g[1]]
}

/// A `lane` argument: 0 to 3, or its name.
pub(super) fn lane_of(v: &Value) -> usize {
    match v {
        Value::Int(i) => i.max(&0).to_owned() as usize,
        Value::Float(f) => f.max(0.0) as usize,
        d => match d.to_string().to_lowercase().as_str() {
            "left" => 0,
            "down" => 1,
            "up" => 2,
            _ => 3,
        },
    }
}

/// A shader field's name in the engine.
fn shader_field(class: Class, field: &str) -> &str {
    match (class, field) {
        (Class::DropShadow | Class::Sserafim, "hue") => "baseHue",
        (Class::DropShadow | Class::Sserafim, "saturation") => "baseSaturation",
        (Class::DropShadow | Class::Sserafim, "brightness") => "baseBrightness",
        (Class::DropShadow | Class::Sserafim, "contrast") => "baseContrast",
        (Class::DropShadow, "mask") => "altMaskImage",
        (Class::DropShadow, "mask_threshold") => "maskThreshold",
        (Class::DropShadow, "use_mask") => "useAltMask",
        (Class::Rain, "size") => "scale",
        (Class::Rain, "color") => "rainColor",
        (Class::Rain, "puddle_y") => "puddleY",
        (Class::Rain, "puddle_scale") => "puddleScaleY",
        (Class::Rain, "on_sprite") => "spriteMode",
        (Class::Sserafim, "darken") => "darkenAmount",
        (Class::Sserafim, "truck_light") => "truckLightStrength",
        (Class::Sserafim, "pulse_light") => "pulseLightStrength",
        (Class::Sserafim, "pulse_color") => "pulseLightColor",
        (Class::TextureSwap, "image") => "swappedImage",
        (_, f) => f,
    }
}

/// Colours `t` of the way from one to the other.
pub(super) fn mix(a: &Value, b: &Value, t: f64) -> Value {
    let (a, b) = (color_of(a), color_of(b));
    let t = t.clamp(0.0, 1.0);
    Value::Int([24, 16, 8, 0].iter().fold(0, |n, s| {
        let (x, y) = ((a >> s & 0xFF) as f64, (b >> s & 0xFF) as f64);
        n << 8 | (x + (y - x) * t).round() as i64
    }))
}

/// `song.new_clock()`: beats of its own, for music that isn't the song's.
fn new_clock(root: std::path::PathBuf, level: Option<String>) -> Value {
    let run = Value::native(|interp, host, this, a| {
        let Some(this) = this else { return Ok(Value::Null) };
        let (now, bpm) = (arg(&a, 0).f(), this.field("bpm").map_or(100.0, |b| b.f()).max(1.0));
        this.set_field("time", Value::Float(now));
        let to = (now * bpm / 60.0).floor() as i64;
        let mut beat = this.field("beat").map_or(-1, |b| b.i());
        this.set_field("beat", Value::Int(to));
        let on_beat = this.field("on_beat").unwrap_or(Value::Null);
        while beat < to {
            beat += 1;
            if !on_beat.is_null() {
                interp.call(host, &on_beat, vec![Value::Int(beat)])?;
            }
        }
        Ok(Value::Null)
    });
    // The tempo a music file's own data gives (`music/<name>/<name>-metadata.json`).
    let tempo = Value::native(move |_, _, this, a| {
        let id = arg(&a, 0).to_string();
        let rel = std::path::Path::new("music").join(&id).join(format!("{id}-metadata.json"));
        let tries = level.iter().map(|l| root.join(l).join(&rel)).chain([root.join("shared").join(&rel), root.join(&rel)]);
        let bpm = tries.filter_map(|p| funkin_core::vfs::read_to_string(&p).ok()).find_map(|t| {
            let j: serde_json::Value = serde_json::from_str(&t).ok()?;
            j.get("timeChanges")?.get(0)?.get("bpm")?.as_f64()
        });
        if let (Some(this), Some(b)) = (this, bpm) {
            this.set_field("bpm", Value::Float(b));
        }
        Ok(bpm.map_or(Value::Null, Value::Float))
    });
    Value::object(vec![("bpm", Value::Float(100.0)), ("beat", Value::Int(-1)), ("time", Value::Float(0.0)), ("on_beat", Value::Null), ("run_to", run), ("tempo_of", tempo)])
}

impl Ctx<'_> {
    // ------------------------------------------------------ actors' events

    /// Whether a character's own scripts have a block for `event`.
    pub(super) fn actor_handles(&self, id: u64, event: &str) -> bool {
        self.state.actor_mods.get(&id).is_some_and(|m| m.mods.iter().any(|m| m.handles("on", event) || m.handles("after", event)))
    }

    /// Run a character's own scripts' blocks. True if one cancelled it.
    fn actor_event(&mut self, interp: &mut Interp, id: u64, phase: &str, event: &str, ev: &Value) -> bool {
        let mods = self.state.actor_mods.get(&id).map(|m| m.mods.clone()).unwrap_or_default();
        for m in mods {
            if let Err(e) = interp.run_handlers(self, &m, phase, event, ev) {
                interp.warn_once(e);
            }
        }
        ev.field("cancelled").is_some_and(|c| c.truthy())
    }

    fn actor_ev(fields: Vec<(&'static str, Value)>) -> Value {
        super::api_bind::rm_event("", &Value::object(vec![])).with(fields)
    }

    fn play_ev(name: &str, force: bool, hold: bool, reverse: bool) -> Value {
        Self::actor_ev(vec![("anim", Value::str(name)), ("force", Value::Bool(force)), ("hold", Value::Bool(hold)), ("reverse", Value::Bool(reverse))])
    }

    /// Play an animation as the engine does, without telling the scripts.
    fn play_now(&mut self, id: u64, name: &str, force: bool, hold: bool, reverse: bool) {
        if let Some(a) = self.actor(id) {
            let log = a.anim_log.take();
            a.play(name, force, hold);
            a.reversed = reverse;
            a.anim_log = log;
        }
    }

    /// How many animations the engine has played on it that its scripts still have to hear of.
    fn plays_logged(&mut self, id: u64) -> usize {
        self.actor(id).and_then(|a| a.anim_log.as_ref()).map_or(0, Vec::len)
    }

    /// Tell its scripts now about what the engine played since [`Self::plays_logged`].
    fn tell_plays(&mut self, interp: &mut Interp, id: u64, was: usize) {
        if self.state.play_depth > 8 || !self.actor_handles(id, "play") {
            return;
        }
        let new = self.actor(id).and_then(|a| a.anim_log.as_mut()).map(|l| l.split_off(was.min(l.len()))).unwrap_or_default();
        self.state.play_depth += 1;
        for (name, force, hold) in new {
            let ev = Self::play_ev(&name, force, hold, false);
            self.actor_event(interp, id, "on", "play", &ev);
            self.actor_event(interp, id, "after", "play", &ev);
        }
        self.state.play_depth -= 1;
    }

    /// A character's animation: its scripts hear about it first (`on play`),
    /// and may play something else instead.
    pub(super) fn actor_play(&mut self, interp: &mut Interp, id: u64, name: &str, [force, hold, reverse, direct]: [bool; 4]) {
        // (A script that answers `on play` with another `play` hears about that one too.)
        if direct || self.state.play_depth > 8 || !self.actor_handles(id, "play") {
            return self.play_now(id, name, force, hold, reverse);
        }
        self.state.play_depth += 1;
        let ev = Self::play_ev(name, force, hold, reverse);
        if !self.actor_event(interp, id, "on", "play", &ev) {
            self.play_now(id, name, force, hold, reverse);
        }
        self.actor_event(interp, id, "after", "play", &ev);
        self.state.play_depth -= 1;
    }

    fn dance_now(&mut self, interp: &mut Interp, id: u64, force: bool) {
        let was = self.plays_logged(id);
        if id & CHAR != 0 {
            let Some(c) = self.world.as_deref_mut().and_then(|w| w.chars.get_mut((id & 0xFF) as usize)?.as_mut()) else { return };
            let log = c.actor.dance_log.take();
            c.dance(force);
            c.actor.dance_log = log;
        } else if let Some(a) = self.actor(id) {
            let log = a.dance_log.take();
            a.bop(force);
            a.dance_log = log;
        }
        self.tell_plays(interp, id, was);
    }

    /// Its idle: its scripts hear about it first (`on dance`).
    pub(super) fn actor_dance(&mut self, interp: &mut Interp, id: u64, force: bool, direct: bool) {
        if direct || !self.actor_handles(id, "dance") {
            return self.dance_now(interp, id, force);
        }
        let ev = Self::actor_ev(vec![("force", Value::Bool(force))]);
        if !self.actor_event(interp, id, "on", "dance", &ev) {
            self.dance_now(interp, id, force);
        }
        self.actor_event(interp, id, "after", "dance", &ev);
    }

    /// Its opacity: `on fade` before, `after fade` once it's set.
    pub(super) fn actor_fade(&mut self, interp: &mut Interp, id: u64, v: Value) {
        let key = (id, "fade".to_owned());
        if self.state.in_setter.contains(&key) {
            self.sprite_set(id, "alpha", &v);
            return;
        }
        self.state.in_setter.push(key.clone());
        let ev = Self::actor_ev(vec![("alpha", v.clone())]);
        if !self.actor_event(interp, id, "on", "fade", &ev) {
            self.sprite_set(id, "alpha", &v);
        }
        self.actor_event(interp, id, "after", "fade", &ev);
        self.state.in_setter.retain(|k| *k != key);
    }

    /// What the engine did with the characters since the last frame, for
    /// their own scripts: the dances it asked for and the animations it played.
    pub(super) fn sync_actor_mods(&mut self, interp: &mut Interp, death: bool) {
        for id in self.mod_ids(death) {
            let (dances, plays) = (self.actor_handles(id, "dance"), self.actor_handles(id, "play"));
            let Some(a) = self.actor(id) else { continue };
            let danced = if dances { a.dance_log.replace(Vec::new()).unwrap_or_default() } else { vec![] };
            let played = if plays { a.anim_log.replace(Vec::new()).unwrap_or_default() } else { vec![] };
            for (name, force, hold) in played {
                let ev = Self::play_ev(&name, force, hold, false);
                self.actor_event(interp, id, "on", "play", &ev);
                self.actor_event(interp, id, "after", "play", &ev);
            }
            for force in danced {
                self.actor_dance(interp, id, force, false);
            }
            // What the scripts themselves played isn't sent back.
            if let Some(a) = self.actor(id).filter(|_| plays) {
                a.anim_log = Some(Vec::new());
            }
        }
    }

    fn mod_ids(&self, death: bool) -> Vec<u64> {
        let mut ids: Vec<u64> = self.state.actor_mods.keys().copied().filter(|id| !death || *id == CHAR).collect();
        ids.sort_by_key(|id| (id & CHAR == 0, *id));
        ids
    }

    /// `on anim_frame` and `on anim_done` for characters' own scripts.
    pub(super) fn actor_frames(&mut self, interp: &mut Interp, death: bool) {
        for id in self.mod_ids(death) {
            if self.actor_handles(id, "anim_frame") {
                let Some(now) = self.actor(id).map(|a| (a.current().to_owned(), a.frame_number())) else { continue };
                let last = self.state.actor_mods.get(&id).and_then(|m| m.seen.clone());
                if !now.0.is_empty() && last.as_ref() != Some(&now) {
                    // A long frame passes some over: each still counts.
                    let from = match &last {
                        Some(l) if l.0 == now.0 && now.1 > l.1 => l.1 + 1,
                        _ => now.1,
                    };
                    for n in from..=now.1 {
                        if let Some(m) = self.state.actor_mods.get_mut(&id) {
                            m.seen = Some((now.0.clone(), n));
                        }
                        let ev = Self::actor_ev(vec![("anim", Value::str(&now.0)), ("frame", Value::Int(n as i64))]);
                        self.actor_event(interp, id, "on", "anim_frame", &ev);
                        self.actor_event(interp, id, "after", "anim_frame", &ev);
                        // Something else plays now.
                        if self.actor(id).is_none_or(|a| a.current() != now.0) {
                            break;
                        }
                    }
                }
            }
            if self.actor_handles(id, "anim_done") {
                if let Some(name) = self.actor(id).and_then(|a| a.take_finished()) {
                    let ev = Self::actor_ev(vec![("anim", Value::from(name))]);
                    self.actor_event(interp, id, "on", "anim_done", &ev);
                    self.actor_event(interp, id, "after", "anim_done", &ev);
                }
            }
        }
    }

    /// `on update` for the player's own scripts while the game over screen is up.
    pub(super) fn actor_update(&mut self, interp: &mut Interp, id: u64, dt: f64) {
        if self.actor_handles(id, "update") {
            let ev = Self::actor_ev(vec![("dt", Value::Float(dt))]);
            self.actor_event(interp, id, "on", "update", &ev);
            self.actor_event(interp, id, "after", "update", &ev);
        }
    }

    /// A character's plain scripts are loaded: from now on it says what it does.
    pub(super) fn add_actor_mod(&mut self, id: u64, m: Rc<ModuleScript>) {
        self.state.actor_mods.entry(id).or_default().mods.push(m);
        let (dances, plays) = (self.actor_handles(id, "dance"), self.actor_handles(id, "play"));
        if let Some(a) = self.actor(id) {
            if dances {
                a.dance_log.get_or_insert_default();
            }
            if plays {
                a.anim_log.get_or_insert_default();
            }
        }
    }

    /// Someone else stands in a slot: `on actor_change(e)`.
    pub(super) fn actor_changed(&mut self, interp: &mut Interp, slot: usize) {
        let ev = Self::actor_ev(vec![("actor", Value::Host(HostRef { kind: K_RM_ACTOR, id: slot as u64 }))]);
        interp.run_in_modules(self, "on", "actor_change", &ev);
        interp.run_in_modules(self, "after", "actor_change", &ev);
    }

    /// `actor.spawn(id)`: another character, as a sprite the script places. Its
    /// own scripts run with it as `self` and a `shared` of its own.
    fn spawn(&mut self, interp: &mut Interp, id: &str) -> Result<Value, String> {
        let v = self.fetch_character(id)?;
        let Some(sid) = Self::sprite_id(&v) else { return Ok(Value::Null) };
        // On the stage only to be seen, it doesn't dance by itself.
        let every = self.actor(sid).map_or(0.0, |a| std::mem::take(&mut a.dance_every));
        self.state.actor_mods.entry(sid).or_default().dance_every = every;
        let sing = funkin_core::stage::load_character(&self.assets.root, id).map_or(8.0, |d| d.sing_time);
        if let Some(w) = self.world.as_deref_mut() {
            w.set_sing_steps(sid, sing);
            w.spawn_holds.insert(sid as usize, 0.0);
        }
        for file in super::api_bind::character_files(self.assets.root(), id) {
            let Ok(src) = funkin_core::vfs::read_to_string(&file) else { continue };
            let src = format!("let __self = find(\"#sprite {sid}\"); let mut shared = #{{}}; {src}");
            match interp.load_module_apart(self, &src, &file.display().to_string()) {
                Ok(m) => {
                    let m = Rc::new(m);
                    self.add_actor_mod(sid, m.clone());
                    if let Err(e) = interp.run_handlers(self, &m, "on", "load", &Self::actor_ev(vec![])) {
                        interp.warn_once(e);
                    }
                }
                Err(e) => interp.warn_once(e),
            }
        }
        if let v @ Value::Instance(_) = self.bind_fetched(interp, id, v) {
            return Ok(v);
        }
        Ok(Value::Host(HostRef { kind: K_RM_SPRITE, id: sid }))
    }

    /// `stage.add(actor, #{ events: true })`: it hears the song's events and
    /// dances, like the stage's own.
    pub(super) fn actor_joins(&mut self, interp: &mut Interp, v: &Value) {
        let Some(id) = Self::sprite_id(v).filter(|id| id & CHAR == 0) else { return };
        let Some(m) = self.state.actor_mods.get(&id) else { return };
        let (mods, every) = (m.mods.clone(), m.dance_every);
        if let Some(a) = self.actor(id) {
            a.dance_every = every;
        }
        for m in mods {
            interp.list_module(&m);
            self.state.rm_loaded.push(m);
        }
    }

    /// `self.react(e)`: the engine's own answer to a note, for this character.
    fn react(&mut self, interp: &mut Interp, id: u64, e: &Value) -> Result<(), String> {
        let name = e.field("event").map(|v| v.to_string()).unwrap_or_default();
        let hook = match name.as_str() {
            "note_hit" => "onNoteHit",
            "note_miss" => "onNoteMiss",
            "press_miss" => "onNoteGhostMiss",
            "hold_drop" => "onNoteHoldDrop",
            _ => return Ok(()),
        };
        let note = e.field("note").unwrap_or(Value::Null);
        let of = |interp: &mut Interp, host: &mut Self, k: &str, d: Value| if note.is_null() { d } else { interp.get(host, &note, k).unwrap_or(Value::Null) };
        let lane = of(interp, self, "lane", e.field("lane").unwrap_or(Value::Int(0)));
        let player = of(interp, self, "player", Value::Bool(true));
        let kind = of(interp, self, "kind", Value::Null);
        let was = self.plays_logged(id);
        if id & CHAR != 0 {
            let ev = Value::object(vec![("mustHit", player), ("dir", lane), ("kind", kind), ("eventCanceled", e.field("cancelled").unwrap_or(Value::Bool(false)))]);
            self.sprite_call(interp, id, hook, &[ev]);
        } else if let (Some(w), Some(dir)) = (self.world.as_deref_mut(), NoteDirection::from_index(lane.i().clamp(0, 3) as usize)) {
            w.singer_note(id as usize, name == "note_hit", dir);
        }
        self.tell_plays(interp, id, was);
        Ok(())
    }

    /// Something a character's script says for the engine to ask later.
    pub(super) fn actor_says(&mut self, interp: &mut Interp, id: u64, what: &'static str) -> Option<Value> {
        let func = self.state.actor_fns.get(&(id, what)).cloned()?;
        match interp.call(self, &func, vec![]) {
            Ok(v) => Some(v),
            Err(e) => {
                interp.warn_once(e);
                None
            }
        }
    }

    // -------------------------------------------------------------- fields

    pub(super) fn base_get(&mut self, interp: &mut Interp, obj: HostRef, field: &str) -> Result<Option<Value>, String> {
        if obj.kind == K_RM_CAM {
            return Ok(match field {
                "min_x" | "min_y" | "max_x" | "max_y" if obj.id == 0 => {
                    let i = ["min_x", "min_y", "max_x", "max_y"].iter().position(|f| *f == field).unwrap_or(0);
                    let l = self.world.as_deref().map_or(f64::INFINITY, |w| w.camera.limits[i]);
                    Some(if l.is_finite() { Value::Float(l) } else { Value::Null })
                }
                "still_box" if obj.id == 0 => Some(self.world.as_deref().and_then(|w| w.still_box).map_or(Value::Null, |b| Value::array(b.iter().map(|v| Value::Float(*v)).collect()))),
                // How far the view is from what it follows.
                "offset_x" | "offset_y" => {
                    let p = Value::Host(HostRef { kind: K_CAMPT, id: obj.id | 1 << 8 });
                    Some(interp.get(self, &p, if field == "offset_x" { "x" } else { "y" })?)
                }
                "shaders" => {
                    let l = match obj.id {
                        0 => &self.state.cam_filters[..],
                        1 => &self.state.hud_filters,
                        i => self.state.other_filters.get(&i).map_or(&[][..], |l| l),
                    };
                    let ids: Vec<u64> = l.iter().map(|s| s.borrow().id).collect();
                    Some(Value::array(ids.into_iter().map(|id| self.rm_wrap(Value::Host(HostRef { kind: K_SHADER, id }))).collect()))
                }
                _ => None,
            });
        }
        if obj.kind == K_RM_TIMERS {
            return Ok((field == "paused").then(|| Value::Bool(self.state.rm_timers.get(obj.id as usize).is_some_and(|g| g.paused))));
        }
        if obj.kind == K_RM_VOICE && field == "volume" {
            return Ok(Some(Value::Float(if obj.id == 2 { self.state.voices_volume.unwrap_or(1.0) as f64 } else if self.state.voices_off.is_some_and(|v| v[obj.id as usize & 1]) { 0.0 } else { 1.0 })));
        }
        let Some(id) = id_of(obj) else { return Ok(None) };
        if let Some(v) = self.checkbox_get(id, field) {
            return Ok(Some(v));
        }
        let is_char = id & CHAR != 0;
        if is_char && self.actor(id).is_none() {
            return Ok(None);
        }
        let engine = Self::sprite_ref(id);
        let killed = self.state.killed.contains(&id);
        Ok(Some(match field {
            "frame" => Value::Int(self.actor(id).map_or(0, |a| a.frame_number()) as i64),
            "frame_count" => Value::Int(self.actor(id).map_or(0, |a| a.frame_count()) as i64),
            "loops" => Value::Bool(self.actor(id).is_some_and(|a| a.looped())),
            "playing" => Value::Bool(self.actor(id).is_some_and(|a| (!a.current().is_empty() || a.is_raw()) && !a.finished() && !a.paused)),
            "alive" => Value::Bool(!killed),
            "name" => self.sprite_get(id, "name").unwrap_or(Value::Null),
            "frame_width" | "frame_height" => f(self.actor(id).map_or(0.0, |a| a.frame_size()[usize::from(field == "frame_height")])),
            "frame_offset_x" | "frame_offset_y" => f(self.actor(id).map_or(0.0, |a| a.frame_offset()[usize::from(field == "frame_offset_y")])),
            "spin_drag" => f(self.actor(id).map_or(0.0, |a| a.angular_drag)),
            "tile_x" | "tile_y" => f(self.actor(id).and_then(|a| a.tile).map_or(0.0, |t| t.scroll[usize::from(field == "tile_y")])),
            "transform" => Value::Host(HostRef { kind: K_MATRIX, id }),
            "on_anim_label" => Value::Null,
            // Characters, in a slot or spawned.
            "slot" => Value::str(match self.sprite_get(id, "characterType").map(|v| v.to_string()).as_deref() {
                Some("bf") => "player",
                Some("dad") => "opponent",
                Some("gf") => "spectator",
                _ => "other",
            }),
            "id" if !is_char => self.state.fetched_ids.get(&id).map_or(Value::Null, |s| Value::str(s)),
            "left" | "top" if !is_char => f(self.actor(id).map_or(0.0, |a| if field == "left" { a.x } else { a.y })),
            "home_left" | "home_top" => {
                let p = interp.get(self, &engine, "originalPosition")?;
                interp.get(self, &p, if field == "home_left" { "x" } else { "y" })?
            }
            "feet" => {
                let [w, h] = self.actor(id).map_or([0.0; 2], |a| a.size());
                pair(w as f64 / 2.0, h as f64)
            }
            "anchor" => {
                let [x, y] = self.actor(id).map_or([0.0; 2], |a| a.global_offsets);
                pair(x as f64, y as f64)
            }
            "spot_x" | "spot_y" if !is_char => {
                let i = usize::from(field == "spot_y");
                f(self.actor(id).map_or(0.0, |a| if i == 0 { a.x } else { a.y } - spawn_shift(a)[i]))
            }
            "holding" => Value::Bool(self.actor(id).is_some_and(|a| a.locked)),
            "danced" => Value::Bool(self.actor(id).is_some_and(|a| a.has_danced)),
            "death_camera" => {
                let d = self.world.as_deref().and_then(|w| w.chars.get((id & 0xFF) as usize)?.as_ref()).map(|c| c.death.camera_offsets).unwrap_or_default();
                pair(d[0], d[1])
            }
            "death_quote" => self.state.actor_fns.get(&(id, "death_quote")).cloned().unwrap_or(Value::Null),
            "death_camera_by" => self.state.actor_fns.get(&(id, "death_camera_by")).cloned().unwrap_or(Value::Null),
            _ => return Ok(None),
        }))
    }

    pub(super) fn base_set(&mut self, interp: &mut Interp, obj: HostRef, field: &str, v: &Value) -> Result<bool, String> {
        if obj.kind == K_RM_CAM {
            match field {
                "shaders" => {
                    let list = match v {
                        Value::Array(l) => l.borrow().clone(),
                        Value::Null => vec![],
                        one => vec![one.clone()],
                    };
                    let mut out = vec![];
                    for s in list {
                        let s = self.rm_target_more(interp, &s);
                        out.push(match self.shader_of(&s) {
                            Some(x) => Value::Host(HostRef { kind: K_FILTER, id: x.borrow().id }),
                            None => Value::Host(HostRef { kind: K_FILTER, id: NO_FILTER }),
                        });
                    }
                    self.set(interp, HostRef { kind: K_CAMERA, id: obj.id }, "filters", Value::array(out))?;
                    return Ok(true);
                }
                "min_x" | "min_y" | "max_x" | "max_y" if obj.id == 0 => {
                    let i = ["min_x", "min_y", "max_x", "max_y"].iter().position(|f| *f == field).unwrap_or(0);
                    if let Some(w) = self.world.as_deref_mut() {
                        w.camera.limits[i] = if v.is_null() { if i < 2 { f64::NEG_INFINITY } else { f64::INFINITY } } else { v.f() };
                    }
                    return Ok(true);
                }
                "still_box" if obj.id == 0 => {
                    if let Some(w) = self.world.as_deref_mut() {
                        w.still_box = match v {
                            Value::Array(l) => Some([0, 1, 2, 3].map(|i| l.borrow().get(i).map_or(0.0, Value::f))),
                            _ => None,
                        };
                    }
                    return Ok(true);
                }
                "offset_x" | "offset_y" => {
                    let p = Value::Host(HostRef { kind: K_CAMPT, id: obj.id | 1 << 8 });
                    interp.set(self, &p, if field == "offset_x" { "x" } else { "y" }, v.clone())?;
                    return Ok(true);
                }
                _ => return Ok(false),
            }
        }
        if obj.kind == K_RM_TIMERS {
            if let ("paused", Some(g)) = (field, self.state.rm_timers.get_mut(obj.id as usize)) {
                g.paused = v.truthy();
                return Ok(true);
            }
            return Ok(false);
        }
        if obj.kind == K_RM_VOICE && field == "volume" {
            if obj.id == 2 {
                self.state.voices_volume = Some(v.f().clamp(0.0, 1.0) as f32);
                return Ok(true);
            }
            self.state.voices_off.get_or_insert_default()[obj.id as usize & 1] = v.f() <= 0.0;
            return Ok(true);
        }
        let Some(id) = id_of(obj) else { return Ok(false) };
        if self.checkbox_set(id, field, v) {
            return Ok(true);
        }
        match field {
            "death_quote" | "death_camera_by" => {
                let key = (id, if field == "death_quote" { "death_quote" } else { "death_camera_by" });
                if v.is_null() {
                    self.state.actor_fns.remove(&key);
                } else {
                    self.state.actor_fns.insert(key, v.clone());
                }
                return Ok(true);
            }
            "alpha" if self.actor_handles(id, "fade") => {
                self.actor_fade(interp, id, v.clone());
                return Ok(true);
            }
            "slot" => {
                let t = match v.to_string().as_str() {
                    "player" => "bf",
                    "opponent" => "dad",
                    "spectator" => "gf",
                    // (Nobody's: it sings for no one.)
                    _ => return Ok(true),
                };
                self.sprite_set(id, "characterType", &Value::str(t));
                return Ok(true);
            }
            "home_left" | "home_top" => {
                let p = interp.get(self, &Self::sprite_ref(id), "originalPosition")?;
                interp.set(self, &p, if field == "home_left" { "x" } else { "y" }, v.clone())?;
                return Ok(true);
            }
            "shader" => {
                // Rim light follows the picture's own frames.
                let s = self.rm_target_more(interp, v);
                if let Some(s) = self.shader_of(&s) {
                    let mut s = s.borrow_mut();
                    s.auto_frame |= s.class == Class::DropShadow;
                }
                return Ok(false);
            }
            _ => {}
        }
        let Some(a) = self.actor(id) else { return Ok(false) };
        match field {
            "frame" => {
                a.frame_override = None;
                a.set_frame_number(v.i().max(0) as usize);
            }
            "loops" => a.set_looped(v.truthy()),
            "danced" => a.has_danced = v.truthy(),
            "holding" => a.locked = v.truthy(),
            "spin_drag" => a.angular_drag = v.f() as f32,
            "tile_x" | "tile_y" => {
                if let Some(t) = a.tile.as_mut() {
                    t.scroll[usize::from(field == "tile_y")] = v.f() as f32;
                }
            }
            "left" if id & CHAR == 0 => a.x = v.f() as f32,
            "top" if id & CHAR == 0 => a.y = v.f() as f32,
            _ => return Ok(false),
        }
        Ok(true)
    }

    // ------------------------------------------------------------- methods

    pub(super) fn base_call(&mut self, interp: &mut Interp, obj: HostRef, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        if obj.kind == K_RM_TIMERS {
            return self.group_timers(interp, obj.id as usize, method, a);
        }
        if let (K_RM_CAM, "track", 0) = (obj.kind, method, obj.id) {
            let who = Self::sprite_id(&self.rm_target_more(interp, &arg(a, 0)));
            let speed = if arg(a, 1).is_null() { 1.0 } else { arg(a, 1).f() };
            if let Some(w) = self.world.as_deref_mut() {
                w.tracked = who.filter(|id| id & CHAR == 0).map(|id| (id as usize, speed));
            }
            return Ok(Some(Value::Null));
        }
        if let (K_RM_CAM, "fade") = (obj.kind, method) {
            // `steps`: in a few hard steps, as on an old console.
            let o = arg(a, 0);
            let steps = opt(&o, "steps");
            if steps.is_null() {
                return Ok(None);
            }
            let white = color_of(&opt(&o, "color")) & 0xFF_FFFF == 0xFF_FFFF && !opt(&o, "color").is_null();
            let how = match (white, !matches!(opt(&o, "out"), Value::Bool(false))) {
                (false, true) => "fadeToBlack",
                (false, false) => "fadeBlack",
                (true, true) => "fadeWhite",
                (true, false) => "fadeFromWhite",
            };
            let time = if opt(&o, "time").is_null() { Value::Float(1.0) } else { opt(&o, "time") };
            return self.class_call(interp, "RetroCameraFade", how, vec![Value::Host(HostRef { kind: K_CAMERA, id: obj.id }), steps, time]);
        }
        if let (K_RM_LINE, "lanes") = (obj.kind, method) {
            let n = self.state.strum[obj.id as usize].keys;
            let mut out = vec![];
            for i in 0..n {
                out.push(self.rm_call(interp, obj, "lane", vec![Value::Int(i as i64)])?.unwrap_or(Value::Null));
            }
            return Ok(Some(Value::array(out)));
        }
        let Some(id) = id_of(obj) else { return Ok(None) };
        let is_char = id & CHAR != 0;
        let person = is_char || self.state.actor_mods.contains_key(&id);
        if self.actor(id).is_none() {
            return Ok(None);
        }
        let o = arg(a, 1);
        Ok(Some(match method {
            "play" => {
                let name = arg(a, 0).to_string();
                let force = opt(&o, "force").is_null() || yes(&o, "force");
                let (hold, reverse, direct) = (yes(&o, "hold"), yes(&o, "reverse"), yes(&o, "direct"));
                if person {
                    self.actor_play(interp, id, &name, [force, hold, reverse, direct]);
                    return Ok(Some(Value::Null));
                }
                let Some(act) = self.actor(id) else { return Ok(None) };
                let from = opt(&o, "frame");
                if act.is_animate() && !act.psych_atlas && (name.is_empty() || arg(a, 0).is_null()) {
                    // The picture's whole timeline.
                    act.play_timeline(from.i().max(0) as u32, None);
                    return Ok(Some(Value::Null));
                }
                // A part of the timeline by its label (a picture placed as Psych does knows only its animations).
                if !act.psych_atlas {
                    act.auto_label(&name);
                }
                if act.is_animate() && !act.has_anim(&name) {
                    // Nothing of that name: what's on goes on, or the whole timeline plays.
                    if act.current().is_empty() {
                        act.play_timeline(0, None);
                    }
                    return Ok(Some(Value::Null));
                }
                act.play(&name, force, hold);
                act.reversed = reverse;
                if !from.is_null() {
                    act.set_frame_number(from.i().max(0) as usize);
                }
                Value::Null
            }
            "pause" | "resume" => {
                if let Some(act) = self.actor(id) {
                    act.paused = method == "pause";
                }
                Value::Null
            }
            "update_size" if is_char && self.world.as_deref().is_some_and(|w| w.psych) && self.fit_box((id & 0xffff_ffff) as usize) => Value::Null,
            "kill" | "revive" | "update_size" => {
                let m = if method == "update_size" { "updateHitbox" } else { method };
                self.sprite_call(interp, id, m, &[]);
                Value::Null
            }
            "has_anim" => Value::Bool(self.actor(id).is_some_and(|x| x.has_anim(&arg(a, 0).to_string()))),
            "flicker" if is_char => {
                let o = arg(a, 0);
                let num = |k: &str, d: f64| if opt(&o, k).is_null() { Value::Float(d) } else { opt(&o, k) };
                let on = |k: &str| Value::Bool(!matches!(opt(&o, k), Value::Bool(false)));
                let args = vec![Self::sprite_ref(id), num("time", 1.0), num("every", 0.04), on("show_after"), on("force"), opt(&o, "done")];
                return self.class_call(interp, "FlxFlicker", "flicker", args);
            }
            "grow_part" => {
                // (Every copy of the part unless told `false`.)
                self.sprite_call(interp, id, "scaleElement", a);
                Value::Null
            }
            "set_image" => {
                let img = self.rm_target_more(interp, &arg(a, 0));
                if let Value::Host(HostRef { kind: K_SNAP, .. }) = img {
                    self.sprite_set(id, "frame", &img);
                    return Ok(Some(Value::Null));
                }
                let key = img.to_string();
                if !opt(&o, "frame_width").is_null() || self.picture_kind(&key) != "animateatlas" {
                    return Ok(None);
                }
                self.sprite_call(interp, id, "loadTextureAtlas", &[Value::str(&key), Value::Null, Value::object(vec![("swfMode", Value::Bool(yes(&o, "swf")))])]);
                Value::Null
            }
            "dance" if person => {
                let o = arg(a, 0);
                self.actor_dance(interp, id, opt(&o, "force").is_null() || yes(&o, "force"), yes(&o, "direct"));
                Value::Null
            }
            "sing" | "miss" if person => {
                let suffix = if opt(&o, "suffix").is_null() { String::new() } else { opt(&o, "suffix").to_string() };
                let miss = method == "miss" || yes(&o, "miss");
                let Some(d) = NoteDirection::from_index(lane_of(&arg(a, 0)) % 4) else { return Ok(Some(Value::Null)) };
                if is_char {
                    let was = self.plays_logged(id);
                    if let Some(c) = self.world.as_deref_mut().and_then(|w| w.chars.get_mut((id & 0xFF) as usize)?.as_mut()) {
                        c.sing_suffix(d, miss, &suffix);
                    }
                    // Its scripts hear about this one now, not next frame.
                    self.tell_plays(interp, id, was);
                } else {
                    let up = ["LEFT", "DOWN", "UP", "RIGHT"][lane_of(&arg(a, 0)) % 4];
                    let end = if suffix.is_empty() { String::new() } else { format!("-{suffix}") };
                    self.actor_play(interp, id, &format!("sing{up}{}{end}", if miss { "miss" } else { "" }), [true, false, false, false]);
                }
                Value::Null
            }
            "react" if person => {
                self.react(interp, id, &arg(a, 0))?;
                Value::Null
            }
            // Back where the stage put it.
            "go_home" if is_char => {
                self.sprite_call(interp, id, "resetPosition", &[]);
                Value::Null
            }
            // Its pose now, as a picture for `set_image`.
            "snapshot" if is_char => match self.sprite_call(interp, id, "updateFramePixels", &[]) {
                Some(v) => self.rm_wrap(v),
                None => Value::Null,
            },
            "hide_layers" => {
                let start = arg(a, 0).to_string();
                if let Some(at) = self.actor(id).and_then(|x| x.atlas_mut()) {
                    for (t, (_, layers)) in at.layer_table().into_iter().enumerate() {
                        for (l, (name, _)) in layers.iter().enumerate() {
                            if name.starts_with(&start) {
                                at.set_layer_visible(t, l, false);
                            }
                        }
                    }
                }
                Value::Null
            }
            // The parts of its picture with that word in their name: `part.attach(sprite)`.
            "parts" => {
                let word = arg(a, 0);
                let attach = Value::native(move |interp, host, _, args| {
                    let el = Value::object(vec![("sprite", arg(&args, 0))]);
                    host.call(interp, HostRef { kind: K_SPRITE, id }, "__inject", vec![word.clone(), el, Value::Bool(false)])?;
                    Ok(Value::Null)
                });
                Value::array(vec![Value::object(vec![("attach", attach)])])
            }
            _ => return Ok(None),
        }))
    }

    fn group_timers(&mut self, interp: &mut Interp, g: usize, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        match method {
            "after" | "every" => {
                let t = self.rm_call(interp, super::api_bind::ns_ref("timer"), method, a.to_vec())?.unwrap_or(Value::Null);
                if let (Value::Host(h), Some(g)) = (&t, self.state.rm_timers.get_mut(g)) {
                    g.ids.push(h.id);
                }
                Ok(Some(t))
            }
            "stop" => {
                if let Some(g) = self.state.rm_timers.get_mut(g) {
                    let ids = std::mem::take(&mut g.ids);
                    self.state.timers.retain(|t| !ids.contains(&t.id));
                }
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }

    // ------------------------------------------------------------- shaders

    pub(super) fn shader_field_get(&mut self, interp: &mut Interp, id: u64, field: &str) -> Result<Value, String> {
        let Some(class) = self.state.shaders.get(id as usize).map(|s| s.borrow().class) else { return Ok(Value::Null) };
        Ok(self.get(interp, HostRef { kind: K_SHADER, id }, shader_field(class, field))?.unwrap_or(Value::Null))
    }

    pub(super) fn shader_field_set(&mut self, interp: &mut Interp, id: u64, field: &str, v: Value) -> Result<(), String> {
        let Some(class) = self.state.shaders.get(id as usize).map(|s| s.borrow().class) else { return Ok(()) };
        if let (Class::OverlayBlend, "image") = (class, field) {
            // Another sprite's picture, or a file.
            let tex = Self::sprite_id(&v).and_then(|s| self.actor(s)).and_then(|a| a.image_texture());
            let file = if let Value::Str(k) = &v { Some(self.image_file(k)) } else { None };
            if let Some(s) = self.state.shaders.get(id as usize) {
                let mut s = s.borrow_mut();
                match (tex, file) {
                    (Some(t), _) => s.set_texture("funnyShit", t),
                    (_, Some(p)) => s.set_image("funnyShit", p),
                    _ => {}
                }
            }
            return Ok(());
        }
        let v = if field.ends_with("color") && matches!(v, Value::Str(_)) { Value::Int(color_of(&v)) } else { v };
        self.set(interp, HostRef { kind: K_SHADER, id }, shader_field(class, field), v)?;
        Ok(())
    }

    /// The engine's name for a shader's field, for tweens.
    pub(super) fn shader_tween_field(&self, id: u64, field: &str) -> String {
        self.state.shaders.get(id as usize).map_or(field.to_owned(), |s| shader_field(s.borrow().class, field).to_owned())
    }

    pub(super) fn shader_method(&mut self, interp: &mut Interp, id: u64, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        let Some(s) = self.state.shaders.get(id as usize).cloned() else { return Ok(Some(Value::Null)) };
        // `shader.pulse(speed)`: light that comes and goes with `advance`.
        let speed = self.state.shader_speed.get(&id).copied();
        Ok(Some(match (method, speed) {
            ("advance", Some(speed)) => {
                let mut s = s.borrow_mut();
                let v = s.uniform("alphaShit").and_then(|v| v.first().copied()).unwrap_or(0.0) + speed * arg(a, 0).f();
                s.set_uniform("alphaShit", vec![v]);
                Value::Null
            }
            ("reset", Some(_)) => {
                s.borrow_mut().set_uniform("alphaShit", vec![0.0]);
                Value::Null
            }
            // Its own time goes on.
            ("advance", None) => self.shader_call(interp, id, "update", a),
            _ => return Ok(None),
        }))
    }

    fn effect(&mut self, class: Class) -> Value {
        let v = self.make_shader(class, None);
        self.rm_wrap(v)
    }

    // ---------------------------------------------------------- namespaces

    pub(super) fn base_ns_get(&mut self, interp: &mut Interp, ns: &str, field: &str) -> Result<Option<Value>, String> {
        if let Some(v) = self.menu_ns_get(interp, ns, field)? {
            return Ok(Some(v));
        }
        let go = |st: &super::HostState, f: &str| st.class_statics.get(&("GameOverSubState".to_owned(), f.to_owned())).cloned().unwrap_or_else(|| Value::str(""));
        Ok(Some(match (ns, field) {
            ("game_over", "locked") => Value::Bool(self.state.go.ctl.must_not_exit),
            ("game_over", "quote_played") => Value::Bool(self.state.go.ctl.has_played_quote),
            ("game_over", "music_suffix") => go(self.state, "musicSuffix"),
            ("game_over", "sound_suffix") => go(self.state, "blueBallSuffix"),
            ("game_over", "anim_suffix") => go(self.state, "animationSuffix"),
            ("game_over", "focus") => pair(self.state.go.follow[0], self.state.go.follow[1]),
            ("game_over", "focus_x" | "focus_y") => Value::Float(self.state.go.follow[usize::from(field == "focus_y")]),
            ("song", "pause_music_suffix") => self.state.class_statics.get(&("PauseSubState".to_owned(), "musicSuffix".to_owned())).cloned().unwrap_or_else(|| Value::str("")),
            ("song", "testing") => Value::Bool(crate::play::is_playtest()),
            ("cam", "offset_x" | "offset_y") => return self.base_get(interp, HostRef { kind: K_RM_CAM, id: 0 }, field),
            ("stage", "items") => {
                let n = self.world.as_deref().map_or(0, |w| w.props.len()) as u64;
                // (One a script made from a class of its own is that object.)
                let mut v: Vec<Value> = (0..n).map(|id| self.state.class_sprites.get(&id).cloned().unwrap_or(Value::Host(HostRef { kind: K_RM_SPRITE, id }))).collect();
                for id in 0..3 {
                    if self.world.as_deref().is_some_and(|w| w.chars[id as usize].is_some()) {
                        v.push(Value::Host(HostRef { kind: K_RM_ACTOR, id }));
                    }
                }
                Value::array(v)
            }
            // What the stage's own file places.
            ("stage", "props") => {
                let named = self.world.as_deref().map(|w| w.props.iter().enumerate().filter(|(_, p)| !p.name.is_empty()).map(|(i, _)| i as u64).collect::<Vec<_>>()).unwrap_or_default();
                Value::array(named.into_iter().map(|id| Value::Host(HostRef { kind: K_RM_SPRITE, id })).collect())
            }
            ("hud", "rating_offset") => pair(self.state.popup_offsets[0] as f64, self.state.popup_offsets[1] as f64),
            ("hud", "subtitles") => self.rm_wrap(Value::Host(HostRef { kind: K_SUBS, id: 0 })),
            ("input", "locked") => Value::Bool(self.state.keys_locked),
            ("screen", "time") => Value::Float(super::open_secs()),
            ("screen", "dt") => Value::Float(super::flx_elapsed()),
            _ => return Ok(None),
        }))
    }

    pub(super) fn base_ns_set(&mut self, interp: &mut Interp, ns: &str, field: &str, v: &Value) -> Result<bool, String> {
        if self.menu_ns_set(ns, field, v) {
            return Ok(true);
        }
        let text = |s: &mut Self, class: &str, f: &str| {
            s.state.class_statics.insert((class.to_owned(), f.to_owned()), if v.is_null() { Value::str("") } else { v.clone() });
        };
        match (ns, field) {
            ("game_over", "locked") => self.state.go.ctl.must_not_exit = v.truthy(),
            ("game_over", "quote_played") => self.state.go.ctl.has_played_quote = v.truthy(),
            ("game_over", "music_suffix") => text(self, "GameOverSubState", "musicSuffix"),
            ("game_over", "sound_suffix") => text(self, "GameOverSubState", "blueBallSuffix"),
            ("game_over", "anim_suffix") => text(self, "GameOverSubState", "animationSuffix"),
            ("game_over", "focus") => {
                self.state.go.follow = [at(v, 0), at(v, 1)];
                self.state.go.follow_moved = true;
            }
            ("game_over", "focus_x" | "focus_y") => {
                let p = Value::Host(HostRef { kind: K_GOFOLLOW, id: 0 });
                interp.set(self, &p, if field == "focus_x" { "x" } else { "y" }, v.clone())?;
            }
            ("song", "pause_music_suffix") => text(self, "PauseSubState", "musicSuffix"),
            ("cam", "offset_x" | "offset_y") => return self.base_set(interp, HostRef { kind: K_RM_CAM, id: 0 }, field, v),
            ("hud", "rating_offset") => self.state.popup_offsets = [at(v, 0) as f32, at(v, 1) as f32],
            ("input", "locked") => self.state.keys_locked = v.truthy(),
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn base_ns_call(&mut self, interp: &mut Interp, ns: &str, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        if let Some(v) = self.menu_ns_call(interp, ns, method, a)? {
            return Ok(Some(v));
        }
        let (a0, o) = (arg(a, 0), arg(a, 1));
        Ok(Some(match (ns, method) {
            ("actor", "spawn") => {
                let v = self.spawn(interp, &a0.to_string())?;
                // Drawn for the other side: it faces the other way.
                if yes(&o, "player") {
                    if let Some(a) = Self::sprite_id(&v).and_then(|id| self.actor(id)) {
                        a.flip_x = !a.flip_x;
                    }
                }
                return Ok(Some(v));
            }
            ("note", "define") => {
                let id = a0.to_string();
                self.state.defined_kinds.insert(id, (opt(&o, "title").to_string(), yes(&o, "no_anim")));
                Value::Null
            }
            ("game_over", "start_music") => {
                let volume = if opt(&a0, "volume").is_null() { 1.0 } else { opt(&a0, "volume").f() as f32 };
                self.state.go.cmds.push(GoCmd::Music(volume, yes(&a0, "force")));
                Value::Null
            }
            ("game_over", "play_quote") => {
                self.state.go.cmds.push(GoCmd::Quote);
                Value::Null
            }
            ("game_over", "play_sound") => {
                self.state.go.cmds.push(GoCmd::BlueBall);
                Value::Null
            }
            ("game_over", "center_player") => {
                let at = self.world.as_deref().map(|w| w.camera.scroll);
                let player = Value::Host(HostRef { kind: K_RM_ACTOR, id: 0 });
                if let Some(at) = at {
                    // (By its hitbox: a character's own x and y are elsewhere.)
                    for (edge, size, at) in [("left", "width", at[0] + 640.0), ("top", "height", at[1] + 360.0)] {
                        let size = interp.get(self, &player, size)?.f();
                        interp.set(self, &player, edge, Value::Float(at - size / 2.0))?;
                    }
                }
                Value::Null
            }
            ("game_over", "reset_zoom") => {
                self.state.go.cmds.push(GoCmd::ResetZoom);
                Value::Null
            }
            ("game_over", "add") => {
                if let Some(id) = Self::sprite_id(&a0).filter(|id| id & CHAR == 0) {
                    if !self.state.go.added.contains(&id) {
                        self.state.go.added.push(id);
                    }
                }
                a0
            }
            ("song", "new_clock") => new_clock(self.assets.root().to_path_buf(), self.world.as_deref().and_then(|w| w.stage.directory.clone())),
            // Another difficulty's notes, in time order as the chart has them (none if there's no such chart).
            ("song", "notes_of") => {
                let var = match opt(&o, "variation") {
                    Value::Str(v) if !v.is_empty() => v.to_string(),
                    _ if self.state.variation.is_empty() => "default".to_owned(),
                    _ => self.state.variation.clone(),
                };
                let Some((notes, _)) = super::chart_values(self.assets, &self.state.song_id, &var, &a0.to_string()) else { return Ok(Some(Value::Null)) };
                let n = |v: &Value, k: &str| v.field(k).unwrap_or(Value::Null);
                Value::array(
                    notes
                        .iter()
                        .map(|v| {
                            let d = n(v, "data").i();
                            // (A chart with three strumlines keeps its own.)
                            let column = match n(v, "params") {
                                Value::Array(l) => l.borrow().iter().find(|p| n(p, "name").to_string() == "column").map(|p| n(p, "value").i()),
                                _ => None,
                            };
                            Value::object(vec![("time", Value::Float(n(v, "time").f() / 1000.0)), ("lane", Value::Int(d.rem_euclid(4))), ("player", Value::Bool(d.rem_euclid(8) < 4)), ("column", Value::Int(column.unwrap_or(d.rem_euclid(8) as i64))), ("spectator", Value::Bool(n(v, "kind").to_string() == "GF Sing")), ("length", Value::Float(n(v, "length").f() / 1000.0)), ("kind", n(v, "kind"))])
                        })
                        .collect(),
                )
            }
            ("cam", "reset") => {
                self.call(interp, HostRef { kind: K_PLAYSTATE, id: 0 }, "resetCamera", vec![])?;
                Value::Null
            }
            // Where the stage stands a slot's character: `[x, y]` of its feet.
            ("stage", "spot") => {
                let c = self.world.as_deref().map(|w| &w.stage.characters);
                let p = c.and_then(|c| match a0.to_string().as_str() {
                    "player" => c.bf.as_ref(),
                    "opponent" => c.dad.as_ref(),
                    _ => c.gf.as_ref(),
                });
                let [x, y] = p.map_or([0.0; 2], |s| s.position);
                pair(x, y)
            }
            ("sprite", "visualizer") => {
                let v = self.construct(interp, "ABotVis", vec![Value::Null, Value::Bool(yes(&a0, "pixel"))])?;
                self.rm_wrap(v)
            }
            ("sprite", "tiled") if !opt(&o, "width").is_null() => {
                // A picture repeated over an area; `tile_x` / `tile_y` slide it.
                let axes = opt(&o, "axes");
                let on = |k: &str| Value::Bool(axes.is_null() || axes.to_string().contains(k));
                let v = self.construct(interp, "FlxTiledSprite", vec![a0, opt(&o, "width"), opt(&o, "height"), on("x"), on("y")])?;
                if let Some(s) = Self::sprite_id(&v).and_then(|id| self.actor(id)) {
                    (s.x, s.y) = (opt(&o, "x").f() as f32, opt(&o, "y").f() as f32);
                }
                self.rm_wrap(v)
            }
            ("video", "hide" | "show") => {
                self.state.video_hidden = method == "hide";
                self.state.video_black = false;
                Value::Null
            }
            // `none`: nothing more to run then.
            ("video", "on_start" | "on_end") if a0.is_null() => {
                self.state.video_signals[if method == "on_start" { 0 } else { 4 }].clear();
                Value::Null
            }
            ("timer", "group") => {
                self.state.rm_timers.push(TimerGroup::default());
                Value::Host(HostRef { kind: K_RM_TIMERS, id: self.state.rm_timers.len() as u64 - 1 })
            }
            ("tween", "path") => {
                let target = self.rm_target_pub(interp, &a0);
                let pts = match &o {
                    Value::Array(l) => l.borrow().iter().map(|p| Value::object(vec![("x", Value::Float(at(p, 0))), ("y", Value::Float(at(p, 1)))])).collect(),
                    _ => vec![],
                };
                let secs = self.rm_secs(&arg(a, 2));
                let opts = self.rm_tween_opts(&arg(a, 3));
                return self.class_call(interp, "FlxTween", "quadPath", vec![target, Value::array(pts), Value::Float(secs), Value::Bool(true), opts]);
            }
            ("input", "just_pressed") if a0.to_string() == "cutscene_advance" => Value::Bool(self.state.cutscene_advance),
            ("input", "key_name") => match a0.to_string().as_str() {
                "cutscene_advance" => Value::str(&self.state.advance_key),
                n => Value::str(n),
            },
            ("save", "beaten" | "beaten_week") => {
                let level = method == "beaten_week";
                let Some(by) = super::save_instance().field(if level { "hasBeatenLevel" } else { "hasBeatenSong" }) else { return Ok(Some(Value::Bool(false))) };
                interp.call(self, &by, vec![a0, opt(&o, "difficulties"), opt(&o, "variation")])?
            }
            ("shader", "adjust_color") => self.effect(Class::AdjustColor),
            ("shader", "rim_light") => {
                let v = self.make_shader(Class::DropShadow, None);
                if let Some(s) = self.shader_of(&v) {
                    s.borrow_mut().auto_frame = true;
                }
                self.rm_wrap(v)
            }
            ("shader", "rain") => self.effect(Class::Rain),
            ("shader", "texture_swap") => self.effect(Class::TextureSwap),
            ("shader", "overlay") => self.effect(Class::OverlayBlend),
            ("shader", "wiggle") => {
                let how = ["dreamy", "wavy", "heat_wave_horizontal", "heat_wave_vertical", "flag"].iter().position(|n| *n == arg(a, 3).to_string()).unwrap_or(0) as i64;
                let v = self.construct(interp, "WiggleEffectRuntime", vec![a0, o, arg(a, 2), Value::Int(how)])?;
                self.rm_wrap(v)
            }
            ("shader", "stage_lights") => {
                let v = self.construct(interp, "SserafimShader", vec![Value::Bool(a0.truthy())])?;
                self.rm_wrap(v)
            }
            ("shader", "blur") => Value::Host(HostRef { kind: K_FILTER, id: NO_FILTER }),
            ("shader", "pulse") => {
                let src = self.text_asset("shaders/building.frag");
                let v = self.make_shader(Class::Runtime, src);
                if let Value::Host(h) = &v {
                    self.state.shader_speed.insert(h.id, if a0.is_null() { 1.0 } else { a0.f() });
                    if let Some(s) = self.shader_of(&v) {
                        s.borrow_mut().set_uniform("alphaShit", vec![1.0]);
                    }
                }
                self.rm_wrap(v)
            }
            _ => return Ok(None),
        }))
    }

    /// `play(#{ force, volume })` on a sound, and its times in seconds.
    pub(super) fn sound_play(&mut self, interp: &mut Interp, engine: &Value, o: &Value) -> Result<Value, String> {
        if !opt(o, "volume").is_null() {
            interp.set(self, engine, "volume", opt(o, "volume"))?;
        }
        interp.call_method(self, engine, "play", vec![Value::Bool(yes(o, "force"))])
    }

    /// The engine base of a script class made on the API's own sprites and
    /// groups: `class X: sprite`, `class X: group`.
    pub(super) fn native_base(&mut self, interp: &mut Interp, base: &str, args: &[Value]) -> Result<Option<Value>, String> {
        Ok(match base {
            "sprite" => Some(self.rm_call(interp, super::api_bind::ns_ref("sprite"), "load", vec![arg(args, 0), arg(args, 1)])?.unwrap_or(Value::Null)),
            "group" => {
                let o = arg(args, 0);
                self.state.groups.push(super::Group { pos: [opt(&o, "x").f(), opt(&o, "y").f()], max_size: opt(&o, "max").i().max(0) as usize, ..Default::default() });
                Some(Value::Host(HostRef { kind: K_RM_GROUP, id: self.state.groups.len() as u64 - 1 }))
            }
            _ => None,
        })
    }

    /// A group's fields and methods that take or give the API's own objects.
    pub(super) fn group_get(&mut self, interp: &mut Interp, id: u64, field: &str) -> Result<Option<Value>, String> {
        Ok(match field {
            "members" => {
                let list = self.state.groups.get(id as usize).map(|g| g.members.clone()).unwrap_or_default();
                let list = list.into_iter().map(|m| self.rm_wrap(m)).collect();
                Some(Value::array(list))
            }
            "letters" => return self.group_get(interp, id, "members"),
            "text" => self.state.groups.get(id as usize).and_then(|g| g.letters.as_ref()).map(|l| Value::str(&l.text)),
            "alive" => Some(Value::Bool(true)),
            "place" => self.state.groups.get(id as usize).and_then(|g| g.letters.as_ref()).map(|l| Value::Int(l.place)),
            "scale_x" | "scale_y" => Some(Value::Float(self.state.groups.get(id as usize).and_then(|g| g.letters.as_ref()).map_or(1.0, |l| l.scale[(field == "scale_y") as usize]))),
            _ => {
                let _ = interp;
                None
            }
        })
    }

    pub(super) fn group_call(&mut self, interp: &mut Interp, id: u64, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        let g = HostRef { kind: K_GROUP, id };
        Ok(match method {
            // `recycle(make)`: one of its members that was killed, brought back, or a new one.
            "recycle" => self.call(interp, g, "recycle", vec![Value::Null, arg(a, 0)])?.map(|v| self.rm_wrap(v)),
            "reset" => {
                interp.set(self, &Value::Host(g), "x", arg(a, 0))?;
                interp.set(self, &Value::Host(g), "y", arg(a, 1))?;
                Some(Value::Null)
            }
            "remove" if a.is_empty() => {
                self.add_obj(&Value::Host(g), false);
                Some(Value::Null)
            }
            "size" => Some(Value::Null),
            // Every sprite in it blinks together.
            "flicker" => {
                let o = arg(a, 0);
                let num = |k: &str, d: f64| match opt(&o, k) {
                    Value::Null => Value::Float(d),
                    v => v,
                };
                let on = |k: &str| Value::Bool(!matches!(opt(&o, k), Value::Bool(false)));
                let args = vec![Value::Host(g), num("time", 1.0), num("every", 0.04), on("show_after"), on("force"), opt(&o, "done")];
                self.class_call(interp, "FlxFlicker", "flicker", args)?
            }
            _ => None,
        })
    }

    /// Whether an engine object is a sound.
    pub(super) fn is_sound(h: HostRef) -> bool {
        h.kind == K_SOUND || h.kind == super::fdj_host::K_FLXSOUND
    }
}

/// `e.no_anim(actor)`: the engine leaves this character's animation for the
/// note to the script.
pub(super) fn no_anim(host_ev: &Value) -> Value {
    let ev = host_ev.clone();
    Value::native(move |_, _, _, a| {
        let id = match arg(&a, 0) {
            Value::Host(h) => id_of(h),
            Value::Instance(i) => i.base_ref().and_then(id_of),
            _ => None,
        };
        if let Some(id) = id {
            let list = ev.field("noAnimFor").filter(|l| matches!(l, Value::Array(_))).unwrap_or_else(|| {
                let l = Value::array(vec![]);
                ev.set_field("noAnimFor", l.clone());
                l
            });
            if let Value::Array(l) = list {
                l.borrow_mut().push(Value::Int(id as i64));
            }
        }
        Ok(Value::Null)
    })
}

/// The characters `no_anim` was called for: which slots, and which spawned ones.
pub(super) fn no_anim_for(host_ev: &Value) -> ([bool; 3], Vec<usize>) {
    let (mut slots, mut props) = ([false; 3], vec![]);
    if let Some(Value::Array(l)) = host_ev.field("noAnimFor") {
        for id in l.borrow().iter().map(|v| v.i() as u64) {
            match id & CHAR {
                0 => props.push(id as usize),
                _ => slots[(id & 0xFF) as usize % 3] = true,
            }
        }
    }
    (slots, props)
}

/// A value's fields with more of them.
trait With {
    fn with(self, fields: Vec<(&'static str, Value)>) -> Value;
}
impl With for Value {
    fn with(self, fields: Vec<(&'static str, Value)>) -> Value {
        for (k, v) in fields {
            self.set_field(k, v);
        }
        self
    }
}

