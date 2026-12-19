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

// flixel's FlxSave. Kept for this run of the game, shared by every script
// that binds the same name (not written to disk).
class FlxSave {
    let mut data = none;
    let mut name = none;
    let mut path = none;
    let mut isBound = false;
    let mut status = 0;

    fn new(&mut self) {
        self.data = #{};
    }

    fn bind(&mut self, name, path) {
        self.name = name;
        self.path = path;
        let key = "FlxSave:" + path + "/" + name;
        let mut d = ModStore::get(key);
        if d == none {
            d = #{};
            ModStore::register(key, d);
        }
        self.data = d;
        self.isBound = true;
        return true;
    }

    fn flush(&mut self, minFileSize) { return true; }
    fn close(&mut self) { return true; }
    fn destroy(&mut self) {}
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
        let d = #{};
        if self.isBound {
            ModStore::register("FlxSave:" + self.path + "/" + self.name, d);
        }
        self.data = d;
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
        let k = self.ease(p);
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
