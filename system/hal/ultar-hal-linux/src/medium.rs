//! What kind of drive a partition lies on: one the person can pull out (a USB drive, a
//! memory card) or a disk built into the computer.
//!
//! Linux says it in `sys/block/<disk>/removable` ([`crate::block`]); the Ultar kernel has no
//! such file. It mounts the file systems it finds itself below `/media/<disk>-<start>`,
//! where `<disk>` is the name its driver gave the block device: `usb<n>` (xHCI mass
//! storage), `sd<n>` (SD card reader), `nvme<n>n1`, `sata<n>`, `vd<x>` or a logical volume
//! (`<group>-<volume>`). The bus is read from that name.

/// The kind of drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Medium {
    /// A drive on USB.
    Usb,
    /// A memory card (SD).
    Card,
    /// A disk built into the computer (NVMe, SATA, virtual disk, logical volume).
    Fixed,
}

impl Medium {
    /// Can be pulled out.
    pub fn removable(self) -> bool {
        self != Medium::Fixed
    }

    /// A partition Linux lists below `sys/block`: `fixed` from its `removable` file;
    /// a removable `mmcblk` disk is a card, any other one a USB drive.
    pub fn of_linux(device: &str, fixed: bool) -> Medium {
        if fixed {
            Medium::Fixed
        } else if device.starts_with("mmcblk") {
            Medium::Card
        } else {
            Medium::Usb
        }
    }

    /// A drive the Ultar kernel mounted itself as `/media/<name>` (`<disk>-<start sector>`).
    /// Removable are the names its USB and SD drivers give and `ext<n>`, a drive put into a
    /// hot-plug slot or a dock while the system ran; everything else (NVMe, SATA, virtual
    /// disks, logical volumes, unknown names) counts as built in.
    pub fn of_kernel_mount(name: &str) -> Medium {
        let disk = name.rsplit_once('-').map_or(
            name,
            |(disk, start)| {
                if numeric(start) {
                    disk
                } else {
                    ""
                }
            },
        );
        let outside = ["usb", "ext"];
        if outside
            .iter()
            .any(|k| disk.strip_prefix(k).is_some_and(numeric))
        {
            Medium::Usb
        } else if disk.strip_prefix("sd").is_some_and(numeric) {
            Medium::Card
        } else {
            Medium::Fixed
        }
    }
}

fn numeric(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_disks_of_the_ultar_kernel_are_not_removable() {
        for name in [
            "nvme0n1-2048",
            "nvme0n1-220364800",
            "nvme1n1-2048",
            "nvme1n1-233676800",
            "sata0-2048",
            "vda-2048",
            "vg0-home",
            "usbdata-home",
            "sd-card",
            "",
        ] {
            let medium = Medium::of_kernel_mount(name);
            assert_eq!(medium, Medium::Fixed, "{name}");
            assert!(!medium.removable(), "{name}");
        }
    }

    #[test]
    fn usb_drives_and_cards_of_the_ultar_kernel_are_removable() {
        assert_eq!(Medium::of_kernel_mount("usb0-0"), Medium::Usb);
        assert_eq!(Medium::of_kernel_mount("usb12-2048"), Medium::Usb);
        assert_eq!(Medium::of_kernel_mount("ext0-2048"), Medium::Usb);
        assert_eq!(Medium::of_kernel_mount("ext-2048"), Medium::Fixed);
        assert_eq!(Medium::of_kernel_mount("ext4-disk-0"), Medium::Fixed);
        assert_eq!(Medium::of_kernel_mount("sd1-8192"), Medium::Card);
        assert!(Medium::of_kernel_mount("usb0-2048").removable());
    }

    #[test]
    fn linux_says_it_in_sysfs() {
        assert_eq!(Medium::of_linux("sdb1", false), Medium::Usb);
        assert_eq!(Medium::of_linux("mmcblk0p1", false), Medium::Card);
        assert_eq!(Medium::of_linux("nvme0n1p3", true), Medium::Fixed);
        assert_eq!(Medium::of_linux("sda3", true), Medium::Fixed);
    }
}
