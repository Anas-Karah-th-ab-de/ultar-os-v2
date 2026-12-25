//! How long an answer of the model may take: the time for thinking runs from when the model is
//! loaded and has read what it is asked; loading and reading have their own limit together
//! (OFFEN-PLAN 11.24 a).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::llm::{Trouble, LOAD_TIME};

/// How often a waiting answer looks whether its caller stopped it.
const LOOK_AROUND: Duration = Duration::from_millis(200);
/// How often a waiting answer asks whether the model is still loading.
const LOOK_LOADING: Duration = Duration::from_millis(500);

/// How long an answer may take, and whether its caller stopped it meanwhile.
#[derive(Clone, Debug)]
pub struct Until {
    /// The time for thinking.
    wait: Duration,
    end: Instant,
    /// The end however long the model loads and reads.
    last: Instant,
    stop: Arc<AtomicBool>,
}

impl Until {
    /// At most `wait` from now; `stop` ends it earlier.
    pub fn new(wait: Duration, stop: &Arc<AtomicBool>) -> Self {
        let end = Instant::now() + wait;
        Self {
            wait,
            end,
            last: end + LOAD_TIME,
            stop: Arc::clone(stop),
        }
    }

    /// The model may load and read for `load` at most instead of [`LOAD_TIME`].
    pub fn loading_at_most(mut self, load: Duration) -> Self {
        self.last = self.end + load;
        self
    }

    /// How often it is asked whether the model is still loading.
    pub(crate) fn look_every(&self) -> Duration {
        LOOK_LOADING.min(self.wait / 2)
    }

    /// The model still loads, or reads what it is asked: the time for thinking has not begun.
    pub(crate) fn not_thinking_yet(&mut self) {
        self.end = (Instant::now() + self.wait).min(self.last).max(self.end);
    }

    /// At most `wait` from now.
    pub fn within(wait: Duration) -> Self {
        Self::new(wait, &Arc::default())
    }

    /// The time for the next read (`Err`: it is over).
    pub(crate) fn next(&self) -> Result<Duration, Trouble> {
        if self.stop.load(Ordering::SeqCst) {
            return Err(Trouble::Stopped);
        }
        let left = self.end.checked_duration_since(Instant::now());
        match left.filter(|d| !d.is_zero()) {
            Some(left) => Ok(left.min(LOOK_AROUND)),
            None => Err(Trouble::Slow),
        }
    }
}
