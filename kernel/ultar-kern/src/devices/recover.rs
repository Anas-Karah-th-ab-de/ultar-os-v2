//! A controller that gave up is reset and set up again while the system runs (OFFEN-PLAN 7.18): a driver says so
//! with `Driver::failed` (today the xHCI driver: host system error, host controller error, no answer). Before
//! 24.12.2026 such a controller stayed dead until the machine was started again, and with it keyboard and mouse.
//!
//! The same for a network card that finishes no frame any more (`NetDev::stuck`): it keeps its number, its name and
//! with them its address. Sound sets its card up again in place (`gen_hda::watch`): a program goes on playing.
//!
//! What hung on the controller leaves as if it had been pulled out: mounted sticks are taken out of the tree and
//! never continue on whatever answers after the reset. A controller that keeps failing is tried a few times
//! (`ultar_ringe::neustart`), then its driver is taken off and it stays off.

use super::{bind_locked, driver, pci_name, take_off, How, Slots, CONTROL};
use crate::driver::{Driver, DEVICES, NET};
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

/// The bound devices whose driver reports a failure, or whose network card stands still: index, device, driver, class
/// entries.
fn broken(now: u64) -> Vec<(usize, PciDev, &'static dyn Driver, Slots)> {
    // (`try_lock`: a card at work is not broken, the next look is in a second)
    let mut nets = NET.try_lock();
    let mut stuck = |s: &Slots| nets.as_mut().is_some_and(|nl| s.net.iter().any(|&n| nl.get_mut(n).is_some_and(|c| c.stuck(now))));
    let devs = DEVICES.lock();
    let bound = devs.iter().enumerate().filter_map(|(i, b)| Some((i, b, driver(b.driver?)?)));
    bound.filter(|(_, b, d)| d.failed(&b.dev) || d.can_remove().is_ok() && stuck(&b.slots)).map(|(i, b, d)| (i, b.dev.clone(), d, b.slots.clone())).collect()
}

/// Test kernels only (`testfehler stumm`): the device forgets everything its driver told it, as after a reset nobody
/// ordered; the driver learns nothing of it.
pub fn mute(bdf: (u8, u8, u8)) -> bool {
    if !crate::testfehler::AN {
        return false;
    }
    let found = DEVICES.lock().iter().find(|b| (b.dev.bus, b.dev.dev, b.dev.func) == bdf).and_then(|b| Some((b.dev.clone(), driver(b.driver?)?)));
    let Some((dev, drv)) = found else { return false };
    // their `remove` lets go of more than the device
    match drv.name() {
        "gen-hda" => return crate::drivers::gen_hda::mute(),
        "virtio-gpu" => return crate::drivers::virtio_gpu::mute(&dev),
        _ => {}
    }
    drv.can_remove().is_ok() && drv.remove(&dev).is_ok()
}

/// Looks at the bound devices about once a second, never while a bind or unbind runs.
pub(super) fn poll() {
    let now = crate::arch::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + EVERY_MS, Ordering::Relaxed);
    let Some(_g) = CONTROL.try_lock() else { return };
    crate::heap::kernel(|| broken(now).into_iter().for_each(|found| again(found, now)));
    crate::drivers::gen_hda::watch(now);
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
    if may {
        anew(&name, i, (&dev, drv, &slots));
    } else {
        let _ = take_off(&name, i, (&dev, drv, &without_disks(i, &slots)), How::Unbound);
    }
}

/// Its disks keep their places as disks that were pulled out: the places are not for the new ones.
fn without_disks(i: usize, slots: &Slots) -> Slots {
    let nets = Slots { net: slots.net.clone(), block: Vec::new() };
    DEVICES.lock()[i].slots = nets.clone();
    nets
}

/// Takes `drv` off device `i` (`name`), whatever uses it, and binds it again.
pub(super) fn anew(name: &str, i: usize, (dev, drv, slots): (&PciDev, &'static dyn Driver, &Slots)) {
    let nets = without_disks(i, slots);
    if take_off(name, i, (dev, drv, &nets), How::Unbound).is_ok() && bind_locked(drv.name(), name).is_ok() {
        crate::kprintln!("[devices] {name}: {} works again", drv.name());
    }
}
