//! # hx2tape
//!
//! Translates V-Slice's HScript (`.hxc`) scripted classes into Mixtape
//! (`.tape`). Setup runs it on the player's own copy of the game's files (the
//! scripts belong to The Funkin' Crew, so RM Engine never ships them), and
//! the game then loads the `.tape` file from the same place the `.hxc` was.
//!
//! The output keeps the script's shape: one Mixtape `class` per Haxe class,
//! the same method and field names (the engine calls them by name), `this`
//! as `self`, `super(...)` as `super.new(...)`. Where Haxe and Mixtape
//! differ, the translation spells out what Haxe did:
//!
//! - Names a Haxe class reaches without `this.` (its own fields and the
//!   engine class's) become `self.name`; imports become `use` lines.
//! - `/` always divides as decimals in Haxe: `a / b` → `a.to_float() / b`.
//! - `a?.b`, `a ?? b`, `x++` in an expression, `switch`, `[for ...]` and
//!   `do ... while` become small blocks with the same meaning.
//! - Every variable and parameter is `mut` (Haxe's are).
//!
//! [`translate`] returns the Mixtape source, already checked by Mixtape's
//! compiler; anything it can't translate faithfully is an [`Err`], and the
//! caller keeps the `.hxc`.

pub mod ast;
pub mod lexer;
pub mod parser;

pub use parser::{parse_expr, parse_module, ParseError};

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::rc::Rc;

use crate::ast::*;

/// The `#if` flags the game parses scripts with on this platform.
pub fn defines() -> HashSet<String> {
    ["desktop", "sys", "cpp", if cfg!(windows) { "windows" } else { "linux" }].iter().map(|s| s.to_string()).collect()
}

/// Translate one `.hxc` file. `file` is its path (for messages and the header).
pub fn translate(src: &str, file: &str) -> Result<String, String> {
    let module = crate::parse_module(src, file, &defines()).map_err(|e| e.to_string())?;
    let out = Translator::new(&module).module(&module, file)?;
    // The result must compile.
    mixtape::Vm::new().compile(&tape_name(file), &out).map_err(|e| format!("the translation doesn't compile:\n{}", e.render()))?;
    Ok(out)
}

/// Names a function body declares (`var`, loop variables, `catch`, inner
/// functions' parameters) and bare names it assigns to.
fn names_in(e: &Expr, declared: &mut HashSet<String>, assigned: &mut BTreeSet<String>) {
    let mut go = |x: &Expr| names_in(x, declared, assigned);
    match &e.kind {
        ExprKind::Assign(_, t, v) => {
            if let ExprKind::Ident(n) = &t.kind {
                assigned.insert(n.to_string());
            } else {
                names_in(t, declared, assigned);
            }
            names_in(v, declared, assigned);
        }
        ExprKind::Var(vs) => {
            for (n, init) in vs {
                declared.insert(n.to_string());
                if let Some(i) = init {
                    names_in(i, declared, assigned);
                }
            }
        }
        ExprKind::Function(def) => {
            declared.insert(def.name.to_string());
            declared.extend(def.args.iter().map(|a| a.name.to_string()));
            names_in(&def.body, declared, assigned);
        }
        ExprKind::For(k, v, it, body) => {
            if let Some(k) = k {
                declared.insert(k.to_string());
            }
            declared.insert(v.to_string());
            names_in(it, declared, assigned);
            names_in(body, declared, assigned);
        }
        ExprKind::Try(b, catches) => {
            names_in(b, declared, assigned);
            for (n, c) in catches {
                declared.insert(n.to_string());
                names_in(c, declared, assigned);
            }
        }
        ExprKind::Field(a, ..) | ExprKind::Unop(_, _, a) | ExprKind::Throw(a) | ExprKind::Comprehension(a) | ExprKind::Cast(a) | ExprKind::Is(a, _) => go(a),
        ExprKind::Return(a) => {
            if let Some(a) = a {
                go(a);
            }
        }
        ExprKind::Index(a, b) | ExprKind::Bin(_, a, b) | ExprKind::Range(a, b) | ExprKind::While(a, b, _) => {
            go(a);
            go(b);
        }
        ExprKind::Call(f, args) => {
            go(f);
            args.iter().for_each(go);
        }
        ExprKind::New(_, args) | ExprKind::Block(args) | ExprKind::Array(args) => args.iter().for_each(go),
        ExprKind::Ternary(a, b, c) => {
            go(a);
            go(b);
            go(c);
        }
        ExprKind::If(a, b, c) => {
            go(a);
            go(b);
            if let Some(c) = c {
                go(c);
            }
        }
        ExprKind::Switch(a, cases, def) => {
            go(a);
            for c in cases {
                c.values.iter().for_each(&mut go);
                if let Some(g) = &c.guard {
                    go(g);
                }
                go(&c.body);
            }
            if let Some(d) = def {
                go(d);
            }
        }
        ExprKind::Map(kv) => {
            for (k, v) in kv {
                go(k);
                go(v);
            }
        }
        ExprKind::Object(fs) => fs.iter().for_each(|(_, v)| go(v)),
        ExprKind::Interp(parts) => {
            for p in parts {
                if let InterpPart::Expr(x) = p {
                    go(x);
                }
            }
        }
        ExprKind::Const(_) | ExprKind::Ident(_) | ExprKind::This | ExprKind::Super | ExprKind::Break | ExprKind::Continue => {}
    }
}

/// `scripts/songs/bopeebo.hxc` → `scripts/songs/bopeebo.tape`.
/// An expression whose value a function would give back as its last line
/// (not a statement like `x++`, `var`, `if` or a loop).
fn gives_value(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Unop(UnOp::Inc | UnOp::Dec, ..) => false,
        ExprKind::Bin(..) | ExprKind::Unop(..) | ExprKind::Call(..) | ExprKind::Field(..) | ExprKind::Ident(_) | ExprKind::Const(_) | ExprKind::Ternary(..) | ExprKind::Index(..) | ExprKind::New(..) | ExprKind::Is(..) | ExprKind::Interp(_) => true,
        _ => false,
    }
}

/// An `if` branch that is just `var x = ...` (no braces).
fn is_bare_var(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Var(_))
}

pub fn tape_name(file: &str) -> String {
    match file.strip_suffix(".hxc") {
        Some(stem) => format!("{stem}.tape"),
        None => format!("{file}.tape"),
    }
}

const KEYWORDS: &[&str] = &[
    "let", "mut", "fn", "return", "if", "else", "while", "loop", "for", "in", "break", "continue", "match", "true", "false", "none", "struct", "enum", "impl", "self", "Self", "use", "class", "static", "super", "as",
];

/// A Haxe local's name in Mixtape (keywords get a `_`).
fn local_name(n: &str) -> String {
    if KEYWORDS.contains(&n) {
        format!("{n}_")
    } else {
        n.to_owned()
    }
}

fn is_upper(n: &str) -> bool {
    n.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

/// A Mixtape string literal.
fn string_lit(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\0' => o.push_str("\\0"),
            '{' => o.push_str("{{"),
            '}' => o.push_str("}}"),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn float_lit(f: f64) -> String {
    let s = format!("{f:?}");
    if s.contains('.') || s.contains('e') || s.contains("inf") || s.contains("NaN") {
        s
    } else {
        format!("{s}.0")
    }
}

struct Translator {
    /// Short name → full path, from the file's imports.
    imports: Vec<(String, String)>,
    /// Enum value → its enum, for the file's own enums.
    enum_values: HashMap<String, String>,
    enums: HashSet<String>,
    classes: HashSet<String>,
    /// Names used that aren't imported: `use Name;` (the engine resolves them).
    extra_uses: BTreeSet<String>,
    // Per class.
    class: String,
    statics: HashSet<String>,
    members: HashSet<String>,
    // Per function.
    scopes: Vec<HashSet<String>>,
    in_static: bool,
    /// Names stand for themselves: no classes, `self` or `use` (see [`Printer`]).
    plain: bool,
    plain_ends: bool,
    tmp: usize,
    indent: usize,
}

/// Starts an identifier that's Mixtape code already, printed as it is.
const RAW: char = '\u{1}';

/// Mixtape code as an expression of a Haxe tree (for [`Printer`]).
pub fn raw(code: &str) -> Expr {
    Expr { kind: ExprKind::Ident(format!("{RAW}{code}").into()), line: 0 }
}

/// Prints Haxe trees as plain Mixtape functions and statements, for a caller
/// that has already put the Mixtape API's names in them.
pub struct Printer(Translator);

impl Default for Printer {
    fn default() -> Self {
        let mut t = Translator::new(&Module::default());
        t.plain = true;
        t.scopes = vec![HashSet::new()];
        Printer(t)
    }
}

impl Printer {
    /// A function gives back only what it says `return` for, not its last value.
    pub fn plain_ends(mut self) -> Self {
        self.0.plain_ends = true;
        self
    }

    /// `fn name(...) { ... }`.
    pub fn function(&mut self, name: &str, def: &FuncDef) -> Result<String, String> {
        self.0.tmp = 0;
        self.0.scopes = vec![HashSet::new()];
        let (params, defaults) = self.0.params(&def.args)?;
        let mut out = format!("fn {name}({params}) {{\n");
        self.0.indent = 1;
        for d in defaults {
            let _ = writeln!(out, "    {d}");
        }
        // `function f(x) if (x) ...;`: one statement, no braces.
        match &def.body.kind {
            ExprKind::If(..) | ExprKind::For(..) | ExprKind::While(..) | ExprKind::Switch(..) | ExprKind::Return(_) => self.0.stmt(&def.body, &mut out)?,
            _ => self.0.body(&def.body, &mut out)?,
        }
        self.0.indent = 0;
        out.push_str("}\n");
        Ok(out)
    }

    /// Statements, one step in.
    pub fn statements(&mut self, items: &[Expr]) -> Result<String, String> {
        let mut out = String::new();
        self.0.indent = 1;
        for s in items {
            self.0.stmt(s, &mut out)?;
        }
        self.0.indent = 0;
        Ok(out)
    }
}

type R<T> = Result<T, String>;

impl Translator {
    fn new(m: &Module) -> Self {
        let mut enum_values = HashMap::new();
        for e in &m.enums {
            for v in &e.values {
                enum_values.insert(v.to_string(), e.name.to_string());
            }
        }
        Translator {
            imports: m.imports.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            enum_values,
            enums: m.enums.iter().map(|e| e.name.to_string()).collect(),
            classes: m.classes.iter().map(|c| c.name.to_string()).collect(),
            extra_uses: BTreeSet::new(),
            class: String::new(),
            statics: HashSet::new(),
            members: HashSet::new(),
            scopes: Vec::new(),
            in_static: false,
            plain: false,
            plain_ends: false,
            tmp: 0,
            indent: 0,
        }
    }

    fn pad(&self) -> String {
        "    ".repeat(self.indent)
    }

    fn temp(&mut self) -> String {
        self.tmp += 1;
        format!("__t{}", self.tmp)
    }

    fn is_local(&self, n: &str) -> bool {
        self.scopes.iter().rev().any(|s| s.contains(n))
    }

    fn declare(&mut self, n: &str) {
        if let Some(s) = self.scopes.last_mut() {
            s.insert(n.to_owned());
        }
    }

    // ------------------------------------------------------------ module

    fn module(mut self, m: &Module, file: &str) -> R<String> {
        let mut body = String::new();
        for e in &m.enums {
            let vals: Vec<&str> = e.values.iter().map(|v| &**v).collect();
            let _ = writeln!(body, "enum {} {{ {} }}\n", e.name, vals.join(", "));
        }
        for c in &m.classes {
            body.push_str(&self.class_decl(c)?);
            body.push('\n');
        }
        let mut out = String::new();
        let _ = writeln!(out, "// {} in Mixtape, translated by RM Engine from the game's own script.", file.replace('\\', "/"));
        let _ = writeln!(out, "// Edit freely: the game loads this file instead of the .hxc.");
        let _ = writeln!(out, "// Conditions work as in Haxe here: `none`, `false` and 0 count as false.");
        let _ = writeln!(out, "//! haxe-conditions\n");
        let mut used: BTreeSet<String> = BTreeSet::new();
        for (short, full) in &self.imports {
            if !used.insert(short.clone()) || self.classes.contains(short) || self.enums.contains(short) {
                continue;
            }
            let path = full.replace('.', "::");
            let last = full.rsplit('.').next().unwrap_or(full);
            if last == short {
                let _ = writeln!(out, "use {path};");
            } else {
                let _ = writeln!(out, "use {path} as {short};");
            }
        }
        for n in &self.extra_uses {
            if !used.contains(n) && !self.classes.contains(n) && !self.enums.contains(n) {
                let _ = writeln!(out, "use {n};");
            }
        }
        out.push('\n');
        out.push_str(&body);
        Ok(out)
    }

    fn class_decl(&mut self, c: &ClassDecl) -> R<String> {
        self.class = c.name.to_string();
        self.statics = c.fields.iter().filter(|f| f.is_static).map(|f| f.name.to_string()).collect();
        self.members = c.fields.iter().filter(|f| !f.is_static).map(|f| f.name.to_string()).collect();
        // HScript lets a method assign a name declared nowhere (`Button = ...`):
        // it becomes a script variable. A capitalised one would otherwise be
        // taken for an engine class (`use Button;`), so it gets a field of its
        // own. (Lower-case ones already go to `self`, where an inherited
        // property such as `visible` must stay reachable.)
        let (mut declared, mut assigned) = (HashSet::new(), BTreeSet::new());
        for f in &c.fields {
            match &f.kind {
                FieldKind::Var(Some(e)) => names_in(e, &mut declared, &mut assigned),
                FieldKind::Var(None) => {}
                FieldKind::Func(def) => {
                    declared.extend(def.args.iter().map(|a| a.name.to_string()));
                    names_in(&def.body, &mut declared, &mut assigned);
                }
            }
        }
        let implicit: Vec<String> = assigned
            .into_iter()
            .filter(|n| {
                is_upper(n)
                    && !declared.contains(n)
                    && !self.members.contains(n)
                    && !self.statics.contains(n)
                    && !self.classes.contains(n)
                    && !self.enums.contains(n)
                    && !self.enum_values.contains_key(n)
                    && !self.imports.iter().any(|(s, _)| s == n)
            })
            .collect();
        self.members.extend(implicit.iter().cloned());
        let mut out = String::new();
        match &c.extends {
            Some(b) => {
                let _ = writeln!(out, "class {}: {} {{", c.name, b);
            }
            None => {
                let _ = writeln!(out, "class {} {{", c.name);
            }
        }
        self.indent = 1;
        let mut first = true;
        for n in &implicit {
            let _ = writeln!(out, "    let mut {n};");
            first = false;
        }
        for f in &c.fields {
            if let FieldKind::Var(init) = &f.kind {
                self.in_static = f.is_static;
                self.scopes = vec![HashSet::new()];
                let st = if f.is_static { "static " } else { "" };
                let prop = match (f.getter, f.setter) {
                    (true, true) => " { get, set }",
                    (true, false) => " { get }",
                    (false, true) => " { set }",
                    _ => "",
                };
                let init = match init {
                    Some(e) => format!(" = {}", self.expr(e)?),
                    None => String::new(),
                };
                let _ = writeln!(out, "    {st}let mut {}{prop}{init};", f.name);
                first = false;
            }
        }
        for f in &c.fields {
            if let FieldKind::Func(def) = &f.kind {
                if !first {
                    out.push('\n');
                }
                first = false;
                self.in_static = f.is_static;
                out.push_str(&self.method(def, f.is_static)?);
            }
        }
        self.indent = 0;
        out.push_str("}\n");
        Ok(out)
    }

    fn params(&mut self, args: &[Arg]) -> R<(String, Vec<String>)> {
        let mut names = Vec::new();
        let mut defaults = Vec::new();
        for a in args {
            let n = local_name(&a.name);
            self.declare(&a.name);
            if let Some(d) = &a.default {
                let v = self.expr(d)?;
                defaults.push(format!("if {n} == none {{ {n} = {v}; }}"));
            }
            names.push(format!("mut {n}"));
        }
        Ok((names.join(", "), defaults))
    }

    fn method(&mut self, def: &FuncDef, is_static: bool) -> R<String> {
        self.scopes = vec![HashSet::new()];
        self.tmp = 0;
        let (params, defaults) = self.params(&def.args)?;
        let head = if is_static {
            format!("fn {}({params})", def.name)
        } else if params.is_empty() {
            format!("fn {}(&mut self)", def.name)
        } else {
            format!("fn {}(&mut self, {params})", def.name)
        };
        let mut out = format!("    {head} {{\n");
        self.indent = 2;
        for d in defaults {
            let _ = writeln!(out, "{}{d}", self.pad());
        }
        self.body(&def.body, &mut out)?;
        self.indent = 1;
        out.push_str("    }\n");
        Ok(out)
    }

    /// A function body's statements (its braces are the caller's).
    fn body(&mut self, e: &Expr, out: &mut String) -> R<()> {
        match &e.kind {
            ExprKind::Block(items) => {
                for (i, s) in items.iter().enumerate() {
                    // HScript gives back a function's last value even without
                    // `return` (`function exists() { x != null; }`).
                    if !self.plain_ends && i + 1 == items.len() && gives_value(s) {
                        let v = self.expr(s)?;
                        let _ = writeln!(out, "{}return {v};", self.pad());
                    } else {
                        self.stmt(s, out)?;
                    }
                }
                Ok(())
            }
            // `function() return x;` / an arrow function's body.
            _ => {
                let v = self.expr(e)?;
                let _ = writeln!(out, "{}return {v};", self.pad());
                Ok(())
            }
        }
    }

    // --------------------------------------------------------- statements

    fn block(&mut self, e: &Expr) -> R<String> {
        let mut out = String::from("{\n");
        self.indent += 1;
        self.scopes.push(HashSet::new());
        match &e.kind {
            ExprKind::Block(items) => {
                for s in items {
                    self.stmt(s, &mut out)?;
                }
            }
            _ => self.stmt(e, &mut out)?,
        }
        self.scopes.pop();
        self.indent -= 1;
        let _ = write!(out, "{}}}", self.pad());
        Ok(out)
    }

    fn stmt(&mut self, e: &Expr, out: &mut String) -> R<()> {
        let pad = self.pad();
        match &e.kind {
            ExprKind::Var(vars) => {
                for (n, init) in vars {
                    let v = match init {
                        Some(x) => self.expr(x)?,
                        None => "none".into(),
                    };
                    self.declare(n);
                    let _ = writeln!(out, "{pad}let mut {} = {v};", local_name(n));
                }
            }
            ExprKind::Function(def) if !def.name.is_empty() => {
                // A named local function: declared first, so it can call itself.
                let n = local_name(&def.name);
                self.declare(&def.name);
                let f = self.closure(def)?;
                let _ = writeln!(out, "{pad}let mut {n} = none;");
                let _ = writeln!(out, "{pad}{n} = {f};");
            }
            ExprKind::If(c, t, e2) if is_bare_var(t) || e2.as_deref().is_some_and(is_bare_var) => {
                // `if (x) var a = ...;`: in HScript the variable belongs to the
                // enclosing block, so it's declared before the `if`.
                let hoist = |b: &Expr, out: &mut String, me: &mut Self| -> Expr {
                    let ExprKind::Var(vars) = &b.kind else { return b.clone() };
                    let mut sets = Vec::new();
                    for (n, init) in vars {
                        let _ = writeln!(out, "{pad}let mut {} = none;", local_name(n));
                        me.declare(n);
                        if let Some(x) = init {
                            sets.push(Expr { kind: ExprKind::Assign(None, Box::new(Expr { kind: ExprKind::Ident(n.clone()), line: b.line }), Box::new(x.clone())), line: b.line });
                        }
                    }
                    Expr { kind: ExprKind::Block(sets), line: b.line }
                };
                let t2 = hoist(t, out, self);
                let e3 = e2.as_deref().map(|e| hoist(e, out, self));
                let s = self.if_stmt(c, &t2, e3.as_ref())?;
                let _ = writeln!(out, "{pad}{s}");
            }
            ExprKind::If(c, t, e2) => {
                let s = self.if_stmt(c, t, e2.as_deref())?;
                let _ = writeln!(out, "{pad}{s}");
            }
            ExprKind::Block(_) => {
                let b = self.block(e)?;
                let _ = writeln!(out, "{pad}{b}");
            }
            ExprKind::While(c, body, false) => {
                let c = self.cond(c)?;
                let b = self.block(body)?;
                let _ = writeln!(out, "{pad}while {c} {b}");
            }
            ExprKind::While(c, body, true) => {
                // `do body while (c)`.
                if contains_continue(body) {
                    return Err("`continue` inside `do ... while`".into());
                }
                let c = self.cond(c)?;
                let b = self.block(body)?;
                let _ = writeln!(out, "{pad}loop {{\n{pad}    {b}\n{pad}    if !({c}) {{ break; }}\n{pad}}}");
            }
            ExprKind::For(k, v, iter, body) => {
                let s = self.for_head(k.as_deref(), v, iter)?;
                self.scopes.push(HashSet::new());
                if let Some(k) = k {
                    self.declare(k);
                }
                self.declare(v);
                let b = self.block(body)?;
                self.scopes.pop();
                let _ = writeln!(out, "{pad}{s} {b}");
            }
            ExprKind::Switch(subject, cases, default) => {
                let s = self.switch(subject, cases, default.as_deref(), false)?;
                let _ = writeln!(out, "{pad}{s}");
            }
            ExprKind::Return(None) => {
                let _ = writeln!(out, "{pad}return;");
            }
            ExprKind::Return(Some(v)) => {
                let v = self.expr(v)?;
                let _ = writeln!(out, "{pad}return {v};");
            }
            ExprKind::Break => {
                let _ = writeln!(out, "{pad}break;");
            }
            ExprKind::Continue => {
                let _ = writeln!(out, "{pad}continue;");
            }
            ExprKind::Throw(v) => {
                let v = self.expr(v)?;
                let _ = writeln!(out, "{pad}panic({v});");
            }
            ExprKind::Try(body, _) => {
                // Mixtape has no exceptions yet: the body runs as is.
                let b = self.block(body)?;
                let _ = writeln!(out, "{pad}{b}");
            }
            ExprKind::Unop(op @ (UnOp::Inc | UnOp::Dec), _, target) => {
                let t = self.place(target)?;
                let o = if *op == UnOp::Inc { "+=" } else { "-=" };
                let _ = writeln!(out, "{pad}{t} {o} 1;");
            }
            ExprKind::Assign(op, target, value) => {
                let s = self.assign(*op, target, value)?;
                let _ = writeln!(out, "{pad}{s};");
            }
            ExprKind::Const(_) | ExprKind::Ident(_) | ExprKind::This => {}
            _ => {
                let v = self.expr(e)?;
                let _ = writeln!(out, "{pad}{v};");
            }
        }
        Ok(())
    }

    /// A value used as `true` / `false` (any value, in a `//! haxe-conditions` script).
    fn cond(&mut self, c: &Expr) -> R<String> {
        self.expr(c)
    }

    fn if_stmt(&mut self, c: &Expr, t: &Expr, e: Option<&Expr>) -> R<String> {
        let c = self.cond(c)?;
        let tb = self.block(t)?;
        let mut s = format!("if {c} {tb}");
        if let Some(e) = e {
            match &e.kind {
                ExprKind::If(c2, t2, e2) => {
                    let rest = self.if_stmt(c2, t2, e2.as_deref())?;
                    let _ = write!(s, " else {rest}");
                }
                _ => {
                    let eb = self.block(e)?;
                    let _ = write!(s, " else {eb}");
                }
            }
        }
        Ok(s)
    }

    fn for_head(&mut self, k: Option<&str>, v: &str, iter: &Expr) -> R<String> {
        let it = match &iter.kind {
            ExprKind::Range(a, b) => format!("{}..{}", self.expr(a)?, self.expr(b)?),
            _ => self.expr(iter)?,
        };
        Ok(match k {
            Some(k) => format!("for (mut {}, mut {}) in pairs({it})", local_name(k), local_name(v)),
            None => format!("for mut {} in {it}", local_name(v)),
        })
    }

    /// `switch` as an `if` chain on a saved subject.
    fn switch(&mut self, subject: &Expr, cases: &[Case], default: Option<&Expr>, value: bool) -> R<String> {
        let t = self.temp();
        let subj = self.expr(subject)?;
        let pad = self.pad();
        let mut s = format!("{{\n{pad}    let {t} = {subj};\n{pad}    ");
        self.indent += 1;
        let mut first = true;
        let mut has_default = false;
        for c in cases {
            let mut tests = Vec::new();
            let mut catch_all = false;
            // `case "a" | "b":` lists alternatives (it isn't a bitwise or).
            let mut values: Vec<&Expr> = Vec::new();
            fn alternatives<'e>(v: &'e Expr, out: &mut Vec<&'e Expr>) {
                match &v.kind {
                    ExprKind::Bin(BinOp::BitOr, a, b) => {
                        alternatives(a, out);
                        alternatives(b, out);
                    }
                    _ => out.push(v),
                }
            }
            for v in &c.values {
                alternatives(v, &mut values);
            }
            for v in values {
                match &v.kind {
                    ExprKind::Ident(n) if &**n == "_" => catch_all = true,
                    _ => tests.push(format!("{t} == {}", self.expr(v)?)),
                }
            }
            let mut test = if catch_all || tests.is_empty() { "true".to_owned() } else { tests.join(" || ") };
            if let Some(g) = &c.guard {
                test = format!("({test}) && ({})", self.expr(g)?);
            }
            let body = if value { self.value_block(&c.body)? } else { self.block(&c.body)? };
            if !first {
                s.push_str(" else ");
            }
            first = false;
            if catch_all && c.guard.is_none() {
                has_default = true;
                if cases.len() == 1 {
                    let _ = write!(s, "if true {body}");
                } else {
                    let _ = write!(s, "{{ {body} }}");
                    // A wildcard case ends the chain.
                    break;
                }
            } else {
                let _ = write!(s, "if {test} {body}");
            }
        }
        if !has_default {
            match default {
                Some(d) => {
                    let body = if value { self.value_block(d)? } else { self.block(d)? };
                    if first {
                        let _ = write!(s, "{body}");
                    } else {
                        let _ = write!(s, " else {body}");
                    }
                }
                None if value && !first => s.push_str(" else { none }"),
                None if first => s.push_str("none"),
                None => {}
            }
        }
        self.indent -= 1;
        let _ = write!(s, "\n{pad}}}");
        Ok(s)
    }

    /// A block whose last expression is its value.
    fn value_block(&mut self, e: &Expr) -> R<String> {
        match &e.kind {
            ExprKind::Block(items) if !items.is_empty() => {
                let mut out = String::from("{\n");
                self.indent += 1;
                self.scopes.push(HashSet::new());
                for s in &items[..items.len() - 1] {
                    self.stmt(s, &mut out)?;
                }
                let last = &items[items.len() - 1];
                let v = self.tail(last)?;
                let _ = writeln!(out, "{}{v}", self.pad());
                self.scopes.pop();
                self.indent -= 1;
                let _ = write!(out, "{}}}", self.pad());
                Ok(out)
            }
            ExprKind::Block(_) => Ok("{ none }".into()),
            _ => Ok(format!("{{ {} }}", self.tail(e)?)),
        }
    }

    /// An expression as a block's value: statements that have no value give `none`.
    fn tail(&mut self, e: &Expr) -> R<String> {
        match &e.kind {
            ExprKind::Return(_) | ExprKind::Break | ExprKind::Continue | ExprKind::Throw(_) | ExprKind::Var(_) | ExprKind::While(..) | ExprKind::For(..) => {
                let mut out = String::new();
                let saved = self.indent;
                self.indent = 0;
                self.stmt(e, &mut out)?;
                self.indent = saved;
                Ok(format!("{} none", out.trim_end()))
            }
            _ => self.expr(e),
        }
    }

    // -------------------------------------------------------- expressions

    fn closure(&mut self, def: &FuncDef) -> R<String> {
        self.scopes.push(HashSet::new());
        let (params, defaults) = self.params(&def.args)?;
        let mut out = format!("|{params}| {{\n");
        self.indent += 1;
        for d in defaults {
            let _ = writeln!(out, "{}{d}", self.pad());
        }
        self.body(&def.body, &mut out)?;
        self.indent -= 1;
        let _ = write!(out, "{}}}", self.pad());
        self.scopes.pop();
        Ok(out)
    }

    /// What a bare name means: a local, a field of `self`, a static, an
    /// enum value, or something the engine provides.
    fn name(&mut self, n: &str) -> String {
        if let Some(code) = n.strip_prefix(RAW) {
            return code.to_owned();
        }
        if self.plain {
            return local_name(n);
        }
        if self.is_local(n) {
            return local_name(n);
        }
        if n == "trace" {
            return "trace".into();
        }
        if self.statics.contains(n) {
            return format!("{}::{n}", self.class);
        }
        if let Some(en) = self.enum_values.get(n) {
            return format!("{en}::{n}");
        }
        if self.enums.contains(n) || self.classes.contains(n) || self.imports.iter().any(|(s, _)| s == n) {
            return n.to_owned();
        }
        if self.members.contains(n) {
            // In a static function, HScript keeps an instance field as a static of the class.
            return if self.in_static { format!("{}::{n}", self.class) } else { format!("self.{n}") };
        }
        if is_upper(n) || self.in_static {
            self.extra_uses.insert(n.to_owned());
            return n.to_owned();
        }
        format!("self.{n}")
    }

    /// Is this expression a type-like name (`FlxG`, an enum, a class)?
    fn type_like(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Ident(n) => !self.plain && !self.is_local(n) && is_upper(n) && !self.statics.contains(&**n) && !self.members.contains(&**n),
            _ => false,
        }
    }

    /// An assignable place.
    fn place(&mut self, e: &Expr) -> R<String> {
        match &e.kind {
            ExprKind::Ident(n) => Ok(self.name(n)),
            ExprKind::Field(o, f, false) => {
                if matches!(o.kind, ExprKind::Super) {
                    return Ok(format!("super.{f}"));
                }
                if self.type_like(o) {
                    let o = self.expr(o)?;
                    return Ok(format!("{o}::{f}"));
                }
                let o = self.postfix_base(o)?;
                Ok(format!("{o}.{f}"))
            }
            ExprKind::Index(o, i) => {
                let o = self.postfix_base(o)?;
                let i = self.expr(i)?;
                Ok(format!("{o}[{i}]"))
            }
            _ => Err(format!("line {}: can't assign to this", e.line)),
        }
    }

    fn assign(&mut self, op: Option<BinOp>, target: &Expr, value: &Expr) -> R<String> {
        // `a?.b = v` only assigns when `a` isn't null.
        if let ExprKind::Field(o, f, true) = &target.kind {
            let tmp = self.temp();
            let o = self.expr(o)?;
            let inner = self.assign_to(op, format!("{tmp}.{f}"), value)?;
            return Ok(format!("{{ let mut {tmp} = {o}; if {tmp} != none {{ {inner}; }} }}"));
        }
        let t = self.place(target)?;
        self.assign_to(op, t, value)
    }

    fn assign_to(&mut self, op: Option<BinOp>, t: String, value: &Expr) -> R<String> {
        let v = self.expr(value)?;
        Ok(match op {
            None => format!("{t} = {v}"),
            Some(BinOp::Add) => format!("{t} += {v}"),
            Some(BinOp::Sub) => format!("{t} -= {v}"),
            Some(BinOp::Mul) => format!("{t} *= {v}"),
            Some(BinOp::Mod) => format!("{t} %= {v}"),
            Some(BinOp::Div) => format!("{t} = ({t}).to_float() / ({v})"),
            Some(BinOp::NullCoal) => format!("if {t} == none {{ {t} = {v}; }}"),
            Some(o) => format!("{t} = {}", bin_call(o, &t, &v)?),
        })
    }

    /// An expression that a `.field` or `[i]` can follow.
    fn postfix_base(&mut self, e: &Expr) -> R<String> {
        let s = self.expr(e)?;
        Ok(match &e.kind {
            ExprKind::Ident(_) | ExprKind::This | ExprKind::Field(..) | ExprKind::Index(..) | ExprKind::Call(..) | ExprKind::New(..) | ExprKind::Array(_) => s,
            ExprKind::Const(Const::Str(_)) => s,
            _ => format!("({s})"),
        })
    }

    fn args(&mut self, args: &[Expr]) -> R<String> {
        let mut v = Vec::new();
        for a in args {
            v.push(self.expr(a)?);
        }
        Ok(v.join(", "))
    }

    fn expr(&mut self, e: &Expr) -> R<String> {
        Ok(match &e.kind {
            ExprKind::Const(c) => match c {
                Const::Null => "none".into(),
                Const::Bool(b) => b.to_string(),
                Const::Int(i) => i.to_string(),
                Const::Float(f) => float_lit(*f),
                Const::Str(s) => string_lit(s),
            },
            ExprKind::Ident(n) => self.name(n),
            ExprKind::This => "self".into(),
            // A bare `super` is the object itself, seen as its engine type.
            ExprKind::Super => "self".into(),
            ExprKind::Field(o, f, safe) => {
                if matches!(o.kind, ExprKind::Super) {
                    return Ok(format!("super.{f}"));
                }
                if self.type_like(o) {
                    let o = self.expr(o)?;
                    return Ok(format!("{o}::{f}"));
                }
                if *safe {
                    let t = self.temp();
                    let o = self.expr(o)?;
                    return Ok(format!("{{ let {t} = {o}; if {t} == none {{ none }} else {{ {t}.{f} }} }}"));
                }
                let o = self.postfix_base(o)?;
                format!("{o}.{f}")
            }
            ExprKind::Index(o, i) => {
                let o = self.postfix_base(o)?;
                let i = self.expr(i)?;
                format!("{o}[{i}]")
            }
            ExprKind::Call(callee, args) => self.call(callee, args)?,
            ExprKind::New(cls, args) => {
                let short = cls.rsplit('.').next().unwrap_or(cls).to_owned();
                match short.as_str() {
                    "Map" | "StringMap" | "IntMap" | "ObjectMap" if args.is_empty() => "hx_map()".into(),
                    "Array" if args.is_empty() => "[]".into(),
                    _ => {
                        let n = if cls.contains('.') {
                            self.imports.push((short.clone(), cls.to_string()));
                            short.clone()
                        } else {
                            self.name(&short)
                        };
                        let a = self.args(args)?;
                        format!("{n}::new({a})")
                    }
                }
            }
            ExprKind::Bin(op @ (BinOp::And | BinOp::Or), a, b) => {
                let x = self.cond(a)?;
                let y = self.cond(b)?;
                if *op == BinOp::And {
                    format!("({x} && {y})")
                } else {
                    format!("({x} || {y})")
                }
            }
            ExprKind::Bin(op, a, b) => {
                let x = self.expr(a)?;
                let y = self.expr(b)?;
                match op {
                    BinOp::Add => format!("({x} + {y})"),
                    BinOp::Sub => format!("({x} - {y})"),
                    BinOp::Mul => format!("({x} * {y})"),
                    BinOp::Div => {
                        if matches!(a.kind, ExprKind::Const(Const::Float(_))) || matches!(b.kind, ExprKind::Const(Const::Float(_))) {
                            format!("({x} / {y})")
                        } else {
                            format!("(({x}).to_float() / {y})")
                        }
                    }
                    BinOp::Mod => format!("({x} % {y})"),
                    BinOp::Eq => format!("({x} == {y})"),
                    BinOp::Ne => format!("({x} != {y})"),
                    BinOp::Lt => format!("({x} < {y})"),
                    BinOp::Le => format!("({x} <= {y})"),
                    BinOp::Gt => format!("({x} > {y})"),
                    BinOp::Ge => format!("({x} >= {y})"),
                    BinOp::And => format!("({x} && {y})"),
                    BinOp::Or => format!("({x} || {y})"),
                    BinOp::NullCoal => {
                        let t = self.temp();
                        format!("{{ let {t} = {x}; if {t} == none {{ {y} }} else {{ {t} }} }}")
                    }
                    o => bin_call(*o, &x, &y)?,
                }
            }
            ExprKind::Assign(op, target, value) => {
                // An assignment used as a value: assign, then read it back.
                let s = self.assign(*op, target, value)?;
                if let ExprKind::Field(_, _, true) = &target.kind {
                    // `a?.b = v` as a value: the value is `v` (or null when `a` is).
                    format!("{{ {s}; none }}")
                } else {
                    let t = self.place(target)?;
                    format!("{{ {s}; {t} }}")
                }
            }
            ExprKind::Unop(op, postfix, x) => match op {
                UnOp::Neg => format!("(-{})", self.expr(x)?),
                UnOp::Not => format!("!({})", self.cond(x)?),
                UnOp::BitNot => format!("bit_xor({}, -1)", self.expr(x)?),
                UnOp::Inc | UnOp::Dec => {
                    let t = self.place(x)?;
                    let o = if *op == UnOp::Inc { "+=" } else { "-=" };
                    if *postfix {
                        let tmp = self.temp();
                        format!("{{ let {tmp} = {t}; {t} {o} 1; {tmp} }}")
                    } else {
                        format!("{{ {t} {o} 1; {t} }}")
                    }
                }
            },
            ExprKind::Ternary(c, a, b) => {
                let c = self.cond(c)?;
                format!("(if {c} {{ {} }} else {{ {} }})", self.expr(a)?, self.expr(b)?)
            }
            ExprKind::If(c, t, e2) => {
                let c = self.cond(c)?;
                let tb = self.value_block(t)?;
                match e2 {
                    Some(e2) => {
                        let eb = self.value_block(e2)?;
                        format!("(if {c} {tb} else {eb})")
                    }
                    None => format!("(if {c} {tb} else {{ none }})"),
                }
            }
            ExprKind::Block(_) => self.value_block(e)?,
            ExprKind::Function(def) => {
                if def.name.is_empty() {
                    self.closure(def)?
                } else {
                    // A named function as a value: it can call itself by name.
                    self.scopes.push(HashSet::new());
                    self.declare(&def.name);
                    let n = local_name(&def.name);
                    let f = self.closure(def)?;
                    self.scopes.pop();
                    format!("{{ let mut {n} = none; {n} = {f}; {n} }}")
                }
            }
            ExprKind::Switch(subject, cases, default) => self.switch(subject, cases, default.as_deref(), true)?,
            ExprKind::Array(items) => format!("[{}]", self.args(items)?),
            ExprKind::Map(pairs) => {
                let mut v = Vec::new();
                for (k, x) in pairs {
                    v.push(format!("[{}, {}]", self.expr(k)?, self.expr(x)?));
                }
                // A Haxe `Map` (with `exists`, `get`, `set`), not an object.
                format!("hx_map([{}])", v.join(", "))
            }
            ExprKind::Object(fields) => {
                let mut v = Vec::new();
                for (k, x) in fields {
                    let key = if k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !k.is_empty() && !k.starts_with(|c: char| c.is_ascii_digit()) && !KEYWORDS.contains(&&**k) {
                        k.to_string()
                    } else {
                        string_lit(k)
                    };
                    v.push(format!("{key}: {}", self.expr(x)?));
                }
                format!("#{{ {} }}", v.join(", "))
            }
            ExprKind::Comprehension(body) => {
                let c = self.temp();
                let mut out = format!("{{\n{}    let mut {c} = [];\n", self.pad());
                self.indent += 1;
                self.collect(body, &c, &mut out)?;
                let _ = write!(out, "{}{c}\n", self.pad());
                self.indent -= 1;
                let _ = write!(out, "{}}}", self.pad());
                out
            }
            ExprKind::Interp(parts) => {
                let mut v = vec!["\"\"".to_owned()];
                for p in parts {
                    match p {
                        InterpPart::Lit(s) => v.push(string_lit(s)),
                        InterpPart::Expr(x) => v.push(format!("({})", self.expr(x)?)),
                    }
                }
                format!("({})", v.join(" + "))
            }
            ExprKind::Cast(x) => self.expr(x)?,
            ExprKind::Is(x, ty) => format!("is_a({}, {})", self.expr(x)?, string_lit(ty.rsplit('.').next().unwrap_or(ty))),
            ExprKind::Range(..) => return Err(format!("line {}: a range outside a `for`", e.line)),
            ExprKind::Var(_) | ExprKind::Return(_) | ExprKind::Break | ExprKind::Continue | ExprKind::Throw(_) | ExprKind::While(..) | ExprKind::For(..) | ExprKind::Try(..) => {
                // A statement where a value is expected (the last line of a block).
                let mut out = String::new();
                let saved = self.indent;
                self.indent += 1;
                self.stmt(e, &mut out)?;
                self.indent = saved;
                format!("{{\n{}{}}}", out, self.pad())
            }
        })
    }

    fn call(&mut self, callee: &Expr, args: &[Expr]) -> R<String> {
        let a = self.args(args)?;
        Ok(match &callee.kind {
            ExprKind::Super => format!("super.new({a})"),
            ExprKind::Field(o, f, safe) => {
                if matches!(o.kind, ExprKind::Super) {
                    return Ok(format!("super.{f}({a})"));
                }
                if self.type_like(o) {
                    let o = self.expr(o)?;
                    return Ok(format!("{o}::{f}({a})"));
                }
                // Mixtape's lists remove by position, Haxe's by value.
                let f = if !self.plain && &**f == "remove" && args.len() == 1 { "remove_value" } else { &**f };
                if *safe {
                    let t = self.temp();
                    let o = self.expr(o)?;
                    return Ok(format!("{{ let {t} = {o}; if {t} == none {{ none }} else {{ {t}.{f}({a}) }} }}"));
                }
                let o = self.postfix_base(o)?;
                format!("{o}.{f}({a})")
            }
            ExprKind::Ident(n) => {
                let target = self.name(n);
                format!("{target}({a})")
            }
            _ => {
                let c = self.expr(callee)?;
                format!("({c})({a})")
            }
        })
    }

    /// The body of `[for ...]`: each value it gives is pushed onto `list`.
    fn collect(&mut self, e: &Expr, list: &str, out: &mut String) -> R<()> {
        let pad = self.pad();
        match &e.kind {
            ExprKind::For(k, v, iter, body) => {
                let head = self.for_head(k.as_deref(), v, iter)?;
                self.scopes.push(HashSet::new());
                if let Some(k) = k {
                    self.declare(k);
                }
                self.declare(v);
                let _ = writeln!(out, "{pad}{head} {{");
                self.indent += 1;
                self.collect(body, list, out)?;
                self.indent -= 1;
                self.scopes.pop();
                let _ = writeln!(out, "{pad}}}");
            }
            ExprKind::While(c, body, false) => {
                let c = self.cond(c)?;
                let _ = writeln!(out, "{pad}while {c} {{");
                self.indent += 1;
                self.collect(body, list, out)?;
                self.indent -= 1;
                let _ = writeln!(out, "{pad}}}");
            }
            ExprKind::If(c, t, e2) => {
                let c = self.cond(c)?;
                let _ = writeln!(out, "{pad}if {c} {{");
                self.indent += 1;
                self.collect(t, list, out)?;
                self.indent -= 1;
                match e2 {
                    Some(e2) => {
                        let _ = writeln!(out, "{pad}}} else {{");
                        self.indent += 1;
                        self.collect(e2, list, out)?;
                        self.indent -= 1;
                        let _ = writeln!(out, "{pad}}}");
                    }
                    None => {
                        let _ = writeln!(out, "{pad}}}");
                    }
                }
            }
            ExprKind::Block(items) if !items.is_empty() => {
                self.scopes.push(HashSet::new());
                for s in &items[..items.len() - 1] {
                    self.stmt(s, out)?;
                }
                self.collect(&items[items.len() - 1], list, out)?;
                self.scopes.pop();
            }
            _ => {
                let v = self.expr(e)?;
                let _ = writeln!(out, "{pad}{list}.push({v});");
            }
        }
        Ok(())
    }
}

fn bin_call(op: BinOp, x: &str, y: &str) -> R<String> {
    let f = match op {
        BinOp::BitAnd => "bit_and",
        BinOp::BitOr => "bit_or",
        BinOp::BitXor => "bit_xor",
        BinOp::Shl => "bit_shl",
        BinOp::Shr | BinOp::UShr => "bit_shr",
        o => return Err(format!("operator {o:?}")),
    };
    Ok(format!("{f}({x}, {y})"))
}

fn contains_continue(e: &Expr) -> bool {
    format!("{e:?}").contains("Continue")
}

#[allow(dead_code)]
fn _rc(_: Rc<str>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_a_song_script() {
        let src = r#"import funkin.play.song.Song;
import funkin.save.Save;

class BopeeboSong extends Song
{
  function new()
  {
    super('bopeebo');
  }

  public override function listAltInstrumentalIds(difficultyId:String, variationId:String):Array<String>
  {
    var results:Array<String> = super.listAltInstrumentalIds(difficultyId, variationId);
    if (difficultyId == 'easy' || difficultyId == 'normal')
    {
      var hasBeaten = Save.instance.hasBeatenSong(this.id, null, 'pico');
      if (!hasBeaten) results = [for (id in results) if (id != 'pico') id];
    }
    return results;
  }
}
"#;
        let out = translate(src, "scripts/songs/bopeebo.hxc").unwrap();
        assert!(out.contains("use funkin::play::song::Song;"), "{out}");
        assert!(out.contains("class BopeeboSong: Song {"), "{out}");
        assert!(out.contains("super.new(\"bopeebo\");"), "{out}");
        assert!(out.contains("Save::instance.hasBeatenSong(self.id, none, \"pico\")"), "{out}");
    }

    #[test]
    fn bare_names_and_operators() {
        let src = r#"import funkin.play.character.AnimateAtlasCharacter;
using StringTools;
enum Mood { HAPPY; SAD; }
class GirlfriendCharacter extends AnimateAtlasCharacter
{
  var mood = HAPPY;
  static var count:Int = 0;
  function new() { super('gf'); count++; }
  override function dance(force:Bool):Void
  {
    if (!force && getCurrentAnimation().startsWith('hair') && !isAnimationFinished()) return;
    var half = 3 / 2;
    var n = this.thing?.size ?? 4;
    switch (mood) {
      case HAPPY: trace('yay $half');
      case SAD | _: trace('no');
    }
    var f = function(t) { return t * 2; };
    super.dance(force);
  }
}
"#;
        let out = translate(src, "gf.hxc").unwrap();
        assert!(out.contains("self.getCurrentAnimation().startsWith(\"hair\")"), "{out}");
        assert!(out.contains("(3).to_float() / 2"), "{out}");
        assert!(out.contains("GirlfriendCharacter::count += 1;"), "{out}");
        assert!(out.contains("Mood::HAPPY"), "{out}");
        assert!(out.contains("enum Mood { HAPPY, SAD }"), "{out}");
    }
}

/// Every script of the real game translates (`RUSTED_MIC_TEST_ASSETS=<game>/assets`).
#[cfg(test)]
mod game {
    /// The original and its translation, run on the same interpreter, agree.
    #[test]
    fn runs_the_same_as_the_original() {
        let src = r#"enum Mood { HAPPY; SAD; }
class Base {
  public var hits:Int = 0;
  public function new() {}
  public function hit(n:Int):Int { hits += n; return hits; }
}
class Thing extends Base {
  static var made:Int = 0;
  var mood = Mood.HAPPY;
  var log:Array<String> = [];
  var counts = new Map<String, Int>();
  var label(get, never):String;
  function get_label():String { return "L" + hits; }
  public function new(name:String) { super(); Thing.made += 1; log.push(name); }
  override public function hit(n:Int):Int {
    var r = super.hit(n * 2);
    if (r > 5) mood = Mood.SAD;
    return r;
  }
  public function report():String {
    var total = 0;
    for (x in [1, 2, 3]) total += x;
    var f = function(a, b) return a + b;
    counts.set("a", 1);
    var evens = [for (i in 0...6) if (i % 2 == 0) i];
    var m = switch (mood) { case HAPPY: "happy"; case SAD: "sad"; default: "?"; };
    var name:String = log[0];
    if (hits > 0) var q = hits * 2;
    switch (name) { case "x" | "bob": total += 100; default: }
    return 'q$q made ${Thing.made} ${log.length} ${name.toUpperCase()} $m ${f(total, 1)} ${counts.exists("a")} ${counts.get("a")} ${evens.length} $label ${hits / 4}';
  }
}"#;
        let tape = crate::translate(src, "thing.hxc").unwrap();
        let run = |tape_src: &str| -> String {
            let mut interp = funkin_script::Interp::new();
            interp.load_tape(tape_src, "thing.tape").unwrap();
            let mut host = funkin_script::NoHost;
            interp.link(&mut host);
            let cls = interp.class("Thing").unwrap();
            let obj = funkin_script::Value::Instance(interp.instantiate(&mut host, &cls, vec![funkin_script::Value::str("bob")]).unwrap());
            let mut out = String::new();
            for n in [1, 2] {
                let v = interp.call_method(&mut host, &obj, "hit", vec![funkin_script::Value::Int(n)]).unwrap();
                out += &format!("{v} ");
            }
            out += &interp.call_method(&mut host, &obj, "report", vec![]).unwrap().to_string();
            out
        };
        // What the original printed under the HScript interpreter.
        let original = "2 6 q12 made 1 1 BOB sad 107 true 1 3 L6 1.5";
        assert_eq!(original, run(&tape), "\n{tape}");
    }

    #[test]
    #[ignore]
    fn translates_the_game_scripts() {
        let Some(root) = std::env::var_os("RUSTED_MIC_TEST_ASSETS") else { return };
        let mut stack = vec![std::path::PathBuf::from(root).join("scripts")];
        let (mut ok, mut failed) = (0, Vec::new());
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "hxc") {
                    let src = std::fs::read_to_string(&p).unwrap();
                    match super::translate(&src, &p.display().to_string()) {
                        Ok(out) => {
                            ok += 1;
                            if let Some(dir) = std::env::var_os("HX2TAPE_OUT") {
                                let name = p.file_name().unwrap().to_string_lossy().replace(".hxc", ".tape");
                                std::fs::write(std::path::Path::new(&dir).join(name), out).unwrap();
                            }
                        }
                        Err(e) => failed.push(format!("{}: {e}", p.display())),
                    }
                }
            }
        }
        for f in &failed {
            eprintln!("FAILED {f}\n");
        }
        eprintln!("{ok} translated, {} failed", failed.len());
        assert!(failed.is_empty());
    }
    /// Every `.hxc` under the folders in `HX2TAPE_DIRS` (`;`-separated: mods
    /// to try the translator on). Scripts the interpreter can't parse either
    /// are counted apart.
    #[test]
    #[ignore]
    fn translates_mod_scripts() {
        let Some(dirs) = std::env::var_os("HX2TAPE_DIRS") else { return };
        let mut stack: Vec<std::path::PathBuf> = dirs.to_string_lossy().split(';').filter(|d| !d.is_empty()).map(std::path::PathBuf::from).collect();
        let (mut ok, mut unparsable, mut failed) = (0, 0, Vec::new());
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "hxc") {
                    let Ok(bytes) = std::fs::read(&p) else { continue };
                    let src = String::from_utf8_lossy(&bytes);
                    let src = src.trim_start_matches('\u{feff}');
                    if crate::parse_module(src, "x", &crate::defines()).is_err() {
                        unparsable += 1;
                        continue;
                    }
                    match crate::translate(src, &p.display().to_string()) {
                        Ok(_) => ok += 1,
                        Err(e) => failed.push(format!("{}: {e}", p.display())),
                    }
                }
            }
        }
        for f in &failed {
            eprintln!("FAILED {f}\n");
        }
        eprintln!("{ok} translated, {} failed, {unparsable} the interpreter can't parse either", failed.len());
        assert!(failed.is_empty());
    }
}

/// The HScript reader (moved here from the script runtime, which no longer reads HScript).
#[cfg(test)]
mod parse_tests {
    use funkin_script::{Interp, NoHost, Value};

    #[test]
    fn classes_parse_and_run() {
        let src = r#"
            enum Mood { HAPPY; SAD; }
            class Base {
                var n:Int = 1;
                public function new(x) { n = x; }
                function hello() { return 'base ' + n; }
                static var count = 10;
                static function twice(v) return v * 2;
            }
            class Child extends Base {
                var mood = Mood.HAPPY;
                function new() { super(5); }
                override function hello() { return 'child/' + super.hello() + '/' + Base.twice(count); }
                function moody() { return switch (mood) { case HAPPY: 'yay'; case SAD: 'boo'; }; }
                var cb = null;
                function callback() { if (cb == null) cb = function(x) return x + n; return cb; }
            }
        "#;
        let mut i = Interp::new();
        i.load_tape(&crate::translate(src, "test.hxc").unwrap(), "test.tape").unwrap();
        i.link(&mut NoHost);
        let c = i.class("Child").unwrap();
        let inst = i.instantiate(&mut NoHost, &c, vec![]).unwrap();
        let v = Value::Instance(inst);
        assert_eq!(i.call_method(&mut NoHost, &v, "hello", vec![]).unwrap().to_string(), "child/base 5/20");
        assert_eq!(i.call_method(&mut NoHost, &v, "moody", vec![]).unwrap().to_string(), "yay");
        assert!(i.is_type(&mut NoHost, &v, "Base"));
        // A callback the engine keeps is the same function each time it's handed over (a signal's `remove`).
        let (a, b) = (i.get(&mut NoHost, &v, "hello").unwrap(), i.get(&mut NoHost, &v, "hello").unwrap());
        assert!(a.same_function(&b));
        let (a, b) = (i.call_method(&mut NoHost, &v, "callback", vec![]).unwrap(), i.call_method(&mut NoHost, &v, "callback", vec![]).unwrap());
        assert!(a.same_function(&b));
        assert_eq!(i.call(&mut NoHost, &a, vec![Value::Int(2)]).unwrap().to_string(), "7");
        assert!(!a.same_function(&i.get(&mut NoHost, &v, "moody").unwrap()));
    }

    /// A list a class keeps does what Mixtape's lists do; Haxe's `remove`
    /// still goes by value.
    #[test]
    fn lists_in_classes() {
        let mut i = Interp::new();
        let src = r#"
            class Bag {
                let mut l = [5, 0, 7];
                fn take(&mut self) { return self.l.remove(0); }
                fn more(&mut self) { self.l.extend([1, 2]); self.l.sort(); return self.l.sum(); }
                fn odd(&mut self) { return self.l.any(|x| x == 7); }
                fn show(&mut self) { return self.l.join(","); }
            }
        "#;
        i.load_tape(src, "bag.tape").unwrap();
        i.load_tape(&crate::translate("class Old { var l = [5, 0, 7]; function new() {} function drop() { l.remove(0); return l.join(','); } }", "old.hxc").unwrap(), "old.tape").unwrap();
        i.link(&mut NoHost);
        let mut ask = |class: &str, calls: &[&str]| {
            let c = i.class(class).unwrap();
            let v = Value::Instance(i.instantiate(&mut NoHost, &c, vec![]).unwrap());
            calls.iter().map(|m| i.call_method(&mut NoHost, &v, m, vec![]).unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(ask("Bag", &["take", "more", "odd", "show"]), ["5", "10", "true", "0,1,2,7"]);
        assert_eq!(ask("Old", &["drop"]), ["5,7"]);
    }

    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "hxc") {
                out.push(p);
            }
        }
    }

    /// Every script the game ships parses (needs `RUSTED_MIC_TEST_ASSETS`).
    #[test]
    #[ignore]
    fn parses_game_scripts() {
        let root = std::env::var("RUSTED_MIC_TEST_ASSETS").expect("RUSTED_MIC_TEST_ASSETS");
        let mut files = Vec::new();
        walk(&std::path::Path::new(&root).join("scripts"), &mut files);
        assert!(!files.is_empty());
        let mut bad = Vec::new();
        for f in &files {
            let src = std::fs::read_to_string(f).unwrap();
            if let Err(e) = crate::parse_module(&src, &f.display().to_string(), &crate::defines()) {
                bad.push(e.to_string());
            }
        }
        assert!(bad.is_empty(), "{} of {} failed:\n{}", bad.len(), files.len(), bad.join("\n"));
    }
}
