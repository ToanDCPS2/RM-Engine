//! RM Engine's script console (` / ~): run a line of Mixtape in the song that's
//! playing, and read what scripts print and the warnings they raise.

use std::collections::VecDeque;
use std::sync::Mutex;

use winit::keyboard::KeyCode;

use crate::gfx::ttf::TtfFont;
use crate::gfx::{Color, Gfx};

/// Lines kept in the console's log.
const KEEP: usize = 600;
const SIZE: f32 = 18.0;
const LINE_H: f32 = 22.0;
const PANEL_H: f32 = 400.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Input,
    Result,
    Print,
    Warn,
    Error,
    Info,
}

static LOG: Mutex<VecDeque<(Kind, String)>> = Mutex::new(VecDeque::new());

/// Add a line to the console's log.
pub fn push(kind: Kind, text: impl Into<String>) {
    let text = text.into();
    let Ok(mut log) = LOG.lock() else { return };
    for l in text.lines() {
        log.push_back((kind, l.to_owned()));
    }
    while log.len() > KEEP {
        log.pop_front();
    }
}

/// The game's logger: env_logger as before (RUST_LOG, warnings by default),
/// and every script print and warning, and every other warning, into the console.
struct CaptureLogger {
    inner: env_logger::Logger,
}

impl log::Log for CaptureLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        self.inner.enabled(m) || m.level() <= log::Level::Info
    }

    fn log(&self, r: &log::Record) {
        if self.inner.matches(r) {
            self.inner.log(r);
        }
        let t = r.target();
        let script = t.starts_with("funkin_script") || t.ends_with("::scripting") || t.contains("psych") || t.contains("codename");
        let kind = match r.level() {
            log::Level::Error => Kind::Error,
            log::Level::Warn => Kind::Warn,
            log::Level::Info if script => Kind::Print,
            _ => return,
        };
        let msg = r.args().to_string();
        push(kind, msg.strip_prefix("script: ").unwrap_or(&msg));
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

/// Install the logger (instead of `env_logger::init`).
pub fn install_logger() {
    let inner = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).build();
    let level = inner.filter().max(log::LevelFilter::Info);
    if log::set_boxed_logger(Box::new(CaptureLogger { inner })).is_ok() {
        log::set_max_level(level);
    }
}

/// The names in a console line that need a `use` (engine classes and script
/// classes: capitalised names not after `.`, outside strings).
pub fn uses(src: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let b = src.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < b.len() {
        let c = b[i];
        if let Some(q) = quote {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == b'"' || c == b'\'' {
            quote = Some(c);
            i += 1;
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let word = &src[start..i];
            let after_dot = start > 0 && b[start - 1] == b'.';
            if !after_dot && word.as_bytes()[0].is_ascii_uppercase() && word != "Self" && !out.iter().any(|w| w == word) {
                out.push(word.to_owned());
            }
            continue;
        }
        i += 1;
    }
    out.iter().map(|w| format!("use {w};\n")).collect()
}

const HELP: &str = "Type Mixtape and press Enter: it runs inside the song that's playing.
  The Mixtape API works here: `help cam`, `help cam.shake`, `help on beat` explain any name.
  cam.shake(0.02, 0.5)                   stats.health = 2.0
  player.play(\"hey\")                    song.beat
  `song_script` is the song's script object; engine classes work as in scripts.
  The game is frozen while the console is open.
  A line without `;` at the end shows its value. Each line runs on its own,
  so a `let` doesn't carry over. Script prints and warnings show here too.
Keys: Enter run, Tab complete a Mixtape API name, Up/Down history, PageUp/PageDown scroll, Ctrl+V paste,
  Ctrl+L or `clear` empties the log, ~ or Esc closes. ~ opens the console
  anywhere but the main menu, where it's still the debug menu.";

#[derive(Default)]
pub struct Console {
    pub open: bool,
    input: String,
    history: Vec<String>,
    hist_pos: Option<usize>,
    /// Lines scrolled up from the bottom.
    scroll: usize,
    blink: f32,
}

/// What a key in the open console asks the game to do.
pub enum ConsoleAction {
    None,
    Close,
    /// Run this Mixtape.
    Run(String),
}

impl Console {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.blink = 0.0;
        if self.open && self.history.is_empty() && LOG.lock().map(|l| l.is_empty()).unwrap_or(true) {
            push(Kind::Info, "RM Engine script console. Type `help` for help.");
        }
    }

    pub fn key(&mut self, code: KeyCode, text: Option<&str>, ctrl: bool) -> ConsoleAction {
        self.blink = 0.0;
        match code {
            KeyCode::Escape => return ConsoleAction::Close,
            KeyCode::Enter | KeyCode::NumpadEnter => {
                let line = std::mem::take(&mut self.input);
                self.hist_pos = None;
                self.scroll = 0;
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    return ConsoleAction::None;
                }
                if self.history.last().map(String::as_str) != Some(trimmed) {
                    self.history.push(trimmed.to_owned());
                }
                push(Kind::Input, format!("> {trimmed}"));
                if let Some(src) = command(trimmed) {
                    return ConsoleAction::Run(src);
                }
            }
            KeyCode::Backspace => {
                if ctrl {
                    let keep = self.input.trim_end().rfind(|c: char| !c.is_alphanumeric() && c != '_').map(|i| i + 1).unwrap_or(0);
                    self.input.truncate(keep);
                } else {
                    self.input.pop();
                }
            }
            KeyCode::ArrowUp if !self.history.is_empty() => {
                let i = match self.hist_pos {
                    Some(i) => i.saturating_sub(1),
                    None => self.history.len() - 1,
                };
                self.hist_pos = Some(i);
                self.input = self.history[i].clone();
            }
            KeyCode::ArrowDown => match self.hist_pos {
                Some(i) if i + 1 < self.history.len() => {
                    self.hist_pos = Some(i + 1);
                    self.input = self.history[i + 1].clone();
                }
                _ => {
                    self.hist_pos = None;
                    self.input.clear();
                }
            },
            KeyCode::Tab => {
                // Complete the Mixtape API name being typed (`cam.sh` → `cam.shake`).
                let start = self.input.rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.')).map(|i| i + 1).unwrap_or(0);
                let word = self.input[start..].to_owned();
                if !word.is_empty() {
                    let found = mixtape_api::complete(&word);
                    match found.len() {
                        0 => {}
                        1 => {
                            self.input.truncate(start);
                            self.input.push_str(&found[0]);
                        }
                        _ => {
                            let common = found.iter().skip(1).fold(found[0].clone(), |acc, f| acc.chars().zip(f.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a).collect());
                            if common.len() > word.len() {
                                self.input.truncate(start);
                                self.input.push_str(&common);
                            } else {
                                push(Kind::Info, found.join("  "));
                            }
                        }
                    }
                }
            }
            KeyCode::PageUp => self.scroll += 8,
            KeyCode::PageDown => self.scroll = self.scroll.saturating_sub(8),
            KeyCode::KeyL if ctrl => clear(),
            KeyCode::KeyV if ctrl => {
                if let Some(t) = arboard::Clipboard::new().ok().and_then(|mut c| c.get_text().ok()) {
                    self.input.push_str(&t.replace(['\r', '\n'], " "));
                }
            }
            _ => {
                if !ctrl {
                    if let Some(t) = text {
                        self.input.extend(t.chars().filter(|c| !c.is_control()));
                    }
                }
            }
        }
        ConsoleAction::None
    }

    pub fn update(&mut self, dt: f32) {
        self.blink += dt;
    }

    pub fn draw(&self, gfx: &mut Gfx, font: Option<&TtfFont>) {
        if !self.open {
            return;
        }
        let Some(f) = font else { return };
        let w = 1280.0;
        gfx.rect(0.0, 0.0, w, PANEL_H, [0.0, 0.0, 0.0, 0.82]);
        gfx.rect(0.0, PANEL_H, w, 2.0, [0.55, 0.3, 0.95, 1.0]);
        let cw = f.width(gfx, "M", SIZE).max(1.0);
        let cols = ((w - 20.0) / cw) as usize;
        // The log, wrapped, newest at the bottom.
        let mut rows: Vec<(Color, String)> = Vec::new();
        if let Ok(log) = LOG.lock() {
            for (k, l) in log.iter() {
                let c = color(*k);
                let chars: Vec<char> = l.chars().collect();
                if chars.is_empty() {
                    rows.push((c, String::new()));
                }
                for chunk in chars.chunks(cols.max(1)) {
                    rows.push((c, chunk.iter().collect()));
                }
            }
        }
        let fit = ((PANEL_H - LINE_H * 1.6) / LINE_H) as usize;
        let max_scroll = rows.len().saturating_sub(fit);
        let scroll = self.scroll.min(max_scroll);
        let end = rows.len() - scroll;
        let start = end.saturating_sub(fit);
        for (n, (c, s)) in rows[start..end].iter().enumerate() {
            f.draw(gfx, s, 10.0, 6.0 + n as f32 * LINE_H, SIZE, *c);
        }
        if scroll > 0 {
            let tag = format!("[{scroll} lines down]");
            let tw = f.width(gfx, &tag, SIZE);
            f.draw(gfx, &tag, w - tw - 10.0, 6.0, SIZE, [1.0, 0.85, 0.3, 1.0]);
        }
        // The input line: its end, if it's longer than the line.
        let y = PANEL_H - LINE_H - 6.0;
        gfx.rect(0.0, y - 4.0, w, LINE_H + 6.0, [0.12, 0.08, 0.2, 0.9]);
        let mut shown: String = format!("> {}", self.input);
        let n = shown.chars().count();
        if n + 1 > cols {
            shown = shown.chars().skip(n + 1 - cols).collect();
        }
        if (self.blink * 2.0) as i32 % 2 == 0 {
            shown.push('_');
        }
        f.draw(gfx, &shown, 10.0, y, SIZE, [1.0, 1.0, 1.0, 1.0]);
    }
}

/// A typed line: `help` and `clear` are handled here; anything else is
/// Mixtape to run.
pub fn command(line: &str) -> Option<String> {
    match line.trim() {
        "help" => {
            push(Kind::Info, HELP);
            if let Some(h) = mixtape_api::help("") {
                push(Kind::Info, h);
            }
        }
        "clear" => clear(),
        q if q.starts_with("help ") => {
            let q = q["help ".len()..].trim();
            match mixtape_api::help(q) {
                Some(h) => push(Kind::Info, h),
                None => match mixtape_api::closest(q) {
                    Some(c) => push(Kind::Warn, format!("no Mixtape API name `{q}`: did you mean `{c}`?")),
                    None => push(Kind::Warn, format!("no Mixtape API name `{q}` (type `help` for the namespaces)")),
                },
            }
        }
        other => return Some(other.to_owned()),
    }
    None
}

/// A result as the console shows it (strings in quotes).
pub fn describe(v: &funkin_script::Value) -> String {
    match v {
        funkin_script::Value::Str(s) => format!("{s:?}"),
        other => other.to_string(),
    }
}

fn clear() {
    if let Ok(mut l) = LOG.lock() {
        l.clear();
    }
}

fn color(k: Kind) -> Color {
    match k {
        Kind::Input => [0.6, 0.85, 1.0, 1.0],
        Kind::Result => [0.55, 1.0, 0.55, 1.0],
        Kind::Print => [0.92, 0.92, 0.92, 1.0],
        Kind::Warn => [1.0, 0.82, 0.3, 1.0],
        Kind::Error => [1.0, 0.42, 0.42, 1.0],
        Kind::Info => [0.75, 0.68, 1.0, 1.0],
    }
}

#[cfg(test)]
mod tests {
    use super::uses;

    #[test]
    fn uses_skip_fields_and_strings() {
        assert_eq!(uses("PlayState::instance.health = FlxG::width"), "use PlayState;\nuse FlxG;\n");
        assert_eq!(uses("trace(\"Not A Class\" + song.Mode)"), "");
        assert_eq!(uses("FlxG::camera.zoom + FlxG::camera.angle"), "use FlxG;\n");
    }
}
