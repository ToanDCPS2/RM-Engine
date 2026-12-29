//! The Mixtape API in the engine: the names `docs/mixtape-api-spec.md` defines
//! (`song`, `stats`, `cam`, `strum`, `tween`, `timer`, `sound`, `ease`, the
//! slots `player` / `opponent` / `spectator`, `beats()` / `steps()` /
//! `rgb()`), served to Mixtape scripts, and the plain RM scripts that use
//! them: files of `on`/`after` blocks that sit next to the data they belong
//! to (`songs/<song>/*.tape`, `stages/<stage>/*.tape`, `scripts/*.tape`).
//!
//! The manifest (`crates/mixtape-api`) lists every name; the test at the end
//! checks each `native` one is answered here.
//!
//! Engine work reuses the host's own (`world.camera`, the characters, the
//! strumlines, `FlxTween`, `FlxTimer`, `FunkinSound`), so RM scripts and
//! converted mods move the same things the same way.

use std::cell::Cell;
use std::rc::Rc;

use funkin_core::play::NoteDirection;
use funkin_script::{Host, HostRef, Interp, ModuleScript, Value};

use super::{arg, mod_saves, parse_color, Ctx, CHAR, K_CAMERA, K_PLAYSTATE, K_RECEPTOR, K_SPRITE, K_STEXT};

/// A namespace (`id` indexes [`NAMESPACES`]).
pub(super) const K_RM: u32 = 90;
/// A slot's character: 0 player, 1 opponent, 2 spectator (the world's bf/dad/gf).
pub(super) const K_RM_ACTOR: u32 = 91;
/// A camera: 0 world, 1 hud, 2 top.
pub(super) const K_RM_CAM: u32 = 92;
/// A strumline: 0 player, 1 opponent.
pub(super) const K_RM_LINE: u32 = 93;
/// A sprite a script made or a stage item (`id` is the host's sprite id).
pub(super) const K_RM_SPRITE: u32 = 94;
/// A script's text (`id` indexes the host's texts).
pub(super) const K_RM_TEXT: u32 = 95;
/// Any other engine object (`id` indexes the host's `rm_objs`): HUD parts,
/// sounds, video sprites. Fields keep the Mixtape API's names (`api_more`).
pub(super) const K_RM_OBJ: u32 = 96;
/// A timed scene a script runs (`song.new_cutscene`; `id` indexes the host's `rm_scenes`).
pub(super) const K_RM_SCENE: u32 = 97;
/// A side's vocals: 0 player, 1 opponent (`song.player_track`).
pub(super) const K_RM_VOICE: u32 = 98;

pub(super) fn is_rm(kind: u32) -> bool {
    (K_RM..=super::api_base::K_RM_TIMERS).contains(&kind)
}

const NAMESPACES: [&str; 30] = ["song", "stats", "cam", "strum", "tween", "timer", "sound", "ease", "stage", "sprite", "text", "hud", "input", "save", "shared", "video", "shader", "screen", "scripts", "options", "mod", "file", "dialogue", "events", "actor", "note", "game_over", "dj", "card", "freeplay"];

/// A colour value (`"#ff8800"`, `0xFF..`, a name) as ARGB.
/// A colour written as text. After `0x`, as in Psych, only the last six digits count.
fn text_color(s: &str) -> i64 {
    let digits = s.trim().strip_prefix("0x").filter(|d| d.len() > 6 && d.is_ascii());
    parse_color(digits.map_or(s, |d| &d[d.len() - 6..])).unwrap_or(0xFFFF_FFFF)
}

pub(super) fn color_of(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        Value::Float(f) => *f as i64,
        v => text_color(&v.to_string()),
    }
}

/// RM control names → the game's controls.
fn control_name(c: &str) -> Option<&'static str> {
    Some(match c {
        "left" => "NOTE_LEFT",
        "down" => "NOTE_DOWN",
        "up" => "NOTE_UP",
        "right" => "NOTE_RIGHT",
        "accept" => "ACCEPT",
        "back" => "BACK",
        "pause" => "PAUSE",
        "reset" => "RESET",
        "ui_left" => "UI_LEFT",
        "ui_down" => "UI_DOWN",
        "ui_up" => "UI_UP",
        "ui_right" => "UI_RIGHT",
        _ => return None,
    })
}

/// A path read through RM objects: `get(player, "scale")`, `"cam.hud.alpha"`.
fn path_get(interp: &mut Interp, host: &mut dyn Host, obj: &Value, path: &str) -> Result<Value, String> {
    let mut cur = obj.clone();
    for part in path.split('.') {
        // A missing object reads as none all the way down.
        if cur.is_null() {
            return Ok(Value::Null);
        }
        // `letters[2]`: one of a list.
        if let Some((name, i)) = part.strip_suffix(']').and_then(|p| p.split_once('[')).and_then(|(n, i)| Some((n, i.trim().parse::<usize>().ok()?))) {
            let l = interp.get(host, &cur, name)?;
            cur = match &l {
                Value::Array(l) => l.borrow().get(i).cloned().unwrap_or(Value::Null),
                _ => Value::Null,
            };
            continue;
        }
        cur = interp.get(host, &cur, part)?;
    }
    Ok(cur)
}

/// Psych's object names (scripts converted from Psych build these paths while running).
fn psych_root(name: &str) -> Option<&'static str> {
    Some(match name {
        "boyfriend" | "bf" | "boyfriendGroup" => "player",
        "dad" | "dadGroup" => "opponent",
        "gf" | "girlfriend" | "gfGroup" => "spectator",
        "camGame" => "cam.world",
        "camHUD" => "cam.hud",
        "camOther" => "cam.top",
        "healthBar" | "healthBarBG" => "hud.health_bar",
        "uiGroup" => "hud.info",
        "iconP1" => "hud.icon_player",
        "iconP2" => "hud.icon_opponent",
        "scoreTxt" => "hud.score",
        "timeBar" | "timeBarBG" => "hud.time_bar",
        "timeTxt" => "hud.time_text",
        "botplayTxt" => "hud.botplay_text",
        "countdownReady" => "hud.count_ready",
        "countdownSet" => "hud.count_set",
        "countdownGo" => "hud.count_go",
        _ => return None,
    })
}

/// A Psych field path as the Mixtape API names it (`scale.x` -> `scale_x`).
fn psych_field(path: &str, actor: bool) -> String {
    // `letters[0].scale.x`: the field of one of a list.
    if let Some((list, field)) = path.rsplit_once("].") {
        return format!("{list}].{}", psych_field(field, false));
    }
    let mut out = path.to_owned();
    for (a, b) in [
        ("animation.curAnim.name", "anim"),
        ("animation.curAnim.finished", "anim_done"),
        ("animation.curAnim.curFrame", "frame"),
        ("scale.x", "scale_x"),
        ("scale.y", "scale_y"),
        ("offset.x", "offset_x"),
        ("offset.y", "offset_y"),
        ("origin.x", "origin_x"),
        ("origin.y", "origin_y"),
        ("scroll.x", "scroll_x"),
        ("scroll.y", "scroll_y"),
        ("scrollFactor.x", "parallax_x"),
        ("scrollFactor.y", "parallax_y"),
        ("velocity.x", "velocity_x"),
        ("velocity.y", "velocity_y"),
        ("flipX", "flip"),
        ("flipY", "flip_y"),
        ("offsetX", "offset_x"),
        ("offsetY", "offset_y"),
        ("daValue", "checked"),
        ("char", "icon"),
    ] {
        if out == a {
            out = b.to_owned();
        }
    }
    if actor {
        match out.as_str() {
            "x" => return "left".into(),
            "y" => return "top".into(),
            _ => {}
        }
    }
    out
}

/// `boyfriendGroup.x`: the spot a character stands on, not the character.
fn spot_field(head: &str, field: String) -> String {
    match (head.ends_with("Group"), field.as_str()) {
        (true, "left") => "spot_x".into(),
        (true, "top") => "spot_y".into(),
        _ => field,
    }
}

/// A path whose head may be Psych's (`strumLineNotes.members[3].y`, `boyfriend.x`):
/// the object and the field path after it, in Mixtape API names.
fn psych_head(interp: &mut Interp, host: &mut dyn Host, path: &str) -> Result<Option<(Value, String)>, String> {
    if let Some((group, r)) = path.split_once(".members[") {
        let Some((i, rest)) = r.split_once(']') else { return Ok(None) };
        let Ok(i) = i.trim().parse::<i64>() else { return Ok(None) };
        let rest = rest.strip_prefix('.').unwrap_or(rest);
        let strum = ns("strum");
        let obj = match group {
            "strumLineNotes" | "opponentStrums" | "playerStrums" => {
                let opp = interp.get(host, &strum, "opponent")?;
                let opp_keys = interp.get(host, &opp, "keys")?.i();
                let (line, i) = match group {
                    "playerStrums" => ("player", i),
                    "opponentStrums" => ("opponent", i),
                    _ if i < opp_keys => ("opponent", i),
                    _ => ("player", i - opp_keys),
                };
                let line = interp.get(host, &strum, line)?;
                interp.call_method(host, &line, "lane", vec![Value::Int(i)])?
            }
            "notes" | "unspawnNotes" => {
                let notes = interp.call_method(host, &strum, if group == "notes" { "notes" } else { "coming" }, vec![])?;
                interp.call_method(host, &notes, "get", vec![Value::Int(i)]).unwrap_or(Value::Null)
            }
            _ => return Ok(None),
        };
        return Ok(Some((obj, psych_field(rest, false))));
    }
    let (head, rest) = path.split_once('.').unwrap_or((path, ""));
    if let Some(rm) = psych_root(head) {
        let obj = find_named(interp, host, rm)?;
        let actor = matches!(obj, Value::Host(HostRef { kind: K_RM_ACTOR, .. }));
        return Ok(Some((obj, spot_field(head, psych_field(rest, actor)))));
    }
    Ok(None)
}

/// `find(name)`: a slot, `ns.path`, a named object or stage item, a shared value.
fn find_named(interp: &mut Interp, host: &mut dyn Host, name: &str) -> Result<Value, String> {
    if let Some(i) = slot_of(name) {
        return Ok(Value::Host(HostRef { kind: K_RM_ACTOR, id: i as u64 }));
    }
    // A spawned character's own script asks for its `self` this way.
    if let Some(id) = name.strip_prefix("#sprite ").and_then(|n| n.parse().ok()) {
        return Ok(Value::Host(HostRef { kind: K_RM_SPRITE, id }));
    }
    if let Some((root, rest)) = name.split_once('.') {
        if NAMESPACES.contains(&root) {
            return path_get(interp, host, &ns(root), rest);
        }
    }
    let item = interp.call_method(host, &ns("stage"), "get", vec![Value::str(name)])?;
    if !item.is_null() {
        return Ok(item);
    }
    if matches!(name, "camFollow" | "camFollowPos") {
        return Ok(Value::Host(HostRef { kind: super::K_FOLLOW, id: 0 }));
    }
    let shared = interp.get(host, &ns("shared"), name)?;
    // One of an object's list: `title.letters[2]`.
    if let (true, Some((head, rest))) = (shared.is_null() && name.ends_with(']'), name.split_once('.')) {
        let o = find_named(interp, host, head)?;
        return path_get(interp, host, &o, rest);
    }
    Ok(if shared.is_null() && NAMESPACES.contains(&name) { ns(name) } else { shared })
}

/// `set("tag.field", v)`: a field by its path, from a script or a `prop.set` event.
pub(super) fn set_path(interp: &mut Interp, host: &mut dyn Host, full: &str, value: Value) -> Result<(), String> {
    let (obj, path) = match psych_head(interp, host, full)? {
        Some(x) => x,
        None => {
            let (head, rest) = full.split_once('.').unwrap_or((full, ""));
            (find_named(interp, host, head)?, psych_field(rest, false))
        }
    };
    if path.is_empty() {
        return Ok(());
    }
    set_field_path(interp, host, &obj, &path, value)
}

fn set_field_path(interp: &mut Interp, host: &mut dyn Host, root: &Value, path: &str, value: Value) -> Result<(), String> {
    let (owner, last) = match path.rsplit_once('.') {
        Some((head, last)) => (path_get(interp, host, root, head)?, last),
        None => (root.clone(), path),
    };
    // Setting on a missing object does nothing.
    if !owner.is_null() {
        interp.set(host, &owner, last, value)?;
    }
    Ok(())
}

fn ns(name: &str) -> Value {
    Value::Host(ns_ref(name))
}

pub(super) fn ns_ref(name: &str) -> HostRef {
    let id = NAMESPACES.iter().position(|n| *n == name).expect("RM namespace") as u64;
    HostRef { kind: K_RM, id }
}

const SLOTS: [&str; 3] = ["player", "opponent", "spectator"];

fn slot_of(name: &str) -> Option<usize> {
    SLOTS.iter().position(|s| *s == name)
}

/// A musical duration (`beats(2)`): `{ beats: n }`, read by every time argument.
fn duration(beats: f64) -> Value {
    Value::object(vec![("beats", Value::Float(beats)), ("rmDuration", Value::Bool(true))])
}

/// The names every RM script can read without declaring them.
pub(super) fn builtins() -> Vec<(&'static str, Value)> {
    let mut out: Vec<(&'static str, Value)> = NAMESPACES.iter().map(|n| (*n, ns(n))).collect();
    for (i, s) in SLOTS.iter().enumerate() {
        out.push((s, Value::Host(HostRef { kind: K_RM_ACTOR, id: i as u64 })));
    }
    out.push(("beats", Value::native(|_, _, _, a| Ok(duration(arg(&a, 0).f())))));
    out.push((
        "get",
        Value::native(|interp, host, _, a| {
            // get("name.field"): the object by name first.
            if a.len() == 1 {
                let path = arg(&a, 0).to_string();
                if let Some((obj, rest)) = psych_head(interp, host, &path)? {
                    return if rest.is_empty() { Ok(obj) } else { path_get(interp, host, &obj, &rest) };
                }
                let (head, rest) = path.split_once('.').unwrap_or((&path, ""));
                let obj = find_named(interp, host, head)?;
                return if rest.is_empty() { Ok(obj) } else { path_get(interp, host, &obj, &psych_field(rest, false)) };
            }
            path_get(interp, host, &arg(&a, 0), &arg(&a, 1).to_string())
        }),
    ));
    out.push((
        "set",
        Value::native(|interp, host, _, a| {
            // set("tag.field", v): by name, as Psych's setProperty.
            if a.len() == 2 {
                set_path(interp, host, &arg(&a, 0).to_string(), arg(&a, 1))?;
            } else {
                set_field_path(interp, host, &arg(&a, 0), &arg(&a, 1).to_string(), arg(&a, 2))?;
            }
            Ok(Value::Null)
        }),
    ));
    out.push((
        "find",
        Value::native(|interp, host, _, a| {
            let name = arg(&a, 0).to_string();
            if let Some((obj, rest)) = psych_head(interp, host, &name)? {
                return if rest.is_empty() { Ok(obj) } else { path_get(interp, host, &obj, &rest) };
            }
            find_named(interp, host, &name)
        }),
    ));
    // mix(a, b, t): numbers or colours, `t` of the way from one to the other.
    out.push((
        "mix",
        Value::native(|_, _, _, a| {
            let (x, y, t) = (arg(&a, 0), arg(&a, 1), arg(&a, 2).f());
            if matches!(x, Value::Str(_)) || matches!(y, Value::Str(_)) {
                return Ok(super::api_base::mix(&x, &y, t));
            }
            Ok(Value::Float(x.f() + (y.f() - x.f()) * t))
        }),
    ));
    out.push(("steps", Value::native(|_, _, _, a| Ok(duration(arg(&a, 0).f() / 4.0)))));
    // hex("ff8800") / hex("#ff8800") / hex("80ff8800"): a colour.
    out.push((
        "hex",
        Value::native(|_, _, _, a| {
            let s = arg(&a, 0).to_string();
            let h = s.trim_start_matches('#').trim_start_matches("0x").trim_start_matches("0X");
            let v = i64::from_str_radix(h, 16).unwrap_or(0xFFFFFF);
            Ok(Value::Int(if h.len() <= 6 { 0xFF00_0000 | v } else { v }))
        }),
    ));
    out.push((
        "rgb",
        Value::native(|_, _, _, a| {
            let c = |i: usize| (arg(&a, i).i().clamp(0, 255)) as i64;
            Ok(Value::Int(0xFF00_0000 | c(0) << 16 | c(1) << 8 | c(2)))
        }),
    ));
    out
}

/// `quad_out` / `quadOut` / `"quad_out"` → the engine's ease name (`quadOut`).
fn ease_name(v: &Value) -> String {
    let s = match v {
        Value::Null => return "linear".into(),
        v => v.to_string(),
    };
    let mut out = String::new();
    let mut up = false;
    for c in s.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.push(c.to_ascii_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    if funkin_core::camera::ease_exists(&out) || out == "instant" {
        return out;
    }
    // Any capitals, as Psych reads them (`SineInOut`, `sineinout`).
    let low = out.trim().to_lowercase();
    funkin_core::camera::EASES
        .iter()
        .flat_map(|b| ["InOut", "In", "Out"].map(|d| format!("{b}{d}")))
        .find(|n| n.to_lowercase() == low)
        .unwrap_or_else(|| if low == "instant" { low } else { "linear".into() })
}

/// Any colour form scripts write → `0xAARRGGBB`.
fn color_value(v: &Value) -> i64 {
    match v {
        Value::Int(i) => *i,
        Value::Float(f) => *f as i64,
        Value::Null => 0xFFFF_FFFF,
        v => text_color(&v.to_string()),
    }
}

pub(super) fn opt(opts: &Value, name: &str) -> Value {
    opts.field(name).unwrap_or(Value::Null)
}

impl Ctx<'_> {
    /// Seconds in a time argument: a number of seconds or `beats(n)` / `steps(n)`.
    pub(super) fn rm_secs(&self, v: &Value) -> f64 {
        match v.field("rmDuration") {
            Some(_) => v.field("beats").map(|b| b.f()).unwrap_or(0.0) * self.state.beat_ms / 1000.0,
            None => v.f(),
        }
    }

    fn rm_char(&mut self, slot: usize) -> Option<&mut crate::world::Character> {
        self.world.as_deref_mut().and_then(|w| w.chars.get_mut(slot)).and_then(|c| c.as_mut())
    }

    /// A character's feet: the bottom centre of its frame box, before its
    /// global offset (where the stage slot puts it).
    fn rm_feet(&mut self, slot: usize) -> Option<[f64; 2]> {
        let c = self.rm_char(slot)?;
        let [w, h] = c.actor.size();
        let g = c.actor.global_offsets;
        Some([(c.actor.x - g[0] + w / 2.0) as f64, (c.actor.y - g[1] + h) as f64])
    }

    /// The box scripts measure a character by, `[left, top, width, height]`:
    /// its file's hitbox (standing on the feet), else its frame.
    pub(super) fn rm_box(&mut self, slot: usize) -> Option<[f64; 4]> {
        let feet = self.rm_feet(slot)?;
        let c = self.rm_char(slot)?;
        Some(match c.hitbox {
            Some([x, y, w, h]) => {
                let k = |i: usize| c.actor.scale[i] as f64 / c.data_scale.max(1e-6);
                [feet[0] + x, feet[1] + y, w * k(0), h * k(1)]
            }
            None => {
                let [w, h] = c.actor.size();
                [c.actor.x as f64, c.actor.y as f64, w as f64, h as f64]
            }
        })
    }

    /// Psych's `updateHitbox` on a character: its box takes the size of the pose
    /// it's in, its top left corner staying; the picture, scaled about the new
    /// middle, moves with it. False without a box of its own.
    pub(super) fn fit_box(&mut self, slot: usize) -> bool {
        let Some(b) = self.rm_box(slot) else { return false };
        let Some(c) = self.rm_char(slot) else { return false };
        let Some(old) = c.hitbox else { return false };
        let (file, a) = (c.data_scale.max(1e-6), &mut c.actor);
        let (frame, whole, off, g) = (a.frame_size(), a.unscaled_size(), a.anim_offset(), a.global_offsets);
        let mut at = [a.x as f64, a.y as f64];
        let (mut new, old_size) = (old, [old[2], old[3]]);
        for i in 0..2 {
            let (s, f, off, g) = (a.scale[i] as f64, frame[i] as f64, (off[i] - g[i]) as f64, g[i] as f64);
            let feet = |s: f64| whole[i] as f64 * s / if i == 0 { 2.0 } else { 1.0 } - g;
            // The pose's own offset, as its Psych file has it.
            let own = old[2 + i] / file / 2.0 * (1.0 - file) + off * file + feet(file) + old[i];
            at[i] = b[i] + f / 2.0 * (1.0 - s) - own + off * s;
            new[i] = b[i] - at[i] - feet(s);
            new[2 + i] = f * file;
            c.focus[i] += (f * s - b[2 + i]) / 2.0;
            // (Its camera offset is from the box's middle: that reads as before.)
            let k = s / file;
            c.data_cam[i] += (new[i] + f * s / 2.0) - (old[i] + old_size[i] * k / 2.0);
        }
        (a.x, a.y) = (at[0] as f32, at[1] as f32);
        c.hitbox = Some(new);
        true
    }

    pub(super) fn rm_cam_ref(id: u64) -> Value {
        Value::Host(HostRef { kind: K_CAMERA, id })
    }

    fn rm_line_value(&mut self, interp: &mut Interp, side: u64) -> Value {
        let field = if side == 0 { "playerStrumline" } else { "opponentStrumline" };
        self.get(interp, HostRef { kind: K_PLAYSTATE, id: 0 }, field).ok().flatten().unwrap_or(Value::Null)
    }

    /// The engine object an RM object stands for (to tween or hand to the host).
    fn rm_target(&mut self, interp: &mut Interp, v: &Value) -> Value {
        match v {
            Value::Host(h) if h.kind == K_RM_ACTOR => Self::sprite_ref(CHAR | h.id),
            Value::Host(h) if h.kind == K_RM_CAM => Self::rm_cam_ref(h.id),
            Value::Host(h) if h.kind == K_RM_LINE => self.rm_line_value(interp, h.id),
            Value::Host(h) if h.kind == K_RM_SPRITE => Self::sprite_ref(h.id),
            Value::Host(h) if h.kind == K_RM_TEXT => Value::Host(HostRef { kind: K_STEXT, id: h.id }),
            Value::Host(h) if h.kind == K_RM_OBJ => self.state.rm_objs.get(h.id as usize).cloned().unwrap_or(Value::Null),
            Value::Host(h) if h.kind == super::api_base::K_RM_GROUP => Value::Host(HostRef { kind: super::K_GROUP, id: h.id }),
            // A script class made on one: the engine's object behind it.
            Value::Instance(i) => match i.base_ref().filter(|h| is_rm(h.kind)) {
                Some(h) => self.rm_target(interp, &Value::Host(h)),
                None => v.clone(),
            },
            v => v.clone(),
        }
    }

    fn rm_sprite_get(&mut self, id: u64, field: &str) -> Option<Value> {
        Some(match field {
            "width" | "height" => {
                // (An arrow a script added without a picture is the skin's, and as big.)
                let arrow = self.state.strum.iter().find_map(|st| {
                    let l = st.extra.iter().position(|x| x.skin && x.sprite == id)?;
                    let r = st.receptors[l % st.keys.clamp(1, st.receptors.len())];
                    Some([r[2], r[3]])
                });
                let [w, h] = match arrow {
                    Some(a) => a,
                    None => self.actor(id)?.size(),
                };
                Value::Float(if field == "width" { w } else { h } as f64)
            }
            "scale" => {
                let [x, y] = self.actor(id)?.scale;
                if x == y {
                    Value::Float(x as f64)
                } else {
                    Value::array(vec![Value::Float(x as f64), Value::Float(y as f64)])
                }
            }
            "parallax" => {
                let [x, y] = self.actor(id)?.scroll;
                Value::array(vec![Value::Float(x as f64), Value::Float(y as f64)])
            }
            "depth" => Value::Int(self.actor(id)?.z_index as i64),
            "flip" => Value::Bool(self.actor(id)?.flip_x),
            "flip_y" => Value::Bool(self.actor(id)?.flip_y),
            "anim" => Value::str(self.actor(id)?.current()),
            "anim_done" => Value::Bool(self.actor(id)?.finished()),
            "smooth" => self.sprite_get(id, "antialiasing")?,
            "x" | "y" | "angle" | "alpha" | "visible" | "color" => self.sprite_get(id, field)?,
            _ => return None,
        })
    }

    fn rm_sprite_set(&mut self, id: u64, field: &str, v: &Value) -> bool {
        let pair = |v: &Value| match v {
            Value::Array(p) => {
                let p = p.borrow();
                [p.first().map(|v| v.f()).unwrap_or(1.0) as f32, p.get(1).map(|v| v.f()).unwrap_or(1.0) as f32]
            }
            n => [n.f() as f32, n.f() as f32],
        };
        match field {
            "scale" => {
                let psych = self.world.as_deref().is_some_and(|w| w.psych);
                let Some(a) = self.actor(id) else { return true };
                if psych && id & CHAR == 0 {
                    a.keep_box();
                }
                a.scale = pair(v);
            }
            "parallax" => {
                let Some(a) = self.actor(id) else { return true };
                a.scroll = pair(v);
            }
            "flip" => return self.sprite_set(id, "flipX", v),
            "flip_y" => return self.sprite_set(id, "flipY", v),
            "smooth" => return self.sprite_set(id, "antialiasing", v),
            "depth" => return self.sprite_set(id, "zIndex", v),
            "color" => return self.sprite_set(id, "color", &Value::Int(color_value(v))),
            "x" | "y" | "angle" | "alpha" | "visible" => return self.sprite_set(id, field, v),
            // A character a script spawned, on a spot like the slots' own.
            "spot_x" | "spot_y" => {
                let Some(a) = self.actor(id) else { return true };
                let d = super::api_base::spawn_shift(a);
                if field == "spot_x" {
                    a.x = v.f() as f32 + d[0];
                } else {
                    a.y = v.f() as f32 + d[1];
                }
            }
            _ => return false,
        }
        true
    }

    fn rm_sprite_call(&mut self, interp: &mut Interp, id: u64, method: &str, a: &[Value]) -> Option<Value> {
        match method {
            "add_anim" => {
                let o = arg(a, 2);
                let fps = match opt(&o, "fps") {
                    Value::Null => 24.0,
                    f => f.f(),
                };
                let frames: Vec<i32> = match opt(&o, "frames") {
                    Value::Array(f) => f.borrow().iter().map(|v| v.i() as i32).collect(),
                    _ => vec![],
                };
                let looped = opt(&o, "loop").truthy();
                let flip = opt(&o, "flip").truthy();
                let (name, prefix) = (arg(a, 0).to_string(), arg(a, 1).to_string());
                let act = self.actor(id)?;
                if act.is_animate() {
                    // An Adobe Animate atlas: the prefix is one of its symbols.
                    if frames.is_empty() {
                        act.add_symbol_anim(&name, &prefix, fps as f32, looped);
                    } else {
                        let d = serde_json::json!({ "name": name, "prefix": prefix, "frameIndices": frames, "frameRate": fps, "looped": looped, "animType": "symbol" });
                        if let Ok(d) = serde_json::from_value::<funkin_core::stage::AnimationData>(d) {
                            act.add_atlas_anims(&[d]);
                        }
                    }
                } else if !act.add_sparrow_anim(&name, &prefix, &frames, fps as f32, looped, flip) {
                    interp.warn_once(format!("add_anim(\"{name}\"): no frames start with \"{prefix}\""));
                }
                // The first one starts by itself, so the sprite is never still by accident.
                let starts = !matches!(opt(&o, "play"), Value::Bool(false));
                let act = self.actor(id)?;
                if starts && act.current().is_empty() && act.has_anim(&name) {
                    act.play(&name, true, false);
                }
                Some(Value::Null)
            }
            "play" => {
                let force = arg(a, 1).field("force").map(|f| f.truthy()).unwrap_or(true);
                let name = arg(a, 0).to_string();
                let act = self.actor(id)?;
                if act.is_animate() && !act.has_anim(&name) {
                    // An atlas without that animation: what's on goes on, or its whole timeline plays.
                    if act.current().is_empty() {
                        act.play_timeline(0, None);
                    }
                } else {
                    act.play(&name, force, false);
                }
                Some(Value::Null)
            }
            // Blink: shown and hidden every `every` seconds for `time`.
            "flicker" => {
                let o = arg(a, 0);
                let num = |k: &str, d: f64| match opt(&o, k) {
                    Value::Null => Value::Float(d),
                    v => v,
                };
                let bool_or = |k: &str| Value::Bool(!matches!(opt(&o, k), Value::Bool(false)));
                let args = vec![Self::sprite_ref(id), num("time", 1.0), num("every", 0.04), bool_or("show_after"), bool_or("force"), opt(&o, "done")];
                self.class_call(interp, "FlxFlicker", "flicker", args).ok().flatten()
            }
            "offset" if id & super::CHAR == 0 && opt(&arg(a, 3), "exact").truthy() => {
                self.actor(id)?.set_exact_offsets(&arg(a, 0).to_string(), arg(a, 1).f() as f32, arg(a, 2).f() as f32);
                Some(Value::Null)
            }
            "offset" => self.sprite_call(interp, id, "addOffset", a),
            "size" => {
                let h = if a.len() > 1 { arg(a, 1) } else { Value::Float(0.0) };
                self.sprite_call(interp, id, "setGraphicSize", &[arg(a, 0), h])
            }
            "center" => {
                let axis = match opt(&arg(a, 0), "axis").to_string().as_str() {
                    "x" => "X",
                    "y" => "Y",
                    _ => "XY",
                };
                self.sprite_call(interp, id, "screenCenter", &[Value::str(axis)])
            }
            "remove" => {
                self.add_obj(&Self::sprite_ref(id), false);
                Some(Value::Null)
            }
            _ => None,
        }
    }

    fn rm_text_field(field: &str) -> &str {
        match field {
            "outline" => "borderSize",
            "outline_color" => "borderColor",
            "align" => "alignment",
            "width" => "fieldWidth",
            f => f,
        }
    }

    fn rm_text_set(&mut self, id: u64, field: &str, v: &Value) -> bool {
        match field {
            "font" => {
                let f = v.to_string();
                let f = match f.as_str() {
                    "vcr" => "vcr.ttf".to_owned(),
                    f if !f.contains('.') => format!("{f}.ttf"),
                    f => f.to_owned(),
                };
                self.text_set(id, "font", &Value::str(&f));
            }
            "outline" => {
                self.text_set(id, "borderSize", v);
                if let Some(t) = self.state.texts.get_mut(id as usize) {
                    t.outline = v.f() > 0.0;
                }
            }
            "background" if v.is_null() => self.text_set(id, "background", v),
            "background" | "color" | "outline_color" => self.text_set(id, Self::rm_text_field(field), &Value::Int(color_value(v))),
            "text" if v.is_null() => self.text_set(id, "text", &Value::str("")),
            "scale" => {
                let [x, y] = match v {
                    Value::Array(p) => [0, 1].map(|i| p.borrow().get(i).map_or(1.0, Value::f)),
                    v => [v.f(); 2],
                };
                self.text_set(id, "scale_x", &Value::Float(x));
                self.text_set(id, "scale_y", &Value::Float(y));
            }
            "scale_x" | "scale_y" | "angle" | "smooth" => self.text_set(id, field, v),
            "text" | "x" | "y" | "size" | "spacing" | "align" | "width" | "alpha" | "visible" => self.text_set(id, Self::rm_text_field(field), v),
            _ => return false,
        }
        true
    }

    /// A script object (RM or host) the stage or HUD shows: `hud`: on the HUD camera.
    /// `stage.add(x, #{ front })`: in front of everything on the stage, or just
    /// behind the characters. A sprite that's already showing, or that a script
    /// gave an order, stays where it is.
    pub(super) fn rm_layer(&mut self, interp: &mut Interp, obj: &Value, front: &Value, over_hud: bool) {
        // A group: its sprites (and those it gets later) go there together.
        if let (Some(id), false, Some(w)) = (Self::group_id(&self.rm_target(interp, obj)), front.is_null(), self.world.as_deref_mut()) {
            if let Some(g) = self.state.groups.get_mut(id).filter(|g| !g.added && g.z == 0) {
                g.z = w.layer_z(front.truthy());
            }
            return;
        }
        let Value::Host(HostRef { kind: K_RM_SPRITE, id }) = obj else { return };
        if let (false, Some(w)) = (front.is_null(), self.world.as_deref_mut()) {
            w.layer_prop(*id as usize, front.truthy());
            if over_hud && front.truthy() {
                w.set_over_hud(*id as usize, true);
            }
        }
    }

    fn rm_show(&mut self, obj: &Value, hud: bool, add: bool) {
        match obj {
            Value::Host(h) if h.kind == K_RM_OBJ => {
                let Some(o) = self.state.rm_objs.get(h.id as usize).cloned() else { return };
                self.add_obj(&o, add);
            }
            Value::Host(h) if h.kind == K_RM_SPRITE => {
                // `stage.add` keeps the camera the script gave it (the world's if none).
                if add && hud {
                    self.sprite_set(h.id, "cameras", &Value::Host(HostRef { kind: K_CAMERA, id: 1 }));
                }
                self.add_obj(&Self::sprite_ref(h.id), add);
            }
            Value::Host(h) if h.kind == K_RM_TEXT => {
                // (One the script put on another screen camera stays there.)
                if let Some(t) = self.state.texts.get_mut(h.id as usize).filter(|t| !(add && t.cam.is_some())) {
                    t.in_stage = !hud;
                    if add {
                        t.on_hud = hud;
                    }
                }
                self.add_obj(&Value::Host(HostRef { kind: K_STEXT, id: h.id }), add);
            }
            other => self.add_obj(other, add),
        }
    }

    fn rm_save(&self) -> (String, Value) {
        let owner = mod_saves::owner();
        let data = mod_saves::load(&owner, "", "rm");
        (owner, data)
    }

    /// A strumline's engine value (for `api_more`).
    pub(super) fn rm_line_pub(&mut self, interp: &mut Interp, side: u64) -> Value {
        self.rm_line_value(interp, side)
    }

    /// The engine object behind an RM object (for `api_more`).
    pub(super) fn rm_target_pub(&mut self, interp: &mut Interp, v: &Value) -> Value {
        self.rm_target(interp, v)
    }

    pub(super) fn rm_get(&mut self, interp: &mut Interp, obj: HostRef, field: &str) -> Result<Option<Value>, String> {
        let base = match obj.kind {
            K_RM => self.base_ns_get(interp, NAMESPACES[obj.id as usize], field)?,
            _ => self.base_get(interp, obj, field)?,
        };
        if base.is_some() {
            return Ok(base);
        }
        if let Some(v) = self.rm_get_own(interp, obj, field)? {
            return Ok(Some(v));
        }
        if matches!(obj.kind, K_RM_SCENE | K_RM_VOICE) {
            return Ok(self.scene_get(obj, field));
        }
        if obj.kind == K_RM {
            return Ok(self.rm_more_ns_get(NAMESPACES[obj.id as usize], field));
        }
        match self.rm_engine_of(interp, obj) {
            Some(e) => self.rm_engine_get(interp, &e, field),
            None => Ok(None),
        }
    }

    /// The engine value behind an RM object, for its generic fields.
    fn rm_engine_of(&mut self, interp: &mut Interp, obj: HostRef) -> Option<Value> {
        match obj.kind {
            K_RM_OBJ => self.state.rm_objs.get(obj.id as usize).cloned(),
            K_RM_LINE => Some(self.rm_line_value(interp, obj.id)),
            super::api_base::K_RM_GROUP => Some(Value::Host(HostRef { kind: super::K_GROUP, id: obj.id })),
            _ => super::api_more::engine_of(obj),
        }
    }

    fn rm_get_own(&mut self, interp: &mut Interp, obj: HostRef, field: &str) -> Result<Option<Value>, String> {
        match obj.kind {
            K_RM => self.rm_ns_get(interp, NAMESPACES[obj.id as usize], field),
            K_RM_ACTOR => {
                let slot = obj.id as usize;
                if self.rm_char(slot).is_none() {
                    return Ok(Some(Value::Null));
                }
                Ok(Some(match field {
                    "id" => Value::str(&self.rm_char(slot).map(|c| c.id.clone()).unwrap_or_default()),
                    "x" => Value::Float(self.rm_feet(slot).map(|f| f[0]).unwrap_or(0.0)),
                    "y" => Value::Float(self.rm_feet(slot).map(|f| f[1]).unwrap_or(0.0)),
                    "left" | "top" | "width" | "height" => {
                        let i = ["left", "top", "width", "height"].iter().position(|f| *f == field).unwrap_or(0);
                        Value::Float(self.rm_box(slot).map_or(0.0, |b| (b[i] * 1000.0).round() / 1000.0))
                    }
                    "scale" => Value::Float(self.rm_char(slot).map(|c| c.actor.scale[0] as f64 / c.data_scale.max(1e-6)).unwrap_or(1.0)),
                    "anim" => Value::str(self.rm_char(slot).map(|c| c.actor.current().to_owned()).unwrap_or_default().as_str()),
                    "sheet" => Value::str(&self.rm_char(slot).map(|c| c.actor.sheet.clone()).unwrap_or_default()),
                    "frame_name" => Value::str(self.rm_char(slot).and_then(|c| c.actor.frame_name().map(str::to_owned)).unwrap_or_default().as_str()),
                    // The spot on the stage it stands on, a fixed way from the feet; `home`: where it was put.
                    "spot_x" | "spot_y" | "home_x" | "home_y" => {
                        let i = usize::from(field.ends_with('y'));
                        let feet = self.rm_feet(slot).map_or(0.0, |f| f[i]);
                        let moved = self.rm_char(slot).map_or(0.0, |c| (if i == 0 { c.actor.x } else { c.actor.y } - c.original[i]) as f64);
                        let v = feet - crate::psych::SLOT_SHIFT[slot][i] - if field.starts_with("home") { moved } else { 0.0 };
                        Value::Float((v * 1000.0).round() / 1000.0)
                    }
                    // The animation's offset, in the stage's pixels (from the hitbox's corner, if it has one).
                    "offset_x" | "offset_y" => {
                        let i = usize::from(field == "offset_y");
                        if let (Some(feet), Some(c)) = (self.rm_feet(slot), self.rm_char(slot)) {
                            if let Some([x, y, w, h]) = c.hitbox {
                                let v = c.actor.offset_in([feet[0] + x, feet[1] + y, w, h], c.data_scale)[i];
                                return Ok(Some(Value::Float((v * 1000.0).round() / 1000.0)));
                            }
                        }
                        Value::Float(self.rm_char(slot).map_or(0.0, |c| c.actor.anim_offset()[i] as f64 * c.data_scale))
                    }
                    // Where the camera looks for it.
                    "focus_x" | "focus_y" => Value::Float(self.rm_char(slot).map_or(0.0, |c| c.focus[usize::from(field == "focus_y")])),
                    "idle_suffix" => Value::str(&self.rm_char(slot).map(|c| c.actor.idle_suffix.clone()).unwrap_or_default()),
                    // Where its camera point is from the middle of its box.
                    "camera_offset" => {
                        let (Some(feet), Some(b)) = (self.rm_feet(slot), self.rm_box(slot)) else { return Ok(Some(Value::Null)) };
                        let Some(c) = self.rm_char(slot) else { return Ok(Some(Value::Null)) };
                        let h = c.actor.size()[1] as f64;
                        let round = |v: f64| Value::Float((v * 100.0).round() / 100.0);
                        Value::array(vec![round(feet[0] + c.data_cam[0] - b[0] - b[2] / 2.0), round(feet[1] - h / 2.0 + c.data_cam[1] - b[1] - b[3] / 2.0)])
                    }
                    "alpha" | "visible" | "angle" | "color" => {
                        let f = field;
                        return self.get(interp, HostRef { kind: super::K_SPRITE, id: CHAR | obj.id }, f);
                    }
                    "flip" => return self.get(interp, HostRef { kind: super::K_SPRITE, id: CHAR | obj.id }, "flipX"),
                    _ => return Ok(None),
                }))
            }
            K_RM_CAM => match field {
                "zoom" | "angle" | "alpha" | "visible" => self.get(interp, HostRef { kind: K_CAMERA, id: obj.id }, field),
                _ => Ok(None),
            },
            K_RM_SPRITE => Ok(self.rm_sprite_get(obj.id, field)),
            K_RM_TEXT => Ok(match field {
                "outline_color" => Some(Value::Null),
                // (With no box, how wide it is.)
                "width" => Some(self.text_get(obj.id, "width")),
                "scale" => Some(match self.state.texts.get(obj.id as usize).map(|t| t.scale) {
                    Some([x, y]) if x != y => Value::array(vec![Value::Float(x as f64), Value::Float(y as f64)]),
                    s => Value::Float(s.map_or(1.0, |s| s[0]) as f64),
                }),
                f => Some(self.text_get(obj.id, Self::rm_text_field(f))),
            }),
            K_RM_LINE => {
                let side = obj.id as usize;
                let line = self.rm_line_value(interp, obj.id);
                Ok(Some(match field {
                    "keys" => Value::Int(self.state.strum[side].keys as i64),
                    "speed" => interp.get(self, &line, "scrollSpeed")?,
                    "scroll" => Value::str(if interp.get(self, &line, "isDownscroll")?.truthy() { "down" } else { "up" }),
                    "notes_follow" => interp.get(self, &line, "notesFollowStrums")?,
                    "alpha" | "visible" | "x" | "y" => interp.get(self, &line, field)?,
                    "splashes" => Value::Bool(self.state.strum[side].part_visible[super::SG_SPLASHES]),
                    "notes_fade" => Value::Bool(self.state.strum[side].notes_fade),
                    _ => return Ok(None),
                }))
            }
            _ => Ok(None),
        }
    }

    fn rm_ns_get(&mut self, interp: &mut Interp, ns: &str, field: &str) -> Result<Option<Value>, String> {
        let st = &*self.state;
        Ok(Some(match (ns, field) {
            ("song", "id") => Value::str(&st.song_id),
            ("song", "difficulty") => Value::str(&st.difficulty),
            ("song", "variation") => Value::str(if st.variation.is_empty() { "default" } else { &st.variation }),
            ("song", "time") => Value::Float(st.song_pos / 1000.0),
            ("song", "length") => Value::Float(st.song_length.unwrap_or(0.0) / 1000.0),
            ("song", "beat") => Value::Int(st.beat),
            ("song", "step") => Value::Int(st.step),
            ("song", "bar") => Value::Int(st.beat.div_euclid(4)),
            ("song", "beat_time") => Value::Float(if st.beat_ms > 0.0 { st.song_pos / st.beat_ms } else { 0.0 }),
            ("song", "bpm") => Value::Float(st.bpm),
            ("song", "speed") => Value::Float(st.scroll_speed),
            ("song", "story") => Value::Bool(st.is_story),
            ("song", "cutscene") => Value::Bool(st.in_cutscene),
            ("stats", "health") => Value::Float(st.health),
            ("stats", "misses") => Value::Int(st.tallies.missed as i64),
            ("stats", "combo") => Value::Int(st.tallies.combo as i64),
            ("stats", "botplay") => Value::Bool(st.botplay),
            ("stats", "practice") => Value::Bool(st.practice),
            // (Whole points, as it's shown: holds count up in fractions.)
            ("stats", "score") => Value::Int(st.song_score as i64),
            ("cam", "world") => Value::Host(HostRef { kind: K_RM_CAM, id: 0 }),
            ("cam", "hud") => Value::Host(HostRef { kind: K_RM_CAM, id: 1 }),
            ("cam", "top") => Value::Host(HostRef { kind: K_RM_CAM, id: 2 }),
            ("stage", "id") => Value::str(&st.stage_id),
            ("stage", "pixel") => Value::Bool(st.pixel_notes || st.note_style_id.to_lowercase().contains("pixel")),
            ("stage", "zoom") => Value::Float(self.world.as_deref().map(|w| w.camera.stage_zoom).unwrap_or(1.0)),
            ("hud", "visible" | "alpha") => return self.get(interp, HostRef { kind: K_CAMERA, id: 1 }, field),
            ("cam", "speed") => Value::Float(self.world.as_deref().map(|w| w.camera.follow_rate / 0.04).unwrap_or(1.0)),
            // The slot the last camera focus aimed at.
            ("cam", "target") => Value::str(match self.world.as_deref().map_or(0, |w| w.focus_char) {
                0 => "player",
                1 => "opponent",
                2 => "spectator",
                _ => "",
            }),
            ("cam", "turn") => Value::str(if self.world.as_deref().is_none_or(|w| w.player_turn) { "player" } else { "opponent" }),
            ("cam", "follow") => {
                let [x, y] = self.world.as_deref().map(|w| w.camera.follow_point).unwrap_or([0.0; 2]);
                Value::array(vec![Value::Float(x), Value::Float(y)])
            }
            ("shared", name) => st.rm_shared.field(name).unwrap_or(Value::Null),
            ("strum", "player") => Value::Host(HostRef { kind: K_RM_LINE, id: 0 }),
            ("strum", "opponent") => Value::Host(HostRef { kind: K_RM_LINE, id: 1 }),
            // `ease.quad_out` is its name; tweens read names.
            ("ease", name) => Value::str(name),
            _ => return Ok(None),
        }))
    }

    pub(super) fn rm_set(&mut self, interp: &mut Interp, obj: HostRef, field: &str, v: Value) -> Result<bool, String> {
        if obj.kind == super::api_base::K_RM_GROUP && matches!(field, "align" | "place" | "scale" | "scale_x" | "scale_y") && self.letters_set(interp, obj.id, field, &v)? {
            return Ok(true);
        }
        let done = match obj.kind {
            K_RM => self.base_ns_set(interp, NAMESPACES[obj.id as usize], field, &v)?,
            _ => self.base_set(interp, obj, field, &v)?,
        };
        if done {
            return Ok(true);
        }
        if self.rm_set_own(interp, obj, field, v.clone())? {
            return Ok(true);
        }
        if matches!(obj.kind, K_RM_SCENE | K_RM_VOICE) {
            return Ok(self.scene_set(obj, field, v));
        }
        if let (K_RM_SPRITE | K_RM_ACTOR, "on_anim_done" | "on_anim_frame") = (obj.kind, field) {
            // Called with the animation's name (and the frame), until set to none.
            let id = if obj.kind == K_RM_ACTOR { CHAR | obj.id } else { obj.id };
            let s = self.state.signals.entry(id).or_default();
            if field == "on_anim_done" {
                s.finish_callback = v;
            } else {
                s.frame_callback = v;
            }
            return Ok(true);
        }
        if obj.kind == K_RM {
            return Ok(self.rm_more_ns_set(interp, NAMESPACES[obj.id as usize], field, v));
        }
        match self.rm_engine_of(interp, obj) {
            Some(e) => self.rm_engine_set(interp, &e, field, v),
            None => Ok(false),
        }
    }

    fn rm_set_own(&mut self, interp: &mut Interp, obj: HostRef, field: &str, v: Value) -> Result<bool, String> {
        match obj.kind {
            K_RM => {
                let ns = NAMESPACES[obj.id as usize];
                match (ns, field) {
                    ("song", "speed") => {
                        self.state.scroll_speed = v.f();
                        for side in 0..2 {
                            let line = self.rm_line_value(interp, side);
                            interp.set(self, &line, "scrollSpeed", v.clone())?;
                        }
                    }
                    ("song", "time") => self.state.song_time_set = Some(v.f() * 1000.0),
                    ("song", "cutscene") => self.state.in_cutscene = v.truthy(),
                    ("stage", "zoom") => {
                        if let Some(w) = self.world.as_deref_mut() {
                            w.camera.stage_zoom = v.f();
                        }
                    }
                    ("hud", "visible" | "alpha") => return self.set(interp, HostRef { kind: K_CAMERA, id: 1 }, field, v),
                    ("cam", "speed") => {
                        if let Some(w) = self.world.as_deref_mut() {
                            w.camera.follow_rate = 0.04 * v.f().max(0.0);
                        }
                    }
                    ("cam", "follow") => {
                        let p = |i: usize| match &v {
                            Value::Array(a) => a.borrow().get(i).map(|v| v.f()).unwrap_or(0.0),
                            _ => 0.0,
                        };
                        if let Some(w) = self.world.as_deref_mut() {
                            w.camera.focus(p(0), p(1), None, "");
                        }
                    }
                    ("shared", name) => {
                        if !matches!(self.state.rm_shared, Value::Object(_)) {
                            self.state.rm_shared = Value::object(vec![]);
                        }
                        self.state.rm_shared.set_field(name, v);
                    }
                    ("stats", "health") => return self.set(interp, HostRef { kind: K_PLAYSTATE, id: 0 }, "health", v),
                    ("stats", "score") => return self.set(interp, HostRef { kind: K_PLAYSTATE, id: 0 }, "songScore", v),
                    _ => return Ok(false),
                }
                Ok(true)
            }
            K_RM_ACTOR => {
                let slot = obj.id as usize;
                let (Some(feet), Some(corner)) = (self.rm_feet(slot), self.rm_box(slot)) else { return Ok(true) };
                let Some(c) = self.rm_char(slot) else { return Ok(true) };
                match field {
                    "x" => c.actor.x += (v.f() - feet[0]) as f32,
                    "y" => c.actor.y += (v.f() - feet[1]) as f32,
                    "left" => c.actor.x += (v.f() - corner[0]) as f32,
                    "top" => c.actor.y += (v.f() - corner[1]) as f32,
                    "spot_x" => c.actor.x += (v.f() + crate::psych::SLOT_SHIFT[slot][0] - feet[0]) as f32,
                    "spot_y" => c.actor.y += (v.f() + crate::psych::SLOT_SHIFT[slot][1] - feet[1]) as f32,
                    // The reverse of reading it.
                    "camera_offset" => {
                        let (Value::Array(l), Some(b)) = (&v, self.rm_box(slot)) else { return Ok(true) };
                        let at = |i: usize| l.borrow().get(i).map_or(0.0, |v| v.f());
                        let Some(c) = self.rm_char(slot) else { return Ok(true) };
                        let h = c.actor.size()[1] as f64;
                        let new = [at(0) + b[0] + b[2] / 2.0 - feet[0], at(1) + b[1] + b[3] / 2.0 - feet[1] + h / 2.0];
                        let was = std::mem::replace(&mut c.data_cam, new);
                        c.focus[0] += new[0] - was[0];
                        c.focus[1] += new[1] - was[1];
                    }
                    "focus_x" => c.focus[0] = v.f(),
                    "focus_y" => c.focus[1] = v.f(),
                    "idle_suffix" => c.actor.idle_suffix = v.to_string(),
                    "scale" => {
                        // One number, or [width, height].
                        let s = match &v {
                            Value::Array(l) => [0, 1].map(|i| l.borrow().get(i).map_or(1.0, |v| v.f())),
                            v => [v.f(); 2],
                        };
                        c.actor.scale = s.map(|s| (s * c.data_scale) as f32);
                        // Grow from the feet: put them back where they were.
                        if let Some(now) = self.rm_feet(slot) {
                            if let Some(c) = self.rm_char(slot) {
                                c.actor.x += (feet[0] - now[0]) as f32;
                                c.actor.y += (feet[1] - now[1]) as f32;
                            }
                        }
                    }
                    "alpha" | "visible" | "angle" | "color" => return self.set(interp, HostRef { kind: super::K_SPRITE, id: CHAR | obj.id }, field, v),
                    "flip" => return self.set(interp, HostRef { kind: super::K_SPRITE, id: CHAR | obj.id }, "flipX", v),
                    _ => return Ok(false),
                }
                Ok(true)
            }
            K_RM_CAM => match field {
                // The world camera's zoom stays where a script puts it (until a
                // Psych-style stage's bops ease it back to the stage zoom).
                "zoom" if obj.id == 0 => {
                    if let Some(w) = self.world.as_deref_mut() {
                        let z = v.f();
                        if z > 0.0 {
                            let m = w.camera.bop_multiplier.max(1e-6);
                            w.camera.set_zoom_now(z / m);
                        }
                    }
                    Ok(true)
                }
                "zoom" | "angle" | "alpha" | "visible" => self.set(interp, HostRef { kind: K_CAMERA, id: obj.id }, field, v),
                _ => Ok(false),
            },
            K_RM_SPRITE => Ok(self.rm_sprite_set(obj.id, field, &v)),
            K_RM_TEXT => Ok(self.rm_text_set(obj.id, field, &v)),
            K_RM_LINE => {
                if field == "splashes" {
                    self.state.strum[obj.id as usize].part_visible[super::SG_SPLASHES] = v.truthy();
                    return Ok(true);
                }
                let line = self.rm_line_value(interp, obj.id);
                if field == "notes_fade" {
                    self.state.strum[obj.id as usize].notes_fade = v.truthy();
                    return Ok(true);
                }
                let f = match field {
                    "speed" => "scrollSpeed",
                    "notes_follow" => "notesFollowStrums",
                    "alpha" | "visible" | "x" | "y" => field,
                    _ => return Ok(false),
                };
                interp.set(self, &line, f, v)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    pub(super) fn rm_call(&mut self, interp: &mut Interp, obj: HostRef, method: &str, a: Vec<Value>) -> Result<Option<Value>, String> {
        if obj.kind == K_RM {
            let ns = NAMESPACES[obj.id as usize];
            if let Some(name) = Self::rm_made_name(ns, method, &a) {
                // A stage item of that name already (a converted stage made it): that one.
                if ns == "sprite" && method == "load" {
                    if let Some(i) = self.world.as_deref().and_then(|w| w.props.iter().position(|p| p.name == name)) {
                        // The stage has it as a plain picture, but it's a sheet: the script adds its animations.
                        let path = if arg(&a, 0).is_null() { String::new() } else { arg(&a, 0).to_string() };
                        // Made again while the song plays: a new sprite, with nothing of the stage's left on it.
                        if self.state.rm_ready {
                            let item = Value::Host(HostRef { kind: K_RM_SPRITE, id: i as u64 });
                            let engine = self.rm_target(interp, &item);
                            self.class_call(interp, "FlxTween", "cancelTweensOf", vec![engine])?;
                            let (x, y) = (opt(&arg(&a, 1), "x").f() as f32, opt(&arg(&a, 1), "y").f() as f32);
                            if let Some(p) = self.actor(i as u64) {
                                p.place_anew(x, y);
                            }
                            if !path.is_empty() {
                                let kind = self.picture_kind(&path);
                                self.load_logged(interp, i as u64, kind, &path);
                            }
                            return Ok(Some(item));
                        }
                        if !path.is_empty() && self.actor(i as u64).is_some_and(|p| p.is_picture()) {
                            let kind = self.picture_kind(&path);
                            if kind != "image" {
                                self.load_logged(interp, i as u64, kind, &path);
                            }
                        }
                        return Ok(Some(Value::Host(HostRef { kind: K_RM_SPRITE, id: i as u64 })));
                    }
                }
                // A sprite or text made again under its name takes the old one's place.
                if ns != "sound" {
                    if let Some(old) = self.state.rm_named.remove(&name) {
                        let engine = self.rm_target(interp, &old);
                        self.class_call(interp, "FlxTween", "cancelTweensOf", vec![engine])?;
                        self.rm_show(&old, false, false);
                    }
                }
                let base = self.base_ns_call(interp, ns, method, &a)?;
                let own = if base.is_some() { base } else { self.rm_call_own(interp, obj, method, a.clone())? };
                let made = match own {
                    Some(v) => Some(v),
                    None => self.rm_more_ns_call(interp, ns, method, &a)?,
                };
                if let Some(v) = &made {
                    if !v.is_null() {
                        self.state.rm_named.insert(name, v.clone());
                    }
                }
                return Ok(made);
            }
        }
        let base = match obj.kind {
            K_RM => self.base_ns_call(interp, NAMESPACES[obj.id as usize], method, &a)?,
            _ => self.base_call(interp, obj, method, &a)?,
        };
        if base.is_some() {
            return Ok(base);
        }
        if let Some(v) = self.rm_call_own(interp, obj, method, a.clone())? {
            return Ok(Some(v));
        }
        if matches!(obj.kind, K_RM_SCENE | K_RM_VOICE) {
            return Ok(self.scene_call(obj, method, &a));
        }
        if obj.kind == K_RM {
            return self.rm_more_ns_call(interp, NAMESPACES[obj.id as usize], method, &a);
        }
        match self.rm_engine_of(interp, obj) {
            Some(e) => self.rm_engine_call(interp, &e, method, &a),
            None => Ok(None),
        }
    }

    /// The name a maker's options give (`#{ name: "logo" }`), for `find`.
    fn rm_made_name(ns: &str, method: &str, a: &[Value]) -> Option<String> {
        let at = match (ns, method) {
            ("sprite", "load" | "solid" | "tiled") | ("text", "new") | ("video", "sprite") | ("sound", "play") => if method == "solid" { 3 } else { 1 },
            ("sprite", "group") => 0,
            _ => return None,
        };
        match arg(a, at).field("name") {
            Some(Value::Str(s)) if !s.is_empty() => Some(s.to_string()),
            _ => None,
        }
    }

    fn rm_call_own(&mut self, interp: &mut Interp, obj: HostRef, method: &str, a: Vec<Value>) -> Result<Option<Value>, String> {
        match obj.kind {
            K_RM => self.rm_ns_call(interp, NAMESPACES[obj.id as usize], method, a),
            K_RM_ACTOR => {
                let slot = obj.id as usize;
                if method == "swap_to" {
                    let id = arg(&a, 0).to_string();
                    let (Some(gfx), Some(w)) = (self.gfx.as_deref_mut(), self.world.as_deref_mut()) else { return Ok(Some(Value::Null)) };
                    if let Err(e) = w.swap_character(gfx, self.assets, slot, &id, None) {
                        return Err(format!("{}.swap_to(\"{id}\"): {e}", SLOTS[slot]));
                    }
                    self.actor_changed(interp, slot);
                    return Ok(Some(Value::Null));
                }
                let Some(c) = self.rm_char(slot) else { return Ok(Some(Value::Null)) };
                match method {
                    "play" => {
                        let force = a.get(1).and_then(|o| o.field("force")).map(|f| f.truthy()).unwrap_or(true);
                        c.actor.play(&arg(&a, 0).to_string(), force, false);
                    }
                    "sing" | "miss" => {
                        let dir = match arg(&a, 0) {
                            Value::Int(i) => i.max(0) as usize,
                            Value::Float(f) => f.max(0.0) as usize,
                            d => match d.to_string().to_lowercase().as_str() {
                                "left" => 0,
                                "down" => 1,
                                "up" => 2,
                                _ => 3,
                            },
                        };
                        let suffix = a.get(1).and_then(|o| o.field("suffix")).map(|s| s.to_string()).unwrap_or_default();
                        if let Some(d) = NoteDirection::from_index(dir % 4) {
                            c.sing_suffix(d, method == "miss", &suffix);
                        }
                    }
                    "dance" => c.dance(true),
                    "has_anim" => return Ok(Some(Value::Bool(c.actor.has_anim(&arg(&a, 0).to_string())))),
                    _ => return Ok(None),
                }
                Ok(Some(Value::Null))
            }
            K_RM_CAM => {
                let cam = HostRef { kind: K_CAMERA, id: obj.id };
                self.rm_cam_effect(interp, cam, method, &a)
            }
            K_RM_SPRITE => Ok(self.rm_sprite_call(interp, obj.id, method, &a)),
            K_RM_TEXT => Ok(match method {
                "remove" => {
                    self.add_obj(&Value::Host(HostRef { kind: K_STEXT, id: obj.id }), false);
                    Some(Value::Null)
                }
                "update_size" => self.call(interp, HostRef { kind: K_STEXT, id: obj.id }, "updateHitbox", vec![])?.map(|_| Value::Null),
                _ => None,
            }),
            K_RM_LINE => match method {
                "lane" => {
                    let side = obj.id as usize;
                    let l = arg(&a, 0).i().max(0) as usize;
                    // A Mixtape API object: its fields keep Mixtape API names (`scale_x`).
                    Ok(Some(if l < self.state.strum[side].keys { self.rm_wrap(Value::Host(HostRef { kind: K_RECEPTOR, id: (side as u64) << 8 | l as u64 })) } else {
                        match self.state.strum[side].extra.get(l - self.state.strum[side].keys) {
                            Some(x) => Value::Host(HostRef { kind: K_RM_SPRITE, id: x.sprite }),
                            None => Value::Null,
                        }
                    }))
                }
                // A lane more, its receptor one of the script's sprites (drawn under the notes).
                "add_lane" => {
                    let s = arg(&a, 0);
                    let Value::Host(HostRef { kind: K_RM_SPRITE, id }) = s else { return Err("add_lane wants a sprite".into()) };
                    let key = opt(&arg(&a, 1), "key");
                    let own = matches!(&key, Value::Str(k) if &**k == "notes");
                    let key = if key.is_null() || own { None } else { super::flx_key(&key) };
                    self.rm_sprite_call(interp, id, "remove", &[]);
                    let st = &mut self.state.strum[obj.id as usize & 1];
                    let like = own.then(|| st.extra.len() % st.keys.max(1));
                    st.extra.push(super::ExtraLane { sprite: id, key, like, at: [0.0; 3], lit: None, skin: false });
                    Ok(Some(Value::Int((st.keys + st.extra.len() - 1) as i64)))
                }
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }

    /// `shake` / `flash` / `fade` on a camera, with RM's arguments.
    pub(super) fn rm_cam_effect(&mut self, interp: &mut Interp, cam: HostRef, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        match method {
            "shake" => {
                let power = if a.is_empty() || a[0].is_null() { 0.01 } else { a[0].f() };
                let time = if a.len() < 2 || a[1].is_null() { 0.3 } else { self.rm_secs(&a[1]) };
                self.call(interp, cam, "shake", vec![Value::Float(power), Value::Float(time)])
            }
            "clear_fade" => self.call(interp, cam, "stopFade", vec![]),
            "flash" | "fade" => {
                let o = a.first().cloned().unwrap_or(Value::Null);
                let busy = match (cam.id as usize).min(2) {
                    0 => self.state.flash_left > 0.0,
                    i => self.state.flx_flashes[i].is_some(),
                };
                // `force: false` leaves a flash that's still going alone.
                let force = opt(&o, "force");
                if method == "flash" && busy && !force.is_null() && !force.truthy() {
                    return Ok(Some(Value::Null));
                }
                let default_color = if method == "flash" { "white" } else { "black" };
                let color = match opt(&o, "color") {
                    Value::Null => Value::str(default_color),
                    c => c,
                };
                let time = match opt(&o, "time") {
                    Value::Null => 1.0,
                    t => self.rm_secs(&t),
                };
                let mut args = vec![Value::Int(color_value(&color)), Value::Float(time)];
                if method == "fade" {
                    // Flixel's `fadeIn`: true fades from the colour back in.
                    let out = opt(&o, "out");
                    args.push(Value::Bool(!out.is_null() && !out.truthy()));
                    // One that's still going stays unless `force`.
                    args.push(opt(&o, "done"));
                    args.push(Value::Bool(force.truthy()));
                }
                self.call(interp, cam, method, args)
            }
            _ => Ok(None),
        }
    }

    fn rm_ns_call(&mut self, interp: &mut Interp, ns: &str, method: &str, a: Vec<Value>) -> Result<Option<Value>, String> {
        match (ns, method) {
            ("song", "seconds") => Ok(Some(Value::Float(self.rm_secs(&arg(&a, 0))))),
            ("song", "start") => {
                self.state.start_countdown = true;
                Ok(Some(Value::Null))
            }
            ("song", "finish") => {
                self.state.end_song = true;
                Ok(Some(Value::Null))
            }
            ("strum", "get") => Ok(Some(match arg(&a, 0).i() {
                i @ 0..=1 => Value::Host(HostRef { kind: K_RM_LINE, id: i as u64 }),
                _ => Value::Null,
            })),
            ("cam", "shake" | "flash" | "fade" | "clear_fade") => self.rm_cam_effect(interp, HostRef { kind: K_CAMERA, id: 0 }, method, &a),
            ("cam", "focus") => {
                let target = arg(&a, 0);
                let o = arg(&a, 1);
                let pos = match &target {
                    Value::Host(h) if h.kind == K_RM_ACTOR => self.rm_char(h.id as usize).map(|c| c.focus),
                    Value::Array(p) => {
                        let p = p.borrow();
                        Some([p.first().map(|v| v.f()).unwrap_or(0.0), p.get(1).map(|v| v.f()).unwrap_or(0.0)])
                    }
                    t => {
                        let name = t.to_string();
                        match slot_of(&name) {
                            Some(s) => self.rm_char(s).map(|c| c.focus),
                            // A camera node the stage adds.
                            None => match self.world.as_deref().and_then(|w| w.stage.rm_camera_nodes.iter().find(|n| n.name == name)).map(|n| [n.x, n.y]) {
                                Some(p) => Some(p),
                                None => return Err(format!("cam.focus: no camera node called \"{name}\" (the stage's nodes, \"player\", \"opponent\", \"spectator\", an actor or [x, y])")),
                            },
                        }
                    }
                };
                let Some([mut x, mut y]) = pos else { return Ok(Some(Value::Null)) };
                if let Value::Array(off) = opt(&o, "offset") {
                    let off = off.borrow();
                    x += off.first().map(|v| v.f()).unwrap_or(0.0);
                    y += off.get(1).map(|v| v.f()).unwrap_or(0.0);
                }
                let ease = ease_name(&opt(&o, "ease"));
                let secs = match opt(&o, "beats") {
                    // `time`: seconds (0 jumps there).
                    Value::Null if !opt(&o, "time").is_null() => Some(self.rm_secs(&opt(&o, "time"))),
                    Value::Null => None,
                    Value::Str(s) if &*s == "follow" => None,
                    b => Some(b.f() * self.state.beat_ms / 1000.0),
                };
                if let Some(w) = self.world.as_deref_mut() {
                    w.camera.focus(x, y, secs, &ease);
                    w.focus_held = opt(&o, "hold").truthy();
                }
                Ok(Some(Value::Null))
            }
            ("cam", "zoom_to") => {
                let z = arg(&a, 0).f();
                let o = arg(&a, 1);
                let secs = match opt(&o, "time") {
                    Value::Null => opt(&o, "beats").f() * self.state.beat_ms / 1000.0,
                    t => self.rm_secs(&t),
                };
                let ease = ease_name(&opt(&o, "ease"));
                // `of_stage`: times the stage's own zoom.
                let direct = !opt(&o, "of_stage").truthy();
                if !(z.is_finite() && z > 0.0) {
                    interp.warn_once(format!("cam.zoom_to({z}) ignored"));
                } else if let Some(w) = self.world.as_deref_mut() {
                    w.camera.zoom_to(z, direct, secs, &ease);
                }
                Ok(Some(Value::Null))
            }
            ("cam", "bump") => {
                let world = if a.is_empty() || a[0].is_null() { 0.015 } else { a[0].f() };
                let hud = if a.len() < 2 || a[1].is_null() { 0.03 } else { a[1].f() };
                if let Some(w) = self.world.as_deref_mut() {
                    w.camera.bop_multiplier += world;
                    w.camera.hud_zoom += hud;
                }
                Ok(Some(Value::Null))
            }
            ("cam", "lock") => {
                if let Some(w) = self.world.as_deref_mut() {
                    w.cam_locked = a.first().map_or(true, |v| v.truthy());
                }
                Ok(Some(Value::Null))
            }
            ("cam", "bop") => {
                let o = arg(&a, 0);
                if let Some(w) = self.world.as_deref_mut() {
                    let c = &mut w.camera;
                    if let Value::Int(_) | Value::Float(_) = opt(&o, "every") {
                        c.zoom_rate = opt(&o, "every").f();
                    }
                    if let Value::Int(_) | Value::Float(_) = opt(&o, "world") {
                        c.bop_intensity = 1.0 + opt(&o, "world").f();
                    }
                    if let Value::Int(_) | Value::Float(_) = opt(&o, "hud") {
                        c.hud_zoom_intensity = opt(&o, "hud").f();
                    }
                }
                Ok(Some(Value::Null))
            }
            ("sprite", "load") => {
                let path = arg(&a, 0).to_string();
                let o = arg(&a, 1);
                let kind = self.picture_kind(&path);
                let path = if arg(&a, 0).is_null() { "" } else { path.as_str() };
                let s = self.make_sprite(interp, opt(&o, "x").f(), opt(&o, "y").f(), kind, path);
                Ok(Some(match s {
                    Value::Host(h) if h.kind == K_SPRITE => Value::Host(HostRef { kind: K_RM_SPRITE, id: h.id }),
                    other => other,
                }))
            }
            ("sprite", "solid") => {
                let o = arg(&a, 3);
                let s = self.make_sprite(interp, opt(&o, "x").f(), opt(&o, "y").f(), "", "");
                let Value::Host(h) = s else { return Ok(Some(s)) };
                let color = match a.get(2) {
                    Some(c) => Value::Int(color_value(c)),
                    None => Value::Int(0xFFFF_FFFF),
                };
                self.sprite_call(interp, h.id, "makeGraphic", &[arg(&a, 0), arg(&a, 1), color]);
                Ok(Some(Value::Host(HostRef { kind: K_RM_SPRITE, id: h.id })))
            }
            ("text", "new") => {
                let o = arg(&a, 1);
                let size = match opt(&o, "size") {
                    Value::Null => 16.0,
                    v => v.f(),
                };
                let t = self.new_text(opt(&o, "x").f(), opt(&o, "y").f(), opt(&o, "width").f(), if arg(&a, 0).is_null() { String::new() } else { arg(&a, 0).to_string() }, size);
                let Value::Host(h) = t else { return Ok(Some(t)) };
                if let Value::Object(fields) = &o {
                    for (k, v) in fields.borrow().iter() {
                        if !matches!(&**k, "x" | "y" | "width" | "size") {
                            self.rm_text_set(h.id, k, v);
                        }
                    }
                }
                Ok(Some(Value::Host(HostRef { kind: K_RM_TEXT, id: h.id })))
            }
            ("stage", "add" | "remove") => {
                if method == "add" {
                    let (o, over) = (arg(&a, 1), opt(&arg(&a, 1), "over_hud").truthy());
                    if opt(&o, "back").truthy() {
                        if let (Value::Host(HostRef { kind: K_RM_SPRITE, id }), Some(w)) = (arg(&a, 0), self.world.as_deref_mut()) {
                            w.layer_back(id as usize);
                        }
                    } else {
                        self.rm_layer(interp, &arg(&a, 0), &opt(&o, "front"), over);
                    }
                }
                self.rm_show(&arg(&a, 0), false, method == "add");
                if method == "add" && opt(&arg(&a, 1), "events").truthy() {
                    self.actor_joins(interp, &arg(&a, 0));
                }
                Ok(Some(Value::Null))
            }
            // A slot's camera offset on this stage (added to the actor's middle).
            ("stage", "camera_offset") => {
                let o = slot_of(&arg(&a, 0).to_string()).and_then(|s| self.rm_char(s)).map(|c| c.slot_cam).unwrap_or([0.0; 2]);
                Ok(Some(Value::array(vec![Value::Float(o[0]), Value::Float(o[1])])))
            }
            ("stage", "set_camera_offset") => {
                let (x, y) = match arg(&a, 1) {
                    Value::Array(l) => (l.borrow().first().map_or(0.0, |v| v.f()), l.borrow().get(1).map_or(0.0, |v| v.f())),
                    _ => return Ok(Some(Value::Null)),
                };
                if let Some(c) = slot_of(&arg(&a, 0).to_string()).and_then(|s| self.rm_char(s)) {
                    let was = std::mem::replace(&mut c.slot_cam, [x, y]);
                    c.focus[0] += x - was[0];
                    c.focus[1] += y - was[1];
                }
                Ok(Some(Value::Null))
            }
            ("stage", "get") => {
                let name = arg(&a, 0).to_string();
                if let Some(v) = self.state.rm_named.get(&name) {
                    return Ok(Some(v.clone()));
                }
                let i = self.world.as_deref().and_then(|w| w.props.iter().position(|p| p.name == name));
                Ok(Some(i.map_or(Value::Null, |i| Value::Host(HostRef { kind: K_RM_SPRITE, id: i as u64 }))))
            }
            ("hud", "add") => {
                self.rm_show(&arg(&a, 0), true, true);
                Ok(Some(Value::Null))
            }
            ("input", "pressed" | "just_pressed" | "released") => {
                let name = arg(&a, 0).to_string();
                let Some(c) = control_name(&name) else { return Err(format!("input.{method}: no control called \"{name}\" (left, down, up, right, accept, back, pause, reset)")) };
                let st = &*self.state;
                let set = match method {
                    "pressed" => &st.keys_down,
                    "just_pressed" => &st.keys_pressed,
                    _ => &st.keys_released,
                };
                let on = super::CONTROL_KEYS.with(|b| b.borrow().iter().find(|(n, _)| *n == c).is_some_and(|(_, keys)| keys.iter().any(|k| set.contains(k))));
                Ok(Some(Value::Bool(on)))
            }
            ("input", "key" | "key_just") => {
                let name = arg(&a, 0).to_string();
                // A key that doesn't exist is never down (a script may ask for a letter of a text).
                let Some(k) = super::flx_key(&Value::str(&name)) else {
                    interp.warn_once(format!("input.{method}: no key called \"{name}\""));
                    return Ok(Some(Value::Bool(false)));
                };
                let set = if method == "key" { &self.state.keys_down } else { &self.state.keys_pressed };
                Ok(Some(Value::Bool(set.contains(&k))))
            }
            ("save", "get") => {
                let (_, data) = self.rm_save();
                // (A list or a map comes as the script's own, a copy.)
                let v = data.field(&arg(&a, 0).to_string()).filter(|v| !v.is_null()).unwrap_or_else(|| arg(&a, 1));
                Ok(Some(funkin_script::tape::native(&v)))
            }
            ("save", "set" | "remove") => {
                let (_, data) = self.rm_save();
                let key = arg(&a, 0).to_string();
                if method == "set" {
                    data.set_field(&key, arg(&a, 1));
                } else if let Value::Object(o) = &data {
                    o.borrow_mut().retain(|(k, _)| **k != *key);
                }
                Ok(Some(Value::Null))
            }
            ("save", "flush") => {
                let (owner, data) = self.rm_save();
                Ok(Some(Value::Bool(mod_saves::flush(&owner, "", "rm", &data))))
            }
            ("shared", "get") => Ok(Some(self.state.rm_shared.field(&arg(&a, 0).to_string()).unwrap_or_else(|| arg(&a, 1)))),
            ("shared", "has") => Ok(Some(Value::Bool(self.state.rm_shared.field(&arg(&a, 0).to_string()).is_some()))),
            ("shared", "set") => {
                if !matches!(self.state.rm_shared, Value::Object(_)) {
                    self.state.rm_shared = Value::object(vec![]);
                }
                self.state.rm_shared.set_field(&arg(&a, 0).to_string(), arg(&a, 1));
                Ok(Some(Value::Null))
            }
            ("tween", "to") => {
                let target = arg(&a, 0);
                let fields = arg(&a, 1);
                let secs = self.rm_secs(&arg(&a, 2));
                let o = arg(&a, 3);
                self.rm_tween_to(interp, &target, &fields, secs, &o).map(Some)
            }
            ("tween", "number") => {
                let secs = self.rm_secs(&arg(&a, 2));
                let opts = self.rm_tween_opts(&arg(&a, 4));
                self.class_call(interp, "FlxTween", "num", vec![arg(&a, 0), arg(&a, 1), Value::Float(secs), opts, arg(&a, 3)])
            }
            ("tween", "stop") if matches!(arg(&a, 0), Value::Str(_) | Value::Null) => {
                // By name; nothing of that name is running: nothing to stop.
                for t in self.state.rm_named_tweens.remove(&arg(&a, 0).to_string()).unwrap_or_default() {
                    if !t.is_null() {
                        interp.call_method(self, &t, "cancel", vec![])?;
                    }
                }
                Ok(Some(Value::Null))
            }
            ("tween", "stop") => {
                let t = self.rm_target(interp, &arg(&a, 0));
                let mut args = vec![t];
                if let Value::Array(f) = arg(&a, 1) {
                    let names: Vec<Value> = f.borrow().iter().map(|n| Value::str(&rm_field_to_flx(&n.to_string()))).collect();
                    args.push(Value::array(names));
                }
                self.class_call(interp, "FlxTween", "cancelTweensOf", args)
            }
            ("timer", "after" | "every") => {
                let secs = self.rm_secs(&arg(&a, 0));
                let (count, f) = if method == "after" { (1, arg(&a, 1)) } else { (arg(&a, 1).i().max(0), arg(&a, 2)) };
                let n = Rc::new(Cell::new(0i64));
                let every = method == "every";
                let cb = Value::native(move |interp, host, _, _| {
                    let i = n.get();
                    n.set(i + 1);
                    let args = if every { vec![Value::Int(i)] } else { vec![] };
                    interp.call(host, &f, args)
                });
                let t = self.construct(interp, "FlxTimer", vec![])?;
                // A named timer replaces the running one of that name.
                let name = opt(&arg(&a, if every { 3 } else { 2 }), "name");
                if !name.is_null() {
                    if let Some(old) = self.state.rm_named_timers.insert(name.to_string(), t.clone()) {
                        let _ = interp.call_method(self, &old, "cancel", vec![]);
                    }
                }
                interp.call_method(self, &t, "start", vec![Value::Float(secs), cb, Value::Int(count)])?;
                Ok(Some(t))
            }
            ("timer", "stop") => {
                let t = match arg(&a, 0) {
                    Value::Str(n) => self.state.rm_named_timers.remove(&*n),
                    Value::Null => None,
                    t => Some(t),
                };
                if let Some(t) = t {
                    interp.call_method(self, &t, "cancel", vec![])?;
                }
                Ok(Some(Value::Null))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn rm_tween_opts(&mut self, o: &Value) -> Value {
        let ease = ease_name(&opt(o, "ease"));
        // `FlxEase.quadOut` is its name in the host too.
        let ease_fn = if ease == "instant" { Value::Null } else { Value::str(&ease) };
        let mut f = vec![("ease", ease_fn)];
        if let Value::Float(_) | Value::Int(_) | Value::Object(_) = opt(o, "delay") {
            f.push(("startDelay", Value::Float(self.rm_secs(&opt(o, "delay")))));
        }
        let done = opt(o, "done");
        if !done.is_null() {
            f.push(("onComplete", done));
        }
        // Each frame, with the tween.
        let step = opt(o, "step");
        if !step.is_null() {
            f.push(("onUpdate", step));
        }
        Value::object(f)
    }

    fn rm_tween_to(&mut self, interp: &mut Interp, target: &Value, fields: &Value, secs: f64, o: &Value) -> Result<Value, String> {
        let opts = self.rm_tween_opts(o);
        let engine = self.rm_target(interp, target);
        let Value::Object(map) = fields else { return Err("tween.to: the second value must be a map of fields, like #{ x: 100.0 }".into()) };
        let actor = match target {
            Value::Host(h) if h.kind == K_RM_ACTOR => Some(h.id as usize),
            _ => None,
        };
        let mut plain: Vec<(String, Value)> = Vec::new();
        let mut color: Option<Value> = None;
        let mut scale: Option<f64> = None;
        let mut zoom_tween: Option<Value> = None;
        // `scale_x`, `offset_y`, ...: one side of the engine's own point.
        let mut points: Vec<(&'static str, Vec<(&'static str, Value)>)> = Vec::new();
        for (k, v) in map.borrow().iter() {
            let k: &str = k;
            match (k, actor) {
                // The world camera's zoom: through `cam.world.zoom` (the engine
                // camera's own zoom field is the V-Slice one scripts can't move).
                ("zoom", _) if matches!(target, Value::Host(h) if h.kind == K_RM_CAM && h.id == 0) => {
                    let from = self.world.as_deref().map(|w| w.camera.zoom()).unwrap_or(1.0);
                    let cam = target.clone();
                    let cb = Value::native(move |interp, host, _, args| {
                        interp.set(host, &cam, "zoom", args.first().cloned().unwrap_or(Value::Null))?;
                        Ok(Value::Null)
                    });
                    zoom_tween = self.class_call(interp, "FlxTween", "num", vec![Value::Float(from), Value::Float(v.f()), Value::Float(secs), opts.clone(), cb])?;
                }
                ("color", _) => color = Some(v.clone()),
                ("scale", Some(_)) => scale = Some(v.f()),
                ("scale" | "parallax", None) => {
                    let (x, y) = match v {
                        Value::Array(l) => (l.borrow().first().cloned().unwrap_or_default(), l.borrow().get(1).cloned().unwrap_or_default()),
                        n => (n.clone(), n.clone()),
                    };
                    points.push((if k == "scale" { "scale" } else { "scrollFactor" }, vec![("x", x), ("y", y)]));
                }
                // The stage spot, as far from the sprite's top-left as it is now.
                ("spot_x" | "spot_y", Some(s)) => {
                    let i = usize::from(k == "spot_y");
                    let at = self.rm_char(s).map_or(0.0, |c| if i == 0 { c.actor.x } else { c.actor.y } as f64);
                    let d = self.rm_feet(s).map_or(0.0, |f| f[i]) - crate::psych::SLOT_SHIFT[s][i] - at;
                    plain.push((["x", "y"][i].into(), Value::Float(v.f() - d)));
                }
                (k, _) if super::api_more::point_field(k).is_some() => {
                    let Some((p, axis)) = super::api_more::point_field(k) else { continue };
                    match points.iter_mut().find(|(q, _)| *q == p) {
                        Some((_, l)) => l.push((axis, v.clone())),
                        None => points.push((p, vec![(axis, v.clone())])),
                    }
                }
                // Feet → the sprite's top-left, which the tween moves.
                ("x", Some(s)) => {
                    let d = self.rm_feet(s).map(|f| f[0]).unwrap_or(0.0) - self.rm_char(s).map(|c| c.actor.x as f64).unwrap_or(0.0);
                    plain.push(("x".into(), Value::Float(v.f() - d)));
                }
                ("y", Some(s)) => {
                    let d = self.rm_feet(s).map(|f| f[1]).unwrap_or(0.0) - self.rm_char(s).map(|c| c.actor.y as f64).unwrap_or(0.0);
                    plain.push(("y".into(), Value::Float(v.f() - d)));
                }
                ("left" | "top", Some(s)) => {
                    let i = (k == "top") as usize;
                    let at = self.rm_char(s).map_or(0.0, |c| [c.actor.x, c.actor.y][i] as f64);
                    let d = self.rm_box(s).map_or(0.0, |b| b[i]) - at;
                    plain.push((["x", "y"][i].into(), Value::Float(v.f() - d)));
                }
                _ => {
                    let k = match &engine {
                        Value::Host(h) if h.kind == super::K_SHADER => self.shader_tween_field(h.id, k),
                        // (A character a script spawned is placed by its corner.)
                        Value::Host(h) if h.kind == K_SPRITE && k == "left" => "x".to_owned(),
                        Value::Host(h) if h.kind == K_SPRITE && k == "top" => "y".to_owned(),
                        _ => rm_field_to_flx(k),
                    };
                    plain.push((k, v.clone()));
                }
            }
        }
        // A named tween replaces the running one of that name.
        let name = match opt(o, "name") {
            Value::Null => None,
            n => Some(n.to_string()),
        };
        if let Some(old) = name.as_ref().and_then(|n| self.state.rm_named_tweens.remove(n)) {
            for t in old {
                if !t.is_null() {
                    let _ = interp.call_method(self, &t, "cancel", vec![]);
                }
            }
        }
        let mut made: Vec<Value> = zoom_tween.into_iter().collect();
        // Several engine tweens can make up this one: only the first says it's done.
        let quiet = Value::object(["ease", "startDelay"].into_iter().filter_map(|k| Some((k, opts.field(k)?))).collect());
        let next = |made: &[Value]| if made.is_empty() { opts.clone() } else { quiet.clone() };
        for (p, values) in points {
            let pt = interp.get(self, &engine, p)?;
            let o = next(&made);
            made.push(self.class_call(interp, "FlxTween", "tween", vec![pt, Value::object(values), Value::Float(secs), o])?.unwrap_or(Value::Null));
        }
        if !plain.is_empty() {
            let values = Value::object(plain.iter().map(|(k, v)| (k.as_str(), v.clone())).collect());
            made.push(self.class_call(interp, "FlxTween", "tween", vec![engine.clone(), values, Value::Float(secs), next(&made)])?.unwrap_or(Value::Null));
        }
        if let Some(c) = color {
            let from = interp.get(self, &engine, "color").unwrap_or(Value::Int(0xFFFF_FFFF));
            made.push(self.class_call(interp, "FlxTween", "color", vec![engine.clone(), Value::Float(secs), from, Value::Int(color_value(&c)), next(&made)])?.unwrap_or(Value::Null));
        }
        if let (Some(s), Some(slot)) = (scale, actor) {
            let base = self.rm_char(slot).map(|c| c.data_scale).unwrap_or(1.0);
            let sc = interp.get(self, &engine, "scale")?;
            let values = Value::object(vec![("x", Value::Float(s * base)), ("y", Value::Float(s * base))]);
            made.push(self.class_call(interp, "FlxTween", "tween", vec![sc, values, Value::Float(secs), next(&made)])?.unwrap_or(Value::Null));
        }
        // `from`: where each field starts, once the delay is over.
        if let Value::Object(from) = opt(o, "from") {
            for (k, v) in from.borrow().iter() {
                let k = rm_field_to_flx(k);
                for t in &made {
                    if let Value::Host(h) = t {
                        self.tween_from(h.id, &k, v.f());
                    }
                }
            }
        }
        let last = made.last().cloned().unwrap_or(Value::Null);
        if let Some(n) = name {
            self.state.rm_named_tweens.insert(n, made);
        }
        Ok(last)
    }
}

/// RM field names the engine's objects know by their Flixel names.
fn rm_field_to_flx(k: &str) -> String {
    match k {
        "flip" => "flipX".into(),
        "flip_y" => "flipY".into(),
        "notes_follow" => "notesFollowStrums".into(),
        "speed" => "scrollSpeed".into(),
        k => k.into(),
    }
}

/// The script events RM blocks are named for, from the host's hook names.
pub(super) fn event_for_hook(hook: &str) -> Option<&'static str> {
    Some(match hook {
        "onBeatHit" => "beat",
        "onStepHit" => "step",
        "onCountdownStart" => "countdown",
        "onCountdownStep" | "onCountdownEnd" => "countdown_tick",
        "onNoteHoldTick" => "hold_tick",
        "onCameraFocus" => "camera_move",
        "onSongStart" => "song_start",
        "onNoteIncoming" => "note_spawn",
        "onNoteHit" => "note_hit",
        "onNoteMiss" => "note_miss",
        "onNoteHoldMiss" => "hold_miss",
        "onNoteGhostMiss" => "press_miss",
        "onNoteHoldDrop" => "hold_drop",
        "onSongEvent" => "event",
        "onGameOver" => "game_over",
        "onPause" => "pause",
        "onResume" => "resume",
        "onSongEnd" => "song_end",
        "rmRetry" => "retry",
        "rmKeyPress" => "key_press",
        "rmKeyRelease" => "key_release",
        "rmGhostTap" => "ghost_tap",
        "rmUnload" => "unload",
        "onUpdate" => "update",
        "onCapsuleSelected" => "song_select",
        _ => return None,
    })
}

/// The RM event object for a host event: RM's field names, plus `cancel()`
/// and `stop()` that act on the host's event (so the engine sees them).
pub(super) fn rm_event(event: &str, host_ev: &Value) -> Value {
    let f = |n: &str| host_ev.field(n).unwrap_or(Value::Null);
    let mut fields: Vec<(&str, Value)> = Vec::new();
    if !event.is_empty() {
        fields.push(("event", Value::str(event)));
    }
    if !f("healthChange").is_null() {
        fields.push(("health_change", f("healthChange")));
    }
    if matches!(event, "note_hit" | "note_miss" | "press_miss" | "hold_drop") {
        fields.push(("no_anim", super::api_base::no_anim(host_ev)));
    }
    match event {
        "beat" => fields.push(("beat", f("beat"))),
        "step" => fields.push(("step", f("step"))),
        "bar" => fields.push(("bar", Value::Int(f("beat").i().div_euclid(4)))),
        "update" => fields.push(("dt", f("elapsed"))),
        // 0-3 for three, two, one, go; 4 as the song starts.
        "countdown_tick" => {
            let word = f("step").to_string();
            let tick = ["THREE", "TWO", "ONE", "GO", "AFTER"].iter().position(|w| *w == word);
            fields.push(("tick", tick.map_or(Value::Null, |t| Value::Int(t as i64))));
        }
        "camera_move" => fields.push(("target", f("target"))),
        // The song picked out in Freeplay's list (none on Random).
        "song_select" => {
            let d = f("capsule").field("freeplayData").unwrap_or(Value::Null);
            fields.push(("song", d.field("songId").unwrap_or(Value::Null)));
            fields.push(("week", d.field("levelId").unwrap_or(Value::Null)));
            fields.push(("difficulty", f("difficultyId")));
            fields.push(("variation", f("variationId")));
        }
        "note_hit" | "note_miss" | "note_spawn" | "hold_drop" | "hold_tick" | "hold_miss" => {
            let must = f("mustHit");
            let side = if must.is_null() { 0 } else { u64::from(!must.truthy()) };
            let lane = match f("dir") {
                Value::Null => host_ev.field("note").and_then(|n| n.field("direction")).unwrap_or(Value::Int(0)),
                d => d,
            };
            let kind = match f("kind") {
                Value::Str(s) if s.is_empty() => Value::Null,
                k => k,
            };
            let note = Value::object(vec![
                ("lane", lane),
                ("strumline", Value::Host(HostRef { kind: K_RM_LINE, id: side })),
                ("actor", Value::Host(HostRef { kind: K_RM_ACTOR, id: side })),
                ("kind", kind),
                ("player", Value::Bool(side == 0)),
                ("engine", f("note")),
            ]);
            fields.push(("note", note));
            fields.push(("rating", f("judgement")));
        }
        "press_miss" | "ghost_tap" | "key_press" | "key_release" => {
            fields.push(("lane", f("dir")));
        }
        "event" => {
            let data = f("eventData");
            let value = data.field("value").filter(|v| !v.is_null()).unwrap_or_else(|| Value::object(vec![]));
            // A converted event tells the mod's scripts what it was called there.
            let was = value.field("as").filter(|w| w.field("name").is_some());
            let name = was.as_ref().and_then(|w| w.field("name")).or_else(|| data.field("eventKind")).or_else(|| data.field("kind"));
            fields.push(("name", name.unwrap_or(Value::Null)));
            fields.push(("params", was.unwrap_or(value)));
            fields.push(("time", Value::Float(data.field("time").map(|t| t.f() / 1000.0).unwrap_or(0.0))));
        }
        _ => {}
    }
    let h1 = host_ev.clone();
    let h2 = host_ev.clone();
    let h3 = host_ev.clone();
    fields.push((
        "cancel",
        Value::native(move |_, _, this, _| {
            h1.set_field("eventCanceled", Value::Bool(true));
            if let Some(t) = this {
                t.set_field("cancelled", Value::Bool(true));
            }
            Ok(Value::Null)
        }),
    ));
    fields.push((
        "stop",
        Value::native(move |_, _, _, _| {
            h2.set_field("shouldPropagate", Value::Bool(false));
            Ok(Value::Null)
        }),
    ));
    fields.push(("cancelled", Value::Bool(h3.field("eventCanceled").is_some_and(|c| c.truthy()))));
    Value::object(fields)
}

/// The mod whose files come first in `song`: its own, if it keeps to its own
/// songs (as Psych looks in the song's mod before any other).
pub fn first_mod_of(song: &str) -> Option<std::path::PathBuf> {
    let owner = funkin_core::vfs::mods().into_iter().rev().find(|m| m.join("songs").join(song).join("song.json").is_file())?;
    (!runs_in_song_of(&owner, None)).then_some(owner)
}

/// Whether the mod in `m` runs its scripts in a song of the mod in `owner`.
/// `"scripts_run_in": "own_songs"` in its `mod.json` (Psych mods, unless their
/// `pack.json` says `runsGlobally`) keeps them out of other mods' songs and the game's.
fn runs_in_song_of(m: &std::path::Path, owner: Option<&std::path::Path>) -> bool {
    let own = || {
        let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(m.join("mod.json")).ok()?).ok()?;
        Some(j.get("scripts_run_in")?.as_str()? == "own_songs")
    };
    owner == Some(m) || !own().unwrap_or(false)
}

/// Where a mod keeps plain RM scripts for this song (docs/mixtape-api-spec.md 4.0):
/// `scripts/*.tape` (every song), `songs/<song>/*.tape`,
/// `songs/<song>/<difficulty>/*.tape`, `stages/<stage>/*.tape`.
/// A `.tape` with a `class` in it is an engine-class script, not one of these.
pub(super) fn module_files(root: &std::path::Path, song: &str, variation: &str, difficulty: &str, stage: &str) -> Vec<std::path::PathBuf> {
    let mut out = game_files(root, song, variation, stage);
    // The song's chart, to see which events and note kinds it uses.
    let chart: String = funkin_core::vfs::mods().iter().rev().find_map(|m| std::fs::read_to_string(m.join("songs").join(song).join("song.json")).ok()).unwrap_or_default();
    let used = |name: &str| chart.contains(&format!("\"{name}\""));
    let mods = funkin_core::vfs::mods();
    let owner = mods.iter().rev().find(|m| m.join("songs").join(song).join("song.json").is_file()).cloned();
    for m in mods.iter().filter(|m| runs_in_song_of(m, owner.as_deref())) {
        let mut dirs = vec![m.join("shared").join("scripts"), m.join("scripts"), m.join("songs").join(song), m.join("songs").join(song).join(difficulty), m.join("stages").join(stage)];
        // `events/<name>/` and `notes/<kind>/`: only in songs whose chart uses them.
        for group in ["events", "notes"] {
            let Ok(rd) = std::fs::read_dir(m.join(group)) else { continue };
            let mut names: Vec<_> = rd.flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            dirs.extend(names.into_iter().filter(|n| used(n)).map(|n| m.join(group).join(n)));
        }
        for d in dirs {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "tape")).collect();
            files.sort();
            for p in files {
                if std::fs::read_to_string(&p).is_ok_and(|s| is_plain_script(&s) && super::api_menu::made_for(&s).is_none()) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// A folder's plain scripts, by name.
fn plain_in(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "tape")).collect();
    files.sort();
    files.retain(|p| std::fs::read_to_string(p).is_ok_and(|s| is_plain_script(&s)));
    files
}

/// The game's own plain scripts in `<group>/<id>/`, less those a mod has its
/// own file for. None if a mod has the whole thing (`data`) itself.
fn game_dir(root: &std::path::Path, group: &str, id: &str, data: &str) -> Vec<std::path::PathBuf> {
    let mods = funkin_core::vfs::mods();
    let rel = std::path::Path::new(group).join(id);
    if id.is_empty() || (!data.is_empty() && mods.iter().any(|m| m.join(&rel).join(data).is_file())) {
        return vec![];
    }
    let mut files = plain_in(&root.join(&rel));
    files.retain(|p| p.file_name().is_none_or(|n| !mods.iter().any(|m| m.join(&rel).join(n).is_file())));
    files
}

/// The note kinds a script adds (`note.define("mom", ..)`).
pub(super) fn defined_kinds(src: &str) -> Vec<&str> {
    src.split("note.define(\"").skip(1).filter_map(|s| s.split('"').next()).collect()
}

/// The game's scripts for this song: its note kinds', its stage's, its own.
/// `<song>-<variation>.tape` is that variation's, in place of `<song>.tape`.
fn game_files(root: &std::path::Path, song: &str, variation: &str, stage: &str) -> Vec<std::path::PathBuf> {
    let mods = funkin_core::vfs::mods();
    let mut out = vec![];
    let chart: String = mods.iter().rev().map(|m| m.as_path()).chain([root]).find_map(|m| std::fs::read_to_string(m.join("songs").join(song).join("song.json")).ok()).unwrap_or_default();
    let mut kinds: Vec<String> = std::fs::read_dir(root.join("notes")).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    kinds.sort();
    for k in kinds {
        let files = game_dir(root, "notes", &k, "");
        out.extend(files.into_iter().filter(|p| std::fs::read_to_string(p).is_ok_and(|s| defined_kinds(&s).iter().any(|k| chart.contains(&format!("\"{k}\""))))));
    }
    out.extend(game_dir(root, "stages", stage, "stage.json"));
    let mut own = game_dir(root, "songs", song, "song.json");
    let is = |p: &std::path::PathBuf, name: &str| p.file_stem().is_some_and(|s| *s == *name);
    let theirs = format!("{song}-{variation}");
    if own.iter().any(|p| is(p, &theirs)) {
        own.retain(|p| is(p, &theirs));
    } else {
        own.retain(|p| !p.file_stem().is_some_and(|s| s.to_string_lossy().starts_with(&format!("{song}-"))));
    }
    out.extend(own);
    out
}

/// A script `scripts.load` can start: `shared/scripts/added/<name>.tape`,
/// where nothing runs it by itself, else any script by its path in the mod.
pub(super) fn added_file(name: &str) -> Option<std::path::PathBuf> {
    let name = name.trim_end_matches(".tape");
    if name.split(['/', '\\']).any(|p| p == ".." || p.contains(':')) {
        return None;
    }
    funkin_core::vfs::mods().iter().rev().find_map(|m| [m.join("shared/scripts/added").join(format!("{name}.tape")), m.join(format!("{name}.tape"))].into_iter().find(|p| p.is_file()))
}

/// A character's plain RM scripts: `characters/<id>/*.tape` in each mod.
pub(super) fn character_files(root: &std::path::Path, id: &str) -> Vec<std::path::PathBuf> {
    let mut out = game_dir(root, "characters", id, "character.json");
    for m in funkin_core::vfs::mods() {
        let Ok(rd) = std::fs::read_dir(m.join("characters").join(id)) else { continue };
        let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "tape")).collect();
        files.sort();
        out.extend(files.into_iter().filter(|p| std::fs::read_to_string(p).is_ok_and(|s| is_plain_script(&s))));
    }
    out
}

/// A character script's source with `self` bound to its slot's actor (on
/// the first line, so line numbers stay the same).
pub(super) fn with_self(src: &str, slot: usize) -> String {
    // `__self` is Mixtape's `compiler::SELF_GLOBAL`.
    format!("let __self = find(\"{}\"); {src}", SLOTS[slot])
}

/// A script with no `class`: a plain RM script of `on`/`after` blocks.
pub(crate) fn is_plain_script(src: &str) -> bool {
    !src.lines().any(|l| {
        let t = l.trim_start();
        t.starts_with("class ") || t.starts_with("pub class ")
    })
}

/// The loaded RM scripts of a song.
#[derive(Default)]
pub struct RmScripts {
    pub list: Vec<Rc<ModuleScript>>,
    /// The story menu's: each week's id and its script.
    pub weeks: Vec<(String, Rc<ModuleScript>)>,
    /// The backing card is the engine's own, not a script class.
    pub card_is_plain: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psych_field_paths() {
        assert_eq!(psych_field("scale.x", false), "scale_x");
        assert_eq!(psych_field("letters[0].scale.x", false), "letters[0].scale_x");
        assert_eq!(psych_field("letters[0].alpha", true), "letters[0].alpha");
    }

    #[test]
    fn a_psych_mods_scripts_stay_in_its_own_songs() {
        let dir = std::env::temp_dir().join(format!("rm-own-songs-{}", std::process::id()));
        let (a, b) = (dir.join("a"), dir.join("b"));
        for (m, text) in [(&a, r#"{ "scripts_run_in": "own_songs" }"#), (&b, r#"{ "id": "b" }"#)] {
            std::fs::create_dir_all(m).unwrap();
            std::fs::write(m.join("mod.json"), text).unwrap();
        }
        assert!(runs_in_song_of(&a, Some(&a)));
        assert!(!runs_in_song_of(&a, Some(&b)));
        assert!(!runs_in_song_of(&a, None));
        // Any other mod's scripts run everywhere.
        assert!(runs_in_song_of(&b, Some(&a)) && runs_in_song_of(&b, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn eases_map_to_engine_names() {
        assert_eq!(ease_name(&Value::str("quad_out")), "quadOut");
        assert_eq!(ease_name(&Value::str("sine_in_out")), "sineInOut");
        assert_eq!(ease_name(&Value::str("quadOut")), "quadOut");
        assert_eq!(ease_name(&Value::str("nonsense")), "linear");
        assert_eq!(ease_name(&Value::Null), "linear");
    }

    #[test]
    fn plain_scripts_are_told_apart() {
        assert!(is_plain_script("on beat(e) { cam.bump(); }"));
        assert!(!is_plain_script("use funkin::play::song::Song;\nclass X: Song {}"));
    }

    /// Every `native` name in the manifest that belongs to a namespace this
    /// file serves is in its tables. (Fields and methods on objects are
    /// checked by name against this file's source.)
    #[test]
    fn manifest_names_are_served() {
        // The engine side's other halves.
        let src = [include_str!("api_bind.rs"), include_str!("api_more.rs"), include_str!("api_native.rs"), include_str!("api_scene.rs"), include_str!("api_base.rs"), include_str!("api_menu.rs"), include_str!("../scripting.rs")].concat();
        let mut missing = vec![];
        for (name, ns, it) in ::mixtape_api::entries() {
            if it.status != "native" || it.kind == "event" {
                continue;
            }
            let quoted = format!("\"{}\"", it.name);
            // `print` and the like come from Mixtape itself.
            let language = ns.namespace.is_empty() && matches!(it.name.as_str(), "print");
            let full = format!("\"{}.{}\"", ns.namespace, it.name);
            let served = language || ns.namespace == "ease" || src.contains(&quoted) || src.contains(&full);
            // A namespace's own function: some line answers `("tween", "stop")`.
            // (Its name alone proves little: sounds have a `stop` too.)
            let called = it.kind != "fn"
                || it.on.is_some()
                || ns.namespace.is_empty()
                || src.contains(&full)
                || src.lines().any(|l| l.split_once(&format!("(\"{}\", ", ns.namespace)).is_some_and(|(_, rest)| rest.contains(&quoted)));
            if !served || !called {
                missing.push(name);
            }
        }
        assert!(missing.is_empty(), "marked native but not served by the engine: {}", missing.join(", "));
    }
}
