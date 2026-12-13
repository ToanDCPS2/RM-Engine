//! The RM Engine logo, painted in code (no image files): big, bouncy
//! lettering, "RM" stacked over "ENGINE", each letter tilted its own way, in
//! painted chrome with rust eating in from the bottom, a polished steel rim, a
//! thick black outline and a rusted-iron 3D extrude, on a transparent
//! background. Plus a dim backdrop for the setup screen and launcher.

use std::path::PathBuf;

pub const LOGO_W: u32 = 760;
pub const LOGO_H: u32 = 476;

// ---------- small math helpers ----------

fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp01((x - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn scale(c: [f32; 3], k: f32) -> [f32; 3] {
    [c[0] * k, c[1] * k, c[2] * k]
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(xi, yi, seed);
    let b = hash(xi + 1, yi, seed);
    let c = hash(xi, yi + 1, seed);
    let d = hash(xi + 1, yi + 1, seed);
    let top = a + (b - a) * sx;
    let bot = c + (d - c) * sx;
    top + (bot - top) * sy
}

fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    let (mut sum, mut amp, mut f, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..5 {
        sum += amp * value_noise(x * f, y * f, seed + o);
        norm += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    sum / norm
}

/// Rust over metal: `shade` is the lighting (0..1+), `(x, y)` the surface
/// position for the noise, `amount` biases how corroded it is.
fn rusty(base: [f32; 3], shade: f32, x: f32, y: f32, amount: f32) -> [f32; 3] {
    let n = fbm(x * 0.018, y * 0.018, 7) * 0.75 + fbm(x * 0.07, y * 0.07, 11) * 0.25;
    let r = smoothstep(0.52 - amount, 0.68 - amount, n);
    let tone = fbm(x * 0.05 + 40.0, y * 0.05, 3);
    let rust = mix([0.30, 0.11, 0.04], [0.80, 0.38, 0.12], tone);
    let rust = mix(rust, [0.55, 0.20, 0.06], smoothstep(0.6, 0.9, fbm(x * 0.2, y * 0.2, 5)) * 0.6);
    // Pitting: tiny dark specks in the rust.
    let pit = if hash((x * 0.7) as i32, (y * 0.7) as i32, 9) > 0.975 { 0.55 } else { 1.0 };
    let metal = scale(base, shade);
    let corroded = scale(rust, (0.35 + 0.75 * shade) * pit);
    mix(metal, corroded, r)
}

struct Canvas {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: u32, h: u32) -> Self {
        Self { w: w as usize, h: h as usize, px: vec![[0.0; 4]; (w * h) as usize] }
    }

    /// Alpha-composite `c` with coverage `a` over pixel `(x, y)`.
    fn over(&mut self, x: usize, y: usize, c: [f32; 3], a: f32) {
        if a <= 0.0 {
            return;
        }
        let p = &mut self.px[y * self.w + x];
        let out_a = a + p[3] * (1.0 - a);
        if out_a <= 0.0 {
            return;
        }
        for i in 0..3 {
            p[i] = (c[i] * a + p[i] * p[3] * (1.0 - a)) / out_a;
        }
        p[3] = out_a;
    }

    fn to_rgba(&self) -> Vec<u8> {
        self.px
            .iter()
            .flat_map(|p| [(clamp01(p[0]) * 255.0) as u8, (clamp01(p[1]) * 255.0) as u8, (clamp01(p[2]) * 255.0) as u8, (clamp01(p[3]) * 255.0) as u8])
            .collect()
    }
}

// ---------- fonts ----------

/// A system font for the logo's lettering: the first of `candidates` found in
/// the Windows fonts folder or (on Linux) anywhere under the usual font folders.
pub fn system_font(candidates: &[&str]) -> Option<fontdue::Font> {
    let mut dirs = vec![std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|| PathBuf::from(r"C:\Windows\Fonts"))];
    if cfg!(not(windows)) {
        dirs.extend(["/usr/share/fonts", "/usr/local/share/fonts"].map(PathBuf::from));
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join(".local/share/fonts"));
        }
    }
    fn find(dir: &std::path::Path, name: &str, depth: u32) -> Option<PathBuf> {
        let direct = dir.join(name);
        if direct.is_file() {
            return Some(direct);
        }
        if depth == 0 {
            return None;
        }
        std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| find(&e.path(), name, depth - 1))
    }
    candidates.iter().find_map(|f| {
        let path = dirs.iter().find_map(|d| find(d, f, 3))?;
        let bytes = std::fs::read(path).ok()?;
        fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
    })
}

/// Heavy fonts, chunkiest first (Windows, then common Linux ones).
const FONTS: &[&str] = &["ariblk.ttf", "seguibl.ttf", "impact.ttf", "arialbd.ttf", "NotoSans-Black.ttf", "Ubuntu-B.ttf", "LiberationSans-Bold.ttf", "DejaVuSans-Bold.ttf"];

// ---------- lettering ----------

/// One letter of the logo, placed at its baseline point and tilted.
struct Letter {
    ch: char,
    size: f32,
    /// Baseline start of the glyph (the pen position) on the canvas.
    x: f32,
    y: f32,
    angle: f32,
    /// Gradient top and bottom colours.
    top: [f32; 3],
    bottom: [f32; 3],
}

/// Coverage, the letter on top, and where in that letter (0 = top, 1 = bottom).
struct Layer {
    mask: Vec<f32>,
    owner: Vec<u8>,
    depth: Vec<f32>,
}

fn rasterize(font: &fontdue::Font, letters: &[Letter], w: usize, h: usize) -> Layer {
    let mut layer = Layer { mask: vec![0.0; w * h], owner: vec![u8::MAX; w * h], depth: vec![0.0; w * h] };
    for (li, l) in letters.iter().enumerate() {
        let (m, bmp) = font.rasterize(l.ch, l.size);
        if m.width == 0 || m.height == 0 {
            continue;
        }
        let (sin, cos) = l.angle.to_radians().sin_cos();
        // The glyph box in letter space (y down, baseline at 0).
        let (gx0, gy0) = (m.xmin as f32, -(m.ymin as f32) - m.height as f32);
        let (gw, gh) = (m.width as f32, m.height as f32);
        // Canvas bounding box of the rotated glyph box.
        let corners = [(gx0, gy0), (gx0 + gw, gy0), (gx0, gy0 + gh), (gx0 + gw, gy0 + gh)].map(|(u, v)| (l.x + u * cos - v * sin, l.y + u * sin + v * cos));
        let x0 = corners.iter().map(|c| c.0).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let x1 = (corners.iter().map(|c| c.0).fold(f32::MIN, f32::max).ceil() as usize + 1).min(w);
        let y0 = corners.iter().map(|c| c.1).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let y1 = (corners.iter().map(|c| c.1).fold(f32::MIN, f32::max).ceil() as usize + 1).min(h);
        let sample = |i: i32, j: i32| -> f32 {
            if i < 0 || j < 0 || i >= m.width as i32 || j >= m.height as i32 {
                0.0
            } else {
                bmp[j as usize * m.width + i as usize] as f32 / 255.0
            }
        };
        for y in y0..y1 {
            for x in x0..x1 {
                // Into letter space, then bilinear in the bitmap.
                let (dx, dy) = (x as f32 + 0.5 - l.x, y as f32 + 0.5 - l.y);
                let u = dx * cos + dy * sin - gx0 - 0.5;
                let v = -dx * sin + dy * cos - gy0 - 0.5;
                let (iu, iv) = (u.floor() as i32, v.floor() as i32);
                let (fu, fv) = (u - u.floor(), v - v.floor());
                let a = sample(iu, iv) * (1.0 - fu) * (1.0 - fv) + sample(iu + 1, iv) * fu * (1.0 - fv) + sample(iu, iv + 1) * (1.0 - fu) * fv + sample(iu + 1, iv + 1) * fu * fv;
                if a <= 0.0 {
                    continue;
                }
                let k = y * w + x;
                if a > 0.35 || layer.owner[k] == u8::MAX {
                    layer.owner[k] = li as u8;
                    layer.depth[k] = clamp01(v / gh);
                }
                layer.mask[k] = layer.mask[k].max(a);
            }
        }
    }
    layer
}

/// Grow a mask by `r` px with a round brush.
fn dilate(mask: &[f32], w: usize, h: usize, r: i32) -> Vec<f32> {
    let offsets: Vec<(i32, i32)> = (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))).filter(|(dx, dy)| dx * dx + dy * dy <= r * r).collect();
    let mut out = vec![0.0f32; w * h];
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let mut m = 0.0f32;
            for &(dx, dy) in &offsets {
                let (sx, sy) = (x + dx, y + dy);
                if sx >= 0 && sy >= 0 && sx < w as i32 && sy < h as i32 {
                    m = m.max(mask[sy as usize * w + sx as usize]);
                    if m >= 1.0 {
                        break;
                    }
                }
            }
            out[y as usize * w + x as usize] = m;
        }
    }
    out
}

/// Lay out a word: letters along a tilted line, each bouncing up or down and
/// leaning its own way.
#[allow(clippy::too_many_arguments)]
fn word(font: &fontdue::Font, text: &str, size: f32, cx: f32, baseline: f32, tilt: f32, tracking: f32, colors: &[([f32; 3], [f32; 3])], bounce: &[(f32, f32)]) -> Vec<Letter> {
    let advances: Vec<f32> = text.chars().map(|c| font.metrics(c, size).advance_width).collect();
    let total: f32 = advances.iter().sum::<f32>() + tracking * (advances.len() as f32 - 1.0);
    let (sin, cos) = tilt.to_radians().sin_cos();
    let mut pen = -total / 2.0;
    let mut out = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        let (dy, lean) = bounce[i % bounce.len()];
        let (top, bottom) = colors[i % colors.len()];
        out.push(Letter { ch, size, x: cx + pen * cos - dy * sin, y: baseline + pen * sin + dy * cos, angle: tilt + lean, top, bottom });
        pen += advances[i] + tracking;
    }
    out
}

/// A four-pointed sparkle.
fn sparkle(c: &mut Canvas, cx: f32, cy: f32, r: f32) {
    let (x0, x1) = ((cx - r - 4.0).max(0.0) as usize, ((cx + r + 4.0) as usize).min(c.w));
    let (y0, y1) = ((cy - r - 4.0).max(0.0) as usize, ((cy + r + 4.0) as usize).min(c.h));
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = (((x as f32 + 0.5 - cx) / r).abs(), ((y as f32 + 0.5 - cy) / r).abs());
            // An astroid-like star: |x|^0.5 + |y|^0.5 < 1.
            let d = dx.sqrt() + dy.sqrt();
            let outline = clamp01((1.18 - d) * r * 0.25);
            c.over(x, y, [0.03, 0.02, 0.07], outline);
            let fill = clamp01((1.0 - d) * r * 0.25);
            c.over(x, y, mix([1.0, 1.0, 1.0], [0.70, 0.74, 0.82], dy), fill);
        }
    }
}

fn paint_logo(c: &mut Canvas, font: &fontdue::Font) {
    const PINK: ([f32; 3], [f32; 3]) = ([1.0, 0.62, 0.86], [0.88, 0.10, 0.50]);
    const CYAN: ([f32; 3], [f32; 3]) = ([0.62, 0.97, 1.0], [0.05, 0.52, 0.98]);
    const SUN: ([f32; 3], [f32; 3]) = ([1.0, 0.95, 0.45], [1.0, 0.48, 0.06]);
    const LIME: ([f32; 3], [f32; 3]) = ([0.85, 1.0, 0.55], [0.22, 0.78, 0.18]);
    let (w, h) = (c.w, c.h);
    let cx = w as f32 / 2.0;
    let mut letters = word(font, "RM", 262.0, cx + 4.0, 258.0, -7.0, -4.0, &[PINK, CYAN], &[(8.0, -8.0), (-10.0, 7.0)]);
    letters.extend(word(font, "ENGINE", 116.0, cx - 4.0, 408.0, -7.0, -2.0, &[SUN, LIME, SUN, CYAN, SUN, PINK], &[(2.0, -9.0), (-10.0, 6.0), (5.0, -5.0), (-9.0, 8.0), (6.0, -6.0), (-7.0, 9.0)]));
    let layer = rasterize(font, &letters, w, h);
    // Rims: white close in, black further out (two passes make one round brush).
    let white = dilate(&layer.mask, w, h, 4);
    let black = dilate(&dilate(&white, w, h, 5), w, h, 4);
    // The 3D extrude: the outline pushed down and right.
    let depth = 11;
    let mut ext = vec![0.0f32; w * h];
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let mut e = 0.0f32;
            for k in 1..=depth {
                let (sx, sy) = (x - (k * 2) / 3, y - k);
                if sx >= 0 && sy >= 0 {
                    e = e.max(black[sy as usize * w + sx as usize]);
                    if e >= 1.0 {
                        break;
                    }
                }
            }
            ext[y as usize * w + x as usize] = e;
        }
    }
    // A dark stroke around everything, extrude included.
    let all: Vec<f32> = ext.iter().zip(black.iter()).map(|(a, b)| a.max(*b)).collect();
    let outer = dilate(&all, w, h, 3);
    let at = |m: &[f32], x: i32, y: i32| -> f32 {
        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
            0.0
        } else {
            m[y as usize * w + x as usize]
        }
    };
    // Where the lettering starts and ends, for the rims' light.
    let (top_y, bottom_y) = (40.0f32, 440.0f32);
    for y in 0..h {
        for x in 0..w {
            let (xi, yi) = (x as i32, y as i32);
            let (fx, fy) = (x as f32, y as f32);
            let vy = clamp01((fy - top_y) / (bottom_y - top_y));
            c.over(x, y, [0.02, 0.012, 0.01], outer[y * w + x]);
            // The extrude: dark, rust-eaten iron, darker the further down.
            let ex = ext[y * w + x];
            if ex > 0.0 {
                let below = (1..=depth).take_while(|&k| at(&black, xi - (k * 2) / 3, yi - k) < 0.5).count() as f32 / depth as f32;
                let col = rusty([0.42, 0.40, 0.44], 0.95 - 0.55 * below, fx, fy + 500.0, 0.22);
                c.over(x, y, col, ex);
            }
            c.over(x, y, [0.03, 0.02, 0.02], black[y * w + x]);
            // The rim: polished steel, bright at the top edge of each stroke.
            let rim = white[y * w + x];
            if rim > 0.0 {
                let edge_lit = rim - at(&white, xi, yi - 3);
                let shade = 1.05 - 0.45 * vy + 0.35 * edge_lit.max(0.0) + (value_noise(fx * 0.8, fy * 0.06, 41) - 0.5) * 0.15;
                c.over(x, y, rusty([0.86, 0.87, 0.90], shade, fx + 200.0, fy, 0.02), rim);
            }
            let m = layer.mask[y * w + x];
            let owner = layer.owner[y * w + x];
            if m <= 0.0 || owner == u8::MAX {
                continue;
            }
            let l = &letters[owner as usize];
            let t = layer.depth[y * w + x];
            // Painted metal: the letter's colour over chrome-like lighting
            // (bright sky on top, a dark horizon in the middle, the ground
            // reflected below).
            let paint = mix(l.top, l.bottom, smoothstep(0.05, 0.95, t));
            let horizon = 0.50 + 0.03 * (fx * 0.03).sin();
            let chrome = if t < horizon { 1.25 - 0.75 * (t / horizon) } else { 0.42 + 0.55 * ((t - horizon) / (1.0 - horizon)) };
            let mut base = mix(paint, [0.80, 0.82, 0.86], 0.28);
            // Brushed grain running across the letters.
            let grain = (value_noise(fx * 0.9, fy * 0.04, 21) - 0.5) * 0.14;
            // Bevel: light on upper edges, dark on lower ones.
            let under = m - at(&layer.mask, xi, yi + 4);
            let over_edge = m - at(&layer.mask, xi, yi - 4);
            let shade = chrome + grain + 0.40 * over_edge.max(0.0) - 0.35 * under.max(0.0);
            // A hard specular glint just above the horizon.
            let glint = smoothstep(horizon - 0.12, horizon - 0.05, t) * (1.0 - smoothstep(horizon - 0.05, horizon - 0.01, t));
            base = mix(base, [1.0, 1.0, 1.0], glint * 0.35);
            // Rust: patches that grow toward the bottom of each letter and
            // around its edges, and streaks running down from the top.
            let amount = 0.04 + 0.16 * t + 0.10 * under.max(0.0);
            let mut col = rusty(base, shade, fx + 1000.0, fy, amount);
            let streak = smoothstep(0.58, 0.86, value_noise(fx * 0.22, fy * 0.010, 31)) * smoothstep(0.15, 0.9, t);
            col = mix(col, scale([0.52, 0.22, 0.08], 0.45 + 0.45 * shade), streak * 0.65);
            c.over(x, y, col, m);
        }
    }
    sparkle(c, 92.0, 78.0, 30.0);
    sparkle(c, 682.0, 296.0, 24.0);
    sparkle(c, 648.0, 58.0, 15.0);
    sparkle(c, 60.0, 330.0, 12.0);
}

/// The logo as RGBA pixels (`LOGO_W`×`LOGO_H`).
pub fn render_logo() -> Vec<u8> {
    let mut c = Canvas::new(LOGO_W, LOGO_H);
    if let Some(font) = system_font(FONTS) {
        paint_logo(&mut c, &font);
    }
    c.to_rgba()
}

/// A dark night-purple backdrop with a soft pink and blue glow behind the
/// logo (small; drawn scaled up).
pub fn render_backdrop(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let pink = (-((u - 0.38).powi(2) * 3.0 + (v - 0.30).powi(2) * 6.0) * 2.5).exp();
            let blue = (-((u - 0.66).powi(2) * 3.0 + (v - 0.40).powi(2) * 6.0) * 2.5).exp();
            let grain = fbm(x as f32 * 0.08, y as f32 * 0.08, 77);
            let mut col = mix([0.030, 0.020, 0.060], [0.24, 0.05, 0.20], pink * 0.8);
            col = mix(col, [0.05, 0.10, 0.28], blue * 0.6);
            let col = scale(col, 0.85 + 0.3 * grain);
            out.extend([(col[0] * 255.0) as u8, (col[1] * 255.0) as u8, (col[2] * 255.0) as u8, 255]);
        }
    }
    out
}
