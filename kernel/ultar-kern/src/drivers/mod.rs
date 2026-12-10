//! Alle Treiber des Ultar-Kerns. Die Treiber-Werkstatt trägt erzeugte Treiber zwischen den Markierungen ein.

pub mod bruecke;
pub mod intel_display;
pub mod intel_npu;
pub mod nvidia;
pub mod nvme;
pub mod disk_irq;
pub mod usb4;
pub mod usb4_cmd;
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
mod iwl_ba;
pub mod iwl_boot;
pub mod iwl_ctl;
pub mod iwl_dev;
pub mod iwl_ht;
mod iwl_keys;
pub mod iwl_link;
pub mod iwl_net;
pub mod iwl_fw;
pub mod iwl_trans;
pub mod gen_intel_eth;
pub mod gen_ixgbe;
pub mod gen_smbus;
pub mod gen_xhci;
// WERKSTATT-MODULE-ENDE

use crate::driver::Driver;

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
    // WERKSTATT-TREIBER-ENDE
];
