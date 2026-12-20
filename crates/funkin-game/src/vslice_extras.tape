// RM Engine's stand-ins for V-Slice / Flixel classes mods use that the
// engine has no native version of: typewriter text, save files, a shake
// effect and Haxe's List.
// Conditions work as in Haxe here: `none`, `false` and 0 count as false.
//! haxe-conditions

use flixel::FlxG;
use flixel::text::FlxText;
use flixel::tweens::FlxEase;
use flixel::util::FlxTimer;
use flixel::math::FlxPoint;
use funkin::modding::ModStore;
use rm::ModSave;
use rm::RMVis;
use Reflect;
use Math;

// flixel-addons' FlxTypeText (V-Slice's FunkinTypeText): text revealed one
// character at a time, with a random typing sound per character.
class FunkinTypeText: FlxText {
    let mut delay = 0.05;
    let mut eraseDelay = 0.02;
    let mut prefix = "";
    let mut sounds = none;
    let mut finishSounds = false;
    let mut useDefaultSound = false;
    let mut completeCallback = none;
    let mut eraseCallback = none;
    let mut paused = false;
    let mut autoErase = false;
    let mut waitTime = 1.0;
    let mut showCursor = false;
    let mut _finalText = "";
    let mut _length = 0;
    let mut _timer = 0.0;
    let mut _typing = false;
    let mut _erasing = false;
    let mut _waiting = 0.0;

    fn new(&mut self, x, y, width, text, size) {
        super.new(x, y, width, "", if size == none { 8 } else { size });
        self._finalText = if text == none { "" } else { "" + text };
        self.sounds = [];
    }

    fn resetText(&mut self, text) {
        self.text = self.prefix;
        self._finalText = if text == none { "" } else { "" + text };
        self._typing = false;
        self._erasing = false;
        self._length = 0;
    }

    fn start(&mut self, delay, forceRestart, autoErase, ignoreCharacters, callback) {
        if delay != none { self.delay = delay; }
        self._typing = true;
        self._erasing = false;
        self.paused = false;
        self._waiting = 0.0;
        if autoErase != none { self.autoErase = autoErase; }
        if forceRestart == true {
            self.text = self.prefix;
            self._length = 0;
        }
        if callback != none { self.completeCallback = callback; }
    }

    fn erase(&mut self, delay, forceRestart, ignoreCharacters, callback) {
        if delay != none { self.eraseDelay = delay; }
        self._erasing = true;
        self._typing = false;
        if forceRestart == true {
            self._length = self._finalText.length;
            self.text = self.prefix + self._finalText;
        }
        if callback != none { self.eraseCallback = callback; }
    }

    fn skip(&mut self) {
        if self._erasing || self._waiting > 0 {
            self._length = 0;
            self._waiting = 0.0;
        } else if self._typing {
            self._length = self._finalText.length;
        }
    }

    fn playTypeSound(&mut self) {
        if self.sounds == none || self.sounds.length == 0 { return; }
        if !self.finishSounds {
            for s in self.sounds { if s != none { s.stop(); } }
        }
        let s = self.sounds[FlxG::random.int(0, self.sounds.length - 1)];
        if s != none { s.play(true); }
    }

    fn update(&mut self, elapsed) {
        super.update(elapsed);
        if self.paused { return; }
        if self._waiting > 0 {
            self._waiting -= elapsed;
            if self._waiting <= 0 {
                self._waiting = 0.0;
                self.erase();
            }
            return;
        }
        if !self._typing && !self._erasing { return; }
        self._timer += elapsed;
        let step = if self._typing { self.delay } else { self.eraseDelay };
        let before = self._length;
        if step <= 0 {
            self._length = if self._typing { self._finalText.length } else { 0 };
        } else {
            while self._timer >= step {
                self._timer -= step;
                if self._typing { self._length += 1; } else { self._length -= 1; }
            }
        }
        if self._typing {
            if self._length > self._finalText.length { self._length = self._finalText.length; }
            if self._length > before { self.playTypeSound(); }
            self.text = self.prefix + self._finalText.substr(0, self._length);
            if self._length >= self._finalText.length {
                self._typing = false;
                self._timer = 0.0;
                if self.completeCallback != none { self.completeCallback(); }
                if self.autoErase && self.waitTime > 0 { self._waiting = self.waitTime; }
                else if self.autoErase { self.erase(); }
            }
        } else {
            if self._length < 0 { self._length = 0; }
            self.text = self.prefix + self._finalText.substr(0, self._length);
            if self._length == 0 {
                self._erasing = false;
                self._timer = 0.0;
                if self.eraseCallback != none { self.eraseCallback(); }
            }
        }
    }
}

// flixel's FlxSave: a save file of the mod whose script binds it
// (`<data>/mod-saves/<mod>/<path>/<name>.json`, see `ModSave`). Every script
// binding the same name shares its data; `flush()` writes it, and the game
// writes it again when it closes.
class FlxSave {
    let mut data = none;
    let mut name = none;
    let mut path = none;
    let mut owner = "";
    let mut isBound = false;
    let mut status = 0;

    fn new(&mut self) {
        self.data = #{};
    }

    fn bind(&mut self, name, path) {
        self.name = name;
        self.path = if path == none { "" } else { path };
        self.owner = ModSave::owner();
        self.data = ModSave::load(self.owner, self.path, self.name);
        self.isBound = true;
        return true;
    }

    fn flush(&mut self, minFileSize) {
        if !self.isBound { return false; }
        return ModSave::flush(self.owner, self.path, self.name, self.data);
    }
    fn close(&mut self) {
        let ok = self.flush(0);
        self.isBound = false;
        return ok;
    }
    fn destroy(&mut self) {
        if self.isBound { self.flush(0); }
        self.isBound = false;
    }
    fn mergeData(&mut self, data, overwrite) {
        if data == none { return false; }
        for k in Reflect::fields(data) {
            if overwrite == true || Reflect::field(self.data, k) == none {
                Reflect::setField(self.data, k, Reflect::field(data, k));
            }
        }
        return true;
    }

    fn erase(&mut self) {
        if self.isBound {
            self.data = ModSave::erase(self.owner, self.path, self.name);
        } else {
            self.data = #{};
        }
        return true;
    }
}

// V-Slice's funkin.effects.IntervalShake: moves an object around its spot
// by a fading random amount every `interval` seconds.
class IntervalShake {
    let mut object = none;
    let mut duration = 0.0;
    let mut interval = 0.04;
    let mut startIntensity = 0.0;
    let mut endIntensity = 0.0;
    let mut ease = none;
    let mut completeCallback = none;
    let mut progressCallback = none;
    let mut axes = 0x11;
    let mut initialOffset = none;
    let mut active = false;
    let mut timeLeft = 0.0;
    let mut _timer = none;
    let mut _elapsed = 0.0;

    fn new(&mut self) {
        self.initialOffset = FlxPoint::get(0, 0);
    }

    fn start(&mut self, object, duration, interval, startIntensity, endIntensity, ease, completeCallback, progressCallback, axes) {
        self.stop();
        self.object = object;
        self.duration = if duration == none { 1.0 } else { duration };
        self.interval = if interval == none { 0.04 } else { interval };
        self.startIntensity = if startIntensity == none { 0.0 } else { startIntensity };
        self.endIntensity = if endIntensity == none { 0.0 } else { endIntensity };
        self.ease = if ease == none { FlxEase::linear } else { ease };
        self.completeCallback = completeCallback;
        self.progressCallback = progressCallback;
        if axes != none { self.axes = axes; }
        if object != none { self.initialOffset.set(object.x, object.y); }
        self.active = true;
        self._elapsed = 0.0;
        self.timeLeft = self.duration;
        self._timer = FlxTimer::new().start(self.interval, |t| { self.tick(); }, 0);
    }

    fn tick(&mut self) {
        if !self.active || self.object == none { return; }
        self._elapsed += self.interval;
        let total = self.duration;
        let p = if total > 0 { Math::min(self._elapsed / total, 1.0) } else { 0.0 };
        let k = if type_of(self.ease) == "string" { FlxEase::ease(self.ease, p) } else { self.ease(p) };
        let intensity = self.startIntensity + (self.endIntensity - self.startIntensity) * k;
        let w = if self.object.width == none { 0 } else { self.object.width };
        let h = if self.object.height == none { 0 } else { self.object.height };
        if self.axes != 0x10 {
            self.object.x = self.initialOffset.x + FlxG::random.float(0 - intensity * w, intensity * w);
        }
        if self.axes != 0x01 {
            self.object.y = self.initialOffset.y + FlxG::random.float(0 - intensity * h, intensity * h);
        }
        if self.progressCallback != none { self.progressCallback(self); }
        if total > 0 {
            self.timeLeft = total - self._elapsed;
            if self._elapsed >= total {
                self.stop();
                if self.completeCallback != none { self.completeCallback(self); }
            }
        }
    }

    fn stop(&mut self) {
        if self._timer != none { self._timer.cancel(); self._timer = none; }
        if self.active && self.object != none {
            self.object.x = self.initialOffset.x;
            self.object.y = self.initialOffset.y;
        }
        self.active = false;
    }

    fn isShaking(&mut self) { return self.active; }
    fn destroy(&mut self) { self.stop(); self.object = none; }
}

// Haxe's List: a sequence added to at either end.
class List {
    let mut _items = none;
    let mut length = 0;

    fn new(&mut self) { self._items = []; }
    fn add(&mut self, x) { self._items.push(x); self.length = self._items.length; }
    fn push(&mut self, x) { self._items.insert(0, x); self.length = self._items.length; }
    fn pop(&mut self) {
        if self._items.length == 0 { return none; }
        let x = self._items.shift();
        self.length = self._items.length;
        return x;
    }
    fn first(&mut self) { return if self._items.length == 0 { none } else { self._items[0] }; }
    fn last(&mut self) { return if self._items.length == 0 { none } else { self._items[self._items.length - 1] }; }
    fn isEmpty(&mut self) { return self._items.length == 0; }
    fn clear(&mut self) { self._items = []; self.length = 0; }
    fn remove(&mut self, x) {
        let r = self._items.remove(x);
        self.length = self._items.length;
        return r;
    }
    fn iterator(&mut self) { return self._items.copy().iterator(); }
    fn filter(&mut self, f) { let l = List::new(); for x in self._items { if f(x) { l.add(x); } } return l; }
    fn map(&mut self, f) { let l = List::new(); for x in self._items { l.add(f(x)); } return l; }
    fn toString(&mut self) { return "[" + self._items.join(", ") + "]"; }
}

// flixel's FlxMatrix (a 2D affine matrix), as far as scripts build and move one.
class FlxMatrix {
    let mut a = 1.0;
    let mut b = 0.0;
    let mut c = 0.0;
    let mut d = 1.0;
    let mut tx = 0.0;
    let mut ty = 0.0;

    fn new(&mut self, a, b, c, d, tx, ty) {
        if a != none { self.a = a; }
        if b != none { self.b = b; }
        if c != none { self.c = c; }
        if d != none { self.d = d; }
        if tx != none { self.tx = tx; }
        if ty != none { self.ty = ty; }
    }
    fn identity(&mut self) {
        self.a = 1.0; self.b = 0.0; self.c = 0.0; self.d = 1.0; self.tx = 0.0; self.ty = 0.0;
    }
    fn translate(&mut self, dx, dy) {
        self.tx += dx;
        self.ty += dy;
    }
    fn scale(&mut self, sx, sy) {
        self.a *= sx; self.b *= sy; self.c *= sx; self.d *= sy; self.tx *= sx; self.ty *= sy;
    }
    fn clone(&mut self) { FlxMatrix::new(self.a, self.b, self.c, self.d, self.tx, self.ty) }
    fn copyFrom(&mut self, m) {
        self.a = m.a; self.b = m.b; self.c = m.c; self.d = m.d; self.tx = m.tx; self.ty = m.ty;
        return self;
    }
}

// ---- flixel-animate's internals (animate.internal.*), as far as a script
// swaps a symbol's timeline for frames it renders once and picks from (Nene's
// speaker bars in V.S. Whitty X-PANSION). A frame "rendered" through
// RenderTexture is the symbol's own frame number; an AtlasInstance showing
// one makes the atlas draw the symbol at that frame, and hiding it hides the
// symbol. Nothing is drawn offscreen.

class Timeline {
    let mut parent = none;
    let mut name = "";
    let mut frameCount = 0;
    let mut currentFrame = 0;
    let mut layers = none;
    let mut _bounds = none;

    fn new(&mut self, data, parent, name) {
        self.parent = parent;
        self.name = if name == none { "" } else { name };
        self.layers = [];
        self._bounds = #{ x: 0, y: 0, width: 1, height: 1 };
    }
    fn getLayer(&mut self, i) {
        if i >= 0 && i < self.layers.len() { self.layers[i] } else { none }
    }
    fn getWholeBounds(&mut self, includeHidden, result) { self._bounds }
    fn draw(&mut self, mut camera, matrix, transform, blend, antialiasing, shader) {
        if camera != none { camera.__frame = self.currentFrame; }
    }
}

class Layer {
    let mut timeline = none;
    let mut frames = none;
    let mut frameIndices = none;
    let mut visible = true;

    fn new(&mut self, timeline) {
        self.timeline = timeline;
        self.frames = [];
        self.frameIndices = [];
    }
    fn forEachFrame(&mut self, f) {
        for fr in self.frames { f(fr); }
    }
}

class Frame {
    let mut layer = none;
    let mut duration = 1;
    let mut elements = none;

    fn new(&mut self, layer) {
        self.layer = layer;
        self.elements = [];
    }
    fn add(&mut self, mut element) {
        self.elements.push(element);
        let tl = if self.layer == none { none } else { self.layer.timeline };
        if tl != none && Reflect::field(element, "__symbol") != none {
            element.__bind(tl.parent, tl.name);
        }
    }
    fn forEachElement(&mut self, f) {
        for e in self.elements { f(e); }
    }
}

class AtlasInstance {
    let mut frame { set };
    let mut visible { set } = true;
    let mut matrix = none;
    let mut __sprite = none;
    let mut __symbol = "";

    fn new(&mut self) {}

    fn __bind(&mut self, sprite, symbol) {
        self.__sprite = sprite;
        self.__symbol = symbol;
    }
    fn set_frame(&mut self, value) {
        self.frame = value;
        if self.__sprite != none { self.__sprite.__symbol_frame(self.__symbol, value); }
        return value;
    }
    fn set_visible(&mut self, value) {
        self.visible = value;
        if self.__sprite != none { self.__sprite.__symbol_visible(self.__symbol, value); }
        return value;
    }
}

// A "graphic" RenderTexture made: the frame it holds, and a bitmap to dispose.
class RenderGraphic {
    let mut imageFrame = none;
    let mut bitmap = none;
    let mut __texture = none;

    fn new(&mut self, frame) {
        self.imageFrame = #{ frame: frame };
        self.bitmap = self;
        self.__texture = self;
    }
    fn dispose(&mut self) {}
    fn destroy(&mut self) {}
}

class RenderBitmaps {
    fn new(&mut self) {}
    fn clear(&mut self) {}
}

class RenderTexture {
    let mut graphic = none;
    let mut _bitmaps = none;
    let mut _currentBitmap = none;
    let mut _camera = none;

    fn new(&mut self, width, height) {
        self._bitmaps = RenderBitmaps::new();
    }
    fn init(&mut self, width, height) {}
    fn drawToCamera(&mut self, f) {
        self._camera = RMVis::camera();
        f(self._camera, FlxMatrix::new());
    }
    fn render(&mut self) {
        let f = if self._camera == none { 0 } else { self._camera.__frame };
        self.graphic = RenderGraphic::new(f);
    }
    fn destroy(&mut self) {}
}

// V-Slice's funkin.vis.dsp.SpectralAnalyzer: the music's bar levels, from
// RM Engine's own analyser (7 bars, tuned as ABotVis tunes it).
class SpectralAnalyzer {
    let mut minDb = -65;
    let mut maxDb = -25;
    let mut minFreq = 10;
    let mut maxFreq = 22000;
    let mut fftN = 256;
    let mut barCount = 7;

    fn new(&mut self, audioSource, barCount, maxDelta, peakHold) {
        if barCount != none { self.barCount = barCount; }
    }
    fn getLevels(&mut self, levels) {
        let l = RMVis::levels();
        let mut out = [];
        for i in 0..self.barCount {
            let v = if i < l.length { l[i] } else { 0.0 };
            out.push(#{ value: v, peak: v });
        }
        out
    }
}

// flixel's FlxRect (pooled in flixel; a plain object here). A sprite's
// `clipRect` stays live: the engine reads it every frame, so tweening it works.
class FlxRect {
    let mut x = 0.0;
    let mut y = 0.0;
    let mut width = 0.0;
    let mut height = 0.0;

    fn new(&mut self, x, y, width, height) {
        self.set(x, y, width, height);
    }
    fn get(x, y, width, height) {
        FlxRect::new(x, y, width, height)
    }
    fn weak(x, y, width, height) {
        FlxRect::new(x, y, width, height)
    }
    fn set(&mut self, x, y, width, height) {
        self.x = if x == none { 0.0 } else { x };
        self.y = if y == none { 0.0 } else { y };
        self.width = if width == none { 0.0 } else { width };
        self.height = if height == none { 0.0 } else { height };
        return self;
    }
    fn setPosition(&mut self, x, y) { self.x = x; self.y = y; return self; }
    fn setSize(&mut self, width, height) { self.width = width; self.height = height; return self; }
    fn copyFrom(&mut self, r) { return self.set(r.x, r.y, r.width, r.height); }
    fn put(&mut self) {}
    fn destroy(&mut self) {}
}
