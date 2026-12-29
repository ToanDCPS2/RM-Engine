//! Port of `NoteStyle`: the per-song note skin (`data/notestyles/<id>.json`,
//! e.g. `funkin` or Week 6's `pixel`), with its `fallback` chain.

use std::sync::Arc;

use serde_json::Value;

use crate::assets::Assets;
use crate::audio::Pcm;
use crate::gfx::atlas::{Anim, Atlas};
use crate::gfx::{Gfx, TexId};

/// A note style's JSON and its fallback style.
struct Style {
    assets: Value,
    fallback: Option<Box<Style>>,
}

impl Style {
    fn load(a: &Assets, id: &str, depth: u32) -> Option<Self> {
        let p = a.root().join("skins").join(id).join("skin.json");
        let v: Value = serde_json::from_str(&funkin_core::vfs::read_to_string(&p).ok()?).ok()?;
        let fallback = v
            .get("fallback")
            .and_then(|f| f.as_str())
            .filter(|f| *f != id && depth < 8)
            .and_then(|f| Style::load(a, f, depth + 1))
            .map(Box::new);
        Some(Self { assets: v.get("assets").cloned().unwrap_or(Value::Null), fallback })
    }

    /// This style's own `assets.<key>.<path...>` (JSON null counts as missing).
    fn own(&self, key: &str, path: &[&str]) -> Option<&Value> {
        let mut v = self.assets.get(key)?;
        for p in path {
            v = v.get(p)?;
        }
        (!v.is_null()).then_some(v)
    }

    /// `own ?? fallback?.get(...)`, as most `NoteStyle` getters do.
    fn get(&self, key: &str, path: &[&str]) -> Option<&Value> {
        self.own(key, path).or_else(|| self.fallback.as_ref()?.get(key, path))
    }

    fn str(&self, key: &str, path: &[&str]) -> Option<&str> {
        self.get(key, path)?.as_str()
    }

    fn scale(&self, key: &str) -> f32 {
        self.get(key, &["scale"]).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32
    }

    fn offsets(&self, key: &str) -> [f32; 2] {
        match self.get(key, &["offsets"]).and_then(|v| v.as_array()) {
            Some(o) if o.len() == 2 => [o[0].as_f64().unwrap_or(0.0) as f32, o[1].as_f64().unwrap_or(0.0) as f32],
            _ => [0.0, 0.0],
        }
    }

    /// `isPixel` is read from the style itself only (`_data.assets.x?.isPixel ?? false`).
    fn is_pixel(&self, key: &str) -> bool {
        self.own(key, &["isPixel"]).and_then(|v| v.as_bool()).unwrap_or(false)
    }

    /// The asset path of an element: this style's own entry, else the fallback's.
    fn asset_path(&self, key: &str) -> Option<&str> {
        self.str(key, &["assetPath"]).filter(|s| !s.is_empty())
    }

    /// `getHoldCoverDirectionAssetPath`: the direction's path, then this
    /// style's root path, then the fallback's resolution.
    fn cover_path(&self, dir: &str) -> Option<&str> {
        self.own("holdNoteCover", &["data", dir, "assetPath"])
            .and_then(|v| v.as_str())
            .or_else(|| self.own("holdNoteCover", &["assetPath"]).and_then(|v| v.as_str()))
            .filter(|s| !s.is_empty())
            .or_else(|| self.fallback.as_ref()?.cover_path(dir))
    }
}

pub const DIRS: [&str; 4] = ["left", "down", "up", "right"];
const COLORS: [&str; 4] = ["Purple", "Blue", "Green", "Red"];

/// Graphics and sounds for one note style. Loaded once per style and reused.
pub struct NoteSkin {
    pub id: String,
    pub notes: Atlas,
    pub note_frames: [usize; 4],
    pub note_scale: f32,
    pub strum: Atlas,
    pub statics: [Anim; 4],
    pub presses: [Anim; 4],
    pub confirms: [Anim; 4],
    pub strum_scale: f32,
    pub strum_off: [f32; 2],
    /// The receptor hitbox: the atlas's first frame, scaled.
    pub strum_size: (f32, f32),
    /// The arrow itself in that hitbox, for Psych songs ([`receptor_box`]).
    pub strum_art: (f32, f32),
    pub hold: TexId,
    /// Per direction, where its hold's body and end are across `hold`
    /// (0..1: body left, right, end left, right) and down it (body top,
    /// bottom, end top, bottom). V-Slice's graphic has a column each, full height.
    pub hold_u: [[f32; 4]; 4],
    pub hold_v: [[f32; 4]; 4],
    /// Psych's holds (`holdNote.sparrow`): the body is stretched to the
    /// trail's length and the end drawn at its own height, where V-Slice
    /// tiles the body.
    pub hold_stretch: bool,
    pub hold_scale: f32,
    pub hold_off: [f32; 2],
    pub hold_pixel: bool,
    pub ratings: [TexId; 4],
    pub rating_sizes: [(f32, f32); 4],
    pub rating_scale: f32,
    /// `getJudgementSpriteOffsets` per rating (sick, good, bad, shit).
    pub rating_off: [[f32; 2]; 4],
    /// `getComboNumSpriteOffsets` per digit.
    pub digit_off: [[f32; 2]; 10],
    pub digits: [TexId; 10],
    pub digit_scale: f32,
    /// Popups fade in two steps (`EaseUtil.stepped(2)`).
    pub popup_pixel: bool,
    pub health_bar: TexId,
    pub countdown: [Option<TexId>; 3],
    pub countdown_scale: f32,
    /// `getCountdownSpriteOffsets` for ready, set, go.
    pub countdown_off: [[f32; 2]; 3],
    /// The countdown fades in eight steps instead of `cubeInOut`.
    pub countdown_pixel: bool,
    pub countdown_sfx: [Option<Arc<Pcm>>; 4],
    pub miss_sfx: Vec<Arc<Pcm>>,
    /// Hold covers per lane: atlas and (start, hold, end) animations.
    pub covers: Vec<(Atlas, [Anim; 3])>,
    pub cover_scale: f32,
    pub cover_off: [f32; 2],
    /// `NoteSplash` graphics, when the style enables them.
    pub splash: Option<SplashSkin>,
}

/// A note style's `noteSplash` (`NoteStyle.buildSplashSprite`).
pub struct SplashSkin {
    pub atlas: Atlas,
    /// Each lane's variants (`splashLEFT1`, `splashLEFT2`, ...).
    pub anims: [Vec<Anim>; 4],
    pub scale: f32,
    pub alpha: f32,
    pub offsets: [f32; 2],
    /// Each variant's `corner`: its picture's top left from the middle of the
    /// arrow (converted Psych splashes). Without it, V-Slice's placement.
    pub corners: [Vec<Option<[f32; 2]>>; 4],
    pub framerate: f32,
    pub variance: i32,
    pub blend: crate::gfx::Blend,
}

/// How big a receptor's arrow is, scaled. V-Slice's sheets leave room for the
/// glow around it; Psych's are cut to the arrow, whose hitbox is `size`.
fn arrow_size(style: &Style, frames: &[crate::gfx::atlas::Frame], size: (f32, f32)) -> (f32, f32) {
    if style.own("holdNote", &["sparrow"]).and_then(|v| v.as_bool()).unwrap_or(false) {
        return size;
    }
    let prefix = style.str("noteStrumline", &["data", "downStatic", "prefix"]).unwrap_or("\u{0}");
    let scale = style.scale("noteStrumline");
    frames.iter().find(|f| f.name.starts_with(prefix)).map_or(size, |f| (f.w * scale, f.h * scale))
}

/// Whether note style `id` is pixel art.
pub fn is_pixel_style(a: &Assets, id: &str) -> bool {
    Style::load(a, id, 0).is_some_and(|s| s.is_pixel("holdNote") || s.is_pixel("note"))
}

/// Note style `id`'s receptors without loading its pictures: offsets,
/// hitbox, arrow size and note / receptor scale.
pub fn receptor_box(a: &Assets, id: &str) -> Option<([f32; 2], (f32, f32), (f32, f32), [f32; 2])> {
    let style = Style::load(a, id, 0).or_else(|| Style::load(a, "funkin", 0))?;
    let xml = a.image_path(style.asset_path("noteStrumline")?).with_extension("xml");
    let frames = crate::gfx::atlas::parse_sparrow(&funkin_core::vfs::read_to_string(&xml).ok()?);
    let scale = style.scale("noteStrumline");
    let size = frames.first().map(|f| (f.frame_w * scale, f.frame_h * scale))?;
    Some((style.offsets("noteStrumline"), size, arrow_size(&style, &frames, size), [scale, style.scale("note")]))
}

impl NoteSkin {
    /// A receptor centred on `(cx, cy)`: `state` 0 static, 1 pressed, 2 confirm (`t` seconds in).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_receptor(&self, gfx: &mut Gfx, lane: usize, state: u8, t: f32, cx: f32, cy: f32, alpha: f32) {
        let (anim, t) = match state {
            0 => (&self.statics[lane], 0.0),
            1 => (&self.presses[lane], 0.0),
            _ => (&self.confirms[lane], t),
        };
        if let Some(f) = anim.frame_at(t, 24.0, false) {
            self.strum.draw_centered(gfx, f, cx, cy, self.strum_scale, [1.0, 1.0, 1.0, alpha]);
        }
    }

    /// A note centred on `(cx, cy)`.
    pub fn draw_note(&self, gfx: &mut Gfx, lane: usize, cx: f32, cy: f32, alpha: f32) {
        self.notes.draw_centered(gfx, self.note_frames[lane], cx, cy, self.note_scale, [1.0, 1.0, 1.0, alpha]);
    }

    /// Load note style `id` (falling back to `funkin` if it doesn't exist).
    pub fn load(gfx: &mut Gfx, a: &Assets, id: &str) -> Result<Self, String> {
        let (id, style) = match Style::load(a, id, 0) {
            Some(s) => (id.to_owned(), s),
            None => {
                log::warn!("note style {id} not found; using funkin");
                ("funkin".to_owned(), Style::load(a, "funkin", 0).ok_or("note style funkin not found")?)
            }
        };
        let atlas = |gfx: &mut Gfx, key: &str| -> Result<Atlas, String> {
            let path = style.asset_path(key).ok_or_else(|| format!("note style {id}: no {key}"))?;
            a.atlas_filtered(gfx, path, !style.is_pixel(key))
        };
        let tex = |gfx: &mut Gfx, key: &str| -> Option<TexId> {
            let path = style.asset_path(key)?;
            a.texture_filtered(gfx, path, !style.is_pixel(key)).map_err(|e| log::warn!("{e}")).ok()
        };

        // Notes. A sheet drawn for Psych's RGB shader (`note.rgb`, the
        // palette per direction) is coloured as it loads.
        let palette = style.own("note", &["rgb"]).and_then(parse_palette);
        let rgb_atlas = |gfx: &mut Gfx, key: &str, pal: [[u32; 3]; 4]| -> Result<Atlas, String> {
            let path = style.asset_path(key).ok_or_else(|| format!("note style {id}: no {key}"))?;
            rgb_sheet(gfx, a, path, pal)
        };
        let notes = match palette {
            Some(pal) => rgb_atlas(gfx, "note", pal)?,
            None => atlas(gfx, "note")?,
        };
        let same_sheet = |key: &str| style.asset_path(key) == style.asset_path("note");
        let note_scale = style.scale("note");
        let note_frames = DIRS.map(|d| {
            let prefix = style.str("note", &["data", d, "prefix"]).unwrap_or("");
            notes.prefix(prefix).frames.first().copied().unwrap_or(0)
        });

        // Receptors.
        let strum = match palette {
            Some(_) if same_sheet("noteStrumline") => Atlas { texture: notes.texture, frames: notes.frames.clone() },
            Some(pal) => rgb_atlas(gfx, "noteStrumline", pal)?,
            None => atlas(gfx, "noteStrumline")?,
        };
        let strum_scale = style.scale("noteStrumline");
        let anim = |d: &str, kind: &str| strum.prefix(style.str("noteStrumline", &["data", &format!("{d}{kind}"), "prefix"]).unwrap_or("\u{0}"));
        let statics = DIRS.map(|d| anim(d, "Static"));
        let presses = DIRS.map(|d| anim(d, "Press"));
        let confirms = DIRS.map(|d| anim(d, "Confirm"));
        let strum_size = strum.frames.first().map(|f| (f.frame_w * strum_scale, f.frame_h * strum_scale)).unwrap_or((0.0, 0.0));

        let strum_art = arrow_size(&style, &strum.frames, strum_size);

        // Hold trails: V-Slice's graphic (a body and an end column per
        // direction), or a Psych sheet's `purple hold piece` / `purple hold end`
        // frames (`holdNote.sparrow`, the frame names in `data.<dir>.piece / end`).
        let sparrow_hold = style.own("holdNote", &["sparrow"]).and_then(|v| v.as_bool()).unwrap_or(false);
        let note_h = notes.frames.get(note_frames[0]).map_or(0.0, |f| f.frame_h * note_scale);
        let (hold, hold_u, hold_v, hold_off) = if sparrow_hold {
            let sheet = match palette {
                Some(_) if same_sheet("holdNote") => Atlas { texture: notes.texture, frames: notes.frames.clone() },
                Some(pal) => rgb_atlas(gfx, "holdNote", pal)?,
                None => atlas(gfx, "holdNote")?,
            };
            let (tw, th) = gfx.texture_size(sheet.texture);
            let mut u = [[0.0; 4]; 4];
            let mut v = [[0.0; 4]; 4];
            for (i, d) in DIRS.iter().enumerate() {
                let frame = |part: &str| {
                    let name = style.str("holdNote", &["data", d, part]).unwrap_or("\u{0}");
                    sheet.prefix(name).frames.first().map(|&f| &sheet.frames[f]).ok_or_else(|| format!("note style {id}: no {d} hold {part} ({name})"))
                };
                let (p, e) = (frame("piece")?, frame("end")?);
                if p.rotated || e.rotated {
                    log::warn!("note style {id}: {d} hold frames are rotated in the sheet; they'll look wrong");
                }
                u[i] = [p.x / tw, (p.x + p.w) / tw, e.x / tw, (e.x + e.w) / tw];
                // Sampled half a texel inside each frame, so smoothing doesn't
                // pull in the sheet's empty space where the body meets the end
                // (a dark seam); the body also drops its soft last row, as
                // Psych's pieces overlap it.
                let soft = if p.h > 4.0 { 1.5 } else { 0.5 };
                v[i] = [(p.y + 0.5) / th, (p.y + p.h - soft) / th, (e.y + 0.5) / th, (e.y + e.h) / th];
            }
            // Psych centres a hold on its note and starts it at the note's middle.
            (sheet.texture, u, v, [NOTE_NUDGE, STRUMLINE_SIZE / 2.0 - note_h / 2.0])
        } else {
            let hold = tex(gfx, "holdNote").ok_or_else(|| format!("note style {id}: no hold note graphic"))?;
            let u = std::array::from_fn(|l| {
                let c = l as f32 * 0.25;
                [c, c + 0.125, c + 0.125, c + 0.25]
            });
            (hold, u, [[0.0, 1.0, 0.0, 1.0]; 4], style.offsets("holdNote"))
        };

        // Hold covers.
        let mut covers = Vec::new();
        let covers_on = style.get("holdNoteCover", &["data", "enabled"]).and_then(|v| v.as_bool()).unwrap_or(false);
        if covers_on {
            let smooth = !style.is_pixel("holdNoteCover");
            for (d, color) in DIRS.iter().zip(COLORS) {
                let Some(path) = style.cover_path(d) else { break };
                let prefix = |part: &str, default: String| {
                    style.str("holdNoteCover", &["data", d, part, "prefix"]).map(str::to_owned).unwrap_or(default)
                };
                match a.atlas_filtered(gfx, path, smooth) {
                    Ok(at) => {
                        let anims = [
                            at.prefix(&prefix("start", format!("holdCoverStart{color}"))),
                            at.prefix(&prefix("hold", format!("holdCover{color}"))),
                            at.prefix(&prefix("end", format!("holdCoverEnd{color}"))),
                        ];
                        covers.push((at, anims));
                    }
                    Err(e) => log::warn!("hold cover: {e}"),
                }
            }
            if covers.len() != 4 {
                covers.clear();
            }
        }

        // Note splashes.
        let splash = (|| {
            use crate::gfx::Blend;
            if !style.get("noteSplash", &["data", "enabled"]).and_then(|v| v.as_bool()).unwrap_or(false) {
                return None;
            }
            let path = style.asset_path("noteSplash")?;
            // `rgb`: drawn for Psych's RGB shader, coloured as it loads.
            let loaded = match style.own("noteSplash", &["rgb"]).and_then(parse_palette) {
                Some(pal) => rgb_sheet(gfx, a, path, pal),
                None => a.atlas_filtered(gfx, path, !style.is_pixel("noteSplash")),
            };
            let atlas = match loaded {
                Ok(at) => at,
                Err(e) => {
                    log::warn!("note splash: {e}");
                    return None;
                }
            };
            let anims = ["leftSplashes", "downSplashes", "upSplashes", "rightSplashes"].map(|k| {
                style
                    .get("noteSplash", &["data", k])
                    .and_then(|v| v.as_array())
                    .map(|v| {
                        v.iter()
                            .filter_map(|e| e.get("prefix")?.as_str())
                            .map(|p| atlas.prefix(p))
                            .filter(|an| !an.frames.is_empty())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            });
            let corners = ["leftSplashes", "downSplashes", "upSplashes", "rightSplashes"].map(|k| {
                let list = style.get("noteSplash", &["data", k]).and_then(|v| v.as_array());
                list.into_iter().flatten().map(|e| Some([e.get("corner")?.get(0)?.as_f64()? as f32, e.get("corner")?.get(1)?.as_f64()? as f32])).collect::<Vec<_>>()
            });
            if anims.iter().any(|v| v.is_empty()) {
                log::warn!("note style {id}: note splash animations missing in {path}");
                return None;
            }
            log::debug!("note style {id}: splashes {:?}", anims.each_ref().map(|v| v.len()));
            let num = |k: &str, d: f64| style.get("noteSplash", &["data", k]).and_then(|v| v.as_f64()).unwrap_or(d);
            let blend = match style.str("noteSplash", &["data", "blendMode"]).unwrap_or("normal") {
                "add" => Blend::Add,
                "multiply" => Blend::Multiply,
                "screen" => Blend::Screen,
                _ => Blend::Normal,
            };
            Some(SplashSkin {
                anims,
                corners,
                scale: style.scale("noteSplash"),
                alpha: style.get("noteSplash", &["alpha"]).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                offsets: style.offsets("noteSplash"),
                framerate: num("framerateDefault", 24.0) as f32,
                variance: num("framerateVariance", 2.0) as i32,
                blend,
                atlas,
            })
        })();

        // Popups.
        let judgement = |gfx: &mut Gfx, n: &str| tex(gfx, &format!("judgement{n}")).ok_or_else(|| format!("note style {id}: no {n} graphic"));
        let ratings = [judgement(gfx, "Sick")?, judgement(gfx, "Good")?, judgement(gfx, "Bad")?, judgement(gfx, "Shit")?];
        let rating_sizes = ratings.map(|t| gfx.texture_size(t));
        let mut digits = [ratings[0]; 10];
        for (i, d) in digits.iter_mut().enumerate() {
            *d = tex(gfx, &format!("comboNumber{i}")).ok_or_else(|| format!("note style {id}: no combo number {i}"))?;
        }

        // Countdown.
        let steps = ["countdownThree", "countdownTwo", "countdownOne", "countdownGo"];
        let countdown = [tex(gfx, steps[1]), tex(gfx, steps[2]), tex(gfx, steps[3])];
        let countdown_sfx = steps.map(|k| style.str(k, &["data", "audioPath"]).and_then(|p| a.sound(p)));

        Ok(Self {
            note_scale,
            note_frames,
            statics,
            presses,
            confirms,
            strum_scale,
            strum_off: style.offsets("noteStrumline"),
            strum_size,
            strum_art,
            hold,
            hold_u,
            hold_v,
            hold_stretch: sparrow_hold,
            hold_scale: style.scale("holdNote"),
            hold_off,
            hold_pixel: style.is_pixel("holdNote"),
            ratings,
            rating_sizes,
            rating_scale: style.scale("judgementSick"),
            rating_off: ["judgementSick", "judgementGood", "judgementBad", "judgementShit"].map(|k| style.offsets(k)),
            digit_off: std::array::from_fn(|i| style.offsets(&format!("comboNumber{i}"))),
            digits,
            digit_scale: style.scale("comboNumber0"),
            popup_pixel: style.is_pixel("judgementSick"),
            health_bar: a.texture(gfx, "shared:healthBar")?,
            countdown,
            countdown_scale: style.scale("countdownGo"),
            countdown_off: [steps[1], steps[2], steps[3]].map(|k| style.offsets(k)),
            countdown_pixel: style.is_pixel("countdownGo"),
            countdown_sfx,
            miss_sfx: (1..=3).filter_map(|i| a.sound(&format!("shared:missnote{i}"))).collect(),
            covers,
            cover_scale: style.scale("holdNoteCover"),
            cover_off: style.offsets("holdNoteCover"),
            splash,
            notes,
            strum,
            id,
        })
    }
}

/// Where V-Slice's strumline puts notes (see `play.rs`).
const STRUMLINE_SIZE: f32 = 104.0;
const NOTE_NUDGE: f32 = 2.0;

/// `note.rgb`: four directions' (body, highlight, outline) colours, `0xRRGGBB`.
fn parse_palette(v: &Value) -> Option<[[u32; 3]; 4]> {
    let rows = v.as_array().filter(|r| r.len() == 4)?;
    let mut out = [[0u32; 3]; 4];
    for (o, r) in out.iter_mut().zip(rows) {
        let r = r.as_array().filter(|r| r.len() == 3)?;
        for (c, x) in o.iter_mut().zip(r) {
            *c = x.as_u64()? as u32;
        }
    }
    Some(out)
}

/// A Sparrow sheet drawn for Psych's RGB shader, coloured with `pal`
/// (see [`crate::skin_convert::recolour_sheet`]).
fn rgb_sheet(gfx: &mut Gfx, a: &Assets, path: &str, pal: [[u32; 3]; 4]) -> Result<Atlas, String> {
    let png = a.image_path(path);
    let bytes = funkin_core::vfs::read(&png).map_err(|e| format!("{}: {e}", png.display()))?;
    let xml_path = png.with_extension("xml");
    let xml = funkin_core::vfs::read_to_string(&xml_path).map_err(|e| format!("{}: {e}", xml_path.display()))?;
    let img = image::load_from_memory(&bytes).map_err(|e| format!("{}: {e}", png.display()))?.to_rgba8();
    let (img, xml) = crate::skin_convert::recolour_sheet(img, &xml, pal);
    let (w, h) = img.dimensions();
    let texture = gfx.upload_rgba(w, h, &img);
    Ok(Atlas { texture, frames: crate::gfx::atlas::parse_sparrow(&xml) })
}

/// Psych Engine's Hurt Note head art: its RGB-coded note sheet
/// (`psych/images/noteSkins/NOTE_assets`, from the game-files download)
/// through its `RGBPalette` shader with the Hurt Note's colours, and each
/// direction's frame (left, down, up, right). `None` without the sheet.
pub fn psych_hurt_notes(gfx: &mut Gfx, assets: &Assets) -> Option<(Atlas, [usize; 4])> {
    let png = assets.image_path("psych:noteSkins/NOTE_assets");
    let bytes = funkin_core::vfs::read(&png).ok()?;
    let xml = funkin_core::vfs::read_to_string(&png.with_extension("xml")).ok()?;
    let mut img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    // Note.hx, 'Hurt Note': rgbShader r / g / b.
    let pal = [[0x10, 0x10, 0x10], [0xFF, 0x00, 0x00], [0x99, 0x00, 0x22]].map(|c: [u8; 3]| c.map(|v| v as f32 / 255.0));
    recolor_rgb(&mut img, pal);
    let (w, h) = img.dimensions();
    let texture = gfx.upload_rgba(w, h, &img);
    let frames = crate::gfx::atlas::parse_sparrow(&xml);
    let atlas = Atlas { texture, frames };
    let pick = |name: &str| atlas.frames.iter().position(|f| f.name.starts_with(name));
    let dirs = [pick("purple0")?, pick("blue0")?, pick("green0")?, pick("red0")?];
    Some((atlas, dirs))
}

/// Psych's RGB-coded note sheet as it is, for Quant Notes (recoloured as drawn).
pub fn psych_rgb_notes(gfx: &mut Gfx, assets: &Assets) -> Option<(Atlas, [usize; 4])> {
    let png = assets.image_path("psych:noteSkins/NOTE_assets");
    let bytes = funkin_core::vfs::read(&png).ok()?;
    let xml = funkin_core::vfs::read_to_string(&png.with_extension("xml")).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let texture = gfx.upload_rgba(w, h, &img);
    let atlas = Atlas { texture, frames: crate::gfx::atlas::parse_sparrow(&xml) };
    let pick = |name: &str| atlas.frames.iter().position(|f| f.name.starts_with(name));
    let dirs = [pick("purple0")?, pick("blue0")?, pick("green0")?, pick("red0")?];
    Some((atlas, dirs))
}

/// Nightmare Vision's quants (`NoteUtil.quants`): notes per measure.
const QUANTS: [f64; 11] = [4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 48.0, 64.0, 96.0, 192.0];

/// Nightmare Vision's `NoteUtil.getQuant`: the note's row (48 per beat, 192
/// per measure) and the first quant it falls on. `_beat_ms` is unused.
pub fn quant_of(beat: f64, _beat_ms: f64) -> usize {
    let row = (beat * 48.0).round();
    for (i, q) in QUANTS.iter().enumerate() {
        if row.rem_euclid(192.0 / q) == 0.0 {
            return i;
        }
    }
    QUANTS.len() - 1
}

/// Nightmare Vision's `quantDefaultColors`, per quant: body, highlight, outline.
const QUANT_COLOURS: [[u32; 3]; 11] = [
    [0xE51919, 0xFFFFFF, 0x5B0A30],
    [0x193BE5, 0xFFFFFF, 0x0A3B5B],
    [0xA119E5, 0xFFFFFF, 0x1D0A5B],
    [0x26D93E, 0xFFFFFF, 0x24560F],
    [0x0000B2, 0xFFFFFF, 0x002247],
    [0xA119E5, 0xFFFFFF, 0x1D0A5B],
    [0xE5C319, 0xFFFFFF, 0x5B2A0A],
    [0xA119E5, 0xFFFFFF, 0x1D0A5B],
    [0x13ECA4, 0xFFFFFF, 0x085D18],
    [0x3A3A6C, 0xFFFFFF, 0x17202B],
    [0x3A3A6C, 0xFFFFFF, 0x17202B],
];

fn rgb(c: u32) -> [f32; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8].map(|v| v as f32 / 255.0)
}

/// A quant's body colour (hold trails are tinted with it).
pub fn quant_colour(q: usize) -> [f32; 3] {
    rgb(QUANT_COLOURS[q.min(QUANT_COLOURS.len() - 1)][0])
}

/// A quant's three `RGBPalette` colours.
pub fn quant_palette(q: usize) -> [[f32; 3]; 3] {
    QUANT_COLOURS[q.min(QUANT_COLOURS.len() - 1)].map(rgb)
}

#[cfg(test)]
mod quant_tests {
    #[test]
    fn rows_pick_the_coarsest_quant() {
        assert_eq!(super::quant_of(3.0, 500.0), 0); // 4th
        assert_eq!(super::quant_of(2.5, 500.0), 1); // 8th
        assert_eq!(super::quant_of(1.0 / 3.0, 500.0), 2); // 12th
        assert_eq!(super::quant_of(0.25, 500.0), 3); // 16th
        // As in Nightmare Vision, a 20th's row (9.6) rounds off it: never 20th.
        assert_ne!(super::quant_of(0.2, 500.0), 4);
        assert_eq!(super::quant_of(0.125, 500.0), 6); // 32nd
    }
}

/// Psych's `RGBPalette` shader: each pixel's red, green and blue channels
/// weigh the palette's three colours (`min(r*R + g*G + b*B, 1)`), alpha kept.
fn recolor_rgb(img: &mut image::RgbaImage, pal: [[f32; 3]; 3]) {
    for p in img.pixels_mut() {
        let [r, g, b, _] = p.0.map(|v| v as f32 / 255.0);
        for c in 0..3 {
            let v = (r * pal[0][c] + g * pal[1][c] + b * pal[2][c]).min(1.0);
            p.0[c] = (v * 255.0).round() as u8;
        }
    }
}

#[cfg(test)]
mod hurt_tests {
    #[test]
    fn palette_weighs_channels() {
        let mut img = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 200]));
        super::recolor_rgb(&mut img, [[0.1, 0.1, 0.1], [1.0, 0.0, 0.0], [0.6, 0.0, 0.13]]);
        assert_eq!(img.get_pixel(0, 0).0, [26, 26, 26, 200]);
        let mut img = image::RgbaImage::from_pixel(1, 1, image::Rgba([0, 255, 255, 255]));
        super::recolor_rgb(&mut img, [[0.1, 0.1, 0.1], [1.0, 0.0, 0.0], [0.6, 0.0, 0.13]]);
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 33, 255]);
    }
}
