//! What a card gets to play: its mixer's sound, and silence behind the last of it.

use super::{Engine, FULL, PERIOD, QUEUE};
use crate::device::Device;
use crate::mix::Mix;
use crate::resample::to_i16;
use std::collections::VecDeque;
use std::io;
use std::time::Instant;

/// Silence behind the last sound (400 ms). The card walks round and round in a ring of its driver
/// (HDA and AC'97: 341 ms) and the driver clears what was played only when it is written to:
/// without more writing the last piece of every sound came again three times a second for as long
/// as nobody played anything else (found 24.12.2026 in QEMU, `apps-funktion.sh` part `ton`).
pub(crate) const TAIL: u64 = 19_200;

/// What is done to the sound of an output before its card gets it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    /// Both channels in every speaker (`accessibility.mono_audio`).
    pub(super) mono: bool,
    /// Per mille: volume and mute of a card without a control of its own.
    pub(super) gain: u16,
}

impl Shape {
    fn apply(self, buf: &mut [f32]) {
        if self.mono {
            for f in buf.chunks_exact_mut(2) {
                let m = (f[0] + f[1]) / 2.0;
                f[0] = m;
                f[1] = m;
            }
        }
        // the echo canceller hears what the speaker plays: the gain comes first
        if self.gain != 1000 {
            let gain = f32::from(self.gain) / 1000.0;
            buf.iter_mut().for_each(|s| *s *= gain);
        }
    }
}

/// What lies in a card's queue, as the engine's clock paces it.
#[derive(Default)]
pub(super) struct Queue {
    frames: u64,
    /// Frames of silence the card still gets after the last sound.
    pub(super) tail: u64,
    /// The mono sound in the queue, oldest first: the far end of the echo canceller.
    reference: VecDeque<f32>,
}

impl Queue {
    /// The time of `far.len()` frames passed: what the speaker played meanwhile goes into `far`.
    pub(super) fn pass(&mut self, far: &mut [f32]) {
        self.frames = self.frames.saturating_sub(far.len() as u64);
        for f in far {
            *f += self.reference.pop_front().unwrap_or(0.0);
        }
    }

    /// Keeps the card's queue at [`QUEUE`] with the sound of `mix`; streams that are played out
    /// go to `finished`. `Err` when the card is gone.
    pub(super) fn fill(
        &mut self,
        dev: &mut dyn Device,
        mix: &mut Mix,
        shape: Shape,
        finished: &mut Vec<u64>,
    ) -> io::Result<()> {
        while self.frames < QUEUE {
            let sounding = mix.sounding();
            if !sounding && self.tail == 0 {
                break;
            }
            let mut buf = vec![0.0f32; PERIOD * 2];
            finished.extend(mix.mix(&mut buf));
            shape.apply(&mut buf);
            let pcm = to_i16(&buf);
            let n = dev.write(&pcm)?;
            let taken = n / 2;
            self.frames += taken as u64;
            self.tail = if sounding {
                TAIL
            } else {
                self.tail.saturating_sub(taken as u64)
            };
            let mono = buf.chunks_exact(2).map(|f| (f[0] + f[1]) / 2.0);
            self.reference.extend(mono.take(taken));
            if n < pcm.len() {
                // the card is full: the rest is dropped, not piled up
                self.frames = self.frames.max(FULL);
                break;
            }
        }
        Ok(())
    }
}

impl Engine {
    /// Keeps the queue of every card full; returns the mono sound that left the queues (what
    /// the speakers played while this step's `frames` passed).
    pub(super) fn play(&mut self, frames: u64) -> Vec<f32> {
        let mut far = vec![0.0; usize::try_from(frames).unwrap_or(0)];
        self.card.queue.pass(&mut far);
        self.pass_sides(&mut far);
        self.duck_together();
        let shape = Shape {
            mono: self.outs.mono,
            gain: self.outs.master,
        };
        let lost = self.card.device.as_mut().is_some_and(|dev| {
            let queue = &mut self.card.queue;
            let done = &mut self.finished;
            queue
                .fill(dev.as_mut(), &mut self.mix, shape, done)
                .is_err()
        });
        if lost {
            self.lose_card(self.card.last.unwrap_or_else(Instant::now));
        }
        self.play_sides();
        far
    }
}
