//! `/dev/ultar/wechsel/<name>`: a partition as a raw node, so that the drive service can give a removable drive a new
//! file system (OFFEN-PLAN 9.9d) and read the label of any (G1, 24.12.2026). Rules:
//! * a node exists for every place below `/media` that is mounted, that was ejected (`fs_late::unmount`) and whose
//!   drive is still put in, and for an encrypted partition that waits for its passphrase (`crypt_laufwerk.rs`: the
//!   service reads its header there); `<name>` is that place's name. Never of a disk of the installer;
//! * open: the right `mount` **and** the drive service's own user ([`VOLUMED_ID`]) – not root, no group;
//!   once at a time (`EBUSY`);
//! * for writing only what is not mounted (`EBUSY`), on a drive that can be pulled (`fs_rw::removable`) and that the
//!   system did not start from (`EROFS`);
//! * while it is open the place is not mounted again (`EBUSY` from [`held`]), so nobody writes a file system
//!   that is being replaced; a drive with another mounted partition is refused as a whole-disk node;
//! * reads and writes end at the partition, and at the drive's last sector if its table claims more.

use super::{Part, RawFd, EACCES, EBUSY, ENOENT, EROFS};
use crate::crypt_laufwerk;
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

/// Whether something is mounted at `/media/<name>`.
fn mounted(name: &str) -> bool {
    crate::fs::fs_late::places().iter().any(|(p, _)| p == name)
}

/// Whether `name` is a place this module has a node for: mounted, ejected, or encrypted and closed.
fn known(name: &str) -> bool {
    mounted(name) || crypt_laufwerk::locked(name) || crate::fs::fs_late::ejected_text().lines().any(|n| n == name)
}

/// Names of the nodes.
pub fn names() -> Vec<String> {
    let mut names: Vec<String> = crate::fs::fs_late::places().into_iter().map(|(p, _)| p).collect();
    names.extend(crypt_laufwerk::locked_names());
    names.extend(crate::fs::fs_late::ejected_text().lines().map(String::from));
    names.sort_unstable();
    names.dedup();
    names.retain(|n| part(n).is_some());
    names
}

/// The node for `/dev/<rest>`, if it exists.
pub fn node(rest: &str) -> Option<&'static str> {
    let name = rest.strip_prefix(DIR)?.strip_prefix('/')?;
    (known(name) && part(name).is_some()).then_some(DIR)
}

/// Whether `disk` may be written through its nodes.
fn writable(disk: usize) -> bool {
    crate::fs::fs_rw::removable(disk) && super::boot_disk() != Some(disk)
}

/// The partition behind the place `/media/<name>`.
fn part(name: &str) -> Option<Part> {
    let (disk, first, sectors) = crate::fs::fs_late::place(name)?;
    if super::offered(disk) {
        return None;
    }
    let bl = BLOCK.lock();
    let dev = bl.get(disk).filter(|d| !d.gone())?;
    let room = dev.sectors().checked_sub(first).filter(|&r| r > 0)?;
    // (0: a file system on the whole drive, without a partition table)
    let sectors = if sectors == 0 { room } else { sectors.min(room) };
    Some(Part { disk, first, sectors, sector_size: dev.sector_size(), name: "" })
}

/// Whether the place `/media/<name>` is being written or read through its node.
pub fn held(name: &str) -> bool {
    OPEN.lock().iter().any(|(n, fd)| n == name && fd.strong_count() > 0)
}

/// Whether any partition of `disk` is.
pub fn held_on(disk: usize) -> bool {
    OPEN.lock().iter().any(|(_, fd)| fd.upgrade().is_some_and(|fd| fd.part.disk == disk))
}

/// Opens the node `dev` (the path below `/dev/`).
pub fn open(dev: &str, write: bool, mount_right: bool) -> Result<FdKind, i64> {
    if !mount_right || crate::cred::current().euid() != VOLUMED_ID {
        return Err(-EACCES);
    }
    let name = dev.strip_prefix(DIR).and_then(|r| r.strip_prefix('/')).ok_or(-ENOENT)?;
    if !known(name) {
        return Err(-ENOENT);
    }
    let part = part(name).ok_or(-ENOENT)?;
    if write && !writable(part.disk) {
        return Err(-EROFS);
    }
    if write && (mounted(name) || super::platte::held(part.disk)) {
        return Err(-EBUSY);
    }
    if write && part.first == 0 && crate::fs::fs_late::mounted_on(part.disk) {
        return Err(-EBUSY);
    }
    crate::heap::kernel(|| {
        let mut open = OPEN.lock();
        open.retain(|(_, fd)| fd.strong_count() > 0);
        if open.iter().any(|(n, _)| n == name) {
            return Err(-EBUSY);
        }
        let fd = Arc::new(RawFd { part, write, whole: false, pos: Mutex::new(0) });
        open.push((String::from(name), Arc::downgrade(&fd)));
        Ok(FdKind::RawPart(fd))
    })
}
