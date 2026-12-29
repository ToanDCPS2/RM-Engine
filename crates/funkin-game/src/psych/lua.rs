//! A Psych mod's Lua scripts → Mixtape, through `lua2tape`.
//!
//! Each script becomes a plain Mixtape API script next to what it belongs to,
//! so it runs where Psych runs it: `data/<song>/x.lua` → `songs/<song>/x.tape`,
//! `stages/<id>.lua` → `stages/<id>/`, `characters/<id>.lua` → `characters/<id>/`,
//! `custom_events/<e>.lua` → `events/<e>/` and `custom_notetypes/<n>.lua` →
//! `notes/<n>/` (in the songs whose charts use them), and `scripts/x.lua` →
//! `shared/scripts/` (every song). Scripts only `addLuaScript` loads go to
//! `shared/scripts/added/`, where nothing runs them by itself.
//! A Lua stage's sprites are also built as stage props (`stage.rs`); its
//! script picks those up by tag instead of making them again.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use lua2tape::Scope;

use super::chart::SongSource;
use super::{walk, Ctx};

/// The Lua scripts of the mod at `src`, as (path in the mod, scope).
pub fn find(src: &Path, songs: &[SongSource]) -> Vec<(String, Scope)> {
    find_ext(src, songs, ".lua")
}

/// The scripts ending in `ext` (`.lua`, or HScript's `.hx`), placed as
/// Psych runs them.
pub fn find_ext(src: &Path, songs: &[SongSource], ext: &str) -> Vec<(String, Scope)> {
    let mut out = vec![];
    let lua = |rel: &str| rel.to_lowercase().ends_with(ext);
    // Which songs use each event and note type.
    let mut uses: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for s in songs {
        let events = s.charts.iter().flat_map(|(_, c)| c.events.iter()).chain(s.events.iter().flat_map(|e| e.events.iter()));
        for (_, name, _, _) in events {
            uses.entry(format!("e:{name}")).or_default().insert(s.id.clone());
        }
        for (_, c) in &s.charts {
            for k in c.note_types() {
                uses.entry(format!("n:{k}")).or_default().insert(s.id.clone());
            }
        }
    }
    // Psych runs `scripts/*.lua` itself; deeper ones only by `addLuaScript`.
    for rel in walk(&src.join("scripts")).into_iter().filter(|r| lua(r)) {
        out.push((format!("scripts/{rel}"), if rel.contains('/') { Scope::Added } else { Scope::Global }));
    }
    for rel in walk(&src.join("data")).into_iter().filter(|r| lua(r)) {
        // `data/<song>/x.lua`; anything deeper or at the top isn't a song script.
        let parts: Vec<&str> = rel.split('/').collect();
        if parts.len() == 2 {
            out.push((format!("data/{rel}"), Scope::Song(parts[0].to_lowercase())));
        }
    }
    for (dir, kind) in [("stages", 's'), ("characters", 'c'), ("custom_events", 'e'), ("custom_notetypes", 'n')] {
        for rel in walk(&src.join(dir)).into_iter().filter(|r| lua(r) && !r.contains('/')) {
            let stem = rel[..rel.len() - ext.len()].to_owned();
            let scope = match kind {
                's' => Scope::Stage(stem),
                'c' => Scope::Character(stem),
                _ => {
                    let songs: Vec<String> = uses.get(&format!("{kind}:{stem}")).map(|s| s.iter().cloned().collect()).unwrap_or_default();
                    if songs.is_empty() {
                        // Psych loads it only for a chart that uses it.
                        continue;
                    }
                    Scope::Songs(songs)
                }
            };
            out.push((format!("{dir}/{rel}"), scope));
        }
    }
    // Any other Lua file in the mod may still be `addLuaScript`ed by path.
    for rel in walk(src).into_iter().filter(|r| lua(r)) {
        if !out.iter().any(|(p, _)| p.eq_ignore_ascii_case(&rel)) && !rel.to_lowercase().starts_with("custom_events/") && !rel.to_lowercase().starts_with("custom_notetypes/") {
            out.push((rel, Scope::Added));
        }
    }
    out
}

/// Scripts many mods share that reach into the engine from Haxe, by a line
/// only they have, and the same thing written for RM Engine.
const SHARED: &[(&str, &str)] = &[(
    "MID-SONG VIDEO BY TECHNIKTIL",
    r#"// A video over the stage and under the arrows, mid-song. The event's
// value 1 is the video's name, or "destroy" to end it early.
let mut playing = none;

fn end_video() {
    if playing != none {
        playing.visible = false;
        playing.remove();
        playing = none;
    }
}

on event(e) {
    if e.name != "video" {
        return;
    }
    end_video();
    if e.params.value1 != "destroy" {
        playing = video.sprite(e.params.value1, #{ camera: cam.hud, front: false, size: [1280, 720] });
    }
}
"#,
)];

/// How wide a font's letters are, as a part of its size: 0 when they aren't
/// all the same, None without the font.
pub fn letter_width(path: &std::path::Path) -> Option<f64> {
    let bytes = fs::read(path).ok()?;
    let f = ttf_parser::Face::parse(&bytes, 0).ok()?;
    let widths: std::collections::BTreeSet<u16> = "iWm.0a ".chars().filter_map(|c| f.glyph_hor_advance(f.glyph_index(c)?)).collect();
    let one = widths.first().filter(|_| widths.len() == 1);
    Some(one.map_or(0.0, |w| (*w as f64 / f.units_per_em().max(1) as f64 * 100000.0).round() / 100000.0))
}

/// Animations a script adds under a name its sheet only has in other capitals:
/// Psych finds none, so the picture stays still. (sheet, prefix, the sheet's own).
fn wrong_capitals(src: &str, sheet: impl Fn(&str) -> Option<String>) -> Vec<(String, String, String)> {
    // Only what's written out in full, by its first arguments.
    let calls = |f: &str| -> Vec<Vec<String>> {
        src.lines()
            .map(|l| l.split("--").next().unwrap_or(""))
            .filter_map(|l| l.trim_start().strip_prefix(f)?.trim_start().strip_prefix('('))
            .map(|a| a.split(',').map(|x| x.trim().trim_end_matches(')')).map(|x| x.strip_prefix(['\'', '"']).and_then(|x| x.strip_suffix(['\'', '"'])).unwrap_or("").to_owned()).collect())
            .collect()
    };
    let sprites = calls("makeAnimatedLuaSprite");
    let mut out = vec![];
    for a in calls("addAnimationByPrefix").into_iter().chain(calls("addAnimationByIndices")) {
        let (Some(tag), Some(prefix)) = (a.first().filter(|t| !t.is_empty()), a.get(2).filter(|p| !p.is_empty())) else { continue };
        // (A name used for two sprites could be either.)
        let mut of = sprites.iter().filter(|s| s.first() == Some(tag));
        let (Some(s), None) = (of.next(), of.next()) else { continue };
        let Some(xml) = s.get(1).filter(|p| !p.is_empty()).and_then(|p| sheet(p)) else { continue };
        let names: Vec<&str> = xml.split("name=\"").skip(1).filter_map(|n| n.split('"').next()).collect();
        if names.iter().any(|n| n.starts_with(prefix.as_str())) {
            continue;
        }
        if let Some(n) = names.iter().find(|n| n.to_lowercase().starts_with(&prefix.to_lowercase())) {
            let own = n.chars().take(prefix.chars().count()).collect();
            out.push((s[1].clone(), prefix.clone(), own));
        }
    }
    out
}

/// Translate the scripts; returns how many were translated.
pub fn convert(ctx: &mut Ctx, scripts: &[(String, Scope)]) -> usize {
    let mut done = 0;
    // What the mod's scripts share (the objects behind `setVar` names).
    let texts: Vec<String> = scripts.iter().filter_map(|(rel, _)| fs::read(ctx.src.join(rel)).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).collect();
    let mut shared = lua2tape::hx_native::Shared::scan(texts.iter().map(|t| t.as_str()));
    shared.vcr = letter_width(&ctx.src.join("fonts/vcr.ttf"));
    let shared = std::rc::Rc::new(shared);
    for (rel, scope) in scripts {
        let path = ctx.src.join(rel);
        let text = match fs::read(&path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                ctx.note("Lua scripts", format!("{rel}: {e}"));
                continue;
            }
        };
        if let Some((_, tape)) = SHARED.iter().find(|(line, _)| text.contains(line)) {
            ctx.rm_writes.push((rm_place(rel, scope), format!("// {rel}: a Psych Engine Lua script, written for RM Engine.\n{tape}").into_bytes()));
            ctx.note("Lua scripts", format!("{rel}: translated (a script RM Engine knows)"));
            done += 1;
            continue;
        }
        match lua2tape::translate_in(&text, rel, scope, &shared) {
            Ok(t) => {
                let dest = rm_place(rel, scope);
                ctx.rm_writes.push((dest, t.tape.into_bytes()));
                done += 1;
                let mut line = format!("{rel}: translated");
                if !t.callbacks.is_empty() {
                    line.push_str(&format!("; callbacks {}", t.callbacks.iter().cloned().collect::<Vec<_>>().join(", ")));
                }
                if !t.api.is_empty() {
                    line.push_str(&format!("; uses {}", t.api.iter().cloned().collect::<Vec<_>>().join(", ")));
                }
                ctx.note("Lua scripts", line);
                let sheet = |p: &str| ctx.mod_image(p, "xml").and_then(|p| fs::read_to_string(p).ok());
                for (image, wrong, own) in wrong_capitals(&text, sheet) {
                    ctx.note(super::MOD_BUGS, format!("{rel}: it plays \"{wrong}\" from {image}, which only has \"{own}\" (capitals count), so that picture never moves"));
                }
                for b in &t.mod_bugs {
                    ctx.note(super::MOD_BUGS, format!("{rel}: {b}"));
                }
                if !t.unsupported.is_empty() {
                    ctx.note("Lua scripts", format!("{rel}: not supported yet (skipped when it runs): {}", t.unsupported.iter().cloned().collect::<Vec<_>>().join(", ")));
                }
            }
            Err(e) => ctx.note("Lua scripts", format!("{rel}: not translated: {e}")),
        }
    }
    done
}

/// Where a script goes in the RM mod (see the module docs).
pub fn rm_place(rel: &str, scope: &Scope) -> String {
    let stem = rel.rsplit('/').next().unwrap_or(rel);
    let stem = stem.rsplit_once('.').map_or(stem, |(s, _)| s);
    let dir = rel.split('/').next().unwrap_or("").to_lowercase();
    match scope {
        Scope::Song(s) => format!("songs/{s}/{stem}.tape"),
        Scope::Stage(s) => format!("stages/{s}/{stem}.tape"),
        Scope::Character(c) => format!("characters/{c}/{stem}.tape"),
        Scope::Songs(_) if dir == "custom_notetypes" => format!("notes/{stem}/{stem}.tape"),
        Scope::Songs(_) => format!("events/{stem}/{stem}.tape"),
        Scope::Global => format!("shared/scripts/{stem}.tape"),
        Scope::Added => {
            let r = rel.strip_prefix("scripts/").unwrap_or(rel);
            format!("shared/scripts/added/{}.tape", r.rsplit_once('.').map_or(r, |(s, _)| s))
        }
    }
}

/// The string arguments of each call to `func` in Lua source (calls whose
/// arguments aren't all plain strings are skipped).
fn string_calls(text: &str, func: &str) -> Vec<Vec<String>> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(i) = rest.find(func) {
        let before = rest[..i].chars().next_back();
        rest = &rest[i + func.len()..];
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let Some(args) = rest.trim_start().strip_prefix('(') else { continue };
        let mut list = vec![];
        let mut s = args.trim_start();
        let ok = loop {
            let Some(q) = s.chars().next().filter(|c| *c == '\'' || *c == '"') else { break false };
            let Some(end) = s[1..].find(q) else { break false };
            list.push(s[1..1 + end].to_owned());
            s = s[end + 2..].trim_start();
            match s.chars().next() {
                Some(',') => s = s[1..].trim_start(),
                Some(')') => break true,
                _ => break false,
            }
        };
        if ok {
            out.push(list);
        }
    }
    out
}

/// Characters a script brings in and the slot each takes: `addCharacterToList(name, type)`
/// (Psych's types: `bf`/`boyfriend`/0, `dad`/1, `gf`/`girlfriend`/2) and the game over's
/// `GameOverSubstate.characterName` (the player's place).
pub fn character_roles(text: &str) -> Vec<(String, super::Role)> {
    use super::Role;
    let mut out = vec![];
    for a in string_calls(text, "addCharacterToList") {
        let Some(name) = a.first().filter(|n| !n.trim().is_empty()) else { continue };
        let role = match a.get(1).map(|t| t.trim().to_lowercase()).as_deref() {
            Some("dad" | "opponent" | "1") => Role::Opponent,
            Some("gf" | "girlfriend" | "2") => Role::Girlfriend,
            _ => Role::Player,
        };
        out.push((name.trim().to_owned(), role));
    }
    for a in string_calls(text, "setPropertyFromClass") {
        if let [cls, field, name] = a.as_slice() {
            if cls.ends_with("GameOverSubstate") && field == "characterName" && !name.trim().is_empty() {
                out.push((name.trim().to_owned(), Role::Player));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn capitals_of_a_sheets_names() {
        let sheet = |_: &str| Some("<SubTexture name=\"BlockIdle0000\"/><SubTexture name=\"walk0000\"/>".to_owned());
        let src = "makeAnimatedLuaSprite('a','x/block',0,0)\naddAnimationByPrefix('a','bop','blockIdle',24)\naddAnimationByPrefix('a','w','walk',24)\naddAnimationByPrefix('a','n','gone',24)";
        assert_eq!(super::wrong_capitals(src, sheet), vec![("x/block".to_owned(), "blockIdle".to_owned(), "BlockIdle".to_owned())]);
    }

    use super::*;

    #[test]
    fn roles_from_lua() {
        let lua = "addCharacterToList('bigrascal', 'dad');\naddCharacterToList(\"legacyDeath\", 'bf')\nsetPropertyFromClass('GameOverSubstate', 'characterName', 'DTDeath'); --x\nmyaddCharacterToList('no', 'bf')\naddCharacterToList(name, 'bf')";
        let r: Vec<(String, super::super::Role)> = character_roles(lua);
        assert_eq!(r, vec![("bigrascal".into(), super::super::Role::Opponent), ("legacyDeath".into(), super::super::Role::Player), ("DTDeath".into(), super::super::Role::Player)]);
    }
}
