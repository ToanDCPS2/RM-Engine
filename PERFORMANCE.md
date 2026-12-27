# Performance audit (0.4.0)

Moved here from the README. It measured RM Engine 0.4.0 against the original game;
nothing in it has been measured again since, and 0.7.0 changed the renderer, the
scripts and how assets are stored.


This compares the original game (Friday Night Funkin' **v0.8.6**, Windows release)
with RM Engine as it stood on 2026-12-06, the code released as 0.4.0 (measured
before the fullscreen present-mode change noted below, including the other fixes in the notes). Both ran uncapped on the same PC with the
same settings. There are 11 scenarios, each run 3 times on each game. All tables come from one interleaved pass of
both games on the afternoon of 2026-12-06, after the last RM Engine change (swapchain frame latency 2).
A morning pass, before the fixes, is summarised under *Earlier pass and the slow PC state*.

## Summary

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

## Test system and builds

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

## Method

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

## Frame rate and frame times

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

## CPU, memory and GPU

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

## Loading

| Load | Original | RM Engine |
|---|---:|---:|
| Launch → first title-screen frame | 6.32 s (6.31–6.33) | **0.44 s** (0.43–0.45) |
| Bopeebo: song request → first gameplay frame | 0.45 s | 0.43 s |
| Ugh (Erect, Tankman Erect stage) | 0.88 s | 0.56 s |
| Blazin | 0.53 s | 0.31 s |
| Spookeez (Erect) | 1.44 s | 1.26 s |
| Stress | 1.29 s | 0.81 s |
| Ugh in story mode (cutscene) | 1.11 s | 0.79 s |

## Per-scenario notes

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

## Earlier pass and the slow PC state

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

## Caveats

- One PC with one GPU, uncapped and windowed, and the PC's state changed during the day (above).
  - With VSync on or a typical 60–240 FPS cap, both games average far above the cap in every scenario here, so these
    differences are headroom.
  - The 0.1% lows show the original's occasional 5 ms frames in the heavy songs, which still fit within a 240 Hz frame.
- Each logger adds a little work per frame. The original runs one interpreted script callback per frame (a few µs), and
  RM Engine does one mutex-guarded `Vec` push. At 3000–4000 FPS the callback may cost the original a few percent, so
  the menu gaps could be slightly smaller than shown.
- The original connects to Discord Rich Presence (on by default). RM Engine has no Discord Rich Presence.
- The original's start-up includes its preloader caching assets. RM Engine reads its `game/` folder and loads per scene.
