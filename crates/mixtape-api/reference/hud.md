# `hud`

The HUD: health bar, icons, score and anything you add to it.

| Name | What it does |
|---|---|
| `hud.add(obj)` | Show a sprite or text on the HUD camera. |
| `hud.visible: bool` | Show or hide the whole HUD. |
| `hud.alpha: float` | Fade the whole HUD. |
| `hud.health_bar: hud part (read only)` | The health bar: x, y, alpha, visible, and color (both its sides; hud.health_colors sets each). |
| `hud.info: hud part (read only)` | Everything on the HUD but the notes, at once: alpha, visible. |
| `hud.icon_player: hud part (read only)` | The player's health icon: x, y, alpha, visible, color. Set its height to hold it at a size (it stops bopping). |
| `hud.icon_opponent: hud part (read only)` | The opponent's health icon. Set its height to hold it at a size (it stops bopping). |
| `hud.score: hud part (read only)` | The score text. |
| `hud.time_bar: hud part (read only)` | The time bar (when the HUD option shows it). |
| `hud.time_text: hud part (read only)` | The time bar's text. |
| `hud.botplay_text: hud part (read only)` | The BOTPLAY text. |
| `hud.count_ready: hud part (read only)` | The countdown's Ready picture: x, y, alpha, visible. None while it isn't up, so change it on countdown_tick 1. |
| `hud.count_set: hud part (read only)` | The countdown's Set picture (countdown_tick 2). |
| `hud.count_go: hud part (read only)` | The countdown's Go picture (countdown_tick 3). |
| `hud.show_ratings: bool` | Whether a hit pops up its rating (Sick!, Good, ...). |
| `hud.show_combo: bool` | Whether a hit pops up the combo number. |
| `hud.reset_health_colors()` | Give the health bar back the characters' own colours. |
| `hud.health_colors(left, right)` | Colour the health bar's two sides (opponent, player). |
| `hud.time_colors(left, right)` | Colour the time bar: filled, empty. |
| `hud.rating_offset: [x, y]` | How far ratings and combos sit from their place. |

## Examples

```rust
hud.add(label);
tween.to(hud.info, #{ alpha: 0 }, 1);
```
