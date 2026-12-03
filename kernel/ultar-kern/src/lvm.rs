//! Logical volumes of LVM2 (Ubuntu's default installation): where they lie on the disk.
//!
//! A partition that holds a *physical volume* has no file system of its own; the file systems
//! lie in *logical volumes* inside it. The reading of the label and of the volume group's text
//! is in `drivers/kernel/lvm`; this module reads the sectors and names the volumes that are one
//! run of sectors on this disk, so `fs.rs` can mount their ext4 read only under
//! `/media/<group>-<volume>`. A volume in several runs, on several disks or of another kind
//! (mirror, RAID, thin) is named in the log and left alone. Nothing is ever written.

use crate::driver::BLOCK;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_lvm::{disk, Group};

/// Largest metadata area read (LVM's default is just under 1 MiB).
const MAX_AREA: u64 = 4 << 20;

fn read(dev: usize, lba: u64, sectors: usize) -> Option<Vec<u8>> {
    let mut b = crate::mem::try_vec(sectors * 512)?;
    crate::driver::read_dev(&mut BLOCK.lock(), dev, lba, &mut b).ok()?;
    Some(b)
}

/// Letters, digits, `.`, `_` and `-` of a name; everything else becomes `_`.
fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect()
}

/// The ext4 file systems in logical volumes of the physical volume that starts at sector
/// `part` of disk `dev`: where to mount each and the opened file system. Empty: no physical
/// volume there, or none of its volumes can be shown.
pub fn ext4_volumes(dev: usize, part: u64) -> Vec<(String, crate::ext4::Ext4)> {
    let mut found = Vec::new();
    let Some(label) = read(dev, part, disk::LABEL_SECTORS).and_then(|b| disk::label(&b)) else {
        return found;
    };
    let (offset, size) = label.metadata;
    if offset % disk::SECTOR != 0 || size > MAX_AREA {
        crate::kprintln!("[lvm] physical volume at sector {part}: metadata area of {size} bytes not read");
        return found;
    }
    let text = read(dev, part + offset / disk::SECTOR, (size / disk::SECTOR) as usize).and_then(|area| disk::text(&area));
    let Some(group) = text.as_deref().and_then(Group::parse) else {
        crate::kprintln!("[lvm] physical volume at sector {part}: the volume group's description was not understood");
        return found;
    };
    for volume in &group.volumes {
        let name = alloc::format!("{}-{}", plain(&group.name), plain(&volume.name));
        let Some((first, sectors)) = group.run_on(volume, &label.id) else {
            crate::kprintln!("[lvm] {name}: not one plain run on this disk – not shown");
            continue;
        };
        match crate::ext4::Ext4::probe(dev, part + first) {
            Some(x) => {
                crate::kprintln!("[lvm] {name}: {} MiB from sector {}, ext4", sectors / 2048, part + first);
                found.push((alloc::format!("/media/{name}"), x));
            }
            None => crate::kprintln!("[lvm] {name}: {} MiB from sector {}, no ext4 – not shown", sectors / 2048, part + first),
        }
    }
    found
}
