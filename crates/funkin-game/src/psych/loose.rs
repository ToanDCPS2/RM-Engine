//! Mods from before mod folders: files to copy over the game's own `assets/`,
//! replacing its characters, icons and songs. They become a mod like any
//! other, as new characters and songs next to the originals.
//!
//! Such a mod usually brings most of the game's icons and whole sheets along.
//! Only what its songs use is kept: each character gets a sheet of its own,
//! cut down to the animations it has, and an icon of its own.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use serde_json::{json, Value};

use super::{copy_file, read_json, song_path, walk, write_text};
use crate::gfx::atlas::{parse_sparrow, Frame};

/// The old game's characters as Psych Engine 0.6.3 has them (animation names,
/// offsets, places): the game kept these in its code, so mods can't bring them.
const CHARACTERS: &str = include_str!("old_characters.json");

/// Each character's places in the old `iconGrid.png` (ten a row): alive, losing.
fn grid_icon(id: &str) -> Option<[u32; 2]> {
    Some(match id {
        "bf" | "bf-car" | "bf-christmas" => [0, 1],
        "spooky" => [2, 3],
        "pico" => [4, 5],
        "mom" | "mom-car" => [6, 7],
        "tankman" => [8, 9],
        "dad" => [12, 13],
        "gf" | "gf-car" | "gf-christmas" | "gf-pixel" => [16, 16],
        "parents-christmas" => [17, 18],
        "monster" | "monster-christmas" => [19, 20],
        "bf-pixel" => [21, 21],
        "senpai" | "senpai-angry" => [22, 22],
        "spirit" => [23, 23],
        _ => return None,
    })
}

/// The stage and Girlfriend a song had in the old game, which its code picked.
fn scene(song: &str) -> (&'static str, &'static str) {
    match plain(song).as_str() {
        "spookeez" | "south" | "monster" => ("spooky", "gf"),
        "pico" | "philly" | "phillynice" | "blammed" => ("philly", "gf"),
        "satinpanties" | "high" | "milf" => ("limo", "gf-car"),
        "cocoa" | "eggnog" => ("mall", "gf-christmas"),
        "winterhorrorland" => ("mallEvil", "gf-christmas"),
        "senpai" | "roses" => ("school", "gf-pixel"),
        "thorns" => ("schoolEvil", "gf-pixel"),
        "ugh" | "guns" => ("tank", "gf-tankmen"),
        "stress" => ("tank", "pico-speaker"),
        _ => ("stage", "gf"),
    }
}

/// A song's name without what its spellings differ in (`dad-battle`, `DadBattle`).
fn plain(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// The `assets` folder of such a mod: in the folder itself or one level in.
/// `None` for a whole game (it has a program) and for anything else.
pub fn find(dir: &Path) -> Option<PathBuf> {
    let dirs = |d: &Path| -> Vec<PathBuf> { fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect() };
    let program = |d: &Path| fs::read_dir(d).into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")));
    let is = |p: &Path, n: &str| p.file_name().is_some_and(|f| f.eq_ignore_ascii_case(n));
    if program(dir) || dir.join("mods").is_dir() {
        return None;
    }
    let inner = dirs(dir);
    let assets = inner.iter().find(|p| is(p, "assets")).cloned().or_else(|| inner.iter().filter(|p| !program(p)).flat_map(|p| dirs(p)).find(|p| is(p, "assets")))?;
    let known = dirs(&assets).iter().any(|p| ["data", "images", "music", "shared", "songs"].iter().any(|n| is(p, n)));
    known.then_some(assets)
}

/// The part of a mod's title that names it: "Weegeepie" of "Weegeepie - Luigi mod".
fn short_name(title: &str) -> String {
    let generic = |s: &str| {
        let p = plain(s);
        p.is_empty() || p == "fnf" || p.starts_with("fridaynightfunkin")
    };
    let t = title.replace(['[', ']', '(', ')', '|'], " - ");
    let part = t.split(" - ").map(str::trim).find(|s| !generic(s)).unwrap_or(title.trim());
    part.to_owned()
}

/// A frame's place in the picture as stored (a turned one is on its side),
/// inside the picture: some sheets point past its edge.
fn place(sheet: &RgbaImage, f: &Frame) -> [u32; 4] {
    let (w, h) = if f.rotated { (f.h, f.w) } else { (f.w, f.h) };
    let (x, y) = ((f.x.max(0.0) as u32).min(sheet.width()), (f.y.max(0.0) as u32).min(sheet.height()));
    [x, y, (w.max(0.0) as u32).min(sheet.width() - x), (h.max(0.0) as u32).min(sheet.height() - y)]
}

/// A character's sheet with only the frames of `prefixes`, packed close.
fn cut_sheet(sheet: &RgbaImage, frames: &[Frame], prefixes: &[String]) -> Option<(RgbaImage, String)> {
    let mut kept: Vec<Frame> = frames.iter().filter(|f| prefixes.iter().any(|p| f.name.starts_with(p.as_str()))).cloned().collect();
    // The clear space round a picture goes; its frame keeps its size and place.
    let mut bounds = BTreeMap::new();
    for f in kept.iter_mut().filter(|f| !f.rotated) {
        let [x, y, w, h] = place(sheet, f);
        let [l, t, r, b] = *bounds.entry([x, y, w, h]).or_insert_with(|| {
            let mut e = [w, h, 0, 0];
            for (px, py) in (0..h).flat_map(|py| (0..w).map(move |px| (px, py))) {
                if sheet.get_pixel(x + px, y + py).0[3] > 0 {
                    e = [e[0].min(px), e[1].min(py), e[2].max(px + 1), e[3].max(py + 1)];
                }
            }
            // (An empty picture keeps one clear pixel.)
            if e[2] == 0 { [0, 0, w.min(1), h.min(1)] } else { e }
        });
        (f.x, f.y, f.w, f.h) = ((x + l) as f32, (y + t) as f32, (r - l) as f32, (b - t) as f32);
        (f.frame_x, f.frame_y) = (f.frame_x - l as f32, f.frame_y - t as f32);
    }
    // Frames that repeat a picture share it.
    let mut parts: Vec<[u32; 4]> = kept.iter().map(|f| place(sheet, f)).collect::<BTreeSet<_>>().into_iter().filter(|p| p[2] > 0 && p[3] > 0).collect();
    parts.sort_by_key(|p| (std::cmp::Reverse(p[3]), p[0], p[1]));
    let widest = parts.iter().map(|p| p[2]).max()?;
    let area: f64 = parts.iter().map(|p| (p[2] + 2) as f64 * (p[3] + 2) as f64).sum();
    let width = ((area.sqrt() * 1.05) as u32).max(widest + 2);
    // Rows from the tallest down, two clear pixels between pictures.
    let (mut x, mut y, mut row, mut used) = (0, 0, 0, 0);
    let mut at = BTreeMap::new();
    for p in &parts {
        if x + p[2] > width {
            (x, y, row) = (0, y + row + 2, 0);
        }
        at.insert(*p, [x, y]);
        x += p[2] + 2;
        row = row.max(p[3]);
        used = used.max(x - 2);
    }
    let mut out = RgbaImage::new(used, y + row);
    for (p, [x, y]) in &at {
        let part = image::imageops::crop_imm(sheet, p[0], p[1], p[2], p[3]).to_image();
        image::imageops::replace(&mut out, &part, *x as i64, *y as i64);
    }
    let esc = |s: &str| s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<TextureAtlas imagePath=\"sheet.png\">\n");
    for f in &kept {
        let p = place(sheet, f);
        let [x, y] = at.get(&p).copied().unwrap_or_default();
        let turned = if f.rotated { " rotated=\"true\"" } else { "" };
        xml.push_str(&format!(
            "\t<SubTexture name=\"{}\" x=\"{x}\" y=\"{y}\" width=\"{}\" height=\"{}\" frameX=\"{}\" frameY=\"{}\" frameWidth=\"{}\" frameHeight=\"{}\"{turned}/>\n",
            esc(&f.name), p[2], p[3], f.frame_x, f.frame_y, f.frame_w, f.frame_h
        ));
    }
    xml.push_str("</TextureAtlas>\n");
    Some((out, xml))
}

fn pair(v: &Value) -> Option<[f64; 2]> {
    Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?])
}

fn open(path: &Path) -> Result<RgbaImage, String> {
    let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(image::load_from_memory(&bytes).map_err(|e| format!("{}: {e}", path.display()))?.to_rgba8())
}

fn save(img: &RgbaImage, path: &Path) -> Result<(), String> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    img.save_with_format(path, image::ImageFormat::Png).map_err(|e| format!("{}: {e}", path.display()))
}

struct Song<'a> {
    folder: &'a str,
    /// (`-hard`, `` ..., the file)
    charts: Vec<(String, &'a String)>,
    /// (`Inst`, the file)
    audio: Vec<(&'static str, &'a String)>,
}

/// Lay the mod in `assets` out as a mod folder for the converter, at `out`.
/// Returns lines for the conversion report.
pub fn lay_out(assets: &Path, title: &str, out: &Path) -> Result<Vec<String>, String> {
    let mut notes = vec![];
    let files = walk(assets);
    let find = |end: &str| files.iter().find(|f| format!("/{}", f.to_lowercase()).ends_with(&format!("/{}", end.to_lowercase())));
    let short = short_name(title);
    let slug = song_path(&short).split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");

    // The songs it has both a chart and the music for.
    let mut songs: BTreeMap<String, Song> = BTreeMap::new();
    for f in &files {
        let parts: Vec<&str> = f.split('/').collect();
        let [.., data, folder, file] = parts[..] else { continue };
        let Some(diff) = file.to_lowercase().strip_suffix(".json").and_then(|n| n.strip_prefix(&folder.to_lowercase()).map(str::to_owned)) else { continue };
        if data.eq_ignore_ascii_case("data") && (diff.is_empty() || diff.starts_with('-')) && super::chart::looks_like_chart(&assets.join(f)) {
            songs.entry(plain(folder)).or_insert(Song { folder, charts: vec![], audio: vec![] }).charts.push((diff, f));
        }
    }
    for f in &files {
        let low = f.to_lowercase();
        let Some((stem, _)) = low.rsplit_once('.').filter(|(_, e)| ["ogg", "mp3"].contains(e)) else { continue };
        let parts: Vec<&str> = stem.split('/').collect();
        let [.., folder, file] = parts[..] else { continue };
        for (kind, name) in [("inst", "Inst"), ("voices", "Voices")] {
            let song = if file == kind { folder } else { file.strip_suffix(kind).and_then(|s| s.strip_suffix('_')).unwrap_or("") };
            if let Some(s) = songs.get_mut(&plain(song)) {
                // An OGG goes before the MP3 of the same track.
                s.audio.push((name, f));
                s.audio.sort_by_key(|(n, f)| (*n, f.to_lowercase().ends_with(".mp3")));
                s.audio.dedup_by_key(|(n, _)| *n);
            }
        }
    }
    songs.retain(|_, s| {
        let ok = s.audio.iter().any(|(n, _)| *n == "Inst");
        if !ok {
            notes.push(format!("{}: only a chart, without its music, so it's left out", s.folder));
        }
        ok
    });

    // Who's in them.
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut players: BTreeSet<String> = BTreeSet::new();
    let mut charts = vec![];
    for s in songs.values() {
        for (diff, f) in &s.charts {
            let Some(mut chart) = read_json(&assets.join(f)) else { continue };
            let Some(c) = chart.get_mut("song").and_then(Value::as_object_mut) else { continue };
            let (stage, gf) = scene(s.folder);
            for (key, new) in [("stage", stage), ("gfVersion", gf)] {
                if c.get(key).and_then(Value::as_str).is_none_or(str::is_empty) {
                    c.insert(key.into(), json!(new));
                }
            }
            used.extend(["player1", "player2", "gfVersion"].iter().filter_map(|k| Some(c.get(*k)?.as_str()?.to_lowercase())));
            players.extend(c.get("player1").and_then(Value::as_str).map(str::to_lowercase));
            charts.push((s.folder, diff, chart));
        }
    }

    if charts.is_empty() {
        players.extend(["bf", "bf-car", "bf-christmas", "bf-pixel", "bf-holding-gf"].map(str::to_owned));
    }

    // Its own sheets of the old game's characters: the ones its songs use, or
    // every one when it has no songs.
    let known: serde_json::Map<String, Value> = serde_json::from_str(CHARACTERS).map_err(|e| e.to_string())?;
    let mut new_ids: BTreeMap<String, (String, bool)> = BTreeMap::new();
    let mut unused = vec![];
    for (old, about) in &known {
        let image = about["image"].as_str().unwrap_or("");
        let (Some(png), Some(xml)) = (find(&format!("{image}.png")), find(&format!("{image}.xml"))) else { continue };
        if !charts.is_empty() && !used.contains(old) {
            unused.push(old.as_str());
            continue;
        }
        let text = String::from_utf8_lossy(&fs::read(assets.join(xml)).map_err(|e| format!("{xml}: {e}"))?).into_owned();
        let frames = parse_sparrow(&text);
        let mut c = about.clone();
        // Only the animations its sheet has.
        let has = |a: &Value| a["name"].as_str().is_some_and(|p| frames.iter().any(|f| f.name.starts_with(p)));
        let mut anims: Vec<Value> = about["animations"].as_array().into_iter().flatten().filter(|a| has(a)).cloned().collect();
        let dies = anims.iter().any(|a| a["anim"] == "firstDeath");
        if !dies {
            anims.retain(|a| !a["anim"].as_str().unwrap_or("").starts_with("death"));
        }
        let prefixes: Vec<String> = anims.iter().filter_map(|a| Some(a["name"].as_str()?.to_owned())).collect();
        let sheet = open(&assets.join(png))?;
        let Some((cut, cut_xml)) = cut_sheet(&sheet, &frames, &prefixes) else {
            notes.push(format!("{old}: its sheet has none of the character's animations, so it's left out"));
            continue;
        };
        let id = format!("{old}-{slug}");
        notes.push(format!("{old} became {id}: {} animations, its sheet {}x{} instead of {}x{}", anims.len(), cut.width(), cut.height(), sheet.width(), sheet.height()));
        save(&cut, &out.join(format!("images/characters/{id}.png")))?;
        write_text(&out.join(format!("images/characters/{id}.xml")), &cut_xml)?;
        c["image"] = json!(format!("characters/{id}"));
        // The game aims its camera at the middle of the character's first frame,
        // clear space and all: here it's where the replaced character's was.
        let first = parse_sparrow(&cut_xml).first().map(|f| [f.frame_w as f64, f.frame_h as f64]);
        if let (Some(new), Some([w, h])) = (first, pair(&about["frame"])) {
            let scale = about["scale"].as_f64().unwrap_or(1.0);
            let [dx, dy] = [(w - new[0]) / 2.0 * scale, (h - new[1]) / 2.0 * scale];
            let [cx, cy] = pair(&about["camera_position"]).unwrap_or_default();
            // (A player's goes the other way across.)
            c["camera_position"] = json!([if players.contains(old) { cx - dx } else { cx + dx }, cy + dy]);
        }
        c["animations"] = json!(anims);
        // An icon of its own, from its file or cut out of the old icon grid.
        let icon = c["healthicon"].as_str().unwrap_or(old).trim_end_matches("-pixel").to_owned();
        let icon_file = [old.as_str(), c["healthicon"].as_str().unwrap_or(old), icon.as_str()].iter().find_map(|n| find(&format!("icons/icon-{n}.png")));
        let to = out.join(format!("images/icons/icon-{id}.png"));
        if let Some(f) = icon_file {
            copy_file(&assets.join(f), &to)?;
            c["healthicon"] = json!(id);
        } else if let (Some(f), Some(cells)) = (find("iconGrid.png"), grid_icon(old)) {
            let grid = open(&assets.join(f))?;
            let mut two = RgbaImage::new(300, 150);
            for (i, n) in cells.into_iter().enumerate() {
                let cell = image::imageops::crop_imm(&grid, n % 10 * 150, n / 10 * 150, 150, 150).to_image();
                image::imageops::replace(&mut two, &cell, i as i64 * 150, 0);
            }
            save(&two, &to)?;
            c["healthicon"] = json!(id);
        }
        write_text(&out.join(format!("characters/{id}.json")), &c.to_string())?;
        new_ids.insert(old.clone(), (id, dies));
    }
    if !unused.is_empty() {
        notes.push(format!("not used in its songs, so left out: {}", unused.join(", ")));
    }

    // The songs, under names of their own.
    let mut week = vec![];
    for (folder, diff, mut chart) in charts {
        let c = &mut chart["song"];
        let name = format!("{} ({short})", c["song"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(folder).replace('-', " "));
        let id = song_path(&name);
        for k in ["player1", "player2", "gfVersion"] {
            if let Some((new, dies)) = c[k].as_str().and_then(|o| new_ids.get(&o.to_lowercase())).cloned() {
                c[k] = json!(new);
                if k == "player1" && dies {
                    c["gameOverChar"] = json!(new);
                }
            }
        }
        c["song"] = json!(name);
        let foe = c["player2"].as_str().unwrap_or("dad").to_owned();
        write_text(&out.join(format!("data/{id}/{id}{diff}.json")), &chart.to_string())?;
        if !week.iter().any(|w: &Value| w[0] == json!(name)) {
            for (track, f) in &songs[&plain(folder)].audio {
                let ext = f.rsplit('.').next().unwrap_or("ogg").to_lowercase();
                copy_file(&assets.join(f), &out.join(format!("songs/{id}/{track}.{ext}")))?;
            }
            notes.push(format!("{folder} became the song \"{name}\", next to the original"));
            week.push(json!([name, foe, [146, 113, 253]]));
        }
    }
    if week.is_empty() && new_ids.is_empty() {
        return Err("it replaces the game's own files, and none of them are characters or songs RM Engine can add".into());
    }
    if !week.is_empty() {
        let w = json!({ "songs": week, "weekName": short, "storyName": short, "hideStoryMode": true, "hideFreeplay": false, "startUnlocked": true, "weekCharacters": ["", "", ""], "weekBackground": "", "difficulties": "" });
        write_text(&out.join(format!("weeks/{slug}.json")), &w.to_string())?;
    }
    write_text(&out.join("pack.json"), &json!({ "name": title, "description": "" }).to_string())?;
    Ok(notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(name: &str, x: f32, w: f32, h: f32) -> Frame {
        Frame { name: name.into(), x, y: 0.0, w, h, frame_x: -1.0, frame_y: 0.0, frame_w: w + 2.0, frame_h: h, rotated: false }
    }

    #[test]
    fn names() {
        assert_eq!(short_name("Weegeepie - Luigi mod"), "Weegeepie");
        assert_eq!(short_name("[FNF] V.S. Updike"), "V.S. Updike");
        assert_eq!(short_name("FNF"), "FNF");
        assert_eq!(scene("Satin-Panties"), ("limo", "gf-car"));
        assert_eq!(scene("dad-battle"), ("stage", "gf"));
    }

    /// Only the wanted frames are kept, one picture for repeats, pixels intact.
    #[test]
    fn a_sheet_is_cut_down() {
        let mut sheet = RgbaImage::new(100, 20);
        sheet.put_pixel(40, 3, image::Rgba([1, 2, 3, 255]));
        let frames = [frame("idle0000", 40.0, 10.0, 8.0), frame("idle0001", 40.0, 10.0, 8.0), frame("other0000", 60.0, 30.0, 20.0)];
        let (img, xml) = cut_sheet(&sheet, &frames, &["idle".into()]).unwrap();
        // Down to the one pixel there is, in the same place in its frame.
        assert_eq!(img.dimensions(), (1, 1));
        assert_eq!(img.get_pixel(0, 0).0, [1, 2, 3, 255]);
        let out = parse_sparrow(&xml);
        assert_eq!(out.len(), 2);
        assert_eq!((out[1].w, out[1].frame_x, out[1].frame_y, out[1].frame_w), (1.0, -1.0, -3.0, 12.0));
        assert!(cut_sheet(&sheet, &frames, &["nothing".into()]).is_none());
    }

    #[test]
    fn known_characters_read() {
        let known: serde_json::Map<String, Value> = serde_json::from_str(CHARACTERS).unwrap();
        assert!(known.values().all(|c| c["image"].is_string() && c["animations"].as_array().is_some_and(|a| !a.is_empty())));
    }
}
