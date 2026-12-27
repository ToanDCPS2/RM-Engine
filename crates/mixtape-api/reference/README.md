# Mixtape API reference

Generated from `crates/mixtape-api/manifest/` by `cargo run -p mixtape-api -- docs`. Don't edit these pages by hand.

- [Global functions](globals.md): Functions every script can call without a namespace.
- [`song`](song.md): The song that's playing: where it is, its tempo, difficulty and variation.
- [`stats`](stats.md): Health, score, misses and combo.
- [`cam`](cam.md): Cameras: the world view (cam.world), the HUD view (cam.hud) and the one over both (cam.top).
- [`actor`](actor.md): Characters. player, opponent and spectator are the three slots: they always mean whoever stands there now.
- [`strum`](strum.md): Strumlines (the rows of arrows) and their lanes.
- [`tween`](tween.md): Move numbers (and colours) over time: positions, alpha, zoom, anything with a numeric field.
- [`timer`](timer.md): Run code later, or again and again.
- [`sound`](sound.md): Sound effects and music.
- [`ease`](ease.md): Ease names for tweens and camera moves: ease.quad_out, or just the string "quad_out". linear, instant, and {quad,cube,quart,quint,sine,expo,circ,back,elastic,bounce,smooth_step}_{in,out,in_out}.
- [`events`](events.md): Script events: write `on name(e) { }` to run before the engine acts (e.cancel() skips what it would do) and `after name(e) { }` to run once it has. e.stop() keeps later scripts from hearing it.
- [`stage`](stage.md): The stage the song is played on, and what's on it.
- [`sprite`](sprite.md): Images and animated sheets you make and place. A sprite shows once you add it: stage.add(s) or hud.add(s).
- [`text`](text.md): Text you place on the stage or the HUD.
- [`hud`](hud.md): The HUD: health bar, icons, score and anything you add to it.
- [`input`](input.md): Keys and controls. Control names: left, down, up, right, accept, back, pause, reset.
- [`save`](save.md): Values your mod keeps between plays, saved in the player's data folder.
- [`shared`](shared.md): A place every script in the song can read and write: shared.anything = value. It lasts until the song ends.
- [`video`](video.md): Videos: cutscenes and video sprites.
- [`shader`](shader.md): Shaders (.frag files in shaders/): set one on a sprite (s.shader) or a camera (cam.world.shaders); set its uniforms as fields.
- [`screen`](screen.md): The game window and pop-up screens.
- [`scripts`](scripts.md): The song's other scripts.
- [`options`](options.md): The player's options. Read them by name; set() changes one.
- [`mod`](mod.md): The mod this script belongs to.
- [`file`](file.md): Reading the mod's own files.
- [`dialogue`](dialogue.md): Dialogue boxes.
- [`note`](note.md): The kinds of notes a chart can use.
- [`game_over`](game_over.md): The game over screen.
- [`dj`](dj.md): Freeplay's DJ, for its own script (`//! freeplay-dj: <scriptClass>` at the top). Animations go by their names in the player's file.
- [`card`](card.md): Freeplay's backing card (behind the DJ), for a character's own script (`//! freeplay-card: <character>` at the top).
- [`freeplay`](freeplay.md): Freeplay, for its DJ and backing card scripts.
