# `screen`

The game window and pop-up screens.

| Name | What it does |
|---|---|
| `screen.width: float (read only)` | The screen's width (1280). |
| `screen.height: float (read only)` | The screen's height (720). |
| `screen.icon: string` | The window's icon: a picture of the mod, by its path. The game's own comes back after the song. |
| `screen.title: string` | The window's title. |
| `screen.fullscreen: bool (read only)` | Full screen or windowed. |
| `screen.fps_visible: bool (read only)` | Show the frame counter. *(planned)* |
| `screen.open(name, opts?)` | Open a pop-up screen over the song. With `pause: true` the song and the stage stand still until it closes. Scripts get on screen_open / screen_update / screen_close. |
| `screen.stage_moves: bool` | Under a screen that paused the song: true lets the stage and characters keep moving (the music stays paused). |
| `screen.camera: camera` | The camera the open pop-up screen is drawn on: what `screen.add` adds goes there. cam.top unless a script gives it one of its own; every screen starts with cam.top. |
| `screen.close()` | Close the pop-up screen. |
| `screen.add(s)` | Show a sprite or text on the pop-up screen. |
| `screen.dt: number (read only)` | This frame's seconds. |
| `screen.time: number (read only)` | Seconds since the game opened. It never stops, so it suits things that wave or blink. |

## Examples

```rust
screen.camera = cam.add(#{ x: 0, y: 0, width: 640, height: 720 });
```
