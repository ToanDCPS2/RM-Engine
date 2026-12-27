//! The RM Engine logo, painted in code (no image files), in the glossy
//! "Frutiger Aero" look: "RM" in sky-blue glass over "ENGINE" on a green glass
//! bar, both set in polished steel with a little rust eating into it, on a
//! transparent background. Plus a dim backdrop for the setup screen and launcher.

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

/// Heavy fonts, best first: Segoe UI is of the Frutiger kind (Windows, then common Linux ones).
const FONTS: &[&str] = &["seguibl.ttf", "ariblk.ttf", "impact.ttf", "arialbd.ttf", "NotoSans-Black.ttf", "Ubuntu-B.ttf", "LiberationSans-Bold.ttf", "DejaVuSans-Bold.ttf"];

// ---------- lettering ----------

/// Coverage of `text` on a `w`×`h` canvas, centred on `cx` with its baseline at `y`.
#[allow(clippy::too_many_arguments)]
fn lettering(font: &fontdue::Font, text: &str, size: f32, cx: f32, y: f32, tracking: f32, w: usize, h: usize) -> Vec<f32> {
    let total: f32 = text.chars().map(|c| font.metrics(c, size).advance_width + tracking).sum::<f32>() - tracking;
    let mut pen = cx - total / 2.0;
    let mut out = vec![0.0f32; w * h];
    for ch in text.chars() {
        let (m, bmp) = font.rasterize(ch, size);
        let (x0, y0) = ((pen + m.xmin as f32).round() as i32, (y - m.ymin as f32).round() as i32 - m.height as i32);
        for j in 0..m.height as i32 {
            for i in 0..m.width as i32 {
                let (px, py) = (x0 + i, y0 + j);
                if px >= 0 && py >= 0 && px < w as i32 && py < h as i32 {
                    let p = &mut out[py as usize * w + px as usize];
                    *p = p.max(bmp[j as usize * m.width + i as usize] as f32 / 255.0);
                }
            }
        }
        pen += m.advance_width + tracking;
    }
    out
}

/// A rounded bar.
fn bar(cx: f32, cy: f32, hw: f32, hh: f32, w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; w * h];
    for (k, p) in out.iter_mut().enumerate() {
        let (x, y) = ((k % w) as f32 + 0.5 - cx, (k / w) as f32 + 0.5 - cy);
        let dx = (x.abs() - (hw - hh)).max(0.0);
        *p = clamp01(hh - (dx * dx + y * y).sqrt() + 0.5);
    }
    out
}

/// How far each pixel is from the nearest one that `is` picks (exact
/// distances: Felzenszwalb and Huttenlocher's two passes).
fn distance(w: usize, h: usize, is: impl Fn(usize) -> bool) -> Vec<f32> {
    const FAR: f32 = 1e9;
    fn pass(f: &[f32], out: &mut [f32], v: &mut [usize], z: &mut [f32]) {
        let mut k = 0;
        v[0] = 0;
        z[0] = -FAR;
        z[1] = FAR;
        for q in 1..f.len() {
            let mut s;
            loop {
                let p = v[k];
                s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
                if s > z[k] || k == 0 {
                    break;
                }
                k -= 1;
            }
            if s > z[k] {
                k += 1;
            }
            v[k] = q;
            z[k] = if k == 0 { -FAR } else { s };
            z[k + 1] = FAR;
        }
        k = 0;
        for (q, o) in out.iter_mut().enumerate() {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let d = q as f32 - v[k] as f32;
            *o = d * d + f[v[k]];
        }
    }
    let n = w.max(h);
    let (mut v, mut z, mut a, mut b) = (vec![0; n], vec![0.0; n + 1], vec![0.0; n], vec![0.0; n]);
    let mut d: Vec<f32> = (0..w * h).map(|k| if is(k) { 0.0 } else { 1e7 }).collect();
    for x in 0..w {
        for y in 0..h {
            a[y] = d[y * w + x];
        }
        pass(&a[..h], &mut b[..h], &mut v, &mut z);
        for y in 0..h {
            d[y * w + x] = b[y];
        }
    }
    for y in 0..h {
        pass(&d[y * w..(y + 1) * w], &mut b[..w], &mut v, &mut z);
        d[y * w..(y + 1) * w].copy_from_slice(&b[..w]);
    }
    d.iter().map(|v| v.sqrt()).collect()
}

/// A shape as signed distances to its edge: negative inside.
struct Shape {
    d: Vec<f32>,
    w: usize,
    h: usize,
}

impl Shape {
    /// `round` softens its outer corners by that radius.
    fn new(mask: &[f32], w: usize, h: usize, round: f32) -> Self {
        let signed = |inside: &(dyn Fn(usize) -> bool + Sync)| -> Vec<f32> {
            let (out, inn) = std::thread::scope(|s| {
                let out = s.spawn(|| distance(w, h, inside));
                let inn = distance(w, h, |k| !inside(k));
                (out.join().unwrap_or_default(), inn)
            });
            out.iter().zip(&inn).map(|(o, i)| if *o > 0.0 { o - 0.5 } else { 0.5 - i }).collect()
        };
        let mut d = signed(&|k| mask[k] > 0.5);
        if round > 0.0 {
            // Shrink, then grow back: what's thinner than the radius rounds off.
            let core = distance(w, h, |k| d[k] < -round);
            d = signed(&|k| core[k] <= round);
        }
        Self { d, w, h }
    }

    fn at(&self, x: i32, y: i32) -> f32 {
        self.d[y.clamp(0, self.h as i32 - 1) as usize * self.w + x.clamp(0, self.w as i32 - 1) as usize]
    }

    /// Which way the edge faces at a pixel (outward).
    fn facing(&self, x: i32, y: i32) -> (f32, f32) {
        let (mut gx, mut gy) = (0.0, 0.0);
        for r in [3, 5, 7] {
            gx += self.at(x + r, y) - self.at(x - r, y) + 0.5 * (self.at(x + r, y + r) - self.at(x - r, y - r) + self.at(x + r, y - r) - self.at(x - r, y + r));
            gy += self.at(x, y + r) - self.at(x, y - r) + 0.5 * (self.at(x + r, y + r) - self.at(x - r, y - r) + self.at(x - r, y + r) - self.at(x + r, y - r));
        }
        let l = (gx * gx + gy * gy).sqrt().max(1e-3);
        (gx / l, gy / l)
    }
}

/// What a piece of coloured glass looks like.
struct Glass {
    /// Colours at the top, in the middle and at the glowing bottom.
    top: [f32; 3],
    mid: [f32; 3],
    glow: [f32; 3],
    /// The edge's deep tint.
    deep: [f32; 3],
    /// Top and bottom of the shape.
    y0: f32,
    y1: f32,
    /// The steel rim's width.
    rim: f32,
    /// How far down the gloss reaches (0..1).
    gloss: f32,
}

/// Polished steel seen from the front, for a surface tilted `up` (1 = facing
/// the sky, -1 = the ground): bright sky, a dark horizon, light off the floor.
fn steel(up: f32) -> [f32; 3] {
    if up > 0.05 {
        mix([0.74, 0.80, 0.88], [1.0, 1.0, 1.0], smoothstep(0.05, 0.50, up))
    } else if up > -0.18 {
        mix([0.30, 0.36, 0.46], [0.74, 0.80, 0.88], smoothstep(-0.18, 0.05, up))
    } else {
        mix([0.30, 0.36, 0.46], [0.84, 0.90, 0.97], smoothstep(0.18, 0.85, -up))
    }
}

/// Glass with a steel rim around it, and a soft shadow under it. `k` is the
/// canvas's scale: sizes are in the logo's own pixels.
fn paint_glass(c: &mut Canvas, s: &Shape, g: &Glass, k: f32) {
    let (w, h) = (c.w, c.h);
    let cx = w as f32 / 2.0;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let (xi, yi) = (x as i32, y as i32);
            let (fx, fy) = (x as f32 / k, y as f32 / k);
            let d = s.d[i] / k;
            // The shadow, cast a little downwards.
            let sd = s.at(xi, yi - (7.0 * k) as i32) / k - g.rim;
            c.over(x, y, [0.0, 0.03, 0.10], 0.55 * (1.0 - smoothstep(-2.0, 15.0, sd)));
            if d > g.rim + 3.0 {
                continue;
            }
            let edge = |at: f32| clamp01((at - d) * k + 0.5);
            // A thin dark line keeps the steel crisp on any background.
            c.over(x, y, [0.03, 0.06, 0.13], edge(g.rim + 1.8));
            if d > -2.0 {
                // The rim is a rounded tube: it turns away at both sides.
                let (nx, ny) = s.facing(xi, yi);
                let t = clamp01(d / g.rim) * 2.0 - 1.0;
                let up = -(ny * 0.88 + nx * 0.47) * t;
                let brushed = (value_noise(fx * 0.10, fy * 1.6, 41) - 0.5) * 0.07;
                let mut col = scale(steel(up), 1.0 + brushed);
                // Rust, mostly where water would sit: low down and under edges.
                let n = fbm(fx * 0.028, fy * 0.028, 23) * 0.6 + fbm(fx * 0.12, fy * 0.12, 29) * 0.4;
                let low = smoothstep(g.y0, g.y1, fy) * 0.10 + 0.05 * clamp01(ny);
                let eaten = smoothstep(0.62, 0.70, n + low);
                let tone = fbm(fx * 0.16, fy * 0.16, 3);
                let pit = if hash((fx * 1.1) as i32, (fy * 1.1) as i32, 9) > 0.95 { 0.6 } else { 1.0 };
                let rust = scale(mix([0.42, 0.15, 0.05], [0.93, 0.47, 0.15], tone), (0.62 + 0.45 * clamp01(up + 0.5)) * pit);
                col = mix(col, rust, eaten * 0.92);
                c.over(x, y, col, edge(g.rim));
                // Where the glass sits in the steel.
                c.over(x, y, [0.02, 0.10, 0.22], edge(1.3));
            }
            let inside = edge(0.0);
            if inside <= 0.0 {
                continue;
            }
            let v = clamp01((fy - g.y0) / (g.y1 - g.y0));
            let mut col = if v < 0.5 { mix(g.top, g.mid, smoothstep(0.0, 0.5, v)) } else { mix(g.mid, g.glow, smoothstep(0.55, 1.0, v)) };
            // Thicker, so deeper in colour, towards its edges.
            col = mix(col, g.deep, (1.0 - smoothstep(0.0, 13.0, -d)) * 0.62 * (1.0 - 0.45 * v));
            // Light gathering at the bottom.
            let across = (x as f32 - cx) / (w as f32 * 0.42);
            col = mix(col, [0.95, 1.0, 1.0], smoothstep(0.72, 1.05, v) * (1.0 - across * across).max(0.0) * 0.42);
            // The gloss: a bright upper half ending in one clean curve.
            let line = g.gloss - 0.13 * across * across;
            let gloss = clamp01((line - v) * (g.y1 - g.y0) * k) * smoothstep(2.0, 5.0, -d);
            col = mix(col, [1.0, 1.0, 1.0], gloss * (0.74 - 0.52 * clamp01(v / line)));
            // A lit inner lip along the bottom edge.
            let (_, ny) = s.facing(xi, yi);
            col = mix(col, [1.0, 1.0, 1.0], clamp01(ny) * (1.0 - smoothstep(1.0, 3.6, (-d - 2.4).abs())) * 0.55);
            c.over(x, y, col, inside);
        }
    }
}

/// A soap-bubble of clear glass.
fn bubble(c: &mut Canvas, cx: f32, cy: f32, r: f32, k: f32) {
    let (px, py, pr) = (cx * k, cy * k, r * k);
    for y in (py - pr - 2.0).max(0.0) as usize..((py + pr + 2.0) as usize).min(c.h) {
        for x in (px - pr - 2.0).max(0.0) as usize..((px + pr + 2.0) as usize).min(c.w) {
            let (dx, dy) = ((x as f32 + 0.5 - px) / pr, (y as f32 + 0.5 - py) / pr);
            let d = (dx * dx + dy * dy).sqrt();
            let a = clamp01((1.0 - d) * pr);
            let ring = smoothstep(0.55, 1.0, d);
            c.over(x, y, mix([0.55, 0.90, 1.0], [0.85, 1.0, 1.0], clamp01(dy)), a * (0.12 + 0.62 * ring));
            let (hx, hy) = (dx + 0.34, dy + 0.42);
            c.over(x, y, [1.0; 3], a * clamp01((0.27 - (hx * hx + hy * hy * 1.8).sqrt()) * pr * 0.5) * 0.95);
        }
    }
}

/// A star of light on the steel.
fn flare(c: &mut Canvas, cx: f32, cy: f32, r: f32, k: f32) {
    let (px, py, pr) = (cx * k, cy * k, r * k);
    for y in (py - pr).max(0.0) as usize..((py + pr) as usize).min(c.h) {
        for x in (px - pr).max(0.0) as usize..((px + pr) as usize).min(c.w) {
            let (dx, dy) = (((x as f32 + 0.5 - px) / pr).abs(), ((y as f32 + 0.5 - py) / pr).abs());
            let d = (dx * dx + dy * dy).sqrt();
            let fade = clamp01(1.0 - d);
            let rays = (fade * fade * (0.012 / (dx * dy + 0.012))).min(1.0) * smoothstep(0.0, 0.5, fade);
            let core = (-d * d * 60.0).exp();
            c.over(x, y, [1.0; 3], clamp01(rays * 0.75 + core + 0.16 * fade * fade));
        }
    }
}

/// Everything is painted at twice the size, then averaged down.
const SUPER: usize = 2;

fn paint_logo(font: &fontdue::Font) -> Canvas {
    let k = SUPER as f32;
    let mut c = Canvas::new(LOGO_W * SUPER as u32, LOGO_H * SUPER as u32);
    let (w, h) = (c.w, c.h);
    let cx = w as f32 / 2.0;

    let caps = |size: f32| font.metrics('E', size * k).height as f32 / k;
    let (base, size) = (306.0, 372.0);
    let (by, bh) = (374.0, 50.0);
    let small = 82.0;
    // (The three shapes are worked out side by side: it's most of the time taken.)
    let (rm, plate, text) = std::thread::scope(|s| {
        let rm = s.spawn(|| Shape::new(&lettering(font, "RM", size * k, cx, base * k, 6.0 * k, w, h), w, h, 7.0 * k));
        let plate = s.spawn(|| Shape::new(&bar(cx, by * k, 292.0 * k, bh * k, w, h), w, h, 0.0));
        let text = Shape::new(&lettering(font, "ENGINE", small * k, cx, (by + caps(small) / 2.0) * k, 15.0 * k, w, h), w, h, 1.5 * k);
        (rm.join().unwrap(), plate.join().unwrap(), text)
    });
    let sky = Glass { top: [0.42, 0.86, 1.0], mid: [0.02, 0.42, 0.90], glow: [0.24, 0.92, 1.0], deep: [0.01, 0.13, 0.48], y0: base - caps(size), y1: base, rim: 13.0, gloss: 0.50 };

    // The bar "ENGINE" is on.
    let leaf = Glass { top: [0.72, 0.95, 0.36], mid: [0.20, 0.62, 0.07], glow: [0.72, 1.0, 0.30], deep: [0.03, 0.27, 0.05], y0: by - bh, y1: by + bh, rim: 10.0, gloss: 0.49 };
    paint_glass(&mut c, &rm, &sky, k);
    paint_glass(&mut c, &plate, &leaf, k);

    // Its lettering: white, with a soft shadow in the glass.
    for y in 0..h {
        for x in 0..w {
            let shadow = text.at(x as i32, y as i32 - (2.5 * k) as i32) / k;
            c.over(x, y, [0.01, 0.16, 0.03], 0.75 * (1.0 - smoothstep(-1.0, 5.0, shadow)));
            let v = (y as f32 / k - (by - caps(small) / 2.0)) / caps(small);
            c.over(x, y, mix([1.0; 3], [0.80, 0.87, 0.93], smoothstep(0.35, 1.0, v)), clamp01(-text.d[y * w + x] + 0.5));
        }
    }

    for (x, y, r) in [(52.0, 116.0, 21.0), (34.0, 176.0, 10.0), (76.0, 62.0, 9.0), (718.0, 236.0, 15.0), (704.0, 284.0, 7.0), (44.0, 330.0, 13.0)] {
        bubble(&mut c, x, y, r, k);
    }
    flare(&mut c, 664.0, 48.0, 48.0, k);
    flare(&mut c, 98.0, 350.0, 44.0, k);

    // Average down.
    let mut out = Canvas::new(LOGO_W, LOGO_H);
    for (i, o) in out.px.iter_mut().enumerate() {
        let (x, y) = (i % LOGO_W as usize * SUPER, i / LOGO_W as usize * SUPER);
        let mut sum = [0.0f32; 4];
        for j in 0..SUPER * SUPER {
            let p = c.px[(y + j / SUPER) * w + x + j % SUPER];
            for n in 0..3 {
                sum[n] += p[n] * p[3];
            }
            sum[3] += p[3];
        }
        if sum[3] > 0.0 {
            *o = [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3], sum[3] / (SUPER * SUPER) as f32];
        }
    }
    out
}

/// The logo as RGBA pixels (`LOGO_W`×`LOGO_H`).
pub fn render_logo() -> Vec<u8> {
    match system_font(FONTS) {
        Some(font) => paint_logo(&font),
        None => Canvas::new(LOGO_W, LOGO_H),
    }
    .to_rgba()
}

/// A deep blue backdrop to go with the logo: a glow behind it, ribbons of
/// light sweeping across, soft round lights and green at the foot (small;
/// drawn scaled up). Dark enough for light text all over.
pub fn render_backdrop(w: u32, h: u32) -> Vec<u8> {
    // Round lights: where, how big, how bright.
    let lights: Vec<(f32, f32, f32, f32)> = (0..26)
        .map(|i| {
            let r = |s: u32| hash(i * 7 + 3, i * 13 + 5, s);
            (r(1) * 1.78, 0.25 + 0.8 * r(2), 0.015 + 0.055 * r(3) * r(3), 0.05 + 0.10 * r(4))
        })
        .collect();
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let mut col = mix([0.010, 0.050, 0.150], [0.008, 0.085, 0.175], v);
            // The sky's glow behind the logo.
            let glow = (-((u - 0.5).powi(2) * 5.0 + (v - 0.20).powi(2) * 7.0) * 1.6).exp();
            col = mix(col, [0.03, 0.27, 0.50], glow * 0.75);
            // Grass-green light rising from below.
            let green = (-((u - 0.5).powi(2) * 1.6 + (v - 1.22).powi(2) * 9.0)).exp();
            col = mix(col, [0.08, 0.36, 0.14], green * 0.80);
            // Ribbons: bright along the top edge, fading below it.
            for (at, amp, freq, phase, k, tint) in [
                (0.50, 0.13, 3.4, 0.4, 0.26, [0.20, 0.75, 0.95]),
                (0.64, 0.10, 4.3, 2.1, 0.20, [0.25, 0.85, 0.75]),
                (0.80, 0.08, 3.0, 4.0, 0.20, [0.45, 0.90, 0.40]),
            ] {
                let d = v - (at + amp * (u * freq + phase).sin() - 0.10 * (u - 0.5));
                let a = if d > 0.0 { (-d * 9.0).exp() } else { clamp01(1.0 + d * 160.0) };
                col = mix(col, tint, a * k * (0.35 + 0.65 * (u * 2.6 + phase).sin().abs()));
            }
            for &(lx, ly, r, a) in &lights {
                let d = ((u * 1.78 - lx).powi(2) + (v - ly).powi(2)).sqrt() / r;
                let disc = clamp01((1.0 - d) * r * h as f32 * 0.8) * (0.55 + 0.45 * smoothstep(0.6, 1.0, d));
                col = mix(col, [0.75, 0.97, 1.0], disc * a);
            }
            // (A little noise, so the smooth parts don't show steps.)
            let n = (hash(x as i32, y as i32, 77) - 0.5) / 255.0;
            out.extend(col.map(|c| (clamp01(c + n) * 255.0 + 0.5) as u8));
            out.push(255);
        }
    }
    out
}
