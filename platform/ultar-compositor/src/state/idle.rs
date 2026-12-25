//! A device nobody touches (`Request::ConfigureIdle`): the picture is dimmed
//! (`power.screen_dim_after`), the screens go dark (`power.screen_off_after`), the session is
//! locked (`privacy.lock.after`) – unless a window that can be seen says that it is being
//! watched (`Request::KeepAwake`, a film).
//!
//! The state only keeps time; the loop acts (`Server::sync_idle`). The first input on dark
//! screens lights them and is swallowed – a click nobody could see must not press anything.

use super::{ClientId, State, SurfaceKey};
use ultar_surface::proto::{ErrorCode, IdleTimes, SurfaceId};

/// Idle time and what follows from it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Idle {
    /// After how long without input something happens.
    pub times: IdleTimes,
    /// When input last came (the loop's clock, ms).
    pub last_input: u64,
    /// The screens are dark.
    pub dark: bool,
    /// Input came while they were dark: the loop lights them.
    pub wake: bool,
    /// The picture is dimmed.
    pub dim: bool,
    /// The lock was asked for since input last came.
    locked: bool,
    /// Surfaces that say they are being watched.
    watched: Vec<SurfaceKey>,
}

/// What the loop does now.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Due {
    /// Switch the screens on or off.
    pub power: Option<bool>,
    /// Dim the picture, or no longer.
    pub dim: Option<bool>,
    /// Lock the session.
    pub lock: bool,
}

impl Idle {
    /// Input came at `now`. `true`: it only wakes the screens and goes to no program.
    pub fn on_input(&mut self, now: u64) -> bool {
        (self.last_input, self.locked) = (now, false);
        if self.dark {
            self.wake = true;
        }
        self.dark || self.wake
    }

    /// New times; they count from now, and dark screens stay dark until input comes.
    pub fn configure(&mut self, times: IdleTimes, now: u64) {
        (self.times, self.last_input, self.locked) = (times, now, false);
    }

    /// When `seconds` without input are over (`None`: never).
    fn at(&self, seconds: u32) -> Option<u64> {
        (seconds > 0).then(|| self.last_input + u64::from(seconds) * 1000)
    }

    /// When the next thing is due (`None`: nothing more happens without input).
    pub fn deadline(&self) -> Option<u64> {
        let dim = self
            .at(self.times.dim_s)
            .filter(|_| !self.dim && !self.dark);
        let off = self.at(self.times.screen_off_s).filter(|_| !self.dark);
        let lock = self.at(self.times.lock_s).filter(|_| !self.locked);
        [dim, off, lock].into_iter().flatten().min()
    }

    /// What the loop does at `now`; `watching`: somebody looks at the screen without touching
    /// anything, which counts as input while it is lit.
    pub fn due(&mut self, now: u64, watching: bool) -> Due {
        let mut due = Due::default();
        if self.wake {
            (self.wake, self.dark, self.last_input) = (false, false, now);
            due.power = Some(true);
        }
        if watching && !self.dark {
            (self.last_input, self.locked) = (now, false);
        }
        let over = |at: Option<u64>| at.is_some_and(|at| at <= now);
        if !self.dark && over(self.at(self.times.screen_off_s)) {
            self.dark = true;
            due.power = Some(false);
        }
        if !self.locked && over(self.at(self.times.lock_s)) {
            self.locked = true;
            due.lock = true;
        }
        let dim = over(self.at(self.times.dim_s));
        if !self.dark && dim != self.dim {
            self.dim = dim;
            due.dim = Some(dim);
        }
        due
    }

    /// The surface `key` is gone.
    pub(super) fn forget(&mut self, key: SurfaceKey) {
        self.watched.retain(|k| *k != key);
    }
}

impl State {
    /// `KeepAwake`: only for a surface of the client itself; it needs no right – it holds only
    /// while the window can be seen, and only what the person sees already.
    pub(super) fn keep_awake(
        &mut self,
        client: ClientId,
        surface: SurfaceId,
        on: bool,
    ) -> Result<(), ErrorCode> {
        let key = SurfaceKey { client, surface };
        if self.surface(key).is_none() {
            return Err(ErrorCode::UnknownObject);
        }
        let idle = &mut self.session.manage.idle;
        idle.forget(key);
        if on {
            idle.watched.push(key);
        }
        Ok(())
    }

    /// A window that says it is being watched can be seen now.
    pub fn watching(&self) -> bool {
        let seen = |k: &SurfaceKey| {
            let window = self.window_index(*k);
            window.is_some_and(|i| self.windows[i].visible())
        };
        !self.locked() && self.session.manage.idle.watched.iter().any(seen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(screen_off_s: u32, dim_s: u32, lock_s: u32) -> IdleTimes {
        IdleTimes {
            screen_off_s,
            dim_s,
            lock_s,
        }
    }

    fn power(on: bool) -> Due {
        Due {
            power: Some(on),
            ..Due::default()
        }
    }

    #[test]
    fn dark_after_the_limit_and_the_first_input_only_wakes() {
        let mut idle = Idle::default();
        assert_eq!(
            (idle.deadline(), idle.due(1_000_000, false)),
            (None, Due::default())
        );
        idle.configure(times(300, 0, 0), 1000);
        assert_eq!(idle.deadline(), Some(301_000));
        assert!(
            !idle.on_input(100_000),
            "input on lit screens goes to programs"
        );
        assert_eq!(idle.due(399_999, false), Due::default());
        assert_eq!(idle.due(400_000, false), power(false));
        assert_eq!(
            (idle.deadline(), idle.due(900_000, false)),
            (None, Due::default())
        );
        // the key that wakes the screens is swallowed, and so is what comes before they are lit
        assert!(idle.on_input(900_500) && idle.on_input(900_501));
        assert_eq!(idle.due(900_600, false), power(true));
        assert!(!idle.on_input(900_700));
        assert_eq!(idle.deadline(), Some(1_200_700));
        // 0 switches it off
        idle.configure(times(0, 0, 0), 901_000);
        assert_eq!(
            (idle.deadline(), idle.due(9_000_000, false)),
            (None, Due::default())
        );
    }

    #[test]
    fn first_dim_then_locked_then_dark_each_once_and_input_starts_over() {
        let mut idle = Idle::default();
        idle.configure(times(300, 120, 200), 0);
        assert_eq!(idle.deadline(), Some(120_000));
        let dim = |on| Due {
            dim: Some(on),
            ..Due::default()
        };
        assert_eq!(idle.due(120_000, false), dim(true));
        assert_eq!(idle.due(150_000, false), Due::default(), "once");
        // a touched pointer ends the dimming and goes on to its program
        assert!(!idle.on_input(160_000));
        assert_eq!(idle.due(160_001, false), dim(false));
        assert_eq!(idle.due(280_000, false), dim(true));
        assert_eq!(idle.deadline(), Some(360_000));
        let locked = idle.due(360_000, false);
        assert!(locked.lock && locked.power.is_none());
        assert!(!idle.due(361_000, false).lock, "once");
        assert_eq!(idle.due(460_000, false), power(false));
        // woken: lit, no longer dim, and the lock is due again only after its time
        assert!(idle.on_input(500_000));
        let woken = idle.due(500_010, false);
        assert_eq!(
            (woken.power, woken.dim, woken.lock),
            (Some(true), Some(false), false)
        );
        assert_eq!(idle.deadline(), Some(620_010));
    }

    #[test]
    fn a_film_keeps_the_device_awake_and_its_end_starts_the_time() {
        let mut idle = Idle::default();
        idle.configure(times(300, 120, 300), 0);
        for t in 1..100 {
            assert_eq!(idle.due(t * 60_000, true), Due::default());
        }
        assert_eq!(idle.deadline(), Some(99 * 60_000 + 120_000));
        assert_eq!(idle.due(99 * 60_000 + 120_000, false).dim, Some(true));
        // on dark screens nobody watches anything
        assert_eq!(idle.due(99 * 60_000 + 300_000, false).power, Some(false));
        assert_eq!(idle.due(200 * 60_000, true), Due::default());
        assert!(idle.dark);
    }
}
