# `tween`

Move numbers (and colours) over time: positions, alpha, zoom, anything with a numeric field.

| Name | What it does |
|---|---|
| `tween.to(obj, fields, time, options = #{ ease: "linear", delay: 0, done: none })` | Tween fields of an object to new values. A `color` field blends through colour space. |
| `tween.number(from, to, time, each, options = #{})` | Tween a number, handing each value to a function. |
| `tween.stop(obj, fields = all)` | Stop the tweens of an object (or only of some fields). |
| `tween.path(target, points, time, opts?)` | Move along curves through the points. |

## Examples

```rust
tween.to(player, #{ x: 400.0, alpha: 0.5 }, beats(2), #{ ease: "quad_out", done: || print("there") });
tween.number(0.0, 1.0, 2.0, |v| print(v));
tween.stop(player, ["x"]);
```
