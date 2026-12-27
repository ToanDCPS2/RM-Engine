# `options`

The player's options. Read them by name; set() changes one.

| Name | What it does |
|---|---|
| `options.downscroll: bool (read only)` | Notes come from the top. |
| `options.middlescroll: bool (read only)` | The player's notes are in the middle. |
| `options.framerate: int (read only)` | The frame rate limit. |
| `options.ghost_tapping: bool (read only)` | Pressing with no note isn't a miss. |
| `options.camera_zoom: bool (read only)` | Camera zooms on the beat. |
| `options.flashing: bool (read only)` | Flashing lights are allowed. |
| `options.offset: float (read only)` | The audio offset, in milliseconds. |
| `options.low_quality: bool (read only)` | Performance mode. |
| `options.shaders: bool (read only)` | Shaders are on. |
| `options.smooth: bool (read only)` | Antialiasing is on. |
| `options.splash_alpha: float (read only)` | Note splash opacity, 0 to 1. |
| `options.botplay: bool (read only)` | The player's own botplay setting, whatever a script did to stats.botplay. |
| `options.no_reset: bool (read only)` | The reset key doesn't end the song. |
| `options.set(option, on)` | Switch an option on or off: downscroll, middlescroll, ghost_tapping, camera_zoom, flashing, low_quality, shaders, smooth, no_reset or botplay. Only this mod's songs use it; the player's own settings stay as they are. |
| `options.save()` | Remember the options changed with set() for this mod's songs, also after the game closes. |
| `options.naughty: bool (read only)` | Swearing and other naughtiness is allowed. |
