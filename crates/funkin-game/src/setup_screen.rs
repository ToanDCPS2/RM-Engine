//! First-run setup: the RM Engine logo, then the download. The player sees
//! a plain list of what will be downloaded and why, then downloads the game's
//! files from The Funkin' Crew's public repository (after reading and
//! agreeing to their licence), with Psych Engine's dialogue box
//! from its repository; they're converted into the `game/` folder next to the
//! executable on a background thread, with a progress bar. Runs only when no
//! usable assets are found.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

use funkin_assets::download::{self, DownloadProgress, Stage};
use winit::keyboard::KeyCode;

use crate::gfx::ttf::TtfFont;
use crate::gfx::{Color, Gfx, TexId, VIEW_H, VIEW_W};
use crate::logo;

/// The green of the logo's bar: buttons, bars and sizes.
const GREEN: Color = [0.16, 0.56, 0.09, 1.0];
const GREEN_HI: Color = [0.42, 0.84, 0.22, 1.0];
const STEEL: Color = [0.80, 0.81, 0.84, 1.0];
const DIM: Color = [0.68, 0.76, 0.84, 1.0];
const ERROR: Color = [1.0, 0.45, 0.38, 1.0];
const HINT: Color = [0.56, 0.66, 0.75, 1.0];
/// The Funkin' release this port is based on.
pub const BASED_ON: &str = crate::BASED_ON;

/// What the download holds, for the summary before the licence: (what,
/// roughly how big, what it is and why it's needed). Sizes are measured from
/// the pinned commit (`download::COMMIT`), with the web build's files left
/// out as the download leaves them out.
const CONTENTS: &[(&str, &str, &str)] = &[
    ("Songs", "about 470 MB", "The music for every song, instrumentals and vocals: what you play along to."),
    ("Cutscene videos", "about 150 MB", "The animated cutscenes that play in story mode."),
    ("Characters, stages and menus", "about 180 MB", "All the art (Boyfriend, Girlfriend, opponents, backgrounds, notes, menus), with each week's sound effects."),
    ("Menu music and sounds", "about 20 MB", "The title and menu music, and sounds like scrolling, confirming and missing a note."),
    ("Charts and game data", "about 5 MB", "The notes for every song and difficulty, plus the settings for characters, stages and weeks."),
    ("Fonts", "about 2 MB", "The game's lettering for menus and on-screen text."),
];

/// The last row: everything that comes from Psych Engine's repository (all
/// of `download::PSYCH_FILES`), for Psych mod compatibility. Its size is
/// worked out from that list.
const PSYCH_ROW: (&str, &str) = (
    "From Psych Engine, for Psych mods",
    "Its dialogue box, event icon and note skins (Default, Future, Chip), which Psych mods use.",
);

/// The summary's box, and the height of each row in it.
const SUMMARY_BOX: [f32; 4] = [140.0, 228.0, 1000.0, 312.0];

/// What comes from Psych Engine, in MB.
fn psych_mb() -> f32 {
    download::PSYCH_FILES.iter().map(|f| f.1).sum::<u64>() as f32 / 1e6
}
const SUMMARY_ROW: f32 = 42.0;

/// The licence box: where it is, and its text size.
const LICENSE_BOX: [f32; 4] = [140.0, 278.0, 1000.0, 268.0];
const LICENSE_SIZE: f32 = 17.0;
const LICENSE_LINE: f32 = 22.0;

#[derive(Clone, Copy, PartialEq)]
enum Button {
    Download,
    /// From the summary on to the licence.
    Next,
    Agree,
    Back,
    Quit,
}

enum DlMsg {
    Progress(DownloadProgress),
    Done(Result<PathBuf, String>),
}

enum Phase {
    Choose { error: Option<String> },
    /// What will be downloaded, and why.
    Summary,
    /// Reading the licence before downloading.
    License { text: Option<Result<String, String>>, rx: Option<Receiver<Result<String, String>>>, scroll: f32 },
    Downloading { rx: Receiver<DlMsg>, progress: Option<DownloadProgress>, speed: f32, last: Option<(f32, u64)> },
}

/// What the app should do after a frame.
pub enum SetupAction {
    None,
    /// The game folder is ready at this path.
    Ready(PathBuf),
    Quit,
}

pub struct SetupScreen {
    logo: TexId,
    backdrop: TexId,
    font: Option<TtfFont>,
    bold: Option<TtfFont>,
    phase: Phase,
    mouse: (f32, f32),
    time: f32,
    /// The licence, wrapped to the box (made on first draw).
    license_lines: RefCell<Option<Vec<String>>>,
    /// How far the licence can scroll, in lines (known after wrapping).
    license_max: Cell<f32>,
}

/// A system font by file name: Windows' fonts folder, then common Linux ones.
fn system_ttf(names: &[&str]) -> Option<TtfFont> {
    let mut dirs = vec![std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|| PathBuf::from(r"C:\Windows\Fonts"))];
    for d in ["/usr/share/fonts/truetype/dejavu", "/usr/share/fonts/TTF", "/usr/share/fonts/dejavu", "/usr/share/fonts/truetype/liberation", "/usr/share/fonts/liberation-sans"] {
        dirs.push(PathBuf::from(d));
    }
    dirs.iter().find_map(|dir| names.iter().find_map(|n| TtfFont::load(&dir.join(n)).ok()))
}

/// Markdown to plain lines: no `#` headings, `**` or link brackets.
fn plain_license(md: &str) -> Vec<String> {
    md.lines()
        .map(|l| {
            let l = l.trim_end();
            let l = l.trim_start_matches('#').trim_start();
            l.replace("**", "").replace("__", "").replace("\\", "")
        })
        .collect()
}

fn mb(bytes: u64) -> u64 {
    bytes / 1_000_000
}

impl SetupScreen {
    pub fn new(gfx: &mut Gfx, reason: Option<String>) -> Self {
        let logo = gfx.upload_rgba(logo::LOGO_W, logo::LOGO_H, &logo::render_logo());
        let backdrop = gfx.upload_rgba(320, 180, &logo::render_backdrop(320, 180));
        let error = reason.filter(|r| !r.starts_with("No game assets"));
        Self {
            logo,
            backdrop,
            font: system_ttf(&["segoeui.ttf", "arial.ttf", "tahoma.ttf", "DejaVuSans.ttf", "LiberationSans-Regular.ttf"]),
            bold: system_ttf(&["segoeuib.ttf", "arialbd.ttf", "tahomabd.ttf", "DejaVuSans-Bold.ttf", "LiberationSans-Bold.ttf"]),
            phase: Phase::Choose { error },
            mouse: (-1.0, -1.0),
            time: 0.0,
            license_lines: RefCell::new(None),
            license_max: Cell::new(0.0),
        }
    }

    /// Seconds since the screen opened (for dev scripts).
    pub fn time(&self) -> f32 {
        self.time
    }

    fn buttons(&self) -> Vec<(Button, [f32; 4], String)> {
        let mut out = Vec::new();
        match &self.phase {
            Phase::Choose { .. } => {
                out.push((Button::Download, [VIEW_W / 2.0 - 190.0, 590.0, 380.0, 56.0], "Download the game files".to_owned()));
            }
            Phase::Summary => {
                let y = 592.0;
                out.push((Button::Next, [VIEW_W / 2.0 - 330.0, y, 340.0, 50.0], "Continue".to_owned()));
                out.push((Button::Back, [VIEW_W / 2.0 + 30.0, y, 300.0, 50.0], "Back".to_owned()));
            }
            Phase::License { .. } => {
                let y = 584.0;
                out.push((Button::Agree, [VIEW_W / 2.0 - 330.0, y, 340.0, 52.0], "I agree, download".to_owned()));
                out.push((Button::Back, [VIEW_W / 2.0 + 30.0, y, 300.0, 52.0], "Back".to_owned()));
            }
            Phase::Downloading { .. } => return out,
        }
        out.push((Button::Quit, [VIEW_W - 130.0, VIEW_H - 56.0, 110.0, 38.0], "Quit".to_owned()));
        out
    }

    fn license_ready(&self) -> bool {
        matches!(&self.phase, Phase::License { text: Some(Ok(_)), .. })
    }

    fn hovered(&self) -> Option<Button> {
        let (mx, my) = self.mouse;
        self.buttons().into_iter().find(|(_, r, _)| mx >= r[0] && mx <= r[0] + r[2] && my >= r[1] && my <= r[1] + r[3]).map(|(b, ..)| b)
    }

    pub fn mouse_moved(&mut self, x: f32, y: f32) {
        self.mouse = (x, y);
    }

    pub fn click(&mut self) -> SetupAction {
        match self.hovered() {
            Some(b) => self.press(b),
            None => SetupAction::None,
        }
    }

    /// Mouse wheel: scrolls the licence.
    pub fn wheel(&mut self, lines: f32) {
        self.scroll_license(-lines * 3.0);
    }

    fn scroll_license(&mut self, by: f32) {
        let max = self.license_max.get();
        if let Phase::License { scroll, .. } = &mut self.phase {
            *scroll = (*scroll + by).clamp(0.0, max);
        }
    }

    pub fn key(&mut self, code: KeyCode) -> SetupAction {
        match &self.phase {
            Phase::Choose { .. } => match code {
                KeyCode::Enter | KeyCode::Space | KeyCode::KeyD => self.press(Button::Download),
                KeyCode::Escape => SetupAction::Quit,
                _ => SetupAction::None,
            },
            Phase::Summary => match code {
                KeyCode::Enter | KeyCode::Space => self.press(Button::Next),
                KeyCode::Escape | KeyCode::Backspace => self.press(Button::Back),
                _ => SetupAction::None,
            },
            Phase::License { .. } => {
                let page = (LICENSE_BOX[3] / LICENSE_LINE).floor() - 1.0;
                match code {
                    KeyCode::Enter => return self.press(Button::Agree),
                    KeyCode::Escape | KeyCode::Backspace => return self.press(Button::Back),
                    KeyCode::ArrowDown => self.scroll_license(1.0),
                    KeyCode::ArrowUp => self.scroll_license(-1.0),
                    KeyCode::PageDown | KeyCode::Space => self.scroll_license(page),
                    KeyCode::PageUp => self.scroll_license(-page),
                    KeyCode::End => self.scroll_license(f32::MAX / 2.0),
                    KeyCode::Home => self.scroll_license(-f32::MAX / 2.0),
                    _ => {}
                }
                SetupAction::None
            }
            Phase::Downloading { .. } => SetupAction::None,
        }
    }

    fn press(&mut self, b: Button) -> SetupAction {
        match b {
            Button::Quit => return SetupAction::Quit,
            Button::Download => self.phase = Phase::Summary,
            Button::Next => {
                // Fetch the licence to show; nothing else is downloaded until the player agrees.
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    let _ = tx.send(download::fetch_license().map_err(|e| e.to_string()));
                });
                *self.license_lines.borrow_mut() = None;
                self.phase = Phase::License { text: None, rx: Some(rx), scroll: 0.0 };
            }
            Button::Agree => {
                if self.license_ready() {
                    self.start_download();
                }
            }
            Button::Back => {
                self.phase = match self.phase {
                    Phase::License { .. } => Phase::Summary,
                    _ => Phase::Choose { error: None },
                }
            }
        }
        SetupAction::None
    }

    fn start_download(&mut self) {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            let result = download::download_assets(move |p| {
                let _ = progress_tx.send(DlMsg::Progress(p));
            });
            let _ = tx.send(DlMsg::Done(result.map(|m| m.asset_root).map_err(|e| e.to_string())));
        });
        self.phase = Phase::Downloading { rx, progress: None, speed: 0.0, last: None };
    }

    pub fn update(&mut self, dt: f32) -> SetupAction {
        self.time += dt;
        let now = self.time;
        let mut done = None;
        match &mut self.phase {
            Phase::Choose { .. } | Phase::Summary => {}
            Phase::License { text, rx, .. } => {
                if let Some(r) = rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
                    *text = Some(r);
                    *rx = None;
                }
            }
            Phase::Downloading { rx, progress, speed, last } => {
                while let Ok(m) = rx.try_recv() {
                    match m {
                        DlMsg::Progress(p) => *progress = Some(p),
                        DlMsg::Done(r) => done = Some(r.map_err(|e| format!("The download stopped: {e} Press Download to pick up where it left off."))),
                    }
                }
                // Download speed, smoothed, sampled twice a second.
                if let Some(p) = progress.filter(|p| p.stage == Stage::Downloading) {
                    match *last {
                        Some((t, b)) if now - t >= 0.5 => {
                            let s = p.bytes_done.saturating_sub(b) as f32 / (now - t);
                            *speed = if *speed == 0.0 { s } else { *speed * 0.8 + s * 0.2 };
                            *last = Some((now, p.bytes_done));
                        }
                        None => *last = Some((now, p.bytes_done)),
                        _ => {}
                    }
                }
            }
        }
        match done {
            Some(Ok(path)) => SetupAction::Ready(path),
            Some(Err(e)) => {
                self.phase = Phase::Choose { error: Some(e) };
                SetupAction::None
            }
            None => SetupAction::None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text(&self, gfx: &mut Gfx, bold: bool, s: &str, cx: f32, y: f32, size: f32, color: Color) {
        let Some(f) = (if bold { self.bold.as_ref().or(self.font.as_ref()) } else { self.font.as_ref() }) else { return };
        let w = f.width(gfx, s, size);
        f.draw(gfx, s, cx - w / 2.0, y, size, color);
    }

    fn frame_rect(gfx: &mut Gfx, r: [f32; 4], t: f32, color: Color) {
        gfx.rect(r[0], r[1], r[2], t, color);
        gfx.rect(r[0], r[1] + r[3] - t, r[2], t, color);
        gfx.rect(r[0], r[1], t, r[3], color);
        gfx.rect(r[0] + r[2] - t, r[1], t, r[3], color);
    }

    /// Word-wrap `lines` to `width` pixels.
    fn wrap(&self, gfx: &mut Gfx, lines: &[String], width: f32, size: f32) -> Vec<String> {
        let Some(f) = self.font.as_ref() else { return lines.to_vec() };
        let mut out = Vec::new();
        for line in lines {
            let indent: String = line.chars().take_while(|c| *c == ' ').collect();
            let mut cur = String::new();
            for word in line.split_whitespace() {
                let next = if cur.is_empty() { format!("{indent}{word}") } else { format!("{cur} {word}") };
                if !cur.is_empty() && f.width(gfx, &next, size) > width {
                    out.push(std::mem::take(&mut cur));
                    cur = format!("{indent}{word}");
                } else {
                    cur = next;
                }
            }
            out.push(cur);
        }
        // No runs of blank lines.
        out.dedup_by(|a, b| a.is_empty() && b.is_empty());
        out
    }

    /// A long message, first line only, trimmed to fit.
    fn one_line(e: &str) -> String {
        let first = e.lines().next().unwrap_or("");
        let mut line: String = first.chars().take(130).collect();
        if first.chars().count() > 130 {
            line.push_str("...");
        }
        line
    }

    fn progress_bar(&self, gfx: &mut Gfx, frac: f32, y: f32) {
        let cx = VIEW_W / 2.0;
        let bar = [cx - 360.0, y, 720.0, 30.0];
        gfx.rect(bar[0], bar[1], bar[2], bar[3], [0.02, 0.07, 0.14, 1.0]);
        gfx.rect(bar[0] + 3.0, bar[1] + 3.0, (bar[2] - 6.0) * frac, bar[3] - 6.0, GREEN);
        // A moving sheen on the filled part.
        let sheen = ((self.time * 0.8).fract() * (bar[2] - 6.0) * frac).max(0.0);
        gfx.rect(bar[0] + 3.0 + sheen, bar[1] + 3.0, 24.0f32.min((bar[2] - 6.0) * frac - sheen).max(0.0), bar[3] - 6.0, [0.85, 1.0, 0.70, 0.35]);
        Self::frame_rect(gfx, bar, 2.0, [0.0, 0.0, 0.0, 0.7]);
    }

    pub fn draw(&self, gfx: &mut Gfx) {
        gfx.begin([0.01, 0.05, 0.15, 1.0]);
        gfx.image(self.backdrop, [0.0, 0.0, 320.0, 180.0], 0.0, 0.0, VIEW_W, VIEW_H, [1.0; 4]);

        // Logo, gently bobbing in after launch; small while the licence is up.
        let k = (self.time / 0.6).min(1.0);
        let ease = 1.0 - (1.0 - k).powi(3);
        let s = if matches!(self.phase, Phase::License { .. } | Phase::Summary) { 0.33 } else { 0.8 };
        let (lw, lh) = (logo::LOGO_W as f32 * s, logo::LOGO_H as f32 * s);
        let bob = (self.time * 1.6).sin() * 4.0 * s;
        gfx.image(self.logo, [0.0, 0.0, logo::LOGO_W as f32, logo::LOGO_H as f32], (VIEW_W - lw) / 2.0, 6.0 - 30.0 * (1.0 - ease) + bob, lw, lh, [1.0, 1.0, 1.0, ease]);

        let cx = VIEW_W / 2.0;
        // Credit line, on every phase of the screen.
        if let Some(f) = self.font.as_ref() {
            let credit = format!("Based on Funkin' v{BASED_ON}, the open-source game by The Funkin' Crew");
            f.draw(gfx, &credit, 20.0, VIEW_H - 44.0, 16.0, HINT);
        }
        match &self.phase {
            Phase::Choose { error } => {
                self.text(gfx, true, "Let's set up your game", cx, 392.0, 34.0, STEEL);
                self.text(gfx, false, "RM Engine doesn't come with Friday Night Funkin's art, music and sounds.", cx, 440.0, 20.0, DIM);
                self.text(
                    gfx,
                    false,
                    &format!("Download them from The Funkin' Crew's public repository (about {} MB).", download::APPROX_MB),
                    cx,
                    468.0,
                    20.0,
                    DIM,
                );
                if let Some(e) = error {
                    self.text(gfx, false, &Self::one_line(e), cx, 545.0, 18.0, ERROR);
                }
                self.draw_buttons(gfx);
                self.text(gfx, false, "Enter: download    Esc: quit", cx, 660.0, 16.0, HINT);
            }
            Phase::Summary => {
                self.text(gfx, true, "What gets downloaded", cx, 160.0, 30.0, STEEL);
                self.text(
                    gfx,
                    false,
                    &format!("About {} MB in all, from The Funkin' Crew's and Psych Engine's public GitHub repositories:", download::APPROX_MB),
                    cx,
                    198.0,
                    18.0,
                    DIM,
                );
                let b = SUMMARY_BOX;
                gfx.rect(b[0], b[1], b[2], b[3], [0.0, 0.03, 0.08, 0.80]);
                Self::frame_rect(gfx, b, 2.0, [0.0, 0.0, 0.0, 0.8]);
                if let (Some(font), Some(bold)) = (self.font.as_ref(), self.bold.as_ref().or(self.font.as_ref())) {
                    let (left, right) = (b[0] + 24.0, b[0] + b[2] - 24.0);
                    let psych_size = format!("about {:.1} MB", psych_mb());
                    let rows = CONTENTS.iter().copied().chain([(PSYCH_ROW.0, psych_size.as_str(), PSYCH_ROW.1)]);
                    for (i, (what, size, why)) in rows.enumerate() {
                        let y = b[1] + 10.0 + i as f32 * SUMMARY_ROW;
                        bold.draw(gfx, what, left, y, 18.0, [0.92, 0.90, 0.88, 1.0]);
                        let w = font.width(gfx, size, 16.0);
                        font.draw(gfx, size, right - w, y + 1.0, 16.0, GREEN_HI);
                        font.draw(gfx, why, left, y + 20.0, 15.0, DIM);
                    }
                }
                self.text(
                    gfx,
                    false,
                    "Why download? These files belong to The Funkin' Crew, so RM Engine can't come with them. They're checked as they arrive,",
                    cx,
                    547.0,
                    15.0,
                    HINT,
                );
                self.text(
                    gfx,
                    false,
                    "then converted into a folder called game, next to RM Engine. No programs are downloaded and no account is needed.",
                    cx,
                    566.0,
                    15.0,
                    HINT,
                );
                self.draw_buttons(gfx);
                self.text(gfx, false, "Enter: continue to the licence    Esc: back", cx, 650.0, 16.0, HINT);
            }
            Phase::License { text, scroll, .. } => {
                self.text(gfx, true, "Before you download", cx, 176.0, 30.0, STEEL);
                self.text(
                    gfx,
                    false,
                    &format!(
                        "The files come from The Funkin' Crew's public repository, github.com/{} (v{}, about {} MB).",
                        download::REPO,
                        download::ASSETS_VERSION,
                        download::APPROX_MB
                    ),
                    cx,
                    218.0,
                    18.0,
                    DIM,
                );
                self.text(gfx, false, "They belong to The Funkin' Crew. Downloading them means you agree to their licence:", cx, 244.0, 18.0, DIM);
                self.text(
                    gfx,
                    false,
                    &format!("Psych Engine's dialogue box comes too, from github.com/{} (Apache 2.0).", download::PSYCH_REPO),
                    cx,
                    552.0,
                    15.0,
                    HINT,
                );
                let b = LICENSE_BOX;
                gfx.rect(b[0], b[1], b[2], b[3], [0.0, 0.03, 0.08, 0.80]);
                Self::frame_rect(gfx, b, 2.0, [0.0, 0.0, 0.0, 0.8]);
                match text {
                    None => self.text(gfx, false, "Getting the licence from GitHub...", cx, b[1] + b[3] / 2.0 - 12.0, 18.0, DIM),
                    Some(Err(e)) => {
                        self.text(gfx, false, "Couldn't get the licence, so nothing can be downloaded:", cx, b[1] + b[3] / 2.0 - 28.0, 18.0, ERROR);
                        self.text(gfx, false, &Self::one_line(e), cx, b[1] + b[3] / 2.0, 16.0, ERROR);
                    }
                    Some(Ok(md)) => {
                        let pad = 18.0;
                        if self.license_lines.borrow().is_none() {
                            let lines = self.wrap(gfx, &plain_license(md), b[2] - pad * 2.0 - 16.0, LICENSE_SIZE);
                            *self.license_lines.borrow_mut() = Some(lines);
                        }
                        let lines = self.license_lines.borrow();
                        let lines = lines.as_deref().unwrap_or(&[]);
                        let visible = ((b[3] - pad) / LICENSE_LINE).floor().max(1.0);
                        let max = (lines.len() as f32 - visible).max(0.0);
                        self.license_max.set(max);
                        let first = scroll.min(max).round() as usize;
                        if let Some(f) = self.font.as_ref() {
                            for (i, line) in lines.iter().skip(first).take(visible as usize).enumerate() {
                                f.draw(gfx, line, b[0] + pad, b[1] + pad / 2.0 + i as f32 * LICENSE_LINE, LICENSE_SIZE, [0.86, 0.84, 0.82, 1.0]);
                            }
                        }
                        // Scroll bar.
                        if max > 0.0 {
                            let track = [b[0] + b[2] - 14.0, b[1] + 8.0, 6.0, b[3] - 16.0];
                            gfx.rect(track[0], track[1], track[2], track[3], [0.07, 0.20, 0.33, 1.0]);
                            let h = (track[3] * visible / lines.len() as f32).max(24.0);
                            let y = track[1] + (track[3] - h) * (first as f32 / max);
                            gfx.rect(track[0], y, track[2], h, GREEN);
                        }
                    }
                }
                self.draw_buttons(gfx);
                self.text(gfx, false, "Scroll: wheel or arrow keys    Enter: agree and download    Esc: back", cx, 646.0, 16.0, HINT);
            }
            Phase::Downloading { progress, speed, .. } => {
                let converting = progress.is_some_and(|p| p.stage == Stage::Converting);
                self.text(gfx, true, if converting { "Setting up the game" } else { "Downloading the game files" }, cx, 392.0, 34.0, STEEL);
                self.text(gfx, false, &format!("From github.com/{} (Funkin' v{})", download::REPO, download::ASSETS_VERSION), cx, 440.0, 19.0, DIM);
                let note = if converting {
                    "The files are being converted into the game folder next to RM Engine. Almost there."
                } else {
                    "You can close RM Engine at any time: next time, the download picks up where it stopped."
                };
                self.text(gfx, false, note, cx, 468.0, 20.0, DIM);
                let frac = match progress {
                    Some(p) if p.stage == Stage::Downloading => p.bytes_done as f32 / p.bytes_total.max(1) as f32,
                    Some(p) if p.stage == Stage::Converting => p.files_done as f32 / p.files_total.max(1) as f32,
                    _ => 0.0,
                };
                self.progress_bar(gfx, frac.clamp(0.0, 1.0), 530.0);
                let detail = match progress {
                    None => "Starting...".to_owned(),
                    Some(p) => match p.stage {
                        Stage::Listing => "Getting the file list...".to_owned(),
                        Stage::Downloading => {
                            let mut s = format!("{:.0}%   {} / {} MB   {} / {} files", frac * 100.0, mb(p.bytes_done), mb(p.bytes_total), p.files_done, p.files_total);
                            if *speed > 1.0 {
                                let left = p.bytes_total.saturating_sub(p.bytes_done) as f32 / speed;
                                let eta = if left >= 90.0 { format!("about {:.0} min left", (left / 60.0).ceil()) } else { "less than 2 min left".to_owned() };
                                s.push_str(&format!("   {:.1} MB/s   {eta}", speed / 1e6));
                            }
                            s
                        }
                        Stage::Converting => format!("{:.0}%   {} / {} files", frac * 100.0, p.files_done, p.files_total),
                    },
                };
                self.text(gfx, false, &detail, cx, 574.0, 19.0, STEEL);
            }
        }
    }

    fn draw_buttons(&self, gfx: &mut Gfx) {
        let hover = self.hovered();
        let primary_button = match &self.phase {
            Phase::Summary => Button::Next,
            Phase::License { .. } => Button::Agree,
            _ => Button::Download,
        };
        for (b, r, label) in self.buttons() {
            let primary = b == primary_button;
            let disabled = b == Button::Agree && !self.license_ready();
            let hot = hover == Some(b) && !disabled;
            let fill = match (primary, hot, disabled) {
                (_, _, true) => [0.10, 0.22, 0.14, 1.0],
                (true, true, _) => [0.24, 0.68, 0.14, 1.0],
                (true, false, _) => GREEN,
                (false, true, _) => [0.13, 0.32, 0.48, 1.0],
                (false, false, _) => [0.07, 0.20, 0.33, 1.0],
            };
            gfx.rect(r[0], r[1], r[2], r[3], fill);
            Self::frame_rect(gfx, r, 2.0, [0.0, 0.0, 0.0, 0.6]);
            let size = if b == Button::Quit { 18.0 } else { 22.0 };
            let ty = r[1] + (r[3] - size * 1.33) / 2.0;
            let color = match (primary, disabled) {
                (_, true) => [0.50, 0.62, 0.52, 1.0],
                (true, false) => [1.0, 0.97, 0.93, 1.0],
                (false, false) => STEEL,
            };
            self.text(gfx, true, &label, r[0] + r[2] / 2.0, ty, size, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::plain_license;

    #[test]
    fn license_markdown_to_plain() {
        let lines = plain_license("# Title\r\n\r\n**Bold** text\\_here\n## Sub");
        assert_eq!(lines, vec!["Title", "", "Bold text_here", "Sub"]);
    }
}
