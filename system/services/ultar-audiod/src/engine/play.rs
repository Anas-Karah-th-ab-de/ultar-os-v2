//! What the card gets to play: the mixer's sound, and silence behind the last of it.

use super::{Engine, FULL, PERIOD, QUEUE};
use crate::resample::to_i16;
use std::time::Instant;

/// Silence behind the last sound (400 ms). The card walks round and round in a ring of its driver
/// (HDA and AC'97: 341 ms) and the driver clears what was played only when it is written to:
/// without more writing the last piece of every sound came again three times a second for as long
/// as nobody played anything else (found 24.12.2026 in QEMU, `apps-funktion.sh` part `ton`).
pub(crate) const TAIL: u64 = 19_200;

impl Engine {
    /// Keeps the card's queue at [`QUEUE`]; returns the mono sound that left the queue (what
    /// the speaker played while this step's time passed).
    pub(super) fn play(&mut self, frames: u64) -> Vec<f32> {
        self.card.queued -= frames.min(self.card.queued);
        let far: Vec<f32> = (0..frames)
            .map(|_| self.echo.reference.pop_front().unwrap_or(0.0))
            .collect();
        let mut lost = false;
        if let Some(dev) = self.card.device.as_mut() {
            while self.card.queued < QUEUE {
                let sounding = self.mix.sounding();
                if !sounding && self.card.tail == 0 {
                    break;
                }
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
                let pcm = to_i16(&buf);
                match dev.write(&pcm) {
                    Ok(n) => {
                        let taken = n / 2;
                        self.card.queued += taken as u64;
                        self.card.tail = if sounding {
                            TAIL
                        } else {
                            self.card.tail.saturating_sub(taken as u64)
                        };
                        self.echo
                            .reference
                            .extend(buf.chunks_exact(2).take(taken).map(|f| (f[0] + f[1]) / 2.0));
                        if n < pcm.len() {
                            // the card is full: the rest is dropped, not piled up
                            self.card.queued = self.card.queued.max(FULL);
                            break;
                        }
                    }
                    Err(_) => {
                        lost = true;
                        break;
                    }
                }
            }
        }
        if lost {
            self.lose_card(self.card.last.unwrap_or_else(Instant::now));
        }
        far
    }
}
