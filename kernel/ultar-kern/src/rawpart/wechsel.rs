//! `/dev/ultar/wechsel/<name>`: a partition of a removable drive as a raw node, so that the drive service can
//! give it a new file system (OFFEN-PLAN 9.9d). Rules:
//! * a node exists only for a place below `/media` that was ejected (`fs_late::unmount`) and whose drive is
//!   still put in; `<name>` is that place's name. Only drives that can be pulled (`fs_rw::removable`), never
//!   the disk the system started from or a disk of the installer;
//! * open: the right `mount` **and** the drive service's own user ([`VOLUMED_ID`]) – not root, no group;
//!   once at a time (`EBUSY`);
//! * while it is open the place is not mounted again (`EBUSY` from [`held`]), so nobody writes a file system
//!   that is being replaced; a drive with another mounted partition is refused as a whole-disk node;
//! * reads and writes end at the partition, and at the drive's last sector if its table claims more.

use super::{Part, RawFd, EACCES, EBUSY, ENOENT};
use crate::driver::BLOCK;
use crate::proc::FdKind;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use spin::Mutex;

/// User id of the drive service (`volumed` in `rootfs/etc/ultar/ids.toml`, service file
/// `rootfs/etc/ultar/services/volumed.toml`).
pub const VOLUMED_ID: u32 = 828;
/// Directory of the nodes below `/dev/`.
pub const DIR: &str = "ultar/wechsel";

/// The open nodes: name of the place below `/media`, the descriptor behind it.
static OPEN: Mutex<Vec<(String, Weak<RawFd>)>> = Mutex::new(Vec::new());

/// Names of the nodes (ejected places whose drive is there and may be written raw).
pub fn names() -> Vec<String> {
    let text = crate::fs::fs_late::ejected_text();
    text.lines().filter(|n| part(n).is_some()).map(String::from).collect()
}

/// The node for `/dev/<rest>`, if it exists.
pub fn node(rest: &str) -> Option<&'static str> {
    let name = rest.strip_prefix(DIR)?.strip_prefix('/')?;
    names().iter().any(|n| n == name).then_some(DIR)
}

/// The partition behind the place `/media/<name>`.
fn part(name: &str) -> Option<Part> {
    let (disk, first, sectors) = crate::fs::fs_late::place(name)?;
    if !crate::fs::fs_rw::removable(disk) || super::boot_disk() == Some(disk) || super::offered(disk) {
        return None;
    }
    let bl = BLOCK.lock();
    let dev = bl.get(disk).filter(|d| !d.gone())?;
    let room = dev.sectors().checked_sub(first).filter(|&r| r > 0)?;
    // (0: a file system on the whole drive, without a partition table)
    let sectors = if sectors == 0 { room } else { sectors.min(room) };
    Some(Part { disk, first, sectors, sector_size: dev.sector_size(), name: "" })
}

/// Whether the place `/media/<name>` is being written through its node.
pub fn held(name: &str) -> bool {
    OPEN.lock().iter().any(|(n, fd)| n == name && fd.strong_count() > 0)
}

/// Opens the node `dev` (the path below `/dev/`).
pub fn open(dev: &str, write: bool, mount_right: bool) -> Result<FdKind, i64> {
    if !mount_right || crate::cred::current().euid() != VOLUMED_ID {
        return Err(-EACCES);
    }
    let name = dev.strip_prefix(DIR).and_then(|r| r.strip_prefix('/')).ok_or(-ENOENT)?;
    if !names().iter().any(|n| n == name) {
        return Err(-ENOENT);
    }
    let part = part(name).ok_or(-ENOENT)?;
    if part.first == 0 && crate::fs::fs_late::mounted_on(part.disk) {
        return Err(-EBUSY);
    }
    crate::heap::kernel(|| {
        let mut open = OPEN.lock();
        open.retain(|(_, fd)| fd.strong_count() > 0);
        if open.iter().any(|(n, _)| n == name) {
            return Err(-EBUSY);
        }
        let fd = Arc::new(RawFd { part, write, pos: Mutex::new(0) });
        open.push((String::from(name), Arc::downgrade(&fd)));
        Ok(FdKind::RawPart(fd))
    })
}
