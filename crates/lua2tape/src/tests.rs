use super::*;

/// Run a translated script's `lua_main` and the given calls on Mixtape's VM
/// (no engine: `game` stays `none`), returning what it printed.
fn run(lua: &str, main: &str) -> String {
    let t = translate(lua, "test.lua", &Scope::Global).unwrap_or_else(|e| panic!("{e}"));
    // Drop the class (its base is the engine's); keep the code.
    let code = t.tape.split("\nclass ").next().unwrap().to_owned();
    let helpers = t.tape.split("// Lua's own semantics.").nth(1).unwrap_or("");
    let src = format!("{code}\n{helpers}\nfn main() {{\n{main}\n}}\n");
    let mut vm = mixtape::Vm::new();
    let out = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let o = out.clone();
    vm.set_print(move |s| o.borrow_mut().push_str(&format!("{s}\n")));
    let id = vm.load(&mut mixtape::NoHost, "test.tape", &src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    vm.call(&mut mixtape::NoHost, id, "main", &[]).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let s = out.borrow().clone();
    s
}

#[test]
fn pissy_rivals_scripts_translate() {
    let drain = "function opponentNoteHit()\n       health = getProperty('health')\n    if getProperty('health') > 0.01 then\n       setProperty('health', health- 0.01);\n\tend\nend\n";
    let t = translate(drain, "data/pissy-rivals/script.lua", &Scope::Song("pissy-rivals".into())).unwrap();
    assert!(t.tape.contains("class PsychLua_data_pissy_rivals_script: PsychLua"), "{}", t.tape);
    assert!(t.tape.contains("fn psych_opponentNoteHit(&mut self, membersIndex, noteData, noteType, isSustainNote)"), "{}", t.tape);
    assert!(t.tape.contains("game.setProperty(\"health\", (health - 0.01));"), "{}", t.tape);
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
    let video = "function onEndSong()\n\tif not allowEnd then\n\t\tstartVideo('pressk');\n\t\tallowEnd = true;\n\t\treturn Function_Stop;\n\tend\n\treturn Function_Continue;\nend\n";
    let t = translate(video, "data/pissy-rivals/video.lua", &Scope::Song("pissy-rivals".into())).unwrap();
    assert!(t.tape.contains("let mut allowEnd = none;"), "{}", t.tape);
    assert!(t.tape.contains("return \"##PSYCHLUA_FUNCTIONSTOP\";"), "{}", t.tape);
    assert_eq!(t.callbacks.iter().collect::<Vec<_>>(), ["onEndSong"]);
    assert_eq!(t.api.iter().collect::<Vec<_>>(), ["startVideo"]);
}

#[test]
fn lua_semantics() {
    let lua = r#"
local t = {10, 20, 30, name = "bf"}
counter = 0
function bump(n) counter = counter + (n or 1) return counter end
function show()
    print(#t, t[2], t.name, t.missing == nil)
    table.insert(t, 40)
    print(#t, t[4])
    local s = 0
    for i = 1, #t do s = s + t[i] end
    print(s)
    for i = 10, 1, -3 do s = s - i end
    print(s)
    local keys = 0
    for k, v in pairs(t) do keys = keys + 1 end
    for i, v in ipairs(t) do s = s + i end
    print(keys, s)
    print("a" .. 1 .. "b" .. 2.0 .. tostring(nil), 7 / 2, 7 % 3, -7 % 3, 2 ^ 3)
    print(0 and "zero is true" or "no", nil or "dflt", false and 1)
    print(string.sub("hello", 2, -2), ("hello"):upper(), string.format("%d-%s-%.2f", 3.7, "x", 1.005), tonumber("12"), tonumber("0x10"))
    print(bump(), bump(5), math.floor(3.9), math.max(1, 9, 4), type({}), type("s"), type(1))
    local a, b = 1, 2
    a, b = b, a
    print(a, b)
    local function fact(n) if n <= 1 then return 1 end return n * fact(n - 1) end
    print(fact(5))
    local i = 0
    repeat local j = i; i = i + 1 until j >= 3
    print(i, string.find("hello", "ll"), string.rep("ab", 3), #"four")
    t[2] = nil
    print(t[2] == nil, string.gsub("a.b.c", ".", "!"))
end
"#;
    let out = run(lua, "lua_main();\nshow();");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "3 20 bf true");
    assert_eq!(lines[1], "4 40");
    assert_eq!(lines[2], "100");
    assert_eq!(lines[3], "78");
    assert_eq!(lines[4], "5 88");
    assert_eq!(lines[5], "a1b2nil 3.5 1 2 8");
    assert_eq!(lines[6], "zero is true dflt false");
    assert_eq!(lines[7], "ell HELLO 3-x-1.00 12 16");
    assert_eq!(lines[8], "1 6 3 9 table string number");
    assert_eq!(lines[9], "2 1");
    assert_eq!(lines[10], "120");
    assert_eq!(lines[11], "4 3 ababab 4");
    // "." is a pattern (any character), as in Lua.
    assert_eq!(lines[12], "true !!!!!");
}

#[test]
fn psych_names() {
    let lua = "function onBeatHit()\n if curBeat % 4 == 0 then cameraFlash('camGame', 'FFFFFF', 0.5) end\n fooBar(1)\nend\nfunction onEvent(n, v1) if n == 'Kaboom' then x = tonumber(v1) end end";
    let t = translate(lua, "custom_events/Kaboom.lua", &Scope::Songs(vec!["save-me-mario".into()])).unwrap();
    assert!(t.tape.contains("lua_mod(game.psychVar(\"curBeat\"), 4) == 0"), "{}", t.tape);
    assert!(t.tape.contains("fn psych_onEvent(&mut self, name, value1, value2, strumTime) {\n        return onEvent(name, value1);"), "{}", t.tape);
    assert!(t.unsupported.contains("Psych `fooBar`"));
    assert!(t.api.contains("cameraFlash"));
}

#[test]
fn reserved_words_are_renamed() {
    let lua = "local match = 1\nlocal game = 2\nfunction f(self, type) return match + game + type end";
    let t = translate(lua, "x.lua", &Scope::Global).unwrap();
    assert!(t.tape.contains("let mut match_ = none;"), "{}", t.tape);
    assert!(t.tape.contains("fn f(mut self_, mut type)"), "{}", t.tape);
}

#[test]
fn globals_table_and_callbacks_set_at_run_time() {
    // Hazy River's Note Swap reads `_G['name'..i]`; TONE-IT-DOWN defines
    // `opponentNoteHit` inside `onStepHit`, once a step is reached.
    let lua = r#"
pos0 = 5
pos1 = 7
function onStepHit()
    if curStep > 2 then
        function opponentNoteHit()
            hits = (hits or 0) + 1
        end
    end
end
function show()
    print(_G['pos'..0], _G['pos'..1])
    _G['pos'..1] = 9
    print(pos1)
    print(opponentNoteHit == nil)
    onStepHitTest()
    opponentNoteHit(1, 2, 'x', false)
    opponentNoteHit(1, 2, 'x', false)
    print(hits)
end
function onStepHitTest()
    function opponentNoteHit()
        hits = (hits or 0) + 1
    end
end
"#;
    assert_eq!(run(lua, "lua_main(); show();"), "5 7\n9\ntrue\n2\n");
    let t = translate(lua, "data/x/script.lua", &Scope::Song("x".into())).unwrap();
    assert!(t.tape.contains("fn psych_opponentNoteHit(&mut self, membersIndex, noteData, noteType, isSustainNote) {\n        if opponentNoteHit != none {"), "{}", t.tape);
    assert!(t.callbacks.contains("opponentNoteHit"), "{:?}", t.callbacks);
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
}

#[test]
fn lua_string_patterns() {
    let lua = r#"
local function trim(s)
    return (string.gsub(s, "^%s*(.-)%s*$", "%1"))
end
function split(s, d)
    local out = {}
    for m in (s..d):gmatch('(.-)'..d) do
        table.insert(out, m)
    end
    return out
end
function pats()
    print(trim("  a b  "))
    local parts = split("1, 2,3", ",")
    print(#parts .. ":" .. trim(parts[2]))
    print(("v0.7.1h"):find('^v?0%.7%.1') ~= nil)
    print(string.find("0.6.3", '^v?0%.7%.1') == nil)
    print(("key=val"):match("(%w+)=(%w+)"))
    print(string.gsub("hello world", "o", "0", 1))
    print(("abc"):gsub("%w", function(c) return c:upper() .. "." end))
    print(("$name is $age"):gsub("%$(%w+)", {name = "bf", age = 19}))
    for k, v in string.gmatch("a=1, b=2", "(%w+)=(%w+)") do
        print(k .. v)
    end
    print(("a.b"):find(".", 1, true))
end
"#;
    assert_eq!(run(lua, "pats();"), "a b\n3:2\ntrue\ntrue\nkey\nhell0 world\nA.B.C.\nbf is 19\na1\nb2\n2\n");
}

#[test]
fn ffi_is_left_out() {
    let src = r#"
local ffi = require("ffi")
local user32 = ffi.load("user32")
ffi.cdef([[int MessageBoxA(void*, const char*, const char*, unsigned);]])
dead = false
function onUpdate(elapsed)
    if dead then
        user32.MessageBoxA(nil, "bye", "bye", 0)
        local r = user32.MessageBoxA(nil, "a", "b", 0)
    end
end
"#;
    let t = translate(src, "data/x/Game_Over.lua", &Scope::Song("x".into())).unwrap();
    assert!(!t.tape.contains("MessageBoxA"), "{}", t.tape);
    assert!(t.tape.contains("dead"), "{}", t.tape);
    assert!(t.unsupported.iter().any(|u| u.contains("ffi")));
    assert!(!t.unsupported.iter().any(|u| u.contains("require")));
}
