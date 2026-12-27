//! The bytecode and the machine that runs it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::builtins;
use crate::compiler::{Compiler, ModuleData, Prelude};
use crate::error::{line_col, Error, Span, TraceFrame};
use crate::value::{Instance, MapKey, TypeDef, Value, VariantValue};

/// One instruction. Operands index the function's constants, the stack
/// frame's slots or the script's globals.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Const(u32),
    None,
    True,
    False,
    Pop,
    Dup,
    Dup2,
    GetLocal(u16),
    SetLocal(u16),
    GetUp(u16),
    SetUp(u16),
    GetGlobal(u32),
    SetGlobal(u32),
    GetBuiltin(u32),
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,
    Not,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Jump(u32),
    /// Pops the condition.
    JumpIfFalse(u32),
    /// Keep the condition on the stack (for `&&` and `||`).
    JumpIfFalseKeep(u32),
    JumpIfTrueKeep(u32),
    CheckBool,
    Call(u8),
    /// A method call: the method's name (a constant) and the argument count.
    Method(u32, u8),
    GetField(u32),
    SetField(u32),
    /// `a.b = v` where `a` isn't `mut`: allowed only on engine objects
    /// (`Host`/`Foreign`), whose fields are the engine's; the second const is
    /// `a`'s name for the error.
    SetFieldEngine(u32, u32),
    /// `Type::function`.
    GetStatic(u32),
    GetIndex,
    SetIndex,
    List(u32),
    Map(u32),
    Range(bool),
    /// A struct of the type in constant `.0`, from `.1` values in field order.
    Struct(u32, u16),
    Variant(u32, u16, u16),
    Closure(u32),
    /// Drop the stack down to a slot (closing captured variables).
    Truncate(u16),
    /// Like `Truncate`, keeping the value on top.
    TruncateKeep(u16),
    Return,
    IterInit,
    /// Next item of the iterator in a slot, or jump when it's done.
    IterNext(u16, u32),
    Concat(u32),
    ToStr,
    /// Check the top of the stack's type: type name, what it is (constants).
    CheckType(u32, u32),
    CheckLocal(u16, u32, u32),
    TestVariant(u32, u16),
    Payload(u16),
    TestLen(u16),
    TestRange(u32, u32, bool),
    Fail(u32),
}

/// A compiled function.
#[derive(Default)]
pub struct Proto {
    pub name: Rc<str>,
    pub arity: usize,
    pub param_names: Vec<Rc<str>>,
    pub code: Vec<Op>,
    pub spans: Vec<Span>,
    pub consts: Vec<Value>,
    pub protos: Vec<Rc<Proto>>,
    /// Captures: from the enclosing function's local slot (true) or its
    /// own captures (false), and the index.
    pub upvals: Vec<(bool, u16)>,
    pub module: usize,
    /// Takes `self` first.
    pub self_method: bool,
}

pub enum Upval {
    Open(usize),
    Closed(Value),
}

pub struct Closure {
    pub proto: Rc<Proto>,
    pub upvals: Vec<Rc<RefCell<Upval>>>,
}

pub type NativeFn = dyn Fn(&mut Ctx, &[Value]) -> Result<Value, Error>;

/// A function written in Rust.
pub struct Native {
    pub name: Rc<str>,
    pub f: Box<NativeFn>,
}

/// The engine side of a script: reads, changes and calls engine objects.
pub trait Host {
    /// `obj.field`, for a [`Value::Host`] or [`Value::Foreign`].
    fn get(&mut self, vm: &mut Vm, obj: &Value, field: &str) -> Result<Value, Error>;
    fn set(&mut self, vm: &mut Vm, obj: &Value, field: &str, value: Value) -> Result<(), Error>;
    fn call(&mut self, vm: &mut Vm, obj: &Value, method: &str, args: &[Value]) -> Result<Value, Error>;
    /// The value of `use a::b::Name;` (`path` is `a.b.Name`), when a script loads.
    fn global(&mut self, _vm: &mut Vm, _name: &str, _path: &str) -> Result<Option<Value>, Error> {
        Ok(None)
    }
    /// `obj[i]`.
    fn index(&mut self, _vm: &mut Vm, _obj: &Value, _i: &Value) -> Result<Value, Error> {
        Err(Error::msg("this object can't be indexed with `[...]`"))
    }
    /// `obj[i] = v`.
    fn set_index(&mut self, _vm: &mut Vm, _obj: &Value, _i: &Value, _v: Value) -> Result<(), Error> {
        Err(Error::msg("this object can't be indexed with `[...]`"))
    }
    /// The items of `for x in obj`.
    fn iter(&mut self, _vm: &mut Vm, _obj: &Value) -> Result<Vec<Value>, Error> {
        Err(Error::msg("can't loop over this object"))
    }
    /// `obj(args)`: calling an engine function.
    fn call_self(&mut self, _vm: &mut Vm, _obj: &Value, _args: &[Value]) -> Result<Value, Error> {
        Err(Error::msg("can't call this object like a function"))
    }
    /// `x.field` on a Mixtape value (a string, a list) that has no such
    /// field: an engine can answer with its own meaning (`list.length`).
    fn fallback_get(&mut self, _vm: &mut Vm, _obj: &Value, _field: &str) -> Result<Option<Value>, Error> {
        Ok(None)
    }
    /// `x.method(args)` on a Mixtape value without that method.
    fn fallback_call(&mut self, _vm: &mut Vm, _obj: &Value, _method: &str, _args: &[Value]) -> Result<Option<Value>, Error> {
        Ok(None)
    }
    /// `a op b` (`+`, `<`, ...) when one side is an engine value Mixtape can't work with.
    fn arith(&mut self, _vm: &mut Vm, _op: &str, _a: &Value, _b: &Value) -> Result<Option<Value>, Error> {
        Ok(None)
    }
    /// A built-in the engine provides (`__super_call`, `is_a`, ...): `None` if it has no such thing.
    fn engine(&mut self, _vm: &mut Vm, _name: &str, _args: &[Value]) -> Result<Option<Value>, Error> {
        Ok(None)
    }
}

/// A host with no engine objects (for tools and tests).
pub struct NoHost;

impl Host for NoHost {
    fn get(&mut self, _: &mut Vm, _: &Value, field: &str) -> Result<Value, Error> {
        Err(Error::msg(format!("this object has no field `{field}`")))
    }
    fn set(&mut self, _: &mut Vm, _: &Value, field: &str, _: Value) -> Result<(), Error> {
        Err(Error::msg(format!("this object has no field `{field}`")))
    }
    fn call(&mut self, _: &mut Vm, _: &Value, method: &str, _: &[Value]) -> Result<Value, Error> {
        Err(Error::msg(format!("this object has no method `{method}`")))
    }
}

/// What a Rust function gets: the machine (to call script functions back)
/// and the host.
pub struct Ctx<'a> {
    pub vm: &'a mut Vm,
    pub host: &'a mut dyn Host,
}

impl Ctx<'_> {
    pub fn call(&mut self, f: &Value, args: &[Value]) -> Result<Value, Error> {
        self.vm.call_value(self.host, f, args)
    }

    pub fn print(&mut self, s: &str) {
        (self.vm.print)(s);
    }
}

/// A loaded script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScriptId(pub usize);

struct Frame {
    closure: Rc<Closure>,
    ip: usize,
    base: usize,
}

const MAX_FRAMES: usize = 2000;

/// The Mixtape machine: loaded scripts, the built-in names and the stack.
pub struct Vm {
    stack: Vec<Value>,
    frames: Vec<Frame>,
    open: Vec<Rc<RefCell<Upval>>>,
    modules: Vec<ModuleData>,
    prelude_names: HashMap<String, u32>,
    prelude: Vec<Value>,
    print: Box<dyn FnMut(&str)>,
    /// Steps a call may take before it's stopped (a loop that never ends).
    pub step_limit: Option<u64>,
    steps: u64,
}

impl Default for Vm {
    fn default() -> Self {
        Self::new()
    }
}

impl Vm {
    /// The files (module names) of the functions running now, innermost first.
    pub fn running_files(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for f in self.frames.iter().rev() {
            if let Some(m) = self.modules.get(f.closure.proto.module) {
                if out.last() != Some(&m.name) {
                    out.push(m.name.clone());
                }
            }
        }
        out
    }

    pub fn new() -> Self {
        let mut vm = Vm {
            stack: Vec::with_capacity(256),
            frames: Vec::new(),
            open: Vec::new(),
            modules: Vec::new(),
            prelude_names: HashMap::new(),
            prelude: Vec::new(),
            print: Box::new(|s| println!("{s}")),
            step_limit: None,
            steps: 0,
        };
        builtins::install(&mut vm);
        vm
    }

    /// Where `print` goes (stdout by default).
    pub fn set_print(&mut self, f: impl FnMut(&str) + 'static) {
        self.print = Box::new(f);
    }

    /// Add a built-in function every script can call.
    pub fn register_fn(&mut self, name: &str, f: impl Fn(&mut Ctx, &[Value]) -> Result<Value, Error> + 'static) {
        let v = Value::Native(Rc::new(Native { name: name.into(), f: Box::new(f) }));
        self.set_builtin(name, v);
    }

    /// Add (or replace) a built-in value every script can read: an engine
    /// object, a constant, or a map of functions used as a namespace.
    pub fn set_builtin(&mut self, name: &str, v: Value) {
        match self.prelude_names.get(name) {
            Some(&i) => self.prelude[i as usize] = v,
            None => {
                self.prelude_names.insert(name.to_owned(), self.prelude.len() as u32);
                self.prelude.push(v);
            }
        }
    }

    pub fn builtin(&self, name: &str) -> Option<&Value> {
        self.prelude_names.get(name).map(|&i| &self.prelude[i as usize])
    }

    /// A native function as a value (for namespaces).
    pub fn native(name: &str, f: impl Fn(&mut Ctx, &[Value]) -> Result<Value, Error> + 'static) -> Value {
        Value::Native(Rc::new(Native { name: name.into(), f: Box::new(f) }))
    }

    /// Compile a script and run its top level.
    pub fn load(&mut self, host: &mut dyn Host, name: &str, src: &str) -> Result<ScriptId, Error> {
        let id = self.compile(name, src)?;
        // `use` names, from the host.
        let uses = self.modules[id.0].uses.clone();
        for (slot, uname, path) in uses {
            let v = host.global(self, &uname, &path).map_err(|e| e.in_file(name, &Rc::from(src)))?;
            match v {
                Some(v) => self.modules[id.0].values[slot as usize] = v,
                None => {
                    return Err(Error::msg(format!("`use {}`: the engine has nothing called `{uname}`", path.replace('.', "::"))).help("check the name and the path").in_file(name, &Rc::from(src)));
                }
            }
        }
        let init = self.modules[id.0].init.take();
        if let Some(proto) = init {
            let f = Value::Func(Rc::new(Closure { proto, upvals: Vec::new() }));
            self.steps = 0;
            self.call_value(host, &f, &[])?;
        }
        Ok(id)
    }

    /// Compile a script without running anything (to check it).
    pub fn compile(&mut self, name: &str, src: &str) -> Result<ScriptId, Error> {
        let src: Rc<str> = src.into();
        let module = crate::parser::parse_module(&src).map_err(|e| e.in_file(name, &src))?;
        let id = self.modules.len();
        let mut data = ModuleData { name: name.to_owned(), src: src.clone(), ..ModuleData::default() };
        // `//! haxe-conditions` near the top: conditions work as in Haxe.
        data.loose = src.lines().take(8).any(|l| l.trim() == "//! haxe-conditions");
        // `//! loose-conditions`: as in Lua, where 0 and "" are true too. What's
        // done to a missing object (`none`) is skipped, as Psych Engine does.
        data.strict_none = src.lines().take(8).any(|l| l.trim() == "//! loose-conditions");
        data.loose |= data.strict_none;
        let init = Compiler::new(&mut data, id, Prelude { names: &self.prelude_names }).compile_module(&module).map_err(|e| e.in_file(name, &src))?;
        data.init = Some(init);
        self.modules.push(data);
        Ok(ScriptId(id))
    }

    /// Set one of a script's top-level values (a class the engine registered).
    pub fn set_global(&mut self, script: ScriptId, name: &str, v: Value) -> bool {
        let Some(m) = self.modules.get_mut(script.0) else { return false };
        match m.names.get(name) {
            Some(&i) => {
                m.values[i as usize] = v;
                true
            }
            None => false,
        }
    }

    /// The classes a script declares.
    pub fn classes(&self, script: ScriptId) -> &[crate::compiler::ClassInfo] {
        self.modules.get(script.0).map(|m| m.classes.as_slice()).unwrap_or(&[])
    }

    /// The parameters a function value takes (not counting `self`), if it's a script function.
    pub fn arity_of(f: &Value) -> Option<usize> {
        match f {
            Value::Func(c) => Some(c.proto.arity),
            _ => None,
        }
    }

    /// A script's `on`/`after` blocks, in the order they're written:
    /// (phase, event, function).
    pub fn handlers(&self, script: ScriptId) -> Vec<(String, String, Value)> {
        let Some(m) = self.modules.get(script.0) else { return Vec::new() };
        let mut out: Vec<(usize, String, String, Value)> = m
            .names
            .iter()
            .filter_map(|(name, &i)| {
                let (phase, event, n) = crate::parser::parse_handler_name(name)?;
                Some((n, phase.to_owned(), event.to_owned(), m.values[i as usize].clone()))
            })
            .collect();
        out.sort_by_key(|h| h.0);
        out.into_iter().map(|(_, p, e, f)| (p, e, f)).collect()
    }

    /// Does the script have a top-level function with this name?
    pub fn has_fn(&self, script: ScriptId, name: &str) -> bool {
        matches!(self.global(script, name), Some(Value::Func(_)))
    }

    /// A script's top-level value.
    pub fn global(&self, script: ScriptId, name: &str) -> Option<&Value> {
        let m = self.modules.get(script.0)?;
        m.names.get(name).map(|&i| &m.values[i as usize])
    }

    /// Call a script's top-level function; `Ok(None)` if it has none by
    /// that name (hooks a script doesn't use are simply skipped).
    pub fn call(&mut self, host: &mut dyn Host, script: ScriptId, name: &str, args: &[Value]) -> Result<Option<Value>, Error> {
        let Some(f) = self.global(script, name).cloned() else { return Ok(None) };
        if !matches!(f, Value::Func(_)) {
            return Ok(None);
        }
        if self.frames.is_empty() {
            self.steps = 0;
        }
        self.call_value(host, &f, args).map(Some)
    }

    /// Call any function value.
    pub fn call_value(&mut self, host: &mut dyn Host, f: &Value, args: &[Value]) -> Result<Value, Error> {
        let stack_len = self.stack.len();
        let stop = self.frames.len();
        self.stack.push(f.clone());
        self.stack.extend(args.iter().cloned());
        let r = match self.call_at(host, args.len()) {
            Ok(true) => self.run(host, stop),
            Ok(false) => Ok(self.stack.pop().unwrap_or_default()),
            Err(e) => Err(self.locate(e, stop)),
        };
        if r.is_err() {
            self.frames.truncate(stop);
            self.close_upvals(stack_len);
            self.stack.truncate(stack_len);
        }
        r
    }

    // ------------------------------------------------------------ internals

    /// Call the value under `argc` arguments: a script function gets a new
    /// frame (true); a Rust one runs now and leaves its result (false).
    fn call_at(&mut self, host: &mut dyn Host, argc: usize) -> Result<bool, Error> {
        let at = self.stack.len() - argc - 1;
        let callee = self.stack[at].clone();
        match callee {
            Value::Func(c) => {
                if c.proto.arity != argc {
                    return Err(arg_error(&c.proto, argc));
                }
                if self.frames.len() >= MAX_FRAMES {
                    return Err(Error::msg("too many calls inside calls").help("a function may be calling itself forever"));
                }
                self.tick()?;
                self.frames.push(Frame { closure: c, ip: 0, base: at + 1 });
                Ok(true)
            }
            Value::Native(n) => {
                let args: Vec<Value> = self.stack.drain(at + 1..).collect();
                self.stack.pop();
                let mut ctx = Ctx { vm: self, host };
                let r = (n.f)(&mut ctx, &args)?;
                self.stack.push(r);
                Ok(false)
            }
            Value::Type(t) => Err(Error::msg(format!("`{}` is a type, not a function", t.name)).help(match t.fields().is_empty() {
                true => format!("use one of its functions: `{}::...`", t.name),
                false => format!("make one with `{} {{ ... }}`", t.name),
            })),
            Value::Host(_) | Value::Foreign(_) => {
                let args: Vec<Value> = self.stack.drain(at + 1..).collect();
                self.stack.pop();
                let r = host.call_self(self, &callee, &args)?;
                self.stack.push(r);
                Ok(false)
            }
            other => Err(Error::msg(format!("can't call a {} like a function", other.type_name()))),
        }
    }

    fn tick(&mut self) -> Result<(), Error> {
        if let Some(limit) = self.step_limit {
            self.steps += 1;
            if self.steps > limit {
                return Err(Error::msg(format!("this script ran too long (over {limit} steps)")).help("is there a loop that never ends?"));
            }
        }
        Ok(())
    }

    fn capture(&mut self, slot: usize) -> Rc<RefCell<Upval>> {
        for u in self.open.iter().rev() {
            if matches!(*u.borrow(), Upval::Open(s) if s == slot) {
                return u.clone();
            }
        }
        let u = Rc::new(RefCell::new(Upval::Open(slot)));
        self.open.push(u.clone());
        u
    }

    fn close_upvals(&mut self, from: usize) {
        if self.open.is_empty() {
            return;
        }
        let stack = &self.stack;
        self.open.retain(|u| {
            let s = match *u.borrow() {
                Upval::Open(s) => s,
                Upval::Closed(_) => return false,
            };
            if s >= from {
                let v = stack.get(s).cloned().unwrap_or_default();
                *u.borrow_mut() = Upval::Closed(v);
                false
            } else {
                true
            }
        });
    }

    /// Give an error its place in the script and the calls that led there.
    fn locate(&self, mut e: Error, stop: usize) -> Error {
        for (n, f) in self.frames[stop.min(self.frames.len())..].iter().rev().enumerate() {
            let p = &f.closure.proto;
            let span = p.spans.get(f.ip.saturating_sub(1)).copied().unwrap_or_default();
            let m = &self.modules[p.module];
            if n == 0 && e.file.is_none() {
                e.span = span;
                e.file = Some((m.name.clone(), m.src.clone()));
                e.runtime = true;
            }
            let (line, col) = line_col(&m.src, span.start as usize);
            e.trace.push(TraceFrame { function: p.name.to_string(), file: m.name.clone(), line, col });
        }
        e
    }

    fn pop(&mut self) -> Value {
        self.stack.pop().unwrap_or_default()
    }

    fn run(&mut self, host: &mut dyn Host, stop: usize) -> Result<Value, Error> {
        match self.run_inner(host, stop) {
            Ok(v) => Ok(v),
            Err(e) => Err(self.locate(e, stop)),
        }
    }

    fn run_inner(&mut self, host: &mut dyn Host, stop: usize) -> Result<Value, Error> {
        'frames: loop {
            let fi = self.frames.len() - 1;
            let closure = self.frames[fi].closure.clone();
            let proto = closure.proto.clone();
            let base = self.frames[fi].base;
            let module = proto.module;
            let loose = self.modules[module].loose;
            let strict_none = self.modules[module].strict_none;
            loop {
                let ip = self.frames[fi].ip;
                self.frames[fi].ip = ip + 1;
                match proto.code[ip] {
                    Op::Const(k) => self.stack.push(proto.consts[k as usize].clone()),
                    Op::None => self.stack.push(Value::None),
                    Op::True => self.stack.push(Value::Bool(true)),
                    Op::False => self.stack.push(Value::Bool(false)),
                    Op::Pop => {
                        self.stack.pop();
                    }
                    Op::Dup => {
                        let v = self.stack[self.stack.len() - 1].clone();
                        self.stack.push(v);
                    }
                    Op::Dup2 => {
                        let n = self.stack.len();
                        let (a, b) = (self.stack[n - 2].clone(), self.stack[n - 1].clone());
                        self.stack.push(a);
                        self.stack.push(b);
                    }
                    Op::GetLocal(s) => {
                        let v = self.stack[base + s as usize].clone();
                        self.stack.push(v);
                    }
                    Op::SetLocal(s) => {
                        let v = self.pop();
                        self.stack[base + s as usize] = v;
                    }
                    Op::GetUp(i) => {
                        let v = match &*closure.upvals[i as usize].borrow() {
                            Upval::Open(s) => self.stack[*s].clone(),
                            Upval::Closed(v) => v.clone(),
                        };
                        self.stack.push(v);
                    }
                    Op::SetUp(i) => {
                        let v = self.pop();
                        let mut u = closure.upvals[i as usize].borrow_mut();
                        match &mut *u {
                            Upval::Open(s) => self.stack[*s] = v,
                            Upval::Closed(c) => *c = v,
                        }
                    }
                    Op::GetGlobal(g) => {
                        let v = self.modules[module].values[g as usize].clone();
                        self.stack.push(v);
                    }
                    Op::SetGlobal(g) => {
                        let v = self.pop();
                        self.modules[module].values[g as usize] = v;
                    }
                    Op::GetBuiltin(g) => self.stack.push(self.prelude[g as usize].clone()),
                    Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                        let b = self.pop();
                        let a = self.pop();
                        // Haxe-style scripts: a Bool in arithmetic counts as 0 / 1
                        // (HScript's `(h - 60) * !down`), but `+` with a string writes it out.
                        let (a, b) = if loose && !matches!(a, Value::Str(_)) && !matches!(b, Value::Str(_)) {
                            let num = |v: Value| match v {
                                Value::Bool(x) => Value::Int(x as i64),
                                v => v,
                            };
                            (num(a), num(b))
                        } else {
                            (a, b)
                        };
                        let r = match builtins::binary(proto.code[ip], &a, &b) {
                            Ok(r) => r,
                            // Haxe's dynamic `+` of a number and something else (an array, an
                            // object) writes both out, as HScript does, instead of failing.
                            Err(_) if loose && proto.code[ip] == Op::Add && !a.is_none() && !b.is_none() && !matches!(a, Value::Foreign(_)) && !matches!(b, Value::Foreign(_)) => Value::Str(format!("{a}{b}").into()),
                            // An engine value: the engine knows what it means.
                            // (In a Haxe-style script, `none` too: Haxe reads null as 0.)
                            Err(e) if matches!(a, Value::Foreign(_)) || matches!(b, Value::Foreign(_)) || (loose && (a.is_none() || b.is_none())) => match host.arith(self, builtins::op_symbol(proto.code[ip]), &a, &b)? {
                                Some(v) => v,
                                None => return Err(e),
                            },
                            Err(e) => return Err(e),
                        };
                        self.stack.push(r);
                    }
                    Op::Eq => {
                        let b = self.pop();
                        let a = self.pop();
                        self.stack.push(Value::Bool(a.equals(&b)));
                    }
                    Op::Ne => {
                        let b = self.pop();
                        let a = self.pop();
                        self.stack.push(Value::Bool(!a.equals(&b)));
                    }
                    Op::Neg => {
                        let v = self.pop();
                        self.stack.push(match v {
                            Value::Int(i) => Value::Int(i.checked_neg().ok_or_else(|| Error::msg("this number is too big"))?),
                            Value::Float(f) => Value::Float(-f),
                            other => return Err(Error::msg(format!("can't make a {} negative", other.type_name()))),
                        });
                    }
                    Op::Not => {
                        let v = self.pop();
                        match v {
                            Value::Bool(b) => self.stack.push(Value::Bool(!b)),
                            other if loose => self.stack.push(Value::Bool(!truth(strict_none, &other))),
                            other => return Err(Error::msg(format!("`!` needs true or false, but this is a {}", other.type_name())).help("compare it first, like `!(x == 0)` or `x != 0`")),
                        }
                    }
                    Op::Jump(t) => {
                        if (t as usize) <= ip {
                            self.tick()?;
                        }
                        self.frames[fi].ip = t as usize;
                    }
                    Op::JumpIfFalse(t) => {
                        let v = self.pop();
                        if !test(loose, strict_none, &v)? {
                            self.frames[fi].ip = t as usize;
                        }
                    }
                    Op::JumpIfFalseKeep(t) => {
                        if !test(loose, strict_none, &self.stack[self.stack.len() - 1])? {
                            self.frames[fi].ip = t as usize;
                        }
                    }
                    Op::JumpIfTrueKeep(t) => {
                        if test(loose, strict_none, &self.stack[self.stack.len() - 1])? {
                            self.frames[fi].ip = t as usize;
                        }
                    }
                    Op::CheckBool => {
                        test(loose, strict_none, &self.stack[self.stack.len() - 1])?;
                    }
                    Op::Call(n) => {
                        if self.call_at(host, n as usize)? {
                            continue 'frames;
                        }
                    }
                    Op::Method(k, n) => {
                        let name = proto.consts[k as usize].clone();
                        let name = name.as_str().unwrap_or("");
                        let at = self.stack.len() - 1 - n as usize;
                        if strict_none && matches!(self.stack[at], Value::None) {
                            self.stack.truncate(at);
                            self.stack.push(Value::None);
                            continue;
                        }
                        if self.method(host, name, n as usize)? {
                            continue 'frames;
                        }
                    }
                    Op::GetField(k) => {
                        let obj = self.pop();
                        let name = proto.consts[k as usize].as_str().unwrap_or("");
                        let v = if strict_none && matches!(obj, Value::None) { Value::None } else { self.get_field(host, &obj, name)? };
                        self.stack.push(v);
                    }
                    Op::SetField(k) => {
                        let v = self.pop();
                        let obj = self.pop();
                        let name = proto.consts[k as usize].as_str().unwrap_or("");
                        if !(strict_none && matches!(obj, Value::None)) {
                            self.set_field(host, &obj, name, v)?;
                        }
                    }
                    Op::SetFieldEngine(k, root) => {
                        let v = self.pop();
                        let obj = self.pop();
                        let name = proto.consts[k as usize].as_str().unwrap_or("");
                        if strict_none && matches!(obj, Value::None) {
                            continue;
                        }
                        if !matches!(obj, Value::Host(_) | Value::Foreign(_)) {
                            let root = proto.consts[root as usize].as_str().unwrap_or("");
                            return Err(Error::msg(format!("`{root}` can't be changed: it wasn't declared with `mut`"))
                                .help(format!("declare it as `let mut {root} = ...` to change what's inside it (engine objects like sprites don't need `mut`)")));
                        }
                        self.set_field(host, &obj, name, v)?;
                    }
                    Op::GetStatic(k) => {
                        let ty = self.pop();
                        let name = proto.consts[k as usize].as_str().unwrap_or("");
                        let Value::Type(t) = ty else { return Err(Error::msg("expected a type")) };
                        let f = t.methods.borrow().get(name).cloned();
                        match f {
                            Some(f) => self.stack.push(f),
                            None => return Err(Error::msg(format!("`{}` has no function called `{name}`", t.name))),
                        }
                    }
                    Op::GetIndex => {
                        let i = self.pop();
                        let obj = self.pop();
                        let v = match obj {
                            Value::Host(_) | Value::Foreign(_) => host.index(self, &obj, &i)?,
                            _ => builtins::index(&obj, &i)?,
                        };
                        self.stack.push(v);
                    }
                    Op::SetIndex => {
                        let v = self.pop();
                        let i = self.pop();
                        let obj = self.pop();
                        match obj {
                            Value::Host(_) | Value::Foreign(_) => host.set_index(self, &obj, &i, v)?,
                            _ => builtins::set_index(&obj, &i, v)?,
                        }
                    }
                    Op::List(n) => {
                        let items = self.stack.split_off(self.stack.len() - n as usize);
                        self.stack.push(Value::list(items));
                    }
                    Op::Map(n) => {
                        let items = self.stack.split_off(self.stack.len() - 2 * n as usize);
                        let mut m = crate::value::Map::default();
                        for pair in items.chunks(2) {
                            m.insert(MapKey::from_value(&pair[0]).map_err(Error::msg)?, pair[1].clone());
                        }
                        self.stack.push(Value::map(m));
                    }
                    Op::Range(inclusive) => {
                        let b = self.pop();
                        let a = self.pop();
                        let (Value::Int(a), Value::Int(b)) = (&a, &b) else {
                            return Err(Error::msg(format!("a range needs whole numbers, not {} and {}", a.type_name(), b.type_name())).help("convert with `.to_int()`"));
                        };
                        self.stack.push(Value::Range(*a, if inclusive { b.saturating_add(1) } else { *b }));
                    }
                    Op::Struct(tk, n) => {
                        let Value::Type(ty) = &proto.consts[tk as usize] else { unreachable!() };
                        let fields = self.stack.split_off(self.stack.len() - n as usize);
                        self.stack.push(Value::Struct(Rc::new(Instance { ty: ty.clone(), fields: RefCell::new(fields) })));
                    }
                    Op::Variant(tk, idx, n) => {
                        let Value::Type(ty) = &proto.consts[tk as usize] else { unreachable!() };
                        let payload = self.stack.split_off(self.stack.len() - n as usize);
                        self.stack.push(Value::Variant(Rc::new(VariantValue { ty: ty.clone(), index: idx as usize, payload })));
                    }
                    Op::Closure(pk) => {
                        let p = proto.protos[pk as usize].clone();
                        let mut ups = Vec::with_capacity(p.upvals.len());
                        for &(from_local, index) in &p.upvals {
                            ups.push(if from_local { self.capture(base + index as usize) } else { closure.upvals[index as usize].clone() });
                        }
                        self.stack.push(Value::Func(Rc::new(Closure { proto: p, upvals: ups })));
                    }
                    Op::Truncate(h) => {
                        self.close_upvals(base + h as usize);
                        self.stack.truncate(base + h as usize);
                    }
                    Op::TruncateKeep(h) => {
                        let v = self.pop();
                        self.close_upvals(base + h as usize);
                        self.stack.truncate(base + h as usize);
                        self.stack.push(v);
                    }
                    Op::Return => {
                        let v = self.pop();
                        self.close_upvals(base);
                        self.stack.truncate(base - 1);
                        self.frames.pop();
                        if self.frames.len() == stop {
                            return Ok(v);
                        }
                        self.stack.push(v);
                        continue 'frames;
                    }
                    Op::IterInit => {
                        let v = self.pop();
                        let v = match v {
                            Value::Host(_) | Value::Foreign(_) => Value::list(host.iter(self, &v)?),
                            v => v,
                        };
                        let it = builtins::iter_of(v)?;
                        self.stack.push(Value::Iter(Rc::new(RefCell::new(it))));
                    }
                    Op::IterNext(s, end) => {
                        let Value::Iter(it) = &self.stack[base + s as usize] else { unreachable!() };
                        let next = builtins::iter_next(&mut it.borrow_mut());
                        match next {
                            Some(v) => {
                                self.tick()?;
                                self.stack.push(v)
                            }
                            None => self.frames[fi].ip = end as usize,
                        }
                    }
                    Op::Concat(n) => {
                        let parts = self.stack.split_off(self.stack.len() - n as usize);
                        let mut s = String::new();
                        for p in &parts {
                            match p {
                                Value::Str(t) => s.push_str(t),
                                other => s.push_str(&other.to_string()),
                            }
                        }
                        self.stack.push(Value::Str(s.into()));
                    }
                    Op::ToStr => {
                        let v = self.pop();
                        let s = match v {
                            Value::Str(_) => v,
                            other => Value::Str(other.to_string().into()),
                        };
                        self.stack.push(s);
                    }
                    Op::CheckType(tk, wk) => {
                        let v = &self.stack[self.stack.len() - 1];
                        check_type(v, &proto.consts[tk as usize], &proto.consts[wk as usize])?;
                    }
                    Op::CheckLocal(s, tk, wk) => {
                        let v = &self.stack[base + s as usize];
                        check_type(v, &proto.consts[tk as usize], &proto.consts[wk as usize])?;
                    }
                    Op::TestVariant(tk, idx) => {
                        let v = self.pop();
                        let Value::Type(ty) = &proto.consts[tk as usize] else { unreachable!() };
                        let ok = matches!(&v, Value::Variant(var) if Rc::ptr_eq(&var.ty, ty) && var.index == idx as usize);
                        self.stack.push(Value::Bool(ok));
                    }
                    Op::Payload(i) => {
                        let v = self.pop();
                        let Value::Variant(var) = v else { unreachable!() };
                        self.stack.push(var.payload[i as usize].clone());
                    }
                    Op::TestLen(n) => {
                        let v = self.pop();
                        let ok = matches!(&v, Value::List(l) if l.borrow().len() == n as usize);
                        self.stack.push(Value::Bool(ok));
                    }
                    Op::TestRange(lo, hi, inclusive) => {
                        let v = self.pop();
                        let ok = match (v.as_f64(), proto.consts[lo as usize].as_f64(), proto.consts[hi as usize].as_f64()) {
                            (Some(x), Some(a), Some(b)) => x >= a && if inclusive { x <= b } else { x < b },
                            _ => false,
                        };
                        self.stack.push(Value::Bool(ok));
                    }
                    Op::Fail(k) => {
                        let msg = proto.consts[k as usize].to_string();
                        let shown = self.stack.last().map(|v| format!("{v:?}")).unwrap_or_default();
                        let mut e = Error::msg(msg);
                        if !shown.is_empty() {
                            e = e.help(format!("the value was {shown}; add a `_ => ...` arm for anything else"));
                        }
                        return Err(e);
                    }
                }
            }
        }
    }

    /// `obj.name(args)`: returns true if a script frame was pushed.
    fn method(&mut self, host: &mut dyn Host, name: &str, argc: usize) -> Result<bool, Error> {
        let at = self.stack.len() - argc - 1;
        let obj = self.stack[at].clone();
        let ty: Option<Rc<TypeDef>> = match &obj {
            Value::Struct(i) => Some(i.ty.clone()),
            Value::Variant(v) => Some(v.ty.clone()),
            _ => None,
        };
        if let Some(ty) = ty {
            let m = ty.methods.borrow().get(name).cloned();
            if let Some(f) = m {
                if let Value::Func(c) = &f {
                    if !c.proto.self_method {
                        return Err(Error::msg(format!("`{name}` doesn't take `self`")).help(format!("call it as `{}::{name}(...)`", ty.name)));
                    }
                }
                self.stack.insert(at, f);
                return self.call_at(host, argc + 1);
            }
            // A field holding a function.
            if let Value::Struct(i) = &obj {
                if let Some(fi) = ty.field_index(name) {
                    let f = i.fields.borrow()[fi].clone();
                    self.stack[at] = f;
                    return self.call_at(host, argc);
                }
            }
            let mut names: Vec<String> = ty.methods.borrow().keys().map(|k| k.to_string()).collect();
            names.sort();
            let mut e = Error::msg(format!("`{}` has no method called `{name}`", ty.name));
            if let Some(c) = crate::error::closest(name, names.iter().map(|s| s.as_str())) {
                e = e.help(format!("did you mean `{c}`?"));
            } else if names.is_empty() {
                e = e.help(format!("add methods in `impl {} {{ ... }}`", ty.name));
            }
            return Err(e);
        }
        if matches!(obj, Value::Host(_) | Value::Foreign(_)) {
            let args = self.stack.split_off(at + 1);
            self.stack.pop();
            let r = host.call(self, &obj, name, &args)?;
            self.stack.push(r);
            return Ok(false);
        }
        let args = self.stack.split_off(at + 1);
        self.stack.pop();
        let r = builtins::method(&mut Ctx { vm: self, host }, &obj, name, &args);
        let r = match r {
            Ok(r) => r,
            Err(e) => match host.fallback_call(self, &obj, name, &args)? {
                Some(v) => builtins::MethodResult::Value(v),
                None => return Err(e),
            },
        };
        match r {
            builtins::MethodResult::Value(v) => {
                self.stack.push(v);
                Ok(false)
            }
            builtins::MethodResult::Call(f) => {
                // A map entry holding a function (a namespace): call it.
                self.stack.push(f);
                self.stack.extend(args);
                self.call_at(host, argc)
            }
        }
    }

    fn get_field(&mut self, host: &mut dyn Host, obj: &Value, name: &str) -> Result<Value, Error> {
        match obj {
            Value::Struct(i) => match i.ty.field_index(name) {
                Some(fi) => Ok(i.fields.borrow()[fi].clone()),
                None => {
                    if i.ty.methods.borrow().contains_key(name) {
                        return Err(Error::msg(format!("`{name}` is a method of `{}`", i.ty.name)).help(format!("call it: `.{name}()`")));
                    }
                    let mut e = Error::msg(format!("`{}` has no field called `{name}`", i.ty.name));
                    if let Some(c) = crate::error::closest(name, i.ty.fields().iter().map(|f| &**f)) {
                        e = e.help(format!("did you mean `{c}`?"));
                    } else {
                        let all: Vec<String> = i.ty.fields().iter().map(|f| f.to_string()).collect();
                        e = e.help(format!("its fields are {}", all.join(", ")));
                    }
                    Err(e)
                }
            },
            Value::Map(m) => Ok(m.borrow().get_str(name).cloned().unwrap_or_default()),
            Value::Host(_) | Value::Foreign(_) => host.get(self, obj, name),
            Value::List(l) if name.parse::<usize>().is_ok() => builtins::index(&Value::List(l.clone()), &Value::Int(name.parse::<i64>().unwrap_or(0))),
            Value::None => Err(Error::msg(format!("can't read `.{name}` of `none`")).help("this value is `none`: check it first with `if x != none { ... }`")),
            other => {
                if let Some(v) = host.fallback_get(self, other, name)? {
                    return Ok(v);
                }
                let mut e = Error::msg(format!("a {} has no field `{name}`", other.type_name()));
                if builtins::has_method(other, name) {
                    e = e.help(format!("`{name}` is a method: call it with `.{name}()`"));
                }
                Err(e)
            }
        }
    }

    fn set_field(&mut self, host: &mut dyn Host, obj: &Value, name: &str, v: Value) -> Result<(), Error> {
        match obj {
            Value::Struct(i) => match i.ty.field_index(name) {
                Some(fi) => {
                    i.fields.borrow_mut()[fi] = v;
                    Ok(())
                }
                None => {
                    let mut e = Error::msg(format!("`{}` has no field called `{name}`", i.ty.name));
                    if let Some(c) = crate::error::closest(name, i.ty.fields().iter().map(|f| &**f)) {
                        e = e.help(format!("did you mean `{c}`?"));
                    } else {
                        e = e.help(format!("add it to `struct {} {{ ... }}`", i.ty.name));
                    }
                    Err(e)
                }
            },
            Value::Map(m) => {
                m.borrow_mut().insert(MapKey::Str(name.into()), v);
                Ok(())
            }
            Value::Host(_) | Value::Foreign(_) => host.set(self, obj, name, v),
            Value::None => Err(Error::msg(format!("can't set `.{name}` on `none`"))),
            other => Err(Error::msg(format!("a {} has no fields to set", other.type_name()))),
        }
    }

    /// The script whose code is running, while the engine answers its call.
    pub fn running(&self) -> Option<ScriptId> {
        self.frames.last().map(|f| ScriptId(f.closure.proto.module))
    }

    /// The source of a loaded script.
    pub fn source(&self, script: ScriptId) -> Option<&str> {
        self.modules.get(script.0).map(|m| &*m.src)
    }
}

/// A condition's value. In a script marked `//! haxe-conditions` (translated
/// from Haxe), anything goes: `none` and `false` (and 0) are false.
fn test(loose: bool, strict_none: bool, v: &Value) -> Result<bool, Error> {
    if loose {
        Ok(truth(strict_none, v))
    } else {
        want_bool(v)
    }
}

/// A loose condition's value: Haxe's, or with `lua` Lua's (only `none` and
/// `false` are false).
fn truth(strict_none: bool, v: &Value) -> bool {
    if strict_none {
        return match v {
            Value::None => false,
            Value::Bool(b) => *b,
            Value::Foreign(f) => !f.is_none(),
            _ => true,
        };
    }
    loose_truth(v)
}

fn loose_truth(v: &Value) -> bool {
    match v {
        Value::None => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::Float(x) => *x != 0.0,
        Value::Foreign(f) => !f.is_none(),
        _ => true,
    }
}

fn want_bool(v: &Value) -> Result<bool, Error> {
    match v {
        Value::Bool(b) => Ok(*b),
        other => Err(Error::msg(format!("expected true or false here, but this is a {}", other.type_name())).help(match other {
            Value::Int(_) | Value::Float(_) => "compare it, like `x > 0` or `x != 0`",
            Value::None => "check for nothing with `x == none` or `x != none`",
            Value::List(_) | Value::Str(_) | Value::Map(_) => "check its length, like `!x.is_empty()`",
            _ => "use a comparison here",
        })),
    }
}

fn check_type(v: &Value, ty: &Value, what: &Value) -> Result<(), Error> {
    let t = ty.as_str().unwrap_or("any");
    if v.is_type(t) {
        return Ok(());
    }
    let mut e = Error::msg(format!("{what} should be {}, but it's {}", article(t), describe(v)));
    e = match (t, v) {
        ("float", Value::Int(i)) => e.help(format!("write `{i}.0`, or convert with `.to_float()`")),
        ("int", Value::Float(_)) => e.help("convert with `.round()`, `.floor()` or `.to_int()`"),
        ("string", _) => e.help("convert with `.to_string()`"),
        _ => e,
    };
    Err(e)
}

fn article(t: &str) -> String {
    match t {
        "int" | "any" | "object" => format!("an {t}"),
        "none" => "none".into(),
        _ => format!("a {t}"),
    }
}

fn describe(v: &Value) -> String {
    match v {
        Value::None => "none".into(),
        Value::Str(s) if s.len() <= 24 => format!("the string {s:?}"),
        Value::Int(_) | Value::Float(_) | Value::Bool(_) => format!("{} ({})", article(&v.type_name()), v),
        _ => article(&v.type_name()),
    }
}

fn arg_error(p: &Proto, got: usize) -> Error {
    let want = p.arity - p.self_method as usize;
    let got = got - p.self_method as usize;
    let names: Vec<&str> = p.param_names.iter().skip(p.self_method as usize).map(|s| &**s).collect();
    let mut e = Error::msg(format!("`{}` takes {want} argument{}, but {got} {} given", p.name, if want == 1 { "" } else { "s" }, if got == 1 { "was" } else { "were" }));
    if !names.is_empty() {
        e = e.help(format!("its parameters are ({})", names.join(", ")));
    }
    e
}
