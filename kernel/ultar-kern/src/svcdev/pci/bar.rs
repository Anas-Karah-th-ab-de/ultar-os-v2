//! What a handle shows of its device's BARs: the facts (`UPCI_INFO`), which BARs and pages may be
//! mapped, and where the MSI-X structures lie that never are (see `svcdev/pci.rs`).

use super::{Bound, EACCES, EINVAL};
use crate::pci::PciDev;
use alloc::vec::Vec;

/// `UPCI_INFO`: 16 bytes of identity, then per BAR its size (8 bytes) and flags (8 bytes: bit 0 an
/// I/O window, bit 1 mappable, bits 12–23 where a memory BAR starts in its page – non-zero only for
/// one smaller than a page, whose mapping is that page).
pub(super) fn info(b: &Bound) -> Vec<u8> {
    let d = &b.dev;
    let mut v = Vec::with_capacity(112);
    v.extend_from_slice(&d.vendor.to_le_bytes());
    v.extend_from_slice(&d.device.to_le_bytes());
    v.extend_from_slice(&[d.class, d.subclass, d.prog_if, d.rev]);
    v.extend_from_slice(&d.subsys_vendor.to_le_bytes());
    v.extend_from_slice(&d.subsys.to_le_bytes());
    let msix = msix_layout(d).map_or(0u16, |m| m.entries);
    v.extend_from_slice(&msix.to_le_bytes());
    v.push(d.caps().iter().any(|c| c.1 == 0x05) as u8);
    v.push(0);
    for (i, bar) in d.bars.iter().enumerate() {
        let (size, flags) = match bar {
            Some(b) => (b.size, b.io as u64 | (bar_mappable(d, i).is_ok() as u64) << 1 | if b.io { 0 } else { (b.addr & 0xfff) << 12 }),
            None => (0, 0),
        };
        v.extend_from_slice(&size.to_le_bytes());
        v.extend_from_slice(&flags.to_le_bytes());
    }
    v
}

/// Where a device's MSI-X table and pending bits lie.
pub(super) struct MsixLayout {
    pub(super) entries: u16,
    pub(super) table: (usize, u64),
    pub(super) pba: (usize, u64),
}

pub(super) fn msix_layout(d: &PciDev) -> Option<MsixLayout> {
    let at = d.caps().into_iter().find(|c| c.1 == 0x11)?.0;
    let entries = ((d.r32(at) >> 16) & 0x7ff) as u16 + 1;
    let t = d.r32(at + 4);
    let p = d.r32(at + 8);
    Some(MsixLayout { entries, table: ((t & 7) as usize, (t & !7) as u64), pba: ((p & 7) as usize, (p & !7) as u64) })
}

/// Whether BAR `i` of `d` may be mapped: its page range, or why not. A memory BAR smaller than a
/// page (the 256 bytes of an RTL8139) only where its page holds no other BAR of any device and no
/// platform register (`small_bar_alone`): the process would reach whatever else lies in that page.
pub(super) fn bar_mappable(d: &PciDev, i: usize) -> Result<(u64, u64), i64> {
    let bar = d.bars.get(i).copied().flatten().ok_or(-EINVAL)?;
    if bar.io || bar.size == 0 {
        return Err(-EACCES);
    }
    if bar.size < 4096 && (bar.addr & 0xfff) + bar.size <= 4096 {
        return if small_bar_alone(d, i, bar.addr & !0xfff) { Ok((bar.addr & !0xfff, 1)) } else { Err(-EACCES) };
    }
    if bar.addr & 0xfff != 0 || bar.size < 4096 || bar.size & 0xfff != 0 {
        return Err(-EACCES);
    }
    Ok((bar.addr, bar.size / 4096))
}

/// No BAR of any device but BAR `i` of `d` touches the page at `page`, and the page lies outside the
/// interrupt controllers' and timers' range (0xfec0_0000–0xfeff_ffff). BARs do not move after the
/// scan, so the answer holds for the life of the mapping.
fn small_bar_alone(d: &PciDev, i: usize, page: u64) -> bool {
    if (0xfec0_0000..0xff00_0000).contains(&page) {
        return false;
    }
    let touches = |b: &crate::pci::Bar| !b.io && b.size != 0 && b.addr < page + 4096 && b.addr + b.size > page;
    crate::driver::DEVICES.lock().iter().all(|other| {
        let same = (other.dev.bus, other.dev.dev, other.dev.func) == (d.bus, d.dev, d.func);
        other.gone || other.dev.bars.iter().enumerate().all(|(j, b)| (same && j == i) || !b.as_ref().is_some_and(touches))
    })
}

/// Whether the pages `[first, first + n)` of BAR `i` hold none of the MSI-X structures.
pub(super) fn clear_of_msix(d: &PciDev, i: usize, first: u64, n: u64) -> bool {
    let Some(m) = msix_layout(d) else { return true };
    let table_bytes = m.entries as u64 * 16;
    let pba_bytes = (m.entries as u64).div_ceil(64) * 8;
    let hits = |(bir, off): (usize, u64), len: u64| bir == i && off / 4096 < first + n && (off + len).div_ceil(4096) > first;
    !hits(m.table, table_bytes) && !hits(m.pba, pba_bytes)
}
