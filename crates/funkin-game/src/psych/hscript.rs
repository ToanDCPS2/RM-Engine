//! A Psych mod's HScript (`.hx`) scripts → Mixtape API scripts
//! ([`lua2tape::hx_native`]), and the splitter Codename's scripts go through
//! (`codename/hscript.rs`).

use std::fs;

use hx2tape::lexer::{Tok, Token};
use lua2tape::Scope;

use super::Ctx;

#[derive(Debug)]
pub(crate) enum Item {
    Import(String),
    /// (name, tokens from `function` to the end, parameter count)
    Func(String, std::ops::Range<usize>, usize),
    Var(String, Option<std::ops::Range<usize>>),
    Stmt(std::ops::Range<usize>),
}

pub(crate) fn is(t: &Token, op: &str) -> bool {
    matches!(&t.tok, Tok::Op(o) if *o == op)
}

pub(crate) fn ident(t: &Token) -> Option<&str> {
    if let Tok::Ident(s) = &t.tok {
        Some(s)
    } else {
        None
    }
}

/// The index just past the bracket matching the one at `i`.
pub(crate) fn matching(toks: &[Token], i: usize) -> usize {
    let mut depth = 0;
    let mut j = i;
    while j < toks.len() {
        if ["(", "[", "{"].iter().any(|o| is(&toks[j], o)) {
            depth += 1;
        } else if [")", "]", "}"].iter().any(|o| is(&toks[j], o)) {
            depth -= 1;
            if depth == 0 {
                return j + 1;
            }
        }
        j += 1;
    }
    toks.len()
}

/// Where the expression or statement starting at `i` ends: at a `;` (or
/// `,` when `comma`) outside brackets, or after a block that isn't followed
/// by more of the same statement.
fn statement_end(toks: &[Token], mut i: usize, comma: bool) -> usize {
    while i < toks.len() && !matches!(toks[i].tok, Tok::Eof) {
        let t = &toks[i];
        if is(t, ";") || (comma && is(t, ",")) {
            return i;
        }
        if is(t, "(") || is(t, "[") {
            i = matching(toks, i);
            continue;
        }
        if is(t, "{") {
            i = matching(toks, i);
            let next = toks.get(i);
            let more = next.is_some_and(|n| {
                matches!(ident(n), Some("else" | "catch" | "while")) || matches!(&n.tok, Tok::Op(o) if *o != "{" && *o != "}")
            });
            if !more {
                return i;
            }
            continue;
        }
        i += 1;
    }
    i
}

pub(crate) fn split(toks: &[Token]) -> Vec<Item> {
    let mut out = vec![];
    let mut i = 0;
    while i < toks.len() && !matches!(toks[i].tok, Tok::Eof) {
        let t = &toks[i];
        if is(t, ";") || matches!(t.tok, Tok::Meta(_)) {
            i += 1;
            continue;
        }
        // `inline function`, `public static var`: the same without them here.
        let modifier = |t: &Token| matches!(ident(t), Some("inline" | "public" | "private" | "static" | "override" | "dynamic"));
        if modifier(t) && toks.get(i + 1).is_some_and(|n| modifier(n) || matches!(ident(n), Some("function" | "var" | "final"))) {
            i += 1;
            continue;
        }
        match ident(t) {
            Some("import" | "using" | "package") => {
                let kw = ident(t).unwrap_or("").to_owned();
                let mut path = String::new();
                i += 1;
                while i < toks.len() && !is(&toks[i], ";") && !matches!(toks[i].tok, Tok::Eof) {
                    match &toks[i].tok {
                        Tok::Ident(s) => path.push_str(s),
                        Tok::Op(o) => path.push_str(o),
                        _ => {}
                    }
                    i += 1;
                }
                if kw == "import" {
                    out.push(Item::Import(path));
                }
            }
            Some("function") if toks.get(i + 1).and_then(ident).is_some() && toks.get(i + 2).is_some_and(|t| is(t, "(")) => {
                let name = ident(&toks[i + 1]).unwrap_or("").to_owned();
                let close = matching(toks, i + 2);
                // Parameters: names at depth 1 after `(` or `,`.
                let mut params = 0;
                let mut depth = 0;
                for (k, p) in toks[i + 2..close].iter().enumerate() {
                    if ["(", "[", "{"].iter().any(|o| is(p, o)) {
                        depth += 1;
                    } else if [")", "]", "}"].iter().any(|o| is(p, o)) {
                        depth -= 1;
                    } else if depth == 1 && ident(p).is_some() {
                        let prev = &toks[i + 2 + k - 1];
                        if is(prev, "(") || is(prev, ",") || is(prev, "?") {
                            params += 1;
                        }
                    }
                }
                // The body: a block, or an expression up to `;`
                // (`function f() FlxTween.tween(x, {alpha: 0}, 1);`), after
                // the return type if it has one.
                let mut j = close;
                if toks.get(j).is_some_and(|t| is(t, ":")) {
                    j += 1;
                    let mut angle = 0;
                    while j < toks.len() {
                        let t = &toks[j];
                        if is(t, "<") {
                            angle += 1;
                        } else if is(t, ">") {
                            angle -= 1;
                        } else if is(t, ">>") {
                            angle -= 2;
                        } else if angle <= 0 && !(ident(t).is_some() || is(t, ".")) {
                            break;
                        }
                        j += 1;
                        if angle <= 0 && j < toks.len() && ident(&toks[j - 1]).is_some() && ident(&toks[j]).is_some() {
                            break;
                        }
                    }
                }
                let end = if j < toks.len() && is(&toks[j], "{") {
                    matching(toks, j)
                } else {
                    // Up to and with its `;`; a body ending in a block (`if (x) {...}`) has none.
                    let e = statement_end(toks, j, false);
                    if toks.get(e).is_some_and(|t| is(t, ";")) { e + 1 } else { e.min(toks.len()) }
                };
                out.push(Item::Func(name, i..end, params));
                i = end;
            }
            Some("var" | "final") => {
                i += 1;
                loop {
                    let Some(name) = toks.get(i).and_then(ident) else { break };
                    let name = name.to_owned();
                    i += 1;
                    // `: Type`
                    if toks.get(i).is_some_and(|t| is(t, ":")) {
                        let mut angle = 0;
                        while i < toks.len() {
                            let t = &toks[i];
                            if is(t, "<") {
                                angle += 1;
                            } else if is(t, ">") {
                                angle -= 1;
                            } else if angle <= 0 && (is(t, "=") || is(t, ",") || is(t, ";")) {
                                break;
                            }
                            i += 1;
                        }
                    }
                    let init = if toks.get(i).is_some_and(|t| is(t, "=")) {
                        let start = i + 1;
                        let end = statement_end(toks, start, true);
                        i = end;
                        Some(start..end)
                    } else {
                        None
                    };
                    out.push(Item::Var(name, init));
                    if toks.get(i).is_some_and(|t| is(t, ",")) {
                        i += 1;
                        continue;
                    }
                    break;
                }
            }
            _ => {
                let end = statement_end(toks, i, false);
                let end = if end < toks.len() && is(&toks[end], ";") { end + 1 } else { end.max(i + 1) };
                out.push(Item::Stmt(i..end));
                i = end;
            }
        }
    }
    out
}

/// Source text for tokens `r`, with names renamed.
pub(crate) fn text(src: &str, toks: &[Token], r: std::ops::Range<usize>, rename: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut line = toks.get(r.start).map_or(0, |t| t.line);
    for k in r {
        let t = &toks[k];
        if matches!(t.tok, Tok::Eof) {
            break;
        }
        // The source's own spacing (unless `#if` left something out there).
        if !out.is_empty() {
            let gap = &src[toks[k - 1].end..t.start];
            if !gap.contains('#') && gap.len() < 400 {
                out.push_str(gap);
            } else if t.line != line {
                out.push('\n');
            } else {
                out.push(' ');
            }
        }
        line = t.line;
        let raw = &src[t.start..t.end];
        if let Tok::Ident(n) = &t.tok {
            let after_dot = k > 0 && (is(&toks[k - 1], ".") || is(&toks[k - 1], "?."));
            // `{name: v}` keys stay.
            let key = k > 0 && (is(&toks[k - 1], "{") || is(&toks[k - 1], ",")) && toks.get(k + 1).is_some_and(|t| is(t, ":"));
            if !after_dot && !key {
                if let Some(r) = rename(n) {
                    out.push_str(&r);
                    continue;
                }
            }
        }
        out.push_str(raw);
    }
    out
}

pub(crate) fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Well-known scripts that copy V-Slice's own events and camera functions into
/// Psych: words that tell the script, and the events it runs. The engine has
/// the originals, so the chart uses those and the script isn't needed.
const COPIES: &[(&[&str], &[&str])] = &[
    (&["'FocusCamera'", "function tweenCameraToPosition(", "function getFollowCharacter("], &["FocusCamera", "ZoomCamera", "SetCameraBop"]),
    (&["'ScrollSpeed'", "function tweenScrollSpeed("], &["ScrollSpeed"]),
    (&["'SetHealthIcon'", "function configureIcon("], &["SetHealthIcon"]),
];

/// The V-Slice events this script is a copy of (none for any other script).
pub fn copied_events(src: &str) -> &'static [&'static str] {
    COPIES.iter().find(|(words, _)| words.iter().all(|w| src.contains(w))).map_or(&[], |(_, ev)| ev)
}

/// Translate the `.hx` scripts; returns how many were translated.
pub fn convert(ctx: &mut Ctx, scripts: &[(String, Scope)]) -> usize {
    let mut done = 0;
    // (Scripts the engine does by itself share nothing.)
    let texts: Vec<String> = scripts.iter().filter_map(|(rel, _)| fs::read(ctx.src.join(rel)).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).filter(|t| copied_events(t).is_empty()).collect();
    let mut shared = lua2tape::hx_native::Shared::scan(texts.iter().map(|t| t.as_str()));
    shared.vcr = super::lua::letter_width(&ctx.src.join("fonts/vcr.ttf"));
    for (rel, scope) in scripts {
        let path = ctx.src.join(rel);
        let text = match fs::read(&path) {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(e) => {
                ctx.note("HScript", format!("{rel}: {e}"));
                continue;
            }
        };
        // A script that only gives Lua a `makeVideoSprite` (VideoSpriteHandler):
        // the converted scripts use `video.sprite`, which is built in.
        if text.matches("createGlobalCallback(").count() == 1 && (text.contains("createGlobalCallback('makeVideoSprite'") || text.contains("createGlobalCallback(\"makeVideoSprite\"")) {
            ctx.note("HScript", format!("{rel}: not needed; videos play with video.sprite"));
            continue;
        }
        let copied = copied_events(&text);
        if !copied.is_empty() {
            ctx.note("HScript", format!("{rel}: not needed; the chart uses the engine's own {}", copied.join(", ")));
            continue;
        }
        match lua2tape::hx_native::translate(&text, rel, scope, &shared) {
            Ok(t) => {
                ctx.rm_writes.push((super::lua::rm_place(rel, scope), t.tape.into_bytes()));
                done += 1;
                let mut line = format!("{rel}: translated");
                if !t.callbacks.is_empty() {
                    line.push_str(&format!("; callbacks {}", t.callbacks.into_iter().collect::<Vec<_>>().join(", ")));
                }
                ctx.note("HScript", line);
                if !t.unsupported.is_empty() {
                    ctx.note("HScript", format!("{rel}: not supported yet (left out): {}", t.unsupported.into_iter().collect::<Vec<_>>().join(", ")));
                }
            }
            Err(e) => ctx.note("HScript", format!("{rel}: not translated: {}", e.lines().take(6).collect::<Vec<_>>().join(" / "))),
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_copies_are_left_to_the_engine() {
        assert_eq!(copied_events("if (name == 'ScrollSpeed') {}\nfunction tweenScrollSpeed(a) {}"), ["ScrollSpeed"]);
        assert!(copied_events("function onUpdate() {}").is_empty());
    }
}
