// The shape of a song script: top-level state plus hook functions the engine
// calls. Hooks you don't write are simply skipped.

let mut combo = 0;
let mut best = 0;

fn on_note_hit(lane: int, rating: string) {
    combo += 1;
    best = best.max(combo);
    if combo % 10 == 0 {
        print("{combo} combo!");
    }
}

fn on_note_miss(lane: int) {
    combo = 0;
}

fn on_beat_hit(beat: int) {
    // Every 4th beat: a camera bop (the engine binding comes later).
    if beat % 4 == 0 {
        print("bop on beat {beat}");
    }
}

// Pretend to be the engine, so the example runs on its own.
fn main() {
    for beat in 0..8 {
        on_beat_hit(beat);
        on_note_hit(beat % 4, "sick");
        on_note_hit((beat + 1) % 4, "good");
    }
    on_note_miss(2);
    print("best combo: {best}");
}
