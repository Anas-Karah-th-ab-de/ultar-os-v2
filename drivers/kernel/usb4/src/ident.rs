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
    /// Which of the processor's host interfaces (its ports' tunnels end at root ports `2 * number` and the next one,
    /// [`tunnel_port`]).
    pub number: u8,
}

/// Intel host interfaces this driver knows by id.
pub const MODELS: &[Model] = &[
    Model {
        device: 0x7ec2,
        name: "Core Ultra 200H USB4 NHI0",
        integrated: true,
        number: 0,
    },
    Model {
        device: 0x7ec3,
        name: "Core Ultra 200H USB4 NHI1",
        integrated: true,
        number: 1,
    },
    Model {
        device: 0x7eb2,
        name: "Core Ultra (Meteor Lake-M) USB4 NHI0",
        integrated: true,
        number: 0,
    },
    Model {
        device: 0xa833,
        name: "Core Ultra 200V USB4 NHI0",
        integrated: true,
        number: 0,
    },
    Model {
        device: 0xa834,
        name: "Core Ultra 200V USB4 NHI1",
        integrated: true,
        number: 1,
    },
    Model {
        device: 0x463e,
        name: "Alder Lake USB4 NHI0",
        integrated: true,
        number: 0,
    },
    Model {
        device: 0x466d,
        name: "Alder Lake USB4 NHI1",
        integrated: true,
        number: 1,
    },
    Model {
        device: 0x9a1b,
        name: "Tiger Lake USB4 NHI0",
        integrated: true,
        number: 0,
    },
    Model {
        device: 0x9a1d,
        name: "Tiger Lake USB4 NHI1",
        integrated: true,
        number: 1,
    },
];

/// First ids of the PCIe root ports at the ends of the tunnels (Intel integrated), and the step from one to the next:
/// "Thunderbolt 4 PCI Express Root Port #0" and on. Ports 0 and 1 belong to the USB4 ports of the first host interface, 2 and
/// 3 to those of the second.
const TUNNEL_PORTS: &[[u16; 4]] = &[
    // Core Ultra 100H and 200H
    [0x7ec4, 0x7ec5, 0x7ec6, 0x7ec7],
    // Alder Lake
    [0x466e, 0x463f, 0x462f, 0x461f],
    // Tiger Lake (U, H)
    [0x9a23, 0x9a25, 0x9a27, 0x9a29],
    [0x9a2b, 0x9a2d, 0x9a2f, 0x9a31],
];

/// Which USB4 port's PCIe tunnel ends at this root port, counted over the host interfaces.
pub fn tunnel_port(vendor: u16, device: u16) -> Option<u8> {
    let of = |l: &[u16; 4]| l.iter().position(|d| *d == device);
    TUNNEL_PORTS
        .iter()
        .filter(|_| vendor == INTEL)
        .find_map(of)
        .map(|n| n as u8)
}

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

    #[test]
    fn root_ports_behind_the_usb4_ports() {
        assert_eq!(
            [0x7ec2, 0x7ec3].map(|d| lookup(0x8086, d).unwrap().number),
            [0, 1]
        );
        let ports = [0x7ec4, 0x7ec5, 0x7ec6, 0x7ec7].map(|d| tunnel_port(0x8086, d));
        assert_eq!(ports, [Some(0), Some(1), Some(2), Some(3)]);
        // an ordinary root port of the same machine, and the same number of somebody else
        assert_eq!(
            (tunnel_port(0x8086, 0x7e38), tunnel_port(0x1b36, 0x7ec4)),
            (None, None)
        );
    }
}
