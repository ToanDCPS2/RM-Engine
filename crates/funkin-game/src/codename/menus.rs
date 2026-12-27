//! A Codename Engine mod's menu replacements: story menu characters
//! (`data/weeks/characters/<name>.xml`), the title screen
//! (`images/menus/titlescreen/*`, `data/titlescreen/*`), the main menu
//! (`images/menus/menuBG`, `menuDesat`, `mainmenu/*`) and menu music
//! (`music/<name>.ogg` + `<name>.ini`). Custom (scripted) menus aren't supported.

use std::fs;

use serde_json::{json, Value};

use super::xml::{self, number_range, Element};
use crate::psych::character::{first_frame, sheet};
use crate::psych::{copy_file, walk, write_json, Ctx};

/// Codename's `FunkinSprite.beatInterval` default.
const BEAT_INTERVAL: f64 = 2.0;

/// `data/weeks/characters/<name>.xml` as a V-Slice level prop in story menu
/// slot `slot` (props are laid out by their index, `index`).
///
/// Codename (`StoryMenuState.modifyCharacterAt`): the sprite is scaled,
/// `updateHitbox`ed, then its `offset` grows by the XML's `x`/`y` and it is placed at
/// (320 (slot + 1) − 150, 70): its scaled top-left lands at that point less `x`/`y`.
/// A V-Slice prop scales about its centre, so the offsets carry the difference.
pub fn week_prop(ctx: &mut Ctx, name: &str, slot: usize, index: usize) -> Option<Value> {
    let text = fs::read_to_string(ctx.src.join("data/weeks/characters").join(format!("{name}.xml"))).ok()?;
    let x = xml::parse(&text).ok()?;
    let image = x.attr("sprite").map(str::to_owned).unwrap_or_else(|| format!("menus/storymenu/characters/{name}"));
    let sh = sheet(ctx, &image, None)?;
    let s = x.num("scale").filter(|s| *s != 0.0).unwrap_or(1.0);
    let anims: Vec<&Element> = x.elements("anim").collect();
    let idle = anims.iter().find(|a| a.attr("name") == Some("idle"));
    // No <anim>s: Codename plays every frame of the sheet as "idle".
    let idle_prefix = idle.map_or("", |a| a.attr("anim").unwrap_or(""));
    let idle_indices = idle.and_then(|a| a.attr("indices")).map(number_range).unwrap_or_default();
    let f = first_frame(&sh.frames, idle_prefix, &idle_indices).or(sh.frames.first())?;
    let (fw, fh) = (f.frame_w as f64, f.frame_h as f64);
    let ox = 320.0 * (slot as f64 - index as f64) + 170.0 - x.num("x").unwrap_or(0.0) - fw * (1.0 - s) / 2.0;
    let oy = 70.0 - x.num("y").unwrap_or(0.0) - fh * (1.0 - s) / 2.0;
    let mut out_anims = vec![];
    if anims.is_empty() {
        out_anims.push(json!({ "name": "idle", "prefix": "", "frameRate": 24, "looped": false }));
    }
    for a in &anims {
        let Some(n) = a.attr("name") else { continue };
        let mut o = json!({
            "name": n,
            "prefix": a.attr("anim").unwrap_or(""),
            "frameRate": a.num("fps").filter(|f| *f > 0.0).unwrap_or(24.0),
            "looped": a.flag("loop").unwrap_or(false),
            // `frameOffset`s are applied before the scale.
            "offsets": [a.num("x").unwrap_or(0.0) * s, a.num("y").unwrap_or(0.0) * s],
        });
        if let Some(i) = a.attr("indices") {
            o["frameIndices"] = json!(number_range(i));
        }
        out_anims.push(o);
    }
    let every = x.num("beatInterval").or_else(|| x.num("interval")).unwrap_or(BEAT_INTERVAL);
    Some(json!({
        "assetPath": image,
        "scale": s,
        "offsets": [ox, oy],
        "flipX": x.flag("flipX").unwrap_or(false),
        "danceEvery": every,
        "startingAnimation": "idle",
        "animations": out_anims,
    }))
}

/// Rename every frame of a Sparrow XML to `<prefix>NNNN`, in order.
fn rename_all_frames(text: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut n = 0;
    while let Some(i) = rest.find("name=\"") {
        out.push_str(&rest[..i + 6]);
        rest = &rest[i + 6..];
        let end = rest.find('"').unwrap_or(rest.len());
        out.push_str(&format!("{prefix}{n:04}"));
        n += 1;
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Rename frames starting with `from` to start with `to`.
fn rename_prefix(text: &str, from: &str, to: &str) -> String {
    text.replace(&format!("name=\"{from}"), &format!("name=\"{to}"))
}

/// Copy the sheet `key` (from the mod's images) to `images/<to>.png/.xml`,
/// passing the XML through `edit`.
fn copy_sheet(ctx: &Ctx, key: &str, to: &str, edit: impl Fn(&str) -> String) -> bool {
    let src = ctx.src.join("images");
    let (png, xml) = (src.join(format!("{key}.png")), src.join(format!("{key}.xml")));
    let Ok(text) = fs::read_to_string(&xml) else { return false };
    let dst = ctx.out.join("images").join(to);
    copy_file(&png, &dst.with_extension("png")).is_ok() && fs::write(dst.with_extension("xml"), edit(text.trim_start_matches('\u{feff}'))).is_ok()
}

/// Title screen, main menu and menu music replacements.
pub fn convert_menu_assets(ctx: &mut Ctx) {
    title_screen(ctx);
    main_menu(ctx);
    music(ctx);
}

fn title_screen(ctx: &mut Ctx) {
    let layout = fs::read_to_string(ctx.src.join("data/titlescreen/titlescreen.xml")).ok().and_then(|t| xml::parse(&t).ok());
    let sprites: Vec<(String, Element)> = layout
        .iter()
        .flat_map(|l| l.elements("sprites").map(|g| (g.attr("folder").unwrap_or("").trim_end_matches('/').to_owned(), g.clone())).collect::<Vec<_>>())
        .flat_map(|(folder, g)| g.elements("sprite").map(|s| (folder.clone(), s.clone())).collect::<Vec<_>>())
        .collect();
    let find = |name: &str| sprites.iter().find(|(_, s)| s.attr("name") == Some(name));
    let key_of = |folder: &str, s: &Element| {
        let sprite = s.attr("sprite").unwrap_or("");
        if folder.is_empty() { sprite.to_owned() } else { format!("{folder}/{sprite}") }
    };
    // Without the XML, Codename's own layout: `menus/titlescreen/logo` and `gf`.
    let logo_key = find("logo").map_or("menus/titlescreen/logo".to_owned(), |(f, s)| key_of(f, s));
    let gf_key = find("gf").map_or("menus/titlescreen/gf".to_owned(), |(f, s)| key_of(f, s));

    if ctx.mod_images.contains(&logo_key) {
        // Ours plays "logo bumpin"; Codename's logo plays its <anim>, or every frame.
        let anim = find("logo").and_then(|(_, s)| s.elements("anim").next().and_then(|a| a.attr("anim")).map(str::to_owned));
        let ok = copy_sheet(ctx, &logo_key, "logoBumpin", |t| match &anim {
            Some(a) => rename_prefix(t, a, "logo bumpin"),
            None => rename_all_frames(t, "logo bumpin"),
        });
        if ok {
            ctx.note("Menus", "title logo replaced");
        }
    }
    if ctx.mod_images.contains(&gf_key) {
        let anim = find("gf").and_then(|(_, s)| s.elements("anim").find(|a| a.attr("name") == Some("danceLeft")).and_then(|a| a.attr("anim")).map(str::to_owned));
        let ok = copy_sheet(ctx, &gf_key, "gfDanceTitle", |t| match &anim {
            Some(a) if a != "gfDance" => rename_prefix(t, a, "gfDance"),
            _ => t.to_owned(),
        });
        if ok {
            ctx.note("Menus", "title screen girlfriend replaced");
        }
    }
    if ctx.mod_images.contains("menus/titlescreen/titleEnter") && copy_sheet(ctx, "menus/titlescreen/titleEnter", "titleEnter", str::to_owned) {
        ctx.note("Menus", "\"Press Enter\" text replaced");
    }
    // Where Codename puts them by default (the XML's x/y): ours keeps the base game's.
    let moved = |name: &str, at: (f64, f64)| find(name).is_some_and(|(_, s)| (s.num("x").unwrap_or(0.0), s.num("y").unwrap_or(0.0)) != at);
    if moved("logo", (-150.0, -100.0)) || moved("gf", (512.0, 50.0)) {
        ctx.note("Menus", "the title logo and girlfriend keep the base game's positions (titlescreen.xml moves them)");
    }
    let extra: Vec<String> = sprites.iter().filter_map(|(_, s)| s.attr("name")).filter(|n| !matches!(*n, "logo" | "gf")).map(str::to_owned).collect();
    if !extra.is_empty() {
        ctx.note("Menus", format!("title screen sprites not converted: {}", extra.join(", ")));
    }
    let intro = ctx.src.join("data/titlescreen/introText.txt");
    if intro.is_file() && copy_file(&intro, &ctx.out.join("data/introText.txt")).is_ok() {
        ctx.note("Menus", "title intro text replaced");
    }
}

fn main_menu(ctx: &mut Ctx) {
    // Codename's buttons: `menus/mainmenu/<option>` ("<option> basic" / "<option> white").
    for (cne, ours) in [("story mode", "storymode"), ("freeplay", "freeplay"), ("donate", "merch"), ("options", "options"), ("credits", "credits")] {
        let key = format!("menus/mainmenu/{cne}");
        if !ctx.mod_images.contains(&key) {
            continue;
        }
        let ok = copy_sheet(ctx, &key, &format!("mainmenu/{ours}"), |t| rename_prefix(&rename_prefix(t, &format!("{cne} basic"), &format!("{ours} idle")), &format!("{cne} white"), &format!("{ours} selected")));
        if ok {
            ctx.note("Menus", format!("main menu \"{ours}\" button replaced"));
        }
    }
    for bg in ["menuBG", "menuDesat"] {
        let src = ctx.src.join(format!("images/menus/{bg}.png"));
        if src.is_file() && copy_file(&src, &ctx.out.join(format!("images/{bg}.png"))).is_ok() {
            ctx.note("Menus", format!("{bg} replaced"));
        }
    }
    // Codename flashes menuDesat tinted 0xFFFD719B; ours flashes menuBGMagenta.
    if let Ok(img) = image::open(ctx.src.join("images/menus/menuDesat.png")) {
        let mut img = img.to_rgba8();
        for p in img.pixels_mut() {
            for (c, t) in p.0.iter_mut().zip([0xFDu16, 0x71, 0x9B]) {
                *c = (*c as u16 * t / 255) as u8;
            }
        }
        if img.save(ctx.out.join("images/menuBGMagenta.png")).is_ok() {
            ctx.note("Menus", "menuBGMagenta made from menuDesat");
        }
    }
}

/// `music/<name>.ini`'s `BPM = <n>` (Codename's `CoolUtil.playMusic`).
fn ini_bpm(ctx: &Ctx, name: &str) -> Option<f64> {
    let text = fs::read_to_string(ctx.src.join("music").join(format!("{name}.ini"))).ok()?;
    text.lines().filter(|l| !l.trim_start().starts_with(';')).find_map(|l| {
        let (k, v) = l.split_once('=')?;
        k.trim().eq_ignore_ascii_case("bpm").then(|| v.trim().parse().ok()).flatten()
    })
}

fn music(ctx: &mut Ctx) {
    // Codename `music/<name>.ogg`, ours `music/<name>/<name>.ogg` (for the base game's names).
    for f in walk(&ctx.out.join("music")) {
        let Some(name) = f.strip_suffix(".ogg").filter(|n| !n.contains('/')) else { continue };
        let base = ctx.base.join("shared/music").join(name).join(format!("{name}.ogg"));
        if !base.is_file() && !funkin_core::vfs::is_file(&base) {
            continue;
        }
        let dst = ctx.out.join("music").join(name).join(format!("{name}.ogg"));
        if copy_file(&ctx.out.join("music").join(&f), &dst).is_err() {
            continue;
        }
        if name == "freakyMenu" {
            // The title bops to the music's BPM.
            let bpm = ini_bpm(ctx, name).unwrap_or(102.0);
            let meta = json!({
                "version": "2.0.0", "songName": "Freaky Menu", "artist": ctx.title, "looped": true, "timeFormat": "ms",
                "timeChanges": [{ "t": 0, "bpm": bpm, "n": 4, "d": 4, "bt": [4, 4, 4, 4] }],
                "generatedBy": "RM Engine Codename Engine converter",
            });
            let _ = write_json(&dst.with_file_name("freakyMenu-metadata.json"), &meta);
        }
        ctx.note("Menus", format!("{name} music replaced"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_renamed() {
        let x = r#"<TextureAtlas><SubTexture name="Logo0000" x="0"/><SubTexture name="other0003" x="1"/></TextureAtlas>"#;
        assert_eq!(rename_all_frames(x, "logo bumpin"), r#"<TextureAtlas><SubTexture name="logo bumpin0000" x="0"/><SubTexture name="logo bumpin0001" x="1"/></TextureAtlas>"#);
        assert_eq!(rename_prefix(r#"name="story mode basic0000""#, "story mode basic", "storymode idle"), r#"name="storymode idle0000""#);
    }
}
