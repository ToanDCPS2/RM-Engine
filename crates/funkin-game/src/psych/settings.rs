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

/// Write the mod's `settings.json`, if it has settings.
pub fn convert(ctx: &mut Ctx) {
    let file = ctx.src.join("data").join("settings.json");
    if !file.is_file() {
        return;
    }
    let Some(Value::Array(list)) = super::read_json(&file) else {
        ctx.note("Settings", "data/settings.json: couldn't be read".to_owned());
        return;
    };
    let mut notes = vec![];
    let out = settings(&list, &mut notes);
    if !out.is_empty() {
        ctx.note("Settings", format!("data/settings.json: {} on the options screen's MODS page", out.len()));
        ctx.rm_writes.push(("settings.json".into(), serde_json::to_vec_pretty(&out).unwrap_or_default()));
    }
    for n in notes {
        ctx.note("Settings", n);
    }
}

#[cfg(test)]
mod tests {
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
