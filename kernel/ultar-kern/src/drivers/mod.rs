//! Alle Treiber des Ultar-Kerns. Die Treiber-Werkstatt trägt erzeugte Treiber zwischen den Markierungen ein.

pub mod bruecke;
pub mod intel_display;
pub mod intel_npu;
pub mod nvidia;
pub mod nvme;
pub mod disk_irq;
pub mod usb4;
pub mod usb4_cmd;
pub mod usb4_consent;
pub mod ps2kbd;
pub mod ps2maus;
pub mod nvidia_display;
pub mod virtio;
pub mod virtio_blk;
pub mod virtio_gpu;
pub mod virtio_net;
pub mod virtio_rng;
pub mod vmxnet3;
// WERKSTATT-MODULE-BEGINN
pub mod gen_ahci;
pub mod gen_sdhci;
pub mod gen_bochs_vga;
pub mod gen_hda;
pub mod gen_iwl;
pub mod iwl_ctl;
pub mod iwl_net;
pub mod iwl_os;
pub mod wlan;
// the Wi-Fi driver's hardware half, shared with the driver process `ultar-wlantreiber`
pub use ultar_iwl_pcie::{boot as iwl_boot, dev as iwl_dev, fw as iwl_fw, ht as iwl_ht};
pub mod gen_intel_eth;
pub mod gen_ixgbe;
pub mod gen_smbus;
pub mod gen_xhci;
pub mod gen_rtl8139;
pub mod gen_rtl8168;
pub mod gen_ide;
pub mod gen_ac97;
// WERKSTATT-MODULE-ENDE

use crate::driver::Driver;

/// Devices whose driver runs as a process (ADR `adr-treiber-benutzermodus`, SECURITY-AUDIT V-07):
/// `(vendor, device)`. The kernel binds no driver to them; the driver process gets the device
/// through `/dev/ultar/pci` (`svcdev/pci.rs`) and `ultar-init` restarts it when it ends. A device
/// whose kernel driver is retired goes here. First: the Intel E610 (`gen_ixgbe` stays only for the
/// kernel console without init), driven by `ultar-netztreiber --e610`, one process per port
/// (measured on the Beelink G1, 13.12.2026: link, DHCP, 100 MB, restart after FLR).
pub const USER_MODE: &[(u16, u16)] = &[(0x8086, 0x57ae), (0x8086, 0x57af), (0x8086, 0x57b0), (0x8086, 0x57b1), (0x8086, 0x57b2)];

/// Intel Ethernet of the e1000e family (82571–82574, 82583, I217–I219; all with MSI) – driven by
/// `ultar-netztreiber --e1000` **when the kernel can isolate the device** (its own VT-d domain and
/// interrupt remapping, the condition of every bind). Where it cannot (no VT-d, VMware, VT-d off in
/// the firmware) the kernel driver `gen-intel-eth` keeps the card: a machine never loses its LAN to
/// this list. The word `kern` in the switch file keeps the kernel driver everywhere. Likewise the
/// Realtek RTL8139 (`ultar-netztreiber --rtl8139`, woken by its line interrupt, which the kernel
/// watches: `svcdev/pci/leitung.rs`), and VMware's vmxnet3 (`ultar-netztreiber --vmxnet3`, MSI-X;
/// VMware without a virtual IOMMU cannot isolate it, so there the kernel driver `vmxnet3` keeps
/// it), and the igb family 82576/I350 (`ultar-netztreiber --igb`, MSI; the kernel has no driver for
/// them, QEMU's `igb` is the 82576). Not here: 8254x (QEMU's `e1000` is the kernel driver's test
/// device in many checks – a process only where the switch names it), I210/I211 (`--igb` only where the
/// switch names them: `gen-intel-eth` drives them today, the process is not proven on such a card)
/// and I225/I226 (other register map, not provable in QEMU).
pub const USER_MODE_ISOLATED: &[(u16, u16)] = &[
    (0x8086, 0x105e), (0x8086, 0x105f), (0x8086, 0x10a4), (0x8086, 0x10b9), (0x8086, 0x10d3), (0x8086, 0x10f6), (0x8086, 0x150c),
    (0x8086, 0x153a), (0x8086, 0x153b), (0x8086, 0x155a), (0x8086, 0x1559), (0x8086, 0x15a0), (0x8086, 0x15a1), (0x8086, 0x15a2),
    (0x8086, 0x15a3), (0x8086, 0x156f), (0x8086, 0x1570), (0x8086, 0x15b7), (0x8086, 0x15b8), (0x8086, 0x15b9), (0x8086, 0x15bb),
    (0x8086, 0x15bc), (0x8086, 0x15bd), (0x8086, 0x15be), (0x8086, 0x15d6), (0x8086, 0x15d7), (0x8086, 0x15d8), (0x8086, 0x15e3),
    (0x8086, 0x0d4e), (0x8086, 0x0d4f), (0x8086, 0x0d4c), (0x8086, 0x0d4d), (0x8086, 0x15fb), (0x8086, 0x15fc), (0x8086, 0x1a1e),
    (0x8086, 0x1a1f), (0x10ec, 0x8139), (0x10ec, 0x8138), (0x15ad, 0x07b0),
    (0x8086, 0x10c9), (0x8086, 0x10e6), (0x8086, 0x10e7), (0x8086, 0x10e8), (0x8086, 0x150a), (0x8086, 0x150d), (0x8086, 0x1518),
    (0x8086, 0x1526), (0x8086, 0x1521), (0x8086, 0x1522), (0x8086, 0x1523), (0x8086, 0x1524),
];
/// The switch's word that keeps the kernel driver for every device of [`USER_MODE_ISOLATED`].
pub const SWITCH_KEEP: &str = "kern";
static KEEP: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Whether the switch's text holds the word [`SWITCH_KEEP`].
pub fn parse_keep(text: &[u8]) -> bool {
    text.split(|b| b.is_ascii_whitespace() || *b == b',').any(|w| w == SWITCH_KEEP.as_bytes())
}

/// Path of the owner's switch on the boot partition: `vvvv:dddd` ids (hex, up to [`SWITCH_IDS`],
/// separated by space, comma or line) whose kernel driver stays unused and whose device goes to its
/// driver process. First use: virtio-rng without legacy interface (`1af4:1044`) for
/// `ultar-zufallsquelle`; without the switch the kernel driver `virtio_rng` keeps it (the IOMMU
/// checks use it as their test device). The switch only takes devices from the kernel; who may then
/// bind one decides the service file (right `device_handle`, key `geraete`).
pub const SWITCH_PATH: &str = "\\ultar\\treiberprozess";
/// Most ids the switch names.
pub const SWITCH_IDS: usize = 4;
static SWITCH: [core::sync::atomic::AtomicU32; SWITCH_IDS] = [const { core::sync::atomic::AtomicU32::new(0) }; SWITCH_IDS];

/// The ids of the switch's text (unknown words are skipped).
pub fn parse_switch(text: &[u8]) -> [u32; SWITCH_IDS] {
    let mut out = [0u32; SWITCH_IDS];
    let words = text.split(|b| b.is_ascii_whitespace() || *b == b',').filter(|w| !w.is_empty());
    let ids = words.filter_map(|w| {
        let w = core::str::from_utf8(w).ok()?;
        let (v, d) = w.split_once(':')?;
        if v.len() != 4 || d.len() != 4 {
            return None;
        }
        let id = u32::from_str_radix(v, 16).ok()? << 16 | u32::from_str_radix(d, 16).ok()?;
        (id != 0).then_some(id)
    });
    for (slot, id) in out.iter_mut().zip(ids) {
        *slot = id;
    }
    out
}

/// Reads the switch while the firmware is still there.
///
/// # Safety
/// Firmware phase; `image`/`st` are what the firmware passed.
// SAFETY: an `unsafe fn`; its contract is the `# Safety` section above.
pub unsafe fn firmware_phase(image: crate::efi::Handle, st: *mut crate::efi::SystemTable) {
    let mut buf = [0u8; 128];
    // SAFETY: firmware phase (caller), buffer valid for the call.
    if let Some(n) = unsafe { crate::efi::datei_lesen(image, st, SWITCH_PATH, &mut buf) } {
        let text = &buf[..n.min(buf.len())];
        for (slot, id) in SWITCH.iter().zip(parse_switch(text)) {
            slot.store(id, core::sync::atomic::Ordering::Relaxed);
        }
        KEEP.store(parse_keep(text), core::sync::atomic::Ordering::Relaxed);
    }
}

/// What `Bound::driver` names for such a device (`/sys/kernel/ultar/devices`, `lspci -k`).
pub const USER_MODE_NAME: &str = "benutzermodus";

/// Whether the driver of `d` runs as a process. A USB host controller or an HDA sound controller the
/// switch names goes to a process only where the kernel can isolate it: elsewhere the process could
/// not bind it, and a computer would be left without input (a USB keyboard) or without sound.
pub fn user_mode(d: &crate::pci::PciDev) -> bool {
    let id = (d.vendor as u32) << 16 | d.device as u32;
    let named = SWITCH.iter().any(|s| s.load(core::sync::atomic::Ordering::Relaxed) == id);
    // (a disk, a network card, a display and an accelerator (NPU, class 12) too: without isolation the
    // kernel's driver keeps it, else it would be gone – a named card the process cannot bind left the
    // machine without LAN)
    let needs_isolation = matches!((d.class, d.subclass), (0x0c, 0x03) | (0x04, 0x01) | (0x04, 0x03) | (0x08, 0x05)) || matches!(d.class, 0x01 | 0x02 | 0x03 | 0x12);
    USER_MODE.contains(&(d.vendor, d.device)) || named && (!needs_isolation || isolated(d)) || when_isolated(d)
}

/// Isolated DMA and interrupts (both are settled before the drivers bind and do not change
/// afterwards).
fn isolated(d: &crate::pci::PciDev) -> bool {
    crate::iommu::isolates(crate::iommu::DmaDev::of(d)) && crate::iommu::ir::active()
}

/// A device of [`USER_MODE_ISOLATED`] the kernel can hand to a process.
fn when_isolated(d: &crate::pci::PciDev) -> bool {
    d.class == 0x02 && USER_MODE_ISOLATED.contains(&(d.vendor, d.device)) && !KEEP.load(core::sync::atomic::Ordering::Relaxed) && isolated(d)
}

pub static ALL: &[&dyn Driver] = &[
    &virtio_blk::DRV,
    &virtio_net::DRV,
    &nvme::DRV,
    &virtio_rng::DRV,
    &virtio_gpu::DRV,
    &vmxnet3::DRV,
    &bruecke::DRV,
    &intel_display::DRV,
    &intel_npu::DRV,
    &usb4::DRV,
    &nvidia_display::DRV,
    // WERKSTATT-TREIBER-BEGINN
    &gen_ahci::DRV,
    &gen_sdhci::DRV,
    &gen_bochs_vga::DRV,
    &gen_hda::DRV,
    &gen_iwl::DRV,
    &gen_intel_eth::DRV,
    &gen_ixgbe::DRV,
    &gen_smbus::DRV,
    &gen_xhci::DRV,
    &gen_rtl8139::DRV,
    &gen_rtl8168::DRV,
    &gen_ide::DRV,
    &gen_ac97::DRV,
    // WERKSTATT-TREIBER-ENDE
];
