//! The rest of the Mixtape API in the engine: names `api_bind` doesn't answer
//! itself. Engine objects without a Mixtape API kind of their own (the HUD's
//! parts, sounds, video sprites) become `K_RM_OBJ` objects whose fields keep
//! the Mixtape API's names (`scale_x`, `parallax_y`, `flip`, `time` in
//! seconds). Names of a whole feature (options, files,
//! videos, pop-up screens) are in `api_native`.

use funkin_script::{Host, HostRef, Interp, Value};

use super::api_bind::{K_RM_ACTOR, K_RM_CAM, K_RM_OBJ, K_RM_SPRITE, K_RM_TEXT};
use super::api_bind::K_RM_LINE;
use super::{arg, Ctx, CHAR, K_CAMERA, K_NOTE, K_SPRITE, K_STEXT};

/// The Mixtape API fields served through the engine's own (by `point_field`
/// or passed through by `engine_field`), named here for the manifest check.
#[allow(dead_code)]
const GENERIC_FIELDS: &[&str] = &[
    "scale_x", "scale_y", "parallax_x", "parallax_y", "offset_x", "offset_y", "origin_x", "origin_y", "velocity_x", "velocity_y", "acceleration_x", "acceleration_y", "scroll_x", "scroll_y", "blend", "frame", "red_offset", "green_offset", "blue_offset", "alpha_offset",
];

/// `<part>_x` / `<part>_y`: (the engine's point field, axis).
pub(super) fn point_field(field: &str) -> Option<(&'static str, &'static str)> {
    let (base, axis) = field.rsplit_once('_')?;
    let axis = match axis {
        "x" => "x",
        "y" => "y",
        _ => return None,
    };
    Some((
        match base {
            "scale" => "scale",
            "parallax" => "scrollFactor",
            "offset" => "offset",
            "origin" => "origin",
            "velocity" => "velocity",
            "acceleration" => "acceleration",
            "scroll" => "scroll",
            _ => return None,
        },
        axis,
    ))
}

/// A note's Mixtape API field → the engine note's.
fn note_field(f: &str) -> Option<&'static str> {
    Some(match f {
        "no_anim" => "noAnimation",
        "no_miss_anim" => "noMissAnimation",
        "ignore" => "ignoreNote",
        "hurts" => "hitCausesMiss",
        "miss_health" => "missHealth",
        "hit_health" => "hitHealth",
        "low_priority" => "lowPriority",
        "spectator" => "gfNote",
        "anim_suffix" => "animSuffix",
        "blocked" => "blockHit",
        "flies_out" => "fliesOut",
        "no_splash" => "noSplash",
        _ => return None,
    })
}

/// A Mixtape API field's name on the engine's objects.
fn engine_field(field: &str) -> &str {
    match field {
        "flip" => "flipX",
        "flip_y" => "flipY",
        "smooth" => "antialiasing",
        "order" | "depth" => "zIndex",
        "hold_anim" => "specialAnim",
        "pose_time" => "heyTimer",
        "no_dance" => "skipDance",
        "danced" => "hasDanced",
        "spin" => "angularVelocity",
        "dance_every" => "danceEvery",
        "sing_time" => "singDuration",
        "health_color" => "healthColor",
        "hold_time" => "holdTimer",
        "idle_suffix" => "idleSuffix",
        "camera" => "cameras",
        "red_offset" => "redOffset",
        "green_offset" => "greenOffset",
        "blue_offset" => "blueOffset",
        "alpha_offset" => "alphaOffset",
        f => f,
    }
}

impl Ctx<'_> {
    /// A Mixtape API object for an engine value.
    pub(super) fn rm_wrap(&mut self, v: Value) -> Value {
        match &v {
            Value::Host(h) if h.kind == K_SPRITE && h.id & CHAR != 0 => Value::Host(HostRef { kind: K_RM_ACTOR, id: h.id & !CHAR }),
            Value::Host(h) if h.kind == K_SPRITE => Value::Host(HostRef { kind: K_RM_SPRITE, id: h.id }),
            Value::Host(h) if h.kind == K_STEXT => Value::Host(HostRef { kind: K_RM_TEXT, id: h.id }),
            Value::Host(h) if h.kind == K_CAMERA && h.id < 3 => Value::Host(HostRef { kind: K_RM_CAM, id: h.id }),
            Value::Host(h) if !super::api_bind::is_rm(h.kind) => {
                let i = match self.state.rm_objs.iter().position(|o| matches!(o, Value::Host(x) if x == h)) {
                    Some(i) => i,
                    None => {
                        self.state.rm_objs.push(v.clone());
                        self.state.rm_objs.len() - 1
                    }
                };
                Value::Host(HostRef { kind: K_RM_OBJ, id: i as u64 })
            }
            _ => v,
        }
    }

    /// `ns.field` that isn't one of `api_bind`'s simple ones.
    pub(super) fn rm_more_ns_get(&mut self, ns: &str, field: &str) -> Option<Value> {
        let v = self.rm_native_get(ns, field)?;
        Some(self.rm_wrap(v))
    }

    pub(super) fn rm_more_ns_set(&mut self, interp: &mut Interp, ns: &str, field: &str, v: Value) -> bool {
        let v = self.rm_target_more(interp, &v);
        self.rm_native_set(ns, field, &v)
    }

    /// The engine value behind a Mixtape API object .
    pub(super) fn rm_target_more(&mut self, interp: &mut Interp, v: &Value) -> Value {
        match v {
            Value::Host(h) if h.kind == K_RM_OBJ => self.state.rm_objs.get(h.id as usize).cloned().unwrap_or(Value::Null),
            Value::Host(h) if super::api_bind::is_rm(h.kind) => self.rm_target_pub(interp, v),
            Value::Object(m) => {
                // A map of options: its values too (`#{ camera: cam.hud }`).
                let pairs: Vec<(String, Value)> = m.borrow().iter().map(|(k, x)| (k.to_string(), x.clone())).collect();
                let mut out: Vec<(&'static str, Value)> = vec![];
                for (k, x) in pairs {
                    let k: &'static str = Box::leak(k.into_boxed_str());
                    let t = self.rm_target_more(interp, &x);
                    out.push((k, t));
                }
                Value::object(out)
            }
            v => v.clone(),
        }
    }

    /// `ns.method(...)` the engine serves here or in `api_native`.
    pub(super) fn rm_more_ns_call(&mut self, interp: &mut Interp, ns: &str, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        match (ns, method) {
            ("scripts", "call" | "call_with" | "call_others") => {
                let name = arg(a, 0).to_string();
                let args: Vec<Value> = if method == "call" {
                    a.iter().skip(1).cloned().collect()
                } else {
                    match arg(a, 1) {
                        Value::Array(l) => l.borrow().clone(),
                        Value::Null => vec![],
                        v => vec![v],
                    }
                };
                let out = if method == "call_others" { interp.call_in_others(self, &name, args) } else { interp.call_in_modules(self, &name, args) };
                // Psych's answer: the last script's, like `callOnLuas`.
                return Ok(Some(out.into_iter().rev().find(|v| !v.is_null()).unwrap_or(Value::Null)));
            }
            ("scripts", "load") => {
                let name = arg(a, 0).to_string();
                let Some(f) = super::api_bind::added_file(&name) else {
                    interp.warn_once(format!("scripts.load: no script \"{name}\" in the mod"));
                    return Ok(Some(Value::Bool(false)));
                };
                // Already running (several scripts can ask for the same one).
                if !self.state.rm_added.insert(f.clone()) {
                    return Ok(Some(Value::Bool(true)));
                }
                let src = std::fs::read_to_string(&f).map_err(|e| e.to_string())?;
                let m = std::rc::Rc::new(interp.load_module(self, &src, &f.display().to_string())?);
                let ev = Value::object(vec![]);
                // While the song loads, `ready` comes to all the scripts together.
                let events: &[&str] = if self.state.rm_ready { &["load", "ready"] } else { &["load"] };
                for &event in events {
                    interp.run_handlers(self, &m, "on", event, &ev)?;
                }
                self.state.rm_loaded.push(m);
                return Ok(Some(Value::Bool(true)));
            }
            ("scripts", "running" | "stop" | "call_in" | "get_in" | "set_in") => {
                let path = arg(a, 0).to_string().replace('\\', "/").to_lowercase();
                let path = path.trim_end_matches(".tape").trim_end_matches(".lua").trim_start_matches("scripts/");
                let at = path.replace("custom_events/", "events/").replace("custom_notetypes/", "notes/");
                let at = at.strip_prefix("data/").map(|p| format!("songs/{p}")).unwrap_or(at);
                let (dir, stem) = at.rsplit_once('/').unwrap_or(("", &at));
                // `events/X` is `events/X/X.tape`; the others are at their own path.
                let ends = [format!("/{at}.tape"), format!("/{dir}/{stem}/{stem}.tape")];
                let is = |f: &str| {
                    let f = format!("/{}", f.replace('\\', "/")).to_lowercase();
                    ends.iter().any(|e| f.ends_with(e.as_str()))
                };
                if method == "call_in" {
                    let args = match arg(a, 2) {
                        Value::Array(l) => l.borrow().clone(),
                        Value::Null => vec![],
                        v => vec![v],
                    };
                    return Ok(Some(interp.call_in_file(self, is, &arg(a, 1).to_string(), args).unwrap_or(Value::Null)));
                }
                if method == "get_in" {
                    return Ok(Some(interp.var_in_file(is, &arg(a, 1).to_string(), self).unwrap_or(Value::Null)));
                }
                if method == "set_in" {
                    return Ok(Some(Value::Bool(interp.set_var_in_file(self, is, &arg(a, 1).to_string(), arg(a, 2)))));
                }
                if method == "running" {
                    return Ok(Some(Value::Bool(interp.module_files().iter().any(|f| is(f)))));
                }
                self.state.rm_added.retain(|f| !is(&f.display().to_string()));
                return Ok(Some(Value::Bool(interp.stop_modules(is) > 0)));
            }
            ("strum", "notes") => {
                // The notes on screen: the player's line, then the opponent's.
                let mut out = vec![];
                for side in 0..2 {
                    let line = self.rm_line_pub(interp, side);
                    let g = interp.get(self, &line, "notes")?;
                    if let Value::Array(l) = interp.get(self, &g, "members")? {
                        let l = l.borrow().clone();
                        for n in l {
                            out.push(self.rm_wrap(n));
                        }
                    }
                }
                return Ok(Some(Value::array(out)));
            }
            // The notes still to come, by time: all of them, or one by its place.
            ("strum", "coming") => {
                let r = |&(id, hold): &(u64, bool)| Value::Host(HostRef { kind: if hold { super::K_HOLD } else { K_NOTE }, id });
                if a.is_empty() {
                    let all: Vec<Value> = self.state.coming.iter().map(r).collect();
                    let all = all.into_iter().map(|n| self.rm_wrap(n)).collect();
                    return Ok(Some(Value::array(all)));
                }
                let i = arg(a, 0);
                let one = if i.is_null() || i.f() < 0.0 { None } else { self.state.coming.get(i.f() as usize).map(r) };
                return Ok(Some(one.map_or(Value::Null, |n| self.rm_wrap(n))));
            }
            ("strum", "remove") => {
                if let Value::Host(h) = self.rm_target_more(interp, &arg(a, 0)) {
                    if h.kind == K_NOTE || h.kind == super::K_HOLD {
                        let gone = (h.id, h.kind == super::K_HOLD);
                        self.state.coming.retain(|n| *n != gone);
                        self.state.gone_notes.push(gone);
                    }
                }
                return Ok(Some(Value::Null));
            }
            ("sprite", "group") => {
                let g = self.construct(interp, "FlxTypedSpriteGroup", vec![Value::Float(0.0), Value::Float(0.0)])?;
                return Ok(Some(self.rm_wrap(g)));
            }
            ("sprite", "trail") => {
                // Fading copies of a sprite or character, left behind it.
                let of = self.rm_target_more(interp, &arg(a, 0));
                let o = arg(a, 1);
                let n = |k: &str, d: f64| Value::Float(o.field(k).filter(|v| !v.is_null()).map_or(d, |v| v.f()));
                let t = self.construct(interp, "FunkTrail", vec![of, Value::Null, n("length", 10.0), n("delay", 0.05), n("alpha", 0.4), n("fade", 0.05)])?;
                let t = self.rm_wrap(t);
                if let Some(c) = o.field("color").filter(|c| !c.is_null()) {
                    interp.set(self, &t, "color", Value::Int(super::api_bind::color_of(&c)))?;
                }
                return Ok(Some(t));
            }
            // A health icon as a sprite: frame 0 is its usual face, 1 its losing one.
            ("sprite", "icon") => {
                let o = arg(a, 1);
                let id = arg(a, 0).to_string();
                // (A character's own is in its folder.)
                let own = format!("/characters/{id}/icon");
                let pic = [format!("icons/{id}"), format!("icons/icon-{id}"), own.clone(), "icons/icon-face".to_owned()].into_iter().find_map(|p| {
                    let file = if p == own { self.assets.icon_path(&id) } else { self.assets.image_path(&p) };
                    let size = image::ImageReader::new(std::io::Cursor::new(funkin_core::vfs::read(&file).ok()?))
                        .with_guessed_format()
                        .ok()?
                        .into_dimensions()
                        .ok()?;
                    Some((p, size))
                });
                let s = self.make_sprite(interp, super::api_bind::opt(&o, "x").f(), super::api_bind::opt(&o, "y").f(), "image", "");
                if let Some((p, (w, h))) = pic.clone() {
                    // A strip of faces about as wide as they're tall.
                    let n = crate::health_icon::faces(w as f32, h as f32) as i64;
                    interp.call_method(self, &s, "loadGraphic", vec![Value::from(p), Value::Bool(true), Value::Int(w as i64 / n), Value::Int(h as i64)])?;
                    if let Some(act) = Self::sprite_id(&s).and_then(|i| self.actor(i)) {
                        act.add_sparrow_anim("icon", "", &(0..n as i32).collect::<Vec<_>>(), 0.0, false, super::api_bind::opt(&o, "flip").truthy());
                        act.play("icon", true, false);
                    }
                }
                if let Some(sid) = Self::sprite_id(&s) {
                    let off = pic.map_or([0.0; 2], |(_, (w, h))| {
                        let n = crate::health_icon::faces(w as f32, h as f32);
                        [((w as f32 / n).floor() - 150.0) / n, (h as f32 - 150.0) / n]
                    });
                    self.state.icon_ids.insert(sid, (id, off));
                    if self.world.as_deref().is_some_and(|w| w.psych) {
                        if let Some(act) = self.actor(sid) {
                            act.offset = Some(off);
                        }
                    }
                }
                return Ok(Some(self.rm_wrap(s)));
            }
            ("sprite", "speaker") => return self.speaker(interp, arg(a, 0).f(), arg(a, 1).f()).map(Some),
            ("song", "new_cutscene") => {
                let id = self.state.rm_scenes.len() as u64;
                self.state.rm_scenes.push(super::api_scene::Scene::new(!matches!(arg(a, 0).field("skip"), Some(Value::Bool(false)))));
                return Ok(Some(Value::Host(HostRef { kind: super::api_bind::K_RM_SCENE, id })));
            }
            ("sprite", "tiled") => {
                let path = arg(a, 0).to_string();
                let o = arg(a, 1);
                let f = |k: &str| o.field(k).unwrap_or(Value::Null);
                let kind = self.picture_kind(&path);
                let s = self.make_sprite(interp, f("x").f(), f("y").f(), kind, if arg(a, 0).is_null() { "" } else { &path });
                // `axes: "x"`, `"y"` or `"xy"`; `x: false` / `y: false` say the same.
                let axes = f("axes");
                let on = |k: &str| if axes.is_null() { !matches!(f(k), Value::Bool(false)) } else { axes.to_string().contains(k) };
                let (x_on, y_on) = (on("x"), on("y"));
                if let Some(id) = Self::sprite_id(&s) {
                    if let Some(act) = self.actor(id) {
                        act.backdrop = [x_on, y_on];
                        if let Value::Array(g) = f("gap") {
                            act.backdrop_spacing = [0, 1].map(|i| g.borrow().get(i).map_or(0.0, |v| v.f() as f32));
                        }
                    }
                    for (k, axis) in [("speed_x", "x"), ("speed_y", "y")] {
                        if let Value::Int(_) | Value::Float(_) = f(k) {
                            if let Ok(Some(vel)) = self.get(interp, HostRef { kind: K_SPRITE, id }, "velocity") {
                                let _ = interp.set(self, &vel, axis, f(k));
                            }
                        }
                    }
                }
                return Ok(Some(self.rm_wrap(s)));
            }
            _ => {}
        }
        let args: Vec<Value> = a.iter().map(|x| self.rm_target_more(interp, x)).collect();
        let Some(v) = self.rm_native_call(interp, ns, method, &args)? else { return Ok(None) };
        Ok(Some(self.rm_wrap(v)))
    }

    /// A field of an engine object, by its Mixtape API name.
    pub(super) fn rm_engine_get(&mut self, interp: &mut Interp, engine: &Value, field: &str) -> Result<Option<Value>, String> {
        if let (Value::Host(HostRef { kind: K_CAMERA, id }), "shaders") = (engine, field) {
            return self.base_get(interp, HostRef { kind: K_RM_CAM, id: *id }, field);
        }
        if let Value::Host(h) = engine {
            if h.kind == super::K_SHADER {
                return self.shader_field_get(interp, h.id, field).map(Some);
            }
            if h.kind == super::K_GROUP {
                if let Some(v) = self.group_get(interp, h.id, field)? {
                    return Ok(Some(v));
                }
            }
            if h.kind == K_SPRITE {
                match field {
                    "icon" => {
                        if let Some(i) = self.state.icon_ids.get(&h.id) {
                            return Ok(Some(Value::str(&i.0)));
                        }
                    }
                    "clip" => return Ok(Some(self.actor(h.id).and_then(|a| a.clip).map_or(Value::Null, |r| Value::array(r.iter().map(|v| Value::Float(*v as f64)).collect())))),
                    _ => {}
                }
            }
            if let Some(v) = self.menu_obj_get(interp, *h, field)? {
                return Ok(Some(v));
            }
            if Self::is_sound(*h) && field == "length" {
                return Ok(Some(Value::Float(interp.get(self, engine, "length")?.f() / 1000.0)));
            }
        }
        // A note: its chart fields by the Mixtape API's names; its sprite is itself.
        if let Value::Host(h) = engine {
            if h.kind == K_NOTE || h.kind == super::K_HOLD {
                let made = (h.id & 0xFFFF_FFFF).checked_sub(super::MADE_NOTE).and_then(|k| self.state.made_notes.get(k as usize));
                if let Some(m) = made {
                    return Ok(Some(match field {
                        "lane" => Value::Int(m.lane as i64),
                        "kind" => m.kind.as_deref().map_or(Value::Null, Value::str),
                        "player" => Value::Bool(m.player),
                        "time_ms" => Value::Float(m.time_ms),
                        "time" => Value::Float(m.time_ms / 1000.0),
                        "length" => Value::Float(m.length_ms / 1000.0),
                        "length_ms" => Value::Float(m.length_ms),
                        "hold" => Value::Bool(m.length_ms > 0.0),
                        "is_trail" => Value::Bool(h.kind == super::K_HOLD),
                        "hit" | "missed" | "can_hit" => Value::Bool(false),
                        "trail" => self.rm_wrap(Value::Host(HostRef { kind: super::K_HOLD, id: h.id })),
                        f => {
                            let f = note_field(f).unwrap_or(f);
                            m.flags.iter().rev().find(|(k, _)| k == f).map_or(Value::Null, |(_, v)| v.clone())
                        }
                    }));
                }
                // As a script just set it (the song moves the note after).
                if matches!(field, "player" | "kind") {
                    if let Some(v) = self.state.note_flag_vals.get(&(h.id, field.to_owned())) {
                        return Ok(Some(v.clone()));
                    }
                }
                let side = h.id >> 32;
                let v = match field {
                    "lane" => interp.get(self, engine, "direction")?,
                    "kind" => {
                        let d = interp.get(self, engine, "noteData")?;
                        match interp.get(self, &d, "kind")? {
                            Value::Str(s) if s.is_empty() => Value::Null,
                            k => k,
                        }
                    }
                    "player" => Value::Bool(side == 0),
                    "hold" => interp.get(self, engine, "isHoldNote")?,
                    // The trail behind a hold, as something to place and resize.
                    "trail" => return Ok(Some(self.rm_wrap(Value::Host(HostRef { kind: super::K_HOLD, id: h.id })))),
                    // Psych's names for what a note shows.
                    "anim" => {
                        let lane = interp.get(self, engine, "direction")?.i().max(0) as usize;
                        Value::from(format!("{}{}", ["purple", "blue", "green", "red"][lane % 4], if h.kind == super::K_HOLD { "hold" } else { "Scroll" }))
                    }
                    "is_trail" => Value::Bool(h.kind == super::K_HOLD),
                    "offset_x" | "offset_y" if h.kind == K_NOTE => interp.get(self, engine, field)?,
                    // The one before it on its strumline; a trail's pieces are all one trail.
                    "prev" => {
                        return Ok(Some(match (h.kind == super::K_HOLD, h.id & 0xFFFF_FFFF) {
                            (true, _) => self.rm_wrap(engine.clone()),
                            (_, 0) => Value::Null,
                            _ => self.rm_wrap(Value::Host(HostRef { kind: K_NOTE, id: h.id - 1 })),
                        }));
                    }
                    "time_ms" => interp.get(self, engine, "strumTime")?,
                    "time" => Value::Float(interp.get(self, engine, "strumTime")?.f() / 1000.0),
                    "length" => Value::Float(interp.get(self, engine, "length")?.f() / 1000.0),
                    "length_ms" => interp.get(self, engine, "length")?,
                    "speed" => Value::Float(self.state.strum[side as usize & 1].note_speed.get(&((h.id & 0xFFFF_FFFF) as usize)).copied().unwrap_or(1.0) as f64),
                    "hue" | "saturation" | "brightness" => {
                        let i = match field { "hue" => 0, "saturation" => 1, _ => 2 };
                        Value::Float(self.state.strum[side as usize & 1].note_shift.get(&((h.id & 0xFFFF_FFFF) as usize)).map_or(0.0, |s| s[i]) as f64)
                    }
                    f if note_field(f).is_some() => interp.get(self, engine, note_field(f).unwrap_or(f))?,
                    "hit" => interp.get(self, engine, "hasBeenHit")?,
                    "rating" => return Ok(Some(self.state.note_ratings.get(&h.id).cloned().unwrap_or(Value::Null))),
                    "missed" => interp.get(self, engine, "hasMissed")?,
                    // The player's, close enough to press now; a trail, all along.
                    "can_hit" => {
                        let mut on = side == 0;
                        for f in ["hasBeenHit", "hasMissed"] {
                            on &= h.kind == super::K_HOLD || !interp.get(self, engine, f)?.truthy();
                        }
                        let at = interp.get(self, engine, "strumTime")?.f();
                        let end = if h.kind == super::K_HOLD { at + interp.get(self, engine, "length")?.f() } else { at };
                        let (now, w) = (self.state.song_pos, funkin_core::constants::HIT_WINDOW_MS);
                        Value::Bool(on && now > at - w && now < end + w)
                    }
                    "strumline" => Value::Host(HostRef { kind: K_RM_LINE, id: side }),
                    "actor" => {
                        let gf = interp.get(self, engine, "gfNote")?.truthy();
                        Value::Host(HostRef { kind: K_RM_ACTOR, id: if gf { 2 } else { side } })
                    }
                    "sprite" => return Ok(Some(self.rm_wrap(engine.clone()))),
                    _ => Value::Str("".into()),
                };
                if !matches!(&v, Value::Str(s) if s.is_empty() && field != "kind" && note_field(field).is_none()) {
                    return Ok(Some(v));
                }
            }
        }
        if let (Value::Host(h), "is_trail" | "lane" | "player" | "spectator" | "anim_suffix" | "offset_x" | "offset_y") = (engine, field) {
            if h.kind == super::K_HOLD {
                return Ok(Some(match field {
                    "is_trail" => Value::Bool(true),
                    "lane" => interp.get(self, engine, "direction")?,
                    "player" => Value::Bool(h.id >> 32 == 0),
                    "spectator" => interp.get(self, engine, "gfNote")?,
                    "anim_suffix" => interp.get(self, engine, "animSuffix")?,
                    f => interp.get(self, engine, f)?,
                }));
            }
        }
        if let Some((p, axis)) = point_field(field) {
            let pt = interp.get(self, engine, p)?;
            return Ok(Some(interp.get(self, &pt, axis)?));
        }
        let v = match field {
            "anim" => {
                let anim = interp.get(self, engine, "animation")?;
                let cur = interp.get(self, &anim, "curAnim")?;
                if cur.is_null() {
                    Value::str("")
                } else {
                    interp.get(self, &cur, "name")?
                }
            }
            "anim_done" => {
                let anim = interp.get(self, engine, "animation")?;
                interp.get(self, &anim, "finished")?
            }
            // The frame showing now: `uv` (its box on the sheet, 0 to 1) and `angle`.
            "frame_info" => return Ok(Some(interp.get(self, engine, "frame")?)),
            // Seconds (the engine's sounds count milliseconds).
            "time" => Value::Float(interp.get(self, engine, "time")?.f() / 1000.0),
            "camera" => {
                let cams = interp.get(self, engine, "cameras")?;
                match &cams {
                    Value::Array(l) => l.borrow().first().cloned().unwrap_or(Value::Null),
                    _ => cams,
                }
            }
            f => interp.get(self, engine, engine_field(f))?,
        };
        Ok(Some(self.rm_wrap(v)))
    }

    pub(super) fn rm_engine_set(&mut self, interp: &mut Interp, engine: &Value, field: &str, v: Value) -> Result<bool, String> {
        let v = self.rm_target_more(interp, &v);
        if let (Value::Host(HostRef { kind: K_CAMERA, id }), "shaders") = (engine, field) {
            return self.base_set(interp, HostRef { kind: K_RM_CAM, id: *id }, field, &v);
        }
        if let Value::Host(h) = engine {
            if self.menu_obj_set(interp, *h, field, &v)? {
                return Ok(true);
            }
            if h.kind == super::K_SHADER {
                self.shader_field_set(interp, h.id, field, v)?;
                return Ok(true);
            }
            if h.kind == K_NOTE || h.kind == super::K_HOLD {
                if let Some(m) = (h.id & 0xFFFF_FFFF).checked_sub(super::MADE_NOTE).and_then(|k| self.state.made_notes.get_mut(k as usize)) {
                    // (A trail goes with its note.)
                    if h.kind == K_NOTE {
                        match field {
                            "lane" => m.lane = v.i().max(0) as usize,
                            "kind" => m.kind = Some(v.to_string()).filter(|k| !v.is_null() && !k.is_empty()),
                            "player" => m.player = v.truthy(),
                            "time" => m.time_ms = v.f() * 1000.0,
                            "time_ms" => m.time_ms = v.f(),
                            "length" => m.length_ms = v.f().max(0.0) * 1000.0,
                            "length_ms" => m.length_ms = v.f().max(0.0),
                            f => m.flags.push((note_field(f).unwrap_or(f).to_owned(), v)),
                        }
                    }
                    return Ok(true);
                }
                if let Some(i) = ["hue", "saturation", "brightness"].iter().position(|f| *f == field) {
                    self.state.strum[(h.id >> 32) as usize & 1].note_shift.entry((h.id & 0xFFFF_FFFF) as usize).or_default()[i] = v.f() as f32;
                    return Ok(true);
                }
                if field == "speed" {
                    self.state.strum[(h.id >> 32) as usize & 1].note_speed.insert((h.id & 0xFFFF_FFFF) as usize, v.f() as f32);
                    return Ok(true);
                }
                if matches!(field, "player" | "kind") {
                    if h.kind == K_NOTE {
                        self.state.note_flag_sets.push((h.id, field.to_owned(), v.clone()));
                        self.state.note_flag_vals.insert((h.id, field.to_owned()), v);
                    }
                    return Ok(true);
                }
            }
            // Only this part of the picture: [x, y, width, height] in its own pixels.
            if h.kind == K_SPRITE && field == "clip" {
                let r = match &v {
                    Value::Array(l) if l.borrow().len() == 4 => Some([0, 1, 2, 3].map(|i| l.borrow()[i].f() as f32)),
                    _ => None,
                };
                if let Some(a) = self.actor(h.id) {
                    a.clip = r;
                }
                return Ok(true);
            }
            if matches!(field, "skin" | "lane" | "hit" | "offset_x" | "offset_y") && (h.kind == K_NOTE || h.kind == super::K_HOLD && matches!(field, "skin" | "lane" | "hit")) {
                interp.set(self, engine, field, v)?;
                return Ok(true);
            }
            // What a script that judges its own notes called this one.
            if field == "rating" && h.kind == K_NOTE {
                self.state.note_ratings.insert(h.id, v);
                return Ok(true);
            }
            if h.kind == K_NOTE {
                let f = if field == "time_ms" { Some("strumTime") } else { note_field(field) };
                if let Some(f) = f {
                    interp.set(self, engine, f, v)?;
                    return Ok(true);
                }
            }
        }
        if let (Value::Host(h), "spectator" | "anim_suffix" | "offset_x" | "offset_y") = (engine, field) {
            if h.kind == super::K_HOLD {
                interp.set(self, engine, note_field(field).unwrap_or(field), v)?;
                return Ok(true);
            }
        }
        if let Some((p, axis)) = point_field(field) {
            let pt = interp.get(self, engine, p)?;
            interp.set(self, &pt, axis, v)?;
            return Ok(true);
        }
        match field {
            "time" => interp.set(self, engine, "time", Value::Float(v.f() * 1000.0))?,
            "camera" => interp.set(self, engine, "cameras", Value::array(vec![v]))?,
            "scale" | "parallax" => {
                let (x, y) = match &v {
                    Value::Array(l) => {
                        let l = l.borrow();
                        (l.first().cloned().unwrap_or(Value::Float(1.0)), l.get(1).cloned().unwrap_or(Value::Float(1.0)))
                    }
                    n => (n.clone(), n.clone()),
                };
                let pt = interp.get(self, engine, if field == "scale" { "scale" } else { "scrollFactor" })?;
                interp.set(self, &pt, "x", x)?;
                interp.set(self, &pt, "y", y)?;
            }
            f => interp.set(self, engine, engine_field(f), v)?,
        }
        Ok(true)
    }

    /// What a picture is, by the files next to it: a sheet, an Adobe Animate
    /// atlas (a folder) or a plain image.
    pub(super) fn picture_kind(&self, path: &str) -> &'static str {
        use funkin_core::vfs::exists;
        let png = self.assets.image_path(path);
        if exists(&png.with_extension("xml")) {
            "sparrow"
        } else if funkin_core::vfs::read_to_string(&png.with_extension("txt")).is_ok_and(|t| !crate::gfx::atlas::parse_packer(&t).is_empty()) {
            // (Some mods keep a note about a picture beside it.)
            "packer"
        } else if exists(&png.with_extension("").join("Animation.json")) {
            "animateatlas"
        } else {
            "image"
        }
    }

    /// A method of an engine object, by its Mixtape API name.
    pub(super) fn rm_engine_call(&mut self, interp: &mut Interp, engine: &Value, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        if let Value::Host(h) = engine {
            if let Some(v) = self.menu_obj_call(interp, *h, method, a)? {
                return Ok(Some(v));
            }
            if h.kind == super::K_SHADER {
                if let Some(v) = self.shader_method(interp, h.id, method, a)? {
                    return Ok(Some(v));
                }
            }
            if (h.kind == K_NOTE || h.kind == super::K_HOLD) && matches!(method, "add_anim" | "play") {
                let (side, idx) = ((h.id >> 32) as usize & 1, (h.id & 0xFFFF_FFFF) as usize);
                let s = &mut self.state.strum[side];
                let art = if h.kind == K_NOTE { s.note_art.get_mut(&idx) } else { s.trail_art.get_mut(&idx) };
                let name = arg(a, 0).to_string();
                if let Some(art) = art {
                    if method == "play" {
                        art.2 = Some(name);
                    } else {
                        let fps = arg(a, 2).field("fps").filter(|v| !v.is_null()).map_or(24.0, |v| v.f() as f32);
                        art.1.retain(|(n, ..)| *n != name);
                        art.1.push((name, arg(a, 1).to_string(), fps));
                    }
                }
                return Ok(Some(Value::Null));
            }
            if h.kind == super::K_GROUP {
                // Members stay what the script put in (its own classes' too).
                if matches!(method, "add" | "insert" | "remove") && !a.is_empty() {
                    let own: Vec<Value> = a.iter().map(|x| if matches!(x, Value::Instance(_)) { x.clone() } else { self.rm_target_more(interp, x) }).collect();
                    interp.call_method(self, engine, method, own)?;
                    return Ok(Some(arg(a, 0)));
                }
                if let Some(v) = self.group_call(interp, h.id, method, a)? {
                    return Ok(Some(v));
                }
            }
            if Self::is_sound(*h) && method == "play" && matches!(arg(a, 0), Value::Object(_)) {
                return self.sound_play(interp, engine, &arg(a, 0)).map(Some);
            }
        }
        let a: Vec<Value> = a.iter().map(|x| self.rm_target_more(interp, x)).collect();
        // A camera from `cam.add` shakes and flashes as the others do.
        if let (Value::Host(h), "shake" | "flash" | "fade") = (engine, method) {
            if h.kind == K_CAMERA {
                return self.rm_cam_effect(interp, *h, method, &a);
            }
        }
        let num = |interp: &mut Interp, host: &mut Ctx, v: &Value, f: &str| interp.get(host, v, f).map(|x| x.f()).unwrap_or(0.0);
        let v = match method {
            "fill" => {
                let c = match a.get(2) {
                    Some(c) => Value::Int(super::api_bind::color_of(c)),
                    None => Value::Int(0xFFFF_FFFF),
                };
                interp.call_method(self, engine, "makeGraphic", vec![arg(&a, 0), arg(&a, 1), c])?
            }
            "look" => {
                let Some(id) = self.state.rm_objs.iter().position(|o| o.equals(engine)) else { return Ok(None) };
                if !self.speaker_look(interp, id as u64, &arg(&a, 0).to_string())? {
                    return Ok(None);
                }
                Value::Null
            }
            // Another sound file, for one made with `sound.load`.
            "load" if matches!(engine, Value::Host(h) if h.kind == super::K_SOUND) => {
                let path = self.sound_path(interp, arg(&a, 0))?;
                interp.call_method(self, engine, "loadEmbedded", vec![path, arg(&a, 1)])?
            }
            // An Adobe Animate atlas placed by its own origin, as Psych and flxanimate do.
            "set_atlas" => {
                interp.call_method(self, engine, "loadTextureAtlas", vec![arg(&a, 0)])?;
                interp.set(self, engine, "psychAtlas", Value::Bool(true))?;
                Value::Null
            }
            "center" => {
                let axis = match super::api_bind::opt(&arg(&a, 0), "axis").to_string().as_str() {
                    "x" => "X",
                    "y" => "Y",
                    _ => "XY",
                };
                interp.call_method(self, engine, "screenCenter", vec![Value::str(axis)])?
            }
            // Only where the other sprite's picture is solid.
            "mask_to" => {
                self.class_call(interp, "FlxSpriteUtil", "alphaMaskFlxSprite", vec![engine.clone(), arg(&a, 0), engine.clone()])?;
                Value::Null
            }
            "update_size" => interp.call_method(self, engine, "updateHitbox", vec![])?,
            "set_image" => {
                let (path, o) = (arg(&a, 0), arg(&a, 1));
                let w = super::api_bind::opt(&o, "frame_width");
                if !w.is_null() {
                    // A plain grid of same-sized frames.
                    interp.call_method(self, engine, "loadGraphic", vec![path, Value::Bool(true), w, super::api_bind::opt(&o, "frame_height")])?
                } else {
                    let load = match self.picture_kind(&path.to_string()) {
                        "sparrow" => "loadSparrow",
                        "animateatlas" => "loadTextureAtlas",
                        _ => "loadGraphic",
                    };
                    interp.call_method(self, engine, load, vec![path])?
                }
            }
            "midpoint" => {
                let (x, y, w, h) = match engine {
                    Value::Host(h) if h.kind == K_SPRITE && h.id & CHAR != 0 => {
                        let [x, y, w, h] = self.rm_box((h.id & !CHAR) as usize).unwrap_or([0.0; 4]);
                        (x, y, w, h)
                    }
                    _ => (num(interp, self, engine, "x"), num(interp, self, engine, "y"), num(interp, self, engine, "width"), num(interp, self, engine, "height")),
                };
                Value::array(vec![Value::Float(x + w / 2.0), Value::Float(y + h / 2.0)])
            }
            "overlaps" => {
                let o = arg(&a, 0);
                let r = |interp: &mut Interp, host: &mut Ctx, v: &Value| [num(interp, host, v, "x"), num(interp, host, v, "y"), num(interp, host, v, "width"), num(interp, host, v, "height")];
                let (p, q) = (r(interp, self, engine), r(interp, self, &o));
                Value::Bool(p[0] < q[0] + q[2] && q[0] < p[0] + p[2] && p[1] < q[1] + q[3] && q[1] < p[1] + p[3])
            }
            "touches" => interp.call_method(self, engine, "touches", vec![arg(&a, 0)])?,
            // place(n): number n of what's on the stage, from the back.
            "place" => {
                let n = arg(&a, 0).i().max(0);
                match (engine, self.world.as_deref_mut()) {
                    (Value::Host(h), Some(w)) if h.kind == K_SPRITE => w.place((h.id & !CHAR & 0xFFFF_FFFF) as usize, h.id & CHAR != 0, n as usize),
                    _ => interp.set(self, engine, "zIndex", Value::Int(n)).map(|_| ())?,
                }
                Value::Null
            }
            "above" | "below" => {
                let other = interp.get(self, &arg(&a, 0), "zIndex")?.i();
                interp.set(self, engine, "zIndex", Value::Int(if method == "above" { other + 1 } else { other - 1 }))?;
                // Next to a sprite that covers the HUD, it does too.
                let prop = |v: &Value| match v {
                    Value::Host(h) if h.kind == K_SPRITE && h.id & CHAR == 0 => Some(h.id as usize),
                    _ => None,
                };
                let next_to = match arg(&a, 0) {
                    Value::Host(h) => engine_of(h).as_ref().and_then(prop),
                    _ => None,
                };
                if let (Some(i), Some(j), Some(w)) = (prop(engine), next_to, self.world.as_deref_mut()) {
                    let over = w.is_over_hud(j);
                    w.set_over_hud(i, over);
                }
                Value::Null
            }
            // fade(from, to, time): from none is where it is now.
            "fade" => {
                let from = if arg(&a, 0).is_null() { interp.get(self, engine, "volume")? } else { arg(&a, 0) };
                interp.call_method(self, engine, "fadeIn", vec![arg(&a, 2), from, arg(&a, 1)])?
            }
            "stop_fade" => {
                let t = interp.get(self, engine, "fadeTween")?;
                if !t.is_null() {
                    interp.call_method(self, &t, "cancel", vec![])?;
                }
                Value::Null
            }
            m => interp.call_method(self, engine, m, a)?,
        };
        Ok(Some(self.rm_wrap(v)))
    }
}

/// The engine sprite or character behind an RM sprite or actor (for the
/// generic fields).
pub(super) fn engine_of(h: HostRef) -> Option<Value> {
    match h.kind {
        K_RM_SPRITE => Some(Value::Host(HostRef { kind: K_SPRITE, id: h.id })),
        K_RM_ACTOR => Some(Value::Host(HostRef { kind: K_SPRITE, id: CHAR | h.id })),
        K_RM_CAM => Some(Value::Host(HostRef { kind: K_CAMERA, id: h.id })),
        K_RM_TEXT => Some(Value::Host(HostRef { kind: K_STEXT, id: h.id })),
        _ => None,
    }
}
