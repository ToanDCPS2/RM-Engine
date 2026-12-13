//! The stage editor's UI: the start screen, the stage panel and the list of
//! what's on stage (left), the properties of the selection (right), the
//! bars over the preview and the dialogs.

use std::path::Path;

use funkin_core::chardoc::Severity;
use funkin_core::stagedoc::{is_hex_color, PropDoc};
use winit::keyboard::KeyCode;

use super::{Entry, Modal, Pending, Screen, Sel, StageEditor, SLOT_NAMES};
use crate::audio::Audio;
use crate::char_editor::panels::{amber, check_row, green, hint, hint_col, num_row, pair_row, red, text_box, text_row, wide_button};
use crate::chart_editor::ui::{self, Ui, ROW};

pub const CUSTOM_TITLE: u32 = 2;

type Act = Box<dyn FnOnce(&mut StageEditor, &Audio)>;

const TOP_H: f32 = 38.0;

pub(super) fn run(ed: &mut StageEditor, dt: f32, audio: &Audio) -> bool {
    let mut input = std::mem::take(&mut ed.input);
    let mut st = std::mem::take(&mut ed.ui);
    if st.focus.is_some() && input.mods.ctrl && input.key_once(KeyCode::KeyV) {
        st.paste = arboard::Clipboard::new().ok().and_then(|mut c| c.get_text().ok());
        input.text.clear();
    }
    st.theme = ui::Theme::new(ed.dark);
    let font = ed.ui_font.clone();
    let mut acts: Vec<Act> = vec![];
    let mut pick = None;
    let mut modal = ed.modal.take();
    let (cmds, used, clicked) = {
        let mut ui = Ui::new(&mut input, &mut st, font.as_deref(), dt);
        ui.set_pick(ed.pick.take());
        match ed.screen {
            Screen::Start => start_screen(ed, &mut ui, &mut acts),
            Screen::Edit => {
                preview_bars(ed, &mut ui, &mut acts);
                stage_panel(ed, &mut ui, dt);
                props_panel(ed, &mut ui, dt, &mut acts);
                top_bar(ed, &mut ui, &mut acts);
            }
        }
        notices(ed, &mut ui);
        if let Some(m) = modal.as_mut() {
            if !run_modal(ed, m, &mut ui, dt, &mut acts) {
                modal = None;
            }
        }
        ui.finish(&mut pick)
    };
    if modal.is_some() && st.focus.is_none() && input.key_once(KeyCode::Escape) {
        modal = None;
        input.keys.retain(|(k, _)| *k != KeyCode::Escape);
    }
    if ed.modal.is_none() {
        ed.modal = modal;
    }
    ed.pick = pick;
    ed.cmds = cmds;
    ed.input = input;
    ed.ui = st;
    for a in acts {
        a(ed, audio);
    }
    used || clicked
}

// ----------------------------------------------------------------------
// Start screen
// ----------------------------------------------------------------------

fn start_screen(ed: &mut StageEditor, ui: &mut Ui, acts: &mut Vec<Act>) {
    let th = ui.th;
    ui.begin_area("start", [0.0, 0.0, 1280.0, 720.0]);
    let card = [290.0, 110.0, 700.0, 500.0];
    ui.rect([card[0] + 4.0, card[1] + 4.0, card[2], card[3]], [0.0, 0.0, 0.0, 0.3]);
    ui.rect(card, th.body);
    ui.border(card, 1.0, th.border);
    ui.custom(CUSTOM_TITLE, [card[0] + 34.0, card[1] + 28.0, 500.0, 40.0]);
    ui.text_sized(card[0] + 36.0, card[1] + 74.0, 13.0, "Build or change a stage: drag props and characters into place, then save.", th.dim);
    ui.rect([card[0] + 30.0, card[1] + 100.0, card[2] - 60.0, 1.0], th.rule);
    let x = card[0] + 30.0;
    let mut y = card[1] + 120.0;
    let mut big = |ui: &mut Ui, label: &str, sub: &str| -> bool {
        let r = [x, y, card[2] - 60.0, 46.0];
        y += 56.0;
        ui.tooltip(r, sub);
        let hit = ui.button_at_sized(r, "", true, 14.0);
        ui.text_sized(r[0] + 14.0, r[1] + 6.0, 14.0, label, th.text);
        ui.text_sized(r[0] + 14.0, r[1] + 26.0, 11.0, sub, th.dim);
        hit
    };
    if big(ui, "Open a stage", "Any stage from the game or a mod folder (Ctrl+O)") {
        acts.push(Box::new(|ed, _| ed.show_open()));
    }
    if big(ui, "New stage", "Start with an empty stage and the three character spots (Ctrl+N)") {
        acts.push(Box::new(|ed, a| ed.run_pending(Pending::New, a)));
    }
    if let Some((e, _, t)) = &ed.recovery {
        let sub = format!("{} ({}), {}", if e.name.is_empty() { &e.source.id } else { &e.name }, e.source.id, crate::char_editor::ago(*t));
        let r = [x + card[2] - 60.0 - 30.0, card[1] + 120.0 + 2.0 * 56.0 + 12.0, 22.0, 22.0];
        if big(ui, "Recover unsaved work", &sub) {
            acts.push(Box::new(|ed, _| ed.recover()));
        }
        ui.tooltip(r, "Throw the unsaved work away");
        if ui.button_at(r, "x", true) {
            acts.push(Box::new(|ed, _| ed.discard_recovery()));
        }
    }
    if big(ui, "Back to the main menu", "Esc") {
        acts.push(Box::new(|ed, a| ed.run_pending(Pending::Quit, a)));
    }
    ui.text_sized(x, card[1] + card[3] - 54.0, 11.0, "Tip: drop a stage .json on this window to open it.", th.dim);
    ui.text_sized(x, card[1] + card[3] - 40.0, 11.0, "Press F1 any time for every shortcut; hover over a field to learn what it does.", th.dim);
    ui.end_area();
}

// ----------------------------------------------------------------------
// Edit screen
// ----------------------------------------------------------------------

fn top_bar(ed: &mut StageEditor, ui: &mut Ui, acts: &mut Vec<Act>) {
    let th = ui.th;
    let r = [0.0, 0.0, 1280.0, TOP_H];
    ui.begin_area("top", r);
    ui.gradient(r, th.menubar_top, th.menubar_bottom);
    ui.rect([0.0, TOP_H - 1.0, 1280.0, 1.0], th.border);
    let mut x = 6.0;
    let mut button = |ui: &mut Ui, label: &str, enabled: bool, tip: &str| -> bool {
        let w = ui.measure_sized(label, ui::BUTTON_SIZE) + 22.0;
        let b = [x, 7.0, w, 24.0];
        x += w + 4.0;
        ui.tooltip(b, tip);
        ui.button_at(b, label, enabled)
    };
    if button(ui, "< Start", true, "Back to the start screen (Esc with nothing selected)") {
        acts.push(Box::new(|ed, a| ed.guarded(Pending::Start, a)));
    }
    let (u, r_) = (ed.can_undo(), ed.can_redo());
    if button(ui, "Undo", u, "Undo (Ctrl+Z)") {
        acts.push(Box::new(|ed, _| ed.undo()));
    }
    if button(ui, "Redo", r_, "Redo (Ctrl+Y or Ctrl+Shift+Z)") {
        acts.push(Box::new(|ed, _| ed.redo()));
    }
    let title = format!("{}  ({})", ed.display_name(), ed.src.id);
    let origin = if ed.dirty() { format!("{}  -  unsaved changes", ed.src.origin) } else { ed.src.origin.clone() };
    let tx = x + 14.0;
    let title = ui.fit_head(&title, 420.0, 14.0);
    ui.text_sized(tx, 4.0, 14.0, &title, th.text);
    ui.text_sized(tx, 21.0, 11.0, &origin, if ed.dirty() { amber() } else { th.dim });
    let labels: [(&str, &str); 3] = [("Help (F1)", "Every shortcut"), ("Save as...", "Save into a mod (Ctrl+Shift+S)"), ("Save", "Save (Ctrl+S)")];
    let mut rx = 1274.0;
    for (i, (l, tip)) in labels.iter().enumerate() {
        let w = ui.measure_sized(l, ui::BUTTON_SIZE) + 22.0;
        rx -= w;
        let b = [rx, 7.0, w, 24.0];
        rx -= 4.0;
        ui.tooltip(b, tip);
        let enabled = i != 2 || ed.dirty() || ed.src.path.is_none();
        if ui.button_at(b, l, enabled) {
            match i {
                0 => acts.push(Box::new(|ed, _| ed.show_modal(Modal::Help, 640.0, 560.0))),
                1 => acts.push(Box::new(|ed, _| ed.open_save_dialog())),
                _ => acts.push(Box::new(|ed, _| ed.save())),
            }
        }
    }
    ui.end_area();
}

/// Libraries (asset folders with images) a stage can use as its directory.
fn libraries(ed: &StageEditor) -> Vec<String> {
    let mut out: Vec<String> = funkin_core::vfs::read_dir(&ed.assets.root)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir && funkin_core::vfs::is_dir(&ed.assets.root.join(&e.name).join("images")))
        .map(|e| e.name)
        .collect();
    out.sort();
    out
}

/// Image keys under `<lib>/images` (and the source mod's images), for the picker.
fn image_keys(ed: &mut StageEditor) -> Vec<String> {
    let lib = ed.doc.directory.clone();
    let cache_key = format!("{lib}|{:?}", ed.src.image_root);
    if let Some(v) = ed.image_cache.get(&cache_key) {
        return v.clone();
    }
    let mut out = vec![];
    let mut roots = vec![];
    if !lib.is_empty() {
        roots.push((ed.assets.root.join(&lib).join("images"), String::new()));
    }
    roots.push((ed.assets.root.join("shared").join("images"), "shared:".to_owned()));
    if let Some(r) = &ed.src.image_root {
        roots.push((r.join("images"), String::new()));
    }
    for (root, prefix) in roots {
        let mut stack = vec![(root, String::new())];
        while let Some((dir, rel)) = stack.pop() {
            for e in funkin_core::vfs::read_dir(&dir).unwrap_or_default() {
                let key = if rel.is_empty() { e.name.clone() } else { format!("{rel}/{}", e.name) };
                if e.is_dir {
                    // Characters and the UI aren't stage props.
                    if rel.is_empty() && matches!(e.name.as_str(), "characters" | "icons" | "ui" | "freeplay" | "charSelect" | "resultScreen" | "fonts" | "titleEnter" | "mainmenu" | "storymenu") {
                        continue;
                    }
                    if out.len() < 2000 {
                        stack.push((dir.join(&e.name), key));
                    }
                } else if let Some(k) = key.strip_suffix(".png") {
                    out.push(format!("{prefix}{k}"));
                }
            }
        }
    }
    out.sort_by_key(|k| k.to_lowercase());
    out.dedup();
    ed.image_cache.insert(cache_key, out.clone());
    out
}

/// The left panel: the stage as a whole, and the list of what's on it.
fn stage_panel(ed: &mut StageEditor, ui: &mut Ui, dt: f32) {
    let mut win = ed.wins[0].clone();
    let fixed = win.rect;
    if ui.begin_window("stage", "Stage", &mut win, false, false, dt) {
        let th = ui.th;
        ui.label_w = 96.0;
        ui.begin_frame("Basics");
        if text_row(ui, "sname", "Name", &mut ed.doc.name, "e.g. Main Stage", "The stage's display name.") {
            ed.edit_kind = "name".into();
        }
        let mut id = ed.src.id.clone();
        if text_row(ui, "sid", "ID", &mut id, "file name", "The file name (data/stages/<id>.json).\nSongs pick their stage by this id (in their metadata).") {
            let c = super::clean_id(&id);
            if !c.is_empty() && c != ed.src.id {
                ed.src.id = c;
                ed.src.path = None;
                ed.notice("New id: Save will ask where to put the file.", false);
            }
        }
        let y = ui.y;
        if let Some(r) = ui.field_row("Library") {
            ui.tooltip([ui.x, y, ui.w, ROW], "The asset folder the stage's images are in (\"directory\"),\ne.g. week1 for images in week1/images. Images are looked\nup there first, then in shared.");
            let mut items = vec!["(none)".to_owned()];
            items.extend(libraries(ed));
            let sel = if ed.doc.directory.is_empty() { Some(0) } else { items.iter().position(|i| *i == ed.doc.directory) };
            let text = if ed.doc.directory.is_empty() { items[0].clone() } else { ed.doc.directory.clone() };
            if let Some(i) = ui.dropdown_text_at("lib", r, &text, &items, sel, 180.0) {
                ed.doc.directory = if i == 0 { String::new() } else { items[i].clone() };
                ed.edit_kind = "lib".into();
            }
        }
        if num_row(ui, "czoom", "Camera zoom", &mut ed.doc.camera_zoom, 0.05, 5.0, 0.05, 2, "How close the game camera is: 1 = normal, bigger = closer.\nPress 1, 2 or 3 to see the stage exactly as the game\nshows it with that character in focus.") {
            ed.edit_kind = "czoom".into();
        }
        ui.end_frame();

        ui.begin_frame("On stage (front to back)");
        let has_sel = ed.sel != Sel::None;
        let is_prop = matches!(ed.sel, Sel::Prop(_));
        match ui.hbox_buttons(&[("+ Image", true), ("+ Colour", true), ("Copy", is_prop), ("Delete", has_sel)], &["Add an image prop (Ctrl+N)", "Add a solid colour box (#RRGGBB)", "Duplicate the selected prop (Ctrl+D)", "Delete the selection (Delete; undo brings it back)"]) {
            Some(0) => ed.add_image_prop(),
            Some(1) => ed.add_color_prop(),
            Some(2) => ed.duplicate(),
            Some(3) => ed.delete(),
            _ => {}
        }
        match ui.hbox_buttons(&[("Bring forward", has_sel), ("Send back", has_sel)], &["In front of the next thing (Page Up)", "Behind the next thing (Page Down)"]) {
            Some(0) => ed.step_layer(1),
            Some(1) => ed.step_layer(-1),
            _ => {}
        }
        // Everything, in front-to-back order (as the game sorts it).
        let mut rows: Vec<(i32, usize, Sel)> = ed.doc.props.iter().enumerate().map(|(i, p)| (p.z_index, i, Sel::Prop(i))).collect();
        for (i, s) in ed.doc.slots.iter().enumerate() {
            if let Some(s) = s {
                rows.push((s.z_index, ed.doc.props.len() + i, Sel::Slot(i)));
            }
        }
        rows.sort_by_key(|(z, n, _)| (*z, *n));
        rows.reverse();
        let mut clicked = None;
        for (z, _, s) in rows {
            let r = [ui.x, ui.y, ui.w, 22.0];
            if ui.visible(r[1], r[3]) {
                let sel = s == ed.sel;
                if sel {
                    ui.rect(r, th.select);
                } else if ui.hot(r) {
                    ui.rect(r, [th.select[0], th.select[1], th.select[2], 0.4]);
                }
                let (label, kind, bad) = match s {
                    Sel::Prop(i) => {
                        let p = &ed.doc.props[i];
                        let kind = if p.is_solid() { "colour" } else if p.animations.is_empty() { "image" } else { "animated" };
                        let bad = ed.problems.iter().filter(|q| q.anim == Some(i)).map(|q| q.severity).max();
                        (if p.name.is_empty() { "(no name)".to_owned() } else { p.name.clone() }, kind, bad)
                    }
                    Sel::Slot(i) => (format!("{}: {}", SLOT_NAMES[i], ed.chars[i]), "character", None),
                    Sel::None => continue,
                };
                if let Some(c) = match bad {
                    Some(Severity::Error) => Some(red(&th)),
                    Some(Severity::Warning) => Some(amber()),
                    None => None,
                } {
                    ui.disc(r[0] + 7.0, r[1] + 11.0, 4.0, c);
                }
                let text_c = if sel { th.select_text } else if matches!(s, Sel::Slot(_)) { th.accent } else { th.text };
                let label = ui.fit_head(&label, r[2] - 110.0, 12.0);
                ui.text_sized(r[0] + 16.0, r[1] + 4.0, 12.0, &label, text_c);
                let info = format!("{kind}  z {z}");
                let iw = ui.measure_sized(&info, 10.0);
                ui.text_sized(r[0] + r[2] - iw - 4.0, r[1] + 6.0, 10.0, &info, th.dim);
                ui.tooltip(r, "Click to select (or click it in the preview). Higher z = drawn in front.");
                if ui.click(r) {
                    clicked = Some(s);
                }
            }
            ui.y += 23.0;
        }
        if let Some(s) = clicked {
            ed.select(s);
        }
        if ed.doc.props.is_empty() {
            hint(ui, "No props yet: click + Image to add one.");
        }
        let missing: Vec<usize> = (0..3).filter(|i| ed.doc.slots[*i].is_none()).collect();
        for i in missing {
            if wide_button(ui, &format!("Add a {} spot", SLOT_NAMES[i]), true, "Songs need all three spots to show every character.") {
                ed.add_slot(i);
            }
        }
        ui.end_frame();

        let extra = ed.doc.extra_keys();
        if !extra.is_empty() {
            ui.begin_frame("Other data");
            hint(ui, &format!("Kept as it is when you save: {}.", extra.join(", ")));
            ui.end_frame();
        }
        ui.end_window(&mut win);
    }
    win.rect = fixed;
    ed.wins[0] = win;
}

/// The right panel: the selection's properties.
fn props_panel(ed: &mut StageEditor, ui: &mut Ui, dt: f32, acts: &mut Vec<Act>) {
    let mut win = ed.wins[1].clone();
    let fixed = win.rect;
    let title = match ed.sel {
        Sel::Prop(i) => format!("Prop: {}", ed.doc.props.get(i).map(|p| p.name.as_str()).unwrap_or("")),
        Sel::Slot(i) => format!("Character spot: {}", SLOT_NAMES[i]),
        Sel::None => "Properties".to_owned(),
    };
    if ui.begin_window("props", &title, &mut win, false, false, dt) {
        ui.label_w = 92.0;
        match ed.sel {
            Sel::None => {
                hint(ui, "Click something in the preview (or in the list on the left) to edit it here.");
                hint(ui, "Drag things to move them. Drag empty space (or right-drag) to look around; the mouse wheel zooms.");
                hint(ui, "Press 1, 2 or 3 to see exactly what the game camera shows with the opponent, player or girlfriend in focus.");
            }
            Sel::Prop(i) if i < ed.doc.props.len() => prop_fields(ed, ui, i, acts),
            Sel::Slot(i) => slot_fields(ed, ui, i),
            _ => {}
        }
        ui.end_window(&mut win);
    }
    win.rect = fixed;
    ed.wins[1] = win;
}

fn prop_fields(ed: &mut StageEditor, ui: &mut Ui, i: usize, acts: &mut Vec<Act>) {
    let th = ui.th;
    let mut p = ed.doc.props[i].clone();
    let before = p.clone();
    let mut kind = "prop";
    ui.begin_frame("Basics");
    if text_row(ui, &format!("pname{i}"), "Name", &mut p.name, "e.g. stageBack", "Scripts and song events find the prop by this name.") {
        p.name = p.name.trim().to_owned();
        kind = "pname";
    }
    // What it is.
    let y = ui.y;
    let kinds = ["Image".to_owned(), "Colour box".to_owned()];
    let k = usize::from(p.is_solid());
    if let Some(r) = ui.field_row("Kind") {
        ui.tooltip([ui.x, y, ui.w, ROW], "An image from the game's files, or a box of one colour\n(handy for skies and floors).");
        if let Some(n) = ui.dropdown_at(&format!("pkind{i}"), r, &kinds, Some(k), 140.0) {
            if n != k {
                if n == 1 {
                    p.asset_path = "#000000".into();
                    p.scale = [300.0, 300.0];
                    p.animations.clear();
                    p.starting_animation.clear();
                } else {
                    p.asset_path = String::new();
                    p.scale = [1.0, 1.0];
                }
                kind = "pkind";
            }
        }
    }
    if p.is_solid() {
        let mut c = p.asset_path.clone();
        if text_row(ui, &format!("pcolor{i}"), "Colour", &mut c, "#RRGGBB", "The box's colour, like #FF0000 for red or #000000 for black.") {
            let c = c.trim().to_owned();
            let c = if c.starts_with('#') { c } else { format!("#{c}") };
            if is_hex_color(&c) {
                p.asset_path = c.to_uppercase();
                kind = "pcolor";
            } else {
                ed.notice(&format!("\"{c}\" isn't a colour: use six hex digits like #3366FF."), true);
            }
        }
        let mut size = p.scale;
        if pair_row(ui, &format!("psize{i}"), "Size (px)", &mut size, 10.0, "The box's width and height in pixels (stored as its scale).") {
            p.scale = [size[0].max(1.0).round(), size[1].max(1.0).round()];
            kind = "psize";
        }
    } else {
        let y = ui.y;
        if let Some(r) = ui.field_row("Image") {
            ui.tooltip([ui.x, y, ui.w, ROW], "The picture, as an image key: stageback means\n<library>/images/stageback.png. Pick lists the images\nof the stage's library (and shared).");
            let fr = [r[0], r[1], r[2] - 62.0, r[3]];
            if text_box(ui, &format!("passet{i}"), fr, &mut p.asset_path, "e.g. stageback") {
                p.asset_path = p.asset_path.trim().to_owned();
                kind = "passet";
            }
            let keys = image_keys(ed);
            let sel = keys.iter().position(|k| *k == p.asset_path);
            if let Some(n) = ui.dropdown_text_at(&format!("ppick{i}"), [r[0] + r[2] - 58.0, r[1], 58.0, r[3]], "Pick", &keys, sel, 260.0) {
                p.asset_path = keys[n].clone();
                if p.name.starts_with("prop") {
                    let base = keys[n].rsplit(['/', ':']).next().unwrap_or("prop").to_owned();
                    p.name = ed.doc.free_prop_name(&base);
                }
                kind = "passet";
            }
        }
        if ui.visible(ui.y, ROW) && ui.button_at([ui.x + ui.label_w, ui.y, ui.w - ui.label_w, ROW - 4.0], "Browse for a file...", cfg!(feature = "dialog")) {
            acts.push(Box::new(move |ed, _| browse_image(ed, i)));
        }
        ui.y += ROW;
        if let Some(Err(_)) = ed.pv.built.get(i) {
            if !p.asset_path.is_empty() {
                hint_col(ui, "This image couldn't be loaded; check the name and the library.", red(&th));
            }
        } else if !p.asset_path.is_empty() {
            hint_col(ui, "Image found.", green());
        }
    }
    ui.end_frame();

    ui.begin_frame("Place");
    if pair_row(ui, &format!("ppos{i}"), "Position", &mut p.position, 10.0, "Where its top-left corner is. Drag it in the preview,\nor use the arrow keys (Shift = 10 px).") {
        kind = "ppos";
    }
    if !p.is_solid() {
        let mut sc = p.scale;
        if pair_row(ui, &format!("pscale{i}"), "Scale", &mut sc, 0.05, "How big it's drawn: 1 = the image's own size, 2 = twice.\nPixel-art stages use 6.") {
            if ed.lock_ratio {
                if sc[0] != p.scale[0] && p.scale[0] != 0.0 {
                    let k = sc[0] / p.scale[0];
                    sc[1] = (p.scale[1] * k * 1000.0).round() / 1000.0;
                } else if sc[1] != p.scale[1] && p.scale[1] != 0.0 {
                    let k = sc[1] / p.scale[1];
                    sc[0] = (p.scale[0] * k * 1000.0).round() / 1000.0;
                }
            }
            p.scale = sc;
            kind = "pscale";
        }
        let mut lock = ed.lock_ratio;
        if check_row(ui, "Keep the shape", &mut lock, "Changing one scale changes the other the same way.") {
            ed.lock_ratio = lock;
            ed.save_prefs();
        }
    }
    if pair_row(ui, &format!("pscroll{i}"), "Scroll", &mut p.scroll, 0.05, "Parallax: how much it moves when the camera moves.\n1 = with the stage, 0.5 = slower (far away),\n0 = never moves (a sky), above 1 = in front, faster.") {
        kind = "pscroll";
    }
    let mut z = p.z_index as f64;
    if num_row(ui, &format!("pz{i}"), "Layer (z)", &mut z, -100000.0, 100000.0, 10.0, 0, "Draw order: higher is in front. The usual characters are\ngirlfriend 100, opponent 200, player 300.") {
        p.z_index = z.round() as i32;
        kind = "layer";
    }
    ui.end_frame();

    ui.begin_frame("Look");
    if num_row(ui, &format!("palpha{i}"), "Opacity", &mut p.alpha, 0.0, 1.0, 0.05, 2, "1 = solid, 0.5 = see-through, 0 = invisible.") {
        kind = "palpha";
    }
    if num_row(ui, &format!("pangle{i}"), "Angle", &mut p.angle, -360.0, 360.0, 5.0, 1, "Rotation in degrees.") {
        kind = "pangle";
    }
    if check_row(ui, "Flip horizontally", &mut p.flip_x, "Mirror it left to right.") {
        kind = "pflip";
    }
    if !p.is_solid() {
        let mut smooth = !p.is_pixel;
        if check_row(ui, "Smooth (turn off for pixel art)", &mut smooth, "Pixel-art props stay crisp with this off (isPixel).") {
            p.is_pixel = !smooth;
            kind = "ppixel";
        }
    }
    ui.end_frame();

    if !p.is_solid() {
        anim_fields(ed, ui, i, &mut p, &mut kind);
    }

    let th = ui.th;
    for q in ed.problems.iter().filter(|q| q.anim == Some(i)).cloned().collect::<Vec<_>>() {
        hint_col(ui, &q.text, if q.severity == Severity::Error { red(&th) } else { amber() });
    }
    let extra = p.extra_keys();
    if !extra.is_empty() {
        hint(ui, &format!("Also kept as is: {}.", extra.join(", ")));
    }
    if p != before {
        ed.doc.props[i] = p;
        ed.edit_kind = kind.into();
    }
}

/// A prop's animations (Sparrow / Animate sheets).
fn anim_fields(ed: &mut StageEditor, ui: &mut Ui, i: usize, p: &mut PropDoc, kind: &mut &'static str) {
    let th = ui.th;
    ui.begin_frame("Animation");
    if p.animations.is_empty() {
        hint(ui, "A still image. To animate it, its image needs an .xml sprite sheet; then add an animation.");
    }
    let y = ui.y;
    if !p.animations.is_empty() {
        if let Some(r) = ui.field_row("Sheet type") {
            ui.tooltip([ui.x, y, ui.w, ROW], "Sparrow: a PNG with an XML of frames (most props).\nAnimate: an Adobe Animate texture atlas folder.");
            let items = vec!["Sparrow (PNG + XML)".to_owned(), "Animate atlas (folder)".to_owned()];
            let s = usize::from(p.is_animate());
            if let Some(n) = ui.dropdown_at(&format!("panimtype{i}"), r, &items, Some(s), 200.0) {
                if n != s {
                    p.anim_type = if n == 1 { "animateatlas".into() } else { "sparrow".into() };
                    *kind = "panimtype";
                }
            }
        }
        if num_row(ui, &format!("pdance{i}"), "Bop every", &mut p.dance_every, 0.0, 16.0, 0.5, 1, "Beats between bops (plays its idle, or danceLeft/danceRight\nin turn). 0 = never bops.") {
            *kind = "pdance";
        }
        let y = ui.y;
        if let Some(r) = ui.field_row("Starts with") {
            ui.tooltip([ui.x, y, ui.w, ROW], "The animation it plays when the song starts.");
            let mut items = vec!["(none)".to_owned()];
            items.extend(p.animations.iter().map(|a| a.name.clone()));
            let sel = if p.starting_animation.is_empty() { Some(0) } else { p.animations.iter().position(|a| a.name == p.starting_animation).map(|n| n + 1) };
            let text = if p.starting_animation.is_empty() { items[0].clone() } else { p.starting_animation.clone() };
            if let Some(n) = ui.dropdown_text_at(&format!("pstart{i}"), r, &text, &items, sel, 200.0) {
                p.starting_animation = if n == 0 { String::new() } else { items[n].clone() };
                *kind = "pstart";
            }
        }
    }
    // The list.
    let names: Vec<String> = p.animations.iter().map(|a| a.name.clone()).collect();
    match ui.hbox_buttons(&[("+ Animation", !p.asset_path.is_empty()), ("Delete it", !names.is_empty())], &["Add an animation", "Delete the selected animation"]) {
        Some(0) => {
            let name = p.free_anim_name(if p.animations.is_empty() { "idle" } else { "anim" });
            p.animations.push(funkin_core::chardoc::AnimDoc::new(&name, ""));
            if p.starting_animation.is_empty() {
                p.starting_animation = name;
            }
            ed.anim_sel = p.animations.len() - 1;
            *kind = "add";
        }
        Some(1) if ed.anim_sel < p.animations.len() => {
            let gone = p.animations.remove(ed.anim_sel).name;
            if p.starting_animation == gone {
                p.starting_animation = p.animations.first().map(|a| a.name.clone()).unwrap_or_default();
            }
            ed.anim_sel = ed.anim_sel.min(p.animations.len().saturating_sub(1));
            *kind = "delete";
        }
        _ => {}
    }
    for (n, name) in p.animations.iter().map(|a| a.name.clone()).enumerate() {
        let r = [ui.x, ui.y, ui.w, 20.0];
        if ui.visible(r[1], r[3]) {
            if n == ed.anim_sel {
                ui.rect(r, th.select);
            } else if ui.hot(r) {
                ui.rect(r, [th.select[0], th.select[1], th.select[2], 0.4]);
            }
            ui.text_sized(r[0] + 8.0, r[1] + 3.0, 12.0, if name.is_empty() { "(no name)" } else { &name }, if n == ed.anim_sel { th.select_text } else { th.text });
            if ui.click(r) {
                ed.anim_sel = n;
            }
        }
        ui.y += 21.0;
    }
    let s = ed.anim_sel;
    if let Some(a) = p.animations.get_mut(s) {
        ui.space(4.0);
        if text_row(ui, &format!("aname{i}.{s}"), "Name", &mut a.name, "e.g. idle", "Its name. idle, or danceLeft + danceRight, are what bops play.") {
            a.name = a.name.trim().to_owned();
            *kind = "aname";
        }
        let y = ui.y;
        let animate = p.anim_type.contains("animate");
        if let Some(r) = ui.field_row(if animate { "Label" } else { "Prefix" }) {
            ui.tooltip([ui.x, y, ui.w, ROW], "Which frames of the sheet it plays: every frame whose name\nstarts with this. Pick lists the sheet's frame names.");
            let fr = [r[0], r[1], r[2] - 62.0, r[3]];
            if text_box(ui, &format!("aprefix{i}.{s}"), fr, &mut a.prefix, "frame name prefix") {
                *kind = "aprefix";
            }
            let list = sheet_prefixes(ed, &p.asset_path, &p.anim_type);
            let items: Vec<String> = list.iter().map(|q| format!("{}  ({} frame{})", q.prefix, q.frames, if q.frames == 1 { "" } else { "s" })).collect();
            let cur = list.iter().position(|q| q.prefix == a.prefix);
            if let Some(n) = ui.dropdown_text_at(&format!("apick{i}.{s}"), [r[0] + r[2] - 58.0, r[1], 58.0, r[3]], "Pick", &items, cur, 300.0) {
                a.prefix = list[n].prefix.clone();
                *kind = "aprefix";
            }
        }
        let mut idx = crate::char_editor::panels::fmt_indices(&a.frame_indices);
        if text_row(ui, &format!("aidx{i}.{s}"), "Frames", &mut idx, "all frames", "Leave empty to play every frame of the prefix,\nor list frame numbers: 0, 1, 2 or ranges like 0-14.") {
            match crate::char_editor::panels::parse_indices(&idx) {
                Ok(v) => {
                    a.frame_indices = v;
                    *kind = "aidx";
                }
                Err(e) => ed.notice(&format!("Frames: {e}."), true),
            }
        }
        if num_row(ui, &format!("afps{i}.{s}"), "Speed (fps)", &mut a.frame_rate, 1.0, 240.0, 1.0, 1, "Frames per second; 24 is normal.") {
            *kind = "afps";
        }
        if check_row(ui, "Loop", &mut a.looped, "Keep repeating (cars, crowds); off plays once (bops).") {
            *kind = "aloop";
        }
        if pair_row(ui, &format!("aofs{i}.{s}"), "Offset", &mut a.offsets, 1.0, "Shifts this animation's frames to line up with the others.") {
            *kind = "aofs";
        }
    }
    ui.end_frame();
}

/// The frame-name prefixes of a prop's sheet (empty when it has none).
fn sheet_prefixes(ed: &StageEditor, asset: &str, anim_type: &str) -> Vec<crate::char_editor::preview::PrefixInfo> {
    if asset.trim().is_empty() || anim_type.contains("animate") {
        return vec![];
    }
    let lib = (!ed.doc.directory.is_empty()).then_some(ed.doc.directory.as_str());
    let mut tries = vec![];
    if let Some(r) = &ed.src.image_root {
        tries.push(crate::assets::Assets::new(r));
    }
    tries.push(ed.assets.clone());
    for a in &tries {
        let xml = a.level_image(asset, lib, "xml");
        if funkin_core::vfs::exists(&xml) {
            return funkin_core::vfs::read_to_string(&xml).map(|t| crate::char_editor::preview::sheet_prefixes(&crate::gfx::atlas::parse_sparrow(&t))).unwrap_or_default();
        }
    }
    vec![]
}

fn slot_fields(ed: &mut StageEditor, ui: &mut Ui, i: usize) {
    let Some(mut s) = ed.doc.slots[i].clone() else { return };
    let before = s.clone();
    let mut kind = "slot";
    ui.begin_frame("Preview");
    let y = ui.y;
    if let Some(r) = ui.field_row("Shown here") {
        ui.tooltip([ui.x, y, ui.w, ROW], "Which character to show in this spot while editing.\nOnly for the preview: songs pick their own characters.");
        let sel = ed.char_ids.iter().position(|c| *c == ed.chars[i]);
        let text = ed.chars[i].clone();
        let items = ed.char_ids.clone();
        if let Some(n) = ui.dropdown_text_at(&format!("schar{i}"), r, &text, &items, sel, 200.0) {
            ed.chars[i] = items[n].clone();
            ed.save_prefs();
        }
    }
    if let Some(e) = &ed.pv.char_errors[i] {
        let th = ui.th;
        hint_col(ui, e, amber());
        let _ = th;
    }
    ui.end_frame();
    ui.begin_frame("Place");
    if pair_row(ui, &format!("spos{i}"), "Feet at", &mut s.position, 10.0, "Where the character stands: the middle of its feet.\nDrag the character in the preview, or use the arrow keys.") {
        kind = "spos";
    }
    if pair_row(ui, &format!("scam{i}"), "Camera", &mut s.camera_offsets, 10.0, "Moves where the camera looks while this character sings\n(the coloured + in the preview; drag it, or Alt + arrows).") {
        kind = "scam";
    }
    let mut z = s.z_index as f64;
    if num_row(ui, &format!("sz{i}"), "Layer (z)", &mut z, -100000.0, 100000.0, 10.0, 0, "Draw order: higher is in front of lower.") {
        s.z_index = z.round() as i32;
        kind = "layer";
    }
    if num_row(ui, &format!("sscale{i}"), "Scale", &mut s.scale, 0.05, 20.0, 0.05, 2, "Makes every character in this spot bigger or smaller (1 = normal).") {
        kind = "sscale";
    }
    if pair_row(ui, &format!("sscroll{i}"), "Scroll", &mut s.scroll, 0.05, "Parallax for the character; 1 is normal.") {
        kind = "sscroll";
    }
    ui.end_frame();
    hint(ui, "Remove the spot with Delete (or the Delete button on the left); undo brings it back.");
    if s != before {
        ed.doc.slots[i] = Some(s);
        ed.edit_kind = kind.into();
    }
}

/// The bars over the preview: view (top) and problems (bottom).
fn preview_bars(ed: &mut StageEditor, ui: &mut Ui, acts: &mut Vec<Act>) {
    let th = ui.th;
    let bg = [th.body[0], th.body[1], th.body[2], 0.92];
    let r = [312.0, 44.0, 656.0, 32.0];
    ui.begin_area("viewbar", r);
    ui.rect(r, bg);
    ui.border(r, 1.0, th.border);
    let mut x = r[0] + 6.0;
    ui.text_sized(x, r[1] + 9.0, 12.0, "As in game:", th.text);
    x += 76.0;
    for (n, (l, slot)) in [("Opponent", 1usize), ("Player", 0), ("GF", 2)].iter().enumerate() {
        let w = ui.measure_sized(l, ui::BUTTON_SIZE) + 16.0;
        let b = [x, r[1] + 5.0, w, 22.0];
        x += w + 3.0;
        ui.tooltip(b, &format!("Show exactly what the game camera shows with the {} in focus ({}).", SLOT_NAMES[*slot], n + 1));
        if ui.button_at(b, l, ed.pv.focus(*slot).is_some()) {
            let (s, z) = (*slot, ed.doc.camera_zoom);
            acts.push(Box::new(move |ed, _| {
                ed.pv.game_view(s, z);
            }));
        }
    }
    x += 6.0;
    let cr = [x, r[1] + 3.0, 96.0, 26.0];
    ui.tooltip(cr, "Show the characters (H).");
    if ui.checkbox_at(cr, "Characters", &mut ed.show_chars, true) {
        ed.save_prefs();
    }
    let cr = [x + 100.0, r[1] + 3.0, 84.0, 26.0];
    ui.tooltip(cr, "Show where the camera looks for each character (C).\nDrag a + to move it.");
    if ui.checkbox_at(cr, "Camera", &mut ed.show_camera, true) {
        ed.save_prefs();
    }
    let zx = r[0] + r[2] - 170.0;
    ui.text_sized(zx, r[1] + 9.0, 12.0, &format!("{:>3.0}%", ed.pv.zoom * 100.0), th.text);
    for (n, (l, tip)) in [("-", "Zoom out (-, or the mouse wheel)"), ("+", "Zoom in (+, or the mouse wheel)"), ("Fit", "See the whole stage (F)")].iter().enumerate() {
        let b = [zx + 44.0 + n as f32 * 32.0, r[1] + 5.0, if n == 2 { 40.0 } else { 28.0 }, 22.0];
        ui.tooltip(b, tip);
        if ui.button_at(b, l, true) {
            match n {
                0 => ed.pv.zoom_at(1.0 / 1.2, [640.0, 360.0]),
                1 => ed.pv.zoom_at(1.2, [640.0, 360.0]),
                _ => {
                    let d = ed.doc.clone();
                    ed.pv.fit(&d);
                }
            }
        }
    }
    ui.end_area();

    // Bottom: what the mouse does, then problems above it.
    let r = [312.0, 682.0, 656.0, 32.0];
    ui.begin_area("hintbar", r);
    ui.rect(r, bg);
    ui.border(r, 1.0, th.border);
    let help = "Drag: move   Alt+click: pick what's behind   Right-drag / drag empty space: pan   Wheel: zoom   F1: help";
    let help = ui.fit_head(help, r[2] - 16.0, 11.0);
    ui.text_sized(r[0] + 8.0, r[1] + 10.0, 11.0, &help, th.dim);
    ui.end_area();

    let probs = ed.problems.clone();
    if !probs.is_empty() {
        let errs = probs.iter().filter(|p| p.severity == Severity::Error).count();
        let warns = probs.len() - errs;
        let shown = if ed.show_problems { probs.len().min(5) } else { 0 };
        let h = 26.0 + shown as f32 * 16.0 + if probs.len() > shown && ed.show_problems { 16.0 } else { 0.0 };
        let r = [312.0, 678.0 - h, 656.0, h];
        ui.begin_area("problems", r);
        ui.rect(r, bg);
        ui.border(r, 1.0, if errs > 0 { red(&th) } else { amber() });
        let head = match (errs, warns) {
            (0, w) => format!("{w} thing{} to check", if w == 1 { "" } else { "s" }),
            (e, 0) => format!("{e} problem{} to fix", if e == 1 { "" } else { "s" }),
            (e, w) => format!("{e} problem{} to fix, {w} to check", if e == 1 { "" } else { "s" }),
        };
        ui.text_sized(r[0] + 10.0, r[1] + 5.0, 13.0, &head, if errs > 0 { red(&th) } else { amber() });
        let tb = [r[0] + r[2] - 62.0, r[1] + 3.0, 56.0, 20.0];
        if ui.button_at(tb, if ed.show_problems { "Hide" } else { "Show" }, true) {
            ed.show_problems = !ed.show_problems;
        }
        for (n, p) in probs.iter().take(shown).enumerate() {
            let y = r[1] + 24.0 + n as f32 * 16.0;
            let c = if p.severity == Severity::Error { red(&th) } else { amber() };
            ui.disc(r[0] + 14.0, y + 7.0, 3.0, c);
            let t = ui.fit_head(&p.text, r[2] - 40.0, 11.0);
            let row = [r[0] + 4.0, y, r[2] - 8.0, 16.0];
            ui.text_sized(r[0] + 24.0, y + 1.0, 11.0, &t, th.text);
            if let Some(a) = p.anim {
                ui.tooltip(row, &format!("{}\nClick to select that prop.", p.text));
                if ui.click(row) {
                    acts.push(Box::new(move |ed, _| ed.select(Sel::Prop(a))));
                }
            } else {
                ui.tooltip(row, &p.text);
            }
        }
        if probs.len() > shown && ed.show_problems {
            ui.text_sized(r[0] + 24.0, r[1] + 24.0 + shown as f32 * 16.0, 11.0, &format!("...and {} more", probs.len() - shown), th.dim);
        }
        ui.end_area();
    } else {
        let r = [312.0, 652.0, 180.0, 26.0];
        ui.begin_area("problems", r);
        ui.rect(r, bg);
        ui.border(r, 1.0, green());
        ui.text_sized(r[0] + 10.0, r[1] + 6.0, 12.0, "No problems found", green());
        ui.end_area();
    }
}

fn notices(ed: &StageEditor, ui: &mut Ui) {
    let th = ui.th;
    let mut y = 84.0;
    for (text, left, err) in ed.notices.iter().rev() {
        let w = (ui.measure_sized(text, 12.0) + 28.0).min(900.0);
        let t = ui.fit_head(text, w - 24.0, 12.0);
        let r = [640.0 - w / 2.0, y, w, 28.0];
        let a = left.clamp(0.0, 0.5) * 2.0;
        let base = if *err { ui::rgb(0x5A2222, 0.95 * a) } else { [th.tooltip[0], th.tooltip[1], th.tooltip[2], 0.95 * a] };
        ui.rect(r, base);
        let edge = if *err { red(&th) } else { th.accent };
        ui.rect([r[0], r[1], 4.0, r[3]], [edge[0], edge[1], edge[2], a]);
        let tc = if *err { [1.0, 0.9, 0.9, a] } else { [th.text[0], th.text[1], th.text[2], a] };
        ui.text_sized(r[0] + 14.0, r[1] + 7.0, 12.0, &t, tc);
        y += 32.0;
    }
}

// ----------------------------------------------------------------------
// Dialogs
// ----------------------------------------------------------------------

fn run_modal(ed: &mut StageEditor, m: &mut super::ModalWin, ui: &mut Ui, dt: f32, acts: &mut Vec<Act>) -> bool {
    let fade = (m.win.age * 6.0).min(1.0);
    ui.modal_backdrop("modal", fade);
    let title = match &m.kind {
        Modal::Open { .. } => "Open a stage",
        Modal::Save(_) => "Save the stage",
        Modal::Unsaved(_) => "Unsaved changes",
        Modal::Help => "Keyboard and mouse",
        Modal::NewStage { .. } => "New stage",
    };
    let mut keep = true;
    if ui.begin_window("dialog", title, &mut m.win, true, false, dt) {
        ui.label_w = 110.0;
        let th = ui.th;
        match &mut m.kind {
            Modal::Open { filter, entries } => {
                let fr = [ui.x, ui.y, ui.w, ROW - 2.0];
                if ui.st.focus.is_none() && m.win.age < 0.05 {
                    ui.st.focus = Some(("openfilter".into(), filter.clone()));
                }
                let (ch, _) = ui.edit_box("openfilter", fr, filter, "Type to filter by name, id or mod...");
                if let Some(t) = ch {
                    *filter = t;
                }
                ui.y += ROW + 4.0;
                let f = filter.to_lowercase();
                let mut last = String::new();
                let mut open: Option<Entry> = None;
                let shown: Vec<&Entry> = entries.iter().filter(|e| f.is_empty() || e.name.to_lowercase().contains(&f) || e.source.id.to_lowercase().contains(&f) || e.source.origin.to_lowercase().contains(&f)).collect();
                if shown.is_empty() {
                    hint(ui, "No stages match.");
                }
                for e in shown {
                    if e.source.origin != last {
                        last = e.source.origin.clone();
                        ui.space(4.0);
                        if ui.visible(ui.y, 18.0) {
                            ui.text_sized(ui.x, ui.y, 12.0, &last, th.accent);
                        }
                        ui.y += 18.0;
                    }
                    let r = [ui.x, ui.y, ui.w, 24.0];
                    if ui.visible(r[1], r[3]) {
                        if ui.hot(r) {
                            ui.rect(r, th.select);
                        }
                        ui.text_sized(r[0] + 8.0, r[1] + 5.0, 12.0, &e.name, th.text);
                        let idw = ui.measure_sized(&e.source.id, 11.0);
                        ui.text_sized(r[0] + r[2] - idw - 8.0, r[1] + 6.0, 11.0, &e.source.id, th.dim);
                        ui.tooltip(r, &e.file.display().to_string());
                        if ui.click(r) {
                            open = Some(e.clone());
                        }
                    }
                    ui.y += 25.0;
                }
                if let Some(e) = open {
                    keep = false;
                    acts.push(Box::new(move |ed, a| ed.guarded(Pending::Open(Box::new(e)), a)));
                }
            }
            Modal::Save(form) => {
                let mut id = form.id.clone();
                text_row(ui, "saveid", "Stage id", &mut id, "myStage", "The file name. Songs pick the stage by this id.\nSaving a base-game id (like mainStage) into a mod replaces\nthat stage while the mod is on.");
                form.id = super::clean_id(&id);
                ui.space(2.0);
                ui.text_sized(ui.x, ui.y + 4.0, 13.0, "Save into:", th.text);
                ui.y += ROW;
                for (n, t) in form.targets.iter().enumerate() {
                    let r = [ui.x + 10.0, ui.y, ui.w - 10.0, ROW - 4.0];
                    if ui.option_at(r, &format!("the mod \"{}\"", super::folder_name(t)), form.custom.is_none() && form.target == n, true) {
                        form.target = n;
                        form.custom = None;
                    }
                    ui.y += ROW - 2.0;
                }
                let n = form.targets.len();
                let r = [ui.x + 10.0, ui.y, 150.0, ROW - 4.0];
                if ui.option_at(r, "a new mod named", form.custom.is_none() && form.target >= n, true) {
                    form.target = n;
                    form.custom = None;
                }
                if text_box(ui, "newmod", [ui.x + 170.0, ui.y, ui.w - 170.0, ROW - 4.0], &mut form.new_mod, "My Stages") {
                    form.target = n;
                    form.custom = None;
                }
                ui.y += ROW;
                let custom_label = form.custom.as_ref().map(|c| format!("this folder: {}", c.display())).unwrap_or_else(|| "another folder...".into());
                let custom_label = ui.fit_head(&custom_label, ui.w - 110.0, 12.0);
                if ui.option_at([ui.x + 10.0, ui.y, ui.w - 100.0, ROW - 4.0], &custom_label, form.custom.is_some(), true) && form.custom.is_none() {
                    form.custom = crate::char_editor::panels::pick_folder();
                }
                if ui.button_at([ui.x + ui.w - 80.0, ui.y, 80.0, ROW - 4.0], "Browse", cfg!(feature = "dialog")) {
                    if let Some(p) = crate::char_editor::panels::pick_folder() {
                        form.custom = Some(p);
                    }
                }
                ui.y += ROW + 2.0;
                let dest = StageEditor::save_root(form).map(|r| r.join("data").join("stages").join(format!("{}.json", form.id)));
                match &dest {
                    Some(p) => {
                        hint(ui, &format!("Writes {}", p.display()));
                        if p.is_file() && ed.src.path.as_deref() != Some(p.as_path()) {
                            hint_col(ui, "That file exists already and will be replaced.", amber());
                        }
                    }
                    None => hint_col(ui, "Pick where to save.", amber()),
                }
                hint(ui, "The stage's images stay where they are: keep them in the game or put them in the mod's images folder.");
                let by = m.win.rect[1] + m.win.rect[3] - 40.0;
                let bx = m.win.rect[0] + m.win.rect[2] - 200.0;
                if ui.button_at([bx, by, 92.0, 28.0], "Save", dest.is_some() && !form.id.is_empty()) {
                    let f = form.clone();
                    keep = false;
                    acts.push(Box::new(move |ed, _| ed.save_form(&f)));
                }
                if ui.button_at([bx + 100.0, by, 92.0, 28.0], "Cancel", true) {
                    keep = false;
                }
            }
            Modal::Unsaved(p) => {
                ui.space(6.0);
                hint_col(ui, &format!("{} has changes that aren't saved yet. Save them first?", ed.display_name()), th.text);
                let by = m.win.rect[1] + m.win.rect[3] - 44.0;
                let x0 = m.win.rect[0] + 14.0;
                let pend = p.clone();
                if ui.button_at([x0, by, 120.0, 30.0], "Save", true) {
                    keep = false;
                    acts.push(Box::new(move |ed, a| {
                        ed.save();
                        if !ed.dirty() {
                            ed.run_pending(pend, a);
                        }
                    }));
                }
                let pend = p.clone();
                if ui.button_at([x0 + 128.0, by, 130.0, 30.0], "Don't save", true) {
                    keep = false;
                    acts.push(Box::new(move |ed, a| {
                        ed.discard();
                        ed.run_pending(pend, a);
                    }));
                }
                if ui.button_at([x0 + 266.0, by, 120.0, 30.0], "Cancel", true) {
                    keep = false;
                }
            }
            Modal::Help => {
                let rows: [(&str, &str); 20] = [
                    ("Ctrl+S", "Save (asks where the first time)"),
                    ("Ctrl+Shift+S", "Save into a mod"),
                    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                    ("Esc", "Unselect / back to the start screen"),
                    ("F1 or ?", "This list"),
                    ("Ctrl+N", "Add an image prop"),
                    ("Ctrl+D", "Duplicate the selected prop"),
                    ("Delete", "Delete the selection"),
                    ("Arrow keys", "Move the selection 1 px"),
                    ("Shift + arrows", "... 10 px"),
                    ("Alt + arrows", "Move a character's camera point"),
                    ("Page Up / Down", "Bring forward / send back"),
                    ("1 / 2 / 3", "See it as the game: opponent / player / girlfriend"),
                    ("H / C", "Characters / camera points on or off"),
                    ("+ / - / F", "Zoom in / out / see the whole stage"),
                    ("Left-drag", "Move what's under the mouse (Shift: steps of 10)"),
                    ("Alt + click", "Pick what's behind the selection"),
                    ("Right- or middle-drag", "Pan the view"),
                    ("Mouse wheel", "Zoom (over a number: change it)"),
                    ("Drop a .json", "Open that stage"),
                ];
                for (k, v) in rows {
                    if ui.visible(ui.y, 20.0) {
                        ui.text_sized(ui.x, ui.y + 2.0, 12.0, k, th.accent);
                        ui.text_sized(ui.x + 200.0, ui.y + 2.0, 12.0, v, th.text);
                    }
                    ui.y += 21.0;
                }
                ui.space(4.0);
                hint(ui, "The preview is built by the game's own stage loader, so it looks the same in a song (stage scripts aside).");
            }
            Modal::NewStage { id, name } => {
                text_row(ui, "newname", "Name", name, "My Stage", "The stage's display name.");
                let mut i = id.clone();
                text_row(ui, "newid", "Id", &mut i, "myStage", "The file name; songs pick the stage by it.");
                *id = super::clean_id(&i);
                hint(ui, "You start with the three character spots and no props. Pick a library, then add images.");
                let by = m.win.rect[1] + m.win.rect[3] - 40.0;
                let bx = m.win.rect[0] + m.win.rect[2] - 200.0;
                if ui.button_at([bx, by, 92.0, 28.0], "Create", !id.is_empty()) {
                    let (i, n) = (id.clone(), name.clone());
                    keep = false;
                    acts.push(Box::new(move |ed, _| ed.new_stage(&i, &n)));
                }
                if ui.button_at([bx + 100.0, by, 92.0, 28.0], "Cancel", true) {
                    keep = false;
                }
            }
        }
        ui.end_window(&mut m.win);
    }
    keep && m.win.open
}

/// Browse for a prop's image and turn its path into an image key.
fn browse_image(ed: &mut StageEditor, i: usize) {
    let Some(p) = crate::chart_editor::open_dialog("Image (.png)", &["png", "xml"]) else { return };
    match image_key(&p, &ed.assets.root) {
        Some((key, lib)) => {
            if let Some(prop) = ed.doc.props.get_mut(i) {
                prop.asset_path = key.clone();
                ed.edit_kind = "passet".into();
            }
            if let Some(l) = lib {
                if ed.doc.directory.is_empty() {
                    ed.doc.directory = l;
                }
            }
            ed.notice(&format!("Image set to {key}."), false);
        }
        None => ed.notice("That file isn't in an images folder (…/images/…), so the game can't find it.", true),
    }
}

/// `(key, library)` for a picked image: `<game>/week1/images/x.png` → `x` in `week1`,
/// `<game>/shared/images/x.png` → `shared:x`, `<mod>/images/x.png` → `x`.
fn image_key(p: &Path, game_root: &Path) -> Option<(String, Option<String>)> {
    let base = p.with_extension("");
    let parts: Vec<String> = base.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let at = parts.iter().rposition(|c| c.eq_ignore_ascii_case("images"))?;
    let key = parts[at + 1..].join("/");
    if key.is_empty() || at == 0 {
        return None;
    }
    let root: std::path::PathBuf = parts[..at].iter().collect();
    if let (Ok(a), Ok(b)) = (root.canonicalize(), game_root.canonicalize()) {
        if a.parent() == Some(b.as_path()) {
            let lib = parts[at - 1].clone();
            if lib == "shared" {
                return Some((format!("shared:{key}"), None));
            }
            return Some((key, Some(lib)));
        }
    }
    Some((key, None))
}
