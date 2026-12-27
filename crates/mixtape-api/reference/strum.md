# `strum`

Strumlines (the rows of arrows) and their lanes.

| Name | What it does |
|---|---|
| `strum.player: strumline` | The player's strumline. |
| `strum.opponent: strumline` | The opponent's strumline. |
| `strum.get(i)` | A strumline by number (0 player, 1 opponent). |
| `strumline.lane(i)` | One lane's receptor: x y angle alpha visible. |
| `strumline.keys: int (read only)` | How many lanes it has. |
| `strumline.speed: float` | This strumline's scroll speed. |
| `strumline.scroll: string (read only)` | "up" or "down". |
| `strumline.splashes: bool` | Whether its hits burst into the note skin's splashes. |
| `strumline.notes_follow: bool` | Notes follow their receptor's x and angle. |
| `strumline.notes_fade: bool` | Notes, trails and hold covers are as see-through as their receptor. |
| `strumline.alpha: float` | Opacity of every lane. |
| `strumline.visible: bool` | Shown or hidden. |
| `strum.notes()` | The notes on screen now (both strumlines), as a list. |
| `lane.x: float` | The receptor's x. |
| `lane.y: float` | The receptor's y. |
| `lane.alpha: float` | 0 invisible to 1 solid. |
| `lane.angle: float` | Rotation in degrees. |
| `lane.visible: bool` | Drawn or not. |
| `lane.scale_x: float` | Width multiplier. |
| `lane.scale_y: float` | Height multiplier. |
| `lane.home_x: float (read only)` | Where the lane started: x. |
| `lane.home_y: float (read only)` | Where the lane started: y. |
| `lane.direction: float` | The angle notes travel toward the receptor, in degrees (90 is straight). |
| `lane.downscroll: bool` | Notes come from the top. |
| `note.lane: int (read only)` | Which lane it's in, from 0. |
| `note.rating: string (read only)` | What it was judged once hit ("sick", "good", "bad", "shit"), or none. |
| `note.kind: string (read only)` | Its note kind, or none. |
| `note.player: bool (read only)` | True on the player's strumline. |
| `note.hold: bool (read only)` | True for a hold. |
| `note.time_ms: float (read only)` | When it's hit, in milliseconds. |
| `note.sprite: note sprite (read only)` | The note as drawn: x, y, alpha, visible, angle. |
| `note.hit: bool (read only)` | True once it has been hit. |
| `note.ignore: bool` | True for notes the player can let pass. |
| `note.trail: note trail (read only)` | A hold's trail, to resize (scale_x) and move on its note (offset_x, offset_y). |
| `note.is_trail: bool (read only)` | True for a hold's trail, false for a note. |
| `note.hit_health: float` | Health the player gets for hitting it. |
| `note.no_anim: bool` | Hitting it doesn't play a sing animation. |
| `note.spectator: bool` | Girlfriend sings it instead of its side's own character. |
| `note.follow_alpha: bool` | Takes its receptor's alpha. *(planned)* |
| `note.follow_x: bool` | Follows its receptor's x. *(planned)* |
| `note.follow_y: bool` | Follows its receptor's y. *(planned)* |
| `strum.clear()` | Take every note that's left away; none of them count as missed. |
| `strum.skip_intro: bool` | The arrows don't slide in at the start. |
| `note.anim_suffix: string` | Added to the singer's animation name for this note ("-alt"). Set it before the note is hit. |
| `note.blocked: bool` | The player can't hit it; it's still missed unless ignore is set too. |

## Examples

```rust
strum.player.lane(0).angle = 45.0;
```
