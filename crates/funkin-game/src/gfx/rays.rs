//! Lighting for 3D stages beyond the plain shadow map: screen space (what the
//! picture itself shows blocks the light) and ray traced (rays through the
//! scene's triangles, in shaders, so any graphics card can). Both fill one
//! picture: light from the lamps and around in its colour, the sun's
//! visibility in its alpha, which the 3D shader multiplies in.

use std::sync::{Arc, OnceLock};

use super::three::{Env, Item, Kind, Mesh, Tex, Vert};
use super::Gfx;
use crate::stage3d::math::{cross, sub, Mat4, V3};

pub use crate::settings::Lighting3d as Lighting;

/// Options > 3D Graphics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opts {
    pub msaa: u32,
    pub supersample: bool,
    pub fxaa: bool,
    pub lighting: Lighting,
    /// Rays per pixel, when tracing.
    pub rays: u32,
    /// Trace a quarter as many pixels, and fit the light to the full picture.
    pub half: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self { msaa: 4, supersample: false, fxaa: false, lighting: Lighting::Screen, rays: 2, half: true }
    }
}

/// A box of a tree, in reading order: `skip` is where to go when a ray misses
/// it, `leaf` what it holds (0: boxes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Node {
    lo: V3,
    skip: u32,
    hi: V3,
    leaf: u32,
}

#[derive(Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    /// Corner, edge, edge.
    tris: Vec<[[f32; 4]; 3]>,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct Inst {
    inv: [[f32; 4]; 4],
    color: [f32; 4],
    /// Its light, and where its tree starts (as a whole number's bits).
    glow: [f32; 3],
    root: u32,
    tris: u32,
    pad: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct More {
    /// The view the frame before.
    before: [[f32; 4]; 4],
    /// The characters' cards, from the scene to their own space.
    cards: [[[f32; 4]; 4]; 3],
    /// Width, height, frame, whether there's a frame before.
    size: [f32; 4],
    /// Mode, rays a pixel, cards, things.
    mode: [f32; 4],
}

type Box3 = (V3, V3);
const NONE: Box3 = ([f32::MAX; 3], [f32::MIN; 3]);

fn join(a: Box3, b: Box3) -> Box3 {
    (std::array::from_fn(|i| a.0[i].min(b.0[i])), std::array::from_fn(|i| a.1[i].max(b.1[i])))
}

fn area(b: Box3) -> f32 {
    let d = sub(b.1, b.0);
    if d[0] < 0.0 {
        return 0.0;
    }
    d[0] * d[1] + d[1] * d[2] + d[2] * d[0]
}

/// Sort `ids` into a tree over their boxes; `leaf(first, count)` names a leaf.
fn grow(boxes: &[Box3], ids: &mut [u32], first: u32, most: usize, leaf: &dyn Fn(&[u32], u32) -> u32, out: &mut Vec<Node>) {
    let all = ids.iter().fold(NONE, |b, &i| join(b, boxes[i as usize]));
    let at = out.len();
    out.push(Node { lo: all.0, skip: 0, hi: all.1, leaf: 0 });
    let mid = |i: u32, k: usize| boxes[i as usize].0[k] + boxes[i as usize].1[k];
    let span = ids.iter().fold(NONE, |b, &i| {
        let m = std::array::from_fn(|k| mid(i, k));
        join(b, (m, m))
    });
    // The best of twelve cuts along each side.
    const BINS: usize = 12;
    let slot = |i: u32, k: usize| (((mid(i, k) - span.0[k]) / (span.1[k] - span.0[k]) * BINS as f32) as usize).min(BINS - 1);
    let mut best = (f32::MAX, 0, 0);
    for k in (0..3).filter(|&k| ids.len() > 1 && span.1[k] > span.0[k]) {
        let mut bins = [(NONE, 0usize); BINS];
        for &i in ids.iter() {
            let b = &mut bins[slot(i, k)];
            *b = (join(b.0, boxes[i as usize]), b.1 + 1);
        }
        for c in 1..BINS {
            let side = |r: &[(Box3, usize)]| r.iter().fold((NONE, 0), |a, b| (join(a.0, b.0), a.1 + b.1));
            let (l, r) = (side(&bins[..c]), side(&bins[c..]));
            let cost = area(l.0) * l.1 as f32 + area(r.0) * r.1 as f32;
            if l.1 > 0 && r.1 > 0 && cost < best.0 {
                best = (cost, k, c);
            }
        }
    }
    // Looking in two boxes costs about as much as one more triangle.
    let whole = area(all) * (ids.len() as f32 - 1.0);
    if ids.len() <= most && (ids.len() == 1 || best.0 >= whole) || (best.0 == f32::MAX && ids.len() <= 255) {
        out[at].leaf = leaf(ids, first);
        out[at].skip = out.len() as u32;
        return;
    }
    let mut cut = ids.len() / 2;
    if best.0 < f32::MAX {
        ids.sort_by_key(|&i| slot(i, best.1) >= best.2);
        cut = ids.iter().filter(|&&i| slot(i, best.1) < best.2).count();
    }
    let (a, b) = ids.split_at_mut(cut);
    grow(boxes, a, first, most, leaf, out);
    grow(boxes, b, first + cut as u32, most, leaf, out);
    out[at].skip = out.len() as u32;
}

impl Tree {
    pub fn new(pos: &[V3], idx: &[u32]) -> Self {
        let tri: Vec<[V3; 3]> = idx.chunks_exact(3).map(|t| [0, 1, 2].map(|k| pos[t[k] as usize])).filter(|t| cross(sub(t[1], t[0]), sub(t[2], t[0])) != [0.0; 3]).collect();
        let boxes: Vec<Box3> = tri.iter().map(|t| t.iter().fold(NONE, |b, p| join(b, (*p, *p)))).collect();
        let mut ids: Vec<u32> = (0..tri.len() as u32).collect();
        let mut nodes = vec![];
        if !ids.is_empty() {
            grow(&boxes, &mut ids, 0, 4, &|ids, first| first << 8 | ids.len() as u32, &mut nodes);
        }
        let four = |v: V3| [v[0], v[1], v[2], 0.0];
        let tris = ids.iter().map(|&i| tri[i as usize]).map(|t| [four(t[0]), four(sub(t[1], t[0])), four(sub(t[2], t[0]))]).collect();
        Self { nodes, tris }
    }
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const PLACE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// The pictures of one view that the light is worked out in.
pub struct Pictures {
    w: u32,
    h: u32,
    /// Where each pixel is in the scene (this frame, the one before), and
    /// which way it faces.
    place: [wgpu::TextureView; 2],
    face: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// This frame's light: straight from the sun and lamps, and bounced.
    /// (Apart: only the second is grainy enough to need much smoothing,
    /// which would wash small shadows out.)
    raw: [wgpu::TextureView; 2],
    /// Light gathered over the last frames.
    kept: [[wgpu::TextureView; 2]; 2],
    soft: [wgpu::TextureView; 3],
    out: wgpu::TextureView,
    frame: u32,
    before: Option<Mat4>,
    mode: Lighting,
}

pub struct Rays {
    layout: wgpu::BindGroupLayout,
    pre: wgpu::RenderPipeline,
    /// Screen space and traced, each made when first asked for (the
    /// second takes seconds to build).
    light: [Option<wgpu::RenderPipeline>; 2],
    lit: wgpu::ShaderModule,
    full: wgpu::PipelineLayout,
    device: wgpu::Device,
    keep: wgpu::RenderPipeline,
    blur: [wgpu::RenderPipeline; 4],
    sum: wgpu::RenderPipeline,
    more: wgpu::Buffer,
    /// The trees of every mesh seen so far, and where each one starts.
    known: Vec<(Arc<Mesh>, u32, u32)>,
    trees: [wgpu::Buffer; 2],
    linear: wgpu::Sampler,
    pub none: wgpu::TextureView,
}

const WGSL: &str = r#"
struct Node { lo: vec3<f32>, skip: u32, hi: vec3<f32>, leaf: u32 };
struct Tri { p: vec4<f32>, a: vec4<f32>, b: vec4<f32> };
struct Inst { inv: mat4x4<f32>, color: vec4<f32>, glow: vec3<f32>, root: u32, tris: u32, p0: u32, p1: u32, p2: u32 };
struct More { before: mat4x4<f32>, cards: array<mat4x4<f32>, 3>, size: vec4<f32>, mode: vec4<f32> };
@group(1) @binding(0) var<uniform> more: More;
@group(1) @binding(1) var place: texture_2d<f32>;
@group(1) @binding(2) var face: texture_2d<f32>;
@group(1) @binding(3) var from_: texture_2d<f32>;
@group(1) @binding(4) var place_old: texture_2d<f32>;
@group(1) @binding(5) var kept: texture_2d<f32>;
@group(1) @binding(6) var lin: sampler;
@group(1) @binding(7) var<storage, read> nodes: array<Node>;
@group(1) @binding(8) var<storage, read> tris: array<Tri>;
@group(1) @binding(9) var<storage, read> insts: array<Inst>;
@group(1) @binding(10) var<storage, read> top: array<Node>;
@group(1) @binding(11) var card0: texture_2d<f32>;
@group(1) @binding(12) var card1: texture_2d<f32>;
@group(1) @binding(13) var card2: texture_2d<f32>;

override TRACED: bool = true;
var<private> seed: u32;
fn rnd() -> f32 {
    seed = seed * 747796405u + 2891336453u;
    let w = ((seed >> ((seed >> 28u) + 4u)) ^ seed) * 277803737u;
    return f32((w >> 22u) ^ w) / 4294967296.0;
}
fn ball() -> vec3<f32> {
    let z = rnd() * 2.0 - 1.0;
    let a = rnd() * 6.2831853;
    let r = sqrt(max(1.0 - z * z, 0.0));
    return vec3<f32>(r * cos(a), r * sin(a), z);
}

struct Hit { t: f32, inst: i32, n: vec3<f32> };
fn enters(lo: vec3<f32>, hi: vec3<f32>, o: vec3<f32>, inv: vec3<f32>, far: f32) -> bool {
    let a = (lo - o) * inv;
    let b = (hi - o) * inv;
    let n = min(a, b);
    let x = max(a, b);
    return max(max(n.x, n.y), max(n.z, 0.0)) <= min(min(x.x, x.y), min(x.z, far));
}
fn over(d: vec3<f32>) -> vec3<f32> {
    let s = select(vec3<f32>(-1.0), vec3<f32>(1.0), d >= vec3<f32>(0.0));
    return s / max(abs(d), vec3<f32>(1e-9));
}
/// The nearest thing a ray meets (`any`: whatever it meets first will do).
fn trace(o: vec3<f32>, d: vec3<f32>, far: f32, any_: bool) -> Hit {
    var h = Hit(far, -1, vec3<f32>(0.0));
    let inv = over(d);
    let count = u32(more.mode.w);
    var i = 0u;
    loop {
        if (i >= count) { break; }
        let n = top[i];
        if (!enters(n.lo, n.hi, o, inv, h.t)) { i = n.skip; continue; }
        i++;
        if (n.leaf == 0u) { continue; }
        let id = n.leaf - 1u;
        let m = insts[id].inv;
        let root = insts[id].root;
        let first = insts[id].tris;
        let lo = (m * vec4<f32>(o, 1.0)).xyz;
        let ld = (m * vec4<f32>(d, 0.0)).xyz;
        let li = over(ld);
        let end = nodes[root].skip;
        var j = 0u;
        loop {
            if (j >= end) { break; }
            let k = nodes[root + j];
            if (!enters(k.lo, k.hi, lo, li, h.t)) { j = k.skip; continue; }
            j++;
            if (k.leaf == 0u) { continue; }
            let start = first + (k.leaf >> 8u);
            for (var q = 0u; q < (k.leaf & 255u); q++) {
                let t = tris[start + q];
                let p = cross(ld, t.b.xyz);
                let det = dot(t.a.xyz, p);
                if (abs(det) < 1e-12) { continue; }
                let s = (lo - t.p.xyz) / det;
                let u = dot(s, p);
                let r = cross(s, t.a.xyz);
                let v = dot(ld, r);
                let at = dot(t.b.xyz, r);
                if (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && at > 0.0 && at < h.t) {
                    h.t = at;
                    h.inst = i32(id);
                    h.n = cross(t.a.xyz, t.b.xyz);
                    if (any_) { return h; }
                }
            }
        }
    }
    if (h.inst >= 0) {
        let m = insts[h.inst].inv;
        h.n = normalize(vec3<f32>(dot(m[0].xyz, h.n), dot(m[1].xyz, h.n), dot(m[2].xyz, h.n)));
        if (dot(h.n, d) > 0.0) { h.n = -h.n; }
    }
    return h;
}
/// How much a character's picture lets through.
fn card(k: i32, o: vec3<f32>, d: vec3<f32>, far: f32) -> f32 {
    let m = more.cards[k];
    let lo = (m * vec4<f32>(o, 1.0)).xyz;
    let ld = (m * vec4<f32>(d, 0.0)).xyz;
    let t = -lo.z / ld.z;
    if (!(t > 0.04 && t < far)) { return 1.0; }
    let uv = lo.xy + ld.xy * t;
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) { return 1.0; }
    var a = 0.0;
    if (k == 0) { a = textureSampleLevel(card0, lin, uv, 0.0).a; }
    else if (k == 1) { a = textureSampleLevel(card1, lin, uv, 0.0).a; }
    else { a = textureSampleLevel(card2, lin, uv, 0.0).a; }
    return 1.0 - a;
}
fn open_ray(o: vec3<f32>, d: vec3<f32>, far: f32) -> f32 {
    var v = 1.0;
    for (var k = 0; k < i32(more.mode.z); k++) { v *= card(k, o, d, far); }
    if (v < 0.01) { return 0.0; }
    if (trace(o, d, far, true).inst >= 0) { return 0.0; }
    return v;
}

fn spot(p: vec3<f32>) -> vec3<f32> {
    let c = env.view * vec4<f32>(p, 1.0);
    if (c.w < 0.05) { return vec3<f32>(-1.0); }
    return vec3<f32>(c.xy / c.w * vec2<f32>(0.5, -0.5) + 0.5, c.w);
}
/// Is something in the picture between here and there? Marches along the
/// ray, looking at what's drawn there.
fn open_screen(o: vec3<f32>, d: vec3<f32>, far: f32) -> f32 {
    let steps = 18;
    let long = min(far, 3.0);
    let j = rnd();
    for (var k = 0; k < steps; k++) {
        let f = (f32(k) + j) / f32(steps);
        let at = spot(o + d * (0.015 + long * f * f));
        if (any(at.xy <= vec2<f32>(0.0)) || any(at.xy >= vec2<f32>(1.0))) { return 1.0; }
        let q = textureLoad(place, vec2<i32>(at.xy * more.size.xy), 0);
        if (q.w == 0.0) { continue; }
        let w = (env.view * vec4<f32>(q.xyz, 1.0)).w;
        let deep = at.z - w;
        if (deep > 0.012 + at.z * 0.002 && deep < 0.12 + long * f * 0.25) { return smoothstep(0.55, 1.0, f); }
    }
    return 1.0;
}
fn open_to(o: vec3<f32>, d: vec3<f32>, far: f32) -> f32 {
    if (TRACED) { return open_ray(o, d, far); }
    return open_screen(o, d, far);
}

fn around(n: vec3<f32>) -> vec3<f32> { return mix(env.amb_down.rgb, env.amb_up.rgb, n.y * 0.5 + 0.5); }

/// One lamp's light at a point, before anything blocks it.
fn lamp(k: i32, w: vec3<f32>, n: vec3<f32>, flat_: bool) -> vec3<f32> {
    let l = env.lights[k];
    let to = l.pos.xyz - w;
    let d = length(to);
    let r = max(1.0 - d / l.pos.w, 0.0);
    let t = to / max(d, 0.001);
    var a = r * r;
    if (l.dir.w > -1.0) { a *= smoothstep(l.dir.w, l.cone.x, dot(-t, l.dir.xyz)); }
    if (!flat_) { a *= band(dot(n, t)); }
    return l.color.rgb * a;
}

/// Does a lamp's light get here? (What's right at the lamp, like its own
/// housing, doesn't count.)
fn reaches(k: i32, o: vec3<f32>) -> f32 {
    if (env.lights[k].cone.y == 0.0) { return 1.0; }
    let to = env.lights[k].pos.xyz + ball() * 0.09 - o;
    let d = length(to);
    return open_to(o, to / max(d, 0.001), max(d - 0.25, 0.0));
}

/// Light that comes off other things: rays that look round from here.
fn bounced(o: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    let d = normalize(n + ball() * 0.999);
    let h = trace(o, d, 60.0, false);
    if (h.inst < 0) { return around(d); }
    let p = o + d * h.t + h.n * 0.01;
    // A little of the light around, for all the bounces after this one.
    var sum = around(h.n) * 0.45;
    let sun = max(dot(h.n, -env.sun_dir.xyz), 0.0);
    if (sun > 0.0 && env.sun.r + env.sun.g + env.sun.b > 0.0) {
        sum += env.sun.rgb * sun * mix(1.0, open_ray(p, -env.sun_dir.xyz, 200.0), step(0.001, env.sun_dir.w));
    }
    // One lamp stands for all, picked by how much it does.
    var total = 0.0;
    var pick = -1;
    var all = vec3<f32>(0.0);
    for (var k = 0; k < i32(env.counts.x); k++) {
        let c = lamp(k, p, h.n, false);
        let w = c.r + c.g + c.b;
        all += c;
        total += w;
        if (w > 0.0 && rnd() * total < w) { pick = k; }
    }
    if (pick >= 0) { sum += all * reaches(pick, p); }
    return insts[h.inst].color.rgb * sum + insts[h.inst].glow;
}

struct Both { @location(0) straight: vec4<f32>, @location(1) bounced: vec4<f32> };
@fragment fn fs_light(i: Sky) -> Both {
    let px = vec2<i32>(i.clip.xy);
    let here = textureLoad(place, px, 0);
    if (here.w == 0.0) { return Both(vec4<f32>(0.0, 0.0, 0.0, 1.0), vec4<f32>(0.0)); }
    let n = textureLoad(face, px, 0).xyz;
    let flat_ = here.w > 1.5;
    seed = u32(px.x) * 1973u + u32(px.y) * 9277u + u32(more.size.z) * 26699u + 1u;
    seed = seed ^ (seed >> 15u);
    _ = rnd();
    let away = distance(env.eye.xyz, here.xyz);
    let o = here.xyz + n * (0.006 + away * 0.0012);
    let rays = i32(more.mode.y);
    var sum = vec3<f32>(0.0);
    var off = vec3<f32>(0.0);
    var sun = 0.0;
    for (var s = 0; s < rays; s++) {
        // The sun, about as wide as a hazy one.
        if (env.sun_dir.w > 0.0 && (flat_ || dot(n, env.sun_dir.xyz) < 0.0)) {
            sun += open_to(o, normalize(-env.sun_dir.xyz + ball() * 0.012), 200.0);
        } else {
            sun += 1.0;
        }
        if (TRACED) {
            // Two lamps stand for all of them, picked by how much each does.
            var all = 0.0;
            var pick = vec2<i32>(-1);
            var one = array<vec3<f32>, 2>(vec3<f32>(0.0), vec3<f32>(0.0));
            for (var k = 0; k < i32(env.counts.x); k++) {
                let c = lamp(k, here.xyz, n, flat_);
                if (env.lights[k].cone.y == 0.0) { sum += c; continue; }
                let w = c.r + c.g + c.b;
                if (w < 0.002) { continue; }
                all += w;
                if (rnd() * all < w) { pick.x = k; one[0] = c / w; }
                if (rnd() * all < w) { pick.y = k; one[1] = c / w; }
            }
            if (pick.x >= 0) { sum += one[0] * all * 0.5 * reaches(pick.x, o); }
            if (pick.y >= 0) { sum += one[1] * all * 0.5 * reaches(pick.y, o); }
        } else {
            for (var k = 0; k < i32(env.counts.x); k++) {
                let c = lamp(k, here.xyz, n, flat_);
                if (c.r + c.g + c.b < 0.002) { continue; }
                sum += c * reaches(k, o);
            }
        }
        if (TRACED) {
            var way = n;
            if (flat_) { way = normalize(n + vec3<f32>(0.0, 0.6, 0.0)); }
            off += bounced(o, way);
        } else {
            // Corners and gaps: how much of what's close by is in the way.
            var hid = 0.0;
            for (var k = 0; k < 6; k++) {
                let r = 0.05 + 0.65 * rnd();
                let q = o + normalize(n + ball() * 0.95) * r;
                let at = spot(q);
                if (any(at.xy <= vec2<f32>(0.0)) || any(at.xy >= vec2<f32>(1.0))) { continue; }
                let g = textureLoad(place, vec2<i32>(at.xy * more.size.xy), 0);
                if (g.w != 1.0) { continue; }
                let v = g.xyz - o;
                hid += step((env.view * vec4<f32>(g.xyz, 1.0)).w + 0.02, at.z) * smoothstep(0.0, 0.25, dot(normalize(v), n)) * smoothstep(1.3, 0.4, length(v));
            }
            var open = 1.0 - hid / 6.0 * 0.9;
            var amb = around(n);
            if (flat_) { open = 1.0; amb = around(vec3<f32>(0.0, 0.5, 0.0)); }
            sum += amb * open;
        }
    }
    return Both(vec4<f32>(sum, sun) / f32(rays), vec4<f32>(off / f32(rays), 0.0));
}
/// The two together again.
@fragment fn fs_sum(i: Sky) -> @location(0) vec4<f32> {
    let px = vec2<i32>(i.clip.xy);
    return textureLoad(from_, px, 0) + textureLoad(kept, px, 0);
}

/// Add this frame's light to what the last frames gathered.
@fragment fn fs_keep(i: Sky) -> @location(0) vec4<f32> {
    let px = vec2<i32>(i.clip.xy);
    let new_ = textureLoad(from_, px, 0);
    let here = textureLoad(place, px, 0);
    if (here.w == 0.0 || more.size.w == 0.0) { return new_; }
    let c = more.before * vec4<f32>(here.xyz, 1.0);
    let uv = c.xy / c.w * vec2<f32>(0.5, -0.5) + 0.5;
    if (c.w < 0.05 || any(uv <= vec2<f32>(0.0)) || any(uv >= vec2<f32>(1.0))) { return new_; }
    let was = textureLoad(place_old, vec2<i32>(uv * more.size.xy), 0);
    if (was.w != here.w || distance(was.xyz, here.xyz) > 0.02 + c.w * 0.006) { return new_; }
    return mix(textureSampleLevel(kept, lin, uv, 0.0), new_, 0.14);
}

override STEP: i32 = 1;
/// Smooth over neighbours that are on the same surface.
@fragment fn fs_blur(i: Sky) -> @location(0) vec4<f32> {
    let px = vec2<i32>(i.clip.xy);
    let here = textureLoad(place, px, 0);
    let c = textureLoad(from_, px, 0);
    if (here.w == 0.0) { return c; }
    let n = textureLoad(face, px, 0).xyz;
    let away = distance(env.eye.xyz, here.xyz);
    var sum = c * 0.25;
    var all = 0.25;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if (x == 0 && y == 0) { continue; }
            let q = px + vec2<i32>(x, y) * STEP;
            if (any(q < vec2<i32>(0)) || q.x >= i32(more.size.x) || q.y >= i32(more.size.y)) { continue; }
            let there = textureLoad(place, q, 0);
            if (there.w != here.w) { continue; }
            let m = textureLoad(face, q, 0).xyz;
            let off = abs(dot(there.xyz - here.xyz, n)) / (0.004 * away + 0.004);
            let k = f32(2 - abs(x)) * f32(2 - abs(y)) / 16.0 * pow(max(dot(n, m), 0.0), 24.0) * exp(-off);
            sum += textureLoad(from_, q, 0) * k;
            all += k;
        }
    }
    return sum / all;
}
"#;

/// Where each pixel is and faces, drawn like the scene itself.
pub const PRE: &str = r#"
struct Pre { @location(0) place: vec4<f32>, @location(1) face: vec4<f32> };
@fragment fn fs_pre(i: Out, @builtin(front_facing) front: bool) -> Pre {
    let a = textureSample(tex, smp, i.uv).a * obj.color.a * i.color.a;
    let kind = i32(obj.glow.w);
    if (a < max(obj.params.y, select(0.0, 0.1, kind == 2))) { discard; }
    var n = normalize(i.nrm);
    if (!front) { n = -n; }
    var o: Pre;
    o.place = vec4<f32>(i.world, select(1.0, 2.0, kind == 2));
    o.face = vec4<f32>(n, 0.0);
    return o;
}
"#;

fn storage(gfx: &Gfx, bytes: &[u8]) -> wgpu::Buffer {
    use wgpu::util::DeviceExt;
    // (Never empty: a shader must have something to look at.)
    let none = [0u8; 256];
    gfx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("rays"), contents: if bytes.is_empty() { &none } else { bytes }, usage: wgpu::BufferUsages::STORAGE })
}

impl Rays {
    /// `common`: the 3D shader (its scene numbers and shading); `env`, `obj`:
    /// its first and last groups.
    pub fn new(gfx: &Gfx, common: &str, env: &wgpu::BindGroupLayout, obj: &wgpu::BindGroupLayout, attrs: wgpu::VertexBufferLayout<'static>) -> Self {
        use wgpu::{BindingType as T, TextureSampleType as S};
        let d = &gfx.device;
        let frag = wgpu::ShaderStages::FRAGMENT;
        let tex = |s| T::Texture { sample_type: s, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let raw = S::Float { filterable: false };
        let fine = S::Float { filterable: true };
        let list = T::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None };
        let kinds = [
            T::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            tex(raw), tex(raw), tex(raw), tex(raw), tex(fine),
            T::Sampler(wgpu::SamplerBindingType::Filtering),
            list, list, list, list,
            tex(fine), tex(fine), tex(fine),
        ];
        let entries: Vec<_> = kinds.iter().enumerate().map(|(i, ty)| wgpu::BindGroupLayoutEntry { binding: i as u32, visibility: frag, ty: *ty, count: None }).collect();
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &entries });
        let shader = |s: String| d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("3D light"), source: wgpu::ShaderSource::Wgsl(s.into()) });
        let (lit, pre) = (shader(format!("{}{WGSL}", scene_part(common))), shader(format!("{common}{PRE}")));
        let full = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(env), Some(&layout)], immediate_size: 0 });
        let things = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(env), Some(&gfx.layout), Some(obj)], immediate_size: 0 });
        let to = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let make = |fs: &str, consts: &[(&str, f64)]| step(d, &lit, &full, fs, consts);
        let pre = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("3D places"),
            layout: Some(&things),
            vertex: wgpu::VertexState { module: &pre, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[Some(attrs)] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState { format: super::three::DEPTH, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::LessEqual), stencil: Default::default(), bias: Default::default() }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &pre, entry_point: Some("fs_pre"), compilation_options: Default::default(), targets: &[to(PLACE), to(FORMAT)] }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            light: [None, None],
            keep: make("fs_keep", &[]),
            blur: [1.0, 2.0, 4.0, 8.0].map(|s| make("fs_blur", &[("STEP", s)])),
            sum: make("fs_sum", &[]),
            pre,
            layout,
            device: d.clone(),
            more: d.create_buffer(&wgpu::BufferDescriptor { label: None, size: std::mem::size_of::<More>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
            known: vec![],
            trees: [storage(gfx, &[]), storage(gfx, &[])],
            linear: d.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            none: blank(gfx, 1, 1, FORMAT),
            lit,
            full,
        }
    }

    /// Is this still made for the graphics card in use?
    pub fn fits(&self, gfx: &Gfx) -> bool {
        self.device == gfx.device
    }

    /// Is this one looked for by rays? The rest (seen through, cut out by
    /// their pictures, bent by bones) still go in the sun's shadow map.
    pub fn traced(it: &Item) -> bool {
        matches!(it.kind, Kind::Lit | Kind::Unlit) && it.shadow && !it.blend && it.cutoff <= 0.0 && it.mesh.solid.is_some()
    }

    /// Put the trees of meshes not seen before in the graphics card's memory.
    fn learn(&mut self, gfx: &Gfx, items: &[Item]) {
        let mut new = false;
        for it in items.iter().filter(|i| Self::traced(i)) {
            if !self.known.iter().any(|k| Arc::ptr_eq(&k.0, &it.mesh)) {
                self.known.push((it.mesh.clone(), 0, 0));
                new = true;
            }
        }
        if !new {
            return;
        }
        // Ones nothing shows any more go.
        self.known.retain(|k| Arc::strong_count(&k.0) > 1);
        let (mut nodes, mut tris): (Vec<Node>, Vec<[[f32; 4]; 3]>) = (vec![], vec![]);
        for (m, n, t) in &mut self.known {
            let Some(s) = &m.solid else { continue };
            let tree = s.tree.get_or_init(|| Tree::new(&s.pos, &s.idx));
            (*n, *t) = (nodes.len() as u32, tris.len() as u32);
            nodes.extend_from_slice(&tree.nodes);
            tris.extend_from_slice(&tree.tris);
        }
        self.trees = [storage(gfx, bytemuck::cast_slice(&nodes)), storage(gfx, bytemuck::cast_slice(&tris))];
    }

    /// The things rays can meet, and a tree over them.
    fn place(&self, items: &[Item]) -> (Vec<Inst>, Vec<Node>) {
        let (mut insts, mut boxes) = (vec![], vec![]);
        for it in items.iter().filter(|i| Self::traced(i)) {
            let Some((_, root, tris)) = self.known.iter().find(|k| Arc::ptr_eq(&k.0, &it.mesh)) else { continue };
            let Some(first) = it.mesh.solid.as_ref().and_then(|s| s.tree.get()?.nodes.first()) else { continue };
            let m = &it.model;
            let at = (0..8).map(|k| m.point(std::array::from_fn(|a| if k >> a & 1 == 1 { first.hi[a] } else { first.lo[a] }))).fold(NONE, |b, p| join(b, (p, p)));
            boxes.push((at.0.map(|v| v - 1e-4), at.1.map(|v| v + 1e-4)));
            let tint = it.tex.as_ref().map_or([1.0; 3], |t| t.mean);
            let own = it.mesh.mean;
            let c: V3 = std::array::from_fn(|k| it.color[k] * tint[k] * own[k]);
            insts.push(Inst { inv: m.inverse().0, color: [c[0], c[1], c[2], 1.0], glow: it.glow, root: *root, tris: *tris, pad: [0; 3] });
        }
        let mut nodes = vec![];
        let mut ids: Vec<u32> = (0..insts.len() as u32).collect();
        if !ids.is_empty() {
            grow(&boxes, &mut ids, 0, 1, &|ids, _| ids[0] + 1, &mut nodes);
        }
        (insts, nodes)
    }

    /// Work out the light of a view: `put` draws thing number i. Returns the
    /// picture of it.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        gfx: &Gfx,
        enc: &mut wgpu::CommandEncoder,
        slot: &mut Option<Pictures>,
        size: [u32; 2],
        opts: &Opts,
        env: &Env,
        env_group: &wgpu::BindGroup,
        items: &[Item],
        white: &Tex,
        put: &dyn Fn(&mut wgpu::RenderPass, usize),
    ) -> [wgpu::TextureView; 3] {
        let [w, h] = size;
        let traced = opts.lighting == Lighting::Rays;
        if !slot.as_ref().is_some_and(|p| p.w == w && p.h == h && p.mode == opts.lighting) {
            let pic = |f| blank(gfx, w, h, f);
            *slot = Some(Pictures {
                w,
                h,
                place: [pic(PLACE), pic(PLACE)],
                face: pic(FORMAT),
                depth: blank(gfx, w, h, super::three::DEPTH),
                raw: [pic(FORMAT), pic(FORMAT)],
                kept: [[pic(FORMAT), pic(FORMAT)], [pic(FORMAT), pic(FORMAT)]],
                soft: [pic(FORMAT), pic(FORMAT), pic(FORMAT)],
                out: pic(FORMAT),
                frame: 0,
                before: None,
                mode: opts.lighting,
            });
        }
        let light = self.light[traced as usize]
            .get_or_insert_with(|| {
                let began = std::time::Instant::now();
                let p = step(&gfx.device, &self.lit, &self.full, "fs_light", &[("TRACED", traced as u32 as f64)]);
                log::info!("3D light shader made in {:?}", began.elapsed());
                p
            })
            .clone();
        let Some(p) = slot else { return [self.none.clone(), self.none.clone(), self.none.clone()] };
        let (mut insts, mut top) = (vec![], vec![]);
        if traced {
            self.learn(gfx, items);
            (insts, top) = self.place(items);
        }
        // The characters' cards: x and y run over their pictures.
        let flat: Vec<&Item> = items.iter().filter(|i| i.kind == Kind::Cutout && i.shadow).take(3).collect();
        let mut cards = [Mat4::IDENTITY.0; 3];
        for (c, it) in cards.iter_mut().zip(&flat) {
            let q = it.mesh.quad;
            let fit = Mat4([[q[0], 0.0, 0.0, 0.0], [0.0, -q[1], 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [-q[0] / 2.0, q[1], 0.0, 1.0]]);
            *c = it.model.mul(&fit).inverse().0;
        }
        p.frame = p.frame.wrapping_add(1);
        let (now, old) = ((p.frame & 1) as usize, (p.frame & 1 ^ 1) as usize);
        let more = More {
            before: p.before.unwrap_or(Mat4::IDENTITY).0,
            cards,
            size: [w as f32, h as f32, (p.frame % 4096) as f32, p.before.is_some() as u32 as f32],
            mode: [if traced { 2.0 } else { 1.0 }, if traced { opts.rays.clamp(1, 16) as f32 } else { 1.0 }, flat.len() as f32, top.len() as f32],
        };
        p.before = Some(Mat4(env.view));
        gfx.queue.write_buffer(&self.more, 0, bytemuck::bytes_of(&more));
        let lists = [storage(gfx, bytemuck::cast_slice(&insts)), storage(gfx, bytemuck::cast_slice(&top))];

        // Where everything is.
        {
            let clear = |view| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } });
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D places"),
                color_attachments: &[clear(&p.place[now]), clear(&p.face)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &p.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pre);
            pass.set_bind_group(0, env_group, &[]);
            for i in (0..items.len()).filter(|&i| in_places(&items[i])) {
                put(&mut pass, i);
            }
        }
        let group = |from: &wgpu::TextureView, past: &wgpu::TextureView| {
            use wgpu::BindingResource::{Sampler, TextureView as V};
            let pic = |i: usize| flat.get(i).and_then(|c| c.tex.as_ref()).map_or(&white.view, |t| &t.view);
            let list = [
                self.more.as_entire_binding(),
                V(&p.place[now]),
                V(&p.face),
                V(from),
                V(&p.place[old]),
                V(past),
                Sampler(&self.linear),
                self.trees[0].as_entire_binding(),
                self.trees[1].as_entire_binding(),
                lists[0].as_entire_binding(),
                lists[1].as_entire_binding(),
                V(pic(0)),
                V(pic(1)),
                V(pic(2)),
            ];
            let entries: Vec<_> = list.into_iter().enumerate().map(|(i, resource)| wgpu::BindGroupEntry { binding: i as u32, resource }).collect();
            gfx.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &self.layout, entries: &entries })
        };
        let mut full = |pipe: &wgpu::RenderPipeline, from: &wgpu::TextureView, past: &wgpu::TextureView, to: &[&wgpu::TextureView]| {
            let g = group(from, past);
            let ops = wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store };
            let to: Vec<_> = to.iter().map(|view| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops })).collect();
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D light"),
                color_attachments: &to,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, env_group, &[]);
            pass.set_bind_group(1, &g, &[]);
            pass.draw(0..3, 0..1);
        };
        let [straight, bounced] = &p.kept;
        full(&light, &self.none, &self.none, &[&p.raw[0], &p.raw[1]]);
        full(&self.keep, &p.raw[0], &straight[old], &[&straight[now]]);
        full(&self.blur[0], &straight[now], &self.none, &[&p.soft[0]]);
        if traced {
            full(&self.keep, &p.raw[1], &bounced[old], &[&bounced[now]]);
            let mut from = &bounced[now];
            for (i, b) in self.blur.iter().enumerate() {
                full(b, from, &self.none, &[&p.soft[1 + (i & 1)]]);
                from = &p.soft[1 + (i & 1)];
            }
            full(&self.sum, &p.soft[0], from, &[&p.out]);
        } else {
            full(&self.blur[1], &p.soft[0], &self.none, &[&p.out]);
        }
        let from = &p.out;
        [from.clone(), p.place[now].clone(), p.face.clone()]
    }
}

/// One full-picture step of working the light out.
fn step(d: &wgpu::Device, module: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, fs: &str, constants: &[(&str, f64)]) -> wgpu::RenderPipeline {
    let both = [Some(FORMAT.into()), Some(FORMAT.into())];
    d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs),
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: Some("vs_sky"), compilation_options: Default::default(), buffers: &[] },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState { module, entry_point: Some(fs), compilation_options: wgpu::PipelineCompilationOptions { constants, ..Default::default() }, targets: if fs == "fs_light" { &both } else { &both[..1] } }),
        multiview_mask: None,
        cache: None,
    })
}

/// Is it one of the things light is worked out for ahead?
pub fn in_places(it: &Item) -> bool {
    it.mesh.count() > 0 && (it.kind == Kind::Cutout || (matches!(it.kind, Kind::Lit | Kind::Unlit) && !it.blend))
}

/// The 3D shader without what only things being drawn use.
fn scene_part(common: &str) -> String {
    let (a, b) = (common.find("//<things>").unwrap_or(0), common.find("//</things>").unwrap_or(0));
    let end = common.find("//<paint>").unwrap_or(common.len());
    format!("{}{}", &common[..a], &common[b..end])
}

fn blank(gfx: &Gfx, w: u32, h: u32, format: wgpu::TextureFormat) -> wgpu::TextureView {
    gfx.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("3D light"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// What rays need of a mesh.
pub struct Solid {
    pos: Vec<V3>,
    idx: Vec<u32>,
    tree: OnceLock<Tree>,
}

impl Solid {
    pub fn new(verts: &[Vert], idx: &[u32]) -> Self {
        Self { pos: verts.iter().map(|v| v.pos).collect(), idx: idx.to_vec(), tree: OnceLock::new() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage3d::math::{add, ray_triangle};

    fn walk(t: &Tree, o: V3, d: V3) -> Option<f32> {
        let (mut i, mut best) = (0, None::<f32>);
        while i < t.nodes.len() {
            let n = &t.nodes[i];
            let (mut a, mut b) = (0.0f32, f32::MAX);
            for k in 0..3 {
                let (p, q) = ((n.lo[k] - o[k]) / d[k], (n.hi[k] - o[k]) / d[k]);
                a = a.max(p.min(q));
                b = b.min(p.max(q));
            }
            if a > b {
                i = n.skip as usize;
                continue;
            }
            i += 1;
            for k in 0..(n.leaf & 255) {
                let t = &t.tris[((n.leaf >> 8) + k) as usize];
                let c = |i: usize| [t[i][0], t[i][1], t[i][2]];
                if let Some(h) = ray_triangle(o, d, [c(0), add(c(0), c(1)), add(c(0), c(2))]) {
                    best = Some(best.map_or(h, |b| b.min(h)));
                }
            }
        }
        best
    }

    #[test]
    fn the_tree_finds_what_a_full_search_does() {
        let (v, i) = crate::stage3d::shapes::build("ground");
        let pos: Vec<V3> = v.iter().map(|v| v.pos).collect();
        let tree = Tree::new(&pos, &i);
        assert_eq!(tree.nodes[0].skip as usize, tree.nodes.len());
        let mut hits = 0;
        for k in 0..200 {
            let a = k as f32 * 0.7;
            let (o, d) = ([a.sin() * 0.6, 1.5, a.cos() * 0.6], [(a * 1.3).sin() * 0.3 + 1e-4, -1.0, (a * 2.1).cos() * 0.3 + 1e-4]);
            let full = i.chunks(3).filter_map(|t| ray_triangle(o, d, [0, 1, 2].map(|k| pos[t[k] as usize]))).min_by(f32::total_cmp);
            let got = walk(&tree, o, d);
            hits += got.is_some() as u32;
            assert!((full.unwrap_or(-1.0) - got.unwrap_or(-1.0)).abs() < 1e-3, "{k}: {full:?} {got:?}");
        }
        assert!(hits > 40, "only {hits} rays hit");
    }

    #[test]
    fn the_light_shaders_are_valid() {
        for s in [format!("{}{WGSL}", scene_part(super::super::three::WGSL)), format!("{}{PRE}", super::super::three::WGSL)] {
            let m = wgpu::naga::front::wgsl::parse_str(&s).unwrap_or_else(|e| panic!("{}", e.emit_to_string(&s)));
            wgpu::naga::valid::Validator::new(Default::default(), wgpu::naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("{e:?}"));
        }
    }
}
