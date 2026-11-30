//! Which PCI functions are USB4 host interfaces.
//!
//! Every USB4 host interface has the class code 0x0c0340. Intel's integrated ones (in the
//! processor) also need the firmware-ready handshake in PCI configuration space before the rings
//! work ([`FW_READY_REG`], [`FORCE_POWER_REG`]).

/// PCI vendor id of Intel.
pub const INTEL: u16 = 0x8086;

/// PCI class code (class, subclass, interface) of a USB4 host interface.
pub const CLASS_USB4_NHI: u32 = 0x0c_0340;

/// Intel integrated: PCI configuration register with the firmware-ready bit 31.
pub const FW_READY_REG: u16 = 0xc8;
/// Intel integrated: PCI configuration register with the force-power bit 1 and the DMA delay
/// (31:24).
pub const FORCE_POWER_REG: u16 = 0xdc;
/// [`FW_READY_REG`]: firmware ready.
pub const FW_READY: u32 = 1 << 31;
/// [`FORCE_POWER_REG`]: force power on.
pub const FORCE_POWER: u32 = 1 << 1;
/// [`FORCE_POWER_REG`]: DMA delay the firmware expects with force power.
pub const DMA_DELAY: u32 = 0x22 << 24;

/// A known host interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Model {
    /// PCI device id.
    pub device: u16,
    /// Name for reports.
    pub name: &'static str,
    /// Integrated into the processor (firmware-ready handshake).
    pub integrated: bool,
}

/// Intel host interfaces this driver knows by id.
pub const MODELS: &[Model] = &[
    Model {
        device: 0x7ec2,
        name: "Core Ultra 200H USB4 NHI0",
        integrated: true,
    },
    Model {
        device: 0x7ec3,
        name: "Core Ultra 200H USB4 NHI1",
        integrated: true,
    },
    Model {
        device: 0x7eb2,
        name: "Core Ultra (Meteor Lake-M) USB4 NHI0",
        integrated: true,
    },
    Model {
        device: 0xa833,
        name: "Core Ultra 200V USB4 NHI0",
        integrated: true,
    },
    Model {
        device: 0xa834,
        name: "Core Ultra 200V USB4 NHI1",
        integrated: true,
    },
    Model {
        device: 0x463e,
        name: "Alder Lake USB4 NHI0",
        integrated: true,
    },
    Model {
        device: 0x466d,
        name: "Alder Lake USB4 NHI1",
        integrated: true,
    },
    Model {
        device: 0x9a1b,
        name: "Tiger Lake USB4 NHI0",
        integrated: true,
    },
    Model {
        device: 0x9a1d,
        name: "Tiger Lake USB4 NHI1",
        integrated: true,
    },
];

/// The model for a device id.
pub fn lookup(vendor: u16, device: u16) -> Option<Model> {
    if vendor != INTEL {
        return None;
    }
    MODELS.iter().copied().find(|m| m.device == device)
}

/// Whether this PCI function is a USB4 host interface the driver takes.
pub fn matches(vendor: u16, device: u16, class: u32) -> bool {
    lookup(vendor, device).is_some() || class & 0x00ff_ffff == CLASS_USB4_NHI
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn beelink_host_interfaces() {
        assert!(matches(0x8086, 0x7ec2, 0x0c0340));
        assert!(matches(0x8086, 0x7ec3, 0x0c0340));
        assert!(lookup(0x8086, 0x7ec2).unwrap().integrated);
        // the xHCI next to it is not one
        assert!(!matches(0x8086, 0x7ec0, 0x0c0330));
        // an unknown host interface by class
        assert!(matches(0x1234, 0x5678, 0x0c0340));
        assert!(lookup(0x1234, 0x7ec2).is_none());
    }
}
