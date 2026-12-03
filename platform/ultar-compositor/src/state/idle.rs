//! Screens go dark without input (`power.screen_off_after`, `Request::ConfigureIdle`).
//!
//! The state only keeps time: when input last came and whether the screens are dark. The
//! loop switches the outputs (`Server::sync_idle`). The first input on dark screens lights
//! them and is swallowed – a click nobody could see must not press anything.

/// Idle time and what follows from it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Idle {
    /// Milliseconds without input after which the screens go dark (0: never).
    pub off_ms: u64,
    /// When input last came (the loop's clock, ms).
    pub last_input: u64,
    /// The screens are dark.
    pub dark: bool,
    /// Input came while they were dark: the loop lights them.
    pub wake: bool,
}

impl Idle {
    /// Input came at `now`. `true`: it only wakes the screens and goes to no program.
    pub fn on_input(&mut self, now: u64) -> bool {
        self.last_input = now;
        if self.dark {
            self.wake = true;
        }
        self.dark || self.wake
    }

    /// A new limit; the time counts from now, and dark screens stay dark until input comes.
    pub fn configure(&mut self, seconds: u32, now: u64) {
        self.off_ms = u64::from(seconds) * 1000;
        self.last_input = now;
    }

    /// When the screens are due to go dark (`None`: never, or they are).
    pub fn deadline(&self) -> Option<u64> {
        (self.off_ms > 0 && !self.dark).then(|| self.last_input + self.off_ms)
    }

    /// What the loop does at `now`: `Some(false)` switch the screens off, `Some(true)`
    /// switch them on, `None` nothing.
    pub fn due(&mut self, now: u64) -> Option<bool> {
        if self.wake {
            (self.wake, self.dark, self.last_input) = (false, false, now);
            return Some(true);
        }
        if self.deadline().is_some_and(|at| at <= now) {
            self.dark = true;
            return Some(false);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::Idle;

    #[test]
    fn dark_after_the_limit_and_the_first_input_only_wakes() {
        let mut idle = Idle::default();
        assert_eq!((idle.deadline(), idle.due(1_000_000)), (None, None));
        idle.configure(300, 1000);
        assert_eq!(idle.deadline(), Some(301_000));
        assert!(
            !idle.on_input(100_000),
            "input on lit screens goes to programs"
        );
        assert_eq!(idle.due(399_999), None);
        assert_eq!(idle.due(400_000), Some(false));
        assert_eq!((idle.deadline(), idle.due(900_000)), (None, None));
        // the key that wakes the screens is swallowed, and so is what comes before they are lit
        assert!(idle.on_input(900_500) && idle.on_input(900_501));
        assert_eq!(idle.due(900_600), Some(true));
        assert!(!idle.on_input(900_700));
        assert_eq!(idle.deadline(), Some(1_200_700));
        // 0 switches it off
        idle.configure(0, 901_000);
        assert_eq!((idle.deadline(), idle.due(9_000_000)), (None, None));
    }
}
