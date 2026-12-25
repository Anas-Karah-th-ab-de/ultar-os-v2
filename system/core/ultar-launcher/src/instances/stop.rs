//! The stop of an instance: it is asked to end, gets its time, and is ended by force after it.

use super::Instance;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::InstanceState;
use ultar_sys::cell::{send_signal, StopSignal};

/// A cell that brings a file back to the person when it was asked to end has this long, counted
/// from then on; no program holds the device up for longer. (The launcher gets a little more
/// itself: `stop_timeout_ms` in its service file.)
pub(crate) const SAVING: Duration = Duration::from_secs(60);
/// How soon it is looked at again.
const LOOK: Duration = Duration::from_millis(250);

/// How far a stop is.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Leave {
    /// Somebody asked for it.
    pub(crate) requested: bool,
    /// Steps taken: 0 `SIGTERM`, 1 end the cell, 2 hard end, 3 given up.
    pub(crate) step: u8,
    /// Until then a cell that saves is waited for.
    at_most: Option<Instant>,
}

impl Instance {
    /// Asks the instance to end (`hard`: the whole cell at once). Only
    /// stage 1 is signalled; it passes the request on.
    pub(crate) fn stop(&mut self, hard: bool, grace: Duration, now: Instant) -> bool {
        match self.state {
            InstanceState::Starting | InstanceState::Running | InstanceState::Stopping => {
                // a held cell takes no signal: it goes on first
                self.nap.rouse(now);
                self.leave.requested = true;
                if self.helper != 0 {
                    let signal = if hard {
                        StopSignal::KillRequest
                    } else {
                        StopSignal::Terminate
                    };
                    let _ = send_signal(self.helper, signal);
                }
                if hard {
                    self.leave.step = self.leave.step.max(1);
                }
                if self.state != InstanceState::Stopping {
                    self.leave.at_most = Some(now + SAVING);
                }
                if self.state != InstanceState::Stopping || hard {
                    self.deadline = Some(now + grace);
                }
                self.state = InstanceState::Stopping;
                true
            }
            InstanceState::Backoff => {
                self.state = InstanceState::Stopped;
                self.deadline = None;
                false
            }
            _ => false,
        }
    }

    /// Whether it was asked to end and nothing more was done yet.
    pub(crate) fn is_waited_for(&self) -> bool {
        self.state == InstanceState::Stopping && self.leave.step == 0
    }

    /// The time of the stop is over. While the cell still `saves` into a file of the person it
    /// gets a moment more, up to [`SAVING`].
    pub(crate) fn waits(&mut self, now: Instant, saves: impl Fn() -> bool) -> bool {
        let may = self.is_waited_for() && self.leave.at_most.is_some_and(|most| now < most);
        let more = may && saves();
        if more {
            self.deadline = Some(now + LOOK);
        }
        more
    }

    /// Whether the launcher waits for it before it ends itself: not for one that even the hard
    /// end did not end (it hangs in the kernel) – the device goes off without it.
    pub(crate) fn holds_up(&self) -> bool {
        self.state.is_active() && self.leave.step < 3
    }

    /// The next step of a stop whose deadline passed: end the cell, then
    /// end stage 1, then give it up. At the hard end it returns the role's
    /// memory group, which the caller empties once it let go of the launcher's
    /// lock ([`crate::cleanup::end_group`] waits; review R2-3).
    pub(crate) fn escalate(&mut self, grace: Duration, now: Instant) -> Option<PathBuf> {
        self.nap.rouse(now);
        self.leave.step = self.leave.step.saturating_add(1);
        self.deadline = (self.leave.step < 3).then_some(now + grace);
        let signal = match self.leave.step {
            1 => StopSignal::KillRequest,
            2 => StopSignal::Kill,
            _ => return None,
        };
        if self.helper != 0 {
            let _ = send_signal(self.helper, signal);
        }
        self.group.clone().filter(|_| self.leave.step == 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRACE: Duration = Duration::from_secs(3);

    fn asked_to_end(hard: bool) -> (Instance, Instant) {
        let (mut cell, now) = (Instance::new(1, None), Instant::now());
        cell.state = InstanceState::Running;
        assert!(cell.stop(hard, GRACE, now));
        (cell, now)
    }

    #[test]
    fn a_cell_that_saves_gets_more_time_but_never_more_than_a_minute() {
        let (mut cell, now) = asked_to_end(false);
        let over = now + GRACE;
        assert!(!cell.waits(over, || false), "it saves nothing");
        assert!(cell.waits(over, || true));
        assert_eq!(cell.deadline, Some(over + LOOK));
        // asked once more it does not get a second minute
        let last = now + SAVING - LOOK;
        cell.stop(false, GRACE, last);
        assert!(cell.waits(last, || true));
        assert!(!cell.waits(now + SAVING, || true));
        // and once the cell is being ended nothing counts any more
        assert_eq!(cell.escalate(GRACE, now + GRACE), None);
        assert!(!cell.is_waited_for() && !cell.waits(over, || true));
    }

    #[test]
    fn a_cell_that_nothing_ends_does_not_hold_the_launcher_up() {
        let (mut cell, now) = asked_to_end(false);
        cell.group = Some(PathBuf::from("/group"));
        let steps = [(1, false), (2, true), (3, false)];
        for (step, hard_end) in steps {
            assert!(cell.holds_up());
            let group = cell.escalate(GRACE, now + step * GRACE);
            assert_eq!(group.is_some(), hard_end, "step {step}");
            let next = (step < 3).then(|| now + (step + 1) * GRACE);
            assert_eq!(cell.deadline, next);
        }
        assert!(!cell.holds_up() && cell.state.is_active());
    }

    #[test]
    fn a_cell_that_is_to_go_at_once_is_not_waited_for() {
        let (mut cell, now) = asked_to_end(true);
        assert!(!cell.waits(now + GRACE, || true));
    }

    #[test]
    fn who_waits_for_the_launcher_waits_longer_than_the_launcher_does() {
        use ultar_bus::messages::{launcher::PERSON_CALL_SECONDS, session::SESSION_CALL_SECONDS};
        let shipped = |file: &str, key: &str| {
            let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../rootfs/etc/ultar");
            let text = std::fs::read_to_string(format!("{root}/{file}")).unwrap();
            let ms = text.parse::<toml::Table>().unwrap()[key].as_integer();
            Duration::from_millis(ms.unwrap().try_into().unwrap())
        };
        let steps = SAVING + 2 * shipped("launcher.toml", "stop_grace_ms");
        assert!(shipped("services/launcher.toml", "stop_timeout_ms") > steps);
        assert!(Duration::from_secs(PERSON_CALL_SECONDS) > steps);
        const { assert!(SESSION_CALL_SECONDS > PERSON_CALL_SECONDS) };
    }
}
