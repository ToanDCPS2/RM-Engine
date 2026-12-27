//! The options menu's live preview: a small song on the Main Stage (Boyfriend,
//! Girlfriend and Daddy Dearest, both strumlines playing a looping chart by
//! themselves), drawn with the player's settings as they are now, so changing
//! an option changes the picture straight away.
//!
//! It is drawn into any rectangle through a transform: the stage through the
//! game camera, the HUD laid out on the 1280 × 720 screen as in a song.

use funkin_core::play::NoteDirection;

use crate::assets::Assets;
use crate::gfx::{Affine, Color, Gfx, MaskOp, VIEW_H, VIEW_W};
use crate::health_icon::HealthIcon;
use crate::play::NoteSkin;
use crate::settings::Settings;
use crate::world::{CharType, World};

use super::strum_pos::StrumPos;
use super::Fonts;

const BPM: f64 = 100.0;
const SPB: f64 = 60.0 / BPM;
const STEP: f64 = SPB / 4.0;
/// The chart loops every this many beats.
const LOOP: f64 = 32.0;
/// Scroll speed, px per ms (V-Slice: 0.45 × scroll speed 1.8).
const PX_PER_MS: f64 = 0.45 * 1.8;

/// A note of the looping chart.
struct Note {
    beat: f64,
    lane: usize,
    player: bool,
    /// Hold length in beats (0: a tap).
    hold: f64,
}

fn chart() -> Vec<Note> {
    let mut v = Vec::new();
    let pattern = [0, 2, 1, 3, 1, 0, 3, 2];
    let mut b = 0.0;
    while b < LOOP {
        let k = (b * 2.0) as usize;
        if k % 3 != 2 {
            let player = (b / 4.0).floor() as i64 % 2 == 1;
            let hold = if b % 4.0 == 3.0 { 1.0 } else { 0.0 };
            v.push(Note { beat: b, lane: pattern[k % 8], player, hold });
        }
        b += 0.5;
    }
    v
}

/// What the preview points out, besides the song itself.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Highlight {
    /// Strumlines whose receptors pulse (0 player, 1 opponent) and the lane
    /// (`None`: all four).
    pub sides: [bool; 2],
    pub lane: Option<usize>,
    /// Flash the screen on every bar (as bright as Flashing Lights allows).
    pub flash: bool,
    /// Show a subtitle line.
    pub subtitle: bool,
}

pub struct LivePreview {
    world: Option<World>,
    icons: [Option<HealthIcon>; 2],
    chart: Vec<Note>,
    /// Song time (s) and the last step run.
    time: f64,
    step: i64,
    /// When each lane was last hit, per side (s).
    hit: [[f64; 4]; 2],
    /// The texture scope its art was loaded under (released with the menu).
    pub scope: usize,
}

impl LivePreview {
    pub fn new(gfx: &mut Gfx, assets: &Assets) -> Self {
        let scope = gfx.new_scope();
        let (world, icons) = gfx.with_scope(scope, |gfx| {
            let world = World::load(gfx, assets, "mainStage", "bf", "dad", "gf").map_err(|e| log::warn!("options preview: {e}")).ok();
            let icons = [HealthIcon::load(gfx, assets, "bf", true), HealthIcon::load(gfx, assets, "dad", false)];
            (world, icons)
        });
        let mut p = Self { world, icons, chart: chart(), time: 0.0, step: -1, hit: [[-10.0; 4]; 2], scope };
        if let Some(w) = &mut p.world {
            let focus = |w: &World, i: usize| w.chars[i].as_ref().map(|c| c.focus);
            if let (Some(a), Some(b)) = (focus(w, 0), focus(w, 1)) {
                let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0 + 40.0];
                w.camera.follow_point = mid;
                w.camera.scroll = [mid[0] - VIEW_W as f64 / 2.0, mid[1] - VIEW_H as f64 / 2.0];
            }
        }
        p
    }

    fn beat(&self) -> f64 {
        self.time / SPB
    }

    pub fn update(&mut self, dt: f32, settings: &Settings) {
        let prev = self.beat();
        self.time += dt as f64;
        let now = self.beat();
        let Some(w) = &mut self.world else { return };
        w.zoom_camera = settings.zoom_camera;
        let step = (self.time / STEP).floor() as i64;
        while self.step < step {
            self.step += 1;
            w.on_step(self.step);
        }
        // Notes reaching their receptors: the receptor lights and the singer sings.
        let (p, n) = (prev.rem_euclid(LOOP), now.rem_euclid(LOOP));
        for note in &self.chart {
            let crossed = if n >= p { note.beat > p && note.beat <= n } else { note.beat > p || note.beat <= n };
            if !crossed {
                continue;
            }
            self.hit[usize::from(!note.player)][note.lane] = self.time;
            let kind = if note.player { CharType::Bf } else { CharType::Dad };
            if let (Some(c), Some(dir)) = (w.char_mut(kind), NoteDirection::from_index(note.lane)) {
                c.sing(dir, false);
            }
        }
        let holding = [self.holding(true, n), self.holding(false, n), false];
        let w = self.world.as_mut().expect("checked above");
        w.update(dt as f64, STEP * 1000.0, holding, false);
    }

    /// A hold of that side is being played at beat `b` (of the loop).
    fn holding(&self, player: bool, b: f64) -> bool {
        self.chart.iter().any(|n| n.player == player && n.hold > 0.0 && b >= n.beat && b < n.beat + n.hold)
    }

    /// Draw the preview into `rect` (x, y, w, h; 16:9), clipped to it.
    /// `view` maps the 1280 × 720 screen into place (e.g. a zoomed-in copy).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings, rect: [f32; 4], view: Affine, hl: Highlight) {
        clip_begin(gfx, rect);
        gfx.set_transform(view);
        match &self.world {
            Some(w) => w.draw(gfx),
            None => gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [0.16, 0.12, 0.2, 1.0]),
        }
        self.draw_hud(gfx, fonts, skin, settings, hl);
        if hl.flash && (self.beat() % 4.0) < 0.35 {
            let a = if settings.flashing_lights { 0.85 } else { 0.18 };
            gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [1.0, 1.0, 1.0, a * (1.0 - (self.beat() % 4.0) as f32 / 0.35)]);
        }
        gfx.set_transform(Affine::IDENTITY);
        clip_end(gfx, rect);
    }

    /// Where a receptor sits on the screen with the player's offsets.
    fn receptor(settings: &Settings, side: usize, lane: usize) -> [f32; 2] {
        let [x, y] = StrumPos::base_pos(side, lane, settings);
        let [dx, dy] = settings.strum_offset.lane(side, lane);
        [x + dx, y + dy]
    }

    fn draw_hud(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings, hl: Highlight) {
        let down = settings.downscroll || settings.note_highway;
        let sign = if down { -1.0 } else { 1.0 };
        let beat = self.beat();
        let b = beat.rem_euclid(LOOP);
        let pulse = 0.85 + 0.15 * ((self.time * 6.0).sin() as f32);
        let any = hl.sides.iter().any(|&s| s);
        let size = skin.strum_size;
        for side in 0..2 {
            if side == 1 && settings.hide_opponent_notes {
                continue;
            }
            let pos: Vec<[f32; 2]> = (0..4).map(|l| Self::receptor(settings, side, l)).collect();
            let (left, right) = (pos[0][0] - size.0 / 2.0, pos[3][0] + size.0 / 2.0);
            // Strumline background and the note highway's lanes.
            if side == 0 && settings.strumline_background > 0 {
                gfx.rect(left - 10.0, 0.0, right - left + 20.0, VIEW_H, [0.0, 0.0, 0.0, settings.strumline_background as f32 / 100.0]);
            }
            if settings.note_highway {
                for p in &pos {
                    gfx.rect(p[0] - size.0 * 0.42, 0.0, size.0 * 0.84, VIEW_H, [0.0, 0.0, 0.0, 0.45]);
                }
            }
            let opp_a = if settings.middlescroll && side == 1 { 0.35 } else { 1.0 };
            for (lane, p) in pos.iter().enumerate() {
                let t = (self.time - self.hit[side][lane]) as f32;
                let (state, tt) = if (0.0..0.17).contains(&t) { (2, t) } else { (0, 0.0) };
                let lit = hl.sides[side] && hl.lane.map_or(true, |l| l == lane);
                // The highlighted receptors glow; the rest dim while something is highlighted.
                let a = if lit { pulse } else if any { 0.4 } else { 1.0 } * opp_a;
                skin.draw_receptor(gfx, lane, state, tt, p[0], p[1], a);
            }
            // Notes and holds.
            for n in self.chart.iter().filter(|n| n.player == (side == 0)) {
                let mut d = n.beat - b;
                if d < -LOOP / 2.0 {
                    d += LOOP;
                }
                if d > LOOP / 2.0 {
                    d -= LOOP;
                }
                let p = pos[n.lane];
                let px = |beats: f64| (beats * SPB * 1000.0 * PX_PER_MS) as f32;
                if n.hold > 0.0 && d + n.hold > 0.0 && d < 8.0 {
                    let start = d.max(0.0);
                    let near = p[1] + sign * px(start);
                    let len = px(d + n.hold - start);
                    self.draw_hold(gfx, skin, n.lane, p[0], near, len, sign, 0.8 * opp_a);
                }
                if d > 0.0 && d < 8.0 {
                    skin.draw_note(gfx, n.lane, p[0], p[1] + sign * px(d), opp_a);
                }
            }
            // Splashes on the player's hits.
            if side == 0 && settings.note_splashes {
                if let Some(sp) = &skin.splash {
                    let prev = gfx_blend(gfx, sp.blend);
                    for (lane, p) in pos.iter().enumerate() {
                        let t = (self.time - self.hit[0][lane]) as f32;
                        let Some(anim) = sp.anims[lane].first() else { continue };
                        if t < 0.0 {
                            continue;
                        }
                        if let Some(f) = anim.frame_at(t, sp.framerate, false).filter(|_| t < 0.6) {
                            let a = sp.alpha * settings.note_splash_opacity as f32 / 100.0;
                            sp.atlas.draw_centered(gfx, f, p[0] + sp.offsets[0], p[1] + sp.offsets[1], sp.scale, [1.0, 1.0, 1.0, a]);
                        }
                    }
                    gfx_blend(gfx, prev);
                }
            }
        }
        self.draw_bar(gfx, fonts, skin, settings, down);
        if hl.subtitle && settings.subtitles {
            if let Some(f) = &fonts.vcr {
                let t = "Beep bop skee dah!";
                let w = f.width(gfx, t, 28.0);
                gfx.rect((VIEW_W - w) / 2.0 - 14.0, 540.0, w + 28.0, 44.0, [0.0, 0.0, 0.0, 0.6]);
                f.draw(gfx, t, (VIEW_W - w) / 2.0, 548.0, 28.0, [1.0, 1.0, 1.0, 1.0]);
            }
        }
    }

    /// A hold trail from `near` (at the note) `len` px on, as the note skin draws it.
    #[allow(clippy::too_many_arguments)]
    fn draw_hold(&self, gfx: &mut Gfx, skin: &NoteSkin, lane: usize, cx: f32, near: f32, len: f32, sign: f32, alpha: f32) {
        if len <= 0.0 {
            return;
        }
        let (tw, th) = gfx.texture_size(skin.hold);
        let [b0, b1, c0, c1] = skin.hold_u[lane];
        let [v0, v1, e0, e1] = skin.hold_v[lane];
        let w = tw * (b1 - b0) * skin.hold_scale;
        let end_h = (th * (e1 - e0) * skin.hold_scale).min(len);
        let body = len - end_h;
        let col: Color = [1.0, 1.0, 1.0, alpha];
        let quad = |gfx: &mut Gfx, u: [f32; 2], v: [f32; 2], y0: f32, y1: f32| {
            let (top, bot) = if sign > 0.0 { (y0, y1) } else { (y1, y0) };
            let (va, vb) = if sign > 0.0 { (v[0], v[1]) } else { (v[1], v[0]) };
            gfx.quad_uv(skin.hold, [[u[0], va], [u[1], va], [u[1], vb], [u[0], vb]], [[cx - w / 2.0, top], [cx + w / 2.0, top], [cx + w / 2.0, bot], [cx - w / 2.0, bot]], col);
        };
        if body > 0.0 {
            quad(gfx, [b0, b1], [v0, v1], near, near + sign * body);
        }
        quad(gfx, [c0, c1], [e0, e1], near + sign * body, near + sign * len);
    }

    /// The time bar, health bar, icons, stats line and judgement counter, as
    /// the HUD options set them.
    fn draw_bar(&self, gfx: &mut Gfx, fonts: &Fonts, skin: &NoteSkin, settings: &Settings, down: bool) {
        let _ = skin;
        let (bw, bh) = (593.0, 11.0);
        let bx = (VIEW_W - bw) / 2.0;
        let by = if down { VIEW_H * 0.1 } else { VIEW_H * 0.9 };
        gfx.rect(bx - 4.0, by - 4.0, bw + 8.0, bh + 8.0, [0.0, 0.0, 0.0, 1.0]);
        let health = 0.5 + 0.1 * ((self.time * 0.7).sin() as f32);
        let split = bx + bw * (1.0 - health);
        let color = |i: usize, d: [f32; 3]| if settings.colored_health_bar { self.icons[i].as_ref().map_or(d, |c| c.color) } else { d };
        let (o, p) = (color(1, [1.0, 0.0, 0.0]), color(0, [0.4, 1.0, 0.2]));
        gfx.rect(bx, by, split - bx, bh, [o[0], o[1], o[2], 1.0]);
        gfx.rect(split, by, bx + bw - split, bh, [p[0], p[1], p[2], 1.0]);
        let bop = 1.0 + 0.2 * (1.0 - (self.beat().fract() as f32 * 4.0).min(1.0));
        if let Some(i) = &self.icons[1] {
            let (w, h) = i.size();
            i.draw_scaled(gfx, split - w * bop + 26.0, by + bh / 2.0 - h * bop / 2.0, bop, None);
        }
        if let Some(i) = &self.icons[0] {
            let (_, h) = i.size();
            i.draw_scaled(gfx, split - 26.0, by + bh / 2.0 - h * bop / 2.0, bop, None);
        }
        let Some(f) = &fonts.vcr else { return };
        let text = |gfx: &mut Gfx, t: &str, x: f32, y: f32, size: f32, align: f32| {
            let w = f.width(gfx, t, size);
            f.draw(gfx, t, x - w * align, y, size, [0.0, 0.0, 0.0, 1.0]);
            f.draw(gfx, t, x - w * align - 1.5, y - 1.5, size, [1.0, 1.0, 1.0, 1.0]);
        };
        // The time bar.
        if settings.time_bar != 0 {
            let tw = (VIEW_W * settings.time_bar_length as f32 / 100.0).floor();
            let tx = ((VIEW_W - tw) / 2.0).floor();
            let ty = if down { VIEW_H - 44.0 } else { 19.0 } + 10.0;
            gfx.rect(tx, ty, tw, 19.0, [0.0, 0.0, 0.0, 1.0]);
            gfx.rect(tx + 3.0, ty + 3.0, ((tw - 6.0) * ((self.time / 72.0).fract() as f32)).round(), 13.0, [1.0, 1.0, 1.0, 1.0]);
            let left = 72 - (self.time as i64).rem_euclid(72);
            let label = if settings.time_bar == 1 { format!("{}:{:02}", left / 60, left % 60) } else { "Bopeebo".to_owned() };
            text(gfx, &label, VIEW_W / 2.0, ty - 10.0, 32.0, 0.5);
        }
        // The stats line.
        let line = stats_line(&StatShow::of(settings), &SAMPLE);
        if !line.is_empty() {
            text(gfx, &line, VIEW_W / 2.0, by + 30.0, 20.0, 0.5);
        }
        if settings.judgement_counter {
            let lines = judgement_lines(&SAMPLE);
            let top = (VIEW_H - 20.0 * lines.len() as f32) / 2.0;
            for (i, l) in lines.iter().enumerate() {
                text(gfx, l, 8.0, top + i as f32 * 20.0, 16.0, 0.0);
            }
        }
    }
}

/// Made-up stats for the preview.
const SAMPLE: Stats = Stats { score: 12400, sick: 96, good: 4, bad: 0, shit: 0, missed: 0, combo: 100, nps: 6, botplay: false };

/// What the stats line and judgement counter show.
pub struct Stats {
    pub score: i64,
    pub sick: u32,
    pub good: u32,
    pub bad: u32,
    pub shit: u32,
    pub missed: u32,
    pub combo: u32,
    pub nps: u32,
    pub botplay: bool,
}

impl Stats {
    fn judged(&self) -> u32 {
        self.sick + self.good + self.bad + self.shit + self.missed
    }

    /// Hit percentage: sick 1, good 0.67, bad 0.34, shit 0 of every note
    /// judged (0..=1); `None` before the first.
    pub fn accuracy(&self) -> Option<f64> {
        let n = self.judged();
        (n > 0).then(|| ((self.sick as f64 + self.good as f64 * 0.67 + self.bad as f64 * 0.34) / n as f64).clamp(0.0, 1.0))
    }

    pub fn rating(&self) -> &'static str {
        let Some(a) = self.accuracy() else { return "?" };
        const NAMES: [(&str, f64); 9] = [("You Suck!", 0.2), ("Shit", 0.4), ("Bad", 0.5), ("Bruh", 0.6), ("Meh", 0.69), ("Nice", 0.7), ("Good", 0.8), ("Great", 0.9), ("Sick!", 1.0)];
        NAMES.iter().find(|(_, max)| a < *max).map_or("Perfect!!", |(n, _)| n)
    }

    /// SFC, GFC, FC, SDCB or Clear ("" before the first note).
    pub fn fc(&self) -> &'static str {
        if self.judged() == 0 {
            ""
        } else if self.missed == 0 {
            if self.bad > 0 || self.shit > 0 {
                "FC"
            } else if self.good > 0 {
                "GFC"
            } else {
                "SFC"
            }
        } else if self.missed < 10 {
            "SDCB"
        } else {
            "Clear"
        }
    }
}

/// Which stats the HUD options put under the health bar.
#[derive(Clone, Copy, Debug, Default)]
pub struct StatShow {
    pub score: bool,
    pub misses: bool,
    pub accuracy: bool,
    pub rating: bool,
    pub fc: bool,
    pub combo: bool,
    pub nps: bool,
    pub judgements: bool,
}

impl StatShow {
    pub fn of(s: &Settings) -> Self {
        Self {
            score: s.hud_score,
            misses: s.hud_misses,
            accuracy: s.hud_accuracy,
            rating: s.hud_rating,
            fc: s.hud_fc,
            combo: s.hud_combo,
            nps: s.hud_nps,
            judgements: s.judgement_counter,
        }
    }
}

/// The stats line under the health bar: the parts the HUD options turn on,
/// joined with " | " ("" with none on).
pub fn stats_line(s: &StatShow, st: &Stats) -> String {
    let mut parts = Vec::new();
    if s.score {
        parts.push(if st.botplay { "Bot Play".to_owned() } else { format!("Score: {}", thousands(st.score)) });
    }
    if s.misses {
        parts.push(format!("Misses: {}", st.missed));
    }
    if s.accuracy {
        parts.push(format!("Accuracy: {}", st.accuracy().map_or("?".to_owned(), |a| format!("{:.2}%", (a * 10000.0).floor() / 100.0))));
    }
    if s.rating {
        parts.push(st.rating().to_owned());
    }
    if s.fc && !st.fc().is_empty() {
        parts.push(st.fc().to_owned());
    }
    if s.combo {
        parts.push(format!("Combo: {}", st.combo));
    }
    if s.nps {
        parts.push(format!("NPS: {}", st.nps));
    }
    parts.join(" | ")
}

/// The judgement counter's lines.
pub fn judgement_lines(st: &Stats) -> [String; 5] {
    [format!("Sick: {}", st.sick), format!("Good: {}", st.good), format!("Bad: {}", st.bad), format!("Shit: {}", st.shit), format!("Misses: {}", st.missed)]
}

fn thousands(n: i64) -> String {
    let d = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

fn gfx_blend(gfx: &mut Gfx, b: crate::gfx::Blend) -> crate::gfx::Blend {
    let prev = gfx.blend();
    gfx.set_blend(b);
    prev
}

/// Clip what's drawn next to `r` (screen coordinates).
pub fn clip_begin(gfx: &mut Gfx, r: [f32; 4]) {
    gfx.mask(MaskOp::Begin);
    gfx.rect(r[0], r[1], r[2], r[3], [1.0; 4]);
    gfx.mask(MaskOp::Content);
}

pub fn clip_end(gfx: &mut Gfx, r: [f32; 4]) {
    gfx.mask(MaskOp::End);
    gfx.rect(r[0], r[1], r[2], r[3], [1.0; 4]);
    gfx.mask(MaskOp::Done);
}

/// The transform that draws the 1280 × 720 screen into `r`.
pub fn fit(r: [f32; 4]) -> Affine {
    let k = r[2] / VIEW_W;
    Affine::translate(r[0], r[1]).then(&Affine::scale(k, r[3] / VIEW_H))
}
