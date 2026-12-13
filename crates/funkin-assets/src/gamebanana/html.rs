//! A mod's description is HTML; the launcher shows it as plain text:
//! line breaks and paragraphs kept, list items as bullets, links written out
//! after their text, images as their alt text, everything else dropped.

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => ' ',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "laquo" => '«',
        "raquo" => '»',
        "lsquo" => '‘',
        "rsquo" => '’',
        "ldquo" => '“',
        "rdquo" => '”',
        "bull" => '•',
        _ => {
            let num = name.strip_prefix('#')?;
            let code = match num.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => num.parse().ok()?,
            };
            char::from_u32(code)?
        }
    })
}

/// Decode `&amp;`-style entities.
pub fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match rest[1..].find(';').filter(|&j| j <= 10).and_then(|j| entity(&rest[1..1 + j]).map(|c| (c, j))) {
            Some((c, j)) => {
                out.push(c);
                rest = &rest[j + 2..];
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

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = lower[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let start = tag.len() - rest.len() + 1;
        let v = tag[start..].trim_start();
        let (q, body) = match v.chars().next() {
            Some(c @ ('"' | '\'')) => (Some(c), &v[1..]),
            _ => (None, v),
        };
        let end = match q {
            Some(c) => body.find(c).unwrap_or(body.len()),
            None => body.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(body.len()),
        };
        return Some(decode(&body[..end]));
    }
    None
}

/// The description as plain text.
pub fn to_text(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    let mut link: Option<(String, usize)> = None;
    let mut skip_until: Option<&str> = None;
    let newline = |out: &mut String| {
        let trimmed = out.trim_end_matches(' ').len();
        out.truncate(trimmed);
        if !out.is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
    };
    while !rest.is_empty() {
        let Some(i) = rest.find('<') else {
            if skip_until.is_none() {
                push_text(&mut out, rest);
            }
            break;
        };
        if skip_until.is_none() {
            push_text(&mut out, &rest[..i]);
        }
        rest = &rest[i..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map(|j| &rest[j + 3..]).unwrap_or("");
            continue;
        }
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        if let Some(stop) = skip_until {
            if closing && name == stop {
                skip_until = None;
            }
            continue;
        }
        match name.as_str() {
            "script" | "style" if !closing => skip_until = Some(if name == "script" { "script" } else { "style" }),
            "br" => {
                let t = out.trim_end_matches(' ').len();
                out.truncate(t);
                out.push('\n');
            }
            "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "table" | "tr" | "blockquote" | "hr" | "pre" => newline(&mut out),
            "li" if !closing => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str("• ");
            }
            "td" | "th" if closing => out.push_str("  "),
            "img" => {
                if let Some(alt) = attr(tag, "alt").filter(|a| !a.trim().is_empty()) {
                    push_text(&mut out, &format!("[{}]", alt.trim()));
                }
            }
            "a" if !closing => link = attr(tag, "href").map(|h| (h, out.len())),
            "a" => {
                if let Some((href, at)) = link.take() {
                    let shown = out[at.min(out.len())..].trim().to_owned();
                    if href.starts_with("http") && !shown.contains(href.trim_end_matches('/')) {
                        if shown.is_empty() {
                            out.push_str(&href);
                        } else {
                            out.push_str(&format!(" ({href})"));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    // Tidy: trim lines, at most one blank line in a row.
    let mut tidy = String::new();
    let mut blank = 0;
    for line in out.lines() {
        let line = line.trim();
        if line.is_empty() {
            blank += 1;
            if blank > 1 || tidy.is_empty() {
                continue;
            }
        } else {
            blank = 0;
        }
        tidy.push_str(line);
        tidy.push('\n');
    }
    tidy.trim_end().to_owned()
}

fn push_text(out: &mut String, raw: &str) {
    let text = decode(raw);
    for c in text.chars() {
        if c.is_whitespace() && c != '\u{a0}' {
            if !out.is_empty() && !out.ends_with([' ', '\n']) {
                out.push(' ');
            }
        } else {
            out.push(if c == '\u{a0}' { ' ' } else { c });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts() {
        let html = r#"<i>"You hear music&hellip;"</i><br><br><img src="x.png"><br>This mod contains<b> Flashing Lights!</b><ul><li>One</li><li>Two &amp; three</li></ul><a href="https://x.com/joadash_">Twitter</a> <a href="https://a.b">https://a.b</a><script>bad()</script><h2>Credits</h2>Me"#;
        let t = to_text(html);
        assert_eq!(t, "\"You hear music…\"\n\nThis mod contains Flashing Lights!\n• One\n• Two & three\nTwitter (https://x.com/joadash_) https://a.b\nCredits\nMe");
    }

    #[test]
    fn entities() {
        assert_eq!(decode("a &lt;b&gt; &#39;c&#x27; &bogus; & d"), "a <b> 'c' &bogus; & d");
        assert_eq!(attr(r#"a class="x" href='https://y.z/?a=1&amp;b=2'"#, "href").as_deref(), Some("https://y.z/?a=1&b=2"));
    }
}
