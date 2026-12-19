//! Gestoppte Geräte (Bus-Master aus) mit Grund, und was der Abbau eines Gerätegriffs danach darf
//! (`svcdev/pci.rs`). Die Regeln sind `ultar_iommu::stop` (host-getestet): nur ein Fehlersturm wird
//! nach einem Reset, den der Kern vollständig gesehen hat, wieder aufgehoben; eine unbestätigte
//! Invalidierung und ein hängendes Gerät bleiben bis zum nächsten Start gestoppt. Puffer eines
//! hängenden Geräts bleiben in seiner Domäne und gehen nie an jemand anderen ([`keep`]).

use super::dma::DmaDev;
use alloc::string::String;
use core::fmt::Write;
use core::sync::atomic::{AtomicU64, Ordering};
use ultar_iommu::stop::{Stopped, Why};

/// Die gestoppten Geräte.
static STOPPED: spin::Mutex<Stopped<DmaDev>> = spin::Mutex::new(Stopped::new());
/// Seiten, die der Abbau eines hängenden Geräts behalten hat ([`keep`]).
static KEPT_PAGES: AtomicU64 = AtomicU64::new(0);

/// Switches bus mastering of `dev` off (PCI command register bit 2) and notes it as stopped for
/// `why`: the device issues no DMA any more, its driver process gets `EIO`, and only a stop that
/// [`Why::liftable`] allows is lifted after a completed reset ([`lift_after_reset`]).
pub fn stop_device(dev: DmaDev, why: Why) {
    let cmd = crate::pci::read32(dev.bus, dev.dev, dev.func, 4) & 0xffff;
    // the upper half is the status register (write 1 to clear): write zeroes there
    crate::pci::write32(dev.bus, dev.dev, dev.func, 4, cmd & !(1 << 2));
    // read back: the write has reached the device
    let now = crate::pci::read32(dev.bus, dev.dev, dev.func, 4) & 0xffff;
    crate::kprintln!(
        "[iommu] {:02x}:{:02x}.{}: bus mastering off (command {cmd:#x} -> {now:#x}) - dma gestoppt: {}",
        dev.bus,
        dev.dev,
        dev.func,
        why.text()
    );
    crate::apic::without_interrupts(|| STOPPED.lock().stop(dev, why));
    // a driver process waiting on the device learns it now (EIO)
    crate::svcdev::pci::dma_stopped(dev.bus, dev.dev, dev.func);
}

/// Why `dev` is stopped, if it is.
pub fn stopped(dev: DmaDev) -> Option<Why> {
    crate::apic::without_interrupts(|| STOPPED.lock().why(dev))
}

/// After a device handle's teardown: lifts a stop of `dev` that may be lifted when the reset was
/// done (`reset_done`) and nothing of its domain is held in the quarantine. Returns the reason
/// that stays.
pub fn lift_after_reset(dev: DmaDev, reset_done: bool) -> Option<Why> {
    let clean = match super::domain_of(dev.bus, dev.dev, dev.func) {
        Some(did) => !super::dma::holds(did),
        None => true,
    };
    let before = stopped(dev);
    let left = crate::apic::without_interrupts(|| STOPPED.lock().lift_after_reset(dev, reset_done, clean));
    if before.is_some() && left.is_none() {
        crate::kprintln!("[iommu] {:02x}:{:02x}.{}: dma-stopp aufgehoben nach reset", dev.bus, dev.dev, dev.func);
    }
    left
}

/// A buffer of a device that may still reach it (hung, not back after its reset): it stays in the
/// device's domain and never goes back to the allocator.
pub fn keep(addr: u64, pages: u64) {
    super::dma::forget(addr, pages);
    KEPT_PAGES.fetch_add(pages, Ordering::Relaxed);
    crate::kprintln!("[iommu] puffer {addr:#x} ({pages} seiten) eines haengenden geraets behalten - nie wieder vergeben");
}

/// Lines for `/proc/ultar/iommu`.
pub fn text(s: &mut String) {
    let kept = KEPT_PAGES.load(Ordering::Relaxed);
    if kept != 0 {
        let _ = writeln!(s, "behalten (haengende geraete): {kept} seiten");
    }
    crate::apic::without_interrupts(|| {
        let list = STOPPED.lock();
        if list.is_empty() {
            return;
        }
        let _ = write!(s, "dma gestoppt (bus-master aus):");
        for (d, why) in list.iter() {
            let _ = write!(s, " {:02x}:{:02x}.{} ({})", d.bus, d.dev, d.func, why.text());
        }
        let _ = writeln!(s);
    });
}
