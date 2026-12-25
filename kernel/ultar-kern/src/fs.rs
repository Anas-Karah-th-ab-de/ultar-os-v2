//! Dateisysteme des Ultar-Kerns.
//!
//! - FAT32/FAT16 lesen (lange Dateinamen) – Startpartition `ULTAR-EFI` oder ein ganzer FAT-Datenträger.
//! - Arbeitsspeicher-Schicht: neue/geänderte Dateien landen im RAM (nicht dauerhaft) und überdecken FAT.
//! - Geräte: /dev/null, /dev/zero, /dev/tty, /dev/console, /dev/urandom.
//! Ein Dateibaum: Pfade werden zuerst im RAM, dann auf FAT gesucht.

use crate::driver::BLOCK;
use crate::isolation::tmpfs;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use spin::Mutex;

#[path = "fs_exfat.rs"]
mod fs_exfat;
#[path = "fs_late.rs"]
pub mod fs_late;
pub use fs_late::{
    eject, ejected_text, mount_again, mount_late, persons_drive, poll as late_poll, seen_at_start,
    taken_out, unmount, FILES_GROUP,
};

/// Files written to their disk piece by piece.
#[path = "fs_piece.rs"]
pub mod piece;

#[path = "fs_sync.rs"]
mod fs_sync;
pub use fs_sync::{at_rest, journal_poll, settle_all, sync_all, sync_path};
#[path = "fs_ntfs.rs"]
mod fs_ntfs;
#[path = "fs_rw.rs"]
pub mod fs_rw;
#[path = "fs_turns.rs"]
mod fs_turns;
#[path = "fs_times.rs"]
pub mod times;
pub(crate) use fs_turns::Turns;
#[path = "fs_long.rs"]
mod fs_long;
pub(crate) use fs_long::give_way;
use fs_long::Long;

/// What an entry of a directory is, as `d_type` of `getdents64` says it (the type bits of its mode, `mode >> 12`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Fifo = 1,
    Char = 2,
    Dir = 4,
    Block = 6,
    File = 8,
    Link = 10,
    Socket = 12,
}

impl Kind {
    /// A directory, else a file (file systems without anything else).
    pub fn of(dir: bool) -> Kind {
        if dir {
            Kind::Dir
        } else {
            Kind::File
        }
    }

    /// Of the type bits of a mode.
    pub fn of_mode(mode: u32) -> Kind {
        [
            Kind::Fifo,
            Kind::Char,
            Kind::Dir,
            Kind::Block,
            Kind::Link,
            Kind::Socket,
        ]
        .into_iter()
        .find(|k| *k as u32 == mode >> 12 & 15)
        .unwrap_or(Kind::File)
    }
}

#[derive(Clone)]
pub struct DirEnt {
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    /// The number `stat` gives it, where an ext4 stores one (0: `perm::number` has it).
    pub ino: u64,
}

impl DirEnt {
    pub fn new(name: impl Into<String>, kind: Kind) -> DirEnt {
        DirEnt {
            name: name.into(),
            kind,
            size: 0,
            ino: 0,
        }
    }
}

pub enum Node {
    File(Arc<Vec<u8>>),
    Dir(Vec<DirEnt>),
    Dev(&'static str),
}

struct Fat {
    disk: usize,
    /// First sector of the partition (a removable drive's FAT is opened writable from here).
    part: u64,
    bps: u64,
    spc: u64,
    fat_start: u64,
    data_start: u64,
    root_clus: u32,
    fat32: bool,
    root_start: u64,
    root_secs: u64,
    /// Data clusters of the volume and the free count of FAT32's FSInfo sector (`None`: not there
    /// or not valid – then the FAT is counted when someone asks, `statfs`).
    clusters: u64,
    free_hint: Option<u64>,
    /// The installation medium's `ULTAR-INSTALL` partition: a file there may be overwritten in place
    /// with as many bytes as it has (the remote installation's spec, register N-16); every other
    /// FAT write stays in the RAM layer.
    overwrite: bool,
}

enum Mnt {
    Fat(Fat),
    /// exFAT, read-only (`fs_exfat`)
    Exfat(fs_exfat::Exfat),
    /// NTFS, read-only (`fs_ntfs`)
    Ntfs(fs_ntfs::Ntfs),
    /// ext4; beschreibbar bei Ultar-eigenen Partitionen (ultar-compat, ultar-data) und auf
    /// Wechseldatenträgern (USB, Speicherkarte: `fs_rw::removable`)
    Ext4(crate::ext4::Ext4, bool),
    /// FAT16/FAT32 or exFAT of a removable drive, writable (`fs_rw`, OFFEN-PLAN 9.10c)
    Rw(fs_rw::Rw),
    /// Was taken out or ejected (`fs_late::unmount`): the place in the list stays, open files name the
    /// others by it.
    Gone,
}

/// Einhängepunkte: (Pfad, Dateisystem) – längster passender Pfad gewinnt
static MOUNTS: Turns<Vec<(String, Mnt)>> = Turns::new(Vec::new());

/// This core takes the file systems and never gives them back (test kernels only, `testfehler warten`).
pub fn hold() {
    core::mem::forget(MOUNTS.lock());
}
/// Programme, die `busybox` mitbringt (für /bin/<name> ohne eigene Datei)
static APPLETS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// RAM-Schicht: Pfad → Inhalt; Verzeichnisse als Schlüssel mit abschließendem '/'
pub static RAM: Mutex<BTreeMap<String, Arc<Vec<u8>>>> = Mutex::new(BTreeMap::new());

static FATCACHE: Mutex<(u64, Vec<u8>, usize)> = Mutex::new((0, Vec::new(), 0));

/// Stands for a disk file that could not be read: `open` returns `EIO` (verity.rs, ext4 read errors).
pub const EIO_NODE: &str = "ultar/eio";

const DEVS: [&str; 7] = [
    "null", "zero", "tty", "console", "urandom", "random", "ptmx",
];
/// Geräte für Oberflächenprogramme (nur mit Bildschirm)
const UI_DEVS: [&str; 3] = ["fb0", "input/event0", "input/event1"];

/// Most bytes [`Fat::overwrite`] writes with one request: what the drivers move with one command.
const RUN: usize = 64 << 10;

fn rd(disk: usize, lba: u64, n: usize) -> Option<Vec<u8>> {
    // up to 4 MiB at once: refused memory reads as a failed read
    let mut b = crate::mem::try_vec(n * 512)?;
    let mut bl = BLOCK.lock();
    crate::driver::read_dev(&mut bl, disk, lba, &mut b).ok()?;
    Some(b)
}

// Fields of on-disk records (boot sector, GPT, FAT directory entries): read past the end as 0 (K-07).
fn le16(b: &[u8], o: usize) -> u64 {
    crate::le::u16_at(b, o).map_or(0, u64::from)
}
fn le32(b: &[u8], o: usize) -> u64 {
    crate::le::u32_at(b, o).map_or(0, u64::from)
}

/// Whether a GPT entry size read from a disk can be used: at least the 128 bytes of an entry (name
/// at 56..128), a multiple of 8, at most 4 KiB (UEFI 2.10 §5.3.2; any stick may carry another value).
pub fn gpt_entry_size_ok(esz: usize) -> bool {
    (128..=4096).contains(&esz) && esz.is_multiple_of(8)
}

fn try_fat(disk: usize, part: u64) -> Option<Fat> {
    let b = rd(disk, part, 1)?;
    if b[510] != 0x55 || b[511] != 0xAA {
        return None;
    }
    let bps = le16(&b, 11);
    let spc = b[13] as u64;
    if bps != 512 || spc == 0 || !spc.is_power_of_two() {
        return None;
    }
    let reserved = le16(&b, 14);
    let nfats = b[16] as u64;
    let root_ent = le16(&b, 17);
    let total = if le16(&b, 19) != 0 {
        le16(&b, 19)
    } else {
        le32(&b, 32)
    };
    let fatsz = if le16(&b, 22) != 0 {
        le16(&b, 22)
    } else {
        le32(&b, 36)
    };
    if nfats == 0 || fatsz == 0 {
        return None;
    }
    let root_secs = (root_ent * 32).div_ceil(bps);
    let fat_start = part + reserved;
    let root_start = fat_start + nfats * fatsz;
    let data_start = root_start + root_secs;
    let clusters = total.checked_sub(data_start - part)? / spc;
    if clusters < 4085 {
        return None; // FAT12 nicht unterstützt
    }
    let fat32 = clusters >= 65525;
    // FAT32: FSInfo (lead and struct signatures, free count; 0xffffffff = unknown)
    let free_hint = if fat32 {
        rd(disk, part + le16(&b, 48), 1)
            .filter(|i| le32(i, 0) == 0x4161_5252 && le32(i, 484) == 0x6141_7272)
            .map(|i| le32(&i, 488))
            .filter(|f| *f <= clusters)
    } else {
        None
    };
    Some(Fat {
        disk,
        part,
        bps,
        spc,
        fat_start,
        data_start,
        root_clus: le32(&b, 44) as u32,
        fat32,
        root_start,
        root_secs,
        clusters,
        free_hint,
        overwrite: false,
    })
}

/// The running slot's system partition (on the boot disk), taken out of `exts`, mounted through
/// the verity check (verity.rs). Missing or refused: the start failed (a trial restarts, see
/// bootslot.rs; a regular start keeps the console and says why).
fn take_slot_root(
    exts: &mut Vec<(String, crate::ext4::Ext4, String)>,
    slot: ultar_slots::Slot,
    floor: [Option<Vec<u8>>; 2],
) -> Option<(crate::ext4::Ext4, String)> {
    let name = ultar_slots::layout::system_part(slot);
    let loc = crate::rawpart::locate_sized(name);
    let at = loc.map(|(disk, first, _)| alloc::format!("{}:{first}", BLOCK.lock()[disk].name()));
    let i = exts
        .iter()
        .position(|e| e.0 == name && Some(&e.2) == at.as_ref());
    let (Some(i), Some((disk, first, sectors))) = (i, loc) else {
        crate::bootslot::start_failed(name);
        return None;
    };
    let (_, x, w) = exts.remove(i);
    match crate::verity::open_root(disk, first, sectors, slot, floor) {
        crate::verity::Root::Unverified => Some((x, w)),
        crate::verity::Root::Verified(index) => {
            drop(x);
            match crate::ext4::Ext4::probe(index, 0) {
                Some(v) => Some((v, alloc::format!("{w} (verity)"))),
                None => {
                    crate::bootslot::start_failed("verity: no ext4 behind the verified device");
                    None
                }
            }
        }
        crate::verity::Root::Refused(why) => {
            crate::bootslot::start_failed(why);
            None
        }
    }
}

/// The two copies of the updater's rollback floor on the boot disk's `ultar-data`
/// (`state_dir=/data/ultar/update`); missing (or an encrypted data partition) = `None`.
fn floor_files(exts: &[(String, crate::ext4::Ext4, String)]) -> [Option<Vec<u8>>; 2] {
    let own = crate::rawpart::boot_disk().map(|d| alloc::format!("{}:", BLOCK.lock()[d].name()));
    let Some((_, x, _)) = exts.iter().find(|e| {
        e.0 == ultar_slots::layout::DATA_PART
            && own.as_ref().is_some_and(|o| e.2.starts_with(o.as_str()))
    }) else {
        return [None, None];
    };
    [
        "/ultar/update/state/rollback.a",
        "/ultar/update/state/rollback.b",
    ]
    .map(|p| {
        x.lookup(p)
            .filter(|(_, i)| !i.is_dir() && i.size <= 128)
            .map(|(_, i)| x.read(&i, 128))
    })
}

/// Stands for the name a partition of an MBR does not have; never the system's root.
const MBR_PART: &str = "mbr";

/// Dateisysteme suchen und einhängen: ext4 `ultar-compat` (Ubuntu) als /, `ultar-data` als /data,
/// FAT-Startpartition als /boot/efi – ohne ext4 wird FAT selbst zu /.
pub fn mount() {
    let n = BLOCK.lock().len();
    let mut exts: Vec<(String, crate::ext4::Ext4, String)> = Vec::new();
    let mut installer_platten: Vec<String> = Vec::new();
    let mut fats: Vec<(Fat, String, String)> = Vec::new();
    let mut exfats: Vec<(fs_exfat::Exfat, String)> = Vec::new();
    let mut ntfss: Vec<(fs_ntfs::Ntfs, String)> = Vec::new();
    let mut rws: Vec<(fs_rw::Rw, String, &str, bool)> = Vec::new();
    let mut lukss: Vec<(usize, u64, u64)> = Vec::new();
    let mut volumes: Vec<(String, crate::ext4::Ext4)> = Vec::new();
    // installer mode: only the medium's file systems; the target disks stay unmounted (they are
    // written as a whole through /dev/ultar/disk, rawpart.rs)
    let medium = crate::rawpart::installer_medium();
    for disk in (0..n).filter(|d| medium.is_none_or(|m| m == *d)) {
        let dname = BLOCK.lock()[disk].name();
        let mut cands: Vec<(u64, String, u64)> = vec![(0, String::new(), 0)];
        if let Some(h) = rd(disk, 1, 1) {
            if &h[0..8] == b"EFI PART" {
                let lba = le32(&h, 72) | le32(&h, 76) << 32;
                let cnt = le32(&h, 80).min(128) as usize;
                let esz = le32(&h, 84) as usize;
                let table = if gpt_entry_size_ok(esz) {
                    rd(disk, lba, (cnt * esz).div_ceil(512))
                } else {
                    None
                };
                if let Some(t) = table {
                    for e in t.chunks_exact(esz).take(cnt) {
                        if e[..16].iter().all(|&x| x == 0) {
                            continue;
                        }
                        let name: String = char::decode_utf16(
                            e[56..128]
                                .chunks(2)
                                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                                .take_while(|&u| u != 0),
                        )
                        .map(|r| r.unwrap_or('?'))
                        .collect();
                        if name == "ULTAR-INSTALL" {
                            installer_platten.push(alloc::format!("{dname}:"));
                        }
                        let first = le32(e, 32) | le32(e, 36) << 32;
                        let last = le32(e, 40) | le32(e, 44) << 32;
                        cands.push((first, name, (last + 1).saturating_sub(first)));
                    }
                }
            } else {
                // without a GPT an MBR names the partitions: a stick or a card as shops sell it. Until 2026-12-25 one
                // that was put in before the start was not mounted at all, only one put in later (`fs_late::starts`)
                cands.extend(
                    fs_late::mbr(disk)
                        .into_iter()
                        .map(|(first, sectors)| (first, String::from(MBR_PART), sectors)),
                );
            }
        }
        for (p, name, sectors) in cands {
            if let Some(x) = crate::ext4::Ext4::probe(disk, p) {
                exts.push((name, x, alloc::format!("{dname}:{p}")));
            } else if let Some(mut f) = try_fat(disk, p) {
                f.overwrite = name == "ULTAR-INSTALL";
                fats.push((f, alloc::format!("{dname}:{p}"), name));
            } else if let Some((x, kind, repaired)) = fs_rw::Rw::probe(disk, p) {
                rws.push((x, alloc::format!("{dname}:{p}"), kind, repaired));
            } else if let Some(x) = fs_exfat::Exfat::probe(disk, p) {
                exfats.push((x, alloc::format!("{dname}:{p}")));
            } else if let Some(x) = fs_ntfs::Ntfs::probe(disk, p, sectors) {
                ntfss.push((x, alloc::format!("{dname}:{p}")));
            } else if name == ultar_slots::layout::DATA_PART
                && rd(disk, p, 1).is_some_and(|h| crate::crypt::is_luks2(&h))
            {
                lukss.push((disk, p, sectors));
            } else if let Some(line) = crate::crypt_laufwerk::found(disk, p, sectors) {
                crate::kprintln!("{line}");
            } else if p != 0 {
                // an LVM physical volume (Ubuntu's installation): its plain volumes, read only
                volumes.extend(crate::lvm::ext4_volumes(disk, p));
            }
        }
    }
    let boot = crate::rawpart::boot_disk();
    // only the boot disk's data partition counts, before anything looks for one: the plain `ultar-data` of an
    // installation stick still plugged in kept the encrypted one closed, /data stayed in memory and the
    // first start's account was gone after the next restart (dry run of the device check, 2026-12-23)
    if let Some(disk) = boot {
        let own = alloc::format!("{}:", BLOCK.lock()[disk].name());
        exts.retain(|e| e.0 != ultar_slots::layout::DATA_PART || e.2.starts_with(own.as_str()));
    }
    // encrypted data partition (crypt.rs): only on the boot disk, only without a plain one
    if let Some(&(disk, first, sectors)) = lukss.iter().find(|c| boot.is_none_or(|b| b == c.0)) {
        if !exts.iter().any(|e| e.0 == ultar_slots::layout::DATA_PART) {
            crate::crypt::found(disk, first, sectors);
        }
    }
    // the data partition of another installation: a drive like any encrypted one
    for &(disk, first, sectors) in lukss.iter().filter(|c| boot.is_some_and(|b| b != c.0)) {
        if let Some(line) = crate::crypt_laufwerk::found(disk, first, sectors) {
            crate::kprintln!("{line}");
        }
    }
    // A/B start: only the running slot's system (read only) and the data partition of the boot disk;
    // the slots' partitions are never mounted otherwise (raw access only, rawpart.rs)
    // the data partition's journal first: what is read from it below (the rollback floor) and later is
    // the state after the last change, not one from the middle (7.35 a)
    if !crate::efi::VOM_INSTALLER.load(core::sync::atomic::Ordering::Relaxed) {
        if let Some(e) = exts.iter().find(|e| e.0 == ultar_slots::layout::DATA_PART) {
            e.1.open_rw();
        }
    }
    let floor = if crate::bootslot::slot().is_some() {
        floor_files(&exts)
    } else {
        [None, None]
    };
    let slot_root = crate::bootslot::slot().map(|s| take_slot_root(&mut exts, s, floor));
    exts.retain(|e| !crate::rawpart::is_ab_name(&e.0));
    let mut m = MOUNTS.lock();
    if crate::bootslot::slot().is_some() || crate::bootslot::refused() || crate::bootslot::rescue()
    {
        exts.retain(|e| e.0 != "ultar-compat");
    }
    if let Some(Some((x, w))) = slot_root {
        crate::kprintln!("[fs] ext4 on {w} as / (slot system, read only)");
        m.push((String::from("/"), Mnt::Ext4(x, false)));
    }
    // ext4: ultar-compat (sonst erstes ext4 außer ultar-data) als /, ultar-data als /data, weitere unter /media
    let vom_installer = crate::efi::VOM_INSTALLER.load(core::sync::atomic::Ordering::Relaxed);
    let auf_installer = |w: &str| installer_platten.iter().any(|d| w.starts_with(d.as_str()));
    let legacy = crate::bootslot::slot().is_none()
        && !crate::bootslot::refused()
        && !crate::bootslot::rescue();
    let root_idx = exts
        .iter()
        .position(|e| e.0 == "ultar-compat" && auf_installer(&e.2) == vom_installer)
        .or_else(|| exts.iter().position(|e| e.0 == "ultar-compat"))
        // an ext4 without the system's name becomes / only from a built-in disk: a person's stick
        // with ext4 is their drive below /media (fs_rw::writable), never the system
        .or_else(|| {
            exts.iter().position(|e| {
                e.0 != "ultar-data" && e.0 != MBR_PART && !fs_rw::writable(e.1.disk, e.1.part)
            })
        })
        .filter(|_| legacy);
    let mut root_taken = !m.is_empty();
    let mut root_platte = crate::rawpart::boot_disk()
        .map(|d| alloc::format!("{}:", BLOCK.lock()[d].name()))
        .unwrap_or_default();
    if let Some(i) = root_idx {
        let (name, x, w) = exts.remove(i);
        root_platte = alloc::format!("{}:", w.split(':').next().unwrap_or(""));
        // a system image with a verity area stays unchanged (the installer copies it into slot A)
        let rw = name.starts_with("ultar-") && !crate::verity::has_area(x.disk, x.part);
        if rw {
            x.open_rw();
        }
        crate::kprintln!(
            "[fs] ext4 auf {w} als /{}",
            if rw { "" } else { " (nur lesen)" }
        );
        m.push((String::from("/"), Mnt::Ext4(x, rw)));
        root_taken = true;
    }
    if vom_installer {
        // installation medium: /data in memory (nur_ram), the medium's data partition stays untouched
        if let Some(i) = exts
            .iter()
            .position(|e| e.0 == "ultar-data" && auf_installer(&e.2))
        {
            let (_, _, w) = exts.remove(i);
            crate::kprintln!("[fs] installation medium: /data in memory, {w} unchanged");
        }
    } else if let Some(i) = exts.iter().position(|e| e.0 == "ultar-data") {
        let (_, x, w) = exts.remove(i);
        crate::kprintln!("[fs] ext4 auf {w} als /data");
        m.push((String::from("/data"), Mnt::Ext4(x.plain(), true)));
    }
    for (name, x, w) in exts {
        let at = alloc::format!("/media/{}", w.replace(':', "-"));
        // a removable drive's ext4 is written (the person's stick), and one this system made; other systems' never
        let rw = fs_rw::writable(x.disk, x.part) && x.open_rw();
        crate::kprintln!(
            "[fs] ext4 auf {w} als {at}{}",
            if rw { "" } else { " (nur lesen)" }
        );
        let _ = name;
        m.push((at, Mnt::Ext4(x, rw)));
    }
    for (x, w, kind, repaired) in rws {
        let at = alloc::format!("/media/{}", w.replace(':', "-"));
        crate::kprintln!(
            "[fs] {kind} on {w} as {at} (writable{})",
            if repaired { ", repaired" } else { "" }
        );
        m.push((at, Mnt::Rw(x)));
    }
    for (at, x) in volumes {
        crate::kprintln!("[fs] ext4 in a logical volume as {at} (read only)");
        m.push((at, Mnt::Ext4(x, false)));
    }
    for (x, w) in exfats {
        let at = alloc::format!("/media/{}", w.replace(':', "-"));
        crate::kprintln!("[fs] exFAT \"{}\" on {w} as {at} (read only)", x.label);
        m.push((at, Mnt::Exfat(x)));
    }
    for (x, w) in ntfss {
        let at = alloc::format!("/media/{}", w.replace(':', "-"));
        crate::kprintln!("[fs] NTFS \"{}\" on {w} as {at} (read only)", x.label);
        m.push((at, Mnt::Ntfs(x)));
    }
    // FAT: die Partition mit dem Ultar-Kern (Ordner ultar-kern oder bin/kerntest) wird /boot/efi bzw. /
    let hat_kern = |f: &Fat| f.lookup("ultar-kern").is_some() || f.lookup("bin/kerntest").is_some();
    // Startpartition derselben Platte wie die Wurzel bevorzugen (installiertes System neben dem Installationsmedium)
    // A/B start: the start partition of the boot disk (it holds only the loader)
    // (by its GPT name first: beside Windows the disk's first FAT is Windows' own start partition)
    let on_root = |w: &str| w.starts_with(root_platte.as_str());
    let ab_esp = crate::rawpart::boot_disk().and_then(|_| {
        fats.iter()
            .position(|(_, w, n)| on_root(w) && n == ultar_slots::layout::EFI_PART)
            .or_else(|| fats.iter().position(|(_, w, _)| on_root(w)))
    });
    let main = ab_esp
        .or_else(|| {
            fats.iter()
                .position(|(f, w, _)| !root_platte.is_empty() && on_root(w) && hat_kern(f))
        })
        .or_else(|| fats.iter().position(|(f, _, _)| hat_kern(f)))
        .unwrap_or(0);
    for (i, (f, w, _)) in fats.into_iter().enumerate() {
        // a FAT of a removable drive that is not the start partition: writable – but not the installation
        // medium's ULTAR-INSTALL, which keeps its owner and is only written in place (`disk_attr`, N-16)
        if i != main && !f.overwrite {
            if let Some((x, kind, repaired)) = fs_rw::Rw::probe(f.disk, f.part) {
                let at = alloc::format!("/media/{}", w.replace(':', "-"));
                crate::kprintln!(
                    "[fs] {kind} on {w} as {at} (writable{})",
                    if repaired { ", repaired" } else { "" }
                );
                m.push((at, Mnt::Rw(x)));
                continue;
            }
        }
        let at = if i == main {
            String::from(if root_taken { "/boot/efi" } else { "/" })
        } else {
            alloc::format!("/media/{}", w.replace(':', "-"))
        };
        crate::kprintln!("[fs] FAT{} auf {w} als {at}", if f.fat32 { 32 } else { 16 });
        m.push((at, Mnt::Fat(f)));
    }
    if m.is_empty() {
        crate::kprintln!("[fs] kein Dateisystem gefunden – nur RAM-Dateien");
    }
    drop(m);
    // busybox-Programme als /bin/<name> verfügbar machen
    for list in ["/bin/.applets", "/boot/efi/bin/.applets"] {
        if let Some(Node::File(d)) = open(list) {
            *APPLETS.lock() = String::from_utf8_lossy(&d)
                .lines()
                .map(String::from)
                .collect();
            break;
        }
    }
}

/// The opened encrypted data partition (crypt.rs) becomes `/data`.
pub fn attach_data(x: crate::ext4::Ext4) {
    x.open_rw();
    crate::kprintln!("[fs] ext4 on ultar-data-crypt as /data");
    MOUNTS
        .lock()
        .push((String::from("/data"), Mnt::Ext4(x.plain(), true)));
}

impl Fat {
    /// `(cluster bytes, data clusters, free clusters)`: FSInfo's count, else the FAT counted.
    fn space(&self) -> Option<(u64, u64, u64)> {
        let free = match self.free_hint {
            Some(f) => f,
            None => {
                let per = if self.fat32 { 4 } else { 2 };
                let mut free = 0u64;
                let mut entry = 2u64;
                let end = self.clusters + 2;
                while entry < end {
                    let sec = self.fat_start + entry * per / self.bps;
                    let chunk = crate::heap::kernel(|| rd(self.disk, sec, 64))?;
                    let first = (entry * per % self.bps) as usize;
                    for o in (first..chunk.len()).step_by(per as usize) {
                        if entry >= end {
                            break;
                        }
                        let v = if per == 4 {
                            le32(&chunk, o) & 0x0fff_ffff
                        } else {
                            le16(&chunk, o)
                        };
                        free += (v == 0) as u64;
                        entry += 1;
                    }
                }
                free
            }
        };
        Some((self.bps * self.spc, self.clusters, free))
    }

    /// The cluster after `c` in the chain; `None` when the FAT cannot be read (an I/O error or refused
    /// memory – reading it as "end of chain" cut files short).
    fn next(&self, c: u32) -> Option<u32> {
        let (off, sz) = if self.fat32 {
            (c as u64 * 4, 4)
        } else {
            (c as u64 * 2, 2)
        };
        let sec = self.fat_start + off / self.bps;
        let b = {
            let mut c = FATCACHE.lock();
            if c.0 != sec || c.2 != self.disk || c.1.is_empty() {
                // the cached sector outlives the reader: it belongs to the kernel
                let b = crate::heap::kernel(|| rd(self.disk, sec, 8))?;
                *c = (sec, b, self.disk);
            }
            c.1[..512].to_vec()
        };
        let o = (off % self.bps) as usize;
        Some(if sz == 4 {
            (le32(&b, o) & 0x0fff_ffff) as u32
        } else {
            let v = le16(&b, o) as u32;
            if v >= 0xfff8 {
                0x0fff_ffff
            } else {
                v
            }
        })
    }
    /// The clusters of the chain from `c`, at most `limit` bytes. `None` when memory for them is refused or a
    /// cluster cannot be read: a file must never read as empty or cut short because of that (an `open`
    /// under memory shortage gave programs an empty file, `execve` "no ELF program").
    fn chain(&self, mut c: u32, limit: u64) -> Option<Vec<u8>> {
        let csize = self.spc * self.bps;
        let mut clus = Vec::new();
        while (2..0x0fff_fff7).contains(&c) && (clus.len() as u64) * csize < limit.min(1 << 30) {
            if !crate::mem::try_reserve(&mut clus, 1) {
                return None;
            }
            clus.push(c);
            c = self.next(c)?;
        }
        // the whole file is read into memory
        let mut out = crate::mem::try_with_capacity(clus.len() * csize as usize)?;
        let mut i = 0;
        while i < clus.len() {
            // zusammenhängende Cluster in einem Zug lesen (höchstens 4 MB)
            let mut j = i + 1;
            while j < clus.len()
                && clus[j] == clus[j - 1] + 1
                && ((j - i) as u64) * csize < (4 << 20)
            {
                j += 1;
            }
            let lba = self.data_start + (clus[i] as u64 - 2) * self.spc;
            out.extend_from_slice(&rd(self.disk, lba, (j - i) * self.spc as usize)?);
            i = j;
        }
        out.truncate(limit.min(out.len() as u64) as usize);
        Some(out)
    }
    fn dir_raw(&self, clus: u32) -> Vec<u8> {
        if clus == 0 && !self.fat32 {
            return rd(self.disk, self.root_start, self.root_secs as usize).unwrap_or_default();
        }
        let c = if clus == 0 { self.root_clus } else { clus };
        // a folder has at most 65536 entries; a chain that runs in a circle ends there (until 25.12.2026 after 1 GiB,
        // read again for every name that was looked up on such a stick)
        self.chain(c, 65_536 * 32).unwrap_or_default()
    }
    /// Einträge: (Name, Verzeichnis?, Größe, Startcluster)
    fn list(&self, clus: u32) -> Vec<(String, bool, u64, u32)> {
        let raw = self.dir_raw(clus);
        let mut out = Vec::new();
        let mut lfn: Vec<u16> = Vec::new();
        for e in raw.chunks_exact(32) {
            if e[0] == 0 {
                break;
            }
            if e[0] == 0xE5 {
                lfn.clear();
                continue;
            }
            if e[11] == 0x0F {
                let seq = (e[0] & 0x1f) as usize;
                let mut part = Vec::new();
                for &(a, n) in &[(1usize, 5usize), (14, 6), (28, 2)] {
                    for k in 0..n {
                        part.push(u16::from_le_bytes([e[a + 2 * k], e[a + 2 * k + 1]]));
                    }
                }
                if e[0] & 0x40 != 0 {
                    lfn = vec![0xffff; seq * 13];
                }
                if seq >= 1 && seq * 13 <= lfn.len() {
                    lfn[(seq - 1) * 13..seq * 13].copy_from_slice(&part);
                }
                continue;
            }
            if e[11] & 0x08 != 0 {
                lfn.clear();
                continue; // Datenträgername
            }
            let name = if !lfn.is_empty() {
                let v: Vec<u16> = lfn
                    .iter()
                    .copied()
                    .take_while(|&u| u != 0 && u != 0xffff)
                    .collect();
                String::from_utf16_lossy(&v)
            } else {
                let base = core::str::from_utf8(&e[0..8]).unwrap_or("").trim_end();
                let ext = core::str::from_utf8(&e[8..11]).unwrap_or("").trim_end();
                let (lb, le) = (e[12] & 0x08 != 0, e[12] & 0x10 != 0);
                let base = if lb {
                    base.to_lowercase()
                } else {
                    base.to_string()
                };
                let ext = if le {
                    ext.to_lowercase()
                } else {
                    ext.to_string()
                };
                if ext.is_empty() {
                    base
                } else {
                    alloc::format!("{base}.{ext}")
                }
            };
            lfn.clear();
            if name == "." || name == ".." {
                continue;
            }
            let c = (le16(e, 26) | le16(e, 20) << 16) as u32;
            out.push((name, e[11] & 0x10 != 0, le32(e, 28), c));
        }
        out
    }
    /// An existing file overwritten where it lies (size and clusters stay, the rest becomes spaces). Clusters that lie side
    /// by side go out in one request ([`RUN`]): the lock of all file systems is held meanwhile, and the start
    /// partition may have clusters of 512 bytes. The log of the self test (256 KiB, every 10 s) went out in 512 requests; on
    /// a busy computer every core that wanted a file stood still for seconds (KONSOLE-ZU, 25.12.2026).
    fn overwrite(&self, path: &str, data: &[u8]) -> bool {
        let Some((false, size, mut c)) = self.lookup(path) else {
            return false;
        };
        let csize = (self.spc * self.bps) as usize;
        let end = (size as usize).next_multiple_of(csize);
        // (short of memory: cluster by cluster; for a moment only, so not the caller's memory)
        let room = |n| crate::heap::kernel(|| crate::mem::try_vec(n));
        let Some(mut buf) = [RUN.max(csize).min(end), csize].into_iter().find_map(room) else {
            return false;
        };
        let mut off = 0usize;
        while (2..0x0fff_fff7).contains(&c) && off < end {
            let (first, mut n) = (c, 0usize);
            while c == first + n as u32 && (n + 1) * csize <= buf.len() && off + n * csize < end {
                n += 1;
                let Some(next) = self.next(c) else {
                    return false;
                };
                c = next;
            }
            let part = &mut buf[..n * csize];
            part.fill(b' ');
            let text = data.get(off..).unwrap_or(&[]);
            let have = text.len().min(part.len());
            part[..have].copy_from_slice(&text[..have]);
            if !self.write_run(first, part) {
                return false;
            }
            off += part.len();
        }
        true
    }

    /// Writes `part` into the clusters from `first` on, which lie side by side.
    fn write_run(&self, first: u32, part: &[u8]) -> bool {
        let lba = self.data_start + (first as u64 - 2) * self.spc;
        let mut disks = BLOCK.lock();
        let Some(d) = disks.get_mut(self.disk) else {
            return false;
        };
        crate::ext4::disk_written(self.disk, lba, part.len(), d.sector_size());
        d.write(lba, part).is_ok()
    }

    /// [`Fat::overwrite`] for `data` of exactly the file's length, then the device flushed – only on
    /// `ULTAR-INSTALL`. `None`: not allowed here, no such file or another length (the caller keeps
    /// the RAM layer's copy); `Some(false)`: a write failed.
    fn overwrite_in_place(&self, rel: &str, data: &[u8]) -> Option<bool> {
        if !self.overwrite {
            return None;
        }
        // what follows stays in memory only: said, or a report on the medium ends without a word (G1, 23.12.2026)
        let Some((dir, size, _)) = self.lookup(rel) else {
            crate::kprintln!("[fs] {rel}: not found on the installation medium, kept in memory");
            return None;
        };
        if dir || size != data.len() as u64 {
            crate::kprintln!(
                "[fs] {rel}: {size} bytes on the installation medium, {} to write: kept in memory",
                data.len()
            );
            return None;
        }
        Some(
            self.overwrite(rel, data)
                && crate::driver::flush_dev(&mut BLOCK.lock(), self.disk).is_ok(),
        )
    }

    /// Reads the file at `rel` from byte `at` on; the bytes read.
    fn read_at(&self, rel: &str, at: u64, buf: &mut [u8]) -> Option<usize> {
        let (_, size, mut c) = self.lookup(rel).filter(|e| !e.0)?;
        let csize = self.spc * self.bps;
        let want = size.saturating_sub(at).min(buf.len() as u64) as usize;
        for _ in 0..at / csize {
            c = self.next(c).filter(|n| (2..0x0fff_fff7).contains(n))?;
        }
        let (mut done, mut within) = (0, at % csize);
        while done < want {
            // neighbouring clusters in one request
            let (first, mut n) = (c, 0u64);
            while c == first + n as u32 && n * csize < within + (want - done) as u64 {
                n += 1;
                c = self.next(c)?;
            }
            if n == 0 || !(2..0x0fff_fff7).contains(&first) {
                return None;
            }
            let lba = self.data_start + (first as u64 - 2) * self.spc;
            let part = rd(self.disk, lba, (n * self.spc) as usize)?;
            let take = (part.len() - within as usize).min(want - done);
            buf[done..done + take].copy_from_slice(&part[within as usize..within as usize + take]);
            done += take;
            within = 0;
        }
        Some(want)
    }

    fn lookup(&self, path: &str) -> Option<(bool, u64, u32)> {
        let mut cur = (true, 0u64, 0u32);
        for comp in path.split('/').filter(|s| !s.is_empty()) {
            if !cur.0 {
                return None;
            }
            let ents = self.list(cur.2);
            let e = ents.into_iter().find(|e| e.0.eq_ignore_ascii_case(comp))?;
            cur = (e.1, e.2, e.3);
        }
        Some(cur)
    }
}

/// Pfad normalisieren (absolut, ohne . und ..)
pub fn normalize(cwd: &str, p: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let full = if p.starts_with('/') {
        String::from(p)
    } else {
        alloc::format!("{cwd}/{p}")
    };
    for c in full.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            c => parts.push(c),
        }
    }
    let mut s = String::from("/");
    s.push_str(&parts.join("/"));
    s
}

/// Whether `path` is a directory of the RAM layer (created there, or the parent of an entry) – the
/// same answer as `ram_dir(path).is_some()` without building the listing.
pub(crate) fn ram_is_dir(path: &str) -> bool {
    let pre = if path == "/" {
        String::from("/")
    } else {
        alloc::format!("{path}/")
    };
    let ram = RAM.lock();
    let found = ram
        .range(pre.clone()..)
        .next()
        .is_some_and(|(k, _)| k.starts_with(&pre));
    found
}

pub(crate) fn ram_dir(path: &str) -> Option<Vec<DirEnt>> {
    let ram = RAM.lock();
    let pre = if path == "/" {
        String::from("/")
    } else {
        alloc::format!("{path}/")
    };
    let mut out: BTreeMap<String, DirEnt> = BTreeMap::new();
    let mut found = ram.contains_key(&pre);
    for (k, v) in ram.range(pre.clone()..) {
        if !k.starts_with(&pre) {
            break;
        }
        found = true;
        let rest = &k[pre.len()..];
        // private trees of namespaces (isolation::tmpfs) are not part of the visible tree
        if rest.is_empty() || rest.starts_with('\0') {
            continue;
        }
        let (name, dir) = match rest.find('/') {
            Some(i) => (&rest[..i], true),
            None => (rest, false),
        };
        out.insert(
            name.to_string(),
            DirEnt {
                size: if dir { 0 } else { v.len() as u64 },
                ..DirEnt::new(name, Kind::of(dir))
            },
        );
    }
    if !found {
        return None;
    }
    drop(ram);
    // the listing of a large directory is one large buffer: it may be refused
    let mut list = crate::mem::try_with_capacity(out.len())?;
    list.extend(out.into_values().map(|mut e| {
        // (the node of a bound socket is an empty file here)
        if e.kind == Kind::File && e.size == 0 {
            e.kind = crate::perm::in_memory(&alloc::format!("{pre}{}", e.name))
                .map_or(e.kind, |a| Kind::of_mode(a.mode));
        }
        e
    }));
    Some(list)
}

/// Of the type byte `t` an ext4 directory entry carries; without one (a file system without `filetype`) the
/// inode `ino` tells.
fn ext4_kind(x: &crate::ext4::Ext4, ino: u64, t: u8) -> Kind {
    match t {
        1 => Kind::File,
        2 => Kind::Dir,
        3 => Kind::Char,
        4 => Kind::Block,
        5 => Kind::Fifo,
        6 => Kind::Socket,
        7 => Kind::Link,
        _ => x
            .inode(ino)
            .map_or(Kind::File, |i| Kind::of_mode(u32::from(i.mode))),
    }
}

fn folder(entries: impl Iterator<Item = (String, bool, u64)>) -> Node {
    Node::Dir(
        entries
            .map(|e| DirEnt {
                size: e.2,
                ..DirEnt::new(e.0, Kind::of(e.1))
            })
            .collect(),
    )
}

/// The node at `rel` on `m`, or (`Err`) a file that is too long to be read while the file systems are held.
fn mnt_open(m: &Mnt, rel: &str) -> Option<Result<Node, Long>> {
    let file = |d: Vec<u8>| Node::File(Arc::new(d));
    let slow = |size: u64| fs_long::long(size, fs_long::SLOW_PIECE);
    Some(Ok(match m {
        Mnt::Gone => return None,
        Mnt::Ext4(x, _) => return ext4_open(x, rel),
        Mnt::Rw(x) => return Some(x.open(rel)?.map_err(Long::Rw)),
        Mnt::Fat(f) => match f.lookup(rel)? {
            // refused memory or a cluster that cannot be read: an I/O error (ENOMEM in a system call
            // that was refused memory), never an empty or shortened file
            (false, size, c) => f.chain(c, size).map_or(Node::Dev(EIO_NODE), file),
            (true, _, c) => folder(f.list(c).into_iter().map(|e| (e.0, e.1, e.2))),
        },
        Mnt::Exfat(x) => match x.lookup(rel)? {
            (false, size) if slow(size) => return Some(Err(Long::Foreign(size))),
            (false, _) => file(x.read(rel)?),
            (true, _) => folder(x.list(rel)?.into_iter().map(|e| (e.0, e.1, e.2))),
        },
        Mnt::Ntfs(x) => match x.lookup(rel)? {
            (false, size) if slow(size) => return Some(Err(Long::Foreign(size))),
            (false, _) => file(x.read(rel)?),
            (true, _) => folder(x.list(rel)?.into_iter().map(|e| (e.0, e.1, e.2))),
        },
    }))
}

fn ext4_open(x: &crate::ext4::Ext4, rel: &str) -> Option<Result<Node, Long>> {
    // a name that was not found because a directory or an inode could not be read (a disk
    // whose driver process is gone, a failing disk) is an I/O error, not a missing file
    let refused = crate::ext4::read_errors(x.disk);
    let Some((_, ino)) = x.lookup(rel) else {
        return (crate::ext4::read_errors(x.disk) != refused).then_some(Ok(Node::Dev(EIO_NODE)));
    };
    if ino.is_dir() {
        let entries = x.list(&ino).into_iter().map(|(name, ino, t)| DirEnt {
            ino,
            ..DirEnt::new(name, ext4_kind(x, ino, t))
        });
        return Some(Ok(Node::Dir(entries.collect())));
    }
    if fs_long::long(ino.size, fs_turns::PIECE) && ino.size <= 1 << 31 {
        if let Some(l) = x.layout_of(&ino) {
            return Some(Err(Long::Ext4(l)));
        }
    }
    // a block that could not be read (a verified block that does not match its hash
    // included, verity.rs) makes the file an I/O error instead of zeros; so does a file too
    // large to be held here that `bigfile.rs` could not take (it was cut at 2 GiB before)
    let whole = (ino.size <= 1 << 31)
        .then(|| x.read_res(&ino, 1 << 31))
        .flatten();
    Some(Ok(
        whole.map_or(Node::Dev(EIO_NODE), |d| Node::File(Arc::new(d)))
    ))
}

fn fs_open(path: &str) -> Option<Node> {
    let m = MOUNTS.lock();
    let (i, best) = m
        .iter()
        .enumerate()
        .filter(|(_, (p, _))| p == "/" || path == p || path.starts_with(&alloc::format!("{p}/")))
        .max_by_key(|(_, (p, _))| p.len())?;
    let rel = &path[best.0.len().min(path.len())..];
    let mut found = mnt_open(&best.1, rel)?;
    drop(m);
    if let Ok(Node::Dir(list)) = &mut found {
        list.iter_mut()
            .filter(|e| e.ino != 0)
            .for_each(|e| e.ino = disk_number(i, e.ino));
    }
    Some(found.unwrap_or_else(|long| long.read(i, rel)))
}

/// `/dev/ultar`: `part` and the raw A/B partition nodes; in installer mode `medium` and
/// `disk/<device>` (rawpart.rs); the service nodes `hciN` and `uinput` (svcdev)
fn raw_node(d: &str) -> Option<Node> {
    if let Some(n) = crate::svcdev::node(d) {
        return Some(Node::Dev(n));
    }
    let names = crate::rawpart::names();
    let installer = crate::rawpart::installer_medium().is_some();
    match d {
        "ultar" => {
            let mut v: Vec<DirEnt> = crate::svcdev::names()
                .into_iter()
                .map(|name| DirEnt::new(name, Kind::File))
                .collect();
            if !names.is_empty() {
                v.push(DirEnt::new("part", Kind::Dir));
            }
            if !crate::rawpart::wechsel::names().is_empty() {
                v.push(DirEnt::new("wechsel", Kind::Dir));
            }
            v.push(DirEnt::new("platte", Kind::Dir));
            if installer {
                v.push(DirEnt::new("disk", Kind::Dir));
                v.push(DirEnt::new("medium", Kind::File));
            }
            Some(Node::Dir(v))
        }
        "net" => Some(Node::Dir(alloc::vec![DirEnt::new("tun", Kind::File)])),
        "dri" if crate::svcdev::dri::present() => Some(Node::Dir(alloc::vec![DirEnt::new(
            "renderD128",
            Kind::File
        )])),
        "accel" if crate::svcdev::accel::present() => {
            Some(Node::Dir(alloc::vec![DirEnt::new("accel0", Kind::File)]))
        }
        "ultar/part" if !names.is_empty() => Some(Node::Dir(
            names
                .into_iter()
                .map(|name| DirEnt::new(name, Kind::File))
                .collect(),
        )),
        "ultar/disk" if installer => Some(Node::Dir(
            crate::rawpart::disk_names()
                .into_iter()
                .map(|name| DirEnt::new(name, Kind::File))
                .collect(),
        )),
        _ if d.starts_with("ultar/part/") => crate::rawpart::node(d).map(Node::Dev),
        crate::rawpart::wechsel::DIR => Some(Node::Dir(
            crate::rawpart::wechsel::names()
                .into_iter()
                .map(|name| DirEnt::new(name, Kind::File))
                .collect(),
        )),
        crate::rawpart::platte::DIR => Some(Node::Dir(
            crate::rawpart::platte::names()
                .into_iter()
                .map(|name| DirEnt::new(name, Kind::File))
                .collect(),
        )),
        _ => crate::rawpart::installer_node(d)
            .or_else(|| crate::rawpart::wechsel::node(d))
            .or_else(|| crate::rawpart::platte::node(d))
            .map(Node::Dev),
    }
}

/// Knoten unter absolutem Pfad
pub fn open(path: &str) -> Option<Node> {
    let mut node = open_as_found(path)?;
    let (dev, sys) = (
        path == "/dev" || path.starts_with("/dev/"),
        crate::devices::sysfs::is_tree(path),
    );
    if let Node::Dir(list) = &mut node {
        // the kernel's trees list names: which are links or device nodes, the entries themselves tell
        for e in list
            .iter_mut()
            .filter(|e| sys || dev && e.kind == Kind::File)
        {
            let entry = alloc::format!("{path}/{}", e.name);
            let mode = if dev {
                crate::perm::of(&entry).map(|a| a.mode)
            } else {
                crate::devices::sysfs::link(&entry).map(|_| crate::perm::S_IFLNK)
            };
            e.kind = mode.map_or(e.kind, Kind::of_mode);
        }
    }
    Some(node)
}

fn open_as_found(path: &str) -> Option<Node> {
    if tmpfs::is_private(path) {
        return tmpfs::open(path);
    }
    // pseudo-terminals (pty.rs): /dev/pts lists the live ones, a slave opens for its owner only
    if path == "/dev/pts" {
        return Some(Node::Dir(
            crate::pty::all()
                .into_iter()
                .map(|n| DirEnt::new(alloc::format!("{n}"), Kind::File))
                .collect(),
        ));
    }
    if let Some(n) = path
        .strip_prefix("/dev/pts/")
        .and_then(|n| n.parse::<u32>().ok())
    {
        return crate::pty::all().contains(&n).then_some(Node::Dev("pts"));
    }
    if let Some(d) = path.strip_prefix("/dev/") {
        if let Some(n) = DEVS.iter().find(|&&x| x == d) {
            return Some(Node::Dev(n));
        }
        if let Some(n) = raw_node(d) {
            return Some(n);
        }
        if crate::console::framebuffer().is_some() {
            if let Some(n) = UI_DEVS.iter().find(|&&x| x == d) {
                return Some(Node::Dev(n));
            }
        }
        if let Some((i, n)) = ["fb1", "fb2", "fb3"]
            .iter()
            .enumerate()
            .find(|(_, n)| **n == d)
        {
            if crate::grafik::fb(i as u8 + 1).is_some() {
                return Some(Node::Dev(n));
            }
        }
        // input nodes: the fixed ones with a screen, USB keyboards while attached
        if d.strip_prefix("input/")
            .and_then(crate::input::parse)
            .is_some_and(|n| n >= crate::input::FIRST && crate::input::exists(n))
        {
            return Some(Node::Dev("input/usb"));
        }
        if d == "input" && !crate::input::all().is_empty() {
            return Some(Node::Dir(
                crate::input::all()
                    .into_iter()
                    .map(|n| DirEnt::new(alloc::format!("event{n}"), Kind::File))
                    .collect(),
            ));
        }
    }
    if path == "/dev" {
        let mut v: Vec<DirEnt> = DEVS.iter().map(|n| DirEnt::new(*n, Kind::File)).collect();
        if crate::console::framebuffer().is_some() {
            v.push(DirEnt::new("fb0", Kind::File));
        }
        for i in 1..4u8 {
            if crate::grafik::fb(i).is_some() {
                v.push(DirEnt::new(alloc::format!("fb{i}"), Kind::File));
            }
        }
        if !crate::input::all().is_empty() {
            v.push(DirEnt::new("input", Kind::Dir));
        }
        // the service nodes (svcdev) and the pseudo-terminals are always there
        v.push(DirEnt::new("ultar", Kind::Dir));
        v.push(DirEnt::new("pts", Kind::Dir));
        if crate::svcdev::dri::present() {
            v.push(DirEnt::new("dri", Kind::Dir));
        }
        if crate::svcdev::accel::present() {
            v.push(DirEnt::new("accel", Kind::Dir));
        }
        return Some(Node::Dir(v));
    }
    if path == "/proc" || path.starts_with("/proc/") {
        return crate::procfs::open(path);
    }
    if crate::devices::sysfs::is_tree(path) {
        return crate::devices::sysfs::open(path);
    }
    if crate::groups::files::is_tree(path) {
        return crate::groups::files::open(path);
    }
    if let Some(v) = RAM.lock().get(path) {
        // the stored buffer is shared with the descriptor until it is written (copy on write)
        return Some(Node::File(v.clone()));
    }
    let ramd = ram_dir(path);
    match (fs_open(path), ramd) {
        (Some(Node::Dir(mut v)), r) => {
            // Einhängepunkte und /dev, /proc in der Liste zeigen
            let mut extra = mounted_in(path);
            if path == "/" {
                extra.push("dev".into());
                extra.push("proc".into());
                extra.push("sys".into());
                if MOUNTS.lock().iter().any(|(p, _)| p.starts_with("/media/")) {
                    extra.push("media".into());
                }
            }
            for e in extra {
                if !v.iter().any(|x| x.name == e) {
                    v.push(DirEnt::new(e, Kind::Dir));
                }
            }
            for e in r.unwrap_or_default() {
                if !v.iter().any(|x| x.name == e.name) {
                    v.push(e);
                }
            }
            Some(Node::Dir(v))
        }
        (Some(n), _) => Some(n),
        // a folder in memory (`mkdir /media`) shows what is mounted in it as well
        (None, Some(mut r)) => {
            let more = mounted_in(path)
                .into_iter()
                .filter(|e| !r.iter().any(|x| x.name == *e))
                .collect::<Vec<_>>();
            r.extend(more.into_iter().map(|name| DirEnt::new(name, Kind::Dir)));
            Some(Node::Dir(r))
        }
        (None, None) => {
            if path == "/" {
                return Some(Node::Dir(vec![
                    DirEnt::new("dev", Kind::Dir),
                    DirEnt::new("proc", Kind::Dir),
                    DirEnt::new("sys", Kind::Dir),
                ]));
            }
            // Zwischenverzeichnis eines Einhängepunkts (z. B. /boot für /boot/efi)
            if MOUNTS
                .lock()
                .iter()
                .any(|(p, _)| p.starts_with(&alloc::format!("{path}/")))
            {
                return Some(Node::Dir(
                    mounted_in(path)
                        .into_iter()
                        .map(|name| DirEnt::new(name, Kind::Dir))
                        .collect(),
                ));
            }
            // busybox-Programm unter /bin/<name>
            for d in ["/bin/", "/usr/bin/", "/sbin/", "/usr/sbin/"] {
                if let Some(name) = path.strip_prefix(d) {
                    if !name.contains('/') && APPLETS.lock().iter().any(|a| a == name) {
                        for b in ["/bin/busybox", "/boot/efi/bin/busybox"] {
                            if let Some(Node::File(f)) = open(b) {
                                return Some(Node::File(f));
                            }
                        }
                    }
                }
            }
            None
        }
    }
}

/// The names of the mount points that lie directly in the folder `path`.
fn mounted_in(path: &str) -> Vec<String> {
    let name = |p: &String| {
        (p != "/" && normalize(p, "..") == path)
            .then(|| String::from(p.rsplit('/').next().unwrap_or("")))
    };
    MOUNTS.lock().iter().filter_map(|(p, _)| name(p)).collect()
}

/// Developer access is on: switched on (`/etc/ultar/entwickler` of a developer image, or
/// `/data/ultar/entwickler/an` from the developer setting, in the sealed folder) and not switched off
/// (`…/aus`, wherever it lies: off is always safe). Every developer switch (`kern-schreiben`,
/// `wlan-start`, `wlan-40mhz`, packages from another disk) counts only with it - a stray file alone
/// opens nothing.
pub fn developer() -> bool {
    stat("/data/ultar/entwickler/aus").is_none()
        && (stat("/etc/ultar/entwickler").is_some()
            || (stat("/data/ultar/entwickler/an").is_some() && developer_dir_sealed()))
}

/// The developer folder on the data partition.
pub const DEVELOPER_DIR: &str = "/data/ultar/entwickler";
/// Its one owner: the user of the developer access's switch (`sshd`, `rootfs/etc/ultar/ids.toml`), as
/// `ultar-firstboot`, `ultar-sshd` and the service file `sshd.toml` set it (SECURITY-AUDIT S-03).
pub const DEVELOPER_OWNER: u32 = 850;

/// The developer folder counts only as a real folder (no link) of [`DEVELOPER_OWNER`] that nobody
/// else may enter (no group or other bits, `0700`): its files switch developer access on, give the
/// port and open the kernel partition, so a folder another user could write would let that user
/// switch it on. Otherwise its files count as absent.
pub fn developer_dir_sealed() -> bool {
    crate::perm::of(DEVELOPER_DIR).is_some_and(|a| {
        a.mode & crate::perm::S_IFMT == crate::perm::S_IFDIR
            && a.uid == DEVELOPER_OWNER
            && a.mode & 0o077 == 0
    })
}

/// Chooses where packages come from and shows that folder at `/pkg` (isolation/mount.rs): the ones of the
/// checked system image, then `pkg` on the data partition; with developer access on, first `pkg` on the data
/// partition and of another mounted disk (a build machine's).
pub fn packages() {
    let mut places = alloc::vec::Vec::new();
    if developer() {
        places.push(String::from("/data/pkg"));
        let media = MOUNTS
            .lock()
            .iter()
            .filter(|(p, _)| p.starts_with("/media/"))
            .map(|(p, _)| alloc::format!("{p}/pkg"))
            .collect::<Vec<_>>();
        places.extend(media);
    }
    places.extend([
        String::from("/usr/lib/ultar/pkg"),
        String::from("/data/pkg"),
    ]);
    if let Some(dir) = places.into_iter().find(|d| matches!(stat(d), Some((1, _)))) {
        crate::isolation::mount::set_packages(&dir);
        crate::kprintln!("[fs] packages: /pkg shows {dir}");
    }
}

/// Art und Größe ohne den Inhalt zu lesen: (0 Datei, 1 Verzeichnis, 2 Gerät), Größe
pub fn stat(path: &str) -> Option<(u8, u64)> {
    // the program of a process: the file behind it, looked up without reading it (opened, the whole
    // program was read for every `stat` – `ls -l /proc/*/exe` read every program of the system)
    if path.starts_with("/proc/") && matches!(crate::procfs::pid_entry(path), Some((_, "exe"))) {
        return stat(&crate::procfs::exe_file(path)?);
    }
    if tmpfs::is_private(path) {
        return tmpfs::stat(path);
    }
    if let Some(v) = RAM.lock().get(path) {
        return Some((0, v.len() as u64));
    }
    if !path.starts_with("/dev") && !path.starts_with("/proc") {
        let m = MOUNTS.lock();
        if let Some(best) = m
            .iter()
            .filter(|(p, _)| p == "/" || path == p || path.starts_with(&alloc::format!("{p}/")))
            .max_by_key(|(p, _)| p.len())
        {
            let rel = &path[best.0.len().min(path.len())..];
            let r = match &best.1 {
                Mnt::Fat(f) => f.lookup(rel).map(|(d, s, _)| (d as u8, s)),
                Mnt::Exfat(x) => x.lookup(rel).map(|(d, s)| (d as u8, s)),
                Mnt::Ntfs(x) => x.lookup(rel).map(|(d, s)| (d as u8, s)),
                Mnt::Rw(x) => x.lookup(rel).map(|(d, s)| (d as u8, s)),
                Mnt::Gone => None,
                Mnt::Ext4(x, _) => x.lookup(rel).map(|(_, i)| (i.is_dir() as u8, i.size)),
            };
            if r.is_some() {
                return r;
            }
        }
    }
    // a directory of the RAM layer: known without building its listing
    if !path.starts_with("/dev")
        && !path.starts_with("/proc")
        && !crate::groups::files::is_tree(path)
        && ram_is_dir(path)
    {
        return Some((1, 0));
    }
    match open(path)? {
        Node::File(d) => Some((0, d.len() as u64)),
        Node::Dir(_) => Some((1, 0)),
        Node::Dev(_) => Some((2, 0)),
    }
}

/// Trees that live only in the RAM layer: `/dev`, `/proc`, `/tmp`, `/run`, `/sys` – and `/data` when the machine
/// started from an installation medium. The medium stays unchanged (it is the signed image; the installer only
/// reads it): its own data partition is not mounted, and what the installer session writes to `/data` (logs,
/// device profile) lives in memory. On the Beelink G1 (14.12.2026) every write to the USB stick's data partition
/// failed slowly (EIO/ENOSPC), and the session stood still for minutes before the installer appeared.
fn nur_ram(path: &str) -> bool {
    let unter = |d: &str| path == d || path.starts_with(&alloc::format!("{d}/"));
    ["/dev", "/proc", "/tmp", "/run", "/sys"]
        .iter()
        .any(|d| unter(d))
        || (crate::efi::VOM_INSTALLER.load(core::sync::atomic::Ordering::Relaxed) && unter("/data"))
}

/// ext4-Einhängepunkt für einen Pfad, wenn dort geschrieben werden kann: (Mount-Index, relativer Pfad)
pub(crate) fn ext4_target(path: &str) -> Option<(usize, String)> {
    if tmpfs::is_private(path) {
        return None;
    }
    if nur_ram(path) {
        return None;
    }
    let m = MOUNTS.lock();
    let (i, (p, mnt)) = m
        .iter()
        .enumerate()
        .filter(|(_, (p, _))| p == "/" || path == p || path.starts_with(&alloc::format!("{p}/")))
        .max_by_key(|(_, (p, _))| p.len())?;
    match mnt {
        Mnt::Ext4(x, true) if x.writable() => {
            Some((i, String::from(&path[p.len().min(path.len())..])))
        }
        _ => None,
    }
}

/// Whether a file system of block device `disk` is mounted.
pub fn mounted(disk: usize) -> bool {
    MOUNTS.lock().iter().any(|(_, m)| {
        disk == match m {
            Mnt::Fat(x) => x.disk,
            Mnt::Exfat(x) => x.disk,
            Mnt::Ntfs(x) => x.disk(),
            Mnt::Ext4(x, _) => x.disk,
            Mnt::Rw(x) => x.disk(),
            Mnt::Gone => usize::MAX,
        }
    })
}

/// The writable FAT/exFAT mount of a removable drive that holds `path` (`fs_rw`), and the path
/// inside it.
pub(crate) fn rw_target(path: &str) -> Option<(usize, String)> {
    if tmpfs::is_private(path) || nur_ram(path) {
        return None;
    }
    let m = MOUNTS.lock();
    let (i, (p, mnt)) = m
        .iter()
        .enumerate()
        .filter(|(_, (p, _))| p == "/" || path == p || path.starts_with(&alloc::format!("{p}/")))
        .max_by_key(|(_, (p, _))| p.len())?;
    matches!(mnt, Mnt::Rw(_)).then(|| (i, String::from(&path[p.len().min(path.len())..])))
}

fn with_rw<R>(i: usize, f: impl FnOnce(&mut fs_rw::Rw) -> R) -> Option<R> {
    let mut m = MOUNTS.lock();
    match &mut m.get_mut(i)?.1 {
        Mnt::Rw(x) => Some(f(x)),
        _ => None,
    }
}

/// Opens the file at `path` on a removable drive's FAT or exFAT to be read as it is now; the mount.
pub(crate) fn held_open(path: &str) -> Option<(usize, ultar_fatw::Reading)> {
    let (i, rel) = rw_target(path)?;
    Some((i, with_rw(i, |x| x.read_open(&rel))??))
}

/// Reads it from byte `at` on; the bytes read.
pub(crate) fn held_read(
    i: usize,
    r: &ultar_fatw::Reading,
    at: u64,
    buf: &mut [u8],
) -> Option<usize> {
    with_rw(i, |x| x.read_held(r, at, buf)).flatten()
}

/// The ext4 mount (also a read-only one) that holds `path`, and the path inside it.
pub(crate) fn ext4_at(path: &str) -> Option<(usize, String)> {
    if tmpfs::is_private(path) || nur_ram(path) {
        return None;
    }
    let m = MOUNTS.lock();
    let (i, (p, mnt)) = m
        .iter()
        .enumerate()
        .filter(|(_, (p, _))| p == "/" || path == p || path.starts_with(&alloc::format!("{p}/")))
        .max_by_key(|(_, (p, _))| p.len())?;
    matches!(mnt, Mnt::Ext4(..)).then(|| (i, String::from(&path[p.len().min(path.len())..])))
}

/// Runs `f` on the ext4 mount `i`; `None`: another file system.
pub(crate) fn with_ext4<R>(i: usize, f: impl FnOnce(&crate::ext4::Ext4) -> R) -> Option<R> {
    let m = MOUNTS.lock();
    match &m.get(i)?.1 {
        Mnt::Ext4(x, _) => Some(f(x)),
        _ => None,
    }
}

/// The file at `path` on a FAT, exFAT or NTFS mount: the mount, the path inside it, its size.
pub(crate) fn foreign_file(path: &str) -> Option<(usize, String, u64)> {
    if tmpfs::is_private(path) || nur_ram(path) {
        return None;
    }
    let m = MOUNTS.lock();
    let (i, (p, mnt)) = m
        .iter()
        .enumerate()
        .filter(|(_, (p, _))| p == "/" || path == p || path.starts_with(&alloc::format!("{p}/")))
        .max_by_key(|(_, (p, _))| p.len())?;
    let rel = &path[p.len().min(path.len())..];
    let (dir, size) = match mnt {
        Mnt::Fat(f) => f.lookup(rel).map(|e| (e.0, e.1))?,
        Mnt::Exfat(x) => x.lookup(rel)?,
        Mnt::Ntfs(x) => x.lookup(rel)?,
        Mnt::Rw(x) => x.lookup(rel)?,
        Mnt::Ext4(..) | Mnt::Gone => return None,
    };
    (!dir).then(|| (i, String::from(rel), size))
}

/// Reads the file `rel` of mount `i` ([`foreign_file`]) from byte `at` on; the bytes read.
pub(crate) fn foreign_read(i: usize, rel: &str, at: u64, buf: &mut [u8]) -> Option<usize> {
    let m = MOUNTS.lock();
    match &m.get(i)?.1 {
        Mnt::Fat(f) => f.read_at(rel, at, buf),
        Mnt::Exfat(x) => x.read_at(rel, at, buf),
        Mnt::Ntfs(x) => x.read_at(rel, at, buf),
        Mnt::Rw(x) => x.read_at(rel, at, buf),
        Mnt::Ext4(..) | Mnt::Gone => None,
    }
}

/// Whether the RAM layer holds a file or a directory entry at `path` (it covers what is on disk).
pub fn ram_has(path: &str) -> bool {
    let ram = RAM.lock();
    ram.contains_key(path) || ram.contains_key(&alloc::format!("{path}/"))
}

/// The device number (`st_dev`) of the entry at host path `path` (OFFEN-PLAN 3.27, `devnum.rs`): its
/// private tmpfs, the kernel tree, a mount place itself, the RAM layer where it covers the path (as
/// `stat` looks there first), else the disk mounted at the longest place above it.
pub fn device_of(path: &str) -> u64 {
    use crate::devnum::{number, Place};
    if tmpfs::is_private(path) {
        return number(tmpfs::tree_id(path).map_or(Place::Ram, Place::Tmpfs));
    }
    if let Some(t) = crate::devnum::tree(path) {
        return number(t);
    }
    let m = MOUNTS.lock();
    if m.iter().any(|(p, _)| p == path) {
        return number(Place::Mount(path));
    }
    let place = crate::devnum::mount_of(path, m.iter().map(|(p, _)| p.as_str())).map(String::from);
    drop(m);
    match place {
        Some(p) if !nur_ram(path) && !ram_has(path) => number(Place::Mount(&p)),
        _ => number(Place::Ram),
    }
}

/// Mode (with file type), owner and group as stored on disk (ext4) or fixed for the installation
/// medium's files; `None` for any other path not on ext4 (FAT has no owners) or that the RAM layer covers.
pub fn disk_attr(path: &str) -> Option<(u32, u32, u32)> {
    if tmpfs::is_private(path) || ram_has(path) {
        return None;
    }
    let m = MOUNTS.lock();
    let (p, mnt) = m
        .iter()
        .filter(|(p, _)| p == "/" || path == p || path.starts_with(&alloc::format!("{p}/")))
        .max_by_key(|(p, _)| p.len())?;
    match mnt {
        Mnt::Ext4(x, rw) => x
            .lookup(&path[p.len().min(path.len())..])
            .map(|(_, i)| attr_of(&i, *rw && p.starts_with("/media/"))),
        // the installation medium's files (`Fat::overwrite`): root's and the installer's group, nobody
        // else's – the installer (uid 840) blackens the password of the remote installation's spec, and
        // on the installed system a stick left in does not show the spec to local users (N-16)
        Mnt::Fat(f) if f.overwrite => f
            .lookup(&path[p.len().min(path.len())..])
            .filter(|e| !e.0)
            .map(|_| (0o100660, 0, crate::rawpart::INSTALLER_ID)),
        Mnt::Fat(_) | Mnt::Exfat(_) | Mnt::Ntfs(_) | Mnt::Rw(_) | Mnt::Gone => None,
    }
}

/// Mode, owner and group of an inode; `drive`: of a drive of the person's that is written. Whose a file was on another
/// computer says nothing here – the files group has the owner's rights, as on FAT (`persons_drive`); before, nobody
/// could store anything on a stick with ext4.
fn attr_of(i: &crate::ext4::Inode, drive: bool) -> (u32, u32, u32) {
    let mode = i.mode as u32;
    if drive {
        (mode | mode >> 3 & 0o070, i.uid, FILES_GROUP)
    } else {
        (mode, i.uid, i.gid)
    }
}

/// Store permission bits, owner and group on disk if `path` is a file or directory of a writable
/// ext4 file system. `false`: it is not (the caller keeps the values in memory).
pub fn set_disk_attr(path: &str, perm: u32, uid: u32, gid: u32) -> bool {
    if ram_has(path) {
        return false;
    }
    match ext4_target(path) {
        Some((i, rel)) => matches!(
            with_ext4(i, |x| x.set_attr(&rel, perm as u16, uid, gid)),
            Some(Ok(()))
        ),
        None => false,
    }
}

static WARNED: Mutex<bool> = Mutex::new(false);

/// Datei anlegen/ersetzen: dauerhaft auf ext4, sonst in der RAM-Schicht
pub fn write_file(path: &str, data: Vec<u8>) {
    store_file(path, Arc::new(data));
}

/// Whether a file at `path` may grow to `len` bytes: the quota of the RAM tree it would be stored in
/// (a tmpfs or the host's RAM layer). Files that go to a writable disk and control files have none.
pub fn grow(path: &str, len: u64) -> bool {
    if path.starts_with("/proc/")
        || crate::groups::files::is_tree(path)
        || !tmpfs::is_private(path) && (ext4_target(path).is_some() || rw_target(path).is_some())
    {
        return true;
    }
    tmpfs::grow(path, len)
}

/// Used and allowed bytes of the RAM tree that holds `path` (a tmpfs, or the host's RAM layer for a
/// path that is not on a writable disk); `None` for disk files and the kernel's own trees.
/// `statfs` of a path on an ext4: (block size, blocks, free, free for everyone, inodes, free inodes).
/// The mount point of the disk mount `path` lies in (longest match); `None`: no mount at all.
fn mount_of(path: &str) -> Option<String> {
    let m = MOUNTS.lock();
    m.iter()
        .map(|(p, _)| p)
        .filter(|p| {
            p.as_str() == "/" || path == p.as_str() || path.starts_with(&alloc::format!("{p}/"))
        })
        .max_by_key(|p| p.len())
        .cloned()
}

/// `statfs` numbers of the FAT, exFAT or NTFS volume mounted beside "/" that holds `path`:
/// `(block size, blocks, free, available, files, free files)`. A read-only volume (exFAT, NTFS) has
/// nothing available to write; NTFS has no free count here (0).
pub fn mount_space(path: &str) -> Option<(u64, u64, u64, u64, u64, u64)> {
    if tmpfs::is_private(path) || nur_ram(path) {
        return None;
    }
    let m = MOUNTS.lock();
    let (p, mnt) = m
        .iter()
        .filter(|(p, _)| p == "/" || path == p || path.starts_with(&alloc::format!("{p}/")))
        .max_by_key(|(p, _)| p.len())?;
    if p == "/" {
        return None;
    }
    match mnt {
        Mnt::Fat(f) => f
            .space()
            .map(|(bs, blocks, free)| (bs, blocks, free, free, 0, 0)),
        Mnt::Exfat(x) => {
            let (bs, blocks, free) = x.space();
            Some((bs, blocks, free, 0, 0, 0))
        }
        Mnt::Ntfs(n) => Some((4096, n.bytes() / 4096, 0, 0, 0, 0)),
        Mnt::Rw(x) => {
            let (bs, blocks, free) = x.space();
            Some((bs, blocks, free, free, 0, 0))
        }
        Mnt::Ext4(..) | Mnt::Gone => None,
    }
}

pub fn ext4_space(path: &str) -> Option<(u64, u64, u64, u64, u64, u64)> {
    let (i, _) = ext4_at(path)?;
    with_ext4(i, |x| x.space()).flatten()
}

pub fn ram_usage(path: &str) -> Option<(u64, u64)> {
    if path.starts_with("/proc")
        || path.starts_with("/dev")
        || crate::groups::files::is_tree(path)
        || !tmpfs::is_private(path) && (ext4_target(path).is_some() || rw_target(path).is_some())
    {
        return None;
    }
    // a disk mounted beside "/" (a stick, another system's volumes, /boot/efi): its own numbers
    // (`mount_space`), not the RAM layer's – read-only ones included (HW-13 part 2, G1 2026-12-21: `df`
    // showed 24.7 GB for every /media volume and the desktop a 57-GB stick as 23.5 GB)
    if !tmpfs::is_private(path) && !nur_ram(path) && mount_of(path).is_some_and(|m| m != "/") {
        return None;
    }
    // on the FAT test image and without a disk everything written lives in the RAM layer
    tmpfs::usage(path)
}

/// Like [`write_file`] with a buffer that may be shared (it is stored as it is, without a copy).
/// `false`: not stored – see [`store_file_res`].
pub fn store_file(path: &str, data: Arc<Vec<u8>>) -> bool {
    store_file_res(path, data).is_ok()
}

/// Stores a whole file. On a writable ext4 the data is on the medium when this returns `Ok`
/// (blocks written, then the device's write cache flushed); a file the ext4 writer cannot
/// place is **not** kept in memory instead: `Err(-ENOSPC)` (no space) or `Err(-EIO)`, and the
/// disk keeps the old content. RAM trees: `Err(-ENOSPC)` when their quota is exhausted.
pub fn store_file_res(path: &str, data: Arc<Vec<u8>>) -> Result<(), i64> {
    let stored = store_file_inner(path, data, true);
    if stored.is_ok() {
        crate::ftime::touch(path);
        crate::bigfile::forget(path);
    }
    stored
}

/// Whether the kernel makes what is at `path` when somebody asks: nothing is ever stored there.
pub fn is_made(path: &str) -> bool {
    path.starts_with("/proc/")
        || crate::groups::files::is_tree(path)
        || crate::devices::sysfs::is_tree(path)
}

/// Makes the file at `path`, or empties it (`open` with `O_CREAT` or `O_TRUNC`): not on the medium by
/// itself – that comes with what is written, with `fsync`, or a second later (`ext4/journal.rs`).
/// The kernel's control files hold nothing to empty.
pub fn store_empty(path: &str) -> Result<(), i64> {
    let stored = store_file_inner(path, Arc::new(Vec::new()), false);
    if stored.is_ok() {
        crate::ftime::touch(path);
        crate::bigfile::forget(path);
    }
    if is_made(path) {
        Ok(())
    } else {
        stored
    }
}

/// A same-length overwrite of a file on the installation medium's `ULTAR-INSTALL` partition
/// ([`Fat::overwrite_in_place`]); `None`: not such a write.
fn medium_overwrite(path: &str, data: &[u8]) -> Option<bool> {
    if nur_ram(path) {
        return None;
    }
    let m = MOUNTS.lock();
    let (p, mnt) = m
        .iter()
        .filter(|(p, _)| p != "/" && path.starts_with(&alloc::format!("{p}/")))
        .max_by_key(|(p, _)| p.len())?;
    match mnt {
        Mnt::Fat(f) => f.overwrite_in_place(&path[p.len()..], data),
        _ => None,
    }
}

fn store_file_inner(path: &str, data: Arc<Vec<u8>>, durable: bool) -> Result<(), i64> {
    const EIO: i64 = 5;
    const ENOSPC: i64 = 28;
    const EROFS: i64 = 30;
    let ok = |stored: bool| if stored { Ok(()) } else { Err(-ENOSPC) };
    // control files are written directly (syscall::control_write); nothing is ever stored there
    if is_made(path) {
        return Err(-ENOSPC);
    }
    if tmpfs::is_private(path) {
        // a file of a tree that no longer exists is dropped
        return ok(tmpfs::write(path, data));
    }
    // a removable drive's FAT or exFAT (fs_rw): on the medium when this returns, else an error
    if let Some((i, rel)) = rw_target(path) {
        let r = fs_long::store_rw(i, &rel, &data)
            .unwrap_or_else(|| with_rw(i, |x| x.write_file(&rel, &data)).unwrap_or(Err(-EIO)));
        if r.is_ok() {
            tmpfs::discard(path);
        }
        return r;
    }
    if let Some(written) = medium_overwrite(path, &data) {
        crate::kprintln!(
            "[fs] {path}: in place on the installation medium ({} bytes){}",
            data.len(),
            if written { "" } else { " FAILED" }
        );
        tmpfs::discard(path);
        return if written { Ok(()) } else { Err(-EIO) };
    }
    // a stick that was pulled out while a program wrote to it: an error, not a file in memory
    if taken_out(path) {
        return Err(-EIO);
    }
    if fs_late::only_read(path) {
        return Err(-EROFS);
    }
    let Some((i, rel)) = ext4_target(path) else {
        return ok(tmpfs::store(path, data));
    };
    let whole = || {
        with_ext4(i, |x| {
            x.write_file(&rel, &data).map(|()| !durable || x.sync())
        })
    };
    match fs_long::store_ext4(i, &rel, &data, durable).or_else(whole) {
        Some(Ok(done)) => {
            tmpfs::discard(path);
            if done {
                Ok(())
            } else {
                Err(-EIO)
            }
        }
        Some(Err(e)) => {
            let mut w = WARNED.lock();
            if !*w {
                crate::kprintln!("[fs] {path}: {e} - not stored (the caller gets an error)");
                *w = true;
            }
            Err(ext4_errno(e))
        }
        None => Err(-EIO),
    }
}

/// `f` for each FAT partition that has `rel` until one answers: the start partition first. An Ultar stick
/// that is plugged in has the same files; mounted before the disk it took the word that a start went well, and
/// the next start of the disk ran without its display driver (G1, 24.12.2026).
fn fat_with<T>(rel: &str, mut f: impl FnMut(&str, &Fat) -> Option<T>) -> Option<T> {
    let m = MOUNTS.lock();
    let start = |at: &str| matches!(at, "/boot/efi" | "/");
    let own = m.iter().filter(|(at, _)| start(at));
    own.chain(m.iter().filter(|(at, _)| !start(at)))
        .find_map(|(at, mnt)| match mnt {
            Mnt::Fat(x) if x.lookup(rel).is_some() => f(at, x),
            _ => None,
        })
}

/// Datei auf einer FAT-Partition an Ort überschreiben (Selbsttest-Protokoll); liefert den Pfad
pub fn fat_overwrite(rel: &str, data: &[u8]) -> Option<String> {
    fat_with(rel, |at, x| {
        x.overwrite(rel, data)
            .then(|| alloc::format!("{}/{rel}", at.trim_end_matches('/')))
    })
}

/// A file from a FAT partition that has it (the start partition before any other).
pub fn fat_read_any(rel: &str) -> Option<Vec<u8>> {
    fat_with(rel, |_, x| match x.lookup(rel)? {
        (false, size, c) => x.chain(c, size),
        _ => None,
    })
}

/// Datei auf allen FAT-Partitionen überschreiben, die sie haben; liefert die Anzahl
pub fn fat_overwrite_alle(rel: &str, data: &[u8]) -> usize {
    let mut n = 0;
    fat_with(rel, |_, x| {
        n += x.overwrite(rel, data) as usize;
        None::<()>
    });
    n
}

/// FAT-Partition mit dieser Datei vorhanden?
pub fn fat_has(rel: &str) -> bool {
    fat_with(rel, |_, _| Some(())).is_some()
}

/// The host's mounts: (place, file system type, writable).
pub fn mounts() -> Vec<(String, &'static str, bool)> {
    MOUNTS
        .lock()
        .iter()
        .filter(|(_, m)| !matches!(m, Mnt::Gone))
        .map(|(p, m)| {
            let (t, rw) = match m {
                // read only – the start partition is written by the kernel itself, a removable drive's FAT is `Rw`. Said
                // to be writable, the start partition of a built-in disk was a "USB drive" (G1, 24.12.2026)
                Mnt::Fat(_) => ("vfat", !p.starts_with("/media/")),
                Mnt::Exfat(_) => ("exfat", false),
                Mnt::Ntfs(_) => ("ntfs", false),
                Mnt::Rw(x) => (x.kind(), true),
                Mnt::Ext4(_, rw) => ("ext4", *rw),
                Mnt::Gone => ("none", false),
            };
            (p.clone(), t, rw)
        })
        .collect()
}

/// The error number of an ext4 writer's refusal: no room, a missing parent directory (`ENOENT` – with
/// `EIO` instead, `create_dir_all` gave up and the browser never started), a parent that is a file,
/// else `EIO`.
fn ext4_errno(e: &str) -> i64 {
    if e == crate::ext4::NO_SPACE {
        -28
    } else if e == crate::ext4::NO_DIR || e == crate::ext4::NOT_FOUND {
        -2
    } else if e == crate::ext4::NOT_DIR {
        -20
    } else if e == crate::ext4::BAD_NAME {
        // ENAMETOOLONG: a name the directory cannot hold
        -36
    } else if e == crate::ext4::EXISTS {
        -17
    } else if e == crate::ext4::IS_DIR {
        -21
    } else if e == crate::ext4::NOT_EMPTY {
        -39
    } else if e == crate::msg::EXT4_TOO_BIG {
        -27
    } else if e == crate::msg::EXT4_SEALED {
        // EPERM: as Linux for a file sealed with hashes
        -1
    } else if e == crate::msg::EXT4_NOT_FILE {
        // ENXIO: as Linux for a pipe or a device that nobody serves
        -6
    } else if e == crate::msg::EXT4_ENCRYPTED {
        // ENOKEY
        -126
    } else {
        -5
    }
}

pub fn mkdir(path: &str) -> bool {
    mkdir_res(path).is_ok()
}

/// Like [`mkdir`] with the reason of a failure. A directory the ext4 writer cannot make on its disk is
/// an error (`ENOSPC` without room, else `EIO`) – never a directory in memory instead: files in it
/// would seem stored and were not.
pub fn mkdir_res(path: &str) -> Result<(), i64> {
    make_dir(path).inspect(|()| {
        crate::ftime::touch(path);
        crate::ftime::entry(path);
    })
}

/// The making itself ([`mkdir_res`]).
fn make_dir(path: &str) -> Result<(), i64> {
    const EEXIST: i64 = 17;
    const EIO: i64 = 5;
    const ENOSPC: i64 = 28;
    const EROFS: i64 = 30;
    let ok = |done: bool| if done { Ok(()) } else { Err(-EEXIST) };
    if crate::devices::sysfs::is_tree(path) {
        return Err(-EEXIST);
    }
    if tmpfs::is_private(path) {
        return ok(tmpfs::mkdir(path));
    }
    if crate::groups::files::is_tree(path) {
        return ok(crate::groups::files::mkdir(path));
    }
    if stat(path).is_some() {
        return Err(-EEXIST);
    }
    if let Some((i, rel)) = rw_target(path) {
        return with_rw(i, |x| x.mkdir(&rel)).unwrap_or(Err(-EIO));
    }
    if let Some((i, rel)) = ext4_target(path) {
        return match with_ext4(i, |x| x.mkdir(&rel)) {
            Some(Ok(())) => Ok(()),
            // a missing parent is the caller's everyday case (`mkdir -p` walks up on ENOENT): no line
            Some(Err(e)) if e == crate::ext4::NO_DIR || e == crate::ext4::NOT_DIR => {
                Err(ext4_errno(e))
            }
            Some(Err(e)) => {
                crate::kprintln!("[fs] {path}: {e} - Verzeichnis nicht angelegt");
                Err(ext4_errno(e))
            }
            None => Err(-EIO),
        };
    }
    if taken_out(path) {
        return Err(-EIO);
    }
    if fs_late::only_read(path) {
        return Err(-EROFS);
    }
    if tmpfs::store(&alloc::format!("{path}/"), Arc::new(Vec::new())) {
        Ok(())
    } else {
        Err(-ENOSPC)
    }
}

/// A symbolic link on a writable ext4 that belongs to `owner` (user, group); the caller asked whether it may be
/// made there (`isolation/links.rs`). A failure says its reason in the log and has its own number, as with [`mkdir_res`].
pub fn disk_symlink(path: &str, target: &str, owner: (u32, u32)) -> Result<(), i64> {
    const EIO: i64 = 5;
    const EROFS: i64 = 30;
    // (no other file system of a disk holds links here)
    let Some((i, rel)) = ext4_target(path) else {
        return Err(-EROFS);
    };
    match with_ext4(i, |x| x.symlink(&rel, target, owner)) {
        Some(Ok(())) => {
            crate::ftime::entry(path);
            Ok(())
        }
        Some(Err(e)) => {
            crate::kprintln!("[fs] {path}: {e} - link not made");
            Err(ext4_errno(e))
        }
        None => Err(-EIO),
    }
}

/// Removes the file, link or empty directory at `path`; its folder's time is now.
pub fn unlink(path: &str) -> bool {
    let gone = remove(path);
    if gone {
        crate::ftime::entry(path);
    }
    gone
}

/// The removing itself ([`unlink`]).
fn remove(path: &str) -> bool {
    if crate::devices::sysfs::is_tree(path) {
        return false;
    }
    crate::ftime::forget(path);
    crate::bigfile::forget(path);
    if tmpfs::is_private(path) {
        return tmpfs::unlink(path);
    }
    if crate::groups::files::is_tree(path) {
        return crate::groups::files::rmdir(path);
    }
    if tmpfs::discard(path) || tmpfs::discard(&alloc::format!("{path}/")) {
        crate::ftime::beside(path);
        return true;
    }
    if let Some((i, rel)) = rw_target(path) {
        return matches!(with_rw(i, |x| x.remove(&rel)), Some(Ok(())));
    }
    if let Some((i, rel)) = ext4_target(path) {
        if let Some(Ok(())) = with_ext4(i, |x| x.unlink(&rel)) {
            return true;
        }
    }
    false
}

/// Whether `rename_dir` can move `old` to `new`: within one tree in memory, or both on the same writable
/// file system and nothing of the memory layer below `old` (that would stay behind).
pub fn dir_movable(old: &str, new: &str) -> bool {
    if in_memory(old) && in_memory(new) {
        return tmpfs::same_tree(old, new);
    }
    if let (Some((i, _)), Some((j, _))) = (rw_target(old), rw_target(new)) {
        return i == j;
    }
    let (Some((i, _)), Some((j, _))) = (ext4_target(old), ext4_target(new)) else {
        return false;
    };
    let below = alloc::format!("{old}/");
    i == j && !RAM.lock().keys().any(|k| k.starts_with(&below))
}

/// Whether what is at `path` lives in memory and nowhere else.
fn in_memory(path: &str) -> bool {
    tmpfs::is_private(path) || nur_ram(path)
}

/// Moves a directory with its contents in memory or on one writable file system (`rename`; checked with
/// [`dir_movable`] first): the error number of a failure.
pub fn rename_dir(old: &str, new: &str) -> Result<(), i64> {
    move_dir(old, new).inspect(|()| {
        crate::ftime::entry(old);
        crate::ftime::entry(new);
    })
}

/// The moving itself ([`rename_dir`]).
fn move_dir(old: &str, new: &str) -> Result<(), i64> {
    if in_memory(old) {
        return tmpfs::rename_dir(old, new);
    }
    crate::bigfile::forget_below(old);
    if let (Some((i, rel_old)), Some((_, rel_new))) = (rw_target(old), rw_target(new)) {
        return with_rw(i, |x| x.rename(&rel_old, &rel_new)).unwrap_or(Err(-18));
    }
    let (Some((i, rel_old)), Some((_, rel_new))) = (ext4_target(old), ext4_target(new)) else {
        return Err(-18);
    };
    match with_ext4(i, |x| x.rename_dir(&rel_old, &rel_new)) {
        Some(Ok(())) => Ok(()),
        Some(Err(e)) => {
            crate::kprintln!("[fs] {old} -> {new}: {e} - Verzeichnis nicht verschoben");
            Err(ext4_errno(e))
        }
        None => Err(-18),
    }
}

/// Moves a file within one writable file system by its name alone (`rename`): `None` when that is not
/// possible there – another file system, no journal, the memory layer holds it, a FAT where somebody has the
/// new name – the caller copies.
pub fn rename_disk_file(old: &str, new: &str) -> Option<Result<(), i64>> {
    if RAM.lock().contains_key(old) {
        return None;
    }
    let done = rename_on_fat(old, new).or_else(|| rename_on_ext4(old, new))?;
    if done.is_ok() {
        crate::ftime::forget(old);
        crate::ftime::forget(new);
        crate::ftime::entry(old);
        crate::ftime::entry(new);
        tmpfs::discard(new);
        crate::bigfile::forget(old);
        crate::bigfile::forget(new);
    }
    Some(done)
}

fn rename_on_ext4(old: &str, new: &str) -> Option<Result<(), i64>> {
    let ((i, rel_old), (j, rel_new)) = (ext4_target(old)?, ext4_target(new)?);
    if i != j {
        return None;
    }
    let done = with_ext4(i, |x| x.rename_file(&rel_old, &rel_new))??;
    if let Some(e) = done.as_ref().err().filter(|e| ext4_errno(e) == -5) {
        crate::kprintln!("[fs] {old} -> {new}: {e}");
    }
    Some(done.map_err(ext4_errno))
}

/// On a FAT or exFAT. (Until 25.12.2026 every file was copied: a film took minutes or did not fit in the memory, a
/// backup was written twice.)
fn rename_on_fat(old: &str, new: &str) -> Option<Result<(), i64>> {
    let ((i, rel_old), (j, rel_new)) = (rw_target(old)?, rw_target(new)?);
    if i != j {
        return None;
    }
    // (EEXIST: a file that has the new name cannot be replaced in one step, the copy leaves it whole until its
    // successor is)
    with_rw(i, |x| x.rename(&rel_old, &rel_new)).filter(|done| *done != Err(-17))
}

/// A hard link on one writable ext4 file system (`link`): `None` when not possible there (another
/// file system, tmpfs, the memory layer holds the file) – the caller copies; `Some(Err)`: the error.
pub fn disk_hard_link(old: &str, new: &str) -> Option<Result<(), i64>> {
    let ((i, rel_old), (j, rel_new)) = (ext4_target(old)?, ext4_target(new)?);
    if i != j || RAM.lock().contains_key(old) {
        return None;
    }
    Some(match with_ext4(i, |x| x.link(&rel_old, &rel_new))? {
        Ok(()) => {
            crate::ftime::entry(new);
            Ok(())
        }
        Err(e) => Err(ext4_errno(e)),
    })
}

/// The number of inode `ino` on the file system at place `i` of the table: no two entries share one.
fn disk_number(i: usize, ino: u64) -> u64 {
    (i as u64 + 1) << 40 | ino
}

/// Inode number and link count of an entry on an ext4 file system (a hard link shares both; a symbolic
/// link has its own).
pub fn disk_ino_links(path: &str) -> Option<(u64, u64)> {
    if RAM.lock().contains_key(path) {
        return None;
    }
    let (i, rel) = ext4_at(path)?;
    let (ino, links) = with_ext4(i, |x| x.ino_links(&rel))??;
    Some((disk_number(i, ino), links))
}

/// The number (`st_ino`) of the entry at `path`: its inode's on ext4, else what the kernel keeps.
pub fn number(path: &str) -> u64 {
    disk_ino_links(path).map_or_else(|| crate::perm::number(path), |(ino, _)| ino)
}

/// ganzen Inhalt einer Datei lesen
pub fn read_all(path: &str) -> Option<Arc<Vec<u8>>> {
    match open(path)? {
        Node::File(d) => Some(d),
        _ => None,
    }
}

/// Hands the symbolic link at `path` on a writable ext4 to `uid` and `gid` – the link, not what it leads to.
pub fn set_link_owner(path: &str, uid: u32, gid: u32) -> bool {
    let Some((i, rel)) = ext4_target(path) else {
        return false;
    };
    matches!(
        with_ext4(i, |x| x.set_link_owner(&rel, uid, gid)),
        Some(Ok(()))
    )
}

/// Target, owner and group of the symbolic link at `path` on a disk file system, without following it (`None` if
/// the path is not a link). Parent directories must already be free of links (the path walker ensures that).
pub fn disk_link(path: &str) -> Option<(String, u32, u32)> {
    let m = MOUNTS.lock();
    let best = m
        .iter()
        .filter(|(p, _)| p == "/" || path == p || path.starts_with(&alloc::format!("{p}/")))
        .max_by_key(|(p, _)| p.len())?;
    match &best.1 {
        Mnt::Ext4(x, _) => {
            let (target, uid, gid) = x.link_at(&path[best.0.len().min(path.len())..])?;
            // (a drive of the person's: whose it was on another computer says nothing here, `disk_attr`)
            Some(if best.0.starts_with("/media/") {
                (target, 0, 0)
            } else {
                (target, uid, gid)
            })
        }
        Mnt::Fat(_) | Mnt::Exfat(_) | Mnt::Ntfs(_) | Mnt::Rw(_) | Mnt::Gone => None,
    }
}
