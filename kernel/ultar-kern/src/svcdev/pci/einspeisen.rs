//! Faults of a device and of its driver process on order (OFFEN-PLAN 7.27 (b), 7.31 (a)–(c)): one injector for
//! every driver class, at the device handle, where all of them pass - the drivers run unchanged. Only a
//! test kernel has it (`testfehler.rs`, `ULTAR_TEST_FEHLER=1`); a shipped kernel holds none of these paths.
//! Console: `testfehler geraet <vvvv:dddd|bb:dd.f> <kind>` (`tools/kern-test/treiber-recovery.sh`).
//!
//! * `toetet`   - SIGKILL to the driver process
//! * `mitten`   - SIGKILL right after its next call on the handle: a request, a frame or sound is in its hands
//! * `haengt`   - its wait on the handle never returns again: a driver that hangs (`haenger.rs` must end it)
//! * `unsinn`   - every DMA buffer of the device is overwritten with random words (rings, completions, data),
//!                then the driver is woken: what a broken or hostile device would report
//! * `dma-weg`  - the buffers leave the device's page table: its next DMA faults at the IOMMU for real
//! * `domaene`  - the device's entry names the domain of another device (`iommu/kontext.rs` must find it)

use core::sync::atomic::{AtomicU32, Ordering};

use super::{report, sturm, UPCI_CFG_READ, UPCI_INFO};
use crate::iommu::DmaDev;
use crate::testfehler::AN;

/// Slots whose holder is ended after its next call, and slots whose holder no longer returns from its wait.
static ARMED: AtomicU32 = AtomicU32::new(0);
static FROZEN: AtomicU32 = AtomicU32::new(0);

/// A new holder of `slot`: nothing is left of what was ordered for the one before.
pub(super) fn bound(slot: usize) {
    if AN {
        ARMED.fetch_and(!(1 << slot), Ordering::AcqRel);
        FROZEN.fetch_and(!(1 << slot), Ordering::AcqRel);
    }
}

/// Whether the holder of `slot` hangs on order.
pub(super) fn frozen(slot: usize) -> bool {
    AN && FROZEN.load(Ordering::Acquire) & 1 << slot != 0
}

/// After the call `req` of the holder of `slot`: ends it when that was ordered. The process table may be
/// held by a path that lent this driver its processor (`proc::lend`): then the next call ends it.
pub(super) fn after_call(slot: usize, req: u64) {
    if !AN || req == UPCI_INFO || req == UPCI_CFG_READ || ARMED.load(Ordering::Acquire) & 1 << slot == 0 {
        return;
    }
    let Some(mut ps) = crate::proc::PROCS.try_lock() else { return };
    ARMED.fetch_and(!(1 << slot), Ordering::AcqRel);
    crate::proc::kill_group(&mut ps, sturm::holder(slot), 9);
    drop(ps);
    crate::kprintln!("[testfehler] treiberprozess mitten in der arbeit beendet (aufruf {req:#x})");
}

/// The console command; `false`: unknown kind or no driver process holds the device.
pub fn ausloesen(bdf: (u8, u8, u8), art: &str) -> bool {
    if !AN {
        return false;
    }
    let Some((slot, tgid)) = sturm::slot_of(bdf) else { return false };
    let dev = DmaDev::at(bdf.0, bdf.1, bdf.2);
    match art {
        "toetet" => crate::proc::kill_group(&mut crate::proc::PROCS.lock(), tgid, 9),
        "mitten" => {
            ARMED.fetch_or(1 << slot, Ordering::AcqRel);
        }
        "haengt" => {
            FROZEN.fetch_or(1 << slot, Ordering::AcqRel);
        }
        "unsinn" => {
            let pages = garbage(dev);
            crate::kprintln!("[testfehler] {pages} dma-seiten mit unsinn beschrieben");
            report(slot, 0);
        }
        "dma-weg" => {
            let pages = crate::iommu::hide_buffers(dev);
            crate::kprintln!("[testfehler] {pages} dma-seiten aus der tabelle des geraets genommen");
            report(slot, 0);
        }
        "domaene" => {
            if !crate::iommu::point_elsewhere(dev) {
                return false;
            }
            report(slot, 0);
        }
        _ => return false,
    }
    crate::kprintln!("[testfehler] {:02x}:{:02x}.{} {art}: treiberprozess {tgid}", bdf.0, bdf.1, bdf.2);
    true
}

/// Overwrites every DMA buffer of `dev` with random words (xorshift, fixed seed); the pages written.
fn garbage(dev: DmaDev) -> u64 {
    let (mut x, mut pages) = (0x5eed_0bad_cafe_f00du64, 0);
    crate::iommu::each_buffer(dev, |addr, n| {
        for at in (addr..addr + n * 4096).step_by(8) {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            // SAFETY: a DMA buffer of this device (`iommu::dma_alloc`, identity-mapped), which cannot be
            // freed meanwhile (`each_buffer`); its driver process treats every word in it as the device's.
            unsafe { core::ptr::write_volatile(at as *mut u64, x) };
        }
        pages += n;
    });
    pages
}
