//! Names of hardware from the public identifier lists (`usr/share/misc/pci.ids`, `usb.ids`,
//! the format of the PCI ID Project): vendor lines `vvvv  name`, below each its devices as
//! `<tab>dddd  name`. The lists are data files of the system image; a missing or damaged list
//! only means that a device keeps its identifier as name.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

/// Largest identifier list read.
pub const MAX_LIST: u64 = 4 * 1024 * 1024;
/// Longest name taken from a list.
pub const MAX_NAME: usize = 96;

/// The names of the wanted devices: `(vendor, device)` → `"<vendor name> <device name>"`, or the
/// vendor's name alone when the list knows the vendor but not the device.
pub fn names(text: &str, wanted: &[(u16, u16)]) -> BTreeMap<(u16, u16), String> {
    let mut found = BTreeMap::new();
    let mut vendor: Option<(u16, &str)> = None;
    for line in text.lines() {
        if line.starts_with("C ") {
            // the class lists follow the vendors
            break;
        }
        if line.is_empty() || line.starts_with('#') || line.starts_with("\t\t") {
            continue;
        }
        if let Some(rest) = line.strip_prefix('\t') {
            let (Some((v, vendor_name)), Some((id, name))) = (vendor, entry(rest)) else {
                continue;
            };
            if wanted.contains(&(v, id)) {
                found.insert((v, id), clip(&format!("{vendor_name} {name}")));
            }
            continue;
        }
        vendor = entry(line).filter(|(v, _)| wanted.iter().any(|w| w.0 == *v));
        if let Some((v, name)) = vendor {
            for w in wanted.iter().filter(|w| w.0 == v) {
                found.entry(*w).or_insert_with(|| clip(name));
            }
        }
    }
    found
}

/// `dddd  name` → the identifier and the name.
fn entry(line: &str) -> Option<(u16, &str)> {
    let (id, name) = line.split_once("  ")?;
    let name = name.trim();
    if id.len() != 4 || name.is_empty() {
        return None;
    }
    Some((u16::from_str_radix(id, 16).ok()?, name))
}

fn clip(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect()
}

/// Reads the list `file` below `root` and looks the wanted devices up; empty when the list is
/// missing or unreadable.
pub fn lookup(root: &Path, file: &str, wanted: &[(u16, u16)]) -> BTreeMap<(u16, u16), String> {
    if wanted.is_empty() {
        return BTreeMap::new();
    }
    let Ok(list) = std::fs::File::open(root.join("usr/share/misc").join(file)) else {
        return BTreeMap::new();
    };
    let mut bytes = Vec::new();
    if list.take(MAX_LIST).read_to_end(&mut bytes).is_err() {
        return BTreeMap::new();
    }
    names(&String::from_utf8_lossy(&bytes), wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "# comment\n8086  Intel Corporation\n\t272b  Wi-Fi 7 BE200\n\t\t8086 00f4  sub\n\t7d06  Host Bridge\nc0a9  Micron/Crucial Technology\n\t560b  E100 NVMe\nC 00  Unclassified device\n\t272b  not a device\n";

    #[test]
    fn device_vendor_and_unknown() {
        let wanted = [(0x8086, 0x272b), (0xc0a9, 0x0001), (0x1234, 0x0001)];
        let n = names(LIST, &wanted);
        assert_eq!(n[&(0x8086, 0x272b)], "Intel Corporation Wi-Fi 7 BE200");
        // the vendor is known, the device is not
        assert_eq!(n[&(0xc0a9, 0x0001)], "Micron/Crucial Technology");
        assert!(!n.contains_key(&(0x1234, 0x0001)));
    }

    #[test]
    fn damaged_lines_and_long_names_are_harmless() {
        let long = format!("8086  {}\n\tzzzz  x\n\t272b\n", "n".repeat(500));
        let n = names(&long, &[(0x8086, 0x272b)]);
        assert_eq!(n[&(0x8086, 0x272b)].len(), MAX_NAME);
    }

    /// The lists of the system image (`rootfs/usr/share/misc`) are readable and name the devices
    /// of the test machine.
    #[test]
    fn shipped_lists_name_real_devices() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs");
        let pci = lookup(&root, "pci.ids", &[(0x8086, 0x272b), (0xc0a9, 0x560b)]);
        assert!(pci[&(0x8086, 0x272b)].starts_with("Intel Corporation Wi-Fi 7"));
        assert_eq!(
            pci[&(0xc0a9, 0x560b)],
            "Micron/Crucial Technology E100 NVMe PCIe SSD (DRAM-less)"
        );
        let usb = lookup(&root, "usb.ids", &[(0x1c7a, 0x0577)]);
        assert_eq!(
            usb[&(0x1c7a, 0x0577)],
            "LighTuning Technology Inc. Fingerprint Sensor"
        );
    }

    #[test]
    fn missing_list_gives_no_names() {
        let dir = std::env::temp_dir().join("ultar-ids-none");
        assert!(lookup(&dir, "pci.ids", &[(1, 1)]).is_empty());
    }
}
