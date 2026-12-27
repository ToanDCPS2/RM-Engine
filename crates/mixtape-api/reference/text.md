# `text`

Text you place on the stage or the HUD.

| Name | What it does |
|---|---|
| `text.new(text, opts?)` | A text object. Add it with hud.add(t) or stage.add(t). |
| `text.text: string` | What it says. |
| `text.x: float` | Left edge. |
| `text.y: float` | Top edge. |
| `text.size: float` | Font size. |
| `text.font: string` | A font in fonts/ ("vcr" is the game's). |
| `text.spacing: float` | Extra room after each letter in pixels (less when negative). |
| `text.color: color` | Text colour. |
| `text.outline: float` | Outline thickness (0 for none). |
| `text.outline_color: color` | Outline colour. |
| `text.background: color` | A solid colour behind the text (none: see-through). |
| `text.align: string` | "left", "center" or "right" inside its width. |
| `text.width: float` | The box width text wraps in (set 0 for no wrapping; then it reads as how wide the text is). |
| `text.alpha: float` | 0 invisible to 1 solid. |
| `text.visible: bool` | Drawn or not. |
| `text.scale: float` | Its size, times this, about its middle: a number, or [x, y]. |
| `text.scale_x: float` | Width multiplier. |
| `text.scale_y: float` | Height multiplier. |
| `text.smooth: bool` | Smooth it when it is scaled or turned. Off by default: hard pixels. |
| `text.angle: float` | Rotation in degrees. |
| `text.update_size()` | Work its width and height out again after a scale, so x and y are its scaled corner. |
| `text.remove()` | Stop drawing it. |
| `text.italic: bool` | Slanted text. *(planned)* |
| `text.name: string` | Its name: find(name) finds it from any script. |
| `text.camera: camera` | The camera it's drawn on. |
| `text.letters(text, opts?)` | Text in the menus' big bold letters: a group whose `letters` are sprites of their own, to move or animate one by one. |
| `group.place: int` | For text.letters in a list: how many lines below the chosen one it is (0 is the chosen one). Yours to read and set; nothing moves by itself. |
| `text.scrolling(text, opts?)` | A row of repeated text that scrolls (Freeplay); `speed_x` is pixels a second. |

## Examples

```rust
let label = text.new("Hello", #{ size: 32, font: "vcr", outline: 2 });
let t = text.letters("HELLO", #{ x: 640, y: 80, align: "center" }); hud.add(t);
```
