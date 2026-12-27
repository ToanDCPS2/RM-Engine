//! Haxe that a Psych Lua script runs (`runHaxeCode`), read as the Lua that
//! does the same: `game.iconP1.x = 5` is `setProperty('iconP1.x', 5)`. The
//! rest of the converter then treats it like the script around it.
//!
//! Only what has such an equivalent is read. Anything else is an error, and
//! the whole block is left out and named in the conversion report.

use hx2tape::ast::{BinOp, Const, Expr as Hx, ExprKind as K, InterpPart, UnOp};

use crate::parser::{Block, Expr, FuncBody, Stat};

/// The Lua for a block of Haxe.
pub fn read(src: &str) -> Result<Block, String> {
    let e = hx2tape::parser::parse_expr(&format!("{{\n{src}\n}}"), &hx2tape::defines()).map_err(|e| format!("line {}: {}", e.line.saturating_sub(1), e.msg))?;
    let mut out = vec![];
    match e.kind {
        K::Block(items) => {
            for i in &items {
                stat(i, &mut out)?;
            }
        }
        // (`{ }` reads as an empty object.)
        K::Object(f) if f.is_empty() => {}
        _ => stat(&e, &mut out)?,
    }
    Ok(out)
}

fn no<T>(e: &Hx, what: &str) -> Result<T, String> {
    Err(format!("line {}: {what}", e.line.saturating_sub(1)))
}

fn call(name: &str, args: Vec<Expr>) -> Expr {
    Expr::Call(Box::new(Expr::Name(name.into())), args)
}

fn text(s: &str) -> Expr {
    Expr::Str(s.into())
}

/// `a.b.c` as text, when it's only names.
fn path(e: &Hx) -> Option<String> {
    match &e.kind {
        K::Ident(n) => Some(n.to_string()),
        K::Field(o, f, _) => Some(format!("{}.{f}", path(o)?)),
        // A health icon's one animation is named after its character.
        K::Call(f, a) if a.len() == 1 => {
            let p = path(f)?;
            p.ends_with(".animation.getByName").then(|| p.trim_end_matches(".animation.getByName").to_owned())
        }
        _ => None,
    }
}

/// Whether a path goes through `animation.getByName(..)`.
fn by_anim(e: &Hx) -> bool {
    match &e.kind {
        K::Call(..) => true,
        K::Field(o, _, _) => by_anim(o),
        _ => false,
    }
}

/// A path inside the song (`game.` / `PlayState.instance.`), without that.
fn in_song(p: &str) -> Option<&str> {
    p.strip_prefix("PlayState.instance.").or_else(|| p.strip_prefix("game."))
}

/// Engine values Psych's Lua has a variable for.
fn known(p: &str) -> Option<Expr> {
    let v = match p {
        "FlxG.width" => "screenWidth",
        "FlxG.height" => "screenHeight",
        "ClientPrefs.data.downScroll" => "downscroll",
        "ClientPrefs.data.middleScroll" => "middlescroll",
        "ClientPrefs.data.flashing" => "flashingLights",
        "ClientPrefs.data.shaders" => "shadersEnabled",
        "ClientPrefs.data.lowQuality" => "lowQuality",
        "ClientPrefs.data.ghostTapping" => "ghostTapping",
        "ClientPrefs.data.hideHud" => "hideHud",
        "Conductor.songPosition" => return Some(call("getSongPosition", vec![])),
        "Conductor.crochet" => "crochet",
        "Conductor.stepCrochet" => "stepCrochet",
        "PlayState.isStoryMode" => "isStoryMode",
        "game.playbackRate" | "PlayState.instance.playbackRate" => "playbackRate",
        "game.curBeat" | "PlayState.instance.curBeat" => "curBeat",
        "game.curStep" | "PlayState.instance.curStep" => "curStep",
        "game.songName" | "PlayState.instance.songName" => "songName",
        _ => return None,
    };
    Some(Expr::Name(v.into()))
}

/// Psych's own functions a script may replace, and call.
const HOOKS: [&str; 2] = ["updateIconsPosition", "updateIconsScale"];

fn hook(p: &str) -> Option<&str> {
    in_song(p).filter(|f| HOOKS.contains(f))
}

fn block_of(e: &Hx) -> Result<Block, String> {
    let mut out = vec![];
    match &e.kind {
        K::Block(items) => {
            for i in items {
                stat(i, &mut out)?;
            }
        }
        K::Object(f) if f.is_empty() => {}
        _ => stat(e, &mut out)?,
    }
    Ok(out)
}

fn function(f: &hx2tape::ast::FuncDef) -> Result<FuncBody, String> {
    let mut body = vec![];
    for a in &f.args {
        if let Some(d) = &a.default {
            let name = Expr::Name(a.name.to_string());
            body.push(Stat::If(vec![(Expr::Bin("==", Box::new(name.clone()), Box::new(Expr::Nil)), vec![Stat::Assign(vec![name], vec![expr(d)?])])], None));
        }
    }
    // `() -> { .. }` reads as returning its block.
    let own = match &f.body.kind {
        K::Return(Some(v)) if matches!(v.kind, K::Block(_) | K::Assign(..)) || matches!(&v.kind, K::Object(o) if o.is_empty()) => v,
        _ => &f.body,
    };
    body.extend(block_of(own)?);
    Ok(FuncBody { params: f.args.iter().map(|a| a.name.to_string()).collect(), vararg: false, body, method: false })
}

fn stat(e: &Hx, out: &mut Block) -> Result<(), String> {
    match &e.kind {
        K::Block(_) => out.push(Stat::Do(block_of(e)?)),
        K::Object(f) if f.is_empty() => {}
        K::Var(vars) => {
            for (n, v) in vars {
                out.push(Stat::Local(vec![n.to_string()], v.as_ref().map(expr).transpose()?.into_iter().collect()));
            }
        }
        K::Function(f) if !f.name.is_empty() => out.push(Stat::LocalFunction(f.name.to_string(), function(f)?)),
        K::If(c, a, b) => {
            let rest = b.as_ref().map(|b| block_of(b)).transpose()?;
            out.push(Stat::If(vec![(expr(c)?, block_of(a)?)], rest));
        }
        K::While(c, body, false) => out.push(Stat::While(expr(c)?, block_of(body)?)),
        K::For(None, v, it, body) => {
            let K::Range(a, b) = &it.kind else { return no(e, "a `for` over a list") };
            let last = Expr::Bin("-", Box::new(expr(b)?), Box::new(Expr::Num(1.0, true)));
            out.push(Stat::NumFor(v.to_string(), expr(a)?, last, None, block_of(body)?));
        }
        K::Return(v) => out.push(Stat::Return(v.as_ref().map(|v| expr(v)).transpose()?.into_iter().collect())),
        K::Break => out.push(Stat::Break),
        K::Assign(op, t, v) => {
            let mut value = expr(v)?;
            if let Some(op) = op {
                value = binary(e, *op, expr(t)?, value)?;
            }
            assign(t, value, out)?;
        }
        K::Unop(op @ (UnOp::Inc | UnOp::Dec), _, t) => {
            let sign = if *op == UnOp::Inc { "+" } else { "-" };
            let value = Expr::Bin(sign, Box::new(expr(t)?), Box::new(Expr::Num(1.0, true)));
            assign(t, value, out)?;
        }
        K::Call(..) => out.push(Stat::Call(expr(e)?)),
        _ => return no(e, "a statement with no Lua equivalent"),
    }
    Ok(())
}

fn assign(t: &Hx, value: Expr, out: &mut Block) -> Result<(), String> {
    let Some(p) = path(t) else { return no(t, "setting part of a value") };
    if let Some(h) = hook(&p) {
        let Expr::Func(f) = &value else { return no(t, "replacing a function with a value") };
        // Psych calls it every frame. What it sets stays set here, so once
        // does, unless it gives a different answer each time.
        let shown = format!("{:?}", f.body);
        if f.params.iter().any(|p| shown.contains(&format!("Name({p:?})"))) || shown.contains("\"getProperty\"") {
            return no(t, &format!("a `{h}` that changes over time"));
        }
        if h == "updateIconsPosition" && f.body.is_empty() {
            // Nothing moves the icons any more: they stay where they are.
            for i in ["iconP1.x", "iconP2.x"] {
                out.push(Stat::Call(call("setProperty", vec![text(i), call("getProperty", vec![text(i)])])));
            }
        }
        out.push(Stat::Local(vec![h.to_owned()], vec![value]));
        return Ok(());
    }
    if let Some(p) = in_song(&p) {
        // The icon's animation is already mirrored for the player: the same as
        // the sprite's own `flipX`, the other way round.
        let value = if by_anim(t) && p == "iconP1.flipX" { Expr::Un("not", Box::new(Expr::Paren(Box::new(value)))) } else { value };
        // How an icon settles after changing size: these stay where they're put.
        if !p.ends_with(".autoAdjustOffset") {
            out.push(Stat::Call(call("setProperty", vec![text(p), value])));
        }
        return Ok(());
    }
    if p.contains('.') {
        return no(t, &format!("setting `{p}`"));
    }
    out.push(Stat::Assign(vec![Expr::Name(p)], vec![value]));
    Ok(())
}

fn binary(at: &Hx, op: BinOp, a: Expr, b: Expr) -> Result<Expr, String> {
    let texts = |e: &Expr| matches!(e, Expr::Str(_) | Expr::Bin("..", _, _));
    let o = match op {
        BinOp::Add if texts(&a) || texts(&b) => "..",
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Eq => "==",
        BinOp::Ne => "~=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And => "and",
        BinOp::Or => "or",
        _ => return no(at, "an operator Lua doesn't have"),
    };
    Ok(Expr::Paren(Box::new(Expr::Bin(o, Box::new(a), Box::new(b)))))
}

fn expr(e: &Hx) -> Result<Expr, String> {
    if let Some(p) = path(e) {
        if let Some(v) = known(&p) {
            return Ok(v);
        }
        if let Some(h) = hook(&p) {
            return Ok(Expr::Name(h.to_owned()));
        }
        if let Some(p) = in_song(&p) {
            return Ok(call("getProperty", vec![text(p)]));
        }
    }
    Ok(match &e.kind {
        K::Const(c) => match c {
            Const::Null => Expr::Nil,
            Const::Bool(true) => Expr::True,
            Const::Bool(false) => Expr::False,
            Const::Int(i) => Expr::Num(*i as f64, true),
            Const::Float(f) => Expr::Num(*f, false),
            Const::Str(s) => text(s),
        },
        K::Ident(n) => Expr::Name(n.to_string()),
        K::Cast(x) => expr(x)?,
        K::Bin(op, a, b) => binary(e, *op, expr(a)?, expr(b)?)?,
        K::Unop(UnOp::Neg, false, a) => Expr::Un("-", Box::new(expr(a)?)),
        K::Unop(UnOp::Not, false, a) => Expr::Un("not", Box::new(expr(a)?)),
        K::Ternary(c, a, b) => {
            // `c and a or b`, which only works while `a` counts as true.
            let (c, a, b) = (expr(c)?, expr(a)?, expr(b)?);
            if matches!(a, Expr::Nil | Expr::False) {
                return no(e, "a `?:` that gives nothing");
            }
            Expr::Paren(Box::new(Expr::Bin("or", Box::new(Expr::Bin("and", Box::new(c), Box::new(a))), Box::new(b))))
        }
        K::Function(f) => Expr::Func(Box::new(function(f)?)),
        K::Interp(parts) => {
            let mut out = text("");
            for p in parts {
                let x = match p {
                    InterpPart::Lit(s) => text(s),
                    InterpPart::Expr(x) => expr(x)?,
                };
                out = Expr::Bin("..", Box::new(out), Box::new(x));
            }
            out
        }
        K::Call(f, args) => {
            let args = args.iter().map(expr).collect::<Result<Vec<_>, _>>()?;
            let Some(p) = path(f) else { return no(e, "calling a value") };
            if let Some(h) = hook(&p) {
                return Ok(call(h, args));
            }
            if let Some(m) = p.strip_prefix("Math.") {
                let known = ["floor", "ceil", "abs", "sin", "cos", "sqrt", "min", "max", "exp", "pow"].contains(&m);
                return if known { Ok(Expr::Call(Box::new(Expr::Index(Box::new(Expr::Name("math".into())), Box::new(text(m)))), args)) } else { no(e, &format!("`{p}`")) };
            }
            let with = |name: &str, on: &str, mut rest: Vec<Expr>| {
                rest.insert(0, text(on));
                call(name, rest)
            };
            if let Some((on, m)) = in_song(&p).and_then(|p| p.rsplit_once('.')) {
                return Ok(match m {
                    "setGraphicSize" => with("setGraphicSize", on, args),
                    "updateHitbox" => with("updateHitbox", on, args),
                    "screenCenter" => with("screenCenter", on, vec![]),
                    "playAnim" => with("playAnim", on, args),
                    _ => return no(e, &format!("`{p}`")),
                });
            }
            match in_song(&p).unwrap_or(&p) {
                m @ ("triggerEvent" | "addScore" | "setVar" | "getVar" | "debugPrint") => call(m, args),
                m if !m.contains('.') && !p.contains('.') => call(m, args),
                _ => return no(e, &format!("`{p}`")),
            }
        }
        _ => return no(e, "something Lua doesn't have"),
    })
}
