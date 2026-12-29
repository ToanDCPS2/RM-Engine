//! A Psych mod's settings (`data/settings.json`, Psych 0.7+'s Mod Settings)
//! → the RM mod's `settings.json` (see `mod_options.rs`): on the options
//! screen's MODS page, and read by scripts with `mod.setting(id)`.

use serde_json::{json, Value};

use super::Ctx;

/// The options in RM's form. `notes` collects what was left out.
pub fn settings(list: &[Value], notes: &mut Vec<String>) -> Vec<Value> {
    let mut out = vec![];
    for o in list {
        let Some(id) = o["save"].as_str().filter(|s| !s.is_empty()) else { continue };
        let name = o["name"].as_str().unwrap_or(id);
        let mut r = json!({ "id": id, "name": name, "description": o["description"].as_str().unwrap_or("") });
        let mut set = |k: &str, v: Value| r[k] = v;
        // Psych keeps some numbers as text.
        let num = |k: &str| o[k].as_f64().or_else(|| o[k].as_str().and_then(|s| s.trim().parse().ok()));
        match o["type"].as_str().unwrap_or("bool").to_lowercase().as_str() {
            "bool" => {
                set("type", "bool".into());
                set("default", (o["value"].as_bool().unwrap_or(false)).into());
            }
            ty @ ("int" | "float" | "percent") => {
                set("type", ty.into());
                let min = num("min").unwrap_or(0.0);
                let max = num("max").unwrap_or(1.0);
                let n = |v: f64| if ty == "int" { json!(v.round() as i64) } else { json!(v) };
                set("min", n(min));
                set("max", n(max));
                set("default", n(num("value").unwrap_or(if ty == "percent" { 1.0 } else { min })));
                for k in ["step", "decimals"] {
                    if let Some(v) = num(k) {
                        set(k, if k == "decimals" { json!(v as i64) } else { json!(v) });
                    }
                }
                if let Some(f) = o["format"].as_str() {
                    set("format", f.into());
                }
            }
            "string" => {
                let choices = o["options"].as_array().cloned().unwrap_or_default();
                if choices.is_empty() {
                    notes.push(format!("setting \"{name}\": a string setting with no options"));
                    continue;
                }
                set("type", "choice".into());
                set("default", if o["value"].is_string() { o["value"].clone() } else { choices[0].clone() });
                set("options", choices.into());
            }
            other => {
                notes.push(format!("setting \"{name}\": type \"{other}\" isn't on the options screen yet"));
                continue;
            }
        }
        out.push(r);
    }
    out
}

/// The switches of a mod's own options menu, one a Lua script draws: rows with a
/// name and a description, flipped in the mod's save (`setDataFromSave(save,
/// row, not getDataFromSave(save, row))`). They stay in that same save, so the
/// mod's menu and the options screen always agree.
pub fn scripted(lua: &str) -> Vec<Value> {
    use regex::Regex;
    use std::sync::LazyLock;
    const STR: &str = r#"(?:"((?:[^"\\]|\\.)*)"|'((?:[^'\\]|\\.)*)')"#;
    static FLIP: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"not\s+getDataFromSave\(\s*{STR}\s*,\s*[A-Za-z_]\w*\s*[,)]")).unwrap());
    static ROW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\{(?:[^{}"']|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')*\}"#).unwrap());
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"\b(?:tag|name|title|text|label|option)\s*=\s*{STR}")).unwrap());
    static DESC: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"\b(?:desc|description|info)\s*=\s*{STR}")).unwrap());
    static IS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"==\s*{STR}")).unwrap());
    static ASKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"getDataFromSave\(\s*{STR}\s*,\s*{STR}")).unwrap());
    static PREF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"ClientPrefs\.(?:data\.)?(\w+)\s*=[^=]|gameplaySettings\.set\(\s*'(\w+)'").unwrap());
    let text = |c: &regex::Captures, i: usize| c.get(i).or(c.get(i + 1)).map(|m| m.as_str().replace("\\'", "'").replace("\\\"", "\"").replace("\\n", " ")).unwrap_or_default();
    let code: String = lua.lines().filter(|l| !l.trim_start().starts_with("--")).collect::<Vec<_>>().join("\n");
    let Some(save) = FLIP.captures(&code).map(|c| text(&c, 1)) else { return vec![] };
    let mut rows: Vec<(String, String)> = vec![];
    for r in ROW.find_iter(&code) {
        let (Some(n), Some(d)) = (NAME.captures(r.as_str()), DESC.captures(r.as_str())) else { continue };
        let (n, d) = (text(&n, 1), text(&d, 1));
        // (A row that explains nothing is a page of the menu.)
        if !n.is_empty() && !d.trim().is_empty() && !rows.iter().any(|r| r.0 == n) {
            rows.push((n, d));
        }
    }
    // What the script does besides, row by row: `if row == "Downscroll" then ...`.
    let mut does: Vec<(String, usize)> = IS.captures_iter(&code).map(|c| (text(&c, 1), c.get(0).map_or(0, |m| m.end()))).filter(|(n, _)| rows.iter().any(|r| r.0 == *n)).collect();
    does.sort_by_key(|d| d.1);
    rows.iter()
        .map(|(name, desc)| {
            let mut o = json!({ "id": name, "name": name, "description": desc, "type": "bool", "default": false, "save": format!("{save}/{name}") });
            for (i, (_, at)) in does.iter().enumerate().filter(|(_, d)| d.0 == *name) {
                let end = does.get(i + 1).map_or(code.len(), |d| d.1);
                let part = &code[*at..end];
                let part = &part[..part.find("elseif").unwrap_or(part.len())];
                let option = PREF.captures(part).and_then(|c| match c.get(1).or(c.get(2))?.as_str() {
                    "downScroll" => Some("downscroll"),
                    "middleScroll" => Some("middlescroll"),
                    "ghostTapping" => Some("ghost_tapping"),
                    "camZooms" => Some("camera_zoom"),
                    "flashing" => Some("flashing"),
                    "lowQuality" => Some("low_quality"),
                    "shaders" => Some("shaders"),
                    "antialiasing" | "globalAntialiasing" => Some("smooth"),
                    "noReset" => Some("no_reset"),
                    "botplay" => Some("botplay"),
                    _ => None,
                });
                if let Some(option) = option {
                    o["option"] = option.into();
                }
                // `if row == "A" and getDataFromSave(save, "B") then`: A switches B off.
                let cond = &part[..part.find("then").unwrap_or(0)];
                if let Some(c) = ASKS.captures(cond) {
                    let other = text(&c, 3);
                    if text(&c, 1) == save && other != *name && rows.iter().any(|r| r.0 == other) {
                        o["turns_off"] = json!([other]);
                    }
                }
            }
            o
        })
        .collect()
}

/// Write the mod's `settings.json`, if it has settings.
pub fn convert(ctx: &mut Ctx) {
    let file = ctx.src.join("data").join("settings.json");
    let list = match super::read_json(&file) {
        Some(Value::Array(l)) => l,
        _ => {
            if file.is_file() {
                ctx.note("Settings", "data/settings.json: couldn't be read".to_owned());
            }
            vec![]
        }
    };
    let mut notes = vec![];
    let mut out = settings(&list, &mut notes);
    if !out.is_empty() {
        ctx.note("Settings", format!("data/settings.json: {} on the options screen's MODS page", out.len()));
    }
    for rel in super::walk(&ctx.src).into_iter().filter(|r| r.ends_with(".lua")) {
        let own: Vec<Value> = scripted(&std::fs::read_to_string(ctx.src.join(&rel)).unwrap_or_default()).into_iter().filter(|o| !out.iter().any(|x| x["id"] == o["id"])).collect();
        if !own.is_empty() {
            ctx.note("Settings", format!("{rel}: the {} options of its menu are on the options screen's MODS page too", own.len()));
            out.extend(own);
        }
    }
    if !out.is_empty() {
        ctx.rm_writes.push(("settings.json".into(), serde_json::to_vec_pretty(&out).unwrap_or_default()));
    }
    for n in notes {
        ctx.note("Settings", n);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_scripts_own_options_menu() {
        let out = super::scripted(
            r#"
Rows={
    {tag="Hell mode",func=Check,desc='Makes it harder'},
    {tag="Easy mode",func=Check,desc="It's easier"},
    {tag="Downscroll",func=Check,desc='Won\'t scroll up'}
}
Pages={ {tag="Exit",func=nil,desc=""} }
function onUpdate()
    SetPref(row, not getDataFromSave('Prefs',row,false))
    if row=='Easy mode' and getDataFromSave('Prefs','Hell mode',false) then
        SetPref('Hell mode',false)
    elseif row=='Downscroll' then
        runHaxeCode([[ ClientPrefs.downScroll=]]..tostring(getDataFromSave('Prefs',row))..[[; ]])
    end
end"#,
        );
        assert_eq!(out.iter().map(|o| o["id"].as_str().unwrap()).collect::<Vec<_>>(), ["Hell mode", "Easy mode", "Downscroll"]);
        assert_eq!(out[0]["save"], "Prefs/Hell mode");
        assert!(out[0]["option"].is_null() && out[0]["turns_off"].is_null());
        assert_eq!(out[1]["turns_off"][0], "Hell mode");
        assert_eq!(out[2]["option"], "downscroll");
        assert_eq!(out[2]["description"], "Won't scroll up");
        assert!(super::scripted("Rows={ {tag='A',desc='b'} }").is_empty());
    }

    #[test]
    fn settings() {
        let j: Vec<serde_json::Value> = serde_json::from_str(
            r#"[{"save":"cutscenes","name":"Freeplay Cutscenes","type":"bool","description":"Say \"hi\"","value":false},
                {"save":"speed","name":"Speed","type":"float","min":0.5,"max":3,"step":0.1,"value":1},
                {"save":"style","name":"Style","type":"string","options":["A","B"],"value":"B"},
                {"save":"key","type":"keybind"}]"#,
        )
        .unwrap();
        let mut notes = vec![];
        let out = super::settings(&j, &mut notes);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["default"], false);
        assert_eq!(out[1]["max"], 3.0);
        assert_eq!(out[2]["type"], "choice");
        assert_eq!(out[2]["default"], "B");
        assert_eq!(notes.len(), 1);
    }
}
