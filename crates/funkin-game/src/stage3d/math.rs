//! Small vector and matrix maths for the 3D stages (column-major, right
//! handed, y up, depth 0..1).

pub type V3 = [f32; 3];
pub type Quat = [f32; 4];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V3, k: f32) -> V3 {
    a.map(|v| v * k)
}
pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
#[inline]
pub fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 1e-8 {
        mul(a, 1.0 / l)
    } else {
        [0.0, 1.0, 0.0]
    }
}
pub fn lerp(a: V3, b: V3, t: f32) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4(pub [[f32; 4]; 4]);

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    pub fn mul(&self, r: &Mat4) -> Mat4 {
        let mut o = [[0.0; 4]; 4];
        for (c, col) in o.iter_mut().enumerate() {
            for (row, v) in col.iter_mut().enumerate() {
                *v = (0..4).map(|k| self.0[k][row] * r.0[c][k]).sum();
            }
        }
        Mat4(o)
    }

    pub fn translate(t: V3) -> Mat4 {
        let mut m = Self::IDENTITY;
        m.0[3] = [t[0], t[1], t[2], 1.0];
        m
    }

    pub fn trs(t: V3, r: Quat, s: V3) -> Mat4 {
        let [x, y, z, w] = r;
        let c0 = [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w)];
        let c1 = [2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w)];
        let c2 = [2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y)];
        let e = |c: V3, k: f32| [c[0] * k, c[1] * k, c[2] * k, 0.0];
        Mat4([e(c0, s[0]), e(c1, s[1]), e(c2, s[2]), [t[0], t[1], t[2], 1.0]])
    }

    // (Written out: 3D characters do these for every corner, each frame.)
    #[inline]
    pub fn point(&self, p: V3) -> V3 {
        let [a, b, c, d] = &self.0;
        [a[0] * p[0] + b[0] * p[1] + c[0] * p[2] + d[0], a[1] * p[0] + b[1] * p[1] + c[1] * p[2] + d[1], a[2] * p[0] + b[2] * p[1] + c[2] * p[2] + d[2]]
    }

    #[inline]
    pub fn dir(&self, p: V3) -> V3 {
        let [a, b, c, _] = &self.0;
        [a[0] * p[0] + b[0] * p[1] + c[0] * p[2], a[1] * p[0] + b[1] * p[1] + c[1] * p[2], a[2] * p[0] + b[2] * p[1] + c[2] * p[2]]
    }

    pub fn apply(&self, v: [f32; 4]) -> [f32; 4] {
        std::array::from_fn(|r| (0..4).map(|c| self.0[c][r] * v[c]).sum())
    }

    pub fn pos(&self) -> V3 {
        [self.0[3][0], self.0[3][1], self.0[3][2]]
    }

    /// `fov`: up and down, in radians.
    pub fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> Mat4 {
        let f = 1.0 / (fov / 2.0).tan();
        Mat4([[f / aspect, 0.0, 0.0, 0.0], [0.0, f, 0.0, 0.0], [0.0, 0.0, far / (near - far), -1.0], [0.0, 0.0, near * far / (near - far), 0.0]])
    }

    pub fn ortho(half: f32, near: f32, far: f32) -> Mat4 {
        Mat4([[1.0 / half, 0.0, 0.0, 0.0], [0.0, 1.0 / half, 0.0, 0.0], [0.0, 0.0, 1.0 / (near - far), 0.0], [0.0, 0.0, near / (near - far), 1.0]])
    }

    pub fn look_at(eye: V3, target: V3, up: V3) -> Mat4 {
        let f = norm(sub(target, eye));
        let up = if cross(f, up).iter().all(|v| v.abs() < 1e-4) { [0.0, 0.0, -1.0] } else { up };
        let r = norm(cross(f, up));
        let u = cross(r, f);
        Mat4([[r[0], u[0], -f[0], 0.0], [r[1], u[1], -f[1], 0.0], [r[2], u[2], -f[2], 0.0], [-dot(r, eye), -dot(u, eye), dot(f, eye), 1.0]])
    }

    pub fn inverse(&self) -> Mat4 {
        // Gauss-Jordan; a flat (zero scale) matrix comes back as it was.
        let mut a = self.0;
        let mut b = Self::IDENTITY.0;
        for i in 0..4 {
            let p = (i..4).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs())).unwrap_or(i);
            if a[p][i].abs() < 1e-12 {
                return *self;
            }
            a.swap(i, p);
            b.swap(i, p);
            let k = 1.0 / a[i][i];
            for c in 0..4 {
                a[i][c] *= k;
                b[i][c] *= k;
            }
            for r in 0..4 {
                if r != i {
                    let k = a[r][i];
                    for c in 0..4 {
                        a[r][c] -= k * a[i][c];
                        b[r][c] -= k * b[i][c];
                    }
                }
            }
        }
        Mat4(b)
    }
}

pub fn quat_mul(a: Quat, b: Quat) -> Quat {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

pub fn axis_angle(axis: V3, rad: f32) -> Quat {
    let (s, c) = (rad / 2.0).sin_cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

/// Degrees about x, then z, then y (so y always turns it on the spot).
pub fn euler(deg: V3) -> Quat {
    let r = deg.map(f32::to_radians);
    quat_mul(axis_angle([0.0, 1.0, 0.0], r[1]), quat_mul(axis_angle([0.0, 0.0, 1.0], r[2]), axis_angle([1.0, 0.0, 0.0], r[0])))
}

pub fn slerp(a: Quat, b: Quat, t: f32) -> Quat {
    let mut d: f32 = (0..4).map(|i| a[i] * b[i]).sum();
    let b = if d < 0.0 {
        d = -d;
        b.map(|v| -v)
    } else {
        b
    };
    let (ka, kb) = if d > 0.9995 {
        (1.0 - t, t)
    } else {
        let th = d.acos();
        (((1.0 - t) * th).sin() / th.sin(), (t * th).sin() / th.sin())
    };
    let q: Quat = std::array::from_fn(|i| a[i] * ka + b[i] * kb);
    let l = q.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-8);
    q.map(|v| v / l)
}

/// Where a ray meets a triangle: how far along it.
pub fn ray_triangle(o: V3, d: V3, t: [V3; 3]) -> Option<f32> {
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = sub(o, t[0]);
    let u = dot(s, p) / det;
    let q = cross(s, e1);
    let v = dot(d, q) / det;
    let at = dot(e2, q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && at > 1e-4).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V3, b: V3) {
        assert!(len(sub(a, b)) < 1e-3, "{a:?} {b:?}");
    }

    #[test]
    fn matrices() {
        let m = Mat4::trs([1.0, 2.0, 3.0], euler([20.0, 40.0, -10.0]), [2.0, 0.5, 1.0]);
        close(m.inverse().point(m.point([0.3, -4.0, 9.0])), [0.3, -4.0, 9.0]);
        // Turned a quarter about y, +z points along +x.
        close(Mat4::trs([0.0; 3], euler([0.0, 90.0, 0.0]), [1.0; 3]).point([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]);
        // What the camera looks at is in the middle of the picture, between near and far.
        let vp = Mat4::perspective(0.8, 1.5, 0.1, 100.0).mul(&Mat4::look_at([3.0, 4.0, 5.0], [0.0; 3], [0.0, 1.0, 0.0]));
        let c = vp.apply([0.0, 0.0, 0.0, 1.0]);
        assert!(c[0].abs() < 1e-4 && c[1].abs() < 1e-4 && c[2] / c[3] > 0.0 && c[2] / c[3] < 1.0);
    }

    #[test]
    fn rays() {
        let t = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.0]];
        assert_eq!(ray_triangle([0.0, 0.0, 5.0], [0.0, 0.0, -1.0], t), Some(5.0));
        assert_eq!(ray_triangle([5.0, 0.0, 5.0], [0.0, 0.0, -1.0], t), None);
    }
}
