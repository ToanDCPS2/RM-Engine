//! New: Options > STRUMLINE POSITION. Moves the strumlines (and the notes
//! that travel to them) for each HUD separately: a whole strumline, both at
//! once, or one lane at a time. The preview draws the receptors where they'll
//! be in a song.

use winit::keyboard::KeyCode;

use crate::gfx::{Gfx, VIEW_H, VIEW_W};
use crate::play::NoteSkin;
use crate::settings::{Settings, StrumOffsets, HUD_NAMES};

use super::Fonts;

const SIDES: [&str; 3] = ["Player", "Opponent", "Both"];
const TARGETS: [&str; 5] = ["Whole Strumline", "Left Note", "Down Note", "Up Note", "Right Note"];
const ROWS: [&str; 7] = ["HUD", "Strumline", "Move", "X Offset", "Y Offset", "Reset Selection", "Reset This HUD"];
const ROW_X: usize = 3;
const ROW_Y: usize = 4;
const ROW_RESET: usize = 5;
const ROW_RESET_HUD: usize = 6;
/// How far an offset may go (px).
const LIMIT: f32 = 600.0;

// The play screen's lane layout (`play.rs`).
const STRUMLINE_SIZE: f32 = 104.0;
const NOTE_SPACING: f32 = STRUMLINE_SIZE + 8.0;
const STRUMLINE_X_OFFSET: f32 = 48.0;
const FOREVER_ARROW_W: [f32; 4] = [153.0, 156.0, 157.0, 152.0];

/// What a key did.
pub enum StrumKey {
    None,
    /// Moved the selection or changed a choice (scroll sound).
    Scroll,
    /// Changed an offset (settings need saving).
    Changed,
    Back,
}

pub struct StrumPos {
    sel: usize,
    hud: usize,
    side: usize,
    target: usize,
    /// Shift held: steps of 10 px.
    pub shift: bool,
    time: f32,
}

impl StrumPos {
    pub fn new(settings: &Settings) -> Self {
        Self { sel: 0, hud: settings.hud_index(), side: 0, target: 0, shift: false, time: 0.0 }
    }

    pub fn update(&mut self, dt: f32) {
        self.time += dt;
    }

    /// The X / Y rows repeat while left or right is held.
    pub fn on_number_row(&self) -> bool {
        self.sel == ROW_X || self.sel == ROW_Y
    }

    fn sides(&self) -> &'static [usize] {
        match self.side {
            0 => &[0],
            1 => &[1],
            _ => &[0, 1],
        }
    }

    fn value(&self, o: &StrumOffsets, side: usize) -> [f32; 2] {
        if self.target == 0 {
            o.side[side]
        } else {
            o.lanes[side][self.target - 1]
        }
    }

    fn value_mut<'a>(&self, o: &'a mut StrumOffsets, side: usize) -> &'a mut [f32; 2] {
        if self.target == 0 {
            &mut o.side[side]
        } else {
            &mut o.lanes[side][self.target - 1]
        }
    }

    /// Left (-1) or right (+1) on the X / Y rows.
    pub fn step(&mut self, settings: &mut Settings, dir: i32) -> bool {
        let axis = match self.sel {
            ROW_X => 0,
            ROW_Y => 1,
            _ => return false,
        };
        let by = dir as f32 * if self.shift { 10.0 } else { 1.0 };
        let mut changed = false;
        for &side in self.sides() {
            let v = self.value_mut(&mut settings.strum_offsets[self.hud], side);
            let n = (v[axis] + by).clamp(-LIMIT, LIMIT);
            if n != v[axis] {
                v[axis] = n;
                changed = true;
            }
        }
        changed
    }

    pub fn key(&mut self, code: KeyCode, repeat: bool, settings: &mut Settings) -> StrumKey {
        let cycle = |v: usize, n: usize, d: i32| (v as i32 + d).rem_euclid(n as i32) as usize;
        match code {
            KeyCode::ArrowUp | KeyCode::ArrowDown => {
                self.sel = cycle(self.sel, ROWS.len(), if code == KeyCode::ArrowUp { -1 } else { 1 });
                StrumKey::Scroll
            }
            KeyCode::ArrowLeft | KeyCode::ArrowRight => {
                let d = if code == KeyCode::ArrowRight { 1 } else { -1 };
                match self.sel {
                    0 if !repeat => {
                        self.hud = cycle(self.hud, HUD_NAMES.len(), d);
                        StrumKey::Scroll
                    }
                    1 if !repeat => {
                        self.side = cycle(self.side, SIDES.len(), d);
                        StrumKey::Scroll
                    }
                    2 if !repeat => {
                        self.target = cycle(self.target, TARGETS.len(), d);
                        StrumKey::Scroll
                    }
                    // The first step; holding repeats from `Options::update`.
                    ROW_X | ROW_Y if !repeat => {
                        if self.step(settings, d) {
                            StrumKey::Changed
                        } else {
                            StrumKey::None
                        }
                    }
                    _ => StrumKey::None,
                }
            }
            KeyCode::Enter if !repeat => match self.sel {
                ROW_RESET => {
                    for &side in self.sides() {
                        *self.value_mut(&mut settings.strum_offsets[self.hud], side) = [0.0; 2];
                    }
                    StrumKey::Changed
                }
                ROW_RESET_HUD => {
                    settings.strum_offsets[self.hud] = StrumOffsets::default();
                    StrumKey::Changed
                }
                _ => StrumKey::None,
            },
            KeyCode::Escape if !repeat => StrumKey::Back,
            _ => StrumKey::None,
        }
    }

    /// Where lane `lane` of strumline `side` sits on `hud` with no offset:
    /// its receptor's middle, as the play screen places it.
    fn base_pos(hud: usize, side: usize, lane: usize, settings: &Settings) -> [f32; 2] {
        let down = settings.downscroll || settings.note_highway;
        let i = lane as f32;
        let lane_c = |left: f32| left + i * NOTE_SPACING + STRUMLINE_SIZE / 2.0;
        let middle = settings.middlescroll;
        // Forever Engine's own placement (not with middlescroll).
        if hud == 3 && !middle {
            let mid = -25.0 - 2.0 * NOTE_SPACING + NOTE_SPACING * i + FOREVER_ARROW_W[lane] / 2.0;
            let x = if side == 0 { VIEW_W * 0.75 } else { VIEW_W * 0.25 } + mid;
            let top = if down { VIEW_H - 175.0 } else { 25.0 };
            return [x, top + 155.0 / 2.0];
        }
        let x = if middle {
            if side == 0 {
                lane_c((VIEW_W - 4.0 * NOTE_SPACING) / 2.0)
            } else if lane < 2 {
                lane_c(STRUMLINE_X_OFFSET)
            } else {
                lane_c(VIEW_W - STRUMLINE_X_OFFSET - 4.0 * NOTE_SPACING)
            }
        } else {
            let dx = if hud == 1 { 44.0 } else { 0.0 };
            let left = if side == 0 { VIEW_W / 2.0 + STRUMLINE_X_OFFSET } else { STRUMLINE_X_OFFSET };
            lane_c(left + dx)
        };
        let y = match hud {
            // Psych: the receptors' top at 50 (or `height - 150`).
            1 => {
                if down {
                    VIEW_H - 150.0 + 55.0
                } else {
                    105.0
                }
            }
            // Leather: centred on 100 (or `height - 100`).
            2 => {
                if down {
                    VIEW_H - 100.0
                } else {
                    100.0
                }
            }
            _ => {
                if down {
                    VIEW_H - 76.0
                } else {
                    76.0
                }
            }
        };
        [x, y]
    }

    pub fn draw(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings) {
        let o = &settings.strum_offsets[self.hud];
        let pulse = 0.65 + 0.35 * (self.time * 6.0).sin();
        // The preview: both strumlines where they'll be, the selection pulsing.
        gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.0, 0.0, 0.0, 0.45]);
        for side in 0..2 {
            for lane in 0..4 {
                let [bx, by] = Self::base_pos(self.hud, side, lane, settings);
                let [dx, dy] = o.lane(side, lane);
                let chosen = self.sides().contains(&side) && (self.target == 0 || self.target - 1 == lane);
                let mut a = if chosen { pulse } else { 0.45 };
                if settings.middlescroll && side == 1 {
                    a *= 0.6;
                }
                skin.draw_receptor(gfx, lane, 0, 0.0, bx + dx, by + dy, a);
            }
        }

        // The rows, in a panel across the middle (VCR OSD Mono, or the bold
        // alphabet small if the import didn't extract it).
        let size = 26.0;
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
        let (px, pw, top, gap) = (VIEW_W / 2.0 - 360.0, 720.0, 250.0, 40.0);
        let panel_h = gap * ROWS.len() as f32 + if self.hud != settings.hud_index() { 140.0 } else { 116.0 };
        gfx.rect(px, top - 70.0, pw, panel_h, [0.0, 0.0, 0.0, 0.75]);
        fonts.bold.draw_centered(gfx, "STRUMLINE POSITION", VIEW_W / 2.0, top - 60.0, 0.6, [1.0, 1.0, 1.0, 1.0]);
        let shown = self.value(o, if self.side == 1 { 1 } else { 0 });
        for (i, name) in ROWS.iter().enumerate() {
            let y = top + i as f32 * gap;
            let on = i == self.sel;
            let col = if on { [1.0, 0.85, 0.3, 1.0] } else { [1.0, 1.0, 1.0, 0.8] };
            if on {
                gfx.rect(px + 16.0, y - 6.0, pw - 32.0, gap - 2.0, [1.0, 1.0, 1.0, 0.08]);
            }
            text(gfx, name, px + 40.0, y, size, col, false);
            let value = match i {
                0 => format!("< {} >", HUD_NAMES[self.hud]),
                1 => format!("< {} >", SIDES[self.side]),
                2 => format!("< {} >", TARGETS[self.target]),
                ROW_X => format!("< {:+} px >", shown[0] as i32),
                ROW_Y => format!("< {:+} px >", shown[1] as i32),
                _ if on => "Press Enter".to_owned(),
                _ => String::new(),
            };
            text(gfx, &value, px + pw - 40.0, y, size, col, true);
        }
        let foot = top + gap * ROWS.len() as f32 + 8.0;
        let hint = "Arrows: choose / change    Shift: 10 px    Esc: back";
        text(gfx, hint, px + 40.0, foot, 20.0, [1.0, 1.0, 1.0, 0.6], false);
        if self.hud != settings.hud_index() {
            let note = format!("The {} HUD isn't on (Options > RM Engine).", HUD_NAMES[self.hud]);
            text(gfx, &note, px + 40.0, foot + 28.0, 20.0, [1.0, 0.75, 0.4, 0.95], false);
        }
    }
}
