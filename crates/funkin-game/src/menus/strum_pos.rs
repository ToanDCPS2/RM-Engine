//! New: Options > STRUMLINE POSITION. Moves the strumlines (and the notes
//! that travel to them): a whole strumline, both at once, or one lane at a
//! time. The preview draws the receptors where they'll
//! be in a song.

use winit::keyboard::KeyCode;

use crate::gfx::{VIEW_H, VIEW_W};
use crate::settings::{Settings, StrumOffsets};


const SIDES: [&str; 3] = ["Player", "Opponent", "Both"];
const TARGETS: [&str; 5] = ["Whole Strumline", "Left Note", "Down Note", "Up Note", "Right Note"];
const ROWS: [&str; 6] = ["Strumline", "Move", "X Offset", "Y Offset", "Reset Selection", "Reset All"];
const ROW_X: usize = 2;
const ROW_Y: usize = 3;
const ROW_RESET: usize = 4;
const ROW_RESET_ALL: usize = 5;
/// How far an offset may go (px).
const LIMIT: f32 = 600.0;

// The play screen's lane layout (`play.rs`).
const STRUMLINE_SIZE: f32 = 104.0;
const NOTE_SPACING: f32 = STRUMLINE_SIZE + 8.0;
const STRUMLINE_X_OFFSET: f32 = 48.0;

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
    side: usize,
    target: usize,
    /// Shift held: steps of 10 px.
    pub shift: bool,
    time: f32,
}

impl StrumPos {
    pub fn new(_settings: &Settings) -> Self {
        Self { sel: 0, side: 0, target: 0, shift: false, time: 0.0 }
    }

    pub fn update(&mut self, dt: f32) {
        self.time += dt;
    }

    pub fn sel(&self) -> usize {
        self.sel
    }

    pub fn set_sel(&mut self, i: usize) {
        self.sel = i.min(ROWS.len() - 1);
    }

    /// The rows as the options list shows them: name, value, description, and
    /// whether Enter runs it (otherwise left / right change it).
    pub fn ui_rows(&self, settings: &Settings) -> Vec<(String, String, &'static str, bool)> {
        let o = &settings.strum_offset;
        let shown = self.value(o, if self.side == 1 { 1 } else { 0 });
        const DESC: [&str; 6] = [
            "Move your strumline, the opponent's, or both at once.",
            "Move a whole strumline, or one lane at a time.",
            "Moves the selection left and right. Hold Shift for 10 px steps.",
            "Moves the selection up and down. Hold Shift for 10 px steps.",
            "Puts the selection back where it started.",
            "Puts every strumline back where it started.",
        ];
        ROWS.iter()
            .enumerate()
            .map(|(i, n)| {
                let v = match i {
                    0 => SIDES[self.side].to_owned(),
                    1 => TARGETS[self.target].to_owned(),
                    ROW_X => format!("{:+} px", shown[0] as i32),
                    ROW_Y => format!("{:+} px", shown[1] as i32),
                    _ => String::new(),
                };
                ((*n).to_owned(), v, DESC[i], i >= ROW_RESET)
            })
            .collect()
    }

    /// What the preview points out: the strumlines (player, opponent) and
    /// the lane (`None`: all four).
    pub fn highlight(&self) -> ([bool; 2], Option<usize>) {
        let s = self.sides();
        ([s.contains(&0), s.contains(&1)], (self.target > 0).then(|| self.target - 1))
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
            let v = self.value_mut(&mut settings.strum_offset, side);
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
                        self.side = cycle(self.side, SIDES.len(), d);
                        StrumKey::Scroll
                    }
                    1 if !repeat => {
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
                        *self.value_mut(&mut settings.strum_offset, side) = [0.0; 2];
                    }
                    StrumKey::Changed
                }
                ROW_RESET_ALL => {
                    settings.strum_offset = StrumOffsets::default();
                    StrumKey::Changed
                }
                _ => StrumKey::None,
            },
            KeyCode::Escape if !repeat => StrumKey::Back,
            _ => StrumKey::None,
        }
    }

    /// Where lane `lane` of strumline `side` sits with no offset: its
    /// receptor's middle, as the play screen places it. With the time bar
    /// on, the strumlines sit lower so it fits above them.
    pub(crate) fn base_pos(side: usize, lane: usize, settings: &Settings) -> [f32; 2] {
        let down = settings.downscroll || settings.note_highway;
        let i = lane as f32;
        let lane_c = |left: f32| left + i * NOTE_SPACING + STRUMLINE_SIZE / 2.0;
        let x = if settings.middlescroll {
            if side == 0 {
                lane_c((VIEW_W - 4.0 * NOTE_SPACING) / 2.0)
            } else if lane < 2 {
                lane_c(STRUMLINE_X_OFFSET)
            } else {
                lane_c(VIEW_W - STRUMLINE_X_OFFSET - 4.0 * NOTE_SPACING)
            }
        } else {
            lane_c(if side == 0 { VIEW_W / 2.0 + STRUMLINE_X_OFFSET } else { STRUMLINE_X_OFFSET })
        };
        let y = match (settings.time_bar != 0, down) {
            // The receptors' top at 50 (or `height - 190`).
            (true, true) => VIEW_H - 190.0 + 55.0,
            (true, false) => 105.0,
            (false, true) => VIEW_H - 76.0,
            (false, false) => 76.0,
        };
        [x, y]
    }
}
