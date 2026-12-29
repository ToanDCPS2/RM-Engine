//! What the 3D editors' screens share: the view's camera, lines in it, and the
//! inspector's rows.

use super::math::*;
use crate::gfx::Gfx;
use crate::glass::{rgba, Glass, Surf, DIM, FONT, SMALL, WHITE};

pub(super) const CENTER: [f32; 4] = [244.0, 84.0, 704.0, 600.0];
pub(super) const BAR_H: f32 = 30.0;
pub(super) const AXES: [[f32; 4]; 4] = [rgba(0xff5a5a, 1.0), rgba(0x6be36b, 1.0), rgba(0x5a9bff, 1.0), rgba(0xffe066, 1.0)];
pub(super) const PAINTS: [&str; 12] = ["#ffffff", "#b8c0c8", "#6b7078", "#2b2d33", "#c0392b", "#e3a26d", "#f2c14e", "#7a5c3e", "#5e7d3a", "#3fa66b", "#3f7fd6", "#8a5fd0"];

pub(super) fn viewport() -> [f32; 4] {
    [CENTER[0] + 1.0, CENTER[1] + BAR_H + 1.0, CENTER[2] - 2.0, CENTER[3] - BAR_H - 2.0]
}

pub(super) fn hex_color(s: &str) -> Option<[f32; 4]> {
    let h = s.trim().trim_start_matches('#');
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(|c| rgba(c, 1.0))
}

pub(super) fn line(gfx: &mut Gfx, white: crate::gfx::TexId, a: [f32; 2], b: [f32; 2], t: f32, c: [f32; 4]) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = (dx * dx + dy * dy).sqrt().max(0.001);
    let (nx, ny) = (-dy / l * t / 2.0, dx / l * t / 2.0);
    gfx.quad(white, [0.0, 0.0, 1.0, 1.0], [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]], c);
}

pub(super) fn near_line(p: (f32, f32), a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = (((p.0 - a[0]) * dx + (p.1 - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    ((p.0 - a[0] - dx * t).powi(2) + (p.1 - a[1] - dy * t).powi(2)).sqrt()
}

/// The view's camera, for going between the stage and the screen.
pub(super) struct Lens {
    pub(super) m: Mat4,
    pub(super) inv: Mat4,
    pub(super) eye: V3,
}

impl Lens {
    pub(super) fn screen(&self, p: V3) -> Option<[f32; 2]> {
        let c = self.m.apply([p[0], p[1], p[2], 1.0]);
        let v = viewport();
        (c[3] > 0.05).then(|| [v[0] + (c[0] / c[3] * 0.5 + 0.5) * v[2], v[1] + (0.5 - c[1] / c[3] * 0.5) * v[3]])
    }
    /// A line, cut off where it goes behind the view.
    pub(super) fn line(&self, a: V3, b: V3) -> Option<[[f32; 2]; 2]> {
        let w = |p: V3| self.m.apply([p[0], p[1], p[2], 1.0])[3];
        let (wa, wb, n) = (w(a), w(b), 0.06);
        if wa < n && wb < n {
            return None;
        }
        let cut = |p: V3, q: V3, wp: f32, wq: f32| if wp < n { lerp(p, q, (n - wp) / (wq - wp)) } else { p };
        Some([self.screen(cut(a, b, wa, wb))?, self.screen(cut(b, a, wb, wa))?])
    }
    pub(super) fn ray(&self, m: (f32, f32)) -> (V3, V3) {
        let v = viewport();
        let c = [(m.0 - v[0]) / v[2] * 2.0 - 1.0, 1.0 - (m.1 - v[1]) / v[3] * 2.0, 0.5, 1.0];
        let p = self.inv.apply(c);
        let p = [p[0] / p[3], p[1] / p[3], p[2] / p[3]];
        (self.eye, norm(sub(p, self.eye)))
    }
}

/// Where the next inspector row goes, and which one was changed.
pub(super) struct Rows {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) hit: Option<String>,
}

pub(super) const LABEL: f32 = 84.0;

/// The inspector's rows.
pub(super) trait RowKit {
    fn g(&mut self) -> &mut Glass;

    fn label(&mut self, gfx: &mut Gfx, r: &Rows, s: &str) {
        let s = self.g().fit(s, FONT, false, LABEL - 4.0);
        self.g().text_mid(gfx, r.x, r.y + 12.0, FONT, &s, DIM, false);
    }

    fn v3(&mut self, gfx: &mut Gfx, r: &mut Rows, id: &str, label: &str, v: &mut V3, step: f64) {
        self.label(gfx, r, label);
        let w = (r.w - LABEL - 8.0) / 3.0;
        for k in 0..3 {
            let b = [r.x + LABEL + k as f32 * (w + 4.0), r.y + 1.0, w, 22.0];
            let mut n = v[k] as f64;
            if self.g().number(gfx, &format!("{id}.{k}"), b, &mut n, step, 3, -10000.0, 10000.0) {
                v[k] = n as f32;
                r.hit = Some(id.into());
            }
            gfx.rect(b[0] + 1.0, b[1] + 4.0, 2.0, 14.0, AXES[k]);
        }
        r.y += 26.0;
    }

    /// A slider with its number beside it.
    #[allow(clippy::too_many_arguments)]
    fn amount(&mut self, gfx: &mut Gfx, r: &mut Rows, id: &str, label: &str, v: &mut f32, min: f32, max: f32, tip: &str) {
        self.label(gfx, r, label);
        let nw = 52.0;
        let s = [r.x + LABEL + 6.0, r.y + 4.0, r.w - LABEL - nw - 20.0, 16.0];
        let mut a = *v;
        if self.g().slider(gfx, &format!("{id}.s"), s, &mut a, min, max) {
            *v = (a * 100.0).round() / 100.0;
            r.hit = Some(id.into());
        }
        let mut n = *v as f64;
        let wide = (max - min) as f64;
        if self.g().number(gfx, id, [r.x + r.w - nw, r.y + 1.0, nw, 22.0], &mut n, wide / 100.0, 2, if min < 0.0 { -10000.0 } else { 0.0 }, 10000.0) {
            *v = n as f32;
            r.hit = Some(id.into());
        }
        if !tip.is_empty() {
            self.g().tooltip(id, [r.x, r.y, LABEL, 24.0], tip);
        }
        r.y += 26.0;
    }

    fn color(&mut self, gfx: &mut Gfx, r: &mut Rows, id: &str, label: &str, v: &mut String, paints: bool) {
        self.label(gfx, r, label);
        let b = [r.x + LABEL, r.y + 1.0, 80.0, 22.0];
        if let Some(t) = self.g().field(gfx, id, b, v, "#ffffff", true) {
            let t = format!("#{}", t.trim().trim_start_matches('#').to_lowercase());
            if hex_color(&t).is_some() && t != *v {
                *v = t;
                r.hit = Some(id.into());
            }
        }
        let sw = [b[0] + 86.0, r.y + 1.0, 32.0, 22.0];
        self.g().surface_tinted(gfx, Surf::Solid, sw, 6.0, hex_color(v).unwrap_or(WHITE));
        r.y += 26.0;
        if paints {
            let w = (r.w - LABEL) / PAINTS.len() as f32;
            for (i, p) in PAINTS.iter().enumerate() {
                let s = [r.x + LABEL + i as f32 * w, r.y, w - 3.0, 14.0];
                self.g().surface_tinted(gfx, Surf::Solid, s, 3.0, hex_color(p).unwrap_or(WHITE));
                if self.g().clicked(s) {
                    *v = p.to_string();
                    r.hit = Some(id.into());
                }
            }
            r.y += 20.0;
        }
    }

    fn words(&mut self, gfx: &mut Gfx, r: &mut Rows, id: &str, label: &str, v: &mut String, hint: &str) {
        self.label(gfx, r, label);
        if let Some(t) = self.g().field(gfx, id, [r.x + LABEL, r.y + 1.0, r.w - LABEL, 22.0], v, hint, true) {
            if t != *v {
                *v = t;
                r.hit = Some(id.into());
            }
        }
        r.y += 26.0;
    }

    fn switch(&mut self, gfx: &mut Gfx, r: &mut Rows, id: &str, label: &str, v: &mut bool) {
        if self.g().toggle(gfx, r.x, r.y + 12.0, label, v).0 {
            r.hit = Some(id.into());
        }
        r.y += 26.0;
    }

    fn choose(&mut self, gfx: &mut Gfx, r: &mut Rows, id: &str, label: &str, items: &[String], cur: Option<usize>) -> Option<usize> {
        self.label(gfx, r, label);
        let b = [r.x + LABEL, r.y + 1.0, r.w - LABEL, 22.0];
        r.y += 26.0;
        let p = self.g().dropdown(gfx, id, b, items, cur, true);
        if p.is_some() {
            r.hit = Some(id.into());
        }
        p
    }

    fn part(&mut self, gfx: &mut Gfx, r: &mut Rows, title: &str) {
        r.y = self.g().group(gfx, r.x, r.y + 6.0, r.w, title);
    }

    fn note(&mut self, gfx: &mut Gfx, r: &mut Rows, s: &str) {
        self.g().paragraph(gfx, r.x, r.y + 10.0, r.w, SMALL, s, DIM);
        r.y += self.g().paragraph_h(r.w, SMALL, s) + 10.0;
    }
}
