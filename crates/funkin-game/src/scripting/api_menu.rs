//! The Mixtape API outside a song: scripts for a dialogue's box, speaker or
//! conversation, a week, a playable character, Freeplay's DJ and its backing
//! card (`dialogue`, `dj`, `card`, `freeplay`).
//!
//! Such a script says what it's for at its top (`//! week: weekend1`), and
//! only the screen that wants it runs it. The engine's own part of an event
//! runs after the script's `on` blocks, unless one cancels it, and before its
//! `after` blocks.

use std::rc::Rc;

use funkin_script::{Host, HostRef, Interp, ModuleScript, Value};

use super::api_bind::{self, opt};
use super::fdj_host::{K_FDJ, K_FLXSOUND};
use super::{arg, event, Ctx, HostState, Scripts, K_CONV, K_DBOX, K_MARQUEE, K_TEXT};
use crate::assets::Assets;
use crate::audio::Audio;
use crate::dialogue::{self, Who};
use crate::gfx::Gfx;
use crate::world::World;

/// What a menu script can be for.
const KINDS: [&str; 7] = ["dialogue-box", "dialogue-speaker", "dialogue", "week", "player", "freeplay-dj", "freeplay-card"];

/// `//! week: weekend1` at a script's top: ("week", "weekend1").
pub(crate) fn made_for(src: &str) -> Option<(&str, &str)> {
    src.lines().map(str::trim).take_while(|l| l.is_empty() || l.starts_with("//")).find_map(|l| {
        let (what, id) = l.strip_prefix("//!")?.split_once(':')?;
        KINDS.contains(&what.trim()).then(|| (what.trim(), id.trim()))
    })
}

/// A menu script's file.
#[derive(Clone)]
pub(crate) struct MenuFile {
    what: String,
    pub id: String,
    src: String,
    file: String,
    from_mod: bool,
}

/// Every menu script there is; a mod's before the game's for the same thing.
fn menu_files(assets: &Assets) -> Vec<MenuFile> {
    let mut out: Vec<MenuFile> = vec![];
    let mut add = |path: &std::path::Path| {
        let Ok(src) = funkin_core::vfs::read_to_string(path) else { return };
        let Some((what, id)) = made_for(&src).filter(|_| api_bind::is_plain_script(&src)) else { return };
        let (what, id) = (what.to_owned(), id.to_owned());
        out.push(MenuFile { what, id, src, file: path.display().to_string(), from_mod: funkin_core::vfs::from_mod(path).is_some() });
    };
    let mut stack = vec![assets.root().join("shared").join("scripts")];
    while let Some(dir) = stack.pop() {
        for e in funkin_core::vfs::read_dir(&dir).unwrap_or_default() {
            if e.is_dir {
                stack.push(e.path);
            } else if e.name.ends_with(".tape") {
                add(&e.path);
            }
        }
    }
    for p in super::mod_loose_scripts() {
        add(&p);
    }
    out.sort_by_key(|m| !m.from_mod);
    out
}

/// The scripts of one kind, one for each id.
fn files_for(assets: &Assets, what: &str) -> Vec<MenuFile> {
    let mut out: Vec<MenuFile> = vec![];
    for m in menu_files(assets).into_iter().filter(|m| m.what == what) {
        if !out.iter().any(|o| o.id == m.id) {
            out.push(m);
        }
    }
    out
}

/// The API's names, before a menu's scripts load.
pub(super) fn set_names(interp: &mut Interp, ctx: &mut Ctx) {
    for (name, v) in api_bind::builtins() {
        interp.set_tape_builtin(ctx, name, v);
    }
}

/// An event with fields of its own; `host` is what `cancel()` marks.
fn menu_event(name: &str, host: &Value, fields: Vec<(&'static str, Value)>) -> Value {
    let e = api_bind::rm_event(name, host);
    for (k, v) in fields {
        e.set_field(k, v);
    }
    e
}

fn cancelled(host: &Value) -> bool {
    host.field("eventCanceled").is_some_and(|v| v.truthy())
}

fn run(interp: &mut Interp, ctx: &mut Ctx, m: &ModuleScript, phase: &str, name: &str, e: &Value) {
    if let Err(err) = interp.run_handlers(ctx, m, phase, name, e) {
        interp.warn_once(err);
    }
}

/// Start a menu script: its top level, then `on load` and `on ready`.
fn start(interp: &mut Interp, ctx: &mut Ctx, f: &MenuFile) -> Option<Rc<ModuleScript>> {
    match interp.load_module_apart(ctx, &f.src, &f.file) {
        Ok(m) => {
            log::info!("Mixtape script {} for {} {}", f.file, f.what, f.id);
            for name in ["load", "ready"] {
                run(interp, ctx, &m, "on", name, &menu_event(name, &event(vec![]), vec![]));
            }
            Some(Rc::new(m))
        }
        Err(e) => {
            interp.warn_once(e);
            None
        }
    }
}

// ---------------------------------------------------------------- dialogue

fn who_index(who: Who) -> usize {
    match who {
        Who::Conv => 0,
        Who::Box => 1,
        Who::Speaker => 2,
    }
}

/// Start the plain script for the conversation, box or speaker `id` that's
/// coming on screen, in place of the last one's.
pub(crate) fn dialogue_script(interp: &mut Interp, ctx: &mut Ctx, who: Who, id: &str) {
    if ctx.state.dialogue_files.is_none() {
        let all = menu_files(ctx.assets).into_iter().filter(|m| m.what.starts_with("dialogue")).collect();
        ctx.state.dialogue_files = Some(all);
    }
    let what = ["dialogue", "dialogue-box", "dialogue-speaker"][who_index(who)];
    let f = ctx.state.dialogue_files.iter().flatten().find(|m| m.what == what && m.id == id).cloned();
    let m = f.and_then(|f| start(interp, ctx, &f));
    ctx.state.dialogue_plain[who_index(who)] = m;
}

/// The event a dialogue method is to a plain script.
fn dialogue_event(who: Who, method: &str) -> Option<&'static str> {
    Some(match (who, method) {
        (_, "onDialogueStart") => "dialogue_start",
        (_, "onDialogueLine") => "dialogue_line",
        (_, "onDialogueEnd") => "dialogue_end",
        (_, "onUpdate") => "update",
        (Who::Box, "onTypingComplete") => "dialogue_typed",
        (Who::Box, "onAnimationFinished") => "dialogue_anim_done",
        (Who::Conv, "showCurrentSpeaker") => "dialogue_speaker",
        _ => return None,
    })
}

/// A dialogue method with its plain script's blocks around the engine's own.
/// `None` if there's no script for it.
pub(crate) fn dialogue_call(interp: &mut Interp, ctx: &mut Ctx, who: Who, method: &str, args: &[Value]) -> Option<Result<Value, String>> {
    let m = ctx.state.dialogue_plain[who_index(who)].clone()?;
    let name = dialogue_event(who, method).filter(|n| m.handles("on", n) || m.handles("after", n))?;
    // The dialogue's events are one for the box, the speaker and the conversation.
    let host = match args.first() {
        Some(e @ Value::Object(_)) => e.clone(),
        _ => event(vec![]),
    };
    let was = cancelled(&host);
    let fields = match name {
        "dialogue_anim_done" => vec![("anim", arg(args, 0))],
        "update" => vec![("dt", host.field("elapsed").unwrap_or(Value::Null))],
        _ => vec![],
    };
    let e = menu_event(name, &host, fields);
    run(interp, ctx, &m, "on", name, &e);
    if cancelled(&host) && !was {
        return Some(Ok(Value::Null));
    }
    let r = dialogue::native(interp, ctx, who, method, args.to_vec()).map(|v| v.unwrap_or(Value::Null));
    if name == "dialogue_speaker" {
        let v = ctx.menu_ns_get(interp, "dialogue", "speaker").ok().flatten().unwrap_or(Value::Null);
        e.set_field("speaker", v);
    }
    run(interp, ctx, &m, "after", name, &e);
    Some(r)
}

/// The song's own scripts hear a dialogue's events too.
pub(crate) fn dialogue_notice(interp: &mut Interp, ctx: &mut Ctx, method: &str) {
    let Some(name) = dialogue_event(Who::Conv, method).filter(|n| *n != "update") else { return };
    let e = super::plain_event();
    interp.run_in_modules(ctx, "on", name, &e);
    interp.run_in_modules(ctx, "after", name, &e);
}

/// `idle_easter_egg` → `IdleEasterEgg`, and back.
fn pascal(s: &str) -> String {
    s.split('_').map(|w| w[..w.len().min(1)].to_uppercase() + w.get(1..).unwrap_or("")).collect()
}
fn snake(s: &str) -> String {
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            o.push('_');
        }
        o.push(c.to_ascii_lowercase());
    }
    o
}

/// The backing card's parts, by the names the engine's card has for them.
fn card_part(field: &str) -> Option<&'static str> {
    Some(match field {
        "back" => "pinkBack",
        "bar" => "orangeBackShit",
        "bar_left" => "alsoOrangeLOL",
        "confirm_glow" => "confirmGlow",
        "confirm_glow2" => "confirmGlow2",
        "text_glow" => "confirmTextGlow",
        "yeah_text" => "backingTextYeah",
        "flash" => "cardGlow",
        _ => return None,
    })
}

impl Ctx<'_> {
    pub(super) fn menu_ns_get(&mut self, interp: &mut Interp, ns: &str, field: &str) -> Result<Option<Value>, String> {
        let conv = |f: &str, s: &mut Self| dialogue::get(s, K_CONV, f).unwrap_or(Value::Null);
        let v = match (ns, field) {
            ("dialogue", "state") => match conv("state", self) {
                Value::Str(s) => Value::from(snake(&s)),
                v => v,
            },
            ("dialogue", "speaker") => match self.state.dialogue.as_ref().and_then(|c| c.speaker.as_ref()) {
                Some(s) => Value::str(&s.id),
                None => Value::Null,
            },
            ("dialogue", "id") => conv("id", self),
            ("dialogue", "alpha") => conv("alpha", self),
            ("dialogue", "music") => conv("music", self),
            ("dialogue", "box") => conv("currentDialogueBox", self),
            ("dialogue", "text") => match conv("currentDialogueBox", self) {
                Value::Null => Value::Null,
                _ => Value::Host(HostRef { kind: K_TEXT, id: 0 }),
            },
            ("dj", "state") => Value::from(snake(&self.state.fdj.state)),
            ("dj", "idle_time") => Value::Float(self.state.fdj.time_idling),
            ("dj", "seen_egg") => Value::Bool(self.state.fdj.seen_egg),
            ("dj", "egg_time") => Value::Float(self.state.fdj.egg_period),
            ("dj", "cartoon_time") => Value::Float(self.state.fdj.cartoon_period),
            ("dj", "frame") => Value::Int(self.state.fdj.cur_frame),
            ("dj", "anim_done") => Value::Bool(self.state.fdj.finished),
            ("dj", "anim") => {
                let d = &self.state.fdj;
                Value::str(d.key_of(&d.cur_anim).unwrap_or(""))
            }
            ("dj", "preview_volume") => Value::Float(self.state.fdj.preview_volume.unwrap_or(1.0)),
            ("freeplay", "character") => Value::str(&self.state.fdj.character_id),
            ("freeplay", "has_new_character") => Value::Bool(self.state.fdj.has_new_character),
            ("card", _) => {
                let Some(card) = self.state.card.clone() else { return Ok(Some(Value::Null)) };
                if field == "backing" {
                    let inst = interp.get(self, &card, "instance")?;
                    if inst.is_null() { Value::Null } else { interp.get(self, &inst, "backingImage")? }
                } else {
                    let Some(part) = card_part(field) else { return Ok(None) };
                    interp.get(self, &card, part)?
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(self.rm_wrap(v)))
    }

    pub(super) fn menu_ns_set(&mut self, ns: &str, field: &str, v: &Value) -> bool {
        match (ns, field) {
            ("dialogue", "state") => {
                dialogue::set(self, K_CONV, 0, "state", &Value::from(pascal(&v.to_string())));
            }
            ("dialogue", "alpha") => {
                dialogue::set(self, K_CONV, 0, "alpha", v);
            }
            ("dj", "state") => self.state.fdj.state = pascal(&v.to_string()),
            ("dj", "idle_time") => self.state.fdj.time_idling = v.f(),
            ("dj", "seen_egg") => self.state.fdj.seen_egg = v.truthy(),
            ("dj", "egg_time") => self.state.fdj.egg_period = v.f(),
            ("dj", "cartoon_time") => self.state.fdj.cartoon_period = v.f(),
            ("dj", "preview_volume") => self.state.fdj.preview_volume = Some(v.f()),
            ("dj", "on_anim_frame") => {
                let (f, prefixes) = (v.clone(), self.state.fdj.prefixes.clone());
                let hear = Value::native(move |interp, host, _, a| {
                    let p = arg(&a, 0).to_string();
                    let key = prefixes.iter().find(|(_, q)| *q == p).map_or(p.as_str(), |(k, _)| k.as_str());
                    interp.call(host, &f, vec![Value::str(key), arg(&a, 1)])
                });
                self.state.fdj.signals[0] = if v.is_null() { vec![] } else { vec![hear] };
            }
            _ => return false,
        }
        true
    }

    pub(super) fn menu_ns_call(&mut self, interp: &mut Interp, ns: &str, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        let (a0, o) = (arg(a, 0), arg(a, 1));
        Ok(Some(match (ns, method) {
            ("dialogue", "start_music") => dialogue::vcall(interp, self, Who::Conv, "setupMusic", vec![]),
            ("dialogue", "stop_music") => {
                dialogue::music_call(self, "stop");
                Value::Null
            }
            ("dj", "play") => {
                let frame = opt(&o, "frame");
                self.state.fdj.play(&a0.to_string(), if frame.is_null() { 0 } else { frame.i() }, opt(&o, "loop").truthy());
                Value::Null
            }
            ("dj", "has_anim") => Value::Bool(self.state.fdj.prefix(&a0.to_string()).is_some()),
            // Where a label is in the atlas's own timeline, or in one of its symbols'.
            ("dj", "label_frame") => {
                let (label, symbol) = (a0.to_string(), if o.is_null() { String::new() } else { o.to_string() });
                let l = self.state.fdj.labels.get(&symbol).and_then(|l| l.iter().find(|(n, ..)| *n == label));
                l.map_or(Value::Null, |(_, i, _)| Value::Int(*i as i64))
            }
            ("dj", "intro_done") => {
                self.fdj_dispatch(interp, 3)?;
                Value::Null
            }
            ("dj", "char_select_done") => {
                self.state.fdj.char_select_done = true;
                Value::Null
            }
            ("freeplay", "dj_text") => {
                let id = Value::str(&self.state.fdj.character_id);
                let p = self.class_call(interp, "PlayerRegistry", "fetchEntry", vec![id])?.unwrap_or(Value::Null);
                if p.is_null() { Value::str("") } else { interp.call_method(self, &p, "getFreeplayDJText", vec![a0])? }
            }
            ("card", "add" | "remove") => {
                let Some(card) = self.state.card.clone() else { return Ok(Some(Value::Null)) };
                let x = self.rm_target_more(interp, &a0);
                interp.call_method(self, &card, method, vec![x])?;
                a0
            }
            ("card", "on_close" | "on_char_select") => {
                let chars = method == "on_char_select";
                let Some(m) = self.state.card_moves[usize::from(chars)].clone() else { return Ok(Some(Value::Null)) };
                let list = match &a0 {
                    Value::Array(l) => l.borrow().clone(),
                    one => vec![one.clone()],
                };
                let list = list.iter().map(|x| self.rm_target_more(interp, x)).collect();
                let mut d = vec![];
                for (k, to) in if chars { [("by_y", "y"), ("time", "speed"), ("", "")] } else { [("x", "x"), ("y", "y"), ("time", "speed")] } {
                    let v = if k.is_empty() { Value::Null } else { opt(&o, k) };
                    if !v.is_null() {
                        d.push((to, v));
                    }
                }
                interp.call_method(self, &m, "set", vec![Value::array(list), Value::object(d)])?
            }
            ("text", "scrolling") => {
                let v = self.construct(interp, "BGScrollingText", vec![opt(&o, "x"), opt(&o, "y"), a0, opt(&o, "width"), opt(&o, "bold"), opt(&o, "size")])?;
                self.rm_wrap(v)
            }
            _ => return Ok(None),
        }))
    }

    /// A menu object's method, by its Mixtape API name.
    pub(super) fn menu_obj_call(&mut self, interp: &mut Interp, h: HostRef, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        Ok(Some(match (h.kind, method) {
            (K_DBOX, "play") => dialogue::vcall(interp, self, Who::Box, "playAnimation", vec![arg(a, 0), Value::Bool(opt(&arg(a, 1), "force").truthy())]),
            (K_DBOX, "has_anim") => dialogue::vcall(interp, self, Who::Box, "hasAnimation", vec![arg(a, 0)]),
            // (From where the menu's music is now.)
            (K_FLXSOUND, "fade") if h.id == 1 && arg(a, 0).is_null() => {
                interp.call_method(self, &Value::Host(h), "fadeOut", vec![arg(a, 2), arg(a, 1)])?
            }
            _ => return Ok(None),
        }))
    }

    pub(super) fn menu_obj_get(&mut self, interp: &mut Interp, h: HostRef, field: &str) -> Result<Option<Value>, String> {
        Ok(Some(match (h.kind, field) {
            (K_DBOX, "anim") => Value::str(self.state.dialogue.as_ref().and_then(|c| c.dbox.as_ref()).map_or("", |b| b.sprite.current())),
            (K_DBOX, "anim_done") => dialogue::vcall(interp, self, Who::Box, "isAnimationFinished", vec![]),
            _ => return Ok(None),
        }))
    }

    /// A scrolling text's colour, as text or a number.
    pub(super) fn menu_obj_set(&mut self, interp: &mut Interp, h: HostRef, field: &str, v: &Value) -> Result<bool, String> {
        if h.kind == K_MARQUEE && field == "color" {
            interp.set(self, &Value::Host(h), "color", Value::Int(api_bind::color_of(v)))?;
            return Ok(true);
        }
        Ok(false)
    }
}

// ------------------------------------------------------------------- menus

/// What a week's script says about it, over what its file does.
pub struct WeekInfo {
    pub songs: Vec<String>,
    pub title: String,
    pub unlocked: bool,
    pub visible: bool,
}

/// `on unlock(e)`: which playable characters' scripts let them be picked.
pub(super) fn unlocks(assets: &Assets, audio: &Audio, out: &mut std::collections::HashMap<String, bool>) {
    let files = files_for(assets, "player");
    if files.is_empty() {
        return;
    }
    let (mut interp, mut state) = (Interp::new(), HostState::default());
    let mut ctx = Ctx { gfx: None, tex_scope: 0, world: None, audio, assets, state: &mut state };
    set_names(&mut interp, &mut ctx);
    for f in files.iter().filter(|f| f.src.contains("unlock")) {
        let Some(m) = start(&mut interp, &mut ctx, f) else { continue };
        let e = menu_event("unlock", &event(vec![]), vec![("player", Value::str(&f.id)), ("unlocked", Value::Null)]);
        run(&mut interp, &mut ctx, &m, "on", "unlock", &e);
        if let Some(v) = e.field("unlocked").filter(|v| !v.is_null()) {
            out.entry(f.id.clone()).or_insert(v.truthy());
        }
    }
}

/// `on song_info(e)`: a song's script says which of its difficulties are new.
/// Only what's asked of it runs, not its `on load`.
pub(super) fn new_songs(assets: &Assets, audio: &Audio, queries: &[(String, String, String)], out: &mut [bool]) {
    let (mut interp, mut state) = (Interp::new(), HostState::default());
    let mut ctx = Ctx { gfx: None, tex_scope: 0, world: None, audio, assets, state: &mut state };
    let mut named = false;
    let mut have: std::collections::HashMap<std::path::PathBuf, Option<ModuleScript>> = Default::default();
    for (i, (song, var, diff)) in queries.iter().enumerate() {
        let dir = assets.root().join("songs").join(song);
        let files = [dir.join(format!("{song}-{var}.tape")), dir.join(format!("{song}.tape"))];
        let Some(file) = files.into_iter().find(|f| funkin_core::vfs::is_file(f)) else { continue };
        if !have.contains_key(&file) {
            let src = funkin_core::vfs::read_to_string(&file).unwrap_or_default();
            let m = if api_bind::is_plain_script(&src) && src.contains("song_info") {
                if !std::mem::replace(&mut named, true) {
                    set_names(&mut interp, &mut ctx);
                }
                interp.quiet = true;
                let m = interp.load_module_apart(&mut ctx, &src, &file.display().to_string());
                interp.quiet = false;
                m.map_err(|e| log::warn!("{e}")).ok()
            } else {
                None
            };
            have.insert(file.clone(), m);
        }
        let Some(Some(m)) = have.get(&file) else { continue };
        ctx.state.song_id = song.clone();
        let e = menu_event("song_info", &event(vec![]), vec![("song", Value::str(song)), ("difficulty", Value::str(diff)), ("variation", Value::str(var)), ("is_new", Value::Bool(out[i]))]);
        run(&mut interp, &mut ctx, m, "on", "song_info", &e);
        out[i] = e.field("is_new").is_some_and(|v| v.truthy());
    }
}

impl Scripts {
    /// The API's names for a menu's scripts, before any load.
    pub(super) fn menu_names(&mut self, audio: &Audio) {
        let (interp, mut ctx, _) = self.ctx_opt(None, None, audio);
        set_names(interp, &mut ctx);
    }

    /// Start the weeks' scripts.
    pub(super) fn start_weeks(&mut self, audio: &Audio) {
        for f in files_for(&self.assets, "week") {
            let (interp, mut ctx, _) = self.ctx_opt(None, None, audio);
            if let Some(m) = start(interp, &mut ctx, &f) {
                self.rm.weeks.push((f.id, m));
            }
        }
    }

    /// `on week_info(e)` in the week's script, for one difficulty of it.
    pub fn week_info(&mut self, audio: &Audio, week: &str, difficulty: &str, now: WeekInfo) -> WeekInfo {
        let Some(m) = self.rm.weeks.iter().find(|(id, _)| id == week).map(|(_, m)| m.clone()) else { return now };
        let songs = Value::array(now.songs.iter().map(|s| Value::str(s)).collect());
        let e = menu_event(
            "week_info",
            &event(vec![]),
            vec![("week", Value::str(week)), ("difficulty", Value::str(difficulty)), ("songs", songs), ("title", Value::str(&now.title)), ("unlocked", Value::Bool(now.unlocked)), ("visible", Value::Bool(now.visible))],
        );
        let (interp, mut ctx, _) = self.ctx_opt(None, None, audio);
        run(interp, &mut ctx, &m, "on", "week_info", &e);
        let f = |k: &str| e.field(k).filter(|v| !v.is_null());
        WeekInfo {
            songs: match f("songs") {
                Some(Value::Array(a)) => a.borrow().iter().map(|x| x.to_string()).collect(),
                _ => now.songs,
            },
            title: f("title").map_or(now.title, |v| v.to_string()),
            unlocked: f("unlocked").map_or(now.unlocked, |v| v.truthy()),
            visible: f("visible").map_or(now.visible, |v| v.truthy()),
        }
    }

    /// The plain script of the DJ `class`, if there is one. The engine's own
    /// DJ then is what the script's blocks run around.
    pub(super) fn start_dj(&mut self, audio: &Audio, class: &str) -> Option<Value> {
        let f = files_for(&self.assets, "freeplay-dj").into_iter().find(|f| f.id == class)?;
        let (interp, mut ctx, _) = self.ctx_opt(None, None, audio);
        let m = start(interp, &mut ctx, &f)?;
        self.rm.list.push(m);
        Some(Value::Host(HostRef { kind: K_FDJ, id: 0 }))
    }

    /// Something the DJ does: its plain script's blocks around the engine's part.
    pub fn dj_call(&mut self, audio: &Audio, dj: &Value, method: &str, args: Vec<Value>) -> Value {
        let name = match (dj, method) {
            (Value::Host(_), "onFinishAnim") => "dj_anim_done",
            (Value::Host(_), "onConfirm") => "dj_confirm",
            (Value::Host(_), "toCharSelect") => "dj_char_select",
            _ => return self.call_audio(audio, dj, method, args),
        };
        let mut fields = vec![];
        if name == "dj_anim_done" {
            let p = arg(&args, 0).to_string();
            fields.push(("anim", Value::str(self.state.fdj.key_of(&p).unwrap_or(&p))));
        }
        self.around(None, None, audio, name, fields, |s, _, _| s.call_audio(audio, dj, method, args))
    }

    /// A menu event: the plain scripts' `on` blocks, the engine's part unless
    /// one cancelled it, then their `after` blocks.
    fn around(
        &mut self,
        mut gfx: Option<&mut Gfx>,
        mut world: Option<&mut World>,
        audio: &Audio,
        name: &str,
        fields: Vec<(&'static str, Value)>,
        own: impl FnOnce(&mut Self, Option<&mut Gfx>, Option<&mut World>) -> Value,
    ) -> Value {
        let host = event(vec![]);
        let e = menu_event(name, &host, fields);
        let list = self.rm.list.clone();
        for m in &list {
            let (interp, mut ctx, _) = self.ctx_opt(gfx.as_deref_mut(), world.as_deref_mut(), audio);
            run(interp, &mut ctx, m, "on", name, &e);
        }
        let v = if cancelled(&host) { Value::Null } else { own(self, gfx.as_deref_mut(), world.as_deref_mut()) };
        for m in &list {
            let (interp, mut ctx, _) = self.ctx_opt(gfx.as_deref_mut(), world.as_deref_mut(), audio);
            run(interp, &mut ctx, m, "after", name, &e);
        }
        v
    }

    /// Hand the card's parts and its exits (closing, character select) to its
    /// character's plain script, and start that.
    pub fn start_card(&mut self, gfx: &mut Gfx, world: &mut World, audio: &Audio, character: &str, card: &Value, moves: [Option<Value>; 2]) {
        self.state.card = Some(card.clone());
        self.state.card_moves = moves;
        self.state.fdj.character_id = character.to_owned();
        // (A class script made for this character runs instead.)
        if !self.rm.card_is_plain {
            return;
        }
        let Some(f) = files_for(&self.assets, "freeplay-card").into_iter().find(|f| f.id == character) else { return };
        let (interp, mut ctx, _) = self.ctx_opt(Some(gfx), Some(world), audio);
        if let Some(m) = start(interp, &mut ctx, &f) {
            self.rm.list.push(m);
        }
    }

    /// The card on screen: its `onCreate`, then where its parts go (`applyExitMovers`).
    pub fn card_create(&mut self, gfx: &mut Gfx, world: &mut World, audio: &Audio, card: &Value) {
        let moves: Vec<Value> = self.state.card_moves.iter().flatten().cloned().collect();
        // The engine's own parts first; a plain script adds its own `after card_create`.
        let plain = self.rm.card_is_plain;
        if plain {
            self.call_in(Some(&mut *gfx), Some(&mut *world), audio, card, "applyExitMovers", moves.clone());
        }
        self.around(Some(&mut *gfx), Some(&mut *world), audio, "card_create", vec![], |s, g, w| {
            let (mut g, mut w) = (g, w);
            s.dispatch_in(g.as_deref_mut(), w.as_deref_mut(), audio, "onCreate", Scripts::object(vec![]));
            Value::Null
        });
        if !plain {
            self.call_in(Some(gfx), Some(world), audio, card, "applyExitMovers", moves);
        }
    }

    /// Something the backing card does: its plain script's blocks around `own`.
    pub fn card_event(&mut self, gfx: Option<&mut Gfx>, world: Option<&mut World>, audio: &Audio, name: &str, own: impl FnOnce(&mut Self, Option<&mut Gfx>, Option<&mut World>) -> Value) {
        self.around(gfx, world, audio, name, vec![], own);
    }

    /// Whether plain scripts run here.
    pub fn has_plain(&self) -> bool {
        !self.rm.list.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_script_says_what_its_for() {
        assert_eq!(made_for("// a week\n//! week: weekend1\non week_info(e) {}"), Some(("week", "weekend1")));
        assert_eq!(made_for("//! haxe-conditions\non load {}"), None);
        // Only at the top.
        assert_eq!(made_for("on load {}\n//! week: weekend1"), None);
        assert_eq!(pascal("idle_easter_egg"), "IdleEasterEgg");
        assert_eq!(snake("IdleEasterEgg"), "idle_easter_egg");
    }
}
