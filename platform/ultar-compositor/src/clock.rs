//! Time source of the loop and measured composition times.

use std::time::{Duration, Instant};

/// Milliseconds since some fixed point.
pub trait Clock {
    /// Now.
    fn now_ms(&self) -> u64;
}

/// The monotonic clock of the process.
#[derive(Debug)]
pub struct MonotonicClock(Instant);

impl Default for MonotonicClock {
    fn default() -> Self {
        MonotonicClock(Instant::now())
    }
}

impl Clock for MonotonicClock {
    fn now_ms(&self) -> u64 {
        self.0.elapsed().as_millis() as u64
    }
}

/// Measured composition times.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Frames composed.
    pub frames: u64,
    /// Longest composition in microseconds.
    pub max_compose_us: u64,
    /// Sum of composition times in microseconds.
    pub total_compose_us: u64,
    /// From a key press to the next picture on the screen.
    pub input: InputLatency,
}

/// A press nothing on the screen answered within this time is not measured: the next picture
/// has another cause.
const UNANSWERED: Duration = Duration::from_secs(1);

/// Input to picture (OFFEN-PLAN 4.16): the time from the moment the loop read a key press until
/// the first picture with a change was handed to the display – the client's drawing and the
/// pacing to the display included; the way from the device to the loop and the panel's own
/// delay are not in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputLatency {
    pending: Option<Instant>,
    /// Presses that were followed by a picture.
    pub count: u64,
    /// The last one in microseconds.
    pub last_us: u64,
    /// The longest in microseconds.
    pub max_us: u64,
    /// The sum in microseconds.
    pub total_us: u64,
}

impl InputLatency {
    /// A key was pressed at `now`; one that waits already keeps its earlier time.
    pub fn pressed(&mut self, now: Instant) {
        let waits = self
            .pending
            .is_some_and(|at| now.saturating_duration_since(at) <= UNANSWERED);
        if !waits {
            self.pending = Some(now);
        }
    }

    /// A changed picture is on the display at `now`.
    pub fn shown(&mut self, now: Instant) {
        let Some(at) = self.pending.take() else {
            return;
        };
        let took = now.saturating_duration_since(at);
        if took > UNANSWERED {
            return;
        }
        self.last_us = took.as_micros() as u64;
        self.count += 1;
        self.max_us = self.max_us.max(self.last_us);
        self.total_us += self.last_us;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_is_measured_to_the_next_picture_and_only_once() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut l = InputLatency::default();
        l.shown(at(0));
        assert_eq!(l.count, 0, "a picture without a press");
        l.pressed(at(10));
        l.pressed(at(14));
        l.shown(at(22));
        l.shown(at(30));
        assert_eq!((l.count, l.last_us, l.max_us), (1, 12_000, 12_000));
        // nothing answered this press: the picture two seconds later is another's
        l.pressed(at(100));
        l.shown(at(2100));
        assert_eq!(l.count, 1);
        // and a press after such a one starts anew
        l.pressed(at(3000));
        l.pressed(at(5000));
        l.shown(at(5005));
        assert_eq!((l.count, l.last_us, l.total_us), (2, 5_000, 17_000));
    }
}
