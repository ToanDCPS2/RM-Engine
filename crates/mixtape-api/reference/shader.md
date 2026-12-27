# `shader`

Shaders (.frag files in shaders/): set one on a sprite (s.shader) or a camera (cam.world.shaders); set its uniforms as fields.

| Name | What it does |
|---|---|
| `shader.load(name)` | A shader from shaders/<name>.frag. Its uniforms are fields: sh.iTime = 1.0. |
| `shader.adjust_color(opts?)` | Hue, saturation, brightness and contrast. |
| `shader.blur(opts?)` | Blurs. |
| `shader.overlay(opts?)` | Blends a colour over. |
| `shader.pulse(opts?)` | Fades with `alpha`. |
| `shader.rain(opts?)` | Rain over the camera. |
| `shader.rim_light(opts?)` | A lit edge. |
| `shader.stage_lights(opts?)` | Stage lights. |
| `shader.texture_swap(opts?)` | Fades to another picture. |
| `shader.wiggle(opts?)` | Waves the picture. |

## Examples

```rust
let sh = shader.load("glitch"); cam.world.shaders = [sh];
```
