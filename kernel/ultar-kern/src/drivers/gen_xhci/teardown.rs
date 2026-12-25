//! Taking the driver off things: off a device that left or failed to come up (`forget`), and off the whole
//! controller (`remove`, OFFEN-PLAN 3.20/7.18) – by a program through sysfs, or by the kernel itself when the
//! controller reports that it gave up (`failed`, `devices::recover`).
//!
//! Order: first the controller lets go (Disable Slot, or halt and reset), then the class drivers and the core
//! driver give their buffers back. The other way round an armed transfer still wrote into a page that was
//! already somebody else's; behind the IOMMU that is a DMA fault instead.

use super::{bt, cdc_ecm, disk, dl3, free_dma_page, ictx, irq, pointer, r32, rndis, uac, usbchip, uvc, w32, w64, wait, Hc, EV_TRANSFER, HC, TRB_CONFIG_EP};
use crate::driver::Result;
use crate::iommu::DmaDev;
use crate::pci::PciDev;

const TRB_DISABLE_SLOT: u32 = 10;
const TRB_STOP_EP: u32 = 15;
/// USBCMD: run, reset. USBSTS: halted, host system error, not ready, host controller error.
const CMD_RUN: u32 = 1;
const CMD_RESET: u32 = 2;
const STS_HALTED: u32 = 1;
const STS_SYSTEM_ERROR: u32 = 1 << 2;
const STS_NOT_READY: u32 = 1 << 11;
const STS_CONTROLLER_ERROR: u32 = 1 << 12;

/// Halts and resets the controller at `op`; `false`: it did not confirm. One that was pulled out reads all ones and
/// reaches no memory any more: that confirms, too.
pub(super) fn reset(op: u64) -> bool {
    if r32(op) == u32::MAX {
        return true;
    }
    w32(op, r32(op) & !CMD_RUN);
    wait(|| r32(op + 4) & STS_HALTED != 0, 100);
    w32(op, CMD_RESET);
    wait(|| r32(op) & CMD_RESET == 0 && r32(op + 4) & STS_NOT_READY == 0, 1000)
}

/// The lowest controller number no running controller has (a controller bound again keeps its bus number).
pub(super) fn free_index() -> usize {
    let used: alloc::vec::Vec<usize> = super::shared::all().iter().map(|h| h.index).collect();
    (0..).find(|i| !used.contains(i)).unwrap_or(0)
}

/// Takes endpoint `dci` of `slot` away: Stop Endpoint, then Configure Endpoint with only its drop flag. Before
/// the device leaves the alternate setting the endpoint belongs to (as Linux does): with transfers still queued
/// the controller goes on asking an endpoint the device no longer has. QEMU's iso stream then never started
/// again or QEMU gave up (`xhci_kick_epctx`; the camera test, 24.12.2026).
pub(super) fn drop_ep(hc: &mut Hc, slot: u32, ctx: (u64, u64, u32), dci: u32) {
    hc.command(0, (TRB_STOP_EP << 10) | (dci << 16) | (slot << 24));
    let (inp, out) = (ctx.0, ctx.1);
    // SAFETY: `inp` is the slot's input context page.
    unsafe { core::ptr::write_bytes(inp as *mut u8, 0, 4096) };
    w32(inp, 1 << dci);
    w32(inp + 4, 1);
    let sc = ictx(inp, hc.ctx, 1);
    for i in 0..4 {
        w32(sc + i * 4, r32(out + i * 4));
    }
    hc.command(inp, (TRB_CONFIG_EP << 10) | (slot << 24));
    // late events of the transfers that were still queued
    hc.pending.retain(|e| !(e.typ() == EV_TRANSFER && e.slot() == slot && e.ep() == dci));
    if let Some(i) = hc.rings.iter().position(|r| r.0 == slot && r.1 == dci) {
        let (_, _, ring) = hc.rings.remove(i);
        free_dma_page(ring.base);
    }
}

/// The device in `slot` goes: the controller lets go of the slot, then everything that belongs to it goes back.
pub(super) fn forget(hc: &mut Hc, slot: u32) {
    // (in one go: nobody else rings the bell of a slot that is about to be switched off)
    let out = core::mem::replace(&mut hc.out, false);
    let quiet = hc.command(0, (TRB_DISABLE_SLOT << 10) | (slot << 24)).is_some();
    drop_slot(hc, slot, quiet);
    hc.out = out;
}

/// The class drivers' and the core driver's state and memory of `slot`; without `quiet` the controller did not
/// say that it let go of the slot: its contexts and rings are then kept for good.
fn drop_slot(hc: &mut Hc, slot: u32, quiet: bool) {
    w64(hc.dcbaa + slot as u64 * 8, 0);
    disk::left(hc.index, slot);
    hc.hubs.retain(|h| h.slot != slot);
    hc.kbds.retain(|k| k.slot != slot);
    pointer::remove(hc, slot);
    bt::remove(hc, slot);
    uvc::remove(hc, slot);
    uac::remove(hc, slot);
    dl3::remove(hc, slot);
    rndis::remove(hc.index, slot);
    cdc_ecm::remove(hc.index, slot);
    usbchip::remove(hc.index, slot);
    crate::input::usb_removed(hc.index, slot);
    hc.rings.retain(|(s, _, ring)| {
        if *s == slot && quiet {
            super::free_dma_page(ring.base);
        }
        *s != slot
    });
    if quiet {
        hc.pages.free(slot);
    } else {
        crate::kprintln!("[xhci] controller {}: slot {slot} not confirmed off, its memory is kept", hc.index);
        hc.pages.list.retain(|p| p.0 != slot);
    }
}

/// Whether something uses a device behind the controller `dma`, so that it cannot be taken away.
pub(super) fn busy(dma: DmaDev) -> bool {
    let Some(hc) = super::shared::all().iter().find(|h| h.dma == dma).map(|h| h.index) else { return false };
    disk::held(hc) || uvc::held(hc) || uac::held(hc) || bt::held(hc)
}

/// Whether the controller reports that it gave up (a DMA access it could not make, an internal error) or no
/// longer answers at all: it does nothing until it is reset.
pub(super) fn failed(dma: DmaDev) -> bool {
    let Some(g) = HC.try_lock() else { return false };
    let Some(hc) = g.iter().find(|h| h.dma == dma) else { return false };
    let sts = r32(hc.op + 4);
    sts == u32::MAX || sts & (STS_SYSTEM_ERROR | STS_CONTROLLER_ERROR) != 0
}

/// Takes the driver off the controller `d`: it is halted and reset, every device behind it leaves as if it had
/// been pulled out (events, input nodes, network cards, disks), and all memory goes back.
pub(super) fn remove(d: &PciDev) -> Result<()> {
    let dma = DmaDev::of(d);
    let taken = {
        let mut g = HC.lock();
        g.iter().position(|h| h.dma == dma).map(|i| g.remove(i))
    };
    let mut hc = taken.ok_or("Controller nicht in Betrieb")?;
    irq::release(d, hc.op);
    let quiet = reset(hc.op);
    if !quiet {
        // no bus mastering: what the controller still holds it cannot reach any more
        d.w32(0x04, d.r32(0x04) & !0x4);
    }
    for port in 1..=hc.ports {
        for slot in crate::devices::usb::removed(hc.index, &alloc::format!("{port}")) {
            drop_slot(&mut hc, slot, quiet);
        }
    }
    if !quiet {
        return Err("Ruecksetzen haengt".into());
    }
    hc.pages.free(0);
    Ok(())
}

/// Test kernels only (`testfehler xhci`): an Address Device command whose input context lies outside the
/// controller's domain. The controller cannot read it and gives up. `false`: no controller with a device.
pub fn give_up() -> bool {
    let mut g = HC.lock();
    let Some((hc, slot)) = g.iter_mut().find_map(|h| h.rings.first().map(|r| r.0).map(|slot| (h, slot))) else { return false };
    hc.cmd.push(0x1000, 0, (super::TRB_ADDRESS << 10) | (slot << 24));
    w32(hc.db, 0);
    true
}
