// RM Engine Showcase: Bopeebo (Erect)
// The basics of a modchart: moving the strumlines' arrows with tweens and with
// maths every frame, bumping and tilting the HUD camera on the beat.
//
// A song script is a class that extends `Song`. `super.new` says which song
// (and which variation) it's for; the engine then calls its hooks:
// onCountdownStart, onSongStart, onUpdate, onBeatHit, onStepHit, onNoteHit,
// onNoteMiss, onSongRetry and more.

use funkin::play::song::Song;
use funkin::play::PlayState;
use funkin::Conductor;
use flixel::tweens::FlxTween;
use flixel::tweens::FlxEase;
use FlxG;
use ShowcaseCaption;

class ShowcaseBopeeboSong: Song {
    // Which per-frame effect onUpdate runs ("" for none).
    let mut mode = "";
    // Every arrow's home position, player lanes 0-3 then the opponent's 4-7.
    let mut home = [];
    let mut caption;

    fn new(&mut self) {
        super.new("bopeebo", #{ variation: "erect" });
    }

    // The eight arrows (receptors): player first, then opponent.
    fn arrows(&mut self) {
        let mut ps = PlayState::instance;
        let mut out = [];
        for i in 0..4 { out.push(ps.playerStrumline.getByIndex(i)); }
        for i in 0..4 { out.push(ps.opponentStrumline.getByIndex(i)); }
        out
    }

    fn onCountdownStart(&mut self, event) {
        super.onCountdownStart(event);
        let mut ps = PlayState::instance;
        self.mode = "";
        self.home = [];
        for mut a in self.arrows() {
            FlxTween::cancelTweensOf(a);
            self.home.push([a.x, a.y]);
        }
        if self.caption == none {
            self.caption = ShowcaseCaption::new(FlxG::height * 0.5 - 60);
        }
        // Drop the arrows in one at a time during the countdown.
        let arrows = self.arrows();
        for i in 0..arrows.length {
            let mut a = arrows[i];
            let x = self.home[i][0];
            let y = self.home[i][1];
            a.y = y - 120;
            a.alpha = 0.0;
            a.angle = -90.0;
            FlxTween::tween(a, #{ y: y, alpha: 1.0, angle: 0.0 }, 0.9, #{ ease: FlxEase::elasticOut, startDelay: 0.12 * (i % 4) + 0.2 });
        }
        self.caption.show("RM ENGINE SHOWCASE\nevery effect here is a Mixtape script\nscripts/songs/bopeebo-erect.tape");
    }

    fn onBeatHit(&mut self, event) {
        super.onBeatHit(event);
        let mut ps = PlayState::instance;
        let b = event.beat;
        let beatSec = Conductor::instance.beatLengthMs / 1000.0;

        // Section markers: say what's coming.
        if b == 28 { self.caption.show("HUD BOP\nonBeatHit tweens camHUD's zoom and angle"); }
        if b == 60 { self.caption.show("SINE WAVE\nonUpdate moves every arrow with math::sin"); }
        if b == 92 { self.caption.show("LANE SWAP\nyour arrows and Dad's trade sides; the notes go with them"); }
        if b == 124 { self.caption.show("SPIN\none arrow spins on each beat"); }
        if b == 156 { self.caption.show("BOUNCE + FLASH\nFlxG::camera.flash and arrow tweens"); }
        if b == 188 { self.caption.show("ORBIT\narrows circle their home with sin and cos"); }

        // HUD bop: zoom the HUD camera in and tilt it, alternating sides.
        if b >= 32 && b < 64 {
            ps.camHUD.zoom = 1.08;
            let side = if b % 2 == 0 { 1.0 } else { -1.0 };
            FlxTween::cancelTweensOf(ps.camHUD, ["angle"]);
            ps.camHUD.angle = 2.5 * side;
            FlxTween::tween(ps.camHUD, #{ angle: 0.0 }, beatSec, #{ ease: FlxEase::quadOut });
        }
        if b == 64 {
            self.mode = "wave";
            ps.playerStrumline.notesFollowStrums = true;
            ps.opponentStrumline.notesFollowStrums = true;
        }
        if b == 92 {
            // Bring the arrows home before the swap starts.
            self.mode = "";
            self.settle(beatSec * 2);
        }
        if b == 96 { self.swap(true, beatSec * 2); }
        if b == 124 { self.swap(false, beatSec * 2); }
        // Spin: lane by lane, a full turn per beat.
        if b >= 128 && b < 160 {
            let arrows = self.arrows();
            let mut a = arrows[b % 8];
            a.angle = 0.0;
            FlxTween::tween(a, #{ angle: 360.0 }, beatSec * 0.9, #{ ease: FlxEase::cubeOut });
        }
        // Bounce + flash on the drop.
        if b == 160 || b == 176 {
            FlxG::camera.flash(0xFFFFFFFF, 0.6);
            FlxG::camera.shake(0.008, 0.3);
        }
        if b >= 160 && b < 192 {
            let arrows = self.arrows();
            for i in 0..arrows.length {
                let mut a = arrows[i];
                let x = self.home[i][0];
            let y = self.home[i][1];
                FlxTween::cancelTweensOf(a, ["y", "angle"]);
                a.y = y - 28;
                a.angle = if (i + b) % 2 == 0 { 12.0 } else { -12.0 };
                FlxTween::tween(a, #{ y: y, angle: 0.0 }, beatSec * 0.8, #{ ease: FlxEase::bounceOut });
            }
            ps.camHUD.zoom = 1.04;
        }
        if b == 192 { self.mode = "orbit"; }
        if b == 224 {
            self.mode = "";
            self.settle(beatSec * 2);
            self.caption.show("NEXT: FRESH\nshaders, sprites and text");
        }
    }

    // Per-frame effects. `currentBeatTime` is the song position in beats.
    fn onUpdate(&mut self, event) {
        super.onUpdate(event);
        if self.mode == "" || self.home.length < 8 { return; }
        let beat = Conductor::instance.currentBeatTime;
        let arrows = self.arrows();
        for i in 0..arrows.length {
            let mut a = arrows[i];
            let x = self.home[i][0];
            let y = self.home[i][1];
            let lane = (i % 4).to_float();
            if self.mode == "wave" {
                a.y = y + math::sin(beat * math::PI * 0.5 + lane * 0.8) * 26.0;
                a.x = x + math::sin(beat * math::PI * 0.25 + lane) * 10.0;
            } else if self.mode == "orbit" {
                let t = beat * math::PI * 0.5 + lane * math::PI * 0.5;
                a.x = x + math::cos(t) * 34.0;
                a.y = y + math::sin(t) * 34.0;
            }
        }
    }

    // Lane swap: each arrow slides to the matching arrow on the other side
    // (or back home). Only the arrows move, so their notes come with them.
    fn swap(&mut self, swapped, time) {
        let arrows = self.arrows();
        for i in 0..8 {
            let mut a = arrows[i];
            let from = if swapped { (i + 4) % 8 } else { i };
            let delay = 0.04 * (i % 4);
            // Both sides hop towards the middle of the screen, to different
            // depths so they pass each other (upwards in downscroll).
            let down = if PlayState::instance.playerStrumline.isDownscroll { -1.0 } else { 1.0 };
            let hop = (if i < 4 { 70.0 } else { 170.0 }) * down;
            FlxTween::cancelTweensOf(a);
            a.angle = 0.0;
            FlxTween::tween(a, #{ x: self.home[from][0], angle: 360.0 }, time, #{ ease: FlxEase::quadInOut, startDelay: delay });
            FlxTween::tween(a, #{ y: self.home[i][1] + hop }, time / 2, #{ ease: FlxEase::quadOut, startDelay: delay });
            FlxTween::tween(a, #{ y: self.home[i][1] }, time / 2, #{ ease: FlxEase::quadIn, startDelay: delay + time / 2 });
        }
    }

    // Tween every arrow back home.
    fn settle(&mut self, time) {
        let arrows = self.arrows();
        for i in 0..arrows.length {
            let mut a = arrows[i];
            let x = self.home[i][0];
            let y = self.home[i][1];
            FlxTween::cancelTweensOf(a);
            FlxTween::tween(a, #{ x: x, y: y, angle: 0.0, alpha: 1.0 }, time, #{ ease: FlxEase::quadInOut });
        }
    }

    fn onSongRetry(&mut self, event) {
        super.onSongRetry(event);
        self.mode = "";
    }
}
