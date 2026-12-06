//! DMA faults the remapping units record (VT-d specification, chapter 7 „DMA remapping fault
//! conditions“ and the Fault Recording Registers in 11.4.14): decoding one record, a fixed ring
//! for the interrupt handler (no allocation there) and the kernel's reaction per device. Every
//! fault is blocked by the unit already; the kernel logs the first ones of a device in full and
//! takes bus mastering away from a device that keeps faulting (a storm), so that neither its DMA
//! nor its fault interrupts occupy the system.

/// Faults of one device after which it loses bus mastering.
pub const STORM: u32 = 32;
/// Faults of one device that are logged in full; the rest are counted.
pub const LOGGED: u32 = 8;
/// Faults the ring holds between two looks of the kernel.
pub const RING: usize = 32;

/// One recorded fault: requester id (bus, device, function), the page it wanted, the unit's
/// reason code and the kind of access.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fault {
    /// Requester id: bus (15:8), device (7:3), function (2:0).
    pub sid: u16,
    /// The page the device wanted.
    pub addr: u64,
    /// Fault reason code of the unit (FR).
    pub reason: u8,
    /// A write (else a read).
    pub write: bool,
}

impl Fault {
    /// `(bus, device, function)` of the requester.
    pub fn bdf(&self) -> (u8, u8, u8) {
        (
            (self.sid >> 8) as u8,
            ((self.sid >> 3) & 0x1f) as u8,
            (self.sid & 7) as u8,
        )
    }
}

/// Decodes one Fault Recording Register (`lo` = bits 63:0, `hi` = bits 127:64); `None` while its F
/// bit (127) is clear. Fields: FI (63:12, the page), SID (79:64), FR (103:96), T1 (126: 1 = read).
pub fn decode(lo: u64, hi: u64) -> Option<Fault> {
    if hi & (1 << 63) == 0 {
        return None;
    }
    Some(Fault {
        sid: (hi & 0xffff) as u16,
        addr: lo & !0xfff,
        reason: ((hi >> 32) & 0xff) as u8,
        write: hi & (1 << 62) == 0,
    })
}

/// Where the recording registers start (CAP.FRO × 16) and how many there are (CAP.NFR + 1).
pub fn records(cap: u64) -> (u64, u64) {
    (((cap >> 24) & 0x3ff) * 16, ((cap >> 40) & 0xff) + 1)
}

/// The faults the interrupt handler took from the units until the kernel looks at them. Full:
/// further faults are only counted (`lost`) – they were blocked all the same.
pub struct Ring {
    items: [Option<Fault>; RING],
    head: usize,
    len: usize,
    lost: u64,
}

impl Ring {
    /// An empty ring.
    pub const fn new() -> Self {
        Ring {
            items: [None; RING],
            head: 0,
            len: 0,
            lost: 0,
        }
    }

    /// Keeps `f`; `false` when the ring was full (counted as lost).
    pub fn push(&mut self, f: Fault) -> bool {
        if self.len == RING {
            self.lost += 1;
            return false;
        }
        self.items[(self.head + self.len) % RING] = Some(f);
        self.len += 1;
        true
    }

    /// The oldest fault kept.
    pub fn pop(&mut self) -> Option<Fault> {
        if self.len == 0 {
            return None;
        }
        let f = self.items[self.head].take();
        self.head = (self.head + 1) % RING;
        self.len -= 1;
        f
    }

    /// Faults that found the ring full.
    pub fn lost(&self) -> u64 {
        self.lost
    }
}

impl Default for Ring {
    fn default() -> Self {
        Self::new()
    }
}

/// What the kernel does with one fault of a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Log it in full (one of the first [`LOGGED`] of the device).
    Log,
    /// Count it only.
    Count,
    /// The device reached [`STORM`]: bus mastering off (once).
    Stop,
}

/// Faults per requester id.
pub struct Counts {
    seen: alloc::vec::Vec<(u16, u32)>,
}

impl Counts {
    /// No faults yet.
    pub const fn new() -> Self {
        Counts {
            seen: alloc::vec::Vec::new(),
        }
    }

    /// One more fault of `sid`, and what to do about it.
    pub fn record(&mut self, sid: u16) -> Action {
        let n = match self.seen.iter_mut().find(|e| e.0 == sid) {
            Some(e) => {
                e.1 = e.1.saturating_add(1);
                e.1
            }
            None => {
                self.seen.push((sid, 1));
                1
            }
        };
        match n {
            n if n == STORM => Action::Stop,
            n if n <= LOGGED => Action::Log,
            _ => Action::Count,
        }
    }

    /// Faults of `sid` so far.
    pub fn of(&self, sid: u16) -> u32 {
        self.seen.iter().find(|e| e.0 == sid).map_or(0, |e| e.1)
    }

    /// Faults of every device together.
    pub fn total(&self) -> u64 {
        self.seen.iter().map(|e| e.1 as u64).sum()
    }
}

impl Default for Counts {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_reads_the_fields_of_a_record() {
        // QEMU's record for virtio-rng at 00:04.0 writing to 0x3f1e0000, reason 5
        let hi = (1 << 63) | (5u64 << 32) | 0x0020;
        let f = decode(0x3f1e_0abc, hi).unwrap();
        assert_eq!(f.bdf(), (0, 4, 0));
        assert_eq!(f.addr, 0x3f1e_0000);
        assert_eq!(f.reason, 5);
        assert!(f.write);
        assert!(!decode(0, hi | (1 << 62)).unwrap().write);
    }

    #[test]
    fn a_record_without_its_f_bit_is_no_fault() {
        assert_eq!(decode(0x1000, 0x7fff_ffff_ffff_ffff), None);
    }

    #[test]
    fn records_follow_cap() {
        // CAP of QEMU's intel-iommu: FRO = 0x22 (offset 0x220), NFR = 0 (one record)
        assert_eq!(records(0xd2008c22260286), (0x220, 1));
        assert_eq!(records(0xff << 40 | 0x3ff << 24), (0x3ff0, 256));
    }

    #[test]
    fn ring_keeps_order_and_counts_what_did_not_fit() {
        let mut r = Ring::new();
        let f = |n: u16| Fault {
            sid: n,
            addr: 0,
            reason: 1,
            write: true,
        };
        for n in 0..RING as u16 {
            assert!(r.push(f(n)));
        }
        assert!(!r.push(f(99)));
        assert_eq!(r.lost(), 1);
        assert_eq!(r.pop().unwrap().sid, 0);
        assert!(r.push(f(100)));
        let rest: alloc::vec::Vec<u16> = core::iter::from_fn(|| r.pop()).map(|x| x.sid).collect();
        assert_eq!(rest.len(), RING);
        assert_eq!(rest[0], 1);
        assert_eq!(*rest.last().unwrap(), 100);
        assert_eq!(r.pop(), None);
    }

    #[test]
    fn a_storm_stops_the_device_once_and_others_are_counted_apart() {
        let mut c = Counts::new();
        let actions: alloc::vec::Vec<Action> = (0..STORM + 5).map(|_| c.record(0x20)).collect();
        assert!(actions[..LOGGED as usize].iter().all(|a| *a == Action::Log));
        assert_eq!(actions[LOGGED as usize], Action::Count);
        assert_eq!(actions[STORM as usize - 1], Action::Stop);
        assert_eq!(actions.iter().filter(|a| **a == Action::Stop).count(), 1);
        assert_eq!(c.record(0x08), Action::Log);
        assert_eq!(c.of(0x20), STORM + 5);
        assert_eq!(c.of(0x08), 1);
        assert_eq!(c.total(), STORM as u64 + 6);
    }
}
