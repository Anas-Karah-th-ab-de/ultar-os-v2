//! File systems of disks that appear after the start: a disk behind a driver process
//! (`svcdev/pci/block.rs`) is announced when its driver runs, long after [`super::mount`] looked
//! at the disks. Its file systems are mounted below `/media`, read only like those of any disk
//! that is not the system's own – writable on a removable drive (`fs_rw`). Never called from the driver's own thread: the probing reads the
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
    let n = BLOCK.try_lock().map(|b| b.len());
    let seen = SEEN.load(Ordering::Relaxed);
    if seen == usize::MAX || n.is_none_or(|n| n <= seen) || crate::svcdev::pci::block::serves(crate::proc::current()) {
        return;
    }
    for l in mount_late() {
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
        let mut found = 0;
        for (p, sectors) in starts(disk) {
            let at = alloc::format!("/media/{dname}-{p}");
            // (mount, type, how): a removable drive's file systems are written (fs_rw::removable)
            let (m, kind, how) = if let Some(x) = crate::ext4::Ext4::probe(disk, p) {
                let rw = super::fs_rw::removable(disk) && x.writable();
                (Mnt::Ext4(x, rw), "ext4", if rw { "writable" } else { "nur lesen" })
            } else if let Some((x, kind, repaired)) = super::fs_rw::Rw::probe(disk, p) {
                (Mnt::Rw(x), kind, if repaired { "writable, repaired" } else { "writable" })
            } else if let Some(f) = try_fat(disk, p) {
                (Mnt::Fat(f), "FAT", "nur lesen")
            } else if let Some(x) = fs_exfat::Exfat::probe(disk, p) {
                (Mnt::Exfat(x), "exFAT", "nur lesen")
            } else if let Some(x) = fs_ntfs::Ntfs::probe(disk, p, sectors) {
                (Mnt::Ntfs(x), "NTFS", "nur lesen")
            } else {
                continue;
            };
            said.push(alloc::format!("[fs] {kind} auf {dname}:{p} als {at} ({how}, nachtraeglich)"));
            MOUNTS.lock().push((at, m));
            found += 1;
        }
        if found == 0 {
            said.push(alloc::format!("[fs] {dname}: kein bekanntes dateisystem"));
        }
    }
    said
}
