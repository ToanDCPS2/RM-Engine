//! The credits of the mods in use, in front of the game's own scroll: a list
//! of people, with an icon, what they did, a colour and a link each (as Psych
//! Engine's credits menu shows a mod's).
//!
//! They come from each mod's `credits.json`: a list whose entries are either
//! `{ "title": "A heading" }` or `{ "name", "icon", "about", "link", "color" }`
//! (`icon` a picture in `shared/images/credits`, `color` as `#rrggbb`).

use serde::{Deserialize, Serialize};
use winit::keyboard::KeyCode;

use crate::assets::Assets;
use crate::audio::{Audio, Pcm};
use crate::gfx::text::Font;
use crate::gfx::ttf::TtfFont;
use crate::gfx::{Gfx, TexId, VIEW_H, VIEW_W};

#[derive(Deserialize, Serialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Entry {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub link: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
}

/// Between two rows.
const ROW: f32 = 156.0;
const TOP: f32 = 300.0;
const ABOUT_SIZE: f32 = 32.0;

struct Row {
    entry: Entry,
    /// The way into the game's own credits, at the end.
    game: bool,
    icon: Option<TexId>,
    width: f32,
    x: f32,
}

pub struct ModCredits {
    rows: Vec<Row>,
    at: usize,
    /// The row in the middle, easing to `at`.
    shown: f32,
    color: [f32; 3],
    /// Since the last move, for the description box sliding in.
    moved: f32,
    bg: Option<TexId>,
    font: Option<Font>,
    bold: Option<Font>,
    scroll_sfx: Option<std::sync::Arc<Pcm>>,
    time: f32,
    pub tex_mark: usize,
}

/// What a key did.
pub enum Did {
    Nothing,
    /// On to the game's own credits.
    Game,
}

fn color(s: &str) -> Option<[f32; 3]> {
    let hex: String = s.trim().trim_start_matches('#').trim_start_matches("0x").to_owned();
    let v = u32::from_str_radix(hex.get(hex.len().checked_sub(6)?..)?, 16).ok()?;
    Some([16, 8, 0].map(|b| (v >> b & 0xFF) as f32 / 255.0))
}

impl ModCredits {
    /// `None` when no mod in use has credits.
    pub fn new(gfx: &mut Gfx, assets: &Assets) -> Option<Self> {
        let mut entries: Vec<Entry> = vec![];
        for m in funkin_core::vfs::mods() {
            let file = m.join("credits.json");
            let Ok(t) = std::fs::read_to_string(&file) else { continue };
            match serde_json::from_str::<Vec<Entry>>(&t) {
                Ok(l) => entries.extend(l),
                Err(e) => log::warn!("{}: {e}", file.display()),
            }
        }
        if !entries.iter().any(|e| !e.name.is_empty()) {
            return None;
        }
        let tex_mark = gfx.texture_mark();
        let font = assets.font(gfx, "default", false).map_err(|e| log::warn!("credits font: {e}")).ok();
        let bold = assets.font(gfx, "bold", true).map_err(|e| log::warn!("credits font: {e}")).ok();
        let mut rows: Vec<Row> = vec![];
        for entry in entries {
            let icon = (!entry.icon.is_empty())
                .then(|| [entry.icon.clone(), format!("{}-pixel", entry.icon)])
                .and_then(|n| n.into_iter().map(|n| format!("credits/{n}")).find(|n| funkin_core::vfs::exists(&assets.image_path(n).with_extension("png")) || funkin_core::vfs::exists(&assets.image_path(n))))
                .and_then(|n| assets.texture_filtered(gfx, &n, !n.ends_with("-pixel")).ok());
            rows.push(Row { entry, game: false, icon, width: 0.0, x: VIEW_W / 2.0 });
        }
        rows.push(Row { entry: Entry::default(), game: false, icon: None, width: 0.0, x: VIEW_W / 2.0 });
        let game = Entry { name: "Friday Night Funkin".into(), about: "The game's own credits, and RM Engine's.".into(), color: "#9271FD".into(), ..Default::default() };
        rows.push(Row { entry: game, game: true, icon: None, width: 0.0, x: VIEW_W / 2.0 });
        for r in &mut rows {
            let f = if r.entry.name.is_empty() { &bold } else { &font };
            r.width = f.as_ref().map_or(0.0, |f| f.width(r.text(), 1.0));
        }
        let at = rows.iter().position(|r| r.pickable()).unwrap_or(0);
        Some(Self {
            color: color(&rows[at].entry.color).unwrap_or([1.0; 3]),
            shown: at as f32,
            at,
            rows,
            moved: 0.0,
            bg: assets.texture(gfx, "menuDesat").ok(),
            font,
            bold,
            scroll_sfx: assets.sound("default:scrollMenu"),
            time: 0.0,
            tex_mark,
        })
    }

    pub fn key(&mut self, menu: Option<KeyCode>, audio: &Audio, shift: bool) -> Did {
        let step = match menu {
            Some(KeyCode::ArrowUp) => -1,
            Some(KeyCode::ArrowDown) => 1,
            Some(KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space) => {
                let r = &self.rows[self.at];
                if r.game {
                    return Did::Game;
                }
                // Only pages on the web: a mod's file mustn't be able to run anything.
                let link = r.entry.link.trim();
                if link.starts_with("https://") || link.starts_with("http://") {
                    super::main_menu::open_url(link);
                }
                return Did::Nothing;
            }
            _ => return Did::Nothing,
        };
        let n = self.rows.len() as i32;
        let mut at = self.at as i32 + step * if shift { 3 } else { 1 };
        while !self.rows[at.rem_euclid(n) as usize].pickable() {
            at += step;
        }
        self.at = at.rem_euclid(n) as usize;
        self.moved = 0.0;
        if let Some(s) = &self.scroll_sfx {
            audio.play_sfx(s.clone(), 0.4);
        }
        Did::Nothing
    }

    pub fn update(&mut self, dt: f32) {
        self.time += dt;
        self.moved += dt;
        let k = 1.0 - (-12.0 * dt).exp();
        self.shown += (self.at as f32 - self.shown) * k;
        let to = color(&self.rows[self.at].entry.color).unwrap_or([1.0; 3]);
        for i in 0..3 {
            self.color[i] += (to[i] - self.color[i]) * (dt * 4.0).min(1.0);
        }
        for (i, r) in self.rows.iter_mut().enumerate() {
            let away = (i as f32 - self.at as f32).abs();
            let to = if !r.pickable() { (VIEW_W - r.width) / 2.0 } else if away == 0.0 { (VIEW_W - r.width) / 2.0 - 70.0 } else { 200.0 - 40.0 * away };
            r.x += (to - r.x) * if r.pickable() { k } else { 1.0 };
        }
    }

    pub fn draw(&self, gfx: &mut Gfx, vcr: Option<&TtfFont>) {
        gfx.begin([0.0, 0.0, 0.0, 1.0]);
        let [r, g, b] = self.color;
        match self.bg {
            Some(t) => {
                let (w, h) = gfx.texture_size(t);
                gfx.sprite(t, (VIEW_W - w) / 2.0, (VIEW_H - h) / 2.0, 1.0, [r, g, b, 1.0]);
            }
            None => gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [r, g, b, 1.0]),
        }
        for (i, row) in self.rows.iter().enumerate() {
            let y = TOP + (i as f32 - self.shown) * ROW;
            if !(-ROW..VIEW_H + ROW).contains(&y) {
                continue;
            }
            let font = if row.pickable() { &self.font } else { &self.bold };
            let a = if !row.pickable() || i == self.at { 1.0 } else { 0.6 };
            if let Some(f) = font {
                f.set_time(self.time);
                f.draw(gfx, row.text(), row.x, y, 1.0, [1.0, 1.0, 1.0, a]);
            }
            if let Some(t) = row.icon {
                gfx.sprite(t, row.x + row.width + 10.0, y, 1.0, [1.0, 1.0, 1.0, a]);
            }
        }
        let about = self.rows[self.at].entry.about.trim();
        if let (Some(f), false) = (vcr, about.is_empty()) {
            let lines = super::credits::wrap(gfx, f, about, ABOUT_SIZE, 1176.0);
            let lh = f.line_height(ABOUT_SIZE);
            let h = lh * lines.len() as f32;
            // It slides up into place in a quarter of a second.
            let k = (self.moved / 0.25).min(1.0);
            let y = VIEW_H - h - 135.0 + 75.0 * (k * std::f32::consts::FRAC_PI_2).sin();
            gfx.rect(40.0, y - 10.0, 1200.0, h + 25.0, [0.0, 0.0, 0.0, 0.6]);
            for (i, l) in lines.iter().enumerate() {
                let w = f.width(gfx, l, ABOUT_SIZE);
                f.draw(gfx, l, (VIEW_W - w) / 2.0, y + i as f32 * lh, ABOUT_SIZE, [1.0; 4]);
            }
        }
    }
}

impl Row {
    fn pickable(&self) -> bool {
        !self.entry.name.is_empty()
    }

    fn text(&self) -> &str {
        if self.entry.name.is_empty() { &self.entry.title } else { &self.entry.name }
    }
}

/// Psych's `data/credits.txt`: `name::icon::about::link::color`, or a heading.
pub fn from_psych(text: &str) -> Vec<Entry> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(|l| {
            let f: Vec<String> = l.replace("\\n", "\n").split("::").map(|s| s.trim().to_owned()).collect();
            if f.len() <= 1 {
                return Entry { title: f.into_iter().next().unwrap_or_default(), ..Default::default() };
            }
            let at = |i: usize| f.get(i).cloned().unwrap_or_default();
            let c = at(4);
            Entry {
                name: at(0),
                icon: at(1),
                about: at(2),
                link: at(3),
                color: color(&c).map(|_| format!("#{}", &c[c.len() - 6..])).unwrap_or_default(),
                ..Default::default()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psych_credits_convert() {
        let l = from_psych("\tBite\r\nJosno::Icon::<Coder>\\nhi::https://x.com/a::0xffF4D03F\nQT::a::b::c");
        assert_eq!(l[0].title, "Bite");
        assert_eq!((l[1].name.as_str(), l[1].about.as_str(), l[1].color.as_str()), ("Josno", "<Coder>\nhi", "#F4D03F"));
        assert_eq!((l[2].name.as_str(), l[2].color.as_str()), ("QT", ""));
    }
}
