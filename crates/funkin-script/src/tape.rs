//! Mixtape (`.tape`) scripts on the engine.
//!
//! A Mixtape `class` becomes a script class ([`ScriptClass`]): the engine
//! finds it, constructs it, calls its hooks and reads its fields. Its fields
//! live on the script object; its methods and field initialisers are Mixtape
//! functions the engine calls straight on the machine (one per [`Interp`]).
//!
//! Engine values reach Mixtape as opaque objects ([`Fv`]) that this bridge
//! reads, changes and calls through the object model, so a translated script
//! sees the engine exactly as the original saw it. Numbers, strings and
//! booleans cross as themselves; lists and maps made in Mixtape become Haxe
//! arrays and objects when they're handed to the engine.

use std::cell::{Cell, RefCell, UnsafeCell};
use std::collections::HashMap;
use std::rc::Rc;

use mixtape as mt;
use mixtape::value::{TypeDef, TypeKind, VariantValue};

use crate::builtins::BinOp;
use crate::interp::{FieldInfo, Instance, Interp, Method, ScriptClass};
use crate::value::{Func, MapData, Value};
use crate::Host;

/// One interpreter's Mixtape machine and its classes' functions.
pub(crate) struct TapeRt {
    vm: UnsafeCell<mt::Vm>,
    /// The classes' functions by slot: the function, whether it takes
    /// `self`, and how many arguments it takes besides.
    funcs: RefCell<Vec<(mt::Value, bool, usize)>>,
    /// Mixtape enums seen crossing to the engine, to turn them back.
    enums: RefCell<HashMap<Rc<str>, Rc<TypeDef>>>,
}

thread_local! {
    /// The machine running now, while it calls out to the engine: a call
    /// back into Mixtape runs on it (re-entrantly) rather than starting anew.
    static CUR_VM: Cell<*mut mt::Vm> = const { Cell::new(std::ptr::null_mut()) };
}

/// An engine value held by a Mixtape script.
enum Fv {
    /// The value, and whether it's the engine's inert stand-in (acts as `none`).
    Val(Value, bool),
    /// A `use`d name, looked up when first needed (script classes load in any order).
    Type { name: Rc<str>, path: Rc<str> },
}

impl mt::value::Foreign for Fv {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn same(&self, other: &dyn mt::value::Foreign) -> bool {
        match (self, other.as_any().downcast_ref::<Fv>()) {
            (Fv::Val(a, _), Some(Fv::Val(b, _))) => a.equals(b),
            (Fv::Type { name: a, .. }, Some(Fv::Type { name: b, .. })) => a == b,
            _ => false,
        }
    }
    fn type_name(&self) -> String {
        match self {
            Fv::Val(v, _) => v.type_name().to_string(),
            Fv::Type { .. } => "type".into(),
        }
    }
    fn show(&self) -> String {
        match self {
            Fv::Val(v, _) => v.to_string(),
            Fv::Type { name, .. } => name.to_string(),
        }
    }
    fn is_none(&self) -> bool {
        matches!(self, Fv::Val(_, true))
    }
}

fn foreign(v: Fv) -> mt::Value {
    mt::Value::Foreign(Rc::new(v))
}

fn as_fv(v: &mt::Value) -> Option<&Fv> {
    match v {
        mt::Value::Foreign(f) => f.as_any().downcast_ref::<Fv>(),
        _ => None,
    }
}

fn flow(e: String) -> mt::Error {
    mt::Error::msg(e)
}

impl TapeRt {
    fn new() -> Self {
        let mut vm = mt::Vm::new();
        vm.set_print(|s| log::info!("script: {s}"));
        // What `super` and `is_a` compile to: the bridge answers them.
        for name in ["__super_call", "__super_get", "__super_set", "is_a"] {
            vm.register_fn(name, move |ctx, args| ctx.host.engine(ctx.vm, name, args)?.ok_or_else(|| mt::Error::msg(format!("`{name}` needs the engine"))));
        }
        TapeRt { vm: UnsafeCell::new(vm), funcs: RefCell::new(Vec::new()), enums: RefCell::new(HashMap::new()) }
    }
}

/// The script files running now (innermost first), when the engine was
/// called from a script; empty otherwise.
pub fn running_files() -> Vec<String> {
    let cur = CUR_VM.with(|c| c.get());
    if cur.is_null() {
        return Vec::new();
    }
    // SAFETY: `cur` is the machine that lent itself to the engine call
    // running now (see `Bridge::lend`); it's only read here.
    unsafe { (*cur).running_files() }
}

/// Run a Mixtape function from the engine side.
fn call_tape(interp: &mut Interp, host: &mut dyn Host, rt: &Rc<TapeRt>, f: &mt::Value, args: Vec<mt::Value>) -> Result<Value, String> {
    let cur = CUR_VM.with(|c| c.get());
    let vm = if cur.is_null() { rt.vm.get() } else { cur };
    let mut b = Bridge { interp, host, rt: rt.clone() };
    // SAFETY: the machine lives as long as `rt`. When the engine was called
    // from Mixtape, `cur` is the `&mut Vm` that call lent the bridge (and
    // nothing else uses it until this returns); otherwise nothing is running
    // on it, and this is the only reference.
    let r = unsafe { (*vm).call_value(&mut b, f, &args) };
    match r {
        Ok(v) => b.to_funkin(&v).map_err(|e| e.to_string()),
        Err(e) => Err(one_line(&e)),
    }
}

/// A script error as one log line: `file:line:col: message`. An error that
/// came up in a script further in (a callback) keeps that script's place.
fn one_line(e: &mt::Error) -> String {
    let msg = e.message.trim_start_matches("error: ");
    match (&e.file, e.line_col()) {
        (Some((name, _)), Some((line, col))) if !msg.contains(".tape:") => format!("{name}:{line}:{col}: {msg}"),
        _ => msg.to_owned(),
    }
}

/// Run a class's function (slot `slot`) on `this`, with the engine's
/// arguments: missing ones are `none`, extra ones dropped (as in Haxe).
pub(crate) fn run_method(interp: &mut Interp, host: &mut dyn Host, rt: &Rc<TapeRt>, slot: usize, this: Option<Value>, args: Vec<Value>) -> Result<Value, String> {
    let (f, takes_self, arity) = rt.funcs.borrow().get(slot).cloned().ok_or("bad Mixtape function")?;
    let mut margs = Vec::with_capacity(arity + 1);
    if takes_self {
        margs.push(foreign(Fv::Val(this.unwrap_or(Value::Null), false)));
    }
    margs.extend(args.into_iter().take(arity).map(|a| to_tape(rt, host, a)));
    margs.resize(arity + usize::from(takes_self), mt::Value::None);
    call_tape(interp, host, rt, &f, margs)
}

/// Call a Mixtape function value the engine kept (a callback).
pub(crate) fn call_fn(interp: &mut Interp, host: &mut dyn Host, rt: &Rc<TapeRt>, f: &mt::Value, args: Vec<Value>) -> Result<Value, String> {
    let mut margs: Vec<mt::Value> = args.into_iter().map(|a| to_tape(rt, host, a)).collect();
    if let Some(n) = mt::Vm::arity_of(f) {
        margs.resize(n, mt::Value::None);
    }
    call_tape(interp, host, rt, f, margs)
}

/// Engine value → Mixtape value.
fn to_tape(rt: &TapeRt, host: &mut dyn Host, v: Value) -> mt::Value {
    match v {
        Value::Null => mt::Value::None,
        Value::Bool(b) => mt::Value::Bool(b),
        Value::Int(i) => mt::Value::Int(i),
        Value::Float(x) => mt::Value::Float(x),
        Value::Str(s) => mt::Value::Str(s),
        Value::Enum(ref e, ref c) if !c.is_empty() => {
            let ty = rt.enums.borrow().get(e).cloned();
            if let Some(ty) = ty {
                if let TypeKind::Enum { variants } = &ty.kind {
                    if let Some(index) = variants.iter().position(|(n, _)| n == c) {
                        return mt::Value::Variant(Rc::new(VariantValue { ty: ty.clone(), index, payload: Vec::new() }));
                    }
                }
            }
            foreign(Fv::Val(v, false))
        }
        Value::Host(h) => {
            let stub = host.is_stub(h);
            foreign(Fv::Val(v, stub))
        }
        // A Mixtape function handed back is itself again.
        Value::Func(ref f) => match &**f {
            Func::Tape(t) => t.clone(),
            Func::Method { .. } => foreign(Fv::Val(v, false)),
        },
        other => foreign(Fv::Val(other, false)),
    }
}

/// The engine side of a Mixtape call.
struct Bridge<'a> {
    interp: &'a mut Interp,
    host: &'a mut dyn Host,
    rt: Rc<TapeRt>,
}

impl Bridge<'_> {
    /// Run `f` with `vm` lent to calls back into Mixtape.
    fn lend<T>(&mut self, vm: &mut mt::Vm, f: impl FnOnce(&mut Self) -> T) -> T {
        let old = CUR_VM.with(|c| c.replace(vm as *mut mt::Vm));
        let r = f(self);
        CUR_VM.with(|c| c.set(old));
        r
    }

    fn back(&mut self, v: Value) -> mt::Value {
        to_tape(&self.rt, self.host, v)
    }

    fn resolve(&mut self, name: &str, path: &str) -> Result<Value, mt::Error> {
        if let Some(c) = self.interp.classes.get(name) {
            return Ok(Value::Class(c.clone()));
        }
        if let Some(v) = self.interp.builtins.get(name) {
            return Ok(v.clone());
        }
        let path = path.contains('.').then_some(path);
        match self.host.global(self.interp, name, path) {
            Some(v) => Ok(v),
            None => Err(mt::Error::msg(format!("the engine has nothing called `{name}`"))),
        }
    }

    /// Mixtape value → engine value.
    fn to_funkin(&mut self, v: &mt::Value) -> Result<Value, mt::Error> {
        Ok(match v {
            mt::Value::None => Value::Null,
            mt::Value::Bool(b) => Value::Bool(*b),
            mt::Value::Int(i) => Value::Int(*i),
            mt::Value::Float(x) => Value::Float(*x),
            mt::Value::Str(s) => Value::Str(s.clone()),
            mt::Value::List(l) => {
                let items = l.borrow().clone();
                let mut out = Vec::with_capacity(items.len());
                for x in &items {
                    out.push(self.to_funkin(x)?);
                }
                Value::array(out)
            }
            mt::Value::Map(m) => {
                let (keys, values) = {
                    let m = m.borrow();
                    (m.keys().to_vec(), m.values().to_vec())
                };
                if keys.iter().all(|k| matches!(k, mt::MapKey::Str(_))) {
                    // `#{ a: 1 }` is a Haxe anonymous object.
                    let mut fields = Vec::with_capacity(keys.len());
                    for (k, x) in keys.iter().zip(&values) {
                        let mt::MapKey::Str(k) = k else { continue };
                        fields.push((k.clone(), self.to_funkin(x)?));
                    }
                    Value::Object(Rc::new(RefCell::new(fields)))
                } else {
                    let mut md = MapData::default();
                    for (k, x) in keys.iter().zip(&values) {
                        let k = self.to_funkin(&k.to_value())?;
                        md.set(k, self.to_funkin(x)?);
                    }
                    Value::Map(Rc::new(RefCell::new(md)))
                }
            }
            mt::Value::Range(a, b) => Value::array((*a..*b).map(Value::Int).collect()),
            mt::Value::Func(_) | mt::Value::Native(_) => Value::Func(Rc::new(Func::Tape(v.clone()))),
            mt::Value::Variant(x) if x.payload.is_empty() => {
                let TypeKind::Enum { variants } = &x.ty.kind else { return Ok(Value::Null) };
                self.rt.enums.borrow_mut().entry(x.ty.name.clone()).or_insert_with(|| x.ty.clone());
                Value::Enum(x.ty.name.clone(), variants[x.index].0.clone())
            }
            mt::Value::Foreign(_) => match as_fv(v) {
                Some(Fv::Val(x, _)) => x.clone(),
                Some(Fv::Type { name, path }) => {
                    let (name, path) = (name.clone(), path.clone());
                    self.resolve(&name, &path)?
                }
                None => Value::Null,
            },
            other => return Err(mt::Error::msg(format!("a Mixtape {} can't be handed to the engine", other.type_name()))),
        })
    }

    fn args(&mut self, args: &[mt::Value]) -> Result<Vec<Value>, mt::Error> {
        args.iter().map(|a| self.to_funkin(a)).collect()
    }

    /// `X::new(args)`: a script class, or an engine one.
    fn construct(&mut self, name: &str, args: Vec<Value>) -> Result<Value, mt::Error> {
        let short = name.rsplit('.').next().unwrap_or(name);
        if let Some(c) = self.interp.classes.get(short).cloned() {
            return self.interp.instantiate_inner(self.host, &c, args).map(Value::Instance).map_err(flow);
        }
        match short {
            "Map" | "StringMap" | "IntMap" | "ObjectMap" => return Ok(Value::Map(Rc::new(RefCell::new(MapData::default())))),
            "Array" => return Ok(Value::array(vec![])),
            // `haxe.io.Path`, as the interpreter builds it.
            "Path" => {
                let a = args.first().filter(|v| !v.is_null()).map(|v| v.to_string()).unwrap_or_default();
                return Ok(crate::builtins::new_path(&a));
            }
            _ => {}
        }
        self.host.construct(self.interp, short, args).map_err(mt::Error::msg)
    }

    /// `self.name` that the object (and the engine object behind it) doesn't
    /// have: in the `.hxc` it was a bare `name`, which HScript also looks up
    /// among the class's statics, other classes and the engine's globals.
    /// `None` when that doesn't apply (`err` isn't about a missing name).
    fn unknown_name(&mut self, obj: &Value, name: &str, msg: &str) -> Option<Result<Value, mt::Error>> {
        let Value::Instance(inst) = obj else { return None };
        let missing = [format!("no field {name}"), format!("has no field {name}"), format!("no method {name}"), format!("has no method {name}")];
        if !missing.iter().any(|m| msg.contains(m.as_str())) {
            return None;
        }
        Some(self.interp.lookup_bare(self.host, inst, name).ok_or_else(|| mt::Error::msg(msg.to_owned())))
    }

    /// The script object and class a `super` inside class `class` works on.
    fn super_frame(&mut self, this: &mt::Value, class: &mt::Value) -> Result<(Rc<Instance>, Rc<ScriptClass>), mt::Error> {
        let Value::Instance(inst) = self.to_funkin(this)? else { return Err(mt::Error::msg("`super` outside a script object")) };
        let cname = class.to_string();
        let cls = self.interp.classes.get(cname.as_str()).cloned().ok_or_else(|| mt::Error::msg(format!("no class `{cname}`")))?;
        Ok((inst, cls))
    }
}

impl mt::Host for Bridge<'_> {
    fn get(&mut self, vm: &mut mt::Vm, obj: &mt::Value, field: &str) -> Result<mt::Value, mt::Error> {
        self.lend(vm, |b| {
            let o = b.to_funkin(obj)?;
            let v = match b.interp.get_field(b.host, &o, field, false) {
                Ok(v) => v,
                Err(e) => match b.unknown_name(&o, field, &e) {
                    Some(v) => v?,
                    None => return Err(flow(e)),
                },
            };
            Ok(b.back(v))
        })
    }

    fn set(&mut self, vm: &mut mt::Vm, obj: &mt::Value, field: &str, value: mt::Value) -> Result<(), mt::Error> {
        self.lend(vm, |b| {
            let o = b.to_funkin(obj)?;
            let v = b.to_funkin(&value)?;
            b.interp.set_field(b.host, &o, field, v).map_err(flow)
        })
    }

    fn call(&mut self, vm: &mut mt::Vm, obj: &mt::Value, method: &str, args: &[mt::Value]) -> Result<mt::Value, mt::Error> {
        self.lend(vm, |b| {
            let args = b.args(args)?;
            // `x.to_float()` (how the translator writes Haxe's `/`) on an
            // engine value: its number (an inert stand-in counts as 0).
            if let (Some(Fv::Val(v, stub)), "to_float" | "to_int") = (as_fv(obj), method) {
                let x = if *stub { 0.0 } else { v.as_f64().unwrap_or(0.0) };
                return Ok(if method == "to_int" { mt::Value::Int(x as i64) } else { mt::Value::Float(x) });
            }
            if let (Some(Fv::Type { name, .. }), "new") = (as_fv(obj), method) {
                let name = name.clone();
                let v = b.construct(&name, args)?;
                return Ok(b.back(v));
            }
            let o = b.to_funkin(obj)?;
            let v = match b.interp.call_method_inner(b.host, &o, method, args.clone()) {
                Ok(v) => v,
                Err(e) => match b.unknown_name(&o, method, &e) {
                    Some(f) => {
                        let f = f?;
                        b.interp.call_value(b.host, &f, None, args).map_err(flow)?
                    }
                    None => return Err(flow(e)),
                },
            };
            Ok(b.back(v))
        })
    }

    fn global(&mut self, _vm: &mut mt::Vm, name: &str, path: &str) -> Result<Option<mt::Value>, mt::Error> {
        Ok(Some(foreign(Fv::Type { name: name.into(), path: path.into() })))
    }

    fn index(&mut self, vm: &mut mt::Vm, obj: &mt::Value, i: &mt::Value) -> Result<mt::Value, mt::Error> {
        self.lend(vm, |b| {
            let o = b.to_funkin(obj)?;
            let i = b.to_funkin(i)?;
            let v = b.interp.get_index(&o, &i).map_err(flow)?;
            Ok(b.back(v))
        })
    }

    fn set_index(&mut self, vm: &mut mt::Vm, obj: &mt::Value, i: &mt::Value, v: mt::Value) -> Result<(), mt::Error> {
        self.lend(vm, |b| {
            let o = b.to_funkin(obj)?;
            let i = b.to_funkin(i)?;
            let v = b.to_funkin(&v)?;
            b.interp.set_index(&o, i, v).map_err(flow)
        })
    }

    fn iter(&mut self, vm: &mut mt::Vm, obj: &mt::Value) -> Result<Vec<mt::Value>, mt::Error> {
        self.lend(vm, |b| {
            let o = b.to_funkin(obj)?;
            let items = b.interp.iterate(b.host, &o).map_err(flow)?;
            Ok(items.into_iter().map(|(_, v)| b.back(v)).collect())
        })
    }

    fn call_self(&mut self, vm: &mut mt::Vm, obj: &mt::Value, args: &[mt::Value]) -> Result<mt::Value, mt::Error> {
        self.lend(vm, |b| {
            let f = b.to_funkin(obj)?;
            let args = b.args(args)?;
            let v = b.interp.call_value(b.host, &f, None, args).map_err(flow)?;
            Ok(b.back(v))
        })
    }

    /// Haxe's meaning of a field on a string or list (`s.length`).
    fn fallback_get(&mut self, vm: &mut mt::Vm, obj: &mt::Value, field: &str) -> Result<Option<mt::Value>, mt::Error> {
        if obj.is_none() {
            return Ok(None);
        }
        self.lend(vm, |b| {
            let o = b.to_funkin(obj)?;
            match b.interp.get_field(b.host, &o, field, false) {
                Ok(v) => Ok(Some(b.back(v))),
                Err(_) => Ok(None),
            }
        })
    }

    /// Haxe's methods on strings and lists that Mixtape doesn't have.
    fn fallback_call(&mut self, vm: &mut mt::Vm, obj: &mt::Value, method: &str, args: &[mt::Value]) -> Result<Option<mt::Value>, mt::Error> {
        if obj.is_none() {
            // Haxe reads null as 0 in arithmetic (`x.to_float()` is the translator's `/`).
            return Ok(match method {
                "to_float" => Some(mt::Value::Float(0.0)),
                "to_int" => Some(mt::Value::Int(0)),
                _ => None,
            });
        }
        // The ones that change a list change the script's own list.
        if let mt::Value::List(l) = obj {
            match method {
                "shift" => {
                    let mut l = l.borrow_mut();
                    return Ok(Some(if l.is_empty() { mt::Value::None } else { l.remove(0) }));
                }
                "unshift" => {
                    l.borrow_mut().insert(0, args.first().cloned().unwrap_or_default());
                    return Ok(Some(mt::Value::None));
                }
                "splice" => {
                    let mut l = l.borrow_mut();
                    let len = l.len() as i64;
                    let mut pos = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
                    if pos < 0 {
                        pos = (len + pos).max(0);
                    }
                    let pos = pos.min(len) as usize;
                    let n = (args.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as i64).clamp(0, len - pos as i64) as usize;
                    let removed: Vec<mt::Value> = l.drain(pos..pos + n).collect();
                    return Ok(Some(mt::Value::list(removed)));
                }
                _ => {}
            }
        }
        self.lend(vm, |b| {
            let o = b.to_funkin(obj)?;
            let args = b.args(args)?;
            match b.interp.call_method_inner(b.host, &o, method, args) {
                Ok(v) => Ok(Some(b.back(v))),
                Err(_) => Ok(None),
            }
        })
    }

    /// Arithmetic with an engine value, as HScript does it (an inert stand-in counts as null).
    fn arith(&mut self, vm: &mut mt::Vm, op: &str, a: &mt::Value, b: &mt::Value) -> Result<Option<mt::Value>, mt::Error> {
        let op = match op {
            "+" => BinOp::Add,
            "-" => BinOp::Sub,
            "*" => BinOp::Mul,
            "/" => BinOp::Div,
            "%" => BinOp::Mod,
            "<" => BinOp::Lt,
            "<=" => BinOp::Le,
            ">" => BinOp::Gt,
            ">=" => BinOp::Ge,
            _ => return Ok(None),
        };
        self.lend(vm, |b_| {
            let unstub = |b_: &mut Self, v: Value| match v {
                Value::Host(h) if b_.host.is_stub(h) => Value::Null,
                v => v,
            };
            let x = b_.to_funkin(a)?;
            let x = unstub(b_, x);
            let y = b_.to_funkin(b)?;
            let y = unstub(b_, y);
            let v = crate::builtins::binop(op, &x, &y).map_err(mt::Error::msg)?;
            Ok(Some(b_.back(v)))
        })
    }

    fn engine(&mut self, vm: &mut mt::Vm, name: &str, args: &[mt::Value]) -> Result<Option<mt::Value>, mt::Error> {
        let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
        self.lend(vm, |b| match name {
            "__super_call" => {
                let (inst, cls) = b.super_frame(&arg(0), &arg(1))?;
                let method = arg(2).to_string();
                let list = match arg(3) {
                    mt::Value::List(l) => l.borrow().clone(),
                    _ => Vec::new(),
                };
                let list = b.args(&list)?;
                if method == "new" {
                    b.interp.super_construct(b.host, &inst, &cls, list).map_err(flow)?;
                    return Ok(Some(mt::Value::None));
                }
                let v = b.interp.super_call(b.host, &inst, &cls, &method, list).map_err(flow)?;
                Ok(Some(b.back(v)))
            }
            "__super_get" => {
                let (inst, _) = b.super_frame(&arg(0), &arg(1))?;
                let v = b.interp.super_field(b.host, &inst, &arg(2).to_string()).map_err(flow)?;
                Ok(Some(b.back(v)))
            }
            "__super_set" => {
                let (inst, _) = b.super_frame(&arg(0), &arg(1))?;
                let v = b.to_funkin(&arg(3))?;
                if let Some(h) = inst.base_ref() {
                    b.host.set(b.interp, h, &arg(2).to_string(), v).map_err(mt::Error::msg)?;
                }
                Ok(Some(mt::Value::None))
            }
            "is_a" => {
                let v = b.to_funkin(&arg(0))?;
                let ty = match as_fv(&arg(1)) {
                    Some(Fv::Type { name, .. }) => name.to_string(),
                    _ => arg(1).to_string(),
                };
                Ok(Some(mt::Value::Bool(b.interp.is_type(b.host, &v, &ty))))
            }
            "pairs" if as_fv(&arg(0)).is_some() => {
                let o = b.to_funkin(&arg(0))?;
                let items = b.interp.iterate(b.host, &o).map_err(flow)?;
                Ok(Some(mt::Value::list(items.into_iter().map(|(k, v)| mt::Value::list(vec![b.back(k), b.back(v)])).collect())))
            }
            "hx_map" => {
                let mut md = MapData::default();
                if let mt::Value::List(l) = arg(0) {
                    for p in l.borrow().iter() {
                        if let mt::Value::List(kv) = p {
                            let kv = kv.borrow().clone();
                            if kv.len() == 2 {
                                let k = b.to_funkin(&kv[0])?;
                                let v = b.to_funkin(&kv[1])?;
                                md.set(k, v);
                            }
                        }
                    }
                }
                Ok(Some(foreign(Fv::Val(Value::Map(Rc::new(RefCell::new(md))), false))))
            }
            _ => Ok(None),
        })
    }
}

/// What a script's `use` lines get while it loads (nothing else of the engine runs then).
struct LoadHost;

impl mt::Host for LoadHost {
    fn get(&mut self, _: &mut mt::Vm, _: &mt::Value, field: &str) -> Result<mt::Value, mt::Error> {
        Err(mt::Error::msg(format!("`.{field}`: the engine isn't ready while a script loads; do this in a method")))
    }
    fn set(&mut self, _: &mut mt::Vm, _: &mt::Value, field: &str, _: mt::Value) -> Result<(), mt::Error> {
        Err(mt::Error::msg(format!("`.{field}`: the engine isn't ready while a script loads; do this in a method")))
    }
    fn call(&mut self, _: &mut mt::Vm, _: &mt::Value, method: &str, _: &[mt::Value]) -> Result<mt::Value, mt::Error> {
        Err(mt::Error::msg(format!("`.{method}()`: the engine isn't ready while a script loads; do this in a method")))
    }
    fn global(&mut self, _: &mut mt::Vm, name: &str, path: &str) -> Result<Option<mt::Value>, mt::Error> {
        Ok(Some(foreign(Fv::Type { name: name.into(), path: path.into() })))
    }
}

impl Interp {
    /// Load a Mixtape (`.tape`) script: its classes join the script classes
    /// (call [`Interp::link`] after the last script).
    pub fn load_tape(&mut self, src: &str, file: &str) -> Result<(), String> {
        let rt = match &self.tape {
            Some(rt) => rt.clone(),
            None => {
                let rt = Rc::new(TapeRt::new());
                self.tape = Some(rt.clone());
                rt
            }
        };
        // SAFETY: nothing runs on the machine while a script loads (the
        // engine loads scripts before it calls any of them).
        let vm = unsafe { &mut *rt.vm.get() };
        let id = vm.load(&mut LoadHost, file, src).map_err(|e| e.to_string())?;
        let classes = vm.classes(id).to_vec();
        for c in classes {
            let add = |f: &mt::Value, takes_self: bool, arity: usize| {
                let mut funcs = rt.funcs.borrow_mut();
                funcs.push((f.clone(), takes_self, arity));
                Method { slot: funcs.len() - 1 }
            };
            let fields = c
                .fields
                .iter()
                .map(|f| FieldInfo { name: f.name.as_str().into(), is_static: f.is_static, getter: f.get, setter: f.set, init: f.init.as_ref().map(|init| add(init, !f.is_static, 0)) })
                .collect();
            let (mut methods, mut statics) = (HashMap::new(), HashMap::new());
            for m in &c.methods {
                let slot = add(&m.func, !m.is_static, m.arity);
                if m.is_static { &mut statics } else { &mut methods }.insert(Rc::from(m.name.as_str()), slot);
            }
            self.register_class(ScriptClass::new(c.name.as_str().into(), c.base.as_deref().map(Rc::from), file.into(), fields, methods, statics));
            vm.set_global(id, &c.name, foreign(Fv::Type { name: c.name.as_str().into(), path: c.name.as_str().into() }));
        }
        Ok(())
    }
}

impl Interp {
    /// Load a Mixtape script while scripts may be running (for Psych mods'
    /// `runHaxeCode`, made at run time): its classes join and are linked to
    /// the loaded ones. Class names must be new. Returns the classes' names.
    pub fn load_tape_live(&mut self, host: &mut dyn Host, src: &str, file: &str) -> Result<Vec<Rc<str>>, String> {
        let rt = self.tape.clone().ok_or("no Mixtape scripts are loaded")?;
        let cur = CUR_VM.with(|c| c.get());
        let vm = if cur.is_null() { rt.vm.get() } else { cur };
        // SAFETY: as in `call_tape`: when the engine was called from Mixtape,
        // `cur` is the `&mut Vm` that call lent the bridge, unused until this
        // returns; otherwise nothing runs on the machine. Loading only adds a
        // module (the frames running keep theirs).
        let vm = unsafe { &mut *vm };
        let id = vm.load(&mut LoadHost, file, src).map_err(|e| e.to_string())?;
        let classes = vm.classes(id).to_vec();
        let mut names = Vec::new();
        for c in classes {
            if self.classes.contains_key(c.name.as_str()) {
                return Err(format!("class {} is defined already", c.name));
            }
            let add = |f: &mt::Value, takes_self: bool, arity: usize| {
                let mut funcs = rt.funcs.borrow_mut();
                funcs.push((f.clone(), takes_self, arity));
                Method { slot: funcs.len() - 1 }
            };
            let fields = c
                .fields
                .iter()
                .map(|f| FieldInfo { name: f.name.as_str().into(), is_static: f.is_static, getter: f.get, setter: f.set, init: f.init.as_ref().map(|init| add(init, !f.is_static, 0)) })
                .collect();
            let (mut methods, mut statics) = (HashMap::new(), HashMap::new());
            for m in &c.methods {
                let slot = add(&m.func, !m.is_static, m.arity);
                if m.is_static { &mut statics } else { &mut methods }.insert(Rc::from(m.name.as_str()), slot);
            }
            let name: Rc<str> = c.name.as_str().into();
            self.register_class(ScriptClass::new(name.clone(), c.base.as_deref().map(Rc::from), file.into(), fields, methods, statics));
            vm.set_global(id, &c.name, foreign(Fv::Type { name: name.clone(), path: name.clone() }));
            names.push(name);
        }
        self.link_some(host, &names);
        Ok(names)
    }
}
