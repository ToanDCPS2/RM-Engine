//! The 2 and 3 of the options' names ("3D Graphics"): the menu's big letters
//! come without digits. Drawn here in the same marker look, in the gap the
//! letters leave for a character they don't have.

use crate::gfx::{Gfx, TexId, VIEW_W};

use super::Fonts;

/// A character's size in the letters' own units, with room for its outline.
const W: f32 = 48.0;
const H: f32 = 74.0;
const FINE: f32 = 2.0;

const TWO: &[[f32; 2]] = &[[12.0, 22.0], [15.0, 14.0], [24.0, 10.5], [33.0, 14.5], [35.0, 24.0], [30.0, 35.0], [20.0, 47.0], [12.0, 60.0], [24.0, 59.0], [37.0, 60.5]];
const THREE: &[[f32; 2]] = &[[12.0, 14.0], [23.0, 11.0], [34.0, 14.5], [35.0, 24.0], [29.0, 32.0], [20.0, 34.0], [30.0, 37.0], [36.5, 46.0], [33.0, 57.0], [22.0, 61.5], [11.0, 57.0]];

pub struct BigDigits([TexId; 2]);

impl BigDigits {
    pub fn new(gfx: &mut Gfx) -> Self {
        Self([TWO, THREE].map(|line| {
            let (w, h) = ((W * FINE) as u32, (H * FINE) as u32);
            let mut px = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                for x in 0..w {
                    let p = [(x as f32 + 0.5) / FINE, (y as f32 + 0.5) / FINE];
                    let d = line.windows(2).map(|s| away(p, s[0], s[1])).fold(f32::MAX, f32::min);
                    let cover = |r: f32| ((r - d) * FINE + 0.5).clamp(0.0, 1.0);
                    let white = (cover(5.2) * 255.0) as u8;
                    px.extend([white, white, white, (cover(9.6) * 255.0) as u8]);
                }
            }
            gfx.upload_rgba(w, h, &px)
        }))
    }

    /// `Font::draw` in the big letters, with these digits in their gaps.
    pub fn draw(&self, gfx: &mut Gfx, fonts: &Fonts, text: &str, x: f32, y: f32, scale: f32, color: [f32; 4]) {
        let bold = &fonts.bold;
        bold.draw(gfx, text, x, y, scale, color);
        let mut at = x;
        for c in text.chars() {
            let gap = bold.glyph_width(c) * scale;
            if let Some(i) = ['2', '3'].iter().position(|d| *d == c) {
                let k = bold.max_height.min(H) / H * scale;
                let left = at + (gap - W * k) / 2.0;
                if left < VIEW_W {
                    gfx.image(self.0[i], [0.0, 0.0, W * FINE, H * FINE], left, y + bold.max_height * scale - H * k, W * k, H * k, color);
                }
            }
            at += gap;
        }
    }
}

fn away(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let t = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1])).clamp(0.0, 1.0);
    (q[0] - d[0] * t).hypot(q[1] - d[1] * t)
}
