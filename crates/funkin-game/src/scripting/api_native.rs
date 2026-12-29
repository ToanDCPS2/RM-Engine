//! Mixtape API names that need more than one engine value: the options, the
//! stats line's numbers, the mouse and window, pop-up screens, videos,
//! shaders, sounds, events and files. All of it is the engine's own state;
//! `api_bind` answers the simple names first and asks here for the rest.

use std::cell::RefCell;

use funkin_core::song::SongEventData;
use funkin_script::{Host, HostRef, Interp, Value};

use super::api_bind::{color_of, rm_event, K_RM_SPRITE};
use super::fdj_host::K_FLXSOUND;
use super::{arg, flx_key, int_to_color, mod_saves, song_event_data, value_to_json, Ctx, HUD_BAR, HUD_BOTPLAY, HUD_COUNTDOWN, HUD_ICON_P1, HUD_ICON_P2, HUD_SCORE, HUD_TIME_BAR, HUD_TIME_TEXT, K_CAMERA, K_HUD, K_SPRITE, K_STEXT};

/// What the app and the song's scripts tell each other: the mouse, the
/// window and the master volume.
#[derive(Default)]
pub struct AppLink {
    pub mouse: [f32; 2],
    /// Left, right, middle: held, pressed since the last update, let go since then.
    pub down: [bool; 3],
    pub just: [bool; 3],
    pub released: [bool; 3],
    /// Set by a script; the app applies them, and puts its own back after the song.
    pub mouse_visible: Option<bool>,
    pub title: Option<String>,
    /// A picture of the mod for the window's icon, by its path.
    pub icon: Option<String>,
    /// `song.playlist`: kept from song to song.
    pub playlist: Vec<String>,
    pub fullscreen: Option<bool>,
    /// `options.set`: the mod whose script it was, the option, and on or off.
    pub option_sets: Vec<(String, String, bool)>,
    /// The options each mod changed, for its own songs only.
    mod_options: std::collections::HashMap<String, std::collections::BTreeMap<String, bool>>,
    pub master: Option<f32>,
    /// What the window and the volume are now.
    pub is_fullscreen: bool,
    pub master_now: f32,
    /// Game overs on this song in a row.
    pub deaths: u32,
}

thread_local! {
    pub static APP: RefCell<AppLink> = RefCell::new(AppLink::default());
    /// The player's settings, as `options.*` reads them.
    static OPTIONS: RefCell<Option<crate::settings::Settings>> = const { RefCell::new(None) };
}

/// The player's settings changed.
pub(super) fn set_options(s: &crate::settings::Settings) {
    OPTIONS.with(|o| *o.borrow_mut() = Some(s.clone()));
}

/// The options a mod changed (saved ones included): they count in its songs only.
pub fn mod_options(owner: &str) -> std::collections::BTreeMap<String, bool> {
    APP.with(|a| {
        a.borrow_mut()
            .mod_options
            .entry(owner.to_owned())
            .or_insert_with(|| match value_to_json(&mod_saves::load(owner, "rm", "options")) {
                serde_json::Value::Object(o) => o.into_iter().filter_map(|(k, v)| Some((k, v.as_bool()?))).collect(),
                _ => Default::default(),
            })
            .clone()
    })
}

/// A mod switched an option for its songs (`None`: the player chose it again
/// themselves, so the mod's choice is dropped, from its save too).
pub fn set_mod_option(owner: &str, name: &str, on: Option<bool>) {
    let mut all = mod_options(owner);
    // Two names for one setting: the last one counts.
    let twin = match name {
        "shaders" => "low_quality",
        "low_quality" => "shaders",
        _ => "",
    };
    all.remove(twin);
    match on {
        Some(on) => {
            all.insert(name.to_owned(), on);
        }
        None => {
            all.remove(name);
            let saved = mod_saves::load(owner, "rm", "options");
            if let Value::Object(o) = &saved {
                let had = o.borrow().len();
                o.borrow_mut().retain(|(k, _)| &**k != name);
                if o.borrow().len() != had {
                    mod_saves::flush(owner, "rm", "options", &saved);
                }
            }
        }
    }
    APP.with(|a| a.borrow_mut().mod_options.insert(owner.to_owned(), all));
}

/// An option as a mod's songs have it: the mod's choice, else the player's.
pub fn option_for(owner: &str, name: &str) -> Option<bool> {
    let all = mod_options(owner);
    let twin = match name {
        "shaders" => all.get("low_quality").map(|on| !on),
        "low_quality" => all.get("shaders").map(|on| !on),
        "botplay" => Some(false),
        _ => None,
    };
    let own = || OPTIONS.with(|s| get_option(s.borrow_mut().get_or_insert_with(Default::default), name));
    all.get(name).copied().or(twin).or_else(own)
}

/// The player's choice, on the options screen, for a mod's songs. The same as
/// everywhere else: the mod just follows the player's setting again.
pub fn choose_option(owner: &str, name: &str, on: bool) {
    set_mod_option(owner, name, None);
    set_mod_option(owner, if name == "shaders" { "low_quality" } else { name }, None);
    if option_for(owner, name) != Some(on) {
        set_mod_option(owner, name, Some(on));
    }
    save_mod_options(owner);
}

/// Keep what a mod chose for its songs.
fn save_mod_options(owner: &str) {
    let all = mod_options(owner);
    let all = Value::object(all.iter().map(|(k, on)| (k.as_str(), Value::Bool(*on))).collect());
    mod_saves::flush(owner, "rm", "options", &all);
}

/// One of the options a script can change.
pub fn get_option(s: &crate::settings::Settings, name: &str) -> Option<bool> {
    Some(match name {
        "downscroll" => s.downscroll,
        "middlescroll" => s.middlescroll,
        "ghost_tapping" => s.ghost_tapping,
        "camera_zoom" => s.zoom_camera,
        "flashing" => s.flashing_lights,
        "low_quality" => s.performance_mode,
        "shaders" => !s.performance_mode,
        "smooth" => s.antialiasing,
        "no_reset" => s.no_reset,
        _ => return None,
    })
}

/// Switch one of the player's options. False if there's none a script can change by that name.
pub fn set_option(s: &mut crate::settings::Settings, name: &str, on: bool) -> bool {
    match name {
        "downscroll" => s.downscroll = on,
        "middlescroll" => s.middlescroll = on,
        "ghost_tapping" => s.ghost_tapping = on,
        "camera_zoom" => s.zoom_camera = on,
        "flashing" => s.flashing_lights = on,
        "low_quality" => s.performance_mode = on,
        "shaders" => s.performance_mode = !on,
        "smooth" => s.antialiasing = on,
        "no_reset" => s.no_reset = on,
        _ => return false,
    }
    true
}

fn button(v: &Value) -> usize {
    match v {
        Value::Null => 0,
        v => match v.to_string().as_str() {
            "right" => 1,
            "middle" => 2,
            _ => 0,
        },
    }
}

fn opt(o: &Value, k: &str) -> Value {
    o.field(k).unwrap_or(Value::Null)
}

fn or(v: Value, d: f64) -> f64 {
    if v.is_null() { d } else { v.f() }
}

/// `song.game_over_*` → the static the game over screen reads.
fn game_over_field(field: &str) -> Option<&'static str> {
    Some(match field {
        "game_over_character" => "characterName",
        "game_over_sound" => "deathSoundName",
        "game_over_music" => "loopSoundName",
        "game_over_end_sound" => "endSoundName",
        "game_over_camera" => "cameraFromFeet",
        "game_over_camera_speed" => "cameraSpeed",
        "game_over_extras" => "extras",
        _ => return None,
    })
}

fn hud_part(field: &str) -> Option<u64> {
    Some(match field {
        // The bar with its backing: hiding it hides both.
        "health_bar" => HUD_BAR as u64 | 3 << 8,
        "info" => HUD_BAR as u64 | 5 << 8,
        "icon_player" => HUD_ICON_P1 as u64,
        "icon_opponent" => HUD_ICON_P2 as u64,
        "score" => HUD_SCORE as u64,
        "time_bar" => HUD_TIME_BAR as u64,
        "time_text" => HUD_TIME_TEXT as u64,
        "botplay_text" => HUD_BOTPLAY as u64,
        _ => return None,
    })
}

pub(super) fn rgb(v: &Value, default: i64) -> [f32; 3] {
    let c = int_to_color(match v {
        Value::Null => default,
        Value::Str(s) if s.is_empty() => default,
        v => color_of(v),
    });
    [c[0], c[1], c[2]]
}

impl Ctx<'_> {
    fn stats_now(&self) -> crate::menus::options_preview::Stats {
        let t = &self.state.tallies;
        crate::menus::options_preview::Stats { score: self.state.song_score as i64, sick: t.sick, good: t.good, bad: t.bad, shit: t.shit, missed: t.missed, combo: t.combo, nps: 0, botplay: self.state.botplay }
    }

    /// The story week a song is in ("" if none).
    fn week_of_song(&self) -> String {
        let Ok(list) = funkin_core::vfs::read_dir(&self.assets.root().join("weeks")) else { return String::new() };
        for e in list {
            let p = e.path;
            if p.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let songs = funkin_core::vfs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|j| j.get("songs")?.as_array().cloned()).unwrap_or_default();
            if songs.iter().any(|s| s.as_str() == Some(&self.state.song_id)) {
                return p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            }
        }
        String::new()
    }

    pub(super) fn rm_native_get(&mut self, ns: &str, field: &str) -> Option<Value> {
        let st = &*self.state;
        Some(match (ns, field) {
            ("song", "title") => Value::str(st.chart_meta.as_ref().map_or(st.song_id.as_str(), |m| m.song_name.as_str())),
            ("song", "rate") => Value::Float(self.world.as_deref().map_or(1.0, |w| w.camera.playback_rate)),
            ("song", "started") => Value::Bool(st.countdown_started),
            ("song", "ending") => Value::Bool(st.ending),
            ("song", "game_over") => Value::Bool(st.game_over),
            ("song", "seen_cutscene") => Value::Bool(st.restart),
            ("song", "skip_countdown") => Value::Bool(st.no_countdown || st.skip_countdown),
            ("song", "can_pause") => Value::Bool(!st.no_pause),
            ("song", "can_reset") => Value::Bool(!st.no_reset),
            ("song", "difficulty_index") => Value::Int(st.chart_meta.as_ref().and_then(|m| m.play_data.difficulties.iter().position(|d| *d == st.difficulty)).unwrap_or(0) as i64),
            ("song", "week") => Value::from(self.week_of_song()),
            ("song", "has_voices") => Value::Bool(st.has_voices),
            ("song", "player_voice") => Value::Bool(!st.voices_off.unwrap_or_default()[0]),
            ("song", "opponent_voice") => Value::Bool(!st.voices_off.unwrap_or_default()[1]),
            ("song", "player_track") => Value::Host(HostRef { kind: super::api_bind::K_RM_VOICE, id: 0 }),
            ("song", "opponent_track") => Value::Host(HostRef { kind: super::api_bind::K_RM_VOICE, id: 1 }),
            // Both sides' together.
            ("song", "voices") => Value::Host(HostRef { kind: super::api_bind::K_RM_VOICE, id: 2 }),
            ("song", "playlist") => Value::array(APP.with(|a| a.borrow().playlist.iter().map(|s| Value::str(s)).collect())),
            ("song", "miss_mutes") => Value::Bool(!st.keep_voices),
            ("song", "on_start") => st.rm_on_start.clone(),
            ("song", "on_end") => st.rm_on_end.clone(),
            ("song", "voices_volume") => Value::Float(st.voices_volume.unwrap_or(1.0) as f64),
            ("song", f) => {
                let key = ("GameOverSubState".to_owned(), game_over_field(f)?.to_owned());
                st.class_statics.get(&key).cloned().unwrap_or_else(|| Value::str(""))
            }
            ("stats", "sicks") => Value::Int(st.tallies.sick as i64),
            ("stats", "goods") => Value::Int(st.tallies.good as i64),
            ("stats", "bads") => Value::Int(st.tallies.bad as i64),
            ("stats", "shits") => Value::Int(st.tallies.shit as i64),
            ("stats", "hits") => Value::Int((st.tallies.sick + st.tallies.good + st.tallies.bad + st.tallies.shit) as i64),
            ("stats", "notes") => Value::Int((st.tallies.sick + st.tallies.good + st.tallies.bad + st.tallies.shit + st.tallies.missed) as i64),
            ("stats", "accuracy") => Value::Float(self.stats_now().accuracy().unwrap_or(0.0)),
            ("stats", "fc") => Value::str(self.stats_now().fc()),
            ("stats", "deaths") => Value::Int(APP.with(|a| a.borrow().deaths) as i64),
            ("stats", "rank") => {
                // The results screen's words for the accuracy so far.
                let acc = self.stats_now().accuracy().unwrap_or(0.0);
                Value::str(match acc {
                    a if a >= 1.0 && st.tallies.missed == 0 => "Perfect",
                    a if a >= 0.9 => "Excellent",
                    a if a >= 0.8 => "Great",
                    a if a >= 0.6 => "Good",
                    _ => "Loss",
                })
            }
            ("cam", "bopping") => Value::Bool(self.world.as_deref().is_some_and(|w| w.camera.bops_started)),
            ("cam", "zoom_decay") => Value::Float(self.world.as_deref().map_or(1.0, |w| w.camera.zoom_decay)),
            ("cam", "bop_strength") => Value::Float(self.world.as_deref().map_or(1.0, |w| w.camera.bop_strength)),
            ("cam", "locked") => Value::Bool(self.world.as_deref().is_some_and(|w| w.cam_locked)),
            ("cam", "follow_x" | "follow_y") => Value::Float(self.world.as_deref().map_or(0.0, |w| w.camera.follow_point[(field == "follow_y") as usize])),
            ("cam", "background") => Value::Int(st.world_back.map_or(0xFF00_0000, |c| c.iter().fold(0xFF, |n, v| n << 8 | (v * 255.0).round() as i64))),
            ("cam", "at_x") => Value::Float(self.world.as_deref().map_or(0.0, |w| w.camera.scroll[0] + w.camera.view_w / 2.0)),
            ("cam", "at_y") => Value::Float(self.world.as_deref().map_or(0.0, |w| w.camera.scroll[1] + w.camera.view_h / 2.0)),
            ("strum", "skip_intro") => Value::Bool(st.skip_strum_intro),
            ("strum", "pixel_size") => Value::Float(if st.pixel_size > 0.0 { st.pixel_size as f64 } else { 6.0 }),
            ("strum", "coming_count") => Value::Int(st.coming.len() as i64),
            ("hud", "show_ratings") => Value::Bool(!st.hide_ratings),
            ("hud", "show_combo") => Value::Bool(!st.hide_combo),
            // None while that picture isn't up.
            ("hud", f @ ("count_ready" | "count_set" | "count_go")) => match st.countdown_picture {
                Some(i) if ["count_ready", "count_set", "count_go"][i] == f => Value::Host(HostRef { kind: K_HUD, id: HUD_COUNTDOWN as u64 }),
                _ => Value::Null,
            },
            ("hud", f) => Value::Host(HostRef { kind: K_HUD, id: hud_part(f)? }),
            ("input", "mouse_x" | "mouse_y") => Value::Float(APP.with(|a| a.borrow().mouse[(field == "mouse_y") as usize]) as f64),
            ("input", "mouse_visible") => Value::Bool(APP.with(|a| a.borrow().mouse_visible.unwrap_or(false))),
            ("sound", "music_track") => st.rm_music.clone().unwrap_or(Value::Host(HostRef { kind: K_FLXSOUND, id: 1 })),
            ("sound", "master_volume") => Value::Float(APP.with(|a| a.borrow().master.unwrap_or(a.borrow().master_now)) as f64),
            ("mod", "engine_version") => Value::str(env!("CARGO_PKG_VERSION")),
            ("mod", "id") => Value::from(mod_saves::owner()),
            ("screen", "width") => Value::Float(1280.0),
            ("screen", "height") => Value::Float(720.0),
            ("screen", "stage_moves") => Value::Bool(st.screen_moves),
            ("screen", "camera") => st.screen_cam.clone().unwrap_or(Value::Host(HostRef { kind: K_CAMERA, id: 2 })),
            ("cam", "front") => Value::Host(HostRef { kind: K_CAMERA, id: self.world.as_deref().and_then(|w| w.cam_order.last().copied()).unwrap_or(2) }),
            ("screen", "icon") => APP.with(|a| a.borrow().icon.clone()).map_or(Value::Null, Value::from),
            ("screen", "title") => Value::from(APP.with(|a| a.borrow().title.clone()).unwrap_or_else(|| "RM Engine".into())),
            ("screen", "fullscreen") => Value::Bool(APP.with(|a| a.borrow().fullscreen.unwrap_or(a.borrow().is_fullscreen))),
            ("options", f) => {
                return OPTIONS.with(|o| {
                    let o = o.borrow();
                    let d = crate::settings::Settings::default();
                    let s = o.as_ref().unwrap_or(&d);
                    Some(match f {
                        "downscroll" => Value::Bool(s.downscroll),
                        "middlescroll" => Value::Bool(s.middlescroll),
                        "framerate" => Value::Int(s.framerate as i64),
                        "ghost_tapping" => Value::Bool(s.ghost_tapping),
                        "camera_zoom" => Value::Bool(s.zoom_camera),
                        "naughty" => Value::Bool(s.naughtyness),
                        "flashing" => Value::Bool(s.flashing_lights),
                        "offset" => Value::Float(s.global_offset as f64),
                        "low_quality" => Value::Bool(s.performance_mode),
                        "shaders" => Value::Bool(!s.performance_mode),
                        "smooth" => Value::Bool(s.antialiasing),
                        "no_reset" => Value::Bool(s.no_reset),
                        // The player's own choice, whatever a script did to `stats.botplay`.
                        "botplay" => Value::Bool(self.state.botplay_own),
                        "splash_alpha" => Value::Float(if s.note_splashes { s.note_splash_opacity.clamp(0, 100) as f64 / 100.0 } else { 0.0 }),
                        _ => return None,
                    })
                })
            }
            _ => return None,
        })
    }

    pub(super) fn rm_native_set(&mut self, ns: &str, field: &str, v: &Value) -> bool {
        match (ns, field) {
            ("song", "can_pause") => self.state.no_pause = !v.truthy(),
            ("song", "can_reset") => self.state.no_reset = !v.truthy(),
            ("song", "skip_countdown") => self.state.no_countdown = v.truthy(),
            ("song", "player_voice" | "opponent_voice") => {
                self.state.voices_off.get_or_insert_default()[(field == "opponent_voice") as usize] = !v.truthy();
            }
            // Run instead of the countdown (or the end), once, until the script calls
            // `song.start()` (or `song.finish()`).
            ("song", "on_start") => self.state.rm_on_start = v.clone(),
            ("song", "on_end") => self.state.rm_on_end = v.clone(),
            ("stats", "combo") => {
                let t = &mut self.state.tallies;
                t.combo = v.i().max(0) as u32;
                t.max_combo = t.max_combo.max(t.combo);
                self.state.combo_set = Some(t.combo);
            }
            ("stats", "sicks" | "goods" | "bads" | "shits") => {
                let n = v.i().max(0) as u32;
                let t = &mut self.state.tallies;
                match field {
                    "sicks" => t.sick = n,
                    "goods" => t.good = n,
                    "bads" => t.bad = n,
                    _ => t.shit = n,
                }
                self.state.tallies_set = Some([t.sick, t.good, t.bad, t.shit]);
            }
            ("stats", "botplay") => self.state.botplay_set = Some(v.truthy()),
            ("song", "voices_volume") => self.state.voices_volume = Some(v.f().clamp(0.0, 1.0) as f32),
            ("song", "playlist") => {
                let list = match v {
                    Value::Array(l) => l.borrow().iter().map(|x| x.to_string()).collect(),
                    _ => vec![],
                };
                APP.with(|a| a.borrow_mut().playlist = list);
            }
            ("song", "miss_mutes") => self.state.keep_voices = !v.truthy(),
            ("song", f) => {
                let Some(name) = game_over_field(f) else { return false };
                // Another character is looked at where its own file says.
                if f == "game_over_character" && self.state.class_statics.get(&("GameOverSubState".into(), name.into())).is_some_and(|c| c.to_string() != v.to_string()) {
                    self.state.class_statics.remove(&("GameOverSubState".into(), "cameraFromFeet".into()));
                }
                self.state.class_statics.insert(("GameOverSubState".into(), name.into()), if f.starts_with("game_over_camera") || f == "game_over_extras" { v.clone() } else { Value::from(v.to_string()) });
            }
            ("cam", "bopping" | "zoom_decay" | "bop_strength" | "locked" | "follow_x" | "follow_y" | "at_x" | "at_y") => {
                let Some(w) = self.world.as_deref_mut() else { return true };
                match field {
                    "bopping" => w.camera.bops_started = v.truthy(),
                    "bop_strength" => w.camera.bop_strength = v.f(),
                    "zoom_decay" => w.camera.zoom_decay = v.f(),
                    "locked" => w.cam_locked = v.truthy(),
                    "follow_x" => w.camera.follow_point[0] = v.f(),
                    "at_x" => w.camera.scroll[0] = v.f() - w.camera.view_w / 2.0,
                    "at_y" => w.camera.scroll[1] = v.f() - w.camera.view_h / 2.0,
                    _ => w.camera.follow_point[1] = v.f(),
                }
            }
            ("hud", "show_ratings") => self.state.hide_ratings = !v.truthy(),
            ("hud", "show_combo") => self.state.hide_combo = !v.truthy(),
            ("cam", "background") => self.state.world_back = (!v.is_null()).then(|| rgb(v, 0)),
            ("strum", "skip_intro") => self.state.skip_strum_intro = v.truthy(),
            ("strum", "pixel_size") => {
                let st = &mut self.state;
                let k = v.f() as f32 / if st.pixel_size > 0.0 { st.pixel_size } else { 6.0 };
                st.pixel_size = v.f() as f32;
                // What scripts read before the arrows are made.
                if st.pixel_notes && k > 0.0 {
                    for s in &mut st.strum {
                        s.skin_scale = s.skin_scale.map(|v| v * k);
                        for r in &mut s.receptors {
                            (r[2], r[3]) = (r[2] * k, r[3] * k);
                        }
                    }
                }
            }
            ("input", "mouse_visible") => APP.with(|a| a.borrow_mut().mouse_visible = Some(v.truthy())),
            ("sound", "master_volume") => {
                let m = v.f().clamp(0.0, 1.0) as f32;
                self.audio.set_master(m);
                APP.with(|a| a.borrow_mut().master = Some(m));
            }
            ("screen", "stage_moves") => self.state.screen_moves = v.truthy(),
            ("screen", "camera") => {
                self.state.screen_cam = match v {
                    Value::Host(h) if h.kind == super::api_bind::K_RM_CAM => Some(Self::rm_cam_ref(h.id)),
                    Value::Host(h) if h.kind == K_CAMERA => Some(v.clone()),
                    _ => None,
                };
            }
            ("screen", "icon") => APP.with(|a| a.borrow_mut().icon = Some(v.to_string())),
            ("screen", "title") => APP.with(|a| a.borrow_mut().title = Some(v.to_string())),
            ("screen", "fullscreen") => APP.with(|a| a.borrow_mut().fullscreen = Some(v.truthy())),
            _ => return false,
        }
        true
    }

    pub(super) fn rm_native_call(&mut self, interp: &mut Interp, ns: &str, method: &str, a: &[Value]) -> Result<Option<Value>, String> {
        let (a0, o) = (arg(a, 0), arg(a, 1));
        Ok(Some(match (ns, method) {
            ("video", "play") => {
                // `then: false`: the script says itself what comes after it.
                let kind = if matches!(opt(&o, "then"), Value::Bool(false)) {
                    "MIDSONG"
                } else if self.state.ending {
                    "ENDING"
                } else if self.state.song_pos > 0.0 {
                    "MIDSONG"
                } else {
                    "STARTING"
                };
                self.class_call(interp, "VideoCutscene", "play", vec![Value::from(a0.to_string()), Value::str(kind)])?;
                let done = opt(&o, "done");
                if !done.is_null() {
                    self.state.video_signals[4].push((done, true));
                }
                Value::Null
            }
            // The next time a cutscene video starts showing, or ends.
            ("video", "on_start" | "on_end") => {
                self.state.video_signals[if method == "on_start" { 0 } else { 4 }].push((a0, true));
                Value::Null
            }
            ("video", "sprite") => return self.video_sprite(interp, &a0.to_string(), &o).map(Some),
            ("options", "set") => {
                let (name, on) = (a0.to_string(), o.truthy());
                let known = OPTIONS.with(|s| set_option(s.borrow_mut().get_or_insert_with(Default::default), &name, on));
                if name == "botplay" {
                    self.state.botplay_own = on;
                } else if !known {
                    return Err(format!("options.set: no option called \"{name}\" to switch"));
                }
                let owner = mod_saves::owner();
                set_mod_option(&owner, &name, Some(on));
                APP.with(|a| a.borrow_mut().option_sets.push((owner, name, on)));
                Value::Null
            }
            ("options", "save") => {
                save_mod_options(&mod_saves::owner());
                Value::Null
            }
            ("sprite", "checkbox") => return self.checkbox(interp, &a0).map(Some),
            ("shader", "load") => {
                let name = a0.to_string();
                match self.text_asset(&format!("shaders/{name}.frag")) {
                    Some(src) => self.make_shader(crate::shaders::Class::Runtime, Some(src)),
                    None => {
                        interp.warn_once(format!("shader.load: no shaders/{name}.frag"));
                        Value::Null
                    }
                }
            }
            ("screen", "open") => {
                if self.state.rm_screen.is_none() {
                    let name = a0.to_string();
                    self.state.rm_screen = Some(name.clone());
                    self.state.screen_new = true;
                    self.state.screen_pauses = opt(&o, "pause").truthy();
                    self.state.screen_moves = false;
                    self.state.screen_items.clear();
                    self.state.screen_cam = None;
                    if self.state.screen_pauses {
                        // What was running stands still with the song.
                        for t in self.state.tweens.iter_mut().filter(|t| !t.paused) {
                            t.paused = true;
                            self.state.screen_held.push(t.id);
                        }
                        for t in &mut self.state.timers {
                            t.held = true;
                        }
                    }
                    self.rm_raise(interp, "screen_open", vec![("name", Value::from(name))]);
                }
                Value::Null
            }
            ("screen", "close") => match self.state.rm_screen.take() {
                Some(name) => {
                    self.state.screen_pauses = false;
                    let held = std::mem::take(&mut self.state.screen_held);
                    for t in self.state.tweens.iter_mut().filter(|t| held.contains(&t.id)) {
                        t.paused = false;
                    }
                    for t in &mut self.state.timers {
                        t.held = false;
                    }
                    self.rm_raise(interp, "screen_close", vec![("name", Value::from(name))]);
                    // What was on it goes with it.
                    for v in std::mem::take(&mut self.state.screen_items) {
                        self.add_obj(&v, false);
                    }
                    Value::Bool(true)
                }
                None => Value::Bool(false),
            },
            ("screen", "add") => {
                // On its own camera, or the one over everything else.
                let top = self.state.screen_cam.clone().unwrap_or(Value::Host(HostRef { kind: K_CAMERA, id: 2 }));
                self.state.screen_items.push(a0.clone());
                match &a0 {
                    Value::Host(h) if matches!(h.kind, super::K_GROUP | super::api_base::K_RM_GROUP) => {
                        interp.set(self, &Value::Host(HostRef { kind: super::api_base::K_RM_GROUP, id: h.id }), "camera", top)?;
                    }
                    Value::Host(h) if h.kind == K_SPRITE => {
                        self.sprite_set(h.id, "cameras", &top);
                        // In front of all there is on that camera so far.
                        if let Some(w) = self.world.as_deref_mut() {
                            let z = w.layer_z(true);
                            if let Some(p) = w.props.get_mut(h.id as usize) {
                                p.z_index = z;
                            }
                        }
                    }
                    Value::Host(h) if h.kind == K_STEXT => self.text_set(h.id, "cameras", &top),
                    _ => {}
                }
                self.add_obj(&a0, true);
                Value::Null
            }
            ("events", "trigger") => {
                self.trigger_event(interp, &a0.to_string(), &o);
                Value::Null
            }
            // The game's own kind of conversation, or a Psych dialogue file.
            ("dialogue", "start") if funkin_core::vfs::exists(&self.assets.data_dir().join("dialogue").join("conversations").join(format!("{a0}.json"))) => {
                crate::dialogue::start(interp, self, &a0.to_string());
                Value::Null
            }
            ("dialogue", "start") => {
                let music = opt(&o, "music");
                let ending = self.state.ending;
                self.start_psych_dialogue(&a0.to_string(), &if music.is_null() { String::new() } else { music.to_string() }, ending);
                Value::Null
            }
            ("file", "exists") => Value::Bool(self.asset_exists(&a0.to_string())),
            ("file", "read") => self.text_asset(&a0.to_string()).map_or(Value::Null, Value::from),
            ("file", "list") => {
                let mut names: Vec<String> = funkin_core::vfs::read_dir(&self.assets.file(&a0.to_string())).map(|l| l.into_iter().map(|e| e.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect()).unwrap_or_default();
                names.sort();
                Value::array(names.into_iter().map(Value::from).collect())
            }
            ("mod", "setting") => {
                crate::mod_options::setting(&a0.to_string()).unwrap_or_else(|| {
                    interp.warn_once(format!("mod.setting: no setting \"{a0}\""));
                    Value::Null
                })
            }
            // `load` keeps it quiet until its `play()`.
            ("sound", "play" | "load") => {
                let done = opt(&o, "done");
                if a0.is_null() {
                    return self.construct(interp, "FlxSound", vec![]).map(Some);
                }
                let path = self.sound_path(interp, a0)?;
                self.class_call(interp, "FunkinSound", "load", vec![path, Value::Float(or(opt(&o, "volume"), 1.0)), Value::Bool(opt(&o, "loop").truthy()), Value::Bool(false), Value::Bool(method == "play"), Value::Bool(false), done])?.unwrap_or(Value::Null)
            }
            ("sound", "music") => {
                if let Some(old) = self.state.rm_music.take() {
                    let _ = interp.call_method(self, &old, "stop", vec![]);
                }
                let looped = !matches!(opt(&o, "loop"), Value::Bool(false));
                let s = self.class_call(interp, "FunkinSound", "load", vec![Value::from(format!("@music/{a0}")), Value::Float(or(opt(&o, "volume"), 1.0)), Value::Bool(looped), Value::Bool(false), Value::Bool(true)])?.unwrap_or(Value::Null);
                self.state.rm_music = Some(s.clone());
                s
            }
            ("input", "key_released") => {
                let k = flx_key(&a0);
                if k.is_none() {
                    interp.warn_once(format!("input.key_released: no key called \"{a0}\""));
                }
                Value::Bool(k.is_some_and(|k| self.state.keys_released.contains(&k)))
            }
            ("input", "mouse" | "mouse_just" | "mouse_released") => {
                let b = button(&a0);
                Value::Bool(APP.with(|l| {
                    let l = l.borrow();
                    match method {
                        "mouse" => l.down[b],
                        "mouse_just" => l.just[b],
                        _ => l.released[b],
                    }
                }))
            }
            ("hud", "reset_health_colors") => {
                self.state.hud_bar_tint = None;
                self.state.hud_bar_colors = None;
                Value::Null
            }
            ("text", "letters") => return self.menu_letters(interp, &a0.to_string(), &o).map(Some),
            ("song", "section_notes") => {
                // Sections are 4 beats; the tempo changes are in the conductor.
                let i = a0.i();
                let mut c = funkin_core::conductor::Conductor::new();
                match self.state.chart_meta.as_ref().filter(|m| !m.time_changes.is_empty()) {
                    Some(m) => c.map_time_changes(&m.time_changes),
                    None => c.force_bpm(Some(self.state.bpm.max(1.0))),
                }
                Value::Int(self.state.chart_notes.iter().filter(|n| (c.time_in_steps(n.time + 1.0) / 16.0).floor() as i64 == i).count() as i64)
            }
            ("strum", "clear") => {
                self.state.clear_notes = true;
                Value::Null
            }
            ("hud", "health_colors") => {
                self.state.hud_bar_tint = None;
                // A list is a fade from the first colour down to the last.
                let ends = |v: &Value| match v {
                    Value::Array(l) => (l.borrow().first().cloned().unwrap_or(Value::Null), l.borrow().last().cloned().filter(|_| l.borrow().len() > 1)),
                    v => (v.clone(), None),
                };
                let ((l, l2), (r, r2)) = (ends(&a0), ends(&o));
                self.state.hud_bar_colors = Some((rgb(&l, 0xFFFF_0000), rgb(&r, 0xFF66_FF33)));
                self.state.hud_bar_low = [l2.map(|c| rgb(&c, 0)), r2.map(|c| rgb(&c, 0))];
                Value::Null
            }
            ("hud", "time_colors") => {
                self.state.hud_time_colors = Some((rgb(&a0, 0xFFFF_FFFF), rgb(&o, 0xFF00_0000)));
                Value::Null
            }
            ("song", "quit") => {
                self.state.quit_song = true;
                Value::Null
            }
            ("cam", "add") => {
                let (above, below) = (self.rm_target_more(interp, &opt(&a0, "above")), self.rm_target_more(interp, &opt(&a0, "below")));
                let size = ["width", "height", "zoom"].map(|k| opt(&a0, k));
                let place = ["x", "y"].map(|k| opt(&a0, k));
                let mut args = place.to_vec();
                args.extend(size);
                let c = self.construct(interp, "FlxCamera", args)?;
                if let Some(w) = self.world.as_deref_mut() {
                    if let Some(c) = w.extra_cams.last_mut() {
                        c.pos = place.map(|v| v.f());
                    }
                }
                if let (Value::Host(h), Some(w)) = (&c, self.world.as_deref_mut()) {
                    let at = |v: &Value| match v {
                        Value::Host(o) if o.kind == K_CAMERA => w.cam_order.iter().position(|&c| c == o.id),
                        _ => None,
                    };
                    // With neither, on top of everything.
                    let i = at(&above).map(|i| i + 1).or_else(|| at(&below)).unwrap_or(w.cam_order.len());
                    w.cam_order.insert(i, h.id);
                }
                c
            }
            // Put a camera just over or under another in the drawing order.
            ("cam", "move") => {
                let (above, below) = (self.rm_target_more(interp, &opt(&o, "above")), self.rm_target_more(interp, &opt(&o, "below")));
                if let (Value::Host(h), Some(w)) = (&a0, self.world.as_deref_mut()) {
                    w.cam_order.retain(|c| *c != h.id);
                    let at = |v: &Value| match v {
                        Value::Host(o) if o.kind == K_CAMERA => w.cam_order.iter().position(|&c| c == o.id),
                        _ => None,
                    };
                    let i = at(&above).map(|i| i + 1).or_else(|| at(&below)).unwrap_or(w.cam_order.len());
                    w.cam_order.insert(i, h.id);
                }
                Value::Null
            }
            ("cam", "snap") => {
                if let Some(w) = self.world.as_deref_mut() {
                    w.camera.snap();
                }
                Value::Null
            }
            ("song", "restart") => {
                self.state.restart_song = true;
                Value::Null
            }
            // A note of the script's own; `strum.add` puts it in the song.
            ("strum", "new_note") => {
                let f = |k: &str| opt(&o, k);
                self.state.made_notes.push(super::MadeNote {
                    time_ms: a0.f() * 1000.0,
                    lane: arg(a, 1).i().max(0) as usize,
                    length_ms: f("length").f() * 1000.0,
                    kind: Some(f("kind")).filter(|k| !k.is_null()).map(|k| k.to_string()),
                    player: f("player").truthy(),
                    ..Default::default()
                });
                Value::Host(HostRef { kind: super::K_NOTE, id: 1 << 32 | (super::MADE_NOTE + self.state.made_notes.len() as u64 - 1) })
            }
            ("strum", "add") => {
                if let Value::Host(h) = &a0 {
                    let k = (h.id & 0xFFFF_FFFF).checked_sub(super::MADE_NOTE);
                    if let Some(m) = k.filter(|_| h.kind == super::K_NOTE).and_then(|k| self.state.made_notes.get_mut(k as usize)).filter(|m| !m.added) {
                        m.added = true;
                        let hold = m.length_ms > 0.0;
                        self.state.coming.push((h.id, false));
                        if hold {
                            self.state.coming.push((h.id, true));
                        }
                    }
                }
                Value::Null
            }
            ("song", "load") => {
                let d = if matches!(o, Value::Null) { String::new() } else { o.to_string() };
                self.state.load_song = Some((a0.to_string(), d));
                Value::Null
            }
            ("save", "remove_all") => {
                let data = mod_saves::load(&mod_saves::owner(), "", "rm");
                let prefix = a0.to_string();
                if let Value::Object(d) = &data {
                    d.borrow_mut().retain(|(k, _)| !k.starts_with(&prefix));
                }
                Value::Null
            }
            _ => return Ok(None),
        }))
    }

    /// A sound's file: `@music/x` is in the music folder, anything else in sounds.
    pub(super) fn sound_path(&mut self, interp: &mut Interp, path: Value) -> Result<Value, String> {
        let p = path.to_string();
        if p.starts_with("@music/") {
            return Ok(Value::from(p));
        }
        Ok(self.class_call(interp, "Paths", "sound", vec![Value::from(p)])?.unwrap_or(path))
    }

    /// Run the scripts' blocks for an event raised from inside a script.
    fn rm_raise(&mut self, interp: &mut Interp, event: &str, fields: Vec<(&'static str, Value)>) {
        let ev = Value::object(fields);
        interp.run_in_modules(self, "on", event, &ev);
        interp.run_in_modules(self, "after", event, &ev);
    }

    /// `sprite.checkbox(#{ x, y, on, follow, follow_x, follow_y })`.
    fn checkbox(&mut self, interp: &mut Interp, o: &Value) -> Result<Value, String> {
        let at = Value::object(vec![("x", opt(o, "x")), ("y", opt(o, "y"))]);
        let s = self.rm_call(interp, super::api_bind::ns_ref("sprite"), "load", vec![Value::str("checkboxThingie"), at])?.unwrap_or(Value::Null);
        for (name, sheet) in [("off", "Check Box unselected"), ("on", "Check Box selecting animation")] {
            let o = Value::object(vec![("loop", Value::Bool(false))]);
            interp.call_method(self, &s, "add_anim", vec![Value::str(name), Value::str(sheet), o])?;
        }
        interp.call_method(self, &s, "play", vec![Value::str("off")])?;
        interp.call_method(self, &s, "update_size", vec![])?;
        let Value::Host(h) = &s else { return Ok(s) };
        let by = [or(opt(o, "follow_x"), 0.0), or(opt(o, "follow_y"), 0.0)];
        self.state.checkboxes.push(super::Checkbox { id: h.id, on: false, follow: opt(o, "follow"), by });
        if opt(o, "on").truthy() {
            interp.set(self, &s, "checked", Value::Bool(true))?;
        }
        Ok(s)
    }

    pub(super) fn checkbox_get(&self, id: u64, field: &str) -> Option<Value> {
        let c = self.state.checkboxes.iter().find(|c| c.id == id)?;
        Some(match field {
            "checked" => Value::Bool(c.on),
            "follow" => c.follow.clone(),
            "follow_x" => Value::Float(c.by[0]),
            "follow_y" => Value::Float(c.by[1]),
            _ => return None,
        })
    }

    /// Set a checkbox's own fields. False when it isn't one, or the field is any sprite's.
    pub(super) fn checkbox_set(&mut self, id: u64, field: &str, v: &Value) -> bool {
        let Some(c) = self.state.checkboxes.iter_mut().find(|c| c.id == id) else { return false };
        match field {
            "follow" => c.follow = v.clone(),
            "follow_x" => c.by[0] = v.f(),
            "follow_y" => c.by[1] = v.f(),
            "checked" => {
                let on = v.truthy();
                if std::mem::replace(&mut c.on, on) != on {
                    if let Some(a) = self.actor(id) {
                        a.play(if on { "on" } else { "off" }, true, false);
                        // The ticked picture is taller: its box stays where the empty one was.
                        a.offset = Some(if on { [25.0, 100.0] } else { [0.0, 0.0] });
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// `text.letters(text, #{ x, y, align, scale })`: a group with a sprite for each
    /// letter, spaced as Psych's Alphabet (rows 85 px apart, spaces 28 px).
    fn menu_letters(&mut self, interp: &mut Interp, text: &str, o: &Value) -> Result<Value, String> {
        let g = self.native_base(interp, "group", std::slice::from_ref(o))?.unwrap_or(Value::Null);
        let sprites = super::api_bind::ns_ref("sprite");
        let mut of = vec![];
        let (mut x, mut row, mut widths) = (0.0, 0usize, vec![0.0]);
        for c in text.replace("\\n", "\n").chars() {
            if c == '\n' {
                x = 0.0;
                row += 1;
                widths.push(0.0);
                continue;
            }
            if c == ' ' || c == '_' {
                x += 28.0;
                continue;
            }
            let at = Value::object(vec![("x", Value::Float(x)), ("y", Value::Float(row as f64 * 85.0))]);
            let s = self.rm_call(interp, sprites, "load", vec![Value::str("fonts/bold"), at])?.unwrap_or(Value::Null);
            let sheet = match c {
                '\'' => "-apostraphie-".to_owned(),
                '"' => "-start quote-".to_owned(),
                '.' => "-period-".to_owned(),
                ',' => "-comma-".to_owned(),
                '!' => "-exclamation point-".to_owned(),
                '?' => "-question mark-".to_owned(),
                '-' => "-dash-".to_owned(),
                '&' => "-andpersand-".to_owned(),
                '<' => "-less than-".to_owned(),
                '>' => "-greater than-".to_owned(),
                '/' => "-forward slash-".to_owned(),
                '\\' => "-back slash-".to_owned(),
                c => c.to_uppercase().to_string(),
            };
            let name = Value::from(format!("{} bold", c.to_lowercase()));
            interp.call_method(self, &s, "add_anim", vec![name.clone(), Value::from(sheet)])?;
            interp.call_method(self, &s, "play", vec![name])?;
            interp.call_method(self, &s, "update_size", vec![])?;
            // Psych lowers or lifts a few signs.
            let lift = match c {
                '&' => 2.0,
                '(' | ')' => 5.0,
                '+' => -12.0,
                '-' => -30.0,
                '<' | '>' | '?' => 4.0,
                '!' => 10.0,
                '.' => -44.0,
                _ => 0.0,
            };
            if lift != 0.0 {
                interp.set(self, &s, "y", Value::Float(row as f64 * 85.0 - lift))?;
            }
            x += interp.get(self, &s, "width")?.f();
            interp.call_method(self, &g, "add", vec![s.clone()])?;
            widths[row] = x;
            of.push(row);
        }
        let Some(id) = Self::group_id(&g) else { return Ok(g) };
        if let Some(g) = self.state.groups.get_mut(id) {
            g.letters = Some(super::Letters { text: text.to_owned(), shift: vec![0.0; of.len()], rows: of.iter().map(|r| widths[*r]).collect(), align: 0.0, scale: [1.0; 2], place: 0 });
        }
        let scale = opt(o, "scale");
        if !scale.is_null() {
            self.letters_set(interp, id as u64, "scale", &scale)?;
        }
        let align = opt(o, "align");
        if !align.is_null() {
            self.letters_set(interp, id as u64, "align", &align)?;
        }
        Ok(g)
    }

    /// `align`, `place`, `scale`, `scale_x` and `scale_y` of a `text.letters` group.
    /// False when `id` isn't one.
    pub(super) fn letters_set(&mut self, interp: &mut Interp, id: u64, field: &str, v: &Value) -> Result<bool, String> {
        let Some(g) = self.state.groups.get(id as usize).filter(|g| g.letters.is_some()) else { return Ok(false) };
        let (members, pos) = (g.members.clone(), g.pos);
        let members: Vec<Value> = members.into_iter().map(|m| self.rm_wrap(m)).collect();
        let mut l = self.state.groups[id as usize].letters.take().expect("checked");
        match field {
            "place" => l.place = v.f() as i64,
            "align" => {
                l.align = match v.to_string().trim().to_lowercase().as_str() {
                    "center" | "centered" => 0.5,
                    "right" => 1.0,
                    _ => 0.0,
                };
                for (i, m) in members.iter().enumerate().take(l.rows.len()) {
                    let by = l.rows[i] * l.align;
                    let was = interp.get(self, m, "offset_x")?.f();
                    interp.set(self, m, "offset_x", Value::Float(was - l.shift[i] + by))?;
                    l.shift[i] = by;
                }
            }
            _ => {
                for k in 0..2 {
                    if !(field == "scale" || field == ["scale_x", "scale_y"][k]) {
                        continue;
                    }
                    let (axis, ratio) = (["x", "y"][k], v.f() / l.scale[k]);
                    for m in &members {
                        let at = interp.get(self, m, axis)?.f() - pos[k];
                        interp.set(self, m, ["scale_x", "scale_y"][k], v.clone())?;
                        interp.set(self, m, axis, Value::Float(pos[k] + at * ratio))?;
                    }
                    l.scale[k] = v.f();
                }
                for m in &members {
                    interp.call_method(self, m, "update_size", vec![])?;
                }
                l.shift.fill(0.0);
            }
        }
        self.state.groups[id as usize].letters = Some(l);
        Ok(true)
    }

    /// `video.sprite(path, #{ x, y, camera, loop, done })`: playing, on the stage.
    fn video_sprite(&mut self, interp: &mut Interp, path: &str, o: &Value) -> Result<Value, String> {
        let v = self.construct(interp, "FunkinVideoSprite", vec![Value::Float(or(opt(o, "x"), 0.0)), Value::Float(or(opt(o, "y"), 0.0))])?;
        let Some(id) = Self::sprite_id(&v) else { return Ok(Value::Null) };
        let file = Value::from(path.to_owned());
        if !self.video_call(id, "load", std::slice::from_ref(&file)).truthy() {
            return Ok(Value::Null);
        }
        let (looped, done) = (opt(o, "loop").truthy(), opt(o, "done"));
        let sprite = v.clone();
        let on_end = Value::native(move |interp, host, _, _| {
            if looped {
                interp.call_method(host, &sprite, "load", vec![file.clone()])?;
                interp.call_method(host, &sprite, "play", vec![])?;
            } else {
                interp.set(host, &sprite, "visible", Value::Bool(false))?;
                if !done.is_null() {
                    interp.call(host, &done, vec![])?;
                }
            }
            Ok(Value::Null)
        });
        let bitmap = interp.get(self, &v, "bitmap")?;
        let ended = interp.get(self, &bitmap, "onEndReached")?;
        interp.call_method(self, &ended, "add", vec![on_end])?;
        let cam = opt(o, "camera");
        if !cam.is_null() {
            self.sprite_set(id, "cameras", &cam);
        }
        if let (Value::Array(s), Some(v)) = (opt(o, "size"), self.state.videos.get_mut(&id)) {
            v.size = Some([0, 1].map(|i| s.borrow().get(i).map_or(0.0, |n| n.f() as f32)));
        }
        if let (Value::Int(_) | Value::Float(_), Some(s)) = (opt(o, "volume"), self.state.videos.get_mut(&id)) {
            s.volume = opt(o, "volume").f() as f32;
        }
        let front = opt(o, "front");
        if !front.is_null() {
            self.rm_layer(interp, &Value::Host(HostRef { kind: K_RM_SPRITE, id }), &front, false);
        }
        self.add_obj(&v, true);
        self.video_call(id, "play", &[]);
        Ok(Value::Host(HostRef { kind: K_RM_SPRITE, id }))
    }

    /// `events.trigger(name, params)`: as if the chart had the event here. A
    /// built-in event takes its own fields; `value1` / `value2` are a
    /// converted mod's two-value events.
    fn trigger_event(&mut self, interp: &mut Interp, name: &str, params: &Value) {
        let text = |k: &str| match opt(params, k) {
            Value::Null => String::new(),
            v => v.to_string(),
        };
        let two = params.field("value1").is_some() || params.field("value2").is_some();
        let time = self.state.song_pos;
        if name == "Camera Follow Pos" {
            // A fixed point (either number given) until it's triggered with neither.
            let (x, y) = (crate::psych::chart::float_of(&text("value1")), crate::psych::chart::float_of(&text("value2")));
            if let Some(w) = self.world.as_deref_mut() {
                w.cam_locked = x.is_some() || y.is_some();
                if w.cam_locked {
                    w.camera.focus(x.unwrap_or(0.0), y.unwrap_or(0.0), None, "");
                }
            }
        } else if two || params.is_null() {
            for (path, value) in self.run_two_value_event(name, text("value1"), text("value2")) {
                if let Err(e) = super::api_bind::set_path(interp, self, &path, value) {
                    interp.warn_once(format!("Set Property {path}: {e}"));
                }
            }
        } else {
            self.run_event(SongEventData { time, event_kind: name.to_owned(), value: value_to_json(params), only: vec![] });
        }
        let value = if two { serde_json::json!({ "value1": text("value1"), "value2": text("value2") }) } else { value_to_json(params) };
        let host = super::event(vec![("eventData", song_event_data(name, time, &value))]);
        let ev = rm_event("event", &host);
        interp.run_in_modules(self, "on", "event", &ev);
        interp.run_in_modules(self, "after", "event", &ev);
    }
}
