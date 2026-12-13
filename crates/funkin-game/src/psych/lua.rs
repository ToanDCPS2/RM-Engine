//! A Psych mod's Lua scripts → Mixtape, through `lua2tape`.
//!
//! Each script becomes `scripts/psych/<its path>.tape` in the new mod: a class
//! extending the engine's `PsychLua` (`psych/PsychLua.tape`), on only where
//! Psych runs it: `data/<song>/` scripts in that song, `stages/<id>.lua` on
//! that stage, `characters/<id>.lua` with that character, custom events and
//! note types in the songs whose charts use them, and `scripts/` everywhere.
//! A Lua stage's sprites are also built as stage props (`stage.rs`); its
//! script picks those up by tag instead of making them again.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use lua2tape::Scope;

use super::chart::SongSource;
use super::{walk, write_text, Ctx};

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
        let events = s.reference.events.iter().chain(s.events.iter().flat_map(|e| e.events.iter()));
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

/// Translate the scripts; returns how many were translated.
pub fn convert(ctx: &mut Ctx, scripts: &[(String, Scope)]) -> usize {
    let mut done = 0;
    for (rel, scope) in scripts {
        let path = ctx.src.join(rel);
        let text = match fs::read(&path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                ctx.note("Lua scripts", format!("{rel}: {e}"));
                continue;
            }
        };
        match lua2tape::translate(&text, rel, scope) {
            Ok(t) => {
                let out = ctx.out.join("scripts/psych").join(format!("{}.tape", &rel[..rel.len() - 4]));
                if let Err(e) = write_text(&out, &t.tape) {
                    ctx.note("Lua scripts", format!("{rel}: {e}"));
                    continue;
                }
                done += 1;
                let mut line = format!("{rel}: translated");
                if !t.callbacks.is_empty() {
                    line.push_str(&format!("; callbacks {}", t.callbacks.iter().cloned().collect::<Vec<_>>().join(", ")));
                }
                if !t.api.is_empty() {
                    line.push_str(&format!("; uses {}", t.api.iter().cloned().collect::<Vec<_>>().join(", ")));
                }
                ctx.note("Lua scripts", line);
                if !t.unsupported.is_empty() {
                    ctx.note("Lua scripts", format!("{rel}: not supported yet (skipped when it runs): {}", t.unsupported.iter().cloned().collect::<Vec<_>>().join(", ")));
                }
            }
            Err(e) => ctx.note("Lua scripts", format!("{rel}: not translated: {e}")),
        }
    }
    done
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
    use super::*;

    #[test]
    fn roles_from_lua() {
        let lua = "addCharacterToList('bigrascal', 'dad');\naddCharacterToList(\"legacyDeath\", 'bf')\nsetPropertyFromClass('GameOverSubstate', 'characterName', 'DTDeath'); --x\nmyaddCharacterToList('no', 'bf')\naddCharacterToList(name, 'bf')";
        let r: Vec<(String, super::super::Role)> = character_roles(lua);
        assert_eq!(r, vec![("bigrascal".into(), super::super::Role::Opponent), ("legacyDeath".into(), super::super::Role::Player), ("DTDeath".into(), super::super::Role::Player)]);
    }
}
