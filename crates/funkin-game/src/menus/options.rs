//! The options menu: a bar of categories along the top (left / right moves
//! between them), the selected category's options down the left side, and a
//! live preview of the selected option on the right (`options_preview`).
//!
//! Categories: the preferences (Gameplay, HUD & Notes, Display, Audio,
//! System), CONTROLS (`ControlsMenu`'s key rebinding), OFFSETS (`OffsetMenu`:
//! the global offset, and its calibration and test, which open full screen),
//! STRUMLINE (`strum_pos`), NOTE SKIN (`note_skin`) and MODS (each mod's own
//! options, see `mod_options`). Number and choice options are changed by
//! pressing Enter first: left / right then change the value instead of the
//! category, until Enter, Escape, up or down.

use std::sync::Arc;

use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::audio::{Audio, Pcm, Track};
use crate::gfx::atlas::{Anim, Atlas};
use crate::gfx::ttf::TtfFont;
use crate::gfx::{Color, Gfx, TexId, VIEW_H, VIEW_W, WHITE};
use crate::play::NoteSkin;
use crate::settings::{Lighting3d, Control, Controls, DebugDisplay, Settings, VSync};
use funkin_script::Value;

use super::{flicker_visible, follow_lerp, Fonts, MenuAction, Music};

const YELLOW: Color = [0xfa as f32 / 255.0, 0xfd as f32 / 255.0, 0x6d as f32 / 255.0, 1.0];
const IDLE_ALPHA: f32 = 0.6;
/// `NumberPreferenceItem.HOLD_DELAY` / `CHANGE_RATE`.
const HOLD_DELAY: f32 = 0.3;
const CHANGE_RATE: f32 = 0.08;
/// `OffsetMenu.BPM`.
const OFFSET_BEAT_MS: f64 = 60000.0 / 100.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Page {
    /// One category's preferences.
    Prefs,
    Controls,
    /// The OFFSETS category's list.
    OffTab,
    /// The offset calibration or test, full screen.
    Offsets,
    /// MODS: the mods that add options.
    ModList,
    /// One mod's options.
    ModPrefs,
    /// New: STRUMLINE POSITION.
    StrumPos,
    /// New: NOTE SKIN (the player's own note skin and colours).
    NoteSkin,
}

/// The preference categories.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Cat {
    Gameplay,
    Hud,
    Notes,
    Display,
    Display3d,
    Audio,
    System,
}

/// A category on the bar.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Prefs(Cat),
    Controls,
    Offsets,
    Strum,
    Skin,
    Mods,
}

/// Which category a preference is in.
pub(crate) fn category(name: &str) -> Cat {
    match name {
        "Time Bar" | "Time Bar Length" | "Colored Health Bar" | "Show Score" | "Show Misses" | "Show Accuracy" | "Show Rating" | "Show FC Status" | "Show Combo" | "Show Notes per Second" | "Judgement Counter" => Cat::Hud,
        "Note Highway" | "Angled Highway Notes" | "Quant Notes" | "Note Splashes" | "Note Splash Opacity" | "Strumline Background" => Cat::Notes,
        "Antialiasing" | "Mipmaps" | "MSAA" | "Supersampling" | "FXAA" | "Performance Mode" | "Flashing Lights" | "Launch in Fullscreen" | "VSync" | "Unlocked Framerate" | "FPS" | "Debug Display" | "Debug Display BG" => Cat::Display,
        "Match 2D Anti-Aliasing" | "3D MSAA" | "3D Supersampling" | "3D FXAA" | "3D Lighting" | "Ray Tracing Quality" => Cat::Display3d,
        "Volume" | "Mute" => Cat::Audio,
        "Pause on Unfocus" | "Hide Mouse" | "Fancy Preview" | "Preview on Save" | "Show Launcher" => Cat::System,
        _ => Cat::Gameplay,
    }
}

/// The System category's last row, after its preferences.
const CLEAR_SAVE: &str = "Clear Save Data";

/// A row of the list on the left, as drawn.
struct Row {
    name: String,
    desc: String,
    val: RowVal,
    blocked: bool,
    /// A heading drawn above it (the controls' groups).
    header: Option<String>,
}

enum RowVal {
    Check(bool),
    /// A value that left / right change once Enter is pressed.
    Text(String),
    /// Enter runs it.
    Action,
    /// A control's two keys.
    Keys([String; 2]),
}

impl Row {
    fn new(name: impl Into<String>, desc: impl Into<String>, val: RowVal) -> Self {
        Row { name: name.into(), desc: desc.into(), val, blocked: false, header: None }
    }
}

/// `ControlsMenu`'s rebind prompt text (no gamepad connected).
const KEY_PROMPT: &str = "\nPress any key to rebind\n\n\nBackspace to unbind\n    Escape to cancel";

/// A control a mod added to the controls page.
struct ModCtlRow {
    /// Headers just above it.
    headers: Vec<String>,
    label: String,
    keys: [String; 2],
}

/// What runs once an accepted item has finished flickering.
#[derive(Clone, Copy)]
enum Pending {
    Prompt(bool),
}

pub(crate) enum PrefKind {
    Check(fn(&Settings) -> bool, fn(&mut Settings, bool)),
    Num { get: fn(&Settings) -> i32, set: fn(&mut Settings, i32), min: i32, max: i32, step: i32, pct: bool },
    Enum { names: &'static [&'static str], get: fn(&Settings) -> usize, set: fn(&mut Settings, usize) },
}

pub(crate) struct Pref {
    pub(crate) name: &'static str,
    pub(crate) desc: &'static str,
    pub(crate) kind: PrefKind,
}

/// A preference that can't be changed now: Note Highway and Drum Mode shut
/// each other out, and Angled Highway Notes needs Note Highway.
pub(crate) fn pref_blocked(name: &str, s: &Settings) -> bool {
    match name {
        "Note Highway" => s.drum_mode,
        "Angled Highway Notes" => !s.note_highway || s.drum_mode,
        "Drum Mode" => s.note_highway,
        "Quant Notes" => s.drum_mode,
        "Note Splash Opacity" => !s.note_splashes,
        "Time Bar Length" => s.time_bar == 0,
        "3D MSAA" | "3D Supersampling" | "3D FXAA" => s.aa3d_match,
        "Ray Tracing Quality" => s.lighting_3d != Lighting3d::Rays,
        _ => false,
    }
}

/// The order options are listed in, within their categories.
const PREF_ORDER: &[&str] = &[
    // Gameplay
    "Downscroll",
    "Middlescroll",
    "Hide Opponent Notes",
    "Ghost Tapping",
    "Drum Mode",
    "Camera Zooms",
    "Subtitles",
    "Video Cutscenes",
    "Naughtyness",
    // HUD
    "Time Bar",
    "Time Bar Length",
    "Colored Health Bar",
    "Show Score",
    "Show Misses",
    "Show Accuracy",
    "Show Rating",
    "Show FC Status",
    "Show Combo",
    "Show Notes per Second",
    "Judgement Counter",
    // Notes
    "Note Highway",
    "Angled Highway Notes",
    "Quant Notes",
    "Note Splashes",
    "Note Splash Opacity",
    "Strumline Background",
    // Display
    "Antialiasing",
    "Mipmaps",
    "MSAA",
    "Supersampling",
    "FXAA",
    "Flashing Lights",
    "Performance Mode",
    "Launch in Fullscreen",
    "VSync",
    "Unlocked Framerate",
    "FPS",
    "Debug Display",
    "Debug Display BG",
    // 3D Graphics
    "Match 2D Anti-Aliasing",
    "3D MSAA",
    "3D Supersampling",
    "3D FXAA",
    "3D Lighting",
    "Ray Tracing Quality",
    // Audio
    "Volume",
    "Mute",
    // System
    "Pause on Unfocus",
    "Hide Mouse",
    "Fancy Preview",
    "Preview on Save",
    "Show Launcher",
];

pub(crate) fn prefs() -> Vec<Pref> {
    let mut v = all_prefs();
    v.sort_by_key(|p| PREF_ORDER.iter().position(|n| *n == p.name).unwrap_or(usize::MAX));
    v
}

fn all_prefs() -> Vec<Pref> {
    use PrefKind::*;
    vec![
        Pref { name: "Naughtyness", desc: "When enabled, raunchy content (such as swearing, etc.) is displayed.", kind: Check(|s| s.naughtyness, |s, v| s.naughtyness = v) },
        Pref { name: "Downscroll", desc: "When enabled, notes move downwards toward the strumline at the bottom of the screen.", kind: Check(|s| s.downscroll, |s, v| s.downscroll = v) },
        Pref { name: "Middlescroll", desc: "When enabled, your notes are centered and the opponent's notes move to the sides.", kind: Check(|s| s.middlescroll, |s, v| s.middlescroll = v) },
        Pref { name: "Hide Opponent Notes", desc: "When enabled, the opponent's strumline and notes are hidden.", kind: Check(|s| s.hide_opponent_notes, |s, v| s.hide_opponent_notes = v) },
        Pref { name: "Ghost Tapping", desc: "When enabled, pressing a key with no note to hit doesn't count as a miss.", kind: Check(|s| s.ghost_tapping, |s, v| s.ghost_tapping = v) },
        Pref { name: "Disable Reset Key", desc: "When enabled, the reset key doesn't end the song.", kind: Check(|s| s.no_reset, |s, v| s.no_reset = v) },
        Pref {
            name: "Time Bar",
            desc: "A bar at the top of the screen (bottom with downscroll) that fills as the song plays, with the time left or the song's name on it.",
            kind: Enum { names: &crate::settings::TIME_BAR_NAMES, get: |s| s.time_bar as usize, set: |s, i| s.time_bar = i as u8 },
        },
        Pref {
            name: "Time Bar Length",
            desc: "How wide the time bar is, as a share of the screen's width.",
            kind: Num { get: |s| s.time_bar_length, set: |s, v| s.time_bar_length = v, min: 20, max: 100, step: 5, pct: true },
        },
        Pref {
            name: "Colored Health Bar",
            desc: "The health bar in the characters' colours, from their character files (or their icons when a file has none).",
            kind: Check(|s| s.colored_health_bar, |s, v| s.colored_health_bar = v),
        },
        Pref { name: "Show Score", desc: "Your score, under the health bar.", kind: Check(|s| s.hud_score, |s, v| s.hud_score = v) },
        Pref { name: "Show Misses", desc: "How many notes you've missed, under the health bar.", kind: Check(|s| s.hud_misses, |s, v| s.hud_misses = v) },
        Pref { name: "Show Accuracy", desc: "How accurately you're hitting notes, as a percentage, under the health bar.", kind: Check(|s| s.hud_accuracy, |s, v| s.hud_accuracy = v) },
        Pref { name: "Show Rating", desc: "A word for how well you're doing (Sick!, Great, Good...), under the health bar.", kind: Check(|s| s.hud_rating, |s, v| s.hud_rating = v) },
        Pref {
            name: "Show FC Status",
            desc: "Your full combo status under the health bar: SFC (all Sicks), GFC (Goods too), FC (no misses), SDCB (under 10 misses) or Clear.",
            kind: Check(|s| s.hud_fc, |s, v| s.hud_fc = v),
        },
        Pref { name: "Show Combo", desc: "Your current combo, under the health bar.", kind: Check(|s| s.hud_combo, |s, v| s.hud_combo = v) },
        Pref { name: "Show Notes per Second", desc: "How many notes you've hit in the last second, under the health bar.", kind: Check(|s| s.hud_nps, |s, v| s.hud_nps = v) },
        Pref {
            name: "Judgement Counter",
            desc: "How many Sicks, Goods, Bads, Shits and Misses you've had, down the left side of the screen.",
            kind: Check(|s| s.judgement_counter, |s, v| s.judgement_counter = v),
        },
        Pref {
            name: "Note Highway",
            desc: "Notes come toward you down tilted 3D highways. Uses downscroll; with Middlescroll, one highway.",
            kind: Check(|s| s.note_highway, |s, v| s.note_highway = v),
        },
        Pref {
            name: "Angled Highway Notes",
            desc: "With Note Highway on, the arrows lie tilted on the highway instead of facing you.",
            kind: Check(|s| s.highway_angled_notes, |s, v| s.highway_angled_notes = v),
        },
        Pref {
            name: "Quant Notes",
            desc: "Colours the notes and the strumline by beat. Turns off your own note colours (NOTE SKIN).",
            kind: Check(|s| s.quant_notes, |s, v| s.quant_notes = v),
        },
        Pref {
            name: "Drum Mode",
            desc: "Notes scroll sideways to one drum: Down/Up hit red notes, Left/Right hit blue. Not with Note Highway.",
            kind: Check(|s| s.drum_mode, |s, v| s.drum_mode = v),
        },
        Pref { name: "Note Splashes", desc: "When enabled, hitting a note perfectly makes it splash, and held notes glow at the receptor.", kind: Check(|s| s.note_splashes, |s, v| s.note_splashes = v) },
        Pref {
            name: "Note Splash Opacity",
            desc: "How see-through note splashes and hold covers are. Needs Note Splashes on.",
            kind: Num { get: |s| s.note_splash_opacity, set: |s, v| s.note_splash_opacity = v, min: 0, max: 100, step: 10, pct: true },
        },
        Pref {
            name: "Performance Mode",
            desc: "For slow computers: skips stage, script and camera shaders, and asks mod scripts for their low-quality version.",
            kind: Check(|s| s.performance_mode, |s, v| s.performance_mode = v),
        },
        Pref { name: "Antialiasing", desc: "When disabled, graphics are drawn without smoothing. Can look sharper and run faster on slow computers.", kind: Check(|s| s.antialiasing, |s, v| s.antialiasing = v) },
        Pref {
            name: "Mipmaps",
            desc: "Stops shimmer when art is drawn smaller than it was made (zoomed-out stages, small windows). Uses a little more video memory.",
            kind: Check(|s| s.mipmaps, |s, v| s.mipmaps = v),
        },
        Pref {
            name: "MSAA",
            desc: "Smooths the edges of rotated and tilted sprites and shapes. Higher is smoother but slower; if your graphics card can't do the level picked, the next lower one is used.",
            kind: Enum {
                names: &["Off", "2x", "4x", "8x"],
                get: |s| match s.msaa {
                    2 => 1,
                    4 => 2,
                    8 => 3,
                    _ => 0,
                },
                set: |s, i| s.msaa = [0, 2, 4, 8][i],
            },
        },
        Pref {
            name: "Supersampling",
            desc: "Draws everything at twice the resolution and shrinks it: the smoothest picture, but about four times the work.",
            kind: Enum { names: &["Off", "2x"], get: |s| s.supersampling as usize, set: |s, i| s.supersampling = i == 1 },
        },
        Pref { name: "FXAA", desc: "A light smoothing filter over the finished picture. Cheap, but can soften text and line art.", kind: Check(|s| s.fxaa, |s, v| s.fxaa = v) },
        Pref {
            name: "Match 2D Anti-Aliasing",
            desc: "3D stages use the anti-aliasing picked under Display. Turn off to pick it here instead.",
            kind: Check(|s| s.aa3d_match, |s, v| s.aa3d_match = v),
        },
        Pref {
            name: "3D MSAA",
            desc: "Smooths the edges of models in 3D stages. Higher is smoother but slower.",
            kind: Enum { names: &["Off", "2x", "4x", "8x"], get: |s| [0, 2, 4, 8].iter().position(|n| *n == s.three().msaa).unwrap_or(0), set: |s, i| s.msaa_3d = [0, 2, 4, 8][i] },
        },
        Pref {
            name: "3D Supersampling",
            desc: "Draws 3D stages at twice the resolution and shrinks them. The smoothest picture, but the slowest.",
            kind: Enum { names: &["Off", "2x"], get: |s| s.three().supersample as usize, set: |s, i| s.supersampling_3d = i == 1 },
        },
        Pref { name: "3D FXAA", desc: "A light smoothing filter over 3D stages only. Cheap, and leaves the notes and HUD sharp.", kind: Check(|s| s.three().fxaa, |s, v| s.fxaa_3d = v) },
        Pref {
            name: "3D Lighting",
            desc: "How shadows and light are worked out in 3D stages. Ray Traced looks best, but needs a strong graphics card.",
            kind: Enum { names: &["Shadow Maps", "Screen Space", "Ray Traced"], get: |s| s.lighting_3d as usize, set: |s, i| s.lighting_3d = [Lighting3d::Maps, Lighting3d::Screen, Lighting3d::Rays][i] },
        },
        Pref {
            name: "Ray Tracing Quality",
            desc: "How finely light is traced. High is much slower. Needs 3D Lighting on Ray Traced.",
            kind: Enum {
                names: &["Low", "Medium", "High"],
                get: |s| s.rays_3d.min(2) as usize,
                set: |s, i| s.rays_3d = i as u32,
            },
        },
        Pref { name: "Strumline Background", desc: "Show a semi-transparent background behind the strumline.", kind: Num { get: |s| s.strumline_background, set: |s, v| s.strumline_background = v, min: 0, max: 100, step: 10, pct: true } },
        Pref { name: "Flashing Lights", desc: "Off: no flashes in menus, or in songs that check this. For photosensitive epilepsy.", kind: Check(|s| s.flashing_lights, |s, v| s.flashing_lights = v) },
        Pref { name: "Camera Zooms", desc: "When enabled, the camera bounces during songs.", kind: Check(|s| s.zoom_camera, |s, v| s.zoom_camera = v) },
        Pref { name: "Subtitles", desc: "When enabled, subtitles appear during some songs and cutscenes.", kind: Check(|s| s.subtitles, |s, v| s.subtitles = v) },
        Pref { name: "Video Cutscenes", desc: "When disabled, songs skip their video cutscenes and go straight on.", kind: Check(|s| s.video_cutscenes, |s, v| s.video_cutscenes = v) },
        Pref {
            name: "Debug Display",
            desc: "When enabled, FPS and other debug stats are displayed.",
            kind: Enum {
                names: &["Off", "Simple", "Advanced"],
                get: |s| match s.debug_display {
                    DebugDisplay::Off => 0,
                    DebugDisplay::Simple => 1,
                    DebugDisplay::Advanced => 2,
                },
                set: |s, i| s.debug_display = [DebugDisplay::Off, DebugDisplay::Simple, DebugDisplay::Advanced][i],
            },
        },
        Pref { name: "Debug Display BG", desc: "Adjust the debug display's background opacity.", kind: Num { get: |s| s.debug_display_bg, set: |s, v| s.debug_display_bg = v, min: 0, max: 100, step: 10, pct: true } },
        Pref { name: "Pause on Unfocus", desc: "When enabled, the game automatically pauses when losing focus.", kind: Check(|s| s.auto_pause, |s, v| s.auto_pause = v) },
        Pref { name: "Launch in Fullscreen", desc: "When enabled, the game automatically starts up in fullscreen mode.", kind: Check(|s| s.auto_fullscreen, |s, v| s.auto_fullscreen = v) },
        Pref {
            name: "VSync",
            desc: "When enabled, the game attempts to match the framerate with your monitor's refresh rate.",
            kind: Enum {
                names: &["Off", "On", "Adaptive"],
                get: |s| match s.vsync {
                    VSync::Off => 0,
                    VSync::On => 1,
                    VSync::Adaptive => 2,
                },
                set: |s, i| s.vsync = [VSync::Off, VSync::On, VSync::Adaptive][i],
            },
        },
        Pref { name: "Unlocked Framerate", desc: "When enabled, the framerate is unlocked.\nThis setting is mutually exclusive with FPS.", kind: Check(|s| s.unlocked_framerate, |s, v| s.unlocked_framerate = v) },
        Pref { name: "FPS", desc: "The maximum framerate that the game targets.\nThis setting is mutually exclusive with Unlocked Framerate.", kind: Num { get: |s| s.framerate, set: |s, v| s.framerate = v, min: 30, max: 500, step: 5, pct: false } },
        Pref { name: "Hide Mouse", desc: "When enabled, the mouse is hidden while taking a screenshot.", kind: Check(|s| s.screenshot_hide_mouse, |s, v| s.screenshot_hide_mouse = v) },
        Pref { name: "Fancy Preview", desc: "When enabled, a preview is shown after taking a screenshot.", kind: Check(|s| s.screenshot_fancy_preview, |s, v| s.screenshot_fancy_preview = v) },
        Pref { name: "Preview on Save", desc: "When enabled, the preview is only shown after a screenshot is saved.", kind: Check(|s| s.screenshot_preview_on_save, |s, v| s.screenshot_preview_on_save = v) },
        Pref {
            name: "Volume",
            desc: "The game's master volume (the - and + keys change it too).",
            kind: Num { get: |s| s.volume * 10, set: |s, v| s.volume = (v / 10).clamp(0, 10), min: 0, max: 100, step: 10, pct: true },
        },
        Pref { name: "Mute", desc: "When enabled, the game makes no sound (the 0 key toggles it too).", kind: Check(|s| s.muted, |s, v| s.muted = v) },
        Pref { name: "Show Launcher", desc: "When enabled, the launcher (mods and updates) opens before the game.", kind: Check(|s| s.show_launcher, |s, v| s.show_launcher = v) },
    ]
}

/// The gamepad's Back (Select) button, which cancels a gamepad rebind.
const PAD_BACK: KeyCode = KeyCode::F27;

/// `ControlsMenu.controlGroups`: controls that can't share a key (a clash swaps).
const GROUPS: &[&[Control]] = &[
    &[Control::NoteUp, Control::NoteDown, Control::NoteLeft, Control::NoteRight],
    &[Control::UiUp, Control::UiDown, Control::UiLeft, Control::UiRight, Control::Accept, Control::Back],
    &[Control::CutsceneAdvance],
    &[Control::FreeplayFavorite, Control::FreeplayLeft, Control::FreeplayRight, Control::FreeplayCharSelect],
    &[Control::WindowFullscreen, Control::WindowScreenshot],
    &[Control::VolumeUp, Control::VolumeDown, Control::VolumeMute],
    &[Control::DebugMenu, Control::DebugChart, Control::DebugStage, Control::DebugDisplay],
];

/// The rows of the controls menu, in `Control.createAll()` order with headers.
/// (Character select is hidden, as in the original with one character unlocked.)
const CONTROL_ROWS: &[(Option<&str>, Control)] = &[
    (Some("NOTES"), Control::NoteLeft),
    (None, Control::NoteDown),
    (None, Control::NoteUp),
    (None, Control::NoteRight),
    (Some("UI"), Control::UiLeft),
    (None, Control::UiDown),
    (None, Control::UiUp),
    (None, Control::UiRight),
    (None, Control::Accept),
    (None, Control::Back),
    (None, Control::Pause),
    (None, Control::Reset),
    (Some("CUTSCENE"), Control::CutsceneAdvance),
    (Some("FREEPLAY"), Control::FreeplayFavorite),
    (None, Control::FreeplayLeft),
    (None, Control::FreeplayRight),
    (None, Control::FreeplayJumpToTop),
    (None, Control::FreeplayJumpToBottom),
    (Some("WINDOW"), Control::WindowScreenshot),
    (None, Control::WindowFullscreen),
    (Some("VOLUME"), Control::VolumeUp),
    (None, Control::VolumeDown),
    (None, Control::VolumeMute),
    (Some("DEBUG"), Control::DebugMenu),
    (None, Control::DebugChart),
    (None, Control::DebugStage),
    (None, Control::DebugDisplay),
];

/// `ControlsMenu.onInputSelect` on the keyboard: bind `key` (None = unbind) to
/// column `col` of `control`. Returns false if the change is refused (the last
/// key of a UI control can't be unbound).
#[cfg(test)]
pub fn rebind(c: &mut Controls, control: Control, col: usize, key: Option<KeyCode>) -> bool {
    rebind_on(c, false, control, col, key)
}

/// [`rebind`] on the keyboard (`pad` false) or gamepad bindings.
pub fn rebind_on(c: &mut Controls, pad: bool, control: Control, col: usize, key: Option<KeyCode>) -> bool {
    let slots = |c: &mut Controls, ctl: Control| -> [Option<KeyCode>; 2] {
        let k = c.device(pad).get(&ctl).map(|v| v.as_slice()).unwrap_or(&[]);
        [k.first().copied(), k.get(1).copied()]
    };
    let mine = slots(c, control);
    let in_ui = GROUPS[1].contains(&control);
    if key.is_none() && in_ui && mine[1 - col].is_none() {
        return false;
    }
    if let Some(k) = key {
        // Already bound to this control: nothing to do.
        if mine.contains(&Some(k)) {
            return true;
        }
        // A clash inside the group swaps the two keys.
        if let Some(group) = GROUPS.iter().find(|g| g.contains(&control)) {
            for &other in group.iter().filter(|&&o| o != control) {
                let keys = c.device(pad).entry(other).or_default();
                if let Some(j) = keys.iter().take(2).position(|&x| x == k) {
                    match mine[col] {
                        Some(old) => keys[j] = old,
                        None => {
                            keys.remove(j);
                        }
                    }
                }
            }
        }
    }
    // Unbound slots shift left: column 1 of an empty row becomes column 0.
    let keys = c.device(pad).entry(control).or_default();
    match key {
        Some(k) if col < keys.len() => keys[col] = k,
        Some(k) => keys.insert(keys.len().min(col), k),
        None if col < keys.len() => {
            keys.remove(col);
        }
        None => {}
    }
    true
}


fn ease_cube_in_out(t: f32) -> f32 {
    funkin_core::camera::ease("cubeInOut", t.clamp(0.0, 1.0) as f64) as f32
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Held left/right with `NumberPreferenceItem`'s repeat.
#[derive(Default)]
struct Hold {
    held: [bool; 2],
    delay: f32,
    rate: f32,
}

impl Hold {
    fn press(&mut self, right: bool) {
        self.held[right as usize] = true;
        self.delay = HOLD_DELAY;
        self.rate = 0.0;
    }
    fn release(&mut self, right: bool) {
        self.held[right as usize] = false;
    }
    /// Repeated steps this frame (-1, 0 or 1).
    fn tick(&mut self, dt: f32) -> i32 {
        if !(self.held[0] || self.held[1]) {
            return 0;
        }
        self.delay -= dt;
        if self.delay > 0.0 {
            return 0;
        }
        self.rate -= dt;
        if self.rate > 0.0 {
            return 0;
        }
        self.rate = CHANGE_RATE;
        if self.held[0] {
            -1
        } else {
            1
        }
    }
}

struct TestNote {
    time: f64,
    lane: usize,
    hit: bool,
}

/// `OffsetMenu` state.
struct Offsets {
    sel: usize,
    /// Intro slide (0..1 over 2 s), from the first visit.
    lerped: f32,
    /// 1 = calibrating/testing, -1 = leaving it, 0 = menu.
    should: i32,
    calibrating: bool,
    offset_lerp: f32,
    scale_mod: f32,
    arrows: Vec<(f64, f32)>,
    arrow_beat: f64,
    differences: Vec<f64>,
    temp_offset: i32,
    applied: f64,
    last_offset: f64,
    lerp_time: f32,
    saved_offset: i32,
    got_mad: bool,
    jump_text: String,
    count_text: String,
    notes: Vec<TestNote>,
    last_dir: usize,
    /// Receptor animation per lane: 0 static, 1 press, 2 confirm, and since when.
    strums: [(u8, f32); 4],
    last_local: f64,
    drums_fade: Option<(f32, f32, f32, f32)>,
}

impl Default for Offsets {
    fn default() -> Self {
        Self {
            sel: 0,
            lerped: 0.0,
            should: 0,
            calibrating: false,
            offset_lerp: 0.0,
            scale_mod: 1.0,
            arrows: Vec::new(),
            arrow_beat: 0.0,
            differences: Vec::new(),
            temp_offset: 0,
            applied: 0.0,
            last_offset: 0.0,
            lerp_time: 0.0,
            saved_offset: 0,
            got_mad: false,
            jump_text: String::new(),
            count_text: String::new(),
            notes: Vec::new(),
            last_dir: 0,
            strums: [(0, 0.0); 4],
            last_local: 0.0,
            drums_fade: None,
        }
    }
}

impl Offsets {
    fn average(&self) -> f64 {
        if self.differences.is_empty() {
            return 0.0;
        }
        self.differences.iter().sum::<f64>() / self.differences.len() as f64
    }
    fn consistency(&self) -> f64 {
        if self.differences.is_empty() {
            return 0.0;
        }
        let avg = self.average();
        (self.differences.iter().map(|d| (d - avg).powi(2)).sum::<f64>() / self.differences.len() as f64).sqrt()
    }
    fn add_difference(&mut self, ms: f64) {
        self.differences.push(ms);
        if self.differences.len().is_multiple_of(4) && self.calibrating {
            self.temp_offset = self.average() as i32;
            self.last_offset = self.applied;
            self.lerp_time = 0.0;
        }
    }
}

/// The list on the left: where it starts and ends, its rows and headings.
const LIST_X: f32 = 48.0;
const LIST_W: f32 = 600.0;
const LIST_TOP: f32 = 96.0;
const LIST_H: f32 = 520.0;
const ROW_H: f32 = 62.0;
/// The values' text size (VCR).
const VALUE_PX: f32 = 28.0;
const HEADER_H: f32 = 42.0;
/// The preview, centred on the right half (16:9).
const PREVIEW: [f32; 4] = [680.0, 214.5, 560.0, 315.0];

const OFFSET_ITEMS: [&str; 4] = ["Offset (Global)", "Reset Offset", "Offset Calibration", "Test"];

pub struct Options {
    bg: TexId,
    bg_size: (f32, f32),
    page: Page,
    time: f32,
    /// The category selected on the bar (an index into `tabs`).
    tab: usize,
    /// Enter was pressed on a number or choice row: left / right change it.
    editing: bool,
    /// The bar's scroll, and where it's heading (worked out while drawing).
    bar_x: f32,
    bar_target: std::cell::Cell<f32>,
    /// OFFSETS: the calibration (2) or test (3) to start once the music has
    /// faded, and whether one ran (back to the list when it's over).
    off_start: Option<usize>,
    off_ran: bool,
    preview: super::options_preview::LivePreview,
    /// Quant Notes (and Drum Mode with it) as it was last frame.
    quant_seen: Option<(bool, bool)>,
    gman: super::gman::Gman,
    digits: super::big_digits::BigDigits,
    flicker: Option<(f32, usize, Pending)>,
    /// The category the preferences page shows.
    cat: Cat,
    pref_list: Vec<Pref>,
    /// Mods' options: their scripts (for `onChange`) and categories.
    mods: Option<(crate::scripting::Scripts, crate::mod_options::Reg)>,
    mod_sel: usize,
    mod_cat: usize,
    /// The list's scroll (px down from its first row).
    list_scroll: f32,
    pref_sel: usize,
    /// When each checkbox last turned on (its "selecting" animation).
    checked_at: Vec<f32>,
    hold: Hold,
    ctl_sel: usize,
    /// A gamepad is connected (set by the app each frame).
    pub gamepad_present: bool,
    /// The controls page has the Keyboard / Gamepad bar (a gamepad was
    /// connected when it opened).
    ctl_devices: bool,
    /// The bar has focus, and which device is highlighted (0 keys, 1 gamepad).
    ctl_on_devices: bool,
    ctl_device: usize,
    /// Editing the gamepad bindings.
    ctl_pad: bool,
    /// A device was picked: it flickers, then the grid takes over.
    ctl_device_pick: Option<f32>,
    /// Waiting for a key; holds the key that opened the prompt until it's released.
    rebinding: Option<Option<KeyCode>>,
    popup: bool,
    /// Clear-save-data prompt: selected button (0 = Delete, 1 = Cancel).
    prompt: Option<usize>,
    off: Offsets,
    strum: super::strum_pos::StrumPos,
    skin_page: super::note_skin::NoteSkinPage,
    /// Switch to the offsets page once the menu music has faded (scene time).
    to_offsets_at: Option<f32>,
    drums: Option<Arc<Track>>,
    checkbox: Option<(Atlas, Anim, Anim)>,
    latency_arrow: Option<TexId>,
    latency_receptor: Option<TexId>,
    scroll_sfx: Option<Arc<Pcm>>,
    confirm_sfx: Option<Arc<Pcm>>,
    cancel_sfx: Option<Arc<Pcm>>,
    /// Settings changed: the app saves and applies them.
    pub dirty: bool,
    exiting: bool,
    /// First boot: straight into the offset calibration, which can't be
    /// left until it's done; then back to the main menu.
    first_time: bool,
}


/// A mod number item's text, through its `valueFormatter` if it has one.
fn format_mod_num(scripts: &mut crate::scripting::Scripts, audio: &Audio, p: &mut crate::mod_options::ModPref) {
    if let crate::mod_options::ModPrefKind::Num { v, format, .. } = &p.kind {
        if !matches!(format, Value::Null) {
            let (f, v) = (format.clone(), *v);
            p.shown = scripts.call_value(audio, &f, vec![Value::Float(v)]).map(|r| r.to_string());
        }
    }
}

/// `menuBG` through `HSVShader(-0.6, 0.9, 3.6)`, applied once on the CPU.
fn hsv_background(gfx: &mut Gfx, assets: &Assets) -> Result<(TexId, (f32, f32)), String> {
    let path = assets.image_path("default:menuBG");
    let bytes = funkin_core::vfs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut img = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
    let (hue, sat, val) = (-0.6f32, 0.9f32, 3.6f32);
    for p in img.pixels_mut() {
        let [r, g, b, a] = p.0;
        let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
        // rgb2hsv / hsv2rgb from hsv.frag.
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let mut h = if d <= 1e-10 {
            0.0
        } else if max == r {
            ((g - b) / d).rem_euclid(6.0) / 6.0
        } else if max == g {
            ((b - r) / d + 2.0) / 6.0
        } else {
            ((r - g) / d + 4.0) / 6.0
        };
        let mut s = if max <= 1e-10 { 0.0 } else { d / max };
        let mut v = max;
        h *= hue;
        s *= sat;
        v *= val * (hue * 0.5 + 0.5);
        let ch = |k: f32| {
            let p = ((h + k).rem_euclid(1.0) * 6.0 - 3.0).abs();
            v * (1.0 + ((p - 1.0).clamp(0.0, 1.0) - 1.0) * s)
        };
        let to8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
        p.0 = [to8(ch(1.0)), to8(ch(2.0 / 3.0)), to8(ch(1.0 / 3.0)), a];
    }
    let (w, h) = img.dimensions();
    Ok((gfx.upload_rgba(w, h, &img), (w as f32, h as f32)))
}

impl Options {
    /// `pad`: a gamepad is connected (the controls page then has its device list).
    pub fn new(gfx: &mut Gfx, assets: &Assets, settings: &Settings, audio: &Audio, pad: bool) -> Result<Self, String> {
        let (bg, bg_size) = hsv_background(gfx, assets)?;
        let checkbox = assets.atlas(gfx, "default:checkboxThingie").ok().map(|a| {
            let st = a.prefix("Check Box unselected");
            let ch = a.prefix("Check Box selecting animation");
            (a, st, ch)
        });
        let pref_list: Vec<Pref> = prefs().into_iter().filter(|p| category(p.name) == Cat::Gameplay).collect();
        let checked_at = vec![-100.0; pref_list.len() + 1];
        let preview = super::options_preview::LivePreview::new(gfx, assets);
        let gman = super::gman::Gman::new(gfx);
        let digits = super::big_digits::BigDigits::new(gfx);
        // The controls page's rows as `ControlsMenu` places them (no device bar).
        let mut rows_y = Vec::new();
        let mut y = if pad { 120.0 } else { 30.0 };
        for (header, _) in CONTROL_ROWS {
            if header.is_some() {
                y += 70.0;
            }
            rows_y.push(y);
            y += 70.0;
        }
        let mut mods = crate::scripting::Scripts::load_options(assets, audio, &rows_y, KEY_PROMPT, pad);
        if let Some((scripts, reg)) = &mut mods {
            for c in &mut reg.borrow_mut().categories {
                for p in &mut c.items {
                    format_mod_num(scripts, audio, p);
                }
            }
        }
        Ok(Self {
            bg,
            bg_size,
            page: Page::Prefs,
            time: 0.0,
            tab: 0,
            editing: false,
            bar_x: f32::NAN,
            bar_target: std::cell::Cell::new(0.0),
            off_start: None,
            off_ran: false,
            preview,
            quant_seen: None,
            flicker: None,
            cat: Cat::Gameplay,
            pref_list,
            mods,
            mod_sel: 0,
            mod_cat: 0,
            list_scroll: 0.0,
            pref_sel: 0,
            checked_at,
            hold: Hold::default(),
            ctl_sel: 0,
            gamepad_present: false,
            ctl_devices: false,
            ctl_on_devices: false,
            ctl_device: 0,
            ctl_pad: false,
            ctl_device_pick: None,
            rebinding: None,
            popup: false,
            prompt: None,
            off: Offsets::default(),
            strum: super::strum_pos::StrumPos::new(settings),
            skin_page: super::note_skin::NoteSkinPage::new(settings),
            to_offsets_at: None,
            gman,
            digits,
            first_time: false,
            drums: None,
            checkbox,
            latency_arrow: assets.texture(gfx, "shared:latencyArrow").ok(),
            latency_receptor: assets.texture(gfx, "shared:latencyReceptor").ok(),
            scroll_sfx: assets.sound("default:scrollMenu"),
            confirm_sfx: assets.sound("default:confirmMenu"),
            cancel_sfx: assets.sound("default:cancelMenu"),
            dirty: false,
            exiting: false,
        })
    }

    /// Free the preview's art (the menu is closing).
    pub fn release(&mut self, gfx: &mut Gfx) {
        self.preview.release(gfx);
    }

    /// Run the preview's song, playing what the selected option is about.
    pub fn preview_frame(&mut self, dt: f32, gfx: &mut Gfx, assets: &Assets, registry: &funkin_core::song::SongRegistry, skin: &NoteSkin, settings: &Settings) {
        if self.page == Page::Offsets {
            return; // calibrating or testing: no preview on screen
        }
        // Quant Notes switches the player's own note colours off and on.
        let quant = (settings.quant_notes, settings.quant_notes && settings.drum_mode);
        if self.quant_seen.replace(quant).is_some_and(|q| q != quant) {
            crate::note_skins::prepare_or_warn(assets, settings);
        }
        let demo = self.demo(settings).unwrap_or_default();
        self.preview.frame(dt, gfx, assets, registry, skin, settings, demo);
    }

    /// What the preview plays for the selected row; none: a card with its value.
    fn demo(&self, settings: &Settings) -> Option<super::options_preview::Demo> {
        use super::options_preview::Demo;
        Some(match self.page {
            Page::Prefs => {
                let rows = self.ui_rows(settings);
                match rows.get(self.sel_row())?.name.as_str() {
                    "Antialiasing" | "Mipmaps" | "Supersampling" | "FXAA" => Demo::Lens,
                    "MSAA" => Demo::Edge,
                    "Match 2D Anti-Aliasing" | "3D MSAA" | "3D Supersampling" | "3D FXAA" => Demo::Lens3d,
                    "3D Lighting" | "Ray Tracing Quality" => Demo::Room,
                    "Subtitles" => Demo::Subtitle,
                    "Flashing Lights" => Demo::Flash,
                    "Ghost Tapping" => Demo::GhostTap,
                    "Disable Reset Key" => Demo::Reset,
                    "Naughtyness" => Demo::Naughty,
                    "Video Cutscenes" => Demo::Video,
                    "Launch in Fullscreen" => Demo::Fullscreen,
                    "Pause on Unfocus" => Demo::Unfocus,
                    "Show Launcher" => Demo::Launcher,
                    "Hide Mouse" | "Fancy Preview" | "Preview on Save" => Demo::Screenshot,
                    "Volume" | "Mute" => Demo::Volume,
                    "VSync" | "Unlocked Framerate" | "FPS" => Demo::Fps,
                    "Debug Display" | "Debug Display BG" => Demo::Debug,
                    "Note Splashes" | "Note Splash Opacity" | "Quant Notes" => Demo::Hits,
                    "Show Score" | "Show Misses" | "Show Accuracy" | "Show Rating" | "Show FC Status" | "Show Combo" | "Show Notes per Second" => Demo::Stats,
                    "Judgement Counter" => Demo::Judgements,
                    "Clear Save Data" => return None,
                    _ => Demo::Song,
                }
            }
            Page::Controls => match self.ctl_sel / 2 {
                l @ 0..=3 => Demo::Lanes([true, false], Some(l)),
                _ => return None,
            },
            Page::StrumPos => {
                let (sides, lane) = self.strum.highlight();
                Demo::Lanes(sides, lane)
            }
            Page::OffTab if self.off.sel <= 1 => Demo::Offset,
            _ => return None,
        })
    }

    /// The categories on the bar, left to right.
    fn tabs(&self) -> Vec<(&'static str, Tab)> {
        let mut v = vec![
            ("GAMEPLAY", Tab::Prefs(Cat::Gameplay)),
            ("HUD", Tab::Prefs(Cat::Hud)),
            ("NOTES", Tab::Prefs(Cat::Notes)),
            ("DISPLAY", Tab::Prefs(Cat::Display)),
            ("3D GRAPHICS", Tab::Prefs(Cat::Display3d)),
            ("AUDIO", Tab::Prefs(Cat::Audio)),
            ("CONTROLS", Tab::Controls),
            ("OFFSETS", Tab::Offsets),
            ("STRUMLINE", Tab::Strum),
            ("NOTE SKIN", Tab::Skin),
        ];
        if self.mods.is_some() {
            v.push(("MODS", Tab::Mods));
        }
        v.push(("SYSTEM", Tab::Prefs(Cat::System)));
        v
    }

    /// `opt=TAB/ROW` (testing): go to a row by name (or number), and with
    /// `+N` / `-N` after another `/`, change it that many steps.
    pub fn dev_select(&mut self, at: &str, settings: &mut Settings, audio: &Audio, assets: &Assets) {
        let mut p = at.split('/');
        let (tab, row, steps) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().and_then(|n| n.parse::<i32>().ok()).unwrap_or(0));
        let Some(t) = self.tabs().iter().position(|(n, _)| *n == tab) else {
            log::warn!("opt: no tab {tab}");
            return;
        };
        if t != self.tab {
            self.leave_tab(settings, assets);
            self.tab = t;
            self.enter_tab(settings);
        }
        let rows = self.ui_rows(settings);
        match rows.iter().position(|r| r.name == row).or_else(|| row.parse().ok()) {
            Some(i) if i < rows.len() => self.set_sel_row(i),
            _ => log::warn!("opt: no row {row}"),
        }
        let check = rows.get(self.sel_row()).is_some_and(|r| matches!(r.val, RowVal::Check(_)));
        for _ in 0..steps.abs() {
            match self.page {
                Page::Prefs if check => {
                    if let Some(Pref { kind: PrefKind::Check(get, set), .. }) = self.pref_list.get(self.pref_sel) {
                        let v = !get(settings);
                        set(settings, v);
                        self.dirty = true;
                    }
                }
                Page::Prefs => self.step_pref(settings, audio, steps.signum(), true),
                Page::OffTab => self.step_offset(settings, steps.signum()),
                _ => {}
            }
        }
    }

    /// Move along the bar (no wrap).
    fn switch_tab(&mut self, dir: i32, settings: &mut Settings, audio: &Audio, assets: &Assets) {
        let t = self.tab as i32 + dir;
        if t < 0 || t >= self.tabs().len() as i32 {
            return;
        }
        self.leave_tab(settings, assets);
        self.tab = t as usize;
        self.enter_tab(settings);
        self.sfx(audio, &self.scroll_sfx, 0.4);
    }

    fn leave_tab(&mut self, settings: &mut Settings, assets: &Assets) {
        // NOTE SKIN: make the chosen skin now, so the next song has it.
        if self.page == Page::NoteSkin && self.skin_page.changed {
            crate::note_skins::prepare_or_warn(assets, settings);
            self.skin_page.changed = false;
            self.dirty = true;
        }
        self.editing = false;
        self.hold = Hold::default();
    }

    fn enter_tab(&mut self, settings: &Settings) {
        self.editing = false;
        match self.tabs()[self.tab].1 {
            Tab::Prefs(cat) => {
                self.cat = cat;
                self.pref_list = prefs().into_iter().filter(|p| category(p.name) == cat).collect();
                self.checked_at = vec![-100.0; self.pref_list.len() + 1];
                self.page = Page::Prefs;
                self.pref_sel = self.pref_list.iter().position(|p| !pref_blocked(p.name, settings)).unwrap_or(0);
            }
            Tab::Controls => {
                self.page = Page::Controls;
                self.ctl_devices = self.gamepad_present;
                self.ctl_on_devices = false;
                self.ctl_device = usize::from(self.ctl_pad);
                self.ctl_device_pick = None;
            }
            Tab::Offsets => self.page = Page::OffTab,
            Tab::Strum => self.page = Page::StrumPos,
            Tab::Skin => self.page = Page::NoteSkin,
            Tab::Mods => self.page = Page::ModList,
        }
        self.list_scroll = self.scroll_target(settings);
    }

    /// The rows of the list on the left, for the page shown.
    fn ui_rows(&self, settings: &Settings) -> Vec<Row> {
        match self.page {
            Page::Prefs | Page::ModPrefs => self.rows(settings),
            Page::Controls => {
                let mut v: Vec<Row> = CONTROL_ROWS
                    .iter()
                    .map(|(header, control)| {
                        let keys = if self.ctl_pad { settings.controls.pad_keys(*control) } else { settings.controls.keys(*control) };
                        let k = |c: usize| keys.get(c).map(|&k| crate::settings::key_label(k).to_owned()).unwrap_or_else(|| "---".into());
                        let mut r = Row::new(control.label(), "Press ENTER, then the key you want. Backspace unbinds it; Escape cancels.", RowVal::Keys([k(0), k(1)]));
                        r.header = header.map(str::to_owned);
                        r
                    })
                    .collect();
                for m in self.mod_ctl_rows() {
                    let mut r = Row::new(m.label, "A control a mod added.", RowVal::Keys(m.keys));
                    r.header = (!m.headers.is_empty()).then(|| m.headers.join(" / "));
                    v.push(r);
                }
                v
            }
            Page::OffTab | Page::Offsets => vec![
                Row::new("Global Offset", "Shifts the notes against the music. Use it if notes feel early or late to hear.", RowVal::Text(format!("{} ms", settings.global_offset))),
                Row::new("Reset Offset", "Puts the offset back to 0 ms.", RowVal::Action),
                Row::new("Calibrate", "Tap along to a beat and the game works out your offset.", RowVal::Action),
                Row::new("Test Offset", "Hit some notes to try your offset (Escape stops).", RowVal::Action),
            ],
            Page::ModList => self
                .mods
                .as_ref()
                .map(|(_, r)| {
                    r.borrow()
                        .categories
                        .iter()
                        .map(|c| {
                            let n = c.items.len();
                            Row::new(c.title.clone(), format!("{n} option{} this mod adds. Press ENTER to open them.", if n == 1 { "" } else { "s" }), RowVal::Action)
                        })
                        .collect()
                })
                .unwrap_or_default(),
            Page::StrumPos => self
                .strum
                .ui_rows(settings)
                .into_iter()
                .map(|(name, value, desc, action)| Row::new(name, desc, if action { RowVal::Action } else { RowVal::Text(value) }))
                .collect(),
            Page::NoteSkin => self
                .skin_page
                .ui_rows(settings)
                .into_iter()
                .map(|(name, value, desc, kind, usable)| {
                    let val = match kind {
                        0 => RowVal::Check(value == "On"),
                        1 => RowVal::Text(value),
                        _ if value.is_empty() => RowVal::Action,
                        _ => RowVal::Text(value),
                    };
                    Row { blocked: !usable, ..Row::new(name, desc, val) }
                })
                .collect(),
        }
    }

    /// The selected row of the page shown.
    fn sel_row(&self) -> usize {
        match self.page {
            Page::Prefs | Page::ModPrefs => self.pref_sel,
            Page::Controls => self.ctl_sel / 2,
            Page::OffTab | Page::Offsets => self.off.sel,
            Page::ModList => self.mod_sel,
            Page::StrumPos => self.strum.sel(),
            Page::NoteSkin => self.skin_page.sel(),
        }
    }

    fn set_sel_row(&mut self, i: usize) {
        match self.page {
            Page::Prefs | Page::ModPrefs => self.pref_sel = i,
            Page::Controls => self.ctl_sel = i * 2 + self.ctl_sel % 2,
            Page::OffTab | Page::Offsets => self.off.sel = i,
            Page::ModList => self.mod_sel = i,
            Page::StrumPos => self.strum.set_sel(i),
            Page::NoteSkin => self.skin_page.set_sel(i),
        }
    }

    /// Up / down: the next row that can be changed (wrapping).
    fn move_sel(&mut self, dir: i32, settings: &Settings) {
        let rows = self.ui_rows(settings);
        let n = rows.len();
        if n == 0 {
            return;
        }
        let mut i = self.sel_row();
        for _ in 0..n {
            i = (i as i32 + dir).rem_euclid(n as i32) as usize;
            if !rows[i].blocked || self.page == Page::NoteSkin {
                break;
            }
        }
        self.set_sel_row(i);
    }

    /// How far down the list row `i` starts (headings take room above their row).
    fn row_y(rows: &[Row], i: usize) -> f32 {
        rows.iter().take(i + 1).map(|r| if r.header.is_some() { HEADER_H } else { 0.0 }).sum::<f32>() + i as f32 * ROW_H
    }

    fn scroll_target(&self, settings: &Settings) -> f32 {
        let rows = self.ui_rows(settings);
        if rows.is_empty() {
            return 0.0;
        }
        let total = Self::row_y(&rows, rows.len() - 1) + ROW_H;
        let y = Self::row_y(&rows, self.sel_row().min(rows.len() - 1));
        // Keep the selection in the middle of the list area, without scrolling past either end.
        (y - LIST_H / 2.0 + ROW_H / 2.0).clamp(0.0, (total - LIST_H).max(0.0))
    }

    /// Enter on the selected row.
    fn activate(&mut self, raw: KeyCode, settings: &mut Settings, audio: &Audio, music: &mut Music) {
        use crate::mod_options::ModPrefKind;
        match self.page {
            Page::Prefs => {
                if self.cat == Cat::System && self.pref_sel == self.pref_list.len() {
                    self.sfx(audio, &self.confirm_sfx, 1.0);
                    self.prompt = Some(1);
                    return;
                }
                let Some(p) = self.pref_list.get(self.pref_sel) else { return };
                if pref_blocked(p.name, settings) {
                    self.back(audio);
                    return;
                }
                match &p.kind {
                    PrefKind::Check(get, set) => {
                        let v = !get(settings);
                        set(settings, v);
                        if v {
                            if let Some(t) = self.checked_at.get_mut(self.pref_sel) {
                                *t = self.time;
                            }
                        }
                        self.dirty = true;
                        self.sfx(audio, &self.scroll_sfx, 0.6);
                    }
                    _ => self.toggle_editing(audio),
                }
            }
            Page::ModPrefs => {
                let check = self.mods.as_ref().and_then(|(_, r)| r.borrow().categories.get(self.mod_cat).and_then(|c| c.items.get(self.pref_sel)).map(|p| matches!(p.kind, ModPrefKind::Check(_))));
                match check {
                    Some(true) => {
                        self.toggle_mod(audio, self.pref_sel);
                        self.sfx(audio, &self.scroll_sfx, 0.6);
                    }
                    Some(false) => self.toggle_editing(audio),
                    None => {}
                }
            }
            Page::ModList => {
                let i = self.mod_sel;
                let n = self.mods.as_ref().and_then(|(_, r)| r.borrow().categories.get(i).map(|c| c.items.len())).unwrap_or(0);
                self.mod_cat = i;
                self.checked_at = vec![-100.0; n];
                self.pref_sel = 0;
                self.page = Page::ModPrefs;
                self.list_scroll = 0.0;
                self.sfx(audio, &self.confirm_sfx, 1.0);
            }
            // A mod's key: its item's callback opens the mod's own prompt.
            Page::Controls if self.ctl_sel >= CONTROL_ROWS.len() * 2 => self.press_mod_cell(audio),
            Page::Controls => self.rebinding = Some(Some(raw)),
            Page::OffTab => match self.off.sel {
                0 => self.toggle_editing(audio),
                1 => {
                    settings.global_offset = 0;
                    self.dirty = true;
                    self.sfx(audio, &self.confirm_sfx, 1.0);
                }
                k => {
                    // The calibration and test open full screen, over their own music.
                    self.sfx(audio, &self.confirm_sfx, 1.0);
                    let v = music.volume();
                    music.fade(v, 0.0, 0.5);
                    self.to_offsets_at = Some(self.time + 0.5);
                    self.off_start = Some(k);
                }
            },
            Page::Offsets => {}
            Page::StrumPos => {
                use super::strum_pos::StrumKey;
                if !matches!(self.ui_rows(settings).get(self.strum.sel()).map(|r| &r.val), Some(RowVal::Action)) {
                    self.toggle_editing(audio);
                } else if let StrumKey::Changed = self.strum.key(KeyCode::Enter, false, settings) {
                    self.dirty = true;
                    self.sfx(audio, &self.confirm_sfx, 1.0);
                }
            }
            Page::NoteSkin => {
                let rows = self.skin_page.ui_rows(settings);
                let Some(&(_, _, _, kind, usable)) = rows.get(self.skin_page.sel()) else { return };
                if !usable {
                    self.back(audio);
                } else if kind == 1 {
                    self.toggle_editing(audio);
                } else {
                    let k = self.skin_page.key(KeyCode::Enter, Some(KeyCode::Enter), false, settings);
                    self.skin_result(k, audio);
                }
            }
        }
    }

    fn toggle_editing(&mut self, audio: &Audio) {
        self.editing = !self.editing;
        self.hold = Hold::default();
        self.sfx(audio, &self.scroll_sfx, 0.6);
    }

    /// What a NOTE SKIN key did.
    fn skin_result(&mut self, k: super::note_skin::SkinKey, audio: &Audio) {
        use super::note_skin::SkinKey;
        match k {
            SkinKey::None | SkinKey::Back => {}
            SkinKey::Scroll => self.sfx(audio, &self.scroll_sfx, 0.4),
            SkinKey::Changed => {
                self.sfx(audio, &self.scroll_sfx, 0.4);
                self.dirty = true;
            }
            SkinKey::Refused => self.back(audio),
        }
    }

    /// Left (-1) or right (+1) while editing a value. `pressed`: not a repeat.
    fn step_value(&mut self, dir: i32, pressed: bool, settings: &mut Settings, audio: &Audio) {
        let code = if dir > 0 { KeyCode::ArrowRight } else { KeyCode::ArrowLeft };
        match self.page {
            Page::Prefs | Page::ModPrefs => self.step_pref(settings, audio, dir, pressed),
            Page::OffTab => self.step_offset(settings, dir),
            Page::StrumPos => {
                use super::strum_pos::StrumKey;
                match self.strum.key(code, !pressed, settings) {
                    StrumKey::Changed => self.dirty = true,
                    StrumKey::Scroll => self.sfx(audio, &self.scroll_sfx, 0.4),
                    _ => {}
                }
            }
            Page::NoteSkin => {
                let k = self.skin_page.key(code, Some(code), !pressed, settings);
                self.skin_result(k, audio);
            }
            _ => {}
        }
    }

    /// The selected row repeats while left or right is held (numbers).
    fn on_number_row(&self) -> bool {
        match self.page {
            Page::Prefs => self.pref_list.get(self.pref_sel).is_some_and(|p| matches!(p.kind, PrefKind::Num { .. })),
            Page::ModPrefs => true,
            Page::OffTab => self.off.sel == 0,
            Page::StrumPos => self.strum.on_number_row(),
            Page::NoteSkin => self.skin_page.on_number_row(),
            _ => false,
        }
    }

    /// A key on the list pages: up / down pick a row, left / right change
    /// the category (or the value being edited, or the controls' column),
    /// Enter changes the row, Escape closes the menu.
    #[allow(clippy::too_many_arguments)]
    fn list_key(&mut self, code: KeyCode, raw: KeyCode, repeat: bool, settings: &mut Settings, audio: &Audio, music: &mut Music, assets: &Assets) -> MenuAction {
        // CONTROLS with a gamepad: the Keyboard / Gamepad bar above the list.
        if self.page == Page::Controls && self.ctl_device_pick.is_some() {
            return MenuAction::None;
        }
        if self.page == Page::Controls && self.ctl_on_devices {
            match code {
                KeyCode::ArrowLeft if self.ctl_device == 1 => {
                    self.ctl_device = 0;
                    self.sfx(audio, &self.scroll_sfx, 0.4);
                }
                KeyCode::ArrowRight if self.ctl_device == 0 => {
                    self.ctl_device = 1;
                    self.sfx(audio, &self.scroll_sfx, 0.4);
                }
                KeyCode::ArrowLeft | KeyCode::ArrowRight if !repeat => self.switch_tab(if code == KeyCode::ArrowRight { 1 } else { -1 }, settings, audio, assets),
                KeyCode::ArrowDown => {
                    self.ctl_on_devices = false;
                    self.sfx(audio, &self.scroll_sfx, 0.4);
                }
                KeyCode::Enter if !repeat => {
                    self.sfx(audio, &self.confirm_sfx, 1.0);
                    self.ctl_device_pick = Some(self.time);
                }
                KeyCode::Escape if !repeat => return self.close(settings, audio, assets),
                _ => {}
            }
            return MenuAction::None;
        }
        match code {
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                let dir = if code == KeyCode::ArrowUp { -1 } else { 1 };
                self.editing = false;
                if self.page == Page::Controls && self.ctl_devices && dir < 0 && self.ctl_sel / 2 == 0 {
                    self.ctl_on_devices = true;
                    self.mod_device_list();
                } else {
                    self.move_sel(dir, settings);
                }
                self.sfx(audio, &self.scroll_sfx, 0.4);
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                let dir = if code == KeyCode::ArrowRight { 1 } else { -1 };
                if self.editing {
                    if !repeat && self.on_number_row() {
                        self.hold.press(dir > 0);
                    }
                    if !repeat || !self.on_number_row() {
                        self.step_value(dir, !repeat, settings, audio);
                    }
                } else if self.page == Page::Controls && ((dir < 0 && self.ctl_sel % 2 == 1) || (dir > 0 && self.ctl_sel % 2 == 0)) {
                    self.ctl_sel = (self.ctl_sel as i32 + dir) as usize;
                    self.sfx(audio, &self.scroll_sfx, 0.4);
                } else if !repeat {
                    self.switch_tab(dir, settings, audio, assets);
                }
            }
            KeyCode::Enter if !repeat => self.activate(raw, settings, audio, music),
            KeyCode::Escape if !repeat => {
                if self.editing {
                    self.editing = false;
                    self.hold = Hold::default();
                    self.back(audio);
                } else if self.page == Page::ModPrefs {
                    self.back(audio);
                    self.page = Page::ModList;
                    self.list_scroll = self.scroll_target(settings);
                } else {
                    return self.close(settings, audio, assets);
                }
            }
            _ => {}
        }
        MenuAction::None
    }

    /// Where NOTE SKIN's own preview is drawn on the right ([x, y, w, h]),
    /// and the part of its page it shows.
    const SKIN_SRC: [f32; 4] = [680.0, 70.0, 590.0, 600.0];
    fn skin_box() -> [f32; 4] {
        let [x, _, w, _] = PREVIEW;
        [x + (w - 470.0) / 2.0, 120.0, 470.0, 478.0]
    }

    /// The mouse moved (canvas px), or the left button changed (`Some(pressed)`).
    /// Only NOTE SKIN's colour picker uses it.
    pub fn mouse(&mut self, x: f32, y: f32, button: Option<bool>, settings: &mut Settings) {
        if self.page != Page::NoteSkin || self.busy() || self.prompt.is_some() {
            return;
        }
        let b = Self::skin_box();
        let k = b[3] / Self::SKIN_SRC[3];
        let (sx, sy) = ((x - b[0]) / k + Self::SKIN_SRC[0], (y - b[1]) / k + Self::SKIN_SRC[1]);
        if self.skin_page.mouse(sx, sy, button, settings) {
            self.dirty = true;
            self.editing = false;
        }
    }

    fn close(&mut self, settings: &mut Settings, audio: &Audio, assets: &Assets) -> MenuAction {
        self.leave_tab(settings, assets);
        self.back(audio);
        self.exiting = true;
        MenuAction::CloseOptions
    }


    /// The rows of the preferences page being shown.
    fn rows(&self, settings: &Settings) -> Vec<Row> {
        use crate::mod_options::ModPrefKind;
        if self.page == Page::ModPrefs {
            let Some((_, reg)) = &self.mods else { return vec![] };
            let reg = reg.borrow();
            let Some(c) = reg.categories.get(self.mod_cat) else { return vec![] };
            return c
                .items
                .iter()
                .map(|p| Row {
                    name: p.name.clone(),
                    desc: p.desc.clone(),
                    val: match &p.kind {
                        ModPrefKind::Check(b) => RowVal::Check(*b),
                        ModPrefKind::Num { v, decimals, pct, .. } => RowVal::Text(p.shown.clone().unwrap_or_else(|| crate::mod_options::num_text(*v, *decimals, *pct))),
                        ModPrefKind::Enum { keys, cur, .. } => RowVal::Text(keys.get(*cur).cloned().unwrap_or_default()),
                    },
                    blocked: false,
                    header: None,
                })
                .collect();
        }
        let mut rows: Vec<Row> = self
            .pref_list
            .iter()
            .map(|p| Row {
                name: p.name.to_owned(),
                desc: p.desc.to_owned(),
                val: match &p.kind {
                    PrefKind::Check(get, _) => RowVal::Check(get(settings)),
                    PrefKind::Num { get, pct, .. } => {
                        let v = get(settings);
                        RowVal::Text(if *pct { format!("{v}%") } else { v.to_string() })
                    }
                    PrefKind::Enum { names, get, .. } => RowVal::Text(names[get(settings)].to_owned()),
                },
                blocked: pref_blocked(p.name, settings),
                header: None,
            })
            .collect();
        if self.cat == Cat::System {
            rows.push(Row::new(CLEAR_SAVE, "Deletes your scores and settings. This can't be undone.", RowVal::Action));
        }
        rows
    }

    /// Left/right on a mod's number or choice item: change it and tell the mod.
    fn step_mod(&mut self, audio: &Audio, dir: i32, pressed: bool) {
        use crate::mod_options::ModPrefKind;
        let Some((scripts, reg)) = &mut self.mods else { return };
        let reg = reg.clone();
        let (cb, args) = {
            let mut r = reg.borrow_mut();
            let Some(p) = r.categories.get_mut(self.mod_cat).and_then(|c| c.items.get_mut(self.pref_sel)) else { return };
            let args = match &mut p.kind {
                ModPrefKind::Num { v, min, max, step, decimals, pct, .. } => {
                    let (lo, hi) = (min.min(*max), max.max(*min));
                    let k = 10f64.powi(*decimals as i32);
                    let nv = ((*v + dir as f64 * *step) * k).round() / k;
                    let nv = nv.clamp(lo, hi);
                    if nv == *v {
                        return;
                    }
                    *v = nv;
                    vec![if *pct { Value::Int(nv as i64) } else { Value::Float(nv) }]
                }
                ModPrefKind::Enum { keys, values, cur } if pressed && !keys.is_empty() => {
                    *cur = (*cur as i32 + dir).rem_euclid(keys.len() as i32) as usize;
                    vec![Value::str(&keys[*cur]), values.get(*cur).cloned().unwrap_or(Value::Null)]
                }
                _ => return,
            };
            (p.callback.clone(), args)
        };
        scripts.call_value(audio, &cb, args);
        scripts.carry_module_fields();
        let mut r = reg.borrow_mut();
        if let Some(p) = r.categories.get_mut(self.mod_cat).and_then(|c| c.items.get_mut(self.pref_sel)) {
            format_mod_num(scripts, audio, p);
        }
    }

    /// Enter on a mod's checkbox.
    fn toggle_mod(&mut self, audio: &Audio, i: usize) {
        use crate::mod_options::ModPrefKind;
        let Some((scripts, reg)) = &mut self.mods else { return };
        let cb = {
            let mut r = reg.borrow_mut();
            let Some(p) = r.categories.get_mut(self.mod_cat).and_then(|c| c.items.get_mut(i)) else { return };
            let ModPrefKind::Check(b) = &mut p.kind else { return };
            *b = !*b;
            if *b {
                if let Some(t) = self.checked_at.get_mut(i) {
                    *t = self.time;
                }
            }
            (p.callback.clone(), *b)
        };
        let reg = reg.clone();
        scripts.call_value(audio, &cb.0, vec![Value::Bool(cb.1)]);
        scripts.carry_module_fields();
        crate::mod_options::refresh(&reg);
    }

    fn sfx(&self, audio: &Audio, s: &Option<Arc<Pcm>>, v: f32) {
        if let Some(s) = s {
            audio.play_sfx(s.clone(), v);
        }
    }

    fn busy(&self) -> bool {
        self.flicker.is_some() || self.exiting || self.to_offsets_at.is_some()
    }

    /// `MenuTypedList.accept` for a non-instant item: confirm, flicker, then run.
    fn accept(&mut self, audio: &Audio, idx: usize, p: Pending) {
        self.sfx(audio, &self.confirm_sfx, 1.0);
        self.flicker = Some((self.time, idx, p));
    }

    fn back(&mut self, audio: &Audio) {
        self.sfx(audio, &self.cancel_sfx, 1.0);
    }

    /// The song position the offsets page runs on: the music clock within the
    /// loop, plus the global offset (as gameplay applies it) unless calibrating.
    fn offsets_pos(&self, settings: &Settings, music: &Music, audio: &Audio) -> f64 {
        let t = music.time_ms(audio);
        let len = music.loop_len_ms().max(1.0);
        let local = t.rem_euclid(len);
        local + if self.off.calibrating { 0.0 } else { settings.global_offset as f64 }
    }

    /// A key press. `menu` is the key translated through the UI bindings.
    #[allow(clippy::too_many_arguments)]
    pub fn key_down(
        &mut self,
        raw: KeyCode,
        menu: Option<KeyCode>,
        repeat: bool,
        settings: &mut Settings,
        audio: &Audio,
        music: &mut Music,
        assets: &Assets,
    ) -> MenuAction {
        // Mods see keys through `FlxG.keys`.
        if let (Some((scripts, _)), false) = (&mut self.mods, repeat) {
            scripts.key_event(raw, true);
        }
        // Rebinding waits for a key release; the popup closes on Escape release.
        if self.rebinding.is_some() || self.popup || (self.page == Page::Controls && self.mod_grid_busy()) {
            return MenuAction::None;
        }
        // First boot: only the calibration takes keys; once it's done the menu closes by itself.
        if self.first_time && (self.page != Page::Offsets || self.off.should != 1) {
            return MenuAction::None;
        }
        if self.page == Page::Offsets && self.off.should == 1 {
            if repeat {
                return MenuAction::None;
            }
            if menu == Some(KeyCode::Escape) {
                if !self.first_time {
                    self.exit_calibration(true, settings, audio);
                }
                return MenuAction::None;
            }
            let pos = self.offsets_pos(settings, music, audio);
            if self.off.calibrating {
                self.calibration_press(pos, settings, audio);
            } else if let Some(lane) = settings.controls.note_lane(raw) {
                self.test_press(lane, pos);
            }
            return MenuAction::None;
        }
        if matches!(raw, KeyCode::ShiftLeft | KeyCode::ShiftRight) {
            self.strum.shift = true;
            self.skin_page.shift = true;
        }
        // NOTE SKIN reads raw keys too (hex digits, Ctrl+C / Ctrl+V, R).
        let nav_key = matches!(menu, Some(KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Enter | KeyCode::Escape));
        if self.page == Page::NoteSkin && !self.busy() && self.prompt.is_none() && (self.skin_page.typing() || !nav_key) {
            let k = self.skin_page.key(raw, menu, repeat, settings);
            let used = !matches!(k, super::note_skin::SkinKey::None);
            self.skin_result(k, audio);
            if used || self.skin_page.typing() {
                return MenuAction::None;
            }
        }
        // The HUD page's easter egg.
        if !repeat && !self.busy() && self.prompt.is_none() && matches!(self.tabs().get(self.tab), Some((_, Tab::Prefs(Cat::Hud)))) && self.gman.key(raw, self.time, audio, 0.8) {
            return MenuAction::None;
        }
        // Q / E move along the bar too.
        if matches!(raw, KeyCode::KeyQ | KeyCode::KeyE) && !repeat && !self.editing && !self.busy() && self.prompt.is_none() && self.page != Page::Offsets {
            self.switch_tab(if raw == KeyCode::KeyE { 1 } else { -1 }, settings, audio, assets);
            return MenuAction::None;
        }
        let Some(code) = menu else { return MenuAction::None };
        if self.busy() {
            return MenuAction::None;
        }
        if let Some(sel) = self.prompt {
            match code {
                KeyCode::ArrowLeft | KeyCode::ArrowRight if !repeat => {
                    self.prompt = Some(1 - sel);
                    self.sfx(audio, &self.scroll_sfx, 0.4);
                }
                // No Escape: the page behind is disabled and `Prompt` has no back action.
                KeyCode::Enter if !repeat => self.accept(audio, sel, Pending::Prompt(sel == 0)),
                _ => {}
            }
            return MenuAction::None;
        }
        if self.page == Page::Offsets {
            // The calibration / test page, after a run: back to the list.
            if code == KeyCode::Escape && !repeat && self.off.should == 0 && !self.first_time {
                self.back(audio);
                self.leave_offsets(audio, music, assets);
            }
            return MenuAction::None;
        }
        self.list_key(code, raw, repeat, settings, audio, music, assets)
    }

    /// Listening for a key to bind (global hotkeys stay quiet).
    pub fn capturing(&self) -> bool {
        self.rebinding.is_some()
    }

    pub fn key_up(&mut self, raw: KeyCode, menu: Option<KeyCode>, settings: &mut Settings, audio: &Audio) {
        if let Some((scripts, _)) = &mut self.mods {
            scripts.key_event(raw, false);
        }
        if matches!(raw, KeyCode::ShiftLeft | KeyCode::ShiftRight) {
            self.strum.shift = false;
            self.skin_page.shift = false;
        }
        self.skin_page.key_up(raw);
        if matches!(menu, Some(KeyCode::ArrowLeft)) {
            self.hold.release(false);
        }
        if matches!(menu, Some(KeyCode::ArrowRight)) {
            self.hold.release(true);
        }
        if self.page == Page::Offsets && self.off.should == 1 && !self.off.calibrating {
            if let Some(lane) = settings.controls.note_lane(raw) {
                self.off.strums[lane] = (0, self.time);
            }
        }
        if self.popup {
            if raw == KeyCode::Escape || (self.ctl_pad && raw == PAD_BACK) {
                self.popup = false;
            }
            return;
        }
        let Some(opened_by) = self.rebinding else { return };
        // The key that opened the prompt doesn't count until it's released.
        if opened_by == Some(raw) {
            self.rebinding = Some(None);
            return;
        }
        let (row, col) = (self.ctl_sel / 2, self.ctl_sel % 2);
        let control = CONTROL_ROWS[row].1;
        let new = match raw {
            KeyCode::Escape => {
                self.rebinding = None;
                return;
            }
            KeyCode::Backspace => None,
            // On the gamepad, Back cancels and any other button binds.
            PAD_BACK if self.ctl_pad => {
                self.rebinding = None;
                return;
            }
            k if self.ctl_pad && crate::pad::is_pad(k) => Some(k),
            k if !self.ctl_pad && crate::settings::key_id(k).is_some() => Some(k),
            _ => return,
        };
        self.rebinding = None;
        if rebind_on(&mut settings.controls, self.ctl_pad, control, col, new) {
            self.dirty = true;
        } else {
            self.popup = true;
        }
        let _ = audio;
    }

    fn step_pref(&mut self, settings: &mut Settings, audio: &Audio, dir: i32, pressed: bool) {
        if self.page == Page::ModPrefs {
            self.step_mod(audio, dir, pressed);
            return;
        }
        let Some(p) = self.pref_list.get(self.pref_sel) else { return };
        if pref_blocked(p.name, settings) {
            return;
        }
        match &p.kind {
            PrefKind::Num { get, set, min, max, step, .. } => {
                let v = (get(settings) + dir * step).clamp(*min, *max);
                if v != get(settings) {
                    set(settings, v);
                    self.dirty = true;
                }
            }
            PrefKind::Enum { names, get, set } if pressed => {
                let i = (get(settings) as i32 + dir).rem_euclid(names.len() as i32) as usize;
                set(settings, i);
                self.dirty = true;
            }
            _ => {}
        }
    }

    fn step_offset(&mut self, settings: &mut Settings, dir: i32) {
        let v = (settings.global_offset + dir).clamp(-1500, 1500);
        if v != settings.global_offset {
            settings.global_offset = v;
            self.dirty = true;
        }
    }

    fn run_pending(&mut self, p: Pending, settings: &mut Settings, _audio: &Audio, _music: &mut Music) -> MenuAction {
        match p {
            Pending::Prompt(yes) => {
                self.prompt = None;
                if yes {
                    // Save.clearData(), then FlxG.switchState(InitState).
                    let _ = std::fs::remove_file(crate::settings::settings_path());
                    *settings = Settings::default();
                    self.dirty = true;
                    self.exiting = true;
                    return MenuAction::Restart;
                }
            }
        }
        MenuAction::None
    }

    fn fade_drums(&mut self, to: f32, dur: f32) {
        let from = self.drums_volume();
        self.off.drums_fade = Some((from, to, self.time, dur));
    }

    fn drums_volume(&self) -> f32 {
        match self.off.drums_fade {
            Some((a, b, at, dur)) => lerp(a, b, ((self.time - at) / dur.max(1e-3)).clamp(0.0, 1.0)),
            None => 0.0,
        }
    }

    /// First boot: go to the offsets page and calibrate (see `first_time`).
    pub fn begin_first_time(&mut self, music: &mut Music) {
        self.first_time = true;
        let v = music.volume();
        music.fade(v, 0.0, 0.5);
        self.to_offsets_at = Some(self.time + 0.5);
    }

    fn start_calibration(&mut self, settings: &mut Settings, audio: &Audio, music: &Music) {
        let o = &mut self.off;
        o.notes.clear();
        o.jump_text = if self.first_time {
            "Welcome! First, set up your timing:\npress any key to the beat!".into()
        } else {
            "Press any key to the beat!".into()
        };
        o.count_text = "Current Offset: 0ms".into();
        o.calibrating = true;
        o.differences.clear();
        o.offset_lerp = 0.0;
        o.saved_offset = settings.global_offset;
        // Saved and zeroed so the player can recalibrate from scratch.
        settings.global_offset = 0;
        o.should = 1;
        o.temp_offset = 0;
        o.applied = 0.0;
        o.got_mad = false;
        let pos = self.offsets_pos(settings, music, audio);
        self.off.arrow_beat = (pos / OFFSET_BEAT_MS).floor() + 4.0;
        self.off.last_local = pos;
        self.fade_drums(1.0, 1.0);
    }

    fn start_test(&mut self, settings: &Settings, audio: &Audio, music: &Music) {
        let pos = self.offsets_pos(settings, music, audio);
        let o = &mut self.off;
        o.should = 1;
        o.notes.clear();
        let b = pos / OFFSET_BEAT_MS;
        let floored = b.floor();
        o.arrow_beat = floored - floored.rem_euclid(4.0) + 4.0;
        o.last_dir = 0;
        if (o.arrow_beat - b).floor() < 4.0 {
            o.arrow_beat += o.arrow_beat.rem_euclid(4.0) + 4.0;
        }
        o.jump_text = "Hit the notes as they come in!".into();
        o.differences.clear();
        o.last_local = pos;
        self.fade_drums(1.0, 1.0);
    }

    fn exit_calibration(&mut self, cancel: bool, settings: &mut Settings, audio: &Audio) {
        self.off.should = -1;
        self.off.temp_offset = 0;
        if cancel {
            if self.off.calibrating {
                settings.global_offset = self.off.saved_offset;
            }
            self.sfx(audio, &self.cancel_sfx, 1.0);
        } else {
            self.sfx(audio, &self.confirm_sfx, 1.0);
        }
        self.dirty = true;
        self.fade_drums(0.0, 1.0);
    }

    fn calibration_press(&mut self, pos: f64, settings: &mut Settings, audio: &Audio) {
        let b = pos / OFFSET_BEAT_MS;
        let ms = (b.round() - b) * OFFSET_BEAT_MS;
        let o = &mut self.off;
        if let Some(i) = (0..o.arrows.len()).min_by(|&x, &y| (o.arrows[x].0 - b).abs().total_cmp(&(o.arrows[y].0 - b).abs())) {
            let time_diff = (o.arrows[i].0 - b) * OFFSET_BEAT_MS;
            if (time_diff - o.temp_offset as f64).abs() <= 80.0 {
                o.arrows.remove(i);
            }
        }
        if o.consistency() > 40.0 && o.differences.len() > 8 {
            o.jump_text = "Try to be a little more consistent with your timing!".into();
            o.differences.clear();
            o.temp_offset = 0;
            o.applied = 0.0;
            o.got_mad = true;
            return;
        }
        o.add_difference(ms);
        let actual = ms - o.temp_offset as f64;
        let n = o.differences.len();
        if n >= 30 {
            o.jump_text = "Calibration complete!".into();
            settings.global_offset = o.temp_offset;
            if self.first_time {
                settings.offset_calibrated = true;
                settings.save();
            }
            self.exit_calibration(false, settings, audio);
            return;
        }
        if !o.got_mad {
            o.jump_text = if actual.abs() < 45.0 { "Great job" } else { "Nice job" }.into();
            o.jump_text += if n < 8 { ", keep going!" } else { "!" };
        }
        o.jump_text += &format!("\n{n}/30");
        o.got_mad = false;
        o.scale_mod = 0.75;
    }

    fn test_press(&mut self, lane: usize, pos: f64) {
        let o = &mut self.off;
        let hit = o
            .notes
            .iter()
            .position(|n| !n.hit && n.lane == lane && (n.time - pos).abs() <= funkin_core::constants::HIT_WINDOW_MS);
        match hit {
            None => o.strums[lane] = (1, self.time),
            Some(i) => {
                let diff = (o.notes[i].time - pos) as i32;
                o.notes[i].hit = true;
                o.add_difference(diff as f64);
                o.jump_text = if diff == 0 {
                    "Perfect!\n".into()
                } else if diff > 0 {
                    format!("Early!\n{diff}ms")
                } else {
                    format!("Late!\n{diff}ms")
                };
                o.jump_text += &format!("\nAvg: {}ms", o.average() as i32);
                o.strums[lane] = (2, self.time);
            }
        }
    }

    fn leave_offsets(&mut self, audio: &Audio, music: &mut Music, assets: &Assets) {
        // exitOffsets: drums and music fade out, then freakyMenu restarts.
        self.fade_drums(0.0, 0.5);
        self.page = Page::OffTab;
        if music.play_menu(audio, assets, "freakyMenu", true) {
            music.fade(0.0, 1.0, 0.5);
        }
        self.drums = None;
    }

    fn enter_offsets(&mut self, audio: &Audio, music: &mut Music, assets: &Assets) {
        let main = Pcm::load_ogg(&assets.music_path("offsetsLoop")).map(Track::new);
        let drums = Pcm::load_ogg(&assets.music_path("offsetsLoop").with_file_name("drumsLoop.ogg")).map(Track::new);
        match (main, drums) {
            (Ok(m), Ok(d)) => {
                d.set_volume(0.0);
                music.start_layered(audio, "offsetsLoop", m, vec![d.clone()]);
                music.fade(0.0, 1.0, 1.0);
                self.drums = Some(d);
            }
            (Ok(m), Err(e)) | (Err(e), Ok(m)) => {
                log::warn!("offsets music: {e}");
                music.start_layered(audio, "offsetsLoop", m, vec![]);
                music.fade(0.0, 1.0, 1.0);
            }
            (Err(e), Err(_)) => log::warn!("offsets music: {e}"),
        }
        self.off.drums_fade = None;
        self.page = Page::Offsets;
    }

    pub fn update(&mut self, dt: f32, settings: &mut Settings, audio: &Audio, music: &mut Music, assets: &Assets) -> MenuAction {
        self.time += dt;
        if let Some((scripts, _)) = &mut self.mods {
            scripts.state.pad_connected = self.gamepad_present;
            scripts.update_modules(audio, dt);
        }
        if let Some(t) = self.to_offsets_at {
            if self.time >= t {
                self.to_offsets_at = None;
                self.enter_offsets(audio, music, assets);
                if self.first_time {
                    self.off.sel = 2;
                    self.start_calibration(settings, audio, music);
                } else if let Some(k) = self.off_start.take() {
                    self.off.sel = k;
                    self.off_ran = true;
                    if k == 2 {
                        self.start_calibration(settings, audio, music);
                    } else {
                        self.start_test(settings, audio, music);
                    }
                }
            }
        }
        // OFFSETS: the calibration or test is over (and its closing animation): back to the list.
        if self.off_ran && self.page == Page::Offsets && self.off.should == 0 && !self.first_time {
            self.off_ran = false;
            self.leave_offsets(audio, music, assets);
        }
        // First boot: calibrated, and its closing animation done: on to the main menu.
        if self.first_time && settings.offset_calibrated && self.page == Page::Offsets && self.off.should == 0 && !self.exiting {
            self.first_time = false;
            self.leave_offsets(audio, music, assets);
            self.exiting = true;
            self.dirty = true;
            return MenuAction::CloseOptions;
        }
        let mut action = MenuAction::None;
        if let Some((start, _, p)) = self.flicker {
            if self.time - start >= 1.0 {
                self.flicker = None;
                action = self.run_pending(p, settings, audio, music);
            }
        }
        // Held left/right repeats on number items.
        let steps = self.hold.tick(dt);
        if steps != 0 && self.editing && !self.busy() && self.prompt.is_none() {
            match self.page {
                Page::Prefs | Page::ModPrefs => self.step_pref(settings, audio, steps, false),
                Page::OffTab if self.off.sel == 0 => self.step_offset(settings, steps),
                Page::StrumPos => {
                    if self.strum.step(settings, steps) {
                        self.dirty = true;
                    }
                }
                Page::NoteSkin => {
                    if self.skin_page.step(settings, steps) {
                        self.dirty = true;
                    }
                }
                _ => {}
            }
        }
        if let Some(d) = &self.drums {
            d.set_volume(self.drums_volume());
        }
        // The bar and the list glide to the selection.
        let target = self.bar_target.get();
        self.bar_x = if self.bar_x.is_nan() { target } else { follow_lerp(self.bar_x, target, dt, 0.18) };
        let target = self.scroll_target(settings);
        self.list_scroll = follow_lerp(self.list_scroll, target, dt, 0.2);
        match self.page {
            Page::Controls => {
                if let Some(at) = self.ctl_device_pick {
                    // selectDevice, after the 1 s flicker.
                    if self.time - at >= 1.0 {
                        self.ctl_device_pick = None;
                        self.ctl_pad = self.ctl_device == 1;
                        self.ctl_on_devices = false;
                        self.mod_select_device(audio);
                    }
                }
                self.sync_mod_grid();
            }
            Page::Offsets => {
                let pos = self.offsets_pos(settings, music, audio);
                self.update_offsets(dt, pos, settings, audio);
            }
            Page::StrumPos => self.strum.update(dt),
            Page::NoteSkin => self.skin_page.update(dt, assets),
            _ => {}
        }
        // NOTE SKIN fills its list from the assets; keep it ready for the tab.
        if self.page != Page::NoteSkin {
            self.skin_page.update(0.0, assets);
        }
        action
    }

    fn update_offsets(&mut self, dt: f32, pos: f64, settings: &mut Settings, audio: &Audio) {
        let o = &mut self.off;
        let b = pos / OFFSET_BEAT_MS;
        // The loop wrapped: carry arrows over and restart the test notes.
        if pos < o.last_local - 1000.0 {
            let last_b = o.last_local / OFFSET_BEAT_MS;
            for a in &mut o.arrows {
                a.0 = b + (a.0 - last_b);
            }
            o.arrow_beat = if o.calibrating { o.arrows.last().map(|a| a.0).unwrap_or(b) } else { 4.0 };
            o.notes.clear();
        }
        o.last_local = pos;
        if o.should == 1 && o.calibrating {
            o.lerp_time = (o.lerp_time + dt * 2.0).min(1.0);
            o.applied = o.last_offset + (o.temp_offset as f64 - o.last_offset) * o.lerp_time as f64;
            o.count_text = format!("Current Offset: {}ms", o.applied as i32);
            let applied = o.applied;
            let enough = o.differences.len() >= 8;
            for a in &mut o.arrows {
                if a.0 * OFFSET_BEAT_MS - applied - pos < -180.0 {
                    a.1 -= dt * 5.0;
                }
            }
            o.arrows.retain(|a| a.1 > 0.0 && enough);
            while b >= o.arrow_beat - 1.0 {
                o.arrow_beat = (o.arrow_beat - o.arrow_beat.rem_euclid(2.0)) + 2.0;
                if enough {
                    o.arrows.push((o.arrow_beat, 1.0));
                }
            }
        } else if o.should == 1 {
            while b >= o.arrow_beat - 2.0 && b < 124.0 {
                o.arrow_beat += 1.0;
                o.notes.push(TestNote { time: o.arrow_beat * OFFSET_BEAT_MS, lane: o.last_dir, hit: false });
                if (o.arrow_beat % 8.0).floor() == 0.0 {
                    o.notes.push(TestNote { time: o.arrow_beat * OFFSET_BEAT_MS, lane: 2, hit: false });
                }
                o.last_dir = (o.last_dir + 1) % 4;
            }
            if b >= 124.0 && o.last_dir != 0 {
                o.last_dir = 0;
            }
            o.notes.retain(|n| pos - n.time < 2000.0);
        } else {
            for a in &mut o.arrows {
                a.1 -= dt * 5.0;
            }
            o.arrows.retain(|a| a.1 > 0.0);
        }
        o.lerped = (o.lerped + dt / 2.0).min(1.0);
        if o.should == 1 {
            o.offset_lerp = (o.offset_lerp + dt / 2.0).min(1.0);
        } else if o.should == -1 {
            o.offset_lerp -= dt / 3.0;
            if o.offset_lerp <= 0.0 {
                o.calibrating = false;
                o.offset_lerp = 0.0;
                o.should = 0;
            }
        }
        if o.scale_mod < 1.0 {
            o.scale_mod = (o.scale_mod + dt / 2.0).min(1.0);
        }
        let _ = (settings, audio);
    }


    /// The controls mods added (their cells show what the mods' scripts wrote).
    fn mod_ctl_rows(&self) -> Vec<ModCtlRow> {
        use crate::mod_options::CtlRow;
        let Some((_, reg)) = &self.mods else { return vec![] };
        let reg = reg.borrow();
        let cells = reg.mod_cells();
        let text = |v: &Value, k: &str| v.field(k).map(|t| t.to_string()).unwrap_or_default();
        let mut out = Vec::new();
        let mut headers = Vec::new();
        for r in &reg.ctl_rows {
            match r {
                CtlRow::Header(h) => headers.push(text(h, "text")),
                CtlRow::Label(l) => {
                    let i = out.len() * 2;
                    let cell = |j: usize| cells.get(j).and_then(|c| c.field("label")).map(|l| text(&l, "text")).unwrap_or_else(|| "---".into());
                    out.push(ModCtlRow { headers: std::mem::take(&mut headers), label: text(l, "text"), keys: [cell(i), cell(i + 1)] });
                }
            }
        }
        out
    }

    /// A mod's prompt is open, or it turned the grid off.
    fn mod_grid_busy(&self) -> bool {
        let Some((_, reg)) = &self.mods else { return false };
        let reg = reg.borrow();
        reg.open_prompt().is_some() || (!self.ctl_on_devices && self.ctl_device_pick.is_none() && reg.ctl_grid.field("enabled").is_some_and(|e| !e.truthy()))
    }

    /// `selectDevice`, once the device flicker ends: the page's `currentDevice`,
    /// then a mod's own `deviceList` callback if it set one.
    fn mod_select_device(&mut self, audio: &Audio) {
        use crate::mod_options::set_field;
        let Some((scripts, reg)) = &mut self.mods else { return };
        let (page, list, grid) = {
            let r = reg.borrow();
            (r.ctl_page.clone(), r.ctl_page.field("deviceList"), r.ctl_grid.clone())
        };
        let dev = if self.ctl_pad { crate::mod_options::device_gamepad(0) } else { Value::Enum("Device".into(), "Keys".into()) };
        set_field(&page, "currentDevice", dev);
        set_field(&grid, "enabled", Value::Bool(true));
        let cb = match list.and_then(|l| l.field("members")) {
            Some(Value::Array(m)) => m.borrow().get(self.ctl_device).and_then(|i| i.field("callback")),
            _ => None,
        };
        if let Some(cb) = cb.filter(|c| !matches!(c, Value::Null)) {
            scripts.call_value(audio, &cb, vec![]);
        }
    }

    /// `goToDeviceList`.
    fn mod_device_list(&mut self) {
        let Some((_, reg)) = &self.mods else { return };
        let r = reg.borrow();
        crate::mod_options::set_field(&r.ctl_grid, "enabled", Value::Bool(false));
        if let Some(l) = r.ctl_page.field("deviceList") {
            crate::mod_options::set_field(&l, "enabled", Value::Bool(true));
        }
        crate::mod_options::set_field(&r.ctl_page, "deviceListSelected", Value::Bool(true));
        crate::mod_options::set_field(&r.ctl_page, "canExit", Value::Bool(true));
    }

    /// The controls page's `controlGrid.selectedIndex` / `selectedItem` follow the selection.
    fn sync_mod_grid(&self) {
        let Some((_, reg)) = &self.mods else { return };
        let r = reg.borrow();
        let item = match r.ctl_grid.field("members") {
            Some(Value::Array(m)) => m.borrow().get(self.ctl_sel).cloned().unwrap_or(Value::Null),
            _ => Value::Null,
        };
        crate::mod_options::set_field(&r.ctl_grid, "selectedIndex", Value::Int(self.ctl_sel as i64));
        crate::mod_options::set_field(&r.ctl_grid, "selectedItem", item);
    }

    /// Enter on a mod's key cell: `controlGrid` points at it, then its callback runs.
    fn press_mod_cell(&mut self, audio: &Audio) {
        if self.mods.is_none() {
            return;
        }
        self.sfx(audio, &self.confirm_sfx, 1.0);
        let i = self.ctl_sel - CONTROL_ROWS.len() * 2;
        let Some((scripts, reg)) = &mut self.mods else { return };
        let (grid, cell) = {
            let r = reg.borrow();
            (r.ctl_grid.clone(), r.mod_cells().get(i).cloned())
        };
        let Some(cell) = cell else { return };
        crate::mod_options::set_field(&grid, "selectedIndex", Value::Int(self.ctl_sel as i64));
        crate::mod_options::set_field(&grid, "selectedItem", cell.clone());
        let cb = cell.field("callback").unwrap_or(Value::Null);
        scripts.call_value(audio, &cb, vec![]);
    }

    /// Is item `idx` hidden by the accept flicker right now?
    fn flickered(&self, idx: usize, page: Page) -> bool {
        let _ = (idx, page);
        false
    }

    pub fn draw(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings, debug: &crate::overlay::DebugOverlay) {
        gfx.begin([0.0, 0.0, 0.0, 1.0]);
        // menuBG: 1.1x the screen width, centred, no scroll.
        let s = VIEW_W * 1.1 / self.bg_size.0;
        let (w, h) = (self.bg_size.0 * s, self.bg_size.1 * s);
        gfx.sprite(self.bg, (VIEW_W - w) / 2.0, (VIEW_H - h) / 2.0, s, WHITE);
        let bold = &fonts.bold;
        if self.page == Page::Offsets {
            // The calibration and test take the whole screen.
            self.draw_offsets(gfx, fonts, skin, settings);
        } else {
            // Darker behind the list: solid, then a smooth fade out (2 px steps).
            let (solid, fade) = (560.0, 200.0);
            gfx.rect(0.0, 0.0, solid, VIEW_H, [0.0, 0.0, 0.0, 0.5]);
            let steps = (fade / 2.0) as usize;
            for k in 0..steps {
                let t = (k as f32 + 0.5) / steps as f32;
                let a = 0.5 * (1.0 - t * t * (3.0 - 2.0 * t));
                gfx.rect(solid + k as f32 * 2.0, 0.0, 2.0, VIEW_H, [0.0, 0.0, 0.0, a]);
            }
            self.draw_bar(gfx, fonts);
            let rows = self.ui_rows(settings);
            self.draw_list(gfx, fonts, &rows);
            self.draw_preview(gfx, fonts, skin, settings, &rows, debug);
            self.draw_desc(gfx, fonts, &rows);
            if self.page == Page::Controls {
                self.draw_controls_overlay(gfx, fonts);
            }
        }
        self.gman.draw(gfx, self.time);
        if let Some(sel) = self.prompt {
            // Prompt: a dimmed screen, the yellow box, the text and two buttons.
            gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 128.0 / 255.0]);
            gfx.rect(100.0, 100.0, VIEW_W - 200.0, VIEW_H - 200.0, YELLOW);
            draw_block(gfx, bold, "This will delete\n\nALL your save data.\n\nAre you sure?", 100.0);
            let yes_w = bold.width("Delete", 1.0);
            let by = VIEW_H - bold.max_height - 100.0;
            for (i, (label, x)) in [("Delete", VIEW_W - yes_w - 100.0), ("Cancel", 100.0)].iter().enumerate() {
                if let Some((start, j, Pending::Prompt(_))) = self.flicker {
                    if j == i && !flicker_visible(self.time - start, 0.06) {
                        continue;
                    }
                }
                let a = if i == sel { 1.0 } else { IDLE_ALPHA };
                bold.draw(gfx, label, *x, by, 1.0, [1.0, 1.0, 1.0, a]);
            }
        }
    }

    /// The categories along the top. They run off both sides of the screen,
    /// under the arrows; the bar keeps the selected one in the middle
    /// (the first ones start at the left).
    fn draw_bar(&self, gfx: &mut Gfx, fonts: &Fonts) {
        let bold = &fonts.bold;
        let tabs = self.tabs();
        let (band_y, band_h) = (14.0, 64.0);
        gfx.rect(0.0, band_y, VIEW_W, band_h, [0.0, 0.0, 0.0, 0.55]);
        gfx.rect(0.0, band_y + band_h, VIEW_W, 2.0, [1.0, 1.0, 1.0, 0.12]);
        let (gap, small, big) = (46.0, 0.42, 0.52);
        let mut xs = Vec::with_capacity(tabs.len());
        let mut x = 0.0;
        for (i, (name, _)) in tabs.iter().enumerate() {
            xs.push(x);
            x += bold.width(name, if i == self.tab { big } else { small }) + gap;
        }
        let sel_w = bold.width(tabs[self.tab].0, big);
        self.bar_target.set((VIEW_W / 2.0 - 90.0 - (xs[self.tab] + sel_w / 2.0)).min(0.0));
        let off = if self.bar_x.is_nan() { self.bar_target.get() } else { self.bar_x };
        for (i, (name, _)) in tabs.iter().enumerate() {
            let on = i == self.tab;
            let sc = if on { big } else { small };
            let bx = 90.0 + off + xs[i];
            let w = bold.width(name, sc);
            if bx + w < -20.0 || bx > VIEW_W + 20.0 {
                continue;
            }
            if on {
                gfx.rect(bx - 12.0, band_y + 4.0, w + 24.0, band_h - 8.0, [1.0, 1.0, 1.0, 0.14]);
                gfx.rect(bx - 12.0, band_y + band_h - 6.0, w + 24.0, 4.0, WHITE);
            }
            let y = band_y + (band_h - bold.max_height * sc) / 2.0 - 2.0;
            self.digits.draw(gfx, fonts, name, bx, y, sc, [1.0, 1.0, 1.0, if on { 1.0 } else { 0.55 }]);
        }
        // Fades under the arrows, then the arrows (white; dim at the ends).
        for k in 0..9 {
            let a = 0.75 * (1.0 - k as f32 / 9.0);
            gfx.rect(k as f32 * 10.0, band_y, 10.0, band_h, [0.0, 0.0, 0.0, a]);
            gfx.rect(VIEW_W - (k + 1) as f32 * 10.0, band_y, 10.0, band_h, [0.0, 0.0, 0.0, a]);
        }
        let cy = band_y + band_h / 2.0;
        arrow(gfx, 28.0, cy, -1.0, 14.0, if self.tab > 0 { 1.0 } else { 0.35 });
        arrow(gfx, VIEW_W - 28.0, cy, 1.0, 14.0, if self.tab + 1 < tabs.len() { 1.0 } else { 0.35 });
        if let Some(f) = &fonts.vcr {
            let t = format!("{} / {}", self.tab + 1, tabs.len());
            let w = f.width(gfx, &t, 14.0);
            f.draw(gfx, &t, VIEW_W - 18.0 - w, band_y + band_h + 6.0, 14.0, [1.0, 1.0, 1.0, 0.65]);
        }
    }

    /// The options down the left side: the selected row bright and bigger.
    fn draw_list(&self, gfx: &mut Gfx, fonts: &Fonts, rows: &[Row]) {
        let bold = &fonts.bold;
        let sel = self.sel_row();
        let grid = !(self.page == Page::Controls && (self.ctl_on_devices || self.ctl_device_pick.is_some()));
        let clip = [0.0, LIST_TOP, LIST_X + LIST_W + 24.0, LIST_H];
        super::options_preview::clip_begin(gfx, clip);
        // CONTROLS with a gamepad: Keyboard / Gamepad above the list.
        let mut top = LIST_TOP + 10.0;
        if self.page == Page::Controls && self.ctl_devices {
            for (i, name) in ["Keyboard", "Gamepad"].iter().enumerate() {
                let picked = self.ctl_device_pick.is_some_and(|at| i == self.ctl_device && !super::flicker_visible(self.time - at, 0.06));
                if picked {
                    continue;
                }
                let on = i == self.ctl_device;
                let a = if self.ctl_on_devices {
                    if on {
                        1.0
                    } else {
                        0.45
                    }
                } else if on {
                    0.8
                } else {
                    0.3
                };
                bold.draw(gfx, name, LIST_X + i as f32 * 280.0, top - self.list_scroll, 0.5, [1.0, 1.0, 1.0, a]);
            }
            top += 70.0;
        }
        let mut y = top - self.list_scroll;
        for (i, r) in rows.iter().enumerate() {
            if let Some(h) = &r.header {
                if let Some(f) = &fonts.vcr {
                    f.draw(gfx, &format!("- {h} -"), LIST_X, y + 8.0, 22.0, [1.0, 0.9, 0.5, 1.0]);
                }
                y += HEADER_H;
            }
            let row_y = y;
            y += ROW_H;
            if row_y < LIST_TOP - ROW_H || row_y > LIST_TOP + LIST_H {
                continue;
            }
            if self.flickered(i, self.page) {
                continue;
            }
            let on = i == sel && grid;
            let dim = if r.blocked { 0.3 } else { 1.0 };
            let a = if on { 1.0 } else { 0.5 } * dim;
            let mut tx = LIST_X;
            if let RowVal::Check(checked) = r.val {
                self.draw_checkbox(gfx, LIST_X, row_y + 4.0, checked, i, dim);
                tx += 62.0;
            }
            // The value's room on the right, then the name shrunk to fit beside it.
            let value_room = match &r.val {
                RowVal::Text(v) => value_width(gfx, fonts, v) + if on && self.editing { 92.0 } else { 0.0 } + 28.0,
                RowVal::Keys(_) => 280.0,
                _ => 0.0,
            };
            let mut sc = if on { 0.56 } else { 0.5 };
            let room = LIST_X + LIST_W - value_room - tx;
            let nw = bold.width(&r.name, sc);
            if nw > room {
                sc *= room / nw;
            }
            let ny = row_y + (ROW_H - bold.max_height * sc) / 2.0;
            self.digits.draw(gfx, fonts, &r.name, tx, ny, sc, [1.0, 1.0, 1.0, a]);
            match &r.val {
                RowVal::Text(v) => {
                    // Values in VCR (white; the bold font has no digits).
                    let vw = value_width(gfx, fonts, v);
                    let right = LIST_X + LIST_W;
                    let vx = if on && self.editing { right - vw - 34.0 } else { right - vw };
                    draw_value(gfx, fonts, v, vx, row_y + ROW_H / 2.0, if on && self.editing { 1.0 } else { a });
                    if on && self.editing {
                        arrow(gfx, right - vw - 58.0, row_y + ROW_H / 2.0, -1.0, 11.0, 1.0);
                        arrow(gfx, right - 12.0, row_y + ROW_H / 2.0, 1.0, 11.0, 1.0);
                    }
                }
                RowVal::Keys(keys) => {
                    for (col, k) in keys.iter().enumerate() {
                        let (bw, bh) = (126.0, 42.0);
                        let bx = LIST_X + LIST_W - bw - (1 - col) as f32 * (bw + 10.0);
                        let picked = on && self.ctl_sel % 2 == col;
                        let fill = if picked {
                            [1.0, 1.0, 1.0, 0.28]
                        } else if on {
                            [1.0, 1.0, 1.0, 0.1]
                        } else {
                            [0.0, 0.0, 0.0, 0.35]
                        };
                        gfx.rect(bx, row_y + 10.0, bw, bh, fill);
                        if picked {
                            gfx.rect(bx, row_y + 10.0 + bh - 3.0, bw, 3.0, WHITE);
                        }
                        if let Some(f) = &fonts.vcr {
                            let kw = f.width(gfx, k, 20.0);
                            let col_a = if k == "---" { 0.45 } else { 1.0 };
                            f.draw(gfx, k, bx + (bw - kw) / 2.0, row_y + 20.0, 20.0, [1.0, 1.0, 1.0, col_a * if on { 1.0 } else { 0.7 }]);
                        }
                    }
                }
                RowVal::Action if on => {
                    let w = bold.width(&r.name, sc);
                    let col = if r.name == CLEAR_SAVE { [1.0, 0.35, 0.35, 1.0] } else { WHITE };
                    gfx.rect(tx, ny + bold.max_height * sc + 2.0, w, 4.0, col);
                }
                _ => {}
            }
        }
        if rows.is_empty() {
            if let Some(f) = &fonts.vcr {
                f.draw(gfx, "Nothing here yet.", LIST_X, LIST_TOP + 20.0, 22.0, [1.0, 1.0, 1.0, 0.7]);
            }
        }
        super::options_preview::clip_end(gfx, clip);
    }

    /// A checkbox (`checkboxThingie`) with its top-left at (x, y).
    fn draw_checkbox(&self, gfx: &mut Gfx, x: f32, y: f32, on: bool, i: usize, dim: f32) {
        let Some((atlas, st, ch)) = &self.checkbox else { return };
        let k = 0.42;
        let (anim, t, off) = if on { (ch, self.time - self.checked_at.get(i).copied().unwrap_or(-100.0), [17.0 * k, 70.0 * k]) } else { (st, 0.0, [0.0, 0.0]) };
        if let Some(f) = anim.frame_at(t, 24.0, false) {
            atlas.draw(gfx, f, x - off[0], y - off[1], k, [1.0, 1.0, 1.0, dim]);
        }
    }

    /// The selected option's description, and the keys for it.
    fn draw_desc(&self, gfx: &mut Gfx, fonts: &Fonts, rows: &[Row]) {
        let Some(f) = &fonts.vcr else { return };
        let r = rows.get(self.sel_row());
        let (x, y, w, h) = (LIST_X - 12.0, 626.0, LIST_W + 24.0, 84.0);
        gfx.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.6]);
        let desc = r.map_or("", |r| r.desc.as_str());
        let mut lines: Vec<String> = Vec::new();
        for para in desc.split('\n') {
            let mut cur = String::new();
            for word in para.split(' ') {
                let cand = if cur.is_empty() { word.to_owned() } else { format!("{cur} {word}") };
                if !cur.is_empty() && f.width(gfx, &cand, 18.0) > LIST_W {
                    lines.push(std::mem::replace(&mut cur, word.to_owned()));
                } else {
                    cur = cand;
                }
            }
            lines.push(cur);
        }
        for (k, l) in lines.iter().take(3).enumerate() {
            f.draw(gfx, l, LIST_X, y + 8.0 + k as f32 * 21.0, 18.0, WHITE);
        }
        let hint = match r.map(|r| &r.val) {
            _ if self.page == Page::Controls && self.ctl_on_devices => "ENTER: pick",
            Some(RowVal::Check(_)) => "ENTER: switch",
            Some(RowVal::Text(_)) if self.editing => "LEFT / RIGHT: change  -  ENTER: done",
            Some(RowVal::Text(_)) => "ENTER: change",
            Some(RowVal::Keys(_)) => "ENTER: rebind",
            Some(RowVal::Action) => "ENTER: go",
            None => "",
        };
        let back = if self.page == Page::ModPrefs { "ESC: back" } else { "ESC: leave" };
        let hint = if self.editing { hint.to_owned() } else { format!("{hint}  -  LEFT / RIGHT: categories  -  {back}") };
        let hw = f.width(gfx, &hint, 13.0);
        f.draw(gfx, &hint, LIST_X + LIST_W - hw, y + h - 20.0, 13.0, [1.0, 1.0, 1.0, 0.65]);
    }

    /// The preview on the right: the live song with the settings as they are,
    /// or a card for rows with nothing to show.
    #[allow(clippy::too_many_arguments)]
    fn draw_preview(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings, rows: &[Row], debug: &crate::overlay::DebugOverlay) {
        use crate::gfx::Affine;
        let [x, y, w, h] = PREVIEW;
        let row = rows.get(self.sel_row());
        let name = row.map_or("", |r| r.name.as_str());
        if self.page == Page::NoteSkin {
            // NOTE SKIN draws its own preview on the right half of the screen; fit it in.
            let src = Self::SKIN_SRC;
            let big = Self::skin_box();
            let k = big[3] / src[3];
            gfx.rect(big[0] - 8.0, big[1] - 8.0, big[2] + 16.0, big[3] + 16.0, [0.0, 0.0, 0.0, 0.55]);
            gfx.set_transform(Affine::translate(big[0], big[1]).then(&Affine::scale(k, k)).then(&Affine::translate(-src[0], -src[1])));
            self.skin_page.draw_preview(gfx, fonts, settings);
            gfx.set_transform(Affine::IDENTITY);
            return;
        }
        if let Some(f) = &fonts.vcr {
            f.draw(gfx, "PREVIEW", x, y - 26.0, 16.0, [1.0, 1.0, 1.0, 0.8]);
            let t = name.to_uppercase();
            let tw = f.width(gfx, &t, 16.0);
            f.draw(gfx, &t, x + w - tw, y - 26.0, 16.0, [1.0, 0.9, 0.5, 1.0]);
        }
        gfx.rect(x + 8.0, y + 10.0, w, h, [0.0, 0.0, 0.0, 0.5]);
        let note = self.preview.draw(gfx, fonts, skin, settings, [x, y, w, h], debug);
        if self.demo(settings).is_none() {
            gfx.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.62]);
            let bold = &fonts.bold;
            let sc = 0.5f32.min((w - 60.0) / bold.width(name, 1.0).max(1.0));
            bold.draw_centered(gfx, name, x + w / 2.0, y + 60.0, sc, WHITE);
            if let (Some(f), Some(r)) = (&fonts.vcr, row) {
                if let RowVal::Keys(k) = &r.val {
                    // Its two keys, as caps.
                    let ws: Vec<f32> = k.iter().map(|k| (f.width(gfx, k, 30.0) + 44.0).max(84.0)).collect();
                    let mut cx = x + (w - ws[0] - ws[1] - 30.0) / 2.0;
                    let cy = y + h / 2.0 - 16.0;
                    for (k, kw) in k.iter().zip(ws) {
                        gfx.rect(cx, cy + 8.0, kw, 84.0, [0.3, 0.33, 0.4, 1.0]);
                        gfx.rect(cx, cy, kw, 84.0, [0.92, 0.94, 0.97, 1.0]);
                        let tw = f.width(gfx, k, 30.0);
                        f.draw(gfx, k, cx + (kw - tw) / 2.0, cy + 26.0, 30.0, [0.12, 0.14, 0.2, 1.0]);
                        cx += kw + 30.0;
                    }
                } else {
                    let (value, col) = match &r.val {
                        RowVal::Check(true) => ("ON".to_owned(), [0.5, 1.0, 0.5, 1.0]),
                        RowVal::Check(false) => ("OFF".to_owned(), [1.0, 0.45, 0.45, 1.0]),
                        RowVal::Text(v) => (v.clone(), WHITE),
                        _ => (String::new(), WHITE),
                    };
                    let vw = f.width(gfx, &value, 30.0);
                    f.draw(gfx, &value, x + (w - vw) / 2.0, y + h / 2.0 + 10.0, 30.0, col);
                }
            }
        } else if let (Some(f), false) = (&fonts.vcr, note.is_empty()) {
            let nw = f.width(gfx, &note, 16.0);
            gfx.rect(x + (w - nw) / 2.0 - 10.0, y + h + 12.0, nw + 20.0, 26.0, [0.0, 0.0, 0.0, 0.6]);
            f.draw(gfx, &note, x + (w - nw) / 2.0, y + h + 16.0, 16.0, WHITE);
        }
        // The frame.
        for r in [[x - 4.0, y - 4.0, w + 8.0, 4.0], [x - 4.0, y + h, w + 8.0, 4.0], [x - 4.0, y, 4.0, h], [x + w, y, 4.0, h]] {
            gfx.rect(r[0], r[1], r[2], r[3], WHITE);
        }
    }

    /// CONTROLS' prompts over the page: a mod's own, "press a key", or "can't unbind".
    fn draw_controls_overlay(&self, gfx: &mut Gfx, fonts: &Fonts) {
        // A mod's own rebind prompt.
        let mod_prompt = self.mods.as_ref().and_then(|(_, r)| r.borrow().open_prompt()).and_then(|p| p.field("field")).and_then(|f| f.field("text")).map(|t| t.to_string());
        if let Some(text) = mod_prompt {
            gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 128.0 / 255.0]);
            gfx.rect(100.0, 100.0, VIEW_W - 200.0, VIEW_H - 200.0, YELLOW);
            draw_block(gfx, &fonts.bold, &text, 100.0);
            return;
        }
        // `Prompt` is a substate: its 0x80000000 background dims the page.
        if self.rebinding.is_some() || self.popup {
            gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 128.0 / 255.0]);
        }
        // selectDevice rewrites the prompts once a device is picked.
        let (prompt, popup) = match (self.ctl_devices, self.ctl_pad) {
            (false, _) => ("\nPress any key to rebind\n\n\nBackspace to unbind\n    Escape to cancel", "\nYou cannot unbind\nthat key!\n\n\nEscape to exit"),
            (true, false) => ("\nPress any key to rebind\n\n\n\n    Escape to cancel", "\nYou cannot unbind\nthat key!\n\n\nEscape to exit"),
            (true, true) => ("\nPress any button\n   to rebind\n\n\n Back to cancel", "\nYou cannot unbind\nthat button!\n\n\nBack to exit"),
        };
        if self.rebinding.is_some() {
            gfx.rect(100.0, 100.0, VIEW_W - 200.0, VIEW_H - 200.0, YELLOW);
            draw_block(gfx, &fonts.bold, prompt, 100.0);
        } else if self.popup {
            gfx.rect(100.0, 100.0, VIEW_W - 200.0, VIEW_H - 200.0, YELLOW);
            draw_block(gfx, &fonts.bold, popup, 100.0);
        }
    }

    fn draw_offsets(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings) {
        let o = &self.off;
        let lerped = ease_cube_in_out(o.lerped);
        let ol = ease_cube_in_out(o.offset_lerp);
        gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, lerp(0.0, 0.5, lerped)]);
        let y_lerp = lerp(-480.0, 100.0, lerped);
        let x_lerp = lerp(0.0, VIEW_W, ol);
        for (i, name) in OFFSET_ITEMS.iter().enumerate() {
            let y = y_lerp + 120.0 * i as f32 + 30.0;
            let a = if i == o.sel { 1.0 } else { IDLE_ALPHA };
            let iw = fonts.bold.width(name, 1.0);
            let x = if i == 0 {
                let text = settings.global_offset.to_string();
                let tw = fonts.default.width(&text, 1.0);
                let lx = x_lerp + VIEW_W / 2.0 - (tw + iw + 20.0) / 2.0;
                fonts.default.draw(gfx, &text, lx, y, 1.0, WHITE);
                lx + tw + 20.0
            } else {
                x_lerp + VIEW_W / 2.0 - iw / 2.0
            };
            if !self.flickered(i, Page::Offsets) {
                fonts.bold.draw(gfx, name, x, y, 1.0, [1.0, 1.0, 1.0, a]);
            }
        }
        if o.offset_lerp <= 0.0 {
            return;
        }
        let Some(vcr) = &fonts.vcr else { return };
        let (cx, cy) = (VIEW_W / 2.0, VIEW_H / 2.0);
        if o.calibrating {
            if let Some(r) = self.latency_receptor {
                let (w, h) = gfx.texture_size(r);
                let s = ol * o.scale_mod;
                gfx.sprite(r, cx - w * s / 2.0, cy - h * s / 2.0, s, [1.0, 1.0, 1.0, ol]);
            }
            if let Some(a) = self.latency_arrow {
                let (w, h) = gfx.texture_size(a);
                let pos = o.last_local;
                for (beat, alpha) in &o.arrows {
                    let ms = beat * OFFSET_BEAT_MS - o.applied;
                    let y = cy + ((ms - pos) * funkin_core::constants::PIXELS_PER_MS * 2.0) as f32;
                    gfx.sprite(a, cx - w / 2.0, y - h / 2.0, 1.0, [1.0, 1.0, 1.0, *alpha]);
                }
            }
            let cw = vcr.width(gfx, &o.count_text, 32.0);
            draw_outlined_alpha(gfx, vcr, &o.count_text, cx - cw / 2.0, 600.0, 32.0, 4.0, ol);
        } else {
            // The test strumline, centred, with the notes scrolling to it.
            let down = settings.downscroll;
            let strum_cy = if down { VIEW_H - 76.0 } else { 76.0 };
            let x0 = cx - 2.0 * 112.0;
            let lane_cx = |lane: usize| x0 + lane as f32 * 112.0 + 52.0;
            for lane in 0..4 {
                let (state, since) = o.strums[lane];
                skin.draw_receptor(gfx, lane, state, self.time - since, lane_cx(lane), strum_cy, ol);
            }
            let pos = o.last_local;
            let px = funkin_core::constants::PIXELS_PER_MS as f32;
            for n in o.notes.iter().filter(|n| !n.hit) {
                let dy = (n.time - pos) as f32 * px;
                let y = if down { strum_cy - dy } else { strum_cy + dy };
                let missed = pos - n.time > funkin_core::constants::HIT_WINDOW_MS;
                let a = if missed { 0.3 } else { 1.0 };
                if (-200.0..VIEW_H + 200.0).contains(&y) {
                    skin.draw_note(gfx, n.lane, lane_cx(n.lane), y, a * ol);
                }
            }
        }
        let jy = if o.calibrating { 100.0 } else if settings.downscroll { VIEW_H - 425.0 } else { 350.0 };
        for (i, line) in o.jump_text.split('\n').enumerate() {
            let lw = vcr.width(gfx, line, 32.0);
            draw_outlined_alpha(gfx, vcr, line, cx - lw / 2.0, jy + i as f32 * vcr.line_height(32.0), 32.0, 4.0, ol);
        }
    }
}

/// An `AtlasText` block: left-aligned lines, the block centred on screen.
/// A row's value: VCR in capitals with a shadow, centred on `cy`.
fn draw_value(gfx: &mut Gfx, fonts: &Fonts, v: &str, x: f32, cy: f32, alpha: f32) {
    let v = v.to_uppercase();
    match &fonts.vcr {
        Some(f) => {
            let y = cy - f.line_height(VALUE_PX) / 2.0;
            f.draw(gfx, &v, x + 2.0, y + 2.0, VALUE_PX, [0.0, 0.0, 0.0, 0.6 * alpha]);
            f.draw(gfx, &v, x, y, VALUE_PX, [1.0, 1.0, 1.0, alpha]);
        }
        None => {
            fonts.bold.draw(gfx, &v, x, cy - fonts.bold.max_height * 0.2, 0.4, [1.0, 1.0, 1.0, alpha]);
        }
    }
}

fn value_width(gfx: &mut Gfx, fonts: &Fonts, v: &str) -> f32 {
    let v = v.to_uppercase();
    match &fonts.vcr {
        Some(f) => f.width(gfx, &v, VALUE_PX) + 2.0,
        None => fonts.bold.width(&v, 0.4),
    }
}

/// A white arrow head centred on (cx, cy), pointing left (dir -1) or right (1).
fn arrow(gfx: &mut Gfx, cx: f32, cy: f32, dir: f32, size: f32, alpha: f32) {
    let tip = [cx + dir * size * 0.6, cy];
    let back = cx - dir * size * 0.6;
    let col = [1.0, 1.0, 1.0, alpha];
    let tex = gfx.white();
    gfx.quad(tex, [0.0, 0.0, 1.0, 1.0], [[back, cy - size], tip, tip, [back, cy + size]], col);
}

fn draw_block(gfx: &mut Gfx, font: &crate::gfx::text::Font, text: &str, y: f32) {
    let w = font.width(text, 1.0);
    let x = (VIEW_W - w) / 2.0;
    for (i, line) in text.split('\n').enumerate() {
        font.draw(gfx, line, x, y + i as f32 * font.max_height, 1.0, WHITE);
    }
}


/// `FlxTextBorderStyle.OUTLINE` in black.
#[allow(clippy::too_many_arguments)]
pub fn draw_outlined_alpha(gfx: &mut Gfx, font: &TtfFont, text: &str, x: f32, y: f32, size: f32, border: f32, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    // FlxText OUTLINE: `borderSize` rings (1 px apart) of 8 offset copies.
    let rings = if border > 0.0 { (border as i32).max(1) } else { 0 };
    for r in 1..=rings {
        let d = border / rings as f32 * r as f32;
        for (dx, dy) in [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)] {
            font.draw(gfx, text, x + dx * d, y + dy * d, size, [0.0, 0.0, 0.0, alpha]);
        }
    }
    font.draw(gfx, text, x, y, size, [1.0, 1.0, 1.0, alpha]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rebind_rules() {
        let mut c = Controls::default();
        // A clash in the note group swaps keys.
        assert!(rebind(&mut c, Control::NoteLeft, 0, Some(KeyCode::KeyD)));
        assert_eq!(c.keys(Control::NoteLeft)[0], KeyCode::KeyD);
        assert_eq!(c.keys(Control::NoteRight)[0], KeyCode::KeyA);
        // Unbinding shifts the other key left.
        assert!(rebind(&mut c, Control::NoteDown, 0, None));
        assert_eq!(c.keys(Control::NoteDown), &[KeyCode::ArrowDown]);
        // The last UI key can't go.
        assert!(rebind(&mut c, Control::UiUp, 0, None));
        assert!(!rebind(&mut c, Control::UiUp, 0, None));
        // Binding column 1 of an empty row lands in column 0.
        assert!(rebind(&mut c, Control::Reset, 0, None));
        assert!(rebind(&mut c, Control::Reset, 1, Some(KeyCode::KeyT)));
        assert_eq!(c.keys(Control::Reset), &[KeyCode::KeyT]);
    }

}
