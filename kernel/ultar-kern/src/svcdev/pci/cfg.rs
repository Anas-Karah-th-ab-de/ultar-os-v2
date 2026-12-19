//! Configuration space through the device handle: `UPCI_CFG_READ` (any register of the bound
//! function) and `UPCI_CFG_WRITE` (the command register's decode, bus-master and INTx bits; for an
//! Intel USB4 host interface also its force-power register, which its firmware needs before the
//! rings work – nothing else).

use super::{Bound, EINVAL, EPERM};
use ultar_usb4::ident;

pub(super) fn read(b: &Bound, arg: u64) -> i64 {
    let (off, width) = ((arg & 0xffff) as u16, (arg >> 16 & 0xff) as u16);
    let limit = if crate::pci::ecam_available() { 4096 } else { 256 };
    if !matches!(width, 1 | 2 | 4) || off % width != 0 || off + width > limit {
        return -EINVAL;
    }
    let word = if off < 256 { Some(b.dev.r32(off as u8 & 0xfc)) } else { b.dev.r32x(off & !3) };
    let Some(word) = word else { return -EINVAL };
    let shift = (off & 3) * 8;
    let mask = if width == 4 { u32::MAX } else { (1u32 << (width * 8)) - 1 };
    ((word >> shift) & mask) as i64
}

/// Bits of the command register a driver process may change.
const CMD_ALLOWED: u32 = 1 << 0 | 1 << 1 | 1 << 2 | 1 << 10;

pub(super) fn write(b: &Bound, arg: u64) -> i64 {
    if arg & 0xffff_ffff == (ident::FORCE_POWER_REG as u64 | 4 << 16) {
        return force_power(b, (arg >> 32) as u32);
    }
    if arg & 0xffff_ffff != (4 | 2 << 16) {
        return -EPERM;
    }
    let want = (arg >> 32) as u32 & 0xffff;
    let cmd = b.dev.r32(0x04) & 0xffff;
    if (want ^ cmd) & !CMD_ALLOWED != 0 {
        return -EPERM;
    }
    // port decoding only for a device with ports (they stay reachable only through `port.rs`)
    if (want ^ cmd) & 1 != 0 && !super::port::any(b) {
        return -EPERM;
    }
    // a line the kernel watches stays off at the device: switched on it would assert an IOAPIC pin
    if super::leitung::used(b.slot) && want & super::leitung::INTX_OFF == 0 {
        return -EPERM;
    }
    // bus mastering the kernel stopped (DMA fault storm, unconfirmed invalidation) stays off until the
    // device was reset (`sturm.rs`): the process cannot switch it back on
    if want & 1 << 2 != 0 && cmd & 1 << 2 == 0 && crate::iommu::stopped(b.dma()).is_some() {
        return -EPERM;
    }
    // the upper half is the status register (write 1 to clear): zeroes there
    b.dev.w32(0x04, want);
    0
}


/// Bits of [`ident::FORCE_POWER_REG`] a USB4 driver process may change: force power and the DMA
/// delay the firmware expects with it.
const FORCE_ALLOWED: u32 = ident::FORCE_POWER | 0xff << 24;

/// An Intel USB4 host interface asks its firmware to power up (the kernel driver's handshake).
fn force_power(b: &Bound, want: u32) -> i64 {
    let class = (b.dev.class as u32) << 16 | (b.dev.subclass as u32) << 8 | b.dev.prog_if as u32;
    if b.dev.vendor != ident::INTEL || class != ident::CLASS_USB4_NHI {
        return -EPERM;
    }
    let Some(cur) = b.dev.r32x(ident::FORCE_POWER_REG) else { return -EINVAL };
    if (want ^ cur) & !FORCE_ALLOWED != 0 {
        return -EPERM;
    }
    b.dev.w32x(ident::FORCE_POWER_REG, want);
    0
}
