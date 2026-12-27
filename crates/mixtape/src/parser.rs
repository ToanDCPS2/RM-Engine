//! Tokens → [`ast`](crate::ast), with errors that say what was expected and
//! how to fix it.

use crate::ast::*;
use crate::error::{Error, Span};
use crate::lexer::{foreign_hint, Lexer, Spanned, StrPiece, Tok};

pub fn parse_module(src: &str) -> Result<Module, Error> {
    let toks = Lexer::new(src, 0, src.len()).tokenize()?;
    let mut p = Parser { src, toks, pos: 0, no_struct: false, handlers: 0 };
    let mut stmts = Vec::new();
    while !p.at(&Tok::Eof) {
        let s = p.stmt(true)?;
        // A bare expression at the top level needs its `;` too.
        if let Stmt::Expr(e) = &s {
            if !p.eat(&Tok::Semi) && !block_like(e) && !p.at(&Tok::Eof) {
                return Err(p.expected_semi(e.span));
            }
        }
        stmts.push(s);
    }
    Ok(Module { stmts })
}

/// The function name an `on`/`after` block compiles to: `"on beat#0"`.
pub fn handler_name(phase: &str, event: &str, n: usize) -> String {
    format!("{phase} {event}#{n}")
}

/// Reads a handler function's name back: (phase, event, order).
pub fn parse_handler_name(name: &str) -> Option<(&str, &str, usize)> {
    let (phase, rest) = name.split_once(' ')?;
    let (event, n) = rest.rsplit_once('#')?;
    Some((phase, event, n.parse().ok()?))
}

fn block_like(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Block(_) | ExprKind::If(..) | ExprKind::While(..) | ExprKind::Loop(_) | ExprKind::For(..) | ExprKind::Match(..))
}

struct Parser<'a> {
    src: &'a str,
    toks: Vec<Spanned>,
    pos: usize,
    /// In an `if` / `while` / `match` / `for` head, `Name {` starts the body,
    /// not a struct literal (as in Rust).
    no_struct: bool,
    /// `on`/`after` blocks seen so far (they become functions named
    /// `on beat#0`, `after note_hit#1`, ...: names no script can write).
    handlers: usize,
}

type R<T> = Result<T, Error>;

impl<'a> Parser<'a> {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].0
    }

    fn peek_at(&self, k: usize) -> &Tok {
        &self.toks[(self.pos + k).min(self.toks.len() - 1)].0
    }

    fn span(&self) -> Span {
        self.toks[self.pos].1
    }

    fn prev_span(&self) -> Span {
        self.toks[self.pos.saturating_sub(1)].1
    }

    fn at(&self, t: &Tok) -> bool {
        self.peek() == t
    }

    fn bump(&mut self) -> Spanned {
        let t = self.toks[self.pos].clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.at(t) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn unexpected(&self, what: &str) -> Error {
        let t = self.peek();
        let mut e = Error::new(self.span(), format!("expected {what}, found {}", t.describe()));
        if let Tok::Ident(w) = t {
            if let Some(h) = foreign_hint(w) {
                e = e.help(h);
            }
        }
        e
    }

    fn expect(&mut self, t: &Tok, what: &str) -> R<Span> {
        if self.at(t) {
            Ok(self.bump().1)
        } else {
            Err(self.unexpected(what))
        }
    }

    fn expected_semi(&self, after: Span) -> Error {
        let at = Span::new(after.end as usize, after.end as usize + 1);
        let found = self.peek().describe();
        Error::new(at, format!("expected `;` here, found {found}")).help("end each statement with `;`")
    }

    fn ident(&mut self, what: &str) -> R<(String, Span)> {
        match self.peek().clone() {
            Tok::Ident(s) => {
                let sp = self.bump().1;
                Ok((s, sp))
            }
            t if !t.text().is_empty() && t.text().chars().all(|c| c.is_ascii_alphabetic()) => {
                let sp = self.span();
                Err(Error::new(sp, format!("`{}` is a keyword, so it can't be used as {what}", t.text())).help("pick another name"))
            }
            _ => Err(self.unexpected(what)),
        }
    }

    fn type_name(&mut self) -> R<TypeName> {
        // `&`, `&mut` are accepted and ignored, for people used to Rust.
        if self.eat(&Tok::Amp) {
            self.eat(&Tok::Mut);
        }
        let (name, span) = if self.at(&Tok::SelfType) {
            ("Self".to_owned(), self.bump().1)
        } else {
            self.ident("a type name")?
        };
        Ok(TypeName { name, span })
    }

    // ---------------------------------------------------------- statements

    fn stmt(&mut self, top: bool) -> R<Stmt> {
        if let Tok::Ident(w) = self.peek() {
            if (w == "on" || w == "after") && matches!(self.peek_at(1), Tok::Ident(_)) && matches!(self.peek_at(2), Tok::LParen | Tok::LBrace) {
                if !top {
                    return Err(Error::new(self.span(), format!("`{w}` blocks go at the top level of a script")).help("move this block out of the function or block it's in"));
                }
                return Ok(Stmt::Item(Item::Fn(self.handler_decl()?)));
            }
        }
        match self.peek() {
            Tok::Fn if matches!(self.peek_at(1), Tok::Ident(_)) => Ok(Stmt::Item(Item::Fn(self.fn_decl(false)?))),
            Tok::Struct => Ok(Stmt::Item(self.struct_decl()?)),
            Tok::Enum => Ok(Stmt::Item(self.enum_decl()?)),
            Tok::Impl => Ok(Stmt::Item(self.impl_decl()?)),
            Tok::Use => Ok(Stmt::Item(self.use_decl()?)),
            Tok::Class => Ok(Stmt::Item(self.class_decl()?)),
            Tok::Let => self.let_stmt(),
            Tok::Ident(w) if foreign_hint(w).is_some() && matches!(w.as_str(), "var" | "const" | "function" | "func" | "def") && matches!(self.peek_at(1), Tok::Ident(_)) => {
                let h = foreign_hint(w).unwrap_or_default();
                Err(Error::new(self.span(), format!("`{w}` isn't a Mixtape keyword")).help(h))
            }
            // As in Rust, an `if` / `match` / loop statement ends at its
            // closing brace when a `(` or `[` follows: the next line's
            // `(a)` isn't a call of the block's value.
            Tok::If | Tok::While | Tok::Loop | Tok::For | Tok::Match => {
                let start = self.pos;
                let e = self.primary()?;
                if matches!(self.peek(), Tok::LParen | Tok::LBracket) {
                    return Ok(Stmt::Expr(e));
                }
                self.pos = start;
                Ok(Stmt::Expr(self.expr()?))
            }
            _ => {
                let _ = top;
                Ok(Stmt::Expr(self.expr()?))
            }
        }
    }

    fn let_stmt(&mut self) -> R<Stmt> {
        let start = self.bump().1;
        let pattern = self.pattern(true)?;
        let ty = if self.eat(&Tok::Colon) { Some(self.type_name()?) } else { None };
        if !self.at(&Tok::Eq) {
            if self.at(&Tok::Semi) {
                return Err(Error::new(pattern.span, "this variable needs a starting value").help("give it one with `=`, like `let score = 0;` (use `none` for \"nothing yet\")"));
            }
            return Err(self.unexpected("`=`"));
        }
        self.bump();
        let value = self.expr()?;
        let span = start.to(value.span);
        if !self.eat(&Tok::Semi) {
            return Err(self.expected_semi(value.span));
        }
        Ok(Stmt::Let { pattern, ty, value, span })
    }

    fn fn_decl(&mut self, method: bool) -> R<FnDecl> {
        let start = self.expect(&Tok::Fn, "`fn`")?;
        let (name, name_span) = self.ident("a function name")?;
        self.expect(&Tok::LParen, "`(` after the function's name")?;
        let mut params = Vec::new();
        let mut self_kind = SelfKind::None;
        // `self`, `&self`, `mut self`, `&mut self` first, in methods.
        let save = self.pos;
        let amp = self.eat(&Tok::Amp);
        let m = self.eat(&Tok::Mut);
        if self.at(&Tok::SelfValue) {
            let sp = self.bump().1;
            if !method {
                return Err(Error::new(sp, "`self` only works in functions inside an `impl` block").help("move this function into `impl YourType { ... }`"));
            }
            self_kind = if m { SelfKind::Mutable } else { SelfKind::Shared };
            let _ = amp;
            if !self.at(&Tok::RParen) {
                self.expect(&Tok::Comma, "`,` or `)`")?;
            }
        } else {
            self.pos = save;
        }
        while !self.at(&Tok::RParen) {
            let mutable = self.eat(&Tok::Mut);
            let (pname, span) = self.ident("a parameter name")?;
            let ty = if self.eat(&Tok::Colon) { Some(self.type_name()?) } else { None };
            params.push(Param { name: pname, mutable, ty, span });
            if !self.at(&Tok::RParen) {
                self.expect(&Tok::Comma, "`,` or `)`")?;
            }
        }
        self.bump();
        let ret = if self.eat(&Tok::Arrow) { Some(self.type_name()?) } else { None };
        if !self.at(&Tok::LBrace) {
            return Err(self.unexpected("`{` to start the function's body"));
        }
        let body = self.block()?;
        let span = start.to(body.span);
        Ok(FnDecl { name, name_span, params, self_kind, ret, body, span })
    }

    /// `on beat(e) { ... }` / `after note_hit(e) { ... }` / `on ready { ... }`:
    /// an event handler, compiled as a top-level function the engine finds
    /// by its name (see [`handler_name`]).
    fn handler_decl(&mut self) -> R<FnDecl> {
        let (phase, start) = self.ident("`on` or `after`")?;
        let (event, name_span) = self.ident("an event name")?;
        let mut params = Vec::new();
        if self.eat(&Tok::LParen) {
            while !self.at(&Tok::RParen) {
                let mutable = self.eat(&Tok::Mut);
                let (pname, span) = self.ident("a parameter name")?;
                let ty = if self.eat(&Tok::Colon) { Some(self.type_name()?) } else { None };
                params.push(Param { name: pname, mutable, ty, span });
                if !self.at(&Tok::RParen) {
                    self.expect(&Tok::Comma, "`,` or `)`")?;
                }
            }
            self.bump();
            if params.len() > 1 {
                return Err(Error::new(name_span, format!("`{phase} {event}` takes one value, the event")).help(format!("write `{phase} {event}(e) {{ ... }}` and read the rest from `e`")));
            }
        }
        if !self.at(&Tok::LBrace) {
            return Err(self.unexpected("`{` to start the block"));
        }
        let body = self.block()?;
        let span = start.to(body.span);
        let name = handler_name(&phase, &event, self.handlers);
        self.handlers += 1;
        Ok(FnDecl { name, name_span, params, self_kind: SelfKind::None, ret: None, body, span })
    }

    fn struct_decl(&mut self) -> R<Item> {
        let start = self.bump().1;
        let (name, _) = self.ident("the struct's name")?;
        let mut fields = Vec::new();
        if self.eat(&Tok::Semi) {
            return Ok(Item::Struct(StructDecl { name, span: start.to(self.prev_span()), fields }));
        }
        self.expect(&Tok::LBrace, "`{` and the struct's fields")?;
        while !self.at(&Tok::RBrace) {
            let (f, sp) = self.ident("a field name")?;
            let ty = if self.eat(&Tok::Colon) { Some(self.type_name()?) } else { None };
            if fields.iter().any(|(n, _, _): &(String, _, _)| *n == f) {
                return Err(Error::new(sp, format!("the field `{f}` is listed twice")));
            }
            fields.push((f, ty, sp));
            if !self.at(&Tok::RBrace) {
                self.expect(&Tok::Comma, "`,` between fields")?;
            }
        }
        let end = self.bump().1;
        Ok(Item::Struct(StructDecl { name, span: start.to(end), fields }))
    }

    fn enum_decl(&mut self) -> R<Item> {
        let start = self.bump().1;
        let (name, _) = self.ident("the enum's name")?;
        self.expect(&Tok::LBrace, "`{` and the enum's variants")?;
        let mut variants = Vec::new();
        while !self.at(&Tok::RBrace) {
            let (v, sp) = self.ident("a variant name")?;
            let mut arity = 0;
            if self.eat(&Tok::LParen) {
                while !self.at(&Tok::RParen) {
                    self.type_name()?;
                    arity += 1;
                    if !self.at(&Tok::RParen) {
                        self.expect(&Tok::Comma, "`,` or `)`")?;
                    }
                }
                self.bump();
            }
            variants.push((v, arity, sp));
            if !self.at(&Tok::RBrace) {
                self.expect(&Tok::Comma, "`,` between variants")?;
            }
        }
        let end = self.bump().1;
        Ok(Item::Enum(EnumDecl { name, span: start.to(end), variants }))
    }

    fn impl_decl(&mut self) -> R<Item> {
        let start = self.bump().1;
        let (ty, _) = self.ident("the type to add functions to")?;
        self.expect(&Tok::LBrace, "`{`")?;
        let mut fns = Vec::new();
        while !self.at(&Tok::RBrace) {
            if !self.at(&Tok::Fn) {
                return Err(self.unexpected("`fn` (an `impl` block holds functions)"));
            }
            fns.push(self.fn_decl(true)?);
        }
        let end = self.bump().1;
        Ok(Item::Impl(ImplDecl { ty, span: start.to(end), fns }))
    }

    fn use_decl(&mut self) -> R<Item> {
        let start = self.bump().1;
        let (first, _) = self.ident("a name after `use`")?;
        let mut path = vec![first];
        while self.eat(&Tok::ColonColon) {
            path.push(self.ident("a name after `::`")?.0);
        }
        let name = if self.eat(&Tok::As) { self.ident("a name after `as`")?.0 } else { path.last().cloned().unwrap_or_default() };
        let end = self.expect(&Tok::Semi, "`;` after the `use`")?;
        Ok(Item::Use(UseDecl { name, path: path.join("."), span: start.to(end) }))
    }

    fn class_decl(&mut self) -> R<Item> {
        let start = self.bump().1;
        let (name, _) = self.ident("the class's name")?;
        let base = if self.eat(&Tok::Colon) { Some(self.ident("the class it extends")?.0) } else { None };
        self.expect(&Tok::LBrace, "`{` and the class's fields and methods")?;
        let mut fields: Vec<ClassField> = Vec::new();
        let mut methods: Vec<FnDecl> = Vec::new();
        while !self.at(&Tok::RBrace) {
            if self.at(&Tok::Fn) {
                methods.push(self.fn_decl(true)?);
                continue;
            }
            let fstart = self.span();
            let is_static = self.eat(&Tok::Static);
            if !self.at(&Tok::Let) {
                return Err(self.unexpected("`fn` or `let` (a class holds fields and methods)"));
            }
            self.bump();
            self.eat(&Tok::Mut);
            let (fname, fspan) = self.ident("a field name")?;
            let (mut get, mut set) = (false, false);
            if self.eat(&Tok::LBrace) {
                while !self.at(&Tok::RBrace) {
                    let (w, wspan) = self.ident("`get` or `set`")?;
                    match w.as_str() {
                        "get" => get = true,
                        "set" => set = true,
                        _ => return Err(Error::new(wspan, "a property lists `get`, `set` or both")),
                    }
                    if !self.at(&Tok::RBrace) {
                        self.expect(&Tok::Comma, "`,` or `}`")?;
                    }
                }
                self.bump();
            }
            let init = if self.eat(&Tok::Eq) { Some(self.expr()?) } else { None };
            let end = self.expect(&Tok::Semi, "`;` after the field")?;
            if fields.iter().any(|f| f.name == fname) {
                return Err(Error::new(fspan, format!("the field `{fname}` is listed twice")));
            }
            fields.push(ClassField { name: fname, is_static, get, set, init, span: fstart.to(end) });
        }
        let end = self.bump().1;
        Ok(Item::Class(ClassDecl { name, base, fields, methods, span: start.to(end) }))
    }

    fn block(&mut self) -> R<Block> {
        let start = self.expect(&Tok::LBrace, "`{`")?;
        let saved = std::mem::replace(&mut self.no_struct, false);
        let mut stmts = Vec::new();
        let mut tail = None;
        while !self.at(&Tok::RBrace) {
            if self.at(&Tok::Eof) {
                self.no_struct = saved;
                return Err(Error::new(start, "this `{` is never closed").help("add a matching `}`"));
            }
            if self.eat(&Tok::Semi) {
                continue;
            }
            let s = self.stmt(false)?;
            match s {
                Stmt::Expr(e) => {
                    if self.eat(&Tok::Semi) {
                        stmts.push(Stmt::Expr(e));
                    } else if self.at(&Tok::RBrace) {
                        tail = Some(Box::new(e));
                    } else if block_like(&e) {
                        stmts.push(Stmt::Expr(e));
                    } else {
                        self.no_struct = saved;
                        return Err(self.expected_semi(e.span));
                    }
                }
                s => stmts.push(s),
            }
        }
        let end = self.bump().1;
        self.no_struct = saved;
        Ok(Block { stmts, tail, span: start.to(end) })
    }

    // --------------------------------------------------------- expressions

    fn expr(&mut self) -> R<Expr> {
        self.assign()
    }

    /// An expression where `Name {` isn't a struct literal.
    fn head_expr(&mut self) -> R<Expr> {
        let saved = std::mem::replace(&mut self.no_struct, true);
        let e = self.expr();
        self.no_struct = saved;
        e
    }

    fn assign(&mut self) -> R<Expr> {
        let lhs = self.range()?;
        let op = match self.peek() {
            Tok::Eq => AssignOp::Set,
            Tok::PlusEq => AssignOp::Add,
            Tok::MinusEq => AssignOp::Sub,
            Tok::StarEq => AssignOp::Mul,
            Tok::SlashEq => AssignOp::Div,
            Tok::PercentEq => AssignOp::Rem,
            _ => return Ok(lhs),
        };
        let op_span = self.bump().1;
        if !matches!(lhs.kind, ExprKind::Name(_) | ExprKind::Field(..) | ExprKind::Index(..) | ExprKind::Path(..)) {
            return Err(Error::new(lhs.span, "can't assign to this").help("the left of `=` must be a variable, a field (`a.b`) or an item (`a[i]`)"));
        }
        let _ = op_span;
        let rhs = self.assign()?;
        let span = lhs.span.to(rhs.span);
        Ok(Expr { kind: ExprKind::Assign(op, Box::new(lhs), Box::new(rhs)), span })
    }

    fn range(&mut self) -> R<Expr> {
        let lhs = self.or()?;
        let inclusive = match self.peek() {
            Tok::DotDot => false,
            Tok::DotDotEq => true,
            _ => return Ok(lhs),
        };
        self.bump();
        let rhs = self.or()?;
        let span = lhs.span.to(rhs.span);
        Ok(Expr { kind: ExprKind::Range { start: Box::new(lhs), end: Box::new(rhs), inclusive }, span })
    }

    fn binary_level(&mut self, level: usize) -> R<Expr> {
        const LEVELS: [&[(Tok, BinOp)]; 6] = [
            &[(Tok::OrOr, BinOp::Or)],
            &[(Tok::AndAnd, BinOp::And)],
            &[(Tok::EqEq, BinOp::Eq), (Tok::NotEq, BinOp::Ne), (Tok::Lt, BinOp::Lt), (Tok::Le, BinOp::Le), (Tok::Gt, BinOp::Gt), (Tok::Ge, BinOp::Ge)],
            &[(Tok::Plus, BinOp::Add), (Tok::Minus, BinOp::Sub)],
            &[(Tok::Star, BinOp::Mul), (Tok::Slash, BinOp::Div), (Tok::Percent, BinOp::Rem)],
            &[],
        ];
        if level == 5 {
            return self.unary();
        }
        let mut lhs = self.binary_level(level + 1)?;
        loop {
            let Some(&(_, op)) = LEVELS[level].iter().find(|(t, _)| self.at(t)) else {
                // `and` / `or` from other languages.
                if let Tok::Ident(w) = self.peek() {
                    if (w == "and" || w == "or") && level == 0 {
                        return Err(Error::new(self.span(), format!("`{w}` isn't an operator in Mixtape")).help(foreign_hint(w).unwrap_or_default()));
                    }
                }
                return Ok(lhs);
            };
            self.bump();
            let rhs = self.binary_level(level + 1)?;
            // `a < b < c` reads well but doesn't do what it says (`(a == b) == c`,
            // in parentheses, is meant).
            let parened = self.src.as_bytes().get(lhs.span.start as usize) == Some(&b'(');
            if level == 2 && !parened {
                if let ExprKind::Binary(prev, ..) = &lhs.kind {
                    if matches!(prev, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne) {
                        return Err(Error::new(lhs.span.to(rhs.span), "comparisons can't be chained").help("write `a < b && b < c`"));
                    }
                }
            }
            let span = lhs.span.to(rhs.span);
            lhs = Expr { kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)), span };
        }
    }

    fn or(&mut self) -> R<Expr> {
        self.binary_level(0)
    }

    fn unary(&mut self) -> R<Expr> {
        let op = match self.peek() {
            Tok::Minus => UnOp::Neg,
            Tok::Bang => UnOp::Not,
            _ => return self.postfix(),
        };
        let start = self.bump().1;
        let e = self.unary()?;
        let span = start.to(e.span);
        // Fold `-5` into a literal.
        if op == UnOp::Neg {
            if let ExprKind::Int(n) = e.kind {
                return Ok(Expr { kind: ExprKind::Int(n.wrapping_neg()), span });
            }
            if let ExprKind::Float(f) = e.kind {
                return Ok(Expr { kind: ExprKind::Float(-f), span });
            }
        }
        Ok(Expr { kind: ExprKind::Unary(op, Box::new(e)), span })
    }

    fn args(&mut self, close: Tok) -> R<Vec<Expr>> {
        let mut args = Vec::new();
        let saved = std::mem::replace(&mut self.no_struct, false);
        while !self.at(&close) {
            if self.at(&Tok::Eof) {
                self.no_struct = saved;
                return Err(self.unexpected(&format!("`{}`", close.text())));
            }
            args.push(self.expr()?);
            if !self.at(&close) {
                if let Err(e) = self.expect(&Tok::Comma, &format!("`,` or `{}`", close.text())) {
                    self.no_struct = saved;
                    return Err(e);
                }
            }
        }
        self.bump();
        self.no_struct = saved;
        Ok(args)
    }

    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.primary()?;
        loop {
            match self.peek() {
                Tok::LParen => {
                    self.bump();
                    let args = self.args(Tok::RParen)?;
                    let span = e.span.to(self.prev_span());
                    e = Expr { kind: ExprKind::Call(Box::new(e), args), span };
                }
                Tok::Dot => {
                    self.bump();
                    let (name, nspan) = match self.peek().clone() {
                        Tok::Int(n) => (n.to_string(), self.bump().1),
                        // Engine fields may be named like keywords (`sound.loop`).
                        t if t.is_keyword() => {
                            let sp = self.bump().1;
                            (t.text().to_owned(), sp)
                        }
                        _ => self.ident("a field or method name after `.`")?,
                    };
                    if self.at(&Tok::LParen) {
                        self.bump();
                        let args = self.args(Tok::RParen)?;
                        let span = e.span.to(self.prev_span());
                        e = Expr { kind: ExprKind::MethodCall(Box::new(e), name, nspan, args), span };
                    } else {
                        let span = e.span.to(nspan);
                        e = Expr { kind: ExprKind::Field(Box::new(e), name, nspan), span };
                    }
                }
                Tok::LBracket => {
                    self.bump();
                    let saved = std::mem::replace(&mut self.no_struct, false);
                    let i = self.expr()?;
                    self.no_struct = saved;
                    self.expect(&Tok::RBracket, "`]`")?;
                    let span = e.span.to(self.prev_span());
                    e = Expr { kind: ExprKind::Index(Box::new(e), Box::new(i)), span };
                }
                Tok::Question => {
                    return Err(Error::new(self.span(), "`?` isn't supported yet").help("check for `none` with `if x == none { ... }`"));
                }
                _ => return Ok(e),
            }
        }
    }

    fn primary(&mut self) -> R<Expr> {
        let (tok, span) = self.bump();
        let kind = match tok {
            Tok::Int(n) => ExprKind::Int(n),
            Tok::Float(f) => ExprKind::Float(f),
            Tok::True => ExprKind::Bool(true),
            Tok::False => ExprKind::Bool(false),
            Tok::None => ExprKind::None,
            Tok::Str(pieces) => ExprKind::Str(self.string_parts(pieces)?),
            Tok::SelfValue => ExprKind::SelfValue,
            Tok::Super => {
                if !self.at(&Tok::Dot) {
                    return Err(Error::new(span, "`super` is followed by `.` and a name").help("call the base class's version with `super.name(...)`"));
                }
                ExprKind::Super
            }
            Tok::Ident(name) => return self.after_name(name, span),
            Tok::SelfType => return self.after_name("Self".into(), span),
            Tok::LParen => {
                let saved = std::mem::replace(&mut self.no_struct, false);
                if self.eat(&Tok::RParen) {
                    self.no_struct = saved;
                    ExprKind::None
                } else {
                    let e = self.expr()?;
                    if self.at(&Tok::Comma) {
                        // A tuple: a list here.
                        let mut items = vec![e];
                        while self.eat(&Tok::Comma) {
                            if self.at(&Tok::RParen) {
                                break;
                            }
                            items.push(self.expr()?);
                        }
                        self.no_struct = saved;
                        let end = self.expect(&Tok::RParen, "`)`")?;
                        return Ok(Expr { kind: ExprKind::List(items), span: span.to(end) });
                    }
                    self.no_struct = saved;
                    let end = self.expect(&Tok::RParen, "`)`")?;
                    return Ok(Expr { kind: e.kind, span: span.to(end) });
                }
            }
            Tok::LBracket => {
                let items = self.args(Tok::RBracket)?;
                return Ok(Expr { kind: ExprKind::List(items), span: span.to(self.prev_span()) });
            }
            Tok::HashBrace => {
                let saved = std::mem::replace(&mut self.no_struct, false);
                let mut entries = Vec::new();
                while !self.at(&Tok::RBrace) {
                    let key = match self.peek().clone() {
                        Tok::Ident(k) if matches!(self.peek_at(1), Tok::Colon) => {
                            let sp = self.bump().1;
                            Expr { kind: ExprKind::Str(vec![StrPart::Text(k)]), span: sp }
                        }
                        // Keys may be named like keywords (`#{ loop: true }`).
                        t if t.is_keyword() && matches!(self.peek_at(1), Tok::Colon) => {
                            let sp = self.bump().1;
                            Expr { kind: ExprKind::Str(vec![StrPart::Text(t.text().to_owned())]), span: sp }
                        }
                        _ => self.expr()?,
                    };
                    self.expect(&Tok::Colon, "`:` between a key and its value")?;
                    let value = self.expr()?;
                    entries.push((key, value));
                    if !self.at(&Tok::RBrace) {
                        self.expect(&Tok::Comma, "`,` or `}`")?;
                    }
                }
                self.no_struct = saved;
                let end = self.bump().1;
                return Ok(Expr { kind: ExprKind::Map(entries), span: span.to(end) });
            }
            Tok::LBrace => {
                self.pos -= 1;
                let b = self.block()?;
                let sp = b.span;
                return Ok(Expr { kind: ExprKind::Block(b), span: sp });
            }
            Tok::Pipe | Tok::OrOr => return self.closure(tok == Tok::OrOr, span),
            Tok::If => return self.if_expr(span),
            Tok::While => {
                let cond = self.head_expr()?;
                let body = self.block()?;
                let sp = span.to(body.span);
                return Ok(Expr { kind: ExprKind::While(Box::new(cond), body), span: sp });
            }
            Tok::Loop => {
                let body = self.block()?;
                let sp = span.to(body.span);
                return Ok(Expr { kind: ExprKind::Loop(body), span: sp });
            }
            Tok::For => {
                let pat = self.pattern(false)?;
                self.expect(&Tok::In, "`in` (as in `for x in list`)")?;
                let iter = self.head_expr()?;
                let body = self.block()?;
                let sp = span.to(body.span);
                return Ok(Expr { kind: ExprKind::For(pat, Box::new(iter), body), span: sp });
            }
            Tok::Match => return self.match_expr(span),
            Tok::Break => {
                let value = if self.ends_expr() { None } else { Some(Box::new(self.expr()?)) };
                return Ok(Expr { kind: ExprKind::Break(value), span: span.to(self.prev_span()) });
            }
            Tok::Continue => ExprKind::Continue,
            Tok::Return => {
                let value = if self.ends_expr() { None } else { Some(Box::new(self.expr()?)) };
                return Ok(Expr { kind: ExprKind::Return(value), span: span.to(self.prev_span()) });
            }
            Tok::Fn => {
                return Err(Error::new(span, "functions inside expressions are written as closures").help("write `|x| x + 1`, or `|x| { ... }` for more lines"));
            }
            t => {
                self.pos -= 1;
                let mut e = Error::new(span, format!("expected a value, found {}", t.describe()));
                if let Tok::Ident(w) = &t {
                    if let Some(h) = foreign_hint(w) {
                        e = e.help(h);
                    }
                }
                return Err(e);
            }
        };
        Ok(Expr { kind, span })
    }

    fn ends_expr(&self) -> bool {
        matches!(self.peek(), Tok::Semi | Tok::RBrace | Tok::RParen | Tok::Comma | Tok::RBracket | Tok::Eof)
    }

    fn after_name(&mut self, name: String, span: Span) -> R<Expr> {
        if let Tok::Ident(w) = &self.toks[self.pos - 1].0 {
            if matches!(w.as_str(), "null" | "nil" | "undefined" | "None") {
                return Err(Error::new(span, format!("`{w}` isn't defined in Mixtape")).help(foreign_hint(w).unwrap_or_default()));
            }
        }
        if self.at(&Tok::ColonColon) {
            self.bump();
            let (item, ispan) = self.ident("a name after `::`")?;
            return Ok(Expr { kind: ExprKind::Path(name, item, ispan), span: span.to(ispan) });
        }
        // `Point { x: 1 }` (not in an `if`/`while` head).
        let starts_upper = name.chars().next().is_some_and(|c| c.is_uppercase());
        if starts_upper && !self.no_struct && self.at(&Tok::LBrace) {
            self.bump();
            let mut fields = Vec::new();
            while !self.at(&Tok::RBrace) {
                let (f, fspan) = self.ident("a field name")?;
                let value = if self.eat(&Tok::Colon) {
                    self.expr()?
                } else {
                    // `Point { x, y }` is short for `Point { x: x, y: y }`.
                    Expr { kind: ExprKind::Name(f.clone()), span: fspan }
                };
                fields.push((f, fspan, value));
                if !self.at(&Tok::RBrace) {
                    self.expect(&Tok::Comma, "`,` or `}`")?;
                }
            }
            let end = self.bump().1;
            return Ok(Expr { kind: ExprKind::StructLit(name, span, fields), span: span.to(end) });
        }
        Ok(Expr { kind: ExprKind::Name(name), span })
    }

    fn closure(&mut self, no_params: bool, start: Span) -> R<Expr> {
        let mut params = Vec::new();
        if !no_params {
            while !self.at(&Tok::Pipe) {
                let mutable = self.eat(&Tok::Mut);
                let (name, span) = self.ident("a parameter name")?;
                let ty = if self.eat(&Tok::Colon) { Some(self.type_name()?) } else { None };
                params.push(Param { name, mutable, ty, span });
                if !self.at(&Tok::Pipe) {
                    self.expect(&Tok::Comma, "`,` or `|`")?;
                }
            }
            self.bump();
        }
        let ret = if self.eat(&Tok::Arrow) { Some(self.type_name()?) } else { None };
        let body = if self.at(&Tok::LBrace) {
            self.block()?
        } else {
            let e = self.expr()?;
            let sp = e.span;
            Block { stmts: vec![], tail: Some(Box::new(e)), span: sp }
        };
        let span = start.to(body.span);
        let decl = FnDecl { name: "closure".into(), name_span: start, params, self_kind: SelfKind::None, ret, body, span };
        Ok(Expr { kind: ExprKind::Closure(Box::new(decl)), span })
    }

    fn if_expr(&mut self, start: Span) -> R<Expr> {
        let cond = self.head_expr()?;
        if !self.at(&Tok::LBrace) {
            return Err(self.unexpected("`{` after the `if` condition").help("Mixtape needs braces: `if x > 1 { ... }`"));
        }
        let then = self.block()?;
        let mut span = start.to(then.span);
        let els = if self.eat(&Tok::Else) {
            let e = if self.at(&Tok::If) {
                let s = self.bump().1;
                self.if_expr(s)?
            } else if self.at(&Tok::LBrace) {
                let b = self.block()?;
                let sp = b.span;
                Expr { kind: ExprKind::Block(b), span: sp }
            } else {
                return Err(self.unexpected("`{` or `if` after `else`"));
            };
            span = span.to(e.span);
            Some(Box::new(e))
        } else {
            if let Tok::Ident(w) = self.peek() {
                if matches!(w.as_str(), "elif" | "elseif" | "elsif") {
                    return Err(Error::new(self.span(), format!("`{w}` isn't a Mixtape keyword")).help("write `else if`"));
                }
            }
            None
        };
        Ok(Expr { kind: ExprKind::If(Box::new(cond), then, els), span })
    }

    fn match_expr(&mut self, start: Span) -> R<Expr> {
        let scrutinee = self.head_expr()?;
        self.expect(&Tok::LBrace, "`{` after the value to match")?;
        let mut arms = Vec::new();
        while !self.at(&Tok::RBrace) {
            let pattern = self.pattern(false)?;
            let guard = if self.eat(&Tok::If) { Some(self.expr()?) } else { None };
            if !self.at(&Tok::FatArrow) {
                return Err(self.unexpected("`=>` after the pattern"));
            }
            self.bump();
            let body = self.expr()?;
            let span = pattern.span.to(body.span);
            let braced = matches!(body.kind, ExprKind::Block(_));
            arms.push(MatchArm { pattern, guard, body, span });
            if !self.at(&Tok::RBrace) && !self.eat(&Tok::Comma) && !braced {
                return Err(self.unexpected("`,` after the arm"));
            }
        }
        let end = self.bump().1;
        if arms.is_empty() {
            return Err(Error::new(start.to(end), "this `match` has no arms").help("add arms like `1 => \"one\",` and `_ => \"other\",`"));
        }
        Ok(Expr { kind: ExprKind::Match(Box::new(scrutinee), arms), span: start.to(end) })
    }

    // ------------------------------------------------------------ patterns

    fn pattern(&mut self, in_let: bool) -> R<Pattern> {
        let first = self.pattern_one(in_let)?;
        if in_let || !self.at(&Tok::Pipe) {
            return Ok(first);
        }
        let mut alts = vec![first];
        while self.eat(&Tok::Pipe) {
            alts.push(self.pattern_one(false)?);
        }
        let span = alts[0].span.to(alts[alts.len() - 1].span);
        Ok(Pattern { kind: PatKind::Or(alts), span })
    }

    fn pattern_one(&mut self, in_let: bool) -> R<Pattern> {
        let span = self.span();
        match self.peek().clone() {
            Tok::Ident(w) if w == "_" => {
                self.bump();
                Ok(Pattern { kind: PatKind::Wild, span })
            }
            Tok::Mut => {
                self.bump();
                let (name, nspan) = self.ident("a name after `mut`")?;
                Ok(Pattern { kind: PatKind::Bind(name, true), span: span.to(nspan) })
            }
            Tok::LParen => {
                self.bump();
                let mut items = Vec::new();
                while !self.at(&Tok::RParen) {
                    items.push(self.pattern(in_let)?);
                    if !self.at(&Tok::RParen) {
                        self.expect(&Tok::Comma, "`,` or `)`")?;
                    }
                }
                let end = self.bump().1;
                Ok(Pattern { kind: PatKind::Tuple(items), span: span.to(end) })
            }
            Tok::Ident(_) | Tok::SelfType if matches!(self.peek_at(1), Tok::ColonColon) => {
                let ty = match self.bump().0 {
                    Tok::Ident(t) => t,
                    _ => "Self".into(),
                };
                self.bump();
                let (variant, vspan) = self.ident("a variant name")?;
                let mut subs = Vec::new();
                let mut end = vspan;
                if self.eat(&Tok::LParen) {
                    while !self.at(&Tok::RParen) {
                        subs.push(self.pattern(false)?);
                        if !self.at(&Tok::RParen) {
                            self.expect(&Tok::Comma, "`,` or `)`")?;
                        }
                    }
                    end = self.bump().1;
                }
                Ok(Pattern { kind: PatKind::Variant(ty, variant, subs), span: span.to(end) })
            }
            Tok::Ident(name) => {
                self.bump();
                Ok(Pattern { kind: PatKind::Bind(name, false), span })
            }
            _ if in_let => Err(self.unexpected("a name for the variable")),
            _ => {
                // A literal, or a range of them.
                let lit = self.unary()?;
                if !matches!(lit.kind, ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Str(_) | ExprKind::Bool(_) | ExprKind::None) {
                    return Err(Error::new(lit.span, "a pattern can only hold a literal, a name, `_`, a range or an enum variant"));
                }
                if let ExprKind::Str(parts) = &lit.kind {
                    if parts.iter().any(|p| matches!(p, StrPart::Expr(_))) {
                        return Err(Error::new(lit.span, "a string in a pattern can't have `{...}` in it"));
                    }
                }
                let inclusive = match self.peek() {
                    Tok::DotDot => false,
                    Tok::DotDotEq => true,
                    _ => return Ok(Pattern { span: lit.span, kind: PatKind::Lit(Box::new(lit)) }),
                };
                self.bump();
                let hi = self.unary()?;
                let sp = lit.span.to(hi.span);
                Ok(Pattern { kind: PatKind::Range(Box::new(lit), Box::new(hi), inclusive), span: sp })
            }
        }
    }

    // -------------------------------------------------------------- strings

    fn string_parts(&mut self, pieces: Vec<StrPiece>) -> R<Vec<StrPart>> {
        let mut out = Vec::new();
        for p in pieces {
            match p {
                StrPiece::Text(t) => out.push(StrPart::Text(t)),
                StrPiece::Code(s, e) => {
                    let toks = Lexer::new(self.src, s as usize, e as usize).tokenize()?;
                    let mut sub = Parser { src: self.src, toks, pos: 0, no_struct: false, handlers: 0 };
                    let expr = sub.expr()?;
                    if !sub.at(&Tok::Eof) {
                        return Err(sub.unexpected("`}` to end the value in the string"));
                    }
                    out.push(StrPart::Expr(expr));
                }
            }
        }
        Ok(out)
    }
}
