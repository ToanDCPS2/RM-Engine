//! RM Engine's own file formats (docs/mixtape-api-spec.md section 4):
//! `characters/<id>/character.json`, `stages/<id>/stage.json` and
//! `songs/<id>/song.json`.
//!
//! Each format has typed structs that read and write the file, an importer
//! from the V-Slice data the engine already loads (Psych and Codename mods are
//! converted to V-Slice first, so every engine reaches these formats), and an
//! in-memory bridge to the engine's runtime data (`to_runtime`), so the game
//! plays a file in the new format exactly as it played the file it came
//! from. Nothing converts these formats back into V-Slice files.

pub mod character;
pub mod song;
pub mod stage;

use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A JSON object whose keys keep the order they were written in (animations,
/// camera nodes, points): files stay in the order their author chose.
#[derive(Debug, Clone, PartialEq)]
pub struct Ordered<T>(pub Vec<(String, T)>);

impl<T> Default for Ordered<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Ordered<T> {
    pub fn get(&self, k: &str) -> Option<&T> {
        self.0.iter().find(|(n, _)| n == k).map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, k: &str) -> Option<&mut T> {
        self.0.iter_mut().find(|(n, _)| n == k).map(|(_, v)| v)
    }

    /// Set a key, keeping its place if it's there already.
    pub fn insert(&mut self, k: impl Into<String>, v: T) {
        let k = k.into();
        match self.get_mut(&k) {
            Some(slot) => *slot = v,
            None => self.0.push((k, v)),
        }
    }

    pub fn remove(&mut self, k: &str) -> Option<T> {
        let i = self.0.iter().position(|(n, _)| n == k)?;
        Some(self.0.remove(i).1)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &T)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v))
    }
}

impl<T: Serialize> Serialize for Ordered<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Ordered<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for V<T> {
            type Value = Ordered<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Ordered<T>, A::Error> {
                let mut out = Vec::new();
                while let Some((k, v)) = a.next_entry::<String, T>()? {
                    out.push((k, v));
                }
                Ok(Ordered(out))
            }
        }
        d.deserialize_map(V(std::marker::PhantomData))
    }
}

pub(crate) fn ones() -> [f64; 2] {
    [1.0, 1.0]
}
pub(crate) fn one() -> f64 {
    1.0
}
pub(crate) fn is_one(v: &f64) -> bool {
    *v == 1.0
}
pub(crate) fn is_ones(v: &[f64; 2]) -> bool {
    *v == [1.0, 1.0]
}
pub(crate) fn is_zero2(v: &[f64; 2]) -> bool {
    *v == [0.0, 0.0]
}
pub(crate) fn is_false(v: &bool) -> bool {
    !*v
}
pub(crate) fn yes() -> bool {
    true
}
pub(crate) fn is_true(v: &bool) -> bool {
    *v
}

/// Which engine a file came from, for the defaults its importer writes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Rm,
    VSlice,
    Psych,
    Codename,
}

/// Pretty JSON for RM files: anything short (a note, a point, a tempo
/// change) stays on one line, so charts stay small and readable. Works on
/// the serialized text, so keys keep their order.
pub fn pretty<T: Serialize>(v: &T) -> String {
    let text = serde_json::to_string(v).unwrap_or_default();
    let b = text.as_bytes();
    // The index just past the value starting at `i`.
    fn end_of(b: &[u8], mut i: usize) -> usize {
        let mut depth = 0i32;
        let mut in_str = false;
        while i < b.len() {
            let c = b[i];
            if in_str {
                if c == b'\\' {
                    i += 1;
                } else if c == b'"' {
                    in_str = false;
                    if depth == 0 {
                        return i + 1;
                    }
                }
            } else {
                match c {
                    b'"' => in_str = true,
                    b'[' | b'{' => depth += 1,
                    b']' | b'}' => {
                        if depth == 0 {
                            return i; // a scalar ends where its parent does
                        }
                        depth -= 1;
                        if depth == 0 {
                            return i + 1;
                        }
                    }
                    b',' | b':' if depth == 0 => return i,
                    _ => {}
                }
            }
            i += 1;
        }
        i
    }
    fn inline(s: &str, out: &mut String) {
        let mut in_str = false;
        let mut esc = false;
        for ch in s.chars() {
            out.push(ch);
            if in_str {
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_str = false;
                }
            } else if ch == '"' {
                in_str = true;
            } else if ch == ',' || ch == ':' {
                out.push(' ');
            }
        }
    }
    fn write(text: &str, b: &[u8], start: usize, indent: usize, out: &mut String) -> usize {
        let end = end_of(b, start);
        let open = b[start];
        if (open != b'[' && open != b'{') || end - start + indent <= 100 {
            inline(&text[start..end], out);
            return end;
        }
        let close = if open == b'[' { ']' } else { '}' };
        out.push(open as char);
        out.push('\n');
        let pad = " ".repeat(indent + 2);
        let mut i = start + 1;
        while i < end - 1 {
            out.push_str(&pad);
            if open == b'{' {
                let k = end_of(b, i);
                out.push_str(&text[i..k]);
                out.push_str(": ");
                i = k + 1; // past ':'
            }
            i = write(text, b, i, indent + 2, out);
            if b[i] == b',' {
                out.push_str(",\n");
                i += 1;
            } else {
                out.push('\n');
            }
        }
        out.push_str(&" ".repeat(indent));
        out.push(close);
        end
    }
    let mut out = String::new();
    if !b.is_empty() {
        write(&text, b, 0, 0, &mut out);
    }
    out.push('\n');
    out
}

#[cfg(test)]
#[test]
fn pretty_keeps_short_things_on_one_line() {
    let v = serde_json::json!({ "zeta": [[1, 2], [3, "a,b:\"c"]], "long": vec![123456789; 20] });
    let p = pretty(&v);
    assert!(p.contains("[[1, 2], [3, \"a,b:\\\"c\"]]"), "{p}");
    assert!(p.contains("\"long\": [\n    123456789,"), "{p}");
    assert_eq!(serde_json::from_str::<serde_json::Value>(&p).unwrap(), v);
}
