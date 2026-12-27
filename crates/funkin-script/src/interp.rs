//! The object model Mixtape classes run on: Polymod-style scripted classes.
//! A script class extends an engine class (`Stage`, `Song`, `FunkinSprite`,
//! ...) or another script class; what the script doesn't define falls
//! through to the engine object behind it (`this.base`).
//!
//! A class's methods and field initialisers are Mixtape functions: the
//! engine calls them straight on the Mixtape machine ([`crate::tape`]).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::value::{Func, HostRef, Value};
use crate::Host;

/// A Mixtape function of a class: its slot on the machine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Method {
    pub(crate) slot: usize,
}

/// A field of a script class.
pub struct FieldInfo {
    pub name: Rc<str>,
    pub is_static: bool,
    /// `var name(get, _)` / `var name(_, set)`.
    pub getter: bool,
    pub setter: bool,
    /// Its initial value, worked out by a Mixtape function.
    pub(crate) init: Option<Method>,
}

pub struct ScriptClass {
    pub name: Rc<str>,
    /// What the class `extends` as written (a script class or an engine one).
    pub extends: Option<Rc<str>>,
    /// The script file it came from.
    pub file: Rc<str>,
    pub fields: Vec<FieldInfo>,
    pub parent: RefCell<Option<Rc<ScriptClass>>>,
    /// The nearest engine (non-script) ancestor, e.g. `Stage`.
    pub host_base: RefCell<Option<Rc<str>>>,
    pub statics: RefCell<HashMap<Rc<str>, Value>>,
    methods: HashMap<Rc<str>, Method>,
    static_methods: HashMap<Rc<str>, Method>,
}

/// Which accessor of a property.
#[derive(Clone, Copy, PartialEq)]
enum Acc {
    Get,
    Set,
}

impl ScriptClass {
    pub(crate) fn new(name: Rc<str>, extends: Option<Rc<str>>, file: Rc<str>, fields: Vec<FieldInfo>, methods: HashMap<Rc<str>, Method>, static_methods: HashMap<Rc<str>, Method>) -> Self {
        ScriptClass { name, extends, file, fields, parent: RefCell::new(None), host_base: RefCell::new(None), statics: RefCell::new(HashMap::new()), methods, static_methods }
    }

    /// `var name(get, _)` / `var name(_, set)` on this class or an ancestor.
    fn has_accessor(self: &Rc<Self>, name: &str, acc: Acc) -> bool {
        let mut c = Some(self.clone());
        while let Some(cls) = c {
            if cls.fields.iter().any(|f| !f.is_static && &*f.name == name && if acc == Acc::Get { f.getter } else { f.setter }) {
                return true;
            }
            c = cls.parent.borrow().clone();
        }
        false
    }
    fn find_method(self: &Rc<Self>, name: &str) -> Option<Method> {
        let mut c = Some(self.clone());
        while let Some(cls) = c {
            if let Some(m) = cls.methods.get(name) {
                return Some(*m);
            }
            c = cls.parent.borrow().clone();
        }
        None
    }
    fn find_static(self: &Rc<Self>, name: &str) -> Option<Value> {
        let mut c = Some(self.clone());
        while let Some(cls) = c {
            if let Some(v) = cls.statics.borrow().get(name) {
                return Some(v.clone());
            }
            if let Some(m) = cls.static_methods.get(name) {
                return Some(Value::Func(Rc::new(Func::Method { method: *m, this: None })));
            }
            c = cls.parent.borrow().clone();
        }
        None
    }
    fn set_static(self: &Rc<Self>, name: &str, v: &Value) -> bool {
        let mut c = Some(self.clone());
        while let Some(cls) = c {
            if let Some(slot) = cls.statics.borrow_mut().get_mut(name) {
                *slot = v.clone();
                return true;
            }
            c = cls.parent.borrow().clone();
        }
        false
    }
    /// This class or a script ancestor is named `name`, or its engine base is.
    pub fn is_a(self: &Rc<Self>, name: &str) -> bool {
        let mut c = Some(self.clone());
        while let Some(cls) = c {
            if &*cls.name == name {
                return true;
            }
            c = cls.parent.borrow().clone();
        }
        self.host_base.borrow().as_deref() == Some(name)
    }
    pub fn has_method(self: &Rc<Self>, name: &str) -> bool {
        self.find_method(name).is_some()
    }
}

pub struct Instance {
    pub class: Rc<ScriptClass>,
    pub fields: RefCell<HashMap<Rc<str>, Value>>,
    /// The engine object this instance extends (from `super(...)`), or null.
    pub base: RefCell<Value>,
}

impl Instance {
    pub fn base_ref(&self) -> Option<HostRef> {
        match &*self.base.borrow() {
            Value::Host(h) => Some(*h),
            _ => None,
        }
    }
}

type R = Result<Value, String>;

pub struct Interp {
    pub classes: HashMap<Rc<str>, Rc<ScriptClass>>,
    pub(crate) builtins: HashMap<&'static str, Value>,
    /// The Mixtape machine the classes' functions run on (made by the first script).
    pub(crate) tape: Option<Rc<crate::tape::TapeRt>>,
    /// Property accessors running now: (instance, name, is_get).
    in_accessor: Vec<(usize, String, bool)>,
    depth: u32,
    /// Messages already logged (unknown engine fields are reported once).
    warned: HashSet<String>,
    /// Don't log (while the engine probes classes by constructing them).
    pub quiet: bool,
    /// The plain scripts loaded (`load_module`), in load order, for `scripts.call`.
    pub(crate) modules: Vec<(mixtape::ScriptId, Vec<(String, String, mixtape::Value)>)>,
    /// Their files, for `scripts.running`.
    pub(crate) module_files: Vec<Rc<str>>,
    /// Ones that were stopped (`scripts.stop`).
    pub(crate) stopped: Vec<mixtape::ScriptId>,
}

impl Default for Interp {
    fn default() -> Self {
        Self::new()
    }
}

impl Interp {
    pub fn new() -> Self {
        Self { classes: HashMap::new(), builtins: crate::builtins::globals(), in_accessor: Vec::new(), depth: 0, warned: HashSet::new(), quiet: false, tape: None, modules: Vec::new(), module_files: Vec::new(), stopped: Vec::new() }
    }

    /// Log `msg` the first time it comes up.
    pub fn warn_once(&mut self, msg: String) {
        if !self.quiet && self.warned.insert(msg.clone()) {
            log::warn!("script: {msg}");
        }
    }

    /// Add a class (from a Mixtape script).
    pub(crate) fn register_class(&mut self, c: ScriptClass) {
        let (name, file) = (c.name.clone(), c.file.clone());
        if self.classes.insert(name.clone(), Rc::new(c)).is_some() {
            log::warn!("script class {name} defined twice; the later one ({file}) wins");
        }
    }

    /// Resolve `extends` between script classes and run static initialisers.
    pub fn link(&mut self, host: &mut dyn Host) {
        let all: Vec<Rc<ScriptClass>> = self.classes.values().cloned().collect();
        for c in &all {
            *c.parent.borrow_mut() = c.extends.as_ref().and_then(|p| self.classes.get(p).cloned());
        }
        for c in &all {
            // Walk up to the first ancestor that isn't a script class.
            let mut cur = c.clone();
            let mut seen = 0;
            loop {
                let next = cur.parent.borrow().clone();
                match next {
                    Some(p) if seen < 64 => {
                        cur = p;
                        seen += 1;
                    }
                    _ => break,
                }
            }
            *c.host_base.borrow_mut() = cur.extends.clone().map(|b| unscripted(&b));
        }
        for c in &all {
            for f in c.fields.iter().filter(|f| f.is_static) {
                let v = match f.init {
                    Some(m) => self.run(host, m, None, Vec::new()).unwrap_or_else(|e| {
                        log::warn!("{}: static {}: {e}", c.file, f.name);
                        Value::Null
                    }),
                    None => Value::Null,
                };
                c.statics.borrow_mut().insert(f.name.clone(), v);
            }
        }
    }

    /// [`Interp::link`] for classes added while scripts run (Psych's
    /// `runHaxeCode`): only `names` are linked and initialised.
    pub(crate) fn link_some(&mut self, host: &mut dyn Host, names: &[Rc<str>]) {
        let new: Vec<Rc<ScriptClass>> = names.iter().filter_map(|n| self.classes.get(n).cloned()).collect();
        for c in &new {
            *c.parent.borrow_mut() = c.extends.as_ref().and_then(|p| self.classes.get(p).cloned());
        }
        for c in &new {
            let mut cur = c.clone();
            let mut seen = 0;
            loop {
                let next = cur.parent.borrow().clone();
                match next {
                    Some(p) if seen < 64 => {
                        cur = p;
                        seen += 1;
                    }
                    _ => break,
                }
            }
            *c.host_base.borrow_mut() = cur.extends.clone().map(|b| unscripted(&b));
        }
        for c in &new {
            for f in c.fields.iter().filter(|f| f.is_static) {
                let v = match f.init {
                    Some(m) => self.run(host, m, None, Vec::new()).unwrap_or_else(|e| {
                        log::warn!("{}: static {}: {e}", c.file, f.name);
                        Value::Null
                    }),
                    None => Value::Null,
                };
                c.statics.borrow_mut().insert(f.name.clone(), v);
            }
        }
    }

    /// Script classes whose engine ancestor is `base` (`Stage`, `Song`, ...).
    pub fn classes_extending(&self, base: &str) -> Vec<Rc<ScriptClass>> {
        let mut v: Vec<_> = self.classes.values().filter(|c| c.host_base.borrow().as_deref() == Some(base)).cloned().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    /// Script classes with `name` (a script class) among their ancestors.
    pub fn subclasses_of(&self, name: &str) -> Vec<Rc<ScriptClass>> {
        let mut v: Vec<_> = self
            .classes
            .values()
            .filter(|c| {
                let mut p = c.parent.borrow().clone();
                while let Some(cls) = p {
                    if &*cls.name == name {
                        return true;
                    }
                    p = cls.parent.borrow().clone();
                }
                false
            })
            .cloned()
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    pub fn class(&self, name: &str) -> Option<Rc<ScriptClass>> {
        self.classes.get(name).cloned()
    }

    // ------------------------------------------------------------ public API

    /// `new Class(args)`.
    pub fn instantiate(&mut self, host: &mut dyn Host, cls: &Rc<ScriptClass>, args: Vec<Value>) -> Result<Rc<Instance>, String> {
        self.instantiate_inner(host, cls, args).map_err(clean)
    }

    /// Call `obj.name(args)`.
    pub fn call_method(&mut self, host: &mut dyn Host, obj: &Value, name: &str, args: Vec<Value>) -> Result<Value, String> {
        self.call_method_inner(host, obj, name, args).map_err(clean)
    }

    /// Call a function value (a callback the engine kept).
    pub fn call(&mut self, host: &mut dyn Host, f: &Value, args: Vec<Value>) -> Result<Value, String> {
        self.call_value(host, f, None, args).map_err(clean)
    }

    pub fn get(&mut self, host: &mut dyn Host, obj: &Value, name: &str) -> Result<Value, String> {
        self.get_field(host, obj, name, false).map_err(clean)
    }

    pub fn set(&mut self, host: &mut dyn Host, obj: &Value, name: &str, v: Value) -> Result<(), String> {
        self.set_field(host, obj, name, v).map_err(clean)
    }

    // ---------------------------------------------------------------- classes

    pub(crate) fn instantiate_inner(&mut self, host: &mut dyn Host, cls: &Rc<ScriptClass>, args: Vec<Value>) -> Result<Rc<Instance>, String> {
        let inst = Rc::new(Instance { class: cls.clone(), fields: RefCell::new(HashMap::new()), base: RefCell::new(Value::Null) });
        // Field initialisers, ancestors first.
        let mut chain = vec![cls.clone()];
        loop {
            let next = chain.last().unwrap().parent.borrow().clone();
            let Some(p) = next else { break };
            if chain.len() > 64 {
                break;
            }
            chain.push(p);
        }
        for c in chain.iter().rev() {
            for f in c.fields.iter().filter(|f| !f.is_static) {
                let v = match f.init {
                    Some(m) => self.run(host, m, Some(&inst), Vec::new())?,
                    None => Value::Null,
                };
                inst.fields.borrow_mut().insert(f.name.clone(), v);
            }
        }
        self.construct(host, &inst, cls, args)?;
        Ok(inst)
    }

    /// Run `cls`'s constructor (or its nearest ancestor's) on `inst`.
    fn construct(&mut self, host: &mut dyn Host, inst: &Rc<Instance>, cls: &Rc<ScriptClass>, args: Vec<Value>) -> Result<(), String> {
        if let Some(m) = cls.methods.get("new").copied() {
            self.run(host, m, Some(inst), args)?;
            return Ok(());
        }
        self.super_construct(host, inst, cls, args)
    }

    /// `super(args)` from a constructor of `cls`.
    pub(crate) fn super_construct(&mut self, host: &mut dyn Host, inst: &Rc<Instance>, cls: &Rc<ScriptClass>, args: Vec<Value>) -> Result<(), String> {
        let parent = cls.parent.borrow().clone();
        match parent {
            Some(p) => self.construct(host, inst, &p, args),
            None => {
                let base = cls.extends.as_ref().map_or_else(|| "".into(), unscripted);
                if base.is_empty() {
                    return Ok(());
                }
                let b = host.construct_base(self, &base, inst, args)?;
                *inst.base.borrow_mut() = b;
                Ok(())
            }
        }
    }

    // -------------------------------------------------------------- calling

    /// Run a class's Mixtape function, on `this` for an instance one.
    fn run(&mut self, host: &mut dyn Host, m: Method, this: Option<&Rc<Instance>>, args: Vec<Value>) -> R {
        if self.depth > 256 {
            return Err("stack overflow".into());
        }
        let rt = self.tape.clone().ok_or("no Mixtape scripts are loaded")?;
        self.depth += 1;
        let r = crate::tape::run_method(self, host, &rt, m.slot, this.map(|i| Value::Instance(i.clone())), args);
        self.depth -= 1;
        r
    }

    pub(crate) fn call_value(&mut self, host: &mut dyn Host, f: &Value, this: Option<&Value>, args: Vec<Value>) -> R {
        match f {
            Value::Func(func) => match &**func {
                Func::Method { method, this } => self.run(host, *method, this.as_ref(), args),
                Func::Tape(t) => {
                    let rt = self.tape.clone().ok_or("no Mixtape scripts are loaded")?;
                    crate::tape::call_fn(self, host, &rt, t, args)
                }
            },
            Value::Native(n) => n(self, host, this, args),
            Value::Null => Err("called a null function".into()),
            Value::Host(h) => match host.call_self(self, *h, args)? {
                Some(v) => Ok(v),
                None => Err(format!("{} is not a function", host.describe(*h))),
            },
            other => Err(format!("{} is not a function", other.type_name())),
        }
    }

    fn bound_method(inst: &Rc<Instance>, name: &str) -> Option<Value> {
        let method = inst.class.find_method(name)?;
        Some(Value::Func(Rc::new(Func::Method { method, this: Some(inst.clone()) })))
    }

    pub(crate) fn call_method_inner(&mut self, host: &mut dyn Host, obj: &Value, name: &str, args: Vec<Value>) -> R {
        match obj {
            Value::Instance(inst) => {
                if let Some(m) = inst.class.find_method(name) {
                    return self.run(host, m, Some(inst), args);
                }
                let field = inst.fields.borrow().get(name).cloned();
                if let Some(f) = field {
                    return self.call_value(host, &f, Some(obj), args);
                }
                // Polymod's scripted-class reflection: scriptCall(name, args), scriptGet, scriptSet.
                match name {
                    "scriptCall" => {
                        let method = args.first().map(|v| v.to_string()).unwrap_or_default();
                        let list = match args.get(1) {
                            Some(Value::Array(a)) => a.borrow().clone(),
                            _ => vec![],
                        };
                        return self.call_method_inner(host, obj, &method, list);
                    }
                    "scriptGet" => {
                        let f = args.first().map(|v| v.to_string()).unwrap_or_default();
                        return self.get_field(host, obj, &f, true);
                    }
                    "scriptSet" => {
                        let f = args.first().map(|v| v.to_string()).unwrap_or_default();
                        let v = args.get(1).cloned().unwrap_or(Value::Null);
                        self.set_field(host, obj, &f, v.clone())?;
                        return Ok(v);
                    }
                    _ => {}
                }
                let base = inst.base.borrow().clone();
                if let Value::Host(h) = base {
                    return self.host_call(host, h, name, args);
                }
                Err(format!("{} has no method {name}", inst.class.name))
            }
            Value::Host(h) => self.host_call(host, *h, name, args),
            Value::Object(_) => {
                let f = obj.field(name).ok_or_else(|| format!("object has no method {name}"))?;
                self.call_value(host, &f, Some(obj), args)
            }
            Value::Class(c) => {
                let f = c.find_static(name).ok_or_else(|| format!("{} has no static {name}", c.name))?;
                self.call_value(host, &f, None, args)
            }
            Value::Null => Err(format!("called {name} on null")),
            _ => crate::builtins::method(self, host, obj, name, args),
        }
    }

    fn host_call(&mut self, host: &mut dyn Host, h: HostRef, name: &str, args: Vec<Value>) -> R {
        match host.call(self, h, name, args.clone())? {
            Some(v) => Ok(v),
            None => {
                // A field holding a function (`animation.onFinish.add` style objects return values).
                match host.get(self, h, name)? {
                    Some(f @ (Value::Func(_) | Value::Native(_))) => self.call_value(host, &f, Some(&Value::Host(h)), args),
                    _ => Err(format!("no method {name} on {}", host.describe(h))),
                }
            }
        }
    }

    // --------------------------------------------------------------- fields

    /// Run `get_name()` / `set_name(v)` if `name` is a property of `inst` and
    /// this isn't already inside that accessor (where the raw field is meant).
    fn accessor(&mut self, host: &mut dyn Host, inst: &Rc<Instance>, name: &str, acc: Acc, v: Option<Value>) -> Option<R> {
        if !inst.class.has_accessor(name, acc) {
            return None;
        }
        let key = (Rc::as_ptr(inst) as usize, name.to_owned(), acc == Acc::Get);
        if self.in_accessor.contains(&key) {
            return None;
        }
        let m = format!("{}_{name}", if acc == Acc::Get { "get" } else { "set" });
        inst.class.find_method(&m)?;
        self.in_accessor.push(key.clone());
        let r = self.call_method_inner(host, &Value::Instance(inst.clone()), &m, v.into_iter().collect());
        self.in_accessor.retain(|k| *k != key);
        Some(r)
    }

    pub(crate) fn get_field(&mut self, host: &mut dyn Host, obj: &Value, name: &str, safe: bool) -> R {
        match obj {
            Value::Null if safe => Ok(Value::Null),
            Value::Null => Err(format!("read .{name} of null")),
            Value::Instance(inst) => {
                if let Some(r) = self.accessor(host, inst, name, Acc::Get, None) {
                    return r;
                }
                if let Some(v) = inst.fields.borrow().get(name) {
                    return Ok(v.clone());
                }
                if let Some(m) = Self::bound_method(inst, name) {
                    return Ok(m);
                }
                let base = inst.base.borrow().clone();
                if let Value::Host(h) = base {
                    if let Some(v) = host.get(self, h, name)? {
                        return Ok(v);
                    }
                    return Err(format!("no field {name} on {} ({})", inst.class.name, host.describe(h)));
                }
                Err(format!("{} has no field {name}", inst.class.name))
            }
            Value::Host(h) => match host.get(self, *h, name)? {
                Some(v) => Ok(v),
                None => Err(format!("no field {name} on {}", host.describe(*h))),
            },
            Value::Object(_) => Ok(obj.field(name).unwrap_or(Value::Null)),
            Value::Class(c) => c.find_static(name).ok_or_else(|| format!("{} has no static {name}", c.name)),
            // `Reflect.getProperty` on a number or bool: null, not an error.
            Value::Int(_) | Value::Float(_) | Value::Bool(_) => Ok(crate::builtins::field(obj, name).unwrap_or(Value::Null)),
            _ => crate::builtins::field(obj, name).ok_or_else(|| format!("{} has no field {name}", obj.type_name())),
        }
    }

    pub(crate) fn set_field(&mut self, host: &mut dyn Host, obj: &Value, name: &str, v: Value) -> Result<(), String> {
        match obj {
            Value::Instance(inst) => {
                if let Some(r) = self.accessor(host, inst, name, Acc::Set, Some(v.clone())) {
                    return r.map(|_| ());
                }
                if let Some(slot) = inst.fields.borrow_mut().get_mut(name) {
                    *slot = v;
                    return Ok(());
                }
                let base = inst.base.borrow().clone();
                if let Value::Host(h) = base {
                    // A field the engine object doesn't take stays on the script object.
                    if !host.set(self, h, name, v.clone())? {
                        inst.fields.borrow_mut().insert(name.into(), v);
                    }
                    return Ok(());
                }
                inst.fields.borrow_mut().insert(name.into(), v);
                Ok(())
            }
            Value::Host(h) => {
                if !host.set(self, *h, name, v)? {
                    let msg = format!("can't set {name} on {}", host.describe(*h));
                    self.warn_once(msg);
                }
                Ok(())
            }
            Value::Object(_) => {
                obj.set_field(name, v);
                Ok(())
            }
            Value::Class(c) => {
                if !c.set_static(name, &v) {
                    c.statics.borrow_mut().insert(name.into(), v);
                }
                Ok(())
            }
            Value::Null => Err(format!("set .{name} of null")),
            other => Err(format!("can't set .{name} on {}", other.type_name())),
        }
    }

    pub(crate) fn get_index(&mut self, obj: &Value, idx: &Value) -> R {
        Ok(match obj {
            Value::Array(a) => {
                let i = idx.i();
                a.borrow().get(i as usize).filter(|_| i >= 0).cloned().unwrap_or(Value::Null)
            }
            Value::Map(m) => m.borrow().get(idx).cloned().unwrap_or(Value::Null),
            Value::Str(s) => s.chars().nth(idx.i() as usize).map(|c| Value::from(c.to_string())).unwrap_or(Value::Null),
            Value::Object(_) => obj.field(&idx.to_string()).unwrap_or(Value::Null),
            Value::Null => return Err("indexed null".into()),
            other => return Err(format!("can't index {}", other.type_name())),
        })
    }

    pub(crate) fn set_index(&mut self, obj: &Value, idx: Value, v: Value) -> Result<(), String> {
        match obj {
            Value::Array(a) => {
                let i = idx.i().max(0) as usize;
                let mut a = a.borrow_mut();
                if i >= a.len() {
                    a.resize(i + 1, Value::Null);
                }
                a[i] = v;
            }
            Value::Map(m) => m.borrow_mut().set(idx, v),
            Value::Object(_) => {
                obj.set_field(&idx.to_string(), v);
            }
            other => return Err(format!("can't index-assign {}", other.type_name())),
        }
        Ok(())
    }

    /// A name a script object doesn't have (in the original Haxe it was a
    /// bare `name`): its class's statics, another class, a Haxe built-in or
    /// an engine global.
    pub(crate) fn lookup_bare(&mut self, host: &mut dyn Host, inst: &Rc<Instance>, name: &str) -> Option<Value> {
        if let Some(v) = inst.class.find_static(name) {
            return Some(v);
        }
        if let Some(c) = self.classes.get(name) {
            return Some(Value::Class(c.clone()));
        }
        if let Some(v) = self.builtins.get(name) {
            return Some(v.clone());
        }
        host.global(self, name, None)
    }

    /// `super.name(args)` in a method of `cls`: the parent script class's
    /// method, else the engine's (missing ones do nothing).
    pub(crate) fn super_call(&mut self, host: &mut dyn Host, inst: &Rc<Instance>, cls: &Rc<ScriptClass>, name: &str, args: Vec<Value>) -> R {
        let parent = cls.parent.borrow().clone();
        if let Some(m) = parent.and_then(|p| p.find_method(name)) {
            return self.run(host, m, Some(inst), args);
        }
        match inst.base_ref() {
            Some(h) => Ok(host.call(self, h, name, args)?.unwrap_or(Value::Null)),
            None => Ok(Value::Null),
        }
    }

    pub(crate) fn super_field(&mut self, host: &mut dyn Host, inst: &Rc<Instance>, name: &str) -> R {
        match inst.base_ref() {
            Some(h) => Ok(host.get(self, h, name)?.unwrap_or(Value::Null)),
            None => Ok(Value::Null),
        }
    }

    pub fn is_type(&mut self, host: &mut dyn Host, v: &Value, ty: &str) -> bool {
        match (v, ty) {
            (Value::Null, _) => false,
            (_, "Dynamic") => true,
            (Value::Int(_), "Int" | "Float") | (Value::Float(_), "Float") | (Value::Bool(_), "Bool") | (Value::Str(_), "String") | (Value::Array(_), "Array") => true,
            (Value::Map(_), "Map" | "IMap" | "StringMap" | "IntMap") => true,
            (Value::Func(_) | Value::Native(_), "Function") => true,
            (Value::Enum(e, _), t) => &**e == t,
            (Value::Instance(i), t) => {
                if i.class.is_a(t) {
                    return true;
                }
                let b = i.base.borrow().clone();
                !b.is_null() && host.is_type(self, &b, t)
            }
            (Value::Host(_), t) => host.is_type(self, v, t),
            // An object standing for an engine screen (`{__state: "OptionsState"}`).
            (Value::Object(_), t) => host.is_type(self, v, t),
            _ => false,
        }
    }

    /// The (key, value) pairs a `for` walks.
    pub(crate) fn iterate(&mut self, host: &mut dyn Host, v: &Value) -> Result<Vec<(Value, Value)>, String> {
        Ok(match v {
            Value::Array(a) => a.borrow().iter().enumerate().map(|(i, x)| (Value::Int(i as i64), x.clone())).collect(),
            Value::Map(m) => {
                let m = m.borrow();
                m.keys.iter().cloned().zip(m.values.iter().cloned()).collect()
            }
            Value::Str(s) => s.chars().enumerate().map(|(i, c)| (Value::Int(i as i64), Value::from(c.to_string()))).collect(),
            Value::Object(o) => o.borrow().iter().map(|(k, v)| (Value::Str(k.clone()), v.clone())).collect(),
            Value::Host(h) => match host.iterate(self, *h) {
                Some(items) => items.into_iter().enumerate().map(|(i, x)| (Value::Int(i as i64), x)).collect(),
                None => return Err(format!("can't iterate {}", host.describe(*h))),
            },
            Value::Instance(i) => {
                let b = i.base.borrow().clone();
                match b {
                    Value::Host(_) => return self.iterate(host, &b),
                    _ => {
                        // A group-like instance walks its `members` (FlxTypedGroup).
                        let m = i.fields.borrow().get("members").cloned();
                        match m {
                            Some(m @ Value::Array(_)) => return self.iterate(host, &m),
                            _ => return Err("can't iterate a script instance".into()),
                        }
                    }
                }
            }
            Value::Null => return Err("iterated null".into()),
            other => return Err(format!("can't iterate {}", other.type_name())),
        })
    }
}

/// An error as the engine logs it.
fn clean(e: String) -> String {
    e.trim_start_matches('@').to_owned()
}

/// `ScriptedModule`, `ScriptedSongEvent` and the like are the classes Polymod
/// makes for scripts to extend; extending one is extending the game class.
/// (The scripted screens and strumline keep their names: the host tells them
/// apart by them.)
fn unscripted(base: &Rc<str>) -> Rc<str> {
    const SAME: [&str; 19] = [
        "Module", "SongEvent", "NoteStyle", "Song", "Stage", "Level", "Conversation", "DialogueBox", "Speaker", "PlayableCharacter", "FreeplayStyle", "Album",
        "Bopper", "BaseCharacter", "SparrowCharacter", "MultiSparrowCharacter", "PackerCharacter", "AnimateAtlasCharacter", "FunkinSprite",
    ];
    match base.strip_prefix("Scripted") {
        Some(rest) if SAME.contains(&rest) => rest.into(),
        _ => base.clone(),
    }
}
