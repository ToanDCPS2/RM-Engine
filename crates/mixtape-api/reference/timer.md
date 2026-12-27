# `timer`

Run code later, or again and again.

| Name | What it does |
|---|---|
| `timer.after(time, f, opts?)` | Run f once after a time (seconds, or beats(n)). |
| `timer.every(time, count, f, opts?)` | Run f every time, count times (0 = forever); f gets the run's number from 0. |
| `timer.stop(timer)` | Stop a timer (or the one with this name). |
| `timer.group()` | Timers to pause, resume or cancel together (`after`, `every`, `pause`, `resume`, `cancel`). |

## Examples

```rust
timer.after(beats(4), || player.play("hey"));
timer.every(0.5, 8, |i| print("tick {i}"));
```
