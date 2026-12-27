//! [`ast`](crate::ast) → bytecode ([`Proto`]s), resolving every name ahead
//! of time: locals live in stack slots, captured variables in upvalues,
//! top-level names in the script's globals. Mistakes that can be caught
//! before the script runs (unknown names, assigning to a variable that
//! isn't `mut`, missing struct fields, wrong argument counts) are caught here.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// The module global a host defines so `self` outside methods means its
/// object (see `ExprKind::SelfValue`).
pub const SELF_GLOBAL: &str = "__self";

use crate::ast::*;
use crate::error::{closest, Error, Span};
use crate::value::{TypeDef, TypeKind, Value, VariantValue};
use crate::vm::{Closure, Op, Proto};

/// What a script's top-level name is.
#[derive(Debug, Clone)]
pub enum GlobalKind {
    Let { mutable: bool },
    Fn { arity: usize },
    Type,
}

/// A script's top-level names and their values.
#[derive(Default)]
pub struct ModuleData {
    pub name: String,
    pub src: Rc<str>,
    pub names: HashMap<String, u32>,
    pub kinds: Vec<GlobalKind>,
    pub values: Vec<Value>,
    /// The top-level code, until it has run.
    pub init: Option<Rc<Proto>>,
    /// `use` names: (global slot, name, full path), resolved by the host on load.
    pub uses: Vec<(u32, String, String)>,
    /// The script's classes, for the engine to register.
    pub classes: Vec<ClassInfo>,
    /// Conditions take any value, as in Haxe (`//! haxe-conditions`).
    pub loose: bool,
    /// Conditions take any value, (`//! loose-conditions`): only
    /// `none` and `false` are false. Implies `loose`.
    pub strict_none: bool,
}

/// A compiled `class`: what the engine needs to make it a class of its own.
#[derive(Clone)]
pub struct ClassInfo {
    pub name: String,
    pub base: Option<String>,
    pub fields: Vec<ClassFieldInfo>,
    pub methods: Vec<ClassMethodInfo>,
}

#[derive(Clone)]
pub struct ClassFieldInfo {
    pub name: String,
    pub is_static: bool,
    pub get: bool,
    pub set: bool,
    /// A function giving the starting value (taking `self` unless static).
    pub init: Option<Value>,
}

#[derive(Clone)]
pub struct ClassMethodInfo {
    pub name: String,
    pub is_static: bool,
    /// Parameters, not counting `self`.
    pub arity: usize,
    pub func: Value,
}

impl ModuleData {
    fn declare(&mut self, name: &str, kind: GlobalKind) -> u32 {
        let slot = self.values.len() as u32;
        self.names.insert(name.to_owned(), slot);
        self.kinds.push(kind);
        self.values.push(Value::None);
        slot
    }
}

/// The names every script can use (built-in functions, engine objects).
pub struct Prelude<'a> {
    pub names: &'a HashMap<String, u32>,
}

struct Local {
    name: String,
    mutable: bool,
    slot: u16,
    depth: usize,
    captured: bool,
}

#[allow(dead_code)] // names kept for debugging
struct Upval {
    name: String,
    mutable: bool,
    from_local: bool,
    index: u16,
}

#[derive(Clone, Copy, PartialEq)]
enum LoopKind {
    Loop,
    While,
    For,
}

struct LoopCtx {
    kind: LoopKind,
    /// Stack height when the loop started (what `break` returns to).
    height: u16,
    /// Stack height at the top of each pass (what `continue` returns to).
    cont_height: u16,
    cont_target: usize,
    breaks: Vec<usize>,
}

struct FnState {
    proto: Proto,
    locals: Vec<Local>,
    upvals: Vec<Upval>,
    depth: usize,
    height: u16,
    loops: Vec<LoopCtx>,
    self_kind: SelfKind,
    /// The top-level code (where `let` makes globals).
    top: bool,
    ret: Option<TypeName>,
}

pub struct Compiler<'a> {
    module: &'a mut ModuleData,
    module_id: usize,
    prelude: Prelude<'a>,
    fns: Vec<FnState>,
    types: HashMap<String, Rc<TypeDef>>,
    /// Methods each type gets from `impl` blocks: name → takes `self`, arity.
    methods: HashMap<String, HashMap<String, (bool, usize)>>,
    /// Top-level `let`s that have run, for top-level code.
    ready: HashSet<String>,
    impl_type: Option<String>,
    /// The class whose methods are being compiled (for `super`).
    class_ctx: Option<String>,
}

type R<T> = Result<T, Error>;

const BUILTIN_TYPES: &[&str] = &["int", "float", "bool", "string", "list", "map", "range", "fn", "any", "number", "none", "object"];

impl<'a> Compiler<'a> {
    pub fn new(module: &'a mut ModuleData, module_id: usize, prelude: Prelude<'a>) -> Self {
        Compiler { module, module_id, prelude, fns: Vec::new(), types: HashMap::new(), methods: HashMap::new(), ready: HashSet::new(), impl_type: None, class_ctx: None }
    }

    fn new_fn(&self, name: &str, self_kind: SelfKind, top: bool, ret: Option<TypeName>) -> FnState {
        FnState {
            proto: Proto { name: name.into(), module: self.module_id, ..Proto::default() },
            locals: Vec::new(),
            upvals: Vec::new(),
            depth: 0,
            height: 0,
            loops: Vec::new(),
            self_kind,
            top,
            ret,
        }
    }

    /// Compile a whole script; returns the code that runs its top level.
    pub fn compile_module(mut self, m: &Module) -> R<Rc<Proto>> {
        // 1. Declare every top-level item, so code can use names declared
        //    further down the file.
        for s in &m.stmts {
            if let Stmt::Item(item) = s {
                match item {
                    Item::Struct(d) => {
                        self.check_new_global(&d.name, d.span)?;
                        let ty = Rc::new(TypeDef { name: d.name.as_str().into(), kind: TypeKind::Struct { fields: d.fields.iter().map(|f| f.0.as_str().into()).collect() }, methods: RefCell::new(HashMap::new()) });
                        let slot = self.module.declare(&d.name, GlobalKind::Type);
                        self.module.values[slot as usize] = Value::Type(ty.clone());
                        self.types.insert(d.name.clone(), ty);
                    }
                    Item::Enum(d) => {
                        self.check_new_global(&d.name, d.span)?;
                        let mut seen = HashSet::new();
                        for (v, _, sp) in &d.variants {
                            if !seen.insert(v) {
                                return Err(Error::new(*sp, format!("the variant `{v}` is listed twice")));
                            }
                        }
                        let ty = Rc::new(TypeDef { name: d.name.as_str().into(), kind: TypeKind::Enum { variants: d.variants.iter().map(|(n, a, _)| (n.as_str().into(), *a)).collect() }, methods: RefCell::new(HashMap::new()) });
                        let slot = self.module.declare(&d.name, GlobalKind::Type);
                        self.module.values[slot as usize] = Value::Type(ty.clone());
                        self.types.insert(d.name.clone(), ty);
                    }
                    Item::Fn(f) => {
                        self.check_new_global(&f.name, f.name_span)?;
                        self.module.declare(&f.name, GlobalKind::Fn { arity: f.params.len() });
                    }
                    Item::Impl(_) => {}
                    Item::Use(u) => {
                        self.check_new_global(&u.name, u.span)?;
                        let slot = self.module.declare(&u.name, GlobalKind::Let { mutable: false });
                        self.module.uses.push((slot, u.name.clone(), u.path.clone()));
                        self.ready.insert(u.name.clone());
                    }
                    Item::Class(c) => {
                        // The engine sets this to the class itself once it's registered.
                        self.check_new_global(&c.name, c.span)?;
                        self.module.declare(&c.name, GlobalKind::Let { mutable: false });
                        self.ready.insert(c.name.clone());
                    }
                }
            }
        }
        for s in &m.stmts {
            match s {
                Stmt::Item(Item::Impl(imp)) => {
                    if !self.types.contains_key(&imp.ty) {
                        return Err(self.unknown_type(&imp.ty, imp.span));
                    }
                    let entry = self.methods.entry(imp.ty.clone()).or_default();
                    for f in &imp.fns {
                        if entry.insert(f.name.clone(), (f.self_kind != SelfKind::None, f.params.len())).is_some() {
                            return Err(Error::new(f.name_span, format!("`{}` already has a function called `{}`", imp.ty, f.name)));
                        }
                    }
                    if let Some(ty) = self.types.get(&imp.ty) {
                        for f in &imp.fns {
                            if ty.field_index(&f.name).is_some() {
                                return Err(Error::new(f.name_span, format!("`{}` has a field called `{}` too", imp.ty, f.name)).help("give the method another name"));
                            }
                        }
                    }
                }
                Stmt::Let { pattern, span, .. } => {
                    for (name, mutable, sp) in pattern_names(pattern) {
                        self.check_new_global(&name, sp)?;
                        self.module.declare(&name, GlobalKind::Let { mutable });
                    }
                    let _ = span;
                }
                _ => {}
            }
        }
        // 2. Functions and methods.
        for s in &m.stmts {
            match s {
                Stmt::Item(Item::Fn(f)) => {
                    let proto = self.function(f, None)?;
                    let slot = self.module.names[&f.name];
                    self.module.values[slot as usize] = Value::Func(Rc::new(Closure { proto, upvals: Vec::new() }));
                }
                Stmt::Item(Item::Impl(imp)) => {
                    self.impl_type = Some(imp.ty.clone());
                    for f in &imp.fns {
                        let proto = self.function(f, Some(&imp.ty))?;
                        let ty = &self.types[&imp.ty];
                        ty.methods.borrow_mut().insert(f.name.as_str().into(), Value::Func(Rc::new(Closure { proto, upvals: Vec::new() })));
                    }
                    self.impl_type = None;
                }
                Stmt::Item(Item::Class(c)) => {
                    let info = self.class(c)?;
                    self.module.classes.push(info);
                }
                _ => {}
            }
        }
        // 3. The top-level code, in order.
        self.fns.push(self.new_fn("<top level>", SelfKind::None, true, None));
        for s in &m.stmts {
            match s {
                Stmt::Item(_) => {}
                Stmt::Let { pattern, ty, value, span } => {
                    self.expr(value)?;
                    if let Some(t) = ty {
                        self.check_type_op(t, &pattern_label(pattern), value.span)?;
                    }
                    self.bind_pattern(pattern, *span)?;
                    for (n, _, _) in pattern_names(pattern) {
                        self.ready.insert(n);
                    }
                }
                Stmt::Expr(e) => {
                    self.expr(e)?;
                    self.emit(Op::Pop, e.span);
                }
            }
        }
        self.emit(Op::None, Span::default());
        self.emit(Op::Return, Span::default());
        let f = self.fns.pop().expect("top level");
        Ok(Rc::new(f.proto))
    }

    fn class(&mut self, c: &ClassDecl) -> R<ClassInfo> {
        self.class_ctx = Some(c.name.clone());
        let mut info = ClassInfo { name: c.name.clone(), base: c.base.clone(), fields: Vec::new(), methods: Vec::new() };
        for f in &c.fields {
            let init = match &f.init {
                Some(e) => {
                    let decl = FnDecl {
                        name: format!("{} (start value)", f.name),
                        name_span: f.span,
                        params: Vec::new(),
                        self_kind: if f.is_static { SelfKind::None } else { SelfKind::Mutable },
                        ret: None,
                        body: Block { stmts: Vec::new(), tail: Some(Box::new(e.clone())), span: e.span },
                        span: f.span,
                    };
                    let proto = self.function(&decl, Some(&c.name))?;
                    Some(Value::Func(Rc::new(Closure { proto, upvals: Vec::new() })))
                }
                None => None,
            };
            info.fields.push(ClassFieldInfo { name: f.name.clone(), is_static: f.is_static, get: f.get, set: f.set, init });
        }
        let mut seen = HashSet::new();
        for m in &c.methods {
            if !seen.insert(&m.name) {
                return Err(Error::new(m.name_span, format!("`{}` already has a method called `{}`", c.name, m.name)));
            }
            let proto = self.function(m, Some(&c.name))?;
            info.methods.push(ClassMethodInfo { name: m.name.clone(), is_static: m.self_kind == SelfKind::None, arity: m.params.len(), func: Value::Func(Rc::new(Closure { proto, upvals: Vec::new() })) });
        }
        self.class_ctx = None;
        Ok(info)
    }

    /// `__super_*(self, "Class", "name", ...)`: the engine runs the base class's version.
    fn super_op(&mut self, helper: &str, name: &str, span: Span) -> R<()> {
        let Some(class) = self.class_ctx.clone() else {
            return Err(Error::new(span, "`super` only works in a class's methods"));
        };
        if !self.fns.iter().any(|f| f.self_kind != SelfKind::None) {
            return Err(Error::new(span, "`super` needs `self`: use it in a method that takes `&mut self`"));
        }
        self.load_name(helper, span)?;
        self.load_name("self", span)?;
        let ck = self.constant(Value::Str(class.as_str().into()));
        self.emit(Op::Const(ck), span);
        let nk = self.constant(Value::Str(name.into()));
        self.emit(Op::Const(nk), span);
        Ok(())
    }

    /// Is `name` a value from the engine or the script (not a Mixtape type)?
    fn is_value_namespace(&self, name: &str) -> bool {
        name != "Self" && !self.types.contains_key(name) && (self.module.names.contains_key(name) || self.prelude.names.contains_key(name))
    }

    fn check_new_global(&self, name: &str, span: Span) -> R<()> {
        if self.module.names.contains_key(name) {
            return Err(Error::new(span, format!("`{name}` is already declared in this script")).help("pick another name"));
        }
        Ok(())
    }

    fn unknown_type(&self, name: &str, span: Span) -> Error {
        let mut e = Error::new(span, format!("there's no struct or enum called `{name}`"));
        if let Some(c) = closest(name, self.types.keys().map(|s| s.as_str())) {
            e = e.help(format!("did you mean `{c}`?"));
        } else {
            e = e.help(format!("declare it with `struct {name} {{ ... }}` or `enum {name} {{ ... }}`"));
        }
        e
    }

    // ------------------------------------------------------------- emitting

    fn cur(&mut self) -> &mut FnState {
        self.fns.last_mut().expect("in a function")
    }

    fn emit(&mut self, op: Op, span: Span) -> usize {
        let f = self.cur();
        let effect: i32 = match op {
            Op::Const(_) | Op::None | Op::True | Op::False | Op::Dup | Op::GetLocal(_) | Op::GetUp(_) | Op::GetGlobal(_) | Op::GetBuiltin(_) | Op::Closure(_) => 1,
            Op::Dup2 => 2,
            Op::Pop | Op::SetLocal(_) | Op::SetUp(_) | Op::SetGlobal(_) | Op::JumpIfFalse(_) => -1,
            Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge | Op::GetIndex | Op::Range(_) => -1,
            Op::Call(n) | Op::Method(_, n) => -(n as i32),
            Op::SetField(_) | Op::SetFieldEngine(..) => -2,
            Op::SetIndex => -3,
            Op::List(n) | Op::Concat(n) => 1 - n as i32,
            Op::Map(n) => 1 - 2 * n as i32,
            Op::Struct(_, n) | Op::Variant(_, _, n) => 1 - n as i32,
            Op::IterNext(..) => 1,
            _ => 0,
        };
        f.height = (f.height as i32 + effect).max(0) as u16;
        f.proto.code.push(op);
        f.proto.spans.push(span);
        f.proto.code.len() - 1
    }

    fn here(&mut self) -> usize {
        self.cur().proto.code.len()
    }

    fn patch(&mut self, at: usize) {
        let to = self.here() as u32;
        self.patch_to(at, to);
    }

    fn patch_to(&mut self, at: usize, to: u32) {
        let op = &mut self.cur().proto.code[at];
        *op = match *op {
            Op::Jump(_) => Op::Jump(to),
            Op::JumpIfFalse(_) => Op::JumpIfFalse(to),
            Op::JumpIfFalseKeep(_) => Op::JumpIfFalseKeep(to),
            Op::JumpIfTrueKeep(_) => Op::JumpIfTrueKeep(to),
            Op::IterNext(s, _) => Op::IterNext(s, to),
            other => other,
        };
    }

    fn constant(&mut self, v: Value) -> u32 {
        let consts = &mut self.cur().proto.consts;
        // Reuse a string constant (field and method names repeat a lot).
        if let Value::Str(s) = &v {
            if let Some(i) = consts.iter().position(|c| matches!(c, Value::Str(t) if t == s)) {
                return i as u32;
            }
        }
        consts.push(v);
        (consts.len() - 1) as u32
    }

    fn str_const(&mut self, s: &str) -> u32 {
        self.constant(Value::Str(s.into()))
    }

    fn set_height(&mut self, h: u16) {
        self.cur().height = h;
    }

    // ------------------------------------------------------------ functions

    fn function(&mut self, f: &FnDecl, impl_ty: Option<&str>) -> R<Rc<Proto>> {
        let name = match impl_ty {
            Some(t) => format!("{t}::{}", f.name),
            None => f.name.clone(),
        };
        let mut st = self.new_fn(&name, f.self_kind, false, f.ret.clone());
        st.depth = 1;
        let mut seen = HashSet::new();
        if f.self_kind != SelfKind::None {
            st.locals.push(Local { name: "self".into(), mutable: f.self_kind == SelfKind::Mutable, slot: 0, depth: 1, captured: false });
            st.proto.self_method = true;
        }
        for p in &f.params {
            if !seen.insert(&p.name) {
                return Err(Error::new(p.span, format!("the parameter `{}` is listed twice", p.name)));
            }
            let slot = st.locals.len() as u16;
            st.locals.push(Local { name: p.name.clone(), mutable: p.mutable, slot, depth: 1, captured: false });
        }
        st.height = st.locals.len() as u16;
        st.proto.arity = st.locals.len();
        st.proto.param_names = st.locals.iter().map(|l| Rc::from(l.name.as_str())).collect();
        self.fns.push(st);
        let first = if f.self_kind != SelfKind::None { 1 } else { 0 };
        for (i, p) in f.params.iter().enumerate() {
            if let Some(t) = &p.ty {
                self.check_type_name(t)?;
                let tk = self.str_const(&self.resolve_type_name(&t.name));
                let wk = self.str_const(&format!("the parameter `{}`", p.name));
                self.emit(Op::CheckLocal((i + first) as u16, tk, wk), p.span);
            }
        }
        self.block_value(&f.body)?;
        if let Some(t) = &f.ret {
            self.check_type_name(t)?;
            let what = format!("`{}`'s result", f.name);
            self.check_type_op(t, &what, f.body.tail.as_ref().map_or(f.body.span, |e| e.span))?;
        }
        self.emit(Op::Return, f.body.span);
        let st = self.fns.pop().expect("function");
        let mut proto = st.proto;
        proto.upvals = st.upvals.iter().map(|u| (u.from_local, u.index)).collect();
        Ok(Rc::new(proto))
    }

    fn resolve_type_name(&self, name: &str) -> String {
        if name == "Self" {
            self.impl_type.clone().unwrap_or_else(|| "Self".into())
        } else if name == "str" || name == "String" {
            "string".into()
        } else if name == "i64" || name == "i32" || name == "usize" {
            "int".into()
        } else if name == "f64" || name == "f32" {
            "float".into()
        } else {
            name.to_owned()
        }
    }

    fn check_type_name(&self, t: &TypeName) -> R<()> {
        let n = self.resolve_type_name(&t.name);
        if BUILTIN_TYPES.contains(&n.as_str()) || self.types.contains_key(&n) {
            return Ok(());
        }
        let mut e = Error::new(t.span, format!("there's no type called `{}`", t.name));
        let all: Vec<&str> = BUILTIN_TYPES.iter().copied().chain(self.types.keys().map(|s| s.as_str())).collect();
        if let Some(c) = closest(&n, all) {
            e = e.help(format!("did you mean `{c}`?"));
        } else {
            e = e.help("types are int, float, bool, string, list, map, fn, any, or a struct or enum you declared");
        }
        Err(e)
    }

    /// Check the value on top of the stack against a type (keeps it).
    fn check_type_op(&mut self, t: &TypeName, what: &str, span: Span) -> R<()> {
        self.check_type_name(t)?;
        let tk = self.str_const(&self.resolve_type_name(&t.name));
        let wk = self.str_const(what);
        self.emit(Op::CheckType(tk, wk), span);
        Ok(())
    }

    // --------------------------------------------------------------- scopes

    fn begin_scope(&mut self) {
        self.cur().depth += 1;
    }

    /// Leave a scope whose value is on top of the stack.
    fn end_scope_keep(&mut self, span: Span) {
        let f = self.cur();
        let depth = f.depth;
        f.depth -= 1;
        let first = f.locals.iter().position(|l| l.depth >= depth);
        if let Some(i) = first {
            let h = f.locals[i].slot;
            f.locals.truncate(i);
            self.emit(Op::TruncateKeep(h), span);
            self.set_height(h + 1);
        }
    }

    fn declare_local(&mut self, name: &str, mutable: bool) -> u16 {
        let f = self.cur();
        let slot = f.height - 1;
        let depth = f.depth;
        f.locals.push(Local { name: name.to_owned(), mutable, slot, depth, captured: false });
        slot
    }

    // ---------------------------------------------------------------- names

    fn resolve_local(f: &FnState, name: &str) -> Option<usize> {
        f.locals.iter().rposition(|l| l.name == name)
    }

    fn resolve_upval(&mut self, level: usize, name: &str) -> Option<(u16, bool)> {
        if level == 0 {
            return None;
        }
        let parent = level - 1;
        if let Some(i) = Self::resolve_local(&self.fns[parent], name) {
            self.fns[parent].locals[i].captured = true;
            let (slot, mutable) = (self.fns[parent].locals[i].slot, self.fns[parent].locals[i].mutable);
            return Some((self.add_upval(level, name, mutable, true, slot), mutable));
        }
        let (idx, mutable) = self.resolve_upval(parent, name)?;
        Some((self.add_upval(level, name, mutable, false, idx), mutable))
    }

    fn add_upval(&mut self, level: usize, name: &str, mutable: bool, from_local: bool, index: u16) -> u16 {
        let f = &mut self.fns[level];
        if let Some(i) = f.upvals.iter().position(|u| u.from_local == from_local && u.index == index) {
            return i as u16;
        }
        f.upvals.push(Upval { name: name.to_owned(), mutable, from_local, index });
        (f.upvals.len() - 1) as u16
    }

    fn name_error(&self, name: &str, span: Span) -> Error {
        let mut names: Vec<&str> = Vec::new();
        for f in &self.fns {
            names.extend(f.locals.iter().map(|l| l.name.as_str()));
        }
        names.extend(self.module.names.keys().map(|s| s.as_str()));
        names.extend(self.prelude.names.keys().map(|s| s.as_str()));
        let mut e = Error::new(span, format!("cannot find `{name}` in this script"));
        if let Some(c) = closest(name, names) {
            e = e.help(format!("did you mean `{c}`?"));
        } else if let Some(h) = crate::lexer::foreign_hint(name) {
            e = e.help(h);
        } else {
            e = e.help(format!("declare it first, like `let {name} = 0;`"));
        }
        e
    }

    fn load_name(&mut self, name: &str, span: Span) -> R<()> {
        let level = self.fns.len() - 1;
        if let Some(i) = Self::resolve_local(&self.fns[level], name) {
            let slot = self.fns[level].locals[i].slot;
            self.emit(Op::GetLocal(slot), span);
            return Ok(());
        }
        if let Some((i, _)) = self.resolve_upval(level, name) {
            self.emit(Op::GetUp(i), span);
            return Ok(());
        }
        if let Some(&slot) = self.module.names.get(name) {
            if self.fns[level].top {
                if let GlobalKind::Let { .. } = self.module.kinds[slot as usize] {
                    if !self.ready.contains(name) {
                        return Err(Error::new(span, format!("`{name}` is used before its `let`")).help("move the `let` above this line"));
                    }
                }
            }
            self.emit(Op::GetGlobal(slot), span);
            return Ok(());
        }
        if let Some(&slot) = self.prelude.names.get(name) {
            self.emit(Op::GetBuiltin(slot), span);
            return Ok(());
        }
        Err(self.name_error(name, span))
    }

    fn not_mut(name: &str, span: Span) -> Error {
        Error::new(span, format!("`{name}` can't be changed: it wasn't declared with `mut`")).help(format!("declare it as `let mut {name} = ...` to be able to change it"))
    }

    /// Store the value on top of the stack into a name (pops it).
    fn store_name(&mut self, name: &str, span: Span) -> R<()> {
        let level = self.fns.len() - 1;
        if let Some(i) = Self::resolve_local(&self.fns[level], name) {
            let l = &self.fns[level].locals[i];
            if !l.mutable {
                if name == "self" {
                    return Err(Error::new(span, "`self` itself can't be replaced").help("change its fields instead: `self.x = ...`"));
                }
                return Err(Self::not_mut(name, span));
            }
            let slot = l.slot;
            self.emit(Op::SetLocal(slot), span);
            return Ok(());
        }
        if let Some((i, mutable)) = self.resolve_upval(level, name) {
            if !mutable {
                return Err(Self::not_mut(name, span));
            }
            self.emit(Op::SetUp(i), span);
            return Ok(());
        }
        if let Some(&slot) = self.module.names.get(name) {
            match self.module.kinds[slot as usize] {
                GlobalKind::Let { mutable: true } => {}
                GlobalKind::Let { mutable: false } => return Err(Self::not_mut(name, span)),
                GlobalKind::Fn { .. } => return Err(Error::new(span, format!("`{name}` is a function and can't be replaced"))),
                GlobalKind::Type => return Err(Error::new(span, format!("`{name}` is a type and can't be replaced"))),
            }
            self.emit(Op::SetGlobal(slot), span);
            return Ok(());
        }
        if self.prelude.names.contains_key(name) {
            return Err(Error::new(span, format!("`{name}` is built in and can't be replaced")).help(format!("make your own: `let mut my_{name} = ...;`")));
        }
        Err(self.name_error(name, span))
    }

    // ------------------------------------------------------------- patterns

    /// Bind the value on top of the stack to an irrefutable pattern (a name,
    /// `_`, or `(a, b)`), as `let` and `for` do.
    fn bind_pattern(&mut self, p: &Pattern, span: Span) -> R<()> {
        let top = self.cur().top && self.cur().depth == 0;
        match &p.kind {
            PatKind::Bind(name, mutable) => {
                if top {
                    let slot = self.module.names[name];
                    self.emit(Op::SetGlobal(slot), p.span);
                } else {
                    self.declare_local(name, *mutable);
                }
                Ok(())
            }
            PatKind::Wild => {
                if !top {
                    self.declare_local("", false);
                } else {
                    self.emit(Op::Pop, p.span);
                }
                Ok(())
            }
            PatKind::Tuple(items) => {
                // The list waits in a hidden local while it is unpacked.
                let src = self.declare_local("", false);
                self.emit(Op::GetLocal(src), p.span);
                self.emit(Op::TestLen(items.len() as u16), p.span);
                let bad = self.emit(Op::JumpIfFalse(0), p.span);
                // On a mismatch: a clear error.
                let skip = self.emit(Op::Jump(0), p.span);
                self.patch(bad);
                let mk = self.str_const(&format!("expected a list of {} items here", items.len()));
                self.emit(Op::Fail(mk), p.span);
                self.patch(skip);
                // TestLen replaced the value with a bool that JumpIfFalse
                // took; the list is still in its hidden local.
                for (i, item) in items.iter().enumerate() {
                    self.emit(Op::GetLocal(src), item.span);
                    let ik = self.constant(Value::Int(i as i64));
                    self.emit(Op::Const(ik), item.span);
                    self.emit(Op::GetIndex, item.span);
                    self.bind_pattern(item, span)?;
                }
                if top {
                    // Hidden locals at the top level are dropped right away.
                    let f = self.cur();
                    if let Some(i) = f.locals.iter().position(|l| l.slot == src) {
                        f.locals.truncate(i);
                    }
                    self.emit(Op::Truncate(src), p.span);
                    self.set_height(src);
                }
                Ok(())
            }
            _ => Err(Error::new(p.span, "this pattern might not match, so it can't be used here").help("use `match` to check which shape a value has")),
        }
    }

    /// Test the value in local `slot` against a `match` pattern: jumps to
    /// one of `fails` if it doesn't match, binds names if it does.
    fn test_pattern(&mut self, p: &Pattern, slot: u16, fails: &mut Vec<usize>, bind: bool) -> R<()> {
        match &p.kind {
            PatKind::Wild => Ok(()),
            PatKind::Bind(name, mutable) => {
                if bind {
                    self.emit(Op::GetLocal(slot), p.span);
                    self.declare_local(name, *mutable);
                }
                Ok(())
            }
            PatKind::Lit(e) => {
                self.emit(Op::GetLocal(slot), p.span);
                self.expr(e)?;
                self.emit(Op::Eq, p.span);
                fails.push(self.emit(Op::JumpIfFalse(0), p.span));
                Ok(())
            }
            PatKind::Range(lo, hi, inclusive) => {
                let lv = lit_value(lo).ok_or_else(|| Error::new(lo.span, "a range pattern needs numbers"))?;
                let hv = lit_value(hi).ok_or_else(|| Error::new(hi.span, "a range pattern needs numbers"))?;
                let lk = self.constant(lv);
                let hk = self.constant(hv);
                self.emit(Op::GetLocal(slot), p.span);
                self.emit(Op::TestRange(lk, hk, *inclusive), p.span);
                fails.push(self.emit(Op::JumpIfFalse(0), p.span));
                Ok(())
            }
            PatKind::Variant(ty_name, variant, subs) => {
                let ty_name = if ty_name == "Self" { self.impl_type.clone().unwrap_or_default() } else { ty_name.clone() };
                let Some(ty) = self.types.get(&ty_name).cloned() else {
                    return Err(self.unknown_type(&ty_name, p.span));
                };
                let Some(idx) = ty.variants().iter().position(|(v, _)| **v == *variant) else {
                    return Err(self.unknown_variant(&ty, variant, p.span));
                };
                let arity = ty.variants()[idx].1;
                if arity != subs.len() {
                    return Err(Error::new(p.span, format!("`{ty_name}::{variant}` holds {arity} value{}, but the pattern has {}", plural(arity), subs.len())));
                }
                let tk = self.constant(Value::Type(ty));
                self.emit(Op::GetLocal(slot), p.span);
                self.emit(Op::TestVariant(tk, idx as u16), p.span);
                fails.push(self.emit(Op::JumpIfFalse(0), p.span));
                for (i, sub) in subs.iter().enumerate() {
                    if matches!(sub.kind, PatKind::Wild) {
                        continue;
                    }
                    self.emit(Op::GetLocal(slot), sub.span);
                    self.emit(Op::Payload(i as u16), sub.span);
                    let s = self.declare_local("", false);
                    self.test_pattern(sub, s, fails, bind)?;
                }
                Ok(())
            }
            PatKind::Tuple(items) => {
                self.emit(Op::GetLocal(slot), p.span);
                self.emit(Op::TestLen(items.len() as u16), p.span);
                fails.push(self.emit(Op::JumpIfFalse(0), p.span));
                for (i, item) in items.iter().enumerate() {
                    if matches!(item.kind, PatKind::Wild) {
                        continue;
                    }
                    self.emit(Op::GetLocal(slot), item.span);
                    let ik = self.constant(Value::Int(i as i64));
                    self.emit(Op::Const(ik), item.span);
                    self.emit(Op::GetIndex, item.span);
                    let s = self.declare_local("", false);
                    self.test_pattern(item, s, fails, bind)?;
                }
                Ok(())
            }
            PatKind::Or(alts) => {
                for a in alts {
                    if !pattern_names(a).is_empty() {
                        return Err(Error::new(a.span, "patterns joined with `|` can't take names").help("match them separately, or use a guard: `x if x == 1 || x == 2 =>`"));
                    }
                }
                let h = self.cur().height;
                let nlocals = self.cur().locals.len();
                let mut oks = Vec::new();
                for (i, a) in alts.iter().enumerate() {
                    let mut alt_fails = Vec::new();
                    self.test_pattern(a, slot, &mut alt_fails, false)?;
                    // Drop hidden locals the alternative made.
                    self.cur().locals.truncate(nlocals);
                    if self.cur().height != h {
                        self.emit(Op::Truncate(h), a.span);
                        self.set_height(h);
                    }
                    if i + 1 < alts.len() {
                        oks.push(self.emit(Op::Jump(0), a.span));
                        for f in alt_fails {
                            self.patch(f);
                        }
                        self.emit(Op::Truncate(h), a.span);
                        self.set_height(h);
                    } else {
                        fails.extend(alt_fails);
                    }
                }
                for o in oks {
                    self.patch(o);
                }
                Ok(())
            }
        }
    }

    fn unknown_variant(&self, ty: &TypeDef, variant: &str, span: Span) -> Error {
        let mut e = Error::new(span, format!("`{}` has no variant called `{variant}`", ty.name));
        if let Some(c) = closest(variant, ty.variants().iter().map(|(v, _)| &**v)) {
            e = e.help(format!("did you mean `{}::{c}`?", ty.name));
        } else {
            let all: Vec<String> = ty.variants().iter().map(|(v, _)| v.to_string()).collect();
            e = e.help(format!("its variants are {}", all.join(", ")));
        }
        e
    }

    // ---------------------------------------------------------- expressions

    /// Compile a block; leaves its value on the stack.
    fn block_value(&mut self, b: &Block) -> R<()> {
        self.begin_scope();
        for s in &b.stmts {
            self.stmt(s)?;
        }
        match &b.tail {
            Some(e) => self.expr(e)?,
            None => {
                self.emit(Op::None, b.span);
            }
        }
        self.end_scope_keep(b.span);
        Ok(())
    }

    fn stmt(&mut self, s: &Stmt) -> R<()> {
        match s {
            Stmt::Let { pattern, ty, value, span } => {
                self.expr(value)?;
                if let Some(t) = ty {
                    self.check_type_op(t, &pattern_label(pattern), value.span)?;
                }
                self.bind_pattern(pattern, *span)
            }
            Stmt::Expr(e) => {
                self.expr(e)?;
                self.emit(Op::Pop, e.span);
                Ok(())
            }
            Stmt::Item(Item::Use(u)) => Err(Error::new(u.span, "`use` goes at the top of the script")),
            Stmt::Item(Item::Class(c)) => Err(Error::new(c.span, "a `class` goes at the top of the script")),
            Stmt::Item(Item::Fn(f)) => {
                // A function inside a function: a local holding a closure
                // (declared first, so it can call itself).
                self.emit(Op::None, f.name_span);
                let slot = self.declare_local(&f.name, false);
                self.closure(f)?;
                self.emit(Op::SetLocal(slot), f.span);
                Ok(())
            }
            Stmt::Item(Item::Struct(StructDecl { span, .. }) | Item::Enum(EnumDecl { span, .. }) | Item::Impl(ImplDecl { span, .. })) => {
                Err(Error::new(*span, "types and `impl` blocks go at the top level of the script, not inside a function"))
            }
        }
    }

    fn closure(&mut self, f: &FnDecl) -> R<()> {
        let proto = self.function(f, None)?;
        let pk = {
            let protos = &mut self.cur().proto.protos;
            protos.push(proto);
            (protos.len() - 1) as u32
        };
        self.emit(Op::Closure(pk), f.span);
        Ok(())
    }

    fn expr(&mut self, e: &Expr) -> R<()> {
        let span = e.span;
        match &e.kind {
            ExprKind::Int(n) => {
                let k = self.constant(Value::Int(*n));
                self.emit(Op::Const(k), span);
            }
            ExprKind::Float(f) => {
                let k = self.constant(Value::Float(*f));
                self.emit(Op::Const(k), span);
            }
            ExprKind::Bool(true) => {
                self.emit(Op::True, span);
            }
            ExprKind::Bool(false) => {
                self.emit(Op::False, span);
            }
            ExprKind::None => {
                self.emit(Op::None, span);
            }
            ExprKind::Str(parts) => {
                if let [StrPart::Text(t)] = parts.as_slice() {
                    let k = self.str_const(t);
                    self.emit(Op::Const(k), span);
                } else {
                    for p in parts {
                        match p {
                            StrPart::Text(t) => {
                                let k = self.str_const(t);
                                self.emit(Op::Const(k), span);
                            }
                            StrPart::Expr(x) => {
                                self.expr(x)?;
                                self.emit(Op::ToStr, x.span);
                            }
                        }
                    }
                    self.emit(Op::Concat(parts.len() as u32), span);
                }
            }
            ExprKind::Name(n) => self.load_name(n, span)?,
            ExprKind::SelfValue => {
                // A host that runs a script for one object (an RM character
                // script) names that object `self` with a `__self` global.
                if self.fns.iter().all(|f| f.self_kind == SelfKind::None) && self.module.names.contains_key(SELF_GLOBAL) {
                    return self.load_name(SELF_GLOBAL, span);
                }
                if self.fns.iter().all(|f| f.self_kind == SelfKind::None) {
                    return Err(Error::new(span, "`self` only exists in methods").help("methods are functions in an `impl` block that take `&self` or `&mut self` first"));
                }
                self.load_name("self", span)?;
            }
            ExprKind::Path(ty, item, ispan) => self.path(ty, item, *ispan, span)?,
            ExprKind::List(items) => {
                for i in items {
                    self.expr(i)?;
                }
                self.emit(Op::List(items.len() as u32), span);
            }
            ExprKind::Map(entries) => {
                for (k, v) in entries {
                    self.expr(k)?;
                    self.expr(v)?;
                }
                self.emit(Op::Map(entries.len() as u32), span);
            }
            ExprKind::Unary(op, x) => {
                self.expr(x)?;
                self.emit(if *op == UnOp::Neg { Op::Neg } else { Op::Not }, span);
            }
            ExprKind::Binary(BinOp::And, a, b) => {
                self.expr(a)?;
                let j = self.emit(Op::JumpIfFalseKeep(0), a.span);
                self.emit(Op::Pop, span);
                self.expr(b)?;
                self.emit(Op::CheckBool, b.span);
                self.patch(j);
            }
            ExprKind::Binary(BinOp::Or, a, b) => {
                self.expr(a)?;
                let j = self.emit(Op::JumpIfTrueKeep(0), a.span);
                self.emit(Op::Pop, span);
                self.expr(b)?;
                self.emit(Op::CheckBool, b.span);
                self.patch(j);
            }
            ExprKind::Binary(op, a, b) => {
                self.expr(a)?;
                self.expr(b)?;
                let o = match op {
                    BinOp::Add => Op::Add,
                    BinOp::Sub => Op::Sub,
                    BinOp::Mul => Op::Mul,
                    BinOp::Div => Op::Div,
                    BinOp::Rem => Op::Rem,
                    BinOp::Eq => Op::Eq,
                    BinOp::Ne => Op::Ne,
                    BinOp::Lt => Op::Lt,
                    BinOp::Le => Op::Le,
                    BinOp::Gt => Op::Gt,
                    BinOp::Ge => Op::Ge,
                    BinOp::And | BinOp::Or => unreachable!(),
                };
                self.emit(o, span);
            }
            ExprKind::Range { start, end, inclusive } => {
                self.expr(start)?;
                self.expr(end)?;
                self.emit(Op::Range(*inclusive), span);
            }
            ExprKind::Call(callee, args) => self.call(callee, args, span)?,
            ExprKind::MethodCall(obj, name, nspan, args) if matches!(obj.kind, ExprKind::Super) => {
                self.super_op("__super_call", name, *nspan)?;
                for a in args {
                    self.expr(a)?;
                }
                self.emit(Op::List(args.len() as u32), span);
                self.emit(Op::Call(4), span);
            }
            ExprKind::Field(obj, name, nspan) if matches!(obj.kind, ExprKind::Super) => {
                self.super_op("__super_get", name, *nspan)?;
                self.emit(Op::Call(3), span);
            }
            ExprKind::Super => return Err(Error::new(span, "`super` is followed by `.` and a name")),
            ExprKind::MethodCall(obj, name, nspan, args) => {
                // `Type::...` style calls through a value aren't special.
                self.expr(obj)?;
                for a in args {
                    self.expr(a)?;
                }
                let k = self.str_const(name);
                if args.len() > 255 {
                    return Err(Error::new(span, "too many arguments"));
                }
                self.emit(Op::Method(k, args.len() as u8), *nspan);
            }
            ExprKind::Field(obj, name, nspan) => {
                self.expr(obj)?;
                let k = self.str_const(name);
                self.emit(Op::GetField(k), *nspan);
            }
            ExprKind::Index(obj, i) => {
                self.expr(obj)?;
                self.expr(i)?;
                self.emit(Op::GetIndex, span);
            }
            ExprKind::StructLit(name, nspan, fields) => self.struct_lit(name, *nspan, fields, span)?,
            ExprKind::Closure(f) => self.closure(f)?,
            ExprKind::Block(b) => self.block_value(b)?,
            ExprKind::If(cond, then, els) => {
                let h = self.cur().height;
                self.expr(cond)?;
                let j = self.emit(Op::JumpIfFalse(0), cond.span);
                self.block_value(then)?;
                let end = self.emit(Op::Jump(0), span);
                self.patch(j);
                self.set_height(h);
                match els {
                    Some(x) => self.expr(x)?,
                    None => {
                        self.emit(Op::None, span);
                    }
                }
                self.patch(end);
                self.set_height(h + 1);
            }
            ExprKind::While(cond, body) => {
                let h = self.cur().height;
                let start = self.here();
                self.cur().loops.push(LoopCtx { kind: LoopKind::While, height: h, cont_height: h, cont_target: start, breaks: Vec::new() });
                self.expr(cond)?;
                let exit = self.emit(Op::JumpIfFalse(0), cond.span);
                self.block_value(body)?;
                self.emit(Op::Pop, span);
                self.emit(Op::Jump(start as u32), span);
                self.patch(exit);
                let lp = self.cur().loops.pop().expect("loop");
                for b in lp.breaks {
                    self.patch(b);
                }
                self.set_height(h);
                self.emit(Op::None, span);
            }
            ExprKind::Loop(body) => {
                let h = self.cur().height;
                let start = self.here();
                self.cur().loops.push(LoopCtx { kind: LoopKind::Loop, height: h, cont_height: h, cont_target: start, breaks: Vec::new() });
                self.block_value(body)?;
                self.emit(Op::Pop, span);
                self.emit(Op::Jump(start as u32), span);
                let lp = self.cur().loops.pop().expect("loop");
                for b in lp.breaks {
                    self.patch(b);
                }
                self.set_height(h + 1);
            }
            ExprKind::For(pat, iter, body) => {
                let h = self.cur().height;
                self.begin_scope();
                self.expr(iter)?;
                self.emit(Op::IterInit, iter.span);
                let it = self.declare_local("", false);
                let start = self.here();
                self.cur().loops.push(LoopCtx { kind: LoopKind::For, height: h, cont_height: h + 1, cont_target: start, breaks: Vec::new() });
                let next = self.emit(Op::IterNext(it, 0), iter.span);
                self.begin_scope();
                self.bind_pattern(pat, pat.span)?;
                self.block_value(body)?;
                self.emit(Op::Pop, span);
                {
                    let f = self.cur();
                    let depth = f.depth;
                    f.depth -= 1;
                    if let Some(i) = f.locals.iter().position(|l| l.depth >= depth) {
                        f.locals.truncate(i);
                    }
                }
                self.emit(Op::Truncate(h + 1), span);
                self.emit(Op::Jump(start as u32), span);
                self.patch(next);
                let lp = self.cur().loops.pop().expect("loop");
                for b in lp.breaks {
                    self.patch(b);
                }
                {
                    let f = self.cur();
                    let depth = f.depth;
                    f.depth -= 1;
                    if let Some(i) = f.locals.iter().position(|l| l.depth >= depth) {
                        f.locals.truncate(i);
                    }
                }
                self.emit(Op::Truncate(h), span);
                self.set_height(h);
                self.emit(Op::None, span);
            }
            ExprKind::Match(scrutinee, arms) => self.match_expr(scrutinee, arms, span)?,
            ExprKind::Assign(op, target, value) => {
                self.assign(*op, target, value, span)?;
                self.emit(Op::None, span);
            }
            ExprKind::Break(value) => {
                let h0 = self.cur().height;
                let Some(lp) = self.cur().loops.last() else {
                    return Err(Error::new(span, "`break` only works inside a loop"));
                };
                let (kind, h) = (lp.kind, lp.height);
                match value {
                    Some(v) => {
                        if kind != LoopKind::Loop {
                            return Err(Error::new(v.span, "only `loop` can give back a value with `break`").help("use `break;` here, or set a variable before breaking"));
                        }
                        self.expr(v)?;
                        self.emit(Op::TruncateKeep(h), span);
                    }
                    None => {
                        self.emit(Op::Truncate(h), span);
                        if kind == LoopKind::Loop {
                            self.emit(Op::None, span);
                        }
                    }
                }
                let j = self.emit(Op::Jump(0), span);
                self.cur().loops.last_mut().expect("loop").breaks.push(j);
                // Unreachable from here; the expression still counts as one value.
                self.set_height(h0);
                self.emit(Op::None, span);
            }
            ExprKind::Continue => {
                let h0 = self.cur().height;
                let Some(lp) = self.cur().loops.last() else {
                    return Err(Error::new(span, "`continue` only works inside a loop"));
                };
                let (h, target) = (lp.cont_height, lp.cont_target);
                self.emit(Op::Truncate(h), span);
                self.emit(Op::Jump(target as u32), span);
                self.set_height(h0);
                self.emit(Op::None, span);
            }
            ExprKind::Return(value) => {
                let h0 = self.cur().height;
                if self.cur().top {
                    return Err(Error::new(span, "`return` only works inside a function"));
                }
                match value {
                    Some(v) => self.expr(v)?,
                    None => {
                        self.emit(Op::None, span);
                    }
                }
                if let Some(t) = self.cur().ret.clone() {
                    let what = format!("`{}`'s result", self.cur().proto.name);
                    self.check_type_op(&t, &what, span)?;
                }
                self.emit(Op::Return, span);
                self.set_height(h0);
                self.emit(Op::None, span);
            }
        }
        Ok(())
    }

    fn path(&mut self, ty_name: &str, item: &str, ispan: Span, span: Span) -> R<()> {
        let real = if ty_name == "Self" {
            match &self.impl_type {
                Some(t) => t.clone(),
                None => return Err(Error::new(span, "`Self` only works inside an `impl` block")),
            }
        } else {
            ty_name.to_owned()
        };
        if let Some(ty) = self.types.get(&real).cloned() {
            if let Some(idx) = ty.variants().iter().position(|(v, _)| **v == *item) {
                if ty.variants()[idx].1 > 0 {
                    return Err(Error::new(span, format!("`{real}::{item}` holds values")).help(format!("give them in brackets: `{real}::{item}(...)`")));
                }
                let k = self.constant(Value::Variant(Rc::new(VariantValue { ty, index: idx, payload: Vec::new() })));
                self.emit(Op::Const(k), span);
                return Ok(());
            }
            let has = self.methods.get(&real).is_some_and(|m| m.contains_key(item));
            if !has {
                let mut e = Error::new(ispan, format!("`{real}` has no function called `{item}`"));
                let mut names: Vec<&str> = self.methods.get(&real).map(|m| m.keys().map(|s| s.as_str()).collect()).unwrap_or_default();
                names.extend(ty.variants().iter().map(|(v, _)| &**v));
                if let Some(c) = closest(item, names) {
                    e = e.help(format!("did you mean `{real}::{c}`?"));
                } else if !ty.variants().is_empty() {
                    let all: Vec<String> = ty.variants().iter().map(|(v, _)| v.to_string()).collect();
                    e = e.help(format!("its variants are {}", all.join(", ")));
                } else {
                    e = e.help(format!("add it in `impl {real} {{ fn {item}(...) {{ ... }} }}`"));
                }
                return Err(e);
            }
            let tk = self.constant(Value::Type(ty));
            self.emit(Op::Const(tk), span);
            let k = self.str_const(item);
            self.emit(Op::GetStatic(k), ispan);
            return Ok(());
        }
        // A namespace from the engine (`math::sin`).
        if self.prelude.names.contains_key(ty_name) || self.module.names.contains_key(ty_name) {
            self.load_name(ty_name, span)?;
            let k = self.str_const(item);
            self.emit(Op::GetField(k), ispan);
            return Ok(());
        }
        Err(self.unknown_type(ty_name, span))
    }

    fn call(&mut self, callee: &Expr, args: &[Expr], span: Span) -> R<()> {
        if args.len() > 255 {
            return Err(Error::new(span, "too many arguments"));
        }
        // `Engine::method(...)`, `Class::new(...)`: a method call on that value.
        if let ExprKind::Path(ty_name, item, ispan) = &callee.kind {
            if self.is_value_namespace(ty_name) {
                self.load_name(ty_name, callee.span)?;
                for a in args {
                    self.expr(a)?;
                }
                let k = self.str_const(item);
                self.emit(Op::Method(k, args.len() as u8), *ispan);
                return Ok(());
            }
        }
        // `Enum::Variant(values)`
        if let ExprKind::Path(ty_name, item, _) = &callee.kind {
            let real = if ty_name == "Self" { self.impl_type.clone().unwrap_or_default() } else { ty_name.clone() };
            if let Some(ty) = self.types.get(&real).cloned() {
                if let Some(idx) = ty.variants().iter().position(|(v, _)| **v == *item) {
                    let arity = ty.variants()[idx].1;
                    if arity != args.len() {
                        return Err(Error::new(span, format!("`{real}::{item}` holds {arity} value{}, but {} {} given", plural(arity), args.len(), if args.len() == 1 { "was" } else { "were" })));
                    }
                    for a in args {
                        self.expr(a)?;
                    }
                    let tk = self.constant(Value::Type(ty));
                    self.emit(Op::Variant(tk, idx as u16, args.len() as u16), span);
                    return Ok(());
                }
                if let Some(&(takes_self, arity)) = self.methods.get(&real).and_then(|m| m.get(item)) {
                    let want = arity + takes_self as usize;
                    if want != args.len() {
                        return Err(arg_count_error(&format!("{real}::{item}"), want, args.len(), span));
                    }
                }
            }
        }
        if let ExprKind::Name(n) = &callee.kind {
            if let Some(ty) = self.types.get(n) {
                if matches!(ty.kind, TypeKind::Struct { .. }) {
                    let fields: Vec<String> = ty.fields().iter().map(|f| format!("{f}: ...")).collect();
                    return Err(Error::new(span, format!("`{n}` is a struct, not a function")).help(format!("make one with `{n} {{ {} }}`", fields.join(", "))));
                }
            }
            // A top-level function's argument count is known now.
            let local = self.fns.iter().any(|f| f.locals.iter().any(|l| l.name == *n));
            if !local {
                if let Some(&slot) = self.module.names.get(n) {
                    if let GlobalKind::Fn { arity } = self.module.kinds[slot as usize] {
                        if arity != args.len() {
                            return Err(arg_count_error(n, arity, args.len(), span));
                        }
                    }
                }
            }
        }
        self.expr(callee)?;
        for a in args {
            self.expr(a)?;
        }
        self.emit(Op::Call(args.len() as u8), span);
        Ok(())
    }

    fn struct_lit(&mut self, name: &str, nspan: Span, fields: &[(String, Span, Expr)], span: Span) -> R<()> {
        let real = if name == "Self" {
            match &self.impl_type {
                Some(t) => t.clone(),
                None => return Err(Error::new(nspan, "`Self` only works inside an `impl` block")),
            }
        } else {
            name.to_owned()
        };
        let Some(ty) = self.types.get(&real).cloned() else {
            return Err(self.unknown_type(name, nspan));
        };
        if !matches!(ty.kind, TypeKind::Struct { .. }) {
            return Err(Error::new(nspan, format!("`{real}` is an enum, not a struct")).help(format!("make one of its variants: `{real}::...`")));
        }
        let decl: Vec<Rc<str>> = ty.fields().to_vec();
        let mut given: HashMap<&str, &Expr> = HashMap::new();
        for (f, fspan, value) in fields {
            if !decl.iter().any(|d| **d == **f) {
                let mut e = Error::new(*fspan, format!("`{real}` has no field called `{f}`"));
                if let Some(c) = closest(f, decl.iter().map(|d| &**d)) {
                    e = e.help(format!("did you mean `{c}`?"));
                }
                return Err(e);
            }
            if given.insert(f.as_str(), value).is_some() {
                return Err(Error::new(*fspan, format!("`{f}` is given twice")));
            }
        }
        let missing: Vec<&str> = decl.iter().map(|d| &**d).filter(|d| !given.contains_key(d)).collect();
        if !missing.is_empty() {
            let list = missing.iter().map(|m| format!("`{m}`")).collect::<Vec<_>>().join(", ");
            return Err(Error::new(span, format!("missing field{} {list} for `{real}`", plural(missing.len()))).help(format!("every field needs a value: add {}", missing.iter().map(|m| format!("{m}: ...")).collect::<Vec<_>>().join(", "))));
        }
        for d in &decl {
            self.expr(given[&**d])?;
        }
        let tk = self.constant(Value::Type(ty));
        self.emit(Op::Struct(tk, decl.len() as u16), span);
        Ok(())
    }

    fn assign(&mut self, op: AssignOp, target: &Expr, value: &Expr, span: Span) -> R<()> {
        let arith = match op {
            AssignOp::Set => None,
            AssignOp::Add => Some(Op::Add),
            AssignOp::Sub => Some(Op::Sub),
            AssignOp::Mul => Some(Op::Mul),
            AssignOp::Div => Some(Op::Div),
            AssignOp::Rem => Some(Op::Rem),
        };
        match &target.kind {
            ExprKind::Name(n) => {
                if let Some(o) = arith {
                    self.load_name(n, target.span)?;
                    self.expr(value)?;
                    self.emit(o, span);
                } else {
                    self.expr(value)?;
                }
                self.store_name(n, target.span)
            }
            ExprKind::Field(obj, name, nspan) if matches!(obj.kind, ExprKind::Super) => {
                // `super.x = v` → `__super_set(self, "Class", "x", v)`.
                if let Some(o) = arith {
                    self.super_op("__super_set", name, *nspan)?;
                    self.super_op("__super_get", name, *nspan)?;
                    self.emit(Op::Call(3), span);
                    self.expr(value)?;
                    self.emit(o, span);
                } else {
                    self.super_op("__super_set", name, *nspan)?;
                    self.expr(value)?;
                }
                self.emit(Op::Call(4), span);
                self.emit(Op::Pop, span);
                Ok(())
            }
            ExprKind::Field(obj, name, nspan) => {
                if matches!(obj.kind, ExprKind::SelfValue) && self.cur().self_kind == SelfKind::Shared {
                    return Err(Error::new(target.span, format!("can't change `self.{name}`: this method takes `&self`")).help("change it to `&mut self` to let the method change fields"));
                }
                // A root that isn't `mut` may still change an engine
                // object's fields (checked when it runs).
                let engine_only = match self.check_assign_root(obj) {
                    Ok(()) => None,
                    Err(e) => match Self::assign_root_name(obj) {
                        Some(n) => Some(n.to_owned()),
                        None => return Err(e),
                    },
                };
                self.expr(obj)?;
                let k = self.str_const(name);
                if let Some(o) = arith {
                    self.emit(Op::Dup, *nspan);
                    self.emit(Op::GetField(k), *nspan);
                    self.expr(value)?;
                    self.emit(o, span);
                } else {
                    self.expr(value)?;
                }
                match engine_only {
                    Some(root) => {
                        let r = self.str_const(&root);
                        self.emit(Op::SetFieldEngine(k, r), *nspan);
                    }
                    None => {
                        self.emit(Op::SetField(k), *nspan);
                    }
                }
                Ok(())
            }
            ExprKind::Path(ty_name, item, ispan) if self.is_value_namespace(ty_name) => {
                // `Engine::field = v`: a static field.
                self.load_name(ty_name, target.span)?;
                let k = self.str_const(item);
                if let Some(o) = arith {
                    self.emit(Op::Dup, *ispan);
                    self.emit(Op::GetField(k), *ispan);
                    self.expr(value)?;
                    self.emit(o, span);
                } else {
                    self.expr(value)?;
                }
                self.emit(Op::SetField(k), *ispan);
                Ok(())
            }
            ExprKind::Index(obj, idx) => {
                if matches!(obj.kind, ExprKind::Field(ref o, ..) if matches!(o.kind, ExprKind::SelfValue)) && self.cur().self_kind == SelfKind::Shared {
                    return Err(Error::new(target.span, "can't change this: the method takes `&self`").help("change it to `&mut self` to let the method change fields"));
                }
                self.check_assign_root(obj)?;
                self.expr(obj)?;
                self.expr(idx)?;
                if let Some(o) = arith {
                    self.emit(Op::Dup2, span);
                    self.emit(Op::GetIndex, span);
                    self.expr(value)?;
                    self.emit(o, span);
                } else {
                    self.expr(value)?;
                }
                self.emit(Op::SetIndex, span);
                Ok(())
            }
            _ => Err(Error::new(target.span, "can't assign to this")),
        }
    }

    /// The variable an assignment target starts from (`a` in `a.b.c`).
    fn assign_root_name(obj: &Expr) -> Option<&str> {
        let mut root = obj;
        loop {
            match &root.kind {
                ExprKind::Field(o, ..) | ExprKind::Index(o, _) => root = o,
                ExprKind::Name(n) => return Some(n),
                _ => return None,
            }
        }
    }

    /// `a.b = 1` and `a[0] = 1` need `a` itself to be `mut` (as in Rust).
    fn check_assign_root(&mut self, obj: &Expr) -> R<()> {
        let mut root = obj;
        loop {
            match &root.kind {
                ExprKind::Field(o, ..) | ExprKind::Index(o, _) => root = o,
                _ => break,
            }
        }
        if let ExprKind::Name(n) = &root.kind {
            let level = self.fns.len() - 1;
            if let Some(i) = Self::resolve_local(&self.fns[level], n) {
                if !self.fns[level].locals[i].mutable {
                    return Err(Error::new(root.span, format!("`{n}` can't be changed: it wasn't declared with `mut`")).help(format!("declare it as `let mut {n} = ...` to change what's inside it")));
                }
            } else if let Some(&slot) = self.module.names.get(n) {
                if let GlobalKind::Let { mutable: false } = self.module.kinds[slot as usize] {
                    return Err(Error::new(root.span, format!("`{n}` can't be changed: it wasn't declared with `mut`")).help(format!("declare it as `let mut {n} = ...` to change what's inside it")));
                }
            }
        }
        Ok(())
    }

    fn match_expr(&mut self, scrutinee: &Expr, arms: &[MatchArm], span: Span) -> R<()> {
        let h = self.cur().height;
        self.begin_scope();
        self.expr(scrutinee)?;
        let s = self.declare_local("", false);
        let mut ends = Vec::new();
        let mut catch_all = false;
        for arm in arms {
            let nlocals = self.cur().locals.len();
            self.begin_scope();
            let mut fails = Vec::new();
            self.test_pattern(&arm.pattern, s, &mut fails, true)?;
            if let Some(g) = &arm.guard {
                self.expr(g)?;
                fails.push(self.emit(Op::JumpIfFalse(0), g.span));
            }
            self.expr(&arm.body)?;
            // Drop the arm's names, keep its value, and leave the match.
            self.emit(Op::TruncateKeep(h), arm.span);
            ends.push(self.emit(Op::Jump(0), arm.span));
            for f in fails {
                self.patch(f);
            }
            self.cur().depth -= 1;
            self.cur().locals.truncate(nlocals);
            self.emit(Op::Truncate(h + 1), arm.span);
            self.set_height(h + 1);
            if arm.guard.is_none() && matches!(arm.pattern.kind, PatKind::Wild | PatKind::Bind(..)) {
                catch_all = true;
            }
        }
        // Nothing matched.
        let _ = catch_all;
        let mk = self.str_const("no arm of this `match` fits the value");
        self.emit(Op::Fail(mk), scrutinee.span);
        for e in ends {
            self.patch(e);
        }
        {
            let f = self.cur();
            let depth = f.depth;
            f.depth -= 1;
            if let Some(i) = f.locals.iter().position(|l| l.depth >= depth) {
                f.locals.truncate(i);
            }
        }
        self.set_height(h + 1);
        let _ = span;
        Ok(())
    }
}

fn arg_count_error(name: &str, want: usize, got: usize, span: Span) -> Error {
    Error::new(span, format!("`{name}` takes {want} argument{}, but {got} {} given", plural(want), if got == 1 { "was" } else { "were" }))
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

fn lit_value(e: &Expr) -> Option<Value> {
    match e.kind {
        ExprKind::Int(n) => Some(Value::Int(n)),
        ExprKind::Float(f) => Some(Value::Float(f)),
        _ => None,
    }
}

/// The names a pattern binds, with whether each is `mut`.
fn pattern_names(p: &Pattern) -> Vec<(String, bool, Span)> {
    let mut out = Vec::new();
    fn walk(p: &Pattern, out: &mut Vec<(String, bool, Span)>) {
        match &p.kind {
            PatKind::Bind(n, m) => out.push((n.clone(), *m, p.span)),
            PatKind::Tuple(items) | PatKind::Variant(_, _, items) | PatKind::Or(items) => items.iter().for_each(|i| walk(i, out)),
            _ => {}
        }
    }
    walk(p, &mut out);
    out
}

fn pattern_label(p: &Pattern) -> String {
    match &p.kind {
        PatKind::Bind(n, _) => format!("`{n}`"),
        _ => "this value".into(),
    }
}
