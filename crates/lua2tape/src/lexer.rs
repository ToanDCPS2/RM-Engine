//! Lua 5.1 tokens (as Psych Engine's LuaJIT reads them).

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Name(String),
    Num(f64, bool),
    Str(String),
    /// Keywords and symbols.
    Sym(&'static str),
    Eof,
}

const KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until",
    "while",
];

const SYMBOLS: &[&str] = &[
    "...", "..", "==", "~=", "!=", "<=", ">=", "::", "+", "-", "*", "/", "%", "^", "#", "<", ">", "=", "(", ")", "{", "}", "[", "]", ";", ":", ",", ".",
];

#[derive(Debug, Clone)]
pub struct Token {
    pub tok: Tok,
    pub line: usize,
}

pub fn lex(src: &str) -> Result<Vec<Token>, String> {
    let b: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut line = 1;
    let mut out = Vec::new();
    // A `#!` first line.
    if b.starts_with(&['#', '!']) {
        while i < b.len() && b[i] != '\n' {
            i += 1;
        }
    }
    while i < b.len() {
        let c = b[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        // Comments.
        if c == '-' && b.get(i + 1) == Some(&'-') {
            i += 2;
            if let Some(level) = long_bracket(&b, i) {
                let (_, end, lines) = read_long(&b, i, level).ok_or(format!("line {line}: unfinished long comment"))?;
                line += lines;
                i = end;
            } else {
                while i < b.len() && b[i] != '\n' {
                    i += 1;
                }
            }
            continue;
        }
        let start_line = line;
        if c.is_alphabetic() || c == '_' {
            let s = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
                i += 1;
            }
            let w: String = b[s..i].iter().collect();
            let tok = match KEYWORDS.iter().find(|k| **k == w) {
                Some(k) => Tok::Sym(k),
                None => Tok::Name(w),
            };
            out.push(Token { tok, line });
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let s = i;
            let (v, int) = if c == '0' && matches!(b.get(i + 1), Some('x' | 'X')) {
                i += 2;
                let h = i;
                while i < b.len() && b[i].is_ascii_hexdigit() {
                    i += 1;
                }
                let t: String = b[h..i].iter().collect();
                (u64::from_str_radix(&t, 16).map_err(|_| format!("line {line}: bad number"))? as f64, true)
            } else {
                let mut int = true;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.') {
                    if b[i] == '.' {
                        int = false;
                    }
                    i += 1;
                }
                if i < b.len() && matches!(b[i], 'e' | 'E') {
                    int = false;
                    i += 1;
                    if i < b.len() && matches!(b[i], '+' | '-') {
                        i += 1;
                    }
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let t: String = b[s..i].iter().collect();
                (t.parse::<f64>().map_err(|_| format!("line {line}: bad number `{t}`"))?, int)
            };
            out.push(Token { tok: Tok::Num(v, int), line });
            continue;
        }
        if c == '"' || c == '\'' {
            i += 1;
            let mut s = String::new();
            loop {
                let Some(&ch) = b.get(i) else { return Err(format!("line {start_line}: unfinished string")) };
                i += 1;
                if ch == c {
                    break;
                }
                if ch == '\n' {
                    return Err(format!("line {start_line}: unfinished string"));
                }
                if ch == '\\' {
                    let Some(&e) = b.get(i) else { return Err(format!("line {start_line}: unfinished string")) };
                    i += 1;
                    match e {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'r' => s.push('\r'),
                        'a' => s.push('\u{7}'),
                        'b' => s.push('\u{8}'),
                        'f' => s.push('\u{c}'),
                        'v' => s.push('\u{b}'),
                        '\n' => {
                            line += 1;
                            s.push('\n');
                        }
                        'x' => {
                            let h: String = b[i..(i + 2).min(b.len())].iter().collect();
                            i += h.len();
                            s.push(u8::from_str_radix(&h, 16).map(char::from).unwrap_or('?'));
                        }
                        d if d.is_ascii_digit() => {
                            let mut n = d.to_digit(10).unwrap();
                            for _ in 0..2 {
                                match b.get(i).and_then(|c| c.to_digit(10)) {
                                    Some(x) => {
                                        n = n * 10 + x;
                                        i += 1;
                                    }
                                    None => break,
                                }
                            }
                            s.push(char::from_u32(n).unwrap_or('?'));
                        }
                        other => s.push(other),
                    }
                } else {
                    s.push(ch);
                }
            }
            out.push(Token { tok: Tok::Str(s), line: start_line });
            continue;
        }
        if c == '[' {
            if let Some(level) = long_bracket(&b, i) {
                let (s, end, lines) = read_long(&b, i, level).ok_or(format!("line {line}: unfinished long string"))?;
                line += lines;
                i = end;
                out.push(Token { tok: Tok::Str(s), line: start_line });
                continue;
            }
        }
        let rest: String = b[i..(i + 3).min(b.len())].iter().collect();
        match SYMBOLS.iter().find(|s| rest.starts_with(**s)) {
            Some(s) => {
                i += s.chars().count();
                out.push(Token { tok: Tok::Sym(s), line });
            }
            None => return Err(format!("line {line}: unexpected `{c}`")),
        }
    }
    out.push(Token { tok: Tok::Eof, line });
    Ok(out)
}

/// `[[`, `[=[`, ... at `i`: the number of `=`.
fn long_bracket(b: &[char], i: usize) -> Option<usize> {
    if b.get(i) != Some(&'[') {
        return None;
    }
    let mut j = i + 1;
    while b.get(j) == Some(&'=') {
        j += 1;
    }
    (b.get(j) == Some(&'[')).then_some(j - i - 1)
}

/// A long string at `i`: (text, end, newlines).
fn read_long(b: &[char], i: usize, level: usize) -> Option<(String, usize, usize)> {
    let mut j = i + level + 2;
    // A newline right after the opening bracket is skipped.
    if b.get(j) == Some(&'\r') {
        j += 1;
    }
    if b.get(j) == Some(&'\n') {
        j += 1;
    }
    let start = j;
    let mut lines = 0;
    while j < b.len() {
        if b[j] == ']' && b[j + 1..].iter().take(level).all(|c| *c == '=') && b.get(j + 1 + level) == Some(&']') {
            let s: String = b[start..j].iter().collect();
            lines += b[i..start].iter().filter(|c| **c == '\n').count();
            return Some((s, j + level + 2, lines));
        }
        if b[j] == '\n' {
            lines += 1;
        }
        j += 1;
    }
    None
}
