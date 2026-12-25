//! PCI functions that come and go while the system runs (OFFEN-PLAN 3.20): what a slot found (`pcie/`) gets an
//! IOMMU domain, a place in the device list and a driver; what leaves loses them the other way round. Used under
//! [`super::CONTROL`] like every other change of the list.
//!
//! In order ([`held`] said that nothing keeps it): file systems written out and gone from the tree, drivers off,
//! driver processes ended – their handles reset the device –, then the slot may be switched off. Pulled without
//! a word: the same, but nothing is written to the device any more, and what its driver gave it comes back
//! without its confirmation: a device that is gone reaches no memory.

use super::{driver, events, pci_name, settle, take_off, Slots};
use crate::driver::{Bound, BLOCK, DEVICES};
use crate::pci::PciDev;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use ultar_pcie::Bdf;

/// A slot is being filled: a disk whose driver registers now is one from outside.
static ARRIVING: AtomicBool = AtomicBool::new(false);
/// Numbers in use of the disks from outside (`ext<n>`), one bit each.
static OUTSIDE: AtomicU64 = AtomicU64::new(0);

/// The name of a disk that is registered while a slot is filled: `ext<n>` with the lowest free number – by its name the
/// system knows it as a drive that can be taken out (`fs_rw::removable`, `ultar-hal-linux` `Medium`). `None`: the disk
/// was there at the start.
pub fn outside_name() -> Option<String> {
    if !ARRIVING.load(Ordering::Acquire) {
        return None;
    }
    let n = (0..64).find(|n| OUTSIDE.fetch_or(1 << n, Ordering::AcqRel) & 1 << n == 0)?;
    Some(alloc::format!("ext{n}"))
}

/// The disk `name` left: its number is free again.
pub(super) fn outside_left(name: &str) {
    if let Some(n) = name.strip_prefix("ext").and_then(|n| n.parse::<u32>().ok()).filter(|n| *n < 64) {
        OUTSIDE.fetch_and(!(1 << n), Ordering::AcqRel);
    }
}

fn at(d: &PciDev) -> Bdf {
    Bdf::new(d.bus, d.dev, d.func)
}

/// Puts `b` into the list: the place of the function that was there before (its network cards keep their numbers),
/// else at the end; its index.
fn insert(mut b: Bound) -> usize {
    let mut list = DEVICES.lock();
    let Some(i) = list.iter().position(|x| x.gone && at(&x.dev) == at(&b.dev)) else {
        list.push(b);
        return list.len() - 1;
    };
    let kept = Slots { net: core::mem::take(&mut list[i].slots.net), block: Vec::new() };
    drop(list);
    b.slots = settle(b.slots, &kept);
    DEVICES.lock()[i] = b;
    i
}

/// New functions, set up behind their port: a domain of its own each, a place in the list, a driver.
pub fn arrive(found: Vec<PciDev>) {
    for d in found {
        let name = pci_name(&d);
        crate::kprintln!("[steckplatz] {} {} ({})", d.id(), d.class_name(), if d.class == 0x06 { "bruecke" } else { "neu" });
        *crate::driver::OLD_NET.lock() = old_cards(&d);
        ARRIVING.store(true, Ordering::Release);
        // fail-closed: without its own domain it gets no driver
        let b = if crate::iommu::add_device(&d) { crate::driver::bind_one(d) } else { Bound::refused(d, "no IOMMU domain for a device plugged in") };
        ARRIVING.store(false, Ordering::Release);
        crate::driver::OLD_NET.lock().clear();
        let i = insert(b);
        events::pci("add", i);
        let state = DEVICES.lock().get(i).map(super::state);
        crate::kprintln!("[devices] {name} added ({})", state.unwrap_or("-"));
    }
}

/// Names of the network cards the function at the place of `d` had before it left.
fn old_cards(d: &PciDev) -> Vec<String> {
    let list = DEVICES.lock();
    let slots = list.iter().find(|x| x.gone && at(&x.dev) == at(d)).map(|x| x.slots.net.clone()).unwrap_or_default();
    drop(list);
    let nl = crate::driver::NET.lock();
    slots.iter().filter_map(|&n| nl.get(n).map(|c| c.name())).collect()
}

/// The entries of the functions `ats` that are there: index, device, driver, class entries.
fn entries(ats: &[Bdf]) -> Vec<(usize, PciDev, Option<&'static str>, Slots)> {
    let list = DEVICES.lock();
    let mine = list.iter().enumerate().filter(|(_, b)| !b.gone && ats.contains(&at(&b.dev)));
    mine.map(|(i, b)| (i, b.dev.clone(), b.driver, b.slots.clone())).collect()
}

/// Lets go of the file systems on the disks of `ats` (written out first), or says why something has to stay: a file
/// is open there, the running system lies on it, or a driver has no way to let go.
pub fn held(ats: &[Bdf]) -> Option<String> {
    for (_, dev, drv, slots) in entries(ats) {
        for &k in &slots.block {
            let name = BLOCK.lock().get(k).map(|b| b.name()).unwrap_or_default();
            if let Err(at) = crate::fs::eject(k) {
                return Some(alloc::format!("{name}: {at} wird benutzt"));
            }
            if let Some(why) = crate::driver::block_holder(k) {
                return Some(alloc::format!("{name}: {why}"));
            }
        }
        if let Some(d) = drv.and_then(driver) {
            if d.can_remove().is_err() && dev.class != 0x06 {
                return Some(alloc::format!("{}: treiber {} kann nicht loslassen", pci_name(&dev), d.name()));
            }
        }
    }
    None
}

/// Starts letting go of the functions `ats`, the farthest from the port first; `there`: they still answer.
/// [`left`] says when it is done (a driver process has to end first).
pub fn leave(ats: &[Bdf], there: bool) {
    let mut list = entries(ats);
    list.reverse();
    for (i, dev, drv, slots) in list {
        let name = pci_name(&dev);
        if let Some(d) = drv.and_then(driver) {
            if d.can_remove().is_ok() {
                let _ = take_off(&name, i, (&dev, d, &slots), if there { super::How::Leaves } else { super::How::Gone });
            }
        } else if drv == Some(crate::drivers::USER_MODE_NAME) {
            crate::svcdev::pci::take_back((dev.bus, dev.dev, dev.func));
        }
    }
}

/// Whether nothing holds the functions `ats` any more.
pub fn left(ats: &[Bdf]) -> bool {
    !ats.iter().any(|a| crate::svcdev::pci::holds((a.bus, a.dev, a.func)))
}

/// The functions `ats` are gone: their places in the list stay, shown to nobody, and take what comes next.
pub fn forget(ats: &[Bdf]) {
    let mut list = entries(ats);
    list.reverse();
    for (i, dev, _, _) in list {
        events::pci("remove", i);
        let mut devs = DEVICES.lock();
        let b = &mut devs[i];
        (b.gone, b.driver, b.error, b.tried, b.disabled) = (true, None, None, None, false);
        b.slots.block.clear();
        drop(devs);
        crate::kprintln!("[devices] {} removed", pci_name(&dev));
    }
}

/// Starts the driver of the function `a` again after an error on the way to it (`pcie/fehler.rs`): a driver process
/// ends and `ultar-init` starts it, a kernel driver is taken off and binds anew. Disks look after themselves: their
/// drivers restart a controller that stops answering, and what is mounted stays. The word for the log.
pub fn restart(a: Bdf) -> &'static str {
    let Some((i, dev, drv, slots)) = entries(&[a]).pop() else { return "nicht in der geraeteliste" };
    if drv == Some(crate::drivers::USER_MODE_NAME) {
        return if crate::svcdev::pci::take_back((a.bus, a.dev, a.func)) { "treiberprozess wird neu gestartet" } else { "kein treiberprozess" };
    }
    let Some(d) = drv.and_then(driver) else { return "kein treiber" };
    if !slots.block.is_empty() {
        return "platte: ihr treiber startet sie neu, wenn sie nicht antwortet";
    }
    if d.can_remove().is_err() {
        return "treiber kann nicht neu starten";
    }
    let name = pci_name(&dev);
    super::recover::anew(&name, i, (&dev, d, &slots));
    "treiber neu gestartet"
}
