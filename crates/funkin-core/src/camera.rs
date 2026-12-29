//! Game camera logic from `PlayState.hx` plus the camera song events
//! (`FocusCamera`, `ZoomCamera`, `SetCameraBop`), and `FlxEase` curves.
//!
//! Pure math: the frontend reads [`GameCamera::scroll`] / [`GameCamera::zoom`]
//! and [`GameCamera::hud_zoom`] each frame.

use crate::constants::STEPS_PER_BEAT;

pub const DEFAULT_BOP_INTENSITY: f64 = 1.015;
pub const DEFAULT_ZOOM_RATE: f64 = 4.0;
pub const DEFAULT_CAMERA_FOLLOW_RATE: f64 = 0.04;
/// Camera bops are skipped when the HUD is already zoomed past this.
const MAX_RELATIVE_CAM_ZOOM: f64 = 1.35;

/// Whether `FlxEase` has a function of this exact name (`Reflect.field`);
/// song events with any other ease do nothing.
pub const EASES: [&str; 12] = ["quad", "cube", "quart", "quint", "smoothStep", "smootherStep", "sine", "bounce", "circ", "expo", "back", "elastic"];

/// Is `name` a curve [`ease`] knows?
pub fn ease_exists(name: &str) -> bool {
    if name == "linear" {
        return true;
    }
    let Some(base) = ["InOut", "In", "Out"].iter().find_map(|d| name.strip_suffix(d)) else { return false };
    EASES.contains(&base)
}

/// Port of the `FlxEase` functions used by song events.
pub fn ease(name: &str, t: f64) -> f64 {
    use std::f64::consts::PI;
    let t = t.clamp(0.0, 1.0);
    let bounce_out = |t: f64| {
        const B1: f64 = 1.0 / 2.75;
        const B2: f64 = 2.0 / 2.75;
        const B3: f64 = 1.5 / 2.75;
        const B4: f64 = 2.5 / 2.75;
        const B5: f64 = 2.25 / 2.75;
        const B6: f64 = 2.625 / 2.75;
        if t < B1 {
            7.5625 * t * t
        } else if t < B2 {
            7.5625 * (t - B3) * (t - B3) + 0.75
        } else if t < B4 {
            7.5625 * (t - B5) * (t - B5) + 0.9375
        } else {
            7.5625 * (t - B6) * (t - B6) + 0.984375
        }
    };
    let in_out = |f: &dyn Fn(f64) -> f64, t: f64| if t < 0.5 { f(t * 2.0) / 2.0 } else { 1.0 - f((1.0 - t) * 2.0) / 2.0 };
    let pow_in = |p: i32| move |t: f64| t.powi(p);
    const ELASTIC_A: f64 = 1.0;
    const ELASTIC_P: f64 = 0.4;
    let elastic_in = |t: f64| {
        if t <= 0.0 || t >= 1.0 {
            return t;
        }
        let s = ELASTIC_P / (2.0 * PI) * (1.0 / ELASTIC_A).asin();
        -(ELASTIC_A * 2f64.powf(10.0 * (t - 1.0)) * ((t - 1.0 - s) * (2.0 * PI) / ELASTIC_P).sin())
    };
    let back_in = |t: f64| t * t * (2.70158 * t - 1.70158);
    let expo_in = |t: f64| if t <= 0.0 { 0.0 } else { 2f64.powf(10.0 * (t - 1.0)) };
    let circ_in = |t: f64| -((1.0 - t * t).sqrt() - 1.0);
    let sine_in = |t: f64| -(PI / 2.0 * t).cos() + 1.0;
    let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
    let smoother = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);

    let base: Box<dyn Fn(f64) -> f64> = match name.trim_end_matches("InOut").trim_end_matches("In").trim_end_matches("Out") {
        "quad" => Box::new(pow_in(2)),
        "cube" => Box::new(pow_in(3)),
        "quart" => Box::new(pow_in(4)),
        "quint" => Box::new(pow_in(5)),
        "sine" => Box::new(sine_in),
        "circ" => Box::new(circ_in),
        "expo" => Box::new(expo_in),
        "back" => Box::new(back_in),
        "elastic" => Box::new(elastic_in),
        "bounce" => Box::new(move |t| 1.0 - bounce_out(1.0 - t)),
        "smoothStep" => return smooth_variant(name, t, smooth),
        "smootherStep" => return smooth_variant(name, t, smoother),
        _ => return t, // linear / unknown
    };
    if name.ends_with("InOut") {
        in_out(&*base, t)
    } else if name.ends_with("Out") {
        1.0 - base(1.0 - t)
    } else {
        base(t)
    }
}

fn smooth_variant(name: &str, t: f64, f: impl Fn(f64) -> f64) -> f64 {
    if name.ends_with("InOut") {
        f(t)
    } else if name.ends_with("Out") {
        2.0 * f(t / 2.0 + 0.5) - 1.0
    } else {
        2.0 * f(t / 2.0)
    }
}

#[derive(Debug, Clone)]
struct Tween {
    from: [f64; 2],
    to: [f64; 2],
    elapsed: f64,
    duration: f64,
    ease: String,
}

impl Tween {
    fn value(&self) -> [f64; 2] {
        let t = ease(&self.ease, if self.duration > 0.0 { self.elapsed / self.duration } else { 1.0 });
        [self.from[0] + (self.to[0] - self.from[0]) * t, self.from[1] + (self.to[1] - self.from[1]) * t]
    }
    fn done(&self) -> bool {
        self.elapsed >= self.duration
    }
}

/// Port of PlayState's game/HUD camera state.
#[derive(Debug, Clone)]
pub struct GameCamera {
    pub view_w: f64,
    pub view_h: f64,
    /// Point the camera follows (world coordinates of the screen centre).
    pub follow_point: [f64; 2],
    /// Top-left of the view in world space (`FlxCamera.scroll`).
    pub scroll: [f64; 2],
    pub stage_zoom: f64,
    pub current_zoom: f64,
    pub bop_multiplier: f64,
    pub bop_intensity: f64,
    pub hud_zoom: f64,
    /// What the HUD zoom settles back to after a bop (a script's `camHUD.zoom`).
    pub hud_zoom_base: f64,
    pub hud_zoom_intensity: f64,
    pub zoom_rate: f64,
    pub zoom_rate_offset: f64,
    follow_tween: Option<Tween>,
    zoom_tween: Option<Tween>,
    /// `FlxCamera.shake`: (intensity, seconds left).
    shake: Option<(f64, f64)>,
    /// This frame's shake offset in screen pixels.
    pub shake_offset: [f64; 2],
    /// `camHUD.shake(...)`: (intensity, seconds left), and this frame's offset.
    hud_shake: Option<(f64, f64)>,
    pub hud_shake_offset: [f64; 2],
    /// How far the world camera may show (`min_x, min_y, max_x, max_y`; an
    /// endless side is infinite), and the size of its picture.
    pub limits: [f64; 4],
    pub picture: [f64; 2],
    /// `FlxCamera.targetOffset`: added to the follow point.
    pub target_offset: [f64; 2],
    /// `FlxCamera.followLerp` (per 60 fps frame).
    pub follow_rate: f64,
    /// How fast the world and HUD zoom ease back after a bop, per second
    /// (an RM stage's `zoom_return`; V-Slice's ×0.95 per frame by default).
    pub zoom_return: f64,
    pub hud_zoom_return: f64,
    /// The song's playback speed, and whether following catches up faster
    /// with it (an RM stage's `follow_scales_with_rate`).
    pub playback_rate: f64,
    pub follow_scales_with_rate: bool,
    /// An RM stage's bop: add `world` to the zoom instead of multiplying,
    /// the cap (`absolute`/`relative`/`plus`, zoom), and whether bops have
    /// started (`first_hit` stages wait for the first note).
    pub bop_add: bool,
    pub bop_cap: (String, f64),
    /// Zooms that are set stay (the stage's `holds_zoom`), and whether one was.
    pub zoom_holds: bool,
    pub zoom_held: bool,
    pub bops_started: bool,
    /// How strong the bops are (`cam.bop_strength`): 1 is as the stage or chart sets them.
    pub bop_strength: f64,
    /// How fast a zoom eases back (`cam.zoom_decay`): 1 is the stage's own speed.
    pub zoom_decay: f64,
    /// `camGame.angle` (degrees, about the screen centre) and `camGame.x / y`
    /// (where the view sits on the screen), as scripts set them.
    pub angle: f64,
    pub offset: [f64; 2],
    /// The same for camHUD.
    pub hud_angle: f64,
    pub hud_offset: [f64; 2],
    rng: u64,
}

impl GameCamera {
    pub fn new(stage_zoom: f64, view_w: f64, view_h: f64) -> Self {
        Self {
            view_w,
            view_h,
            follow_point: [view_w / 2.0, view_h / 2.0],
            scroll: [0.0, 0.0],
            stage_zoom,
            current_zoom: stage_zoom,
            bop_multiplier: 1.0,
            bop_intensity: DEFAULT_BOP_INTENSITY,
            hud_zoom: 1.0,
            hud_zoom_base: 1.0,
            hud_zoom_intensity: 0.015 * 2.0,
            zoom_rate: DEFAULT_ZOOM_RATE,
            zoom_rate_offset: 0.0,
            follow_tween: None,
            zoom_tween: None,
            shake: None,
            shake_offset: [0.0; 2],
            hud_shake: None,
            hud_shake_offset: [0.0; 2],
            limits: [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY],
            picture: [view_w, view_h],
            target_offset: [0.0; 2],
            follow_rate: DEFAULT_CAMERA_FOLLOW_RATE,
            zoom_return: crate::rmformat::stage::ZOOM_RETURN_VSLICE,
            hud_zoom_return: crate::rmformat::stage::ZOOM_RETURN_VSLICE,
            playback_rate: 1.0,
            follow_scales_with_rate: false,
            bop_add: false,
            zoom_holds: false,
            zoom_held: false,
            bop_cap: ("relative".into(), MAX_RELATIVE_CAM_ZOOM),
            bops_started: true,
            bop_strength: 1.0,
            zoom_decay: 1.0,
            angle: 0.0,
            offset: [0.0; 2],
            hud_angle: 0.0,
            hud_offset: [0.0; 2],
            rng: 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// Effective game camera zoom (`currentCameraZoom * cameraBopMultiplier`).
    /// Set the zoom a script asks for (stops a running zoom tween).
    pub fn set_zoom_now(&mut self, z: f64) {
        self.current_zoom = z;
        self.zoom_tween = None;
    }

    pub fn zoom(&self) -> f64 {
        self.current_zoom * self.bop_multiplier
    }

    fn target_scroll(&self) -> [f64; 2] {
        [self.follow_point[0] + self.target_offset[0] - self.view_w / 2.0, self.follow_point[1] + self.target_offset[1] - self.view_h / 2.0]
    }

    /// Jump straight to the follow point.
    pub fn snap(&mut self) {
        self.follow_tween = None;
        self.scroll = self.target_scroll();
    }

    /// `FocusCamera`: `duration_sec == None` means CLASSIC (just move the follow point).
    pub fn focus(&mut self, x: f64, y: f64, duration_sec: Option<f64>, ease_name: &str) {
        self.follow_point = [x, y];
        // `resetCamera` (now, or when the tween ends) clears `targetOffset`;
        // the camera isn't following during the tween, so clearing it now is the same.
        self.target_offset = [0.0; 2];
        match duration_sec {
            None => self.follow_tween = None,
            Some(d) if d <= 0.0 => self.snap(),
            Some(d) => {
                self.follow_tween =
                    Some(Tween { from: self.scroll, to: self.target_scroll(), elapsed: 0.0, duration: d, ease: ease_name.to_owned() })
            }
        }
    }

    /// The point in the middle of the picture once the camera gets where it's going.
    pub fn aimed_at(&self) -> [f64; 2] {
        let t = self.target_scroll();
        [t[0] + self.view_w / 2.0, t[1] + self.view_h / 2.0]
    }

    /// Not in the middle of a timed move.
    pub fn settled(&self) -> bool {
        self.follow_tween.is_none()
    }

    /// `ZoomCamera`: `direct` zooms relative to 1.0, otherwise relative to the stage zoom.
    pub fn zoom_to(&mut self, zoom: f64, direct: bool, duration_sec: f64, ease_name: &str) {
        let target = zoom * if direct { 1.0 } else { self.stage_zoom };
        self.zoom_held = self.zoom_holds;
        if duration_sec <= 0.0 {
            self.zoom_tween = None;
            self.current_zoom = target;
        } else {
            self.zoom_tween = Some(Tween {
                from: [self.current_zoom, 0.0],
                to: [target, 0.0],
                elapsed: 0.0,
                duration: duration_sec,
                ease: ease_name.to_owned(),
            });
        }
    }

    /// `cancelAllCameraTweens`: stop the follow and zoom tweens where they are.
    pub fn cancel_tweens(&mut self) {
        self.follow_tween = None;
        self.zoom_tween = None;
    }

    /// `SetCameraBop`.
    pub fn set_bop(&mut self, rate: f64, offset: f64, intensity: f64) {
        self.bop_intensity = (DEFAULT_BOP_INTENSITY - 1.0) * intensity + 1.0;
        self.hud_zoom_intensity = (DEFAULT_BOP_INTENSITY - 1.0) * intensity * 2.0;
        self.zoom_rate = rate;
        self.zoom_rate_offset = offset;
    }

    /// Called on every conductor step (port of the bop in `PlayState.onStepHit`/`onBeatHit`).
    pub fn on_step(&mut self, step: i64) {
        if self.zoom_rate <= 0.0 || !self.bops_started {
            return;
        }
        let capped = match self.bop_cap.0.as_str() {
            "absolute" => self.zoom() >= self.bop_cap.1,
            "plus" => self.zoom() >= self.stage_zoom + self.bop_cap.1,
            // V-Slice checks the HUD zoom against 1.35.
            _ => self.hud_zoom >= self.bop_cap.1,
        };
        if capped {
            return;
        }
        let period = self.zoom_rate * STEPS_PER_BEAT;
        let s = step as f64 + self.zoom_rate_offset * STEPS_PER_BEAT;
        if s.rem_euclid(period) == 0.0 {
            self.bop_multiplier = if self.bop_add {
                // Psych: the zoom grows by a fixed amount.
                self.bop_multiplier + (self.bop_intensity - 1.0) * self.bop_strength / self.current_zoom.max(1e-6)
            } else {
                1.0 + (self.bop_intensity - 1.0) * self.bop_strength
            };
            self.hud_zoom += self.hud_zoom_intensity * self.bop_strength;
        }
    }

    /// Use an RM stage's bop settings.
    pub fn apply_bop(&mut self, b: &crate::rmformat::stage::Bop) {
        self.zoom_rate = b.every;
        self.bop_intensity = 1.0 + b.world;
        self.hud_zoom_intensity = b.hud;
        self.bop_add = b.mode == "add";
        self.bop_cap = (b.cap.kind.clone(), b.cap.zoom);
        self.bops_started = b.starts != "first_hit";
        self.zoom_holds = b.holds_zoom;
        self.zoom_held = false;
    }

    /// `FlxCamera.shake(intensity, duration)`: jitter by up to `intensity` of the view size.
    pub fn shake(&mut self, intensity: f64, duration: f64) {
        self.shake = Some((intensity, duration));
    }

    /// `camHUD.shake(intensity, duration)`.
    pub fn shake_hud(&mut self, intensity: f64, duration: f64) {
        self.hud_shake = Some((intensity, duration));
    }

    fn rand_signed(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }

    /// Advance `shake` and pick this frame's offset.
    pub fn update_shake(&mut self, elapsed: f64) {
        self.shake_offset = [0.0; 2];
        if let Some((i, left)) = self.shake {
            if left <= 0.0 {
                self.shake = None;
            } else {
                self.shake = Some((i, left - elapsed));
                let z = self.zoom();
                self.shake_offset = [self.rand_signed() * i * self.view_w * z, self.rand_signed() * i * self.view_h * z];
            }
        }
        self.hud_shake_offset = [0.0; 2];
        if let Some((i, left)) = self.hud_shake {
            if left <= 0.0 {
                self.hud_shake = None;
            } else {
                self.hud_shake = Some((i, left - elapsed));
                let z = self.hud_zoom;
                self.hud_shake_offset = [self.rand_signed() * i * self.view_w * z, self.rand_signed() * i * self.view_h * z];
            }
        }
    }

    /// Per-frame update (decay of bops, follow lerp, tweens).
    pub fn update(&mut self, elapsed: f64) {
        self.update_shake(elapsed);
        let decay = (-self.zoom_return * self.zoom_decay * elapsed).exp();
        let hud_decay = (-self.hud_zoom_return * self.zoom_decay * elapsed).exp();
        // (Psych's zoom stays put until its bops have started.)
        if self.zoom_rate > 0.0 && (!self.bop_add || self.bops_started) {
            self.bop_multiplier = 1.0 + (self.bop_multiplier - 1.0) * decay;
            self.hud_zoom = self.hud_zoom_base + (self.hud_zoom - self.hud_zoom_base) * hud_decay;
        }
        if let Some(t) = &mut self.zoom_tween {
            t.elapsed += elapsed;
            self.current_zoom = t.value()[0];
            if t.done() {
                self.zoom_tween = None;
            }
        } else if self.bop_add && self.bops_started && !self.zoom_held {
            // Psych's `camZooming`: once bops have started, the zoom a script
            // set eases back to the stage's.
            self.current_zoom = self.stage_zoom + (self.current_zoom - self.stage_zoom) * decay;
        }
        let rate = if self.follow_scales_with_rate { (self.follow_rate * self.playback_rate).min(1.0) } else { self.follow_rate };
        self.update_follow(elapsed, rate);
    }

    /// Keep `target`'s box (x, y, w, h) inside `still` (x, y, w, h of the
    /// picture), sliding `rate` of the way per 60 fps frame; then the limits.
    pub fn track(&mut self, target: [f64; 4], still: [f64; 4], rate: f64, elapsed: f64) {
        let k = 1.0 - (1.0 - rate.clamp(0.0, 1.0)).powf(elapsed * 60.0);
        for i in 0..2 {
            // The scroll of a camera as big as its picture; ours is the whole screen's.
            let shift = (self.picture[i] - [self.view_w, self.view_h][i]) / 2.0;
            let mut to = self.scroll[i] - shift;
            to = to.min(target[i] - still[i]).max(target[i] + target[i + 2] - still[i] - still[i + 2]);
            self.scroll[i] += (to + shift - self.scroll[i]) * k;
        }
        self.keep_in_limits();
    }

    /// `FlxCamera.updateScroll`'s bounds.
    pub fn keep_in_limits(&mut self) {
        let z = self.zoom();
        for i in 0..2 {
            let shift = (self.picture[i] - [self.view_w, self.view_h][i]) / 2.0;
            let room = (z - 1.0) * self.picture[i] / (2.0 * z);
            let (lo, hi) = (self.limits[i] - room, self.limits[i + 2] + room - self.picture[i]);
            self.scroll[i] = (self.scroll[i] - shift).min(hi).max(lo) + shift;
        }
    }

    /// Move towards the follow point: its tween if one is running, else
    /// FlxCamera's LOCKON follow with lerp `rate` (per 60 fps frame).
    pub fn update_follow(&mut self, elapsed: f64, rate: f64) {
        if let Some(t) = &mut self.follow_tween {
            t.elapsed += elapsed;
            self.scroll = t.value();
            if t.done() {
                self.follow_tween = None;
            }
        } else {
            let target = self.target_scroll();
            let k = 1.0 - (1.0 - rate).powf(elapsed * 60.0);
            self.scroll[0] += (target[0] - self.scroll[0]) * k;
            self.scroll[1] += (target[1] - self.scroll[1]) * k;
        }
    }

    /// World → screen for an object with the given scroll factor (Flixel camera rules:
    /// scroll is applied first, then zoom about the screen centre).
    pub fn world_to_screen(&self, x: f64, y: f64, scroll_factor: [f64; 2]) -> [f64; 2] {
        let z = self.zoom();
        let sx = x - self.scroll[0] * scroll_factor[0];
        let sy = y - self.scroll[1] * scroll_factor[1];
        [
            self.view_w / 2.0 + (sx - self.view_w / 2.0) * z + self.shake_offset[0],
            self.view_h / 2.0 + (sy - self.view_h / 2.0) * z + self.shake_offset[1],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases() {
        for n in ["linear", "quadIn", "quadOut", "expoInOut", "sineOut", "backIn", "elasticOut", "bounceInOut", "smoothStepIn"] {
            assert!((ease(n, 0.0)).abs() < 1e-6, "{n} at 0");
            assert!((ease(n, 1.0) - 1.0).abs() < 1e-6, "{n} at 1");
        }
        assert!(ease("quadIn", 0.5) < 0.5 && ease("quadOut", 0.5) > 0.5);
        assert!(ease_exists("linear") && ease_exists("expoInOut") && ease_exists("smoothStepOut"));
        assert!(!ease_exists("CLASSIC") && !ease_exists("quad") && !ease_exists("quadin") && !ease_exists("wobbleIn"));
    }

    #[test]
    fn bops_and_focus() {
        let mut c = GameCamera::new(1.1, 1280.0, 720.0);
        c.on_step(16);
        assert!(c.zoom() > 1.1);
        for _ in 0..600 {
            c.update(1.0 / 60.0);
        }
        assert!((c.zoom() - 1.1).abs() < 1e-3);
        c.focus(1000.0, 500.0, Some(0.0), "linear");
        assert_eq!(c.scroll, [360.0, 140.0]);
        let p = c.world_to_screen(1000.0, 500.0, [1.0, 1.0]);
        assert!((p[0] - 640.0).abs() < 1e-9 && (p[1] - 360.0).abs() < 1e-9);
    }
}
