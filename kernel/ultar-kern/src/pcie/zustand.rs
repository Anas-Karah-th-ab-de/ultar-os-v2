//! The configuration of every function behind a port, kept for a reset of its link: the reset clears it (buses,
//! windows, register addresses, messages), and what the drivers behind it set up has to be there again when they go
//! on. Taken after the drivers are bound and again whenever a device changed its driver.

use super::Raum;
use crate::driver::DEVICES;
use crate::pci::PciDev;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use ultar_pcie::cap::{reg, Cap};
use ultar_pcie::{Bdf, Cfg};

/// One function: words of its configuration space in the order they are written back (the command register last), and
/// the rows of its MSI-X table that are in use.
struct Function {
    at: Bdf,
    words: Vec<(u16, u32)>,
    rows: Vec<(u64, [u32; 4])>,
}

static KEPT: spin::Mutex<Vec<Function>> = spin::Mutex::new(Vec::new());
/// Number of the last device event when [`KEPT`] was taken.
static AS_OF: AtomicU64 = AtomicU64::new(0);

fn words_of(d: &PciDev) -> Vec<(u16, u32)> {
    let c = &mut Raum;
    let at = Bdf::new(d.bus, d.dev, d.func);
    let bridge = c.read(at, 0x0c) >> 16 & 0x7f == 1;
    let mut regs: Vec<u16> = alloc::vec![0x0c, 0x10, 0x14];
    // (a bridge: its buses before anything behind it is spoken to; 0x1c with the status half 0)
    regs.extend(if bridge { [0x18, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x38, 0x3c] } else { [0x18, 0x1c, 0x20, 0x24, 0x30, 0x3c, 0x3c, 0x3c] });
    let mut out: Vec<(u16, u32)> = regs.into_iter().map(|r| (r, c.read(at, r))).collect();
    if bridge {
        out.push((0x1c, c.read(at, 0x1c) & 0xffff));
        for w in out.iter_mut().filter(|w| w.0 == 0x3c) {
            // (the reset itself is a bit of this register)
            w.1 &= !(1 << 22);
        }
    }
    if let Some(p) = Cap::of(c, at) {
        // control halves only: the status halves are cleared by writing ones
        out.extend([reg::DEVCTL, reg::LNKCTL, reg::SLTCTL, reg::RTCTL, 0x28].map(|r| (p.off + r, p.read(c, r) & 0xffff)));
    }
    for (pos, id) in d.caps() {
        let pos = pos as u16;
        match id {
            0x05 => {
                out.extend([4, 8, 12, 16].map(|o| (pos + o, c.read(at, pos + o))));
                out.push((pos, c.read(at, pos)));
            }
            0x11 => out.push((pos, c.read(at, pos))),
            _ => {}
        }
    }
    out.push((0x04, c.read(at, 0x04) & 0xffff));
    out
}

/// The rows of the MSI-X table of `d` that are not masked.
fn rows_of(d: &PciDev) -> Vec<(u64, [u32; 4])> {
    let Some((at, _)) = d.caps().into_iter().find(|c| c.1 == 0x11) else { return Vec::new() };
    let (head, table) = (d.r32(at), d.r32(at + 4));
    let Some(bar) = d.bars.get((table & 7) as usize).copied().flatten().filter(|b| !b.io && b.addr != 0) else { return Vec::new() };
    let n = (head >> 16 & 0x7ff) as u64 + 1;
    // off, or not decoding: nothing can be read there
    if head >> 31 == 0 || d.r32(0x04) & 2 == 0 || (table & !7) as u64 + n * 16 > bar.size {
        return Vec::new();
    }
    let base = bar.addr + (table & !7) as u64;
    let rows = (0..n).map(|i| {
        let row = base + i * 16;
        // SAFETY: a row of the table inside the device's own register block (checked above), which the scan mapped
        // uncached; 32-bit reads.
        (row, core::array::from_fn(|k| unsafe { core::ptr::read_volatile((row + k as u64 * 4) as *const u32) }))
    });
    rows.filter(|r: &(u64, [u32; 4])| r.1[3] & 1 == 0 && r.1[0] != u32::MAX).collect()
}

/// Notes the configuration of every function behind a bridge.
pub(super) fn remember() {
    AS_OF.store(crate::devices::events::seqnum(), Ordering::Relaxed);
    let devs: Vec<PciDev> = DEVICES.lock().iter().filter(|b| !b.gone && b.dev.bus != 0).map(|b| b.dev.clone()).collect();
    let fresh = devs.iter().filter(|d| d.r32(0) != u32::MAX).map(|d| Function { at: Bdf::new(d.bus, d.dev, d.func), words: words_of(d), rows: rows_of(d) }).collect();
    *KEPT.lock() = fresh;
}

/// Again when a device came, went or changed its driver since.
pub(super) fn refresh() {
    if AS_OF.load(Ordering::Relaxed) != crate::devices::events::seqnum() {
        remember();
    }
}

/// The functions `ats` are gone.
pub(super) fn forget(ats: &[Bdf]) {
    KEPT.lock().retain(|f| !ats.contains(&f.at));
}

/// Writes the configuration of the functions `ats` (parents first) back after a reset of the link above them; the ones
/// that do not answer within a second.
pub(super) fn put_back(ats: &[Bdf]) -> Vec<Bdf> {
    let mut missing = Vec::new();
    let end = crate::arch::uptime_ms() + 1000;
    for &at in ats {
        let c = &mut Raum;
        while matches!(c.read(at, 0) as u16, 0xffff | 0x0001) && crate::arch::uptime_ms() < end {
            c.wait_ms(5);
        }
        if matches!(c.read(at, 0) as u16, 0xffff | 0x0001) {
            missing.push(at);
            continue;
        }
        let kept = KEPT.lock();
        let Some(f) = kept.iter().find(|f| f.at == at) else { continue };
        for &(off, v) in &f.words {
            c.write(at, off, v);
        }
        for (row, words) in &f.rows {
            // the mask first on, off again with the last word
            for (k, v) in [(3u64, 1u32), (0, words[0]), (1, words[1]), (2, words[2]), (3, words[3])] {
                // SAFETY: the row read in `rows_of`; the registers of the device are placed and decoded again
                // (its words, the command register last, were written just before).
                unsafe { core::ptr::write_volatile((row + k * 4) as *mut u32, v) };
            }
        }
    }
    missing
}
