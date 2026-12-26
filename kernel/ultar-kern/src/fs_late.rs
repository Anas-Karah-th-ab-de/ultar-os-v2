//! File systems of disks that appear after the start: a disk behind a driver process
//! (`svcdev/pci/block.rs`) is announced when its driver runs, long after [`super::mount`] looked
//! at the disks. Its file systems are mounted below `/media`, read only like those of any disk
//! that is not the system's own – writable on a removable drive (`fs_rw`). A stick that is pulled out goes
//! from the list ([`poll`]), `umount` takes one away before ([`unmount`]), `mount` brings it back
//! ([`mount_again`]; OFFEN-PLAN 9.10d). Never called from the driver's own thread: the probing reads the
//! disk, and those reads wait for the driver.

use super::{fs_exfat, fs_ntfs, gpt_entry_size_ok, le32, nur_ram, rd, tmpfs, try_fat, Mnt, MOUNTS, RAM};
use crate::driver::{BlockDev, BLOCK};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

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
    match gpt(disk) {
        Some(parts) => out.extend(parts.into_iter().map(|(first, sectors, _)| (first, sectors))),
        None => out.extend(mbr(disk)),
    }
    out
}

/// The partitions of a GPT: first sector, sectors, attributes. `None`: `disk` has none.
fn gpt(disk: usize) -> Option<Vec<(u64, u64, u64)>> {
    let h = rd(disk, 1, 1).filter(|h| &h[0..8] == b"EFI PART")?;
    let (lba, cnt, esz) = (le32(&h, 72) | le32(&h, 76) << 32, le32(&h, 80).min(128) as usize, le32(&h, 84) as usize);
    let table = Some(esz).filter(|e| gpt_entry_size_ok(*e)).and_then(|e| rd(disk, lba, (cnt * e).div_ceil(512)));
    let Some(table) = table else { return Some(Vec::new()) };
    let used = table.chunks_exact(esz).take(cnt).filter(|e| e[..16].iter().any(|&x| x != 0));
    let part = |e: &[u8]| {
        let (first, last) = (le32(e, 32) | le32(e, 36) << 32, le32(e, 40) | le32(e, 44) << 32);
        (first, (last + 1).saturating_sub(first), le32(e, 48) | le32(e, 52) << 32)
    };
    Some(used.map(part).collect())
}

/// Bit 50 of a partition's attributes: this system made it (`ultar-volumed`, `table.rs`, OFFEN-PLAN 9.9c).
const OWN: u64 = 1 << 50;

/// Whether this system made the partition that begins at sector `p` of `disk`: its file system is written on a
/// built-in disk too, where those of other systems are only read.
pub fn own(disk: usize, p: u64) -> bool {
    gpt(disk).is_some_and(|all| all.iter().any(|(first, _, how)| *first == p && how & OWN != 0))
}

/// The primary partitions of an MBR in sector 0 (`0x55aa`), without empty, protective (`0xee`) and
/// extended (`0x05`, `0x0f`, `0x85`) entries.
pub fn mbr(disk: usize) -> Vec<(u64, u64)> {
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
/// is written, and one this system made (`fs_rw::writable`).
fn probe(disk: usize, p: u64, sectors: u64) -> Option<(Mnt, &'static str, &'static str)> {
    if let Some(x) = crate::ext4::Ext4::probe(disk, p) {
        let rw = super::fs_rw::writable(disk, p) && x.open_rw();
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

/// A disk's name as the mount places use it.
pub fn plain(name: &str) -> String {
    name.replace([' ', ':', '.'], "-")
}

/// The name of `disk` as the mount places use it.
fn place_name(disk: usize) -> Option<String> {
    BLOCK.lock().get(disk).map(|d| plain(&d.name()))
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
    // (another drive that comes to this place has times of its own)
    crate::ftime::forget_tree(at);
    crate::notify::unmounted(at);
}

/// Whether `path` lies on a drive that was taken out ([`LOST`]).
pub fn taken_out(path: &str) -> bool {
    path.starts_with("/media/") && LOST.lock().iter().any(|p| path == p || path.strip_prefix(p.as_str()).is_some_and(|r| r.starts_with('/')))
}

/// `/data` takes nothing: its partition is mounted and only read, or it is there and not mounted – still encrypted, or damaged.
static DATA_SHUT: AtomicBool = AtomicBool::new(false);

/// Whether `/data` takes nothing from now on (`fs::data_mount`, `fs::mount`).
pub fn shut_data(shut: bool) {
    DATA_SHUT.store(shut, Ordering::Release);
}

/// Whether `/data` takes nothing ([`shut_data`]).
pub fn data_shut() -> bool {
    DATA_SHUT.load(Ordering::Acquire)
}

/// Whether nobody may write at `path`: the disk that holds it [takes nothing](takes_nothing) – but for a file of the
/// installation medium, which is written where it lies, and [the folders of init](folder_of_init).
pub fn only_read(path: &str) -> bool {
    takes_nothing(path) && !in_place(path) && !folder_of_init(path)
}

/// Whether ultar-init asks, the first process, about a folder of a service below a `/data` that is without its file system
/// (still encrypted, damaged). It may make them, in memory: a service without its folder ends, and the session that can say
/// what is wrong would not come up. They stay empty – no file is taken there, from nobody ([`takes_nothing`]).
pub fn folder_of_init(path: &str) -> bool {
    let below = path.strip_prefix("/data").is_some_and(|r| r.is_empty() || r.starts_with('/'));
    data_shut() && below && !MOUNTS.lock().iter().any(|(p, _)| p == "/data") && crate::proc::current_group() == 1
}

/// The disk came to `/data` after all: what was made there in memory before ([`folder_of_init`]) goes. One that the disk does
/// not have would stay to be seen, and nothing could be put in it.
pub fn folders_of_init_go() {
    let made: Vec<String> = RAM.lock().range(String::from("/data/")..).map(|(k, _)| k.clone()).take_while(|k| k.starts_with("/data/")).collect();
    for k in made.iter().filter(|k| !nur_ram(k)) {
        tmpfs::discard(k);
    }
}

/// Whether the disk that holds `path` takes nothing: a drive below `/media` that is only read (another system's on a
/// built-in disk, NTFS), a `/data` whose file system cannot be written or was not opened ([`shut_data`]), the start partition
/// (the kernel alone writes it), or any ext4 that stopped because its journal could not be written (`Ext4::stopped`). Nothing
/// is stored there – before 24.12.2026 (a stopped `/data`: 25.12.2026; one that cannot be written, the start partition:
/// 26.12.2026) a program got "stored" for a file in memory, gone at the next start. Only `/` has its layer in memory: the
/// slot's system is sealed. (Asked for every path: elsewhere without a look at the disks until one stopped.)
pub fn takes_nothing(path: &str) -> bool {
    let below = |p: &str| path.strip_prefix(p).is_some_and(|r| r.is_empty() || r.starts_with('/'));
    let data = data_shut() && below("/data");
    if !path.starts_with("/media/") && !data && !below("/boot/efi") && !crate::ext4::any_stopped() || tmpfs::is_private(path) || nur_ram(path) {
        return false;
    }
    let m = MOUNTS.lock();
    if data && !m.iter().any(|(p, _)| p == "/data") {
        return true;
    }
    m.iter().filter(|(p, _)| p == "/" || below(p)).max_by_key(|(p, _)| p.len()).is_some_and(|(p, m)| match m {
        Mnt::Ext4(x, rw) => x.stopped() || !*rw && p != "/",
        Mnt::Rw(_) | Mnt::Gone => false,
        Mnt::Fat(_) | Mnt::Exfat(_) | Mnt::Ntfs(_) => p != "/",
    })
}

/// Whether `path` is a file of the installation medium that is written where it lies (`Fat::in_place`).
fn in_place(path: &str) -> bool {
    let m = MOUNTS.lock();
    let rel = |p: &str| path.strip_prefix(p).filter(|r| r.starts_with('/'));
    m.iter().any(|(p, m)| matches!(m, Mnt::Fat(f) if p != "/" && rel(p).is_some_and(|r| f.in_place(r))))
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
    if crate::ofile::open_below(at) {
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
    crate::crypt_laufwerk::settle();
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

/// Whether device `d` is `disk` or lies on it (an opened encrypted volume, a logical volume in it).
fn on(bl: &[Box<dyn BlockDev>], d: usize, disk: usize) -> bool {
    core::iter::successors(Some(d), |&d| bl.get(d)?.beneath()).take(4).any(|d| d == disk)
}

/// Whether a file system of `disk` is mounted, also in an encrypted volume on it.
pub fn mounted_on(disk: usize) -> bool {
    let m = MOUNTS.lock();
    let bl = BLOCK.lock();
    m.iter().filter_map(|(_, m)| disk_of(m)).any(|d| on(&bl, d, disk))
}

/// Where something of `disk` is mounted below `/media`.
pub fn places_on(disk: usize) -> Vec<String> {
    let m = MOUNTS.lock();
    let bl = BLOCK.lock();
    let there = m.iter().filter(|(p, m)| p.starts_with("/media/") && disk_of(m).is_some_and(|d| on(&bl, d, disk)));
    there.map(|(p, _)| p.clone()).collect()
}

/// Whether the running system lies on `disk`: its root, its start partition or `/data` (also encrypted).
pub fn system_on(disk: usize) -> bool {
    let m = MOUNTS.lock();
    let bl = BLOCK.lock();
    m.iter().filter(|(p, _)| !p.starts_with("/media/")).filter_map(|(_, m)| disk_of(m)).any(|d| on(&bl, d, disk))
}

/// The places below `/media` where something is mounted, each with the name of the disk it lies on (also in a logical
/// or an encrypted volume there).
pub fn places() -> Vec<(String, String)> {
    let m = MOUNTS.lock();
    let bl = BLOCK.lock();
    let below = |d: usize| core::iter::successors(Some(d), |&d| bl.get(d)?.beneath()).take(4).last();
    let of = |(p, m): &(String, Mnt)| {
        let disk = below(disk_of(m)?)?;
        Some((String::from(p.strip_prefix("/media/")?), plain(&bl.get(disk)?.name())))
    };
    m.iter().filter_map(of).collect()
}

/// Mounts what lies in the opened encrypted partition `name` (view `index`, `crypt_laufwerk.rs`): its file system at
/// the partition's own place, else the logical volumes in it. How many mounts that made.
pub fn mount_view(name: &str, index: usize, sectors: u64) -> usize {
    if let Some((m, kind, how)) = probe(index, 0, sectors) {
        let at = alloc::format!("/media/{name}");
        crate::kprintln!("[fs] {kind} in encrypted {name} as {at} ({how})");
        put(at, m);
        return 1;
    }
    let volumes = crate::lvm::ext4_volumes(index, 0);
    let n = volumes.len();
    for (at, x) in volumes {
        crate::kprintln!("[fs] ext4 in a logical volume of encrypted {name} as {at} (read only)");
        put(at, Mnt::Ext4(x, false));
    }
    n
}

/// Takes the mounts of view `index` away (its disk was pulled out while it was opened).
pub fn drop_view(index: usize) {
    let mut m = MOUNTS.lock();
    let bl = BLOCK.lock();
    for (p, mnt) in m.iter_mut().filter(|e| disk_of(&e.1).is_some_and(|d| on(&bl, d, index))) {
        *mnt = Mnt::Gone;
        lost(p);
        *p = String::from(NOWHERE);
    }
}

/// `mount` of a drive that was ejected and is still put in: `/media/<disk>-<sector>`, as it was.
pub fn mount_again(at: &str) -> Result<(), i64> {
    const EBUSY: i64 = 16;
    const ENODEV: i64 = 19;
    const ENOKEY: i64 = 126;
    let name = at.strip_prefix("/media/").ok_or(-ENODEV)?;
    // (its file system is being replaced, `rawpart/wechsel.rs`)
    if MOUNTS.lock().iter().any(|(p, _)| p == at) || crate::rawpart::wechsel::held(name) {
        return Err(-EBUSY);
    }
    let (disk, p, sectors) = place(name).ok_or(-ENODEV)?;
    // (its disk is being changed as a whole, `rawpart/platte.rs`)
    if crate::rawpart::platte::held(disk) {
        return Err(-EBUSY);
    }
    let Some((m, kind, how)) = probe(disk, p, sectors) else {
        // encrypted: only its passphrase opens it (`crypt_laufwerk.rs`)
        if let Some(line) = crate::crypt_laufwerk::found(disk, p, sectors) {
            crate::kprintln!("{line}");
        }
        return Err(if crate::crypt_laufwerk::locked(name) { -ENOKEY } else { -ENODEV });
    };
    crate::crypt_laufwerk::forget(name);
    put(String::from(at), m);
    crate::kprintln!("[fs] {kind} als {at} ({how}, wieder eingehaengt)");
    Ok(())
}

/// `/proc/ultar/ausgeworfen`: the places below `/media` that were ejected and whose drive is still put in
/// ([`mount_again`] brings them back), one name a line. `volumed` learns from it that a drive was pulled out.
pub fn ejected_text() -> String {
    let lost: Vec<String> = LOST.lock().clone();
    // (a partition that was deleted meanwhile is no longer one of the disk's; a file system on the whole disk is
    // none any more once the disk has a table)
    let there = |n: &&str| place(n).is_some_and(|(disk, first, _)| first != 0 || starts(disk).len() == 1);
    let names = lost.iter().filter_map(|at| at.strip_prefix("/media/")).filter(there);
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
    if !crate::crypt_laufwerk::mark_pulled(&bl) {
        return;
    }
    PULLED.store(left, Ordering::Relaxed);
    let dead: Vec<usize> = (0..bl.len()).filter(|&d| bl[d].gone()).collect();
    let mut said = Vec::new();
    let mut gone = Vec::new();
    for (p, mnt) in m.iter_mut() {
        if disk_of(mnt).is_some_and(|d| dead.iter().any(|&g| on(&bl, d, g))) {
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
        let dname = plain(&BLOCK.lock()[disk].name());
        // the opened data partition is `/data` (`attach_data`) and nothing else: a second mount of it showed
        // everything a second time, and as its blocks lay before the changes still in the journal
        if dname == crate::crypt::NAME || BLOCK.lock()[disk].laufwerk().is_some() {
            continue;
        }
        if mount_disk(disk, &dname, &mut said) == 0 {
            said.push(alloc::format!("[fs] {dname}: kein bekanntes dateisystem"));
        }
    }
    said
}

/// Mounts the file systems of `disk` (`dname`: its name in the places) that are not mounted; the lines go to `said`.
/// How many file systems and encrypted partitions were found.
fn mount_disk(disk: usize, dname: &str, said: &mut Vec<String>) -> usize {
    let mut found = 0;
    for (p, sectors) in starts(disk) {
        let at = alloc::format!("/media/{dname}-{p}");
        if MOUNTS.lock().iter().any(|(there, _)| *there == at) {
            continue;
        }
        let Some((m, kind, how)) = probe(disk, p, sectors) else {
            let locked = crate::crypt_laufwerk::found(disk, p, sectors);
            found += usize::from(locked.is_some());
            said.extend(locked);
            continue;
        };
        said.push(alloc::format!("[fs] {kind} auf {dname}:{p} als {at} ({how}, nachtraeglich)"));
        put(at, m);
        found += 1;
    }
    found
}

/// The drive service changed the partition table of `disk` or erased it (`rawpart/platte.rs`; nothing of it is
/// mounted): what it holds now is mounted as if it had just been put in. The lines for the log.
pub fn look_again(disk: usize) -> Vec<String> {
    {
        let _blocks = BLOCK.lock();
        crate::ext4::cache_clear();
    }
    crate::crypt_laufwerk::forget_disk(disk);
    let mut said = Vec::new();
    let Some(dname) = place_name(disk) else { return said };
    mount_disk(disk, &dname, &mut said);
    let volumes = starts(disk).into_iter().filter(|s| s.0 != 0).flat_map(|s| crate::lvm::ext4_volumes(disk, s.0));
    for (at, x) in volumes.collect::<Vec<_>>() {
        if !MOUNTS.lock().iter().any(|(there, _)| *there == at) {
            said.push(alloc::format!("[fs] ext4 in a logical volume as {at} (read only)"));
            put(at, Mnt::Ext4(x, false));
        }
    }
    said
}
