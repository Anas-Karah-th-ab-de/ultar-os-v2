//! A controller that gave up is reset and set up again while the system runs (OFFEN-PLAN 7.18): a driver says so
//! with `Driver::failed` (today the xHCI driver: host system error, host controller error, no answer). Before
//! 24.12.2026 such a controller stayed dead until the machine was started again, and with it keyboard and mouse.
//!
//! What hung on the controller leaves as if it had been pulled out: mounted sticks are taken out of the tree and
//! never continue on whatever answers after the reset. A controller that keeps failing is tried a few times
//! (`ultar_ringe::neustart`), then its driver is taken off and it stays off.

use super::{bind_locked, driver, pci_name, take_off, Slots, CONTROL};
use crate::driver::{Driver, DEVICES};
use crate::pci::PciDev;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;
use ultar_ringe::neustart::Versuche;

/// Time between two looks at the bound devices.
const EVERY_MS: u64 = 1000;
static NEXT: AtomicU64 = AtomicU64::new(0);
/// What was tried so far, per device.
static TRIED: Mutex<Vec<(String, Versuche)>> = Mutex::new(Vec::new());

/// The bound devices whose driver reports a failure: index, device, driver, class entries.
fn broken() -> Vec<(usize, PciDev, &'static dyn Driver, Slots)> {
    let devs = DEVICES.lock();
    let bound = devs.iter().enumerate().filter_map(|(i, b)| Some((i, b, driver(b.driver?)?)));
    bound.filter(|(_, b, d)| d.failed(&b.dev)).map(|(i, b, d)| (i, b.dev.clone(), d, b.slots.clone())).collect()
}

/// Looks at the bound devices about once a second, never while a bind or unbind runs.
pub(super) fn poll() {
    let now = crate::arch::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + EVERY_MS, Ordering::Relaxed);
    let Some(_g) = CONTROL.try_lock() else { return };
    crate::heap::kernel(|| broken().into_iter().for_each(|found| again(found, now)));
}

fn again((i, dev, drv, slots): (usize, PciDev, &'static dyn Driver, Slots), now: u64) {
    let name = pci_name(&dev);
    let may = {
        let mut tried = TRIED.lock();
        let at = tried.iter().position(|t| t.0 == name).unwrap_or_else(|| {
            tried.push((name.clone(), Versuche::default()));
            tried.len() - 1
        });
        tried[at].1.noch_einmal(now)
    };
    crate::kprintln!("[devices] {name}: {} gave up, {}", drv.name(), if may { "reset and set up again" } else { "too often: taken off" });
    // its disks keep their places as disks that were pulled out: the places are not for the new ones
    let nets = Slots { net: slots.net, block: Vec::new() };
    DEVICES.lock()[i].slots = nets.clone();
    if take_off(&name, i, (&dev, drv, &nets)).is_ok() && may && bind_locked(drv.name(), &name).is_ok() {
        crate::kprintln!("[devices] {name}: {} works again", drv.name());
    }
}
