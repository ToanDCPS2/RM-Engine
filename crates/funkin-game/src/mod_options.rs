//! Options that mods add to the options menu.
//!
//! In the original game a module adds them when the options screen opens
//! (`onStateChangeEnd` with an `OptionsState`): it fetches a page from
//! `state.optionsCodex.pages` (or makes one with `addPage(id, new
//! PreferencesMenu())`) and calls `createPrefItemCheckbox`, `...Number`,
//! `...Percentage` or `...Enum` on it. Here every item a mod makes goes in
//! that mod's own category under MODS, whichever page it asked for.

use std::cell::RefCell;
use std::rc::Rc;

use funkin_script::value::{MapData, Value};

pub enum ModPrefKind {
    Check(bool),
    /// `createPrefItemNumber` / `createPrefItemPercentage`.
    Num { v: f64, min: f64, max: f64, step: f64, decimals: usize, pct: bool, format: Value },
    /// `createPrefItemEnum`: display names (the map's keys), their values.
    Enum { keys: Vec<String>, values: Vec<Value>, cur: usize },
}

pub struct ModPref {
    pub name: String,
    pub desc: String,
    pub kind: ModPrefKind,
    /// The script's `onChange`.
    pub callback: Value,
    /// A number item's text from its `valueFormatter`.
    pub shown: Option<String>,
    /// A `settings.json` checkbox's value now (another option can switch it).
    pub now: Option<Rc<dyn Fn() -> bool>>,
}

/// Every checkbox as its option is now.
pub fn refresh(reg: &Reg) {
    for p in reg.borrow_mut().categories.iter_mut().flat_map(|c| c.items.iter_mut()) {
        if let (ModPrefKind::Check(on), Some(now)) = (&mut p.kind, &p.now) {
            *on = now();
        }
    }
}

/// One mod's options.
pub struct ModCategory {
    pub title: String,
    pub items: Vec<ModPref>,
}

/// A row a mod added to the controls page, in the order added.
pub enum CtlRow {
    /// `headers.add(new AtlasText(...))`.
    Header(Value),
    /// `labels.add(new AtlasText(...))`: a control, with the next two key
    /// cells of `controlGrid` (`addItem(name, new TextMenuItem(...))`).
    Label(Value),
}

#[derive(Default)]
pub struct OptReg {
    pub categories: Vec<ModCategory>,
    /// The mod whose script is running (items it makes go in its category).
    pub current: String,
    /// The controls page: rows mods added, its `controlGrid` (the built-in
    /// cells first, two a row, then the mods'), and the prompts mods made.
    pub ctl_rows: Vec<CtlRow>,
    pub ctl_grid: Value,
    pub ctl_prompts: Vec<Value>,
    /// The built-in rows (their cells come first in `controlGrid.members`).
    pub ctl_builtin: usize,
    /// The `ControlsMenu` object scripts got.
    pub ctl_page: Value,
}

impl OptReg {
    /// The mods' key cells, two a row.
    pub fn mod_cells(&self) -> Vec<Value> {
        match self.ctl_grid.field("members") {
            Some(Value::Array(a)) => a.borrow().iter().skip(self.ctl_builtin * 2).cloned().collect(),
            _ => vec![],
        }
    }

    /// A mod's rebind prompt that is open (`exists`), if any.
    pub fn open_prompt(&self) -> Option<Value> {
        self.ctl_prompts.iter().find(|p| p.field("exists").is_some_and(|e| e.truthy())).cloned()
    }
}

impl OptReg {
    fn push(&mut self, p: ModPref) {
        let title = if self.current.is_empty() { "Mods".to_owned() } else { self.current.clone() };
        match self.categories.iter_mut().find(|c| c.title == title) {
            Some(c) => c.items.push(p),
            None => self.categories.push(ModCategory { title, items: vec![p] }),
        }
    }
}

pub type Reg = Rc<RefCell<OptReg>>;

fn arg(a: &[Value], i: usize) -> Value {
    a.get(i).cloned().unwrap_or(Value::Null)
}

fn noop() -> Value {
    Value::native(|_, _, _, _| Ok(Value::Null))
}

fn new_map() -> Value {
    Value::Map(Rc::new(RefCell::new(MapData::default())))
}

/// `FlxTypedGroup`-like stand-in for a page's `items` (scripts look items up
/// and move them around; this engine draws its own list).
fn item_list() -> Value {
    Value::object(vec![
        ("members", Value::array(vec![])),
        ("length", Value::Int(0)),
        ("byName", new_map()),
        ("getItem", noop()),
        ("clear", noop()),
        ("add", noop()),
        ("remove", noop()),
        ("forEach", noop()),
    ])
}

/// A `PreferencesMenu`: its `createPrefItem*` add to the running mod's category.
pub fn prefs_page(reg: &Reg) -> Value {
    let r = reg.clone();
    let checkbox = Value::native(move |_, _, _, a| {
        // createPrefItemCheckbox(name, desc, onChange, defaultValue)
        r.borrow_mut().push(ModPref { name: arg(&a, 0).to_string(), desc: arg(&a, 1).to_string(), kind: ModPrefKind::Check(arg(&a, 3).truthy()), callback: arg(&a, 2), shown: None, now: None });
        Ok(Value::Null)
    });
    let r = reg.clone();
    let number = Value::native(move |_, _, _, a| {
        // createPrefItemNumber(name, desc, onChange, valueFormatter, defaultValue, min, max, step, precision)
        let (min, max) = (arg(&a, 5).f(), arg(&a, 6).f());
        let step = match arg(&a, 7) {
            Value::Null => 1.0,
            s => s.f(),
        };
        let v = match arg(&a, 4) {
            Value::Null => min,
            d => d.f(),
        };
        let decimals = match arg(&a, 8) {
            Value::Null => 0,
            d => d.i().clamp(0, 6) as usize,
        };
        r.borrow_mut().push(ModPref {
            name: arg(&a, 0).to_string(),
            desc: arg(&a, 1).to_string(),
            kind: ModPrefKind::Num { v: v.clamp(min.min(max), max.max(min)), min, max, step, decimals, pct: false, format: arg(&a, 3) },
            callback: arg(&a, 2),
            shown: None,
            now: None,
        });
        Ok(Value::Null)
    });
    let r = reg.clone();
    let percent = Value::native(move |_, _, _, a| {
        // createPrefItemPercentage(name, desc, onChange, defaultValue, min = 0, max = 100)
        let min = if a.len() > 4 && !arg(&a, 4).is_null() { arg(&a, 4).f() } else { 0.0 };
        let max = if a.len() > 5 && !arg(&a, 5).is_null() { arg(&a, 5).f() } else { 100.0 };
        let v = match arg(&a, 3) {
            Value::Null => max,
            d => d.f(),
        };
        r.borrow_mut().push(ModPref {
            name: arg(&a, 0).to_string(),
            desc: arg(&a, 1).to_string(),
            kind: ModPrefKind::Num { v: v.clamp(min, max), min, max, step: 10.0, decimals: 0, pct: true, format: Value::Null },
            callback: arg(&a, 2),
            shown: None,
            now: None,
        });
        Ok(Value::Null)
    });
    let r = reg.clone();
    let enumer = Value::native(move |_, _, _, a| {
        // createPrefItemEnum(name, desc, values: Map<display, value>, onChange(display, value), defaultValue)
        let (keys, values) = match arg(&a, 2) {
            Value::Map(m) => {
                let m = m.borrow();
                (m.keys.iter().map(|k| k.to_string()).collect::<Vec<_>>(), m.values.clone())
            }
            _ => (vec![], vec![]),
        };
        if keys.is_empty() {
            return Ok(Value::Null);
        }
        // The default names a display key (or, loosely, a value).
        let d = arg(&a, 4);
        let ds = d.to_string();
        let cur = keys.iter().position(|k| *k == ds).or_else(|| values.iter().position(|v| v.equals(&d))).unwrap_or(0);
        r.borrow_mut().push(ModPref { name: arg(&a, 0).to_string(), desc: arg(&a, 1).to_string(), kind: ModPrefKind::Enum { keys, values, cur }, callback: arg(&a, 3), shown: None, now: None });
        Ok(Value::Null)
    });
    Value::object(vec![
        ("createPrefItemCheckbox", checkbox),
        ("createPrefItemNumber", number),
        ("createPrefItemPercentage", percent),
        ("createPrefItemEnum", enumer),
        ("items", item_list()),
        ("preferenceItems", item_list()),
        ("preferenceDesc", Value::array(vec![])),
        ("onExit", Value::object(vec![("add", noop()), ("remove", noop())])),
        ("add", noop()),
        ("remove", noop()),
        ("canExit", Value::Bool(true)),
        ("enabled", Value::Bool(true)),
    ])
}

/// Set an object's field (an anonymous structure's).
pub fn set_field(o: &Value, k: &str, v: Value) {
    if let Value::Object(f) = o {
        let mut f = f.borrow_mut();
        match f.iter_mut().find(|(n, _)| &**n == k) {
            Some(slot) => slot.1 = v,
            None => f.push((k.into(), v)),
        }
    }
}

fn push_member(group: &Value, v: Value) {
    if let Some(Value::Array(a)) = group.field("members") {
        a.borrow_mut().push(v);
        let n = a.borrow().len() as i64;
        set_field(group, "length", Value::Int(n));
    }
}

/// `new AtlasText(x, y, text, font)`.
pub fn atlas_text(a: &[Value]) -> Value {
    let o = Value::object(vec![("x", arg(a, 0)), ("y", arg(a, 1)), ("text", arg(a, 2)), ("alpha", Value::Float(1.0)), ("visible", Value::Bool(true))]);
    let me = o.clone();
    set_field(&o, "screenCenter", Value::native(move |_, _, _, _| Ok(me.clone())));
    o
}

/// `new TextMenuItem(x, y, text, font, callback)`: a key cell.
pub fn text_menu_item(a: &[Value]) -> Value {
    let label = Value::object(vec![("text", arg(a, 2))]);
    let o = Value::object(vec![
        ("x", arg(a, 0)),
        ("y", arg(a, 1)),
        ("name", arg(a, 2)),
        ("label", label.clone()),
        ("callback", arg(a, 4)),
        ("fireInstantly", Value::Bool(false)),
        ("alpha", Value::Float(1.0)),
        ("select", noop()),
        ("idle", noop()),
        ("setItem", Value::native(move |_, _, _, a| {
            set_field(&label, "text", arg(&a, 0));
            Ok(Value::Null)
        })),
    ]);
    o
}

/// `new Prompt(text, style)`: drawn by the controls page while `exists`.
pub fn prompt(a: &[Value]) -> Value {
    let field = Value::object(vec![("text", arg(a, 0))]);
    let f = field.clone();
    Value::object(vec![
        ("field", field),
        ("exists", Value::Bool(true)),
        ("visible", Value::Bool(true)),
        ("create", noop()),
        ("createBg", noop()),
        ("createBgFromMargin", noop()),
        ("back", Value::object(vec![("scrollFactor", Value::object(vec![("set", noop())]))])),
        ("setText", Value::native(move |_, _, _, a| {
            set_field(&f, "text", arg(&a, 0));
            Ok(Value::Null)
        })),
    ])
}

/// The `ControlsMenu` page: `labels` (a row's name), `members[1]` (the
/// headers), `controlGrid` (the key cells), `prompt`, `add`. What mods add
/// is recorded for the engine's own page to show. `rows_y` are the built-in
/// rows' positions (scripts place theirs below the last).
/// `Device.Gamepad(id)`.
pub fn device_gamepad(id: i64) -> Value {
    Value::object(vec![("__enum", Value::str("Device")), ("__ctor", Value::str("Gamepad")), ("__args", Value::array(vec![Value::Int(id)]))])
}

/// `pad`: a gamepad is connected, so the page has `deviceList` (Keyboard, Gamepad).
fn controls_page(reg: &Reg, rows_y: &[f32], prompt_text: &str, pad: bool) -> Value {
    let placeholder = |y: f32| Value::object(vec![("y", Value::Float(y as f64)), ("x", Value::Float(50.0)), ("alpha", Value::Float(0.6)), ("text", Value::str(""))]);
    let labels = Value::object(vec![("members", Value::array(rows_y.iter().map(|&y| placeholder(y)).collect())), ("length", Value::Int(rows_y.len() as i64))]);
    let headers = Value::object(vec![("members", Value::array(vec![])), ("length", Value::Int(0))]);
    let cells: Vec<Value> = rows_y
        .iter()
        .flat_map(|&y| {
            (0..2).map(move |c| {
                Value::object(vec![
                    ("__state", Value::str("InputItem")),
                    ("x", Value::Float(750.0 + c as f64 * 300.0)),
                    ("y", Value::Float(y as f64)),
                    ("label", Value::object(vec![("text", Value::str(""))])),
                    ("updateDevice", noop()),
                    ("setItem", noop()),
                    ("select", noop()),
                ])
            })
        })
        .collect();
    let n = cells.len() as i64;
    let grid = Value::object(vec![
        ("members", Value::array(cells)),
        ("length", Value::Int(n)),
        ("selectedIndex", Value::Int(0)),
        ("selectedItem", Value::Null),
        ("enabled", Value::Bool(true)),
        ("onChange", Value::object(vec![("add", noop()), ("remove", noop()), ("removeAll", noop())])),
    ]);
    {
        let g = grid.clone();
        set_field(&grid, "addItem", Value::native(move |_, _, _, a| {
            push_member(&g, arg(&a, 1));
            Ok(arg(&a, 1))
        }));
    }
    let r = reg.clone();
    let l = labels.clone();
    set_field(&labels, "add", Value::native(move |_, _, _, a| {
        let v = arg(&a, 0);
        push_member(&l, v.clone());
        r.borrow_mut().ctl_rows.push(CtlRow::Label(v.clone()));
        Ok(v)
    }));
    let l = labels.clone();
    set_field(&labels, "forEach", Value::native(move |i, h, _, a| {
        let f = arg(&a, 0);
        let items = match l.field("members") {
            Some(Value::Array(m)) => m.borrow().clone(),
            _ => vec![],
        };
        for it in items {
            i.call(h, &f, vec![it])?;
        }
        Ok(Value::Null)
    }));
    let r = reg.clone();
    let hd = headers.clone();
    set_field(&headers, "add", Value::native(move |_, _, _, a| {
        let v = arg(&a, 0);
        push_member(&hd, v.clone());
        r.borrow_mut().ctl_rows.push(CtlRow::Header(v.clone()));
        Ok(v)
    }));
    let r = reg.clone();
    let add = Value::native(move |_, _, _, a| {
        let v = arg(&a, 0);
        if v.field("field").is_some() && v.field("createBgFromMargin").is_some() {
            r.borrow_mut().ctl_prompts.push(v.clone());
        }
        Ok(v)
    });
    {
        let mut r = reg.borrow_mut();
        r.ctl_grid = grid.clone();
        r.ctl_builtin = rows_y.len();
    }
    let device_item = |name: &str| Value::object(vec![("text", Value::str(name)), ("callback", Value::Null), ("select", noop()), ("idle", noop())]);
    let device_list = if pad {
        Value::object(vec![
            ("members", Value::array(vec![device_item("Keyboard"), device_item("Gamepad")])),
            ("length", Value::Int(2)),
            ("enabled", Value::Bool(true)),
            ("selectedIndex", Value::Int(0)),
        ])
    } else {
        Value::Null
    };
    // With a device list, the grid waits until a device is picked.
    set_field(&grid, "enabled", Value::Bool(!pad));
    let page = Value::object(vec![
        ("labels", labels),
        ("members", Value::array(vec![Value::object(vec![]), headers])),
        ("controlGrid", grid),
        ("prompt", prompt(&[Value::str(prompt_text)])),
        ("popup", prompt(&[Value::str("\nYou cannot unbind\nthat key!\n\n\nEscape to exit")])),
        ("camFollow", Value::object(vec![("x", Value::Float(0.0)), ("y", Value::Float(0.0))])),
        ("canExit", Value::Bool(true)),
        ("currentDevice", Value::Enum("Device".into(), "Keys".into())),
        ("deviceList", device_list),
        ("deviceListSelected", Value::Bool(pad)),
        ("add", add),
        ("remove", noop()),
    ]);
    reg.borrow_mut().ctl_page = page.clone();
    page
}

/// The `OptionsState` handed to modules: `optionsCodex.pages` has the
/// preferences page, the controls page and a stand-in options list;
/// `addPage` makes a new page.
pub fn options_state(reg: &Reg, rows_y: &[f32], prompt_text: &str, pad: bool) -> Value {
    let pages = new_map();
    if let Value::Map(m) = &pages {
        let mut m = m.borrow_mut();
        m.set(Value::str("preferences"), prefs_page(reg));
        // The main list: `createItem` gives an item scripts can place.
        let options = Value::object(vec![
            ("items", item_list()),
            ("createItem", Value::native(|_, _, _, _| Ok(Value::object(vec![("x", Value::Float(0.0)), ("y", Value::Float(0.0)), ("visible", Value::Bool(true))])))),
            ("onExit", Value::object(vec![("add", noop()), ("remove", noop())])),
            ("add", noop()),
            ("canExit", Value::Bool(true)),
            ("enabled", Value::Bool(true)),
        ]);
        m.set(Value::str("options"), options);
        m.set(Value::str("controls"), controls_page(reg, rows_y, prompt_text, pad));
    }
    let p = pages.clone();
    let add_page = Value::native(move |_, _, _, a| {
        // addPage(id, page): the page as given (a `new PreferencesMenu()`).
        if let Value::Map(m) = &p {
            m.borrow_mut().set(arg(&a, 0), arg(&a, 1));
        }
        Ok(arg(&a, 1))
    });
    let codex = Value::object(vec![("pages", pages), ("addPage", add_page), ("switchPage", noop()), ("currentPage", Value::Null)]);
    Value::object(vec![("__state", Value::str("OptionsState")), ("optionsCodex", codex)])
}

/// The display of a number item.
pub fn num_text(v: f64, decimals: usize, pct: bool) -> String {
    let s = format!("{v:.decimals$}");
    if pct {
        format!("{s}%")
    } else {
        s
    }
}

/// The mods' `settings.json` files: a list of options, each
/// `{ "id", "name", "description", "type", "default", ... }`, with `type`
/// one of `bool`, `int`, `float` (with `min`, `max`, `step`, `decimals`,
/// `format`: `%v` is the number), `percent` (0 to 1) and `choice` (with
/// `options`). They're on the options screen, and scripts read them with
/// `mod.setting(id)`.
///
/// `"save": "name"` keeps the choice in the mod's own save, as
/// `save.get("name")` reads it. `"option": "downscroll"` (any name of
/// `options.set`) switches that option of the game, in this mod's songs only.
/// `"turns_off": ["id", ...]`: checking this one unchecks those.
fn settings_files() -> Vec<(std::path::PathBuf, Vec<serde_json::Value>)> {
    funkin_core::vfs::mods()
        .into_iter()
        .filter_map(|m| {
            let t = std::fs::read_to_string(m.join("settings.json")).ok()?;
            match serde_json::from_str::<Vec<serde_json::Value>>(&t) {
                Ok(l) => Some((m.to_path_buf(), l)),
                Err(e) => {
                    log::warn!("{}: {e}", m.join("settings.json").display());
                    None
                }
            }
        })
        .collect()
}

fn setting_key(dir: &std::path::Path, id: &str) -> Value {
    Value::from(format!("setting:{}:{id}", dir.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()))
}

fn saved(key: &Value) -> Option<Value> {
    match crate::scripting::save_instance().field("modOptions") {
        Some(Value::Map(m)) => m.borrow().get(key).cloned(),
        _ => None,
    }
}

/// An option's value now: what the player chose, else its default.
fn current(dir: &std::path::Path, o: &serde_json::Value) -> Value {
    use crate::scripting::{api_native, mod_saves};
    let owner = mod_saves::owner_of(dir);
    if let Some(on) = o["option"].as_str().and_then(|n| api_native::option_for(&owner, n)) {
        return Value::Bool(on);
    }
    let own = o["save"].as_str().and_then(|n| mod_saves::load(&owner, "", "rm").field(n)).filter(|v| !v.is_null());
    own.or_else(|| saved(&setting_key(dir, o["id"].as_str()?))).unwrap_or_else(|| crate::scripting::json_to_value(&o["default"]))
}

/// The player's choice for an option with a `save` or an `option`. False if it has neither.
fn choose(dir: &std::path::Path, o: &serde_json::Value, v: &Value) -> bool {
    use crate::scripting::{api_native, mod_saves};
    let owner = mod_saves::owner_of(dir);
    if let Some(n) = o["option"].as_str() {
        api_native::choose_option(&owner, n, v.truthy());
    }
    if let Some(n) = o["save"].as_str() {
        let data = mod_saves::load(&owner, "", "rm");
        data.set_field(n, v.clone());
        mod_saves::flush(&owner, "", "rm", &data);
    }
    !o["option"].is_null() || !o["save"].is_null()
}

/// `mod.setting(id)`: what the player chose, else the option's default.
pub fn setting(id: &str) -> Option<Value> {
    settings_files().into_iter().find_map(|(dir, list)| {
        let o = list.into_iter().find(|o| o["id"] == id)?;
        Some(current(&dir, &o))
    })
}

/// Put the mods' `settings.json` options on the options screen.
pub fn add_settings(reg: &Reg) {
    for (dir, list) in settings_files() {
        reg.borrow_mut().current = crate::scripting::mod_title(&dir).unwrap_or_default();
        let all = Rc::new(list);
        for o in all.iter().cloned() {
            let Some(id) = o["id"].as_str() else { continue };
            let key = setting_key(&dir, id);
            let now = current(&dir, &o);
            let num = |k: &str, d: f64| o[k].as_f64().unwrap_or(d);
            let ty = o["type"].as_str().unwrap_or("bool").to_owned();
            let (kind, format) = match ty.as_str() {
                "bool" => (ModPrefKind::Check(now.truthy()), None),
                "int" | "float" | "percent" => {
                    let pct = ty == "percent";
                    let k = if pct { 100.0 } else { 1.0 };
                    let (min, max) = (num("min", 0.0) * k, num("max", 1.0) * k);
                    let step = if pct { num("step", 0.05) * 100.0 } else { num("step", if ty == "int" { 1.0 } else { 0.1 }) };
                    let decimals = if ty == "float" { num("decimals", 1.0).clamp(0.0, 6.0) as usize } else { 0 };
                    let format = o["format"].as_str().filter(|f| f.contains("%v")).map(str::to_owned);
                    (ModPrefKind::Num { v: (now.f() * k).clamp(min.min(max), max.max(min)), min, max, step, decimals, pct, format: Value::Null }, format)
                }
                "choice" => {
                    let keys: Vec<String> = o["options"].as_array().map(|a| a.iter().map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned)).collect()).unwrap_or_default();
                    if keys.is_empty() {
                        continue;
                    }
                    let cur = keys.iter().position(|k| *k == now.to_string()).unwrap_or(0);
                    (ModPrefKind::Enum { values: keys.iter().map(|k| Value::str(k)).collect(), keys, cur }, None)
                }
                _ => continue,
            };
            let kind = match (kind, format) {
                (ModPrefKind::Num { v, min, max, step, decimals, pct, .. }, Some(f)) => {
                    let show = Value::native(move |_, _, _, a| Ok(Value::from(f.replace("%v", &num_text(arg(&a, 0).f(), decimals, false)))));
                    ModPrefKind::Num { v, min, max, step, decimals, pct, format: show }
                }
                (k, _) => k,
            };
            let (list, folder, own) = (all.clone(), dir.clone(), o.clone());
            let change = Value::native(move |interp, host, _, a| {
                let v = match (ty.as_str(), a.last()) {
                    (_, None) => return Ok(Value::Null),
                    ("percent", Some(v)) => Value::Float(v.f() / 100.0),
                    ("int", Some(v)) => Value::Int(v.f().round() as i64),
                    (_, Some(v)) => v.clone(),
                };
                let save = crate::scripting::save_instance();
                let keep = |o: &serde_json::Value, key: Value, v: Value| {
                    if !choose(&folder, o, &v) {
                        if let Some(Value::Map(m)) = save.field("modOptions") {
                            m.borrow_mut().set(key, v);
                        }
                    }
                };
                if v.truthy() {
                    for id in own["turns_off"].as_array().into_iter().flatten().filter_map(|i| i.as_str()) {
                        if let Some(other) = list.iter().find(|o| o["id"] == id) {
                            keep(other, setting_key(&folder, id), Value::Bool(false));
                        }
                    }
                }
                keep(&own, key.clone(), v);
                if let Some(flush) = save.field("flush") {
                    interp.call(host, &flush, vec![])?;
                }
                Ok(Value::Null)
            });
            let (folder, own) = (dir.clone(), o.clone());
            let now: Rc<dyn Fn() -> bool> = Rc::new(move || current(&folder, &own).truthy());
            reg.borrow_mut().push(ModPref { name: o["name"].as_str().unwrap_or(id).to_owned(), desc: o["description"].as_str().unwrap_or_default().to_owned(), kind, callback: change, shown: None, now: Some(now) });
        }
    }
    reg.borrow_mut().current.clear();
}
