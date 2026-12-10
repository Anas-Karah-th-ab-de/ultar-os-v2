//! Queued invalidation (VT-d specification, 6.5.2): the unit reads invalidation requests from a
//! ring of 128-bit descriptors in memory instead of from the CCMD/IOTLB registers.
//!
//! Units of **version 6 and later** have no register-based invalidation (6.5: "Register-based
//! invalidation is not supported by implementations reporting a major version of 6 or higher") –
//! the Beelink's units report 7.0, which is why their CCMD never confirmed (OFFEN-PLAN 7.19).
//! Queued invalidation is also the only way to invalidate the interrupt entry cache, which
//! interrupt remapping needs.
//!
//! How the kernel uses it: one 4 KiB page per unit holds [`ENTRIES`] descriptors (IQA.QS = 0,
//! IQA.DW = 0). Every batch of requests ends with an **invalidation wait** descriptor whose
//! status write (SW) stores a fresh number at a status address; the batch counts as confirmed
//! once that number is there – the unit completes descriptors in order, so every request before
//! the wait is done. A queue error (FSTS.IQE/ITE/ICE) or no status write in time is
//! [`crate::inval::Unconfirmed`], with the same fail-closed consequences as before.
//!
//! Descriptor layouts (VT-d 6.5.2.1 to 6.5.2.8; bits of the low quadword unless said otherwise):
//!
//! | descriptor | type 3:0 | granularity | other |
//! |---|---|---|---|
//! | context-cache | 1 | G 5:4 (01 global, 10 domain) | DID 31:16 |
//! | IOTLB | 2 | G 5:4 (01 global, 10 domain) | DW 6, DR 7, DID 31:16 |
//! | interrupt entry cache | 4 | G 4 (0 global, 1 index) | IM 31:27, IIDX 47:32 |
//! | invalidation wait | 5 | – | SW 5, status data 63:32; high: status address 63:2 |

use crate::inval::Unconfirmed;

/// Descriptors in the queue page (4 KiB / 16 bytes).
pub const ENTRIES: usize = 256;

/// Invalidation Queue Head register (offset from the unit's base).
pub const IQH: u64 = 0x80;
/// Invalidation Queue Tail register.
pub const IQT: u64 = 0x88;
/// Invalidation Queue Address register.
pub const IQA: u64 = 0x90;
/// Invalidation Completion Status register.
pub const ICS: u64 = 0x9c;

/// GCMD/GSTS bit: queued invalidation enable / status.
pub const QIE: u32 = 1 << 26;

/// FSTS bits of the queue: invalidation queue error (4), completion error (5), time-out error (6).
pub const FSTS_QUEUE_ERRORS: u32 = 0b111 << 4;

/// One descriptor: low and high quadword.
pub type Desc = [u64; 2];

/// Whether the unit offers queued invalidation (ECAP.QI, bit 1).
pub fn supported(ecap: u64) -> bool {
    ecap & (1 << 1) != 0
}

/// Whether the unit still offers register-based invalidation: only below major version 6
/// (VER register bits 7:4).
pub fn has_register_invalidation(ver: u32) -> bool {
    (ver >> 4) & 0xf < 6
}

/// The IQA value for a queue page at physical `page` (4 KiB aligned): 256 entries of 128 bits.
pub fn iqa(page: u64) -> u64 {
    page & !0xfff
}

/// Global context-cache invalidation.
pub fn context_global() -> Desc {
    [0x1 | 1 << 4, 0]
}

/// Domain-selective context-cache invalidation of `did`.
pub fn context_domain(did: u16) -> Desc {
    [0x1 | 2 << 4 | (did as u64) << 16, 0]
}

/// Global IOTLB invalidation, draining reads/writes first where the unit offers it.
pub fn iotlb_global(drain_read: bool, drain_write: bool) -> Desc {
    [
        0x2 | 1 << 4 | (drain_write as u64) << 6 | (drain_read as u64) << 7,
        0,
    ]
}

/// Domain-selective IOTLB invalidation of `did`.
pub fn iotlb_domain(did: u16, drain_read: bool, drain_write: bool) -> Desc {
    [
        0x2 | 2 << 4 | (drain_write as u64) << 6 | (drain_read as u64) << 7 | (did as u64) << 16,
        0,
    ]
}

/// Global interrupt entry cache invalidation.
pub fn iec_global() -> Desc {
    [0x4, 0]
}

/// Index-selective interrupt entry cache invalidation of `count` (a power of two, at most 2^31)
/// entries from `index` (which must be aligned to `count`).
pub fn iec_index(index: u16, count: u32) -> Desc {
    let im = count.max(1).trailing_zeros() as u64;
    [0x4 | 1 << 4 | im << 27 | (index as u64) << 32, 0]
}

/// Invalidation wait with a status write: when the unit reaches it, it stores `data` at the
/// 4-byte aligned physical address `status`.
pub fn wait(status: u64, data: u32) -> Desc {
    [0x5 | 1 << 5 | (data as u64) << 32, status & !0x3]
}

/// The software side of one queue: where the next descriptor goes and the number of the next
/// wait. The memory itself belongs to the kernel; this only does the index arithmetic.
#[derive(Clone, Copy, Debug)]
pub struct Queue {
    tail: usize,
    seq: u32,
}

impl Default for Queue {
    fn default() -> Self {
        Self::new()
    }
}

impl Queue {
    /// An empty queue (IQT = 0, the state the unit expects when QIE is switched on).
    pub const fn new() -> Self {
        Queue { tail: 0, seq: 0 }
    }

    /// Places `requests` followed by one wait descriptor: calls `put(slot, descriptor)` for each,
    /// in order, and returns the new IQT value and the number the wait will write. `None` when
    /// the batch does not fit into the ring at all (more than [`ENTRIES`] - 1 descriptors).
    ///
    /// The kernel waits for every batch before it sends the next one, so the ring is empty when
    /// a batch starts and nothing the unit has not read yet is overwritten.
    pub fn place(
        &mut self,
        requests: &[Desc],
        status: u64,
        mut put: impl FnMut(usize, Desc),
    ) -> Option<(u64, u32)> {
        if requests.len() + 1 > ENTRIES - 1 {
            return None;
        }
        self.seq = self.seq.wrapping_add(1).max(1);
        for d in requests
            .iter()
            .copied()
            .chain(core::iter::once(wait(status, self.seq)))
        {
            put(self.tail, d);
            self.tail = (self.tail + 1) % ENTRIES;
        }
        Some(((self.tail as u64) << 4, self.seq))
    }
}

/// Waits until the status word holds `seq` (read with `read_status`) or the unit reports a queue
/// error in FSTS (`read_fsts`), at most `tries` times with `pause` in between.
pub fn wait_done(
    tries: u32,
    seq: u32,
    mut read_status: impl FnMut() -> u32,
    mut read_fsts: impl FnMut() -> u32,
    mut pause: impl FnMut(),
) -> Result<(), Unconfirmed> {
    for _ in 0..tries {
        if read_status() == seq {
            return Ok(());
        }
        if read_fsts() & FSTS_QUEUE_ERRORS != 0 {
            return Err(Unconfirmed::Ignored);
        }
        pause();
    }
    Err(Unconfirmed::Timeout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn descriptors_follow_the_specification() {
        assert_eq!(context_global(), [0x11, 0]);
        assert_eq!(context_domain(7), [0x21 | 7 << 16, 0]);
        assert_eq!(iotlb_global(false, false), [0x12, 0]);
        assert_eq!(iotlb_global(true, true), [0x12 | 0xc0, 0]);
        assert_eq!(
            iotlb_domain(0x1234, true, false),
            [0x22 | 0x80 | 0x1234 << 16, 0]
        );
        assert_eq!(iec_global(), [0x4, 0]);
        assert_eq!(iec_index(64, 32), [0x14 | 5 << 27 | 64 << 32, 0]);
        assert_eq!(wait(0x1003, 9), [0x25 | 9 << 32, 0x1000]);
    }

    #[test]
    fn versions_below_six_keep_register_invalidation() {
        assert!(has_register_invalidation(0x10)); // QEMU: 1.0
        assert!(has_register_invalidation(0x50));
        assert!(!has_register_invalidation(0x60));
        assert!(!has_register_invalidation(0x70)); // Beelink (Arrow Lake): 7.0
        assert!(supported(0b10));
        assert!(!supported(0b01));
    }

    #[test]
    fn a_batch_ends_with_a_wait_and_moves_the_tail() {
        let mut q = Queue::new();
        let mut ring = [[0u64; 2]; ENTRIES];
        let (tail, seq) = q
            .place(
                &[context_global(), iotlb_global(false, false)],
                0x5000,
                |i, d| ring[i] = d,
            )
            .unwrap();
        assert_eq!((tail, seq), (3 << 4, 1));
        assert_eq!(ring[0], context_global());
        assert_eq!(ring[1], iotlb_global(false, false));
        assert_eq!(ring[2], wait(0x5000, 1));
        let (tail, seq) = q
            .place(&[iec_global()], 0x5000, |i, d| ring[i] = d)
            .unwrap();
        assert_eq!((tail, seq), (5 << 4, 2));
    }

    #[test]
    fn the_ring_wraps() {
        let mut q = Queue::new();
        let mut slots = Vec::new();
        for _ in 0..200 {
            q.place(&[iec_global()], 0, |i, _| slots.push(i)).unwrap();
        }
        assert_eq!(slots.len(), 400);
        assert!(slots.iter().all(|&i| i < ENTRIES));
        assert_eq!(slots[255], 255);
        assert_eq!(slots[256], 0);
        assert!(q
            .place(&[iec_global(); ENTRIES - 1], 0, |_, _| {})
            .is_none());
    }

    #[test]
    fn the_wait_number_is_never_zero() {
        let mut q = Queue {
            tail: 0,
            seq: u32::MAX,
        };
        let (_, seq) = q.place(&[], 0, |_, _| {}).unwrap();
        assert_eq!(seq, 1);
    }

    #[test]
    fn waiting_needs_the_number_and_stops_at_a_queue_error() {
        let mut n = 0;
        let ok = wait_done(
            10,
            3,
            || {
                n += 1;
                if n > 2 {
                    3
                } else {
                    0
                }
            },
            || 0,
            || {},
        );
        assert_eq!(ok, Ok(()));
        assert_eq!(
            wait_done(10, 3, || 2, || 0, || {}),
            Err(Unconfirmed::Timeout)
        );
        assert_eq!(
            wait_done(10, 3, || 0, || 1 << 4, || {}),
            Err(Unconfirmed::Ignored)
        );
        assert_eq!(
            wait_done(10, 3, || 0, || 1 << 6, || {}),
            Err(Unconfirmed::Ignored)
        );
        // other fault bits (primary fault overflow, pending) are not queue errors
        assert_eq!(
            wait_done(2, 3, || 0, || 0b11, || {}),
            Err(Unconfirmed::Timeout)
        );
    }
}
