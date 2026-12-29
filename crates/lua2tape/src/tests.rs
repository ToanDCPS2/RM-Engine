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
fn a_changed_psych_variable_starts_as_psych_set_it() {
    let src = "function onCreate()\n\tif not seenCutscene then\n\t\tsetPropertyFromClass('PlayState','seenCutscene',true)\n\tend\nend\nfunction onUpdate()\n\tseenCutscene = true\n\tdacount = 1\nend\n";
    let t = translate(src, "data/deck/script.lua", &Scope::Song("deck".into())).unwrap();
    assert!(t.tape.contains("let mut seenCutscene = song.seen_cutscene;"), "{}", t.tape);
    assert!(t.tape.contains("let mut dacount = none;"), "{}", t.tape);
    assert!(!t.tape.contains("song.seen_cutscene = "), "{}", t.tape);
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
        "timer.every(2, 1, |nth_|",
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

/// A plain number is a place in the list of what's shown, not a depth.
#[test]
fn object_order_by_number() {
    let t = translate("function onCreate()\n setObjectOrder('a', 20)\n setObjectOrder('b', getObjectOrder('a'))\nend\n", "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.tape.contains(".place(20)") && t.tape.contains(".below("), "{}", t.tape);
}

/// The vocals taken over by a script: their length and time are milliseconds.
#[test]
fn haxe_vocals_and_icon() {
    let src = r#"
function onCreate()
    runHaxeCode([[
        var i:HealthIcon = new HealthIcon('gator', false);
        game.add(i);
        setVar("gatorIcon", i);
        var v = game.vocals;
        setVar("Mine", v);
    ]])
end
function onStepHit()
    runHaxeCode([[ if (Conductor.songPosition <= getVar("Mine").length) getVar("Mine").play(); ]])
    if getProperty('Mine.time') > 5 then debugPrint('x') end
end
"#;
    let t = translate(src, "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.tape.contains("sprite.icon(\"gator\")") && t.tape.contains(".length * 1000.0") && t.tape.contains("(find(\"Mine\").time * 1000.0)") && !t.tape.contains("len()"), "{}", t.tape);
}

/// Another script's own variable, not a shared one.
#[test]
fn another_scripts_global() {
    let src = "function onCreate()\n setGlobalFromScript('scripts/Cam', 'Zoom', 0.5)\n if getGlobalFromScript('scripts/Cam', 'Zoom') == 1 then x = 1 end\nend\n";
    let t = translate(src, "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.tape.contains("scripts.set_in(\"scripts/Cam\", \"Zoom\", 0.5)") && t.tape.contains("scripts.get_in(\"scripts/Cam\", \"Zoom\")"), "{}", t.tape);
}

/// A song name the mod sets itself is the one shown.
#[test]
fn song_name_from_the_mod() {
    let show = "function onUpdate()\n setTextString('T', '- '..getProperty('songName')..' -')\nend\n";
    let own = format!("function Set(n)\n runHaxeCode(\"setVar('songName','\"..n..\"')\")\nend\n{show}");
    let t = translate(&own, "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.tape.contains("shared.get(\"songName\", song.title)"), "{}", t.tape);
    let t = translate(show, "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.tape.contains("song.title") && !t.tape.contains("shared.get"), "{}", t.tape);
}

/// Notes still to come are found, changed and taken away by their place; the
/// size of pixel arrows is what `onCreate` leaves.
#[test]
fn notes_still_to_come() {
    let lua = "function onCreate()\n setPropertyFromClass('PlayState','daPixelZoom',3)\n for i=0,getProperty('unspawnNotes.length')-1 do\n  if getPropertyFromGroup('unspawnNotes',i,'noteType')=='x' then removeFromGroup('unspawnNotes',i) end\n end\n setPropertyFromGroup('strumLineNotes',0,'downScroll',true)\nend\nfunction onSongStart()\n setPropertyFromClass('PlayState','daPixelZoom',6)\nend\n";
    let t = translate(lua, "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
    for s in ["strum.pixel_size = 3", "strum.coming_count", "strum.remove(strum.coming(i))", ".downscroll = true"] {
        assert!(t.tape.contains(s), "{s}: {}", t.tape);
    }
    assert!(!t.tape.contains("strum.pixel_size = 6"), "{}", t.tape);
}

/// A character class the Lua picks: `Boyfriend` faces the player's way.
#[test]
fn character_class_by_name() {
    let lua = "function Make(t)\n local c='Boyfriend'\n if t=='DAD' then c='Character' end\n runHaxeCode([[\n var C:]]..c..[[;\n C = new ]]..c..[[(1,2,'x');\n game.add(C);\n setVar('m',C);\n ]])\nend\n";
    let t = translate(lua, "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.unsupported.is_empty() && t.tape.contains("player: (") && t.tape.contains("== \"Boyfriend\""), "{:?}\n{}", t.unsupported, t.tape);
}

/// Whose icon shows, and characters' health bar colours.
#[test]
fn icon_name_and_health_colors() {
    let lua = "function onUpdate()\n if getProperty('iconP1.char')=='alexis' then\n  local r=getProperty('dad.healthColorArray[0]')\n  local a=getProperty('Alexis.healthColorArray')\n  setHealthBarColors(r,a[1])\n end\nend\n";
    let t = translate(lua, "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
    for s in ["hud.icon_player.icon", "opponent.health_color[0]", "numbered("] {
        assert!(t.tape.contains(s), "{s}: {}", t.tape);
    }
}

/// A mistake of the mod's own is reported, not changed.
#[test]
fn a_mods_own_mistakes() {
    let lua = "function onCreate()\n setProperty('my-icon.y',20)\nend\nfunction onUpdate()\n setProperty('my-icon.x', getProperty(\"iconP1.x\"))\nend\n";
    let t = translate(lua, "stages/s.lua", &Scope::Global).unwrap();
    assert_eq!(t.mod_bugs.len(), 1, "{:?}", t.mod_bugs);
    assert!(t.tape.contains("find(\"my-icon\").y = 20"), "{}", t.tape);
    // One that asks which way the notes scroll is fine.
    let ok = lua.replace("setProperty('my-icon.y',20)", "if downscroll then setProperty('my-icon.y',20) end");
    assert!(translate(&ok, "stages/s.lua", &Scope::Global).unwrap().mod_bugs.is_empty());
}

/// hxCodec's player, set up over several lines, is one call.
#[test]
fn haxe_video_player() {
    let whole = "function Play(name)\n runHaxeCode([[\n var filepath:String = Paths.video(\"]]..name..[[\");\n var video:MP4Handler = new MP4Handler();\n video.playVideo(filepath);\n video.finishCallback = function()\n {\n\n game.callOnLuas(\"onFinishedVideo\",[\"]]..name..[[\"]);\n return;\n }\n ]])\nend\n";
    let t = translate(whole, "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.unsupported.is_empty() && t.tape.contains("video.play(") && t.tape.contains("done:"), "{:?}\n{}", t.unsupported, t.tape);
    let sprite = "function Make(tag,x,y,name)\n runHaxeCode([[\n var filepath:String = Paths.video(\"]]..name..[[\");\n var Video:MP4Handler = new MP4Handler();\n Video.playVideo(filepath);\n Video.alpha=0;\n setVar(\"]]..tag..[[\"+\"Video\",Video);\n Video.readyCallback = function()\n {\n Video.volume=0;\n var VideoSprite:FlxSprite= new FlxSprite(]]..x..[[,]]..y..[[).loadGraphic(Video.bitmapData);\n game.add(VideoSprite);\n setVar(\"]]..tag..[[\",VideoSprite);\n }\n Video.finishCallback = function()\n {\n game.callOnLuas(\"onFinishedSpriteVideo\",[\"]]..tag..[[\",\"]]..name..[[\"]);\n return;\n }\n ]])\nend\n";
    let t = translate(sprite, "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.unsupported.is_empty() && t.tape.contains("video.sprite(") && t.tape.contains("volume:"), "{:?}\n{}", t.unsupported, t.tape);
}

/// Notes a script takes out and lets drift from the receptors are the engine's
/// own flying ones; reversed plays and frame counts come through.
#[test]
fn notes_that_fly_out() {
    let lua = "function onSpawnNote(id, d, noteType, sus)\n if noteType == 'Drift' then\n  runHaxeCode([[ game.notes.remove(note, true); note.visible = false; getVar('Away').insert(0, note); ]])\n end\nend\nfunction onUpdatePost()\n gap = getSongPosition() - getProperty('Away.members[0].' .. 'strumTime')\n setProperty('Away.members[0].' .. 'visible', true)\nend\n";
    // (Written through a helper, as scripts do.)
    let lua = lua.replace("getProperty('Away.members[0].' .. 'strumTime')", "Get(0, 'strumTime')").replace("setProperty('Away.members[0].' .. 'visible', true)", "Set(0, 'visible', true)");
    let t = translate(&lua, "custom_notetypes/Drift.lua", &Scope::Global).unwrap();
    assert!(t.unsupported.is_empty() && t.tape.contains("\"flies_out\", true") && t.tape.contains("\"Drift\""), "{:?}\n{}", t.unsupported, t.tape);

    let t = translate("function onCreate()\n playAnim('dad', 'spin', true, true)\n x = getProperty('dad.animation.curAnim.numFrames') / 24\nend\n", "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.unsupported.is_empty() && t.tape.contains("force: true, reverse: true") && t.tape.contains("opponent.frame_count"), "{:?}\n{}", t.unsupported, t.tape);
}

/// A tag only known while running may be a character's: placed by its edge, as Psych does.
#[test]
fn places_by_tag() {
    let t = translate("function Put(tag, x)\n setProperty(tag..'.x', x)\n setProperty('bg.x', getProperty(tag..'.y'))\nend\nfunction onCreate()\n Put('dad', -300)\nend\n", "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.tape.contains("put_edge(find(text_of(tag)), \"x\", x)") && t.tape.contains("find(\"bg\").x = edge_of(find(text_of(tag)), \"y\")"), "{}", t.tape);
}

/// A camera the script made and keeps zooms like the others.
#[test]
fn a_cameras_zoom_by_tag() {
    let t = translate("function onUpdate()\n setProperty('NoteCam.zoom', getProperty('camHUD.zoom'))\nend\n", "scripts/s.lua", &Scope::Global).unwrap();
    assert!(t.unsupported.is_empty() && t.tape.contains("find(\"NoteCam\").zoom = cam.hud.zoom"), "{:?}\n{}", t.unsupported, t.tape);
}

/// Both strumlines moved to a camera of the script's.
#[test]
fn strumlines_on_a_camera() {
    let t = translate("function onCreatePost()\n runHaxeCode([[ game.strumLineNotes.camera = getVar('CamStrum'); ]])\nend\n", "stages/s.lua", &Scope::Global).unwrap();
    assert!(t.unsupported.is_empty() && t.tape.contains("strums_camera(shared.get(\"CamStrum\""), "{:?}\n{}", t.unsupported, t.tape);
}

/// How solid a flash is: kept for a mod of Psych 0.6, as it was there.
#[test]
fn see_through_flashes() {
    let new = "function onCreate()\n cameraFlash('game', '0x6CFC0000', 0.5)\nend\n";
    let old = format!("{new}function onDestroy()\n setPropertyFromClass('GameOverSubstate', 'characterName', 'bf')\nend\n");
    assert!(translate(new, "scripts/s.lua", &Scope::Global).unwrap().tape.contains("\"0x6CFC0000\""));
    assert!(translate(&old, "scripts/s.lua", &Scope::Global).unwrap().tape.contains("color: \"#6CFC0000\""));
}

/// A pop-up screen with a camera of its own.
#[test]
fn a_screens_camera() {
    let src = "function onCustomSubstateCreate(name)\n runHaxeCode([[\n  var c:FlxCamera = new FlxCamera(-25,-25,FlxG.width+50,FlxG.height+50);\n  FlxG.cameras.add(c,false);\n  CustomSubstate.instance.camera=c;\n ]])\nend\n";
    let t = translate(src, "scripts/s.lua", &Scope::Global).unwrap().tape;
    assert!(t.contains("screen.camera = c;"), "{t}");
}

/// A timer's count and name may use the script's own `i`.
#[test]
fn timers_counted_by_i() {
    let t = translate("function onCreate()\n for i=1,3 do\n  runTimer('a'..i, 0.4, 4-i)\n end\nend\n", "scripts/s.lua", &Scope::Global).unwrap().tape;
    assert!(t.contains("(4 - i), timer_done((\"a\"") && t.contains("loops - nth - 1"), "{t}");
}

/// Psych's size of a character is the whole of it, not times its file's.
#[test]
fn a_characters_scale() {
    let t = translate("function onCreatePost()\n scaleObject('boyfriend', 1.5, 1.5)\n scaleObject('dad', 2, 2, false)\nend\n", "scripts/s.lua", &Scope::Global).unwrap().tape;
    assert!(t.contains("scale_actor(player, 1.5, 1.5, true)") && t.contains("scale_actor(opponent, 2, 2, false)") && t.contains("fn scale_actor("), "{t}");
}

/// A lane of the mod's own: its arrow a sprite, its notes moved into it.
#[test]
fn a_lane_of_its_own() {
    let src = r#"function onCreatePost()
 setPropertyFromGroup('unspawnNotes', 0, 'noteData', 4)
 runHaxeCode([[
  var N:Note=game.unspawnNotes[]]..0 ..[[];
  if(N.prevNote != null){ if(N.prevNote.isSustainNote){ N.prevNote.animation.play('hold',true); } }
  var s:StrumNote = new StrumNote(0, 50, 4, 1);
  s.frames = Paths.getSparrowAtlas('bar');
  s.animation.addByPrefix('static', 'bar0');
  s.updateHitbox();
  s.playAnim('static', true);
  game.playerStrums.add(s);
  s.downScroll = ClientPrefs.downScroll;
  game.strumLineNotes.add(s);
  setVar("Bar", s);
 ]])
end
function onUpdate()
 if keyPressed('space') then debugPrint('held') end
end
"#;
    let t = translate(src, "scripts/s.lua", &Scope::Global).unwrap();
    for has in ["strum.coming(0)", ".prev.is_trail", "strum_sprite(0, 50)", "strum.player.add_lane(s, #{ key: \"space\" })", "input.key(\"space\")"] {
        assert!(t.tape.contains(has), "{has}\n{:?}\n{}", t.unsupported, t.tape);
    }
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
}

#[test]
fn notes_of_a_scripts_own() {
    let src = r#"function onCreatePost()
 addOffset('arm', 'idle', 4, 5)
 runHaxeCode([[
  var D:SwagSong;
  D = Song.loadFromJson('tune-Real', 'tune');
  for (s in D.notes) { for (r in s.sectionNotes) {
    var Last:Note = game.unspawnNotes[Std.int(game.unspawnNotes.length - 1)];
    var N:Note = new Note(r[0], Std.int(r[1] % 4), Last);
    N.sustainLength = r[2];
    N.noteType = 'X';
    N.scrollFactor.set();
    game.unspawnNotes.push(N);
    var T:Note = new Note(r[0], 1, N, true);
    N.tail.push(T);
    T.parent = N;
    game.unspawnNotes.push(T);
  } }
  game.unspawnNotes.sort(function(a:Note, b:Note){ return FlxSort.byValues(FlxSort.ASCENDING, a.strumTime, b.strumTime); });
 ]])
end
function onStepHit()
 runHaxeCode([[
  for (n in game.unspawnNotes) { if (!n.spawned) { game.notes.insert(0, n); n.spawned = true; game.unspawnNotes.splice(0, 1); } }
  game.healthBar.createGradientBar([0xFF000000, 0xFFFFFFFF], [0xFF00FF00], 1, 90);
  game.healthBar.updateBar();
 ]])
end
"#;
    let t = translate(src, "data/tune/s.lua", &Scope::Global).unwrap();
    for has in ["chart_of(\"tune\", difficulty_in(\"tune-Real\", \"tune\"))", "strum.new_note(", ".length_ms = ", "strum.add(N)", "N.trail", "if !(true)", "hud.health_colors([", "exact: true"] {
        assert!(t.tape.contains(has), "{has}\n{:?}\n{}", t.unsupported, t.tape);
    }
    assert!(!t.tape.contains("song.load("), "{}", t.tape);
    assert!(t.unsupported.is_empty(), "{:?}", t.unsupported);
}

/// `string.format`'s widths: a colour's zeros, a clock's, and columns.
#[test]
fn format_widths() {
    let out = run(
        r#"
function onCreate()
    print(string.format("%02x%02x%02x", 63, 9, 4))
    print(string.format("%02d:%02d|%04d|%05.1f", 3, 7, -5, 2.5))
    print(string.format("[%4s][%-4s][%3d][%+d]", "ab", "cd", 12, 4))
end
"#,
        "onCreate();",
    );
    assert_eq!(out.lines().collect::<Vec<_>>(), ["3f0904", "03:07|-005|002.5", "[  ab][cd  ][ 12][+4]"]);
}

/// Arrows and note loops in Haxe: a counted lane goes with the player's keys, a note's place is the note.
#[test]
fn a_third_set_of_arrows() {
    let src = r#"
function onCreate()
    for i=1,4 do
        runHaxeCode([[ var s = new StrumNote(0, 50, 3+]]..i..[[, 1); game.playerStrums.add(s); ]])
    end
end
function onUpdate()
    setPropertyFromGroup('unspawnNotes', 0, 'colorSwap.saturation', 50)
    runHaxeCode([[
        game.notes.forEachAlive(function(daNote:Note) {
            if (daNote.noteData > 3 && daNote.canBeHit) {
                daNote.wasGoodHit = true;
                game.callOnLuas('rate', [game.notes.members.indexOf(daNote)]);
            }
        });
    ]])
end
"#;
    let out = translate(src, "test.lua", &Scope::Global).unwrap_or_else(|e| panic!("{e}")).tape;
    for has in ["key: \"notes\"", "for mut daNote in strum.notes()", "daNote.lane > 3", "daNote.can_hit", "daNote.hit = true", "[daNote]", "\"saturation\", 50"] {
        assert!(out.contains(has), "{has} missing in:\n{out}");
    }
}

/// `FlxG.keys` asked for through Lua's class reader.
#[test]
fn keyboard_keys_from_the_class_reader() {
    let src = "function onUpdatePost()\n if getPropertyFromClass('flixel.FlxG', 'keys.justPressed.LEFT') or getPropertyFromClass('flixel.FlxG', 'keys.pressed.SPACE') then playSound('x') end\nend\n";
    let out = translate(src, "test.lua", &Scope::Global).unwrap_or_else(|e| panic!("{e}"));
    assert!(out.tape.contains("input.key_just(\"left\")") && out.tape.contains("input.key(\"space\")"), "{}", out.tape);
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
}

/// Strums of a group named while running, fades cleared, Psych's windows and hidden ratings.
#[test]
fn whitty_scripts_translate() {
    let src = "function onEvent(n,v)\n local set = 'opponentStrums'\n setPropertyFromGroup(set, tonumber(v) % 4, 'visible', v == '1')\n setProperty('camHUD._fxFadeAlpha', 0)\n setProperty('dad.heyTimer', 20)\n setPropertyFromClass('ClientPrefs', 'hideHud', true)\n setProperty('debugKeysChart', null)\n local t = getPropertyFromClass('flixel.FlxG', 'game.ticks')\n if t < getPropertyFromClass('ClientPrefs', 'sickWindow') then playSound('x') end\nend\n";
    let out = translate(src, "test.lua", &Scope::Global).unwrap_or_else(|e| panic!("{e}"));
    for has in ["set(lane_in(", "\"visible\"", "cam.hud.clear_fade()", "opponent.pose_time = 20", "hud.show_ratings = !(true)", "screen.time * 1000.0", "45.0"] {
        assert!(out.tape.contains(has), "{has} missing in:\n{}", out.tape);
    }
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
}

/// A tag made from variables is the one from when the tween began, not when it ended.
#[test]
fn tags_from_variables_are_taken_at_once() {
    let src = "local who = 'whit'\nlocal n = 2\nfunction onBeatHit()\n doTweenX('to' .. who, 'a', 1, 0.3, 'linear')\n runTimer(who, 1, n)\n doTweenX('plain', 'a', 1, 0.3, 'linear')\n runTimer('t', 1, 3)\n who = 'bf'\nend";
    let out = translate(src, "test.lua", &Scope::Global).unwrap_or_else(|e| panic!("{e}"));
    for has in ["done: tag_done(\"onTweenCompleted\", (\"to\"", "timer_done(who, n)", "scripts.call(\"onTweenCompleted\", \"plain\")", "scripts.call(\"onTimerCompleted\", \"t\", 3"] {
        assert!(out.tape.contains(has), "{has} missing in:\n{}", out.tape);
    }
}
