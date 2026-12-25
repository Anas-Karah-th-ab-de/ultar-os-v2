//! Counters for the operator: how the server answered since its start and in the last five
//! minutes. No client, account, number or path is kept – only how many of which kind.

use crate::clock::Clock;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard};

/// Minutes that count as "lately".
const MINUTES: usize = 5;
const MINUTE_MS: u64 = 60_000;

/// Answers by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    /// All answers.
    pub answers: u64,
    /// Requests the server could not carry out (5xx).
    pub failed: u64,
    /// Requests over a limit (429).
    pub limited: u64,
    /// Requests that were not complete in time (408).
    pub timeouts: u64,
    /// Bytes of files that were sent.
    pub bytes: u64,
}

impl Tally {
    fn count(&mut self, status: StatusCode) {
        self.answers += 1;
        self.failed += u64::from(status.is_server_error());
        self.limited += u64::from(status == StatusCode::TOO_MANY_REQUESTS);
        self.timeouts += u64::from(status == StatusCode::REQUEST_TIMEOUT);
    }

    fn add(&mut self, other: &Tally) {
        self.answers += other.answers;
        self.failed += other.failed;
        self.limited += other.limited;
        self.timeouts += other.timeouts;
        self.bytes += other.bytes;
    }
}

#[derive(Default)]
struct Inner {
    total: Tally,
    /// The minute (since the clock's origin) and what happened in it.
    lately: [(u64, Tally); MINUTES],
}

/// The counters of the process.
pub struct Counters {
    clock: Arc<dyn Clock>,
    start_ms: u64,
    inner: Mutex<Inner>,
}

impl Counters {
    /// Counters that start now.
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            start_ms: clock.now_millis(),
            clock,
            inner: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn change(&self, how: impl Fn(&mut Tally)) {
        let minute = self.clock.now_millis() / MINUTE_MS;
        let mut inner = self.lock();
        how(&mut inner.total);
        let slot = &mut inner.lately[(minute % MINUTES as u64) as usize];
        if slot.0 != minute {
            *slot = (minute, Tally::default());
        }
        how(&mut slot.1);
    }

    /// One answer went out with `status`.
    pub fn answered(&self, status: StatusCode) {
        self.change(|t| t.count(status));
    }

    /// `bytes` of a file went out.
    pub fn sent(&self, bytes: u64) {
        self.change(|t| t.bytes += bytes);
    }

    /// Seconds since the start.
    pub fn uptime_secs(&self) -> u64 {
        self.clock.now_millis().saturating_sub(self.start_ms) / 1000
    }

    /// Everything since the start, and the last five minutes.
    pub fn read(&self) -> (Tally, Tally) {
        let minute = self.clock.now_millis() / MINUTE_MS;
        let inner = self.lock();
        let mut lately = Tally::default();
        for (at, tally) in &inner.lately {
            if minute.saturating_sub(*at) < MINUTES as u64 {
                lately.add(tally);
            }
        }
        (inner.total, lately)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::ManualClock;

    #[test]
    fn answers_are_counted_by_kind_and_forgotten_after_five_minutes() {
        let clock = Arc::new(ManualClock::new(30_000));
        let counters = Counters::new(clock.clone());
        for status in [200, 304, 404, 408, 429, 429, 500, 503] {
            counters.answered(StatusCode::from_u16(status).unwrap());
        }
        counters.sent(70);
        let first = Tally {
            answers: 8,
            failed: 2,
            limited: 2,
            timeouts: 1,
            bytes: 70,
        };
        assert_eq!(counters.read(), (first, first));
        clock.advance_millis(4 * MINUTE_MS);
        counters.answered(StatusCode::OK);
        let (total, lately) = counters.read();
        assert_eq!((total.answers, lately.answers), (9, 9));
        clock.advance_millis(MINUTE_MS);
        let (total, lately) = counters.read();
        assert_eq!((total.answers, total.failed), (9, 2));
        assert_eq!((lately.answers, lately.failed), (1, 0));
        clock.advance_millis(5 * MINUTE_MS);
        assert_eq!(counters.read().1, Tally::default());
        assert_eq!(counters.uptime_secs(), 600);
    }
}
