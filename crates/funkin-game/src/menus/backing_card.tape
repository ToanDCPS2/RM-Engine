// RM Engine's classes behind the freeplay backing-card scripts.
// Conditions work as in Haxe here: `none`, `false` and 0 count as false.
//! haxe-conditions

use flixel::FlxSprite;
use flixel::group::FlxSpriteGroup;
use flixel::tweens::FlxEase;
use flixel::tweens::FlxTween;
use flixel::util::FlxSpriteUtil;
use funkin::graphics::FunkinSprite;
use funkin::ui::freeplay::FreeplayState;
use funkin::util::BitmapUtil;
use Assets;
use Paths;
use Std;

class BackingCard: FlxSpriteGroup {
    let mut backingTextYeah;
    let mut orangeBackShit;
    let mut alsoOrangeLOL;
    let mut pinkBack;
    let mut confirmGlow;
    let mut confirmGlow2;
    let mut confirmTextGlow;
    let mut cardGlow;
    let mut _exitMovers = none;
    let mut _exitMoversCharSel = none;
    let mut instance = none;
    let mut currentCharacter;

    fn new(&mut self, mut currentCharacter) {
        super.new();
        self.currentCharacter = currentCharacter;
        let mut bitmap = BitmapUtil::scalePartByWidth(Assets::getBitmapData(Paths::image("freeplay/cardGlow")), FreeplayState::CUTOUT_WIDTH);
        self.cardGlow = FlxSprite::new(-30, -30).loadGraphic(bitmap);
        self.confirmGlow = FlxSprite::new(((FreeplayState::CUTOUT_WIDTH * FreeplayState::DJ_POS_MULTI) + -30), 240).loadGraphic(Paths::image("freeplay/confirmGlow"));
        self.confirmTextGlow = FlxSprite::new(((FreeplayState::CUTOUT_WIDTH * FreeplayState::DJ_POS_MULTI) + -8), 115).loadGraphic(Paths::image("freeplay/glowingText"));
        let mut bitmap2 = BitmapUtil::scalePartByWidth(Assets::getBitmapData(Paths::image("freeplay/pinkBack")), FreeplayState::CUTOUT_WIDTH);
        self.pinkBack = FunkinSprite::new();
        self.pinkBack.loadGraphic(bitmap2);
        self.orangeBackShit = FunkinSprite::new(84, 440).makeSolidColor(Std::int(self.pinkBack.width), 75, 4294892032);
        self.alsoOrangeLOL = FunkinSprite::new(0, self.orangeBackShit.y).makeSolidColor(100, Std::int(self.orangeBackShit.height), 4294956032);
        self.confirmGlow2 = FlxSprite::new(self.confirmGlow.x, self.confirmGlow.y).loadGraphic(Paths::image("freeplay/confirmGlow2"));
        self.backingTextYeah = FunkinSprite::createTextureAtlas(((FreeplayState::CUTOUT_WIDTH * FreeplayState::DJ_POS_MULTI) + -320), 120, "freeplay/backing-text-yeah");
        self.pinkBack.color = 4294956265;
        self.pinkBack.x -= self.pinkBack.width;
    }

    fn applyExitMovers(&mut self, mut exitMovers, mut exitMoversCharSel) {
        if (exitMovers == none) {
            exitMovers = self._exitMovers;
        } else {
            self._exitMovers = exitMovers;
        }
        if (exitMovers == none) {
            return;
        }
        if (exitMoversCharSel == none) {
            exitMoversCharSel = self._exitMoversCharSel;
        } else {
            self._exitMoversCharSel = exitMoversCharSel;
        }
        if (exitMoversCharSel == none) {
            return;
        }
        exitMovers.set([self.pinkBack, self.orangeBackShit, self.alsoOrangeLOL], #{ x: (-self.pinkBack.width), y: self.pinkBack.y, speed: 0.4, wait: 0 });
        exitMoversCharSel.set([self.pinkBack], #{ y: -100, speed: 0.8, wait: 0.1 });
        return exitMoversCharSel.set([self.orangeBackShit, self.alsoOrangeLOL], #{ y: -40, speed: 0.8, wait: 0.1 });
    }

    fn skipIntroTween(&mut self) {
        FlxTween::cancelTweensOf(self.pinkBack);
        self.pinkBack.x = 0;
    }

    fn introDone(&mut self) {
        self.pinkBack.color = 4294957155;
        self.orangeBackShit.visible = true;
        self.alsoOrangeLOL.visible = true;
        self.cardGlow.visible = true;
        return FlxTween::tween(self.cardGlow, #{ alpha: 0, "scale.x": 1.2, "scale.y": 1.2 }, 0.45, #{ ease: FlxEase::sineOut });
    }

    fn confirm(&mut self) {
        FlxTween::color(self.pinkBack, 0.33, 4294955221, 4279703601, #{ ease: FlxEase::quadOut });
        self.orangeBackShit.visible = false;
        self.alsoOrangeLOL.visible = false;
        self.confirmGlow.visible = true;
        self.confirmGlow2.visible = true;
        self.backingTextYeah.anim.play("");
        self.confirmGlow2.alpha = 0;
        self.confirmGlow.alpha = 0;
        FlxTween::color(self.instance.backingImage, 0.5, 4289243304, 4284769380, #{ onUpdate: |mut _| {
            self.instance.angleMaskShader.extraColor = self.instance.backingImage.color;
        } });
        return FlxTween::tween(self.confirmGlow2, #{ alpha: 0.5 }, 0.33, #{ ease: FlxEase::quadOut, onComplete: |mut _| {
            self.confirmGlow2.alpha = 0.6;
            self.confirmGlow.alpha = 1;
            self.confirmTextGlow.visible = true;
            self.confirmTextGlow.alpha = 1;
            FlxTween::tween(self.confirmTextGlow, #{ alpha: 0.4 }, 0.5);
            FlxTween::tween(self.confirmGlow, #{ alpha: 0 }, 0.5);
            return FlxTween::color(self.instance.backingImage, 2, 4291677645, 4283782485, #{ ease: FlxEase::expoOut, onUpdate: |mut _| {
                self.instance.angleMaskShader.extraColor = self.instance.backingImage.color;
            } });
        } });
    }

    fn enterCharSel(&mut self) {
        return #{  };
    }

    fn beatHit(&mut self) {
        return #{  };
    }

    fn disappear(&mut self) {
        FlxTween::color(self.pinkBack, 0.25, 4294957155, 4294955221, #{ ease: FlxEase::quadOut });
        self.cardGlow.visible = true;
        self.cardGlow.alpha = 1;
        self.cardGlow.scale.set(1, 1);
        FlxTween::tween(self.cardGlow, #{ alpha: 0, "scale.x": 1.2, "scale.y": 1.2 }, 0.25, #{ ease: FlxEase::sineOut });
        self.orangeBackShit.visible = false;
        self.alsoOrangeLOL.visible = false;
    }

    fn onScriptEvent(&mut self, mut event) {
        return #{  };
    }

    fn onCreate(&mut self, mut event) {
        FlxTween::tween(self.pinkBack, #{ x: 0 }, 0.6, #{ ease: FlxEase::quartOut });
        self.add(self.pinkBack);
        self.add(self.orangeBackShit);
        self.add(self.alsoOrangeLOL);
        FlxSpriteUtil::alphaMaskFlxSprite(self.orangeBackShit, self.pinkBack, self.orangeBackShit);
        self.orangeBackShit.visible = false;
        self.alsoOrangeLOL.visible = false;
        self.confirmTextGlow.blend = 0;
        self.confirmTextGlow.visible = false;
        self.confirmGlow.blend = 0;
        self.confirmGlow.visible = false;
        self.confirmGlow2.visible = false;
        self.add(self.confirmGlow2);
        self.add(self.confirmGlow);
        self.add(self.confirmTextGlow);
        self.add(self.backingTextYeah);
        self.cardGlow.blend = 0;
        self.cardGlow.visible = false;
        return self.add(self.cardGlow);
    }

    fn onDestroy(&mut self, mut event) {
        return #{  };
    }

    fn onUpdate(&mut self, mut event) {
        return #{  };
    }

    fn onStepHit(&mut self, mut event) {
        return #{  };
    }

    fn onBeatHit(&mut self, mut event) {
        return #{  };
    }

    fn onStateChangeBegin(&mut self, mut event) {
        return #{  };
    }

    fn onStateChangeEnd(&mut self, mut event) {
        return #{  };
    }

    fn onSubStateOpenBegin(&mut self, mut event) {
        return #{  };
    }

    fn onSubStateOpenEnd(&mut self, mut event) {
        return #{  };
    }

    fn onSubStateCloseBegin(&mut self, mut event) {
        return #{  };
    }

    fn onSubStateCloseEnd(&mut self, mut event) {
        return #{  };
    }

    fn onFocusLost(&mut self, mut event) {
        return #{  };
    }

    fn onFocusGained(&mut self, mut event) {
        return #{  };
    }

    fn onCapsuleSelected(&mut self, mut event) {
        return #{  };
    }

    fn onDifficultySwitch(&mut self, mut event) {
        return #{  };
    }

    fn onSongSelected(&mut self, mut event) {
        return #{  };
    }

    fn onFreeplayIntroDone(&mut self, mut event) {
        return #{  };
    }

    fn onFreeplayOutro(&mut self, mut event) {
        return #{  };
    }

    fn onFreeplayClose(&mut self, mut event) {
        return #{  };
    }

    fn centerObjectOnCard(&mut self, mut object) {
        if (self.pinkBack != none) {
            object.x = ((self.x + (((self.pinkBack.width - object.width)).to_float() / 2)) * 0.74);
        }
    }
}

class ExitMoverData {
    let mut entries = [];

    fn new(&mut self) {
        return #{  };
    }

    fn set(&mut self, mut sprites, mut data) {
        return self.entries.push(#{ sprites: sprites, data: data });
    }

    fn exit(&mut self) {
        for mut e in self.entries {
            for mut spr in e.sprites {
                if (spr == none) {
                    continue;
                }
                let mut moveDataX = (if (e.data.x != none) { e.data.x } else { spr.x });
                let mut moveDataY = (if (e.data.y != none) { e.data.y } else { spr.y });
                let mut moveDataSpeed = (if (e.data.speed != none) { e.data.speed } else { 0.2 });
                FlxTween::tween(spr, #{ x: moveDataX, y: moveDataY }, moveDataSpeed, #{ ease: FlxEase::expoIn });
            }
        }
    }

    fn toCharSel(&mut self) {
        for mut e in self.entries {
            for mut spr in e.sprites {
                if (spr == none) {
                    continue;
                }
                let mut moveDataY = (if (e.data.y != none) { e.data.y } else { spr.y });
                let mut moveDataSpeed = (if (e.data.speed != none) { e.data.speed } else { 0.2 });
                FlxTween::tween(spr, #{ y: (moveDataY + spr.y) }, moveDataSpeed, #{ ease: FlxEase::backIn });
            }
        }
    }

    fn fromCharSel(&mut self) {
        for mut e in self.entries {
            for mut spr in e.sprites {
                if (spr == none) {
                    continue;
                }
                let mut moveDataY = (if (e.data.y != none) { e.data.y } else { spr.y });
                let mut moveDataSpeed = (if (e.data.speed != none) { e.data.speed } else { 0.2 });
                spr.y += moveDataY;
                FlxTween::tween(spr, #{ y: (spr.y - moveDataY) }, (moveDataSpeed * 1.2), #{ ease: FlxEase::expoOut });
            }
        }
    }
}

class FreeplayCardInstance {
    let mut backingImage;
    let mut angleMaskShader;

    fn new(&mut self) {
        self.backingImage = FunkinSprite::new();
        self.angleMaskShader = #{ extraColor: 4294967295 };
    }
}

