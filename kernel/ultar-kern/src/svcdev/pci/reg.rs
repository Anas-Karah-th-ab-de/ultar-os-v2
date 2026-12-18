//! Single registers in the pages of a BAR that also hold the MSI-X table or its pending bits: such a
//! page is never mapped into a process (it could aim the device's interrupts anywhere), but some
//! devices keep ordinary registers beside the table – Intel Wi-Fi has its interrupt cause and mask
//! registers at 0x2800 of BAR 0, in the page of its table at 0x2000. `UPCI_REG_READ`/`WRITE` reach
//! one aligned 32-bit register of a memory BAR of the bound device that lies outside the MSI-X
//! structures; the kernel does the access through its own mapping of the BAR.

use super::bar::msix_layout;
use super::{Bound, EINVAL, EPERM};
use crate::proc;
use crate::syscall::with;

/// Read one register; argument `bar << 56 | offset`. Returns the value.
pub const UPCI_REG_READ: u64 = 0x5550_4327;
/// Write one register; argument: user address of `[bar << 56 | offset: u64, value: u64]`.
pub const UPCI_REG_WRITE: u64 = 0x5550_4328;

/// The kernel's address of the register, if a process may reach it this way.
fn register(b: &Bound, at: u64) -> Result<u64, i64> {
    let (i, off) = ((at >> 56) as usize, at & ((1 << 56) - 1));
    let bar = b.dev.bars.get(i).copied().flatten().ok_or(-EINVAL)?;
    if bar.io || bar.size < 4096 || off % 4 != 0 || off + 4 > bar.size {
        return Err(-EINVAL);
    }
    if let Some(m) = msix_layout(&b.dev) {
        let inside = |(bir, start): (usize, u64), len: u64| bir == i && off + 4 > start && off < start + len;
        if inside(m.table, m.entries as u64 * 16) || inside(m.pba, (m.entries as u64).div_ceil(64) * 8) {
            return Err(-EPERM);
        }
    }
    Ok(bar.addr + off)
}

/// The register `ioctl`s of a bound handle; `None` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    match req {
        UPCI_REG_READ => Some(match register(b, arg) {
            // SAFETY: a register of a memory BAR of the bound device, inside the BAR (checked), outside
            // its MSI-X structures; BARs are identity-mapped uncached by the PCI scan.
            Ok(a) => {
                // SAFETY: as above.
                let v = unsafe { core::ptr::read_volatile(a as *const u32) };
                v as i64
            }
            Err(e) => e,
        }),
        UPCI_REG_WRITE => {
            let Some(v) = with(|p| proc::read_user(p.space(), arg, 16)).flatten() else { return Some(-super::super::EFAULT) };
            let at = u64::from_le_bytes(v[..8].try_into().unwrap_or([0; 8]));
            let value = u64::from_le_bytes(v[8..16].try_into().unwrap_or([0; 8])) as u32;
            Some(match register(b, at) {
                Ok(a) => {
                    // SAFETY: as for the read.
                    unsafe { core::ptr::write_volatile(a as *mut u32, value) };
                    0
                }
                Err(e) => e,
            })
        }
        _ => None,
    }
}
