//! A hot-plug slot over time (PCIe 6.x §6.7): what one look at its status words means and what the kernel
//! does next. The kernel looks when the port sends its message and otherwise now and then; the state is
//! the same either way, so a lost message only costs time.
//!
//! Something put in is switched on, gets time to train its link and is then set up. Something to be taken out
//! announces itself with the button (five seconds to change one's mind, as with every other system) and is
//! let go in order, or it is simply pulled: then it is gone and nothing on it is touched any more. A device that
//! went and came between two looks is another device.

/// How long a link has to stand before anybody talks to the device (§6.6.1).
pub const SETTLE_MS: u64 = 100;
/// How long a device may take to bring its link up.
pub const LINK_MS: u64 = 3000;
/// Time to change one's mind after the button.
pub const BUTTON_MS: u64 = 5000;
/// A link that goes away and returns within this time belongs to the same moment.
const FLAP_MS: u64 = 200;

/// Slot control bits.
pub mod ctl {
    /// Attention button, power fault, presence change, command done, data link change: send a message.
    pub const EVENTS: u32 = 1 | 1 << 1 | 1 << 3 | 1 << 12;
    /// Hot-plug messages on.
    pub const MESSAGE: u32 = 1 << 5;
    /// Field of the power light: on, blinking, off.
    pub const LIGHT: u32 = 3 << 8;
    /// Power light on.
    pub const LIGHT_ON: u32 = 1 << 8;
    /// Power light blinking.
    pub const LIGHT_BLINK: u32 = 2 << 8;
    /// Power light off.
    pub const LIGHT_OFF: u32 = 3 << 8;
    /// Power of the slot off.
    pub const POWER_OFF: u32 = 1 << 10;
    /// Status bits that stay set until cleared (upper half): button, power fault, latch, presence, command done, link.
    pub const LATCHED: u32 = (0x1f | 1 << 8) << 16;
}

/// What the slot has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Caps {
    /// A power controller.
    pub power: bool,
    /// A power light.
    pub light: bool,
    /// Devices may be pulled without a word.
    pub surprise: bool,
    /// The number printed next to the slot.
    pub number: u16,
    /// The port says whether its link is active.
    pub link: bool,
}

impl Caps {
    /// From the slot and link capabilities.
    pub fn of(slot: u32, link: u32) -> Caps {
        Caps {
            power: slot & 1 << 1 != 0,
            light: slot & 1 << 4 != 0,
            surprise: slot & 1 << 5 != 0,
            number: (slot >> 19) as u16,
            link: link & 1 << 20 != 0,
        }
    }
}

/// One look at the slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Look {
    /// Something is in it.
    pub present: bool,
    /// The link to it is active.
    pub link: bool,
    /// The button was pressed since the last look.
    pub button: bool,
    /// Its power failed since the last look.
    pub fault: bool,
    /// Presence or link changed since the last look.
    pub changed: bool,
}

impl Look {
    /// From the slot control/status and link control/status words.
    pub fn of(slot: u32, link: u32) -> Look {
        let s = slot >> 16;
        Look {
            present: s & 1 << 6 != 0,
            link: link & 1 << 29 != 0,
            button: s & 1 != 0,
            fault: s & 1 << 1 != 0,
            changed: s & (1 << 3 | 1 << 8) != 0,
        }
    }
}

/// Where the slot is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Nothing in it.
    Empty,
    /// Something is in it since then; its link comes up. `linked`: since when the link stands (0: not yet).
    Settling {
        /// When it was switched on (ms).
        since: u64,
        /// When the link came up (ms, 0: not yet).
        linked: u64,
    },
    /// Set up. `gone`: since when nothing answers there (0: it does).
    Up {
        /// When presence or link went away (ms).
        gone: u64,
    },
    /// The button was pressed then: it leaves unless pressed again.
    Leaving {
        /// When the button was pressed (ms).
        since: u64,
    },
    /// Switched off, still in the slot.
    Off,
    /// It did not come up, or its power failed; left alone until it is taken out or the button pressed.
    Failed,
}

/// What to do now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// Nothing.
    Wait,
    /// Switch the slot on (light blinking).
    PowerOn,
    /// Find and set up what is behind the port; [`Slot::settled`] takes the outcome.
    BringUp,
    /// The button: light blinking.
    Announce,
    /// The button again: light on.
    Keep,
    /// Let go of everything behind the port in order, then switch it off; [`Slot::refused`] if it cannot.
    TakeOut,
    /// Everything behind the port is gone: let go of it without touching it; slot off.
    Lost,
    /// Its link never came up: slot off, say so.
    GiveUp,
}

/// One slot.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    /// What it has.
    pub caps: Caps,
    /// Where it is.
    pub state: State,
    /// The port has said that something is there. One that never did although a device answers behind it cannot tell: where the
    /// firmware keeps the hot-plug for itself the presence bit may stay 0 (QEMU 11 with ACPI hot-plug, 25.12.2026: every device
    /// behind a root port was taken off a second after the start).
    told: bool,
}

impl Slot {
    /// A slot at the start; `up`: the firmware found something in it.
    pub fn new(caps: Caps, up: bool) -> Slot {
        Slot { caps, state: if up { State::Up { gone: 0 } } else { State::Empty }, told: false }
    }

    /// Something is there and answers, as far as the port can say.
    fn there(&self, l: Look) -> bool {
        l.present && (l.link || !self.caps.link)
    }

    fn on(&mut self, now: u64) -> Step {
        self.state = State::Settling { since: now, linked: 0 };
        Step::PowerOn
    }

    /// One look at `now` (ms).
    pub fn look(&mut self, now: u64, l: Look) -> Step {
        self.told |= self.there(l);
        let now = now.max(1);
        match self.state {
            State::Empty if l.present || l.link => self.on(now),
            State::Empty => Step::Wait,
            State::Settling { since, linked } => self.settling(now, l, since, linked),
            State::Up { gone } => self.up(now, l, gone),
            State::Leaving { since } => self.leaving(now, l, since),
            State::Off | State::Failed if !l.present && !l.link => {
                self.state = State::Empty;
                Step::Wait
            }
            State::Off | State::Failed if l.button => self.on(now),
            State::Off | State::Failed => Step::Wait,
        }
    }

    fn settling(&mut self, now: u64, l: Look, since: u64, linked: u64) -> Step {
        if !l.present && !l.link {
            // pulled again before it was used
            self.state = State::Empty;
            return Step::Lost;
        }
        if l.fault {
            self.state = State::Failed;
            return Step::GiveUp;
        }
        let up = if self.caps.link { l.link } else { now - since >= LINK_MS / 3 };
        let linked = if !up { 0 } else if linked == 0 { now } else { linked };
        self.state = State::Settling { since, linked };
        if linked != 0 && now - linked >= SETTLE_MS {
            self.state = State::Up { gone: 0 };
            return Step::BringUp;
        }
        if linked == 0 && now - since >= LINK_MS {
            self.state = State::Failed;
            return Step::GiveUp;
        }
        Step::Wait
    }

    fn up(&mut self, now: u64, l: Look, gone: u64) -> Step {
        if l.fault {
            self.state = State::Failed;
            return Step::Lost;
        }
        if self.there(l) {
            // away and back between two looks, or for longer than a blink: another device, or this one without its settings
            if l.changed || gone != 0 && now - gone >= FLAP_MS {
                self.state = State::Empty;
                return Step::Lost;
            }
            self.state = State::Up { gone: 0 };
            if l.button {
                self.state = State::Leaving { since: now };
                return Step::Announce;
            }
            return Step::Wait;
        }
        if !self.told {
            return Step::Wait;
        }
        if !l.present || gone != 0 && now - gone >= FLAP_MS {
            self.state = State::Empty;
            return Step::Lost;
        }
        self.state = State::Up { gone: if gone == 0 { now } else { gone } };
        Step::Wait
    }

    fn leaving(&mut self, now: u64, l: Look, since: u64) -> Step {
        if !self.there(l) {
            self.state = State::Empty;
            return Step::Lost;
        }
        if l.button {
            self.state = State::Up { gone: 0 };
            return Step::Keep;
        }
        if now - since >= BUTTON_MS {
            self.state = State::Off;
            return Step::TakeOut;
        }
        Step::Wait
    }

    /// The outcome of [`Step::BringUp`].
    pub fn settled(&mut self, ok: bool) {
        self.state = if ok { State::Up { gone: 0 } } else { State::Failed };
    }

    /// Something behind the port cannot be let go of ([`Step::TakeOut`]): it stays.
    pub fn refused(&mut self) {
        self.state = State::Up { gone: 0 };
    }

    /// Whether the slot waits for time to pass (the kernel looks again soon without a message).
    pub fn waits(&self) -> bool {
        matches!(self.state, State::Settling { .. } | State::Leaving { .. }) || matches!(self.state, State::Up { gone } if gone != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Look = Look { present: true, link: true, button: false, fault: false, changed: false };
    const NOTHING: Look = Look { present: false, link: false, button: false, fault: false, changed: false };

    fn caps() -> Caps {
        // button, power controller, attention light, power light, surprise, hot-plug capable; slot 7
        Caps::of(0x7b | 7 << 19, 1 << 20)
    }

    fn up() -> Slot {
        let mut s = Slot::new(caps(), true);
        assert_eq!(s.look(0, HERE), Step::Wait);
        s
    }

    #[test]
    fn the_words_are_read() {
        assert_eq!(caps(), Caps { power: true, light: true, surprise: true, number: 7, link: true });
        let l = Look::of((1 | 1 << 3 | 1 << 6) << 16, 1 << 29);
        assert_eq!(l, Look { present: true, link: true, button: true, fault: false, changed: true });
        assert_eq!(Look::of(0xffff, 0xffff), NOTHING, "control bits are no status");
    }

    #[test]
    fn something_put_in_is_switched_on_and_set_up_once_its_link_stands() {
        let mut s = Slot::new(caps(), false);
        assert_eq!(s.look(1000, NOTHING), Step::Wait);
        // QEMU reports the button together with the presence
        let first = Look { present: true, button: true, changed: true, ..NOTHING };
        assert_eq!(s.look(2000, first), Step::PowerOn);
        assert!(s.waits());
        assert_eq!(s.look(2050, Look { link: false, ..HERE }), Step::Wait);
        assert_eq!(s.look(2100, HERE), Step::Wait);
        assert_eq!(s.look(2100 + SETTLE_MS - 1, HERE), Step::Wait);
        assert_eq!(s.look(2100 + SETTLE_MS, HERE), Step::BringUp);
        s.settled(true);
        assert_eq!(s.look(9000, HERE), Step::Wait);
        assert!(!s.waits());
    }

    #[test]
    fn a_link_that_never_comes_ends_the_attempt() {
        let mut s = Slot::new(caps(), false);
        let dark = Look { link: false, ..HERE };
        assert_eq!(s.look(1, dark), Step::PowerOn);
        assert_eq!(s.look(LINK_MS, dark), Step::Wait);
        assert_eq!(s.look(LINK_MS + 1, dark), Step::GiveUp);
        assert_eq!(s.look(90_000, dark), Step::Wait, "no second attempt by itself");
        assert_eq!(s.look(90_001, Look { button: true, ..dark }), Step::PowerOn);
        // taken out and put in again: a new attempt
        let mut s = Slot { state: State::Failed, ..s };
        assert_eq!(s.look(5, NOTHING), Step::Wait);
        assert_eq!(s.look(6, dark), Step::PowerOn);
    }

    #[test]
    fn a_port_that_cannot_report_its_link_waits_a_second() {
        let mut s = Slot::new(Caps { link: false, ..caps() }, false);
        let l = Look { link: false, ..HERE };
        assert_eq!(s.look(1000, l), Step::PowerOn);
        assert_eq!(s.look(1999, l), Step::Wait);
        assert_eq!(s.look(2000, l), Step::Wait);
        assert_eq!(s.look(2100, l), Step::BringUp);
        s.settled(true);
        assert_eq!(s.look(3000, l), Step::Wait, "no link to miss");
    }

    #[test]
    fn the_button_gives_five_seconds_to_change_ones_mind() {
        let press = Look { button: true, ..HERE };
        let mut s = up();
        assert_eq!(s.look(10_000, press), Step::Announce);
        assert_eq!(s.look(14_999, HERE), Step::Wait);
        assert_eq!(s.look(15_000, HERE), Step::TakeOut);
        assert_eq!(s.state, State::Off);
        assert_eq!(s.look(16_000, HERE), Step::Wait, "still in the slot, off");
        assert_eq!(s.look(17_000, NOTHING), Step::Wait);
        assert_eq!(s.state, State::Empty);
        let mut s = up();
        s.look(10_000, press);
        assert_eq!(s.look(12_000, press), Step::Keep);
        assert_eq!(s.look(60_000, HERE), Step::Wait);
        // refused: a file system of the running system lies on it
        let mut s = up();
        s.look(10_000, press);
        s.look(15_000, HERE);
        s.refused();
        assert_eq!(s.look(16_000, HERE), Step::Wait);
        assert_eq!(s.look(17_000, press), Step::Announce);
    }

    #[test]
    fn pulled_without_a_word() {
        let mut s = up();
        assert_eq!(s.look(1000, NOTHING), Step::Lost);
        assert_eq!(s.state, State::Empty);
        // pulled while it was leaving or coming
        let mut s = Slot { state: State::Leaving { since: 1 }, ..up() };
        assert_eq!(s.look(50, NOTHING), Step::Lost);
        let mut s = Slot { state: State::Settling { since: 1, linked: 0 }, ..up() };
        assert_eq!(s.look(50, NOTHING), Step::Lost);
        assert_eq!(s.look(51, NOTHING), Step::Wait);
    }

    #[test]
    fn a_port_that_never_said_that_its_device_is_there_does_not_take_it_off() {
        for silent in [NOTHING, Look { link: true, ..NOTHING }, Look { changed: true, ..NOTHING }] {
            let mut s = Slot::new(caps(), true);
            for t in 0..100 {
                assert_eq!(s.look(1000 + 50 * t, silent), Step::Wait);
            }
            assert_eq!((s.state, s.waits()), (State::Up { gone: 0 }, false));
            // from the first time on its word counts
            assert_eq!(s.look(9000, HERE), Step::Wait);
            assert_eq!(s.look(9050, NOTHING), Step::Lost);
        }
    }

    #[test]
    fn a_link_that_blinks_is_no_farewell_but_a_changed_device_is() {
        let dark = Look { link: false, ..HERE };
        let mut s = up();
        assert_eq!(s.look(1000, dark), Step::Wait);
        assert!(s.waits());
        assert_eq!(s.look(1100, HERE), Step::Wait);
        assert_eq!(s.look(1200, dark), Step::Wait);
        assert_eq!(s.look(1200 + FLAP_MS, dark), Step::Lost);
        // away and back between two looks: the port remembers that something changed
        let mut s = up();
        assert_eq!(s.look(1000, Look { changed: true, ..HERE }), Step::Lost);
        assert_eq!(s.look(1001, HERE), Step::PowerOn);
    }

    #[test]
    fn a_power_fault_lets_go_and_does_not_try_again_by_itself() {
        let mut s = up();
        assert_eq!(s.look(1000, Look { fault: true, ..HERE }), Step::Lost);
        assert_eq!(s.look(2000, HERE), Step::Wait);
        assert_eq!(s.state, State::Failed);
    }

    #[test]
    fn whatever_the_port_reports_something_lost_is_never_set_up_twice() {
        // random looks: BringUp and Lost/TakeOut alternate
        let (mut x, mut s, mut set_up, mut now) = (0x1234_5678_9abc_u64, Slot::new(caps(), false), false, 0);
        for _ in 0..200_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            now += x >> 8 & 0xff;
            let l = Look {
                present: x & 7 != 0,
                link: x & 0x38 != 0,
                button: x & 0x3c0 == 0,
                fault: x & 0xfc00 == 0,
                changed: x & 0xf_0000 == 0,
            };
            match s.look(now, l) {
                Step::BringUp => {
                    assert!(!set_up);
                    set_up = x & 0x10_0000 != 0;
                    s.settled(set_up);
                }
                Step::TakeOut if x & 0x20_0000 != 0 => s.refused(),
                Step::TakeOut | Step::Lost => set_up = false,
                _ => {}
            }
            assert!(!set_up || matches!(s.state, State::Up { .. } | State::Leaving { .. }), "{s:?}");
        }
    }
}
