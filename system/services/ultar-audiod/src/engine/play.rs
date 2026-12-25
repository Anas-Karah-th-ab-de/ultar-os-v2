//! What a card gets to play: its mixer's sound, and silence behind the last of it.

use super::{Engine, CUSHION, FULL, PERIOD, QUEUE, QUEUE_MOST, QUEUE_SEEN, REST};
use crate::align::{Align, Ear};
use crate::device::Device;
use crate::mix::Mix;
use crate::resample::to_i16;
use std::collections::VecDeque;
use std::io;
use std::time::Instant;
use ultar_hal_linux::sound::node::Position;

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

/// Periods written in one step at most: a card whose numbers do not move must not hold the loop.
const PERIODS: u64 = QUEUE_MOST / PERIOD as u64 + 4;
/// Frames of silence a card may seem to have put in between without having run dry: its numbers are
/// rounded.
const ROUNDED: u64 = 24;
/// Most frames kept more after one time (20 ms): the driver of the built-in card puts 50 ms of
/// silence in front of late sound, however late it was.
const MORE_AT_ONCE: u64 = 960;

/// What lies in a card's queue: as the card says, or as the engine's clock paces it.
#[derive(Default)]
pub(super) struct Queue {
    frames: u64,
    /// The card says where it is.
    tells: bool,
    /// Frames of silence the card still gets after the last sound.
    pub(super) tail: u64,
    /// The mono sound in the queue, oldest first: the far end of the echo canceller by the clock.
    reference: VecDeque<f32>,
    /// The same by the numbers of a card that says where it is.
    align: Align,
    /// Since when nothing sounds.
    silent: Option<Instant>,
    /// Where the next sound goes by the last look: further now, and the card played silence instead
    /// of a sound that came too late.
    next: Option<u64>,
    /// Frames kept in front of the card because it ran dry with less.
    more: u64,
}

impl Queue {
    /// The time of `far.len()` frames passed: what the speaker played meanwhile by the clock goes
    /// into `far`. `at`: where the card is, if it says so – then that counts for its queue.
    pub(super) fn pass(&mut self, at: Option<Position>, far: &mut [f32]) {
        self.frames = self.frames.saturating_sub(far.len() as u64);
        for f in far {
            *f += self.reference.pop_front().unwrap_or(0.0);
        }
        self.tells = at.is_some();
        if let Some(p) = at {
            let late = self.next.map_or(0, |n| p.written.saturating_sub(n));
            if late > ROUNDED {
                let more = self.more + late.min(MORE_AT_ONCE) + PERIOD as u64;
                self.more = more.min(QUEUE_MOST);
            }
            self.next = self.next.and(Some(p.written));
            self.frames = p.written.saturating_sub(p.played);
            let over = self.reference.len().saturating_sub(self.frames as usize);
            self.reference.drain(..over);
        }
    }

    /// Frames to keep in front of the card: [`QUEUE_SEEN`], and at least [`CUSHION`] beyond what the
    /// card has in its hands; more once it ran dry – the engine gets its turn less often than that.
    /// By the clock where the card does not say what it holds: [`QUEUE`].
    fn goal(&self, dev: &dyn Device) -> u64 {
        if !self.tells {
            return QUEUE;
        }
        let least = QUEUE_SEEN.max(dev.committed() + CUSHION);
        (least + self.more).min(QUEUE_MOST)
    }

    /// Keeps the card's queue as long as it should be ([`Queue::goal`]) with the sound of `mix`;
    /// streams that are played out go to `finished`. A card that had nothing to play for [`REST`]
    /// stops until the next sound. `Err` when the card is gone.
    pub(super) fn fill(
        &mut self,
        dev: &mut dyn Device,
        mix: &mut Mix,
        shape: Shape,
        (finished, now): (&mut Vec<u64>, Instant),
    ) -> io::Result<()> {
        if !mix.sounding() && self.tail == 0 {
            // (from here on the card may run dry)
            self.next = None;
            self.stop(dev, now);
            return Ok(());
        }
        self.silent = None;
        let goal = self.goal(dev);
        for _ in 0..PERIODS {
            let sounding = mix.sounding();
            if self.frames >= goal || !sounding && self.tail == 0 {
                break;
            }
            let mut buf = vec![0.0f32; PERIOD * 2];
            finished.extend(mix.mix(&mut buf));
            shape.apply(&mut buf);
            let pcm = to_i16(&buf);
            let n = dev.write(&pcm)?;
            self.gave(dev, &buf[..n]);
            self.tail = if sounding {
                TAIL
            } else {
                self.tail.saturating_sub(n as u64 / 2)
            };
            if n < pcm.len() {
                // the card is full: the rest is dropped, not piled up
                self.frames = self.frames.max(FULL);
                break;
            }
        }
        Ok(())
    }

    /// Nothing sounds: after [`REST`] the card's output stops.
    fn stop(&mut self, dev: &mut dyn Device, now: Instant) {
        let since = *self.silent.get_or_insert(now);
        if !dev.resting() && now.saturating_duration_since(since) >= REST {
            dev.rest();
            self.frames = 0;
            self.reference.clear();
        }
    }

    /// The card took `buf` (stereo).
    fn gave(&mut self, dev: &mut dyn Device, buf: &[f32]) {
        let mono: Vec<f32> = buf.chunks_exact(2).map(|f| (f[0] + f[1]) / 2.0).collect();
        self.reference.extend(&mono);
        self.frames += mono.len() as u64;
        if let Some(p) = dev.position_own() {
            self.frames = p.written.saturating_sub(p.played);
            self.next = Some(p.written);
            self.align.gave(&p, &mono);
        }
    }

    /// Another microphone `ear`, or the same one after a pause.
    pub(super) fn forget(&mut self, ear: Ear) {
        self.align.forget(ear);
    }

    /// Adds to `far` what this card played while the microphone `ear` heard the frames just read
    /// (`mic`: where that one was right after). `false`: the card does not say where it is.
    pub(super) fn heard(
        &mut self,
        dev: &mut dyn Device,
        ear: Ear,
        mic: &Position,
        far: &mut [f32],
    ) -> bool {
        let Some(p) = dev.position_own() else {
            // a card that rests plays nothing, wherever it is
            return dev.resting();
        };
        self.align.far(ear, p.played, mic, far);
        true
    }
}

impl Engine {
    /// Keeps the queue of every card as long as it should be; returns the mono sound that left
    /// the queues by the clock (what the speakers played while this step's `frames` passed).
    pub(super) fn play(&mut self, frames: u64) -> Vec<f32> {
        let mut far = vec![0.0; usize::try_from(frames).unwrap_or(0)];
        // (nothing plays and nobody records: the card is not asked)
        let asked = !self.idle();
        let dev = self.card.device.as_mut().filter(|_| asked);
        let at = dev.and_then(|d| d.position_own());
        self.card.queue.pass(at, &mut far);
        self.pass_sides(&mut far);
        self.duck_together();
        let shape = Shape {
            mono: self.outs.mono,
            gain: self.outs.master,
        };
        let now = self.card.last.unwrap_or_else(Instant::now);
        let lost = self.card.device.as_mut().is_some_and(|dev| {
            let queue = &mut self.card.queue;
            let done = (&mut self.finished, now);
            queue
                .fill(dev.as_mut(), &mut self.mix, shape, done)
                .is_err()
        });
        if lost {
            self.lose_card(now);
        }
        self.play_sides(now);
        far
    }
}
