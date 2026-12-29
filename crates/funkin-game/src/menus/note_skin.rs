//! New: Options > NOTE SKIN, a keyboard take on Psych Engine's note skin
//! option and note colour menu (`NotesColorSubState`).
//!
//! Everything but the first row is greyed out until **Override Skin** is on:
//! then the chosen skin replaces the one a song (V-Slice) or its mod picks.
//! Skins drawn for Psych's RGB shader take the colours set here (Psych's
//! `arrowRGB`: a body, highlight and outline colour per direction); other
//! skins keep their own colours, and the colour rows grey out. See
//! [`crate::note_skins`].

use std::cell::RefCell;

use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::gfx::atlas::Atlas;
use crate::gfx::{Gfx, TexId};
use crate::note_skins::{SkinEntry, Source};
use crate::play::NoteSkin;
use crate::settings::{Settings, PSYCH_ARROW_RGB};

use super::Fonts;

const ROWS: [&str; 10] = ["Override Skin", "Skin", "Pixel Songs", "Note", "Part", "Hue", "Saturation", "Brightness", "Hex Colour", "Reset Colours"];
const ROW_OVERRIDE: usize = 0;
const ROW_SKIN: usize = 1;
const ROW_PIXEL: usize = 2;
const ROW_NOTE: usize = 3;
const ROW_PART: usize = 4;
const ROW_HUE: usize = 5;
const ROW_SAT: usize = 6;
const ROW_BRI: usize = 7;
const ROW_HEX: usize = 8;
const ROW_RESET: usize = 9;
const NOTES: [&str; 4] = ["Left", "Down", "Up", "Right"];
const PARTS: [&str; 3] = ["Body", "Highlight", "Outline"];
const COLOURS: [&str; 4] = ["purple", "blue", "green", "red"];
const DIRS: [&str; 4] = ["left", "down", "up", "right"];

/// What a key did.
pub enum SkinKey {
    None,
    /// Moved the selection (scroll sound).
    Scroll,
    /// Changed a setting (scroll sound; settings need saving).
    Changed,
    /// Refused (cancel sound).
    Refused,
    Back,
}

/// What the preview draws the chosen skin with.
#[derive(Default)]
struct Preview {
    id: String,
    sheet: Option<Atlas>,
    style: Option<NoteSkin>,
    /// The hue / saturation wheel and the brightness bar, made once.
    wheel: Option<TexId>,
    bar: Option<TexId>,
}

pub struct NoteSkinPage {
    sel: usize,
    skins: Vec<SkinEntry>,
    note: usize,
    part: usize,
    /// The selected colour as hue (0..360), saturation and brightness (0..1);
    /// kept here so a grey colour doesn't lose its hue.
    hsv: [f32; 3],
    /// Hex digits being typed on the Hex Colour row.
    hex: Option<String>,
    /// The mouse is dragging on the wheel (1) or the brightness bar (2).
    drag: u8,
    pub shift: bool,
    ctrl: bool,
    time: f32,
    assets: Option<Assets>,
    preview: RefCell<Preview>,
    /// The settings changed since the page opened (the skin needs making).
    pub changed: bool,
}

fn rgb_of(c: u32) -> [f32; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8].map(|v| v as f32 / 255.0)
}

fn hex_of(c: [f32; 3]) -> u32 {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u32);
    (r << 16) | (g << 8) | b
}

/// Flixel's `FlxColor.hue / saturation / brightness`.
pub fn to_hsv(c: u32) -> [f32; 3] {
    let [r, g, b] = rgb_of(c);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    [h, if max == 0.0 { 0.0 } else { d / max }, max]
}

/// `FlxColor.fromHSB`.
pub fn from_hsv([h, s, v]: [f32; 3]) -> u32 {
    let c = v * s;
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    hex_of([r + m, g + m, b + m])
}

impl NoteSkinPage {
    pub fn new(settings: &Settings) -> Self {
        let mut p = Self {
            sel: 0,
            skins: vec![],
            note: 0,
            part: 0,
            drag: 0,
            hsv: [0.0; 3],
            hex: None,
            shift: false,
            ctrl: false,
            time: 0.0,
            assets: None,
            preview: RefCell::new(Preview::default()),
            changed: false,
        };
        p.load_hsv(settings);
        p
    }

    pub fn sel(&self) -> usize {
        self.sel
    }

    pub fn set_sel(&mut self, i: usize) {
        self.sel = i.min(ROWS.len() - 1);
    }

    /// Typing a hex colour (every key goes to the page).
    pub fn typing(&self) -> bool {
        self.hex.is_some()
    }

    /// The rows as the options list shows them: name, value, description,
    /// kind (0 a switch Enter flips, 1 a value left / right change, 2 Enter
    /// runs it) and whether it can be changed now.
    pub fn ui_rows(&self, settings: &Settings) -> Vec<(String, String, &'static str, u8, bool)> {
        let p = &settings.note_skin;
        let entry = self.entry(settings);
        let colour = p.colors[self.note][self.part];
        const DESC: [&str; 10] = [
            "Use your own note skin instead of the one each song or mod picks.",
            "The note skin to use while Override Skin is on.",
            "Whether pixel songs (like Week 6) use this skin too, or keep their pixel notes.",
            "Which note's colours to change.",
            "Which part of the note to colour: its body, highlight or outline.",
            "The colour's hue. Hold Shift for fine steps.",
            "How strong the colour is. Hold Shift for fine steps.",
            "How bright the colour is. Hold Shift for fine steps.",
            "Type a colour as six hex digits. Ctrl+C and Ctrl+V copy and paste it; R resets the part.",
            "Puts every note's colours back to the defaults.",
        ];
        ROWS.iter()
            .enumerate()
            .map(|(i, name)| {
                let (value, kind) = match i {
                    ROW_OVERRIDE => ((if p.override_on { "On" } else { "Off" }).to_owned(), 0),
                    ROW_SKIN => (
                        match entry {
                            Some(e) => e.name.clone(),
                            None if self.skins.is_empty() => "No skins found".to_owned(),
                            None => format!("{} (missing)", p.skin),
                        },
                        1,
                    ),
                    ROW_PIXEL => ((if p.pixel_songs { "Use this skin" } else { "Keep pixel notes" }).to_owned(), 1),
                    ROW_NOTE => (NOTES[self.note].to_owned(), 1),
                    ROW_PART => (PARTS[self.part].to_owned(), 1),
                    ROW_HUE => (format!("{:.0}", self.hsv[0]), 1),
                    ROW_SAT => (format!("{:.0}%", self.hsv[1] * 100.0), 1),
                    ROW_BRI => (format!("{:.0}%", self.hsv[2] * 100.0), 1),
                    ROW_HEX => (
                        match &self.hex {
                            Some(b) => format!("#{b}{}", if (self.time * 2.0) as i32 % 2 == 0 { "_" } else { " " }),
                            None => format!("#{colour:06X}"),
                        },
                        2,
                    ),
                    _ => (String::new(), 2),
                };
                let desc = if i >= ROW_NOTE && settings.quant_notes { "Quant Notes (in NOTES) is on, so your own note colours are off." } else { DESC[i] };
                ((*name).to_owned(), value, desc, kind, self.row_on(i, settings))
            })
            .collect()
    }

    /// Fill the skin list (needs the assets, which `update` has).
    pub fn update(&mut self, dt: f32, assets: &Assets) {
        self.time += dt;
        if self.assets.is_none() {
            self.skins = crate::note_skins::list(assets);
            self.assets = Some(assets.clone());
        }
    }

    fn skin_index(&self, settings: &Settings) -> Option<usize> {
        self.skins.iter().position(|s| s.id == settings.note_skin.skin)
    }

    fn entry(&self, settings: &Settings) -> Option<&SkinEntry> {
        self.skin_index(settings).map(|i| &self.skins[i])
    }

    /// Whether a row can be changed now.
    fn row_on(&self, row: usize, settings: &Settings) -> bool {
        let p = &settings.note_skin;
        match row {
            ROW_OVERRIDE => true,
            ROW_SKIN | ROW_PIXEL => p.override_on,
            // (Quant Notes picks the colours itself.)
            _ => p.override_on && !settings.quant_notes && self.entry(settings).is_some_and(|e| e.rgb()),
        }
    }

    fn load_hsv(&mut self, settings: &Settings) {
        let c = settings.note_skin.colors[self.note][self.part];
        let hsv = to_hsv(c);
        // A grey keeps the hue it had.
        self.hsv = if hsv[1] == 0.0 { [self.hsv[0], 0.0, hsv[2]] } else { hsv };
    }

    fn set_colour(&mut self, settings: &mut Settings, c: u32) {
        settings.note_skin.colors[self.note][self.part] = c;
        self.load_hsv(settings);
        self.changed = true;
    }

    /// The mouse on the colour picker, in the preview's coordinates
    /// (`draw_preview`'s): `pressed` / released, or a move (`None`).
    /// Dragging on the wheel picks hue and saturation; on the bar, brightness.
    pub fn mouse(&mut self, x: f32, y: f32, button: Option<bool>, settings: &mut Settings) -> bool {
        let (wx, wy, r) = (WHEEL.0, WHEEL.1, WHEEL.2);
        let (bx, by, bh) = (BAR_X, wy - r, r * 2.0);
        match button {
            Some(true) => {
                if !self.row_on(ROW_HUE, settings) {
                    return false;
                }
                let (dx, dy) = (x - wx, y - wy);
                self.drag = if dx * dx + dy * dy <= (r + 8.0) * (r + 8.0) {
                    1
                } else if x >= bx - 10.0 && x <= bx + 40.0 && y >= by - 8.0 && y <= by + bh + 8.0 {
                    2
                } else {
                    0
                };
            }
            Some(false) => {
                self.drag = 0;
                return false;
            }
            None => {}
        }
        let mut hsv = self.hsv;
        match self.drag {
            1 => {
                let (dx, dy) = (x - wx, y - wy);
                hsv[0] = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
                hsv[1] = ((dx * dx + dy * dy).sqrt() / r).clamp(0.0, 1.0);
            }
            2 => hsv[2] = (1.0 - (y - by) / bh).clamp(0.0, 1.0),
            _ => return false,
        }
        // The row follows what's being dragged.
        self.sel = if self.drag == 1 { ROW_HUE } else { ROW_BRI };
        settings.note_skin.colors[self.note][self.part] = from_hsv(hsv);
        self.hsv = hsv;
        self.changed = true;
        true
    }

    /// The Hue, Saturation and Brightness rows repeat while left or right is held.
    pub fn on_number_row(&self) -> bool {
        matches!(self.sel, ROW_HUE | ROW_SAT | ROW_BRI)
    }

    /// One step on a number row (held keys repeat it).
    pub fn step(&mut self, settings: &mut Settings, d: i32) -> bool {
        if !self.row_on(self.sel, settings) {
            return false;
        }
        let fine = self.shift;
        let mut hsv = self.hsv;
        match self.sel {
            ROW_HUE => hsv[0] = (hsv[0] + d as f32 * if fine { 1.0 } else { 5.0 }).rem_euclid(360.0),
            ROW_SAT => hsv[1] = (hsv[1] + d as f32 * if fine { 0.01 } else { 0.05 }).clamp(0.0, 1.0),
            ROW_BRI => hsv[2] = (hsv[2] + d as f32 * if fine { 0.01 } else { 0.05 }).clamp(0.0, 1.0),
            _ => return false,
        }
        settings.note_skin.colors[self.note][self.part] = from_hsv(hsv);
        self.hsv = hsv;
        self.changed = true;
        true
    }

    /// A key press: `raw` as pressed, `menu` through the UI bindings.
    pub fn key(&mut self, raw: KeyCode, menu: Option<KeyCode>, repeat: bool, settings: &mut Settings) -> SkinKey {
        if matches!(raw, KeyCode::ControlLeft | KeyCode::ControlRight) {
            self.ctrl = true;
            return SkinKey::None;
        }
        // Typing a colour: hex digits, Backspace, Enter / Escape to stop.
        if let Some(buf) = &mut self.hex {
            match raw {
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Escape => {
                    self.hex = None;
                    return SkinKey::Scroll;
                }
                KeyCode::Backspace => {
                    buf.pop();
                    return SkinKey::Scroll;
                }
                _ => {
                    let Some(ch) = hex_digit(raw) else { return SkinKey::None };
                    buf.push(ch);
                    if buf.len() == 6 {
                        let c = u32::from_str_radix(buf, 16).unwrap_or(0);
                        self.hex = None;
                        self.set_colour(settings, c);
                        return SkinKey::Changed;
                    }
                    return SkinKey::Scroll;
                }
            }
        }
        let colours_on = self.row_on(ROW_HUE, settings);
        // Ctrl+C / Ctrl+V: copy and paste the selected colour as hex (Psych's buttons).
        if self.ctrl && !repeat && colours_on {
            match raw {
                KeyCode::KeyC => {
                    let text = format!("{:06X}", settings.note_skin.colors[self.note][self.part]);
                    return if arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).is_ok() { SkinKey::Scroll } else { SkinKey::Refused };
                }
                KeyCode::KeyV => {
                    let text = arboard::Clipboard::new().ok().and_then(|mut c| c.get_text().ok()).unwrap_or_default();
                    let t = text.trim().trim_start_matches('#').trim_start_matches("0x").trim_start_matches("0X");
                    return match (t.len() == 6).then(|| u32::from_str_radix(t, 16).ok()).flatten() {
                        Some(c) => {
                            self.set_colour(settings, c);
                            SkinKey::Changed
                        }
                        None => SkinKey::Refused,
                    };
                }
                _ => {}
            }
        }
        // Psych's RESET: the selected part (Shift: the whole note).
        if raw == KeyCode::KeyR && !repeat && colours_on && !self.ctrl {
            if self.shift {
                settings.note_skin.colors[self.note] = PSYCH_ARROW_RGB[self.note];
            } else {
                settings.note_skin.colors[self.note][self.part] = PSYCH_ARROW_RGB[self.note][self.part];
            }
            self.load_hsv(settings);
            self.changed = true;
            return SkinKey::Changed;
        }
        // Typing a hex digit on the Hex Colour row starts a colour.
        if self.sel == ROW_HEX && colours_on && !repeat && !self.ctrl {
            if let Some(ch) = hex_digit(raw).filter(|_| !matches!(menu, Some(KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::ArrowUp | KeyCode::ArrowDown))) {
                self.hex = Some(ch.to_string());
                return SkinKey::Scroll;
            }
        }
        let Some(code) = menu else { return SkinKey::None };
        let cycle = |v: usize, n: usize, d: i32| (v as i32 + d).rem_euclid(n.max(1) as i32) as usize;
        match code {
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                self.sel = cycle(self.sel, ROWS.len(), if code == KeyCode::ArrowUp { -1 } else { 1 });
                SkinKey::Scroll
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                let d = if code == KeyCode::ArrowRight { 1 } else { -1 };
                if !self.row_on(self.sel, settings) {
                    return if repeat { SkinKey::None } else { SkinKey::Refused };
                }
                match self.sel {
                    ROW_OVERRIDE | ROW_PIXEL if !repeat => self.toggle(settings),
                    ROW_SKIN if !self.skins.is_empty() => {
                        let i = match self.skin_index(settings) {
                            Some(i) => cycle(i, self.skins.len(), d),
                            None => 0,
                        };
                        settings.note_skin.skin = self.skins[i].id.clone();
                        self.changed = true;
                        SkinKey::Changed
                    }
                    ROW_NOTE if !repeat => {
                        self.note = cycle(self.note, 4, d);
                        self.load_hsv(settings);
                        SkinKey::Scroll
                    }
                    ROW_PART if !repeat => {
                        self.part = cycle(self.part, 3, d);
                        self.load_hsv(settings);
                        SkinKey::Scroll
                    }
                    // The first step; holding repeats from `Options::update`.
                    ROW_HUE | ROW_SAT | ROW_BRI if !repeat => {
                        if self.step(settings, d) {
                            SkinKey::Changed
                        } else {
                            SkinKey::None
                        }
                    }
                    _ => SkinKey::None,
                }
            }
            KeyCode::Enter if !repeat => {
                if !self.row_on(self.sel, settings) {
                    return SkinKey::Refused;
                }
                match self.sel {
                    ROW_OVERRIDE | ROW_PIXEL => self.toggle(settings),
                    ROW_HEX => {
                        self.hex = Some(String::new());
                        SkinKey::Scroll
                    }
                    ROW_RESET => {
                        settings.note_skin.colors = PSYCH_ARROW_RGB;
                        self.load_hsv(settings);
                        self.changed = true;
                        SkinKey::Changed
                    }
                    _ => SkinKey::None,
                }
            }
            KeyCode::Escape if !repeat => SkinKey::Back,
            _ => SkinKey::None,
        }
    }

    pub fn key_up(&mut self, raw: KeyCode) {
        if matches!(raw, KeyCode::ControlLeft | KeyCode::ControlRight) {
            self.ctrl = false;
        }
    }

    fn toggle(&mut self, settings: &mut Settings) -> SkinKey {
        let p = &mut settings.note_skin;
        match self.sel {
            ROW_OVERRIDE => {
                p.override_on = !p.override_on;
                // A first override starts on a skin that's there.
                if p.override_on && !self.skins.iter().any(|s| s.id == p.skin) {
                    if let Some(s) = self.skins.first() {
                        p.skin = s.id.clone();
                    }
                }
            }
            _ => p.pixel_songs = !p.pixel_songs,
        }
        self.changed = true;
        SkinKey::Changed
    }

    /// Load what the preview needs for the chosen skin (once per skin).
    fn prepare_preview(&self, gfx: &mut Gfx, entry: Option<&SkinEntry>) {
        let mut pv = self.preview.borrow_mut();
        if pv.wheel.is_none() {
            pv.wheel = Some(make_wheel(gfx));
            pv.bar = Some(make_bar(gfx));
        }
        let id = entry.map(|e| e.id.clone()).unwrap_or_default();
        if pv.id == id {
            return;
        }
        pv.id = id;
        pv.sheet = None;
        pv.style = None;
        let (Some(e), Some(assets)) = (entry, &self.assets) else { return };
        match &e.source {
            Source::Sheet { png, .. } => pv.sheet = Atlas::load(gfx, &png.with_extension("")).map_err(|e| log::warn!("note skin preview: {e}")).ok(),
            Source::Style(id) => pv.style = NoteSkin::load(gfx, assets, id).map_err(|e| log::warn!("note skin preview: {e}")).ok(),
        }
    }


    /// The skin preview (receptors, notes and the colour picker), drawn on the
    /// right half of the screen.
    pub fn draw_preview(&self, gfx: &mut Gfx, fonts: &Fonts, settings: &Settings) {
        let p = &settings.note_skin;
        let entry = self.entry(settings);
        self.prepare_preview(gfx, entry);
        let colour = p.colors[self.note][self.part];
        let text = |gfx: &mut Gfx, t: &str, x: f32, y: f32, sz: f32, col: [f32; 4], right: bool| {
            if let Some(f) = &fonts.vcr {
                let w = if right { f.width(gfx, t, sz) } else { 0.0 };
                f.draw(gfx, t, x - w, y, sz, col);
            } else {
                let sc = sz / 70.0;
                let w = if right { fonts.bold.width(t, sc) } else { 0.0 };
                fonts.bold.draw(gfx, t, x - w, y, sc, col);
            }
        };
        // The preview: receptors, notes, the selected note big, and the colour picker.
        let skin_a = if p.override_on { 1.0 } else { 0.35 };
        let pick_a = if self.row_on(ROW_HUE, settings) { 1.0 } else { 0.3 };
        let pv = self.preview.borrow();
        let xs = |l: usize| 760.0 + l as f32 * 125.0;
        let rgb = entry.is_some_and(|e| e.rgb());
        let shader = if rgb { gfx.shader_program(crate::gfx::builtin_shaders::RGB_PALETTE_SHADER, false).ok() } else { None };
        let with_palette = |gfx: &mut Gfx, lane: usize, f: &mut dyn FnMut(&mut Gfx)| {
            let mut params = crate::gfx::shader::ShaderParams::default();
            // Quant Notes: a 4th, an 8th, a 12th and a 16th.
            let pal = if settings.quant_notes { crate::notestyle::quant_palette(lane) } else { p.colors[lane].map(rgb_of) };
            for (name, c) in ["rCol", "gCol", "bCol"].iter().zip(pal) {
                params.set(name, c.iter().map(|v| *v as f64).collect());
            }
            if let Some(id) = shader {
                gfx.set_shader(Some((id, &params, Default::default())));
            }
            f(gfx);
            if shader.is_some() {
                gfx.set_shader(None);
            }
        };
        if let Some(at) = &pv.sheet {
            let first = |prefix: &str| at.prefix(prefix).frames.first().copied();
            for lane in 0..4 {
                let (c, d) = (COLOURS[lane], DIRS[lane]);
                // Receptors: the selected note confirmed (coloured), the rest static.
                let selected = settings.quant_notes || (lane == self.note && pick_a > 0.5);
                let confirm = first(&format!("{d} confirm"));
                let stat = first(&format!("arrow{}", d.to_uppercase())).or_else(|| first(&format!("{d} static")));
                match (selected, confirm, stat) {
                    (true, Some(f), _) => with_palette(gfx, lane, &mut |gfx| at.draw_centered_xf(gfx, f, xs(lane), 130.0, 0.7, 0.7, 0.0, [1.0, 1.0, 1.0, skin_a])),
                    (_, _, Some(f)) => at.draw_centered_xf(gfx, f, xs(lane), 130.0, 0.7, 0.7, 0.0, [1.0, 1.0, 1.0, skin_a]),
                    _ => {}
                }
                if let Some(f) = first(&format!("{c}0")).or_else(|| first(c)) {
                    with_palette(gfx, lane, &mut |gfx| at.draw_centered_xf(gfx, f, xs(lane), 260.0, 0.7, 0.7, 0.0, [1.0, 1.0, 1.0, skin_a]));
                    if lane == self.note {
                        with_palette(gfx, lane, &mut |gfx| at.draw_centered_xf(gfx, f, 1130.0, 480.0, 1.1, 1.1, 0.0, [1.0, 1.0, 1.0, skin_a]));
                    }
                }
            }
        } else if let Some(sk) = &pv.style {
            for lane in 0..4 {
                sk.draw_receptor(gfx, lane, if lane == self.note { 2 } else { 0 }, 0.0, xs(lane), 130.0, skin_a);
                sk.notes.draw_centered_xf(gfx, sk.note_frames[lane], xs(lane), 260.0, sk.note_scale, sk.note_scale, 0.0, [1.0, 1.0, 1.0, skin_a]);
            }
            sk.notes.draw_centered_xf(gfx, sk.note_frames[self.note], 1130.0, 480.0, sk.note_scale * 1.6, sk.note_scale * 1.6, 0.0, [1.0, 1.0, 1.0, skin_a]);
        } else {
            text(gfx, "No preview", 960.0, 200.0, 24.0, [1.0, 1.0, 1.0, 0.6], false);
        }

        // Psych's colour wheel (hue around, saturation out) and brightness bar.
        let (wx, wy, r) = WHEEL;
        if let Some(w) = pv.wheel {
            let v = self.hsv[2].max(0.15);
            gfx.image(w, [0.0, 0.0, 256.0, 256.0], wx - r, wy - r, r * 2.0, r * 2.0, [v, v, v, pick_a]);
            let a = self.hsv[0].to_radians();
            let (mx, my) = (wx + a.sin() * r * self.hsv[1], wy - a.cos() * r * self.hsv[1]);
            gfx.rect(mx - 6.0, my - 6.0, 12.0, 12.0, [0.0, 0.0, 0.0, pick_a]);
            gfx.rect(mx - 4.0, my - 4.0, 8.0, 8.0, [1.0, 1.0, 1.0, pick_a]);
        }
        if let Some(b) = pv.bar {
            let (bx, by, bh) = (BAR_X, wy - r, r * 2.0);
            gfx.image(b, [0.0, 0.0, 1.0, 256.0], bx, by, 30.0, bh, [1.0, 1.0, 1.0, pick_a]);
            let y = by + bh * (1.0 - self.hsv[2]);
            gfx.rect(bx - 8.0, y - 3.0, 46.0, 6.0, [1.0, 1.0, 1.0, pick_a]);
        }
        if settings.quant_notes {
            text(gfx, "Quant Notes is on: it picks the colours.", 700.0, 640.0, 20.0, [1.0, 0.9, 0.5, 1.0], false);
            return;
        }
        let [r0, g0, b0] = rgb_of(colour);
        text(gfx, &format!("R {:.0}  G {:.0}  B {:.0}", r0 * 255.0, g0 * 255.0, b0 * 255.0), 700.0, 640.0, 20.0, [1.0, 1.0, 1.0, 0.8 * pick_a], false);
        text(gfx, &format!("{} {}", NOTES[self.note], PARTS[self.part]), 1070.0, 640.0, 20.0, [1.0, 1.0, 1.0, 0.8 * pick_a], false);
    }
}

/// The colour wheel's middle and radius, and the brightness bar's left edge.
const WHEEL: (f32, f32, f32) = (800.0, 480.0, 110.0);
const BAR_X: f32 = 940.0;

fn hex_digit(k: KeyCode) -> Option<char> {
    use KeyCode::*;
    Some(match k {
        Digit0 | Numpad0 => '0',
        Digit1 | Numpad1 => '1',
        Digit2 | Numpad2 => '2',
        Digit3 | Numpad3 => '3',
        Digit4 | Numpad4 => '4',
        Digit5 | Numpad5 => '5',
        Digit6 | Numpad6 => '6',
        Digit7 | Numpad7 => '7',
        Digit8 | Numpad8 => '8',
        Digit9 | Numpad9 => '9',
        KeyA => 'A',
        KeyB => 'B',
        KeyC => 'C',
        KeyD => 'D',
        KeyE => 'E',
        KeyF => 'F',
        _ => return None,
    })
}

/// A 256 px hue / saturation wheel (hue clockwise from the top, saturation
/// outwards), full brightness; tinted darker for lower brightness.
fn make_wheel(gfx: &mut Gfx) -> TexId {
    let n = 256u32;
    let mut img = image::RgbaImage::new(n, n);
    let c = n as f32 / 2.0;
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
        let d = (dx * dx + dy * dy).sqrt() / c;
        if d > 1.0 {
            continue;
        }
        let hue = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
        let col = from_hsv([hue, d, 1.0]);
        let edge = ((1.0 - d) * c).clamp(0.0, 1.0);
        p.0 = [(col >> 16) as u8, (col >> 8) as u8, col as u8, (edge * 255.0) as u8];
    }
    gfx.upload_rgba(n, n, &img)
}

/// The brightness bar: white at the top to black at the bottom.
fn make_bar(gfx: &mut Gfx) -> TexId {
    let mut img = image::RgbaImage::new(1, 256);
    for y in 0..256u32 {
        let v = 255 - y as u8;
        img.put_pixel(0, y, image::Rgba([v, v, v, 255]));
    }
    gfx.upload_rgba(1, 256, &img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips() {
        for c in [0xC24B99, 0x00FFFF, 0x12FA05, 0xF9393F, 0xFFFFFF, 0x3C1F56, 0x000000] {
            let back = from_hsv(to_hsv(c));
            let d = |s: u32| ((c >> s) & 0xFF) as i32 - ((back >> s) & 0xFF) as i32;
            assert!(d(16).abs() <= 1 && d(8).abs() <= 1 && d(0).abs() <= 1, "{c:06X} -> {back:06X}");
        }
    }
}
