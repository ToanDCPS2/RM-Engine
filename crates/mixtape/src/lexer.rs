//! Source text → tokens.
//!
//! Strings keep their `{...}` interpolations as byte ranges into the source,
//! so the parser can parse each one in place (with correct positions).

use crate::error::{Error, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Int(i64),
    Float(f64),
    /// A string literal: text pieces and `{code}` pieces.
    Str(Vec<StrPiece>),
    Ident(String),
    // Keywords.
    Let,
    Mut,
    Fn,
    Return,
    If,
    Else,
    While,
    Loop,
    For,
    In,
    Break,
    Continue,
    Match,
    True,
    False,
    None,
    Struct,
    Enum,
    Impl,
    SelfValue,
    SelfType,
    Use,
    Class,
    Static,
    Super,
    As,
    // Punctuation.
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    HashBrace,
    Comma,
    Dot,
    DotDot,
    DotDotEq,
    Colon,
    ColonColon,
    Semi,
    Arrow,
    FatArrow,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    Eq,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Pipe,
    Amp,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    Question,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StrPiece {
    Text(String),
    /// Byte range of the code between `{` and `}`.
    Code(u32, u32),
}

impl Tok {
    /// How the token reads in an error message.
    pub fn describe(&self) -> String {
        match self {
            Tok::Int(n) => format!("`{n}`"),
            Tok::Float(f) => format!("`{f}`"),
            Tok::Str(_) => "a string".into(),
            Tok::Ident(s) => format!("`{s}`"),
            Tok::Eof => "the end of the file".into(),
            t => format!("`{}`", t.text()),
        }
    }

    /// A keyword (as opposed to a name, a literal or punctuation)?
    pub fn is_keyword(&self) -> bool {
        let t = self.text();
        t.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && keyword(t).is_some()
    }

    pub fn text(&self) -> &'static str {
        match self {
            Tok::Let => "let",
            Tok::Mut => "mut",
            Tok::Fn => "fn",
            Tok::Return => "return",
            Tok::If => "if",
            Tok::Else => "else",
            Tok::While => "while",
            Tok::Loop => "loop",
            Tok::For => "for",
            Tok::In => "in",
            Tok::Break => "break",
            Tok::Continue => "continue",
            Tok::Match => "match",
            Tok::True => "true",
            Tok::False => "false",
            Tok::None => "none",
            Tok::Struct => "struct",
            Tok::Enum => "enum",
            Tok::Impl => "impl",
            Tok::SelfValue => "self",
            Tok::SelfType => "Self",
            Tok::Use => "use",
            Tok::Class => "class",
            Tok::Static => "static",
            Tok::Super => "super",
            Tok::As => "as",
            Tok::LParen => "(",
            Tok::RParen => ")",
            Tok::LBrace => "{",
            Tok::RBrace => "}",
            Tok::LBracket => "[",
            Tok::RBracket => "]",
            Tok::HashBrace => "#{",
            Tok::Comma => ",",
            Tok::Dot => ".",
            Tok::DotDot => "..",
            Tok::DotDotEq => "..=",
            Tok::Colon => ":",
            Tok::ColonColon => "::",
            Tok::Semi => ";",
            Tok::Arrow => "->",
            Tok::FatArrow => "=>",
            Tok::Plus => "+",
            Tok::Minus => "-",
            Tok::Star => "*",
            Tok::Slash => "/",
            Tok::Percent => "%",
            Tok::Bang => "!",
            Tok::Eq => "=",
            Tok::EqEq => "==",
            Tok::NotEq => "!=",
            Tok::Lt => "<",
            Tok::Le => "<=",
            Tok::Gt => ">",
            Tok::Ge => ">=",
            Tok::AndAnd => "&&",
            Tok::OrOr => "||",
            Tok::Pipe => "|",
            Tok::Amp => "&",
            Tok::PlusEq => "+=",
            Tok::MinusEq => "-=",
            Tok::StarEq => "*=",
            Tok::SlashEq => "/=",
            Tok::PercentEq => "%=",
            Tok::Question => "?",
            _ => "?",
        }
    }
}

fn keyword(s: &str) -> Option<Tok> {
    Some(match s {
        "let" => Tok::Let,
        "mut" => Tok::Mut,
        "fn" => Tok::Fn,
        "return" => Tok::Return,
        "if" => Tok::If,
        "else" => Tok::Else,
        "while" => Tok::While,
        "loop" => Tok::Loop,
        "for" => Tok::For,
        "in" => Tok::In,
        "break" => Tok::Break,
        "continue" => Tok::Continue,
        "match" => Tok::Match,
        "true" => Tok::True,
        "false" => Tok::False,
        "none" => Tok::None,
        "struct" => Tok::Struct,
        "enum" => Tok::Enum,
        "impl" => Tok::Impl,
        "self" => Tok::SelfValue,
        "Self" => Tok::SelfType,
        "use" => Tok::Use,
        "class" => Tok::Class,
        "static" => Tok::Static,
        "super" => Tok::Super,
        "as" => Tok::As,
        _ => return None,
    })
}

/// Words from other languages a beginner might type, and what Mixtape uses.
fn foreign_word(s: &str) -> Option<&'static str> {
    Some(match s {
        "null" | "nil" | "None" | "undefined" => "Mixtape writes \"nothing\" as `none`",
        "var" | "const" => "declare variables with `let` (or `let mut` to change them later)",
        "function" | "func" | "def" => "declare functions with `fn`",
        "elif" | "elseif" | "elsif" => "write `else if`",
        "and" => "write `&&` for \"and\"",
        "or" => "write `||` for \"or\"",
        "not" => "write `!` for \"not\"",
        "this" => "inside methods, the object is `self`",
        _ => return None,
    })
}

pub struct Lexer<'a> {
    src: &'a [u8],
    text: &'a str,
    pos: usize,
    end: usize,
}

pub type Spanned = (Tok, Span);

impl<'a> Lexer<'a> {
    /// Lex `text[start..end]` (positions stay relative to the whole text).
    pub fn new(text: &'a str, start: usize, end: usize) -> Self {
        Lexer { src: text.as_bytes(), text, pos: start, end }
    }

    pub fn tokenize(mut self) -> Result<Vec<Spanned>, Error> {
        let mut out = Vec::new();
        loop {
            let t = self.next()?;
            let eof = t.0 == Tok::Eof;
            out.push(t);
            if eof {
                return Ok(out);
            }
        }
    }

    fn peek(&self, k: usize) -> u8 {
        if self.pos + k < self.end {
            self.src[self.pos + k]
        } else {
            0
        }
    }

    fn skip_space(&mut self) -> Result<(), Error> {
        loop {
            let c = self.peek(0);
            if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r' {
                self.pos += 1;
            } else if c == b'/' && self.peek(1) == b'/' {
                while self.pos < self.end && self.src[self.pos] != b'\n' {
                    self.pos += 1;
                }
            } else if c == b'/' && self.peek(1) == b'*' {
                let start = self.pos;
                self.pos += 2;
                let mut depth = 1;
                while depth > 0 {
                    if self.pos >= self.end {
                        return Err(Error::new(Span::new(start, start + 2), "this comment is never closed").help("end it with `*/`"));
                    }
                    if self.peek(0) == b'/' && self.peek(1) == b'*' {
                        depth += 1;
                        self.pos += 2;
                    } else if self.peek(0) == b'*' && self.peek(1) == b'/' {
                        depth -= 1;
                        self.pos += 2;
                    } else {
                        self.pos += 1;
                    }
                }
            } else {
                return Ok(());
            }
        }
    }

    fn next(&mut self) -> Result<Spanned, Error> {
        self.skip_space()?;
        let start = self.pos;
        if self.pos >= self.end {
            return Ok((Tok::Eof, Span::new(start, start)));
        }
        let c = self.peek(0);
        if c.is_ascii_digit() {
            return self.number();
        }
        if c == b'_' || c.is_ascii_alphabetic() || c >= 0x80 {
            while self.pos < self.end {
                let ch = self.text[self.pos..].chars().next().unwrap_or(' ');
                if ch == '_' || ch.is_alphanumeric() {
                    self.pos += ch.len_utf8();
                } else {
                    break;
                }
            }
            let word = &self.text[start..self.pos];
            let span = Span::new(start, self.pos);
            if let Some(k) = keyword(word) {
                return Ok((k, span));
            }
            return Ok((Tok::Ident(word.to_owned()), span));
        }
        if c == b'"' {
            return self.string();
        }
        let two = [c, self.peek(1)];
        let three = [c, self.peek(1), self.peek(2)];
        let (tok, len) = if &three == b"..=" {
            (Tok::DotDotEq, 3)
        } else {
            match &two {
                b".." => (Tok::DotDot, 2),
                b"::" => (Tok::ColonColon, 2),
                b"->" => (Tok::Arrow, 2),
                b"=>" => (Tok::FatArrow, 2),
                b"==" => (Tok::EqEq, 2),
                b"!=" => (Tok::NotEq, 2),
                b"<=" => (Tok::Le, 2),
                b">=" => (Tok::Ge, 2),
                b"&&" => (Tok::AndAnd, 2),
                b"||" => (Tok::OrOr, 2),
                b"+=" => (Tok::PlusEq, 2),
                b"-=" => (Tok::MinusEq, 2),
                b"*=" => (Tok::StarEq, 2),
                b"/=" => (Tok::SlashEq, 2),
                b"%=" => (Tok::PercentEq, 2),
                b"#{" => (Tok::HashBrace, 2),
                _ => {
                    let t = match c {
                        b'(' => Tok::LParen,
                        b')' => Tok::RParen,
                        b'{' => Tok::LBrace,
                        b'}' => Tok::RBrace,
                        b'[' => Tok::LBracket,
                        b']' => Tok::RBracket,
                        b',' => Tok::Comma,
                        b'.' => Tok::Dot,
                        b':' => Tok::Colon,
                        b';' => Tok::Semi,
                        b'+' => Tok::Plus,
                        b'-' => Tok::Minus,
                        b'*' => Tok::Star,
                        b'/' => Tok::Slash,
                        b'%' => Tok::Percent,
                        b'!' => Tok::Bang,
                        b'=' => Tok::Eq,
                        b'<' => Tok::Lt,
                        b'>' => Tok::Gt,
                        b'|' => Tok::Pipe,
                        b'&' => Tok::Amp,
                        b'?' => Tok::Question,
                        b'\'' => {
                            return Err(Error::new(Span::new(start, start + 1), "strings use double quotes").help("strings go in double quotes: write \"text\" instead of 'text'"));
                        }
                        _ => {
                            let ch = self.text[start..].chars().next().unwrap_or('?');
                            return Err(Error::new(Span::new(start, start + ch.len_utf8()), format!("`{ch}` isn't part of Mixtape")));
                        }
                    };
                    (t, 1)
                }
            }
        };
        self.pos += len;
        Ok((tok, Span::new(start, self.pos)))
    }

    fn number(&mut self) -> Result<Spanned, Error> {
        let start = self.pos;
        if self.peek(0) == b'0' && (self.peek(1) == b'x' || self.peek(1) == b'X') {
            self.pos += 2;
            let s = self.pos;
            while self.peek(0).is_ascii_hexdigit() || self.peek(0) == b'_' {
                self.pos += 1;
            }
            let digits: String = self.text[s..self.pos].chars().filter(|&c| c != '_').collect();
            let span = Span::new(start, self.pos);
            let v = u64::from_str_radix(&digits, 16).map_err(|_| Error::new(span, "this hex number isn't valid"))?;
            return Ok((Tok::Int(v as i64), span));
        }
        let mut float = false;
        while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' {
            self.pos += 1;
        }
        // `1.5` is a float, but `1..5` is a range and `1.max(2)` a method call.
        if self.peek(0) == b'.' && self.peek(1).is_ascii_digit() {
            float = true;
            self.pos += 1;
            while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' {
                self.pos += 1;
            }
        }
        if (self.peek(0) == b'e' || self.peek(0) == b'E') && (self.peek(1).is_ascii_digit() || ((self.peek(1) == b'-' || self.peek(1) == b'+') && self.peek(2).is_ascii_digit())) {
            float = true;
            self.pos += 2;
            while self.peek(0).is_ascii_digit() {
                self.pos += 1;
            }
        }
        let span = Span::new(start, self.pos);
        let digits: String = self.text[start..self.pos].chars().filter(|&c| c != '_').collect();
        if float {
            let v = digits.parse::<f64>().map_err(|_| Error::new(span, "this number isn't valid"))?;
            Ok((Tok::Float(v), span))
        } else {
            let v = digits.parse::<i64>().map_err(|_| Error::new(span, "this number is too big").help("whole numbers go up to 9223372036854775807; add `.0` to make it a float"))?;
            Ok((Tok::Int(v), span))
        }
    }

    fn string(&mut self) -> Result<Spanned, Error> {
        let start = self.pos;
        self.pos += 1;
        let mut pieces = Vec::new();
        let mut text = String::new();
        loop {
            if self.pos >= self.end {
                return Err(Error::new(Span::new(start, start + 1), "this string is never closed").help("end it with `\"`"));
            }
            let c = self.peek(0);
            match c {
                b'"' => {
                    self.pos += 1;
                    break;
                }
                b'\\' => {
                    let esc = self.peek(1);
                    let ch = match esc {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'0' => '\0',
                        b'\\' => '\\',
                        b'"' => '"',
                        b'{' => '{',
                        b'}' => '}',
                        _ => {
                            return Err(Error::new(Span::new(self.pos, self.pos + 2), "unknown escape").help("known escapes: \\n \\t \\r \\0 \\\\ \\\" \\{ \\}"));
                        }
                    };
                    text.push(ch);
                    self.pos += 2;
                }
                b'{' if self.peek(1) == b'{' => {
                    text.push('{');
                    self.pos += 2;
                }
                b'}' if self.peek(1) == b'}' => {
                    text.push('}');
                    self.pos += 2;
                }
                b'{' => {
                    let open = self.pos;
                    self.pos += 1;
                    let code_start = self.pos;
                    let mut depth = 1;
                    while depth > 0 {
                        if self.pos >= self.end {
                            return Err(Error::new(Span::new(open, open + 1), "this `{` in the string is never closed").help("to write a plain `{` in a string, double it: `{{`"));
                        }
                        match self.peek(0) {
                            b'{' => depth += 1,
                            b'}' => depth -= 1,
                            b'\\' if self.peek(1) == b'"' => {
                                return Err(Error::new(Span::new(self.pos, self.pos + 2), "no `\\` needed before quotes inside `{...}`").help("write them plainly: \"hits {shared.get(\"hits\", 0)}\""));
                            }
                            b'"' => {
                                // A nested string: skip it whole.
                                self.pos += 1;
                                while self.pos < self.end && self.peek(0) != b'"' {
                                    if self.peek(0) == b'\\' {
                                        self.pos += 1;
                                    }
                                    self.pos += 1;
                                }
                            }
                            _ => {}
                        }
                        self.pos += 1;
                    }
                    let code_end = self.pos - 1;
                    if self.text[code_start..code_end].trim().is_empty() {
                        return Err(Error::new(Span::new(open, self.pos), "empty `{}` in a string").help("put a value inside, like \"{score}\", or write `{{}}` for plain braces"));
                    }
                    if !text.is_empty() {
                        pieces.push(StrPiece::Text(std::mem::take(&mut text)));
                    }
                    pieces.push(StrPiece::Code(code_start as u32, code_end as u32));
                }
                _ => {
                    let ch = self.text[self.pos..].chars().next().unwrap_or(' ');
                    text.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        if !text.is_empty() || pieces.is_empty() {
            pieces.push(StrPiece::Text(text));
        }
        Ok((Tok::Str(pieces), Span::new(start, self.pos)))
    }
}

/// A hint for a word from another language, if it is one.
pub fn foreign_hint(word: &str) -> Option<&'static str> {
    foreign_word(word)
}
