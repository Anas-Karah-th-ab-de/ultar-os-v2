//! Which piece of sound the speaker played while the microphone heard another – for a card that says
//! where it is ([`crate::device::Device::position`]).
//!
//! The echo canceller compares the two sides frame by frame. Counting time with the clock of the
//! system goes wrong in three ways: the driver puts silence in front of sound that comes too late,
//! the card's clock is not the system's (100 ppm are 6 ms a minute, and a call is long), and the
//! queue in front of the speaker is longer than anybody knows. The card's own numbers have none of
//! that: every frame written and every frame recorded has its number, and `played - recorded` says
//! how the two countings belong together. That difference moves only when the card starts anew, or
//! slowly, when speaker and microphone are two cards with a clock each.

use std::collections::VecDeque;
use ultar_hal_linux::sound::node::Position;

/// Frames of the played sound kept (1 s): what is still queued and what the microphone's reader
/// may be behind.
const KEEP: usize = 48_000;
/// Frames the number of a piece may be off its expected one (a card at 44.1 kHz counts rounded).
const SLACK: i64 = 4;
/// The far end is given this much early (8 ms): a card that counts whole packets says a little less
/// than it played, and an echo must never come before its sound.
const EARLY: i64 = 384;
/// Looks at the difference kept; the middle one counts (a single look may be off by a packet).
const LOOKS: usize = 15;
/// Looks needed before a difference is corrected.
const SURE: usize = 5;
/// From here on the difference is a new one, taken at once (10 ms).
const JUMP: i64 = 480;
/// Up to here it stays as it is (1 ms); in between it moves by [`STEP`] frames a look, so that the
/// filter follows.
const FINE: i64 = 48;
/// One sample at the canceller's 16 kHz.
const STEP: i64 = 3;

/// The played sound by the card's numbers, and how they belong to the microphone's.
#[derive(Default)]
pub struct Align {
    /// Mono, oldest first; the frame behind the last one has the number `end`.
    played: VecDeque<f32>,
    end: u64,
    looks: VecDeque<i64>,
    /// While the microphone heard frame `m`, the speaker played frame `m + offset`.
    offset: Option<i64>,
}

impl Align {
    /// Forgets everything: another card, or the same one started anew.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The difference used now, in frames.
    pub fn offset(&self) -> Option<i64> {
        self.offset
    }

    /// One look at the card.
    pub fn look(&mut self, p: &Position) {
        let now = p.played as i64 - p.recorded as i64;
        if self.looks.len() == LOOKS {
            self.looks.pop_front();
        }
        self.looks.push_back(now);
        let Some(used) = self.offset else {
            self.offset = Some(now);
            return;
        };
        if self.looks.len() < SURE {
            return;
        }
        let mut sorted: Vec<i64> = self.looks.iter().copied().collect();
        sorted.sort_unstable();
        let middle = sorted[sorted.len() / 2];
        let off = middle - used;
        if off.abs() > JUMP {
            self.offset = Some(middle);
        } else if off.abs() > FINE {
            self.offset = Some(used + STEP * off.signum());
        }
    }

    /// `mono` was written; `after` is where the card was right after that.
    pub fn gave(&mut self, after: &Position, mono: &[f32]) {
        let start = after.written.saturating_sub(mono.len() as u64);
        let gap = start as i64 - self.end as i64;
        if self.end == 0 {
            self.end = start;
        } else if gap < -SLACK {
            // the card counts from the start again
            self.clear();
            self.end = start;
        } else if gap > SLACK {
            // silence the driver put in between, or the card played while nobody wrote
            let silence = (gap as usize).min(KEEP);
            self.played.extend(std::iter::repeat_n(0.0, silence));
            self.end = start;
        }
        self.played.extend(mono);
        self.end += mono.len() as u64;
        let over = self.played.len().saturating_sub(KEEP);
        self.played.drain(..over);
    }

    /// What the speaker played while the microphone heard the `n` frames just read (`after`: where
    /// the card was right after the read): `n` frames, silence where nothing was written.
    pub fn far(&self, after: &Position, n: usize) -> Vec<f32> {
        let Some(offset) = self.offset else {
            return vec![0.0; n];
        };
        let first = after.read as i64 - n as i64 + offset + EARLY;
        let oldest = self.end as i64 - self.played.len() as i64;
        (0..n as i64)
            .map(|i| {
                usize::try_from(first + i - oldest)
                    .ok()
                    .and_then(|at| self.played.get(at))
                    .copied()
                    .unwrap_or(0.0)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(written: u64, played: u64, recorded: u64, read: u64) -> Position {
        Position {
            written,
            played,
            recorded,
            read,
        }
    }

    /// `n` frames, each its own number (from `first`).
    fn count(first: u64, n: u64) -> Vec<f32> {
        (first..first + n).map(|i| i as f32).collect()
    }

    #[test]
    fn a_frame_of_the_microphone_finds_what_the_speaker_played_then() {
        let mut a = Align::default();
        // the first piece lands behind 50 ms of silence, the microphone started 100 frames later
        a.gave(&at(2_640, 0, 0, 0), &count(2_400, 240));
        a.gave(&at(2_880, 10, 0, 0), &count(2_640, 240));
        a.look(&at(2_880, 2_500, 2_400, 2_160));
        // frames 2160..2170 of the microphone: the speaker played 2260.. (8 ms early: 2644..)
        let far = a.far(&at(2_880, 2_500, 2_400, 2_170), 10);
        assert_eq!(far, count(2_160 + 100 + 384, 10));
        // behind what was written there is silence, and so there is before it
        assert_eq!(a.far(&at(0, 0, 0, 9_000), 3), [0.0; 3]);
        assert_eq!(a.far(&at(0, 0, 0, 1_200), 3), [0.0; 3]);
    }

    #[test]
    fn silence_of_the_driver_and_a_card_that_starts_anew_are_seen_in_the_numbers() {
        let mut a = Align::default();
        a.look(&at(0, 0, 0, 0));
        a.gave(&at(240, 0, 0, 0), &count(1, 240));
        // the writer was late: 2400 frames of silence and 960 that passed
        a.gave(&at(3_840, 1_200, 1_200, 0), &count(3_601, 240));
        let far = a.far(&at(3_840, 0, 0, 3_840 - 384), 3_840);
        assert_eq!((far[239], far[240], far[3_599]), (240.0, 0.0, 0.0));
        assert_eq!((far[3_600], far[3_839]), (3_601.0, 3_840.0));
        // rounded numbers are no gap
        a.gave(&at(4_081, 0, 0, 0), &count(3_841, 240));
        assert_eq!(a.end, 4_080);
        // the card was set up again and counts from 0
        a.gave(&at(2_640, 0, 0, 0), &count(7, 240));
        assert_eq!((a.end, a.played.len(), a.offset()), (2_640, 240, None));
    }

    #[test]
    fn the_difference_follows_a_drift_in_small_steps_and_a_new_start_at_once() {
        let mut a = Align::default();
        a.look(&at(0, 1_000, 900, 0));
        assert_eq!(a.offset(), Some(100));
        // one look that is off by some packets changes nothing
        for i in 0..20u64 {
            let wrong = if i == 10 { 300 } else { 0 };
            a.look(&at(0, 1_000 + wrong, 900, 0));
        }
        assert_eq!(a.offset(), Some(100));
        // two clocks: one frame every fourth look (200 ppm would be one in twenty)
        let mut worst = 0;
        for i in 0..4_000i64 {
            let true_off = 100 + i / 4;
            a.look(&at(0, 10_000 + true_off as u64, 10_000, 0));
            worst = worst.max((a.offset().unwrap() - true_off).abs());
        }
        assert!(worst <= FINE + 2 * STEP + LOOKS as i64, "{worst} frames behind");
        // the card started anew: within some looks
        for _ in 0..LOOKS {
            a.look(&at(0, 5_000, 0, 0));
        }
        assert_eq!(a.offset(), Some(5_000));
    }
}
