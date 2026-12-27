# `save`

Values your mod keeps between plays, saved in the player's data folder.

| Name | What it does |
|---|---|
| `save.get(key, default?)` | A saved value, or default when it was never saved. |
| `save.set(key, value)` | Save a value (numbers, text, true/false, lists, maps). |
| `save.remove(key)` | Forget a saved value. |
| `save.flush()` | Write the save to disk now (it's also written when the song ends). |
| `save.remove_all(prefix)` | Remove every saved value whose name starts with prefix. |
| `save.beaten(song, opts?)` | Whether the song was ever cleared. |
| `save.beaten_week(week, opts?)` | Whether the week was ever cleared. |

## Examples

```rust
let wins = save.get("wins", 0);
```
