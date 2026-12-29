//! Psych Engine's Lua API in Mixtape API terms (docs/mixtape-api-spec.md 2).
//!
//! Each Psych function, variable and property path becomes the Mixtape API
//! code that does the same thing. Psych tags (`makeLuaSprite('bg', ...)`)
//! are object names: `sprite.load(..., #{ name: "bg" })` names it and
//! `find("bg")` finds it from any script, as Psych's tags work across its
//! scripts. Psych's game objects get their Mixtape API names (`boyfriend` is
//! `player`, `camHUD` is `cam.hud`), and their fields too (`scale.x` is
//! `scale_x`). Psych counts time in milliseconds; the Mixtape API in seconds.
//!
//! A path or name only known while the script runs goes to `get(path)` /
//! `set(path, v)`, which read it through the same names. What has no Mixtape
//! API name yet is left as a comment and listed in the conversion report.

use super::*;

/// What a resolved object is, which decides its field names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Actor,
    /// The stage spot a character stands on (`boyfriendGroup`): the character,
    /// but for where it is.
    Spot,
    Cam,
    Hud,
    Lane,
    Sprite,
}

/// Psych's game objects by the names Psych scripts use.
pub(crate) fn root(name: &str) -> Option<(&'static str, Kind)> {
    Some(match name {
        "boyfriend" | "bf" => ("player", Kind::Actor),
        "dad" | "opponent" => ("opponent", Kind::Actor),
        "gf" | "girlfriend" => ("spectator", Kind::Actor),
        "boyfriendGroup" => ("player", Kind::Spot),
        "dadGroup" => ("opponent", Kind::Spot),
        "gfGroup" => ("spectator", Kind::Spot),
        "camGame" | "game" => ("cam.world", Kind::Cam),
        "camHUD" | "hud" => ("cam.hud", Kind::Cam),
        "camOther" | "other" => ("cam.top", Kind::Cam),
        "healthBar" | "healthBarBG" | "healthBar.bg" => ("hud.health_bar", Kind::Hud),
        "uiGroup" => ("hud.info", Kind::Hud),
        "iconP1" => ("hud.icon_player", Kind::Hud),
        "iconP2" => ("hud.icon_opponent", Kind::Hud),
        "scoreTxt" => ("hud.score", Kind::Hud),
        "timeBar" | "timeBarBG" | "timeBar.bg" => ("hud.time_bar", Kind::Hud),
        "timeTxt" => ("hud.time_text", Kind::Hud),
        "botplayTxt" => ("hud.botplay_text", Kind::Hud),
        "countdownReady" => ("hud.count_ready", Kind::Hud),
        "countdownSet" => ("hud.count_set", Kind::Hud),
        "countdownGo" => ("hud.count_go", Kind::Hud),
        _ => return None,
    })
}

/// Psych's single values on the game (`getProperty('health')`).
pub(crate) fn game_value(path: &str) -> Option<&'static str> {
    Some(match path {
        "health" => "stats.health",
        "songName" => "song.id",
        "songLength" => "(song.length * 1000.0)",
        "playerStrums.length" => "strum.player.keys",
        "opponentStrums.length" => "strum.opponent.keys",
        // Psych's splashes are one group: hidden or shown together here.
        "grpNoteSplashes.length" => "1",
        "grpNoteSplashes.visible" => "strum.player.splashes",
        "strumLineNotes.length" => "(strum.player.keys + strum.opponent.keys)",
        "healthBar.percent" => "(stats.health * 50.0)",
        "songScore" => "stats.score",
        "songMisses" => "stats.misses",
        "songHits" => "stats.hits",
        "combo" => "stats.combo",
        "cpuControlled" => "stats.botplay",
        "practiceMode" => "stats.practice",
        "ratingPercent" => "stats.accuracy",
        "defaultCamZoom" => "stage.zoom",
        "cameraSpeed" => "cam.speed",
        "camZooming" => "cam.bopping",
        "isCameraOnForcedPos" => "cam.locked",
        "camFollow.x" => "cam.follow_x",
        "camFollowPos.x" => "cam.at_x",
        "camFollow.y" => "cam.follow_y",
        "camFollowPos.y" => "cam.at_y",
        "inCutscene" => "song.cutscene",
        "songSpeed" => "song.speed",
        "playbackRate" => "song.rate",
        "startedCountdown" => "song.started",
        "endingSong" => "song.ending",
        "vocals.volume" => "song.voices_volume",
        "notes.length" => "strum.notes().len()",
        "boyfriend.curCharacter" => "player.id",
        "dad.curCharacter" => "opponent.id",
        "gf.curCharacter" => "spectator.id",
        "curStage" => "stage.id",
        "skipCountdown" => "song.skip_countdown",
        "canPause" => "song.can_pause",
        "canReset" => "song.can_reset",
        "skipArrowStartTween" => "strum.skip_intro",
        "camZoomingMult" => "cam.bop_strength",
        "camZoomingDecay" => "cam.zoom_decay",
        "isDead" => "song.game_over",
        "camGame.bgColor" => "cam.background",
        "sicks" => "stats.sicks",
        "goods" => "stats.goods",
        "bads" => "stats.bads",
        "shits" => "stats.shits",
        // Psych's own pause: the player's keys do nothing.
        "paused" => "input.locked",
        "persistentUpdate" => "screen.stage_moves",
        "ratingsData.length" => "4",
        "showRating" => "hud.show_ratings",
        "showComboNum" => "hud.show_combo",
        "unspawnNotes.length" => "strum.coming_count",
        "boyfriend.stunned" => "input.locked",
        _ => return None,
    })
}

/// A Psych property path (`cameraSpeed`, `boyfriend.alpha`, `mySprite.scale.x`)
/// as the Mixtape API's `set` and the chart's `prop.set` event name it.
pub fn property_path(path: &str) -> String {
    if let Some(v) = game_value(path).filter(|v| !v.contains('(')) {
        return v.to_owned();
    }
    let (head, rest) = path.split_once('.').unwrap_or((path, ""));
    match root(head) {
        Some((r, k)) if !rest.is_empty() => format!("{r}.{}", field(k, rest).unwrap_or(rest)),
        _ => path.to_owned(),
    }
}

/// A field path after an object, as the Mixtape API names it.
pub(crate) fn field(kind: Kind, path: &str) -> Option<&'static str> {
    let common = match path {
        "alpha" => Some("alpha"),
        "visible" => Some("visible"),
        "angle" => Some("angle"),
        "color" => Some("color"),
        _ => None,
    };
    if common.is_some() {
        return common;
    }
    Some(match (kind, path) {
        (Kind::Spot, "x") => "spot_x",
        (Kind::Spot, "y") => "spot_y",
        (Kind::Spot, p) => return field(Kind::Actor, p),
        // Psych's x / y on a character is its frame's top-left corner.
        (Kind::Actor, "x") => "left",
        (Kind::Actor, "y") => "top",
        (Kind::Actor, "width") => "width",
        (Kind::Actor, "height") => "height",
        (Kind::Actor, "scale.x") => "scale_x",
        (Kind::Actor, "scale.y") => "scale_y",
        (Kind::Actor, "flipX") => "flip",
        (Kind::Actor, "imageFile") => "sheet",
        (Kind::Actor, "animation.frameName") => "frame_name",
        (Kind::Actor, "offset.x") => "offset_x",
        (Kind::Actor, "offset.y") => "offset_y",
        (Kind::Actor, "idleSuffix") => "idle_suffix",
        (Kind::Actor, "specialAnim") => "hold_anim",
        (Kind::Actor, "heyTimer") => "pose_time",
        (Kind::Actor, "skipDance") => "no_dance",
        (Kind::Actor, "curCharacter") => "id",
        (Kind::Actor, "danceEveryNumBeats") => "dance_every",
        (Kind::Actor, "singDuration") => "sing_time",
        (Kind::Actor, "holdTimer") => "hold_time",
        (Kind::Actor | Kind::Sprite, "animation.curAnim.name" | "animation.name") => "anim",
        (Kind::Actor | Kind::Sprite, "animation.curAnim.finished" | "animation.finished") => "anim_done",
        (Kind::Actor | Kind::Sprite, "animation.curAnim.numFrames") => "frame_count",
        (Kind::Actor | Kind::Sprite, "animation.curAnim.curFrame" | "animation.frameIndex") => "frame",
        (Kind::Actor | Kind::Sprite, "shader") => "shader",
        (Kind::Cam, "zoom") => "zoom",
        (Kind::Cam, "x") => "x",
        (Kind::Cam, "y") => "y",
        (Kind::Cam, "scroll.x") => "scroll_x",
        (Kind::Cam, "scroll.y") => "scroll_y",
        (Kind::Hud | Kind::Lane | Kind::Sprite, "x") => "x",
        (Kind::Hud | Kind::Lane | Kind::Sprite, "y") => "y",
        (Kind::Hud | Kind::Lane | Kind::Sprite, "scale.x") => "scale_x",
        (Kind::Hud | Kind::Lane | Kind::Sprite, "scale.y") => "scale_y",
        (Kind::Hud | Kind::Sprite, "text") => "text",
        (Kind::Hud, "flipX") => "flip",
        (Kind::Hud | Kind::Sprite, "char") => "icon",
        (Kind::Hud, "animation.curAnim.curFrame" | "animation.frameIndex") => "frame",
        (Kind::Hud, "origin.x") => "origin_x",
        (Kind::Hud, "origin.y") => "origin_y",
        (Kind::Hud, "offset.x") => "offset_x",
        (Kind::Hud, "offset.y") => "offset_y",
        (Kind::Hud | Kind::Sprite, "width") => "width",
        (Kind::Hud | Kind::Sprite, "height") => "height",
        (Kind::Actor | Kind::Sprite, "scrollFactor.x") => "parallax_x",
        (Kind::Actor | Kind::Sprite, "scrollFactor.y") => "parallax_y",
        (Kind::Sprite, "flipX") => "flip",
        (Kind::Sprite, "flipY") => "flip_y",
        (Kind::Sprite, "antialiasing") => "smooth",
        (Kind::Sprite, "offset.x") => "offset_x",
        (Kind::Sprite, "offset.y") => "offset_y",
        (Kind::Sprite, "origin.x") => "origin_x",
        (Kind::Sprite, "origin.y") => "origin_y",
        (Kind::Sprite, "velocity.x") => "velocity_x",
        (Kind::Sprite, "velocity.y") => "velocity_y",
        (Kind::Sprite, "acceleration.x") => "acceleration_x",
        (Kind::Sprite, "acceleration.y") => "acceleration_y",
        (Kind::Sprite, "blend") => "blend",
        (Kind::Sprite | Kind::Hud, "size") => "size",
        (Kind::Lane, "downScroll") => "downscroll",
        (Kind::Actor | Kind::Sprite | Kind::Hud, "colorTransform.redOffset") => "red_offset",
        (Kind::Actor | Kind::Sprite | Kind::Hud, "colorTransform.greenOffset") => "green_offset",
        (Kind::Actor | Kind::Sprite | Kind::Hud, "colorTransform.blueOffset") => "blue_offset",
        (Kind::Actor | Kind::Sprite | Kind::Hud, "colorTransform.alphaOffset") => "alpha_offset",
        _ => return None,
    })
}

/// A plain quoted text: the same whenever it's read.
fn is_text(s: &str) -> bool {
    s.len() >= 2 && s.starts_with('"') && s.ends_with('"') && !s[1..s.len() - 1].contains('"')
}

/// Psych's ease names (any case) → `ease.<name>`.
pub(crate) fn ease_lit(s: &str) -> Option<String> {
    let l = s.to_ascii_lowercase();
    if l == "linear" || l.is_empty() {
        return Some("ease.linear".into());
    }
    let (base, dir) = if let Some(b) = l.strip_suffix("inout") {
        (b, "in_out")
    } else if let Some(b) = l.strip_suffix("in") {
        (b, "in")
    } else if let Some(b) = l.strip_suffix("out") {
        (b, "out")
    } else {
        return None;
    };
    let base = match base {
        "quad" | "cube" | "quart" | "quint" | "sine" | "bounce" | "circ" | "expo" | "back" | "elastic" => base,
        "smoothstep" => "smooth_step",
        "smootherstep" => "smoother_step",
        _ => return None,
    };
    Some(format!("ease.{base}_{dir}"))
}

/// A resolved Psych object or path.
enum Place {
    /// A Mixtape API place (`find("bg").alpha`, `stats.health`).
    Static(String),
    /// Only known while running: `get(path)` / `set(path, v)` take this path expression.
    Dynamic(String),
    /// No Mixtape API name yet: why, for the report.
    Unknown(String),
}

impl Emitter {
    fn note_unsupported(&mut self, what: impl Into<String>) {
        self.unsupported.insert(what.into());
    }

    /// An object by its Psych name: a game object, else a tag.
    /// `'strumLineNotes.members[' .. i .. '].y'`, `'notes.members[2]'` and the
    /// like: the member (a lane or a note) and the field path after it.
    fn member_ref(&mut self, e: &Expr) -> Option<(String, Expr, String)> {
        const GROUPS: [&str; 5] = ["strumLineNotes", "playerStrums", "opponentStrums", "notes", "unspawnNotes"];
        fn flat<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
            match e {
                Expr::Bin("..", a, b) => {
                    flat(a, out);
                    flat(b, out);
                }
                other => out.push(other),
            }
        }
        let mut parts = vec![];
        flat(e, &mut parts);
        let (group, idx, rest) = match parts.as_slice() {
            [Expr::Str(lit)] => {
                let (g, r) = lit.split_once(".members[")?;
                let (i, rest) = r.split_once(']')?;
                // Psych takes anything that isn't a number (`members[i]`) as the first.
                let i = if i.parse::<usize>().is_ok() { i } else { "0" };
                (g.to_owned(), i.to_owned(), rest.to_owned())
            }
            [Expr::Str(head), idx, tail @ ..] if tail.len() <= 1 => {
                let g = head.strip_suffix(".members[")?;
                let rest = match tail {
                    [] => return None,
                    [Expr::Str(t)] => t.strip_prefix(']')?.to_owned(),
                    _ => return None,
                };
                (g.to_owned(), self.expr(idx), rest)
            }
            _ => return None,
        };
        if !GROUPS.contains(&group.as_str()) {
            return None;
        }
        let g = Expr::Str(group);
        let obj = self.lane_of(&g, idx)?;
        Some((obj, g, rest.strip_prefix('.').unwrap_or(&rest).to_owned()))
    }

    pub(crate) fn psych_obj(&mut self, e: &Expr) -> String {
        if let Some((obj, _, rest)) = self.member_ref(e) {
            if rest.is_empty() {
                return obj;
            }
        }
        match e {
            Expr::Str(s) => match root(s) {
                Some((r, _)) => r.to_owned(),
                None => format!("find({})", quote(s)),
            },
            other => {
                let v = self.expr(other);
                format!("find({v})")
            }
        }
    }

    /// `(object, kind)` for a literal name.
    fn obj_kind(&self, name: &str) -> (String, Kind) {
        match root(name) {
            Some((r, k)) => (r.to_owned(), k),
            None => (format!("find({})", quote(name)), Kind::Sprite),
        }
    }

    /// A camera by Psych's names (`'camHUD'`, `'hud'`, `'other'`, ...); the world camera otherwise.
    fn psych_cam(&mut self, e: Option<&Expr>) -> String {
        match e {
            None | Some(Expr::Nil) => "cam.world".into(),
            Some(Expr::Str(s)) => match s.to_ascii_lowercase().as_str() {
                "camhud" | "hud" => "cam.hud".into(),
                "camother" | "other" => "cam.top".into(),
                "camgame" | "game" | "" => "cam.world".into(),
                // One the mod's Haxe made and named (else the stage's, as in Psych).
                _ if self.shared.has_var(s) => format!("shared.get({}, cam.world)", quote(s)),
                _ => "cam.world".into(),
            },
            Some(other) => {
                let v = self.expr(other);
                format!("find({v})")
            }
        }
    }

    /// A literal property path (`'boyfriend.scale.x'`, `'health'`).
    fn path_lit(&self, p: &str) -> Place {
        if let Some(v) = game_value(p) {
            return Place::Static(v.into());
        }
        // `strumLineNotes.members[2].x` and the like.
        if let Some(rest) = p.strip_prefix("playerStrums.members[").or_else(|| p.strip_prefix("opponentStrums.members[")).or_else(|| p.strip_prefix("strumLineNotes.members[")) {
            if let Some((i, f)) = rest.split_once("].") {
                if let (Ok(i), Some(f)) = (i.parse::<usize>(), field(Kind::Lane, f)) {
                    let line = if p.starts_with("playerStrums") || (p.starts_with("strumLineNotes") && i >= 4) { "player" } else { "opponent" };
                    let i = if p.starts_with("strumLineNotes") { i % 4 } else { i };
                    return Place::Static(format!("strum.{line}.lane({i}).{f}"));
                }
            }
        }
        // Psych's camera offsets: the stage's per slot (from Psych's built-in aim
        // point, which the stage's camera nodes include) and the character's own.
        for (name, slot, base) in [("boyfriendCameraOffset", "player", [-100, -100]), ("opponentCameraOffset", "opponent", [150, -100]), ("girlfriendCameraOffset", "spectator", [0, 0])] {
            if let Some(i) = p.strip_prefix(name).and_then(|r| r.strip_prefix('[')).and_then(|r| r.strip_suffix(']')).and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < 2) {
                return Place::Static(format!("(stage.camera_offset(\"{slot}\")[{i}] - ({}))", base[i]));
            }
        }
        if let Some((head, i)) = p.strip_suffix(']').and_then(|r| r.split_once(".cameraPosition[")) {
            if let (Ok(i @ 0..=1), (obj, Kind::Actor)) = (i.parse::<usize>(), self.obj_kind(head)) {
                // Psych counts the player's x the other way.
                return Place::Static(if i == 0 && obj == "player" { format!("(-{obj}.camera_offset[0])") } else { format!("{obj}.camera_offset[{i}]") });
            }
        }
        if let Some((head, i)) = p.strip_suffix(']').and_then(|r| r.split_once(".healthColorArray[")) {
            if let Ok(i @ 0..=2) = i.parse::<usize>() {
                return Place::Static(format!("{}.health_color[{i}]", self.obj_kind(head).0));
            }
        }
        if p.contains('[') {
            return Place::Unknown(format!("Psych property `{p}`"));
        }
        // The longest object name first: `healthBar.bg` before `healthBar`.
        let parts: Vec<&str> = p.split('.').collect();
        for n in (1..=parts.len()).rev() {
            let head = parts[..n].join(".");
            let rest = parts[n..].join(".");
            if root(&head).is_some() || n == 1 {
                let (obj, kind) = self.obj_kind(&head);
                if rest.is_empty() {
                    return Place::Static(obj);
                }
                // (A tag may be a character or a camera the script made.)
                return match field(kind, &rest).or_else(|| (kind == Kind::Sprite).then(|| field(Kind::Actor, &rest).or((rest == "zoom").then_some("zoom"))).flatten()) {
                    Some(f) => Place::Static(format!("{obj}.{f}")),
                    // A sound the script keeps in a variable: Flixel counts milliseconds.
                    None if rest == "time" && obj.starts_with("find(") => Place::Static(format!("({obj}.time * 1000.0)")),
                    None => Place::Unknown(format!("Psych property `{head}.{rest}`")),
                };
            }
        }
        Place::Unknown(format!("Psych property `{p}`"))
    }

    /// A property path argument: literal, `tag .. '.field'`, or only known while running.
    fn psych_path(&mut self, e: &Expr) -> Place {
        if let Expr::Str(p) = e {
            let lit = self.path_lit(p);
            if !matches!(lit, Place::Unknown(_)) {
                return lit;
            }
        }
        if let Some((obj, g, rest)) = self.member_ref(e) {
            if rest.is_empty() {
                return Place::Static(obj);
            }
            return match Self::group_field(&g, &rest) {
                Some(f) => Place::Static(format!("{obj}.{f}")),
                None => Place::Unknown(format!("Psych property `{}.members[].{rest}`", if let Expr::Str(s) = &g { s.as_str() } else { "" })),
            };
        }
        match e {
            Expr::Str(p) => self.path_lit(p),
            Expr::Bin("..", _, _) => {
                // `'tag' .. name .. '.alpha'` (Lua's `..` groups to the right).
                fn flat<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
                    match e {
                        Expr::Bin("..", a, b) => {
                            flat(a, out);
                            flat(b, out);
                        }
                        other => out.push(other),
                    }
                }
                let mut parts = vec![];
                flat(e, &mut parts);
                if let Some((Expr::Str(suffix), head)) = parts.split_last() {
                    if let Some(f) = suffix.strip_prefix('.') {
                        let place = (f == "targetY").then_some("place".into());
                        if let Some(f) = field(Kind::Sprite, f).or_else(|| field(Kind::Actor, f)).or(place) {
                            let mut hs = vec![];
                            for p in head {
                                hs.push(match p {
                                    Expr::Str(s) => quote(s),
                                    other => {
                                        let k = self.kind(other);
                                        let x = self.expr(other);
                                        self.text(x, k)
                                    }
                                });
                            }
                            let head = hs;
                            return Place::Static(format!("find({}).{f}", head.join(" + ")));
                        }
                    }
                }
                Place::Dynamic(self.expr(e))
            }
            other => Place::Dynamic(self.expr(other)),
        }
    }

    /// Values Psych keeps in lists of its own: `ratingsData[i].hitWindow` and a
    /// character's whole `cameraPosition`.
    fn listed_place(&mut self, e: &Expr) -> Option<String> {
        fn flat<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
            match e {
                Expr::Bin("..", a, b) => {
                    flat(a, out);
                    flat(b, out);
                }
                other => out.push(other),
            }
        }
        // Psych's windows (its default options), scores and accuracy for sick, good, bad, shit.
        let list = |f: &str| match f.strip_prefix("].")? {
            "hitWindow" => Some("[45, 90, 135, 0]"),
            "score" => Some("[350, 200, 100, 50]"),
            "ratingMod" => Some("[1.0, 0.7, 0.4, 0.0]"),
            "name" => Some("[\"sick\", \"good\", \"bad\", \"shit\"]"),
            _ => None,
        };
        let mut parts = vec![];
        flat(e, &mut parts);
        match parts.as_slice() {
            [Expr::Str(p)] => {
                if let Some(r) = p.strip_prefix("ratingsData[") {
                    let at = r.find(']')?;
                    return Some(format!("{}[{}]", list(&r[at..])?, r[..at].parse::<usize>().ok().filter(|i| *i < 4)?));
                }
                if let Some(who) = p.strip_suffix(".healthColorArray") {
                    let obj = self.obj_kind(who).0;
                    return Some(self.call_helper("numbered", vec![format!("{obj}.health_color")]));
                }
                let (obj, Kind::Actor) = self.obj_kind(p.strip_suffix(".cameraPosition")?) else { return None };
                // Psych counts the player's x the other way.
                let x = if obj == "player" { "-" } else { "" };
                Some(self.call_helper("numbered", vec![format!("[{x}{obj}.camera_offset[0], {obj}.camera_offset[1]]")]))
            }
            [who, Expr::Str(f)] if f == ".healthColorArray" => {
                let obj = self.psych_obj(who);
                Some(self.call_helper("numbered", vec![format!("{obj}.health_color")]))
            }
            [Expr::Str(h), i, Expr::Str(f)] if h == "ratingsData[" => {
                let l = list(f)?;
                Some(format!("{l}.get({})", self.expr(i)))
            }
            _ => None,
        }
    }

    /// Setting a character's `cameraPosition` or a slot's `boyfriendCameraOffset`.
    fn set_listed_place(&mut self, e: &Expr, v: &str) -> Option<String> {
        let Expr::Str(p) = e else { return None };
        for (name, slot, base) in [("boyfriendCameraOffset", "player", [-100, -100]), ("opponentCameraOffset", "opponent", [150, -100]), ("girlfriendCameraOffset", "spectator", [0, 0])] {
            if p == name {
                let at = |s: &mut Self, i: i64| s.call_helper("item", vec![v.to_owned(), i.to_string()]);
                let (x, y) = (at(self, 1), at(self, 2));
                return Some(format!("stage.set_camera_offset(\"{slot}\", [{x} + ({}), {y} + ({})])", base[0], base[1]));
            }
        }
        let (obj, Kind::Actor) = self.obj_kind(p.strip_suffix(".cameraPosition")?) else { return None };
        let x = if obj == "player" { "-" } else { "" };
        let at = |s: &mut Self, i: i64| s.call_helper("item", vec![v.to_owned(), i.to_string()]);
        let (a, b) = (at(self, 1), at(self, 2));
        Some(format!("{obj}.camera_offset = [{x}{a}, {b}]"))
    }

    fn get_place(&mut self, e: &Expr) -> String {
        if let Some(s) = self.listed_place(e) {
            return s;
        }
        match self.psych_path(e) {
            // A tag's field: none while the object doesn't exist, as in Psych.
            Place::Static(s) if tag_place(&s).is_some() => {
                let (o, axis) = tag_place(&s).unwrap_or_default();
                self.call_helper("edge_of", vec![o, axis])
            }
            Place::Static(s) if s.starts_with("find(") => match split_find(&s) {
                Some((obj, f)) => format!("get({obj}, {})", quote(f)),
                None => s,
            },
            Place::Static(s) if s == "hud.icon_player.flip" => format!("!{s}"),
            Place::Static(s) => s,
            Place::Dynamic(d) if !matches!(e, Expr::Name(_)) && one_word(e) => self.call_helper("value_named", vec![d]),
            Place::Dynamic(d) => format!("get({d})"),
            Place::Unknown(why) => {
                self.note_unsupported(why.clone());
                format!("none /* not converted: {} */", comment_safe(&why))
            }
        }
    }

    fn set_place(&mut self, e: &Expr, v: String) -> String {
        // Psych's word "combo" under a rating: off unless a script turns it on.
        if matches!(e, Expr::Str(p) if p == "showCombo") && v == "false" {
            return "none".into();
        }
        if matches!(e, Expr::Str(p) if matches!(p.as_str(), "strumLineNotes.camera" | "strumLineNotes.cameras")) {
            return self.call_helper("strums_camera", vec![v]);
        }
        // The accuracy follows from the ratings, which the script counts too.
        if matches!(e, Expr::Str(p) if matches!(p.as_str(), "totalNotesHit" | "totalPlayed")) && self.counts_ratings {
            return "none".into();
        }
        if let Expr::Str(p) = e {
            // The keys for Psych's own editors.
            if matches!(p.as_str(), "debugKeysChart" | "debugKeysCharacter") {
                return "none".into();
            }
            if let (Some(c), "0") = (p.strip_suffix("._fxFadeAlpha"), v.as_str()) {
                if let Some((c, Kind::Cam)) = root(c) {
                    return format!("{c}.clear_fade()");
                }
            }
        }
        // A text's own box: the colour behind it. (Its size follows its text here.)
        if let Expr::Str(p) = e {
            if p.ends_with(".autoSize") {
                return "none".into();
            }
            if let Some((o, f)) = p.split_once(".textField.").filter(|(_, f)| matches!(*f, "background" | "backgroundColor")) {
                let o = self.psych_obj(&Expr::Str(o.into()));
                return match v.as_str() {
                    v if f == "backgroundColor" => format!("{o}.background = {v}"),
                    "true" => format!("{o}.background = \"FFFFFF\""),
                    "false" => format!("{o}.background = none"),
                    v => format!("{o}.background = if {v} {{ \"FFFFFF\" }} else {{ none }}"),
                };
            }
        }
        // How a menu's letters follow its scrolling: these don't scroll.
        if let Expr::Bin("..", _, f) = e {
            let mut f = &**f;
            while let Expr::Bin("..", _, r) = f {
                f = r;
            }
            if matches!(f, Expr::Str(f) if matches!(f.as_str(), ".isMenuItem" | ".changeX" | ".changeY")) {
                return "none".into();
            }
        }
        if let Some(s) = self.set_listed_place(e, &v) {
            return s;
        }
        match self.psych_path(e) {
            // A bare name that's no game value: nothing to set.
            Place::Static(s) if s.starts_with("find(") && s.ends_with(')') => {
                let why = format!("setting Psych's `{}`", s.trim_start_matches("find(").trim_end_matches(')').trim_matches('"'));
                self.note_unsupported(why.clone());
                format!("none /* not converted: {} = {} */", comment_safe(&why), comment_safe(&v))
            }
            // Psych draws the player's icon mirrored already: its `flipX` mirrors it back.
            Place::Static(s) if s == "hud.icon_player.flip" => format!("{s} = !({v})"),
            Place::Static(s) if tag_place(&s).is_some() => {
                let (o, axis) = tag_place(&s).unwrap_or_default();
                self.call_helper("put_edge", vec![o, axis, v])
            }
            Place::Static(s) => format!("{s} = {v}"),
            Place::Dynamic(d) => format!("set({d}, {v})"),
            Place::Unknown(why) => {
                self.note_unsupported(why.clone());
                format!("none /* not converted: {} = {} */", comment_safe(&why), comment_safe(&v))
            }
        }
    }

    /// A see-through camera colour (`0x6CFC0000`): Psych 0.6 kept how solid it is, later versions don't.
    fn flash_color(&self, e: Option<&Expr>) -> Option<String> {
        let Some(Expr::Str(c)) = e else { return None };
        let hex = c.trim().strip_prefix("0x").filter(|h| h.len() == 8 && h.chars().all(|c| c.is_ascii_hexdigit()))?;
        (self.shared.psych_06 && !hex[..2].eq_ignore_ascii_case("ff")).then(|| quote(&format!("#{hex}")))
    }

    /// The object a `doTween*` names, and the field it tweens (`'bg.scale'` + x → scale_x).
    fn tween_target(&mut self, e: &Expr, axis: &str) -> (String, String) {
        if let Expr::Str(p) = e {
            let parts: Vec<&str> = p.split('.').collect();
            for n in (1..=parts.len()).rev() {
                let head = parts[..n].join(".");
                if root(&head).is_some() || n == 1 {
                    let (obj, kind) = self.obj_kind(&head);
                    let rest = parts[n..].join(".");
                    let path = if rest.is_empty() { axis.to_owned() } else { format!("{rest}.{axis}") };
                    let f = field(kind, &path).map(str::to_owned).unwrap_or_else(|| {
                        self.note_unsupported(format!("tweening `{p}` {axis}"));
                        axis.to_owned()
                    });
                    return (obj, f);
                }
            }
        }
        let obj = self.psych_obj(e);
        (obj, field(Kind::Sprite, axis).unwrap_or(axis).to_owned())
    }

    fn ease_arg(&mut self, e: Option<&Expr>) -> String {
        match e {
            None | Some(Expr::Nil) => "ease.linear".into(),
            Some(Expr::Str(s)) => ease_lit(s).unwrap_or_else(|| "ease.linear".into()),
            Some(other) => self.expr(other),
        }
    }

    /// A tween's options: ease, name, and Psych's `onTweenCompleted` to every script.
    fn tween_opts(&mut self, tag: &str, ease: String) -> String {
        let done = self.done("onTweenCompleted", tag);
        format!("#{{ ease: {ease}, name: {tag}, done: {done} }}")
    }

    /// A `done` closure telling every script `tag` is over. A tag worked out
    /// from variables is taken now, as Psych does, not when it's over.
    fn done(&mut self, callback: &str, tag: &str) -> String {
        if is_text(tag) {
            format!("|| {{ scripts.call(\"{callback}\", {tag}); }}")
        } else {
            self.call_helper("tag_done", vec![quote(callback), tag.to_owned()])
        }
    }

    /// A Lua table constructor's fields as Mixtape API tween fields.
    fn tween_fields(&mut self, e: &Expr, kind: Kind) -> Option<String> {
        let Expr::Table(fs) = e else { return None };
        let mut parts = vec![];
        for f in fs {
            let Field::Named(n, v) = f else { return None };
            let k = field(kind, n).unwrap_or(n.as_str()).to_owned();
            let v = self.expr(v);
            parts.push(format!("{k}: {v}"));
        }
        Some(format!("#{{ {} }}", parts.join(", ")))
    }

    /// `strumLineNotes` / `playerStrums` member `i`.
    fn lane_of(&mut self, group: &Expr, i: String) -> Option<String> {
        let Expr::Str(g) = group else { return None };
        Some(match g.as_str() {
            "playerStrums" => format!("strum.player.lane({i})"),
            "opponentStrums" => format!("strum.opponent.lane({i})"),
            "strumLineNotes" => self.call_helper("lane_at", vec![i]),
            "notes" => self.call_helper("note_at", vec![i]),
            "unspawnNotes" => format!("strum.coming({i})"),
            _ => return None,
        })
    }

    /// A lane of a group only named while running (`strumset`).
    fn lane_of_named(&mut self, group: &Expr, i: &str, f: Option<&str>) -> Option<(String, &'static str)> {
        if matches!(group, Expr::Str(_)) {
            return None;
        }
        let f = field(Kind::Lane, f?)?;
        let g = self.expr(group);
        Some((self.call_helper("lane_in", vec![g, i.to_owned()]), f))
    }

    fn is_icon(&self, e: &Expr) -> bool {
        matches!(e, Expr::Str(s) if s == "iconP1" || s == "iconP2")
    }

    pub(crate) fn group_field(g: &Expr, f: &str) -> Option<&'static str> {
        let notes = matches!(g, Expr::Str(s) if s == "notes" || s == "unspawnNotes");
        if notes {
            return Some(match f {
                "noteType" => "kind",
                "noteData" => "lane",
                "mustPress" => "player",
                "isSustainNote" => "is_trail",
                "animation.curAnim.name" | "animation.name" => "anim",
                "width" => "width",
                "height" => "height",
                "parent.width" => "head.width",
                "parent.height" => "head.height",
                "parent.noteType" => "head.kind",
                "parent.noteData" => "head.lane",
                "colorSwap.hue" => "hue",
                "colorSwap.saturation" => "saturation",
                "colorSwap.brightness" => "brightness",
                "parent.colorSwap.hue" => "head.hue",
                "parent.colorSwap.saturation" => "head.saturation",
                "parent.colorSwap.brightness" => "head.brightness",
                "strumTime" => "time_ms",
                "x" => "x",
                "y" => "y",
                "alpha" | "multAlpha" => "alpha",
                "visible" => "visible",
                "angle" => "angle",
                "scale.x" => "scale_x",
                "scale.y" => "scale_y",
                "offset.x" | "offsetX" => "offset_x",
                "offset.y" | "offsetY" => "offset_y",
                "flipX" => "flip",
                "flipY" => "flip_y",
                "color" => "color",
                "texture" => "skin",
                "hitHealth" => "hit_health",
                "missHealth" => "miss_health",
                "hitCausesMiss" => "hurts",
                "lowPriority" => "low_priority",
                "noMissAnimation" => "no_miss_anim",
                "noteSplashDisabled" | "noteSplashData.disabled" => "no_splash",
                "fliesOut" => "flies_out",
                "sustainLength" => "length_ms",
                "multSpeed" => "speed",
                "tooLate" => "missed",
                "canBeHit" => "can_hit",
                "copyAlpha" => "follow_alpha",
                "copyX" => "follow_x",
                "copyY" => "follow_y",
                "noAnimation" => "no_anim",
                "gfNote" => "spectator",
                "hitByOpponent" | "wasGoodHit" => "hit",
                "ignoreNote" => "ignore",
                "animSuffix" => "anim_suffix",
                "blockHit" => "blocked",
                _ => return None,
            });
        }
        field(Kind::Lane, f)
    }

    /// Psych's variables (`curBeat`, `songName`, ...).
    pub(crate) fn psych_var(&mut self, n: &str) -> Option<String> {
        let s = match n {
            "curBeat" => "song.beat",
            "curStep" => "song.step",
            "curSection" => "song.bar",
            "curDecBeat" => "song.beat_time",
            "curDecStep" => "(song.beat_time * 4.0)",
            "songPosition" => "(song.time * 1000.0)",
            "crochet" => "(60000.0 / song.bpm)",
            "stepCrochet" => "(15000.0 / song.bpm)",
            "bpm" | "curBpm" => "song.bpm",
            "scrollSpeed" => "song.speed",
            "songLength" => "(song.length * 1000.0)",
            "songName" | "loadedSongName" => "song.title",
            "songPath" | "loadedSongPath" => "song.id",
            "difficultyPath" => "song.difficulty",
            "difficultyName" | "difficultyNameTranslation" => return Some(self.call_helper("difficulty_name", vec![])),
            "isStoryMode" => "song.story",
            "seenCutscene" => "song.seen_cutscene",
            "startedCountdown" => "song.started",
            "inGameOver" => "song.game_over",
            "screenWidth" => "screen.width",
            "screenHeight" => "screen.height",
            "boyfriendName" => "player.id",
            "dadName" => "opponent.id",
            "gfName" => "spectator.id",
            "curStage" => "stage.id",
            "defaultBoyfriendX" => "player.home_x",
            "defaultBoyfriendY" => "player.home_y",
            "defaultOpponentX" => "opponent.home_x",
            "defaultOpponentY" => "opponent.home_y",
            "defaultGirlfriendX" => "spectator.home_x",
            "defaultGirlfriendY" => "spectator.home_y",
            "cameraX" => "cam.follow_x",
            "cameraY" => "cam.follow_y",
            "downscroll" => "options.downscroll",
            "middlescroll" => "options.middlescroll",
            "framerate" => "options.framerate",
            "ghostTapping" => "options.ghost_tapping",
            "cameraZoomOnBeat" => "options.camera_zoom",
            "flashingLights" => "options.flashing",
            "noteOffset" => "options.offset",
            "lowQuality" => "options.low_quality",
            "shadersEnabled" => "options.shaders",
            "antialiasing" => "options.smooth",
            "hideHud" => "false",
            "noResetButton" => "options.no_reset",
            "healthBarAlpha" => "hud.health_bar.alpha",
            "score" => "stats.score",
            "misses" => "stats.misses",
            "hits" | "totalNotesHit" => "stats.hits",
            "combo" => "stats.combo",
            "rating" => "stats.accuracy",
            // Shown as text: RM's rank word (checks against Psych's words are rewritten, see `rating_check`).
            "ratingName" => "stats.rank",
            "ratingFC" => "stats.fc",
            "botPlay" => "stats.botplay",
            "practice" => "stats.practice",
            "mustHitSection" => "(cam.turn == \"player\")",
            "gfSection" => "(cam.target == \"spectator\")",
            "altAnim" => "false",
            "deaths" => "stats.deaths",
            "playbackRate" => "song.rate",
            "version" | "psychVersion" => "mod.engine_version",
            "luaDebugMode" | "luaDeprecatedWarnings" | "onlinePlay" | "localPlay" | "runningUMM" | "Hosting" | "leftSide" => "false",
            "buildTarget" => "\"windows\"",
            "scriptName" => return Some(quote(&self.file)),
            "currentModDirectory" | "modFolder" => "mod.id",
            "difficulty" => "song.difficulty_index",
            "week" | "weekRaw" => "song.week",
            "hasVocals" => "song.has_voices",
            "healthGainMult" | "healthLossMult" => "1.0",
            "instakillOnMiss" => "false",
            "guitarHeroSustains" => "true",
            "timeBarType" => "\"Time Left\"",
            "scoreZoom" => "true",
            "noteSkin" | "noteSkinPostfix" | "splashSkin" | "splashSkinPostfix" => "\"\"",
            "splashAlpha" => "options.splash_alpha",
            "totalPlayed" => "stats.notes",
            "chartPath" => "\"\"",
            _ => {
                if let Some(rest) = n.strip_prefix("defaultPlayerStrum").or_else(|| n.strip_prefix("defaultOpponentStrum")) {
                    let line = if n.starts_with("defaultPlayer") { "player" } else { "opponent" };
                    let (axis, i) = rest.split_at(1);
                    if let (Ok(i), "X" | "Y") = (i.parse::<usize>(), axis) {
                        return Some(format!("strum.{line}.lane({i}).home_{}", axis.to_ascii_lowercase()));
                    }
                }
                return None;
            }
        };
        Some(s.to_owned())
    }

    /// `ratingName == 'Sick!'`: the accuracy range behind the word (spec 7.4 P1).
    pub(crate) fn rating_check(&mut self, op: &str, a: &Expr, b: &Expr) -> Option<String> {
        let (word, _) = match (a, b) {
            (Expr::Name(n), Expr::Str(w)) | (Expr::Str(w), Expr::Name(n)) if n == "ratingName" && !self.is_local(n) && !self.globals.contains(n) => (w.clone(), ()),
            _ => return None,
        };
        // Psych 1.0.4's ratingStuff: the word for accuracy below each limit.
        let range = match word.as_str() {
            "You Suck!" => "stats.accuracy < 0.2",
            "Shit" => "stats.accuracy >= 0.2 && stats.accuracy < 0.4",
            "Bad" => "stats.accuracy >= 0.4 && stats.accuracy < 0.5",
            "Bruh" => "stats.accuracy >= 0.5 && stats.accuracy < 0.6",
            "Meh" => "stats.accuracy >= 0.6 && stats.accuracy < 0.69",
            "Nice" => "stats.accuracy >= 0.69 && stats.accuracy < 0.7",
            "Good" => "stats.accuracy >= 0.7 && stats.accuracy < 0.8",
            "Great" => "stats.accuracy >= 0.8 && stats.accuracy < 0.9",
            "Sick!" => "stats.accuracy >= 0.9 && stats.accuracy < 1.0",
            "Perfect!!" => "stats.accuracy >= 1.0",
            "?" => "stats.notes == 0",
            _ => return None,
        };
        Some(if op == "==" { format!("({range})") } else { format!("!({range})") })
    }

    /// A Psych function call as Mixtape API code, or none if `n` isn't one of Psych's.
    pub(crate) fn psych_call(&mut self, n: &str, args: &[Expr]) -> Option<String> {
        let ex = |i: usize| args.get(i).cloned().unwrap_or(Expr::Nil);
        let lit = |i: usize| match args.get(i) {
            Some(Expr::Str(s)) => Some(s.clone()),
            _ => None,
        };
        // Argument `i` in Mixtape, or `d` when it's left out or nil.
        let av: Vec<Option<String>> = args.iter().map(|e| if matches!(e, Expr::Nil) { None } else { Some(self.expr(e)) }).collect();
        macro_rules! a {
            ($i:expr) => {
                a!($i, "none")
            };
            ($i:expr, $d:expr) => {
                av.get($i).cloned().flatten().unwrap_or_else(|| $d.to_string())
            };
        }
        let s = match n {
            // Properties.
            // A mod can give the song another name (`setVar('songName', ..)`).
            "getProperty" if lit(0).as_deref() == Some("songName") && self.shared.has_var("songName") => "shared.get(\"songName\", song.title)".into(),
            "getProperty" | "getPropertyLuaSprite" => self.get_place(&ex(0)),
            "setProperty" | "setPropertyLuaSprite" => {
                let v = a!(1);
                self.set_place(&ex(0), v)
            }
            "getVar" => format!("shared.get({}, none)", a!(0)),
            "setVar" | "setOnLuas" | "setOnScripts" => format!("shared.set({}, {})", a!(0), a!(1)),
            "setGlobalFromScript" => format!("scripts.set_in({}, {}, {})", a!(0), a!(1), a!(2)),
            "getGlobalFromScript" => format!("scripts.get_in({}, {})", a!(0), a!(1)),
            "getPropertyFromGroup" => {
                let i = a!(1);
                let g = ex(0);
                // A note, or a lane past the last, may not exist: none then, as in Psych.
                let by_index = matches!(&g, Expr::Str(s) if s == "notes" || s == "unspawnNotes") || i.parse::<i64>().is_err();
                if let Some((o, f)) = self.lane_of_named(&g, &i, lit(2).as_deref()) {
                    return Some(format!("get({o}, {})", quote(f)));
                }
                match (self.lane_of(&g, i), lit(2).and_then(|f| Self::group_field(&g, &f))) {
                    (Some(o), Some(f)) if by_index => format!("get({o}, {})", quote(f)),
                    (Some(o), Some(f)) => format!("{o}.{f}"),
                    (Some(o), None) => {
                        let f = a!(2);
                        format!("get({o}, {f})")
                    }
                    _ => {
                        self.note_unsupported(format!("Psych `getPropertyFromGroup` on {}", lit(0).unwrap_or_else(|| "a group".into())));
                        "none".into()
                    }
                }
            }
            "setPropertyFromGroup" => {
                let i = a!(1);
                let v = a!(3);
                let g = ex(0);
                if matches!(&g, Expr::Str(s) if s == "grpNoteSplashes") && lit(2).as_deref() == Some("visible") {
                    return Some(format!("strum.player.splashes = {v}"));
                }
                let by_index = matches!(&g, Expr::Str(s) if s == "notes" || s == "unspawnNotes") || i.parse::<i64>().is_err();
                if let Some((o, f)) = self.lane_of_named(&g, &i, lit(2).as_deref()) {
                    return Some(format!("set({o}, {}, {v})", quote(f)));
                }
                match (self.lane_of(&g, i), lit(2).and_then(|f| Self::group_field(&g, &f))) {
                    (Some(o), Some(f)) if by_index => format!("set({o}, {}, {v})", quote(f)),
                    (Some(o), Some(f)) => format!("{o}.{f} = {v}"),
                    (Some(o), None) => {
                        let f = a!(2);
                        format!("set({o}, {f}, {v})")
                    }
                    _ => {
                        self.note_unsupported(format!("Psych `setPropertyFromGroup` on {}", lit(0).unwrap_or_else(|| "a group".into())));
                        "none".into()
                    }
                }
            }
            "removeFromGroup" => {
                let i = a!(1, "0");
                match ex(0) {
                    Expr::Str(g) if g == "notes" || g == "unspawnNotes" => {
                        let n = self.lane_of(&ex(0), i)?;
                        format!("strum.remove({n})")
                    }
                    _ => return None,
                }
            }
            "getPropertyFromClass" | "setPropertyFromClass" => return Some(self.class_prop(n == "setPropertyFromClass", args)),

            // Sprites.
            // Its image comes last: `makeFlxAnimateSprite(tag, x, y, folder)`.
            "makeFlxAnimateSprite" => {
                let (tag, x, y, img) = (a!(0), a!(1, "0.0"), a!(2, "0.0"), a!(3, "\"\""));
                format!("sprite.load({img}, #{{ x: {x}, y: {y}, name: {tag} }})")
            }
            "makeLuaSprite" | "makeAnimatedLuaSprite" => {
                let (tag, img, x, y) = (a!(0), a!(1, "\"\""), a!(2, "0.0"), a!(3, "0.0"));
                format!("sprite.load({img}, #{{ x: {x}, y: {y}, name: {tag} }})")
            }
            "makeGraphic" | "luaSpriteMakeGraphic" => format!("{}.fill({}, {}, {})", self.psych_obj(&ex(0)), a!(1), a!(2), a!(3, "\"FFFFFF\"")),
            "addLuaSprite" => {
                let front = a!(1, "false");
                // Added last, it covers the HUD too (if it's on the HUD's camera).
                let over = if front == "false" || self.before_hud { "" } else { ", over_hud: true" };
                format!("stage.add({}, #{{ front: {front}{over} }})", self.psych_obj(&ex(0)))
            }
            "removeLuaSprite" | "removeLuaText" => {
                let o = self.psych_obj(&ex(0));
                self.call_helper("remove_sprite", vec![o])
            }
            "luaSpriteExists" | "luaTextExists" | "luaSoundExists" => format!("(find({}) != none)", a!(0)),
            "addAnimationByPrefix" | "luaSpriteAddAnimationByPrefix" => {
                let o = self.psych_obj(&ex(0));
                format!("{o}.add_anim({}, {}, #{{ fps: {}, loop: {} }})", a!(1), a!(2), a!(3, "24"), a!(4, "true"))
            }
            "addAnimationByIndices" | "addAnimationByIndicesLoop" | "luaSpriteAddAnimationByIndices" => {
                let o = self.psych_obj(&ex(0));
                let frames = a!(3);
                let frames = self.call_helper("frame_list", vec![frames]);
                let looped = if n == "addAnimationByIndicesLoop" { "true".to_owned() } else { a!(5, "false") };
                format!("{o}.add_anim({}, {}, #{{ frames: {frames}, fps: {}, loop: {looped} }})", a!(1), a!(2), a!(4, "24"))
            }
            "addAnimation" => {
                let o = self.psych_obj(&ex(0));
                let frames = a!(2);
                let frames = self.call_helper("frame_list", vec![frames]);
                format!("{o}.add_anim({}, \"\", #{{ frames: {frames}, fps: {}, loop: {} }})", a!(1), a!(3, "24"), a!(4, "true"))
            }
            "addAnimationBySymbol" | "addAnimationBySymbolIndices" => {
                let o = self.psych_obj(&ex(0));
                format!("{o}.add_anim({}, {}, #{{ fps: {}, loop: {} }})", a!(1), a!(2), a!(3, "24"), a!(4, "false"))
            }
            "addOffset" => format!("{}.offset({}, {}, {}, #{{ exact: true }})", self.psych_obj(&ex(0)), a!(1), a!(2, "0.0"), a!(3, "0.0")),
            "playAnim" | "objectPlayAnimation" | "luaSpritePlayAnimation" | "characterPlayAnim" => {
                let o = match (n, args.first()) {
                    ("characterPlayAnim", Some(Expr::Str(c))) => root(c).map(|r| r.0.to_owned()).unwrap_or_else(|| "player".into()),
                    _ => self.psych_obj(&ex(0)),
                };
                // (Backwards, and from a frame: only written when asked for.)
                let mut more = String::new();
                for (i, key) in [(3, "reverse"), (4, "frame")] {
                    if !matches!(args.get(i), None | Some(Expr::Nil | Expr::False)) {
                        more += &format!(", {key}: {}", a!(i));
                    }
                }
                format!("{o}.play({}, #{{ force: {}{more} }})", a!(1), a!(2, "false"))
            }
            "characterDance" => format!("{}.dance()", self.psych_obj(&ex(0))),
            "setScrollFactor" | "setLuaSpriteScrollFactor" => format!("{}.parallax = [{}, {}]", self.psych_obj(&ex(0)), a!(1, "1.0"), a!(2, "1.0")),
            "scaleObject" | "scaleLuaSprite" => {
                let o = self.psych_obj(&ex(0));
                let x = a!(1, "1.0");
                let y = match args.get(2) {
                    None | Some(Expr::Nil) => x.clone(),
                    Some(e) => self.expr(e),
                };
                // It also fits the sprite's box to its new size, unless told not to.
                if (o.starts_with("find(") || o.starts_with("lane_at(") || o.contains(".lane(")) && !matches!(args.get(3), Some(Expr::False)) {
                    return Some(self.call_helper("scale_to", vec![o, x, y]));
                }
                // A character's own `scale` is times its file's; Psych's isn't.
                if matches!(o.as_str(), "player" | "opponent" | "spectator") {
                    let fit = !matches!(args.get(3), Some(Expr::False));
                    return Some(self.call_helper("scale_actor", vec![o, x, y, fit.to_string()]));
                }
                format!("{o}.scale = [{x}, {y}]")
            }
            // An icon keeps its shape: its height says it all.
            "setGraphicSize" if self.is_icon(&ex(0)) => {
                let zero = |e: Option<&Expr>| matches!(e, None | Some(Expr::Nil)) || matches!(e, Some(Expr::Num(n, _)) if *n == 0.0);
                let size = if zero(args.get(2)) { a!(1) } else { a!(2) };
                format!("{}.height = {size}", self.psych_obj(&ex(0)))
            }
            "updateHitbox" if self.is_icon(&ex(0)) => "none".into(),
            "setGraphicSize" => {
                let (o, w, h) = (self.psych_obj(&ex(0)), a!(1), a!(2, "0.0"));
                // It fits the sprite's box too, unless told not to.
                if o.starts_with("find(") && !matches!(args.get(3), Some(Expr::False)) {
                    return Some(self.call_helper("size_to", vec![o, w, h]));
                }
                format!("{o}.size({w}, {h})")
            }
            "updateHitbox" => format!("{}.update_size()", self.psych_obj(&ex(0))),
            "updateHitboxFromGroup" => "none".into(),
            "screenCenter" => {
                let axis = match lit(1).map(|s| s.to_ascii_lowercase()) {
                    Some(a) if a == "x" => "\"x\"".to_owned(),
                    Some(a) if a == "y" => "\"y\"".to_owned(),
                    None if args.len() > 1 => a!(1),
                    _ => "\"both\"".to_owned(),
                };
                format!("{}.center(#{{ axis: {axis} }})", self.psych_obj(&ex(0)))
            }
            "setObjectCamera" | "setLuaSpriteCamera" => {
                let c = self.psych_cam(args.get(1));
                format!("{}.camera = {c}", self.psych_obj(&ex(0)))
            }
            "setObjectOrder" => {
                let o = self.psych_obj(&ex(0));
                // `setObjectOrder(tag, getObjectOrder('dadGroup'))`: just behind it; `+ 1`: just in front.
                let rel = |e: &Expr| -> Option<(String, i64)> {
                    let (call, off) = match e {
                        Expr::Bin("+", c, k) => (&**c, if let Expr::Num(k, _) = &**k { *k as i64 } else { return None }),
                        Expr::Bin("-", c, k) => (&**c, if let Expr::Num(k, _) = &**k { -(*k as i64) } else { return None }),
                        c => (c, 0),
                    };
                    if let Expr::Call(f, a) = call {
                        if matches!(&**f, Expr::Name(g) if g == "getObjectOrder") {
                            if let Some(Expr::Str(t)) = a.first() {
                                return Some((t.clone(), off));
                            }
                        }
                    }
                    None
                };
                match args.get(1).and_then(rel) {
                    Some((t, off)) if off <= 0 => format!("{o}.below({})", self.obj_kind(&t).0),
                    Some((t, _)) => format!("{o}.above({})", self.obj_kind(&t).0),
                    // `setObjectOrder(tag, 20)`: the 20th of what's shown.
                    None if matches!(args.get(1), Some(Expr::Num(..))) => format!("{o}.place({})", a!(1)),
                    None => format!("{o}.order = {}", a!(1, "0")),
                }
            }
            "getObjectOrder" => format!("{}.order", self.psych_obj(&ex(0))),
            "setBlendMode" => format!("{}.blend = {}", self.psych_obj(&ex(0)), a!(1, "\"normal\"")),
            "loadGraphic" if args.len() > 3 => format!("{}.set_image({}, #{{ frame_width: {}, frame_height: {} }})", self.psych_obj(&ex(0)), a!(1), a!(2), a!(3)),
            "loadGraphic" | "loadFrames" | "loadMultipleFrames" | "loadAnimateAtlas" => format!("{}.set_image({})", self.psych_obj(&ex(0)), a!(1)),
            "objectsOverlap" => format!("{}.overlaps({})", self.psych_obj(&ex(0)), self.psych_obj(&ex(1))),
            "getMidpointX" | "getGraphicMidpointX" => format!("{}.midpoint()[0]", self.psych_obj(&ex(0))),
            "getMidpointY" | "getGraphicMidpointY" => format!("{}.midpoint()[1]", self.psych_obj(&ex(0))),
            "getScreenPositionX" => format!("{}.x", self.psych_obj(&ex(0))),
            "getScreenPositionY" => format!("{}.y", self.psych_obj(&ex(0))),
            "setColor" => format!("{}.color = {}", self.psych_obj(&ex(0)), a!(1)),

            // Texts.
            "makeLuaText" | "setTextString" if args.get(1).is_some_and(asks_song_name) && !self.shared.has_var("songName") => {
                // `getProperty('songName')` on screen is the song's title.
                let mut args = args.to_vec();
                title_for_song_name(&mut args[1]);
                return self.psych_call(n, &args);
            }
            "makeLuaText" => {
                let (tag, text, w, x, y) = (a!(0), a!(1, "\"\""), a!(2, "0.0"), a!(3, "0.0"), a!(4, "0.0"));
                let gap = match self.shared.spacing(16.0) {
                    0.0 => String::new(),
                    g => format!(" spacing: {g:?},"),
                };
                format!("text.new({text}, #{{ x: {x}, y: {y}, width: {w}, size: 16, font: \"vcr\",{gap} outline: 2.0, name: {tag} }})")
            }
            "addLuaText" => format!("hud.add({})", self.psych_obj(&ex(0))),
            "setTextString" => format!("{}.text = {}", self.psych_obj(&ex(0)), a!(1, "\"\"")),
            "getTextString" => format!("{}.text", self.psych_obj(&ex(0))),
            "setTextSize" => {
                let (o, n) = (self.psych_obj(&ex(0)), a!(1));
                match self.shared.letter() {
                    0.0 => format!("{o}.size = {n}"),
                    w => self.call_helper("text_size", vec![o, n, format!("{w:?}")]),
                }
            }
            "getTextSize" => format!("{}.size", self.psych_obj(&ex(0))),
            "setTextColor" => format!("{}.color = {}", self.psych_obj(&ex(0)), a!(1)),
            "setTextFont" => {
                let (o, f) = (self.psych_obj(&ex(0)), a!(1));
                match self.shared.letter() {
                    0.0 => format!("{o}.font = {f}"),
                    w => self.call_helper("text_font", vec![o, f, format!("{w:?}")]),
                }
            }
            "getTextFont" => format!("{}.font", self.psych_obj(&ex(0))),
            "setTextWidth" => format!("{}.width = {}", self.psych_obj(&ex(0)), a!(1)),
            "getTextWidth" => format!("{}.width", self.psych_obj(&ex(0))),
            "setTextAlignment" => format!("{}.align = {}", self.psych_obj(&ex(0)), a!(1, "\"left\"")),
            "setTextBorder" => {
                let o = self.psych_obj(&ex(0));
                let (size, color) = (a!(1, "0.0"), a!(2, "\"000000\""));
                format!("{{ let t_ = {o}; t_.outline = {size}; t_.outline_color = {color}; }}")
            }
            "setTextItalic" => format!("{}.italic = {}", self.psych_obj(&ex(0)), a!(1, "true")),
            "setTextHeight" | "setTextAutoSize" => "none".into(),

            // Tweens and timers.
            "doTweenX" | "doTweenY" | "doTweenAngle" | "doTweenAlpha" | "doTweenZoom" | "doTweenColor" => {
                let tag = a!(0);
                let axis = match n {
                    "doTweenX" => "x",
                    "doTweenY" => "y",
                    "doTweenAngle" => "angle",
                    "doTweenAlpha" => "alpha",
                    "doTweenZoom" => "zoom",
                    _ => "color",
                };
                let (obj, f) = if n == "doTweenZoom" { (self.psych_cam(args.get(1)), "zoom".to_owned()) } else { self.tween_target(&ex(1), axis) };
                let (v, t) = (a!(2), a!(3, "1.0"));
                let ease = self.ease_arg(args.get(4));
                let o = self.tween_opts(&tag, ease);
                format!("tween.to({obj}, #{{ {f}: {v} }}, {t}, {o})")
            }
            "startTween" => {
                let tag = a!(0);
                let (obj, kind) = match args.get(1) {
                    Some(Expr::Str(p)) => self.obj_kind(p.split('.').next().unwrap_or(p)),
                    _ => (self.psych_obj(&ex(1)), Kind::Sprite),
                };
                // `startTween(tag, 'this', {['camHUD.alpha'] = 0}, ...)`: the game's
                // own objects, each by its path.
                let this = matches!(args.get(1), Some(Expr::Str(p)) if p == "this" || p == "game");
                let mut paths: Vec<(String, String, String)> = vec![];
                if let (true, Some(Expr::Table(fs))) = (this, args.get(2)) {
                    for f in fs {
                        let (k, v) = match f {
                            Field::Named(k, v) => (k.clone(), v),
                            Field::Keyed(Expr::Str(k), v) => (k.clone(), v),
                            _ => continue,
                        };
                        if let Place::Static(p) = self.path_lit(&k) {
                            if let Some((o, f)) = p.rsplit_once('.') {
                                let v = self.expr(v);
                                paths.push((o.to_owned(), f.to_owned(), v));
                            }
                        }
                    }
                }
                let fields = match self.tween_fields(&ex(2), kind) {
                    Some(f) => f,
                    None => a!(2, "#{}"),
                };
                let t = a!(3, "1.0");
                // Options: `{ease = 'quadOut', startDelay = 1, onComplete = 'name'}`.
                let mut ease = "ease.linear".to_owned();
                let mut delay = String::new();
                if let Some(Expr::Table(fs)) = args.get(4) {
                    for f in fs {
                        if let Field::Named(k, v) = f {
                            match k.as_str() {
                                "ease" => ease = self.ease_arg(Some(v)),
                                "startDelay" => delay = format!(", delay: {}", self.expr(v)),
                                _ => {}
                            }
                        }
                    }
                }
                let done = format!("name: {tag}, done: {}", self.done("onTweenCompleted", &tag));
                if !paths.is_empty() {
                    // The first one tells the scripts when they're done.
                    let all: Vec<String> = paths
                        .iter()
                        .enumerate()
                        .map(|(i, (o, f, v))| format!("tween.to({o}, #{{ {f}: {v} }}, {t}, #{{ ease: {ease}{delay}{} }})", if i == 0 { format!(", {done}") } else { String::new() }))
                        .collect();
                    return Some(all.join("; "));
                }
                format!("tween.to({obj}, {fields}, {t}, #{{ ease: {ease}{delay}, {done} }})")
            }
            "noteTweenX" | "noteTweenY" | "noteTweenAngle" | "noteTweenAlpha" | "noteTweenDirection" => {
                let tag = a!(0);
                let lane = a!(1, "0");
                let lane = self.call_helper("lane_at", vec![lane]);
                let f = match n {
                    "noteTweenX" => "x",
                    "noteTweenY" => "y",
                    "noteTweenAngle" => "angle",
                    "noteTweenAlpha" => "alpha",
                    _ => "direction",
                };
                let (v, t) = (a!(2), a!(3, "1.0"));
                let ease = self.ease_arg(args.get(4));
                let o = self.tween_opts(&tag, ease);
                format!("tween.to({lane}, #{{ {f}: {v} }}, {t}, {o})")
            }
            "cancelTween" => format!("tween.stop({})", a!(0)),
            "runTimer" => {
                let (tag, t, loops) = (a!(0), a!(1, "1.0"), a!(2, "1"));
                // Psych's `onTimerCompleted(tag, loops, loopsLeft)` goes to every script.
                if !is_text(&tag) || loops.parse::<f64>().is_err() {
                    let done = self.call_helper("timer_done", vec![tag.clone(), loops.clone()]);
                    return Some(format!("timer.every({t}, {loops}, {done}, #{{ name: {tag} }})"));
                }
                format!("timer.every({t}, {loops}, |nth_| {{ scripts.call(\"onTimerCompleted\", {tag}, {loops}, {loops} - nth_ - 1); }}, #{{ name: {tag} }})")
            }
            "cancelTimer" => format!("timer.stop({})", a!(0)),

            // The camera and characters.
            "cameraFlash" => {
                let force = match args.get(3) {
                    Some(Expr::True) => String::new(),
                    None | Some(Expr::False | Expr::Nil) => ", force: false".to_owned(),
                    Some(_) => format!(", force: ({}) == true", a!(3)),
                };
                format!("{}.flash(#{{ color: {}, time: {}{force} }})", self.psych_cam(args.first()), self.flash_color(args.get(1)).unwrap_or_else(|| a!(1, "\"FFFFFF\"")), a!(2, "1.0"))
            }
            "cameraShake" => format!("{}.shake({}, {})", self.psych_cam(args.first()), a!(1, "0.05"), a!(2, "0.5")),
            "cameraFade" => {
                // Psych's fifth value fades back in from the colour.
                let out = match args.get(4) {
                    None | Some(Expr::False | Expr::Nil) => String::new(),
                    Some(Expr::True) => ", out: false".to_owned(),
                    Some(_) => format!(", out: !({})", a!(4)),
                };
                format!("{}.fade(#{{ color: {}, time: {}{out} }})", self.psych_cam(args.first()), self.flash_color(args.get(1)).unwrap_or_else(|| a!(1, "\"000000\"")), a!(2, "1.0"))
            }
            "cameraSetTarget" => {
                let t = match lit(0).as_deref() {
                    Some("boyfriend" | "bf") => "\"player\"".to_owned(),
                    Some("gf" | "girlfriend") => "\"spectator\"".to_owned(),
                    Some(_) => "\"opponent\"".to_owned(),
                    None => {
                        let v = a!(0);
                        self.call_helper("slot_named", vec![v])
                    }
                };
                format!("cam.focus({t})")
            }
            "setCameraScroll" => format!("{{ cam.world.scroll_x = {}; cam.world.scroll_y = {}; }}", a!(0, "0.0"), a!(1, "0.0")),
            "addCameraScroll" => format!("{{ cam.world.scroll_x += {}; cam.world.scroll_y += {}; }}", a!(0, "0.0"), a!(1, "0.0")),
            "getCameraScrollX" => "cam.world.scroll_x".into(),
            "getCameraScrollY" => "cam.world.scroll_y".into(),
            "setCameraFollowPoint" => format!("cam.follow = [{}, {}]", a!(0, "0.0"), a!(1, "0.0")),
            "addCameraFollowPoint" => format!("cam.follow = [cam.follow_x + {}, cam.follow_y + {}]", a!(0, "0.0"), a!(1, "0.0")),
            "getCameraFollowX" => "cam.follow_x".into(),
            "getCameraFollowY" => "cam.follow_y".into(),
            "getCharacterX" => format!("{}.spot_x", self.psych_obj(&ex(0))),
            "getCharacterY" => format!("{}.spot_y", self.psych_obj(&ex(0))),
            "setCharacterX" => format!("{}.spot_x = {}", self.psych_obj(&ex(0)), a!(1)),
            "setCharacterY" => format!("{}.spot_y = {}", self.psych_obj(&ex(0)), a!(1)),
            "triggerEvent" => format!("events.trigger({}, #{{ value1: {}, value2: {} }})", a!(0), a!(1, "\"\""), a!(2, "\"\"")),
            "setHealthBarColors" => format!("hud.health_colors({}, {})", a!(0), a!(1)),
            "setTimeBarColors" => format!("hud.time_colors({}, {})", a!(0), a!(1)),
            "changeIcon" => format!("{}.icon = {}", self.psych_obj(&ex(0)), a!(1)),

            // Song and game.
            "startVideo" => format!("video.play({}, #{{ skip: {} }})", a!(0), a!(1, "true")),
            "makeVideoSprite" => {
                let (tag, v, x, y) = (a!(0), a!(1), a!(2, "0.0"), a!(3, "0.0"));
                let c = self.psych_cam(args.get(4));
                // The video's sprite is `<tag>_video`, as the VideoSpriteHandler script names it.
                let name = match args.first() {
                    Some(Expr::Str(s)) => quote(&format!("{s}_video")),
                    _ => format!("{tag} + \"_video\""),
                };
                let done = self.done("onVideoFinished", &tag);
                format!("video.sprite({v}, #{{ x: {x}, y: {y}, name: {name}, camera: {c}, loop: {}, done: {done} }})", a!(5, "false"))
            }
            "playSound" => {
                let (p, vol) = (a!(0), a!(1, "1.0"));
                match args.get(2) {
                    None | Some(Expr::Nil) => format!("sound.play({p}, #{{ volume: {vol} }})"),
                    Some(t) => {
                        let tag = self.expr(t);
                        let done = self.done("onSoundFinished", &tag);
                        format!("sound.play({p}, #{{ volume: {vol}, name: {tag}, loop: {}, done: {done} }})", a!(3, "false"))
                    }
                }
            }
            "playMusic" => format!("sound.music({}, #{{ volume: {}, loop: {} }})", a!(0), a!(1, "1.0"), a!(2, "false")),
            "stopSound" | "pauseSound" | "resumeSound" | "soundFadeCancel" => {
                let m = match n {
                    "stopSound" => "stop",
                    "pauseSound" => "pause",
                    "resumeSound" => "resume",
                    _ => "stop_fade",
                };
                let o = self.psych_sound(args.first());
                format!("{o}.{m}()")
            }
            "soundFadeIn" => format!("{}.fade({}, {}, {})", self.psych_sound(args.first()), a!(2, "0.0"), a!(3, "1.0"), a!(1, "1.0")),
            "soundFadeOut" => format!("{}.fade(none, {}, {})", self.psych_sound(args.first()), a!(2, "0.0"), a!(1, "1.0")),
            "musicFadeIn" => format!("sound.music_track.fade({}, {}, {})", a!(1, "0.0"), a!(2, "1.0"), a!(0, "1.0")),
            "musicFadeOut" => format!("sound.music_track.fade(none, {}, {})", a!(1, "0.0"), a!(0, "1.0")),
            "setSoundVolume" => format!("{}.volume = {}", self.psych_sound(args.first()), a!(1, "1.0")),
            "getSoundVolume" => format!("{}.volume", self.psych_sound(args.first())),
            "getSoundTime" => format!("({}.time * 1000.0)", self.psych_sound(args.first())),
            "setSoundTime" => format!("{}.time = {} / 1000.0", self.psych_sound(args.first()), a!(1, "0.0")),
            "getSoundPitch" => format!("{}.pitch", self.psych_sound(args.first())),
            "setSoundPitch" => format!("{}.pitch = {}", self.psych_sound(args.first()), a!(1, "1.0")),
            "precacheImage" | "precacheSound" | "precacheMusic" | "addCharacterToList" | "initLuaShader" | "addHaxeLibrary" | "initSaveData" => "none".into(),
            "getSongPosition" => "(song.time * 1000.0)".into(),
            "getSongName" => "song.title".into(),
            "setHealth" => format!("stats.health = {}", a!(0, "1.0")),
            "addHealth" => format!("stats.health += {}", a!(0, "0.0")),
            "getHealth" => "stats.health".into(),
            "setScore" => format!("stats.score = {}", a!(0, "0")),
            "addScore" => format!("stats.score += {}", a!(0, "0")),
            "getScore" => "stats.score".into(),
            "setMisses" => format!("stats.misses = {}", a!(0, "0")),
            "addMisses" => format!("stats.misses += {}", a!(0, "0")),
            "getMisses" => "stats.misses".into(),
            "setHits" => format!("stats.hits = {}", a!(0, "0")),
            "addHits" => format!("stats.hits += {}", a!(0, "0")),
            "getHits" => "stats.hits".into(),
            "setRatingPercent" | "setRatingName" | "setRatingFC" | "updateScoreText" => "none".into(),
            "getRandomInt" => format!("random(({}).to_int(), ({}).to_int())", a!(0, "0"), a!(1, "2147483647")),
            "getRandomFloat" => format!("random({} * 1.0, {} * 1.0)", a!(0, "0.0"), a!(1, "1.0")),
            "getRandomBool" => format!("(random() * 100.0 < {})", a!(0, "50.0")),
            "debugPrint" => {
                let mut parts: Vec<String> = vec![];
                for x in av.iter() {
                    let x = x.clone().unwrap_or_else(|| "none".into());
                    parts.push(self.call_helper("text_of", vec![x]));
                }
                if parts.is_empty() {
                    "print(\"\")".into()
                } else {
                    format!("print({})", parts.join(" + "))
                }
            }
            "endSong" => "song.finish()".into(),
            "restartSong" => "song.restart()".into(),
            "exitSong" => "song.quit()".into(),
            "startCountdown" => "song.start()".into(),
            "startDialogue" => format!("dialogue.start({}, #{{ music: {} }})", a!(0), a!(1, "none")),
            "keyJustPressed" | "keyPressed" | "keyReleased" => {
                let m = match n {
                    "keyJustPressed" => "just_pressed",
                    "keyPressed" => "pressed",
                    _ => "released",
                };
                if lit(0).is_some_and(|k| k.eq_ignore_ascii_case("space")) {
                    // The key itself, not a control.
                    return Some(format!("input.{}(\"space\")", match n {
                        "keyJustPressed" => "key_just",
                        "keyPressed" => "key",
                        _ => "key_released",
                    }));
                }
                let k = match lit(0) {
                    Some(k) => quote(&psych_control(&k)),
                    None => a!(0),
                };
                format!("input.{m}({k})")
            }
            "keyboardJustPressed" => format!("input.key_just({})", a!(0)),
            "keyboardPressed" => format!("input.key({})", a!(0)),
            "keyboardReleased" => format!("input.key_released({})", a!(0)),
            // Where the mouse is in what the camera shows, its zoom included.
            "getMouseX" | "getMouseY" => {
                let (axis, mid) = if n == "getMouseX" { ("x", 640) } else { ("y", 360) };
                format!("(({mid} + (input.mouse_{axis} - {mid}) / {}.zoom))", self.psych_cam(args.first()))
            }
            "mouseClicked" => format!("input.mouse_just({})", a!(0, "\"left\"")),
            "mousePressed" => format!("input.mouse({})", a!(0, "\"left\"")),
            "mouseReleased" => format!("input.mouse_released({})", a!(0, "\"left\"")),
            "getColorFromHex" | "getColorFromName" | "getColorFromString" | "FlxColor" => format!("hex({})", a!(0, "\"FFFFFF\"")),
            "callScript" => {
                let list = match args.get(2) {
                    Some(Expr::Table(fs)) if fs.iter().all(|f| matches!(f, Field::Pos(_))) => {
                        let vs: Vec<String> = fs.iter().map(|f| if let Field::Pos(e) = f { self.expr(e) } else { unreachable!() }).collect();
                        if vs.is_empty() { String::new() } else { format!(", [{}]", vs.join(", ")) }
                    }
                    None | Some(Expr::Nil) => String::new(),
                    Some(other) => format!(", {}", self.expr(other)),
                };
                format!("scripts.call_in({}, {}{list})", a!(0), a!(1))
            }
            "callOnLuas" | "callOnScripts" | "callOnHScript" => {
                let (f, list) = (a!(0), args.get(1));
                // Psych's "not this script" passes by the one loaded last, whoever
                // calls: scripts count on hearing themselves. Only a function
                // that calls its own name would never end.
                let own = lit(0).is_none_or(|f| self.in_func == f);
                if own && !matches!(args.get(3), Some(Expr::False)) {
                    let l = match list {
                        Some(Expr::Table(fs)) if fs.iter().all(|f| matches!(f, Field::Pos(_))) => {
                            let vs: Vec<String> = fs.iter().map(|f| if let Field::Pos(e) = f { self.expr(e) } else { unreachable!() }).collect();
                            format!("[{}]", vs.join(", "))
                        }
                        None | Some(Expr::Nil) => "[]".into(),
                        Some(other) => self.expr(other),
                    };
                    return Some(format!("scripts.call_others({f}, {l})"));
                }
                match list {
                    Some(Expr::Table(fs)) if fs.iter().all(|f| matches!(f, Field::Pos(_))) => {
                        let vs: Vec<String> = fs.iter().map(|f| if let Field::Pos(e) = f { self.expr(e) } else { unreachable!() }).collect();
                        if vs.is_empty() {
                            format!("scripts.call({f})")
                        } else {
                            format!("scripts.call({f}, {})", vs.join(", "))
                        }
                    }
                    None | Some(Expr::Nil) => format!("scripts.call({f})"),
                    Some(other) => {
                        let l = self.expr(other);
                        format!("scripts.call_with({f}, {l})")
                    }
                }
            }
            "stringStartsWith" => format!("{}.starts_with({})", self.call_helper("text_of", vec![a!(0)]), a!(1, "\"\"")),
            "stringEndsWith" => format!("{}.ends_with({})", self.call_helper("text_of", vec![a!(0)]), a!(1, "\"\"")),
            "stringSplit" => self.call_helper("split_text", vec![a!(0), a!(1, "\",\"")]),
            "stringTrim" => format!("{}.trim()", self.call_helper("text_of", vec![a!(0)])),
            "getDataFromSave" => format!("save.get({} + \"/\" + {}, {})", a!(0), a!(1), a!(2)),
            "setDataFromSave" => format!("save.set({} + \"/\" + {}, {})", a!(0), a!(1), a!(2)),
            "flushSaveData" => "save.flush()".into(),
            "eraseSaveData" => format!("save.remove_all({} + \"/\")", a!(0)),
            "getModSetting" => format!("mod.setting({})", a!(0)),
            // A song's chart is one file here, `songs/<song>/song.json`.
            "checkFileExists" if args.first().and_then(chart_song).is_some() => {
                let song = args.first().and_then(chart_song).expect("checked");
                let song = match song {
                    Expr::Str(s) => quote(&s),
                    e => self.expr(&e),
                };
                format!("file.exists(\"songs/\" + {} + \"/song.json\")", self.call_helper("text_of", vec![song]))
            }
            "checkFileExists" => format!("file.exists({})", a!(0)),
            "getTextFromFile" => format!("file.read({})", a!(0)),
            "directoryFileList" => self.call_helper("numbered", vec![format!("file.list({})", a!(0))]),
            "setSpriteShader" => format!("{}.shader = shader.load({})", self.psych_obj(&ex(0)), a!(1)),
            "removeSpriteShader" => format!("{}.shader = none", self.psych_obj(&ex(0))),
            "setShaderFloat" | "setShaderInt" | "setShaderBool" | "setShaderFloatArray" | "setShaderIntArray" | "setShaderBoolArray" | "setShaderSampler2D" => {
                let o = self.psych_obj(&ex(0));
                match lit(1) {
                    Some(u) if is_ident(&u) => format!("{o}.shader.{u} = {}", a!(2)),
                    _ => format!("set({o}.shader, {}, {})", a!(1), a!(2)),
                }
            }
            "getShaderFloat" | "getShaderInt" | "getShaderBool" | "getShaderFloatArray" | "getShaderIntArray" | "getShaderBoolArray" => {
                let o = self.psych_obj(&ex(0));
                match lit(1) {
                    Some(u) if is_ident(&u) => format!("{o}.shader.{u}"),
                    _ => format!("get({o}.shader, {})", a!(1)),
                }
            }
            // Another song from the mod isn't something a song can start; the one playing is.
            "loadSong" if args.is_empty() => "song.restart()".into(),
            "loadSong" => format!("song.load({}, {})", a!(0, "\"\""), a!(1)),
            "addLuaScript" | "addHScript" => {
                let path = match lit(0) {
                    Some(p) => quote(p.trim_start_matches("scripts/").trim_end_matches(".lua")),
                    None => self.call_helper("script_name", vec![a!(0)]),
                };
                format!("scripts.load({path})")
            }
            "callMethod" => {
                let (head, method) = lit(0).as_deref().and_then(|p| p.rsplit_once('.')).map(|(h, m)| (h.to_owned(), m.to_owned()))?;
                let o = self.psych_obj(&Expr::Str(head.clone()));
                let list: Vec<Expr> = match args.get(1) {
                    Some(Expr::Table(fs)) => fs.iter().filter_map(|f| if let Field::Pos(e) = f { Some(e.clone()) } else { None }).collect(),
                    _ => vec![],
                };
                match method.as_str() {
                    "snapToTarget" => "cam.snap()".into(),
                    "destroy" | "kill" => self.call_helper("remove_sprite", vec![o]),
                    "updateHitbox" => format!("{o}.update_size()"),
                    "screenCenter" => format!("{o}.center()"),
                    "dance" => format!("{o}.dance()"),
                    "playAnim" => {
                        let anim = list.first().map(|e| self.expr(e)).unwrap_or_else(|| "\"\"".into());
                        let force = list.get(1).map(|e| self.expr(e)).unwrap_or_else(|| "false".into());
                        format!("{o}.play({anim}, #{{ force: {force} }})")
                    }
                    _ => return None,
                }
            }
            "openCustomSubstate" => match args.get(1) {
                None => format!("screen.open({})", a!(0)),
                Some(Expr::False) => format!("screen.open({})", a!(0)),
                Some(_) => format!("screen.open({}, #{{ pause: {} }})", a!(0), a!(1)),
            },
            "closeCustomSubstate" => "screen.close()".into(),
            "insertToCustomSubstate" => format!("screen.add({})", self.psych_obj(&ex(0))),
            // Discord's line about the game: RM Engine writes its own.
            "changePresence" | "changeDiscordPresence" => "none".into(),
            "removeLuaScript" => format!("scripts.stop({})", a!(0)),
            "isRunning" => format!("scripts.running({})", a!(0)),
            "getRunningScripts" => "#{}".into(),
            "playsAsBF" => "true".into(),
            _ => return None,
        };
        Some(s)
    }

    /// A sound by tag; no tag is the music.
    fn psych_sound(&mut self, e: Option<&Expr>) -> String {
        match e {
            None | Some(Expr::Nil) => "sound.music_track".into(),
            Some(Expr::Str(s)) if s.is_empty() => "sound.music_track".into(),
            Some(other) => {
                let v = self.expr(other);
                format!("find({v})")
            }
        }
    }

    /// `getPropertyFromClass('flixel.FlxG', 'width')` and the like.
    pub(crate) fn class_prop(&mut self, set: bool, args: &[Expr]) -> String {
        let (Some(Expr::Str(class)), Some(Expr::Str(path))) = (args.first(), args.get(1)) else {
            // `'camera.' .. p`: the world camera's `p`.
            if let (Some(Expr::Str(c)), Some(Expr::Bin("..", a, p))) = (args.first(), args.get(1)) {
                if c.ends_with("FlxG") && matches!(&**a, Expr::Str(a) if a == "camera.") {
                    let k = self.kind(p);
                    let p = self.expr(p);
                    let path = format!("\"camGame.\" + {}", self.text(p, k));
                    return match args.get(2) {
                        Some(v) if set => {
                            let v = self.expr(v);
                            format!("set({path}, {v})")
                        }
                        _ => format!("get({path})"),
                    };
                }
            }
            self.note_unsupported("Psych `getPropertyFromClass` / `setPropertyFromClass` with a name only known while running");
            return "none".into();
        };
        let class = class.rsplit('.').next().unwrap_or(class);
        if (class, path.as_str()) == ("PlayState", "storyPlaylist") {
            return match args.get(2).filter(|_| set) {
                Some(Expr::Table(t)) if t.is_empty() => "song.playlist = []".into(),
                Some(v) => {
                    let v = self.expr(v);
                    format!("song.playlist = {}", self.call_helper("listed", vec![v]))
                }
                None => self.call_helper("numbered", vec!["song.playlist".into()]),
            };
        }
        // A retry counts as seen here anyway.
        if let (true, "PlayState", "seenCutscene", Some(Expr::True)) = (set, class, path.as_str(), args.get(2)) {
            return "none /* the engine remembers it for a retry */".into();
        }
        // Only for this mod's transition: ours has none between a week's songs.
        if let (true, "FlxTransitionableState", "skipNextTransIn" | "skipNextTransOut") = (set, class.rsplit('.').next().unwrap_or(class), path.as_str()) {
            return "none /* there's no screen wipe to skip here */".into();
        }
        // Sizes the mod's scripts change for each other.
        if let Some((name, was)) = match (class, path.as_str()) {
            ("PlayState", "daPixelZoom") => Some(("daPixelZoom", "6")),
            ("Note", "swagWidth") => Some(("swagWidth", "112.0")),
            _ => None,
        } {
            return match args.get(2).filter(|_| set) {
                Some(v) => {
                    let v = self.expr(v);
                    // Psych's notes are made after `onCreate`, at the size it leaves.
                    if name == "daPixelZoom" && self.in_func == "onCreate" {
                        return format!("shared.set(\"{name}\", {v}); strum.pixel_size = {v}");
                    }
                    format!("shared.set(\"{name}\", {v})")
                }
                None => format!("shared.get(\"{name}\", {was})"),
            };
        }
        if let (true, "ClientPrefs", Some(n)) = (set, class, option_named(&path)) {
            let v = args.get(2).map(|e| self.expr(e)).unwrap_or_else(|| "none".into());
            return format!("options.set(\"{n}\", {v})");
        }
        // Once the song is made, all it still hides is the ratings that pop up.
        if let (true, "ClientPrefs", "hideHud" | "data.hideHud") = (set, class, path.as_str()) {
            let v = args.get(2).map(|e| self.expr(e)).unwrap_or_else(|| "false".into());
            return format!("hud.show_ratings = !({v}); hud.show_combo = hud.show_ratings");
        }
        if let (false, "FlxG", Some(k)) = (set, class, path.strip_prefix("keys.")) {
            for (pre, f) in [("justPressed.", "key_just"), ("pressed.", "key"), ("justReleased.", "key_released")] {
                if let Some(k) = k.strip_prefix(pre) {
                    return format!("input.{f}(\"{}\")", k.to_lowercase());
                }
            }
        }
        let place = match (class, path.as_str()) {
            ("PlayState", "isPixelStage") if !set => "stage.pixel",
            ("PlayState", "SONG.needsVoices") if !set => "song.has_voices",
            ("PlayState" | "Playstate", "SONG.validScore") if !set => "true",
            ("Conductor", "offset") | ("ClientPrefs", "ratingOffset" | "data.ratingOffset") if !set => "0",
            ("FlxG", "elapsed") if !set => "screen.dt",
            ("FlxG", "game.ticks") if !set => "(screen.time * 1000.0)",
            ("ClientPrefs", "sickWindow" | "data.sickWindow") if !set => "45.0",
            ("ClientPrefs", "goodWindow" | "data.goodWindow") if !set => "90.0",
            ("ClientPrefs", "badWindow" | "data.badWindow") if !set => "135.0",
            ("FlxG", "drawFramerate" | "updateFramerate") => "options.framerate",
            ("FlxG", "width") => "screen.width",
            ("FlxG", "height") => "screen.height",
            ("FlxG", "mouse.x" | "mouse.screenX") => "input.mouse_x",
            ("FlxG", "mouse.y" | "mouse.screenY") => "input.mouse_y",
            ("FlxG", "mouse.visible") => "input.mouse_visible",
            ("FlxG", "mouse.justPressed") => "input.mouse_just(\"left\")",
            ("FlxG", "mouse.pressed") => "input.mouse(\"left\")",
            ("FlxG", "sound.music.volume") => "sound.music_track.volume",
            ("FlxG", "sound.music.time") => "(song.time * 1000.0)",
            ("FlxG", "sound.volume") => "sound.master_volume",
            ("FlxG", "fullscreen") => "screen.fullscreen",
            ("FlxG", "timeScale") => "song.rate",
            ("FlxG", "camera.zoom") => "cam.world.zoom",
            ("FlxG", "save.data.downScroll") => "options.downscroll",
            ("ClientPrefs", p) => match p.trim_start_matches("data.") {
                "downScroll" => "options.downscroll",
                "middleScroll" => "options.middlescroll",
                "flashing" => "options.flashing",
                "lowQuality" => "options.low_quality",
                "shaders" => "options.shaders",
                "framerate" => "options.framerate",
                "ghostTapping" => "options.ghost_tapping",
                "camZooms" => "options.camera_zoom",
                "noteOffset" => "options.offset",
                "globalAntialiasing" | "antialiasing" => "options.smooth",
                "hideHud" => "false",
                "noReset" => "options.no_reset",
                "splashAlpha" => "options.splash_alpha",
                "noteSplashes" => "(options.splash_alpha > 0)",
                "timeBarType" if !set => "\"Time Left\"",
                _ => "",
            },
            ("Conductor", "songPosition") => "(song.time * 1000.0)",
            ("Conductor", "bpm") => "song.bpm",
            ("Conductor", "crochet") => "(60000.0 / song.bpm)",
            ("Conductor", "stepCrochet") => "(15000.0 / song.bpm)",
            ("PlayState", "curStage" | "SONG.stage") => "stage.id",
            ("PlayState", "SONG.song") => "song.title",
            ("PlayState", "SONG.speed") => "song.speed",
            ("PlayState", "SONG.bpm") => "song.bpm",
            ("PlayState", "isStoryMode") => "song.story",
            ("PlayState", "storyDifficulty") => "song.difficulty_index",
            ("PlayState", "deathCounter") => "stats.deaths",
            ("PlayState", "seenCutscene") => "song.seen_cutscene",
            ("GameOverSubstate", "characterName") => "song.game_over_character",
            ("GameOverSubstate", "deathSoundName") => "song.game_over_sound",
            ("GameOverSubstate", "loopSoundName") => "song.game_over_music",
            ("GameOverSubstate", "endSoundName") => "song.game_over_end_sound",
            ("Lib", "application.window.title") | ("Application", "current.window.title") => "screen.title",
            // RM Engine draws no frame counter, so there's nothing to show or fade.
            ("Main", "fpsVar.visible" | "fpsVar.alpha") if set => return "none /* no frame counter in RM Engine */".into(),
            ("Main", "fpsVar.visible") => "false",
            _ => "",
        };
        if place.is_empty() {
            let why = format!("Psych `{}PropertyFromClass('{class}', '{path}')`", if set { "set" } else { "get" });
            self.note_unsupported(why.clone());
            return format!("none /* not converted: {} */", comment_safe(&why));
        }
        if set {
            let v = args.get(2).map(|e| self.expr(e)).unwrap_or_else(|| "none".into());
            if place == "(song.time * 1000.0)" {
                return format!("song.time = {v} / 1000.0");
            }
            if place.starts_with('(') || place.contains("(\"") || matches!(place, "false" | "true") {
                let why = format!("setting `{class}.{path}`");
                self.note_unsupported(why.clone());
                return format!("none /* not converted: {} = {} */", comment_safe(&why), comment_safe(&v));
            }
            format!("{place} = {v}")
        } else {
            place.to_owned()
        }
    }
}

/// Psych's control names (`keyJustPressed('left')`) → the Mixtape API's.
fn psych_control(k: &str) -> String {
    match k.to_ascii_lowercase().as_str() {
        "ui_left" => "ui_left".into(),
        "ui_right" => "ui_right".into(),
        "ui_up" => "ui_up".into(),
        "ui_down" => "ui_down".into(),
        "note_left" => "left".into(),
        "note_down" => "down".into(),
        "note_up" => "up".into(),
        "note_right" => "right".into(),
        other => other.to_owned(),
    }
}

/// Text that can sit inside a `/* */` comment.
/// The option `options.set` switches for one of Psych's `ClientPrefs`.
pub(crate) fn option_named(p: &str) -> Option<&'static str> {
    Some(match p.trim_start_matches("data.") {
        "downScroll" => "downscroll",
        "middleScroll" => "middlescroll",
        "ghostTapping" => "ghost_tapping",
        "camZooms" => "camera_zoom",
        "flashing" => "flashing",
        "lowQuality" => "low_quality",
        "shaders" => "shaders",
        "globalAntialiasing" | "antialiasing" => "smooth",
        "noReset" => "no_reset",
        _ => return None,
    })
}

pub(crate) fn comment_safe(s: &str) -> String {
    s.replace("*/", "* /").replace("/*", "/ *")
}

fn is_ident(s: &str) -> bool {
    !s.is_empty() && s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// When Psych calls each callback, as Mixtape API blocks: (callback,
/// phase, event, the call with the event's values, a condition on the event).
/// Returning `Function_Stop` from an `on` block cancels the event.
pub(crate) const BLOCKS: &[(&str, &str, &str, &str, &str)] = &[
    ("onCreate", "on", "load", "", ""),
    ("onUpdateScore", "on", "ready", "false", ""),
    ("onUpdateScore", "after", "note_hit", "false", "e.note.player"),
    ("onUpdateScore", "after", "note_miss", "true", "e.note.player"),
    ("onUpdateScore", "after", "press_miss", "true", ""),
    ("onCreatePost", "on", "ready", "", ""),
    ("onUpdate", "on", "update", "e.dt", ""),
    ("onUpdatePost", "after", "update", "e.dt", ""),
    ("onBeatHit", "on", "beat", "", ""),
    ("onStepHit", "on", "step", "", ""),
    ("onSectionHit", "on", "bar", "", ""),
    ("onSongStart", "on", "song_start", "", ""),
    ("onEndSong", "on", "song_end", "", ""),
    ("onNextDialogue", "on", "dialogue_line", "e.line", "e.line > 0"),
    ("onSkipDialogue", "on", "dialogue_skip", "e.line", ""),
    ("onStartCountdown", "on", "countdown", "", ""),
    ("onCountdownStarted", "after", "countdown", "", ""),
    ("onCountdownTick", "on", "countdown_tick", "e.tick", ""),
    ("onEvent", "on", "event", "e.name, e.params.value1, e.params.value2, e.time * 1000.0", ""),
    ("goodNoteHitPre", "on", "note_hit", "e.note, e.note.lane, or_empty(e.note.kind), false", "e.note.player"),
    ("goodNoteHit", "after", "note_hit", "e.note, e.note.lane, or_empty(e.note.kind), false", "e.note.player"),
    ("goodNoteHit", "after", "hold_tick", "e.note, e.note.lane, or_empty(e.note.kind), true", "e.note.player"),
    ("opponentNoteHitPre", "on", "note_hit", "e.note, e.note.lane, or_empty(e.note.kind), false", "!e.note.player"),
    ("opponentNoteHit", "after", "note_hit", "e.note, e.note.lane, or_empty(e.note.kind), false", "!e.note.player"),
    ("opponentNoteHit", "after", "hold_tick", "e.note, e.note.lane, or_empty(e.note.kind), true", "!e.note.player"),
    ("noteMiss", "after", "note_miss", "e.note, e.note.lane, or_empty(e.note.kind), false", "e.note.player"),
    // (Psych misses each piece of a trail; 1.0 only the note.)
    ("noteMiss", "after", "hold_miss", "e.note, e.note.lane, or_empty(e.note.kind), true", "e.note.player"),
    ("noteMissPress", "after", "press_miss", "e.lane", ""),
    ("onGhostTap", "after", "ghost_tap", "e.lane", ""),
    ("onKeyPress", "after", "key_press", "e.lane", ""),
    ("onKeyRelease", "after", "key_release", "e.lane", ""),
    ("onSpawnNote", "after", "note_spawn", "e.note, e.note.lane, or_empty(e.note.kind), false, e.note.time_ms", ""),
    // (Psych spawns a hold's trail as notes of their own.)
    ("onSpawnNote", "after", "note_spawn", "e.note.trail, e.note.lane, or_empty(e.note.kind), true, e.note.time_ms", "e.note.hold"),
    ("onPause", "on", "pause", "", ""),
    ("onResume", "after", "resume", "", ""),
    ("onGameOver", "on", "game_over", "", ""),
    ("onGameOverStart", "after", "game_over", "", ""),
    ("onGameOverConfirm", "on", "retry", "true", ""),
    ("onMoveCamera", "after", "camera_move", "focus_name(e.target)", ""),
    ("onDestroy", "on", "unload", "", ""),
    ("onCustomSubstateCreate", "on", "screen_open", "e.name", ""),
    ("onCustomSubstateCreatePost", "after", "screen_open", "e.name", ""),
    ("onCustomSubstateUpdate", "on", "screen_update", "e.name, e.dt", ""),
    ("onCustomSubstateUpdatePost", "after", "screen_update", "e.name, e.dt", ""),
    ("onCustomSubstateDestroy", "on", "screen_close", "e.name", ""),
];

/// Helpers the Mixtape API translation writes into a script (only those it uses).
pub(crate) const PSYCH_HELPERS: &[(&str, usize, &str, &[&str])] = &[
    (
        "difficulty_name",
        0,
        r#"
// The difficulty's name with a capital, as Psych writes it.
fn difficulty_name() {
    let d = "" + song.difficulty;
    if d.len() == 0 { return "Normal"; }
    d.slice(0, 1).to_upper() + d.slice(1, d.len())
}"#,
        &[],
    ),
    (
        "value_named",
        1,
        r#"
// One of the game's own values, by its Psych name.
fn value_named(name) {
    let v = #{ sicks: stats.sicks, goods: stats.goods, bads: stats.bads, shits: stats.shits, combo: stats.combo, health: stats.health, songScore: stats.score, songMisses: stats.misses, songHits: stats.hits }.get(name);
    if v != none { v } else { get(name) }
}"#,
        &[],
    ),
    (
        "script_name",
        1,
        r#"
// A script's name for `scripts.load`, from its path in the Psych mod.
fn script_name(path) {
    let mut p = "" + path;
    if p.starts_with("scripts/") { p = p.slice(8, p.len()); }
    if p.ends_with(".lua") { p = p.slice(0, p.len() - 4); }
    p
}"#,
        &[],
    ),
    (
        "remove_sprite",
        1,
        r#"
// Take a sprite away, if it's there.
fn remove_sprite(s) {
    if s != none {
        s.remove();
    }
}"#,
        &[],
    ),
    (
        "strum_sprite",
        2,
        r#"
// The sprite of an arrow of a script's own, at an arrow's size.
fn strum_sprite(x, y) {
    let s = sprite.load("", #{ x: x, y: y });
    s.scale = [0.694, 0.694];
    s
}"#,
        &[],
    ),
    (
        "strums_camera",
        1,
        r#"
// Show both strumlines' arrows on a camera.
fn strums_camera(c) {
    for line in [strum.opponent, strum.player] {
        for i in 0..line.keys { line.lane(i).camera = c; }
    }
}"#,
        &[],
    ),
    (
        "edge_of",
        2,
        r#"
// Where something is, by its left or top edge (a character's own x and y are its feet).
fn edge_of(o, axis) {
    if o == player || o == opponent || o == spectator {
        return if axis == "x" { o.left } else { o.top };
    }
    get(o, axis)
}"#,
        &[],
    ),
    (
        "put_edge",
        3,
        r#"
// Put something somewhere by its left or top edge (a character's own x and y are its feet).
fn put_edge(o, axis, v) {
    let person = o != none && (o == player || o == opponent || o == spectator);
    if person && axis == "x" {
        o.left = v;
    } else if person {
        o.top = v;
    } else {
        set(o, axis, v);
    }
}"#,
        &[],
    ),
    (
        "scale_actor",
        4,
        r#"
// Scale a character as Psych does: from its box's top left corner, or (not `fit`) its middle.
fn scale_actor(a, x, y, fit) {
    let l = a.left;
    let t = a.top;
    let w = a.width;
    let h = a.height;
    a.scale_x = x;
    a.scale_y = y;
    a.left = if fit { l } else { l - (a.width - w) / 2.0 };
    a.top = if fit { t } else { t - (a.height - h) / 2.0 };
    if fit {
        a.update_size();
    }
}"#,
        &[],
    ),
    (
        "scale_to",
        3,
        r#"
// Scale a sprite from its top left corner.
fn scale_to(s, x, y) {
    if s != none {
        s.scale = [x, y];
        s.update_size();
    }
}"#,
        &[],
    ),
    (
        "size_to",
        3,
        r#"
// Scale a sprite to a size, from its top left corner.
fn size_to(s, w, h) {
    if s != none {
        s.size(w, h);
        s.update_size();
    }
}"#,
        &[],
    ),
    (
        "text_size",
        3,
        r#"
// A text's size, with its letters a whole number of pixels wide.
fn text_size(t, n, letter) {
    if t == none { return; }
    t.size = n;
    let w = n * letter;
    t.spacing = if ("" + t.font).contains("vcr") { (w + 0.5).floor() - w } else { 0.0 };
}"#,
        &[],
    ),
    (
        "text_font",
        3,
        r#"
fn text_font(t, f, letter) {
    if t == none { return; }
    t.font = f;
    text_size(t, t.size, letter);
}"#,
        &["text_size"],
    ),
    (
        "tag_done",
        2,
        "// Tells every script that `tag` (as it is now) is over.
fn tag_done(callback, tag) {
    || { scripts.call(callback, tag); }
}",
        &[],
    ),
    (
        "timer_done",
        2,
        "// Tells every script about each go of the timer `tag` (as it is now).
fn timer_done(tag, loops) {
    |nth| { scripts.call(\"onTimerCompleted\", tag, loops, loops - nth - 1); }
}",
        &[],
    ),
    (
        "lane_in",
        2,
        "// A lane of one of Psych's strum groups, by the group's name.
fn lane_in(group, i) {
    if group == \"opponentStrums\" {
        return strum.opponent.lane(number_of(i).to_int());
    }
    if group == \"playerStrums\" {
        return strum.player.lane(number_of(i).to_int());
    }
    lane_at(i)
}",
        &["lane_at", "number_of"],
    ),
    (
        "lane_at",
        1,
        "// Psych's strumLineNotes member: 0-3 the opponent's lanes, 4-7 the player's.
fn lane_at(i) {
    let i = number_of(i).to_int();
    if i < strum.opponent.keys {
        return strum.opponent.lane(i);
    }
    strum.player.lane(i - strum.opponent.keys)
}",
        &["number_of"],
    ),
    (
        "note_at",
        1,
        "// A note: the one a note callback got, or the notes on screen by index.
fn note_at(i) {
    if type_of(i) == \"int\" || type_of(i) == \"float\" {
        let notes = strum.notes();
        let n = i.to_int();
        return if n >= 0 && n < notes.len() { notes[n] } else { none };
    }
    i
}",
        &[],
    ),
    (
        "frame_list",
        1,
        "// Psych's frame lists: \"0,1,2\" or a table.
fn frame_list(f) {
    let mut out = [];
    if type_of(f) == \"string\" {
        for p in f.split(\",\") {
            let n = p.trim().to_int();
            if n != none {
                out.push(n);
            }
        }
        return out;
    }
    if type_of(f) == \"map\" {
        let mut i = 1;
        while f.get(i) != none {
            out.push(number_of(f.get(i)).to_int());
            i += 1;
        }
    }
    out
}",
        &["number_of"],
    ),
    (
        "split_text",
        2,
        "// Text cut at `sep`: the pieces, counted from 1.
fn split_text(s, sep) {
    let mut t = #{};
    let mut i = 1;
    for p in text_of(s).split(sep) {
        t[i] = p;
        i += 1;
    }
    t
}",
        &["text_of"],
    ),
    (
        "listed",
        1,
        "// A table counted from 1 as a list.
fn listed(t) {
    let mut l = [];
    for p in numbered_items(t) {
        l.push(p[1]);
    }
    l
}",
        &["numbered_items"],
    ),
    (
        "numbered",
        1,
        "// A list as a map, counted from 1.
fn numbered(l) {
    if l == none {
        return none;
    }
    let mut t = #{};
    let mut i = 1;
    for p in l {
        t[i] = p;
        i += 1;
    }
    t
}",
        &[],
    ),
    (
        "slot_named",
        1,
        "// Psych's character names → slots.
fn slot_named(c) {
    if c == \"boyfriend\" || c == \"bf\" {
        return \"player\";
    }
    if c == \"gf\" || c == \"girlfriend\" {
        return \"spectator\";
    }
    \"opponent\"
}",
        &[],
    ),
    (
        "focus_name",
        1,
        "// A camera target as Psych names it.
fn focus_name(t) {
    if t == \"player\" {
        return \"boyfriend\";
    }
    if t == \"spectator\" {
        return \"gf\";
    }
    \"dad\"
}",
        &[],
    ),
    (
        "or_empty",
        1,
        "// none as an empty string.
fn or_empty(v) {
    if v == none {
        return \"\";
    }
    v
}",
        &[],
    ),
];

/// The x or y of a tag only known while running (`find(tag).x`): it may name
/// one of the characters, whose own x and y are where their feet are.
fn tag_place(s: &str) -> Option<(String, String)> {
    let (o, f) = split_find(s).filter(|_| s.starts_with("find("))?;
    let inner = o.strip_prefix("find(")?.strip_suffix(')')?;
    let word = inner.len() > 1 && inner.starts_with('"') && inner[1..].find('"') == Some(inner.len() - 2);
    (!word && matches!(f, "x" | "y")).then(|| (o.to_owned(), quote(f)))
}

/// `find(x).a.b` → (`find(x)`, `a.b`): the object part ends at the `)` that
/// closes `find(`.
fn split_find(s: &str) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    let mut in_str = false;
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if in_str {
            if c == b'\\' {
                i += 1;
            } else if c == b'"' {
                in_str = false;
            }
        } else if c == b'"' {
            in_str = true;
        } else if c == b'(' {
            depth += 1;
        } else if c == b')' {
            depth -= 1;
            if depth == 0 {
                let rest = &s[i + 1..];
                return rest.strip_prefix('.').filter(|r| r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')).map(|r| (&s[..=i], r));
            }
        }
        i += 1;
    }
    None
}

/// Whether an expression has `getProperty('songName')` in it.
fn asks_song_name(e: &Expr) -> bool {
    match e {
        Expr::Bin(_, a, b) => asks_song_name(a) || asks_song_name(b),
        Expr::Paren(a) => asks_song_name(a),
        Expr::Call(f, args) => matches!((&**f, &args[..]), (Expr::Name(n), [Expr::Str(p)]) if n == "getProperty" && p == "songName"),
        _ => false,
    }
}

fn title_for_song_name(e: &mut Expr) {
    match e {
        Expr::Bin(_, a, b) => {
            title_for_song_name(a);
            title_for_song_name(b);
        }
        Expr::Paren(a) => title_for_song_name(a),
        Expr::Call(..) if asks_song_name(e) => *e = Expr::Name("songName".into()),
        _ => {}
    }
}

/// Whether a worked-out property name has no `.` in what's written of it.
fn one_word(e: &Expr) -> bool {
    match e {
        Expr::Str(s) => !s.contains('.') && !s.contains('['),
        Expr::Bin("..", a, b) => one_word(a) && one_word(b),
        Expr::Paren(a) => one_word(a),
        _ => true,
    }
}

/// The song in `'data/' .. song .. '/' .. song .. '.json'` (or that path in one string).
fn chart_song(e: &Expr) -> Option<Expr> {
    fn flat<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
        match e {
            Expr::Bin("..", a, b) => {
                flat(a, out);
                flat(b, out);
            }
            other => out.push(other),
        }
    }
    if let Expr::Str(p) = e {
        let (dir, file) = p.strip_prefix("data/")?.strip_suffix(".json")?.split_once('/')?;
        return (dir == file).then(|| Expr::Str(dir.into()));
    }
    let mut parts = vec![];
    flat(e, &mut parts);
    match parts[..] {
        [Expr::Str(a), Expr::Name(x), Expr::Str(b), Expr::Name(y), Expr::Str(c)] if a == "data/" && b == "/" && c == ".json" && x == y => Some(Expr::Name(x.clone())),
        _ => None,
    }
}
