//! Time as the service sees it: injected, so every deadline is testable.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A monotonic clock.
pub trait Clock: Send + Sync {
    /// Time since an arbitrary fixed start; never goes backwards.
    fn now(&self) -> Duration;

    /// How long a real thread may block before `deadline` is reached.
    ///
    /// `None` means "this clock does not advance by itself": the owner of a
    /// manual clock wakes the service explicitly after moving the time.
    fn real_wait(&self, deadline: Duration) -> Option<Duration>;
}

/// The machine's monotonic clock.
#[derive(Debug, Clone)]
pub struct SystemClock {
    start: Instant,
}

impl SystemClock {
    /// A clock that starts counting now.
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }

    fn real_wait(&self, deadline: Duration) -> Option<Duration> {
        Some(deadline.saturating_sub(self.now()))
    }
}

/// A clock that only moves when told to (tests, simulations).
#[derive(Debug, Clone, Default)]
pub struct ManualClock {
    now: Arc<Mutex<Duration>>,
}

impl ManualClock {
    /// A clock standing at zero.
    pub fn new() -> Self {
        Self::default()
    }

    /// Moves the time forward.
    pub fn advance(&self, by: Duration) {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        *now = now.saturating_add(by);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Duration {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn real_wait(&self, _deadline: Duration) -> Option<Duration> {
        None
    }
}

/// The time of the calendar (seconds since 1970, UTC): what the theme `auto` asks for the
/// time of day. Injected like [`Clock`], so the day and the night are testable.
pub trait WallClock: Send + Sync {
    /// Seconds since 1970-01-01 00:00 UTC.
    fn unix(&self) -> i64;
}

/// The machine's calendar time.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemWallClock;

impl WallClock for SystemWallClock {
    fn unix(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
    }
}

/// A calendar time that only moves when told to (tests).
#[derive(Debug, Clone, Default)]
pub struct ManualWallClock {
    unix: Arc<Mutex<i64>>,
}

impl ManualWallClock {
    /// A calendar time standing at `unix`.
    pub fn at(unix: i64) -> Self {
        Self {
            unix: Arc::new(Mutex::new(unix)),
        }
    }

    /// Sets the time.
    pub fn set(&self, unix: i64) {
        *self.unix.lock().unwrap_or_else(PoisonError::into_inner) = unix;
    }
}

impl WallClock for ManualWallClock {
    fn unix(&self) -> i64 {
        *self.unix.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_clock_moves_only_on_request() {
        let clock = ManualClock::new();
        let other = clock.clone();
        assert_eq!(clock.now(), Duration::ZERO);
        other.advance(Duration::from_secs(3));
        assert_eq!(clock.now(), Duration::from_secs(3));
        assert_eq!(clock.real_wait(Duration::from_secs(9)), None);
        clock.advance(Duration::MAX);
        assert_eq!(clock.now(), Duration::MAX);
    }

    #[test]
    fn wall_clocks_tell_the_calendar_time() {
        let manual = ManualWallClock::at(100);
        manual.clone().set(200);
        assert_eq!(manual.unix(), 200);
        assert!(SystemWallClock.unix() > 1_700_000_000);
    }

    #[test]
    fn system_clock_is_monotonic_and_bounded() {
        let clock = SystemClock::default();
        let first = clock.now();
        assert!(clock.now() >= first);
        assert_eq!(clock.real_wait(Duration::ZERO), Some(Duration::ZERO));
        let wait = clock.real_wait(first + Duration::from_secs(60));
        assert!(wait.is_some_and(|wait| wait <= Duration::from_secs(60)));
    }
}
