use super::*;

/// Run a translated script's `setup` and the given calls on Mixtape's VM
/// (no engine: `game` stays `none`), returning what it printed.
fn run(lua: &str, main: &str) -> String {
    let t = translate(lua, "test.lua", &Scope::Global).unwrap_or_else(|e| panic!("{e}"));
    // The script without its load-time call and blocks (no engine here).
    let code = t.tape.replace("\nsetup();\n", "\n");
    let src = format!("{code}\nfn main() {{\n{main}\n}}\n");
    let mut vm = mixtape::Vm::new();
    for n in mixtape_api::top_level_names() {
        if vm.builtin(n).is_none() {
            vm.set_builtin(n, mixtape::Value::None);
        }
    }
    let out = std::rc::Rc::new(std::cell::RefCell::new(String::new()));
    let o = out.clone();
    vm.set_print(move |s| o.borrow_mut().push_str(&format!("{s}\n")));
    let id = vm.load(&mut mixtape::NoHost, "test.tape", &src).unwrap_or_else(|e| panic!("{e}\n{src}"));
    vm.call(&mut mixtape::NoHost, id, "main", &[]).unwrap_or_else(|e| panic!("{e}\n{src}"));
    let s = out.borrow().clone();
    s
}

/// Translate every `.lua` under `$LUA2TAPE_DIR` into `$LUA2TAPE_OUT` (a look at real mods).
#[test]
#[ignore]
fn corpus() {
    let (Ok(dir), Ok(out)) = (std::env::var("LUA2TAPE_DIR"), std::env::var("LUA2TAPE_OUT")) else { return };
    let mut stack = vec![std::path::PathBuf::from(&dir)];
    let (mut ok, mut bad) = (0, 0);
    let mut missing: BTreeMap<String, usize> = BTreeMap::new();
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "lua") {
                let rel = p.strip_prefix(&dir).unwrap().to_string_lossy().replace('\\', "/");
                let src = std::fs::read_to_string(&p).unwrap_or_default();
                let target = std::path::Path::new(&out).join(rel.replace('/', "__")).with_extension("tape");
                match translate(&src, &rel, &Scope::Global) {
                    Ok(t) => {
                        ok += 1;
                        for u in &t.unsupported {
                            *missing.entry(u.clone()).or_default() += 1;
                        }
                        std::fs::write(target, t.tape).unwrap();
                    }
                    Err(e) => {
                        bad += 1;
                        std::fs::write(target.with_extension("err"), e).unwrap();
                    }
                }
            }
        }
    }
    let mut m: Vec<_> = missing.into_iter().collect();
    m.sort_by(|a, b| b.1.cmp(&a.1));
    let report: Vec<String> = m.iter().map(|(k, v)| format!("{v} {k}")).collect();
    std::fs::write(std::path::Path::new(&out).join("_missing.txt"), report.join("\n")).unwrap();
    println!("{ok} translated, {bad} failed");
}

#[test]
fn pissy_rivals_scripts_translate() {
    let drain = "function opponentNoteHit()\n       health = getProperty('health')\n    if getProperty('health') > 0.01 then\n       setProperty('health', health- 0.01);\n\tend\nend\n";
    let t = translate(drain, "data/pissy-rivals/script.lua", &Scope::Song("pissy-rivals".into())).unwrap();
    assert!(t.tape.contains("after note_hit(e) {"), "{}", t.tape);
    assert!(t.tape.contains("if !e.note.player {"), "{}", t.tape);
    assert!(t.tape.contains("stats.health = (health - 0.01);"), "{}", t.tape);
    assert!(!t.tape.contains("game"), "{}", t.tape);
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
    let video = "function onEndSong()\n\tif not allowEnd then\n\t\tstartVideo('pressk');\n\t\tallowEnd = true;\n\t\treturn Function_Stop;\n\tend\n\treturn Function_Continue;\nend\n";
    let t = translate(video, "data/pissy-rivals/video.lua", &Scope::Song("pissy-rivals".into())).unwrap();
    assert!(t.tape.contains("let mut allowEnd = none;"), "{}", t.tape);
    assert!(t.tape.contains("return \"stop\";"), "{}", t.tape);
    assert!(t.tape.contains("video.play(\"pressk\", #{ skip: true })"), "{}", t.tape);
    assert!(t.tape.contains("on song_end(e) {"), "{}", t.tape);
    assert_eq!(t.callbacks.iter().collect::<Vec<_>>(), ["onEndSong"]);
    assert_eq!(t.api.iter().collect::<Vec<_>>(), ["startVideo"]);
}

/// `dadGroup.x` is where the stage puts the character, before its own `position`.
#[test]
fn a_characters_spot_is_not_its_place() {
    let lua = "function onCreate()\n setProperty('saw.x', getProperty('dadGroup.x') + 500)\n setProperty('dad.y', 5)\n setProperty('boyfriendGroup.alpha', 0)\n doTweenY('t', 'gfGroup', 40, 1, 'linear')\n setCharacterX('bf', defaultBoyfriendX)\nend\n";
    let t = translate(lua, "stages/s.lua", &Scope::Stage("s".into())).unwrap();
    for want in ["(opponent.spot_x + 500)", "opponent.top = 5", "player.alpha = 0", "tween.to(spectator, #{ spot_y: 40 }", "player.spot_x = player.home_x"] {
        assert!(t.tape.contains(want), "{want}\n{}", t.tape);
    }
}

#[test]
fn psych_calls_become_mixtape_api() {
    let lua = "function onCreate()\n makeLuaSprite('bg', 'stage/bg', -100, 50)\n setScrollFactor('bg', 0.9, 0.9)\n addLuaSprite('bg', false)\n setProperty('bg.scale.x', 2)\n doTweenAlpha('fade', 'boyfriend', 0, 1.5, 'quadOut')\n runTimer('t', 2)\n setObjectOrder('bg', getObjectOrder('dadGroup'))\n if ratingName == 'Sick!' then debugPrint(curBeat) end\nend\n";
    let t = translate(lua, "stages/s.lua", &Scope::Stage("s".into())).unwrap();
    for want in [
        "sprite.load(\"stage/bg\", #{ x: (-100), y: 50, name: \"bg\" })",
        "find(\"bg\").parallax = [0.9, 0.9];",
        "stage.add(find(\"bg\"), #{ front: false });",
        "find(\"bg\").scale_x = 2;",
        "tween.to(player, #{ alpha: 0 }, 1.5, #{ ease: ease.quad_out, name: \"fade\"",
        "timer.every(2, 1, |i|",
        "find(\"bg\").below(opponent);",
        "(stats.accuracy >= 0.9 && stats.accuracy < 1.0)",
        "song.beat",
        "on load(e) {",
    ] {
        assert!(t.tape.contains(want), "missing {want}\n{}", t.tape);
    }
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
}

#[test]
fn values_and_operators() {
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
    let out = run(lua, "setup();\nshow();");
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
    assert!(t.tape.contains("floor_mod(song.beat, 4) == 0"), "{}", t.tape);
    assert!(t.tape.contains("on event(e) {\n    if onEvent(e.name, e.params.value1) == \"stop\" {"), "{}", t.tape);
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
    assert_eq!(run(lua, "setup(); show();"), "5 7\n9\ntrue\n2\n");
    let t = translate(lua, "data/x/script.lua", &Scope::Song("x".into())).unwrap();
    assert!(t.tape.contains("after note_hit(e) {\n    if opponentNoteHit != none {"), "{}", t.tape);
    assert!(t.callbacks.contains("opponentNoteHit"), "{:?}", t.callbacks);
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
}

#[test]
fn string_patterns() {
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

#[test]
fn library_additions_and_next() {
    let out = run(
        r#"
function math.clamp(x, a, b) return math.max(a, math.min(x, b)) end
print(math.clamp(7, 0, 5), math.clamp(-1, 0, 5))
local sum = 0
for i, v in next, {4, 5, 6} do sum = sum + i * v end
print(sum)
local t = nil or _G
t["a"] = 3
print(t["a"])
"#,
        "    setup();",
    );
    assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["5", "0", "32", "3"]);
}

#[test]
fn several_results() {
    let out = run(
        r#"
local function pos(a)
    if a == nil then return nil, nil end
    return a, a * 2
end
function through(a) return pos(a) end
local x, y = through(4)
print(x, y)
local p, q, r = 1, pos(5)
print(p, q, r)
print(pos(7) + 1)
local n, m = pos(nil)
print(n == nil, m == nil)
"#,
        "    setup();",
    );
    assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["4", "8", "1", "5", "10", "8", "true", "true"]);
}

#[test]
fn find_and_match_results() {
    let out = run(
        r#"
local s = '0.25,SineInOut'
local a, b = string.find(s, ',')
print(a, b, string.sub(s, b + 1))
local c, d = s:find('%a+')
print(c, d)
local n, w = string.match(s, '([%d.]+),(%a+)')
print(n, w)
local x, y = string.find(s, 'zz')
print(x == nil, y == nil)
"#,
        "    setup();",
    );
    assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["5", "5", "SineInOut", "6", "14", "0.25", "SineInOut", "true", "true"]);
}

/// `if cancelTween then`: Psych's functions are always there.
#[test]
fn asks_for_a_psych_function() {
    let t = translate("function onEvent(n)\n if cancelTween then cancelTween('camz') end\n if notOne then debugPrint('x') end\nend\n", "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.tape.contains("if true {"), "{}", t.tape);
    assert!(t.tape.contains("shared.get(\"notOne\", none)"), "{}", t.tape);
}

#[test]
fn property_paths() {
    assert_eq!(crate::property_path("cameraSpeed"), "cam.speed");
    assert_eq!(crate::property_path("defaultCamZoom"), "stage.zoom");
    assert_eq!(crate::property_path("boyfriend.alpha"), "player.alpha");
    assert_eq!(crate::property_path("mySprite.alpha"), "mySprite.alpha");
}

#[test]
fn haxe_inside_a_script() {
    let lua = "function onCreatePost()\n runHaxeCode([[\n var s:Float = FlxG.height / 720;\n game.updateIconsPosition = () -> {};\n game.updateIconsScale = (elapsed:Float) -> { game.iconP1.setGraphicSize(0, 140 * s); game.iconP1.updateHitbox(); };\n game.updateIconsScale(0);\n game.iconP1.animation.getByName(iconP1.char).flipX = false;\n game.iconP2.y = !ClientPrefs.data.downScroll ? FlxG.height - 22 : 22;\n ]])\nend\n";
    let t = translate(lua, "scripts/s.lua", &Scope::Global).unwrap();
    for want in ["hud.icon_player.height = ", "hud.icon_opponent.y = ", "hud.icon_player.flip = "] {
        assert!(t.tape.contains(want), "{want} missing in\n{}\n{:?}", t.tape, t.unsupported);
    }
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
    // One that can't be said is left out whole, and reported.
    let t = translate("function onCreate()\n runHaxeCode('var v = new FlxVideo(); v.play();')\nend\n", "scripts/s.lua", &Scope::Global).unwrap();
    assert!(!t.unsupported.is_empty());
}
