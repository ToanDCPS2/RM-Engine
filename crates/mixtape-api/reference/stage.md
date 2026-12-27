# `stage`

The stage the song is played on, and what's on it.

| Name | What it does |
|---|---|
| `stage.id: string (read only)` | The stage's id. |
| `stage.set_camera_offset(slot, offset)` | Move where the camera looks for whoever stands in a slot. |
| `stage.pixel: bool (read only)` | Whether the song uses the pixel look for its notes and HUD. |
| `stage.camera_offset(slot)` | A slot's camera offset on this stage: where its camera node aims, from the actor's middle. |
| `stage.zoom: float` | The world zoom the camera returns to. |
| `stage.add(obj, opts?)` | Show a sprite or text in the world. front: true puts it in front of everything, false just behind the characters; over_hud: true (with front) also puts a sprite on cam.hud in front of the notes and bars; a sprite with an order of its own keeps it. |
| `stage.remove(obj)` | Take something off the stage. |
| `stage.get(name)` | An item of the stage by its name in the stage file. |
| `stage.items: [..] (read only)` | Everything on the stage: its props, scripts' sprites and the characters. |
| `stage.spot(slot)` | Where the stage stands a slot's character: its feet. |

## Examples

```rust
let o = stage.camera_offset("player");
stage.add(sky);
stage.get("halloweenBG").play("lightning");
```
