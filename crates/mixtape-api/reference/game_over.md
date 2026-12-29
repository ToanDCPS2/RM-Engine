# `game_over`

The game over screen.

| Name | What it does |
|---|---|
| `game_over.locked: bool` | The player can neither retry nor leave. |
| `game_over.quote_played: bool` | The death's spoken line has played. |
| `game_over.music_suffix: string` | Added to the music's file name. |
| `game_over.sound_suffix: string` | Added to the death sound's file name. |
| `game_over.anim_suffix: string` | Added to the death animations' names. |
| `game_over.focus: [x, y]` | Where the camera goes. |
| `game_over.focus_x: number` | Where the camera goes, across. |
| `game_over.focus_y: number` | Where the camera goes, down. |
| `game_over.start_music(opts?)` | Start the game over music. |
| `game_over.play_quote()` | Play one of the opponent's lines. |
| `game_over.play_sound()` | Play the death sound. |
| `game_over.center_player()` | Put the fallen player in the middle of what the camera shows right now (the camera still goes on to its focus). |
| `game_over.reset_zoom()` | Put the camera's zoom back to the stage's. |
| `game_over.add(sprite)` | Show a sprite on the game over screen. |
