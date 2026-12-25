//! NTFS partitions (Windows' own), read-only, below `/media`. The reading is the `ultar-ntfs`
//! crate (the `ntfs` crate behind a small interface, tested on the development machine on a
//! real volume and on damaged ones); this file gives it the disk and turns its answers into the
//! kernel's nodes. A small file is read whole when it is opened, a large one page by page
//! ([`Ntfs::read_at`], `bigfile.rs`).

use super::fs_exfat::Part;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_ntfs::{Disk, Layout, Volume};

/// Largest file read whole (the same bound as for ext4).
const MAX_FILE: u64 = 1 << 31;

/// A partition and its length.
struct Sized(Part, u64);

impl Disk for Sized {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool {
        ultar_exfat::Disk::read(&mut self.0, offset, buf)
    }

    fn size(&self) -> u64 {
        self.1
    }
}

/// A mounted NTFS partition.
pub struct Ntfs {
    volume: Volume,
    disk: usize,
    start: u64,
    bytes: u64,
    /// The volume's name (for the boot log).
    pub label: String,
    /// The large file read last and where its bytes lie: found once, not again for every piece (the
    /// volume is never written).
    last: spin::Mutex<Option<(String, Layout)>>,
}

impl Ntfs {
    /// The block device this one lies on.
    pub fn disk(&self) -> usize {
        self.disk
    }
    /// Bytes of the volume.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// The NTFS volume that starts at sector `start` of `disk` and is `sectors` long.
    pub fn probe(disk: usize, start: u64, sectors: u64) -> Option<Ntfs> {
        let bytes = sectors.checked_mul(512).filter(|b| *b > 0)?;
        let mut part = Sized(Part { disk, start }, bytes);
        let volume = Volume::open(&mut part).ok()?;
        let label = volume.label(&mut part).unwrap_or_default();
        Some(Ntfs {
            volume,
            disk,
            start,
            bytes,
            label,
            last: spin::Mutex::new(None),
        })
    }

    fn part(&self) -> Sized {
        Sized(
            Part {
                disk: self.disk,
                start: self.start,
            },
            self.bytes,
        )
    }

    /// Folder or file at `rel`: whether it is a folder, and its size.
    pub fn lookup(&self, rel: &str) -> Option<(bool, u64)> {
        self.volume.stat(&mut self.part(), rel).ok()
    }

    /// The entries of the folder at `rel`: name, folder, size.
    pub fn list(&self, rel: &str) -> Option<Vec<(String, bool, u64)>> {
        let entries = self.volume.list(&mut self.part(), rel).ok()?;
        Some(
            entries
                .into_iter()
                .map(|e| (e.name, e.dir, e.size))
                .collect(),
        )
    }

    /// Reads the file at `rel` from byte `at` on; the bytes read.
    pub fn read_at(&self, rel: &str, at: u64, buf: &mut [u8]) -> Option<usize> {
        let mut last = self.last.lock();
        if last.as_ref().is_none_or(|l| l.0 != rel) {
            // it outlives the reader: the kernel's
            *last = crate::heap::kernel(|| {
                let layout = self.volume.layout(&mut self.part(), rel).ok()?;
                Some((String::from(rel), layout))
            });
        }
        last.as_ref()?.1.read(&mut self.part(), at, buf).ok()
    }

    /// The whole file at `rel` (one from `bigfile::MIN_BYTES` on is opened piece by piece instead).
    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        let (dir, size) = self.lookup(rel)?;
        if dir || size > MAX_FILE {
            return None;
        }
        let mut data = crate::mem::try_vec(size as usize)?;
        let got = self.volume.read(&mut self.part(), rel, 0, &mut data).ok()?;
        (got == data.len()).then_some(data)
    }
}
