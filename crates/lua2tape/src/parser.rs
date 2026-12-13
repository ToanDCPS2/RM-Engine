//! Lua 5.1 syntax (plus LuaJIT's `goto` / labels, which are rejected).

use crate::lexer::{Tok, Token};

#[derive(Debug, Clone)]
pub enum Expr {
    Nil,
    True,
    False,
    Num(f64, bool),
    Str(String),
    Vararg,
    Func(Box<FuncBody>),
    Table(Vec<Field>),
    Bin(&'static str, Box<Expr>, Box<Expr>),
    Un(&'static str, Box<Expr>),
    Name(String),
    Index(Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Method(Box<Expr>, String, Vec<Expr>),
    Paren(Box<Expr>),
}

#[derive(Debug, Clone)]
pub enum Field {
    Pos(Expr),
    Named(String, Expr),
    Keyed(Expr, Expr),
}

#[derive(Debug, Clone)]
pub struct FuncBody {
    pub params: Vec<String>,
    pub vararg: bool,
    pub body: Block,
    /// `function a:b()`: an implicit `self` first.
    pub method: bool,
}

pub type Block = Vec<Stat>;

#[derive(Debug, Clone)]
pub enum Stat {
    Local(Vec<String>, Vec<Expr>),
    Assign(Vec<Expr>, Vec<Expr>),
    Call(Expr),
    Do(Block),
    While(Expr, Block),
    Repeat(Block, Expr),
    If(Vec<(Expr, Block)>, Option<Block>),
    NumFor(String, Expr, Expr, Option<Expr>, Block),
    GenFor(Vec<String>, Vec<Expr>, Block),
    /// `function a.b.c()` / `function a:b()`: the name path.
    Function(Vec<String>, FuncBody),
    LocalFunction(String, FuncBody),
    Return(Vec<Expr>),
    Break,
}

pub fn parse(tokens: Vec<Token>) -> Result<Block, String> {
    let mut p = Parser { t: tokens, i: 0 };
    let b = p.block()?;
    if p.peek() != &Tok::Eof {
        return Err(p.err("expected the end of the file"));
    }
    Ok(b)
}

struct Parser {
    t: Vec<Token>,
    i: usize,
}

const BINARY: &[(&str, u8, u8)] = &[
    ("or", 1, 1),
    ("and", 2, 2),
    ("<", 3, 3),
    (">", 3, 3),
    ("<=", 3, 3),
    (">=", 3, 3),
    ("~=", 3, 3),
    ("!=", 3, 3),
    ("==", 3, 3),
    ("..", 5, 4),
    ("+", 6, 6),
    ("-", 6, 6),
    ("*", 7, 7),
    ("/", 7, 7),
    ("%", 7, 7),
    ("^", 10, 9),
];
const UNARY_PRIORITY: u8 = 8;

impl Parser {
    fn peek(&self) -> &Tok {
        &self.t[self.i].tok
    }

    fn peek_at(&self, n: usize) -> &Tok {
        &self.t[(self.i + n).min(self.t.len() - 1)].tok
    }

    fn next(&mut self) -> Tok {
        let t = self.t[self.i].tok.clone();
        if self.i < self.t.len() - 1 {
            self.i += 1;
        }
        t
    }

    fn err(&self, msg: &str) -> String {
        let shown = match self.peek() {
            Tok::Name(n) => n.clone(),
            Tok::Num(n, _) => n.to_string(),
            Tok::Str(s) => format!("\"{s}\""),
            Tok::Sym(s) => s.to_string(),
            Tok::Eof => "the end of the file".into(),
        };
        format!("line {}: {msg} (found `{shown}`)", self.t[self.i].line)
    }

    fn is(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }

    fn accept(&mut self, s: &str) -> bool {
        if self.is(s) {
            self.next();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, s: &str) -> Result<(), String> {
        if self.accept(s) {
            Ok(())
        } else {
            Err(self.err(&format!("expected `{s}`")))
        }
    }

    fn name(&mut self) -> Result<String, String> {
        match self.peek().clone() {
            Tok::Name(n) => {
                self.next();
                Ok(n)
            }
            _ => Err(self.err("expected a name")),
        }
    }

    fn block_end(&self) -> bool {
        matches!(self.peek(), Tok::Eof) || ["end", "else", "elseif", "until"].iter().any(|s| self.is(s))
    }

    fn block(&mut self) -> Result<Block, String> {
        let mut out = Vec::new();
        while !self.block_end() {
            if self.accept(";") {
                continue;
            }
            if self.is("return") {
                self.next();
                let vals = if self.block_end() || self.is(";") { vec![] } else { self.exprlist()? };
                self.accept(";");
                out.push(Stat::Return(vals));
                // Lua allows nothing after `return`; be lenient and keep reading.
                continue;
            }
            out.push(self.statement()?);
        }
        Ok(out)
    }

    fn statement(&mut self) -> Result<Stat, String> {
        let Tok::Sym(s) = self.peek().clone() else { return self.expr_statement() };
        match s {
            "break" => {
                self.next();
                Ok(Stat::Break)
            }
            "goto" | "::" => Err(self.err("`goto` and labels aren't supported")),
            "do" => {
                self.next();
                let b = self.block()?;
                self.expect("end")?;
                Ok(Stat::Do(b))
            }
            "while" => {
                self.next();
                let c = self.expr(0)?;
                self.expect("do")?;
                let b = self.block()?;
                self.expect("end")?;
                Ok(Stat::While(c, b))
            }
            "repeat" => {
                self.next();
                let b = self.block()?;
                self.expect("until")?;
                let c = self.expr(0)?;
                Ok(Stat::Repeat(b, c))
            }
            "if" => {
                self.next();
                let mut arms = vec![];
                let c = self.expr(0)?;
                self.expect("then")?;
                arms.push((c, self.block()?));
                let mut other = None;
                loop {
                    if self.accept("elseif") {
                        let c = self.expr(0)?;
                        self.expect("then")?;
                        arms.push((c, self.block()?));
                    } else if self.accept("else") {
                        other = Some(self.block()?);
                        self.expect("end")?;
                        break;
                    } else {
                        self.expect("end")?;
                        break;
                    }
                }
                Ok(Stat::If(arms, other))
            }
            "for" => {
                self.next();
                let first = self.name()?;
                if self.accept("=") {
                    let a = self.expr(0)?;
                    self.expect(",")?;
                    let b = self.expr(0)?;
                    let step = if self.accept(",") { Some(self.expr(0)?) } else { None };
                    self.expect("do")?;
                    let body = self.block()?;
                    self.expect("end")?;
                    Ok(Stat::NumFor(first, a, b, step, body))
                } else {
                    let mut names = vec![first];
                    while self.accept(",") {
                        names.push(self.name()?);
                    }
                    self.expect("in")?;
                    let exprs = self.exprlist()?;
                    self.expect("do")?;
                    let body = self.block()?;
                    self.expect("end")?;
                    Ok(Stat::GenFor(names, exprs, body))
                }
            }
            "function" => {
                self.next();
                let mut path = vec![self.name()?];
                let mut method = false;
                while self.accept(".") {
                    path.push(self.name()?);
                }
                if self.accept(":") {
                    path.push(self.name()?);
                    method = true;
                }
                let mut f = self.funcbody()?;
                f.method = method;
                Ok(Stat::Function(path, f))
            }
            "local" => {
                self.next();
                if self.accept("function") {
                    let n = self.name()?;
                    let f = self.funcbody()?;
                    return Ok(Stat::LocalFunction(n, f));
                }
                let mut names = vec![self.name()?];
                // Lua 5.4 attributes (`<const>`) aren't LuaJIT's; skip them anyway.
                while self.accept(",") {
                    names.push(self.name()?);
                }
                let vals = if self.accept("=") { self.exprlist()? } else { vec![] };
                Ok(Stat::Local(names, vals))
            }
            _ => self.expr_statement(),
        }
    }

    fn expr_statement(&mut self) -> Result<Stat, String> {
        let e = self.suffixed()?;
        if self.is("=") || self.is(",") {
            let mut targets = vec![e];
            while self.accept(",") {
                targets.push(self.suffixed()?);
            }
            self.expect("=")?;
            let vals = self.exprlist()?;
            for t in &targets {
                if !matches!(t, Expr::Name(_) | Expr::Index(..)) {
                    return Err(self.err("can't assign to this"));
                }
            }
            return Ok(Stat::Assign(targets, vals));
        }
        match e {
            Expr::Call(..) | Expr::Method(..) => Ok(Stat::Call(e)),
            _ => Err(self.err("expected a statement")),
        }
    }

    fn exprlist(&mut self) -> Result<Vec<Expr>, String> {
        let mut v = vec![self.expr(0)?];
        while self.accept(",") {
            v.push(self.expr(0)?);
        }
        Ok(v)
    }

    fn funcbody(&mut self) -> Result<FuncBody, String> {
        self.expect("(")?;
        let mut params = vec![];
        let mut vararg = false;
        if !self.is(")") {
            loop {
                if self.accept("...") {
                    vararg = true;
                    break;
                }
                params.push(self.name()?);
                if !self.accept(",") {
                    break;
                }
            }
        }
        self.expect(")")?;
        let body = self.block()?;
        self.expect("end")?;
        Ok(FuncBody { params, vararg, body, method: false })
    }

    fn expr(&mut self, limit: u8) -> Result<Expr, String> {
        let mut left = if let Some(op) = ["not", "-", "#"].into_iter().find(|s| self.is(s)) {
            self.next();
            let e = self.expr(UNARY_PRIORITY)?;
            match (op, e) {
                ("-", Expr::Num(n, i)) => Expr::Num(-n, i),
                (op, e) => Expr::Un(op, Box::new(e)),
            }
        } else {
            self.simple()?
        };
        loop {
            let Tok::Sym(s) = self.peek().clone() else { break };
            let Some(&(op, l, r)) = BINARY.iter().find(|(o, _, _)| *o == s) else { break };
            if l <= limit {
                break;
            }
            self.next();
            let right = self.expr(r)?;
            let op = if op == "!=" { "~=" } else { op };
            left = Expr::Bin(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn simple(&mut self) -> Result<Expr, String> {
        Ok(match self.peek().clone() {
            Tok::Num(n, i) => {
                self.next();
                Expr::Num(n, i)
            }
            Tok::Str(s) => {
                self.next();
                Expr::Str(s)
            }
            Tok::Sym("nil") => {
                self.next();
                Expr::Nil
            }
            Tok::Sym("true") => {
                self.next();
                Expr::True
            }
            Tok::Sym("false") => {
                self.next();
                Expr::False
            }
            Tok::Sym("...") => {
                self.next();
                Expr::Vararg
            }
            Tok::Sym("function") => {
                self.next();
                Expr::Func(Box::new(self.funcbody()?))
            }
            Tok::Sym("{") => self.table()?,
            _ => self.suffixed()?,
        })
    }

    fn table(&mut self) -> Result<Expr, String> {
        self.expect("{")?;
        let mut fields = vec![];
        while !self.is("}") {
            if self.accept("[") {
                let k = self.expr(0)?;
                self.expect("]")?;
                self.expect("=")?;
                fields.push(Field::Keyed(k, self.expr(0)?));
            } else if matches!(self.peek(), Tok::Name(_)) && matches!(self.peek_at(1), Tok::Sym("=")) {
                let n = self.name()?;
                self.next();
                fields.push(Field::Named(n, self.expr(0)?));
            } else {
                fields.push(Field::Pos(self.expr(0)?));
            }
            if !self.accept(",") && !self.accept(";") {
                break;
            }
        }
        self.expect("}")?;
        Ok(Expr::Table(fields))
    }

    fn primary(&mut self) -> Result<Expr, String> {
        match self.peek().clone() {
            Tok::Name(n) => {
                self.next();
                Ok(Expr::Name(n))
            }
            Tok::Sym("(") => {
                self.next();
                let e = self.expr(0)?;
                self.expect(")")?;
                Ok(Expr::Paren(Box::new(e)))
            }
            _ => Err(self.err("expected an expression")),
        }
    }

    fn suffixed(&mut self) -> Result<Expr, String> {
        let mut e = self.primary()?;
        loop {
            match self.peek().clone() {
                Tok::Sym(".") => {
                    self.next();
                    let n = self.name()?;
                    e = Expr::Index(Box::new(e), Box::new(Expr::Str(n)));
                }
                Tok::Sym("[") => {
                    self.next();
                    let k = self.expr(0)?;
                    self.expect("]")?;
                    e = Expr::Index(Box::new(e), Box::new(k));
                }
                Tok::Sym(":") => {
                    self.next();
                    let n = self.name()?;
                    let args = self.args()?;
                    e = Expr::Method(Box::new(e), n, args);
                }
                Tok::Sym("(") | Tok::Sym("{") | Tok::Str(_) => {
                    let args = self.args()?;
                    e = Expr::Call(Box::new(e), args);
                }
                _ => break,
            }
        }
        Ok(e)
    }

    fn args(&mut self) -> Result<Vec<Expr>, String> {
        match self.peek().clone() {
            Tok::Str(s) => {
                self.next();
                Ok(vec![Expr::Str(s)])
            }
            Tok::Sym("{") => Ok(vec![self.table()?]),
            Tok::Sym("(") => {
                self.next();
                if self.accept(")") {
                    return Ok(vec![]);
                }
                let v = self.exprlist()?;
                self.expect(")")?;
                Ok(v)
            }
            _ => Err(self.err("expected arguments")),
        }
    }
}
