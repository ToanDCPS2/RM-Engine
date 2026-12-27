# RM Engine

**RM Engine** is an unofficial custom engine for [Friday Night Funkin'](https://github.com/FunkinCrew/Funkin),
written in Rust, for Windows and Linux. It plays the real game and its mods, with its own
file formats, its own editors and its own scripting language, **Mixtape**.

> **Version 0.7.0 is an experimental pre-release.** Things are missing, and some mods don't look right yet.
> See [Known issues](#known-issues), and the [changelog](CHANGELOG.md) for everything that's new.

> **RM Engine doesn't include the game's files.** This repository and its releases contain **no game assets**: no
> art, music, sounds, charts, fonts or videos. They belong to The Funkin' Crew, and their licence lets nobody
> else distribute them. On first launch RM Engine offers to download them for you, straight from The Funkin'
> Crew's own public repository ([FunkinCrew/Funkin.assets](https://github.com/FunkinCrew/Funkin.assets), the
> 0.8.6 release, about 800 MB), once you've read and agreed to their licence, together with Psych Engine's
> dialogue box files from [ShadowMario/FNF-PsychEngine](https://github.com/ShadowMario/FNF-PsychEngine).
> Please support the original game on [itch.io](https://ninja-muffin24.itch.io/funkin).

**Contents:** [The idea](#the-idea-everything-is-native) · [Download](#download-and-run) · [Mods](#mods) ·
[Scripting](#scripting-the-mixtape-api) · [Making a mod](#making-a-mod) · [Editors](#editors) ·
[Options](#options) · [What works](#what-works) · [Known issues](#known-issues) · [Building](#building) ·
[Credits](#credits) · [Legal](#legal)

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
   - **Windows:** `RMEngine-0.7.0-windows-x64.zip`. Made for Windows 11; Windows 10 should work but is untested.
   - **Linux:** `RMEngine-0.7.0-linux-x64.tar.gz`. It needs ALSA, GTK 3, libudev, X11 or Wayland, and glibc 2.43 or
     newer (Ubuntu 26.04 or a similarly recent distro). On an older one, [build it yourself](#building).
2. Run `RMEngine`. The setup screen downloads the game's files and converts them into the `game/` folder next to the
   program. This happens once. (To use a copy of the game you have installed instead, see
   [the command line](#command-line).)
3. The launcher opens: turn mods on or off, change settings, then press Play. Tick "Skip the launcher next time" to
   go straight to the game from then on.

**Coming from 0.6.0?** Setup runs again, `assets.pak` can go once it's done, and converted mods need
converting again. [Before you update](CHANGELOG.md#before-you-update) has the details.

**Controls:** WASD or the arrow keys, or a gamepad. Change them in Options > Controls.

| Key | Does |
|---|---|
| Enter, P or Esc | Pause |
| R | Reset (Options can turn it off) |
| `-` / `=` / `0` | Volume down / up / mute |
| `-` and `=` together | Botplay |
| F3 / F6 / F11 | Screenshot / debug display / fullscreen |
| Tab | Mods menu (main menu), character select (Freeplay) |
| 7 | Chart editor on the song that's playing |
| `~` | Debug menu with the editors (main menu), script console (anywhere else) |

## Mods

- **Get them** from the launcher's **Mod browser**, which finds mods on [GameBanana](https://gamebanana.com), installs and
  converts them. The **Recommended** tab lists the ones checked to run fully, or nearly so with minor issues.
- **Or bring your own:** put the mod's folder in `mods/`, then press **Convert** on its row in the launcher, or **C** in the
  mods menu. That makes `<Mod> (RM Engine)` next to it and leaves the original alone.

| Kind | Support |
|---|---|
| **RM Engine** | Plays as it is |
| **Psych Engine** (0.6, 0.7 and 1.0) | Converted: songs, characters, stages, weeks, note skins, menu art, settings, credits, Lua and Haxe scripts |
| **V-Slice** (the official game, 0.5 and later) | Converted: everything in its layout, scripts included |
| **Codename Engine** | Experimental: songs, characters, stages and in-song scripts. Scripted menus aren't supported |
| Mods with their own `.exe` | Only what's in their files; code built into the program can't be read |

- **Load order:** when two mods change the same file, the later one wins. Set the order in the launcher or with `[` and `]`
  in the mods menu. The game restarts when you leave that menu if you changed anything.
- Several mods can be on together, but only one Codename mod, since each replaces the whole HUD.
- A Psych mod's scripts and setting changes stay in its own songs.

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

[**The API reference**](crates/mixtape-api/reference/README.md) lists all 615 names, and
[the language guide](crates/mixtape/README.md) covers Mixtape itself. The best place to start is the example mod that comes
with the game, **RM Engine Showcase**: three songs of modcharts, shaders, particles and text, written to be copied. It's off
until you turn it on.

## Making a mod

A mod is a folder in `mods/`, with a folder for each thing in it:

```
mods/My Mod/
  mod.json                         { "title": "My Mod", "version": "1.0.0", "rm_engine": "0.7.0" }
  songs/<id>/song.json             every variation and difficulty, beside the audio
  songs/<id>/*.tape                scripts for that song
  songs/<id>/<difficulty>/*.tape   scripts for one difficulty
  characters/<id>/                 character.json, its sheets, icon.png, scripts (`self` is the character)
  stages/<id>/                     stage.json, its pictures, scripts
  skins/<id>/                      a note skin: skin.json and its pictures
  notes/<kind>/  events/<name>/    scripts for a kind of note, or a chart event
  weeks/<id>.json                  a story week
  shared/scripts/*.tape            scripts for every song
  shared/scripts/added/*.tape      scripts that wait for scripts.load("name")
  shared/{images,sounds,music,shaders,videos,fonts}/
  settings.json  credits.json      the mod's own options, and its credits screen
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
| **Modchart** | Keyframes for the arrows on a beat timeline, with no scripting |
| **Dialogue** | V-Slice conversations and Psych dialogue, shown as the game draws them |

## Options

Every change shows in a live preview beside the list. What's there beyond the original game's:

- **Gameplay:** Middlescroll, Hide Opponent Notes, Ghost Tapping (off by default, as in the original), Disable Reset Key.
- **HUD:** a time bar (time left or song name), a coloured health bar, a judgement counter, and your pick of score,
  misses, accuracy, rating, FC status, combo and notes per second under the health bar.
- **Notes:** note skins with your own colours, Quant Notes, a 3D note highway, splash opacity, and a strumline position page
  where you can move each lane.
- **Display:** Mipmaps, MSAA, Supersampling and FXAA. **Performance Mode** turns off script and camera shaders for slower PCs.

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
(BSD-2-Clause), the Rust port of dav1d. All of them are built in, so no codec downloads are needed.
