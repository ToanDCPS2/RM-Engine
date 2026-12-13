//! A Psych mod's settings (`data/settings.json`, Psych 0.7+'s Mod Settings)
//! → a Mixtape module that adds them to the options screen's MODS page (in
//! the mod's own category, as V-Slice mods' options are) and keeps their
//! values in the mods' options, where PsychLua's `getModSetting` reads them
//! (`psych-setting:<save>`).

use serde_json::Value;

use super::{write_text, Ctx};

/// A Mixtape string literal.
fn lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A JSON value as a Mixtape literal (numbers, strings, booleans).
fn val(v: &Value) -> String {
    match v {
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => lit(s),
        _ => "none".into(),
    }
}

fn num(o: &Value, key: &str) -> Option<f64> {
    o.get(key).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())))
}

/// The module's source for the mod's settings, or `None` when it has none
/// the options screen can show. `notes` collects what was left out.
pub fn module(json: &Value, mod_id: &str, notes: &mut Vec<String>) -> Option<String> {
    let list = json.as_array()?;
    let class: String = format!("PsychSettings_{}", mod_id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>());
    let mut defaults = String::new();
    let mut items = String::new();
    for o in list {
        let Some(save) = o.get("save").and_then(Value::as_str).filter(|s| !s.is_empty()) else { continue };
        let name = o.get("name").and_then(Value::as_str).unwrap_or(save);
        let desc = o.get("description").and_then(Value::as_str).unwrap_or("No description provided.");
        let ty = o.get("type").and_then(Value::as_str).unwrap_or("bool").to_lowercase();
        let key = lit(&format!("psych-setting:{save}"));
        let set = format!("|v| {{ Save::instance.modOptions.set({key}, v); Save::instance.flush(); }}");
        let default = o.get("value").cloned().unwrap_or(Value::Null);
        let (n, d) = (lit(name), lit(desc));
        match ty.as_str() {
            "bool" => {
                let def = if default.is_null() { "false".into() } else { val(&default) };
                defaults.push_str(&format!("        if !opts.exists({key}) {{ opts.set({key}, {def}); }}\n"));
                items.push_str(&format!("        page.createPrefItemCheckbox({n}, {d}, {set}, opts.get({key}) == true);\n"));
            }
            "int" | "float" => {
                let int = ty == "int";
                let min = num(o, "min").unwrap_or(0.0);
                let max = num(o, "max").unwrap_or(1.0);
                let step = num(o, "step").unwrap_or(if int { 1.0 } else { 0.1 });
                let decimals = num(o, "decimals").map(|d| d as i64).unwrap_or(if int { 0 } else { 1 });
                let def = num(o, "value").unwrap_or(min);
                defaults.push_str(&format!("        if !opts.exists({key}) {{ opts.set({key}, {def}); }}\n"));
                let fmt = match o.get("format").and_then(Value::as_str) {
                    // Psych's displayFormat: `%v` is the value.
                    Some(f) if f.contains("%v") => format!("|v| {}.replace(\"%v\", \"\" + v)", lit(f)),
                    _ => "none".into(),
                };
                let setv = if int { format!("|v| {{ Save::instance.modOptions.set({key}, v.to_int()); Save::instance.flush(); }}") } else { set.clone() };
                items.push_str(&format!("        page.createPrefItemNumber({n}, {d}, {setv}, {fmt}, opts.get({key}), {min}, {max}, {step}, {decimals});\n"));
            }
            "percent" => {
                // 0-1 in Psych; shown as a percentage here.
                let min = num(o, "min").unwrap_or(0.0);
                let max = num(o, "max").unwrap_or(1.0);
                let def = num(o, "value").unwrap_or(1.0);
                defaults.push_str(&format!("        if !opts.exists({key}) {{ opts.set({key}, {def}); }}\n"));
                items.push_str(&format!(
                    "        page.createPrefItemPercentage({n}, {d}, |v| {{ Save::instance.modOptions.set({key}, v / 100.0); Save::instance.flush(); }}, (opts.get({key}) * 100).round().to_int(), {}, {});\n",
                    (min * 100.0).round() as i64,
                    (max * 100.0).round() as i64
                ));
            }
            "string" => {
                let opts_list: Vec<String> = o.get("options").and_then(Value::as_array).map(|a| a.iter().map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())).collect()).unwrap_or_default();
                if opts_list.is_empty() {
                    notes.push(format!("setting \"{name}\": a string setting with no options"));
                    continue;
                }
                let def = default.as_str().map(str::to_owned).unwrap_or_else(|| opts_list[0].clone());
                defaults.push_str(&format!("        if !opts.exists({key}) {{ opts.set({key}, {}); }}\n", lit(&def)));
                let mut fill = String::from("        let mut choices = Map::new();\n");
                for c in &opts_list {
                    fill.push_str(&format!("        choices.set({0}, {0});\n", lit(c)));
                }
                items.push_str(&fill);
                items.push_str(&format!(
                    "        page.createPrefItemEnum({n}, {d}, choices, |k, v| {{ Save::instance.modOptions.set({key}, v); Save::instance.flush(); }}, opts.get({key}));\n"
                ));
            }
            other => {
                notes.push(format!("setting \"{name}\": type \"{other}\" isn't on the options screen yet"));
            }
        }
    }
    if items.is_empty() {
        return None;
    }
    Some(format!(
        r#"// The Psych mod's settings (data/settings.json), made by RM Engine's mod converter.
// They're on the options screen's MODS page; Lua scripts read them with getModSetting.
use funkin::save::Save;
use funkin::ui::options::OptionsState;
use Std;

class {class}: Module {{
    fn new(&mut self) {{
        super.new({id}, 1000, #{{}});
        // Psych's defaults, until the player changes them.
        let mut opts = Save::instance.modOptions;
{defaults}    }}

    fn onStateChangeEnd(&mut self, event) {{
        if !Std::isOfType(event.targetState, OptionsState) {{
            return;
        }}
        let mut opts = Save::instance.modOptions;
        let mut page = event.targetState.optionsCodex.pages.get("preferences");
{items}    }}
}}
"#,
        id = lit(&format!("psych-settings-{mod_id}")),
    ))
}

/// Write the mod's settings module (`scripts/psych/settings.tape`), if it has settings.
pub fn convert(ctx: &mut Ctx) {
    let Some(json) = super::read_json(&ctx.src.join("data").join("settings.json")) else { return };
    let mod_id = ctx.src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let mut notes = vec![];
    match module(&json, &mod_id, &mut notes) {
        Some(src) => match write_text(&ctx.out.join("scripts/psych/settings.tape"), &src) {
            Ok(()) => ctx.note("Settings", "data/settings.json: on the options screen's MODS page".to_owned()),
            Err(e) => ctx.note("Settings", format!("data/settings.json: {e}")),
        },
        None => ctx.note("Settings", "data/settings.json: nothing the options screen can show".to_owned()),
    }
    for n in notes {
        ctx.note("Settings", n);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn settings_module() {
        let j: serde_json::Value = serde_json::from_str(
            r#"[{"save":"freeplaydialogues","name":"Freeplay Cutscenes","type":"bool","description":"Say \"hi\"","value":false},
                {"save":"speed","name":"Speed","type":"float","min":0.5,"max":3,"step":0.1,"value":1},
                {"save":"style","name":"Style","type":"string","options":["A","B"],"value":"B"},
                {"save":"key","type":"keybind"}]"#,
        )
        .unwrap();
        let mut notes = vec![];
        let src = super::module(&j, "My Mod", &mut notes).unwrap();
        assert!(src.contains("class PsychSettings_My_Mod: Module"));
        assert!(src.contains(r#"page.createPrefItemCheckbox("Freeplay Cutscenes", "Say \"hi\"""#));
        assert!(src.contains(r#"opts.set("psych-setting:speed", 1)"#));
        assert!(src.contains(r#"choices.set("B", "B");"#));
        assert_eq!(notes.len(), 1);
    }
}
