//! The built-in shapes: made here, so they need no files.

use super::math::*;
use crate::gfx::three::Vert;

/// The same bumps every time.
fn bump(x: i32, y: i32) -> f32 {
    let mut h = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

struct Build {
    v: Vec<Vert>,
}

impl Build {
    /// A flat-shaded triangle.
    fn tri(&mut self, p: [V3; 3], uv: [[f32; 2]; 3]) {
        let n = norm(cross(sub(p[1], p[0]), sub(p[2], p[0])));
        for i in 0..3 {
            self.v.push(Vert { pos: p[i], nrm: n, uv: uv[i], color: [1.0; 4] });
        }
    }
    fn quad(&mut self, p: [V3; 4], uv: [[f32; 2]; 4]) {
        self.tri([p[0], p[1], p[2]], [uv[0], uv[1], uv[2]]);
        self.tri([p[0], p[2], p[3]], [uv[0], uv[2], uv[3]]);
    }
}

const SQ: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

/// A height map over -0.5..0.5, `n` squares across.
fn field(b: &mut Build, n: i32, h: impl Fn(i32, i32) -> f32) {
    let at = |x: i32, z: i32| {
        // Nudged off the grid (not at the rim), so it doesn't look like squares.
        let rim = x == 0 || z == 0 || x == n || z == n;
        let j = if rim { 0.0 } else { 0.55 / n as f32 };
        [x as f32 / n as f32 - 0.5 + (bump(x + 91, z) - 0.5) * j, h(x, z), z as f32 / n as f32 - 0.5 + (bump(x, z + 57) - 0.5) * j]
    };
    let uv = |p: V3| [p[0] + 0.5, p[2] + 0.5];
    for z in 0..n {
        for x in 0..n {
            let q = [at(x, z), at(x, z + 1), at(x + 1, z + 1), at(x + 1, z)];
            let t = if (x + z) % 2 == 0 { [[0, 1, 2], [0, 2, 3]] } else { [[0, 1, 3], [1, 2, 3]] };
            for t in t {
                let p = t.map(|i: usize| q[i]);
                b.tri(p, p.map(uv));
            }
        }
    }
}

/// A shape one unit big, around its middle (hills and grounds: on the floor).
pub fn build(name: &str) -> (Vec<Vert>, Vec<u32>) {
    let mut b = Build { v: vec![] };
    let h = 0.5;
    match name {
        "plane" => b.quad([[-h, 0.0, h], [h, 0.0, h], [h, 0.0, -h], [-h, 0.0, -h]], SQ),
        "sphere" => {
            let (rows, cols) = (12, 20);
            let at = |r: i32, c: i32| {
                let (a, t) = (r as f32 / rows as f32 * std::f32::consts::PI, c as f32 / cols as f32 * std::f32::consts::TAU);
                [a.sin() * t.sin(), a.cos(), a.sin() * t.cos()]
            };
            for r in 0..rows {
                for c in 0..cols {
                    let q = [(r, c), (r + 1, c), (r + 1, c + 1), (r, c + 1)];
                    for t in [[0, 1, 2], [0, 2, 3]] {
                        for i in t {
                            let (r, c): (i32, i32) = q[i];
                            let n = at(r, c);
                            b.v.push(Vert { pos: mul(n, h), nrm: n, uv: [c as f32 / cols as f32, r as f32 / rows as f32], color: [1.0; 4] });
                        }
                    }
                }
            }
        }
        "cylinder" | "cone" => {
            let n = 20;
            let top = if name == "cone" { 0.0 } else { h };
            let at = |c: i32, r: f32, y: f32| {
                let t = c as f32 / n as f32 * std::f32::consts::TAU;
                [t.sin() * r, y, t.cos() * r]
            };
            for c in 0..n {
                let (u0, u1) = (c as f32 / n as f32, (c + 1) as f32 / n as f32);
                let q = [at(c, h, -h), at(c + 1, h, -h), at(c + 1, top, h), at(c, top, h)];
                let uv = [[u0, 1.0], [u1, 1.0], [u1, 0.0], [u0, 0.0]];
                let slope = if name == "cone" { h } else { 0.0 };
                let nn = |c: i32| norm(add(at(c, 1.0, 0.0), [0.0, slope, 0.0]));
                for t in [[0, 1, 2], [0, 2, 3]] {
                    for i in t {
                        b.v.push(Vert { pos: q[i], nrm: nn(if i == 1 || i == 2 { c + 1 } else { c }), uv: uv[i], color: [1.0; 4] });
                    }
                }
                let mid = [[u0, 0.0], [u1, 0.0], [0.5, 0.5]];
                b.tri([at(c + 1, h, -h), at(c, h, -h), [0.0, -h, 0.0]], mid);
                if top > 0.0 {
                    b.tri([at(c, h, h), at(c + 1, h, h), [0.0, h, 0.0]], mid);
                }
            }
        }
        "hill" => field(&mut b, 14, |x, z| {
            let (u, v) = (x as f32 / 7.0 - 1.0, z as f32 / 7.0 - 1.0);
            let r = (1.0 - (u * u + v * v)).max(0.0);
            r * r * (3.0 - 2.0 * r) * (0.8 + 0.2 * bump(x, z))
        }),
        "mountain" => field(&mut b, 12, |x, z| {
            let (u, v) = (x as f32 / 6.0 - 1.0, z as f32 / 6.0 - 1.0);
            let r = (1.0 - (u * u + v * v).sqrt()).max(0.0);
            r.powf(1.15) * (0.55 + 0.45 * bump(x * 3 + 5, z * 7 + 2))
        }),
        // Bumpy earth, level in the middle where the characters stand.
        "ground" => field(&mut b, 40, |x, z| {
            let (u, v) = (x as f32 / 20.0 - 1.0, z as f32 / 20.0 - 1.0);
            let far = ((u * u + v * v).sqrt() * 2.2 - 0.35).clamp(0.0, 1.0);
            far * (bump(x, z) * 0.5 + bump(x / 3 + 40, z / 3) * 0.5)
        }),
        _ => {
            for (n, u) in [([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]), ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]), ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]), ([0.0, 1.0, 0.0], [0.0, 0.0, -1.0]), ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0])] {
                let r = cross(u, n);
                let p = |a: f32, c: f32| mul(add(n, add(mul(r, a), mul(u, c))), h);
                b.quad([p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)], SQ);
            }
        }
    }
    let n = b.v.len() as u32;
    (b.v, (0..n).collect())
}

/// An upright quad: `w` wide and `h` high, its bottom middle at the origin.
pub fn card(w: f32, h: f32) -> (Vec<Vert>, Vec<u32>) {
    let q = [[-w / 2.0, 0.0, 0.0], [w / 2.0, 0.0, 0.0], [w / 2.0, h, 0.0], [-w / 2.0, h, 0.0]];
    ((0..4).map(|i| Vert { pos: q[i], nrm: [0.0, 0.0, 1.0], uv: SQ[i], color: [1.0; 4] }).collect(), vec![0, 1, 2, 0, 2, 3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_face_outwards() {
        for s in super::super::format::SHAPES {
            let (v, i) = build(s);
            assert!(!v.is_empty() && i.len() % 3 == 0, "{s}");
            for t in i.chunks(3) {
                let p = [0, 1, 2].map(|k| v[t[k] as usize].pos);
                let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                if len(n) < 1e-6 {
                    continue;
                }
                assert!(dot(n, v[t[0] as usize].nrm) > 0.0, "{s}: a triangle is inside out");
                match s {
                    "plane" | "hill" | "mountain" | "ground" => assert!(n[1] >= 0.0, "{s}: faces down"),
                    _ => assert!(dot(n, mul(add(add(p[0], p[1]), p[2]), 1.0 / 3.0)) > 0.0, "{s}: faces in"),
                }
            }
        }
    }
}
