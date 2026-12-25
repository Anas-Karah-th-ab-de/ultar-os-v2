//! Echo cancellation for calls on the device's own speaker.
//!
//! The far end (what the speaker plays, taken from the mixer's output) goes through an
//! estimate of the room and is subtracted from the microphone. 16 kHz mono, blocks of 8 ms,
//! 16 partitions = 128 ms of echo path.
//!
//! * [`path`]: the estimate, an adaptive filter kept twice, so that somebody talking on this
//!   side does not spoil the one in use.
//! * [`drift`]: speaker and microphone on two cards have two clocks; the far end is read at
//!   the microphone's.
//! * [`Damper`]: what the filter leaves over (a speaker that distorts, the first seconds in a
//!   room) is turned down while nobody talks on this side.
//!
//! What it does **not** cover (`docs/archiv/integration/ultar-audiod.md`): an echo later than
//! 128 ms, and a loud echo together with a much quieter voice, which is turned down with it.

use drift::FarEnd;
use path::{energy, Cleaned, EchoPath};
use std::collections::VecDeque;

mod drift;
mod fft;
mod path;
#[cfg(test)]
mod tests;

/// Samples of one block.
pub const BLOCK: usize = 128;
/// Partitions: 16 x 8 ms = 128 ms of echo path.
const PARTS: usize = 16;
/// Samples the far end may be ahead when the microphone begins (16 ms): what was played
/// before it recorded has no partner.
const MAX_LEAD: usize = 2 * BLOCK;
/// Samples it may be ahead later (0.25 s): the card's queue fills while the system's clock
/// runs a little faster than the card's, and what is queued is heard later.
const MAX_QUEUED: usize = 4_000;
/// Samples the microphone may be ahead (32 ms) before the far end counts as silent: the card
/// had nothing to play.
const MAX_LAG: usize = 4 * BLOCK;
/// Samples count as 16-bit numbers inside.
const SCALE: f32 = 32_768.0;
/// Level of the far end from which it counts as sound (about -40 dBFS).
const SOUND: f32 = 300.0 * 300.0;

/// One block of samples.
type Block = [f32; BLOCK];

/// Turns down what the filter leaves over. The leakage says how much of it is still echo: all
/// of it while nobody talks on this side, little of it while somebody does.
struct Damper {
    /// The gain at the end of the last block.
    gain: f32,
    /// Energy of the echo that may be left, fading like a room does.
    left: f32,
}

impl Damper {
    /// The quietest it gets (-26 dB).
    const FLOOR: f32 = 0.05;
    /// Blocks with a far end (3 s) in which the leakage is still a guess, and how many times
    /// the guess counts then and later.
    const EARLY: u32 = 375;
    const CAUTION: (f32, f32) = (6.0, 2.0);

    fn apply(&mut self, c: &mut Cleaned, path: &EchoPath) {
        self.left = (0.6 * self.left).max(path.leak() * energy(&c.echo));
        let times = if path.heard() < Self::EARLY {
            Self::CAUTION.0
        } else {
            Self::CAUTION.1
        };
        let want = if self.left < 1.0 {
            1.0
        } else {
            (1.0 - times * self.left / (energy(&c.rest) + 1.0)).clamp(Self::FLOOR, 1.0)
        };
        // down at once, and up at once for somebody who talks; else within a few blocks
        let to = if want < self.gain || want > 0.5 {
            want
        } else {
            self.gain + 0.35 * (want - self.gain)
        };
        let from = std::mem::replace(&mut self.gain, to);
        if (from, to) != (1.0, 1.0) {
            for (i, v) in c.rest.iter_mut().enumerate() {
                *v *= from + (to - from) * (i + 1) as f32 / BLOCK as f32;
            }
        }
    }
}

/// The echo canceller of one call.
pub struct Aec {
    far_end: FarEnd,
    far_q: VecDeque<f32>,
    near_q: VecDeque<f32>,
    path: EchoPath,
    damper: Damper,
    /// The microphone delivered something.
    begun: bool,
    blocks: u64,
}

impl Default for Aec {
    fn default() -> Self {
        Self::new()
    }
}

impl Aec {
    /// A canceller that knows nothing yet about the room.
    pub fn new() -> Self {
        Self {
            far_end: FarEnd::new(),
            far_q: VecDeque::new(),
            near_q: VecDeque::new(),
            path: EchoPath::new(),
            damper: Damper {
                gain: 1.0,
                left: 0.0,
            },
            begun: false,
            blocks: 0,
        }
    }

    /// Blocks processed so far.
    pub fn blocks(&self) -> u64 {
        self.blocks
    }

    /// How much faster the microphone's clock runs than the speaker's (parts per million), as
    /// far as the echo showed it.
    pub fn drift_ppm(&self) -> f64 {
        self.far_end.ppm()
    }

    /// `yes`: `far` comes frame for frame with `near`, at one clock (the cards said their numbers);
    /// else a difference of the clocks is looked for in the echo.
    pub fn set_paired(&mut self, yes: bool) {
        self.far_end.set_paired(yes);
    }

    /// Feeds `far` (what was played) and `near` (what the microphone heard) and appends the
    /// microphone without the echo to `out`. The first samples of both belong together, and
    /// so does every later pair, whenever they come. Output comes in blocks of [`BLOCK`];
    /// what does not fill a block waits for the next call.
    pub fn process(&mut self, far: &[f32], near: &[f32], out: &mut Vec<f32>) {
        self.far_end.read(far, &mut self.far_q);
        self.near_q.extend(near);
        self.begun |= !near.is_empty();
        let ahead = self.far_q.len().saturating_sub(self.near_q.len());
        if ahead > MAX_QUEUED || (!self.begun && ahead > MAX_LEAD) {
            self.far_q.drain(..ahead - MAX_LEAD);
        }
        while self.near_q.len() >= BLOCK {
            let missing = BLOCK.saturating_sub(self.far_q.len());
            if missing > 0 && self.near_q.len() < MAX_LAG {
                break;
            }
            self.far_q.extend(std::iter::repeat_n(0.0, missing));
            let (x, d) = (taken(&mut self.far_q), taken(&mut self.near_q));
            self.block(&x, &d, out);
        }
    }

    fn block(&mut self, x: &Block, d: &Block, out: &mut Vec<f32>) {
        self.blocks += 1;
        let mut cleaned = self.path.block(x, d);
        self.damper.apply(&mut cleaned, &self.path);
        let sounding = energy(x) > BLOCK as f32 * SOUND;
        self.far_end.follow(&self.path, sounding);
        out.extend(cleaned.rest.iter().map(|v| v / SCALE));
    }
}

/// The first block of `queue` (silence where it ends early), as 16-bit numbers.
fn taken(queue: &mut VecDeque<f32>) -> Block {
    std::array::from_fn(|_| queue.pop_front().unwrap_or(0.0) * SCALE)
}
