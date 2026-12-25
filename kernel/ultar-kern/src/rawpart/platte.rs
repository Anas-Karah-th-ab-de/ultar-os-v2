//! The disks as a whole, for the drive service (OFFEN-PLAN 9.9a, 9.9c).
//!
//! `/sys/kernel/ultar/platten` ([`text`]) says what only the kernel knows, one line each:
//! * `platte <name> <bytes> <bytes of a sector> <wechsel|fest> <frei|system>` – whether it can be pulled out, and whether
//!   the running system lies on it (its root, its start partition, `/data`);
//! * `ort <name> <platte>` – a file system mounted below `/media` and the disk it lies on (also in a logical or an
//!   encrypted volume).
//!
//! `/dev/ultar/platte/<name>` ([`open`]) is the disk itself. Rules:
//! * open: the right `mount` **and** the drive service's own user – not root, no group; never a disk of the installer;
//! * of the system's own disk only the first [`TABLE`] sectors are there (its partition table), and only to read;
//! * writing: nothing of the disk is mounted or open as a partition's node, one writer at a time (`EBUSY`); while it is
//!   open nothing of the disk is mounted ([`held`]);
//! * the table is read anew when the service says so ([`BLKRRPART`], after its writer is closed): the file systems found
//!   are mounted as if the disk had just been put in;
//! * [`PFLEGE`]: what the drive says about itself and the commands to erase itself – from a short list the kernel builds
//!   itself (`ultar_ringe::pflege`), never a command from outside; erasing needs the writer.

use super::wechsel::VOLUMED_ID;
use super::{Part, RawFd, EACCES, EBADF, EBUSY, EFAULT, EINVAL, EIO, ENOENT, EROFS};
use crate::driver::BLOCK;
use crate::fs::fs_late;
use crate::proc::FdKind;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use spin::Mutex;
use ultar_ringe::pflege::NvmeArt;

/// Directory of the nodes below `/dev/`.
pub const DIR: &str = "ultar/platte";
/// Sectors of the system's own disk that are shown: protective MBR, GPT header and entries.
const TABLE: u64 = 64;
/// Read the partition table again (as on Linux).
const BLKRRPART: u64 = 0x125f;
/// A maintenance command; argument: user address of `[command, kind, buffer, bytes]` (`u64` each). Answers the bytes put
/// into the buffer, or for [`Pflege::Stand`] 1 while the drive still erases itself and 0 when it is done.
const PFLEGE: u64 = 0x5550_4340;
const EOPNOTSUPP: i64 = 95;

/// What a drive may be asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pflege {
    /// Who it is and what it can do (NVMe Identify Controller, 4096 bytes; ATA IDENTIFY, 512 bytes).
    Kennung,
    /// Its name space (NVMe Identify Namespace, 4096 bytes).
    Raum,
    /// Its health (NVMe SMART log, 512 bytes; ATA SMART data and the two bytes of its verdict, 514 bytes).
    Gesundheit,
    /// How far a Sanitize is (NVMe log 81h, 512 bytes).
    Saeuberung,
    /// Begin to erase itself.
    Loeschen(Art),
    /// Whether that still goes on.
    Stand,
}

/// How a drive erases itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Art {
    Nvme(NvmeArt),
    /// ATA Security Erase; `true`: the enhanced one.
    Ata(bool),
}

impl Pflege {
    fn of(command: u64, kind: u64) -> Option<Pflege> {
        let art = match kind {
            1 => Art::Nvme(NvmeArt::FormatDaten),
            2 => Art::Nvme(NvmeArt::FormatSchluessel),
            3 => Art::Nvme(NvmeArt::BloeckeLoeschen),
            4 => Art::Nvme(NvmeArt::SchluesselVernichten),
            5 => Art::Ata(false),
            6 => Art::Ata(true),
            _ if command != 5 => Art::Ata(false),
            _ => return None,
        };
        Some(match command {
            1 => Pflege::Kennung,
            2 => Pflege::Raum,
            3 => Pflege::Gesundheit,
            4 => Pflege::Saeuberung,
            5 => Pflege::Loeschen(art),
            6 => Pflege::Stand,
            _ => return None,
        })
    }
}

/// The open writers: the disk and the descriptor behind it.
static WRITERS: Mutex<Vec<(usize, Weak<RawFd>)>> = Mutex::new(Vec::new());

/// Whether `disk` is being written as a whole.
pub fn held(disk: usize) -> bool {
    WRITERS.lock().iter().any(|(d, fd)| *d == disk && fd.strong_count() > 0)
}

/// Whether the running system lies on `disk`.
fn system(disk: usize) -> bool {
    super::boot_disk() == Some(disk) || fs_late::system_on(disk)
}

/// The disks there are, by number and name: no views of others, none that was pulled out.
fn disks() -> Vec<(usize, String)> {
    let bl = BLOCK.lock();
    let real = bl.iter().enumerate().filter(|(_, d)| d.beneath().is_none() && !d.gone() && d.sectors() > 0);
    real.map(|(i, d)| (i, fs_late::plain(&d.name()))).collect()
}

/// The list (see above).
pub fn text() -> String {
    let mut out = String::new();
    for (disk, name) in disks() {
        let (bytes, sector) = {
            let bl = BLOCK.lock();
            bl.get(disk).map_or((0, 0), |d| (d.sectors() * d.sector_size() as u64, d.sector_size()))
        };
        let how = if crate::fs::fs_rw::removable(disk) { "wechsel" } else { "fest" };
        let whose = if system(disk) { "system" } else { "frei" };
        out += &alloc::format!("platte {name} {bytes} {sector} {how} {whose}\n");
    }
    for (place, disk) in fs_late::places() {
        out += &alloc::format!("ort {place} {disk}\n");
    }
    out
}

/// Names of the nodes.
pub fn names() -> Vec<String> {
    disks().into_iter().filter(|(d, _)| !super::offered(*d)).map(|(_, n)| n).collect()
}

/// The node for `/dev/<rest>`, if it exists.
pub fn node(rest: &str) -> Option<&'static str> {
    let name = rest.strip_prefix(DIR)?.strip_prefix('/')?;
    names().iter().any(|n| n == name).then_some(DIR)
}

/// Opens the node `dev` (the path below `/dev/`).
pub fn open(dev: &str, write: bool, mount_right: bool) -> Result<FdKind, i64> {
    if !mount_right || crate::cred::current().euid() != VOLUMED_ID {
        return Err(-EACCES);
    }
    let name = dev.strip_prefix(DIR).and_then(|r| r.strip_prefix('/')).ok_or(-ENOENT)?;
    let disk = disks().into_iter().find(|(d, n)| n == name && !super::offered(*d)).ok_or(-ENOENT)?.0;
    let own = system(disk);
    if write && own {
        return Err(-EROFS);
    }
    if write && (fs_late::mounted_on(disk) || super::wechsel::held_on(disk)) {
        return Err(-EBUSY);
    }
    let (all, sector_size) = {
        let bl = BLOCK.lock();
        let d = bl.get(disk).ok_or(-EIO)?;
        (d.sectors(), d.sector_size())
    };
    let sectors = if own { all.min(TABLE) } else { all };
    crate::heap::kernel(|| {
        let mut writers = WRITERS.lock();
        writers.retain(|(_, fd)| fd.strong_count() > 0);
        if write && writers.iter().any(|(d, _)| *d == disk) {
            return Err(-EBUSY);
        }
        let part = Part { disk, first: 0, sectors, sector_size, name: "" };
        let fd = Arc::new(RawFd { part, write, whole: true, pos: Mutex::new(0) });
        if write {
            writers.push((disk, Arc::downgrade(&fd)));
        }
        Ok(FdKind::RawPart(fd))
    })
}

/// `ioctl` on a node of a whole disk; `None`: `fd` is none.
pub fn sys_ioctl(fd: u64, req: u64, arg: u64) -> Option<i64> {
    let r = super::handle(fd).filter(|r| r.whole)?;
    Some(match req {
        BLKRRPART if held(r.part.disk) => -EBUSY,
        BLKRRPART => {
            for line in crate::heap::kernel(|| fs_late::look_again(r.part.disk)) {
                crate::kprintln!("{line}");
            }
            0
        }
        PFLEGE => ask(&r, arg).unwrap_or_else(|e| e),
        _ => return None,
    })
}

fn ask(r: &RawFd, arg: u64) -> Result<i64, i64> {
    let raw = crate::syscall::get(arg, 32).ok_or(-EFAULT)?;
    let word = |i: usize| raw[i * 8..i * 8 + 8].try_into().map_or(0, u64::from_le_bytes);
    let what = Pflege::of(word(0), word(1)).ok_or(-EINVAL)?;
    if matches!(what, Pflege::Loeschen(_)) && !r.write {
        return Err(-EBADF);
    }
    let mut data = crate::trybuf::try_vec(4096).ok_or(-EIO)?;
    let n = {
        let mut bl = BLOCK.lock();
        let dev = bl.get_mut(r.part.disk).filter(|d| !d.gone()).ok_or(-EIO)?;
        dev.pflege(what, &mut data).ok_or(-EOPNOTSUPP)?.map_err(|why| {
            crate::kprintln!("[platte] {}: {what:?}: {why}", dev.name());
            -EIO
        })?
    };
    if what == Pflege::Stand {
        return Ok(n as i64);
    }
    let n = n.min(word(3) as usize);
    if n > 0 && !crate::syscall::put(word(2), &data[..n]) {
        return Err(-EFAULT);
    }
    Ok(n as i64)
}
