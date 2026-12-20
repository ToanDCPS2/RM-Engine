// RM Engine Showcase: Dadbattle (Erect)
// The full modchart. Arrows move every frame, notes follow them
// (`notesFollowStrums`), single notes get their own angle and alpha, and the
// camera shader from Fresh kicks the game camera on every beat (harder as the
// song goes) and comes back on the HUD for the finale.
//
// Sections are counted in beats (190 BPM, so 16 beats is about 5 seconds).

use funkin::play::song::Song;
use funkin::play::PlayState;
use funkin::Conductor;
use flixel::tweens::FlxTween;
use flixel::tweens::FlxEase;
use flixel::addons::display::FlxRuntimeShader;
use openfl::filters::ShaderFilter;
use FlxG;
use Paths;
use Assets;
use ShowcaseCaption;

class ShowcaseDadbattleSong: Song {
    let mut caption;
    let mut fx;            // the HUD's shader (from beat 240)
    let mut camFx;         // the game camera's shader, kicked on every beat
    // The game camera shader's levels: kicks decay, the others ease to a target.
    let mut gChroma = 0.0;
    let mut gPixel = 0.0;
    let mut gInvert = 0.0;
    let mut gWave = 0.0;
    let mut gWaveTo = 0.0;
    let mut gGray = 0.0;
    let mut gGrayTo = 0.0;
    let mut gScan = 0.0;
    let mut gScanTo = 0.0;
    let mut gHue = 0.0;
    let mut time = 0.0;
    let mut chroma = 0.0;
    let mut wave = 0.0;
    let mut hue = 0.0;
    // Every arrow's home, player lanes 0-3 then the opponent's 4-7.
    let mut home = [];
    // Where each arrow rests now. Sections move these; onUpdate's motion and
    // settle() work around them. Only arrows move (never the strumlines), so
    // their notes always come with them.
    let mut base = [];
    // What onUpdate does to the arrows and notes. Several can be on at once.
    let mut drunk = 0.0;    // arrows sway left and right, lane by lane
    let mut tipsy = 0.0;    // arrows bob up and down
    let mut ring = 0.0;     // player arrows circle the middle of the screen
    let mut sudden = false; // notes fade in only near the arrows
    let mut roll = false;   // notes spin as they come in
    let mut sway = 0.0;     // the game camera rocks
    let mut ringCenter = [640.0, 360.0];

    fn new(&mut self) {
        super.new("dadbattle", #{ variation: "erect" });
    }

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
        if self.caption == none {
            self.caption = ShowcaseCaption::new(FlxG::height * 0.5 - 60);
            self.fx = FlxRuntimeShader::new(Assets::getText(Paths::frag("showcase")));
            // A second copy for the game camera, so each has its own levels.
            self.camFx = FlxRuntimeShader::new(Assets::getText(Paths::frag("showcase")));
        }
        FlxG::camera.filters = [ShaderFilter::new(self.camFx)];
        self.gChroma = 0.0;
        self.gPixel = 0.0;
        self.gInvert = 0.0;
        self.gWave = 0.0;
        self.gWaveTo = 0.0;
        self.gGray = 0.0;
        self.gGrayTo = 0.0;
        self.gScan = 0.0;
        self.gScanTo = 0.0;
        self.gHue = 0.0;
        self.drunk = 0.0;
        self.tipsy = 0.0;
        self.ring = 0.0;
        self.sudden = false;
        self.roll = false;
        self.sway = 0.0;
        self.chroma = 0.0;
        self.wave = 0.0;
        self.hue = 0.0;
        ps.camHUD.filters = [];
        ps.opponentStrumline.alpha = 1.0;
        self.home = [];
        self.base = [];
        for mut a in self.arrows() {
            FlxTween::cancelTweensOf(a);
            self.home.push([a.x, a.y]);
            self.base.push([a.x, a.y]);
        }
        ps.playerStrumline.notesFollowStrums = true;
        ps.opponentStrumline.notesFollowStrums = true;
        // Arrows spin in from nothing.
        let arrows = self.arrows();
        for i in 0..arrows.length {
            let mut a = arrows[i];
            a.alpha = 0.0;
            a.angle = 360.0;
            a.scale.set(0.1, 0.1);
            FlxTween::tween(a, #{ alpha: 1.0, angle: 0.0 }, 0.8, #{ ease: FlxEase::cubeOut, startDelay: 0.08 * i });
            FlxTween::tween(a.scale, #{ x: 0.7, y: 0.7 }, 0.8, #{ ease: FlxEase::backOut, startDelay: 0.08 * i });
        }
        self.caption.show("DADBATTLE\nthe full modchart\nscripts/songs/dadbattle-erect.tape");
    }

    fn beatSec(&mut self) { Conductor::instance.beatLengthMs / 1000.0 }

    // Put every arrow's resting spot back home.
    fn baseHome(&mut self) {
        for i in 0..8 { self.base[i] = [self.home[i][0], self.home[i][1]]; }
    }

    // Tween every arrow to its resting spot.
    fn settle(&mut self, time) {
        let arrows = self.arrows();
        for i in 0..8 {
            let mut a = arrows[i];
            FlxTween::cancelTweensOf(a, ["x", "y", "alpha"]);
            FlxTween::tween(a, #{ x: self.base[i][0], y: self.base[i][1], alpha: 1.0 }, time, #{ ease: FlxEase::quadInOut });
            if a.angle != 0.0 {
                FlxTween::cancelTweensOf(a, ["angle"]);
                FlxTween::tween(a, #{ angle: 0.0 }, time, #{ ease: FlxEase::quadInOut });
            }
        }
    }

    fn onBeatHit(&mut self, event) {
        super.onBeatHit(event);
        let b = event.beat;
        let mut ps = PlayState::instance;
        let bs = self.beatSec();

        // Game camera shader on the beat. It builds up through the song: the
        // kick on each beat grows, bars get a harder hit, phrases a pixel
        // crunch, and the beat before each 32-beat section flashes inverted.
        if b >= 0 && b < 400 {
            let build = (b.to_float() / 300.0).min(1.0);
            self.gChroma = 2.0 + 6.0 * build;
            if b % 4 == 0 { self.gChroma += 5.0; }
            if b % 16 == 0 && b > 0 { self.gPixel = 6.0 + 8.0 * build; }
            if b % 32 == 31 { self.gInvert = 0.9; }
            if b % 8 == 0 { self.gHue += 0.03 * build; }
        }
        // Each section gets its own look on the game camera too.
        if b == 128 { self.gWaveTo = 0.45; }
        if b == 160 { self.gWaveTo = 0.0; self.gGrayTo = 0.75; }
        if b == 192 { self.gGrayTo = 0.0; }
        if b == 272 { self.gScanTo = 0.7; }
        if b == 352 { self.gScanTo = 0.0; }
        if b == 368 { self.gWaveTo = 0.25; }
        if b == 400 { self.gWaveTo = 0.0; self.gHue = 0.0; }

        if b == 0 { self.drunk = 1.0; }
        if b == 12 { self.caption.show("DRUNK\narrows sway lane by lane; notes follow them"); }
        if b == 32 { self.tipsy = 1.0; self.sway = 1.0; self.caption.show("TIPSY + CAMERA ROLL\nFlxG::camera.angle rocks with the beat"); }
        if b == 64 {
            self.drunk = 0.0;
            self.tipsy = 0.0;
            self.sway = 0.0;
            self.caption.show("CENTRE STAGE\nthe opponent fades out, you slide to the middle");
            // The player's four arrows, centred, keeping their spacing.
            let gap = self.home[1][0] - self.home[0][0];
            let left = FlxG::width / 2 - gap * 2;
            for i in 0..4 { self.base[i] = [left + gap * i, self.home[i][1]]; }
            self.settle(bs * 3);
            // The strumline's own alpha fades its arrows, notes, trails and splashes.
            FlxTween::cancelTweensOf(ps.opponentStrumline);
            FlxTween::tween(ps.opponentStrumline, #{ alpha: 0.0 }, bs * 2, #{ ease: FlxEase::quadOut, startDelay: bs * 0.5 });
        }
        if b == 96 {
            self.caption.show("SPLIT\neach lane gets its own spot across the screen");
            let arrows = self.arrows();
            for i in 0..4 {
                let mut a = arrows[i];
                self.base[i] = [FlxG::width * (0.14 + 0.24 * i) - a.width / 2, self.home[i][1]];
                FlxTween::cancelTweensOf(a, ["x"]);
                FlxTween::tween(a, #{ x: self.base[i][0] }, bs * 2, #{ ease: FlxEase::backOut, startDelay: bs * 0.25 * i });
            }
        }
        if b == 128 {
            self.caption.show("RING + ROLL\narrows circle the middle; each note spins its own way");
            self.ringCenter = [FlxG::width / 2, FlxG::height * 0.42];
            FlxTween::num(0.0, 1.0, bs * 4, #{ ease: FlxEase::quadInOut }, |v| { self.ring = v; });
            self.roll = true;
        }
        if b == 160 {
            FlxTween::num(1.0, 0.0, bs * 4, #{ ease: FlxEase::quadInOut }, |v| { self.ring = v; });
            self.roll = false;
            self.sudden = true;
            FlxTween::cancelTweensOf(ps.opponentStrumline);
            FlxTween::tween(ps.opponentStrumline, #{ alpha: 1.0 }, bs * 4, #{ ease: FlxEase::quadInOut });
            self.baseHome();
            self.settle(bs * 4);
            self.caption.show("SUDDEN\nnotes fade in late: per-note alpha in onUpdate");
        }
        if b == 192 {
            self.sudden = false;
            self.caption.show("BARREL ROLL\na FlxTween on camHUD.angle");
            ps.camHUD.angle = 0.0;
            FlxTween::tween(ps.camHUD, #{ angle: 360.0 }, bs * 4, #{ ease: FlxEase::cubeInOut, onComplete: |t| { ps.camHUD.angle = 0.0; } });
        }
        if b >= 200 && b < 240 {
            // Zigzag: every arrow jumps sideways on the beat.
            let arrows = self.arrows();
            for i in 0..arrows.length {
                let mut a = arrows[i];
                let side = if (i + b) % 2 == 0 { 1.0 } else { -1.0 };
                FlxTween::cancelTweensOf(a, ["x"]);
                FlxTween::tween(a, #{ x: self.base[i][0] + 36.0 * side }, bs * 0.6, #{ ease: FlxEase::elasticOut });
            }
        }
        if b == 200 { self.caption.show("ZIGZAG\narrows hop sideways on every beat"); }
        if b == 240 {
            self.settle(bs);
            ps.camHUD.filters = [ShaderFilter::new(self.fx)];
            self.caption.show("SHADERS ON THE HUD\ncamHUD.filters with the same showcase.frag");
        }
        if b >= 240 && b < 272 { self.chroma = if b % 4 == 0 { 10.0 } else { 4.0 }; }
        if b == 252 { self.wave = 0.35; }
        if b == 272 { self.wave = 0.0; self.caption.show("BEAT SLAM\nzoom, scale and flash on every beat"); }
        if b >= 272 && b < 352 {
            ps.camHUD.zoom = 1.08;
            for mut a in self.arrows() {
                FlxTween::cancelTweensOf(a.scale);
                a.scale.set(0.85, 0.85);
                FlxTween::tween(a.scale, #{ x: 0.7, y: 0.7 }, bs * 0.8, #{ ease: FlxEase::quadOut });
            }
            if b % 16 == 0 { FlxG::camera.flash(0x88FFFFFF, bs * 2); }
            if b % 4 == 0 { self.chroma = 8.0; }
        }
        if b == 352 {
            self.caption.show("SWAP + SPIN\nthe strumlines trade places, every arrow spins");
            // Each arrow rests on the matching arrow's spot on the other side.
            for i in 0..8 { self.base[i] = [self.home[(i + 4) % 8][0], self.home[i][1]]; }
            self.settle(bs * 2);
        }
        if b >= 352 && b < 368 {
            for mut a in self.arrows() {
                FlxTween::cancelTweensOf(a, ["angle"]);
                a.angle = 0.0;
                FlxTween::tween(a, #{ angle: 360.0 }, bs * 0.9, #{ ease: FlxEase::cubeOut });
            }
        }
        if b == 368 {
            self.baseHome();
            self.settle(bs * 2);
            self.drunk = 1.0;
            self.tipsy = 1.0;
            self.sway = 1.0;
            self.wave = 0.25;
            self.caption.show("EVERYTHING\ndrunk, tipsy, camera roll, chroma and hue");
        }
        if b >= 368 && b < 400 { self.chroma = 9.0; self.hue += 0.08; }
        if b == 400 {
            self.drunk = 0.0;
            self.tipsy = 0.0;
            self.sway = 0.0;
            self.wave = 0.0;
            self.settle(bs * 4);
            FlxG::camera.flash(0xFFFFFFFF, 1.0);
            self.caption.show("THANKS FOR PLAYING\nmake your own: copy these scripts into your mod");
        }
    }

    fn onUpdate(&mut self, event) {
        super.onUpdate(event);
        if self.home.length < 8 || self.fx == none { return; }
        let mut ps = PlayState::instance;
        let dt = event.elapsed;
        let beat = Conductor::instance.currentBeatTime;
        self.time += dt;

        // Arrow motion: added on top of wherever tweens put them.
        if self.drunk > 0.0 || self.tipsy > 0.0 || self.ring > 0.0 {
            let arrows = self.arrows();
            for i in 0..arrows.length {
                let mut a = arrows[i];
                let lane = (i % 4).to_float();
                let mut x = self.base[i][0];
                let mut y = self.base[i][1];
                if i < 4 && self.ring > 0.0 {
                    // Each lane a quarter turn apart, turning one lap every 8 beats.
                    let t = beat * math::TAU / 8.0 + lane * math::TAU / 4.0;
                    let rx = self.ringCenter[0] + math::cos(t) * 170.0 - a.width / 2;
                    let ry = self.ringCenter[1] + math::sin(t) * 110.0 - a.height / 2;
                    x = math::lerp(x, rx, self.ring);
                    y = math::lerp(y, ry, self.ring);
                }
                x += math::sin(beat * math::PI * 0.5 + lane * 1.1) * 32.0 * self.drunk;
                y += math::cos(beat * math::PI + lane * 0.9) * 18.0 * self.tipsy;
                a.x = x;
                a.y = y;
            }
        }
        // Single notes: their own angle and alpha.
        if self.roll || self.sudden {
            for line in [ps.playerStrumline, ps.opponentStrumline] {
                for mut n in line.notes.members {
                    let r = line.getByIndex(n.direction % 4);
                    let dist = (n.y - r.y).abs();
                    if self.roll { n.angle = dist * (if n.direction % 2 == 0 { 0.8 } else { -0.8 }); }
                    if self.sudden { n.alpha = ((520.0 - dist) / 220.0).clamp(0.0, 1.0); }
                }
                if self.sudden {
                    for mut h in line.holdNotes.members {
                        let r = line.getByIndex(h.direction % 4);
                        h.alpha = ((520.0 - (h.y - r.y).abs()) / 220.0).clamp(0.0, 1.0);
                    }
                }
            }
        }
        FlxG::camera.angle = math::sin(beat * math::PI * 0.5) * 4.0 * self.sway;

        let k = (dt * 5.0).min(1.0);
        self.gChroma = (self.gChroma - dt * 28.0).max(0.0);
        self.gPixel = (self.gPixel - dt * 40.0).max(0.0);
        self.gInvert = (self.gInvert - dt * 4.0).max(0.0);
        self.gWave += (self.gWaveTo - self.gWave) * k;
        self.gGray += (self.gGrayTo - self.gGray) * k;
        self.gScan += (self.gScanTo - self.gScan) * k;
        self.camFx.setFloat("uTime", self.time);
        self.camFx.setFloat("uChroma", self.gChroma);
        self.camFx.setFloat("uPixel", self.gPixel);
        self.camFx.setFloat("uInvert", self.gInvert);
        self.camFx.setFloat("uWave", self.gWave);
        self.camFx.setFloat("uGray", self.gGray);
        self.camFx.setFloat("uScan", self.gScan);
        self.camFx.setFloat("uHue", self.gHue);

        self.chroma = (self.chroma - dt * 30.0).max(0.0);
        self.fx.setFloat("uTime", self.time);
        self.fx.setFloat("uChroma", self.chroma);
        self.fx.setFloat("uWave", self.wave);
        self.fx.setFloat("uHue", self.hue);
        self.fx.setFloat("uScan", 0.0);
        self.fx.setFloat("uInvert", 0.0);
        self.fx.setFloat("uGray", 0.0);
        self.fx.setFloat("uPixel", 0.0);
    }

    fn onSongEnd(&mut self, event) {
        super.onSongEnd(event);
        PlayState::instance.camHUD.filters = [];
        FlxG::camera.filters = [];
        FlxG::camera.angle = 0.0;
    }
}
