# `actor`

Characters. player, opponent and spectator are the three slots: they always mean whoever stands there now.

| Name | What it does |
|---|---|
| `player: actor` | The player's character. |
| `opponent: actor` | The opponent. |
| `spectator: actor` | The one on the speakers. |
| `actor.id: string (read only)` | The character's id. |
| `actor.x: float` | Where the feet are, across. |
| `actor.y: float` | Where the feet are, down. |
| `actor.left: float` | Left edge of the character's hitbox (what other engines call x). |
| `actor.top: float` | Top edge of the character's hitbox (what other engines call y). |
| `actor.spot_x: float` | The stage spot it stands on, across, before the character's own shift. Setting it moves the character. |
| `actor.home_x: float (read only)` | The spot it was first put on, across. |
| `actor.spot_y: float` | The stage spot it stands on, down, before the character's own shift. Setting it moves the character. |
| `actor.home_y: float (read only)` | The spot it was first put on, down. |
| `actor.alpha: float` | Opacity, 0 to 1. |
| `actor.visible: bool` | Shown or hidden. |
| `actor.angle: float` | Rotation in degrees. |
| `actor.scale: float` | Size (1 = as the character file sets it), growing from the feet. Setting it takes [width, height] too. |
| `actor.color: color` | Tint. |
| `actor.anim: string (read only)` | The animation playing now. |
| `actor.idle_suffix: string` | Added to dance animations from now on ("-alt"). |
| `actor.width: float (read only)` | Width of the character's hitbox. |
| `actor.height: float (read only)` | Height of the character's hitbox. |
| `actor.camera_offset: [x, y]` | Where the character's camera point is from the middle of its hitbox. |
| `actor.play(anim, options = #{ force: true })` | Play any animation. |
| `actor.sing(dir, options = #{ suffix: "" })` | The sing pose for a direction ("left" "down" "up" "right" or 0-3). |
| `actor.miss(dir)` | The miss pose for a direction. |
| `actor.dance()` | The next step of the dance. |
| `actor.has_anim(anim)` | Does the character have this animation? |
| `actor.swap_to(id)` | Put another character in this slot. |
| `actor.parallax: [x, y]` | How much it moves with the camera: 1 moves with the world, 0 stays put. |
| `actor.parallax_x: float` | How much it moves with the camera sideways. |
| `actor.parallax_y: float` | How much it moves with the camera up and down. |
| `actor.scale_x: float` | Width multiplier. |
| `actor.scale_y: float` | Height multiplier. |
| `actor.update_size()` | Measure the character again: its box (left, top, width, height) takes the size of the pose it is in, keeping its top left corner. In a song from Psych. |
| `actor.no_dance: bool` | Stop it dancing until this is false again. It still sings. |
| `actor.hold_anim: bool` | Keep the current animation until it ends: no dancing over it. |
| `actor.pose_time: float` | Seconds left of a held pose: a hold_anim animation stays up this long after it ends, and a "hey" or "cheer" goes back to dancing when it runs out. |
| `actor.frame_count: int (read only)` | How many frames the animation playing now has. |
| `actor.frame: int` | The frame of the animation showing now. |
| `actor.sheet: string (read only)` | The picture sheet the character is drawn from, for `sprite.load`. |
| `actor.frame_name: string (read only)` | The name of the sheet frame showing now. |
| `actor.offset_x: float (read only)` | How far left the current animation is drawn from the hitbox corner. |
| `actor.offset_y: float (read only)` | How far up the current animation is drawn from the hitbox corner. |
| `actor.dance_every: float` | Dance every this many beats. |
| `actor.hold_time: float` | Seconds the current sing pose has been held; 0 holds it longer. |
| `actor.health_color: list (read only)` | The character's health bar colour as [red, green, blue], 0 to 255: the one in its file, or its icon's main colour. |
| `actor.sing_time: float` | How long a sing pose is held (one is 1.1 steps, as in Psych's character files). |
| `actor.icon: string (read only)` | The name of the character's health icon. To show another, set hud.icon_player.icon or hud.icon_opponent.icon. |
| `actor.shader: shader` | A shader drawn over the character. |
| `actor.order: int` | Its place in the stage's draw order: higher draws on top. |
| `actor.focus_x: float` | Where the camera looks for them: x. |
| `actor.focus_y: float` | Where the camera looks for them: y. |
| `actor.danced: bool` | Which side of the left and right idle comes next. |
| `actor.on_anim_done: fn(name)` | Run each time an animation ends; none stops it. |
| `actor.on_anim_frame: fn(name, frame, index)` | Run each time the frame changes; none stops it. |
| `actor.frame_info: #{ uv, angle } (read only)` | The picture showing now: uv is its box on the sheet (x, y, width, height from 0 to 1), angle how far it is turned there. |
| `actor.spawn(id, options?)` | Another character, to place with `stage.add` (`#{ events: true }`: it hears the song's events and dances). `player: true`: it faces the player's way. |

## Examples

```rust
player.play("hey");
opponent.sing("up");
opponent.swap_to("pico");
let ghost = sprite.load(opponent.sheet, #{ x: opponent.left, y: opponent.top });
```
