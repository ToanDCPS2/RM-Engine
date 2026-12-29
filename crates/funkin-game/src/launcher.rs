//! The launcher: shown before the game (after first-run setup, and on every
//! start until it's skipped). Switch mods on or off and reorder them, convert
//! V-Slice and Psych Engine mods into RM Engine mods, change settings, open
//! the mods and data folders, erase saved data, then play. The "Mod browser"
//! tab finds mods on GameBanana and installs them.
//! "Skip the launcher" turns it off; the in-game Mods menu turns it back on.

use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::gfx::atlas::{Anim, Atlas};
use crate::gfx::text::Font as AtlasFont;
use crate::gfx::ttf::TtfFont;
use crate::gfx::{Color, Gfx, MaskOp, TexId, VIEW_H, VIEW_W};
use crate::logo;
use crate::menus::mods::{self, ModInfo, ModKind};
use crate::menus::options::{pref_blocked, prefs, Pref, PrefKind};
use crate::psych::{Outcome, Progress};
use crate::settings::Settings;

/// The "Mod browser" tab (GameBanana).
#[cfg(feature = "importer")]
#[path = "launcher_browser.rs"]
mod browser;

// The game's menu colours: the note arrows' purple, blue, green and red.
const RUST: Color = [0.76, 0.29, 0.60, 1.0];
const RUST_HI: Color = [0.90, 0.40, 0.74, 1.0];
const PLAY: Color = [0.07, 0.72, 0.18, 1.0];
const PLAY_HI: Color = [0.16, 0.86, 0.28, 1.0];
const STEEL: Color = [0.86, 0.86, 0.89, 1.0];
const DIM: Color = [0.62, 0.58, 0.55, 1.0];
const FAINT: Color = [0.45, 0.42, 0.40, 1.0];
const PANEL: Color = [0.0, 0.0, 0.0, 0.72];
const ROW_HOT: Color = [1.0, 1.0, 1.0, 0.06];
const BUTTON: Color = [0.16, 0.13, 0.22, 1.0];
const BUTTON_HOT: Color = [0.0, 0.62, 0.72, 1.0];
const ON: Color = [0.07, 0.72, 0.18, 1.0];
const OFF: Color = [0.30, 0.28, 0.27, 1.0];
const DANGER: Color = [0.80, 0.16, 0.19, 1.0];
const DANGER_HI: Color = [0.98, 0.22, 0.25, 1.0];

/// What "Erase saved data" removes from the data folder: scores, unlocks and
/// favourites, settings and controls, the mod list and mod options, and the
/// chart editor's preferences and backups. The game files (`install.json`,
/// the packed and extracted assets, fonts) are kept, so setup isn't redone.
const SAVED_DATA: [&str; 11] = ["save.json", "settings.json", "mods.json", "mods.json.bak", "mod_options.json", "mod-saves", "chart_editor.json", "character_editor.json", "backups", browser::FAV_FILE, browser::PREFS_FILE];

/// Erase [`SAVED_DATA`]; the names that couldn't be removed.
fn erase_saved_data() -> Vec<String> {
    let dir = crate::settings::data_dir();
    let mut failed = vec![];
    for name in SAVED_DATA {
        let p = dir.join(name);
        let r = if p.is_dir() {
            std::fs::remove_dir_all(&p)
        } else if p.exists() {
            std::fs::remove_file(&p)
        } else {
            Ok(())
        };
        if let Err(e) = r {
            log::warn!("erase {}: {e}", p.display());
            failed.push(name.to_owned());
        }
    }
    log::info!("launcher: saved data erased from {}", dir.display());
    failed
}

const TOP: f32 = 128.0;
const PANEL_H: f32 = 492.0;
const HEAD: f32 = 52.0;
const MODS_X: f32 = 32.0;
const MODS_W: f32 = 588.0;
const SET_X: f32 = 652.0;
const SET_W: f32 = 596.0;
const MOD_ROW: f32 = 58.0;
const SET_ROW: f32 = 40.0;
/// Room under the settings list for the hovered setting's description.
const DESC_H: f32 = 64.0;
/// Room under the mod list for a note.
const NOTE_H: f32 = 54.0;

/// What the app should do after an event.
pub enum LauncherAction {
    None,
    Play,
    Quit,
    /// Saved data was erased: drop what was loaded from it.
    Erased,
}

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    /// The tabs at the top: 0 = mods and settings, 1 = mod browser.
    View(usize),
    #[cfg(feature = "importer")]
    Browser(browser::BHit),
    ModToggle(usize),
    ModUp(usize),
    ModDown(usize),
    ModRow(usize),
    ModConvert(usize),
    /// A mod's "Uninstall" button, and its dialog's answers.
    ModDelete(usize),
    DeleteYes,
    DeleteNo,
    ConvertAll,
    PrefRow(usize),
    PrefLess(usize),
    PrefMore(usize),
    AllOn,
    AllOff,
    Refresh,
    OpenMods,
    OpenData,
    Skip,
    Play,
    Quit,
    Erase,
    EraseYes,
    EraseNo,
    /// The new-release line: install it, read its notes, restart into it.
    Update,
    ReleaseNotes,
    Restart,
}

/// New: whether a newer RM Engine release is out, and updating to it.
#[cfg(feature = "importer")]
enum Update {
    Checking(std::sync::mpsc::Receiver<Option<funkin_assets::update::Release>>),
    None,
    Available(funkin_assets::update::Release),
    /// Bytes done and total, and the thread.
    Installing(funkin_assets::update::Release, Arc<(std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64)>, Option<JoinHandle<Result<(), String>>>),
    Installed(String),
    Failed(funkin_assets::update::Release, String),
}

#[cfg(feature = "importer")]
impl Update {
    /// Ask GitHub on a thread (no answer, no line).
    fn check() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new().name("update-check".into()).spawn(move || {
            let r = funkin_assets::update::check().map_err(|e| log::info!("update check: {e}")).ok().flatten();
            let _ = tx.send(r);
        });
        if spawned.is_ok() {
            Update::Checking(rx)
        } else {
            Update::None
        }
    }
}

/// A UI font: the system's, else the game's VCR.
/// The game's own UI font, as in its menus (from the game files).
fn vcr_font(assets: &Assets) -> Option<TtfFont> {
    assets.ttf_path("vcr.ttf").or_else(|| assets.ttf_path("VCR_OSD_Mono.ttf")).and_then(|p| TtfFont::load(&p).ok())
}

/// VCR has no middle dot: a separator it can draw.
fn vcr_safe(s: &str) -> std::borrow::Cow<'_, str> {
    if s.contains('·') {
        s.replace('·', "|").into()
    } else {
        s.into()
    }
}

fn system_font(assets: &Assets, bold: bool) -> Option<TtfFont> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let win = std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|| PathBuf::from(r"C:\Windows\Fonts"));
    let names: &[&str] = if bold { &["segoeuib.ttf", "arialbd.ttf", "tahomabd.ttf"] } else { &["segoeui.ttf", "arial.ttf", "tahoma.ttf"] };
    paths.extend(names.iter().map(|n| win.join(n)));
    let linux: &[&str] = if bold {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        ]
    };
    paths.extend(linux.iter().map(PathBuf::from));
    paths
        .iter()
        .find_map(|p| TtfFont::load(p).ok())
        .or_else(|| assets.ttf_path("VCR_OSD_Mono.ttf").and_then(|p| TtfFont::load(&p).ok()))
}

/// The rows of the settings panel: volume and offset, then the preferences.
fn rows() -> Vec<Pref> {
    use PrefKind::*;
    let mut out = vec![
        Pref { name: "Volume", desc: "The game's master volume.", kind: Num { get: |s| s.volume * 10, set: |s, v| s.volume = v / 10, min: 0, max: 100, step: 10, pct: true } },
        Pref { name: "Mute", desc: "When enabled, the game makes no sound.", kind: Check(|s| s.muted, |s, v| s.muted = v) },
        Pref {
            name: "Global Offset",
            desc: "Shifts notes later (positive) or earlier (negative), in milliseconds, to make up for audio lag.\nThe in-game Lag Adjustment page can measure it for you.",
            kind: Num { get: |s| s.global_offset, set: |s, v| s.global_offset = v, min: -1500, max: 1500, step: 5, pct: false },
        },
    ];
    out.extend(prefs());
    out
}

fn inside(r: [f32; 4], (x, y): (f32, f32)) -> bool {
    x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]
}

pub struct Launcher {
    /// Ctrl is held (Ctrl+V pastes, Ctrl+Backspace erases a word).
    pub ctrl: bool,
    /// The game's logo (`logoBumpin`) and its bump, or the RM logo without the game files.
    fnf_logo: Option<(Atlas, Anim)>,
    logo: TexId,
    backdrop: TexId,
    /// The main menu's backgrounds: `menuBG` (yellow) and `menuDesat` (tinted for the browser).
    menu_bg: Option<TexId>,
    menu_desat: Option<TexId>,
    /// The game's bold Alphabet font, for headings.
    alphabet: Option<AtlasFont>,
    /// Text sizes are multiplied by this: the game's VCR font is wide.
    font_scale: f32,
    font: Option<TtfFont>,
    bold: Option<TtfFont>,
    /// The texture scopes to free when it closes.
    pub tex_marks: [usize; 3],
    /// The tab shown: 0 = mods and settings, 1 = mod browser.
    view: usize,
    #[cfg(feature = "importer")]
    browser: browser::Browser,
    mods: Vec<ModInfo>,
    on: Vec<bool>,
    icons: Vec<Option<mods::Icon>>,
    rows: Vec<Pref>,
    /// The settings being edited (saved as they change).
    pub settings: Settings,
    assets_root: PathBuf,
    mouse: (f32, f32),
    time: f32,
    mod_scroll: f32,
    set_scroll: f32,
    /// The last hovered setting, for its description.
    described: Option<usize>,
    /// "Erase saved data" is asking to confirm.
    confirm_erase: bool,
    /// Deleting this mod is asking to confirm.
    confirm_delete: Option<usize>,
    /// A note in the footer, and when it was shown.
    notice: Option<(String, f32)>,
    /// Mods being converted into RM Engine mods, one after another.
    convert: Option<Convert>,
    /// Look in the mods folder again on the next frame.
    refresh: bool,
    #[cfg(feature = "importer")]
    update: Update,
}

/// Converting mods on another thread: (folder, kind) left to do, the one running.
struct Convert {
    queue: Vec<(String, ModKind)>,
    running: Option<(String, Arc<Progress>, JoinHandle<Result<Outcome, String>>)>,
    done: usize,
    failed: Vec<String>,
}

impl Launcher {
    pub fn new(gfx: &mut Gfx, assets: &Assets, settings: Settings) -> Self {
        let tex_mark = gfx.texture_mark();
        let logo = gfx.upload_rgba(logo::LOGO_W, logo::LOGO_H, &logo::render_logo());
        let backdrop = gfx.upload_rgba(320, 180, &logo::render_backdrop(320, 180));
        // The game's logo, backgrounds and font: an enabled mod's replacements
        // restyle the launcher too.
        let fnf_logo = assets.atlas(gfx, "default:logoBumpin").ok().and_then(|a| {
            let anim = a.prefix("logo bumpin");
            (!anim.frames.is_empty()).then_some((a, anim))
        });
        let menu_bg = assets.texture(gfx, "default:menuBG").ok();
        let menu_desat = assets.texture(gfx, "default:menuDesat").ok();
        let alphabet = assets.font(gfx, "bold", true).ok();
        let vcr = vcr_font(assets);
        let font_scale = if vcr.is_some() { 0.86 } else { 1.0 };
        gfx.end_scope();
        let mods = mods::list_in_order();
        let disabled = mods::disabled_mods();
        let on = mods.iter().map(|m| m.kind == ModKind::Rm && !disabled.iter().any(|d| d.eq_ignore_ascii_case(&m.folder))).collect();
        let (icons, icon_mark) = mods::load_icons(gfx, &mods);
        #[cfg(feature = "importer")]
        let (browser, browser_mark) = browser::Browser::new(gfx, assets.root.clone());
        #[cfg(not(feature = "importer"))]
        let browser_mark = 0;
        Self {
            fnf_logo,
            logo,
            backdrop,
            menu_bg,
            menu_desat,
            alphabet,
            font: vcr.or_else(|| system_font(assets, false)),
            bold: if font_scale < 1.0 { None } else { system_font(assets, true) },
            font_scale,
            tex_marks: [tex_mark, icon_mark, browser_mark],
            view: 0,
            #[cfg(feature = "importer")]
            browser,
            mods,
            on,
            icons,
            rows: rows(),
            settings,
            assets_root: assets.root.clone(),
            mouse: (-1.0, -1.0),
            time: 0.0,
            mod_scroll: 0.0,
            set_scroll: 0.0,
            described: None,
            confirm_erase: false,
            confirm_delete: None,
            ctrl: false,
            notice: None,
            #[cfg(feature = "importer")]
            update: Update::check(),
            convert: None,
            refresh: false,
        }
    }

    fn erase_dialog() -> ([f32; 4], [f32; 4], [f32; 4]) {
        let (w, h) = (620.0, 300.0);
        let (x, y) = ((VIEW_W - w) / 2.0, (VIEW_H - h) / 2.0);
        ([x, y, w, h], [x + w - 352.0, y + h - 66.0, 180.0, 44.0], [x + w - 156.0, y + h - 66.0, 132.0, 44.0])
    }

    /// Erase, then start over with defaults: settings, every mod on.
    fn erase(&mut self) {
        let failed = erase_saved_data();
        self.settings = Settings::default();
        self.read_switches();
        let text = if failed.is_empty() { "Saved data erased".to_owned() } else { format!("Couldn't erase {}", failed.join(", ")) };
        self.notice = Some((text, self.time));
    }

    /// Uninstall mod `i` (its folder, for good).
    fn delete_mod(&mut self, i: usize) {
        let Some(m) = self.mods.get(i) else { return };
        let (folder, title) = (m.folder.clone(), m.title.clone());
        match mods::uninstall(&mods::mods_dir(), &folder) {
            Ok(()) => {
                self.mods.remove(i);
                self.on.remove(i);
                self.icons.remove(i);
                self.notice = Some((format!("Uninstalled \"{title}\""), self.time));
            }
            Err(e) => self.notice = Some((format!("Couldn't uninstall \"{title}\": {e}"), self.time)),
        }
    }

    /// How many mods can load (RM Engine ones, listed first).
    fn loadable(&self) -> usize {
        self.mods.iter().take_while(|m| m.kind == ModKind::Rm).count()
    }

    /// Has the mod at `i` been converted already (an `<folder> (RM Engine…)` mod is here)?
    fn converted(&self, i: usize) -> bool {
        let prefix = format!("{} (RM Engine", self.mods[i].folder.trim_end_matches(" (V-Slice)"));
        self.mods.iter().any(|m| m.kind == ModKind::Rm && m.folder.starts_with(&prefix))
    }

    /// Queue mods to convert into RM Engine mods (the originals are kept).
    fn start_convert(&mut self, which: Vec<usize>) {
        let items: Vec<(String, ModKind)> = which.into_iter().filter_map(|i| self.mods.get(i)).filter(|m| m.kind.convertible()).map(|m| (m.folder.clone(), m.kind)).collect();
        if items.is_empty() || self.convert.is_some() {
            return;
        }
        self.convert = Some(Convert { queue: items, running: None, done: 0, failed: Vec::new() });
        self.next_convert();
    }

    /// Start the next queued conversion.
    fn next_convert(&mut self) {
        let Some(c) = self.convert.as_mut() else { return };
        let Some((folder, kind)) = (!c.queue.is_empty()).then(|| c.queue.remove(0)) else { return };
        let progress = Arc::new(Progress::default());
        let (p, src, base) = (progress.clone(), mods::mods_dir().join(&folder), self.assets_root.clone());
        match std::thread::Builder::new().name("mod-convert".into()).spawn(move || mods::convert(kind, &src, &base, &p)) {
            Ok(h) => c.running = Some((folder, progress, h)),
            Err(e) => c.failed.push(format!("{folder}: {e}")),
        }
    }

    /// The mod list again (after converting), keeping the scroll.
    fn rescan(&mut self, gfx: &mut Gfx) {
        gfx.release_textures(self.tex_marks[1]);
        self.mods = mods::list_in_order();
        self.read_switches();
        let (icons, mark) = mods::load_icons(gfx, &self.mods);
        self.icons = icons;
        self.tex_marks[1] = mark;
        let max = (self.mods.len() as f32 * MOD_ROW - Self::mod_list_rect()[3]).max(0.0);
        self.mod_scroll = self.mod_scroll.min(max);
    }

    fn mod_list_rect() -> [f32; 4] {
        [MODS_X, TOP + HEAD, MODS_W, PANEL_H - HEAD - NOTE_H]
    }

    fn set_list_rect() -> [f32; 4] {
        [SET_X, TOP + HEAD, SET_W, PANEL_H - HEAD - DESC_H]
    }

    fn mod_row_y(&self, i: usize) -> f32 {
        TOP + HEAD + i as f32 * MOD_ROW - self.mod_scroll
    }

    fn set_row_y(&self, i: usize) -> f32 {
        TOP + HEAD + i as f32 * SET_ROW - self.set_scroll
    }

    fn mod_toggle_rect(&self, i: usize) -> [f32; 4] {
        [MODS_X + 14.0, self.mod_row_y(i) + (MOD_ROW - 26.0) / 2.0, 26.0, 26.0]
    }

    /// A mod's "Uninstall" button, left of its other buttons.
    fn delete_rect(&self, i: usize) -> [f32; 4] {
        let right = match self.mods[i].kind {
            ModKind::Rm => 92.0,
            k if k.convertible() => 120.0,
            _ => 14.0,
        };
        [MODS_X + MODS_W - right - 86.0, self.mod_row_y(i) + (MOD_ROW - 30.0) / 2.0, 82.0, 30.0]
    }

    /// A V-Slice or Psych mod's "Convert" button.
    fn convert_rect(&self, i: usize) -> [f32; 4] {
        [MODS_X + MODS_W - 112.0, self.mod_row_y(i) + (MOD_ROW - 30.0) / 2.0, 98.0, 30.0]
    }

    fn mod_arrow_rects(&self, i: usize) -> [[f32; 4]; 2] {
        let y = self.mod_row_y(i) + (MOD_ROW - 30.0) / 2.0;
        [[MODS_X + MODS_W - 84.0, y, 32.0, 30.0], [MODS_X + MODS_W - 46.0, y, 32.0, 30.0]]
    }

    /// A setting's "<" and ">" buttons (numbers and choices).
    fn pref_arrow_rects(&self, i: usize) -> [[f32; 4]; 2] {
        let y = self.set_row_y(i) + (SET_ROW - 28.0) / 2.0;
        [[SET_X + SET_W - 226.0, y, 30.0, 28.0], [SET_X + SET_W - 46.0, y, 30.0, 28.0]]
    }

    fn switch_rect(&self, i: usize) -> [f32; 4] {
        [SET_X + SET_W - 82.0, self.set_row_y(i) + (SET_ROW - 26.0) / 2.0, 58.0, 26.0]
    }

    fn header_buttons() -> [(Hit, [f32; 4], &'static str); 5] {
        let y = TOP + 12.0;
        [
            (Hit::ConvertAll, [MODS_X + MODS_W - 470.0, y, 102.0, 30.0], "Convert all"),
            (Hit::AllOn, [MODS_X + MODS_W - 362.0, y, 66.0, 30.0], "All on"),
            (Hit::AllOff, [MODS_X + MODS_W - 290.0, y, 68.0, 30.0], "All off"),
            (Hit::Refresh, [MODS_X + MODS_W - 216.0, y, 84.0, 30.0], "Refresh"),
            (Hit::OpenMods, [MODS_X + MODS_W - 126.0, y, 112.0, 30.0], "Open folder"),
        ]
    }

    /// The tabs at the top right.
    fn view_tabs() -> [(Hit, [f32; 4], &'static str); 2] {
        let y = 90.0;
        [(Hit::View(0), [VIEW_W - 32.0 - 158.0 - 178.0, y, 170.0, 30.0], "Mods & settings"), (Hit::View(1), [VIEW_W - 32.0 - 158.0, y, 158.0, 30.0], "Mod browser")]
    }

    fn bottom_buttons() -> [(Hit, [f32; 4], &'static str); 4] {
        let y = VIEW_H - 88.0;
        [
            (Hit::Erase, [VIEW_W - 686.0, y + 8.0, 174.0, 42.0], "Erase saved data"),
            (Hit::OpenData, [VIEW_W - 500.0, y + 8.0, 150.0, 42.0], "Data folder"),
            (Hit::Quit, [VIEW_W - 338.0, y + 8.0, 110.0, 42.0], "Quit"),
            (Hit::Play, [VIEW_W - 216.0, y, 184.0, 58.0], "PLAY"),
        ]
    }

    /// The new-release line under the version: its text's left edge, and the buttons.
    fn update_x() -> f32 {
        22.0 + logo::LOGO_W as f32 * 0.24 + 18.0
    }

    #[cfg(feature = "importer")]
    fn update_buttons(&self) -> Vec<(Hit, [f32; 4], &'static str)> {
        let (x, y) = (Self::update_x() + 210.0, 98.0);
        match &self.update {
            Update::Available(_) | Update::Failed(..) => vec![(Hit::Update, [x, y, 96.0, 26.0], "Update"), (Hit::ReleaseNotes, [x + 104.0, y, 130.0, 26.0], "What's new")],
            Update::Installed(_) => vec![(Hit::Restart, [x, y, 120.0, 26.0], "Restart now")],
            _ => vec![],
        }
    }

    fn skip_rect() -> [f32; 4] {
        [MODS_X, VIEW_H - 74.0, 28.0, 28.0]
    }

    fn hit(&self) -> Option<Hit> {
        let m = self.mouse;
        if self.confirm_delete.is_some() {
            let (_, yes, no) = Self::erase_dialog();
            return if inside(yes, m) {
                Some(Hit::DeleteYes)
            } else if inside(no, m) {
                Some(Hit::DeleteNo)
            } else {
                None
            };
        }
        if self.confirm_erase {
            let (_, yes, no) = Self::erase_dialog();
            return if inside(yes, m) {
                Some(Hit::EraseYes)
            } else if inside(no, m) {
                Some(Hit::EraseNo)
            } else {
                None
            };
        }
        #[cfg(feature = "importer")]
        if self.view == 1 && self.browser.modal() {
            return self.browser.hit(m).map(Hit::Browser);
        }
        #[cfg(feature = "importer")]
        for (h, r, _) in self.update_buttons() {
            if inside(r, m) {
                return Some(h);
            }
        }
        let header = if self.view == 0 { Self::header_buttons().to_vec() } else { Vec::new() };
        for (h, r, _) in Self::view_tabs().into_iter().chain(header).chain(Self::bottom_buttons()) {
            if inside(r, m) {
                return Some(h);
            }
        }
        // The checkbox and its label.
        let s = Self::skip_rect();
        if inside([s[0], s[1], 420.0, s[3]], m) {
            return Some(Hit::Skip);
        }
        #[cfg(feature = "importer")]
        if self.view == 1 {
            return self.browser.hit(m).map(Hit::Browser);
        }
        if inside(Self::mod_list_rect(), m) {
            for i in 0..self.mods.len() {
                let y = self.mod_row_y(i);
                if m.1 < y || m.1 >= y + MOD_ROW {
                    continue;
                }
                if inside(self.delete_rect(i), m) && self.convert.is_none() {
                    return Some(Hit::ModDelete(i));
                }
                if self.mods[i].kind.convertible() {
                    if inside(self.convert_rect(i), m) && self.convert.is_none() {
                        return Some(Hit::ModConvert(i));
                    }
                    return Some(Hit::ModRow(i));
                }
                if self.mods[i].kind == ModKind::Rm {
                    let [up, down] = self.mod_arrow_rects(i);
                    if inside(up, m) {
                        return Some(Hit::ModUp(i));
                    }
                    if inside(down, m) {
                        return Some(Hit::ModDown(i));
                    }
                    if inside(self.mod_toggle_rect(i), m) {
                        return Some(Hit::ModToggle(i));
                    }
                }
                return Some(Hit::ModRow(i));
            }
        }
        if inside(Self::set_list_rect(), m) {
            for i in 0..self.rows.len() {
                let y = self.set_row_y(i);
                if m.1 < y || m.1 >= y + SET_ROW {
                    continue;
                }
                if !matches!(self.rows[i].kind, PrefKind::Check(..)) {
                    let [less, more] = self.pref_arrow_rects(i);
                    if inside(less, m) {
                        return Some(Hit::PrefLess(i));
                    }
                    if inside(more, m) {
                        return Some(Hit::PrefMore(i));
                    }
                }
                return Some(Hit::PrefRow(i));
            }
        }
        None
    }

    pub fn mouse_moved(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
        if let Some(Hit::PrefRow(i) | Hit::PrefLess(i) | Hit::PrefMore(i)) = self.hit() {
            self.described = Some(i);
        }
    }

    pub fn wheel(&mut self, notches: f32) {
        if self.confirm_erase {
            return;
        }
        #[cfg(feature = "importer")]
        if self.view == 1 {
            self.browser.wheel(self.mouse, notches);
            return;
        }
        if inside([MODS_X, TOP, MODS_W, PANEL_H], self.mouse) {
            let max = (self.mods.len() as f32 * MOD_ROW - Self::mod_list_rect()[3]).max(0.0);
            self.mod_scroll = (self.mod_scroll - notches * MOD_ROW).clamp(0.0, max);
        } else if inside([SET_X, TOP, SET_W, PANEL_H], self.mouse) {
            let max = (self.rows.len() as f32 * SET_ROW - Self::set_list_rect()[3]).max(0.0);
            self.set_scroll = (self.set_scroll - notches * SET_ROW).clamp(0.0, max);
        }
        // The row under the pointer changed.
        self.mouse_moved(self.mouse.0, self.mouse.1);
    }

    fn toggle_mod(&mut self, i: usize) {
        if self.mods[i].kind != ModKind::Rm {
            return;
        }
        let off = mods::set_enabled(&self.mods[i].folder, !self.on[i]);
        self.read_switches();
        if !off.is_empty() {
            let names: Vec<&str> = self.mods.iter().filter(|m| off.contains(&m.folder)).map(|m| m.title.as_str()).collect();
            self.notice = Some((format!("Switched off {}: only one Codename mod can be on at a time", names.join(", ")), self.time));
        }
    }

    /// Which mods are on, from the saved list.
    fn read_switches(&mut self) {
        let disabled = mods::disabled_mods();
        self.on = self.mods.iter().map(|m| m.kind == ModKind::Rm && !disabled.iter().any(|d| d.eq_ignore_ascii_case(&m.folder))).collect();
    }

    fn set_all(&mut self, on: bool) {
        // One Codename mod at a time: the one that's on, else the first.
        let mut codename = on && (0..self.loadable()).any(|i| self.on[i] && mods::is_codename(&self.mods[i].folder));
        for i in 0..self.loadable() {
            if self.on[i] == on {
                continue;
            }
            if on && mods::is_codename(&self.mods[i].folder) {
                if codename {
                    self.notice = Some(("Only one Codename mod can be on at a time: the others stay off".into(), self.time));
                    continue;
                }
                codename = true;
            }
            mods::set_enabled(&self.mods[i].folder, on);
        }
        self.read_switches();
    }

    fn shift_mod(&mut self, i: usize, by: isize) {
        let n = self.loadable();
        let j = i as isize + by;
        if i >= n || j < 0 || j as usize >= n {
            return;
        }
        let j = j as usize;
        self.mods.swap(i, j);
        self.on.swap(i, j);
        self.icons.swap(i, j);
        mods::set_load_order(self.mods[..n].iter().map(|m| m.folder.clone()).collect());
    }

    /// Step a setting: `dir` -1 / +1 for numbers and choices; a switch flips.
    fn change(&mut self, i: usize, dir: i32) {
        if pref_blocked(self.rows[i].name, &self.settings) {
            return;
        }
        let s = &mut self.settings;
        match &self.rows[i].kind {
            PrefKind::Check(get, set) => {
                let v = get(s);
                set(s, !v);
            }
            PrefKind::Num { get, set, min, max, step, .. } => {
                let v = (get(s) + dir * step).clamp(*min, *max);
                set(s, v);
            }
            PrefKind::Enum { names, get, set } => {
                let n = names.len() as i32;
                let v = (get(s) as i32 + dir).rem_euclid(n);
                set(s, v as usize);
            }
        }
        self.settings.clamp();
        self.settings.save();
    }

    pub fn click(&mut self) -> LauncherAction {
        let Some(h) = self.hit() else { return LauncherAction::None };
        match h {
            Hit::View(v) => self.view = v,
            #[cfg(feature = "importer")]
            Hit::Browser(b) => self.browser.click(b),
            Hit::ModToggle(i) | Hit::ModRow(i) => self.toggle_mod(i),
            Hit::ModConvert(i) => self.start_convert(vec![i]),
            Hit::ModDelete(_) if self.installing() => self.notice = Some(("Wait for the install to finish".into(), self.time)),
            Hit::ModDelete(i) => self.confirm_delete = Some(i),
            Hit::DeleteNo => self.confirm_delete = None,
            Hit::DeleteYes => {
                if let Some(i) = self.confirm_delete.take() {
                    self.delete_mod(i);
                }
            }
            Hit::ConvertAll => {
                let all: Vec<usize> = (0..self.mods.len()).filter(|&i| self.mods[i].kind.convertible() && !self.converted(i)).collect();
                if all.is_empty() {
                    self.notice = Some(("Every mod is converted already".into(), self.time));
                }
                self.start_convert(all);
            }
            Hit::ModUp(i) => self.shift_mod(i, -1),
            Hit::ModDown(i) => self.shift_mod(i, 1),
            Hit::PrefRow(i) => {
                if matches!(self.rows[i].kind, PrefKind::Check(..)) {
                    self.change(i, 1);
                }
            }
            Hit::PrefLess(i) => self.change(i, -1),
            Hit::PrefMore(i) => self.change(i, 1),
            Hit::AllOn => self.set_all(true),
            Hit::AllOff => self.set_all(false),
            Hit::Refresh => self.refresh = true,
            Hit::OpenMods => crate::file_dialog::open_folder(&mods::mods_dir()),
            Hit::OpenData => crate::file_dialog::open_folder(&crate::settings::data_dir()),
            #[cfg(feature = "importer")]
            Hit::Update => self.start_update(),
            #[cfg(feature = "importer")]
            Hit::ReleaseNotes => {
                if let Update::Available(r) | Update::Failed(r, _) = &self.update {
                    crate::menus::main_menu::open_url(&r.page);
                }
            }
            #[cfg(feature = "importer")]
            Hit::Restart => {
                // The new binary, with the same arguments; this one closes.
                match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(std::env::args().skip(1)).env_remove("RUSTED_MIC_DEV").spawn()) {
                    Ok(_) => return LauncherAction::Quit,
                    Err(e) => self.notice = Some((format!("Couldn't restart: {e}. Start RM Engine again."), self.time)),
                }
            }
            #[cfg(not(feature = "importer"))]
            Hit::Update | Hit::ReleaseNotes | Hit::Restart => {}
            Hit::Skip => {
                self.settings.show_launcher = !self.settings.show_launcher;
                self.settings.save();
            }
            Hit::Play if self.convert.is_some() => self.notice = Some(("Wait for the conversion to finish".into(), self.time)),
            Hit::Play if self.installing() => self.notice = Some(("Wait for the install to finish".into(), self.time)),
            Hit::Play => return LauncherAction::Play,
            Hit::Quit => {
                #[cfg(feature = "importer")]
                self.browser.cancel();
                return LauncherAction::Quit;
            }
            Hit::Erase => self.confirm_erase = true,
            Hit::EraseNo => self.confirm_erase = false,
            Hit::EraseYes => {
                self.confirm_erase = false;
                self.erase();
                return LauncherAction::Erased;
            }
        }
        LauncherAction::None
    }

    /// A mod is being installed from the mod browser.
    fn installing(&self) -> bool {
        #[cfg(feature = "importer")]
        return self.browser.installing();
        #[cfg(not(feature = "importer"))]
        false
    }

    /// A key press: `text` is what it types, `repeat` a held key.
    pub fn key(&mut self, code: KeyCode, text: Option<&str>, repeat: bool) -> LauncherAction {
        // The dialogs only close from the keyboard; erasing or deleting takes a click.
        if self.confirm_erase || self.confirm_delete.is_some() {
            if code == KeyCode::Escape {
                self.confirm_erase = false;
                self.confirm_delete = None;
            }
            return LauncherAction::None;
        }
        // Windows sends no control character for Ctrl+V or Ctrl+Backspace, so
        // give the text boxes the ones they handle.
        let text = match code {
            KeyCode::KeyV if self.ctrl => Some("\u{16}"),
            KeyCode::Backspace if self.ctrl => Some("\u{7f}"),
            _ if self.ctrl => None,
            _ => text,
        };
        #[cfg(feature = "importer")]
        if self.view == 1 {
            if self.browser.key(code, text) {
                return LauncherAction::None;
            }
            if code == KeyCode::Escape && !repeat {
                self.view = 0;
                return LauncherAction::None;
            }
        }
        let _ = text;
        if repeat {
            return LauncherAction::None;
        }
        match code {
            KeyCode::Enter | KeyCode::NumpadEnter if self.convert.is_some() => LauncherAction::None,
            KeyCode::Enter | KeyCode::NumpadEnter => LauncherAction::Play,
            KeyCode::F5 => {
                self.refresh = true;
                LauncherAction::None
            }
            KeyCode::Escape => LauncherAction::Quit,
            _ => LauncherAction::None,
        }
    }

    /// Download and install the newer release on a thread.
    #[cfg(feature = "importer")]
    fn start_update(&mut self) {
        let r = match &self.update {
            Update::Available(r) | Update::Failed(r, _) => r.clone(),
            _ => return,
        };
        if r.asset.is_none() {
            crate::menus::main_menu::open_url(&r.page);
            self.notice = Some(("No download for this system: opened the release page".into(), self.time));
            return;
        }
        let prog = Arc::new((std::sync::atomic::AtomicU64::new(0), std::sync::atomic::AtomicU64::new(0)));
        let (p2, r2) = (prog.clone(), r.clone());
        let h = std::thread::Builder::new().name("update".into()).spawn(move || {
            use std::sync::atomic::Ordering::Relaxed;
            funkin_assets::update::install(&r2, |done, total| {
                p2.0.store(done, Relaxed);
                p2.1.store(total, Relaxed);
            })
        });
        match h {
            Ok(h) => self.update = Update::Installing(r, prog, Some(h)),
            Err(e) => self.update = Update::Failed(r, e.to_string()),
        }
    }

    /// The new-release line, under the version.
    #[cfg(feature = "importer")]
    fn draw_update(&self, gfx: &mut Gfx, hot: Option<Hit>) {
        use std::sync::atomic::Ordering::Relaxed;
        let (x, y) = (Self::update_x(), 101.0);
        let line = match &self.update {
            Update::Available(r) => Some((format!("RM Engine {} is out!", r.version), [0.45, 0.85, 0.55, 1.0])),
            Update::Installing(_, p, _) => {
                let (d, t) = (p.0.load(Relaxed), p.1.load(Relaxed));
                let pct = if t > 0 { d * 100 / t } else { 0 };
                Some((format!("Downloading the update… {pct}%"), DIM))
            }
            Update::Installed(v) => Some((format!("Updated to {v}"), [0.45, 0.85, 0.55, 1.0])),
            Update::Failed(_, e) => Some((self.fit(gfx, false, &format!("Update failed: {e}"), 15.0, 200.0), [0.95, 0.45, 0.40, 1.0])),
            _ => None,
        };
        if let Some((t, c)) = line {
            self.text(gfx, true, &t, x, y, 15.0, c);
        }
        for (h, r, t) in self.update_buttons() {
            self.button(gfx, r, t, 14.0, hot == Some(h), h != Hit::ReleaseNotes);
        }
    }

    /// `gfx` (the launcher's own) reloads the mod icons after a conversion.
    pub fn update(&mut self, dt: f32, mut gfx: Option<&mut Gfx>) {
        self.time += dt;
        #[cfg(feature = "importer")]
        {
            let next = match &mut self.update {
                Update::Checking(rx) => match rx.try_recv() {
                    Ok(Some(r)) => Some(Update::Available(r)),
                    Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Update::None),
                    Err(_) => None,
                },
                Update::Installing(r, _, h) if h.as_ref().is_some_and(|h| h.is_finished()) => {
                    let res = h.take().unwrap().join().unwrap_or_else(|_| Err("the update stopped unexpectedly".into()));
                    Some(match res {
                        Ok(()) => Update::Installed(r.version.clone()),
                        Err(e) => Update::Failed(r.clone(), e),
                    })
                }
                _ => None,
            };
            if let Some(n) = next {
                self.update = n;
            }
        }
        #[cfg(feature = "importer")]
        {
            self.browser.update(self.time, self.view == 1, gfx.as_deref_mut());
            if let Some(n) = self.browser.notice.take() {
                self.notice = Some((n, self.time));
            }
            if self.browser.changed {
                if let Some(g) = gfx.as_deref_mut() {
                    self.browser.changed = false;
                    self.rescan(g);
                }
            }
        }
        if self.refresh {
            if let Some(g) = gfx.as_deref_mut() {
                self.refresh = false;
                let had: Vec<String> = self.mods.iter().map(|m| m.folder.clone()).collect();
                self.rescan(g);
                self.notice = Some((mod_changes(&had, &self.mods.iter().map(|m| m.folder.clone()).collect::<Vec<_>>()), self.time));
            }
        }
        let finished = self.convert.as_ref().and_then(|c| c.running.as_ref()).is_some_and(|(_, _, h)| h.is_finished());
        if finished {
            let c = self.convert.as_mut().unwrap();
            let (folder, _, h) = c.running.take().unwrap();
            match h.join().unwrap_or_else(|_| Err("the converter crashed".into())) {
                Ok(o) => {
                    log::info!("launcher: converted {folder} into {}", o.dir.display());
                    c.done += 1;
                }
                Err(e) => {
                    log::warn!("launcher: converting {folder}: {e}");
                    c.failed.push(format!("{folder}: {e}"));
                }
            }
            self.next_convert();
        }
        #[cfg(feature = "importer")]
        if let Some(n) = funkin_assets::game_scripts::take_news() {
            self.notice = Some((n, self.time));
        }
        if self.convert.as_ref().is_some_and(|c| c.running.is_none() && c.queue.is_empty()) {
            let c = self.convert.take().unwrap();
            let text = match (c.done, c.failed.first()) {
                (n, None) => format!("Converted {n} mod{} into RM Engine mods (the originals are kept)", if n == 1 { "" } else { "s" }),
                (n, Some(f)) => format!("Converted {n}; {} failed ({f})", c.failed.len()),
            };
            self.notice = Some((text, self.time));
            if let Some(g) = gfx {
                self.rescan(g);
            }
        }
    }

    pub fn time(&self) -> f32 {
        self.time
    }

    fn font(&self, bold: bool) -> Option<&TtfFont> {
        if bold {
            self.bold.as_ref().or(self.font.as_ref())
        } else {
            self.font.as_ref()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&self, gfx: &mut Gfx, bold: bool, s: &str, x: f32, y: f32, size: f32, color: Color) -> f32 {
        let size2 = size * self.font_scale;
        match self.font(bold) {
            // Kept on the same middle line as at the full size.
            Some(f) => f.draw(gfx, &vcr_safe(s), x, y + (f.line_height(size) - f.line_height(size2)) / 2.0, size2, color),
            None => 0.0,
        }
    }

    fn width(&self, gfx: &mut Gfx, bold: bool, s: &str, size: f32) -> f32 {
        self.font(bold).map_or(0.0, |f| f.width(gfx, &vcr_safe(s), size * self.font_scale))
    }

    /// Text centred in a rectangle.
    #[allow(clippy::too_many_arguments)]
    fn label(&self, gfx: &mut Gfx, bold: bool, s: &str, r: [f32; 4], size: f32, color: Color) {
        let Some(f) = self.font(bold) else { return };
        let (s, size) = (vcr_safe(s), size * self.font_scale);
        let w = f.width(gfx, &s, size);
        let h = f.line_height(size);
        f.draw(gfx, &s, r[0] + (r[2] - w) / 2.0, r[1] + (r[3] - h) / 2.0, size, color);
    }

    fn fit(&self, gfx: &mut Gfx, bold: bool, s: &str, size: f32, width: f32) -> String {
        match self.font(bold) {
            Some(f) => mods::ellipsize(gfx, f, &vcr_safe(s), size * self.font_scale, width),
            None => s.to_owned(),
        }
    }

    fn button(&self, gfx: &mut Gfx, r: [f32; 4], text: &str, size: f32, hot: bool, primary: bool) {
        let play = text == "PLAY";
        let fill = match (primary, hot) {
            (true, true) if play => PLAY_HI,
            (true, false) if play => PLAY,
            (true, true) => RUST_HI,
            (true, false) => RUST,
            (false, true) => BUTTON_HOT,
            (false, false) => BUTTON,
        };
        // A drop shadow and a thick black border, like the game's boxes.
        gfx.rect(r[0] + 4.0, r[1] + 4.0, r[2], r[3], [0.0, 0.0, 0.0, 0.45]);
        gfx.rect(r[0], r[1], r[2], r[3], fill);
        outline(gfx, r, 3.0, [0.0, 0.0, 0.0, 1.0]);
        if play && self.alphabet.is_some() {
            self.heading_centered(gfx, text, r, 0.62);
        } else {
            self.label(gfx, true, text, r, size, [1.0; 4]);
        }
    }

    fn checkbox(gfx: &mut Gfx, r: [f32; 4], on: bool, enabled: bool) {
        gfx.rect(r[0], r[1], r[2], r[3], if on && enabled { ON } else { [0.12, 0.11, 0.10, 1.0] });
        outline(gfx, r, 3.0, if enabled { [0.0, 0.0, 0.0, 1.0] } else { [0.0, 0.0, 0.0, 0.5] });
        if on && enabled {
            // A tick, from two bars.
            let (x, y, s) = (r[0], r[1], r[2] / 26.0);
            for k in 0..6 {
                let k = k as f32;
                gfx.rect(x + (6.0 + k) * s, y + (12.0 + k) * s, 3.0 * s, 3.0 * s, [1.0; 4]);
            }
            for k in 0..10 {
                let k = k as f32;
                gfx.rect(x + (11.0 + k) * s, y + (17.0 - k * 1.1) * s, 3.0 * s, 3.0 * s, [1.0; 4]);
            }
        }
    }

    fn clip(gfx: &mut Gfx, r: [f32; 4], draw: impl FnOnce(&mut Gfx)) {
        gfx.mask(MaskOp::Begin);
        gfx.rect(r[0], r[1], r[2], r[3], [1.0; 4]);
        gfx.mask(MaskOp::Content);
        draw(gfx);
        gfx.mask(MaskOp::End);
        gfx.rect(r[0], r[1], r[2], r[3], [1.0; 4]);
        gfx.mask(MaskOp::Done);
    }

    /// A box like the game's: a drop shadow, see-through black, a thick black border.
    fn panel(gfx: &mut Gfx, r: [f32; 4]) {
        gfx.rect(r[0] + 6.0, r[1] + 6.0, r[2], r[3], [0.0, 0.0, 0.0, 0.35]);
        gfx.rect(r[0], r[1], r[2], r[3], PANEL);
        outline(gfx, r, 4.0, [0.0, 0.0, 0.0, 1.0]);
    }

    /// Text in the game's bold Alphabet font, its top-left at (x, y).
    fn heading(&self, gfx: &mut Gfx, s: &str, x: f32, y: f32, scale: f32) -> f32 {
        match &self.alphabet {
            Some(f) => {
                f.set_time(self.time);
                f.draw(gfx, s, x, y, scale, [1.0; 4])
            }
            None => 0.0,
        }
    }

    fn heading_centered(&self, gfx: &mut Gfx, s: &str, r: [f32; 4], scale: f32) {
        if let Some(f) = &self.alphabet {
            let w = f.width(s, scale);
            let h = f.max_height * scale;
            self.heading(gfx, s, r[0] + (r[2] - w) / 2.0, r[1] + (r[3] - h) / 2.0, scale);
        }
    }

    /// A panel's title: Alphabet when the game files have it.
    fn panel_title(&self, gfx: &mut Gfx, s: &str, x: f32, y: f32) {
        if self.alphabet.is_some() {
            self.heading(gfx, s, x - 4.0, y - 2.0, 0.48);
        } else {
            self.text(gfx, true, s, x, y, 26.0, STEEL);
        }
    }

    /// Text with a black outline, readable on the bright backgrounds.
    fn outlined(&self, gfx: &mut Gfx, s: &str, x: f32, y: f32, size: f32, color: Color) {
        let k = [0.0, 0.0, 0.0, color[3]];
        let d = (size / 9.0).clamp(1.0, 2.0);
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)] {
            self.text(gfx, false, s, x + dx * d, y + dy * d, size, k);
        }
        self.text(gfx, false, s, x, y, size, color);
    }

    pub fn draw(&self, gfx: &mut Gfx) {
        gfx.begin([0.03, 0.02, 0.02, 1.0]);
        // The main menu's yellow background; the browser gets freeplay's purple.
        let bg = if self.view == 1 { self.menu_desat.map(|t| (t, [0.57, 0.44, 0.99, 1.0])) } else { None }.or(self.menu_bg.map(|t| (t, [1.0; 4])));
        match bg {
            Some((t, tint)) => {
                let (w, h) = gfx.texture_size(t);
                // Cover the window, with a slow drift like the menus' scroll.
                let s = (VIEW_W / w).max(VIEW_H / h) * 1.08;
                let dx = (self.time * 0.25).sin() * 20.0;
                gfx.image(t, [0.0, 0.0, w, h], (VIEW_W - w * s) / 2.0 + dx, (VIEW_H - h * s) / 2.0, w * s, h * s, tint);
            }
            None => {
                gfx.image(self.backdrop, [0.0, 0.0, 320.0, 180.0], 0.0, 0.0, VIEW_W, VIEW_H, [1.0; 4]);
                gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 0.35]);
            }
        }
        let hot = self.hit();

        // Header: the logo, the title, the version and where things are.
        let lw = match &self.fnf_logo {
            Some((atlas, anim)) => {
                // The title screen's bump, on the menu music's beat (102 BPM).
                let beat = 60.0 / 102.0;
                let f = anim.frame_at(self.time % beat, 24.0, false).unwrap_or(anim.frames[0]);
                let s = 0.2;
                atlas.draw(gfx, f, 12.0, -6.0, s, [1.0; 4]);
                atlas.frames[anim.frames[0]].frame_w * s
            }
            None => {
                let s = 0.24;
                let (lw, lh) = (logo::LOGO_W as f32 * s, logo::LOGO_H as f32 * s);
                let bob = (self.time * 1.6).sin() * 2.0;
                gfx.image(self.logo, [0.0, 0.0, logo::LOGO_W as f32, logo::LOGO_H as f32], 22.0, 8.0 + bob, lw, lh, [1.0; 4]);
                lw + 10.0
            }
        };
        let tx = 12.0 + lw + 8.0;
        if self.alphabet.is_some() {
            self.heading(gfx, "Launcher", tx, 18.0, 0.8);
        } else {
            self.text(gfx, true, "Launcher", tx, 26.0, 36.0, STEEL);
        }
        let version = format!("RM Engine {}  ·  based on Funkin' v{}", env!("CARGO_PKG_VERSION"), crate::BASED_ON);
        self.outlined(gfx, &version, tx + 2.0, 80.0, 17.0, [1.0; 4]);
        #[cfg(feature = "importer")]
        self.draw_update(gfx, hot);
        let assets = format!("Game files: {}", self.assets_root.display());
        let assets = self.fit(gfx, false, &assets, 15.0, 520.0);
        let w = self.width(gfx, false, &assets, 15.0);
        self.outlined(gfx, &assets, VIEW_W - 32.0 - w, 34.0, 15.0, [1.0, 1.0, 1.0, 0.85]);
        let enabled = self.on.iter().filter(|o| **o).count();
        let summary = format!("{enabled} of {} mods on", self.loadable());
        let w = self.width(gfx, false, &summary, 17.0);
        self.outlined(gfx, &summary, VIEW_W - 32.0 - w, 60.0, 17.0, [1.0; 4]);

        for (h, r, t) in Self::view_tabs() {
            self.button(gfx, r, t, 15.0, hot == Some(h), h == Hit::View(self.view));
        }
        #[cfg(feature = "importer")]
        let browser_hot = match hot {
            Some(Hit::Browser(b)) => Some(b),
            _ => None,
        };
        if self.view == 0 {
            self.draw_mods(gfx, hot);
            self.draw_settings(gfx, hot);
        } else {
            #[cfg(feature = "importer")]
            self.browser.draw(self, gfx, browser_hot);
        }

        // Footer.
        let r = Self::skip_rect();
        Self::checkbox(gfx, r, !self.settings.show_launcher, true);
        let lc = if hot == Some(Hit::Skip) { [1.0; 4] } else { [0.92, 0.92, 0.92, 1.0] };
        self.outlined(gfx, "Skip the launcher next time", r[0] + 40.0, r[1] + 1.0, 19.0, lc);
        self.outlined(gfx, "(turn it back on from the in-game Mods menu)", r[0] + 40.0, r[1] + 26.0, 14.0, [1.0, 1.0, 1.0, 0.8]);
        for (h, r, t) in Self::bottom_buttons() {
            let primary = h == Hit::Play;
            self.button(gfx, r, t, if primary { 28.0 } else { 18.0 }, hot == Some(h), primary);
        }
        let keys = if self.view == 1 { "Type to search    Esc: back" } else { "Enter: play    Esc: quit" };
        let w = self.width(gfx, false, keys, 14.0);
        self.outlined(gfx, keys, VIEW_W - 32.0 - w, VIEW_H - 26.0, 14.0, [1.0, 1.0, 1.0, 0.8]);
        if let Some((n, at)) = &self.notice {
            let a = (1.0 - (self.time - at - 3.0) / 0.5).clamp(0.0, 1.0);
            if a > 0.0 {
                let w = self.width(gfx, false, n, 15.0);
                // Clear of the keys on the right.
                let x = (VIEW_W - 599.0 - w / 2.0).min(VIEW_W - 230.0 - w).max(16.0);
                self.outlined(gfx, n, x, VIEW_H - 26.0, 15.0, [1.0, 0.78, 0.7, a]);
            }
        }
        #[cfg(feature = "importer")]
        if self.view == 1 {
            self.browser.draw_popup(self, gfx, browser_hot);
        }
        if self.confirm_erase {
            self.draw_erase_dialog(gfx, hot);
        }
        if let Some(i) = self.confirm_delete {
            self.draw_delete_dialog(gfx, hot, i);
        }
        // Fade in.
        let a = 1.0 - (self.time / 0.3).min(1.0);
        if a > 0.0 {
            gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.03, 0.02, 0.02, a]);
        }
    }

    fn draw_erase_dialog(&self, gfx: &mut Gfx, hot: Option<Hit>) {
        gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 0.6]);
        let (r, yes, no) = Self::erase_dialog();
        gfx.rect(r[0], r[1], r[2], r[3], [0.09, 0.08, 0.08, 1.0]);
        outline(gfx, r, 2.0, DANGER);
        let (x, y) = (r[0] + 28.0, r[1] + 22.0);
        self.text(gfx, true, "Erase all saved data?", x, y, 28.0, STEEL);
        let lines = [
            "Scores, unlocks and favourites, settings and controls, the",
            "mod list and mod options, and chart editor backups are",
            "deleted for good. This can't be undone.",
            "Game files and the mods themselves are kept.",
        ];
        for (k, l) in lines.iter().enumerate() {
            let c = if k == 3 { DIM } else { [0.80, 0.78, 0.76, 1.0] };
            self.text(gfx, false, l, x, y + 52.0 + k as f32 * 26.0 + if k == 3 { 8.0 } else { 0.0 }, 18.0, c);
        }
        let fill = if hot == Some(Hit::EraseYes) { DANGER_HI } else { DANGER };
        gfx.rect(yes[0], yes[1], yes[2], yes[3], fill);
        outline(gfx, yes, 2.0, [0.0, 0.0, 0.0, 0.55]);
        self.label(gfx, true, "Erase everything", yes, 18.0, [1.0, 0.95, 0.93, 1.0]);
        self.button(gfx, no, "Cancel", 18.0, hot == Some(Hit::EraseNo), false);
    }

    fn draw_delete_dialog(&self, gfx: &mut Gfx, hot: Option<Hit>, i: usize) {
        let Some(m) = self.mods.get(i) else { return };
        gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 0.6]);
        let (r, yes, no) = Self::erase_dialog();
        gfx.rect(r[0], r[1], r[2], r[3], [0.09, 0.08, 0.08, 1.0]);
        outline(gfx, r, 2.0, DANGER);
        let (x, y) = (r[0] + 28.0, r[1] + 22.0);
        let title = self.fit(gfx, true, &format!("Uninstall \"{}\"?", m.title), 28.0, r[2] - 56.0);
        self.text(gfx, true, &title, x, y, 28.0, STEEL);
        let folder = self.fit(gfx, false, &format!("mods/{}", m.folder), 18.0, r[2] - 56.0);
        let lines = ["Its folder is removed for good. This can't be undone:", folder.as_str(), "", "Your scores and settings are kept."];
        for (k, l) in lines.iter().enumerate() {
            let c = if k == 3 { DIM } else { [0.80, 0.78, 0.76, 1.0] };
            self.text(gfx, false, l, x, y + 52.0 + k as f32 * 26.0, 18.0, c);
        }
        let fill = if hot == Some(Hit::DeleteYes) { DANGER_HI } else { DANGER };
        gfx.rect(yes[0], yes[1], yes[2], yes[3], fill);
        outline(gfx, yes, 2.0, [0.0, 0.0, 0.0, 0.55]);
        self.label(gfx, true, "Uninstall the mod", yes, 18.0, [1.0, 0.95, 0.93, 1.0]);
        self.button(gfx, no, "Cancel", 18.0, hot == Some(Hit::DeleteNo), false);
    }

    fn draw_mods(&self, gfx: &mut Gfx, hot: Option<Hit>) {
        Self::panel(gfx, [MODS_X, TOP, MODS_W, PANEL_H]);
        self.panel_title(gfx, "Mods", MODS_X + 16.0, TOP + 10.0);
        for (h, r, t) in Self::header_buttons() {
            self.button(gfx, r, t, 15.0, hot == Some(h), false);
        }
        gfx.rect(MODS_X + 12.0, TOP + HEAD - 2.0, MODS_W - 24.0, 1.0, [1.0, 1.0, 1.0, 0.1]);
        let list = Self::mod_list_rect();
        if self.mods.is_empty() {
            self.text(gfx, false, "No mods yet. Put mod folders in the mods folder", MODS_X + 20.0, TOP + HEAD + 20.0, 18.0, DIM);
            self.text(gfx, false, "(\"Open folder\" above), then press Refresh.", MODS_X + 20.0, TOP + HEAD + 46.0, 18.0, DIM);
        }
        Self::clip(gfx, list, |gfx| {
            let n = self.loadable();
            for i in 0..self.mods.len() {
                let y = self.mod_row_y(i);
                if y + MOD_ROW < list[1] || y > list[1] + list[3] {
                    continue;
                }
                let m = &self.mods[i];
                let vslice = m.kind == ModKind::Rm;
                let row_hot = matches!(hot, Some(Hit::ModRow(j) | Hit::ModToggle(j) | Hit::ModUp(j) | Hit::ModDown(j)) if j == i);
                if row_hot && vslice {
                    gfx.rect(MODS_X + 4.0, y + 2.0, MODS_W - 8.0, MOD_ROW - 4.0, ROW_HOT);
                }
                Self::checkbox(gfx, self.mod_toggle_rect(i), self.on[i], vslice);
                // The icon (or the title's first letter).
                let (ix, iy, isz) = (MODS_X + 52.0, y + (MOD_ROW - 44.0) / 2.0, 44.0);
                let alpha = if self.on[i] { 1.0 } else { 0.4 };
                match &self.icons[i] {
                    Some(icon) => {
                        let [_, _, fw, fh] = icon.frame;
                        let sc = (isz / fw).min(isz / fh);
                        let (w, h) = (fw * sc, fh * sc);
                        gfx.image(icon.tex, icon.frame, ix + (isz - w) / 2.0, iy + (isz - h) / 2.0, w, h, [1.0, 1.0, 1.0, alpha]);
                    }
                    None => {
                        let c = m.color.unwrap_or([0.55, 0.36, 1.0, 1.0]);
                        gfx.rect(ix, iy, isz, isz, [c[0] * 0.4, c[1] * 0.4, c[2] * 0.4, alpha]);
                        let letter: String = m.title.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
                        self.label(gfx, true, &letter, [ix, iy, isz, isz], 24.0, [1.0, 1.0, 1.0, 0.85 * alpha]);
                    }
                }
                let tx = ix + isz + 14.0;
                let room = self.delete_rect(i)[0] - 10.0 - tx;
                let title = self.fit(gfx, true, &m.title, 19.0, room);
                let tc = if vslice && self.on[i] { STEEL } else { DIM };
                self.text(gfx, true, &title, tx, y + 7.0, 19.0, tc);
                let sub = if vslice {
                    let mut parts = vec![format!("#{} in load order", i + 1)];
                    if let Some(v) = &m.version {
                        parts.push(format!("v{v}"));
                    }
                    if let Some(a) = &m.author {
                        parts.push(format!("by {a}"));
                    }
                    parts.join("  ·  ")
                } else if m.kind.convertible() {
                    match self.convert.as_ref().and_then(|c| c.running.as_ref()).filter(|(f, _, _)| *f == m.folder) {
                        Some((_, p, _)) => format!("Converting… {}%  {}", (p.fraction() * 100.0).round() as u32, p.label()),
                        None if self.convert.as_ref().is_some_and(|c| c.queue.iter().any(|(f, _)| *f == m.folder)) => "Waiting to convert…".to_owned(),
                        None if self.converted(i) => format!("{} mod, converted already (this original can go)", m.kind.label()),
                        None if m.kind == ModKind::OldRm => "For 0.6 or older: convert it".to_owned(),
                        None => format!("{} mod: convert it to an RM Engine mod to play it", m.kind.label()),
                    }
                } else if m.kind == ModKind::OldConverted {
                    "Old: convert the original again".to_owned()
                } else {
                    "Not a mod this game can load".to_owned()
                };
                let sub = self.fit(gfx, false, &sub, 14.0, room);
                self.text(gfx, false, &sub, tx, y + 32.0, 14.0, FAINT);
                if vslice {
                    let [up, down] = self.mod_arrow_rects(i);
                    self.button(gfx, up, "▲", 13.0, hot == Some(Hit::ModUp(i)) && i > 0, false);
                    self.button(gfx, down, "▼", 13.0, hot == Some(Hit::ModDown(i)) && i + 1 < n, false);
                } else if m.kind.convertible() && self.convert.is_none() {
                    self.button(gfx, self.convert_rect(i), "Convert", 15.0, hot == Some(Hit::ModConvert(i)), true);
                }
                if self.convert.is_none() {
                    self.button(gfx, self.delete_rect(i), "Uninstall", 14.0, hot == Some(Hit::ModDelete(i)), false);
                }
                gfx.rect(MODS_X + 12.0, y + MOD_ROW - 1.0, MODS_W - 24.0, 1.0, [1.0, 1.0, 1.0, 0.05]);
            }
        });
        let wip = "Mod support is still in active development: some mods may not work right yet.";
        self.text(gfx, false, wip, MODS_X + 16.0, TOP + PANEL_H - NOTE_H + 8.0, 14.0, [1.0, 0.82, 0.35, 0.9]);
        let note = "Later mods win over earlier ones. Only one Codename mod can be on.";
        self.text(gfx, false, note, MODS_X + 16.0, TOP + PANEL_H - NOTE_H + 28.0, 14.0, FAINT);
    }

    fn draw_settings(&self, gfx: &mut Gfx, hot: Option<Hit>) {
        Self::panel(gfx, [SET_X, TOP, SET_W, PANEL_H]);
        self.panel_title(gfx, "Settings", SET_X + 16.0, TOP + 10.0);
        let hint = "Scroll for more";
        let w = self.width(gfx, false, hint, 14.0);
        self.text(gfx, false, hint, SET_X + SET_W - 16.0 - w, TOP + 20.0, 14.0, FAINT);
        gfx.rect(SET_X + 12.0, TOP + HEAD - 2.0, SET_W - 24.0, 1.0, [1.0, 1.0, 1.0, 0.1]);
        let list = Self::set_list_rect();
        Self::clip(gfx, list, |gfx| {
            for (i, p) in self.rows.iter().enumerate() {
                let y = self.set_row_y(i);
                if y + SET_ROW < list[1] || y > list[1] + list[3] {
                    continue;
                }
                let blocked = pref_blocked(p.name, &self.settings);
                let row_hot = !blocked && matches!(hot, Some(Hit::PrefRow(j) | Hit::PrefLess(j) | Hit::PrefMore(j)) if j == i);
                if row_hot {
                    gfx.rect(SET_X + 4.0, y + 1.0, SET_W - 8.0, SET_ROW - 2.0, ROW_HOT);
                }
                let ly = y + (SET_ROW - self.font(false).map_or(18.0, |f| f.line_height(18.0))) / 2.0;
                self.text(gfx, false, p.name, SET_X + 18.0, ly, 18.0, if blocked { FAINT } else { STEEL });
                match &p.kind {
                    PrefKind::Check(get, _) => {
                        let on = get(&self.settings);
                        let r = self.switch_rect(i);
                        let fade = |c: Color| if blocked { [c[0], c[1], c[2], 0.3] } else { c };
                        gfx.rect(r[0], r[1], r[2], r[3], fade(if on { ON } else { OFF }));
                        let k = if on { r[0] + r[2] - 24.0 } else { r[0] + 2.0 };
                        gfx.rect(k, r[1] + 2.0, 22.0, r[3] - 4.0, fade([0.95, 0.94, 0.92, 1.0]));
                        let t = if blocked { "Unavailable" } else if on { "On" } else { "Off" };
                        let w = self.width(gfx, false, t, 15.0);
                        self.text(gfx, false, t, r[0] - 12.0 - w, ly + 1.0, 15.0, if on { STEEL } else { DIM });
                    }
                    PrefKind::Num { get, pct, .. } => {
                        let v = get(&self.settings);
                        let t = if *pct {
                            format!("{v}%")
                        } else if p.name == "Global Offset" {
                            format!("{v} ms")
                        } else {
                            v.to_string()
                        };
                        self.stepper(gfx, i, &t, hot);
                    }
                    PrefKind::Enum { names, get, .. } => {
                        let t = names.get(get(&self.settings)).copied().unwrap_or("?");
                        self.stepper(gfx, i, t, hot);
                    }
                }
            }
        });
        // The hovered setting's description.
        let dy = TOP + PANEL_H - DESC_H;
        gfx.rect(SET_X + 12.0, dy, SET_W - 24.0, 1.0, [1.0, 1.0, 1.0, 0.1]);
        if let Some(p) = self.described.and_then(|i| self.rows.get(i)) {
            let lines: Vec<String> = match self.font(false) {
                Some(f) => p.desc.lines().flat_map(|l| mods::wrap(gfx, f, l, 15.0, SET_W - 32.0)).collect(),
                None => p.desc.lines().map(str::to_owned).collect(),
            };
            for (k, line) in lines.iter().take(2).enumerate() {
                let line = if k == 1 && lines.len() > 2 { format!("{line}…") } else { line.clone() };
                let line = self.fit(gfx, false, &line, 15.0, SET_W - 32.0);
                self.text(gfx, false, &line, SET_X + 16.0, dy + 10.0 + k as f32 * 22.0, 15.0, DIM);
            }
        } else {
            self.text(gfx, false, "Point at a setting to see what it does.", SET_X + 16.0, dy + 10.0, 15.0, FAINT);
        }
    }

    /// "<  value  >" for a number or a choice.
    fn stepper(&self, gfx: &mut Gfx, i: usize, value: &str, hot: Option<Hit>) {
        let [less, more] = self.pref_arrow_rects(i);
        self.button(gfx, less, "<", 16.0, hot == Some(Hit::PrefLess(i)), false);
        self.button(gfx, more, ">", 16.0, hot == Some(Hit::PrefMore(i)), false);
        let mid = [less[0] + less[2], less[1], more[0] - less[0] - less[2], less[3]];
        self.label(gfx, false, value, mid, 17.0, STEEL);
    }
}

/// What "Refresh" found: the mod folders before and after.
fn mod_changes(had: &[String], now: &[String]) -> String {
    let s = |n: usize| if n == 1 { "" } else { "s" };
    let new = now.iter().filter(|f| !had.contains(f)).count();
    let gone = had.iter().filter(|f| !now.contains(f)).count();
    match (new, gone) {
        (0, 0) => "No new mods in the mods folder".into(),
        (n, 0) => format!("Found {n} new mod{}", s(n)),
        (0, g) => format!("{g} mod{} no longer in the mods folder", s(g)),
        (n, g) => format!("Found {n} new mod{}; {g} no longer in the mods folder", s(n)),
    }
}

fn outline(gfx: &mut Gfx, r: [f32; 4], t: f32, c: Color) {
    gfx.rect(r[0], r[1], r[2], t, c);
    gfx.rect(r[0], r[1] + r[3] - t, r[2], t, c);
    gfx.rect(r[0], r[1] + t, t, r[3] - 2.0 * t, c);
    gfx.rect(r[0] + r[2] - t, r[1] + t, t, r[3] - 2.0 * t, c);
}

#[cfg(test)]
mod tests {
    #[test]
    fn refresh_says_what_changed() {
        let f = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let c = |a: &[&str], b: &[&str]| super::mod_changes(&f(a), &f(b));
        assert_eq!(c(&["a"], &["a"]), "No new mods in the mods folder");
        assert_eq!(c(&["a"], &["b", "a"]), "Found 1 new mod");
        assert_eq!(c(&["a", "b"], &[]), "2 mods no longer in the mods folder");
        assert_eq!(c(&["a"], &["b", "c"]), "Found 2 new mods; 1 no longer in the mods folder");
    }
}
