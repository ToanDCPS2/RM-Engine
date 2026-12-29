use std::cell::RefCell;
use std::rc::Rc;

use crate::{Error, Host, HostRef, NoHost, Value, Vm};

/// Run a script's top level and `main()`; what it printed.
fn run(src: &str) -> String {
    try_run(src).unwrap_or_else(|e| panic!("script failed:\n{}", e.render()))
}

fn try_run(src: &str) -> Result<String, Error> {
    let out = Rc::new(RefCell::new(Vec::<String>::new()));
    let o = out.clone();
    let mut vm = Vm::new();
    vm.step_limit = Some(10_000_000);
    vm.set_print(move |s| o.borrow_mut().push(s.to_owned()));
    let id = vm.load(&mut NoHost, "test.tape", src)?;
    vm.call(&mut NoHost, id, "main", &[])?;
    let lines = out.borrow().join("\n");
    Ok(lines)
}

fn error(src: &str) -> Error {
    match try_run(src) {
        Ok(out) => panic!("expected an error, got output:\n{out}"),
        Err(e) => e,
    }
}

#[test]
fn numbers_and_strings() {
    assert_eq!(run("print(1 + 2 * 3, 7 / 2, 7.0 / 2, 7 % 3, -2 + 1);"), "7 3 3.5 1 -1");
    assert_eq!(run("print(1 + 0.5, 2.0, 1_000, 0xff);"), "1.5 2.0 1000 255");
    assert_eq!(run(r#"let name = "BF"; let n = 3; print("{name} has {n * 2} mics, {{literally}}");"#), "BF has 6 mics, {literally}");
    assert_eq!(run(r#"print("a" + "b", "abc".len(), "Hi".to_upper(), "a,b".split(","));"#), r#"ab 3 HI ["a", "b"]"#);
    assert_eq!(run(r#"print("12".to_int() + 1, "x".to_int(), 3.7.floor(), 3.2.ceil(), 2.pow(10));"#), "13 none 3 4 1024");
}

#[test]
fn variables_and_blocks() {
    let src = r#"
        let mut score = 0;
        score += 10;
        let doubled = { let s = score; s * 2 };
        let label = if doubled > 10 { "big" } else { "small" };
        print(score, doubled, label);
    "#;
    assert_eq!(run(src), "10 20 big");
}

#[test]
fn functions_closures_recursion() {
    let src = r#"
        fn fib(n: int) -> int { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }
        fn counter() {
            let mut n = 0;
            || { n += 1; n }
        }
        fn main() {
            let c = counter();
            c(); c();
            let add = |a, b| a + b;
            print(fib(20), c(), add(2, 3));
            fn inner(x) { if x == 0 { 0 } else { x + inner(x - 1) } }
            print(inner(4));
        }
    "#;
    assert_eq!(run(src), "6765 3 5\n10");
}

#[test]
fn closures_capture_loop_variables() {
    let src = r#"
        let mut fs = [];
        for i in 0..3 { fs.push(|| i * 10); }
        print(fs.map(|f| f()));
    "#;
    assert_eq!(run(src), "[0, 10, 20]");
}

#[test]
fn loops() {
    let src = r#"
        let mut total = 0;
        for i in 1..=10 { if i % 2 == 0 { continue; } total += i; }
        let mut n = 0;
        while n < 5 { n += 1; }
        let found = loop { n += 1; if n > 7 { break n * 100; } };
        for (k, v) in #{ a: 1, b: 2 } { total += v; }
        for (i, x) in ["x", "y"].enumerate() { print(i, x); }
        print(total, n, found);
    "#;
    assert_eq!(run(src), "0 x\n1 y\n28 8 800");
}

#[test]
fn lists_and_maps() {
    let src = r#"
        let mut l = [3, 1, 2];
        l.push(5);
        l.sort();
        let mut m = #{ "bf": 100, gf: 50 };
        m["pico"] = 75;
        print(l, l.len(), l[0], l.filter(|x| x > 1).map(|x| x * 2), l.sum());
        print(m.get("bf"), m.get("nope"), m.keys(), m.gf);
        let shared = l;
        shared.push(9);
        print(l.last(), l.clone() == l);
    "#;
    assert_eq!(run(src), "[1, 2, 3, 5] 4 1 [4, 6, 10] 11\n100 none [\"bf\", \"gf\", \"pico\"] 50\n9 true");
}

#[test]
fn structs_and_methods() {
    let src = r#"
        struct Note { time: float, lane: int, hit: bool }
        impl Note {
            fn new(time, lane) -> Self { Note { time, lane, hit: false } }
            fn is_left(&self) -> bool { self.lane == 0 }
            fn press(&mut self) { self.hit = true; }
        }
        fn main() {
            let n = Note::new(1.5, 0);
            n.press();
            print(n.is_left(), n.hit, n);
        }
    "#;
    assert_eq!(run(src), "true true Note { time: 1.5, lane: 0, hit: true }");
}

#[test]
fn enums_and_match() {
    let src = r#"
        enum Phase { Intro, Drop(int), Outro }
        fn describe(p) {
            match p {
                Phase::Intro => "intro",
                Phase::Drop(n) if n > 2 => "big drop {n}",
                Phase::Drop(n) => "drop {n}",
                Phase::Outro => "outro",
            }
        }
        fn grade(score) {
            match score {
                90..=100 => "S",
                70..90 => "A",
                0 | 1 => "zero-ish",
                _ => "keep trying",
            }
        }
        fn main() {
            print(describe(Phase::Intro), describe(Phase::Drop(1)), describe(Phase::Drop(5)), describe(Phase::Outro));
            print(grade(95), grade(70), grade(1), grade(40));
            print(Phase::Drop(3) == Phase::Drop(3), Phase::Drop(3));
        }
    "#;
    assert_eq!(run(src), "intro drop 1 big drop 5 outro\nS A zero-ish keep trying\ntrue Phase::Drop(3)");
}

#[test]
fn tuples_and_math() {
    let src = r#"
        let (a, b) = (1, 2);
        print(a + b, math::sqrt(16.0), math::PI > 3.0, 5.clamp(0, 3), 0.0.lerp(10.0, 0.5));
    "#;
    assert_eq!(run(src), "3 4.0 true 3 5.0");
}

#[test]
fn hooks_are_optional() {
    let mut vm = Vm::new();
    vm.set_print(|_| {});
    let id = vm.load(&mut NoHost, "song.tape", "let mut beats = 0; fn on_beat_hit(b) { beats += 1; b * 2 }").unwrap();
    assert!(vm.call(&mut NoHost, id, "on_step_hit", &[]).unwrap().is_none());
    let r = vm.call(&mut NoHost, id, "on_beat_hit", &[Value::Int(4)]).unwrap().unwrap();
    assert!(r.equals(&Value::Int(8)));
    assert!(vm.global(id, "beats").unwrap().equals(&Value::Int(1)));
}

#[test]
fn scripts_have_their_own_globals() {
    let mut vm = Vm::new();
    let a = vm.load(&mut NoHost, "a.tape", "let x = 1; fn get() { x }").unwrap();
    let b = vm.load(&mut NoHost, "b.tape", "let x = 2; fn get() { x }").unwrap();
    assert!(vm.call(&mut NoHost, a, "get", &[]).unwrap().unwrap().equals(&Value::Int(1)));
    assert!(vm.call(&mut NoHost, b, "get", &[]).unwrap().unwrap().equals(&Value::Int(2)));
}

/// A tiny engine: one sprite whose `x` scripts can read and change.
struct TestHost {
    x: f64,
    calls: Vec<String>,
}

impl Host for TestHost {
    fn get(&mut self, _: &mut Vm, _: &Value, field: &str) -> Result<Value, Error> {
        match field {
            "x" => Ok(Value::Float(self.x)),
            _ => Err(Error::msg(format!("a sprite has no field `{field}`"))),
        }
    }
    fn set(&mut self, _: &mut Vm, _: &Value, field: &str, v: Value) -> Result<(), Error> {
        match field {
            "x" => {
                self.x = v.as_f64().ok_or_else(|| Error::msg("x should be a number"))?;
                Ok(())
            }
            _ => Err(Error::msg(format!("a sprite has no field `{field}`"))),
        }
    }
    fn call(&mut self, vm: &mut Vm, _: &Value, method: &str, args: &[Value]) -> Result<Value, Error> {
        self.calls.push(format!("{method}({})", args.len()));
        if method == "on_done" {
            // Engines call scripts back (tweens finishing, signals).
            return vm.call_value(self, &args[0], &[Value::str("done")]);
        }
        Ok(Value::None)
    }
}

#[test]
fn host_objects() {
    let mut vm = Vm::new();
    let mut host = TestHost { x: 10.0, calls: vec![] };
    vm.set_builtin("dad", Value::Host(HostRef { kind: 1, id: 7 }));
    let src = r#"
        fn on_update(elapsed) {
            dad.x += 5.0 * elapsed;
            dad.play_anim("singLEFT", true);
            dad.on_done(|what| what.to_upper())
        }
    "#;
    let id = vm.load(&mut host, "stage.tape", src).unwrap();
    let r = vm.call(&mut host, id, "on_update", &[Value::Float(2.0)]).unwrap().unwrap();
    assert_eq!(host.x, 20.0);
    assert_eq!(host.calls, ["play_anim(2)", "on_done(1)"]);
    assert_eq!(r.to_string(), "DONE");
}

// ------------------------------------------------------- friendly errors

#[test]
fn unknown_names_suggest_the_right_one() {
    let e = error("let score = 1; print(scroe);");
    assert_eq!(e.message, "cannot find `scroe` in this script");
    assert_eq!(e.help.as_deref(), Some("did you mean `score`?"));
    assert_eq!(e.line_col(), Some((1, 22)));
    let text = e.render();
    assert!(text.contains("--> test.tape:1:22"), "{text}");
    assert!(text.contains("^^^^^"), "{text}");
}

#[test]
fn changing_a_non_mut_variable() {
    let e = error("let hp = 2; hp = 1;");
    assert!(e.message.contains("wasn't declared with `mut`"), "{}", e.message);
    assert!(e.help.unwrap().contains("let mut hp"));
    let e = error("fn f() { let l = [1]; l[0] = 2; }");
    assert!(e.help.unwrap().contains("let mut l"));
}

#[test]
fn words_from_other_languages() {
    assert!(error("var x = 1;").help.unwrap().contains("`let`"));
    assert!(error("let x = null;").help.unwrap().contains("`none`"));
    assert!(error("function f() {}").help.unwrap().contains("`fn`"));
    assert!(error("let x = 'a';").help.unwrap().contains("double quotes"));
    assert!(error("if 1 > 0 and 2 > 1 { }").help.unwrap().contains("&&"));
}

#[test]
fn missing_semicolon_and_braces() {
    let e = error("let a = 1\nlet b = 2;");
    assert!(e.message.contains("expected `;`"), "{}", e.message);
    let e = error("fn f() { if true { 1 }");
    assert!(e.message.contains("never closed") || e.message.contains("expected"), "{}", e.message);
}

#[test]
fn struct_mistakes() {
    let src = "struct P { x, y } fn main() { let p = P { x: 1 }; }";
    let e = error(src);
    assert!(e.message.contains("missing field `y`"), "{}", e.message);
    let e = error("struct P { x } fn main() { let p = P { x: 1 }; print(p.z); }");
    assert!(e.message.contains("has no field called `z`"), "{}", e.message);
    let e = error("struct P { x } impl P { fn f(&self) { self.x = 1; } }");
    assert!(e.help.unwrap().contains("&mut self"));
}

#[test]
fn runtime_errors_point_at_the_line() {
    let e = error("fn main() {\n    let l = [1, 2];\n    print(l[5]);\n}");
    assert!(e.message.contains("past the end"), "{}", e.message);
    assert_eq!(e.line_col().map(|p| p.0), Some(3));
    assert_eq!(e.trace[0].function, "main");
    let e = error("fn main() { if 1 { } }");
    assert!(e.help.unwrap().contains("compare it"));
    let e = error("fn f(x: int) { x } fn main() { f(1.5); }");
    assert!(e.message.contains("should be an int"), "{}", e.message);
}

#[test]
fn wrong_argument_counts() {
    let e = error("fn f(a, b) { a } fn main() { f(1); }");
    assert!(e.message.contains("takes 2 arguments, but 1 was given"), "{}", e.message);
}

#[test]
fn endless_loops_are_stopped() {
    let mut vm = Vm::new();
    vm.step_limit = Some(10_000);
    let e = vm.load(&mut NoHost, "t.tape", "fn main() { loop { } } main();").unwrap_err();
    assert!(e.help.unwrap().contains("never ends"));
}

#[test]
fn every_example_runs() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut n = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "tape") {
            let src = std::fs::read_to_string(&path).unwrap();
            let mut vm = Vm::new();
            vm.set_print(|_| {});
            vm.step_limit = Some(50_000_000);
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let r = vm.load(&mut NoHost, &name, &src).and_then(|id| vm.call(&mut NoHost, id, "main", &[]));
            if let Err(e) = r {
                panic!("{}", e.render());
            }
            n += 1;
        }
    }
    assert!(n > 0);
}

#[test]
fn strings_add_anything() {
    let mut vm = Vm::new();
    let id = vm.load(&mut NoHost, "t.tape", r#"fn f() { "score: " + 10 + ", " + 1.5 }"#).unwrap();
    let v = vm.call(&mut NoHost, id, "f", &[]).unwrap().unwrap();
    assert_eq!(v.to_string(), "score: 10, 1.5");
}

#[test]
fn classes_compile_with_their_parts() {
    let mut vm = Vm::new();
    let src = r#"
use funkin::play::song::Song;

class TestSong: Song {
    let mut hits = 0;
    static let mut made = 0;
    let mut alpha { set } = 1.0;

    fn new(&mut self) {
        super.new("test");
    }

    fn onBeatHit(&mut self, event) {
        super.onBeatHit(event);
        self.hits += 1;
        let f = || self.hits;
        f();
    }

    fn helper(x) { x * 2 }
}
"#;
    let id = vm.compile("t.tape", src).unwrap();
    let c = &vm.classes(id)[0];
    assert_eq!(c.name, "TestSong");
    assert_eq!(c.base.as_deref(), Some("Song"));
    assert_eq!(c.fields.len(), 3);
    assert!(c.fields[1].is_static && c.fields[2].set && !c.fields[2].get);
    let names: Vec<_> = c.methods.iter().map(|m| (m.name.as_str(), m.is_static, m.arity)).collect();
    assert_eq!(names, vec![("new", false, 0), ("onBeatHit", false, 1), ("helper", true, 1)]);
    // Without an engine, `use` has nothing to find.
    let e = vm.load(&mut NoHost, "t.tape", src).unwrap_err();
    assert!(e.message.contains("nothing called `Song`"), "{}", e.message);
}

#[test]
fn haxe_conditions_take_any_value() {
    // Strict by default...
    assert!(error("fn main() { if none { print(1); } }").message.contains("expected true or false"));
    // ...and Haxe's way when the script says so.
    let out = run("//! haxe-conditions\nfn main() { let x = none; if x { print(1); } else { print(2); } if !x && 3 { print(3); } }");
    assert_eq!(out, "2\n3");
}

#[test]
fn parenthesized_comparisons_can_be_compared() {
    assert_eq!(run("fn main() { print((1 == 2) == false); }"), "true");
    assert!(error("fn main() { print(1 < 2 < 3); }").message.contains("can't be chained"));
}

/// An `if` statement followed by a line starting with `(` is two statements,
/// as in Rust (translated scripts write `(if a { b } else { none })` there).
#[test]
fn block_statement_ends_before_paren() {
    let src = r#"
        fn main() {
            let x = 1;
            if x == 1 { print("one"); }
            (if x == 1 { print("again") } else { none })
        }
    "#;
    assert_eq!(run(src), "one\nagain");
    assert_eq!(run("fn main() { let v = if true { 2 } else { 3 } + 1; print(v); }"), "3");
}

#[test]
fn random_takes_its_ends_either_way_round() {
    assert_eq!(run("let mut ok = true; for i in 0..50 { let r = random(1, -10); if r > 1 || r < -10 { ok = false; } } print(ok, random(3, 3));"), "true 3");
}
