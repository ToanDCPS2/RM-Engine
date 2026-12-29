//! Port of Psych Engine's `DialogueBoxPsych` and `DialogueCharacter`: the
//! dialogue a converted Psych mod's Lua starts with `startDialogue(file, music)`.
//!
//! The file is Psych's `{"dialogue": [{portrait, expression, text, boxState,
//! speed, sound}]}`; portraits are `images/dialogue/<name>.json` (+ Sparrow).
//! The speech bubble, its sounds and the default portraits are Psych's own
//! files: the game download fetches them from Psych Engine's repository into
//! the pack's `psych/` library (a mod's own copies come first). Without them
//! this draws a plain bubble in its place.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use funkin_core::camera::GameCamera;
use serde::Deserialize;

use crate::actor::Actor;
use crate::assets::Assets;
use crate::audio::{Audio, Pcm, Track};
use crate::gfx::text::Font;
use crate::gfx::{Affine, Gfx, VIEW_H, VIEW_W};

const DEFAULT_TEXT_X: f32 = 175.0;
const DEFAULT_TEXT_Y: f32 = 460.0;
const LONG_TEXT_ADD: f32 = 24.0;
const SCROLL_SPEED: f32 = 4000.0;
const OFFSET_POS: f32 = -600.0;
const LEFT_CHAR_X: f32 = -60.0;
const RIGHT_CHAR_X: f32 = -100.0;
const DEFAULT_CHAR_Y: f32 = 60.0;
/// `DialogueCharacter.DEFAULT_SCALE`.
const CHAR_SCALE: f32 = 0.7;
/// `Alphabet`: rows 85 px apart, spaces 28 px, letters 2 px apart (non-bold),
/// wrapping after a space once a row is past 65% of the screen.
const Y_PER_ROW: f32 = 85.0;
const SPACE_W: f32 = 28.0;
const TEXT_SCALE: f32 = 0.7;
const LETTER_LINE: f32 = 110.0;
const IDLE: &str = "-IDLE";
const BOX_TYPES: [&str; 2] = ["normal", "angry"];

/// How far above the line some characters sit (`images/alphabet.json`).
fn letter_up(c: char) -> f32 {
    match c {
        '\'' | '"' => 32.0,
        '*' | '^' => 28.0,
        '\u{201c}' | '\u{201d}' => 24.0,
        '-' | '~' => 16.0,
        '+' => 7.0,
        ':' => 2.0,
        ';' => -2.0,
        ']' => -1.0,
        ',' => -6.0,
        _ => 0.0,
    }
}

#[derive(Deserialize, Default)]
struct DialogueFile {
    #[serde(default)]
    dialogue: Vec<Option<LineData>>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
struct LineData {
    #[serde(default)]
    portrait: Option<String>,
    #[serde(default)]
    expression: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    box_state: Option<String>,
    #[serde(default)]
    speed: Option<f64>,
    #[serde(default)]
    sound: Option<String>,
}

#[derive(Deserialize, Default)]
struct CharFile {
    #[serde(default)]
    image: String,
    #[serde(default)]
    dialogue_pos: String,
    #[serde(default)]
    position: Vec<f32>,
    #[serde(default = "one")]
    scale: f32,
    #[serde(default)]
    no_antialiasing: bool,
    #[serde(default)]
    animations: Vec<CharAnim>,
}

#[derive(Deserialize, Default, Clone)]
struct CharAnim {
    #[serde(default)]
    anim: String,
    #[serde(default)]
    loop_name: String,
    #[serde(default)]
    loop_offsets: Vec<f32>,
    #[serde(default)]
    idle_name: String,
    #[serde(default)]
    idle_offsets: Vec<f32>,
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, Copy, PartialEq)]
enum Pos {
    Left,
    Center,
    Right,
}

struct Portrait {
    name: String,
    sprite: Option<Actor>,
    pos: Pos,
    starting: f32,
    anims: HashMap<String, CharAnim>,
}

impl Portrait {
    /// `DialogueCharacter.playAnim(name, playIdle)`.
    fn play(&mut self, name: &str, mut idle: bool) {
        let Some(s) = self.sprite.as_mut() else { return };
        let mut anim = name.to_owned();
        if !self.anims.contains_key(&anim) {
            let mut names: Vec<&String> = self.anims.keys().collect();
            names.sort();
            if !names.is_empty() {
                anim = names[(crate::menus::random() * names.len() as f32) as usize % names.len()].clone();
            }
        }
        if let Some(a) = self.anims.get(&anim) {
            if a.loop_name.is_empty() || a.loop_name == a.idle_name {
                idle = true;
            }
        }
        let key = if idle { format!("{anim}{IDLE}") } else { anim.clone() };
        s.play(&key, false, false);
        s.offset = Some(match self.anims.get(&anim) {
            Some(a) => {
                let o = if idle { &a.idle_offsets } else { &a.loop_offsets };
                [o.first().copied().unwrap_or(0.0), o.get(1).copied().unwrap_or(0.0)]
            }
            None => [0.0, 0.0],
        });
    }

    /// `animationIsLoop()`: the talking animation, not the idle.
    fn talking(&self) -> bool {
        self.sprite.as_ref().is_some_and(|s| !s.current().is_empty() && !s.current().ends_with(IDLE))
    }
}

/// `TypedAlphabet`: the line, laid out like Psych's Alphabet, revealed a letter
/// every `delay` seconds.
struct Typed {
    /// (character, x, y) relative to the text's position.
    glyphs: Vec<(char, f32, f32)>,
    rows: usize,
    shown: usize,
    t: f64,
    delay: f64,
    sound: Option<Arc<Pcm>>,
    y: f32,
}

impl Typed {
    fn finished(&self) -> bool {
        self.shown >= self.glyphs.len()
    }
}

struct Music {
    track: Arc<Track>,
    /// (from, to, duration, elapsed)
    fade: Option<(f32, f32, f64, f64)>,
    pos: f64,
    paused: bool,
}

pub struct PsychDialogue {
    lines: Vec<LineData>,
    chars: Vec<Portrait>,
    /// Psych's `speech_bubble` atlas, if the mod has it.
    bubble: Option<Actor>,
    box_anim: String,
    box_flip: bool,
    box_visible: bool,
    /// The drawn stand-in's open amount (0..1) when there's no atlas.
    box_open: f32,
    /// Closing: the opening animation played backwards; the box is gone at frame 0.
    box_closing: Option<f32>,
    box_gone: bool,
    bg_alpha: f32,
    bg_gone: bool,
    text: Option<Typed>,
    current: usize,
    last_char: Option<usize>,
    last_box: String,
    ended: bool,
    ignore_frame: bool,
    music: Option<Music>,
    close_sound: Option<Arc<Pcm>>,
    default_sound: Option<Arc<Pcm>>,
    sounds: HashMap<String, Option<Arc<Pcm>>>,
    font: Option<Font>,
    cam: GameCamera,
    /// Psych's `endingSong`: `endSong()` after, not `startCountdown()`.
    pub ending: bool,
    /// Done: PlayState drops it and starts the countdown (or ends the song).
    pub finished: bool,
    /// No typing sounds (the dialogue editor's still preview).
    pub silent: bool,
}

fn exists(p: &std::path::Path) -> bool {
    funkin_core::vfs::exists(p)
}

/// `Paths.sound(key)` / `Paths.music(key)`: the mod's, then shared, then Psych's.
fn audio_path(assets: &Assets, kind: &str, key: &str) -> Option<PathBuf> {
    let root = assets.root();
    ["", "shared", "psych"].iter().map(|l| if l.is_empty() { root.to_owned() } else { root.join(l) }.join(kind).join(format!("{key}.ogg"))).find(|p| exists(p))
}

/// A Psych image key: the mod's (or the game's), else Psych's own (`psych:` library).
fn image_spec(assets: &Assets, key: &str, ext: &str) -> Option<String> {
    if exists(&assets.level_image(key, None, ext)) {
        return Some(key.to_owned());
    }
    let psych = format!("psych:{key}");
    exists(&assets.level_image(&psych, None, ext)).then_some(psych)
}

fn load_sound(assets: &Assets, key: &str) -> Option<Arc<Pcm>> {
    let p = audio_path(assets, "sounds", key)?;
    Pcm::load_ogg(&p).map(Arc::new).map_err(|e| log::warn!("dialogue sound {key}: {e}")).ok()
}

impl PsychDialogue {
    /// `new DialogueBoxPsych(file, song)`. `json` is the dialogue file's path.
    pub fn new(gfx: &mut Gfx, assets: &Assets, scope: usize, audio: &Audio, json: &std::path::Path, song: &str, ending: bool) -> Result<Self, String> {
        let text = funkin_core::vfs::read_to_string(json).map_err(|e| format!("{}: {e}", json.display()))?;
        let file: DialogueFile = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {e}", json.display()))?;
        let lines: Vec<LineData> = file.dialogue.into_iter().flatten().collect();
        if lines.is_empty() {
            return Err(format!("{}: no dialogue lines", json.display()));
        }
        let mut music = None;
        if !song.is_empty() {
            match audio_path(assets, "music", song).map(|p| Pcm::load_ogg(&p)) {
                Some(Ok(pcm)) => {
                    // `playMusic(song, 0)` then `fadeIn(2, 0, 1)`.
                    let track = Track::new(pcm);
                    track.set_volume(0.0);
                    audio.set_overlay(Some((track.clone(), 0.0)));
                    music = Some(Music { track, fade: Some((0.0, 1.0, 2.0, 0.0)), pos: 0.0, paused: false });
                }
                Some(Err(e)) => log::warn!("dialogue music {song}: {e}"),
                None => log::warn!("dialogue music {song} not found"),
            }
        }
        let mut d = Self {
            lines,
            chars: vec![],
            bubble: None,
            box_anim: "normal".into(),
            box_flip: false,
            box_visible: false,
            box_open: 0.0,
            box_closing: None,
            box_gone: false,
            bg_alpha: 0.0,
            bg_gone: false,
            text: None,
            current: 0,
            last_char: None,
            last_box: String::new(),
            ended: false,
            ignore_frame: true,
            music,
            close_sound: load_sound(assets, "dialogueClose"),
            default_sound: load_sound(assets, "dialogue"),
            sounds: HashMap::new(),
            font: assets.font(gfx, "default", false).map_err(|e| log::warn!("dialogue font: {e}")).ok(),
            cam: GameCamera::new(1.0, VIEW_W as f64, VIEW_H as f64),
            ending,
            finished: false,
            silent: false,
        };
        gfx.with_scope(scope, |g| {
            d.spawn_characters(g, assets);
            d.bubble = Self::load_bubble(g, assets);
        });
        d.start_next(assets);
        Ok(d)
    }

    fn load_bubble(gfx: &mut Gfx, assets: &Assets) -> Option<Actor> {
        let spec = image_spec(assets, "speech_bubble", "xml")?;
        let mut b = Actor::animated(gfx, assets, "speech_bubble", "sparrow", &spec, None, &[], true).map_err(|e| log::warn!("speech_bubble: {e}")).ok()?;
        for (name, prefix, looped) in [
            ("normal", "speech bubble normal", true),
            ("normalOpen", "Speech Bubble Normal Open", false),
            ("angry", "AHH speech bubble", true),
            ("angryOpen", "speech bubble loud open", false),
            ("center-normal", "speech bubble middle", true),
            ("center-normalOpen", "Speech Bubble Middle Open", false),
            ("center-angry", "AHH Speech Bubble middle", true),
            ("center-angryOpen", "speech bubble Middle loud open", false),
        ] {
            b.add_sparrow_anim(name, prefix, &[], 24.0, looped, false);
        }
        b.scroll = [0.0, 0.0];
        b.should_bop = false;
        b.x = 70.0;
        b.y = 370.0;
        b.play("normal", true, false);
        // `setGraphicSize(width * 0.9)` + `updateHitbox()`: the width is still
        // the sheet's first frame's, a bigger one than the bubble's.
        b.update_hitbox();
        let k = match (b.sheet_width(), b.frame_size()[0]) {
            (Some(w), now) if now > 0.0 => (w * 0.9).floor() / now,
            _ => 0.9,
        };
        b.scale = [k, k];
        Some(b)
    }

    /// `spawnCharacters`: every portrait the dialogue uses, off to its side.
    fn spawn_characters(&mut self, gfx: &mut Gfx, assets: &Assets) {
        let mut names: Vec<String> = vec![];
        for l in &self.lines {
            let n = l.portrait.clone().unwrap_or_default();
            if !names.contains(&n) {
                names.push(n);
            }
        }
        for name in names {
            // `images/dialogue/<name>.json`, else Psych's default portrait (bf).
            let read = |key: &str| -> Option<(CharFile, String)> {
                let spec = image_spec(assets, &format!("dialogue/{key}"), "json")?;
                let path = assets.level_image(&spec, None, "json");
                let data: CharFile = serde_json::from_str(funkin_core::vfs::read_to_string(&path).ok()?.trim_start_matches('\u{feff}')).ok()?;
                let lib = if spec.starts_with("psych:") { "psych:" } else { "" };
                Some((data, lib.to_owned()))
            };
            let (data, lib) = read(&name).or_else(|| {
                log::warn!("dialogue portrait {name}: no images/dialogue/{name}.json");
                read("bf")
            }).unwrap_or_else(|| (CharFile { image: name.clone(), scale: 1.0, ..Default::default() }, String::new()));
            let pos = match data.dialogue_pos.as_str() {
                "center" => Pos::Center,
                "right" => Pos::Right,
                _ => Pos::Left,
            };
            let spec = format!("{lib}dialogue/{}", data.image);
            let mut sprite = Actor::animated(gfx, assets, &name, "sparrow", &spec, None, &[], !data.no_antialiasing).map_err(|e| log::warn!("dialogue portrait {name}: {e}")).ok();
            let mut anims = HashMap::new();
            let (mut x, mut y) = (LEFT_CHAR_X, DEFAULT_CHAR_Y);
            let p = [data.position.first().copied().unwrap_or(0.0), data.position.get(1).copied().unwrap_or(0.0)];
            let mut starting = x + p[0];
            if let Some(s) = sprite.as_mut() {
                for a in &data.animations {
                    s.add_sparrow_anim(&a.anim, &a.loop_name, &[], 24.0, false, false);
                    s.add_sparrow_anim(&format!("{}{IDLE}", a.anim), &a.idle_name, &[], 24.0, true, false);
                    anims.insert(a.anim.clone(), a.clone());
                }
                if let Some(first) = data.animations.first() {
                    s.play(&format!("{}{IDLE}", first.anim), true, false);
                }
                s.scroll = [0.0, 0.0];
                s.should_bop = false;
                s.alpha = 0.00001;
                s.x = x + OFFSET_POS;
                s.y = y;
                // `setGraphicSize(width * 0.7 * scale)` + `updateHitbox()`.
                s.update_hitbox();
                let k = CHAR_SCALE * data.scale;
                s.scale = [k, k];
                let [w, _] = s.size();
                let mut save_y = false;
                match pos {
                    Pos::Center => {
                        s.x = VIEW_W / 2.0 - w / 2.0;
                        y = s.y;
                        s.y = VIEW_H + 50.0;
                        save_y = true;
                    }
                    Pos::Right => {
                        x = VIEW_W - w + RIGHT_CHAR_X;
                        s.x = x - OFFSET_POS;
                    }
                    Pos::Left => {}
                }
                x += p[0];
                y += p[1];
                s.x += p[0];
                s.y += p[1];
                starting = if save_y { y } else { x };
            }
            self.chars.push(Portrait { name, sprite: sprite.take(), pos, starting, anims });
        }
    }

    fn sound(&mut self, assets: &Assets, key: &str) -> Option<Arc<Pcm>> {
        if key.trim().is_empty() || key == "dialogue" {
            return self.default_sound.clone();
        }
        self.sounds.entry(key.to_owned()).or_insert_with(|| load_sound(assets, key)).clone()
    }

    /// Alphabet's layout of `text` at `scale`.
    fn layout(&self, text: &str) -> (Vec<(char, f32, f32)>, usize) {
        let text = text.replace("\\n", "\n");
        let mut out = vec![];
        let (mut x, mut row, mut spaces) = (0.0f32, 0usize, 0usize);
        for c in text.chars() {
            if c == '\n' {
                x = 0.0;
                row += 1;
                spaces = 0;
                continue;
            }
            if c == ' ' {
                spaces += 1;
                continue;
            }
            // Psych leaves out a character it has no letter for (a curly quote, "…").
            if !c.is_ascii() && self.font.as_ref().is_some_and(|f| !f.has(c)) {
                continue;
            }
            if spaces > 0 {
                x += SPACE_W * spaces as f32 * TEXT_SCALE;
                if x >= VIEW_W * 0.65 {
                    x = 0.0;
                    row += 1;
                }
            }
            spaces = 0;
            let w = self.font.as_ref().map_or(SPACE_W, |f| f.glyph_width(c));
            out.push((c, x, row as f32 * Y_PER_ROW * TEXT_SCALE));
            x += (w + 2.0) * TEXT_SCALE;
        }
        (out, row + 1)
    }

    /// `updateBoxOffsets`.
    fn box_offsets(&mut self) {
        let Some(b) = self.bubble.as_mut() else { return };
        b.update_hitbox();
        let name = b.current().to_owned();
        let mut o = if name.starts_with("angry") {
            [50.0, 65.0]
        } else if name.starts_with("center-angry") {
            [50.0, 30.0]
        } else {
            [10.0, 0.0]
        };
        if !b.flip_x {
            o[1] += 10.0;
        }
        b.offset = Some(o);
    }

    fn play_box(&mut self, name: &str) {
        self.box_anim = name.to_owned();
        if let Some(b) = self.bubble.as_mut() {
            b.flip_x = self.box_flip;
            b.frame_override = None;
            b.play(name, true, false);
        } else if name.ends_with("Open") {
            self.box_open = 0.0;
        }
        self.box_offsets();
    }

    /// `startNextDialog`.
    fn start_next(&mut self, assets: &Assets) {
        let Some(line) = self.lines.get(self.current).cloned() else { return };
        let text = line.text.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| " ".into());
        let box_state = line.box_state.clone().unwrap_or_else(|| "normal".into());
        let speed = line.speed.filter(|s| !s.is_nan()).unwrap_or(0.05);
        let box_type = if BOX_TYPES.contains(&box_state.as_str()) { box_state } else { BOX_TYPES[0].to_owned() };
        let portrait = line.portrait.clone().unwrap_or_default();
        let ch = self.chars.iter().position(|c| c.name == portrait).unwrap_or(0);
        self.box_visible = true;
        let pos = self.chars.get(ch).map_or(Pos::Left, |c| c.pos);
        let center = if pos == Pos::Center { "center-" } else { "" };
        if Some(ch) != self.last_char {
            self.box_flip = pos == Pos::Left;
            self.play_box(&format!("{center}{box_type}Open"));
        } else if box_type != self.last_box {
            self.play_box(&format!("{center}{box_type}"));
        }
        self.last_char = Some(ch);
        self.last_box = box_type;

        let sound = self.sound(assets, line.sound.as_deref().unwrap_or(""));
        let (glyphs, rows) = self.layout(&text);
        let y = if rows > 2 { DEFAULT_TEXT_Y - LONG_TEXT_ADD } else { DEFAULT_TEXT_Y };
        self.text = Some(Typed { glyphs, rows, shown: 0, t: 0.0, delay: speed, sound, y });
        let done = self.text.as_ref().is_some_and(|t| t.finished());
        if let Some(c) = self.chars.get_mut(ch) {
            c.play(line.expression.as_deref().unwrap_or(""), done);
            // Faster text talks faster: 24 fps at the default speed, 12 to 48.
            let rate = (24.0 - ((speed - 0.05) / 5.0) * 480.0).clamp(12.0, 48.0) as f32;
            if let Some(s) = c.sprite.as_mut() {
                s.set_frame_rate(rate);
            }
        }
        self.current += 1;
    }

    /// How many lines have been shown.
    pub fn shown(&self) -> usize {
        self.current
    }

    pub fn is_ending(&self) -> bool {
        self.ended
    }

    /// The accept key.
    pub fn accept(&mut self, audio: &Audio, assets: &Assets) {
        if self.ended || self.ignore_frame {
            return;
        }
        let typing = self.text.as_ref().is_some_and(|t| !t.finished());
        if typing {
            // `finishText()`.
            if let Some(t) = self.text.as_mut() {
                t.shown = t.glyphs.len();
            }
        } else if self.current >= self.lines.len() {
            self.close();
        } else {
            self.start_next(assets);
        }
        if let Some(s) = &self.close_sound {
            audio.play_sfx(s.clone(), 1.0);
        }
    }

    /// "Skip Dialogue": straight to the closing (Psych's back key).
    pub fn skip(&mut self, audio: &Audio) {
        if !self.ended {
            self.close();
            if let Some(s) = &self.close_sound {
                audio.play_sfx(s.clone(), 1.0);
            }
        }
    }

    /// "Restart Dialogue": from the first line.
    pub fn restart(&mut self, assets: &Assets) {
        if self.ended {
            return;
        }
        self.current = 0;
        self.last_char = None;
        self.last_box.clear();
        self.start_next(assets);
    }

    fn close(&mut self) {
        self.ended = true;
        let base = self.box_anim.trim_end_matches("Open").to_owned();
        self.box_anim = format!("{base}Open");
        if let Some(b) = self.bubble.as_mut() {
            b.play(&self.box_anim.clone(), true, false);
            let last = b.frame_count().saturating_sub(1);
            b.frame_override = Some(last);
            self.box_closing = Some(last as f32);
        } else {
            self.box_closing = Some(self.box_open * 4.0);
        }
        self.box_offsets();
        self.text = None;
        if let Some(m) = self.music.as_mut() {
            // `fadeOut(1, 0)` then stop.
            let v = m.track.volume();
            m.fade = Some((v, 0.0, 1.0, 0.0));
        }
    }

    pub fn pause(&mut self, audio: &Audio, paused: bool) {
        if let Some(m) = self.music.as_mut() {
            if m.paused != paused {
                m.paused = paused;
                audio.set_overlay(if paused { None } else { Some((m.track.clone(), m.pos)) });
            }
        }
    }

    pub fn update(&mut self, dt: f64, audio: &Audio) {
        let e = dt as f32;
        if let Some(m) = self.music.as_mut() {
            if !m.paused {
                m.pos += dt * m.track.pcm.rate as f64;
                if m.pos as usize >= m.track.pcm.frames() {
                    m.pos = 0.0;
                }
                if let Some((from, to, dur, t)) = &mut m.fade {
                    *t += dt;
                    let k = (*t / *dur).min(1.0) as f32;
                    m.track.set_volume(*from + (*to - *from) * k);
                    if k >= 1.0 {
                        let stop = *to <= 0.0;
                        m.fade = None;
                        if stop {
                            audio.set_overlay(None);
                            self.music = None;
                        }
                    }
                }
            }
        }
        for c in &mut self.chars {
            if let Some(s) = c.sprite.as_mut() {
                s.update(e);
            }
        }
        if let Some(b) = self.bubble.as_mut() {
            b.update(e);
        }
        if self.ignore_frame {
            self.ignore_frame = false;
            return;
        }
        if !self.ended {
            self.bg_alpha = (self.bg_alpha + 0.5 * e).min(0.5);
            // Typing, a sound per letter.
            if let Some(t) = self.text.as_mut() {
                if !t.finished() {
                    if t.delay <= 0.0 {
                        t.shown = t.glyphs.len();
                    } else {
                        t.t += dt;
                        while t.t >= t.delay && !t.finished() {
                            t.t -= t.delay;
                            t.shown += 1;
                            if let Some(s) = t.sound.as_ref().filter(|_| !self.silent) {
                                audio.play_sfx(s.clone(), 1.0);
                            }
                        }
                    }
                }
            }
            let done = self.text.as_ref().map_or(true, |t| t.finished());
            if let Some(c) = self.last_char.and_then(|i| self.chars.get_mut(i)) {
                let finished = c.sprite.as_ref().is_some_and(|s| s.finished());
                if done {
                    // Done talking: to the expression's idle.
                    if c.talking() && finished {
                        let name = c.sprite.as_ref().map(|s| s.current().to_owned()).unwrap_or_default();
                        c.play(&name, true);
                    }
                } else if finished {
                    if let Some(s) = c.sprite.as_mut() {
                        let name = s.current().to_owned();
                        s.play(&name, true, false);
                    }
                }
            }
            // The opening animation done: to the bubble's idle.
            if let Some(b) = self.bubble.as_ref() {
                if b.finished() && self.box_anim.ends_with("Open") {
                    let idle = self.box_anim.trim_end_matches("Open").to_owned();
                    self.play_box(&idle);
                }
            } else {
                self.box_open = (self.box_open + e * 5.0).min(1.0);
            }
            // The speaker slides in, the others out.
            let last = self.last_char;
            for (i, c) in self.chars.iter_mut().enumerate() {
                let Some(s) = c.sprite.as_mut() else { continue };
                if Some(i) != last {
                    match c.pos {
                        Pos::Left => s.x = (s.x - SCROLL_SPEED * e).max(c.starting + OFFSET_POS),
                        Pos::Center => s.y = (s.y + SCROLL_SPEED * e).min(c.starting + VIEW_H),
                        Pos::Right => s.x = (s.x + SCROLL_SPEED * e).min(c.starting - OFFSET_POS),
                    }
                    s.alpha = (s.alpha - 3.0 * e).max(0.00001);
                } else {
                    match c.pos {
                        Pos::Left => s.x = (s.x + SCROLL_SPEED * e).min(c.starting),
                        Pos::Center => s.y = (s.y - SCROLL_SPEED * e).max(c.starting),
                        Pos::Right => s.x = (s.x - SCROLL_SPEED * e).max(c.starting),
                    }
                    s.alpha = (s.alpha + 3.0 * e).min(1.0);
                }
            }
        } else {
            // Closing: the bubble shuts, the white fades, the portraits slide off.
            if let Some(f) = self.box_closing.as_mut() {
                *f -= 24.0 * e;
                if let Some(b) = self.bubble.as_mut() {
                    b.frame_override = Some(f.max(0.0).ceil() as usize);
                } else {
                    self.box_open = (*f / 4.0).max(0.0);
                }
                if *f <= 0.0 {
                    self.box_closing = None;
                    self.box_gone = true;
                }
            }
            if !self.bg_gone {
                self.bg_alpha -= 0.5 * e;
                if self.bg_alpha <= 0.0 {
                    self.bg_alpha = 0.0;
                    self.bg_gone = true;
                }
            }
            for c in &mut self.chars {
                let Some(s) = c.sprite.as_mut() else { continue };
                match c.pos {
                    Pos::Left => s.x -= SCROLL_SPEED * e,
                    Pos::Center => s.y += SCROLL_SPEED * e,
                    Pos::Right => s.x += SCROLL_SPEED * e,
                }
                s.alpha -= e * 10.0;
            }
            if self.box_gone && self.bg_gone {
                self.finished = true;
            }
        }
    }

    /// A plain bubble where Psych's art isn't available: black-edged white, its
    /// tail toward the speaker, opening from the middle.
    fn draw_stand_in(&self, gfx: &mut Gfx) {
        let k = self.box_open.clamp(0.0, 1.0);
        if k <= 0.0 {
            return;
        }
        let (x0, x1, y0, y1) = (110.0, 1170.0, 435.0, 690.0);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hw, hh) = ((x1 - x0) / 2.0 * (0.6 + 0.4 * k), (y1 - y0) / 2.0 * k);
        let angry = self.box_anim.contains("angry");
        let edge = if angry { 8.0 } else { 6.0 };
        let white = gfx.white();
        let black = [0.0, 0.0, 0.0, 1.0];
        // The tail: toward the speaker's side (or straight up from the middle).
        let tx = if self.box_anim.starts_with("center") { cx } else if self.box_flip { x0 + 220.0 } else { x1 - 220.0 };
        let tail = |gfx: &mut Gfx, grow: f32, c: [f32; 4]| {
            let top = cy - hh - 70.0 * k - grow;
            let dir = if self.box_anim.starts_with("center") { 0.0 } else if self.box_flip { -1.0 } else { 1.0 };
            gfx.quad(white, [0.0, 0.0, 1.0, 1.0], [[tx - 40.0 - grow, cy - hh + 2.0], [tx + 40.0 + grow, cy - hh + 2.0], [tx + dir * 60.0 + grow * 0.5, top], [tx + dir * 60.0 - grow * 0.5, top]], c);
        };
        gfx.set_transform(Affine::IDENTITY);
        tail(gfx, edge, black);
        gfx.rect(cx - hw - edge, cy - hh - edge, 2.0 * (hw + edge), 2.0 * (hh + edge), black);
        tail(gfx, 0.0, [1.0, 1.0, 1.0, 1.0]);
        gfx.rect(cx - hw, cy - hh, 2.0 * hw, 2.0 * hh, [1.0, 1.0, 1.0, 1.0]);
    }

    pub fn draw(&self, gfx: &mut Gfx) {
        gfx.set_transform(Affine::IDENTITY);
        if !self.bg_gone && self.bg_alpha > 0.0 {
            gfx.rect(0.0, 0.0, VIEW_W, VIEW_H, [1.0, 1.0, 1.0, self.bg_alpha]);
        }
        for c in &self.chars {
            if let Some(s) = &c.sprite {
                if s.alpha > 0.0 {
                    s.draw(gfx, &self.cam);
                }
            }
        }
        if self.box_visible && !self.box_gone {
            match &self.bubble {
                Some(b) => b.draw(gfx, &self.cam),
                None => self.draw_stand_in(gfx),
            }
        }
        gfx.set_transform(Affine::IDENTITY);
        if let (Some(t), Some(f)) = (&self.text, &self.font) {
            let _ = t.rows;
            // `updateLetterOffset`: letters stand on a line 110 px down.
            let down = LETTER_LINE - f.max_height;
            for &(c, x, y) in t.glyphs.iter().take(t.shown) {
                let y = y + (down - letter_up(c)) * TEXT_SCALE;
                f.draw_glyph(gfx, c, DEFAULT_TEXT_X + x, t.y + y, TEXT_SCALE, [1.0, 1.0, 1.0, 1.0]);
            }
        }
    }
}
