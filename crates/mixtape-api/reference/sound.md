# `sound`

Sound effects and music.

| Name | What it does |
|---|---|
| `sound.play(path, options = #{ volume: 1.0 })` | Play a sound effect (from sounds/). |
| `sound.music(path, opts?)` | Play music, replacing what's playing. |
| `sound.music_track: sound (read only)` | The music playing now. |
| `sound.master_volume: float (read only)` | The game's master volume, 0 to 1. |
| `sound.volume: float` | 0 silent to 1 full. |
| `sound.time: float` | Where it's playing, in seconds. |
| `sound.length: float (read only)` | How long it is, in seconds. |
| `sound.pitch: float` | Speed and pitch: 1 is normal. *(planned)* |
| `sound.stop()` | Stop it. |
| `sound.pause()` | Pause it. |
| `sound.resume()` | Carry on after pause. |
| `sound.fade(from, to, time)` | Fade the volume (from none: from where it is). |
| `sound.stop_fade()` | Stop a fade where it is. |
| `sound.load(path, opts?)` | A sound that stays quiet until its play(). "@music/name" takes one from the music folder; none makes an empty one to load() later. |
| `sound.play()` | Play it from the start. |
| `sound.load(path)` | Give it another sound file. |

## Examples

```rust
sound.play("thunder_1", #{ volume: 0.7 });
```
