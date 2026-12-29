//! 3D drawing for the 3D stages: a lit scene drawn into a picture of its own,
//! which the 2D side then draws like any other. Nothing here runs unless a 3D
//! stage is open.

use std::sync::Arc;

use wgpu::util::DeviceExt;

use super::rays::{in_places, Lighting, Opts, Pictures, Rays, Solid};
use super::{push_uniforms, GpuTexture, Gfx, StencilMode, TexId, STENCIL};
use crate::stage3d::math::{Mat4, V3};

pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SHADOW: u32 = 2048;
pub const MAX_LIGHTS: usize = 16;
/// Room for one object's numbers (what every graphics card can step by).
const STEP: u64 = 256;

#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vert {
    pub pos: V3,
    pub nrm: V3,
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Light {
    /// Where, and how far it reaches.
    pub pos: [f32; 4],
    pub color: [f32; 4],
    /// Which way, and the cosine of its cone's edge (-1: every way).
    pub dir: [f32; 4],
    /// The cosine where the cone starts to fade, and whether things block it.
    pub cone: [f32; 4],
}

/// The scene's surroundings and camera. Colours are linear.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Env {
    pub view: [[f32; 4]; 4],
    pub sun_view: [[f32; 4]; 4],
    pub eye: [f32; 4],
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub ahead: [f32; 4],
    pub sky_top: [f32; 4],
    pub sky_mid: [f32; 4],
    pub sky_low: [f32; 4],
    /// Light from above and from below.
    pub amb_up: [f32; 4],
    pub amb_down: [f32; 4],
    /// Colour, and how thick at most.
    pub fog: [f32; 4],
    /// Fog start, fog end, cel shading, brightness.
    pub look: [f32; 4],
    /// The way sunlight travels, and how dark its shadows are.
    pub sun_dir: [f32; 4],
    pub sun: [f32; 4],
    pub counts: [f32; 4],
    pub lights: [Light; MAX_LIGHTS],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Lit = 0,
    Unlit = 1,
    /// A 2D character standing in the scene.
    Cutout = 2,
    /// The editor's floor grid.
    Grid = 3,
    Smoke = 4,
    /// The soft shadow under a character.
    Blob = 5,
    /// The line around a 3D character: the inside of a slightly bigger one.
    Outline = 6,
}

pub struct Mesh {
    v: wgpu::Buffer,
    i: wgpu::Buffer,
    n: u32,
    /// For rays; none for ones made anew each frame.
    pub solid: Option<Solid>,
    /// Its own colours, on average.
    pub mean: V3,
    /// How wide and high, for a character's card.
    pub quad: [f32; 2],
}

impl Mesh {
    pub fn count(&self) -> u32 {
        self.n
    }
}

#[derive(Clone)]
pub struct Tex {
    group: wgpu::BindGroup,
    pub view: wgpu::TextureView,
    /// Its colour on average, linear.
    pub mean: V3,
}

#[derive(Clone)]
pub struct Item {
    pub mesh: Arc<Mesh>,
    pub model: Mat4,
    pub tex: Option<Tex>,
    /// Linear.
    pub color: [f32; 4],
    pub glow: V3,
    pub kind: Kind,
    /// How much the lights change it.
    pub lit: f32,
    pub cutoff: f32,
    /// Seen through (drawn after everything solid, far to near).
    pub blend: bool,
    pub shadow: bool,
    /// Drawn as if this much nearer, so its feet don't sink in the floor.
    pub near: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Obj {
    model: [[f32; 4]; 4],
    color: [f32; 4],
    glow: [f32; 4],
    params: [f32; 4],
}

/// A picture 3D scenes (or a 2D character) are drawn into.
pub struct Target {
    pub w: u32,
    pub h: u32,
    pub tex: TexId,
    view: wgpu::TextureView,
    /// Drawn here first when it's then smoothed or shrunk.
    first: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    ms: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    light: Option<Pictures>,
    /// How many times bigger it's drawn first.
    big: u32,
    opts: Opts,
}

pub struct Cut {
    view: wgpu::TextureView,
    stencil: wgpu::TextureView,
    pub tex: Tex,
}

/// What draws the scene with one number of samples.
struct Pipes {
    samples: u32,
    sky: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    clear: wgpu::RenderPipeline,
    cut: wgpu::RenderPipeline,
}

pub struct Three {
    module: wgpu::ShaderModule,
    main: wgpu::PipelineLayout,
    pipes: Pipes,
    rays: Option<Rays>,
    env_layout: wgpu::BindGroupLayout,
    only_layout: wgpu::BindGroupLayout,
    compare: wgpu::Sampler,
    /// The last step: shrinking a bigger picture, and FXAA.
    post: [wgpu::RenderPipeline; 2],
    blank: wgpu::TextureView,
    shade: wgpu::RenderPipeline,
    env: wgpu::Buffer,
    /// The same without the shadow picture, for drawing it.
    env_only: wgpu::BindGroup,
    shadow: wgpu::TextureView,
    obj_layout: wgpu::BindGroupLayout,
    objs: Option<(u64, wgpu::Buffer, wgpu::BindGroup)>,
    smooth: wgpu::Sampler,
    pixel: wgpu::Sampler,
    white: Tex,
}

pub const WGSL: &str = r#"
struct Light { pos: vec4<f32>, color: vec4<f32>, dir: vec4<f32>, cone: vec4<f32> };
struct Env {
    view: mat4x4<f32>, sun_view: mat4x4<f32>,
    eye: vec4<f32>, right: vec4<f32>, up: vec4<f32>, ahead: vec4<f32>,
    sky_top: vec4<f32>, sky_mid: vec4<f32>, sky_low: vec4<f32>,
    amb_up: vec4<f32>, amb_down: vec4<f32>, fog: vec4<f32>, look: vec4<f32>,
    sun_dir: vec4<f32>, sun: vec4<f32>, counts: vec4<f32>,
    lights: array<Light, 16>,
};
struct Obj { model: mat4x4<f32>, color: vec4<f32>, glow: vec4<f32>, params: vec4<f32> };
@group(0) @binding(0) var<uniform> env: Env;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_smp: sampler_comparison;
@group(0) @binding(3) var light_pic: texture_2d<f32>;
@group(0) @binding(4) var place_pic: texture_2d<f32>;
@group(0) @binding(5) var face_pic: texture_2d<f32>;
//<things>
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
@group(2) @binding(0) var<uniform> obj: Obj;

struct In { @location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) color: vec4<f32> };
struct Out { @builtin(position) clip: vec4<f32>, @location(0) world: vec3<f32>, @location(1) nrm: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) color: vec4<f32> };

@vertex fn vs(i: In) -> Out {
    var o: Out;
    let w = obj.model * vec4<f32>(i.pos, 1.0);
    o.world = w.xyz;
    let m = mat3x3<f32>(obj.model[0].xyz, obj.model[1].xyz, obj.model[2].xyz);
    o.nrm = mat3x3<f32>(cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])) * i.nrm * sign(determinant(m));
    o.uv = i.uv;
    o.color = i.color;
    o.clip = env.view * w;
    if (obj.params.w > 0.0) {
        let c = env.view * vec4<f32>(w.xyz + normalize(env.eye.xyz - w.xyz) * obj.params.w, 1.0);
        o.clip.z = max(c.z / c.w, 0.0) * o.clip.w;
    }
    return o;
}

@vertex fn vs_shadow(i: In) -> Out {
    var o: Out;
    let w = obj.model * vec4<f32>(i.pos, 1.0);
    o.world = w.xyz;
    o.nrm = i.nrm;
    o.uv = i.uv;
    o.color = i.color;
    o.clip = env.sun_view * w;
    return o;
}
@fragment fn fs_shadow(i: Out) {
    let a = textureSample(tex, smp, i.uv).a * obj.color.a * i.color.a;
    if (a < max(obj.params.y, 0.35)) { discard; }
}

//</things>
struct Sky { @builtin(position) clip: vec4<f32>, @location(0) at: vec2<f32> };
@vertex fn vs_sky(@builtin(vertex_index) n: u32) -> Sky {
    var o: Sky;
    let p = vec2<f32>(f32((n << 1u) & 2u), f32(n & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(p, 1.0, 1.0);
    o.at = p;
    return o;
}
fn screen(c: vec3<f32>) -> vec3<f32> {
    return pow(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
}
fn sky_colour(d: vec3<f32>) -> vec3<f32> {
    if (d.y < 0.0) { return mix(env.sky_mid.rgb, env.sky_low.rgb, clamp(-d.y * 6.0, 0.0, 1.0)); }
    let c = mix(env.sky_mid.rgb, env.sky_top.rgb, pow(clamp(d.y * 1.35, 0.0, 1.0), 0.65));
    let s = max(dot(d, -env.sun_dir.xyz), 0.0);
    return c + env.sun.rgb * (pow(s, 24.0) * 0.10 + pow(s, 900.0) * 1.5);
}
@fragment fn fs_sky(i: Sky) -> @location(0) vec4<f32> {
    let d = normalize(env.ahead.xyz + env.right.xyz * i.at.x + env.up.xyz * i.at.y);
    return vec4<f32>(screen(sky_colour(d)), 1.0);
}

fn band(x: f32) -> f32 {
    let toon = smoothstep(0.02, 0.09, x) * 0.62 + smoothstep(0.42, 0.50, x) * 0.38;
    return mix(max(x, 0.0), toon, env.look.z);
}
fn shadowed(w: vec3<f32>, n: vec3<f32>) -> f32 {
    if (env.sun_dir.w <= 0.0) { return 1.0; }
    let c = env.sun_view * vec4<f32>(w + n * 0.04, 1.0);
    let uv = c.xy * vec2<f32>(0.5, -0.5) + 0.5;
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || c.z > 1.0) { return 1.0; }
    var s = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            s += textureSampleCompareLevel(shadow_map, shadow_smp, uv + vec2<f32>(f32(x), f32(y)) / 2048.0, c.z);
        }
    }
    return mix(1.0, s / 9.0, env.sun_dir.w);
}
/// Light from the lamps. `flat`: a cutout, lit the same whichever way it faces.
fn lamps(w: vec3<f32>, n: vec3<f32>, flat_: bool) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < i32(env.counts.x); k++) {
        let l = env.lights[k];
        let to = l.pos.xyz - w;
        let d = length(to);
        let r = max(1.0 - d / l.pos.w, 0.0);
        let t = to / max(d, 0.001);
        var a = r * r;
        if (l.dir.w > -1.0) { a *= smoothstep(l.dir.w, l.cone.x, dot(-t, l.dir.xyz)); }
        if (!flat_) { a *= band(dot(n, t)); }
        sum += l.color.rgb * a;
    }
    return sum;
}
fn fogged(c: vec3<f32>, w: vec3<f32>) -> vec3<f32> {
    let d = distance(env.eye.xyz, w);
    let f = clamp((d - env.look.x) / max(env.look.y - env.look.x, 0.01), 0.0, 1.0) * env.fog.a;
    return mix(c, env.fog.rgb, f);
}

//<paint>
/// The light worked out ahead, from the nearest places on the same surface.
fn ahead_of(clip: vec2<f32>, w: vec3<f32>, n: vec3<f32>, what: f32) -> vec4<f32> {
    let p = clip / max(env.counts.z, 1.0) - 0.5;
    let b = floor(p + 0.5);
    let most = vec2<i32>(textureDimensions(light_pic)) - 1;
    let near = 0.004 + distance(env.eye.xyz, w) * 0.004;
    var sum = vec4<f32>(0.0);
    var all = 0.0;
    for (var k = 0; k < 9; k++) {
        let o = vec2<f32>(f32(k % 3 - 1), f32(k / 3 - 1));
        let q = clamp(vec2<i32>(b + o), vec2<i32>(0), most);
        let at = textureLoad(place_pic, q, 0);
        let t = max(1.0 - abs(b + o - p), vec2<f32>(0.0));
        var g = (t.x * t.y + 0.002) * select(0.0001, 1.0, at.w == what);
        if (what < 1.5) { g *= exp(-abs(dot(at.xyz - w, n)) / near) * pow(max(dot(textureLoad(face_pic, q, 0).xyz, n), 0.0), 8.0) + 0.0001; }
        sum += textureLoad(light_pic, q, 0) * g;
        all += g;
    }
    return sum / all;
}
@fragment fn fs(i: Out, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let t = textureSample(tex, smp, i.uv);
    let wide = fwidth(i.world.xz);
    let kind = i32(obj.glow.w);
    // Light worked out ahead (screen space or ray traced).
    let ahead = env.counts.y > 0.0 && obj.params.z > 0.0;
    if (kind == 2) {
        // The character's own picture (its colour is already times its alpha).
        let a = t.a * obj.color.a;
        if (a < 0.01) { discard; }
        let n = normalize(i.nrm);
        var light = env.sun.rgb * 0.6 * shadowed(i.world, vec3<f32>(0.0));
        if (ahead) { let got = ahead_of(i.clip.xy, i.world, n, 2.0); light = light * mix(1.0, got.a, env.sun_dir.w) + got.rgb; }
        else { light += mix(env.amb_down.rgb, env.amb_up.rgb, 0.75) + lamps(i.world, n, true); }
        let k = mix(vec3<f32>(1.0), pow(clamp(light * env.look.w, vec3<f32>(0.0), vec3<f32>(2.2)), vec3<f32>(1.0 / 2.2)), obj.params.x);
        let c = pow(clamp(t.rgb / max(t.a, 0.001) * k * screen(obj.color.rgb), vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(2.2));
        return vec4<f32>(screen(fogged(c, i.world)) * a, a);
    }
    if (kind == 3) {
        let g1 = abs(fract(i.world.xz - 0.5) - 0.5) / wide;
        let g5 = abs(fract(i.world.xz / 5.0 - 0.5) - 0.5) / (wide / 5.0);
        let thin = (1.0 - min(min(g1.x, g1.y), 1.0)) * 0.16 * clamp(1.0 - max(wide.x, wide.y) * 3.0, 0.0, 1.0);
        let bold = (1.0 - min(min(g5.x, g5.y), 1.0)) * 0.36;
        let a = max(thin, bold) * clamp(1.0 - distance(env.eye.xz, i.world.xz) / 70.0, 0.0, 1.0);
        return vec4<f32>(vec3<f32>(a), a);
    }
    if (kind == 4 || kind == 5) {
        let q = i.uv * 2.0 - 1.0;
        var a = clamp(1.0 - dot(q, q), 0.0, 1.0);
        a = a * a * obj.color.a;
        var c = vec3<f32>(0.0);
        if (kind == 4) {
            let light = mix(env.amb_down.rgb, env.amb_up.rgb, 0.8) + env.sun.rgb * (0.45 - q.y * 0.25);
            c = screen(fogged(obj.color.rgb * mix(vec3<f32>(1.0), light, obj.params.x) * env.look.w, i.world));
        }
        return vec4<f32>(c * a, a);
    }
    if (kind == 6) {
        if (front) { discard; }
        return vec4<f32>(screen(fogged(obj.color.rgb, i.world)), 1.0);
    }
    var base = pow(t.rgb, vec3<f32>(2.2)) * obj.color.rgb * i.color.rgb;
    let a = t.a * obj.color.a * i.color.a;
    if (a < obj.params.y) { discard; }
    var c = base;
    if (kind == 0) {
        var n = normalize(i.nrm);
        if (!front) { n = -n; }
        let amb = mix(env.amb_down.rgb, env.amb_up.rgb, n.y * 0.5 + 0.5);
        let sun = env.sun.rgb * band(dot(n, -env.sun_dir.xyz)) * shadowed(i.world, n);
        if (ahead) { let got = ahead_of(i.clip.xy, i.world, n, 1.0); c = base * (got.rgb + sun * mix(1.0, got.a, env.sun_dir.w)) * env.look.w; }
        else { c = base * (amb + sun + lamps(i.world, n, false)) * env.look.w; }
        // (3D characters can keep some of their own colours.)
        c = mix(base, c, obj.params.x);
    }
    c = fogged(c + obj.glow.rgb, i.world);
    return vec4<f32>(screen(c) * a, a);
}
"#;

fn attrs() -> wgpu::VertexBufferLayout<'static> {
    const A: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];
    wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vert>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &A }
}

/// One of the scene's pipelines (`samples` 0: the sun's shadow map's).
#[allow(clippy::too_many_arguments)]
fn pipe(gfx: &Gfx, module: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, samples: u32, vs: &str, fs: &str, write: bool, test: wgpu::CompareFunction, blend: bool) -> wgpu::RenderPipeline {
    let shadow = samples == 0;
    let premul = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
    let target = [Some(wgpu::ColorTargetState { format: gfx.config.format, blend: blend.then_some(premul), write_mask: wgpu::ColorWrites::ALL })];
    let buffers = [Some(attrs())];
    gfx.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: Some(vs), compilation_options: Default::default(), buffers: if vs == "vs_sky" { &[] } else { &buffers } },
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(write),
            depth_compare: Some(test),
            stencil: Default::default(),
            bias: if shadow { wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 } } else { Default::default() },
        }),
        multisample: wgpu::MultisampleState { count: samples.max(1), ..Default::default() },
        fragment: Some(wgpu::FragmentState { module, entry_point: Some(fs), compilation_options: Default::default(), targets: if shadow { &[] } else { &target } }),
        multiview_mask: None,
        cache: None,
    })
}

thread_local! {
    /// The light's shaders, kept from one 3D stage to the next: they take a
    /// while to make. (Not freed on the way out: by then what frees them is
    /// gone.)
    static KEPT: std::mem::ManuallyDrop<std::cell::RefCell<Option<Rays>>> = const { std::mem::ManuallyDrop::new(std::cell::RefCell::new(None)) };
}

impl Drop for Three {
    fn drop(&mut self) {
        if let Some(r) = self.rays.take() {
            let _ = KEPT.try_with(|k| *k.borrow_mut() = Some(r));
        }
    }
}

impl Pipes {
    fn new(gfx: &Gfx, module: &wgpu::ShaderModule, layout: &wgpu::PipelineLayout, samples: u32) -> Self {
        use wgpu::CompareFunction as C;
        let make = |vs, fs, write, test, blend| pipe(gfx, module, layout, samples, vs, fs, write, test, blend);
        Self { samples, sky: make("vs_sky", "fs_sky", false, C::Always, false), solid: make("vs", "fs", true, C::LessEqual, false), clear: make("vs", "fs", false, C::LessEqual, true), cut: make("vs", "fs", true, C::LessEqual, true) }
    }
}

const POST: &str = r#"
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;
struct V { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) n: u32) -> V {
    var o: V;
    let p = vec2<f32>(f32((n << 1u) & 2u), f32(n & 2u));
    o.clip = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}
@fragment fn fs_plain(i: V) -> @location(0) vec4<f32> { return textureSampleLevel(t, s, i.uv, 0.0); }
fn luma(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.299, 0.587, 0.114)); }
@fragment fn fs_smooth(i: V) -> @location(0) vec4<f32> {
    let px = vec2<f32>(dpdx(i.uv.x), dpdy(i.uv.y));
    let m = textureSampleLevel(t, s, i.uv, 0.0);
    let a = luma(textureSampleLevel(t, s, i.uv + px * vec2<f32>(-1.0, -1.0), 0.0).rgb);
    let b = luma(textureSampleLevel(t, s, i.uv + px * vec2<f32>(1.0, -1.0), 0.0).rgb);
    let c = luma(textureSampleLevel(t, s, i.uv + px * vec2<f32>(-1.0, 1.0), 0.0).rgb);
    let d = luma(textureSampleLevel(t, s, i.uv + px, 0.0).rgb);
    let e = luma(m.rgb);
    let lo = min(e, min(min(a, b), min(c, d)));
    let hi = max(e, max(max(a, b), max(c, d)));
    if (hi - lo < max(0.04, hi * 0.11)) { return m; }
    var way = vec2<f32>(-((a + b) - (c + d)), (a + c) - (b + d));
    let k = 1.0 / (min(abs(way.x), abs(way.y)) + max((a + b + c + d) * 0.03125, 0.0078));
    way = clamp(way * k, vec2<f32>(-8.0), vec2<f32>(8.0)) * px;
    let near = 0.5 * (textureSampleLevel(t, s, i.uv - way / 6.0, 0.0) + textureSampleLevel(t, s, i.uv + way / 6.0, 0.0));
    let wide = near * 0.5 + 0.25 * (textureSampleLevel(t, s, i.uv - way * 0.5, 0.0) + textureSampleLevel(t, s, i.uv + way * 0.5, 0.0));
    let l = luma(wide.rgb);
    if (l < lo || l > hi) { return near; }
    return wide;
}
"#;

impl Three {
    pub fn new(gfx: &Gfx) -> Self {
        let d = &gfx.device;
        let module = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("3D"), source: wgpu::ShaderSource::Wgsl(WGSL.into()) });
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let block = |binding, dynamic, size: usize| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: both,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: dynamic, min_binding_size: std::num::NonZeroU64::new(size as u64) },
            count: None,
        };
        let env_entry = block(0, false, std::mem::size_of::<Env>());
        let light = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let env_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                env_entry,
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison), count: None },
                light(3),
                light(4),
                light(5),
            ],
        });
        let only_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[env_entry] });
        let obj_layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[block(0, true, std::mem::size_of::<Obj>())] });
        let layout = |first| d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(first), Some(&gfx.layout), Some(&obj_layout)], immediate_size: 0 });
        let (main, dark) = (layout(&env_layout), layout(&only_layout));
        use wgpu::CompareFunction as C;
        let post = {
            let m = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("3D last step"), source: wgpu::ShaderSource::Wgsl(POST.into()) });
            let l = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&gfx.layout)], immediate_size: 0 });
            ["fs_plain", "fs_smooth"].map(|fs| {
                d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(fs),
                    layout: Some(&l),
                    vertex: wgpu::VertexState { module: &m, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState { module: &m, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(gfx.config.format.into())] }),
                    multiview_mask: None,
                    cache: None,
                })
            })
        };
        let shadow = d
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("sun shadows"),
                size: wgpu::Extent3d { width: SHADOW, height: SHADOW, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let env = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: std::mem::size_of::<Env>() as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let compare = d.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, compare: Some(C::LessEqual), ..Default::default() });
        let env_only = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &only_layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: env.as_entire_binding() }] });
        let wrap = |f: wgpu::FilterMode| {
            d.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: f,
                min_filter: f,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        let (smooth, pixel) = (wrap(wgpu::FilterMode::Linear), wrap(wgpu::FilterMode::Nearest));
        let white = Self::tex_with(gfx, &image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])), &smooth);
        Self {
            pipes: Pipes::new(gfx, &module, &main, Self::samples(gfx)),
            shade: pipe(gfx, &module, &dark, 0, "vs_shadow", "fs_shadow", true, C::LessEqual, false),
            module,
            main,
            rays: None,
            env_layout,
            only_layout,
            compare,
            post,
            blank: Self::picture(gfx, 1, 1, gfx.config.format, 1),
            env,
            env_only,
            shadow,
            obj_layout,
            objs: None,
            smooth,
            pixel,
            white,
        }
    }

    /// The most samples the card has, up to what's asked for.
    fn samples(gfx: &Gfx) -> u32 {
        gfx.msaa_ok.iter().copied().filter(|&n| n <= gfx.three.msaa).max().unwrap_or(1)
    }

    pub fn mesh(gfx: &Gfx, verts: &[Vert], idx: &[u32]) -> Arc<Mesh> {
        Self::mesh_with(gfx, verts, idx, Some(Solid::new(verts, idx)))
    }

    /// One that's made anew each frame: rays don't look for it.
    pub fn moving(gfx: &Gfx, verts: &[Vert], idx: &[u32]) -> Arc<Mesh> {
        Self::mesh_with(gfx, verts, idx, None)
    }

    /// New corners for a [`Self::moving`] one, as many as it had.
    pub fn again(gfx: &Gfx, mesh: &Mesh, verts: &[Vert]) {
        gfx.queue.write_buffer(&mesh.v, 0, bytemuck::cast_slice(verts));
    }

    fn mesh_with(gfx: &Gfx, verts: &[Vert], idx: &[u32], solid: Option<Solid>) -> Arc<Mesh> {
        let n = verts.len().max(1) as f32;
        let mean = std::array::from_fn(|k| verts.iter().map(|v| v.color[k]).sum::<f32>() / n);
        let top = |k: usize| verts.iter().map(|v| v.pos[k]).fold(0.0, f32::max);
        let quad = [top(0) * 2.0, top(1)];
        let buf = |b: &[u8], usage| gfx.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: b, usage });
        Arc::new(Mesh { v: buf(bytemuck::cast_slice(verts), wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST), i: buf(bytemuck::cast_slice(idx), wgpu::BufferUsages::INDEX), n: idx.len() as u32, solid, mean, quad })
    }

    pub fn texture(&self, gfx: &Gfx, img: &image::RgbaImage, nearest: bool) -> Tex {
        Self::tex_with(gfx, img, if nearest { &self.pixel } else { &self.smooth })
    }

    /// A picture with smaller copies of itself, for seeing it from afar.
    fn tex_with(gfx: &Gfx, img: &image::RgbaImage, sampler: &wgpu::Sampler) -> Tex {
        let max = gfx.device.limits().max_texture_dimension_2d;
        let small;
        let img = if img.width() > max || img.height() > max {
            let k = max as f32 / img.width().max(img.height()) as f32;
            small = image::imageops::resize(img, ((img.width() as f32 * k) as u32).max(1), ((img.height() as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle);
            &small
        } else {
            img
        };
        let (w, h) = (img.width().max(1), img.height().max(1));
        let levels = 32 - w.max(h).leading_zeros();
        let mut data = img.as_raw().clone();
        let mut cur = img.clone();
        for _ in 1..levels {
            cur = image::imageops::resize(&cur, (cur.width() / 2).max(1), (cur.height() / 2).max(1), image::imageops::FilterType::Triangle);
            data.extend_from_slice(cur.as_raw());
        }
        let t = gfx.device.create_texture_with_data(
            &gfx.queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &data,
        );
        let view = t.create_view(&Default::default());
        // (The smallest copy: one pixel.)
        let mean = std::array::from_fn(|k| (cur.as_raw()[k] as f32 / 255.0).powf(2.2));
        Tex { group: Self::group(gfx, &view, sampler), view, mean }
    }

    fn group(gfx: &Gfx, view: &wgpu::TextureView, sampler: &wgpu::Sampler) -> wgpu::BindGroup {
        gfx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &gfx.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) }],
        })
    }

    fn picture(gfx: &Gfx, w: u32, h: u32, format: wgpu::TextureFormat, samples: u32) -> wgpu::TextureView {
        let bind = if samples == 1 && format == gfx.config.format { wgpu::TextureUsages::TEXTURE_BINDING } else { wgpu::TextureUsages::empty() };
        gfx.device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("3D picture"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | bind,
                view_formats: &[],
            })
            .create_view(&Default::default())
    }

    /// Make `slot` a `w`×`h` picture (kept while the size stays the same).
    pub fn target(&mut self, gfx: &mut Gfx, slot: &mut Option<Target>, w: u32, h: u32, scope: usize) {
        let (w, h) = (w.clamp(1, 8192), h.clamp(1, 8192));
        let opts = gfx.three;
        let samples = Self::samples(gfx);
        if self.pipes.samples != samples {
            self.pipes = Pipes::new(gfx, &self.module, &self.main, samples);
        }
        if slot.as_ref().is_some_and(|t| t.w == w && t.h == h && t.opts == opts) {
            return;
        }
        let format = gfx.config.format;
        let big = if opts.supersample && w.max(h) * 2 <= gfx.device.limits().max_texture_dimension_2d { 2 } else { 1 };
        let view = Self::picture(gfx, w, h, format, 1);
        let bind_group = Self::group(gfx, &view, &gfx.sampler);
        let t = Some(GpuTexture { bind_group, nearest_group: None, mip_group: None, view: view.clone(), writable: None, width: w, height: h, scope });
        // The same number again, so nothing holds a freed picture.
        let tex = match slot.as_ref() {
            Some(old) => {
                gfx.textures[old.tex.0] = t;
                old.tex
            }
            None => match gfx.free.pop() {
                Some(i) => {
                    gfx.textures[i] = t;
                    TexId(i)
                }
                None => {
                    gfx.textures.push(t);
                    TexId(gfx.textures.len() - 1)
                }
            },
        };
        *slot = Some(Target {
            w,
            h,
            tex,
            view,
            first: (big > 1 || opts.fxaa).then(|| {
                let v = Self::picture(gfx, w * big, h * big, format, 1);
                let g = Self::group(gfx, &v, &gfx.sampler);
                (v, g)
            }),
            ms: (samples > 1).then(|| Self::picture(gfx, w * big, h * big, format, samples)),
            depth: Self::picture(gfx, w * big, h * big, DEPTH, samples),
            light: None,
            big,
            opts,
        });
    }

    pub fn cut(&self, gfx: &Gfx, w: u32, h: u32) -> Cut {
        let view = Self::picture(gfx, w, h, gfx.config.format, 1);
        Cut { tex: Tex { group: Self::group(gfx, &view, &gfx.sampler), view: view.clone(), mean: [1.0; 3] }, stencil: Self::picture(gfx, w, h, STENCIL, 1), view }
    }

    pub fn draw(&mut self, gfx: &Gfx, to: &mut Target, env: &Env, items: &[Item]) {
        let opts = to.opts;
        let ahead = opts.lighting != Lighting::Maps;
        let traced = opts.lighting == Lighting::Rays;
        let mut env = *env;
        env.counts[1] = ahead as u32 as f32;
        let half = if traced && opts.half { 2 } else { 1 };
        env.counts[2] = to.big as f32 * half as f32;
        if ahead && self.rays.is_none() {
            let kept = KEPT.with(|k| k.borrow_mut().take()).filter(|r| r.fits(gfx));
            self.rays = Some(kept.unwrap_or_else(|| Rays::new(gfx, WGSL, &self.only_layout, &self.obj_layout, attrs())));
        }
        // Every object's numbers.
        let mut bytes = vec![0u8; items.len().max(1) * STEP as usize];
        for (i, it) in items.iter().enumerate() {
            let o = Obj { model: it.model.0, color: it.color, glow: [it.glow[0], it.glow[1], it.glow[2], it.kind as i32 as f32], params: [it.lit, it.cutoff, in_places(it) as u32 as f32, it.near] };
            let at = i * STEP as usize;
            bytes[at..at + std::mem::size_of::<Obj>()].copy_from_slice(bytemuck::bytes_of(&o));
        }
        if self.objs.as_ref().is_none_or(|o| o.0 < bytes.len() as u64) {
            let size = (bytes.len() as u64).next_power_of_two();
            let b = gfx.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let g = gfx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.obj_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &b, offset: 0, size: std::num::NonZeroU64::new(std::mem::size_of::<Obj>() as u64) }),
                }],
            });
            self.objs = Some((size, b, g));
        }
        let Some((_, buf, group)) = &self.objs else { return };
        gfx.queue.write_buffer(buf, 0, &bytes);
        gfx.queue.write_buffer(&self.env, 0, bytemuck::bytes_of(&env));

        let mut enc = gfx.device.create_command_encoder(&Default::default());
        let put = |pass: &mut wgpu::RenderPass, i: usize| {
            let it = &items[i];
            pass.set_bind_group(1, &it.tex.as_ref().unwrap_or(&self.white).group, &[]);
            pass.set_bind_group(2, group, &[(i as u64 * STEP) as u32]);
            pass.set_vertex_buffer(0, it.mesh.v.slice(..));
            pass.set_index_buffer(it.mesh.i.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..it.mesh.n, 0, 0..1);
        };
        if env.sun_dir[3] > 0.0 {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sun shadows"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.shade);
            pass.set_bind_group(0, &self.env_only, &[]);
            for i in (0..items.len()).filter(|&i| items[i].shadow && items[i].mesh.n > 0 && !(traced && (items[i].kind == Kind::Cutout || Rays::traced(&items[i])))) {
                put(&mut pass, i);
            }
        }
        let light = match &mut self.rays {
            Some(r) if ahead => {
                let size = [to.w.div_ceil(half), to.h.div_ceil(half)];
                r.run(gfx, &mut enc, &mut to.light, size, &opts, &env, &self.env_only, items, &self.white, &put)
            }
            _ => [self.blank.clone(), self.blank.clone(), self.blank.clone()],
        };
        let env_group = gfx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.env_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.env.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.shadow) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.compare) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&light[0]) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&light[1]) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&light[2]) },
            ],
        });
        {
            let end = to.first.as_ref().map_or(&to.view, |f| &f.0);
            let (view, resolve) = match &to.ms {
                Some(ms) => (ms, Some(end)),
                None => (end, None),
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &to.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &env_group, &[]);
            pass.set_bind_group(1, &self.white.group, &[]);
            pass.set_bind_group(2, group, &[0]);
            pass.set_pipeline(&self.pipes.sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.pipes.solid);
            for i in (0..items.len()).filter(|&i| !items[i].blend && items[i].mesh.n > 0) {
                put(&mut pass, i);
            }
            let eye = [env.eye[0], env.eye[1], env.eye[2]];
            let far = |i: usize| {
                use crate::stage3d::math::{len, sub};
                len(sub(items[i].model.pos(), eye)) - items[i].near
            };
            let mut see: Vec<(f32, usize)> = (0..items.len()).filter(|&i| items[i].blend && items[i].mesh.n > 0).map(|i| (if items[i].kind == Kind::Grid { f32::MAX } else { far(i) }, i)).collect();
            see.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, i) in see {
                pass.set_pipeline(if items[i].kind == Kind::Cutout { &self.pipes.cut } else { &self.pipes.clear });
                put(&mut pass, i);
            }
        }
        if let Some((_, g)) = &to.first {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("3D last step"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &to.view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.post[opts.fxaa as usize]);
            pass.set_bind_group(0, g, &[]);
            pass.draw(0..3, 0..1);
        }
        gfx.queue.submit([enc.finish()]);
    }
}

impl Gfx {
    /// Until the graphics card has done all it was given.
    pub fn wait(&self) {
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }

    /// The scope new pictures belong to.
    pub fn scope(&self) -> usize {
        self.scope
    }

    /// Draw what `f` queues into `to` instead of the window, right now, over
    /// nothing (see-through). It gets the whole 1280x720 canvas.
    pub fn draw_into(&mut self, to: &Cut, f: impl FnOnce(&mut Gfx)) {
        // This frame's own drawing waits.
        let keep = (
            std::mem::take(&mut self.vertices),
            std::mem::take(&mut self.batches),
            std::mem::take(&mut self.frame_draws),
            std::mem::take(&mut self.posts),
            self.cur_shader.take(),
            self.layer_start.take(),
            std::mem::replace(&mut self.no_merge_at, usize::MAX),
        );
        let state = (
            std::mem::replace(&mut self.transform, super::Affine::IDENTITY),
            self.warp.take(),
            self.base.take(),
            std::mem::replace(&mut self.blend, super::Blend::Normal),
            std::mem::replace(&mut self.stencil_mode, StencilMode::Draw),
            std::mem::take(&mut self.stencil_level),
            std::mem::replace(&mut self.alpha_mul, 1.0),
            std::mem::take(&mut self.color_offset),
        );
        f(self);
        let verts = std::mem::take(&mut self.vertices);
        let batches = std::mem::take(&mut self.batches);
        let draws = std::mem::take(&mut self.frame_draws);

        let vbuf = (!verts.is_empty()).then(|| self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&verts), usage: wgpu::BufferUsages::VERTEX }));
        let white = self.textures[self.white.0].as_ref().expect("white texture");
        let tex_of = |t: TexId| self.textures.get(t.0).and_then(Option::as_ref).unwrap_or(white);
        let mut ubytes = Vec::new();
        let offs: Vec<Option<[u64; 2]>> = batches
            .iter()
            .map(|b| {
                let d = draws.get(b.shader? as usize)?;
                let t = tex_of(b.tex);
                Some([push_uniforms(&mut ubytes, &d.builtin(t.width as f32, t.height as f32)), push_uniforms(&mut ubytes, &d.user)])
            })
            .collect();
        let ubuf = (!ubytes.is_empty()).then(|| self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &ubytes, usage: wgpu::BufferUsages::UNIFORM }));
        let groups: Vec<Option<(usize, wgpu::BindGroup)>> = batches
            .iter()
            .zip(&offs)
            .map(|(b, o)| {
                let d = draws.get(b.shader? as usize)?;
                Some((d.prog.0, self.shader_group(d, (*o)?, ubuf.as_ref()?, &tex_of(b.tex).view)))
            })
            .collect();
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cutout"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &to.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &to.stencil,
                    depth_ops: None,
                    stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some(v) = &vbuf {
                pass.set_vertex_buffer(0, v.slice(..));
                self.draw_batches(&mut pass, &batches, &groups, 1);
            }
        }
        self.queue.submit([enc.finish()]);
        (self.vertices, self.batches, self.frame_draws, self.posts, self.cur_shader, self.layer_start, self.no_merge_at) = keep;
        (self.transform, self.warp, self.base, self.blend, self.stencil_mode, self.stencil_level, self.alpha_mul, self.color_offset) = state;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_3d_shader_is_valid() {
        for s in [super::WGSL, super::POST] {
        let m = wgpu::naga::front::wgsl::parse_str(s).unwrap_or_else(|e| panic!("{}", e.emit_to_string(s)));
        wgpu::naga::valid::Validator::new(Default::default(), wgpu::naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("{e:?}"));
        }
    }
}
