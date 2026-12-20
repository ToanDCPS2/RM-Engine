// RM Engine's base for Psych Engine Lua scripts translated by lua2tape (when a
// Psych mod is converted into an RM Engine mod). Each translated script is a
// class extending PsychLua: a Module that is on only for its song, stage or
// character, turns the engine's events into Psych's callbacks
// (`psych_onBeatHit`, `psych_goodNoteHit`, ...) and serves Psych's Lua
// functions (`setProperty`, `makeLuaSprite`, `doTweenX`, ...) on the engine's
// own objects.
//
// Psych and the engine share world coordinates for sprites, and health runs
// 0 to 2 in both. Characters stand differently (the converter bakes Psych's
// placement into their offsets), so a character's x / y are shifted by
// where Psych would have put it.

use flixel::FlxCamera;
use rm::ModSave;
use flixel::FlxG;
use flixel::math::FlxPoint;
use flixel::text::FlxText;
use flixel::addons::display::FlxRuntimeShader;
use flixel::tweens::FlxEase;
use flixel::tweens::FlxTween;
use flixel::util::FlxTimer;
use funkin::Conductor;
use funkin::data::character::CharacterData::CharacterDataParser;
use funkin::Paths;
use funkin::Preferences;
use funkin::audio::FunkinSound;
use funkin::graphics::FunkinSprite;
use funkin::graphics::video::FunkinVideoSprite;
use funkin::play::GameOverSubState;
use funkin::play::PlayState;
use funkin::play::PlayStatePlaylist;
use funkin::play::cutscene::VideoCutscene;
use funkin::save::Save;
use openfl::utils::Assets;
use Reflect;
use haxe::Json;
use PsychRuntime;

// Lua functions HScript made (`createGlobalCallback`), by name.
let mut luaCustomFns = #{};
// `runHaxeCode`: per Lua script (by file) its HScript objects by code and in
// order made, and the `varsToBring` of the run going on. (Kept here: a map
// can't sit in a field of these engine-backed objects.)
let mut luaHxByFile = #{};
let mut luaHxListByFile = #{};
let mut hxBroughtNow = #{};

// Shared by every Lua script in the song, as in Psych: objects by tag, tweens
// and timers by tag, and variables set with `setVar` / `setOnLuas`.
let mut objects = #{};
let mut tweens = #{};
let mut timers = #{};
let mut vars = #{};
let mut scripts = [];
// Sustain pieces still to hit: [time, player's, direction, note type, script].
let mut holds = [];
let mut warned = #{};
// Psych's `defaultPlayerStrumX0` ...: where each strum was when the countdown began.
let mut strumDefaults = [];
// The chart's notes as `[note, isPlayer]` (`unspawnNotes`), built when first asked for.
let mut chartNotes = none;
// Every translated script, on or not (`addLuaScript` turns one on by path).
let mut allScripts = [];
// Lua texts and tagged sounds by tag.
let mut texts = #{};
let mut sounds = #{};
// The open custom substate's name (`openCustomSubstate`).
let mut customSub = none;
// `getMisses` / `getHits`.
let mut misses = 0;
let mut hits = 0;
// Psych HUD parts the engine doesn't have (`timeBar`, `botplayTxt`, ...):
// stand-ins scripts can set without effect.
let mut standIns = #{};
// Lua sprites' animation offsets (`addOffset`), by tag then animation.
let mut animOffsets = #{};
// Video sprites made this frame: Psych's are a 1x1 graphic until the video's
// first picture, so sizing them now scales about the video's centre.
let mut pendingVideos = #{};
// What scripts set on `unspawnNotes`, by chart note index (applied as each spawns).
let mut noteProps = #{};
// Psych's `notes`: the notes on screen, newest first, as [note, isPlayer, chart index].
let mut liveNotes = [];
// Chart note index by time, side and lane.
let mut noteIndex = none;
// Psych's `unspawnNotes` as it stands: chart note indices not spawned yet.
let mut unspawned = none;
// Psych's draw order (its PlayState's members), once a script positions by
// it (`setObjectOrder`): engine objects, back to front.
let mut drawList = none;
// Psych's camera zoom, once a script sets it (`camGame.zoom`, `defaultCamZoom`):
// it then eases back to `defaultCamZoom` while `camZooming` is on, as Psych's does.
let mut psyZoom = none;
let mut psyCamZooming = false;
let mut psyZoomDecay = 1;
let mut psyCamSpeed = 1;
// `onMoveCamera` waits for the engine to move the camera, as Psych calls it after.
let mut pendingMoves = [];
// `isCameraOnForcedPos`: the camera stays where a script put it (no section moves).
let mut psyForcedCam = false;
// Lua sprites `addLuaSprite` has added.
let mut luaAdded = #{};
// `createInstance` cameras (not added to the stage).
let mut instanceCams = #{};
// Where it starts in the chart, and notes past there that spawned early.
let mut uStart = 0;
let mut uSpawned = #{};
// Psych x/y minus the engine's, per character (see `luaCharDelta`).
let mut charDeltas = #{};
// Psych's own characters' `position`s (characters the converter didn't make).
let psychBasePositions = #{
    "bf": [0, 350], "bf-car": [0, 350], "bf-christmas": [0, 350], "bf-holding-gf": [0, 350], "bf-pixel": [0, 350],
    "bf-pixel-opponent": [80, 480], "bf-dead": [0, 350], "bf-pixel-dead": [0, 350], "bf-holding-gf-dead": [0, 350],
    "monster": [0, 100], "monster-christmas": [0, 130], "parents-christmas": [-500, 0], "pico": [0, 300],
    "pico-playable": [0, 300], "pico-speaker": [120, -125], "senpai": [150, 360], "senpai-angry": [150, 360],
    "spirit": [-150, 100], "spooky": [0, 200], "tankman": [0, 240], "tankman-playable": [0, 240],
    "darnell": [0, 200], "nene": [0, 200]
};
// The converter's slot shift (V-Slice slot minus Psych slot), bf / dad / gf.
let slotShift = [[219.5, 785.0], [235.0, 785.0], [351.5, 657.0]];
// Shader sources by name (`initLuaShader`) and each sprite's shader by tag.
let mut shaderCode = #{};
let mut spriteShaders = #{};

let mut STOP = "##PSYCHLUA_FUNCTIONSTOP";
let mut STOP_LUA = "##PSYCHLUA_FUNCTIONSTOPLUA";
let mut STOP_ALL = "##PSYCHLUA_FUNCTIONSTOPALL";

// A number Psych's Float fields take: event values arrive as text ("0.9"),
// which Haxe turns into a number on assignment. Anything else stays as it is.
fn psyNum(v) {
    if type_of(v) == "string" {
        let n = v.trim().to_float();
        if n != none {
            return n;
        }
    }
    v
}

fn stops(r) {
    r == STOP || r == STOP_LUA || r == STOP_ALL
}

fn warn_once(what) {
    if !warned.contains_key(what) {
        warned.insert(what, true);
        trace("Psych Lua: " + what);
    }
}

// Psych's ease names (`getTweenEaseByString`), any case.
let mut EASES = ["linear", "backIn", "backInOut", "backOut", "bounceIn", "bounceInOut", "bounceOut", "circIn", "circInOut", "circOut",
    "cubeIn", "cubeInOut", "cubeOut", "elasticIn", "elasticInOut", "elasticOut", "expoIn", "expoInOut", "expoOut", "quadIn", "quadInOut",
    "quadOut", "quartIn", "quartInOut", "quartOut", "quintIn", "quintInOut", "quintOut", "sineIn", "sineInOut", "sineOut", "smoothStepIn",
    "smoothStepInOut", "smoothStepOut", "smootherStepIn", "smootherStepInOut", "smootherStepOut"];

fn ease_of(name) {
    let mut want = ("" + name).trim().to_lower();
    for e in EASES {
        if e.to_lower() == want {
            return Reflect::field(FlxEase, e);
        }
    }
    Reflect::field(FlxEase, "linear")
}

// `FFFFFF`, `#FFFFFF`, `0xFFFFFFFF` → an ARGB number.
fn color_of(c) {
    if type_of(c) == "int" {
        return c;
    }
    if type_of(c) == "float" {
        return c.to_int();
    }
    let mut s = ("" + c).trim().to_lower();
    if s.starts_with("#") {
        s = s.slice(1, s.len());
    }
    if s.starts_with("0x") {
        s = s.slice(2, s.len());
    }
    let mut n = 0;
    for ch in s.chars() {
        let mut d = "0123456789abcdef".find(ch);
        if d == none {
            return 4294967295;
        }
        n = n * 16 + d;
    }
    if s.len() <= 6 {
        n += 4278190080;
    }
    n
}

// A Lua table's field: tables reach here as maps, or (all keys strings) as
// Haxe objects.
fn tbl_get(t, k) {
    if t == none {
        return none;
    }
    let mut ty = type_of(t);
    if ty == "map" || ty == "Map" {
        return t.get(k);
    }
    if ty == "list" || ty == "Array" {
        let mut i = ("" + k).to_int();
        return if i == none || i < 1 || i > t.length { none } else { t[i - 1] };
    }
    if ty == "Object" {
        return Reflect::field(t, "" + k);
    }
    none
}

// Is it a Lua table (a map, an array or an object)?
fn is_tbl(t) {
    let mut ty = type_of(t);
    ty == "map" || ty == "Map" || ty == "list" || ty == "Array" || ty == "Object"
}

// A Lua table's entries as [key, value] pairs.
fn tbl_pairs(t) {
    let mut out = [];
    if t == none {
        return out;
    }
    let mut ty = type_of(t);
    if ty == "map" {
        for (k, v) in t {
            out.push([k, v]);
        }
        return out;
    }
    if ty == "Map" {
        for k in t.keys() {
            out.push([k, t.get(k)]);
        }
        return out;
    }
    if ty == "Object" {
        for k in Reflect::fields(t) {
            out.push([k, Reflect::field(t, k)]);
        }
    }
    out
}

// "0,1,2" or a table → a list of whole numbers.
fn indices_of(v) {
    let mut out = [];
    if type_of(v) == "string" {
        for p in v.split(",") {
            let mut n = p.trim().to_int();
            if n != none {
                out.push(n);
            }
        }
        return out;
    }
    if type_of(v) == "list" {
        return v;
    }
    if is_tbl(v) {
        let mut i = 1;
        while tbl_get(v, i) != none {
            out.push(tbl_get(v, i).to_int());
            i += 1;
        }
    }
    out
}

class PsychLua: Module {
    let mut luaScope = "";
    let mut luaTarget = "";
    let mut luaOn = false;
    let mut luaPosted = false;
    let mut luaEnding = false;
    // The script's path in the Psych mod (`scripts/x.lua`).
    let mut luaFile = "";
    // Save data: name -> #{ owner, folder }, once `initSaveData` ran.
    let mut luaSaves = none;

    fn new(&mut self, id, scope, target) {
        super.new(id, 1000, #{ state: PlayState });
        self.luaScope = scope;
        self.luaTarget = target;
        let mut f = "" + id;
        self.luaFile = if f.starts_with("psych-lua:") { f.slice(10, f.len()) } else { f };
    }

    // The script's main chunk (the translated class has it).
    fn luaMain(&mut self) {
    }

    fn luaCall(&mut self, name, a, b, c, d, e) {
        none
    }

    // The functions an HScript class defines (the translated class has them).
    fn hxFuncs(&mut self) {
        []
    }

    // Is this script on in this song?
    fn luaInScope(&mut self) {
        let mut ps = PlayState::instance;
        if ps == none {
            return false;
        }
        let mut t = self.luaTarget.to_lower();
        if self.luaScope == "song" {
            let mut id = ("" + ps.currentSong.id).to_lower();
            for s in t.split(",") {
                if s.trim() == id {
                    return true;
                }
            }
            return false;
        }
        if self.luaScope == "stage" {
            return ("" + ps.currentStage.id).to_lower() == t;
        }
        if self.luaScope == "added" {
            // Run only once another script `addLuaScript`s it.
            return false;
        }
        if self.luaScope == "character" {
            for c in [ps.currentStage.getBoyfriend(), ps.currentStage.getDad(), ps.currentStage.getGirlfriend()] {
                if c != none && ("" + c.characterId).to_lower() == t {
                    return true;
                }
            }
            return false;
        }
        if self.luaScope == "global" {
            // A mod's `scripts/`: its own songs only, unless it runs globally.
            return PsychRuntime::globalOn(self.luaFile, "" + ps.currentSong.id);
        }
        true
    }

    // ---- The engine's events, as Psych's callbacks ----

    fn onCreate(&mut self, event) {
        allScripts.push(self);
        self.luaOn = self.luaInScope();
        if !self.luaOn {
            return;
        }
        scripts.push(self);
        // Psych's notes copy their receptor's x / y.
        PlayState::instance.psychNotesFollowStrums();
        self.luaMain();
        self.psych_onCreate();
    }

    // Psych's `onCreatePost` comes once everything is made: here, before the
    // countdown (or the first frame, if a cutscene holds it).
    fn luaPost(&mut self) {
        if self.luaPosted {
            return;
        }
        self.luaPosted = true;
        self.psych_onCreatePost();
    }

    fn onCountdownStart(&mut self, event) {
        if !self.luaOn {
            return;
        }
        self.luaStrumDefaults();
        self.luaPost();
        if stops(self.psych_onStartCountdown()) {
            event.cancel();
            return;
        }
        self.psych_onCountdownStarted();
    }

    fn onCountdownStep(&mut self, event) {
        if !self.luaOn {
            return;
        }
        let mut steps = ["THREE", "TWO", "ONE", "GO", "AFTER"];
        let mut i = steps.index_of("" + event.step);
        if i != none {
            self.psych_onCountdownTick(i);
        }
    }

    fn onSongStart(&mut self, event) {
        if self.luaOn {
            self.psych_onSongStart();
        }
    }

    fn onUpdate(&mut self, event) {
        if !self.luaOn {
            return;
        }
        self.luaPost();
        // Psych hits a sustain note's pieces one step apart.
        if holds.length > 0 {
            let mut pos = Conductor::instance.songPosition;
            let mut due = [];
            let mut keep = [];
            for h in holds {
                if pos >= h[0] {
                    due.push(h);
                } else {
                    keep.push(h);
                }
            }
            holds = keep;
            for h in due {
                if h[1] {
                    h[4].psych_goodNoteHit(0, h[2], h[3], true);
                } else {
                    h[4].psych_opponentNoteHit(0, h[2], h[3], true);
                }
            }
        }
        if pendingVideos.len() > 0 && scripts.length > 0 && scripts[0] == self {
            pendingVideos = #{};
        }
        if pendingMoves.length > 0 && scripts.length > 0 && scripts[0] == self {
            let mut due = pendingMoves;
            pendingMoves = [];
            for m in due {
                m[0].psych_onMoveCamera(m[1]);
            }
        }
        if psyZoom != none && scripts.length > 0 && scripts[0] == self {
            if psyCamZooming {
                let mut def = PlayState::instance.stageZoom;
                psyZoom = def + (psyZoom - def) * 2.718281828459045.pow(-event.elapsed * 3.125 * psyZoomDecay);
            }
            self.luaZoomApply();
        }
        self.psych_onUpdate(event.elapsed);
        if customSub != none {
            self.psych_onCustomSubstateUpdate(customSub, event.elapsed);
        }
        self.psych_onUpdatePost(event.elapsed);
        if customSub != none {
            self.psych_onCustomSubstateUpdatePost(customSub, event.elapsed);
        }
    }

    fn onBeatHit(&mut self, event) {
        if self.luaOn {
            self.psych_onBeatHit();
        }
    }

    fn onStepHit(&mut self, event) {
        if !self.luaOn {
            return;
        }
        self.psych_onStepHit();
        if event.step % 16 == 0 {
            self.psych_onSectionHit();
        }
    }

    fn onNoteHit(&mut self, event) {
        if !self.luaOn {
            return;
        }
        // Psych starts its camera zooming at the opponent's first note.
        if !event.mustHit && scripts.length > 0 && scripts[0] == self && ("" + PlayState::instance.currentSong.id).to_lower() != "tutorial" {
            psyCamZooming = true;
        }
        // The hit note is `notes` member 0 while the callbacks run.
        if scripts.length > 0 && scripts[0] == self {
            self.luaLiveToFront(event.note);
        }
        let mut must = event.mustHit;
        let mut dir = event.dir;
        let mut kind = if event.kind == none || event.kind == "alt" { "" } else { event.kind };
        if must {
            self.psych_goodNoteHitPre(0, dir, kind, false);
            self.psych_goodNoteHit(0, dir, kind, false);
        } else {
            self.psych_opponentNoteHitPre(0, dir, kind, false);
            self.psych_opponentNoteHit(0, dir, kind, false);
        }
        let mut len = Reflect::getProperty(event.note, "length");
        if len != none && len > 0 {
            let mut start = Conductor::instance.songPosition;
            let mut step = Conductor::instance.stepLengthMs;
            let mut pieces = (len * 1.0 / step).floor().to_int();
            for i in 1..=pieces {
                holds.push([start + step * i, must, dir, kind, self]);
            }
        }
        if scripts.length > 0 && scripts[scripts.length - 1] == self {
            self.luaLiveRemove(event.note);
        }
    }

    fn onNoteHoldDrop(&mut self, event) {
        if !self.luaOn {
            return;
        }
        // A dropped hold's pieces are missed, not hit.
        let mut keep = [];
        for h in holds {
            if !(h[1] && h[2] == event.dir) {
                keep.push(h);
            }
        }
        holds = keep;
    }

    fn onNoteMiss(&mut self, event) {
        if self.luaOn && scripts.length > 0 && scripts[0] == self {
            misses += 1;
        }
        if self.luaOn {
            if scripts[0] == self {
                self.luaLiveToFront(event.note);
            }
            let mut kind = if event.kind == none || event.kind == "alt" { "" } else { event.kind };
            self.psych_noteMiss(0, event.dir, kind, false);
            if scripts[scripts.length - 1] == self {
                self.luaLiveRemove(event.note);
            }
        }
    }

    fn onNoteIncoming(&mut self, event) {
        if !self.luaOn {
            return;
        }
        let mut n = event.note;
        let mut kind = if event.kind == none || event.kind == "alt" { "" } else { event.kind };
        if scripts.length > 0 && scripts[0] == self {
            let mut i = self.luaNoteIndexOf(n.strumTime, event.mustHit, event.dir);
            liveNotes.insert(0, [n, event.mustHit, i]);
            // Spawned: out of `unspawnNotes`, as in Psych (and any earlier note
            // still listed, since notes spawn in time order).
            let mut all = self.luaChartNotes();
            if i != none {
                uSpawned.insert(i, true);
            }
            while uStart < all.length && (uSpawned.contains_key(uStart) || all[uStart][0].time < n.strumTime - 1) {
                uSpawned.remove(uStart);
                uStart += 1;
            }
            let mut props = if i == none { none } else { noteProps.get(i) };
            if props != none {
                for kv in tbl_pairs(props) {
                    self.luaNoteSet(n, kv[0], kv[1]);
                }
            }
        }
        self.psych_onSpawnNote(0, event.dir, kind, false, n.strumTime);
    }

    fn onNoteGhostMiss(&mut self, event) {
        if self.luaOn {
            self.psych_noteMissPress(event.dir);
        }
    }

    fn onSongEvent(&mut self, event) {
        if !self.luaOn {
            return;
        }
        let mut d = event.eventData;
        let mut v = d.value;
        let mut v1 = "";
        let mut v2 = "";
        if v != none {
            let mut a = Reflect::field(v, "value1");
            let mut b = Reflect::field(v, "value2");
            if a != none {
                v1 = "" + a;
            }
            if b != none {
                v2 = "" + b;
            }
        }
        let mut kind = d.eventKind;
        if kind == "FocusCamera" && v != none {
            // Psych's section camera moves (the converter's FocusCamera events),
            // which `isCameraOnForcedPos` stops.
            if psyForcedCam {
                event.cancelEvent();
                return;
            }
            let mut c = Reflect::field(v, "char");
            if c != none && c >= 0 {
                pendingMoves.push([self, if c == 0 { "boyfriend" } else if c == 1 { "dad" } else { "gf" }]);
            }
            return;
        }
        // Psych's built-in events the converter turned into engine events.
        if kind == "AddCameraZoom" && v != none {
            kind = "Add Camera Zoom";
            v1 = "" + Reflect::field(v, "game");
            v2 = "" + Reflect::field(v, "hud");
        } else if kind == "ScreenShake" && v != none {
            kind = "Screen Shake";
            let mut g = Reflect::field(v, "game");
            let mut h = Reflect::field(v, "hud");
            v1 = if g == none { "" } else { "" + g[0] + ", " + g[1] };
            v2 = if h == none { "" } else { "" + h[0] + ", " + h[1] };
        }
        self.psych_onEvent(kind, v1, v2, d.time);
    }

    fn onSongEnd(&mut self, event) {
        if !self.luaOn {
            return;
        }
        self.luaEnding = true;
        if stops(self.psych_onEndSong()) {
            event.cancel();
        }
    }

    fn onPause(&mut self, event) {
        if self.luaOn && stops(self.psych_onPause()) {
            event.cancel();
        }
    }

    fn onResume(&mut self, event) {
        if self.luaOn {
            self.psych_onResume();
        }
    }

    fn onGameOver(&mut self, event) {
        if self.luaOn && stops(self.psych_onGameOver()) {
            event.cancel();
        }
    }

    fn onDestroy(&mut self, event) {
        if self.luaOn {
            self.psych_onDestroy();
        }
    }

    // ---- Psych's callbacks: a translated script overrides those it has ----

    fn psych_onCreate(&mut self) {}
    fn psych_onCreatePost(&mut self) {}
    fn psych_onUpdate(&mut self, elapsed) {}
    fn psych_onUpdatePost(&mut self, elapsed) {}
    fn psych_onBeatHit(&mut self) {}
    fn psych_onStepHit(&mut self) {}
    fn psych_onSectionHit(&mut self) {}
    fn psych_onSongStart(&mut self) {}
    fn psych_onEndSong(&mut self) {}
    fn psych_onStartCountdown(&mut self) {}
    fn psych_onCountdownStarted(&mut self) {}
    fn psych_onCountdownTick(&mut self, counter) {}
    fn psych_onEvent(&mut self, name, value1, value2, strumTime) {}
    fn psych_onEventPushed(&mut self, name, value1, value2, strumTime) {}
    fn psych_goodNoteHit(&mut self, membersIndex, noteData, noteType, isSustainNote) {}
    fn psych_goodNoteHitPre(&mut self, membersIndex, noteData, noteType, isSustainNote) {}
    fn psych_opponentNoteHit(&mut self, membersIndex, noteData, noteType, isSustainNote) {}
    fn psych_opponentNoteHitPre(&mut self, membersIndex, noteData, noteType, isSustainNote) {}
    fn psych_noteMiss(&mut self, membersIndex, noteData, noteType, isSustainNote) {}
    fn psych_noteMissPress(&mut self, direction) {}
    fn psych_onGhostTap(&mut self, direction) {}
    fn psych_onKeyPress(&mut self, key) {}
    fn psych_onKeyRelease(&mut self, key) {}
    fn psych_onPause(&mut self) {}
    fn psych_onResume(&mut self) {}
    fn psych_onGameOver(&mut self) {}
    fn psych_onGameOverStart(&mut self) {}
    fn psych_onGameOverConfirm(&mut self, retry) {}
    fn psych_onTimerCompleted(&mut self, tag, loops, loopsLeft) {}
    fn psych_onTweenCompleted(&mut self, tag, vars) {}
    fn psych_onSoundFinished(&mut self, tag) {}
    fn psych_onMoveCamera(&mut self, focus) {}
    fn psych_onRecalculateRating(&mut self) {}
    fn psych_onDestroy(&mut self) {}
    fn psych_onVideoFinished(&mut self, tag) {}
    fn psych_onSpawnNote(&mut self, membersIndex, noteData, noteType, isSustainNote, strumTime) {}
    fn psych_onCustomSubstateCreate(&mut self, name) {}
    fn psych_onCustomSubstateCreatePost(&mut self, name) {}
    fn psych_onCustomSubstateUpdate(&mut self, name, elapsed) {}
    fn psych_onCustomSubstateUpdatePost(&mut self, name, elapsed) {}
    fn psych_onCustomSubstateDestroy(&mut self, name) {}

    // ---- Psych's variables ----

    fn psychVar(&mut self, name) {
        let mut ps = PlayState::instance;
        let mut c = Conductor::instance;
        if name == "curBeat" { return c.currentBeat; }
        if name == "curStep" { return c.currentStep; }
        if name == "curSection" { return (c.currentStep * 1.0 / 16).floor().to_int(); }
        if name == "curDecBeat" { return c.currentBeatTime; }
        if name == "curDecStep" { return c.currentStepTime; }
        if name == "songPosition" { return c.songPosition; }
        if name == "crochet" { return c.beatLengthMs; }
        if name == "stepCrochet" { return c.stepLengthMs; }
        if name == "bpm" || name == "curBpm" { return c.bpm; }
        if name == "screenWidth" { return 1280; }
        if name == "screenHeight" { return 720; }
        if name == "songName" || name == "songPath" || name == "loadedSongName" || name == "loadedSongPath" { return ps.currentSong.id; }
        if name == "difficultyNameTranslation" { return ps.currentDifficulty; }
        if name == "deaths" || name == "totalNotesHit" || name == "totalPlayed" { return 0; }
        if name == "chartPath" || name == "noteSkin" || name == "noteSkinPostfix" || name == "splashSkinPostfix" { return ""; }
        if name == "splashSkin" { return "noteSplashes"; }
        if name == "splashAlpha" { return Preferences::splashAlpha; }
        if name == "difficultyName" || name == "difficulty" || name == "difficultyPath" { return ps.currentDifficulty; }
        if name == "curStage" { return ps.currentStage.id; }
        if name == "boyfriendName" { return self.luaChar(0).characterId; }
        if name == "dadName" { return self.luaChar(1).characterId; }
        if name == "gfName" { return self.luaChar(2).characterId; }
        if name == "downscroll" { return Preferences::downscroll; }
        if name == "middlescroll" { return false; }
        if name == "framerate" { return 60; }
        if name == "flashingLights" { return Preferences::flashingLights; }
        if name == "lowQuality" { return Preferences::lowQuality; }
        if name == "shadersEnabled" { return Preferences::shaders; }
        if name == "ghostTapping" { return true; }
        if name == "hideHud" { return false; }
        if name == "cameraZoomOnBeat" { return Preferences::zoomCamera; }
        if name == "isStoryMode" { return PlayStatePlaylist::isStoryMode; }
        if name == "startedCountdown" { return c.songPosition > -5000; }
        if name == "inGameOver" { return false; }
        if name == "botPlay" { return ps.isBotPlayMode; }
        if name == "practice" { return ps.isPracticeMode; }
        if name == "score" { return ps.songScore; }
        if name == "healthGainMult" || name == "healthLossMult" || name == "playbackRate" { return 1; }
        if name == "version" || name == "psychVersion" { return "0.7.3"; }
        if name == "buildTarget" { return "windows"; }
        if name == "luaDebugMode" || name == "luaDeprecatedWarnings" { return false; }
        // Psych Online's.
        if name == "onlinePlay" || name == "localPlay" { return name == "localPlay"; }
        if name == "leftSide" || name == "runningUMM" || name == "Hosting" { return false; }
        if name == "seenCutscene" { return PlayState::seenCutscene; }
        if name.starts_with("defaultPlayerStrum") || name.starts_with("defaultOpponentStrum") {
            let mut player = name.starts_with("defaultPlayerStrum");
            let mut rest = name.slice(if player { 18 } else { 20 }, name.len());
            let mut i = rest.slice(1, rest.len()).to_int();
            if (rest.starts_with("X") || rest.starts_with("Y")) && i != none && i >= 0 && i < 4 {
                let mut d = self.luaStrumDefaults()[if player { i + 4 } else { i }];
                return if rest.starts_with("X") { d[0] } else { d[1] };
            }
        }
        if name == "defaultBoyfriendX" { return self.luaCharX(0); }
        if name == "defaultBoyfriendY" { return self.luaCharY(0); }
        if name == "defaultOpponentX" { return self.luaCharX(1); }
        if name == "defaultOpponentY" { return self.luaCharY(1); }
        if name == "defaultGirlfriendX" { return self.luaCharX(2); }
        if name == "defaultGirlfriendY" { return self.luaCharY(2); }
        if vars.contains_key(name) {
            return vars.get(name);
        }
        none
    }

    // Psych's default strum positions (0-3 the opponent's, 4-7 the player's).
    fn luaStrumDefaults(&mut self) {
        if strumDefaults.length == 0 {
            let mut i = 0;
            while i < 8 {
                let mut s = self.luaStrum(i);
                strumDefaults.push(if s == none { [0, 0] } else { [s.x, s.y] });
                i += 1;
            }
        }
        strumDefaults
    }

    // Psych's `unspawnNotes`: every note of the chart, the opponent's then the player's.
    fn luaChartNotes(&mut self) {
        // Scripts read it note by note in a loop (`unspawnNotes.length` times): build it once.
        if chartNotes != none {
            return chartNotes;
        }
        // The chart's own list (the strumlines' aren't made before `onCreate`):
        // lanes 0-3 are the player's, 4-7 the opponent's.
        let mut out = [];
        for n in PlayState::instance.currentChart.notes {
            out.push([n, n.data % 8 < 4]);
        }
        chartNotes = out;
        out
    }

    // The chart index of `unspawnNotes[at]` (none past the end).
    fn luaUnspawnedAt(&mut self, at) {
        let mut all = self.luaChartNotes();
        let mut c = uStart;
        let mut k = 0;
        while c < all.length {
            if !uSpawned.contains_key(c) {
                if k == at {
                    return c;
                }
                k += 1;
            }
            c += 1;
        }
        none
    }

    fn luaUnspawnedLength(&mut self) {
        max(self.luaChartNotes().length - uStart - uSpawned.len(), 0)
    }

    fn luaNoteKey(&mut self, time, isPlayer, dir) {
        "" + (time * 10).round().to_int() + (if isPlayer { "p" } else { "o" }) + dir
    }

    // A spawning note's index in `unspawnNotes`.
    fn luaNoteIndexOf(&mut self, time, isPlayer, dir) {
        if noteIndex == none {
            noteIndex = #{};
            let mut all = self.luaChartNotes();
            let mut i = 0;
            while i < all.length {
                let mut k = self.luaNoteKey(all[i][0].time, all[i][1], all[i][0].data % 4);
                if !noteIndex.contains_key(k) {
                    noteIndex.insert(k, i);
                }
                i += 1;
            }
        }
        noteIndex.get(self.luaNoteKey(time, isPlayer, dir))
    }

    fn luaLiveToFront(&mut self, note) {
        let mut keep = [];
        let mut found = none;
        for e in liveNotes {
            if found == none && e[0] == note { found = e; } else { keep.push(e); }
        }
        if found != none {
            keep.insert(0, found);
        }
        liveNotes = keep;
    }

    fn luaLiveRemove(&mut self, note) {
        let mut keep = [];
        for e in liveNotes {
            if e[0] != note { keep.push(e); }
        }
        liveNotes = keep;
    }

    // A Psych note field on an engine note.
    fn luaNoteSet(&mut self, n_, field, value) {
        let mut n = n_;
        let mut f = "" + field;
        if f == "visible" {
            n.visible = value == true;
            if n.holdNoteSprite != none { n.holdNoteSprite.visible = value == true; }
        } else if f == "alpha" || f == "multAlpha" {
            n.alpha = value;
            if n.holdNoteSprite != none { n.holdNoteSprite.alpha = value; }
        } else if f == "angle" {
            n.angle = value;
        } else if ["ignoreNote", "hitCausesMiss", "missHealth", "lowPriority", "noAnimation", "noMissAnimation"].contains(f) {
            Reflect::setProperty(n, f, value);
        } else if f == "texture" && value != "" && value != none {
            warn_once("note texture " + value + " isn't supported yet");
        }
    }

    fn luaNoteGet(&mut self, e, field) {
        let mut n = e[0];
        if field == "mustPress" { return e[1]; }
        if field == "noteData" { return n.direction; }
        if field == "strumTime" { return n.strumTime; }
        if field == "isSustainNote" { return false; }
        if field == "noteType" { return if n.kind == none || n.kind == "alt" { "" } else { n.kind }; }
        if field == "sustainLength" { return n.length; }
        if field == "wasGoodHit" { return n.hasBeenHit; }
        if field == "tooLate" { return n.hasMissed; }
        if field == "multAlpha" { return n.alpha; }
        if e[2] != none {
            let mut props = noteProps.get(e[2]);
            if props != none && props.contains_key(field) { return props.get(field); }
        }
        Reflect::getProperty(n, field)
    }

    // Psych's defaults for note fields nothing set.
    fn luaNoteDefault(&mut self, field) {
        if field == "visible" { return true; }
        if field == "alpha" || field == "multAlpha" { return 1; }
        if field == "missHealth" { return 0.1; }
        if field == "texture" { return ""; }
        if ["ignoreNote", "hitCausesMiss", "lowPriority", "noAnimation", "noMissAnimation", "blockHit", "ratingDisabled"].contains(field) { return false; }
        if field == "offsetX" || field == "offsetY" || field == "angle" { return 0; }
        none
    }

    // ---- Objects and properties ----

    fn luaChar(&mut self, slot) {
        let mut st = PlayState::instance.currentStage;
        if slot == 0 { return st.getBoyfriend(); }
        if slot == 1 { return st.getDad(); }
        st.getGirlfriend()
    }

    fn luaCharX(&mut self, slot) {
        let mut c = self.luaChar(slot);
        if c == none { 0 } else { c.x + self.luaCharDelta(c, true)[0] }
    }

    fn luaCharY(&mut self, slot) {
        let mut c = self.luaChar(slot);
        if c == none { 0 } else { c.y + self.luaCharDelta(c, true)[1] }
    }

    fn luaCamera(&mut self, name) {
        let mut ps = PlayState::instance;
        let mut n = ("" + name).to_lower();
        if n == "camhud" || n == "hud" {
            return ps.camHUD;
        }
        if n == "camother" || n == "other" {
            return ps.camCutscene;
        }
        ps.camGame
    }

    // An object by its Psych name: a Lua object's tag, one of PlayState's
    // fields, or a stage prop.
    fn luaObject(&mut self, name) {
        if objects.contains_key(name) {
            return objects.get(name);
        }
        let mut ps = PlayState::instance;
        if name == "boyfriend" || name == "bf" { return self.luaChar(0); }
        if name == "dad" { return self.luaChar(1); }
        if name == "gf" || name == "girlfriend" { return self.luaChar(2); }
        if name == "boyfriendGroup" { return self.luaChar(0); }
        if name == "dadGroup" { return self.luaChar(1); }
        if name == "gfGroup" { return self.luaChar(2); }
        if name == "camGame" { return ps.camGame; }
        if name == "camHUD" { return ps.camHUD; }
        if name == "camOther" { return ps.camCutscene; }
        if name == "iconP1" { return ps.iconP1; }
        if name == "iconP2" { return ps.iconP2; }
        if name == "healthBar" { return ps.healthBar; }
        if name == "healthBarBG" { return ps.healthBarBG; }
        if name == "scoreTxt" { return ps.scoreText; }
        if name == "camFollow" || name == "camFollowPos" { return ps.cameraFollowPoint; }
        if name == "playerStrums" { return ps.playerStrumline; }
        if name == "opponentStrums" { return ps.opponentStrumline; }
        if name == "this" || name == "game" || name == "instance" { return ps; }
        if texts.contains_key(name) { return texts.get(name); }
        let mut prop = ps.currentStage.getNamedProp(name);
        if prop != none {
            return prop;
        }
        // Psych's HUD parts the engine doesn't draw: quiet stand-ins.
        if ["timeBar", "timeBarBG", "timeTxt", "botplayTxt", "healthBarOverlay", "uiGroup", "noteGroup", "comboGroup", "grpNoteSplashes", "scoreTxtTween", "judgementCounter"].contains(name) {
            if !standIns.contains_key(name) {
                standIns.insert(name, if name.ends_with("Txt") { FlxText::new(0, 0, 0, "", 16) } else { FunkinSprite::new(0, 0) });
            }
            return standIns.get(name);
        }
        none
    }

    // A Psych field name on an engine object.
    fn luaField(&mut self, obj, f) {
        if f == "curCharacter" {
            return "characterId";
        }
        f
    }

    fn luaResolve(&mut self, parts, upto) {
        let mut obj = self.luaObject(parts[0]);
        let mut i = 1;
        while i < upto && obj != none {
            obj = Reflect::getProperty(obj, self.luaField(obj, parts[i]));
            i += 1;
        }
        obj
    }

    fn getProperty(&mut self, path, allowMaps) {
        let mut p = "" + path;
        let mut ps = PlayState::instance;
        if p == "health" { return ps.health; }
        if p == "defaultCamZoom" { return ps.stageZoom; }
        if p == "camZooming" { return psyCamZooming; }
        if p == "isCameraOnForcedPos" { return psyForcedCam; }
        if p == "cameraSpeed" { return psyCamSpeed; }
        if p == "camZoomingDecay" { return psyZoomDecay; }
        if p == "camGame.zoom" && psyZoom != none { return psyZoom; }
        if p == "inCutscene" { return ps.isInCutscene; }
        if p == "songMisses" { return ps.rmTallies.missed; }
        if p == "combo" { return ps.rmTallies.combo; }
        if p == "songScore" { return ps.songScore; }
        if p == "unspawnNotes.length" { return self.luaUnspawnedLength(); }
        if p == "notes.length" { return liveNotes.length; }
        if p == "playerStrums.length" || p == "opponentStrums.length" { return 4; }
        if p == "strumLineNotes.length" { return 8; }
        // `x[0]` → index 0 of x.
        if p.contains("[") && p.ends_with("]") {
            let mut bits = p.split("[");
            let mut tail = bits[bits.len() - 1];
            let mut idx = tail.slice(0, tail.len() - 1).to_int();
            let mut base = bits.slice(0, bits.len() - 1).join("[");
            let mut list = none;
            if base == "boyfriendCameraOffset" { list = self.luaStageCam("boyfriend"); }
            else if base == "opponentCameraOffset" { list = self.luaStageCam("opponent"); }
            else if base == "girlfriendCameraOffset" { list = self.luaStageCam("girlfriend"); }
            else { list = self.getProperty(base, allowMaps); }
            if list == none || idx == none {
                return none;
            }
            return list[idx];
        }
        if p == "boyfriendCameraOffset" { return self.luaStageCam("boyfriend"); }
        if p == "opponentCameraOffset" { return self.luaStageCam("opponent"); }
        if p == "girlfriendCameraOffset" { return self.luaStageCam("girlfriend"); }
        let mut parts = p.split(".");
        if parts.len() == 1 {
            let mut o = self.luaObject(p);
            if o != none {
                return o;
            }
            return Reflect::getProperty(ps, p);
        }
        let mut obj = self.luaResolve(parts, parts.len() - 1);
        if obj == none {
            return none;
        }
        let mut last = parts[parts.len() - 1];
        if p == "iconP1.flipX" {
            return Reflect::getProperty(obj, "flipX") != true;
        }
        if parts.len() == 2 && self.luaIsChar(obj) && last == "cameraPosition" {
            return self.luaCharCam(obj);
        }
        if parts.len() == 2 && self.luaIsChar(obj) && (last == "x" || last == "y") {
            let mut d = self.luaCharDelta(obj, parts[0].ends_with("Group"));
            let mut v = Reflect::getProperty(obj, last) + (if last == "x" { d[0] } else { d[1] });
            // (Without float noise: 814, not 813.99998.)
            let mut r = (v * 1000).round() / 1000;
            return if r == r.floor() { r.to_int() } else { r };
        }
        Reflect::getProperty(obj, self.luaField(obj, last))
    }

    fn setProperty(&mut self, path, value, allowMaps) {
        let mut p = "" + path;
        let mut ps = PlayState::instance;
        if p == "health" {
            ps.health = psyNum(value);
            return true;
        }
        if p == "defaultCamZoom" {
            // The stage's zoom (`stageZoom` reads it).
            ps.currentStage._data.cameraZoom = psyNum(value);
            self.luaZoomOn();
            return true;
        }
        if p == "camZooming" {
            psyCamZooming = value == true;
            return true;
        }
        if p == "isCameraOnForcedPos" {
            psyForcedCam = value == true || value == "true";
            return true;
        }
        if p == "cameraSpeed" {
            psyCamSpeed = psyNum(value);
            PlayState::instance.camGame.psychCameraSpeed = psyCamSpeed;
            return true;
        }
        if p == "camZoomingDecay" {
            psyZoomDecay = psyNum(value);
            return true;
        }
        if p == "camGame.zoom" {
            self.luaZoomOn();
            psyZoom = psyNum(value);
            self.luaZoomApply();
            return true;
        }
        let mut parts = p.split(".");
        if parts.len() == 1 {
            Reflect::setProperty(ps, p, value);
            return true;
        }
        let mut obj = self.luaResolve(parts, parts.len() - 1);
        if obj == none {
            warn_once("setProperty: nothing called " + parts[0]);
            return false;
        }
        let mut last = parts[parts.len() - 1];
        if p == "iconP1.flipX" {
            // Psych mirrors the player's icon frames: its `flipX` mirrors them back.
            Reflect::setProperty(obj, "flipX", value != true);
            return true;
        }
        if parts.len() == 2 && (last == "x" || last == "y") && self.luaIsChar(obj) && value != none {
            let mut d = self.luaCharDelta(obj, parts[0].ends_with("Group"));
            Reflect::setProperty(obj, last, value - (if last == "x" { d[0] } else { d[1] }));
            return true;
        }
        Reflect::setProperty(obj, self.luaField(obj, last), value);
        true
    }

    // Psych's x/y of a character minus the engine's. Psych puts the
    // character's top-left at its slot plus its `position`; here the feet
    // stand on the slot, moved by the converter's slot shift. `group`: of
    // Psych's `boyfriendGroup` etc., which stand on the slot itself.
    // A character a script rescaled (`scaleObject`): Psych shrinks it about its
    // middle, the engine about its feet, so the two differ by half the size
    // it lost or gained, per axis.
    fn luaCharDelta(&mut self, obj, group) {
        let mut slot = if obj == self.luaChar(0) { 0 } else if obj == self.luaChar(1) { 1 } else { 2 };
        let mut d = self.luaCharDeltaIn(obj, slot);
        let mut s0 = d[6];
        let mut sc = obj.scale;
        let mut sx = if sc == none { s0 } else { sc.x };
        let mut sy = if sc == none { s0 } else { sc.y };
        let mut ex = if sx == 0 { 0 } else { obj.width / sx / 2 * (sx - s0) };
        let mut ey = if sy == 0 { 0 } else { obj.height / sy / 2 * (sy - s0) };
        if group == true { [d[0] - d[2] + ex, d[1] - d[3] + ey] } else { [d[0] + ex, d[1] + ey] }
    }
    // [Psych x - engine x, the same for y, Psych position x, y, camera, size,
    // scale when loaded] for `obj` as the character in `slot`, at that scale.
    fn luaCharDeltaIn(&mut self, obj, slot) {
        let mut id = "" + obj.characterId;
        let mut key = id + ":" + slot;
        let mut d = charDeltas.get(key);
        if d == none {
            let mut pos = none;
            let mut cam = none;
            let mut size = none;
            let mut s0 = 1;
            let mut shift = none;
            let mut path = Paths::json("characters/" + id);
            if Assets::exists(path) {
                let mut data = Json::parse(Assets::getText(path));
                if data != none {
                    pos = Reflect::field(data, "psychPosition");
                    cam = Reflect::field(data, "psychCameraPosition");
                    size = Reflect::field(data, "psychSize");
                    let mut ds = Reflect::field(data, "scale");
                    if ds != none { s0 = ds; }
                    // The slot shift the converter built this character with: its
                    // own, whichever slot it stands in now (a Change Character).
                    shift = Reflect::field(data, "psychShift");
                    let mut co = Reflect::field(data, "cameraOffsets");
                    if shift == none && pos != none && cam != none && size != none && co != none {
                        // Older conversions: the one that gives back its camera offset.
                        for r in 0..3 {
                            let mut kx = pos[0] + size[0] / 2 + (if r == 0 { 0 - cam[0] } else { cam[0] }) - co[0];
                            let mut dk = kx - slotShift[r][0];
                            if dk < 1 && dk > -1 { shift = slotShift[r]; }
                        }
                    }
                }
            }
            if pos == none {
                pos = psychBasePositions.get(id);
            }
            if pos == none {
                pos = [0, 0];
            }
            // The feet as at the load scale, whenever this is first asked.
            let mut origin = obj.characterOrigin;
            let mut sc = obj.scale;
            let mut ox = origin.x;
            let mut oy = origin.y;
            if sc != none && sc.x != 0 && sc.y != 0 {
                ox = ox * s0 / sc.x;
                oy = oy * s0 / sc.y;
            }
            let mut go = obj.globalOffsets;
            let mut k = if shift == none { slotShift[slot] } else { shift };
            d = [pos[0] - k[0] + ox - go[0], pos[1] - k[1] + oy - go[1], pos[0], pos[1],
                if cam == none { [0, 0] } else { cam }, if size == none { [obj.width, obj.height] } else { size }, s0];
            charDeltas.insert(key, d);
        }
        d
    }

    // Psych's `camera_position` and hitbox size of a character.
    fn luaCharCam(&mut self, obj) {
        self.luaCharDelta(obj, false);
        charDeltas.get("" + obj.characterId + ":" + (if obj == self.luaChar(0) { 0 } else if obj == self.luaChar(1) { 1 } else { 2 }))[4]
    }

    fn luaCharSize(&mut self, obj) {
        self.luaCharDelta(obj, false);
        charDeltas.get("" + obj.characterId + ":" + (if obj == self.luaChar(0) { 0 } else if obj == self.luaChar(1) { 1 } else { 2 }))[5]
    }

    // The stage's Psych camera offsets: "boyfriend", "opponent" or "girlfriend".
    fn luaStageCam(&mut self, who) {
        let mut st = PlayState::instance.currentStage;
        let mut path = Paths::json("stages/" + st.id);
        if Assets::exists(path) {
            let mut data = Json::parse(Assets::getText(path));
            let mut offs = if data == none { none } else { Reflect::field(data, "psychCameraOffsets") };
            if offs != none {
                let mut o = Reflect::field(offs, who);
                if o != none {
                    return o;
                }
            }
        }
        return [0, 0];
    }

    fn luaIsChar(&mut self, obj) {
        obj == self.luaChar(0) || obj == self.luaChar(1) || obj == self.luaChar(2)
    }

    fn getPropertyFromClass(&mut self, cls, path) {
        let mut c = ("" + cls).split(".");
        let mut name = c[c.len() - 1];
        if name == "ClientPrefs" || name == "data" {
            // `ClientPrefs.x` (0.6) or `backend.ClientPrefs` + `data.x` (0.7+).
            let mut p = "" + path;
            if p.starts_with("data.") {
                p = p.slice(5, p.len());
            }
            return self.psychVar(p);
        }
        if name == "PlayState" {
            return self.getProperty(path, false);
        }
        if name == "Conductor" {
            return self.psychVar(if path == "songPosition" { "songPosition" } else if path == "crochet" { "crochet" } else if path == "stepCrochet" { "stepCrochet" } else { path });
        }
        warn_once("getPropertyFromClass(" + cls + ", " + path + ") isn't supported yet");
        none
    }

    fn setPropertyFromClass(&mut self, cls, path, value) {
        let mut c = ("" + cls).split(".");
        let mut name = c[c.len() - 1];
        if name == "GameOverSubstate" && (path == "characterName" || path == "deathSoundName" || path == "loopSoundName" || path == "endSoundName") {
            // The engine's game over reads these (see `start_death`).
            if path == "characterName" { GameOverSubState::psychCharacterName = "" + value; }
            if path == "deathSoundName" { GameOverSubState::psychDeathSoundName = "" + value; }
            if path == "loopSoundName" { GameOverSubState::psychLoopSoundName = "" + value; }
            if path == "endSoundName" { GameOverSubState::psychEndSoundName = "" + value; }
            return true;
        }
        if name == "PlayState" {
            return self.setProperty(path, value, false);
        }
        if name == "FlxG" && (path == "sound.music.volume" || path == "sound.volume") {
            Reflect::setProperty(FlxG.sound.music, "volume", value);
            return true;
        }
        if name == "Conductor" && path == "songPosition" {
            // The song's clock isn't the scripts' to move.
            return true;
        }
        warn_once("setPropertyFromClass(" + cls + ", " + path + ") isn't supported yet");
        none
    }

    fn getPropertyFromGroup(&mut self, group, index, field) {
        if group == "unspawnNotes" {
            let mut all = self.luaChartNotes();
            let mut at = ("" + index).to_int();
            let mut i = if at == none || at < 0 { none } else { self.luaUnspawnedAt(at) };
            if i == none {
                return none;
            }
            let mut n = all[i][0];
            let mut props = noteProps.get(i);
            if props != none && props.contains_key(field) { return props.get(field); }
            if field == "noteType" { return if n.kind == none { "" } else { n.kind }; }
            if field == "strumTime" { return n.time; }
            if field == "noteData" { return n.data % 4; }
            if field == "mustPress" { return all[i][1]; }
            if field == "sustainLength" { return n.length; }
            if field == "isSustainNote" { return false; }
            return self.luaNoteDefault(field);
        }
        if group == "notes" {
            let mut i = ("" + index).to_int();
            if i == none || i < 0 || i >= liveNotes.length {
                return none;
            }
            return self.luaNoteGet(liveNotes[i], field);
        }
        let mut strum = self.luaGroupStrum(group, index);
        if strum != none {
            return self.luaGetPath(strum, field);
        }
        if group == "strumLineNotes" || group == "playerStrums" || group == "opponentStrums" {
            return none;
        }
        warn_once("getPropertyFromGroup(" + group + ") isn't supported yet");
        none
    }

    fn setPropertyFromGroup(&mut self, group, index, field, value) {
        if (group == "unspawnNotes" || group == "notes") && field.starts_with("copy") {
            // Notes here always follow their strum.
            return;
        }
        if group == "unspawnNotes" || group == "notes" {
            let mut i = ("" + index).to_int();
            if i == none || i < 0 {
                return;
            }
            let mut chart = i;
            if group == "unspawnNotes" {
                chart = self.luaUnspawnedAt(i);
                if chart == none {
                    return;
                }
            }
            if group == "notes" {
                if i >= liveNotes.length {
                    return;
                }
                self.luaNoteSet(liveNotes[i][0], field, value);
                chart = liveNotes[i][2];
                if chart == none {
                    return;
                }
            }
            if !noteProps.contains_key(chart) {
                noteProps.insert(chart, #{});
            }
            noteProps.get(chart).insert("" + field, value);
            if group == "unspawnNotes" {
                // Already on screen: now too.
                for e in liveNotes {
                    if e[2] == chart { self.luaNoteSet(e[0], field, value); }
                }
            }
            return;
        }
        let mut strum = self.luaGroupStrum(group, index);
        if strum != none {
            self.luaSetPath(strum, field, value);
            return;
        }
        if group == "strumLineNotes" || group == "playerStrums" || group == "opponentStrums" {
            return;
        }
        warn_once("setPropertyFromGroup(" + group + ") isn't supported yet");
        none
    }

    fn getVar(&mut self, name) {
        vars.get(name)
    }

    fn setVar(&mut self, name, value) {
        vars.insert(name, value);
        value
    }

    fn setOnLuas(&mut self, name, value) {
        vars.insert(name, value);
    }

    // ---- Sprites ----

    // Psych's `resetSpriteTag`: a tag made again replaces its sprite (the old one goes).
    fn psyResetTag(&mut self, t) {
        let mut old = objects.get(t);
        if old == none { return; }
        if luaAdded.get(t) == true {
            if drawList != none { self.luaDrawRemove(old); }
            PlayState::instance.currentStage.remove(old);
            luaAdded.remove(t);
        }
        objects.remove(t);
    }

    fn makeLuaSprite(&mut self, tag, image, x, y) {
        let mut t = ("" + tag).replace(".", "");
        // The converter already built a Lua stage's sprites as stage props.
        let mut prop = PlayState::instance.currentStage.getNamedProp(t);
        if prop != none {
            objects.insert(t, prop);
            return;
        }
        self.psyResetTag(t);
        let mut spr = FunkinSprite::new(if x == none { 0 } else { x }, if y == none { 0 } else { y });
        if image != none && image != "" {
            spr.loadGraphic(Paths::image(image));
        }
        objects.insert(t, spr);
    }

    fn makeAnimatedLuaSprite(&mut self, tag, image, x, y, spriteType) {
        let mut t = ("" + tag).replace(".", "");
        let mut prop = PlayState::instance.currentStage.getNamedProp(t);
        if prop != none {
            objects.insert(t, prop);
            return;
        }
        self.psyResetTag(t);
        let mut spr = FunkinSprite::createSparrow(if x == none { 0 } else { x }, if y == none { 0 } else { y }, image);
        objects.insert(t, spr);
    }

    // Psych 1.0's Adobe Animate atlases (FlxAnimateFunctions).
    fn makeFlxAnimateSprite(&mut self, tag, x, y, loadFolder) {
        let mut t = ("" + tag).replace(".", "");
        let mut spr = PsychHxAnimate::new(if x == none { 0 } else { x }, if y == none { 0 } else { y }, loadFolder);
        objects.insert(t, spr);
    }

    fn loadAnimateAtlas(&mut self, tag, folderOrImg, spriteJson, animationJson) {
        let mut spr = self.luaObject(tag);
        if spr != none {
            spr.loadAtlas(folderOrImg);
        }
    }

    fn addAnimationBySymbol(&mut self, tag, name, symbol, fps, looped, matX, matY) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return false;
        }
        spr.anim.addBySymbol(name, symbol, if fps == none { 24 } else { fps }, looped == true);
        if spr.anim.curAnim == none {
            spr.anim.play(name, true);
        }
        true
    }

    fn addAnimationBySymbolIndices(&mut self, tag, name, symbol, indices, fps, looped, matX, matY) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return false;
        }
        spr.anim.addBySymbolIndices(name, symbol, if indices == none { [0] } else { indices_of(indices) }, if fps == none { 24 } else { fps }, looped == true);
        if spr.anim.curAnim == none {
            spr.anim.play(name, true);
        }
        true
    }

    fn makeGraphic(&mut self, tag, width, height, color) {
        let mut spr = self.luaObject(tag);
        if spr != none {
            spr.makeGraphic(width.to_int(), height.to_int(), color_of(if color == none { "FFFFFF" } else { color }));
        }
    }

    fn luaSpriteExists(&mut self, tag) {
        objects.contains_key(tag)
    }

    fn addLuaSprite(&mut self, tag, front) {
        let mut spr = objects.get(tag);
        if spr == none {
            return;
        }
        luaAdded.insert("" + tag, true);
        let mut st = PlayState::instance.currentStage;
        if drawList != none && !self.luaIsHud(spr) {
            // Psych: in front of everything, or just under the lowest character.
            self.luaDrawRemove(spr);
            if front == true {
                drawList.push(spr);
            } else {
                drawList.insert(self.luaLowestChar(), spr);
            }
            if st.getNamedProp(tag) != spr {
                st.add(spr);
            }
            self.luaRestack();
            return;
        }
        if st.getNamedProp(tag) == spr {
            // A converted stage prop: it's on the stage already.
            return;
        }
        // Psych puts it behind the characters, or with `front` over them.
        let mut lo = 100000;
        let mut hi = -100000;
        for slot in [0, 1, 2] {
            let mut c = self.luaChar(slot);
            if c != none {
                lo = min(lo, c.zIndex);
                hi = max(hi, c.zIndex);
            }
        }
        if lo == 100000 {
            lo = 0;
            hi = 0;
        }
        spr.zIndex = if front == true { hi + 1 + objects.len() } else { lo - 1 };
        st.add(spr);
        st.refresh();
    }

    fn removeLuaSprite(&mut self, tag, destroy) {
        let mut spr = objects.get(tag);
        if spr == none {
            return;
        }
        PlayState::instance.currentStage.remove(spr);
        if destroy == none || destroy {
            objects.remove(tag);
        }
    }

    fn addAnimationByPrefix(&mut self, tag, name, prefix, fps, looped) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return;
        }
        spr.animation.addByPrefix(name, prefix, if fps == none { 24 } else { fps }, looped != false);
        if spr.animation.curAnim == none {
            spr.animation.play(name, true);
            self.luaAnimOffset(tag, spr, name);
        }
    }

    fn luaSpriteAddAnimationByPrefix(&mut self, tag, name, prefix, fps, looped) {
        self.addAnimationByPrefix(tag, name, prefix, fps, looped);
    }

    fn addAnimationByIndices(&mut self, tag, name, prefix, indices, fps, looped) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return;
        }
        spr.animation.addByIndices(name, prefix, indices_of(indices), "", if fps == none { 24 } else { fps }, looped == true);
        if spr.animation.curAnim == none {
            spr.animation.play(name, true);
            self.luaAnimOffset(tag, spr, name);
        }
    }

    fn addAnimationByIndicesLoop(&mut self, tag, name, prefix, indices, fps) {
        self.addAnimationByIndices(tag, name, prefix, indices, fps, true);
    }

    fn addAnimation(&mut self, tag, name, frames, fps, looped) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return;
        }
        spr.animation.add(name, indices_of(frames), if fps == none { 24 } else { fps }, looped != false);
        if spr.animation.curAnim == none {
            spr.animation.play(name, true);
            self.luaAnimOffset(tag, spr, name);
        }
    }

    fn addOffset(&mut self, tag, anim, x, y) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return;
        }
        if self.luaIsChar(spr) {
            spr.setAnimationOffsets(anim, x, y);
            return;
        }
        // A Lua sprite (Psych's ModchartSprite): the offset is set whenever
        // the animation plays, and now if it's playing.
        let mut t = "" + tag;
        if !animOffsets.contains_key(t) {
            animOffsets.insert(t, #{});
        }
        let mut ox = if x == none { 0 } else { x };
        let mut oy = if y == none { 0 } else { y };
        animOffsets.get(t).insert("" + anim, [ox, oy]);
        if spr.animation.curAnim != none && spr.animation.curAnim.name == anim {
            spr.offset.set(ox, oy);
        }
    }

    // Set a Lua sprite's offset for the animation it's playing (`addOffset`).
    fn luaAnimOffset(&mut self, tag, spr, name) {
        let mut offs = animOffsets.get("" + tag);
        if offs != none {
            let mut o = offs.get("" + name);
            if o != none {
                spr.offset.set(o[0], o[1]);
            }
        }
    }

    fn playAnim(&mut self, tag, name, forced, reverse, frame) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return;
        }
        if self.luaIsChar(spr) {
            spr.playAnimation(name, forced == true);
        } else {
            spr.animation.play(name, forced == true, reverse == true, if frame == none { 0 } else { frame });
            self.luaAnimOffset(tag, spr, name);
        }
    }

    fn objectPlayAnimation(&mut self, tag, name, forced, frame) {
        self.playAnim(tag, name, forced, false, frame);
    }

    fn luaSpritePlayAnimation(&mut self, tag, name, forced) {
        self.playAnim(tag, name, forced, false, 0);
    }

    fn characterPlayAnim(&mut self, character, anim, forced) {
        let mut c = ("" + character).to_lower();
        let mut slot = if c == "boyfriend" || c == "bf" || c == "0" { 0 } else if c == "gf" || c == "girlfriend" || c == "2" { 2 } else { 1 };
        let mut ch = self.luaChar(slot);
        if ch != none {
            ch.playAnimation(anim, forced == true);
        }
    }

    fn characterDance(&mut self, character) {
        let mut c = ("" + character).to_lower();
        let mut slot = if c == "boyfriend" || c == "bf" { 0 } else if c == "gf" || c == "girlfriend" { 2 } else { 1 };
        let mut ch = self.luaChar(slot);
        if ch != none {
            ch.dance(true);
        }
    }

    fn setScrollFactor(&mut self, tag, x, y) {
        let mut spr = self.luaObject(tag);
        if spr != none {
            spr.scrollFactor.set(x, y);
        }
    }

    fn scaleObject(&mut self, tag, x, y, updateHitbox) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return;
        }
        spr.scale.set(x, y);
        if pendingVideos.contains_key("" + tag) {
            // (Psych's hitbox is still the 1x1 placeholder's.)
            spr.offset.set(-0.5 * (x - 1), -0.5 * (y - 1));
            return;
        }
        if updateHitbox != false {
            spr.updateHitbox();
        }
    }

    fn setGraphicSize(&mut self, tag, x, y, updateHitbox) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return;
        }
        if pendingVideos.contains_key("" + tag) {
            // On Psych's 1x1 placeholder: the size is the scale.
            let mut sx = if x > 0 { x } else { y };
            let mut sy = if y == none || y <= 0 { sx } else { y };
            self.scaleObject(tag, sx, sy, updateHitbox);
            return;
        }
        spr.setGraphicSize(x, if y == none { 0 } else { y });
        if updateHitbox != false {
            spr.updateHitbox();
        }
    }

    fn updateHitbox(&mut self, tag) {
        let mut spr = self.luaObject(tag);
        if spr != none && pendingVideos.contains_key("" + tag) {
            spr.offset.set(-0.5 * (spr.scale.x - 1), -0.5 * (spr.scale.y - 1));
            return;
        }
        if spr != none {
            spr.updateHitbox();
        }
    }

    fn screenCenter(&mut self, tag, pos) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return;
        }
        let mut p = if pos == none { "xy" } else { ("" + pos).to_lower() };
        if p.contains("x") {
            spr.x = (1280 - spr.width) / 2;
        }
        if p.contains("y") {
            spr.y = (720 - spr.height) / 2;
        }
    }

    fn setObjectCamera(&mut self, tag, camera) {
        let mut spr = self.luaObject(tag);
        if spr != none {
            spr.cameras = [self.luaCamera(camera)];
        }
    }

    fn setBlendMode(&mut self, tag, blend) {
        let mut spr = self.luaObject(tag);
        if spr != none {
            spr.blend = ("" + blend).to_lower();
        }
    }

    fn setObjectOrder(&mut self, tag, position) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return;
        }
        if self.luaIsHud(spr) {
            spr.zIndex = position;
            PlayState::instance.currentStage.refresh();
            return;
        }
        // A position in Psych's member list, not a layer number.
        self.luaDraw();
        self.luaDrawRemove(spr);
        let mut at = ("" + position).to_int();
        at = if at == none { drawList.length } else { min(max(at, 0), drawList.length) };
        drawList.insert(at, spr);
        self.luaRestack();
    }

    fn getObjectOrder(&mut self, tag) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return -1;
        }
        if self.luaIsHud(spr) {
            return spr.zIndex;
        }
        self.luaDraw();
        let mut i = drawList.index_of(spr);
        if i == none { -1 } else { i }
    }

    // Psych's camera zoom takes over from the engine's.
    fn luaZoomOn(&mut self) {
        if psyZoom == none {
            psyZoom = PlayState::instance.currentCameraZoom;
        }
    }
    fn luaZoomApply(&mut self) {
        PlayState::instance.tweenCameraZoom(psyZoom, 0, true, none);
    }

    // HUD parts: drawn over the stage, ordered among themselves.
    fn luaIsHud(&mut self, o) {
        let mut ps = PlayState::instance;
        o == ps.healthBar || o == ps.healthBarBG || o == ps.iconP1 || o == ps.iconP2 || o == ps.scoreText || standIns.values().contains(o) || texts.values().contains(o)
    }

    // Psych's member list as it stands now: the stage, minus the Lua stage's
    // sprites not added yet (they join at `addLuaSprite`).
    fn luaDraw(&mut self) {
        if drawList != none {
            return drawList;
        }
        let mut st = PlayState::instance.currentStage;
        let mut skip = [];
        let mut path = Paths::json("stages/" + st.id);
        if Assets::exists(path) {
            let mut data = Json::parse(Assets::getText(path));
            let mut names = if data == none { none } else { Reflect::field(data, "psychLuaProps") };
            if names != none {
                for n in names {
                    if !luaAdded.contains_key("" + n) {
                        let mut p = st.getNamedProp("" + n);
                        if p != none {
                            skip.push(p);
                        }
                    }
                }
            }
        }
        let mut items = [];
        for m in st.members {
            if !skip.contains(m) {
                items.push(m);
            }
        }
        items.sort_by(|a, b| a.zIndex - b.zIndex);
        drawList = items;
        drawList
    }

    fn luaDrawRemove(&mut self, o) {
        let mut i = drawList.index_of(o);
        if i != none {
            drawList.remove(i);
        }
    }

    // Where the lowest character is in the list (the end if none is).
    fn luaLowestChar(&mut self) {
        let mut best = drawList.length;
        for slot in [0, 1, 2] {
            let mut c = self.luaChar(slot);
            let mut i = if c == none { none } else { drawList.index_of(c) };
            if i != none && i < best {
                best = i;
            }
        }
        best
    }

    // Layers from the list's order.
    fn luaRestack(&mut self) {
        let mut i = 0;
        for o in drawList {
            let mut x = o;
            x.zIndex = i * 10;
            i += 1;
        }
        PlayState::instance.currentStage.refresh();
    }

    fn getMidpointX(&mut self, tag) {
        let mut s = self.luaObject(tag);
        if s == none { return 0; }
        if self.luaIsChar(s) {
            return s.x + self.luaCharDelta(s, false)[0] + self.luaCharSize(s)[0] / 2;
        }
        s.x + s.width / 2
    }

    fn getMidpointY(&mut self, tag) {
        let mut s = self.luaObject(tag);
        if s == none { return 0; }
        if self.luaIsChar(s) {
            return s.y + self.luaCharDelta(s, false)[1] + self.luaCharSize(s)[1] / 2;
        }
        s.y + s.height / 2
    }

    fn getGraphicMidpointX(&mut self, tag) {
        self.getMidpointX(tag)
    }

    fn getGraphicMidpointY(&mut self, tag) {
        self.getMidpointY(tag)
    }

    fn setColor(&mut self, tag, color) {
        let mut s = self.luaObject(tag);
        if s != none {
            s.color = color_of(color);
        }
    }

    fn loadGraphic(&mut self, tag, image, w, h) {
        let mut s = self.luaObject(tag);
        if s != none {
            s.loadGraphic(Paths::image(image));
        }
    }

    // ---- Tweens and timers ----

    fn luaTween(&mut self, tag, target, props_, duration, ease) {
        let mut props = props_;
        let mut dotted = false;
        for kv in tbl_pairs(props) {
            let mut k = kv[0];
            let mut v = kv[1];
            if ("" + k).contains(".") || type_of(v) == "string" {
                dotted = true;
            }
        }
        if type_of(target) == "string" && (dotted || target == "this" || target == "game") {
            self.luaPathTween(tag, target, props, duration, #{ ease: ease }, true);
            return;
        }
        let mut obj = if type_of(target) == "string" { self.luaResolve(target.split("."), target.split(".").len()) } else { target };
        if obj == none {
            warn_once("tween " + tag + ": nothing called " + target);
            return;
        }
        if self.luaIsChar(obj) {
            // Psych coordinates → the engine's.
            let mut d = self.luaCharDelta(obj, type_of(target) == "string" && target.ends_with("Group"));
            let mut fixed = #{};
            for kv in tbl_pairs(props) {
                let mut k = "" + kv[0];
                fixed.insert(k, if k == "x" { kv[1] - d[0] } else if k == "y" { kv[1] - d[1] } else { kv[1] });
            }
            props = fixed;
        }
        self.cancelTween(tag);
        let mut t = FlxTween::tween(obj, props, duration, #{ ease: ease_of(if ease == none { "linear" } else { ease }), onComplete: |mut tw| {
            tweens.remove(tag);
            self.psych_onTweenCompleted(tag, target);
        } });
        tweens.insert(tag, t);
    }

    fn doTweenX(&mut self, tag, vars_, value, duration, ease) {
        self.luaTween(tag, vars_, #{ x: value }, duration, ease);
    }

    fn doTweenY(&mut self, tag, vars_, value, duration, ease) {
        self.luaTween(tag, vars_, #{ y: value }, duration, ease);
    }

    fn doTweenAngle(&mut self, tag, vars_, value, duration, ease) {
        self.luaTween(tag, vars_, #{ angle: value }, duration, ease);
    }

    fn doTweenAlpha(&mut self, tag, vars_, value, duration, ease) {
        self.luaTween(tag, vars_, #{ alpha: value }, duration, ease);
    }

    fn doTweenZoom(&mut self, tag, vars_, value, duration, ease) {
        self.luaTween(tag, vars_, #{ zoom: value }, duration, ease);
    }

    fn doTweenColor(&mut self, tag, vars_, color, duration, ease) {
        let mut obj = self.luaResolve(vars_.split("."), vars_.split(".").len());
        if obj == none {
            return;
        }
        self.cancelTween(tag);
        let mut t = FlxTween::color(obj, duration, obj.color, color_of(color), #{ ease: ease_of(if ease == none { "linear" } else { ease }), onComplete: |mut tw| {
            tweens.remove(tag);
            self.psych_onTweenCompleted(tag, vars_);
        } });
        tweens.insert(tag, t);
    }

    // Psych 0.7's startTween(tag, vars, {x = 1, ['scale.x'] = 2, ...}, duration,
    // {ease = ..., startDelay = ..., onComplete = 'name'}): `vars` may be
    // `'this'` (PlayState: `defaultCamZoom`, `camGame.zoom`, ...). When done
    // it calls the function named by `onComplete`, as Psych does.
    fn startTween(&mut self, tag, vars_, values, duration, options) {
        let mut props = #{};
        for kv in tbl_pairs(values) {
            props.insert("" + kv[0], kv[1]);
        }
        let mut opts = #{};
        for kv in tbl_pairs(options) {
            opts.insert("" + kv[0], kv[1]);
        }
        self.luaPathTween(tag, "" + vars_, props, duration, opts, false);
    }

    // A tween of property paths under a Psych object (`camGame.zoom` on
    // `'this'`), each set through setProperty as it goes. `classic`: call
    // onTweenCompleted at the end (doTween*), else options.onComplete by name.
    fn luaPathTween(&mut self, tag, base, props, duration, options, classic) {
        self.cancelTween(tag);
        let mut keys = [];
        let mut ends = [];
        let mut root = if base == "this" || base == "game" || base == "instance" { "" } else { base + "." };
        for kv in tbl_pairs(props) {
            let mut k = kv[0];
            let mut v = kv[1];
            let mut end = v;
            if type_of(v) == "string" {
                let mut n = v.to_float();
                end = if n == none { color_of(v) } else { n };
            }
            keys.push(root + k);
            ends.push(end);
        }
        let mut starts = #{};
        let mut ease = tbl_get(options, "ease");
        let mut delay = tbl_get(options, "startDelay");
        let mut done = tbl_get(options, "onComplete");
        let mut t = FlxTween::num(0, 1, if duration == none { 1 } else { duration }, #{ ease: ease_of(if ease == none { "linear" } else { ease }), startDelay: if delay == none { 0 } else { delay }, onComplete: |mut tw| {
            tweens.remove(tag);
            if classic {
                self.psych_onTweenCompleted(tag, base);
            } else if done != none && done != "" {
                for s in scripts {
                    s.luaCall("" + done, tag, base, none, none, none);
                }
            }
        } }, |f| {
            let mut i = 0;
            while i < keys.len() {
                if !starts.contains_key(i) {
                    let mut v0 = self.getProperty(keys[i], false);
                    starts.insert(i, if v0 == none || type_of(v0) == "string" { ends[i] } else { v0 });
                }
                let mut a = starts.get(i);
                self.setProperty(keys[i], a + (ends[i] - a) * f, false);
                i += 1;
            }
        });
        tweens.insert(tag, t);
    }

    fn cancelTween(&mut self, tag) {
        let mut old = tweens.get(tag);
        if old != none {
            old.cancel();
            tweens.remove(tag);
        }
    }

    fn luaStrum(&mut self, note) {
        let mut n = note.to_int();
        let mut ps = PlayState::instance;
        let mut line = if n < 4 { ps.opponentStrumline } else { ps.playerStrumline };
        line.strumlineNotes.members[n % 4]
    }

    fn noteTweenX(&mut self, tag, note, value, duration, ease) {
        self.luaTween(tag, self.luaStrum(note), #{ x: value }, duration, ease);
    }

    fn noteTweenY(&mut self, tag, note, value, duration, ease) {
        self.luaTween(tag, self.luaStrum(note), #{ y: value }, duration, ease);
    }

    fn noteTweenAngle(&mut self, tag, note, value, duration, ease) {
        self.luaTween(tag, self.luaStrum(note), #{ angle: value }, duration, ease);
    }

    fn noteTweenAlpha(&mut self, tag, note, value, duration, ease) {
        self.luaTween(tag, self.luaStrum(note), #{ alpha: value }, duration, ease);
    }

    fn runTimer(&mut self, tag, time, loops) {
        self.cancelTimer(tag);
        let mut n = if loops == none { 1 } else { loops.to_int() };
        let mut t = FlxTimer::new().start(if time == none { 1 } else { time }, |mut tmr| {
            let mut left = tmr.loopsLeft;
            if left == 0 && n != 0 {
                timers.remove(tag);
            }
            self.psych_onTimerCompleted(tag, tmr.elapsedLoops, left);
        }, n);
        timers.insert(tag, t);
    }

    fn cancelTimer(&mut self, tag) {
        let mut old = timers.get(tag);
        if old != none {
            old.cancel();
            timers.remove(tag);
        }
    }

    // ---- The camera ----

    fn cameraFlash(&mut self, camera, color, duration, forced) {
        self.luaCamera(camera).flash(color_of(if color == none { "FFFFFF" } else { color }), if duration == none { 1 } else { duration }, none, forced == true);
    }

    fn cameraShake(&mut self, camera, intensity, duration) {
        self.luaCamera(camera).shake(intensity, duration);
    }

    fn cameraFade(&mut self, camera, color, duration, forced, fadeOut) {
        self.luaCamera(camera).fade(color_of(if color == none { "000000" } else { color }), if duration == none { 1 } else { duration }, fadeOut == true, none, forced == true);
    }

    fn cameraSetTarget(&mut self, target) {
        let mut ps = PlayState::instance;
        let mut t = ("" + target).to_lower();
        let mut c = self.luaChar(if t == "boyfriend" || t == "bf" { 0 } else if t == "gf" { 2 } else { 1 });
        if c != none {
            let mut p = c.cameraFocusPoint;
            ps.cameraFollowPoint.setPosition(p.x, p.y);
        }
    }

    fn setCameraScroll(&mut self, x, y) {
        let mut s = PlayState::instance.camGame.scroll;
        s.x = x;
        s.y = y;
    }

    fn getCameraFollowX(&mut self) {
        PlayState::instance.cameraFollowPoint.x
    }

    fn getCameraFollowY(&mut self) {
        PlayState::instance.cameraFollowPoint.y
    }

    // ---- Song and game ----

    // Psych's startVideo: after the video, the countdown (or, while the song
    // ends, the end).
    fn startVideo(&mut self, name, canSkip) {
        let mut kind = if self.luaEnding { "ENDING" } else if Conductor::instance.songPosition > 0 { "MIDSONG" } else { "STARTING" };
        VideoCutscene::play("" + name, kind);
    }

    // Psych's dialogue box, with the song's `data/<song>/<file>.json` (the
    // converter keeps them in `data/psych/<song>/`); the countdown (or the
    // song's end) follows it.
    fn startDialogue(&mut self, file, music) {
        PlayState::instance.startPsychDialogue("" + file, if music == none { "" } else { "" + music }, self.luaEnding);
    }

    // Psych preloads the character for a later `Change Character` (or the game
    // over): the engine loads those with the song already.
    fn addCharacterToList(&mut self, name, kind) {}

    fn playSound(&mut self, sound, volume, tag, looped) {
        let mut v = if volume == none { 1 } else { volume };
        if tag == none || tag == "" {
            FunkinSound::playOnce(Paths::sound(sound), v);
            return;
        }
        let mut t = "" + tag;
        self.stopSound(t);
        let mut snd = FunkinSound::load(Paths::sound(sound), v, looped == true, false, true, false, || {
            sounds.remove(t);
            for s in scripts {
                s.psych_onSoundFinished(t);
            }
        });
        sounds.insert(t, snd);
    }

    fn precacheImage(&mut self, name) {}
    fn precacheSound(&mut self, name) {}
    fn precacheMusic(&mut self, name) {}

    fn getSongPosition(&mut self) {
        Conductor::instance.songPosition
    }

    fn getHealth(&mut self) {
        PlayState::instance.health
    }

    fn setHealth(&mut self, v) {
        PlayState::instance.health = v;
    }

    fn addHealth(&mut self, v) {
        PlayState::instance.health += v;
    }

    fn getScore(&mut self) {
        PlayState::instance.songScore
    }

    fn setScore(&mut self, v) {
        PlayState::instance.songScore = v;
    }

    fn addScore(&mut self, v) {
        PlayState::instance.songScore += v;
    }

    fn getRandomInt(&mut self, lo, hi, exclude) {
        FlxG.random.int(if lo == none { 0 } else { lo }, if hi == none { 2147483647 } else { hi })
    }

    fn getRandomFloat(&mut self, lo, hi, exclude) {
        FlxG.random.float(if lo == none { 0 } else { lo }, if hi == none { 1 } else { hi })
    }

    fn getRandomBool(&mut self, chance) {
        FlxG.random.bool(if chance == none { 50 } else { chance })
    }

    fn getColorFromHex(&mut self, hex) {
        color_of(hex)
    }

    fn debugPrint(&mut self, a, b, c, d, e) {
        let mut s = "";
        for v in [a, b, c, d, e] {
            if v != none {
                s = s + v;
            }
        }
        trace(s);
    }

    fn close(&mut self) {
        self.luaOn = false;
    }

    fn endSong(&mut self) {
        PlayState::instance.endSong(true);
    }

    fn callOnLuas(&mut self, name, args) {
        let mut a = if is_tbl(args) { [tbl_get(args, 1), tbl_get(args, 2), tbl_get(args, 3), tbl_get(args, 4), tbl_get(args, 5)] } else { [none, none, none, none, none] };
        for s in scripts {
            s.luaCall(name, a[0], a[1], a[2], a[3], a[4]);
        }
    }

    // Psych 0.7's `triggerEvent(name, v1, v2)`: the built-in events the
    // engine has, and every script's onEvent.
    // Psych's built-in events (Change Character, Add Camera Zoom, Play Animation,
    // Hey!, ...) run as the chart's would; every script hears `onEvent` too.
    fn triggerEvent(&mut self, name, v1, v2) {
        let mut n = "" + name;
        PlayState::instance.psychTriggerEvent(n, if v1 == none { "" } else { "" + v1 }, if v2 == none { "" } else { "" + v2 });
        for s in scripts {
            s.psych_onEvent(n, if v1 == none { "" } else { "" + v1 }, if v2 == none { "" } else { "" + v2 }, Conductor::instance.songPosition);
        }
    }

    fn stringStartsWith(&mut self, s, start) {
        ("" + s).starts_with("" + start)
    }

    fn stringEndsWith(&mut self, s, end) {
        ("" + s).ends_with("" + end)
    }

    fn stringTrim(&mut self, s) {
        ("" + s).trim()
    }

    fn stringSplit(&mut self, s, sep) {
        let mut out = #{};
        let mut i = 1;
        for p in ("" + s).split("" + sep) {
            out.insert(i, p);
            i += 1;
        }
        out
    }

    // ---- Scripts (`addLuaScript`, `callScript`, ...) ----

    // A script's path as Psych names it: `scripts/x`, any case, no `.lua`.
    fn luaPathKey(&mut self, path) {
        let mut p = ("" + path).replace("\\", "/").to_lower();
        if p.ends_with(".lua") {
            p = p.slice(0, p.len() - 4);
        }
        while p.starts_with("./") || p.starts_with("/") {
            p = p.slice(if p.starts_with("./") { 2 } else { 1 }, p.len());
        }
        // `mods/<mod>/scripts/x` → `scripts/x`.
        if p.starts_with("mods/") {
            let mut rest = p.slice(5, p.len());
            let mut i = rest.find("/");
            if i != none {
                p = rest.slice(i + 1, rest.len());
            }
        }
        p
    }

    fn luaFindScript(&mut self, path) {
        let mut want = self.luaPathKey(path);
        for s in allScripts {
            let mut k = self.luaPathKey(s.luaFile);
            if k == want || k.ends_with("/" + want) {
                return s;
            }
        }
        none
    }

    // Turn on a script loaded off (`addLuaScript`): its main chunk and onCreate.
    fn luaStart(&mut self) {
        if self.luaOn {
            return;
        }
        self.luaOn = true;
        self.luaPosted = true;
        scripts.push(self);
        self.luaMain();
        self.psych_onCreate();
    }

    fn addLuaScript(&mut self, path, ignoreAlreadyRunning) {
        let mut s = self.luaFindScript(path);
        if s == none {
            warn_once("addLuaScript: no script " + path);
            return;
        }
        s.luaStart();
    }

    fn removeLuaScript(&mut self, path) {
        let mut s = self.luaFindScript(path);
        if s == none || !s.luaOn {
            return false;
        }
        s.luaOn = false;
        let mut keep = [];
        for o in scripts {
            if o != s {
                keep.push(o);
            }
        }
        scripts = keep;
        true
    }

    fn isRunning(&mut self, path) {
        let mut s = self.luaFindScript(path);
        s != none && s.luaOn
    }

    fn getRunningScripts(&mut self) {
        let mut out = #{};
        let mut i = 1;
        for s in scripts {
            out.insert(i, s.luaFile);
            i += 1;
        }
        out
    }

    fn callScript(&mut self, path, func, args) {
        let mut s = self.luaFindScript(path);
        if s == none || !s.luaOn {
            return none;
        }
        let mut a = if is_tbl(args) { [tbl_get(args, 1), tbl_get(args, 2), tbl_get(args, 3), tbl_get(args, 4), tbl_get(args, 5)] } else { [none, none, none, none, none] };
        s.luaCall("" + func, a[0], a[1], a[2], a[3], a[4])
    }

    fn setGlobalFromScript(&mut self, path, name, value) {
        warn_once("setGlobalFromScript isn't supported yet");
    }

    fn getGlobalFromScript(&mut self, path, name) {
        warn_once("getGlobalFromScript isn't supported yet");
        none
    }

    // ---- Custom substates (Psych's `CustomSubstate`) ----

    fn openCustomSubstate(&mut self, name, pauseGame) {
        if customSub != none {
            return;
        }
        customSub = "" + name;
        for s in scripts {
            s.psych_onCustomSubstateCreate(customSub);
        }
        for s in scripts {
            s.psych_onCustomSubstateCreatePost(customSub);
        }
    }

    fn closeCustomSubstate(&mut self) {
        if customSub == none {
            return false;
        }
        let mut n = customSub;
        customSub = none;
        for s in scripts {
            s.psych_onCustomSubstateDestroy(n);
        }
        true
    }

    fn insertToCustomSubstate(&mut self, tag, pos) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return false;
        }
        spr.cameras = [PlayState::instance.camCutscene];
        PlayState::instance.currentStage.add(spr);
        true
    }

    // ---- Texts ----

    fn makeLuaText(&mut self, tag, text, width, x, y) {
        let mut t = ("" + tag).replace(".", "");
        self.removeLuaText(t, true);
        let mut txt = FlxText::new(if x == none { 0 } else { x }, if y == none { 0 } else { y }, if width == none { 0 } else { width }, if text == none { "" } else { "" + text }, 16);
        txt.setFormat("vcr.ttf", 16, 4294967295, "center", "OUTLINE", 4278190080);
        txt.borderSize = 2;
        objects.insert(t, txt);
        texts.insert(t, txt);
    }

    fn addLuaText(&mut self, tag) {
        let mut txt = texts.get(tag);
        if txt != none {
            PlayState::instance.add(txt);
        }
    }

    fn removeLuaText(&mut self, tag, destroy) {
        let mut txt = texts.get(tag);
        if txt == none {
            return;
        }
        PlayState::instance.remove(txt);
        if destroy == none || destroy {
            texts.remove(tag);
            objects.remove(tag);
        }
    }

    fn luaTextExists(&mut self, tag) {
        texts.contains_key(tag)
    }

    // A text by tag (a Lua text, or one of the HUD's).
    fn luaText(&mut self, tag) {
        let mut t = texts.get(tag);
        if t != none {
            return t;
        }
        self.luaObject(tag)
    }

    fn setTextString(&mut self, tag, text) {
        let mut t = self.luaText(tag);
        if t != none {
            t.text = if text == none { "" } else { "" + text };
        }
        t != none
    }

    fn getTextString(&mut self, tag) {
        let mut t = self.luaText(tag);
        if t == none { none } else { t.text }
    }

    fn setTextSize(&mut self, tag, size) {
        let mut t = self.luaText(tag);
        if t != none {
            t.size = size;
        }
        t != none
    }

    fn getTextSize(&mut self, tag) {
        let mut t = self.luaText(tag);
        if t == none { -1 } else { t.size }
    }

    fn setTextWidth(&mut self, tag, width) {
        let mut t = self.luaText(tag);
        if t != none {
            t.fieldWidth = width;
        }
        t != none
    }

    fn getTextWidth(&mut self, tag) {
        let mut t = self.luaText(tag);
        if t == none { 0 } else { t.fieldWidth }
    }

    fn setTextHeight(&mut self, tag, height) {
        self.luaText(tag) != none
    }

    fn setTextAutoSize(&mut self, tag, value) {
        self.luaText(tag) != none
    }

    fn setTextBorder(&mut self, tag, size, color, style) {
        let mut t = self.luaText(tag);
        if t == none {
            return false;
        }
        let mut sz = if size == none { 0 } else { size };
        t.borderSize = sz;
        if color != none {
            t.borderColor = color_of(color);
        }
        let mut st = if style == none { "outline" } else { ("" + style).to_lower() };
        t.borderStyle = if sz <= 0 || st == "none" { "NONE" } else if st == "shadow" { "SHADOW" } else { "OUTLINE" };
        true
    }

    fn setTextColor(&mut self, tag, color) {
        let mut t = self.luaText(tag);
        if t != none {
            t.color = color_of(color);
        }
        t != none
    }

    fn setTextFont(&mut self, tag, font) {
        let mut t = self.luaText(tag);
        if t != none {
            t.font = "" + font;
        }
        t != none
    }

    fn getTextFont(&mut self, tag) {
        let mut t = self.luaText(tag);
        if t == none { none } else { t.font }
    }

    fn setTextItalic(&mut self, tag, italic) {
        self.luaText(tag) != none
    }

    fn setTextAlignment(&mut self, tag, alignment) {
        let mut t = self.luaText(tag);
        if t != none {
            let mut a = if alignment == none { "left" } else { ("" + alignment).trim().to_lower() };
            t.alignment = if a == "right" { "right" } else if a == "center" { "center" } else { "left" };
        }
        t != none
    }

    // ---- Sounds and music ----

    fn luaSound(&mut self, tag) {
        if tag == none || tag == "" {
            return FlxG.sound.music;
        }
        sounds.get("" + tag)
    }

    fn playMusic(&mut self, sound, volume, looped) {
        FlxG.sound.playMusic(Paths::music("" + sound), if volume == none { 1 } else { volume }, looped == true);
    }

    fn stopSound(&mut self, tag) {
        let mut s = self.luaSound(tag);
        if s != none {
            s.stop();
        }
        if tag != none && tag != "" {
            sounds.remove("" + tag);
        }
    }

    fn pauseSound(&mut self, tag) {
        let mut s = self.luaSound(tag);
        if s != none {
            s.pause();
        }
    }

    fn resumeSound(&mut self, tag) {
        let mut s = self.luaSound(tag);
        if s != none {
            s.resume();
        }
    }

    fn soundFadeIn(&mut self, tag, duration, from, to) {
        let mut s = self.luaSound(tag);
        if s != none {
            s.fadeIn(duration, if from == none { 0 } else { from }, if to == none { 1 } else { to });
        }
    }

    fn soundFadeOut(&mut self, tag, duration, to) {
        let mut s = self.luaSound(tag);
        if s != none {
            s.fadeOut(duration, if to == none { 0 } else { to });
        }
    }

    fn soundFadeCancel(&mut self, tag) {}

    fn musicFadeIn(&mut self, duration, from, to) {
        self.soundFadeIn("", duration, from, to);
    }

    fn musicFadeOut(&mut self, duration, to) {
        self.soundFadeOut("", duration, to);
    }

    fn setSoundVolume(&mut self, tag, value) {
        let mut s = self.luaSound(tag);
        if s != none {
            s.volume = value;
        }
    }

    fn getSoundVolume(&mut self, tag) {
        let mut s = self.luaSound(tag);
        if s == none { 0 } else { s.volume }
    }

    fn getSoundTime(&mut self, tag) {
        let mut s = self.luaSound(tag);
        if s == none { 0 } else { s.time }
    }

    fn setSoundTime(&mut self, tag, value) {
        let mut s = self.luaSound(tag);
        if s != none {
            s.time = value;
        }
    }

    fn getSoundPitch(&mut self, tag) {
        1
    }

    fn setSoundPitch(&mut self, tag, value) {}

    fn luaSoundExists(&mut self, tag) {
        sounds.contains_key("" + tag)
    }

    // ---- Keys ----

    // Psych's `keyJustPressed('left')`...: the player's controls.
    fn luaControl(&mut self, name, suffix) {
        let mut n = ("" + name).to_lower();
        let mut c = PlayState::instance.controls;
        if n == "left" || n == "down" || n == "up" || n == "right" {
            return Reflect::getProperty(c, "NOTE_" + n.to_upper() + suffix);
        }
        if n == "space" {
            let mut set = if suffix == "_P" { FlxG.keys.justPressed } else if suffix == "_R" { FlxG.keys.justReleased } else { FlxG.keys.pressed };
            return Reflect::getProperty(set, "SPACE");
        }
        Reflect::getProperty(c, n.to_upper() + suffix) == true
    }

    fn keyJustPressed(&mut self, name) {
        self.luaControl(name, "_P")
    }

    fn keyPressed(&mut self, name) {
        self.luaControl(name, "")
    }

    fn keyReleased(&mut self, name) {
        self.luaControl(name, "_R")
    }

    fn keyboardJustPressed(&mut self, name) {
        Reflect::getProperty(FlxG.keys.justPressed, ("" + name).to_upper()) == true
    }

    fn keyboardPressed(&mut self, name) {
        Reflect::getProperty(FlxG.keys.pressed, ("" + name).to_upper()) == true
    }

    fn keyboardReleased(&mut self, name) {
        Reflect::getProperty(FlxG.keys.justReleased, ("" + name).to_upper()) == true
    }

    fn anyGamepadJustPressed(&mut self, name) { false }
    fn anyGamepadPressed(&mut self, name) { false }
    fn anyGamepadReleased(&mut self, name) { false }
    fn gamepadJustPressed(&mut self, id, name) { false }
    fn gamepadPressed(&mut self, id, name) { false }
    fn gamepadReleased(&mut self, id, name) { false }
    fn gamepadAnalogX(&mut self, id, left) { 0 }
    fn gamepadAnalogY(&mut self, id, left) { 0 }

    fn getMouseX(&mut self, camera) {
        FlxG.mouse.x
    }

    fn getMouseY(&mut self, camera) {
        FlxG.mouse.y
    }

    fn mouseClicked(&mut self, button) {
        FlxG.mouse.justPressed == true
    }

    fn mousePressed(&mut self, button) {
        FlxG.mouse.pressed == true
    }

    fn mouseReleased(&mut self, button) {
        FlxG.mouse.justReleased == true
    }

    // ---- Save data (`initSaveData`): a save file of this script's mod,
    // `<data>/mod-saves/<mod>/<folder>/<name>.json` (see `ModSave`). ----

    fn luaSave(&mut self, name) {
        if self.luaSaves == none { self.luaSaves = #{}; }
        let mut s = Reflect::field(self.luaSaves, "" + name);
        if s == none {
            // Psych needs `initSaveData` first; open it with Psych's default folder.
            self.initSaveData(name, none);
            s = Reflect::field(self.luaSaves, "" + name);
        }
        s
    }

    fn initSaveData(&mut self, name, folder) {
        if self.luaSaves == none { self.luaSaves = #{}; }
        let mut f = if folder == none || ("" + folder) == "" { "psychenginemods" } else { "" + folder };
        Reflect::setField(self.luaSaves, "" + name, #{ owner: ModSave::owner(), folder: f });
    }

    fn luaSaveData(&mut self, name) {
        let mut s = self.luaSave(name);
        ModSave::load(s.owner, s.folder, "" + name)
    }

    fn getDataFromSave(&mut self, name, field, default) {
        let mut v = Reflect::field(self.luaSaveData(name), "" + field);
        if v != none { return v; }
        // Saved before saves had their own files: kept with the mods' options.
        let mut opts = Save::instance.modOptions;
        let mut k = "psych-save:" + name + ":" + field;
        if opts.exists(k) { opts.get(k) } else { default }
    }

    fn setDataFromSave(&mut self, name, field, value) {
        Reflect::setField(self.luaSaveData(name), "" + field, value);
    }

    fn flushSaveData(&mut self, name) {
        let mut s = self.luaSave(name);
        ModSave::flush(s.owner, s.folder, "" + name, self.luaSaveData(name));
    }

    fn eraseSaveData(&mut self, name) {
        let mut s = self.luaSave(name);
        ModSave::erase(s.owner, s.folder, "" + name);
    }

    // Psych's mod settings (`data/settings.json`): the converter puts them on
    // the options screen's MODS page and fills in the defaults.
    fn getModSetting(&mut self, saveTag, modName) {
        let mut opts = Save::instance.modOptions;
        let mut k = "psych-setting:" + saveTag;
        if opts.exists(k) {
            return opts.get(k);
        }
        warn_once("getModSetting: no setting " + saveTag);
        none
    }

    // ---- Files ----

    fn checkFileExists(&mut self, filename, absolute) {
        Assets::exists(Paths::file("" + filename))
    }

    fn getTextFromFile(&mut self, path, ignoreModFolders) {
        let mut p = Paths::file("" + path);
        if Assets::exists(p) { Assets::getText(p) } else { none }
    }

    fn directoryFileList(&mut self, folder) {
        #{}
    }

    fn saveFile(&mut self, path, content, absolute) {
        warn_once("saveFile isn't supported");
        false
    }

    fn deleteFile(&mut self, path, ignoreModFolders, absolute) {
        false
    }

    // ---- Song and game ----

    fn exitSong(&mut self, skipTransition) {
        PlayState::instance.psychExitSong();
    }

    fn restartSong(&mut self, skipTransition) {
        PlayState::instance.psychRestartSong();
    }

    fn loadSong(&mut self, name, difficultyNum) {
        let mut want = ("" + name).to_lower().replace(" ", "-");
        if want == "" || want == ("" + PlayState::instance.currentSong.id).to_lower() {
            PlayState::instance.psychRestartSong();
            return;
        }
        warn_once("loadSong(" + name + ") of another song isn't supported yet");
    }

    fn startCountdown(&mut self) {
        PlayState::instance.startCountdown();
        true
    }

    fn getSongName(&mut self) {
        PlayState::instance.currentSong.id
    }

    fn setMisses(&mut self, v) { misses = v; }
    fn addMisses(&mut self, v) { misses += v; }
    fn getMisses(&mut self) { misses }
    fn setHits(&mut self, v) { hits = v; }
    fn addHits(&mut self, v) { hits += v; }
    fn getHits(&mut self) { hits }
    fn setRatingPercent(&mut self, v) {}
    fn setRatingName(&mut self, v) {}
    fn setRatingFC(&mut self, v) {}
    fn updateScoreText(&mut self) {}

    // The time bar isn't drawn here; the health bar takes the colours.
    fn setHealthBarColors(&mut self, left, right) {
        let mut l = if left == none || left == "" { "FF0000" } else { left };
        let mut r = if right == none || right == "" { "66FF33" } else { right };
        PlayState::instance.healthBar.createFilledBar(color_of(l), color_of(r));
    }

    fn setTimeBarColors(&mut self, left, right) {}

    fn getCharacterX(&mut self, kind) {
        self.luaCharX(self.luaSlot(kind))
    }

    fn getCharacterY(&mut self, kind) {
        self.luaCharY(self.luaSlot(kind))
    }

    // (Psych's setCharacterX moves the character's group.)
    fn setCharacterX(&mut self, kind, value) {
        let mut c = self.luaChar(self.luaSlot(kind));
        if c != none {
            c.x = value - self.luaCharDelta(c, true)[0];
        }
    }

    fn setCharacterY(&mut self, kind, value) {
        let mut c = self.luaChar(self.luaSlot(kind));
        if c != none {
            c.y = value - self.luaCharDelta(c, true)[1];
        }
    }

    // `'dad'` / `'opponent'` / 1, `'gf'` / `'girlfriend'` / 2, else the player.
    fn luaSlot(&mut self, kind) {
        let mut k = ("" + kind).to_lower();
        if k == "dad" || k == "opponent" || k == "1" { 1 } else if k == "gf" || k == "girlfriend" || k == "2" { 2 } else { 0 }
    }

    fn getScreenPositionX(&mut self, tag, camera) {
        let mut s = self.luaObject(tag);
        if s == none {
            return 0;
        }
        let mut cam = self.luaCamera(if camera == none { "game" } else { camera });
        s.x - cam.scroll.x * s.scrollFactor.x
    }

    fn getScreenPositionY(&mut self, tag, camera) {
        let mut s = self.luaObject(tag);
        if s == none {
            return 0;
        }
        let mut cam = self.luaCamera(if camera == none { "game" } else { camera });
        s.y - cam.scroll.y * s.scrollFactor.y
    }

    fn objectsOverlap(&mut self, a, b) {
        let mut o1 = self.luaObject(a);
        let mut o2 = self.luaObject(b);
        if o1 == none || o2 == none {
            return false;
        }
        o1.x < o2.x + o2.width && o2.x < o1.x + o1.width && o1.y < o2.y + o2.height && o2.y < o1.y + o1.height
    }

    fn getCameraScrollX(&mut self) {
        PlayState::instance.camGame.scroll.x
    }

    fn getCameraScrollY(&mut self) {
        PlayState::instance.camGame.scroll.y
    }

    fn addCameraScroll(&mut self, x, y) {
        let mut s = PlayState::instance.camGame.scroll;
        s.x += if x == none { 0 } else { x };
        s.y += if y == none { 0 } else { y };
    }

    fn setCameraFollowPoint(&mut self, x, y) {
        PlayState::instance.cameraFollowPoint.setPosition(x, y);
    }

    fn addCameraFollowPoint(&mut self, x, y) {
        let mut p = PlayState::instance.cameraFollowPoint;
        p.setPosition(p.x + (if x == none { 0 } else { x }), p.y + (if y == none { 0 } else { y }));
    }

    fn getColorFromName(&mut self, name) {
        let mut n = ("" + name).trim().to_lower();
        let mut names = #{ "white": "FFFFFF", "black": "000000", "red": "FF0000", "green": "008000", "lime": "00FF00", "blue": "0000FF",
            "yellow": "FFFF00", "cyan": "00FFFF", "magenta": "FF00FF", "pink": "FFC0CB", "purple": "800080", "orange": "FFA500",
            "brown": "8B4513", "gray": "808080", "grey": "808080", "transparent": "00000000" };
        let mut v = names.get(n);
        if v == none { color_of(name) } else { color_of(v) }
    }

    fn getColorFromString(&mut self, name) {
        self.getColorFromName(name)
    }

    fn FlxColor(&mut self, name) {
        self.getColorFromName(name)
    }

    fn noteTweenDirection(&mut self, tag, note, value, duration, ease) {
        self.luaTween(tag, self.luaStrum(note), #{ direction: value }, duration, ease);
    }

    fn loadFrames(&mut self, tag, image, spriteType) {
        let mut s = self.luaObject(tag);
        if s != none {
            s.frames = Paths::getSparrowAtlas("" + image);
        }
    }

    fn loadMultipleFrames(&mut self, tag, images) {
        warn_once("loadMultipleFrames isn't supported yet");
    }

    // ---- Groups (`setPropertyFromGroup('playerStrums', ...)`) ----

    // A receptor by group and index (`strumLineNotes`: the opponent's 0-3, then the player's).
    fn luaGroupStrum(&mut self, group, index) {
        let mut i = ("" + index).to_int();
        if i == none || i < 0 {
            return none;
        }
        let mut g = "" + group;
        if g == "opponentStrums" {
            return if i < 4 { self.luaStrum(i) } else { none };
        }
        if g == "playerStrums" {
            return if i < 4 { self.luaStrum(i + 4) } else { none };
        }
        if g == "strumLineNotes" {
            return if i < 8 { self.luaStrum(i) } else { none };
        }
        none
    }

    fn luaGetPath(&mut self, obj, path) {
        let mut parts = ("" + path).split(".");
        let mut o = obj;
        let mut i = 0;
        while i < parts.len() - 1 && o != none {
            o = Reflect::getProperty(o, self.luaField(o, parts[i]));
            i += 1;
        }
        if o == none { none } else { Reflect::getProperty(o, self.luaField(o, parts[parts.len() - 1])) }
    }

    fn luaSetPath(&mut self, obj, path, value) {
        let mut parts = ("" + path).split(".");
        let mut o = obj;
        let mut i = 0;
        while i < parts.len() - 1 && o != none {
            o = Reflect::getProperty(o, self.luaField(o, parts[i]));
            i += 1;
        }
        if o != none {
            Reflect::setProperty(o, self.luaField(o, parts[parts.len() - 1]), value);
        }
    }

    fn updateHitboxFromGroup(&mut self, group, index) {}

    fn addToGroup(&mut self, group, tag, index) {
        warn_once("addToGroup isn't supported yet");
    }

    fn removeFromGroup(&mut self, group, index, tag, destroy) {
        warn_once("removeFromGroup isn't supported yet");
    }

    // ---- Psych 0.6's names ----

    fn luaSpriteMakeGraphic(&mut self, tag, width, height, color) {
        self.makeGraphic(tag, width, height, color);
    }

    fn luaSpriteAddAnimationByIndices(&mut self, tag, name, prefix, indices, fps) {
        self.addAnimationByIndices(tag, name, prefix, indices, fps, false);
    }

    fn setLuaSpriteCamera(&mut self, tag, camera) {
        self.setObjectCamera(tag, camera);
    }

    fn setLuaSpriteScrollFactor(&mut self, tag, x, y) {
        self.setScrollFactor(tag, x, y);
    }

    fn scaleLuaSprite(&mut self, tag, x, y) {
        self.scaleObject(tag, x, y, true);
    }

    fn getPropertyLuaSprite(&mut self, tag, field) {
        let mut s = self.luaObject(tag);
        if s == none { none } else { self.luaGetPath(s, field) }
    }

    fn setPropertyLuaSprite(&mut self, tag, field, value) {
        let mut s = self.luaObject(tag);
        if s != none {
            self.luaSetPath(s, field, value);
        }
    }

    // ---- HScript (not run here) ----

    // Psych keeps one HScript per Lua script; here each code string is a
    // class (translated the first time it runs) with an object per script,
    // whose functions stay for `runHaxeFunction`.
    fn runHaxeCode(&mut self, code, varsToBring, funcToRun, funcArgs) {
        if code == none {
            return none;
        }
        let mut src = "" + code;
        let mut bring = #{};
        if is_tbl(varsToBring) {
            let mut pre = "";
            for kv in tbl_pairs(varsToBring) {
                let mut n = ("" + kv[0]).trim();
                bring.insert(n, kv[1]);
                pre = pre + "var " + n + " = hxBring(\"" + n + "\");\n";
            }
            src = pre + src;
        }
        if !luaHxByFile.contains_key(self.luaFile) {
            luaHxByFile.insert(self.luaFile, #{});
            luaHxListByFile.insert(self.luaFile, []);
        }
        let mut made = luaHxByFile.get(self.luaFile);
        let mut h = made.get(src);
        if h == none {
            h = PsychRuntime::haxeInstance(src);
            if h == none {
                return none;
            }
            h.hxLua = self;
            made.insert(src, h);
            luaHxListByFile.get(self.luaFile).push(h);
        }
        let mut before = hxBroughtNow;
        hxBroughtNow = bring;
        let mut ret = h.luaMain();
        hxBroughtNow = before;
        if funcToRun != none && funcToRun != "" {
            return self.runHaxeFunction(funcToRun, funcArgs);
        }
        ret
    }

    fn runHaxeFunction(&mut self, func, args) {
        let mut name = "" + func;
        // Lua's `{a, b}` (or a plain list).
        let mut a = [none, none, none, none, none];
        if is_tbl(args) {
            a = [tbl_get(args, 1), tbl_get(args, 2), tbl_get(args, 3), tbl_get(args, 4), tbl_get(args, 5)];
        }
        let mut list = luaHxListByFile.get(self.luaFile);
        let mut i = if list == none { -1 } else { list.len() - 1 };
        while i >= 0 {
            let mut h = list[i];
            if h.hxFuncs().contains(name) {
                return h.luaCall(name, a[0], a[1], a[2], a[3], a[4]);
            }
            i -= 1;
        }
        warn_once("runHaxeFunction: no HScript function " + name);
        none
    }

    // Classes are reached by name already.
    fn addHaxeLibrary(&mut self, lib, package) {}

    // A Lua function made in HScript (`createGlobalCallback` / `createCallback`).
    fn luaCustom(&mut self, name, args) {
        let mut f = luaCustomFns.get("" + name);
        if f == none {
            return self.unsupported(name);
        }
        let mut a = args;
        if a.len() == 0 { return f(); }
        if a.len() == 1 { return f(a[0]); }
        if a.len() == 2 { return f(a[0], a[1]); }
        if a.len() == 3 { return f(a[0], a[1], a[2]); }
        if a.len() == 4 { return f(a[0], a[1], a[2], a[3]); }
        if a.len() == 5 { return f(a[0], a[1], a[2], a[3], a[4]); }
        f(a[0], a[1], a[2], a[3], a[4], a[5])
    }

    // ---- Psych 1.0's reflection (`callMethod('boyfriend.playAnim', {'hey', true})`) ----

    fn callMethod(&mut self, path, args) {
        let mut parts = ("" + path).split(".");
        let mut m = parts[parts.len() - 1];
        let mut obj = if parts.len() == 1 { PlayState::instance } else { self.luaResolve(parts, parts.len() - 1) };
        if obj == none {
            return none;
        }
        let mut a = if is_tbl(args) { [tbl_get(args, 1), tbl_get(args, 2), tbl_get(args, 3), tbl_get(args, 4)] } else { [none, none, none, none] };
        if m == "playAnim" {
            if self.luaIsChar(obj) { obj.playAnimation(a[0], a[1] == true); } else { obj.animation.play(a[0], a[1] == true); }
            return none;
        }
        if m == "dance" { obj.dance(true); return none; }
        if m == "setPosition" { obj.setPosition(a[0], a[1]); return none; }
        if m == "screenCenter" { obj.screenCenter(); return none; }
        if m == "updateHitbox" { obj.updateHitbox(); return none; }
        if m == "setGraphicSize" { obj.setGraphicSize(a[0], if a[1] == none { 0 } else { a[1] }); return none; }
        if m == "kill" { obj.kill(); return none; }
        if m == "revive" { obj.revive(); return none; }
        if m == "flash" { obj.flash(color_of(if a[0] == none { "FFFFFF" } else { a[0] }), if a[1] == none { 1 } else { a[1] }); return none; }
        if m == "shake" { obj.shake(a[0], a[1]); return none; }
        if m == "fade" { obj.fade(color_of(if a[0] == none { "000000" } else { a[0] }), if a[1] == none { 1 } else { a[1] }, a[2] == true, none, a[3] == true); return none; }
        warn_once("callMethod(" + path + ") isn't supported yet");
        none
    }

    fn callMethodFromClass(&mut self, cls, path, args) {
        warn_once("callMethodFromClass(" + cls + ", " + path + ") isn't supported yet");
        none
    }

    // `createInstance(tag, 'flixel.FlxCamera', {args})`: the classes mods
    // build this way, made the engine's way and kept under `tag`.
    fn createInstance(&mut self, tag, cls, args) {
        let mut t = "" + tag;
        let mut parts = ("" + cls).split(".");
        let mut c = parts[parts.len() - 1];
        let mut a = [none, none, none, none, none];
        if is_tbl(args) {
            a = [tbl_get(args, 1), tbl_get(args, 2), tbl_get(args, 3), tbl_get(args, 4), tbl_get(args, 5)];
        }
        let mut obj = none;
        if c == "FlxCamera" {
            obj = FlxCamera::new(luaOr(a[0], 0), luaOr(a[1], 0), luaOr(a[2], 0), luaOr(a[3], 0), luaOr(a[4], 0));
            instanceCams.insert(t, true);
        } else if c == "FlxObject" {
            // Only a point and a box (camera targets, mostly): never drawn.
            obj = FunkinSprite::new(luaOr(a[0], 0), luaOr(a[1], 0));
            obj.visible = false;
            obj.width = luaOr(a[2], 0);
            obj.height = luaOr(a[3], 0);
        } else if c == "FlxSprite" || c == "FunkinSprite" {
            obj = FunkinSprite::new(luaOr(a[0], 0), luaOr(a[1], 0));
            if a[2] != none && a[2] != "" {
                obj.loadGraphic(Paths::image(a[2]));
            }
        } else if c == "FlxText" {
            obj = FlxText::new(luaOr(a[0], 0), luaOr(a[1], 0), luaOr(a[2], 0), "" + luaOr(a[3], ""), luaOr(a[4], 8));
            texts.insert(t, obj);
        } else {
            warn_once("createInstance(" + cls + ") isn't supported yet");
            return false;
        }
        objects.insert(t, obj);
        true
    }

    fn addInstance(&mut self, tag, front) {
        let mut t = "" + tag;
        if texts.contains_key(t) {
            self.addLuaText(t);
        } else if objects.contains_key(t) && !instanceCams.contains_key(t) {
            self.addLuaSprite(t, front);
        }
    }

    // Psych Online's: played alone here.
    fn isRoomConnected(&mut self) { false }
    fn playsAsBF(&mut self) { true }
    fn send(&mut self, a, b) {}

    // ---- Shaders (`shaders/<name>.frag`, Flixel's GLSL) ----

    fn initLuaShader(&mut self, name, glslVersion) {
        let mut n = "" + name;
        if shaderCode.contains_key(n) {
            return true;
        }
        let mut p = Paths::frag(n);
        if !Assets::exists(p) {
            warn_once("initLuaShader: no shaders/" + n + ".frag");
            return false;
        }
        shaderCode.insert(n, Assets::getText(p));
        true
    }

    fn setSpriteShader(&mut self, tag, name) {
        let mut spr = self.luaObject(tag);
        if spr == none || !self.initLuaShader(name, none) {
            return false;
        }
        let mut sh = FlxRuntimeShader::new(shaderCode.get("" + name));
        spr.shader = sh;
        spriteShaders.insert("" + tag, sh);
        true
    }

    fn removeSpriteShader(&mut self, tag) {
        let mut spr = self.luaObject(tag);
        if spr == none {
            return false;
        }
        spr.shader = none;
        spriteShaders.remove("" + tag);
        true
    }

    fn luaShader(&mut self, tag) {
        let mut sh = spriteShaders.get("" + tag);
        if sh != none {
            return sh;
        }
        let mut spr = self.luaObject(tag);
        if spr == none { none } else { spr.shader }
    }

    // A Lua table (or a value) → a list.
    fn luaList(&mut self, v) {
        if type_of(v) == "list" {
            return v;
        }
        if is_tbl(v) {
            let mut out = [];
            let mut i = 1;
            while tbl_get(v, i) != none {
                out.push(tbl_get(v, i));
                i += 1;
            }
            return out;
        }
        [v]
    }

    fn setShaderFloat(&mut self, tag, prop, value) {
        let mut sh = self.luaShader(tag);
        if sh != none { sh.setFloat("" + prop, value); }
        sh != none
    }

    fn setShaderInt(&mut self, tag, prop, value) {
        let mut sh = self.luaShader(tag);
        if sh != none { sh.setInt("" + prop, value); }
        sh != none
    }

    fn setShaderBool(&mut self, tag, prop, value) {
        let mut sh = self.luaShader(tag);
        if sh != none { sh.setBool("" + prop, value == true); }
        sh != none
    }

    fn setShaderFloatArray(&mut self, tag, prop, values) {
        let mut sh = self.luaShader(tag);
        if sh != none { sh.setFloatArray("" + prop, self.luaList(values)); }
        sh != none
    }

    fn setShaderIntArray(&mut self, tag, prop, values) {
        let mut sh = self.luaShader(tag);
        if sh != none { sh.setIntArray("" + prop, self.luaList(values)); }
        sh != none
    }

    fn setShaderBoolArray(&mut self, tag, prop, values) {
        let mut sh = self.luaShader(tag);
        if sh != none { sh.setBoolArray("" + prop, self.luaList(values)); }
        sh != none
    }

    fn setShaderSampler2D(&mut self, tag, prop, bitmapPath) {
        let mut sh = self.luaShader(tag);
        if sh != none { sh.setSampler2D("" + prop, "" + bitmapPath); }
        sh != none
    }

    fn getShaderFloat(&mut self, tag, prop) {
        let mut sh = self.luaShader(tag);
        if sh == none { none } else { sh.getFloat("" + prop) }
    }

    fn getShaderInt(&mut self, tag, prop) {
        let mut sh = self.luaShader(tag);
        if sh == none { none } else { sh.getInt("" + prop) }
    }

    fn getShaderBool(&mut self, tag, prop) {
        let mut sh = self.luaShader(tag);
        if sh == none { none } else { sh.getBool("" + prop) }
    }

    fn getShaderFloatArray(&mut self, tag, prop) {
        let mut sh = self.luaShader(tag);
        if sh == none { none } else { sh.getFloatArray("" + prop) }
    }

    fn getShaderIntArray(&mut self, tag, prop) {
        self.getShaderFloatArray(tag, prop)
    }

    fn getShaderBoolArray(&mut self, tag, prop) {
        self.getShaderFloatArray(tag, prop)
    }

    // ---- makeVideoSprite (a common mod helper, not Psych's own) ----

    // makeVideoSprite(tag, video, x, y, camera, loop): a video playing as a
    // sprite, `<tag>_video`; onVideoFinished(tag) when it ends.
    fn makeVideoSprite(&mut self, tag, file, x, y, camera, shouldLoop) {
        let mut t = "" + tag + "_video";
        if objects.contains_key(t) {
            return;
        }
        let mut v = FunkinVideoSprite::new(if x == none { 0 } else { x }, if y == none { 0 } else { y });
        if !v.load(Paths::videos("" + file)) {
            warn_once("makeVideoSprite: no video " + file);
            return;
        }
        objects.insert(t, v);
        pendingVideos.insert(t, true);
        let mut name = "" + tag;
        v.bitmap.onEndReached.add(|| {
            if shouldLoop == true {
                v.load(Paths::videos("" + file));
                v.play();
                return;
            }
            objects.remove(t);
            v.visible = false;
            for s in scripts {
                s.psych_onVideoFinished(name);
            }
        });
        PlayState::instance.add(v);
        self.setObjectCamera(t, if camera == none { "camGame" } else { camera });
        v.play();
    }

    // ---- What isn't served yet ----

    fn unsupported(&mut self, name) {
        warn_once(name + " isn't supported yet");
        none
    }

    fn luaError(&mut self, msg) {
        trace("Psych Lua error: " + msg);
    }

    fn luaOs(&mut self, what) {
        warn_once("os." + what + " isn't supported yet");
        0
    }
}

// A Psych note, as HScript sees it (`note.noteType`, `note.noAnimation = true`):
// a chart note not yet spawned (`ci`), or one on screen (`e`, a `liveNotes` entry).
class PsychHxNote {
    let mut psy = none;
    let mut ci = none;
    let mut e = none;
    let mut strumTime { get, set } = none;
    let mut noteData { get, set } = none;
    let mut mustPress { get, set } = none;
    let mut noteType { get, set } = none;
    let mut isSustainNote { get, set } = none;
    let mut sustainLength { get, set } = none;
    let mut noAnimation { get, set } = none;
    let mut noMissAnimation { get, set } = none;
    let mut ignoreNote { get, set } = none;
    let mut hitCausesMiss { get, set } = none;
    let mut missHealth { get, set } = none;
    let mut lowPriority { get, set } = none;
    let mut visible { get, set } = none;
    let mut alpha { get, set } = none;
    let mut multAlpha { get, set } = none;
    let mut texture { get, set } = none;
    let mut x { get, set } = none;
    let mut y { get, set } = none;
    let mut angle { get, set } = none;
    let mut wasGoodHit { get, set } = none;
    let mut tooLate { get, set } = none;
    let mut offsetX { get, set } = none;
    let mut offsetY { get, set } = none;
    let mut gfNote { get, set } = none;
    let mut animSuffix { get, set } = none;
    let mut hitHealth { get, set } = none;
    let mut blockHit { get, set } = none;
    let mut ratingDisabled { get, set } = none;
    let mut hitsoundDisabled { get, set } = none;
    let mut noteSplashDisabled { get, set } = none;
    let mut copyX { get, set } = none;
    let mut copyY { get, set } = none;
    let mut copyAlpha { get, set } = none;
    let mut copyAngle { get, set } = none;
    let mut canBeHit { get, set } = none;
    let mut prevNote { get, set } = none;
    let mut parent { get, set } = none;
    let mut tail { get, set } = none;
    let mut scale { get, set } = none;
    let mut rgbShader { get, set } = none;
    let mut distance { get, set } = none;
    let mut hitByOpponent { get, set } = none;
    let mut spawned { get, set } = none;
    let mut isHoldEnd { get, set } = none;
    fn get_strumTime(&mut self) { self.psy.hxNoteGet(self, "strumTime") }
    fn set_strumTime(&mut self, v) { self.psy.hxNoteSet(self, "strumTime", v); v }
    fn get_noteData(&mut self) { self.psy.hxNoteGet(self, "noteData") }
    fn set_noteData(&mut self, v) { self.psy.hxNoteSet(self, "noteData", v); v }
    fn get_mustPress(&mut self) { self.psy.hxNoteGet(self, "mustPress") }
    fn set_mustPress(&mut self, v) { self.psy.hxNoteSet(self, "mustPress", v); v }
    fn get_noteType(&mut self) { self.psy.hxNoteGet(self, "noteType") }
    fn set_noteType(&mut self, v) { self.psy.hxNoteSet(self, "noteType", v); v }
    fn get_isSustainNote(&mut self) { self.psy.hxNoteGet(self, "isSustainNote") }
    fn set_isSustainNote(&mut self, v) { self.psy.hxNoteSet(self, "isSustainNote", v); v }
    fn get_sustainLength(&mut self) { self.psy.hxNoteGet(self, "sustainLength") }
    fn set_sustainLength(&mut self, v) { self.psy.hxNoteSet(self, "sustainLength", v); v }
    fn get_noAnimation(&mut self) { self.psy.hxNoteGet(self, "noAnimation") }
    fn set_noAnimation(&mut self, v) { self.psy.hxNoteSet(self, "noAnimation", v); v }
    fn get_noMissAnimation(&mut self) { self.psy.hxNoteGet(self, "noMissAnimation") }
    fn set_noMissAnimation(&mut self, v) { self.psy.hxNoteSet(self, "noMissAnimation", v); v }
    fn get_ignoreNote(&mut self) { self.psy.hxNoteGet(self, "ignoreNote") }
    fn set_ignoreNote(&mut self, v) { self.psy.hxNoteSet(self, "ignoreNote", v); v }
    fn get_hitCausesMiss(&mut self) { self.psy.hxNoteGet(self, "hitCausesMiss") }
    fn set_hitCausesMiss(&mut self, v) { self.psy.hxNoteSet(self, "hitCausesMiss", v); v }
    fn get_missHealth(&mut self) { self.psy.hxNoteGet(self, "missHealth") }
    fn set_missHealth(&mut self, v) { self.psy.hxNoteSet(self, "missHealth", v); v }
    fn get_lowPriority(&mut self) { self.psy.hxNoteGet(self, "lowPriority") }
    fn set_lowPriority(&mut self, v) { self.psy.hxNoteSet(self, "lowPriority", v); v }
    fn get_visible(&mut self) { self.psy.hxNoteGet(self, "visible") }
    fn set_visible(&mut self, v) { self.psy.hxNoteSet(self, "visible", v); v }
    fn get_alpha(&mut self) { self.psy.hxNoteGet(self, "alpha") }
    fn set_alpha(&mut self, v) { self.psy.hxNoteSet(self, "alpha", v); v }
    fn get_multAlpha(&mut self) { self.psy.hxNoteGet(self, "multAlpha") }
    fn set_multAlpha(&mut self, v) { self.psy.hxNoteSet(self, "multAlpha", v); v }
    fn get_texture(&mut self) { self.psy.hxNoteGet(self, "texture") }
    fn set_texture(&mut self, v) { self.psy.hxNoteSet(self, "texture", v); v }
    fn get_x(&mut self) { self.psy.hxNoteGet(self, "x") }
    fn set_x(&mut self, v) { self.psy.hxNoteSet(self, "x", v); v }
    fn get_y(&mut self) { self.psy.hxNoteGet(self, "y") }
    fn set_y(&mut self, v) { self.psy.hxNoteSet(self, "y", v); v }
    fn get_angle(&mut self) { self.psy.hxNoteGet(self, "angle") }
    fn set_angle(&mut self, v) { self.psy.hxNoteSet(self, "angle", v); v }
    fn get_wasGoodHit(&mut self) { self.psy.hxNoteGet(self, "wasGoodHit") }
    fn set_wasGoodHit(&mut self, v) { self.psy.hxNoteSet(self, "wasGoodHit", v); v }
    fn get_tooLate(&mut self) { self.psy.hxNoteGet(self, "tooLate") }
    fn set_tooLate(&mut self, v) { self.psy.hxNoteSet(self, "tooLate", v); v }
    fn get_offsetX(&mut self) { self.psy.hxNoteGet(self, "offsetX") }
    fn set_offsetX(&mut self, v) { self.psy.hxNoteSet(self, "offsetX", v); v }
    fn get_offsetY(&mut self) { self.psy.hxNoteGet(self, "offsetY") }
    fn set_offsetY(&mut self, v) { self.psy.hxNoteSet(self, "offsetY", v); v }
    fn get_gfNote(&mut self) { self.psy.hxNoteGet(self, "gfNote") }
    fn set_gfNote(&mut self, v) { self.psy.hxNoteSet(self, "gfNote", v); v }
    fn get_animSuffix(&mut self) { self.psy.hxNoteGet(self, "animSuffix") }
    fn set_animSuffix(&mut self, v) { self.psy.hxNoteSet(self, "animSuffix", v); v }
    fn get_hitHealth(&mut self) { self.psy.hxNoteGet(self, "hitHealth") }
    fn set_hitHealth(&mut self, v) { self.psy.hxNoteSet(self, "hitHealth", v); v }
    fn get_blockHit(&mut self) { self.psy.hxNoteGet(self, "blockHit") }
    fn set_blockHit(&mut self, v) { self.psy.hxNoteSet(self, "blockHit", v); v }
    fn get_ratingDisabled(&mut self) { self.psy.hxNoteGet(self, "ratingDisabled") }
    fn set_ratingDisabled(&mut self, v) { self.psy.hxNoteSet(self, "ratingDisabled", v); v }
    fn get_hitsoundDisabled(&mut self) { self.psy.hxNoteGet(self, "hitsoundDisabled") }
    fn set_hitsoundDisabled(&mut self, v) { self.psy.hxNoteSet(self, "hitsoundDisabled", v); v }
    fn get_noteSplashDisabled(&mut self) { self.psy.hxNoteGet(self, "noteSplashDisabled") }
    fn set_noteSplashDisabled(&mut self, v) { self.psy.hxNoteSet(self, "noteSplashDisabled", v); v }
    fn get_copyX(&mut self) { self.psy.hxNoteGet(self, "copyX") }
    fn set_copyX(&mut self, v) { self.psy.hxNoteSet(self, "copyX", v); v }
    fn get_copyY(&mut self) { self.psy.hxNoteGet(self, "copyY") }
    fn set_copyY(&mut self, v) { self.psy.hxNoteSet(self, "copyY", v); v }
    fn get_copyAlpha(&mut self) { self.psy.hxNoteGet(self, "copyAlpha") }
    fn set_copyAlpha(&mut self, v) { self.psy.hxNoteSet(self, "copyAlpha", v); v }
    fn get_copyAngle(&mut self) { self.psy.hxNoteGet(self, "copyAngle") }
    fn set_copyAngle(&mut self, v) { self.psy.hxNoteSet(self, "copyAngle", v); v }
    fn get_canBeHit(&mut self) { self.psy.hxNoteGet(self, "canBeHit") }
    fn set_canBeHit(&mut self, v) { self.psy.hxNoteSet(self, "canBeHit", v); v }
    fn get_prevNote(&mut self) { self.psy.hxNoteGet(self, "prevNote") }
    fn set_prevNote(&mut self, v) { self.psy.hxNoteSet(self, "prevNote", v); v }
    fn get_parent(&mut self) { self.psy.hxNoteGet(self, "parent") }
    fn set_parent(&mut self, v) { self.psy.hxNoteSet(self, "parent", v); v }
    fn get_tail(&mut self) { self.psy.hxNoteGet(self, "tail") }
    fn set_tail(&mut self, v) { self.psy.hxNoteSet(self, "tail", v); v }
    fn get_scale(&mut self) { self.psy.hxNoteGet(self, "scale") }
    fn set_scale(&mut self, v) { self.psy.hxNoteSet(self, "scale", v); v }
    fn get_rgbShader(&mut self) { self.psy.hxNoteGet(self, "rgbShader") }
    fn set_rgbShader(&mut self, v) { self.psy.hxNoteSet(self, "rgbShader", v); v }
    fn get_distance(&mut self) { self.psy.hxNoteGet(self, "distance") }
    fn set_distance(&mut self, v) { self.psy.hxNoteSet(self, "distance", v); v }
    fn get_hitByOpponent(&mut self) { self.psy.hxNoteGet(self, "hitByOpponent") }
    fn set_hitByOpponent(&mut self, v) { self.psy.hxNoteSet(self, "hitByOpponent", v); v }
    fn get_spawned(&mut self) { self.psy.hxNoteGet(self, "spawned") }
    fn set_spawned(&mut self, v) { self.psy.hxNoteSet(self, "spawned", v); v }
    fn get_isHoldEnd(&mut self) { self.psy.hxNoteGet(self, "isHoldEnd") }
    fn set_isHoldEnd(&mut self, v) { self.psy.hxNoteSet(self, "isHoldEnd", v); v }
    fn new(&mut self, psy, ci, e) {
        self.psy = psy;
        self.ci = ci;
        self.e = e;
    }
}

// Psych's `game` (its PlayState) in HScript: its fields, the engine's way.
class PsychHxGame {
    let mut psy = none;
    let mut cam = none;
    let mut chars = [none, none, none];
    let mut groups = [none, none, none];
    let mut vars = none;
    let mut dad { get } = none;
    let mut boyfriend { get } = none;
    let mut gf { get } = none;
    let mut dadGroup { get } = none;
    let mut boyfriendGroup { get } = none;
    let mut gfGroup { get } = none;
    let mut variables { get } = none;
    let mut modchartSprites { get } = none;
    let mut modchartTexts { get } = none;
    let mut unspawnNotes { get } = none;
    let mut notes { get } = none;
    let mut playbackRate { get } = 1;
    let mut members { get } = none;
    // `PlayState.instance` / `PlayState.SONG` (HScript's `PlayState` is `game` here).
    let mut instance { get } = none;
    let mut SONG { get } = none;
    let mut clientPrefs { get } = none;
    let mut camGame { get } = none;
    let mut camHUD { get } = none;
    let mut camOther { get } = none;
    let mut camFollow { get } = none;
    let mut camFollowPos { get } = none;
    let mut healthBar { get } = none;
    let mut healthBarBG { get } = none;
    let mut iconP1 { get } = none;
    let mut iconP2 { get } = none;
    let mut scoreTxt { get } = none;
    let mut timeBar { get } = none;
    let mut timeBarBG { get } = none;
    let mut timeTxt { get } = none;
    let mut botplayTxt { get } = none;
    let mut strumLineNotes { get } = none;
    let mut playerStrums { get } = none;
    let mut opponentStrums { get } = none;
    let mut uiGroup { get } = none;
    let mut noteGroup { get } = none;
    let mut comboGroup { get } = none;
    let mut grpNoteSplashes { get } = none;
    let mut vocals { get } = none;
    let mut inst { get } = none;
    let mut opponentVocals { get } = none;
    fn get_camGame(&mut self) {
        if self.cam == none {
            self.cam = PsychHxCam::new(self.psy.getProperty("camGame", false));
        }
        self.cam
    }
    fn get_camHUD(&mut self) { self.psy.getProperty("camHUD", false) }
    fn get_camOther(&mut self) { self.psy.getProperty("camOther", false) }
    fn get_camFollow(&mut self) { self.psy.getProperty("camFollow", false) }
    fn get_camFollowPos(&mut self) { self.psy.getProperty("camFollowPos", false) }
    fn get_healthBar(&mut self) { self.psy.getProperty("healthBar", false) }
    fn get_healthBarBG(&mut self) { self.psy.getProperty("healthBarBG", false) }
    fn get_iconP1(&mut self) { self.psy.getProperty("iconP1", false) }
    fn get_iconP2(&mut self) { self.psy.getProperty("iconP2", false) }
    fn get_scoreTxt(&mut self) { self.psy.getProperty("scoreTxt", false) }
    fn get_timeBar(&mut self) { self.psy.getProperty("timeBar", false) }
    fn get_timeBarBG(&mut self) { self.psy.getProperty("timeBarBG", false) }
    fn get_timeTxt(&mut self) { self.psy.getProperty("timeTxt", false) }
    fn get_botplayTxt(&mut self) { self.psy.getProperty("botplayTxt", false) }
    fn get_strumLineNotes(&mut self) { self.psy.getProperty("strumLineNotes", false) }
    fn get_playerStrums(&mut self) { self.psy.getProperty("playerStrums", false) }
    fn get_opponentStrums(&mut self) { self.psy.getProperty("opponentStrums", false) }
    fn get_uiGroup(&mut self) { self.psy.getProperty("uiGroup", false) }
    fn get_noteGroup(&mut self) { self.psy.getProperty("noteGroup", false) }
    fn get_comboGroup(&mut self) { self.psy.getProperty("comboGroup", false) }
    fn get_grpNoteSplashes(&mut self) { self.psy.getProperty("grpNoteSplashes", false) }
    fn get_vocals(&mut self) { self.psy.getProperty("vocals", false) }
    fn get_inst(&mut self) { self.psy.getProperty("inst", false) }
    fn get_opponentVocals(&mut self) { self.psy.getProperty("opponentVocals", false) }
    let mut health { get, set } = none;
    let mut defaultCamZoom { get, set } = none;
    let mut camZooming { get, set } = none;
    let mut camZoomingMult { get, set } = none;
    let mut camZoomingDecay { get, set } = none;
    let mut songScore { get, set } = none;
    let mut songMisses { get, set } = none;
    let mut songHits { get, set } = none;
    let mut combo { get, set } = none;
    let mut cameraSpeed { get, set } = none;
    let mut isCameraOnForcedPos { get, set } = none;
    let mut inCutscene { get, set } = none;
    let mut songLength { get, set } = none;
    let mut startingSong { get, set } = none;
    let mut endingSong { get, set } = none;
    let mut generatedMusic { get, set } = none;
    let mut ratingName { get, set } = none;
    let mut ratingPercent { get, set } = none;
    let mut ratingFC { get, set } = none;
    let mut totalPlayed { get, set } = none;
    let mut totalNotesHit { get, set } = none;
    let mut cpuControlled { get, set } = none;
    let mut practiceMode { get, set } = none;
    let mut boyfriendCameraOffset { get, set } = none;
    let mut opponentCameraOffset { get, set } = none;
    let mut girlfriendCameraOffset { get, set } = none;
    let mut healthGain { get, set } = none;
    let mut healthLoss { get, set } = none;
    let mut instakillOnMiss { get, set } = none;
    let mut showCombo { get, set } = none;
    let mut showComboNum { get, set } = none;
    let mut showRating { get, set } = none;
    let mut paused { get, set } = none;
    let mut canPause { get, set } = none;
    let mut stageUI { get, set } = none;
    let mut isPixelStage { get, set } = none;
    let mut introSoundsSuffix { get, set } = none;
    let mut songSpeed { get, set } = none;
    let mut noteKillOffset { get, set } = none;
    let mut spawnTime { get, set } = none;
    let mut curStage { get, set } = none;
    let mut skipCountdown { get, set } = none;
    let mut seenCutscene { get, set } = none;
    let mut isStoryMode { get, set } = none;
    let mut storyDifficulty { get, set } = none;
    let mut deathCounter { get, set } = none;
    fn get_health(&mut self) { self.psy.getProperty("health", false) }
    fn set_health(&mut self, v) { self.psy.setProperty("health", v, false); v }
    fn get_defaultCamZoom(&mut self) { self.psy.getProperty("defaultCamZoom", false) }
    fn set_defaultCamZoom(&mut self, v) { self.psy.setProperty("defaultCamZoom", v, false); v }
    fn get_camZooming(&mut self) { self.psy.getProperty("camZooming", false) }
    fn set_camZooming(&mut self, v) { self.psy.setProperty("camZooming", v, false); v }
    fn get_camZoomingMult(&mut self) { self.psy.getProperty("camZoomingMult", false) }
    fn set_camZoomingMult(&mut self, v) { self.psy.setProperty("camZoomingMult", v, false); v }
    fn get_camZoomingDecay(&mut self) { self.psy.getProperty("camZoomingDecay", false) }
    fn set_camZoomingDecay(&mut self, v) { self.psy.setProperty("camZoomingDecay", v, false); v }
    fn get_songScore(&mut self) { self.psy.getProperty("songScore", false) }
    fn set_songScore(&mut self, v) { self.psy.setProperty("songScore", v, false); v }
    fn get_songMisses(&mut self) { self.psy.getProperty("songMisses", false) }
    fn set_songMisses(&mut self, v) { self.psy.setProperty("songMisses", v, false); v }
    fn get_songHits(&mut self) { self.psy.getProperty("songHits", false) }
    fn set_songHits(&mut self, v) { self.psy.setProperty("songHits", v, false); v }
    fn get_combo(&mut self) { self.psy.getProperty("combo", false) }
    fn set_combo(&mut self, v) { self.psy.setProperty("combo", v, false); v }
    fn get_cameraSpeed(&mut self) { self.psy.getProperty("cameraSpeed", false) }
    fn set_cameraSpeed(&mut self, v) { self.psy.setProperty("cameraSpeed", v, false); v }
    fn get_isCameraOnForcedPos(&mut self) { self.psy.getProperty("isCameraOnForcedPos", false) }
    fn set_isCameraOnForcedPos(&mut self, v) { self.psy.setProperty("isCameraOnForcedPos", v, false); v }
    fn get_inCutscene(&mut self) { self.psy.getProperty("inCutscene", false) }
    fn set_inCutscene(&mut self, v) { self.psy.setProperty("inCutscene", v, false); v }
    fn get_songLength(&mut self) { self.psy.getProperty("songLength", false) }
    fn set_songLength(&mut self, v) { self.psy.setProperty("songLength", v, false); v }
    fn get_startingSong(&mut self) { self.psy.getProperty("startingSong", false) }
    fn set_startingSong(&mut self, v) { self.psy.setProperty("startingSong", v, false); v }
    fn get_endingSong(&mut self) { self.psy.getProperty("endingSong", false) }
    fn set_endingSong(&mut self, v) { self.psy.setProperty("endingSong", v, false); v }
    fn get_generatedMusic(&mut self) { self.psy.getProperty("generatedMusic", false) }
    fn set_generatedMusic(&mut self, v) { self.psy.setProperty("generatedMusic", v, false); v }
    fn get_ratingName(&mut self) { self.psy.getProperty("ratingName", false) }
    fn set_ratingName(&mut self, v) { self.psy.setProperty("ratingName", v, false); v }
    fn get_ratingPercent(&mut self) { self.psy.getProperty("ratingPercent", false) }
    fn set_ratingPercent(&mut self, v) { self.psy.setProperty("ratingPercent", v, false); v }
    fn get_ratingFC(&mut self) { self.psy.getProperty("ratingFC", false) }
    fn set_ratingFC(&mut self, v) { self.psy.setProperty("ratingFC", v, false); v }
    fn get_totalPlayed(&mut self) { self.psy.getProperty("totalPlayed", false) }
    fn set_totalPlayed(&mut self, v) { self.psy.setProperty("totalPlayed", v, false); v }
    fn get_totalNotesHit(&mut self) { self.psy.getProperty("totalNotesHit", false) }
    fn set_totalNotesHit(&mut self, v) { self.psy.setProperty("totalNotesHit", v, false); v }
    fn get_cpuControlled(&mut self) { self.psy.getProperty("cpuControlled", false) }
    fn set_cpuControlled(&mut self, v) { self.psy.setProperty("cpuControlled", v, false); v }
    fn get_practiceMode(&mut self) { self.psy.getProperty("practiceMode", false) }
    fn set_practiceMode(&mut self, v) { self.psy.setProperty("practiceMode", v, false); v }
    fn get_boyfriendCameraOffset(&mut self) { self.psy.getProperty("boyfriendCameraOffset", false) }
    fn set_boyfriendCameraOffset(&mut self, v) { self.psy.setProperty("boyfriendCameraOffset", v, false); v }
    fn get_opponentCameraOffset(&mut self) { self.psy.getProperty("opponentCameraOffset", false) }
    fn set_opponentCameraOffset(&mut self, v) { self.psy.setProperty("opponentCameraOffset", v, false); v }
    fn get_girlfriendCameraOffset(&mut self) { self.psy.getProperty("girlfriendCameraOffset", false) }
    fn set_girlfriendCameraOffset(&mut self, v) { self.psy.setProperty("girlfriendCameraOffset", v, false); v }
    fn get_healthGain(&mut self) { self.psy.getProperty("healthGain", false) }
    fn set_healthGain(&mut self, v) { self.psy.setProperty("healthGain", v, false); v }
    fn get_healthLoss(&mut self) { self.psy.getProperty("healthLoss", false) }
    fn set_healthLoss(&mut self, v) { self.psy.setProperty("healthLoss", v, false); v }
    fn get_instakillOnMiss(&mut self) { self.psy.getProperty("instakillOnMiss", false) }
    fn set_instakillOnMiss(&mut self, v) { self.psy.setProperty("instakillOnMiss", v, false); v }
    fn get_showCombo(&mut self) { self.psy.getProperty("showCombo", false) }
    fn set_showCombo(&mut self, v) { self.psy.setProperty("showCombo", v, false); v }
    fn get_showComboNum(&mut self) { self.psy.getProperty("showComboNum", false) }
    fn set_showComboNum(&mut self, v) { self.psy.setProperty("showComboNum", v, false); v }
    fn get_showRating(&mut self) { self.psy.getProperty("showRating", false) }
    fn set_showRating(&mut self, v) { self.psy.setProperty("showRating", v, false); v }
    fn get_paused(&mut self) { self.psy.getProperty("paused", false) }
    fn set_paused(&mut self, v) { self.psy.setProperty("paused", v, false); v }
    fn get_canPause(&mut self) { self.psy.getProperty("canPause", false) }
    fn set_canPause(&mut self, v) { self.psy.setProperty("canPause", v, false); v }
    fn get_stageUI(&mut self) { self.psy.getProperty("stageUI", false) }
    fn set_stageUI(&mut self, v) { self.psy.setProperty("stageUI", v, false); v }
    fn get_isPixelStage(&mut self) { self.psy.getProperty("isPixelStage", false) }
    fn set_isPixelStage(&mut self, v) { self.psy.setProperty("isPixelStage", v, false); v }
    fn get_introSoundsSuffix(&mut self) { self.psy.getProperty("introSoundsSuffix", false) }
    fn set_introSoundsSuffix(&mut self, v) { self.psy.setProperty("introSoundsSuffix", v, false); v }
    fn get_songSpeed(&mut self) { self.psy.getProperty("songSpeed", false) }
    fn set_songSpeed(&mut self, v) { self.psy.setProperty("songSpeed", v, false); v }
    fn get_noteKillOffset(&mut self) { self.psy.getProperty("noteKillOffset", false) }
    fn set_noteKillOffset(&mut self, v) { self.psy.setProperty("noteKillOffset", v, false); v }
    fn get_spawnTime(&mut self) { self.psy.getProperty("spawnTime", false) }
    fn set_spawnTime(&mut self, v) { self.psy.setProperty("spawnTime", v, false); v }
    fn get_curStage(&mut self) { self.psy.getProperty("curStage", false) }
    fn set_curStage(&mut self, v) { self.psy.setProperty("curStage", v, false); v }
    fn get_skipCountdown(&mut self) { self.psy.getProperty("skipCountdown", false) }
    fn set_skipCountdown(&mut self, v) { self.psy.setProperty("skipCountdown", v, false); v }
    fn get_seenCutscene(&mut self) { self.psy.getProperty("seenCutscene", false) }
    fn set_seenCutscene(&mut self, v) { self.psy.setProperty("seenCutscene", v, false); v }
    fn get_isStoryMode(&mut self) { self.psy.getProperty("isStoryMode", false) }
    fn set_isStoryMode(&mut self, v) { self.psy.setProperty("isStoryMode", v, false); v }
    fn get_storyDifficulty(&mut self) { self.psy.getProperty("storyDifficulty", false) }
    fn set_storyDifficulty(&mut self, v) { self.psy.setProperty("storyDifficulty", v, false); v }
    fn get_deathCounter(&mut self) { self.psy.getProperty("deathCounter", false) }
    fn set_deathCounter(&mut self, v) { self.psy.setProperty("deathCounter", v, false); v }

    fn new(&mut self, psy) {
        self.psy = psy;
        self.vars = PsychHxVars::new();
    }

    fn hxChar(&mut self, slot) {
        let mut c = self.psy.luaChar(slot);
        if c == none {
            return none;
        }
        if self.chars[slot] == none || self.chars[slot].raw != c {
            self.chars[slot] = PsychHxChar::new(c, slot, false);
        }
        self.chars[slot]
    }
    fn hxGroup(&mut self, slot) {
        let mut c = self.psy.luaChar(slot);
        if c == none {
            return none;
        }
        if self.groups[slot] == none || self.groups[slot].raw != c {
            self.groups[slot] = PsychHxGroup::new(c, slot);
        }
        self.groups[slot]
    }
    fn get_dad(&mut self) { self.hxChar(1) }
    fn get_boyfriend(&mut self) { self.hxChar(0) }
    fn get_gf(&mut self) { self.hxChar(2) }
    fn get_dadGroup(&mut self) { self.hxGroup(1) }
    fn get_boyfriendGroup(&mut self) { self.hxGroup(0) }
    fn get_gfGroup(&mut self) { self.hxGroup(2) }
    fn get_variables(&mut self) { self.vars }
    fn get_modchartSprites(&mut self) { self.vars }
    fn get_modchartTexts(&mut self) { self.vars }
    fn get_unspawnNotes(&mut self) { self.psy.hxUnspawnNotes() }
    fn get_notes(&mut self) { self.psy.hxLiveNotes() }
    fn get_playbackRate(&mut self) { 1 }
    fn get_members(&mut self) { [] }
    fn get_instance(&mut self) { self }
    fn get_SONG(&mut self) {
        let mut ps = PlayState::instance;
        let mut c = Conductor::instance;
        #{ song: "" + self.psy.psychVar("songName"), bpm: c.bpm, speed: ps.currentChart.scrollSpeed, stage: "" + ps.currentStage.id, needsVoices: true, player1: "" + self.psy.luaChar(0).characterId, player2: "" + self.psy.luaChar(1).characterId, gfVersion: if self.psy.luaChar(2) == none { "" } else { "" + self.psy.luaChar(2).characterId } }
    }
    fn get_clientPrefs(&mut self) { PsychHxPrefs::new() }

    fn getLuaObject(&mut self, tag, text) { self.psy.luaObject("" + tag) }
    fn add(&mut self, o) { self.psy.add(o) }
    fn insert(&mut self, i, o) { self.psy.insert(i, o) }
    fn addBehindGF(&mut self, o) { self.psy.hxAddBehind(o, 2) }
    fn addBehindDad(&mut self, o) { self.psy.hxAddBehind(o, 1) }
    fn addBehindBF(&mut self, o) { self.psy.hxAddBehind(o, 0) }
    fn remove(&mut self, o, splice) { self.psy.remove(o, splice) }
    fn startCharacterPos(&mut self, c, gfCheck) {
        let mut ch = c;
        if ch != none && Reflect::hasField(ch, "posOff") {
            ch.posOff = [0, 0];
        }
    }
    fn addCharacterToList(&mut self, name, kind) {}
    fn spawnNoteSplashOnNote(&mut self, note) {}
    fn createRuntimeShader(&mut self, name) {
        if !self.psy.initLuaShader(name, none) {
            return none;
        }
        FlxRuntimeShader::new(shaderCode.get("" + name))
    }
    fn initLuaShader(&mut self, name, glsl) { self.psy.initLuaShader(name, glsl) }
    fn callOnLuas(&mut self, name, args, a, b, c) { self.psy.hxCallAll(name, args) }
    fn callOnScripts(&mut self, name, args, a, b, c) { self.psy.hxCallAll(name, args) }
    fn callOnHScript(&mut self, name, args, a, b, c) { self.psy.hxCallAll(name, args) }
    fn setOnLuas(&mut self, name, v, a) { objects.insert("" + name, v); }
    fn setOnScripts(&mut self, name, v, a) { objects.insert("" + name, v); }
    fn setOnHScript(&mut self, name, v, a) { objects.insert("" + name, v); }
    fn triggerEvent(&mut self, name, v1, v2, time) { self.psy.triggerEvent(name, v1, v2); }
    fn moveCamera(&mut self, isDad) { self.psy.cameraSetTarget(if isDad { "dad" } else { "boyfriend" }); }
    fn moveCameraSection(&mut self, sec) {}
    fn KillNotes(&mut self) {}
    fn RecalculateRating(&mut self, badHit) {}
    fn reloadHealthBarColors(&mut self) {}
    fn openSubState(&mut self, s) { warn_once("game.openSubState isn't supported yet"); }
    fn endSong(&mut self) { self.psy.endSong(); }
}

// `game.variables` (and Psych 0.6's `modchartSprites`): the Lua scripts' objects too.
class PsychHxVars {
    fn new(&mut self) {}
    fn get(&mut self, k) { objects.get("" + k) }
    fn set(&mut self, k, v) { objects.insert("" + k, v); }
    fn exists(&mut self, k) { objects.contains_key("" + k) }
    fn remove(&mut self, k) { objects.remove("" + k); true }
    fn keys(&mut self) { objects.keys() }
    fn clear(&mut self) {}
}

// A Psych character in HScript: the engine's, with Psych's coordinates.
// (Other fields and methods are the engine character's.)
class PsychHxChar: PsychWrap {
    let mut raw = none;
    let mut slot = 0;
    // Psych's `positionArray`, until `startCharacterPos` adds it.
    let mut posOff = [0, 0];
    let mut stunned = false;
    let mut specialAnim = false;
    let mut skipDance = false;
    let mut x { get, set } = none;
    let mut y { get, set } = none;
    let mut curCharacter { get } = none;
    let mut danceEveryNumBeats { get } = none;
    let mut positionArray { get } = none;
    let mut cameraPosition { get } = none;
    let mut healthIcon { get } = none;

    fn new(&mut self, c, slot, fresh) {
        super.new(c);
        self.raw = c;
        self.slot = slot;
    }
    fn hxD(&mut self) {
        let mut ps = scripts[0];
        ps.luaCharDeltaIn(self.raw, self.slot)
    }
    fn get_x(&mut self) { self.raw.x + self.hxD()[0] - self.posOff[0] }
    fn get_y(&mut self) { self.raw.y + self.hxD()[1] - self.posOff[1] }
    fn set_x(&mut self, v) { self.raw.x = v - self.hxD()[0] + self.posOff[0]; v }
    fn set_y(&mut self, v) { self.raw.y = v - self.hxD()[1] + self.posOff[1]; v }
    fn get_curCharacter(&mut self) { "" + self.raw.characterId }
    fn get_danceEveryNumBeats(&mut self) { 1 }
    fn get_positionArray(&mut self) { let mut d = self.hxD(); [d[2], d[3]] }
    fn get_cameraPosition(&mut self) { self.hxD()[4] }
    fn get_healthIcon(&mut self) { "" + self.raw.characterId }
    fn setPosition(&mut self, x, y) {
        self.x = x;
        self.y = y;
    }
    fn playAnim(&mut self, name, force, reversed, frame) {
        self.raw.playAnimation(name, force == true, false);
    }
    fn dance(&mut self, force) { self.raw.dance(force == true); }
    fn getMidpoint(&mut self) {
        let mut d = self.hxD();
        FlxPoint::get(self.x + d[5][0] / 2, self.y + d[5][1] / 2)
    }
}

// `game.camGame`: its zoom is Psych's (see `psyZoom`).
class PsychHxCam: PsychWrap {
    let mut raw = none;
    let mut zoom { get, set } = none;
    fn new(&mut self, c) {
        super.new(c);
        self.raw = c;
    }
    fn get_zoom(&mut self) { scripts[0].getProperty("camGame.zoom", false) }
    fn set_zoom(&mut self, v) { scripts[0].setProperty("camGame.zoom", v, false); v }
}

// `new Character(x, y, name, isPlayer)` in HScript.
class PsychHxCharacter: PsychHxChar {
    fn new(&mut self, x, y, name, isPlayer) {
        super.new(CharacterDataParser::fetchCharacter("" + name), if isPlayer == true { 0 } else { 1 }, true);
        let mut d = self.hxD();
        self.posOff = [d[2], d[3]];
        self.x = if x == none { 0 } else { x };
        self.y = if y == none { 0 } else { y };
    }
}

// `game.dadGroup` and the others: their x / y, Psych's way.
class PsychHxGroup: PsychWrap {
    let mut raw = none;
    let mut slot = 0;
    let mut x { get, set } = none;
    let mut y { get, set } = none;
    fn new(&mut self, c, slot) {
        super.new(c);
        self.raw = c;
        self.slot = slot;
    }
    fn hxName(&mut self) { ["boyfriendGroup", "dadGroup", "gfGroup"][self.slot] }
    fn get_x(&mut self) { scripts[0].getProperty(self.hxName() + ".x", false) }
    fn get_y(&mut self) { scripts[0].getProperty(self.hxName() + ".y", false) }
    fn set_x(&mut self, v) { scripts[0].setProperty(self.hxName() + ".x", v, false); v }
    fn set_y(&mut self, v) { scripts[0].setProperty(self.hxName() + ".y", v, false); v }
    fn setPosition(&mut self, x, y) {
        self.x = x;
        self.y = y;
    }
}

// An Adobe Animate atlas path as Psych gives it ('mods/<mod>/images/lyric',
// 'images/lyric' or 'lyric'): the key in the mod's images.
fn psych_atlas_key(p) {
    let mut s = ("" + p).replace("\\", "/");
    let mut parts = s.split("images/");
    if parts.len() < 2 {
        return s;
    }
    let mut out = "";
    let mut i = 1;
    while i < parts.len() {
        out = if i == 1 { parts[i] } else { out + "images/" + parts[i] };
        i += 1;
    }
    if out.ends_with("/") { out.slice(0, out.len() - 1) } else { out }
}

// `new FlxAnimate(x, y, path)` in HScript: the engine's Animate atlas sprite.
class PsychHxAnimate: PsychWrap {
    let mut raw = none;
    let mut showPivot = false;
    let mut anim { get } = none;
    let mut hxAnim = none;
    fn new(&mut self, x, y, path) {
        let mut spr = if path == none || path == "" {
            FunkinSprite::new(if x == none { 0 } else { x }, if y == none { 0 } else { y })
        } else {
            FunkinSprite::createTextureAtlas(if x == none { 0 } else { x }, if y == none { 0 } else { y }, psych_atlas_key(path))
        };
        super.new(spr);
        self.raw = spr;
    }
    fn get_anim(&mut self) {
        if self.hxAnim == none {
            self.hxAnim = PsychHxAnimateAnim::new(self.raw.anim);
        }
        self.hxAnim
    }
    fn loadAtlas(&mut self, path) {
        self.raw.loadTextureAtlas(psych_atlas_key(path));
        self.hxAnim = none;
    }
    fn playAnim(&mut self, name, force, reversed, frame) {
        self.raw.anim.play(name, force == true, reversed == true, if frame == none { 0 } else { frame });
    }
}

// FlxAnimate's `anim`. Older flxanimate took `addBySymbol(name, symbol, x, y, fps)`;
// newer takes `(name, symbol, fps, looped, x, y)`.
class PsychHxAnimateAnim: PsychWrap {
    let mut raw = none;
    fn new(&mut self, a) {
        super.new(a);
        self.raw = a;
    }
    fn hxFps(&mut self, a, c) {
        if c != none && type_of(a) != "bool" && (a == none || a <= 0) { c } else if a == none { 24 } else { a }
    }
    fn hxLoop(&mut self, a, b, c) {
        if c != none && type_of(a) != "bool" && (a == none || a <= 0) { false } else { b == true }
    }
    fn addBySymbol(&mut self, name, symbol, a, b, c, d) {
        self.raw.addBySymbol(name, symbol, self.hxFps(a, c), self.hxLoop(a, b, c));
    }
    fn addBySymbolIndices(&mut self, name, symbol, indices, a, b, c, d) {
        self.raw.addBySymbolIndices(name, symbol, indices, self.hxFps(a, c), self.hxLoop(a, b, c));
    }
    fn play(&mut self, name, force, reversed, frame) {
        self.raw.play(if name == none { "" } else { name }, force == true, reversed == true, if frame == none { 0 } else { frame });
    }
}

// Psych's `ClientPrefs` in HScript (`ClientPrefs.data.downScroll`, or 0.6's `ClientPrefs.downScroll`).
class PsychHxPrefs {
    let mut data { get } = none;
    let mut downScroll { get } = none;
    let mut middleScroll { get } = none;
    let mut ghostTapping { get } = none;
    let mut flashing { get } = none;
    let mut lowQuality { get } = none;
    let mut shaders { get } = none;
    let mut antialiasing { get } = none;
    let mut framerate { get } = none;
    let mut camZooms { get } = none;
    let mut hideHud { get } = none;
    let mut noteOffset { get } = none;
    let mut scoreZoom { get } = none;
    let mut timeBarType { get } = none;
    let mut noteSplashes { get } = none;
    let mut splashAlpha { get } = none;
    let mut healthBarAlpha { get } = none;
    let mut comboOffset { get } = none;
    let mut opponentStrums { get } = none;
    let mut showFPS { get } = none;
    let mut pauseMusic { get } = none;
    let mut checkForUpdates { get } = none;
    let mut comboStacking { get } = none;
    let mut cacheOnGPU { get } = none;
    let mut vsync { get } = none;
    let mut discordRPC { get } = none;
    let mut guitarHeroSustains { get } = none;
    let mut noReset { get } = none;
    let mut hitsoundVolume { get } = none;
    let mut ratingOffset { get } = none;
    let mut safeFrames { get } = none;
    let mut sickWindow { get } = none;
    let mut goodWindow { get } = none;
    let mut badWindow { get } = none;
    let mut language { get } = none;
    let mut noteSkin { get } = none;
    let mut splashSkin { get } = none;
    let mut gameplaySettings { get } = none;
    let mut arrowRGB { get } = none;
    let mut arrowRGBPixel { get } = none;
    fn new(&mut self) {}
    fn get_data(&mut self) { self }
    fn get_downScroll(&mut self) { scripts[0].psychVar("downScroll") }
    fn get_middleScroll(&mut self) { scripts[0].psychVar("middleScroll") }
    fn get_ghostTapping(&mut self) { scripts[0].psychVar("ghostTapping") }
    fn get_flashing(&mut self) { scripts[0].psychVar("flashing") }
    fn get_lowQuality(&mut self) { scripts[0].psychVar("lowQuality") }
    fn get_shaders(&mut self) { scripts[0].psychVar("shaders") }
    fn get_antialiasing(&mut self) { scripts[0].psychVar("antialiasing") }
    fn get_framerate(&mut self) { scripts[0].psychVar("framerate") }
    fn get_camZooms(&mut self) { scripts[0].psychVar("camZooms") }
    fn get_hideHud(&mut self) { scripts[0].psychVar("hideHud") }
    fn get_noteOffset(&mut self) { scripts[0].psychVar("noteOffset") }
    fn get_scoreZoom(&mut self) { scripts[0].psychVar("scoreZoom") }
    fn get_timeBarType(&mut self) { scripts[0].psychVar("timeBarType") }
    fn get_noteSplashes(&mut self) { scripts[0].psychVar("noteSplashes") }
    fn get_splashAlpha(&mut self) { scripts[0].psychVar("splashAlpha") }
    fn get_healthBarAlpha(&mut self) { scripts[0].psychVar("healthBarAlpha") }
    fn get_comboOffset(&mut self) { scripts[0].psychVar("comboOffset") }
    fn get_opponentStrums(&mut self) { scripts[0].psychVar("opponentStrums") }
    fn get_showFPS(&mut self) { scripts[0].psychVar("showFPS") }
    fn get_pauseMusic(&mut self) { scripts[0].psychVar("pauseMusic") }
    fn get_checkForUpdates(&mut self) { scripts[0].psychVar("checkForUpdates") }
    fn get_comboStacking(&mut self) { scripts[0].psychVar("comboStacking") }
    fn get_cacheOnGPU(&mut self) { scripts[0].psychVar("cacheOnGPU") }
    fn get_vsync(&mut self) { scripts[0].psychVar("vsync") }
    fn get_discordRPC(&mut self) { scripts[0].psychVar("discordRPC") }
    fn get_guitarHeroSustains(&mut self) { scripts[0].psychVar("guitarHeroSustains") }
    fn get_noReset(&mut self) { scripts[0].psychVar("noReset") }
    fn get_hitsoundVolume(&mut self) { scripts[0].psychVar("hitsoundVolume") }
    fn get_ratingOffset(&mut self) { scripts[0].psychVar("ratingOffset") }
    fn get_safeFrames(&mut self) { scripts[0].psychVar("safeFrames") }
    fn get_sickWindow(&mut self) { scripts[0].psychVar("sickWindow") }
    fn get_goodWindow(&mut self) { scripts[0].psychVar("goodWindow") }
    fn get_badWindow(&mut self) { scripts[0].psychVar("badWindow") }
    fn get_language(&mut self) { scripts[0].psychVar("language") }
    fn get_noteSkin(&mut self) { scripts[0].psychVar("noteSkin") }
    fn get_splashSkin(&mut self) { scripts[0].psychVar("splashSkin") }
    fn get_gameplaySettings(&mut self) { scripts[0].psychVar("gameplaySettings") }
    fn get_arrowRGB(&mut self) { scripts[0].psychVar("arrowRGB") }
    fn get_arrowRGBPixel(&mut self) { scripts[0].psychVar("arrowRGBPixel") }
}

// A translated Psych `.hx` script: Psych's HScript globals over PsychLua.
class PsychHScript: PsychLua {
    let mut hxGame = none;
    // For `runHaxeCode`: the Lua script it runs for, and its `varsToBring`.
    let mut hxLua = none;
    let mut game { get } = none;
    let mut curBeat { get } = 0;
    let mut curStep { get } = 0;
    let mut curSection { get } = 0;
    let mut curDecBeat { get } = 0;
    let mut curDecStep { get } = 0;
    let mut playbackRate { get } = 1;
    let mut buildTarget { get } = "windows";
    let mut customSubstate { get } = none;
    // PlayState's fields by bare name, as Psych's HScript reads them.
    let mut iconP1 { get } = none;
    let mut iconP2 { get } = none;
    let mut healthBar { get } = none;
    let mut healthBarBG { get } = none;
    let mut scoreTxt { get } = none;
    let mut timeBar { get } = none;
    let mut timeBarBG { get } = none;
    let mut timeTxt { get } = none;
    let mut botplayTxt { get } = none;
    let mut strumLineNotes { get } = none;
    let mut playerStrums { get } = none;
    let mut opponentStrums { get } = none;
    let mut camGame { get } = none;
    let mut camHUD { get } = none;
    let mut camOther { get } = none;
    let mut boyfriend { get } = none;
    let mut dad { get } = none;
    let mut gf { get } = none;
    let mut notes { get } = none;
    let mut unspawnNotes { get } = none;
    let mut uiGroup { get } = none;

    fn new(&mut self, id, scope, target) {
        super.new(id, scope, target);
    }
    fn get_iconP1(&mut self) { self.game.iconP1 }
    fn get_iconP2(&mut self) { self.game.iconP2 }
    fn get_healthBar(&mut self) { self.game.healthBar }
    fn get_healthBarBG(&mut self) { self.game.healthBarBG }
    fn get_scoreTxt(&mut self) { self.game.scoreTxt }
    fn get_timeBar(&mut self) { self.game.timeBar }
    fn get_timeBarBG(&mut self) { self.game.timeBarBG }
    fn get_timeTxt(&mut self) { self.game.timeTxt }
    fn get_botplayTxt(&mut self) { self.game.botplayTxt }
    fn get_strumLineNotes(&mut self) { self.game.strumLineNotes }
    fn get_playerStrums(&mut self) { self.game.playerStrums }
    fn get_opponentStrums(&mut self) { self.game.opponentStrums }
    fn get_camGame(&mut self) { self.game.camGame }
    fn get_camHUD(&mut self) { self.game.camHUD }
    fn get_camOther(&mut self) { self.game.camOther }
    fn get_boyfriend(&mut self) { self.game.boyfriend }
    fn get_dad(&mut self) { self.game.dad }
    fn get_gf(&mut self) { self.game.gf }
    fn get_notes(&mut self) { self.game.notes }
    fn get_unspawnNotes(&mut self) { self.game.unspawnNotes }
    fn get_uiGroup(&mut self) { self.game.uiGroup }

    fn hxBring(&mut self, name) { hxBroughtNow.get(name) }

    fn get_game(&mut self) {
        if self.hxGame == none {
            self.hxGame = PsychHxGame::new(self);
        }
        self.hxGame
    }
    fn get_curBeat(&mut self) { self.psychVar("curBeat") }
    fn get_curStep(&mut self) { self.psychVar("curStep") }
    fn get_curSection(&mut self) { self.psychVar("curSection") }
    fn get_curDecBeat(&mut self) { self.psychVar("curDecBeat") }
    fn get_curDecStep(&mut self) { self.psychVar("curDecStep") }
    fn get_playbackRate(&mut self) { 1 }
    fn get_buildTarget(&mut self) { "windows" }
    fn get_customSubstate(&mut self) { none }

    fn setVar(&mut self, name, value) {
        objects.insert("" + name, value);
        value
    }
    fn getVar(&mut self, name) { objects.get("" + name) }
    fn removeVar(&mut self, name) {
        objects.remove("" + name);
        true
    }

    // The engine object behind a Psych one.
    fn hxRaw(&mut self, o) {
        if o != none && Reflect::hasField(o, "raw") && o.raw != none { o.raw } else { o }
    }
    fn hxIsHud(&mut self, o) {
        let mut ps = PlayState::instance;
        o == ps.healthBar || o == ps.healthBarBG || o == ps.iconP1 || o == ps.iconP2 || o == ps.scoreText || standIns.values().contains(o)
    }

    // Psych's `add` / `insert` / `remove` on its PlayState: over the stage.
    fn add(&mut self, o) {
        let mut r = self.hxRaw(o);
        if r == none || self.hxIsHud(r) {
            return o;
        }
        let mut st = PlayState::instance.currentStage;
        let mut hi = 0;
        for slot in [0, 1, 2] {
            let mut c = self.luaChar(slot);
            if c != none {
                hi = max(hi, c.zIndex);
            }
        }
        r.zIndex = hi + 100 + objects.len();
        st.add(r);
        if drawList != none {
            self.luaDrawRemove(r);
            drawList.push(r);
            self.luaRestack();
        }
        st.refresh();
        o
    }
    fn insert(&mut self, position, o) {
        let mut r = self.hxRaw(o);
        if r == none || self.hxIsHud(r) {
            return o;
        }
        let mut st = PlayState::instance.currentStage;
        st.add(r);
        self.luaDraw();
        self.luaDrawRemove(r);
        drawList.insert(min(max(position, 0), drawList.length), r);
        self.luaRestack();
        o
    }
    // Psych's `addBehindGF` and the others: just behind that character.
    fn hxAddBehind(&mut self, o, slot) {
        let mut r = self.hxRaw(o);
        let mut c = self.luaChar(slot);
        if r == none || self.hxIsHud(r) {
            return o;
        }
        let mut st = PlayState::instance.currentStage;
        st.add(r);
        self.luaDraw();
        self.luaDrawRemove(r);
        let mut at = if c == none { none } else { drawList.index_of(c) };
        drawList.insert(if at == none { 0 } else { at }, r);
        self.luaRestack();
        o
    }

    // Lua functions made in HScript: the engine serves its own (`makeVideoSprite`).
    fn createGlobalCallback(&mut self, name, f) {
        luaCustomFns.insert("" + name, f);
    }
    fn createCallback(&mut self, name, f, lua) {
        self.createGlobalCallback(name, f);
    }

    fn remove(&mut self, o, splice) {
        let mut r = self.hxRaw(o);
        if r == none || self.hxIsHud(r) {
            return o;
        }
        PlayState::instance.currentStage.remove(r);
        o
    }

    // ---- Notes as objects ----

    fn hxNote(&mut self, membersIndex) {
        let mut i = if membersIndex == none { 0 } else { membersIndex };
        if i < 0 || i >= liveNotes.length {
            return PsychHxNote::new(self, none, none);
        }
        PsychHxNote::new(self, liveNotes[i][2], liveNotes[i])
    }
    fn hxUnspawnNotes(&mut self) {
        let mut out = [];
        let mut all = self.luaChartNotes();
        let mut c = uStart;
        while c < all.length {
            if !uSpawned.contains_key(c) {
                out.push(PsychHxNote::new(self, c, none));
            }
            c += 1;
        }
        out
    }
    fn hxLiveNotes(&mut self) {
        let mut out = [];
        for e in liveNotes {
            out.push(PsychHxNote::new(self, e[2], e));
        }
        out
    }
    fn hxNoteGet(&mut self, note, field) {
        let mut e = note.e;
        if e != none {
            let mut v = self.luaNoteGet(e, field);
            return if v == none { self.luaNoteDefault(field) } else { v };
        }
        if note.ci == none {
            return self.luaNoteDefault(field);
        }
        let mut all = self.luaChartNotes();
        let mut i = note.ci;
        let mut n = all[i][0];
        let mut props = noteProps.get(i);
        if props != none && props.contains_key(field) { return props.get(field); }
        if field == "noteType" { return if n.kind == none { "" } else { n.kind }; }
        if field == "strumTime" { return n.time; }
        if field == "noteData" { return n.data % 4; }
        if field == "mustPress" { return all[i][1]; }
        if field == "sustainLength" { return n.length; }
        if field == "isSustainNote" { return false; }
        self.luaNoteDefault(field)
    }
    fn hxNoteSet(&mut self, note, field, value) {
        if note.e != none {
            self.luaNoteSet(note.e[0], field, value);
        }
        let mut i = note.ci;
        if i == none {
            return;
        }
        if !noteProps.contains_key(i) {
            noteProps.insert(i, #{});
        }
        noteProps.get(i).insert("" + field, value);
        if note.e == none {
            for e in liveNotes {
                if e[2] == i { self.luaNoteSet(e[0], field, value); }
            }
        }
    }

    // `game.callOnScripts(name, [args])`: every Psych script.
    fn hxCallAll(&mut self, name, args) {
        let mut a = if args == none { [] } else { args };
        let mut r = none;
        for s in scripts {
            let mut v = s.luaCall(name, a.get(0), a.get(1), a.get(2), a.get(3), a.get(4));
            if v != none {
                r = v;
            }
        }
        r
    }
}

// `v`, or `d` when it's nil.
fn luaOr(v, d) {
    if v == none { d } else { v }
}
