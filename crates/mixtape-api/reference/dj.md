# `dj`

Freeplay's DJ, for its own script (`//! freeplay-dj: <scriptClass>` at the top). Animations go by their names in the player's file.

| Name | What it does |
|---|---|
| `dj.state: string` | intro, idle, idle_easter_egg, cartoon, confirm, fist_pump_intro, fist_pump, new_unlock or char_select. |
| `dj.anim: string (read only)` | The animation playing. |
| `dj.frame: int (read only)` | The frame it shows. |
| `dj.anim_done: bool (read only)` | Whether it finished. |
| `dj.idle_time: number` | Seconds without a key pressed. |
| `dj.seen_egg: bool` | The idle easter egg has played. |
| `dj.egg_time: number` | Idle seconds before the easter egg. |
| `dj.cartoon_time: number` | Idle seconds before the cartoons. |
| `dj.preview_volume: number` | How loud song previews play (1 is as usual). |
| `dj.on_anim_frame: fn(anim, frame)` | Called at each frame shown. |
| `dj.play(anim, opts?)` | Play an animation, from `frame`. |
| `dj.has_anim(anim)` | Whether there is such an animation. |
| `dj.label_frame(label, symbol?)` | The frame a label is at in the atlas's timeline, or in a symbol's (none if it isn't there). |
| `dj.intro_done()` | The DJ's entrance is over: the rest of Freeplay appears. |
| `dj.char_select_done()` | Go on to character select. |
