//! Where the devices are: `/sys/bus/pci/devices`, by vendor and device or by class.

use crate::Address;
use std::path::Path;

/// The first device `vendor:device` in `/sys/bus/pci/devices`.
pub fn find(vendor: u16, device: u16) -> Option<Address> {
    find_in(Path::new("/sys/bus/pci/devices"), vendor, device)
}

/// Every device `vendor:device` in `/sys/bus/pci/devices`, in address order (the ports of a card
/// with several functions).
pub fn find_all(vendor: u16, device: u16) -> Vec<Address> {
    all_in(Path::new("/sys/bus/pci/devices"), vendor, device)
}

/// Every device of class `class` (`class << 16 | subclass << 8 | interface`, the sysfs file
/// `class`) in `/sys/bus/pci/devices`, in address order.
pub fn find_class(class: u32) -> Vec<Address> {
    class_in(Path::new("/sys/bus/pci/devices"), class)
}

/// Every device of class and subclass `class << 8 | subclass`, whatever its interface byte.
pub fn find_subclass(class: u16) -> Vec<Address> {
    class_where(Path::new("/sys/bus/pci/devices"), |c| {
        c >> 8 == class as u32
    })
}

fn class_in(dir: &Path, class: u32) -> Vec<Address> {
    class_where(dir, |c| c == class)
}

fn class_where(dir: &Path, wanted: impl Fn(u32) -> bool) -> Vec<Address> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|name| {
            let text = std::fs::read_to_string(dir.join(&name).join("class")).ok()?;
            let found = u32::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok()?;
            wanted(found).then(|| Address::parse(&name)).flatten()
        })
        .collect()
}

pub(crate) fn find_in(dir: &Path, vendor: u16, device: u16) -> Option<Address> {
    all_in(dir, vendor, device).into_iter().next()
}

pub(crate) fn all_in(dir: &Path, vendor: u16, device: u16) -> Vec<Address> {
    let hex = |p: &Path| -> Option<u16> {
        let text = std::fs::read_to_string(p).ok()?;
        u16::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok()
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|name| {
            let at = dir.join(&name);
            (hex(&at.join("vendor"))? == vendor && hex(&at.join("device"))? == device)
                .then(|| Address::parse(&name))
                .flatten()
        })
        .collect()
}
