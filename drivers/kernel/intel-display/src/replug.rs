//! The cable of the only screen: pulled and plugged in again (OFFEN-PLAN 3.26).
//!
//! Its pipe runs on without a monitor. A DisplayPort monitor that comes back has forgotten the link and
//! stays dark until it is trained anew; so the running mode is set again. [`Cable`] says when.

use crate::mode::Timing;
use crate::tc::Fate;

/// Longest a monitor that is plugged in but does not answer yet is asked, and how often (ms).
const PATIENCE_MS: u64 = 20_000;
const AGAIN_MS: u64 = 2_000;

/// Most links made anew in this time (ms): some monitors let go for a moment when a picture starts, and
/// each would bring the next one.
const LINKS: usize = 3;
const LINKS_MS: u64 = 30_000;

/// Where the cable is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum At {
    /// A monitor is there, or was never missed.
    #[default]
    There,
    Pulled,
    /// Back since then (ms); the link is tried at `next`.
    Back {
        since: u64,
        next: u64,
    },
}

/// What is known of the cable between two looks at the port.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cable {
    at: At,
    /// When the last links were made anew, the oldest first.
    links: [Option<u64>; LINKS],
}

impl Cable {
    /// That of a screen nobody looked at yet.
    pub const fn new() -> Self {
        Self {
            at: At::There,
            links: [None; LINKS],
        }
    }

    /// It is pulled.
    pub fn is_pulled(&self) -> bool {
        self.at == At::Pulled
    }

    /// One look at the port at `now` (ms); `true`: the link is to be made anew now ([`Cable::done`] ends
    /// that, otherwise it is tried again for a while).
    pub fn look(&mut self, fate: Fate, now: u64) -> bool {
        let long = |since: u64| now.saturating_sub(since) > PATIENCE_MS;
        self.at = match (self.at, fate) {
            (_, Fate::Gone) => At::Pulled,
            (At::There, Fate::Keep) => At::There,
            (At::There | At::Pulled, _) => {
                let next = self.links[0].map_or(now, |at| now.max(at + LINKS_MS));
                At::Back { since: next, next }
            }
            (At::Back { since, .. }, _) if long(since) => At::There,
            (back, _) => back,
        };
        match self.at {
            At::Back { since, next } if now >= next => {
                self.at = At::Back {
                    since,
                    next: now + AGAIN_MS,
                };
                true
            }
            _ => false,
        }
    }

    /// The link runs again since `now` (ms).
    pub fn done(&mut self, now: u64) {
        self.at = At::There;
        self.links.rotate_left(1);
        self.links[LINKS - 1] = Some(now);
    }
}

/// The mode the monitor that is there now gets, of its `modes`: the one that ran, else one of the same
/// size (another monitor may be at the cable). One that says nothing of itself gets what ran.
pub fn mode_for(ran: &Timing, modes: &[Timing]) -> Option<Timing> {
    if modes.is_empty() {
        return Some(*ran);
    }
    let size = |t: &&Timing| (t.hdisplay, t.vdisplay) == (ran.hdisplay, ran.vdisplay);
    let same = modes.iter().find(|t| t.same_signal(ran));
    same.or_else(|| modes.iter().find(size)).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cable_that_is_plugged_in_again_gets_its_link_once() {
        let mut c = Cable::default();
        assert!(!c.look(Fate::Keep, 0));
        assert!(!c.look(Fate::Gone, 500) && !c.look(Fate::Gone, 60_000));
        assert!(c.is_pulled() && c.look(Fate::Keep, 60_500));
        c.done(60_500);
        assert!(!c.look(Fate::Keep, 61_000) && !c.look(Fate::Keep, 90_000));
        // a dock in its place without a look in between
        assert!(c.look(Fate::Rerouted, 91_000));
    }

    #[test]
    fn a_monitor_that_does_not_answer_yet_is_tried_again_for_a_while() {
        let mut c = Cable::default();
        c.look(Fate::Gone, 0);
        let tried: Vec<u64> = (1..100)
            .map(|i| i * 500)
            .filter(|t| c.look(Fate::Keep, *t))
            .collect();
        assert_eq!(tried[..3], [500, 2_500, 4_500]);
        assert_eq!((tried.len(), tried.last()), (11, Some(&20_500)));
        // pulled again: from the beginning
        assert!(!c.look(Fate::Gone, 60_000) && c.look(Fate::Keep, 60_500));
    }

    /// A monitor that lets go whenever a picture starts must not flicker for ever.
    #[test]
    fn a_monitor_that_lets_go_with_every_picture_gets_three_links_in_half_a_minute() {
        let mut c = Cable::new();
        let mut made = Vec::new();
        for now in (0..60_000).step_by(500) {
            let gone = made.last().map_or(now == 0, |at| *at + 500 == now);
            if c.look(if gone { Fate::Gone } else { Fate::Keep }, now) {
                c.done(now);
                made.push(now);
            }
        }
        assert_eq!(made, [500, 1_500, 2_500, 30_500, 31_500, 32_500]);
    }

    #[test]
    fn another_monitor_gets_a_mode_it_has() {
        let of = |w, h, clock| Timing {
            hdisplay: w,
            vdisplay: h,
            clock,
            ..Timing::default()
        };
        let ran = of(1920, 1080, 297_000);
        assert_eq!(mode_for(&ran, &[]), Some(ran));
        assert_eq!(mode_for(&ran, &[of(1920, 1080, 148_500), ran]), Some(ran));
        let (slow, large) = (of(1920, 1080, 148_500), of(2560, 1440, 241_500));
        assert_eq!(mode_for(&ran, &[large, slow]), Some(slow));
        assert_eq!(mode_for(&ran, &[large]), None);
    }
}
