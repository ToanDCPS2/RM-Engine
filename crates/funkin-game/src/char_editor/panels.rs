//! The character editor's UI: the start screen, the side panels, the bars
//! over the preview and the dialogs, built each frame with the chart
//! editor's HaxeUI stand-in ([`crate::chart_editor::ui`]).

use std::path::{Path, PathBuf};

use funkin_core::chardoc::{Severity, RENDER_TYPES};
use funkin_core::song::SongRegistry;
use winit::keyboard::KeyCode;

use super::preview::Role;
use super::{CharacterEditor, Entry, Modal, Pending, Screen, DIFFICULTIES};
use crate::audio::Audio;
use crate::chart_editor::ui::{self, Ui, ROW, TITLE_H};

pub const CUSTOM_ICON: u32 = 1;
pub const CUSTOM_TITLE: u32 = 2;

type Act = Box<dyn FnOnce(&mut CharacterEditor, &SongRegistry, &Audio)>;

const TOP_H: f32 = 38.0;
const HINT: f32 = 11.0;

/// Friendly names of [`RENDER_TYPES`].
const RENDER_NAMES: [&str; 5] = ["Sparrow (PNG + XML)", "Multi-Sparrow (several PNG + XML)", "Animate atlas (folder)", "Multi Animate atlas (folders)", "Packer (PNG + TXT)"];

pub(super) fn run(ed: &mut CharacterEditor, dt: f32, registry: &SongRegistry, audio: &Audio) -> (bool, bool) {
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
                character_panel(ed, &mut ui, dt, &mut acts);
                anim_list(ed, &mut ui, dt);
                anim_panel(ed, &mut ui, dt);
                top_bar(ed, &mut ui, &mut acts);
            }
        }
        // Notices sit under any dialog so they never cover its title.
        notices(ed, &mut ui);
        if let Some(m) = modal.as_mut() {
            if !run_modal(ed, m, &mut ui, dt, registry, &mut acts) {
                modal = None;
            }
        }
        ui.finish(&mut pick)
    };
    // Esc closes a dialog (a focused field takes Esc itself).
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
        a(ed, registry, audio);
    }
    (used || clicked, clicked)
}

// ----------------------------------------------------------------------
// Widgets
// ----------------------------------------------------------------------

/// A text field that applies on Enter, Tab or clicking away.
pub(crate) fn text_box(ui: &mut Ui, id: &str, r: [f32; 4], v: &mut String, placeholder: &str) -> bool {
    let before = ui.st.focus.as_ref().filter(|(f, _)| f == id).map(|(_, b)| b.clone());
    let (changed, committed) = ui.edit_box(id, r, v, placeholder);
    if committed {
        let t = changed.or(before).unwrap_or_else(|| v.clone());
        if t != *v {
            *v = t;
            return true;
        }
    }
    false
}

pub(crate) fn text_row(ui: &mut Ui, id: &str, label: &str, v: &mut String, placeholder: &str, tip: &str) -> bool {
    let y = ui.y;
    let Some(r) = ui.field_row(label) else { return false };
    ui.tooltip([ui.x, y, ui.w, ROW], tip);
    text_box(ui, id, r, v, placeholder)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn num_row(ui: &mut Ui, id: &str, label: &str, v: &mut f64, min: f64, max: f64, step: f64, prec: usize, tip: &str) -> bool {
    let y = ui.y;
    let Some(r) = ui.field_row(label) else { return false };
    ui.tooltip([ui.x, y, ui.w, ROW], tip);
    ui.stepper_at(id, [r[0], r[1], r[2].min(120.0), r[3]], v, min, max, step, prec)
}

/// Two numbers (x, y) side by side.
pub(crate) fn pair_row(ui: &mut Ui, id: &str, label: &str, v: &mut [f64; 2], step: f64, tip: &str) -> bool {
    let y = ui.y;
    let Some(r) = ui.field_row(label) else { return false };
    ui.tooltip([ui.x, y, ui.w, ROW], tip);
    let th = ui.th;
    let w = ((r[2] - 26.0) / 2.0).floor();
    let mut changed = false;
    for (i, axis) in ["X", "Y"].into_iter().enumerate() {
        let x = r[0] + i as f32 * (w + 13.0);
        ui.text_sized(x, r[1] + 5.0, 11.0, axis, th.dim);
        let mut n = v[i];
        if ui.stepper_at(&format!("{id}.{i}"), [x + 11.0, r[1], w, r[3]], &mut n, -100000.0, 100000.0, step, 2) {
            v[i] = n;
            changed = true;
        }
    }
    changed
}

pub(crate) fn check_row(ui: &mut Ui, label: &str, v: &mut bool, tip: &str) -> bool {
    let r = [ui.x, ui.y, ui.w, ROW];
    ui.tooltip(r, tip);
    ui.checkbox(label, v)
}

/// A dim, word-wrapped line of advice.
pub(crate) fn hint(ui: &mut Ui, text: &str) {
    let th = ui.th;
    hint_col(ui, text, th.dim);
}

pub(crate) fn hint_col(ui: &mut Ui, text: &str, c: crate::gfx::Color) {
    let mut line = String::new();
    let mut lines = vec![];
    for word in text.split(' ') {
        let next = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
        if ui.measure_sized(&next, HINT) > ui.w && !line.is_empty() {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = next;
        }
    }
    lines.push(line);
    for l in lines {
        if ui.visible(ui.y, 14.0) {
            ui.text_sized(ui.x, ui.y, HINT, &l, c);
        }
        ui.y += 14.0;
    }
    ui.y += 4.0;
}

/// A full-width button at the cursor.
pub(crate) fn wide_button(ui: &mut Ui, label: &str, enabled: bool, tip: &str) -> bool {
    let r = [ui.x, ui.y, ui.w, ROW - 2.0];
    let vis = ui.visible(r[1], r[3]);
    ui.y += ROW + 2.0;
    if !vis {
        return false;
    }
    ui.tooltip(r, tip);
    ui.button_at(r, label, enabled)
}

pub(crate) fn red(th: &ui::Theme) -> crate::gfx::Color {
    let _ = th;
    ui::rgb(0xE0524F, 1.0)
}

pub(crate) fn amber() -> crate::gfx::Color {
    ui::rgb(0xE0A33A, 1.0)
}

pub(crate) fn green() -> crate::gfx::Color {
    ui::rgb(0x58B368, 1.0)
}

/// "0-14, 20, 22": runs of three or more as ranges.
pub(crate) fn fmt_indices(v: &[i32]) -> String {
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        if j - i >= 2 {
            out.push(format!("{}-{}", v[i], v[j]));
            i = j + 1;
        } else {
            out.push(v[i].to_string());
            i += 1;
        }
    }
    out.join(", ")
}

pub(crate) fn parse_indices(s: &str) -> Result<Vec<i32>, String> {
    let mut out = vec![];
    for part in s.split([',', ' ', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        if let Some((a, b)) = part.split_once('-').filter(|(a, _)| !a.is_empty()) {
            let (a, b): (i32, i32) = (a.trim().parse().map_err(|_| format!("\"{part}\" isn't a range like 0-14"))?, b.trim().parse().map_err(|_| format!("\"{part}\" isn't a range like 0-14"))?);
            if (a - b).abs() > 10000 {
                return Err(format!("\"{part}\" is too long"));
            }
            if a <= b {
                out.extend(a..=b);
            } else {
                out.extend((b..=a).rev());
            }
        } else {
            out.push(part.parse().map_err(|_| format!("\"{part}\" isn't a number"))?);
        }
    }
    Ok(out)
}

// ----------------------------------------------------------------------
// Start screen
// ----------------------------------------------------------------------

fn start_screen(ed: &mut CharacterEditor, ui: &mut Ui, acts: &mut Vec<Act>) {
    let th = ui.th;
    ui.begin_area("start", [0.0, 0.0, 1280.0, 720.0]);
    let card = [190.0, 70.0, 900.0, 580.0];
    ui.rect([card[0] + 4.0, card[1] + 4.0, card[2], card[3]], [0.0, 0.0, 0.0, 0.3]);
    ui.rect(card, th.body);
    ui.border(card, 1.0, th.border);
    ui.custom(CUSTOM_TITLE, [card[0] + 34.0, card[1] + 28.0, 500.0, 40.0]);
    ui.text_sized(card[0] + 36.0, card[1] + 74.0, 13.0, "Make a new character or fix one: animations, offsets, camera and health icon.", th.dim);
    ui.rect([card[0] + 30.0, card[1] + 100.0, card[2] - 60.0, 1.0], th.rule);

    // Left: what to do.
    let x = card[0] + 30.0;
    let mut y = card[1] + 120.0;
    let mut big = |ui: &mut Ui, label: &str, sub: &str, enabled: bool| -> bool {
        let r = [x, y, 300.0, 46.0];
        y += 56.0;
        if enabled {
            ui.tooltip(r, sub);
        }
        let hit = ui.button_at_sized(r, "", enabled, 14.0);
        let c = if enabled { th.text } else { th.dim };
        ui.text_sized(r[0] + 14.0, r[1] + 6.0, 14.0, label, c);
        ui.text_sized(r[0] + 14.0, r[1] + 26.0, 11.0, sub, th.dim);
        hit
    };
    if big(ui, "New character", "Start from the usual animations (Ctrl+N)", true) {
        acts.push(Box::new(|ed, _, a| ed.run_pending(Pending::New, a)));
    }
    if big(ui, "Open a character", "From the game or any mod folder (Ctrl+O)", true) {
        acts.push(Box::new(|ed, _, _| ed.show_open()));
    }
    if big(ui, "Import a Psych Engine character", "Converts its .json; images stay where they are", cfg!(feature = "dialog")) {
        acts.push(Box::new(|ed, _, _| {
            if let Some(p) = crate::chart_editor::open_dialog("Psych Engine character", &["json"]) {
                ed.import_psych(&p);
            }
        }));
    }
    if let Some((e, _, t)) = &ed.recovery {
        let sub = format!("{} ({}), {}", if e.name.is_empty() { &e.source.id } else { &e.name }, e.source.id, super::ago(*t));
        let r = [x + 306.0, card[1] + 120.0 + 3.0 * 56.0 + 12.0, 22.0, 22.0];
        if big(ui, "Recover unsaved work", &sub, true) {
            acts.push(Box::new(|ed, _, _| ed.recover()));
        }
        ui.tooltip(r, "Throw the unsaved work away");
        if ui.button_at(r, "x", true) {
            acts.push(Box::new(|ed, _, _| ed.discard_recovery()));
        }
    }
    if big(ui, "Back to the main menu", "Esc", true) {
        acts.push(Box::new(|ed, _, a| ed.run_pending(Pending::Quit, a)));
    }
    ui.text_sized(x, card[1] + card[3] - 54.0, 11.0, "Tip: drop a character .json (V-Slice or Psych) on this", th.dim);
    ui.text_sized(x, card[1] + card[3] - 40.0, 11.0, "window to open it. F1 lists every shortcut.", th.dim);

    // Right: recent characters.
    let rx = card[0] + 370.0;
    let rw = card[2] - 400.0;
    ui.text_sized(rx, card[1] + 118.0, 14.0, "Recent characters", th.text);
    let mut y = card[1] + 144.0;
    if ed.recent.is_empty() {
        ui.text_sized(rx, y + 4.0, 12.0, "Nothing yet. Characters you open or save show up here,", th.dim);
        ui.text_sized(rx, y + 20.0, 12.0, "newest first.", th.dim);
    }
    let mut remove = None;
    for (i, r) in ed.recent.iter().enumerate().take(9) {
        let row = [rx, y, rw, 44.0];
        y += 47.0;
        let x_r = [row[0] + row[2] - 26.0, row[1] + 11.0, 22.0, 22.0];
        let hot = ui.hot(row);
        ui.rect(row, if hot { th.select } else { th.solid });
        ui.border(row, 1.0, th.rule);
        let name = if r.name.is_empty() { r.id.clone() } else { r.name.clone() };
        let exists = funkin_core::vfs::is_file(&r.file);
        ui.text_sized(row[0] + 10.0, row[1] + 5.0, 14.0, &name, if exists { th.text } else { th.dim });
        let sub = format!("{}  |  {}  |  {}{}", r.id, r.origin, super::ago(r.time), if exists { "" } else { "  |  file missing" });
        let sub = ui.fit_head(&sub, row[2] - 50.0, 11.0);
        ui.text_sized(row[0] + 10.0, row[1] + 25.0, 11.0, &sub, th.dim);
        ui.tooltip(row, &r.file.display().to_string());
        if ui.button_at(x_r, "x", true) {
            remove = Some(i);
        } else if exists && ui.click(row) {
            let e = CharacterEditor::recent_entry(r);
            acts.push(Box::new(move |ed, _, _| ed.open_entry(&e)));
        }
    }
    if let Some(i) = remove {
        ed.recent.remove(i);
        ed.save_prefs();
    }
    ui.end_area();
}

// ----------------------------------------------------------------------
// Edit screen
// ----------------------------------------------------------------------

fn top_bar(ed: &mut CharacterEditor, ui: &mut Ui, acts: &mut Vec<Act>) {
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
    if button(ui, "< Start", true, "Back to the start screen (Esc)") {
        acts.push(Box::new(|ed, _, a| ed.guarded(Pending::Start, a)));
    }
    let undo = ed.can_undo();
    let redo = ed.can_redo();
    if button(ui, "Undo", undo, "Undo (Ctrl+Z)") {
        ed.undo();
    }
    if button(ui, "Redo", redo, "Redo (Ctrl+Y or Ctrl+Shift+Z)") {
        ed.redo();
    }
    let title = format!("{}  ({})", ed.display_name(), ed.src.id);
    let origin = if ed.dirty() { format!("{}  -  unsaved changes", ed.src.origin) } else { ed.src.origin.clone() };
    let tx = x + 14.0;
    let title = ui.fit_head(&title, 420.0, 14.0);
    ui.text_sized(tx, 4.0, 14.0, &title, th.text);
    ui.text_sized(tx, 21.0, 11.0, &origin, if ed.dirty() { amber() } else { th.dim });
    // Right side.
    let labels: [(&str, &str); 4] = [("Help (F1)", "Every shortcut"), ("Test in a song (F5)", "Play a song with this character in it"), ("Save as...", "Save into a mod (Ctrl+Shift+S)"), ("Save", "Save (Ctrl+S)")];
    let mut rx = 1274.0;
    for (i, (l, tip)) in labels.iter().enumerate() {
        let w = ui.measure_sized(l, ui::BUTTON_SIZE) + 22.0;
        rx -= w;
        let b = [rx, 7.0, w, 24.0];
        rx -= 4.0;
        ui.tooltip(b, tip);
        let enabled = i != 3 || ed.dirty() || ed.src.path.is_none();
        if ui.button_at(b, l, enabled) {
            match i {
                0 => acts.push(Box::new(|ed, _, _| ed.show_modal(Modal::Help, 640.0, 560.0))),
                1 => acts.push(Box::new(|ed, reg, _| ed.open_test_dialog(reg))),
                2 => acts.push(Box::new(|ed, _, _| ed.open_save_dialog())),
                _ => acts.push(Box::new(|ed, _, _| ed.save())),
            }
        }
    }
    ui.end_area();
}

/// The left panel: the character as a whole.
fn character_panel(ed: &mut CharacterEditor, ui: &mut Ui, dt: f32, acts: &mut Vec<Act>) {
    let mut win = ed.wins[0].clone();
    let fixed = win.rect;
    if ui.begin_window("char", "Character", &mut win, false, false, dt) {
        let th = ui.th;
        ui.label_w = 92.0;
        let d = &mut ed.doc;
        ui.begin_frame("Basics");
        if text_row(ui, "name", "Name", &mut d.name, "e.g. Daddy Dearest", "The name the game shows for this character.") {
            ed.edit_kind = "name".into();
        }
        let mut id = ed.src.id.clone();
        if text_row(ui, "id", "ID", &mut id, "file name", "The file name (data/characters/<id>.json).\nSongs pick characters by this id.") {
            let c = super::clean_id(&id);
            if !c.is_empty() && c != ed.src.id {
                ed.src.id = c;
                // A new name is a new file.
                ed.src.path = None;
                ed.notice("New id: Save will ask where to put the file.", false);
            }
        }
        let d = &mut ed.doc;
        let y = ui.y;
        if let Some(r) = ui.field_row("Image") {
            ui.tooltip([ui.x, y, ui.w, ROW], "The sprite sheet, as an image key: characters/BOYFRIEND\nmeans images/characters/BOYFRIEND.png + .xml.\nA library prefix like shared: is optional.");
            let fr = [r[0], r[1], r[2] - 62.0, r[3]];
            if text_box(ui, "asset", fr, &mut d.asset_path, "characters/name") {
                ed.edit_kind = "asset".into();
            }
            if ui.button_at([r[0] + r[2] - 58.0, r[1], 58.0, r[3]], "Browse", cfg!(feature = "dialog")) {
                acts.push(Box::new(|ed, _, _| browse_image(ed)));
            }
        }
        let d = &mut ed.doc;
        let y = ui.y;
        if let Some(r) = ui.field_row("Type") {
            ui.tooltip([ui.x, y, ui.w, ROW], "What kind of sprite sheet the image is.\nMulti types let animations use their own images.");
            let items: Vec<String> = RENDER_NAMES.iter().map(|s| s.to_string()).collect();
            let sel = RENDER_TYPES.iter().position(|t| *t == d.render_type);
            let text = sel.map(|i| items[i].clone()).unwrap_or_else(|| d.render_type.clone());
            if let Some(i) = ui.dropdown_text_at("render", r, &text, &items, sel, 260.0) {
                d.render_type = RENDER_TYPES[i].to_owned();
                ed.edit_kind = "render".into();
            }
        }
        match &ed.pv.error {
            Some(e) => hint_col(ui, e, red(&th)),
            None if ed.pv.actor.is_some() => {
                let n = ed.pv.prefixes.get("").map(|p| p.len()).unwrap_or(0);
                let what = if ed.doc.is_animate() { "labels/symbols" } else { "prefixes" };
                hint_col(ui, &format!("Image found: {n} {what} to pick from."), green());
            }
            None => {}
        }
        ui.end_frame();

        let d = &mut ed.doc;
        ui.begin_frame("Look");
        if num_row(ui, "scale", "Scale", &mut d.scale, 0.05, 20.0, 0.05, 2, "How big the character is drawn. Pixel characters are usually 6.") {
            ed.edit_kind = "scale".into();
        }
        let d = &mut ed.doc;
        if check_row(ui, "Flip horizontally", &mut d.flip_x, "Mirror the sprite (flipX). The player side is mirrored once\nmore by the game, so draw players facing left.") {
            ed.edit_kind = "flip".into();
        }
        let mut smooth = !d.is_pixel;
        if check_row(ui, "Smooth pixels (antialiasing)", &mut smooth, "Turn off for pixel art so it stays crisp (isPixel).") {
            d.is_pixel = !smooth;
            ed.edit_kind = "pixel".into();
        }
        let d = &mut ed.doc;
        if pair_row(ui, "gofs", "Position", &mut d.offsets, 1.0, "Moves the whole character (every animation) on the stage.") {
            ed.edit_kind = "gofs".into();
        }
        ui.end_frame();

        let d = &mut ed.doc;
        ui.begin_frame("Singing and dancing");
        if num_row(ui, "singtime", "Sing time", &mut d.sing_time, 0.0, 64.0, 1.0, 2, "Steps a sing pose is held after a note before going back\nto idle. 4 steps = 1 beat; the default is 8.") {
            ed.edit_kind = "singtime".into();
        }
        let d = &mut ed.doc;
        if num_row(ui, "danceevery", "Dance every", &mut d.dance_every, 0.0, 16.0, 0.25, 2, "Beats between idle bops. Dancers (danceLeft / danceRight)\nusually use 1; 0 never bops.") {
            ed.edit_kind = "danceevery".into();
        }
        let d = &mut ed.doc;
        let y = ui.y;
        if let Some(r) = ui.field_row("Starts in") {
            ui.tooltip([ui.x, y, ui.w, ROW], "The animation the character starts in (startingAnimation).");
            let mut items = vec!["(idle, the default)".to_owned()];
            items.extend(d.animations.iter().map(|a| a.name.clone()));
            let sel = if d.starting_animation.is_empty() { Some(0) } else { d.animations.iter().position(|a| a.name == d.starting_animation).map(|i| i + 1) };
            let text = if d.starting_animation.is_empty() { items[0].clone() } else { d.starting_animation.clone() };
            if let Some(i) = ui.dropdown_text_at("start", r, &text, &items, sel, 200.0) {
                d.starting_animation = if i == 0 { String::new() } else { items[i].clone() };
                ed.edit_kind = "startanim".into();
            }
        }
        ui.end_frame();

        let d = &mut ed.doc;
        ui.begin_frame("Camera");
        if pair_row(ui, "cam", "Look at", &mut d.camera_offsets, 5.0, "Where the camera points while this character sings, from\nthe middle of the character. Drag the blue + in the\npreview, or use Alt + arrow keys.") {
            ed.edit_kind = "camera".into();
        }
        ui.end_frame();

        icon_section(ed, ui);

        let d = &mut ed.doc;
        ui.begin_frame("Game over");
        let mut custom = d.death.is_some();
        if check_row(ui, "Custom game-over camera", &mut custom, "Where the camera goes when this character dies (the player).") {
            d.death = if custom { Some(Default::default()) } else { None };
            ed.edit_kind = "death".into();
        }
        if let Some(mut death) = ed.doc.death.clone() {
            let mut ch = false;
            ch |= pair_row(ui, "dcam", "Look at", &mut death.camera_offsets, 5.0, "The game-over camera point (the red + in the preview).");
            ch |= num_row(ui, "dzoom", "Zoom", &mut death.camera_zoom, 0.1, 5.0, 0.05, 2, "Camera zoom on the game-over screen (1 = the stage's).");
            ch |= num_row(ui, "ddelay", "Delay (s)", &mut death.pre_transition_delay, 0.0, 10.0, 0.1, 2, "Seconds to wait after dying before the game-over music.");
            if ch {
                ed.doc.death = Some(death);
                ed.edit_kind = "death".into();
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

fn icon_section(ed: &mut CharacterEditor, ui: &mut Ui) {
    ui.begin_frame("Health icon");
    let mut h = ed.doc.health_icon.clone().unwrap_or_default();
    let before = h.clone();
    let y = ui.y;
    if let Some(r) = ui.field_row("Icon id") {
        ui.tooltip([ui.x, y, ui.w, ROW], "Which icon shows on the health bar: images/icons/icon-<id>.png.\nEmpty uses the character's id.");
        let fr = [r[0], r[1], r[2] - 62.0, r[3]];
        let placeholder = ed.src.id.clone();
        text_box(ui, "iconid", fr, &mut h.id, &placeholder);
        let icons = ed.icons_cache.get_or_insert_with(|| icon_ids(&ed.assets, ed.src.image_root.as_deref())).clone();
        let sel = icons.iter().position(|i| *i == h.id);
        if let Some(i) = ui.dropdown_text_at("iconpick", [r[0] + r[2] - 58.0, r[1], 58.0, r[3]], "Pick", &icons, sel, 180.0) {
            h.id = icons[i].clone();
        }
    }
    let pr = [ui.x + ui.label_w, ui.y, 150.0, 80.0];
    if ui.visible(pr[1], pr[3]) {
        let th = ui.th;
        ui.rect(pr, th.field);
        ui.border(pr, 1.0, th.field_border);
        ui.custom(CUSTOM_ICON, [pr[0] + 4.0, pr[1] + 4.0, pr[2] - 8.0, pr[3] - 8.0]);
    }
    ui.y += pr[3] + 6.0;
    check_row(ui, "Pixel-art icon", &mut h.is_pixel, "Draw the icon without smoothing.");
    check_row(ui, "Flip icon", &mut h.flip_x, "Mirror the icon.");
    num_row(ui, "iconscale", "Icon scale", &mut h.scale, 0.1, 5.0, 0.05, 2, "Icon size (1 = normal).");
    pair_row(ui, "iconofs", "Icon offset", &mut h.offsets, 1.0, "Nudges the icon on the health bar.");
    if h != before {
        ed.doc.health_icon = Some(h);
        ed.edit_kind = "icon".into();
    }
    ui.end_frame();
}

/// Icon ids with images: the game's (and its mods') and the source folder's.
fn icon_ids(assets: &crate::assets::Assets, root: Option<&Path>) -> Vec<String> {
    let mut dirs = vec![assets.root.join("images").join("icons")];
    if let Some(r) = root {
        dirs.push(r.join("images").join("icons"));
    }
    let mut out: Vec<String> = dirs
        .iter()
        .flat_map(|d| funkin_core::vfs::read_dir(d).unwrap_or_default())
        .filter_map(|e| e.name.strip_prefix("icon-").and_then(|n| n.strip_suffix(".png")).map(str::to_owned))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The animation list (right, top).
fn anim_list(ed: &mut CharacterEditor, ui: &mut Ui, dt: f32) {
    let mut win = ed.wins[1].clone();
    let fixed = win.rect;
    let title = format!("Animations ({})", ed.doc.animations.len());
    if ui.begin_window("anims", &title, &mut win, false, false, dt) {
        let th = ui.th;
        // Buttons first (fixed at the top of the window).
        let labels = [("+ Add", true), ("Copy", !ed.doc.animations.is_empty()), ("Delete", !ed.doc.animations.is_empty()), ("Up", ed.sel > 0), ("Down", ed.sel + 1 < ed.doc.animations.len())];
        let tips = ["New animation (Ctrl+N)", "Duplicate the selected one (Ctrl+D)", "Delete the selected one (undo brings it back)", "Move it up the list", "Move it down the list"];
        let y0 = ui.y;
        ui.y = win.rect[1] + TITLE_H + 6.0;
        match ui.hbox_buttons(&labels, &tips) {
            Some(0) => {
                let guess = String::new();
                ed.add_anim("anim", &guess);
            }
            Some(1) => ed.duplicate_anim(),
            Some(2) => ed.delete_anim(),
            Some(3) => ed.move_anim(-1),
            Some(4) => ed.move_anim(1),
            _ => {}
        }
        let _ = y0;
        // The list, in a box of its own that scrolls.
        let lb = [win.rect[0] + 8.0, ui.y, win.rect[2] - 16.0, win.rect[1] + win.rect[3] - ui.y - 40.0];
        ui.rect(lb, th.field);
        ui.border(lb, 1.0, th.field_border);
        let rh = 22.0;
        let n = ed.doc.animations.len();
        let max = (n as f32 * rh - lb[3] + 4.0).max(0.0);
        if ui.hot(lb) && ui.input.wheel != 0.0 {
            ed.list_scroll = (ed.list_scroll - ui.input.wheel * rh * 2.0).clamp(0.0, max);
            ui.input.wheel = 0.0;
        }
        // Keep the selection in view.
        let sel_y = ed.sel as f32 * rh;
        if sel_y < ed.list_scroll {
            ed.list_scroll = sel_y;
        } else if sel_y + rh > ed.list_scroll + lb[3] - 4.0 {
            ed.list_scroll = sel_y + rh - lb[3] + 4.0;
        }
        ed.list_scroll = ed.list_scroll.clamp(0.0, max);
        let mut clicked = None;
        for (i, a) in ed.doc.animations.iter().enumerate() {
            let y = lb[1] + 2.0 + i as f32 * rh - ed.list_scroll;
            if y < lb[1] || y + rh > lb[1] + lb[3] {
                continue;
            }
            let r = [lb[0] + 2.0, y, lb[2] - 4.0, rh];
            let sel = i == ed.sel;
            if sel {
                ui.rect(r, th.select);
            } else if ui.hot(r) {
                ui.rect(r, [th.select[0], th.select[1], th.select[2], 0.4]);
            }
            let bad = ed.problems.iter().filter(|p| p.anim == Some(i)).map(|p| p.severity).max();
            let mark = match bad {
                Some(Severity::Error) => Some(red(&th)),
                Some(Severity::Warning) => Some(amber()),
                None => None,
            };
            if let Some(c) = mark {
                ui.disc(r[0] + 8.0, r[1] + rh / 2.0, 4.0, c);
            }
            let name = if a.name.is_empty() { "(no name)" } else { &a.name };
            ui.text_sized(r[0] + 18.0, r[1] + 4.0, 12.0, name, if sel { th.select_text } else { th.text });
            let pre = ui.fit_head(&a.prefix, 130.0, 11.0);
            let pw = ui.measure_sized(&pre, 11.0);
            ui.text_sized(r[0] + r[2] - pw - 6.0, r[1] + 5.0, 11.0, &pre, th.dim);
            if ui.click(r) {
                clicked = Some(i);
            }
        }
        if n == 0 {
            ui.text_sized(lb[0] + 8.0, lb[1] + 8.0, 12.0, "No animations yet: click + Add.", th.dim);
        }
        if let Some(i) = clicked {
            ed.select(i);
        }
        ui.y = lb[1] + lb[3] + 6.0;
        ui.x = win.rect[0] + 8.0;
        ui.w = win.rect[2] - 16.0;
        if wide_button(ui, "Add the usual animations that are missing", true, "Adds idle (or danceLeft/danceRight) and singLEFT/DOWN/UP/RIGHT,\nguessing prefixes from the image.") {
            ed.add_missing_standard();
        }
        // Nothing scrolls the window itself.
        ui.y = win.rect[1] + win.rect[3] - TITLE_H - 10.0;
        ui.end_window(&mut win);
        win.scroll = 0.0;
    }
    win.rect = fixed;
    ed.wins[1] = win;
}

/// The selected animation (right, bottom).
fn anim_panel(ed: &mut CharacterEditor, ui: &mut Ui, dt: f32) {
    let mut win = ed.wins[2].clone();
    let fixed = win.rect;
    let sel = ed.sel;
    let title = ed.doc.animations.get(sel).map(|a| format!("Animation: {}", a.name)).unwrap_or_else(|| "Animation".into());
    if ui.begin_window("anim", &title, &mut win, false, false, dt) {
        ui.label_w = 82.0;
        if sel >= ed.doc.animations.len() {
            hint(ui, "Add an animation, or pick one from the list above.");
        } else {
            let mut a = ed.doc.animations[sel].clone();
            let before = a.clone();
            let mut kind = "anim";
            if text_row(ui, &format!("aname{sel}"), "Name", &mut a.name, "e.g. singLEFT", "What the game calls it: idle, singLEFT, singDOWN, singUP, singRIGHT,\nsingLEFTmiss..., danceLeft/danceRight for dancers, hey, cheer...") {
                a.name = a.name.trim().to_owned();
                kind = "aname";
            }
            // Prefix: typed, or picked from the image.
            let key = if ed.doc.is_multi() && !a.asset_path.is_empty() { a.asset_path.clone() } else { String::new() };
            let list = ed.pv.prefixes.get(&key).cloned().unwrap_or_default();
            let y = ui.y;
            let animate = ed.doc.is_animate();
            if let Some(r) = ui.field_row(if animate { "Label" } else { "Prefix" }) {
                ui.tooltip([ui.x, y, ui.w, ROW], if animate { "The Animate frame label (or symbol) this animation plays." } else { "Which frames of the sprite sheet this animation plays: every\nframe whose name starts with this. Pick from the list." });
                let fr = [r[0], r[1], r[2] - 62.0, r[3]];
                if text_box(ui, &format!("aprefix{sel}"), fr, &mut a.prefix, "frame name prefix") {
                    kind = "aprefix";
                }
                let items: Vec<String> = list.iter().map(|p| format!("{}{}  ({} frame{})", if p.symbol { "[symbol] " } else { "" }, p.prefix, p.frames, if p.frames == 1 { "" } else { "s" })).collect();
                let cur = list.iter().position(|p| p.prefix == a.prefix);
                if let Some(i) = ui.dropdown_text_at("prefixpick", [r[0] + r[2] - 58.0, r[1], 58.0, r[3]], "Pick", &items, cur, 300.0) {
                    let p = &list[i];
                    a.prefix = p.prefix.clone();
                    if animate {
                        a.anim_type = if p.symbol { "symbol".into() } else if a.anim_type == "symbol" { String::new() } else { a.anim_type.clone() };
                    }
                    kind = "aprefix";
                }
            }
            if list.is_empty() && ed.pv.error.is_none() && !ed.doc.asset_path.is_empty() {
                let th = ui.th;
                hint_col(ui, "No prefixes found in this image.", red(&th));
            }
            let mut idx = fmt_indices(&a.frame_indices);
            let id = format!("aidx{sel}");
            if text_row(ui, &id, "Frames", &mut idx, "all frames", "Leave empty to play every frame of the prefix.\nOr list frame numbers: 0, 1, 2 or ranges like 0-14.") {
                match parse_indices(&idx) {
                    Ok(v) => {
                        a.frame_indices = v;
                        kind = "aidx";
                    }
                    Err(e) => ed.notice(&format!("Frames: {e}."), true),
                }
            }
            if num_row(ui, &format!("afps{sel}"), "Speed (fps)", &mut a.frame_rate, 1.0, 240.0, 1.0, 2, "Frames per second; 24 is normal.") {
                kind = "afps";
            }
            if check_row(ui, "Loop (repeat until something else plays)", &mut a.looped, "Idles of dancers and held poses loop; sing poses usually don't.") {
                kind = "aloop";
            }
            if pair_row(ui, &format!("aofs{sel}"), "Offset", &mut a.offsets, 1.0, "Lines this animation up with the others. Use the arrow keys\n(Shift = 10 px) or drag the character in the preview.\nThe faint ghost behind shows the idle pose to match.") {
                kind = "aofs";
            }
            let mut fl = [a.flip_x, a.flip_y];
            let y = ui.y;
            let r = [ui.x, y, ui.w / 2.0, ROW];
            ui.tooltip(r, "Mirror only this animation.");
            ui.checkbox_at(r, "Flip X", &mut fl[0], true);
            ui.checkbox_at([ui.x + ui.w / 2.0, y, ui.w / 2.0, ROW], "Flip Y", &mut fl[1], true);
            ui.y += ROW;
            if fl != [a.flip_x, a.flip_y] {
                a.flip_x = fl[0];
                a.flip_y = fl[1];
                kind = "aflip";
            }
            if ed.doc.is_multi() {
                if text_row(ui, &format!("aimg{sel}"), "Own image", &mut a.asset_path, "the main image", "Multi types: the image this animation comes from,\nif it isn't the main one (e.g. a separate death sheet).") {
                    kind = "aimg";
                }
            }
            if animate {
                let y = ui.y;
                if let Some(r) = ui.field_row("Plays") {
                    ui.tooltip([ui.x, y, ui.w, ROW], "A frame label on the main timeline, or a symbol's own timeline.");
                    let items = vec!["a frame label".to_owned(), "a symbol".to_owned()];
                    let s = usize::from(a.anim_type == "symbol");
                    if let Some(i) = ui.dropdown_at("animtype", r, &items, Some(s), 140.0) {
                        a.anim_type = if i == 1 { "symbol".into() } else if a.anim_type == "symbol" { String::new() } else { a.anim_type.clone() };
                        kind = "atype";
                    }
                }
            }
            ui.space(4.0);
            let is_start = ed.doc.starting_animation == a.name;
            match ui.hbox_buttons(&[("Play (Space)", true), ("Make it the starting pose", !is_start)], &["Replay it in the preview", "The character starts in this animation"]) {
                Some(0) => ed.pv.play(&a.name),
                Some(1) => {
                    ed.doc.starting_animation = a.name.clone();
                    ed.edit_kind = "startanim".into();
                }
                _ => {}
            }
            // Problems with this animation.
            let th = ui.th;
            for p in ed.problems.iter().filter(|p| p.anim == Some(sel)).cloned().collect::<Vec<_>>() {
                hint_col(ui, &p.text, if p.severity == Severity::Error { red(&th) } else { amber() });
            }
            let extra = a.extra_keys();
            if !extra.is_empty() {
                hint(ui, &format!("Also kept as is: {}.", extra.join(", ")));
            }
            if a != before {
                if a.name != before.name {
                    // Renaming the starting animation renames the reference too.
                    if ed.doc.starting_animation == before.name && !before.name.is_empty() {
                        ed.doc.starting_animation = a.name.clone();
                    }
                    ed.pv.anim = a.name.clone();
                }
                let name = a.name.clone();
                ed.doc.animations[sel] = a;
                ed.edit_kind = kind.into();
                if kind == "aprefix" || kind == "aidx" || kind == "aloop" || kind == "afps" {
                    // Show the change.
                    ed.pv.anim = name;
                    ed.pv.paused = false;
                }
            }
        }
        ui.end_window(&mut win);
    }
    win.rect = fixed;
    ed.wins[2] = win;
}

/// The bars over the preview: view options (top) and playback / problems (bottom).
fn preview_bars(ed: &mut CharacterEditor, ui: &mut Ui, acts: &mut Vec<Act>) {
    let th = ui.th;
    let bg = [th.body[0], th.body[1], th.body[2], 0.92];
    // Top: the slot, ghost, camera, zoom.
    let r = [332.0, 44.0, 616.0, 32.0];
    ui.begin_area("viewbar", r);
    ui.rect(r, bg);
    ui.border(r, 1.0, th.border);
    let items: Vec<String> = Role::ALL.iter().map(|r| r.label().to_owned()).collect();
    let sel = Role::ALL.iter().position(|x| *x == ed.role);
    let dr = [r[0] + 6.0, r[1] + 5.0, 170.0, 22.0];
    ui.tooltip(dr, "Which side of the stage to preview on (Tab). The player side\nis mirrored, as in a song.");
    if let Some(i) = ui.dropdown_at("role", dr, &items, sel, 170.0) {
        ed.role = Role::ALL[i];
        ed.pv.refit = true;
        ed.save_prefs();
    }
    let cr = [r[0] + 186.0, r[1] + 3.0, 70.0, 26.0];
    ui.tooltip(cr, "A faint copy of the idle pose behind, to line offsets up with (G).");
    if ui.checkbox_at(cr, "Ghost", &mut ed.ghost, true) {
        ed.save_prefs();
    }
    let cr = [r[0] + 262.0, r[1] + 3.0, 84.0, 26.0];
    ui.tooltip(cr, "Show the camera points: blue = singing, red = game over (C).\nDrag them to move them.");
    if ui.checkbox_at(cr, "Camera", &mut ed.show_camera, true) {
        ed.save_prefs();
    }
    let zx = r[0] + r[2] - 196.0;
    ui.text_sized(zx, r[1] + 9.0, 12.0, &format!("Zoom {:>3.0}%", ed.pv.zoom * 100.0), th.text);
    for (i, (l, tip)) in [("-", "Zoom out (-, or the mouse wheel)"), ("+", "Zoom in (+, or the mouse wheel)"), ("Fit", "Fit the character in view (F)")].iter().enumerate() {
        let b = [zx + 84.0 + i as f32 * 32.0, r[1] + 5.0, if i == 2 { 40.0 } else { 28.0 }, 22.0];
        ui.tooltip(b, tip);
        if ui.button_at(b, l, true) {
            match i {
                0 => ed.pv.zoom_at(1.0 / 1.2, [640.0, 360.0]),
                1 => ed.pv.zoom_at(1.2, [640.0, 360.0]),
                _ => ed.pv.refit = true,
            }
        }
    }
    ui.end_area();

    // Bottom: playback.
    let r = [332.0, 682.0, 616.0, 32.0];
    ui.begin_area("playbar", r);
    ui.rect(r, bg);
    ui.border(r, 1.0, th.border);
    let mut x = r[0] + 6.0;
    for (i, (l, tip)) in [("<", "Previous frame (,)"), ("Play/Pause", "Play or pause (Space)"), (">", "Next frame (.)")].iter().enumerate() {
        let w = if i == 1 { 84.0 } else { 28.0 };
        let b = [x, r[1] + 5.0, w, 22.0];
        x += w + 4.0;
        ui.tooltip(b, tip);
        if ui.button_at(b, l, ed.pv.actor.is_some()) {
            match i {
                0 => ed.pv.step(-1),
                1 => ed.pv.toggle_pause(),
                _ => ed.pv.step(1),
            }
        }
    }
    let info = match ed.pv.frame_info() {
        Some((f, n)) if !ed.pv.anim.is_empty() => format!("{}   frame {f} / {n}{}", ed.pv.anim, if ed.pv.paused { "   (paused)" } else { "" }),
        _ => "nothing playing".into(),
    };
    ui.text_sized(x + 10.0, r[1] + 9.0, 12.0, &info, th.text);
    let end = x + 10.0 + ui.measure_sized(&info, 12.0) + 16.0;
    let help = "Arrows / drag: offset   Right-drag: pan";
    let hw = ui.measure_sized(help, 11.0);
    if r[0] + r[2] - hw - 8.0 > end {
        ui.text_sized(r[0] + r[2] - hw - 8.0, r[1] + 10.0, 11.0, help, th.dim);
    }
    ui.end_area();

    // Problems, above the playbar.
    let probs = ed.problems.clone();
    if !probs.is_empty() {
        let errs = probs.iter().filter(|p| p.severity == Severity::Error).count();
        let warns = probs.len() - errs;
        let shown = if ed.show_problems { probs.len().min(5) } else { 0 };
        let h = 26.0 + shown as f32 * 16.0 + if probs.len() > shown && ed.show_problems { 16.0 } else { 0.0 };
        let r = [332.0, 678.0 - h, 616.0, h];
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
        for (i, p) in probs.iter().take(shown).enumerate() {
            let y = r[1] + 24.0 + i as f32 * 16.0;
            let c = if p.severity == Severity::Error { red(&th) } else { amber() };
            ui.disc(r[0] + 14.0, y + 7.0, 3.0, c);
            let t = ui.fit_head(&p.text, r[2] - 40.0, 11.0);
            let row = [r[0] + 4.0, y, r[2] - 8.0, 16.0];
            ui.text_sized(r[0] + 24.0, y + 1.0, 11.0, &t, th.text);
            if let Some(a) = p.anim {
                ui.tooltip(row, "Click to select that animation");
                if ui.click(row) {
                    acts.push(Box::new(move |ed, _, _| ed.select(a)));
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
        let r = [332.0, 652.0, 180.0, 26.0];
        ui.begin_area("problems", r);
        ui.rect(r, bg);
        ui.border(r, 1.0, green());
        ui.text_sized(r[0] + 10.0, r[1] + 6.0, 12.0, "No problems found", green());
        ui.end_area();
    }
}

fn notices(ed: &CharacterEditor, ui: &mut Ui) {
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

/// Run the open dialog; false when it closed.
fn run_modal(ed: &mut CharacterEditor, m: &mut super::ModalWin, ui: &mut Ui, dt: f32, registry: &SongRegistry, acts: &mut Vec<Act>) -> bool {
    let _ = registry;
    let fade = (m.win.age * 6.0).min(1.0);
    ui.modal_backdrop("modal", fade);
    let title = match &m.kind {
        Modal::Open { .. } => "Open a character",
        Modal::Save(_) => "Save the character",
        Modal::Unsaved(_) => "Unsaved changes",
        Modal::Test(_) => "Test in a song",
        Modal::Help => "Keyboard and mouse",
        Modal::NewChar { .. } => "New character",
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
                    hint(ui, "No characters match.");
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
                    acts.push(Box::new(move |ed, _, a| ed.guarded(Pending::Open(Box::new(e)), a)));
                }
            }
            Modal::Save(form) => {
                let mut id = form.id.clone();
                text_row(ui, "saveid", "Character id", &mut id, "my-character", "The file name. Songs pick the character by this id.");
                form.id = super::clean_id(&id);
                ui.space(2.0);
                ui.text_sized(ui.x, ui.y + 4.0, 13.0, "Save into:", th.text);
                ui.y += ROW;
                for (i, t) in form.targets.iter().enumerate() {
                    let r = [ui.x + 10.0, ui.y, ui.w - 10.0, ROW - 4.0];
                    if ui.option_at(r, &format!("the mod \"{}\"", super::folder_name(t)), form.custom.is_none() && form.target == i, true) {
                        form.target = i;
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
                if text_box(ui, "newmod", [ui.x + 170.0, ui.y, ui.w - 170.0, ROW - 4.0], &mut form.new_mod, "My Characters") {
                    form.target = n;
                    form.custom = None;
                }
                ui.y += ROW;
                let r = [ui.x + 10.0, ui.y, 200.0, ROW - 4.0];
                let custom_label = form.custom.as_ref().map(|c| format!("this folder: {}", c.display())).unwrap_or_else(|| "another folder...".into());
                let custom_label = ui.fit_head(&custom_label, ui.w - 110.0, 12.0);
                if ui.option_at([r[0], r[1], ui.w - 100.0, r[3]], &custom_label, form.custom.is_some(), true) && form.custom.is_none() {
                    form.custom = pick_folder();
                }
                if ui.button_at([ui.x + ui.w - 80.0, ui.y, 80.0, ROW - 4.0], "Browse", cfg!(feature = "dialog")) {
                    if let Some(p) = pick_folder() {
                        form.custom = Some(p);
                    }
                }
                ui.y += ROW + 2.0;
                let mut c = form.copy_images;
                check_row(ui, "Copy the images into it if they're elsewhere", &mut c, "So the mod has everything it needs (a Psych import's sheets, the icon).");
                form.copy_images = c;
                ui.space(4.0);
                let dest = CharacterEditor::save_root(form).map(|r| r.join("data").join("characters").join(format!("{}.json", form.id)));
                match &dest {
                    Some(p) => {
                        let exists = p.is_file() && ed.src.path.as_deref() != Some(p.as_path());
                        hint(ui, &format!("Writes {}", p.display()));
                        if exists {
                            hint_col(ui, "That file exists already and will be replaced.", amber());
                        }
                    }
                    None => hint_col(ui, "Pick where to save.", amber()),
                }
                let by = m.win.rect[1] + m.win.rect[3] - 40.0;
                let bx = m.win.rect[0] + m.win.rect[2] - 200.0;
                if ui.button_at([bx, by, 92.0, 28.0], "Save", dest.is_some() && !form.id.is_empty()) {
                    let f = form.clone();
                    keep = false;
                    acts.push(Box::new(move |ed, _, _| ed.save_form(&f)));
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
                    acts.push(Box::new(move |ed, _, a| {
                        ed.save();
                        if !ed.dirty() {
                            ed.run_pending(pend, a);
                        }
                    }));
                }
                let pend = p.clone();
                if ui.button_at([x0 + 128.0, by, 130.0, 30.0], "Don't save", true) {
                    keep = false;
                    acts.push(Box::new(move |ed, _, a| {
                        ed.discard();
                        ed.run_pending(pend, a);
                    }));
                }
                if ui.button_at([x0 + 266.0, by, 120.0, 30.0], "Cancel", true) {
                    keep = false;
                }
            }
            Modal::Test(form) => {
                hint(ui, "Plays a song with this character swapped in (nothing is saved to the song). Pause and pick Return to come back.");
                let y = ui.y;
                if let Some(r) = ui.field_row("Song") {
                    ui.tooltip([ui.x, y, ui.w, ROW], "The song to play.");
                    if let Some(i) = ui.dropdown_at("tsong", r, &form.songs, Some(form.song), 220.0) {
                        form.song = i;
                    }
                }
                if let Some(r) = ui.field_row("Difficulty") {
                    let items: Vec<String> = DIFFICULTIES.iter().map(|d| d.to_string()).collect();
                    if let Some(i) = ui.dropdown_at("tdiff", r, &items, Some(form.difficulty), 120.0) {
                        form.difficulty = i;
                    }
                }
                if let Some(r) = ui.field_row("As the") {
                    let items: Vec<String> = Role::ALL.iter().map(|r| r.label().to_owned()).collect();
                    let s = Role::ALL.iter().position(|x| *x == form.role);
                    if let Some(i) = ui.dropdown_at("trole", r, &items, s, 180.0) {
                        form.role = Role::ALL[i];
                    }
                }
                let mut b = form.botplay;
                check_row(ui, "Botplay (sit back and watch it sing)", &mut b, "The game plays the notes for you.");
                form.botplay = b;
                let errs = ed.problems.iter().filter(|p| p.severity == Severity::Error).count();
                if errs > 0 {
                    hint_col(ui, &format!("Fix the {errs} problem{} first.", if errs == 1 { "" } else { "s" }), red(&th));
                }
                let by = m.win.rect[1] + m.win.rect[3] - 40.0;
                let bx = m.win.rect[0] + m.win.rect[2] - 220.0;
                if ui.button_at([bx, by, 112.0, 28.0], "Start the song", errs == 0) {
                    let f = form.clone();
                    acts.push(Box::new(move |ed, reg, a| ed.start_test(&f, reg, a)));
                }
                if ui.button_at([bx + 120.0, by, 92.0, 28.0], "Cancel", true) {
                    keep = false;
                }
            }
            Modal::Help => {
                let rows: [(&str, &str); 22] = [
                    ("Ctrl+S", "Save (asks where the first time)"),
                    ("Ctrl+Shift+S", "Save into a mod"),
                    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                    ("Esc", "Back to the start screen / close a dialog"),
                    ("F5", "Test in a song"),
                    ("F1 or ?", "This list"),
                    ("W / S", "Previous / next animation"),
                    ("Ctrl+N / Ctrl+D", "New animation / duplicate it"),
                    ("Arrow keys", "Move the animation's offset 1 px"),
                    ("Shift + arrows", "... 10 px"),
                    ("Alt + arrows", "Move the camera point"),
                    ("Space", "Play / pause the animation"),
                    (", and .", "Previous / next frame"),
                    ("G", "Ghost of the idle pose on / off"),
                    ("C", "Camera points on / off"),
                    ("Tab", "Preview as opponent / player / girlfriend"),
                    ("+ / - / F", "Zoom in / out / fit"),
                    ("Left-drag", "Move the offset (or a camera point)"),
                    ("Right- or middle-drag", "Pan the view"),
                    ("Mouse wheel", "Zoom (over a number: change it)"),
                    ("Enter / Tab", "Apply a text field"),
                    ("Drop a .json", "Open it (V-Slice or Psych)"),
                ];
                for (k, v) in rows {
                    if ui.visible(ui.y, 20.0) {
                        ui.text_sized(ui.x, ui.y + 2.0, 12.0, k, th.accent);
                        ui.text_sized(ui.x + 200.0, ui.y + 2.0, 12.0, v, th.text);
                    }
                    ui.y += 21.0;
                }
                ui.space(4.0);
                hint(ui, "Hover over any field for an explanation of what it does.");
            }
            Modal::NewChar { id, name } => {
                text_row(ui, "newname", "Name", name, "My Character", "The name the game shows.");
                let mut i = id.clone();
                text_row(ui, "newid", "Id", &mut i, "my-character", "The file name; songs pick the character by it.");
                *id = super::clean_id(&i);
                hint(ui, "You start with idle and the four sing animations; pick the image next, then a prefix for each.");
                let by = m.win.rect[1] + m.win.rect[3] - 40.0;
                let bx = m.win.rect[0] + m.win.rect[2] - 200.0;
                if ui.button_at([bx, by, 92.0, 28.0], "Create", !id.is_empty()) {
                    let (i, n) = (id.clone(), name.clone());
                    keep = false;
                    acts.push(Box::new(move |ed, _, _| ed.new_character(&i, &n)));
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

pub(crate) fn pick_folder() -> Option<PathBuf> {
    #[cfg(feature = "dialog")]
    {
        rfd::FileDialog::new().set_title("Pick a mod folder").pick_folder()
    }
    #[cfg(not(feature = "dialog"))]
    {
        None
    }
}

/// Browse for the sprite sheet and turn its path into an image key.
fn browse_image(ed: &mut CharacterEditor) {
    let Some(p) = crate::chart_editor::open_dialog("Sprite sheet (.png, .xml, .txt, Animation.json)", &["png", "xml", "txt", "json"]) else { return };
    match image_key(&p, &ed.assets.root) {
        Some((key, root, kind)) => {
            ed.doc.asset_path = key.clone();
            if let Some(k) = kind {
                if !(ed.doc.is_multi() && ed.doc.render_type.contains(if k == "animateatlas" { "animate" } else { "sparrow" })) {
                    ed.doc.render_type = k.to_owned();
                }
            }
            if root.is_some() {
                ed.src.image_root = root;
                ed.icons_cache = None;
            }
            ed.edit_kind = "asset".into();
            ed.notice(&format!("Image set to {key}."), false);
        }
        None => ed.notice("That file isn't inside an images folder (…/images/…), so the game can't find it.", true),
    }
}

/// `(key, folder to search it in, render type)` for a picked file:
/// `<root>/images/characters/x.png` → `characters/x`. A file in the game's
/// own `<lib>/images` becomes `lib:key` with no extra folder.
pub(crate) fn image_key(p: &Path, game_root: &Path) -> Option<(String, Option<PathBuf>, Option<&'static str>)> {
    let (target, kind) = if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Animation.json") || n.to_string_lossy().to_lowercase().starts_with("spritemap")) {
        (p.parent()?.to_path_buf(), Some("animateatlas"))
    } else {
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let base = p.with_extension("");
        let kind = if ext == "txt" || (!crate::gfx::atlas::with_ext(&base, "xml").exists() && crate::gfx::atlas::with_ext(&base, "txt").exists()) { Some("packer") } else { Some("sparrow") };
        (base, kind)
    };
    let parts: Vec<String> = target.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let at = parts.iter().rposition(|c| c.eq_ignore_ascii_case("images"))?;
    let key = parts[at + 1..].join("/");
    if key.is_empty() {
        return None;
    }
    let root: PathBuf = parts[..at].iter().collect();
    if let (Ok(a), Ok(b)) = (root.canonicalize(), game_root.canonicalize()) {
        if a == b {
            return Some((key, None, kind));
        }
        if a.parent() == Some(b.as_path()) {
            let lib = parts[at - 1].clone();
            return Some((format!("{lib}:{key}"), None, kind));
        }
    }
    Some((key, Some(root), kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices_round_trip() {
        let v = vec![0, 1, 2, 3, 7, 9, 10, 11];
        assert_eq!(fmt_indices(&v), "0-3, 7, 9-11");
        assert_eq!(parse_indices("0-3, 7, 9-11").unwrap(), v);
        assert_eq!(parse_indices("3-1").unwrap(), vec![3, 2, 1]);
        assert_eq!(parse_indices("").unwrap(), Vec::<i32>::new());
        assert!(parse_indices("a").is_err());
        assert_eq!(fmt_indices(&[4, 5]), "4, 5");
    }

    #[test]
    fn picked_files_become_keys() {
        let root = std::env::temp_dir().join("rm-ce-key-test");
        let game = root.join("game");
        let img = root.join("mymod").join("images").join("characters");
        std::fs::create_dir_all(&img).unwrap();
        std::fs::create_dir_all(game.join("shared").join("images")).unwrap();
        std::fs::write(img.join("x.png"), b"").unwrap();
        std::fs::write(img.join("x.xml"), b"").unwrap();
        let (k, r, t) = image_key(&img.join("x.png"), &game).unwrap();
        assert_eq!(k, "characters/x");
        assert_eq!(r.unwrap(), root.join("mymod"));
        assert_eq!(t, Some("sparrow"));
        let g = game.join("shared").join("images").join("characters").join("bf.png");
        let (k, r, _) = image_key(&g, &game).unwrap();
        assert_eq!(k, "shared:characters/bf");
        assert!(r.is_none());
        assert!(image_key(&root.join("loose.png"), &game).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}
