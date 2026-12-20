# RM Engine

**RM Engine** is an unofficial custom engine for [Friday Night Funkin'](https://github.com/FunkinCrew/Funkin),
written in Rust. Its core is built from The Funkin' Crew's open-source Haxe code
(Apache-2.0), so it plays V-Slice's songs, charts and mods. On top of that it has
features of its own and its own scripting language, **Mixtape** (`.tape`, see
[crates/mixtape](crates/mixtape/README.md)). (It was called Rusted Mic until 0.4.0.)
It is a native program for Windows and Linux (wgpu + cpal) that plays the real game's songs and
charts with the original judgement, scoring, menus and options.

> **RM Engine doesn't include the game's files.** This repository and its
> releases contain **no game assets**: no art, music, sounds, charts, fonts or
> videos. They belong to The Funkin' Crew, and their licence lets nobody else
> distribute them. On first launch RM Engine offers to download them for you,
> straight from The Funkin' Crew's own public repository
> ([FunkinCrew/Funkin.assets](https://github.com/FunkinCrew/Funkin.assets),
> the 0.8.6 release, about 800 MB), once you've read and agreed to their
> licence, together with Psych Engine's dialogue box files from
> [ShadowMario/FNF-PsychEngine](https://github.com/ShadowMario/FNF-PsychEngine).
> The files are packed into `assets.pak` next to the executable. Please support the original game on
> [itch.io](https://ninja-muffin24.itch.io/funkin).

- **Platform:** Windows 11, x86_64 (Windows 10 should work but is untested), and
  Linux x86_64 (built on Ubuntu 26.04, needs glibc 2.43+; lightly tested). Everything uses portable crates
  or has a Linux code path.
- **Version:** 0.6.0, an experimental pre-release. See *What's new in 0.6.0* below.
- **Status:** early and incomplete. See *V-Slice compatibility* and *Known issues*.

## Credits

- **Friday Night Funkin'** is made by [The Funkin' Crew](https://github.com/FunkinCrew):
  ninjamuffin99 (programming), PhantomArcade (animation), evilsk8r (art),
  Kawai Sprite (music) and the many contributors to the
  [Funkin' repository](https://github.com/FunkinCrew/Funkin/graphs/contributors).
  The game logic here is a translation of their code. All credit for the game's
  design belongs to them.
- **Psych Engine** by [Shadow Mario](https://github.com/ShadowMario/FNF-PsychEngine)
  and its contributors: the Psych Engine HUD, the dialogue box and the Lua
  and HScript API converted Psych mods use are based on its code (Apache 2.0).
- **Codename Engine** by the [Codename Crew](https://github.com/CodenameCrew/CodenameEngine)
  and its contributors: the Codename mod converter and the Codename script
  layer follow its code (chart, character, stage and week formats, character
  and atlas placement, and its HScript API).
- **Forever Engine** by [Yoshubs (crowplexus)](https://github.com/CrowPlexus/Forever-Engine-Legacy)
  and its contributors: the Forever Engine HUD is based on its code.
- **Leather Engine** by [Leather128](https://github.com/Leather128/LeatherEngine)
  and its contributors: the Leather Engine HUD is based on its code.
- **Nightmare Vision** by the [NMV Team](https://github.com/NMVTeam/NightmareVision)
  and its contributors: Quant Notes follow its quant logic and colours
  (`NoteUtil.getQuant` and `quantDefaultColors`).
- **flixel-animate** by [MaybeMaru](https://github.com/MaybeMaru/flixel-animate):
  Adobe Animate texture atlases are drawn the way it draws them (the
  version the game pins), including `applyStageMatrix`.
- **GameBanana** ([gamebanana.com](https://gamebanana.com)) hosts the mods
  the launcher's mod browser lists, through its public API. Each mod belongs
  to its own authors, credited on its page.
- Built from upstream commit `94ee0f2a9386d80e445be39ee2ed4b4a630cfbac`
  (the 0.8.7 source). It is tested against the 0.8.6 release's assets.
- RM Engine is not affiliated with or endorsed by The Funkin' Crew Inc.
  Please support the original game.

## V-Slice compatibility

Roughly **85% of the game** is translated, judged by feature rather than line
count. The original has about 122,000 lines of Haxe; RM Engine is about 65,000
lines of Rust (about 12,000 of them the chart editor). Everything the player
sees is ported except a few corners listed in the table. The chart editor is
ported too; the original's other editors (animation, stage, character offsets
and the rest), mobile code and the Newgrounds integration are not, and count
as 0%. The game's own `.hxc` scripts aren't ported by hand: setup translates
them into Mixtape on your PC. All scripts run as Mixtape: V-Slice mods are
converted into RM Engine mods first, which translates their scripts the same
way (see *Mods*).

| Area | Ported | Notes |
|---|---|---|
| Chart loading, conductor, BPM / time-signature changes | 100% | All 2.x song data, variations and difficulties |
| Judgement, scoring, health, combo, ranks | 100% | PBOT1 curve and hit windows, hold bonuses and drop penalties |
| Notes, holds, strumlines, note styles (incl. pixel) | 100% | Note splashes and hold covers from the note style; bad and shit hits stay on screen half see-through and desaturated; the arrows fade in at the start, and a restart sends the notes away and back in |
| HUD: health bar, icons, score, popups, countdown | 100% | The score text spaced like the original's bitmap font; note-style offsets on ratings, combo numbers and countdown sprites; `onCountdownStep` / `onCountdownEnd` (cancellable); icon `bopEvery` / `bopAngle` tilt, tall icons, and the 9 key's old Boyfriend icon |
| Stages and characters | 100% | Drawn and animated, including Animate atlases. Stage and character scripts run as Mixtape (script-fetched characters, sprite groups and `recycle`, skewed sprites, backdrops, trails, flickers, `FlxText` and lip-sync sprites inside atlases included), with `onGameOver`, internal charts such as Stress's `picospeaker`, and the suffixes the player's script picks for the game over and pause music |
| Song events (camera focus, zoom, bops, animations) | 100% | All the base game's events (`FocusCamera`, `ZoomCamera`, `SetCameraBop`, `PlayAnimation`, `ScrollSpeed`, `SetHealthIcon`, `SetTargetBopSpeed`), with the original's rules: scripts see `onSongEvent` first and can cancel it, a scripted event of the same id replaces the built-in one and hears every script event, events over a second late are dropped unless they set `processOldEvents`, an unknown ease does nothing, and a forced `PlayAnimation` brings a muted Boyfriend's voice back for that animation |
| Pause menu | ~90% | Resume, restart, change difficulty, practice mode, offset hotkeys; the cutscene, dialogue and chart-editor playtest pause menus |
| Options (preferences, controls, lag adjustment, clear save) | 100% | Plus Middlescroll, Hide Opponent Notes, Ghost Tapping, and the Psych Engine, Leather Engine and Forever Engine HUDs (all off by default; only one HUD at a time), and Note Splashes and Antialiasing toggles (on by default). Gamepads work everywhere, with the original's default buttons, and Controls gets the Keyboard / Gamepad bar when one is connected |
| Title screen, main menu | 100% | Hue shift on Left / Right, the cheat code, the Y-key window wiggle, and the attract trailers after 37.5 s (hold any key to skip); the main menu's version watermark and exit timing. Merch opens the store page |
| Freeplay | 100% | Song list (the levels' songs, week by week), difficulties with their dots, previews and DJ, for Boyfriend and Pico (with Pico's DJ, card and style), album art, difficulty stars and OST names, saved scores, clear percentages and rank badges (perfect gold sparkles), the letter sort (Q / E) and favourites (F, saved in `save.json`), the NEW badge from song scripts' `isSongNew`, the instrumental picker for songs with alternate instrumentals, held Up / Down and the mouse wheel, the DJ's AFK and TV animations, fist pump and new-unlock animations, the rank animation after a better result, the slide to and from character select, the DJ's own script (`freeplayDJ.scriptClass`: Boyfriend's TV channel-surfing and its sounds), the backing cards run from their scripts (`BackingCard`: Boyfriend's scrolling texts, Pico's weapon loops, and each card's confirm animation) and the freeplay script events for modules, the card and the DJ |
| Character select | 100% | Opened with Tab in freeplay: the grid, locks, both characters and their partners, Nene's speaker visualizer, cursors and sounds. The first visit plays the lights video, then each newly unlocked character's lock opens (remembered in `save.json`). The nametag's mosaic on switching, and the music winding down in pitch on confirm (and back up on deselect) |
| Transitions (fade, sticker transition) | 100% | flixel's `TransitionFade` wipe (out and in, the region's size and direction) on every state switch that has one, with the original's skips (freeplay, pause, game over, stickers); camera fades into songs and the attract video; the sticker transition; the rank-up fade; `CharacterUnlockState` after a week that unlocks a character |
| Game over screen | 100% | `GameOverSubState` with the player's script doing its part: death animations (Pico's can explosion in 2hot and the 1-in-4096 fakeout included), Nene's knife toss, camera, music and quotes from `getDeathQuote`, `startDeathMusic` / `playDeathQuote` / `mustNotExit`, the pre-transition delay, retry |
| Results screen | ~80% | The full results screen: score, tallies and clear percentage counting up, the rank and its music, and the player character's rank animations (scripted ones included); new highscores are saved |
| Credits | 100% | The base game builds its credits into `Funkin.exe`; setup recovers them from your own copy into `data/credits.json` (a download gets the same file from the repository). Consolas on Windows, Courier New (or the system's monospace font) on Linux |
| Mods (V-Slice / Polymod) | ~70% | Mods in the `mods` folder are layered over the assets in a load order you set in the launcher or the mods menu, with Polymod's JSON patches. V-Slice mods are converted into RM Engine mods first (their `.hxc` scripts translated to Mixtape), in the launcher or the mods menu. Many engine APIs are bound (tested with Indie Cross, Super Shaggy's Mix-Up, !Shaggy with the multikey addon, QT Rewired and Sonic Jam); mods that call ones that aren't yet log a warning for that call and carry on. Psych Engine mods can be converted (see *Mods*) |
| Chart editor | ~95% | V-Slice's chart editor with its menus, toolboxes and dialogs, playback, playtesting, `.fnfc` / JSON saving and the Legacy, osu!mania and StepMania importers. Opened from the debug menu or with 7 in a song. A friendlier **character editor** of our own (debug menu) makes and edits V-Slice character JSON; see below. The other editors aren't ported |
| Story mode | 100% | The story menu, and each week played through in order with its cutscenes. Difficulties are the ones every song of the week has; Home / End jump to the first / last week and the mouse wheel scrolls; props hold their first frame until the beat; a week without props keeps the last ones. Each song keeps its own score as well as the week's; the next song picks the variation with the week's difficulty and starts with the camera where the last one left it; Eggnog ends with the lights going out. Botplay and practice runs don't save a week score |
| Dialogue, cutscenes, videos | 100% | Dialogue (with its own pause menu: Skip / Restart Dialogue), scripted in-engine cutscenes (skippable with the cutscene key) and every base-game video (H.264, HEVC and VP9, in MP4 or MKV) play. Spaghetti is cut from RM Engine |
| Script shaders | ~70% | The game's GLSL (and mods') is translated at runtime: `FlxRuntimeShader` and script classes extending it, `AdjustColorShader`, `DropShadowShader`, `RuntimeRainShader`, `SserafimShader`, `GaussianBlurShader`, `WiggleEffectRuntime`, `OverlayBlend`, `TextureSwap`, on sprites (`sprite.shader`) and as filters on camGame, camHUD and the whole game (`camera.filters`, `FlxG.game.setFilters`). `BlurFilter` is inert |
| Sound tray, debug display, screenshots | ~80% | |

## Known issues

- **Not ported:** shader filters on script-made cameras. (`BlurFilter` stays
  inert: the base game creates one but never applies it.)
- **Scripts and mods:** some engine APIs are still missing, so a few stage
  effects and mod features don't happen (each logs a warning). Starting a
  song part-way in (`--start`) can confuse scripts that expect to have seen
  the beginning; play from the start when testing cutscenes.
- **Mod support is still in active development** (the mods menu says so
  too). Psych Engine mods run only after conversion. Their Lua and HScript
  scripts are translated to Mixtape and run, but many Psych functions and
  Haxe classes aren't bound yet, so mods that lean on scripts can play
  plainly, place things wrongly or miss effects (each missing call logs a
  warning). Known gaps: split-screen cameras (`FlxG.cameras.add` of a camera
  that redraws the stage, as VS Tabi's Genocide does), `FlxVideo`, and
  shader filters on script-made cameras. Characters and props are placed by
  converting Psych's positions; some may sit a little off.
- **Sonic Jam:** the ending credits' text doesn't show, and the intro screen
  and its main-menu pieces aren't done.
- **Recently added and only lightly tested:** the chart editor's file
  browsing and dropping, imports and playtest options; the launcher; the
  Psych converter; the Leather and Forever Engine HUDs; the Linux build; and
  gamepads (tested through the game's own input path, not yet with a
  physical controller).
- Linux: built on Ubuntu 26.04 (WSL) and only lightly tested.

## What's new in 0.6.0

- **New: an example mod ships with the game, "RM Engine Showcase"** (in the
  `mods` folder, off until you turn it on in the launcher or the mods menu).
  It's a story week of Daddy Dearest's three Erect songs on Nightmare, with
  Mixtape scripts that show what a mod can do: modcharts (arrows that drop
  in, sway, orbit, split across the screen, circle the middle, swap sides),
  notes that follow them, per-note spin and fade-in, a camera shader with
  chromatic aberration, CRT, waves, hue, invert, greyscale and pixelation
  (kicked on every beat in Dadbattle, harder as the song goes),
  particle sprites fired from note hits, big beat-synced text, character
  tints, HUD barrel rolls and beat slams. A caption names each effect and the
  hook behind it. The scripts are in `scripts/songs/` and commented to be
  copied. Performance Mode turns its shaders off, like every script shader. It uses the game's own songs and art, so it adds no assets. The
  launcher's Update button replaces only the game's exe, so an updated
  install doesn't get it: take it from the full release download.
- Mod makers: a week (`data/levels/<id>.json`) can list its own
  `"difficulties"` for story mode, such as `["nightmare"]` for Erect songs
  (V-Slice offers only easy, normal and hard there); the story menu shows
  their art. A week with no `"titleAsset"` shows its name as text in the
  list. A mod whose
  `_polymod_meta.json` has `"rm_engine_off_by_default": true` starts switched
  off; after that the player's choice stands. A strumline's
  `notesFollowStrums = true` makes its notes, trails, covers and splashes
  follow arrows that scripts move.
- **New: Options > NOTE SKIN**, a take on Psych Engine's note skin option and
  note colour menu, driven by the keyboard. Everything is greyed out until
  **Override Skin** is on; then your skin replaces the one a song or its mod
  picks. Pick from Psych Engine's skins (Default, Future, Chip), Psych-style
  sheets in your enabled mods (`images/noteSkins/`), or any note style of the
  game or a mod. Skins drawn for Psych's RGB shader take your colours (body,
  highlight and outline per direction: hue, saturation, brightness, hex,
  Ctrl+C / Ctrl+V, R / Shift+R to reset); other skins keep their own, and the
  colour rows grey out. **Pixel Songs** chooses whether pixel songs keep
  their pixel notes.
- Psych Engine's Future and Chip note skins are now part of the first-boot
  download (about 0.75 MB more). An install set up before this gets them by
  running the first-boot download again (`RMEngine reset`, then launch).
- **Psych and Codename note sheets are read as they are.** A converted mod's
  note skin (and your own) is no longer baked into new images: the engine
  reads the mod's own sheet, draws holds the Psych way (the piece stretched
  along the trail, the end at its own size, centred on the note), and colours
  RGB sheets as they load. This fixes misaligned and seamed hold trails, and
  holds that came out white on sheets whose directions share one hold piece.
  Mods converted before this keep their old style until converted again.
- **New options:** Video Cutscenes (Gameplay; off skips every video
  cutscene), Performance Mode (Display; turns off script, stage and camera
  shaders and tells scripts to use low quality), and Note Splash Opacity
  (RM Engine).
- Restarting a song keeps its music and graphics loaded instead of loading
  them again; leaving a song frees them.
- **New: updates from the launcher.** When a newer RM Engine release is on
  GitHub, the launcher says so under the version, with **Update** and
  **What's new**. Update downloads the release for your system, swaps in the
  new game binary (nothing else in the folder is touched), then **Restart
  now** opens it.
- **New in the mod browser:** a columns button (1 to 4 cards per row) and a
  box to hide mods by words in their name or category (for example `psych
  online`; separate words with commas). Both are remembered.

- **New: each mod keeps its own save files** (issue #14). What a mod's
  scripts save (V-Slice and Codename `FlxSave`, `FlxG.save`, and Psych's
  `initSaveData` / `flushSaveData`) is now written to disk, so seen
  dialogue, unlocks and the like stay after the game closes. Each mod gets
  its own folder in `mod-saves` in the data folder, one file per save:
  `mod-saves/<mod>/<path>/<name>.json`. Saves are also written once more when
  the game closes. Erase saved data removes the `mod-saves` folder too.
  Psych saves made before this, kept with the mods' options, are still read.

- **Fixes for V.S. Whitty X-PANSION** (issue #14). Lo-Fight, Overhead and
  Ballistic now play their story dialogue from start to finish and into the
  song (checked in story mode, Pico mixes included):
  - Whitty's mouth keeps moving while his line types out. Scripts setting
    `animation.curAnim.looped` were ignored, so the talk animation played
    once and stopped. `curAnim.looped` and `curAnim.paused` now work.
  - Overhead hides the arrows and brings them in pair by pair as the mod
    intends: `Strumline.getByIndex` / `getByDirection` now return that
    lane's arrow.
  - The shaking dialogue text no longer errors: a script calling an ease it
    keeps as a value works (`FlxEase.expoOut(t)` and the like).
  - `Save.instance.isSongFavorited` works, so Ballistic picks its "stairs"
    chart when the song is a favourite in freeplay, as in the mod.
  - **The Pico mixes:**
    - Pico's notes no longer go missing in Overhead's Pico mix. A strumline a
      script makes used to stand for the player's side from the start, so the
      mod's modchart strumline overwrote Pico's notes. It now changes nothing
      until the script hands it to `playerStrumline` / `opponentStrumline`.
    - Overhead's modchart moves and squashes the arrows as the mod intends.
      `PlayState.isGameOverState` was missing, so the song's per-step script
      (the modchart, the rage meter, idle changes) never ran.
      `strumlineScale` now scales the arrows and notes, and a strumline's
      `zIndex` and `onNoteIncoming` are there.
    - The rage meter shows, its fill cropped as the song sets it: a sprite's
      `clipRect` (`FlxRect`) now works and can be tweened. A group's
      `cameras` now applies to its sprites.
    - Nene's speaker bars move with the music. Her script swaps her atlas's
      bar symbols for frames it picks from the music's spectrum, using
      flixel-animate internals; RM Engine has stand-ins for those
      (`Timeline`, `Layer`, `Frame`, `AtlasInstance`, `RenderTexture`), plus
      `SpectralAnalyzer`, `FlxMatrix` and `IntTools.clamp`. Character
      scripts' own `draw()` now runs every frame.
    - Ballistic's Pico mix no longer shows in freeplay. The mod ships it as a
      locked teaser (an empty chart and 48 seconds of music), so it only sat
      there doing nothing. Freeplay now leaves out any mix with no notes in
      any difficulty and no events.
- **Converted Psych mods** (found in Funkin' for Hire's Sonuva):
  - Psych's "Alt Idle Animation" event works, so Mario keeps his knife idle
    after pulling it out. Notes Psych marks "Alt Animation" (or in an alt
    section) now sing the `-alt` animations, so he keeps it while singing too.
    Mods converted earlier pick this up without converting again.
  - When a script moves the character the camera is on, the camera follows,
    as in Psych. In Sonuva's ending the camera now goes down to Mario in the
    spike pit for the second part, instead of staying on Sonic.
  - A Lua script's `triggerEvent` runs Psych's built-in events, as the
    chart's do: Change Character (loaded on the spot), Add Camera Zoom, Play
    Animation, Hey!, Screen Shake, Alt Idle Animation and the rest. Before,
    only Play Animation and Hey! did anything. In Kerosentinis, Samus now
    turns into Soniqua at the scene change, and the mod's camera-boom script
    bumps the camera.
  - A character a script resizes (`scaleObject`) and then moves lands where
    Psych puts it, and the camera aims where Psych's does. Checked side by
    side with Psych 1.0.4 on a grid: in Kerosentinis's second area Mother
    Brain now sits inside his tank in the bed, instead of sunk behind the goo.
  - A character a script moves after a Change Character, like Kerosentinis's
    Soniqua, stands where Psych puts it. The converter guesses a character's
    slot, and a character swapped into another slot was off by the difference.
    New conversions record it (`psychShift`); older ones work it out.
- **The launcher looks like the game's menus**: the main menu's yellow
  background (purple in the mod browser), the Friday Night Funkin' logo
  bumping to the menu music's beat, the game's bold font for headings and its
  VCR font for text, and black-bordered boxes with buttons in the note
  arrows' colours. An enabled mod that replaces the game's logo or menu
  background restyles the launcher too. The first-install screen keeps the RM
  Engine logo.

## What's new in 0.5.4c

Fixes for GitHub issues [#3](https://github.com/ToanDCPS2/Rusted-Mic/issues/3), [#5](https://github.com/ToanDCPS2/Rusted-Mic/issues/5)–[#9](https://github.com/ToanDCPS2/Rusted-Mic/issues/9) and [#12](https://github.com/ToanDCPS2/Rusted-Mic/issues/12)–[#14](https://github.com/ToanDCPS2/Rusted-Mic/issues/14), much more of Codename Engine mods' scripting, custom note skins in converted mods, Quant Notes, and performance fixes.

- **New: Installed tab in the mod browser.** It lists the mods installed
  from GameBanana, newest first, and can be searched. An installed mod's
  details now have an **Uninstall** button (click it twice to confirm).
- Every button that removes a mod now says **Uninstall** instead of Delete
  (the launcher's mod list and the in-game mods menu).
- **New: Quant Notes** (Options > RM Engine, off by default). Notes are
  coloured by where they fall in the measure (4ths, 8ths, 12ths, 16ths, ...)
  with [Nightmare Vision](https://github.com/NMVTeam/NightmareVision)'s
  quant logic and colours, drawn from Psych Engine's RGB note sheet (already
  part of the first-time download); hold trails take their note's colour.
  Pixel note styles keep their own notes.
- **Fix:** Ugh Erect's rim light no longer lights up Boyfriend's mouth. An
  Animate atlas character under a stage's rim-light shader is now flattened
  first, so only the character's outline catches the light, not the edge of
  every separate piece (mouth, arms, ...).
- **Fix:** restarting a song skips its intro video and goes straight to the
  song (Restart Song, a retry, changing difficulty).
- **Fix (V-Slice converter):** `#if NAME || (...) #end` inside an expression
  now reads as Haxe does (the condition is `NAME` alone), so scripts with
  inline touch-control checks translate (V.S. Whitty X-PANSION's dialogue
  and bonus-week menu). A script assigning a capitalised name it never
  declared (`TEMPpauseButton = ...`, allowed in HScript) now gets that
  variable instead of failing to compile (SMB Funk Mix's pause menu). The
  conversion report now says why a script didn't compile.
- **Fix:** a Psych mod character still drawn with Psych's old base-game
  sheet (`Pico_FNF_assetss`, `tankmanCaptain`, `BOYFRIEND`, ...), which the
  current game doesn't have, is now played by the base game's own Pico,
  Tankman, Boyfriend and so on instead of falling back to Boyfriend.
- **Fix: Psych mods zooming the camera out forever.** Event values reach
  Lua scripts as text, so a script doing `setProperty('defaultCamZoom',
  value1)` (Funkin' for Hire's "Set Cam Zoom", and many mods' like it) set
  the zoom to `"0.9"`, which counted as 0: the camera eased toward zoom 0
  until the stage vanished. Text numbers are now read as numbers there, as
  Haxe does, for `defaultCamZoom`, `camGame.zoom`, `cameraSpeed`,
  `camZoomingDecay` and `health`.
- **Codename Engine mods: much more of their scripting runs.**
  - **Event scripts** (`data/events/*.hx`, and `.pack` events) run in the
    songs whose charts use that event, with `onEvent` / `onPostEvent`
    (a cancel stops the event for every script). Codename's own
    **Camera Flash** and **HScript Call** events now work, and a chart's
    "Change Character" maps onto the engine's character change.
  - **Global scripts** (`data/global.hx`, `data/globals/`) run in every song
    of the mod.
  - **Note-type scripts** (`data/notes/*.hx`) run in the songs that use the
    note type: `cancelAnim()`, a changed `healthGain` and a cancelled miss
    reach the engine.
  - **`importScript`** brings in `data/scripts/*` scripts, and scripts can
    call each other's public functions.
  - More of Codename's PlayState for scripts: `misses`, `combo`,
    `accuracy`, `curRating`, `inst`, `vocals`, `startingSong`,
    `eventsTween`, `disableScript()`, `FlxStringUtil`, `FlxAxes`,
    `FlxTweenType`, `CoolUtil.flxeaseFromString`, `FlxBar`, `FlxBackdrop`,
    `FlxPoint` and stand-ins for `comboGroup`, `PauseSubState` and
    `GameOverSubstate` (custom menus still don't open).
  - `camFollow` nudges last one frame, as in Codename (Bully's camera no
    longer drifts off into the dark).
  - Shader values set as fields (`shader.sat = 1`) set the uniform, and
    `new FunkinShader(code)` takes the code itself.
  - An extra strum line standing in the girlfriend's spot (a duet partner)
    has its notes sung by that character, instead of being left out.
  - Stage props keep their blend mode (`add`, `multiply`, `screen`,
    `subtract`).
- **Fix:** a shader whose global variable is set from the texture
  coordinate (`vec2 fragCoord = openfl_TextureCoordv * ...;`, as in many
  VHS and CRT shaders) no longer fills the screen with one colour.
- Scripts' `camHUD.zoom` now sets the HUD's zoom (it settles back to it
  after a bop), and `FlxG.scaleMode.scale` reads 1.
- **Fix (Psych):** `isCameraOnForcedPos` works: while it's on, the chart's
  camera moves are held (Darnell (Peter Mix)'s Middle Focus). `songMisses`
  and `combo` read the song's real counts.
- **Custom note skins in converted mods.**
  - **Psych:** a song's `arrowSkin`, or the mod's own replacement for the
    default note sheet, becomes the song's note style. Psych 0.7+ sheets
    are coloured with Psych's default note colours, unless the song turns
    the RGB colouring off.
  - **Codename:** the mod's `game/notes/default` sheet, and sheets that
    scripts set in `onNoteCreation` / `onStrumCreation`, become the songs'
    note styles.
  - **V-Slice:** a note kind's `noteStyleId` draws its notes in that style,
    and a script can give a single note its own art (`note.frames = ...`
    with `animation.addByPrefix` / `play`, as in Indie Cross's bone notes).
  - The receptors sit where Psych and Codename put them, right under the
    notes. Mods converted before this need converting again.
- **Codename custom health bars:** the mod's `game/healthBar` image replaces
  the bar, `setGraphicSize` / `updateHitbox` on the bar and its frame work as
  in Flixel, a frame added above the bar is drawn over it, and the icons
  follow a resized bar. Codename scripts that define their own classes now
  run, and a script function that uses something unsupported is switched
  off on its own instead of the whole script.
- **Fix: a sheet listing the same frame name twice** (LittleBigPlanet's
  Boyfriend) no longer mixes two poses in one animation; the first one
  wins, as in Flixel.
- **Fix (performance): Psych sprites piling up.** A Lua script that remakes
  the same sprite tag every frame (Vs BorraBodrio's health bar) now replaces
  the old sprite, as Psych does, instead of stacking a new one each frame;
  the frame rate no longer sinks over the song.
- **Fix (performance): V-Slice scripts reading `currentChart`.** It rebuilt
  every note of the chart on each read; scripts reading it every frame
  (Indie Cross) cost about 5 ms a frame. It's built once now (Indie Cross's
  Sansational went from ~190 to ~1200 FPS here).
- `RUSTED_MIC_FRAMETIME=1` logs how long gameplay updates, scripts and
  frames take, every 5 seconds.
- **Codename stage `skew`, `zoomFactor` and `flipY`** are converted: skewed
  props (Bully's window shadows, Darnell Peter's) lean as in Codename, and a
  prop with a zoom factor zooms less (or not at all) with the camera. Mods
  converted before this need converting again.
- **V-Slice: Whitty X-PANSION's dialogue works.** Scripts get
  `FunkinTypeText` (typed text with its sounds and callbacks), `FlxSave`
  (kept for the session, not written to disk yet), `IntervalShake`, Haxe's
  `List`, `SortUtil.defaultsThenAlphabetically`, `ModStore.stores` and
  `Function.bind`. Text a script adds to the stage is drawn in the world
  (in its speech bubble), word-wrapped to its width, and a script font can
  be named as Flixel takes it (`"PhantomMuff 1.5"`). An FlxText colour's
  alpha is ignored, as in Flixel.
- **Fix: Enter paused the game during a script's dialogue.** While a script
  has `isInCutscene` set, the advance keys go to the cutscene; Escape still
  pauses.
- **V-Slice: SMB Funk Mix's HUD and pause screen.** A script's `onPause`
  that cancels and opens its own substate replaces the pause menu.
  `Countdown.pauseCountdown()` / `resumeCountdown()`, `FlxMath.wrap()` and
  `FlxG.stage.window` (read-only; scripts can't move or resize the window)
  are available. In Haxe-style scripts a Bool in arithmetic counts as 0 or 1
  (`(h - 60) * !down`), and `+` with an array or object writes both out.

## What's new in 0.5.4b

Additions and fixes on top of 0.5.4.

- **Delete mods:** the in-game mods menu (**Del**, or the "Delete this mod"
  button in a mod's details) and the launcher (a **Delete** button on each
  mod's row) delete a mod's folder, after asking. It's removed for good
  and dropped from the mod list; scores and settings are kept.
- **First boot:** a new player (no saved settings) goes through the offset
  calibration after the title screen, before the main menu. It can't be
  skipped; when it's done the main menu opens. Existing saves aren't asked.
- **Codename mods from the mod browser** are converted as they install
  (like Psych mods), and the downloaded original is removed.
- **Fix:** a texture atlas animation that names the atlas' own symbol
  (Barnacle Funkin's girlfriend, `gf idle`) plays its main timeline; she
  stood still and a little out of place.

## What's new in 0.5.4

An **experimental** pre-release: RM Engine can now convert and play
**Codename Engine** mods. Codename support is new and only tested on a
handful of mods, so expect script-heavy mods to look wrong in places.

### Codename Engine mods

- **Converter:** a Codename mod (a folder with `data/characters/*.xml`,
  `data/stages/*.xml` or `songs/<song>/charts/`) shows as CODENAME in the
  mods menu and launcher and converts like a Psych mod (**C**, or
  `RMEngine convert <folder>`). It writes `<Mod> (RM Engine)` with
  `conversion-report.txt`. Converted:
  - **Songs:** charts (format 1.6), every difficulty, multiple strum lines,
    per-strum-line positions and scroll speed, and events with a base-game
    equivalent (camera moves, BPM changes, alt animations, and more).
  - **Characters:** XML characters, Sparrow sheets and **Adobe Animate
    texture atlases** (including Better Texture Atlas exports), placed and
    offset the way Codename does it (atlas animations play by symbol).
  - **Stages:** XML stages, with sprites, solids, boxes, ratios, zoom and
    character positions; stage names are matched whatever their case.
  - **Story weeks:** week XMLs, their difficulty lists, week title images and
    story-menu characters (the mod's own `data/weeks/characters/*.xml`, or the
    base game's).
  - **Icons:** health icons in both Codename layouts (`icons/<name>.png` and
    `icons/<name>/icon.png`, with its pixel-art setting), plus freeplay pixel
    icons made from them, as for Psych mods.
  - **Menu replacements:** title logo, title girlfriend, "Press Enter" text,
    intro text, menu backgrounds, main menu buttons and menu music (with its
    `.ini` BPM). Custom scripted menus (`data/states`) aren't supported.
- **Scripts:** Codename HScript (`.hx`) is translated to Mixtape and runs, on
  a Codename layer (`CodenameScript.tape`) that is only active in a
  converted Codename song or stage, so V-Slice and Psych mods are untouched.
  Covered: song scripts, stage scripts, the mod's `data/global.hx` defaults,
  the script callbacks (`create`, `update`, `beatHit`, `onCameraMove`, note
  hits and the rest), the camera (follow point, zoom, `followLerp`, angle,
  `focusOn`, shaders), extra cameras and sprites, tweens, `FlxColor`,
  `Conductor`, `Options`, `CoolUtil` and `Paths`. A script that uses
  something the layer doesn't have yet stays off rather than half-running;
  the report lists what it needs.
- **Mod browser:** a **Codename** tab lists GameBanana's Codename mods; they
  install into the mods folder ready to convert.

### Fixes

- Story mode: a week with no "normal" chart (only "hard", say) no longer
  hangs on a black screen. The menu picks a difficulty the week has, and a
  song that fails to start returns you to the menu (story or freeplay).
  `RMEngine play <song>` also picks a difficulty the song has.
- Texture atlases whose transforms are stored as `"Matrix"` lists drew as
  nothing; they draw now.
- Psych HScript: a one-line function whose body is an `if` block no longer
  swallows the function after it.
- Shaders that paste Flixel's header instead of `#pragma header` compile.
- Mixtape: `a | b` on two booleans works.

## What's new in 0.5.1b

A quick fix on top of 0.5.1.

- **Fix:** Ctrl+V pastes into the mod browser's GameBanana link box and
  search box on Windows (it only worked where the keyboard sent a control
  character), and Ctrl+Backspace erases a word there.

## What's new in 0.5.1

A pre-release of fixes and small additions on top of 0.5.0, including
everything reported in [issue #2](https://github.com/ToanDCPS2/Rusted-Mic/issues/2).

- **Options > Strumline Position** (first on the options list): move the
  strum lines, and the notes that travel to them, for each HUD separately
  (Base Game, Psych, Leather, Forever). Move the player's, the opponent's or
  both at once, as a whole or one note at a time, with a live preview.
  Left/Right changes an offset 1 px at a time (10 px with Shift); there are
  resets for the selection and for the whole HUD.
- **Fixes from issue #2:**
  - "Restart Song" no longer plays a second of the song before restarting.
  - Pico's bullet casings slow down and stop, as in the original, instead
    of rolling off to the right (sprites now support `drag`,
    `angularVelocity`, `angularDrag` and `frame.offset`).
  - Forever Engine HUD: the rating sits where Forever puts it, lined up
    with the combo number.
  - Discord Rich Presence is removed.
  - The Freeplay DJ no longer goes into his AFK and TV animations right
    away: the easter egg waits a minute and the cartoon two, as in the
    original.
  - Ugh / Tankman Erect: the sniper and the guy on the stool stand where
    they should. Animate atlases with `applyStageMatrix` now get the stage
    matrix after their scale, as the game's flixel-animate does.
- **Fix: Psych mods broke the base game's songs.** A converted Psych mod's
  `scripts/` folder ran in every song, so a mod's camera or HUD script
  (KILLSHOT's camera mover, for one) took over Bopeebo, Ugh and the rest.
  As in Psych, those scripts now run only in the mod's own songs, unless
  its `pack.json` set `runsGlobally` (mods converted from now on remember
  that; earlier conversions count as not global).
- **Open a mod from its link:** the launcher's mod browser has a
  **GameBanana link** box under the list. Paste a mod's page link
  (`gamebanana.com/mods/123456`, with or without `https://`, or just the
  number) and press Enter or Open to go straight to its details. A link
  pasted into the search box works too. Links to other kinds of GameBanana
  pages, or to a mod for another game, say why they can't be used.
- **Favourites:** a **Favourite** button in a mod's details keeps it in a
  new **Favourites** tab (searchable, with a gold edge on favourite cards
  everywhere). Favourites are saved in `gamebanana_favourites.json` in the
  data folder (Erase saved data removes it).

## What's new in 0.5.0

A pre-release. Everything below is new since 0.4.0. The biggest changes are
**Psych Engine scripts running** (Lua and HScript, translated to Mixtape), a
**GameBanana mod browser** in the launcher, **character and stage
editors**, the
**Mixtape** scripting language replacing HScript everywhere, one-download
setup, and the Note Highway and Drum Mode play styles.

### Fixes

- **Crash on startup on some Windows PCs**
  ([issue #1](https://github.com/ToanDCPS2/Rusted-Mic/issues/1)): when a
  `dxcompiler.dll` was on the PATH without its `dxil.dll`, Direct3D 12 lost
  the device and the game closed at once. RM Engine now compiles its shaders
  with FXC, which ships with Windows (`WGPU_DX12_COMPILER` overrides), and if
  Direct3D 12 still can't open a device it falls back to the other backends.

### Psych Engine scripts

- Converted Psych mods keep their scripts. Each **Lua** script is translated
  to Mixtape (`scripts/psych/…`) and runs over `PsychLua`, the engine's
  implementation of Psych's Lua API (0.6, 0.7 and 1.0 forms): sprites, text,
  tweens, timers, cameras, properties and classes, characters, notes and
  strumlines, events, sounds, shaders, custom substates and more.
- **HScript** `.hx` scripts are translated too, with stand-ins for Psych's
  Haxe classes (`FlxAnimate` Animate atlases included).
- Lua's **`runHaxeCode`** works: the code is translated the first time it
  runs and kept for later calls, with `varsToBring`, `runHaxeFunction`, and
  Lua functions made in HScript (`createGlobalCallback`, `createCallback`).
- Custom events and note types handled by scripts run, the mod's
  `data/settings.json` options appear on the options screen's MODS page,
  and Psych's dialogue boxes play.
- `conversion-report.txt` lists, per script, the functions it uses that
  RM Engine doesn't have yet.

### GameBanana mod browser

- A **Mod browser** tab in the launcher lists GameBanana's Psych Engine and
  V-Slice mod sections, searchable, with a details pop-up (screenshots,
  description, credits, files and an "Open on GameBanana" button).
- **Install** downloads the mod, unpacks it safely (programs are left out;
  nothing from a download is run), finds the mod folders, converts them into
  RM Engine mods and moves them into the mods folder.

### Character editor

A character editor of our own, in the spirit of Psych Engine's but aimed at
beginners. Open it from the **debug menu** (`` ` `` on the main menu, then
CHARACTER EDITOR). It reads and writes V-Slice character JSON
(`data/characters/<id>.json`).

- **Start screen:** recent characters (newest first), New Character, open
  any character from the game or a mod (with a search box), or import a
  Psych Engine character JSON (it goes through the Psych converter, and its
  sprite sheet comes along). Character JSON files can be dropped on the
  window.
- **Live preview:** the character on the main stage, in the opponent's,
  player's or girlfriend's spot. A faded ghost of the idle pose, the camera
  focus point (drag it to move it), zoom and pan, and a playbar that steps
  through an animation frame by frame.
- **Animations:** add, copy, rename, delete and reorder them. The prefix
  comes from a list read from the sprite sheet (Sparrow XML, packer TXT or
  an Animate atlas); frame indices, speed, loop, flips and offsets (drag the
  character, use the arrow keys or type them in). "Add the usual animations
  that are missing" fills in idle and the four sing poses with a guessed
  prefix.
- **Character fields** with a hint on each: name, image (Sparrow,
  multi-Sparrow, packer or Animate atlas, with a Browse button), scale, flip,
  antialiasing, position, sing time, dance every, the starting animation,
  camera offsets, the health icon (with a preview) and the game over
  fields. Fields the editor doesn't know are kept as they are.
- **Friendly behaviour:** undo / redo, a prompt before losing unsaved
  changes, an autosave every 20 seconds with recovery on the next start,
  plain-language problem messages, keyboard shortcuts with a cheat sheet
  (F1), and mouse support throughout. Save into a mod (or a new mod it
  makes for you, sprite sheet included) or into a chosen folder.
- **Test in a song:** plays a song of your choice with the character in the
  slot you picked, optionally with botplay. Pausing gives "Return to
  Character Editor".
- Opening and saving a base-game character without changes writes the same
  data back (a test checks every base-game character). The editor plays the
  chart editor's theme music, and follows its theme music setting.

### Stage editor

- A **stage editor** (debug menu → STAGE EDITOR): open any stage, then
  select, drag, add colour boxes and images, change layers, delete and
  undo, preview the characters' places "as in game", and save the stage JSON
  into a mod. Stage JSON round-trips, keeping keys it doesn't know.

### Mods

- **Mod options:** options a V-Slice mod adds to the options screen
  (`createPrefItemCheckbox` / `Number` / `Percentage` / `Enum`) appear in
  that mod's own category under MODS.
- The mods menu shows a line saying mod support is still in active
  development.


### Setup, scripting and play styles

- **One download to play.** First-run setup can download the game's files
  itself: it shows The Funkin' Crew's licence, and once you agree it fetches
  the 0.8.6 release's files from their public GitHub repository (about
  800 MB; checked against the repository's checksums, eight at a time) and
  packs them. Closing it halfway is fine: the next start picks up where it
  stopped. Psych Engine's dialogue box files come with it, from its
  repository. (Setup no longer offers to use a copy of the game you already
  have.) From the command line: `RMEngine setup --download`.
- **The game's scripts become Mixtape.** When setup packs the game's files
  (downloaded or from your copy), it translates each of the game's own
  `.hxc` scripts into a Mixtape `.tape` script and stores that in its place,
  at the same path, so the game loads it from where it loaded the original.
  The translation happens on your PC, from your files. The `.tape` files are
  plain text in the pack and run on Mixtape's own machine, joined to the
  engine API. A mod's `.tape` with the same name replaces the game's script.
  (A pack made before this keeps the game's `.hxc` scripts; they're
  translated when they load, and running setup again stores the translations.)
  There is no HScript interpreter any more: nothing runs `.hxc` directly.
- **Spaghetti is cut.** The LE SSERAFIM week isn't part of RM Engine: it's
  hidden from story mode and freeplay, won't load, and setup doesn't pack its
  files.

- **Note Highway** (Options → Preferences, and the launcher; off by
  default): notes come toward you down tilted 3D highways, like a
  guitar-game fretboard, drawn with the game's own note art. Notes and
  receptors stay upright and shrink toward a vanishing point; hold trails lie
  flat on the board and taper with it; far notes fade in near the horizon.
  Each board has rails, lane dividers and lines on every beat (brighter on
  each measure) that scroll with the notes; Strumline Background makes it
  more solid. Without Middlescroll the opponent and Boyfriend each get a
  board, side by side; with Middlescroll there's one board in the middle and
  the opponent's lanes stay at the sides as usual. It always plays in
  downscroll. Judgement is unchanged, since it works on song time, not
  screen position. Like the engine HUDs, it turns itself off for a song
  whose scripts move the strumlines, and for charts that aren't 4-key.
- **Angled Highway Notes** (a second option, available with Note Highway):
  the receptors and arrows lie tilted back on the highway with the board,
  their textures following the tilt, instead of facing you. Far-off arrows
  keep most of their height so they stay readable. Splashes and hold covers
  still stand up off the board.

- **Drum Mode** (Options → Preferences, and the launcher; off by default;
  can't be on with the Note Highway): taiko-style play on any 4-key chart,
  with the game's own art. Your notes scroll right to left along one lane
  near the top of the screen (the bottom in downscroll) into a hit target at
  the left. Down and Up are the drum's centre and hit the **red** notes;
  Left and Right are its rim and hit the **blue** ones, so either hand can
  take a note. The notes are the note style's red and blue arrows turned to
  point at the target. Notes from the chart's Up and Right lanes (the right
  hand's keys) wear a **white ring**, so you can still tell all four apart,
  though either key of a colour hits either kind. A Down + Up (or Left +
  Right) chord becomes one unringed **big note** that a single hit clears. Short holds become **drumrolls**:
  drum as fast as you like with any key while one runs, each hit worth 100
  points, with nothing lost for stopping. Holds two beats or longer become
  **balloons**: a gold-ringed note with a balloon tied on behind it, so you
  can see one coming. It waits at the target while the balloon inflates
  with each hit, under a counter of the hits left (one and a half per beat, 3 to 30); popping one
  is worth 1,000 more, and one left unpopped costs nothing. The target
  flashes red or blue with each hit, splashes play there, and a line marks
  each measure. Left of the target, a small **drum** of the four keys (rims
  on top, centres below, one hand each side) lights up with your presses.
  While the camera bops faster than once a measure the lane glows orange
  (**go-go time**). The opponent plays along on a thinner, fainter lane of
  its own beside yours (Hide Opponent Notes hides it). A press with nothing
  to hit isn't a miss. Judgement, scoring and health are FNF's. It turns
  itself off for songs whose scripts move the strumlines.
- **Song end → results:** the end of a song now leads into the results the
  way V-Slice's `zoomIntoResultsScreen` does: the camera stops bopping and
  drifts up past Girlfriend (Boyfriend on stages without her, or the
  opponent when the opponent is Girlfriend), while the HUD fades out and the
  screen fades to black over 0.6 s. It used to cut straight to the results.
  Songs in the middle of a week and chart editor playtests still go straight
  on, as in the original.

## What's new in 0.4.0

A pre-release. Everything below is new since 0.3.1. The biggest additions are
the **chart editor**, the **launcher**, a **Psych Engine mod converter**, two
more optional engine HUDs, a large accuracy pass against the V-Slice source,
and frame-rate work in the menus.

### Chart editor

V-Slice's chart editor, ported. Open it from the **debug menu** (`` ` `` on
the main menu, then CHART EDITOR) or press **7** during a song to edit that
song.

- **Editing:** place, select, drag and stretch notes, holds and events on a
  snapped grid. Undo and redo, cut / copy / paste, mirror and flip, select
  all. The note snap, the stacked-note threshold (stacked notes are marked in
  red) and a note preview minimap.
- **Playback:** the instrumental and vocals, with a metronome and hitsounds,
  volume and speed sliders, vocal waveforms and the downscroll view.
  Player and opponent previews sing along. The theme music toggle.
- **Songs:** switch difficulties and variations or add new ones (Add / Clone /
  Move / Remove Difficulty, Add Variation). Edit the metadata, BPM and time
  changes, offsets and the freeplay preview.
- **Events:** event fields come from the base game's events and from script
  events (`extends SongEvent`). The event toolbox previews the ease.
- **Files:** charts save and load as `.fnfc` or as chart and metadata JSON,
  and a saved chart reloads identically. FNF Legacy (pre-Weekend 1
  `<song>.json`), osu!mania (`.osu`) and StepMania (`.sm` / `.ssc`) charts
  import. Files can be dropped on the window. Autosave backups, with a
  prompt to restore the latest one.
- **Welcome dialog and wizards:** recent charts, Create New, Create From Song.
  The new-chart wizards upload the instrumental and vocals, fill in the song
  metadata, or start from a chart file.
- **Toolboxes:** the Offsets toolbox with per-track waveforms you drag to set
  offsets, mute / solo and volume. The Freeplay toolbox with a preview region
  you select on the waveform, and Test Preview. The character icon selector,
  the user guide's hotkey table and the About box.
- **Playtest:** play the chart in a song and return with 7. Options: show the
  results screen (an edited chart's score isn't saved), turn the song's
  script off, and play with the editor's volumes. Pausing a playtest opens
  the chart editor's own pause menu (Resume, Restart Song, Return to Chart
  Editor).
- **Look and feel:** the menus, toolboxes and dialogs follow V-Slice's HaxeUI
  layouts (`data/ui/chart-editor`) item for item. The window title shows the
  file and an asterisk for unsaved changes, and the mouse cursor changes
  over notes and handles as in V-Slice. The opponent's waveform stays put
  when its health icon bops.
- A new **Change Character** event (`ChangeCharacter`: a slot and a
  character id) swaps a character mid-song. The Psych converter uses it.

### Launcher

- A launcher opens after first-run setup and on every normal start, before
  the game. It lists your mods: switch each on or off, **All on** / **All
  off**, and change the **load order**. Psych Engine mods are marked, with a
  pointer to the in-game converter.
- Change the game's settings before playing (volume, mute, global offset and
  the preferences). Point at a setting to see what it does; long
  descriptions wrap.
- Buttons to open the mods folder and the data folder, and **Erase saved
  data** (with a confirmation): scores, unlocks and favourites, settings and
  controls, the mod list and the chart and character editors' preferences
  and backups go back to new. The game files and the mods themselves are kept.
- **Skip the launcher next time** turns it off. The in-game Mods menu turns
  it back on. Enter plays, Esc quits. `RUSTED_MIC_NO_LAUNCHER=1` skips it
  for one run.

### Psych Engine mod converter

Psych Engine mods still don't run directly, but they can now be turned into
V-Slice mods that do. In the Mods menu, pick a Psych mod (one with a
`pack.json`) and press **C** (or the Convert button). It makes a new mod
folder, `<Mod> (V-Slice)`, next to the original and offers to delete the
original afterwards. The new mod lists what was left out in
`conversion-report.txt`.

- **Songs:** charts for every difficulty, in both Psych chart layouts (the
  old `{"song": ...}` one with `mustHitSection`, and Psych 1.0's
  `psych_v1`), plus `events.json`. BPM changes, the instrumental and vocals
  (split player / opponent vocals included), and the metadata.
- **Notes:** alt-animation sections and the Alt Animation note type become
  `alt` notes. Other note types keep their names. Hurt Notes are left out:
  the converted chart has no way to say "avoid this note" yet.
- **Events with a base-game equivalent:** Hey! (BF's hey, GF's cheer), Play
  Animation, Change Scroll Speed, Set GF Speed (`SetTargetBopSpeed`), Camera
  Follow Pos (camera focus) and Change Character (the new `ChangeCharacter`
  event). Section camera focus becomes `FocusCamera` events. Events that
  need scripts are counted in the report.
- **Characters:** Psych `characters/<id>.json` become V-Slice character data,
  with their health icons and vocals. Psych places a character by its top-left
  and V-Slice by its feet; the converted stage moves each slot to make up
  for the difference, and a character's position, scale and hitbox go into
  its animation offsets, so characters stand where Psych puts them.
- **Stages:** Psych stage JSON, Psych 1.0's stage `objects`, and the layout
  of a Lua stage. A Lua stage is read, not run: the sprite calls in its main
  chunk, `onCreate` and `onCreatePost` become props, and an animation played
  in `onBeatHit` makes that prop bop.
- **Story mode and menus:** story weeks become levels with their difficulties,
  menu characters (Psych's built-in ones mapped to the base game's) and
  titles. Songs without a week still get a hidden level for freeplay. The
  title girlfriend and logo, main menu buttons and menu music the mod
  replaces carry over.
- **Icons:** freeplay pixel icons for converted characters that have none,
  made by pixelating the first frame of their health icon. The mod's
  `pack.png` becomes its icon.
- Scripts (Lua or HScript), custom events and custom note types aren't
  converted.

### HUD options

- The two Psych options (time bar, health bar) are now one **Psych Engine
  HUD**, checked against Psych Engine 1.0.4: its time bar (which moves the
  arrows to Psych's position), its health bar in the characters' colours,
  the score line, the BOTPLAY text, strum positions, the arrows' fade-in,
  the icon bop and placement, and rating popups.
- New **Leather Engine HUD:** its time bar with the song's name and time left,
  "Score ~ Misses ~ Accuracy ~ rank" under a health bar in the characters'
  colours, and a ratings count on the left.
- New **Forever Engine HUD:** "Score • Accuracy • Combo Breaks • Rank" under
  its health bar, the song title at the top, "[AUTOPLAY]", and Forever's arrow
  placement, fade-in and rating popups. Its top-right engine mark reads
  "RUSTED MIC v0.4.0".
- Only one engine HUD can be on; the others are greyed out in Options and the
  launcher. When a song's scripts draw their own health bar or move the
  strumlines, that part of the HUD stays off for the song, as before.

### Base game

- **Freeplay:** the letter sort (Q / E) and favourites (F), rank badges and
  the rank animation after a better result (with the DJ's fist pump),
  difficulty dots, the instrumental picker, the NEW badge (`isSongNew` in
  song scripts), album OST names, the DJ's AFK, TV and new-unlock
  animations, held Up / Down and the mouse wheel. The DJ's own script runs
  (Boyfriend's TV channel-surfing and its sounds), modules and the DJ get the
  freeplay script events, and the badges and hearts have their glow.
  Freeplay lists every difficulty the songs have, mods' included.
- **Backing cards** run from the game's own card scripts (and a mod's
  `BackingCard` scripts): Boyfriend's scrolling texts (`BGScrollingText`),
  Pico's weapon loops and each card's confirm animation.
- **Character select:** the nametag's mosaic on switching, and the music
  winding down in pitch on confirm (and back up on deselect).
- **Unlocks:** the playable characters' scripts decide who is unlocked
  (`isUnlocked`: Pico after beating Weekend 1). A week that unlocks one ends
  on the "You can now play as" screen (`CharacterUnlockState`). **Clear Save
  Data** now clears scores and progress too, so the new-character intro and
  the first character select visit play again.
- **Story mode:** matches V-Slice in the menu and across a week: Home / End
  jump to the first / last week, the mouse wheel scrolls, props hold their
  first frame until the beat, and a week without props keeps the last ones.
  Each song keeps its own score as well as the week's; the next song picks
  the variation with the week's difficulty and starts with the camera where
  the last one left it; Eggnog ends with the lights going out. Botplay and
  practice runs don't save a week score. Levels go through `Level` and level
  scripts (`getSongs`, `getTitle`, `getSongDisplayNames`, `isVisible`,
  `isUnlocked`, `getDifficulties`).
- **Song events** follow V-Slice's rules: scripts see `onSongEvent` first and
  can cancel it, a scripted event of the same id replaces the built-in one,
  events over a second late are dropped unless they set `processOldEvents`,
  an unknown ease does nothing, `SetTargetBopSpeed` is added, and a forced
  `PlayAnimation` brings a muted Boyfriend's voice back for that animation.
  A new Scroll Speed event finishes the last one first.
- **Weekend 1:** 2hot's ending cutscene and video play again and lead into
  Blazin in story mode; the week used to stop there. Philly Streets' rain
  starts light and builds up over the song again. Blazin's lightning strikes
  every 7–15 seconds as in the original, instead of constantly at high frame
  rates (`FlxG.elapsed` now reports the real frame time).
- **Game over:** run by the player character's script as in the original
  (`GameOverSubState.instance`, `getDeathQuote`, `getDeathCameraOffsets`,
  `getDeathPreTransitionDelay`), so Pico's can explosion in 2hot and the
  1-in-4096 fakeout death play, and Pico's death has Nene. Stress's death
  quotes play. The hand-written per-character hooks are gone.
- **Dialogue:** pausing during a conversation offers Skip Dialogue and
  Restart Dialogue, and its music picks up where it was after the pause
  music. Portraits and boxes move by their animation offsets as in the
  original (Senpai's angry portrait in Roses). Scripts can pause, resume and
  restart video cutscenes.
- **Stages and characters:** Stress's Pico speaker and running tankmen follow
  the `picospeaker` chart (`currentSong.getDifficulty`, group `recycle`,
  `FlxFlicker`, `FlxSort`), and run, die and vanish as they should.
  `onGameOver` reaches the stage and characters (the rain and rim light come
  off over the game over screen). Monster's hat layers hide through
  `onSymbolCreate`; Philly's cars pause their tweens; Pico's gun-cock ghost
  shows; characters get `onAnimationFrame`. Nene's A-Bot in the dark (Erect)
  Spookeez / South uses `TextureSwap`. The pixel A-Bot's visualizer runs and
  its eyes no longer glitch. Pico holding Nene's up and down poses play
  (atlas labels with a trailing space now match).
- **Notes and scoring:** note events carry their real values (`healthChange`,
  `score`, `isComboBreak`, `comboCount`, `hitDiff`, `playSound`) and scoring
  happens after them, so a script can change or cancel a hit, miss, hold
  drop or ghost miss. `onNoteHoldDrop` is sent. Ghost misses don't break the
  combo, botplay hits don't splash, and opponent / botplay hits are
  `'perfect'`.
- **Characters:** GF plays her `drop` animations when a combo breaks, and
  characters go straight back to idle after an `-end`, combo or drop
  animation. BF's sing timer only holds through sustains in botplay.
- **Less hand-written game code:** A-Bot runs only from its script, the pause
  music takes only the player's suffix, and the results screen takes its
  sticker pack from the song script (`getStickerPackId`).
- **Transitions:** the screen wipe runs the way flixel's does (down to cover,
  on down to reveal, a gradient edge 1.4 screens tall), on title → main menu,
  main menu → title, the attract video both ways and Clear Save Data, with
  the original's skips. Story mode holds black for the menu's wipe before a
  song.
- **Animate atlases:** symbols' blend modes (add, multiply, screen,
  subtract) and colour effects (brightness, tint, advanced), so the
  new-unlock glow draws right. Sprites with `antialiasing = false` draw crisp
  everywhere.
- **Audio:** losing window focus now holds every sound where it is (the pause
  music included) instead of only muting it.
- **Debug menu** (`` ` `` on the main menu): V-Slice's `DebugMenuSubState`.
  The chart editor and the new character editor work; the other editors
  aren't ported.
- The Rusted Mic logo's microphone handle is no longer clipped.

### Scripts and mods

- **Scripts read the real `Preferences`** (downscroll, middlescroll, flashing
  lights, camera zooms, subtitles). Script classes extending a group update
  each frame, fixed-size groups recycle like flixel's, and killed script
  sprites stop updating.
- **Indie Cross:** shader filters on camHUD and the whole game
  (`FlxG.game.setFilters`, `filtersEnabled`), a shaken HUD (`camHUD.shake`),
  `camGame.visible`, stage `cameraZoom`. Characters a script fetches can take
  over a slot (`addCharacter(char, BF)`) and bring their health icon.
  `healthBarBG.loadGraphic` and `healthBar.barWidth` for custom health bars
  (the Sans and Cuphead bars), image bars (`createImageBar`), `loadGraphic`
  from a video frame, `overlaps`, `canPlayOtherAnims`, `animation.callback`,
  group `scrollFactor`, event `stopPropagation`, scripted credits
  (`CreditsDataHandler.CREDITS_DATA`). Multi-sparrow characters take their
  width from their sheet's first frame, as V-Slice does, so mod camera
  offsets line up. The Snake Eyes stage draws fully.
- **Modcharts (Super Shaggy's Mix-Up):** receptors take their own `scale` and
  `angle`, notes their `angle` and `visible`, hold trails `visible`;
  `FlxG.signals.preUpdate` / `postUpdate`, strumline `isDownscroll` /
  `scrollSpeed`, `Conductor.instance.getTimeWithDelta()`.
- **Multikey (1 to 18 lanes):** mods built on
  [FNF-Vslice-Multikey](https://github.com/TheZoroForce240/FNF-Vslice-Multikey)
  (e.g. !Shaggy's 6- and 9-key charts) run with the addon installed as a mod,
  its scripts unchanged. The engine supplies what they use: scripted note
  styles (`extends NoteStyle`) and strumlines (`ScriptedStrumline`),
  `Strumline.KEY_COUNT`, `FlxG.signals.preStateCreate`, `onKeyDownPrecise` /
  `onKeyUpPrecise`, `getNotesMayHit` / `goodNoteHit` / `ghostNoteMiss`,
  `applyNoteData`, `setUVTData` hold columns, scripted note splashes, `Json`,
  `DataAssets`, `ModStore`, `VersionUtil` and `AnimationDataUtil`. Note
  events carry the chart's real column, so the addon picks the right singer.
  Hold covers show on four-lane charts only.
- **QT Rewired:** Go Go Go continues into the song after its story intro
  (`isInCountdown = true`, `Countdown.stopCountdown()`), and its script runs
  in full: `SongSequence`, `Paths.srt` and script subtitles, sprite `origin`,
  and Conductor beat / step timing (which also fixes a white flash that
  never faded).
- **Sonic Jam** runs every song without script errors: taunts
  (`shouldAlternate`, the song score and note data shared with scripts),
  Polymod JSON patch files (`_merge` with groups), `haxe.io.Path`,
  iterators, `FlxFramesCollection`, tween managers
  (`FlxTween.globalManager`), sprite acceleration, gamepad and touch stubs,
  the Conductor's measure fields, script sub-states and states
  (`ScriptedMusicBeatSubState`, `openSubState`, `switchState`),
  `PolymodHandler` metadata, `PlayerRegistry` owner ids, the chart's notes
  and events in `onSongLoaded` / `getDifficulty`, `Paths.json` / `txt` /
  `xml`, JPEG images, `Save.getLevelScore`, the week's tallies
  (`Highscore.talliesLevel`, `Scoring.tallyCompletion`),
  `FunkinSound.playOnce` returning the sound, the stage's
  `_data.characters`, and character `setScale` / `getBaseScale`. Script
  sub-states draw over everything in the song, so a mod's credits show.
- The Mods menu and the launcher share the mod list; leaving either with a
  different set or order still restarts the game.

### Performance and rendering

- **Windows uses Direct3D 12** instead of Vulkan (set `WGPU_BACKEND` to pick
  another). This fixed heavy flickering in a window with an unlimited frame
  rate.
- **Fullscreen with VSync off** now uses the Immediate present mode on
  Direct3D 12: the title screen goes from a cap around 480 FPS to about
  2,600 FPS fullscreen, and Stress to about 2,180.
- **Freeplay** draws only the capsules on screen, and text is drawn from
  shared glyph atlas pages instead of one texture per letter: 334 → 1,303 FPS
  on the test PC (and about twice the original's frame rate in the audit
  below).
- **VSync off** lets the swapchain queue two frames instead of one: about
  +12% on the title screen and main menu.
- A **performance audit** against the original game, with 11 scenarios, is
  at the end of this README.

### Housekeeping

- `.gitattributes` marks the vendored libde265 as vendored, so GitHub leaves
  it out of the language stats.
- New environment variables: `RUSTED_MIC_NO_LAUNCHER` (skip the launcher)
  and `RUSTED_MIC_MODS_DIR` (use another mods folder).

## What's new in 0.3.1

Rounds off several areas to 100% (see *V-Slice compatibility*).

- **Gamepads** (gilrs): menus, gameplay and rebinding, with the original's
  default buttons, and a Keyboard / Gamepad bar in Options → Controls.
- **HUD:** the score text spaced like the original's bitmap font; note-style
  offsets on ratings, combo numbers and countdown sprites; `onCountdownStep` /
  `onCountdownEnd` for scripts (cancellable); health icon `bopEvery` /
  `bopAngle`, tall icons, and the 9 key's old Boyfriend icon.
- **Notes:** bad and shit hits stay on screen, half see-through and
  desaturated; the arrows fade in at the start; restarting from the pause
  menu sends the notes away and back in.
- **Title and main menu:** hue shift on Left / Right, the cheat code, the Y-key
  window wiggle, the attract trailers after 37.5 s, the version watermark and
  the original exit timing.
- **Credits:** Consolas on Windows, a monospace system font on Linux.

## What's new in 0.3.0

A pre-release. Everything below is new since 0.2.0.

### Scripting and mods
- **An `.hxc` interpreter** (`crates/funkin-script`): a lexer, parser and
  tree-walking evaluator for HScript as Polymod accepts it, with `#if` defines,
  string interpolation, enums, closures, `switch` patterns and scripted classes
  that extend engine classes (`Stage`, `Song`, `BaseCharacter`, `FunkinSprite`,
  `Module`, `DialogueBox`, ...). The base game's stage, song, character,
  note-kind, module and player scripts now run as written instead of being
  hand-ported, and so do mods'.
- **A Haxe/Flixel/V-Slice API for scripts**: `PlayState.instance`, stages and
  their props, characters, sprites and sprite groups, `FlxText`, `FlxTween`
  and `FlxEase`, `FlxTimer`, sounds and music, cameras (including extra
  `FlxCamera`s, shakes, flashes and fades), `FlxBar`, strumlines, notes and
  holds (positions, alpha, scale, cameras), the health bar and icons, the
  conductor, song events, `Countdown.skipCountdown`, Polymod reflection
  (`scriptCall` / `scriptGet` / `scriptSet`), colour transforms and more.
  APIs that aren't bound yet resolve to inert stand-ins and log one warning,
  so a script keeps running.
- **Mods folder**: V-Slice / Polymod mods (folders with `_polymod_meta.json`)
  in `mods/` next to the executable are layered over the game's assets:
  their files replace or add to the base game's, and their scripts load with
  the game's own. Psych Engine packs are listed but can't load.
- **Mods menu** (Tab on the main menu): every mod with its icon and metadata
  (title, author, version, API version, license, contributors, description).
  Space or the switch turns a mod on or off. **Load order**: `[` / `]`
  (or Page Up / Page Down, or the buttons in the details panel) move a mod
  earlier or later; later mods override earlier ones. Each tile shows its
  place (#1, #2, ...). Both are saved in `mods.json` in the data folder.
  **Leaving the menu with a different set of mods, or a different order,
  restarts the game** so everything loads with the new set.
- Tested with large script-driven mods (QT, the Silly Billy V-Slice port and
  others): custom health bars and icons, extra cameras, moving and fading
  strumlines, mid-song character changes, video cutscenes and lyrics.

### Story mode, cutscenes and video
- **Story mode**: the story menu (level titles, props bopping to the music,
  difficulty picker, track list), each week played through in order, and the
  week's score saved.
- **Dialogue**: Week 6's dialogue boxes, portraits and typing text
  (`Conversation`, `DialogueBox`, `Speaker`), scriptable as in the original.
- **Scripted cutscenes** in the engine (Spaghetti's intro, Weekend 1, Week 7
  and others), skippable with the cutscene key.
- **Video cutscenes**: every base-game video plays, all decoders built in
  (H.264 via OpenH264, HEVC via libde265, VP9 via rusty_vp9; MP4 and MKV;
  AAC and Vorbis audio). Scripts get `FunkinVideoSprite` / `FlxVideoSprite`
  with their signals, pausing, volume and seeking.
- **Pausing a video** opens the cutscene pause menu (Resume, Skip Cutscene,
  Restart Cutscene, Exit to Menu), as in V-Slice. The video's sound pauses
  with it, a restarted video no longer leaves the old copy's sound playing,
  and a song held by a cutscene stays held when you resume.
- Spaghetti's songs, which the base game keeps inside `Funkin.exe`, are
  recovered from your own copy on first launch.

### Gameplay and HUD
- **Note splashes** on sick hits (botplay included), from the note style's
  own splash data: random variants, slightly varied speed, at most six at a
  time, and the pixel style's screen blend.
- **Hold covers** while a sustain is held.
- **Animated health icons**: icons with an `icon-<id>.xml` play their idle,
  winning and losing animations (and the transitions between them, when
  present). Mid-song icon changes (`SetHealthIcon`) work.
- Characters' `idleSuffix`, `onAnimationFinished`, and a movable
  `cameraFocusPoint`, so character scripts can swap idles and shift the camera
  (Silly Billy's shrink scene).
- Sprites placed inside an Adobe Animate atlas symbol (lip sync in Spaghetti)
  are positioned exactly as flixel-animate does, including mirrored symbols.
- GF's combo reactions, Pico's game over deaths from the playable characters'
  scripts, sticker transitions, camera fades, `FlxTiledSprite` and backdrops.

### Menus
- **Character select** (Tab in freeplay): the grid, locks and unlock
  animations, both characters and their partners, Nene's speaker visualizer,
  the first-visit lights video. Playing as **Pico** in freeplay, with his DJ,
  card and note style.
- **Freeplay**: album art and difficulty stars, saved scores and clear
  percentages.
- **Results screen**: ported in full (see the table above).
- **Credits**: recovered from your `Funkin.exe` by setup.

### Graphics
- **Script shaders**: the game's and mods' GLSL is translated at runtime for
  sprites and camera filters (see the table above). New blend mode: screen.
- **Antialiasing** option: off draws everything nearest-neighbour, menus
  included, and applies at once.

### Options
- **Note Splashes** (on by default) and **Antialiasing** (on by default).
- Middlescroll, Hide Opponent Notes, Ghost Tapping and the Psych Engine time
  bar and health bar (from 0.2.0) are unchanged.

### Platforms and builds
- **Linux** builds (x86_64), from the same code: cpal/ALSA audio, winit with
  X11 and Wayland, GTK folder picker for setup.
- The game's data folder is `~/.local/share/RM Engine` on Linux.
- Releases contain an empty `mods` folder with a `README.txt` explaining how
  to install mods.

### Fixes
- Pausing and skipping the Weekend 1 intro video: no leftover sound after a
  restart, no black screen after a skip, and Pico no longer misses notes in
  the in-level cutscene after a skip.
- Strumline positions are published to scripts before `onCountdownStart`, so
  scripts that remember them get real values.
- Many smaller script-compatibility fixes found while running mods.

## Download and run

1. Download the archive for your system from the latest release and unpack it
   into its own folder:
   - Windows: `RMEngine-0.6.0-windows-x64.zip` (`RMEngine.exe`).
   - Linux: `RMEngine-0.6.0-linux-x64.tar.gz` (`RMEngine`). It needs ALSA,
     GTK 3 and libudev at run time (present on most desktops), X11 or Wayland, and
     glibc 2.43 or newer (Ubuntu 26.04 or a similarly recent distro). On an
     older distro, build from source (see *Building (Linux)*).
2. Run it. The setup screen offers to download the game's files from The
   Funkin' Crew's public repository (read and agree to their licence first).
   They go into `assets.pak` (about 800 MB) next to the executable. This
   happens once.
   The launcher opens next: turn mods on or off, change settings, then press
   Play (or Enter). Tick "Skip the launcher next time" to go straight to the
   game from then on.
3. Play. Controls: WASD or arrow keys by default, or a gamepad's d-pad, sticks
   and face buttons (rebind either under Options → Controls).
4. Optional: put mods in the `mods` folder (see `mods/README.txt` and *Mods*
   below).

## Mods

RM Engine loads V-Slice (Polymod) mods, the kind made for the official game
0.5 and later. Each mod is a folder with a `_polymod_meta.json` inside; put it
in the `mods` folder next to the executable, so it looks like
`mods/<Mod Name>/_polymod_meta.json`. Don't put the mod's zip there unpacked
one level too deep (`mods/<Mod Name>/<Mod Name>/...`).

- Mods are on when first found. The **launcher** lists them before the game
  starts: switch them on or off, set their load order or delete them there.
  In the game, the mods menu (**Tab on the main menu**) shows each mod's
  details, turns it on or off (**Space**), sets its **load order**
  (**`[`** / **`]`**) and deletes it (**Del**, after asking). When
  two mods change the same file, the later one in the order wins. Polymod's
  JSON patch files (`_merge`) are applied.
- Leaving the mods menu after changing the mod set or order **restarts the
  game**, so all songs, characters, stages and scripts load with it.
- **Only RM Engine mods load.** An RM Engine mod is laid out like a V-Slice
  (Polymod) mod, but its scripts are Mixtape (`.tape`) and its
  `_polymod_meta.json` says `"rm_engine"`. The mods menu and the launcher
  label each mod RM Engine, V-Slice, Psych Engine or Codename Engine.
- **V-Slice mods are converted** into RM Engine mods: the **Convert** button
  on its row in the launcher (or **Convert all**), or **C** in the mods menu.
  That makes `<Mod> (RM Engine)` next to the original: every file copied,
  each `.hxc` script translated to `.tape`, and a `conversion-report.txt`.
  The original is kept (the mods menu offers to delete it). When a mod uses
  an engine feature RM Engine doesn't have yet, that call does nothing and a
  warning goes to the log (run the game from a terminal with `RUST_LOG=warn`
  to see it); the rest of the mod keeps working.
- **Psych Engine mods** (a folder with `pack.json`, under `mods/`) can't run
  as they are, but can be **converted** the same way. The converter writes
  a new RM Engine mod, `<Mod> (RM Engine)`,
  with the songs (charts, audio, events with a base-game equivalent),
  characters, stages (from Psych's stage JSON or the layout of its Lua
  stage), story weeks, menu art and freeplay pixel icons, and its Lua and
  HScript scripts translated to Mixtape. It then offers to delete the
  original. `conversion-report.txt` in the new mod lists what each script
  uses that RM Engine doesn't have yet. Psych support is still in active
  development: many script-heavy mods don't look right yet. Converting again makes a new copy (`<Mod> (RM Engine 2)`) and leaves
  the earlier one alone.
- **Codename Engine mods** are converted the same way, with their HScript
  translated to Mixtape (see *What's new in 0.5.4*). Codename support is
  experimental: in-level scripts (song, stage and HUD) are the goal; custom
  scripted menus aren't supported.
- The launcher's **Mod browser** tab finds mods on GameBanana and installs
  them (downloaded, unpacked, converted and put in the mods folder).
- `RUSTED_MIC_MODS=FolderA,FolderB` loads only those folders and ignores the
  menu's settings (`none` loads no mods), and `RUSTED_MIC_MODS_DIR=<path>`
  reads mods from another folder. Meant for testing.

## Layout

```
crates/
  funkin-core/     engine-independent logic (no I/O except reading game files)
    vfs.rs         asset pack format + virtual file layer (pack first, then disk)
    constants.rs   ← util/Constants.hx
    conductor.rs   ← Conductor.hx (BPM / time-signature changes, step/beat/measure)
    scoring.rs     ← play/scoring/Scoring.hx (PBOT1, Week7, Legacy), ranks, tallies
    song/          ← data/song/SongData.hx, SongRegistry.hx, play/song/Song.hx (voice resolution)
      fnfc.rs      ← .fnfc chart files (ChartManifestData, the editor's import/export)
      importer.rs  ← data/song/importer: FNF Legacy, osu!mania, StepMania
    editor/        ← ui/debug/charting: the chart editor's document, commands (undo/redo), snapping
    play/          ← PlayState.hx input queue + processNotes, Strumline.hx, GRhythmUtil.hx
    stage.rs       ← data/stage/StageData.hx, data/character/CharacterData.hx
    camera.rs      ← PlayState camera (follow, zoom, bops) + FlxEase
    chardoc.rs     character JSON as an editable document (lossless round-trip)
    state.rs       ← state flow: Setup → Title → Menus → Play → GameOver/Results
  funkin-assets/   first-boot importer (optional, removable)
    detect.rs      scan Steam libraries (registry + libraryfolders.vdf), itch, Program Files, ...
    validate.rs    check exe, assets/ layout, parsable 2.x song data, audio presence
    import.rs      pack assets/ (+ the exe's embedded fonts) → assets.pak next to the exe,
                   the game's .hxc scripts translated to .tape on the way
    download.rs    or fetch the files from FunkinCrew/Funkin.assets (pinned, checked, resumable) → assets.pak
    marker.rs      finds and mounts assets.pak on boot; install.json for older/reference imports
  funkin-script/   the script runtime: object model, values, Haxe built-ins, the engine Host API
    tape.rs        loads .tape classes and calls their methods on the Mixtape VM
  mixtape/         the Mixtape language: lexer, parser, bytecode compiler, VM
  hx2tape/         the .hxc → .tape translator (and HScript reader) run on the game's
                   scripts at setup and on V-Slice mods when they're converted
  funkin-game/     the `RMEngine` binary (package `rm-engine`)
    app.rs         winit event loop; Setup → Launcher → Title → Menus → Play → Results / Game Over
    gfx/           wgpu sprite batcher, Sparrow + Adobe Animate atlas loaders, shaders, TTF glyph atlas
    actor.rs       ← FlxSprite/Bopper: animations, offsets, hitbox placement, dancing
    world.rs       ← Stage.hx, BaseCharacter.hx, camera song events
    play.rs        gameplay screen: strumlines, notes, holds, countdown, popups, health bar, engine HUDs
    scripting.rs   the engine API scripts see (PlayState, flixel, V-Slice classes)
    menus/         title, main menu, story, freeplay (+ backing cards), character select, options,
                   mods, credits, debug menu, the character unlock screen
    fdj_host.rs    the freeplay DJ as scripts see it (BaseFreeplayDJ)
    marquee.rs     ← BGScrollingText (freeplay's scrolling card text)
    chart_editor/  ← ChartEditorState and its HaxeUI menus, toolboxes and dialogs
    char_editor/   the character editor: screens and dialogs, the live preview
    psych/         Psych Engine mod → RM Engine mod converter
    rm_mod.rs      RM Engine mods; V-Slice mod → RM Engine mod converter
    launcher.rs    the pre-game launcher: mods, settings, folders, erase saved data
    audio.rs       cpal mixer + OGG decoding, sample-accurate song clock
    video.rs       MP4/MKV cutscenes: OpenH264, libde265 and rusty_vp9 video; Symphonia AAC, lewton Vorbis
    save.rs        ← Save.hx: progress kept in save.json
    setup_screen.rs  first-run screen: download (after the licence) or pick the game folder, with progress
    logo.rs        the RM Engine logo, painted in code (no image files)
  de265-sys/       libde265 1.0.16, vendored and compiled with `cc` (no CMake)
```

## Building (Windows 11)

Prerequisites: [rustup](https://rustup.rs) and the *Visual Studio Build Tools*
with the "Desktop development with C++" workload (provides the MSVC linker).

```powershell
cargo build --release
cargo test
```

The C runtime is linked statically (`.cargo/config.toml`), so the resulting
`target\release\RMEngine.exe` runs without the VC++ redistributable.

## Building (Linux)

Needs a C/C++ compiler (OpenH264 and libde265 are compiled from source), `pkg-config`, and the
ALSA, GTK 3 and libudev development packages (for audio, the folder picker and gamepads), e.g. on
Debian/Ubuntu `sudo apt install build-essential pkg-config libasound2-dev libgtk-3-dev libudev-dev`.

```sh
cargo build --release
```

The binary is `target/release/RMEngine`.

## Using it

```powershell
RMEngine                             # open the game (setup first if needed, then the launcher)
RMEngine play bopeebo hard           # jump straight into a song (add --botplay to watch)
RMEngine play 2hot hard --story      # play as story mode: cutscenes, then the rest of the song's week
RMEngine play 2hot hard --start 110  # start 110 s in (no countdown or opening cutscene)
RMEngine setup                       # command-line setup: scan for an installation, or browse
RMEngine setup --download            # download the game's files (shows the licence; type 'agree')
RMEngine setup --path "D:\Games\Funkin" --reference   # read in place, no copy
RMEngine songs                       # list songs and story levels
RMEngine simulate bopeebo hard       # run a chart through the real judgement logic
RMEngine reset                       # forget the import
RMEngine logo out.png                # write the logo to a PNG
RMEngine logo --square icon.png      # 1024x1024 logo (transparent)
RMEngine --skip-launcher             # open the game without the launcher this time
```

`play` never shows the launcher. Setting `RUSTED_MIC_NO_LAUNCHER=1` skips it as
well. Turn it back on for good from the mods menu in the game.

### Settings

Options (main menu → Options) has Preferences, Controls, Lag Adjustment and
Clear Save Data, as in the original, plus new preferences: **Middlescroll**
(your strumline centred, the opponent's split to the sides), **Hide Opponent
Notes**, **Ghost Tapping** (key presses with no note aren't penalized), and
the **Psych Engine HUD** (Psych's time bar, which also moves the arrows to
Psych's position, and its health bar in the characters' colours) or the
**Leather Engine HUD** (its time bar with the song's name and time left,
"Score ~ Misses ~ Accuracy ~ rank" under a health bar in the characters'
colours, and a ratings count on the left) or the **Forever Engine HUD**
("Score • Accuracy • Combo Breaks • Rank" under its health bar, the song title
and engine mark at the top, "[AUTOPLAY]", and Forever's arrow placement and
rating popups). Only one of the HUDs can be on; the others are greyed out.
When a song's scripts draw their own health bar or move the strumlines, that
part of the HUD stays off for the song. The **Note Highway** tilts the
strumlines into 3D highways (one per side, or one in the middle with
Middlescroll; always downscroll) and works with any of the HUDs;
**Angled Highway Notes** tilts the arrows back onto it as well. All of
these are off by default. The launcher has the same settings, plus volume,
mute and the global offset, so they can be changed before the game starts.
**Note Splashes** (splashes on sick hits) and **Antialiasing** (smooth
graphics; off draws everything nearest-neighbour) are on by default. Everything is saved to `settings.json` in the data folder: `%LOCALAPPDATA%\RM Engine` on Windows, `~/.local/share/RM Engine` on Linux (a `Rusted Mic` folder from before the rename is moved there on first run). Progress (scores, characters seen in character select) goes to `save.json` next to it, and the mods menu's and the launcher's choices to `mods.json`. The launcher's "Erase saved data" removes `save.json`, `settings.json`, `mods.json`, the mod options, the mods' own save files (`mod-saves`) and the chart and character editors' preferences (`chart_editor.json`, `character_editor.json`) and autosave backups; the game files and the mods themselves are kept.

Default hotkeys (all rebindable): F11 fullscreen, F3 screenshot (saved to
`screenshots\` next to the exe; click the preview to open the folder), `-`/`=`/`0`
volume down/up/mute, F6 cycles the debug display, P/Enter/Esc pause, R resets.
Pressing `-` and `=` together toggles botplay (for the current song and the
next ones; the `--botplay` command-line flag still starts with it on).
`` ` `` on the main menu opens the debug menu (the chart and character editors), and 7 during a
song opens the chart editor on that song.

### The asset pack

Setup reads every file in the game's `assets` folder, plus the fonts embedded in
`Funkin.exe`, into a single `assets.pak` next to `RMEngine.exe`. A download
packs the same files from The Funkin' Crew's repository instead (the
repository's `preload/` is the root of `assets/`; its fonts are named as the
executable's copies; the `.mp3`s, which are for the web build, are skipped).
Downloaded files wait in `download/` in the data folder until all of them are
there. Text files
(JSON, XML, scripts) are zstd-compressed; audio, images and video are already
compressed and are stored untouched, so nothing loses quality. Reading from one
file is at least as fast as loose files (no per-file open or virus-scan cost).
Delete `assets.pak` to run setup again. The pack holds the game's assets, so
keep it out of version control and don't share it.

The data directory can be overridden with `RUSTED_MIC_DATA_DIR`.

### Removing the importer

Build with `cargo build --no-default-features`. The `funkin-assets` crate is then
not compiled at all, and you pass `--assets <game>\assets` yourself.

## Accuracy notes

Ported faithfully: PBOT1 scoring curve and windows, health values, combo rules,
hold note bonus and drop penalties, ghost-miss penalties (ghost tapping is
**off** by default, matching desktop builds), rank thresholds, time-change math, and voice
file resolution, including its quirks.

Deliberate differences, all aimed at determinism (see `play/mod.rs`):
- Inputs carry their own song timestamp instead of "frame time minus measured latency".
- Hit windows are refreshed before the input queue runs, so judgement doesn't depend on frame rate.

Controls: WASD or arrow keys by default, or a gamepad; rebind them under Options → Controls.

See *Known issues* above for what is not yet ported.

## Performance audit

This compares the original game (Friday Night Funkin' **v0.8.6**, Windows release)
with RM Engine as it stood on 2026-12-06, the code released as 0.4.0 (measured
before the fullscreen present-mode change noted below, including the other fixes in the notes). Both ran uncapped on the same PC with the
same settings. There are 11 scenarios, each run 3 times on each game. All tables come from one interleaved pass of
both games on the afternoon of 2026-12-06, after the last RM Engine change (swapchain frame latency 2).
A morning pass, before the fixes, is summarised under *Earlier pass and the slow PC state*.

### Summary

| | RM Engine vs the original |
|---|---|
| **Gameplay, avg FPS** | **Faster in every song**: Week 7 Stress +98%, Blazin +95%, Spooky Erect +59%, Bopeebo +46%, story cutscene +38%, Tankman Erect +33%. Pause menu +63%, results +29%. |
| **Menus, avg FPS** | **Freeplay +95%** (2851 vs 1459 FPS). Title +6%; **main menu −4%**, the only scene where the original is ahead. |
| **1% / 0.1% lows** | The 0.1% low is higher on RM Engine in all 11 scenes: ≈730–1110 FPS against ≈590–730 on the original, which drops to ≈190–210 FPS in Blazin, Stress and the story cutscene (5 ms frames). The 1% low is higher in 8 scenes and within 3% in the other three (Bopeebo, story cutscene, results). |
| **Start-up** | Launch to first title-screen frame takes **0.44 s vs 6.32 s**. |
| **Song loads** | 4–41% faster (0.31–1.26 s vs 0.45–1.44 s). |
| **RAM** | Working set is lower everywhere: −18% to −51% in songs, −20% to −46% in menus and results. Private bytes are lower in songs, results and pause (−18% to −44%), about equal in freeplay and on the title screen, and higher on the main menu (858 vs 685 MB). |
| **CPU / GPU** | Uncapped, RM Engine keeps one core busy (94–99% of a core, ~12% of the machine). The original uses 164–185% of a core (~21–23% of the machine): its main thread plus other threads. The GPU's 3D engine sits at 16–42%. Each frame is CPU-bound on both. |

Median frame time (p50) shows each engine's own cost per frame: in Stress it is 0.28 ms vs 0.57 ms, in Blazin
0.32 vs 0.62 ms, and in freeplay 0.33 vs 0.63 ms. In the title and main menu it is 0.22 vs 0.18–0.19 ms. That is
the one place the original's frame is cheaper.

### Test system and builds

- **PC**: AMD Ryzen 7 7800X3D (8 cores, SMT off, so 8 threads), 31 GB RAM, AMD Radeon RX 9070 XT
  (driver 32.0.32029.2010; the CPU's iGPU is also present but idle). One 2560×1440 240 Hz display.
  Windows 11 Pro 10.0.26300.
  GPU counters confirm both games rendered on the RX 9070 XT (same adapter LUID).
- **Original**: `Funkin.exe` v0.8.6. It renders with OpenFL/Lime on OpenGL, through hxcpp.
- **RM Engine**: the tree above, built with `cargo build --release` (thin LTO, 1 codegen unit). It renders with wgpu
  on DX12, using the `assets.pak` from `target\release`. With VSync Off the swapchain allows 2 queued frames
  (`desired_maximum_frame_latency` 2; see the title/main-menu note). The measured binary is that build plus a
  frame logger (below). Nothing else was changed.
- **Settings (matched)**: windowed 1280×720 (both default) and VSync **Off**.
  Unlocked framerate was **on** for both. Auto-pause was off, so focus changes can't pause a run.
  Debug display was off. All other options were at their defaults (downscroll off, flashing lights on, naughtyness on).
  Botplay was on for every song.
  - The original was set through its save (`%APPDATA%\FunkinCrew\Funkin1.sol`:
    `unlockedFramerate` true, `autoPause` false; `vsyncMode` was already `Off`). The save was backed up first and restored afterwards.
  - RM Engine used a scratch `RUSTED_MIC_DATA_DIR` with `settings.json` `{"vsync":"Off",
    "unlocked_framerate":true,"auto_pause":false,"show_launcher":false}`.
    It also had an empty `RUSTED_MIC_MODS_DIR`, `RUSTED_MIC_MODS=""` and `RUSTED_MIC_NO_LAUNCHER=1`.
    No mods were loaded in either game.
- **Uncapping**: in the original, *Unlocked Framerate* lets Flixel/Lime run without a frame-rate target, and VSync Off sets GL swap
  interval 0. In RM Engine, `unlocked_framerate` switches winit to `ControlFlow::Poll` (a redraw every loop),
  and VSync Off picks the Mailbox present mode (the measured build). RM Engine now prefers Immediate on Direct3D 12
  (see *Fullscreen* below). Windowed, the two measure the same.

### Method

- **Frame times.** Each game logs a timestamp at the top of every update loop, and frame time is the gap between two of them.
  - RM Engine: `Instant` at the start of `App::frame`, tagged with the scene (title, mainmenu, freeplay, play, pause, results).
    The `load_begin` mark sits in `start_song`. The log is written on quit to `RUSTED_MIC_FRAMELOG`.
    This logger is a scratch patch that is not in the repo.
  - Original: a temporary Polymod mod (one scripted `Module`). Its `onUpdate` pushes `haxe.Timer.stamp()` into an
    array. It also marks state and substate changes (`onStateChangeEnd`, `onSubStateOpenEnd`) and writes everything out
    with `FileUtil.writeStringToPath`.
  - Both log the loop cadence, which in steady state is the present interval. No external present tracer was used
    (PresentMon/ETW need admin rights, which this session didn't have).
- **Driving.** No mouse or keyboard automation of the desktop was used.
  - RM Engine used the CLI (`play <song> <diff> <variation> --botplay [--story] [--start s]`)
    and `RUSTED_MIC_DEV` steps (`press:ENTER@27`, `release:…`, `quit@…`).
  - The original's mod did the same from inside the game. It dispatches OpenFL `keyDown`/`keyUp` events to the stage,
    so they go through Flixel's normal input. It starts songs with `LoadingState.loadPlayState({... botPlayMode: true})`,
    setting `PlayStatePlaylist.isStoryMode` for the cutscene run.
  - Menu runs press the same keys at the same times on both: Enter at title+27 s, Down at +48 s, Enter at +49 s.
- **Measurement windows.** Each window is timed from the first frame of the scene:
  - title: 11–26 s (after the intro)
  - main menu: 3–18 s
  - freeplay: 5–20 s (idle on the first song, DJ animating)
  - songs: 6–36 s (30 s of play after the countdown)
  - pause: 2–12 s after opening it, 48–52 s into Bopeebo
  - story cutscene: 1–9 s (the `ughCutscene` video, story mode)
  - results: 3–18 s (Bopeebo started at 75.6 s, so it ends after ~6 s)
- **Metrics.**
  - Avg FPS = frames ÷ window time.
  - 1% / 0.1% low = 1000 ÷ the 99th / 99.9th percentile frame time.
  - p50/p99/p99.9/max are frame times in ms.
  - CPU % (of one core; ÷8 gives % of the machine), working set and private bytes come from `typeperf` 1 s samples
    of `\Process(<exe>)\…` inside the same window.
  - GPU 3D % is the sum of the process's `\GPU Engine(pid_…engtype_3D)` utilisation on the busiest adapter, and
    GPU dedicated MB comes from `\GPU Process Memory(pid_…)\Dedicated Usage`.
  - Start-up = launch to the first title-screen frame. RM Engine logs that frame itself. For the original, the mod
    retitles the window on that frame, and the window title was polled about every 10 ms.
  - Song load = song requested to first gameplay frame. That is `loadPlayState` (including its loading
    screen) to the first `PlayState` frame on the original, and `start_song` to the first play frame on RM Engine.
- **Runs.** 3 runs of every scenario on each game, interleaved, with which game went first alternating
  between scenarios. That is 8 launches per game per run, 48 launches in all, about 50 minutes. Tables show the mean of
  the 3 runs; avg FPS also gives the min–max range.
  - Before and after every RM Engine run the harness checked that `settings.json` still had debug display Off.
    The logger also marks any change to it.
  - Twice a real F6 key event (the debug display key) reached the RM Engine window during a run and turned the
    overlay on. Nothing in the harness sends F6. Both runs were discarded and repeated.

### Frame rate and frame times

| Scenario | Game | Avg FPS (min–max) | 1% low | 0.1% low | p50 ms | p99 ms | p99.9 ms | max ms |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Title screen (after intro) | Original | 3676 (3635–3745) | 829 | 633 | 0.19 | 1.21 | 1.58 | 5.1 |
|  | RM Engine | 3883 (3876–3895) | 1080 | 882 | 0.22 | 0.93 | 1.13 | 1.5 |
| Main menu | Original | 4054 (4015–4126) | 890 | 683 | 0.18 | 1.12 | 1.47 | 5.0 |
|  | RM Engine | 3885 (3857–3938) | 1157 | 889 | 0.22 | 0.87 | 1.12 | 2.5 |
| Freeplay (idle, DJ) | Original | 1459 (1446–1466) | 833 | 644 | 0.63 | 1.20 | 1.56 | 6.9 |
|  | RM Engine | 2851 (2847–2857) | 1516 | 1111 | 0.33 | 0.66 | 0.90 | 1.6 |
| Week 1: Bopeebo (Hard) | Original | 2358 (2357–2361) | 1141 | 698 | 0.39 | 0.88 | 1.43 | 6.3 |
|  | RM Engine | 3433 (3402–3480) | 1134 | 890 | 0.25 | 0.88 | 1.12 | 2.0 |
| Pause menu (over Bopeebo) | Original | 2142 (2139–2146) | 1010 | 729 | 0.43 | 1.00 | 1.39 | 5.5 |
|  | RM Engine | 3489 (3365–3570) | 1395 | 1086 | 0.26 | 0.73 | 0.94 | 1.5 |
| Tankman Erect: Ugh (Erect) | Original | 2240 (2231–2252) | 1129 | 707 | 0.41 | 0.89 | 1.42 | 6.5 |
|  | RM Engine | 2981 (2955–3000) | 1208 | 919 | 0.30 | 0.83 | 1.09 | 2.0 |
| Philly Blazin': Blazin | Original | 1463 (1458–1466) | 697 | 190 | 0.62 | 1.45 | 5.26 | 17.6 |
|  | RM Engine | 2855 (2769–2907) | 1443 | 1052 | 0.32 | 0.70 | 0.97 | 23.1 |
| Spooky Erect (rain): Spookeez (Erect) | Original | 1939 (1936–1942) | 930 | 589 | 0.47 | 1.09 | 1.72 | 14.2 |
|  | RM Engine | 3088 (3046–3151) | 1172 | 895 | 0.29 | 0.85 | 1.12 | 10.8 |
| Week 7: Stress (Hard) | Original | 1627 (1611–1645) | 816 | 189 | 0.57 | 1.24 | 5.29 | 14.9 |
|  | RM Engine | 3219 (3090–3354) | 1307 | 1002 | 0.28 | 0.78 | 1.02 | 1.9 |
| Story cutscene: Ugh video | Original | 2373 (2357–2385) | 1007 | 207 | 0.36 | 0.99 | 4.84 | 64.0 |
|  | RM Engine | 3275 (3195–3422) | 981 | 727 | 0.25 | 1.03 | 1.41 | 18.2 |
| Results screen | Original | 2786 (2741–2813) | 1111 | 699 | 0.32 | 0.90 | 1.43 | 4.8 |
|  | RM Engine | 3591 (3563–3629) | 1101 | 885 | 0.24 | 0.91 | 1.13 | 1.9 |

### CPU, memory and GPU

| Scenario | Game | CPU % of one core | CPU % of machine | Working set MB | Private bytes MB | GPU 3D % | GPU dedicated MB |
|---|---|---:|---:|---:|---:|---:|---:|
| Title screen (after intro) | Original | 168 | 21.0 | 564 | 827 | 29 | 352 |
|  | RM Engine | 98 | 12.2 | 387 | 853 | 27 | 508 |
| Main menu | Original | 180 | 22.5 | 486 | 685 | 28 | 291 |
|  | RM Engine | 98 | 12.3 | 391 | 858 | 27 | 508 |
| Freeplay (idle, DJ) | Original | 170 | 21.2 | 593 | 912 | 16 | 362 |
|  | RM Engine | 98 | 12.3 | 439 | 907 | 31 | 508 |
| Week 1: Bopeebo (Hard) | Original | 183 | 22.8 | 623 | 1106 | 22 | 458 |
|  | RM Engine | 98 | 12.3 | 437 | 622 | 30 | 240 |
| Pause menu (over Bopeebo) | Original | 184 | 23.0 | 650 | 1128 | 23 | 459 |
|  | RM Engine | 99 | 12.4 | 462 | 660 | 35 | 240 |
| Tankman Erect: Ugh (Erect) | Original | 184 | 23.0 | 895 | 1626 | 18 | 682 |
|  | RM Engine | 98 | 12.3 | 441 | 1127 | 26 | 742 |
| Philly Blazin': Blazin | Original | 164 | 20.5 | 614 | 1060 | 19 | 416 |
|  | RM Engine | 99 | 12.4 | 406 | 842 | 42 | 473 |
| Spooky Erect (rain): Spookeez (Erect) | Original | 177 | 22.1 | 772 | 1430 | 21 | 617 |
|  | RM Engine | 98 | 12.3 | 634 | 1113 | 33 | 497 |
| Week 7: Stress (Hard) | Original | 169 | 21.1 | 1044 | 1900 | 20 | 830 |
|  | RM Engine | 99 | 12.3 | 662 | 1392 | 36 | 742 |
| Story cutscene: Ugh video | Original | 185 | 23.1 | 923 | 1702 | 32 | 694 |
|  | RM Engine | 94 | 11.7 | 698 | 1387 | 33 | 745 |
| Results screen | Original | 181 | 22.6 | 756 | 1430 | 29 | 588 |
|  | RM Engine | 98 | 12.2 | 409 | 838 | 30 | 496 |

Peak working set / private bytes over a whole run: Stress 1060 / 2092 MB (original) vs 868 / 1587 MB
(RM Engine). Story cutscene 931 / 1838 vs 742 / 1449 MB.

### Loading

| Load | Original | RM Engine |
|---|---:|---:|
| Launch → first title-screen frame | 6.32 s (6.31–6.33) | **0.44 s** (0.43–0.45) |
| Bopeebo: song request → first gameplay frame | 0.45 s | 0.43 s |
| Ugh (Erect, Tankman Erect stage) | 0.88 s | 0.56 s |
| Blazin | 0.53 s | 0.31 s |
| Spookeez (Erect) | 1.44 s | 1.26 s |
| Stress | 1.29 s | 0.81 s |
| Ugh in story mode (cutscene) | 1.11 s | 0.79 s |

### Per-scenario notes

- **Title / main menu.** These are the lightest scenes. The original spends 0.18–0.19 ms per frame and RM Engine
  0.22 ms, so the outcome turns on the fixed cost per frame. RM Engine is +6% on the title and −4% on the main menu,
  and has the better lows in both (0.1% low 882–889 vs 633–683 FPS).
  - **What costs the time:** instrumenting RM Engine showed that its frames are ~4–8 draw batches.
    Of ~0.45 ms per frame in the slow PC state, ~0.31 ms is the DXGI Present call itself, ~0.07 ms is wgpu
    encoding and submit, and the game's own update and draw take ~0.01 ms.
  - **What changed:** with VSync Off, `Gfx::set_vsync` (`gfx/mod.rs`) now sets the swapchain's
    `desired_maximum_frame_latency` to 2 instead of 1, so the CPU can queue one frame ahead of the GPU.
    It stays 1 with VSync On or Adaptive.
    That removes the CPU's wait on acquiring the next image (0.06 → 0.005 ms) and makes Present a little cheaper
    (0.34 → 0.31 ms).
  - **A/B of the change** (interleaved runs, title / main menu FPS):

    | Frame latency | Slow PC state | Fast PC state |
    |---|---|---|
    | 1 | ~1,840 / ~1,860 | ~3,300 |
    | 2 | ~2,210 / ~2,100 | ~3,700 (+12%) |
    | 3 | ~2,230 / ~2,270 | ~3,950 (+20%) |

  - **Why 2 and not 3:** latency 3 is faster again, but every queued frame is a frame of input-to-screen delay.
    In a rhythm game that matters more than the last few percent of uncapped FPS, so 2 was chosen.
  - **What didn't help:** the Immediate present mode (windowed), dropping `COPY_SRC` from the swapchain,
    `WGPU_BACKEND=gl` (~900 FPS), and Vulkan (slower).
  - **Fullscreen** (borderless, 2560×1440 at 240 Hz; not part of the audit's windowed runs). With Mailbox,
    Windows gives a fullscreen window the screen to itself and holds each frame until the next refresh. That capped
    the uncapped game at about 2 frames per refresh: ~480 FPS with frame latency 2, ~240 with latency 1.
    On Direct3D 12, VSync Off now uses Immediate (tearing allowed, like the original's GL swap interval 0).
    Fullscreen now reaches ~2,600 FPS on the title screen and ~2,180 in Week 7 Stress, against ~3,950 and ~3,330
    windowed. The rest of the gap is drawing at 2560×1440 instead of 1280×720. Windowed FPS is unchanged
    (3,944 vs 3,889). Other backends keep Mailbox first, because Immediate flickers in a window with Vulkan on some AMD drivers.
  - **Memory:** RM Engine still reserves more memory before any song is loaded: 853–858 MB private and 508 MB VRAM,
    against 685–827 MB and 291–352 MB. That is the up-front texture and pipeline setup. Its working set is 20–31% lower.
- **Freeplay.** +95% (2851 vs 1459 FPS, p50 0.33 vs 0.63 ms). Before two fixes it was RM Engine's one real
  regression: 334 FPS, 2.01 ms per frame, with the CPU flat out.
  - **Every capsule was drawn, on screen or not.** That was ~24 capsules with ~7 visible. `draw_main` in
    `menus/freeplay.rs` now culls the ones outside the camera, which cut ~3,900 draw batches per frame to ~990 and
    took it from ~340 to ~790 FPS on its own.
  - **Every TTF glyph was its own texture**, and the renderer batches by texture, so each letter was a separate draw.
    Each capsule draws its name 17 times (16 glow offsets plus the text). Glyphs are now packed into shared atlas pages
    (`gfx/ttf.rs`, using `Gfx::new_writable` / `Gfx::write_rgba`), so a run of text is one draw.
- **Week 1 (Bopeebo).** +46% avg FPS, p50 0.25 vs 0.39 ms. Working set −30% and private bytes −44%.
- **Pause menu.** +63%. RM Engine's private bytes rise only ~40 MB over the song.
- **Tankman Erect (Ugh Erect).** +33%. The biggest memory gap is here: working set 441 vs 895 MB, −51%.
- **Philly Blazin'.** +95% (p50 0.32 vs 0.62 ms), working set −34% and private bytes −21%.
  - RM Engine has only 2–3 frames over 5 ms per 30 s window (16–24 ms), most likely the lightning strikes. The original's 0.1% low
    is 190 FPS (p99.9 5.3 ms) against RM Engine's 1052.
  - The first measurement had a RM Engine stutter: a 16–30 ms frame every 0.4–0.7 s, 0.1% low 52 FPS. It was caused
    by the `FlxG.elapsed` bug: scripts always read 1/60 s, so uncapped (over 1000 FPS) the stage script's 7–15 s
    lightning timer ran out far too often and each strike cost a hitch. `scripting.rs` now passes the real frame
    time, capped at 0.1 s as in Flixel.
- **Spooky Erect (rain).** +59%, with working set −18% and private bytes −22%.
- **Week 7 (Stress).** The biggest gain, +98% (p50 0.28 vs 0.57 ms). This is the heaviest atlas scene: the Animate-atlas
  Pico speaker and the tankmen crowd. RM Engine draws atlas symbols as batched quads, while the original probably does more
  work per symbol in Haxe every frame (not profiled). The original's 0.1% low is 189 FPS. Working set −37%.
- **Story cutscene (Ugh video).** +38%. Both decode the video smoothly. The original's 0.1% low is 207 FPS and its
  worst frame 64 ms (video start); RM Engine's are 727 FPS and 18 ms.
- **Results.** +29% avg FPS, working set −46% and private bytes −41%.

### Earlier pass and the slow PC state

The PC ran in two states on 2026-12-06, and the morning pass ran in the slower one.
- **Morning (slow state).** Both games had a 6–7 ms frame once every 16.7 ms (≈60 per second) in every scene, even
  though the display runs at 240 Hz. That was ~40% of wall time, and it held both games' 1% / 0.1% lows at
  ≈145 / ≈134 FPS. The original's title ran at 2013 FPS and used ~100% of a core.
- **Afternoon (fast state).** The stall was gone for both games. The original's title ran at ~3700 FPS on ~170% of
  a core, with no change to either game's settings.
- **Cause:** not found. The same pattern in OpenGL and DX12 points outside both engines, at Windows or the driver.
- **Morning results, for the record** (before the RM Engine fixes, frame latency 1): RM Engine was +4% to +31% in
  songs, −7% on the title, −19% on the main menu and −65% in freeplay. Its working set was already lower everywhere.
- **Why not to mix passes:** comparisons are only fair within one pass, which is why every table here comes from a
  single afternoon pass of both games. Raw data for both passes is kept with the audit scripts (outside the repo).

### Caveats

- One PC with one GPU, uncapped and windowed, and the PC's state changed during the day (above).
  - With VSync on or a typical 60–240 FPS cap, both games average far above the cap in every scenario here, so these
    differences are headroom.
  - The 0.1% lows show the original's occasional 5 ms frames in the heavy songs, which still fit within a 240 Hz frame.
- Each logger adds a little work per frame. The original runs one interpreted script callback per frame (a few µs), and
  RM Engine does one mutex-guarded `Vec` push. At 3000–4000 FPS the callback may cost the original a few percent, so
  the menu gaps could be slightly smaller than shown.
- The original connects to Discord Rich Presence (on by default). RM Engine has no Discord Rich Presence.
- The original's start-up includes its preloader caching assets. RM Engine opens `assets.pak` and loads per scene.

## Legal

The code is a derivative of Funkin' source code, used under the Apache License
2.0 (see `LICENSE-APACHE` and `NOTICE`). "Friday Night Funkin'" is a trademark of
The Funkin' Crew Inc. This project is unaffiliated. The game's assets are under a
separate license and are never redistributed by this project.

Video decoding uses [OpenH264](https://github.com/cisco/openh264) (BSD-2-Clause),
compiled from source. Cisco's H.264 patent licence covers only its own prebuilt
binaries, so builds of this project don't carry it.
HEVC cutscenes are decoded by [libde265](https://github.com/strukturag/libde265)
(LGPL-3.0-or-later), whose source is included in `crates/de265-sys/libde265` and
linked statically. Under the LGPL you may rebuild the game against a modified
libde265 from that folder. VP9 cutscenes use [rusty_vp9](https://crates.io/crates/rusty_vp9)
(Apache-2.0). All decoders are built into the game, so no codec downloads are needed.
