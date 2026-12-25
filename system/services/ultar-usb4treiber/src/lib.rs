//! The pure parts of the USB4 driver process: which functions it drives, the force-power value the
//! firmware of an integrated host interface expects, the tunnel policy and which lines of the
//! connection manager's log are new. The connection manager itself is the kernel driver's
//! (`ultar-usb4`, tested against a simulated fabric).

use std::collections::VecDeque;
use ultar_usb4::cm::Policy;
use ultar_usb4::consent::Access;
use ultar_usb4::ident;

/// Descriptors per ring (as the kernel driver).
pub const RING_SIZE: u16 = 16;
/// Bytes of BAR 0 the rings and the connection manager use (the kernel driver asks for 256 KiB).
pub const BAR_MIN: u64 = 0x4_0000;
/// Polls for hot plug every this many milliseconds (as the kernel driver).
pub const POLL_MS: u64 = 20;
/// Waits for the firmware of an integrated host interface at most this many steps of 10 ms.
pub const FW_STEPS: u32 = 35;

/// Whether `vendor:device` of class `class` is a USB4 host interface this driver takes.
pub fn takes(vendor: u16, device: u16, class: u32) -> bool {
    ident::matches(vendor, device, class)
}

/// Whether the host interface is integrated into the processor (firmware-ready handshake).
pub fn integrated(vendor: u16, device: u16) -> bool {
    vendor == ident::INTEL && ident::lookup(vendor, device).is_some_and(|m| m.integrated)
}

/// The value of the force-power register that asks the firmware to power up, from its current
/// value `cur` (the kernel driver's: force power and the DMA delay, the rest kept).
pub fn force_value(cur: u32) -> u32 {
    (cur & 0x00ff_ffff) | ident::FORCE_POWER | ident::DMA_DELAY
}

/// Whether the firmware-ready register reports ready.
pub fn ready(v: u32) -> bool {
    v & ident::FW_READY != 0
}

/// The tunnels a process sets up: USB3 and DisplayPort. No PCIe tunnels: they give a device behind
/// the cable DMA into the machine and need the kernel's PCI scan – they stay with the kernel driver.
pub fn policy() -> Policy {
    Policy {
        usb3: true,
        pcie: Access::Never,
        dp: true,
    }
}

/// The lines of `log` after the first `seen` (the log may have dropped old lines meanwhile).
pub fn new_lines(log: &VecDeque<String>, seen: usize) -> impl Iterator<Item = &String> {
    log.iter().skip(seen.min(log.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_power_keeps_the_low_bits_and_sets_the_handshake() {
        let v = force_value(0xab00_1234);
        assert_eq!(v & 0x00ff_ffff, 0x1234 | ident::FORCE_POWER);
        assert_eq!(v >> 24, 0x22);
        assert!(ready(ident::FW_READY) && !ready(0x7fff_ffff));
    }

    #[test]
    fn takes_usb4_host_interfaces_and_no_pcie_tunnels() {
        assert!(takes(0x8086, 0x7ec2, ident::CLASS_USB4_NHI));
        assert!(takes(0x1234, 0x5678, ident::CLASS_USB4_NHI));
        assert!(
            !takes(0x1234, 0x5678, 0x0c_0330),
            "an xHCI is no host interface"
        );
        assert!(integrated(0x8086, 0x7ec2));
        assert!(!integrated(0x1234, 0x7ec2));
        let p = policy();
        assert!(p.usb3 && p.dp && p.pcie == Access::Never);
    }

    #[test]
    fn new_lines_survive_a_shorter_log() {
        let log: VecDeque<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(new_lines(&log, 1).count(), 2);
        assert_eq!(new_lines(&log, 9).count(), 0);
    }
}
