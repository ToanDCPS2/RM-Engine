//! Player settings (`Preferences.hx` + `Save.options`) and key bindings
//! (`Controls.hx`), saved as JSON in the data folder.
//!
//! Some settings are new to RM Engine: **Middlescroll** (the player's notes in
//! the middle of the screen), **Hide Opponent Notes**, **Ghost Tapping** (the
//! original only has it on mobile builds), and Psych Engine's **time bar** and
//! **health bar**.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;

/// Options > HUD > Time Bar: what the text over the bar shows.
pub const TIME_BAR_NAMES: [&str; 3] = ["Off", "Time Left", "Song Name"];

/// New: where the strumlines sit, moved from their usual place (px,
/// x right and y down): each strumline as a whole, and each lane on top.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StrumOffsets {
    /// [player, opponent]: the whole strumline.
    pub side: [[f32; 2]; 2],
    /// [player, opponent][lane]: one receptor and its notes.
    pub lanes: [[[f32; 2]; 4]; 2],
}

impl StrumOffsets {
    /// Where lane `lane` of strumline `side` (0 player, 1 opponent) moves to.
    pub fn lane(&self, side: usize, lane: usize) -> [f32; 2] {
        let (s, l) = (self.side[side.min(1)], self.lanes[side.min(1)].get(lane).copied().unwrap_or([0.0; 2]));
        [s[0] + l[0], s[1] + l[1]]
    }
}

/// Psych Engine's default note colours (`ClientPrefs.arrowRGB`): body,
/// highlight and outline for left, down, up and right.
pub const PSYCH_ARROW_RGB: [[u32; 3]; 4] = [
    [0xC24B99, 0xFFFFFF, 0x3C1F56],
    [0x00FFFF, 0xFFFFFF, 0x1542B7],
    [0x12FA05, 0xFFFFFF, 0x0A4447],
    [0xF9393F, 0xFFFFFF, 0x651038],
];

/// New: Options > NOTE SKIN. With `override_on`, every song uses `skin`
/// instead of the note style the song (V-Slice) or its mod picks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteSkinPrefs {
    pub override_on: bool,
    /// A skin id from `note_skins::list` (`psych:Default`, `style:funkin`, ...).
    pub skin: String,
    /// Colours for RGB skins (Psych's `arrowRGB`), as 0xRRGGBB.
    pub colors: [[u32; 3]; 4],
    /// Pixel songs (Week 6) use the chosen skin too, instead of their pixel notes.
    pub pixel_songs: bool,
}

impl Default for NoteSkinPrefs {
    fn default() -> Self {
        Self { override_on: false, skin: "psych:Default".into(), colors: PSYCH_ARROW_RGB, pixel_songs: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebugDisplay {
    Off,
    Simple,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VSync {
    Off,
    On,
    Adaptive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub naughtyness: bool,
    pub downscroll: bool,
    /// New: the player strumline sits in the middle of the screen.
    pub middlescroll: bool,
    /// New: the opponent's strumline and notes are not drawn.
    pub hide_opponent_notes: bool,
    /// New on desktop: pressing a key with no note to hit isn't penalized.
    pub ghost_tapping: bool,
    /// New: the reset key doesn't end the song.
    pub no_reset: bool,
    /// New (Options > HUD): the time bar, 0 off, 1 with the time left, 2
    /// with the song name ([`TIME_BAR_NAMES`]).
    pub time_bar: u8,
    /// New: the time bar's width, percent of the screen (20..=100).
    pub time_bar_length: i32,
    /// New: the health bar in the characters' colours (their files'
    /// `icon.color`, else the icon's main colour).
    pub colored_health_bar: bool,
    /// New: what the stats line under the health bar shows.
    pub hud_score: bool,
    pub hud_misses: bool,
    pub hud_accuracy: bool,
    /// The rating word (Sick!, Great, ...).
    pub hud_rating: bool,
    /// The full combo mark (SFC, GFC, FC, SDCB, Clear).
    pub hud_fc: bool,
    pub hud_combo: bool,
    /// Notes per second.
    pub hud_nps: bool,
    /// Sick / Good / Bad / Shit / Miss counts down the left side.
    pub judgement_counter: bool,
    /// New: the strumline offsets (Options > Strumline Position).
    pub strum_offset: StrumOffsets,
    /// Before 0.6.1: one HUD style of four and a set of offsets each (read,
    /// turned into the HUD options above, then dropped).
    #[serde(skip_serializing)]
    psych_hud: bool,
    #[serde(skip_serializing)]
    leather_hud: bool,
    #[serde(skip_serializing)]
    forever_hud: bool,
    #[serde(skip_serializing)]
    strum_offsets: Option<Vec<StrumOffsets>>,
    /// New: notes come toward you down tilted 3D highways, one per strumline
    /// (only the player's, centred, with middlescroll). Forces downscroll.
    pub note_highway: bool,
    /// New: with the note highway, receptors and notes lie flat on it
    /// (tilted with the board) instead of facing the camera.
    pub highway_angled_notes: bool,
    /// New: Drum Mode. Notes scroll sideways to one drum: Down / Up hit the
    /// centre (red) notes, Left / Right the rim (blue) ones.
    pub drum_mode: bool,
    /// Before 0.3.2: the two halves of the Psych Engine HUD (read, then dropped).
    #[serde(skip_serializing)]
    psych_time_bar: bool,
    #[serde(skip_serializing)]
    psych_health_bar: bool,
    /// Percent (0..=100).
    pub strumline_background: i32,
    /// New: splashes on sick hits (V-Slice's `Strumline.showNotesplash`).
    pub note_splashes: bool,
    /// New: Quant Notes. Notes are coloured by where they fall in the beat
    /// (4ths, 8ths, 12ths, ...), drawn from Psych's RGB note sheet.
    pub quant_notes: bool,
    /// New: how opaque note splashes and hold covers are, percent (0..=100).
    pub note_splash_opacity: i32,
    /// New: the player's own note skin and colours (Options > NOTE SKIN),
    /// used instead of the song's when `override_on`.
    pub note_skin: NoteSkinPrefs,
    /// New: songs play their video cutscenes (off skips them).
    pub video_cutscenes: bool,
    /// New: Performance Mode. Stage, script and camera shaders are skipped,
    /// and scripts are told to use their low-quality path (Psych's
    /// `lowQuality`, Codename's `lowMemoryMode`).
    pub performance_mode: bool,
    /// New: smooth texture filtering; off draws everything nearest-neighbour.
    pub antialiasing: bool,
    /// New: trilinear mipmaps for smooth art, so it doesn't shimmer when drawn
    /// smaller than it was made (pixel art is never mipmapped).
    pub mipmaps: bool,
    /// New: multisample anti-aliasing for sprite and shape edges: 0 (off), 2, 4 or 8.
    pub msaa: u32,
    /// New: draw at twice the window's resolution and shrink it (supersampling).
    pub supersampling: bool,
    /// New: FXAA, a smoothing filter over the finished picture.
    pub fxaa: bool,
    /// New: 3D stages are smoothed the way everything else is.
    pub aa3d_match: bool,
    /// New: the same three for 3D stages alone.
    pub msaa_3d: u32,
    pub supersampling_3d: bool,
    pub fxaa_3d: bool,
    /// New: how light in 3D stages is worked out.
    pub lighting_3d: Lighting3d,
    /// New: how finely it's traced: 0 low, 1 medium, 2 high.
    pub rays_3d: u32,
    pub flashing_lights: bool,
    pub zoom_camera: bool,
    pub subtitles: bool,
    pub debug_display: DebugDisplay,
    /// Percent (0..=100).
    pub debug_display_bg: i32,
    pub auto_pause: bool,
    pub auto_fullscreen: bool,
    pub vsync: VSync,
    pub unlocked_framerate: bool,
    pub framerate: i32,
    pub screenshot_hide_mouse: bool,
    pub screenshot_fancy_preview: bool,
    pub screenshot_preview_on_save: bool,
    /// Global input/audio offset in ms (`Preferences.globalOffset`).
    pub global_offset: i32,
    /// Master volume, 0..=10 steps of 10% (`FlxG.sound.volume`).
    pub volume: i32,
    pub muted: bool,
    pub controls: Controls,
    /// Gamepad bindings by save id (`Controls` holds them while running).
    #[serde(rename = "gamepadControls")]
    pub gamepad_controls: Option<BTreeMap<String, Vec<String>>>,
    /// New: open the launcher (mods and settings) before the game.
    pub show_launcher: bool,
    /// New: the first-boot offset calibration is done. A brand-new player
    /// (no settings file) starts without it; saves from before it count as done.
    #[serde(default = "yes")]
    pub offset_calibrated: bool,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            naughtyness: true,
            downscroll: false,
            middlescroll: false,
            hide_opponent_notes: false,
            ghost_tapping: false,
            no_reset: false,
            time_bar: 0,
            time_bar_length: 35,
            colored_health_bar: false,
            hud_score: true,
            hud_misses: false,
            hud_accuracy: false,
            hud_rating: false,
            hud_fc: false,
            hud_combo: false,
            hud_nps: false,
            judgement_counter: false,
            strum_offset: StrumOffsets::default(),
            psych_hud: false,
            leather_hud: false,
            forever_hud: false,
            strum_offsets: None,
            note_highway: false,
            highway_angled_notes: false,
            drum_mode: false,
            psych_time_bar: false,
            psych_health_bar: false,
            strumline_background: 0,
            note_splashes: true,
            quant_notes: false,
            note_splash_opacity: 100,
            note_skin: NoteSkinPrefs::default(),
            video_cutscenes: true,
            performance_mode: false,
            antialiasing: true,
            mipmaps: false,
            msaa: 0,
            supersampling: false,
            fxaa: false,
            aa3d_match: false,
            msaa_3d: 4,
            supersampling_3d: false,
            fxaa_3d: false,
            lighting_3d: Lighting3d::Screen,
            rays_3d: 1,
            flashing_lights: true,
            zoom_camera: true,
            subtitles: true,
            debug_display: DebugDisplay::Off,
            debug_display_bg: 50,
            auto_pause: true,
            auto_fullscreen: false,
            vsync: VSync::Off,
            unlocked_framerate: false,
            framerate: 60,
            screenshot_hide_mouse: true,
            screenshot_fancy_preview: true,
            screenshot_preview_on_save: true,
            global_offset: 0,
            volume: 10,
            muted: false,
            controls: Controls::default(),
            gamepad_controls: None,
            show_launcher: true,
            offset_calibrated: false,
        }
    }
}

/// `%LOCALAPPDATA%\RM Engine` on Windows, `~/.local/share/RM Engine` on
/// Linux (or `RUSTED_MIC_DATA_DIR`).
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("RUSTED_MIC_DATA_DIR") {
        return PathBuf::from(d);
    }
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        // Before the rename the folder was "Rusted Mic": move it over once.
        let base = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
        let (old, new) = (base.join("Rusted Mic"), base.join("RM Engine"));
        if new.exists() || !old.is_dir() || std::fs::rename(&old, &new).is_ok() {
            new
        } else {
            old
        }
    })
    .clone()
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Self {
        let p = settings_path();
        match std::fs::read_to_string(&p) {
            Ok(s) => serde_json::from_str::<Settings>(s.trim_start_matches('\u{feff}'))
                .map(|mut s| {
                    if let Some(m) = s.gamepad_controls.take() {
                        s.controls.set_pad_ids(&m);
                    }
                    s.controls.fill_missing();
                    s.clamp();
                    s
                })
                .unwrap_or_else(|e| {
                    log::warn!("{}: {e}; using defaults", p.display());
                    Self::default()
                }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let p = settings_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let mut out = self.clone();
        out.gamepad_controls = Some(self.controls.pad_ids());
        match serde_json::to_string_pretty(&out) {
            Ok(s) => {
                // Write then rename, so a crash never leaves half a file.
                let tmp = p.with_extension("json.tmp");
                if let Err(e) = std::fs::write(&tmp, s).and_then(|_| std::fs::rename(&tmp, &p)) {
                    log::warn!("could not save {}: {e}", p.display());
                }
            }
            Err(e) => log::warn!("settings: {e}"),
        }
    }

    pub(crate) fn clamp(&mut self) {
        // The old HUD styles become the HUD options that look most like them.
        let psych = std::mem::take(&mut self.psych_time_bar) | std::mem::take(&mut self.psych_health_bar) | std::mem::take(&mut self.psych_hud);
        let leather = std::mem::take(&mut self.leather_hud) && !psych;
        let forever = std::mem::take(&mut self.forever_hud) && !psych && !leather;
        let old = [psych, leather, forever];
        if let Some(i) = old.iter().position(|&o| o) {
            self.time_bar = [1, 2, 0][i];
            self.colored_health_bar = i < 2;
            self.hud_misses = true;
            self.hud_accuracy = true;
            self.hud_rating = true;
            self.hud_fc = true;
            self.judgement_counter = i == 1;
        }
        // Keep the offsets of the HUD that was in use.
        if let Some(v) = self.strum_offsets.take() {
            let i = old.iter().position(|&o| o).map_or(0, |i| i + 1);
            if let Some(o) = v.get(i).or(v.first()) {
                self.strum_offset = *o;
            }
        }
        self.time_bar = self.time_bar.min(2);
        self.time_bar_length = self.time_bar_length.clamp(20, 100);
        self.strumline_background = self.strumline_background.clamp(0, 100);
        self.note_splash_opacity = self.note_splash_opacity.clamp(0, 100);
        self.debug_display_bg = self.debug_display_bg.clamp(0, 100);
        self.framerate = self.framerate.clamp(30, 500);
        self.global_offset = self.global_offset.clamp(-1500, 1500);
        self.volume = self.volume.clamp(0, 10);
    }

    /// The gain applied to all sound (`FlxG.sound.volume`, with Flixel's sound curve).
    pub fn master_gain(&self) -> f32 {
        if self.muted {
            0.0
        } else {
            let v = self.volume as f32 / 10.0;
            v * v
        }
    }
}

/// Every bindable action (`Control.hx`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Control {
    NoteLeft,
    NoteDown,
    NoteUp,
    NoteRight,
    UiUp,
    UiDown,
    UiLeft,
    UiRight,
    Accept,
    Back,
    Pause,
    Reset,
    CutsceneAdvance,
    FreeplayFavorite,
    FreeplayLeft,
    FreeplayRight,
    FreeplayCharSelect,
    FreeplayJumpToTop,
    FreeplayJumpToBottom,
    WindowFullscreen,
    WindowScreenshot,
    VolumeUp,
    VolumeDown,
    VolumeMute,
    /// Debug menu / chart editor / stage editor, as in the original. The
    /// debug menu opens the chart editor; there is no stage editor.
    DebugMenu,
    DebugChart,
    DebugStage,
    DebugDisplay,
}

impl Control {
    pub const ALL: [Control; 28] = [
        Control::NoteLeft,
        Control::NoteDown,
        Control::NoteUp,
        Control::NoteRight,
        Control::UiUp,
        Control::UiDown,
        Control::UiLeft,
        Control::UiRight,
        Control::Accept,
        Control::Back,
        Control::Pause,
        Control::Reset,
        Control::CutsceneAdvance,
        Control::FreeplayFavorite,
        Control::FreeplayLeft,
        Control::FreeplayRight,
        Control::FreeplayCharSelect,
        Control::FreeplayJumpToTop,
        Control::FreeplayJumpToBottom,
        Control::WindowFullscreen,
        Control::WindowScreenshot,
        Control::VolumeUp,
        Control::VolumeDown,
        Control::VolumeMute,
        Control::DebugMenu,
        Control::DebugChart,
        Control::DebugStage,
        Control::DebugDisplay,
    ];

    /// `Controls.getDefaultKeybinds(Solo, control)`.
    pub fn defaults(self) -> Vec<KeyCode> {
        use KeyCode as K;
        match self {
            Control::UiUp | Control::NoteUp => vec![K::KeyW, K::ArrowUp],
            Control::UiDown | Control::NoteDown => vec![K::KeyS, K::ArrowDown],
            Control::UiLeft | Control::NoteLeft => vec![K::KeyA, K::ArrowLeft],
            Control::UiRight | Control::NoteRight => vec![K::KeyD, K::ArrowRight],
            Control::Accept => vec![K::KeyZ, K::Space, K::Enter],
            Control::Back => vec![K::KeyX, K::Backspace, K::Escape],
            Control::Pause => vec![K::KeyP, K::Enter, K::Escape],
            Control::Reset => vec![K::KeyR],
            Control::CutsceneAdvance => vec![K::KeyZ, K::Enter],
            Control::FreeplayFavorite => vec![K::KeyF],
            Control::FreeplayLeft => vec![K::KeyQ],
            Control::FreeplayRight => vec![K::KeyE],
            Control::FreeplayCharSelect => vec![K::Tab],
            Control::FreeplayJumpToTop => vec![K::Home],
            Control::FreeplayJumpToBottom => vec![K::End],
            Control::WindowFullscreen => vec![K::F11],
            Control::WindowScreenshot => vec![K::F3],
            Control::VolumeUp => vec![K::Equal, K::NumpadAdd],
            Control::VolumeDown => vec![K::Minus, K::NumpadSubtract],
            Control::VolumeMute => vec![K::Digit0, K::Numpad0],
            Control::DebugMenu => vec![K::Backquote],
            Control::DebugChart | Control::DebugStage => vec![],
            Control::DebugDisplay => vec![K::F6],
        }
    }

    /// The label in the controls menu (`InputItem`).
    pub fn label(self) -> &'static str {
        match self {
            Control::NoteLeft => "LEFT",
            Control::NoteDown => "DOWN",
            Control::NoteUp => "UP",
            Control::NoteRight => "RIGHT",
            Control::UiUp => "UP",
            Control::UiDown => "DOWN",
            Control::UiLeft => "LEFT",
            Control::UiRight => "RIGHT",
            Control::Accept => "ACCEPT",
            Control::Back => "BACK",
            Control::Pause => "PAUSE",
            Control::Reset => "RESET",
            Control::CutsceneAdvance => "ADVANCE",
            Control::FreeplayFavorite => "FAVORITE",
            Control::FreeplayLeft => "LEFT",
            Control::FreeplayRight => "RIGHT",
            Control::FreeplayCharSelect => "CHAR SELECT",
            Control::FreeplayJumpToTop => "JUMP TO TOP",
            Control::FreeplayJumpToBottom => "JUMP TO BOTTOM",
            Control::WindowFullscreen => "FULLSCREEN",
            Control::WindowScreenshot => "SCREENSHOT",
            Control::VolumeUp => "UP",
            Control::VolumeDown => "DOWN",
            Control::VolumeMute => "MUTE",
            Control::DebugMenu => "MENU",
            Control::DebugChart => "CHART",
            Control::DebugStage => "STAGE",
            Control::DebugDisplay => "DISPLAY",
        }
    }
}

/// Key bindings: each control's keys in order (the menu edits the first two).
#[derive(Debug, Clone, PartialEq)]
pub struct Controls {
    pub binds: BTreeMap<Control, Vec<KeyCode>>,
    /// Gamepad bindings, as the key codes `pad.rs` gives each input.
    pub pad: BTreeMap<Control, Vec<KeyCode>>,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            binds: Control::ALL.iter().map(|&c| (c, c.defaults())).collect(),
            pad: Control::ALL.iter().map(|&c| (c, crate::pad::defaults(c))).collect(),
        }
    }
}

impl Serialize for Controls {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let m: BTreeMap<Control, Vec<&str>> =
            self.binds.iter().map(|(c, keys)| (*c, keys.iter().filter_map(|&k| key_id(k)).collect())).collect();
        m.serialize(s)
    }
}

impl<'de> Deserialize<'de> for Controls {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // Unknown controls (from newer versions) are ignored rather than failing.
        let m: BTreeMap<String, Vec<String>> = BTreeMap::deserialize(d)?;
        let mut binds = BTreeMap::new();
        for (name, keys) in m {
            let Ok(c) = serde_json::from_value::<Control>(serde_json::Value::String(name)) else { continue };
            binds.insert(c, keys.iter().filter_map(|k| key_from_id(k)).collect());
        }
        let mut c = Controls { binds, pad: BTreeMap::new() };
        c.fill_missing();
        Ok(c)
    }
}

impl Controls {
    fn fill_missing(&mut self) {
        for c in Control::ALL {
            self.binds.entry(c).or_insert_with(|| c.defaults());
            self.pad.entry(c).or_insert_with(|| crate::pad::defaults(c));
        }
    }

    pub fn keys(&self, c: Control) -> &[KeyCode] {
        self.binds.get(&c).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn pad_keys(&self, c: Control) -> &[KeyCode] {
        self.pad.get(&c).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Keyboard (`gamepad` false) or gamepad bindings.
    pub fn device(&mut self, gamepad: bool) -> &mut BTreeMap<Control, Vec<KeyCode>> {
        if gamepad { &mut self.pad } else { &mut self.binds }
    }

    pub fn is(&self, c: Control, code: KeyCode) -> bool {
        if crate::pad::is_pad(code) {
            self.pad_keys(c).contains(&code)
        } else {
            self.keys(c).contains(&code)
        }
    }

    /// Gamepad bindings by save id, for the settings file.
    pub fn pad_ids(&self) -> BTreeMap<String, Vec<String>> {
        self.pad
            .iter()
            .filter_map(|(c, keys)| {
                let name = serde_json::to_value(c).ok()?.as_str()?.to_owned();
                Some((name, keys.iter().filter_map(|&k| crate::pad::pad_id(k)).map(str::to_owned).collect()))
            })
            .collect()
    }

    pub fn set_pad_ids(&mut self, m: &BTreeMap<String, Vec<String>>) {
        for (name, ids) in m {
            let Ok(c) = serde_json::from_value::<Control>(serde_json::Value::String(name.clone())) else { continue };
            self.pad.insert(c, ids.iter().filter_map(|i| crate::pad::pad_from_id(i)).collect());
        }
    }

    /// The note lane a key plays, if any.
    pub fn note_lane(&self, code: KeyCode) -> Option<usize> {
        [Control::NoteLeft, Control::NoteDown, Control::NoteUp, Control::NoteRight]
            .iter()
            .position(|&c| self.is(c, code))
    }

    /// Menus are written against fixed keys; turn a pressed key into the key
    /// a menu expects for the control it's bound to: arrows, Enter (accept),
    /// Escape (back), and F13..F18 for the freeplay controls. Keys bound to
    /// none of these return `None`, so unbinding a key really disables it.
    pub fn menu_key(&self, code: KeyCode) -> Option<KeyCode> {
        use KeyCode as K;
        const MAP: [(Control, KeyCode); 12] = [
            (Control::UiUp, K::ArrowUp),
            (Control::UiDown, K::ArrowDown),
            (Control::UiLeft, K::ArrowLeft),
            (Control::UiRight, K::ArrowRight),
            (Control::Accept, K::Enter),
            (Control::Back, K::Escape),
            (Control::FreeplayFavorite, K::F13),
            (Control::FreeplayLeft, K::F14),
            (Control::FreeplayRight, K::F15),
            (Control::FreeplayCharSelect, K::F16),
            (Control::FreeplayJumpToTop, K::F17),
            (Control::FreeplayJumpToBottom, K::F18),
        ];
        MAP.iter().find(|(c, _)| self.is(*c, code)).map(|&(_, k)| k)
    }
}

macro_rules! keys {
    ($($code:ident => $id:literal, $label:literal;)*) => {
        const KEYS: &[(KeyCode, &str, &str)] = &[$((KeyCode::$code, $id, $label)),*];
    };
}

keys! {
    KeyA => "A", "A"; KeyB => "B", "B"; KeyC => "C", "C"; KeyD => "D", "D"; KeyE => "E", "E";
    KeyF => "F", "F"; KeyG => "G", "G"; KeyH => "H", "H"; KeyI => "I", "I"; KeyJ => "J", "J";
    KeyK => "K", "K"; KeyL => "L", "L"; KeyM => "M", "M"; KeyN => "N", "N"; KeyO => "O", "O";
    KeyP => "P", "P"; KeyQ => "Q", "Q"; KeyR => "R", "R"; KeyS => "S", "S"; KeyT => "T", "T";
    KeyU => "U", "U"; KeyV => "V", "V"; KeyW => "W", "W"; KeyX => "X", "X"; KeyY => "Y", "Y";
    KeyZ => "Z", "Z";
    Digit0 => "ZERO", "0"; Digit1 => "ONE", "1"; Digit2 => "TWO", "2"; Digit3 => "THREE", "3";
    Digit4 => "FOUR", "4"; Digit5 => "FIVE", "5"; Digit6 => "SIX", "6"; Digit7 => "SEVEN", "7";
    Digit8 => "EIGHT", "8"; Digit9 => "NINE", "9";
    Numpad0 => "NUMPADZERO", "#0"; Numpad1 => "NUMPADONE", "#1"; Numpad2 => "NUMPADTWO", "#2";
    Numpad3 => "NUMPADTHREE", "#3"; Numpad4 => "NUMPADFOUR", "#4"; Numpad5 => "NUMPADFIVE", "#5";
    Numpad6 => "NUMPADSIX", "#6"; Numpad7 => "NUMPADSEVEN", "#7"; Numpad8 => "NUMPADEIGHT", "#8";
    Numpad9 => "NUMPADNINE", "#9"; NumpadAdd => "NUMPADPLUS", "#+"; NumpadSubtract => "NUMPADMINUS", "#-";
    NumpadMultiply => "NUMPADMULTIPLY", "#*"; NumpadDivide => "NUMPADSLASH", "Numpadslash";
    NumpadDecimal => "NUMPADPERIOD", "#."; NumpadEnter => "NUMPADENTER", "Enter";
    ArrowLeft => "LEFT", "Left"; ArrowDown => "DOWN", "Down"; ArrowUp => "UP", "Up"; ArrowRight => "RIGHT", "Right";
    Space => "SPACE", "Space"; Enter => "ENTER", "Enter"; Escape => "ESCAPE", "Escape"; Backspace => "BACKSPACE", "BckSpc";
    Tab => "TAB", "Tab"; CapsLock => "CAPSLOCK", "Caps";
    ShiftLeft => "SHIFT", "Shift"; ShiftRight => "RSHIFT", "Shift";
    ControlLeft => "CONTROL", "Ctrl"; ControlRight => "RCONTROL", "Ctrl";
    AltLeft => "ALT", "Alt"; AltRight => "RALT", "Alt";
    Minus => "MINUS", "Minus"; Equal => "PLUS", "Plus"; BracketLeft => "LBRACKET", "["; BracketRight => "RBRACKET", "]";
    Backslash => "BACKSLASH", "\\"; Semicolon => "SEMICOLON", ";"; Quote => "QUOTE", "'";
    Comma => "COMMA", ","; Period => "PERIOD", "."; Slash => "SLASH", "/"; Backquote => "GRAVEACCENT", "`";
    Home => "HOME", "Home"; End => "END", "End"; PageUp => "PAGEUP", "PgUp"; PageDown => "PAGEDOWN", "PgDown";
    Insert => "INSERT", "Insert"; Delete => "DELETE", "Delete";
    F1 => "F1", "F1"; F2 => "F2", "F2"; F3 => "F3", "F3"; F4 => "F4", "F4"; F5 => "F5", "F5"; F6 => "F6", "F6";
    F7 => "F7", "F7"; F8 => "F8", "F8"; F9 => "F9", "F9"; F10 => "F10", "F10"; F11 => "F11", "F11"; F12 => "F12", "F12";
}

/// Save-file name of a key (Flixel `FlxKey` names), if it can be bound.
pub fn key_id(code: KeyCode) -> Option<&'static str> {
    KEYS.iter().find(|(k, _, _)| *k == code).map(|(_, id, _)| *id)
}

pub fn key_from_id(id: &str) -> Option<KeyCode> {
    KEYS.iter().find(|(_, i, _)| i.eq_ignore_ascii_case(id)).map(|(k, _, _)| *k)
}

/// How a key (or gamepad input) is shown in the controls menu (`InputFormatter`).
pub fn key_label(code: KeyCode) -> &'static str {
    if let Some(l) = crate::pad::pad_label(code) {
        return l;
    }
    KEYS.iter().find(|(k, _, _)| *k == code).map(|(_, _, l)| *l).unwrap_or("?")
}

/// How a 3D stage's light is worked out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lighting3d {
    /// A shadow map for the sun; lamps shine through things.
    Maps,
    /// Worked out from what's on screen.
    #[default]
    Screen,
    /// Rays through the whole scene.
    Rays,
}

impl Settings {
    /// Options > 3D Graphics, as the 3D side takes it.
    pub fn three(&self) -> crate::gfx::rays::Opts {
        let (msaa, supersample, fxaa) = if self.aa3d_match { (self.msaa, self.supersampling, self.fxaa) } else { (self.msaa_3d, self.supersampling_3d, self.fxaa_3d) };
        crate::gfx::rays::Opts { msaa, supersample, fxaa, lighting: self.lighting_3d, rays: if self.rays_3d == 0 { 1 } else { 2 }, half: self.rays_3d < 2 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut s = Settings::default();
        s.controls.binds.insert(Control::NoteLeft, vec![KeyCode::KeyJ]);
        s.middlescroll = true;
        let j = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&j).unwrap();
        assert_eq!(back.controls.binds, s.controls.binds);
        assert!(back.middlescroll);
    }

    #[test]
    fn gamepad_binds_round_trip() {
        let mut c = Controls::default();
        let a = crate::pad::pad_from_id("A").unwrap();
        assert!(c.is(Control::Accept, a) && c.is(Control::NoteDown, a));
        assert_eq!(c.menu_key(a), Some(KeyCode::Enter));
        assert_eq!(c.note_lane(a), Some(1));
        c.pad.insert(Control::Pause, vec![a]);
        let ids = c.pad_ids();
        let mut back = Controls::default();
        back.set_pad_ids(&ids);
        assert_eq!(back.pad, c.pad);
        // A pad code never matches a keyboard binding, and the other way round.
        c.binds.insert(Control::Reset, vec![a]);
        c.pad.insert(Control::Reset, vec![]);
        assert!(!c.is(Control::Reset, a));
    }

    #[test]
    fn old_hud_styles_become_hud_options() {
        let mut s: Settings = serde_json::from_str(r#"{"psych_health_bar": true, "leather_hud": true}"#).unwrap();
        s.clamp();
        assert_eq!(s.time_bar, 1);
        assert!(s.colored_health_bar && s.hud_accuracy && !s.judgement_counter);
        let off = r#"{"side": [[0.0, 0.0], [0.0, 0.0]], "lanes": [[[0.0, 0.0], [0.0, 0.0], [0.0, 0.0], [0.0, 0.0]], [[0.0, 0.0], [0.0, 0.0], [0.0, 0.0], [0.0, 0.0]]]}"#;
        let moved = off.replacen("[[0.0, 0.0], [0.0, 0.0]]", "[[5.0, 6.0], [0.0, 0.0]]", 1);
        let mut s: Settings = serde_json::from_str(&format!(r#"{{"leather_hud": true, "forever_hud": true, "strum_offsets": [{off}, {off}, {moved}, {off}]}}"#)).unwrap();
        s.clamp();
        assert_eq!(s.time_bar, 2);
        assert!(s.judgement_counter);
        assert_eq!(s.strum_offset.side[0], [5.0, 6.0]);
        let out = serde_json::to_string(&s).unwrap();
        for old in ["psych_health_bar", "psych_time_bar", "psych_hud", "leather_hud", "forever_hud", "strum_offsets"] {
            assert!(!out.contains(&format!("\"{old}\"")), "{old}");
        }
    }

    #[test]
    fn partial_file_uses_defaults() {
        let s: Settings = serde_json::from_str(r#"{"downscroll": true, "controls": {"Accept": ["Q"]}}"#).unwrap();
        assert!(s.downscroll);
        assert_eq!(s.controls.keys(Control::Accept), &[KeyCode::KeyQ]);
        assert_eq!(s.controls.keys(Control::Back), Control::Back.defaults().as_slice());
        assert_eq!(s.framerate, 60);
    }

    #[test]
    fn menu_keys_follow_bindings() {
        let mut c = Controls::default();
        assert_eq!(c.menu_key(KeyCode::KeyW), Some(KeyCode::ArrowUp));
        c.binds.insert(Control::UiUp, vec![KeyCode::ArrowUp]);
        assert_eq!(c.menu_key(KeyCode::KeyW), None);
        assert_eq!(c.note_lane(KeyCode::KeyD), Some(3));
    }
}
