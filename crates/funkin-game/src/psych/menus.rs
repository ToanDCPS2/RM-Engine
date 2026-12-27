//! Story weeks → levels, and the menu art a Psych mod replaces: the title
//! girlfriend and logo, main menu buttons, menu music, plus freeplay pixel
//! icons made from health icons and the mod's icon.

use std::fs;

use image::{Rgba, RgbaImage};
use serde_json::{json, Value};

use super::character::{first_frame, pair, sheet};
use super::{num, song_path, text, Ctx};

/// A week's `difficulties` ("" is Easy, Normal, Hard), as ids.
pub fn week_difficulties(w: &Value) -> Vec<String> {
    let list: Vec<String> = w.get("difficulties").map(text).unwrap_or_default().split(',').map(|d| d.trim().to_lowercase()).filter(|d| !d.is_empty()).collect();
    if list.is_empty() {
        vec!["easy".into(), "normal".into(), "hard".into()]
    } else {
        list
    }
}

/// Psych's built-in story menu characters, by V-Slice prop.
pub(crate) fn base_menu_prop(ctx: &Ctx, name: &str) -> Option<Value> {
    let vs = match name {
        "dad" | "bf" | "gf" | "spooky" | "pico" | "mom" | "parents-xmas" | "senpai" | "tankman" => name,
        _ => return None,
    };
    let want = format!("storymenu/props/{vs}");
    // The base assets may be packed: list and read them through the vfs.
    let dir = ctx.base.join("weeks");
    let mut files: Vec<_> = funkin_core::vfs::read_dir(&dir).ok()?.into_iter().filter(|e| !e.is_dir && e.name.ends_with(".json")).map(|e| e.path).collect();
    files.sort();
    files.into_iter().filter_map(|p| funkin_core::vfs::read_to_string(&p).ok()).filter_map(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()).find_map(|l| {
        l.get("props")?.as_array()?.iter().find(|p| p.get("assetPath").and_then(Value::as_str) == Some(want.as_str())).cloned()
    })
}

/// Psych `MenuCharacter`: `images/menucharacters/<name>.json`.
fn mod_menu_prop(ctx: &mut Ctx, name: &str, slot: usize, index: usize) -> Option<Value> {
    let j = super::read_json(&ctx.src.join("images/menucharacters").join(format!("{name}.json")))?;
    let image = format!("menucharacters/{}", j.get("image").map(text).unwrap_or_default());
    let sh = sheet(ctx, &image, None)?;
    let idle = j.get("idle_anim").map(text).unwrap_or_default();
    let confirm = j.get("confirm_anim").map(text).filter(|c| !c.is_empty() && *c != idle);
    first_frame(&sh.frames, &idle, &[])?;
    let pos = pair(j.get("position"), [0.0, 0.0]);
    // Psych: x = 320 (slot + 1) - 150, y = 70, less `position` (the offset);
    // both engines scale about the idle's centre.
    let x = 320.0 * (slot as f64 - index as f64) + 170.0 - pos[0];
    let y = 70.0 - pos[1];
    let mut anims = vec![json!({ "name": "idle", "prefix": idle, "frameRate": 24, "looped": true })];
    if let Some(c) = confirm {
        anims.push(json!({ "name": "confirm", "prefix": c, "frameRate": 24, "looped": false }));
    }
    Some(json!({
        "assetPath": image,
        "scale": j.get("scale").and_then(num).unwrap_or(1.0),
        "offsets": [x, y],
        "flipX": j.get("flipX").and_then(Value::as_bool).unwrap_or(false),
        "danceEvery": 0,
        "startingAnimation": "idle",
        "animations": anims,
    }))
}

/// Write `data/levels/<id>.json`. Returns the songs it holds.
pub fn convert_week(ctx: &mut Ctx, id: &str, w: &Value, converted: &[String]) -> Result<Vec<String>, String> {
    let songs: Vec<String> = w
        .get("songs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.get(0).map(text))
        .map(|n| song_path(&n))
        .filter(|s| converted.contains(s))
        .collect();
    if songs.is_empty() {
        return Err("none of its songs could be converted".into());
    }
    let title = if ctx.mod_images.contains(&format!("storymenu/{id}")) {
        format!("storymenu/{id}")
    } else {
        ctx.note("Weeks", format!("{id}: no storymenu/{id}.png title"));
        String::new()
    };
    let bg_name = w.get("weekBackground").map(text).unwrap_or_default();
    let bg_key = format!("menubackgrounds/menu_{bg_name}");
    // Psych finds it on Windows whatever its case (`annie` for `menu_Annie.png`).
    let found = ctx.mod_images.iter().find(|k| **k == bg_key).or_else(|| ctx.mod_images.iter().find(|k| k.eq_ignore_ascii_case(&bg_key)));
    let background = match found {
        Some(k) if !bg_name.is_empty() => k.clone(),
        _ => "#F9CF51".to_owned(),
    };
    let mut props = vec![];
    for (slot, name) in w.get("weekCharacters").and_then(Value::as_array).into_iter().flatten().map(text).enumerate() {
        if name.trim().is_empty() {
            continue;
        }
        let index = props.len();
        let prop = mod_menu_prop(ctx, &name, slot, index).or_else(|| {
            base_menu_prop(ctx, &name).map(|mut p| {
                // Base props are placed for their own slot.
                if let Some(x) = p.pointer_mut("/offsets/0") {
                    *x = json!(x.as_f64().unwrap_or(0.0) + 320.0 * (slot as f64 - index as f64));
                }
                p
            })
        });
        match prop {
            Some(p) => props.push(p),
            None => ctx.note("Weeks", format!("{id}: story menu character \"{name}\" not found")),
        }
    }
    let name = w.get("storyName").map(text).filter(|n| !n.trim().is_empty()).or_else(|| w.get("weekName").map(text)).unwrap_or_else(|| id.to_owned());
    let mut level = json!({
        "version": "1.0.0",
        "name": name,
        "titleAsset": title,
        "songs": songs,
        "visible": !w.get("hideStoryMode").and_then(Value::as_bool).unwrap_or(false),
        "background": background,
        "props": props,
        "clearProps": true,
    });
    let flag = |k: &str| w.get(k).and_then(Value::as_bool);
    if flag("hideFreeplay") == Some(true) {
        level["freeplay"] = json!(false);
    }
    // `weekIsLocked`: closed until the week before it is finished.
    let before = w.get("weekBefore").map(text).unwrap_or_default();
    if flag("startUnlocked") == Some(false) && !before.trim().is_empty() {
        level["unlockAfter"] = json!(before.trim());
        if flag("hiddenUntilUnlocked") == Some(true) {
            level["hiddenUntilUnlocked"] = json!(true);
        }
    }
    level["difficulties"] = json!(week_difficulties(w));
    // `["Song", "icon", [r, g, b]]`: the icon beside the song in freeplay.
    let mut icons = serde_json::Map::new();
    for s in w.get("songs").and_then(Value::as_array).into_iter().flatten() {
        let (Some(song), Some(icon)) = (s.get(0).map(text), s.get(1).map(text)) else { continue };
        let (song, icon) = (song_path(&song), icon.trim().to_owned());
        // Older weeks name the picture, `icon-bf`.
        let icon = icon.strip_prefix("icon-").unwrap_or(&icon).to_owned();
        if songs.contains(&song) && !icon.is_empty() && pixel_icon(ctx, &icon, &icon) {
            icons.insert(song, json!(icon));
        }
    }
    if !icons.is_empty() {
        level["icons"] = Value::Object(icons);
    }
    super::write_json(&ctx.out.join("data/levels").join(format!("{id}.json")), &level)?;
    Ok(songs)
}

/// Songs without a week still need a level. Psych's freeplay lists only the
/// songs of weeks, so `listed` is for a mod that has none.
pub fn hidden_level(ctx: &mut Ctx, songs: &[String], listed: bool) -> Result<(), String> {
    let id = format!("{}-songs", song_path(&ctx.title));
    let mut level = json!({ "version": "1.0.0", "name": ctx.title, "titleAsset": "", "songs": songs, "visible": false, "background": "#F9CF51", "props": [] });
    if !listed {
        level["freeplay"] = json!(false);
    }
    super::write_json(&ctx.out.join("data/levels").join(format!("{id}.json")), &level)
}

/// Rename `name="<from>...` frame prefixes in a Sparrow XML.
fn rename_frames(xml: &str, renames: &[(String, String)]) -> String {
    let mut out = xml.to_owned();
    for (from, to) in renames {
        out = out.replace(&format!("name=\"{from}"), &format!("name=\"{to}"));
    }
    out
}

/// Title, main menu and music replacements.
pub fn convert_menu_assets(ctx: &mut Ctx) {
    if let Ok(b) = fs::read(ctx.src.join("data/credits.txt")) {
        let list = crate::menus::mod_credits::from_psych(&String::from_utf8_lossy(&b));
        ctx.note("Menus", format!("credits: {} people, in the Credits menu", list.iter().filter(|e| !e.name.is_empty()).count()));
        ctx.rm_writes.push(("credits.json".into(), serde_json::to_vec_pretty(&list).unwrap_or_default()));
    }
    // Title girlfriend: ours plays the "gfDance" prefix; Psych reads it from gfDanceTitle.json.
    let title_json = super::read_json(&ctx.src.join("images/gfDanceTitle.json"));
    if ctx.mod_images.contains("gfDanceTitle") {
        let anim = title_json.as_ref().and_then(|j| j.get("animation")).map(text).filter(|a| !a.is_empty()).unwrap_or_else(|| "gfDance".into());
        let path = ctx.out.join("images/gfDanceTitle.xml");
        if anim != "gfDance" {
            if let Ok(xml) = fs::read_to_string(&path) {
                let _ = fs::write(&path, rename_frames(&xml, &[(anim, "gfDance".into())]));
            }
        }
        ctx.note("Menus", "title screen girlfriend replaced");
    }
    if ctx.mod_images.contains("logoBumpin") {
        ctx.note("Menus", "title logo replaced");
    }
    if let Some(j) = &title_json {
        // Psych's `titleX`, ... → the mod's `shared/title.json`.
        let at = |k: &str, d: f64| j.get(k).and_then(num).unwrap_or(d);
        let mut t = json!({
            "logo": [at("titlex", -150.0), at("titley", -100.0)],
            "girlfriend": [at("gfx", 512.0), at("gfy", 40.0)],
            "enter": [at("startx", 100.0), at("starty", 576.0)],
            "bpm": at("bpm", 102.0),
        });
        for k in ["dance_left", "dance_right"] {
            if let Some(l) = j.get(k).and_then(Value::as_array).filter(|l| !l.is_empty()) {
                t[k] = json!(l);
            }
        }
        if j.get("idle").and_then(Value::as_bool) == Some(true) {
            t["idle"] = json!(true);
        }
        let bg = j.get("backgroundSprite").map(text).unwrap_or_default();
        if !bg.trim().is_empty() {
            t["background"] = json!(bg.trim());
        }
        ctx.rm_writes.push(("shared/title.json".into(), serde_json::to_vec_pretty(&t).unwrap_or_default()));
        ctx.note("Menus", "title screen layout and menu tempo kept (shared/title.json)");
    }

    // Main menu buttons: Psych `mainmenu/menu_<name>` ("<name> basic" / "<name> white").
    for (psych, ours) in [("story_mode", "storymode"), ("freeplay", "freeplay"), ("credits", "credits"), ("options", "options"), ("donate", "merch")] {
        let key = format!("mainmenu/menu_{psych}");
        if !ctx.mod_images.contains(&key) {
            continue;
        }
        let (png, xml) = (ctx.out.join(format!("images/{key}.png")), ctx.out.join(format!("images/{key}.xml")));
        let Ok(text) = fs::read_to_string(&xml) else { continue };
        let renamed = rename_frames(&text, &[(format!("{psych} basic"), format!("{ours} idle")), (format!("{psych} white"), format!("{ours} selected"))]);
        let dst = ctx.out.join(format!("images/mainmenu/{ours}"));
        if super::copy_file(&png, &dst.with_extension("png")).is_ok() && fs::write(dst.with_extension("xml"), renamed).is_ok() {
            ctx.note("Menus", format!("main menu \"{ours}\" button replaced"));
        }
    }
    for bg in ["menuBG", "menuBGMagenta", "menuDesat"] {
        if ctx.mod_images.contains(bg) {
            ctx.note("Menus", format!("{bg} replaced"));
        }
    }

    // Music: Psych `music/<name>.ogg`, V-Slice `music/<name>/<name>.ogg`.
    for f in super::walk(&ctx.out.join("music")) {
        let Some(name) = f.strip_suffix(".ogg").filter(|n| !n.contains('/')) else { continue };
        let base_dir = ctx.base.join("shared/music").join(name);
        if !base_dir.join(format!("{name}.ogg")).is_file() && !funkin_core::vfs::is_file(&base_dir.join(format!("{name}.ogg"))) {
            continue;
        }
        let src = ctx.out.join("music").join(&f);
        let dst = ctx.out.join("music").join(name).join(format!("{name}.ogg"));
        if super::copy_file(&src, &dst).is_err() {
            continue;
        }
        if name == "freakyMenu" {
            // The title bops to the music's BPM.
            let bpm = title_json.as_ref().and_then(|j| j.get("bpm")).and_then(num).unwrap_or(102.0);
            let meta = json!({
                "version": "2.0.0", "songName": "Freaky Menu", "artist": ctx.title, "looped": true, "timeFormat": "ms",
                "timeChanges": [{ "t": 0, "bpm": bpm, "n": 4, "d": 4, "bt": [4, 4, 4, 4] }],
                "generatedBy": "RM Engine Psych Engine converter",
            });
            let _ = super::write_json(&dst.with_file_name("freakyMenu-metadata.json"), &meta);
        }
        ctx.note("Menus", format!("{name} music replaced"));
    }
}

/// Freeplay pixel icons for converted characters that have none, made by
/// pixelating the health icon's first frame.
pub fn pixel_icons(ctx: &mut Ctx, _songs: &[String]) {
    let chars: Vec<(String, String)> = ctx.characters.iter().map(|(id, c)| (id.clone(), c.health_icon.clone())).collect();
    for (id, icon) in chars {
        pixel_icon(ctx, &id, &icon);
    }
}

/// Make sure freeplay has a pixel icon for `id`, from the health icon `icon` if
/// neither the mod nor the game has one. False if there's none to show.
fn pixel_icon(ctx: &mut Ctx, id: &str, icon: &str) -> bool {
    let parts: Vec<&str> = id.split('-').collect();
    let exists = (1..=parts.len()).any(|n| {
        let rel = format!("images/freeplay/icons/{}pixel.png", parts[..n].join("-"));
        ctx.out.join(&rel).is_file() || ctx.base_file(&rel).is_some()
    });
    if exists {
        return true;
    }
    // An icon the game already has isn't copied over, so look in the mod too.
    let names = [format!("images/icons/icon-{icon}.png"), format!("images/icons/{icon}.png")];
    let Some(img) = names.iter().flat_map(|n| [ctx.out.join(n), ctx.src.join(n)]).find_map(|p| image::open(p).ok()) else { return false };
    let pixel = pixelate(&img.to_rgba8(), 32);
    let dst = ctx.out.join(format!("images/freeplay/icons/{id}pixel.png"));
    let made = dst.parent().is_some_and(|p| fs::create_dir_all(p).is_ok()) && pixel.save(&dst).is_ok();
    if made {
        ctx.note("Menus", format!("made a freeplay pixel icon for {id}"));
    }
    made
}

/// The first frame of a health icon strip, shrunk to fit `size` pixels,
/// with hard alpha, fewer colours and a dark outline.
pub fn pixelate(img: &RgbaImage, size: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let frames = if h > 0 && w >= h * 2 { (w as f32 / h as f32).round().max(1.0) as u32 } else { 1 };
    let cell = w / frames;
    // The opaque area of the first frame.
    let (mut x0, mut y0, mut x1, mut y1) = (cell, h, 0, 0);
    for y in 0..h {
        for x in 0..cell {
            if img.get_pixel(x, y)[3] > 32 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return RgbaImage::new(size + 2, size + 2);
    }
    let (bw, bh) = (x1 - x0, y1 - y0);
    let k = size as f32 / bw.max(bh) as f32;
    let (ow, oh) = (((bw as f32 * k).round() as u32).max(1), ((bh as f32 * k).round() as u32).max(1));
    let mut out = RgbaImage::new(size + 2, size + 2);
    let (ox, oy) = (1 + (size - ow) / 2, 1 + (size - oh));
    for y in 0..oh {
        for x in 0..ow {
            // Box filter over the source area, weighted by alpha.
            let sx0 = x0 + (x as f32 / k) as u32;
            let sy0 = y0 + (y as f32 / k) as u32;
            let sx1 = (x0 + ((x + 1) as f32 / k).ceil() as u32).min(x1).max(sx0 + 1);
            let sy1 = (y0 + ((y + 1) as f32 / k).ceil() as u32).min(y1).max(sy0 + 1);
            let (mut r, mut g, mut b, mut a, mut n) = (0f32, 0f32, 0f32, 0f32, 0f32);
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let p = img.get_pixel(sx, sy);
                    let pa = p[3] as f32 / 255.0;
                    r += p[0] as f32 * pa;
                    g += p[1] as f32 * pa;
                    b += p[2] as f32 * pa;
                    a += pa;
                    n += 1.0;
                }
            }
            if a / n < 0.5 {
                continue;
            }
            let q = |c: f32| (((c / a) / 32.0).round() * 32.0).clamp(0.0, 255.0) as u8;
            out.put_pixel(ox + x, oy + y, Rgba([q(r), q(g), q(b), 255]));
        }
    }
    // Outline.
    let solid = out.clone();
    let (cw, ch) = solid.dimensions();
    for y in 0..ch {
        for x in 0..cw {
            if solid.get_pixel(x, y)[3] != 0 {
                continue;
            }
            let near = [(0i32, 1i32), (0, -1), (1, 0), (-1, 0)].iter().any(|(dx, dy)| {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                nx >= 0 && ny >= 0 && (nx as u32) < cw && (ny as u32) < ch && solid.get_pixel(nx as u32, ny as u32)[3] != 0
            });
            if near {
                out.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
    }
    out
}

/// `_polymod_icon.png` from `pack.png` (its first frame when it's a strip).
pub fn mod_icon(ctx: &mut Ctx) {
    let Ok(img) = image::open(ctx.src.join("pack.png")) else { return };
    let img = img.to_rgba8();
    let (w, h) = img.dimensions();
    let icon = if h > 0 && w > h && w % h == 0 { image::imageops::crop_imm(&img, 0, 0, h, h).to_image() } else { img };
    let _ = icon.save(ctx.out.join("_polymod_icon.png"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixelates_the_first_frame() {
        let mut img = RgbaImage::new(300, 150);
        for y in 20..130 {
            for x in 20..130 {
                img.put_pixel(x, y, Rgba([200, 100, 50, 255]));
            }
            for x in 170..280 {
                img.put_pixel(x, y, Rgba([0, 255, 0, 255]));
            }
        }
        let p = pixelate(&img, 32);
        assert_eq!(p.dimensions(), (34, 34));
        // Filled from the first frame, outlined.
        assert_eq!(p.get_pixel(17, 17)[1], 96);
        assert_eq!(p.get_pixel(0, 17)[3], 255);
        assert_eq!(p.get_pixel(0, 0)[3], 0);
    }

    #[test]
    fn frame_renames() {
        assert_eq!(rename_frames(r#"<SubTexture name="GF Dancing Beat0001"/>"#, &[("GF Dancing Beat".into(), "gfDance".into())]), r#"<SubTexture name="gfDance0001"/>"#);
    }
}
