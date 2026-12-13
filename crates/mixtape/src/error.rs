//! Errors, written for people new to programming: what went wrong, where
//! (with the line and a caret under the spot), and a `help:` line saying
//! what to do about it.

use std::fmt;

/// A byte range in a script's source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Span { start: start as u32, end: end.max(start) as u32 }
    }

    pub fn to(self, other: Span) -> Span {
        Span { start: self.start.min(other.start), end: self.end.max(other.end) }
    }
}

/// One frame of a runtime error's trace: the function and where in it.
#[derive(Debug, Clone)]
pub struct TraceFrame {
    pub function: String,
    pub file: String,
    pub line: usize,
    pub col: usize,
}

/// A compile or runtime error.
#[derive(Debug, Clone)]
pub struct Error {
    pub message: String,
    pub span: Span,
    pub help: Option<String>,
    /// The script's name (`song.tape`) and source, once known.
    pub file: Option<(String, std::rc::Rc<str>)>,
    /// For a runtime error: the calls that led to it, innermost first.
    pub trace: Vec<TraceFrame>,
    pub runtime: bool,
}

impl Error {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Error { message: message.into(), span, help: None, file: None, trace: Vec::new(), runtime: false }
    }

    /// An error without a place yet (the machine adds it).
    pub fn msg(message: impl Into<String>) -> Self {
        Error::new(Span::default(), message)
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn in_file(mut self, name: &str, src: &std::rc::Rc<str>) -> Self {
        if self.file.is_none() {
            self.file = Some((name.to_owned(), src.clone()));
        }
        self
    }

    /// The line and column (both from 1) of the error.
    pub fn line_col(&self) -> Option<(usize, usize)> {
        self.file.as_ref().map(|(_, src)| line_col(src, self.span.start as usize))
    }

    /// The error as Rust-style text: the message, the file and position, the
    /// source line with carets under the spot, the help, and the trace.
    pub fn render(&self) -> String {
        let mut out = format!("error: {}\n", self.message);
        if let Some((name, src)) = &self.file {
            let (line, col) = line_col(src, self.span.start as usize);
            let text = src.lines().nth(line - 1).unwrap_or("");
            let num = line.to_string();
            let pad = " ".repeat(num.len());
            out += &format!("{pad}--> {name}:{line}:{col}\n");
            out += &format!("{pad} |\n");
            out += &format!("{num} | {}\n", text.replace('\t', " "));
            let width = {
                let end = (self.span.end as usize).min(src.len());
                let line_end = (self.span.start as usize) + text.len().saturating_sub(col - 1);
                src.get(self.span.start as usize..end.min(line_end)).map_or(1, |s| s.chars().count()).max(1)
            };
            let lead: String = text.chars().take(col - 1).map(|c| if c == '\t' { ' ' } else { ' ' }).collect();
            out += &format!("{pad} | {lead}{}\n", "^".repeat(width));
        }
        if let Some(h) = &self.help {
            out += &format!("   = help: {h}\n");
        }
        for f in &self.trace {
            out += &format!("   = in `{}` at {}:{}:{}\n", f.function, f.file, f.line, f.col);
        }
        out
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.render().trim_end())
    }
}

impl std::error::Error for Error {}

/// Line and column (both from 1, the column in characters) of byte `pos`.
pub fn line_col(src: &str, pos: usize) -> (usize, usize) {
    let pos = pos.min(src.len());
    let before = &src[..pos];
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, src[line_start..pos].chars().count() + 1)
}

/// The closest name to `wanted` among `names` (for "did you mean ...?").
pub fn closest<'a>(wanted: &str, names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (wanted.chars().count() / 3).max(1);
    let lower = wanted.to_lowercase();
    names
        .into_iter()
        .filter(|n| *n != wanted)
        .map(|n| (edit_distance(&lower, &n.to_lowercase()), n))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, _)| *d)
        .map(|(_, n)| n)
}

fn edit_distance(a: &str, b: &str) -> usize {
    // Optimal string alignment: a swapped pair of letters counts as one edit.
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=b.len() {
        d[0][j] = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = (a[i - 1] != b[j - 1]) as usize;
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[a.len()][b.len()]
}
