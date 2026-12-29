//! Psych and Codename Engine note sheets (Sparrow, `NOTE_assets` layout:
//! `purple0`, `arrowLEFT`, `left press`, `purple hold piece`, ...) as note
//! styles. The style (`data/notestyles/<id>.json`, over `funkin`) only names
//! the sheet and its frames: the engine reads the sheet itself, holds the
//! Psych way (`holdNote.sparrow`) and, for sheets drawn for Psych's RGB
//! shader, colours it as it loads (`note.rgb`). Nothing is copied or baked.

use std::path::Path;

use crate::gfx::atlas::{parse_sparrow, Frame};

const COLOURS: [&str; 4] = ["purple", "blue", "green", "red"];
const DIRS: [&str; 4] = ["left", "down", "up", "right"];

use crate::settings::PSYCH_ARROW_RGB as PSYCH_RGB;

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
    (0..4)
        .find(|&i| n.starts_with(COLOURS[i]) || n.starts_with(DIRS[i]) || (i == 0 && n.starts_with("pruple")))
        // A splash: `note splash purple 1`.
        .or_else(|| (0..4).find(|&i| n.contains(&format!(" {} ", COLOURS[i]))))
}

/// Psych's `arrowRGBPixel`.
const PSYCH_RGB_PIXEL: [[u32; 3]; 4] = [[0xE276FF, 0xFFF9FF, 0x60008D], [0x3DCAFF, 0xF4FFFF, 0x003060], [0x71E300, 0xF6FFE6, 0x003100], [0xFF884E, 0xFFFAF5, 0x6C0000]];

/// A pixel song's `arrowSkin`: Psych's grids `images/pixelUI/<key>.png` (4
/// across, 5 down: receptors, notes, two pressed rows' and two confirm rows'
/// frames) and `<key>ENDS.png` (hold pieces over their ends), as a note style
/// over `pixel`. The grids get a frame list beside them.
pub fn pixel_style(out: &Path, id: &str, key: &str, rgb: bool) -> Result<String, String> {
    use serde_json::json;
    let sheet = |k: &str, rows: u32, name: &dyn Fn(usize, usize) -> Vec<String>| -> Result<(String, f32, f32), String> {
        let k = format!("pixelUI/{k}");
        let png = out.join("images").join(format!("{k}.png"));
        let (w, h) = image::image_dimensions(&png).map_err(|e| format!("{k}.png: {e}"))?;
        let (fw, fh) = (w / 4, h / rows);
        let mut xml = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<TextureAtlas imagePath=\"{}.png\">\n", k.rsplit('/').next().unwrap_or(&k));
        for row in 0..rows as usize {
            for col in 0..4 {
                for n in name(row, col) {
                    xml.push_str(&format!("\t<SubTexture name=\"{n}\" x=\"{}\" y=\"{}\" width=\"{fw}\" height=\"{fh}\"/>\n", col as u32 * fw, row as u32 * fh));
                }
            }
        }
        xml.push_str("</TextureAtlas>\n");
        std::fs::write(png.with_extension("xml"), xml).map_err(|e| e.to_string())?;
        Ok((k, fw as f32, fh as f32))
    };
    // Pressed plays the note's row then the third; confirm the last two.
    let (notes, fw, _) = sheet(key, 5, &|row, i| {
        let (c, d) = (COLOURS[i], DIRS[i]);
        match row {
            0 => vec![format!("arrow{}0000", d.to_uppercase())],
            1 => vec![format!("{c}0000"), format!("{d} press0000")],
            2 => vec![format!("{d} press0001")],
            3 => vec![format!("{d} confirm0000")],
            _ => vec![format!("{d} confirm0001")],
        }
    })?;
    let (ends, ..) = sheet(&format!("{key}ENDS"), 2, &|row, i| vec![format!("{} hold {}0000", COLOURS[i], if row == 0 { "piece" } else { "end" })])?;
    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect();
    let style = format!("rm-skin-{safe}");
    let (mut note, mut strums, mut hold) = (json!({}), json!({}), json!({}));
    for i in 0..4 {
        let (c, d) = (COLOURS[i], DIRS[i]);
        note[d] = json!({ "prefix": format!("{c}0") });
        hold[d] = json!({ "piece": format!("{c} hold piece"), "end": format!("{c} hold end") });
        strums[format!("{d}Static")] = json!({ "prefix": format!("arrow{}", d.to_uppercase()) });
        strums[format!("{d}Press")] = json!({ "prefix": format!("{d} press") });
        for k in ["Confirm", "ConfirmHold"] {
            strums[format!("{d}{k}")] = json!({ "prefix": format!("{d} confirm") });
        }
    }
    // As in `write_style`: the receptor right under its notes, 6 times as big.
    let off = [(78.6 - fw * 6.0 / 2.0).round(), 29.0];
    let mut note = json!({ "assetPath": notes, "scale": 6.0, "isPixel": true, "data": note });
    if rgb {
        note["rgb"] = json!(PSYCH_RGB_PIXEL);
    }
    let whole = json!({
        "version": "1.1.0",
        "name": id,
        "author": "RM Engine",
        "fallback": "pixel",
        "assets": {
            "note": note,
            "noteStrumline": { "assetPath": notes, "scale": 6.0, "isPixel": true, "offsets": off, "data": strums },
            "holdNote": { "assetPath": ends, "scale": 6.0, "isPixel": true, "sparrow": true, "data": hold }
        }
    });
    let path = out.join("data/notestyles").join(format!("{style}.json"));
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&path, serde_json::to_string_pretty(&whole).unwrap()).map_err(|e| e.to_string())?;
    Ok(style)
}

/// A Psych chart's `splashSkin` (`images/<key>.png`/`.xml`, with its `.json`
/// or `.txt`) as the note splashes of a note style: added to `style` if the
/// song has one already, else to a new one over `fallback`. Returns the style.
pub fn splash_style(out: &Path, style: Option<&str>, fallback: &str, key: &str, rgb: bool) -> Result<String, String> {
    use serde_json::{json, Value};
    let file = |ext: &str| std::fs::read_to_string(out.join("images").join(format!("{key}.{ext}")));
    let frames = parse_sparrow(&file("xml").map_err(|e| format!("{key}.xml: {e}"))?);
    let num = |v: Option<&Value>, d: f64| v.and_then(Value::as_f64).unwrap_or(d);
    // Per lane: each variant's frame prefix and offset.
    let mut lanes: [Vec<(String, [f64; 2])>; 4] = Default::default();
    let (mut fps, mut scale, mut rgb) = ([22.0, 26.0], 1.0, rgb);
    if let Some(cfg) = file("json").ok().and_then(|t| crate::psych::parse_json(&t).ok()) {
        scale = num(cfg.get("scale"), 1.0);
        rgb &= cfg.get("allowRGB").and_then(Value::as_bool).unwrap_or(true);
        let mut anims: Vec<&Value> = cfg.get("animations").and_then(Value::as_object).into_iter().flat_map(|m| m.values()).collect();
        anims.sort_by_key(|a| num(a.get("noteData"), 0.0) as i64);
        for a in anims {
            let lane = (num(a.get("noteData"), 0.0) as i64).rem_euclid(4) as usize;
            let at = |k: &str, i: usize, d: f64| num(a.get(k).and_then(|o| o.get(i)), d);
            fps = [at("fps", 0, 22.0), at("fps", 1, 26.0)];
            if let Some(p) = a.get("prefix").and_then(Value::as_str) {
                lanes[lane].push((p.to_owned(), [at("offsets", 0, 0.0), at("offsets", 1, 0.0)]));
            }
        }
    } else {
        // 0.7's `.txt`: the animations' name, the frame rates, then an offset for each.
        let txt = file("txt").unwrap_or_default();
        let mut lines = txt.lines().map(str::trim);
        let name = lines.next().filter(|n| !n.is_empty()).unwrap_or("note splash").to_owned();
        let two = |l: &str, d: [f64; 2]| {
            let mut v = l.split_whitespace().map(|x| x.parse().ok());
            [v.next().flatten().unwrap_or(d[0]), v.next().flatten().unwrap_or(d[1])]
        };
        if let Some(l) = lines.next() {
            fps = two(l, fps);
        }
        let mut offs: Vec<[f64; 2]> = lines.filter(|l| !l.is_empty()).map(|l| two(l, [0.0; 2])).collect();
        if offs.is_empty() {
            offs.push([0.0; 2]);
        }
        for n in 0.. {
            let want = COLOURS.map(|c| format!("{name} {c} {}", n + 1));
            if !want.iter().all(|w| frames.iter().any(|f| f.name.starts_with(w.as_str()))) {
                break;
            }
            for (i, w) in want.into_iter().enumerate() {
                lanes[i].push((w, offs[(n * 4 + i) % offs.len()]));
            }
        }
    }
    if lanes.iter().any(Vec::is_empty) {
        return Err(format!("{key}: no splash for some directions"));
    }
    // Psych puts the picture's corner 0.95 and 1 note widths (112) up and
    // left of the receptor's (110 px across), less 10 px and its own offset.
    let corner = |o: [f64; 2]| json!([-55.0 - 112.0 * 0.95 - 10.0 - o[0], -55.0 - 112.0 - 10.0 - o[1]]);
    let mut data = json!({ "enabled": true, "framerateDefault": (fps[0] + fps[1]) / 2.0, "framerateVariance": ((fps[1] - fps[0]) / 2.0).round() });
    for (d, v) in DIRS.iter().zip(&lanes) {
        data[format!("{d}Splashes")] = v.iter().map(|(p, o)| json!({ "prefix": p, "corner": corner(*o) })).collect();
    }
    // Psych's Splash Opacity is 60% unless the player changes it.
    let mut splash = json!({ "assetPath": key, "scale": scale, "alpha": 0.6, "data": data });
    if rgb {
        splash["rgb"] = json!(PSYCH_RGB);
    }
    let id = style.map(str::to_owned).unwrap_or_else(|| {
        let safe: String = key.rsplit('/').next().unwrap_or(key).chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect();
        format!("rm-splash-{safe}")
    });
    let path = out.join("data/notestyles").join(format!("{id}.json"));
    let mut whole = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({ "version": "1.1.0", "name": key, "author": "RM Engine", "fallback": fallback, "assets": {} }));
    whole["assets"]["noteSplash"] = splash;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&path, serde_json::to_string_pretty(&whole).unwrap()).map_err(|e| e.to_string())?;
    Ok(id)
}

/// Make note style `id` from the converted mod's sheet `images/<key>.png`/`.xml`
/// (`key` without extension, forward slashes). `rgb`: the sheet is drawn for
/// Psych's RGB shader, so its notes take Psych's default colours.
/// Returns the style id, or why it couldn't.
pub fn sparrow_style(out: &Path, id: &str, key: &str, rgb: bool) -> Result<String, String> {
    sparrow_style_with(out, id, key, None, rgb)
}

/// [`sparrow_style`] with the receptors from another sheet (`strum_key`).
pub fn sparrow_style_with(out: &Path, id: &str, key: &str, strum_key: Option<&str>, rgb: bool) -> Result<String, String> {
    let xml = out.join("images").join(format!("{key}.xml"));
    let text = std::fs::read_to_string(&xml).map_err(|e| format!("{key}.xml: {e}"))?;
    let strum = match strum_key {
        Some(k) if k != key => Some((std::fs::read_to_string(out.join("images").join(format!("{k}.xml"))).map_err(|e| format!("{k}.xml: {e}"))?, k.to_owned())),
        _ => None,
    };
    let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect();
    let style = format!("rm-skin-{safe}");
    write_style(out, &style, id, key, &text, strum, rgb.then_some(PSYCH_RGB))?;
    Ok(style)
}

/// The player's own note skin (Options > NOTE SKIN): note style `style` in
/// `out` naming sheet `sheet_key` (an image key, e.g.
/// `psych:noteSkins/NOTE_assets`), coloured with `palette` (Psych's
/// `arrowRGB`) when the sheet is drawn for Psych's RGB shader.
pub fn user_style(out: &Path, style: &str, name: &str, sheet_key: &str, xml: &str, palette: Option<[[u32; 3]; 4]>) -> Result<(), String> {
    write_style(out, style, name, sheet_key, xml, None, palette)?;
    // The style's own folder, where the game reads it.
    let to = out.join("skins").join(style);
    std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    std::fs::rename(out.join("data/notestyles").join(format!("{style}.json")), to.join("skin.json")).map_err(|e| e.to_string())
}

/// Write note style `style` for sheet `sheet_key` (its XML `text`).
/// `strum`: receptors from another sheet (its XML and key).
fn write_style(out: &Path, style: &str, name: &str, sheet_key: &str, text: &str, strum: Option<(String, String)>, palette: Option<[[u32; 3]; 4]>) -> Result<(), String> {
    let key = sheet_key;
    let frames = parse_sparrow(text);
    let s = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
    let strum_frames = strum.as_ref().map(|(t, _)| parse_sparrow(t));
    let sf: &[Frame] = strum_frames.as_deref().unwrap_or(&frames);
    let mut notes = Vec::new();
    let mut statics = Vec::new();
    let mut presses = Vec::new();
    let mut confirms = Vec::new();
    let mut holds = Vec::new();
    for i in 0..4 {
        let (c, d, up) = (COLOURS[i], DIRS[i], DIRS[i].to_uppercase());
        notes.push(have(&frames, &s(&[&format!("{c}0"), &format!("{c} instance"), &format!("{c}Scroll"), c])).ok_or_else(|| format!("{key}: no {c} note frames"))?);
        statics.push(have(sf, &s(&[&format!("arrow{up}"), &format!("arrow static instance {}", i + 1), &format!("{d} static")])).ok_or_else(|| format!("{key}: no {d} receptor frames"))?);
        presses.push(have(sf, &s(&[&format!("{d} press"), &format!("{d} pressed")])).unwrap_or_else(|| statics[i].clone()));
        confirms.push(have(sf, &s(&[&format!("{d} confirm")])).unwrap_or_else(|| presses[i].clone()));
        // A hold's piece and end, by their exact frame names.
        let piece = find(&frames, &s(&[&format!("{c} hold piece"), &format!("{c}Hold0"), &format!("{c} hold0")]));
        let end = find(&frames, &s(&[&format!("{c} hold end"), &format!("{c} end hold"), &format!("{c}HoldEnd"), if i == 0 { "pruple end hold" } else { "\u{0}" }]));
        match (piece, end) {
            (Some(p), Some(e)) => holds.push((p.name.clone(), e.name.clone())),
            _ => return Err(format!("{key}: no {c} hold piece and end")),
        }
    }

    // The engine places receptors V-Slice's way, by the sheet's first frame,
    // and notes on the lane (2 px left of its centre, their top 28.6 px under
    // the strumline's). Psych and Codename put a note right on its receptor,
    // so the receptors are moved there.
    let first = sf.first().map_or((235.0, 230.0), |f| (f.frame_w, f.frame_h));
    let note_h = find(&frames, &[notes[0].clone()]).map_or(first.1, |f| f.frame_h);
    let off = [(78.6 - first.0 * 0.7 / 2.0).round(), (28.6 + (note_h - first.1) * 0.7 / 2.0).round()];
    let prefix = |p: &str| serde_json::json!({ "prefix": p });
    let mut note = serde_json::Map::new();
    let mut strums = serde_json::Map::new();
    let mut hold = serde_json::Map::new();
    for i in 0..4 {
        note.insert(DIRS[i].into(), prefix(&notes[i]));
        strums.insert(format!("{}Static", DIRS[i]), prefix(&statics[i]));
        strums.insert(format!("{}Press", DIRS[i]), prefix(&presses[i]));
        strums.insert(format!("{}Confirm", DIRS[i]), prefix(&confirms[i]));
        strums.insert(format!("{}ConfirmHold", DIRS[i]), prefix(&confirms[i]));
        hold.insert(DIRS[i].into(), serde_json::json!({ "piece": holds[i].0, "end": holds[i].1 }));
    }
    let mut note = serde_json::json!({ "assetPath": key, "scale": 0.7, "data": note });
    if let Some(pal) = palette {
        note["rgb"] = serde_json::json!(pal);
    }
    let json = serde_json::json!({
        "version": "1.1.0",
        "name": name,
        "author": "RM Engine",
        "fallback": "funkin",
        "assets": {
            "note": note,
            "noteStrumline": { "assetPath": strum.as_ref().map(|(_, k)| k.clone()).unwrap_or_else(|| key.to_owned()), "scale": 0.7, "offsets": off, "data": strums },
            "holdNote": { "assetPath": key, "scale": 0.7, "sparrow": true, "data": hold }
        }
    });
    let path = out.join("data/notestyles").join(format!("{style}.json"));
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(&path, serde_json::to_string_pretty(&json).unwrap()).map_err(|e| e.to_string())?;
    Ok(())
}

/// A sheet drawn for Psych's RGB shader, coloured: per direction, its notes,
/// holds and pressed / confirm receptors take that direction's palette
/// (static receptors stay grey), as Psych's shader draws them. Art several
/// directions share is copied first, so each takes its own colours; the
/// returned XML points at the copies.
pub fn recolour_sheet(img: image::RgbaImage, xml: &str, palette: [[u32; 3]; 4]) -> (image::RgbaImage, String) {
    let (mut img, text) = split_shared(img, xml);
    let mut done = std::collections::HashSet::new();
    for f in &parse_sparrow(&text) {
        let Some(d) = dir_of(&f.name) else { continue };
        if f.name.to_lowercase().starts_with("arrow") {
            continue;
        }
        let (x, y) = (f.x.max(0.0) as u32, f.y.max(0.0) as u32);
        if !done.insert((x, y, f.w as u32, f.h as u32)) {
            continue;
        }
        let (sw, sh) = if f.rotated { (f.h as u32, f.w as u32) } else { (f.w as u32, f.h as u32) };
        let sw = sw.min(img.width().saturating_sub(x));
        let sh = sh.min(img.height().saturating_sub(y));
        let mut part = image::imageops::crop_imm(&img, x, y, sw, sh).to_image();
        recolor(&mut part, palette[d]);
        image::imageops::replace(&mut img, &part, x as i64, y as i64);
    }
    (img, text)
}

/// Is this sheet drawn for Psych's RGB shader? Its notes are then the same
/// red / green / blue code in every direction, where a coloured sheet's
/// purple and red notes differ.
pub fn is_rgb_sheet(xml: &str, png: &[u8]) -> bool {
    let frames = parse_sparrow(xml);
    let Ok(img) = image::load_from_memory(png).map(|i| i.to_rgba8()) else { return false };
    let mean = |c: &str| -> Option<[f32; 3]> {
        let f = find(&frames, &[format!("{c}0"), format!("{c} instance"), c.to_owned()])?;
        let part = cut(&img, f);
        let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
        for p in part.pixels().filter(|p| p.0[3] > 200) {
            for k in 0..3 {
                sum[k] += p.0[k] as f32;
            }
            n += 1.0;
        }
        (n > 0.0).then(|| sum.map(|v| v / n))
    };
    match (mean("purple"), mean("red")) {
        (Some(a), Some(b)) => (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>() < 30.0,
        _ => false,
    }
}

/// Give each direction its own copy of art that frames of several directions
/// share (it would otherwise take one direction's colours, or be recoloured
/// twice): the copies go in rows under the sheet, and the XML points there.
fn split_shared(img: image::RgbaImage, text: &str) -> (image::RgbaImage, String) {
    let frames = parse_sparrow(text);
    let region = |f: &Frame| (f.x as u32, f.y as u32, f.w as u32, f.h as u32, f.rotated);
    // The first direction to use a region keeps it.
    let mut owner: std::collections::HashMap<_, usize> = std::collections::HashMap::new();
    // (region, direction) -> the copy's position.
    let mut copies: Vec<((u32, u32, u32, u32, bool), usize)> = vec![];
    for f in &frames {
        let Some(d) = dir_of(&f.name) else { continue };
        if f.name.to_lowercase().starts_with("arrow") {
            continue;
        }
        let r = region(f);
        let o = *owner.entry(r).or_insert(d);
        if o != d && !copies.contains(&(r, d)) {
            copies.push((r, d));
        }
    }
    if copies.is_empty() {
        return (img, text.to_owned());
    }
    // Pack the copies in rows under the sheet.
    let width = img.width();
    let mut spots = std::collections::HashMap::new();
    let (mut x, mut y, mut row_h) = (0u32, img.height() + 2, 0u32);
    for &(r, d) in &copies {
        let (sw, sh) = if r.4 { (r.3, r.2) } else { (r.2, r.3) };
        if x + sw > width && x > 0 {
            x = 0;
            y += row_h + 2;
            row_h = 0;
        }
        spots.insert((r, d), (x, y));
        x += sw + 2;
        row_h = row_h.max(sh);
    }
    let mut out = image::RgbaImage::new(width.max(x), y + row_h);
    image::imageops::replace(&mut out, &img, 0, 0);
    for (&(r, _), &(cx, cy)) in &spots {
        let (sw, sh) = if r.4 { (r.3, r.2) } else { (r.2, r.3) };
        let sw = sw.min(img.width().saturating_sub(r.0));
        let sh = sh.min(img.height().saturating_sub(r.1));
        let part = image::imageops::crop_imm(&img, r.0, r.1, sw, sh).to_image();
        image::imageops::replace(&mut out, &part, cx as i64, cy as i64);
    }
    // Point each copied frame at its copy.
    let mut lines = vec![];
    for line in text.lines() {
        let moved = frames.iter().find(|f| line.contains(&format!("name=\"{}\"", f.name))).and_then(|f| {
            let d = dir_of(&f.name)?;
            spots.get(&(region(f), d))
        });
        match moved {
            Some(&(cx, cy)) => lines.push(set_attr(&set_attr(line, "x", cx), "y", cy)),
            None => lines.push(line.to_owned()),
        }
    }
    (out, lines.join("\n"))
}

/// `line` with XML attribute `attr`'s value set to `v`.
fn set_attr(line: &str, attr: &str, v: u32) -> String {
    let pat = format!(" {attr}=\"");
    let Some(i) = line.find(&pat) else { return line.to_owned() };
    let start = i + pat.len();
    let Some(len) = line[start..].find('"') else { return line.to_owned() };
    format!("{}{v}{}", &line[..start], &line[start + len..])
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
        // The style names the mod's own sheet: nothing copied.
        assert_eq!(v["assets"]["note"]["assetPath"], "notes/sk");
        assert_eq!(v["assets"]["note"]["rgb"][0][0], 0xC24B99);
        assert_eq!(v["assets"]["holdNote"]["sparrow"], true);
        assert_eq!(v["assets"]["holdNote"]["data"]["left"]["end"], "pruple end hold0000");
        assert_eq!(v["assets"]["holdNote"]["data"]["down"]["piece"], "blue hold piece0000");
        assert!(!dir.join("images/rmskins").exists());
        // Coloured as it loads: the purple palette (red weighs the body colour).
        let (img, _) = super::recolour_sheet(image::open(dir.join("images/notes/sk.png")).unwrap().to_rgba8(), &std::fs::read_to_string(dir.join("images/notes/sk.xml")).unwrap(), crate::settings::PSYCH_ARROW_RGB);
        assert_eq!(img.get_pixel(0, 0).0, [0xC2, 0x4B, 0x99, 255]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod split_tests {
    #[test]
    fn shared_holds_get_a_copy_each() {
        let xml = "<TextureAtlas imagePath=\"x.png\">\n<SubTexture name=\"purple hold piece0000\" x=\"0\" y=\"0\" width=\"4\" height=\"4\"/>\n<SubTexture name=\"blue hold piece0000\" x=\"0\" y=\"0\" width=\"4\" height=\"4\"/>\n</TextureAtlas>";
        let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]));
        let (out, text) = super::split_shared(img, xml);
        assert!(out.height() > 8);
        let frames = crate::gfx::atlas::parse_sparrow(&text);
        let blue = frames.iter().find(|f| f.name.starts_with("blue")).unwrap();
        assert!(blue.y >= 8.0, "{text}");
        assert_eq!(out.get_pixel(blue.x as u32, blue.y as u32).0, [255, 0, 0, 255]);
        let purple = frames.iter().find(|f| f.name.starts_with("purple")).unwrap();
        assert_eq!((purple.x, purple.y), (0.0, 0.0));
    }
}
