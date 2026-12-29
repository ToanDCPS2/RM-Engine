# `song`

The song that's playing: where it is, its tempo, difficulty and variation.

| Name | What it does |
|---|---|
| `song.id: string (read only)` | The song's id (its folder name). |
| `song.difficulty: string (read only)` | The difficulty being played. |
| `song.variation: string (read only)` | The variation being played ("default" for none). |
| `song.time: float` | Position in seconds. Set it to show the song at that point for one frame; set it every frame to hold the song there. |
| `song.length: float (read only)` | Length in seconds. |
| `song.beat: int (read only)` | The current beat. |
| `song.step: int (read only)` | The current step (a quarter beat). |
| `song.bar: int (read only)` | The current bar (4 beats). |
| `song.beat_time: float (read only)` | Position in beats, with fractions: smooth, for maths every frame. |
| `song.bpm: float (read only)` | The tempo now. |
| `song.speed: float` | Scroll speed; writing it changes every strumline. |
| `song.story: bool (read only)` | Played from story mode. |
| `song.cutscene: bool` | In a cutscene: input and the camera are held. |
| `song.seconds(d)` | Seconds in a duration (beats(2) at the tempo now). |
| `song.start()` | Start the countdown if a script held it. |
| `song.finish()` | End the song now, as if it played to the end. |
| `song.restart()` | Restart the song. *(planned)* |
| `song.load(id, difficulty = none)` | Go to another song at once. The difficulty is a name, or its place in the song's list from 0; without one, the difficulty playing now. |
| `song.quit()` | Leave to the menu. *(planned)* |
| `song.title: string (read only)` | The song's display name. |
| `song.rate: float` | Playback speed: 1 is normal. |
| `song.started: bool (read only)` | True once the countdown has started. |
| `song.ending: bool (read only)` | True while the song is finishing. |
| `song.game_over: bool (read only)` | True on the game over screen. |
| `song.seen_cutscene: bool (read only)` | True once this song's cutscene has played (it doesn't play again on retry). |
| `song.difficulty_index: int (read only)` | The difficulty's place in the song's list, from 0. |
| `song.week: string (read only)` | The story week the song is in, or empty. |
| `song.has_voices: bool (read only)` | True if the song has a voice track. |
| `song.voices_volume: float` | The voice tracks' volume, 0 to 1. |
| `song.player_voice: bool` | False silences the player's voice track until it's set back to true. |
| `song.opponent_voice: bool` | False silences the opponent's voice track until it's set back to true. |
| `song.game_over_character: string` | The character shown on the game over screen. |
| `song.game_over_sound: string` | The sound played when you die. |
| `song.game_over_music: string` | The game over screen's music. |
| `song.game_over_end_sound: string` | The sound played when you retry. |
| `song.game_over_camera: [x, y]` | Where the game over camera looks, measured from the player's feet. Left alone, the character decides. Set it after game_over_character: changing the character resets it. |
| `song.game_over_camera_speed: float` | How much of the way the game over camera goes in a 60th of a second (0.02 if left alone). |
| `song.game_over_extras: bool` | Set to false to leave out what the character's own script adds to the game over (Nene's knife for Pico). |
| `song.can_reset: bool` | Whether the reset key ends the run. Turn it off while the player types. |
| `song.can_pause: bool` | Whether the player can pause. |
| `song.skip_countdown: bool` | Start the song with no countdown. |
| `song.new_cutscene(opts?)` | A timed scene: set its length, on_start, on_end and on_skip, and give it things to do with at(). It starts on the next frame. Holding accept for a second skips it (skip: false stops that). |
| `cutscene.length: float` | How long the scene lasts, in seconds. |
| `cutscene.time: float (read only)` | Seconds since the scene started. |
| `cutscene.on_start: fn()` | Run on its first frame. |
| `cutscene.on_end: fn()` | Run when it ends by itself. |
| `cutscene.on_skip: fn()` | Run when the player skips it. |
| `cutscene.at(time, f)` | Run f this many seconds into the scene. |
| `cutscene.stop()` | End the scene without running on_end. |
| `song.on_start: fn()` | Run once instead of the countdown; call song.start() when the song should begin. |
| `song.on_end: fn()` | Run once when the song is over, before it leaves; call song.finish() to go on. |
| `song.voices: voice (read only)` | All the vocals at once: `volume`, `muted`, `time` and `length` (seconds, read only), `play()`, `pause()`. |
| `song.section_notes(section)` | How many notes the chart has in a section (4 beats), from 0. |
| `song.playlist: list` | A list of song ids a mod keeps between songs, for its own weeks. Empty until a script sets it; gone after leaving to the menus. |
| `song.miss_mutes: bool` | A miss turns the player's vocals down until the next hit (true); false keeps them playing. |
| `song.player_track: voice (read only)` | The player's vocals. |
| `song.opponent_track: voice (read only)` | The opponent's vocals. |
| `voice.muted: bool` | Silent, while still keeping to the song. |
| `song.testing: bool (read only)` | Played from the chart editor. |
| `song.pause_music_suffix: string` | Added to the pause music's file name. |
| `song.new_clock()` | A clock of its own for a cutscene: set `bpm`, call `run_to(seconds)`; `beat`, `time`, `on_beat`. |
| `song.notes_of(difficulty, opts?)` | Another difficulty's notes in time order (`time`, `lane`, `player`, `spectator`, `length`, `kind`, and `column`: the chart's own, 0 to 7, or to 11 with three strumlines); none if there isn't one. |

## Examples

```rust
let s = song.seconds(beats(1));
song.load("bopeebo", "hard");
```
