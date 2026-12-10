//! Queued invalidation per unit (VT-d 6.5.2, [`ultar_iommu::qi`]): one page with the descriptor
//! ring and one status page, switched on in `enable_unit` before the first invalidation. Units of
//! version 6 and later only offer this way (the Beelink: 7.0); units that offer it use it, the
//! others keep the CCMD/IOTLB registers. Every batch ends with a wait descriptor whose status write
//! confirms it (fail-closed like the register path: no status in time or a queue error is
//! [`Unconfirmed`]).

use super::{rd32, rd64, wr64, ECAP, FSTS, GSTS};
use core::sync::atomic::Ordering;
use ultar_iommu::inval::Unconfirmed;
use ultar_iommu::qi::{self, Desc, Queue};

/// Polls for a status write (with a pause in between): some milliseconds; a unit needs
/// microseconds.
const TRIES: u32 = 1_000_000;

/// The queue of one unit.
struct Unit {
    base: u64,
    /// The descriptor ring (one page, 256 descriptors).
    ring: u64,
    /// The status word the wait descriptors write (first 4 bytes of its own page).
    status: u64,
    queue: Queue,
}

/// The units with queued invalidation on.
static QUEUES: spin::Mutex<alloc::vec::Vec<Unit>> = spin::Mutex::new(alloc::vec::Vec::new());

/// Writes a cache line back where the units do not snoop (ECAP.C = 0 on some unit).
fn flush_line(addr: u64) {
    if super::FLUSH.load(Ordering::Relaxed) {
        // SAFETY: writes the cache line of a mapped kernel page back; no other effect.
        unsafe { core::arch::asm!("clflush [{0}]", "mfence", in(reg) addr) };
    }
}

/// Switches queued invalidation on at the unit `base` (translation still off). `Ok(false)`: the
/// unit does not offer it (ECAP.QI). `Err`: no memory, or the unit did not report QIES.
pub(super) fn enable(base: u64) -> Result<bool, &'static str> {
    if !qi::supported(rd64(base, ECAP)) {
        return Ok(false);
    }
    if crate::apic::without_interrupts(|| QUEUES.lock().iter().any(|u| u.base == base)) {
        return Ok(true);
    }
    let ring = crate::mem::alloc_pages(2).ok_or("no memory for the invalidation queue")?;
    let status = ring + 4096;
    // the unit expects an empty queue (IQT = 0) when QIE goes on; IQH follows to 0
    wr64(base, qi::IQT, 0);
    wr64(base, qi::IQA, qi::iqa(ring));
    super::gcmd(base, qi::QIE, 0);
    if !super::warte(base, qi::QIE) {
        return Err("queued invalidation not enabled (GSTS.QIES stays clear)");
    }
    crate::apic::without_interrupts(|| QUEUES.lock().push(Unit { base, ring, status, queue: Queue::new() }));
    Ok(true)
}

/// Whether the unit `base` uses queued invalidation.
pub(super) fn on(base: u64) -> bool {
    rd32(base, GSTS) & qi::QIE != 0 && crate::apic::without_interrupts(|| QUEUES.lock().iter().any(|u| u.base == base))
}

/// Sends `requests` to the unit `base` and waits for their confirmation. `None` when the unit has
/// no queue (the caller uses the registers).
pub(super) fn submit(base: u64, requests: &[Desc]) -> Option<Result<(), Unconfirmed>> {
    crate::apic::without_interrupts(|| {
        let mut list = QUEUES.lock();
        let u = list.iter_mut().find(|u| u.base == base)?;
        let (ring, status) = (u.ring, u.status);
        let Some((tail, seq)) = u.queue.place(requests, status, |i, d| {
            let at = ring + i as u64 * 16;
            // SAFETY: `ring` is the kernel's identity-mapped queue page; `i` < 256 keeps the
            // descriptor inside it.
            unsafe {
                core::ptr::write_volatile(at as *mut u64, d[0]);
                core::ptr::write_volatile((at + 8) as *mut u64, d[1]);
            }
            flush_line(at);
        }) else {
            return Some(Err(Unconfirmed::Ignored));
        };
        core::sync::atomic::fence(Ordering::SeqCst);
        wr64(base, qi::IQT, tail);
        let r = qi::wait_done(
            TRIES,
            seq,
            || {
                flush_line(status);
                // SAFETY: the identity-mapped status page of this unit; the unit writes 4 bytes.
                unsafe { core::ptr::read_volatile(status as *const u32) }
            },
            || rd32(base, FSTS),
            crate::arch::pause,
        );
        if r.is_err() {
            let st = rd32(base, FSTS);
            crate::kprintln!(
                "[iommu] unit {base:#x}: queued invalidation not confirmed ({r:?}, fsts {st:#x}, head {:#x}, tail {tail:#x})",
                rd64(base, qi::IQH)
            );
        }
        Some(r)
    })
}
