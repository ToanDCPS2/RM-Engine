// RM Engine's base for Codename Engine HScript translated to Mixtape (when a
// Codename mod is converted into an RM Engine mod, see codename/hscript.rs).
// Each translated script is a class extending CodenameScript: a Module that is
// on only for its song or stage, turns the engine's events into Codename's
// callbacks (`cne_update`, `cne_beatHit`, `cne_onCameraMove`, ...) and serves
// what Codename's PlayState gives its scripts by bare name (`camFollow`,
// `defaultCamZoom`, `strumLines`, `lerp`, `insert`, ...) on the engine's own
// objects. Codename's own classes (`FunkinSprite`, `FlxText`, `HudCamera`,
// `CustomShader`) are the Cne* stand-ins below, over the engine's.
//
// Nothing here runs for Psych or V-Slice songs: a script only turns on in the
// converted Codename song (or stage) it was written for.

use flixel::FlxCamera;
use flixel::FlxG;
use flixel::tweens::FlxEase;
use flixel::text::FlxText;
use flixel::addons::display::FlxRuntimeShader;
use funkin::Conductor;
use funkin::Paths;
use funkin::Preferences;
use funkin::graphics::FunkinSprite;
use funkin::play::PlayState;
use openfl::filters::ShaderFilter;
use openfl::utils::Assets;
use haxe::Json;
use Reflect;

// `public var` / `static var`: shared by every Codename script, by name.
let mut cnePublics = #{};
let mut cneGlobals = none;
// The scripts on in this song, in the order they were made.
let mut cneScripts = [];
// The song's strum lines: `[slot, type, own]` from `data/codename/<song>.json`.
let mut cneLineData = none;
let mut cneLineObjs = none;
// `curCameraTarget`: the strum line the camera looks at.
let mut cneCamTarget = 0;
// The game camera's zoom (Codename lerps it to `defaultCamZoom`, 0.05 a frame
// at 60 fps, while `camZooming`): once a script sets either, it's ours.
let mut cneZoomTarget = none;
let mut cneZoomNow = none;
// `camZooming`: off until a note is hit, as in Codename.
let mut cneCamZooming = false;
// The frame's length (Codename's `lerp` is frame-rate independent).
let mut cneElapsed = 0.016666666666666666;
// Characters as Codename scripts see them, by slot (`CneChar`).
let mut cneCharObjs = #{};
// Stand-ins for strum lines' characters the song doesn't have.
let mut cneStandIns = #{};
// `camGame` / `camHUD` as Codename scripts see them.
let mut cneCamObjs = #{};
// PlayState's `members`: the stage's objects, back to front (engine objects).
let mut cneDrawList = none;
// Sprites with a `zoomFactor` other than 1.
let mut cneZoomFree = [];
// `FlxG.game.addShader`: shaders over the whole game.
let mut cneGameShaders = [];
let mut cneOther = #{};

// A Codename script event (`CamMoveEvent`, `NoteHitEvent`, ...): `cancel()`.
class CneEvent {
    let mut cancelled = false;
    let mut position = none;
    let mut strumLine = none;
    let mut focusedCharacters = 1;
    let mut note = none;
    let mut direction = 0;
    let mut player = false;
    let mut noteType = none;
    let mut character = none;
    let mut characters = [];
    let mut animSuffix = "";
    let mut animCancelled = false;
    // A hit's health change (the engine's `healthChange`).
    let mut healthGain = 0;
    // `EventGameEvent.event`: the chart event (`name`, `params`, `time`).
    let mut event = none;
    fn new(&mut self) {}
    fn cancel(&mut self) { self.cancelled = true; }
    fn preventDefault(&mut self) { self.cancelled = true; }
    fn preventAnimation(&mut self) { self.animCancelled = true; }
    fn preventAnim(&mut self) { self.animCancelled = true; }
    fn cancelAnim(&mut self) { self.animCancelled = true; }
}

// A chart event as Codename scripts see it (`e.event.name`, `e.event.params`).
class CneChartEvent {
    let mut name = "";
    let mut params = [];
    let mut time = 0;
    fn new(&mut self, name, params, time) {
        self.name = name;
        self.params = if params == none { [] } else { params };
        self.time = time;
    }
}

// `importScript`: scripts that run when imported, by path without extension
// (lower case), and the paths imported so far.
let mut cneImportable = #{};
let mut cneImportWanted = #{};

fn cneImportKey(p) {
    let mut s = ("" + p).replace("\\", "/").to_lower();
    if s.starts_with("./") { s = s.slice(2, s.len()); }
    for e in [".hx", ".hscript", ".hxs", ".hsc"] {
        if s.ends_with(e) { return s.slice(0, s.len() - e.len()); }
    }
    s
}

// The chart event being handed out (one `onEvent` event for every script,
// as in Codename, so one cancelling it cancels it for all): `[time, name, e]`.
let mut cneEvNow = none;
// `eventsTween`: the tweens event scripts keep by name, shared by all scripts.
let mut cneEventsTween = none;

// The `onEvent` event for a converted chart event (`CodenameEvent`).
fn cneEventFor(d) {
    let mut v = d.value;
    if v == none { return none; }
    let mut name = "" + Reflect::field(v, "name");
    if cneEvNow != none && cneEvNow[0] == d.time && cneEvNow[1] == name { return cneEvNow[2]; }
    let mut e = CneEvent::new();
    e.event = CneChartEvent::new(name, Reflect::field(v, "params"), d.time);
    cneEvNow = [d.time, name, e];
    e
}

// A point scripts can read and move (`e.position`).
// A `scale` point with `set` (FlxPoint).
class CneScalePoint {
    let mut x = 1;
    let mut y = 1;
    fn new(&mut self, x, y) { self.x = x; self.y = y; }
    fn set(&mut self, x, y) { self.x = x; self.y = if y == none { x } else { y }; self }
}

class CnePoint {
    let mut x = 0;
    let mut y = 0;
    fn new(&mut self, x, y) {
        self.x = x;
        self.y = y;
    }
    fn set(&mut self, x, y) {
        self.x = x;
        self.y = y;
        self
    }
    fn setPosition(&mut self, x, y) { self.set(x, y) }
    fn add(&mut self, x, y) { self.set(self.x + x, self.y + y) }
    fn subtract(&mut self, x, y) { self.set(self.x - x, self.y - y) }
    fn put(&mut self) {}
}

// The engine object behind a Codename one (a shader stand-in is its own:
// every field of a shader is a uniform, and the engine takes it as it is).
fn cneRaw(o) {
    if o == none || is_a(o, "CneShader") { return o; }
    if Reflect::hasField(o, "raw") && o.raw != none { o.raw } else { o }
}

// `hget`: what each shader stand-in was last given, by uniform.
let mut cneShaderVals = [];

// The engine's character in a V-Slice slot (0 player, 1 opponent, 2 girlfriend).
fn cneEngineChar(slot) {
    if slot == none { return none; }
    let mut ps = PlayState::instance;
    if ps == none { return none; }
    let mut st = ps.currentStage;
    if st == none { return none; }
    if slot == 0 { return st.getBoyfriend(); }
    if slot == 1 { return st.getDad(); }
    st.getGirlfriend()
}

// A character as Codename scripts see it: the same object for `dad` and
// `strumLines.members[0].characters[0]`.
fn cneChar(slot) {
    let mut c = cneEngineChar(slot);
    if c == none { return none; }
    let mut w = cneCharObjs.get(slot);
    if w == none || w.raw != c {
        w = CneChar::new(c, slot);
        cneCharObjs.insert(slot, w);
    }
    w
}

// ---- Characters ----

// Where the converter put each slot's characters, as Psych did (psych/mod.rs's SLOT_SHIFT).
let cneSlotShift = [[219.5, 785.0], [235.0, 785.0], [351.5, 657.0]];

// A Codename character: the engine's, with Codename's `x` / `y` (its stage
// position, its XML `x` / `y` aside, which the engine bakes into offsets).
// Everything else is the engine character's.
class CneChar: CneWrap {
    let mut raw = none;
    let mut slot = 0;
    let mut x { get, set } = none;
    let mut y { get, set } = none;
    let mut curCharacter { get } = none;
    let mut isPlayer { get } = false;
    let mut lastHit = -5000;
    let mut holdTime = 4;
    let mut danceOnBeat = true;

    fn new(&mut self, c, slot) {
        super.new(c);
        self.raw = c;
        self.slot = slot;
    }
    // Codename's x - the engine's x (and y).
    fn cneD(&mut self) {
        let mut k = cneSlotShift[self.slot];
        let mut origin = self.raw.characterOrigin;
        let mut go = self.raw.globalOffsets;
        [origin.x - go[0] - k[0], origin.y - go[1] - k[1]]
    }
    fn get_x(&mut self) { self.raw.x + self.cneD()[0] }
    fn get_y(&mut self) { self.raw.y + self.cneD()[1] }
    fn set_x(&mut self, v) { self.raw.x = v - self.cneD()[0]; v }
    fn set_y(&mut self, v) { self.raw.y = v - self.cneD()[1]; v }
    fn get_curCharacter(&mut self) { "" + self.raw.characterId }
    fn get_isPlayer(&mut self) { self.slot == 0 }
    fn setPosition(&mut self, x, y) {
        self.x = x;
        self.y = y;
    }
    fn playAnim(&mut self, name, force, context, reversed, frame) {
        self.raw.playAnimation(name, force == true, false);
    }
    fn playSingAnim(&mut self, dir, suffix, context, force, reversed, frame) {
        let mut n = ["singLEFT", "singDOWN", "singUP", "singRIGHT"][dir % 4] + (if suffix == none { "" } else { suffix });
        self.raw.playAnimation(n, true, false);
    }
    fn getAnimName(&mut self) { self.raw.getCurrentAnimation() }
    // Where the camera looks at it (Codename's `getCameraPosition`).
    fn getCameraPosition(&mut self) {
        let mut p = self.raw.cameraFocusPoint;
        CnePoint::new(p.x, p.y)
    }
    fn dance(&mut self) { self.raw.dance(true); }
    fn tryDance(&mut self) { self.raw.dance(false); }
}

// ---- Cameras ----

// `camGame` / `camHUD`: the engine's, with Codename's zoom (see `cneZoomNow`).
class CneCamera: CneWrap {
    let mut raw = none;
    let mut idx = 0;
    let mut zoom { get, set } = none;
    let mut hudZoom = 1;
    let mut cneShaders = [];
    fn new(&mut self, c, idx) {
        super.new(c);
        self.raw = c;
        self.idx = idx;
        self.cneShaders = [];
    }
    // `focusOn(point)`: look straight at it.
    fn focusOn(&mut self, p) {
        if self.idx != 0 { return; }
        PlayState::instance.cameraFollowPoint.setPosition(p.x, p.y);
        PlayState::instance.resetCamera(false, true, true);
    }
    // `addShader(shader)` / `removeShader`: the camera's filters.
    fn addShader(&mut self, sh) {
        self.cneShaders.push(sh);
        self.cneApply();
        sh
    }
    fn removeShader(&mut self, sh) {
        let mut keep = [];
        for x in self.cneShaders {
            if x != sh { keep.push(x); }
        }
        self.cneShaders = keep;
        self.cneApply();
        sh
    }
    fn cneApply(&mut self) {
        let mut fs = [];
        for x in self.cneShaders { fs.push(ShaderFilter::new(x)); }
        self.raw.filters = fs;
    }
    fn get_zoom(&mut self) {
        if self.idx != 0 { return self.hudZoom; }
        if cneZoomNow != none { cneZoomNow } else { PlayState::instance.currentCameraZoom }
    }
    fn set_zoom(&mut self, v) {
        if self.idx != 0 {
            self.hudZoom = v;
            // The HUD camera's zoom (it settles back to this after a bop).
            if self.idx == 1 { self.raw.zoom = v; }
            return v;
        }
        cneZoomNow = v;
        if cneZoomTarget == none { cneZoomTarget = PlayState::instance.stageZoom; }
        v
    }
}

fn cneCam(idx) {
    let mut w = cneCamObjs.get(idx);
    if w == none {
        let mut ps = PlayState::instance;
        w = CneCamera::new(if idx == 0 { ps.camGame } else { ps.camHUD }, idx);
        cneCamObjs.insert(idx, w);
    }
    w
}

// `new HudCamera()` / `new FlxCamera()`: one of the engine's script cameras.
// Codename's strums don't scroll (`scrollFactor` 0), so its `scroll` stays put.
class CneHudCamera: CneWrap {
    let mut raw = none;
    let mut scroll = none;
    let mut downscroll = false;
    let mut bgColor = 0;
    let mut noFlip = none;
    fn new(&mut self, x, y, w, h, zoom) {
        let mut c = FlxCamera::new(if x == none { 0 } else { x }, if y == none { 0 } else { y }, if w == none { 0 } else { w }, if h == none { 0 } else { h }, if zoom == none { 0 } else { zoom });
        super.new(c);
        self.raw = c;
        self.scroll = CnePoint::new(0, 0);
    }
}

// `FlxG.cameras`: the engine's list (stand-ins pass their camera).
class CneCameraList {
    fn new(&mut self) {}
    fn add(&mut self, c, defaultDraw) {
        FlxG::cameras.add(cneRaw(c), defaultDraw == true);
        c
    }
    fn remove(&mut self, c, destroy) {
        FlxG::cameras.remove(cneRaw(c), destroy == true);
        c
    }
}

// `FlxG.game`: Codename's `addShader` / `removeShader` are filters over everything.
class CneGame {
    fn new(&mut self) {}
    fn cneApply(&mut self) {
        let mut fs = [];
        for s in cneGameShaders { fs.push(ShaderFilter::new(s)); }
        FlxG::game.setFilters(fs);
    }
    fn addShader(&mut self, s) {
        cneGameShaders.push(s);
        self.cneApply();
    }
    fn removeShader(&mut self, s) {
        let mut keep = [];
        for x in cneGameShaders {
            if x != s { keep.push(x); }
        }
        cneGameShaders = keep;
        self.cneApply();
    }
    fn setFilters(&mut self, f) { FlxG::game.setFilters(f); }
}

// `Conductor`: Codename's names on the engine's Conductor (`crochet`,
// `stepCrochet`, `songPosition` and `bpm` it has already).
class CneConductor: CneWrap {
    let mut curBeat { get } = 0;
    let mut curStep { get } = 0;
    let mut curMeasure { get } = 0;
    let mut curBeatFloat { get } = 0;
    let mut curStepFloat { get } = 0;
    let mut curMeasureFloat { get } = 0;
    let mut stepsPerBeat = 4;
    fn new(&mut self) { super.new(Conductor::instance); }
    fn get_curBeat(&mut self) { Conductor::instance.currentBeat }
    fn get_curStep(&mut self) { Conductor::instance.currentStep }
    fn get_curMeasure(&mut self) { Conductor::instance.currentMeasure }
    fn get_curBeatFloat(&mut self) { Conductor::instance.currentBeatTime }
    fn get_curStepFloat(&mut self) { Conductor::instance.currentStepTime }
    fn get_curMeasureFloat(&mut self) { Conductor::instance.currentMeasureTime }
}

// `Options`: Codename's settings, from the engine's preferences where it has one.
class CneOptions {
    let mut downscroll { get } = false;
    let mut flashingMenu { get } = true;
    let mut camZoomOnBeat { get } = true;
    let mut ghostTapping = true;
    let mut antialiasing = true;
    let mut lowMemoryMode { get } = false;
    let mut gameplayShaders { get } = true;
    let mut colorHealthBar = true;
    let mut naughtyness = true;
    let mut week6PixelPerfect = true;
    let mut splashesEnabled = true;
    let mut hitWindow = 250;
    let mut songOffset = 0;
    let mut framerate = 60;
    let mut streamedMusic = true;
    let mut streamedVocals = false;
    let mut quality = 1;
    let mut fpsCounter = true;
    fn new(&mut self) {}
    fn get_downscroll(&mut self) { Preferences::downscroll }
    fn get_flashingMenu(&mut self) { Preferences::flashingLights }
    fn get_camZoomOnBeat(&mut self) { Preferences::zoomCamera }
    fn get_lowMemoryMode(&mut self) { Preferences::lowQuality }
    fn get_gameplayShaders(&mut self) { Preferences::shaders }
}

// `CoolUtil`: the helpers scripts use most.
class CneCoolUtil {
    fn new(&mut self) {}
    fn fpsLerp(&mut self, a, b, ratio) { a + (b - a) * (1 - (1 - ratio).pow(cneElapsed * 60)) }
    fn getFPSRatio(&mut self, ratio) { 1 - (1 - ratio).pow(cneElapsed * 60) }
    fn getDefault(&mut self, v, d) { if v == none { d } else { v } }
    fn quantize(&mut self, v, q) { (v * q).round() / q }
    fn maxInt(&mut self, a, b) { if a > b { a } else { b } }
    fn minInt(&mut self, a, b) { if a < b { a } else { b } }
    fn addZeros(&mut self, s, n) {
        let mut t = "" + s;
        while t.len() < n { t = "0" + t; }
        t
    }
    fn playMenuSong(&mut self, fadeIn) {}
    // `FlxEase.<main><suffix>` ("linear" takes none).
    fn flxeaseFromString(&mut self, main, suffix) {
        let mut name = "" + main;
        if name != "linear" && suffix != none { name = name + suffix; }
        Reflect::field(FlxEase, name)
    }
    // A text file's lines, trimmed, blank ones left out.
    fn coolTextFile(&mut self, path) {
        let mut out = [];
        if path == none || !Assets::exists(path) { return out; }
        for l in ("" + Assets::getText(path)).split("\n") {
            let mut t = l.trim();
            if t.len() > 0 { out.push(t); }
        }
        out
    }
}

// `PlayState.SONG`: the chart's `meta` and the bits scripts read.
class CneSongMeta {
    let mut name = "";
    let mut displayName = "";
    let mut bpm = 100;
    let mut difficulties = [];
    fn new(&mut self) {}
}
class CneSongLine {
    let mut type = 0;
    let mut visible = true;
    let mut strumScale = 1;
    let mut strumLinePos = 0.25;
    let mut strumPos = [0, 50];
    let mut characters = [];
    let mut position = "";
    fn new(&mut self) {}
}
class CneSong {
    let mut strumLines = [];
    let mut meta = none;
    let mut stage = "";
    let mut scrollSpeed = 1;
    let mut noteTypes = [];
    let mut events = [];
    fn new(&mut self) {
        let mut ps = PlayState::instance;
        let mut m = CneSongMeta::new();
        m.name = "" + ps.currentSong.id;
        m.displayName = "" + ps.currentSong.songName;
        m.bpm = Conductor::instance.bpm;
        self.meta = m;
        self.stage = "" + ps.currentStage.id;
        for l in cneLines().members {
            let mut o = CneSongLine::new();
            o.type = l.lineType;
            o.strumLinePos = if l.lineType == 1 { 0.75 } else { 0.25 };
            let mut p = l.place;
            if p != none {
                let mut v = Reflect::field(p, "strumScale");
                if v != none { o.strumScale = v; }
                v = Reflect::field(p, "strumLinePos");
                if v != none { o.strumLinePos = v; }
                v = Reflect::field(p, "strumPos");
                if v != none { o.strumPos = v; }
            }
            o.position = if l.slot == 0 { "boyfriend" } else if l.slot == 2 { "girlfriend" } else { "dad" };
            self.strumLines.push(o);
        }
    }
}

// `window` (the game's window): its title and the like are left alone.
// Codename's `stage`: its sprites (a name map in Codename; scripts loop over them).
class CneStage {
    let mut stageSprites { get } = none;
    fn new(&mut self) {}
    fn get_stageSprites(&mut self) {
        let mut out = [];
        for m in PlayState::instance.currentStage.members {
            if m != none && !cneIsChar(m) { out.push(m); }
        }
        out
    }
    fn getSprite(&mut self, name) { PlayState::instance.currentStage.getNamedProp(name) }
}

class CneWindow {
    let mut title = "";
    let mut x = 0;
    let mut y = 0;
    let mut width = 1280;
    let mut height = 720;
    let mut borderless = false;
    let mut fullscreen = false;
    fn new(&mut self) {}
}

// `BlendMode.ADD` ...: the names the engine's `blend` takes.
class CneBlendModes {
    let mut ADD = "add";
    let mut MULTIPLY = "multiply";
    let mut SCREEN = "screen";
    let mut NORMAL = "normal";
    let mut DARKEN = "darken";
    let mut LIGHTEN = "lighten";
    let mut DIFFERENCE = "difference";
    let mut SUBTRACT = "subtract";
    let mut OVERLAY = "overlay";
    let mut HARDLIGHT = "hardlight";
    let mut INVERT = "invert";
    let mut ALPHA = "alpha";
    let mut ERASE = "erase";
    let mut LAYER = "layer";
    fn new(&mut self) {}
}

// One of each stand-in, made when first asked for.
fn cneSingle(name) {
    let mut o = cneOther.get(name);
    if o == none {
        o = if name == "members" {
            CneMembers::new()
        } else if name == "game" {
            CneGame::new()
        } else if name == "cameras" {
            CneCameraList::new()
        } else if name == "blend" {
            CneBlendModes::new()
        } else if name == "stage" {
            CneStage::new()
        } else if name == "conductor" {
            CneConductor::new()
        } else if name == "options" {
            CneOptions::new()
        } else if name == "coolutil" {
            CneCoolUtil::new()
        } else if name == "stringutil" {
            CneStringUtil::new()
        } else if name == "axes" {
            CneAxes::new()
        } else if name == "flags" {
            CneFlags::new()
        } else if name == "musicbeatstate" {
            CneMusicBeatState::new()
        } else if name == "pausesub" || name == "gameoversub" {
            CneSubstateClass::new()
        } else if name == "note" {
            CneNoteClass::new()
        } else if name == "combogroup" || name == "splashes" {
            CneGroupStub::new()
        } else if name == "vocals" {
            CneSoundStub::new()
        } else if name == "tweentype" {
            CneTweenType::new()
        } else if name == "accformat" {
            CneFormatStub::new()
        } else {
            CneWindow::new()
        };
        cneOther.insert(name, o);
    }
    o
}

// `FlxStringUtil`: Flixel's text helpers scripts use for HUDs.
class CneStringUtil {
    fn new(&mut self) {}
    fn cnePad(&mut self, n) { if n < 10 { "0" + n } else { "" + n } }
    // `formatTime(seconds, showMS = false)`: `m:ss` (`m:ss.cc`).
    fn formatTime(&mut self, seconds, showMS) {
        let mut s = if seconds == none || seconds < 0 { 0 } else { seconds };
        let mut t = s.floor().to_int();
        let mut out = "" + (t * 1.0 / 60).floor().to_int() + ":" + self.cnePad(t % 60);
        if showMS == true {
            out = out + "." + self.cnePad(((s - s.floor()) * 100).floor().to_int());
        }
        out
    }
    // `formatMoney(amount, showDecimal = true, englishStyle = true)`: `1,234.50`.
    fn formatMoney(&mut self, amount, showDecimal, englishStyle) {
        let mut eng = englishStyle != false;
        let mut neg = amount < 0;
        let mut a = if neg { -amount } else { amount };
        let mut whole = a.floor().to_int();
        let mut digits = "" + whole;
        let mut out = "";
        let mut n = 0;
        let mut i = digits.len();
        while i > 0 {
            out = digits.substr(i - 1, 1) + out;
            i -= 1;
            n += 1;
            if n % 3 == 0 && i > 0 { out = (if eng { "," } else { "." }) + out; }
        }
        if showDecimal != false {
            out = out + (if eng { "." } else { "," }) + self.cnePad(((a - whole) * 100).round().to_int());
        }
        if neg { "-" + out } else { out }
    }
    fn toTitleCase(&mut self, s) { ("" + s).toTitleCase() }
}

// `FlxAxes.X` ...: the bits the engine's backdrops take.
// Codename's `Flags` (the defaults a mod's `data/config` would change).
class CneFlags {
    let mut ICON_OFFSET = 26;
    fn new(&mut self) {}
}

// `MusicBeatState`: songs are reached from a mod's own menu, as if it had
// asked to skip the transition (`skipTransIn`).
class CneMusicBeatState {
    let mut skipTransIn = true;
    let mut skipTransOut = true;
    fn new(&mut self) {}
}

// `ComboRating(percent, rating, color)`.
class CneComboRating {
    let mut percent = 0;
    let mut rating = "";
    let mut color = 0;
    fn new(&mut self, p, r, c) {
        self.percent = p;
        self.rating = r;
        self.color = c;
    }
}

class CneAxes {
    let mut X = 1;
    let mut Y = 16;
    let mut XY = 17;
    let mut NONE = 0;
    fn new(&mut self) {}
}

// `PauseSubState` / `GameOverSubstate`: setting a custom menu `script` is
// allowed, but the engine's own pause and game over menus show.
class CneSubstateClass {
    let mut script = "";
    fn new(&mut self) {}
}

// `Note.swagWidth`: a note's width at Codename's 0.7 scale.
class CneNoteClass {
    let mut swagWidth = 112;
    fn new(&mut self) {}
}

// `comboGroup` / `splashHandler`: hiding or moving them does nothing (the
// engine draws its own ratings and splashes).
class CneGroupStub {
    let mut x = 0;
    let mut y = 0;
    let mut scale = none;
    let mut group = none;
    let mut members = [];
    let mut visible = true;
    let mut alpha = 1;
    let mut cameras = [];
    fn new(&mut self) {
        self.scale = CneScalePoint::new(1, 1);
        self.group = self;
    }
    fn kill(&mut self) { self.visible = false; }
    fn revive(&mut self) { self.visible = true; }
    fn destroy(&mut self) {}
    fn setPosition(&mut self, x, y) { self.x = x; self.y = y; }
}

// `vocals`: the engine plays the voices itself.
class CneSoundStub {
    let mut volume = 1;
    let mut time = 0;
    fn new(&mut self) {}
    fn stop(&mut self) {}
    fn pause(&mut self) {}
    fn play(&mut self) {}
    fn resume(&mut self) {}
}

// `FlxTweenType.LOOPING` ...: the `type` the engine's tweens take.
class CneTweenType {
    let mut PERSIST = 1;
    let mut LOOPING = 2;
    let mut PINGPONG = 4;
    let mut ONESHOT = 8;
    let mut BACKWARD = 16;
    fn new(&mut self) {}
}

// `accFormat`: Codename's accuracy-rating text format (the engine's score
// text has none; changes to it are kept, not shown).
class CneFormat {
    let mut color = 0xFFFFFFFF;
    let mut bold = false;
    fn new(&mut self) {}
}
class CneFormatStub {
    let mut format = none;
    let mut borderColor = 0;
    let mut color = 0xFFFFFFFF;
    fn new(&mut self) { self.format = CneFormat::new(); }
}

// `new ModSubState(name)`: custom menus aren't run (see `openSubState`).
class CneModSubState {
    let mut name = "";
    fn new(&mut self, name) { self.name = name; }
}

// `curRating`: Codename's rating from the song's accuracy.
class CneRating {
    let mut rating = "?";
    let mut percent = 0;
    fn new(&mut self) {}
}

// ---- Sprites, text and shaders ----

// `new FunkinSprite(x, y, graphic)`: the engine's sprite, with Codename's
// `makeSolid` and `zoomFactor` (0: drawn as if the camera didn't zoom).
class CneSprite: CneWrap {
    let mut raw = none;
    let mut zoomFactor { get, set } = 1;
    let mut cneZf = 1;
    // Its own position and scale while `zoomFactor` isn't 1.
    let mut cneBase = none;
    let mut camera { get, set } = none;
    let mut cameras { get, set } = none;
    // What `cameras` was set to (scripts read it back: `a.cameras = b.cameras = [...]`).
    let mut cneCams = none;
    let mut shader { get, set } = none;
    let mut cneShader = none;
    fn new(&mut self, x, y, graphic) {
        let mut s = FunkinSprite::new(if x == none { 0 } else { x }, if y == none { 0 } else { y });
        super.new(s);
        self.raw = s;
        if graphic != none { s.loadGraphic(graphic); }
    }
    fn makeSolid(&mut self, w, h, color) {
        self.raw.makeGraphic(w.to_int(), h.to_int(), if color == none { -1 } else { color });
        self
    }
    fn makeGraphic(&mut self, w, h, color) {
        self.raw.makeGraphic(w.to_int(), h.to_int(), if color == none { -1 } else { color });
        self
    }
    fn loadGraphic(&mut self, g, animated, w, h) {
        self.raw.loadGraphic(g);
        self
    }
    fn loadSprite(&mut self, g) {
        self.raw.loadGraphic(g);
        self
    }
    fn get_zoomFactor(&mut self) { self.cneZf }
    fn set_zoomFactor(&mut self, v) {
        if self.cneZf == 1 && v != 1 {
            cneZoomFree.push(self);
            self.cneBase = [self.raw.x, self.raw.y, self.raw.scale.x, self.raw.scale.y];
        }
        self.cneZf = v;
        v
    }
    fn get_camera(&mut self) { self.raw.camera }
    fn set_camera(&mut self, v) { self.raw.camera = cneRaw(v); v }
    fn get_cameras(&mut self) { if self.cneCams != none { self.cneCams } else { self.raw.cameras } }
    fn set_cameras(&mut self, v) {
        self.cneCams = v;
        let mut out = [];
        for c in v { out.push(cneRaw(c)); }
        self.raw.cameras = out;
        v
    }
    fn get_shader(&mut self) { self.cneShader }
    fn set_shader(&mut self, v) {
        self.cneShader = v;
        self.raw.shader = cneRaw(v);
        v
    }
    // The zoom it's drawn at: `1 + (zoom - 1) * zoomFactor` (Codename's FunkinSprite).
    fn cneUnzoom(&mut self, z) {
        let mut b = self.cneBase;
        let mut r = (1 + (z - 1) * self.cneZf) / z;
        let mut w = self.raw.width;
        let mut h = self.raw.height;
        self.raw.scale.x = b[2] * r;
        self.raw.scale.y = b[3] * r;
        self.raw.x = 640 + (b[0] + w / 2 - 640) * r - w / 2;
        self.raw.y = 360 + (b[1] + h / 2 - 360) * r - h / 2;
    }
}

// `new FlxText(x, y, width, text, size)`, with Codename's `setBorderStyle`.
class CneText: CneWrap {
    let mut raw = none;
    let mut camera { get, set } = none;
    let mut cameras { get, set } = none;
    let mut cneCams = none;
    fn new(&mut self, x, y, w, text, size, embedded) {
        let mut t = FlxText::new(if x == none { 0 } else { x }, if y == none { 0 } else { y }, if w == none { 0 } else { w }, if text == none { "" } else { text }, if size == none { 8 } else { size });
        super.new(t);
        self.raw = t;
    }
    fn setBorderStyle(&mut self, style, color, size, quality) {
        self.raw.borderStyle = style;
        if color != none { self.raw.borderColor = color; }
        if size != none { self.raw.borderSize = size; }
        self
    }
    fn setFormat(&mut self, font, size, color, align, style, borderColor) {
        self.raw.setFormat(font, size, color, align, style, borderColor);
        self
    }
    fn get_camera(&mut self) { self.raw.camera }
    fn set_camera(&mut self, v) { self.raw.camera = cneRaw(v); v }
    fn get_cameras(&mut self) { if self.cneCams != none { self.cneCams } else { self.raw.cameras } }
    fn set_cameras(&mut self, v) {
        self.cneCams = v;
        let mut out = [];
        for c in v { out.push(cneRaw(c)); }
        self.raw.cameras = out;
        v
    }
}

// `new CustomShader(name)`: the engine's runtime shader from the mod's
// `shaders/<name>.frag`, with Codename's `hset` / `hget`.
// It keeps no fields of its own: on a shader every field name is a uniform.
class CneShader: CneWrap {
    fn new(&mut self, name, glsl) {
        // `new FunkinShader(fragmentSource)` gives the code itself.
        let mut n = "" + name;
        let mut code = if n.contains("main") && n.contains("void") {
            n
        } else {
            let mut p = Paths::frag(n);
            if Assets::exists(p) { Assets::getText(p) } else { none }
        };
        super.new(FlxRuntimeShader::new(code));
    }
    fn hset(&mut self, name, v) {
        let mut n = "" + name;
        let mut found = false;
        for e in cneShaderVals {
            if !found && e[1] == n && e[0] == self {
                let mut slot = e;
                slot[2] = v;
                found = true;
            }
        }
        if !found { cneShaderVals.push([self, n, v]); }
        let mut t = type_of(v);
        if t == "bool" {
            self.setBool(n, v);
        } else if t == "list" || t == "Array" {
            self.setFloatArray(n, v);
        } else {
            self.setFloat(n, v);
        }
        v
    }
    fn hget(&mut self, name) {
        let mut n = "" + name;
        for e in cneShaderVals {
            if e[1] == n && e[0] == self { return e[2]; }
        }
        none
    }
}

// ---- Strum lines ----

// A Codename strum line: iterating it gives its strums (the engine's
// receptors); its characters are the engine's, by the slot the converter
// gave the line, or stand-ins for lines whose character isn't in the song.
class CneStrumLine: CneWrap {
    let mut raw = none;
    let mut strum = none;
    let mut ID = 0;
    let mut slot = none;
    let mut lineType = 0;
    let mut own = true;
    let mut cpu = true;
    let mut opponentSide = true;
    // The chart's `strumLinePos` / `strumPos` / `strumScale` (or none).
    let mut place = none;
    let mut characters { get } = none;
    let mut members { get } = none;
    let mut notes { get } = none;
    let mut cameras { get, set } = none;
    let mut camera { get, set } = none;
    fn new(&mut self, i, slot, kind, own) {
        let mut ps = PlayState::instance;
        let mut s = if kind == 1 { ps.playerStrumline } else { ps.opponentStrumline };
        super.new(s.strumlineNotes);
        self.raw = s.strumlineNotes;
        self.strum = s;
        self.ID = i;
        self.slot = slot;
        self.lineType = kind;
        self.own = own != false;
        self.cpu = kind != 1;
        self.opponentSide = kind == 0;
    }
    fn get_characters(&mut self) {
        if !self.own {
            let mut s = cneStandIns.get(self.ID);
            if s == none {
                s = FunkinSprite::new(0, 0);
                cneStandIns.insert(self.ID, s);
            }
            return [s];
        }
        let mut c = cneChar(self.slot);
        if c == none { [] } else { [c] }
    }
    fn get_members(&mut self) { self.raw.members }
    fn get_notes(&mut self) { self.strum.notes }
    fn get_cameras(&mut self) { self.strum.cameras }
    fn set_cameras(&mut self, v) {
        let mut out = [];
        for c in v { out.push(cneRaw(c)); }
        self.strum.cameras = out;
        v
    }
    fn get_camera(&mut self) { self.strum.camera }
    fn set_camera(&mut self, v) { self.strum.camera = cneRaw(v); v }
}

// `strumLines`: `members`, `length`.
class CneStrumLines {
    let mut members = [];
    let mut length = 0;
    fn new(&mut self, members) {
        self.members = members;
        self.length = members.length;
    }
}

// The song's strum lines (the converter's `data/codename/<song>.json`;
// without one, Codename's usual two: opponent then player).
fn cneLines() {
    if cneLineObjs != none { return cneLineObjs; }
    if cneLineData == none {
        cneLineData = [[1, 0, true, none], [0, 1, true, none]];
        let mut path = Paths::json("codename/" + ("" + PlayState::instance.currentSong.id).to_lower());
        if Assets::exists(path) {
            let mut d = Json::parse(Assets::getText(path));
            let mut ls = if d == none { none } else { Reflect::field(d, "strumLines") };
            if ls != none {
                cneLineData = [];
                for l in ls {
                    cneLineData.push([Reflect::field(l, "slot"), Reflect::field(l, "type"), Reflect::field(l, "own"), Reflect::field(l, "place")]);
                }
            }
        }
    }
    let mut out = [];
    let mut i = 0;
    for l in cneLineData {
        let mut line = CneStrumLine::new(i, l[0], l[1], l[2]);
        line.place = l[3];
        out.push(line);
        i += 1;
    }
    cneLineObjs = CneStrumLines::new(out);
    cneLineObjs
}

// The song's strum line `i`, or none.
fn cneLineAt(i) {
    let mut m = cneLines().members;
    if i < m.length { m[i] } else { none }
}

// The chart's strum line positions (`strumLinePos`, `strumPos`), once, before
// any script's `create` (Codename makes the strums first). Only lines placed
// somewhere other than Codename's defaults move; the first opponent and
// player lines are the engine's two.
let mut cnePlaced = false;
// Is this a converted Codename song? (Asked once.)
let mut cneIsCodename = none;
fn cnePlaceStrums() {
    if cnePlaced { return; }
    // Not before the engine has laid the receptors out (their x is set
    // relative to where it puts them).
    let mut first = PlayState::instance.playerStrumline.strumlineNotes.members[0];
    if first == none || first.width <= 0 { return; }
    cnePlaced = true;
    // Codename's notes go where their strum is (`Strum.updateNotePosition`),
    // as Psych's do with copyX / copyY.
    PlayState::instance.psychNotesFollowStrums();
    let mut done = [false, false];
    let mut sw = 112;
    for l in cneLines().members {
        let mut k = if l.lineType == 1 { 1 } else { 0 };
        if l.lineType > 1 || !l.own || done[k] { continue; }
        done[k] = true;
        let mut p = l.place;
        if p == none { continue; }
        let mut ratio = Reflect::field(p, "strumLinePos");
        let mut pos = Reflect::field(p, "strumPos");
        let mut sc = Reflect::field(p, "strumScale");
        if sc == none { sc = 1; }
        let mut def = if k == 1 { 0.75 } else { 0.25 };
        if ratio == none { ratio = def; }
        let mut px = if pos == none { 0 } else { pos[0] };
        let mut py = if pos == none { 50 } else { pos[1] };
        if ratio == def && px == 0 && py == 50 && sc == 1 { continue; }
        // StrumLine.calculateStartingXPos, and Codename's downscroll flip.
        let mut x0 = 1280 * ratio - (sw * sc * 1.5 + sw * 0.5 * sc) + px;
        let mut y0 = if Preferences::downscroll { 720 - py - sw } else { py };
        y0 += sw * 0.5 - sw * sc * 0.5;
        let mut i = 0;
        for r in l.members {
            let mut rr = r;
            rr.x = x0 + sw * sc * i;
            rr.y = y0;
            i += 1;
        }
    }
}

// Which strum line a V-Slice slot's camera event stands for.
fn cneLineOfSlot(slot) {
    let mut i = 0;
    for l in cneLines().members {
        if l.slot == slot && l.own { return i; }
        i += 1;
    }
    none
}

// Codename's `getStrumlineCamPos`: the line's character's camera point.
fn cneCamPos(line) {
    let mut lines = cneLines().members;
    if line == none || line < 0 || line >= lines.length { return none; }
    if !lines[line].own { return none; }
    let mut c = cneEngineChar(lines[line].slot);
    if c == none { return none; }
    let mut p = c.cameraFocusPoint;
    CnePoint::new(p.x, p.y)
}

// ---- PlayState's members ----

// `members.indexOf(dad)`, `members.contains(x)`, `members.length`.
class CneMembers {
    let mut length { get } = 0;
    fn new(&mut self) {}
    fn get_length(&mut self) { cneDraw().length }
    fn indexOf(&mut self, o) {
        let mut r = cneRaw(o);
        let mut i = 0;
        for m in cneDraw() {
            if m == r { return i; }
            i += 1;
        }
        return -1;
    }
    fn contains(&mut self, o) { self.indexOf(o) >= 0 }
}

// The stage's objects, back to front.
fn cneDraw() {
    if cneDrawList != none { return cneDrawList; }
    let mut items = [];
    // By zIndex, keeping the stage's order among equals (an insertion sort).
    let mut zs = [];
    for m in PlayState::instance.currentStage.members {
        if m == none { continue; }
        let mut z = cneZ(m);
        let mut at = items.length;
        while at > 0 && zs[at - 1] > z { at -= 1; }
        items.insert(at, m);
        zs.insert(at, z);
    }
    cneDrawList = items;
    cneDrawList
}

// An object's zIndex, as a number.
fn cneZ(o) {
    let mut z = o.zIndex;
    let mut t = type_of(z);
    if t == "int" || t == "float" { z } else { 0 }
}

fn cneIsChar(r) {
    for s in [0, 1, 2] {
        let mut c = cneEngineChar(s);
        if c != none && c == r { return true; }
    }
    false
}

// The draw order written back as zIndex.
fn cneRestack() {
    let mut i = 0;
    for o in cneDrawList {
        let mut x = o;
        x.zIndex = i * 10;
        i += 1;
    }
    PlayState::instance.currentStage.refresh();
}

class CodenameScript: Module {
    // A script's own classes reach Codename's PlayState names through one.
    fn cneCur() {
        if cneScripts.length > 0 { cneScripts[0] } else { none }
    }
    let mut cneScope = "";
    let mut cneTarget = "";
    let mut cneOn = false;
    let mut cneCreated = false;
    let mut cnePosted = false;
    // The script's path in the Codename mod (`songs/x/scripts/y.hx`).
    let mut cneFile = "";

    // What Codename's PlayState gives scripts by bare name.
    let mut camFollow { get } = none;
    let mut camGame { get } = none;
    let mut camHUD { get } = none;
    let mut strumLines { get } = none;
    let mut curCameraTarget { get, set } = none;
    let mut defaultCamZoom { get, set } = none;
    let mut camZooming { get, set } = false;
    let mut curBeat { get } = 0;
    let mut curStep { get } = 0;
    let mut curMeasure { get } = 0;
    let mut curBeatFloat { get } = 0;
    let mut curStepFloat { get } = 0;
    let mut boyfriend { get } = none;
    let mut dad { get } = none;
    let mut gf { get } = none;
    let mut downscroll { get } = false;
    let mut health { get, set } = 1;
    let mut playerStrums { get } = none;
    let mut cpuStrums { get } = none;
    let mut player { get } = none;
    let mut cpu { get } = none;
    let mut members { get } = none;
    let mut scoreTxt { get } = none;
    let mut missesTxt { get } = none;
    let mut accuracyTxt { get } = none;
    let mut healthBar { get } = none;
    let mut healthBarBG { get } = none;
    let mut iconP1 { get } = none;
    let mut iconP2 { get } = none;
    let mut cneGame { get } = none;
    let mut cneCameras { get } = none;
    let mut cneBlendMode { get } = none;
    let mut cneWindow { get } = none;
    let mut cneStage { get } = none;
    let mut cneConductor { get } = none;
    let mut cneOptions { get } = none;
    let mut cneCoolUtil { get } = none;
    // `PlayState.instance`: what scripts reach by bare name, so this script.
    let mut cnePlayState { get } = none;
    let mut songScore { get, set } = 0;
    let mut SONG { get } = none;
    let mut difficulty { get } = "";
    let mut variation { get } = "";
    let mut opponentMode = false;
    let mut coopMode = false;
    let mut misses { get } = 0;
    let mut combo { get } = 0;
    let mut accuracy { get } = 0;
    let mut curRating { get } = none;
    let mut inst { get } = none;
    let mut vocals { get } = none;
    let mut paused { get } = false;
    let mut startingSong { get } = false;
    let mut camZoomingInterval = 4;
    let mut camZoomingStrength = 1;
    let mut comboGroup { get } = none;
    let mut splashHandler { get } = none;
    let mut cneStringUtil { get } = none;
    let mut cneAxes { get } = none;
    let mut cneFlags { get } = none;
    let mut cneMusicBeatState { get } = none;
    let mut introLength { get } = none;
    let mut persistentDraw { get } = none;
    let mut validScore { get } = none;
    let mut cnePauseSub { get } = none;
    let mut cneGameOverSub { get } = none;
    let mut cneNote { get } = none;
    let mut cneTweenType { get } = none;
    let mut accFormat { get } = none;
    let mut eventsTween { get } = none;

    fn new(&mut self, id, scope, target) {
        super.new(id, 1000, #{ state: PlayState });
        self.cneScope = scope;
        self.cneTarget = target;
        let mut f = "" + id;
        self.cneFile = if f.starts_with("codename-hx:") { f.slice(12, f.len()) } else { f };
    }

    // The script's top level (the translated class has it).
    fn cneMain(&mut self) {}
    // False when the script uses what this layer doesn't have yet (the
    // converter says what in the script's header): it stays off.
    fn cneSupported(&mut self) { true }

    // Is this script on in this song?
    fn cneInScope(&mut self) {
        let mut ps = PlayState::instance;
        if ps == none { return false; }
        let mut t = self.cneTarget.to_lower();
        if self.cneScope == "song" {
            let mut id = ("" + ps.currentSong.id).to_lower();
            for s in t.split(",") {
                if s.trim() == id { return true; }
            }
            return false;
        }
        if self.cneScope == "stage" {
            return ("" + ps.currentStage.id).to_lower() == t;
        }
        false
    }

    fn cneGetPub(&mut self, name) {
        let mut v = cnePublics.get(name);
        if v == none {
            // The global script's defaults (it isn't run yet).
            if cneGlobals == none {
                cneGlobals = #{};
                let mut path = Paths::json("codename/globals");
                if Assets::exists(path) {
                    let mut d = Json::parse(Assets::getText(path));
                    if d != none {
                        for k in Reflect::fields(d) { cneGlobals.insert(k, Reflect::field(d, k)); }
                    }
                }
            }
            v = cneGlobals.get(name);
        }
        v
    }
    // A stage sprite by its XML `name` (the engine's prop of that name).
    fn cneStageProp(&mut self, name) { PlayState::instance.currentStage.getNamedProp(name) }
    fn cneSetPub(&mut self, name, v) {
        cnePublics.insert(name, v);
        v
    }

    // ---- The engine's events, as Codename's callbacks ----

    // Every script's top level runs first, then (each on its own, so one
    // failing can't stop another) `create`, then `postCreate`.
    fn onCreate(&mut self, event) {
        if self.cneScope == "import" {
            // On once a script imports it (before or after this).
            let mut key = cneImportKey(self.cneFile);
            cneImportable.insert(key, self);
            if cneImportWanted.get(key) == true { self.cneImportOn(); }
            return;
        }
        self.cneOn = self.cneSupported() && self.cneInScope();
        if self.cneOn {
            cneScripts.push(self);
            self.cneMain();
        }
    }

    fn cneImportOn(&mut self) {
        if self.cneOn || !self.cneSupported() { return; }
        self.cneOn = true;
        cneScripts.push(self);
        self.cneMain();
    }

    // `importScript(path)`: the script at that path runs too.
    fn importScript(&mut self, p) {
        let mut key = cneImportKey(p);
        cneImportWanted.insert(key, true);
        let mut s = cneImportable.get(key);
        if s != none { s.cneImportOn(); }
        s
    }

    // A shared function (`public function`) of whichever script has it.
    fn cneCallPub(&mut self, name, args) {
        for s in cneScripts {
            let mut x = s;
            if x.cneHasFn(name) { return x.cneCall(name, args); }
        }
        none
    }

    // Codename runs every script's `create` before anything else happens:
    // the first event any script gets makes them all.
    fn cneStartAll(&mut self) {
        for s in cneScripts {
            let mut x = s;
            x.cneCreate();
        }
    }

    fn cneCreate(&mut self) {
        if self.cneCreated { return; }
        self.cneCreated = true;
        cnePlaceStrums();
        self.cne_create();
    }

    fn onCountdownStart(&mut self, event) {
        if self.cneOn { self.cneStartAll(); }
    }

    fn onSongStart(&mut self, event) {
        if !self.cneOn { return; }
        self.cne_onSongStart();
        self.cne_onStartSong();
    }

    fn onUpdate(&mut self, event) {
        if !self.cneOn { return; }
        if !self.cneCreated {
            self.cneStartAll();
            return;
        }
        if !self.cnePosted {
            self.cnePosted = true;
            self.cne_postCreate();
        }
        cneElapsed = event.elapsed;
        self.cne_update(event.elapsed);
        self.cne_postUpdate(event.elapsed);
    }

    // Once a frame, after every script's update: Codename's camera zoom and
    // the sprites that don't zoom with it. (The engine calls modules in order;
    // the last one on does this.)
    fn onPostUpdate(&mut self, event) {}

    fn onBeatHit(&mut self, event) {
        if !self.cneOn { return; }
        self.cneStartAll();
        let mut b = Conductor::instance.currentBeat;
        self.cne_beatHit(b);
        if b % 4 == 0 { self.cne_measureHit((b * 1.0 / 4).floor().to_int()); }
    }

    fn onStepHit(&mut self, event) {
        if !self.cneOn { return; }
        self.cneStartAll();
        self.cne_stepHit(Conductor::instance.currentStep);
    }

    fn onNoteHit(&mut self, mut event) {
        if !self.cneOn { return; }
        // Codename's note hits turn `camZooming` on.
        cneCamZooming = true;
        let mut e = CneEvent::new();
        e.note = event.note;
        e.direction = event.dir;
        e.player = event.mustHit;
        e.noteType = if event.kind == none || event.kind == "alt" { none } else { event.kind };
        e.character = if event.mustHit { cneChar(0) } else { cneChar(1) };
        e.characters = if e.character == none { [] } else { [e.character] };
        let mut hg = Reflect::field(event, "healthChange");
        e.healthGain = if hg == none { 0 } else { hg };
        self.cne_onNoteHit(e);
        if event.mustHit { self.cne_onPlayerHit(e); } else { self.cne_onDadHit(e); }
        // What the script changed, back to the engine's hit.
        if e.animCancelled { event.rmNoAnim = true; }
        if hg != none && e.healthGain != hg { event.healthChange = e.healthGain; }
        if e.cancelled { event.cancelEvent(); }
    }

    fn onNoteMiss(&mut self, event) {
        if !self.cneOn { return; }
        let mut e = CneEvent::new();
        e.note = event.note;
        e.direction = event.dir;
        e.player = true;
        e.character = cneChar(0);
        e.characters = if e.character == none { [] } else { [e.character] };
        e.noteType = if event.kind == none || event.kind == "alt" { none } else { event.kind };
        self.cne_onPlayerMiss(e);
        if e.cancelled { event.cancelEvent(); }
    }

    fn onSongEvent(&mut self, event) {
        if !self.cneOn { return; }
        let mut d = event.eventData;
        if d.eventKind == "CodenameEvent" {
            let mut e = cneEventFor(d);
            if e != none {
                self.cne_onEvent(e);
                if !e.cancelled { self.cne_onPostEvent(e); }
            }
            return;
        }
        let mut v = d.value;
        if d.eventKind != "FocusCamera" || v == none { return; }
        // Codename's camera moves: `curCameraTarget` follows the strum line,
        // and `onCameraMove` may cancel the move or change where it goes.
        let mut line = Reflect::field(v, "cneLine");
        let mut c = Reflect::field(v, "char");
        if line == none && c != none && c >= 0 { line = cneLineOfSlot(c); }
        if line == none { return; }
        cneCamTarget = line;
        let mut pos = cneCamPos(line);
        if pos == none { return; }
        let mut x = Reflect::field(v, "x");
        let mut y = Reflect::field(v, "y");
        let mut x0 = pos.x + (if x == none { 0 } else { x });
        let mut y0 = pos.y + (if y == none { 0 } else { y });
        pos.set(x0, y0);
        let mut e = CneEvent::new();
        e.position = pos;
        e.strumLine = cneLines().members[line];
        self.cne_onCameraMove(e);
        if e.cancelled {
            event.cancelEvent();
        } else if pos.x != x0 || pos.y != y0 {
            event.cancelEvent();
            PlayState::instance.cameraFollowPoint.setPosition(pos.x, pos.y);
        }
    }

    fn onDestroy(&mut self, event) {
        if self.cneOn { self.cne_destroy(); }
    }

    // ---- Codename's callbacks: a translated script overrides those it has ----

    fn cne_create(&mut self) {}
    fn cne_postCreate(&mut self) {}
    fn cne_update(&mut self, elapsed) {}
    fn cne_postUpdate(&mut self, elapsed) {}
    fn cne_beatHit(&mut self, curBeat) {}
    fn cne_stepHit(&mut self, curStep) {}
    fn cne_measureHit(&mut self, curMeasure) {}
    fn cne_onSongStart(&mut self) {}
    fn cne_onStartSong(&mut self) {}
    fn cne_onCameraMove(&mut self, e) {}
    fn cne_onNoteHit(&mut self, e) {}
    fn cne_onPlayerHit(&mut self, e) {}
    fn cne_onDadHit(&mut self, e) {}
    fn cne_onPlayerMiss(&mut self, e) {}
    fn cne_destroy(&mut self) {}
    fn cne_onEvent(&mut self, e) {}
    fn cne_onPostEvent(&mut self, e) {}
    // "HScript Call": the translated script's function `n`, given `a`.
    fn cneCall(&mut self, n, a) { none }
    fn cneHasFn(&mut self, n) { false }

    // ---- PlayState by bare name ----

    fn get_camFollow(&mut self) {
        let mut f = cneOther.get("camfollow");
        if f == none {
            f = CneFollow::new();
            cneOther.insert("camfollow", f);
        }
        f
    }
    fn get_camGame(&mut self) { cneCam(0) }
    fn get_camHUD(&mut self) { cneCam(1) }
    fn get_strumLines(&mut self) { cneLines() }
    fn get_curCameraTarget(&mut self) { cneCamTarget }
    fn set_curCameraTarget(&mut self, v) {
        cneCamTarget = v;
        let mut p = cneCamPos(v);
        if p != none { PlayState::instance.cameraFollowPoint.setPosition(p.x, p.y); }
        v
    }
    fn get_defaultCamZoom(&mut self) {
        if cneZoomTarget != none { cneZoomTarget } else { PlayState::instance.stageZoom }
    }
    fn set_defaultCamZoom(&mut self, v) {
        cneZoomTarget = v;
        if cneZoomNow == none { cneZoomNow = PlayState::instance.currentCameraZoom; }
        v
    }
    fn get_camZooming(&mut self) { cneCamZooming }
    fn set_camZooming(&mut self, v) {
        cneCamZooming = v == true;
        v
    }
    fn get_curBeat(&mut self) { Conductor::instance.currentBeat }
    fn get_curStep(&mut self) { Conductor::instance.currentStep }
    fn get_curMeasure(&mut self) { (Conductor::instance.currentBeat * 1.0 / 4).floor().to_int() }
    fn get_curBeatFloat(&mut self) { Conductor::instance.currentBeatTime }
    fn get_curStepFloat(&mut self) { Conductor::instance.currentStepTime }
    fn get_boyfriend(&mut self) { cneChar(0) }
    fn get_dad(&mut self) { cneChar(1) }
    fn get_gf(&mut self) { cneChar(2) }
    fn get_downscroll(&mut self) { Preferences::downscroll }
    fn get_health(&mut self) { PlayState::instance.health }
    fn set_health(&mut self, v) {
        PlayState::instance.health = v;
        v
    }
    fn cneLineOfType(&mut self, t) {
        for l in cneLines().members {
            if l.lineType == t { return l; }
        }
        none
    }
    fn get_playerStrums(&mut self) { cneLineAt(1) }
    fn get_cpuStrums(&mut self) { cneLineAt(0) }
    fn get_player(&mut self) { cneLineAt(1) }
    fn get_cpu(&mut self) { cneLineAt(0) }
    fn get_members(&mut self) { cneSingle("members") }
    // The engine has one score text for Codename's three.
    fn get_scoreTxt(&mut self) { PlayState::instance.scoreText }
    fn get_missesTxt(&mut self) { PlayState::instance.scoreText }
    fn get_accuracyTxt(&mut self) { PlayState::instance.scoreText }
    fn get_healthBar(&mut self) { PlayState::instance.healthBar }
    fn get_healthBarBG(&mut self) { PlayState::instance.healthBarBG }
    fn get_iconP1(&mut self) { PlayState::instance.iconP1 }
    fn get_iconP2(&mut self) { PlayState::instance.iconP2 }
    fn get_cneGame(&mut self) { cneSingle("game") }
    fn get_cneCameras(&mut self) { cneSingle("cameras") }
    fn get_cneBlendMode(&mut self) { cneSingle("blend") }
    fn get_cneWindow(&mut self) { cneSingle("window") }
    fn get_cneStage(&mut self) { cneSingle("stage") }
    fn get_cneConductor(&mut self) { cneSingle("conductor") }
    fn get_cneOptions(&mut self) { cneSingle("options") }
    fn get_cneCoolUtil(&mut self) { cneSingle("coolutil") }
    fn get_cnePlayState(&mut self) { self }
    fn get_misses(&mut self) { PlayState::instance.rmTallies.missed }
    fn get_combo(&mut self) { PlayState::instance.rmTallies.combo }
    // Codename's accuracy: each hit's rating weight over the notes played.
    fn get_accuracy(&mut self) {
        let mut t = PlayState::instance.rmTallies;
        let mut played = t.sick + t.good + t.bad + t.shit + t.missed;
        if played == 0 { return -1; }
        (t.sick + t.good * 0.67 + t.bad * 0.34) * 1.0 / played
    }
    fn get_curRating(&mut self) {
        let mut r = CneRating::new();
        let mut a = self.get_accuracy();
        r.percent = a;
        r.rating = if a < 0 { "?" } else if a >= 1 { "S++" } else if a >= 0.9 { "S" } else if a >= 0.8 { "A" } else if a >= 0.7 { "B" } else if a >= 0.6 { "C" } else if a >= 0.5 { "D" } else { "F" };
        r
    }
    fn get_inst(&mut self) { FlxG::sound.music }
    fn get_vocals(&mut self) { cneSingle("vocals") }
    fn get_paused(&mut self) { false }
    fn get_startingSong(&mut self) { PlayState::instance.isInCountdown }
    fn get_comboGroup(&mut self) { cneSingle("combogroup") }
    fn get_splashHandler(&mut self) { cneSingle("splashes") }
    fn get_cneStringUtil(&mut self) { cneSingle("stringutil") }
    fn get_cneAxes(&mut self) { cneSingle("axes") }
    fn get_cneFlags(&mut self) { cneSingle("flags") }
    fn get_cneMusicBeatState(&mut self) { cneSingle("musicbeatstate") }
    fn get_introLength(&mut self) { 5 }
    fn get_persistentDraw(&mut self) { true }
    fn get_validScore(&mut self) { false }
    fn get_cnePauseSub(&mut self) { cneSingle("pausesub") }
    fn get_cneGameOverSub(&mut self) { cneSingle("gameoversub") }
    fn get_cneNote(&mut self) { cneSingle("note") }
    fn get_cneTweenType(&mut self) { cneSingle("tweentype") }
    fn get_accFormat(&mut self) { cneSingle("accformat") }
    fn get_eventsTween(&mut self) {
        if cneEventsTween == none { cneEventsTween = hx_map(); }
        cneEventsTween
    }
    // `disableScript()`: this script stops getting callbacks.
    fn disableScript(&mut self) { self.cneOn = false; }
    // `deleteNote(note)`: the engine removes hit and missed notes itself.
    fn deleteNote(&mut self, n) {}
    // `openSubState(sub)`: custom menus don't open (in-level scripts only).
    fn openSubState(&mut self, s) {}
    fn endSong(&mut self) { PlayState::instance.endSong(); }
    // `Paths.getPath("songs/x/credits.txt")`: an asset key the engine reads.
    fn cneGetPath(&mut self, p) { "@" + p }
    fn get_SONG(&mut self) {
        let mut o = cneOther.get("song");
        if o == none {
            o = CneSong::new();
            cneOther.insert("song", o);
        }
        o
    }
    fn get_difficulty(&mut self) { "" + PlayState::instance.currentDifficulty }
    fn get_variation(&mut self) { "" + PlayState::instance.currentVariation }
    fn get_songScore(&mut self) { PlayState::instance.songScore }
    fn set_songScore(&mut self, v) {
        PlayState::instance.songScore = v;
        v
    }

    // `add` / `insert` / `remove` on PlayState: the stage's draw order.
    fn add(&mut self, o) {
        self.insert(cneDraw().length, o)
    }
    fn insert(&mut self, position, o) {
        let mut r = cneRaw(o);
        if r == none { return o; }
        // The health bar's image put back after the bar: drawn over it (a frame).
        if r == PlayState::instance.healthBarBG {
            if position > 0 { r.zIndex = 802; }
            return o;
        }
        let mut list = cneDraw();
        let mut at = list.index_of(r);
        let mut pos = position;
        if at != none {
            list.remove(at);
            if at < pos { pos -= 1; }
        } else if !cneIsChar(r) {
            PlayState::instance.currentStage.add(r);
        }
        pos = min(max(pos, 0), list.length);
        list.insert(pos, r);
        cneRestack();
        o
    }
    fn remove(&mut self, o, splice) {
        let mut r = cneRaw(o);
        if r == none { return o; }
        // Taken out to be put back over the bar (`insert`): it stays.
        if r == PlayState::instance.healthBarBG { return o; }
        let mut list = cneDraw();
        let mut at = list.index_of(r);
        if at != none { list.remove(at); }
        // A character stays in the stage (it sings on); it comes back with `insert`.
        if !cneIsChar(r) { PlayState::instance.currentStage.remove(r); }
        o
    }

    // `lerp(a, b, ratio, fpsSensitive)`: Codename's frame-rate independent one
    // (`CoolUtil.fpsLerp`) unless told otherwise.
    fn lerp(&mut self, a, b, ratio, fpsSensitive) {
        let mut r = if fpsSensitive == true { ratio } else { 1 - (1 - ratio).pow(cneElapsed * 60) };
        a + (b - a) * r
    }
}

// Codename sets `camFollow` to the camera target's point every frame, so a
// script's nudge (`camFollow.x -= 7.5` while singing) lasts one frame. The
// layer keeps what scripts moved it by and takes it back first thing next frame.
let mut cneFollowD = [0, 0];

class CneFollow: CneWrap {
    let mut x { get, set } = 0;
    let mut y { get, set } = 0;
    fn new(&mut self) { super.new(PlayState::instance.cameraFollowPoint); }
    fn cneMoved(&mut self, dx, dy) {
        if cneCamTarget != none && cneCamTarget >= 0 {
            cneFollowD[0] = cneFollowD[0] + dx;
            cneFollowD[1] = cneFollowD[1] + dy;
        }
    }
    fn get_x(&mut self) { PlayState::instance.cameraFollowPoint.x }
    fn get_y(&mut self) { PlayState::instance.cameraFollowPoint.y }
    fn set_x(&mut self, v) {
        let mut p = PlayState::instance.cameraFollowPoint;
        self.cneMoved(v - p.x, 0);
        p.x = v;
        v
    }
    fn set_y(&mut self, v) {
        let mut p = PlayState::instance.cameraFollowPoint;
        self.cneMoved(0, v - p.y);
        p.y = v;
        v
    }
    fn setPosition(&mut self, x, y) {
        self.set_x(if x == none { 0 } else { x });
        self.set_y(if y == none { 0 } else { y });
        self
    }
    fn set(&mut self, x, y) { self.setPosition(x, if y == none { x } else { y }) }
    fn add(&mut self, x, y) { self.setPosition(self.get_x() + x, self.get_y() + (if y == none { x } else { y })) }
}

// First thing each frame (before the scripts): last frame's nudges come off.
class CodenameFramePre: Module {
    fn new(&mut self) {
        super.new("codename-frame-pre", 500, #{ state: PlayState });
    }
    fn onUpdate(&mut self, event) {
        if cneFollowD[0] != 0 || cneFollowD[1] != 0 {
            let mut p = PlayState::instance.cameraFollowPoint;
            p.x = p.x - cneFollowD[0];
            p.y = p.y - cneFollowD[1];
            cneFollowD = [0, 0];
        }
    }
}

// Once a frame (from the engine, after the scripts' updates): Codename's zoom
// and the sprites that don't zoom with the camera.
class CodenameFrame: Module {
    fn new(&mut self) {
        super.new("codename-frame", 2000, #{ state: PlayState });
    }
    // Codename's own script-run events, after every script's `onEvent` (which can cancel them).
    fn onSongEvent(&mut self, event) {
        let mut d = event.eventData;
        if d.eventKind != "CodenameEvent" { return; }
        let mut e = cneEventFor(d);
        if e == none || e.cancelled { return; }
        let mut p = e.event.params;
        let mut name = e.event.name;
        if name == "Camera Flash" {
            // [reversed, colour, steps, camera]
            let mut cam = if p.length > 3 && p[3] == "camHUD" { PlayState::instance.camHUD } else { PlayState::instance.camGame };
            let mut colour = if p.length > 1 && p[1] != none { p[1] } else { 0xFFFFFFFF };
            let mut steps = if p.length > 2 && p[2] != none { p[2] } else { 4 };
            let mut dur = Conductor::instance.stepLengthMs / 1000.0 * steps;
            if p.length > 0 && p[0] == true {
                // Codename clears the fade once it's done (`_fxFadeAlpha = 0`).
                cam.fade(colour, dur, false, || { cam.stopFade(); }, true);
            } else {
                cam.flash(colour, dur, none, true);
            }
        } else if name == "HScript Call" {
            // [function, "comma,separated,args"]
            if p.length == 0 { return; }
            let mut f = "" + p[0];
            let mut args = if p.length > 1 && p[1] != none && ("" + p[1]) != "" { ("" + p[1]).split(",") } else { [] };
            for s in cneScripts {
                let mut x = s;
                x.cneCall(f, args);
            }
        }
    }
    fn onUpdate(&mut self, event) {
        // A converted Codename song (it has `data/codename/<song>.json`).
        if cneIsCodename == none {
            cneIsCodename = Assets::exists(Paths::json("codename/" + ("" + PlayState::instance.currentSong.id).to_lower()));
        }
        if !cneIsCodename { return; }
        cnePlaceStrums();
        if cneZoomNow == none { return; }
        if cneCamZooming && cneZoomTarget != none {
            let mut r = 1 - (1 - 0.05).pow(event.elapsed * 60);
            cneZoomNow = cneZoomNow + (cneZoomTarget - cneZoomNow) * r;
        }
        PlayState::instance.tweenCameraZoom(cneZoomNow, 0, true, none);
        if cneZoomFree.length > 0 {
            let mut z = PlayState::instance.camGame.zoom;
            for s in cneZoomFree { s.cneUnzoom(z); }
        }
    }
}
