# `dialogue`

Dialogue boxes.

| Name | What it does |
|---|---|
| `dialogue.start(path, opts?)` | Start a conversation from a dialogue file. |
| `dialogue.state: string` | start, opening, speaking, idle or ending. |
| `dialogue.id: string (read only)` | The conversation's id. |
| `dialogue.alpha: number` | How solid it is. |
| `dialogue.speaker: string (read only)` | Who's talking (none if nobody). |
| `dialogue.music: sound (read only)` | Its music, or none. |
| `dialogue.box: box (read only)` | The box: `play(anim, #{ force })`, `has_anim`, `anim`, `anim_done`, `x`, `y`, `alpha`. |
| `dialogue.text: text (read only)` | The box's text: `visible`, `text`. |
| `dialogue.start_music()` | Start the conversation's music. |
| `dialogue.stop_music()` | Stop it. |
