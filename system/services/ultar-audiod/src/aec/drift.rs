//! Two cards, two clocks: the speakers of one card and the microphone of another (a camera, a
//! headset) never run at quite the same rate, and the echo comes a little later (or sooner)
//! all the time, by 1.6 samples a second at 100 ppm. A filter that has to follow that takes
//! out next to nothing. The learned echo path itself shows it: compared with what it was a
//! while ago, its phase has turned by the way the echo moved. The far end is then read that
//! much slower or faster ([`Resampler::trim`]), and the path stands still. One card with one
//! clock shows no movement and is left alone. Cards that say where they are need none of this:
//! their numbers show both clocks at once (`align.rs`, [`FarEnd::set_paired`]).

use super::fft::{Spectrum, N};
use super::path::EchoPath;
use super::BLOCK;
use crate::resample::Resampler;
use std::collections::VecDeque;

/// Blocks with sound between two looks at the path (0.8 s of it).
const LOOK: u32 = 100;
/// Bins the path is compared in (125 Hz to 3 kHz: what speech and small speakers have).
const LOW: usize = 2;
const HIGH: usize = 48;
/// The looks that agree with the last one at least this much count (0 to 1).
const ALIKE: f64 = 0.5;
/// What one look changes of the rate.
const TRUST: f64 = 0.5;
/// Largest difference of two clocks that is believed (parts of one).
const LARGEST: f64 = 500e-6;

/// The far end, read at the clock of the microphone.
pub(super) struct FarEnd {
    reader: Resampler,
    /// The path at the last look, and the blocks since then: all, and those with sound.
    before: Vec<Spectrum>,
    blocks: u32,
    sounding: u32,
    /// How much later the echo comes with every sample.
    rate: f64,
    /// Whoever feeds it knows both clocks already.
    paired: bool,
}

impl FarEnd {
    pub(super) fn new() -> FarEnd {
        FarEnd {
            reader: Resampler::same_rate(),
            before: Vec::new(),
            blocks: 0,
            sounding: 0,
            rate: 0.0,
            paired: false,
        }
    }

    /// `yes`: the far end comes at the microphone's clock already, there is nothing to find out.
    pub(super) fn set_paired(&mut self, yes: bool) {
        if yes && !self.paired {
            self.rate = 0.0;
            self.reader.trim(1.0);
        }
        if yes != self.paired {
            self.before.clear();
            (self.blocks, self.sounding) = (0, 0);
        }
        self.paired = yes;
    }

    /// How far the microphone's clock is ahead of the speaker's (parts per million).
    pub(super) fn ppm(&self) -> f64 {
        self.rate * 1e6
    }

    /// Takes the far end as it was played and appends it at the microphone's clock to `out`.
    pub(super) fn read(&mut self, played: &[f32], out: &mut VecDeque<f32>) {
        let mut at_rate = Vec::with_capacity(played.len() + 1);
        self.reader.process(played, &mut at_rate);
        out.extend(at_rate);
    }

    /// Looks after a block whether the echo moved; `sounding`: the block had a far end.
    pub(super) fn follow(&mut self, path: &EchoPath, sounding: bool) {
        self.blocks += 1;
        if self.paired || !path.settled() || !sounding {
            return;
        }
        self.sounding += 1;
        if self.sounding < LOOK && !self.before.is_empty() {
            return;
        }
        if let Some(moved) = moved(&self.before, path.used()) {
            let rate = moved / (f64::from(self.blocks) * BLOCK as f64);
            let rate = self.rate + TRUST * rate.clamp(-LARGEST, LARGEST);
            self.rate = rate.clamp(-LARGEST, LARGEST);
            self.reader.trim(1.0 - self.rate);
        }
        self.before = path.used().to_vec();
        (self.blocks, self.sounding) = (0, 0);
    }
}

/// How many samples later the echo comes in `now` than in `before`; `None`: the two are not
/// the same room.
fn moved(before: &[Spectrum], now: &[Spectrum]) -> Option<f64> {
    let (mut re, mut im) = ([0.0f64; HIGH], [0.0f64; HIGH]);
    let (mut a_power, mut b_power) = (0.0f64, 0.0f64);
    for (a, b) in now.iter().zip(before) {
        for k in LOW..HIGH {
            re[k] += f64::from(a.re[k] * b.re[k] + a.im[k] * b.im[k]);
            im[k] += f64::from(a.im[k] * b.re[k] - a.re[k] * b.im[k]);
            a_power += f64::from(a.power(k));
            b_power += f64::from(b.power(k));
        }
    }
    let alike: f64 = (LOW..HIGH).map(|k| re[k].hypot(im[k])).sum();
    let both = (a_power * b_power).sqrt();
    if both <= 0.0 || alike < ALIKE * both {
        return None;
    }
    // the phase turns with the frequency: first the low bins, where even a long way is less
    // than half a turn, then more of them, turned back by what is known already
    let turn = std::f64::consts::TAU / N as f64;
    let mut way = 0.0f64;
    for top in [10, 20, HIGH] {
        let (mut sum, mut weight) = (0.0f64, 0.0f64);
        for k in LOW..top {
            let (s, c) = (turn * k as f64 * way).sin_cos();
            let (r, i) = (re[k] * c - im[k] * s, re[k] * s + im[k] * c);
            let size = r.hypot(i);
            sum -= size * k as f64 * i.atan2(r);
            weight += size * (k * k) as f64;
        }
        if weight > 0.0 {
            way += sum / weight / turn;
        }
    }
    Some(way)
}

#[cfg(test)]
mod tests {
    use super::super::fft::Fft;
    use super::*;

    /// The path of one reflection `at` samples late, in the first partition.
    fn reflection(at: f64) -> Vec<Spectrum> {
        let mut x = [0.0f32; N];
        for (i, v) in x.iter_mut().enumerate().take(BLOCK) {
            let a = std::f64::consts::PI * (i as f64 - at);
            *v = if a.abs() < 1e-9 {
                1.0
            } else {
                (a.sin() / a) as f32
            };
        }
        vec![Fft::new().spectrum(&x)]
    }

    #[test]
    fn a_path_that_moved_says_by_how_much() {
        for way in [0.0, 0.3, -1.6, 4.5] {
            let found = moved(&reflection(60.0), &reflection(60.0 + way)).unwrap();
            assert!((found - way).abs() < 0.05, "{way}: {found}");
        }
    }

    #[test]
    fn another_room_and_no_room_say_nothing() {
        let silent = vec![Spectrum::ZERO];
        assert!(moved(&silent, &reflection(60.0)).is_none());
        assert!(moved(&[], &reflection(60.0)).is_none());
        let mut two = reflection(20.0);
        two.insert(0, Spectrum::ZERO);
        assert!(moved(&reflection(60.0), &two).is_none(), "8 ms later");
    }
}
