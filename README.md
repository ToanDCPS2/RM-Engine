# RM Engine

**RM Engine** is an unofficial custom engine for [Friday Night Funkin'](https://github.com/FunkinCrew/Funkin),
written in Rust, for Windows and Linux. It plays the real game and its mods, with its own
file formats, its own editors and its own scripting language, **Mixtape**.

> **Version 0.7.1 is an experimental pre-release.** Things are missing, and some mods don't look right yet.
> See [Known issues](#known-issues), [What's new in 0.7.1](#whats-new-in-071) for every change, and the [changelog](CHANGELOG.md) for older versions.

> **RM Engine doesn't include the game's files.** This repository and its releases contain **no game assets**: no
> art, music, sounds, charts, fonts or videos. They belong to The Funkin' Crew, and their licence lets nobody
> else distribute them. On first launch RM Engine offers to download them for you, straight from The Funkin'
> Crew's own public repository ([FunkinCrew/Funkin.assets](https://github.com/FunkinCrew/Funkin.assets), the
> 0.8.6 release, about 800 MB), once you've read and agreed to their licence, together with Psych Engine's
> dialogue box files from [ShadowMario/FNF-PsychEngine](https://github.com/ShadowMario/FNF-PsychEngine).
> The example mod's 3D models are fan-made or public domain, under licences that allow sharing them.
> Please support the original game on [itch.io](https://ninja-muffin24.itch.io/funkin).

**Contents:** [What's new in 0.7.1](#whats-new-in-071) · [The idea](#the-idea-everything-is-native) · [Download](#download-and-run) · [Mods](#mods) ·
[Scripting](#scripting-the-mixtape-api) · [Making a mod](#making-a-mod) · [Editors](#editors) ·
[Options](#options) · [What works](#what-works) · [Known issues](#known-issues) · [Building](#building) ·
[Credits](#credits) · [Legal](#legal)

## What's new in 0.7.1

3D stages and characters, installs straight from shared folders, an easier way back to the launcher, and a long list of
fixes that came from playing Psych Engine mods from start to finish. This is still an experimental pre-release.

### Updating from 0.7.0

- **Convert your Psych mods again.** Most of the fixes below are made while a mod is converted, so a copy converted by
  0.7.0 keeps its old problems. Convert the original again in the launcher or the mods menu. Your saves carry over as long as
  the mod's folder keeps its name.
- **Setup only runs when there's no `game/` folder next to the program.** If you unpack 0.7.1 into a new folder, move your
  old `game/` and `mods/` folders into it first, or setup will download the game again. The launcher's Update button keeps
  them where they are. Your settings and scores carry over either way.
- **The launcher's Update button only replaces the program.** The example mod's new 3D stage and characters come with the
  full download.

### New in the launcher and mod browser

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

### New in the editors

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

### New options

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

### Better Psych Engine mods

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

### New in the Mixtape API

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

### Known issues in this version

- **Ray traced lighting** is slow on High, and the first song that uses it takes a few seconds longer to load. A 3D character
  casts a shadow from the sun but not from other lights there.
- **3D characters** lower the frame rate noticeably.
- **Hypno's Lullaby:** its Hell mode has only been tried in one song.
- **Mods split over several files:** installing both parts through the launcher hasn't been tested, nor have MediaFire folders.
- Most mod checks were made with botplay and against the mod's own scripts, not always side by side with Psych Engine.

## The idea: everything is native

Most engines run another engine's mods by imitating that engine while the mod plays. RM Engine doesn't. Whatever
comes in is **converted once**, into RM Engine's own formats and scripts, and from then on it's an RM Engine mod
like any other.

```
the original game  ─┐
V-Slice mods       ─┤                 songs, characters, stages, skins, weeks
Psych Engine mods  ─┼─►  converted  ─►  in one format, one folder per thing
Codename mods      ─┘      once        scripts in one language, one API
```

What that means in practice:

- **One way to do each thing.** A Psych mod's Lua, its Haxe scripts and the base game's own scripts all end up as the
  same kind of Mixtape script, calling the same functions. Learn it once and you can read, fix or change any mod.
- **The differences are settled up front.** Engines measure positions, move cameras and score songs differently.
  The converter does that maths, and what's left goes in the file as a plain setting (a song's health rules, a
  character's mirroring, a stage's beat bop), so a converted song keeps the feel of the engine it came from.
- **You can open all of it.** The base game sits in `game/` in the same layout as a mod, as readable JSON and
  scripts, and the editors work on everything.
- **When something can't be converted, it says so.** Each converted mod has a `conversion-report.txt` listing what
  was left out. The fix is to give RM Engine that feature, not to imitate the other engine.

**Where it stands:** the base game and Psych Engine mods are fully native. V-Slice mods are too, except for scripts the
converter can't handle yet, which run through older class support. Codename Engine mods still use a script
layer of their own.

## Download and run

1. Download the archive for your system from the [latest release](https://github.com/ToanDCPS2/RM-Engine/releases) and
   unpack it into its own folder:
   - **Windows:** `RMEngine-0.7.1-windows-x64.zip`. Made for Windows 11; Windows 10 should work but is untested.
   - **Linux:** `RMEngine-0.7.1-linux-x64.tar.gz`. It needs ALSA, GTK 3, libudev, X11 or Wayland, and glibc 2.43 or
     newer (Ubuntu 26.04 or a similarly recent distro). On an older one, [build it yourself](#building).
2. Run `RMEngine`. The setup screen downloads the game's files and converts them into the `game/` folder next to the
   program. This happens once. (To use a copy of the game you have installed instead, see
   [the command line](#command-line).)
3. The launcher opens: turn mods on or off, change settings, then press Play. Escape on the main menu brings you back to it. Tick "Skip the launcher next time" to
   go straight to the game from then on.

**Coming from 0.7.0?** Move your old `game/` and `mods/` folders in next to the new program, or setup will download the
game again. Then convert your Psych mods again.

**Coming from 0.6.0?** Setup runs again, `assets.pak` can go once it's done, and converted mods need
converting again. [Before you update](CHANGELOG.md#before-you-update) has the details.

**Controls:** WASD or the arrow keys, or a gamepad. Change them in Options > Controls.

| Key | Does |
|---|---|
| Enter, P or Esc | Pause |
| Esc | Back to the launcher (main menu) |
| R | Reset (Options can turn it off) |
| `-` / `=` / `0` | Volume down / up / mute |
| `-` and `=` together | Botplay |
| F3 / F6 / F11 | Screenshot / debug display / fullscreen (F11 in the launcher too) |
| F5 | Look for new mods (launcher) |
| Tab | Mods menu (main menu), character select (Freeplay) |
| 7 | Chart editor on the song that's playing |
| `~` | Debug menu with the editors (main menu), script console (anywhere else) |

## Mods

- **Get them** from the launcher's **Mod browser**, which finds mods on [GameBanana](https://gamebanana.com), installs and
  converts them. The **Recommended** tab lists the ones checked to run fully, or nearly so with minor issues.
- **Or bring your own:** put the mod's folder in `mods/`, then press **Convert** on its row in the launcher, or **C** in the
  mods menu. That makes `<Mod> (RM Engine)` next to it and leaves the original alone. If the launcher is already open, press
  **Refresh** first.

| Kind | Support |
|---|---|
| **RM Engine** | Plays as it is |
| **Psych Engine** (0.5, 0.6, 0.7 and 1.0) | Converted: songs, characters, stages, weeks, note skins, menu art, settings, credits, Lua and Haxe scripts |
| **V-Slice** (the official game, 0.5 and later) | Converted: everything in its layout, scripts included |
| **Codename Engine** | Experimental: songs, characters, stages and in-song scripts. Scripted menus aren't supported |
| **Copy-over mods** (files to put over the game's own) | Converted into new songs and characters next to the originals |
| Mods with their own `.exe` | Only what's in their files; code built into the program can't be read |

- **Load order:** when two mods change the same file, the later one wins. Set the order in the launcher or with `[` and `]`
  in the mods menu. The game restarts when you leave that menu if you changed anything.
- Several mods can be on together, but only one Codename mod, since each replaces the whole HUD.
- A Psych mod's scripts and setting changes stay in its own songs, and its songs use its own files before any other mod's.
- Mods hosted on Google Drive or MediaFire install too, as an archive or as a shared folder of loose files.

## Scripting: the Mixtape API

Mixtape reads a bit like Rust and forgives like a scripting language, and its error messages say how to fix things. This is a
whole script. Save it as `songs/bopeebo/hello.tape` in a mod and it runs in that song:

```rust
// Zoom in and say hey on beat 8.
on beat(e) {
    if e.beat == 8 {
        cam.zoom_to(1.3, #{ beats: 2, ease: "sine_in_out" });
        player.play("hey");
    }
}

// Every hit makes that arrow hop. `after`: once the hit has counted.
after note_hit(e) {
    if !e.note.player { return; }
    let arrow = strum.player.lane(e.note.lane);
    arrow.y = arrow.home_y - 12.0;
    tween.to(arrow, #{ y: arrow.home_y }, beats(0.5), #{ ease: "quad_out" });
}
```

- **`on` runs before the engine acts**, and `e.cancel()` stops it from acting. **`after` runs once it has.**
- **Times** are in seconds, or in beats with `beats(2)`.
- **Try things live:** press `~` during a song, type a line and press Enter. `help cam.shake` explains a name, and Tab completes one.

[**The API reference**](crates/mixtape-api/reference/README.md) lists all 657 names, and
[the language guide](crates/mixtape/README.md) covers Mixtape itself. The best place to start is the example mod that comes
with the game, **RM Engine Showcase**: three songs of modcharts, shaders, particles and text, one of them on a 3D stage, written to be copied. It's off
until you turn it on.

## Making a mod

A mod is a folder in `mods/`, with a folder for each thing in it:

```
mods/My Mod/
  mod.json                         { "title": "My Mod", "version": "1.0.0", "rm_engine": "0.7.1" }
  songs/<id>/song.json             every variation and difficulty, beside the audio
  songs/<id>/*.tape                scripts for that song
  songs/<id>/<difficulty>/*.tape   scripts for one difficulty
  characters/<id>/                 character.json, its sheets, icon.png, scripts (`self` is the character)
  stages/<id>/                     stage.json, its pictures, scripts
  stages3d/<id>/                   a 3D stage: stage3d.json and its models
  characters3d/<id>/               a 3D character: character3d.json and its model
  skins/<id>/                      a note skin: skin.json and its pictures
  notes/<kind>/  events/<name>/    scripts for a kind of note, or a chart event
  weeks/<id>.json                  a story week
  shared/scripts/*.tape            scripts for every song
  shared/scripts/added/*.tape      scripts that wait for scripts.load("name")
  shared/{images,sounds,music,shaders,videos,fonts}/
  settings.json  credits.json      the mod's own options, and its credits screen
                                   (an option's "save" keeps it in the mod's save, "option" switches
                                   one of the game's for the mod's songs, "turns_off" unchecks others)
```

- `game/` has the same layout, so the base game doubles as an example of everything.
- A file at the same path as one in `game/` replaces it while the mod is on.
- `"off_by_default": true` in `mod.json` leaves the mod off until the player turns it on.

## Editors

Press `~` on the main menu.

| Editor | What it does |
|---|---|
| **Chart** | Notes, events, waveforms per side, the song's game rules, player options the song forces. Enter plays it, 7 comes back |
| **Character** | Animations, offsets, mirroring, camera and mouth points, icon, health bar colour, game over. Imports Psych characters |
| **Stage** | Drag items, characters and camera nodes; layers and depth; the camera's zoom, follow and beat bop |
| **3D stage** | Models, shapes, lights, cameras and where the characters stand, flown around with WASD. Reads `.glb`, `.gltf` and `.obj` |
| **3D character** | Poses and animations for a model with bones, and which character it stands in for |
| **Modchart** | Keyframes for the arrows on a beat timeline, with no scripting |
| **Dialogue** | V-Slice conversations and Psych dialogue, shown as the game draws them |

## Options

Every change shows in a live preview beside the list, which plays a real song. What's there beyond the original game's:

- **Gameplay:** Middlescroll, Hide Opponent Notes, Ghost Tapping (off by default, as in the original), Disable Reset Key.
- **HUD:** a time bar (time left or song name), a coloured health bar, a judgement counter, and your pick of score,
  misses, accuracy, rating, FC status, combo and notes per second under the health bar.
- **Notes:** note skins with your own colours, Quant Notes, a 3D note highway, splash opacity, and a strumline position page
  where you can move each lane.
- **Display:** Mipmaps, MSAA, Supersampling and FXAA. **Performance Mode** turns off script and camera shaders for slower PCs.
- **3D Graphics:** anti-aliasing for 3D stages alone, and their lighting: shadow maps, screen space or ray traced.

Settings and scores are saved in `%LOCALAPPDATA%\RM Engine` on Windows and `~/.local/share/RM Engine` on Linux. The launcher's
"Erase saved data" clears them, and leaves the game's files and your mods alone.

## What works

RM Engine is tested against the original game's 0.8.6 release.

| Area | State |
|---|---|
| Gameplay: judgement, scoring, health, holds, ranks | Complete, with the original's PBOT1 scoring and hit windows |
| Songs, stages, characters, events, cutscenes, dialogue | Complete. All 60 songs and mixes were run automatically, from the start and from the middle, without script errors (Spaghetti isn't included) |
| Title, story mode, Freeplay, character select, credits | Complete |
| Results screen, pause menu | Nearly complete |
| Songs and sounds | OGG and MP3 |
| 3D stages and characters | New in 0.7.1. Scripts can't move a stage's objects or lights yet |
| Videos | H.264, HEVC, VP9 and AV1, in MP4 or MKV |
| Shaders | The game's and mods' GLSL, on sprites, cameras and the whole screen |
| Newgrounds features, mobile, Discord status | Not included |

**Accuracy.** Scores, health, timing windows, combos and rank limits follow the original's code. Two things differ on
purpose, so judgement doesn't depend on your frame rate: each key press carries its own time in the song, and hit windows
are updated before presses are judged. A [performance comparison](PERFORMANCE.md) with the original was made for 0.4.0.

## Known issues

- **Script-heavy mods** can have things missing or out of place. Look in the mod's `conversion-report.txt`, or run the game from
  a terminal with `RUST_LOG=warn` to see what went wrong while playing.
- **Only the recommended mods** have been compared side by side with the engine they came from.
- **Codename mods** are experimental: in-song scripts are the goal, and scripted menus don't work.
- **The chart editor** can't open `.fnfc`, osu!mania or StepMania charts at the moment. The old editor could.
- **Shaders not showing?** Performance Mode is on.
- **3D characters and High ray tracing** need a fast graphics card.
- **Lightly tested:** the Linux build, gamepads, the results screens and Pico's Freeplay.
- Starting a song part-way (`--start`) can confuse scripts that expect to have seen the beginning.

## Building

**Windows:** install [rustup](https://rustup.rs) and the *Visual Studio Build Tools* with "Desktop development with C++".
**Linux:** a C and C++ compiler, `pkg-config`, and the ALSA, GTK 3 and libudev development packages. On Ubuntu:

```sh
sudo apt install build-essential pkg-config libasound2-dev libgtk-3-dev libudev-dev
```

Then, on either:

```sh
cargo build --release     # target/release/RMEngine
cargo test --workspace
```

### Command line

```sh
RMEngine                             # setup if needed, then the launcher
RMEngine --skip-launcher             # straight into the game
RMEngine play bopeebo hard           # one song (--botplay to watch, --story for its cutscenes)
RMEngine play 2hot hard --start 110  # from 110 seconds in
RMEngine setup --download            # download the game's files (shows the licence first)
RMEngine setup --path "D:\Games\Funkin"   # convert an installed copy of the game
RMEngine convert "mods/Some Mod"     # convert a mod
RMEngine songs                       # list songs and weeks
RMEngine reset                       # forget where the game's files came from
```

For testing, `RUSTED_MIC_MODS=FolderA,FolderB` loads only those mods (`none` for no mods), `RUSTED_MIC_MODS_DIR` and
`RUSTED_MIC_DATA_DIR` move the mods and data folders, and `RUSTED_MIC_NO_LAUNCHER=1` skips the launcher. (The engine was called
Rusted Mic until 0.4.0.)

### The code

| Crate | What's in it |
|---|---|
| `funkin-game` | The program: rendering (wgpu), audio (cpal), video, menus, editors, launcher, mod converters |
| `funkin-core` | The game's logic with no graphics: charts, timing, scoring, stages, RM Engine's formats |
| `funkin-assets` | Setup, conversion of the game's files, GameBanana downloads |
| `mixtape` | The Mixtape language: parser, bytecode compiler and virtual machine |
| `mixtape-api` | The list of every API name, which the reference, the console's help and the converters are made from |
| `lua2tape`, `hx2tape` | Lua and Haxe scripts to Mixtape |
| `funkin-script` | The object model between scripts and the engine |
| `de265-sys` | libde265, the HEVC decoder |

## Credits

- **Friday Night Funkin'** is made by [The Funkin' Crew](https://github.com/FunkinCrew): ninjamuffin99 (programming),
  PhantomArcade (animation), evilsk8r (art), Kawai Sprite (music) and the
  [many contributors](https://github.com/FunkinCrew/Funkin/graphs/contributors). The game logic here is a translation of their
  code (commit `94ee0f2a9386d80e445be39ee2ed4b4a630cfbac`, the 0.8.7 source). All credit for the game's design belongs to them.
- **Psych Engine** by [Shadow Mario](https://github.com/ShadowMario/FNF-PsychEngine) and its contributors: how converted Psych
  mods look and behave, and the dialogue box, follow its code (Apache 2.0).
- **Codename Engine** by the [Codename Crew](https://github.com/CodenameCrew/CodenameEngine) and its contributors: the Codename
  converter and script layer follow its code.
- **Nightmare Vision** by the [NMV Team](https://github.com/NMVTeam/NightmareVision) and its contributors: Quant Notes follow its
  quant logic and colours.
- **Forever Engine** by [Yoshubs (crowplexus)](https://github.com/CrowPlexus/Forever-Engine-Legacy) and **Leather Engine** by
  [Leather128](https://github.com/Leather128/LeatherEngine), and their contributors: earlier versions had HUDs based on
  theirs, which the HUD options grew out of.
- **flixel-animate** by [MaybeMaru](https://github.com/MaybeMaru/flixel-animate): Adobe Animate atlases are drawn the way it draws them.
- **GameBanana** ([gamebanana.com](https://gamebanana.com)) hosts the mods in the mod browser, through its public API. Each mod
  belongs to its authors, credited on its page.

- **The example mod's 3D models:** the factory from the [Abandoned Factory pack](https://alefrandev.itch.io/117-abandoned-factory-free-assets-pack)
  by AlefranDev (CC0); [bf fnf](https://sketchfab.com/3d-models/bf-fnf-b5d86a31de2f492ea6e0572843152bc2) by samuel.lopes and
  [Daddy Dearest Roblox](https://sketchfab.com/3d-models/daddy-dearest-roblox-ca51acb805bf47578cfb866660608d27) by Boris anderson & Helluva boss,
  both [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), resized and given bones and animations here.

RM Engine is not affiliated with or endorsed by The Funkin' Crew Inc.

## Legal

The code is a derivative of Funkin' source code, used under the Apache License 2.0 (see `LICENSE-APACHE` and `NOTICE`).
"Friday Night Funkin'" is a trademark of The Funkin' Crew Inc. The game's assets are under a separate license and are never
redistributed by this project: don't share your `game/` folder.

Video decoding uses [OpenH264](https://github.com/cisco/openh264) (BSD-2-Clause), compiled from source. Cisco's H.264 patent
licence covers only its own prebuilt binaries, so builds of this project don't carry it. HEVC is decoded by
[libde265](https://github.com/strukturag/libde265) (LGPL-3.0-or-later), whose source is in `crates/de265-sys/libde265` and linked
statically; under the LGPL you may rebuild the game against a modified libde265 from that folder. VP9 uses
[rusty_vp9](https://crates.io/crates/rusty_vp9) (Apache-2.0), and AV1 uses [rav1d](https://github.com/memorysafety/rav1d)
(BSD-2-Clause), the Rust port of dav1d. MP3 is read by [Symphonia](https://github.com/pdeljanov/Symphonia) (MPL-2.0).
All of them are built in, so no codec downloads are needed.
