//! The disks of the computer as the Ultar kernel names them
//! (`kernel/ultar-kern/src/rawpart/platte.rs`): which can be pulled out and which the running
//! system lies on (`/sys/kernel/ultar/platten`), on which of them each place below `/media` lies,
//! and the nodes behind both. What kind of drive a place is on is a question for its disk – never
//! for the file system or for whether it is mounted writable (befund G1, 24.12.2026: the start
//! partition of the built-in disk was listed as a USB drive with "Eject"). Another kernel has no
//! such file: nothing is listed.

use crate::block::Drives;
use crate::medium::Medium;
use std::path::PathBuf;

const LIST: &str = "sys/kernel/ultar/platten";
/// Most lines read.
const MAX: usize = 256;

/// One disk.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct KernelDisk {
    /// The kernel's name of it (`nvme0n1`, `usb0`).
    pub name: String,
    /// Its size in bytes.
    pub bytes: u64,
    /// Bytes of a sector.
    pub sector: u32,
    /// It can be pulled out (a USB drive, a memory card).
    pub removable: bool,
    /// The running system lies on it: its root, its start partition or `/data`.
    pub system: bool,
}

impl KernelDisk {
    /// What kind of drive it is.
    pub fn medium(&self) -> Medium {
        match (self.removable, self.name.starts_with("sd")) {
            (false, _) => Medium::Fixed,
            (true, true) => Medium::Card,
            (true, false) => Medium::Usb,
        }
    }
}

/// Every disk, and where the mounted places lie.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct KernelDisks {
    /// The disks, in the kernel's order.
    pub disks: Vec<KernelDisk>,
    /// Name of a mounted place below `/media`, name of its disk.
    places: Vec<(String, String)>,
}

impl KernelDisks {
    fn parse(text: &str) -> KernelDisks {
        let mut all = KernelDisks::default();
        for line in text.lines().take(MAX) {
            let words: Vec<&str> = line.split(' ').collect();
            match words[..] {
                ["platte", name, bytes, sector, how, whose] => {
                    let numbers = (bytes.parse(), sector.parse());
                    if let (Ok(bytes), Ok(sector)) = numbers {
                        all.disks.push(KernelDisk {
                            name: name.to_owned(),
                            bytes,
                            sector,
                            removable: how == "wechsel",
                            system: whose == "system",
                        });
                    }
                }
                ["ort", place, disk] => all.places.push((place.to_owned(), disk.to_owned())),
                _ => {}
            }
        }
        all
    }

    /// The disk called `name`.
    pub fn disk(&self, name: &str) -> Option<&KernelDisk> {
        self.disks.iter().find(|d| d.name == name)
    }

    /// The disk the place `/media/<place>` lies on and, for a partition of its own, its first
    /// sector: as the kernel says it of a mounted one, else by the name `<disk>-<first sector>`
    /// (ejected, or encrypted and closed).
    pub fn of_place(&self, place: &str) -> Option<(&KernelDisk, Option<u64>)> {
        let cut = place.rsplit_once('-');
        let named = cut.and_then(|(disk, first)| Some((self.disk(disk)?, first.parse().ok()?)));
        if let Some((disk, first)) = named {
            return Some((disk, Some(first)));
        }
        let (_, disk) = self.places.iter().find(|(p, _)| p == place)?;
        Some((self.disk(disk)?, None))
    }

    /// The mounted places that lie on the disk `name`.
    pub fn places_on<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let there = self.places.iter().filter(move |(_, d)| d == name);
        there.map(|(p, _)| p.as_str())
    }
}

impl Drives {
    /// The disks as the kernel lists them (empty under another kernel).
    pub fn kernel_disks(&self) -> KernelDisks {
        let text = std::fs::read_to_string(self.root().join(LIST));
        KernelDisks::parse(&text.unwrap_or_default())
    }

    /// The node of the whole disk `name`; of the system's own disk it shows only the partition
    /// table.
    pub fn disk_node(&self, name: &str) -> PathBuf {
        self.root().join("dev/ultar/platte").join(name)
    }

    /// The node of the partition behind the place `/media/<name>` (read only while it is mounted).
    pub fn place_node(&self, name: &str) -> PathBuf {
        self.root().join("dev/ultar/wechsel").join(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The testing device G1 as it was on 24.12.2026: Ubuntu on the built-in disk, the system on a
    /// stick.
    const G1: &str = "platte nvme0n1 1024209543168 512 fest frei\n\
platte usb0 61530439680 512 wechsel system\n\
platte sd0 31914983424 512 wechsel frei\n\
platte treiberprozess-00-14-0-8086-7e7d 8053063680 512 wechsel frei\n\
kaputt\nplatte x y z fest frei\n\
ort nvme0n1-2048 nvme0n1\nort ubuntu-vg-ubuntu-lv nvme0n1\nort usb0-98304 usb0\n";

    #[test]
    fn the_kind_comes_from_the_disk_and_never_from_the_mount() {
        let all = KernelDisks::parse(G1);
        assert_eq!(all.disks.len(), 4);
        let medium = |place: &str| all.of_place(place).map(|(d, _)| d.medium());
        assert_eq!(medium("nvme0n1-2048"), Some(Medium::Fixed));
        assert_eq!(medium("ubuntu-vg-ubuntu-lv"), Some(Medium::Fixed));
        assert_eq!(medium("usb0-98304"), Some(Medium::Usb));
        assert_eq!(medium("sd0-8192"), Some(Medium::Card));
        let behind = "treiberprozess-00-14-0-8086-7e7d-2048";
        assert_eq!(medium(behind), Some(Medium::Usb));
        assert_eq!(medium("usb7-0"), None, "no such disk");
        // the first sector is known of a partition, not of a logical volume
        let first = |place: &str| all.of_place(place).and_then(|(_, f)| f);
        assert_eq!(first("nvme0n1-2048"), Some(2048));
        assert_eq!(first("ubuntu-vg-ubuntu-lv"), None);
        assert!(all.disk("usb0").unwrap().system && !all.disk("nvme0n1").unwrap().system);
        let on: Vec<&str> = all.places_on("nvme0n1").collect();
        assert_eq!(on, ["nvme0n1-2048", "ubuntu-vg-ubuntu-lv"]);
    }

    #[test]
    fn another_kernel_lists_nothing() {
        let none = Drives::new("/nonexistent").kernel_disks();
        assert!(none.disks.is_empty() && none.of_place("usb0-0").is_none());
    }
}
