# `cam`

Cameras: the world view (cam.world), the HUD view (cam.hud) and the one over both (cam.top).

| Name | What it does |
|---|---|
| `cam.world: camera` | The camera that shows the stage. |
| `cam.hud: camera` | The camera that shows the HUD and the strumlines. |
| `cam.top: camera` | The camera over both, for cutscenes and fades. |
| `cam.shake(power = 0.01, time = 0.3)` | Shake the world camera (power is a share of the screen). |
| `cam.flash(options = #{ color: "white", time: 1.0 })` | Flash the world camera. force: false does nothing while an earlier flash is still going. |
| `cam.fade(options = #{ color: "black", time: 1.0, out: true })` | Fade the world camera to a colour (out: false fades back in). |
| `cam.clear_fade()` | Take the world camera's fade away at once. |
| `cam.focus(target, options = #{ beats: "follow", ease: "linear" })` | Aim the world camera at a slot ("player", "opponent", "spectator"), an actor or a position. beats: 0 snaps, "follow" follows smoothly, a number tweens over that many beats. hold: true keeps a converted Psych song's sections from taking the camera back until the chart's next camera event. |
| `cam.snap()` | Jump straight to the point the camera follows. |
| `cam.zoom_to(zoom, options = #{ beats: 0, ease: "linear" })` | Change the zoom the world camera rests at. |
| `cam.bump(world = 0.015, hud = 0.03)` | One beat bop now. |
| `camera.zoom: float` | The camera's zoom (the world camera eases back to its resting zoom). |
| `camera.angle: float` | Rotation in degrees. |
| `camera.alpha: float` | Opacity, 0 to 1. |
| `camera.visible: bool` | Shown or hidden. |
| `camera.shake(power = 0.01, time = 0.3)` | Shake this camera. |
| `camera.flash(options)` | Flash this camera. |
| `camera.fade(options)` | Fade this camera. |
| `camera.clear_fade()` | Take this camera's fade away at once. |
| `cam.speed: float` | How fast the camera catches up with its target (1 is the normal speed). |
| `cam.lock(locked)` | Stop chart camera events and the per-section camera from moving the camera (false lets them again). |
| `cam.bop(opts)` | The beat bop: every n beats, how much each camera zooms in. every: 0 turns it off. |
| `cam.follow: [x, y]` | The point the camera is following. Writing pins it there until the next cam.focus. |
| `cam.front: camera (read only)` | The camera drawn over all the others. |
| `cam.add(opts?)` | A new camera layer, drawn above (or below) another camera; it has its own zoom, shake, flash, alpha and shaders. |
| `cam.target: string (read only)` | What the camera last focused on: "player", "opponent", "spectator", or a camera node's name. |
| `cam.turn: string (read only)` | Whose turn it is: "player" or "opponent". The same as the target, except on the spectator, where the chart's camera event says whose side they sing for (`turn`). |
| `cam.bopping: bool` | Whether the camera zooms on the beat. |
| `cam.locked: bool` | True while chart camera events leave the camera alone (cam.lock). |
| `cam.follow_x: float` | The point the camera moves toward: x. |
| `cam.follow_y: float` | The point the camera moves toward: y. |
| `cam.at_x: float` | Where the middle of the camera is now, on its way to the point it follows: x. |
| `cam.at_y: float` | Where the middle of the camera is now, on its way to the point it follows: y. |
| `camera.x: float` | Where the camera's picture sits on the screen: shifts the whole layer. |
| `camera.y: float` | Where the camera's picture sits on the screen: shifts the whole layer. |
| `camera.scroll_x: float` | The camera's position in the world: x. |
| `camera.scroll_y: float` | The camera's position in the world: y. |
| `camera.shaders: list` | Shaders drawn over everything this camera shows. |
| `camera.color: color` | Tint over the camera's picture. |
| `cam.background: color` | The colour behind the stage (black). |
| `cam.zoom_decay: float` | How fast the zoom eases back after a bop: 1 is the stage's own speed. |
| `cam.bop_strength: float` | How strong the beat zooms are: 1 is normal. |
| `cam.move(c, opts?)` | Put a camera just over or under another in the drawing order (on top without either). |
| `cam.reset()` | Put the camera back where the stage has it. |
| `cam.offset_x: number` | How far the camera sits from its target, across. |
| `cam.offset_y: number` | How far the camera sits from its target, down. |
| `camera.width: float` | How wide the camera's picture is. The world camera is black outside its picture. |
| `camera.height: float` | How tall the camera's picture is. |
| `camera.track(sprite, speed = 1.0)` | Keep a sprite in the middle of the world camera from now on; none stops it. speed is how much of the way it goes each frame (1: at once). |
| `camera.still_box: [x, y, width, height]` | The part of the picture a tracked sprite can move in before the camera follows (none: its own size, in the middle). |
| `camera.min_x: float` | The furthest left the world camera shows (none: no limit). |
| `camera.min_y: float` | The furthest up the world camera shows (none: no limit). |
| `camera.max_x: float` | The furthest right the world camera shows (none: no limit). |
| `camera.max_y: float` | The furthest down the world camera shows (none: no limit). |

## Examples

```rust
cam.shake(0.02, 0.5);
cam.flash(#{ color: "#ff0000", time: 0.5 });
cam.focus("opponent", #{ beats: 2, ease: "quad_out" });
cam.snap();
cam.zoom_to(1.2, #{ beats: 4, ease: "sine_in_out" });
cam.hud.shake(0.005, 0.2);
cam.lock(true); cam.focus([640.0, 360.0], #{ beats: 0 });
cam.bop(#{ every: 1, world: 0.03, hud: 0.05 });
let overlay = cam.add(#{ above: cam.hud });
cam.world.track(hero);
```
