//! What the search for a film's subtitles may cost. The files are hostile input: an index can
//! name the same place a hundred thousand times, a few kilobytes unpack to gigabytes, and every
//! track may do it again. So all tracks of a film and of the files beside it draw on one sum,
//! and the search ends when it is spent; what was found until then counts.
//!
//! The work is counted, not measured with a clock: a slow or busy device finds the same subtitles
//! as a fast one.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// What the steps cost, in nanoseconds of a processor of 2 GHz (measured 25.12.2026): looking at an
/// element or a packet, and as many bytes as are read in one of them; beginning to unpack
/// something, and each byte that comes out.
const STEP: u64 = 100;
const READ: u64 = 4;
const BEGIN: u64 = 10_000;
const UNPACKED: u64 = 10;

/// The work that may still be done, and whether anybody waits for it. A clone draws on the same
/// sum.
#[derive(Debug, Clone)]
pub struct Effort(Arc<Sum>);

#[derive(Debug)]
struct Sum {
    left: AtomicU64,
    stopped: AtomicBool,
}

impl Default for Effort {
    /// For the search through a film and the files beside it: one of three hours with
    /// thirty-two tracks takes less than half of it.
    fn default() -> Effort {
        Effort::new(Duration::from_secs(10))
    }
}

impl Effort {
    /// As much work as is done in `time`.
    pub fn new(time: Duration) -> Effort {
        let left = u64::try_from(time.as_nanos()).unwrap_or(u64::MAX);
        Effort(Arc::new(Sum {
            left: AtomicU64::new(left),
            stopped: AtomicBool::new(false),
        }))
    }

    /// Nobody waits any more: the search ends, and its answer is empty.
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::Relaxed);
    }

    /// Nobody waits any more.
    pub(crate) fn is_stopped(&self) -> bool {
        self.0.stopped.load(Ordering::Relaxed)
    }

    /// The sum is used up.
    pub fn is_spent(&self) -> bool {
        self.0.left.load(Ordering::Relaxed) == 0
    }

    /// Pays for looking at something of `bytes` bytes; `false`: it is not to be done.
    pub(crate) fn read(&self, bytes: usize) -> bool {
        self.pay(STEP + bytes as u64 / READ)
    }

    /// Pays for what was unpacked, `bytes` bytes; `false`: it does not count any more.
    pub(crate) fn unpacked(&self, bytes: usize) -> bool {
        self.pay((bytes as u64).saturating_mul(UNPACKED) + BEGIN)
    }

    fn pay(&self, work: u64) -> bool {
        let less = |left: u64| Some(left.saturating_sub(work));
        let order = Ordering::Relaxed;
        let before = self.0.left.fetch_update(order, order, less);
        before.is_ok_and(|left| left >= work) && !self.is_stopped()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sum_is_spent_once_by_all_who_draw_on_it() {
        let effort = Effort::new(Duration::from_nanos(2 * STEP + 10 + BEGIN));
        let other = effort.clone();
        assert!(effort.read(10 * READ as usize) && other.read(0) && other.unpacked(0));
        assert!(effort.is_spent() && !other.read(0) && !other.is_stopped());
        let effort = Effort::new(Duration::from_nanos(BEGIN + 9 * UNPACKED));
        assert!(!effort.unpacked(10) && effort.is_spent(), "nothing is owed");
        assert!(!effort.read(0));
        assert!(!Effort::default().read(usize::MAX));
    }

    #[test]
    fn who_does_not_wait_gets_nothing_more() {
        let effort = Effort::default();
        assert!(effort.read(1 << 20));
        effort.clone().stop();
        assert!(!effort.read(0) && effort.is_stopped() && !effort.is_spent());
    }
}
