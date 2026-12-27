# Mixtape

**Mixtape** (`.tape`) is RM Engine's own scripting language. It reads like
Rust, it's forgiving like a scripting language, and its error messages are
written for people who are new to programming.

```rust
// songs/bopeebo/combo.tape
let mut best = 0;

after note_hit(e) {
    if stats.combo > best {
        best = stats.combo;
        if best % 50 == 0 { print("{best} combo!"); }
    }
}
```

This page is about the language. What a script can do in the game (move the
camera, change the arrows, add sprites, ...) is the **Mixtape API**:
[its reference](../mixtape-api/reference/README.md) lists every name, and the
[main README](../../README.md#making-a-mod) says where scripts go.

The language has a lexer, a parser, a compiler to bytecode and a stack VM, and
nothing in it needs the game:

```
cargo run --release -p mixtape -- crates/mixtape/examples/notes.tape
cargo run --release -p mixtape -- --check my_script.tape
```

## A quick tour

### Values

| Type | Examples |
|---|---|
| `int` | `0`, `-3`, `1_000`, `0xff` |
| `float` | `1.5`, `2.0`, `1e-3` |
| `bool` | `true`, `false` |
| `string` | `"hi"`, `"score: {score}"` (`{...}` puts a value in; `{{` is a plain brace) |
| `none` | nothing (Mixtape has no `null`) |
| `list` | `[1, 2, 3]` |
| `map` | `#{ name: "bf", "hp": 2 }` (bare-word keys are strings) |
| `range` | `0..10` (0 to 9), `1..=10` (1 to 10) |
| `fn` | `fn add(a, b) { a + b }`, `\|x\| x * 2` |

`7 / 2` is `3` (whole numbers stay whole) and `7.0 / 2` is `3.5`. Mixing an
`int` and a `float` gives a `float`.

### Variables

```rust
let name = "Pico";      // can't change
let mut score = 0;      // can change
score += 100;
let label: string = "ok";  // types are optional; given, they're checked
```

Changing a variable that isn't `mut` is caught before the script runs, with
the fix in the message.

### Functions and closures

```rust
fn heal(hp: float, amount: float) -> float {
    (hp + amount).min(2.0)      // the last line without `;` is the result
}

let double = |x| x * 2;

fn counter() {
    let mut n = 0;
    || { n += 1; n }            // closures keep the variables they use
}
let next = counter();
next(); next();                 // 1, then 2
```

A function can be used before it's declared. A `fn` inside a function is a
local helper.

### Control flow

```rust
if hp < 0.5 { print("careful!"); } else if hp > 1.5 { print("healthy"); }

let rank = if score > 1000 { "S" } else { "A" };   // `if` gives a value

for i in 0..4 { print(i); }
for (key, value) in #{ a: 1, b: 2 } { print("{key} = {value}"); }
for (i, item) in ["x", "y"].enumerate() { print(i, item); }

while hp > 0.0 { hp -= 0.1; }

let found = loop {
    n += 1;
    if n > 10 { break n; }   // `loop` can give a value back with `break`
};
```

Conditions must be `true` or `false`. `if count { }` is an error that tells
you to write `if count > 0 { }`.

### Structs and methods

```rust
struct Note { time: float, lane: int, hit: bool }

impl Note {
    fn new(time: float, lane: int) -> Self {
        Note { time, lane, hit: false }       // `time` is short for `time: time`
    }
    fn is_left(&self) -> bool { self.lane == 0 }
    fn press(&mut self) { self.hit = true; }  // `&mut self` to change fields
}

let n = Note::new(1.5, 0);
n.press();
print(n);   // Note { time: 1.5, lane: 0, hit: true }
```

### Enums and `match`

```rust
enum Phase { Intro, Drop(int), Outro }

let text = match phase {
    Phase::Intro => "intro",
    Phase::Drop(n) if n > 2 => "big drop {n}",   // `if` adds a guard
    Phase::Drop(n) => "drop {n}",
    _ => "the rest",
};

match score {
    90..=100 => "S",
    70..90 => "A",
    0 | 1 => "zero-ish",
    _ => "keep going",
}
```

### Event blocks

A game script is made of blocks for the events it wants to hear:

```rust
on beat(e) {            // before the engine does what it does on a beat
    if e.beat % 4 == 0 { cam.bump(); }
}

on note_miss(e) {
    e.cancel();         // the engine skips it: no miss is counted
}

after note_hit(e) {     // once the hit has counted
    print(e.note.lane);
}
```

`e` can be left out (`on update { }`). A file can have several blocks for one
event; they run top to bottom. `e.stop()` keeps later scripts from hearing it.

### Things of the engine's

`cam.world`, a sprite or a character belongs to the engine. Its fields can be
set without `mut`: `let logo = sprite.load("logo"); logo.x = 5.0;`. Mixtape's own
data (structs, lists, maps) still needs `let mut` to change.

A script can also have a `class` that extends one of the engine's older classes.
That's there for scripts converted from the official game's mods; new ones don't need it.

### Sharing

Lists, maps and structs are shared. `let b = a;` gives a second name for the
same list, so a function can change what it's given. To get a separate copy,
use `a.clone()`.

## Built-ins

- **Functions:** `print(...)`, `trace(...)`, `type_of(x)`, `is_a(x, "Type")`,
  `assert(cond, msg)`, `assert_eq(a, b)`, `panic(msg)`, `min(a, b)`,
  `max(a, b)`, `random()`, `random(lo, hi)`, `range(n)`, `pairs(map_or_list)`
  (for `for (k, v) in pairs(m)`), `hx_map()` (a Haxe `Map` for the engine),
  `bit_and bit_or bit_xor bit_shl bit_shr`.
- **Strings:** `"a" + x` joins a string with anything.
- **`math::`:** `sin cos tan asin acos atan2 sqrt exp ln log10 lerp PI TAU`.
- **Numbers:** `abs sign min max clamp floor ceil round sqrt pow lerp sin
  cos to_int to_float to_string`.
- **String methods:** `len is_empty to_upper to_lower trim contains starts_with
  ends_with split lines replace find slice repeat chars to_int to_float`.
- **Lists:** `len is_empty push pop insert remove clear extend contains
  index_of count first last get slice reverse sort sort_by join map filter
  find any all for_each enumerate sum min max random shuffle clone`.
- **Maps:** `len is_empty get insert remove contains_key keys values
  entries clear clone` (and `map.key` reads a string key).

## Errors

```
error: `Note` has no field called `tiem`
 --> notes.tape:6:17
  |
6 |         print(n.tiem);
  |                 ^^^^
   = help: did you mean `time`?
   = in `main` at notes.tape:6:17
```

Typos get a "did you mean". Words from other languages (`var`, `null`,
`function`, `elif`, `and`, `this`, single quotes) get a pointer to Mixtape's
way. A loop that never ends is stopped after a step limit the engine sets.

## For the engine: embedding

```rust
let mut vm = mixtape::Vm::new();
vm.set_builtin("dad", Value::Host(HostRef { kind: CHARACTER, id: 1 }));
let song = vm.load(&mut host, "song.tape", &src)?;          // runs the top level
vm.call(&mut host, song, "on_beat_hit", &[Value::Int(4)])?; // Ok(None) if it has no such hook
```

Engine objects are `HostRef` handles. The engine's `Host` implementation
answers `get`, `set` and `call` on them and can call scripts back
(`vm.call_value`).
