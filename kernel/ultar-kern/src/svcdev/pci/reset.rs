//! What the release of a device handle does to the device itself (see `svcdev/pci.rs`, `Drop for Bound`):
//! its messages off and, where the function has it, a function-level reset (SA-3 N-05).

use crate::pci::PciDev;

/// MSI and MSI-X of `d` off (capability bits only; vectors are freed by the caller).
pub(super) fn messages_off(d: &PciDev) {
    for (at, id) in d.caps() {
        let head = d.r32(at);
        match id {
            0x05 => d.w32(at, head & !(1 << 16)),
            0x11 => d.w32(at, (head & !(1 << 31)) | 1 << 30),
            _ => {}
        }
    }
}

/// PCIe function-level reset (PCIe Base 6.x §6.6.2): the PCI Express capability (id 0x10) says in Device
/// Capabilities bit 28 whether the function has it; bit 15 of Device Control starts it, and the
/// function is ready again after 100 ms. `false`: the function has no FLR (nothing was done).
///
/// The reset clears the function's configuration as well (BARs, Device Control): like Linux
/// (`pci_save_state`/`pci_restore_state`) the header and the PCIe Device Control registers are kept
/// and written back, the command register last with bus mastering off – otherwise the next binding
/// found BAR 0 at address 0 and read only `0xffffffff` (device G1, E610, 13.12.2026).
pub(super) fn function_level_reset(d: &PciDev) -> bool {
    let Some((at, _)) = d.caps().into_iter().find(|&(_, id)| id == 0x10) else { return false };
    if d.r32(at + 4) >> 28 & 1 == 0 {
        return false;
    }
    // header dwords 0x0c..=0x3c (cache line, BARs, subsystem, ROM, interrupt line), the command word,
    // Device Control (+0x08) and Device Control 2 (+0x28) of the PCIe capability
    let header: [u32; 13] = core::array::from_fn(|i| d.r32(0x0c + i as u8 * 4));
    let cmd = d.r32(0x04) & 0xffff;
    let (devctl, devctl2) = (d.r32(at + 8) & 0xffff, d.r32(at + 0x28) & 0xffff);
    d.w32(at + 8, devctl | 1 << 15);
    let end = crate::arch::uptime_ms() + 100;
    while crate::arch::uptime_ms() < end {
        core::hint::spin_loop();
    }
    for (i, v) in header.iter().enumerate() {
        d.w32(0x0c + i as u8 * 4, *v);
    }
    // (the status halves are RW1C: writing 0 there leaves them)
    d.w32(at + 8, devctl & !(1 << 15));
    d.w32(at + 0x28, devctl2);
    d.w32(0x04, cmd & !(1 << 2));
    true
}
