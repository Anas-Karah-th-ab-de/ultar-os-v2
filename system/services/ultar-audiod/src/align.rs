//! Which piece of sound the speaker played while the microphone heard another – for cards that say
//! where they are ([`crate::device::Device::position`]).
//!
//! The echo canceller compares the two sides frame by frame. Counting time with the clock of the
//! system goes wrong in three ways: the driver puts silence in front of sound that comes too late,
//! the card's clock is not the system's (100 ppm are 6 ms a minute, and a call is long), and the
//! queue in front of the speaker is longer than anybody knows. The card's own numbers have none of
//! that: every frame written and every frame recorded has its number, and `played - recorded` says
//! how the two countings belong together. One card has one clock, and the difference stays. Two
//! cards (the microphone of a camera, a headset) have two, and it moves by some frames a second.
//!
//! A single look at the numbers is off by what a card counts at once (a packet, a burst of its
//! DMA). The straight line through the looks of the last seconds is right to a fraction of a frame;
//! the far end is read along it, between the frames too, and so the echo path stands still.

use std::collections::VecDeque;
use ultar_hal_linux::sound::node::Position;

/// Frames of the played sound kept (1 s): what is still queued and what the microphone's reader
/// may be behind.
const KEEP: usize = 48_000;
/// Frames the number of a piece may be off its expected one (a card at 44.1 kHz counts rounded).
const SLACK: i64 = 4;
/// The far end is given this much early (8 ms): a card that counts whole packets says a little less
/// than it played, and an echo must never come before its sound.
const EARLY: f64 = 384.0;
/// What an older look still counts at the next one: the last 10 s make the line (a look every 5 ms).
const FADE: f64 = 1.0 - 1.0 / 2_000.0;
/// The slope of the line is believed when its looks span more than this (frames squared, summed
/// over the looks): some 3 s. Before, the difference counts as one that stays.
const STEADY: f64 = 5e11;
/// The first looks are taken as they come; later the difference moves slowly.
const FIRST: u32 = 15;
/// Most it moves then, in frames per frame: more than any two clocks differ (1000 ppm).
const SLEW: f64 = 0.001;
/// From here on the difference is a new one (10 ms), when as many looks in a row say so.
const JUMP: f64 = 480.0;
const SURE: u32 = 5;

/// The microphone a far end is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ear {
    /// The one everybody hears.
    Own,
    /// The one of calls, beside it (a headset).
    Call,
}

/// How the numbers of the speaker belong to those of one microphone: while the microphone heard
/// frame `m`, the speaker played frame `m + difference(m)`.
#[derive(Default)]
struct Belong {
    looks: u32,
    /// Looks in a row that are far off the line.
    strange: u32,
    /// The line through the looks (fading sums): their weight, where the microphone and the
    /// difference were on average, and how both spread.
    weight: f64,
    at: f64,
    mean: f64,
    spread: f64,
    turn: f64,
    /// The difference used at the end of the last piece.
    used: Option<f64>,
}

impl Belong {
    /// The difference at frame `m` of the microphone, as the line has it.
    fn line(&self, m: f64) -> f64 {
        self.mean + self.turn / (self.spread + STEADY) * (m - self.at)
    }

    /// One look at both cards: the speaker is at `played`, the microphone at `recorded`.
    fn look(&mut self, played: u64, recorded: u64) {
        let (m, now) = (recorded as f64, played as f64 - recorded as f64);
        if self.looks > 0 && (now - self.line(m)).abs() > JUMP {
            self.strange += 1;
            if self.strange < SURE {
                return;
            }
            *self = Self::default(); // the card started anew
        }
        self.strange = 0;
        self.looks = self.looks.saturating_add(1);
        self.weight = FADE * self.weight + 1.0;
        let (dm, dn) = (m - self.at, now - self.mean);
        self.at += dm / self.weight;
        self.mean += dn / self.weight;
        self.spread = FADE * self.spread + dm * (m - self.at);
        self.turn = FADE * self.turn + dm * (now - self.mean);
    }

    /// The difference at the beginning and at the end of the `n` frames read up to frame `read`.
    fn over(&mut self, read: u64, n: usize) -> (f64, f64) {
        let line = self.line(read as f64);
        let from = self.used.unwrap_or(line);
        let most = if self.looks <= FIRST {
            JUMP
        } else {
            SLEW * n as f64
        };
        let to = line.clamp(from - most, from + most);
        self.used = Some(to);
        (from, to)
    }
}

/// The played sound of one card by its own numbers, and how they belong to the microphones'.
#[derive(Default)]
pub struct Align {
    /// Mono, oldest first; the frame behind the last one has the number `end`.
    played: VecDeque<f32>,
    end: u64,
    own: Belong,
    call: Belong,
}

impl Align {
    fn ear(&mut self, ear: Ear) -> &mut Belong {
        match ear {
            Ear::Own => &mut self.own,
            Ear::Call => &mut self.call,
        }
    }

    /// Another microphone, or the same one after a pause: the next look says how the numbers
    /// belong together.
    pub fn forget(&mut self, ear: Ear) {
        *self.ear(ear) = Belong::default();
    }

    /// `mono` was written; `after` is where the card was right after that.
    pub fn gave(&mut self, after: &Position, mono: &[f32]) {
        let start = after.written.saturating_sub(mono.len() as u64);
        let gap = start as i64 - self.end as i64;
        if self.end == 0 {
            self.end = start;
        } else if gap < -SLACK {
            // the card counts from the start again
            *self = Self::default();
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

    /// Adds to `far` what the speaker played while the microphone heard the frames just read, as
    /// many as `far` has; `played`: where the speaker is, `mic`: where the microphone was right
    /// after the read. Nothing where nothing was written.
    pub fn far(&mut self, ear: Ear, played: u64, mic: &Position, far: &mut [f32]) {
        let n = far.len();
        let belong = self.ear(ear);
        belong.look(played, mic.recorded);
        let (from, to) = belong.over(mic.read, n);
        let oldest = self.end as f64 - self.played.len() as f64;
        let first = mic.read as f64 - n as f64 + from + EARLY - oldest;
        for (i, f) in far.iter_mut().enumerate() {
            let i = i as f64;
            *f += self.sound(first + i + (to - from) * i / n as f64);
        }
    }

    /// The played sound at the place `at` (in frames behind the oldest one kept), between two
    /// frames too: on the curve through the four around it.
    fn sound(&self, at: f64) -> f32 {
        let (whole, part) = (at.floor() as i64, (at - at.floor()) as f32);
        let [a, b, c, d] = [-1, 0, 1, 2].map(|k| {
            let i = usize::try_from(whole + k).ok();
            i.and_then(|i| self.played.get(i)).copied().unwrap_or(0.0)
        });
        let bend = 2.0 * a - 5.0 * b + 4.0 * c - d + part * (3.0 * (b - c) + d - a);
        b + 0.5 * part * (c - a + part * bend)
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

    /// The far end of the `n` frames read last, with the numbers of `p`.
    fn far(a: &mut Align, p: &Position, n: usize) -> Vec<f32> {
        let mut far = vec![0.0; n];
        a.far(Ear::Own, p.played, p, &mut far);
        far
    }

    #[test]
    fn a_frame_of_the_microphone_finds_what_the_speaker_played_then() {
        let mut a = Align::default();
        // the first piece lands behind 50 ms of silence, the microphone started 100 frames later
        a.gave(&at(2_640, 0, 0, 0), &count(2_400, 240));
        a.gave(&at(2_880, 10, 0, 0), &count(2_640, 240));
        // frames 2160..2170 of the microphone: the speaker played 2260.. (8 ms early: 2644..)
        let got = far(&mut a, &at(2_880, 2_500, 2_400, 2_170), 10);
        assert_eq!(got, count(2_160 + 100 + 384, 10));
        // behind what was written there is silence, and so there is before it
        assert_eq!(far(&mut a, &at(0, 9_100, 9_000, 9_000), 3), [0.0; 3]);
        assert_eq!(far(&mut a, &at(0, 1_300, 1_200, 1_200), 3), [0.0; 3]);
    }

    #[test]
    fn silence_of_the_driver_and_a_card_that_starts_anew_are_seen_in_the_numbers() {
        let mut a = Align::default();
        a.gave(&at(240, 0, 0, 0), &count(1, 240));
        // the writer was late: 2400 frames of silence and 960 that passed
        a.gave(&at(3_840, 1_200, 1_200, 0), &count(3_601, 240));
        let got = far(&mut a, &at(3_840, 0, 0, 3_840 - 384), 3_840);
        assert_eq!((got[239], got[240], got[3_599]), (240.0, 0.0, 0.0));
        assert_eq!((got[3_600], got[3_839]), (3_601.0, 3_840.0));
        // rounded numbers are no gap
        a.gave(&at(4_081, 0, 0, 0), &count(3_841, 240));
        assert_eq!(a.end, 4_080);
        // the card was set up again and counts from 0
        a.gave(&at(2_640, 0, 0, 0), &count(7, 240));
        assert_eq!((a.end, a.played.len()), (2_640, 240));
        assert_eq!(a.own.used, None);
    }

    /// Two clocks, and cards that count whole packets of 48 frames; a look every 5 ms or so.
    #[test]
    fn the_difference_of_two_clocks_is_found_to_a_fraction_of_a_frame() {
        for ppm in [0.0, 100.0, -200.0] {
            let mut b = Belong::default();
            let (mut time, mut seed) = (0.0f64, 7u64);
            let (mut used, mut worst, mut moved) = (0.0, 0.0f64, 0.0f64);
            for look in 0..4_000 {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                time += 200.0 + (seed >> 57) as f64;
                let (played, recorded) = (time * (1.0 + ppm * 1e-6) + 5_000.0, time);
                let packets = |frames: f64| frames as u64 / 48 * 48;
                b.look(packets(played), packets(recorded));
                let (from, to) = b.over(recorded as u64, 240);
                if look > FIRST {
                    moved = moved.max((to - from).abs());
                    assert_eq!(from, used, "no jump between two pieces");
                }
                used = to;
                if look > 1_000 {
                    worst = worst.max((to - (played - recorded)).abs());
                }
            }
            println!("{ppm} ppm: {worst:.2} frames off at most, {moved:.3} in one piece");
            assert!(worst < 3.0, "{ppm} ppm: {worst} frames off");
            assert!(moved <= SLEW * 240.0 + 1e-6, "{moved}");
        }
    }

    #[test]
    fn a_look_that_is_off_changes_nothing_and_a_card_that_starts_anew_counts_at_once() {
        let mut b = Belong::default();
        for i in 0..100u64 {
            let wrong = if i % 10 == 5 { 1_000 } else { 0 };
            b.look(1_000 + 240 * i + wrong, 900 + 240 * i);
            b.over(900 + 240 * i, 240);
        }
        assert_eq!(b.used, Some(100.0));
        for i in 0..SURE as u64 {
            b.look(9_000 + 240 * i, 240 * i);
        }
        assert_eq!(b.over(960, 240), (9_000.0, 9_000.0));
    }

    /// The headset of a call and the microphone in the room count on their own.
    #[test]
    fn every_microphone_has_numbers_of_its_own() {
        let mut a = Align::default();
        a.gave(&at(4_800, 0, 0, 0), &count(0, 4_800));
        let (room, headset) = (at(0, 0, 900, 900), at(0, 0, 70_000, 70_000));
        let (mut one, mut two) = ([0.0f32; 4], [0.0f32; 4]);
        a.far(Ear::Own, 1_000, &room, &mut one);
        a.far(Ear::Call, 1_000, &headset, &mut two);
        assert_eq!(one.as_slice(), count(1_000 - 4 + 384, 4));
        assert_eq!(one, two, "both hear the same moment");
        // the headset is another one now; the room's stays as it was
        a.forget(Ear::Call);
        assert_eq!((a.own.used, a.call.used), (Some(100.0), None));
        // what several speakers play adds up
        a.far(Ear::Own, 1_000, &room, &mut one);
        assert_eq!(one[0], 2.0 * two[0]);
    }
}
