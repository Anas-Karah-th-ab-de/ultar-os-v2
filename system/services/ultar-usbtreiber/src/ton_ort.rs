//! Two things about time of a sound card (`ton.rs`): the rate an asynchronous output asks for (its
//! feedback endpoint), and where the sound is – what the echo cancellation of a call needs to know
//! which piece the speaker played while the microphone heard another.

use super::{Dir, Sound, OVERRUN, UNDERRUN};
use crate::ton_rueck::FB_SLOT;
use crate::xhci::Controller;
use ultar_uac::pace::feedback_rate;
use ultar_uac::SYSTEM_RATE;
use ultar_usbtreiber::Event;

impl Dir {
    /// A feedback transfer ended: the rate the card asks for, then queued again.
    pub(super) fn feedback(&mut self, c: &Controller, slot: u32, e: &Event) {
        let rate = self.choice.rate;
        let Some(fb) = self.fb.as_mut() else { return };
        let Some(at) = fb.inflight.iter().position(|t| t.0 == e.param) else {
            if matches!(e.code(), UNDERRUN | OVERRUN) {
                c.doorbell(slot, fb.dci);
            }
            return;
        };
        for k in 0..=at {
            let Some((_, i)) = fb.inflight.pop_front() else {
                break;
            };
            if k == at && e.ok() {
                let got = fb.packet.saturating_sub(e.left() as usize);
                let mut b = vec![0u8; got.min(FB_SLOT)];
                if c.a.read(fb.page + i * FB_SLOT, &mut b) {
                    if let Some(asked) = feedback_rate(&b, fb.high_speed) {
                        self.pacer.follow(rate, asked);
                    }
                }
            }
            fb.arm(c, i);
        }
        c.doorbell(slot, fb.dci);
    }

    /// Playing: the place the next frame gets and the frames played, in frames of the system. A
    /// packet counts as played when it is done.
    fn place_out(&self) -> (u64, u64) {
        let coming: u64 = self
            .inflight
            .iter()
            .map(|t| u64::from(self.frames.get(t.1).copied().unwrap_or(0)))
            .sum();
        let waiting = (self.queue.len() / self.choice.alt.frame().max(1)) as u64;
        place(self.moved, coming, waiting, self.choice.rate)
    }
}

impl Sound {
    /// Tells the kernel where the card is, after every turn while it runs.
    pub(super) fn tell_place(&self, c: &Controller) {
        if !self.running() {
            return;
        }
        let (written, played) = self.play.as_ref().map_or((0, 0), Dir::place_out);
        // everything that came is handed over (or lost)
        let came = self.record.as_ref().map_or(0, |d| d.moved);
        let place = [written, played, came, came];
        let _ = c.dev.snd_position_n(self.no, place);
    }
}

/// `(the place the next frame gets, frames played)` at 48 kHz, of a card with `rate`: `moved`
/// frames were put into packets so far, those of `coming` are not done, `waiting` have no packet yet.
fn place(moved: u64, coming: u64, waiting: u64, rate: u32) -> (u64, u64) {
    let system = |frames: u64| frames * u64::from(SYSTEM_RATE) / u64::from(rate.max(1));
    (
        system(moved + waiting),
        system(moved.saturating_sub(coming)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_on_their_way_and_waiting_sound_are_still_to_come() {
        // 32 packets of a millisecond on their way, 10 ms wait
        assert_eq!(place(48_000, 1_536, 480, 48_000), (48_480, 46_464));
        // the same at 44.1 kHz comes out in the frames of the system
        assert_eq!(place(44_100, 1_411, 441, 44_100), (48_480, 46_464));
        // a card that just started, and a rate a broken descriptor may name
        assert_eq!(place(0, 0, 0, 48_000), (0, 0));
        assert_eq!(place(10, 20, 0, 0).1, 0);
    }
}
