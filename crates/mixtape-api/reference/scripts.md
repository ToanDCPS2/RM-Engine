# `scripts`

The song's other scripts.

| Name | What it does |
|---|---|
| `scripts.call(name, args?)` | Call the function with this name in every script that has it. |
| `scripts.load(name)` | Start a script while the song plays: one in shared/scripts/added/, or any by its path in the mod. |
| `scripts.stop(path)` | Stop a running script: none of its blocks run any more. False if it wasn't running. |
| `scripts.running(path)` | Whether a script is running, by its path in the mod (or in shared/scripts/). |
| `scripts.call_with(name, args)` | scripts.call with the arguments in a list. |
| `scripts.call_others(name, args?)` | scripts.call_with, but not in the script that calls it. |
| `scripts.get_in(path, name)` | A top-level variable of one running script, by its path in the mod (or in shared/scripts/). none if it isn't running or has no such variable. |
| `scripts.set_in(path, name, value)` | Set a top-level variable of one running script. False if it isn't running or has no such variable. |
| `scripts.call_in(path, name, args?)` | Call a function in one running script, by its path in the mod (or in shared/scripts/). Nothing happens if it isn't running. |

## Examples

```rust
scripts.load("states/game_over");
scripts.set_in("camera", "zoom", 1.2);
```
