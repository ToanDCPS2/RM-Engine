# Mixtape migration: from HScript to Mixtape

From the release after 0.4.0, Mixtape (`.tape`) replaces HScript (`.hxc`) as Rusted Mic's scripting language. The HScript interpreter has been removed (see the status notes below).

The base game's scripts are not in this repository (they are the game's own files), so they are converted by a tool, the way the Psych converter converts Psych mods: an `.hxc` → `.tape` translator run on the player's copy of the game. This file lists what that translator, and the Mixtape engine bindings, have to cover.

**Status (2026-12-11):** the translator exists (`crates/hx2tape`). Setup runs it whenever it packs the game's files, downloaded or imported: each of the game's `.hxc` scripts under `scripts/` is stored as a `.tape` at the same path. All 114 base-game scripts translate and compile. A `.tape` class runs on Mixtape's VM; `funkin-script/src/tape.rs` registers it as a script class, so the engine bindings in sections 2–4 serve it unchanged.

**HScript is gone (2026-12-11).** The game no longer reads or runs `.hxc`, and there is no HScript evaluator left in it. The HScript lexer, parser and syntax tree live in `hx2tape`, the converter, their only user. Mods load only as RM Engine mods, which a V-Slice mod becomes by conversion (its `.hxc` translated by `hx2tape`; all 340 scripts in the test mods translate). The engine's own `Level` and `BackingCard` classes are `.tape`. A pack made before setup translated the game's scripts still holds `.hxc`; those are translated as they load.

`funkin-script` is now only the runtime Mixtape classes ride on. A class's methods and field initialisers are Mixtape functions the engine calls straight on Mixtape's VM (`tape.rs`), and a Mixtape function the engine keeps as a callback stays that function (`Func::Tape`). What the crate keeps is the engine-facing half: the object model Polymod's scripted classes need (script classes extending engine classes, instances with an engine object behind them, `super`, statics, property accessors), the engine's value type (`Value`: the Haxe arrays, maps and objects scripts and the engine hand each other), the Haxe built-ins (`Std`, `Math`, `StringTools`, `Reflect`, ...) and the `Host` trait the bindings in sections 2–4 implement. The table in section 4 lists what used to depend on HScript; all of it now runs Mixtape.

Generated from V-Slice's `assets/scripts`: **114 scripts, 14,389 lines**.

## 1. Base-game scripts

"Hooks" are the engine methods the script overrides; each one needs a Mixtape event or override point.

### Characters (`scripts/characters`, 34)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `characters/bf-christmas.hxc` | BoyfriendChristmasCharacter | MultiSparrowCharacter | 56 | - |
| [x] | `characters/bf-dark.hxc` | BoyfriendDarkCharacter | MultiAnimateAtlasCharacter | 75 | onAnimationFrame, onCreate, playAnimation, set_alpha |
| [x] | `characters/bf-holding-gf.hxc` | BFHoldingGFCharacter | MultiSparrowCharacter | 53 | getDeathQuote |
| [x] | `characters/bf-pixel.hxc` | BFPixelCharacter | MultiSparrowCharacter | 53 | - |
| [x] | `characters/bf.hxc` | BoyfriendCharacter | MultiAnimateAtlasCharacter | 94 | getDeathQuote, playAnimation |
| [x] | `characters/darnell-blazin.hxc` | DarnellBlazinCharacter | AnimateAtlasCharacter | 405 | onAnimationFinished, onSongRetry |
| [x] | `characters/darnell.hxc` | DarnellCharacter | AnimateAtlasCharacter | 68 | - |
| [x] | `characters/gf-dark.hxc` | GirlfriendDarkCharacter | AnimateAtlasCharacter | 57 | playAnimation, set_alpha |
| [x] | `characters/gf.hxc` | GirlfriendCharacter | AnimateAtlasCharacter | 38 | dance, onAdd |
| [x] | `characters/monster.hxc` | MonsterCharacter | AnimateAtlasCharacter | 27 | getAtlasSettings |
| [x] | `characters/nene-christmas.hxc` | NeneChristmasCharacter | NeneBaseCharacter | 9 | - |
| [x] | `characters/nene-dark.hxc` | NeneDarkCharacter | NeneBaseCharacter | 83 | onCreate, playAnimation, set_alpha, setupAbot |
| [x] | `characters/nene-pixel.hxc` | NenePixelCharacter | SparrowCharacter | 431 | onSongEnd, onSongEvent, onSongRetry, onSongStart |
| [x] | `characters/nene-tankmen.hxc` | NeneTankmenCharacter | NeneBaseCharacter | 82 | onCreate, playAnimation, setupAbot, synchronizeShader |
| [x] | `characters/nene.hxc` | NeneBaseCharacter | AnimateAtlasCharacter | 589 | dance, onAnimationFinished, onAnimationFrame, onCreate, onNoteHit, onNoteMiss, onSongEnd, onSongEvent, onSongRetry, onSongStart, onUpdate |
| [x] | `characters/otis-speaker.hxc` | OtisSpeakerCharacter | AnimateAtlasCharacter | 307 | dance, onAdd, onCreate, onSongEnd, onSongEvent, onSongRetry, onSongStart, onUpdate |
| [x] | `characters/parents-christmas.hxc` | ParentsChristmasCharacter | AnimateAtlasCharacter | 25 | - |
| [x] | `characters/pico-blazin.hxc` | PicoBlazinCharacter | AnimateAtlasCharacter | 463 | onAnimationFinished, onSongRetry |
| [x] | `characters/pico-christmas.hxc` | PicoChristmasCharacter | PicoPlayerBaseCharacter | 43 | createDeathSprites, get_CACHE_IMAGE_PATHS, get_CACHE_SOUND_PATHS |
| [x] | `characters/pico-dark.hxc` | PicoDarkCharacter | PicoPlayerBaseCharacter | 63 | get_CACHE_IMAGE_PATHS, get_CACHE_SOUND_PATHS, onCreate, playAnimation, set_alpha |
| [x] | `characters/pico-holding-nene.hxc` | PicoHoldingNeneCharacter | MultiAnimateAtlasCharacter | 99 | onCreate, onSongRetry, playAnimation |
| [x] | `characters/pico-pixel.hxc` | PicoPixelCharacter | SparrowCharacter | 101 | - |
| [x] | `characters/pico-playable.hxc` | PicoPlayerBaseCharacter | MultiAnimateAtlasCharacter | 459 | getDeathCameraOffsets, getDeathQuote, onAnimationFinished, onCreate, onNoteHit, onNoteMiss, onPause, onResume, onSongRetry, playAnimation |
| [x] | `characters/pico-speaker.hxc` | PicoSpeakerCharacter | AnimateAtlasCharacter | 116 | dance, onCreate, onUpdate |
| [x] | `characters/spirit.hxc` | SpiritCharacter | PackerCharacter | 31 | - |
| [x] | `characters/spooky-dark.hxc` | SpookyDarkCharacter | SparrowCharacter | 76 | playAnimation, set_alpha |
| [x] | `characters/sserafim-chaewon.hxc` | SserafimChaewonCharacter | AnimateAtlasCharacter | 94 | playAnimation, update |
| [x] | `characters/sserafim-eunchae.hxc` | SserafimEunchaeCharacter | AnimateAtlasCharacter | 107 | playAnimation, update |
| [x] | `characters/sserafim-gf.hxc` | SserafimGirlfriendCharacter | AnimateAtlasCharacter | 52 | onSongEvent, onSongRetry, playAnimation, update |
| [x] | `characters/sserafim-kazuha.hxc` | SserafimKazuhaCharacter | AnimateAtlasCharacter | 96 | playAnimation, update |
| [x] | `characters/sserafim-sakura.hxc` | SserafimSakuraCharacter | MultiAnimateAtlasCharacter | 172 | playAnimation, update |
| [x] | `characters/sserafim-yunjin.hxc` | SserafimYunjinCharacter | AnimateAtlasCharacter | 93 | playAnimation, update |
| [x] | `characters/tankman-bloody.hxc` | TankmanBloodyCharacter | MultiAnimateAtlasCharacter | 78 | destroy, onSongRetry, playAnimation |
| [x] | `characters/tankman.hxc` | TankmanCharacter | MultiAnimateAtlasCharacter | 29 | - |

### Songs (`scripts/songs`, 26)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `songs/2hot.hxc` | TwoHOTSong | Song | 477 | onCountdownStart, onSongEnd |
| [x] | `songs/blammed.hxc` | BlammedSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/blazin.hxc` | BlazinSong | Song | 134 | onSongEnd |
| [x] | `songs/bopeebo.hxc` | BopeeboSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/cocoa.hxc` | CocoaSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/dadbattle.hxc` | DadbattleSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/darnell.hxc` | DarnellSong | Song | 352 | listAltInstrumentalIds, onCountdownStart |
| [x] | `songs/eggnog-erect.hxc` | EggnogErectSong | Song | 230 | onCountdownStart, onSongEnd |
| [x] | `songs/eggnog.hxc` | EggnogSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/fresh.hxc` | FreshSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/guns.hxc` | GunsSong | Song | 74 | listAltInstrumentalIds, onCountdownStart |
| [x] | `songs/lit-up.hxc` | LitUpSong | Song | 34 | listAltInstrumentalIds |
| [x] | `songs/philly-nice.hxc` | PhillyNiceSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/pico.hxc` | PicoSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/roses-pico.hxc` | RosesPicoMixSong | Song | 85 | onCountdownStart, onDialogueEnd |
| [x] | `songs/roses.hxc` | RosesSong | Song | 124 | listAltInstrumentalIds, onCountdownStart, onDialogueEnd |
| [x] | `songs/senpai-pico.hxc` | SenpaiPicoMixSong | Song | 115 | onCountdownStart, onDialogueEnd |
| [x] | `songs/senpai.hxc` | SenpaiSong | Song | 130 | listAltInstrumentalIds, onCountdownStart, onDialogueEnd |
| [x] | `songs/south.hxc` | SouthSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/spaghetti.hxc` | SpaghettiSong | Song | 15 | isSongNew |
| [x] | `songs/spookeez.hxc` | SpookeezSong | Song | 24 | listAltInstrumentalIds |
| [x] | `songs/stress-pico.hxc` | StressPicoMixSong | Song | 273 | onCountdownStart, onSongEnd |
| [x] | `songs/stress.hxc` | StressSong | Song | 167 | listAltInstrumentalIds, onCountdownStart |
| [x] | `songs/thorns.hxc` | ThornsSong | Song | 156 | onCountdownStart, onDialogueEnd |
| [x] | `songs/ugh.hxc` | UghSong | Song | 74 | listAltInstrumentalIds, onCountdownStart |
| [x] | `songs/winter-horrorland.hxc` | WinterHorrorlandSong | Song | 87 | onCountdownStart, onCreate |

### Stages (`scripts/stages`, 18)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `stages/limoRide.hxc` | LimoRideStage | Stage | 147 | buildStage, onBeatHit, onPause, onResume, onSongRetry, onUpdate |
| [x] | `stages/limoRideErect.hxc` | LimoRideErectStage | Stage | 287 | addCharacter, buildStage, onBeatHit, onCreate, onPause, onResume, onUpdate |
| [x] | `stages/mainStageErect.hxc` | MainStageErectStage | Stage | 89 | addCharacter, onCountdownStart |
| [x] | `stages/mallXmasErect.hxc` | MallXmasErectStage | Stage | 56 | addCharacter |
| [x] | `stages/phillyBlazin.hxc` | PhillyBlazinStage | Stage | 256 | buildStage, onCreate, onGameOver, onSongEnd, onSongRetry, onUpdate |
| [x] | `stages/phillyStreets.hxc` | PhillyStreetsStage | Stage | 543 | addCharacter, addProp, buildStage, draw, onCountdownEnd, onCreate, onDestroy, onGameOver, onPause, onResume, onSongRetry, onUpdate, setupFrameBuffers |
| [x] | `stages/phillyStreetsErect.hxc` | PhillyStreetsErectStage | Stage | 673 | addCharacter, addProp, buildStage, draw, onCountdownEnd, onCreate, onDestroy, onGameOver, onPause, onResume, onSongRetry, onUpdate, setupFrameBuffers |
| [x] | `stages/phillyTrain.hxc` | PhillyTrainStage | Stage | 186 | onSongEnd, onSongRetry |
| [x] | `stages/phillyTrainErect.hxc` | PhillyTrainErectStage | Stage | 607 | addCharacter, onCountdownStart, onSongEnd, onSongRetry, onSongStart |
| [x] | `stages/school.hxc` | SchoolStage | Stage | 27 | - |
| [x] | `stages/schoolErect.hxc` | SchoolErectStage | Stage | 127 | addCharacter |
| [x] | `stages/schoolEvil.hxc` | SchoolEvilStage | Stage | 61 | addCharacter, buildStage, onUpdate |
| [x] | `stages/schoolEvilErect.hxc` | SchoolEvilErectStage | Stage | 61 | addCharacter, buildStage, onUpdate |
| [x] | `stages/spookyMansion.hxc` | SpookyMansionStage | Stage | 132 | - |
| [x] | `stages/spookyMansionErect.hxc` | SpookyMansionErectStage | Stage | 255 | buildStage, onCreate, onPause, onResume, onUpdate |
| [x] | `stages/sserafim.hxc` | SserafimStage | Stage | 997 | addCharacter, addProp, onCountdownStart, onSongEvent, onSongLoaded |
| [x] | `stages/tankmanBattlefield.hxc` | TankmanBattlefieldStage | Stage | 70 | buildStage |
| [x] | `stages/tankmanBattlefieldErect.hxc` | TankmanBattlefieldErectStage | Stage | 129 | addCharacter, onSongEvent |

### Stage props (`scripts/stages/props`, 15)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `stages/props/ABotAtlasSprite.hxc` | ABotAtlasSprite | FunkinSprite | 13 | - |
| [x] | `stages/props/ABotVisualizer.hxc` | ABotVisualizer | FlxTypedSpriteGroup | 25 | - |
| [x] | `stages/props/CasingSprite.hxc` | CasingSprite | FunkinSprite | 56 | - |
| [x] | `stages/props/DadShootsSprite.hxc` | DadShootsSprite | FunkinSprite | 20 | - |
| [x] | `stages/props/PerspectiveSprite.hxc` | PerspectiveSprite | FlxTypedSpriteGroup | 115 | isOnScreen |
| [x] | `stages/props/PicoBloodPool.hxc` | PicoBloodPool | FunkinSprite | 37 | update |
| [x] | `stages/props/PicoDopplegangerSprite.hxc` | PicoDopplegangerSprite | FunkinSprite | 86 | - |
| [x] | `stages/props/SantaDiesSprite.hxc` | SantaDiesSprite | FunkinSprite | 20 | - |
| [x] | `stages/props/SpraycanAtlasSprite.hxc` | SpraycanAtlasSprite | FunkinSprite | 83 | - |
| [x] | `stages/props/SserafimBfSprite.hxc` | SserafimBfSprite | FunkinSprite | 22 | - |
| [x] | `stages/props/SserafimCutsceneSprite.hxc` | SserafimCutsceneSprite | FunkinSprite | 17 | - |
| [x] | `stages/props/SserafimGfSprite.hxc` | SserafimGfSprite | FunkinSprite | 24 | - |
| [x] | `stages/props/SserafimLipSyncSprite.hxc` | SserafimLipSyncSprite | FunkinSprite | 42 | update |
| [x] | `stages/props/TankmanSprite.hxc` | TankmanSprite | FunkinSprite | 147 | - |
| [x] | `stages/props/TankmanSpriteGroup.hxc` | TankmanSpriteGroup | FlxTypedSpriteGroup | 142 | kill, reset, update |

### Note kinds (`scripts/notekinds`, 6)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `notekinds/2hot.hxc` | Weekend1LightCanNoteKind | NoteKind | 31 | - |
| [x] | `notekinds/blazin.hxc` | BlazinPunchHighNoteKind | NoteKind | 157 | - |
| [x] | `notekinds/censor.hxc` | CensorNoteKind | NoteKind | 11 | - |
| [x] | `notekinds/hehPrettyGood.hxc` | HehPrettyGoodNoteKind | NoteKind | 11 | - |
| [x] | `notekinds/mom.hxc` | MomSingsNoteKind | NoteKind | 11 | - |
| [x] | `notekinds/ugh.hxc` | UghNoteKind | NoteKind | 11 | - |

### Results screen (Pico) (`scripts/players/results/pico`, 3)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `players/results/pico/PicoGoodResults.hxc` | PicoGoodResults | FunkinSprite | 84 | - |
| [x] | `players/results/pico/PicoGreatResults.hxc` | PicoGreatResults | FunkinSprite | 44 | - |
| [x] | `players/results/pico/PicoPerfectResults.hxc` | PicoPerfectResults | FunkinSprite | 21 | - |

### Dialogue boxes (`scripts/dialogue/boxes`, 2)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `dialogue/boxes/roses.hxc` | RosesDialogueBox | DialogueBox | 72 | onDestroy |
| [x] | `dialogue/boxes/thorns.hxc` | ThornsDialogueBox | DialogueBox | 69 | onDestroy |

### Story levels (`scripts/levels`, 2)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `levels/sserafim.hxc` | SserafimLevel | Level | 14 | getSongDisplayNames |
| [x] | `levels/weekend1.hxc` | Weekend1Level | Level | 28 | getSongDisplayNames, isUnlocked |

### Freeplay backing cards (`scripts/players/backcards`, 2)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `players/backcards/backcard-bf.hxc` | BoyfriendCard | BackingCard | 255 | applyExitMovers, beatHit, confirm, disappear, enterCharSel, introDone, new, onCreate |
| [x] | `players/backcards/backcard-pico.hxc` | PicoCard | BackingCard | 320 | applyExitMovers, beatHit, confirm, disappear, enterCharSel, introDone, onCreate, update |

### Results screen (BF) (`scripts/players/results/bf`, 2)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `players/results/bf/BFBedPerfectResults.hxc` | BFBedPerfectResults | FunkinSprite | 24 | - |
| [x] | `players/results/bf/BFShitResults.hxc` | BFShitResults | FunkinSprite | 21 | - |

### Dialogue conversations (`scripts/dialogue/conversations`, 1)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `dialogue/conversations/senpai-pico.hxc` | SenpaiPicoConversation | Conversation | 32 | showCurrentSpeaker |

### Freeplay DJs (`scripts/players/djs`, 1)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `players/djs/bf.hxc` | BoyfriendFreeplayDJ | AnimateAtlasFreeplayDJ | 184 | destroy, getMusicPreviewMult, onConfirm, onFinishAnim, toCharSelect |

### Playable characters (`scripts/players`, 1)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `players/pico.hxc` | PicoPlayableCharacter | PlayableCharacter | 15 | isUnlocked |

### Shaders (`scripts/shaders`, 1)

| Done | Script | Class | Extends | Lines | Hooks |
|---|---|---|---|---|---|
| [x] | `shaders/BuildingEffectShader.hxc` | BuildingEffectShader | FlxRuntimeShader | 31 | - |

## 2. Engine API the base-game scripts use

Every class imported by at least one base-game script, with how many scripts import it. Mixtape needs a binding for each. Globals used without an import (`FlxG`, `Std`, `Math`, `Std.int`, string methods, ...) also need bindings and are not counted here.

| Done | Class | Scripts |
|---|---|---|
| [x] | `funkin.play.PlayState` | 64 |
| [x] | `funkin.graphics.FunkinSprite` | 45 |
| [x] | `flixel.FlxSprite` | 40 |
| [x] | `funkin.audio.FunkinSound` | 31 |
| [x] | `funkin.save.Save` | 26 |
| [x] | `funkin.play.song.Song` | 26 |
| [x] | `funkin.util.HapticUtil` | 24 |
| [x] | `funkin.Conductor` | 24 |
| [x] | `funkin.play.character.CharacterType` | 22 |
| [x] | `flixel.tweens.FlxTween` | 22 |
| [x] | `flixel.util.FlxTimer` | 20 |
| [x] | `flixel.tweens.FlxEase` | 19 |
| [x] | `funkin.play.stage.Stage` | 19 |
| [x] | `funkin.play.character.AnimateAtlasCharacter` | 15 |
| [x] | `flixel.math.FlxPoint` | 14 |
| [x] | `funkin.play.GameOverSubState` | 13 |
| [x] | `flixel.group.FlxTypedSpriteGroup` | 13 |
| [x] | `funkin.play.PlayStatePlaylist` | 13 |
| [x] | `funkin.FunkinMemory` | 12 |
| [x] | `funkin.graphics.shaders.AdjustColorShader` | 9 |
| [x] | `flixel.util.FlxSort` | 9 |
| [x] | `Lambda` | 8 |
| [x] | `funkin.play.character.MultiAnimateAtlasCharacter` | 7 |
| [x] | `funkin.data.character.CharacterDataParser` | 7 |
| [x] | `funkin.util.SortUtil` | 7 |
| [x] | `funkin.play.cutscene.VideoCutscene` | 7 |
| [x] | `animate.internal.elements.FlxSpriteElement` | 6 |
| [x] | `funkin.play.notes.notekind.NoteKind` | 6 |
| [x] | `funkin.play.character.BaseCharacter` | 5 |
| [x] | `funkin.play.PauseSubState` | 5 |
| [x] | `funkin.graphics.shaders.DropShadowShader` | 5 |
| [x] | `funkin.ui.FullScreenScaleMode` | 5 |
| [x] | `flixel.addons.display.FlxRuntimeShader` | 5 |
| [x] | `funkin.play.cutscene.CutsceneType` | 5 |
| [x] | `StringTools` | 4 |
| [x] | `funkin.play.character.SparrowCharacter` | 4 |
| [x] | `funkin.play.cutscene.dialogue.DialogueBox` | 4 |
| [x] | `flixel.addons.display.FlxBackdrop` | 4 |
| [x] | `funkin.play.stage.StageProp` | 4 |
| [x] | `flixel.util.FlxTimerManager` | 4 |
| [x] | `openfl.filters.ShaderFilter` | 4 |
| [x] | `funkin.graphics.shaders.OverlayBlend` | 4 |
| [x] | `funkin.graphics.shaders.RuntimeRainShader` | 4 |
| [x] | `flixel.addons.display.FlxTiledSprite` | 4 |
| [x] | `funkin.play.character.MultiSparrowCharacter` | 3 |
| [x] | `funkin.play.character.NeneBaseCharacter` | 3 |
| [x] | `flixel.util.FlxColor` | 3 |
| [x] | `funkin.audio.visualize.ABotVis` | 3 |
| [x] | `flixel.effects.FlxFlicker` | 3 |
| [x] | `flixel.addons.effects.FlxTrail` | 3 |
| [x] | `flixel.math.FlxMath` | 3 |
| [x] | `funkin.util.TouchUtil` | 3 |
| [x] | `flixel.text.FlxTextBorderStyle` | 3 |
| [x] | `flixel.text.FlxText` | 3 |
| [x] | `funkin.effects.RetroCameraFade` | 3 |
| [x] | `funkin.util.Sequence` | 3 |
| [x] | `flixel.sound.FlxSound` | 3 |
| [x] | `funkin.util.FlxTweenUtil` | 3 |
| [x] | `funkin.play.character.PicoPlayerBaseCharacter` | 2 |
| [x] | `flixel.graphics.FlxGraphic` | 2 |
| [x] | `funkin.play.cutscene.dialogue.ConversationState` | 2 |
| [x] | `funkin.ui.story.Level` | 2 |
| [x] | `funkin.ui.freeplay.FreeplayState` | 2 |
| [x] | `funkin.ui.freeplay.charselect.PlayableCharacter` | 2 |
| [x] | `funkin.data.freeplay.player.PlayerRegistry` | 2 |
| [x] | `funkin.ui.freeplay.backcards.BackingCard` | 2 |
| [x] | `funkin.data.song.SongRegistry` | 2 |
| [x] | `funkin.ui.options.PreferencesMenu` | 2 |
| [x] | `flixel.FlxCamera` | 2 |
| [x] | `funkin.graphics.framebuffer.FixedBitmapData` | 2 |
| [x] | `openfl.filters.BlurFilter` | 2 |
| [x] | `funkin.graphics.framebuffer.BitmapDataUtil` | 2 |
| [x] | `funkin.graphics.shaders.WiggleEffectRuntime` | 2 |
| [x] | `funkin.play.Countdown` | 2 |
| [x] | `funkin.graphics.shaders.WiggleEffectType` | 2 |
| [x] | `flixel.math.FlxAngle` | 2 |
| [x] | `funkin.graphics.shaders.TextureSwap` | 1 |
| [x] | `funkin.modding.module.ModuleHandler` | 1 |
| [x] | `funkin.play.character.PackerCharacter` | 1 |
| [x] | `funkin.effects.FunkTrail` | 1 |
| [x] | `funkin.play.cutscene.dialogue.Conversation` | 1 |
| [x] | `flixel.util.FlxSpriteUtil` | 1 |
| [x] | `funkin.ui.freeplay.BGScrollingText` | 1 |
| [x] | `funkin.util.BitmapUtil` | 1 |
| [x] | `funkin.ui.freeplay.dj.FreeplayDJState` | 1 |
| [x] | `funkin.ui.freeplay.dj.AnimateAtlasFreeplayDJ` | 1 |
| [x] | `funkin.mobile.input.ControlsHandler` | 1 |
| [x] | `flixel.math.FlxBasePoint` | 1 |
| [x] | `funkin.Paths` | 1 |
| [x] | `funkin.util.MathUtil` | 1 |
| [x] | `funkin.graphics.shaders.GaussianBlurShader` | 1 |
| [x] | `funkin.input.Controls` | 1 |
| [x] | `flixel.FlxObject` | 1 |
| [x] | `flixel.addons.effects.FlxSkewedSprite` | 1 |
| [x] | `funkin.graphics.shaders.SserafimShader` | 1 |
| [x] | `flixel.tweens.misc.ColorTween` | 1 |
| [x] | `openfl.display.BitmapData` | 1 |

## 3. Hooks the base-game scripts override

| Done | Hook | Scripts |
|---|---|---|
| [x] | `onCreate` | 17 |
| [x] | `listAltInstrumentalIds` | 17 |
| [x] | `playAnimation` | 16 |
| [x] | `onCountdownStart` | 16 |
| [x] | `onSongRetry` | 15 |
| [x] | `onUpdate` | 11 |
| [x] | `addCharacter` | 11 |
| [x] | `onSongEnd` | 10 |
| [x] | `update` | 10 |
| [x] | `buildStage` | 9 |
| [x] | `onSongEvent` | 6 |
| [x] | `onPause` | 6 |
| [x] | `onResume` | 6 |
| [x] | `set_alpha` | 5 |
| [x] | `onDialogueEnd` | 5 |
| [x] | `onAnimationFinished` | 4 |
| [x] | `dance` | 4 |
| [x] | `onSongStart` | 4 |
| [x] | `onDestroy` | 4 |
| [x] | `getDeathQuote` | 3 |
| [x] | `onGameOver` | 3 |
| [x] | `addProp` | 3 |
| [x] | `onAnimationFrame` | 2 |
| [x] | `onAdd` | 2 |
| [x] | `setupAbot` | 2 |
| [x] | `onNoteHit` | 2 |
| [x] | `onNoteMiss` | 2 |
| [x] | `get_CACHE_IMAGE_PATHS` | 2 |
| [x] | `get_CACHE_SOUND_PATHS` | 2 |
| [x] | `destroy` | 2 |
| [x] | `getSongDisplayNames` | 2 |
| [x] | `isUnlocked` | 2 |
| [x] | `applyExitMovers` | 2 |
| [x] | `beatHit` | 2 |
| [x] | `confirm` | 2 |
| [x] | `disappear` | 2 |
| [x] | `enterCharSel` | 2 |
| [x] | `introDone` | 2 |
| [x] | `onBeatHit` | 2 |
| [x] | `draw` | 2 |
| [x] | `onCountdownEnd` | 2 |
| [x] | `setupFrameBuffers` | 2 |
| [x] | `getAtlasSettings` | 1 |
| [x] | `synchronizeShader` | 1 |
| [x] | `createDeathSprites` | 1 |
| [x] | `getDeathCameraOffsets` | 1 |
| [x] | `showCurrentSpeaker` | 1 |
| [x] | `new` | 1 |
| [x] | `getMusicPreviewMult` | 1 |
| [x] | `onConfirm` | 1 |
| [x] | `onFinishAnim` | 1 |
| [x] | `toCharSelect` | 1 |
| [x] | `isSongNew` | 1 |
| [x] | `isOnScreen` | 1 |
| [x] | `kill` | 1 |
| [x] | `reset` | 1 |
| [x] | `onSongLoaded` | 1 |

## 4. Rusted Mic code that runs HScript

Every place in the engine that depended on the HScript interpreter. All of it runs Mixtape now; the rows are kept as the map of the bindings.

| Done | File | What it does with HScript |
|---|---|---|
| [x] | `crates/funkin-script/` | Was the HScript lexer, parser and interpreter. The reader moved to `hx2tape`; the evaluator is gone; what's left is the runtime described above. |
| [x] | `crates/funkin-game/Cargo.toml` | The `funkin-script` dependency (now the Mixtape runtime). |
| [x] | `crates/funkin-game/src/scripting.rs` | The engine bindings (~9,300 lines): the `Host` implementation behind every class in section 2, script loading (`Scripts::load`, `load_freeplay`, `load_card`, `load_levels`, `load_editor_info`), event dispatch, signals, timers, tweens, HUD elements, game over and dialogue control. Most of this carries over to Mixtape as bindings. |
| [x] | `crates/funkin-game/src/play.rs` | Gameplay: song, stage, character, note kind and module scripts; song events handled by scripts; note hit/miss dispatch; strumline and note style overrides; script sprites and groups; camera fades and flashes; video signals. |
| [x] | `crates/funkin-game/src/hud_scan.rs` | Reads a level's scripts before they run to see which HUD parts they take over (turns the Psych/Leather HUD options off for that level). Needs a Mixtape version of the scan. |
| [x] | `crates/funkin-game/src/dialogue.rs` | Scripted dialogue boxes and conversations. |
| [x] | `crates/funkin-game/src/fdj_host.rs`, `menus/freeplay.rs` | The scripted freeplay DJ (`AnimateAtlasFreeplayDJ`) and freeplay hooks. |
| [x] | `crates/funkin-game/src/menus/backing_card.rs` | Scripted freeplay backing cards. |
| [x] | `crates/funkin-game/src/menus/story.rs` | Scripted story levels (`isUnlocked`, ...). |
| [x] | `crates/funkin-game/src/results.rs` | Scripted results screens. |
| [x] | `crates/funkin-game/src/menus/credits.rs` | Credits added by scripts (`scripted_credits`). |
| [x] | `crates/funkin-game/src/chart_editor/mod.rs` | Event kinds and note kinds read from scripts (`load_editor_info`). |
| [x] | `crates/funkin-game/src/app.rs` | Hands preferences and level scores to scripts (`set_prefs`, `set_level_scores`). |
| [x] | `crates/funkin-game/src/psych/` | The Psych converter leaves Psych's Lua and HScript out; it could emit Mixtape later. |
| [x] | `release/mods/README.txt`, `README.md` | Say mods' scripts are `.hxc`; update when Mixtape ships. |

## 5. Mods

Mods with `.hxc` scripts (including the `rustedmic-compare` dev mod in the base game folder) keep working only while the interpreter is in the build. The translator could also convert a mod's scripts (`hx2tape::translate` works on any `.hxc`), the same way the Psych converter makes a new mod next to the old one; it isn't wired up for mods yet. A mod's `.hxc` with the same name as a translated `.tape` replaces it, as it replaced the original.
