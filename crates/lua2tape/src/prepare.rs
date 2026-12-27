//! Rewrites of a parsed script before it's written as Mixtape: ways of
//! writing things that have a plainer form are put in it.

use super::parser::{Block, Expr, Field, FuncBody, Stat};
use std::collections::BTreeSet;

const LIBRARIES: &[&str] = &["string", "math", "table", "os", "io", "debug", "coroutine"];

/// - `function math.clamp()` (the script adding to a library) becomes the
///   script's own function `math_clamp`, as do its uses.
/// - `for i, v in next, t` becomes `pairs(t)`.
/// - `_G` handed around as a value becomes a table of the script's own.
///   Returns whether there was one.
/// - A function that returns several values returns them as a table, which
///   its callers take apart.
pub fn prepare(b: &mut Block) -> bool {
    // The same function written twice: Lua keeps the last.
    let name = |s: &Stat| match s {
        Stat::Function(p, _) if p.len() == 1 => Some(p[0].clone()),
        Stat::LocalFunction(n, _) => Some(n.clone()),
        _ => None,
    };
    let names: Vec<_> = b.iter().map(name).collect();
    let mut i = 0;
    b.retain(|_| {
        i += 1;
        names[i - 1].is_none() || !names[i..].contains(&names[i - 1])
    });
    own_names(b);
    let mut own = BTreeSet::new();
    stats(b, &mut |s| {
        if let Stat::Function(path, _) = s {
            if path.len() == 2 && LIBRARIES.contains(&path[0].as_str()) {
                own.insert((path[0].clone(), path[1].clone()));
                *path = vec![format!("{}_{}", path[0], path[1])];
            }
        }
        if let Stat::GenFor(_, es, _) = s {
            if matches!(&es[..], [Expr::Name(n), _] | [Expr::Name(n), _, Expr::Nil] if n == "next") {
                let t = es.swap_remove(1);
                *es = vec![Expr::Call(Box::new(Expr::Name("pairs".into())), vec![t])];
            }
        }
    }, &mut |_| {});
    // `runHaxeCode("...")`: what the Haxe does, when the script has a way to say it
    // (anything else is read as Haxe: `Emitter::haxe`).
    stats(b, &mut |s| {
        if let Stat::Call(Expr::Call(f, args)) = s {
            if let (Expr::Name(n), [Expr::Str(code)]) = (&**f, &args[..]) {
                if n == "runHaxeCode" {
                    if let Ok(block) = super::haxe::read(code) {
                        *s = Stat::Do(block);
                    }
                }
            }
        }
    }, &mut |_| {});
    let mut globals = false;
    stats(b, &mut |_| {}, &mut |e| match e {
        Expr::Index(l, k) => {
            if let (Expr::Name(l), Expr::Str(k)) = (&**l, &**k) {
                if own.contains(&(l.clone(), k.clone())) {
                    *e = Expr::Name(format!("{l}_{k}"));
                }
            }
        }
        Expr::Name(n) if n == "_G" => {
            *n = "named_values".into();
            globals = true;
        }
        _ => {}
    });
    several(b);
    if globals {
        b.insert(0, Stat::Assign(vec![Expr::Name("named_values".into())], vec![Expr::Table(vec![])]));
    }
    globals
}

type OnStat<'a> = &'a mut dyn FnMut(&mut Stat);
type OnExpr<'a> = &'a mut dyn FnMut(&mut Expr);

fn stats(b: &mut Block, fs: OnStat, fe: OnExpr) {
    for s in b {
        fs(s);
        match s {
            Stat::Local(_, es) | Stat::Return(es) => es.iter_mut().for_each(|e| expr(e, fs, fe)),
            Stat::Assign(ts, es) => ts.iter_mut().chain(es).for_each(|e| expr(e, fs, fe)),
            Stat::Call(e) => expr(e, fs, fe),
            Stat::Do(b) => stats(b, fs, fe),
            Stat::While(c, b) | Stat::Repeat(b, c) => {
                expr(c, fs, fe);
                stats(b, fs, fe);
            }
            Stat::If(arms, other) => {
                for (c, b) in arms {
                    expr(c, fs, fe);
                    stats(b, fs, fe);
                }
                if let Some(b) = other {
                    stats(b, fs, fe);
                }
            }
            Stat::NumFor(_, a, z, step, b) => {
                expr(a, fs, fe);
                expr(z, fs, fe);
                if let Some(e) = step {
                    expr(e, fs, fe);
                }
                stats(b, fs, fe);
            }
            Stat::GenFor(_, es, b) => {
                es.iter_mut().for_each(|e| expr(e, fs, fe));
                stats(b, fs, fe);
            }
            Stat::Function(_, f) | Stat::LocalFunction(_, f) => func(f, fs, fe),
            Stat::Break => {}
        }
    }
}

fn func(f: &mut FuncBody, fs: OnStat, fe: OnExpr) {
    stats(&mut f.body, fs, fe);
}

fn expr(e: &mut Expr, fs: OnStat, fe: OnExpr) {
    // `_G[...]` itself is read as the script's globals: only its key is looked at.
    if let Expr::Index(t, k) = e {
        if matches!(&**t, Expr::Name(n) if n == "_G") {
            expr(k, fs, fe);
            return;
        }
    }
    fe(e);
    match e {
        Expr::Func(f) => func(f, fs, fe),
        Expr::Table(fields) => {
            for f in fields {
                match f {
                    Field::Pos(e) | Field::Named(_, e) => expr(e, fs, fe),
                    Field::Keyed(k, v) => {
                        expr(k, fs, fe);
                        expr(v, fs, fe);
                    }
                }
            }
        }
        Expr::Bin(_, a, b) | Expr::Index(a, b) => {
            expr(a, fs, fe);
            expr(b, fs, fe);
        }
        Expr::Un(_, a) | Expr::Paren(a) => expr(a, fs, fe),
        Expr::Call(f, args) | Expr::Method(f, _, args) => {
            expr(f, fs, fe);
            args.iter_mut().for_each(|a| expr(a, fs, fe));
        }
        _ => {}
    }
}

/// `local path = "a/"` ... `local path = "b/"`: the functions between them keep
/// the first, so the second is a variable of its own from there on.
fn own_names(b: &mut Block) {
    let mut seen: Vec<(String, usize)> = vec![];
    for i in 0..b.len() {
        let Stat::Local(names, _) = &b[i] else { continue };
        for (k, n) in names.clone().into_iter().enumerate() {
            let before = seen.iter().rev().find(|(m, _)| *m == n).map(|(_, at)| *at);
            seen.push((n.clone(), i));
            let Some(at) = before else { continue };
            if !b[at..i].iter().any(|s| matches!(s, Stat::Function(..) | Stat::LocalFunction(..))) {
                continue;
            }
            let new = format!("{n}_{}", seen.iter().filter(|(m, _)| *m == n).count());
            if let Stat::Local(names, _) = &mut b[i] {
                names[k] = new.clone();
            }
            let to = |m: &mut String| {
                if *m == n {
                    *m = new.clone();
                }
            };
            let params = |f: &mut FuncBody| f.params.iter_mut().for_each(to);
            let mut rest = b.split_off(i + 1);
            stats(&mut rest, &mut |s| match s {
                Stat::Local(ns, _) | Stat::GenFor(ns, ..) => ns.iter_mut().for_each(to),
                Stat::NumFor(v, ..) => to(v),
                Stat::Function(path, f) => {
                    path.iter_mut().take(1).for_each(to);
                    params(f);
                }
                Stat::LocalFunction(v, f) => {
                    to(v);
                    params(f);
                }
                _ => {}
            }, &mut |e| match e {
                Expr::Name(v) => to(v),
                Expr::Func(f) => params(f),
                _ => {}
            });
            b.append(&mut rest);
        }
    }
}

/// The functions returning several values (`return x, y`, or `return f()`
/// of one that does).
fn several(b: &mut Block) {
    // Every function with a name, and what it returns.
    let mut found: Vec<(String, Vec<Vec<Expr>>)> = vec![];
    fn note(n: &str, f: &FuncBody, found: &mut Vec<(String, Vec<Vec<Expr>>)>) {
        let mut r = vec![];
        returns(&f.body, &mut r);
        found.push((n.to_owned(), r));
    }
    stats(b, &mut |s| match s {
        Stat::Function(path, f) if path.len() == 1 => note(&path[0], f, &mut found),
        Stat::LocalFunction(n, f) => note(n, f, &mut found),
        Stat::Local(ns, vs) => {
            for (n, v) in ns.iter().zip(vs) {
                if let Expr::Func(f) = v {
                    note(n, f, &mut found);
                }
            }
        }
        _ => {}
    }, &mut |_| {});
    let mut names: BTreeSet<String> = BTreeSet::new();
    loop {
        let more: Vec<String> = found
            .iter()
            .filter(|(n, r)| !names.contains(n) && r.iter().any(|vs| vs.len() > 1 || matches!(&vs[..], [e] if gives_several(e, &names))))
            .map(|(n, _)| n.clone())
            .collect();
        if more.is_empty() {
            break;
        }
        names.extend(more);
    }
    if !names.is_empty() {
        take_apart(b, &names, false, &mut 0);
    }
}

/// Is this a call to one of `names`?
fn gives_several(e: &Expr, names: &BTreeSet<String>) -> bool {
    matches!(e, Expr::Call(f, _) if matches!(&**f, Expr::Name(n) if names.contains(n)))
}

/// What a function's own `return`s give (not those of functions inside it).
fn returns(b: &Block, out: &mut Vec<Vec<Expr>>) {
    for s in b {
        match s {
            Stat::Return(vs) => out.push(vs.clone()),
            Stat::Do(b) | Stat::While(_, b) | Stat::Repeat(b, _) | Stat::NumFor(_, _, _, _, b) | Stat::GenFor(_, _, b) => returns(b, out),
            Stat::If(arms, other) => {
                arms.iter().for_each(|(_, b)| returns(b, out));
                if let Some(b) = other {
                    returns(b, out);
                }
            }
            _ => {}
        }
    }
}

/// `inside`: the block belongs to a function returning several values.
fn take_apart(b: &mut Block, names: &BTreeSet<String>, inside: bool, n: &mut usize) {
    for mut s in std::mem::take(b) {
        // The functions in it, each by whether it returns several.
        match &mut s {
            Stat::Function(p, f) => take_apart(&mut f.body, names, p.len() == 1 && names.contains(&p[0]), n),
            Stat::LocalFunction(p, f) => take_apart(&mut f.body, names, names.contains(p), n),
            Stat::Local(ns, vs) => {
                for (i, v) in vs.iter_mut().enumerate() {
                    let own = ns.get(i).is_some_and(|x| names.contains(x));
                    match v {
                        Expr::Func(f) => take_apart(&mut f.body, names, own, n),
                        v => first_only(v, names, n, true),
                    }
                }
            }
            Stat::Assign(ts, vs) => {
                ts.iter_mut().for_each(|t| first_only(t, names, n, false));
                vs.iter_mut().for_each(|v| first_only(v, names, n, true));
            }
            Stat::Return(vs) => {
                let pass = inside && vs.len() == 1;
                vs.iter_mut().for_each(|v| first_only(v, names, n, pass));
                if inside && !vs.is_empty() && !matches!(&vs[..], [e] if gives_several(e, names)) {
                    *vs = vec![Expr::Table(std::mem::take(vs).into_iter().map(Field::Pos).collect())];
                }
            }
            Stat::Call(e) => first_only(e, names, n, true),
            Stat::Do(b) => take_apart(b, names, inside, n),
            Stat::While(c, b) | Stat::Repeat(b, c) => {
                first_only(c, names, n, false);
                take_apart(b, names, inside, n);
            }
            Stat::If(arms, other) => {
                for (c, b) in arms {
                    first_only(c, names, n, false);
                    take_apart(b, names, inside, n);
                }
                if let Some(b) = other {
                    take_apart(b, names, inside, n);
                }
            }
            Stat::NumFor(_, x, y, z, b) => {
                [Some(x), Some(y), z.as_mut()].into_iter().flatten().for_each(|e| first_only(e, names, n, false));
                take_apart(b, names, inside, n);
            }
            Stat::GenFor(_, es, b) => {
                es.iter_mut().for_each(|e| first_only(e, names, n, false));
                take_apart(b, names, inside, n);
            }
            Stat::Break => {}
        }
        // `local x, y = f()`: the results, then each of them.
        let (count, vs) = match &mut s {
            Stat::Local(ns, vs) => (ns.len(), Some(vs)),
            Stat::Assign(ts, vs) => (ts.len(), Some(vs)),
            _ => (0, None),
        };
        if let Some(vs) = vs {
            let last = vs.len().saturating_sub(1);
            for v in vs.iter_mut().take(last) {
                if gives_several(v, names) {
                    *v = part(v.clone(), 1);
                }
            }
            if vs.last().is_some_and(|v| gives_several(v, names)) {
                *n += 1;
                let results = format!("results{n}");
                let call = vs.pop().unwrap_or(Expr::Nil);
                for i in 1..=count.saturating_sub(vs.len()) {
                    vs.push(part(Expr::Name(results.clone()), i));
                }
                b.push(Stat::Local(vec![results], vec![call]));
            }
        }
        b.push(s);
    }
}

/// The `i`th of several results.
fn part(e: Expr, i: usize) -> Expr {
    Expr::Index(Box::new(e), Box::new(Expr::Num(i as f64, true)))
}

/// A call to one of `names` used as a plain value gives its first result.
/// `whole`: this one is taken apart by the statement it's in.
fn first_only(e: &mut Expr, names: &BTreeSet<String>, n: &mut usize, whole: bool) {
    match e {
        Expr::Func(f) => take_apart(&mut f.body, names, false, n),
        Expr::Table(fields) => {
            for f in fields {
                match f {
                    Field::Pos(e) | Field::Named(_, e) => first_only(e, names, n, false),
                    Field::Keyed(k, v) => {
                        first_only(k, names, n, false);
                        first_only(v, names, n, false);
                    }
                }
            }
        }
        Expr::Bin(_, a, b) | Expr::Index(a, b) => {
            first_only(a, names, n, false);
            first_only(b, names, n, false);
        }
        Expr::Un(_, a) | Expr::Paren(a) => first_only(a, names, n, false),
        Expr::Call(f, args) | Expr::Method(f, _, args) => {
            first_only(f, names, n, false);
            args.iter_mut().for_each(|a| first_only(a, names, n, false));
        }
        _ => {}
    }
    if !whole && gives_several(e, names) {
        *e = part(e.clone(), 1);
    }
}
