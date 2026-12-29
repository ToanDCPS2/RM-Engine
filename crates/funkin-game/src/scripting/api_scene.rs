//! Timed scenes for scripts (`song.new_cutscene`), a side's vocals
//! (`song.player_track`) and Nene's speaker (`sprite.speaker`).

use std::collections::HashSet;

use funkin_script::{Host, HostRef, Interp, Value};

use super::api_bind::{K_RM_OBJ, K_RM_SCENE, K_RM_VOICE};
use super::{arg, Ctx, CONTROL_KEYS};

/// Holding accept this long skips a scene.
const SKIP_HOLD: f64 = 1.0;

/// A scene: functions run at set times, then an ending.
pub(crate) struct Scene {
    /// Seconds since it began; `None` before its first frame.
    time: Option<f64>,
    length: f64,
    /// Not yet run, soonest first (same time: in the order given).
    events: Vec<(f64, Value)>,
    on_start: Value,
    on_end: Value,
    on_skip: Value,
    skippable: bool,
    held: f64,
    over: bool,
}

impl Scene {
    pub(super) fn new(skippable: bool) -> Self {
        Scene { time: None, length: 0.0, events: vec![], on_start: Value::Null, on_end: Value::Null, on_skip: Value::Null, skippable, held: 0.0, over: false }
    }

    fn at(&mut self, time: f64, f: Value) {
        let i = self.events.partition_point(|(t, _)| *t <= time);
        self.events.insert(i, (time, f));
    }

    /// Move on by `dt`: what to run now, in order.
    fn step(&mut self, dt: f64, accept: bool) -> Vec<Value> {
        let Some(now) = self.time else {
            self.time = Some(0.0);
            return vec![self.on_start.clone()];
        };
        let now = now + dt;
        self.time = Some(now);
        let due = self.events.partition_point(|(t, _)| *t <= now);
        let mut run: Vec<Value> = self.events.drain(..due).map(|(_, f)| f).collect();
        if self.skippable && now > 0.1 {
            self.held = if accept { self.held + dt } else { (self.held - dt * 3.0).max(0.0) };
        }
        let skipped = self.held >= SKIP_HOLD;
        if skipped || self.length <= now {
            self.over = true;
            run.push(if skipped { self.on_skip.clone() } else { self.on_end.clone() });
        }
        run
    }
}

/// Run the scenes for one frame.
pub(super) fn run(interp: &mut Interp, ctx: &mut Ctx, failed: &mut HashSet<String>, dt: f64) {
    if ctx.state.rm_scenes.iter().all(|s| s.over) {
        return;
    }
    let accept = CONTROL_KEYS.with(|b| b.borrow().iter().find(|(n, _)| *n == "ACCEPT").is_some_and(|(_, keys)| keys.iter().any(|k| ctx.state.keys_down.contains(k))));
    for i in 0..ctx.state.rm_scenes.len() {
        if ctx.state.rm_scenes[i].over {
            continue;
        }
        for f in ctx.state.rm_scenes[i].step(dt, accept) {
            if f.is_null() {
                continue;
            }
            if let Err(e) = interp.call(ctx, &f, vec![]) {
                if failed.insert(format!("cutscene:{e}")) {
                    log::warn!("cutscene: {e}");
                }
            }
        }
    }
}

impl Ctx<'_> {
    pub(super) fn scene_get(&mut self, obj: HostRef, field: &str) -> Option<Value> {
        if obj.kind == K_RM_VOICE {
            return Some(match field {
                "muted" => Value::Bool(self.state.voices_off.is_some_and(|v| v[obj.id as usize & 1])),
                // The vocals always keep to the song.
                "time" => Value::Float(self.state.song_pos / 1000.0),
                "length" => Value::Float(self.state.song_length.unwrap_or(0.0) / 1000.0),
                _ => return None,
            });
        }
        let s = self.state.rm_scenes.get(obj.id as usize)?;
        Some(match field {
            "time" => Value::Float(s.time.unwrap_or(0.0)),
            "length" => Value::Float(s.length),
            "on_start" => s.on_start.clone(),
            "on_end" => s.on_end.clone(),
            "on_skip" => s.on_skip.clone(),
            _ => return None,
        })
    }

    pub(super) fn scene_set(&mut self, obj: HostRef, field: &str, v: Value) -> bool {
        if obj.kind == K_RM_VOICE {
            if field == "muted" && obj.id == 2 {
                self.state.voices_off = Some([v.truthy(); 2]);
            } else if field == "muted" {
                self.state.voices_off.get_or_insert_default()[obj.id as usize & 1] = v.truthy();
            }
            return field == "muted";
        }
        debug_assert_eq!(obj.kind, K_RM_SCENE);
        let Some(s) = self.state.rm_scenes.get_mut(obj.id as usize) else { return false };
        match field {
            "length" => s.length = v.f(),
            "on_start" => s.on_start = v,
            "on_end" => s.on_end = v,
            "on_skip" => s.on_skip = v,
            _ => return false,
        }
        true
    }

    pub(super) fn scene_call(&mut self, obj: HostRef, method: &str, a: &[Value]) -> Option<Value> {
        if obj.kind == K_RM_VOICE {
            // The vocals always keep to the song, so playing them is hearing them.
            match method {
                "play" | "resume" => self.scene_set(obj, "muted", Value::Bool(false)),
                "pause" | "stop" => self.scene_set(obj, "muted", Value::Bool(true)),
                _ => return None,
            };
            return Some(Value::Null);
        }
        let s = self.state.rm_scenes.get_mut(obj.id as usize)?;
        match method {
            "at" => s.at(arg(a, 0).f(), arg(a, 1)),
            "stop" => s.over = true,
            _ => return None,
        }
        Some(Value::Null)
    }

    /// Nene's speaker from the game's own art: a group, whose eyes `look` moves.
    pub(super) fn speaker(&mut self, interp: &mut Interp, x: f64, y: f64) -> Result<Value, String> {
        let g = self.construct(interp, "FlxTypedSpriteGroup", vec![Value::Float(x), Value::Float(y)])?;
        let back = self.make_sprite(interp, 90.0, 20.0, "image", "characters/abot/stereoBG");
        interp.call_method(self, &g, "add", vec![back])?;
        // The visualizer, over the screen's back.
        let vis = self.construct(interp, "ABotVis", vec![Value::Null, Value::Bool(false)])?;
        let bars = match interp.get(self, &vis, "members")? {
            Value::Array(l) => l.borrow().clone(),
            _ => vec![],
        };
        for b in bars {
            for (f, d) in [("x", 140.0), ("y", 74.0)] {
                let at = interp.get(self, &b, f)?.f();
                interp.set(self, &b, f, Value::Float(at + d))?;
            }
            interp.set(self, &b, "visible", Value::Bool(true))?;
            if let Some(a) = Self::sprite_id(&b).and_then(|id| self.actor(id)) {
                a.frame_override = Some(5);
            }
            interp.call_method(self, &g, "add", vec![b])?;
        }
        let white = self.make_sprite(interp, -30.0, 215.0, "image", "");
        interp.call_method(self, &white, "makeSolidColor", vec![Value::Int(160), Value::Int(60), Value::Int(0xFFFF_FFFF)])?;
        interp.call_method(self, &g, "add", vec![white])?;
        let eyes = self.make_sprite(interp, -10.0, 230.0, "image", "");
        interp.call_method(self, &eyes, "loadTextureAtlas", vec![Value::str("characters/abot/systemEyes")])?;
        interp.set(self, &eyes, "psychAtlas", Value::Bool(true))?;
        let anim = interp.get(self, &eyes, "anim")?;
        for (name, from) in [("lookleft", 0), ("lookright", 18)] {
            let frames = Value::array((from..from + 18).map(Value::Int).collect());
            interp.call_method(self, &anim, "addBySymbolIndices", vec![Value::str(name), Value::str("a bot eyes lookin"), frames, Value::Int(24), Value::Bool(false)])?;
        }
        interp.call_method(self, &anim, "play", vec![Value::str("lookright"), Value::Bool(true), Value::Bool(false), Value::Int(17)])?;
        interp.call_method(self, &g, "add", vec![eyes.clone()])?;
        let body = self.make_sprite(interp, -65.0, -10.0, "image", "");
        interp.call_method(self, &body, "loadTextureAtlas", vec![Value::str("characters/abot/abotSystem")])?;
        interp.set(self, &body, "psychAtlas", Value::Bool(true))?;
        let anim = interp.get(self, &body, "anim")?;
        interp.call_method(self, &anim, "addBySymbol", vec![Value::str("anim"), Value::str("Abot System"), Value::Int(24), Value::Bool(false)])?;
        interp.call_method(self, &anim, "play", vec![Value::str("anim"), Value::Bool(true), Value::Bool(false), Value::Int(15)])?;
        let id = Self::sprite_id(&body);
        interp.call_method(self, &g, "add", vec![body])?;
        if let Value::Host(HostRef { kind: super::K_GROUP, id: group }) = vis {
            if let Some(v) = self.state.vis.iter_mut().find(|v| v.group == group as usize) {
                v.speaker = id;
            }
        }
        let r = self.rm_wrap(g);
        if let Value::Host(HostRef { kind: K_RM_OBJ, id }) = r {
            self.state.rm_eyes.insert(id, (eyes, true));
        }
        Ok(r)
    }

    /// `speaker.look("left")`: its eyes turn, if they aren't there already.
    pub(super) fn speaker_look(&mut self, interp: &mut Interp, id: u64, side: &str) -> Result<bool, String> {
        let right = side == "right";
        let Some((eyes, at)) = self.state.rm_eyes.get_mut(&id) else { return Ok(false) };
        if *at != right {
            *at = right;
            let eyes = eyes.clone();
            let anim = interp.get(self, &eyes, "anim")?;
            interp.call_method(self, &anim, "play", vec![Value::str(if right { "lookright" } else { "lookleft" }), Value::Bool(true)])?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: Vec<Value>) -> String {
        v.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")
    }

    #[test]
    fn a_scene_runs_in_time_order_and_ends() {
        let mut s = Scene::new(true);
        s.length = 1.0;
        s.on_start = Value::str("start");
        s.on_end = Value::str("end");
        s.at(0.5, Value::str("b"));
        s.at(0.2, Value::str("a"));
        s.at(0.5, Value::str("c"));
        assert_eq!(names(s.step(0.3, false)), "start");
        assert_eq!(names(s.step(0.3, false)), "a");
        assert_eq!(names(s.step(0.3, false)), "b,c");
        assert_eq!(names(s.step(0.5, false)), "end");
        assert!(s.over);
    }

    #[test]
    fn holding_accept_skips_a_scene() {
        let mut s = Scene::new(true);
        s.length = 60.0;
        s.on_skip = Value::str("skip");
        s.step(0.0, true);
        assert_eq!(names(s.step(0.5, true)), "");
        assert_eq!(names(s.step(0.6, true)), "skip");
        let mut s = Scene::new(false);
        s.length = 60.0;
        s.step(0.0, true);
        assert_eq!(names(s.step(5.0, true)), "");
    }
}
