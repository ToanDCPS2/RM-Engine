//! A Psych mod's HScript (`.hx`) scripts → Mixtape.
//!
//! Psych runs an `.hx` file top to bottom, with its functions as callbacks
//! and `game`, `add`, `curBeat`, ... as globals. Here each file is first
//! rewritten as a Haxe class extending the engine's `PsychHScript` (in
//! `psych/PsychLua.tape`, a kind of `PsychLua`):
//!
//! - the top-level `var`s become fields, and the top-level statements (with
//!   those fields' first values) run as `luaMain`, as the Lua scripts' do;
//! - the functions become methods, named `hx_<name>` (so `onUpdate` can't
//!   take the place of the engine event of that name), and so do the
//!   variables;
//! - `psych_<callback>` methods hand Psych's callbacks to them, with the
//!   arguments HScript gets (a note object rather than Lua's note index).
//!
//! The class then goes through `hx2tape`, unchanged: the same translator the
//! game's own V-Slice scripts use, called the same way.

use std::collections::{BTreeSet, HashSet};
use std::fs;

use hx2tape::lexer::{Lexer, Tok, Token};
use lua2tape::Scope;

use super::{write_text, Ctx};

/// Psych's packages → the engine's, for imports the engine has.
const IMPORTS: &[(&str, &str)] = &[
    ("backend.Paths", "funkin.Paths"),
    ("backend.Conductor", "funkin.Conductor"),
    ("Paths", "funkin.Paths"),
    ("Conductor", "funkin.Conductor"),
];

/// Classes Psych's HScript has without an import, that the engine has too.
const PRESET: &[&str] = &[
    "flixel.FlxG",
    "flixel.FlxSprite",
    "flixel.FlxCamera",
    "flixel.text.FlxText",
    "flixel.util.FlxTimer",
    "flixel.tweens.FlxTween",
    "flixel.tweens.FlxEase",
    "flixel.util.FlxColor",
    "flixel.math.FlxMath",
    "flixel.addons.display.FlxRuntimeShader",
    "funkin.Paths",
    "funkin.Conductor",
];

/// Psych classes stood in for by the engine's Psych scripts.
const SHIMS: &[(&str, &str)] = &[
    ("Character", "PsychHxCharacter"),
    // Adobe Animate atlases (flxanimate): the engine's atlas sprite.
    ("FlxAnimate", "PsychHxAnimate"),
    // `ClientPrefs.data.x` and `PlayState.instance` / `PlayState.SONG`: through `game`.
    ("ClientPrefs", "game.clientPrefs"),
    ("PlayState", "game"),
    // Psych's return values that stop what called them.
    ("Function_Stop", "\"##PSYCHLUA_FUNCTIONSTOP\""),
    ("Function_StopHScript", "\"##PSYCHLUA_FUNCTIONSTOP\""),
    ("Function_StopAll", "\"##PSYCHLUA_FUNCTIONSTOPALL\""),
    ("Function_Continue", "\"##PSYCHLUA_FUNCTIONCONTINUE\""),
    ("Function_StopLua", "\"##PSYCHLUA_FUNCTIONCONTINUE\""),
];

/// Callbacks whose Lua arguments start with a note index: HScript gets the note.
const NOTE_CALLBACKS: &[&str] = &["goodNoteHit", "goodNoteHitPre", "opponentNoteHit", "opponentNoteHitPre", "noteMiss", "onSpawnNote"];

#[derive(Debug)]
pub(crate) enum Item {
    Import(String),
    /// (name, tokens from `function` to the end, parameter count)
    Func(String, std::ops::Range<usize>, usize),
    Var(String, Option<std::ops::Range<usize>>),
    Stmt(std::ops::Range<usize>),
}

pub(crate) fn is(t: &Token, op: &str) -> bool {
    matches!(&t.tok, Tok::Op(o) if *o == op)
}

pub(crate) fn ident(t: &Token) -> Option<&str> {
    if let Tok::Ident(s) = &t.tok {
        Some(s)
    } else {
        None
    }
}

/// The index just past the bracket matching the one at `i`.
pub(crate) fn matching(toks: &[Token], i: usize) -> usize {
    let mut depth = 0;
    let mut j = i;
    while j < toks.len() {
        if ["(", "[", "{"].iter().any(|o| is(&toks[j], o)) {
            depth += 1;
        } else if [")", "]", "}"].iter().any(|o| is(&toks[j], o)) {
            depth -= 1;
            if depth == 0 {
                return j + 1;
            }
        }
        j += 1;
    }
    toks.len()
}

/// Where the expression or statement starting at `i` ends: at a `;` (or
/// `,` when `comma`) outside brackets, or after a block that isn't followed
/// by more of the same statement.
fn statement_end(toks: &[Token], mut i: usize, comma: bool) -> usize {
    while i < toks.len() && !matches!(toks[i].tok, Tok::Eof) {
        let t = &toks[i];
        if is(t, ";") || (comma && is(t, ",")) {
            return i;
        }
        if is(t, "(") || is(t, "[") {
            i = matching(toks, i);
            continue;
        }
        if is(t, "{") {
            i = matching(toks, i);
            let next = toks.get(i);
            let more = next.is_some_and(|n| {
                matches!(ident(n), Some("else" | "catch" | "while")) || matches!(&n.tok, Tok::Op(o) if *o != "{" && *o != "}")
            });
            if !more {
                return i;
            }
            continue;
        }
        i += 1;
    }
    i
}

pub(crate) fn split(toks: &[Token]) -> Vec<Item> {
    let mut out = vec![];
    let mut i = 0;
    while i < toks.len() && !matches!(toks[i].tok, Tok::Eof) {
        let t = &toks[i];
        if is(t, ";") || matches!(t.tok, Tok::Meta(_)) {
            i += 1;
            continue;
        }
        match ident(t) {
            Some("import" | "using" | "package") => {
                let kw = ident(t).unwrap_or("").to_owned();
                let mut path = String::new();
                i += 1;
                while i < toks.len() && !is(&toks[i], ";") && !matches!(toks[i].tok, Tok::Eof) {
                    match &toks[i].tok {
                        Tok::Ident(s) => path.push_str(s),
                        Tok::Op(o) => path.push_str(o),
                        _ => {}
                    }
                    i += 1;
                }
                if kw == "import" {
                    out.push(Item::Import(path));
                }
            }
            Some("function") if toks.get(i + 1).and_then(ident).is_some() && toks.get(i + 2).is_some_and(|t| is(t, "(")) => {
                let name = ident(&toks[i + 1]).unwrap_or("").to_owned();
                let close = matching(toks, i + 2);
                // Parameters: names at depth 1 after `(` or `,`.
                let mut params = 0;
                let mut depth = 0;
                for (k, p) in toks[i + 2..close].iter().enumerate() {
                    if ["(", "[", "{"].iter().any(|o| is(p, o)) {
                        depth += 1;
                    } else if [")", "]", "}"].iter().any(|o| is(p, o)) {
                        depth -= 1;
                    } else if depth == 1 && ident(p).is_some() {
                        let prev = &toks[i + 2 + k - 1];
                        if is(prev, "(") || is(prev, ",") || is(prev, "?") {
                            params += 1;
                        }
                    }
                }
                // The body: a block, or an expression up to `;`
                // (`function f() FlxTween.tween(x, {alpha: 0}, 1);`), after
                // the return type if it has one.
                let mut j = close;
                if toks.get(j).is_some_and(|t| is(t, ":")) {
                    j += 1;
                    let mut angle = 0;
                    while j < toks.len() {
                        let t = &toks[j];
                        if is(t, "<") {
                            angle += 1;
                        } else if is(t, ">") {
                            angle -= 1;
                        } else if is(t, ">>") {
                            angle -= 2;
                        } else if angle <= 0 && !(ident(t).is_some() || is(t, ".")) {
                            break;
                        }
                        j += 1;
                        if angle <= 0 && j < toks.len() && ident(&toks[j - 1]).is_some() && ident(&toks[j]).is_some() {
                            break;
                        }
                    }
                }
                let end = if j < toks.len() && is(&toks[j], "{") {
                    matching(toks, j)
                } else {
                    // Up to and with its `;`; a body ending in a block (`if (x) {...}`) has none.
                    let e = statement_end(toks, j, false);
                    if toks.get(e).is_some_and(|t| is(t, ";")) { e + 1 } else { e.min(toks.len()) }
                };
                out.push(Item::Func(name, i..end, params));
                i = end;
            }
            Some("var" | "final") => {
                i += 1;
                loop {
                    let Some(name) = toks.get(i).and_then(ident) else { break };
                    let name = name.to_owned();
                    i += 1;
                    // `: Type`
                    if toks.get(i).is_some_and(|t| is(t, ":")) {
                        let mut angle = 0;
                        while i < toks.len() {
                            let t = &toks[i];
                            if is(t, "<") {
                                angle += 1;
                            } else if is(t, ">") {
                                angle -= 1;
                            } else if angle <= 0 && (is(t, "=") || is(t, ",") || is(t, ";")) {
                                break;
                            }
                            i += 1;
                        }
                    }
                    let init = if toks.get(i).is_some_and(|t| is(t, "=")) {
                        let start = i + 1;
                        let end = statement_end(toks, start, true);
                        i = end;
                        Some(start..end)
                    } else {
                        None
                    };
                    out.push(Item::Var(name, init));
                    if toks.get(i).is_some_and(|t| is(t, ",")) {
                        i += 1;
                        continue;
                    }
                    break;
                }
            }
            _ => {
                let end = statement_end(toks, i, false);
                let end = if end < toks.len() && is(&toks[end], ";") { end + 1 } else { end.max(i + 1) };
                out.push(Item::Stmt(i..end));
                i = end;
            }
        }
    }
    out
}

/// Source text for tokens `r`, with names renamed.
pub(crate) fn text(src: &str, toks: &[Token], r: std::ops::Range<usize>, rename: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut line = toks.get(r.start).map_or(0, |t| t.line);
    for k in r {
        let t = &toks[k];
        if matches!(t.tok, Tok::Eof) {
            break;
        }
        // The source's own spacing (unless `#if` left something out there).
        if !out.is_empty() {
            let gap = &src[toks[k - 1].end..t.start];
            if !gap.contains('#') && gap.len() < 400 {
                out.push_str(gap);
            } else if t.line != line {
                out.push('\n');
            } else {
                out.push(' ');
            }
        }
        line = t.line;
        let raw = &src[t.start..t.end];
        if let Tok::Ident(n) = &t.tok {
            let after_dot = k > 0 && (is(&toks[k - 1], ".") || is(&toks[k - 1], "?."));
            // `{name: v}` keys stay.
            let key = k > 0 && (is(&toks[k - 1], "{") || is(&toks[k - 1], ",")) && toks.get(k + 1).is_some_and(|t| is(t, ":"));
            if !after_dot && !key {
                if let Some(r) = rename(n) {
                    out.push_str(&r);
                    continue;
                }
            }
        }
        out.push_str(raw);
    }
    out
}

/// `stages/billy.hx` → `PsychHx_stages_billy`.
pub fn class_name(file: &str) -> String {
    let stem = file.strip_suffix(".hx").unwrap_or(file);
    let mut s = String::from("PsychHx_");
    for c in stem.chars() {
        s.push(if c.is_ascii_alphanumeric() { c } else { '_' });
    }
    s
}

fn scope_parts(scope: &Scope) -> (&'static str, String) {
    match scope {
        Scope::Song(s) => ("song", s.clone()),
        Scope::Stage(s) => ("stage", s.clone()),
        Scope::Character(s) => ("character", s.clone()),
        Scope::Songs(s) => ("song", s.join(",")),
        Scope::Global => ("global", String::new()),
        Scope::Added => ("added", String::new()),
    }
}

pub(crate) fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The Haxe class for a Psych `.hx` script, and its callbacks.
pub fn wrap(src: &str, file: &str, scope: &Scope) -> Result<(String, BTreeSet<String>), String> {
    let defines = hx2tape::defines();
    let toks = Lexer::new(src.trim_start_matches('\u{feff}'), &defines, 1).tokenize().map_err(|e| format!("line {}: {}", e.line, e.msg))?;
    let src = src.trim_start_matches('\u{feff}');
    let items = split(&toks);
    let mut names: HashSet<String> = HashSet::new();
    for it in &items {
        match it {
            Item::Func(n, ..) | Item::Var(n, _) => {
                names.insert(n.clone());
            }
            _ => {}
        }
    }
    let rename = |n: &str| -> Option<String> {
        if names.contains(n) {
            return Some(format!("hx_{n}"));
        }
        SHIMS.iter().find(|(p, _)| *p == n).map(|(_, e)| (*e).to_owned())
    };

    let mut imports: Vec<String> = PRESET.iter().map(|s| (*s).to_owned()).collect();
    let mut fields = vec![];
    let mut main = String::new();
    let mut funcs = String::new();
    let mut defined: Vec<(String, usize)> = vec![];
    for it in &items {
        match it {
            Item::Import(p) => {
                let last = p.rsplit('.').next().unwrap_or(p);
                if SHIMS.iter().any(|(n, _)| *n == last) || p.ends_with('*') {
                    continue;
                }
                if let Some((_, e)) = IMPORTS.iter().find(|(a, _)| a == p) {
                    imports.push((*e).to_owned());
                } else if p.starts_with("flixel.") || p.starts_with("openfl.") || p.starts_with("haxe.") || p.starts_with("funkin.") {
                    imports.push(p.clone());
                }
                // Other Psych classes: reached by name (the engine may know them).
            }
            Item::Var(n, init) => {
                fields.push(format!("    var hx_{n};"));
                if let Some(r) = init {
                    main.push_str(&format!("        hx_{n} = {};\n", text(src, &toks, r.clone(), &rename)));
                }
            }
            Item::Stmt(r) => {
                main.push_str("        ");
                main.push_str(&text(src, &toks, r.clone(), &rename));
                main.push('\n');
            }
            Item::Func(n, r, params) => {
                funcs.push_str("    ");
                funcs.push_str(&text(src, &toks, r.clone(), &rename));
                funcs.push_str("\n\n");
                defined.push((n.clone(), *params));
            }
        }
    }
    // Callbacks, from the Lua arguments to HScript's.
    let mut callbacks = BTreeSet::new();
    let mut adapters = String::new();
    for (name, lua_args) in lua2tape::CALLBACKS {
        let Some((_, takes)) = defined.iter().find(|(n, _)| n.as_str() == *name) else { continue };
        callbacks.insert((*name).to_owned());
        let params: Vec<String> = lua_args.iter().map(|a| format!("a_{a}")).collect();
        let mut args: Vec<String> = if NOTE_CALLBACKS.contains(name) {
            vec!["hxNote(a_membersIndex)".into()]
        } else if *name == "onCountdownTick" {
            vec!["a_counter".into(), "a_counter".into()]
        } else {
            params.clone()
        };
        args.resize(*takes, "null".into());
        args.truncate(*takes);
        adapters.push_str(&format!("    function psych_{name}({}) {{\n        return hx_{name}({});\n    }}\n\n", params.join(", "), args.join(", ")));
    }
    // `callOnScripts` / `callOnHScript` by name.
    let mut calls = String::from("    function luaCall(name, a, b, c, d, e) {\n        var args = [a, b, c, d, e];\n");
    for (n, takes) in &defined {
        let a: Vec<String> = (0..(*takes).min(5)).map(|i| format!("args[{i}]")).collect();
        calls.push_str(&format!("        if (name == {}) return hx_{n}({});\n", quote(n), a.join(", ")));
    }
    calls.push_str("        return null;\n    }\n");
    // Its functions' names (for `runHaxeFunction`).
    let names: Vec<String> = defined.iter().map(|(n, _)| quote(n)).collect();
    calls.push_str(&format!("\n    function hxFuncs() {{\n        return [{}];\n    }}\n", names.join(", ")));

    let (kind, target) = scope_parts(scope);
    let class = class_name(file);
    let mut out = String::new();
    let mut seen = HashSet::new();
    for i in imports {
        let last = i.rsplit('.').next().unwrap_or(&i).to_owned();
        if seen.insert(last) {
            out.push_str(&format!("import {i};\n"));
        }
    }
    out.push_str(&format!("\nclass {class} extends PsychHScript {{\n"));
    for f in &fields {
        out.push_str(f);
        out.push('\n');
    }
    out.push_str(&format!(
        "\n    function new() {{\n        super({}, {}, {});\n    }}\n\n    function luaMain() {{\n{main}    }}\n\n",
        quote(&format!("psych-hx:{file}")),
        quote(kind),
        quote(&target)
    ));
    out.push_str(&funcs);
    out.push_str(&adapters);
    out.push_str(&calls);
    out.push_str("}\n");
    Ok((out, callbacks))
}

thread_local! {
    /// `runHaxeCode` code → its class, and how many were made.
    static RUN_CLASSES: std::cell::RefCell<(std::collections::HashMap<String, String>, usize)> = std::cell::RefCell::new(Default::default());
}

/// Psych Lua's `runHaxeCode`: the code as a class (a `PsychHScript`, made
/// the way the `.hx` converter makes one), loaded into the running scripts
/// the first time that code comes. Returns the class name.
pub(crate) fn runtime_class(interp: &mut funkin_script::Interp, host: &mut dyn funkin_script::Host, code: &str) -> Result<String, String> {
    if let Some(name) = RUN_CLASSES.with(|r| r.borrow().0.get(code).cloned()) {
        if interp.class(&name).is_some() {
            return Ok(name);
        }
    }
    let n = RUN_CLASSES.with(|r| {
        let mut r = r.borrow_mut();
        r.1 += 1;
        r.1
    });
    let file = format!("runHaxeCode{n}.hx");
    let (haxe, _) = wrap(code, &file, &Scope::Added)?;
    let tape = hx2tape::translate(&haxe, &file)?;
    interp.load_tape_live(host, &tape, &format!("psych-hx:{file}.tape"))?;
    let name = class_name(&file);
    RUN_CLASSES.with(|r| r.borrow_mut().0.insert(code.to_owned(), name.clone()));
    Ok(name)
}

/// Translate the `.hx` scripts; returns how many were translated.
pub fn convert(ctx: &mut Ctx, scripts: &[(String, Scope)]) -> usize {
    let mut done = 0;
    for (rel, scope) in scripts {
        let path = ctx.src.join(rel);
        let text = match fs::read(&path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                ctx.note("HScript", format!("{rel}: {e}"));
                continue;
            }
        };
        let tape = wrap(&text, rel, scope).and_then(|(haxe, cb)| hx2tape::translate(&haxe, rel).map(|t| (t, cb)));
        match tape {
            Ok((t, callbacks)) => {
                // hx2tape's header is about the game's own scripts.
                let body: String = t.lines().skip_while(|l| l.starts_with("// ")).collect::<Vec<_>>().join("\n");
                let t = format!("// {rel} in Mixtape, translated by RM Engine from the Psych Engine mod's HScript.\n// Edit freely. Psych's `game` and the rest are the engine's PsychHScript (in PsychLua).\n{body}\n");
                let out = ctx.out.join("scripts/psych").join(format!("{}.hx.tape", &rel[..rel.len() - 3]));
                if let Err(e) = write_text(&out, &t) {
                    ctx.note("HScript", format!("{rel}: {e}"));
                    continue;
                }
                done += 1;
                let mut line = format!("{rel}: translated");
                if !callbacks.is_empty() {
                    line.push_str(&format!("; callbacks {}", callbacks.into_iter().collect::<Vec<_>>().join(", ")));
                }
                ctx.note("HScript", line);
            }
            Err(e) => ctx.note("HScript", format!("{rel}: not translated: {}", e.lines().take(6).collect::<Vec<_>>().join(" / "))),
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_a_psych_script() {
        let src = r#"
import objects.Character;
import flixel.math.FlxRandom;

var oppo2 = new Character(game.gfGroup.x + 90, game.gfGroup.y + 275, "oppdarnleg", true);
game.add(oppo2);
var chars = ["char_opp" => oppo2];
for (name in chars.keys()) {
    game.variables.set(name, chars[name]);
}

function onUpdate(elapsed:Float) {
    helper();
}
function helper() return chars;
function goodNoteHit(note) {
    if (note.noteType == "Bullet Note") game.camGame.zoom += 0.05;
}
"#;
        let (haxe, cb) = wrap(src, "characters/oppchud.hx", &Scope::Character("oppchud".into())).unwrap();
        assert!(haxe.contains("class PsychHx_characters_oppchud extends PsychHScript"), "{haxe}");
        assert!(haxe.contains("hx_oppo2 = new PsychHxCharacter("), "{haxe}");
        assert!(haxe.contains("function hx_onUpdate"), "{haxe}");
        assert!(haxe.contains("return hx_goodNoteHit(hxNote(a_membersIndex))"), "{haxe}");
        assert!(haxe.contains("import flixel.math.FlxRandom;"), "{haxe}");
        assert!(!haxe.contains("objects.Character"), "{haxe}");
        assert_eq!(cb.into_iter().collect::<Vec<_>>(), vec!["goodNoteHit", "onUpdate"]);
        // The V-Slice translator takes it as it is.
        let tape = hx2tape::translate(&haxe, "characters/oppchud.hx").unwrap_or_else(|e| panic!("{e}\n{haxe}"));
        assert!(tape.contains("fn hx_helper(&mut self)"), "{tape}");
    }
}
