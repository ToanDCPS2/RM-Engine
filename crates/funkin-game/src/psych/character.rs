//! Psych `characters/<id>.json` → V-Slice `data/characters/<id>.json`.

use std::collections::HashMap;

use serde_json::{json, Value};

use super::{num, text, Ctx, Role, SLOT_SHIFT};
use crate::gfx::atlas::{parse_packer, parse_sparrow, Frame};

/// What songs need to know about a converted character.
#[derive(Debug, Clone)]
pub struct Converted {
    /// `vocals_file`: `Voices-<this>.ogg`.
    pub vocals_file: Option<String>,
    pub health_icon: String,
}

impl Converted {
    pub fn read(j: &Value) -> Converted {
        Converted {
            vocals_file: j.get("vocals_file").map(text).filter(|v| !v.trim().is_empty()),
            health_icon: j.get("healthicon").map(text).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "face".into()),
        }
    }
}

/// An image's frames, from its Sparrow `.xml` or packer `.txt`.
pub struct Sheet {
    pub frames: Vec<Frame>,
    pub packer: bool,
}

pub fn sheet(ctx: &Ctx, key: &str, library: Option<&str>) -> Option<Sheet> {
    if let Some(p) = ctx.any_image(key, "xml", library) {
        let text = funkin_core::vfs::read_to_string(&p).ok()?;
        return Some(Sheet { frames: parse_sparrow(&text), packer: false });
    }
    let p = ctx.any_image(key, "txt", library)?;
    let text = funkin_core::vfs::read_to_string(&p).ok()?;
    Some(Sheet { frames: parse_packer(&text), packer: true })
}

/// The number after `prefix` in a frame name (`idle0003` → 3).
fn suffix_num(name: &str, prefix: &str) -> Option<u32> {
    let rest = name.strip_prefix(prefix)?;
    let digits: String = rest.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse().ok()
}

/// The first frame an animation shows (`addByPrefix` sorts by the number
/// at the end; `addByIndices` starts at `indices[0]`).
pub fn first_frame<'a>(frames: &'a [Frame], prefix: &str, indices: &[i32]) -> Option<&'a Frame> {
    let mut matching: Vec<&Frame> = frames.iter().filter(|f| f.name.starts_with(prefix)).collect();
    if let Some(&i) = indices.first() {
        return matching.iter().copied().find(|f| suffix_num(&f.name, prefix) == Some(i.max(0) as u32)).or(matching.first().copied());
    }
    matching.sort_by_key(|f| suffix_num(&f.name, prefix).unwrap_or(0));
    matching.first().copied()
}

pub fn indices(v: Option<&Value>) -> Vec<i32> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(num).map(|n| n as i32).collect(),
        Some(Value::String(s)) => s.split(',').filter_map(|p| p.trim().parse().ok()).collect(),
        _ => vec![],
    }
}

pub fn pair(v: Option<&Value>, default: [f64; 2]) -> [f64; 2] {
    match v.and_then(Value::as_array) {
        Some(a) => [a.first().and_then(num).unwrap_or(default[0]), a.get(1).and_then(num).unwrap_or(default[1])],
        None => default,
    }
}

/// One pose of a Psych sheet whose art the base game has as an Adobe Animate
/// atlas: the same drawings, frame for frame.
#[derive(Clone, serde::Deserialize)]
struct Pose {
    /// The sheet's frame name, without its number.
    #[serde(rename = "sheet")]
    prefix: String,
    /// The atlas (a root path in the converted base game) and its label.
    atlas: String,
    label: String,
    /// The sheet's frame size, and where the atlas's own origin is in it.
    size: [f64; 2],
    origin: [f64; 2],
}

/// A Psych sheet: the size of its first frame, and its poses.
#[derive(serde::Deserialize)]
struct Drawn {
    frame: [f64; 2],
    poses: Vec<Pose>,
}

/// Where a pose stands in Psych: its `offsets`, and for a redrawn sheet its
/// frame's size and the atlas's origin in it.
#[derive(serde::Deserialize)]
struct Stand {
    offset: [f64; 2],
    size: Option<[f64; 2]>,
    origin: Option<[f64; 2]>,
}

/// One of Psych's own characters, as its file and its sheet place it.
#[derive(serde::Deserialize)]
struct Stance {
    frame: [f64; 2],
    position: [f64; 2],
    camera: [f64; 2],
    scale: f64,
    poses: HashMap<String, Stand>,
}

#[derive(serde::Deserialize)]
struct Stances {
    sheets: HashMap<String, Drawn>,
    characters: HashMap<String, Stance>,
}

/// Psych's own sheets and characters, against the base game's art (each pose
/// laid over the sheet's drawing, to the pixel).
fn stances() -> &'static Stances {
    static S: std::sync::OnceLock<Stances> = std::sync::OnceLock::new();
    S.get_or_init(|| serde_json::from_str(include_str!("stance.json")).expect("stance.json"))
}

/// How one of the game's own characters stands in Psych.
pub struct Stood {
    /// Corner of Psych's box from the feet, and its size.
    pub hitbox: [f64; 4],
    /// Its camera point from the middle of its box here.
    pub camera: [f64; 2],
    /// Each animation's offsets.
    pub offsets: Vec<(String, [f64; 2])>,
}

/// Built-in character `id` standing as in Psych. `size` is its box here,
/// unscaled; `anims` its animations: name, offsets, and an atlas's bounds.
pub fn stand(id: &str, role: Role, scale: f64, size: [f64; 2], flipped: bool, anims: &[(String, [f64; 2], Option<[f64; 4]>)]) -> Option<Stood> {
    let c = stances().characters.get(id).filter(|c| (c.scale - scale).abs() < 0.01)?;
    let (s, k, pos) = (scale, SLOT_SHIFT[role as usize], c.position);
    let at = |name: &str, bounds: Option<[f64; 4]>| {
        let p = c.poses.get(name).or_else(|| c.poses.get(name.strip_suffix("-hold")?))?;
        let mut o = [
            (p.offset[0] - pos[0] - c.frame[0] * (1.0 - s) / 2.0 - size[0] * s / 2.0 + k[0]) / s,
            (p.offset[1] - pos[1] - c.frame[1] * (1.0 - s) / 2.0 - size[1] * s + k[1]) / s,
        ];
        if let (Some(b), Some(frame), Some(origin)) = (bounds, p.size, p.origin) {
            let x = b[0] + origin[0];
            o[0] -= if flipped { frame[0] - x - (b[2] - b[0]) } else { x };
            o[1] -= b[1] + origin[1];
        }
        Some(o)
    };
    // The ones Psych doesn't have move with the idle.
    let (moved, idle) = ["idle", "danceLeft"].iter().find_map(|n| {
        let (_, was, b) = anims.iter().find(|a| a.0 == *n)?;
        at(n, *b).map(|o| ([o[0] - was[0], o[1] - was[1]], o))
    })?;
    log::debug!("character {id}: stands as in Psych, idle at {idle:?}");
    let side = if role == Role::Player { -1.0 } else { 1.0 };
    Some(Stood {
        hitbox: [pos[0] - k[0], pos[1] - k[1], c.frame[0] * s, c.frame[1] * s],
        camera: [pos[0] + c.frame[0] * s / 2.0 + side * c.camera[0] - k[0], pos[1] + c.frame[1] * s / 2.0 + size[1] * s / 2.0 + c.camera[1] - k[1]],
        offsets: anims.iter().map(|(n, was, b)| (n.clone(), at(n, *b).unwrap_or([was[0] + moved[0], was[1] + moved[1]]))).collect(),
    })
}

/// The poses of Psych's own sheet `image`, and the size of the sheet's first frame.
fn poses(image: &str) -> Option<([f64; 2], Vec<Pose>)> {
    let key = image.trim().trim_start_matches("shared:").trim_start_matches("characters/").to_ascii_lowercase();
    stances().sheets.get(&key).map(|d| (d.frame, d.poses.clone()))
}

/// `poses`, for a sheet the mod doesn't ship and whose atlases the base game has,
/// with each atlas's bounds (what the game takes as its frame).
struct Redrawn {
    first: [f64; 2],
    poses: Vec<Pose>,
    bounds: HashMap<String, [f64; 4]>,
}

impl Redrawn {
    fn find(ctx: &Ctx, image: &str) -> Option<Redrawn> {
        if ctx.mod_image(image, "xml").is_some() {
            return None;
        }
        let (first, poses) = poses(image)?;
        let mut bounds = HashMap::new();
        for p in &poses {
            if !bounds.contains_key(&p.atlas) {
                let b = crate::gfx::animate::AnimateAtlas::whole_bounds(&ctx.base.join(&p.atlas[1..])).ok()?;
                bounds.insert(p.atlas.clone(), b.map(f64::from));
            }
        }
        Some(Redrawn { first, poses, bounds })
    }

    /// The pose an animation's prefix (`pico Up note0`) names.
    fn pose(&self, prefix: &str) -> Option<&Pose> {
        let p = prefix.trim_end_matches(|c: char| c.is_ascii_digit());
        self.poses.iter().find(|x| x.prefix == p).or_else(|| self.poses.iter().find(|x| x.prefix.starts_with(p)))
    }
}

/// A base game character's animations, by name.
struct BaseAnims(HashMap<String, BaseAnim>);

struct BaseAnim {
    prefix: String,
    /// The atlas's folder, from the game's root.
    image: String,
    offset: [f64; 2],
    frames: Vec<i32>,
}

impl BaseAnims {
    fn read(ctx: &Ctx, id: &str) -> Option<Self> {
        let c = super::read_json(&ctx.base_file(&format!("data/characters/{id}.json"))?)?;
        let sheets: Vec<(String, String)> = c.get("sheets")?.as_array()?.iter().filter_map(|s| {
            let img = s.get("image").map(text)?;
            Some((s.get("id").map(text)?, if img.starts_with('/') { img } else { format!("/characters/{id}/{img}") }))
        }).collect();
        let main = &sheets.first()?.1;
        let anims = c.get("anims")?.as_object()?.iter().map(|(n, a)| {
            let sheet = a.get("sheet").map(text);
            (n.clone(), BaseAnim {
                prefix: a.get("prefix").map(text).unwrap_or_default(),
                image: sheets.iter().find(|(s, _)| Some(s) == sheet.as_ref()).map_or(main, |(_, i)| i).clone(),
                offset: pair(a.get("offset"), [0.0, 0.0]),
                frames: indices(a.get("frames")),
            })
        });
        Some(Self(anims.collect()))
    }

    fn get(&self, name: &str) -> Option<&BaseAnim> {
        self.0.get(name)
    }
}

/// Title-case an id for the character's display name.
fn display_name(id: &str) -> String {
    id.split(['-', '_', ' '])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn convert(ctx: &mut Ctx, id: &str, j: &Value, role: Option<Role>) -> Result<(), String> {
    let images: Vec<String> = j.get("image").map(text).unwrap_or_default().split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
    let main = images.first().ok_or("no image")?.clone();
    let animate = ctx.src.join("images").join(&main).join("Animation.json").is_file();
    let mut sheets = vec![];
    // One of Psych's own sheets, drawn from the base game's atlases.
    let redrawn = if animate { None } else { Redrawn::find(ctx, &main) };
    // The mod's own sheets beside it.
    let extras: Vec<(String, Sheet)> = match &redrawn {
        Some(_) => images[1..].iter().filter(|i| ctx.mod_image(i, "xml").is_some()).filter_map(|i| Some((i.clone(), sheet(ctx, i, None)?))).collect(),
        None => vec![],
    };
    // Only when it can sing with them (Tankman's are other drawings).
    let sings = |r: &Redrawn| {
        let a = j.get("animations").and_then(Value::as_array);
        a.is_some_and(|a| a.iter().filter(|a| a.get("anim").map(text).is_some_and(|n| n.starts_with("sing") && !n.contains('-'))).all(|a| {
            let n = a.get("name").map(text).unwrap_or_default();
            r.pose(&n).is_some() || extras.iter().any(|(_, s)| s.frames.iter().any(|f| f.name.starts_with(&n)))
        }))
    };
    let redrawn = redrawn.filter(sings);
    if let Some(r) = &redrawn {
        let frame = |name: String, [w, h]: [f64; 2]| {
            let [w, h] = [w as f32, h as f32];
            Frame { name, x: 0.0, y: 0.0, w, h, frame_x: 0.0, frame_y: 0.0, frame_w: w, frame_h: h, rotated: false }
        };
        let frames = std::iter::once(frame(String::new(), r.first)).chain(r.poses.iter().map(|p| frame(format!("{}0000", p.prefix), p.size)));
        sheets.push((main.clone(), Sheet { frames: frames.collect(), packer: false }));
        sheets.extend(extras);
    }
    // For what neither has (a cutscene pose on a sheet Psych ships): the base
    // game's animation of the same name.
    let base_anims = redrawn.as_ref().and_then(|_| {
        let b = super::psych_base_sheet(&main)?;
        let b = if b == "pico" && role == Some(Role::Player) { "pico-playable" } else { b };
        BaseAnims::read(ctx, b)
    });
    for img in images.iter().filter(|_| redrawn.is_none()) {
        match sheet(ctx, img, None) {
            Some(s) => sheets.push((img.clone(), s)),
            None if animate && img == &main => {}
            None => {
                if img == &main {
                    return Err(format!("its image \"{img}\" isn't in the mod or the base game"));
                }
                ctx.note("Characters", format!("{id}: extra atlas \"{img}\" not found"));
            }
        }
    }
    let empty = Sheet { frames: vec![], packer: false };
    let main_sheet = sheets.first().filter(|(k, _)| *k == main).map(|(_, s)| s).unwrap_or(&empty);
    // A Codename atlas: its frame size and how it's placed (codename::character).
    let cne_atlas = j.get("_atlas_size").map(|v| pair(Some(v), [0.0, 0.0]));
    // Psych draws a texture atlas at the art's own coordinates from the character's
    // spot (`FlxAnimate`, itself of no size); ours from its bounds' corner.
    let art = (animate && redrawn.is_none() && cne_atlas.is_none())
        .then(|| {
            let names: Vec<String> = j.get("animations").and_then(Value::as_array).into_iter().flatten().filter_map(|a| a.get("name").map(text)).collect();
            crate::gfx::animate::AnimateAtlas::art_bounds(&ctx.src.join("images").join(&main), &names).ok()
        })
        .flatten();
    let render_type = if redrawn.is_some() {
        "multianimateatlas"
    } else if animate {
        if cne_atlas.is_none() && art.is_none() {
            ctx.note("Characters", format!("{id}: texture atlas character that couldn't be measured; positions may be off"));
        }
        "animateatlas"
    } else if sheets.len() > 1 {
        "multisparrow"
    } else if main_sheet.packer {
        "packer"
    } else {
        "sparrow"
    };

    let s = j.get("scale").and_then(num).filter(|s| *s > 0.0).unwrap_or(1.0);
    let pos = pair(j.get("position"), [0.0, 0.0]);
    let cam = pair(j.get("camera_position"), [0.0, 0.0]);
    let player = role.map_or_else(|| j.get("_editor_isPlayer").and_then(Value::as_bool).unwrap_or(false), |r| r == Role::Player);
    let role = role.unwrap_or(if player { Role::Player } else { Role::Opponent });
    let k = SLOT_SHIFT[role as usize];
    // Psych's hitbox: the atlas's first frame, scaled (`setGraphicSize` + `updateHitbox`).
    let (fw0, fh0) = match cne_atlas {
        Some([w, h]) => (w, h),
        None => main_sheet.frames.first().map_or((0.0, 0.0), |f| (f.frame_w as f64, f.frame_h as f64)),
    };

    let anims: Vec<&Value> = j.get("animations").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let anim_name = |a: &Value| a.get("anim").map(text).unwrap_or_default();
    let has = |n: &str| anims.iter().any(|a| anim_name(a) == n);
    // Ours: the idle's first frame (danceLeft for a dancer).
    let hitbox_anim = if has("danceLeft") { "danceLeft" } else { "idle" };
    let mut hit = (fw0, fh0);
    let cne_hit = cne_atlas.is_some();
    let atlas_of = |prefix: &str| sheets.iter().find(|(_, sh)| sh.frames.iter().any(|f| f.name.starts_with(prefix)));
    if let Some(a) = anims.iter().find(|a| anim_name(a) == hitbox_anim).filter(|_| !cne_hit) {
        let prefix = a.get("name").map(text).unwrap_or_default();
        if let Some((_, sh)) = atlas_of(&prefix) {
            if let Some(f) = first_frame(&sh.frames, &prefix, &indices(a.get("indices"))) {
                hit = (f.frame_w as f64, f.frame_h as f64);
            }
        }
    }
    let pose_of = |a: &Value| redrawn.as_ref().and_then(|r| r.pose(&a.get("name").map(text).unwrap_or_default()).map(|p| (p, r.bounds[&p.atlas])));
    // An atlas pose's hitbox here is its atlas's bounds.
    let main_atlas = redrawn.as_ref().map(|r| {
        let (p, b) = anims.iter().find(|a| anim_name(a) == hitbox_anim).and_then(|a| pose_of(a)).unwrap_or((&r.poses[0], r.bounds[&r.poses[0].atlas]));
        hit = (b[2] - b[0], b[3] - b[1]);
        p.atlas.as_str()
    });
    if let Some((b, _)) = &art {
        hit = ((b[2] - b[0]) as f64, (b[3] - b[1]) as f64);
    }
    let flipped = j.get("flip_x").and_then(Value::as_bool).unwrap_or(false) != (role == Role::Player);
    let (hw, hh) = hit;

    // How far the idle here is from the base game's.
    let moved = base_anims.as_ref().and_then(|b| {
        let a = anims.iter().find(|a| anim_name(a) == hitbox_anim)?;
        let (p, d) = pose_of(a)?;
        let (ap, was) = (pair(a.get("offsets"), [0.0, 0.0]), b.get(hitbox_anim)?.offset);
        let x = d[0] + p.origin[0];
        let x = if flipped { p.size[0] - x - (d[2] - d[0]) } else { x };
        let ox = (ap[0] - pos[0] - fw0 * (1.0 - s) / 2.0 - hw * s / 2.0 + k[0]) / s - x;
        let oy = (ap[1] - pos[1] - fh0 * (1.0 - s) / 2.0 - hh * s + k[1]) / s - d[1] - p.origin[1];
        Some([ox - was[0], oy - was[1]])
    });
    let mut out_anims = vec![];
    let mut lost = vec![];
    for a in &anims {
        let name = anim_name(a);
        let prefix = a.get("name").map(text).unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let ap = pair(a.get("offsets"), [0.0, 0.0]);
        let ox = (ap[0] - pos[0] - fw0 * (1.0 - s) / 2.0 - hw * s / 2.0 + k[0]) / s;
        let oy = (ap[1] - pos[1] - fh0 * (1.0 - s) / 2.0 - hh * s + k[1]) / s;
        let (mut ox, mut oy, mut prefix) = (ox, oy, prefix);
        let mut atlas = None;
        let mut idx = indices(a.get("indices"));
        let extra = redrawn.as_ref().filter(|_| pose_of(a).is_none()).and_then(|_| atlas_of(&prefix)).map(|(key, _)| key.as_str());
        if redrawn.is_some() && extra.is_none() && pose_of(a).is_none() {
            let (Some(b), Some(d)) = (base_anims.as_ref().and_then(|b| b.get(&name)), moved) else {
                lost.push(name);
                continue;
            };
            (ox, oy) = (b.offset[0] + d[0], b.offset[1] + d[1]);
            prefix = b.prefix.clone();
            idx = b.frames.clone();
            atlas = Some(b.image.as_str()).filter(|a| Some(*a) != main_atlas);
        } else if redrawn.is_some() && extra.is_none() {
            let Some((p, b)) = pose_of(a) else { continue };
            // From the sheet frame's corner to the atlas's.
            let x = b[0] + p.origin[0];
            ox -= if flipped { p.size[0] - x - (b[2] - b[0]) } else { x };
            oy -= b[1] + p.origin[1];
            prefix = p.label.clone();
            atlas = Some(p.atlas.as_str()).filter(|a| Some(*a) != main_atlas);
        }
        if let Some((b, at)) = art.as_ref().and_then(|(_, l)| l.get(&prefix)) {
            // Mirrored, it's across its own drawn width.
            ox -= (if flipped { -b[0] - at[0] } else { b[0] + at[0] }) as f64;
            oy -= (b[1] + at[1]) as f64;
        }
        let mut o = json!({
            "name": name,
            "prefix": prefix,
            "offsets": [round(ox), round(oy)],
            "looped": a.get("loop").and_then(Value::as_bool).unwrap_or(false),
            "frameRate": a.get("fps").and_then(num).unwrap_or(24.0),
        });
        if !idx.is_empty() {
            o["frameIndices"] = json!(idx);
        }
        if let Some(p) = atlas {
            o["assetPath"] = json!(p);
        }
        if let Some(p) = extra {
            o["assetPath"] = json!(p);
            o["rmSheetType"] = json!("sparrow");
        }
        if render_type == "multisparrow" {
            if let Some((key, _)) = atlas_of(&prefix).filter(|(key, _)| *key != main) {
                o["assetPath"] = json!(key);
            }
        }
        out_anims.push(o);
    }

    if !lost.is_empty() {
        ctx.note("Characters", format!("{id}: no art for {} (a sheet neither the mod nor the base game has)", lost.join(", ")));
    }

    let cx = pos[0] + fw0 * s / 2.0 + if role == Role::Player { -cam[0] } else { cam[0] } - k[0];
    let cy = pos[1] + fh0 * s / 2.0 + hh * s / 2.0 + cam[1] - k[1];
    // Psych's game over follows the death sprite's graphic midpoint (half its first
    // frame from its corner, whatever its scale and the animation's offset) plus
    // `camera_position`; ours follows the hitbox's middle plus the death camera offsets.
    let death = anims.iter().find(|a| anim_name(a) == "firstDeath").map(|a| {
        let prefix = a.get("name").map(text).unwrap_or_default();
        let (dw, dh) = atlas_of(&prefix)
            .and_then(|(_, sh)| first_frame(&sh.frames, &prefix, &indices(a.get("indices"))))
            .map_or((fw0, fh0), |f| (f.frame_w as f64, f.frame_h as f64));
        let dx = pos[0] - k[0] + dw / 2.0 + cam[0];
        let dy = pos[1] - k[1] + dh / 2.0 + hh * s / 2.0 + cam[1];
        json!({ "cameraOffsets": [round(dx), round(dy)] })
    });
    let icon = j.get("healthicon").map(text).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "face".into());
    let pixel = j.get("no_antialiasing").and_then(Value::as_bool).unwrap_or(false);
    let data = json!({
        "version": "1.0.0",
        "name": display_name(id),
        "renderType": render_type,
        "assetPath": main_atlas.unwrap_or(main.as_str()),
        "scale": s,
        "offsets": [0, 0],
        // Psych's hitbox, from the feet: its slot is the top-left corner a
        // character stands from, ours the point under its feet, `k` apart.
        "rmHitbox": [round(pos[0] - k[0]), round(pos[1] - k[1]), round(fw0 * s), round(fh0 * s)],
        "cameraOffsets": [round(cx), round(cy)],
        "isPixel": pixel,
        "danceEvery": if has("danceLeft") && has("danceRight") { 1 } else { 2 },
        "singTime": 1.1 * j.get("sing_duration").and_then(num).unwrap_or(4.0),
        "flipX": j.get("flip_x").and_then(Value::as_bool).unwrap_or(false),
        "healthIcon": { "id": game_icon(ctx, &icon), "isPixel": icon.ends_with("-pixel") },
        "animations": out_anims,
    });
    let mut data = data;
    if let Some(m) = j.get("_codename_atlas") {
        data["codenameAtlas"] = m.clone();
    }
    // Its health bar colour, for the Colored Health Bar setting.
    let rgb: Vec<u8> = j.get("healthbar_colors").and_then(Value::as_array).into_iter().flatten().filter_map(num).map(|v| v.clamp(0.0, 255.0) as u8).collect();
    if let [r, g, b] = rgb[..] {
        data["rmHealthColor"] = json!(format!("#{r:02X}{g:02X}{b:02X}"));
    }
    if let Some(d) = death {
        data["death"] = d;
    }
    super::write_json(&ctx.out.join("data/characters").join(format!("{id}.json")), &data)?;
    // Psych also finds `icons/<name>.png`; ours wants `icons/icon-<name>.png`.
    let dashed = ctx.out.join(format!("images/icons/icon-{icon}.png"));
    let plain = ctx.src.join(format!("images/icons/{icon}.png"));
    if !dashed.is_file() && plain.is_file() {
        super::copy_file(&plain, &dashed)?;
    }
    let vocals_file = j.get("vocals_file").map(text).filter(|v| !v.trim().is_empty());
    ctx.characters.insert(id.to_owned(), Converted { vocals_file, health_icon: icon });
    Ok(())
}

/// The game's name for an icon that comes with Psych and not with the mod.
fn game_icon(ctx: &Ctx, icon: &str) -> String {
    let own = [format!("images/icons/icon-{icon}.png"), format!("images/icons/{icon}.png")].iter().any(|f| ctx.src.join(f).is_file());
    match icon {
        "senpai-pixel" | "spirit-pixel" if !own => icon.trim_end_matches("-pixel").to_owned(),
        _ => icon.to_owned(),
    }
}

/// Convert one Psych `characters/<id>.json` for the character editor.
/// Returns the V-Slice character and the Psych mod folder its images are in
/// (the folder above `characters/`), which the editor searches for them.
pub fn import_file(path: &std::path::Path, base: &std::path::Path) -> Result<(Value, std::path::PathBuf), String> {
    let j = super::read_json(path).ok_or("that file isn't readable JSON")?;
    if j.get("animations").and_then(Value::as_array).is_none_or(|a| a.iter().all(|x| x.get("anim").is_none())) && j.get("image").is_none() {
        return Err("that isn't a Psych Engine character (no \"image\" or \"anim\" entries)".into());
    }
    let id = path.file_stem().map(|s| s.to_string_lossy().into_owned()).ok_or("bad file name")?;
    // `<mod>/characters/<id>.json`; a loose file is read next to its own folder.
    let dir = path.parent().ok_or("bad path")?;
    let src = if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case("characters")) { dir.parent().unwrap_or(dir) } else { dir }.to_path_buf();
    let out = std::env::temp_dir().join(format!("rm-engine-psych-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let mut ctx = Ctx {
        src: &src,
        out: out.clone(),
        base,
        title: String::new(),
        mod_images: Default::default(),
        characters: Default::default(),
        report: Default::default(),
        lua_events: false,
        lua_camera: false,
        copied_events: Default::default(),
        stand_ins: Default::default(),
        album: "psych-mod",
        rm_writes: vec![],
    };
    convert(&mut ctx, &id, &j, None)?;
    let written = super::read_json(&out.join("data/characters").join(format!("{id}.json"))).ok_or("the conversion wrote nothing")?;
    let _ = std::fs::remove_dir_all(&out);
    Ok((written, src))
}

/// Where Psych's own character file puts the sheet `image`: `position` and
/// `camera_position`.
fn sheet_home(image: &str) -> [[f64; 2]; 2] {
    let key = image.trim().trim_start_matches("shared:").trim_start_matches("characters/").to_ascii_lowercase();
    match key.as_str() {
        "boyfriend" | "bf_assets" | "bfcar" | "bfchristmas" | "bfandgf" => [[0.0, 350.0], [0.0, 0.0]],
        "bfpixel" => [[0.0, 350.0], [50.0, -60.0]],
        "pico_fnf_assetss" | "pico_fnf_assets" => [[0.0, 300.0], [0.0, 0.0]],
        "gfpixel" => [[0.0, 0.0], [-20.0, 80.0]],
        "monster_assets" => [[0.0, 100.0], [0.0, 0.0]],
        "monsterchristmas" => [[0.0, 130.0], [0.0, 0.0]],
        "mom_dad_christmas_assets" => [[-500.0, 0.0], [0.0, 0.0]],
        "senpai" => [[150.0, 360.0], [-240.0, -330.0]],
        "spirit" => [[-150.0, 100.0], [0.0, 0.0]],
        "spooky_kids_assets" => [[0.0, 200.0], [0.0, 0.0]],
        "tankmancaptain" => [[0.0, 240.0], [0.0, 0.0]],
        "darnell" | "nene" => [[0.0, 200.0], [-150.0, 100.0]],
        _ => [[0.0, 0.0], [0.0, 0.0]],
    }
}

/// The base character `base` standing where a Psych file for its old sheet puts
/// it, or `None` when that's where it stands anyway.
pub fn moved_stand_in(ctx: &Ctx, id: &str, j: &Value, image: &str, base: &str, role: Option<Role>) -> Option<Vec<u8>> {
    let [home, home_cam] = sheet_home(image);
    let pos = pair(j.get("position"), home);
    let cam = pair(j.get("camera_position"), home_cam);
    let d = [pos[0] - home[0], pos[1] - home[1]];
    let mut dc = [cam[0] - home_cam[0], cam[1] - home_cam[1]];
    if d == [0.0; 2] && dc == [0.0; 2] {
        return None;
    }
    if role == Some(Role::Player) {
        dc[0] = -dc[0];
    }
    let mut c = super::read_json(&ctx.base_file(&format!("data/characters/{base}.json"))?)?;
    let plus = |v: Option<&Value>, d: [f64; 2]| {
        let p = pair(v, [0.0, 0.0]);
        json!([round(p[0] + d[0]), round(p[1] + d[1])])
    };
    for s in c.get_mut("sheets")?.as_array_mut()? {
        let img = s.get("image").map(text)?;
        if !img.starts_with('/') {
            s["image"] = json!(format!("/characters/{base}/{img}"));
        }
    }
    c["name"] = json!(display_name(id));
    c["anchor"] = plus(c.get("anchor"), d);
    let camera = plus(c.get("points").and_then(|p| p.get("camera")), dc);
    if !c.get("points").is_some_and(Value::is_object) {
        c["points"] = json!({});
    }
    c["points"]["camera"] = camera;
    // Sung notes cut off its other animations, as Psych's do.
    if !c.get("sing").is_some_and(Value::is_object) {
        c["sing"] = json!({});
    }
    c["sing"]["interrupts"] = json!(true);
    serde_json::to_vec_pretty(&c).ok()
}

pub fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(name: &str, w: f32) -> Frame {
        Frame { name: name.into(), x: 0.0, y: 0.0, w, h: w, frame_x: 0.0, frame_y: 0.0, frame_w: w, frame_h: w, rotated: false }
    }

    #[test]
    fn first_frame_sorts_and_indexes() {
        let f = [frame("idle0002", 2.0), frame("idle0000", 0.5), frame("idle0001", 1.0), frame("left0000", 9.0)];
        assert_eq!(first_frame(&f, "idle", &[]).unwrap().w, 0.5);
        assert_eq!(first_frame(&f, "idle", &[2, 1]).unwrap().w, 2.0);
        assert!(first_frame(&f, "up", &[]).is_none());
    }
}

#[cfg(test)]
mod stance_tests {
    use super::*;

    /// Boyfriend's atlas lands on Psych's drawing: slot + `position` + where
    /// the drawing is in its frame - `offsets`.
    #[test]
    fn boyfriend_stands_as_in_psych() {
        let b = [-214.4, -271.3, 282.5, 242.6];
        let size = [b[2] - b[0], b[3] - b[1]];
        let anims = [("idle", [0.0; 2]), ("singUP", [0.0; 2]), ("cheer", [0.0; 2])].map(|(n, o)| (n.to_owned(), o, Some(b)));
        let s = stand("bf", Role::Player, 1.0, size, false, &anims).unwrap();
        let k = SLOT_SHIFT[Role::Player as usize];
        let corner = |i: usize| [-size[0] / 2.0 - s.offsets[i].1[0] + k[0] - b[0], -size[1] - s.offsets[i].1[1] + k[1] - b[1]];
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01;
        assert!(near(corner(0), [205.0, 549.0]), "{:?}", corner(0));
        assert!(near(corner(1), [208.0, 550.0]), "{:?}", corner(1));
        // Psych has no cheer: it goes where the idle is.
        assert!(near(corner(2), corner(0)));
        assert_eq!(s.hitbox, [-219.5, -435.0, 415.0, 418.0]);
        assert!(stand("someone", Role::Player, 1.0, size, false, &anims).is_none());
    }

    #[test]
    fn redrawn_sheets_are_known() {
        for sheet in ["characters/BOYFRIEND", "characters/darnell", "shared:characters/Pico_FNF_assetss"] {
            assert!(poses(sheet).is_some_and(|p| !p.1.is_empty()), "{sheet}");
        }
    }
}
