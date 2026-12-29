//! A Psych Engine mod's HScript files (`.hx`) as plain Mixtape API scripts.
//!
//! The Haxe is read by `hx2tape`'s parser, its Psych and Flixel names are
//! swapped for the Mixtape API's in the syntax tree, and `hx2tape`'s printer
//! writes the result. Light type tracking (from `var x:FlxSprite`, first
//! values and parameter names) tells a character's `x` from a sprite's.
//!
//! What has no Mixtape API name is left out and listed for the report.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use hx2tape::ast::{Arg, BinOp, Case, Const, Expr, ExprKind as K, FuncDef, InterpPart, UnOp};
use hx2tape::{raw, Printer};

use crate::psych_api::{ease_lit, field, game_value, root, Kind, BLOCKS};
use crate::{mangle, Emitter, Scope, Translation};

/// What a value is, where it matters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum T {
    Any,
    Str,
    List,
    Map,
    Actor,
    /// The stage spot a character stands on (`gfGroup`).
    Spot,
    /// A list of characters.
    Actors,
    /// A list of sprites.
    Sprites,
    Note,
    Notes,
    Sprite,
    Hud,
    Cam,
    Text,
    Sound,
    Voice,
    /// Every vocal track at once.
    Voices,
    /// The shaders on a camera.
    Shaders,
    Shader,
    /// Where the camera looks for a character.
    Focus,
    /// `[x, y]`.
    Point,
    Scene,
    Speaker,
    /// `StageData.getStageFile(...)`.
    StageFile,
    /// `new Alphabet(...)`: a group of letters.
    Letters,
    /// `new FlxButton(...)`: a sprite the mouse presses.
    Button,
    /// `new CheckboxThingie(...)`.
    Checkbox,
}

/// What the mod's `.hx` files share.
#[derive(Debug, Default)]
pub struct Shared {
    /// Names given to `setVar`.
    vars: BTreeSet<String>,
    /// Functions a script hands to the others (`setOnHScript`), and how many arguments they take.
    funcs: BTreeMap<String, usize>,
    /// Declared types by variable name, used where a file says nothing.
    types: HashMap<String, T>,
    /// What each `setVar` name holds, where the source says.
    held: HashMap<String, T>,
    /// Functions a script's Haxe gives every Lua script (`Lua_helper.add_callback`),
    /// and how many arguments they take.
    pub(crate) given: BTreeMap<String, usize>,
    /// How wide a letter of the mod's `vcr` font is, as a part of its size
    /// (0: its letters differ). None: the game's own.
    pub vcr: Option<f64>,
    /// The mod was written for Psych 0.6: it names the game's classes without
    /// their packages, which later versions don't find.
    pub(crate) psych_06: bool,
    /// The key held for the notes of a lane a script makes (`new StrumNote`).
    lane_key: Option<String>,
}

impl Shared {
    /// Psych gives each letter a whole number of pixels, RM Engine its exact
    /// width: what `spacing` makes text in the `vcr` font as wide as Psych's.
    pub(crate) fn spacing(&self, size: f64) -> f64 {
        let w = size * self.letter();
        ((w.round() - w) * 1000.0).round() / 1000.0
    }

    pub(crate) fn letter(&self) -> f64 {
        self.vcr.unwrap_or(0.586)
    }
}

fn type_named(n: &str) -> Option<T> {
    Some(match n {
        "StrumNote" | "FlxSprite" | "ModchartAnimateSprite" | "FlxBackdrop" | "ModchartSprite" | "BGSprite" | "FlxTrail" | "FlxAnimate" | "HealthIcon" => T::Sprite,
        "FlxText" => T::Text,
        "Alphabet" => T::Letters,
        "FlxButton" => T::Button,
        "CheckboxThingie" => T::Checkbox,
        "FlxCamera" => T::Cam,
        "FlxSound" => T::Sound,
        "FlxRuntimeShader" => T::Shader,
        "Character" | "Boyfriend" => T::Actor,
        "Note" => T::Note,
        "CutsceneHandler" => T::Scene,
        "ABotSpeaker" => T::Speaker,
        "String" => T::Str,
        "StageFile" => T::StageFile,
        "Array" => T::List,
        _ => return None,
    })
}

/// `name:Type` anywhere in the source.
fn declared_types(src: &str) -> HashMap<String, T> {
    let mut out = HashMap::new();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    for (i, _) in src.match_indices(':') {
        let name = src[..i].trim_end().rsplit(|c| !word(c)).next().unwrap_or("");
        let ty = src[i + 1..].trim_start().split(|c| !word(c)).next().unwrap_or("");
        if let (false, Some(t)) = (name.is_empty(), type_named(ty)) {
            out.entry(name.to_owned()).or_insert(t);
        }
    }
    out
}

/// The plain text given as the first argument of each `call(`.
fn first_strings(src: &str, call: &str) -> Vec<String> {
    src.match_indices(call)
        .filter(|(i, _)| !src[..*i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
        .filter_map(|(i, _)| {
            let r = src[i + call.len()..].trim_start();
            let q = r.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
            r[1..].split_once(q).map(|(s, _)| s.to_owned())
        })
        .collect()
}

/// `setVar('name', value)`: what kind of thing each name holds.
fn held_types(src: &str, types: &HashMap<String, T>) -> Vec<(String, T)> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    // What a variable was made as (`var x = new FlxCamera(...)`).
    let made = |n: &str| {
        src.match_indices(n).find_map(|(i, _)| {
            if src[..i].ends_with(word) {
                return None;
            }
            let v = src[i + n.len()..].trim_start().strip_prefix('=')?.trim_start();
            if let Some(c) = v.strip_prefix("new ") {
                return type_named(c.trim_start().split(|c| !word(c)).next()?);
            }
            (v.starts_with("game.vocals")).then_some(T::Voices)
        })
    };
    src.match_indices("setVar(")
        .filter_map(|(i, _)| {
            let r = src[i + 7..].trim_start();
            let q = r.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
            let (name, rest) = r[1..].split_once(q)?;
            let v = rest.trim_start().strip_prefix(',')?.trim_start();
            let v = v.split(|c| !word(c)).next()?;
            Some((name.to_owned(), types.get(v).copied().or_else(|| made(v))?))
        })
        .collect()
}

impl Shared {
    /// Whether one of the mod's scripts gives `setVar` this name.
    pub(crate) fn has_var(&self, name: &str) -> bool {
        self.vars.contains(name)
    }

    pub fn scan<'a>(sources: impl IntoIterator<Item = &'a str>) -> Self {
        let mut s = Shared::default();
        for src in sources {
            s.vars.extend(first_strings(src, "setVar("));
            if src.contains("new StrumNote(") {
                s.lane_key = s.lane_key.or_else(|| first_strings(src, "keyPressed(").into_iter().next());
            }
            s.psych_06 |= src.split("PropertyFromClass(").skip(1).any(|r| {
                let name = r.trim_start().get(1..).unwrap_or("").split(['"', '\'']).next().unwrap_or("");
                matches!(name, "PlayState" | "ClientPrefs" | "GameOverSubstate" | "Conductor")
            });
            for c in ["setOnHScript(", "setOnScripts("] {
                for f in first_strings(src, c) {
                    if let Some((_, r)) = src.split_once(&format!("function {f}(")) {
                        let args = r.split(')').next().unwrap_or("").trim();
                        s.funcs.insert(f, if args.is_empty() { 0 } else { args.split(',').count() });
                    }
                }
            }
            for (i, _) in src.match_indices("add_callback(") {
                let r = &src[i + 13..];
                let (Some(name), Some((_, args))) = (r.split(')').next().unwrap_or("").split(['"', '\'']).nth(1).map(str::to_owned), r.split_once("function(")) else { continue };
                let args = args.split(')').next().unwrap_or("").trim();
                s.given.insert(name, if args.is_empty() { 0 } else { args.split(',').count() });
            }
            let types = declared_types(src);
            for (n, t) in held_types(src, &types) {
                s.held.entry(n).or_insert(t);
            }
            for (n, t) in types {
                s.types.entry(n).or_insert(t);
            }
        }
        s
    }
}

pub(crate) fn ex(kind: K) -> Expr {
    Expr { kind, line: 0 }
}
pub(crate) fn nil() -> Expr {
    ex(K::Const(Const::Null))
}
pub(crate) fn text(s: &str) -> Expr {
    ex(K::Const(Const::Str(s.into())))
}
pub(crate) fn flag(b: bool) -> Expr {
    ex(K::Const(Const::Bool(b)))
}
pub(crate) fn dot(o: Expr, f: &str) -> Expr {
    ex(K::Field(Box::new(o), f.into(), false))
}
pub(crate) fn call(f: Expr, a: Vec<Expr>) -> Expr {
    ex(K::Call(Box::new(f), a))
}
pub(crate) fn fun(name: &str, a: Vec<Expr>) -> Expr {
    call(raw(name), a)
}
pub(crate) fn method(o: Expr, m: &str, a: Vec<Expr>) -> Expr {
    call(dot(o, m), a)
}
pub(crate) fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
    ex(K::Bin(op, Box::new(a), Box::new(b)))
}
pub(crate) fn set(o: Expr, v: Expr) -> Expr {
    ex(K::Assign(None, Box::new(o), Box::new(v)))
}
pub(crate) fn list(v: Vec<Expr>) -> Expr {
    ex(K::Array(v))
}
pub(crate) fn not(e: Expr) -> Expr {
    match e.kind {
        K::Const(Const::Bool(b)) => flag(!b),
        _ => ex(K::Unop(UnOp::Not, false, Box::new(e))),
    }
}
/// Statements where one is expected.
fn block(mut v: Vec<Expr>) -> Expr {
    v.push(nil());
    ex(K::Block(v))
}
pub(crate) fn opts(v: Vec<(&str, Option<Expr>)>) -> Expr {
    ex(K::Object(v.into_iter().filter_map(|(k, e)| e.map(|e| (Rc::from(k), e))).collect()))
}
pub(crate) fn is_null(e: &Expr) -> bool {
    matches!(e.kind, K::Const(Const::Null))
}
pub(crate) fn lit_str(e: &Expr) -> Option<&str> {
    match &e.kind {
        K::Const(Const::Str(s)) => Some(s),
        _ => None,
    }
}
pub(crate) fn lit_int(e: &Expr) -> Option<i64> {
    match &e.kind {
        K::Const(Const::Int(i)) => Some(*i),
        _ => None,
    }
}
pub(crate) fn lit_bool(e: &Expr) -> Option<bool> {
    match &e.kind {
        K::Const(Const::Bool(b)) => Some(*b),
        _ => None,
    }
}
/// `function f() {}`, which the parser gives as a variable holding it.
pub(crate) fn named_function(e: &Expr) -> Option<&Rc<FuncDef>> {
    match &e.kind {
        K::Function(d) if !d.name.is_empty() => Some(d),
        K::Var(v) => match v.as_slice() {
            [(n, Some(Expr { kind: K::Function(d), .. }))] if *n == d.name => Some(d),
            _ => None,
        },
        _ => None,
    }
}
/// Safe to write twice.
pub(crate) fn simple(e: &Expr) -> bool {
    match &e.kind {
        K::Ident(_) => true,
        K::Field(o, _, false) => simple(o),
        _ => false,
    }
}

/// openfl's blend modes by number.
pub(crate) const BLENDS: [&str; 15] = ["add", "alpha", "darken", "difference", "erase", "hardlight", "invert", "layer", "lighten", "multiply", "normal", "overlay", "screen", "shader", "subtract"];

/// Small functions the converted code may call: (name, what it needs, source).
const HELPERS: &[(&str, &[&str], &str)] = &[
    ("character_at", &[], "// Another character, standing at a point of the stage as the slots' own do.\nfn character_at(id, at) {\n    let c = actor.spawn(id, #{ player: at.get(\"player\") == true });\n    if c != none {\n        c.spot_x = at.x;\n        c.spot_y = at.y;\n    }\n    c\n}"),
    ("here", &[], "// A character, or `none` when the song has nobody there.\nfn here(c) {\n    if c.id == none || c.id == \"\" { none } else { c }\n}"),
    ("shared_or_named", &[], "// A value the mod's scripts share, else the object of that name.\nfn shared_or_named(n) {\n    let v = shared.get(n, none);\n    if v == none { find(n) } else { v }\n}"),
    ("mouse_on", &[], "// Is the mouse over a sprite?\nfn mouse_on(b) {\n    b != none && input.mouse_x >= b.x && input.mouse_x < b.x + b.width && input.mouse_y >= b.y && input.mouse_y < b.y + b.height\n}"),
    ("event_text", &[], "// An event's value as text.\nfn event_text(v) {\n    if v == none { \"\" } else { \"\" + v }\n}"),
    ("number_from", &[], "// The number at the start of some text, else `none`.\nfn number_from(v) {\n    if v == none { return none; }\n    (\"\" + v).trim().to_float()\n}"),
    ("whole_from", &[], "// The whole number in some text, else `none`.\nfn whole_from(v) {\n    if v == none { return none; }\n    (\"\" + v).trim().to_int()\n}"),
    ("not_number", &[], "fn not_number(v) {\n    v == none || v.to_float().is_nan()\n}"),
    ("bound", &[], "// `v` kept between two limits (`none`: no limit).\nfn bound(v, low, high) {\n    let mut v = v;\n    if low != none && v < low { v = low; }\n    if high != none && v > high { v = high; }\n    v\n}"),
    ("lerp", &[], "fn lerp(a, b, t) {\n    a + (b - a) * t\n}"),
    ("whole_except", &[], "// A random whole number, never one of `skip`.\nfn whole_except(a, b, skip) {\n    let mut n = random(a, b);\n    let mut tries = 0;\n    while skip.contains(n) && tries < 100 {\n        n = random(a, b);\n        tries += 1;\n    }\n    n\n}"),
    ("take_out", &[], "// Remove a value from a list, if it's there.\nfn take_out(l, v) {\n    let i = l.index_of(v);\n    if i != none { l.remove(i); }\n    i != none\n}"),
    ("place_of", &[], "// Where something is in a list or text; -1 when it isn't.\nfn place_of(l, v) {\n    let i = if type_of(l) == \"string\" { l.find(v) } else { l.index_of(v) };\n    if i == none { -1 } else { i }\n}"),
    ("part_of", &[], "// `n` letters of some text from `at` (all of the rest without `n`).\nfn part_of(s, at, n) {\n    let len = s.len();\n    let a = if at < 0 { max(len + at, 0) } else { min(at, len) };\n    s.slice(a, if n == none { len } else { min(a + n, len) })\n}"),
    ("all_lanes", &["lanes_of"], "// Every lane: the opponent's, then the player's.\nfn all_lanes() {\n    let mut l = lanes_of(strum.opponent);\n    l.extend(lanes_of(strum.player));\n    l\n}"),
    ("lanes_camera", &["all_lanes"], "// Show both strumlines' arrows on a camera.\nfn lanes_camera(c) {\n    for l in all_lanes() { l.camera = c; }\n}"),
    ("lanes_of", &[], "fn lanes_of(line) {\n    let mut l = [];\n    for i in 0..line.keys { l.push(line.lane(i)); }\n    l\n}"),
    ("follow_of", &[], "// Whose focus point a name means.\nfn follow_of(who) {\n    let n = (\"\" + who).to_lower().trim();\n    if n == \"bf\" || n == \"boyfriend\" || n == \"0\" { return player; }\n    if n == \"gf\" || n == \"girlfriend\" || n == \"2\" { return spectator; }\n    opponent\n}"),
    ("move_camera", &[], "// Slide the camera to a point, unless a script holds it.\nfn move_camera(x, y, time, ease_by) {\n    if !cam.locked {\n        cam.focus([x, y], #{ time: time, ease: ease_by, hold: true });\n    }\n}"),
    ("ease_named", &[], "// An ease by its Flixel name, in any case.\nfn ease_named(n) {\n    let s = (\"\" + n).to_lower().trim();\n    for part in [[\"inout\", \"InOut\"], [\"in\", \"In\"], [\"out\", \"Out\"]] {\n        if s.ends_with(part[0]) && s.len() > part[0].len() {\n            return s.slice(0, s.len() - part[0].len()) + part[1];\n        }\n    }\n    \"linear\"\n}"),
    ("script_name", &[], "// A script's name for `scripts.load`, from its path in the Psych mod.\nfn script_name(path) {\n    let mut p = \"\" + path;\n    if p.starts_with(\"scripts/\") { p = p.slice(8, p.len()); }\n    if p.ends_with(\".lua\") { p = p.slice(0, p.len() - 4); }\n    p\n}"),
    ("difficulty_name", &[], "// The difficulty's name with a capital, as Psych writes it.\nfn difficulty_name() {\n    let d = \"\" + song.difficulty;\n    if d.len() == 0 { return \"Normal\"; }\n    d.slice(0, 1).to_upper() + d.slice(1, d.len())\n}"),
    ("chart_name", &[], "// A chart's file name in Psych: the song, and the difficulty when it isn't Normal.\nfn chart_name(name) {\n    let d = (\"\" + song.difficulty).to_lower();\n    if d == \"normal\" { name } else { name + \"-\" + d }\n}"),
    ("chart_of", &[], "// Another chart of this song, laid out as Psych's: rows of time (ms), column, length (ms), kind.\nfn chart_of(name, difficulty) {\n    let rows = [];\n    let notes = song.notes_of(difficulty);\n    if notes != none {\n        for n in notes { rows.push([n.time * 1000.0, n.column, n.length * 1000.0, if n.kind == none { \"\" } else { n.kind }]); }\n    }\n    #{ song: name, notes: [#{ mustHitSection: true, sectionNotes: rows }] }\n}"),
    ("difficulty_in", &[], "// The difficulty in a Psych chart's file name.\nfn difficulty_in(file, name) {\n    let rest = if file.starts_with(name) { file.slice(name.len(), file.len()) } else { \"\" };\n    if rest.starts_with(\"-\") { rest.slice(1, rest.len()).to_lower() } else { \"normal\" }\n}"),
    ("value_at", &[], "// A value by the parts of its name, all but the last.\nfn value_at(parts) {\n    let mut o = find(parts[0]);\n    for i in 1..(parts.len() - 1) {\n        if o == none { return none; }\n        o = get(o, parts[i]);\n    }\n    o\n}"),
];

/// Psych helpers mods copy around that reorder the engine's own lists, and
/// what does the same here: (name, what gives it away, parameters, body).
const KNOWN: &[(&str, &str, &str, &str)] = &[
    ("insertCameraToOther", "FlxG.cameras", "mut c, mut target, mut after", "    if c == none || target == none { return; }\n    cam.move(c, if after { #{ above: target } } else { #{ below: target } });\n"),
    ("insertCameraFunc", "FlxG.cameras", "", ""),
    ("insertToObject", "FlxG.state", "mut obj, mut target, mut after", "    if obj == none || target == none { return; }\n    stage.add(obj);\n    if after { obj.above(target); } else { obj.below(target); }\n"),
];

pub(crate) fn helper(n: &str) -> Option<&'static (&'static str, &'static [&'static str], &'static str)> {
    HELPERS.iter().find(|h| h.0 == n)
}

/// A script's own name, kept clear of the API's and the helpers'.
fn own(n: &str) -> String {
    let m = mangle(n);
    if m == n && (helper(n).is_some() || n == "frame_time") {
        format!("{n}_")
    } else {
        m
    }
}

type Loc = HashMap<String, T>;

struct Hx<'a> {
    shared: &'a Shared,
    types: HashMap<String, T>,
    globals: BTreeMap<String, T>,
    funcs: BTreeMap<String, usize>,
    scopes: Vec<Loc>,
    helpers: BTreeSet<&'static str>,
    unsupported: BTreeSet<String>,
    /// Objects added now go in before the HUD exists.
    before_hud: bool,
    uses_dt: bool,
    /// The arrow it made last goes with the lanes' own keys (its lane was counted, not one number).
    lane_like: bool,
    /// It puts coming notes in the song itself (`game.notes.insert`).
    brings_notes: bool,
    /// Values from the Lua script around this Haxe (`__l0__`, ...), as code.
    holes: &'a [String],
    /// Haxe inside a Lua script, not a file of its own.
    inline: bool,
    lua: Emitter,
}

/// The Lua value a name in Haxe stands for.
fn hole(n: &str) -> Option<usize> {
    n.strip_prefix("__l")?.strip_suffix("__")?.parse().ok()
}

/// Haxe a Lua script runs, as Mixtape.
pub(crate) enum Inline {
    /// One value.
    Value(String),
    /// Statements. `returns`: some of them leave early or give a value back.
    Lines { code: String, returns: bool },
}

/// Haxe inside a Lua script (`runHaxeCode`): `src` has `__l0__`, `__l1__`...
/// where the script put its own values, which are `holes` in Mixtape. Gives
/// back the helpers it needs too. Anything with no equivalent leaves the
/// whole of it out: an error saying what.
pub(crate) fn inline(src: &str, holes: &[String], file: &str, shared: &Shared, before_hud: bool) -> Result<(Inline, BTreeSet<&'static str>), String> {
    let tree = hx2tape::parser::parse_expr(&format!("{{\n{src}\n}}"), &hx2tape::defines()).map_err(|e| format!("line {}: {}", e.line.saturating_sub(1), e.msg))?;
    // (The parser puts what it read in a block; the braces above are another.)
    let mut items = vec![tree];
    while let [Expr { kind: K::Block(_), .. }] = items.as_slice() {
        let Some(Expr { kind: K::Block(v), .. }) = items.pop() else { break };
        items = v;
    }
    items.retain(|i| !matches!(&i.kind, K::Object(f) if f.is_empty()));
    let items = videos(items);
    let mut h = Hx { shared, types: declared_types(src), globals: BTreeMap::new(), funcs: BTreeMap::new(), scopes: vec![Loc::new()], helpers: BTreeSet::new(), unsupported: BTreeSet::new(), before_hud, uses_dt: false, lane_like: false,
        brings_notes: false, holes, inline: true, lua: Emitter::new(file) };
    let one = if let [Expr { kind: K::Return(Some(v)), .. }] = items.as_slice() { Some(h.e(v)) } else { None };
    let done: Vec<Expr> = if one.is_some() { vec![] } else { items.iter().map(|s| h.stmt(s)).filter(|s| !is_null(s)).collect() };
    if !h.unsupported.is_empty() {
        return Err(h.unsupported.iter().cloned().collect::<Vec<_>>().join(", "));
    }
    let out = match one {
        Some(v) => Inline::Value(print(&v)),
        None => Inline::Lines { code: Printer::default().statements(&done)?, returns: items.iter().any(returns) },
    };
    Ok((out, h.helpers))
}

/// `e` with whatever `f` answers for put in its place.
fn swapped(e: &Expr, f: &mut impl FnMut(&Expr) -> Option<Expr>) -> Expr {
    if let Some(x) = f(e) {
        return x;
    }
    let kind = match &e.kind {
        K::Block(v) => K::Block(v.iter().map(|x| swapped(x, f)).collect()),
        K::Call(g, a) => K::Call(Box::new(swapped(g, f)), a.iter().map(|x| swapped(x, f)).collect()),
        K::Var(v) => K::Var(v.iter().map(|(n, x)| (n.clone(), x.as_ref().map(|x| swapped(x, f)))).collect()),
        K::Assign(o, t, v) => K::Assign(*o, Box::new(swapped(t, f)), Box::new(swapped(v, f))),
        K::Field(o, n, q) => K::Field(Box::new(swapped(o, f)), n.clone(), *q),
        K::If(c, a, b) => K::If(Box::new(swapped(c, f)), Box::new(swapped(a, f)), b.as_ref().map(|b| Box::new(swapped(b, f)))),
        k => k.clone(),
    };
    Expr { kind, line: e.line }
}

/// hxCodec's player (`new MP4Handler()`), set up over several lines: made the
/// one call it comes to. Its frames shown on a sprite once it's ready are a
/// video sprite; otherwise it plays over the whole screen.
fn videos(items: Vec<Expr>) -> Vec<Expr> {
    let is = |e: &Expr, n: &str| matches!(&e.kind, K::Ident(x) if **x == *n);
    let made = items.iter().find_map(|i| match &i.kind {
        K::Var(v) => v.iter().find_map(|(n, x)| matches!(&x.as_ref()?.kind, K::New(c, _) if matches!(c.rsplit('.').next(), Some("MP4Handler" | "VideoHandler" | "FlxVideo"))).then(|| n.clone())),
        _ => None,
    });
    let Some(name) = made else { return items };
    let whole = items.clone();
    let (mut path, mut volume, mut done, mut ready, mut out) = (None, None, None, vec![], vec![]);
    let body = |f: &Expr| match &f.kind {
        K::Function(d) => match &d.body.kind {
            K::Block(v) => v.clone(),
            _ => vec![d.body.clone()],
        },
        _ => vec![],
    };
    for i in items {
        match &i.kind {
            K::Var(v) if v.len() == 1 && v[0].0 == name => {}
            K::Call(f, a) if matches!(&f.kind, K::Field(o, m, _) if is(o, &name) && matches!(&**m, "playVideo" | "play" | "playMP4")) => path = a.first().cloned(),
            K::Assign(None, t, v) if matches!(&t.kind, K::Field(o, ..) if is(o, &name)) => {
                let K::Field(_, f, _) = &t.kind else { continue };
                match &**f {
                    "finishCallback" => done = Some((**v).clone()),
                    "readyCallback" => ready = body(v),
                    "volume" => volume = Some((**v).clone()),
                    // How the player's own picture looks; the sprite has its own.
                    _ => {}
                }
            }
            _ => out.push(i),
        }
    }
    // Nothing to play: left as it was, so it's reported.
    let Some(path) = path else { return whole };
    // Its volume may be set once it's ready.
    ready.retain(|i| match &i.kind {
        K::Assign(None, t, v) if matches!(&t.kind, K::Field(o, f, _) if is(o, &name) && &**f == "volume") => {
            volume = Some((**v).clone());
            false
        }
        _ => true,
    });
    let mut at = None;
    let ready: Vec<Expr> = ready
        .iter()
        .map(|i| {
            swapped(i, &mut |e| {
                let K::Call(f, a) = &e.kind else { return None };
                let K::Field(o, m, _) = &f.kind else { return None };
                let K::New(c, xy) = &o.kind else { return None };
                let shows = &**c == "FlxSprite" && &**m == "loadGraphic" && matches!(&a.first()?.kind, K::Field(v, b, _) if is(v, &name) && &**b == "bitmapData");
                shows.then(|| {
                    at = Some(xy.clone());
                    ex(K::Ident(name.clone()))
                })
            })
        })
        .collect();
    let some = |e: Option<Expr>| e.unwrap_or_else(nil);
    let call_of = |f: &str, a: Vec<Expr>| ex(K::Call(Box::new(ex(K::Ident(f.into()))), a));
    match at {
        Some(xy) => {
            // (What shares the player by a name shares the sprite.)
            let first = out.iter().position(|i| matches!(&i.kind, K::Call(_, a) if a.iter().any(|x| is(x, &name)))).unwrap_or(out.len());
            out.insert(first, ex(K::Var(vec![(name, Some(call_of("videoSprite", vec![path, some(xy.first().cloned()), some(xy.get(1).cloned()), some(volume), some(done)])))])));
        }
        None => out.push(call_of("videoCutscene", vec![path, some(done)])),
    }
    out.extend(ready);
    out
}

/// Whether running this can `return` (its functions' own don't count).
fn returns(e: &Expr) -> bool {
    match &e.kind {
        K::Return(_) => true,
        K::Block(v) => v.iter().any(returns),
        K::If(_, a, b) => returns(a) || b.as_ref().is_some_and(|b| returns(b)),
        K::While(_, b, _) | K::For(_, _, _, b) | K::Try(b, _) => returns(b),
        K::Switch(_, c, d) => c.iter().any(|c| returns(&c.body)) || d.as_ref().is_some_and(|d| returns(d)),
        _ => false,
    }
}

type V = (Expr, T);

impl Hx<'_> {
    fn help(&mut self, n: &'static str) -> &'static str {
        if self.helpers.insert(n) {
            for d in helper(n).map_or(&[][..], |h| h.1) {
                self.help(d);
            }
        }
        n
    }
    fn hcall(&mut self, n: &'static str, a: Vec<Expr>) -> Expr {
        fun(self.help(n), a)
    }
    fn bad(&mut self, what: &str) -> V {
        self.unsupported.insert(what.trim_matches('.').to_owned());
        (nil(), T::Any)
    }

    fn local(&self, n: &str) -> Option<T> {
        self.scopes.iter().rev().find_map(|s| s.get(n)).or_else(|| self.globals.get(n)).copied()
    }
    fn mine(&self, n: &str) -> bool {
        self.local(n).is_some() || self.funcs.contains_key(n)
    }
    fn hint(&self, n: &str) -> T {
        if let Some(t) = self.types.get(n).or_else(|| self.shared.types.get(n)) {
            return *t;
        }
        match n {
            "note" | "daNote" => T::Note,
            "char" | "character" => T::Actor,
            "cutscene" => T::Scene,
            "spr" | "sprite" => T::Sprite,
            _ => T::Any,
        }
    }
    fn declare(&mut self, n: &str, t: T) {
        let t = if t == T::Any { self.hint(n) } else { t };
        if let Some(s) = self.scopes.last_mut() {
            s.insert(n.to_owned(), t);
        }
    }

    // ------------------------------------------------------------- names

    /// The dotted name an expression spells, when it isn't the script's own.
    fn path(&self, e: &Expr) -> Option<String> {
        Some(match &e.kind {
            K::Ident(n) if !n.starts_with('\u{1}') && !self.mine(n) && hole(n).is_none() => n.to_string(),
            // `game.<a name from the Lua>`: found while it runs.
            K::Field(_, f, _) if hole(f).is_some() => return None,
            K::This => "this".into(),
            K::Field(o, f, _) => format!("{}.{f}", self.path(o)?),
            K::Index(o, i) => format!("{}[{}]", self.path(o)?, lit_int(i)?),
            _ => return None,
        })
    }

    /// Without what only says "the song being played".
    fn short(p: &str) -> &str {
        let mut p = p;
        for s in ["this.", "PlayState.instance.", "game.", "FlxG.state."] {
            p = p.strip_prefix(s).unwrap_or(p);
        }
        p
    }

    fn known(&mut self, full: &str) -> Option<V> {
        let p = Self::short(full);
        let own = match p {
            "game" | "PlayState.instance" => Some(("true", T::Any)),
            "songName" => Some(("song.id", T::Str)),
            "notes" | "notes.members" => Some(("strum.notes()", T::Notes)),
            "unspawnNotes" => Some(("strum.coming()", T::Notes)),
            // (A Lua script's Haxe means all the vocals: Psych had one track for long.)
            "vocals" if self.inline => Some(("song.voices", T::Voices)),
            "vocals" => Some(("song.player_track", T::Voice)),
            "startingSong" => Some(("(song.time < 0.0)", T::Any)),
            "CustomSubstate.instance.camera" => Some(("screen.camera", T::Cam)),
            "opponentVocals" => Some(("song.opponent_track", T::Voice)),
            "FlxG.camera" | "camGame" => Some(("cam.world", T::Cam)),
            "FlxG.sound.music" => Some(("sound.music_track", T::Sound)),
            "FlxAngle.TO_RAD" => Some(("0.017453292519943295", T::Any)),
            "FlxAngle.TO_DEG" => Some(("57.29577951308232", T::Any)),
            "Math.PI" => Some(("3.141592653589793", T::Any)),
            // (How long before its time a note comes in, in ms.)
            "spawnTime" => Some(("2000.0", T::Any)),
            "PlayState.chartingMode" => Some(("false", T::Any)),
            "PlayState.SONG.notes[0].mustHitSection" => Some(("(cam.turn == \"player\")", T::Any)),
            "PlayState.SONG.player1" => Some(("player.id", T::Str)),
            "PlayState.SONG.player2" => Some(("opponent.id", T::Str)),
            "PlayState.SONG.gfVersion" => Some(("spectator.id", T::Str)),
            "Song.loadedSongName" => Some(("song.id", T::Str)),
            "Paths.currentLevel" => Some(("\"\"", T::Str)),
            "Mods.currentModDirectory" => Some(("mod.id", T::Str)),
            "Difficulty.defaultDifficulty" => Some(("\"Normal\"", T::Str)),
            "Function_Stop" | "Function_StopHScript" | "Function_StopAll" => Some(("\"stop\"", T::Str)),
            "Function_Continue" | "Function_StopLua" => Some(("none", T::Any)),
            "NeneState.STATE_DEFAULT" => Some(("0", T::Any)),
            "NeneState.STATE_PRE_RAISE" => Some(("1", T::Any)),
            "NeneState.STATE_RAISE" => Some(("2", T::Any)),
            "NeneState.STATE_READY" => Some(("3", T::Any)),
            "NeneState.STATE_LOWER" => Some(("4", T::Any)),
            "ClientPrefs.data.guitarHeroSustains" | "ClientPrefs.data.opponentStrums" => Some(("true", T::Any)),
            "camFollow" => Some(("[cam.follow_x, cam.follow_y]", T::Point)),
            "strumLineNotes" | "strumLineNotes.members" => {
                let h = self.help("all_lanes");
                return Some((fun(h, vec![]), T::List));
            }
            "playerStrums" | "playerStrums.members" | "opponentStrums" | "opponentStrums.members" => {
                let l = raw(if p.starts_with("player") { "strum.player" } else { "strum.opponent" });
                return Some((self.hcall("lanes_of", vec![l]), T::List));
            }
            "FlxG.elapsed" => {
                self.uses_dt = true;
                Some(("frame_time", T::Any))
            }
            _ => None,
        };
        if let Some((c, t)) = own {
            return Some((raw(c), t));
        }
        if let Some(c) = p.strip_prefix("FlxColor.") {
            return Some((if c == "TRANSPARENT" { ex(K::Const(Const::Int(0))) } else { text(&c.to_lowercase()) }, T::Str));
        }
        if let Some(c) = p.strip_prefix("FlxEase.") {
            return Some((raw(&ease_lit(c)?), T::Any));
        }
        for (pre, f) in [("FlxG.keys.justPressed.", "key_just"), ("FlxG.keys.pressed.", "key"), ("FlxG.keys.justReleased.", "key_released")] {
            if let Some(k) = p.strip_prefix(pre) {
                return Some((fun(&format!("input.{f}"), vec![text(k)]), T::Any));
            }
        }
        if !matches!(p, "hud" | "other") {
            if let Some((code, kind)) = root(p) {
                let t = match kind {
                    Kind::Actor => T::Actor,
                    Kind::Spot => T::Spot,
                    Kind::Cam => T::Cam,
                    Kind::Hud => T::Hud,
                    _ => T::Sprite,
                };
                return Some((raw(code), t));
            }
        }
        if let Some(code) = game_value(p) {
            return Some((raw(code), T::Any));
        }
        if let Some((class, prop)) = p.split_once('.').filter(|(c, _)| c.starts_with(|c: char| c.is_ascii_uppercase())) {
            self.lua.unsupported.clear();
            let code = self.lua.class_prop(false, &[crate::Expr::Str(class.into()), crate::Expr::Str(prop.into())]);
            return (self.lua.unsupported.is_empty() && code != "none").then(|| (raw(&code), T::Any));
        }
        if !p.contains('.') {
            return self.lua.psych_var(p).map(|c| (raw(&c), T::Any));
        }
        None
    }

    /// A field (or the start of a longer path) of a value: its name here, and what it is.
    fn member(&mut self, t: T, segs: &[&str]) -> (String, T, usize) {
        let joined = |n: usize| segs[..n].join(".");
        let kind = match t {
            T::Actor => Kind::Actor,
            T::Spot => Kind::Spot,
            T::Cam => Kind::Cam,
            T::Hud => Kind::Hud,
            _ => Kind::Sprite,
        };
        for n in (1..=segs.len()).rev() {
            let p = joined(n);
            let mine = match (t, p.as_str()) {
                (_, "healthIcon") => Some(("icon", T::Str)),
                (T::Letters, "startPosition.x") => Some(("x", T::Any)),
                (T::Letters, "startPosition.y") => Some(("y", T::Any)),
                (T::Letters, "targetY") => Some(("place", T::Any)),
                (T::Letters, "scaleX") => Some(("scale_x", T::Any)),
                (T::Letters, "scaleY") => Some(("scale_y", T::Any)),
                (T::Letters, "letters") => Some(("letters", T::Sprites)),
                (T::Letters, "text") => Some(("text", T::Str)),
                (T::Checkbox, "daValue") => Some(("checked", T::Any)),
                (T::Checkbox, "sprTracker") => Some(("follow", T::Any)),
                (T::Checkbox, "offsetX") => Some(("follow_x", T::Any)),
                (T::Checkbox, "offsetY") => Some(("follow_y", T::Any)),
                (_, "animation.name") => Some(("anim", T::Str)),
                (T::Cam, "minScrollX") => Some(("min_x", T::Any)),
                (T::Cam, "minScrollY") => Some(("min_y", T::Any)),
                (T::Cam, "maxScrollX") => Some(("max_x", T::Any)),
                (T::Cam, "maxScrollY") => Some(("max_y", T::Any)),
                (T::Cam, "deadzone") => Some(("still_box", T::Any)),
                (T::Cam, "flashSprite.filters") => Some(("shaders", T::Shaders)),
                (_, "animation.finishCallback" | "animation.onFinish") => Some(("on_anim_done", T::Any)),
                (_, "animation.callback") => Some(("on_anim_frame", T::Any)),
                (_, "animation.curAnim.curFrame" | "anim.curFrame") => Some(("frame", T::Any)),
                (_, "cameras" | "camera") => Some(("camera", T::Cam)),
                (_, "frame.uv.x") => Some(("frame_info.uv.x", T::Any)),
                (_, "frame.uv.y") => Some(("frame_info.uv.y", T::Any)),
                (_, "frame.uv.width") => Some(("frame_info.uv.width", T::Any)),
                (_, "frame.uv.height") => Some(("frame_info.uv.height", T::Any)),
                (T::Actor | T::Sprite, "frame") => Some(("frame_info", T::Map)),
                (_, "zIndex") => Some(("depth", T::Any)),
                (T::Actor, "danced") => Some(("danced", T::Any)),
                (_, "angularVelocity") => Some(("spin", T::Any)),
                (_, "shader") => Some(("shader", T::Shader)),
                (T::Focus, "x") => Some(("focus_x", T::Any)),
                (T::Focus, "y") => Some(("focus_y", T::Any)),
                (T::StageFile, "defaultZoom") => Some(("zoom", T::Any)),
                (_, "endTime") => Some(("length", T::Any)),
                (_, "onStart") => Some(("on_start", T::Any)),
                (_, "finishCallback") => Some(("on_end", T::Any)),
                (_, "skipCallback") => Some(("on_skip", T::Any)),
                (T::Text, "borderColor") => Some(("outline_color", T::Any)),
                (T::Text, "borderSize") => Some(("outline", T::Any)),
                (T::Text, "alignment") => Some(("align", T::Any)),
                (T::Text, "fieldWidth") => Some(("width", T::Any)),
                _ => None,
            };
            if let Some((f, t)) = mine {
                return (f.into(), t, n);
            }
            if t == T::Note {
                let f = match p.as_str() {
                    "prevNote" => return ("prev".into(), T::Note, n),
                    "prevNote.isSustainNote" => return ("prev.is_trail".into(), T::Any, n),
                    "animSuffix" => Some("anim_suffix"),
                    "blockHit" => Some("blocked"),
                    "ignoreNote" => Some("ignore"),
                    "gfNote" => Some("spectator"),
                    "noAnimation" => Some("no_anim"),
                    _ => Emitter::group_field(&crate::Expr::Str("notes".into()), &p),
                };
                if let Some(f) = f {
                    return (f.into(), if f == "kind" { T::Str } else { T::Any }, n);
                }
            }
            if !matches!(t, T::Map | T::Note | T::Scene | T::Shader | T::Sound | T::Voice | T::Voices) {
                if let Some(f) = field(kind, &p) {
                    return (f.into(), T::Any, n);
                }
            }
        }
        // Its own name, when that's the same in both.
        let f = segs[0];
        if f.contains(|c: char| c.is_ascii_uppercase()) && !matches!(t, T::Map | T::Any | T::List) {
            self.unsupported.insert(format!("`{}` on a {t:?}", segs.join(".")).to_lowercase());
        }
        (f.to_owned(), T::Any, 1)
    }

    fn fields(&mut self, e: &Expr) -> V {
        // Down to a value with a meaning of its own, keeping the fields after it.
        let mut segs: Vec<(Rc<str>, bool)> = vec![];
        let mut cur = e;
        let base = loop {
            if let Some(p) = self.path(cur) {
                if let Some(v) = self.known(&p) {
                    break v;
                }
            }
            match &cur.kind {
                // `game.<a name from the Lua>`.
                K::Field(o, f, _) if hole(f).is_some() && self.path(o).is_some_and(|p| matches!(p.as_str(), "game" | "PlayState.instance")) => {
                    let name = self.e(&ex(K::Ident(f.clone())));
                    break (fun("find", vec![name]), T::Actor);
                }
                K::Field(o, f, safe) => {
                    segs.push((f.clone(), *safe));
                    cur = o;
                }
                K::Ident(n) if !self.mine(n) && !n.starts_with('\u{1}') && hole(n).is_none() => {
                    let p = self.path(e).unwrap_or_default();
                    return self.bad(Self::short(&p));
                }
                _ => break self.expr(cur),
            }
        };
        segs.reverse();
        let (mut o, mut t) = base;
        let mut i = 0;
        while i < segs.len() {
            let names: Vec<&str> = segs[i..].iter().map(|s| &*s.0).collect();
            let safe = segs[i].1;
            if names[0] == "length" {
                // Flixel's sounds count milliseconds.
                o = match t {
                    T::Sound | T::Voice | T::Voices => bin(BinOp::Mul, dot(o, "length"), ex(K::Const(Const::Float(1000.0)))),
                    _ => method(o, "len", vec![]),
                };
                (t, i) = (T::Any, i + 1);
                continue;
            }
            if names[0] == "members" {
                i += 1;
                continue;
            }
            // (Notes come in by themselves.)
            if t == T::Note && names[0] == "spawned" {
                (o, t, i) = (flag(true), T::Any, i + 1);
                continue;
            }
            // A button is pressed with the mouse over it.
            if self.inline && matches!(t, T::Button | T::Any) && matches!(names[0], "justPressed" | "pressed" | "justReleased") {
                let on = self.hcall("mouse_on", vec![o]);
                let how = match names[0] {
                    "pressed" => "mouse",
                    "justPressed" => "mouse_just",
                    _ => "mouse_released",
                };
                o = bin(BinOp::And, on, fun(&format!("input.{how}"), vec![text("left")]));
                (t, i) = (T::Any, i + 1);
                continue;
            }
            if t == T::Point && matches!(names[0], "x" | "y") {
                o = ex(K::Index(Box::new(o), Box::new(ex(K::Const(Const::Int((names[0] == "y") as i64))))));
                (t, i) = (T::Any, i + 1);
                continue;
            }
            if t == T::StageFile && names[0] == "hide_girlfriend" {
                self.help("here");
                (o, t, i) = (raw("(here(spectator) == none)"), T::Any, i + 1);
                continue;
            }
            let was = t;
            let (f, nt, n) = self.member(t, &names);
            for (k, part) in f.split('.').enumerate() {
                o = ex(K::Field(Box::new(o), part.into(), safe && k == 0));
            }
            // Flixel's sounds count milliseconds.
            if matches!(was, T::Sound | T::Voice | T::Voices) && f == "time" {
                o = bin(BinOp::Mul, o, ex(K::Const(Const::Float(1000.0))));
            }
            (t, i) = (nt, i + n);
        }
        (o, t)
    }

    // ------------------------------------------------------------ values

    fn e(&mut self, e: &Expr) -> Expr {
        self.expr(e).0
    }
    fn all(&mut self, a: &[Expr]) -> Vec<Expr> {
        a.iter().map(|x| self.e(x)).collect()
    }

    fn expr(&mut self, x: &Expr) -> V {
        let line = x.line;
        let (mut e, t) = self.expr_inner(x);
        if e.line == 0 {
            e.line = line;
        }
        (e, t)
    }

    fn expr_inner(&mut self, x: &Expr) -> V {
        let bx = |s: &mut Self, e: &Expr| Box::new(s.e(e));
        match &x.kind {
            K::Const(Const::Str(_)) | K::Interp(_) => match &x.kind {
                K::Interp(parts) => (
                    ex(K::Interp(
                        parts
                            .iter()
                            .map(|p| match p {
                                InterpPart::Lit(s) => InterpPart::Lit(s.clone()),
                                InterpPart::Expr(e) => InterpPart::Expr(self.e(e)),
                            })
                            .collect(),
                    )),
                    T::Str,
                ),
                _ => (x.clone(), T::Str),
            },
            K::Const(_) => (x.clone(), T::Any),
            K::Ident(n) if n.starts_with('\u{1}') => (x.clone(), T::Any),
            K::Ident(n) if hole(n).is_some() => (raw(hole(n).and_then(|i| self.holes.get(i)).map_or("none", |s| s)), T::Any),
            K::Ident(n) if self.mine(n) => (ex(K::Ident(own(n).into())), self.local(n).unwrap_or(T::Any)),
            K::Ident(_) | K::This | K::Super | K::Field(..) => self.fields(x),
            K::Index(o, i) => {
                // The last camera: the one drawn over the others.
                if self.path(o).as_deref() == Some("FlxG.cameras.list") {
                    return match &i.kind {
                        K::Bin(BinOp::Sub, n, one) if lit_int(one) == Some(1) && self.path(n).as_deref() == Some("FlxG.cameras.list.length") => (raw("cam.front"), T::Cam),
                        _ => self.bad("a camera by its place in the list"),
                    };
                }
                if let K::Field(a, f, _) = &o.kind {
                    if &**f == "cameraPosition" {
                        let (a, _) = self.expr(a);
                        return (dot(a, if lit_int(i) == Some(0) { "focus_x" } else { "focus_y" }), T::Any);
                    }
                }
                if let Some(v) = self.path(x).and_then(|p| self.known(&p)) {
                    return v;
                }
                let coming = self.path(o).is_some_and(|p| Self::short(&p).starts_with("unspawnNotes"));
                let (o, t) = self.expr(o);
                let i = self.e(i);
                if self.inline && t == T::Notes && coming {
                    return (fun("strum.coming", vec![i]), T::Note);
                }
                if self.inline && t == T::Notes {
                    return (self.hcall("note_at", vec![i]), T::Note);
                }
                // Past the end of a list is null in Haxe.
                let v = if t == T::Point { ex(K::Index(Box::new(o), Box::new(i))) } else { method(o, "get", vec![i]) };
                (v, if t == T::Notes { T::Note } else if t == T::Actors { T::Actor } else if t == T::Sprites { T::Sprite } else { T::Any })
            }
            K::Call(f, a) => self.call(f, a),
            K::New(c, a) => self.make(c, a),
            K::Bin(op @ (BinOp::Eq | BinOp::Ne), a, b) => {
                // Whether the song has a girlfriend.
                let (l, r) = (self.expr(a), self.expr(b));
                let side = |s: &mut Self, v: V, other: &Expr| if matches!(v.1, T::Actor | T::Spot) && is_null(other) && matches!(&v.0.kind, K::Ident(n) if n.ends_with("\u{1}spectator")) { s.hcall("here", vec![v.0]) } else { v.0 };
                let (ln, rn) = (l.0.clone(), r.0.clone());
                let (l, r) = (side(self, l, &rn), side(self, r, &ln));
                (bin(*op, l, r), T::Any)
            }
            K::Bin(op, a, b) => {
                let ((a, ta), (b, tb)) = (self.expr(a), self.expr(b));
                let t = if *op == BinOp::Add && (ta == T::Str || tb == T::Str) { T::Str } else if *op == BinOp::NullCoal { ta } else { T::Any };
                (bin(*op, a, b), t)
            }
            K::Assign(op, t, v) => self.assign(*op, t, v),
            K::Unop(o, p, v) => (ex(K::Unop(*o, *p, bx(self, v))), T::Any),
            K::Ternary(c, a, b) => {
                let c = bx(self, c);
                let ((a, ta), (b, tb)) = (self.expr(a), self.expr(b));
                (ex(K::Ternary(c, Box::new(a), Box::new(b))), if ta == T::Any { tb } else { ta })
            }
            K::If(c, a, b) => {
                let c = bx(self, c);
                let a = Box::new(self.scoped(a));
                let b = b.as_ref().map(|b| Box::new(self.scoped(b)));
                (ex(K::If(c, a, b)), T::Any)
            }
            K::Block(v) => {
                self.scopes.push(Loc::new());
                let v = v.iter().map(|s| self.stmt(s)).collect();
                self.scopes.pop();
                (ex(K::Block(v)), T::Any)
            }
            K::Var(_) if named_function(x).is_some() => {
                let d = named_function(x).cloned().unwrap_or_else(|| unreachable!());
                self.declare(&d.name, T::Any);
                (ex(K::Function(Rc::new(self.func(&d)))), T::Any)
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
                    self.declare(n, t);
                    out.push((Rc::from(own(n)), v));
                }
                (ex(K::Var(out)), T::Any)
            }
            K::Function(d) => {
                if !d.name.is_empty() {
                    self.declare(&d.name, T::Any);
                }
                (ex(K::Function(Rc::new(self.func(d)))), T::Any)
            }
            K::Return(v) => (ex(K::Return(v.as_ref().map(|v| bx(self, v)))), T::Any),
            K::Break | K::Continue => (x.clone(), T::Any),
            K::Throw(v) => (ex(K::Throw(bx(self, v))), T::Any),
            K::Try(b, _) => (ex(K::Try(Box::new(self.scoped(b)), vec![])), T::Any),
            K::While(c, b, d) => {
                let c = bx(self, c);
                (ex(K::While(c, Box::new(self.scoped(b)), *d)), T::Any)
            }
            // `for (script in game.luaArray)`: what it does to every script is done once here.
            K::For(None, v, it, b) if self.path(it).is_some_and(|p| Self::short(&p) == "luaArray") => self.each_script(v, b),
            K::For(k, v, it, b) => {
                let (it, t) = self.expr(it);
                let vt = match t {
                    T::Actors => T::Actor,
                    T::Notes => T::Note,
                    T::Sprites => T::Sprite,
                    _ => self.hint(v),
                };
                let mut s = Loc::new();
                if let Some(k) = k {
                    s.insert(k.to_string(), T::Any);
                }
                s.insert(v.to_string(), vt);
                self.scopes.push(s);
                let b = self.scoped(b);
                self.scopes.pop();
                (ex(K::For(k.as_ref().map(|k| own(k).into()), own(v).into(), Box::new(it), Box::new(b))), T::Any)
            }
            K::Range(a, b) => {
                // Haxe drops an end's decimals (`0...width / 16`).
                let end = |s: &mut Self, e: &Expr| {
                    let v = s.e(e);
                    Box::new(if has_div(e) || matches!(e.kind, K::Ident(_)) { method(v, "to_int", vec![]) } else { v })
                };
                let (a, b) = (end(self, a), end(self, b));
                (ex(K::Range(a, b)), T::Any)
            }
            K::Switch(s, cases, d) => {
                let s = bx(self, s);
                let cases = cases
                    .iter()
                    .map(|c| Case {
                        values: c.values.iter().map(|v| if matches!(&v.kind, K::Ident(n) if &**n == "_") { v.clone() } else { self.e(v) }).collect(),
                        guard: c.guard.as_ref().map(|g| self.e(g)),
                        body: self.scoped(&c.body),
                    })
                    .collect();
                let d = d.as_ref().map(|d| Box::new(self.scoped(d)));
                (ex(K::Switch(s, cases, d)), T::Any)
            }
            K::Array(v) => {
                let vs: Vec<V> = v.iter().map(|x| self.expr(x)).collect();
                let actors = !vs.is_empty() && vs.iter().all(|v| v.1 == T::Actor);
                let items = vs
                    .into_iter()
                    .map(|(e, _)| match &e.kind {
                        K::Ident(n) if actors && n.ends_with("spectator") => self.hcall("here", vec![e]),
                        _ => e,
                    })
                    .collect();
                (list(items), if actors { T::Actors } else { T::List })
            }
            K::Map(v) => {
                let v = v.iter().map(|(a, b)| (self.e(a), self.e(b))).collect();
                (ex(K::Map(v)), T::Map)
            }
            K::Object(v) => (ex(K::Object(v.iter().map(|(k, x)| (k.clone(), self.e(x))).collect())), T::Map),
            K::Comprehension(b) => (ex(K::Comprehension(bx(self, b))), T::List),
            K::Cast(v) => self.expr(v),
            K::Is(v, ty) => (ex(K::Is(bx(self, v), ty.clone())), T::Any),
        }
    }

    /// The body of a loop over the running scripts.
    fn each_script(&mut self, v: &str, body: &Expr) -> V {
        let mut one = body;
        while let K::Block(b) = &one.kind {
            let [x] = b.as_slice() else { break };
            one = x;
        }
        let is_name = |e: &Expr| matches!(&e.kind, K::Field(o, f, _) if &**f == "scriptName" && matches!(&o.kind, K::Ident(n) if **n == *v));
        // `if (script.scriptName == path) ...`: is that one running?
        if let K::If(c, then, None) = &one.kind {
            if let K::Bin(BinOp::Eq, a, b) = &c.kind {
                let path = if is_name(a) { Some(b) } else if is_name(b) { Some(a) } else { None };
                if let Some(path) = path {
                    let on = fun("scripts.running", vec![self.e(path)]);
                    return (ex(K::If(Box::new(on), Box::new(self.scoped(then)), None)), T::Any);
                }
            }
        }
        let K::Block(b) = &body.kind else { return self.bad("game.luaArray") };
        let gives = |e: &Expr| matches!(&e.kind, K::Call(f, _) if matches!(&f.kind, K::Field(_, f, _) if &**f == "add_callback"));
        if !b.iter().all(gives) {
            return self.bad("game.luaArray");
        }
        let v = b.iter().map(|s| self.stmt(s)).collect();
        (block(v), T::Any)
    }

    /// A line of the script. Loading a file ahead of time does nothing here.
    fn stmt(&mut self, e: &Expr) -> Expr {
        if let K::Call(f, _) = &e.kind {
            if self.path(f).is_some_and(|p| matches!(p.as_str(), "Paths.image" | "Paths.sound" | "Paths.music" | "Paths.getSparrowAtlas" | "precacheImage" | "precacheSound")) {
                return nil();
            }
        }
        self.e(e)
    }

    /// A body with names of its own.
    fn scoped(&mut self, e: &Expr) -> Expr {
        self.scopes.push(Loc::new());
        let r = self.e(e);
        self.scopes.pop();
        r
    }

    fn func(&mut self, d: &FuncDef) -> FuncDef {
        let mut s = Loc::new();
        for a in &d.args {
            s.insert(a.name.to_string(), self.hint(&a.name));
        }
        let args = d.args.iter().map(|a| Arg { name: own(&a.name).into(), opt: a.opt, default: a.default.as_ref().filter(|d| !is_null(d)).map(|d| self.e(d)) }).collect();
        self.scopes.push(s);
        // `() -> { ... }` gives back its block: the block is the body.
        let mut b = &d.body;
        while let K::Return(Some(r)) = &b.kind {
            if !matches!(r.kind, K::Return(_) | K::Block(_)) {
                break;
            }
            b = r;
        }
        let body = match &b.kind {
            K::Block(v) => {
                let v = v.iter().map(|s| self.stmt(s)).collect();
                ex(K::Block(v))
            }
            _ => ex(K::Block(vec![self.stmt(b)])),
        };
        self.scopes.pop();
        FuncDef { name: if d.name.is_empty() { "".into() } else { own(&d.name).into() }, args, body }
    }

    // ------------------------------------------------------- assignments

    /// Names with nothing to do here: Psych's own bookkeeping.
    fn skipped(p: &str) -> bool {
        const START: [&str; 8] = ["FlxG.fixedTimestep", "FlxG.game.", "FlxG.animationTimeScale", "FlxG.sound.list.", "FlxG.state.persistentUpdate", "FlxG.camera.followLerp", "Iris.", "Paths.setCurrentLevel"];
        START.iter().any(|s| p.starts_with(s)) || p.ends_with(".pixelPerfectRender")
    }

    fn assign(&mut self, op: Option<BinOp>, target: &Expr, value: &Expr) -> V {
        let p = self.path(target).unwrap_or_default();
        if Self::skipped(&p) {
            return (nil(), T::Any);
        }
        match (Self::short(&p), op) {
            // Psych's bars and the like follow the characters by themselves here.
            ("songSpeedTween", _) if self.inline => return (nil(), T::Any),
            // The script takes the vocals: the game no longer turns them down on a miss.
            ("vocals", None) if self.inline && matches!(&value.kind, K::New(c, _) if &**c == "FlxSound") => return (set(raw("song.miss_mutes"), flag(false)), T::Any),
            ("boyfriend" | "dad" | "gf", None) => {
                if let K::Call(f, a) = &value.kind {
                    if self.path(f).is_some_and(|m| Self::short(&m).ends_with("Map.get")) && a.len() == 1 {
                        let who = root(Self::short(&p)).map_or("player", |r| r.0);
                        return (fun(&format!("{who}.swap_to"), vec![self.e(&a[0])]), T::Any);
                    }
                }
            }
            ("strumLineNotes.camera" | "strumLineNotes.cameras", None) => {
                let v = match &value.kind {
                    K::Array(c) if c.len() == 1 => self.e(&c[0]),
                    _ => self.e(value),
                };
                return (self.hcall("lanes_camera", vec![v]), T::Any);
            }
            // Another chart, to read: not one to play next (`PlayState.SONG = ...`).
            _ if op.is_none() && matches!((&target.kind, &value.kind), (K::Ident(_), K::Call(f, a)) if !a.is_empty() && self.path(f).as_deref() == Some("Song.loadFromJson")) => {
                let K::Call(_, a) = &value.kind else { return (nil(), T::Any) };
                let (file, name) = (self.e(&a[0]), self.e(a.get(1).unwrap_or(&a[0])));
                let d = self.hcall("difficulty_in", vec![file, name.clone()]);
                let v = self.hcall("chart_of", vec![name, d]);
                let t = self.e(target);
                return (set(t, v), T::Any);
            }
            ("Note.swagWidth", None) => return (fun("shared.set", vec![text("swagWidth"), self.e(value)]), T::Any),
            ("PlayState.daPixelZoom", None) => return (fun("shared.set", vec![text("daPixelZoom"), self.e(value)]), T::Any),
            ("startCallback", None) => return (set(raw("song.on_start"), self.e(value)), T::Any),
            ("endCallback", None) => return (set(raw("song.on_end"), self.e(value)), T::Any),
            ("PlayState.SONG.player2", None) => return (fun("opponent.swap_to", vec![self.e(value)]), T::Any),
            ("PlayState.SONG.player1", None) => return (fun("player.swap_to", vec![self.e(value)]), T::Any),
            _ => {}
        }
        if let (Some(n), None) = (Self::short(&p).strip_prefix("ClientPrefs.").and_then(crate::psych_api::option_named), op) {
            return (fun("options.set", vec![text(n), self.e(value)]), T::Any);
        }
        if let K::Field(o, f, _) = &target.kind {
            match (&**f, &value.kind) {
                ("offsetX" | "offsetY", _) if self.expr(o).1 == T::Checkbox => {
                    let (at, by, v) = (self.e(o), if &**f == "offsetX" { -130 } else { 30 }, self.e(value));
                    return (set(dot(at, if &**f == "offsetX" { "follow_x" } else { "follow_y" }), bin(BinOp::Add, raw(&by.to_string()), v)), T::Any);
                }
                ("downScroll", _) if self.expr(o).1 == T::Sprite => return (nil(), T::Any),
                ("parent" | "spawned", _) if self.expr(o).1 == T::Note => return (nil(), T::Any),
                ("clipRect", _) => {
                    let (o, v) = (self.e(o), self.e(value));
                    return (set(dot(o, "clip"), v), T::Any);
                }
                ("frames", K::Call(c, a)) if self.path(c).is_some_and(|c| c.starts_with("Paths.") && c.ends_with("Atlas")) => {
                    let o = self.e(o);
                    let a = self.all(&a[..1.min(a.len())]);
                    return (method(o, "set_image", a), T::Any);
                }
                ("changeX" | "changeY" | "isMenuItem", _) if self.expr(o).1 == T::Letters => return (nil(), T::Any),
                ("image", _) if self.inline && matches!(self.expr(o).1, T::Sprite) => {
                    let (o, v) = (self.e(o), self.e(value));
                    return (method(o, "set_image", vec![v]), T::Any);
                }
                ("cameras", K::Array(c)) if c.len() == 1 => {
                    let (o, v) = (self.e(target), self.e(&c[0]));
                    return (set(o, v), T::Any);
                }
                ("blend", _) => {
                    let o = self.e(target);
                    let v = match lit_int(value).and_then(|i| BLENDS.get(i as usize)) {
                        Some(b) => text(b),
                        None => self.e(value),
                    };
                    return (set(o, v), T::Any);
                }
                // The text's outline is on once it has a size.
                ("borderStyle" | "framesEnabled" | "snd" | "autoSize", _) => return (nil(), T::Any),
                // (No alpha: see-through.)
                ("bgColor", _) if lit_int(value).is_some_and(|c| c as u32 >> 24 == 0) || self.path(value).is_some_and(|p| p.ends_with("TRANSPARENT")) => return (nil(), T::Any),
                ("pitch", _) if matches!(self.expr(o).1, T::Voice | T::Voices) => return (nil(), T::Any),
                ("time", _) => {
                    let (o, t) = self.expr(o);
                    if matches!(t, T::Voice | T::Voices) {
                        return (nil(), T::Any);
                    }
                    let v = self.e(value);
                    let v = if t == T::Sound { bin(BinOp::Div, v, ex(K::Const(Const::Float(1000.0)))) } else { v };
                    return (ex(K::Assign(op, Box::new(dot(o, "time")), Box::new(v))), T::Any);
                }
                _ => {}
            }
            // The speaker's eyes play by themselves.
            let mut b: &Expr = o;
            while let K::Field(x, ..) = &b.kind {
                b = x;
            }
            if matches!(&b.kind, K::Ident(n) if self.local(n) == Some(T::Speaker)) && !std::ptr::eq(b, &**o) {
                return (nil(), T::Any);
            }
        }
        // `x += positionArray[0]`: the character's own shift, which it stands with.
        if op == Some(BinOp::Add) && matches!(&value.kind, K::Index(o, _) if matches!(&o.kind, K::Field(_, f, _) if &**f == "positionArray")) {
            return (nil(), T::Any);
        }
        let (v, vt) = self.expr(value);
        if let K::Ident(n) = &target.kind {
            if let Some(t) = self.globals.get_mut(&**n) {
                if *t == T::Any && vt != T::Any {
                    *t = vt;
                }
            }
        }
        let (mut t, _) = self.expr(target);
        if let (K::Index(..), K::Call(f, i)) = (&target.kind, &t.kind) {
            if let (K::Field(l, m, _), [i]) = (&f.kind, i.as_slice()) {
                if &**m == "get" {
                    t = ex(K::Index(l.clone(), Box::new(i.clone())));
                }
            }
        }
        if !matches!(t.kind, K::Ident(_) | K::Field(..) | K::Index(..)) || matches!(&t.kind, K::Ident(n) if n.starts_with("\u{1}(")) {
            if !p.is_empty() {
                self.bad(&format!("{} = ...", Self::short(&p)));
            }
            return (nil(), T::Any);
        }
        (ex(K::Assign(op, Box::new(t), Box::new(v))), vt)
    }

    // ------------------------------------------------------------- calls

    /// `f(r)` with `r` written once.
    fn with(&mut self, o: Expr, f: impl FnOnce(Expr) -> Vec<Expr>) -> Expr {
        if simple(&o) {
            return block(f(o));
        }
        let t: Rc<str> = "it".into();
        let mut v = vec![ex(K::Var(vec![(t.clone(), Some(o))]))];
        v.extend(f(ex(K::Ident(t))));
        block(v)
    }

    fn ease(&mut self, e: Option<&Expr>) -> Option<Expr> {
        let e = e.filter(|e| !is_null(e))?;
        if let Some(l) = lit_str(e).and_then(ease_lit) {
            return Some(raw(&l));
        }
        let (v, t) = self.expr(e);
        Some(if matches!(&v.kind, K::Ident(n) if n.contains("ease.")) || t == T::Any && matches!(v.kind, K::Call(..)) { v } else { self.hcall("ease_named", vec![v]) })
    }

    fn sound_path(&mut self, e: &Expr) -> Expr {
        if let K::Call(f, a) = &e.kind {
            match self.path(f).as_deref() {
                Some("Paths.sound") if !a.is_empty() => return self.e(&a[0]),
                Some("Paths.music") if !a.is_empty() => {
                    return match lit_str(&a[0]) {
                        Some(s) => text(&format!("@music/{s}")),
                        None => bin(BinOp::Add, text("@music/"), self.e(&a[0])),
                    }
                }
                _ => {}
            }
        }
        self.e(e)
    }

    /// `#{ fade... }` of a camera's `fade(color, time, in, done, force)`.
    fn fade(&mut self, a: &[Expr]) -> Expr {
        let g = |s: &mut Self, i: usize| a.get(i).filter(|e| !is_null(e)).map(|e| s.e(e));
        let out = match a.get(2) {
            None => None,
            Some(e) => match lit_bool(e) {
                Some(false) => None,
                _ => Some(not(self.e(e))),
            },
        };
        opts(vec![("color", g(self, 0)), ("time", g(self, 1)), ("out", out), ("done", g(self, 3)), ("force", g(self, 4))])
    }

    fn put(&mut self, o: Expr, how: &str) -> Expr {
        fun("stage.add", vec![o, raw(how)])
    }

    /// In the drawing order just by something else.
    fn beside(&mut self, o: Expr, m: &str, by: Expr) -> Expr {
        self.with(o, |o| vec![fun("stage.add", vec![o.clone()]), method(o, m, vec![by])])
    }

    fn call(&mut self, f: &Expr, a: &[Expr]) -> V {
        // The script's own functions.
        if let K::Ident(n) = &f.kind {
            if self.mine(n) {
                let mut v = self.all(a);
                // Haxe lets a call leave arguments out.
                if let Some(&want) = self.funcs.get(&**n).filter(|_| !self.scopes.iter().any(|s| s.contains_key(&**n))) {
                    v.resize_with(want, nil);
                }
                return (call(ex(K::Ident(own(n).into())), v), T::Any);
            }
        }
        if let Some(p) = self.path(f) {
            if Self::skipped(&p) {
                return (nil(), T::Any);
            }
            if let Some(v) = self.global_call(Self::short(&p), a) {
                return v;
            }
        }
        if let (K::Field(o, m, _), [cb]) = (&f.kind, a) {
            // `notes.forEachAlive(function(note) ...)`: a loop.
            if let (true, K::Function(d)) = (matches!(&**m, "forEach" | "forEachAlive" | "forEachExists"), &cb.kind) {
                if let (T::Notes, [p], false) = (self.expr(o).1, d.args.as_slice(), returns(&d.body)) {
                    let (it, _) = self.expr(o);
                    let mut s = Loc::new();
                    s.insert(p.name.to_string(), T::Note);
                    self.scopes.push(s);
                    let b = self.scoped(&d.body);
                    self.scopes.pop();
                    return (ex(K::For(None, own(&p.name).into(), Box::new(it), Box::new(b))), T::Any);
                }
            }
        }
        // Where a note is on the list: callbacks here get the note itself.
        if let (Some(p), [n]) = (self.path(f), a) {
            if Self::short(&p) == "notes.members.indexOf" {
                let (v, t) = self.expr(n);
                if t == T::Note {
                    return (v, T::Note);
                }
            }
        }
        if let K::Field(o, m, safe) = &f.kind {
            return self.method_call(o, m, *safe, a);
        }
        if let Some(p) = self.path(f) {
            return self.bad(&format!("{}()", Self::short(&p)));
        }
        let f = self.e(f);
        (call(f, self.all(a)), T::Any)
    }

    fn global_call(&mut self, p: &str, a: &[Expr]) -> Option<V> {
        let n = a.len();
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
        let num = |v: Expr, m: &str| method(method(v, "to_float", vec![]), m, vec![]);
        let any = |e: Expr| Some((e, T::Any));
        match p {
            "Math.max" => any(fun("max", self.all(a))),
            "Math.min" => any(fun("min", self.all(a))),
            "Math.sin" | "Math.cos" | "Math.ceil" | "Math.floor" | "Math.round" | "Math.abs" | "Math.sqrt" => {
                let v = a!(0);
                let v = num(v, &p[5..]);
                any(if matches!(&p[5..], "ceil" | "floor" | "round") { method(v, "to_int", vec![]) } else { v })
            }
            "Math.pow" => {
                let v = a!(0);
                any(method(method(v, "to_float", vec![]), "pow", vec![a!(1)]))
            }
            "Math.exp" => any(method(raw("2.718281828459045"), "pow", vec![a!(0)])),
            "Math.random" => any(fun("random", vec![])),
            "Math.isNaN" => {
                let v = a!(0);
                any(self.hcall("not_number", vec![v]))
            }
            "FlxMath.bound" => {
                let v = vec![a!(0), a!(1), a!(2)];
                any(self.hcall("bound", v))
            }
            "FlxMath.lerp" => {
                let v = self.all(a);
                any(self.hcall("lerp", v))
            }
            "FlxG.random.float" if n == 0 => any(fun("random", vec![])),
            "FlxG.random.float" => {
                let f = |e: Expr| match &e.kind {
                    K::Const(Const::Int(i)) => ex(K::Const(Const::Float(*i as f64))),
                    K::Const(Const::Float(_)) => e,
                    _ => method(e, "to_float", vec![]),
                };
                let (x, y) = (f(a!(0)), f(a!(1)));
                any(fun("random", vec![x, y]))
            }
            "FlxG.random.int" if n > 2 => {
                let v = self.all(&a[..3]);
                any(self.hcall("whole_except", v))
            }
            "FlxG.random.int" => any(fun("random", self.all(a))),
            "FlxG.random.bool" => {
                let c = if n == 0 { raw("50.0") } else { a!(0) };
                any(bin(BinOp::Lt, raw("(random() * 100.0)"), c))
            }
            "Std.parseFloat" => {
                let v = a!(0);
                any(self.hcall("number_from", vec![v]))
            }
            "Std.parseInt" => {
                let v = a!(0);
                any(self.hcall("whole_from", vec![v]))
            }
            "Std.string" => Some((bin(BinOp::Add, text(""), a!(0)), T::Str)),
            "Std.int" => any(method(a!(0), "to_int", vec![])),
            _ if p.starts_with("StringTools.") && n > 0 => {
                let (o, rest) = a.split_first()?;
                Some(self.method_call(o, &p[12..], false, rest))
            }
            "trace" => any(fun("print", self.all(a))),
            "getVar" if self.inline => {
                let k = a!(0);
                let t = lit_str(&k).and_then(|n| self.shared.held.get(n)).copied().unwrap_or(T::Any);
                Some((fun("shared.get", vec![k, nil()]), t))
            }
            "Lua_helper.add_callback" if n == 3 => any(fun("shared.set", vec![a!(1), a!(2)])),
            "luaArray.push" => match a.first().map(|e| &e.kind) {
                Some(K::New(c, p)) if &**c == "FunkinLua" && !p.is_empty() => {
                    let v = self.e(&p[0]);
                    let v = match lit_str(&v) {
                        Some(s) => text(s.trim_start_matches("scripts/").trim_end_matches(".lua")),
                        None => self.hcall("script_name", vec![v]),
                    };
                    any(fun("scripts.load", vec![v]))
                }
                _ => None,
            },
            "Paths.getPreloadPath" => Some((a!(0), T::Str)),
            "modchartSaves.exists" => any(flag(true)),
            "removeVar" => any(fun("shared.set", vec![a!(0), nil()])),
            "getLuaObject" => Some((fun("find", vec![a!(0)]), if a.get(1).and_then(lit_bool) == Some(true) { T::Text } else { T::Sprite })),
            "setOnLuas" => any(fun("shared.set", self.all(a))),
            "callOnLuas" => any(fun("scripts.call_with", vec![a!(0), if n > 1 { a!(1) } else { list(vec![]) }])),
            "initLuaShader" | "ClientPrefs.loadPrefs" | "FlxG.cameras.remove" => any(nil()),
            "ClientPrefs.saveSettings" => any(fun("options.save", vec![])),
            "ClientPrefs.gameplaySettings.set" if a.first().and_then(lit_str)? == "botplay" => any(fun("options.set", vec![text("botplay"), a!(1)])),
            // Taken off the list and put back: on top of the others.
            "FlxG.cameras.add" => any(fun("cam.move", vec![a!(0)])),
            "reloadHealthBarColors" => any(fun("hud.reset_health_colors", vec![])),
            "playerStrums.add" | "opponentStrums.add" => {
                let line = if p.starts_with("player") { "strum.player.add_lane" } else { "strum.opponent.add_lane" };
                let key = if self.lane_like { Some("notes".to_owned()) } else { self.shared.lane_key.clone() };
                let key = key.filter(|_| p.starts_with("player")).map(|k| text(&k));
                let o = a!(0);
                any(fun(line, vec![o, opts(vec![("key", key)])]))
            }
            // (Its strumline shows it.)
            "strumLineNotes.add" | "strumLineNotes.insert" => any(nil()),
            "unspawnNotes.push" if n == 1 => any(fun("strum.add", vec![a!(0)])),
            // (Always in time order, and in the song by themselves when it's time.)
            "unspawnNotes.sort" => any(nil()),
            "notes.insert" => {
                self.brings_notes = true;
                any(nil())
            }
            "unspawnNotes.splice" if self.brings_notes => any(nil()),
            "healthBar.createGradientBar" if n > 1 => any(fun("hud.health_colors", vec![a!(0), a!(1)])),
            "healthBar.updateBar" => any(nil()),
            "CustomSubstate.instance.add" => any(fun("screen.add", vec![a!(0)])),
            "CustomSubstate.instance.remove" => any(fun("stage.remove", vec![a!(0)])),
            "KillNotes" => any(fun("strum.clear", vec![])),
            "setSongTime" => any(set(raw("song.time"), bin(BinOp::Div, a!(0), raw("1000.0")))),
            "addTextToDebug" => any(fun("print", vec![a!(0)])),
            "Paths.modFolders" | "Paths.video" | "Image.fromFile" => Some((a!(0), T::Str)),
            "Application.current.window.setIcon" => any(set(raw("screen.icon"), a!(0))),
            "FileSystem.exists" => any(fun("file.exists", vec![a!(0)])),
            "FileSystem.readDirectory" => Some((fun("file.list", vec![a!(0)]), T::List)),
            "FlxCollision.pixelPerfectCheck" => any(method(a!(0), "touches", vec![a!(1)])),
            "modchartSounds.get" => Some((fun("find", vec![a!(0)]), T::Sound)),
            "getControl" => {
                let c = a.first().and_then(lit_str)?;
                let (c, m) = match (c.strip_suffix("_P"), c.strip_suffix("_R")) {
                    (Some(c), _) => (c, "just_pressed"),
                    (_, Some(c)) => (c, "released"),
                    _ => (c, "pressed"),
                };
                let c = c.to_lowercase();
                any(fun(&format!("input.{m}"), vec![text(c.strip_prefix("note_").unwrap_or(&c))]))
            }
            // `FlxTween.num(from, to, time, { ease }, each)`.
            "FlxTween.num" if n > 4 => {
                let (from, to, time, each) = (a!(0), a!(1), a!(2), a!(4));
                let mut v = vec![from, to, time, each];
                if let Some(o) = self.tween_opts(a.get(3)) {
                    v.push(o);
                }
                any(fun("tween.number", v))
            }
            "getVar" => {
                let k = a!(0);
                Some(match lit_str(&k) {
                    Some(s) if self.shared.vars.contains(s) => (fun("shared.get", vec![k, nil()]), T::Any),
                    Some(_) => (fun("find", vec![k]), T::Sprite),
                    None => (self.hcall("shared_or_named", vec![k]), T::Sprite),
                })
            }
            "setVar" => any(fun("shared.set", self.all(a))),
            // Other scripts call it with `scripts.call`.
            "setOnHScript" | "setOnScripts" => any(nil()),
            "getModSetting" => any(fun("mod.setting", vec![a!(0)])),
            "startHScriptsNamed" => {
                let v = a!(0);
                let s = lit_str(&v).map(|s| s.strip_prefix("scripts/").unwrap_or(s).trim_end_matches(".hx").to_owned());
                any(fun("scripts.load", vec![s.map_or(v, |s| text(&s))]))
            }
            "callOnScripts" | "callOnHScript" => any(fun("scripts.call_with", vec![a!(0), if n > 1 { a!(1) } else { list(vec![]) }])),
            "triggerEvent" => {
                let (e, v1, v2) = (a!(0), if n > 1 { a!(1) } else { text("") }, if n > 2 { a!(2) } else { text("") });
                any(fun("events.trigger", vec![e, opts(vec![("value1", Some(v1)), ("value2", Some(v2))])]))
            }
            "startCountdown" => any(fun("song.start", vec![])),
            "endSong" => any(fun("song.finish", vec![])),
            // The script says itself what comes after it.
            "videoCutscene" => {
                let mut v = vec![("then", Some(flag(false)))];
                v.push(("done", opt!(1)));
                any(fun("video.play", vec![a!(0), opts(v)]))
            }
            "videoSprite" => {
                let v = vec![("x", opt!(1)), ("y", opt!(2)), ("volume", opt!(3)), ("done", opt!(4))];
                Some((fun("video.sprite", vec![a!(0), opts(v)]), T::Sprite))
            }
            "startVideo" => any(fun("video.play", vec![a!(0), raw("#{ then: false }")])),
            "videoCutscene.videoSprite.bitmap.onFormatSetup.add" => any(fun("video.on_start", vec![a!(0)])),
            "videoCutscene.videoSprite.bitmap.onEndReached.add" => any(fun("video.on_end", vec![a!(0)])),
            "createRuntimeShader" => Some((fun("shader.load", vec![a!(0)]), T::Shader)),
            "moveCamera" => {
                let who = ex(K::Ternary(Box::new(a!(0)), Box::new(raw("opponent")), Box::new(raw("player"))));
                any(fun("cam.focus", vec![who]))
            }
            "FlxG.camera.follow" | "camGame.follow" => {
                let mut v = vec![a!(0)];
                v.extend(opt!(2));
                any(method(raw("cam.world"), "track", v))
            }
            "FlxG.camera.snapToTarget" => any(fun("cam.snap", vec![])),
            "FlxG.sound.play" => {
                let path = self.sound_path(a.first()?);
                let o = opts(vec![("volume", opt!(1)), ("loop", opt!(2).filter(|e| lit_bool(e) != Some(false))), ("done", opt!(5))]);
                let mut v = vec![path];
                if !matches!(&o.kind, K::Object(f) if f.is_empty()) {
                    v.push(o);
                }
                Some((fun("sound.play", v), T::Sound))
            }
            "Paths.image" | "Paths.returnGraphic" | "Paths.sound" | "Paths.music" | "Paths.getSparrowAtlas" if n > 0 => {
                Some((if p == "Paths.music" || p == "Paths.sound" { self.sound_path(&ex(K::Call(Box::new(ex(K::Field(Box::new(ex(K::Ident("Paths".into()))), p[6..].into(), false))), a.to_vec()))) } else { a!(0) }, T::Str))
            }
            "Paths.loadAnimateAtlas" => any(method(a!(0), "set_atlas", vec![a!(1)])),
            "FlxTween.tween" => any(self.tween(a)),
            "FlxTween.cancelTweensOf" => any(fun("tween.stop", self.all(a))),
            "FlxFlicker.flicker" => {
                let o = opts(vec![("time", opt!(1)), ("every", opt!(2)), ("show_after", opt!(3)), ("force", opt!(4)), ("done", opt!(5))]);
                any(method(a!(0), "flicker", vec![o]))
            }
            "ClientPrefs.getGameplaySetting" => match a.first().and_then(lit_str)? {
                "botplay" => any(raw("options.botplay")),
                "scrollspeed" | "songspeed" | "healthgain" | "healthloss" => any(raw("1.0")),
                "practice" => any(raw("stats.practice")),
                "instakill" | "opponentplay" => any(flag(false)),
                "scrolltype" => any(text("multiplicative")),
                _ => None,
            },
            "Difficulty.getString" => Some((self.hcall("difficulty_name", vec![]), T::Str)),
            "Highscore.formatSong" => {
                let v = a!(0);
                Some((self.hcall("chart_name", vec![v]), T::Str))
            }
            "Song.loadFromJson" => {
                let (file, name) = (a!(0), if n > 1 { a!(1) } else { a!(0) });
                let d = self.hcall("difficulty_in", vec![file, name.clone()]);
                any(fun("song.load", vec![name, d]))
            }
            "LoadingState.loadAndSwitchState" | "MusicBeatState.switchState" => any(nil()),
            "StageData.getStageFile" => Some((raw("stage"), T::StageFile)),
            "LuaUtils.blendModeFromString" => any(a!(0)),
            "LuaUtils.getTweenEaseByString" => {
                let v = self.ease(a.first())?;
                any(v)
            }
            "LuaUtils.getTargetInstance" => any(raw("none")),
            "LuaUtils.getPropertyLoop" => {
                let v = a!(0);
                any(self.hcall("value_at", vec![v]))
            }
            "LuaUtils.getVarInArray" => {
                let on_game = matches!(&a.first()?.kind, K::Call(f, _) if self.path(f).as_deref() == Some("LuaUtils.getTargetInstance")) || a.first().and_then(|e| self.path(e)).is_some_and(|p| p == "game");
                let k = a!(1);
                Some((if on_game { fun("find", vec![k]) } else { fun("get", vec![a!(0), k]) }, T::Any))
            }
            "Reflect.getProperty" | "Reflect.field" => {
                if self.path(a.first()?).as_deref() == Some("FlxG.keys.justReleased") {
                    return any(fun("input.key_released", vec![a!(1)]));
                }
                any(fun("get", self.all(a)))
            }
            "Reflect.setProperty" | "Reflect.setField" => any(fun("set", self.all(a))),
            // V-Slice's own camera moves, which mods copy into Psych.
            "getFollowCharacter" => {
                let who = a.first()?;
                Some((
                    match lit_str(who).map(str::to_lowercase).as_deref() {
                        Some("bf" | "boyfriend") => raw("player"),
                        Some("gf" | "girlfriend") => raw("spectator"),
                        Some(_) => raw("opponent"),
                        None => {
                            let v = self.e(who);
                            self.hcall("follow_of", vec![v])
                        }
                    },
                    T::Focus,
                ))
            }
            "tweenCameraToPosition" => {
                let (x, y, t) = (a!(0), a!(1), if n > 2 { a!(2) } else { raw("0") });
                let e = self.ease(a.get(3)).unwrap_or_else(|| raw("ease.linear"));
                any(self.hcall("move_camera", vec![x, y, t, e]))
            }
            "tweenCameraZoom" => {
                let (z, t) = (a!(0), if n > 1 { a!(1) } else { raw("0") });
                let stage = match a.get(2).map(|e| (lit_bool(e), e)) {
                    Some((Some(true), _)) => None,
                    None | Some((Some(false), _)) => Some(flag(true)),
                    Some((None, e)) => Some(not(self.e(e))),
                };
                let e = self.ease(a.get(3)).unwrap_or_else(|| raw("ease.linear"));
                any(fun("cam.zoom_to", vec![z, opts(vec![("time", Some(t)), ("of_stage", stage), ("ease", Some(e))])]))
            }
            "add" => {
                let o = a!(0);
                any(self.put(o, if self.before_hud { "#{ front: true }" } else { "#{ front: true, over_hud: true }" }))
            }
            "remove" => any(fun("stage.remove", vec![a!(0)])),
            "addBehindGF" | "addBehindDad" | "addBehindBF" => {
                let o = a!(0);
                any(self.beside(o, "below", raw(match p {
                    "addBehindGF" => "spectator",
                    "addBehindDad" => "opponent",
                    _ => "player",
                })))
            }
            "insert" if n == 2 => {
                let o = self.e(&a[1]);
                if lit_int(&a[0]) == Some(0) {
                    return any(self.put(o, "#{ back: true }"));
                }
                // insert(members.indexOf(x), o), or + 1 for just in front.
                let (at, m) = match &a[0].kind {
                    K::Bin(BinOp::Add, i, one) if lit_int(one) == Some(1) => (&**i, "above"),
                    _ => (&a[0], "below"),
                };
                if let K::Call(f, of) = &at.kind {
                    if self.path(f).is_some_and(|p| Self::short(&p) == "members.indexOf") && of.len() == 1 {
                        if self.path(&of[0]).is_some_and(|p| matches!(Self::short(&p), "noteGroup" | "strumLineNotes" | "uiGroup" | "comboGroup")) {
                            // Under everything on the HUD.
                            return any(self.put(o, "#{ front: true }"));
                        }
                        let by = self.e(&of[0]);
                        return any(self.beside(o, m, by));
                    }
                }
                Some(self.bad("insert() at a place worked out while running"))
            }
            _ if self.shared.funcs.contains_key(p) => {
                let mut v = vec![text(p)];
                v.extend(self.all(a));
                v.resize_with(self.shared.funcs[p] + 1, nil);
                any(fun("scripts.call", v))
            }
            _ => None,
        }
    }

    /// A tween's `{ ease, startDelay, onComplete }`.
    fn tween_opts(&mut self, e: Option<&Expr>) -> Option<Expr> {
        let Some(K::Object(f)) = e.map(|e| &e.kind) else { return None };
        let mut o = vec![];
        for (k, x) in f {
            match &**k {
                "ease" => o.push(("ease", self.ease(Some(x)))),
                "onComplete" => o.push(("done", Some(self.e(x)))),
                "startDelay" => o.push(("delay", Some(self.e(x)))),
                k => {
                    self.bad(&format!("a tween's `{k}`"));
                }
            }
        }
        (!o.is_empty()).then(|| opts(o))
    }

    fn tween(&mut self, a: &[Expr]) -> Expr {
        // The game's own values: `songSpeed`.
        if let (Some("game" | "PlayState.instance"), Some(K::Object(f))) = (a.first().and_then(|e| self.path(e)).as_deref(), a.get(1).map(|e| &e.kind)) {
            if let [(k, v)] = f.as_slice() {
                if let Some((o, field)) = game_value(k).filter(|c| !c.contains('(')).and_then(|c| c.rsplit_once('.')) {
                    let v = self.e(v);
                    let time = a.get(2).map_or_else(|| raw("1.0"), |e| self.e(e));
                    let mut args = vec![raw(o), opts(vec![(field, Some(v))]), time];
                    args.extend(self.tween_opts(a.get(3)));
                    return fun("tween.to", args);
                }
            }
        }
        let (o, t) = match a.first() {
            Some(e) => self.expr(e),
            None => (nil(), T::Any),
        };
        let fields = match a.get(1).map(|e| &e.kind) {
            Some(K::Object(f)) => ex(K::Object(
                f.iter()
                    .map(|(k, v)| {
                        let segs: Vec<&str> = k.split('.').collect();
                        (Rc::from(self.member(t, &segs).0), self.e(v))
                    })
                    .collect(),
            )),
            Some(_) => self.e(&a[1]),
            None => opts(vec![]),
        };
        let time = a.get(2).map_or_else(|| raw("1.0"), |e| self.e(e));
        let mut v = vec![o, fields, time];
        v.extend(self.tween_opts(a.get(3)));
        fun("tween.to", v)
    }

    /// `addByPrefix(name, prefix, fps = 30, loop = true, flip)` and the like.
    fn add_anim(&mut self, o: Expr, name: &Expr, prefix: &Expr, frames: Option<&Expr>, fps: Option<&Expr>, looped: Option<&Expr>, flip: Option<&Expr>, defaults: (i64, bool)) -> Expr {
        let v = vec![
            self.e(name),
            self.e(prefix),
            opts(vec![
                ("frames", frames.map(|e| self.e(e))),
                ("fps", Some(fps.map_or(ex(K::Const(Const::Int(defaults.0))), |e| self.e(e)))),
                ("loop", Some(looped.map_or(flag(defaults.1), |e| self.e(e)))),
                ("flip", flip.filter(|e| lit_bool(e) != Some(false)).map(|e| self.e(e))),
                ("play", Some(flag(false))),
            ]),
        ];
        method(o, "add_anim", v)
    }

    fn method_call(&mut self, o: &Expr, m: &str, safe: bool, a: &[Expr]) -> V {
        let n = a.len();
        // (Psych puts the fallen player where it was on the screen, over a camera at 0, 0.)
        if m == "screenCenter" && self.path(o).as_deref() == Some("GameOverSubstate.instance.boyfriend") && a.first().is_none_or(|e| self.path(e).is_some_and(|p| p.ends_with("XY"))) {
            return (fun("game_over.center_player", vec![]), T::Any);
        }
        // `game.modchartSaves.get(name).erase()`
        if let (K::Call(f, k), "erase") = (&o.kind, m) {
            if let (Some("modchartSaves.get"), [k]) = (self.path(f).as_deref().map(Self::short), k.as_slice()) {
                let k = self.e(k);
                return (fun("save.remove_all", vec![bin(BinOp::Add, k, text("/"))]), T::Any);
            }
        }
        // `sprite.animation.play(...)`: about the sprite.
        if let K::Field(s, f, _) = &o.kind {
            // (A trail is one with its note, and notes don't move with the camera.)
            if matches!((&**f, m), ("tail", "push") | ("scrollFactor", "set")) && self.expr(s).1 == T::Note {
                return (nil(), T::Any);
            }
            if matches!(&**f, "animation" | "anim") {
                let (s, t) = self.expr(s);
                if t == T::Speaker || matches!(&s.kind, K::Field(_, f, _) if &**f == "eyes") {
                    return (nil(), T::Any);
                }
                match m {
                    "addByPrefix" => return (self.add_anim(s, &a[0], &a[1], None, a.get(2), a.get(3), a.get(4), (30, true)), T::Any),
                    "addByIndices" if n > 2 => return (self.add_anim(s, &a[0], &a[1], Some(&a[2]), a.get(4), a.get(5), a.get(6), (30, true)), T::Any),
                    "addBySymbol" => return (self.add_anim(s, &a[0], &a[1], None, a.get(2), a.get(3), None, (24, false)), T::Any),
                    "addBySymbolIndices" if n > 2 => return (self.add_anim(s, &a[0], &a[1], Some(&a[2]), a.get(3), a.get(4), None, (24, false)), T::Any),
                    "play" => return (self.play(s, a), T::Any),
                    "pause" | "stop" => return self.bad("animation.pause()"),
                    _ => return self.bad(&format!("animation.{m}()")),
                }
            }
            // `scale.set(x, y)` and the like: each side of a point.
            if m == "set" || m == "scale" {
                let point = match &**f {
                    "scale" => Some("scale"),
                    "scrollFactor" => Some("parallax"),
                    "velocity" | "offset" | "origin" | "acceleration" | "scroll" => Some(&**f),
                    _ => None,
                };
                if let Some(p) = point {
                    // `cam.world.scroll` and characters' points keep their names too.
                    let (s, t) = self.expr(s);
                    let x = a.first().map_or(ex(K::Const(Const::Int(0))), |e| self.e(e));
                    let y = match a.get(1) {
                        Some(e) => self.e(e),
                        None => x.clone(),
                    };
                    if matches!(t, T::Actor | T::Spot) && p == "parallax" {
                        return (block(vec![set(dot(s.clone(), "parallax_x"), x), set(dot(s, "parallax_y"), y)]), T::Any);
                    }
                    if matches!(p, "scale" | "parallax") {
                        return (set(dot(s, p), list(vec![x, y])), T::Any);
                    }
                    let (fx, fy) = (format!("{p}_x"), format!("{p}_y"));
                    return (self.with(s, |s| vec![set(dot(s.clone(), &fx), x), set(dot(s, &fy), y)]), T::Any);
                }
            }
        }
        // `new FlxSprite(x, y).loadGraphic(...)`: made in one go.
        if let K::New(c, at) = &o.kind {
            if &**c == "FlxSprite" && matches!(m, "loadGraphic" | "makeGraphic") {
                let place = opts(vec![("x", at.first().map(|e| self.e(e))), ("y", at.get(1).map(|e| self.e(e)))]);
                let place = Some(place).filter(|p| !matches!(&p.kind, K::Object(f) if f.is_empty()));
                let mut v = if m == "loadGraphic" { self.all(&a[..1]) } else { self.all(&a[..n.min(3)]) };
                if m == "makeGraphic" && n < 3 {
                    v.push(text("white"));
                }
                v.extend(place);
                return (fun(if m == "loadGraphic" { "sprite.load" } else { "sprite.solid" }, v), T::Sprite);
            }
            if &**c == "FlxTimer" && m == "start" {
                let t = a.first().map_or(raw("1.0"), |e| self.e(e));
                let f = a.get(1).map_or(raw("|| {}"), |e| self.e(e));
                return (
                    match a.get(2) {
                        None => fun("timer.after", vec![t, f]),
                        Some(k) if lit_int(k) == Some(1) => fun("timer.after", vec![t, f]),
                        Some(k) => {
                            let k = self.e(k);
                            fun("timer.every", vec![t, k, f])
                        }
                    },
                    T::Any,
                );
            }
        }
        let (r, t) = self.expr(o);
        macro_rules! a {
            ($i:expr) => {
                match a.get($i) {
                    Some(e) => self.e(e),
                    None => nil(),
                }
            };
        }
        // The same thing under another name.
        let renamed = match m {
            "toLowerCase" => "to_lower",
            "toUpperCase" => "to_upper",
            "startsWith" => "starts_with",
            "endsWith" => "ends_with",
            "copy" => "clone",
            "updateHitbox" => "update_size",
            "setGraphicSize" => "size",
            "hasAnimation" => "has_anim",
            "getMidpoint" => return (method(r, "midpoint", vec![]), T::Point),
            "getGraphicMidpoint" => return (method(r, "midpoint", vec![]), T::Point),
            "timer" if t == T::Scene || n == 2 => "at",
            "exists" if t == T::Map => "contains_key",
            _ => "",
        };
        if !renamed.is_empty() {
            return (method(r, renamed, self.all(a)), if matches!(renamed, "to_lower" | "to_upper") { T::Str } else { T::Any });
        }
        let v = match m {
            "getAnimationName" => return (dot(r, "anim"), T::Str),
            "isAnimationFinished" => dot(r, "anim_done"),
            "playAnim" => self.play(r, a),
            // The converted characters pick their own idles.
            "recalculateDanceIdle" => nil(),
            "setFloat" | "setInt" | "setBool" | "setFloatArray" | "setIntArray" | "setBoolArray" | "setSampler2D" => {
                let v = a!(1);
                match a.first().and_then(lit_str).filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
                    Some(u) => ex(K::Assign(None, Box::new(ex(K::Field(Box::new(r), u.into(), safe))), Box::new(v))),
                    None => fun("set", vec![r, a!(0), v]),
                }
            }
            "loadGraphic" if t == T::Button => nil(),
            "setAlignmentFromString" => set(dot(r, "align"), a!(0)),
            "loadGraphic" => method(r, "set_image", vec![a!(0)]),
            "makeGraphic" => method(r, "fill", self.all(a)),
            "setPosition" => {
                let (x, y) = (a!(0), a!(1));
                let (fx, fy) = match t {
                    T::Actor => ("left", "top"),
                    T::Spot => ("spot_x", "spot_y"),
                    _ => ("x", "y"),
                };
                self.with(r, |r| vec![set(dot(r.clone(), fx), x), set(dot(r, fy), y)])
            }
            "screenCenter" => {
                let axis = match a.first() {
                    Some(e) if lit_int(e) == Some(1) || self.path(e).is_some_and(|p| p.ends_with(".X")) => "#{ axis: \"x\" }",
                    Some(e) if lit_int(e) == Some(16) || self.path(e).is_some_and(|p| p.ends_with(".Y")) => "#{ axis: \"y\" }",
                    _ => "#{ axis: \"both\" }",
                };
                method(r, "center", vec![raw(axis)])
            }
            "setFormat" => {
                let mut v = vec![];
                for (i, f) in ["font", "size", "color", "align", "", "outline_color"].iter().enumerate() {
                    if let Some(e) = a.get(i).filter(|e| !f.is_empty() && !is_null(e)) {
                        v.push((*f, self.e(e)));
                    }
                }
                // The same width as Psych's (see `Shared::spacing`).
                let vcr = a.first().is_some_and(|e| self.path(e).is_some_and(|p| p.contains("vcr")) || format!("{e:?}").contains("vcr"));
                if let Some(n) = a.get(1).filter(|_| vcr).and_then(lit_int) {
                    let gap = self.shared.spacing(n as f64);
                    if gap != 0.0 {
                        v.push(("spacing", raw(&format!("{gap:?}"))));
                    }
                }
                self.with(r, |r| v.into_iter().map(|(f, e)| set(dot(r.clone(), f), e)).collect())
            }
            "loadEmbedded" => {
                let p = a.first().map_or(nil(), |e| self.sound_path(e));
                let mut v = vec![p];
                if n > 1 {
                    v.push(a!(1));
                }
                method(r, "load", v)
            }
            // `sound.play().fadeOut(...)`: the sound again.
            "fadeOut" | "fadeIn" => {
                let time = if n > 0 { a!(0) } else { raw("1.0") };
                let (from, to) = if m == "fadeOut" { (nil(), if n > 1 { a!(1) } else { raw("0.0") }) } else { (if n > 1 { a!(1) } else { raw("0.0") }, if n > 2 { a!(2) } else { raw("1.0") }) };
                match r.kind {
                    K::Call(ref f, _) if matches!(&f.kind, K::Field(_, p, _) if &**p == "play") => {
                        let K::Field(s, ..) = &f.kind else { return (r, T::Any) };
                        let s = (**s).clone();
                        block(vec![r, method(s, "fade", vec![from, to, time])])
                    }
                    _ => method(r, "fade", vec![from, to, time]),
                }
            }
            "setFilters" if t == T::Cam => set(dot(r, "shaders"), a!(0)),
            "kill" | "pause" if t == T::Voice => set(dot(r, "muted"), flag(true)),
            "revive" if matches!(t, T::Voice | T::Sound) => set(dot(r, "muted"), flag(false)),
            "kill" | "destroy" => method(r, if matches!(t, T::Sound | T::Scene) { "stop" } else { "remove" }, vec![]),
            "fade" if t == T::Cam => {
                let o = self.fade(a);
                method(r, "fade", vec![o])
            }
            "flash" if t == T::Cam => {
                let g = |s: &mut Self, i: usize| a.get(i).filter(|e| !is_null(e)).map(|e| s.e(e));
                let o = opts(vec![("color", g(self, 0)), ("time", g(self, 1)), ("force", g(self, 3))]);
                method(r, "flash", vec![o])
            }
            "shake" if t == T::Cam => method(r, "shake", self.all(&a[..n.min(2)])),
            "lookLeft" => method(r, "look", vec![text("left")]),
            "lookRight" => method(r, "look", vec![text("right")]),
            "clone" => return (method(r, "clone", vec![]), T::Sprite),
            "changeIcon" => set(dot(r, "icon"), a!(0)),
            "erase" => return self.bad("a save's erase()"),
            // Texts and lists.
            "shift" => method(r, "remove", vec![raw("0")]),
            "unshift" => method(r, "insert", vec![raw("0"), a!(0)]),
            "indexOf" => {
                let v = a!(0);
                self.hcall("place_of", vec![r, v])
            }
            "substr" => {
                let v = vec![r, a!(0), a!(1)];
                return (self.hcall("part_of", v), T::Str);
            }
            "substring" => method(r, "slice", self.all(a)),
            "charAt" => {
                let v = vec![r, a!(0), raw("1")];
                return (self.hcall("part_of", v), T::Str);
            }
            "remove" if n == 1 && !matches!(t, T::Map) => {
                let v = a!(0);
                self.hcall("take_out", vec![r, v])
            }
            "sort" if n == 1 => method(r, "sort_by", self.all(a)),
            "concat" => {
                let v = a!(0);
                block(vec![method(r, "extend", vec![v])])
            }
            "trim" | "replace" => return (method(r, m, self.all(a)), T::Str),
            "split" | "map" | "filter" => return (method(r, m, self.all(a)), T::List),
            "push" | "pop" | "insert" | "contains" | "reverse" | "join" | "play" | "stop" | "pause" | "resume" | "cancel" | "add" | "get" | "set" | "keys" | "dance" | "clear" | "at" | "shake" | "flash" | "fade" => {
                let args = if m == "play" { vec![] } else { self.all(a) };
                ex(K::Call(Box::new(ex(K::Field(Box::new(r), m.into(), safe))), args))
            }
            // A function kept in a field: `cutscene.finishCallback()`.
            "finishCallback" | "skipCallback" | "onStart" => {
                let f = self.member(t, &[m]).0;
                call(ex(K::Cast(Box::new(raw(&format!("({})", print(&dot(r, &f))))))), self.all(a))
            }
            _ => {
                let what = self.path(o).map(|p| format!("{}.", Self::short(&p))).unwrap_or_default();
                return self.bad(&format!("{what}{m}()"));
            }
        };
        (v, if t == T::Sound && m == "play" { T::Sound } else { T::Any })
    }

    fn play(&mut self, o: Expr, a: &[Expr]) -> Expr {
        let mut v = self.all(&a[..1.min(a.len())]);
        if let Some(f) = a.get(1).filter(|e| lit_bool(e) != Some(false)) {
            v.push(opts(vec![("force", Some(self.e(f)))]));
        }
        method(o, "play", v)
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
        // A class named by the Lua: only characters are made that way.
        let named = hole(c).and_then(|i| self.holes.get(i)).cloned();
        let c = if hole(c).is_some() { "Character" } else { c };
        match c {
            "ShaderFilter" => (opt!(0).unwrap_or_else(nil), T::Shader),
            "Character" | "Boyfriend" if a.len() > 2 => {
                let (x, y, id) = (opt!(0), opt!(1), self.e(&a[2]));
                let mut o = vec![("x", x), ("y", y)];
                if c == "Boyfriend" || a.get(3).and_then(lit_bool) == Some(true) {
                    o.push(("player", Some(flag(true))));
                } else if let Some(n) = named {
                    o.push(("player", Some(raw(&format!("({n} == \"Boyfriend\")")))));
                }
                (self.hcall("character_at", vec![id, opts(o)]), T::Actor)
            }
            "FlxCamera" if a.len() > 3 => {
                let o = opts(vec![("x", opt!(0)), ("y", opt!(1)), ("width", opt!(2)), ("height", opt!(3))]);
                (fun("cam.add", vec![o]), T::Cam)
            }
            "FlxSprite" | "ModchartAnimateSprite" | "ModchartSprite" | "FlxAnimate" => {
                let (x, y, img) = (opt!(0), opt!(1), opt!(2));
                let mut v = vec![img.unwrap_or_else(nil)];
                if x.is_some() || y.is_some() {
                    v.push(opts(vec![("x", x), ("y", y)]));
                }
                (fun("sprite.load", v), T::Sprite)
            }
            // A piece of a trail: the note's own trail, which is all of them.
            "Note" if a.get(3).is_some_and(|e| lit_bool(e) != Some(false)) => {
                let last = self.e(&a[2]);
                (dot(last, "trail"), T::Note)
            }
            "Note" if a.len() > 1 => {
                let at = bin(BinOp::Div, self.e(&a[0]), ex(K::Const(Const::Float(1000.0))));
                (fun("strum.new_note", vec![at, self.e(&a[1])]), T::Note)
            }
            "StrumNote" => {
                self.lane_like = a.get(2).is_some_and(|l| lit_int(l).is_none());
                let (x, y) = (opt!(0).unwrap_or_else(|| raw("0")), opt!(1).unwrap_or_else(|| raw("0")));
                (self.hcall("strum_sprite", vec![x, y]), T::Sprite)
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
                let img = opt!(0).unwrap_or_else(nil);
                (fun("sprite.tiled", vec![img, opts(vec![("axes", Some(text(axes))), ("gap", gap)])]), T::Sprite)
            }
            "FlxTrail" => {
                // Its delay is in frames.
                let delay = match opt!(3) {
                    Some(d) => bin(BinOp::Div, d, raw("60.0")),
                    None => raw("0.05"),
                };
                let of = opt!(0).unwrap_or_else(nil);
                let o = opts(vec![("length", opt!(2)), ("delay", Some(delay)), ("alpha", opt!(4)), ("fade", opt!(5))]);
                (fun("sprite.trail", vec![of, o]), T::Sprite)
            }
            "Alphabet" => {
                let (x, y) = (opt!(0), opt!(1));
                (fun("text.letters", vec![opt!(2).unwrap_or_else(|| text("")), opts(vec![("x", x), ("y", y)])]), T::Letters)
            }
            // (The picture it's given is only there to press.)
            "FlxButton" => {
                let (x, y) = (opt!(0), opt!(1));
                (fun("sprite.solid", vec![raw("1"), raw("1"), text("black"), opts(vec![("x", x), ("y", y)])]), T::Button)
            }
            // Psych's sits this far from what it follows.
            "CheckboxThingie" => {
                let o = opts(vec![("x", opt!(0)), ("y", opt!(1)), ("on", opt!(2)), ("follow_x", Some(raw("-130"))), ("follow_y", Some(raw("30")))]);
                (fun("sprite.checkbox", vec![o]), T::Checkbox)
            }
            "FlxText" => {
                let (x, y, w, size) = (opt!(0), opt!(1), opt!(2), opt!(4));
                (fun("text.new", vec![opt!(3).unwrap_or_else(|| text("")), opts(vec![("x", x), ("y", y), ("width", w), ("size", size)])]), T::Text)
            }
            "FlxCamera" => (fun("cam.add", vec![]), T::Cam),
            "HealthIcon" => {
                let flip = a.get(1).filter(|e| lit_bool(e) != Some(false)).map(|e| self.e(e));
                let mut v = vec![opt!(0).unwrap_or_else(|| text("bf"))];
                if flip.is_some() {
                    v.push(opts(vec![("flip", flip)]));
                }
                (fun("sprite.icon", v), T::Sprite)
            }
            "FlxSound" => (fun("sound.load", vec![nil()]), T::Sound),
            "FlxRuntimeShader" => {
                self.bad("a shader written inside the script");
                (nil(), T::Shader)
            }
            "FlxRect" => (list((0..4).map(|i| opt!(i).unwrap_or_else(|| raw("0"))).collect()), T::Any),
            "Point" | "FlxPoint" => (list(vec![opt!(0).unwrap_or_else(|| raw("0")), opt!(1).unwrap_or_else(|| raw("0"))]), T::Point),
            "CutsceneHandler" => {
                let skip = match a.first() {
                    None => None,
                    Some(e) if lit_bool(e) == Some(true) => None,
                    Some(e) => Some(self.e(e)),
                };
                let v = if skip.is_some() { vec![opts(vec![("skip", skip)])] } else { vec![] };
                (fun("song.new_cutscene", v), T::Scene)
            }
            "ABotSpeaker" => (fun("sprite.speaker", self.all(a)), T::Speaker),
            "FlxSpriteGroup" | "FlxTypedGroup" | "FlxTypedSpriteGroup" | "FlxGroup" => (fun("sprite.group", vec![]), T::Sprite),
            "PlayState" => (nil(), T::Any),
            "Map" | "StringMap" | "IntMap" | "Array" => (ex(K::New(c.into(), vec![])), if c == "Array" { T::List } else { T::Map }),
            _ => self.bad(&format!("new {c}()")),
        }
    }
}

/// One expression as code.
pub(crate) fn print(e: &Expr) -> String {
    let s = Printer::default().statements(&[ex(K::Call(Box::new(raw("")), vec![e.clone()]))]).unwrap_or_default();
    let s = s.trim().trim_end_matches(';');
    let s = s.strip_prefix('(').and_then(|s| s.strip_suffix(')')).unwrap_or(s);
    // Brackets around the whole value.
    let mut deep = 0;
    let end = s.char_indices().find_map(|(i, c)| {
        deep += i32::from(c == '(') - i32::from(c == ')');
        (deep == 0).then_some(i)
    });
    if s.starts_with('(') && !s.contains('"') && end == Some(s.len() - 1) { s[1..s.len() - 1].to_owned() } else { s.to_owned() }
}

/// Names assigned that are declared nowhere: HScript makes them the script's.
pub(crate) fn assigned(e: &Expr, out: &mut BTreeSet<String>) {
    let mut go = |e: &Expr| assigned(e, out);
    match &e.kind {
        K::Assign(_, t, v) => {
            go(t);
            go(v);
            if let K::Ident(n) = &t.kind {
                out.insert(n.to_string());
            }
        }
        K::Field(a, ..) | K::Unop(_, _, a) | K::Throw(a) | K::Cast(a) | K::Is(a, _) | K::Comprehension(a) => go(a),
        K::Index(a, b) | K::Bin(_, a, b) | K::Range(a, b) | K::While(a, b, _) | K::For(_, _, a, b) => {
            go(a);
            go(b);
        }
        K::Call(f, a) => {
            go(f);
            a.iter().for_each(go);
        }
        K::New(_, a) | K::Array(a) | K::Block(a) => a.iter().for_each(go),
        K::Ternary(a, b, c) => [a, b, c].into_iter().for_each(|x| go(x)),
        K::If(a, b, c) => {
            go(a);
            go(b);
            c.iter().for_each(|c| go(c));
        }
        K::Var(v) => v.iter().filter_map(|v| v.1.as_ref()).for_each(go),
        K::Function(d) => go(&d.body),
        K::Return(v) => v.iter().for_each(|v| go(v)),
        K::Try(b, _) => go(b),
        K::Switch(s, cases, d) => {
            go(s);
            cases.iter().for_each(|c| go(&c.body));
            d.iter().for_each(|d| go(d));
        }
        K::Object(f) => f.iter().for_each(|f| go(&f.1)),
        K::Map(f) => f.iter().for_each(|f| go(&f.1)),
        _ => {}
    }
}

/// Whether some `var` or loop inside the script declares this name.
fn declared(src: &str, n: &str) -> bool {
    ["var ", "final ", "for (", "for("].iter().any(|k| src.match_indices(k).any(|(i, _)| src[i + k.len()..].trim_start().split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).next() == Some(n)))
}

/// Translate one `.hx` file. `file` is its path in the mod.
pub fn translate(src: &str, file: &str, scope: &Scope, shared: &Shared) -> Result<Translation, String> {
    // A long `switch` nests deeply (a song's lyrics, a case per beat): on a stack of its own.
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(64 << 20)
            .spawn_scoped(s, || translate_here(src, file, scope, shared))
            .map_err(|e| format!("{file}: {e}"))?
            .join()
            .unwrap_or_else(|_| Err(format!("{file}: the converter stopped")))
    })
}

fn translate_here(src: &str, file: &str, scope: &Scope, shared: &Shared) -> Result<Translation, String> {
    let src = src.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    // The whole file as one block of statements.
    let mut body = String::from("{\n");
    for l in src.lines() {
        let t = l.trim_start();
        if !(t.starts_with("import ") || t.starts_with("using ") || t.starts_with("package")) {
            body.push_str(l.strip_prefix("public ").unwrap_or(l));
        }
        body.push('\n');
    }
    body.push('}');
    for k in ["inline function", "static function", "private function", "public function", "override function"] {
        body = body.replace(k, "function");
    }
    let tree = hx2tape::parser::parse_expr(&body, &hx2tape::defines()).map_err(|e| format!("{file}: {e}"))?;
    let K::Block(mut items) = tree.kind else { return Err(format!("{file}: not a script")) };
    while let [Expr { kind: K::Block(inner), .. }] = items.as_slice() {
        items = inner.clone();
    }

    let mut h = Hx { shared, types: declared_types(&src), globals: BTreeMap::new(), funcs: BTreeMap::new(), scopes: vec![], helpers: BTreeSet::new(), unsupported: BTreeSet::new(), before_hud: false, uses_dt: false, lane_like: false,
        brings_notes: false, holes: &[], inline: false, lua: Emitter::new(file) };
    let mut names = BTreeSet::new();
    for i in &items {
        if let Some(d) = named_function(i) {
            h.funcs.insert(d.name.to_string(), d.args.len());
            assigned(&d.body, &mut names);
            continue;
        }
        match &i.kind {
            K::Var(v) => {
                for (n, _) in v {
                    let t = h.hint(n);
                    h.globals.insert(n.to_string(), t);
                }
            }
            _ => assigned(i, &mut names),
        }
    }
    for n in names {
        if !h.mine(&n) && !declared(&src, &n) && !items.iter().any(|i| named_function(i).is_some_and(|d| d.args.iter().any(|a| *a.name == *n))) && game_value(&n).is_none() {
            let t = h.hint(&n);
            h.globals.insert(n, t);
        }
    }

    let early = matches!(scope, Scope::Stage(_) | Scope::Global);
    let is_known = |d: &FuncDef| KNOWN.iter().find(|k| k.0 == &*d.name && src.contains(k.1));
    // Twice: what a global holds may only be seen further down.
    let (mut funcs, mut main) = (String::new(), String::new());
    for _ in 0..2 {
        (funcs, main) = (String::new(), String::new());
        h.unsupported.clear();
        h.helpers.clear();
        let mut p = Printer::default();
        let mut stmts = vec![];
        for i in &items {
            match (&i.kind, named_function(i)) {
                (_, Some(d)) => {
                    if let Some(k) = is_known(d) {
                        if !k.3.is_empty() {
                            funcs.push_str(&format!("\nfn {}({}) {{\n{}}}\n", k.0, k.2, k.3));
                        }
                        continue;
                    }
                    h.before_hud = early && &*d.name == "onCreate";
                    let f = h.func(d);
                    funcs.push('\n');
                    funcs.push_str(&p.function(&f.name, &f).map_err(|e| format!("{file}: {e}"))?);
                }
                (K::Var(v), _) => {
                    h.before_hud = early;
                    for (n, init) in v {
                        let Some(init) = init else { continue };
                        let (e, t) = h.expr(init);
                        if t != T::Any {
                            h.globals.insert(n.to_string(), t);
                        }
                        stmts.push(set(ex(K::Ident(own(n).into())), e));
                    }
                }
                _ => {
                    h.before_hud = early;
                    stmts.push(h.stmt(i));
                }
            }
        }
        main.push_str(&p.statements(&stmts).map_err(|e| format!("{file}: {e}"))?);
    }

    // When Psych calls each callback the script has.
    let mut blocks = String::new();
    let mut callbacks = BTreeSet::new();
    let mut ticks = false;
    for &(cb, phase, event, args, cond) in BLOCKS {
        if event == "hold_miss" {
            continue;
        }
        let Some(&arity) = h.funcs.get(cb) else { continue };
        callbacks.insert(cb.to_owned());
        let args = match cb {
            _ if args.starts_with("e.note") => args.split(',').next().unwrap_or("").to_owned(),
            "onEvent" => "e.name, event_text(e.params.value1), event_text(e.params.value2), e.time * 1000.0".into(),
            "onCountdownTick" => "e.tick, e.tick".into(),
            _ => args.to_owned(),
        };
        if cb == "onEvent" {
            h.help("event_text");
        }
        let given: Vec<&str> = args.split(", ").filter(|a| !a.is_empty()).chain(std::iter::repeat("none")).take(arity).collect();
        let c = format!("{}({})", own(cb), given.join(", "));
        blocks.push_str(&format!("\n{phase} {event}(e) {{\n"));
        if h.uses_dt && phase == "on" && event == "update" {
            blocks.push_str("    frame_time = e.dt;\n");
            ticks = true;
        }
        let body = if phase == "on" && src.contains("Function_Stop") { format!("if {c} == \"stop\" {{ e.cancel(); }}") } else { format!("{c};") };
        blocks.push_str(&if cond.is_empty() { format!("    {body}\n}}\n") } else { format!("    if {cond} {{\n        {body}\n    }}\n}}\n") });
    }
    if h.uses_dt && !ticks {
        blocks.insert_str(0, "\non update(e) {\n    frame_time = e.dt;\n}\n");
    }

    let mut out = format!("// {file}: a Psych Engine HScript, converted by RM Engine to the Mixtape API.\n");
    let (kind, target) = scope.parts();
    out.push_str(&match kind {
        "global" => "// Runs in every song.\n".to_owned(),
        "added" => "// Runs when another script loads it.\n".to_owned(),
        _ => format!("// Runs in the {kind} {target}.\n"),
    });
    out.push_str("// Conditions work as in Haxe here: `none`, `false` and 0 count as false.\n//! haxe-conditions\n\n");
    for g in h.globals.keys() {
        out.push_str(&format!("let mut {} = none;\n", own(g)));
    }
    if h.uses_dt {
        out.push_str("// How long the last frame took.\nlet mut frame_time = 0.0;\n");
    }
    // (Focus names for `onMoveCamera`.)
    if blocks.contains("focus_name(") {
        if let Some(f) = crate::helper("focus_name") {
            blocks.push_str(f.2);
            blocks.push('\n');
        }
    }
    out.push_str(&funcs);
    if !main.trim().is_empty() {
        out.push_str(&format!("\n// Run when the script loads.\nfn setup() {{\n{main}}}\n\nsetup();\n"));
    }
    out.push_str(&blocks);
    for n in &h.helpers {
        if let Some(f) = helper(n) {
            out.push_str(&format!("\n{}\n", f.2));
        }
    }
    crate::compiles(file, &out)?;
    Ok(Translation { tape: out, api: BTreeSet::new(), callbacks, unsupported: h.unsupported, mod_bugs: BTreeSet::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `.hx` file under HX2TAPE_DIR, written to HX2TAPE_OUT.
    #[test]
    #[ignore]
    fn corpus() {
        fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "hx") {
                    out.push(p);
                }
            }
        }
        let dir = std::path::PathBuf::from(std::env::var("HX2TAPE_DIR").unwrap());
        let out = std::path::PathBuf::from(std::env::var("HX2TAPE_OUT").unwrap());
        let mut files = vec![];
        walk(&dir, &mut files);
        let texts: Vec<String> = files.iter().map(|f| String::from_utf8_lossy(&std::fs::read(f).unwrap()).into_owned()).collect();
        let shared = Shared::scan(texts.iter().map(|t| t.as_str()));
        for (f, t) in files.iter().zip(&texts) {
            let rel = f.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/");
            let scope = match rel.split('/').next() {
                Some("stages") => Scope::Stage("s".into()),
                Some("scripts") => Scope::Global,
                _ => Scope::Song("s".into()),
            };
            match translate(t, &rel, &scope, &shared) {
                Ok(r) => {
                    println!("ok   {rel} {:?}", r.unsupported);
                    let p = out.join(format!("{rel}.tape"));
                    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                    std::fs::write(p, r.tape).unwrap();
                }
                Err(e) => println!("FAIL {rel}: {e}"),
            }
        }
    }
}

/// Whether a sum divides somewhere.
fn has_div(e: &Expr) -> bool {
    match &e.kind {
        K::Bin(op, a, b) => *op == BinOp::Div || has_div(a) || has_div(b),
        _ => false,
    }
}
