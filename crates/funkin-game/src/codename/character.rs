//! Codename `data/characters/<id>.xml` → V-Slice `data/characters/<id>.json`.
//!
//! Codename places a character the way Psych does: the sprite's top-left
//! goes on the stage slot, and the XML's `x`/`y` (`globalOffset`) push it
//! like Psych's `position`; the base slots are Psych's too. So the XML is
//! read into Psych's character JSON and converted by
//! [`crate::psych::character::convert`], which bakes the slot shift
//! ([`crate::psych::SLOT_SHIFT`]) into the animation offsets. Differences:
//!
//! * animation offsets are `frameOffset`s, applied before the scale, so
//!   Psych's (screen-space) offsets are Codename's times the scale;
//! * the camera follows the hitbox's middle (or its top-left with
//!   `centercam="false"`) plus `camx`/`camy`, added on either side, where
//!   Psych subtracts the player's `camera_position` x.

use serde_json::{json, Value};

use super::xml::{number_range, Element};
use crate::psych::character::sheet;
use crate::psych::{Ctx, Role};

/// Codename's default animation frame rate and hold time.
const DEFAULT_FPS: f64 = 24.0;

/// The image keys a character uses: `characters/<sprite>` and any
/// `<spritesheet>`/`<sheet>` nodes (paths from `images/`).
pub fn images(id: &str, x: &Element) -> Vec<String> {
    let mut out = vec![format!("characters/{}", x.attr("sprite").filter(|s| !s.trim().is_empty()).unwrap_or(id))];
    for n in x.children.iter().filter(|n| n.name == "spritesheet" || n.name == "sheet") {
        let path = n.attr("path").map(str::to_owned).unwrap_or_else(|| n.text.clone());
        let path = path.trim().to_owned();
        if !path.is_empty() && !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// `FlxColor.fromString` for `#RRGGBB` / `0xAARRGGBB`: [r, g, b].
pub fn color_rgb(c: &str) -> Option<[u8; 3]> {
    let c = c.trim();
    let hex = c.strip_prefix('#').or_else(|| c.strip_prefix("0x")).or_else(|| c.strip_prefix("0X"))?;
    let hex = if hex.len() == 8 { &hex[2..] } else { hex };
    if hex.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// The character as Psych's `characters/<id>.json`. `role` is the side it's
/// played on (the camera offset's sign depends on it), `frame` its atlas's
/// first frame size (for `centercam="false"`).
pub fn to_psych(id: &str, x: &Element, role: Role, frame: Option<(f64, f64)>, animate: bool) -> Value {
    let s = x.num("scale").filter(|s| *s != 0.0).unwrap_or(1.0);
    let def_fps = x.num("defFps").unwrap_or(DEFAULT_FPS);
    let mut cam = [x.num("camx").unwrap_or(0.0), x.num("camy").unwrap_or(0.0)];
    let centred = x.flag("centercam").unwrap_or(!animate);
    if !centred {
        // The top-left instead of the middle.
        let (w, h) = frame.unwrap_or((0.0, 0.0));
        cam[0] -= w * s / 2.0;
        cam[1] -= h * s / 2.0;
    }
    if role == Role::Player {
        cam[0] = -cam[0];
    }
    let anims: Vec<Value> = x
        .elements("anim")
        .filter_map(|a| {
            let name = a.attr("name")?;
            let mut o = json!({
                "anim": name,
                "name": a.attr("anim").unwrap_or(""),
                "fps": a.num("fps").filter(|f| *f > 0.0).unwrap_or(def_fps),
                "loop": a.flag("loop").unwrap_or(false),
                "offsets": [a.num("x").unwrap_or(0.0) * s, a.num("y").unwrap_or(0.0) * s],
            });
            if let Some(i) = a.attr("indices") {
                o["indices"] = json!(number_range(i));
            }
            Some(o)
        })
        .collect();
    let imgs = images(id, x);
    let color = x.attr("color").and_then(color_rgb).unwrap_or([161, 161, 161]);
    json!({
        "image": imgs.join(","),
        "scale": s,
        "position": [x.num("x").unwrap_or(0.0), x.num("y").unwrap_or(0.0)],
        "camera_position": cam,
        "flip_x": x.flag("flipX").unwrap_or(false),
        "no_antialiasing": x.attr("antialiasing") == Some("false"),
        "healthicon": x.attr("icon").filter(|i| !i.trim().is_empty()).unwrap_or(id),
        "healthbar_colors": color,
        "sing_duration": x.num("holdTime").unwrap_or(4.0),
        "_editor_isPlayer": x.flag("isPlayer").unwrap_or(false),
        "animations": anims,
    })
}

/// Convert one character XML into the new mod.
pub fn convert(ctx: &mut Ctx, id: &str, text: &str, role: Option<Role>) -> Result<(), String> {
    let x = super::xml::parse(text)?;
    if x.name != "character" {
        return Err(format!("the root element is <{}>, not <character>", x.name));
    }
    let made_for_player = x.flag("isPlayer").unwrap_or(false);
    let role = role.unwrap_or(if made_for_player { Role::Player } else { Role::Opponent });
    let imgs = images(id, &x);
    let atlas_dir = ctx.src.join("images").join(&imgs[0]);
    let animate = atlas_dir.join("Animation.json").is_file();
    // An atlas's frame size is its whole timeline's bounds (cne-flixel-animate).
    let bounds = animate.then(|| crate::gfx::animate::AnimateAtlas::whole_bounds(&atlas_dir).ok()).flatten();
    let frame = match bounds {
        Some(b) => Some(((b[2] - b[0]) as f64, (b[3] - b[1]) as f64)),
        None => sheet(ctx, &imgs[0], None).and_then(|s| s.frames.first().map(|f| (f.frame_w as f64, f.frame_h as f64))),
    };
    let mut psych = to_psych(id, &x, role, frame, animate);
    if let (Some(_), Some((w, h))) = (bounds, frame) {
        psych["_atlas_size"] = json!([w, h]);
        let stage = x.flag("applyStageMatrix").unwrap_or(true);
        psych["_codename_atlas"] = json!(if stage { "stage" } else { "bounds" });
    }
    crate::psych::character::convert(ctx, id, &psych, Some(role))?;
    health_icon(ctx, id, x.attr("icon").filter(|i| !i.trim().is_empty()).unwrap_or(id));

    // What Psych's JSON can't carry, through the V-Slice character document.
    let path = ctx.out.join("data/characters").join(format!("{id}.json"));
    // Codename plays an atlas animation by symbol unless the XML says `label="true"`.
    if animate {
        if let Ok(mut doc) = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string())) {
            let labels: std::collections::HashSet<&str> = x.elements("anim").filter(|a| a.attr("label") == Some("true")).filter_map(|a| a.attr("name")).collect();
            if let Some(list) = doc.get_mut("animations").and_then(Value::as_array_mut) {
                for a in list {
                    let name = a.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
                    a["animType"] = json!(if labels.contains(name.as_str()) { "framelabel" } else { "symbol" });
                }
            }
            let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    if let Some(interval) = x.num("interval").filter(|i| *i > 0.0) {
        if let Ok(mut doc) = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| funkin_core::chardoc::CharDoc::parse(&t)) {
            doc.dance_every = interval;
            std::fs::write(&path, doc.to_pretty()).map_err(|e| format!("{}: {e}", path.display()))?;
        }
    }
    if (role == Role::Player) != made_for_player && role != Role::Girlfriend {
        ctx.note(
            "Characters",
            format!("{id}: made for the {} side but played on the other; Codename mirrors its offsets and swaps left/right, RM Engine doesn't", if made_for_player { "player's" } else { "opponent's" }),
        );
    }
    let has_script = ["hx", "hscript", "hxs", "hsc"].iter().any(|e| ctx.src.join(format!("data/characters/{id}.{e}")).is_file());
    if has_script || x.children.iter().any(|n| matches!(n.name.as_str(), "use-extension" | "extension" | "ext")) {
        ctx.note("Scripts", format!("character {id}: its HScript isn't converted yet"));
    }
    if x.attr("gameOverChar").is_some_and(|g| g != "bf-dead") {
        ctx.note("Characters", format!("{id}: game over character \"{}\" isn't used (the base game over plays)", x.attr("gameOverChar").unwrap_or_default()));
    }
    Ok(())
}

/// Codename's icon for `name`: `icons/<name>.png` (which the Psych step
/// copied already) or the newer `icons/<name>/icon.png`, with
/// `icons/<name>/data.xml` saying whether it's pixel art (`antialiasing="false"`).
fn health_icon(ctx: &mut Ctx, id: &str, name: &str) {
    let dashed = ctx.out.join(format!("images/icons/icon-{name}.png"));
    let folder = ctx.src.join("images/icons").join(name);
    if !dashed.is_file() && folder.join("icon.png").is_file() {
        if folder.join("icon.xml").is_file() {
            // An animated icon: a sprite sheet, not a strip of frames.
            ctx.note("Characters", format!("{id}: its icon \"{name}\" is animated; it isn't converted (the default icon stands in)"));
        } else if let Err(e) = crate::psych::copy_file(&folder.join("icon.png"), &dashed) {
            ctx.note("Characters", format!("{id}: icon \"{name}\": {e}"));
        }
    }
    let pixel = std::fs::read_to_string(folder.join("data.xml"))
        .ok()
        .and_then(|t| super::xml::parse(&t).ok())
        .and_then(|x| x.attr("antialiasing").map(|a| a.trim().eq_ignore_ascii_case("false")))
        .unwrap_or(false);
    if pixel {
        let path = ctx.out.join("data/characters").join(format!("{id}.json"));
        if let Some(mut doc) = crate::psych::read_json(&path) {
            doc["healthIcon"]["isPixel"] = json!(true);
            let _ = crate::psych::write_json(&path, &doc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BF: &str = r##"<!DOCTYPE codename-engine-character>
<character y="350" sprite="bf" flipX="true" isPlayer="true" icon="bf" color="#31B0D1" camx="20" scale="2">
	<anim name="idle" anim="BF idle dance" x="-5" y="0" fps="24" loop="false"/>
	<anim name="singUP" anim="BF NOTE UP0" x="-39" y="27" indices="0..2"/>
	<spritesheet>characters/bf-extra</spritesheet>
</character>"##;

    #[test]
    fn reads_into_psych_json() {
        let x = super::super::xml::parse(BF).unwrap();
        let j = to_psych("bf", &x, Role::Player, Some((100.0, 50.0)), false);
        assert_eq!(j["image"], json!("characters/bf,characters/bf-extra"));
        assert_eq!(j["position"], json!([0.0, 350.0]));
        assert_eq!(j["flip_x"], json!(true));
        assert_eq!(j["_editor_isPlayer"], json!(true));
        assert_eq!(j["healthbar_colors"], json!([0x31, 0xB0, 0xD1]));
        // Offsets are scaled; the player's camera x is negated for Psych.
        assert_eq!(j["animations"][0]["offsets"], json!([-10.0, 0.0]));
        assert_eq!(j["animations"][1]["indices"], json!([0, 1, 2]));
        assert_eq!(j["animations"][1]["fps"], json!(24.0));
        assert_eq!(j["camera_position"], json!([-20.0, 0.0]));
    }

    #[test]
    fn uncentred_camera() {
        let x = super::super::xml::parse(r#"<character centercam="false" camy="10"/>"#).unwrap();
        let j = to_psych("gf", &x, Role::Opponent, Some((100.0, 60.0)), false);
        assert_eq!(j["camera_position"], json!([-50.0, -20.0]));
        assert_eq!(j["image"], json!("characters/gf"));
        assert_eq!(j["healthicon"], json!("gf"));
    }
}
