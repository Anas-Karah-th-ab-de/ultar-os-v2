//! The watch over sent frames (as the transmit watchdog of Linux' network cards): a card that takes frames
//! and never finishes one is broken - its rings are unreadable for it, its transmit unit hangs. The driver
//! did not notice: it reported a link, kept filling the ring and the machine was off the network for good.
//! Now the driver ends; the kernel resets the card and the service manager starts the driver again.

use std::io;
use std::time::{Duration, Instant};

/// How long one frame may stay unfinished while the link is up. Generous: a partner that pauses the card
/// (IEEE 802.3x) holds a frame back as well.
pub const LIMIT: Duration = Duration::from_secs(10);

/// Follows one frame at a time: the last one sent when the watch looked and had none.
#[derive(Debug, Default)]
pub struct SendWatch {
    mark: Option<(u64, Instant)>,
}

impl SendWatch {
    /// One look: `up` - the link is there (without one the card may hold frames as long as it likes);
    /// `sent` - frames handed to the card so far; `done(n)` - whether frame `n` (from 0) is finished.
    /// An error: the watched frame stayed unfinished for [`LIMIT`].
    pub fn look(
        &mut self,
        up: bool,
        sent: u64,
        done: impl Fn(u64) -> bool,
        now: Instant,
    ) -> io::Result<()> {
        if !up || self.mark.is_some_and(|(n, _)| done(n)) {
            self.mark = None;
        }
        match self.mark {
            Some((n, since)) if now.duration_since(since) >= LIMIT => {
                Err(io::Error::other(format!(
                    "karte sendet nicht mehr (rahmen {n} von {sent} seit {} s unfertig)",
                    now.duration_since(since).as_secs()
                )))
            }
            Some(_) => Ok(()),
            None => {
                if up && sent > 0 && !done(sent - 1) {
                    self.mark = Some((sent - 1, now));
                }
                Ok(())
            }
        }
    }
}

/// Whether frame `n` of `sent` left a ring of `ring` descriptors that are used in turn: its slot was
/// taken again since (that needs it finished), or the slot says so (`slot(index)`).
pub fn finished(n: u64, sent: u64, ring: usize, slot: impl Fn(usize) -> bool) -> bool {
    sent - n > ring as u64 || slot((n % ring as u64) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: Instant, s: u64) -> Instant {
        t + Duration::from_secs(s)
    }

    #[test]
    fn a_card_that_finishes_nothing_is_reported_after_the_limit() {
        let (mut w, t) = (SendWatch::default(), Instant::now());
        assert!(w.look(true, 0, |_| false, t).is_ok(), "nothing sent");
        assert!(w.look(true, 5, |_| false, at(t, 100)).is_ok());
        assert!(w.look(true, 9, |_| false, at(t, 109)).is_ok());
        assert!(w.look(true, 9, |_| false, at(t, 110)).is_err());
    }

    #[test]
    fn steady_traffic_is_no_hang() {
        // the last frame is never finished at the moment of a look, the ones before it are
        let (mut w, t) = (SendWatch::default(), Instant::now());
        for s in 0..100 {
            let sent = 10 + s * 3;
            assert!(w.look(true, sent, |n| n + 1 < sent, at(t, s)).is_ok());
        }
    }

    #[test]
    fn without_a_link_frames_may_wait() {
        let (mut w, t) = (SendWatch::default(), Instant::now());
        assert!(w.look(true, 1, |_| false, t).is_ok());
        assert!(w.look(false, 1, |_| false, at(t, 60)).is_ok());
        // the link is back: the limit runs from here
        assert!(w.look(true, 1, |_| false, at(t, 61)).is_ok());
        assert!(w.look(true, 1, |_| false, at(t, 70)).is_ok());
        assert!(w.look(true, 1, |_| false, at(t, 71)).is_err());
    }

    #[test]
    fn a_slot_used_again_was_finished() {
        let never = |_: usize| false;
        assert!(!finished(0, 1, 4, never));
        assert!(!finished(0, 4, 4, never));
        assert!(finished(0, 5, 4, never));
        assert!(finished(6, 7, 4, |i| i == 2));
    }
}
