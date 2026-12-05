//! What kind of hardware a device is, from its class code – for the device list, where a device
//! without driver package would otherwise be a bare identifier. The kinds are the class names of
//! the driver packages (`net`, `storage`, …) plus kinds no package class exists for.

use ultar_driverpkg::HardwareId;

/// Kind of a PCI function from its 24-bit class code.
fn pci(class: u32) -> &'static str {
    match (class >> 16, (class >> 8) & 0xff, class & 0xff) {
        (0x01, _, _) => "storage",
        (0x02, 0x80, _) => "wifi",
        (0x02, _, _) => "net",
        (0x03, _, _) => "gpu",
        (0x04, _, _) => "audio_out",
        (0x06, _, _) => "bridge",
        (0x08, 0x05, _) => "card_reader",
        (0x0c, 0x03, 0x40) => "thunderbolt",
        (0x0c, 0x03, _) => "usb",
        (0x12, _, _) => "npu",
        // memory, other communication (management engine, serial ports of the chipset), SMBus and
        // other serial buses, signal processing (telemetry): functions of the chipset
        (0x05, _, _) | (0x07, 0x80, _) | (0x0c, 0x05 | 0x80, _) | (0x11, _, _) => "chipset",
        _ => "device",
    }
}

/// Kind of a USB device from its class triple (`0`: defined per interface, unknown here).
fn usb(class: u32) -> &'static str {
    match (class >> 16, (class >> 8) & 0xff, class & 0xff) {
        (0x09, _, _) => "usb_hub",
        (0xe0, 0x01, 0x01) => "bluetooth",
        (0x03, _, _) => "input",
        (0x08, _, _) => "storage",
        (0x0e, _, _) => "camera",
        (0x01, _, _) => "audio_out",
        (0x02, _, _) => "serial",
        _ => "device",
    }
}

/// The kind of a device.
pub fn kind(id: &HardwareId) -> &'static str {
    match id {
        HardwareId::Pci { class, .. } => pci(*class),
        HardwareId::Usb { class, .. } => usb(*class),
        _ => "device",
    }
}

/// `true` for a device the running system has no task for: memory of the chipset, its management
/// and debug channels (other communication) and its telemetry (signal processing). Such a device
/// without driver is not a fault. Other serial buses (class 0c80) are not in the list: beside the
/// flash controller that class holds the I2C controllers a touchpad hangs on.
pub fn unneeded(id: &HardwareId) -> bool {
    let HardwareId::Pci {
        vendor,
        device,
        class,
        ..
    } = id
    else {
        return false;
    };
    matches!(
        (class >> 16, (class >> 8) & 0xff),
        (0x05 | 0x11, _) | (0x07, 0x80)
    ) || spi_flash(*vendor, *device, *class)
}

/// The chipset's SPI controller of the firmware flash: class 0c80 like the I2C controllers, told
/// apart by its identifier. The system never writes the firmware flash, it needs no driver.
/// Intel names it "SPI (flash) Controller" on every platform; the identifiers below are the ones
/// of the platforms the system runs on (list them here as machines are added).
fn spi_flash(vendor: u16, device: u16, class: u32) -> bool {
    const INTEL_SPI: [u16; 8] = [
        0x7723, 0x7e23, 0x51a4, 0x54a4, 0x7a24, 0x43a4, 0xa0a4, 0x02a4,
    ];
    vendor == 0x8086 && class >> 8 == 0x0c80 && INTEL_SPI.contains(&device)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(class: u32) -> HardwareId {
        HardwareId::Pci {
            vendor: 0x8086,
            device: 1,
            class,
            subsys: None,
        }
    }

    #[test]
    fn kinds_of_a_notebook() {
        assert_eq!(kind(&p(0x06_0400)), "bridge");
        assert_eq!(kind(&p(0x0c_0330)), "usb");
        assert_eq!(kind(&p(0x0c_0340)), "thunderbolt");
        assert_eq!(kind(&p(0x02_8000)), "wifi");
        assert_eq!(kind(&p(0x12_0000)), "npu");
        assert_eq!(kind(&p(0x01_0802)), "storage");
        let hub = HardwareId::Usb {
            vendor: 1,
            product: 1,
            class: 0x09_0003,
        };
        assert_eq!(kind(&hub), "usb_hub");
    }

    #[test]
    fn only_idle_chipset_functions_need_no_driver() {
        // management engine, shared memory, telemetry
        for class in [0x07_8000, 0x05_0000, 0x11_8000] {
            assert!(unneeded(&p(class)), "{class:#x}");
        }
        // an I2C controller (touchpad) shares its class with the flash controller
        assert!(!unneeded(&p(0x0c_8000)));
        // the firmware flash's SPI controller of the Beelink (Core Ultra 200H) is told apart
        assert!(unneeded(&HardwareId::Pci {
            vendor: 0x8086,
            device: 0x7723,
            class: 0x0c_8000,
            subsys: None
        }));
        // a Wi-Fi card, a fingerprint reader and an unknown device are missing something
        assert!(!unneeded(&p(0x02_8000)));
        assert!(!unneeded(&p(0xff_0000)));
        assert!(!unneeded(&HardwareId::Usb {
            vendor: 1,
            product: 1,
            class: 0
        }));
    }
}
