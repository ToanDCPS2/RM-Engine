//! Operators, iteration, and the built-in functions and methods.

use std::cell::Cell;
use std::rc::Rc;

use crate::error::Error;
use crate::value::{IterState, Map, MapKey, Value};
use crate::vm::{Ctx, Op, Vm};

type R<T> = Result<T, Error>;

// ------------------------------------------------------------------ operators

/// How an arithmetic or comparison operator is written.
pub(crate) fn op_symbol(op: Op) -> &'static str {
    match op {
        Op::Add => "+",
        Op::Sub => "-",
        Op::Mul => "*",
        Op::Div => "/",
        Op::Rem => "%",
        Op::Lt => "<",
        Op::Le => "<=",
        Op::Gt => ">",
        Op::Ge => ">=",
        _ => "?",
    }
}

pub fn binary(op: Op, a: &Value, b: &Value) -> R<Value> {
    use Value::*;
    let name = op_symbol(op);
    match (a, b) {
        (Int(x), Int(y)) => {
            let (x, y) = (*x, *y);
            let too_big = || Error::msg("this number got too big").help("use floats (like `1.0`) for very large numbers");
            Ok(match op {
                Op::Add => Int(x.checked_add(y).ok_or_else(too_big)?),
                Op::Sub => Int(x.checked_sub(y).ok_or_else(too_big)?),
                Op::Mul => Int(x.checked_mul(y).ok_or_else(too_big)?),
                Op::Div | Op::Rem => {
                    if y == 0 {
                        return Err(Error::msg("can't divide by zero"));
                    }
                    if op == Op::Div {
                        Int(x.wrapping_div(y))
                    } else {
                        Int(x.wrapping_rem(y))
                    }
                }
                Op::Lt => Bool(x < y),
                Op::Le => Bool(x <= y),
                Op::Gt => Bool(x > y),
                Op::Ge => Bool(x >= y),
                _ => unreachable!(),
            })
        }
        (Int(_) | Float(_), Int(_) | Float(_)) => {
            let (x, y) = (a.as_f64().unwrap_or(0.0), b.as_f64().unwrap_or(0.0));
            Ok(match op {
                Op::Add => Float(x + y),
                Op::Sub => Float(x - y),
                Op::Mul => Float(x * y),
                Op::Div => Float(x / y),
                Op::Rem => Float(x % y),
                Op::Lt => Bool(x < y),
                Op::Le => Bool(x <= y),
                Op::Gt => Bool(x > y),
                Op::Ge => Bool(x >= y),
                _ => unreachable!(),
            })
        }
        (Str(x), Str(y)) => match op {
            Op::Add => {
                let mut s = String::with_capacity(x.len() + y.len());
                s.push_str(x);
                s.push_str(y);
                Ok(Str(s.into()))
            }
            Op::Lt => Ok(Bool(x < y)),
            Op::Le => Ok(Bool(x <= y)),
            Op::Gt => Ok(Bool(x > y)),
            Op::Ge => Ok(Bool(x >= y)),
            _ => Err(Error::msg(format!("can't use `{name}` on strings"))),
        },
        (List(x), List(y)) if op == Op::Add => {
            let mut v = x.borrow().clone();
            v.extend(y.borrow().iter().cloned());
            Ok(Value::list(v))
        }
        // `"score: " + 10`: the other side is written out, as in most scripting languages.
        (Str(x), other) if op == Op::Add => Ok(Str(format!("{x}{other}").into())),
        (other, Str(y)) if op == Op::Add => Ok(Str(format!("{other}{y}").into())),
        (None, _) | (_, None) => Err(Error::msg(format!("can't use `{name}` with `none`")).help("one side has no value yet: check for `none` first")),
        _ => Err(Error::msg(format!("can't use `{name}` on {} and {}", article(a), article(b)))),
    }
}

fn article(v: &Value) -> String {
    let t = v.type_name();
    match t.as_str() {
        "int" | "object" | "iterator" => format!("an {t}"),
        "none" => "none".into(),
        _ => format!("a {t}"),
    }
}

fn list_index(len: usize, i: &Value) -> R<usize> {
    let Value::Int(i) = i else {
        return Err(Error::msg(format!("list positions are whole numbers, not {}", article(i))).help("convert with `.to_int()`"));
    };
    if *i < 0 {
        return Err(Error::msg(format!("list positions start at 0, so {i} isn't one")).help("the last item is `list[list.len() - 1]`, or use `list.last()`"));
    }
    let i = *i as usize;
    if i >= len {
        return Err(Error::msg(format!("position {i} is past the end of the list (it has {len} item{})", if len == 1 { "" } else { "s" })).help("positions go from 0 to len() - 1; `.get(i)` gives `none` instead of an error"));
    }
    Ok(i)
}

pub fn index(obj: &Value, i: &Value) -> R<Value> {
    match obj {
        Value::List(l) => {
            let l = l.borrow();
            Ok(l[list_index(l.len(), i)?].clone())
        }
        Value::Map(m) => {
            let k = MapKey::from_value(i).map_err(Error::msg)?;
            match m.borrow().get(&k) {
                Some(v) => Ok(v.clone()),
                None => Err(Error::msg(format!("the map has no key {i:?}")).help("use `.get(key)` to get `none` for a missing key, or check with `.contains_key(key)`")),
            }
        }
        Value::Str(s) => {
            let chars: Vec<char> = s.chars().collect();
            Ok(Value::Str(chars[list_index(chars.len(), i)?].to_string().into()))
        }
        Value::None => Err(Error::msg("can't take an item of `none`")),
        other => Err(Error::msg(format!("can't take items out of {} with `[...]`", article(other)))),
    }
}

pub fn set_index(obj: &Value, i: &Value, v: Value) -> R<()> {
    match obj {
        Value::List(l) => {
            let mut l = l.borrow_mut();
            let at = list_index(l.len(), i)?;
            l[at] = v;
            Ok(())
        }
        Value::Map(m) => {
            let k = MapKey::from_value(i).map_err(Error::msg)?;
            m.borrow_mut().insert(k, v);
            Ok(())
        }
        Value::Str(_) => Err(Error::msg("strings can't be changed in place").help("build a new one, like `s = s.replace(\"a\", \"b\")`")),
        other => Err(Error::msg(format!("can't set items of {}", article(other)))),
    }
}

// ------------------------------------------------------------------ iteration

pub fn iter_of(v: Value) -> R<IterState> {
    Ok(match v {
        Value::Range(a, b) => IterState::Range(a, b),
        Value::List(l) => IterState::List(l, 0),
        Value::Map(m) => {
            let keys = m.borrow().keys().to_vec();
            IterState::Map(m, keys, 0)
        }
        Value::Str(s) => IterState::Chars(s.chars().collect(), 0),
        Value::Int(n) => return Err(Error::msg(format!("can't loop over a number")).help(format!("loop over a range: `for i in 0..{n}`"))),
        other => return Err(Error::msg(format!("can't loop over {}", article(&other))).help("loop over a list, a map, a string or a range like `0..10`")),
    })
}

pub fn iter_next(it: &mut IterState) -> Option<Value> {
    match it {
        IterState::Range(a, b) => {
            if *a < *b {
                *a += 1;
                Some(Value::Int(*a - 1))
            } else {
                None
            }
        }
        IterState::List(l, i) => {
            let v = l.borrow().get(*i).cloned();
            *i += 1;
            v
        }
        IterState::Map(m, keys, i) => loop {
            let k = keys.get(*i)?.clone();
            *i += 1;
            // Skip keys removed during the loop.
            if let Some(v) = m.borrow().get(&k) {
                return Some(Value::list(vec![k.to_value(), v.clone()]));
            }
        },
        IterState::Chars(c, i) => {
            let v = c.get(*i).map(|ch| Value::Str(ch.to_string().into()));
            *i += 1;
            v
        }
        IterState::Done => None,
    }
}

// -------------------------------------------------------------------- methods

pub enum MethodResult {
    Value(Value),
    /// Call this function with the same arguments.
    Call(Value),
}

const STR_METHODS: &[&str] = &["len", "is_empty", "to_upper", "to_lower", "trim", "contains", "starts_with", "ends_with", "split", "replace", "to_int", "to_float", "to_string", "chars", "repeat", "find", "slice", "lines", "clone"];
const LIST_METHODS: &[&str] = &[
    "len", "is_empty", "push", "pop", "insert", "remove", "contains", "index_of", "first", "last", "get", "sort", "sort_by", "reverse", "join", "map", "filter", "find", "any", "all", "for_each", "sum", "min", "max", "enumerate", "slice", "clear", "extend", "clone", "to_string", "random", "shuffle", "count",
];
const MAP_METHODS: &[&str] = &["len", "is_empty", "get", "insert", "remove", "contains_key", "keys", "values", "entries", "clear", "clone", "to_string"];
const NUM_METHODS: &[&str] = &["abs", "min", "max", "clamp", "floor", "ceil", "round", "sqrt", "pow", "to_int", "to_float", "to_string", "sin", "cos", "lerp", "sign", "is_nan"];

pub fn has_method(v: &Value, name: &str) -> bool {
    let list: &[&str] = match v {
        Value::Str(_) => STR_METHODS,
        Value::List(_) => LIST_METHODS,
        Value::Map(_) => MAP_METHODS,
        Value::Int(_) | Value::Float(_) => NUM_METHODS,
        _ => &["to_string"],
    };
    list.contains(&name)
}

fn want_args(name: &str, args: &[Value], n: usize) -> R<()> {
    if args.len() != n {
        return Err(Error::msg(format!("`.{name}()` takes {n} argument{}, but {} {} given", if n == 1 { "" } else { "s" }, args.len(), if args.len() == 1 { "was" } else { "were" })));
    }
    Ok(())
}

fn num(v: &Value, what: &str) -> R<f64> {
    v.as_f64().ok_or_else(|| Error::msg(format!("{what} should be a number, but it's {}", article(v))))
}

fn int(v: &Value, what: &str) -> R<i64> {
    match v {
        Value::Int(i) => Ok(*i),
        other => Err(Error::msg(format!("{what} should be a whole number, but it's {}", article(other)))),
    }
}

fn string(v: &Value, what: &str) -> R<Rc<str>> {
    match v {
        Value::Str(s) => Ok(s.clone()),
        other => Err(Error::msg(format!("{what} should be a string, but it's {}", article(other))).help("convert with `.to_string()`")),
    }
}

fn want_bool(v: Value, what: &str) -> R<bool> {
    match v {
        Value::Bool(b) => Ok(b),
        other => Err(Error::msg(format!("{what} should give true or false, but gave {}", article(&other)))),
    }
}

fn unknown_method(v: &Value, name: &str) -> Error {
    let list: &[&str] = match v {
        Value::Str(_) => STR_METHODS,
        Value::List(_) => LIST_METHODS,
        Value::Map(_) => MAP_METHODS,
        Value::Int(_) | Value::Float(_) => NUM_METHODS,
        _ => &["to_string"],
    };
    let mut e = Error::msg(format!("{} has no method called `{name}`", article(v)));
    if let Some(c) = crate::error::closest(name, list.iter().copied()) {
        e = e.help(format!("did you mean `.{c}()`?"));
    } else if matches!(v, Value::None) {
        e = e.help("this value is `none`: check it first with `if x != none { ... }`");
    }
    e
}

pub fn method(ctx: &mut Ctx, obj: &Value, name: &str, args: &[Value]) -> R<MethodResult> {
    use MethodResult::Value as V;
    if name == "to_string" && !matches!(obj, Value::Map(_)) {
        want_args(name, args, 0)?;
        return Ok(V(Value::Str(obj.to_string().into())));
    }
    if name == "clone" {
        return Ok(V(obj.shallow_clone()));
    }
    match obj {
        Value::Str(s) => str_method(s, name, args).map(V),
        Value::List(_) => list_method(ctx, obj, name, args).map(V),
        Value::Map(m) => {
            // A namespace: a map whose entry is a function.
            if !MAP_METHODS.contains(&name) {
                if let Some(f @ (Value::Func(_) | Value::Native(_))) = m.borrow().get_str(name).cloned() {
                    return Ok(MethodResult::Call(f));
                }
            }
            map_method(m, name, args).map(V)
        }
        Value::Int(_) | Value::Float(_) => num_method(obj, name, args).map(V),
        Value::Range(a, b) => match name {
            "len" => Ok(V(Value::Int((b - a).max(0)))),
            "contains" => {
                want_args(name, args, 1)?;
                let x = int(&args[0], "the value")?;
                Ok(V(Value::Bool(x >= *a && x < *b)))
            }
            "to_list" | "collect" => Ok(V(Value::list((*a..*b).map(Value::Int).collect()))),
            _ => Err(unknown_method(obj, name)),
        },
        _ => Err(unknown_method(obj, name)),
    }
}

fn str_method(s: &Rc<str>, name: &str, args: &[Value]) -> R<Value> {
    Ok(match name {
        "len" => Value::Int(s.chars().count() as i64),
        "is_empty" => Value::Bool(s.is_empty()),
        "to_upper" => Value::from(s.to_uppercase()),
        "to_lower" => Value::from(s.to_lowercase()),
        "trim" => Value::from(s.trim()),
        "contains" => {
            want_args(name, args, 1)?;
            Value::Bool(s.contains(&*string(&args[0], "the text to look for")?))
        }
        "starts_with" => {
            want_args(name, args, 1)?;
            Value::Bool(s.starts_with(&*string(&args[0], "the start")?))
        }
        "ends_with" => {
            want_args(name, args, 1)?;
            Value::Bool(s.ends_with(&*string(&args[0], "the end")?))
        }
        "split" => {
            want_args(name, args, 1)?;
            let sep = string(&args[0], "the separator")?;
            Value::list(if sep.is_empty() { s.chars().map(|c| Value::from(c.to_string())).collect() } else { s.split(&*sep).map(Value::from).collect() })
        }
        "lines" => Value::list(s.lines().map(Value::from).collect()),
        "replace" => {
            want_args(name, args, 2)?;
            Value::from(s.replace(&*string(&args[0], "the text to replace")?, &string(&args[1], "the new text")?))
        }
        "find" => {
            want_args(name, args, 1)?;
            let t = string(&args[0], "the text to find")?;
            match s.find(&*t) {
                Some(b) => Value::Int(s[..b].chars().count() as i64),
                None => Value::None,
            }
        }
        "slice" => {
            want_args(name, args, 2)?;
            let chars: Vec<char> = s.chars().collect();
            let (a, b) = slice_bounds(chars.len(), &args[0], &args[1])?;
            Value::from(chars[a..b].iter().collect::<String>())
        }
        "repeat" => {
            want_args(name, args, 1)?;
            let n = int(&args[0], "the count")?;
            Value::from(s.repeat(n.clamp(0, 1_000_000) as usize))
        }
        "chars" => Value::list(s.chars().map(|c| Value::from(c.to_string())).collect()),
        "to_int" => match s.trim().parse::<i64>() {
            Ok(i) => Value::Int(i),
            Err(_) => match s.trim().parse::<f64>() {
                Ok(f) => Value::Int(f as i64),
                Err(_) => Value::None,
            },
        },
        "to_float" => s.trim().parse::<f64>().map(Value::Float).unwrap_or(Value::None),
        _ => return Err(unknown_method(&Value::Str(s.clone()), name)),
    })
}

fn slice_bounds(len: usize, a: &Value, b: &Value) -> R<(usize, usize)> {
    let a = int(a, "the start")?.clamp(0, len as i64) as usize;
    let b = int(b, "the end")?.clamp(0, len as i64) as usize;
    Ok((a, b.max(a)))
}

/// A list's own method (for a host whose lists should have them too).
pub fn list_method(ctx: &mut Ctx, obj: &Value, name: &str, args: &[Value]) -> R<Value> {
    let Value::List(l) = obj else { return Err(unknown_method(obj, name)) };
    // Copy out before calling back into scripts (they may change the list).
    let items = || l.borrow().clone();
    Ok(match name {
        "len" => Value::Int(l.borrow().len() as i64),
        "is_empty" => Value::Bool(l.borrow().is_empty()),
        "push" => {
            want_args(name, args, 1)?;
            l.borrow_mut().push(args[0].clone());
            Value::None
        }
        "pop" => l.borrow_mut().pop().unwrap_or_default(),
        "insert" => {
            want_args(name, args, 2)?;
            let len = l.borrow().len();
            let i = int(&args[0], "the position")?;
            if i < 0 || i as usize > len {
                return Err(Error::msg(format!("can't insert at position {i} (the list has {len} items)")));
            }
            l.borrow_mut().insert(i as usize, args[1].clone());
            Value::None
        }
        "remove" => {
            want_args(name, args, 1)?;
            let len = l.borrow().len();
            let i = list_index(len, &args[0])?;
            l.borrow_mut().remove(i)
        }
        "clear" => {
            l.borrow_mut().clear();
            Value::None
        }
        "extend" => {
            want_args(name, args, 1)?;
            let Value::List(other) = &args[0] else { return Err(Error::msg("`.extend()` takes a list")) };
            let more = other.borrow().clone();
            l.borrow_mut().extend(more);
            Value::None
        }
        "contains" => {
            want_args(name, args, 1)?;
            Value::Bool(l.borrow().iter().any(|v| v.equals(&args[0])))
        }
        "index_of" => {
            want_args(name, args, 1)?;
            l.borrow().iter().position(|v| v.equals(&args[0])).map_or(Value::None, |i| Value::Int(i as i64))
        }
        "count" => {
            want_args(name, args, 1)?;
            Value::Int(l.borrow().iter().filter(|v| v.equals(&args[0])).count() as i64)
        }
        "first" => l.borrow().first().cloned().unwrap_or_default(),
        "last" => l.borrow().last().cloned().unwrap_or_default(),
        "get" => {
            want_args(name, args, 1)?;
            let i = int(&args[0], "the position")?;
            if i < 0 {
                Value::None
            } else {
                l.borrow().get(i as usize).cloned().unwrap_or_default()
            }
        }
        "slice" => {
            want_args(name, args, 2)?;
            let v = items();
            let (a, b) = slice_bounds(v.len(), &args[0], &args[1])?;
            Value::list(v[a..b].to_vec())
        }
        "reverse" => {
            l.borrow_mut().reverse();
            Value::None
        }
        "sort" => {
            let mut v = items();
            let mut err = None;
            v.sort_by(|a, b| match compare(a, b) {
                Ok(o) => o,
                Err(e) => {
                    err.get_or_insert(e);
                    std::cmp::Ordering::Equal
                }
            });
            if let Some(e) = err {
                return Err(e);
            }
            *l.borrow_mut() = v;
            Value::None
        }
        "sort_by" => {
            want_args(name, args, 1)?;
            // `list.sort_by(|a, b| a.time - b.time)` or a bool "a before b".
            let mut v = items();
            let mut err: Option<Error> = None;
            let f = args[0].clone();
            let mut keyed = Vec::with_capacity(v.len());
            std::mem::swap(&mut keyed, &mut v);
            let mut order: Vec<usize> = (0..keyed.len()).collect();
            order.sort_by(|&i, &j| {
                if err.is_some() {
                    return std::cmp::Ordering::Equal;
                }
                match ctx.call(&f, &[keyed[i].clone(), keyed[j].clone()]) {
                    Ok(Value::Int(n)) => n.cmp(&0),
                    Ok(Value::Float(x)) => x.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal),
                    Ok(Value::Bool(true)) => std::cmp::Ordering::Less,
                    Ok(Value::Bool(false)) => std::cmp::Ordering::Greater,
                    Ok(other) => {
                        err = Some(Error::msg(format!("the sort function should give a number, but gave {}", article(&other))));
                        std::cmp::Ordering::Equal
                    }
                    Err(e) => {
                        err = Some(e);
                        std::cmp::Ordering::Equal
                    }
                }
            });
            if let Some(e) = err {
                return Err(e);
            }
            *l.borrow_mut() = order.into_iter().map(|i| keyed[i].clone()).collect();
            Value::None
        }
        "join" => {
            want_args(name, args, 1)?;
            let sep = string(&args[0], "the separator")?;
            let parts: Vec<String> = l.borrow().iter().map(|v| v.to_string()).collect();
            Value::from(parts.join(&sep))
        }
        "map" => {
            want_args(name, args, 1)?;
            let mut out = Vec::new();
            for v in items() {
                out.push(ctx.call(&args[0], &[v])?);
            }
            Value::list(out)
        }
        "filter" => {
            want_args(name, args, 1)?;
            let mut out = Vec::new();
            for v in items() {
                if want_bool(ctx.call(&args[0], &[v.clone()])?, "the filter function")? {
                    out.push(v);
                }
            }
            Value::list(out)
        }
        "find" => {
            want_args(name, args, 1)?;
            for v in items() {
                if want_bool(ctx.call(&args[0], &[v.clone()])?, "the find function")? {
                    return Ok(v);
                }
            }
            Value::None
        }
        "any" | "all" => {
            want_args(name, args, 1)?;
            let any = name == "any";
            for v in items() {
                if want_bool(ctx.call(&args[0], &[v])?, "the function")? == any {
                    return Ok(Value::Bool(any));
                }
            }
            Value::Bool(!any)
        }
        "for_each" => {
            want_args(name, args, 1)?;
            for v in items() {
                ctx.call(&args[0], &[v])?;
            }
            Value::None
        }
        "enumerate" => Value::list(items().into_iter().enumerate().map(|(i, v)| Value::list(vec![Value::Int(i as i64), v])).collect()),
        "sum" => {
            let mut acc = Value::Int(0);
            for v in items() {
                acc = binary(Op::Add, &acc, &v)?;
            }
            acc
        }
        "min" | "max" => {
            let v = items();
            let mut best: Option<Value> = None;
            for x in v {
                best = Some(match best {
                    None => x,
                    Some(b) => {
                        let o = compare(&x, &b)?;
                        if (name == "min") == (o == std::cmp::Ordering::Less) {
                            x
                        } else {
                            b
                        }
                    }
                });
            }
            best.unwrap_or_default()
        }
        "random" => {
            let v = items();
            if v.is_empty() {
                Value::None
            } else {
                v[(next_random() * v.len() as f64) as usize % v.len()].clone()
            }
        }
        "shuffle" => {
            let mut v = items();
            for i in (1..v.len()).rev() {
                let j = (next_random() * (i + 1) as f64) as usize % (i + 1);
                v.swap(i, j);
            }
            *l.borrow_mut() = v;
            Value::None
        }
        _ => return Err(unknown_method(obj, name)),
    })
}

fn map_method(m: &Rc<std::cell::RefCell<Map>>, name: &str, args: &[Value]) -> R<Value> {
    Ok(match name {
        "len" => Value::Int(m.borrow().len() as i64),
        "is_empty" => Value::Bool(m.borrow().is_empty()),
        "get" => {
            want_args(name, args, 1)?;
            if matches!(args[0], Value::None) {
                return Ok(Value::None);
            }
            let k = MapKey::from_value(&args[0]).map_err(Error::msg)?;
            m.borrow().get(&k).cloned().unwrap_or_default()
        }
        "insert" => {
            want_args(name, args, 2)?;
            let k = MapKey::from_value(&args[0]).map_err(Error::msg)?;
            m.borrow_mut().insert(k, args[1].clone()).unwrap_or_default()
        }
        "remove" => {
            want_args(name, args, 1)?;
            let k = MapKey::from_value(&args[0]).map_err(Error::msg)?;
            m.borrow_mut().remove(&k).unwrap_or_default()
        }
        "contains_key" => {
            want_args(name, args, 1)?;
            let k = MapKey::from_value(&args[0]).map_err(Error::msg)?;
            Value::Bool(m.borrow().get(&k).is_some())
        }
        "keys" => Value::list(m.borrow().keys().iter().map(|k| k.to_value()).collect()),
        "values" => Value::list(m.borrow().values().to_vec()),
        "entries" => Value::list(m.borrow().iter().map(|(k, v)| Value::list(vec![k.to_value(), v.clone()])).collect()),
        "clear" => {
            *m.borrow_mut() = Map::default();
            Value::None
        }
        "to_string" => Value::from(Value::Map(m.clone()).to_string()),
        _ => return Err(unknown_method(&Value::Map(m.clone()), name)),
    })
}

fn num_method(v: &Value, name: &str, args: &[Value]) -> R<Value> {
    let x = v.as_f64().unwrap_or(0.0);
    let is_int = matches!(v, Value::Int(_));
    let keep = |f: f64| if is_int { Value::Int(f as i64) } else { Value::Float(f) };
    Ok(match name {
        "abs" => match v {
            Value::Int(i) => Value::Int(i.checked_abs().ok_or_else(|| Error::msg("this number is too big"))?),
            _ => Value::Float(x.abs()),
        },
        "sign" => keep(if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }),
        "min" | "max" => {
            want_args(name, args, 1)?;
            let y = num(&args[0], "the other number")?;
            let pick_self = if name == "min" { x <= y } else { x >= y };
            if pick_self {
                v.clone()
            } else {
                args[0].clone()
            }
        }
        "clamp" => {
            want_args(name, args, 2)?;
            let (lo, hi) = (num(&args[0], "the lowest value")?, num(&args[1], "the highest value")?);
            if x < lo {
                args[0].clone()
            } else if x > hi {
                args[1].clone()
            } else {
                v.clone()
            }
        }
        "floor" => Value::Int(x.floor() as i64),
        "ceil" => Value::Int(x.ceil() as i64),
        "round" => Value::Int(x.round() as i64),
        "to_int" => Value::Int(x as i64),
        "to_float" => Value::Float(x),
        "sqrt" => Value::Float(x.sqrt()),
        "sin" => Value::Float(x.sin()),
        "cos" => Value::Float(x.cos()),
        "is_nan" => Value::Bool(x.is_nan()),
        "pow" => {
            want_args(name, args, 1)?;
            match (v, &args[0]) {
                (Value::Int(a), Value::Int(b)) if *b >= 0 => Value::Int(a.checked_pow((*b).min(u32::MAX as i64) as u32).ok_or_else(|| Error::msg("this number got too big"))?),
                _ => Value::Float(x.powf(num(&args[0], "the power")?)),
            }
        }
        "lerp" => {
            want_args(name, args, 2)?;
            let (to, t) = (num(&args[0], "the target")?, num(&args[1], "the amount")?);
            Value::Float(x + (to - x) * t)
        }
        _ => return Err(unknown_method(v, name)),
    })
}

fn compare(a: &Value, b: &Value) -> R<std::cmp::Ordering> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Ok(x.cmp(y)),
        (Value::Int(_) | Value::Float(_), Value::Int(_) | Value::Float(_)) => Ok(a.as_f64().unwrap_or(0.0).partial_cmp(&b.as_f64().unwrap_or(0.0)).unwrap_or(std::cmp::Ordering::Equal)),
        (Value::Str(x), Value::Str(y)) => Ok(x.cmp(y)),
        _ => Err(Error::msg(format!("can't compare {} with {}", article(a), article(b))).help("sort a list of numbers or strings, or use `.sort_by(|a, b| ...)`")),
    }
}

// ------------------------------------------------------------ random numbers

thread_local! {
    static SEED: Cell<u64> = const { Cell::new(0x2545_F491_4F6C_DD1D) };
}

/// A number from 0 (included) to 1 (not included).
pub fn next_random() -> f64 {
    SEED.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64
    })
}

pub fn seed_random(seed: u64) {
    SEED.with(|s| s.set(seed.max(1)));
}

// ---------------------------------------------------------- global functions

pub fn install(vm: &mut Vm) {
    // Seed from the clock so each run differs.
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    seed_random(t);

    vm.register_fn("print", |ctx, args| {
        let s: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        ctx.print(&s.join(" "));
        Ok(Value::None)
    });
    // `trace(...)`: like print (an engine may send it to its log instead).
    vm.register_fn("trace", |ctx, args| {
        let s: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        ctx.print(&s.join(" "));
        Ok(Value::None)
    });
    // Bit operations on whole numbers. A bool counts as 1 or 0 (`a | b` on two
    // bools in translated Haxe), and two bools give a bool back.
    fn bits(name: &'static str, args: &[Value]) -> R<(i64, i64)> {
        let whole = |v: &Value| match v {
            Value::Int(i) => Some(*i),
            Value::Bool(b) => Some(*b as i64),
            _ => None,
        };
        match args {
            [a, b] => match (whole(a), whole(b)) {
                (Some(x), Some(y)) => Ok((x, y)),
                _ => Err(Error::msg(format!("`{name}` takes two whole numbers"))),
            },
            _ => Err(Error::msg(format!("`{name}` takes two whole numbers"))),
        }
    }
    fn logic(args: &[Value], r: i64) -> Value {
        if matches!(args, [Value::Bool(_), Value::Bool(_)]) {
            Value::Bool(r != 0)
        } else {
            Value::Int(r)
        }
    }
    vm.register_fn("bit_and", |_, a| bits("bit_and", a).map(|(x, y)| logic(a, x & y)));
    vm.register_fn("bit_or", |_, a| bits("bit_or", a).map(|(x, y)| logic(a, x | y)));
    vm.register_fn("bit_xor", |_, a| bits("bit_xor", a).map(|(x, y)| logic(a, x ^ y)));
    vm.register_fn("bit_shl", |_, a| bits("bit_shl", a).map(|(x, y)| Value::Int(x.wrapping_shl(y as u32))));
    vm.register_fn("bit_shr", |_, a| bits("bit_shr", a).map(|(x, y)| Value::Int(x.wrapping_shr(y as u32))));
    // `is_a(x, "Name")`: is `x` that type? (An engine also answers for its own classes.)
    vm.register_fn("is_a", |_, args| {
        want_args("is_a", args, 2)?;
        let want = args[1].to_string();
        Ok(Value::Bool(args[0].type_name() == want))
    });
    // `for (k, v) in pairs(x)`: a map's entries, or a list's (index, item).
    vm.register_fn("pairs", |ctx, args| {
        want_args("pairs", args, 1)?;
        if let Some(v) = ctx.host.engine(ctx.vm, "pairs", args)? {
            return Ok(v);
        }
        Ok(match &args[0] {
            Value::Map(m) => Value::list(m.borrow().keys().iter().zip(m.borrow().values()).map(|(k, v)| Value::list(vec![k.to_value(), v.clone()])).collect()),
            Value::List(l) => Value::list(l.borrow().iter().enumerate().map(|(i, v)| Value::list(vec![Value::Int(i as i64), v.clone()])).collect()),
            other => return Err(Error::msg(format!("`pairs` takes a map or a list, not a {}", other.type_name()))),
        })
    });
    // `match_pattern(s, pattern, init, anchored)`: a Lua pattern match from
    // character `init` (1-based; negative counts from the end), for scripts
    // translated from Lua. Gives none, or [start, end] (1-based, end
    // inclusive) followed by the captures (text, or a position for `()`);
    // the whole match when there are none.
    vm.register_fn("match_pattern", |_, args| {
        let s: Vec<char> = args.first().map(|v| v.to_string()).unwrap_or_default().chars().collect();
        let p: Vec<char> = args.get(1).map(|v| v.to_string()).unwrap_or_default().chars().collect();
        let init = match args.get(2) {
            Some(Value::Int(i)) => *i,
            Some(Value::Float(f)) => *f as i64,
            _ => 1,
        };
        let init = if init < 0 { (s.len() as i64 + init).max(0) } else { (init - 1).max(0) } as usize;
        let anchored = matches!(args.get(3), Some(Value::Bool(true)));
        match crate::textpat::find(&s, &p, init, anchored).map_err(Error::msg)? {
            None => Ok(Value::None),
            Some((a, e, caps)) => {
                let mut out = vec![Value::Int(a as i64 + 1), Value::Int(e as i64)];
                for c in caps {
                    out.push(match c {
                        crate::textpat::Cap::Text(x, y) => Value::from(s[x..y].iter().collect::<String>()),
                        crate::textpat::Cap::Pos(i) => Value::Int(i as i64 + 1),
                    });
                }
                Ok(Value::list(out))
            }
        }
    });
    // How many parameters a script function takes (none for others).
    vm.register_fn("arity", |_, args| {
        want_args("arity", args, 1)?;
        Ok(match &args[0] {
            Value::Func(c) => Value::Int(c.proto.arity as i64),
            _ => Value::None,
        })
    });
    // A Haxe `Map` (`hx_map()`, or `hx_map([[k, v], ...])`): the engine's own map when there is one.
    vm.register_fn("hx_map", |ctx, args| {
        if let Some(v) = ctx.host.engine(ctx.vm, "hx_map", args)? {
            return Ok(v);
        }
        let mut m = Map::default();
        if let Some(Value::List(l)) = args.first() {
            for p in l.borrow().iter() {
                if let Value::List(kv) = p {
                    let kv = kv.borrow();
                    if kv.len() == 2 {
                        m.insert(MapKey::from_value(&kv[0]).map_err(Error::msg)?, kv[1].clone());
                    }
                }
            }
        }
        Ok(Value::Map(Rc::new(std::cell::RefCell::new(m))))
    });
    // What `super` compiles to; an engine with classes replaces these.
    for name in ["__super_call", "__super_get", "__super_set"] {
        vm.register_fn(name, |_, _| Err(Error::msg("`super` needs an engine class to extend")));
    }
    vm.register_fn("type_of", |_, args| {
        want_args("type_of", args, 1)?;
        Ok(Value::from(args[0].type_name()))
    });
    vm.register_fn("assert", |_, args| {
        if args.is_empty() || args.len() > 2 {
            return Err(Error::msg("`assert` takes a condition and, if you like, a message"));
        }
        match &args[0] {
            Value::Bool(true) => Ok(Value::None),
            Value::Bool(false) => Err(Error::msg(match args.get(1) {
                Some(m) => format!("assertion failed: {m}"),
                None => "assertion failed".into(),
            })),
            other => Err(Error::msg(format!("`assert` needs true or false, but got {}", article(other)))),
        }
    });
    vm.register_fn("assert_eq", |_, args| {
        want_args("assert_eq", args, 2)?;
        if args[0].equals(&args[1]) {
            Ok(Value::None)
        } else {
            Err(Error::msg(format!("assertion failed: {:?} isn't equal to {:?}", args[0], args[1])))
        }
    });
    vm.register_fn("panic", |_, args| Err(Error::msg(args.first().map(|a| a.to_string()).unwrap_or_else(|| "the script stopped itself".into()))));
    vm.register_fn("min", |_, args| {
        want_args("min", args, 2)?;
        Ok(if compare(&args[0], &args[1])? == std::cmp::Ordering::Greater { args[1].clone() } else { args[0].clone() })
    });
    vm.register_fn("max", |_, args| {
        want_args("max", args, 2)?;
        Ok(if compare(&args[0], &args[1])? == std::cmp::Ordering::Less { args[1].clone() } else { args[0].clone() })
    });
    vm.register_fn("random", |_, args| {
        Ok(match args {
            [] => Value::Float(next_random()),
            [Value::Int(lo), Value::Int(hi)] => {
                if hi < lo {
                    return Err(Error::msg("`random(lo, hi)` needs lo ≤ hi"));
                }
                Value::Int(lo + (next_random() * ((hi - lo + 1) as f64)) as i64)
            }
            [a, b] => {
                let (lo, hi) = (num(a, "the lowest value")?, num(b, "the highest value")?);
                Value::Float(lo + next_random() * (hi - lo))
            }
            _ => return Err(Error::msg("`random()` gives 0 to 1; `random(lo, hi)` a number between them")),
        })
    });
    vm.register_fn("range", |_, args| {
        Ok(match args {
            [Value::Int(b)] => Value::Range(0, *b),
            [Value::Int(a), Value::Int(b)] => Value::Range(*a, *b),
            _ => return Err(Error::msg("`range` takes whole numbers")).map_err(|e: Error| e.help("or write `0..10`")),
        })
    });

    // `math::...`
    let mut m = Map::default();
    let f1 = |name: &'static str, f: fn(f64) -> f64| {
        Vm::native(name, move |_, args| {
            want_args(name, args, 1)?;
            Ok(Value::Float(f(num(&args[0], "the number")?)))
        })
    };
    for (n, f) in [("sin", f64::sin as fn(f64) -> f64), ("cos", f64::cos), ("tan", f64::tan), ("asin", f64::asin), ("acos", f64::acos), ("sqrt", f64::sqrt), ("exp", f64::exp), ("ln", f64::ln), ("log10", f64::log10)] {
        m.insert(MapKey::Str(n.into()), f1(n, f));
    }
    m.insert(MapKey::Str("atan2".into()), Vm::native("atan2", |_, args| {
        want_args("atan2", args, 2)?;
        Ok(Value::Float(num(&args[0], "y")?.atan2(num(&args[1], "x")?)))
    }));
    m.insert(MapKey::Str("lerp".into()), Vm::native("lerp", |_, args| {
        want_args("lerp", args, 3)?;
        let (a, b, t) = (num(&args[0], "the start")?, num(&args[1], "the end")?, num(&args[2], "the amount")?);
        Ok(Value::Float(a + (b - a) * t))
    }));
    m.insert(MapKey::Str("PI".into()), Value::Float(std::f64::consts::PI));
    m.insert(MapKey::Str("TAU".into()), Value::Float(std::f64::consts::TAU));
    vm.set_builtin("math", Value::map(m));
    vm.set_builtin("PI", Value::Float(std::f64::consts::PI));
}
