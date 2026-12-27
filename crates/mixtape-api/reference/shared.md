# `shared`

A place every script in the song can read and write: shared.anything = value. It lasts until the song ends.

| Name | What it does |
|---|---|
| `shared.get(name, default?)` | A shared value by name (shared.name works too). |
| `shared.set(name, value)` | Share a value by name (shared.name = v works too). |
| `shared.has(name)` | Whether a shared value exists. |

## Examples

```rust
let n = shared.get("hits", 0);
```
