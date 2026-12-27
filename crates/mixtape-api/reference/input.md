# `input`

Keys and controls. Control names: left, down, up, right, accept, back, pause, reset.

| Name | What it does |
|---|---|
| `input.pressed(control)` | True while a control is held. |
| `input.just_pressed(control)` | True on the frame a control goes down. |
| `input.released(control)` | True on the frame a control comes up. |
| `input.key(key)` | True while a keyboard key is held ("space", "a", "f1", "shift" ...). |
| `input.key_just(key)` | True on the frame a keyboard key goes down. |
| `input.key_released(key)` | True on the frame a keyboard key is let go. |
| `input.mouse_x: float (read only)` | The mouse's x on the screen. |
| `input.mouse_y: float (read only)` | The mouse's y on the screen. |
| `input.mouse(button?)` | True while a mouse button (left, right, middle) is held. |
| `input.mouse_just(button?)` | True on the frame a mouse button is pressed. |
| `input.mouse_released(button?)` | True on the frame a mouse button is let go. |
| `input.mouse_visible: bool` | Show the mouse pointer during the song. |
| `input.locked: bool` | The player's keys do nothing. |
| `input.key_name(control)` | The key for a control, to show the player (`"cutscene_advance"`). |

## Examples

```rust
if input.pressed("left") { ... }
```
