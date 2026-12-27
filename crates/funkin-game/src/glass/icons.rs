//! White silhouette icons for the editors, drawn as strokes in a 24×24 box
//! (the same set as the chart editor mockup).

use crate::gfx::{Color, Gfx, TexId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Undo,
    Redo,
    Pencil,
    Select,
    Eraser,
    Gear,
    Search,
    Play,
    Pause,
    Save,
    Note,
    Mic,
    Eye,
    Plus,
    Close,
    Check,
    Flag,
    Camera,
    Zoom,
    Person,
    Fast,
    Swap,
    Bomb,
    Trash,
    Copy,
    Mirror,
    Circle,
    Star,
    Hurt,
    Heart,
    NoAnim,
    Logo,
    Chevron,
    Folder,
    Warn,
    Minus,
    Layers,
    Move,
    Hand,
    Lock,
    Unlock,
    Image,
    Film,
    Square,
    Node,
    Frame,
    Dup,
    Parallax,
    Beat,
}

enum P {
    /// An open line through the points.
    Line(Vec<[f32; 2]>),
    /// A closed outline.
    Loop(Vec<[f32; 2]>),
    /// A filled convex shape.
    Fill(Vec<[f32; 2]>),
}

fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<[f32; 2]> {
    let n = (((a1 - a0).abs() / 360.0) * 28.0).ceil().max(4.0) as usize;
    (0..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect()
}

fn circle(cx: f32, cy: f32, r: f32) -> P {
    let mut v = arc(cx, cy, r, 0.0, 360.0);
    v.pop();
    P::Loop(v)
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> P {
    P::Loop(vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]])
}

fn l(p: &[[f32; 2]]) -> P {
    P::Line(p.to_vec())
}

fn shape(i: Icon) -> Vec<P> {
    match i {
        Icon::Undo => {
            vec![l(&[[9.0, 7.0], [4.0, 7.0], [4.0, 2.0]]), P::Line({
                let mut v = vec![[4.0, 7.0]];
                v.extend(arc(12.0, 13.0, 8.0, 215.0, 500.0));
                v
            })]
        }
        Icon::Redo => vec![l(&[[15.0, 7.0], [20.0, 7.0], [20.0, 2.0]]), P::Line({
            let mut v = vec![[20.0, 7.0]];
            let mut a = arc(12.0, 13.0, 8.0, 40.0, 325.0);
            a.reverse();
            v.extend(a);
            v
        })],
        Icon::Pencil => vec![P::Loop(vec![[4.0, 20.0], [5.0, 15.0], [16.0, 4.0], [20.0, 8.0], [9.0, 19.0]]), l(&[[14.0, 6.0], [18.0, 10.0]])],
        Icon::Select => vec![
            l(&[[4.0, 7.0], [4.0, 4.0], [7.0, 4.0]]),
            l(&[[10.0, 4.0], [14.0, 4.0]]),
            l(&[[17.0, 4.0], [20.0, 4.0], [20.0, 7.0]]),
            l(&[[20.0, 10.0], [20.0, 14.0]]),
            l(&[[20.0, 17.0], [20.0, 20.0], [17.0, 20.0]]),
            l(&[[14.0, 20.0], [10.0, 20.0]]),
            l(&[[7.0, 20.0], [4.0, 20.0], [4.0, 17.0]]),
            l(&[[4.0, 14.0], [4.0, 10.0]]),
        ],
        Icon::Eraser => vec![l(&[[8.0, 20.0], [20.0, 20.0]]), P::Loop(vec![[4.0, 15.0], [13.0, 6.0], [19.0, 12.0], [11.0, 20.0], [8.0, 20.0]]), l(&[[9.0, 10.0], [15.0, 16.0]])],
        Icon::Gear => {
            let mut v = vec![circle(12.0, 12.0, 3.0)];
            for k in 0..8 {
                let a = (k as f32 * 45.0).to_radians();
                let (c, s) = (a.cos(), a.sin());
                v.push(l(&[[12.0 + c * 6.5, 12.0 + s * 6.5], [12.0 + c * 9.5, 12.0 + s * 9.5]]));
            }
            v.push(circle(12.0, 12.0, 6.5));
            v
        }
        Icon::Search => vec![circle(10.0, 10.0, 6.0), l(&[[15.0, 15.0], [21.0, 21.0]])],
        Icon::Play => vec![P::Fill(vec![[7.0, 4.0], [20.0, 12.0], [7.0, 20.0]])],
        Icon::Pause => vec![P::Fill(vec![[7.0, 4.0], [10.0, 4.0], [10.0, 20.0], [7.0, 20.0]]), P::Fill(vec![[14.0, 4.0], [17.0, 4.0], [17.0, 20.0], [14.0, 20.0]])],
        Icon::Save => vec![P::Loop(vec![[4.0, 4.0], [17.0, 4.0], [20.0, 7.0], [20.0, 20.0], [4.0, 20.0]]), l(&[[8.0, 4.0], [8.0, 9.0], [16.0, 9.0], [16.0, 4.0]]), l(&[[8.0, 20.0], [8.0, 14.0], [16.0, 14.0], [16.0, 20.0]])],
        Icon::Note => vec![l(&[[9.0, 18.0], [9.0, 5.0], [20.0, 3.0], [20.0, 16.0]]), circle(6.0, 18.0, 3.0), circle(17.0, 16.0, 3.0)],
        Icon::Mic => {
            let mut body = arc(12.0, 5.0, 3.0, 180.0, 360.0);
            body.extend(arc(12.0, 11.0, 3.0, 0.0, 180.0));
            vec![P::Loop(body), P::Line(arc(12.0, 11.0, 7.0, 0.0, 180.0)), l(&[[12.0, 18.0], [12.0, 22.0]]), l(&[[8.0, 22.0], [16.0, 22.0]])]
        }
        Icon::Eye => {
            let mut v = arc(12.0, 22.0, 13.0, 230.0, 310.0);
            v.extend(arc(12.0, 2.0, 13.0, 50.0, 130.0));
            vec![P::Loop(v), circle(12.0, 12.0, 3.0)]
        }
        Icon::Plus => vec![l(&[[12.0, 5.0], [12.0, 19.0]]), l(&[[5.0, 12.0], [19.0, 12.0]])],
        Icon::Minus => vec![l(&[[5.0, 12.0], [19.0, 12.0]])],
        Icon::Close => vec![l(&[[6.0, 6.0], [18.0, 18.0]]), l(&[[18.0, 6.0], [6.0, 18.0]])],
        Icon::Check => vec![l(&[[4.0, 12.0], [9.0, 17.0], [20.0, 6.0]])],
        Icon::Flag => vec![l(&[[5.0, 21.0], [5.0, 4.0]]), l(&[[5.0, 4.0], [16.0, 4.0], [14.0, 8.0], [16.0, 12.0], [5.0, 12.0]])],
        Icon::Camera => vec![rect(2.0, 7.0, 14.0, 11.0), P::Loop(vec![[16.0, 11.0], [22.0, 8.0], [22.0, 17.0], [16.0, 14.0]])],
        Icon::Zoom => vec![circle(10.0, 10.0, 6.0), l(&[[15.0, 15.0], [21.0, 21.0]]), l(&[[10.0, 7.0], [10.0, 13.0]]), l(&[[7.0, 10.0], [13.0, 10.0]])],
        Icon::Person => vec![circle(12.0, 4.0, 2.0), l(&[[12.0, 7.0], [12.0, 14.0]]), l(&[[8.0, 22.0], [12.0, 14.0], [16.0, 22.0]]), l(&[[5.0, 10.0], [12.0, 8.0], [19.0, 10.0]])],
        Icon::Fast => vec![P::Loop(vec![[3.0, 5.0], [11.0, 12.0], [3.0, 19.0]]), P::Loop(vec![[12.0, 5.0], [20.0, 12.0], [12.0, 19.0]])],
        Icon::Swap => vec![l(&[[4.0, 8.0], [18.0, 8.0], [14.0, 4.0]]), l(&[[20.0, 16.0], [6.0, 16.0], [10.0, 20.0]])],
        Icon::Bomb => vec![circle(10.0, 14.0, 7.0), l(&[[15.0, 9.0], [18.0, 6.0]]), l(&[[17.0, 3.0], [18.0, 5.0], [20.0, 6.0]])],
        Icon::Trash => vec![l(&[[4.0, 7.0], [20.0, 7.0]]), l(&[[9.0, 7.0], [9.0, 4.0], [15.0, 4.0], [15.0, 7.0]]), l(&[[6.0, 7.0], [7.0, 20.0], [17.0, 20.0], [18.0, 7.0]])],
        Icon::Copy => vec![rect(8.0, 8.0, 12.0, 12.0), l(&[[4.0, 16.0], [4.0, 4.0], [16.0, 4.0]])],
        Icon::Mirror => vec![l(&[[12.0, 3.0], [12.0, 21.0]]), P::Loop(vec![[9.0, 6.0], [3.0, 12.0], [9.0, 18.0]]), P::Loop(vec![[15.0, 6.0], [21.0, 12.0], [15.0, 18.0]])],
        Icon::Circle => vec![circle(12.0, 12.0, 6.0)],
        Icon::Star => {
            let mut v = vec![];
            for k in 0..10 {
                let a = (-90.0 + k as f32 * 36.0f32).to_radians();
                let r = if k % 2 == 0 { 9.0 } else { 4.0 };
                v.push([12.0 + r * a.cos(), 12.5 + r * a.sin()]);
            }
            vec![P::Loop(v)]
        }
        Icon::Hurt => vec![circle(12.0, 12.0, 9.0), l(&[[8.0, 8.0], [16.0, 16.0]]), l(&[[16.0, 8.0], [8.0, 16.0]])],
        Icon::Heart => {
            let mut v = vec![[12.0, 20.0]];
            v.extend(arc(8.0, 9.0, 4.0, 135.0, 360.0));
            v.extend(arc(16.0, 9.0, 4.0, 180.0, 405.0));
            vec![P::Loop(v)]
        }
        Icon::NoAnim => vec![circle(12.0, 12.0, 9.0), l(&[[6.0, 18.0], [18.0, 6.0]])],
        Icon::Logo => vec![P::Loop(vec![[12.0, 3.0], [20.0, 11.0], [15.0, 11.0], [15.0, 21.0], [9.0, 21.0], [9.0, 11.0], [4.0, 11.0]])],
        Icon::Chevron => vec![l(&[[6.0, 9.0], [12.0, 15.0], [18.0, 9.0]])],
        Icon::Folder => vec![P::Loop(vec![[3.0, 6.0], [9.0, 6.0], [11.0, 8.0], [21.0, 8.0], [21.0, 19.0], [3.0, 19.0]])],
        Icon::Layers => vec![P::Loop(vec![[12.0, 3.0], [21.0, 8.0], [12.0, 13.0], [3.0, 8.0]]), l(&[[3.0, 13.0], [12.0, 18.0], [21.0, 13.0]])],
        Icon::Move => vec![
            l(&[[12.0, 2.0], [12.0, 22.0]]),
            l(&[[2.0, 12.0], [22.0, 12.0]]),
            l(&[[9.0, 5.0], [12.0, 2.0], [15.0, 5.0]]),
            l(&[[9.0, 19.0], [12.0, 22.0], [15.0, 19.0]]),
            l(&[[5.0, 9.0], [2.0, 12.0], [5.0, 15.0]]),
            l(&[[19.0, 9.0], [22.0, 12.0], [19.0, 15.0]]),
        ],
        Icon::Hand => vec![
            l(&[[8.0, 13.0], [8.0, 5.5]]),
            l(&[[11.0, 11.0], [11.0, 4.0]]),
            l(&[[14.0, 11.0], [14.0, 5.0]]),
            l(&[[17.0, 13.0], [17.0, 7.0]]),
            l(&[[8.0, 13.0], [6.0, 11.0], [4.5, 12.5], [8.0, 19.0], [10.0, 21.0], [15.0, 21.0], [17.5, 18.0], [17.5, 13.0]]),
        ],
        Icon::Lock => vec![rect(5.0, 11.0, 14.0, 10.0), P::Line({
            let mut v = vec![[8.0, 11.0]];
            v.extend(arc(12.0, 7.0, 4.0, 180.0, 360.0));
            v.push([16.0, 11.0]);
            v
        })],
        Icon::Unlock => vec![rect(5.0, 11.0, 14.0, 10.0), P::Line({
            let mut v = vec![[8.0, 11.0]];
            v.extend(arc(12.0, 7.0, 4.0, 180.0, 330.0));
            v
        })],
        Icon::Image => vec![rect(3.0, 4.0, 18.0, 16.0), circle(9.0, 10.0, 2.0), l(&[[21.0, 17.0], [16.0, 12.0], [7.0, 20.0]])],
        Icon::Film => vec![rect(3.0, 4.0, 18.0, 16.0), l(&[[7.0, 4.0], [7.0, 20.0]]), l(&[[17.0, 4.0], [17.0, 20.0]]), l(&[[3.0, 9.0], [7.0, 9.0]]), l(&[[3.0, 15.0], [7.0, 15.0]]), l(&[[17.0, 9.0], [21.0, 9.0]]), l(&[[17.0, 15.0], [21.0, 15.0]])],
        Icon::Square => vec![rect(4.0, 4.0, 16.0, 16.0), P::Fill(vec![[7.0, 7.0], [17.0, 7.0], [17.0, 17.0], [7.0, 17.0]])],
        Icon::Node => vec![circle(12.0, 12.0, 7.0), l(&[[12.0, 2.0], [12.0, 7.0]]), l(&[[12.0, 17.0], [12.0, 22.0]]), l(&[[2.0, 12.0], [7.0, 12.0]]), l(&[[17.0, 12.0], [22.0, 12.0]]), circle(12.0, 12.0, 1.0)],
        Icon::Frame => vec![l(&[[4.0, 8.0], [4.0, 4.0], [8.0, 4.0]]), l(&[[16.0, 4.0], [20.0, 4.0], [20.0, 8.0]]), l(&[[20.0, 16.0], [20.0, 20.0], [16.0, 20.0]]), l(&[[8.0, 20.0], [4.0, 20.0], [4.0, 16.0]])],
        Icon::Dup => vec![rect(8.0, 8.0, 12.0, 12.0), l(&[[4.0, 16.0], [4.0, 4.0], [16.0, 4.0]]), l(&[[14.0, 11.0], [14.0, 17.0]]), l(&[[11.0, 14.0], [17.0, 14.0]])],
        Icon::Parallax => vec![l(&[[3.0, 18.0], [21.0, 18.0]]), l(&[[5.0, 14.0], [19.0, 14.0]]), l(&[[8.0, 10.0], [16.0, 10.0]]), l(&[[11.0, 6.0], [13.0, 6.0]])],
        Icon::Beat => vec![l(&[[3.0, 12.0], [6.0, 12.0], [8.0, 6.0], [12.0, 18.0], [15.0, 9.0], [17.0, 12.0], [21.0, 12.0]])],
        Icon::Warn => vec![P::Loop(vec![[12.0, 3.0], [22.0, 20.0], [2.0, 20.0]]), l(&[[12.0, 9.0], [12.0, 14.0]]), l(&[[12.0, 17.0], [12.0, 17.2]])],
    }
}

/// Draw `icon` in a `size`-wide box at `(x, y)`. `disc` is an antialiased
/// circle texture used for round joins.
pub fn draw(gfx: &mut Gfx, white: TexId, disc: TexId, icon: Icon, x: f32, y: f32, size: f32, color: Color) {
    let s = size / 24.0;
    let hw = (2.0 * s * 0.5).max(0.55);
    let p = |q: [f32; 2]| [x + q[0] * s, y + q[1] * s];
    let (dw, dh) = gfx.texture_size(disc);
    let joint = |gfx: &mut Gfx, q: [f32; 2]| {
        gfx.image(disc, [0.0, 0.0, dw, dh], q[0] - hw, q[1] - hw, hw * 2.0, hw * 2.0, color);
    };
    let seg = |gfx: &mut Gfx, a: [f32; 2], b: [f32; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt().max(1e-4);
        let (nx, ny) = (-dy / len * hw, dx / len * hw);
        gfx.quad(white, [0.0, 0.0, 1.0, 1.0], [[a[0] + nx, a[1] + ny], [b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny], [a[0] - nx, a[1] - ny]], color);
    };
    for part in shape(icon) {
        match part {
            P::Line(v) | P::Loop(v) if v.len() < 2 => {}
            P::Line(v) => {
                let pts: Vec<[f32; 2]> = v.iter().map(|q| p(*q)).collect();
                for w in pts.windows(2) {
                    seg(gfx, w[0], w[1]);
                }
                for q in &pts {
                    joint(gfx, *q);
                }
            }
            P::Loop(v) => {
                let pts: Vec<[f32; 2]> = v.iter().map(|q| p(*q)).collect();
                for i in 0..pts.len() {
                    seg(gfx, pts[i], pts[(i + 1) % pts.len()]);
                }
                for q in &pts {
                    joint(gfx, *q);
                }
            }
            P::Fill(v) => {
                let pts: Vec<[f32; 2]> = v.iter().map(|q| p(*q)).collect();
                for i in 1..pts.len().saturating_sub(1) {
                    gfx.quad(white, [0.0, 0.0, 1.0, 1.0], [pts[0], pts[i], pts[i + 1], pts[i + 1]], color);
                }
            }
        }
    }
}

/// `icon` rasterized smooth at `px`×`px` device pixels: white, with 4×4
/// samples per pixel for coverage (round-capped strokes, filled shapes).
pub fn raster(icon: Icon, px: u32) -> Vec<u8> {
    let px = px.max(1);
    let shapes = shape(icon);
    // Stroke half-width in the 24-unit box (at least ~0.6 device px).
    let hw = (1.0f32).max(0.6 * 24.0 / px as f32);
    let mut segs: Vec<([f32; 2], [f32; 2])> = vec![];
    let mut fills: Vec<&Vec<[f32; 2]>> = vec![];
    for part in &shapes {
        match part {
            P::Line(v) => {
                segs.extend(v.windows(2).map(|w| (w[0], w[1])));
                if v.len() == 1 {
                    segs.push((v[0], v[0]));
                }
            }
            P::Loop(v) => {
                for i in 0..v.len() {
                    segs.push((v[i], v[(i + 1) % v.len()]));
                }
            }
            P::Fill(v) => fills.push(v),
        }
    }
    let dist2 = |q: [f32; 2], a: [f32; 2], b: [f32; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        let (ex, ey) = (q[0] - (a[0] + t * dx), q[1] - (a[1] + t * dy));
        ex * ex + ey * ey
    };
    let inside = |q: [f32; 2], v: &[[f32; 2]]| {
        let mut c = false;
        let mut j = v.len() - 1;
        for i in 0..v.len() {
            let (a, b) = (v[i], v[j]);
            if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
                c = !c;
            }
            j = i;
        }
        c
    };
    const N: u32 = 4;
    let scale = 24.0 / px as f32;
    let mut out = vec![0u8; (px * px * 4) as usize];
    for y in 0..px {
        for x in 0..px {
            let mut hits = 0;
            for sy in 0..N {
                for sx in 0..N {
                    let q = [(x as f32 + (sx as f32 + 0.5) / N as f32) * scale, (y as f32 + (sy as f32 + 0.5) / N as f32) * scale];
                    if segs.iter().any(|(a, b)| dist2(q, *a, *b) <= hw * hw) || fills.iter().any(|v| v.len() >= 3 && inside(q, v)) {
                        hits += 1;
                    }
                }
            }
            let i = ((y * px + x) * 4) as usize;
            out[i..i + 4].copy_from_slice(&[255, 255, 255, (hits * 255 / (N * N)) as u8]);
        }
    }
    out
}
