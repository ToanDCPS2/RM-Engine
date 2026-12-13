//! Lua 5.4's string patterns (`%d+`, `[%w_]`, `(.-)`, `%b()`, `%f[%w]`, ...),
//! for scripts translated from Lua (`lua_pattern`). A port of the matcher in
//! Lua's `lstrlib.c`, over characters rather than bytes so positions agree
//! with Mixtape's string functions.

const CAP_UNF: isize = -1;
const CAP_POS: isize = -2;
const MAX_DEPTH: usize = 220;

/// A capture: text (start, end) or a position (`()`), as character indices.
#[derive(Debug, Clone, PartialEq)]
pub enum Cap {
    Text(usize, usize),
    Pos(usize),
}

struct M<'a> {
    s: &'a [char],
    p: &'a [char],
    caps: Vec<(usize, isize)>,
    depth: usize,
}

fn class(c: char, cl: char) -> bool {
    let res = match cl.to_ascii_lowercase() {
        'a' => c.is_ascii_alphabetic(),
        'c' => c.is_ascii_control(),
        'd' => c.is_ascii_digit(),
        'g' => c.is_ascii_graphic(),
        'l' => c.is_ascii_lowercase(),
        'p' => c.is_ascii_punctuation(),
        's' => matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c'),
        'u' => c.is_ascii_uppercase(),
        'w' => c.is_ascii_alphanumeric(),
        'x' => c.is_ascii_hexdigit(),
        _ => return cl == c,
    };
    if cl.is_ascii_uppercase() {
        !res
    } else {
        res
    }
}

impl M<'_> {
    fn pc(&self, i: usize) -> Option<char> {
        self.p.get(i).copied()
    }

    /// Past the single class starting at `p`.
    fn class_end(&self, mut p: usize) -> Result<usize, String> {
        let c = self.p[p];
        p += 1;
        if c == '%' {
            if p >= self.p.len() {
                return Err("malformed pattern (ends with '%')".into());
            }
            return Ok(p + 1);
        }
        if c == '[' {
            if self.pc(p) == Some('^') {
                p += 1;
            }
            loop {
                if p >= self.p.len() {
                    return Err("malformed pattern (missing ']')".into());
                }
                let cc = self.p[p];
                p += 1;
                if cc == '%' && p < self.p.len() {
                    p += 1;
                }
                match self.pc(p) {
                    None => return Err("malformed pattern (missing ']')".into()),
                    Some(']') => return Ok(p + 1),
                    _ => {}
                }
            }
        }
        Ok(p)
    }

    /// Does `c` fit the set `[...]` from `p` (its '[') to `ec` (its ']')?
    fn bracket(&self, c: char, mut p: usize, ec: usize) -> bool {
        let mut sig = true;
        p += 1;
        if self.pc(p) == Some('^') {
            sig = false;
            p += 1;
        }
        while p < ec {
            if self.p[p] == '%' {
                p += 1;
                if p < ec && class(c, self.p[p]) {
                    return sig;
                }
                p += 1;
            } else if p + 2 < ec && self.p[p + 1] == '-' {
                if self.p[p] <= c && c <= self.p[p + 2] {
                    return sig;
                }
                p += 3;
            } else {
                if self.p[p] == c {
                    return sig;
                }
                p += 1;
            }
        }
        !sig
    }

    fn single(&self, s: usize, p: usize, ep: usize) -> bool {
        let Some(&c) = self.s.get(s) else { return false };
        match self.p[p] {
            '.' => true,
            '%' => class(c, self.p[p + 1]),
            '[' => self.bracket(c, p, ep - 1),
            pc => pc == c,
        }
    }

    fn do_match(&mut self, mut s: usize, mut p: usize) -> Result<Option<usize>, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("pattern too complex".into());
        }
        let r = loop {
            let Some(pc) = self.pc(p) else { break Some(s) };
            match pc {
                '(' => {
                    break if self.pc(p + 1) == Some(')') { self.start_capture(s, p + 2, CAP_POS)? } else { self.start_capture(s, p + 1, CAP_UNF)? };
                }
                ')' => break self.end_capture(s, p + 1)?,
                '$' if p + 1 == self.p.len() => break (s == self.s.len()).then_some(s),
                '%' if self.pc(p + 1) == Some('b') => match self.balance(s, p + 2)? {
                    Some(ns) => {
                        s = ns;
                        p += 4;
                    }
                    None => break None,
                },
                '%' if self.pc(p + 1) == Some('f') => {
                    p += 2;
                    if self.pc(p) != Some('[') {
                        return Err("missing '[' after '%f' in pattern".into());
                    }
                    let ep = self.class_end(p)?;
                    let prev = if s == 0 { '\0' } else { self.s[s - 1] };
                    let cur = self.s.get(s).copied().unwrap_or('\0');
                    if !self.bracket(prev, p, ep - 1) && self.bracket(cur, p, ep - 1) {
                        p = ep;
                    } else {
                        break None;
                    }
                }
                '%' if self.pc(p + 1).is_some_and(|c| c.is_ascii_digit()) => match self.back_ref(s, self.p[p + 1])? {
                    Some(ns) => {
                        s = ns;
                        p += 2;
                    }
                    None => break None,
                },
                _ => {
                    let ep = self.class_end(p)?;
                    let epc = self.pc(ep);
                    if !self.single(s, p, ep) {
                        if matches!(epc, Some('*' | '?' | '-')) {
                            p = ep + 1;
                            continue;
                        }
                        break None;
                    }
                    match epc {
                        Some('?') => {
                            if let Some(r) = self.do_match(s + 1, ep + 1)? {
                                break Some(r);
                            }
                            p = ep + 1;
                        }
                        Some('+') => break self.max_expand(s + 1, p, ep)?,
                        Some('*') => break self.max_expand(s, p, ep)?,
                        Some('-') => break self.min_expand(s, p, ep)?,
                        _ => {
                            s += 1;
                            p = ep;
                        }
                    }
                }
            }
        };
        self.depth -= 1;
        Ok(r)
    }

    fn max_expand(&mut self, s: usize, p: usize, ep: usize) -> Result<Option<usize>, String> {
        let mut i = 0;
        while self.single(s + i, p, ep) {
            i += 1;
        }
        loop {
            if let Some(r) = self.do_match(s + i, ep + 1)? {
                return Ok(Some(r));
            }
            if i == 0 {
                return Ok(None);
            }
            i -= 1;
        }
    }

    fn min_expand(&mut self, mut s: usize, p: usize, ep: usize) -> Result<Option<usize>, String> {
        loop {
            if let Some(r) = self.do_match(s, ep + 1)? {
                return Ok(Some(r));
            }
            if self.single(s, p, ep) {
                s += 1;
            } else {
                return Ok(None);
            }
        }
    }

    fn start_capture(&mut self, s: usize, p: usize, what: isize) -> Result<Option<usize>, String> {
        self.caps.push((s, what));
        let r = self.do_match(s, p)?;
        if r.is_none() {
            self.caps.pop();
        }
        Ok(r)
    }

    fn end_capture(&mut self, s: usize, p: usize) -> Result<Option<usize>, String> {
        let Some(l) = self.caps.iter().rposition(|c| c.1 == CAP_UNF) else {
            return Err("invalid pattern capture".into());
        };
        self.caps[l].1 = (s - self.caps[l].0) as isize;
        let r = self.do_match(s, p)?;
        if r.is_none() {
            self.caps[l].1 = CAP_UNF;
        }
        Ok(r)
    }

    fn balance(&self, s: usize, p: usize) -> Result<Option<usize>, String> {
        if p + 1 >= self.p.len() {
            return Err("missing arguments to '%b'".into());
        }
        if self.s.get(s) != Some(&self.p[p]) {
            return Ok(None);
        }
        let (b, e) = (self.p[p], self.p[p + 1]);
        let mut depth = 1;
        for i in s + 1..self.s.len() {
            let c = self.s[i];
            if c == e {
                depth -= 1;
                if depth == 0 {
                    return Ok(Some(i + 1));
                }
            } else if c == b {
                depth += 1;
            }
        }
        Ok(None)
    }

    fn back_ref(&self, s: usize, l: char) -> Result<Option<usize>, String> {
        let l = (l as usize).wrapping_sub('1' as usize);
        let Some(&(start, len)) = self.caps.get(l).filter(|c| c.1 >= 0) else {
            return Err(format!("invalid capture index %{}", l + 1));
        };
        let len = len as usize;
        Ok((self.s.len() - s >= len && self.s[start..start + len] == self.s[s..s + len]).then_some(s + len))
    }
}

/// Match `pat` in `s` from character `init` (0-based): only there when
/// `anchored` (or the pattern starts with '^'), else at the first place it
/// fits. Gives the match's (start, end) and its captures (the whole match
/// when it has none).
pub fn find(s: &[char], pat: &[char], init: usize, anchored: bool) -> Result<Option<(usize, usize, Vec<Cap>)>, String> {
    let (pat, anchor) = match pat.first() {
        Some('^') => (&pat[1..], true),
        _ => (pat, false),
    };
    let mut start = init;
    loop {
        if start > s.len() {
            return Ok(None);
        }
        let mut m = M { s, p: pat, caps: vec![], depth: 0 };
        if let Some(e) = m.do_match(start, 0)? {
            let caps = if m.caps.is_empty() {
                vec![Cap::Text(start, e)]
            } else {
                let mut out = vec![];
                for &(a, len) in &m.caps {
                    out.push(match len {
                        CAP_POS => Cap::Pos(a),
                        CAP_UNF => return Err("unfinished capture".into()),
                        n => Cap::Text(a, a + n as usize),
                    });
                }
                out
            };
            return Ok(Some((start, e, caps)));
        }
        if anchor || anchored {
            return Ok(None);
        }
        start += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps(s: &str, p: &str) -> Option<Vec<String>> {
        let sc: Vec<char> = s.chars().collect();
        let pc: Vec<char> = p.chars().collect();
        find(&sc, &pc, 0, false).unwrap().map(|(_, _, c)| {
            c.into_iter()
                .map(|c| match c {
                    Cap::Text(a, b) => sc[a..b].iter().collect(),
                    Cap::Pos(i) => format!("@{}", i + 1),
                })
                .collect()
        })
    }

    #[test]
    fn lua_patterns() {
        assert_eq!(caps("  hi there  ", "^%s*(.-)%s*$"), Some(vec!["hi there".into()]));
        assert_eq!(caps("v0.7.1h", "^v?0%.7%.1"), Some(vec!["v0.7.1".into()]));
        assert_eq!(caps("0.6.3", "^v?0%.7%.1"), None);
        assert_eq!(caps("key = value", "(%w+)%s*=%s*(%w+)"), Some(vec!["key".into(), "value".into()]));
        assert_eq!(caps("f(a(b)c) d", "%b()"), Some(vec!["(a(b)c)".into()]));
        assert_eq!(caps("THE (quick) fox", "%f[%a]%a+"), Some(vec!["THE".into()]));
        assert_eq!(caps("hello", "()ll()"), Some(vec!["@3".into(), "@5".into()]));
        assert_eq!(caps("abcabc", "(abc)%1"), Some(vec!["abc".into()]));
        assert_eq!(caps("x=[1,2]", "[%[%]]"), Some(vec!["[".into()]));
        assert_eq!(caps("a-b", "[a-c]+"), Some(vec!["a".into()]));
        assert_eq!(caps("1,2,", "(.-),"), Some(vec!["1".into()]));
        assert!(find(&['a'], &['%'], 0, false).is_err());
    }
}
