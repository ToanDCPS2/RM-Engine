//! Converted mods' custom note skins: a Psych or Codename Engine Sparrow
//! note sheet (`NOTE_assets` layout: `purple0`, `arrowLEFT`, `left press`,
//! `purple hold piece`, ...) becomes an RM Engine note style
//! (`data/notestyles/<id>.json`) over the `funkin` style, with the sheet's
//! hold pieces and ends cut into a hold trail strip (the layout of
//! `NOTE_hold_assets`: a body column and an end column per direction).

use std::path::Path;

use crate::gfx::atlas::{parse_sparrow, Frame};

const COLOURS: [&str; 4] = ["purple", "blue", "green", "red"];
const DIRS: [&str; 4] = ["left", "down", "up", "right"];

/// Psych 1.0's default `arrowRGB` (body, highlight, outline) per direction,
/// for sheets drawn for its `RGBPalette` shader.
const PSYCH_RGB: [[u32; 3]; 4] = [
    [0xC24B99, 0xFFFFFF, 0x3C1F56],
    [0x00FFFF, 0xFFFFFF, 0x1542B7],
    [0x12FA05, 0xFFFFFF, 0x0A4447],
    [0xF9393F, 0xFFFFFF, 0x651038],
];

/// The first frame whose name starts with one of `prefixes`.
fn find<'a>(frames: &'a [Frame], prefixes: &[String]) -> Option<&'a Frame> {
    prefixes.iter().find_map(|p| {
        let mut m: Vec<&Frame> = frames.iter().filter(|f| f.name.starts_with(p.as_str())).collect();
        m.sort_by(|a, b| a.name.cmp(&b.name));
        m.first().copied()
    })
}

/// The first prefix that some frame has.
fn have(frames: &[Frame], prefixes: &[String]) -> Option<String> {
    prefixes.iter().find(|p| frames.iter().any(|f| f.name.starts_with(p.as_str()))).cloned()
}

/// A frame cut out upright (untrimmed size, transparent padding).
fn cut(img: &image::RgbaImage, f: &Frame) -> image::RgbaImage {
    let (sw, sh) = if f.rotated { (f.h, f.w) } else { (f.w, f.h) };
    let (x, y) = (f.x.max(0.0) as u32, f.y.max(0.0) as u32);
    let sw = (sw as u32).min(img.width().saturating_sub(x));
    let sh = (sh as u32).min(img.height().saturating_sub(y));
    let mut part = image::imageops::crop_imm(img, x, y, sw, sh).to_image();
    if f.rotated {
        part = image::imageops::rotate270(&part);
    }
    let (fw, fh) = (f.frame_w.max(part.width() as f32) as u32, f.frame_h.max(part.height() as f32) as u32);
    let mut out = image::RgbaImage::new(fw.max(1), fh.max(1));
    image::imageops::overlay(&mut out, &part, (-f.frame_x) as i64, (-f.frame_y) as i64);
    out
}

/// Psych's `RGBPalette` on one frame's pixels.
fn recolor(img: &mut image::RgbaImage, pal: [u32; 3]) {
    let pal = pal.map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8].map(|v| v as f32 / 255.0));
    for p in img.pixels_mut() {
        let [r, g, b, _] = p.0.map(|v| v as f32 / 255.0);
        for c in 0..3 {
            p.0[c] = ((r * pal[0][c] + g * pal[1][c] + b * pal[2][c]).min(1.0) * 255.0).round() as u8;
        }
    }
}

/// Which direction a frame belongs to, by its name (`purple...`, `left press`).
fn dir_of(name: &str) -> Option<usize> {
    let n = name.to_lowercase();
    (0..4).find(|&i| n.starts_with(COLOURS[i]) || n.starts_with(DIRS[i]) || (i == 0 && n.starts_with("pruple")))
}

/// Make note style `id` from the converted mod's sheet `images/<key>.png`/`.xml`
/// (`key` without extension, forward slashes). `rgb`: the sheet is drawn for
/// Psych's RGB shader, so its notes are coloured with the default palette.
/// Returns the style id, or why it couldn't.
pub fn sparrow_style(out: &Path, id: &str, key: &str, rgb: bool) -> Result<String, String> {
    sparrow_style_with(out, id, key, None, rgb)
}

/// [`sparrow_style`] with the receptors from another sheet (`strum_key`).
pub fn sparrow_style_with(out: &Path, id: &str, key: &str, strum_key: Option<&str>, rgb: bool) -> Result<String, String> {
    let png = out.join("images").join(format!("{key}.png"));
    let xml = png.with_extension("xml");
    let text = std::fs::read_to_string(&xml).map_err(|e| format!("{key}.xml: {e}"))?;
    let frames = parse_sparrow(&text);
    let mut img = image::open(&png).map_err(|e| format!("{key}.png: {e}"))?.to_rgba8();
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();

    let strum_text = match strum_key {
        Some(k) if k != key => Some(std::fs::read_to_string(out.join("images").join(format!("{k}.xml"))).map_err(|e| format!("{k}.xml: {e}"))?),
        _ => None,
    };
    let strum_frames = strum_text.as_deref().map(parse_sparrow);
    let sf: &[Frame] = strum_frames.as_deref().unwrap_or(&frames);
    let mut notes = Vec::new();
    let mut statics = Vec::new();
    let mut presses = Vec::new();
    let mut confirms = Vec::new();
    for i in 0..4 {
        let (c, d, up) = (COLOURS[i], DIRS[i], DIRS[i].to_uppercase());
        notes.push(have(&frames, &s(&[&format!("{c}0"), &format!("{c} instance"), &format!("{c}Scroll"), c])).ok_or_else(|| format!("{key}: no {c} note frames"))?);
        statics.push(have(sf, &s(&[&format!("arrow{up}"), &format!("arrow static instance {}", i + 1), &format!("{d} static")])).ok_or_else(|| format!("{key}: no {d} receptor frames"))?);
        presses.push(have(sf, &s(&[&format!("{d} press"), &format!("{d} pressed")])).unwrap_or_else(|| statics[i].clone()));
        confirms.push(have(sf, &s(&[&format!("{d} confirm")])).unwrap_or_else(|| presses[i].clone()));
    }

    // Psych's RGB shader: notes and pressed receptors, not static ones.
    if rgb {
        for f in &frames {
            let Some(d) = dir_of(&f.name) else { continue };
            if f.name.to_lowercase().starts_with("arrow") {
                continue;
            }
            let (x, y) = (f.x.max(0.0) as u32, f.y.max(0.0) as u32);
            let (sw, sh) = if f.rotated { (f.h as u32, f.w as u32) } else { (f.w as u32, f.h as u32) };
            let sw = sw.min(img.width().saturating_sub(x));
            let sh = sh.min(img.height().saturating_sub(y));
            let mut part = image::imageops::crop_imm(&img, x, y, sw, sh).to_image();
            recolor(&mut part, PSYCH_RGB[d]);
            image::imageops::replace(&mut img, &part, x as i64, y as i64);
        }
    }

    // The hold trail strip: per direction, its body piece stretched to the
    // end's height, then its end.
    let mut parts = Vec::new();
    for (i, c) in COLOURS.iter().enumerate() {
        let piece = find(&frames, &s(&[&format!("{c} hold piece"), &format!("{c} hold"), &format!("{c}Hold")]));
        let end = find(&frames, &s(&[&format!("{c} hold end"), &format!("{c} end hold"), &format!("{c}HoldEnd"), if i == 0 { "pruple end hold" } else { "\u{0}" }]));
        match (piece, end) {
            (Some(p), Some(e)) => parts.push((cut(&img, p), cut(&img, e))),
            _ => return Err(format!("{key}: no {c} hold piece and end")),
        }
    }
    let col = parts.iter().flat_map(|(p, e)| [p.width(), e.width()]).max().unwrap_or(1);
    let tall = parts.iter().map(|(_, e)| e.height()).max().unwrap_or(1).max(1);
    let mut strip = image::RgbaImage::new(col * 8, tall);
    for (i, (p, e)) in parts.iter().enumerate() {
        let body = image::imageops::resize(p, p.width(), tall, image::imageops::FilterType::Triangle);
        image::imageops::overlay(&mut strip, &body, ((i as u32 * 2) * col + (col - p.width()) / 2) as i64, 0);
        image::imageops::overlay(&mut strip, e, ((i as u32 * 2 + 1) * col + (col - e.width()) / 2) as i64, 0);
    }

    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect();
    let style = format!("rm-skin-{safe}");
    let dir = out.join("images/rmskins");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let sheet_key = if rgb {
        img.save(dir.join(format!("{safe}.png"))).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(format!("{safe}.xml")), &text).map_err(|e| e.to_string())?;
        format!("rmskins/{safe}")
    } else {
        key.to_owned()
    };
    strip.save(dir.join(format!("{safe}_hold.png"))).map_err(|e| e.to_string())?;

    // The engine places receptors V-Slice's way, by the sheet's first frame,
    // and notes on the lane (2 px left of its centre, their top 28.6 px under
    // the strumline's). Psych and Codename put a note right on its receptor,
    // so the receptors are moved there.
    let first = sf.first().map_or((235.0, 230.0), |f| (f.frame_w, f.frame_h));
    let note_h = find(&frames, &[notes[0].clone()]).map_or(first.1, |f| f.frame_h);
    let off = [(78.6 - first.0 * 0.7 / 2.0).round(), (28.6 + (note_h - first.1) * 0.7 / 2.0).round()];
    let prefix = |p: &str| serde_json::json!({ "prefix": p });
    let mut note = serde_json::Map::new();
    let mut strum = serde_json::Map::new();
    for i in 0..4 {
        note.insert(DIRS[i].into(), prefix(&notes[i]));
        strum.insert(format!("{}Static", DIRS[i]), prefix(&statics[i]));
        strum.insert(format!("{}Press", DIRS[i]), prefix(&presses[i]));
        strum.insert(format!("{}Confirm", DIRS[i]), prefix(&confirms[i]));
        strum.insert(format!("{}ConfirmHold", DIRS[i]), prefix(&confirms[i]));
    }
    let json = serde_json::json!({
        "version": "1.1.0",
        "name": id,
        "author": "RM Engine (converted)",
        "fallback": "funkin",
        "assets": {
            "note": { "assetPath": sheet_key.clone(), "scale": 0.7, "data": note },
            "noteStrumline": { "assetPath": strum_text.as_ref().and(strum_key).map(str::to_owned).unwrap_or_else(|| sheet_key.clone()), "scale": 0.7, "offsets": off, "data": strum },
            "holdNote": { "assetPath": format!("rmskins/{safe}_hold"), "scale": 0.7, "data": {} }
        }
    });
    let path = out.join("data/notestyles").join(format!("{style}.json"));
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&path, serde_json::to_string_pretty(&json).unwrap()).map_err(|e| e.to_string())?;
    Ok(style)
}

#[cfg(test)]
mod tests {
    #[test]
    fn sheet_becomes_a_style() {
        let dir = std::env::temp_dir().join(format!("rm_skin_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("images/notes")).unwrap();
        let mut xml = String::from("<TextureAtlas imagePath=\"x.png\">\n");
        let mut k = 0;
        let mut add = |n: &str| {
            xml.push_str(&format!("<SubTexture name=\"{n}0000\" x=\"{}\" y=\"0\" width=\"10\" height=\"10\"/>\n", k * 10));
            k += 1;
        };
        for (c, d) in super::COLOURS.iter().zip(super::DIRS) {
            add(c);
            add(&format!("{c} hold piece"));
            add(&if *c == "purple" { "pruple end hold".to_owned() } else { format!("{c} hold end") });
            add(&format!("arrow{}", d.to_uppercase()));
            add(&format!("{d} press"));
            add(&format!("{d} confirm"));
        }
        xml.push_str("</TextureAtlas>");
        std::fs::write(dir.join("images/notes/sk.xml"), xml).unwrap();
        image::RgbaImage::from_pixel(240, 10, image::Rgba([255, 0, 0, 255])).save(dir.join("images/notes/sk.png")).unwrap();
        let id = super::sparrow_style(&dir, "My Skin", "notes/sk", true).unwrap();
        assert_eq!(id, "rm-skin-my-skin");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("data/notestyles/rm-skin-my-skin.json")).unwrap()).unwrap();
        assert_eq!(v["assets"]["note"]["data"]["left"]["prefix"], "purple0");
        assert_eq!(v["assets"]["noteStrumline"]["data"]["upStatic"]["prefix"], "arrowUP");
        assert_eq!(v["assets"]["note"]["assetPath"], "rmskins/my-skin");
        let strip = image::open(dir.join("images/rmskins/my-skin_hold.png")).unwrap();
        assert_eq!((strip.width(), strip.height()), (80, 10));
        // Recoloured with the purple palette (red channel weighs the body colour).
        let sheet = image::open(dir.join("images/rmskins/my-skin.png")).unwrap().to_rgba8();
        assert_eq!(sheet.get_pixel(0, 0).0, [0xC2, 0x4B, 0x99, 255]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
