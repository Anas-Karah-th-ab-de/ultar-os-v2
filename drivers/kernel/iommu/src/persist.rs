//! When the DMA faults of a device that a process drives count as lasting (OFFEN-PLAN 7.27,
//! `kernel/ultar-kern/src/svcdev/pci/sturm.rs`). A driver that works makes none: its device reaches the
//! buffers it was given. One burst can be left over from a moment (a driver that ended, a device that
//! read ahead); faults that go on after a while mean that the device works on addresses it does not have
//! - a card that reports every frame as sent while none leaves it tells its driver nothing of that.

/// Faults closer together than this count as one burst.
pub const BURST_MS: u64 = 500;
/// A fault this long after the last one starts anew.
pub const FORGET_MS: u64 = 60_000;

/// The faults of one held device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Faults {
    /// Start of the burst (ms, 0: none) and the last fault seen.
    since: u64,
    last: u64,
}

impl Faults {
    /// None seen yet.
    pub const NONE: Faults = Faults { since: 0, last: 0 };

    /// One fault at `now` (ms since start). `true`: the device keeps faulting - faults more than
    /// [`BURST_MS`] after the first, with no gap of [`FORGET_MS`].
    pub fn fault(&mut self, now: u64) -> bool {
        let now = now.max(1);
        if self.since == 0 || now.saturating_sub(self.last) >= FORGET_MS {
            self.since = now;
        }
        self.last = now;
        now.saturating_sub(self.since) >= BURST_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_burst_is_not_lasting() {
        let mut f = Faults::default();
        for t in 0..BURST_MS {
            assert!(!f.fault(10_000 + t));
        }
        // and one more an hour later neither
        assert!(!f.fault(3_600_000));
        assert!(!f.fault(3_600_000 + BURST_MS - 1));
    }

    #[test]
    fn faults_that_go_on_are_lasting() {
        let mut f = Faults::default();
        assert!(!f.fault(5));
        assert!(f.fault(5 + BURST_MS));
        // a card that sends a frame every 20 s
        let mut f = Faults::default();
        assert!(!f.fault(1_000));
        assert!(f.fault(21_000));
    }

    #[test]
    fn a_fault_long_after_the_last_starts_anew() {
        let mut f = Faults::default();
        assert!(!f.fault(0));
        assert!(!f.fault(FORGET_MS + 1));
        assert!(f.fault(FORGET_MS + 1 + BURST_MS));
    }
}
