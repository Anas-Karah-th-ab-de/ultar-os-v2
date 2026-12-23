//! When a driver process counts as hung (`kernel/ultar-kern/src/svcdev/pci/haenger.rs`): something
//! waits for it (an interrupt of its device, a request of a bridge) and it made no call on its device
//! handle for the whole limit. A driver that is busy, enumerates or loads firmware makes such calls; one
//! that nothing waits for may sleep as long as it likes.

/// The watch over one handle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Watch {
    /// When a look first saw something waiting that the process has not fetched since (0: nothing).
    pub since: u64,
}

impl Watch {
    /// One look at `now` (ms): `waiting` - something waits for the process; `sign` - when it last
    /// made a call on its handle. `true`: it hangs (`limit` ms without a sign while something waited).
    pub fn look(&mut self, now: u64, waiting: bool, sign: u64, limit: u64) -> bool {
        if !waiting {
            self.since = 0;
            return false;
        }
        if self.since == 0 {
            self.since = now.max(1);
        }
        now.saturating_sub(self.since.max(sign)) >= limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hung_only_when_something_waits_and_no_call_comes() {
        let mut w = Watch::default();
        // asleep for an hour with nothing to do
        assert!(!w.look(3_600_000, false, 0, 30_000));
        // something waits now: the limit runs from here, not from the last call long ago
        assert!(!w.look(3_600_500, true, 10, 30_000));
        assert!(!w.look(3_630_499, true, 10, 30_000));
        assert!(w.look(3_630_500, true, 10, 30_000));
    }

    #[test]
    fn a_call_on_the_handle_starts_the_limit_again() {
        let mut w = Watch::default();
        assert!(!w.look(1_000, true, 0, 30_000));
        assert!(!w.look(31_500, true, 20_000, 30_000));
        assert!(w.look(50_000, true, 20_000, 30_000));
        // fetched: the watch starts from nothing the next time
        assert!(!w.look(50_500, false, 50_400, 30_000));
        assert_eq!(w, Watch::default());
        assert!(!w.look(90_000, true, 50_400, 30_000));
    }
}
