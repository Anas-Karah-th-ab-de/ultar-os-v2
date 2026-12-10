//! DMA faults the remapping units record (VT-d specification, chapter 7 „DMA remapping fault
//! conditions“ and the Fault Recording Registers in 11.4.14): decoding one record, a fixed ring
//! for the interrupt handler (no allocation there) and the kernel's reaction per device. Every
//! fault is blocked by the unit already; the kernel logs the first ones of a device in full and
//! takes bus mastering away from a device that keeps faulting (a storm), so that neither its DMA
//! nor its fault interrupts occupy the system.

/// Faults of one device **within [`WINDOW_MS`]** after which it loses bus mastering (a storm).
/// A device that faults now and then (a driver bug, a late DMA after a reset) is not stopped for
/// faults spread over hours; one that floods the unit is.
pub const STORM: u32 = 32;
/// The window of a storm, in milliseconds.
pub const WINDOW_MS: u64 = 1000;
/// Faults of one device that are logged in full; the rest are counted.
pub const LOGGED: u32 = 8;
/// Fault events of **all** units within [`WINDOW_MS`] after which the kernel masks the fault
/// event until the window ends: forged requester ids spread over many "devices" cannot keep the
/// core in the interrupt either. The units keep recording; the kernel polls them when idle.
pub const EVENT_STORM: u32 = 256;
/// Devices counted one by one; faults of further requester ids go to one shared entry (forged ids
/// cannot grow the table without bound).
pub const TRACKED: usize = 256;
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

/// The count of one requester id.
#[derive(Clone, Copy, Debug)]
struct Entry {
    sid: u16,
    total: u32,
    window_start: u64,
    in_window: u32,
}

/// Faults per requester id, with the storm counted per time window.
pub struct Counts {
    seen: alloc::vec::Vec<Entry>,
    /// Faults of requester ids beyond [`TRACKED`].
    others: Entry,
}

/// Requester id of the shared entry (`others`); a real device may have it, so it is only a label.
const OTHERS: u16 = 0xffff;

impl Counts {
    /// No faults yet.
    pub const fn new() -> Self {
        Counts {
            seen: alloc::vec::Vec::new(),
            others: Entry {
                sid: OTHERS,
                total: 0,
                window_start: 0,
                in_window: 0,
            },
        }
    }

    /// One more fault of `sid` at `now_ms` (milliseconds since start), and what to do about it.
    /// [`Action::Stop`] comes once per window in which the device reaches [`STORM`] (the kernel
    /// stops it the first time; it stays stopped until the next start).
    pub fn record(&mut self, sid: u16, now_ms: u64) -> Action {
        let i = match self.seen.iter().position(|e| e.sid == sid) {
            Some(i) => Some(i),
            None if self.seen.len() < TRACKED => {
                self.seen.push(Entry {
                    sid,
                    total: 0,
                    window_start: now_ms,
                    in_window: 0,
                });
                Some(self.seen.len() - 1)
            }
            None => None,
        };
        let e = match i {
            Some(i) => &mut self.seen[i],
            None => &mut self.others,
        };
        e.total = e.total.saturating_add(1);
        if e.in_window == 0 || now_ms.saturating_sub(e.window_start) >= WINDOW_MS {
            e.window_start = now_ms;
            e.in_window = 0;
        }
        e.in_window = e.in_window.saturating_add(1);
        match (e.in_window, e.total) {
            (w, _) if w == STORM => Action::Stop,
            (_, t) if t <= LOGGED => Action::Log,
            _ => Action::Count,
        }
    }

    /// Faults of `sid` so far.
    pub fn of(&self, sid: u16) -> u32 {
        self.seen
            .iter()
            .find(|e| e.sid == sid)
            .map_or(0, |e| e.total)
    }

    /// Faults of every device together.
    pub fn total(&self) -> u64 {
        self.seen.iter().map(|e| e.total as u64).sum::<u64>() + self.others.total as u64
    }

    /// Faults of requester ids beyond [`TRACKED`].
    pub fn untracked(&self) -> u32 {
        self.others.total
    }
}

/// Fault events per time window (all units), for the interrupt: no allocation.
#[derive(Clone, Copy, Debug, Default)]
pub struct EventLimit {
    window_start: u64,
    n: u32,
}

impl EventLimit {
    /// No events yet.
    pub const fn new() -> Self {
        EventLimit {
            window_start: 0,
            n: 0,
        }
    }

    /// One more event at `now_ms`; `true` when this one makes [`EVENT_STORM`] in the current
    /// window – the kernel masks the event until [`EventLimit::over`] says the window ended.
    pub fn event(&mut self, now_ms: u64) -> bool {
        if self.n == 0 || now_ms.saturating_sub(self.window_start) >= WINDOW_MS {
            self.window_start = now_ms;
            self.n = 0;
        }
        self.n = self.n.saturating_add(1);
        self.n == EVENT_STORM
    }

    /// Whether the window of the last event ended at `now_ms` (the mask may go again).
    pub fn over(&self, now_ms: u64) -> bool {
        now_ms.saturating_sub(self.window_start) >= WINDOW_MS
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
        let actions: alloc::vec::Vec<Action> = (0..STORM + 5).map(|_| c.record(0x20, 10)).collect();
        assert!(actions[..LOGGED as usize].iter().all(|a| *a == Action::Log));
        assert_eq!(actions[LOGGED as usize], Action::Count);
        assert_eq!(actions[STORM as usize - 1], Action::Stop);
        assert_eq!(actions.iter().filter(|a| **a == Action::Stop).count(), 1);
        assert_eq!(c.record(0x08, 10), Action::Log);
        assert_eq!(c.of(0x20), STORM + 5);
        assert_eq!(c.of(0x08), 1);
        assert_eq!(c.total(), STORM as u64 + 6);
    }

    #[test]
    fn faults_spread_over_time_are_no_storm() {
        let mut c = Counts::new();
        // STORM - 1 faults per window, for many windows: never stopped, only counted
        for w in 0..20u64 {
            for i in 0..(STORM - 1) as u64 {
                let a = c.record(0x20, w * WINDOW_MS + i);
                assert_ne!(a, Action::Stop, "window {w}, fault {i}");
            }
        }
        assert_eq!(c.of(0x20), 20 * (STORM - 1));
    }

    #[test]
    fn a_storm_counts_inside_one_window_only() {
        let mut c = Counts::new();
        for i in 0..(STORM - 1) as u64 {
            c.record(0x20, i);
        }
        // the window ended: the next fault starts a new one, no stop
        assert_ne!(c.record(0x20, WINDOW_MS + 5), Action::Stop);
        // a full storm in the new window stops it
        let stops = (0..STORM)
            .map(|_| c.record(0x20, WINDOW_MS + 6))
            .filter(|a| *a == Action::Stop)
            .count();
        assert_eq!(stops, 1);
    }

    #[test]
    fn forged_ids_cannot_grow_the_table_without_bound() {
        let mut c = Counts::new();
        for sid in 0..u16::MAX {
            c.record(sid, 0);
        }
        assert_eq!(c.seen.len(), TRACKED);
        assert_eq!(c.untracked() as usize, u16::MAX as usize - TRACKED);
        assert_eq!(c.total(), u16::MAX as u64);
    }

    #[test]
    fn the_shared_entry_still_stops_a_storm() {
        let mut c = Counts::new();
        for sid in 0..TRACKED as u16 {
            c.record(sid, 0);
        }
        // a storm of untracked ids: one Stop (the kernel stops the device of the last record)
        let stops = (0..STORM)
            .map(|i| c.record(TRACKED as u16 + i as u16, 1))
            .filter(|a| *a == Action::Stop)
            .count();
        assert_eq!(stops, 1);
    }

    #[test]
    fn the_event_limit_masks_once_per_window_and_ends_with_it() {
        let mut l = EventLimit::new();
        let hits = (0..EVENT_STORM + 10).filter(|_| l.event(100)).count();
        assert_eq!(hits, 1);
        assert!(!l.over(100 + WINDOW_MS - 1));
        assert!(l.over(100 + WINDOW_MS));
        // a new window counts from zero
        assert!(!l.event(100 + WINDOW_MS));
    }
}
