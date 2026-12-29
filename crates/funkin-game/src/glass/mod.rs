//! Glass: the aero glass UI kit the RM Engine editors share.
//!
//! Immediate mode: widgets handle input and draw straight away, in order.
//! Overlays (open dropdowns and menus, tooltips) are drawn last by
//! [`Glass::finish`]. Surfaces (panels, buttons, fields) are textures built
//! once per style, corner radius and height at the window's own resolution,
//! so edges and text stay sharp at any window size.
#![allow(dead_code)]

pub mod icons;
pub mod sound;

pub use sound::{EditorMusic, UiSound};

use std::collections::{HashMap, HashSet};

use winit::keyboard::KeyCode;

use crate::gfx::ttf::TtfFont;
use crate::gfx::{Color, Gfx, MaskOp, TexId};
pub use icons::Icon;

pub const fn rgba(c: u32, a: f32) -> Color {
    [((c >> 16) & 0xFF) as f32 / 255.0, ((c >> 8) & 0xFF) as f32 / 255.0, (c & 0xFF) as f32 / 255.0, a]
}

pub const TEXT: Color = rgba(0xf4f8ff, 1.0);
pub const DIM: Color = rgba(0xb9c8dd, 1.0);
pub const ACCENT: Color = rgba(0x4fb3ff, 1.0);
pub const ACCENT2: Color = rgba(0xff4fa3, 1.0);
pub const EDGE_DIM: Color = [1.0, 1.0, 1.0, 0.18];
pub const WHITE: Color = [1.0, 1.0, 1.0, 1.0];
pub const OK: Color = rgba(0x9dffa8, 1.0);

/// Body text size.
pub const FONT: f32 = 12.0;
pub const SMALL: f32 = 10.5;

pub fn inside(r: [f32; 4], p: (f32, f32)) -> bool {
    p.0 >= r[0] && p.0 < r[0] + r[2] && p.1 >= r[1] && p.1 < r[1] + r[3]
}

/// What a surface looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surf {
    /// Plain opaque white (mask shapes, tinted fills).
    Solid,
    Panel,
    Button,
    ButtonHot,
    ButtonDown,
    Primary,
    Pink,
    Close,
    Chip,
    ChipOn,
    Field,
    FieldFocus,
    Tip,
    Seg,
    SegOn,
    SegForce,
    SegOff,
    Round,
    Track,
    Tab,
    Item,
    ItemOn,
    EventPill,
    CamPill,
    Badge,
    BadgeBlue,
    Menu,
    Thumb,
    ThumbHot,
    Hover,
}

struct Spec {
    /// Gradient stops top to bottom: (position, colour).
    stops: Vec<(f32, Color)>,
    border: Color,
    /// The 1 px line just inside the top edge.
    highlight: Color,
}

/// `over` alpha-composites `top` over `bottom` (straight alpha).
fn over(top: Color, bottom: Color) -> Color {
    let a = top[3] + bottom[3] * (1.0 - top[3]);
    if a <= 0.0 {
        return [0.0; 4];
    }
    let c = |i: usize| (top[i] * top[3] + bottom[i] * bottom[3] * (1.0 - top[3])) / a;
    [c(0), c(1), c(2), a]
}

/// A vertical gradient of white `alphas` laid over `base`.
fn glossy(base: Color, alphas: &[(f32, f32)]) -> Vec<(f32, Color)> {
    alphas.iter().map(|&(p, a)| (p, over([1.0, 1.0, 1.0, a], base))).collect()
}

fn hex(stops: &[(f32, u32)]) -> Vec<(f32, Color)> {
    stops.iter().map(|&(p, c)| (p, rgba(c, 1.0))).collect()
}

fn spec(s: Surf) -> Spec {
    let none = [0.0; 4];
    let edge = [1.0, 1.0, 1.0, 0.45];
    let aero = |base: Color| glossy(base, &[(0.0, 0.28), (0.5, 0.08), (0.51, 0.03), (1.0, 0.12)]);
    match s {
        Surf::Solid => Spec { stops: vec![(0.0, WHITE), (1.0, WHITE)], border: none, highlight: none },
        Surf::Panel => Spec {
            stops: glossy([0.92, 0.96, 1.0, 0.16], &[(0.0, 0.22), (0.48, 0.06), (0.52, 0.02), (1.0, 0.08)]),
            border: edge,
            highlight: [1.0, 1.0, 1.0, 0.55],
        },
        Surf::Menu => Spec { stops: vec![(0.0, rgba(0x2a3150, 0.96)), (1.0, rgba(0x1c2140, 0.96))], border: edge, highlight: [1.0, 1.0, 1.0, 0.25] },
        Surf::Button => Spec { stops: aero([1.0, 1.0, 1.0, 0.0]), border: EDGE_DIM, highlight: [1.0, 1.0, 1.0, 0.5] },
        Surf::ButtonHot => Spec { stops: aero([0.55, 0.8, 1.0, 0.12]), border: edge, highlight: [1.0, 1.0, 1.0, 0.6] },
        Surf::ButtonDown => Spec { stops: glossy([0.3, 0.6, 0.9, 0.3], &[(0.0, 0.05), (1.0, 0.15)]), border: edge, highlight: none },
        Surf::Primary => Spec { stops: hex(&[(0.0, 0x8fd3ff), (0.5, 0x2f8fe0), (0.51, 0x1f74c4), (1.0, 0x3aa3f0)]), border: rgba(0xbfe6ff, 1.0), highlight: [1.0, 1.0, 1.0, 0.45] },
        Surf::Pink => Spec { stops: hex(&[(0.0, 0xff9ccf), (0.5, 0xe2368d), (0.51, 0xc4206f), (1.0, 0xef57a6)]), border: rgba(0xffd0e8, 1.0), highlight: [1.0, 1.0, 1.0, 0.45] },
        Surf::Close => Spec { stops: hex(&[(0.0, 0xf0a49a), (0.5, 0xd2412f), (0.51, 0xb52b1a), (1.0, 0xe0644f)]), border: rgba(0xffd6cf, 1.0), highlight: [1.0, 1.0, 1.0, 0.35] },
        Surf::Chip => Spec { stops: vec![(0.0, [1.0, 1.0, 1.0, 0.06]), (1.0, [1.0, 1.0, 1.0, 0.06])], border: EDGE_DIM, highlight: none },
        Surf::ChipOn | Surf::SegOn => Spec { stops: hex(&[(0.0, 0x8fd3ff), (1.0, 0x2f8fe0)]), border: rgba(0xcfeeff, 1.0), highlight: [1.0, 1.0, 1.0, 0.35] },
        Surf::SegForce => Spec { stops: hex(&[(0.0, 0x9cffaf), (1.0, 0x25a843)]), border: rgba(0xd8ffe0, 1.0), highlight: [1.0, 1.0, 1.0, 0.35] },
        Surf::SegOff => Spec { stops: hex(&[(0.0, 0xff9c9c), (1.0, 0xd23b3b)]), border: rgba(0xffd6d6, 1.0), highlight: [1.0, 1.0, 1.0, 0.35] },
        Surf::Seg => Spec { stops: vec![(0.0, [1.0, 1.0, 1.0, 0.03]), (1.0, [1.0, 1.0, 1.0, 0.03])], border: EDGE_DIM, highlight: none },
        Surf::Field => Spec { stops: vec![(0.0, rgba(0x081020, 0.45)), (1.0, rgba(0x081020, 0.45))], border: EDGE_DIM, highlight: none },
        Surf::FieldFocus => Spec { stops: vec![(0.0, rgba(0x081020, 0.55)), (1.0, rgba(0x081020, 0.55))], border: ACCENT, highlight: none },
        Surf::Tip => Spec { stops: vec![(0.0, rgba(0xff4fa3, 0.35)), (1.0, rgba(0xff4fa3, 0.12))], border: rgba(0xffb4dc, 0.6), highlight: none },
        Surf::Round => Spec { stops: hex(&[(0.0, 0xbfe7ff), (0.55, 0x2f8fe0), (1.0, 0x185ea8)]), border: rgba(0xcfeeff, 1.0), highlight: [1.0, 1.0, 1.0, 0.6] },
        Surf::Track => Spec { stops: vec![(0.0, rgba(0x081020, 0.45)), (1.0, rgba(0x081020, 0.45))], border: EDGE_DIM, highlight: none },
        Surf::Tab => Spec { stops: vec![(0.0, [1.0, 1.0, 1.0, 0.12]), (1.0, [1.0, 1.0, 1.0, 0.12])], border: EDGE_DIM, highlight: none },
        Surf::Item => Spec { stops: vec![(0.0, [1.0, 1.0, 1.0, 0.05]), (1.0, [1.0, 1.0, 1.0, 0.05])], border: EDGE_DIM, highlight: none },
        Surf::ItemOn => Spec { stops: vec![(0.0, rgba(0x4fb3ff, 0.2)), (1.0, rgba(0x4fb3ff, 0.2))], border: ACCENT, highlight: none },
        Surf::Hover => Spec { stops: vec![(0.0, [1.0, 1.0, 1.0, 0.08]), (1.0, [1.0, 1.0, 1.0, 0.08])], border: EDGE_DIM, highlight: none },
        Surf::EventPill => Spec { stops: hex(&[(0.0, 0xffd36b), (1.0, 0xf0a020)]), border: rgba(0xfff4c8, 1.0), highlight: none },
        Surf::CamPill => Spec { stops: hex(&[(0.0, 0x9fe0ff), (1.0, 0x2f9be0)]), border: rgba(0xe0f6ff, 1.0), highlight: none },
        Surf::Badge => Spec { stops: vec![(0.0, rgba(0xff4fa3, 0.3)), (1.0, rgba(0xff4fa3, 0.3))], border: rgba(0xffb4dc, 0.6), highlight: none },
        Surf::BadgeBlue => Spec { stops: vec![(0.0, rgba(0x4fb3ff, 0.3)), (1.0, rgba(0x4fb3ff, 0.3))], border: rgba(0xbfe6ff, 1.0), highlight: none },
        Surf::Thumb => Spec { stops: glossy([1.0, 1.0, 1.0, 0.30], &[(0.0, 0.25), (1.0, 0.05)]), border: [1.0, 1.0, 1.0, 0.25], highlight: none },
        Surf::ThumbHot => Spec { stops: vec![(0.0, rgba(0x8fd3ff, 0.85)), (1.0, rgba(0x4fb3ff, 0.85))], border: [1.0, 1.0, 1.0, 0.4], highlight: none },
    }
}

fn sample(stops: &[(f32, Color)], t: f32) -> Color {
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        if t <= b.0 {
            let f = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 1.0 };
            return [0, 1, 2, 3].map(|i| a.1[i] + (b.1[i] - a.1[i]) * f);
        }
    }
    stops[stops.len() - 1].1
}

/// Signed distance to a `w`×`h` box with corner radius `r`, from pixel `(x, y)`.
fn sdf(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let (qx, qy) = ((x - w / 2.0).abs() - (w / 2.0 - r), (y - h / 2.0).abs() - (h / 2.0 - r));
    let (mx, my) = (qx.max(0.0), qy.max(0.0));
    (mx * mx + my * my).sqrt() + qx.max(qy).min(0.0) - r
}

/// A surface texture: `2r + 2` px wide (3-sliced across), `h` px high.
fn build_surface(s: &Spec, rpx: u32, hpx: u32, k: f32) -> (u32, u32, Vec<u8>) {
    let w = rpx * 2 + 2;
    let h = hpx.max(1);
    let r = (rpx as f32).min(h as f32 / 2.0);
    let b = if s.border[3] > 0.0 { k.round().max(1.0) } else { 0.0 };
    let hl_px = k.round().max(1.0);
    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let mut fill = sample(&s.stops, (y as f32 + 0.5) / h as f32);
        if s.highlight[3] > 0.0 && (y as f32) >= b && (y as f32) < b + hl_px {
            fill = over(s.highlight, fill);
        }
        for x in 0..w {
            let d = sdf(x as f32 + 0.5, y as f32 + 0.5, w as f32, h as f32, r);
            let outer = (0.5 - d).clamp(0.0, 1.0);
            let inner = (0.5 - (d + b)).clamp(0.0, 1.0);
            let af = fill[3] * inner;
            let ab = s.border[3] * (outer - inner);
            let a = af + ab;
            let i = ((y * w + x) * 4) as usize;
            if a > 0.0 {
                for c in 0..3 {
                    out[i + c] = (((fill[c] * af + s.border[c] * ab) / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
                out[i + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    (w, h, out)
}

/// A soft glow: an `n`×`n` texture fading out over `blur` px from a rounded square.
fn build_glow(n: u32, blur: f32) -> Vec<u8> {
    let mut out = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let d = sdf(x as f32 + 0.5, y as f32 + 0.5, n as f32, n as f32, blur * 1.2) + blur;
            let a = (1.0 - (d / blur).clamp(0.0, 1.0)).powf(2.0);
            let i = ((y * n + x) * 4) as usize;
            out[i..i + 4].copy_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
    }
    out
}

fn build_disc(n: u32) -> Vec<u8> {
    let mut out = vec![0u8; (n * n * 4) as usize];
    let c = n as f32 / 2.0;
    for y in 0..n {
        for x in 0..n {
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt() - (c - 1.0);
            let a = (0.5 - d).clamp(0.0, 1.0);
            let i = ((y * n + x) * 4) as usize;
            out[i..i + 4].copy_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
        }
    }
    out
}

/// A system UI font: Segoe UI on Windows, a common sans on Linux.
fn load_font(bold: bool) -> Option<TtfFont> {
    let mut c: Vec<std::path::PathBuf> = vec![];
    if let Some(w) = std::env::var_os("WINDIR") {
        let f = std::path::PathBuf::from(w).join("Fonts");
        for n in if bold { ["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"] } else { ["segoeui.ttf", "arial.ttf", "tahoma.ttf"] } {
            c.push(f.join(n));
        }
    }
    let linux: &[&str] = if bold {
        &[
            "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
            "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ]
    };
    c.extend(linux.iter().map(std::path::PathBuf::from));
    c.into_iter().filter(|p| p.is_file()).find_map(|p| TtfFont::load(&p).ok())
}

/// One frame's input, fed by the app's window events.
#[derive(Debug, Default)]
pub struct Input {
    pub mouse: (f32, f32),
    pub down: [bool; 3],
    pub pressed: [bool; 3],
    pub released: [bool; 3],
    pub double: bool,
    pub wheel: f32,
    /// Keys pressed this frame (repeats included).
    pub keys: Vec<KeyCode>,
    pub text: String,
    pub held: HashSet<KeyCode>,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    last_click: Option<(std::time::Instant, (f32, f32))>,
}

impl Input {
    pub fn key(&self, k: KeyCode) -> bool {
        self.keys.contains(&k)
    }

    pub fn on_key(&mut self, code: KeyCode, pressed: bool, text: Option<&str>) {
        if pressed {
            self.keys.push(code);
            self.held.insert(code);
            if let Some(t) = text {
                self.text.extend(t.chars().filter(|c| !c.is_control()));
            }
        } else {
            self.held.remove(&code);
        }
        self.ctrl = self.held.contains(&KeyCode::ControlLeft) || self.held.contains(&KeyCode::ControlRight);
        self.shift = self.held.contains(&KeyCode::ShiftLeft) || self.held.contains(&KeyCode::ShiftRight);
        self.alt = self.held.contains(&KeyCode::AltLeft) || self.held.contains(&KeyCode::AltRight);
    }

    pub fn on_button(&mut self, b: usize, pressed: bool) {
        let b = b.min(2);
        if pressed {
            self.down[b] = true;
            self.pressed[b] = true;
            if b == 0 {
                let now = std::time::Instant::now();
                self.double = self.last_click.is_some_and(|(t, p)| now.duration_since(t).as_secs_f32() < 0.35 && (p.0 - self.mouse.0).abs() < 5.0 && (p.1 - self.mouse.1).abs() < 5.0);
                self.last_click = Some((now, self.mouse));
            }
        } else {
            self.down[b] = false;
            self.released[b] = true;
        }
    }

    pub fn focus_lost(&mut self) {
        self.held.clear();
        self.down = [false; 3];
        self.ctrl = false;
        self.shift = false;
        self.alt = false;
    }

    fn next_frame(&mut self) {
        self.pressed = [false; 3];
        self.released = [false; 3];
        self.double = false;
        self.wheel = 0.0;
        self.keys.clear();
        self.text.clear();
    }
}

#[derive(Debug, Clone)]
pub struct MenuItem {
    pub label: String,
    pub hint: String,
    pub checked: Option<bool>,
    pub enabled: bool,
    /// A line above this item.
    pub sep: bool,
}

impl MenuItem {
    pub fn new(label: &str) -> Self {
        Self { label: label.into(), hint: String::new(), checked: None, enabled: true, sep: false }
    }
    pub fn hint(mut self, h: &str) -> Self {
        self.hint = h.into();
        self
    }
    pub fn checked(mut self, c: bool) -> Self {
        self.checked = Some(c);
        self
    }
    pub fn enabled(mut self, e: bool) -> Self {
        self.enabled = e;
        self
    }
    pub fn sep(mut self) -> Self {
        self.sep = true;
        self
    }
}

struct Overlay {
    id: u64,
    rect: [f32; 4],
    items: Vec<MenuItem>,
    sel: Option<usize>,
    row: f32,
    scroll: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Normal,
    Primary,
    Pink,
    Close,
    /// Flat until hovered (menu bar items).
    Flat,
}

fn hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn fmt_num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    }
}

pub struct Glass {
    pub input: Input,
    font: Option<TtfFont>,
    bold: Option<TtfFont>,
    /// Window px per canvas unit.
    pub k: f32,
    surfaces: HashMap<(Surf, u32, u32), (TexId, f32, f32)>,
    white: TexId,
    disc: TexId,
    glow: TexId,
    /// Icons rasterized smooth, by icon and device-pixel size.
    icon_cache: std::cell::RefCell<HashMap<(Icon, u32), TexId>>,
    /// Widgets react to the mouse (false under a modal or open overlay).
    live: bool,
    clip: Vec<[f32; 4]>,
    /// A widget took this frame's click.
    pub taken: bool,
    /// A widget took this frame's wheel.
    pub wheel_taken: bool,
    focus: Option<u64>,
    focus_rect: [f32; 4],
    edit: String,
    edit_fresh: bool,
    blur: bool,
    caret_t: f32,
    overlay: Option<Overlay>,
    overlay_rect: Option<[f32; 4]>,
    picked: Option<(u64, usize)>,
    swallow: bool,
    tip: Option<(String, [f32; 4])>,
    tip_id: u64,
    tip_t: f32,
    scrolls: HashMap<u64, f32>,
    scroll_stack: Vec<(u64, [f32; 4], f32)>,
    drag_thumb: Option<(u64, f32, f32)>,
    drag_slider: Option<u64>,
    pub cursor: winit::window::CursorIcon,
    pub time: f32,
    /// UI sounds this frame asked for; the editor plays them.
    sounds: Vec<UiSound>,
    modal_now: bool,
    modal_was: bool,
}

impl Glass {
    pub fn new(gfx: &mut Gfx) -> Self {
        let (disc, glow) = gfx.with_scope(0, |g| (g.upload_rgba(64, 64, &build_disc(64)), g.upload_rgba(64, 64, &build_glow(64, 24.0))));
        Self {
            input: Input::default(),
            font: load_font(false),
            bold: load_font(true),
            k: 1.0,
            surfaces: HashMap::new(),
            white: gfx.white(),
            disc,
            glow,
            icon_cache: Default::default(),
            live: true,
            clip: vec![],
            taken: false,
            wheel_taken: false,
            focus: None,
            focus_rect: [0.0; 4],
            edit: String::new(),
            edit_fresh: false,
            blur: false,
            caret_t: 0.0,
            overlay: None,
            overlay_rect: None,
            picked: None,
            swallow: false,
            tip: None,
            tip_id: 0,
            tip_t: 0.0,
            scrolls: HashMap::new(),
            scroll_stack: vec![],
            drag_thumb: None,
            drag_slider: None,
            cursor: winit::window::CursorIcon::Default,
            time: 0.0,
            sounds: vec![],
            modal_now: false,
            modal_was: false,
        }
    }

    /// Start a frame: `k` from [`Gfx::canvas_scale`].
    pub fn begin(&mut self, gfx: &Gfx, dt: f32) {
        self.k = gfx.canvas_scale();
        self.time += dt;
        self.modal_was = self.modal_now;
        self.modal_now = false;
        self.caret_t += dt;
        self.taken = false;
        self.wheel_taken = false;
        self.live = true;
        self.cursor = winit::window::CursorIcon::Default;
        self.tip = None;
        let m = self.input.mouse;
        // A click outside an open overlay closes it and does nothing else.
        self.swallow = self.overlay.is_some() && self.input.pressed.iter().any(|&p| p) && !self.overlay_rect.is_some_and(|r| inside(r, m));
        if self.swallow {
            self.overlay = None;
            self.overlay_rect = None;
        }
        // Clicking away from a text field commits it.
        self.blur = self.focus.is_some() && self.input.pressed[0] && !inside(self.focus_rect, m);
        if !self.input.down[0] {
            self.drag_thumb = None;
            self.drag_slider = None;
        }
    }

    /// Whether the mouse may act on widgets drawn from now on.
    pub fn set_live(&mut self, live: bool) {
        self.live = live;
    }

    pub fn is_live(&self) -> bool {
        self.live
    }

    /// A text field has the keyboard.
    pub fn typing(&self) -> bool {
        self.focus.is_some()
    }

    pub fn overlay_open(&self) -> bool {
        self.overlay.is_some()
    }

    pub fn close_overlay(&mut self) {
        self.overlay = None;
        self.overlay_rect = None;
    }

    pub fn white(&self) -> TexId {
        self.white
    }

    // ------------------------------------------------------------------
    // Hit testing
    // ------------------------------------------------------------------

    fn blocked(&self) -> bool {
        let m = self.input.mouse;
        !self.live || self.swallow || self.overlay_rect.is_some_and(|r| inside(r, m)) || self.clip.last().is_some_and(|c| !inside(*c, m))
    }

    /// The mouse is over `r` and nothing is in the way.
    pub fn hot(&self, r: [f32; 4]) -> bool {
        !self.blocked() && inside(r, self.input.mouse)
    }

    /// `r` was clicked (left button pressed on it).
    pub fn clicked(&mut self, r: [f32; 4]) -> bool {
        if !self.taken && self.hot(r) && self.input.pressed[0] {
            self.taken = true;
            return true;
        }
        false
    }

    pub fn right_clicked(&mut self, r: [f32; 4]) -> bool {
        if !self.taken && self.hot(r) && self.input.pressed[1] {
            self.taken = true;
            return true;
        }
        false
    }

    /// The wheel over `r`, if nothing took it.
    pub fn wheel_over(&mut self, r: [f32; 4]) -> f32 {
        if self.wheel_taken || self.input.wheel == 0.0 || !self.hot(r) {
            return 0.0;
        }
        self.wheel_taken = true;
        self.input.wheel
    }

    pub fn tooltip(&mut self, id: &str, r: [f32; 4], text: &str) {
        if self.hot(r) && !self.input.down[0] {
            let h = hash(id);
            if self.tip_id != h {
                self.tip_id = h;
                self.tip_t = 0.0;
            }
            self.tip = Some((text.to_owned(), r));
        }
    }

    // ------------------------------------------------------------------
    // Drawing primitives
    // ------------------------------------------------------------------

    pub fn rect(&self, gfx: &mut Gfx, r: [f32; 4], c: Color) {
        gfx.rect(r[0], r[1], r[2], r[3], c);
    }

    /// A surface of style `s` filling `r` with corner radius `radius`.
    pub fn surface(&mut self, gfx: &mut Gfx, s: Surf, r: [f32; 4], radius: f32) {
        self.surface_tinted(gfx, s, r, radius, WHITE);
    }

    pub fn surface_tinted(&mut self, gfx: &mut Gfx, s: Surf, r: [f32; 4], radius: f32, tint: Color) {
        if r[2] <= 0.0 || r[3] <= 0.0 {
            return;
        }
        let k = self.k;
        let radius = radius.min(r[2] / 2.0).min(r[3] / 2.0);
        let rpx = (radius * k).round().max(0.0) as u32;
        let hpx = (r[3] * k).round().max(1.0) as u32;
        let key = (s, rpx, hpx);
        let (tex, tw, th) = match self.surfaces.get(&key) {
            Some(t) => *t,
            None => {
                let (w, h, px) = build_surface(&spec(s), rpx, hpx, k);
                let t = gfx.with_scope(0, |g| g.upload_rgba(w, h, &px));
                self.surfaces.insert(key, (t, w as f32, h as f32));
                (t, w as f32, h as f32)
            }
        };
        let rc = rpx as f32 / k;
        let side = rc.min(r[2] / 2.0);
        let sw = rpx as f32;
        gfx.image(tex, [0.0, 0.0, sw, th], r[0], r[1], side, r[3], tint);
        gfx.image(tex, [sw + 0.5, 0.0, 1.0, th], r[0] + side, r[1], r[2] - side * 2.0, r[3], tint);
        gfx.image(tex, [tw - sw, 0.0, sw, th], r[0] + r[2] - side, r[1], side, r[3], tint);
    }

    /// A soft glow around `r`.
    pub fn glow(&self, gfx: &mut Gfx, r: [f32; 4], spread: f32, c: Color) {
        self.glow_inner(gfx, r, spread, c, true);
    }

    /// A glow around `r` that leaves the inside clear.
    pub fn glow_ring(&self, gfx: &mut Gfx, r: [f32; 4], spread: f32, c: Color) {
        self.glow_inner(gfx, r, spread, c, false);
    }

    fn glow_inner(&self, gfx: &mut Gfx, r: [f32; 4], spread: f32, c: Color, fill: bool) {
        let t = self.glow;
        let n = 64.0;
        let e = 24.0;
        let s = spread;
        let (x0, y0, x1, y1) = (r[0] - s, r[1] - s, r[0] + r[2] + s, r[1] + r[3] + s);
        let xs = [x0, x0 + s, x1 - s, x1];
        let ys = [y0, y0 + s, y1 - s, y1];
        let us = [0.0, e, n - e, n];
        for j in 0..3 {
            for i in 0..3 {
                let (w, h) = (xs[i + 1] - xs[i], ys[j + 1] - ys[j]);
                if w > 0.0 && h > 0.0 && (fill || i != 1 || j != 1) {
                    gfx.image(t, [us[i], us[j], us[i + 1] - us[i], us[j + 1] - us[j]], xs[i], ys[j], w, h, c);
                }
            }
        }
    }

    /// `i` in a `size`-wide box at `(x, y)`: rasterized smooth at the size it's
    /// shown (cached), on whole device pixels.
    pub fn icon(&self, gfx: &mut Gfx, i: Icon, x: f32, y: f32, size: f32, c: Color) {
        let k = self.k.max(1e-3);
        let px = (size * k).round().max(1.0) as u32;
        let tex = *self.icon_cache.borrow_mut().entry((i, px)).or_insert_with(|| {
            let rgba = icons::raster(i, px);
            gfx.with_scope(0, |g| g.upload_rgba(px, px, &rgba))
        });
        let (sx, sy) = ((x * k).round() / k, (y * k).round() / k);
        gfx.image(tex, [0.0, 0.0, px as f32, px as f32], sx, sy, px as f32 / k, px as f32 / k, c);
    }

    pub fn disc(&self, gfx: &mut Gfx, cx: f32, cy: f32, r: f32, c: Color) {
        gfx.image(self.disc, [0.0, 0.0, 64.0, 64.0], cx - r, cy - r, r * 2.0, r * 2.0, c);
    }

    fn font(&self, bold: bool) -> Option<&TtfFont> {
        if bold {
            self.bold.as_ref().or(self.font.as_ref())
        } else {
            self.font.as_ref()
        }
    }

    pub fn measure(&self, s: &str, size: f32, bold: bool) -> f32 {
        self.font(bold).map_or(s.len() as f32 * size * 0.55, |f| f.measure(s, size * self.k) / self.k)
    }

    /// Text with its baseline at `y`.
    pub fn text_base(&self, gfx: &mut Gfx, x: f32, y: f32, size: f32, s: &str, c: Color, bold: bool) -> f32 {
        let k = self.k;
        let Some(f) = self.font(bold) else { return 0.0 };
        let top = y - (2.0 + f.ascent(size * k)) / k;
        f.draw_scaled(gfx, s, x, top, size * k, 1.0 / k, 1.0 / k, c)
    }

    /// Text centred vertically on `cy`.
    pub fn text_mid(&self, gfx: &mut Gfx, x: f32, cy: f32, size: f32, s: &str, c: Color, bold: bool) -> f32 {
        self.text_base(gfx, x, cy + size * 0.36, size, s, c, bold)
    }

    /// Text centred in `r`.
    pub fn text_center(&self, gfx: &mut Gfx, r: [f32; 4], size: f32, s: &str, c: Color, bold: bool) {
        let w = self.measure(s, size, bold);
        self.text_mid(gfx, r[0] + (r[2] - w) / 2.0, r[1] + r[3] / 2.0, size, s, c, bold);
    }

    /// `s` cut with "…" to fit `w`.
    pub fn fit(&self, s: &str, size: f32, bold: bool, w: f32) -> String {
        if self.measure(s, size, bold) <= w {
            return s.to_owned();
        }
        let mut t: Vec<char> = s.chars().collect();
        while !t.is_empty() {
            t.pop();
            let c: String = t.iter().collect::<String>() + "…";
            if self.measure(&c, size, bold) <= w {
                return c;
            }
        }
        String::new()
    }

    /// A wrapped paragraph in `w`; `**bold**` spans. Returns its height.
    pub fn paragraph(&self, gfx: &mut Gfx, x: f32, y: f32, w: f32, size: f32, s: &str, c: Color) -> f32 {
        let lh = size * 1.42;
        // (word, bold, glued to the word before: no space, as in "**bold**,").
        let mut words: Vec<(String, bool, bool)> = vec![];
        let mut bold = false;
        let mut ended_space = true;
        for (i, part) in s.split("**").enumerate() {
            if i > 0 {
                bold = !bold;
            }
            for (j, word) in part.split(' ').enumerate() {
                if !word.is_empty() {
                    words.push((word.to_owned(), bold, j == 0 && !ended_space));
                }
            }
            if !part.is_empty() {
                ended_space = part.ends_with(' ');
            }
        }
        let space = self.measure(" ", size, false);
        let (mut cx, mut cy) = (x, y + size);
        for (word, b, glue) in words {
            if glue {
                cx -= space;
            }
            let ww = self.measure(&word, size, b);
            if cx > x && cx + ww > x + w && !glue {
                cx = x;
                cy += lh;
            }
            self.text_base(gfx, cx, cy, size, &word, if b { TEXT } else { c }, b);
            cx += ww + space;
        }
        cy - y + lh - size
    }

    /// Height [`Self::paragraph`] would take.
    pub fn paragraph_h(&self, w: f32, size: f32, s: &str) -> f32 {
        let lh = size * 1.42;
        let space = self.measure(" ", size, false);
        let (mut cx, mut lines) = (0.0f32, 1);
        let mut bold = false;
        for (i, part) in s.split("**").enumerate() {
            if i > 0 {
                bold = !bold;
            }
            for word in part.split(' ').filter(|w| !w.is_empty()) {
                let ww = self.measure(word, size, bold);
                if cx > 0.0 && cx + ww > w {
                    cx = 0.0;
                    lines += 1;
                }
                cx += ww + space;
            }
        }
        lines as f32 * lh
    }

    // ------------------------------------------------------------------
    // Clipping and scrolling
    // ------------------------------------------------------------------

    /// Clip what's drawn (and clickable) to `r` until [`Self::pop_clip`].
    pub fn push_clip(&mut self, gfx: &mut Gfx, r: [f32; 4]) {
        let r = match self.clip.last() {
            Some(c) => {
                let x0 = r[0].max(c[0]);
                let y0 = r[1].max(c[1]);
                let x1 = (r[0] + r[2]).min(c[0] + c[2]);
                let y1 = (r[1] + r[3]).min(c[1] + c[3]);
                [x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)]
            }
            None => r,
        };
        gfx.mask(MaskOp::Begin);
        gfx.rect(r[0], r[1], r[2], r[3], WHITE);
        gfx.mask(MaskOp::Content);
        self.clip.push(r);
    }

    pub fn pop_clip(&mut self, gfx: &mut Gfx) {
        if let Some(r) = self.clip.pop() {
            gfx.mask(MaskOp::End);
            gfx.rect(r[0], r[1], r[2], r[3], WHITE);
            gfx.mask(MaskOp::Done);
        }
    }

    /// Start a scrolling area in `r` holding `content_h` of content; returns
    /// the y to draw the content's top at. Finish with [`Self::end_scroll`].
    pub fn begin_scroll(&mut self, gfx: &mut Gfx, id: &str, r: [f32; 4], content_h: f32) -> f32 {
        let h = hash(id);
        let max = (content_h - r[3]).max(0.0);
        let d = self.wheel_over(r);
        let off = self.scrolls.entry(h).or_insert(0.0);
        *off = (*off - d * 40.0).clamp(0.0, max);
        let off = *off;
        self.push_clip(gfx, r);
        self.scroll_stack.push((h, r, content_h));
        r[1] - off
    }

    pub fn end_scroll(&mut self, gfx: &mut Gfx) {
        self.pop_clip(gfx);
        let Some((h, r, content_h)) = self.scroll_stack.pop() else { return };
        if content_h <= r[3] + 0.5 {
            return;
        }
        let max = content_h - r[3];
        let track = [r[0] + r[2] - 9.0, r[1] + 4.0, 7.0, r[3] - 8.0];
        self.surface(gfx, Surf::Track, track, 3.5);
        let th = (track[3] * r[3] / content_h).max(24.0);
        let off = self.scrolls.get(&h).copied().unwrap_or(0.0);
        let ty = track[1] + (track[3] - th) * (off / max);
        let thumb = [track[0] + 1.0, ty, 5.0, th];
        let hot = self.hot([track[0] - 3.0, track[1], track[2] + 6.0, track[3]]);
        if hot && self.input.pressed[0] && !self.taken {
            self.taken = true;
            let grab = if inside([thumb[0] - 3.0, thumb[1], thumb[2] + 6.0, thumb[3]], self.input.mouse) { self.input.mouse.1 - ty } else { th / 2.0 };
            self.drag_thumb = Some((h, grab, 0.0));
        }
        let dragging = self.drag_thumb.is_some_and(|d| d.0 == h);
        if dragging {
            let grab = self.drag_thumb.map_or(0.0, |d| d.1);
            let f = ((self.input.mouse.1 - grab - track[1]) / (track[3] - th).max(1.0)).clamp(0.0, 1.0);
            self.scrolls.insert(h, f * max);
        }
        self.surface(gfx, if hot || dragging { Surf::ThumbHot } else { Surf::Thumb }, thumb, 2.5);
    }

    /// Scroll an area so `y` (in content units) is shown.
    pub fn scroll_to(&mut self, id: &str, y: f32) {
        self.scrolls.insert(hash(id), y.max(0.0));
    }

    // ------------------------------------------------------------------
    // Widgets
    // ------------------------------------------------------------------

    /// A glass panel over the blurred backdrop `blur` (drawn behind it, clipped to the corners).
    pub fn panel(&mut self, gfx: &mut Gfx, r: [f32; 4], blur: Option<(TexId, f32, f32)>) {
        self.glow(gfx, [r[0], r[1] + 6.0, r[2], r[3]], 14.0, [0.0, 0.0, 0.0, 0.22]);
        if let Some((t, tw, th)) = blur {
            gfx.mask(MaskOp::Begin);
            self.surface(gfx, Surf::Solid, r, 10.0);
            gfx.mask(MaskOp::Content);
            let (vw, vh) = (crate::gfx::VIEW_W, crate::gfx::VIEW_H);
            gfx.image(t, [r[0] / vw * tw, r[1] / vh * th, r[2] / vw * tw, r[3] / vh * th], r[0], r[1], r[2], r[3], WHITE);
            gfx.mask(MaskOp::End);
            self.surface(gfx, Surf::Solid, r, 10.0);
            gfx.mask(MaskOp::Done);
        }
        self.surface(gfx, Surf::Panel, r, 10.0);
    }

    /// A panel heading strip; returns the y below it.
    pub fn heading(&self, gfx: &mut Gfx, r: [f32; 4], icon: Icon, title: &str) -> f32 {
        let y = r[1] + 15.0;
        self.icon(gfx, icon, r[0] + 11.0, y - 6.5, 13.0, WHITE);
        let up = title.to_uppercase();
        let mut x = r[0] + 30.0;
        for ch in up.chars() {
            let s = ch.to_string();
            self.text_mid(gfx, x, y, 10.5, &s, DIM, true);
            x += self.measure(&s, 10.5, true) + 0.9;
        }
        gfx.rect(r[0] + 1.0, r[1] + 29.0, r[2] - 2.0, 1.0, EDGE_DIM);
        r[1] + 30.0
    }

    /// A small upper-case group title with a line above it.
    pub fn group(&self, gfx: &mut Gfx, x: f32, y: f32, w: f32, title: &str) -> f32 {
        gfx.rect(x, y, w, 1.0, EDGE_DIM);
        let up = title.to_uppercase();
        let mut cx = x;
        for ch in up.chars() {
            let s = ch.to_string();
            self.text_mid(gfx, cx, y + 16.0, 10.0, &s, DIM, true);
            cx += self.measure(&s, 10.0, true) + 0.8;
        }
        y + 28.0
    }

    pub fn button_w(&self, icon: Option<Icon>, label: &str, hint: Option<&str>) -> f32 {
        let mut w = 20.0 + self.measure(label, FONT, false);
        if icon.is_some() {
            w += if label.is_empty() { 14.0 } else { 20.0 };
        }
        if let Some(h) = hint {
            w += self.measure(h, SMALL, false) + 14.0;
        }
        w
    }

    /// A button; true when clicked.
    #[allow(clippy::too_many_arguments)]
    pub fn button(&mut self, gfx: &mut Gfx, id: &str, r: [f32; 4], icon: Option<Icon>, label: &str, style: Btn, hint: Option<&str>, on: bool) -> bool {
        let hot = self.hot(r);
        let click = self.clicked(r);
        let down = hot && self.input.down[0];
        if hot {
            self.cursor = winit::window::CursorIcon::Pointer;
        }
        let surf = match style {
            Btn::Primary => Surf::Primary,
            Btn::Pink => Surf::Pink,
            Btn::Close => Surf::Close,
            Btn::Flat if !hot && !on => Surf::Solid,
            Btn::Flat => Surf::Hover,
            Btn::Normal if down => Surf::ButtonDown,
            Btn::Normal if on => Surf::ItemOn,
            Btn::Normal if hot => Surf::ButtonHot,
            Btn::Normal => Surf::Button,
        };
        if hot && matches!(style, Btn::Normal | Btn::Primary | Btn::Pink) {
            self.glow(gfx, r, 8.0, rgba(0x4fb3ff, 0.35));
        }
        if surf != Surf::Solid {
            self.surface_tinted(gfx, surf, r, 7.0, if down && style != Btn::Normal { [0.85, 0.85, 0.85, 1.0] } else { WHITE });
        }
        let mut cw = self.measure(label, FONT, false);
        if icon.is_some() {
            cw += if label.is_empty() { 14.0 } else { 20.0 };
        }
        if let Some(h) = hint {
            cw += self.measure(h, SMALL, false) + 14.0;
        }
        let mut x = r[0] + ((r[2] - cw) / 2.0).max(8.0);
        let cy = r[1] + r[3] / 2.0;
        if let Some(i) = icon {
            self.icon(gfx, i, x, cy - 7.0, 14.0, WHITE);
            x += if label.is_empty() { 14.0 } else { 20.0 };
        }
        let col = if style == Btn::Flat && !hot && !on { TEXT } else { TEXT };
        x += self.text_mid(gfx, x, cy, FONT, label, col, matches!(style, Btn::Primary | Btn::Pink));
        if let Some(h) = hint {
            let hw = self.measure(h, SMALL, false) + 8.0;
            let hr = [x + 6.0, cy - 8.0, hw, 16.0];
            self.surface(gfx, Surf::Chip, hr, 4.0);
            self.text_mid(gfx, hr[0] + 4.0, cy, SMALL, h, if style == Btn::Normal { DIM } else { [1.0, 1.0, 1.0, 0.8] }, false);
        }
        let _ = id;
        if click {
            self.sound(UiSound::Click);
        }
        click
    }

    /// A rounded chip; true when clicked.
    pub fn chip(&mut self, gfx: &mut Gfx, r: [f32; 4], label: &str, icon: Option<Icon>, on: bool) -> bool {
        let hot = self.hot(r);
        let click = self.clicked(r);
        if hot {
            self.cursor = winit::window::CursorIcon::Pointer;
        }
        self.surface(gfx, if on { Surf::ChipOn } else if hot { Surf::Hover } else { Surf::Chip }, r, r[3] / 2.0);
        if let Some(i) = icon {
            self.icon(gfx, i, r[0] + (r[2] - 13.0) / 2.0, r[1] + (r[3] - 13.0) / 2.0, 13.0, if on { WHITE } else { DIM });
        } else {
            self.text_center(gfx, r, FONT, label, if on { WHITE } else { TEXT }, on);
        }
        if click {
            self.sound(UiSound::Click);
        }
        click
    }

    pub fn chip_w(&self, label: &str) -> f32 {
        self.measure(label, FONT, false) + 22.0
    }

    /// An on/off switch with a label; returns (changed, width).
    pub fn toggle(&mut self, gfx: &mut Gfx, x: f32, cy: f32, label: &str, v: &mut bool) -> (bool, f32) {
        let w = 34.0 + 6.0 + self.measure(label, FONT, false);
        let r = [x, cy - 10.0, w, 20.0];
        let click = self.clicked(r);
        if self.hot(r) {
            self.cursor = winit::window::CursorIcon::Pointer;
        }
        if click {
            *v = !*v;
            self.sound(UiSound::Click);
        }
        let sw = [x, cy - 8.0, 32.0, 16.0];
        if *v {
            self.surface(gfx, Surf::ChipOn, sw, 8.0);
        } else {
            self.surface(gfx, Surf::Chip, sw, 8.0);
            gfx.rect(sw[0] + 6.0, sw[1] + 4.0, 0.0, 0.0, WHITE);
        }
        let kx = if *v { sw[0] + 24.0 } else { sw[0] + 8.0 };
        self.disc(gfx, kx, cy, 6.0, WHITE);
        self.text_mid(gfx, x + 40.0, cy, FONT, label, if *v { TEXT } else { DIM }, false);
        (click, w)
    }

    /// A segmented control; `styles` picks each segment's "on" look.
    pub fn seg(&mut self, gfx: &mut Gfx, x: f32, y: f32, h: f32, labels: &[&str], sel: usize, styles: &[Surf]) -> (Option<usize>, f32) {
        let ws: Vec<f32> = labels.iter().map(|l| self.measure(l, 11.0, false) + 16.0).collect();
        let total: f32 = ws.iter().sum();
        let r = [x, y, total, h];
        self.surface(gfx, Surf::Seg, r, 6.0);
        let mut cx = x;
        let mut out = None;
        for (i, l) in labels.iter().enumerate() {
            let sr = [cx, y, ws[i], h];
            if self.clicked(sr) {
                out = Some(i);
            }
            let hot = self.hot(sr);
            if hot {
                self.cursor = winit::window::CursorIcon::Pointer;
            }
            if i == sel {
                self.surface(gfx, styles.get(i).copied().unwrap_or(Surf::SegOn), sr, 6.0);
            } else if hot {
                self.surface(gfx, Surf::Hover, sr, 6.0);
            }
            if i > 0 && i != sel && i != sel + 1 {
                gfx.rect(cx, y + 1.0, 1.0, h - 2.0, EDGE_DIM);
            }
            self.text_center(gfx, sr, 11.0, l, if i == sel { WHITE } else { DIM }, false);
            cx += ws[i];
        }
        if out.is_some() {
            self.sound(UiSound::Click);
        }
        (out, total)
    }

    /// Tabs across `r`; returns the clicked one.
    pub fn tabs(&mut self, gfx: &mut Gfx, r: [f32; 4], labels: &[&str], sel: usize) -> Option<usize> {
        let w = r[2] / labels.len() as f32;
        let mut out = None;
        // Tabs end at the line under them: their rounded bottoms are cut off.
        self.push_clip(gfx, [r[0] - 4.0, r[1] - 4.0, r[2] + 8.0, r[3] + 4.0]);
        for (i, l) in labels.iter().enumerate() {
            let tr = [r[0] + i as f32 * w + 2.0, r[1], w - 4.0, r[3]];
            if self.clicked(tr) {
                out = Some(i);
                if i != sel {
                    self.sound(UiSound::Click);
                }
            }
            let hot = self.hot(tr);
            if hot {
                self.cursor = winit::window::CursorIcon::Pointer;
            }
            if i == sel {
                self.surface(gfx, Surf::Tab, [tr[0], tr[1], tr[2], tr[3] + 6.0], 7.0);
            } else if hot {
                self.surface(gfx, Surf::Hover, [tr[0], tr[1], tr[2], tr[3] + 6.0], 7.0);
            }
            self.text_center(gfx, tr, FONT, l, if i == sel { TEXT } else { DIM }, i == sel);
        }
        self.pop_clip(gfx);
        // The line under the tabs, open under the selected one.
        let (a, b) = (r[0] + sel as f32 * w + 2.0, r[0] + (sel as f32 + 1.0) * w - 2.0);
        if sel < labels.len() {
            gfx.rect(r[0], r[1] + r[3], (a - r[0]).max(0.0), 1.0, EDGE_DIM);
            gfx.rect(b, r[1] + r[3], (r[0] + r[2] - b).max(0.0), 1.0, EDGE_DIM);
        } else {
            gfx.rect(r[0], r[1] + r[3], r[2], 1.0, EDGE_DIM);
        }
        out
    }

    /// A text field. Returns the new text when the user commits it (Enter,
    /// Tab or clicking away).
    pub fn field(&mut self, gfx: &mut Gfx, id: &str, r: [f32; 4], value: &str, placeholder: &str, enabled: bool) -> Option<String> {
        let h = hash(id);
        let focused = self.focus == Some(h);
        let mut out = None;
        if enabled && !focused && self.clicked(r) {
            self.focus = Some(h);
            self.focus_rect = r;
            self.edit = value.to_owned();
            self.edit_fresh = true;
            self.caret_t = 0.0;
        }
        let focused = self.focus == Some(h);
        if self.hot(r) && enabled {
            self.cursor = winit::window::CursorIcon::Text;
        }
        if focused {
            self.focus_rect = r;
            let text = std::mem::take(&mut self.input.text);
            if !text.is_empty() {
                if self.edit_fresh {
                    self.edit.clear();
                    self.edit_fresh = false;
                }
                self.edit.push_str(&text);
                self.caret_t = 0.0;
            }
            let keys = self.input.keys.clone();
            for k in keys {
                match k {
                    KeyCode::Backspace => {
                        if self.edit_fresh {
                            self.edit.clear();
                        } else {
                            self.edit.pop();
                        }
                        self.edit_fresh = false;
                        self.caret_t = 0.0;
                    }
                    KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Tab => {
                        out = Some(self.edit.clone());
                        self.focus = None;
                    }
                    KeyCode::Escape => self.focus = None,
                    _ => {}
                }
            }
            self.input.keys.retain(|k| !matches!(k, KeyCode::Backspace | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Tab | KeyCode::Escape | KeyCode::Delete));
            if self.blur && self.focus == Some(h) {
                out = Some(self.edit.clone());
                self.focus = None;
                self.blur = false;
            }
        }
        let focused = self.focus == Some(h);
        if focused {
            self.glow(gfx, r, 3.0, rgba(0x4fb3ff, 0.35));
        }
        self.surface_tinted(gfx, if focused { Surf::FieldFocus } else { Surf::Field }, r, 6.0, if enabled { WHITE } else { [1.0, 1.0, 1.0, 0.5] });
        let shown = if focused { self.edit.clone() } else { value.to_owned() };
        let cy = r[1] + r[3] / 2.0;
        if shown.is_empty() && !focused {
            self.text_mid(gfx, r[0] + 7.0, cy, FONT, placeholder, [1.0, 1.0, 1.0, 0.35], false);
        } else {
            let fitted = self.fit(&shown, FONT, false, r[2] - 14.0);
            if focused && self.edit_fresh && !shown.is_empty() {
                let w = self.measure(&fitted, FONT, false);
                gfx.rect(r[0] + 6.0, cy - 8.0, w + 2.0, 16.0, rgba(0x4fb3ff, 0.45));
            }
            let w = self.text_mid(gfx, r[0] + 7.0, cy, FONT, &fitted, if enabled { TEXT } else { DIM }, false);
            if focused && (self.caret_t % 1.0) < 0.55 {
                gfx.rect(r[0] + 7.0 + w + 1.0, cy - 7.0, 1.0, 14.0, WHITE);
            }
        }
        out
    }

    /// A number field: type a value, or use the wheel over it to step.
    #[allow(clippy::too_many_arguments)]
    pub fn number(&mut self, gfx: &mut Gfx, id: &str, r: [f32; 4], v: &mut f64, step: f64, decimals: usize, min: f64, max: f64) -> bool {
        let mut changed = false;
        if self.focus != Some(hash(id)) {
            let d = self.wheel_over(r);
            if d != 0.0 {
                *v = ((*v + step * d.signum() as f64) / step).round() * step;
                *v = v.clamp(min, max);
                changed = true;
            }
        }
        if let Some(t) = self.field(gfx, id, r, &fmt_num(*v, decimals), "", true) {
            if let Ok(x) = t.trim().replace(',', ".").parse::<f64>() {
                *v = x.clamp(min, max);
                changed = true;
            }
        }
        changed
    }

    /// A horizontal slider.
    pub fn slider(&mut self, gfx: &mut Gfx, id: &str, r: [f32; 4], v: &mut f32, min: f32, max: f32) -> bool {
        let h = hash(id);
        let hit = [r[0] - 6.0, r[1] - 4.0, r[2] + 12.0, r[3] + 8.0];
        if self.clicked(hit) {
            self.drag_slider = Some(h);
        }
        let mut changed = false;
        if self.drag_slider == Some(h) && self.input.down[0] {
            let f = ((self.input.mouse.0 - r[0]) / r[2]).clamp(0.0, 1.0);
            let nv = min + (max - min) * f;
            if (nv - *v).abs() > 1e-6 {
                *v = nv;
                changed = true;
            }
        }
        let d = self.wheel_over(hit);
        if d != 0.0 {
            *v = (*v + (max - min) * 0.05 * d.signum()).clamp(min, max);
            changed = true;
        }
        let cy = r[1] + r[3] / 2.0;
        let f = ((*v - min) / (max - min)).clamp(0.0, 1.0);
        self.surface(gfx, Surf::Track, [r[0], cy - 3.0, r[2], 6.0], 3.0);
        self.surface(gfx, Surf::ChipOn, [r[0], cy - 3.0, (r[2] * f).max(6.0), 6.0], 3.0);
        let kx = r[0] + r[2] * f;
        let hot = self.hot(hit);
        if hot {
            self.cursor = winit::window::CursorIcon::Pointer;
        }
        self.surface(gfx, if hot || self.drag_slider == Some(h) { Surf::ThumbHot } else { Surf::Button }, [kx - 7.0, cy - 7.0, 14.0, 14.0], 7.0);
        self.disc(gfx, kx, cy, 5.0, WHITE);
        changed
    }

    /// A dropdown showing `items[sel]`; returns a newly picked index.
    pub fn dropdown(&mut self, gfx: &mut Gfx, id: &str, r: [f32; 4], items: &[String], sel: Option<usize>, enabled: bool) -> Option<usize> {
        let h = hash(id);
        let mut out = None;
        if let Some((pid, i)) = self.picked {
            if pid == h {
                self.picked = None;
                out = Some(i);
            }
        }
        let open = self.overlay.as_ref().is_some_and(|o| o.id == h);
        if enabled && self.clicked(r) {
            self.sound(UiSound::Click);
            if open {
                self.close_overlay();
            } else {
                let row = 24.0;
                let lh = (items.len() as f32 * row + 8.0).min(row * 12.0 + 8.0);
                let mut y = r[1] + r[3] + 2.0;
                if y + lh > crate::gfx::VIEW_H - 4.0 {
                    y = (r[1] - lh - 2.0).max(4.0);
                }
                let w = items.iter().map(|s| self.measure(s, FONT, false) + 34.0).fold(r[2], f32::max);
                let sel_scroll = sel.map_or(0.0, |s| ((s as f32 - 5.0) * row).max(0.0)).min((items.len() as f32 * row + 8.0 - lh).max(0.0));
                self.overlay = Some(Overlay { id: h, rect: [r[0], y, w, lh], items: items.iter().map(|s| MenuItem::new(s)).collect(), sel, row, scroll: sel_scroll });
            }
        }
        if self.hot(r) && enabled {
            self.cursor = winit::window::CursorIcon::Pointer;
        }
        self.surface_tinted(gfx, if open { Surf::FieldFocus } else { Surf::Field }, r, 6.0, if enabled { WHITE } else { [1.0, 1.0, 1.0, 0.5] });
        let label = sel.and_then(|i| items.get(i)).cloned().unwrap_or_default();
        let fitted = self.fit(&label, FONT, false, r[2] - 30.0);
        let cy = r[1] + r[3] / 2.0;
        self.text_mid(gfx, r[0] + 8.0, cy, FONT, &fitted, if enabled { TEXT } else { DIM }, false);
        self.icon(gfx, Icon::Chevron, r[0] + r[2] - 19.0, cy - 6.0, 12.0, if enabled { WHITE } else { DIM });
        if out.is_some() {
            self.sound(UiSound::Click);
        }
        out
    }

    /// A menu-bar entry; returns the picked item.
    pub fn menu(&mut self, gfx: &mut Gfx, id: &str, r: [f32; 4], label: &str, items: Vec<MenuItem>) -> Option<usize> {
        let h = hash(id);
        let mut out = None;
        if let Some((pid, i)) = self.picked {
            if pid == h {
                self.picked = None;
                out = Some(i);
            }
        }
        let open = self.overlay.as_ref().is_some_and(|o| o.id == h);
        // Another menu is open: hovering moves to this one.
        let other_menu_open = self.overlay.as_ref().is_some_and(|o| o.id != h && o.sel == Some(usize::MAX));
        let hot = !self.swallow && self.live && inside(r, self.input.mouse);
        let open_now = (hot && self.input.pressed[0] && !self.taken) || (hot && other_menu_open);
        if open_now && !open {
            if self.input.pressed[0] {
                self.taken = true;
                self.sound(UiSound::Click);
            }
            let row = 26.0;
            let w = items.iter().map(|m| self.measure(&m.label, FONT, false) + self.measure(&m.hint, SMALL, false) + 70.0).fold(190.0, f32::max);
            let hh = items.iter().map(|m| if m.sep { row + 7.0 } else { row }).sum::<f32>() + 8.0;
            self.overlay = Some(Overlay { id: h, rect: [r[0], r[1] + r[3] + 4.0, w, hh], items, sel: Some(usize::MAX), row, scroll: 0.0 });
        } else if open_now && open && self.input.pressed[0] {
            self.close_overlay();
        }
        let open = self.overlay.as_ref().is_some_and(|o| o.id == h);
        if open || hot {
            self.surface(gfx, Surf::Hover, r, 6.0);
        }
        self.text_center(gfx, r, FONT, label, TEXT, false);
        if out.is_some() {
            self.sound(UiSound::Click);
        }
        out
    }

    pub fn menu_w(&self, label: &str) -> f32 {
        self.measure(label, FONT, false) + 20.0
    }

    /// A modal: dims everything drawn so far and draws a glass window at `r`
    /// with a title bar. Returns true when its close button was clicked.
    pub fn modal(&mut self, gfx: &mut Gfx, r: [f32; 4], icon: Icon, title: &str, blur: Option<(TexId, f32, f32)>) -> bool {
        gfx.rect(0.0, 0.0, crate::gfx::VIEW_W, crate::gfx::VIEW_H, rgba(0x050814, 0.5));
        self.set_live(true);
        self.modal_now = true;
        self.panel(gfx, r, blur);
        // A second, stronger layer so the window reads over busy panels.
        self.surface_tinted(gfx, Surf::Menu, r, 10.0, [1.0, 1.0, 1.0, 0.55]);
        self.surface(gfx, Surf::Panel, r, 10.0);
        self.icon(gfx, icon, r[0] + 12.0, r[1] + 11.0, 14.0, WHITE);
        self.text_mid(gfx, r[0] + 32.0, r[1] + 18.0, FONT, title, TEXT, true);
        gfx.rect(r[0] + 1.0, r[1] + 35.0, r[2] - 2.0, 1.0, EDGE_DIM);
        let cr = [r[0] + r[2] - 52.0, r[1] + 9.0, 42.0, 18.0];
        let hot = self.hot(cr);
        let c = self.clicked(cr);
        self.surface_tinted(gfx, Surf::Close, cr, 4.0, if hot { [1.1, 1.1, 1.1, 1.0] } else { WHITE });
        self.icon(gfx, Icon::Close, cr[0] + 15.0, cr[1] + 3.0, 12.0, WHITE);
        c
    }

    /// Ask for a UI sound (played by the editor after the frame).
    pub fn sound(&mut self, s: UiSound) {
        if !self.sounds.contains(&s) {
            self.sounds.push(s);
        }
    }

    /// This frame's UI sounds, with a window opening or closing.
    pub fn take_sounds(&mut self) -> Vec<UiSound> {
        let mut out = std::mem::take(&mut self.sounds);
        if self.modal_now && !self.modal_was {
            out.retain(|s| *s != UiSound::Click);
            out.push(UiSound::Open);
        } else if !self.modal_now && self.modal_was {
            out.retain(|s| *s != UiSound::Click);
            out.push(UiSound::Close);
        }
        self.modal_was = self.modal_now;
        out
    }

    /// Play this frame's UI sounds.
    pub fn play_sounds(&mut self, audio: &crate::audio::Audio) {
        for s in self.take_sounds() {
            sound::play(audio, s);
        }
    }

    /// Draw the overlays and tooltips; call last.
    pub fn finish(&mut self, gfx: &mut Gfx, dt: f32) {
        let m = self.input.mouse;
        if let Some(o) = &mut self.overlay {
            let r = o.rect;
            self.overlay_rect = Some(r);
            let content: f32 = o.items.iter().map(|it| if it.sep && o.sel == Some(usize::MAX) { o.row + 7.0 } else { o.row }).sum::<f32>() + 8.0;
            if inside(r, m) && self.input.wheel != 0.0 {
                o.scroll = (o.scroll - self.input.wheel * 40.0).clamp(0.0, (content - r[3]).max(0.0));
            }
        }
        if let Some(o) = self.overlay.take() {
            let r = o.rect;
            self.glow(gfx, [r[0], r[1] + 4.0, r[2], r[3]], 12.0, [0.0, 0.0, 0.0, 0.35]);
            self.surface(gfx, Surf::Menu, r, 8.0);
            self.push_clip(gfx, [r[0], r[1] + 3.0, r[2], r[3] - 6.0]);
            let menu = o.sel == Some(usize::MAX);
            let mut y = r[1] + 4.0 - o.scroll;
            let mut pick = None;
            for (i, it) in o.items.iter().enumerate() {
                if it.sep && menu {
                    gfx.rect(r[0] + 8.0, y + 3.0, r[2] - 16.0, 1.0, EDGE_DIM);
                    y += 7.0;
                }
                let ir = [r[0] + 4.0, y, r[2] - 8.0, o.row];
                let hot = inside(ir, m) && inside(r, m) && it.enabled;
                if hot || o.sel == Some(i) {
                    self.surface(gfx, if hot { Surf::ChipOn } else { Surf::Hover }, ir, 5.0);
                }
                let col = if !it.enabled { [1.0, 1.0, 1.0, 0.35] } else { TEXT };
                let mut tx = ir[0] + 10.0;
                if menu {
                    if let Some(c) = it.checked {
                        if c {
                            self.icon(gfx, Icon::Check, ir[0] + 6.0, ir[1] + 6.0, 13.0, WHITE);
                        }
                    }
                    tx = ir[0] + 26.0;
                }
                self.text_mid(gfx, tx, ir[1] + o.row / 2.0, FONT, &it.label, col, false);
                if !it.hint.is_empty() {
                    let hw = self.measure(&it.hint, SMALL, false);
                    self.text_mid(gfx, ir[0] + ir[2] - hw - 10.0, ir[1] + o.row / 2.0, SMALL, &it.hint, DIM, false);
                }
                if hot && self.input.pressed[0] {
                    pick = Some(i);
                }
                y += o.row;
            }
            self.pop_clip(gfx);
            if let Some(i) = pick {
                self.picked = Some((o.id, i));
                self.overlay_rect = None;
                self.taken = true;
            } else {
                self.overlay = Some(o);
            }
        } else {
            self.overlay_rect = None;
        }
        // Tooltip after a short hover.
        match self.tip.clone() {
            Some((text, r)) => {
                let text = &text;
                self.tip_t += dt;
                if self.tip_t > 0.55 {
                    let w = (self.measure(text, SMALL, false) + 16.0).min(300.0);
                    let h = self.paragraph_h(w - 16.0, SMALL, text) + 8.0;
                    let mut x = m.0 + 12.0;
                    let mut y = r[1] + r[3] + 6.0;
                    if x + w > crate::gfx::VIEW_W - 4.0 {
                        x = crate::gfx::VIEW_W - 4.0 - w;
                    }
                    if y + h > crate::gfx::VIEW_H - 4.0 {
                        y = r[1] - h - 6.0;
                    }
                    let tr = [x, y, w, h];
                    self.surface(gfx, Surf::Menu, tr, 6.0);
                    let t = text.clone();
                    self.paragraph(gfx, x + 8.0, y + 3.0, w - 16.0, SMALL, &t, TEXT);
                }
            }
            None => {
                self.tip_t = 0.0;
                self.tip_id = 0;
            }
        }
        self.input.next_frame();
    }
}

/// Input from the window or dev commands, for the glass editors.
pub trait EditorInput {
    fn on_key(&mut self, code: winit::keyboard::KeyCode, pressed: bool, repeat: bool, text: Option<&str>);
    fn on_mouse_move(&mut self, x: f32, y: f32);
    fn on_mouse_button(&mut self, b: usize, pressed: bool);
    fn on_wheel(&mut self, notches: f32);
}

macro_rules! editor_input {
    ($t:ty) => {
        impl $crate::glass::EditorInput for $t {
            fn on_key(&mut self, code: winit::keyboard::KeyCode, pressed: bool, repeat: bool, text: Option<&str>) {
                <$t>::on_key(self, code, pressed, repeat, text)
            }
            fn on_mouse_move(&mut self, x: f32, y: f32) {
                <$t>::on_mouse_move(self, x, y)
            }
            fn on_mouse_button(&mut self, b: usize, pressed: bool) {
                <$t>::on_mouse_button(self, b, pressed)
            }
            fn on_wheel(&mut self, notches: f32) {
                <$t>::on_wheel(self, notches)
            }
        }
    };
}
editor_input!(crate::rm_chart::RmChartEditor);
editor_input!(crate::rm_stage::RmStageEditor);
editor_input!(crate::rm_char::RmCharEditor);
editor_input!(crate::stage3d::Editor3d);
