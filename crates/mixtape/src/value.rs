//! Runtime values.
//!
//! Numbers, booleans, strings and `none` are plain values. Lists, maps and
//! struct instances are shared: copying one into another variable gives a
//! second name for the same thing (`.clone()` makes a separate copy).

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use crate::vm::{Closure, Native};

/// An engine object (a sprite, the camera, a sound): opaque to scripts, the
/// [`Host`](crate::Host) reads and changes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HostRef {
    pub kind: u32,
    pub id: u64,
}

#[derive(Clone, Default)]
pub enum Value {
    #[default]
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(Rc<str>),
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<Map>>),
    /// `start..end` (end not included; `a..=b` is stored as `a..b+1`).
    Range(i64, i64),
    Func(Rc<Closure>),
    Native(Rc<Native>),
    Struct(Rc<Instance>),
    Variant(Rc<VariantValue>),
    /// A struct or enum type itself (`Point` in `Point::new()`).
    Type(Rc<TypeDef>),
    Host(HostRef),
    /// A value that belongs to the embedding engine (its own objects, lists,
    /// functions): the [`Host`](crate::Host) works with it.
    Foreign(Rc<dyn Foreign>),
    /// A `for` loop's position (never seen by scripts).
    Iter(Rc<RefCell<IterState>>),
}

/// An engine value carried by a script.
pub trait Foreign: std::any::Any {
    fn as_any(&self) -> &dyn std::any::Any;
    /// `==` between two engine values.
    fn same(&self, other: &dyn Foreign) -> bool;
    /// What `type_of` says.
    fn type_name(&self) -> String {
        "object".into()
    }
    /// How `print` shows it.
    fn show(&self) -> String {
        "<object>".into()
    }
    /// Does it count as `none` (an engine's inert stand-in for something missing)?
    fn is_none(&self) -> bool {
        false
    }
}

pub enum IterState {
    Range(i64, i64),
    List(Rc<RefCell<Vec<Value>>>, usize),
    /// A map's keys, captured when the loop starts.
    Map(Rc<RefCell<Map>>, Vec<MapKey>, usize),
    Chars(Vec<char>, usize),
    Done,
}

/// A struct or enum declaration, with the methods its `impl` blocks add.
pub struct TypeDef {
    pub name: Rc<str>,
    pub kind: TypeKind,
    pub methods: RefCell<HashMap<Rc<str>, Value>>,
}

pub enum TypeKind {
    Struct { fields: Vec<Rc<str>> },
    Enum { variants: Vec<(Rc<str>, usize)> },
}

impl TypeDef {
    pub fn field_index(&self, name: &str) -> Option<usize> {
        match &self.kind {
            TypeKind::Struct { fields } => fields.iter().position(|f| &**f == name),
            TypeKind::Enum { .. } => None,
        }
    }

    pub fn fields(&self) -> &[Rc<str>] {
        match &self.kind {
            TypeKind::Struct { fields } => fields,
            TypeKind::Enum { .. } => &[],
        }
    }

    pub fn variants(&self) -> &[(Rc<str>, usize)] {
        match &self.kind {
            TypeKind::Enum { variants } => variants,
            TypeKind::Struct { .. } => &[],
        }
    }
}

pub struct Instance {
    pub ty: Rc<TypeDef>,
    pub fields: RefCell<Vec<Value>>,
}

pub struct VariantValue {
    pub ty: Rc<TypeDef>,
    pub index: usize,
    pub payload: Vec<Value>,
}

/// What can be a map key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MapKey {
    Bool(bool),
    Int(i64),
    Str(Rc<str>),
}

impl MapKey {
    pub fn from_value(v: &Value) -> Result<MapKey, String> {
        Ok(match v {
            Value::Bool(b) => MapKey::Bool(*b),
            Value::Int(i) => MapKey::Int(*i),
            // 2.0 and 2 are one key, as they are equal.
            Value::Float(f) if f.fract() == 0.0 && f.abs() < 9e15 => MapKey::Int(*f as i64),
            Value::Str(s) => MapKey::Str(s.clone()),
            other => return Err(format!("a {} can't be a map key (use a string, an int or a bool)", other.type_name())),
        })
    }

    pub fn to_value(&self) -> Value {
        match self {
            MapKey::Bool(b) => Value::Bool(*b),
            MapKey::Int(i) => Value::Int(*i),
            MapKey::Str(s) => Value::Str(s.clone()),
        }
    }
}

/// A map that keeps its keys in the order they were added.
#[derive(Default, Clone)]
pub struct Map {
    keys: Vec<MapKey>,
    values: Vec<Value>,
    index: HashMap<MapKey, usize>,
}

impl Map {
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn get(&self, k: &MapKey) -> Option<&Value> {
        self.index.get(k).map(|&i| &self.values[i])
    }

    pub fn get_str(&self, k: &str) -> Option<&Value> {
        self.get(&MapKey::Str(k.into()))
    }

    pub fn insert(&mut self, k: MapKey, v: Value) -> Option<Value> {
        if let Some(&i) = self.index.get(&k) {
            return Some(std::mem::replace(&mut self.values[i], v));
        }
        self.index.insert(k.clone(), self.keys.len());
        self.keys.push(k);
        self.values.push(v);
        None
    }

    pub fn remove(&mut self, k: &MapKey) -> Option<Value> {
        let i = self.index.remove(k)?;
        self.keys.remove(i);
        let v = self.values.remove(i);
        for (j, key) in self.keys.iter().enumerate().skip(i) {
            self.index.insert(key.clone(), j);
        }
        Some(v)
    }

    pub fn keys(&self) -> &[MapKey] {
        &self.keys
    }

    pub fn values(&self) -> &[Value] {
        &self.values
    }

    pub fn iter(&self) -> impl Iterator<Item = (&MapKey, &Value)> {
        self.keys.iter().zip(self.values.iter())
    }
}

impl Value {
    pub fn str(s: &str) -> Value {
        Value::Str(s.into())
    }

    pub fn list(items: Vec<Value>) -> Value {
        Value::List(Rc::new(RefCell::new(items)))
    }

    pub fn map(m: Map) -> Value {
        Value::Map(Rc::new(RefCell::new(m)))
    }

    /// The name of the value's type, as scripts write it.
    pub fn type_name(&self) -> String {
        match self {
            Value::None => "none".into(),
            Value::Bool(_) => "bool".into(),
            Value::Int(_) => "int".into(),
            Value::Float(_) => "float".into(),
            Value::Str(_) => "string".into(),
            Value::List(_) => "list".into(),
            Value::Map(_) => "map".into(),
            Value::Range(..) => "range".into(),
            Value::Func(_) | Value::Native(_) => "fn".into(),
            Value::Struct(i) => i.ty.name.to_string(),
            Value::Variant(v) => v.ty.name.to_string(),
            Value::Type(_) => "type".into(),
            Value::Host(_) => "object".into(),
            Value::Foreign(f) => f.type_name(),
            Value::Iter(_) => "iterator".into(),
        }
    }

    /// Does the value fit a type annotation (`int`, `float`, `Point`, `any`, ...)?
    pub fn is_type(&self, name: &str) -> bool {
        match name {
            "any" => true,
            "number" => matches!(self, Value::Int(_) | Value::Float(_)),
            "fn" => matches!(self, Value::Func(_) | Value::Native(_)),
            "object" => matches!(self, Value::Host(_) | Value::Foreign(_)),
            _ => self.type_name() == name,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn is_none(&self) -> bool {
        match self {
            Value::None => true,
            Value::Foreign(f) => f.is_none(),
            _ => false,
        }
    }

    /// Value equality: numbers by value (`1 == 1.0`), lists, maps, structs
    /// and variants by their contents, functions and objects by identity.
    pub fn equals(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::None, Value::None) => true,
            (Value::None, Value::Foreign(f)) | (Value::Foreign(f), Value::None) => f.is_none(),
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Int(_) | Value::Float(_), Value::Int(_) | Value::Float(_)) => self.as_f64() == other.as_f64(),
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::List(a), Value::List(b)) => Rc::ptr_eq(a, b) || {
                let (a, b) = (a.borrow(), b.borrow());
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.equals(y))
            },
            (Value::Map(a), Value::Map(b)) => Rc::ptr_eq(a, b) || {
                let (a, b) = (a.borrow(), b.borrow());
                a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| v.equals(w)))
            },
            (Value::Range(a, b), Value::Range(c, d)) => a == c && b == d,
            (Value::Func(a), Value::Func(b)) => Rc::ptr_eq(a, b),
            (Value::Native(a), Value::Native(b)) => Rc::ptr_eq(a, b),
            (Value::Struct(a), Value::Struct(b)) => Rc::ptr_eq(a, b) || {
                Rc::ptr_eq(&a.ty, &b.ty) && {
                    let (x, y) = (a.fields.borrow(), b.fields.borrow());
                    x.iter().zip(y.iter()).all(|(p, q)| p.equals(q))
                }
            },
            (Value::Variant(a), Value::Variant(b)) => Rc::ptr_eq(&a.ty, &b.ty) && a.index == b.index && a.payload.iter().zip(b.payload.iter()).all(|(p, q)| p.equals(q)),
            (Value::Type(a), Value::Type(b)) => Rc::ptr_eq(a, b),
            (Value::Host(a), Value::Host(b)) => a == b,
            (Value::Foreign(a), Value::Foreign(b)) => Rc::ptr_eq(a, b) || a.same(&**b),
            _ => false,
        }
    }

    /// A separate copy of a list, map or struct (one level deep: the items
    /// themselves are shared).
    pub fn shallow_clone(&self) -> Value {
        match self {
            Value::List(l) => Value::list(l.borrow().clone()),
            Value::Map(m) => Value::map(m.borrow().clone()),
            Value::Struct(i) => Value::Struct(Rc::new(Instance { ty: i.ty.clone(), fields: RefCell::new(i.fields.borrow().clone()) })),
            v => v.clone(),
        }
    }

    fn write(&self, f: &mut fmt::Formatter<'_>, nested: bool, depth: usize) -> fmt::Result {
        if depth > 16 {
            return f.write_str("...");
        }
        match self {
            Value::None => f.write_str("none"),
            Value::Bool(b) => write!(f, "{b}"),
            Value::Int(i) => write!(f, "{i}"),
            Value::Float(x) => {
                if x.is_finite() && x.fract() == 0.0 && x.abs() < 1e16 {
                    write!(f, "{x:.1}")
                } else {
                    write!(f, "{x}")
                }
            }
            Value::Str(s) => {
                if nested {
                    write!(f, "{s:?}")
                } else {
                    f.write_str(s)
                }
            }
            Value::List(l) => {
                f.write_str("[")?;
                for (i, v) in l.borrow().iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    v.write(f, true, depth + 1)?;
                }
                f.write_str("]")
            }
            Value::Map(m) => {
                f.write_str("#{")?;
                for (i, (k, v)) in m.borrow().iter().enumerate() {
                    f.write_str(if i > 0 { ", " } else { " " })?;
                    k.to_value().write(f, true, depth + 1)?;
                    f.write_str(": ")?;
                    v.write(f, true, depth + 1)?;
                }
                f.write_str(if m.borrow().is_empty() { "}" } else { " }" })
            }
            Value::Range(a, b) => write!(f, "{a}..{b}"),
            Value::Func(c) => write!(f, "<fn {}>", c.proto.name),
            Value::Native(n) => write!(f, "<fn {}>", n.name),
            Value::Struct(i) => {
                write!(f, "{} {{", i.ty.name)?;
                for (n, (name, v)) in i.ty.fields().iter().zip(i.fields.borrow().iter()).enumerate() {
                    f.write_str(if n > 0 { ", " } else { " " })?;
                    write!(f, "{name}: ")?;
                    v.write(f, true, depth + 1)?;
                }
                f.write_str(if i.ty.fields().is_empty() { "}" } else { " }" })
            }
            Value::Variant(v) => {
                write!(f, "{}::{}", v.ty.name, v.ty.variants()[v.index].0)?;
                if !v.payload.is_empty() {
                    f.write_str("(")?;
                    for (i, p) in v.payload.iter().enumerate() {
                        if i > 0 {
                            f.write_str(", ")?;
                        }
                        p.write(f, true, depth + 1)?;
                    }
                    f.write_str(")")?;
                }
                Ok(())
            }
            Value::Type(t) => write!(f, "{}", t.name),
            Value::Host(h) => write!(f, "<object {}:{}>", h.kind, h.id),
            Value::Foreign(x) => f.write_str(&x.show()),
            Value::Iter(_) => f.write_str("<iterator>"),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, false, 0)
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, true, 0)
    }
}

impl From<i64> for Value {
    fn from(v: i64) -> Self {
        Value::Int(v)
    }
}

impl From<i32> for Value {
    fn from(v: i32) -> Self {
        Value::Int(v as i64)
    }
}

impl From<f64> for Value {
    fn from(v: f64) -> Self {
        Value::Float(v)
    }
}

impl From<bool> for Value {
    fn from(v: bool) -> Self {
        Value::Bool(v)
    }
}

impl From<&str> for Value {
    fn from(v: &str) -> Self {
        Value::Str(v.into())
    }
}

impl From<String> for Value {
    fn from(v: String) -> Self {
        Value::Str(v.into())
    }
}
