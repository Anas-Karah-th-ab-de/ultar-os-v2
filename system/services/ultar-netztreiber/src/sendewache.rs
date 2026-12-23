//! The watch over a card's rings (as the transmit watchdog of Linux' network cards): a card that takes frames
//! and never finishes one, or whose receive ring went out of step with the driver's, is broken. The driver
//! did not notice: it reported a link, kept filling the ring and the machine was off the network for good.
//! Now the driver ends; the kernel resets the card and the service manager starts the driver again.

use std::io;
use std::time::{Duration, Instant};

/// How long one frame may stay unfinished while the link is up. Generous: a partner that pauses the card
/// (IEEE 802.3x) holds a frame back as well.
pub const LIMIT: Duration = Duration::from_secs(10);

/// Follows one frame at a time: the last one handed over when the watch looked and had none.
#[derive(Debug)]
pub struct RingWatch {
    what: &'static str,
    mark: Option<(u64, Instant)>,
}

impl RingWatch {
    /// The watch over what is sent.
    pub fn sending() -> RingWatch {
        RingWatch {
            what: "sendet nicht mehr",
            mark: None,
        }
    }

    /// The watch over what is received ([`RingWatch::received`]).
    pub fn receiving() -> RingWatch {
        RingWatch {
            what: "empfaengt nicht mehr",
            mark: None,
        }
    }

    /// The watch over the next send descriptor while the card holds it ([`RingWatch::blocked`]).
    pub fn full() -> RingWatch {
        RingWatch {
            what: "gibt keinen sendeplatz frei",
            mark: None,
        }
    }

    /// One look after sending: `waits` - a frame could not be handed over because the next
    /// descriptor is not free; `sent` - frames handed over so far. A full ring moves on; a
    /// descriptor that nobody finishes (overwritten) stops all sending while every frame handed
    /// over counts as finished (igb, garbage in the ring, 23.12.2026).
    pub fn blocked(&mut self, waits: bool, sent: u64, now: Instant) -> io::Result<()> {
        self.look(waits, sent + 1, |n| n < sent, now)
    }

    /// One look at the receive ring: `taken` - descriptors the driver took so far; `ahead` - the
    /// card's head is past the descriptor the driver waits for. Moments of that are normal (the
    /// descriptor is still being written); a ring that stays so is out of step.
    pub fn received(&mut self, ahead: bool, taken: u64, now: Instant) -> io::Result<()> {
        self.look(ahead, taken + 1, |n| n < taken, now)
    }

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
                    "karte {} (rahmen {n} von {sent} seit {} s unfertig)",
                    self.what,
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

/// Frames through a card so far and the watches over its two rings.
#[derive(Debug)]
pub struct Traffic {
    pub received: u64,
    pub sent: u64,
    /// Receive descriptors taken so far (a refused frame counts as well).
    pub taken: u64,
    pub sending: RingWatch,
    pub receiving: RingWatch,
    /// The send ring stays full.
    pub full: RingWatch,
    /// The last look at the send ring found the next descriptor in the card's hands.
    pub blocked: bool,
}

impl Traffic {
    pub fn new() -> Traffic {
        Traffic {
            received: 0,
            sent: 0,
            taken: 0,
            sending: RingWatch::sending(),
            receiving: RingWatch::receiving(),
            full: RingWatch::full(),
            blocked: false,
        }
    }
}

impl Default for Traffic {
    fn default() -> Traffic {
        Traffic::new()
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
        let (mut w, t) = (RingWatch::sending(), Instant::now());
        assert!(w.look(true, 0, |_| false, t).is_ok(), "nothing sent");
        assert!(w.look(true, 5, |_| false, at(t, 100)).is_ok());
        assert!(w.look(true, 9, |_| false, at(t, 109)).is_ok());
        assert!(w.look(true, 9, |_| false, at(t, 110)).is_err());
    }

    #[test]
    fn a_send_descriptor_nobody_frees_is_reported_after_the_limit() {
        let (mut w, t) = (RingWatch::full(), Instant::now());
        assert!(w.blocked(true, 7, t).is_ok());
        assert!(w.blocked(true, 7, at(t, 9)).is_ok());
        assert!(w.blocked(true, 7, at(t, 10)).is_err());
        // a full ring that moves on, and one that is free again
        let mut w = RingWatch::full();
        for s in 0..60 {
            assert!(w.blocked(true, 7 + s, at(t, s)).is_ok());
        }
        assert!(w.blocked(false, 70, at(t, 61)).is_ok());
        assert!(w.blocked(true, 70, at(t, 80)).is_ok());
    }

    #[test]
    fn steady_traffic_is_no_hang() {
        // the last frame is never finished at the moment of a look, the ones before it are
        let (mut w, t) = (RingWatch::sending(), Instant::now());
        for s in 0..100 {
            let sent = 10 + s * 3;
            assert!(w.look(true, sent, |n| n + 1 < sent, at(t, s)).is_ok());
        }
    }

    #[test]
    fn without_a_link_frames_may_wait() {
        let (mut w, t) = (RingWatch::sending(), Instant::now());
        assert!(w.look(true, 1, |_| false, t).is_ok());
        assert!(w.look(false, 1, |_| false, at(t, 60)).is_ok());
        // the link is back: the limit runs from here
        assert!(w.look(true, 1, |_| false, at(t, 61)).is_ok());
        assert!(w.look(true, 1, |_| false, at(t, 70)).is_ok());
        assert!(w.look(true, 1, |_| false, at(t, 71)).is_err());
    }

    #[test]
    fn a_receive_ring_out_of_step_is_reported() {
        let (mut w, t) = (RingWatch::receiving(), Instant::now());
        // busy: always a descriptor ahead, always another one
        for s in 0..60 {
            assert!(w.received(true, s, at(t, s)).is_ok());
        }
        // idle, then stuck at descriptor 60
        assert!(w.received(false, 60, at(t, 100)).is_ok());
        assert!(w.received(true, 60, at(t, 200)).is_ok());
        assert!(w.received(true, 60, at(t, 209)).is_ok());
        assert!(w.received(true, 60, at(t, 210)).is_err());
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
