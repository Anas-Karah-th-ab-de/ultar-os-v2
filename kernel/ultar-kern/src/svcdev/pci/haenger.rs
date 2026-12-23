//! A driver process that hangs (OFFEN-PLAN 7.27 (b)): its device or a bridge has something for it, and it has
//! made no call on its handle for [`limit_ms`]. Nothing else would end it - a crash ends the process, a
//! fault storm stops the device, but a driver in an endless loop or a deadlock kept its device for good and
//! `ultar-init` saw a running service. The kernel ends the process; the handle's teardown (`abbau.rs`)
//! resets the device and the service manager starts the driver again.
//!
//! The rule is `ultar_iommu::hang` (host-tested). Not watched: a handle of the NPU bridge (one job may run
//! for minutes; its driver has its own limits) and a driver nothing ever waits for (it polls its device and
//! never asked for an interrupt).

use core::sync::atomic::{AtomicU64, Ordering};

use super::{npu, sturm, PENDING, SLOTS};
use ultar_iommu::hang::Watch;

/// How long something may wait for a driver process that gives no sign of life (another value only in
/// a test kernel).
const LIMIT_S: u64 = 30;
/// Time between two looks.
const LOOK_MS: u64 = 500;

/// Per slot: when the holder last made a call on its handle (ms since start).
static SIGN: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
/// Per slot: the state of the watch.
static WATCH: spin::Mutex<[Watch; SLOTS]> = spin::Mutex::new([Watch { since: 0 }; SLOTS]);
static NEXT: AtomicU64 = AtomicU64::new(0);
/// Driver processes ended for this reason since the start (`/proc/ultar/pci-griffe`).
static ENDED: AtomicU64 = AtomicU64::new(0);

fn limit_ms() -> u64 {
    let test = if crate::testfehler::AN { option_env!("ULTAR_HAENGER_S").and_then(|s| s.parse().ok()) } else { None };
    test.unwrap_or(LIMIT_S) * 1000
}

/// The holder of `slot` made a call on its handle.
pub(super) fn sign(slot: usize) {
    SIGN[slot].store(crate::arch::uptime_ms(), Ordering::Relaxed);
}

/// Processes ended so far.
pub(super) fn ended() -> u64 {
    ENDED.load(Ordering::Relaxed)
}

/// One look at every held handle (core 0's scheduler, at most every [`LOOK_MS`]); never under a lock.
pub fn watch() {
    let now = crate::arch::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + LOOK_MS, Ordering::Relaxed);
    for slot in 0..SLOTS {
        let tgid = sturm::holder(slot);
        let waiting = tgid != 0 && PENDING[slot].load(Ordering::Acquire) != 0 && !npu::holds_slot(slot);
        if !WATCH.lock()[slot].look(now, waiting, SIGN[slot].load(Ordering::Relaxed), limit_ms()) {
            continue;
        }
        WATCH.lock()[slot] = Watch::default();
        ENDED.fetch_add(1, Ordering::Relaxed);
        crate::kprintln!("[pci-griff] slot {slot}: treiberprozess {tgid} haengt ({} s ohne aufruf, es wartet etwas) - wird beendet", limit_ms() / 1000);
        crate::proc::kill_group(&mut crate::proc::PROCS.lock(), tgid, 9);
    }
}
