//! Invalidating the caches of a remapping unit, and what may happen to memory afterwards.
//!
//! A unit caches context entries (context cache) and translations (IOTLB). After a page leaves a
//! domain's table, the device may still reach it through a cached translation until the unit has
//! **confirmed** an invalidation: it clears the busy bit of the register (IVT, ICC) **and** reports
//! the granularity it carried the request out at (IAIG, CAIG). Granularity 00 means the unit
//! ignored the request (VT-d 11.4.7.1 and 11.4.8.1). Only a confirmed invalidation makes the
//! memory safe to hand to somebody else; anything else is [`Unconfirmed`], and the memory stays
//! away from the allocator ([`Quarantine`]) – fail-closed.
//!
//! Register layout (VT-d specification 11.4.7.1 context command, 11.4.8.1 IOTLB invalidate):
//!
//! | register | busy | request granularity | actual granularity | domain id |
//! |---|---|---|---|---|
//! | CCMD  | ICC bit 63 | CIRG 62:61 | CAIG 60:59 | DID 15:0 |
//! | IOTLB | IVT bit 63 | IIRG 61:60 | IAIG 58:57 | DID 47:32 (drain read 49, drain write 48) |

use alloc::vec::Vec;

/// Busy bit of both registers (ICC / IVT): set by software to start, cleared by the unit when done.
pub const BUSY: u64 = 1 << 63;

/// Why an invalidation does not count as done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unconfirmed {
    /// The unit did not clear the busy bit in time.
    Timeout,
    /// The unit cleared the busy bit with granularity 00: it ignored the request.
    Ignored,
}

/// The value written to the IOTLB invalidate register for a domain-selective invalidation
/// (IIRG = 10) of `did`, draining reads and/or writes first where the unit offers it (CAP.DRD /
/// CAP.DWD).
pub fn iotlb_domain(did: u16, drain_read: bool, drain_write: bool) -> u64 {
    BUSY | 2 << 60 | (drain_read as u64) << 49 | (drain_write as u64) << 48 | (did as u64) << 32
}

/// The value for a global IOTLB invalidation (IIRG = 01).
pub fn iotlb_global() -> u64 {
    BUSY | 1 << 60
}

/// The value written to CCMD for a domain-selective context-cache invalidation (CIRG = 10).
pub fn context_domain(did: u16) -> u64 {
    BUSY | 2 << 61 | did as u64
}

/// The value for a global context-cache invalidation (CIRG = 01).
pub fn context_global() -> u64 {
    BUSY | 1 << 61
}

/// What the IOTLB invalidate register says: `None` while the unit works on the request,
/// `Some(Ok)` when it is done, `Some(Err(Ignored))` when it finished without carrying it out.
pub fn iotlb_status(reg: u64) -> Option<Result<(), Unconfirmed>> {
    status(reg, 57)
}

/// What CCMD says, as [`iotlb_status`].
pub fn context_status(reg: u64) -> Option<Result<(), Unconfirmed>> {
    status(reg, 59)
}

fn status(reg: u64, granularity_at: u32) -> Option<Result<(), Unconfirmed>> {
    if reg & BUSY != 0 {
        return None;
    }
    Some(if (reg >> granularity_at) & 0b11 == 0 {
        Err(Unconfirmed::Ignored)
    } else {
        Ok(())
    })
}

/// Reads the register with `read` until `status` gives an answer, at most `tries` times, calling
/// `pause` between the reads. Running out of tries is [`Unconfirmed::Timeout`].
pub fn wait(
    tries: u32,
    mut read: impl FnMut() -> u64,
    status: fn(u64) -> Option<Result<(), Unconfirmed>>,
    mut pause: impl FnMut(),
) -> Result<(), Unconfirmed> {
    for _ in 0..tries {
        if let Some(done) = status(read()) {
            return done;
        }
        pause();
    }
    Err(Unconfirmed::Timeout)
}

/// One buffer held back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Held {
    /// Domain whose table the pages left.
    pub did: u16,
    /// Physical address of the first page.
    pub addr: u64,
    /// Number of 4 KiB pages.
    pub pages: u64,
}

/// Pages the quarantine may hold in all (16 MiB). Beyond it the kernel does not wait for a
/// confirmation any longer: it switches off the bus mastering of the device whose buffer went over
/// the limit – the device can then use no cached translation – and gives that domain's buffers
/// back. A unit that never confirms cannot eat the memory.
pub const HELD_LIMIT_PAGES: u64 = 4096;

/// Buffers that left a domain's table without a confirmed invalidation. A device may still reach
/// them through a cached translation, so they are never given back to the allocator – until a
/// later invalidation of **the same domain** is confirmed on every unit (it drops every cached
/// translation of that domain, these included). An invalidation of another domain releases
/// nothing.
#[derive(Clone, Debug, Default)]
pub struct Quarantine {
    held: Vec<Held>,
}

impl Quarantine {
    /// Nothing held.
    pub const fn new() -> Self {
        Quarantine { held: Vec::new() }
    }

    /// Holds `pages` pages at `addr` that left domain `did` without a confirmed invalidation.
    /// `true` when the quarantine now holds more than [`HELD_LIMIT_PAGES`]: the caller stops the
    /// device of `did` and releases the domain ([`Quarantine::release`]).
    pub fn hold(&mut self, did: u16, addr: u64, pages: u64) -> bool {
        self.held.push(Held { did, addr, pages });
        self.pages() > HELD_LIMIT_PAGES
    }

    /// After an invalidation of `did` was confirmed on every unit: the buffers of that domain
    /// (address, pages), which may go back to the allocator now. They leave the quarantine.
    pub fn release(&mut self, did: u16) -> Vec<(u64, u64)> {
        let mut out = Vec::new();
        self.held.retain(|h| {
            if h.did == did {
                out.push((h.addr, h.pages));
                false
            } else {
                true
            }
        });
        out
    }

    /// Whether a buffer of domain `did` is held (worth an invalidation to release it).
    pub fn holds(&self, did: u16) -> bool {
        self.held.iter().any(|h| h.did == did)
    }

    /// Number of buffers held.
    pub fn len(&self) -> usize {
        self.held.len()
    }

    /// Whether nothing is held.
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Number of pages held.
    pub fn pages(&self) -> u64 {
        self.held.iter().map(|h| h.pages).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_values_follow_the_register_layout() {
        // domain 7, drain both: IVT, IIRG=10, DR, DW, DID in 47:32
        assert_eq!(
            iotlb_domain(7, true, true),
            1 << 63 | 2 << 60 | 1 << 49 | 1 << 48 | 7 << 32
        );
        assert_eq!(iotlb_domain(0xffff, false, false) >> 32 & 0xffff, 0xffff);
        assert_eq!(iotlb_domain(3, false, false) & (1 << 49 | 1 << 48), 0);
        assert_eq!(iotlb_global(), 1 << 63 | 1 << 60);
        // CCMD: ICC, CIRG=10, DID in 15:0
        assert_eq!(context_domain(9), 1 << 63 | 2 << 61 | 9);
        assert_eq!(context_global(), 1 << 63 | 1 << 61);
    }

    #[test]
    fn busy_register_has_no_answer_yet() {
        assert_eq!(iotlb_status(iotlb_domain(2, true, true)), None);
        assert_eq!(context_status(context_domain(2)), None);
    }

    #[test]
    fn done_with_a_granularity_is_confirmed() {
        // the unit may carry a domain request out globally (IAIG 01) or as asked (10)
        for g in [1u64, 2, 3] {
            assert_eq!(iotlb_status(g << 57), Some(Ok(())));
            assert_eq!(context_status(g << 59), Some(Ok(())));
        }
    }

    #[test]
    fn done_without_granularity_was_ignored() {
        // busy bit clear, IAIG = 00 – but the request bits still read back
        assert_eq!(
            iotlb_status(2 << 60 | 5 << 32),
            Some(Err(Unconfirmed::Ignored))
        );
        assert_eq!(context_status(2 << 61 | 5), Some(Err(Unconfirmed::Ignored)));
        // the granularity field of the other register does not count
        assert_eq!(iotlb_status(1 << 59), Some(Err(Unconfirmed::Ignored)));
        assert_eq!(context_status(1 << 57), Some(Err(Unconfirmed::Ignored)));
    }

    #[test]
    fn wait_returns_as_soon_as_the_unit_answers() {
        let mut reads = [BUSY, BUSY, 2 << 57].into_iter();
        let mut pauses = 0;
        let r = wait(10, || reads.next().unwrap(), iotlb_status, || pauses += 1);
        assert_eq!(r, Ok(()));
        assert_eq!(pauses, 2);
    }

    #[test]
    fn wait_without_an_answer_is_a_timeout() {
        let mut reads = 0;
        let r = wait(
            1000,
            || {
                reads += 1;
                BUSY
            },
            iotlb_status,
            || {},
        );
        assert_eq!(r, Err(Unconfirmed::Timeout));
        assert_eq!(reads, 1000);
    }

    #[test]
    fn wait_reports_an_ignored_request() {
        let r = wait(5, || 0, context_status, || {});
        assert_eq!(r, Err(Unconfirmed::Ignored));
    }

    #[test]
    fn quarantine_releases_only_after_the_same_domain_is_confirmed() {
        let mut q = Quarantine::new();
        assert!(q.is_empty());
        q.hold(4, 0x10_0000, 2);
        q.hold(5, 0x20_0000, 1);
        q.hold(4, 0x30_0000, 3);
        assert_eq!((q.len(), q.pages()), (3, 6));
        assert!(q.holds(4) && q.holds(5) && !q.holds(6));
        // an invalidation of another domain gives nothing back
        assert!(q.release(6).is_empty());
        assert_eq!(q.len(), 3);
        // domain 4 confirmed: both of its buffers, in the order they were held
        assert_eq!(q.release(4), vec![(0x10_0000, 2), (0x30_0000, 3)]);
        assert_eq!((q.len(), q.pages()), (1, 1));
        assert!(!q.holds(4));
        // nothing twice
        assert!(q.release(4).is_empty());
        assert_eq!(q.release(5), vec![(0x20_0000, 1)]);
        assert!(q.is_empty());
    }

    /// The order `dma_free` follows: pages out of the table, invalidation, then – only if it was
    /// confirmed – the memory back; otherwise held, and released by the next confirmed
    /// invalidation of that domain.
    #[test]
    fn free_sequence_never_hands_out_unconfirmed_pages() {
        let mut q = Quarantine::new();
        let mut freed: Vec<(u64, u64)> = Vec::new();
        let mut free = |q: &mut Quarantine, did: u16, addr: u64, pages: u64, unit: u64| match wait(
            3,
            || unit,
            iotlb_status,
            || {},
        ) {
            Ok(()) => {
                freed.push((addr, pages));
                freed.extend(q.release(did));
            }
            Err(_) => {
                q.hold(did, addr, pages);
            }
        };
        free(&mut q, 2, 0x1000, 1, BUSY); // timeout
        free(&mut q, 2, 0x2000, 1, 0); // ignored
        free(&mut q, 3, 0x3000, 1, 1 << 57); // other domain confirmed: only its own buffer
        assert_eq!(q.len(), 2);
        free(&mut q, 2, 0x4000, 1, 2 << 57); // domain 2 confirmed: everything of it
        assert!(q.is_empty());
        assert_eq!(
            freed,
            vec![(0x3000, 1), (0x4000, 1), (0x1000, 1), (0x2000, 1)]
        );
    }

    #[test]
    fn the_quarantine_reports_when_it_goes_over_its_limit() {
        let mut q = Quarantine::new();
        let mut addr = 0x10_0000u64;
        // just at the limit: still held quietly
        for _ in 0..HELD_LIMIT_PAGES / 64 {
            assert!(!q.hold(3, addr, 64));
            addr += 64 << 12;
        }
        assert_eq!(q.pages(), HELD_LIMIT_PAGES);
        // one page more: over the limit
        assert!(q.hold(3, addr, 1));
        // the caller stops the device and releases the domain: nothing held afterwards
        assert_eq!(q.release(3).len() as u64, HELD_LIMIT_PAGES / 64 + 1);
        assert!(q.is_empty());
    }
}
