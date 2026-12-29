# `events`

Script events: write `on name(e) { }` to run before the engine acts (e.cancel() skips what it would do) and `after name(e) { }` to run once it has. e.stop() keeps later scripts from hearing it.

| Name | What it does |
|---|---|
| `on load(e)` | The script was loaded. |
| `on ready(e)` | Every script is loaded and the stage is built. |
| `on update(e)` | Every frame; e.dt is the frame's seconds. |
| `on beat(e)` | Each beat. |
| `on step(e)` | Each step. |
| `on bar(e)` | Each bar (4 beats). |
| `on countdown(e)` | The countdown is about to start. |
| `on countdown_tick(e)` | Each countdown step. |
| `on song_start(e)` | The music starts. |
| `on note_spawn(e)` | A note appears. |
| `on note_hit(e)` | A note is hit, by you or the CPU (e.note.strumline says whose). |
| `on note_miss(e)` | A note went by unhit. |
| `on press_miss(e)` | A key was pressed with no note to hit. |
| `on hold_drop(e)` | A held note was let go early. |
| `on event(e)` | A chart event fires. |
| `on pause(e)` | The pause menu opens. |
| `on resume(e)` | The game resumes. |
| `on game_over(e)` | Health ran out. |
| `on retry(e)` | The song restarts. |
| `on song_end(e)` | The song is over. |
| `events.trigger(name, params?)` | Run a chart event now, as if the chart had it here. |
| `on hold_tick(e)` | Each step a hold note is held (e.note). |
| `on hold_miss(e)` | Each step of a player's hold that was missed or let go, as it passes (e.note). |
| `on ghost_tap(e)` | A key was pressed with no note to hit, with ghost tapping on. |
| `on key_press(e)` | A note key was pressed. |
| `on key_release(e)` | A note key was let go. |
| `on camera_move(e)` | The camera moved to focus on something (e.target: player, opponent, spectator or a node). |
| `on unload(e)` | The script is about to stop (leaving the song). |
| `on screen_open(e)` | A pop-up screen opened (screen.open). |
| `on screen_update(e)` | Every frame while a pop-up screen is open. |
| `on screen_close(e)` | A pop-up screen closed. |
| `on dialogue_start(e)` | A conversation starts. |
| `on dialogue_line(e)` | It goes on to the next line (`line`: how many came before it, in a dialogue file; else none). |
| `on dialogue_skip(e)` | The player skips a dialogue file's conversation, at that line. |
| `on dialogue_end(e)` | A conversation ends. |
| `on dialogue_typed(e)` | (Box scripts) a line has finished typing. |
| `on dialogue_anim_done(e)` | (Box scripts) an animation of the box ended. |
| `on dialogue_speaker(e)` | (Conversation scripts) the speaker is about to show; `after`, has. |
| `on week_info(e)` | (Week scripts) the story menu asks about the week: change any of them. |
| `on unlock(e)` | (Player scripts) set `e.unlocked` for whether the character can be picked. |
| `on song_info(e)` | (Song scripts) Freeplay asks about the song: set `e.is_new`. |
| `on song_select(e)` | (Freeplay scripts) another song is picked out in the list. |
| `on dj_anim_done(e)` | (DJ scripts) an animation ended or came round. |
| `on dj_confirm(e)` | (DJ scripts) a song was picked. |
| `on dj_char_select(e)` | (DJ scripts) character select was asked for. |
| `on card_create(e)` | (Card scripts) the card is put together. |
| `on card_intro(e)` | (Card scripts) the DJ's entrance is over. |
| `on card_confirm(e)` | (Card scripts) a song was picked. |
| `on card_close(e)` | (Card scripts) Freeplay closes. |
| `on card_char_select(e)` | (Card scripts) on the way to character select. |
