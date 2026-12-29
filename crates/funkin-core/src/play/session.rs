//! Port of the gameplay loop in `PlayState.hx`: input queue, note processing,
//! score/health/combo bookkeeping, hold notes, ghost misses and death.

use super::note::*;
use super::strumline::*;
use crate::conductor::{Conductor, ConductorHits};
use crate::constants::*;
use crate::scoring::{self, Judgement, ScoringSystem, Tallies};
use crate::song::{SongEventData, SongNoteData, SongTimeChange};

/// Which strumline something happened on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Player,
    Opponent,
}

/// Session options (the subset of `Preferences` / PlayState flags that affect logic).
#[derive(Debug, Clone)]
pub struct PlayConfig {
    pub scoring: ScoringSystem,
    /// Desktop builds of Funkin' ship with ghost tapping **off**
    /// (`FEATURE_GHOST_TAPPING` defaults to mobile only).
    pub ghost_tapping: bool,
    /// Practice mode: no death.
    pub practice: bool,
    /// Bot play: the player's notes are hit automatically and never scored.
    pub botplay: bool,
    /// Scroll speed, used only to compute on-screen distance for the ghost-tap timer.
    pub scroll_speed: f64,
    /// Visible playfield height in pixels (720 in the original).
    pub view_height: f64,
    /// Options > Drum Mode: a press hits the earliest note of its pair
    /// ([`drum_group`]), a chord of one pair is one big note, and a press
    /// with nothing to hit isn't a miss.
    pub drum: bool,
    /// The song's own rules (an RM `song.json`); none: V-Slice's.
    pub rules: Option<scoring::SongRules>,
}

impl Default for PlayConfig {
    fn default() -> Self {
        Self {
            scoring: ScoringSystem::Pbot1,
            ghost_tapping: false,
            practice: false,
            botplay: false,
            scroll_speed: 1.0,
            view_height: 720.0,
            drum: false,
            rules: None,
        }
    }
}

/// Things the frontend should react to (animations, sounds, popups, UI).
#[derive(Debug, Clone, PartialEq)]
pub enum PlayEvent {
    NoteHit {
        side: Side,
        index: usize,
        direction: NoteDirection,
        /// `None` for opponent / botplay hits.
        judgement: Option<Judgement>,
        /// Signed timing error in ms (positive = late).
        timing_ms: i32,
        score: i32,
        /// The event's `comboCount`: the combo before the hit, plus one if scoreable.
        combo_count: u32,
        /// The event's `healthChange` and `isComboBreak`.
        health_change: f64,
        combo_break: bool,
        /// Counts toward the score (`note.scoreable`).
        scoreable: bool,
    },
    /// Nothing is scored yet: `resolve` (or the frontend, after the script
    /// event) applies it, as `PlayState.onNoteMiss` does after `NOTE_MISS`.
    NoteMiss {
        index: usize,
        direction: NoteDirection,
        /// The event's `comboCount`: the combo before the miss.
        combo_count: u32,
        /// The event's `healthChange`.
        health_change: f64,
    },
    /// Drum Mode: a hit on a drumroll or balloon (a hold note of the player's,
    /// any key, between its start and end). Nothing is scored yet: `resolve`
    /// adds `score`.
    DrumRoll {
        index: usize,
        direction: NoteDirection,
        /// Hits on this roll so far, this one included.
        hits: u32,
        /// A balloon's hits to pop (`None` for a drumroll).
        needed: Option<u32>,
        /// This hit popped the balloon.
        popped: bool,
        score: f64,
    },
    /// A key was pressed with nothing to hit (penalized unless ghost tapping).
    GhostMiss {
        direction: NoteDirection,
        has_possible_notes: bool,
        penalized: bool,
        /// The event's `healthChange` and `scoreChange`.
        health_change: f64,
        score_change: f64,
    },
    HoldDropped {
        index: usize,
        direction: NoteDirection,
        remaining_ms: f64,
        penalized: bool,
        /// The event's `comboCount`: the combo before the drop.
        combo_count: u32,
        /// The event's `healthChange` and `score`.
        health_change: f64,
        score_change: f64,
    },
    HoldFinished {
        side: Side,
        index: usize,
        direction: NoteDirection,
    },
    /// A chart event (camera focus, play animation, ...) reached its time.
    ChartEvent(usize),
    Conductor(ConductorHits),
    /// Health hit zero outside practice mode.
    Died,
}

#[derive(Debug, Clone, Copy)]
enum Input {
    Press(NoteDirection, f64),
    Release(NoteDirection),
}

/// A single song attempt.
#[derive(Debug, Clone)]
pub struct PlaySession {
    pub config: PlayConfig,
    pub conductor: Conductor,
    pub player: Strumline,
    pub opponent: Strumline,
    pub events: Vec<SongEventData>,
    next_event: usize,
    pub health: f64,
    pub song_score: f64,
    pub tallies: Tallies,
    pub is_dead: bool,
    inputs: Vec<Input>,
    /// The player's lanes, and how many more a script added that go with the same keys.
    pub more_lanes: (usize, usize),
    last_position: Option<f64>,
    /// Drum Mode: hits so far on each drumroll / balloon (by note index).
    pub rolls: std::collections::HashMap<usize, u32>,
    /// Drum Mode botplay: when it last drummed a roll.
    bot_roll_at: f64,
}

/// Drum Mode: a hit on a drumroll, and the bonus for popping a balloon.
pub const DRUM_ROLL_SCORE: f64 = 100.0;
pub const DRUM_BALLOON_SCORE: f64 = 1000.0;
/// A hold this many beats long or longer is a balloon in Drum Mode.
pub const DRUM_BALLOON_BEATS: f64 = 2.0;
/// Botplay drums rolls this many times a second.
const DRUM_BOT_RATE: f64 = 12.0;

impl PlaySession {
    /// Build a session from chart data. `kind_flags` lets note kinds override
    /// behaviour (the original does this in scripts); pass `|_| Default::default()`.
    pub fn new(
        config: PlayConfig,
        time_changes: &[SongTimeChange],
        notes: &[SongNoteData],
        events: &[SongEventData],
        kind_flags: impl Fn(&SongNoteData) -> NoteKindFlags,
    ) -> Self {
        let mut conductor = Conductor::new();
        conductor.map_time_changes(time_changes);

        let (player, opponent): (Vec<_>, Vec<_>) = notes
            .iter()
            .filter(|n| (0..2).contains(&n.strumline_index()))
            .map(|n| (n.clone(), kind_flags(n)))
            .partition(|(n, _)| n.must_hit());

        let total_notes = player.iter().filter(|(_, f)| f.scoreable).count() as u32;
        let mut events = events.to_vec();
        events.sort_by(|a, b| a.time.total_cmp(&b.time));

        let health = config.rules.as_ref().map_or(HEALTH_STARTING, |r| r.start);
        Self {
            config,
            conductor,
            player: Strumline::new(true, player),
            opponent: Strumline::new(false, opponent),
            events,
            next_event: 0,
            health,
            song_score: 0.0,
            tallies: Tallies {
                total_notes,
                ..Default::default()
            },
            is_dead: false,
            inputs: Vec::new(),
            more_lanes: (4, 0),
            last_position: None,
            rolls: std::collections::HashMap::new(),
            bot_roll_at: f64::MIN,
        }
    }

    /// Drum Mode: the hits a hold note needs to pop as a balloon (one and a half a
    /// beat, 3 to 30), or `None` when it's a drumroll.
    pub fn balloon_hits(&self, idx: usize) -> Option<u32> {
        let n = self.player.notes.get(idx)?;
        let h = n.hold.as_ref()?;
        let beats = h.full_sustain_length / self.conductor.beat_length_ms().max(1.0);
        (beats >= DRUM_BALLOON_BEATS).then(|| ((beats * 1.5).round() as u32).clamp(3, 30))
    }

    /// Drum Mode: the drumroll or balloon running at `time`, if any (one not
    /// yet popped).
    fn active_roll(&self, time: f64) -> Option<usize> {
        let range = self.player.cursor()..self.player.notes.len();
        range.take_while(|&i| self.player.notes[i].strum_time() <= time).find(|&i| {
            let n = &self.player.notes[i];
            let Some(h) = &n.hold else { return false };
            let popped = self.balloon_hits(i).is_some_and(|need| self.rolls.get(&i).copied().unwrap_or(0) >= need);
            h.full_sustain_length > 0.0 && time >= n.strum_time() && time <= n.strum_time() + h.full_sustain_length && !popped
        })
    }

    /// Drum Mode: one hit on roll `idx`.
    fn roll_hit(&mut self, idx: usize, out: &mut Vec<PlayEvent>) {
        let needed = self.balloon_hits(idx);
        let hits = {
            let h = self.rolls.entry(idx).or_insert(0);
            *h += 1;
            *h
        };
        let popped = needed == Some(hits);
        let score = DRUM_ROLL_SCORE + if popped { DRUM_BALLOON_SCORE } else { 0.0 };
        out.push(PlayEvent::DrumRoll { index: idx, direction: self.player.notes[idx].direction, hits, needed, popped, score });
    }

    /// Integer score as displayed (`Std.int(songScore)`).
    pub fn score(&self) -> i64 {
        self.song_score as i64
    }

    /// Queue a key press that happened at `song_time_ms` (offsets already applied,
    /// i.e. in the same time base as [`Conductor::song_position`]).
    pub fn press(&mut self, dir: NoteDirection, song_time_ms: f64) {
        self.inputs.push(Input::Press(dir, song_time_ms));
    }

    pub fn release(&mut self, dir: NoteDirection) {
        self.inputs.push(Input::Release(dir));
    }

    /// Turn Drum Mode on or off (see [`PlayConfig::drum`]).
    pub fn set_drum(&mut self, on: bool) {
        self.config.drum = on;
        self.player.drum = on;
        self.opponent.drum = on;
    }

    /// Start mid-song without penalizing earlier notes.
    pub fn skip_to(&mut self, song_position: f64) {
        self.player.skip_to(song_position);
        self.opponent.skip_to(song_position);
        while self.next_event < self.events.len()
            && self.events[self.next_event].time < song_position
        {
            self.next_event += 1;
        }
    }

    /// Advance to `song_position` (ms, offsets applied). Returns events in order.
    pub fn update(&mut self, song_position: f64, out: &mut Vec<PlayEvent>) {
        let elapsed = self
            .last_position
            .map(|p| ((song_position - p) / MS_PER_SEC).max(0.0))
            .unwrap_or(0.0);
        self.last_position = Some(song_position);

        let hits = self.conductor.update(song_position, false);
        if hits.step || hits.beat || hits.measure {
            out.push(PlayEvent::Conductor(hits));
        }
        let pos = self.conductor.song_position;

        while self.next_event < self.events.len() && self.events[self.next_event].time <= pos {
            out.push(PlayEvent::ChartEvent(self.next_event));
            self.next_event += 1;
        }

        // Strumline.update → updateNotes (hold trails, early releases).
        let mut holds = Vec::new();
        self.player.update_holds(pos, !self.config.botplay, &mut holds);
        for h in holds.drain(..) {
            if let HoldUpdate::Finished(i) = h {
                let direction = self.player.notes[i].direction;
                out.push(PlayEvent::HoldFinished {
                    side: Side::Player,
                    index: i,
                    direction,
                });
            }
        }
        self.opponent.update_holds(pos, false, &mut holds);
        for h in holds.drain(..) {
            if let HoldUpdate::Finished(i) = h {
                let direction = self.opponent.notes[i].direction;
                out.push(PlayEvent::HoldFinished {
                    side: Side::Opponent,
                    index: i,
                    direction,
                });
            }
        }

        // Refresh hit windows so presses this frame see current state. Notes past
        // their window are left for `process_notes`, which owns miss handling.
        if !self.config.botplay {
            for i in self.player.active_range(pos) {
                let n = &mut self.player.notes[i];
                if pos <= n.strum_time() + HIT_WINDOW_MS {
                    n.process_window(pos, true, pos);
                }
            }
        }

        self.process_input_queue(pos, out);
        self.process_notes(pos, elapsed, out);

        let render_distance =
            self.config.view_height / PIXELS_PER_MS / self.config.scroll_speed.max(0.01);
        self.player
            .update_ghost_tap_timer(elapsed, pos, render_distance);

        self.player.advance_cursor();
        self.opponent.advance_cursor();

        self.health = self.health.clamp(HEALTH_MIN, HEALTH_MAX);
        if self.health <= HEALTH_MIN && !self.config.practice && !self.is_dead {
            self.is_dead = true;
            out.push(PlayEvent::Died);
        }
    }

    /// Port of `processInputQueue`.
    fn process_input_queue(&mut self, pos: f64, out: &mut Vec<PlayEvent>) {
        if self.inputs.is_empty() {
            return;
        }
        let mut notes_in_range = self.player.notes_may_hit(pos);
        notes_in_range.retain(|&i| !self.player.notes[i].flags.blocked);
        let drum = self.config.drum;
        let key = |lane: usize| if drum { drum_group(lane) } else { lane };
        let mut by_dir: [Vec<usize>; MAX_KEY_COUNT] = Default::default();
        for &i in &notes_in_range {
            by_dir[key(self.player.notes[i].direction.index())].push(i);
        }

        // Presses are handled before releases, as in the original.
        let inputs = std::mem::take(&mut self.inputs);
        for input in &inputs {
            let Input::Press(dir, time) = *input else {
                continue;
            };
            self.player.press_key(dir);
            if self.config.botplay {
                continue;
            }
            let candidates = &mut by_dir[key(dir.index())];
            if drum && candidates.is_empty() {
                // Inside a drumroll or balloon, any hit counts on it.
                if let Some(r) = self.active_roll(time) {
                    self.roll_hit(r, out);
                    continue;
                }
            }
            // A note on a lane more that this key plays too: its script hits it.
            let (keys, more) = self.more_lanes;
            if candidates.is_empty() && (0..more).any(|l| l % keys.max(1) == dir.index() && by_dir.get(keys + l).is_some_and(|c| !c.is_empty())) {
                continue;
            }
            let candidates = &mut by_dir[key(dir.index())];
            if candidates.is_empty() {
                // A drum doesn't punish a stray hit.
                let penalize = !drum && self.punishes_stray(pos);
                out.push(PlayEvent::GhostMiss {
                    direction: dir,
                    has_possible_notes: !notes_in_range.is_empty(),
                    penalized: penalize,
                    health_change: self.config.rules.as_ref().map_or(HEALTH_GHOST_MISS_PENALTY, |r| -r.press_miss),
                    score_change: SCORE_GHOST_MISS_PENALTY,
                });
                continue;
            }
            let pick = candidates
                .iter()
                .position(|&i| !self.player.notes[i].flags.low_priority)
                .unwrap_or(0);
            let idx = candidates.remove(pick);
            // Drum Mode: notes of the same pair at the same time are one big
            // note, cleared by a single hit.
            let partners: Vec<usize> = if drum {
                let t = self.player.notes[idx].strum_time();
                let p: Vec<usize> = candidates.iter().copied().filter(|&j| (self.player.notes[j].strum_time() - t).abs() < 2.0).collect();
                candidates.retain(|j| !p.contains(j));
                p
            } else {
                Vec::new()
            };
            self.good_note_hit(idx, time, pos, out);
            for j in partners {
                self.good_note_hit(j, time, pos, out);
            }
        }
        for input in &inputs {
            if let Input::Release(dir) = *input {
                self.player.release_key(dir);
            }
        }
    }

    /// `PlayState.goodNoteHit(note, input)` from a script's own input handling:
    /// player note `idx`, pressed at song time `input_time`.
    pub fn script_note_hit(&mut self, idx: usize, input_time: f64, out: &mut Vec<PlayEvent>) {
        let pos = self.conductor.song_position;
        let Some(n) = self.player.notes.get(idx) else { return };
        if n.has_been_hit || n.handled_miss {
            return;
        }
        self.good_note_hit(idx, input_time, pos, out);
    }

    /// Whether a press that hits nothing is a miss. Never in a song without
    /// notes for the player (a mod's menu made as a song).
    fn punishes_stray(&self, pos: f64) -> bool {
        !self.player.notes.is_empty() && (!self.config.ghost_tapping || !self.player.may_ghost_tap(pos))
    }

    /// `PlayState.ghostNoteMiss(direction, hasPossibleNotes)` from a script.
    pub fn script_ghost_miss(&mut self, dir: NoteDirection, has_possible_notes: bool, out: &mut Vec<PlayEvent>) {
        let pos = self.conductor.song_position;
        let penalize = self.punishes_stray(pos);
        out.push(PlayEvent::GhostMiss {
            direction: dir,
            has_possible_notes,
            penalized: penalize,
            health_change: self.config.rules.as_ref().map_or(HEALTH_GHOST_MISS_PENALTY, |r| -r.press_miss),
            score_change: SCORE_GHOST_MISS_PENALTY,
        });
    }

    /// Drop the queued key presses and releases (a script took over input:
    /// `inputPressQueue = []`).
    pub fn clear_inputs(&mut self) {
        self.inputs.clear();
    }

    /// `strumline.applyNoteData(notes)` on side `player` with `keys` lanes; the
    /// tallies count the player's scoreable notes again.
    pub fn apply_note_data(&mut self, player: bool, notes: Vec<(SongNoteData, NoteKindFlags)>, keys: usize) {
        if player {
            self.tallies.total_notes = notes.iter().filter(|(_, f)| f.scoreable).count() as u32;
            self.player.apply_note_data(notes, keys);
        } else {
            self.opponent.apply_note_data(notes, keys);
        }
    }

    /// Port of `goodNoteHit`.
    fn good_note_hit(&mut self, idx: usize, input_time: f64, pos: f64, out: &mut Vec<PlayEvent>) {
        if self.player.notes[idx].flags.hit_causes_miss {
            // Psych's `hitCausesMiss`: hitting it is a miss.
            let health_change = self.player.notes[idx].flags.miss_health.map_or(self.config.rules.as_ref().map_or(HEALTH_MISS_PENALTY, |r| -r.miss), |h| -h);
            self.player.hit_note(idx, pos);
            let n = &mut self.player.notes[idx];
            if let Some(h) = &mut n.hold {
                h.alive = false;
                h.handled_miss = true;
            }
            n.handled_miss = true;
            out.push(PlayEvent::NoteMiss { index: idx, direction: n.direction, combo_count: self.tallies.combo, health_change });
            return;
        }
        let note_time = self.player.notes[idx].strum_time();
        // `Std.int(songPosition - noteTime - inputLatencyMs)`: truncates toward zero.
        let diff = (input_time - note_time) as i32;
        let rules = self.config.rules.as_ref();
        let judgement = rules.and_then(|r| r.judge(diff as f64)).unwrap_or_else(|| scoring::judge_note(diff as f64, self.config.scoring));
        let score = rules.and_then(|r| r.score(judgement)).unwrap_or_else(|| scoring::score_note(diff as f64, self.config.scoring));

        self.player.hit_note(idx, pos);
        self.player.notes[idx].kept = judgement.is_combo_break();
        let note = &self.player.notes[idx];
        let (direction, scoreable) = (note.direction, note.flags.scoreable);
        let combo_count = self.tallies.combo + scoreable as u32;
        out.push(PlayEvent::NoteHit {
            side: Side::Player,
            index: idx,
            direction,
            judgement: Some(judgement),
            timing_ms: diff,
            score,
            combo_count,
            health_change: rules.map_or_else(|| judgement.health_change(), |r| r.health_change(judgement)),
            combo_break: judgement.is_combo_break(),
            scoreable,
        });
    }

    /// Score an event the way `PlayState` does when no script changed or
    /// cancelled it (`goodNoteHit`, `onNoteMiss`, a hold drop, `ghostNoteMiss`).
    pub fn resolve(&mut self, ev: &PlayEvent) {
        match *ev {
            PlayEvent::NoteHit { side: Side::Player, judgement: Some(j), score, health_change, combo_break, scoreable, .. } => {
                self.score_hit(scoreable, score as f64, j, health_change, combo_break);
            }
            PlayEvent::NoteMiss { health_change, .. } => self.score_miss(health_change),
            PlayEvent::HoldDropped { penalized: true, health_change, score_change, .. } => {
                self.apply_score(score_change, None, health_change, true);
            }
            PlayEvent::DrumRoll { score, .. } if !self.config.botplay => self.song_score += score,
            PlayEvent::GhostMiss { penalized: true, health_change, score_change, .. } => {
                self.health += health_change;
                self.song_score += score_change;
            }
            _ => {}
        }
    }

    /// `goodNoteHit`'s scoring: a scoreable note counts and `applyScore`s.
    pub fn score_hit(&mut self, scoreable: bool, score: f64, judgement: Judgement, health_change: f64, combo_break: bool) {
        if scoreable {
            self.tallies.total_notes_hit += 1;
            self.apply_score(score, Some(judgement), health_change, combo_break);
        }
    }

    /// `onNoteMiss`'s scoring (skipped in botplay).
    pub fn score_miss(&mut self, health_change: f64) {
        if !self.config.botplay {
            let miss = scoring::miss_score(self.config.scoring) as f64;
            self.apply_score(miss, Some(Judgement::Miss), health_change, true);
        }
    }

    /// Port of `applyScore`.
    pub fn apply_score(
        &mut self,
        score: f64,
        judgement: Option<Judgement>,
        health_change: f64,
        combo_break: bool,
    ) {
        if let Some(j) = judgement {
            self.tallies.record(j);
        }
        self.health += health_change;
        if combo_break {
            self.tallies.combo = 0;
        } else {
            self.tallies.combo += 1;
            self.tallies.max_combo = self.tallies.max_combo.max(self.tallies.combo);
        }
        self.song_score += score;
    }

    /// Port of `processNotes`.
    fn process_notes(&mut self, pos: f64, elapsed: f64, out: &mut Vec<PlayEvent>) {
        let since = pos - elapsed * MS_PER_SEC;
        // Opponent: always auto-hit at the strum time.
        for i in self.opponent.active_range(pos) {
            let r = self.opponent.notes[i].process_window(pos, false, since);
            if r.botplay_hit {
                self.opponent.hit_note(i, pos);
                let direction = self.opponent.notes[i].direction;
                out.push(PlayEvent::NoteHit {
                    side: Side::Opponent,
                    index: i,
                    direction,
                    judgement: None,
                    timing_ms: 0,
                    score: 0,
                    combo_count: 0,
                    health_change: 0.0,
                    combo_break: false,
                    scoreable: false,
                });
            }
            let n = &mut self.opponent.notes[i];
            if n.has_missed {
                n.handled_miss = true;
            }
            if let Some(h) = &mut n.hold {
                if h.missed_note && !h.handled_miss {
                    h.handled_miss = true;
                }
            }
        }

        // Player notes.
        let botplay = self.config.botplay;
        for i in self.player.active_range(pos) {
            let (ignore, blocked) = (self.player.notes[i].flags.ignore, self.player.notes[i].flags.blocked);
            let r = self.player.notes[i].process_window(pos, !botplay || ignore || blocked, since);
            if r.botplay_hit {
                self.player.hit_note(i, pos);
                let direction = self.player.notes[i].direction;
                out.push(PlayEvent::NoteHit {
                    side: Side::Player,
                    index: i,
                    direction,
                    judgement: None,
                    timing_ms: 0,
                    score: 0,
                    combo_count: 0,
                    health_change: 0.0,
                    combo_break: false,
                    scoreable: false,
                });
            }
            if !r.cont {
                continue;
            }
            let n = &mut self.player.notes[i];
            if n.has_missed && !n.handled_miss && ignore {
                // Psych's `ignoreNote`: letting it pass costs nothing.
                n.handled_miss = true;
                if let Some(h) = &mut n.hold {
                    h.handled_miss = true;
                    h.alive = false;
                }
            } else if n.has_missed && !n.handled_miss {
                n.handled_miss = true;
                let direction = n.direction;
                out.push(PlayEvent::NoteMiss {
                    index: i,
                    direction,
                    combo_count: self.tallies.combo,
                    health_change: n.flags.miss_health.map_or(self.config.rules.as_ref().map_or(HEALTH_MISS_PENALTY, |r| -r.miss), |h| -h),
                });
            }
        }

        // Drum Mode botplay drums its rolls.
        if botplay && self.config.drum && pos - self.bot_roll_at >= MS_PER_SEC / DRUM_BOT_RATE {
            if let Some(r) = self.active_roll(pos) {
                self.bot_roll_at = pos;
                self.roll_hit(r, out);
            }
        }

        // Player hold notes.
        for i in self.player.active_range(pos) {
            let n = &mut self.player.notes[i];
            let (direction, scoreable) = (n.direction, n.flags.scoreable);
            let Some(h) = n.hold.as_mut() else { continue };
            if !h.alive {
                continue;
            }
            // (Drum Mode scores its rolls by the hit instead.)
            if h.hit_note && !h.missed_note && h.sustain_length > 0.0 && !botplay && scoreable && !self.config.drum {
                self.health += self.config.rules.as_ref().map_or(HEALTH_HOLD_BONUS_PER_SECOND, |r| r.hold_per_second) * elapsed;
                self.song_score += SCORE_HOLD_BONUS_PER_SECOND * elapsed;
            }
            if h.missed_note && !h.handled_miss {
                h.handled_miss = true;
                let remaining = h.sustain_length;
                let hit = h.hit_note;
                let combo_count = self.tallies.combo;
                let (mut penalized, mut health_change, mut score_change) = (false, 0.0, 0.0);
                if !botplay && scoreable && remaining > HOLD_DROP_PENALTY_THRESHOLD_MS {
                    let remaining_sec = remaining / MS_PER_SEC;
                    let uncapped = remaining_sec * HEALTH_HOLD_DROP_PENALTY_PER_SECOND;
                    // If the head was missed, don't penalize again on top of that.
                    let max =
                        HEALTH_HOLD_DROP_PENALTY_MAX - if hit { -HEALTH_MISS_PENALTY } else { 0.0 };
                    health_change = uncapped.clamp(max.min(0.0), 0.0);
                    score_change = SCORE_HOLD_DROP_PENALTY_PER_SECOND * remaining_sec;
                    penalized = true;
                }
                out.push(PlayEvent::HoldDropped {
                    index: i,
                    direction,
                    remaining_ms: remaining,
                    penalized,
                    combo_count,
                    health_change,
                    score_change,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(t: f64, d: i32, l: f64) -> SongNoteData {
        SongNoteData {
            time: t,
            data: d,
            length: l,
            kind: None,
            params: vec![],
        }
    }

    fn session(notes: &[SongNoteData]) -> PlaySession {
        PlaySession::new(
            PlayConfig::default(),
            &[SongTimeChange::new(0.0, 120.0)],
            notes,
            &[],
            |_| NoteKindFlags::default(),
        )
    }

    fn run(s: &mut PlaySession, until: f64) -> Vec<PlayEvent> {
        let mut out = Vec::new();
        let mut t = s.last_position.unwrap_or(0.0);
        while t <= until {
            let from = out.len();
            s.update(t, &mut out);
            for e in out[from..].to_vec() {
                s.resolve(&e);
            }
            t += 1000.0 / 240.0;
        }
        out
    }

    #[test]
    fn drum_pairs() {
        // Up hits a Down note; a Down + Up chord is one big note; a Left
        // press with nothing to hit isn't penalized.
        let mut s = session(&[note(500.0, 1, 0.0), note(1000.0, 1, 0.0), note(1000.0, 2, 0.0), note(1500.0, 3, 0.0)]);
        s.set_drum(true);
        run(&mut s, 499.0);
        s.press(NoteDirection::Up, 500.0);
        s.release(NoteDirection::Up);
        run(&mut s, 999.0);
        s.press(NoteDirection::Down, 1000.0);
        s.release(NoteDirection::Down);
        run(&mut s, 1200.0);
        s.press(NoteDirection::Left, 1200.0);
        s.release(NoteDirection::Left);
        run(&mut s, 1499.0);
        s.press(NoteDirection::Left, 1500.0);
        let ev = run(&mut s, 1800.0);
        assert!(!ev.iter().any(|e| matches!(e, PlayEvent::GhostMiss { penalized: true, .. })));
        assert_eq!(s.tallies.sick, 4);
        assert_eq!(s.tallies.missed, 0);
    }

    #[test]
    fn drum_rolls_and_balloons() {
        // 120 BPM: a 1-beat hold is a drumroll, a 4-beat one a balloon of 6 hits.
        let mut s = session(&[note(500.0, 1, 500.0), note(2000.0, 0, 2000.0)]);
        s.set_drum(true);
        run(&mut s, 499.0);
        s.press(NoteDirection::Down, 500.0);
        s.release(NoteDirection::Down);
        let mut ev = run(&mut s, 600.0);
        for t in [700.0, 800.0, 900.0] {
            s.press(NoteDirection::Left, t);
            s.release(NoteDirection::Left);
            ev.extend(run(&mut s, t + 50.0));
        }
        assert_eq!(ev.iter().filter(|e| matches!(e, PlayEvent::DrumRoll { needed: None, .. })).count(), 3);
        assert!(!ev.iter().any(|e| matches!(e, PlayEvent::HoldDropped { .. })));
        assert_eq!(s.balloon_hits(1), Some(6));
        run(&mut s, 1999.0);
        s.press(NoteDirection::Right, 2000.0);
        s.release(NoteDirection::Right);
        let mut ev = run(&mut s, 2050.0);
        for k in 0..9 {
            let t = 2100.0 + k as f64 * 50.0;
            s.press(NoteDirection::Up, t);
            s.release(NoteDirection::Up);
            ev.extend(run(&mut s, t + 20.0));
        }
        let pops = ev.iter().filter(|e| matches!(e, PlayEvent::DrumRoll { popped: true, .. })).count();
        assert_eq!(pops, 1);
        // Two heads, 3 roll hits, 6 balloon hits and the pop.
        assert_eq!(s.score(), 1000 + 9 * DRUM_ROLL_SCORE as i64 + DRUM_BALLOON_SCORE as i64);
    }

    #[test]
    fn botplay_hits_everything() {
        let mut s = session(&[note(500.0, 0, 0.0), note(1000.0, 2, 1000.0), note(2500.0, 3, 0.0)]);
        s.config.botplay = true;
        let ev = run(&mut s, 3000.0);
        let hits = ev
            .iter()
            .filter(|e| matches!(e, PlayEvent::NoteHit { side: Side::Player, .. }))
            .count();
        assert_eq!(hits, 3);
        assert!(ev.iter().any(|e| matches!(e, PlayEvent::HoldFinished { side: Side::Player, .. })));
        assert!(!ev.iter().any(|e| matches!(e, PlayEvent::NoteMiss { .. } | PlayEvent::HoldDropped { .. })));
        assert_eq!(s.tallies.missed, 0);
    }

    #[test]
    fn botplay_hits_notes_a_slow_frame_jumped() {
        let mut s = session(&[note(500.0, 0, 0.0), note(520.0, 4, 0.0), note(530.0, 2, 0.0)]);
        s.config.botplay = true;
        let mut ev = Vec::new();
        s.update(490.0, &mut ev);
        s.update(900.0, &mut ev);
        assert_eq!(ev.iter().filter(|e| matches!(e, PlayEvent::NoteHit { .. })).count(), 3);
        assert!(!ev.iter().any(|e| matches!(e, PlayEvent::NoteMiss { .. })));
    }

    #[test]
    fn perfect_hit() {
        let mut s = session(&[note(1000.0, 0, 0.0), note(1000.0, 4, 0.0)]);
        run(&mut s, 999.0);
        s.press(NoteDirection::Left, 1000.0);
        let ev = run(&mut s, 1200.0);
        assert!(ev.iter().any(|e| matches!(
            e,
            PlayEvent::NoteHit {
                side: Side::Player,
                judgement: Some(Judgement::Sick),
                score: 500,
                ..
            }
        )));
        assert!(ev.iter().any(|e| matches!(
            e,
            PlayEvent::NoteHit {
                side: Side::Opponent,
                ..
            }
        )));
        assert_eq!(s.score(), 500);
        assert_eq!(s.tallies.sick, 1);
        assert_eq!(s.tallies.combo, 1);
        assert!((s.health - (HEALTH_STARTING + HEALTH_SICK_BONUS)).abs() < 1e-9);
    }

    #[test]
    fn miss_and_ghost() {
        let mut s = session(&[note(500.0, 1, 0.0)]);
        s.press(NoteDirection::Right, 0.0);
        let ev = run(&mut s, 800.0);
        assert!(ev.iter().any(|e| matches!(
            e,
            PlayEvent::GhostMiss {
                penalized: true,
                ..
            }
        )));
        assert!(ev.iter().any(|e| matches!(e, PlayEvent::NoteMiss { .. })));
        assert_eq!(s.tallies.missed, 1);
        assert_eq!(s.score(), -110);
        let expected = HEALTH_STARTING + HEALTH_GHOST_MISS_PENALTY + HEALTH_MISS_PENALTY;
        assert!((s.health - expected).abs() < 1e-9);
    }

    #[test]
    fn stray_presses_are_free_without_notes() {
        let mut s = session(&[]);
        let mut ev = Vec::new();
        s.script_ghost_miss(NoteDirection::Left, false, &mut ev);
        assert!(matches!(ev[0], PlayEvent::GhostMiss { penalized: false, .. }));
    }

    #[test]
    fn hold_note_full_and_dropped() {
        // Full hold: 1000ms long → +250 score per second held.
        let mut s = session(&[note(1000.0, 2, 1000.0)]);
        run(&mut s, 999.0);
        s.press(NoteDirection::Up, 1000.0);
        let ev = run(&mut s, 2100.0);
        assert!(ev.iter().any(|e| matches!(
            e,
            PlayEvent::HoldFinished {
                side: Side::Player,
                ..
            }
        )));
        assert!((s.score() - 750).abs() <= 2, "score was {}", s.score());

        // Dropped halfway: -125/s for the remaining ~500ms and a combo break.
        let mut s = session(&[note(1000.0, 2, 1000.0)]);
        run(&mut s, 999.0);
        s.press(NoteDirection::Up, 1000.0);
        run(&mut s, 1500.0);
        s.release(NoteDirection::Up);
        let ev = run(&mut s, 2100.0);
        assert!(ev.iter().any(|e| matches!(
            e,
            PlayEvent::HoldDropped {
                penalized: true,
                ..
            }
        )));
        assert_eq!(s.tallies.combo, 0);
        assert!(
            (s.score() - (500 + 125 - 62)).abs() <= 3,
            "score was {}",
            s.score()
        );
    }

    #[test]
    fn death() {
        let notes: Vec<_> = (0..20)
            .map(|i| note(200.0 + i as f64 * 50.0, 0, 0.0))
            .collect();
        let mut s = session(&notes);
        let ev = run(&mut s, 3000.0);
        assert!(s.is_dead);
        assert_eq!(
            ev.iter().filter(|e| matches!(e, PlayEvent::Died)).count(),
            1
        );
    }
}
