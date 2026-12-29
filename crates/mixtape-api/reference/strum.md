# `strum`

Strumlines (the rows of arrows) and their lanes.

| Name | What it does |
|---|---|
| `strum.player: strumline` | The player's strumline. |
| `strum.opponent: strumline` | The opponent's strumline. |
| `strum.get(i)` | A strumline by number (0 player, 1 opponent). |
| `strumline.lane(i)` | One lane's receptor: x y angle alpha visible. |
| `strumline.add_lane(sprite, opts?)` | Add a lane after the skin's own, with a sprite as its receptor; gives its number. The sprite plays its `static` and `confirm` animations as notes are hit, and the lane's notes come to its x and y. Put notes in it with note.lane, and give them their own skin. key keeps its trails going while it's held ("notes": the player's own note keys, one a lane); hitting the notes is up to the script (note.can_hit, note.hit). |
| `strumline.keys: int (read only)` | How many lanes it has. |
| `strumline.speed: float` | This strumline's scroll speed. |
| `strumline.scroll: string (read only)` | "up" or "down". |
| `strumline.splashes: bool` | Whether its hits burst into the note skin's splashes. |
| `strumline.notes_follow: bool` | Notes follow their receptor's x and angle. |
| `strumline.notes_fade: bool` | Notes, trails and hold covers are as see-through as their receptor. |
| `strumline.alpha: float` | Opacity of every lane. |
| `strumline.visible: bool` | Shown or hidden. |
| `strum.notes()` | The notes on screen now (both strumlines), as a list. |
| `strum.coming(i?)` | A note that hasn't come into view yet, by its place in time (0 is next), or none past the last. A hold's trail comes right after its note. Without a number: all of them, as a list. |
| `strum.coming_count: int (read only)` | How many notes and trails haven't come into view yet. |
| `strum.remove(note)` | Take a note away, or only a hold's trail; it doesn't count as missed. |
| `strum.pixel_size: float` | How big each pixel of a pixel note skin is drawn (6). Set it as the song loads. |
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
| `note.lane: int` | Which lane it's in, from 0. Set it before the note is hit; past the skin's own lanes it needs strum.player.add_lane. |
| `note.rating: string` | What it was judged once hit ("sick", "good", "bad", "shit"), or none. |
| `strum.new_note(time, lane, opts?)` | Make a note. It isn't in the song until strum.add puts it there, so set it up first; it's the opponent's unless `player` is true. |
| `strum.add(note)` | Put a note made with strum.new_note in the song, where its time says. strum.coming lists it at the end until the next frame. |
| `note.speed: float` | Its own speed, times its strumline's: 1 usually. Below 0 it comes from the other side. |
| `note.hue: float` | How far its colour (and its trail's) is turned round the colour wheel: 0 as it is, 0.5 the opposite. Quant Notes go over it. |
| `note.saturation: float` | How much stronger its colour is: 0 as it is, -1 grey. |
| `note.brightness: float` | How much brighter it is: 0 as it is, -1 black. |
| `note.length_ms: float` | How long a hold is, in milliseconds. Only settable on a note a script made. |
| `note.kind: string` | Its note kind, or none. Set it before the note is hit. |
| `note.player: bool` | True on the player's strumline. Setting it gives the note to that side from the next frame. |
| `note.hold: bool (read only)` | True for a hold. |
| `note.time_ms: float (read only)` | When it's hit, in milliseconds. |
| `note.sprite: note sprite (read only)` | The note as drawn: x, y, alpha, visible, angle. |
| `note.hit: bool` | True once it has been hit. Setting it true hits the note with nothing scored, for scripts that judge their own. |
| `note.skin: string` | A sheet of its own to be drawn with; name its animations with note.add_anim and show one with note.play. On a trail, the animation whose name ends in "end" is its end and another its body. |
| `note.add_anim(name, prefix, opts?)` | Name an animation of the note's own skin by what its frames start with. Set note.skin first. |
| `note.play(name)` | Show one of the animations named with note.add_anim. |
| `note.prev: note (read only)` | The note before it on its strumline, or none. A trail is all one, so a trail's is itself. |
| `note.ignore: bool` | True for notes the player can let pass. |
| `note.trail: note trail (read only)` | A hold's trail, to resize (scale_x) and move on its note (offset_x, offset_y). |
| `note.is_trail: bool (read only)` | True for a hold's trail, false for a note. |
| `note.can_hit: bool (read only)` | True while the player could press this note: it is theirs, not hit or missed yet, and inside the hit window. A hold's trail: from its note's window to its end. |
| `note.anim: string (read only)` | What it shows: its colour and "Scroll", or "hold" for a trail ("purpleScroll", "redhold"). |
| `note.hit_health: float` | Health the player gets for hitting it. |
| `note.no_anim: bool` | Hitting it doesn't play a sing animation. |
| `note.spectator: bool` | Girlfriend sings it instead of its side's own character. |
| `note.follow_alpha: bool` | Takes its receptor's alpha. *(planned)* |
| `note.follow_x: bool` | Follows its receptor's x. *(planned)* |
| `note.follow_y: bool` | Follows its receptor's y. *(planned)* |
| `strum.clear()` | Take every note that's left away; none of them count as missed. |
| `strum.skip_intro: bool` | The arrows don't slide in at the start. |
| `note.anim_suffix: string` | Added to the singer's animation name for this note ("-alt"). Set it before the note is hit. |
| `note.no_splash: bool` | No splash when it's hit well (for a script that draws its own). |
| `note.flies_out: bool` | Hidden until it's hit, then it flies away from its receptor instead of coming in. Set it before the note is on screen (strum.coming). |
| `note.blocked: bool` | The player can't hit it; it's still missed unless ignore is set too. |

## Examples

```rust
strum.player.lane(0).angle = 45.0;
let n = strum.player.add_lane(bar, #{ key: "space" });
strum.coming(0).ignore = true;
strum.pixel_size = 3.0;
let n = strum.new_note(12.5, 2, #{ player: true, length: 0.5 });
strum.add(n);
```
