// A scripted class that extends one of the engine's own (FlxText).
// Each song script makes one and calls `show` to name the effect that's playing
// and the Mixtape hook behind it. Any script in this mod can `use ShowcaseCaption;`.

use flixel::text::FlxText;
use flixel::text::FlxTextBorderStyle;
use flixel::tweens::FlxTween;
use flixel::tweens::FlxEase;
use funkin::play::PlayState;
use FlxG;
use Paths;

class ShowcaseCaption: FlxText {
    let mut homeY = 0.0;

    fn new(&mut self, y) {
        super.new(0, y, FlxG::width, "", 26);
        self.setFormat(Paths::font("vcr.ttf"), 26, 0xFFFFFFFF, "center", FlxTextBorderStyle::OUTLINE, 0xFF000000);
        self.borderSize = 2;
        self.homeY = y;
        self.alpha = 0.0;
        self.cameras = [PlayState::instance.camHUD];
        PlayState::instance.add(self);
    }

    // Slide the caption in, hold it, then fade it out.
    fn show(&mut self, text) {
        FlxTween::cancelTweensOf(self);
        self.text = text;
        self.alpha = 0.0;
        self.y = self.homeY + 16;
        FlxTween::tween(self, #{ alpha: 1.0, y: self.homeY }, 0.35, #{ ease: FlxEase::quadOut });
        FlxTween::tween(self, #{ alpha: 0.0 }, 0.6, #{ ease: FlxEase::quadIn, startDelay: 3.2 });
    }

    fn hide(&mut self) {
        FlxTween::cancelTweensOf(self);
        self.alpha = 0.0;
    }
}
