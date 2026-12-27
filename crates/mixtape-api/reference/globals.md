# Global functions

Functions every script can call without a namespace.

| Name | What it does |
|---|---|
| `beats(n)` | A musical duration of n beats. Any time argument takes one (or plain seconds). |
| `steps(n)` | A musical duration of n steps (a quarter beat each). |
| `rgb(r, g, b)` | A colour from red, green and blue (0-255). |
| `mix(a, b, t)` | Between two numbers or two colours: t of the way from a to b (0 is a, 1 is b). |
| `print(values)` | Write to the log and the script console. |
| `get(obj, field)` | Read a field by name, for names worked out while the script runs. Paths with dots work: get(player, "scale"). |
| `set(obj, field, value)` | Write a field by name. |
| `find(name)` | An object by name: a slot ("player"), a camera ("cam.hud"), a stage item, or a shared value. |
| `hex(text)` | A colour from text: "FF0000", "#ff0000", "0xFFFF0000" or a name like "red". |

## Examples

```rust
tween.to(player, #{ alpha: 0.0 }, beats(2));
timer.after(steps(2), || cam.bump());
sky.color = rgb(255, 128, 0);
eyes.color = mix("#ffffff", "#6f96ce", 0.5);
let a = get(strum.player.lane(i), "alpha");
set(strum.player.lane(i), "alpha", 0.5);
find("player").play("hey");
```
