//! A small XML reader for Codename Engine's data files (characters, stages,
//! weeks): elements, attributes and text. Comments, `<!DOCTYPE>`, `<?xml?>`
//! and CDATA are handled; namespaces aren't needed.

/// One element.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Element {
    pub name: String,
    /// In document order.
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// The text directly inside it (trimmed, joined).
    pub text: String,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }

    pub fn has(&self, name: &str) -> bool {
        self.attr(name).is_some()
    }

    /// A number attribute (`Std.parseFloat`: a leading number, else none).
    pub fn num(&self, name: &str) -> Option<f64> {
        self.attr(name).and_then(parse_float)
    }

    /// `"true"` (Codename compares the text exactly).
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.attr(name).map(|v| v == "true")
    }

    pub fn elements<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> + 'a {
        self.children.iter().filter(move |c| c.name == name)
    }
}

/// Haxe's `Std.parseFloat`: the longest number at the start, ignoring
/// leading spaces (`"12px"` → 12); `None` for NaN.
pub fn parse_float(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
        i += 1;
    }
    let digits_start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
    }
    if i == digits_start || (i == digits_start + 1 && b[digits_start] == b'.') {
        return None;
    }
    let mut end = i;
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'-' || b[j] == b'+') {
            j += 1;
        }
        let ds = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > ds {
            end = j;
        }
    }
    s[..end].parse().ok()
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Parse a document and return its root element.
pub fn parse(src: &str) -> Result<Element, String> {
    let src = src.trim_start_matches('\u{feff}');
    let mut p = Parser { s: src, i: 0 };
    let mut stack: Vec<Element> = vec![Element::default()];
    while p.i < p.s.len() {
        let rest = &p.s[p.i..];
        if let Some(r) = rest.strip_prefix("<!--") {
            let end = r.find("-->").ok_or("unclosed comment")?;
            p.i += 4 + end + 3;
        } else if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let end = r.find("]]>").ok_or("unclosed CDATA")?;
            push_text(stack.last_mut().unwrap(), &r[..end]);
            p.i += 9 + end + 3;
        } else if rest.starts_with("<?") || rest.starts_with("<!") {
            // `<?xml ...?>`, `<!DOCTYPE ...>` (no internal subsets in these files).
            let end = rest.find('>').ok_or("unclosed declaration")?;
            p.i += end + 1;
        } else if let Some(r) = rest.strip_prefix("</") {
            let end = r.find('>').ok_or("unclosed end tag")?;
            let name = r[..end].trim();
            p.i += 2 + end + 1;
            if stack.len() < 2 {
                return Err(format!("unexpected </{name}>"));
            }
            let el = stack.pop().unwrap();
            if el.name != name {
                return Err(format!("<{}> closed by </{name}>", el.name));
            }
            stack.last_mut().unwrap().children.push(el);
        } else if rest.starts_with('<') {
            p.i += 1;
            let name = p.name();
            if name.is_empty() {
                return Err(format!("bad tag at byte {}", p.i));
            }
            let mut el = Element { name, ..Default::default() };
            loop {
                p.skip_ws();
                let r = &p.s[p.i..];
                if r.starts_with("/>") {
                    p.i += 2;
                    stack.last_mut().unwrap().children.push(el);
                    break;
                }
                if r.starts_with('>') {
                    p.i += 1;
                    stack.push(el);
                    break;
                }
                if r.is_empty() {
                    return Err(format!("unclosed <{}>", el.name));
                }
                let key = p.name();
                if key.is_empty() {
                    // Stray character in a tag: skip it.
                    p.i += r.chars().next().map_or(1, char::len_utf8);
                    continue;
                }
                p.skip_ws();
                if p.s[p.i..].starts_with('=') {
                    p.i += 1;
                    p.skip_ws();
                    let q = p.s[p.i..].chars().next().unwrap_or(' ');
                    let value = if q == '"' || q == '\'' {
                        let r = &p.s[p.i + 1..];
                        let end = r.find(q).ok_or("unclosed attribute")?;
                        p.i += 1 + end + 1;
                        unescape(&r[..end])
                    } else {
                        let r = &p.s[p.i..];
                        let end = r.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(r.len());
                        p.i += end;
                        unescape(&r[..end])
                    };
                    el.attrs.push((key, value));
                } else {
                    el.attrs.push((key, String::new()));
                }
            }
        } else {
            let end = rest.find('<').unwrap_or(rest.len());
            push_text(stack.last_mut().unwrap(), &unescape(&rest[..end]));
            p.i += end;
        }
    }
    while stack.len() > 1 {
        // Unclosed elements: Haxe's parser is strict, but be forgiving.
        let el = stack.pop().unwrap();
        stack.last_mut().unwrap().children.push(el);
    }
    stack.pop().unwrap().children.into_iter().next().ok_or_else(|| "no root element".into())
}

fn push_text(el: &mut Element, t: &str) {
    let t = t.trim();
    if t.is_empty() {
        return;
    }
    if !el.text.is_empty() {
        el.text.push(' ');
    }
    el.text.push_str(t);
}

struct Parser<'a> {
    s: &'a str,
    i: usize,
}

impl Parser<'_> {
    fn skip_ws(&mut self) {
        let r = &self.s[self.i..];
        self.i += r.len() - r.trim_start().len();
    }

    fn name(&mut self) -> String {
        let r = &self.s[self.i..];
        let end = r.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':'))).unwrap_or(r.len());
        self.i += end;
        r[..end].to_owned()
    }
}

/// `CoolUtil.parseNumberRange`: `"2..12,0,1"`; a reversed range counts down.
pub fn number_range(s: &str) -> Vec<i32> {
    let mut out = vec![];
    for part in s.split(',') {
        let part = part.trim();
        if let Some((a, b)) = part.split_once("..") {
            let (Some(a), Some(b)) = (parse_float(a).map(|v| v as i32), parse_float(b).map(|v| v as i32)) else { continue };
            if a < b {
                out.extend(a..=b);
            } else {
                out.extend((b..=a).rev());
            }
        } else if let Some(n) = parse_float(part) {
            out.push(n as i32);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_codename_xml() {
        let x = parse(
            r#"<?xml version="1.0"?>
<!DOCTYPE codename-engine-character>
<!-- a comment <with> tags -->
<character x="10" sprite='bf' flipX="true">
	<anim name="idle" anim="BF idle &amp; dance" indices="0..2,5"/>
	<song>Fresh &lt;3</song>
	<high-memory><sprite name="a"/></high-memory>
</character>"#,
        )
        .unwrap();
        assert_eq!(x.name, "character");
        assert_eq!(x.num("x"), Some(10.0));
        assert_eq!(x.attr("sprite"), Some("bf"));
        assert_eq!(x.flag("flipX"), Some(true));
        let a = x.elements("anim").next().unwrap();
        assert_eq!(a.attr("anim"), Some("BF idle & dance"));
        assert_eq!(number_range(a.attr("indices").unwrap()), [0, 1, 2, 5]);
        assert_eq!(x.elements("song").next().unwrap().text, "Fresh <3");
        assert_eq!(x.elements("high-memory").next().unwrap().children[0].attr("name"), Some("a"));
    }

    #[test]
    fn haxe_numbers() {
        assert_eq!(parse_float(" 12px"), Some(12.0));
        assert_eq!(parse_float("-0.5"), Some(-0.5));
        assert_eq!(parse_float("1e3"), Some(1000.0));
        assert_eq!(parse_float("abc"), None);
        assert_eq!(number_range("4..2"), [4, 3, 2]);
    }
}
