//! Codename `data/stages/<id>.xml` → V-Slice `data/stages/<id>.json`.
//!
//! Codename's stage XML lists sprites and the three character slots in draw
//! order, with Psych's default slots (bf 770,100; gf 400,130; dad 100,100)
//! and the character's top-left on the slot. It's read into Psych 1.0's
//! stage JSON (`objects`) and converted by [`crate::psych::stage::convert`];
//! slot scroll and scale are then set through [`funkin_core::stagedoc`].
//! Codename sprites scale about their centre unless `updateHitbox="true"`,
//! and their animation offsets are applied before the scale.

use serde_json::{json, Value};

use super::xml::{number_range, Element};
use crate::psych::character::sheet;
use crate::psych::Ctx;

/// Codename's `<high-memory>` / `<low-memory>` groups, for a normal (not low memory) game.
fn flatten(x: &Element) -> Vec<&Element> {
    let mut out = vec![];
    for n in &x.children {
        match n.name.as_str() {
            "high-memory" => out.extend(n.children.iter()),
            "low-memory" => {}
            _ => out.push(n),
        }
    }
    out
}

/// The slot a node names (0 bf, 1 dad, 2 gf).
fn slot_of(name: &str) -> Option<usize> {
    match name {
        "boyfriend" | "bf" | "player" => Some(0),
        "dad" | "opponent" => Some(1),
        "girlfriend" | "gf" => Some(2),
        _ => None,
    }
}

/// What the converter learned beyond the Psych JSON.
#[derive(Debug, Default, PartialEq)]
pub struct Extra {
    /// Per slot (bf, dad, gf): scroll and scale.
    pub scroll: [Option<[f64; 2]>; 3],
    pub scale: [Option<f64>; 3],
    pub pixel: bool,
}

/// Number attribute with `x` / `x`-suffixed per-axis overrides (`scale`, `scalex`, `scaley`).
fn pair_attr(e: &Element, name: &str, default: f64) -> [f64; 2] {
    let both = e.num(name).unwrap_or(default);
    [e.num(&format!("{name}x")).unwrap_or(both), e.num(&format!("{name}y")).unwrap_or(both)]
}

/// Read the stage into Psych's JSON. `image_key` resolves a sprite path
/// (with the stage folder) to the key to use; `frame_size` gives an image's
/// (first frame) size, for `graphicSize`. Lines for the report go to `notes`.
pub fn to_psych(
    id: &str,
    x: &Element,
    image_key: &dyn Fn(&str) -> String,
    frame_size: &dyn Fn(&str) -> Option<((f64, f64), bool)>,
    notes: &mut Vec<String>,
) -> (Value, Extra) {
    let mut folder = x.attr("folder").unwrap_or("").to_owned();
    if !folder.is_empty() && !folder.ends_with('/') {
        folder.push('/');
    }
    let mut objects = vec![];
    let mut extra = Extra::default();
    let mut pos = [[770.0, 100.0], [100.0, 100.0], [400.0, 130.0]];
    let mut cam = [[0.0, 0.0]; 3];
    let mut seen = [false; 3];
    // Sprite attributes RM Engine has no equivalent for: attribute → sprite names.
    let mut unsupported: std::collections::BTreeMap<&str, Vec<String>> = Default::default();
    for n in flatten(x) {
        let tag = n.name.as_str();
        if let Some(c) = slot_of(tag) {
            seen[c] = true;
            pos[c] = [n.num("x").unwrap_or(pos[c][0]), n.num("y").unwrap_or(pos[c][1])];
            cam[c] = [n.num("camxoffset").unwrap_or(0.0), n.num("camyoffset").unwrap_or(0.0)];
            let default_scroll = if c == 2 { 0.95 } else { 1.0 };
            let scroll = pair_attr(n, "scroll", default_scroll);
            if scroll != [default_scroll; 2] {
                extra.scroll[c] = Some(scroll);
            }
            if let Some(s) = n.num("scale").filter(|s| *s != 1.0) {
                extra.scale[c] = Some(s);
            }
            for a in ["alpha", "angle", "skewx", "skewy", "zoomfactor", "spacingx", "spacingy"] {
                if n.has(a) {
                    notes.push(format!("{id}: {tag} {a} isn't converted"));
                }
            }
            let ty = ["boyfriend", "dad", "gf"][c];
            objects.push(json!({ "type": ty }));
            continue;
        }
        match tag {
            "sprite" | "spr" | "sparrow" => {
                let (Some(name), Some(sprite)) = (n.attr("name"), n.attr("sprite")) else { continue };
                let key = image_key(&format!("{folder}{sprite}"));
                let mut scale = pair_attr(n, "scale", 1.0);
                let size = frame_size(&key);
                let (fw, fh) = size.map(|s| s.0).unwrap_or((0.0, 0.0));
                let animated = size.is_some_and(|s| s.1);
                if let Some(g) = n.num("graphicSize").filter(|_| fw > 0.0) {
                    scale = [g / fw, g / fh.max(1.0)];
                }
                if let Some(g) = n.num("graphicSizex").filter(|_| fw > 0.0) {
                    scale = [g / fw, g / fw];
                }
                if let Some(g) = n.num("graphicSizey").filter(|_| fh > 0.0) {
                    scale = [g / fh, g / fh];
                }
                let ty = n.attr("type").map(|t| t.trim().to_lowercase()).unwrap_or_else(|| "loop".into());
                let beat = ty == "beat" || ty == "onbeat";
                let mut anims: Vec<Value> = n
                    .elements("anim")
                    .filter_map(|a| {
                        let mut o = json!({
                            "anim": a.attr("name")?,
                            "name": a.attr("anim").unwrap_or(""),
                            "fps": a.num("fps").filter(|f| *f > 0.0).unwrap_or(24.0),
                            "loop": a.flag("loop").unwrap_or(false),
                            "offsets": [a.num("x").unwrap_or(0.0) * scale[0], a.num("y").unwrap_or(0.0) * scale[1]],
                        });
                        if let Some(i) = a.attr("indices") {
                            o["indices"] = json!(number_range(i));
                        }
                        Some(o)
                    })
                    .collect();
                if anims.is_empty() && animated {
                    // No `<anim>`: every frame of the sheet as "idle".
                    anims.push(json!({ "anim": "idle", "name": "", "fps": 24.0, "loop": !beat && ty != "none", "offsets": [0.0, 0.0] }));
                }
                let names: Vec<String> = anims.iter().filter_map(|a| a["anim"].as_str().map(str::to_owned)).collect();
                if beat && !names.iter().any(|a| a == "idle" || a == "danceLeft") {
                    // V-Slice props bop with "idle" (or danceLeft/danceRight).
                    if let Some(a) = anims.first_mut() {
                        a["anim"] = json!("idle");
                    }
                    if names.len() > 1 {
                        notes.push(format!("{id}: {name} cycles {} beat animations; only the first bops", names.len()));
                    }
                }
                let first = if beat || ty == "none" { anims.first() } else { anims.last() }.and_then(|a| a["anim"].as_str()).map(str::to_owned);
                let mut o = json!({
                    "type": if anims.is_empty() { "sprite" } else { "animatedSprite" },
                    "name": name,
                    "image": key,
                    "x": n.num("x").unwrap_or(0.0),
                    "y": n.num("y").unwrap_or(0.0),
                    "scale": scale,
                    "scroll": pair_attr(n, "scroll", 1.0),
                    "alpha": n.num("alpha").unwrap_or(1.0),
                    "angle": n.num("angle").unwrap_or(0.0),
                    "flipX": n.flag("flipX").unwrap_or(false),
                    "antialiasing": n.attr("antialiasing") != Some("false"),
                    "animations": anims,
                    "_centredScale": n.attr("updateHitbox") != Some("true"),
                });
                if let Some(c) = n.attr("color") {
                    o["color"] = json!(c);
                }
                if let Some(f) = first {
                    o["firstAnimation"] = json!(f);
                }
                if beat {
                    o["_danceEvery"] = json!(n.num("beatInterval").or_else(|| n.num("interval")).unwrap_or(2.0));
                }
                if let Some(b) = n.attr("blend") {
                    if let Some(b) = blend_name(b) {
                        o["blend"] = json!(b);
                    }
                }
                let skew = [n.num("skewx").unwrap_or(0.0), n.num("skewy").unwrap_or(0.0)];
                if skew != [0.0, 0.0] {
                    o["skew"] = json!(skew);
                }
                if let Some(z) = n.num("zoomfactor").filter(|z| *z != 1.0) {
                    o["zoomFactor"] = json!(z);
                }
                if n.flag("flipY") == Some(true) {
                    o["flipY"] = json!(true);
                }
                if !apply_properties(&mut o, n, id, notes) {
                    continue;
                }
                for a in ["blend", "anglefactor"] {
                    if a == "blend" && o.get("blend").is_some() {
                        continue;
                    }
                    if n.has(a) {
                        unsupported.entry(a).or_default().push(name.to_owned());
                    }
                }
                objects.push(o);
            }
            "box" | "solid" => {
                let (Some(name), Some(w), Some(h)) = (n.attr("name"), n.num("width"), n.num("height")) else { continue };
                let s = pair_attr(n, "scale", 1.0);
                // `makeGraphic(w, h)`, scaled about its centre: a 1x1 square scaled to size.
                let mut o = json!({
                    "type": "square",
                    "name": name,
                    "x": n.num("x").unwrap_or(0.0) + w * (1.0 - s[0]) / 2.0,
                    "y": n.num("y").unwrap_or(0.0) + h * (1.0 - s[1]) / 2.0,
                    "scale": [w * s[0], h * s[1]],
                    "scroll": pair_attr(n, "scroll", 1.0),
                    "alpha": n.num("alpha").unwrap_or(1.0),
                    "angle": n.num("angle").unwrap_or(0.0),
                    "color": n.attr("color").unwrap_or("#FFFFFF"),
                });
                if !apply_properties(&mut o, n, id, notes) {
                    continue;
                }
                objects.push(o);
            }
            "character" | "char" => notes.push(format!("{id}: the slot for character \"{}\" isn't converted", n.attr("name").unwrap_or("?"))),
            "ratings" | "combo" => notes.push(format!("{id}: the combo position isn't converted")),
            "use-extension" | "extension" | "ext" => notes.push(format!("{id}: script extension \"{}\" isn't converted yet", n.attr("script").or(n.attr("path")).unwrap_or("?"))),
            other => notes.push(format!("{id}: <{other}> skipped")),
        }
    }
    for (a, names) in unsupported {
        notes.push(format!("{id}: {a} isn't converted ({})", names.join(", ")));
    }
    // Slots the XML leaves out go on top, as Codename adds them last.
    for c in [2, 1, 0] {
        if !seen[c] {
            let ty = ["boyfriend", "dad", "gf"][c];
            objects.push(json!({ "type": ty }));
        }
    }
    // Pixel notes come from Codename's `pixel` script extension, not from
    // sharp (antialiasing="false") art.
    extra.pixel = flatten(x).iter().any(|n| matches!(n.name.as_str(), "use-extension" | "extension" | "ext") && n.attr("script").or(n.attr("path")).is_some_and(|s| s.trim_end_matches(".hx") == "pixel"));
    let j = json!({
        "defaultZoom": x.num("zoom").unwrap_or(1.05),
        "isPixelStage": extra.pixel,
        "boyfriend": pos[0],
        "opponent": pos[1],
        "girlfriend": pos[2],
        "camera_boyfriend": cam[0],
        "camera_opponent": cam[1],
        "camera_girlfriend": cam[2],
        "objects": objects,
    });
    (j, extra)
}

/// `<property name=... type=... value=.../>` children. Returns false for a
/// sprite made invisible.
/// An OpenFL `BlendMode` (its name, or its index as Codename's XML gives it)
/// the engine draws.
fn blend_name(v: &str) -> Option<&'static str> {
    match v.trim().to_ascii_lowercase().as_str() {
        "0" | "add" => Some("add"),
        "9" | "multiply" => Some("multiply"),
        "12" | "screen" => Some("screen"),
        "14" | "subtract" => Some("subtract"),
        "10" | "normal" => Some("normal"),
        _ => None,
    }
}

fn apply_properties(o: &mut Value, n: &Element, id: &str, notes: &mut Vec<String>) -> bool {
    let name = n.attr("name").unwrap_or("?").to_owned();
    for p in n.elements("property") {
        let (Some(key), Some(v)) = (p.attr("name"), p.attr("value")) else { continue };
        let f = super::xml::parse_float(v);
        let b = v.eq_ignore_ascii_case("true");
        match (key, f) {
            ("alpha", Some(f)) => o["alpha"] = json!(f),
            ("angle", Some(f)) => o["angle"] = json!(f),
            ("x", Some(f)) => o["x"] = json!(f),
            ("y", Some(f)) => o["y"] = json!(f),
            ("scale.x", Some(f)) => o["scale"][0] = json!(f),
            ("scale.y", Some(f)) => o["scale"][1] = json!(f),
            ("scrollFactor.x", Some(f)) => o["scroll"][0] = json!(f),
            ("scrollFactor.y", Some(f)) => o["scroll"][1] = json!(f),
            ("flipX", _) => o["flipX"] = json!(b),
            ("flipY", _) => o["flipY"] = json!(b),
            ("skew.x", Some(f)) => o["skew"] = json!([f, o["skew"][1].as_f64().unwrap_or(0.0)]),
            ("skew.y", Some(f)) => o["skew"] = json!([o["skew"][0].as_f64().unwrap_or(0.0), f]),
            ("zoomFactor", Some(f)) => o["zoomFactor"] = json!(f),
            ("antialiasing", _) => o["antialiasing"] = json!(b),
            ("color", _) => o["color"] = json!(v),
            ("blend", _) => match blend_name(v) {
                Some(b) => o["blend"] = json!(b),
                None => notes.push(format!("{id}: {name}'s blend {v} isn't converted")),
            },
            ("visible", _) if !b => return false,
            ("visible", _) => {}
            _ => notes.push(format!("{id}: {name}'s property {key} isn't converted")),
        }
    }
    true
}

/// Convert one stage XML into the new mod. Returns whether it's a pixel stage.
pub fn convert(ctx: &mut Ctx, id: &str, text: &str) -> Result<bool, String> {
    let x = super::xml::parse(text)?;
    if x.name != "stage" {
        return Err(format!("the root element is <{}>, not <stage>", x.name));
    }
    let mut notes = vec![];
    let (j, extra) = {
        let ctx_ref: &Ctx = ctx;
        // Codename's own default stage art lives in `stages/default/`; the
        // base game has the same images at the root.
        let image_key = |k: &str| -> String {
            if ctx_ref.mod_image(k, "png").is_some() {
                return k.to_owned();
            }
            match k.strip_prefix("stages/default/") {
                Some(bare) if ctx_ref.any_image(bare, "png", None).is_some() => bare.to_owned(),
                _ => k.to_owned(),
            }
        };
        let frame_size = |k: &str| -> Option<((f64, f64), bool)> {
            if let Some(s) = sheet(ctx_ref, k, None) {
                if let Some(f) = s.frames.first() {
                    return Some(((f.frame_w as f64, f.frame_h as f64), s.frames.len() > 1));
                }
            }
            let p = ctx_ref.any_image(k, "png", None)?;
            let bytes = funkin_core::vfs::read(&p).ok()?;
            let (w, h) = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
            Some(((w as f64, h as f64), false))
        };
        to_psych(id, &x, &image_key, &frame_size, &mut notes)
    };
    for l in notes {
        ctx.note("Stages", l);
    }
    let pixel = crate::psych::stage::convert(ctx, id, Some(&j), None)?;
    // Psych's "builds it in code" note is about Lua; for Codename the stage notes say it.
    if let Some(n) = ctx.report.get_mut("Stages") {
        n.remove(&format!("{id}: no objects or Lua file, so it has no art (Psych builds it in code)"));
    }
    if extra.scroll.iter().any(Option::is_some) || extra.scale.iter().any(Option::is_some) {
        let path = ctx.out.join("data/stages").join(format!("{id}.json"));
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut doc = funkin_core::stagedoc::StageDoc::parse(&text)?;
        for c in 0..3 {
            if let Some(slot) = doc.slots[c].as_mut() {
                if let Some(s) = extra.scroll[c] {
                    slot.scroll = s;
                }
                if let Some(s) = extra.scale[c] {
                    slot.scale = s;
                }
            }
        }
        std::fs::write(&path, doc.to_pretty()).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(pixel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_into_psych_json() {
        let x = super::super::xml::parse(
            r##"<stage zoom="0.9" folder="stages/limo">
	<sprite name="sky" x="-120" y="-50" sprite="limoSunset" scroll="0.1" zoomfactor="0"/>
	<high-memory>
		<sprite name="dancer" x="130" y="80" sprite="limoDancer" scale="2" type="onbeat" beatInterval="1">
			<anim name="danceLeft" anim="bg dancer" indices="0..2" x="5"/>
			<anim name="danceRight" anim="bg dancer" indices="3..5"/>
		</sprite>
	</high-memory>
	<low-memory><sprite name="cheap" sprite="x"/></low-memory>
	<girlfriend scroll="0.9"/>
	<sprite name="limo" x="-120" y="550" sprite="limoDrive"><property name="alpha" type="float" value="0.5"/></sprite>
	<boyfriend x="1030" y="-120" camxoffset="-300"/>
	<solid name="black" width="10" height="20" scale="2" color="#000000"/>
</stage>"##,
        )
        .unwrap();
        let mut notes = vec![];
        let (j, extra) = to_psych("limo", &x, &|k| k.to_owned(), &|k| Some(((100.0, 50.0), k.ends_with("Dancer"))), &mut notes);
        let objs = j["objects"].as_array().unwrap();
        let kinds: Vec<_> = objs.iter().map(|o| o["name"].as_str().unwrap_or_else(|| o["type"].as_str().unwrap())).collect();
        assert_eq!(kinds, ["sky", "dancer", "gf", "limo", "boyfriend", "black", "dad"]);
        assert_eq!(j["defaultZoom"], json!(0.9));
        assert_eq!(j["boyfriend"], json!([1030.0, -120.0]));
        assert_eq!(j["camera_boyfriend"], json!([-300.0, 0.0]));
        assert_eq!(j["girlfriend"], json!([400.0, 130.0]));
        assert_eq!(objs[0]["image"], json!("stages/limo/limoSunset"));
        assert_eq!(objs[0]["type"], json!("sprite"));
        assert_eq!(objs[1]["_danceEvery"], json!(1.0));
        assert_eq!(objs[1]["animations"][0]["offsets"], json!([10.0, 0.0]));
        assert_eq!(objs[1]["firstAnimation"], json!("danceLeft"));
        assert_eq!(objs[3]["alpha"], json!(0.5));
        assert_eq!(objs[5]["scale"], json!([20.0, 40.0]));
        assert_eq!(objs[5]["x"], json!(-5.0));
        assert_eq!(extra.scroll[2], Some([0.9, 0.9]));
        assert_eq!(objs[0]["zoomFactor"], json!(0.0));
        assert!(!notes.iter().any(|n| n.contains("zoomfactor")), "{notes:?}");
    }
}
