//! Reads 3D models: glTF (`.glb`, `.gltf`, what Blender exports, with its
//! animations and bones) and `.obj` with its `.mtl`.

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;

use super::math::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trs {
    pub t: V3,
    pub r: Quat,
    pub s: V3,
}

impl Default for Trs {
    fn default() -> Self {
        Self { t: [0.0; 3], r: [0.0, 0.0, 0.0, 1.0], s: [1.0; 3] }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub local: Trs,
    /// A node given as a whole matrix (it can't be animated).
    pub matrix: Option<Mat4>,
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
}

/// One mesh part with one material.
#[derive(Debug, Clone, Default)]
pub struct Prim {
    pub pos: Vec<V3>,
    pub nrm: Vec<V3>,
    pub uv: Vec<[f32; 2]>,
    pub color: Vec<[f32; 4]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
    /// How each face shape moves its corners (by [`Model::faces`]).
    pub shapes: Vec<(usize, Vec<V3>)>,
    pub material: usize,
}

#[derive(Debug, Clone)]
pub struct Material {
    pub color: [f32; 4],
    pub image: Option<usize>,
    pub emissive: V3,
    pub emissive_image: Option<usize>,
    /// See-through (`BLEND`), or cut out where alpha is under this (`MASK`).
    pub blend: bool,
    pub cutoff: f32,
    pub unlit: bool,
    pub nearest: bool,
}

impl Default for Material {
    fn default() -> Self {
        Self { color: [1.0; 4], image: None, emissive: [0.0; 3], emissive_image: None, blend: false, cutoff: 0.0, unlit: false, nearest: false }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Skin {
    pub joints: Vec<usize>,
    pub inverse: Vec<Mat4>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Path3 {
    Move,
    Turn,
    Scale,
}

#[derive(Debug, Clone)]
pub struct Channel {
    pub node: usize,
    pub path: Path3,
    pub times: Vec<f32>,
    pub values: Vec<[f32; 4]>,
    pub step: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Anim {
    pub name: String,
    pub length: f32,
    pub channels: Vec<Channel>,
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub nodes: Vec<Node>,
    /// Parents before their children.
    pub order: Vec<usize>,
    pub meshes: Vec<Vec<Prim>>,
    pub materials: Vec<Material>,
    pub images: Vec<image::RgbaImage>,
    pub skins: Vec<Skin>,
    pub anims: Vec<Anim>,
    /// The names of its face shapes (Blender's shape keys).
    pub faces: Vec<String>,
    /// Where every node is, and which way it's turned, standing still.
    rest: Vec<(Mat4, Quat)>,
    /// The box it fills, standing still.
    pub min: V3,
    pub max: V3,
}

impl Model {
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = funkin_core::vfs::read(path).map_err(|e| e.to_string())?;
        let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        // (Only files beside the model, so a downloaded one can't reach elsewhere.)
        let beside = |name: &str| -> Result<Vec<u8>, String> {
            let name = percent(name).replace('\\', "/");
            if name.starts_with('/') || name.contains(':') || name.split('/').any(|p| p == "..") {
                return Err(format!("{name}: outside the model's folder"));
            }
            funkin_core::vfs::read(&dir.join(&name)).map_err(|e| format!("{name}: {e}"))
        };
        let mut m = match ext.as_str() {
            "glb" | "gltf" => gltf(&bytes, &beside)?,
            "obj" => obj(&String::from_utf8_lossy(&bytes), &beside)?,
            e => return Err(format!(".{e} models aren't supported: export glTF (.glb) from Blender")),
        };
        m.finish()?;
        Ok(m)
    }

    fn finish(&mut self) -> Result<(), String> {
        let n = self.nodes.len();
        let mut done = vec![false; n];
        while self.order.len() < n {
            let before = self.order.len();
            for i in 0..n {
                if !done[i] && self.nodes[i].parent.is_none_or(|p| done.get(p).copied().unwrap_or(true)) {
                    done[i] = true;
                    self.order.push(i);
                }
            }
            if self.order.len() == before {
                return Err("the model's parts are parented in a circle".into());
            }
        }
        let world = self.pose(None);
        self.rest = world.iter().map(|m| (*m, [0.0, 0.0, 0.0, 1.0])).collect();
        for &i in &self.order.clone() {
            let up = self.nodes[i].parent.and_then(|p| self.rest.get(p)).map_or([0.0, 0.0, 0.0, 1.0], |r| r.1);
            self.rest[i].1 = quat_mul(up, self.nodes[i].local.r);
        }
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (i, node) in self.nodes.iter().enumerate() {
            for p in node.mesh.and_then(|m| self.meshes.get(m)).into_iter().flatten() {
                let skinned = node.skin.and_then(|s| self.skins.get(s)).filter(|_| !p.joints.is_empty());
                let mats = skinned.map(|s| s.matrices(&world));
                for (k, v) in p.pos.iter().enumerate() {
                    let w = match &mats {
                        Some(m) => skin_point(m, p.joints[k], p.weights[k], *v),
                        None => world[i].point(*v),
                    };
                    for a in 0..3 {
                        lo[a] = lo[a].min(w[a]);
                        hi[a] = hi[a].max(w[a]);
                    }
                }
            }
        }
        if lo[0] > hi[0] {
            return Err("the model has nothing to draw".into());
        }
        (self.min, self.max) = (lo, hi);
        Ok(())
    }

    /// Where every node is, in animation `anim` at that many seconds.
    pub fn pose(&self, anim: Option<(usize, f32)>) -> Vec<Mat4> {
        self.placed(&self.locals(anim))
    }

    /// Every node from its parent, in animation `anim` at that many seconds.
    pub fn locals(&self, anim: Option<(usize, f32)>) -> Vec<Trs> {
        let mut local: Vec<Trs> = self.nodes.iter().map(|n| n.local).collect();
        if let Some((a, t)) = anim.and_then(|(a, t)| Some((self.anims.get(a)?, t))) {
            let t = if a.length > 0.0 { t.rem_euclid(a.length) } else { 0.0 };
            for c in &a.channels {
                let v = c.at(t);
                let Some(l) = local.get_mut(c.node) else { continue };
                match c.path {
                    Path3::Move => l.t = [v[0], v[1], v[2]],
                    Path3::Turn => l.r = v,
                    Path3::Scale => l.s = [v[0], v[1], v[2]],
                }
            }
        }
        local
    }

    pub fn placed(&self, local: &[Trs]) -> Vec<Mat4> {
        let mut out = vec![Mat4::IDENTITY; self.nodes.len()];
        for &i in &self.order {
            let n = &self.nodes[i];
            let m = n.matrix.unwrap_or_else(|| Mat4::trs(local[i].t, local[i].r, local[i].s));
            out[i] = n.parent.and_then(|p| out.get(p).copied()).map_or(m, |p| p.mul(&m));
        }
        out
    }

    pub fn bone(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    /// The parts a pose can move, parents first, with how deep they are:
    /// its bones, or for a model without any, all its parts.
    pub fn bones(&self) -> Vec<(usize, usize)> {
        let joints: std::collections::HashSet<usize> = self.skins.iter().flat_map(|s| s.joints.iter().copied()).collect();
        let ok = |i: usize| !self.nodes[i].name.is_empty() && self.nodes[i].matrix.is_none() && if joints.is_empty() { true } else { joints.contains(&i) };
        fn walk(m: &Model, up: Option<usize>, deep: usize, ok: &dyn Fn(usize) -> bool, out: &mut Vec<(usize, usize)>) {
            for i in 0..m.nodes.len() {
                if m.nodes[i].parent == up {
                    if ok(i) {
                        out.push((i, deep));
                    }
                    walk(m, Some(i), deep + ok(i) as usize, ok, out);
                }
            }
        }
        let mut out = vec![];
        walk(self, None, 0, &ok, &mut out);
        out
    }

    /// Where a node is, standing still.
    pub fn rest_of(&self, i: usize) -> Mat4 {
        self.rest.get(i).map_or(Mat4::IDENTITY, |r| r.0)
    }

    /// Turn, shift and stretch a node by the model's own directions.
    pub fn bend(&self, local: &mut [Trs], i: usize, turn: Quat, shift: V3, size: V3) {
        let up = self.nodes[i].parent.and_then(|p| self.rest.get(p));
        let q = up.map_or([0.0, 0.0, 0.0, 1.0], |r| r.1);
        let back = [-q[0], -q[1], -q[2], q[3]];
        let l = &mut local[i];
        l.r = quat_mul(quat_mul(back, quat_mul(turn, q)), l.r);
        l.t = add(l.t, up.map_or(shift, |r| r.0.inverse().dir(shift)));
        // Each of its own axes takes the size of the direction it lies along.
        let own = Mat4::trs([0.0; 3], self.rest[i].1, [1.0; 3]);
        for k in 0..3 {
            let a = own.0[k];
            let along = (0..3).max_by(|x, y| a[*x].abs().total_cmp(&a[*y].abs())).unwrap_or(k);
            l.s[k] *= size[along];
        }
    }

    #[cfg(test)]
    fn triangles(&self) -> usize {
        self.nodes.iter().filter_map(|n| self.meshes.get(n.mesh?)).flatten().map(|p| p.idx.len() / 3).sum()
    }
}

impl Skin {
    pub fn matrices(&self, world: &[Mat4]) -> Vec<Mat4> {
        self.joints.iter().enumerate().map(|(i, &j)| world.get(j).copied().unwrap_or(Mat4::IDENTITY).mul(self.inverse.get(i).unwrap_or(&Mat4::IDENTITY))).collect()
    }
}

/// The one matrix a corner's bones make together.
#[inline]
#[allow(clippy::needless_range_loop)]
pub fn skin_matrix(m: &[Mat4], j: [u16; 4], w: [f32; 4]) -> Mat4 {
    if w[0] > 0.999 {
        return m.get(j[0] as usize).copied().unwrap_or(Mat4::IDENTITY);
    }
    let mut o = [[0.0f32; 4]; 4];
    for k in 0..4 {
        if let Some(b) = m.get(j[k] as usize).filter(|_| w[k] > 0.0) {
            for c in 0..4 {
                for r in 0..4 {
                    o[c][r] += b.0[c][r] * w[k];
                }
            }
        }
    }
    Mat4(o)
}

pub fn skin_point(m: &[Mat4], j: [u16; 4], w: [f32; 4], p: V3) -> V3 {
    let mut o = [0.0; 3];
    for k in 0..4 {
        if w[k] > 0.0 {
            if let Some(m) = m.get(j[k] as usize) {
                o = add(o, mul(m.point(p), w[k]));
            }
        }
    }
    o
}

pub fn skin_dir(m: &[Mat4], j: [u16; 4], w: [f32; 4], p: V3) -> V3 {
    let mut o = [0.0; 3];
    for k in 0..4 {
        if w[k] > 0.0 {
            if let Some(m) = m.get(j[k] as usize) {
                o = add(o, mul(m.dir(p), w[k]));
            }
        }
    }
    norm(o)
}

impl Channel {
    fn at(&self, t: f32) -> [f32; 4] {
        let i = self.times.partition_point(|&x| x <= t);
        let last = self.values.len().min(self.times.len()).saturating_sub(1);
        if i == 0 || last == 0 {
            return self.values[0];
        }
        if i > last {
            return self.values[last];
        }
        let (a, b) = (self.values[i - 1], self.values[i]);
        if self.step {
            return a;
        }
        let k = (t - self.times[i - 1]) / (self.times[i] - self.times[i - 1]).max(1e-6);
        if self.path == Path3::Turn {
            slerp(a, b, k)
        } else {
            std::array::from_fn(|n| a[n] + (b[n] - a[n]) * k)
        }
    }
}

type Beside<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, String>;

fn percent(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        if let Some(h) = hex {
            out.push(h);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn base64(s: &str) -> Vec<u8> {
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

fn uri(u: &str, beside: Beside) -> Result<Vec<u8>, String> {
    match u.strip_prefix("data:").and_then(|d| d.split_once("base64,")) {
        Some((_, d)) => Ok(base64(d)),
        None => beside(u),
    }
}

fn picture(b: &[u8]) -> Result<image::RgbaImage, String> {
    image::load_from_memory(b).map(|i| i.to_rgba8()).map_err(|e| format!("a picture in the model: {e}"))
}

struct Gltf<'a> {
    v: &'a Value,
    bufs: Vec<Vec<u8>>,
}

fn u(v: &Value, k: &str) -> Option<usize> {
    v.get(k)?.as_u64().map(|n| n as usize)
}
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map_or(&[], |a| a.as_slice())
}
fn floats<const N: usize>(v: Option<&Value>, d: [f32; N]) -> [f32; N] {
    let Some(a) = v.and_then(Value::as_array) else { return d };
    std::array::from_fn(|i| a.get(i).and_then(Value::as_f64).map_or(d[i], |x| x as f32))
}

impl Gltf<'_> {
    fn view(&self, i: usize) -> Result<(&[u8], usize), String> {
        let b = list(self.v, "bufferViews").get(i).ok_or("a missing buffer view")?;
        let buf = self.bufs.get(u(b, "buffer").unwrap_or(0)).ok_or("a missing buffer")?;
        let (at, n) = (u(b, "byteOffset").unwrap_or(0), u(b, "byteLength").unwrap_or(0));
        Ok((at.checked_add(n).and_then(|e| buf.get(at..e)).ok_or("the model file is cut short")?, u(b, "byteStride").unwrap_or(0)))
    }

    /// An accessor's numbers, `n` per element, as floats (whole numbers
    /// scaled to 0..1 when it says so).
    fn read(&self, i: usize) -> Result<(Vec<f32>, usize), String> {
        let a = list(self.v, "accessors").get(i).ok_or("a missing accessor")?;
        let (mut out, n) = self.values(a, u(a, "count").unwrap_or(0))?;
        // Only the ones that differ, written on their own (Blender's face shapes).
        if let Some(s) = a.get("sparse") {
            let count = u(s, "count").unwrap_or(0);
            let part = |k: &str, kind: &Value, c: Option<&Value>| {
                let mut v = s.get(k).cloned().unwrap_or(Value::Null);
                v["type"] = kind.clone();
                if let Some(c) = c {
                    v["componentType"] = c.clone();
                }
                self.values(&v, count)
            };
            let at = part("indices", &Value::from("SCALAR"), None)?.0;
            let new = part("values", a.get("type").unwrap_or(&Value::Null), a.get("componentType"))?.0;
            for (k, v) in at.iter().zip(new.chunks_exact(n)) {
                let k = *k as usize * n;
                out.get_mut(k..k + n).ok_or("a mesh points at corners it doesn't have")?.copy_from_slice(v);
            }
        }
        Ok((out, n))
    }

    fn values(&self, a: &Value, count: usize) -> Result<(Vec<f32>, usize), String> {
        let n = match a.get("type").and_then(Value::as_str).unwrap_or("") {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            t => return Err(format!("{t} data isn't supported")),
        };
        let kind = u(a, "componentType").unwrap_or(5126);
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            _ => 4,
        };
        let normal = a.get("normalized").and_then(Value::as_bool).unwrap_or(false);
        let Some(view) = u(a, "bufferView") else { return Ok((vec![0.0; count.min(1 << 24) * n], n)) };
        let (d, stride) = self.view(view)?;
        let stride = if stride == 0 { n * size } else { stride };
        let at = u(a, "byteOffset").unwrap_or(0);
        if count > 0 && at.saturating_add((count - 1).saturating_mul(stride)).saturating_add(n * size) > d.len() {
            return Err("the model file is cut short".into());
        }
        let mut out = Vec::with_capacity(count * n);
        for e in 0..count {
            for c in 0..n {
                let p = &d[at + e * stride + c * size..];
                out.push(match kind {
                    5120 => p[0] as i8 as f32 / if normal { 127.0 } else { 1.0 },
                    5121 => p[0] as f32 / if normal { 255.0 } else { 1.0 },
                    5122 => i16::from_le_bytes([p[0], p[1]]) as f32 / if normal { 32767.0 } else { 1.0 },
                    5123 => u16::from_le_bytes([p[0], p[1]]) as f32 / if normal { 65535.0 } else { 1.0 },
                    5125 => u32::from_le_bytes([p[0], p[1], p[2], p[3]]) as f32,
                    _ => f32::from_le_bytes([p[0], p[1], p[2], p[3]]),
                });
            }
        }
        Ok((out, n))
    }

    fn vecs<const N: usize>(&self, i: usize, fill: f32) -> Result<Vec<[f32; N]>, String> {
        let (d, n) = self.read(i)?;
        Ok(d.chunks(n).map(|c| std::array::from_fn(|k| c.get(k).copied().unwrap_or(fill))).collect())
    }
}

fn gltf(bytes: &[u8], beside: Beside) -> Result<Model, String> {
    let (json, bin) = if bytes.starts_with(b"glTF") {
        let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let (mut at, mut json, mut bin) = (12, None, None);
        while let (Some(n), Some(kind)) = (word(at), word(at + 4)) {
            let part = bytes.get(at + 8..at + 8 + n).ok_or("the model file is cut short")?;
            match kind {
                0x4E4F534A => json = Some(part),
                0x004E4942 => bin = Some(part.to_vec()),
                _ => {}
            }
            at += 8 + n;
        }
        (json.ok_or("not a glTF file")?, bin)
    } else {
        (bytes, None)
    };
    let v: Value = serde_json::from_slice(json).map_err(|e| format!("not a glTF file: {e}"))?;
    if let Some(e) = list(&v, "extensionsRequired").iter().filter_map(Value::as_str).find(|e| e.contains("draco") || e.contains("meshopt") || e.contains("basisu")) {
        return Err(format!("it is compressed ({e}): export it from Blender with compression off"));
    }
    let mut bufs = Vec::new();
    for b in list(&v, "buffers") {
        bufs.push(match b.get("uri").and_then(Value::as_str) {
            Some(s) => uri(s, beside)?,
            None => bin.clone().unwrap_or_default(),
        });
    }
    let g = Gltf { v: &v, bufs };
    let mut m = Model::default();
    for i in list(&v, "images") {
        let b = match (i.get("uri").and_then(Value::as_str), u(i, "bufferView")) {
            (Some(s), _) => uri(s, beside)?,
            (_, Some(b)) => g.view(b)?.0.to_vec(),
            _ => return Err("a picture without data".into()),
        };
        m.images.push(picture(&b)?);
    }
    let tex = |t: Option<&Value>| -> Option<(usize, bool)> {
        let t = list(&v, "textures").get(u(t?, "index")?)?;
        let near = u(t, "sampler").and_then(|s| u(list(&v, "samplers").get(s)?, "magFilter")) == Some(9728);
        Some((u(t, "source")?, near))
    };
    for t in list(&v, "materials") {
        let p = t.get("pbrMetallicRoughness").unwrap_or(&Value::Null);
        let image = tex(p.get("baseColorTexture"));
        let ext = t.get("extensions").unwrap_or(&Value::Null);
        let power = ext.pointer("/KHR_materials_emissive_strength/emissiveStrength").and_then(Value::as_f64).unwrap_or(1.0) as f32;
        let mode = t.get("alphaMode").and_then(Value::as_str).unwrap_or("OPAQUE");
        m.materials.push(Material {
            color: floats(p.get("baseColorFactor"), [1.0; 4]),
            image: image.map(|i| i.0),
            emissive: mul(floats(t.get("emissiveFactor"), [0.0; 3]), power),
            emissive_image: tex(t.get("emissiveTexture")).map(|i| i.0),
            blend: mode == "BLEND",
            cutoff: if mode == "MASK" { t.get("alphaCutoff").and_then(Value::as_f64).unwrap_or(0.5) as f32 } else { 0.0 },
            unlit: ext.get("KHR_materials_unlit").is_some(),
            nearest: image.is_some_and(|i| i.1),
        });
    }
    // The last one is for parts without a material.
    let plain = m.materials.len();
    m.materials.push(Material::default());
    for mesh in list(&v, "meshes") {
        let mut prims = Vec::new();
        let names = mesh.pointer("/extras/targetNames").and_then(Value::as_array);
        for p in list(mesh, "primitives") {
            if u(p, "mode").unwrap_or(4) != 4 {
                continue;
            }
            let at = p.get("attributes").unwrap_or(&Value::Null);
            let Some(pos) = u(at, "POSITION") else { continue };
            let pos: Vec<V3> = g.vecs(pos, 0.0)?;
            let n = pos.len();
            let idx: Vec<u32> = match u(p, "indices") {
                // (Read as floats, exact to 16 million.)
                Some(i) => g.read(i)?.0.iter().map(|&f| f as u32).collect(),
                None => (0..n as u32).collect(),
            };
            if idx.iter().any(|&i| i as usize >= n) {
                return Err("a mesh points at corners it doesn't have".into());
            }
            let material = u(p, "material").filter(|&i| i < plain).unwrap_or(plain);
            let mut uv: Vec<[f32; 2]> = u(at, "TEXCOORD_0").map(|i| g.vecs(i, 0.0)).transpose()?.unwrap_or_default();
            // `KHR_texture_transform`: the picture moved and scaled.
            if let Some(t) = list(&v, "materials").get(material).and_then(|m| m.pointer("/pbrMetallicRoughness/baseColorTexture/extensions/KHR_texture_transform")) {
                let (o, s): ([f32; 2], [f32; 2]) = (floats(t.get("offset"), [0.0; 2]), floats(t.get("scale"), [1.0; 2]));
                let (sin, cos) = (t.get("rotation").and_then(Value::as_f64).unwrap_or(0.0) as f32).sin_cos();
                for q in &mut uv {
                    let (x, y) = (q[0] * s[0], q[1] * s[1]);
                    *q = [o[0] + cos * x + sin * y, o[1] - sin * x + cos * y];
                }
            }
            prims.push(Prim {
                nrm: u(at, "NORMAL").map(|i| g.vecs(i, 0.0)).transpose()?.unwrap_or_default(),
                uv,
                color: u(at, "COLOR_0").map(|i| g.vecs(i, 1.0)).transpose()?.unwrap_or_default(),
                joints: u(at, "JOINTS_0").map(|i| g.vecs::<4>(i, 0.0)).transpose()?.unwrap_or_default().into_iter().map(|j| j.map(|f| f as u16)).collect(),
                weights: u(at, "WEIGHTS_0").map(|i| g.vecs(i, 0.0)).transpose()?.unwrap_or_default(),
                shapes: list(p, "targets")
                    .iter()
                    .enumerate()
                    .filter_map(|(k, t)| {
                        let d = g.vecs::<3>(u(t, "POSITION")?, 0.0).ok().filter(|d| d.len() == n)?;
                        let name = names.and_then(|v| v.get(k)?.as_str()).map_or_else(|| format!("shape {}", k + 1), str::to_owned);
                        let at = m.faces.iter().position(|f| *f == name).unwrap_or_else(|| {
                            m.faces.push(name);
                            m.faces.len() - 1
                        });
                        Some((at, d))
                    })
                    .collect(),
                pos,
                idx,
                material,
            }
            .whole());
        }
        m.meshes.push(prims);
    }
    for n in list(&v, "nodes") {
        m.nodes.push(Node {
            name: n.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
            parent: None,
            local: Trs { t: floats(n.get("translation"), [0.0; 3]), r: floats(n.get("rotation"), [0.0, 0.0, 0.0, 1.0]), s: floats(n.get("scale"), [1.0; 3]) },
            matrix: n.get("matrix").map(|x| {
                let f: [f32; 16] = floats(Some(x), [0.0; 16]);
                Mat4(std::array::from_fn(|c| std::array::from_fn(|r| f[c * 4 + r])))
            }),
            mesh: u(n, "mesh"),
            skin: u(n, "skin"),
        });
    }
    for (i, n) in list(&v, "nodes").iter().enumerate() {
        for c in list(n, "children").iter().filter_map(Value::as_u64) {
            if let Some(k) = m.nodes.get_mut(c as usize) {
                k.parent = Some(i);
            }
        }
    }
    for s in list(&v, "skins") {
        let inverse = match u(s, "inverseBindMatrices") {
            Some(i) => g.vecs::<16>(i, 0.0)?.into_iter().map(|f| Mat4(std::array::from_fn(|c| std::array::from_fn(|r| f[c * 4 + r])))).collect(),
            None => vec![],
        };
        m.skins.push(Skin { joints: list(s, "joints").iter().filter_map(Value::as_u64).map(|j| j as usize).collect(), inverse });
    }
    for (i, a) in list(&v, "animations").iter().enumerate() {
        let mut an = Anim { name: a.get("name").and_then(Value::as_str).map_or_else(|| format!("animation {}", i + 1), str::to_owned), ..Default::default() };
        for c in list(a, "channels") {
            let path = match c.pointer("/target/path").and_then(Value::as_str) {
                Some("translation") => Path3::Move,
                Some("rotation") => Path3::Turn,
                Some("scale") => Path3::Scale,
                _ => continue,
            };
            let (Some(node), Some(s)) = (c.get("target").and_then(|t| u(t, "node")), u(c, "sampler").and_then(|s| list(a, "samplers").get(s))) else { continue };
            let (Some(ti), Some(vi)) = (u(s, "input"), u(s, "output")) else { continue };
            let times = g.read(ti)?.0;
            let mut values: Vec<[f32; 4]> = g.vecs(vi, 0.0)?;
            let how = s.get("interpolation").and_then(Value::as_str).unwrap_or("LINEAR");
            if how == "CUBICSPLINE" {
                // In-tangent, value, out-tangent: the values are close enough.
                values = values.chunks(3).filter_map(|c| c.get(1).copied()).collect();
            }
            if times.is_empty() || values.is_empty() {
                continue;
            }
            an.length = an.length.max(times[times.len() - 1]);
            an.channels.push(Channel { node, path, times, values, step: how == "STEP" });
        }
        m.anims.push(an);
    }
    Ok(m)
}

impl Prim {
    /// Fill in what the file left out, and drop bones that don't match.
    pub fn whole(mut self) -> Self {
        let n = self.pos.len();
        if self.nrm.len() != n {
            // Flat shading: each triangle gets its own corners.
            let old = std::mem::take(&mut self);
            let take = |i: u32| i as usize;
            let mut p = Prim { material: old.material, ..Default::default() };
            for t in old.idx.chunks_exact(3) {
                let c = [take(t[0]), take(t[1]), take(t[2])];
                let nn = norm(cross(sub(old.pos[c[1]], old.pos[c[0]]), sub(old.pos[c[2]], old.pos[c[0]])));
                for i in c {
                    p.idx.push(p.pos.len() as u32);
                    p.pos.push(old.pos[i]);
                    p.nrm.push(nn);
                    if let Some(v) = old.uv.get(i) {
                        p.uv.push(*v);
                    }
                    if let Some(v) = old.color.get(i) {
                        p.color.push(*v);
                    }
                    if let (Some(j), Some(w)) = (old.joints.get(i), old.weights.get(i)) {
                        p.joints.push(*j);
                        p.weights.push(*w);
                    }
                }
            }
            p.shapes = old.shapes.iter().map(|(f, d)| (*f, old.idx.chunks_exact(3).flatten().map(|&i| d[i as usize]).collect())).collect();
            self = p;
        }
        let n = self.pos.len();
        self.uv.resize(n, [0.0; 2]);
        self.color.resize(n, [1.0; 4]);
        self.shapes.retain(|s| s.1.len() == n);
        if self.joints.len() != n || self.weights.len() != n {
            self.joints.clear();
            self.weights.clear();
        }
        self
    }
}

fn obj(text: &str, beside: Beside) -> Result<Model, String> {
    let mut m = Model::default();
    let (mut pos, mut uvs, mut nrm): (Vec<V3>, Vec<[f32; 2]>, Vec<V3>) = Default::default();
    let mut mats: HashMap<String, usize> = HashMap::new();
    m.materials.push(Material::default());
    let mut parts: HashMap<usize, Prim> = HashMap::new();
    let mut cur = 0;
    let num = |s: Option<&str>| s.and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
    for line in text.lines() {
        let mut w = line.split_whitespace();
        match w.next() {
            Some("v") => pos.push([num(w.next()), num(w.next()), num(w.next())]),
            Some("vt") => uvs.push([num(w.next()), 1.0 - num(w.next())]),
            Some("vn") => nrm.push([num(w.next()), num(w.next()), num(w.next())]),
            Some("usemtl") => cur = mats.get(line.trim()[6..].trim()).copied().unwrap_or(0),
            Some("mtllib") => {
                let Ok(b) = beside(line.trim()[6..].trim()) else { continue };
                for l in String::from_utf8_lossy(&b).lines() {
                    let mut w = l.split_whitespace();
                    let k = w.next().unwrap_or("");
                    let last = m.materials.len() - 1;
                    match k {
                        "newmtl" => {
                            let name = l.trim()[6..].trim().to_owned();
                            mats.insert(name.clone(), m.materials.len());
                            m.materials.push(Material { ..Default::default() });
                        }
                        // (These files keep screen colours; the engine lights in linear ones.)
                        "Kd" if last > 0 => {
                            let c: V3 = std::array::from_fn(|_| num(w.next()).powf(2.2));
                            m.materials[last].color = [c[0], c[1], c[2], m.materials[last].color[3]];
                        }
                        "Ke" if last > 0 => m.materials[last].emissive = std::array::from_fn(|_| num(w.next())),
                        "d" if last > 0 => {
                            m.materials[last].color[3] = num(w.next());
                            m.materials[last].blend = m.materials[last].color[3] < 0.99;
                        }
                        "map_Kd" if last > 0 => {
                            if let Ok(i) = beside(l.trim()[6..].trim()).and_then(|b| picture(&b)) {
                                m.materials[last].image = Some(m.images.len());
                                m.materials[last].color = [1.0; 4];
                                m.images.push(i);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("f") => {
                let at = |s: Option<&str>, n: usize| -> Option<usize> {
                    let i: i64 = s?.parse().ok()?;
                    let i = if i < 0 { n as i64 + i } else { i - 1 };
                    (0..n as i64).contains(&i).then_some(i as usize)
                };
                let c: Vec<(usize, Option<usize>, Option<usize>)> = w
                    .filter_map(|c| {
                        let mut p = c.split('/');
                        Some((at(p.next(), pos.len())?, at(p.next(), uvs.len()), at(p.next(), nrm.len())))
                    })
                    .collect();
                let part = parts.entry(cur).or_insert_with(|| Prim { material: cur, ..Default::default() });
                for k in 2..c.len() {
                    let t = [c[0], c[k - 1], c[k]];
                    let flat = norm(cross(sub(pos[t[1].0], pos[t[0].0]), sub(pos[t[2].0], pos[t[0].0])));
                    for (p, q, n) in t {
                        part.idx.push(part.pos.len() as u32);
                        part.pos.push(pos[p]);
                        part.uv.push(q.map_or([0.0; 2], |q| uvs[q]));
                        part.nrm.push(n.map_or(flat, |n| nrm[n]));
                    }
                }
            }
            _ => {}
        }
    }
    let mut prims: Vec<Prim> = parts.into_values().map(Prim::whole).collect();
    prims.sort_by_key(|p| p.material);
    m.meshes.push(prims);
    m.nodes.push(Node { mesh: Some(0), ..Default::default() });
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(n: &str) -> Result<Vec<u8>, String> {
        Err(n.to_owned())
    }

    #[test]
    fn reads_an_obj() {
        let mut m = obj("v 0 0 0\nv 1 0 0\nv 1 2 0\nv 0 2 0\nf 1 2 3 4\n", &none).unwrap();
        m.finish().unwrap();
        assert_eq!((m.triangles(), m.max), (2, [1.0, 2.0, 0.0]));
        assert_eq!(m.meshes[0][0].nrm[0], [0.0, 0.0, 1.0]);
    }

    #[test]
    fn reads_a_gltf_with_an_animation() {
        // One triangle under a node that slides 0 -> 4 along x in 2 seconds.
        let mut b: Vec<u8> = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, /* times */ 0.0, 2.0, /* moves */ 0.0, 0.0, 0.0, 4.0, 0.0, 0.0] {
            b.extend(f.to_le_bytes());
        }
        let v = serde_json::json!({
            "buffers": [{ "byteLength": b.len() }],
            "bufferViews": [{ "buffer": 0, "byteLength": 36 }, { "buffer": 0, "byteOffset": 36, "byteLength": 8 }, { "buffer": 0, "byteOffset": 44, "byteLength": 24 }],
            "accessors": [
                { "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3" },
                { "bufferView": 1, "componentType": 5126, "count": 2, "type": "SCALAR" },
                { "bufferView": 2, "componentType": 5126, "count": 2, "type": "VEC3" }],
            "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
            "nodes": [{ "children": [1], "translation": [0, 5, 0] }, { "mesh": 0 }],
            "animations": [{ "name": "slide", "samplers": [{ "input": 1, "output": 2 }], "channels": [{ "sampler": 0, "target": { "node": 1, "path": "translation" } }] }]
        })
        .to_string();
        let mut v = v.into_bytes();
        while v.len() % 4 != 0 {
            v.push(b' ');
        }
        let mut f = b"glTF\x02\0\0\0\0\0\0\0".to_vec();
        for (kind, part) in [(0x4E4F534Au32, &v), (0x004E4942, &b)] {
            f.extend((part.len() as u32).to_le_bytes());
            f.extend(kind.to_le_bytes());
            f.extend(part);
        }
        let mut m = gltf(&f, &none).unwrap();
        m.finish().unwrap();
        assert_eq!((m.min, m.max), ([0.0, 5.0, 0.0], [1.0, 6.0, 0.0]));
        assert_eq!(m.anims[0].name, "slide");
        assert_eq!(m.pose(Some((0, 1.0)))[1].pos(), [2.0, 5.0, 0.0]);
        // A cut-short file is an error, not a crash.
        f.truncate(f.len() - 8);
        assert!(gltf(&f, &none).is_err());
    }
}
