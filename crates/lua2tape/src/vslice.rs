//! V-Slice's scripted classes (`.hxc`) as native Mixtape API scripts.
//!
//! `hx2tape` keeps a script's shape: a class that extends the engine's own.
//! Here the whole set of scripts is read at once, and each song, stage and
//! character class becomes a plain script: its fields are the script's
//! variables, its methods functions, and the hooks it overrides `on` and
//! `after` blocks. What it inherits from another script is written into it,
//! so every file stands alone. Small sprite classes stay classes, built on
//! the Mixtape API's `sprite` and `group`.
//!
//! Units change with the names: V-Slice counts milliseconds, the Mixtape API
//! seconds. [`T::Ms`] marks a value that was in milliseconds and is in
//! seconds now, so what it's compared with changes too.
//!
//! A name with no Mixtape API meaning is listed in [`Out::unsupported`]; the
//! caller then keeps `hx2tape`'s translation of that file.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use hx2tape::ast::{Arg, BinOp, Case, ClassDecl, Const, Expr, ExprKind as K, FieldKind, FuncDef, InterpPart, UnOp};
use hx2tape::{raw, Printer};

use crate::hx_native::{bin, call, dot, ex, flag, fun, helper, is_null, list, lit_bool, lit_int, lit_str, method, named_function, nil, not, opts, print, set, simple, text, BLENDS};
use crate::psych_api::ease_lit;

/// One script: its path under `scripts/`, and its text.
pub struct Source {
    pub path: String,
    pub text: String,
}

pub struct Out {
    pub path: String,
    pub tape: String,
    /// V-Slice names with no Mixtape API meaning.
    pub unsupported: BTreeSet<String>,
}

/// What a value is, where it matters.
#[derive(Clone, PartialEq, Debug)]
enum T {
    Any,
    Num,
    /// Milliseconds there, seconds here.
    Ms,
    Bool,
    Str,
    List(Box<T>),
    Map,
    Actor,
    Sprite,
    Group,
    Text,
    Sound,
    Cam,
    Shader,
    Tween,
    Timer,
    Timers,
    Point,
    Stage,
    Song,
    Game,
    Clock,
    Beat,
    GameOver,
    /// The event a hook is about.
    Ev,
    Note,
    Strum,
    Voices,
    Flicker,
    /// A sprite put on part of a character's picture, and such a part.
    Elem,
    Part,
    /// A music file whose tempo is asked for.
    Tempo,
    /// Something the engine keeps for itself.
    Gone,
    /// A menu script's own class, where a bare name means nothing.
    Nothing,
    /// A conversation, who's talking in it, its music, its box and the box's text.
    Talk,
    Talker,
    TalkMusic,
    TalkBox,
    TalkText,
    /// Freeplay's DJ: itself, its data, its atlas, a symbol of that, a label in one, its intro's signal.
    Dj,
    DjData,
    DjLib,
    DjSym,
    DjLabel,
    DjIntro,
    /// Freeplay's backing card, the screen behind it, and what leaves with it
    /// (when Freeplay closes; for character select).
    Card,
    CardHost,
    Moves(bool),
    /// A song in Freeplay's list.
    Capsule,
    /// A playable character's data.
    PlayerData,
    /// A row of text that scrolls, and how fast it does.
    Scroll,
    Speed,
    /// Every file's path.
    Files,
    /// A sprite class of the scripts'.
    Inst(Rc<str>),
    /// `sprite.animation`: about the sprite.
    Anim(Box<T>),
    /// `sprite.scale`: both sides of a point.
    Pt(&'static str, Box<T>),
}

impl T {
    fn list(t: T) -> T {
        T::List(Box::new(t))
    }
    /// Never missing, so nothing has to check for it.
    fn always(&self) -> bool {
        matches!(self, T::Game | T::Stage | T::Beat | T::Song | T::Ev | T::Strum | T::GameOver | T::Anim(_) | T::Tempo | T::Talk | T::TalkBox | T::TalkText | T::Dj | T::DjData | T::DjLib | T::Card | T::CardHost | T::Moves(_) | T::PlayerData)
    }
    fn drawn(&self) -> bool {
        matches!(self, T::Sprite | T::Group | T::Text | T::Actor | T::Inst(_))
    }
}

type V = (Expr, T);

fn num(f: f64) -> Expr {
    ex(K::Const(Const::Float(f)))
}
fn ident(n: &str) -> Expr {
    ex(K::Ident(n.into()))
}
fn lit_num(e: &Expr) -> Option<f64> {
    match &e.kind {
        K::Const(Const::Int(i)) => Some(*i as f64),
        K::Const(Const::Float(f)) => Some(*f),
        K::Unop(UnOp::Neg, _, a) => lit_num(a).map(|v| -v),
        K::Bin(op, a, b) => {
            let (a, b) = (lit_num(a)?, lit_num(b)?);
            Some(match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div => a / b,
                _ => return None,
            })
        }
        _ => None,
    }
}
/// `0xFF6F96CE` as `"#6f96ce"`.
fn colour(e: &Expr) -> Option<Expr> {
    let i = lit_int(e)?;
    (0xFF00_0000..=0xFFFF_FFFF).contains(&i).then(|| text(&format!("#{:06x}", i & 0xFF_FFFF)))
}
fn is_raw(e: &Expr, code: &str) -> bool {
    matches!(&e.kind, K::Ident(n) if n.strip_prefix('\u{1}') == Some(code))
}
fn field_of(e: &Expr) -> Option<(&Expr, &str)> {
    match &e.kind {
        K::Field(o, f, _) => Some((o, f)),
        _ => None,
    }
}
/// Nothing happens when it's worked out.
fn pure(e: &Expr) -> bool {
    match &e.kind {
        K::Const(_) | K::Ident(_) | K::This => true,
        K::Field(o, ..) | K::Unop(UnOp::Not | UnOp::Neg, _, o) | K::Cast(o) => pure(o),
        K::Bin(_, a, b) | K::Index(a, b) => pure(a) && pure(b),
        K::Call(f, a) => matches!(&f.kind, K::Field(o, m, _) if pure(o) && matches!(&**m, "get" | "len" | "starts_with" | "ends_with" | "to_lower" | "to_upper" | "contains")) && a.iter().all(pure),
        K::Function(d) => matches!(&d.body.kind, K::Block(b) if b.is_empty()),
        K::Array(a) => a.iter().all(pure),
        K::Object(o) => o.iter().all(|(_, v)| pure(v)),
        _ => false,
    }
}
/// Statements without those that do nothing, and the values a branch can't reach.
fn tidy(v: Vec<Expr>) -> Vec<Expr> {
    let mut out: Vec<Expr> = vec![];
    for e in v {
        // (Its value isn't used.)
        let e = match e.kind {
            K::Ternary(c, a, b) if is_null(&b) => ex(K::If(c, Box::new(ex(K::Block(vec![*a]))), None)),
            k => ex(k),
        };
        let e = match e.kind {
            K::If(c, a, b) => {
                let b = b.filter(|b| !empty(b));
                match (lit_bool(&c), empty(&a), b) {
                    (Some(true), _, _) => *a,
                    (Some(false), _, Some(b)) => *b,
                    (Some(false), _, None) => continue,
                    (None, true, None) if pure(&c) => continue,
                    (None, true, Some(b)) => ex(K::If(Box::new(not(*c)), b, None)),
                    (None, _, b) => ex(K::If(c, a, b)),
                }
            }
            K::Switch(s, c, d) if c.iter().all(|c| empty(&c.body)) && d.as_ref().map_or(true, |d| empty(d)) && pure(&s) => {
                let _ = (c, d);
                continue;
            }
            K::For(_, _, ref it, ref b) if empty(b) && pure(it) => continue,
            k => ex(k),
        };
        match e.kind {
            K::Block(b) if b.iter().any(|s| matches!(s.kind, K::Var(_))) => out.push(ex(K::Block(b))),
            K::Block(b) => {
                out.extend(b);
                if out.last().is_some_and(|e| matches!(e.kind, K::Return(_) | K::Break | K::Continue)) {
                    break;
                }
            }
            _ if pure(&e) && !matches!(e.kind, K::Function(ref d) if !d.name.is_empty()) => {}
            _ => {
                let ends = matches!(e.kind, K::Return(_) | K::Break | K::Continue);
                out.push(e);
                if ends {
                    break;
                }
            }
        }
    }
    out
}
fn empty(e: &Expr) -> bool {
    match &e.kind {
        K::Block(v) => v.iter().all(empty),
        _ => pure(e),
    }
}

/// When V-Slice calls a hook: (method, phase, event).
const HOOKS: &[(&str, &str, &str)] = &[
    ("update", "on", "update"),
    ("onUpdate", "on", "update"),
    ("onBeatHit", "on", "beat"),
    ("onStepHit", "on", "step"),
    ("onCountdownStart", "on", "countdown"),
    ("onSongStart", "on", "song_start"),
    ("onSongEnd", "on", "song_end"),
    ("onSongEvent", "on", "event"),
    ("onNoteHit", "on", "note_hit"),
    ("onNoteMiss", "on", "note_miss"),
    ("onNoteGhostMiss", "on", "press_miss"),
    ("onNoteHoldDrop", "on", "hold_drop"),
    ("onNoteIncoming", "on", "note_spawn"),
    ("onGameOver", "on", "game_over"),
    ("onPause", "on", "pause"),
    ("onResume", "on", "resume"),
    ("onDestroy", "on", "unload"),
    ("destroy", "on", "unload"),
    ("onDialogueEnd", "on", "dialogue_end"),
    ("onAnimationFinished", "on", "anim_done"),
    ("onAnimationFrame", "on", "anim_frame"),
    ("playAnimation", "on", "play"),
    ("dance", "on", "dance"),
    ("set_alpha", "on", "fade"),
];

/// A menu script's hooks: (whose, method, event, whether the engine does
/// something of its own there, what the method's parameters are).
const MENU_HOOKS: &[(Kind, &str, &str, bool, &[&str])] = &[
    (Kind::TalkBox, "onAnimationFinished", "dialogue_anim_done", false, &["anim"]),
    (Kind::TalkBox, "onTypingComplete", "dialogue_typed", true, &[]),
    (Kind::TalkBox, "onDialogueStart", "dialogue_start", false, &[]),
    (Kind::TalkBox, "onDialogueLine", "dialogue_line", false, &[]),
    (Kind::TalkBox, "onDialogueEnd", "dialogue_end", false, &[]),
    (Kind::TalkBox, "onUpdate", "update", false, &[]),
    (Kind::Talk, "showCurrentSpeaker", "dialogue_speaker", true, &[]),
    (Kind::Talk, "onDialogueStart", "dialogue_start", true, &[]),
    (Kind::Talk, "onDialogueLine", "dialogue_line", true, &[]),
    (Kind::Talk, "onDialogueEnd", "dialogue_end", true, &[]),
    (Kind::Talk, "onUpdate", "update", true, &[]),
    (Kind::Dj, "onFinishAnim", "dj_anim_done", true, &["anim"]),
    (Kind::Dj, "onConfirm", "dj_confirm", true, &[]),
    (Kind::Dj, "toCharSelect", "dj_char_select", true, &[]),
    (Kind::Dj, "update", "update", false, &["dt"]),
    (Kind::Dj, "destroy", "unload", false, &[]),
    (Kind::Card, "onCreate", "card_create", true, &[]),
    (Kind::Card, "introDone", "card_intro", true, &[]),
    (Kind::Card, "confirm", "card_confirm", true, &[]),
    (Kind::Card, "disappear", "card_close", true, &[]),
    (Kind::Card, "enterCharSel", "card_char_select", false, &[]),
    (Kind::Card, "beatHit", "beat", false, &[]),
    (Kind::Card, "onBeatHit", "beat", false, &[]),
    (Kind::Card, "onStepHit", "step", false, &[]),
    (Kind::Card, "update", "update", false, &["dt"]),
    (Kind::Card, "onUpdate", "update", false, &[]),
    (Kind::Card, "onCapsuleSelected", "song_select", false, &[]),
    (Kind::Card, "onDestroy", "unload", false, &[]),
];

/// What a menu asks a script: (whose, method, event, the field that answers, what it's given).
const MENU_ASKS: &[(Kind, &str, &str, &str, &str)] = &[
    (Kind::Week, "getSongDisplayNames", "week_info", "songs", "e.difficulty"),
    (Kind::Week, "getTitle", "week_info", "title", ""),
    (Kind::Week, "isUnlocked", "week_info", "unlocked", ""),
    (Kind::Week, "isVisible", "week_info", "visible", ""),
    (Kind::Player, "isUnlocked", "unlock", "unlocked", ""),
];

/// Methods with nothing to say here: files to load ahead, a song's hidden
/// difficulties and instrumentals (the engine has its own rules), and hooks
/// V-Slice's own code never calls.
const UNUSED: &[&str] = &["new", "onCreate", "buildStage", "addProp", "addCharacter", "onAdd", "getAtlasSettings", "getDeathQuote", "getDeathCameraOffsets", "fetchAssetPaths", "listAltInstrumentalIds", "listDifficulties", "onSongRetry", "onStateChangeEnd", "resetCharacter", "kill", "reset"];

/// What a script is for.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Song,
    Stage,
    Actor,
    Sprite,
    Group,
    Note,
    Shader,
    /// The menus' and dialogues'.
    TalkBox,
    Talk,
    Week,
    Player,
    Dj,
    Card,
    Other,
}

impl Kind {
    /// What a menu script says it's for (`//! week: weekend1`).
    fn made_for(self) -> Option<&'static str> {
        Some(match self {
            Kind::TalkBox => "dialogue-box",
            Kind::Talk => "dialogue",
            Kind::Week => "week",
            Kind::Player => "player",
            Kind::Dj => "freeplay-dj",
            Kind::Card => "freeplay-card",
            _ => return None,
        })
    }
}

/// `Idle` → `idle`, `IdleEasterEgg` → `idle_easter_egg`.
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

fn kind_of(base: &str) -> Kind {
    match base {
        "Song" => Kind::Song,
        "Stage" => Kind::Stage,
        "NoteKind" => Kind::Note,
        "FunkinSprite" | "FlxSprite" => Kind::Sprite,
        "FlxTypedSpriteGroup" | "FlxSpriteGroup" => Kind::Group,
        "FlxRuntimeShader" => Kind::Shader,
        "DialogueBox" => Kind::TalkBox,
        "Conversation" => Kind::Talk,
        "Level" | "ScriptedLevel" => Kind::Week,
        "PlayableCharacter" => Kind::Player,
        "AnimateAtlasFreeplayDJ" | "BaseFreeplayDJ" => Kind::Dj,
        "BackingCard" => Kind::Card,
        b if b.ends_with("Character") && b != "PlayableCharacter" => Kind::Actor,
        _ => Kind::Other,
    }
}

fn type_named(n: &str) -> Option<T> {
    Some(match n {
        "FlxSprite" | "FunkinSprite" | "StageProp" | "FlxBackdrop" | "FlxTiledSprite" | "Bopper" | "FlxSkewedSprite" | "FlxObject" => T::Sprite,
        "ABotVis" | "FlxTypedSpriteGroup" | "FlxSpriteGroup" => T::Group,
        "FlxText" => T::Text,
        "FunkinSound" | "FlxSound" => T::Sound,
        "FlxCamera" => T::Cam,
        "AdjustColorShader" | "DropShadowShader" | "FlxRuntimeShader" | "RuntimeRainShader" | "WiggleEffectRuntime" | "TextureSwap" | "OverlayBlend" | "BuildingEffectShader" | "SserafimShader" => T::Shader,
        "BaseCharacter" => T::Actor,
        "FlxTimer" => T::Timer,
        "FlxTimerManager" | "Sequence" => T::Timers,
        "FlxTween" => T::Tween,
        "FlxPoint" => T::Point,
        "Conductor" => T::Clock,
        "Int" | "Float" => T::Num,
        "Bool" => T::Bool,
        "PerspectiveSprite" => T::Inst("PerspectiveSprite".into()),
        "String" => T::Str,
        "FlxFlicker" => T::Flicker,
        "BGScrollingText" => T::Scroll,
        "BlurFilter" | "ShaderFilter" => T::Shader,
        _ => return None,
    })
}

/// `name:Type` anywhere in the source.
fn declared_types(src: &str, classes: &HashMap<Rc<str>, Rc<ClassDecl>>) -> HashMap<String, T> {
    let mut out = HashMap::new();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    for (i, _) in src.match_indices(':') {
        let name = src[..i].trim_end().trim_end_matches(')').rsplit(|c| !word(c)).next().unwrap_or("");
        let mut ty = src[i + 1..].trim_start();
        ty = ty.strip_prefix("Null<").unwrap_or(ty);
        let (ty, is_list) = ty.strip_prefix("Array<").map_or((ty, false), |t| (t, true));
        let ty = ty.split(|c| !word(c)).next().unwrap_or("");
        let t = match ty {
            _ if matches!(name, "strumTime" | "songPosition") => Some(T::Ms),
            t if t.ends_with("ScriptEvent") => Some(T::Ev),
            "SongNoteData" => Some(T::Note),
            t if classes.get(t).is_some_and(|c| c.extends.is_some()) => Some(T::Inst(t.into())).filter(|_| !matches!(t, "BuildingEffectShader")).or(Some(T::Shader)),
            "Element" => None,
            t if t.ends_with("Data") => Some(T::Map),
            t => type_named(t),
        };
        if let (false, Some(t)) = (name.is_empty(), t) {
            out.entry(name.to_owned()).or_insert(if is_list { T::list(t) } else { t });
        }
    }
    out
}

struct Set {
    classes: HashMap<Rc<str>, Rc<ClassDecl>>,
    enums: HashMap<Rc<str>, Vec<Rc<str>>>,
    /// Sprite classes' fields.
    fields: HashMap<String, T>,
    /// Characters' fields and methods other scripts use.
    shown: BTreeSet<String>,
}

impl Set {
    /// A class and the scripts' classes it's built on, nearest first, and the engine's class under them.
    fn chain(&self, c: &Rc<ClassDecl>) -> (Vec<Rc<ClassDecl>>, String) {
        let mut v = vec![c.clone()];
        let mut base = c.extends.clone();
        while let Some(b) = &base {
            match self.classes.get(b) {
                Some(p) if v.len() < 16 => {
                    v.push(p.clone());
                    base = p.extends.clone();
                }
                _ => break,
            }
        }
        (v, base.map(|b| b.to_string()).unwrap_or_default())
    }
}

/// A class's methods, by name: where each comes from in its chain.
fn find_method(chain: &[Rc<ClassDecl>], from: usize, name: &str) -> Option<(usize, Rc<FuncDef>)> {
    chain.iter().enumerate().skip(from).find_map(|(i, c)| {
        c.fields.iter().find_map(|f| match &f.kind {
            FieldKind::Func(d) if *f.name == *name => Some((i, d.clone())),
            _ => None,
        })
    })
}

struct Vs<'a> {
    set: &'a Set,
    chain: Vec<Rc<ClassDecl>>,
    kind: Kind,
    /// Written as a class (a sprite's), not as a plain script.
    is_class: bool,
    types: HashMap<String, T>,
    /// The script's own variables.
    globals: BTreeMap<String, T>,
    /// What each function's parameters turned out to be, by its written name.
    params: BTreeMap<String, Vec<T>>,
    returns: BTreeMap<String, T>,
    scopes: Vec<HashMap<String, (T, String)>>,
    helpers: BTreeSet<&'static str>,
    unsupported: BTreeSet<String>,
    /// Where in the chain the function being written is from, and its hook name.
    at: (usize, String),
    /// Functions to write: (place in the chain, name).
    wanted: Vec<(usize, String, bool)>,
    seen: BTreeSet<(usize, String)>,
    /// How this hook reaches the engine's own part: (left out, done by hand).
    by_hand: bool,
}

impl Vs<'_> {
    fn bad(&mut self, what: impl AsRef<str>) -> V {
        self.unsupported.insert(what.as_ref().to_owned());
        (nil(), T::Any)
    }
    fn hcall(&mut self, n: &'static str, a: Vec<Expr>) -> Expr {
        self.helpers.insert(n);
        fun(n, a)
    }
    fn local(&self, n: &str) -> Option<&(T, String)> {
        self.scopes.iter().rev().find_map(|s| s.get(n))
    }
    /// The script's own names, kept clear of the API's.
    fn own(n: &str) -> String {
        let m = crate::mangle(n);
        if m == n && matches!(n, "clock" | "game_over" | "e") {
            format!("{n}_")
        } else {
            m
        }
    }
    fn declare(&mut self, n: &str, t: T) -> String {
        let t = if t == T::Any { self.types.get(n).cloned().unwrap_or(T::Any) } else { t };
        // A variable named like one of the script's own would hide it.
        let mut w = Self::own(n);
        if !self.is_class && (self.globals.contains_key(n) || self.has_fn(n)) {
            w = format!("{n}_here");
        }
        if let Some(s) = self.scopes.last_mut() {
            s.insert(n.to_owned(), (t, w.clone()));
        }
        w
    }
    fn has_fn(&self, n: &str) -> bool {
        find_method(&self.chain, 0, n).is_some()
    }
    /// The written name of a function `depth` classes down.
    fn fn_name(&self, depth: usize, n: &str) -> String {
        let first = find_method(&self.chain, 0, n).map_or(0, |f| f.0);
        let hook = !self.is_class && self.is_hook(n);
        let n = if hook { format!("{n}_now") } else { n.to_owned() };
        if depth == first {
            Self::own(&n)
        } else {
            format!("base{}_{n}", if depth - first > 1 { (depth - first).to_string() } else { String::new() })
        }
    }
    fn is_hook(&self, n: &str) -> bool {
        if self.kind.made_for().is_some() {
            return MENU_HOOKS.iter().any(|h| h.0 == self.kind && h.1 == n);
        }
        HOOKS.iter().any(|h| h.0 == n)
    }
    fn want(&mut self, depth: usize, n: &str) -> String {
        if self.seen.insert((depth, n.to_owned())) {
            self.wanted.push((depth, n.to_owned(), self.by_hand));
        }
        self.fn_name(depth, n)
    }
    fn me(&self) -> V {
        match self.kind {
            Kind::Stage => (raw("stage"), T::Stage),
            Kind::Song => (raw("song"), T::Song),
            Kind::Actor => (raw("self"), T::Actor),
            Kind::Group => (raw("self"), T::Group),
            Kind::TalkBox => (raw("dialogue.box"), T::TalkBox),
            Kind::Talk => (raw("dialogue"), T::Talk),
            Kind::Dj => (raw("dj"), T::Dj),
            Kind::Card => (raw("card"), T::Card),
            Kind::Week | Kind::Player => (nil(), T::Nothing),
            _ => (raw("self"), T::Sprite),
        }
    }
    /// One of the script's own variables.
    fn var(&self, n: &str) -> Expr {
        if self.is_class {
            dot(raw("self"), n)
        } else if self.kind == Kind::Actor && self.set.shown.contains(n) {
            dot(raw("shared"), n)
        } else {
            ident(&Self::own(n))
        }
    }
    fn learn(&mut self, n: &str, t: &T) {
        if let Some(g) = self.globals.get_mut(n) {
            if *g == T::Any || matches!(g, T::List(x) if **x == T::Any || **x == T::Num && *t == T::list(T::Ms)) || *g == T::Num && *t == T::Ms {
                *g = t.clone();
            }
        }
    }

    // ------------------------------------------------------------- names

    /// The dotted name of something of the engine's.
    fn path(&self, e: &Expr) -> Option<String> {
        Some(match &e.kind {
            K::Ident(n) if self.local(n).is_none() && !self.globals.contains_key(&**n) && n.starts_with(|c: char| c.is_ascii_uppercase()) => n.to_string(),
            K::Field(o, f, _) => format!("{}.{f}", self.path(o)?),
            _ => return None,
        })
    }

    /// A dotted name that starts with something known.
    fn rooted(&mut self, p: &str) -> bool {
        p.match_indices('.').map(|(i, _)| i).chain([p.len()]).any(|i| self.known(&p[..i]).is_some())
    }

    fn known(&mut self, p: &str) -> Option<V> {
        let v = |c: &str, t: T| Some((raw(c), t));
        if let Some(c) = p.strip_prefix("FlxEase.") {
            return v(&ease_lit(c)?, T::Any);
        }
        if let Some(c) = p.strip_prefix("FlxColor.") {
            return Some((text(&c.to_lowercase()), T::Str));
        }
        if let Some(s) = p.strip_prefix("ConversationState.").or_else(|| p.strip_prefix("FreeplayDJState.")) {
            return Some((text(&snake(s)), T::Str));
        }
        if let Some((e, x)) = p.split_once('.') {
            if self.set.enums.get(e).is_some_and(|v| v.iter().any(|y| **y == *x)) {
                return v(&format!("{e}::{x}"), T::Any);
            }
        }
        match p {
            "PlayState.instance" => v("song", T::Game),
            "PlayStatePlaylist.isStoryMode" => v("song.story", T::Bool),
            "GameOverSubState.instance" => v("game_over", T::GameOver),
            "GameOverSubState.musicSuffix" => v("game_over.music_suffix", T::Str),
            "GameOverSubState.blueBallSuffix" => v("game_over.sound_suffix", T::Str),
            "GameOverSubState.animationSuffix" => v("game_over.anim_suffix", T::Str),
            "PauseSubState.musicSuffix" => v("song.pause_music_suffix", T::Str),
            "FlxG.camera" => v("cam.world", T::Cam),
            "FlxG.width" => v("screen.width", T::Num),
            "FlxG.height" => v("screen.height", T::Num),
            "FlxG.elapsed" => v("screen.dt", T::Num),
            "FlxG.sound.music" => v("sound.music_track", T::Sound),
            "Conductor.instance" => v("song", T::Beat),
            "Preferences.naughtyness" => v("options.naughty", T::Bool),
            "Preferences.subtitles" => v("options.subtitles", T::Bool),
            "Preferences.controlsScheme" => Some((text(""), T::Str)),
            "ControlsHandler.usingExternalInputDevice" | "HapticUtil.hapticsAvailable" | "Constants.CENSOR_EXPLETIVES" => Some((flag(false), T::Bool)),
            "Constants.MS_PER_SEC" => Some((num(1000.0), T::Num)),
            "Constants.PIXEL_ART_SCALE" => Some((num(6.0), T::Num)),
            "CharacterType.BF" => Some((text("player"), T::Str)),
            "CharacterType.DAD" => Some((text("opponent"), T::Str)),
            "CharacterType.GF" => Some((text("spectator"), T::Str)),
            "CharacterType.OTHER" => Some((text("other"), T::Str)),
            "CutsceneType.ENDING" | "CutsceneType.STARTING" | "Paths.currentLevel" => Some((nil(), T::Gone)),
            "BlendMode.ADD" => Some((text("add"), T::Str)),
            "FullScreenScaleMode.wideScale.x" | "FullScreenScaleMode.wideScale.y" => Some((num(1.0), T::Num)),
            "WiggleEffectType.DREAMY" => Some((text("dreamy"), T::Str)),
            // (No notch to make room for.)
            "FreeplayState.CUTOUT_WIDTH" => Some((num(0.0), T::Num)),
            "FreeplayState.DJ_POS_MULTI" => Some((num(0.44), T::Num)),
            "Math.PI" => Some((num(std::f64::consts::PI), T::Num)),
            "FlxG.debugger" | "FlxG.console" | "FlxG.sound.list" | "Save.instance" | "SongRegistry.instance" => Some((nil(), T::Gone)),
            _ => None,
        }
    }

    /// A field of a value.
    fn member(&mut self, o: Expr, t: &T, f: &str, safe: bool) -> V {
        let g = |n: &str, t: T| (dot_safe(o.clone(), n, safe), t);
        let c = |n: &str, t: T| (raw(n), t);
        if f == "length" && !matches!(t, T::Sound) {
            return (method(o, "len", vec![]), T::Num);
        }
        match (t, f) {
            (T::Gone, _) => (nil(), T::Gone),
            (T::Talk, _) => match f {
                "state" => g("state", T::Str),
                "currentSpeaker" => g("speaker", T::Talker),
                "music" => g("music", T::TalkMusic),
                "currentDialogueBox" => c("dialogue.box", T::TalkBox),
                "alpha" => g("alpha", T::Num),
                _ => self.bad(format!("Conversation.{f}")),
            },
            (T::Talker, "id") => (o, T::Str),
            (T::TalkBox, _) => match f {
                "textDisplay" => c("dialogue.text", T::TalkText),
                "x" | "y" | "alpha" => g(f, T::Num),
                _ => self.bad(format!("DialogueBox.{f}")),
            },
            (T::TalkText, "visible") => g(f, T::Bool),
            (T::TalkText, "text") => g(f, T::Str),
            (T::Dj, _) => match f {
                "currentState" => g("state", T::Str),
                "timeIdling" => g("idle_time", T::Num),
                "seenIdleEasterEgg" => g("seen_egg", T::Bool),
                "IDLE_EGG_PERIOD" => g("egg_time", T::Num),
                "IDLE_CARTOON_PERIOD" => g("cartoon_time", T::Num),
                "characterId" => c("freeplay.character", T::Str),
                "playableCharData" => (o, T::DjData),
                "animation" | "anim" => (o, T::Anim(Box::new(T::Dj))),
                "library" => (o, T::DjLib),
                "onIntroDone" => (o, T::DjIntro),
                _ => self.bad(format!("FreeplayDJ.{f}")),
            },
            (T::DjSym, "timeline") => (o, T::DjSym),
            (T::DjLabel, "index") => (o, T::Num),
            (T::Card, _) => match f {
                "pinkBack" => g("back", T::Sprite),
                "orangeBackShit" => g("bar", T::Sprite),
                "alsoOrangeLOL" => g("bar_left", T::Sprite),
                "confirmGlow" => g("confirm_glow", T::Sprite),
                "confirmGlow2" => g("confirm_glow2", T::Sprite),
                "confirmTextGlow" => g("text_glow", T::Sprite),
                "backingTextYeah" => g("yeah_text", T::Sprite),
                "cardGlow" => g("flash", T::Sprite),
                "currentCharacter" => c("freeplay.character", T::Str),
                "instance" => (o, T::CardHost),
                _ => self.bad(format!("BackingCard.{f}")),
            },
            (T::CardHost, "backingImage") => g("backing", T::Sprite),
            // (It takes the picture's colour.)
            (T::CardHost, "angleMaskShader") => (nil(), T::Gone),
            (T::Capsule, "freeplayData") => (o, T::Capsule),
            (T::Capsule, "levelId") => (dot(o, "week"), T::Str),
            (T::Capsule, "songId") => (dot(o, "song"), T::Str),
            (T::Scroll, "x" | "y" | "alpha" | "width" | "height") => g(f, T::Num),
            (T::Scroll, "visible") => g(f, T::Bool),
            (T::Scroll, "funnyColor" | "color") => g("color", T::Str),
            (T::Scroll, "speed") => g("speed_x", T::Speed),
            (T::Game, _) => match f {
                "currentStage" => c("stage", T::Stage),
                "currentSong" => c("song", T::Song),
                "currentVariation" => c("song.variation", T::Str),
                "camGame" => c("cam.world", T::Cam),
                "camHUD" => c("cam.hud", T::Cam),
                "camCutscene" => c("cam.top", T::Cam),
                "health" => c("stats.health", T::Num),
                "isPracticeMode" => c("stats.practice", T::Bool),
                "isInCutscene" => c("song.cutscene", T::Bool),
                "mayPauseGame" => c("song.can_pause", T::Bool),
                "isPlayerDying" => c("song.game_over", T::Bool),
                "isChartingMode" => c("song.testing", T::Bool),
                "disableKeys" => c("input.locked", T::Bool),
                "cameraFollowPoint" => c("cam.follow", T::Point),
                "playerStrumline" => c("strum.player", T::Strum),
                "opponentStrumline" => c("strum.opponent", T::Strum),
                "vocals" => c("song", T::Voices),
                "controls" => c("input", T::Any),
                "iconP1" => c("hud.icon_player", T::Sprite),
                "iconP2" => c("hud.icon_opponent", T::Sprite),
                "subtitles" => c("hud.subtitles", T::Gone),
                "comboPopUps" => c("hud", T::Any),
                "justUnpaused" | "isMinimalMode" => (flag(false), T::Bool),
                "currentDifficulty" => c("song.difficulty", T::Str),
                _ => self.bad(format!("PlayState.{f}")),
            },
            (T::Voices, "playerVolume") => c("song.player_track.volume", T::Num),
            (T::Voices, "opponentVolume") => c("song.opponent_track.volume", T::Num),
            (T::Song, "id") => c("song.id", T::Str),
            (T::Song, "variation") => c("song.variation", T::Str),
            (T::Beat, "songPosition") => c("song.time", T::Ms),
            (T::Beat, "beatLengthMs") => (bin(BinOp::Div, raw("60.0"), raw("song.bpm")), T::Ms),
            (T::Beat, "bpm") => c("song.bpm", T::Num),
            (T::Beat, "currentBeat") => c("song.beat", T::Num),
            (T::Clock, "bpm") => g("bpm", T::Num),
            (T::Clock, "currentBeat") => g("beat", T::Num),
            (T::Clock, "songPosition") => g("time", T::Ms),
            (T::Tempo, _) => (o, T::Tempo),
            (T::Clock, "onBeatHit") => (o, T::Clock),
            (T::Stage, "members") => c("stage.items", T::list(T::Sprite)),
            (T::Stage, "instance") => (o, T::Stage),
            (T::GameOver, _) => match f {
                "mustNotExit" => g("locked", T::Bool),
                "hasPlayedDeathQuote" => g("quote_played", T::Bool),
                "cameraFollowPoint" => (raw("game_over.focus"), T::Point),
                "boyfriend" => c("player", T::Actor),
                _ => self.bad(format!("GameOverSubState.{f}")),
            },
            (T::Ev, _) => match f {
                "elapsed" => g("dt", T::Num),
                "beat" | "step" => g(f, T::Num),
                "note" => g("note", T::Note),
                "judgement" => g("rating", T::Str),
                "healthChange" => g("health_change", T::Num),
                "eventCanceled" => g("cancelled", T::Bool),
                // A slip of V-Slice's: there's no such field, so it's never true.
                "eventcanceled" => (flag(false), T::Bool),
                "eventData" => (o, T::Ev),
                "eventKind" => g("name", T::Str),
                "value" => g("params", T::Map),
                "targetState" => (nil(), T::Gone),
                "conversation" => c("dialogue", T::Talk),
                "capsule" => (o, T::Capsule),
                "difficultyId" => g("difficulty", T::Str),
                "variationId" => g("variation", T::Str),
                _ => self.bad(format!("event.{f}")),
            },
            (T::Note, _) => match f {
                "noteData" => (o, T::Note),
                "kind" => g("kind", T::Str),
                "time" | "strumTime" => g("time", T::Ms),
                "length" => g("length", T::Ms),
                "data" | "direction" => g("lane", T::Num),
                _ => self.bad(format!("note.{f}")),
            },
            (T::Strum, "x" | "y" | "visible" | "alpha" | "width") => g(f, T::Num),
            (T::Strum, "members") => (method(o, "lanes", vec![]), T::list(T::Sprite)),
            (T::Point, "x") => (ex(K::Index(Box::new(o), Box::new(raw("0")))), T::Num),
            (T::Point, "y") => (ex(K::Index(Box::new(o), Box::new(raw("1")))), T::Num),
            (T::Pt(p, _), "x" | "y") => match (*p, f) {
                ("focus", "x") => (dot(o, "focus_x"), T::Num),
                ("focus", _) => (dot(o, "focus_y"), T::Num),
                ("home", "x") => (dot(o, "home_left"), T::Num),
                ("home", _) => (dot(o, "home_top"), T::Num),
                ("frame", _) => self.bad("frame.x"),
                (p, f) => (dot(o, &format!("{p}_{f}")), T::Num),
            },
            (T::Pt("frame", s), "offset") => (o, T::Pt("frame_offset", s.clone())),
            (T::Anim(_), _) => match f {
                "curAnim" => (o, t.clone()),
                "onFrameLabel" => g("on_anim_label", T::Any),
                "name" => g("anim", T::Str),
                "curFrame" => g("frame", T::Num),
                "numFrames" => g("frame_count", T::Num),
                "finished" => g("anim_done", T::Bool),
                "looped" => g("loops", T::Bool),
                "isPlaying" => g("playing", T::Bool),
                "onFinish" | "finishCallback" => g("on_anim_done", T::Any),
                "onFrameChange" | "callback" => g("on_anim_frame", T::Any),
                _ => self.bad(format!("animation.{f}")),
            },
            (T::Sound, "volume" | "length" | "playing") => g(f, if f == "length" { T::Ms } else { T::Num }),
            (T::Sound, "time") => g("time", T::Ms),
            (T::Cam, "zoom" | "visible" | "alpha" | "angle") => g(f, T::Num),
            (T::Cam, "targetOffset") => (raw("cam"), T::Pt("offset", Box::new(T::Cam))),
            (T::Cam, "scroll") => (o, T::Pt("scroll", Box::new(T::Cam))),
            (T::Cam, "filters") => g("shaders", T::list(T::Shader)),
            (T::Timers, "running") => (not(dot(o, "paused")), T::Bool),
            // It's lit where it's put.
            (T::Shader, "attachedSprite") => (nil(), T::Gone),
            (T::Shader, _) => {
                let n = match f {
                    "maskThreshold" => "mask_threshold",
                    "useAltMask" => "use_mask",
                    "baseBrightness" => "brightness",
                    "baseHue" => "hue",
                    "baseContrast" => "contrast",
                    "baseSaturation" => "saturation",
                    "rainColor" => "color",
                    "darkenAmount" => "darken",
                    "truckLightStrength" => "truck_light",
                    "pulseLightStrength" => "pulse_light",
                    "pulseLightColor" => "pulse_color",
                    "puddleY" => "puddle_y",
                    "puddleScaleY" => "puddle_scale",
                    "spriteMode" => "on_sprite",
                    "scale" => "size",
                    "hue" | "saturation" | "brightness" | "contrast" | "angle" | "distance" | "threshold" | "strength" | "amount" | "intensity" | "color" => f,
                    _ => return self.bad(format!("shader.{f}")),
                };
                g(n, T::Num)
            }
            (T::Actor, "x") => g("left", T::Num),
            (T::Actor, "y") => g("top", T::Num),
            (T::Actor, _) if matches!(f, "holdTimer" | "hasDanced" | "danceEvery" | "characterId" | "characterName" | "characterType" | "cameraFocusPoint" | "globalOffsets" | "originalPosition" | "characterOrigin" | "debug" | "idleSuffix" | "canPlayOtherAnims") => match f {
                "holdTimer" => g("hold_time", T::Num),
                "hasDanced" => g("danced", T::Bool),
                "danceEvery" => g("dance_every", T::Num),
                "characterId" | "characterName" => g("id", T::Str),
                "characterType" => g("slot", T::Str),
                "cameraFocusPoint" => (o, T::Pt("focus", Box::new(T::Actor))),
                "globalOffsets" => g("anchor", T::list(T::Num)),
                "originalPosition" => (o, T::Pt("home", Box::new(T::Actor))),
                "idleSuffix" => g("idle_suffix", T::Str),
                "canPlayOtherAnims" => (not(dot(o, "holding")), T::Bool),
                "characterOrigin" => g("feet", T::Point),
                _ => (flag(false), T::Bool),
            },
            (T::Actor, _) if self.set.shown.contains(f) => (dot(raw("shared"), f), self.types.get(f).cloned().unwrap_or(T::Any)),
            (T::Inst(c), _) if self.inst_has(c, f) => g(f, self.field_type(f)),
            (T::Text, "borderColor") => g("outline_color", T::Str),
            (T::Text, "borderSize") => g("outline", T::Num),
            (T::Text, "text") => g("text", T::Str),
            (T::Group, "members" | "group") => (if f == "group" { o } else { dot(o, "members") }, if f == "group" { T::Group } else { T::list(T::Sprite) }),
            (T::Group, "snd") => (nil(), T::Gone),
            (t, _) if t.drawn() => {
                let b = Box::new(t.clone());
                match f {
                    "x" | "y" | "width" | "height" | "angle" | "alpha" => g(f, T::Num),
                    "visible" => g(f, T::Bool),
                    "name" => g(f, T::Str),
                    "color" => g(f, T::Str),
                    "blend" => g(f, T::Str),
                    "shader" => g(f, T::Shader),
                    "zIndex" => g("order", T::Num),
                    "flipX" => g("flip", T::Bool),
                    "flipY" => g("flip_y", T::Bool),
                    "antialiasing" => g("smooth", T::Bool),
                    "angularVelocity" => g("spin", T::Num),
                    "angularDrag" => g("spin_drag", T::Num),
                    "frameWidth" => g("frame_width", T::Num),
                    "frameHeight" => g("frame_height", T::Num),
                    "idleSuffix" => g("idle_suffix", T::Str),
                    "alive" | "exists" => g("alive", T::Bool),
                    "scrollX" => g("tile_x", T::Num),
                    "scrollY" => g("tile_y", T::Num),
                    "camera" | "cameras" => g("camera", T::Cam),
                    "superClass" => (o, t.clone()),
                    "transformMatrix" => g("transform", T::Map),
                    "matrixExposed" => (nil(), T::Gone),
                    "animation" | "anim" => (o, T::Anim(b)),
                    "scale" => (o, T::Pt("scale", b)),
                    "scrollFactor" => (o, T::Pt("parallax", b)),
                    "velocity" => (o, T::Pt("velocity", b)),
                    "acceleration" => (o, T::Pt("acceleration", b)),
                    "drag" => (o, T::Pt("drag", b)),
                    "offset" => (o, T::Pt("offset", b)),
                    "origin" => (o, T::Pt("origin", b)),
                    "frame" => (o, T::Pt("frame", b)),
                    _ if matches!(t, T::Sprite) && self.set.classes.keys().any(|c| self.inst_has(c, f)) => g(f, self.field_type(f)),
                    // Kept by the engine.
                    "active" | "useRenderTexture" | "pixelPerfectRender" | "pixelPerfectPosition" | "ignoreExclusionPref" | "frames" | "pixels" => (nil(), T::Gone),
                    _ => self.bad(format!("{}.{f}", type_word(t))),
                }
            }
            (T::List(_), "notes") => (o, t.clone()),
            (T::Elem, "active") => (nil(), T::Gone),
            (T::Map | T::List(_), _) => g(f, T::Any),
            (T::Any, "x" | "y" | "visible" | "alpha" | "color" | "name" | "time" | "callback") => g(f, T::Any),
            _ if is_raw(&o, "input") && f == "CUTSCENE_ADVANCE" => (fun("input.just_pressed", vec![text("cutscene_advance")]), T::Bool),
            _ if is_raw(&o, "hud") && f == "offsets" => (raw("hud.rating_offset"), T::Point),
            _ => {
                let w = type_word(t);
                self.bad(format!("{w}.{f} (`{}`)", print(&o)))
            }
        }
    }

    /// What a field of another class is, by what its file says.
    fn field_type(&self, f: &str) -> T {
        self.types.get(f).cloned().filter(|t| *t != T::Any).unwrap_or_else(|| self.set.fields.get(f).cloned().unwrap_or(T::Any))
    }

    fn inst_has(&self, class: &str, f: &str) -> bool {
        self.set.classes.get(class).is_some_and(|c| self.set.chain(c).0.iter().any(|c| c.fields.iter().any(|x| *x.name == *f)))
    }

    fn name(&mut self, x: &Expr, n: &str) -> V {
        if n.starts_with('\u{1}') {
            return (x.clone(), T::Any);
        }
        if let Some((t, w)) = self.local(n) {
            return (ident(&w.clone()), t.clone());
        }
        if let Some(t) = self.globals.get(n).cloned() {
            return (self.var(n), t);
        }
        // Lists of files to have ready: the engine loads what it needs.
        if n.starts_with("CACHE_") {
            return (nil(), T::Gone);
        }
        if let Some((d, _)) = find_method(&self.chain, 0, n) {
            let w = self.want(d, n);
            return (if self.is_class { dot(raw("self"), n) } else { ident(&w) }, T::Any);
        }
        match (n, self.kind) {
            ("currentStage", _) => (raw("stage"), T::Stage),
            // A slip of V-Slice's: there's no event here.
            ("event", _) => (nil(), T::Gone),
            _ => {
                let (o, t) = self.me();
                self.member(o, &t, n, false)
            }
        }
    }

    // ------------------------------------------------------------ values

    fn e(&mut self, e: &Expr) -> Expr {
        let v = self.expr(e);
        whole(v)
    }
    fn all(&mut self, a: &[Expr]) -> Vec<Expr> {
        a.iter().map(|x| self.e(x)).collect()
    }
    fn expr(&mut self, x: &Expr) -> V {
        let (mut e, t) = self.expr_inner(x);
        if e.line == 0 {
            e.line = x.line;
        }
        (e, t)
    }
    /// A value in seconds, given one in milliseconds.
    fn secs(&mut self, e: &Expr) -> Expr {
        let v = self.expr(e);
        in_secs(v)
    }

    fn expr_inner(&mut self, x: &Expr) -> V {
        if let Some(p) = self.path(x) {
            if let Some(v) = self.known(&p) {
                return v;
            }
        }
        match &x.kind {
            K::Const(Const::Str(_)) => (x.clone(), T::Str),
            K::Const(Const::Bool(_)) => (x.clone(), T::Bool),
            K::Const(Const::Null) => (x.clone(), T::Any),
            K::Const(_) => (x.clone(), T::Num),
            K::Interp(parts) => {
                let p = parts
                    .iter()
                    .map(|p| match p {
                        InterpPart::Lit(s) => InterpPart::Lit(s.clone()),
                        InterpPart::Expr(e) => InterpPart::Expr(self.e(e)),
                    })
                    .collect();
                (ex(K::Interp(p)), T::Str)
            }
            K::This | K::Super => self.me(),
            K::Ident(n) => self.name(x, n),
            K::Field(o, f, safe) => {
                if matches!(o.kind, K::This) {
                    if self.globals.contains_key(&**f) {
                        return (self.var(f), self.globals[&**f].clone());
                    }
                    if self.has_fn(f) {
                        return self.name(x, f);
                    }
                }
                if let Some(p) = self.path(x) {
                    if !self.rooted(&p) {
                        return self.bad(p);
                    }
                }
                let (o, t) = self.expr(o);
                // These are always there.
                let safe = *safe && !t.always() && !matches!(t, T::Actor | T::Note | T::Capsule);
                self.member(o, &t, f, safe)
            }
            K::Index(o, i) => {
                let (o, t) = self.expr(o);
                let i = self.e(i);
                if t == T::Point || is_raw(&o, "self") {
                    return (ex(K::Index(Box::new(o), Box::new(i))), T::Num);
                }
                (method(o, "get", vec![i]), if let T::List(t) = t { *t } else { T::Any })
            }
            K::Call(f, a) => self.call(f, a),
            K::New(c, a) => self.make(c, a),
            K::Bin(op @ (BinOp::And | BinOp::Or), a, b) => {
                let (a, b) = (self.e(a), self.e(b));
                let stop = *op == BinOp::Or;
                match (lit_bool(&a), lit_bool(&b)) {
                    (Some(v), _) => (if v == stop { a } else { b }, T::Bool),
                    (_, Some(v)) => (if v == stop { b } else { a }, T::Bool),
                    _ => (bin(*op, a, b), T::Bool),
                }
            }
            K::Bin(op @ (BinOp::Eq | BinOp::Ne), a, b) => {
                let (l, r) = (self.expr(a), self.expr(b));
                for (x, other) in [(&l, &r), (&r, &l)] {
                    if is_null(&other.0) && other.1 != T::Gone {
                        match x.1 {
                            _ if x.1.always() => return (flag(*op == BinOp::Ne), T::Bool),
                            T::Capsule => return (bin(*op, dot(x.0.clone(), "song"), nil()), T::Bool),
                            T::Actor if matches!(&x.0.kind, K::Ident(_)) && is_slot(&x.0) => return (bin(*op, dot(x.0.clone(), "id"), nil()), T::Bool),
                            _ => {}
                        }
                    }
                    if x.1 == T::Gone {
                        return (flag(*op == BinOp::Eq && is_null(&other.0)), T::Bool);
                    }
                }
                if let (Some(a), Some(b)) = (lit_str(&l.0), lit_str(&r.0)) {
                    return (flag((a == b) == (*op == BinOp::Eq)), T::Bool);
                }
                let (l, r) = level(l, r);
                (bin(*op, l, r), T::Bool)
            }
            K::Bin(op, a, b) => {
                let (l, r) = (self.expr(a), self.expr(b));
                self.binary(*op, l, r)
            }
            K::Assign(op, t, v) => self.assign(*op, t, v),
            K::Unop(o @ (UnOp::Inc | UnOp::Dec), p, v) => {
                let v = self.place(v).0;
                (ex(K::Unop(*o, *p, Box::new(v))), T::Num)
            }
            K::Unop(UnOp::Not, _, v) => (not(self.e(v)), T::Bool),
            K::Unop(o, p, v) => {
                let (v, t) = self.expr(v);
                (ex(K::Unop(*o, *p, Box::new(v))), t)
            }
            K::Ternary(c, a, b) => {
                let c = self.e(c);
                let ((a, ta), (b, tb)) = (self.expr(a), self.expr(b));
                match lit_bool(&c) {
                    Some(true) => (a, ta),
                    Some(false) => (b, tb),
                    None => (ex(K::Ternary(Box::new(c), Box::new(a), Box::new(b))), if ta == T::Any { tb } else { ta }),
                }
            }
            K::If(c, a, b) => {
                let c = self.e(c);
                let a = if lit_bool(&c) == Some(false) { ex(K::Block(vec![])) } else { self.scoped(a) };
                let b = match b {
                    Some(b) if lit_bool(&c) != Some(true) => Some(Box::new(self.scoped(b))),
                    _ => None,
                };
                (ex(K::If(Box::new(c), Box::new(a), b)), T::Any)
            }
            K::Block(v) => {
                self.scopes.push(HashMap::new());
                let v = v.iter().map(|s| self.e(s)).collect();
                self.scopes.pop();
                (ex(K::Block(tidy(v))), T::Any)
            }
            K::Var(_) if named_function(x).is_some() => {
                let Some(d) = named_function(x).cloned() else { return (nil(), T::Any) };
                let n = self.declare(&d.name, T::Any);
                let f = self.func(&d, None);
                (ex(K::Var(vec![(n.into(), Some(ex(K::Function(Rc::new(FuncDef { name: "".into(), ..f })))))])), T::Any)
            }
            K::Var(vars) => {
                let mut out = vec![];
                for (n, init) in vars {
                    let (v, t) = match init {
                        Some(i) => {
                            let (v, t) = self.expr(i);
                            (Some(v), t)
                        }
                        None => (None, T::Any),
                    };
                    let mut t = t;
                    if matches!(&t, T::List(x) if **x == T::Any) || t == T::Num {
                        if let Some(d) = self.types.get(&**n) {
                            t = d.clone();
                        }
                    }
                    if matches!(t, T::Gone | T::PlayerData) {
                        if let Some(s) = self.scopes.last_mut() {
                            let w = if t == T::Gone { n.to_string() } else { "freeplay".to_owned() };
                            s.insert(n.to_string(), (t, w));
                        }
                        continue;
                    }
                    let w = self.declare(n, t);
                    out.push((Rc::from(w), v));
                }
                (if out.is_empty() { nil() } else { ex(K::Var(out)) }, T::Any)
            }
            K::Function(d) => (ex(K::Function(Rc::new(self.func(d, None)))), T::Any),
            K::Return(v) => {
                let v = v.as_ref().map(|v| self.expr(v));
                if let Some((_, t)) = &v {
                    let n = self.at.1.clone();
                    if *t != T::Any && !n.is_empty() {
                        self.returns.entry(n).or_insert_with(|| t.clone());
                    }
                }
                (ex(K::Return(v.map(|v| Box::new(whole(v))))), T::Any)
            }
            K::Break | K::Continue => (x.clone(), T::Any),
            K::Throw(v) => (ex(K::Throw(Box::new(self.e(v)))), T::Any),
            K::Try(b, _) => (ex(K::Try(Box::new(self.scoped(b)), vec![])), T::Any),
            K::While(c, b, d) => {
                let c = self.e(c);
                (ex(K::While(Box::new(c), Box::new(self.scoped(b)), *d)), T::Any)
            }
            K::For(k, v, it, b) => {
                let (it, t) = self.expr(it);
                let vt = match t {
                    T::List(t) => *t,
                    T::Gone => return (nil(), T::Gone),
                    _ => T::Any,
                };
                self.scopes.push(HashMap::new());
                let k = k.as_ref().map(|k| Rc::from(self.declare(k, T::Any)));
                let v = self.declare(v, vt);
                let b = self.scoped(b);
                self.scopes.pop();
                (ex(K::For(k, v.into(), Box::new(it), Box::new(b))), T::Any)
            }
            K::Range(a, b) => (ex(K::Range(Box::new(self.e(a)), Box::new(self.e(b)))), T::list(T::Num)),
            K::Switch(s, cases, d) => {
                let s = self.e(s);
                if is_null(&s) {
                    // Nothing to match: what's left is the "none of these".
                    return (d.as_ref().map_or_else(|| ex(K::Block(vec![])), |d| self.scoped(d)), T::Any);
                }
                let mut out: Vec<Case> = vec![];
                for c in cases {
                    let values = c.values.iter().map(|v| if matches!(&v.kind, K::Ident(n) if &**n == "_") { v.clone() } else { self.e(v) }).collect();
                    let guard = c.guard.as_ref().map(|g| self.e(g));
                    let body = self.scoped(&c.body);
                    out.push(Case { values, guard, body });
                }
                let d = d.as_ref().map(|d| Box::new(self.scoped(d))).filter(|d| !empty(d));
                // Cases that do nothing, unless there's a "none of these".
                if d.is_none() {
                    out.retain(|c| !empty(&c.body));
                }
                if simple(&s) && out.iter().all(|c| c.guard.is_none() && !c.values.iter().any(|v| matches!(&v.kind, K::Ident(n) if &**n == "_"))) {
                    // `if x == a || x == b { ... } else if ...`
                    let mut rest = d;
                    for c in out.into_iter().rev() {
                        let mut all: Vec<Expr> = vec![];
                        for v in c.values {
                            alternatives(v, &mut all);
                        }
                        let test = all.into_iter().map(|v| bin(BinOp::Eq, s.clone(), v)).reduce(|a, b| bin(BinOp::Or, a, b));
                        let Some(test) = test else { continue };
                        rest = Some(Box::new(ex(K::If(Box::new(test), Box::new(c.body), rest))));
                    }
                    return (rest.map_or_else(|| ex(K::Block(vec![])), |r| *r), T::Any);
                }
                (ex(K::Switch(Box::new(s), out, d)), T::Any)
            }
            K::Array(v) => {
                let vs: Vec<V> = v.iter().map(|x| self.expr(x)).filter(|v| v.1 != T::Gone).collect();
                let t = vs.first().map_or(T::Any, |v| v.1.clone());
                let t = if vs.iter().all(|v| v.1 == t) { t } else { T::Any };
                (list(vs.into_iter().map(|v| colour(&v.0).unwrap_or_else(|| whole(v))).collect()), T::list(t))
            }
            K::Map(v) => {
                let v = v.iter().map(|(a, b)| (self.e(a), self.e(b))).collect();
                (ex(K::Map(v)), T::Map)
            }
            K::Object(v) => (ex(K::Object(v.iter().map(|(k, x)| (k.clone(), self.e(x))).collect())), T::Map),
            K::Comprehension(b) => (ex(K::Comprehension(Box::new(self.scoped(b)))), T::list(T::Any)),
            K::Cast(v) => self.expr(v),
            K::Is(v, ty) => (ex(K::Is(Box::new(self.e(v)), ty.clone())), T::Any),
        }
    }

    fn binary(&mut self, op: BinOp, l: V, r: V) -> V {
        if l.1 == T::Str || r.1 == T::Str {
            if op == BinOp::Add {
                if let (Some(a), Some(b)) = (lit_str(&l.0), lit_str(&r.0)) {
                    return (text(&format!("{a}{b}")), T::Str);
                }
                return (bin(op, whole(l), whole(r)), T::Str);
            }
        }
        if l.1 == T::Ms || r.1 == T::Ms {
            match op {
                BinOp::Add | BinOp::Sub | BinOp::Mod => return (bin(op, in_secs(l), in_secs(r)), T::Ms),
                BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => return (bin(op, in_secs(l), in_secs(r)), T::Bool),
                BinOp::Div if l.1 == T::Ms && lit_num(&r.0) == Some(1000.0) => return (l.0, T::Num),
                BinOp::Div if l.1 == r.1 => return (bin(op, l.0, r.0), T::Num),
                _ => {}
            }
        }
        let t = match op {
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => T::Bool,
            BinOp::NullCoal => l.1.clone(),
            _ => T::Num,
        };
        if op == BinOp::NullCoal && l.1 == T::Bool {
            return l;
        }
        let (a, b) = (in_ms(l), in_ms(r));
        if let (BinOp::Div, Some(x), Some(y)) = (op, lit_num(&a), lit_num(&b)) {
            if (x / y).is_finite() && x.fract() == 0.0 {
                // `1 / 24`: written so it isn't a whole number.
                return (bin(op, num(x), b), t);
            }
        }
        // Nothing times something, as the notch's width is.
        match (op, lit_num(&a), lit_num(&b)) {
            (BinOp::Mul, Some(x), Some(y)) if x == 0.0 || y == 0.0 => return (num(0.0), t),
            (BinOp::Add, Some(x), Some(y)) | (BinOp::Sub, Some(x), Some(y)) if x == 0.0 => return (num(if op == BinOp::Add { y } else { -y }), t),
            _ => {}
        }
        // Multiplying by one, as the widescreen scale here does.
        if op == BinOp::Mul && matches!(b.kind, K::Const(Const::Float(f)) if f == 1.0) {
            return (a, t);
        }
        (bin(op, a, b), t)
    }

    /// A body with names of its own.
    fn scoped(&mut self, e: &Expr) -> Expr {
        self.scopes.push(HashMap::new());
        let v = match &e.kind {
            K::Block(v) => v.iter().map(|s| self.e(s)).collect(),
            _ => vec![self.e(e)],
        };
        self.scopes.pop();
        ex(K::Block(tidy(v)))
    }

    /// A function; `typed` gives what its parameters are.
    fn func(&mut self, d: &FuncDef, typed: Option<&[T]>) -> FuncDef {
        self.scopes.push(HashMap::new());
        let mut args = vec![];
        let bare = !self.is_class && typed.is_none() && matches!(&*self.at.1, "onCreate" | "onAdd") && self.scopes.len() == 1;
        for (i, a) in d.args.iter().enumerate().filter(|_| !bare) {
            let t = typed.and_then(|t| t.get(i)).cloned().unwrap_or(T::Any);
            // An event is always `e` (its hook's).
            let name = if self.types.get(&*a.name) == Some(&T::Ev) && !self.at.1.is_empty() {
                if let Some(s) = self.scopes.last_mut() {
                    s.insert(a.name.to_string(), (T::Ev, "e".into()));
                }
                "e".to_owned()
            } else {
                self.declare(&a.name, t)
            };
            let default = a.default.as_ref().filter(|d| !is_null(d)).map(|d| self.e(d));
            args.push(Arg { name: name.into(), opt: a.opt, default });
        }
        let mut b = &d.body;
        while let K::Return(Some(r)) = &b.kind {
            if !matches!(r.kind, K::Return(_) | K::Block(_)) {
                break;
            }
            b = r;
        }
        let v: Vec<Expr> = match &b.kind {
            K::Block(v) => v.iter().map(|s| self.e(s)).collect(),
            K::Return(_) | K::If(..) | K::For(..) | K::Switch(..) | K::While(..) | K::Assign(..) => vec![self.e(b)],
            _ => {
                let v = self.e(b);
                if is_null(&v) || matches!(&v.kind, K::Object(o) if o.is_empty()) { vec![] } else { vec![ex(K::Return(Some(Box::new(v))))] }
            }
        };
        self.scopes.pop();
        let mut v = tidy(v);
        // (Where it ends anyway.)
        while matches!(v.last().map(|e| &e.kind), Some(K::Return(None))) {
            v.pop();
            v = tidy(v);
        }
        FuncDef { name: d.name.clone(), args, body: ex(K::Block(v)) }
    }

    // ------------------------------------------------------- assignments

    /// Something that can be set.
    fn place(&mut self, e: &Expr) -> V {
        let (v, t) = self.expr(e);
        if let K::Call(f, a) = &v.kind {
            if let (K::Field(o, m, _), [i]) = (&f.kind, a.as_slice()) {
                if &**m == "get" {
                    return (ex(K::Index(o.clone(), Box::new(i.clone()))), t);
                }
            }
        }
        (v, t)
    }

    fn assign(&mut self, op: Option<BinOp>, target: &Expr, value: &Expr) -> V {
        // Sheets come with the picture.
        if let Some((o, "frames")) = field_of(target) {
            if let K::Call(_, a) = &value.kind {
                let o = self.e(o);
                let a = self.e(&a[0]);
                return (method(o, "set_image", vec![a]), T::Any);
            }
        }
        if let (Some((o, "frame")), Some((v, "frame"))) = (field_of(target), field_of(value)) {
            // `picture.imageFrame.frame`.
            if let Some((v, "imageFrame")) = field_of(v) {
                let (o, v) = (self.e(o), self.e(v));
                return (method(o, "set_image", vec![v]), T::Any);
            }
        }
        if let Some((o, "input")) = field_of(target) {
            // `overlay.funnyShit.input = picture.pixels`.
            if let (Some((s, _)), Some((p, "pixels"))) = (field_of(o), field_of(value)) {
                let (s, p) = (self.e(s), self.e(p));
                return (set(dot(s, "image"), p), T::Any);
            }
        }
        let (t, tt) = self.place(target);
        if matches!(tt, T::Gone | T::TalkMusic) || matches!(t.kind, K::Const(_)) {
            return (nil(), T::Any);
        }
        let last = field_of(target).map(|f| f.1.to_owned()).unwrap_or_default();
        // `x.canPlayOtherAnims = v`.
        if let K::Unop(UnOp::Not, _, t) = &t.kind {
            let v = self.e(value);
            return (set((**t).clone(), not(v)), T::Any);
        }
        if matches!(last.as_str(), "cameras") {
            if let K::Array(c) = &value.kind {
                let v = self.e(&c[0]);
                return (set(t, v), T::Any);
            }
        }
        if last == "blend" {
            let v = match lit_int(value).and_then(|i| BLENDS.get(i as usize)) {
                Some(b) => text(b),
                None if is_null(value) => text("normal"),
                None => self.e(value),
            };
            return (set(t, v), T::Any);
        }
        if last.to_lowercase().ends_with("color") {
            if let Some(c) = colour(value) {
                return (set(t, c), T::Any);
            }
        }
        if matches!(tt, T::Anim(_) | T::Pt(..)) {
            return self.bad(format!("{last} = ..."));
        }
        let (v, vt) = self.expr(value);
        if vt == T::Gone {
            // The engine has it already.
            return (nil(), T::Any);
        }
        let n = match &target.kind {
            K::Ident(n) => Some(n.clone()),
            K::Field(o, n, _) if matches!(o.kind, K::This) => Some(n.clone()),
            _ => None,
        };
        if let Some(n) = n.filter(|n| self.local(n).is_none()) {
            if !matches!(vt, T::Any) {
                self.learn(&n, &vt);
            }
        }
        let v = match (&tt, &vt) {
            (T::Speed, _) => leftward(v),
            (T::Ms, _) => in_secs((v, vt.clone())),
            (T::Any | T::Num, T::Ms) if matches!(target.kind, K::Ident(_)) => v,
            (_, T::Ms) => in_ms((v, T::Ms)),
            _ => whole((v, vt.clone())),
        };
        // `cam.follow` is moved as a whole.
        if let K::Index(o, i) = &t.kind {
            if is_raw(o, "cam.follow") || is_raw(o, "game_over.focus") {
                let ns = if is_raw(o, "cam.follow") { "cam.follow_" } else { "game_over.focus_" };
                return (ex(K::Assign(op, Box::new(raw(&format!("{ns}{}", if is_raw(i, "0") { "x" } else { "y" }))), Box::new(v))), T::Any);
            }
        }
        (ex(K::Assign(op, Box::new(t), Box::new(v))), vt)
    }

    // ------------------------------------------------------------- calls

    fn ease(&mut self, e: Option<&Expr>) -> Option<Expr> {
        e.filter(|e| !is_null(e)).map(|e| self.e(e))
    }

    /// `f(r)` with `r` written once.
    fn with(&mut self, o: Expr, f: impl FnOnce(Expr) -> Vec<Expr>) -> Expr {
        if simple(&o) {
            return ex(K::Block(f(o)));
        }
        let mut v = vec![ex(K::Var(vec![("it".into(), Some(o))]))];
        v.extend(f(ident("it")));
        ex(K::Block(v))
    }

    fn call(&mut self, f: &Expr, a: &[Expr]) -> V {
        if matches!(f.kind, K::Super) {
            return self.super_new(a);
        }
        // The script's own functions.
        let mine = match &f.kind {
            K::Ident(n) => Some(n.clone()),
            K::Field(o, n, _) if matches!(o.kind, K::This) => Some(n.clone()),
            _ => None,
        };
        if let Some(n) = mine {
            if let Some((_, w)) = self.local(&n) {
                let w = w.clone();
                return (call(ident(&w), self.all(a)), T::Any);
            }
            if self.globals.contains_key(&*n) {
                return (call(self.var(&n), self.all(a)), T::Any);
            }
            if let Some((depth, d)) = find_method(&self.chain, 0, &n) {
                if !(self.kind == Kind::Actor && !self.is_class && matches!(&*n, "playAnimation" | "dance")) {
                    return self.own_call(depth, &n, &d, a);
                }
            }
            if matches!(f.kind, K::Ident(_)) && matches!(&*n, "trace") {
                return (nil(), T::Gone);
            }
            let (o, t) = self.me();
            return self.method_call(o, t, &n, a);
        }
        if let K::Field(o, m, safe) = &f.kind {
            if matches!(o.kind, K::Super) {
                return self.super_call(m, a);
            }
            if let Some(p) = self.path(f) {
                if let Some(v) = self.global_call(&p, a) {
                    return v;
                }
            }
            if let Some(p) = self.path(o) {
                if !self.rooted(&p) {
                    return self.bad(format!("{p}.{m}()"));
                }
            }
            let (o, t) = match &o.kind {
                // `new FlxTimer(manager).start(...)`.
                K::New(c, at) if &**c == "FlxTimer" => {
                    let by = at.first().map(|m| self.e(m)).unwrap_or_else(|| raw("timer"));
                    return self.start_timer(by, a);
                }
                _ => self.expr(o),
            };
            if *safe && !t.always() && !matches!(t, T::Gone | T::Actor | T::Note | T::Capsule | T::Map) && simple(&o) {
                // `x?.stop()`: only if there is one.
                let (v, vt) = self.method_call(o.clone(), t, m, a);
                if vt == T::Gone {
                    return (v, vt);
                }
                return (ex(K::Ternary(Box::new(bin(BinOp::Ne, o, nil())), Box::new(v), Box::new(nil()))), vt);
            }
            return self.method_call(o, t, m, a);
        }
        let f = self.e(f);
        (call(f, self.all(a)), T::Any)
    }

    fn own_call(&mut self, depth: usize, n: &str, d: &FuncDef, a: &[Expr]) -> V {
        let w = self.want(depth, n);
        if !self.is_class && matches!(n, "onCreate" | "onAdd") {
            return (fun(&w, vec![]), T::Any);
        }
        let vs: Vec<V> = a.iter().map(|x| self.expr(x)).collect();
        let p = self.params.entry(format!("{depth}:{n}")).or_insert_with(|| vec![T::Any; d.args.len()]);
        for (p, v) in p.iter_mut().zip(&vs) {
            if *p == T::Any || v.1 == T::Ms {
                *p = v.1.clone();
            }
        }
        let mut v: Vec<Expr> = vs.into_iter().map(whole).collect();
        if !self.is_class {
            v.resize_with(d.args.len().max(v.len()), nil);
        }
        let t = self.returns.get(n).cloned().unwrap_or(T::Any);
        (if self.is_class { method(raw("self"), n, v) } else { fun(&w, v) }, t)
    }

    fn start_timer(&mut self, by: Expr, a: &[Expr]) -> V {
        let t = a.first().map_or(raw("1.0"), |e| self.e(e));
        let f = match a.get(1) {
            Some(e) if !is_null(e) => self.e(e),
            _ => raw("|| {}"),
        };
        // (A function's name is something to run; only a written one can be empty.)
        if is_null(&f) || matches!(&f.kind, K::Function(d) if empty(&d.body)) {
            return (nil(), T::Gone);
        }
        (
            match a.get(2).filter(|k| lit_int(k) != Some(1)) {
                None => method(by, "after", vec![t, f]),
                Some(k) => {
                    let k = self.e(k);
                    method(by, "every", vec![t, k, f])
                }
            },
            T::Timer,
        )
    }

    /// `super(...)` in a constructor.
    fn super_new(&mut self, a: &[Expr]) -> V {
        if !self.is_class {
            return (nil(), T::Gone);
        }
        match self.kind {
            Kind::Group => (raw("super.new()"), T::Any),
            _ => {
                let mut v = vec![nil()];
                let (x, y) = (a.first().map(|e| self.e(e)), a.get(1).map(|e| self.e(e)));
                if x.is_some() || y.is_some() {
                    v.push(opts(vec![("x", x), ("y", y)]));
                }
                (call(raw("super.new"), v), T::Any)
            }
        }
    }

    /// `super.m(...)`: the parent script's version, or the engine's own part.
    fn super_call(&mut self, m: &str, a: &[Expr]) -> V {
        let depth = self.at.0;
        if let Some((d, def)) = find_method(&self.chain, depth + 1, m) {
            return self.own_call(d, m, &def, a);
        }
        if self.is_class {
            return match m {
                "kill" | "revive" => (raw(&format!("super.{m}()")), T::Any),
                _ => (nil(), T::Gone),
            };
        }
        if self.kind.made_for().is_some() {
            return match MENU_HOOKS.iter().find(|h| h.0 == self.kind && h.1 == m) {
                Some(h) if h.3 && self.by_hand => self.bad(format!("super.{m}() in the middle of it")),
                Some(_) => (nil(), T::Gone),
                // (The engine does its part first.)
                None if m == "applyExitMovers" => (nil(), T::Gone),
                None if matches!(m, "new" | "onCreate" | "onDestroy" | "destroy" | "kill") => (nil(), T::Gone),
                None => self.bad(format!("super.{m}()")),
            };
        }
        match (self.kind, m) {
            (Kind::Actor, "onNoteHit" | "onNoteMiss" | "onNoteGhostMiss" | "onNoteHoldDrop") => {
                if self.by_hand {
                    (fun("self.react", vec![raw("e")]), T::Any)
                } else {
                    (nil(), T::Gone)
                }
            }
            (Kind::Actor, "playAnimation") => {
                if self.by_hand {
                    let mut v = self.play_args(a);
                    if let Some(Expr { kind: K::Object(o), .. }) = v.get_mut(1) {
                        o.push(("direct".into(), flag(true)));
                    }
                    (method(raw("self"), "play", v), T::Any)
                } else {
                    (nil(), T::Gone)
                }
            }
            (Kind::Actor, "dance") => {
                if self.by_hand {
                    let f = a.first().map(|e| self.e(e)).unwrap_or_else(|| flag(false));
                    (method(raw("self"), "dance", vec![opts(vec![("force", Some(f)), ("direct", Some(flag(true)))])]), T::Any)
                } else {
                    (nil(), T::Gone)
                }
            }
            (Kind::Actor, "getDeathCameraOffsets") => (raw("self.death_camera"), T::list(T::Num)),
            _ => (nil(), T::Gone),
        }
    }

    /// `playAnimation(name, restart = false, ignoreOther = false, reversed = false)`.
    fn play_args(&mut self, a: &[Expr]) -> Vec<Expr> {
        let mut v = vec![a.first().map_or(text(""), |e| self.e(e))];
        let some = |s: &mut Self, i: usize| a.get(i).filter(|e| lit_bool(e) != Some(false) && !is_null(e)).map(|e| s.e(e));
        let force = a.get(1).map_or(flag(false), |e| self.e(e));
        v.push(opts(vec![("force", Some(force)), ("hold", some(self, 2)), ("reverse", some(self, 3))]));
        v
    }

    fn global_call(&mut self, p: &str, a: &[Expr]) -> Option<V> {
        macro_rules! a {
            ($i:expr) => {
                match a.get($i) {
                    Some(e) => self.e(e),
                    None => nil(),
                }
            };
        }
        macro_rules! opt {
            ($i:expr) => {
                match a.get($i) {
                    Some(e) if !is_null(e) => Some(self.e(e)),
                    _ => None,
                }
            };
        }
        let float = |e: Expr| match &e.kind {
            K::Const(Const::Int(i)) => num(*i as f64),
            K::Unop(UnOp::Neg, _, x) if lit_int(x).is_some() => num(lit_num(&e).unwrap_or(0.0)),
            K::Const(Const::Float(_)) => e,
            _ => method(e, "to_float", vec![]),
        };
        let n = |e: Expr| Some((e, T::Num));
        let any = |e: Expr| Some((e, T::Any));
        Some(match p {
            "SongRegistry.instance.parseMusicData" => (a!(0), T::Tempo),
            "VideoCutscene.onVideoStarted.removeAll" => return any(fun("video.on_start", vec![nil()])),
            "VideoCutscene.onVideoEnded.removeAll" => return any(fun("video.on_end", vec![nil()])),
            "VideoCutscene.onVideoStarted.add" => return any(fun("video.on_start", vec![a!(0)])),
            "VideoCutscene.onVideoEnded.add" => return any(fun("video.on_end", vec![a!(0)])),
            "Paths.getLibrary" | "Paths.stripLibrary" => (nil(), T::Gone),
            "PlayerRegistry.instance.hasNewCharacter" => (raw("freeplay.has_new_character"), T::Bool),
            "PlayerRegistry.instance.fetchEntry" => {
                if print(&a!(0)) != "freeplay.character" {
                    self.bad("another character's data");
                }
                (raw("freeplay"), T::PlayerData)
            }
            "BitmapUtil.scalePartByWidth" | "Assets.getBitmapData" => (a!(0), T::Str),
            "Assets.list" => (nil(), T::Files),
            "FlxSpriteUtil.alphaMaskFlxSprite" => {
                let (s, by, into) = (a!(0), a!(1), a!(2));
                if print(&s) != print(&into) {
                    return Some(self.bad("a mask put into another sprite"));
                }
                return any(method(s, "mask_to", vec![by]));
            }
            "FlxMath.inBounds" => {
                let v = a!(0);
                if !simple(&v) {
                    return Some(self.bad("FlxMath.inBounds() of a worked-out value"));
                }
                let (lo, hi) = (a!(1), a!(2));
                (bin(BinOp::And, bin(BinOp::Ge, v.clone(), lo), bin(BinOp::Le, v, hi)), T::Bool)
            }
            "Math.max" | "Math.min" => {
                let vs: Vec<V> = a.iter().map(|e| self.expr(e)).collect();
                let ms = vs.iter().any(|v| v.1 == T::Ms);
                let vs = vs.into_iter().map(|v| if ms { in_secs(v) } else { whole(v) }).collect();
                return Some((fun(&p[5..], vs), if ms { T::Ms } else { T::Num }));
            }
            "Math.sin" | "Math.cos" | "Math.ceil" | "Math.floor" | "Math.round" | "Math.abs" | "Math.sqrt" => {
                let v = method(float(a!(0)), &p[5..], vec![]);
                return n(if matches!(&p[5..], "ceil" | "floor" | "round") { method(v, "to_int", vec![]) } else { v });
            }
            "Std.int" => return n(method(a!(0), "to_int", vec![])),
            "Std.string" => (bin(BinOp::Add, text(""), a!(0)), T::Str),
            "Std.isOfType" => (flag(true), T::Bool),
            "FlxAngle.asRadians" => return n(bin(BinOp::Mul, a!(0), raw("0.017453292519943295"))),
            "FlxG.random.float" => {
                if a.is_empty() {
                    return n(fun("random", vec![num(0.0), num(1.0)]));
                }
                let (x, y) = (self.expr(&a[0]), a.get(1).map_or((num(1.0), T::Num), |e| self.expr(e)));
                let t = if x.1 == T::Ms || y.1 == T::Ms { T::Ms } else { T::Num };
                let (x, y) = level(x, y);
                return Some((fun("random", vec![float(x), float(y)]), t));
            }
            "FlxG.random.int" if a.len() > 2 => {
                let v = self.all(&a[..3]);
                (self.hcall("whole_except", v), T::Num)
            }
            "FlxG.random.int" => return n(fun("random", self.all(a))),
            "FlxG.random.bool" => {
                let c = if a.is_empty() { num(50.0) } else { a!(0) };
                let c = lit_num(&c).map(num).unwrap_or(c);
                (bin(BinOp::Lt, raw("(random() * 100.0)"), c), T::Bool)
            }
            "FlxMath.remapToRange" => {
                let v = self.all(a);
                (self.hcall("remap", v), T::Num)
            }
            "FlxMath.lerp" => {
                let v = self.all(a);
                (self.hcall("lerp", v), T::Num)
            }
            "MathUtil.smoothLerpPrecision" => {
                let v = self.all(&a[..4]);
                (self.hcall("ease_towards", v), T::Num)
            }
            "FlxColor.interpolate" => (fun("mix", vec![colour(&a[0]).unwrap_or(a!(0)), colour(&a[1]).unwrap_or(a!(1)), a!(2)]), T::Str),
            "FlxPoint.get" => (list(vec![a!(0), a!(1)]), T::Point),
            "StringTools.startsWith" | "StringTools.endsWith" | "StringTools.replace" | "StringTools.trim" => {
                let (o, t) = self.expr(&a[0]);
                return Some(self.method_call(o, t, &p[12..], &a[1..]));
            }
            // Files are found by name.
            "Paths.image" | "Paths.sound" | "Paths.getSparrowAtlas" | "Paths.frag" => (a!(0), T::Str),
            "Paths.font" => (lit_str(&a[0]).map_or(a!(0), |s| text(s.trim_end_matches(".ttf"))), T::Str),
            "Paths.videos" => (a!(0), T::Str),
            "Paths.music" => {
                let v = a!(0);
                self.binary(BinOp::Add, (text("@music/"), T::Str), (v, T::Str))
            }
            "Paths.soundRandom" => {
                let r = fun("random", vec![a!(1), a!(2)]);
                (bin(BinOp::Add, a!(0), r), T::Str)
            }
            "FunkinSound.playOnce" => {
                let mut v = vec![a!(0)];
                let o = opts(vec![("volume", opt!(1).filter(|v| lit_num(v) != Some(1.0))), ("done", opt!(2))]);
                if !matches!(&o.kind, K::Object(f) if f.is_empty()) {
                    v.push(o);
                }
                (fun("sound.play", v), T::Sound)
            }
            "FunkinSound.load" => {
                // load(path, volume = 1, looped, autoDestroy, autoPlay, persist, onComplete, onLoad)
                let volume = opt!(1).filter(|v| lit_num(v) != Some(1.0) && lit_bool(v).is_none());
                let o = opts(vec![("volume", volume), ("loop", opt!(2).filter(|e| lit_bool(e) != Some(false))), ("done", opt!(6))]);
                let mut v = vec![a!(0)];
                if !matches!(&o.kind, K::Object(f) if f.is_empty()) {
                    v.push(o);
                }
                let now = a.get(4).and_then(lit_bool) == Some(true);
                (fun(if now { "sound.play" } else { "sound.load" }, v), T::Sound)
            }
            "FunkinSprite.create" | "FunkinSprite.createSparrow" | "FunkinSprite.createTextureAtlas" | "FunkinSprite.createPacker" => {
                let o = opts(vec![("x", opt!(0)), ("y", opt!(1))]);
                (fun("sprite.load", vec![a!(2), o]), T::Sprite)
            }
            "FlxTimer.wait" => return Some(self.start_timer(raw("timer"), a)),
            "FlxTween.tween" => (self.tween(a), T::Tween),
            "FlxTween.color" => {
                // color(sprite, duration, from, to, options)
                let o = a!(0);
                let (from, to) = (colour(&a[2]).unwrap_or_else(|| a!(2)), colour(&a[3]).unwrap_or_else(|| a!(3)));
                let (t, more) = (a!(1), self.tween_opts(a.get(4)));
                (
                    self.with(o, |o| {
                        let mut v = vec![o.clone(), opts(vec![("color", Some(to))]), t];
                        v.extend(more);
                        vec![set(dot(o, "color"), from), fun("tween.to", v)]
                    }),
                    T::Tween,
                )
            }
            "FlxTween.angle" => {
                // angle(sprite, from, to, duration, options)
                let (o, from, to, t) = (a!(0), a!(1), a!(2), a!(3));
                let mut more = self.tween_opts(a.get(4));
                match &mut more {
                    Some(Expr { kind: K::Object(o), .. }) => o.push(("from".into(), opts(vec![("angle", Some(from))]))),
                    _ => more = Some(opts(vec![("from", Some(opts(vec![("angle", Some(from))])))])),
                }
                let mut v = vec![o, opts(vec![("angle", Some(to))]), t];
                v.extend(more);
                (fun("tween.to", v), T::Tween)
            }
            "FlxTween.quadPath" => {
                let mut v = vec![a!(0), a!(1), a!(2)];
                v.extend(self.tween_opts(a.get(4)));
                (fun("tween.path", v), T::Tween)
            }
            "FlxTween.num" => {
                let mut v = vec![a!(0), a!(1), a!(2), if a.len() > 4 { a!(4) } else { raw("|v| {}") }];
                v.extend(self.tween_opts(a.get(3)));
                (fun("tween.number", v), T::Tween)
            }
            "FlxTween.cancelTweensOf" => return any(fun("tween.stop", self.all(a))),
            "FlxFlicker.flicker" => {
                let o = opts(vec![("time", opt!(1)), ("every", opt!(2)), ("show_after", opt!(3)), ("force", opt!(4)), ("done", opt!(5))]);
                (method(a!(0), "flicker", vec![o]), T::Flicker)
            }
            "VideoCutscene.play" => return any(fun("video.play", vec![a!(0)])),
            "VideoCutscene.onVideoStarted.addOnce" => return any(fun("video.on_start", vec![a!(0)])),
            "VideoCutscene.onVideoEnded.addOnce" => return any(fun("video.on_end", vec![a!(0)])),
            "VideoCutscene.hideVideo" => return any(fun("video.hide", vec![])),
            "VideoCutscene.showVideo" => return any(fun("video.show", vec![])),
            "Countdown.performCountdown" => return any(fun("song.start", vec![])),
            "RetroCameraFade.fadeToBlack" | "RetroCameraFade.fadeBlack" | "RetroCameraFade.fadeWhite" | "RetroCameraFade.fadeFromWhite" => {
                let (c, out) = match &p[16..] {
                    "fadeToBlack" => ("#000000", true),
                    "fadeBlack" => ("#000000", false),
                    "fadeWhite" => ("#ffffff", true),
                    _ => ("#ffffff", false),
                };
                let steps = opt!(1).unwrap_or_else(|| raw("5"));
                let time = opt!(2).unwrap_or_else(|| raw("1.0"));
                (method(a!(0), "fade", vec![opts(vec![("color", Some(text(c))), ("time", Some(time)), ("out", Some(flag(out))), ("steps", Some(steps)), ("force", Some(flag(true)))])]), T::Any)
            }
            "CharacterDataParser.fetchCharacter" => (fun("actor.spawn", vec![a!(0)]), T::Actor),
            "GameOverSubState.playBlueBalledSFX" => return any(fun("game_over.play_sound", vec![])),
            "FlxGraphic.fromBitmapData" | "FlxColor.fromString" => (a!(0), T::Any),
            "FlxSort.byValues" => {
                let (x, y) = (a!(1), a!(2));
                (bin(BinOp::Sub, x, y), T::Num)
            }
            "FlxG.camera.shake" | "FlxG.camera.fade" | "FlxG.camera.flash" => return None,
            "Save.instance.hasBeatenLevel" => (fun("save.beaten_week", vec![a!(0)]), T::Bool),
            "Save.instance.hasBeatenSong" => (fun("save.beaten", vec![a!(0), opts(vec![("variation", opt!(2))])]), T::Bool),
            _ if ["HapticUtil.", "FunkinMemory.", "FlxG.debugger.", "FlxG.console.", "FlxG.sound.list.", "TouchUtil.", "FlxTweenUtil.", "FullScreenScaleMode.", "Save.instance.", "SongRegistry.instance.", "Assets."].iter().any(|s| p.starts_with(s)) => (nil(), T::Gone),
            _ => return None,
        })
    }

    fn tween_opts(&mut self, o: Option<&Expr>) -> Option<Expr> {
        let Some(K::Object(f)) = o.map(|e| &e.kind) else { return None };
        let mut o = vec![];
        for (k, x) in f {
            match &**k {
                "ease" => o.push(("ease", self.ease(Some(x)))),
                "onComplete" => o.push(("done", Some(self.e(x)))),
                "startDelay" => o.push(("delay", Some(self.e(x)))),
                "onUpdate" => {
                    let f = self.e(x);
                    if !matches!(&f.kind, K::Function(d) if empty(&d.body)) {
                        o.push(("step", Some(f)));
                    }
                }
                k => {
                    self.bad(format!("a tween's `{k}`"));
                }
            }
        }
        Some(opts(o)).filter(|_| !f.is_empty())
    }

    fn tween(&mut self, a: &[Expr]) -> Expr {
        let (o, t) = self.expr(&a[0]);
        let mut fields = vec![];
        if let Some(K::Object(f)) = a.get(1).map(|e| &e.kind) {
            for (k, v) in f {
                let mut m: V = (o.clone(), t.clone());
                for s in k.split('.') {
                    m = self.member(m.0, &m.1.clone(), s, false);
                }
                let name = field_of(&m.0).map(|f| f.1.to_owned()).unwrap_or_else(|| k.to_string());
                let v = if name == "color" { colour(v).unwrap_or_else(|| self.e(v)) } else { self.e(v) };
                let v = if m.1 == T::Speed { leftward(v) } else { v };
                fields.push((Rc::from(name), v));
            }
        } else {
            self.bad("a tween of worked-out fields");
        }
        let time = a.get(2).map_or(raw("1.0"), |e| self.e(e));
        let mut v = vec![o, ex(K::Object(fields)), time];
        v.extend(self.tween_opts(a.get(3)));
        fun("tween.to", v)
    }

    fn sprite_place(&mut self, a: &[Expr]) -> Option<Expr> {
        let zero = |e: &Expr| lit_num(e) == Some(0.0);
        if a.iter().take(2).all(zero) {
            return None;
        }
        Some(opts(vec![("x", a.first().map(|e| self.e(e))), ("y", a.get(1).map(|e| self.e(e)))]))
    }

    fn method_call(&mut self, r: Expr, t: T, m: &str, a: &[Expr]) -> V {
        macro_rules! a {
            ($i:expr) => {
                match a.get($i) {
                    Some(e) => self.e(e),
                    None => nil(),
                }
            };
        }
        macro_rules! opt {
            ($i:expr) => {
                match a.get($i) {
                    Some(e) if !is_null(e) => Some(self.e(e)),
                    _ => None,
                }
            };
        }
        let any = |e: Expr| (e, T::Any);
        // The same thing under another name.
        let same = match m {
            "toLowerCase" => "to_lower",
            "toUpperCase" => "to_upper",
            "startsWith" => "starts_with",
            "endsWith" => "ends_with",
            "updateHitbox" => "update_size",
            _ => "",
        };
        if !same.is_empty() {
            return (method(r, same, self.all(a)), if same.starts_with("to_") { T::Str } else { T::Bool });
        }
        match &t {
            T::Str if m == "substring" => return (method(r, "slice", self.all(a)), T::Str),
            T::Gone => return (nil(), T::Gone),
            T::Talk => {
                return match m {
                    "setupMusic" => any(fun("dialogue.start_music", vec![])),
                    _ => self.bad(format!("Conversation.{m}()")),
                }
            }
            T::TalkMusic => {
                return match m {
                    "stop" | "destroy" => any(fun("dialogue.stop_music", vec![])),
                    _ => self.bad(format!("Conversation.music.{m}()")),
                }
            }
            T::TalkBox => {
                return match m {
                    "playAnimation" => {
                        let force = a.get(1).map_or(flag(false), |e| self.e(e));
                        any(method(r, "play", vec![a!(0), opts(vec![("force", Some(force))])]))
                    }
                    // (V-Slice looks at the box's empty holder, which plays nothing.)
                    "getCurrentAnimation" => (text(""), T::Str),
                    "hasAnimation" => (method(r, "has_anim", vec![a!(0)]), T::Bool),
                    "isAnimationFinished" => (dot(r, "anim_done"), T::Bool),
                    _ => self.bad(format!("DialogueBox.{m}()")),
                }
            }
            T::Dj => {
                return match m {
                    // playFlashAnimation(id, force, reversed, loop, frame)
                    "playFlashAnimation" => {
                        let o = opts(vec![("frame", opt!(4)), ("loop", opt!(3).filter(|e| lit_bool(e) != Some(false)))]);
                        any(method(r, "play", vec![a!(0), o]))
                    }
                    "getFrameLabel" => {
                        let mut v = vec![a!(0)];
                        v.extend(opt!(1));
                        (method(r, "label_frame", v), T::DjLabel)
                    }
                    "hasAnimation" => (method(r, "has_anim", vec![a!(0)]), T::Bool),
                    "getCurrentAnimation" => (dot(r, "anim"), T::Str),
                    "onCharSelectComplete" => any(method(r, "char_select_done", vec![])),
                    _ => self.bad(format!("FreeplayDJ.{m}()")),
                }
            }
            T::DjIntro if m == "dispatch" => return any(method(r, "intro_done", vec![])),
            // Animations go by their keys.
            T::DjData if m == "getAnimationPrefix" => return (a!(0), T::Str),
            T::DjLib if m == "getSymbol" => return (a!(0), T::DjSym),
            T::Card => {
                return match m {
                    "add" | "remove" => any(method(r, m, vec![a!(0)])),
                    _ => self.bad(format!("BackingCard.{m}()")),
                }
            }
            T::Moves(chars) if m == "set" => {
                let Some(K::Object(f)) = a.get(1).map(|e| &e.kind) else { return self.bad("exit moves worked out elsewhere") };
                let mut o = vec![];
                for (k, v) in f {
                    match &**k {
                        "x" if !chars => o.push(("x", Some(self.e(v)))),
                        // (How far, there.)
                        "y" => o.push((if *chars { "by_y" } else { "y" }, Some(self.e(v)))),
                        "speed" => o.push(("time", Some(self.e(v)))),
                        // (V-Slice says these and the engine starts them all at once.)
                        _ => {}
                    }
                }
                let what = a!(0);
                return any(fun(if *chars { "card.on_char_select" } else { "card.on_close" }, vec![what, opts(o)]));
            }
            T::PlayerData if m == "getFreeplayDJText" => return (method(r, "dj_text", vec![a!(0)]), T::Str),
            T::Scroll if m == "updateText" => return any(set(dot(r, "text"), a!(0))),
            T::Files => {
                // `Assets.list().filter((path) -> path.startsWith("assets/..."))`.
                let dir = a.first().and_then(only_starts_with).and_then(|p| p.strip_prefix("assets/").map(str::to_owned));
                return match dir.filter(|_| m == "filter") {
                    Some(d) => {
                        let d = d.trim_end_matches('/').to_owned();
                        let names = fun("file.list", vec![text(&format!("shared/{d}"))]);
                        (method(names, "map", vec![raw(&format!("|f| \"assets/{d}/\" + f"))]), T::list(T::Str))
                    }
                    None => self.bad("Assets.list()"),
                };
            }
            T::Game => {
                return match m {
                    "startCountdown" => any(fun("song.start", vec![])),
                    "endSong" => any(fun("song.finish", vec![])),
                    "add" => any(fun("stage.add", vec![a!(0)])),
                    "remove" if a.first().and_then(|e| self.path(e)).is_some_and(|p| p.ends_with(".comboPopUps")) => any(ex(K::Block(vec![set(raw("hud.show_ratings"), flag(false)), set(raw("hud.show_combo"), flag(false))]))),
                    "remove" => any(fun("stage.remove", vec![a!(0)])),
                    "startConversation" => any(fun("dialogue.start", vec![a!(0)])),
                    // resetCamera(resetZoom = true, cancelTweens = true, snap = true)
                    "resetCamera" => any(if a.first().and_then(lit_bool) == Some(false) { fun("cam.snap", vec![]) } else { fun("cam.reset", vec![]) }),
                    "tweenCameraToPosition" => {
                        let to = list(vec![a!(0), a!(1)]);
                        let time = opt!(2).unwrap_or_else(|| raw("0"));
                        let e = self.ease(a.get(3));
                        any(fun("cam.focus", vec![to, opts(vec![("time", Some(time)), ("ease", e.or_else(|| Some(raw("ease.linear"))))])]))
                    }
                    "tweenCameraZoom" => {
                        // (zoom, duration = 0, direct = false, ease)
                        let z = a!(0);
                        let time = opt!(1).unwrap_or_else(|| raw("0"));
                        let stage = match a.get(2).map(lit_bool) {
                            Some(Some(true)) => None,
                            _ => Some(flag(true)),
                        };
                        let e = self.ease(a.get(3));
                        any(fun("cam.zoom_to", vec![z, opts(vec![("time", Some(time)), ("of_stage", stage), ("ease", e.or_else(|| Some(raw("ease.linear"))))])]))
                    }
                    "refresh" | "togglePauseButton" => (nil(), T::Gone),
                    _ => self.bad(format!("PlayState.{m}()")),
                };
            }
            T::Stage => {
                return match m {
                    "getNamedProp" => (fun("stage.get", vec![a!(0)]), T::Sprite),
                    "getBoyfriend" => (raw("player"), T::Actor),
                    "getDad" => (raw("opponent"), T::Actor),
                    "getGirlfriend" => (raw("spectator"), T::Actor),
                    "getGirlfriendPosition" => (fun("stage.spot", vec![text("spectator")]), T::Point),
                    "getBoyfriendPosition" => (fun("stage.spot", vec![text("player")]), T::Point),
                    "getDadPosition" => (fun("stage.spot", vec![text("opponent")]), T::Point),
                    "add" => any(fun("stage.add", vec![a!(0)])),
                    "remove" => any(fun("stage.remove", vec![a!(0)])),
                    "addCharacter" => {
                        let (c, w) = (a!(0), a!(1));
                        // (One of the stage's characters: it hears the song's events.)
                        let mut v = vec![fun("stage.add", vec![c.clone(), opts(vec![("events", Some(flag(true)))])])];
                        if let Some((d, _)) = find_method(&self.chain, 0, "addCharacter") {
                            let f = self.want(d, "addCharacter");
                            v.push(fun(&f, vec![c, w]));
                        }
                        any(ex(K::Block(v)))
                    }
                    "refresh" | "pause" | "resume" => (nil(), T::Gone),
                    _ => self.bad(format!("Stage.{m}()")),
                };
            }
            T::Song => {
                return match m {
                    "getDifficulty" => {
                        let mut v = vec![a!(0)];
                        if a.len() > 1 {
                            v.push(opts(vec![("variation", Some(a!(1)))]));
                        }
                        (fun("song.notes_of", v), T::list(T::Note))
                    }
                    "startConversation" => any(fun("dialogue.start", vec![a!(0)])),
                    _ => self.bad(format!("Song.{m}()")),
                };
            }
            T::Clock => {
                return match m {
                    "update" => any(method(r, "run_to", vec![self.secs(&a[0])])),
                    "forceBPM" => any(set(dot(r, "bpm"), a!(0))),
                    "add" => {
                        let f = a!(0);
                        any(set(dot(r, "on_beat"), f))
                    }
                    "mapTimeChanges" => any(method(r, "tempo_of", vec![a!(0)])),
                    _ => self.bad(format!("Conductor.{m}()")),
                }
            }
            T::GameOver => {
                return match m {
                    "startDeathMusic" => {
                        let o = opts(vec![("volume", opt!(0)), ("force", opt!(1))]);
                        any(fun("game_over.start_music", vec![o]))
                    }
                    "playDeathQuote" => any(fun("game_over.play_quote", vec![])),
                    "resetCameraZoom" => any(fun("game_over.reset_zoom", vec![])),
                    "add" => any(fun("game_over.add", vec![a!(0)])),
                    _ => self.bad(format!("GameOverSubState.{m}()")),
                }
            }
            T::Ev => {
                return match m {
                    "cancel" | "cancelEvent" => any(method(r, "cancel", vec![])),
                    "stopPropagation" => any(method(r, "stop", vec![])),
                    "getInt" | "getFloat" | "getString" | "getBool" | "getArray" | "getBoolArray" => match lit_str(&a[0]) {
                        Some(f) => any(dot(dot(r, "params"), f)),
                        None => any(method(dot(r, "params"), "get", vec![a!(0)])),
                    },
                    _ => self.bad(format!("event.{m}()")),
                }
            }
            T::Note => {
                return match m {
                    "getDirection" => (dot(r, "lane"), T::Num),
                    "getMustHitNote" => (dot(r, "player"), T::Bool),
                    _ => self.bad(format!("note.{m}()")),
                }
            }
            T::Part => {
                return match m {
                    "add" => any(method(r, "attach", vec![a!(0)])),
                    _ => self.bad(format!("part.{m}()")),
                }
            }
            T::Timer | T::Tween => {
                return match m {
                    "reset" => any(method(r, "restart", if a.is_empty() { vec![] } else { vec![a!(0)] })),
                    "cancel" | "destroy" => any(method(r, "cancel", vec![])),
                    "start" => self.start_timer(raw("timer"), a),
                    _ => self.bad(format!("timer.{m}()")),
                }
            }
            T::Flicker => {
                return match m {
                    "pause" | "resume" | "stop" => any(method(r, m, vec![])),
                    _ => self.bad(format!("flicker.{m}()")),
                }
            }
            T::Timers => {
                return match m {
                    // It keeps its own time.
                    "update" => (nil(), T::Gone),
                    "clear" | "destroy" | "cancel" => any(method(r, "stop", vec![])),
                    _ => self.bad(format!("timers.{m}()")),
                };
            }
            T::Sound => {
                return match m {
                    "play" => {
                        let force = a.first().and_then(lit_bool) == Some(true);
                        any(method(r, "play", if force { vec![opts(vec![("force", Some(flag(true)))])] } else { vec![] }))
                    }
                    "stop" | "pause" | "resume" => any(method(r, m, vec![])),
                    "destroy" | "kill" => any(method(r, "stop", vec![])),
                    "fadeOut" => {
                        let (time, to) = (opt!(0).unwrap_or_else(|| raw("1.0")), opt!(1).unwrap_or_else(|| raw("0.0")));
                        any(method(r, "fade", vec![nil(), to, time]))
                    }
                    "fadeIn" => {
                        let (time, from, to) = (opt!(0).unwrap_or_else(|| raw("1.0")), opt!(1).unwrap_or_else(|| raw("0.0")), opt!(2).unwrap_or_else(|| raw("1.0")));
                        any(method(r, "fade", vec![from, to, time]))
                    }
                    _ => self.bad(format!("sound.{m}()")),
                }
            }
            T::Cam => {
                return match m {
                    "shake" => {
                        let v = vec![opt!(0).unwrap_or_else(|| num(0.05)), opt!(1).unwrap_or_else(|| num(0.5))];
                        any(method(r, "shake", v))
                    }
                    "fade" => {
                        // fade(color, duration = 1, fadeIn = false, onComplete, force = false)
                        let out = match a.get(2).map(|e| (lit_bool(e), e)) {
                            None => flag(true),
                            Some((Some(b), _)) => flag(!b),
                            Some((None, e)) => not(self.e(e)),
                        };
                        let c = a.first().and_then(colour).or_else(|| opt!(0));
                        let o = opts(vec![("color", c), ("time", opt!(1)), ("out", Some(out)), ("done", opt!(3)), ("force", opt!(4))]);
                        any(method(r, "fade", vec![o]))
                    }
                    "flash" => {
                        let c = a.first().and_then(colour).or_else(|| opt!(0));
                        let o = opts(vec![("color", c), ("time", opt!(1)), ("done", opt!(2)), ("force", opt!(3))]);
                        any(method(r, "flash", vec![o]))
                    }
                    "snapToTarget" => any(fun("cam.snap", vec![])),
                    _ => self.bad(format!("camera.{m}()")),
                }
            }
            T::Shader => {
                return match m {
                    // setAdjustColor(brightness, hue, contrast, saturation)
                    "setAdjustColor" => {
                        let v = self.all(a);
                        any(self.with(r, |r| ["brightness", "hue", "contrast", "saturation"].iter().zip(v).map(|(f, v)| set(dot(r.clone(), f), v)).collect()))
                    }
                    "loadAltMask" => any(set(dot(r, "mask"), a!(0))),
                    "loadSwapImage" => any(set(dot(r, "image"), a!(0))),
                    "setFloat" | "setInt" | "setBool" => any(set(dot(r, lit_str(&a[0]).unwrap_or("")), a!(1))),
                    // They follow the picture and the clock by themselves.
                    "updateFrameInfo" | "updateViewInfo" => (nil(), T::Gone),
                    "reset" => any(method(r, "reset", vec![])),
                    "update" => any(method(r, "advance", vec![a!(0)])),
                    _ => self.bad(format!("shader.{m}()")),
                }
            }
            T::Anim(of) => {
                let of = (**of).clone();
                return match m {
                    "play" => {
                        // play(name, force = false, reversed = false, frame = 0)
                        let force = a.get(1).map_or(flag(false), |e| self.e(e));
                        let rev = opt!(2).filter(|e| lit_bool(e) != Some(false));
                        let frame = opt!(3).filter(|e| lit_int(e) != Some(0));
                        any(method(r, "play", vec![a!(0), opts(vec![("force", Some(force)), ("reverse", rev), ("frame", frame)])]))
                    }
                    "addByPrefix" => {
                        let o = opts(vec![("fps", Some(opt!(2).unwrap_or_else(|| raw("30")))), ("loop", Some(opt!(3).unwrap_or_else(|| flag(true)))), ("play", Some(flag(false)))]);
                        any(method(r, "add_anim", vec![a!(0), a!(1), o]))
                    }
                    "addByIndices" => {
                        let o = opts(vec![("frames", opt!(2)), ("fps", Some(opt!(4).unwrap_or_else(|| raw("30")))), ("loop", Some(opt!(5).unwrap_or_else(|| flag(true)))), ("play", Some(flag(false)))]);
                        any(method(r, "add_anim", vec![a!(0), a!(1), o]))
                    }
                    "addBySymbol" => {
                        let o = opts(vec![("fps", opt!(2)), ("loop", opt!(3)), ("play", Some(flag(false)))]);
                        any(method(r, "add_anim", vec![a!(0), a!(1), o]))
                    }
                    "pause" | "resume" => any(method(r, m, vec![])),
                    "finish" => any(set(dot(r.clone(), "frame"), bin(BinOp::Sub, dot(r, "frame_count"), raw("1")))),
                    _ => {
                        let _ = of;
                        self.bad(format!("animation.{m}()"))
                    }
                };
            }
            T::Pt(p, s) if matches!(m, "set" | "setPoint") => {
                let x = if a.is_empty() { raw("0.0") } else { a!(0) };
                let y = if a.len() > 1 { a!(1) } else { x.clone() };
                if matches!(*p, "scale" | "parallax") && **s != T::Actor {
                    return any(set(dot(r, p), if a.len() == 1 { x } else { list(vec![x, y]) }));
                }
                let (fx, fy) = match *p {
                    "home" => ("home_left".to_owned(), "home_top".to_owned()),
                    p => (format!("{p}_x"), format!("{p}_y")),
                };
                return any(self.with(r, |r| vec![set(dot(r.clone(), &fx), x), set(dot(r, &fy), y)]));
            }
            T::Point if matches!(m, "set" | "setPosition") => {
                return any(set(r, list(vec![a!(0), a!(1)])));
            }
            _ => {}
        }
        // Callbacks: `x.animation.onFinish.add(f)`.
        if let Some((o, f @ ("on_anim_done" | "on_anim_frame" | "on_anim_label"))) = field_of(&r) {
            let (o, f) = (o.clone(), f.to_owned());
            return match m {
                "add" | "addOnce" => {
                    let v = a!(0);
                    if pure(&v) && matches!(v.kind, K::Function(_)) {
                        return (nil(), T::Gone);
                    }
                    let place = dot(o, &f);
                    any(match v.kind.clone() {
                        // Once: it takes itself off first.
                        K::Function(d) if m == "addOnce" => {
                            let mut b = vec![set(place.clone(), nil())];
                            match d.body.kind.clone() {
                                K::Block(v) => b.extend(v),
                                k => b.push(ex(k)),
                            }
                            set(place, ex(K::Function(Rc::new(FuncDef { name: "".into(), args: d.args.clone(), body: ex(K::Block(b)) }))))
                        }
                        _ => set(place, v),
                    })
                }
                "removeAll" => any(set(dot(o, &f), nil())),
                _ => self.bad(format!("{f}.{m}()")),
            };
        }
        if let T::Actor = t {
            match m {
                "playAnimation" => {
                    let v = self.play_args(a);
                    return any(method(r, "play", v));
                }
                "playSingAnimation" => {
                    // playSingAnimation(dir, miss = false, suffix = "")
                    let miss = opt!(1).filter(|e| lit_bool(e) != Some(false));
                    let o = opts(vec![("miss", miss), ("suffix", opt!(2))]);
                    return any(method(r, "sing", vec![a!(0), o]));
                }
                "dance" => {
                    let f = a.first().map_or(flag(false), |e| self.e(e));
                    return any(method(r, "dance", vec![opts(vec![("force", Some(f))])]));
                }
                "getCurrentAnimation" => return (dot(r, "anim"), T::Str),
                "isAnimationFinished" => return (dot(r, "anim_done"), T::Bool),
                "hasAnimation" => return (method(r, "has_anim", vec![a!(0)]), T::Bool),
                "resetPosition" => return any(method(r, "go_home", vec![])),
                "updateFramePixels" => return (method(r, "snapshot", vec![]), T::Sprite),
                "reset" | "resetCharacter" | "initHealthIcon" => return (nil(), T::Gone),
                _ if self.set.shown.contains(m) => {
                    let mut v = vec![text(m)];
                    v.extend(self.all(a));
                    return any(fun("scripts.call", v));
                }
                _ => {}
            }
        }
        if let T::Inst(c) = &t {
            if let Some(cl) = self.set.classes.get(c) {
                let chain = self.set.chain(cl).0;
                if find_method(&chain, 0, m).is_some() {
                    return any(method(r, m, self.all(a)));
                }
            }
        }
        if t == T::Group {
            match m {
                "add" | "remove" => return any(method(r, m, vec![a!(0)])),
                "clear" => return any(method(r, m, vec![])),
                // recycle(class, factory, force = false, revive = true)
                "recycle" => return (method(r, m, vec![a!(1)]), self.returns.values().next().cloned().unwrap_or(T::Sprite)),
                "initAnalyzer" | "dumpSound" => return (nil(), T::Gone),
                _ => {}
            }
        }
        if t.drawn() {
            return match m {
                "setPosition" => {
                    let (x, y) = (a!(0), a!(1));
                    let (fx, fy) = if t == T::Actor { ("left", "top") } else { ("x", "y") };
                    any(self.with(r, |r| vec![set(dot(r.clone(), fx), x), set(dot(r, fy), y)]))
                }
                "getDefaultSymbol" => (text(""), T::Str),
                "getFirstElement" => (a!(0), T::Str),
                "scaleElement" => any(method(r, "grow_part", self.all(a))),
                "getFramesWithKeyword" => (method(r, "parts", vec![a!(0)]), T::list(T::Part)),
                "forEach" => match a.first().map(|f| &f.kind) {
                    Some(K::Function(d)) if d.args.len() == 1 => {
                        let one = self.types.get(&*d.args[0].name).cloned().unwrap_or(T::Sprite);
                        self.scopes.push(HashMap::new());
                        let n = self.declare(&d.args[0].name, one);
                        let b = self.scoped(&d.body);
                        self.scopes.pop();
                        any(ex(K::For(None, n.into(), Box::new(dot(r, "members")), Box::new(b))))
                    }
                    _ => self.bad("forEach()"),
                },
                "makeSolidColor" | "makeGraphic" if fresh(&r).is_some() => {
                    let c = a.get(2).and_then(colour).or_else(|| opt!(2)).unwrap_or_else(|| text("white"));
                    let mut v = vec![a!(0), a!(1), c];
                    v.extend(fresh(&r).flatten());
                    (fun("sprite.solid", v), T::Sprite)
                }
                "loadGraphic" | "loadSparrow" if fresh(&r).is_some() => {
                    let mut v = vec![a!(0)];
                    v.extend(fresh(&r).flatten());
                    (fun("sprite.load", v), T::Sprite)
                }
                "loadGraphic" | "loadSparrow" | "loadTextureAtlas" => {
                    // loadTextureAtlas(key, library, settings)
                    let mut v = vec![a!(0)];
                    if let Some(K::Object(f)) = a.get(2).map(|e| &e.kind) {
                        if f.iter().any(|(k, v)| &**k == "swfMode" && lit_bool(v) == Some(true)) {
                            v.push(opts(vec![("swf", Some(flag(true)))]));
                        }
                    }
                    any(method(r, "set_image", v))
                }
                "makeSolidColor" | "makeGraphic" => {
                    let c = a.get(2).and_then(colour).or_else(|| opt!(2)).unwrap_or_else(|| text("white"));
                    let v = vec![a!(0), a!(1), c];
                    any(method(r, "fill", v))
                }
                "setGraphicSize" => any(method(r, "size", self.all(a))),
                "screenCenter" => any(method(r, "center", vec![])),
                "kill" | "revive" => any(method(r, m, vec![])),
                "destroy" => any(method(r, "remove", vec![])),
                "playAnimation" => {
                    let v = self.play_args(a);
                    any(method(r, "play", v))
                }
                "hasAnimation" => (method(r, "has_anim", vec![a!(0)]), T::Bool),
                "isAnimationFinished" => (dot(r, "anim_done"), T::Bool),
                "getCurrentAnimation" => (dot(r, "anim"), T::Str),
                "setFormat" => {
                    let mut v = vec![];
                    for (i, f) in ["font", "size", "color", "align", "", "outline_color"].iter().enumerate() {
                        if let Some(e) = a.get(i).filter(|e| !f.is_empty() && !is_null(e)) {
                            v.push((*f, colour(e).unwrap_or_else(|| self.e(e))));
                        }
                    }
                    any(self.with(r, |r| v.into_iter().map(|(f, e)| set(dot(r.clone(), f), e)).collect()))
                }
                _ => self.bad(format!("{}.{m}()", type_word(&t))),
            };
        }
        match (m, &t) {
            ("exists", T::Map) => (method(r, "contains_key", vec![a!(0)]), T::Bool),
            ("push", _) => {
                let (v, vt) = self.expr(&a[0]);
                let of = match &r.kind {
                    K::Ident(n) => Some(n.to_string()),
                    K::Field(o, n, _) if self.is_class && print(o) == "self" => Some(n.to_string()),
                    _ => None,
                };
                if let Some(n) = of {
                    self.learn(&n, &T::list(vt.clone()));
                }
                any(method(r, "push", vec![whole((v, vt))]))
            }
            ("shift", _) => (method(r, "remove", vec![raw("0")]), if let T::List(t) = t { *t } else { T::Any }),
            ("pop", T::List(x)) => (method(r, "pop", vec![]), (**x).clone()),
            ("sort", _) => {
                let v = a!(0);
                any(method(r, "sort_by", vec![v]))
            }
            ("contains" | "join" | "insert" | "keys" | "get" | "set" | "split" | "replace" | "trim", _) => any(method(r, m, self.all(a))),
            ("indexOf", _) => {
                let v = a!(0);
                (self.hcall("place_of", vec![r, v]), T::Num)
            }
            ("remove", T::List(_)) => {
                let v = a!(0);
                any(self.hcall("take_out", vec![r, v]))
            }
            ("getDialogueNameFromToken", _) => (fun("input.key_name", vec![text("cutscene_advance")]), T::Str),
            _ => {
                let w = type_word(&t);
                self.bad(format!("{w}.{m}() (`{}`)", print(&r)))
            }
        }
    }

    fn make(&mut self, c: &str, a: &[Expr]) -> V {
        let c = c.rsplit('.').next().unwrap_or(c);
        macro_rules! opt {
            ($i:expr) => {
                match a.get($i) {
                    Some(e) if !is_null(e) => Some(self.e(e)),
                    _ => None,
                }
            };
        }
        if let Some(cl) = self.set.classes.get(c).cloned() {
            let k = kind_of(&self.set.chain(&cl).1);
            if k == Kind::Shader {
                let v = self.all(a);
                return (fun("shader.pulse", v), T::Shader);
            }
            return (method(ident(c), "new", self.all(a)), T::Inst(c.into()));
        }
        match c {
            "FunkinSprite" | "FlxSprite" => {
                let place = self.sprite_place(a);
                let mut v = vec![opt!(2).unwrap_or_else(nil)];
                v.extend(place);
                (fun("sprite.load", v), T::Sprite)
            }
            "FlxTiledSprite" => {
                // (image, width, height, repeatX = true, repeatY = true)
                let o = opts(vec![("width", opt!(1)), ("height", opt!(2)), ("axes", Some(text(match (a.get(3).and_then(lit_bool), a.get(4).and_then(lit_bool)) {
                    (Some(false), _) => "y",
                    (_, Some(false)) => "x",
                    _ => "xy",
                })))]);
                (fun("sprite.tiled", vec![opt!(0).unwrap_or_else(nil), o]), T::Sprite)
            }
            "FlxBackdrop" => {
                let axes = match a.get(1).and_then(lit_int) {
                    Some(1) => "x",
                    Some(16) => "y",
                    _ => "xy",
                };
                let gap = match (opt!(2), opt!(3)) {
                    (None, None) => None,
                    (x, y) => Some(list(vec![x.unwrap_or_else(|| raw("0")), y.unwrap_or_else(|| raw("0"))])),
                };
                (fun("sprite.tiled", vec![opt!(0).unwrap_or_else(nil), opts(vec![("axes", Some(text(axes))), ("gap", gap)])]), T::Sprite)
            }
            "SserafimShader" => {
                let v = self.all(a);
                (fun("shader.stage_lights", v), T::Shader)
            }
            "FlxSkewedSprite" | "FlxObject" => (fun("sprite.load", vec![nil()]), T::Sprite),
            "FlxText" => {
                let o = opts(vec![("x", opt!(0)), ("y", opt!(1)), ("width", opt!(2)), ("size", opt!(4))]);
                (fun("text.new", vec![opt!(3).unwrap_or_else(|| text("")), o]), T::Text)
            }
            "FlxTypedSpriteGroup" | "FlxSpriteGroup" => (fun("sprite.group", vec![]), T::Group),
            "BGScrollingText" => {
                // (x, y, text, width = 100, bold = false, size = 48)
                let o = opts(vec![("x", opt!(0)), ("y", opt!(1)), ("width", opt!(3)), ("bold", opt!(4).filter(|e| lit_bool(e) != Some(false))), ("size", opt!(5))]);
                (fun("text.scrolling", vec![opt!(2).unwrap_or_else(|| text("")), o]), T::Scroll)
            }
            "ABotVis" => {
                let pixel = opt!(1).filter(|e| lit_bool(e) != Some(false));
                (fun("sprite.visualizer", if pixel.is_some() { vec![opts(vec![("pixel", pixel)])] } else { vec![] }), T::Group)
            }
            "FunkTrail" => {
                let o = opts(vec![("length", opt!(2)), ("delay", opt!(3)), ("alpha", opt!(4)), ("fade", opt!(5))]);
                (fun("sprite.trail", vec![opt!(0).unwrap_or_else(nil), o]), T::Sprite)
            }
            "AdjustColorShader" => (fun("shader.adjust_color", vec![]), T::Shader),
            "DropShadowShader" => (fun("shader.rim_light", vec![]), T::Shader),
            "RuntimeRainShader" => (fun("shader.rain", vec![]), T::Shader),
            "TextureSwap" => (fun("shader.texture_swap", vec![]), T::Shader),
            "OverlayBlend" => (fun("shader.overlay", vec![]), T::Shader),
            "WiggleEffectRuntime" => {
                let v = self.all(a);
                (fun("shader.wiggle", v), T::Shader)
            }
            "ShaderFilter" => self.expr(&a[0]),
            "BlurFilter" => (fun("shader.blur", self.all(&a[..a.len().min(2)])), T::Shader),
            "FlxSpriteElement" => (self.e(&a[0]), T::Elem),
            "FlxTimerManager" => (fun("timer.group", vec![]), T::Timers),
            "FlxTimer" => (nil(), T::Timer),
            "Conductor" => (fun("song.new_clock", vec![]), T::Clock),
            "Sequence" => {
                // Sequence([{ time, callback }], timeScale)
                let v = self.all(a);
                (self.hcall("sequence", v), T::Timers)
            }
            "FlxPoint" => (list(vec![opt!(0).unwrap_or_else(|| raw("0")), opt!(1).unwrap_or_else(|| raw("0"))]), T::Point),
            "Map" | "StringMap" | "IntMap" => (ex(K::New(c.into(), vec![])), T::Map),
            "Array" => (list(vec![]), T::list(T::Any)),
            _ => self.bad(format!("new {c}()")),
        }
    }
}

fn dot_safe(o: Expr, f: &str, safe: bool) -> Expr {
    ex(K::Field(Box::new(o), f.into(), safe))
}
/// `case "a" | "b":` lists both.
fn alternatives(v: Expr, out: &mut Vec<Expr>) {
    match v.kind {
        K::Bin(BinOp::BitOr, a, b) => {
            alternatives(*a, out);
            alternatives(*b, out);
        }
        _ => out.push(v),
    }
}
/// A sprite just made with no picture: its place.
fn fresh(e: &Expr) -> Option<Option<Expr>> {
    match &e.kind {
        K::Call(f, a) if is_raw(f, "sprite.load") && a.first().is_some_and(is_null) => Some(a.get(1).cloned()),
        _ => None,
    }
}
fn is_slot(e: &Expr) -> bool {
    ["player", "opponent", "spectator"].iter().any(|s| is_raw(e, s))
}
fn type_word(t: &T) -> String {
    match t {
        T::Inst(c) => c.to_string(),
        T::Pt(p, _) => format!("{p}"),
        T::Anim(_) => "animation".into(),
        t => format!("{t:?}").to_lowercase(),
    }
}
/// V-Slice's scrolling texts go left, by pixels each 60th of a second.
fn leftward(v: Expr) -> Expr {
    match lit_num(&v) {
        Some(n) if n == 0.0 => num(0.0),
        Some(n) => num((n * -60.0 * 1000.0).round() / 1000.0),
        None => bin(BinOp::Mul, v, num(-60.0)),
    }
}
/// `(path) -> path.startsWith("x")`: `x`.
fn only_starts_with(f: &Expr) -> Option<String> {
    let K::Function(d) = &f.kind else { return None };
    let mut b = &d.body;
    loop {
        match &b.kind {
            K::Return(Some(r)) => b = r,
            K::Block(v) if v.len() == 1 => b = &v[0],
            K::Call(f, a) if matches!(&f.kind, K::Field(o, m, _) if &**m == "startsWith" && matches!(&o.kind, K::Ident(n) if d.args.first().is_some_and(|a| a.name == *n))) => return lit_str(a.first()?).map(str::to_owned),
            K::Call(f, a) if matches!(&f.kind, K::Field(o, m, _) if &**m == "startsWith" && matches!(&o.kind, K::Ident(n) if &**n == "StringTools")) => return lit_str(a.get(1)?).map(str::to_owned),
            _ => return None,
        }
    }
}
/// A value on its own, not something about its owner.
fn whole((e, t): V) -> Expr {
    match t {
        T::Pt(p, _) if !matches!(p, "frame") => {
            let (x, y) = match p {
                "home" => ("home_left".to_owned(), "home_top".to_owned()),
                p => (format!("{p}_x"), format!("{p}_y")),
            };
            list(vec![dot(e.clone(), &x), dot(e, &y)])
        }
        _ => e,
    }
}
fn in_secs((e, t): V) -> Expr {
    match (t, lit_num(&e)) {
        (T::Ms, _) => e,
        (_, Some(n)) => num(n / 1000.0),
        _ if is_null(&e) => e,
        _ => bin(BinOp::Div, e, num(1000.0)),
    }
}
fn in_ms(v: V) -> Expr {
    if v.1 == T::Ms {
        bin(BinOp::Mul, v.0, num(1000.0))
    } else {
        whole(v)
    }
}
/// Both in the same unit.
fn level(l: V, r: V) -> (Expr, Expr) {
    if l.1 == T::Ms || r.1 == T::Ms {
        (in_secs(l), in_secs(r))
    } else {
        (whole(l), whole(r))
    }
}

/// More small functions the converted code may call.
const HELPERS: &[(&str, &str)] = &[
    ("remap", "// A number's place in one range, moved into another.\nfn remap(v, from, to, low, high) {\n    if to == from { return low; }\n    low + (v - from).to_float() * (high - low) / (to - from)\n}"),
    ("ease_towards", "// Most of the way (99%) from `at` to `target` in `time` seconds.\nfn ease_towards(at, target, dt, time) {\n    target + (at - target) * (0.01).pow(dt.to_float() / time)\n}"),
    ("sequence", "// Run each of `[#{ time, callback }]` at its time.\nfn sequence(steps) {\n    let g = timer.group();\n    for s in steps { g.after(s.time, s.callback); }\n    g\n}"),
];

/// Whether anything in `e` leaves early, or calls `super.m`.
fn has_return(e: &Expr) -> bool {
    match &e.kind {
        K::Return(_) => true,
        K::Block(v) => v.iter().any(has_return),
        K::If(_, a, b) => has_return(a) || b.as_ref().is_some_and(|b| has_return(b)),
        K::For(_, _, _, b) | K::While(_, b, _) => has_return(b),
        K::Switch(_, c, d) => c.iter().any(|c| has_return(&c.body)) || d.as_ref().is_some_and(|d| has_return(d)),
        _ => false,
    }
}
fn is_super(e: &Expr, m: &str) -> bool {
    matches!(&e.kind, K::Call(f, _) if matches!(&f.kind, K::Field(o, n, _) if matches!(o.kind, K::Super) && &**n == m))
}
/// The super call passes on just what the method was given.
fn passes_on(e: &Expr, d: &FuncDef) -> bool {
    matches!(&e.kind, K::Call(_, a) if a.iter().zip(&d.args).all(|(a, p)| matches!(&a.kind, K::Ident(n) if *n == p.name)))
}
fn calls_super(e: &Expr, m: &str) -> usize {
    let src = format!("{:?}", e.kind);
    src.matches(&format!("kind: Super, line: {}", 0)).count().max(src.match_indices("Super").filter(|(i, _)| src[*i..].chars().take(60).collect::<String>().contains(&format!("\"{m}\""))).count())
}

/// Where the engine's own part comes in a hook a character overrides.
#[derive(PartialEq, Clone, Copy)]
enum Default {
    /// It runs first: the script's part is an `after` block.
    First,
    /// It runs once the block is done.
    Last,
    /// The script does it where it wants it, or not at all.
    ByHand,
}

impl Vs<'_> {
    /// Look through a hook (and what it inherits) for its `super` call.
    fn default_of(&self, depth: usize, m: &str, d: &FuncDef) -> Default {
        let K::Block(v) = &d.body.kind else { return Default::ByHand };
        let n = calls_super(&d.body, m);
        let next = find_method(&self.chain, depth + 1, m);
        let below = next.as_ref().map(|(i, d)| self.default_of(*i, m, d));
        let at = |i: Option<&Expr>| i.is_some_and(|e| is_super(e, m) && passes_on(e, d));
        let notes = m.starts_with("onNote");
        if n == 1 && at(v.first()) {
            // (Its own animation after the engine's needs an `after` block; without one, either will do.)
            return match below {
                None | Some(Default::First) => Default::First,
                Some(Default::Last) if v.len() == 1 => Default::Last,
                _ => Default::ByHand,
            };
        }
        if n == 1 && at(v.last()) && !v.iter().any(has_return) && !notes {
            return match below {
                None | Some(Default::Last) => Default::Last,
                _ => Default::ByHand,
            };
        }
        Default::ByHand
    }
}

/// Convert every script at once. The result has one entry per source, in order.
pub fn translate_all(sources: &[Source]) -> Vec<Out> {
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(s, || translate_here(sources))
            .ok()
            .and_then(|h| h.join().ok())
            .unwrap_or_else(|| sources.iter().map(|s| Out { path: s.path.clone(), tape: String::new(), unsupported: BTreeSet::from(["the converter stopped".to_owned()]) }).collect())
    })
}

fn translate_here(sources: &[Source]) -> Vec<Out> {
    let defines = hx2tape::defines();
    let mut set = Set { classes: HashMap::new(), enums: HashMap::new(), fields: HashMap::new(), shown: BTreeSet::new() };
    let mut modules = vec![];
    for s in sources {
        let m = hx2tape::parse_module(&s.text, &s.path, &defines);
        if let Ok(m) = &m {
            for c in &m.classes {
                TEXTS.with(|t| t.borrow_mut().insert(c.name.to_string(), s.text.clone()));
                set.classes.insert(c.name.clone(), c.clone());
            }
            for e in &m.enums {
                set.enums.insert(e.name.clone(), e.values.clone());
            }
        }
        modules.push(m);
    }
    // What a stage or song reads on a character: `getGirlfriend().trainPassing`.
    let mut on_actor = BTreeSet::new();
    for s in sources {
        for get in ["getGirlfriend()", "getBoyfriend()", "getDad()", "character"] {
            for (i, _) in s.text.match_indices(get) {
                let r = s.text[i + get.len()..].trim_start();
                let r = r.strip_prefix('?').unwrap_or(r);
                if let Some(r) = r.strip_prefix('.') {
                    on_actor.insert(r.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next().unwrap_or("").to_owned());
                }
            }
        }
    }
    for c in set.classes.values() {
        if matches!(kind_of(&set.chain(c).1), Kind::Sprite | Kind::Group) {
            let text = TEXTS.with(|t| t.borrow().get(&*c.name).cloned().unwrap_or_default());
            for (n, t) in declared_types(&text, &set.classes) {
                set.fields.entry(n).or_insert(t);
            }
        }
    }
    for c in set.classes.values() {
        if kind_of(&set.chain(c).1) == Kind::Actor {
            for f in &c.fields {
                if on_actor.contains(&*f.name) && !HOOKS.iter().any(|h| h.0 == &*f.name) && !matches!(&*f.name, "reset" | "resetCharacter") {
                    set.shown.insert(f.name.to_string());
                }
            }
        }
    }
    sources
        .iter()
        .zip(&modules)
        .map(|(s, m)| {
            let mut unsupported = BTreeSet::new();
            let tape = match m {
                Err(e) => {
                    unsupported.insert(e.to_string());
                    String::new()
                }
                Ok(m) => file(&set, s, m, &mut unsupported),
            };
            Out { path: s.path.clone(), tape, unsupported }
        })
        .collect()
}

fn file(set: &Set, s: &Source, m: &hx2tape::ast::Module, bad: &mut BTreeSet<String>) -> String {
    let name = s.path.replace('\\', "/");
    let mut out = format!("// {name}: converted by RM Engine to the Mixtape API from the game's own script.\n");
    let kinds: Vec<Kind> = m.classes.iter().map(|c| kind_of(&set.chain(c).1)).collect();
    if !kinds.is_empty() && kinds.iter().all(|k| *k == Kind::Note) {
        out.push_str("// Note kinds the chart uses; the characters' scripts say what they do.\n\n");
        for c in &m.classes {
            let args = find_method(std::slice::from_ref(c), 0, "new").and_then(|(_, d)| {
                let K::Block(v) = &d.body.kind else { return None };
                v.iter().find_map(|e| match &e.kind {
                    K::Call(f, a) if matches!(f.kind, K::Super) => Some(a.clone()),
                    _ => None,
                })
            });
            match args.as_deref() {
                Some([id, title, ..]) => out.push_str(&format!("note.define({}, #{{ title: {} }});\n", print(id), print(title))),
                Some([id]) => out.push_str(&format!("note.define({});\n", print(id))),
                _ => {
                    bad.insert(format!("{}: a note kind without an id", c.name));
                }
            }
            if c.fields.iter().any(|f| *f.name != *"new") {
                bad.insert(format!("{}: a note kind that does something", c.name));
            }
        }
        return check(&name, out, bad);
    }
    let [c] = m.classes.as_slice() else {
        bad.insert(format!("{} classes in one file", m.classes.len()));
        return out;
    };
    let (chain, base) = set.chain(c);
    let kind = kinds[0];
    if matches!(kind, Kind::Other | Kind::Note) {
        bad.insert(format!("a class built on {base}"));
        return out;
    }
    if kind == Kind::Shader {
        out.push_str("// Built in: `shader.pulse()`.\n");
        return check(&name, out, bad);
    }
    let is_class = matches!(kind, Kind::Sprite | Kind::Group);
    let mut types = HashMap::new();
    for c in &chain {
        for (n, t) in types_of(set, c, s) {
            types.entry(n).or_insert(t);
        }
    }
    let mut v = Vs { set, chain, kind, is_class, types, globals: BTreeMap::new(), params: BTreeMap::new(), returns: BTreeMap::new(), scopes: vec![], helpers: BTreeSet::new(), unsupported: BTreeSet::new(), at: (0, String::new()), wanted: vec![], seen: BTreeSet::new(), by_hand: false };
    v.collect_globals();
    let mut body = String::new();
    // Again until what everything is has settled.
    for _ in 0..4 {
        v.unsupported.clear();
        v.helpers.clear();
        v.seen.clear();
        body = match if is_class { v.write_class(c) } else { v.write_script() } {
            Ok(b) => b,
            Err(e) => {
                bad.insert(e);
                return out;
            }
        };
    }
    bad.extend(v.unsupported.iter().cloned());
    if let Some(what) = kind.made_for() {
        // Which one: the id it hands its base class; a DJ goes by its class's name.
        let id = if kind == Kind::Dj { Some(c.name.to_string()) } else { v.chain.iter().find_map(|c| base_id(c)) };
        match id {
            Some(id) => out.push_str(&format!("//! {what}: {id}\n")),
            None => {
                bad.insert(format!("a {what} without an id"));
            }
        }
    }
    out.push_str("// Conditions work as in Haxe here: `none`, `false` and 0 count as false.\n//! haxe-conditions\n\n");
    let mut enums: Vec<_> = set.enums.iter().filter(|(n, _)| body.contains(&format!("{n}::"))).collect();
    enums.sort();
    for (n, vals) in enums {
        out.push_str(&format!("enum {n} {{ {} }}\n\n", vals.join(", ")));
    }
    let mut uses: Vec<&Rc<str>> = set.classes.keys().filter(|n| **n != c.name && body.contains(&format!("{n}.new("))).collect();
    uses.sort();
    for n in &uses {
        out.push_str(&format!("use {n};\n"));
    }
    if !uses.is_empty() {
        out.push('\n');
    }
    out.push_str(&body);
    for n in &v.helpers {
        if let Some(h) = HELPERS.iter().find(|h| h.0 == *n).map(|h| h.1).or_else(|| helper(n).map(|h| h.2)) {
            out.push_str(&format!("\n{h}\n"));
        }
    }
    check(&name, out, bad)
}

/// `super("id")` in a constructor.
fn base_id(c: &Rc<ClassDecl>) -> Option<String> {
    let (_, d) = find_method(std::slice::from_ref(c), 0, "new")?;
    let K::Block(v) = &d.body.kind else { return None };
    v.iter().find_map(|e| match &e.kind {
        K::Call(f, a) if matches!(f.kind, K::Super) => a.first().and_then(lit_str).map(str::to_owned),
        _ => None,
    })
}

fn check(name: &str, out: String, bad: &mut BTreeSet<String>) -> String {
    // (A character's script has `self`, as the game gives it.)
    if let Err(e) = crate::compiles(name, &format!("let __self = none; {out}")) {
        bad.insert(e);
    }
    out
}

/// The types written in a class's own file.
fn types_of(set: &Set, c: &ClassDecl, s: &Source) -> HashMap<String, T> {
    TEXTS.with(|t| {
        let t = t.borrow();
        let src = t.get(&*c.name).map(String::as_str).unwrap_or(&s.text);
        declared_types(src, &set.classes)
    })
}

thread_local! {
    /// Each class's file, for its types.
    static TEXTS: std::cell::RefCell<HashMap<String, String>> = std::cell::RefCell::new(HashMap::new());
}

impl Vs<'_> {
    fn collect_globals(&mut self) {
        let chain = self.chain.clone();
        for c in chain.iter().rev() {
            for f in &c.fields {
                if let FieldKind::Var(_) = &f.kind {
                    if !f.getter {
                        let t = self.types.get(&*f.name).cloned().unwrap_or(T::Any);
                        self.globals.insert(f.name.to_string(), t);
                    }
                }
            }
        }
        // Names assigned that are declared nowhere: HScript makes them the script's.
        for c in &chain {
            for f in &c.fields {
                if let FieldKind::Func(d) = &f.kind {
                    let mut names = BTreeSet::new();
                    crate::hx_native::assigned(&d.body, &mut names);
                    let src = format!("{:?}", d.body.kind);
                    for n in names {
                        let local = d.args.iter().any(|a| *a.name == *n) || src.contains(&format!("Var([(\"{n}\"")) || src.contains(&format!("\"{n}\", Some(Expr"));
                        if !local && !self.globals.contains_key(&n) && !self.is_engine_field(&n) {
                            let t = self.types.get(&n).cloned().unwrap_or(T::Any);
                            self.globals.insert(n, t);
                        }
                    }
                }
            }
        }
    }

    fn does_nothing(&mut self, n: &str) -> bool {
        let Some((d, f)) = find_method(&self.chain, 0, n) else { return true };
        self.at = (d, n.to_owned());
        self.scopes.clear();
        let f = self.func(&f, None);
        self.at = (0, String::new());
        empty(&f.body)
    }

    /// Whether a bare name is a field of the engine's class.
    fn is_engine_field(&mut self, n: &str) -> bool {
        let (o, t) = self.me();
        let n0 = self.unsupported.len();
        if n == "shader" && self.kind == Kind::Stage {
            return false;
        }
        self.member(o, &t, n, false);
        let ok = self.unsupported.len() == n0;
        self.unsupported.clear();
        ok && !matches!(t, T::Map | T::Any)
    }

    /// The function at `depth` of the chain called `n`, as code.
    fn write_fn(&mut self, depth: usize, n: &str) -> Result<(FuncDef, String), String> {
        let Some((_, d)) = find_method(&self.chain, depth, n) else { return Err(format!("no function {n}")) };
        self.at = (depth, n.to_owned());
        self.scopes.clear();
        let p = self.params.get(&format!("{depth}:{n}")).cloned();
        let f = self.func(&d, p.as_deref());
        let name = self.fn_name(depth, n);
        let code = Printer::default().plain_ends().function(&name, &f)?;
        self.at = (0, String::new());
        Ok((f, code))
    }

    fn write_script(&mut self) -> Result<String, String> {
        let chain = self.chain.clone();
        // Fields, the base's first; a constructor's own lines after them.
        let mut vars = String::new();
        let mut done = BTreeSet::new();
        for (i, c) in chain.iter().enumerate().rev() {
            for f in &c.fields {
                let FieldKind::Var(init) = &f.kind else { continue };
                // The nearest class's value counts.
                if f.getter || !done.insert(f.name.clone()) {
                    continue;
                }
                let init = chain[..=i].iter().find_map(|c| c.fields.iter().find(|x| x.name == f.name).and_then(|x| if let FieldKind::Var(v) = &x.kind { v.clone() } else { None })).or_else(|| init.clone());
                self.scopes = vec![HashMap::new()];
                let v = match &init {
                    Some(e) => {
                        let (v, t) = self.expr(e);
                        if t != T::Any && !matches!(&t, T::List(x) if **x == T::Any) && t != T::Num {
                            self.learn(&f.name, &t);
                        }
                        whole((v, t))
                    }
                    None => nil(),
                };
                if matches!(self.globals.get(&*f.name), Some(T::Gone)) {
                    continue;
                }
                let v = print(&v);
                if self.kind == Kind::Actor && self.set.shown.contains(&*f.name) {
                    vars.push_str(&format!("// (Other scripts use this too.)\nshared.{} = {v};\n", f.name));
                } else {
                    vars.push_str(&format!("let mut {} = {v};\n", Self::own(&f.name)));
                }
            }
        }
        for n in self.globals.keys().filter(|n| !done.contains(&***n)) {
            vars.push_str(&format!("let mut {} = none;\n", Self::own(n)));
        }

        // What runs as the script loads, and once the stage is up.
        let mut load: Vec<Expr> = vec![];
        let mut p = Printer::default().plain_ends();
        for i in (0..chain.len()).rev() {
            if let Some((d, f)) = find_method(&chain, i, "new").filter(|f| f.0 == i) {
                self.at = (d, "new".into());
                self.scopes.clear();
                let f = self.func(&f, None);
                if let K::Block(v) = f.body.kind {
                    // (A constructor that only names the character.)
                    load.extend(v.into_iter().filter(|e| !matches!(&e.kind, K::If(..))));
                }
            }
        }
        let mut fns = String::new();
        let mut blocks = String::new();
        let mut ready = String::new();
        let mut on_load = String::new();
        self.at = (0, String::new());
        if !load.is_empty() {
            on_load.push_str(&p.statements(&load)?);
        }
        let has = |n: &str| find_method(&chain, 0, n);
        if let Some((d, _)) = has("onCreate").filter(|_| self.kind != Kind::Card) {
            let (f, _) = self.write_fn(d, "onCreate")?;
            if let K::Block(v) = f.body.kind {
                let code = p.statements(&v)?;
                if self.kind == Kind::Stage { &mut ready } else { &mut on_load }.push_str(&code);
            }
        }
        for (hook, set_as) in [("getDeathQuote", "death_quote"), ("getDeathCameraOffsets", "death_camera_by")] {
            if self.kind == Kind::Actor {
                if let Some((d, _)) = has(hook) {
                    let w = self.want(d, hook);
                    on_load.push_str(&format!("    self.{set_as} = {w};\n"));
                }
            }
        }
        if let Some((_, d)) = has("getAtlasSettings").filter(|_| self.kind == Kind::Actor) {
            // Layers of the picture it leaves out: `if (layer.name.startsWith("HAT")) layer.visible = false`.
            let src = format!("{:?}", d.body.kind);
            let of = src.split("\"startsWith\"").nth(1).and_then(|s| s.split("Str(\"").nth(1)).and_then(|s| s.split('"').next());
            match of.filter(|_| src.contains("\"visible\"")) {
                Some(l) => on_load.push_str(&format!("    self.hide_layers(\"{l}\");\n")),
                None => {
                    self.bad("getAtlasSettings()");
                }
            }
        }
        if self.kind == Kind::Stage {
            let mut first = String::new();
            if let Some((d, _)) = has("buildStage") {
                let (f, _) = self.write_fn(d, "buildStage")?;
                if let K::Block(v) = f.body.kind {
                    first.push_str(&p.statements(&v)?);
                }
            }
            if let Some((d, f)) = has("addProp") {
                self.params.insert(format!("{d}:addProp"), vec![T::Sprite, T::Str]);
                let w = self.want(d, "addProp");
                let args = if f.args.len() > 1 { "p, p.name" } else { "p" };
                first.push_str(&format!("    for p in stage.items {{ {w}({args}); }}\n"));
            }
            ready.insert_str(0, &first);
            if let Some((d, f)) = has("addCharacter") {
                self.params.insert(format!("{d}:addCharacter"), vec![T::Actor, T::Str]);
                let w = self.want(d, "addCharacter");
                let two = f.args.len() > 1;
                for s in ["spectator", "player", "opponent"] {
                    ready.push_str(&format!("    if {s}.id != none {{ {w}({s}{}); }}\n", if two { format!(", \"{s}\"") } else { String::new() }));
                }
                blocks.push_str(&format!("\n// Someone else took a character's place.\non actor_change(e) {{\n    {w}(e.actor{});\n}}\n", if two { ", e.actor.slot" } else { "" }));
            }
            if let Some((d, _)) = has("onSongLoaded") {
                let (f, _) = self.write_fn(d, "onSongLoaded")?;
                self.seen.insert((d, "onSongLoaded".into()));
                if let K::Block(v) = f.body.kind {
                    ready.push_str(&p.statements(&v)?);
                }
            }
        } else if let Some((d, _)) = has("onAdd") {
            let (f, _) = self.write_fn(d, "onAdd")?;
            if let K::Block(v) = f.body.kind {
                ready.push_str(&p.statements(&v)?);
            }
        }

        let menu = self.kind.made_for().is_some();
        let hooks: Vec<(&str, &str, &str, bool, &[&str])> = if menu {
            MENU_HOOKS.iter().filter(|h| h.0 == self.kind).map(|h| (h.1, "on", h.2, h.3, h.4)).collect()
        } else {
            HOOKS.iter().map(|h| (h.0, h.1, h.2, false, &[] as &[&str])).collect()
        };
        for (hook, phase, event, engine_too, takes) in hooks {
            let Some((d, def)) = has(hook) else { continue };
            let own_part = engine_too || self.kind == Kind::Actor && matches!(hook, "playAnimation" | "dance" | "set_alpha" | "onNoteHit" | "onNoteMiss" | "onNoteGhostMiss" | "onNoteHoldDrop");
            if !own_part && matches!(hook, "playAnimation" | "dance" | "set_alpha") {
                continue;
            }
            let how = if own_part { self.default_of(d, hook, &def) } else { Default::Last };
            self.by_hand = how == Default::ByHand;
            let (f, _) = self.write_fn(d, hook)?;
            self.by_hand = false;
            let K::Block(mut stmts) = f.body.kind else { continue };
            if stmts.is_empty() && how != Default::ByHand {
                continue;
            }
            // Its parameters, out of the event.
            let given: &[&str] = match hook {
                _ if menu => takes,
                "playAnimation" => &["anim", "force", "hold", "reverse"],
                "dance" => &["force"],
                "set_alpha" => &["alpha"],
                "onAnimationFinished" => &["anim"],
                "onAnimationFrame" => &["anim", "frame", "frame"],
                "update" => &["dt"],
                _ => &[],
            };
            let code = p.statements(&stmts)?;
            let mut head: Vec<Expr> = vec![];
            for (a, g) in f.args.iter().zip(given) {
                if uses_word(&code, &a.name) {
                    head.push(ex(K::Var(vec![(a.name.clone(), Some(raw(&format!("e.{g}"))))])));
                }
            }
            if how == Default::ByHand {
                head.insert(0, if hook.starts_with("onNote") { raw_call("e.no_anim(self)") } else { raw_call("e.cancel()") });
            }
            head.append(&mut stmts);
            let phase = if how == Default::First { "after" } else { phase };
            blocks.push_str(&format!("\n{phase} {event}(e) {{\n{}}}\n", p.statements(&head)?));
        }
        if let Some((d, _)) = has("isSongNew") {
            let w = self.want(d, "isSongNew");
            blocks.push_str(&format!("\n// Whether Freeplay marks it as new.\non song_info(e) {{\n    e.is_new = {w}(e.difficulty, e.variation);\n}}\n"));
        }
        // What the menus ask.
        let mut asks: BTreeMap<&str, String> = BTreeMap::new();
        for &(k, n, event, field, given) in MENU_ASKS {
            if let Some((d, _)) = has(n).filter(|_| k == self.kind) {
                let w = self.want(d, n);
                asks.entry(event).or_default().push_str(&format!("    e.{field} = {w}({given});\n"));
            }
        }
        for (event, body) in asks {
            blocks.push_str(&format!("\non {event}(e) {{\n{body}}}\n"));
        }
        if let Some((d, _)) = has("getMusicPreviewMult").filter(|_| self.kind == Kind::Dj) {
            let w = self.want(d, "getMusicPreviewMult");
            blocks.push_str(&format!("\n// How loud the song's preview is.\non update {{\n    dj.preview_volume = {w}();\n}}\n"));
        }
        if let Some((d, _)) = has("applyExitMovers").filter(|_| self.kind == Kind::Card) {
            self.params.insert(format!("{d}:applyExitMovers"), vec![T::Moves(false), T::Moves(true)]);
            self.seen.insert((d, "applyExitMovers".into()));
            let (f, _) = self.write_fn(d, "applyExitMovers")?;
            if let K::Block(v) = f.body.kind {
                blocks.push_str(&format!("\n// Where its parts go when Freeplay closes, and for character select.\nafter card_create {{\n{}}}\n", p.statements(&v)?));
            }
        }
        while let Some((d, n, hand)) = self.wanted.pop() {
            // (A hook another function calls too.)
            // (The engine's own part where the block that calls it does that by hand.)
            self.by_hand = hand;
            let (_, code) = self.write_fn(d, &n)?;
            self.by_hand = false;
            fns.push('\n');
            fns.push_str(&code);
        }
        // Anything it overrides that nothing here runs.
        for c in &chain {
            for f in c.fields.iter().filter(|f| matches!(f.kind, FieldKind::Func(_))) {
                let n = &*f.name;
                let run = self.is_hook(n) || self.seen.iter().any(|s| s.1 == n) || n.starts_with("get_CACHE") || UNUSED.contains(&n) || self.set.shown.contains(n);
                let theirs = n.starts_with("on") || TEXTS.with(|t| t.borrow().get(&*c.name).is_some_and(|t| t.lines().any(|l| l.contains("override") && l.contains(&format!("function {n}(")))));
                if !run && theirs && !self.does_nothing(n) {
                    self.unsupported.insert(format!("{n}() is never run"));
                }
            }
        }
        let mut out = vars;
        out.push_str(&fns);
        if !on_load.is_empty() {
            out.push_str(&format!("\non load {{\n{on_load}}}\n"));
        }
        if !ready.is_empty() {
            out.push_str(&format!("\non ready {{\n{ready}}}\n"));
        }
        out.push_str(&blocks);
        if fns.is_empty() && on_load.is_empty() && ready.is_empty() && blocks.is_empty() {
            return Ok("// Nothing to run: the engine does what this script asked for by itself.\n".into());
        }
        Ok(out)
    }

    fn write_class(&mut self, c: &ClassDecl) -> Result<String, String> {
        let mut out = format!("class {}: {} {{\n", c.name, if self.kind == Kind::Group { "group" } else { "sprite" });
        for f in &c.fields {
            let FieldKind::Var(init) = &f.kind else { continue };
            self.scopes = vec![HashMap::new()];
            let v = match init {
                Some(e) => {
                    let (v, t) = self.expr(e);
                    self.learn(&f.name, &t);
                    format!(" = {}", print(&v))
                }
                None => String::new(),
            };
            out.push_str(&format!("    {}let mut {}{v};\n", if f.is_static { "static " } else { "" }, f.name));
        }
        let mut methods = vec![];
        for f in &c.fields {
            let FieldKind::Func(d) = &f.kind else { continue };
            self.at = (0, f.name.to_string());
            self.scopes.clear();
            let p = self.params.get(&format!("0:{}", f.name)).cloned();
            let g = self.func(d, p.as_deref());
            let mut code = Printer::default().plain_ends().function(&f.name, &g)?;
            // A sprite or group is made before its script says more about it.
            if &*f.name == "new" && !code.contains("super.new(") {
                if let Some(i) = code.find("{\n") {
                    code.insert_str(i + 2, "    super.new();\n");
                }
            }
            // `fn x(a)` as a method.
            let (head, rest) = code.split_once('(').ok_or("no function")?;
            let sep = if rest.starts_with(')') { "" } else { ", " };
            methods.push(format!("{head}(&mut self{sep}{rest}").lines().map(|l| if l.is_empty() { "\n".into() } else { format!("    {l}\n") }).collect::<String>());
        }
        self.at = (0, String::new());
        self.wanted.clear();
        for m in methods {
            out.push('\n');
            out.push_str(&m);
        }
        out.push_str("}\n");
        Ok(out)
    }
}

fn raw_call(c: &str) -> Expr {
    let (f, a) = c.trim_end_matches(')').split_once('(').unwrap_or((c, ""));
    fun(f, if a.is_empty() { vec![] } else { vec![raw(a)] })
}
fn uses_word(code: &str, w: &str) -> bool {
    code.match_indices(w).any(|(i, _)| {
        let ok = |c: Option<char>| !c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        ok(code[..i].chars().next_back()) && ok(code[i + w.len()..].chars().next())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `.hxc` under VS2TAPE_DIR, written to VS2TAPE_OUT, with what's missing.
    #[test]
    #[ignore]
    fn corpus() {
        fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "hxc") {
                    out.push(p);
                }
            }
        }
        let dir = std::path::PathBuf::from(std::env::var("VS2TAPE_DIR").unwrap());
        let out = std::path::PathBuf::from(std::env::var("VS2TAPE_OUT").unwrap());
        let mut files = vec![];
        walk(&dir, &mut files);
        files.sort();
        let sources: Vec<Source> = files.iter().map(|f| Source { path: f.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/"), text: String::from_utf8_lossy(&std::fs::read(f).unwrap()).replace("\r\n", "\n") }).collect();
        let mut ok = 0;
        for r in translate_all(&sources) {
            if r.unsupported.is_empty() {
                ok += 1;
                println!("ok   {}", r.path);
            } else {
                println!("MISS {} {:?}", r.path, r.unsupported);
            }
            let p = out.join(r.path.replace(".hxc", ".tape"));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, r.tape).unwrap();
        }
        println!("{ok} of {} native", sources.len());
    }
}
