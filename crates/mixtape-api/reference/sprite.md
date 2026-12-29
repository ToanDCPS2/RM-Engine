# `sprite`

Images and animated sheets you make and place. A sprite shows once you add it: stage.add(s) or hud.add(s).

| Name | What it does |
|---|---|
| `sprite.load(path, opts?)` | A sprite from an image. If a sheet (.xml or .txt) sits next to it, it's animated: add animations with add_anim. |
| `sprite.solid(width, height, color?, opts?)` | A plain coloured rectangle. |
| `sprite.x: float` | Left edge. |
| `sprite.y: float` | Top edge. |
| `sprite.width: float (read only)` | Width as drawn (after scale). |
| `sprite.height: float (read only)` | Height as drawn (after scale). |
| `sprite.scale: float \| [x, y]` | Size multiplier: one number for both, or [x, y]. |
| `sprite.angle: float` | Rotation in degrees. |
| `sprite.alpha: float` | 0 invisible to 1 solid. |
| `sprite.visible: bool` | Drawn or not. |
| `sprite.color: color` | Tint. |
| `sprite.red_offset: float` | Added to the red channel after the tint, -255 to 255 (255 turns it fully red). |
| `sprite.green_offset: float` | Added to the green channel after the tint, -255 to 255 (255 turns it fully green). |
| `sprite.blue_offset: float` | Added to the blue channel after the tint, -255 to 255 (255 turns it fully blue). |
| `sprite.alpha_offset: float` | Added to the alpha channel after the tint, -255 to 255 (255 turns it fully opaque). |
| `sprite.flip: bool` | Mirrored left-right. |
| `sprite.flip_y: bool` | Upside down. |
| `sprite.parallax: [x, y]` | How much it moves with the camera: 1 moves with the world, 0 stays put. |
| `sprite.smooth: bool` | False for crisp pixel art. |
| `sprite.clip: [x, y, width, height]` | Show only this part of the picture, in its own pixels; none for all of it. |
| `sprite.depth: int` | Draw order: higher draws on top. |
| `sprite.anim: string (read only)` | The animation playing now. |
| `sprite.anim_done: bool (read only)` | True once the animation has played to its end. |
| `sprite.add_anim(name, prefix, opts?)` | Add an animation from the sheet: frames whose names start with prefix (frames: only those indices). The first one added starts playing. play: false keeps the first one from starting. |
| `sprite.play(name, opts?)` | Play an animation. |
| `sprite.offset(anim, x, y, opts?)` | Shift one animation so its frames line up. The shift grows with the sprite's scale; with `exact` it doesn't, and it takes the place of the sprite's own offset once the animation plays. |
| `sprite.size(width, height?)` | Scale it to this size (leave height out to keep the shape). |
| `sprite.center(opts?)` | Put it in the middle of the screen (axis "x", "y" or "both"). |
| `sprite.remove()` | Stop drawing it. |
| `sprite.fill(width, height, color?)` | Make it a plain coloured rectangle. |
| `sprite.name: string` | Its name: find(name) finds it from any script. |
| `sprite.scale_x: float` | Width multiplier. |
| `sprite.scale_y: float` | Height multiplier. |
| `sprite.parallax_x: float` | How much it moves with the camera sideways. |
| `sprite.parallax_y: float` | How much it moves with the camera up and down. |
| `sprite.offset_x: float` | Shifts the picture left (positive) without moving the sprite. |
| `sprite.offset_y: float` | Shifts the picture up. |
| `sprite.origin_x: float` | The point it rotates and scales around: x. |
| `sprite.origin_y: float` | The point it rotates and scales around: y. |
| `sprite.velocity_x: float` | Pixels per second it moves by itself: x. |
| `sprite.acceleration_x: float` | How much its velocity changes each second: x. |
| `sprite.acceleration_y: float` | How much its velocity changes each second: y. |
| `sprite.velocity_y: float` | Pixels per second it moves by itself: y. |
| `sprite.camera: camera` | The camera it's drawn on: cam.world, cam.hud, cam.top or one from cam.add. |
| `sprite.blend: string` | How it mixes with what's behind: normal, add, multiply, screen, subtract. |
| `sprite.shader: shader` | A shader drawn over it (shader.load). |
| `sprite.frame_count: int (read only)` | How many frames the animation playing now has. |
| `sprite.frame: int` | The frame of the animation showing now. |
| `sprite.order: int` | Its depth: higher draws on top. For a place in the list of what's shown, see place(n). |
| `sprite.place(n)` | Draw it as number n of everything on the stage, counted from the back: 0 is behind it all, and a number past the end is in front of it all. |
| `sprite.above(other)` | Draw it just in front of another sprite or a character. |
| `sprite.below(other)` | Draw it just behind another sprite or a character. |
| `sprite.set_image(path, opts?)` | Swap its picture (and sheet). With frame_width and frame_height, the picture is a grid of frames that size: add_anim with frames picks them by number. |
| `sprite.overlaps(other)` | True if the two touch. |
| `sprite.touches(other)` | True if their pictures meet, pixel by pixel (see-through parts don't count). |
| `sprite.midpoint()` | Its centre, as [x, y]. |
| `sprite.update_size()` | Make its width and height match its scale, centred. |
| `sprite.group()` | A group: setting its x, y, alpha, visible or camera changes every sprite in it; add it to the stage or HUD like one sprite. |
| `sprite.tiled(path, opts?)` | An image that repeats endlessly along x and/or y, scrolling at a speed. axes is "x", "y" or "xy"; gap is the space between copies, [x, y]. |
| `group.add(s)` | Put a sprite in the group. |
| `group.remove(s)` | Take a sprite out of the group. |
| `group.members: list (read only)` | The sprites in it. |
| `group.x: float` | Moves every member. |
| `group.y: float` | Moves every member. |
| `group.alpha: float` | Fades every member. |
| `group.visible: bool` | Shows or hides every member. |
| `group.camera: camera` | The camera every member is drawn on. |
| `sprite.trail(of, opts?)` | Fading copies left behind a sprite or character: how many, how many seconds apart, how solid the first is and how much each next one loses. |
| `sprite.speaker(x, y)` | Nene's speaker from the game's own art, with bars that follow the music. look("left") or look("right") turns its eyes. |
| `group.look(side)` | Turn the speaker's eyes "left" or "right". |
| `sprite.on_anim_done: fn(name)` | Run each time an animation ends; none stops it. |
| `sprite.on_anim_frame: fn(name, frame, index)` | Run each time the frame changes; none stops it. |
| `sprite.frame_info: #{ uv, angle } (read only)` | The picture showing now: uv is its box on the sheet (x, y, width, height from 0 to 1), angle how far it is turned there. |
| `sprite.spin: float` | Degrees it turns each second by itself. |
| `sprite.health: float` | A number of your own to keep on it. |
| `sprite.icon(character, opts?)` | A health icon as a sprite of its own, by its name. Its frame field picks the face: 0 the usual one, 1 the losing one. flip turns it round, for the player's side. |
| `sprite.checkbox(opts?)` | The options menu's checkbox. Set its checked field to tick it; with follow it stays beside another sprite, follow_x and follow_y from it. |
| `sprite.checked: bool` | Whether a sprite.checkbox is ticked. |
| `group.flicker(opts?)` | Blink every sprite in it together, as a sprite's flicker. |
| `sprite.flicker(opts?)` | Blink: hidden and shown every so many seconds for a time, then left shown (or hidden with show_after: false). |
| `sprite.clone()` | A copy with the same picture and animations. |
| `sprite.set_atlas(path)` | Give it an Adobe Animate atlas folder, placed by its own origin. |
| `sprite.mask_to(other)` | Show a solid sprite only where the other's picture is. |
| `sprite.visualizer(opts?)` | Bars that move to the music, as A-Bot's. |

## Examples

```rust
let crowd = sprite.load("stage/crowd", #{ x: 100.0, y: 300.0 });
let black = sprite.solid(1280.0, 720.0, "#000000");
crowd.add_anim("cheer", "crowd cheer", #{ fps: 24, loop: true });
s.place(0);
let g = sprite.group(); g.add(a); g.add(b); g.alpha = 0.5;
let sky = sprite.tiled("sky", #{ x: true, y: false, speed_x: -40.0 });
let i = sprite.icon("bf", #{ flip: true });
```
