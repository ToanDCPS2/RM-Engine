//! A Codename Engine mod's HScript (`.hx`) → Mixtape.
//!
//! Codename runs a script top to bottom, with its functions as callbacks and
//! PlayState's fields (`camFollow`, `defaultCamZoom`, `strumLines`, ...) as
//! globals, like Psych's HScript. So a file goes the same way Psych's do
//! (and through the same splitter, [`crate::psych::hscript`]): it becomes a
//! Haxe class extending the engine's `CodenameScript`
//! (`codename/CodenameScript.tape`), which `hx2tape` translates unchanged:
//!
//! - its top-level `var`s become fields and its functions methods, named
//!   `hx_<name>`; the top-level statements (with those first values) run as
//!   `cneMain`, before any script's `create`;
//! - `public var` / `static var`s are shared by every script (Codename's
//!   `publicVariables`): each becomes a property, `cnepub_<name>`, over one
//!   store, in every script that names it;
//! - `cne_<callback>` methods hand Codename's callbacks to them.
//!
//! A script that names something the engine's Codename layer doesn't have yet
//! is still translated, but stays off (its header says what it needs), so a
//! half-run script can't break the song.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

use hx2tape::lexer::{Lexer, Token};

use crate::psych::hscript::{ident, is, quote, split, text, Item};
use crate::psych::{write_text, Ctx};

/// The callbacks the engine's Codename layer runs, and the arguments Codename passes.
const CALLBACKS: &[(&str, usize)] = &[
    ("create", 0),
    ("postCreate", 0),
    ("update", 1),
    ("postUpdate", 1),
    ("beatHit", 1),
    ("stepHit", 1),
    ("measureHit", 1),
    ("onSongStart", 0),
    ("onStartSong", 0),
    ("onCameraMove", 1),
    ("onNoteHit", 1),
    ("onPlayerHit", 1),
    ("onDadHit", 1),
    ("onPlayerMiss", 1),
    ("onEvent", 1),
    ("onPostEvent", 1),
    ("destroy", 0),
];

/// Codename callbacks the layer doesn't run yet (named in the report).
const LATER_CALLBACKS: &[&str] = &[
    "onStartCountdown", "onCountdown", "onPostCountdown", "onSongEnd", "onPostNoteHit", "onPostPlayerMiss", "onGameOver", "onGamePause", "onStrumCreation",
    "onNoteCreation", "onPostStrumCreation", "onPostNoteCreation", "onCharacterChange", "onRatingUpdate", "onSubstateOpen", "onSubstateClose", "onFocus", "onFocusLost", "draw", "postDraw",
    "onBopZoom", "onPostBopZoom", "onVocalsResync", "onStageNodeParsed", "onStageXMLParsed",
];

/// What `CodenameScript` serves by bare name (and the classes the engine has
/// with Codename's meaning): a script naming anything else stays off.
const SUPPORTED: &[&str] = &[
    "camFollow", "camGame", "camHUD", "strumLines", "curCameraTarget", "defaultCamZoom", "curBeat", "curStep", "curMeasure", "curBeatFloat", "curStepFloat", "boyfriend", "dad", "gf", "downscroll",
    "health", "playerStrums", "cpuStrums", "player", "cpu", "lerp", "cneGetPub", "cneSetPub", "cneStageProp", "add", "insert", "remove", "members", "camZooming", "scoreTxt", "missesTxt", "accuracyTxt",
    "healthBar", "healthBarBG", "iconP1", "iconP2", "cneGame", "cneCameras", "cneBlendMode", "cneWindow", "cneStage", "cneConductor", "cneOptions", "cneCoolUtil",
    "cneFlags", "cneMusicBeatState", "introLength", "persistentDraw", "validScore", "cnePlayState", "songScore", "SONG", "difficulty", "variation", "opponentMode", "coopMode", "cneGetPath", "importScript", "cneCallPub",
    "misses", "combo", "accuracy", "curRating", "inst", "vocals", "paused", "startingSong", "camZoomingInterval", "camZoomingStrength", "comboGroup", "splashHandler", "cneStringUtil",
    "cneAxes", "cnePauseSub", "cneGameOverSub", "cneNote", "openSubState", "endSong", "disableScript", "accFormat", "cneTweenType", "deleteNote", "eventsTween",
];
const SUPPORTED_CLASSES: &[&str] = &[
    "FlxG", "FlxTween", "FlxEase", "FlxColor", "FlxMath", "Math", "Std", "Reflect", "StringTools", "FlxTimer", "Json", "Paths", "FlxFlicker", "FlxTextBorderStyle", "CneSprite", "CneText",
    "CneHudCamera", "CneShader", "CnePoint", "FlxPoint", "FlxBackdrop", "FlxTiledSprite", "FlxBar", "FlxBarFillDirection", "FlxSound", "CneModSubState", "CneComboRating", "FlxSpriteGroup",
];

/// Codename classes and globals → the Codename layer's stand-ins (`codename/CodenameScript.tape`).
const SHIMS: &[(&str, &str)] = &[
    ("FunkinSprite", "CneSprite"),
    ("FlxSprite", "CneSprite"),
    ("FlxText", "CneText"),
    ("FunkinText", "CneText"),
    ("HudCamera", "CneHudCamera"),
    ("FlxCamera", "CneHudCamera"),
    ("CustomShader", "CneShader"),
    ("FunkinShader", "CneShader"),
    ("BlendMode", "cneBlendMode"),
    ("FlxBasePoint", "CnePoint"),
    ("window", "cneWindow"),
    ("bf", "boyfriend"),
    ("stage", "cneStage"),
    ("FlxStringUtil", "cneStringUtil"),
    ("FlxAxes", "cneAxes"),
    ("PauseSubState", "cnePauseSub"),
    ("GameOverSubstate", "cneGameOverSub"),
    ("Note", "cneNote"),
    ("ModSubState", "CneModSubState"),
    ("FlxTweenType", "cneTweenType"),
    ("Flags", "cneFlags"),
    ("MusicBeatState", "cneMusicBeatState"),
    ("ComboRating", "CneComboRating"),
];

/// `FlxG.<field>` the layer stands in for (Codename's game and camera list).
const FLXG_SHIMS: &[(&str, &str)] = &[
    ("FlxG.game", "cneGame"),
    ("FlxG.cameras", "cneCameras"),
    ("FlxG.camera", "camGame"),
    ("Paths.getPath", "cneGetPath"),
    ("PlayState.instance", "cnePlayState"),
    ("PlayState", "cnePlayState"),
    ("SONG", "cnePlayState.SONG"),
    ("Conductor", "cneConductor"),
    ("Options", "cneOptions"),
    ("CoolUtil", "cneCoolUtil"),
    ("FlxBar.LEFT_TO_RIGHT", "FlxBarFillDirection.LEFT_TO_RIGHT"),
    ("FlxBar.RIGHT_TO_LEFT", "FlxBarFillDirection.RIGHT_TO_LEFT"),
    ("FlxBar.TOP_TO_BOTTOM", "FlxBarFillDirection.TOP_TO_BOTTOM"),
    ("FlxBar.BOTTOM_TO_TOP", "FlxBarFillDirection.BOTTOM_TO_TOP"),
    ("FlxBar.HORIZONTAL_INSIDE_OUT", "FlxBarFillDirection.HORIZONTAL_INSIDE_OUT"),
    ("FlxBar.HORIZONTAL_OUTSIDE_IN", "FlxBarFillDirection.HORIZONTAL_OUTSIDE_IN"),
    ("FlxBar.VERTICAL_INSIDE_OUT", "FlxBarFillDirection.VERTICAL_INSIDE_OUT"),
    ("FlxBar.VERTICAL_OUTSIDE_IN", "FlxBarFillDirection.VERTICAL_OUTSIDE_IN"),
];

/// Haxe words that aren't variables.
const KEYWORDS: &[&str] = &[
    "var", "final", "function", "if", "else", "for", "while", "do", "switch", "case", "default", "return", "break", "continue", "new", "this", "null", "true", "false", "in", "try", "catch", "throw", "cast", "untyped", "import",
];

/// Classes Codename's HScript has without an import, that the engine has too.
const PRESET: &[&str] = &["flixel.group.FlxSpriteGroup", "flixel.FlxG", "flixel.util.FlxTimer", "flixel.tweens.FlxTween", "flixel.tweens.FlxEase", "flixel.util.FlxColor", "flixel.math.FlxMath"];

/// Keywords before a top-level `var` / `function` that the class form drops.
const MODIFIERS: &[&str] = &["public", "static", "private", "override", "inline", "dynamic"];

/// A translated script.
#[derive(Debug, Default)]
pub struct Wrapped {
    pub haxe: String,
    /// Codename callbacks it has that run.
    pub callbacks: BTreeSet<String>,
    /// Those it has that don't run yet.
    pub later: BTreeSet<String>,
}

fn lex(src: &str) -> Result<Vec<Token>, String> {
    let defines = hx2tape::defines();
    Lexer::new(src, &defines, 1).tokenize().map_err(|e| format!("line {}: {}", e.line, e.msg))
}

/// The source with its top-level modifiers blanked out, and the `public` /
/// `static` vars it declares.
fn strip_modifiers(src: &str) -> Result<(String, BTreeSet<String>), String> {
    let toks = lex(src)?;
    let mut out = src.as_bytes().to_vec();
    let mut publics = BTreeSet::new();
    let mut depth = 0i32;
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        if ["(", "[", "{"].iter().any(|o| is(t, o)) {
            depth += 1;
        } else if [")", "]", "}"].iter().any(|o| is(t, o)) {
            depth -= 1;
        } else if depth == 0 && ident(t).is_some_and(|n| MODIFIERS.contains(&n)) {
            // Every modifier in a row, then what they're on.
            let mut j = i;
            let mut is_shared = false;
            while j < toks.len() && ident(&toks[j]).is_some_and(|n| MODIFIERS.contains(&n)) {
                is_shared |= matches!(ident(&toks[j]), Some("public" | "static"));
                for b in &mut out[toks[j].start..toks[j].end] {
                    *b = b' ';
                }
                j += 1;
            }
            if is_shared && matches!(toks.get(j).and_then(ident), Some("var" | "final")) {
                // `public var a = 1, b;`
                let mut k = j + 1;
                while let Some(name) = toks.get(k).and_then(ident) {
                    publics.insert(name.to_owned());
                    // Skip to the next `,` at this level, or stop at `;`.
                    let mut d = 0;
                    let mut typed = true;
                    k += 1;
                    while k < toks.len() {
                        let u = &toks[k];
                        if d == 0 && is(u, "=") {
                            typed = false;
                        }
                        if ["(", "[", "{"].iter().any(|o| is(u, o)) || (typed && is(u, "<")) {
                            d += 1;
                        } else if [")", "]", "}"].iter().any(|o| is(u, o)) || (typed && is(u, ">")) {
                            d -= 1;
                        } else if d == 0 && is(u, ",") {
                            k += 1;
                            break;
                        } else if d == 0 && is(u, ";") {
                            k = toks.len();
                            break;
                        }
                        k += 1;
                    }
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    Ok((String::from_utf8_lossy(&out).into_owned(), publics))
}

/// `FlxG.game` → `cneGame` and the like (whole words only).
fn flxg_shims(src: &str) -> String {
    // `new FlxColor(0xFF000000)` is just the colour (an Int in Flixel).
    let mut out = src.replace("new FlxColor(", "(");
    for (from, to) in FLXG_SHIMS {
        let mut res = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some(i) = rest.find(from) {
            let before_ok = !rest[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.');
            let after = &rest[i + from.len()..];
            let after_ok = !after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
            res.push_str(&rest[..i]);
            res.push_str(if before_ok && after_ok { to } else { from });
            rest = after;
        }
        res.push_str(rest);
        out = res;
    }
    out
}

/// The `public` / `static` functions a script declares, with how many
/// parameters each takes (Codename shares them with every script).
pub fn public_funcs(src: &str) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    let Ok(toks) = lex(src.trim_start_matches('\u{feff}')) else { return out };
    let mut depth = 0i32;
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        if ["(", "[", "{"].iter().any(|o| is(t, o)) {
            depth += 1;
        } else if [")", "]", "}"].iter().any(|o| is(t, o)) {
            depth -= 1;
        } else if depth == 0 && ident(t).is_some_and(|n| MODIFIERS.contains(&n)) {
            let mut j = i;
            let mut shared = false;
            while j < toks.len() && ident(&toks[j]).is_some_and(|n| MODIFIERS.contains(&n)) {
                shared |= matches!(ident(&toks[j]), Some("public" | "static"));
                j += 1;
            }
            if shared && toks.get(j).and_then(ident) == Some("function") {
                if let (Some(name), Some(open)) = (toks.get(j + 1).and_then(ident), toks.get(j + 2)) {
                    if is(open, "(") {
                        // Count the parameters: commas at the top level of the list.
                        let (mut d, mut k, mut n, mut any) = (0, j + 3, 0usize, false);
                        while k < toks.len() {
                            let u = &toks[k];
                            if is(u, ")") && d == 0 {
                                break;
                            }
                            if ["(", "[", "{", "<"].iter().any(|o| is(u, o)) {
                                d += 1;
                            } else if [")", "]", "}", ">"].iter().any(|o| is(u, o)) {
                                d -= 1;
                            } else if d == 0 && is(u, ",") {
                                n += 1;
                            }
                            any = true;
                            k += 1;
                        }
                        out.insert(name.to_owned(), if any { n + 1 } else { 0 });
                    }
                }
            }
            i = j;
            continue;
        }
        i += 1;
    }
    out
}

/// A `.pack` event (name, script, params JSON, icon, UI script, split by
/// `________PACKSEP________`) holds its script second; other files are the script.
pub fn pack_script(p: &Path, text: String) -> String {
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pack")) {
        text.split("________PACKSEP________").nth(1).unwrap_or_default().to_owned()
    } else {
        text
    }
}

/// `importScript("data/scripts/x")` calls with a literal path.
pub fn imported_scripts(src: &str) -> BTreeSet<String> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r#"importScript\s*\(\s*["']([^"'\n]+)["']\s*\)"#).unwrap());
    RE.captures_iter(src)
        .map(|c| {
            let p = c[1].trim().trim_start_matches("./").replace('\\', "/");
            // `importScript("data/scripts/x.hx")` names the same script.
            let lower = p.to_lowercase();
            match ["hx", "hscript", "hxs", "hsc"].iter().find(|e| lower.ends_with(&format!(".{e}"))) {
                Some(e) => p[..p.len() - e.len() - 1].to_owned(),
                None => p,
            }
        })
        .collect()
}

/// The `public` / `static` vars a script declares.
pub fn public_vars(src: &str) -> BTreeSet<String> {
    strip_modifiers(src.trim_start_matches('\u{feff}')).map(|(_, p)| p).unwrap_or_default()
}

/// A script's `public` / `static` vars with a literal value (number, bool, string).
pub fn global_defaults(src: &str) -> std::collections::BTreeMap<String, serde_json::Value> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?m)^[ \t]*(?:(?:public|static)\s+)+var\s+(\w+)\s*(?::\s*[\w<>.]+)?\s*=\s*(true|false|-?\d+(?:\.\d+)?|"[^"\n]*"|'[^'\n]*')\s*;"#).unwrap()
    });
    let mut out = std::collections::BTreeMap::new();
    for c in RE.captures_iter(src) {
        let v = &c[2];
        let val = match v {
            "true" => serde_json::Value::Bool(true),
            "false" => serde_json::Value::Bool(false),
            _ if v.starts_with('"') || v.starts_with('\'') => serde_json::Value::String(v[1..v.len() - 1].to_owned()),
            _ => serde_json::from_str(v).unwrap_or(serde_json::Value::Null),
        };
        out.insert(c[1].to_owned(), val);
    }
    out
}

/// `songs/NULL/scripts/events.hx` → `CneHx_songs_NULL_scripts_events`.
pub fn class_name(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let mut s = String::from("CneHx_");
    for c in stem.chars() {
        s.push(if c.is_ascii_alphanumeric() { c } else { '_' });
    }
    s
}

/// The Haxe class for a Codename `.hx` script. `publics`: every `public` /
/// `static` var of the mod's scripts; `scope` / `target`: `song` and song
/// ids (comma-separated), or `stage` and its id.
#[cfg(test)]
pub fn wrap(src: &str, file: &str, scope: &str, target: &str, publics: &BTreeSet<String>, stage_names: &BTreeSet<String>) -> Result<Wrapped, String> {
    wrap_with(src, file, scope, target, publics, &Default::default(), stage_names)
}

/// [`wrap`], with the mod's shared functions (`public function`, by
/// parameter count): a script calling one it doesn't have calls the one
/// that has it (`cneCallPub`).
pub fn wrap_with(
    src: &str,
    file: &str,
    scope: &str,
    target: &str,
    publics: &BTreeSet<String>,
    pub_funcs: &std::collections::BTreeMap<String, usize>,
    stage_names: &BTreeSet<String>,
) -> Result<Wrapped, String> {
    let (src, own_publics) = strip_modifiers(src.trim_start_matches('\u{feff}'))?;
    let src = flxg_shims(&src);
    let src = src.as_str();
    let toks = lex(src)?;
    let items = split(&toks);

    // Its own functions and private vars: `hx_<name>`.
    let mut names: HashSet<String> = HashSet::new();
    for it in &items {
        match it {
            Item::Func(n, ..) => {
                names.insert(n.clone());
            }
            Item::Var(n, _) if !own_publics.contains(n) => {
                names.insert(n.clone());
            }
            _ => {}
        }
    }
    // Names it sets without declaring them (Codename makes them the script's own).
    let mut undeclared = BTreeSet::new();
    for (k, t) in toks.iter().enumerate() {
        let Some(n) = ident(t) else { continue };
        let after_dot = k > 0 && (is(&toks[k - 1], ".") || is(&toks[k - 1], "?."));
        let assigned = toks.get(k + 1).is_some_and(|u| ["=", "+=", "-=", "*=", "/=", "%="].iter().any(|o| is(u, o)));
        if assigned
            && !after_dot
            && !names.contains(n)
            && !publics.contains(n)
            && !own_publics.contains(n)
            && !SUPPORTED.contains(&n)
            && !KEYWORDS.contains(&n)
            && !SHIMS.iter().any(|(a, _)| *a == n)
            // A capitalised name is a class, unless it's all capitals (`WHITE_FADE = true`).
            && (!n.starts_with(|c: char| c.is_ascii_uppercase()) || !n.contains(|c: char| c.is_ascii_lowercase()))
        {
            undeclared.insert(n.to_owned());
        }
    }
    names.extend(undeclared.iter().cloned());
    let shared = |n: &str| !names.contains(n) && (publics.contains(n) || own_publics.contains(n));
    let pub_fn = |n: &str| !names.contains(n) && !shared(n) && pub_funcs.contains_key(n);
    // A stage script's sprites, by their XML `name` (Codename sets them as the script's vars).
    let staged = |n: &str| !names.contains(n) && !shared(n) && stage_names.contains(n);
    let rename = |n: &str| -> Option<String> {
        if names.contains(n) {
            Some(format!("hx_{n}"))
        } else if shared(n) {
            Some(format!("cnepub_{n}"))
        } else if staged(n) {
            Some(format!("cnestage_{n}"))
        } else if pub_fn(n) {
            Some(format!("cnepubfn_{n}"))
        } else {
            SHIMS.iter().find(|(a, _)| *a == n).map(|(_, b)| (*b).to_owned())
        }
    };
    // The shared vars and stage sprites it names.
    let mut used_publics = BTreeSet::new();
    let mut used_staged = BTreeSet::new();
    let mut used_fns = BTreeSet::new();
    for (k, t) in toks.iter().enumerate() {
        if let Some(n) = ident(t) {
            let after_dot = k > 0 && (is(&toks[k - 1], ".") || is(&toks[k - 1], "?."));
            if !after_dot && shared(n) {
                used_publics.insert(n.to_owned());
            }
            if !after_dot && staged(n) {
                used_staged.insert(n.to_owned());
            }
            if !after_dot && pub_fn(n) {
                used_fns.insert(n.to_owned());
            }
        }
    }

    let mut imports: Vec<String> = PRESET.iter().map(|s| (*s).to_owned()).collect();
    let mut fields: Vec<String> = undeclared.iter().map(|n| format!("    var hx_{n};")).collect();
    let mut main = String::new();
    let mut funcs = String::new();
    let mut defined: Vec<(String, usize)> = vec![];
    for it in &items {
        match it {
            Item::Import(p) => {
                // Flixel's classes the engine has; Codename's own are reached by name.
                let last = p.rsplit('.').next().unwrap_or(p);
                let shimmed = SHIMS.iter().any(|(a, _)| *a == last);
                if !shimmed && !p.ends_with('*') && (p.starts_with("flixel.") || p.starts_with("haxe.")) {
                    imports.push(p.clone());
                }
            }
            Item::Var(n, init) => {
                let field = if shared(n) {
                    format!("cnepub_{n}")
                } else {
                    fields.push(format!("    var hx_{n};"));
                    format!("hx_{n}")
                };
                if let Some(r) = init {
                    main.push_str(&format!("        {field} = {};\n", text(src, &toks, r.clone(), &rename)));
                }
            }
            Item::Stmt(r) => {
                main.push_str("        ");
                main.push_str(&text(src, &toks, r.clone(), &rename));
                main.push('\n');
            }
            // HScript keeps a function's last definition.
            Item::Func(n, ..) if items.iter().filter(|x| matches!(x, Item::Func(m, ..) if m == n)).count() > 1 && !std::ptr::eq(it, items.iter().rev().find(|x| matches!(x, Item::Func(m, ..) if m == n)).unwrap()) => {}
            Item::Func(n, r, params) => {
                funcs.push_str("    ");
                funcs.push_str(&text(src, &toks, r.clone(), &rename));
                funcs.push_str("\n\n");
                defined.push((n.clone(), *params));
            }
        }
    }

    let mut w = Wrapped::default();
    let mut adapters = String::new();
    for (name, takes) in &defined {
        if let Some((_, given)) = CALLBACKS.iter().find(|(c, _)| c == name) {
            w.callbacks.insert(name.clone());
            let params: Vec<String> = (0..*given).map(|i| format!("a{i}")).collect();
            let mut args = params.clone();
            args.resize(*takes, "null".into());
            args.truncate(*takes);
            adapters.push_str(&format!("    function cne_{name}({}) {{\n        return hx_{name}({});\n    }}\n\n", params.join(", "), args.join(", ")));
        } else if LATER_CALLBACKS.contains(&name.as_str()) {
            w.later.insert(name.clone());
        }
    }
    // "HScript Call" events: any of its functions, by name, with string args.
    if !defined.is_empty() {
        adapters.push_str("    function cneCall(n, a) {\n        switch (n) {\n");
        for (name, takes) in &defined {
            let args: Vec<String> = (0..*takes).map(|i| format!("a[{i}]")).collect();
            adapters.push_str(&format!("            case {}: return hx_{name}({});\n", quote(name), args.join(", ")));
        }
        adapters.push_str("        }\n        return null;\n    }\n\n");
        let checks: Vec<String> = defined.iter().map(|(n, _)| format!("n == {}", quote(n))).collect();
        adapters.push_str(&format!("    function cneHasFn(n) {{\n        return {};\n    }}\n\n", checks.join(" || ")));
    }
    // Other scripts' shared functions it calls.
    for n in &used_fns {
        let k = pub_funcs.get(n).copied().unwrap_or(0);
        let params: Vec<String> = (0..k).map(|i| format!("a{i}")).collect();
        adapters.push_str(&format!("    function cnepubfn_{n}({}) {{\n        return cneCallPub({}, [{}]);\n    }}\n\n", params.join(", "), quote(n), params.join(", ")));
    }
    let mut props = String::new();
    for n in &used_publics {
        let q = quote(n);
        props.push_str(&format!(
            "    var cnepub_{n}(get, set);\n    function get_cnepub_{n}() return cneGetPub({q});\n    function set_cnepub_{n}(v) return cneSetPub({q}, v);\n\n"
        ));
    }
    for n in &used_staged {
        props.push_str(&format!("    var cnestage_{n}(get, never);\n    function get_cnestage_{n}() return cneStageProp({});\n\n", quote(n)));
    }

    let class = class_name(file);
    let mut out = String::new();
    let mut seen = HashSet::new();
    for i in imports {
        let last = i.rsplit('.').next().unwrap_or(&i).to_owned();
        if seen.insert(last) {
            out.push_str(&format!("import {i};\n"));
        }
    }
    out.push_str(&format!("\nclass {class} extends CodenameScript {{\n"));
    for f in &fields {
        out.push_str(f);
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&props);
    out.push_str(&format!(
        "    function new() {{\n        super({}, {}, {});\n    }}\n\n    function cneMain() {{\n{main}    }}\n\n",
        quote(&format!("codename-hx:{file}")),
        quote(scope),
        quote(target)
    ));
    out.push_str(&funcs);
    out.push_str(&adapters);
    out.push_str("}\n");
    w.haxe = out;
    Ok(w)
}

/// What a translated script names that the Codename layer doesn't have:
/// `self.x` it doesn't define and classes (`X::`) the engine lacks.
pub fn unsupported(tape: &str, class: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let b = tape.as_bytes();
    let word = |mut i: usize| {
        let s = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        (&tape[s..i], i)
    };
    let mut i = 0;
    while i < b.len() {
        let boundary = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'.');
        if boundary && b[i..].starts_with(b"self.") {
            let (w, end) = word(i + 5);
            if !(w.is_empty() || w.starts_with("hx_") || w.starts_with("cnepub_") || w.starts_with("cnepubfn_") || w.starts_with("get_cnepub_") || w.starts_with("set_cnepub_") || w.starts_with("cnestage_") || w.starts_with("get_cnestage_") || SUPPORTED.contains(&w)) {
                out.insert(w.to_owned());
            }
            i = end;
            continue;
        }
        if boundary && b[i].is_ascii_uppercase() {
            let (w, end) = word(i);
            if tape[end..].starts_with("::") && w != class && !SUPPORTED_CLASSES.contains(&w) {
                out.insert(w.to_owned());
            }
            i = end.max(i + 1);
            continue;
        }
        i += 1;
    }
    out
}

/// A sprite's own members: inside a script's class they stay the class's.
const SPRITE_MEMBERS: &[&str] = &[
    "x", "y", "width", "height", "alpha", "angle", "scale", "camera", "cameras", "visible", "members", "add", "insert", "remove", "kill", "revive",
    "destroy", "update", "draw", "offset", "origin", "color", "flipX", "flipY", "antialiasing", "frames", "animation", "setPosition", "loadGraphic",
    "updateHitbox", "makeGraphic", "screenCenter", "exists", "active", "scrollFactor", "graphic", "shader", "blend", "length", "forEach", "clear",
];

/// A script's top-level `class` declarations, cut out: (the rest, [(name, source)]).
fn split_classes(src: &str) -> (String, Vec<(String, String)>) {
    let b = src.as_bytes();
    let (mut rest, mut classes) = (String::new(), vec![]);
    let (mut i, mut last, mut depth) = (0usize, 0usize, 0i32);
    let at_line_start = |i: usize| src[..i].rfind('\n').map_or(&src[..i], |n| &src[n + 1..i]).trim().is_empty();
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = src[i + 2..].find("*/").map_or(b.len(), |e| i + 2 + e + 2);
                continue;
            }
            q @ (b'"' | b'\'') => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
                continue;
            }
            b'{' => depth += 1,
            b'}' => depth -= 1,
            b'c' if depth == 0 && src[i..].starts_with("class ") && at_line_start(i) => {
                // Through the brace that closes it.
                let Some(open) = src[i..].find('{').map(|o| i + o) else { break };
                let (mut j, mut d) = (open, 0i32);
                while j < b.len() {
                    match b[j] {
                        b'/' if b.get(j + 1) == Some(&b'/') => {
                            while j < b.len() && b[j] != b'\n' {
                                j += 1;
                            }
                            continue;
                        }
                        q @ (b'"' | b'\'') => {
                            j += 1;
                            while j < b.len() && b[j] != q {
                                j += if b[j] == b'\\' { 2 } else { 1 };
                            }
                        }
                        b'{' => d += 1,
                        b'}' => {
                            d -= 1;
                            if d == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                let end = (j + 1).min(b.len());
                let name: String = src[i + 6..].trim_start().chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                rest.push_str(&src[last..i]);
                classes.push((name, src[i..end].to_owned()));
                // Keep the line count for error messages.
                rest.push_str(&"\n".repeat(src[i..end].matches('\n').count()));
                i = end;
                last = end;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    rest.push_str(&src[last.min(b.len())..]);
    (rest, classes)
}

/// A script's own class in Haxe for hx2tape: Codename's PlayState names in
/// it are reached through a CodenameScript (`CodenameScript.cneCur()`).
fn class_haxe(src: &str, classes: &[String]) -> Result<String, String> {
    let src = flxg_shims(src);
    let toks = lex(&src)?;
    let raw = |k: usize| toks.get(k).map_or("", |t| &src[t.start..t.end]);
    let mut own: HashSet<String> = HashSet::new();
    let mut in_params = 0i32;
    for k in 0..toks.len() {
        let r = raw(k);
        if ["var", "final", "function"].contains(&r) {
            if let Some(n) = toks.get(k + 1).and_then(ident) {
                own.insert(n.to_owned());
            }
            if r == "function" {
                in_params = -1;
            }
        }
        // A function's parameters, typed or not.
        if in_params == -1 && r == "(" {
            in_params = 1;
            continue;
        }
        if in_params > 0 {
            match r {
                "(" => in_params += 1,
                ")" => in_params -= 1,
                _ => {
                    if let Some(n) = ident(&toks[k]) {
                        let prev = raw(k.wrapping_sub(1));
                        if prev == "(" || prev == "," || prev == "?" {
                            own.insert(n.to_owned());
                        }
                    }
                }
            }
        }
        if toks.get(k + 1).is_some_and(|t| is(t, ":")) && raw(k.wrapping_sub(1)) != "case" {
            if let Some(n) = ident(&toks[k]) {
                if raw(k.wrapping_sub(1)) == "var" || raw(k.wrapping_sub(1)) == "?" || raw(k.wrapping_sub(1)) == "(" || raw(k.wrapping_sub(1)) == "," {
                    own.insert(n.to_owned());
                }
            }
        }
    }
    let shim_targets: HashSet<&str> = FLXG_SHIMS.iter().map(|(_, b)| *b).filter(|b| !b.contains('.')).collect();
    let rename = |n: &str| -> Option<String> {
        if own.contains(n) || classes.iter().any(|c| c == n) || SPRITE_MEMBERS.contains(&n) {
            None
        } else if SUPPORTED.contains(&n) || shim_targets.contains(n) {
            Some(format!("CodenameScript.cneCur().{n}"))
        } else {
            None
        }
    };
    Ok(text(&src, &toks, 0..toks.len(), &rename))
}

/// The translated class with each `hx_` function that names something the
/// layer lacks emptied (it returns `none`), and those functions with what they
/// use ("name (X, Y)").
fn switch_off_functions(tape: &str, class: &str, classes: &[String]) -> (String, Vec<String>) {
    let lines: Vec<&str> = tape.lines().collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut off = vec![];
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        let name = l.strip_prefix("    fn hx_").map(|r| r.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect::<String>());
        if let (Some(name), true) = (name, l.trim_end().ends_with('{')) {
            if let Some(len) = lines[i + 1..].iter().position(|x| *x == "    }") {
                let body = lines[i + 1..i + 1 + len].join("\n");
                let mut missing = unsupported(&body, class);
                missing.retain(|m| !classes.contains(m));
                if !missing.is_empty() {
                    let list = missing.into_iter().collect::<Vec<_>>().join(", ");
                    out.push(format!("    // Off: uses {list}, which RM Engine's Codename layer doesn't have yet."));
                    out.push(l.to_owned());
                    out.push("        return none;".into());
                    out.push("    }".into());
                    off.push(format!("{name} ({list})"));
                    i += len + 2;
                    continue;
                }
            }
        }
        out.push(l.to_owned());
        i += 1;
    }
    let mut s = out.join("\n");
    if tape.ends_with('\n') {
        s.push('\n');
    }
    (s, off)
}

/// A script to translate: its path in the mod, and where it's on.
pub struct Script {
    pub rel: String,
    pub scope: &'static str,
    pub target: String,
    /// A stage script's sprites by name (from the stage's XML).
    pub stage_names: BTreeSet<String>,
}

/// Translate the scripts into `scripts/codename/`; returns (translated, on).
pub fn convert(ctx: &mut Ctx, scripts: &[Script]) -> (usize, usize) {
    let read = |p: &Path| fs::read(p).map(|b| pack_script(p, String::from_utf8_lossy(&b).into_owned()));
    // Scripts `importScript` brings in (`data/scripts/x`): on once a script
    // that's on imports them (scope `import`).
    let mut scripts: Vec<Script> = scripts.iter().map(|s| Script { rel: s.rel.clone(), scope: s.scope, target: s.target.clone(), stage_names: s.stage_names.clone() }).collect();
    let mut k = 0;
    while k < scripts.len() {
        if let Ok(t) = read(&ctx.src.join(&scripts[k].rel)) {
            for path in imported_scripts(&t) {
                let found = ["hx", "hscript", "hxs", "hsc"].iter().map(|e| format!("{path}.{e}")).find(|r| ctx.src.join(r).is_file());
                if let Some(rel) = found {
                    if !scripts.iter().any(|s| s.rel.eq_ignore_ascii_case(&rel)) {
                        scripts.push(Script { rel, scope: "import", target: String::new(), stage_names: Default::default() });
                    }
                }
            }
        }
        k += 1;
    }
    let scripts = &scripts;
    // Every shared var and function, from every script (Codename shares them all).
    let mut publics = BTreeSet::new();
    let mut pub_funcs = std::collections::BTreeMap::new();
    for s in scripts {
        if let Ok(t) = read(&ctx.src.join(&s.rel)) {
            publics.extend(public_vars(&t));
            pub_funcs.extend(public_funcs(&t));
        }
    }
    // The global script's shared vars: it isn't run yet, but its literal defaults are
    // (`public static var isAMD:Bool = false;`), so scripts reading them work.
    if let Ok(t) = read(&ctx.src.join("data/global.hx")) {
        let defaults = global_defaults(&t);
        publics.extend(defaults.keys().cloned());
        if !defaults.is_empty() {
            let json = serde_json::Value::Object(defaults.into_iter().collect());
            let _ = write_text(&ctx.out.join("data/codename/globals.json"), &json.to_string());
        }
    }
    let (mut done, mut on) = (0, 0);
    for s in scripts {
        let rel = &s.rel;
        let text = match read(&ctx.src.join(rel)) {
            Ok(t) => t,
            Err(e) => {
                ctx.note("Scripts", format!("{rel}: {e}"));
                continue;
            }
        };
        let class = class_name(rel);
        // Classes the script declares (a sprite of its own, a helper): beside its class.
        let (text, own_classes) = split_classes(&text);
        let class_names: Vec<String> = own_classes.iter().map(|(n, _)| n.clone()).collect();
        let tape = wrap_with(&text, rel, s.scope, &s.target, &publics, &pub_funcs, &s.stage_names)
            .and_then(|mut w| {
                for (_, c) in &own_classes {
                    w.haxe.push('\n');
                    w.haxe.push_str(&class_haxe(c, &class_names)?);
                    w.haxe.push('\n');
                }
                Ok(w)
            })
            .and_then(|w| hx2tape::translate(&w.haxe, rel).map(|t| (t, w)));
        let (t, w) = match tape {
            Ok(x) => x,
            Err(e) => {
                ctx.note("Scripts", format!("{rel}: not translated: {}", e.lines().take(6).collect::<Vec<_>>().join(" / ")));
                continue;
            }
        };
        // What the script's own class uses (its classes' fields aside).
        let split_at = class_names.iter().filter_map(|c| t.find(&format!("\nclass {c}"))).min().unwrap_or(t.len());
        let (main_part, classes_part) = t.split_at(split_at);
        // A function using something the layer lacks is switched off on its own.
        let (main_part, fn_off) = switch_off_functions(main_part, &class, &class_names);
        let t = format!("{main_part}{classes_part}");
        let mut missing = unsupported(&main_part, &class);
        missing.retain(|m| !class_names.contains(m));
        // hx2tape's header is about the game's own scripts.
        let body: String = t.lines().skip_while(|l| l.starts_with("// ")).collect::<Vec<_>>().join("\n");
        let mut head = format!("// {rel} in Mixtape, translated by RM Engine from the Codename Engine mod's HScript.\n// Edit freely. Codename's PlayState names (`camFollow`, `strumLines`, ...) are the engine's CodenameScript.\n");
        let mut body = body;
        if !missing.is_empty() {
            let list = missing.iter().cloned().collect::<Vec<_>>().join(", ");
            head.push_str(&format!("// Off: it uses {list}, which RM Engine's Codename layer doesn't have yet.\n// (Delete `cneSupported` below to try it anyway.)\n"));
            // Switched off in the class itself.
            let decl = format!("class {class}: CodenameScript {{");
            body = body.replacen(&decl, &format!("{decl}\n    fn cneSupported(&mut self) {{ false }}\n"), 1);
        }
        let out = ctx.out.join("scripts/codename").join(format!("{rel}.tape"));
        if let Err(e) = write_text(&out, &format!("{head}{body}\n")) {
            ctx.note("Scripts", format!("{rel}: {e}"));
            continue;
        }
        done += 1;
        let mut line = format!("{rel}: translated{}", if s.scope == "import" { " (runs where importScript brings it in)" } else { "" });
        if missing.is_empty() {
            on += 1;
            if !w.callbacks.is_empty() {
                line.push_str(&format!("; runs {}", w.callbacks.iter().cloned().collect::<Vec<_>>().join(", ")));
            }
        } else {
            line.push_str(&format!(", but off: uses {}", missing.iter().cloned().collect::<Vec<_>>().join(", ")));
        }
        if !fn_off.is_empty() {
            line.push_str(&format!("; functions off: {}", fn_off.join("; ")));
        }
        if !w.later.is_empty() {
            line.push_str(&format!("; callbacks not run yet: {}", w.later.iter().cloned().collect::<Vec<_>>().join(", ")));
        }
        ctx.note("Scripts", line);
    }
    (done, on)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMERA: &str = r#"
import flixel.math.FlxMath;
function onCameraMove(e){
    e.cancel();
}
public var offsetPlayer:Array<Float> = [500, 310, 10, 2, 1.4];
public var angleMoveSpeed = 0.02;
var speedLerp:Float = 0.04;
function update(elapsed){
    if (curCameraTarget != null && curCameraTarget == 1) {
        if (scaleStuff) defaultCamZoom = offsetPlayer[4];
        camFollow.setPosition(offsetPlayer[0], offsetPlayer[1]);
        switch(strumLines.members[1].characters[0].animation.curAnim.name) {
            case "singLEFT":
                camGame.angle = lerp(camGame.angle, -offsetPlayer[3], angleMoveSpeed);
                camFollow.x = camFollow.x - offsetPlayer[2];
        }
    }
    camGame.followLerp = speedLerp;
}
"#;

    #[test]
    fn wraps_a_codename_script() {
        let publics: BTreeSet<String> = ["offsetPlayer", "angleMoveSpeed", "scaleStuff"].iter().map(|s| s.to_string()).collect();
        let w = wrap(CAMERA, "songs/NULL/scripts/cameraMovements.hx", "song", "null", &publics, &BTreeSet::new()).unwrap();
        let h = &w.haxe;
        assert!(h.contains("class CneHx_songs_NULL_scripts_cameraMovements extends CodenameScript"), "{h}");
        assert!(h.contains("cnepub_offsetPlayer = [500, 310, 10, 2, 1.4];"), "{h}");
        assert!(h.contains("var hx_speedLerp;"), "{h}");
        assert!(h.contains("var cnepub_scaleStuff(get, set);"), "{h}");
        assert!(h.contains("function cne_update(a0) {\n        return hx_update(a0);"), "{h}");
        assert!(h.contains("function cne_onCameraMove(a0)"), "{h}");
        assert!(!h.contains("public"), "{h}");
        assert_eq!(w.callbacks.iter().map(String::as_str).collect::<Vec<_>>(), ["onCameraMove", "update"]);
        let tape = hx2tape::translate(h, "cameraMovements.hx").unwrap_or_else(|e| panic!("{e}\n{h}"));
        assert!(unsupported(&tape, "CneHx_songs_NULL_scripts_cameraMovements").is_empty(), "{:?}\n{tape}", unsupported(&tape, "CneHx_songs_NULL_scripts_cameraMovements"));
    }

    #[test]
    fn base_and_translated_scripts_load() {
        let mut interp = funkin_script::Interp::new();
        interp.load_tape(include_str!("CodenameScript.tape"), "engine/CodenameScript.tape").unwrap_or_else(|e| panic!("{e}"));
        let publics: BTreeSet<String> = ["offsetPlayer", "angleMoveSpeed", "scaleStuff"].iter().map(|s| s.to_string()).collect();
        let w = wrap(CAMERA, "songs/NULL/scripts/cameraMovements.hx", "song", "null", &publics, &BTreeSet::new()).unwrap();
        let tape = hx2tape::translate(&w.haxe, "cameraMovements.hx").unwrap();
        interp.load_tape(&tape, "cameraMovements.hx.tape").unwrap_or_else(|e| panic!("{e}\n{tape}"));
    }

    #[test]
    fn unsupported_names_switch_a_script_off() {
        let src = "var s = new CustomShader('death');\nfunction create() { remove(boyfriend); camGame.width = 800; FlxG.game.addShader(s); bar = new FlxText(); }\nfunction update(e) { songScore += 1; new Character(0, 0, 'bf'); }\n";
        let w = wrap(src, "data/stages/x.hx", "stage", "x", &BTreeSet::new(), &BTreeSet::new()).unwrap();
        let tape = hx2tape::translate(&w.haxe, "x.hx").unwrap();
        let missing = unsupported(&tape, "CneHx_data_stages_x");
        assert!(missing.contains("Character"), "{missing:?}\n{tape}");
        // Shimmed classes, PlayState's names and the script's own undeclared vars are all fine.
        for ok in ["CustomShader", "CneShader", "remove", "boyfriend", "camGame", "cneGame", "FlxText", "bar"] {
            assert!(!missing.contains(ok), "{ok}: {missing:?}\n{tape}");
        }
        assert!(tape.contains("CneShader::new") && tape.contains("self.cneGame.addShader") && tape.contains("self.hx_bar"), "{tape}");
    }

    /// `CNE_DUMP=<file.hx> cargo test --release -p rm-engine dump_wrapped -- --ignored --nocapture`:
    /// the Haxe class a script is wrapped into, and hx2tape's answer.
    #[test]
    #[ignore]
    fn dump_wrapped() {
        let Ok(path) = std::env::var("CNE_DUMP") else { return };
        let src = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
        let w = wrap(&src, "dump.hx", "song", "x", &BTreeSet::new(), &BTreeSet::new()).unwrap();
        for (i, l) in w.haxe.lines().enumerate() {
            println!("{:4} {l}", i + 1);
        }
        println!("{:?}", hx2tape::translate(&w.haxe, "dump.hx").err());
    }

    #[test]
    fn expression_bodied_functions_and_stage_sprites() {
        let src = "public function intro() FlxTween.tween(bg, {alpha: 0}, 0.7);\nfunction typed():Map<String, Int> { return null; }\nfunction postCreate() bg.color = 0xFF000000;\nfunction onDadHit() if (bg.visible) {\n  bg.alpha = 1;\n}\nfunction stepHit() bg.x = 1;\n";
        let names: BTreeSet<String> = ["bg".to_owned()].into_iter().collect();
        let w = wrap(src, "data/stages/x.hx", "stage", "x", &BTreeSet::new(), &names).unwrap();
        let tape = hx2tape::translate(&w.haxe, "x.hx").unwrap_or_else(|e| panic!("{e}\n{}", w.haxe));
        assert!(tape.contains("cneStageProp(\"bg\")") && tape.contains("self.cnestage_bg"), "{tape}");
        assert!(unsupported(&tape, "CneHx_data_stages_x").is_empty(), "{tape}");
        assert!(w.callbacks.contains("postCreate") && w.callbacks.contains("onDadHit") && w.callbacks.contains("stepHit"), "{:?}", w.callbacks);
    }

    #[test]
    fn global_literal_defaults() {
        let d = global_defaults("public static var isAMD:Bool = false;\nstatic var n = 3;\npublic var s:String = 'hi';\npublic var x = foo();\n");
        assert_eq!(serde_json::to_string(&d).unwrap(), r#"{"isAMD":false,"n":3,"s":"hi"}"#);
    }

    #[test]
    fn public_vars_are_found() {
        let p = public_vars("public var a = 1, b;\nstatic var c:Int = 2;\nvar d = 3;\nfunction f() { var e = 1; }\npublic function g() {}\n");
        assert_eq!(p.into_iter().collect::<Vec<_>>(), ["a", "b", "c"]);
    }
}
