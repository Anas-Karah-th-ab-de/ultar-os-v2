//! The echo path: a partitioned-block frequency-domain adaptive filter (overlap-save), kept
//! twice. The *learning* filter changes with every block, the *used* one only when the
//! learning one has done better for a while: when somebody talks on this side the learning
//! filter goes astray, and nobody hears it. How fast it learns follows from the leakage, how
//! much of the echo estimate is found again in what is left over (J.-M. Valin, "On Adjusting
//! the Learning Rate in Frequency Domain Echo Cancellation With Double-Talk", IEEE
//! Transactions on Audio, Speech, and Language Processing 15 (3), 2007). Samples count as
//! 16-bit numbers here: the floors are in that scale.

use super::fft::{Fft, Spectrum, BINS, N};
use super::{Block, BLOCK, PARTS};
use std::collections::VecDeque;

/// Step of the filter before it knows the leakage.
const FIRST_STEP: f32 = 0.25;
/// Leakage assumed at least (a filter that thinks it is perfect never learns again).
const MIN_LEAK: f32 = 0.005;
/// What one block counts in the slow averages (about one second).
const SHARE: f32 = BLOCK as f32 / 16_000.0;
/// Power of a sample from which the far end counts as sound.
const LOUD: f32 = 90_000.0;
/// Blocks in a row (about) after which a filter that adds sound of its own is thrown away.
const LOST: u32 = 50;

/// The energy of a block.
pub(super) fn energy(x: &[f32]) -> f32 {
    x.iter().map(|v| v * v).sum()
}

fn minus(a: &Block, b: &Block) -> Block {
    std::array::from_fn(|i| a[i] - b[i])
}

/// `x` behind a block of silence (overlap-save: only the second half counts).
fn behind_silence(x: &Block) -> [f32; N] {
    let mut out = [0.0; N];
    out[BLOCK..].copy_from_slice(x);
    out
}

/// `from` goes over into `to` within the block.
fn fade(from: &mut Block, to: &Block) {
    for (i, (a, b)) in from.iter_mut().zip(to).enumerate() {
        let t = (i as f32 + 0.5) / BLOCK as f32;
        let t = t * t * (3.0 - 2.0 * t);
        *a += t * (b - *a);
    }
}

/// What one block gave.
pub(super) struct Cleaned {
    /// The microphone without the echo.
    pub(super) rest: Block,
    /// The echo that was taken out.
    pub(super) echo: Block,
}

/// How the learning filter does against the used one.
enum Verdict {
    Better,
    Worse,
    Open,
}

/// The averages behind a [`Verdict`]: over the last blocks and over a longer while.
#[derive(Default)]
struct Race {
    short: f32,
    long: f32,
    short_var: f32,
    long_var: f32,
}

impl Race {
    /// `used` and `learning`: the energy each filter leaves over; `apart`: the energy of what
    /// their estimates differ in.
    fn judge(&mut self, used: f32, learning: f32, apart: f32) -> Verdict {
        let gain = used - learning;
        let var = used * apart;
        self.short = 0.6 * self.short + 0.4 * gain;
        self.long = 0.85 * self.long + 0.15 * gain;
        self.short_var = 0.36 * self.short_var + 0.16 * var;
        self.long_var = 0.7225 * self.long_var + 0.0225 * var;
        let square = |v: f32| v * v.abs();
        let spans = [
            (gain, var, 1.0),
            (self.short, self.short_var, 0.5),
            (self.long, self.long_var, 0.25),
        ];
        let better = spans.iter().any(|(g, v, f)| square(*g) > f * v);
        let worse = spans.iter().any(|(g, v, _)| -square(*g) > 4.0 * v);
        if !better && !worse {
            return Verdict::Open;
        }
        *self = Race::default();
        if better {
            Verdict::Better
        } else {
            Verdict::Worse
        }
    }
}

/// How fast the filter may learn now.
struct Pace {
    /// Slow averages of the spectra of what is left over and of the echo estimate.
    rest: [f32; BINS],
    echo: [f32; BINS],
    /// Correlation of the two, and the echo estimate's own.
    cross: f32,
    own: f32,
    /// Steps made so far; from [`PARTS`] on the leakage is known.
    made: f32,
    settled: bool,
    /// Blocks with a far end that could be heard, up to now.
    heard: u32,
}

impl Pace {
    fn new() -> Pace {
        Pace {
            rest: [0.0; BINS],
            echo: [0.0; BINS],
            cross: 1.0,
            own: 1.0,
            made: 0.0,
            settled: false,
            heard: 0,
        }
    }

    fn leak(&self) -> f32 {
        self.cross / self.own
    }

    /// Follows how much of the echo estimate `echo` is found again in `rest` (power of every
    /// bin): the louder the estimate in what is left, the more this block says.
    fn follow(&mut self, rest: &[f32; BINS], echo: &[f32; BINS], loud: f32) {
        let (mut cross, mut own) = (0.0f32, 0.0f32);
        for k in 0..BINS {
            let (r, e) = (rest[k] - self.rest[k], echo[k] - self.echo[k]);
            cross += r * e;
            own += e * e;
            self.rest[k] += SHARE * (rest[k] - self.rest[k]);
            self.echo[k] += SHARE * (echo[k] - self.echo[k]);
        }
        if own > 0.0 {
            let own = own.sqrt();
            let weight = (2.0 * SHARE * loud).min(0.5 * SHARE);
            self.cross += weight * (cross / own - self.cross);
            self.own += weight * (own - self.own);
        }
        self.own = self.own.max(1.0);
        self.cross = self.cross.clamp(MIN_LEAK * self.own, self.own);
    }

    /// The step of every bin for this block, before the power of the far end counts. `far`:
    /// energy of the far end, `rest` and `echo` what is left and the estimate.
    fn step(
        &mut self,
        far: f32,
        (rest, echo): (&Block, &Block),
        bins: [&Spectrum; 2],
    ) -> [f32; BINS] {
        let (left, guess) = (energy(rest) + 1.0, energy(echo));
        let rest_power: [f32; BINS] = std::array::from_fn(|k| bins[0].power(k));
        let echo_power: [f32; BINS] = std::array::from_fn(|k| bins[1].power(k));
        self.follow(&rest_power, &echo_power, guess / left);
        self.heard += u32::from(far > BLOCK as f32 * LOUD && self.heard < u32::MAX);
        if !self.settled {
            self.settled = self.made > PARTS as f32 && self.leak() > 0.03;
        }
        if !self.settled {
            if far <= N as f32 * 1000.0 {
                return [0.0; BINS];
            }
            let step = FIRST_STEP * (far / left).min(1.0);
            self.made += step;
            return [step; BINS];
        }
        let leak = self.leak();
        let both: f32 = rest.iter().zip(echo).map(|(a, b)| a * b).sum();
        let share = (0.0001 * far + 3.0 * leak * guess) / left;
        let share = share.max(both * both / (1.0 + left * guess)).min(0.5);
        std::array::from_fn(|k| {
            let all = rest_power[k] + 1.0;
            0.7 * (leak * echo_power[k] / all).min(0.5) + 0.3 * share
        })
    }
}

/// The two filters and what they know of the far end.
pub(super) struct EchoPath {
    fft: Fft,
    /// The far end of the last two blocks, and the spectra of the last blocks, newest first.
    far: [f32; N],
    spectra: VecDeque<Spectrum>,
    /// Smoothed power of the far end in every bin.
    power: [f32; BINS],
    used: Vec<Spectrum>,
    learning: Vec<Spectrum>,
    /// What part of a step every partition gets: more where the room's echo is.
    parts: [f32; PARTS],
    race: Race,
    pace: Pace,
    lost: u32,
    turn: usize,
}

impl EchoPath {
    pub(super) fn new() -> EchoPath {
        // most rooms: the sooner, the louder
        let decay: [f32; PARTS] = std::array::from_fn(|j| (-2.4 * j as f32 / PARTS as f32).exp());
        let sum: f32 = decay.iter().sum();
        EchoPath {
            fft: Fft::new(),
            far: [0.0; N],
            spectra: (0..PARTS).map(|_| Spectrum::ZERO).collect(),
            power: [0.0; BINS],
            used: vec![Spectrum::ZERO; PARTS],
            learning: vec![Spectrum::ZERO; PARTS],
            parts: decay.map(|v| 0.8 * v / sum),
            race: Race::default(),
            pace: Pace::new(),
            lost: 0,
            turn: 0,
        }
    }

    /// The filter in use, partition after partition.
    pub(super) fn used(&self) -> &[Spectrum] {
        &self.used
    }

    /// How much of the echo estimate is still found in what is left over (0 to 1).
    pub(super) fn leak(&self) -> f32 {
        self.pace.leak()
    }

    /// The filter knows the room well enough to judge itself.
    pub(super) fn settled(&self) -> bool {
        self.pace.settled
    }

    /// Blocks with a far end that could be heard, since the start.
    pub(super) fn heard(&self) -> u32 {
        self.pace.heard
    }

    /// Takes the echo of the far end `x` out of the microphone `d`.
    pub(super) fn block(&mut self, x: &Block, d: &Block) -> Cleaned {
        self.hear(x);
        let (used, learning) = (self.echo(&self.used), self.echo(&self.learning));
        let (mut rest, mut echo) = (minus(d, &used), used);
        let (mut left, mut guess) = (minus(d, &learning), learning);
        let apart = 10.0 + energy(&minus(&used, &learning));
        let used_leaves = energy(&rest);
        match self.race.judge(used_leaves, energy(&left), apart) {
            Verdict::Better => {
                self.used.clone_from(&self.learning);
                fade(&mut rest, &left);
                fade(&mut echo, &guess);
            }
            Verdict::Worse => {
                self.learning.clone_from(&self.used);
                (left, guess) = (rest, echo);
            }
            Verdict::Open => {}
        }
        self.learn(energy(x), &left, &guess);
        self.give_up(used_leaves > energy(x) + energy(d) + N as f32 * 10_000.0);
        if energy(&rest) > energy(d) {
            // never louder than the microphone itself
            (rest, echo) = (*d, [0.0; BLOCK]);
        }
        Cleaned { rest, echo }
    }

    /// Takes in the next block of the far end.
    fn hear(&mut self, x: &Block) {
        self.far.copy_within(BLOCK.., 0);
        self.far[BLOCK..].copy_from_slice(x);
        let now = self.fft.spectrum(&self.far);
        let new = 0.35 / PARTS as f32;
        for (k, p) in self.power.iter_mut().enumerate() {
            *p = (1.0 - new) * *p + new * now.power(k) + 1.0;
        }
        self.spectra.pop_back();
        self.spectra.push_front(now);
    }

    /// The echo as `filter` expects it.
    fn echo(&self, filter: &[Spectrum]) -> Block {
        let mut sum = Spectrum::ZERO;
        for (w, x) in filter.iter().zip(&self.spectra) {
            sum.add_product(w, x);
        }
        let y = self.fft.signal(&sum);
        std::array::from_fn(|i| y[BLOCK + i])
    }

    /// One step of the learning filter towards the room.
    fn learn(&mut self, far: f32, rest: &Block, echo: &Block) {
        let left = self.fft.spectrum(&behind_silence(rest));
        let guess = self.fft.spectrum(&behind_silence(echo));
        let mut step = self.pace.step(far, (rest, echo), [&left, &guess]);
        for (s, p) in step.iter_mut().zip(&self.power) {
            *s /= p + 10.0;
        }
        for (j, w) in self.learning.iter_mut().enumerate() {
            let x = &self.spectra[j];
            for (k, s) in step.iter().enumerate() {
                let g = self.parts[j] * s;
                w.re[k] += g * (x.re[k] * left.re[k] + x.im[k] * left.im[k]);
                w.im[k] += g * (x.re[k] * left.im[k] - x.im[k] * left.re[k]);
            }
        }
        // the weights stay causal and short: the first partition at every block, the others
        // in turn
        self.turn = (self.turn + 1) % (PARTS - 1);
        for j in [0, 1 + self.turn] {
            let mut w = self.fft.signal(&self.learning[j]);
            w[BLOCK..].fill(0.0);
            self.learning[j] = self.fft.spectrum(&w);
        }
        if self.pace.settled {
            self.share_out();
        }
    }

    /// More of every step for the partitions that carry the room's echo.
    fn share_out(&mut self) {
        let size: [f32; PARTS] = std::array::from_fn(|j| (1.0 + self.learning[j].energy()).sqrt());
        let top = size.iter().fold(1.0f32, |a, v| a.max(*v));
        let sum: f32 = 1.0 + size.iter().map(|v| v + 0.1 * top).sum::<f32>();
        self.parts = size.map(|v| 0.99 * (v + 0.1 * top) / sum);
    }

    /// A filter that keeps adding sound the far end cannot explain starts over.
    fn give_up(&mut self, adds: bool) {
        self.lost = if adds {
            self.lost + 1
        } else {
            self.lost.saturating_sub(1)
        };
        if self.lost <= LOST {
            return;
        }
        self.lost = 0;
        self.used.fill(Spectrum::ZERO);
        self.learning.fill(Spectrum::ZERO);
        (self.pace.settled, self.pace.made) = (false, 0.0);
    }
}
