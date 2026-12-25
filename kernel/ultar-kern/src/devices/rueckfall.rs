//! A device given to a driver process that nobody drives (OFFEN-PLAN 7.24; the rule: `ultar_ringe::prozess`).
//!
//! Which devices go to a process says the switch `\ultar\treiberprozess` (`drivers/mod.rs`). Without this watch a
//! missing service, a third controller for two services or a program that does not get along with the device left the
//! machine without network or keyboard until somebody took the switch back on another computer. Now the kernel's own
//! driver takes a device no process has worked with [`FRIST_MS`] after the service manager started. It never takes one
//! a process has worked with: whoever can crash the driver from outside would bring the device into ring 0 that
//! way. That one is only told of; the service manager starts its process again (`restart = "driver"`).
//!
//! A device whose DMA the kernel stopped stays stopped. Disks are not watched here: the kernel carries their driver
//! program itself (`proc/carried.rs`).

use super::{bind_locked, events, find, pci_name, CONTROL};
use crate::driver::DEVICES;
use crate::drivers::{ALL, USER_MODE_NAME};
use crate::iommu::DmaDev;
use crate::pci::PciDev;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;
use ultar_ringe::prozess::{Urteil, Warte, FRIST_MS};

/// Time between two looks.
const EVERY_MS: u64 = 1000;
static NEXT: AtomicU64 = AtomicU64::new(0);

/// One device given away, by its PCI name.
struct Given {
    name: String,
    watch: Warte,
    /// The kernel cannot take it, and has said why.
    refused: bool,
}

static GIVEN: Mutex<Vec<Given>> = Mutex::new(Vec::new());

/// About once a second, as soon as the service manager runs (without it a device waits for whoever starts its driver
/// at the console).
pub(super) fn poll() {
    let now = crate::arch::uptime_ms();
    if crate::proc::init_since() == 0 || now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + EVERY_MS, Ordering::Relaxed);
    let Some(_g) = CONTROL.try_lock() else { return };
    crate::heap::kernel(|| given().iter().for_each(|d| look(d, now)));
}

/// The devices left to processes.
fn given() -> Vec<PciDev> {
    let theirs = |b: &&crate::driver::Bound| b.driver == Some(USER_MODE_NAME) && !b.gone && !b.disabled && b.dev.class != 0x01;
    DEVICES.lock().iter().filter(theirs).map(|b| b.dev.clone()).collect()
}

fn look(d: &PciDev, now: u64) {
    let (name, held) = (pci_name(d), crate::svcdev::pci::holds((d.bus, d.dev, d.func)));
    let (verdict, refused) = {
        let mut list = GIVEN.lock();
        let i = list.iter().position(|g| g.name == name).unwrap_or_else(|| {
            list.push(Given { name: name.clone(), watch: Warte::default(), refused: false });
            list.len() - 1
        });
        (list[i].watch.blick(now, held), list[i].refused)
    };
    match verdict {
        Urteil::Gut => {}
        Urteil::Kern if refused => {}
        Urteil::Kern => match take(d, &name) {
            Ok(driver) => crate::kprintln!("[treiber] {name}: kein treiberprozess nach {} s, kerntreiber {driver} uebernimmt", FRIST_MS / 1000),
            Err(why) => {
                crate::kprintln!("[treiber] {name}: kein treiberprozess nach {} s, der kern uebernimmt nicht: {why}", FRIST_MS / 1000);
                GIVEN.lock().iter_mut().filter(|g| g.name == name).for_each(|g| g.refused = true);
            }
        },
        Urteil::Melden => {
            crate::kprintln!("[treiber] {name}: sein treiberprozess ist seit {} s weg", FRIST_MS / 1000);
            find(&name).into_iter().for_each(|i| events::pci("change", i));
        }
    }
}

/// Gives the device its kernel driver (called with [`CONTROL`]); its name, or why not.
fn take(d: &PciDev, name: &str) -> Result<&'static str, &'static str> {
    let drv = ALL.iter().find(|x| x.matches(d)).ok_or("er hat keinen treiber dafuer")?;
    if crate::iommu::stopped(DmaDev::of(d)).is_some() {
        return Err("dma gestoppt");
    }
    // from here on no process gets it any more; one that came just now keeps it
    let at = find(name).ok_or("nicht mehr da")?;
    let set = |to| DEVICES.lock()[at].driver = to;
    set(None);
    if crate::svcdev::pci::holds((d.bus, d.dev, d.func)) {
        set(Some(USER_MODE_NAME));
        return Err("ein treiberprozess kam doch noch");
    }
    // bus mastering was off while it waited; the driver's probe turns it on
    bind_locked(drv.name(), name).map_err(|_| "sein treiber richtet das geraet nicht ein")?;
    Ok(drv.name())
}

/// What the devices given to processes do, for `/proc/ultar/pci-griffe`: `treiberprozess <device> <state> ab <ms> prozess
/// <pid>` (`ab`: when a process bound it first, milliseconds since the start of the kernel, 0: never; `prozess`: the one that
/// holds it now, 0: none), and before them when the service manager was started.
pub fn text(out: &mut String) {
    use core::fmt::Write;
    let given = given();
    let _ = writeln!(out, "dienste ab {}", crate::proc::init_since());
    let list = GIVEN.lock();
    for d in given {
        let name = pci_name(&d);
        let watch = list.iter().find(|g| g.name == name).map(|g| g.watch).unwrap_or_default();
        let held = crate::svcdev::pci::holds((d.bus, d.dev, d.func));
        let state = match (held, watch.gearbeitet()) {
            (true, _) => "arbeitet",
            (false, true) => "weg",
            (false, false) => "wartet",
        };
        let first = crate::svcdev::pci::first_bound((d.bus, d.dev, d.func)).unwrap_or(0);
        let pid = crate::svcdev::pci::process((d.bus, d.dev, d.func)).unwrap_or(0);
        let _ = writeln!(out, "treiberprozess {name} {state} ab {first} prozess {pid}");
    }
}
