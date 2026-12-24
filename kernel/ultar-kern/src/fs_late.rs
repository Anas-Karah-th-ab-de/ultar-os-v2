//! File systems of disks that appear after the start: a disk behind a driver process
//! (`svcdev/pci/block.rs`) is announced when its driver runs, long after [`super::mount`] looked
//! at the disks. Its file systems are mounted below `/media`, read only like those of any disk
//! that is not the system's own – writable on a removable drive (`fs_rw`). A stick that is pulled out goes
//! from the list ([`poll`]), `umount` takes one away before ([`unmount`]), `mount` brings it back
//! ([`mount_again`]; OFFEN-PLAN 9.10d). Never called from the driver's own thread: the probing reads the
//! disk, and those reads wait for the driver.

use super::{fs_exfat, fs_ntfs, gpt_entry_size_ok, le32, rd, try_fat, Mnt, MOUNTS};
use crate::driver::BLOCK;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};

/// Disks looked at so far (the start's `mount` saw all that were there).
static SEEN: AtomicUsize = AtomicUsize::new(usize::MAX);

/// Notes how many disks the start saw.
pub fn seen_at_start() {
    SEEN.store(BLOCK.lock().len(), Ordering::Relaxed);
}

/// First sectors of the partitions of `disk` (GPT, else an MBR table: most USB sticks), and 0 for a
/// file system on the whole disk.
fn starts(disk: usize) -> Vec<(u64, u64)> {
    let mut out = vec![(0, 0)];
    let Some(h) = rd(disk, 1, 1).filter(|h| &h[0..8] == b"EFI PART") else {
        out.extend(mbr(disk));
        return out;
    };
    let (lba, cnt, esz) = (le32(&h, 72) | le32(&h, 76) << 32, le32(&h, 80).min(128) as usize, le32(&h, 84) as usize);
    let Some(table) = Some(esz).filter(|e| gpt_entry_size_ok(*e)).and_then(|e| rd(disk, lba, (cnt * e).div_ceil(512))) else { return out };
    for e in table.chunks_exact(esz).take(cnt).filter(|e| e[..16].iter().any(|&x| x != 0)) {
        let (first, last) = (le32(e, 32) | le32(e, 36) << 32, le32(e, 40) | le32(e, 44) << 32);
        out.push((first, (last + 1).saturating_sub(first)));
    }
    out
}

/// The primary partitions of an MBR in sector 0 (`0x55aa`), without empty, protective (`0xee`) and
/// extended (`0x05`, `0x0f`, `0x85`) entries.
fn mbr(disk: usize) -> Vec<(u64, u64)> {
    let Some(s) = rd(disk, 0, 1).filter(|s| s.len() >= 512 && s[510] == 0x55 && s[511] == 0xaa) else { return Vec::new() };
    mbr_entries(&s[446..510])
}

/// `(first sector, sectors)` of the four entries of an MBR table (64 bytes).
pub fn mbr_entries(table: &[u8]) -> Vec<(u64, u64)> {
    table
        .chunks_exact(16)
        .filter(|e| !matches!(e[4], 0x00 | 0xee | 0x05 | 0x0f | 0x85))
        .map(|e| (le32(e, 8), le32(e, 12)))
        .filter(|&(first, n)| first != 0 && n != 0)
        .collect()
}

/// From the kernel's polling path: mounts the file systems of a disk that a driver process announced
/// (a USB stick behind `ultar-usbtreiber`) – not on a thread of such a driver, whose own read would
/// wait for itself. Lines go to the kernel log.
pub fn poll() {
    drop_pulled();
    let n = BLOCK.try_lock().map(|b| b.len());
    let seen = SEEN.load(Ordering::Relaxed);
    if seen == usize::MAX || n.is_none_or(|n| n <= seen) || crate::svcdev::pci::block::on_driver() {
        return;
    }
    for l in mount_late() {
        crate::kprintln!("{l}");
    }
}

/// The file system at sector `p` of `disk`: the mount, its type and how it is mounted. A removable drive's
/// is written (`fs_rw::removable`).
fn probe(disk: usize, p: u64, sectors: u64) -> Option<(Mnt, &'static str, &'static str)> {
    if let Some(x) = crate::ext4::Ext4::probe(disk, p) {
        let rw = super::fs_rw::removable(disk) && x.open_rw();
        return Some((Mnt::Ext4(x, rw), "ext4", if rw { "writable" } else { "nur lesen" }));
    }
    if let Some((x, kind, repaired)) = super::fs_rw::Rw::probe(disk, p) {
        return Some((Mnt::Rw(x), kind, if repaired { "writable, repaired" } else { "writable" }));
    }
    if let Some(f) = try_fat(disk, p) {
        return Some((Mnt::Fat(f), "FAT", "nur lesen"));
    }
    if let Some(x) = fs_exfat::Exfat::probe(disk, p) {
        return Some((Mnt::Exfat(x), "exFAT", "nur lesen"));
    }
    fs_ntfs::Ntfs::probe(disk, p, sectors).map(|x| (Mnt::Ntfs(x), "NTFS", "nur lesen"))
}

/// The name of `disk` as the mount places use it.
fn place_name(disk: usize) -> Option<String> {
    BLOCK.lock().get(disk).map(|d| d.name().replace([' ', ':', '.'], "-"))
}

/// The disk a mount lies on.
fn disk_of(m: &Mnt) -> Option<usize> {
    match m {
        Mnt::Fat(f) => Some(f.disk),
        Mnt::Ext4(x, _) => Some(x.disk),
        Mnt::Exfat(x) => Some(x.disk()),
        Mnt::Ntfs(x) => Some(x.disk()),
        Mnt::Rw(x) => Some(x.disk()),
        Mnt::Gone => None,
    }
}

/// Places whose drive was taken out: nothing may be stored below them (it would land in memory and look
/// stored) until a drive is there again.
static LOST: spin::Mutex<Vec<String>> = spin::Mutex::new(Vec::new());

fn lost(at: &str) {
    crate::heap::kernel(|| {
        let mut l = LOST.lock();
        if !l.iter().any(|p| p == at) {
            l.push(String::from(at));
        }
    });
}

/// Whether `path` lies on a drive that was taken out ([`LOST`]).
pub fn taken_out(path: &str) -> bool {
    path.starts_with("/media/") && LOST.lock().iter().any(|p| path == p || path.strip_prefix(p.as_str()).is_some_and(|r| r.starts_with('/')))
}

/// The group of the person's files (`userfiles`, rootfs/etc/ultar/ids.toml): the apps that show them.
pub const FILES_GROUP: u32 = 836;

/// Whether `path` lies on a removable drive without owners of its own (FAT, exFAT) that the kernel writes:
/// it belongs to root and the files group, which writes there (`perm::of`). Before 23.12.2026 only root
/// did, and no app of the person could store anything on a stick.
pub fn persons_drive(path: &str) -> bool {
    let below = |p: &str| path.strip_prefix(p).is_some_and(|r| r.is_empty() || r.starts_with('/'));
    path.starts_with("/media/") && MOUNTS.lock().iter().any(|(p, m)| matches!(m, Mnt::Rw(_)) && below(p))
}

/// Mounts `m` at `at`.
fn put(at: String, m: Mnt) {
    LOST.lock().retain(|p| *p != at);
    MOUNTS.lock().push((at, m));
}

/// A name no path has: what is left of a mount in the list.
const NOWHERE: &str = "\0";

/// `umount` of a drive below `/media` ("eject"): everything on it is on the medium, then it is no longer
/// mounted. `EBUSY` while a file on it is open, `EINVAL` for any other place.
pub fn unmount(at: &str) -> Result<(), i64> {
    const EINVAL: i64 = 22;
    const EBUSY: i64 = 16;
    const EIO: i64 = 5;
    if !at.starts_with("/media/") {
        return Err(-EINVAL);
    }
    if crate::ofile::open_below(at) || crate::bigfile::open_below(at) || crate::filemap::mapped_below(at) {
        return Err(-EBUSY);
    }
    let gone = {
        let mut m = MOUNTS.lock();
        let e = m.iter_mut().find(|(p, _)| p == at).ok_or(-EINVAL)?;
        // (FAT and exFAT are written through with every change)
        if matches!(&e.1, Mnt::Ext4(x, true) if !x.settle()) {
            return Err(-EIO);
        }
        e.0 = String::from(NOWHERE);
        core::mem::replace(&mut e.1, Mnt::Gone)
    };
    drop(gone);
    lost(at);
    crate::kprintln!("[fs] {at}: ausgehaengt");
    Ok(())
}

/// Takes every file system of `disk` below `/media` out of the tree, written out: the drive leaves. `Err`: the place
/// that has to stay (a file is open there, or it belongs to the system).
pub fn eject(disk: usize) -> Result<(), String> {
    let mine = |(p, m): &&(String, Mnt)| disk_of(m) == Some(disk) && p != NOWHERE;
    let places: Vec<String> = MOUNTS.lock().iter().filter(mine).map(|(p, _)| p.clone()).collect();
    places.into_iter().try_for_each(|at| unmount(&at).map_err(|_| at))
}

/// The partition behind the place `/media/<name>` (`<disk>-<sector>`): disk, first sector, sectors (0: the
/// whole disk). Only what the drive's own table names.
pub fn place(name: &str) -> Option<(usize, u64, u64)> {
    let (disk, start) = name.rsplit_once('-')?;
    let start: u64 = start.parse().ok()?;
    let disks = BLOCK.lock().len();
    // (a drive that was pulled keeps its number, and the next one of its driver may have its name)
    let there = |d: &usize| BLOCK.lock().get(*d).is_some_and(|b| !b.gone());
    let disk = (0..disks).find(|d| place_name(*d).as_deref() == Some(disk) && there(d))?;
    let (first, sectors) = starts(disk).into_iter().find(|s| s.0 == start)?;
    Some((disk, first, sectors))
}

/// Whether a file system of `disk` is mounted.
pub fn mounted_on(disk: usize) -> bool {
    MOUNTS.lock().iter().any(|(_, m)| disk_of(m) == Some(disk))
}

/// `mount` of a drive that was ejected and is still put in: `/media/<disk>-<sector>`, as it was.
pub fn mount_again(at: &str) -> Result<(), i64> {
    const EBUSY: i64 = 16;
    const ENODEV: i64 = 19;
    let name = at.strip_prefix("/media/").ok_or(-ENODEV)?;
    // (its file system is being replaced, `rawpart/wechsel.rs`)
    if MOUNTS.lock().iter().any(|(p, _)| p == at) || crate::rawpart::wechsel::held(name) {
        return Err(-EBUSY);
    }
    let (disk, p, sectors) = place(name).ok_or(-ENODEV)?;
    let (m, kind, how) = probe(disk, p, sectors).ok_or(-ENODEV)?;
    put(String::from(at), m);
    crate::kprintln!("[fs] {kind} als {at} ({how}, wieder eingehaengt)");
    Ok(())
}

/// `/proc/ultar/ausgeworfen`: the places below `/media` that were ejected and whose drive is still put in
/// ([`mount_again`] brings them back), one name a line. `volumed` learns from it that a drive was pulled out.
pub fn ejected_text() -> String {
    let lost: Vec<String> = LOST.lock().clone();
    let bl = BLOCK.lock();
    let put_in = |at: &str| {
        let disk = at.strip_prefix("/media/").and_then(|n| n.rsplit_once('-')).map(|(d, _)| d)?;
        bl.iter().any(|d| d.name().replace([' ', ':', '.'], "-") == disk && !d.gone()).then_some(())
    };
    let names = lost.iter().filter(|at| put_in(at).is_some()).filter_map(|at| at.strip_prefix("/media/"));
    names.fold(String::new(), |all, n| all + n + "\n")
}

/// Disks that were pulled out so far (`driver::LEFT`) when last looked at.
static PULLED: AtomicUsize = AtomicUsize::new(0);

/// The mounts of disks that were pulled out go: nothing can be read or written there any more.
fn drop_pulled() {
    let left = crate::driver::LEFT.load(Ordering::Acquire);
    if left == PULLED.load(Ordering::Relaxed) {
        return;
    }
    let (Some(mut m), Some(mut bl)) = (MOUNTS.try_lock(), BLOCK.try_lock()) else { return };
    PULLED.store(left, Ordering::Relaxed);
    let mut said = Vec::new();
    let mut gone = Vec::new();
    for (p, mnt) in m.iter_mut() {
        if disk_of(mnt).is_some_and(|d| bl.get_mut(d).is_some_and(|d| d.gone())) {
            said.push(alloc::format!("[fs] {p}: datentraeger abgezogen - ausgehaengt"));
            gone.push(core::mem::replace(mnt, Mnt::Gone));
            lost(p);
            *p = String::from(NOWHERE);
        }
    }
    bl.iter_mut().filter(|d| d.gone()).for_each(|d| d.release());
    drop(bl);
    drop(m);
    drop(gone);
    for l in said {
        crate::kprintln!("{l}");
    }
}

/// Mounts the file systems of the disks that appeared since the last look; the lines to show.
pub fn mount_late() -> Vec<String> {
    let mut said = Vec::new();
    let n = BLOCK.lock().len();
    let from = SEEN.swap(n, Ordering::Relaxed).min(n);
    for disk in from..n {
        let dname = BLOCK.lock()[disk].name().replace([' ', ':', '.'], "-");
        // the opened data partition is `/data` (`attach_data`) and nothing else: a second mount of it showed
        // everything a second time, and as its blocks lay before the changes still in the journal
        if dname == crate::crypt::NAME {
            continue;
        }
        let mut found = 0;
        for (p, sectors) in starts(disk) {
            let at = alloc::format!("/media/{dname}-{p}");
            let Some((m, kind, how)) = probe(disk, p, sectors) else { continue };
            said.push(alloc::format!("[fs] {kind} auf {dname}:{p} als {at} ({how}, nachtraeglich)"));
            put(at, m);
            found += 1;
        }
        if found == 0 {
            said.push(alloc::format!("[fs] {dname}: kein bekanntes dateisystem"));
        }
    }
    said
}
