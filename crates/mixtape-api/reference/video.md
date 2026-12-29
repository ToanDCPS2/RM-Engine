# `video`

Videos: cutscenes and video sprites.

| Name | What it does |
|---|---|
| `video.play(path, opts?)` | Play a cutscene video over the song; the song waits for it. then: false: the countdown (or the end) waits for song.start() / song.finish(). `done` runs when it ends or is skipped. |
| `video.sprite(path, opts?)` | A video as a sprite, playing at once: in front of the stage, or behind the characters with `front: false`. `size: [w, h]` stretches it; `done` runs when it ends. |
| `video.on_start(f)` | Run f once, when the cutscene video starts showing. |
| `video.on_end(f)` | Run f once, when the cutscene video ends or is skipped. |
| `video.hide()` | Hide the video without stopping it. |
| `video.show()` | Show it again. |
