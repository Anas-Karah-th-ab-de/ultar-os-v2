//! Logical volumes of LVM2 (Ubuntu's default installation): where they lie on the disk.
//!
//! A partition that holds a *physical volume* has no file system of its own; the file systems
//! lie in *logical volumes* inside it. The reading of the label and of the volume group's text
//! is in `drivers/kernel/lvm`; this module reads the sectors and names the volumes that are one
//! run of sectors on this disk, so `fs.rs` can mount their ext4 read only under
//! `/media/<group>-<volume>`. A volume that lies in several runs becomes a read-only device of
//! its own ([`Runs`]); one on several disks or of another kind (mirror, RAID, thin) is named in
//! the log and left alone. Nothing is ever written.

use crate::driver::{BlockDev, Result, BLOCK};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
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
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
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
        crate::kprintln!(
            "[lvm] physical volume at sector {part}: metadata area of {size} bytes not read"
        );
        return found;
    }
    let text = read(
        dev,
        part + offset / disk::SECTOR,
        (size / disk::SECTOR) as usize,
    )
    .and_then(|area| disk::text(&area));
    let Some(group) = text.as_deref().and_then(Group::parse) else {
        crate::kprintln!("[lvm] physical volume at sector {part}: the volume group's description was not understood");
        return found;
    };
    for volume in &group.volumes {
        let name = alloc::format!("{}-{}", plain(&group.name), plain(&volume.name));
        let Some(runs) = group.runs_on(volume, &label.id) else {
            crate::kprintln!("[lvm] {name}: not in plain pieces on this disk alone – not shown");
            continue;
        };
        let sectors: u64 = runs.iter().map(|r| r.1).sum();
        // one run: the file system simply starts there; several: a device that joins them
        let (on, first) = match runs[..] {
            [(_, _, first)] => (dev, part + first),
            _ => (join(&name, dev, part, runs.clone(), sectors), 0),
        };
        match crate::ext4::Ext4::probe(on, first) {
            Some(x) => {
                crate::kprintln!(
                    "[lvm] {name}: {} MiB in {} run(s), ext4",
                    sectors / 2048,
                    runs.len()
                );
                found.push((alloc::format!("/media/{name}"), x));
            }
            None => crate::kprintln!(
                "[lvm] {name}: {} MiB in {} run(s), no ext4 – not shown",
                sectors / 2048,
                runs.len()
            ),
        }
    }
    found
}

/// A logical volume in several runs on device `disk`: (first sector in the volume, sectors,
/// first sector on the device), in the order of the volume and without gaps.
pub struct Runs {
    disk: usize,
    runs: Vec<(u64, u64, u64)>,
}

impl Runs {
    /// Reads sectors of the volume from the device beneath, run by run.
    pub fn read(
        &self,
        bl: &mut [Box<dyn BlockDev>],
        mut lba: u64,
        mut buf: &mut [u8],
    ) -> Result<()> {
        while !buf.is_empty() {
            let &(from, len, at) = self
                .runs
                .iter()
                .find(|r| lba >= r.0 && lba < r.0 + r.1)
                .ok_or_else(|| String::from("beyond the volume"))?;
            let sectors = ((from + len - lba) as usize).min(buf.len() / 512);
            let (now, later) = buf.split_at_mut(sectors * 512);
            crate::driver::read_dev(bl, self.disk, at + (lba - from), now)?;
            lba += sectors as u64;
            buf = later;
        }
        Ok(())
    }
}

/// The volume in the list of block devices.
struct VolumeDev(String, u64, Arc<Runs>);

impl BlockDev for VolumeDev {
    fn name(&self) -> String {
        self.0.clone()
    }
    fn sectors(&self) -> u64 {
        self.1
    }
    fn read(&mut self, _lba: u64, _buf: &mut [u8]) -> Result<()> {
        Err(String::from("joined volume: read through driver::read_dev"))
    }
    fn runs(&self) -> Option<Arc<Runs>> {
        Some(self.2.clone())
    }
}

/// Puts the joined volume into the list of block devices and returns its number there.
fn join(name: &str, disk: usize, part: u64, runs: Vec<(u64, u64, u64)>, sectors: u64) -> usize {
    let runs = runs
        .into_iter()
        .map(|(from, len, at)| (from, len, part + at))
        .collect();
    let mut list = BLOCK.lock();
    list.push(Box::new(VolumeDev(
        String::from(name),
        sectors,
        Arc::new(Runs { disk, runs }),
    )));
    list.len() - 1
}
