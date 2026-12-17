//! File systems of disks that appear after the start: a disk behind a driver process
//! (`svcdev/pci/block.rs`) is announced when its driver runs, long after [`super::mount`] looked
//! at the disks. Its file systems are mounted below `/media`, read only, like those of any disk
//! that is not the system's own. Never called from the driver's own thread: the probing reads the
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

/// First sectors of the partitions of `disk` (GPT), and 0 for a file system on the whole disk.
fn starts(disk: usize) -> Vec<(u64, u64)> {
    let mut out = vec![(0, 0)];
    let Some(h) = rd(disk, 1, 1).filter(|h| &h[0..8] == b"EFI PART") else { return out };
    let (lba, cnt, esz) = (le32(&h, 72) | le32(&h, 76) << 32, le32(&h, 80).min(128) as usize, le32(&h, 84) as usize);
    let Some(table) = Some(esz).filter(|e| gpt_entry_size_ok(*e)).and_then(|e| rd(disk, lba, (cnt * e).div_ceil(512))) else { return out };
    for e in table.chunks_exact(esz).take(cnt).filter(|e| e[..16].iter().any(|&x| x != 0)) {
        let (first, last) = (le32(e, 32) | le32(e, 36) << 32, le32(e, 40) | le32(e, 44) << 32);
        out.push((first, (last + 1).saturating_sub(first)));
    }
    out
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
            let (m, kind) = if let Some(x) = crate::ext4::Ext4::probe(disk, p) {
                (Mnt::Ext4(x, false), "ext4")
            } else if let Some(f) = try_fat(disk, p) {
                (Mnt::Fat(f), "FAT")
            } else if let Some(x) = fs_exfat::Exfat::probe(disk, p) {
                (Mnt::Exfat(x), "exFAT")
            } else if let Some(x) = fs_ntfs::Ntfs::probe(disk, p, sectors) {
                (Mnt::Ntfs(x), "NTFS")
            } else {
                continue;
            };
            said.push(alloc::format!("[fs] {kind} auf {dname}:{p} als {at} (nur lesen, nachtraeglich)"));
            MOUNTS.lock().push((at, m));
            found += 1;
        }
        if found == 0 {
            said.push(alloc::format!("[fs] {dname}: kein bekanntes dateisystem"));
        }
    }
    said
}
