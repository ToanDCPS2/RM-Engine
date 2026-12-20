// RM Engine Showcase: Fresh (Erect)
// Shaders, sprites and text: a camera shader with uniforms driven every frame,
// a pool of particle sprites fired from note hits, big words on the beat and
// character tints.

use funkin::play::song::Song;
use funkin::play::PlayState;
use funkin::Conductor;
use flixel::FlxSprite;
use flixel::text::FlxText;
use flixel::text::FlxTextBorderStyle;
use flixel::tweens::FlxTween;
use flixel::tweens::FlxEase;
use flixel::addons::display::FlxRuntimeShader;
use openfl::filters::ShaderFilter;
use FlxG;
use Paths;
use Assets;
use ShowcaseCaption;

class ShowcaseFreshSong: Song {
    // Lane colours: left, down, up, right.
    static let LANE_COLORS = [0xFFC24B99, 0xFF00FFFF, 0xFF12FA05, 0xFFF9393F];
    static let WORDS = ["MIXTAPE", "SCRIPTS", "RUN", "THIS", "WHOLE", "SONG", "IN", "RM", "ENGINE"];

    let mut caption;
    let mut fx;            // the camera shader
    let mut time = 0.0;
    // Each effect's level now, and the level it eases towards.
    let mut chroma = 0.0;
    let mut wave = 0.0;
    let mut waveTo = 0.0;
    let mut scan = 0.0;
    let mut scanTo = 0.0;
    let mut hue = 0.0;
    let mut hueSpin = false;
    let mut invert = 0.0;
    let mut gray = 0.0;
    let mut pixel = 0.0;
    let mut particlesOn = false;
    let mut particles = [];
    let mut nextParticle = 0;
    let mut word;

    fn new(&mut self) {
        super.new("fresh", #{ variation: "erect" });
    }

    fn onCountdownStart(&mut self, event) {
        super.onCountdownStart(event);
        let mut ps = PlayState::instance;
        if self.caption == none {
            self.caption = ShowcaseCaption::new(FlxG::height * 0.5 - 60);

            // The shader: loaded from this mod's shaders/showcase.frag.
            self.fx = FlxRuntimeShader::new(Assets::getText(Paths::frag("showcase")));

            // A pool of particle sprites on the HUD, reused round-robin.
            for i in 0..48 {
                let mut p = FlxSprite::new(0, 0);
                p.makeGraphic(20, 20, 0xFFFFFFFF);
                p.alpha = 0.0;
                p.cameras = [ps.camHUD];
                ps.add(p);
                self.particles.push(p);
            }

            // Big words in the middle of the screen.
            self.word = FlxText::new(0, FlxG::height * 0.5 - 70, FlxG::width, "", 110);
            self.word.setFormat(Paths::font("vcr.ttf"), 110, 0xFFFFFFFF, "center", FlxTextBorderStyle::OUTLINE, 0xFF000000);
            self.word.borderSize = 6;
            self.word.alpha = 0.0;
            self.word.cameras = [ps.camHUD];
            ps.add(self.word);
        }
        FlxG::camera.filters = [ShaderFilter::new(self.fx)];
        self.reset();
        self.caption.show("FRESH\nshaders, sprites and text\nscripts/songs/fresh-erect.tape");
    }

    fn reset(&mut self) {
        self.chroma = 0.0;
        self.wave = 0.0;
        self.waveTo = 0.0;
        self.scan = 0.0;
        self.scanTo = 0.0;
        self.hue = 0.0;
        self.hueSpin = false;
        self.invert = 0.0;
        self.gray = 0.0;
        self.pixel = 0.0;
        self.particlesOn = false;
        let mut dad = PlayState::instance.currentStage.getDad();
        if dad != none { dad.color = 0xFFFFFFFF; }
    }

    fn onBeatHit(&mut self, event) {
        super.onBeatHit(event);
        let b = event.beat;
        let mut ps = PlayState::instance;

        if b == 8 { self.caption.show("CHROMATIC PULSE\nshaders/showcase.frag, uChroma set on every beat"); }
        if b < 16 || (b >= 112 && b < 128) { self.chroma = 14.0; }

        if b == 16 { self.scanTo = 1.0; self.caption.show("CRT\nscanlines and a vignette from the same shader"); }
        if b == 32 { self.scanTo = 0.0; self.waveTo = 1.0; self.caption.show("WAVY\nuWave bends the picture with sin and cos"); }
        if b == 48 { self.waveTo = 0.0; self.particlesOn = true; self.caption.show("PARTICLES\nonNoteHit fires sprites from the arrow that hit"); }
        if b == 64 { self.caption.show("TEXT\na FlxText that pops on each beat"); }
        if b >= 64 && b < 80 {
            self.word.text = ShowcaseFreshSong::WORDS[(b - 64) % ShowcaseFreshSong::WORDS.length];
            self.word.color = ShowcaseFreshSong::LANE_COLORS[b % 4];
            FlxTween::cancelTweensOf(self.word);
            FlxTween::cancelTweensOf(self.word.scale);
            self.word.alpha = 1.0;
            self.word.scale.set(1.5, 1.5);
            FlxTween::tween(self.word.scale, #{ x: 1.0, y: 1.0 }, 0.3, #{ ease: FlxEase::backOut });
            FlxTween::tween(self.word, #{ alpha: 0.0 }, 0.35, #{ startDelay: 0.15 });
        }
        if b == 80 { self.hueSpin = true; self.caption.show("HUE + TINT\nthe hue turns, and Dad's colour changes on the beat"); }
        if b >= 80 && b < 96 {
            let mut dad = ps.currentStage.getDad();
            if dad != none { dad.color = ShowcaseFreshSong::LANE_COLORS[b % 4]; }
        }
        if b == 96 {
            self.hueSpin = false;
            let mut dad = ps.currentStage.getDad();
            if dad != none { dad.color = 0xFFFFFFFF; }
            self.caption.show("INVERT / GREYSCALE\nflashes that fade out in onUpdate");
        }
        if b >= 96 && b < 112 {
            if b % 2 == 0 { self.invert = 1.0; } else { self.gray = 1.0; }
        }
        if b == 112 { self.waveTo = 0.5; self.scanTo = 0.6; self.caption.show("ALL AT ONCE"); }
        if b >= 112 && b < 128 && b % 4 == 0 { self.pixel = 14.0; }
        if b == 128 {
            self.waveTo = 0.0;
            self.scanTo = 0.0;
            self.particlesOn = false;
            self.caption.show("NEXT: DADBATTLE\nthe full modchart");
        }
    }

    fn onNoteHit(&mut self, event) {
        super.onNoteHit(event);
        if !self.particlesOn || self.particles.length == 0 { return; }
        // Fire from the arrow that hit it, on either side.
        let ps = PlayState::instance;
        let line = if event.note.noteData.getMustHitNote() { ps.playerStrumline } else { ps.opponentStrumline };
        let dir = event.note.noteData.getDirection() % 4;
        let r = line.getByIndex(dir);
        let cx = r.x + r.width / 2;
        let cy = r.y + r.height / 2;
        for k in 0..8 {
            let mut p = self.particles[self.nextParticle];
            self.nextParticle = (self.nextParticle + 1) % self.particles.length;
            FlxTween::cancelTweensOf(p);
            let a = random(0.0, math::TAU);
            let d = random(90.0, 220.0);
            let life = random(0.5, 0.8);
            p.x = cx - 10;
            p.y = cy - 10;
            p.angle = 0.0;
            p.alpha = 1.0;
            p.color = ShowcaseFreshSong::LANE_COLORS[dir];
            // Fly out fast and slow down; fade over the second half.
            FlxTween::tween(p, #{ x: cx + math::cos(a) * d, y: cy + math::sin(a) * d, angle: random(-360.0, 360.0) }, life, #{ ease: FlxEase::quartOut });
            FlxTween::tween(p, #{ alpha: 0.0 }, life * 0.5, #{ startDelay: life * 0.5 });
        }
    }

    // Ease each effect towards its target, fade the flashes, and hand the
    // levels to the shader.
    fn onUpdate(&mut self, event) {
        super.onUpdate(event);
        if self.fx == none { return; }
        let dt = event.elapsed;
        let k = (dt * 5.0).min(1.0);
        self.time += dt;
        self.wave += (self.waveTo - self.wave) * k;
        self.scan += (self.scanTo - self.scan) * k;
        self.chroma = (self.chroma - dt * 40.0).max(0.0);
        self.invert = (self.invert - dt * 3.0).max(0.0);
        self.gray = (self.gray - dt * 2.5).max(0.0);
        self.pixel = (self.pixel - dt * 30.0).max(0.0);
        if self.hueSpin { self.hue += dt * 0.25; } else { self.hue += (self.hue.round() - self.hue) * k; }

        self.fx.setFloat("uTime", self.time);
        self.fx.setFloat("uChroma", self.chroma);
        self.fx.setFloat("uWave", self.wave);
        self.fx.setFloat("uScan", self.scan);
        self.fx.setFloat("uHue", self.hue);
        self.fx.setFloat("uInvert", self.invert);
        self.fx.setFloat("uGray", self.gray);
        self.fx.setFloat("uPixel", self.pixel);
    }

    fn onSongEnd(&mut self, event) {
        super.onSongEnd(event);
        FlxG::camera.filters = [];
    }
}
