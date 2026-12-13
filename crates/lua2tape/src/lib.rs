//! lua2tape: Psych Engine Lua scripts → Mixtape (`.tape`).
//!
//! Each Lua script becomes a Mixtape file with one class, extending the
//! engine's `PsychLua` (a `Module` that serves Psych's Lua API and turns the
//! engine's events into Psych's callbacks). The script's own code becomes
//! plain Mixtape: its functions are top-level `fn`s, its globals (and
//! top-level locals) top-level `let mut`s, and its main chunk `lua_main()`,
//! run on the script's `onCreate` as Psych runs it when the script loads.
//! Psych's functions (`setProperty`, `makeLuaSprite`, ...) are calls on
//! `game`, the script object; Psych's variables (`curBeat`, ...) are read
//! from it. Lua's own semantics (tables, `..`, `#`, the `string` / `math` /
//! `table` libraries) come from small `lua_*` helpers written into the file,
//! only those it uses. The file is marked `//! lua-conditions`, so conditions
//! work as in Lua (only `nil` and `false` are false) and `and` / `or` give
//! back values.
//!
//! What isn't translated stops the translation (`goto`, ...) or is listed in
//! [`Translation::unsupported`]: Psych functions the engine doesn't serve yet,
//! multiple return values, varargs.

mod lexer;
mod parser;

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
    /// The Mixtape class's name.
    pub class: String,
    /// Psych functions the script calls, that the engine serves.
    pub api: BTreeSet<String>,
    /// Psych callbacks the script defines.
    pub callbacks: BTreeSet<String>,
    /// What the engine doesn't do yet (Psych functions, Lua features).
    pub unsupported: BTreeSet<String>,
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

/// Psych Lua functions the engine's `PsychLua` serves.
pub const API: &[&str] = &[
    // Properties.
    "getProperty", "setProperty", "getPropertyFromClass", "setPropertyFromClass", "getPropertyFromGroup", "setPropertyFromGroup",
    "getVar", "setVar", "setGlobalFromScript", "getGlobalFromScript",
    // Sprites.
    "makeLuaSprite", "makeAnimatedLuaSprite", "makeGraphic", "addLuaSprite", "removeLuaSprite", "luaSpriteExists",
    "addAnimationByPrefix", "addAnimationByIndices", "addAnimationByIndicesLoop", "addAnimation", "addOffset", "playAnim", "objectPlayAnimation",
    "luaSpritePlayAnimation", "luaSpriteAddAnimationByPrefix", "setScrollFactor", "scaleObject", "setGraphicSize", "updateHitbox", "screenCenter",
    "setObjectCamera", "setObjectOrder", "getObjectOrder", "setBlendMode", "objectsOverlap", "getMidpointX", "getMidpointY", "getGraphicMidpointX",
    "getGraphicMidpointY", "getScreenPositionX", "getScreenPositionY", "loadGraphic", "loadFrames", "setColor",
    // Texts.
    "makeLuaText", "addLuaText", "removeLuaText", "setTextString", "setTextSize", "setTextColor", "setTextFont", "setTextWidth", "setTextAlignment",
    "setTextBorder", "getTextString", "luaTextExists",
    // Tweens and timers.
    "doTweenX", "doTweenY", "doTweenAngle", "doTweenAlpha", "doTweenZoom", "doTweenColor", "startTween", "cancelTween", "noteTweenX", "noteTweenY",
    "noteTweenAngle", "noteTweenAlpha", "noteTweenDirection", "runTimer", "cancelTimer",
    // Characters and the camera.
    "characterPlayAnim", "characterDance", "triggerEvent", "cameraFlash", "cameraShake", "cameraFade", "cameraSetTarget", "setCameraScroll",
    "getCameraFollowX", "getCameraFollowY",
    // Song and game.
    "startVideo", "playSound", "playMusic", "stopSound", "soundFadeIn", "soundFadeOut", "setSoundVolume", "getSoundVolume", "pauseSound", "resumeSound",
    "precacheImage", "precacheSound", "precacheMusic", "getSongPosition", "setHealth", "getHealth", "addHealth", "setScore", "addScore", "getScore",
    "setMisses", "addMisses", "getMisses", "setHits", "addHits", "getHits", "getRandomInt", "getRandomFloat", "getRandomBool", "debugPrint", "close",
    "endSong", "restartSong", "exitSong", "keyJustPressed", "keyPressed", "keyReleased", "keyboardJustPressed", "keyboardPressed", "keyboardReleased",
    "getColorFromHex", "callOnLuas", "callScript", "setHealthBarColors", "setTimeBarColors", "changeIcon", "getCharacterX", "getCharacterY",
    "setCharacterX", "setCharacterY", "stringStartsWith", "stringEndsWith", "stringSplit", "stringTrim", "getDataFromSave", "setDataFromSave",
    "initSaveData", "flushSaveData", "addLuaScript", "addHaxeLibrary", "runHaxeCode", "setOnLuas", "isRunning", "getRunningScripts", "getSongName",
    "musicFadeIn", "musicFadeOut", "startDialogue", "addCharacterToList",
    // More of Psych 0.6-1.0's functions.
    "luaSpriteMakeGraphic", "luaSpriteAddAnimationByIndices", "luaSoundExists", "callMethod", "callMethodFromClass", "createInstance", "addInstance",
    "isRoomConnected", "playsAsBF", "send", "makeVideoSprite", "initLuaShader", "setSpriteShader", "removeSpriteShader", "setShaderFloat", "setShaderInt", "setShaderBool",
    "setShaderFloatArray", "setShaderIntArray", "setShaderBoolArray", "setShaderSampler2D", "getShaderFloat", "getShaderInt", "getShaderBool",
    "getShaderFloatArray", "getShaderIntArray", "getShaderBoolArray",
    "removeLuaScript", "openCustomSubstate", "closeCustomSubstate", "insertToCustomSubstate", "getTextSize", "getTextWidth",
    "setTextHeight", "setTextAutoSize", "getTextFont", "setTextItalic", "soundFadeCancel", "getSoundTime", "setSoundTime", "getSoundPitch",
    "setSoundPitch", "anyGamepadJustPressed", "anyGamepadPressed", "anyGamepadReleased", "gamepadJustPressed", "gamepadPressed",
    "gamepadReleased", "gamepadAnalogX", "gamepadAnalogY", "getMouseX", "getMouseY", "mouseClicked", "mousePressed", "mouseReleased",
    "eraseSaveData", "getModSetting", "checkFileExists", "getTextFromFile", "directoryFileList", "saveFile", "deleteFile", "loadSong",
    "startCountdown", "setRatingPercent", "setRatingName", "setRatingFC", "updateScoreText", "getCameraScrollX", "getCameraScrollY",
    "addCameraScroll", "setCameraFollowPoint", "addCameraFollowPoint", "getColorFromName", "getColorFromString", "FlxColor",
    "loadMultipleFrames", "updateHitboxFromGroup", "addToGroup", "removeFromGroup", "setLuaSpriteCamera", "setLuaSpriteScrollFactor",
    "scaleLuaSprite", "getPropertyLuaSprite", "setPropertyLuaSprite", "runHaxeFunction",
    // Psych 1.0's Adobe Animate atlases.
    "makeFlxAnimateSprite", "loadAnimateAtlas", "addAnimationBySymbol", "addAnimationBySymbolIndices",
];

/// Psych's own variables: read from the script object.
const PSYCH_VARS: &[&str] = &[
    "curBpm", "loadedSongName", "loadedSongPath", "difficultyNameTranslation", "deaths", "totalNotesHit", "totalPlayed", "chartPath", "noteSkin",
    "noteSkinPostfix", "splashSkinPostfix", "splashSkin", "splashAlpha",
    "curBeat", "curStep", "curSection", "curDecBeat", "curDecStep", "songPosition", "crochet", "stepCrochet", "bpm", "scrollSpeed", "songLength",
    "songName", "songPath", "difficulty", "difficultyName", "difficultyPath", "isStoryMode", "weekRaw", "week", "seenCutscene", "hasVocals",
    "screenWidth", "screenHeight", "cameraX", "cameraY", "startedCountdown", "inGameOver", "mustHitSection", "altAnim", "gfSection",
    "boyfriendName", "dadName", "gfName", "curStage", "defaultBoyfriendX", "defaultBoyfriendY", "defaultOpponentX", "defaultOpponentY",
    "defaultGirlfriendX", "defaultGirlfriendY", "downscroll", "middlescroll", "framerate", "ghostTapping", "hideHud", "timeBarType",
    "scoreZoom", "cameraZoomOnBeat", "flashingLights", "noteOffset", "healthBarAlpha", "noResetButton", "lowQuality", "shadersEnabled",
    "version", "psychVersion", "luaDebugMode", "luaDeprecatedWarnings", "score", "misses", "hits", "combo", "rating", "ratingName", "ratingFC",
    "botPlay", "practice", "healthGainMult", "healthLossMult", "instakillOnMiss", "playbackRate", "guitarHeroSustains", "buildTarget",
    "scriptName", "currentModDirectory", "modFolder", "antialiasing", "onlinePlay", "localPlay", "leftSide", "runningUMM", "Hosting",
    "defaultPlayerStrumX0", "defaultPlayerStrumX1", "defaultPlayerStrumX2", "defaultPlayerStrumX3", "defaultPlayerStrumY0",
    "defaultPlayerStrumY1", "defaultPlayerStrumY2", "defaultPlayerStrumY3", "defaultOpponentStrumX0", "defaultOpponentStrumX1",
    "defaultOpponentStrumX2", "defaultOpponentStrumX3", "defaultOpponentStrumY0", "defaultOpponentStrumY1", "defaultOpponentStrumY2",
    "defaultOpponentStrumY3",
];

/// Mixtape's keywords (and the words it reserves to explain other languages).
const RESERVED: &[&str] = &[
    "let", "mut", "fn", "return", "if", "else", "while", "loop", "for", "in", "break", "continue", "match", "true", "false", "none", "struct", "enum",
    "impl", "self", "Self", "use", "class", "static", "super", "as", "null", "var", "function", "elif", "and", "or", "not", "this", "game", "_",
];

/// Translate a Psych Lua script. `file` is its path in the mod (for
/// messages and the class name).
pub fn translate(src: &str, file: &str, scope: &Scope) -> Result<Translation, String> {
    let src = src.trim_start_matches('\u{feff}');
    let tokens = lexer::lex(src).map_err(|e| format!("{file}: {e}"))?;
    let block = parser::parse(tokens).map_err(|e| format!("{file}: {e}"))?;
    let mut em = Emitter::new(file);
    em.collect(&block);
    let class = class_name(file);
    let tape = em.emit_file(&block, &class, scope);
    // Anything the translator wrote that Mixtape can't compile is a bug here;
    // say so rather than writing a script that won't load.
    let mut vm = mixtape::Vm::new();
    vm.compile(file, &tape).map_err(|e| format!("{file}: the translation doesn't compile (a lua2tape bug): {}", e.to_string().lines().next().unwrap_or("")))?;
    Ok(Translation { tape, class, api: em.api, callbacks: em.callbacks, unsupported: em.unsupported })
}

/// `data/pissy-rivals/video.lua` → `PsychLua_data_pissy_rivals_video`.
pub fn class_name(file: &str) -> String {
    let stem = file.trim_end_matches(".lua").trim_end_matches(".LUA");
    let mut s = String::from("PsychLua_");
    for c in stem.chars() {
        s.push(if c.is_ascii_alphanumeric() { c } else { '_' });
    }
    s
}

fn mangle(n: &str) -> String {
    if n == "_" {
        return "dummy_".into();
    }
    if RESERVED.contains(&n) || n.starts_with("lua_") || n.ends_with('_') {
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

/// The `lua_*` helpers: (name, arity, Mixtape source, helpers it uses).
const HELPERS: &[(&str, usize, &str, &[&str])] = &[
    (
        "lua_str",
        1,
        "// Lua's tostring.
fn lua_str(v) {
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
        "lua_num",
        1,
        "// Lua's tonumber.
fn lua_num(v) {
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
        "lua_type",
        1,
        "// Lua's type.
fn lua_type(v) {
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
        "lua_key",
        1,
        "// A table key as Lua keeps it: 2.0 is 2.
fn lua_key(k) {
    if type_of(k) == \"float\" && k == k.floor() {
        return k.to_int();
    }
    k
}",
        &[],
    ),
    (
        "lua_get",
        2,
        "// t[k], or nil.
fn lua_get(t, k) {
    let ty = type_of(t);
    if ty == \"map\" {
        return t.get(lua_key(k));
    }
    if ty == \"none\" || ty == \"string\" || ty == \"int\" || ty == \"float\" || ty == \"bool\" || ty == \"fn\" {
        return none;
    }
    if ty == \"list\" {
        return t.get(lua_key(k) - 1);
    }
    t[k]
}",
        &["lua_key"],
    ),
    (
        "lua_set",
        3,
        "// t[k] = v (nil removes it).
fn lua_set(mut t, k, v) {
    let ty = type_of(t);
    if ty == \"map\" {
        if v == none {
            t.remove(lua_key(k));
        } else {
            t[lua_key(k)] = v;
        }
        return;
    }
    if ty == \"list\" {
        t[lua_key(k) - 1] = v;
        return;
    }
    t[k] = v;
}",
        &["lua_key"],
    ),
    (
        "lua_len",
        1,
        "// #t.
fn lua_len(t) {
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
        "lua_mod",
        2,
        "// a % b, rounding down as Lua does.
fn lua_mod(a, b) {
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
    ("lua_pow", 2, "fn lua_pow(a, b) {\n    (a * 1.0).pow(b)\n}", &[]),
    (
        "lua_pairs",
        1,
        "// pairs(t): [key, value] pairs.
fn lua_pairs(t) {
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
        "lua_ipairs",
        1,
        "// ipairs(t): [index, value] from 1 to the first nil.
fn lua_ipairs(t) {
    let mut out = [];
    let mut i = 1;
    loop {
        let v = lua_get(t, i);
        if v == none {
            break;
        }
        out.push([i, v]);
        i += 1;
    }
    out
}",
        &["lua_get"],
    ),
    (
        "lua_insert",
        3,
        "// table.insert(t, v) / table.insert(t, pos, v).
fn lua_insert(t, a, b) {
    let n = lua_len(t);
    if b == none {
        lua_set(t, n + 1, a);
        return;
    }
    let mut i = n;
    while i >= a {
        lua_set(t, i + 1, lua_get(t, i));
        i -= 1;
    }
    lua_set(t, a, b);
}",
        &["lua_len", "lua_set", "lua_get"],
    ),
    (
        "lua_remove",
        2,
        "// table.remove(t, pos): the removed value.
fn lua_remove(t, pos) {
    let n = lua_len(t);
    let mut i = if pos == none { n } else { pos };
    let v = lua_get(t, i);
    while i < n {
        lua_set(t, i, lua_get(t, i + 1));
        i += 1;
    }
    if n > 0 {
        lua_set(t, n, none);
    }
    v
}",
        &["lua_len", "lua_set", "lua_get"],
    ),
    (
        "lua_concat",
        2,
        "// table.concat(t, sep).
fn lua_concat(t, sep) {
    let mut out = \"\";
    let s = if sep == none { \"\" } else { sep };
    for (i, v) in lua_ipairs(t) {
        if i > 1 {
            out = out + s;
        }
        out = out + lua_str(v);
    }
    out
}",
        &["lua_ipairs", "lua_str"],
    ),
    (
        "lua_sub",
        3,
        "// string.sub(s, i, j): 1-based, negative from the end.
fn lua_sub(s, i, j) {
    let s = lua_str(s);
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
        &["lua_str"],
    ),
    (
        "lua_find",
        4,
        "// string.find(s, text, init): plain text only; the start (1-based) or nil.
fn lua_find(s, p, init, plain) {
    let s = lua_str(s);
    if plain != true && plain != none {
        let m = lua_pattern(s, lua_str(p), if init == none { 1 } else { init }, false);
        return if m == none { none } else { m[0] };
    }
    let from = if init == none { 0 } else { max(init.to_int() - 1, 0) };
    if from > s.len() {
        return none;
    }
    if plain == none {
        let m = lua_pattern(s, lua_str(p), from + 1, false);
        return if m == none { none } else { m[0] };
    }
    let i = s.slice(from, s.len()).find(lua_str(p));
    if i == none {
        return none;
    }
    from + i + 1
}",
        &["lua_str"],
    ),
    (
        "lua_match",
        3,
        "// string.match(s, pattern, init): the first capture (or the whole match).
fn lua_match(s, p, init) {
    let m = lua_pattern(lua_str(s), lua_str(p), if init == none { 1 } else { init }, false);
    if m == none { none } else { m[2] }
}",
        &["lua_str"],
    ),
    (
        "lua_gmatch",
        2,
        "// string.gmatch(s, pattern): every match's captures, as lists.
fn lua_gmatch(s, p) {
    let s = lua_str(s);
    let p = lua_str(p);
    let mut out = [];
    let mut pos = 1;
    let mut last = -1;
    while pos <= s.len() + 1 {
        let m = lua_pattern(s, p, pos, true);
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
        &["lua_str"],
    ),
    (
        "lua_gsub",
        4,
        "// string.gsub(s, pattern, repl, n): repl is text (`%1` for captures),
// a table or a function.
fn lua_gsub(s, p, r, n) {
    let s = lua_str(s);
    let p = lua_str(p);
    let anchor = p.starts_with(\"^\");
    let mut out = \"\";
    let mut pos = 1;
    let mut last = -1;
    let mut count = 0;
    while n == none || count < n {
        let m = lua_pattern(s, p, pos, true);
        if m != none && m[1] != last {
            count += 1;
            let whole = s.slice(m[0] - 1, m[1]);
            let c = m.slice(2, m.len());
            let mut v = none;
            let t = type_of(r);
            if t == \"string\" || t == \"int\" || t == \"float\" {
                let rs = lua_str(r);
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
                            v += lua_str(if k < c.len() { c[k] } else { whole });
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
            out += if v == none || v == false { whole } else { lua_str(v) };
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
        &["lua_str"],
    ),
    (
        "lua_rep",
        2,
        "fn lua_rep(s, n) {\n    lua_str(s).repeat(max(n.to_int(), 0))\n}",
        &["lua_str"],
    ),
    (
        "lua_random",
        2,
        "// math.random(), math.random(n), math.random(a, b).
fn lua_random(a, b) {
    if a == none {
        return random();
    }
    if b == none {
        return random(1, a.to_int());
    }
    random(a.to_int(), b.to_int())
}",
        &[],
    ),
    (
        "lua_format",
        2,
        "// string.format(fmt, args): %s %d %i %f %.Nf %x %%.
fn lua_format(fmt, args) {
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
        if k == \"d\" || k == \"i\" {
            out = out + (v * 1.0).floor().to_int();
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
            out = out + t;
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
            out = out + if k == \"X\" { h.to_upper() } else { h };
        } else {
            out = out + lua_str(v);
        }
    }
    out
}",
        &["lua_str"],
    ),
    (
        "lua_byte",
        2,
        "// string.byte(s, i) for ASCII text.
fn lua_byte(s, i) {
    let c = lua_sub(s, if i == none { 1 } else { i }, if i == none { 1 } else { i });
    let table = \" !\\\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\\\]^_`abcdefghijklmnopqrstuvwxyz{{|}~\";
    let f = table.find(c);
    if f == none { none } else { f + 32 }
}",
        &["lua_sub"],
    ),
];

fn helper(name: &str) -> Option<&'static (&'static str, usize, &'static str, &'static [&'static str])> {
    HELPERS.iter().find(|h| h.0 == name)
}

struct Emitter {
    file: String,
    /// Top-level functions: name → number of parameters.
    funcs: HashMap<String, usize>,
    /// The script's globals (and top-level locals).
    globals: BTreeSet<String>,
    /// Local scopes while emitting a function.
    scopes: Vec<HashSet<String>>,
    helpers: BTreeSet<&'static str>,
    api: BTreeSet<String>,
    callbacks: BTreeSet<String>,
    unsupported: BTreeSet<String>,
    tmp: usize,
    out: String,
    indent: usize,
    /// The script reads or writes `_G[...]`: emit `lua_G_get` / `lua_G_set`.
    uses_g: bool,
    /// The next closure is a Psych callback set at run time: give it this many parameters.
    closure_arity: Option<usize>,
    /// Names holding LuaJIT's `require("ffi")` (or what came of it): native
    /// code the engine never runs, so their calls do nothing.
    native: HashSet<String>,
}

impl Emitter {
    fn new(file: &str) -> Self {
        Self {
            file: file.to_owned(),
            funcs: HashMap::new(),
            globals: BTreeSet::new(),
            scopes: vec![],
            helpers: BTreeSet::new(),
            api: BTreeSet::new(),
            callbacks: BTreeSet::new(),
            unsupported: BTreeSet::new(),
            native: HashSet::new(),
            tmp: 0,
            out: String::new(),
            indent: 0,
            uses_g: false,
            closure_arity: None,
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
        // A name that's both a top-level function and a reassigned global
        // stays a function (the reassignment is rare and kept as written).
        for f in self.funcs.keys() {
            self.globals.remove(f);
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
        format!("lua_{base}{}", self.tmp)
    }

    fn emit_file(&mut self, block: &Block, class: &str, scope: &Scope) -> String {
        let (kind, target) = scope.parts();
        let mut head = String::new();
        let _ = writeln!(head, "// {} in Mixtape, translated by RM Engine from the Psych Engine mod's Lua script.", self.file);
        let _ = writeln!(head, "// Edit freely. Psych's functions are called on `game` (see the engine's PsychLua);");
        let _ = writeln!(head, "// conditions work as in Lua here: only `none` and `false` are false.");
        let _ = writeln!(head, "//! lua-conditions");
        head.push('\n');

        // The script object, then the script's globals.
        let mut body = String::new();
        body.push_str("// The script object: Psych's functions and variables.\nlet mut game = none;\n");
        if !self.globals.is_empty() {
            body.push_str("\n// The script's variables.\n");
            for g in self.globals.clone() {
                let _ = writeln!(body, "let mut {} = none;", mangle(&g));
            }
        }

        // Functions, then the main chunk.
        let mut main = vec![];
        for s in block {
            match s {
                Stat::Function(path, f) if path.len() == 1 => {
                    self.out.clear();
                    let name = path[0].clone();
                    self.function(&mangle(&name), f);
                    body.push('\n');
                    body.push_str(&self.out);
                }
                Stat::LocalFunction(name, f) => {
                    self.out.clear();
                    self.function(&mangle(name), f);
                    body.push('\n');
                    body.push_str(&self.out);
                }
                other => main.push(other.clone()),
            }
        }
        self.out.clear();
        self.line("// The script's main chunk, run when it loads.");
        self.line("fn lua_main() {");
        self.indent += 1;
        self.scopes.push(HashSet::new());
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
        body.push('\n');
        body.push_str(&self.out);

        // The class.
        self.out.clear();
        self.line(&format!("class {class}: PsychLua {{"));
        self.indent += 1;
        self.line("fn new(&mut self) {");
        self.indent += 1;
        self.line(&format!("super.new({}, {}, {});", quote(&format!("psych-lua:{}", self.file)), quote(kind), quote(&target)));
        self.line("game = self;");
        self.indent -= 1;
        self.line("}");
        self.line("");
        self.line("fn luaMain(&mut self) {");
        self.line("    lua_main();");
        self.line("}");
        for (cb, params) in CALLBACKS {
            let ps: Vec<String> = params.iter().map(|p| mangle(p)).collect();
            let sig = if ps.is_empty() { "&mut self".to_owned() } else { format!("&mut self, {}", ps.join(", ")) };
            if let Some(&arity) = self.funcs.get(*cb) {
                self.callbacks.insert((*cb).to_owned());
                self.line("");
                self.line(&format!("fn psych_{cb}({sig}) {{"));
                self.line(&format!("    return {}({});", mangle(cb), fit(ps.clone(), arity).join(", ")));
                self.line("}");
            } else if self.globals.contains(*cb) {
                // Set at run time (`function onX() ... end` inside another function).
                self.callbacks.insert((*cb).to_owned());
                self.line("");
                self.line(&format!("fn psych_{cb}({sig}) {{"));
                self.line(&format!("    if {} != none {{", mangle(cb)));
                self.line(&format!("        return {}({});", mangle(cb), ps.join(", ")));
                self.line("    }");
                self.line("    none");
                self.line("}");
            }
        }
        // `callOnLuas` / `callScript`: any of the script's functions, by name.
        let mut names: Vec<(String, usize)> = self.funcs.iter().map(|(k, v)| (k.clone(), *v)).collect();
        names.sort();
        if !names.is_empty() {
            self.line("");
            self.line("fn luaCall(&mut self, name, a, b, c, d, e) {");
            self.indent += 1;
            self.line("let args = [a, b, c, d, e];");
            for (n, arity) in &names {
                let args: Vec<String> = (0..*arity).map(|i| if i < 5 { format!("args[{i}]") } else { "none".into() }).collect();
                self.line(&format!("if name == {} {{", quote(n)));
                self.line(&format!("    return {}({});", mangle(n), args.join(", ")));
                self.line("}");
            }
            self.line("none");
            self.indent -= 1;
            self.line("}");
        }
        self.indent -= 1;
        self.line("}");
        let class_src = std::mem::take(&mut self.out);

        // Helpers last, so they're out of the way.
        let mut helpers = String::new();
        for h in &self.helpers {
            if let Some(src) = helper(h) {
                helpers.push('\n');
                helpers.push_str(src.2);
                helpers.push('\n');
            }
        }
        if self.uses_g {
            // `_G[name]`: the script's globals by name, else Psych's variables.
            let globals: Vec<String> = self.globals.iter().filter(|g| *g != "_G").cloned().collect();
            helpers.push_str("\nfn lua_G_get(k) {\n");
            for g in &globals {
                let _ = writeln!(helpers, "    if k == {} {{ return {}; }}", quote(g), mangle(g));
            }
            helpers.push_str("    game.psychVar(\"\" + k)\n}\n");
            helpers.push_str("\nfn lua_G_set(k, v) {\n");
            for g in &globals {
                let _ = writeln!(helpers, "    if k == {} {{ {} = v; return; }}", quote(g), mangle(g));
            }
            helpers.push_str("    game.setVar(\"\" + k, v);\n}\n");
        }
        let mut file = head;
        file.push_str(&body);
        file.push('\n');
        file.push_str(&class_src);
        if !helpers.is_empty() {
            file.push_str("\n// Lua's own semantics.");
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
    fn assign_to(&mut self, target: &Expr, v: String) -> String {
        match target {
            Expr::Name(n) => format!("{} = {v};", self.name_target(n)),
            Expr::Index(t, k) if self.is_g(t) => {
                self.uses_g = true;
                let k = self.expr(k);
                format!("lua_G_set({k}, {v});")
            }
            Expr::Index(t, k) => {
                let t = self.expr(t);
                let k = self.expr(k);
                format!("{};", self.call_helper("lua_set", vec![t, k, v]))
            }
            _ => format!("// can't assign to this: {v};"),
        }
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
            Stat::Call(e) if self.is_native(e) => {
                self.unsupported.insert("LuaJIT `ffi` (native code; its calls are skipped)".into());
                return;
            }
            _ => {}
        }
        match s {
            Stat::Local(names, vals) => {
                let mut vs: Vec<String> = vals.iter().map(|v| self.expr(v)).collect();
                if vals.len() == 1 && names.len() > 1 && matches!(vals[0], Expr::Call(..) | Expr::Method(..)) {
                    self.unsupported.insert("multiple return values".into());
                }
                vs.resize(names.len(), "none".into());
                for (n, v) in names.iter().zip(vs) {
                    self.declare(n);
                    self.line(&format!("let mut {} = {v};", mangle(n)));
                }
            }
            Stat::Assign(targets, vals) => {
                let mut vs: Vec<String> = vals.iter().map(|v| self.expr(v)).collect();
                if vals.len() == 1 && targets.len() > 1 && matches!(vals[0], Expr::Call(..) | Expr::Method(..)) {
                    self.unsupported.insert("multiple return values".into());
                }
                vs.resize(targets.len(), "none".into());
                if targets.len() == 1 {
                    let a = self.assign_to(&targets[0], vs.remove(0));
                    self.line(&a);
                } else {
                    // Lua evaluates every value before assigning.
                    let tmps: Vec<String> = vs
                        .into_iter()
                        .map(|v| {
                            let t = self.fresh("v");
                            self.line(&format!("let {t} = {v};"));
                            t
                        })
                        .collect();
                    for (t, v) in targets.iter().zip(tmps) {
                        let a = self.assign_to(t, v);
                        self.line(&a);
                    }
                }
            }
            Stat::Call(e) => {
                let c = self.expr(e);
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
                let (a, b) = (self.expr(a), self.expr(b));
                let i = self.fresh("i");
                let e = self.fresh("end");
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
                        Some(format!("@gmatch:{}", self.call_helper("lua_gmatch", vec![s0, p0])))
                    }
                    [Expr::Call(f, args)] => match (&**f, args.as_slice()) {
                        (Expr::Name(n), [t]) if (n == "pairs" || n == "ipairs") && !self.is_local(n) => {
                            let t = self.expr(t);
                            Some(self.call_helper(if n == "pairs" { "lua_pairs" } else { "lua_ipairs" }, vec![t]))
                        }
                        _ => None,
                    },
                    [Expr::Method(o, m, args)] if m == "gmatch" => {
                        let (o, a) = (self.expr(o), self.args(args));
                        Some(format!("@gmatch:{}", self.call_helper("lua_gmatch", vec![o, a.into_iter().next().unwrap_or_else(|| "none".into())])))
                    }
                    _ => None,
                };
                if let Some(g) = iter.as_deref().and_then(|i| i.strip_prefix("@gmatch:")) {
                    // `for a, b in s:gmatch(p)`: each match's captures.
                    let m = self.fresh("m");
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
                    let a = self.assign_to(&target, c);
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
            "Function_Stop" => return quote("##PSYCHLUA_FUNCTIONSTOP"),
            "Function_Continue" => return quote("##PSYCHLUA_FUNCTIONCONTINUE"),
            "Function_StopLua" => return quote("##PSYCHLUA_FUNCTIONSTOPLUA"),
            "Function_StopHScript" => return quote("##PSYCHLUA_FUNCTIONSTOPHSCRIPT"),
            "Function_StopAll" => return quote("##PSYCHLUA_FUNCTIONSTOPALL"),
            _ => {}
        }
        if !PSYCH_VARS.contains(&n) && PSYCH_ALL_VARS.contains(&n) {
            // A Psych variable the engine doesn't serve yet. (Any other global
            // nothing sets is nil, as in Psych, unless another script shares it.)
            self.unsupported.insert(format!("Psych variable `{n}`"));
        }
        format!("game.psychVar({})", quote(n))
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
            let a = self.args(args);
            let first = a.first().cloned().unwrap_or_else(|| "none".into());
            return match n.as_str() {
                "print" => format!("trace({})", a.iter().map(|x| self.call_helper("lua_str", vec![x.clone()])).collect::<Vec<_>>().join(", ")),
                "tostring" => self.call_helper("lua_str", vec![first]),
                "tonumber" => self.call_helper("lua_num", vec![first]),
                "type" => self.call_helper("lua_type", vec![first]),
                "pairs" => self.call_helper("lua_pairs", vec![first]),
                "ipairs" => self.call_helper("lua_ipairs", vec![first]),
                "assert" => first,
                "error" => format!("game.luaError({first})"),
                "unpack" | "setmetatable" | "rawget" | "rawset" | "require" | "pcall" | "select" | "next" | "loadstring" | "dofile" | "getmetatable" => {
                    self.unsupported.insert(format!("Lua `{n}`"));
                    format!("game.unsupported({})", quote(n))
                }
                _ if API.contains(&n.as_str()) => {
                    self.api.insert(n.clone());
                    format!("game.{n}({})", a.join(", "))
                }
                _ => {
                    // Unless HScript made it (`createGlobalCallback`) by the time it's called.
                    self.unsupported.insert(format!("Psych `{n}`"));
                    format!("game.luaCustom({}, [{}])", quote(n), a.join(", "))
                }
            };
        }
        if let Expr::Index(lib, key) = f {
            if let (Expr::Name(l), Expr::Str(k)) = (&**lib, &**key) {
                if !self.is_local(l) && !self.globals.contains(l) && matches!(l.as_str(), "math" | "string" | "table" | "os") {
                    let a = self.args(args);
                    return self.library(l, k, a);
                }
            }
        }
        let fv = self.expr(f);
        let a = self.args(args).join(", ");
        format!("({fv})({a})")
    }

    fn library(&mut self, lib: &str, f: &str, a: Vec<String>) -> String {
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
            ("math", "pow") => self.call_helper("lua_pow", vec![x(0), x(1)]),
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
            ("math", "random") => self.call_helper("lua_random", vec![x(0), x(1)]),
            ("math", "randomseed") => "none".into(),
            ("string", "format") => {
                let rest = a.iter().skip(1).cloned().collect::<Vec<_>>().join(", ");
                self.call_helper("lua_format", vec![x(0), format!("[{rest}]")])
            }
            ("string", m) => self.string_method(m, x(0), a.into_iter().skip(1).collect()),
            ("table", "insert") => self.call_helper("lua_insert", vec![x(0), x(1), x(2)]),
            ("table", "remove") => self.call_helper("lua_remove", vec![x(0), x(1)]),
            ("table", "concat") => self.call_helper("lua_concat", vec![x(0), x(1)]),
            ("table", "getn") => self.call_helper("lua_len", vec![x(0)]),
            ("os", "time" | "clock" | "date") => format!("game.luaOs({})", quote(f)),
            _ => {
                self.unsupported.insert(format!("Lua `{lib}.{f}`"));
                format!("game.unsupported({})", quote(&format!("{lib}.{f}")))
            }
        }
    }

    fn string_method(&mut self, m: &str, s: String, a: Vec<String>) -> String {
        let x = |i: usize| a.get(i).cloned().unwrap_or_else(|| "none".into());
        match m {
            "sub" => self.call_helper("lua_sub", vec![s, x(0), x(1)]),
            "upper" => format!("{}.to_upper()", self.call_helper("lua_str", vec![s])),
            "lower" => format!("{}.to_lower()", self.call_helper("lua_str", vec![s])),
            "len" => self.call_helper("lua_len", vec![s]),
            "rep" => self.call_helper("lua_rep", vec![s, x(0)]),
            "reverse" => format!("{}.chars().reverse().join(\"\")", self.call_helper("lua_str", vec![s])),
            "find" => {
                // A plain-text search when it says so or has no magic characters.
                let plain = if x(2) == "true" || a.get(0).is_some_and(|p| is_plain_pattern(p)) { "true".to_owned() } else if x(2) == "none" { "false".to_owned() } else { x(2) };
                self.call_helper("lua_find", vec![s, x(0), x(1), plain])
            }
            "match" => self.call_helper("lua_match", vec![s, x(0), x(1)]),
            "gmatch" => self.call_helper("lua_gmatch", vec![s, x(0)]),
            "gsub" => self.call_helper("lua_gsub", vec![s, x(0), x(1), x(2)]),
            "byte" => self.call_helper("lua_byte", vec![s, x(0)]),
            "format" => {
                let rest = a.join(", ");
                self.call_helper("lua_format", vec![s, format!("[{rest}]")])
            }
            _ => {
                self.unsupported.insert(format!("Lua `string.{m}`"));
                format!("game.unsupported({})", quote(&format!("string.{m}")))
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
                                    format!("({})", self.call_helper("lua_key", vec![k]))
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
                format!("lua_G_get({k})")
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
                let t = self.expr(t);
                let k = self.expr(k);
                self.call_helper("lua_get", vec![t, k])
            }
            Expr::Call(f, args) => self.call(f, args),
            Expr::Method(o, m, args) => {
                let a = self.args(args);
                let s = self.expr(o);
                if matches!(m.as_str(), "sub" | "upper" | "lower" | "len" | "rep" | "reverse" | "find" | "gsub" | "match" | "gmatch" | "byte" | "format") {
                    return self.string_method(m, s, a);
                }
                let mut all = vec![s.clone()];
                all.extend(a);
                let f = self.call_helper("lua_get", vec![s, quote(m)]);
                format!("({f})({})", all.join(", "))
            }
            Expr::Un(op, x) => {
                let s = self.expr(x);
                match *op {
                    "not" => format!("!({s})"),
                    "-" => format!("(-{s})"),
                    _ => self.call_helper("lua_len", vec![s]),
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
                                let v = self.expr(other);
                                self.call_helper("lua_str", vec![v])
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
                    let (a, b) = (self.expr(a), self.expr(b));
                    format!("({a} * 1.0 / {b})")
                }
                "%" => {
                    let (a, b) = (self.expr(a), self.expr(b));
                    self.call_helper("lua_mod", vec![a, b])
                }
                "^" => {
                    let (a, b) = (self.expr(a), self.expr(b));
                    self.call_helper("lua_pow", vec![a, b])
                }
                _ => {
                    let (a, b) = (self.expr(a), self.expr(b));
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
