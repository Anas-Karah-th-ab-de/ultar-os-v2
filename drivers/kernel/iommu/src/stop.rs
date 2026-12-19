//! Devices whose DMA the kernel stopped (bus mastering off), why, and what a device handle's
//! teardown may do afterwards (`kernel/ultar-kern/src/iommu/dma.rs`, `svcdev/pci.rs`).
//!
//! A stop has a reason. Only a **fault storm** ([`Why::Storm`]: the device wrote or read outside its
//! domain many times) can be lifted, and only by a reset that the kernel saw complete: the device
//! came back after a function-level or power-management reset and nothing of its domain is held in
//! the quarantine. An **unconfirmed invalidation** ([`Why::Unconfirmed`]: a remapping unit did not
//! confirm that the device lost a translation) and a **hung** device ([`Why::Hung`]: transactions
//! still pending, or not back after its reset) stay stopped until the next start of the machine –
//! nobody can say what the device still reaches.
//!
//! While a device is stopped its driver process gets `EIO` for everything that would let the
//! device work again (bus mastering, DMA buffers, interrupts, the wait), and a new binding of a
//! device that cannot be lifted is refused.

use alloc::vec::Vec;

/// Why the kernel stopped a device's DMA. Ordered by weight: a heavier reason replaces a lighter one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Why {
    /// Too many DMA faults within the window ([`crate::fault::STORM`]).
    Storm,
    /// An invalidation that took memory away from the device was not confirmed.
    Unconfirmed,
    /// The device did not go quiet (transactions pending) or did not come back after its reset.
    Hung,
}

impl Why {
    /// A short text for the kernel log and `/proc/ultar/iommu`.
    pub fn text(self) -> &'static str {
        match self {
            Why::Storm => "fehlersturm",
            Why::Unconfirmed => "invalidierung unbestaetigt",
            Why::Hung => "geraet haengt",
        }
    }

    /// Whether a completed reset of the device may lift the stop.
    pub fn liftable(self) -> bool {
        self == Why::Storm
    }
}

/// The stopped devices (key: the device, e.g. its requester id).
pub struct Stopped<K> {
    items: Vec<(K, Why)>,
}

impl<K: Copy + PartialEq> Default for Stopped<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Copy + PartialEq> Stopped<K> {
    /// No device stopped.
    pub const fn new() -> Self {
        Stopped { items: Vec::new() }
    }

    /// Notes `k` as stopped for `why`; a reason it already has that weighs more stays.
    pub fn stop(&mut self, k: K, why: Why) {
        match self.items.iter_mut().find(|(x, _)| *x == k) {
            Some((_, w)) => *w = (*w).max(why),
            None => self.items.push((k, why)),
        }
    }

    /// Why `k` is stopped, if it is.
    pub fn why(&self, k: K) -> Option<Why> {
        self.items.iter().find(|(x, _)| *x == k).map(|(_, w)| *w)
    }

    /// After a reset of `k` the kernel saw complete (`reset_done`) and with `domain_clean` (nothing
    /// of its domain held): lifts a stop that may be lifted. Returns the reason that stays.
    pub fn lift_after_reset(&mut self, k: K, reset_done: bool, domain_clean: bool) -> Option<Why> {
        let why = self.why(k)?;
        if why.liftable() && reset_done && domain_clean {
            self.items.retain(|(x, _)| *x != k);
            return None;
        }
        Some(why)
    }

    /// Every stopped device with its reason.
    pub fn iter(&self) -> impl Iterator<Item = &(K, Why)> {
        self.items.iter()
    }

    /// Whether no device is stopped.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// How a device handle's teardown reset the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reset {
    /// The function has neither FLR nor a power-management reset.
    None,
    /// PCIe function-level reset.
    Flr,
    /// D3hot and back to D0 on a function that does not keep its state (`No_Soft_Reset` = 0).
    Pm,
}

/// What a teardown saw of the device, in order: transactions pending after bus mastering went off
/// and the wait, the reset done, the device back (configuration space answers) after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen {
    /// The PCIe "transactions pending" bit was still set after the wait.
    pub pending: bool,
    /// The reset that was done.
    pub reset: Reset,
    /// The configuration space answers (vendor id is not all ones) after the reset.
    pub back: bool,
}

/// What the teardown does with the device's DMA buffers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Buffers {
    /// Out of the domain and back to the allocator (the invalidation's own fail-closed rules apply).
    Free,
    /// Kept in the domain and never given to anyone else: the device may still reach them.
    Keep,
}

/// The teardown's decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decision {
    /// What happens to the buffers.
    pub buffers: Buffers,
    /// The device is stopped for this reason (none: it may be bound again).
    pub stop: Option<Why>,
    /// A reset was done and the device came back: a storm stop may be lifted.
    pub reset_done: bool,
}

/// Decides a teardown (fail-closed): a device that is still busy and was not reset, or that did
/// not come back after its reset, keeps its buffers and is stopped as hung.
pub fn decide(s: Seen) -> Decision {
    let reset = s.reset != Reset::None;
    let hung = if reset { !s.back } else { s.pending };
    if hung {
        return Decision { buffers: Buffers::Keep, stop: Some(Why::Hung), reset_done: false };
    }
    Decision { buffers: Buffers::Free, stop: None, reset_done: reset }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heavier_reason_stays() {
        let mut s = Stopped::new();
        s.stop(1u16, Why::Unconfirmed);
        s.stop(1, Why::Storm);
        assert_eq!(s.why(1), Some(Why::Unconfirmed));
        s.stop(1, Why::Hung);
        assert_eq!(s.why(1), Some(Why::Hung));
        assert_eq!(s.why(2), None);
    }

    #[test]
    fn only_a_storm_is_lifted_and_only_after_a_clean_reset() {
        let mut s = Stopped::new();
        s.stop(1u16, Why::Storm);
        assert_eq!(s.lift_after_reset(1, false, true), Some(Why::Storm));
        assert_eq!(s.lift_after_reset(1, true, false), Some(Why::Storm));
        assert_eq!(s.lift_after_reset(1, true, true), None);
        assert!(s.is_empty());
        s.stop(2, Why::Unconfirmed);
        assert_eq!(s.lift_after_reset(2, true, true), Some(Why::Unconfirmed));
        s.stop(3, Why::Hung);
        assert_eq!(s.lift_after_reset(3, true, true), Some(Why::Hung));
        assert_eq!(s.lift_after_reset(4, true, true), None);
    }

    #[test]
    fn a_quiet_device_without_reset_frees_its_buffers() {
        let d = decide(Seen { pending: false, reset: Reset::None, back: true });
        assert_eq!(d, Decision { buffers: Buffers::Free, stop: None, reset_done: false });
    }

    #[test]
    fn a_busy_device_without_reset_is_hung() {
        let d = decide(Seen { pending: true, reset: Reset::None, back: true });
        assert_eq!(d, Decision { buffers: Buffers::Keep, stop: Some(Why::Hung), reset_done: false });
    }

    #[test]
    fn a_reset_ends_pending_transactions_when_the_device_comes_back() {
        for reset in [Reset::Flr, Reset::Pm] {
            let d = decide(Seen { pending: true, reset, back: true });
            assert_eq!(d, Decision { buffers: Buffers::Free, stop: None, reset_done: true });
        }
    }

    #[test]
    fn a_device_that_does_not_come_back_is_hung() {
        let d = decide(Seen { pending: false, reset: Reset::Flr, back: false });
        assert_eq!(d, Decision { buffers: Buffers::Keep, stop: Some(Why::Hung), reset_done: false });
    }
}
