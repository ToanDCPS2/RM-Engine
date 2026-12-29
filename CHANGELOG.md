# Changelog

Every release of RM Engine, newest first.

## 0.7.1

3D stages and characters, installs straight from shared folders, an easier way back to the launcher, and a long list of
fixes that came from playing Psych Engine mods from start to finish. This is still an experimental pre-release.

### Before you update to 0.7.1

- **Convert your Psych mods again.** Most of the fixes below are made while a mod is converted, so a copy converted by
  0.7.0 keeps its old problems. Convert the original again in the launcher or the mods menu. Your saves carry over as long as
  the mod's folder keeps its name.
- **Setup only runs when there's no `game/` folder next to the program.** If you unpack 0.7.1 into a new folder, move your
  old `game/` and `mods/` folders into it first, or setup will download the game again. The launcher's Update button keeps
  them where they are. Your settings and scores carry over either way.
- **The launcher's Update button only replaces the program.** The example mod's new 3D stage and characters come with the
  full download.

### Launcher and mod browser

- **New: Refresh button** above the mod list, and **F5**. Put a mod's folder in `mods/` while the launcher is open, press
  Refresh, and it appears. A message says how many mods were found or are gone.
- **New: Escape on the main menu goes to the launcher** (so does Backspace). It opens there even with "Skip the launcher next time" on, and
  stays in fullscreen if the game was. The game starts afresh from there, so mods you switch on load everywhere. It used to go back to the title screen.
- **New: F11 works in the launcher**, or whichever key you've set for fullscreen.
- **New: mods shared as a folder of loose files can be installed.** The launcher looks inside a Google Drive or MediaFire
  folder, and the folders in it. If there's a mod there, it's listed as one item and every file is downloaded, with progress and
  Cancel. Programs are skipped, and the "not checked by GameBanana" warning still comes first.
- **Loose files get a folder of their own.** A mod with no folder around it goes into one named after the mod, whichever
  site it came from.
- **One GameBanana page can have several mods installed**, such as a part 1 and a part 2. Install, Update and Uninstall act
  on the file you've picked.
- **Install picks the newest file.** It used to take whichever was listed first, which could be an old version. Much smaller files are
  passed over, since those are usually patches, and a folder known to hold a mod comes before a zip that could be anything.
- **A note in the browser** says that mods are only tested against their latest version.
- **Nine more recommended mods**, played and checked: *Hypno's Lullaby v2 full Port*, *V.S. Updike V2*, *Weegeepie*, *VS Garcello Psych Engine Port*,
  *Vs. bbpanzu Tord Psych Port*, *V.S. Whitty - Definitive Edition*, *FNF: Madness Vandalization*, *VS Zardy - Psych Engine Port* and
  *The Holiday Mod* (both parts).

### 3D stages and characters

All of this is new, and it's separate from 2D stages: a song only uses it when it plays on a 3D stage.

- **3D stages.** Models, built-in shapes, sun, point and spot lights, sky, fog and glow, in `stages3d/<id>/stage3d.json`. Models can be
  glTF (`.glb` or `.gltf`, what Blender exports) or `.obj`.
- **Every 2D character works on them**, as a flat cutout standing in the room at the angle you give it. The stage's lights
  tint them, they cast shadows, and they can stand behind things.
- **3D characters.** A model with bones, in `characters3d/<id>/character3d.json`, with an animation for each of the game's poses.
  They can be made in Blender or posed in the editor.
- **Three kinds of lighting**, picked in the options: shadow maps (only the sun casts shadows), screen space (lamps cast them too, and
  corners darken) and ray traced (true shadows and bounced light). Ray tracing needs a fast graphics card, but not one with
  ray tracing hardware.
- **Named cameras.** A chart's camera event can cut or glide to any camera placed in the stage, and scripts can with `cam.focus`.
- **What scripts draw stays flat**, in front of the 3D picture. Scripts can't move the stage's own objects or lights yet.

### Editors

- **New: 3D stage editor**, in the debug menu.
  - Fly with WASD, Q and E (Shift goes faster). Move, turn and scale things with handles and snapping.
  - Drop a model on the window to bring it in. It asks who made it, and keeps the credits in the stage.
  - Things can float, spin, drift or hop on the beat, and lights can flash with it.
  - World light presets from Bright down to **Lights only**, a brightness slider, and a "Casts shadows" switch on every light.
  - Try the stage with a song and come straight back.
- **New: 3D character editor**, in the debug menu.
  - Bring in a model: it's sized and stood on the floor for you.
  - Click a bone and drag its rings to pose it, on a timeline. Copy, paste and mirror poses, use a model's own
    animations, and move its face with sliders if it has face shapes.
- **Chart editor:**
  - **Set for:** the cast, stage and note skin can be for every difficulty or only the open one.
  - **Plays in:** pick the difficulties an event plays in.
  - **Whose turn:** for a camera event aimed at the girlfriend's spot, which side is singing.
  - **Stage lights:** an event that darkens the stage and gives the characters a colour.
  - **Stars:** the difficulty rating Freeplay shows, next to the album.
  - Psych's **Hey!** is in the note kinds, and a 3D stage's cameras are in the camera event's list.
- **Testing a stage** now says "Return to Stage Editor" in the pause menu.

### Options

- **The live preview runs a real song.** Each option now shows what the game really does with it, by playing a small scene with the same code.
- **New: 3D Graphics section.** Match 2D Anti-Aliasing, 3D MSAA, 3D Supersampling, 3D FXAA, 3D Lighting (Shadow Maps, Screen Space or
  Ray Traced; Screen Space at first) and Ray Tracing Quality.
- **Quant Notes light up the strumline too.** Each arrow, splash and hold glow takes the colour of the note it hit. Your
  own note colours are off while it's on, and come back when you turn it off. Drum Mode and pixel songs keep their own colours.
- **Colored Health Bar decides for mods as well.** Off, the bar is red and green in every song. On, it uses the
  characters' colours or the ones the mod picks.
- **Fixed: Override Skin did nothing.** The chosen skin wasn't found, so your note skin and colours never showed in songs.
- **Flashing Lights** says what it really does: with it off, menus don't flash, and neither do songs that check the setting.

- **There's an easter egg** hidden in the options.

### Gameplay and sound

- **MP3 songs play**, next to OGG, and so do sounds that are really a video saved as `.ogg`.
- **Fixed: sound stopping for good** when Windows switched to another output, such as headphones being plugged in. The song could freeze. It
  now carries on with the new output.
- **One kind of hold trail everywhere.** Songs from every engine use RM Engine's own trails, which end where the hold does.
- **The hold glow** no longer plays on holds too short for their trail to be seen.
- **Songs that skip the countdown** wait for their cutscene before they start.
- **Safer mod saves.** Each mod's save keeps a backup, is written between songs and not only on closing, and brings lists back as they were.

### Psych Engine mods

- **New: copy-over mods.** Mods from before mod folders, made to be copied over the game's own files, convert into new songs and
  characters next to the originals. Only what their songs use is kept, and each character gets a sheet and an icon of its own.
- **Older Psych mods:** features Psych had built in up to 0.5 now convert too, which *The Holiday Mod* (0.5.1) needed.
- **Difficulties can differ.** One with its own characters, stage, note skin or events keeps them.
- **Freeplay:** converted mods get a "PSYCH MOD" or "FNF MOD" album when they bring none, and stars from how many notes you hit (one for every 75, from 1 to 15). A
  P-Slice mod's own albums and ratings are kept.
- **A mod's own options menu** drawn by a script becomes a page under Options > MODS. The two stay in step, and options like Downscroll
  there only change that mod's songs.
- **Original mod issues.** When a mistake is the mod's own and shows in Psych too, it's left alone, and `conversion-report.txt` starts
  with a list of what its developer has to fix.
- **A mod's songs use that mod's files first.** Two mods with files of the same name no longer mix.
- **Notes:**
  - Notes with a picture of their own, given by a script, show it, and can be mirrored.
  - Scripts can make notes, give them to the other side, add lanes, recolour or speed up single notes, and judge notes themselves.
  - Notes moved along with their lane are no longer moved twice, and notes that fly out of the arrows do.
  - "Hey!" notes play the pose. Note splashes are no longer doubled in some songs.
- **Characters:**
  - Second idles that keep a character moving between beats play.
  - A girlfriend as the opponent stands where Psych puts them, and the usual one is hidden behind them.
  - The player stands in front of the opponent on built-in stages where both share a layer.
  - Scripts can size a character by width and height, and measure them again.
- **Camera:**
  - Sections sung by the girlfriend's spot remember whose side they're on, so scripts and the camera agree.
  - It turns to each singer at the same moment as Psych's, and moves more smoothly.
  - Numbers with stray letters in a chart ("670s") are read as Psych reads them.
- **Icons:** scripts can change them, show another face and make their own. Icons of odd sizes aren't cut up, and they bounce around the same spot as Psych's.
- **Timing:** scripts know the song's length while they load, and hear the song start before the first beat.
- **Sprites:** an event that remakes one of the stage's sprites starts it afresh in the right place, scaled sprites keep their animations lined up, and
  colours with leading zeros convert properly.
- **Game over:** videos started by dying play over it, Enter skips them, and flashes, centring and custom exits work.
- **BOTPLAY** shows in Psych songs, in front of the arrows.
- **Scripts:** they can read and change each other's variables, timers with several jobs no longer mix them up, Psych variables a
  script changes are remembered, and a story intro isn't shown again after a retry.

### The Mixtape API

- **42 more names**, 657 in all. The largest groups:
  - **Notes:** `strum.new_note`, `strum.add`, `strum.remove`, `strum.coming`, `add_lane`, and `skin`, `speed`, `hue`, `saturation`, `brightness`,
    `can_hit`, `no_splash` and `flies_out` on a note. `lane`, `kind`, `player`, `hit` and `rating` can be set.
  - **Characters:** `parallax`, `pose_time`, `frame_count`, `health_color`, `update_size` and `icon`.
  - **Camera:** `cam.turn` (whose turn it is) and `clear_fade`.
  - **Sprites:** `sprite.icon`, `clip`, `place` and exact animation offsets.
  - **The rest:** `scripts.get_in` and `scripts.set_in`, `song.can_reset`, `screen.camera`, a sound's `length`, `game_over.center_player`, the
    `hold_miss` event, and icon names and faces on the HUD.
- **Mod settings can do more.** In `settings.json`, `save` keeps a choice in the mod's own save, `option` switches one of the game's options in that
  mod's songs, and `turns_off` unchecks other choices.
- [The reference](crates/mixtape-api/reference/README.md) covers them all.

### The example mod

- **Bopeebo now plays on a 3D stage** with a 3D Boyfriend and Daddy Dearest. Open them in the 3D editors to see how they're made. The factory's models are by
  AlefranDev (CC0), and the characters are fan-made models under CC BY 4.0, credited in the mod.

### Known issues in 0.7.1

- **Ray traced lighting** is slow on High, and the first song that uses it takes a few seconds longer to load. A 3D character
  casts a shadow from the sun but not from other lights there.
- **3D characters** lower the frame rate noticeably.
- **Hypno's Lullaby:** its Hell mode has only been tried in one song.
- **Mods split over several files:** installing both parts through the launcher hasn't been tested, nor have MediaFire folders.
- Most mod checks were made with botplay and against the mod's own scripts, not always side by side with Psych Engine.

## 0.7.0

The biggest release so far, and an experimental one. The idea behind it: **the
engine speaks one language.** Whatever comes in (the game's own files, a V-Slice
mod, a Psych Engine mod) is converted once into RM Engine's own formats and its
own scripting API. Nothing plays through a layer pretending to be another
engine, apart from the few pieces listed under [What isn't native yet](#what-isnt-native-yet).

### Before you update

- **Setup runs again.** 0.6.0 kept the game's files in one `assets.pak`. That
  file isn't read any more. The files now live in an open `game/` folder next to
  the program. Setup makes it by downloading them (about 800 MB), or straight
  from your own installed copy of the game if it was set up from one. You can
  delete `assets.pak` afterwards.
- **Mods have to be converted again.** A mod converted by 0.6.0 or older no
  longer loads: convert the original mod again, in the launcher or the mods
  menu. A mod written for RM Engine itself (or converted from V-Slice) can be
  updated with the same Convert button. Both places mark such mods as old and say which it needs.
- **The launcher's Update button only replaces the program.** The new example
  mod comes with the full download.
- **Your settings carry over.** The four HUD styles are gone, so a saved one
  becomes the closest set of the new HUD options.

### The Mixtape API

- **New: one scripting API, in plain names.** `player.play("hey")`,
  `cam.shake(0.02, 0.3)`, `stats.health`, `strum.player.lane(2).angle`. It has
  615 names in 30 groups (a handful still marked as planned): songs, stats, cameras, characters, notes, strumlines,
  sprites, text, HUD, sounds, videos, shaders, tweens, timers, input, saves,
  screens, dialogue, options, game over, Freeplay and more. No name from another
  engine is part of it. [The reference](crates/mixtape-api/reference/README.md)
  lists them all.
- **Scripts are plain files of blocks.** `on beat(e) { … }` runs before the
  engine acts and can stop it with `e.cancel()`; `after note_hit(e) { … }` runs
  once it has acted. `e.stop()` keeps later scripts from hearing an event. No
  classes or imports needed.
- **The folder says when a script runs.** Next to a song it runs in that song, in
  a difficulty's folder only on that difficulty, and next to a stage, character,
  note kind or event only with that thing. In `shared/scripts/` it runs in every song.
- **Character scripts have `self`**, which is that character wherever they stand.
- **Time in seconds or in beats.** Any duration takes a plain number of seconds,
  or `beats(2)` / `steps(3)`, which follow the song's tempo.
- **Fields can be set without `mut`** on things of the engine's (sprites, text,
  characters, cameras).
- **Names worked out while running** go through `get`, `set` and `find`.
- **Script-made things:** sprites (animated by themselves when a sheet sits next
  to the picture), solid rectangles, groups, endless tiled pictures, trails, A-Bot
  speakers, visualizers, checkboxes, masks, copies of a sprite, videos on a
  sprite, scrolling text, the menus' bold letters, new camera layers and pop-up screens.
- **Scripts can work together:** `shared` values, `scripts.call`,
  `scripts.call_in`, and `scripts.load` / `scripts.stop` for scripts that start mid-song.
- **Saves, per mod**, with `save.get` and `save.set`, and the mod's own options
  with `mod.setting`.
- **Menu scripts:** a week, a dialogue box or conversation, Freeplay's DJ,
  Freeplay's backing card, a song's Freeplay entry and a character's unlock rule can each have one.
- **`song.load`** goes to another song, **`song.time`** can be set, and
  `song.skip_countdown`, `song.can_pause`, `song.finish` and `song.restart` control how a song runs.
- **Mixtape fixes:** an `if` or `match` followed by a line starting with `(` or
  `[` is no longer read as a call, and `remove(0)` on one of the engine's lists removes by place, not by value.

### The script console

- **New: press `~`** in a song (or in any menu but the main one, where that key
  opens the debug menu) and type a line of Mixtape. It runs inside the song's scripts.
- `help cam.shake` explains any name, Tab completes names, and a typo gets a
  "did you mean".
- A line without `;` shows its value. Script prints, script warnings and the
  game's own warnings show up in it, in colour.
- Up/Down recall earlier lines, PageUp/PageDown scroll, Ctrl+V pastes, Ctrl+L
  or `clear` empties it. The game and its sound freeze while it's open.

### Native formats

- **New song, character and stage files**, in readable JSON. The game's own files are
  converted into them too, so the base game and mods work the same way. Note skins and weeks
  keep the official game's shape for now, in the new folders.
- **One folder per thing**, with its files and scripts beside it:
  `songs/<id>/`, `characters/<id>/`, `stages/<id>/`, `skins/<id>/`, `notes/`,
  `events/`, `weeks/`, and `shared/` for everything else. `mod.json` describes the mod.
- **Songs:** every variation and difficulty in one `song.json`, in beats, a note
  as short as `[4.0, 2]`.
  - The file holds any number of strumlines, each with its own key count. In play the game still shows two.
  - Each song has its own **rules**: health per rating, misses, stray presses and holds, and
    optionally timing windows and scores. Converted songs keep their engine's values.
  - A song can **force player options** on or off (scroll direction, splashes, HUD parts and so
    on), or leave them to the player. Flashing lights can only be forced off.
  - A song can say whose Freeplay list it's in.
- **Characters:** positions measured from the feet, so one file fits every slot.
  - Drawn facing, and whether the other side keeps the art or mirrors it (and
    swaps left and right). An animation can have its own offset for when it's mirrored.
  - Camera drift: how much the character moves with the camera.
  - Camera and mouth points, dance pattern, how long a sing pose holds, health
    bar colour, icon and game over set.
  - **Singing during another animation** ("ugh", "hey"): finish it first, or interrupt it.
  - Sprite sheets and Adobe Animate atlases can be mixed in one character.
- **Stages:** layers with depth, plus blend, tint, skew, flip and smoothing per item.
  - **Camera nodes:** player, opponent and spectator are always there, and you can add
    your own for the chart's camera event to aim at.
  - The beat bop (how often, how strong, when it starts, added or multiplied, its
    limit), the follow speed, and how fast the zoom settles back.
  - "Zooms stay until the next one".
- **Note skins:** one `skin.json` for notes, receptors, holds, splashes, hold
  covers, countdown and rating popups. Psych mods' skins are turned into it too.
- **Mods can also bring** their own options (`settings.json`), credits
  (`credits.json`) and title screen layout (`shared/title.json`), and be off by default (`off_by_default`).

### Setup and the game folder

- **`assets.pak` is gone.** Setup converts the game's files straight into
  `game/`, built under another name and swapped in once it's complete.
- **Pictures, audio and video are copied as they are**, so nothing loses quality.
- **All 114 of the game's own scripts are converted** to Mixtape API scripts on
  your PC. If a later version converts them better, that happens by itself at
  the next start, and scripts you edited are kept in `game/old-scripts`.
- **Fixed:** a downloaded picture and sheet with the same name could overwrite each other's unfinished file.
- **Fixed:** text overlapping on the setup screen's "what gets downloaded" page.
- **New logo and look:** the setup screen has a glassy blue, steel and green style,
  the logo says RM Engine, and the launcher and mods menu use its green instead of orange.
- The old command-line option for running from an installed game's folder without converting it (`--reference`) is removed.

### Editors

All of them are in the debug menu (`~` on the main menu). The chart, stage and
character editors were rebuilt from nothing in a glass style over FNF menu art, with
their own interface sounds and the chart editor's music when idle. The old ones are gone.

- **Chart editor** (also **7** during a song):
  - V-Slice's checkerboard snap grid, for the events column too, with bar and beat lines.
  - A waveform behind each side's lanes from that side's own voice track.
  - Icons above each strumline, a strumline sidebar, a minimap of the song and an inspector for notes and events.
  - Song settings: game rules (start from RM Engine's, V-Slice's, Psych's or
    Codename's), forced player options, strumlines, audio, cover art and Freeplay list.
  - The mod's own events, searchable, with their default settings. Events on one beat sit side by side.
  - Enter plays the song from the editor and 7 comes back.
- **Stage editor:**
  - Drag items, characters and camera nodes. A frame shows exactly what the camera sees.
  - Layers with show, hide and lock, a parallax preview, a bop preview at any
    tempo, and testing with a song.
- **Character editor:**
  - Animations grouped by use, a frame strip, a faint idle pose and onion skin for lining poses up.
  - Both sides at a glance, points, icon, health bar colour (or picked from the icon) and game over set.
  - Imports Psych Engine characters (File menu, or drop the file on the window). Tests in a song.
- **New: modchart editor.** Keyframes for a song's eight arrows on a beat timeline
  (place, angle, size, opacity and easing), with the song and its notes playing.
  Saved modcharts play by themselves whenever the song does.
- **New: dialogue editor** for V-Slice conversations and Psych dialogue, with the
  line shown as the game draws it and playback from any line.
- **Removed with the old chart editor:** opening and saving `.fnfc` files, and importing
  old FNF, osu!mania and StepMania charts. They'll need to come back in the new one.

### HUD, options and graphics

- **One HUD with options instead of four styles.** The Psych, Leather and Forever
  HUDs are gone. In their place, in the new HUD tab:
  - **Time Bar:** off, time left or song name, with a length from 20% to 100% of the screen.
  - **Colored Health Bar**, from each character's file or their icon.
  - **Show** Score, Misses, Accuracy, Rating, FC Status, Combo and Notes per Second, in one line under the health bar.
  - **Judgement Counter** down the left side.
- **New options menu:** categories in a bar along the top, options down the left,
  and a live preview on the right that shows each change as you make it. Controls,
  offsets, strumline position, note skin and mods' options are pages in the same screen.
- **New option:** Disable Reset Key.
- **Note skin page:** a colour wheel and brightness bar you can drag, and hex colours you can type.
- **New graphics options:** Mipmaps, MSAA (2x, 4x, 8x), Supersampling and FXAA, all off at first.
- **AV1 videos play**, next to H.264, HEVC and VP9.
- **Shaders:** filters on script-made cameras and on cameras that cover part of the
  screen, true/false uniforms, and a picture a shader was never given reads as black, as in OpenGL.
- **Fixed:** the Screen blend mode; pictures too big for the graphics card (they're shrunk to
  fit instead of failing); thin letters like "I" drawing grey.
- **The music visualizer** is retuned, so its low bars no longer sit at the top.

### Base game

- **All 60 songs and mixes were run automatically**, from the start and from the middle, and the script errors that turned up were fixed.
- **Fixed: a crash on Windows when picking Pico** in character select.
- **Fixed:** A-Bot's eyes missing or doubling a turn; Nene's speaker not appearing in the Pico
  versions of Spookeez and South, and the lightning there; Otis's muzzle flashes in Stress (Pico);
  Pico's explosion death; the dialogue music in Senpai (Pico).
- **Pico is unlocked from the start** in preview builds.
- Freeplay's backing card glow pulses to the beat.
- Freeplay no longer offers Stress's internal shooting chart as a difficulty.

### Psych Engine mods

- **Lua and Haxe (`.hx`) scripts both become Mixtape API scripts.** The 4,300-line
  layer that acted like Psych underneath converted mods is deleted.
- **The converter does the maths:** positions, camera points and offsets are worked out
  once, when the mod is converted, so things land where they did in Psych.
- **Older mods too:** Psych 0.6, 0.7 and 1.0 mods go through the same converter.
- **A mod's scripts stay in its own songs**, unless it says it runs globally. Settings a mod changes apply only in its songs.
- **Weeks and Freeplay:** week icons and locks; songs in no week stay hidden when the mod has weeks;
  songs with difficulties of their own are listed; Pico mixes go to Pico's Freeplay; a
  difficulty with no Freeplay picture uses the mod's own.
- **Mod settings and credits** convert into the options menu and a credits screen of the mod's own.
- **A mod that asks for the engine's version** gets RM Engine's.
- **Looks and motion, matched to Psych:**
  - Health bar position and fill, icon placement and bounce, icons of any size.
  - Combo number motion, countdown pictures (with a mod's own), and no arrow fade when the countdown is skipped.
  - Hold trail width and scale, note splash placement, pixel note skins and pixel splashes.
  - The mod's own `vcr.ttf` in the HUD, hard-edged scaled text, a whole-number score.
  - Dialogue text height and speech bubble size, as in Psych 1.0.4.
  - Built-in characters stand where Psych puts them, and arrows start at Psych's places.
  - A-Bot has his pupils and visualizer.
- **Timing and camera, matched to Psych:**
  - Steps, beats and sections run before the notes and events at the same moment.
  - Notes repeated in a chart are dropped.
  - The camera follows each section, but no longer takes over from a script's or an
    event's own move, nor after the song has ended.
  - The zoom stays where it was at the moment of death, and tweens and timers stop there.
- **Fixed for every converted mod:** scripts waiting for a sound to finish never heard back; videos on a sprite
  weren't shown behind other things; a song's music couldn't be faded or turned down by a script; sounds kept
  playing after leaving the song or a mod's menu; late HUD sprites were drawn in the wrong order; sprite groups lost their position.
- **Stray key presses** cost nothing in songs with no notes for the player (such as a mod's menu built as a song). Everywhere else your Ghost Tapping setting decides.
- **The pause key** no longer closes a scripted pause menu the moment it opens.

### V-Slice and Codename mods

- **V-Slice mods** go through the same script converter as the base game, into the new layout.
- **Only one Codename mod can be on at a time.** Each replaces the game's HUD and shared art, so two of them mixed.
  Switching one on switches the other off, in the launcher and the mods menu. Other kinds still combine.
- Codename support is still experimental, and still runs through a script layer (see below).

### Launcher and mod browser

- **New: Recommended Mods tab.** Mods checked against their original engine that run fully, or nearly so with minor
  issues. The first two are *Girls Night* and *Aura Funkin': at South America*.
- **Mods hosted on MediaFire and Google Drive can be installed.** GameBanana doesn't check those files, so a
  warning comes first. Files behind a sign-in or a human check open in your browser instead.
- **An upload that's only a note with a link** offers what the note links to.
- Mods made by an older RM Engine are marked, with what to do about them.

### The example mod

- **RM Engine Showcase is rewritten** for the new formats and the Mixtape API. The three songs have the same
  effects as before, in plain scripts you can copy: `songs/<song>/nightmare/showcase.tape`. It's still off until you turn it on.

### What isn't native yet

- Codename mods' scripts run through a compatibility layer.
- A V-Slice mod's script that the converter can't turn into Mixtape API blocks keeps
  its V-Slice class names, and runs through the engine's older class support.
- A few menu parts (the story menu's levels, Freeplay's backing cards) still have class scripts inside the engine.

### Known issues

- **Mods:** many script-heavy mods still have things missing or out of place. `conversion-report.txt` in a converted
  mod lists what couldn't be converted. Only the recommended ones have been compared side by side with their engine.
- **Hypno's Lullaby** (Psych) is in progress: its menus and first songs play, but some of its videos don't, and the rest hasn't been checked.
- **Performance Mode** turns off every script and camera shader, by design.
- **Lightly tested:** the results screens and Pico's Freeplay with the new scripts, gamepads, and the Linux build.
- The editors can't open `.fnfc`, osu!mania or StepMania charts (see *Editors*).

## 0.6.0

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

## 0.5.4c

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

## 0.5.4b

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

## 0.5.4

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

## 0.5.1b

A quick fix on top of 0.5.1.

- **Fix:** Ctrl+V pastes into the mod browser's GameBanana link box and
  search box on Windows (it only worked where the keyboard sent a control
  character), and Ctrl+Backspace erases a word there.

## 0.5.1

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

## 0.5.0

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

## 0.4.0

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
  in [PERFORMANCE.md](PERFORMANCE.md).

### Housekeeping

- `.gitattributes` marks the vendored libde265 as vendored, so GitHub leaves
  it out of the language stats.
- New environment variables: `RUSTED_MIC_NO_LAUNCHER` (skip the launcher)
  and `RUSTED_MIC_MODS_DIR` (use another mods folder).

## 0.3.1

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

## 0.3.0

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
  (H.264 via OpenH264, HEVC via libde265, VP9 via rusty_vp9, AV1 via rav1d; MP4 and MKV;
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
