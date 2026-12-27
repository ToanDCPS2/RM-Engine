//! The Mixtape API manifest: one description of every name the Mixtape API offers
//! (namespaces, fields, functions, script events), with how Psych Lua,
//! V-Slice and Codename calls map to each. The docs, the script console's
//! help and autocomplete, the engine's binding check and (later) the
//! converters all read it from here. See `docs/mixtape-api-spec.md`, section 3.
//!
//! The manifest is JSON in `manifest/`, one file per namespace, compiled in.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const FILES: &[(&str, &str)] = &[
    ("globals", include_str!("../manifest/globals.json")),
    ("song", include_str!("../manifest/song.json")),
    ("stats", include_str!("../manifest/stats.json")),
    ("cam", include_str!("../manifest/cam.json")),
    ("actor", include_str!("../manifest/actor.json")),
    ("strum", include_str!("../manifest/strum.json")),
    ("tween", include_str!("../manifest/tween.json")),
    ("timer", include_str!("../manifest/timer.json")),
    ("sound", include_str!("../manifest/sound.json")),
    ("ease", include_str!("../manifest/ease.json")),
    ("events", include_str!("../manifest/events.json")),
    ("stage", include_str!("../manifest/stage.json")),
    ("sprite", include_str!("../manifest/sprite.json")),
    ("text", include_str!("../manifest/text.json")),
    ("hud", include_str!("../manifest/hud.json")),
    ("input", include_str!("../manifest/input.json")),
    ("save", include_str!("../manifest/save.json")),
    ("shared", include_str!("../manifest/shared.json")),
    ("video", include_str!("../manifest/video.json")),
    ("shader", include_str!("../manifest/shader.json")),
    ("screen", include_str!("../manifest/screen.json")),
    ("scripts", include_str!("../manifest/scripts.json")),
    ("options", include_str!("../manifest/options.json")),
    ("mod", include_str!("../manifest/mod.json")),
    ("file", include_str!("../manifest/file.json")),
    ("dialogue", include_str!("../manifest/dialogue.json")),
    ("note", include_str!("../manifest/note.json")),
    ("game_over", include_str!("../manifest/game_over.json")),
    ("dj", include_str!("../manifest/dj.json")),
    ("card", include_str!("../manifest/card.json")),
    ("freeplay", include_str!("../manifest/freeplay.json")),
];

#[derive(Debug, Clone, Deserialize)]
pub struct Namespace {
    /// `""` for the global functions.
    pub namespace: String,
    pub doc: String,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Item {
    pub name: String,
    /// `fn`, `field`, `object` or `event`.
    pub kind: String,
    /// The object type a method or field belongs to (`camera`, `actor`, ...);
    /// none for the namespace's own names.
    #[serde(default)]
    pub on: Option<String>,
    /// Reached without the namespace (`player`, not `actor.player`).
    #[serde(default)]
    pub global: bool,
    #[serde(default)]
    pub args: Vec<Arg>,
    /// A field's type, or a function's result.
    #[serde(default, rename = "type")]
    pub ty: Option<String>,
    #[serde(default)]
    pub read_only: bool,
    pub doc: String,
    #[serde(default)]
    pub example: Option<String>,
    /// `native` (bound in the engine) or `planned`.
    pub status: String,
    /// An event's fields.
    #[serde(default)]
    pub fields: Vec<String>,
    /// What `e.cancel()` does, for cancellable events.
    #[serde(default)]
    pub cancel: Option<String>,
    /// What each engine calls it: `psych`, `vslice`, `codename`.
    #[serde(default)]
    pub from: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Arg {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub default: Option<serde_json::Value>,
    /// May be left out (shown as `name?`).
    #[serde(default)]
    pub optional: bool,
}

impl Item {
    /// `cam.shake(power = 0.01, time = 0.3)`.
    pub fn signature(&self, ns: &str) -> String {
        let owner = match (&self.on, self.global, ns) {
            (Some(on), _, _) => format!("{on}."),
            (None, true, _) | (None, _, "") => String::new(),
            (None, false, ns) => format!("{ns}."),
        };
        match self.kind.as_str() {
            "fn" => {
                let args: Vec<String> = self
                    .args
                    .iter()
                    .map(|a| match &a.default {
                        Some(serde_json::Value::String(s)) => format!("{} = {s}", a.name),
                        Some(d) => format!("{} = {d}", a.name),
                        None if a.optional => format!("{}?", a.name),
                        None => a.name.clone(),
                    })
                    .collect();
                format!("{owner}{}({})", self.name, args.join(", "))
            }
            "event" => format!("on {}(e)", self.name),
            _ => {
                let ty = self.ty.as_deref().map(|t| format!(": {t}")).unwrap_or_default();
                let ro = if self.read_only { " (read only)" } else { "" };
                format!("{owner}{}{ty}{ro}", self.name)
            }
        }
    }
}

/// Every namespace, in the manifest's order.
pub fn manifest() -> &'static [Namespace] {
    static M: OnceLock<Vec<Namespace>> = OnceLock::new();
    M.get_or_init(|| {
        FILES
            .iter()
            .map(|(name, src)| serde_json::from_str(src).unwrap_or_else(|e| panic!("mixtape-api manifest {name}.json: {e}")))
            .collect()
    })
}

pub fn namespace(name: &str) -> Option<&'static Namespace> {
    manifest().iter().find(|n| n.namespace == name)
}

/// The full names scripts write, with their items: `cam.shake`,
/// `camera.zoom` (a camera object's field), `player`, `beats`, `on beat`.
pub fn entries() -> Vec<(String, &'static Namespace, &'static Item)> {
    let mut out = Vec::new();
    for ns in manifest() {
        for it in &ns.items {
            let name = if it.kind == "event" {
                format!("on {}", it.name)
            } else if let Some(on) = &it.on {
                format!("{on}.{}", it.name)
            } else if it.global || ns.namespace.is_empty() {
                it.name.clone()
            } else {
                format!("{}.{}", ns.namespace, it.name)
            };
            out.push((name, ns, it));
        }
    }
    out
}

/// Names the Mixtape API puts in every script's scope: the namespaces and the
/// global objects and functions.
pub fn top_level_names() -> Vec<&'static str> {
    let mut out = Vec::new();
    for ns in manifest() {
        // `events` is a namespace once it has functions (`events.trigger`), not only events.
        let has_values = ns.items.iter().any(|it| it.kind != "event" && !it.global && it.on.is_none());
        if !ns.namespace.is_empty() && (ns.namespace != "events" || has_values) {
            out.push(ns.namespace.as_str());
        }
        for it in &ns.items {
            if (it.global || ns.namespace.is_empty()) && it.kind != "event" {
                out.push(it.name.as_str());
            }
        }
    }
    out
}

/// Help for a name, a namespace, or an object type (`help cam`,
/// `help cam.shake`, `help camera`, `help on beat`), as console text.
pub fn help(query: &str) -> Option<String> {
    let q = query.trim();
    if q.is_empty() {
        let mut s = String::from("Mixtape API: type `help <name>`, e.g. `help cam` or `help cam.shake`.\nNamespaces:");
        for ns in manifest() {
            if !ns.namespace.is_empty() {
                s.push_str(&format!("\n  {:<8} {}", ns.namespace, ns.doc));
            }
        }
        s.push_str("\nGlobal: player opponent spectator beats steps rgb print");
        return Some(s);
    }
    let q = q.strip_prefix("after ").map(|e| format!("on {e}")).unwrap_or_else(|| q.to_owned());
    let all = entries();
    if let Some((name, ns, it)) = all.iter().find(|(n, _, _)| *n == q) {
        let mut s = format!("{}\n  {}", it.signature(&ns.namespace), it.doc);
        if !it.fields.is_empty() {
            s.push_str(&format!("\n  e has: {}", it.fields.join(", ")));
        }
        if let Some(c) = &it.cancel {
            s.push_str(&format!("\n  e.cancel(): {c}"));
        }
        if let Some(ex) = &it.example {
            s.push_str(&format!("\n  example: {ex}"));
        }
        // `from` (the engine calls an item replaces) is for the converters
        // only: help shows Mixtape API names alone.
        if it.status != "native" {
            s.push_str("\n  (not in the engine yet)");
        }
        let _ = name;
        return Some(s);
    }
    // A namespace or an object type: list what's in it.
    let members: Vec<&(String, &Namespace, &Item)> = all.iter().filter(|(n, _, _)| n.strip_prefix(&q).is_some_and(|r| r.starts_with('.'))).collect();
    if !members.is_empty() || q == "events" || q == "on" {
        let doc = namespace(&q).map(|n| n.doc.clone()).unwrap_or_default();
        let mut s = if doc.is_empty() { q.clone() } else { format!("{q}: {doc}") };
        let list: Vec<&(String, &Namespace, &Item)> = if q == "events" || q == "on" { all.iter().filter(|(n, _, _)| n.starts_with("on ")).collect() } else { members };
        for (_, ns, it) in list {
            s.push_str(&format!("\n  {}", it.signature(&ns.namespace)));
        }
        return Some(s);
    }
    None
}

/// Names that start with `prefix`, for Tab completion in the console.
pub fn complete(prefix: &str) -> Vec<String> {
    let mut out: Vec<String> = entries().into_iter().map(|(n, _, _)| n).chain(top_level_names().into_iter().map(str::to_owned)).filter(|n| n.starts_with(prefix) && n != prefix).collect();
    out.sort();
    out.dedup();
    out
}

/// The names closest to a misspelt one (for "did you mean").
pub fn closest(name: &str) -> Option<String> {
    let mut best: Option<(usize, String)> = None;
    for (n, _, _) in entries() {
        let d = distance(name, &n);
        if d <= 2 && best.as_ref().map_or(true, |(bd, _)| d < *bd) {
            best = Some((d, n));
        }
    }
    best.map(|(_, n)| n)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push((prev[j] + usize::from(ca != *cb)).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

/// One namespace's reference page, as Markdown (for `docs/api/`).
pub fn markdown(ns: &Namespace) -> String {
    let title = if ns.namespace.is_empty() { "Global functions".to_owned() } else { format!("`{}`", ns.namespace) };
    let mut s = format!("# {title}\n\n{}\n\n| Name | What it does |\n|---|---|\n", ns.doc);
    for it in &ns.items {
        let planned = if it.status == "native" { "" } else { " *(planned)*" };
        s.push_str(&format!("| `{}` | {}{planned} |\n", it.signature(&ns.namespace).replace('|', "\\|"), it.doc.replace('|', "\\|")));
    }
    let examples: Vec<&Item> = ns.items.iter().filter(|i| i.example.is_some()).collect();
    if !examples.is_empty() {
        s.push_str("\n## Examples\n\n```rust\n");
        for it in examples {
            s.push_str(it.example.as_deref().unwrap_or_default());
            s.push('\n');
        }
        s.push_str("```\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_parses_and_names_are_unique() {
        let all = entries();
        assert!(all.len() > 50);
        let mut seen = std::collections::HashSet::new();
        for (n, _, it) in &all {
            // `sound.play(path)` and a sound's own `play()` are two names.
            assert!(seen.insert((n.clone(), it.on.clone())), "duplicate manifest name {n}");
            assert!(matches!(it.kind.as_str(), "fn" | "field" | "object" | "event"), "{n}: kind {}", it.kind);
            assert!(matches!(it.status.as_str(), "native" | "planned"), "{n}: status {}", it.status);
            assert!(it.name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'), "{n}: names are snake_case");
        }
    }

    #[test]
    fn help_and_completion() {
        assert!(help("cam.shake").unwrap().contains("cam.shake(power = 0.01"));
        assert!(help("cam").unwrap().contains("cam.focus"));
        assert!(help("on beat").unwrap().contains("Each beat"));
        assert!(help("after note_hit").unwrap().contains("note_hit"));
        assert!(help("camera").unwrap().contains("camera.zoom"));
        assert!(complete("cam.sh").contains(&"cam.shake".to_owned()));
        assert_eq!(closest("cam.shak").as_deref(), Some("cam.shake"));
        assert!(top_level_names().contains(&"player"));
        assert!(top_level_names().contains(&"cam"));
    }
}
