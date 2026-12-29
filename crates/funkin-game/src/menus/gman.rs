//! An easter egg: type "gman" on the settings' HUD page and a friend's
//! Minecraft skin pops up, spins round and drops away again.

use std::sync::Arc;

use winit::keyboard::KeyCode;

use crate::audio::{Audio, Pcm};
use crate::gfx::{Gfx, TexId};

const WORD: [KeyCode; 4] = [KeyCode::KeyG, KeyCode::KeyM, KeyCode::KeyA, KeyCode::KeyN];
/// Longest wait between two letters, and how long he stays (seconds).
const GAP: f32 = 1.5;
const STAY: f32 = 3.6;
/// Screen pixels per skin pixel.
const SIZE: f32 = 13.0;

/// A part of the body: its size, where its box is on the skin, its middle
/// (y down from the top of the head), and how it swings (-1, 0, 1).
struct Part {
    size: [f32; 3],
    skin: [f32; 2],
    at: [f32; 2],
    swing: f32,
}

const PARTS: [Part; 6] = [
    Part { size: [8.0, 8.0, 8.0], skin: [0.0, 0.0], at: [0.0, 4.0], swing: 0.0 },
    Part { size: [8.0, 12.0, 4.0], skin: [16.0, 16.0], at: [0.0, 14.0], swing: 0.0 },
    Part { size: [4.0, 12.0, 4.0], skin: [40.0, 16.0], at: [-6.0, 14.0], swing: 1.0 },
    Part { size: [4.0, 12.0, 4.0], skin: [32.0, 48.0], at: [6.0, 14.0], swing: -1.0 },
    Part { size: [4.0, 12.0, 4.0], skin: [0.0, 16.0], at: [-2.0, 26.0], swing: -1.0 },
    Part { size: [4.0, 12.0, 4.0], skin: [16.0, 48.0], at: [2.0, 26.0], swing: 1.0 },
];

pub struct Gman {
    tex: Option<TexId>,
    sound: Arc<Pcm>,
    /// Letters typed so far, and when the last one was.
    typed: usize,
    last: f32,
    shown: Option<f32>,
}

impl Gman {
    pub fn new(gfx: &mut Gfx) -> Self {
        let tex = image::load_from_memory(include_bytes!("gman.png")).ok().map(|i| {
            let i = i.to_rgba8();
            gfx.upload_rgba_filtered(i.width(), i.height(), &i, false)
        });
        Self { tex, sound: Arc::new(sound()), typed: 0, last: 0.0, shown: None }
    }

    /// A key on the HUD page. True: it's part of the word, so not for the menu.
    pub fn key(&mut self, k: KeyCode, now: f32, audio: &Audio, volume: f32) -> bool {
        if now - self.last > GAP {
            self.typed = 0;
        }
        self.typed = if k == WORD[self.typed] { self.typed + 1 } else { (k == WORD[0]) as usize };
        self.last = now;
        let used = self.typed > 0;
        if self.typed == WORD.len() {
            self.typed = 0;
            if self.shown.is_none_or(|t| now - t > STAY) {
                self.shown = Some(now);
                audio.play_sfx(self.sound.clone(), volume);
            }
        }
        used
    }

    pub fn draw(&self, gfx: &mut Gfx, now: f32) {
        let (Some(tex), Some(t)) = (self.tex, self.shown.map(|s| now - s)) else { return };
        if t > STAY {
            return;
        }
        // Up past the edge with a wobble, and down again.
        let rise = 1.0 - (-7.0 * t).exp() * (11.0 * t).cos();
        let drop = ((t - (STAY - 0.45)) / 0.45).clamp(0.0, 1.0);
        let y = 720.0 - 440.0 * rise + 480.0 * drop * drop;
        // One whole turn, easing in and out, between looking left and right.
        let u = ((t - 0.9) / 1.3).clamp(0.0, 1.0);
        let yaw = (t * 5.0).sin() * 0.35 + u * u * (3.0 - 2.0 * u) * std::f32::consts::TAU;
        let swing = (t * 13.0).sin() * 0.7;
        self.figure(gfx, tex, [1000.0, y], yaw, swing);
    }

    fn figure(&self, gfx: &mut Gfx, tex: TexId, at: [f32; 2], yaw: f32, swing: f32) {
        let (ys, yc) = yaw.sin_cos();
        let (ps, pc) = 0.18f32.sin_cos();
        // x right, y down, z towards the player.
        let turn = |[x, y, z]: [f32; 3]| {
            let (x, z) = (x * yc + z * ys, z * yc - x * ys);
            [x, y * pc + z * ps, z * pc - y * ps]
        };
        let mut parts: Vec<(f32, &Part)> = PARTS.iter().map(|p| (turn([p.at[0], p.at[1] - 16.0, 0.0])[2], p)).collect();
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, p) in parts {
            let [w, h, d] = p.size;
            let [u, v] = p.skin;
            let (ss, sc) = (swing * p.swing).sin_cos();
            // A limb turns about its top end.
            let place = |[x, y, z]: [f32; 3]| {
                let top = p.at[1] - h / 2.0 + if p.swing != 0.0 { 2.0 } else { 0.0 };
                let y0 = p.at[1] + y * h / 2.0 - top;
                let z0 = z * d / 2.0;
                turn([p.at[0] + x * w / 2.0, top + y0 * sc - z0 * ss - 16.0, z0 * sc + y0 * ss])
            };
            // Each side: where it is on the skin, its corners as the skin has them, its light.
            let sides: [([f32; 4], [[f32; 3]; 4], f32); 6] = [
                ([u + d, v, w, d], [[-1., -1., -1.], [1., -1., -1.], [1., -1., 1.], [-1., -1., 1.]], 1.0),
                ([u + d + w, v, w, d], [[-1., 1., 1.], [1., 1., 1.], [1., 1., -1.], [-1., 1., -1.]], 0.55),
                ([u, v + d, d, h], [[-1., -1., -1.], [-1., -1., 1.], [-1., 1., 1.], [-1., 1., -1.]], 0.75),
                ([u + d, v + d, w, h], [[-1., -1., 1.], [1., -1., 1.], [1., 1., 1.], [-1., 1., 1.]], 0.95),
                ([u + d + w, v + d, d, h], [[1., -1., 1.], [1., -1., -1.], [1., 1., -1.], [1., 1., 1.]], 0.75),
                ([u + d + w + d, v + d, w, h], [[1., -1., -1.], [-1., -1., -1.], [-1., 1., -1.], [1., 1., -1.]], 0.85),
            ];
            for (src, corners, light) in sides {
                let q = corners.map(|c| {
                    let [x, y, _] = place(c);
                    [at[0] + x * SIZE, at[1] + (y + 16.0) * SIZE]
                });
                // Only the sides facing us.
                let area = (q[1][0] - q[0][0]) * (q[3][1] - q[0][1]) - (q[1][1] - q[0][1]) * (q[3][0] - q[0][0]);
                if area > 0.0 {
                    gfx.quad(tex, src, q, [light, light, light, 1.0]);
                }
            }
        }
    }
}

/// A springy "boing", then two honks as he turns.
fn sound() -> Pcm {
    let rate = 44100u32;
    let n = (rate as f32 * 1.75) as usize;
    let (mut spring, mut horn) = (0.0f32, 0.0f32);
    let mut samples = Vec::with_capacity(n * 2);
    for i in 0..n {
        let t = i as f32 / rate as f32;
        let f = 190.0 + 330.0 * t.min(0.8) + 90.0 * (t * 60.0).sin() * (-3.0 * t).exp();
        spring = (spring + f / rate as f32).fract();
        let s = (spring * std::f32::consts::TAU).sin();
        let mut out = (s + 0.4 * s * s * s) * (-4.5 * t).exp() * (t * 200.0).min(1.0) * 0.5;
        for (at, pitch) in [(1.05, 330.0), (1.35, 262.0)] {
            let h: f32 = t - at;
            if (0.0..0.24).contains(&h) {
                horn = (horn + pitch * (1.0 + 0.12 * (-25.0 * h).exp()) / rate as f32).fract();
                // A few overtones: a clown's horn rather than a buzzer.
                let tone: f32 = [(1.0, 0.6), (2.0, 0.8), (3.0, 0.7), (4.0, 0.35), (5.0, 0.2)].iter().map(|(k, a)| a * (horn * std::f32::consts::TAU * k).sin()).sum();
                out += tone * 0.2 * (h * 120.0).min(1.0) * ((0.24 - h) * 30.0).min(1.0);
            }
        }
        samples.extend([out.clamp(-1.0, 1.0); 2]);
    }
    Pcm { samples, rate }
}
