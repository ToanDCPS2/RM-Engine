//! lua2tape: Psych Engine Lua scripts → Mixtape (`.tape`) on the Mixtape API.
//!
//! Each Lua script becomes a plain Mixtape API script: its functions are
//! top-level `fn`s, its globals (and top-level locals) top-level `let mut`s,
//! its main chunk `setup()`, run when the script loads as Psych runs it,
//! and each Psych callback it defines an `on` / `after` block calling it
//! with the event's values ([`psych_api::BLOCKS`]). Psych's functions,
//! variables and property paths become Mixtape API code ([`psych_api`]):
//! no Psych or Flixel name is left. Lua's own semantics (tables, `..`, `#`,
//! the `string` / `math` / `table` libraries) that Mixtape has no operation for come from small
//! helpers written into the file, only those it uses. The file is marked
//! `//! loose-conditions` (only `nil` and
//! `false` are false) and `and` / `or` give back values.
//!
//! What isn't translated stops the translation (`goto`, ...) or is listed in
//! [`Translation::unsupported`] and left as a comment: Psych functions with
//! no Mixtape API name yet, multiple return values, varargs.

mod haxe;
pub mod hx_native;
mod lexer;
mod parser;
mod prepare;
mod psych_api;
pub mod vslice;
pub use psych_api::property_path;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use parser::{Block, Expr, Field, FuncBody, Stat};

/// Which Psych script a file is, which decides when it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// `data/<song>/*.lua`: while that song plays.
    Song(String),
    /// `stages/<stage>.lua`: in songs on that stage.
    Stage(String),
    /// `characters/<char>.lua`: in songs with that character.
    Character(String),
    /// `custom_events/<event>.lua` and `custom_notetypes/<type>.lua`: in
    /// the songs whose charts use that event or note type.
    Songs(Vec<String>),
    /// `scripts/*.lua`: in every song.
    Global,
    /// Any other script (`scripts/sub/x.lua`, ...): off until another
    /// script's `addLuaScript` names it.
    Added,
}

impl Scope {
    fn parts(&self) -> (&'static str, String) {
        match self {
            Scope::Song(s) => ("song", s.clone()),
            Scope::Stage(s) => ("stage", s.clone()),
            Scope::Character(s) => ("character", s.clone()),
            Scope::Songs(s) => ("song", s.join(",")),
            Scope::Global => ("global", String::new()),
            Scope::Added => ("added", String::new()),
        }
    }
}

/// A translated script.
#[derive(Debug, Clone)]
pub struct Translation {
    pub tape: String,
    /// Psych functions the script calls, that the engine serves.
    pub api: BTreeSet<String>,
    /// Psych callbacks the script defines.
    pub callbacks: BTreeSet<String>,
    /// What the engine doesn't do yet (Psych functions, Lua features).
    pub unsupported: BTreeSet<String>,
    /// Mistakes of the script's own, which show in the original engine too.
    /// They're kept as they are: only the mod's developer can put them right.
    pub mod_bugs: BTreeSet<String>,
}

/// Mistakes in a script that show in Psych itself.
fn mod_bugs(src: &str) -> BTreeSet<String> {
    // (Without comments and spaces, and with one kind of quote.)
    let code: String = src.lines().map(|l| l.split("--").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    let code: String = code.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '"' { '\'' } else { c }).collect();
    let mut out = BTreeSet::new();
    // An icon that follows the health bar sideways, at a fixed height near the
    // top: right with Downscroll on, adrift from the bar with it off.
    if !code.to_ascii_lowercase().contains("downscroll") {
        for icon in ["iconP1", "iconP2"] {
            for (at, _) in code.match_indices(&format!(".x',getProperty('{icon}.x')")) {
                let Some(tag) = code[..at].rsplit_once("setProperty('").map(|t| t.1).filter(|t| !t.contains('\'')) else { continue };
                let set = format!("setProperty('{tag}.y',");
                let mut heights = code.match_indices(&set).map(|(i, _)| code[i + set.len()..].split(')').next().and_then(|v| v.parse::<f64>().ok()));
                if let (Some(Some(y)), None) = (heights.next(), heights.next()) {
                    if (-150.0..=200.0).contains(&y) {
                        out.insert(format!("the icon \"{tag}\" is always {y} pixels from the top, which only suits Downscroll: with it off, the icon isn't on the health bar"));
                    }
                }
            }
        }
    }
    out
}

/// A note type whose script takes the opponent's notes out of the game, hides
/// them, and lets them drift away from the receptors by how long ago they were
/// hit. The engine does that itself (`note.flies_out`), so the script becomes
/// the few lines that ask for it.
fn fly_out_notes(src: &str) -> Option<String> {
    let code: String = src.chars().filter(|c| !c.is_whitespace()).map(|c| if c == '"' { '\'' } else { c }).collect();
    let has = |s: &str| code.contains(s);
    let away = has("getSongPosition()-") && has("'strumTime')") && !has("'strumTime')-getSongPosition()");
    if !(has("functiononSpawnNote(") && has("game.notes.remove(note") && has("note.visible=false;") && has(").insert(") && has("'visible',true)") && away) {
        return None;
    }
    let kind = code.split("noteType=='").nth(1)?.split('\'').next().filter(|k| !k.is_empty())?;
    Some(format!(
        "function onCreate()\n    for i = 0, getProperty('unspawnNotes.length') - 1 do\n        if getPropertyFromGroup('unspawnNotes', i, 'noteType') == '{kind}' and not getPropertyFromGroup('unspawnNotes', i, 'mustPress') then\n            setPropertyFromGroup('unspawnNotes', i, 'fliesOut', true)\n        end\n    end\nend\n"
    ))
}

/// Psych callbacks the engine calls, with the arguments Psych passes.
pub const CALLBACKS: &[(&str, &[&str])] = &[
    ("onCreate", &[]),
    ("onCreatePost", &[]),
    ("onUpdate", &["elapsed"]),
    ("onUpdatePost", &["elapsed"]),
    ("onBeatHit", &[]),
    ("onStepHit", &[]),
    ("onSectionHit", &[]),
    ("onSongStart", &[]),
    ("onEndSong", &[]),
    ("onStartCountdown", &[]),
    ("onCountdownStarted", &[]),
    ("onCountdownTick", &["counter"]),
    ("onEvent", &["name", "value1", "value2", "strumTime"]),
    ("onEventPushed", &["name", "value1", "value2", "strumTime"]),
    ("goodNoteHit", &["membersIndex", "noteData", "noteType", "isSustainNote"]),
    ("goodNoteHitPre", &["membersIndex", "noteData", "noteType", "isSustainNote"]),
    ("opponentNoteHit", &["membersIndex", "noteData", "noteType", "isSustainNote"]),
    ("opponentNoteHitPre", &["membersIndex", "noteData", "noteType", "isSustainNote"]),
    ("noteMiss", &["membersIndex", "noteData", "noteType", "isSustainNote"]),
    ("noteMissPress", &["direction"]),
    ("onGhostTap", &["direction"]),
    ("onKeyPress", &["key"]),
    ("onKeyRelease", &["key"]),
    ("onPause", &[]),
    ("onResume", &[]),
    ("onGameOver", &[]),
    ("onGameOverStart", &[]),
    ("onGameOverConfirm", &["retry"]),
    ("onTimerCompleted", &["tag", "loops", "loopsLeft"]),
    ("onTweenCompleted", &["tag", "vars"]),
    ("onSoundFinished", &["tag"]),
    ("onMoveCamera", &["focus"]),
    ("onRecalculateRating", &[]),
    ("onDestroy", &[]),
    ("onVideoFinished", &["tag"]),
    ("onSpawnNote", &["membersIndex", "noteData", "noteType", "isSustainNote", "strumTime"]),
    ("onCustomSubstateCreate", &["name"]),
    ("onCustomSubstateCreatePost", &["name"]),
    ("onCustomSubstateUpdate", &["name", "elapsed"]),
    ("onCustomSubstateUpdatePost", &["name", "elapsed"]),
    ("onCustomSubstateDestroy", &["name"]),
];

/// Psych 1.0.4's functions, for a script that asks whether one is there
/// (`if cancelTween then`): it always is.
const PSYCH_FUNCS: &[&str] = &[
    "FlxColor", "addAnimation", "addAnimationByIndices", "addAnimationByIndicesLoop", "addAnimationByPrefix",
    "addAnimationBySymbol", "addAnimationBySymbolIndices", "addCameraFollowPoint", "addCameraScroll",
    "addCharacterToList", "addHScript", "addHaxeLibrary", "addHealth", "addHits", "addInstance", "addLuaScript",
    "addLuaSprite", "addLuaText", "addMisses", "addOffset", "addScore", "addToGroup", "anyGamepadJustPressed",
    "anyGamepadPressed", "anyGamepadReleased", "callMethod", "callMethodFromClass", "callOnHScript", "callOnLuas",
    "callOnScripts", "callScript", "cameraFade", "cameraFlash", "cameraSetTarget", "cameraShake", "cancelTimer",
    "cancelTween", "characterDance", "characterPlayAnim", "checkFileExists", "close", "createInstance",
    "debugPrint", "deleteFile", "directoryFileList", "doTweenAlpha", "doTweenAngle", "doTweenColor", "doTweenX",
    "doTweenY", "doTweenZoom", "endSong", "eraseSaveData", "exitSong", "flushSaveData", "gamepadAnalogX",
    "gamepadAnalogY", "gamepadJustPressed", "gamepadPressed", "gamepadReleased", "getCharacterX", "getCharacterY",
    "getColorFromHex", "getColorFromName", "getColorFromString", "getDataFromSave", "getGraphicMidpointX",
    "getGraphicMidpointY", "getHealth", "getMidpointX", "getMidpointY", "getModSetting", "getMouseX", "getMouseY",
    "getObjectOrder", "getPixelColor", "getProperty", "getPropertyFromClass", "getPropertyFromGroup",
    "getPropertyLuaSprite", "getRandomBool", "getRandomFloat", "getRandomInt", "getRunningScripts",
    "getScreenPositionX", "getScreenPositionY", "getShaderBool", "getShaderBoolArray", "getShaderFloat",
    "getShaderFloatArray", "getShaderInt", "getShaderIntArray", "getSongPosition", "getSoundPitch",
    "getSoundTime", "getSoundVolume", "getTextFont", "getTextFromFile", "getTextSize", "getTextString",
    "getTextWidth", "getVar", "initLuaShader", "initSaveData", "instanceArg", "isRunning", "keyJustPressed",
    "keyPressed", "keyReleased", "keyboardJustPressed", "keyboardPressed", "keyboardReleased", "loadAnimateAtlas",
    "loadFrames", "loadGraphic", "loadMultipleFrames", "loadSong", "luaSoundExists",
    "luaSpriteAddAnimationByIndices", "luaSpriteAddAnimationByPrefix", "luaSpriteExists", "luaSpriteMakeGraphic",
    "luaSpritePlayAnimation", "luaTextExists", "makeAnimatedLuaSprite", "makeFlxAnimateSprite", "makeGraphic",
    "makeLuaSprite", "makeLuaText", "mouseClicked", "mousePressed", "mouseReleased", "musicFadeIn",
    "musicFadeOut", "noteTweenAlpha", "noteTweenAngle", "noteTweenDirection", "noteTweenX", "noteTweenY",
    "objectPlayAnimation", "objectsOverlap", "pauseSound", "playAnim", "playMusic", "playSound", "precacheImage",
    "precacheMusic", "precacheSound", "removeFromGroup", "removeHScript", "removeLuaScript", "removeLuaSprite",
    "removeLuaText", "removeSpriteShader", "restartSong", "resumeSound", "runHaxeCode", "runHaxeFunction",
    "runTimer", "saveFile", "scaleLuaSprite", "scaleObject", "screenCenter", "setBlendMode",
    "setCameraFollowPoint", "setCameraScroll", "setCharacterX", "setCharacterY", "setDataFromSave",
    "setGraphicSize", "setHealth", "setHealthBarColors", "setHits", "setLuaSpriteCamera",
    "setLuaSpriteScrollFactor", "setMisses", "setObjectCamera", "setObjectOrder", "setOnHScript", "setOnLuas",
    "setOnScripts", "setProperty", "setPropertyFromClass", "setPropertyFromGroup", "setPropertyLuaSprite",
    "setRatingFC", "setRatingName", "setRatingPercent", "setScore", "setScrollFactor", "setShaderBool",
    "setShaderBoolArray", "setShaderFloat", "setShaderFloatArray", "setShaderInt", "setShaderIntArray",
    "setShaderSampler2D", "setSoundPitch", "setSoundTime", "setSoundVolume", "setSpriteShader",
    "setTextAlignment", "setTextAutoSize", "setTextBorder", "setTextColor", "setTextFont", "setTextHeight",
    "setTextItalic", "setTextSize", "setTextString", "setTextWidth", "setTimeBarColors", "setVar",
    "soundFadeCancel", "soundFadeIn", "soundFadeOut", "startCountdown", "startDialogue", "startTween",
    "startVideo", "stopSound", "stringEndsWith", "stringSplit", "stringStartsWith", "stringTrim", "triggerEvent",
    "updateHitbox", "updateHitboxFromGroup", "updateScoreText",
];

/// Every variable Psych 1.0.4 sets for Lua scripts (FunkinLua's `set(...)`):
/// one the engine doesn't serve is worth reporting; any other unset global
/// is nil in Psych too.
const PSYCH_ALL_VARS: &[&str] = &[
    "altAnim", "botPlay", "boyfriendName", "bpm", "buildTarget", "cameraZoomOnBeat", "chartPath", "combo", "crochet",
    "curBeat", "curBpm", "curDecBeat", "curDecStep", "curSection", "curStage", "curStep", "currentModDirectory",
    "dadName", "deaths", "defaultBoyfriendX", "defaultBoyfriendY", "defaultGirlfriendX", "defaultGirlfriendY",
    "defaultOpponentStrumX", "defaultOpponentStrumY", "defaultOpponentX", "defaultOpponentY", "defaultPlayerStrumX",
    "defaultPlayerStrumY", "difficulty", "difficultyName", "difficultyNameTranslation", "difficultyPath", "downscroll",
    "flashingLights", "framerate", "gfName", "gfSection", "ghostTapping", "guitarHeroSustains", "hasVocals",
    "healthBarAlpha", "healthGainMult", "healthLossMult", "hideHud", "hits", "inGameOver", "instakillOnMiss",
    "isStoryMode", "loadedSongName", "loadedSongPath", "lowQuality", "luaDebugMode", "luaDeprecatedWarnings",
    "middlescroll", "misses", "modFolder", "mustHitSection", "noResetButton", "noteOffset", "noteSkin",
    "noteSkinPostfix", "playbackRate", "practice", "rating", "ratingFC", "ratingName", "score", "scoreZoom",
    "screenHeight", "screenWidth", "scriptName", "scrollSpeed", "seenCutscene", "shadersEnabled", "songLength",
    "songName", "songPath", "splashAlpha", "splashSkin", "splashSkinPostfix", "startedCountdown", "stepCrochet",
    "timeBarType", "totalNotesHit", "totalPlayed", "version", "week", "weekRaw",
];

/// Mixtape's keywords (and the words it reserves to explain other languages).
const RESERVED: &[&str] = &[
    "let", "mut", "fn", "return", "if", "else", "while", "loop", "for", "in", "break", "continue", "match", "true", "false", "none", "struct", "enum",
    "impl", "self", "Self", "use", "class", "static", "super", "as", "null", "var", "function", "elif", "and", "or", "not", "this", "game", "_",
];

/// Translate a Psych Lua script. `file` is its path in the mod (for
/// messages and the class name).
pub fn translate(src: &str, file: &str, scope: &Scope) -> Result<Translation, String> {
    translate_in(src, file, scope, &std::rc::Rc::new(hx_native::Shared::scan([src])))
}

/// [`translate`], for a script of a mod: `shared` is what the mod's scripts
/// share ([`hx_native::Shared::scan`] of all of them).
pub fn translate_in(src: &str, file: &str, scope: &Scope, shared: &std::rc::Rc<hx_native::Shared>) -> Result<Translation, String> {
    let whole = src.trim_start_matches('\u{feff}');
    let flown = fly_out_notes(whole);
    let src = flown.as_deref().unwrap_or(whole);
    let tokens = lexer::lex(src).map_err(|e| format!("{file}: {e}"))?;
    let mut block = parser::parse(tokens).map_err(|e| format!("{file}: {e}"))?;
    let mut em = Emitter::new(file);
    em.shared = shared.clone();
    em.counts_ratings = ["sicks", "goods", "bads", "shits"].iter().all(|r| whole.contains(&format!("'{r}'")) || whole.contains(&format!("\"{r}\"")));
    if prepare::prepare(&mut block) {
        em.unsupported.insert("Lua `_G` as a value (kept as a table of the script's own)".into());
    }
    em.collect(&block);
    let tape = em.emit_file(&block, scope);
    compiles(file, &tape)?;
    Ok(Translation { tape, api: em.api, callbacks: em.callbacks, unsupported: em.unsupported, mod_bugs: mod_bugs(whole) })
}

/// Check that a translation compiles.
fn compiles(file: &str, tape: &str) -> Result<(), String> {
    // Anything the translator wrote that Mixtape can't compile is a bug here;
    // say so rather than writing a script that won't load.
    let mut vm = mixtape::Vm::new();
    for n in mixtape_api::top_level_names() {
        if vm.builtin(n).is_none() {
            vm.set_builtin(n, mixtape::Value::None);
        }
    }
    vm.compile(file, tape).map_err(|e| {
        let msg = e.to_string();
        let first = msg.lines().next().unwrap_or("").to_owned();
        // The line it stopped at, for the report.
        let at = msg.lines().find(|l| l.trim_start().starts_with("-->")).map(|l| l.trim().to_owned()).unwrap_or_default();
        let line = at.rsplit(':').nth(1).and_then(|n| n.parse::<usize>().ok()).and_then(|n| tape.lines().nth(n - 1)).unwrap_or("").trim().to_owned();
        format!("{file}: the translation doesn't compile (a lua2tape bug): {first} {at} `{line}`")
    })?;
    Ok(())
}

/// Names the Mixtape API and Mixtape give every script: a script's own
/// variable with one of these names gets a `_` so it doesn't hide them.
fn api_names() -> &'static HashSet<String> {
    static N: std::sync::OnceLock<HashSet<String>> = std::sync::OnceLock::new();
    N.get_or_init(|| {
        let mut n: HashSet<String> = mixtape_api::top_level_names().into_iter().map(str::to_owned).collect();
        for b in ["random", "min", "max", "print", "type_of", "math", "or_empty", "abs"] {
            n.insert(b.to_owned());
        }
        n
    })
}

fn mangle(n: &str) -> String {
    if n == "_" {
        return "dummy_".into();
    }
    if RESERVED.contains(&n) || helper(n).is_some() || matches!(n, "setup" | "script_closed" | "global_get" | "global_set" | "match_pattern") || n.ends_with('_') || api_names().contains(n) {
        format!("{n}_")
    } else {
        n.to_owned()
    }
}

fn quote(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            '\r' => o.push_str("\\r"),
            '\0' => o.push_str("\\0"),
            '{' => o.push_str("{{"),
            c if (c as u32) < 0x20 => {}
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn num(n: f64, int: bool) -> String {
    if int && n.fract() == 0.0 && n.abs() < 9e15 {
        format!("{}", n as i64)
    } else if n.is_infinite() {
        if n > 0.0 { "1e308 * 10.0".into() } else { "-1e308 * 10.0".into() }
    } else {
        let s = format!("{n:?}");
        if s.contains('.') || s.contains('e') || s.contains("inf") || s.contains("NaN") { s } else { format!("{s}.0") }
    }
}

/// Behaviour Mixtape has no operation for, as functions the script gets: (name, arity, Mixtape source, helpers it uses).
const HELPERS: &[(&str, usize, &str, &[&str])] = &[
    (
        "text_of",
        1,
        "// A value as text.
fn text_of(v) {
    let t = type_of(v);
    if t == \"float\" {
        if v == v.floor() && v.abs() < 1e15 {
            return \"\" + v.to_int();
        }
        return \"\" + v;
    }
    if t == \"none\" {
        return \"nil\";
    }
    \"\" + v
}",
        &[],
    ),
    (
        "number_of",
        1,
        "// The number in a value, or none.
fn number_of(v) {
    let t = type_of(v);
    if t == \"int\" || t == \"float\" {
        return v;
    }
    if t != \"string\" {
        return none;
    }
    let s = v.trim();
    if s.starts_with(\"0x\") || s.starts_with(\"0X\") {
        let mut n = 0;
        for c in s.slice(2, s.len()).to_lower().chars() {
            let d = \"0123456789abcdef\".find(c);
            if d == none {
                return none;
            }
            n = n * 16 + d;
        }
        return n;
    }
    let i = s.to_int();
    if i != none && !s.contains(\".\") && !s.contains(\"e\") && !s.contains(\"E\") {
        return i;
    }
    s.to_float()
}",
        &[],
    ),
    (
        "kind_of",
        1,
        "// Lua's type.
fn kind_of(v) {
    let t = type_of(v);
    if t == \"int\" || t == \"float\" {
        return \"number\";
    }
    if t == \"none\" {
        return \"nil\";
    }
    if t == \"bool\" {
        return \"boolean\";
    }
    if t == \"map\" || t == \"list\" {
        return \"table\";
    }
    if t == \"fn\" {
        return \"function\";
    }
    if t == \"string\" {
        return \"string\";
    }
    \"userdata\"
}",
        &[],
    ),
    (
        "item",
        2,
        "// t[k], or nil.
fn item(t, k) {
    let ty = type_of(t);
    if ty == \"map\" {
        return t.get(k);
    }
    if ty == \"none\" || ty == \"string\" || ty == \"int\" || ty == \"float\" || ty == \"bool\" || ty == \"fn\" {
        return none;
    }
    if ty == \"list\" {
        return t.get(k.to_int() - 1);
    }
    t[k]
}",
        &[],
    ),
    (
        "set_item",
        3,
        "// t[k] = v (nil removes it).
fn set_item(mut t, k, v) {
    let ty = type_of(t);
    if ty == \"map\" {
        if v == none {
            t.remove(k);
        } else {
            t[k] = v;
        }
        return;
    }
    if ty == \"list\" {
        t[k.to_int() - 1] = v;
        return;
    }
    t[k] = v;
}",
        &[],
    ),
    (
        "count_of",
        1,
        "// #t.
fn count_of(t) {
    let ty = type_of(t);
    if ty == \"string\" || ty == \"list\" {
        return t.len();
    }
    if ty != \"map\" {
        return 0;
    }
    let mut n = 0;
    while t.get(n + 1) != none {
        n += 1;
    }
    n
}",
        &[],
    ),
    (
        "floor_mod",
        2,
        "// a % b, never on the other side of zero from b.
fn floor_mod(a, b) {
    if type_of(a) == \"int\" && type_of(b) == \"int\" {
        let r = a % b;
        if r != 0 && (r < 0) != (b < 0) {
            return r + b;
        }
        return r;
    }
    a - (a * 1.0 / b).floor() * b
}",
        &[],
    ),
    (
        "pairs_of",
        1,
        "// pairs(t): [key, value] pairs.
fn pairs_of(t) {
    let ty = type_of(t);
    if ty == \"none\" {
        return [];
    }
    if ty == \"list\" {
        let mut out = [];
        for (i, v) in t.enumerate() {
            out.push([i + 1, v]);
        }
        return out;
    }
    pairs(t)
}",
        &[],
    ),
    (
        "numbered_items",
        1,
        "// ipairs(t): [index, value] from 1 to the first nil.
fn numbered_items(t) {
    let mut out = [];
    let mut i = 1;
    loop {
        let v = item(t, i);
        if v == none {
            break;
        }
        out.push([i, v]);
        i += 1;
    }
    out
}",
        &["item"],
    ),
    (
        "insert_item",
        3,
        "// table.insert(t, v) / table.insert(t, pos, v).
fn insert_item(t, a, b) {
    let n = count_of(t);
    if b == none {
        set_item(t, n + 1, a);
        return;
    }
    let mut i = n;
    while i >= a {
        set_item(t, i + 1, item(t, i));
        i -= 1;
    }
    set_item(t, a, b);
}",
        &["count_of", "set_item", "item"],
    ),
    (
        "remove_item",
        2,
        "// table.remove(t, pos): the removed value.
fn remove_item(t, pos) {
    let n = count_of(t);
    let mut i = if pos == none { n } else { pos };
    let v = item(t, i);
    while i < n {
        set_item(t, i, item(t, i + 1));
        i += 1;
    }
    if n > 0 {
        set_item(t, n, none);
    }
    v
}",
        &["count_of", "set_item", "item"],
    ),
    (
        "join_items",
        2,
        "// table.concat(t, sep).
fn join_items(t, sep) {
    let mut out = \"\";
    let s = if sep == none { \"\" } else { sep };
    for (i, v) in numbered_items(t) {
        if i > 1 {
            out = out + s;
        }
        out = out + text_of(v);
    }
    out
}",
        &["numbered_items", "text_of"],
    ),
    (
        "text_part",
        3,
        "// string.sub(s, i, j): 1-based, negative from the end.
fn text_part(s, i, j) {
    let s = text_of(s);
    let n = s.len();
    let mut a = if i == none { 1 } else { i.to_int() };
    let mut b = if j == none { -1 } else { j.to_int() };
    if a < 0 {
        a = max(n + a + 1, 1);
    } else if a == 0 {
        a = 1;
    }
    if b < 0 {
        b = n + b + 1;
    } else if b > n {
        b = n;
    }
    if a > b {
        return \"\";
    }
    s.slice(a - 1, b)
}",
        &["text_of"],
    ),
    (
        "text_find",
        4,
        "// string.find(s, text, init): plain text only; the start (1-based) or nil.
fn text_find(s, p, init, plain) {
    let s = text_of(s);
    if plain != true && plain != none {
        let m = match_pattern(s, text_of(p), if init == none { 1 } else { init }, false);
        return if m == none { none } else { m[0] };
    }
    let from = if init == none { 0 } else { max(init.to_int() - 1, 0) };
    if from > s.len() {
        return none;
    }
    if plain == none {
        let m = match_pattern(s, text_of(p), from + 1, false);
        return if m == none { none } else { m[0] };
    }
    let i = s.slice(from, s.len()).find(text_of(p));
    if i == none {
        return none;
    }
    from + i + 1
}",
        &["text_of"],
    ),
    (
        "text_span",
        4,
        "// string.find's results: the start, the end, then any captures.
fn text_span(s, p, init, plain) {
    if plain != true {
        return match_pattern(text_of(s), text_of(p), if init == none { 1 } else { init }, false);
    }
    let at = text_find(s, p, init, true);
    if at == none { none } else { [at, at + text_of(p).len() - 1] }
}",
        &["text_of", "text_find"],
    ),
    (
        "captures_of",
        1,
        "// string.match's results: the captures of a match.
fn captures_of(m) {
    if m == none { none } else { m.slice(2, m.len()) }
}",
        &[],
    ),
    (
        "nth_of",
        2,
        "// One of several results, or none.
fn nth_of(list, i) {
    if list == none || i >= list.len() { none } else { list[i] }
}",
        &[],
    ),
    (
        "text_match",
        3,
        "// string.match(s, pattern, init): the first capture (or the whole match).
fn text_match(s, p, init) {
    let m = match_pattern(text_of(s), text_of(p), if init == none { 1 } else { init }, false);
    if m == none { none } else { m[2] }
}",
        &["text_of"],
    ),
    (
        "text_matches",
        2,
        "// string.gmatch(s, pattern): every match's captures, as lists.
fn text_matches(s, p) {
    let s = text_of(s);
    let p = text_of(p);
    let mut out = [];
    let mut pos = 1;
    let mut last = -1;
    while pos <= s.len() + 1 {
        let m = match_pattern(s, p, pos, true);
        if m != none && m[1] != last {
            out.push(m.slice(2, m.len()));
            pos = m[1] + 1;
            last = m[1];
        } else {
            pos += 1;
        }
    }
    out
}",
        &["text_of"],
    ),
    (
        "text_swap",
        4,
        "// string.gsub(s, pattern, repl, n): repl is text (`%1` for captures),
// a table or a function.
fn text_swap(s, p, r, n) {
    let s = text_of(s);
    let p = text_of(p);
    let anchor = p.starts_with(\"^\");
    let mut out = \"\";
    let mut pos = 1;
    let mut last = -1;
    let mut count = 0;
    while n == none || count < n {
        let m = match_pattern(s, p, pos, true);
        if m != none && m[1] != last {
            count += 1;
            let whole = s.slice(m[0] - 1, m[1]);
            let c = m.slice(2, m.len());
            let mut v = none;
            let t = type_of(r);
            if t == \"string\" || t == \"int\" || t == \"float\" {
                let rs = text_of(r);
                v = \"\";
                let mut i = 0;
                while i < rs.len() {
                    let ch = rs.slice(i, i + 1);
                    if ch == \"%\" && i + 1 < rs.len() {
                        let d = rs.slice(i + 1, i + 2);
                        if d == \"0\" {
                            v += whole;
                        } else if d.to_int() != none {
                            let k = d.to_int() - 1;
                            v += text_of(if k < c.len() { c[k] } else { whole });
                        } else {
                            v += d;
                        }
                        i += 2;
                    } else {
                        v += ch;
                        i += 1;
                    }
                }
            } else if t == \"map\" {
                v = r.get(c[0]);
            } else if t == \"fn\" {
                let a = arity(r);
                let c1 = if c.len() > 1 { c[1] } else { none };
                let c2 = if c.len() > 2 { c[2] } else { none };
                v = if a == 0 { r() } else if a == 1 { r(c[0]) } else if a == 2 { r(c[0], c1) } else { r(c[0], c1, c2) };
            }
            out += if v == none || v == false { whole } else { text_of(v) };
            pos = m[1] + 1;
            last = m[1];
        } else if pos <= s.len() {
            out += s.slice(pos - 1, pos);
            pos += 1;
        } else {
            break;
        }
        if anchor {
            break;
        }
    }
    if pos <= s.len() {
        out += s.slice(pos - 1, s.len());
    }
    out
}",
        &["text_of"],
    ),
    (
        "format_text",
        2,
        "// string.format(fmt, args): %s %d %i %f %.Nf %x %%, with widths.
fn format_text(fmt, args) {
    let mut out = \"\";
    let cs = fmt.chars();
    let mut i = 0;
    let mut n = 0;
    while i < cs.len() {
        let c = cs[i];
        i += 1;
        if c != \"%\" || i >= cs.len() {
            out = out + c;
            continue;
        }
        let mut spec = \"\";
        while i < cs.len() && \"0123456789.-+ #\".contains(cs[i]) {
            spec = spec + cs[i];
            i += 1;
        }
        let k = cs[i];
        i += 1;
        if k == \"%\" {
            out = out + \"%\";
            continue;
        }
        let v = args.get(n);
        n += 1;
        let mut piece = \"\";
        if k == \"d\" || k == \"i\" {
            piece = \"\" + (v * 1.0).floor().to_int();
        } else if k == \"f\" {
            let dot = spec.find(\".\");
            let digits = if dot == none { 6 } else { spec.slice(dot + 1, spec.len()).to_int() };
            let p = 10.0.pow(digits);
            let r = ((v * p).round() / p);
            let mut t = \"\" + r;
            if digits == 0 {
                t = \"\" + r.to_int();
            } else {
                let d = t.find(\".\");
                if d == none {
                    t = t + \".\";
                }
                let have = t.len() - t.find(\".\") - 1;
                t = t + \"0\".repeat(max(digits - have, 0));
            }
            piece = t;
        } else if k == \"x\" || k == \"X\" {
            let mut x = (v * 1.0).floor().to_int();
            let mut h = \"\";
            if x == 0 {
                h = \"0\";
            }
            while x > 0 {
                h = \"0123456789abcdef\".slice(x % 16, x % 16 + 1) + h;
                x = x / 16;
            }
            piece = if k == \"X\" { h.to_upper() } else { h };
        } else {
            piece = text_of(v);
        }
        // The width: spaces, or zeros after the sign; \"-\" fills on the right.
        let mut at = 0;
        while at < spec.len() && \"-+ #0\".contains(spec.slice(at, at + 1)) {
            at += 1;
        }
        let flags = spec.slice(0, at);
        let whole = spec.slice(at, spec.len()).split(\".\").get(0);
        let number = \"dif\".contains(k);
        if number && flags.contains(\"+\") && !piece.starts_with(\"-\") {
            piece = \"+\" + piece;
        }
        let gap = max(if whole == \"\" { 0 } else { whole.to_int() } - piece.len(), 0);
        if flags.contains(\"-\") {
            piece = piece + \" \".repeat(gap);
        } else if flags.contains(\"0\") && k != \"s\" {
            let sign = if number && (piece.starts_with(\"-\") || piece.starts_with(\"+\")) { 1 } else { 0 };
            piece = piece.slice(0, sign) + \"0\".repeat(gap) + piece.slice(sign, piece.len());
        } else {
            piece = \" \".repeat(gap) + piece;
        }
        out = out + piece;
    }
    out
}",
        &["text_of"],
    ),
    (
        "char_code",
        2,
        "// string.byte(s, i) for ASCII text.
fn char_code(s, i) {
    let c = text_part(s, if i == none { 1 } else { i }, if i == none { 1 } else { i });
    let table = \" !\\\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\\\]^_`abcdefghijklmnopqrstuvwxyz{{|}~\";
    let f = table.find(c);
    if f == none { none } else { f + 32 }
}",
        &["text_part"],
    ),
];

fn helper(name: &str) -> Option<&'static (&'static str, usize, &'static str, &'static [&'static str])> {
    HELPERS.iter().chain(psych_api::PSYCH_HELPERS.iter()).find(|h| h.0 == name)
}

/// `local a, b = string.find(...)`: whether a call's results are wanted, and
/// were given, as a list.
#[derive(Clone, Copy, PartialEq)]
enum Several {
    No,
    Asked,
    Given,
}

struct Emitter {
    file: String,
    /// Top-level functions: name → number of parameters.
    funcs: HashMap<String, usize>,
    /// The top-level function being written.
    in_func: String,
    /// The script's globals (and top-level locals).
    globals: BTreeSet<String>,
    /// Local scopes while emitting a function.
    scopes: Vec<HashSet<String>>,
    helpers: BTreeSet<&'static str>,
    api: BTreeSet<String>,
    callbacks: BTreeSet<String>,
    unsupported: BTreeSet<String>,
    several: Several,
    tmp: usize,
    out: String,
    indent: usize,
    /// The script reads or writes `_G[...]`: emit `global_get` / `global_set`.
    uses_g: bool,
    /// Writing code that runs before Psych has made its HUD (a stage's or
    /// global script's `onCreate`): what it adds goes under the HUD.
    before_hud: bool,
    /// The next closure is a Psych callback set at run time: give it this many parameters.
    closure_arity: Option<usize>,
    /// Names holding LuaJIT's `require("ffi")` (or what came of it): native
    /// code the engine never runs, so their calls do nothing.
    native: HashSet<String>,
    /// The script calls Psych's `close()`: its blocks check `script_closed`.
    uses_close: bool,
    /// What each of the script's names always holds (`Kind::Any`: not known).
    kinds: HashMap<String, Kind>,
    /// Names that hold text at times: an event's two values and what's copied from them.
    texts: HashSet<String>,
    /// Names that hold the pieces of a split text.
    split: HashSet<String>,
    /// What the mod's scripts share (what `setVar` names hold), for Haxe.
    shared: std::rc::Rc<hx_native::Shared>,
    /// The script counts every rating itself.
    counts_ratings: bool,
    /// Helpers the script's Haxe needs, by the name they're written under.
    hx_helpers: BTreeMap<String, String>,
}

/// What a value is, when the script makes that plain: then it needs no helper.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// Not worked out yet (only while finding the names' kinds).
    Open,
    Any,
    Bool,
    Int,
    Num,
    Str,
    Table,
}

impl Kind {
    /// Never nil.
    fn sure(self) -> bool {
        !matches!(self, Kind::Open | Kind::Any)
    }

    /// Either of two values.
    fn or(self, o: Kind) -> Kind {
        match (self, o) {
            (Kind::Open, k) | (k, Kind::Open) => k,
            (a, b) if a == b => a,
            (Kind::Int | Kind::Num, Kind::Int | Kind::Num) => Kind::Num,
            _ => Kind::Any,
        }
    }
}

impl Emitter {
    fn new(file: &str) -> Self {
        Self {
            file: file.to_owned(),
            funcs: HashMap::new(),
            in_func: String::new(),
            globals: BTreeSet::new(),
            scopes: vec![],
            helpers: BTreeSet::new(),
            api: BTreeSet::new(),
            callbacks: BTreeSet::new(),
            unsupported: BTreeSet::new(),
            several: Several::No,
            native: HashSet::new(),
            tmp: 0,
            out: String::new(),
            indent: 0,
            uses_g: false,
            before_hud: false,
            closure_arity: None,
            uses_close: false,
            kinds: HashMap::new(),
            texts: HashSet::new(),
            split: HashSet::new(),
            shared: Default::default(),
            counts_ratings: false,
            hx_helpers: BTreeMap::new(),
        }
    }

    /// Find the top-level functions and every global the script assigns.
    fn collect(&mut self, block: &Block) {
        for s in block {
            match s {
                Stat::Function(path, f) if path.len() == 1 => {
                    self.funcs.insert(path[0].clone(), f.params.len());
                }
                Stat::LocalFunction(n, f) => {
                    self.funcs.insert(n.clone(), f.params.len());
                }
                Stat::Local(names, _) => self.globals.extend(names.iter().cloned()),
                _ => {}
            }
            // Top-level names holding `require("ffi")` and what came of it.
            if let Stat::Local(_, vals) | Stat::Assign(_, vals) = s {
                if !vals.is_empty() && vals.iter().all(|v| self.is_native(v)) {
                    let names: Vec<String> = match s {
                        Stat::Local(n, _) => n.clone(),
                        Stat::Assign(t, _) => t.iter().filter_map(|t| if let Expr::Name(n) = t { Some(n.clone()) } else { None }).collect(),
                        _ => vec![],
                    };
                    self.native.extend(names);
                }
            }
        }
        // Assignments to names no local covers.
        let mut scopes: Vec<HashSet<String>> = vec![];
        fn walk_block(b: &Block, scopes: &mut Vec<HashSet<String>>, out: &mut BTreeSet<String>, top: bool) {
            scopes.push(HashSet::new());
            for s in b {
                walk_stat(s, scopes, out, top);
            }
            scopes.pop();
        }
        fn local(scopes: &[HashSet<String>], n: &str) -> bool {
            scopes.iter().any(|s| s.contains(n))
        }
        fn walk_func(f: &FuncBody, scopes: &mut Vec<HashSet<String>>, out: &mut BTreeSet<String>) {
            let mut s: HashSet<String> = f.params.iter().cloned().collect();
            if f.method {
                s.insert("self".into());
            }
            scopes.push(s);
            walk_block(&f.body, scopes, out, false);
            scopes.pop();
        }
        fn walk_expr(e: &Expr, scopes: &mut Vec<HashSet<String>>, out: &mut BTreeSet<String>) {
            match e {
                Expr::Func(f) => walk_func(f, scopes, out),
                Expr::Table(fs) => {
                    for f in fs {
                        match f {
                            Field::Pos(e) | Field::Named(_, e) => walk_expr(e, scopes, out),
                            Field::Keyed(k, v) => {
                                walk_expr(k, scopes, out);
                                walk_expr(v, scopes, out);
                            }
                        }
                    }
                }
                Expr::Bin(_, a, b) | Expr::Index(a, b) => {
                    walk_expr(a, scopes, out);
                    walk_expr(b, scopes, out);
                }
                Expr::Un(_, a) | Expr::Paren(a) => walk_expr(a, scopes, out),
                Expr::Call(f, args) => {
                    walk_expr(f, scopes, out);
                    args.iter().for_each(|a| walk_expr(a, scopes, out));
                }
                Expr::Method(o, _, args) => {
                    walk_expr(o, scopes, out);
                    args.iter().for_each(|a| walk_expr(a, scopes, out));
                }
                _ => {}
            }
        }
        fn walk_stat(s: &Stat, scopes: &mut Vec<HashSet<String>>, out: &mut BTreeSet<String>, top: bool) {
            match s {
                Stat::Local(names, vals) => {
                    vals.iter().for_each(|v| walk_expr(v, scopes, out));
                    if !top {
                        scopes.last_mut().unwrap().extend(names.iter().cloned());
                    }
                }
                Stat::Assign(targets, vals) => {
                    for t in targets {
                        match t {
                            Expr::Name(n) if !local(scopes, n) => {
                                out.insert(n.clone());
                            }
                            other => walk_expr(other, scopes, out),
                        }
                    }
                    vals.iter().for_each(|v| walk_expr(v, scopes, out));
                }
                Stat::Call(e) => walk_expr(e, scopes, out),
                Stat::Do(b) => walk_block(b, scopes, out, false),
                Stat::While(c, b) | Stat::Repeat(b, c) => {
                    walk_expr(c, scopes, out);
                    walk_block(b, scopes, out, false);
                }
                Stat::If(arms, other) => {
                    for (c, b) in arms {
                        walk_expr(c, scopes, out);
                        walk_block(b, scopes, out, false);
                    }
                    if let Some(b) = other {
                        walk_block(b, scopes, out, false);
                    }
                }
                Stat::NumFor(v, a, b, c, body) => {
                    walk_expr(a, scopes, out);
                    walk_expr(b, scopes, out);
                    if let Some(c) = c {
                        walk_expr(c, scopes, out);
                    }
                    scopes.push(HashSet::from([v.clone()]));
                    walk_block(body, scopes, out, false);
                    scopes.pop();
                }
                Stat::GenFor(vs, es, body) => {
                    es.iter().for_each(|e| walk_expr(e, scopes, out));
                    scopes.push(vs.iter().cloned().collect());
                    walk_block(body, scopes, out, false);
                    scopes.pop();
                }
                Stat::Function(path, f) => {
                    // `function x()` inside a block assigns the global `x`.
                    if path.len() == 1 && !top && !local(scopes, &path[0]) {
                        out.insert(path[0].clone());
                    }
                    walk_func(f, scopes, out);
                }
                Stat::LocalFunction(n, f) => {
                    if !top {
                        scopes.last_mut().unwrap().insert(n.clone());
                    }
                    walk_func(f, scopes, out);
                }
                Stat::Return(vs) => vs.iter().for_each(|v| walk_expr(v, scopes, out)),
                Stat::Break => {}
            }
        }
        let mut found = BTreeSet::new();
        walk_block(block, &mut scopes, &mut found, true);
        for n in found {
            if !self.funcs.contains_key(&n) {
                self.globals.insert(n);
            }
        }
        self.find_kinds(block);
        // A name that's both a top-level function and a reassigned global
        // stays a function (the reassignment is rare and kept as written).
        for f in self.funcs.keys() {
            self.globals.remove(f);
        }
    }

    /// The kind of value each name holds, over every place the script sets it.
    /// Names are taken together wherever they are: one unclear use of a name
    /// makes it unclear everywhere.
    fn find_kinds(&mut self, block: &Block) {
        let mut set: Vec<(String, Option<Expr>)> = vec![];
        let mut any_global = false;
        kind_block(block, &mut set, &mut any_global);
        for s in block {
            if let Stat::Function(p, f) = s {
                if matches!(p.first().map(|s| s.as_str()), Some("onEvent" | "onEventPushed" | "eventEarlyTrigger")) {
                    self.texts.extend(f.params.iter().skip(1).take(2).cloned());
                }
            }
        }
        loop {
            let was = self.texts.len() + self.split.len();
            for (n, e) in &set {
                match e {
                    Some(e) if self.is_text(e) => {
                        self.texts.insert(n.clone());
                    }
                    Some(Expr::Call(f, _)) if matches!(&**f, Expr::Name(f) if f == "stringSplit") => {
                        self.split.insert(n.clone());
                    }
                    _ => {}
                }
            }
            if self.texts.len() + self.split.len() == was {
                break;
            }
        }
        if any_global {
            // `_G[name] = v` can set any of them.
            return;
        }
        for (n, _) in &set {
            self.kinds.insert(n.clone(), Kind::Open);
        }
        for f in self.funcs.keys() {
            self.kinds.insert(f.clone(), Kind::Any);
        }
        loop {
            let mut changed = false;
            for (n, e) in &set {
                let was = self.kinds[n];
                let k = match e {
                    None => Kind::Any,
                    // nil: the name is empty, not another kind.
                    Some(Expr::Nil) => Kind::Open,
                    Some(e) => self.kind(e),
                };
                let now = was.or(k);
                if now != was {
                    self.kinds.insert(n.clone(), now);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        for k in self.kinds.values_mut() {
            if *k == Kind::Open {
                *k = Kind::Any;
            }
        }
    }

    /// Whether a value can be text where a number is meant.
    fn is_text(&self, e: &Expr) -> bool {
        match e {
            Expr::Paren(e) => self.is_text(e),
            Expr::Name(n) => self.texts.contains(n),
            Expr::Index(t, _) => matches!(&**t, Expr::Name(n) if self.split.contains(n)),
            e => self.kind(e) == Kind::Str,
        }
    }

    /// A value in arithmetic, where Lua reads a text's number.
    fn number(&mut self, e: &Expr) -> String {
        let v = self.expr(e);
        if self.is_text(e) {
            return self.call_helper("number_of", vec![v]);
        }
        v
    }

    fn kind(&self, e: &Expr) -> Kind {
        let whole = |a: Kind, b: Kind| match (a, b) {
            (Kind::Open, _) | (_, Kind::Open) => Kind::Open,
            (Kind::Int, Kind::Int) => Kind::Int,
            _ => Kind::Num,
        };
        match e {
            Expr::True | Expr::False => Kind::Bool,
            Expr::Num(n, int) => if *int && n.fract() == 0.0 { Kind::Int } else { Kind::Num },
            Expr::Str(_) => Kind::Str,
            Expr::Table(_) => Kind::Table,
            Expr::Paren(e) => self.kind(e),
            Expr::Name(n) => match self.kinds.get(n) {
                Some(k) => *k,
                None => match n.as_str() {
                    "curBeat" | "curStep" | "curSection" | "misses" | "combo" => Kind::Int,
                    "songName" | "curStage" | "difficultyName" => Kind::Str,
                    _ => Kind::Any,
                },
            },
            Expr::Un("-", x) => match self.kind(x) {
                k @ (Kind::Int | Kind::Open) => k,
                _ => Kind::Num,
            },
            Expr::Un("not", _) => Kind::Bool,
            Expr::Un(..) => Kind::Int,
            Expr::Bin(op, a, b) => match *op {
                ".." => Kind::Str,
                "==" | "~=" | "<" | ">" | "<=" | ">=" => Kind::Bool,
                "+" | "-" | "*" | "%" => whole(self.kind(a), self.kind(b)),
                "/" | "^" => Kind::Num,
                // `c and a or b`: one of the two.
                "or" => match &**a {
                    Expr::Bin("and", _, x) => self.kind(x).or(self.kind(b)),
                    a => self.kind(a).or(self.kind(b)),
                },
                _ => Kind::Any,
            },
            Expr::Call(f, _) => match &**f {
                Expr::Name(n) if !self.kinds.contains_key(n) => match n.as_str() {
                    "tostring" => Kind::Str,
                    "stringSplit" => Kind::Table,
                    "getRandomInt" => Kind::Int,
                    "getRandomFloat" => Kind::Num,
                    _ => Kind::Any,
                },
                Expr::Index(l, k) => match (&**l, &**k) {
                    (Expr::Name(l), Expr::Str(k)) if l == "math" && !self.kinds.contains_key(l) => match k.as_str() {
                        "floor" | "ceil" => Kind::Int,
                        "sin" | "cos" | "tan" | "sqrt" | "pow" | "rad" | "deg" | "atan2" | "exp" | "log" => Kind::Num,
                        _ => Kind::Any,
                    },
                    (Expr::Name(l), Expr::Str(k)) if l == "string" && matches!(k.as_str(), "sub" | "upper" | "lower" | "rep" | "reverse" | "format" | "gsub") => Kind::Str,
                    _ => Kind::Any,
                },
                _ => Kind::Any,
            },
            Expr::Method(_, m, _) if matches!(m.as_str(), "sub" | "upper" | "lower" | "rep" | "reverse" | "format" | "gsub") => Kind::Str,
            _ => Kind::Any,
        }
    }

    /// A value in text: itself when it's text or a whole number already.
    fn text(&mut self, v: String, k: Kind) -> String {
        match k {
            Kind::Str => v,
            Kind::Int if v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') && !v.starts_with(|c: char| c.is_ascii_digit()) => format!("(\"\" + {v})"),
            _ => self.call_helper("text_of", vec![v]),
        }
    }

    fn line(&mut self, s: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn is_local(&self, n: &str) -> bool {
        self.scopes.iter().any(|s| s.contains(n))
    }

    fn declare(&mut self, n: &str) {
        if let Some(s) = self.scopes.last_mut() {
            s.insert(n.to_owned());
        }
    }

    fn use_helper(&mut self, name: &'static str) {
        if self.helpers.insert(name) {
            if let Some(h) = helper(name) {
                for d in h.3 {
                    self.use_helper(d);
                }
            }
        }
    }

    /// `name(args)` for a helper, padding or cutting the arguments to fit.
    fn call_helper(&mut self, name: &'static str, args: Vec<String>) -> String {
        self.use_helper(name);
        let n = helper(name).map_or(args.len(), |h| h.1);
        format!("{name}({})", fit(args, n).join(", "))
    }

    fn fresh(&mut self, base: &str) -> String {
        self.tmp += 1;
        format!("{base}{}_", self.tmp)
    }

    fn emit_file(&mut self, block: &Block, scope: &Scope) -> String {
        let early = matches!(scope, Scope::Stage(_) | Scope::Global);
        let (kind, target) = scope.parts();
        let mut head = String::new();
        let _ = writeln!(head, "// {}: a Psych Engine Lua script, converted by RM Engine to the Mixtape API.", self.file);
        let when = match (kind, target.as_str()) {
            ("global", _) => "every song".to_owned(),
            ("added", _) => "when another script loads it".to_owned(),
            (k, t) => format!("the {k} {t}"),
        };
        let _ = writeln!(head, "// Runs in {when}. In conditions here only `none` and `false` are false.");
        let _ = writeln!(head, "//! loose-conditions");
        head.push('\n');

        // Functions and the main chunk first: emitting them finds what the file needs.
        let mut funcs = String::new();
        let mut main = vec![];
        for s in block {
            match s {
                Stat::Function(path, f) if path.len() == 1 => {
                    self.out.clear();
                    let name = path[0].clone();
                    self.before_hud = early && name == "onCreate";
                    self.in_func = name.clone();
                    self.function(&mangle(&name), f);
                    funcs.push('\n');
                    funcs.push_str(&self.out);
                }
                Stat::LocalFunction(name, f) => {
                    self.out.clear();
                    self.before_hud = early && name == "onCreate";
                    self.in_func = name.clone();
                    self.function(&mangle(name), f);
                    funcs.push('\n');
                    funcs.push_str(&self.out);
                }
                other => main.push(other.clone()),
            }
        }
        self.out.clear();
        self.in_func.clear();
        self.line("// Run when the script loads.");
        self.before_hud = early;
        self.line("fn setup() {");
        self.indent += 1;
        self.scopes.push(HashSet::new());
        // Psych's notes copy their receptor's x / y: a script that moves lanes expects it.
        if funcs.contains(".lane(") || funcs.contains("lane_at(") {
            self.line("strum.player.notes_follow = true;");
            self.line("strum.opponent.notes_follow = true;");
            self.line("strum.player.notes_fade = true;");
            self.line("strum.opponent.notes_fade = true;");
        }
        for s in &main {
            match s {
                // Top-level locals are the script's variables.
                Stat::Local(names, vals) => {
                    let targets = names.iter().map(|n| Expr::Name(n.clone())).collect();
                    let vals = if vals.is_empty() { vec![Expr::Nil] } else { vals.clone() };
                    self.stat(&Stat::Assign(targets, vals));
                }
                other => self.stat(other),
            }
        }
        self.scopes.pop();
        self.indent -= 1;
        self.line("}");
        let main_src = std::mem::take(&mut self.out);

        // The blocks: when Psych calls each callback the script defines.
        for &(cb, phase, event, args, cond) in psych_api::BLOCKS {
            if event == "hold_miss" && !self.shared.psych_06 {
                continue;
            }
            let defined = self.funcs.get(cb).copied();
            let runtime = defined.is_none() && self.globals.contains(cb);
            if defined.is_none() && !runtime {
                continue;
            }
            self.callbacks.insert(cb.to_owned());
            let all = split_args(args);
            for h in ["item", "or_empty", "focus_name"] {
                if args.contains(&format!("{h}(")) {
                    self.use_helper(h);
                }
            }
            let call_args = match defined {
                Some(arity) => fit(all, arity),
                None => all,
            };
            let call = format!("{}({})", mangle(cb), call_args.join(", "));
            self.line("");
            self.line(&format!("{phase} {event}(e) {{"));
            self.indent += 1;
            if self.uses_close {
                self.line("if script_closed { return; }");
            }
            let mut depth = 0;
            if runtime {
                self.line(&format!("if {} != none {{", mangle(cb)));
                self.indent += 1;
                depth += 1;
            }
            if !cond.is_empty() {
                self.line(&format!("if {cond} {{"));
                self.indent += 1;
                depth += 1;
            }
            if phase == "on" {
                // Psych's `Function_Stop` cancels what the engine was about to do.
                self.line(&format!("if {call} == \"stop\" {{"));
                self.line("    e.cancel();");
                self.line("}");
            } else {
                self.line(&format!("{call};"));
            }
            for _ in 0..depth {
                self.indent -= 1;
                self.line("}");
            }
            self.indent -= 1;
            self.line("}");
        }
        let blocks = std::mem::take(&mut self.out);

        // The script's variables.
        let mut vars = String::new();
        if self.uses_close {
            vars.push_str("\n// Psych's close() stops the script.\nlet mut script_closed = false;\n");
        }
        if !self.globals.is_empty() {
            vars.push_str("\n// The script's variables.\n");
            for g in self.globals.clone() {
                // One of Psych's own that the script changes starts as Psych set it.
                let was = self.psych_var(&g).unwrap_or_else(|| "none".into());
                let _ = writeln!(vars, "let mut {} = {was};", mangle(&g));
            }
        }

        // Helpers last, so they're out of the way.
        let mut helpers = String::new();
        for h in &self.helpers {
            if let Some(src) = helper(h) {
                helpers.push('\n');
                helpers.push_str(src.2);
                helpers.push('\n');
            }
        }
        for src in self.hx_helpers.values() {
            helpers.push('\n');
            helpers.push_str(src);
            helpers.push('\n');
        }
        if self.uses_g {
            // `_G[name]`: the script's globals by name, else values every script shares.
            let globals: Vec<String> = self.globals.iter().filter(|g| *g != "_G").cloned().collect();
            helpers.push_str("\nfn global_get(k) {\n");
            for g in &globals {
                let _ = writeln!(helpers, "    if k == {} {{ return {}; }}", quote(g), mangle(g));
            }
            helpers.push_str("    shared.get(\"\" + k, none)\n}\n");
            helpers.push_str("\nfn global_set(k, v) {\n");
            for g in &globals {
                let _ = writeln!(helpers, "    if k == {} {{ {} = v; return; }}", quote(g), mangle(g));
            }
            helpers.push_str("    shared.set(\"\" + k, v);\n}\n");
        }
        let mut file = head;
        file.push_str(vars.trim_start_matches('\n'));
        file.push_str(&funcs);
        file.push('\n');
        file.push_str(&main_src);
        file.push_str("\nsetup();\n");
        file.push_str(&blocks);
        if !helpers.is_empty() {
            file.push_str("\n// Helpers for what the script does that Mixtape has no operation for.");
            file.push_str(&helpers);
        }
        file
    }

    fn function(&mut self, name: &str, f: &FuncBody) {
        let mut params: Vec<String> = f.params.iter().map(|p| mangle(p)).collect();
        if f.method {
            params.insert(0, "self_".into());
        }
        if f.vararg {
            self.unsupported.insert("varargs (`...`)".into());
        }
        let ps: Vec<String> = params.iter().map(|p| format!("mut {p}")).collect();
        self.line(&format!("fn {name}({}) {{", ps.join(", ")));
        self.indent += 1;
        let mut scope: HashSet<String> = f.params.iter().cloned().collect();
        if f.method {
            scope.insert("self".into());
        }
        let saved = std::mem::take(&mut self.scopes);
        self.scopes.push(scope);
        self.block_body(&f.body);
        self.scopes = saved;
        self.indent -= 1;
        self.line("}");
    }

    fn block_body(&mut self, b: &Block) {
        self.scopes.push(HashSet::new());
        for s in b {
            self.stat(s);
        }
        self.scopes.pop();
    }

    fn block(&mut self, head: &str, b: &Block) {
        self.line(&format!("{head} {{"));
        self.indent += 1;
        self.block_body(b);
        self.indent -= 1;
        self.line("}");
    }

    /// The Mixtape for assigning `v` to `target`.
    /// `sure`: the value is never nil (nil takes a table's entry away).
    fn assign_to(&mut self, target: &Expr, v: String, sure: bool) -> String {
        match target {
            Expr::Name(n) => format!("{} = {v};", self.name_target(n)),
            Expr::Index(t, k) if self.is_g(t) => {
                self.uses_g = true;
                let k = self.expr(k);
                format!("global_set({k}, {v});")
            }
            Expr::Index(t, k) => {
                let table = self.kind(t) == Kind::Table;
                let t = self.expr(t);
                let k = self.expr(k);
                if table && v == "none" {
                    format!("{t}.remove({k});")
                } else if table && sure {
                    format!("{t}[{k}] = {v};")
                } else {
                    format!("{};", self.call_helper("set_item", vec![t, k, v]))
                }
            }
            _ => format!("// can't assign to this: {v};"),
        }
    }

    /// `getRunningScripts ~= nil`: asking whether Psych has a function.
    fn known_function(&mut self, a: &Expr, b: &Expr) -> bool {
        let (Expr::Name(n), Expr::Nil) = (a, b) else { return false };
        if self.is_local(n) || self.globals.contains(n) || self.funcs.contains_key(n) {
            return false;
        }
        // Tried out, without keeping what it notes down.
        let (was, helpers) = (self.unsupported.clone(), self.helpers.clone());
        let known = self.psych_call(n, &[]).is_some();
        (self.unsupported, self.helpers) = (was, helpers);
        known
    }

    /// Is this Lua's `_G` (the table of globals)?
    fn is_g(&self, e: &Expr) -> bool {
        matches!(e, Expr::Name(n) if n == "_G" && !self.is_local(n) && !self.globals.contains(n))
    }

    /// The parameter count a closure assigned to global `n` gets: a Psych callback's.
    fn callback_arity(&self, n: &str) -> Option<usize> {
        if self.is_local(n) || self.funcs.contains_key(n) {
            return None;
        }
        CALLBACKS.iter().find(|(c, _)| *c == n).map(|(_, p)| p.len())
    }

    fn name_target(&mut self, n: &str) -> String {
        if !self.is_local(n) && !self.globals.contains(n) && !self.funcs.contains_key(n) {
            // An undeclared global first assigned inside a function: collect() saw it.
            self.globals.insert(n.to_owned());
        }
        mangle(n)
    }

    /// `require("ffi")`, or an index, call or method on a name holding it.
    fn is_native(&self, e: &Expr) -> bool {
        match e {
            Expr::Call(f, args) if matches!(&**f, Expr::Name(n) if n == "require") => matches!(args.first(), Some(Expr::Str(m)) if m == "ffi"),
            Expr::Name(n) => self.native.contains(n),
            Expr::Index(b, _) | Expr::Call(b, _) | Expr::Method(b, _, _) => self.is_native(b),
            _ => false,
        }
    }

    fn stat(&mut self, s: &Stat) {
        // LuaJIT FFI (native calls into Windows' DLLs): left out.
        let native_name = |t: &Expr| if let Expr::Name(n) = t { Some(n.clone()) } else { None };
        match s {
            Stat::Local(_, vals) | Stat::Assign(_, vals) if !vals.is_empty() && vals.iter().all(|v| self.is_native(v)) => {
                self.unsupported.insert("LuaJIT `ffi` (native code; its calls are skipped)".into());
                let targets: Vec<String> = match s {
                    Stat::Local(names, _) => names.clone(),
                    Stat::Assign(t, _) => t.iter().filter_map(native_name).collect(),
                    _ => vec![],
                };
                for n in targets {
                    self.native.insert(n.clone());
                    if matches!(s, Stat::Local(..)) {
                        self.declare(&n);
                        self.line(&format!("let mut {} = none;", mangle(&n)));
                    }
                }
                return;
            }
            Stat::Call(Expr::Call(f, args)) if args.len() == 1 && matches!(&**f, Expr::Name(n) if n == "runHaxeCode" && !self.is_local(n) && !self.funcs.contains_key(n)) => {
                self.haxe_stat(&args[0]);
                return;
            }
            Stat::Call(e) if self.is_native(e) => {
                self.unsupported.insert("LuaJIT `ffi` (native code; its calls are skipped)".into());
                return;
            }
            _ => {}
        }
        match s {
            Stat::Local(names, vals) => {
                let vs = self.values_for(vals, names.len());
                for (n, v) in names.iter().zip(vs) {
                    self.declare(n);
                    self.line(&format!("let mut {} = {v};", mangle(n)));
                }
            }
            Stat::Assign(targets, vals) => {
                let mut vs = self.values_for(vals, targets.len());
                if targets.len() == 1 {
                    let sure = vals.first().is_some_and(|v| self.kind(v).sure());
                    let a = self.assign_to(&targets[0], vs.remove(0), sure);
                    self.line(&a);
                } else {
                    // Lua evaluates every value before assigning.
                    let tmps: Vec<String> = vs
                        .into_iter()
                        .map(|v| {
                            let t = self.fresh("new");
                            self.line(&format!("let {t} = {v};"));
                            t
                        })
                        .collect();
                    for (t, v) in targets.iter().zip(tmps) {
                        let a = self.assign_to(t, v, false);
                        self.line(&a);
                    }
                }
            }
            Stat::Call(e) => {
                let c = match e {
                    Expr::Call(f, args) => self.call(f, args),
                    e => self.expr(e),
                };
                if c == "none" {
                    // Psych calls with nothing to do here (precaching, ...).
                    if let Expr::Call(f, _) = e {
                        if let Expr::Name(n) = &**f {
                            self.line(&format!("// {n}: not needed in RM Engine."));
                            return;
                        }
                    }
                }
                self.line(&format!("{c};"));
            }
            Stat::Do(b) => self.block("", b),
            Stat::While(c, b) => {
                let c = self.expr(c);
                self.block(&format!("while {c}"), b);
            }
            Stat::Repeat(b, c) => {
                self.line("loop {");
                self.indent += 1;
                self.scopes.push(HashSet::new());
                for s in b {
                    self.stat(s);
                }
                // `until` sees the block's locals.
                let c = self.expr(c);
                self.line(&format!("if {c} {{"));
                self.line("    break;");
                self.line("}");
                self.scopes.pop();
                self.indent -= 1;
                self.line("}");
            }
            Stat::If(arms, other) => {
                for (i, (c, b)) in arms.iter().enumerate() {
                    let c = self.expr(c);
                    let head = if i == 0 { format!("if {c} {{") } else { format!("}} else if {c} {{") };
                    self.line(&head);
                    self.indent += 1;
                    self.block_body(b);
                    self.indent -= 1;
                }
                if let Some(b) = other {
                    self.line("} else {");
                    self.indent += 1;
                    self.block_body(b);
                    self.indent -= 1;
                }
                self.line("}");
            }
            Stat::NumFor(v, a, b, step, body) => {
                let whole = self.kind(a) == Kind::Int && self.kind(b) == Kind::Int && matches!(step, None | Some(Expr::Num(1.0, _)));
                let (a, b) = (self.expr(a), self.expr(b));
                if whole {
                    self.scopes.push(HashSet::from([v.clone()]));
                    self.block(&format!("for mut {} in {a}..={b}", mangle(v)), body);
                    self.scopes.pop();
                    return;
                }
                let i = self.fresh("count");
                let e = self.fresh("last");
                self.line("{");
                self.indent += 1;
                self.line(&format!("let mut {i} = {a};"));
                self.line(&format!("let {e} = {b};"));
                let (cond, inc) = match step {
                    None => (format!("{i} <= {e}"), "1".to_owned()),
                    Some(Expr::Num(n, int)) => (if *n < 0.0 { format!("{i} >= {e}") } else { format!("{i} <= {e}") }, num(*n, *int)),
                    Some(Expr::Un("-", x)) if matches!(**x, Expr::Num(..)) => (format!("{i} >= {e}"), self.expr(step.as_ref().unwrap())),
                    Some(s) => {
                        let st = self.fresh("step");
                        let sv = self.expr(s);
                        self.line(&format!("let {st} = {sv};"));
                        (format!("({st} > 0 && {i} <= {e}) || ({st} <= 0 && {i} >= {e})"), st)
                    }
                };
                self.line(&format!("while {cond} {{"));
                self.indent += 1;
                self.scopes.push(HashSet::from([v.clone()]));
                self.line(&format!("let mut {} = {i};", mangle(v)));
                self.line(&format!("{i} += {inc};"));
                self.block_body(body);
                self.scopes.pop();
                self.indent -= 1;
                self.line("}");
                self.indent -= 1;
                self.line("}");
            }
            Stat::GenFor(vars, exprs, body) => {
                let iter = match exprs.as_slice() {
                    [Expr::Call(f, args)] if matches!(&**f, Expr::Index(t, k) if matches!((&**t, &**k), (Expr::Name(l), Expr::Str(g)) if l == "string" && g == "gmatch")) => {
                        let a = self.args(args);
                        let mut it = a.into_iter();
                        let (s0, p0) = (it.next().unwrap_or_else(|| "none".into()), it.next().unwrap_or_else(|| "none".into()));
                        Some(format!("@gmatch:{}", self.call_helper("text_matches", vec![s0, p0])))
                    }
                    [Expr::Call(f, args)] => match (&**f, args.as_slice()) {
                        (Expr::Name(n), [t]) if (n == "pairs" || n == "ipairs") && !self.is_local(n) => {
                            let table = self.kind(t) == Kind::Table;
                            let t = self.expr(t);
                            Some(if n == "pairs" && table { format!("pairs({t})") } else { self.call_helper(if n == "pairs" { "pairs_of" } else { "numbered_items" }, vec![t]) })
                        }
                        _ => None,
                    },
                    [Expr::Method(o, m, args)] if m == "gmatch" => {
                        let (o, a) = (self.expr(o), self.args(args));
                        Some(format!("@gmatch:{}", self.call_helper("text_matches", vec![o, a.into_iter().next().unwrap_or_else(|| "none".into())])))
                    }
                    _ => None,
                };
                if let Some(g) = iter.as_deref().and_then(|i| i.strip_prefix("@gmatch:")) {
                    // `for a, b in s:gmatch(p)`: each match's captures.
                    let m = self.fresh("found");
                    self.scopes.push(vars.iter().cloned().collect());
                    self.line(&format!("for {m} in {g} {{"));
                    self.indent += 1;
                    for (i, v) in vars.iter().enumerate() {
                        self.line(&format!("let mut {} = if {i} < {m}.len() {{ {m}[{i}] }} else {{ none }};", mangle(v)));
                    }
                    self.block_body(body);
                    self.indent -= 1;
                    self.line("}");
                    self.scopes.pop();
                    return;
                }
                let Some(iter) = iter else {
                    self.unsupported.insert("`for ... in` over something other than pairs / ipairs".into());
                    self.line("// (a `for ... in` loop over something other than pairs / ipairs was left out)");
                    return;
                };
                let k = mangle(&vars[0]);
                let v = vars.get(1).map(|v| mangle(v)).unwrap_or_else(|| "dummy_".into());
                self.scopes.push(vars.iter().cloned().collect());
                self.line(&format!("for (mut {k}, mut {v}) in {iter} {{"));
                self.indent += 1;
                self.block_body(body);
                self.indent -= 1;
                self.line("}");
                self.scopes.pop();
            }
            Stat::Function(path, f) => {
                // A nested `function x()` or `function t.f()`: a closure.
                if path.len() == 1 {
                    self.closure_arity = self.callback_arity(&path[0]);
                }
                let c = self.closure(f);
                if path.len() == 1 {
                    let t = self.name_target(&path[0]);
                    self.line(&format!("{t} = {c};"));
                } else {
                    let mut t = Expr::Name(path[0].clone());
                    for p in &path[1..path.len() - 1] {
                        t = Expr::Index(Box::new(t), Box::new(Expr::Str(p.clone())));
                    }
                    let target = Expr::Index(Box::new(t), Box::new(Expr::Str(path.last().unwrap().clone())));
                    let a = self.assign_to(&target, c, true);
                    self.line(&a);
                }
            }
            Stat::LocalFunction(n, f) => {
                // Declared first, so it can call itself.
                self.declare(n);
                self.line(&format!("let mut {} = none;", mangle(n)));
                let c = self.closure(f);
                self.line(&format!("{} = {c};", mangle(n)));
            }
            Stat::Return(vs) => {
                if vs.len() > 1 {
                    self.unsupported.insert("multiple return values".into());
                }
                match vs.first() {
                    Some(v) => {
                        let v = self.expr(v);
                        self.line(&format!("return {v};"));
                    }
                    None => self.line("return;"),
                }
            }
            Stat::Break => self.line("break;"),
        }
    }

    fn closure(&mut self, f: &FuncBody) -> String {
        if f.vararg {
            self.unsupported.insert("varargs (`...`)".into());
        }
        let mut params: Vec<String> = f.params.iter().map(|p| format!("mut {}", mangle(p))).collect();
        if f.method {
            params.insert(0, "mut self_".into());
        }
        // A Psych callback the script sets at run time is called with the callback's
        // arguments: pad with unused ones; parameters past them are nil.
        let mut extra = vec![];
        if let Some(n) = self.closure_arity.take() {
            while params.len() < n {
                params.push(format!("_unused{}", params.len()));
            }
            while params.len() > n {
                extra.push(params.pop().unwrap().trim_start_matches("mut ").to_owned());
            }
        }
        let saved_out = std::mem::take(&mut self.out);
        let saved_indent = self.indent;
        self.indent = 1;
        let mut scope: HashSet<String> = f.params.iter().cloned().collect();
        if f.method {
            scope.insert("self".into());
        }
        self.scopes.push(scope);
        for e in extra.iter().rev() {
            self.line(&format!("let mut {e} = none;"));
        }
        self.block_body(&f.body);
        self.scopes.pop();
        let body = std::mem::replace(&mut self.out, saved_out);
        self.indent = saved_indent;
        // Re-indent the body under the current line.
        let pad = "    ".repeat(saved_indent);
        let mut s = format!("|{}| {{\n", params.join(", "));
        for l in body.lines() {
            s.push_str(&pad);
            s.push_str(l);
            s.push('\n');
        }
        s.push_str(&pad);
        s.push('}');
        s
    }

    fn name(&mut self, n: &str) -> String {
        if self.is_local(n) || self.globals.contains(n) || self.funcs.contains_key(n) {
            return mangle(n);
        }
        match n {
            // Returned from a callback: "stop" cancels the event (see `emit_file`).
            "Function_Stop" | "Function_StopAll" => return quote("stop"),
            "Function_Continue" | "Function_StopHScript" => return quote("continue"),
            "Function_StopLua" => return quote("stop_scripts"),
            _ => {}
        }
        if let Some(v) = self.psych_var(n) {
            return v;
        }
        if PSYCH_ALL_VARS.contains(&n) {
            self.unsupported.insert(format!("Psych variable `{n}`"));
            return format!("none /* not converted: Psych variable `{n}` */");
        }
        if PSYCH_FUNCS.contains(&n) {
            return "true".to_owned();
        }
        // Any other global nothing in the script sets: one another script
        // shares (`setOnLuas`, `setVar`), else nil as in Psych.
        format!("shared.get({}, none)", quote(n))
    }

    fn args(&mut self, args: &[Expr]) -> Vec<String> {
        args.iter()
            .map(|a| {
                if matches!(a, Expr::Vararg) {
                    self.unsupported.insert("varargs (`...`)".into());
                }
                self.expr(a)
            })
            .collect()
    }

    fn call(&mut self, f: &Expr, args: &[Expr]) -> String {
        if self.is_native(f) {
            self.unsupported.insert("LuaJIT `ffi` (native code; its calls are skipped)".into());
            return "none".into();
        }
        if let Expr::Name(n) = f {
            if self.is_local(n) || self.globals.contains(n) {
                let a = self.args(args).join(", ");
                return format!("{}({a})", mangle(n));
            }
            if let Some(&arity) = self.funcs.get(n.as_str()) {
                let a = self.args(args);
                return format!("{}({})", mangle(n), fit(a, arity).join(", "));
            }
            if n == "runHaxeCode" && args.len() == 1 {
                return self.haxe_value(&args[0]);
            }
            // Psych's functions read their arguments themselves (tags, paths).
            if !matches!(n.as_str(), "print" | "tostring" | "tonumber" | "type" | "pairs" | "ipairs" | "assert" | "error" | "close" | "unpack" | "setmetatable" | "rawget" | "rawset" | "require" | "pcall" | "select" | "next" | "loadstring" | "dofile" | "getmetatable") {
                if let Some(code) = self.psych_call(n, args) {
                    self.api.insert(n.clone());
                    return code;
                }
            }
            let a = self.args(args);
            let first = a.first().cloned().unwrap_or_else(|| "none".into());
            return match n.as_str() {
                "print" => {
                    let parts: Vec<String> = a.iter().map(|x| self.call_helper("text_of", vec![x.clone()])).collect();
                    if parts.is_empty() {
                        "print(\"\")".into()
                    } else {
                        format!("print({})", parts.join(" + \" \" + "))
                    }
                }
                "tostring" => self.call_helper("text_of", vec![first]),
                "tonumber" => self.call_helper("number_of", vec![first]),
                "type" => self.call_helper("kind_of", vec![first]),
                "pairs" => self.call_helper("pairs_of", vec![first]),
                "ipairs" => self.call_helper("numbered_items", vec![first]),
                "assert" => first,
                "error" => format!("print(\"error: \" + {})", self.call_helper("text_of", vec![first])),
                "close" => {
                    self.uses_close = true;
                    "script_closed = true".into()
                }
                "unpack" | "setmetatable" | "rawget" | "rawset" | "require" | "pcall" | "select" | "next" | "loadstring" | "dofile" | "getmetatable" => {
                    self.unsupported.insert(format!("Lua `{n}`"));
                    format!("none /* not converted: Lua `{n}` */")
                }
                // One the mod's Haxe gives every script.
                _ if self.shared.given.contains_key(n) => {
                    let mut a = a;
                    a.resize(self.shared.given[n], "none".into());
                    format!("(if shared.has(\"{n}\") {{ shared.get(\"{n}\", none)({}) }} else {{ none }})", a.join(", "))
                }
                _ => {
                    if let Some(code) = self.psych_call(n, args) {
                        self.api.insert(n.clone());
                        return code;
                    }
                    // No Mixtape API name for it yet (or a function another engine
                    // adds): left out, and listed in the report.
                    self.unsupported.insert(format!("Psych `{n}`"));
                    format!("none /* not converted: {n}({}) */", psych_api::comment_safe(&a.join(", ")))
                }
            };
        }
        if let Expr::Index(lib, key) = f {
            if let (Expr::Name(l), Expr::Str(k)) = (&**lib, &**key) {
                if !self.is_local(l) && !self.globals.contains(l) && matches!(l.as_str(), "math" | "string" | "table" | "os") {
                    let a = self.args(args);
                    let k0 = args.first().map_or(Kind::Any, |a| self.kind(a));
                    return self.library(l, k, k0, a);
                }
            }
        }
        let fv = self.expr(f);
        let a = self.args(args).join(", ");
        format!("({fv})({a})")
    }

    /// `runHaxeCode("...")`: the Haxe as Mixtape, with the values the script
    /// put in its text. An error says what has no equivalent.
    fn haxe(&mut self, code: &Expr) -> Result<hx_native::Inline, String> {
        // The text up to here is inside: code, a string (and its quote), a comment.
        #[derive(Clone, Copy, PartialEq)]
        enum In {
            Code,
            Text(char),
            Line,
            Block,
        }
        let mut at = In::Code;
        let mut src = String::new();
        let mut holes: Vec<String> = vec![];
        let mut parts = vec![];
        flatten_concat(code, &mut parts);
        if !parts.iter().any(|p| matches!(p, Expr::Str(_))) {
            return Err("code only known while running".into());
        }
        for p in parts {
            if let Expr::Str(s) = p {
                let mut it = s.chars().peekable();
                while let Some(c) = it.next() {
                    src.push(c);
                    at = match (at, c) {
                        (In::Code, '\'' | '"') => In::Text(c),
                        (In::Code, '/') if it.peek() == Some(&'/') => In::Line,
                        (In::Code, '/') if it.peek() == Some(&'*') => In::Block,
                        (In::Text(_), '\\') => {
                            src.extend(it.next());
                            at
                        }
                        (In::Text(q), c) if c == q => In::Code,
                        (In::Line, '\n') => In::Code,
                        (In::Block, '*') if it.peek() == Some(&'/') => {
                            src.extend(it.next());
                            In::Code
                        }
                        _ => at,
                    };
                }
                continue;
            }
            let n = format!("__l{}__", holes.len());
            match at {
                In::Text(q) => {
                    let k = self.kind(p);
                    let v = self.expr(p);
                    holes.push(self.text(v, k));
                    src.push_str(&format!("{q}+{n}+{q}"));
                }
                In::Code => {
                    // `tostring(flag)`: written out to be read back.
                    let p = match p {
                        Expr::Call(f, a) if matches!((&**f, a.as_slice()), (Expr::Name(f), [_]) if f == "tostring") => &a[0],
                        p => p,
                    };
                    let v = self.number(p);
                    holes.push(v);
                    src.push_str(&n);
                }
                In::Line | In::Block => {}
            }
        }
        // Nothing beside a value inside quotes: only the value.
        for i in 0..holes.len() {
            for q in ["\"\"", "''"] {
                src = src.replace(&format!("{q}+__l{i}__"), &format!("__l{i}__")).replace(&format!("__l{i}__+{q}"), &format!("__l{i}__"));
            }
        }
        let shared = self.shared.clone();
        let (mut code, helpers) = hx_native::inline(&src, &holes, &self.file, &shared, self.before_hud)?;
        for h in helpers {
            if helper(h).is_some() {
                self.use_helper(helper(h).map_or("", |h| h.0));
                continue;
            }
            let Some(def) = hx_native::helper(h) else { continue };
            // The script may have a function of that name.
            let taken = |n: &str| self.funcs.contains_key(n) || self.globals.contains(n);
            let clash: Vec<&str> = std::iter::once(h).chain(def.1.iter().copied()).filter(|n| taken(n)).collect();
            let mut body = def.2.to_owned();
            for n in &clash {
                body = rename_call(&body, n);
                match &mut code {
                    hx_native::Inline::Value(c) | hx_native::Inline::Lines { code: c, .. } => *c = rename_call(c, n),
                }
            }
            self.hx_helpers.insert(h.to_owned(), body);
        }
        Ok(code)
    }

    /// What's written where Haxe has no equivalent.
    fn haxe_left_out(&mut self, why: &str) -> String {
        self.unsupported.insert(format!("Haxe in `runHaxeCode`: {why}"));
        format!("none /* not converted: Haxe ({}) */", psych_api::comment_safe(why).replace('\n', " "))
    }

    /// `runHaxeCode(...)` where its value is used.
    fn haxe_value(&mut self, code: &Expr) -> String {
        match self.haxe(code) {
            Ok(hx_native::Inline::Value(v)) => format!("({v})"),
            Ok(hx_native::Inline::Lines { code, .. }) => format!("(|| {{\n{code}}})()"),
            Err(why) => self.haxe_left_out(&why),
        }
    }

    /// `runHaxeCode(...)` as a statement.
    fn haxe_stat(&mut self, code: &Expr) {
        match self.haxe(code) {
            Ok(hx_native::Inline::Value(v)) => self.line(&format!("{v};")),
            Ok(hx_native::Inline::Lines { code, .. }) if code.trim().is_empty() => {}
            Ok(hx_native::Inline::Lines { code, returns }) => {
                self.line(if returns { "(|| {" } else { "{" });
                for l in code.lines() {
                    self.line(l);
                }
                self.line(if returns { "})();" } else { "}" });
            }
            Err(why) => {
                let c = self.haxe_left_out(&why);
                self.line(&format!("{c};"));
            }
        }
    }

    fn library(&mut self, lib: &str, f: &str, k0: Kind, a: Vec<String>) -> String {
        let x = |i: usize| a.get(i).cloned().unwrap_or_else(|| "none".into());
        let fl = |s: String| format!("({s} * 1.0)");
        match (lib, f) {
            ("math", "floor") => format!("{}.floor()", fl(x(0))),
            ("math", "ceil") => format!("{}.ceil()", fl(x(0))),
            ("math", "abs") => format!("({}).abs()", x(0)),
            ("math", "sqrt") => format!("{}.sqrt()", fl(x(0))),
            ("math", "sin" | "cos" | "tan" | "asin" | "acos" | "exp") => format!("math::{f}({})", fl(x(0))),
            ("math", "atan") if a.len() > 1 => format!("math::atan2({}, {})", fl(x(0)), fl(x(1))),
            ("math", "atan") => format!("math::atan2({}, 1.0)", fl(x(0))),
            ("math", "atan2") => format!("math::atan2({}, {})", fl(x(0)), fl(x(1))),
            ("math", "log") if a.len() > 1 => format!("(math::ln({}) / math::ln({}))", fl(x(0)), fl(x(1))),
            ("math", "log") => format!("math::ln({})", fl(x(0))),
            ("math", "log10") => format!("math::log10({})", fl(x(0))),
            ("math", "pow") => format!("{}.pow({})", fl(x(0)), x(1)),
            ("math", "fmod") => format!("({} % {})", fl(x(0)), x(1)),
            ("math", "rad") => format!("({} * math::PI / 180.0)", fl(x(0))),
            ("math", "deg") => format!("({} * 180.0 / math::PI)", fl(x(0))),
            ("math", "max" | "min") => {
                let mut it = a.into_iter();
                let mut s = it.next().unwrap_or_else(|| "none".into());
                for v in it {
                    s = format!("{f}({s}, {v})");
                }
                s
            }
            ("math", "random") => match a.len() {
                0 => "random()".into(),
                1 => format!("random(1, ({}).to_int())", x(0)),
                _ => format!("random(({}).to_int(), ({}).to_int())", x(0), x(1)),
            },
            ("math", "randomseed") => "none".into(),
            ("string", "format") => {
                let rest = a.iter().skip(1).cloned().collect::<Vec<_>>().join(", ");
                self.call_helper("format_text", vec![x(0), format!("[{rest}]")])
            }
            ("string", m) => self.string_method(m, x(0), k0, a.into_iter().skip(1).collect()),
            ("table", "insert") => self.call_helper("insert_item", vec![x(0), x(1), x(2)]),
            ("table", "remove") => self.call_helper("remove_item", vec![x(0), x(1)]),
            ("table", "concat") => self.call_helper("join_items", vec![x(0), x(1)]),
            ("table", "getn") => self.call_helper("count_of", vec![x(0)]),
            ("os", "clock") => "song.time".into(),
            ("os", "time") => "(song.time).to_int()".into(),
            ("os", "date") => "\"\"".into(),
            _ => {
                self.unsupported.insert(format!("Lua `{lib}.{f}`"));
                format!("none /* not converted: {lib}.{f} */")
            }
        }
    }

    /// `n` values from the right side of an assignment.
    fn values_for(&mut self, vals: &[Expr], n: usize) -> Vec<String> {
        let one = vals.len() == 1 && n > 1 && matches!(vals[0], Expr::Call(..) | Expr::Method(..));
        if one {
            self.several = Several::Asked;
        }
        let mut vs: Vec<String> = vals.iter().map(|v| self.expr(v)).collect();
        let several = std::mem::replace(&mut self.several, Several::No);
        if several == Several::Given {
            let all = self.fresh("found");
            self.line(&format!("let {all} = {};", vs[0]));
            return (0..n).map(|i| self.call_helper("nth_of", vec![all.clone(), i.to_string()])).collect();
        }
        if one {
            self.unsupported.insert("multiple return values".into());
        }
        vs.resize(n, "none".into());
        vs
    }

    fn string_method(&mut self, m: &str, s: String, k: Kind, a: Vec<String>) -> String {
        let x = |i: usize| a.get(i).cloned().unwrap_or_else(|| "none".into());
        match m {
            // `s:sub(2, 5)`: counted from the front.
            "sub" if k == Kind::Str && x(0).parse::<i64>().is_ok_and(|i| i > 0) && x(1).parse::<i64>().is_ok_and(|j| j > 0) => {
                format!("{s}.slice({}, {})", x(0).parse::<i64>().unwrap_or(1) - 1, x(1))
            }
            "sub" => self.call_helper("text_part", vec![s, x(0), x(1)]),
            "upper" => format!("{}.to_upper()", self.text(s, k)),
            "lower" => format!("{}.to_lower()", self.text(s, k)),
            "len" if k == Kind::Str => format!("{s}.len()"),
            "len" => self.call_helper("count_of", vec![s]),
            "rep" => format!("{}.repeat(max(({}).to_int(), 0))", self.text(s, k), x(0)),
            "reverse" => format!("{}.chars().reverse().join(\"\")", self.text(s, k)),
            "find" => {
                // A plain-text search when it says so or has no magic characters.
                let plain = if x(2) == "true" || a.get(0).is_some_and(|p| is_plain_pattern(p)) { "true".to_owned() } else if x(2) == "none" { "false".to_owned() } else { x(2) };
                let all = std::mem::replace(&mut self.several, Several::No) == Several::Asked;
                if all {
                    self.several = Several::Given;
                }
                self.call_helper(if all { "text_span" } else { "text_find" }, vec![s, x(0), x(1), plain])
            }
            "match" if self.several == Several::Asked => {
                self.several = Several::Given;
                let m = self.call_helper("text_span", vec![s, x(0), x(1), "false".into()]);
                self.call_helper("captures_of", vec![m])
            }
            "match" => self.call_helper("text_match", vec![s, x(0), x(1)]),
            "gmatch" => self.call_helper("text_matches", vec![s, x(0)]),
            "gsub" => self.call_helper("text_swap", vec![s, x(0), x(1), x(2)]),
            "byte" => self.call_helper("char_code", vec![s, x(0)]),
            "format" => {
                let rest = a.join(", ");
                self.call_helper("format_text", vec![s, format!("[{rest}]")])
            }
            _ => {
                self.unsupported.insert(format!("Lua `string.{m}`"));
                format!("none /* not converted: string.{m} */")
            }
        }
    }

    fn expr(&mut self, e: &Expr) -> String {
        match e {
            Expr::Nil => "none".into(),
            Expr::True => "true".into(),
            Expr::False => "false".into(),
            Expr::Num(n, int) => {
                let s = num(*n, *int);
                if *n < 0.0 { format!("({s})") } else { s }
            }
            Expr::Str(s) => quote(s),
            Expr::Vararg => {
                self.unsupported.insert("varargs (`...`)".into());
                "none".into()
            }
            Expr::Func(f) => self.closure(f),
            Expr::Table(fields) => {
                let mut parts = vec![];
                let mut i = 0;
                for f in fields {
                    match f {
                        Field::Pos(v) => {
                            i += 1;
                            if matches!(v, Expr::Vararg) {
                                self.unsupported.insert("varargs (`...`)".into());
                            }
                            let v = self.expr(v);
                            parts.push(format!("{i}: {v}"));
                        }
                        Field::Named(n, v) => {
                            let v = self.expr(v);
                            parts.push(format!("{}: {v}", quote(n)));
                        }
                        Field::Keyed(k, v) => {
                            let k = match k {
                                Expr::Num(n, _) if n.fract() == 0.0 => format!("{}", *n as i64),
                                Expr::Str(s) => quote(s),
                                other => {
                                    let k = self.expr(other);
                                    format!("({k})")
                                }
                            };
                            let v = self.expr(v);
                            parts.push(format!("{k}: {v}"));
                        }
                    }
                }
                if parts.is_empty() {
                    "#{}".into()
                } else {
                    format!("#{{ {} }}", parts.join(", "))
                }
            }
            Expr::Name(n) => self.name(n),
            Expr::Paren(e) => {
                let s = self.expr(e);
                format!("({s})")
            }
            Expr::Index(t, k) if self.is_g(t) => {
                self.uses_g = true;
                let k = self.expr(k);
                format!("global_get({k})")
            }
            Expr::Index(t, k) => {
                if let (Expr::Name(l), Expr::Str(key)) = (&**t, &**k) {
                    if !self.is_local(l) && !self.globals.contains(l) && l == "math" {
                        match key.as_str() {
                            "pi" => return "math::PI".into(),
                            "huge" => return "(1e308 * 10.0)".into(),
                            _ => {}
                        }
                    }
                }
                let table = self.kind(t) == Kind::Table;
                let t = self.expr(t);
                let k = self.expr(k);
                if table { format!("{t}.get({k})") } else { self.call_helper("item", vec![t, k]) }
            }
            Expr::Call(f, args) => {
                let c = self.call(f, args);
                // A Psych call that became an assignment, used as a value.
                if assigns(&c) {
                    // `setProperty` gives back the value: true is close enough.
                    let gives = matches!(&**f, Expr::Name(n) if n.starts_with("setProperty"));
                    format!("{{ {c}; {} }}", if gives { "true" } else { "none" })
                } else {
                    c
                }
            }
            Expr::Method(o, m, args) => {
                let a = self.args(args);
                let s = self.expr(o);
                if matches!(m.as_str(), "sub" | "upper" | "lower" | "len" | "rep" | "reverse" | "find" | "gsub" | "match" | "gmatch" | "byte" | "format") {
                    let k = self.kind(o);
                    return self.string_method(m, s, k, a);
                }
                let mut all = vec![s.clone()];
                all.extend(a);
                let f = self.call_helper("item", vec![s, quote(m)]);
                format!("({f})({})", all.join(", "))
            }
            Expr::Un(op, x) => {
                let s = if *op == "-" { self.number(x) } else { self.expr(x) };
                match *op {
                    "not" => format!("!({s})"),
                    "-" => format!("(-{s})"),
                    _ if self.kind(x) == Kind::Str => format!("{s}.len()"),
                    _ => self.call_helper("count_of", vec![s]),
                }
            }
            Expr::Bin(op, a, b) => match *op {
                ".." => {
                    let mut parts = vec![];
                    flatten_concat(e, &mut parts);
                    let strs: Vec<String> = parts
                        .into_iter()
                        .map(|p| match p {
                            Expr::Str(s) => quote(s),
                            other => {
                                let k = self.kind(other);
                                let v = self.expr(other);
                                self.text(v, k)
                            }
                        })
                        .collect();
                    let first_is_str = matches!(strs.first(), Some(s) if s.starts_with('"'));
                    if first_is_str {
                        format!("({})", strs.join(" + "))
                    } else {
                        format!("(\"\" + {})", strs.join(" + "))
                    }
                }
                "/" => {
                    let (a, b) = (self.number(a), self.number(b));
                    format!("({a} * 1.0 / {b})")
                }
                "%" => {
                    let (a, b) = (self.number(a), self.number(b));
                    self.call_helper("floor_mod", vec![a, b])
                }
                "^" => {
                    let (a, b) = (self.number(a), self.number(b));
                    format!("({a} * 1.0).pow({b})")
                }
                "==" | "~=" if self.known_function(a, b) => (*op == "~=").to_string(),
                "==" | "~=" if self.rating_check(if *op == "==" { "==" } else { "~=" }, a, b).is_some() => self.rating_check(if *op == "==" { "==" } else { "~=" }, a, b).unwrap(),
                _ => {
                    let sum = matches!(*op, "+" | "-" | "*");
                    let (a, b) = if sum { (self.number(a), self.number(b)) } else { (self.expr(a), self.expr(b)) };
                    let o = match *op {
                        "and" => "&&",
                        "or" => "||",
                        "~=" => "!=",
                        o => o,
                    };
                    format!("({a} {o} {b})")
                }
            },
        }
    }
}

/// `name(` as `name_hx(`, wherever it's a word of its own.
fn rename_call(code: &str, name: &str) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut rest = code;
    while let Some(i) = rest.find(name) {
        let (before, after) = (&rest[..i], &rest[i + name.len()..]);
        out.push_str(before);
        out.push_str(name);
        if after.starts_with('(') && !out[..out.len() - name.len()].ends_with(|c| word(c) || c == '.') {
            out.push_str("_hx");
        }
        rest = after;
    }
    out + rest
}

/// Whether code is an assignment (` = ` outside brackets and text).
fn assigns(code: &str) -> bool {
    let (mut depth, mut text, mut last) = (0, false, ' ');
    for (i, c) in code.char_indices() {
        match c {
            '"' if last != '\\' => text = !text,
            _ if text => {}
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '=' if depth == 0 && last == ' ' && code[i + 1..].starts_with(' ') => return true,
            _ => {}
        }
        last = if last == '\\' { ' ' } else { c };
    }
    false
}

/// Every name the script sets, with what to (`None`: something unclear, as a
/// function's parameter is).
fn kind_block(b: &Block, out: &mut Vec<(String, Option<Expr>)>, any_global: &mut bool) {
    fn func(f: &FuncBody, out: &mut Vec<(String, Option<Expr>)>, g: &mut bool) {
        out.extend(f.params.iter().map(|p| (p.clone(), None)));
        kind_block(&f.body, out, g);
    }
    fn expr(e: &Expr, out: &mut Vec<(String, Option<Expr>)>, g: &mut bool) {
        match e {
            Expr::Func(f) => func(f, out, g),
            Expr::Table(fs) => {
                for f in fs {
                    match f {
                        Field::Pos(e) | Field::Named(_, e) => expr(e, out, g),
                        Field::Keyed(k, v) => {
                            expr(k, out, g);
                            expr(v, out, g);
                        }
                    }
                }
            }
            Expr::Bin(_, a, b) | Expr::Index(a, b) => {
                expr(a, out, g);
                expr(b, out, g);
            }
            Expr::Un(_, a) | Expr::Paren(a) => expr(a, out, g),
            Expr::Call(f, a) | Expr::Method(f, _, a) => {
                expr(f, out, g);
                a.iter().for_each(|x| expr(x, out, g));
            }
            _ => {}
        }
    }
    for s in b {
        match s {
            Stat::Local(names, vals) => {
                vals.iter().for_each(|v| expr(v, out, any_global));
                let spread = vals.len() == 1 && names.len() > 1;
                for (i, n) in names.iter().enumerate() {
                    out.push((n.clone(), if spread { None } else { Some(vals.get(i).cloned().unwrap_or(Expr::Nil)) }));
                }
            }
            Stat::Assign(targets, vals) => {
                vals.iter().for_each(|v| expr(v, out, any_global));
                let spread = vals.len() == 1 && targets.len() > 1;
                for (i, t) in targets.iter().enumerate() {
                    match t {
                        Expr::Name(n) => out.push((n.clone(), if spread { None } else { Some(vals.get(i).cloned().unwrap_or(Expr::Nil)) })),
                        Expr::Index(t, _) if matches!(&**t, Expr::Name(n) if n == "_G") => *any_global = true,
                        t => expr(t, out, any_global),
                    }
                }
            }
            Stat::Call(e) => expr(e, out, any_global),
            Stat::Do(b) => kind_block(b, out, any_global),
            Stat::While(c, b) | Stat::Repeat(b, c) => {
                expr(c, out, any_global);
                kind_block(b, out, any_global);
            }
            Stat::If(arms, other) => {
                for (c, b) in arms {
                    expr(c, out, any_global);
                    kind_block(b, out, any_global);
                }
                if let Some(b) = other {
                    kind_block(b, out, any_global);
                }
            }
            Stat::NumFor(v, a, b, c, body) => {
                [Some(a), Some(b), c.as_ref()].into_iter().flatten().for_each(|e| expr(e, out, any_global));
                // It counts from `a` by `c`.
                out.push((v.clone(), Some(Expr::Bin("+", Box::new(a.clone()), Box::new(c.clone().unwrap_or(Expr::Num(1.0, true)))))));
                kind_block(body, out, any_global);
            }
            Stat::GenFor(vs, es, body) => {
                es.iter().for_each(|e| expr(e, out, any_global));
                out.extend(vs.iter().map(|v| (v.clone(), None)));
                kind_block(body, out, any_global);
            }
            Stat::Function(path, f) => {
                out.push((path[0].clone(), None));
                func(f, out, any_global);
            }
            Stat::LocalFunction(n, f) => {
                out.push((n.clone(), None));
                func(f, out, any_global);
            }
            Stat::Return(vs) => vs.iter().for_each(|e| expr(e, out, any_global)),
            Stat::Break => {}
        }
    }
}

fn flatten_concat<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
    match e {
        Expr::Bin("..", a, b) => {
            flatten_concat(a, out);
            flatten_concat(b, out);
        }
        Expr::Paren(inner) if matches!(**inner, Expr::Bin("..", _, _)) => flatten_concat(inner, out),
        other => out.push(other),
    }
}

/// A pattern argument (already Mixtape) with no Lua magic characters.
fn is_plain_pattern(p: &str) -> bool {
    p.starts_with('"') && !p[1..p.len() - 1].chars().any(|c| "^$()%.[]*+-?".contains(c))
}

/// `args`, cut or padded with `none` to `n`.
fn fit(mut args: Vec<String>, n: usize) -> Vec<String> {
    args.truncate(n);
    while args.len() < n {
        args.push("none".into());
    }
    args
}

/// `a, f(b, c), d` → its top-level arguments.
fn split_args(s: &str) -> Vec<String> {
    let mut out = vec![];
    if s.trim().is_empty() {
        return out;
    }
    let (mut depth, mut cur, mut in_str) = (0i32, String::new(), false);
    for c in s.chars() {
        match c {
            '"' => in_str = !in_str,
            '(' | '[' | '{' if !in_str => depth += 1,
            ')' | ']' | '}' if !in_str => depth -= 1,
            ',' if depth == 0 && !in_str => {
                out.push(cur.trim().to_owned());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur.trim().to_owned());
    out
}

/// Count of each Psych function the script calls, by name (for reports).
pub fn api_calls(src: &str) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    let Ok(tokens) = lexer::lex(src) else { return out };
    for w in tokens.windows(2) {
        if let (lexer::Tok::Name(n), lexer::Tok::Sym("(")) = (&w[0].tok, &w[1].tok) {
            *out.entry(n.clone()).or_default() += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests;
