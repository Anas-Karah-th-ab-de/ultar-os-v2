//! What the card gets to play: the mixer's sound, and silence behind the last of it.

use super::{Engine, FULL, PERIOD, QUEUE, QUEUE_SEEN};
use crate::resample::to_i16;
use std::io;
use std::time::Instant;

/// Silence behind the last sound (400 ms). The card walks round and round in a ring of its driver
/// (HDA and AC'97: 341 ms) and the driver clears what was played only when it is written to:
/// without more writing the last piece of every sound came again three times a second for as long
/// as nobody played anything else (found 24.12.2026 in QEMU, `apps-funktion.sh` part `ton`).
pub(crate) const TAIL: u64 = 19_200;
/// Periods written in one step at most: a card whose numbers do not move must not hold the loop.
const PERIODS: u64 = QUEUE_SEEN / PERIOD as u64 + 4;

impl Engine {
    /// Asks the card where it is, while anybody plays or records: `false`, it does not say.
    fn look(&mut self) -> bool {
        if self.idle() {
            return false;
        }
        let Some(p) = self.card.device.as_mut().and_then(|d| d.position()) else {
            return false;
        };
        self.card.queued = p.written.saturating_sub(p.played);
        self.echo.align.look(&p);
        self.echo.reference.clear();
        true
    }

    /// Keeps the card's queue at [`QUEUE_SEEN`], or at [`QUEUE`] by the clock where the card does
    /// not say what it holds; then it returns the mono sound that left the queue (what the speaker
    /// played while this step's time passed).
    pub(super) fn play(&mut self, frames: u64) -> Vec<f32> {
        let (mut far, mut goal) = (Vec::new(), QUEUE_SEEN);
        if !self.look() {
            goal = QUEUE;
            self.card.queued -= frames.min(self.card.queued);
            far.extend((0..frames).map(|_| self.echo.reference.pop_front().unwrap_or(0.0)));
        }
        for _ in 0..PERIODS {
            let sounding = self.mix.sounding();
            if self.card.device.is_none()
                || self.card.queued >= goal
                || !sounding && self.card.tail == 0
            {
                break;
            }
            let buf = self.period();
            match self.give(&buf, sounding) {
                Ok(true) => {}
                Ok(false) => break,
                Err(_) => {
                    self.lose_card(self.card.last.unwrap_or_else(Instant::now));
                    break;
                }
            }
        }
        far
    }

    /// The next [`PERIOD`] of everything that plays, as the speaker gets it.
    fn period(&mut self) -> Vec<f32> {
        let mut buf = vec![0.0f32; PERIOD * 2];
        let done = self.mix.mix(&mut buf);
        self.finished.extend(done);
        if self.mono {
            for f in buf.chunks_exact_mut(2) {
                let m = (f[0] + f[1]) / 2.0;
                f[0] = m;
                f[1] = m;
            }
        }
        // the echo canceller hears what the speaker plays: the gain comes first
        if self.master != 1000 {
            let gain = f32::from(self.master) / 1000.0;
            buf.iter_mut().for_each(|s| *s *= gain);
        }
        buf
    }

    /// Writes one period to the card; `false`: it is full (the rest is dropped, not piled up).
    fn give(&mut self, buf: &[f32], sounding: bool) -> io::Result<bool> {
        let pcm = to_i16(buf);
        let Some(dev) = self.card.device.as_mut() else {
            return Ok(false);
        };
        let n = dev.write(&pcm)?;
        let after = dev.position();
        let taken = n / 2;
        self.card.tail = if sounding {
            TAIL
        } else {
            self.card.tail.saturating_sub(taken as u64)
        };
        let mono = buf
            .chunks_exact(2)
            .take(taken)
            .map(|f| (f[0] + f[1]) / 2.0);
        match after {
            Some(p) => {
                self.card.queued = p.written.saturating_sub(p.played);
                self.echo.align.gave(&p, &mono.collect::<Vec<f32>>());
            }
            None => {
                self.card.queued += taken as u64;
                self.echo.reference.extend(mono);
            }
        }
        if n < pcm.len() {
            self.card.queued = self.card.queued.max(FULL);
        }
        Ok(n == pcm.len())
    }
}
