//! exFAT partitions (a Windows-formatted stick, card or data partition), read-only, below
//! `/media`. The file system logic is the `ultar-exfat` crate (pure, tested on the development
//! machine); this file gives it the disk and turns its answers into the kernel's nodes.
//!
//! A small file is read whole when it is opened, as the FAT and ext4 readers do; a large one page by
//! page ([`Exfat::read_at`], `bigfile.rs`), whatever its size.

use alloc::string::String;
use alloc::vec::Vec;
use ultar_exfat::{Disk, ExFat, Node};

/// Largest file read whole (the same bound as for ext4).
const MAX_FILE: u64 = 1 << 31;
/// Sectors read at once.
const RUN: u64 = 128;

/// A partition of a disk, read at byte offsets.
pub(super) struct Part {
    pub(super) disk: usize,
    pub(super) start: u64,
}

/// The last 4 KiB of a cluster table read (disk, first sector, bytes): following the chain of a large file
/// asks for one entry of 4 bytes after the other. The partitions read here are never written.
static TABLE: spin::Mutex<(usize, u64, Vec<u8>)> = spin::Mutex::new((usize::MAX, 0, Vec::new()));

impl Part {
    /// The 4 bytes at `offset` out of [`TABLE`].
    fn entry(&self, offset: u64) -> Option<[u8; 4]> {
        let first = self.start.checked_add(offset / 4096 * 8)?;
        let at = (offset % 4096) as usize;
        let mut t = TABLE.lock();
        if (t.0, t.1) != (self.disk, first) || t.2.is_empty() {
            // it outlives the reader: the kernel's
            let b = crate::heap::kernel(|| super::rd(self.disk, first, 8))?;
            *t = (self.disk, first, b);
        }
        t.2.get(at..at + 4)?.try_into().ok()
    }
}

impl Disk for Part {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool {
        if let (4, Some(e)) = (buf.len(), self.entry(offset).filter(|_| offset % 4 == 0)) {
            buf.copy_from_slice(&e);
            return true;
        }
        let Some(end) = offset.checked_add(buf.len() as u64) else {
            return false;
        };
        let (mut sector, last) = (offset / 512, end.div_ceil(512));
        let mut done = 0usize;
        while sector < last {
            let n = (last - sector).min(RUN);
            let Some(lba) = self.start.checked_add(sector) else {
                return false;
            };
            let Some(block) = super::rd(self.disk, lba, n as usize) else {
                return false;
            };
            // the part of this run that lies inside the wanted bytes
            let from = if sector * 512 < offset {
                (offset - sector * 512) as usize
            } else {
                0
            };
            let take = (block.len() - from).min(buf.len() - done);
            buf[done..done + take].copy_from_slice(&block[from..from + take]);
            done += take;
            sector += n;
        }
        done == buf.len()
    }
}

/// A mounted exFAT partition.
pub struct Exfat {
    fs: ExFat,
    pub disk: usize,
    start: u64,
    /// The volume's name (for the boot log).
    pub label: String,
}

impl Exfat {
    /// `(cluster bytes, clusters, free clusters)` – free from the boot sector's PercentInUse.
    pub fn space(&self) -> (u64, u64, u64) {
        self.fs.space()
    }

    /// The exFAT volume that starts at sector `start` of `disk`, when there is one.
    pub fn probe(disk: usize, start: u64) -> Option<Exfat> {
        let mut part = Part { disk, start };
        let fs = ExFat::open(&mut part).ok()?;
        let label = fs.list(&mut part, &fs.root()).ok()?.1.unwrap_or_default();
        Some(Exfat {
            fs,
            disk,
            start,
            label,
        })
    }

    /// The disk it lies on.
    pub fn disk(&self) -> usize {
        self.disk
    }

    fn part(&self) -> Part {
        Part {
            disk: self.disk,
            start: self.start,
        }
    }

    /// Folder or file at `rel`: whether it is a folder, and its size.
    pub fn lookup(&self, rel: &str) -> Option<(bool, u64)> {
        let node = self.fs.lookup(&mut self.part(), rel).ok()?;
        Some((node.dir, if node.dir { 0 } else { node.size }))
    }

    fn node(&self, rel: &str) -> Option<Node> {
        self.fs.lookup(&mut self.part(), rel).ok()
    }

    /// The entries of the folder at `rel`: name, folder, size.
    pub fn list(&self, rel: &str) -> Option<Vec<(String, bool, u64)>> {
        let dir = self.node(rel).filter(|n| n.dir)?;
        let (nodes, _) = self.fs.list(&mut self.part(), &dir).ok()?;
        Some(
            nodes
                .into_iter()
                .map(|n| (n.name, n.dir, if n.dir { 0 } else { n.size }))
                .collect(),
        )
    }

    /// Reads the file at `rel` from byte `at` on; the bytes read.
    pub fn read_at(&self, rel: &str, at: u64, buf: &mut [u8]) -> Option<usize> {
        let file = self.node(rel).filter(|n| !n.dir)?;
        self.fs.read(&mut self.part(), &file, at, buf).ok()
    }

    /// The whole file at `rel` (one from `bigfile::MIN_BYTES` on is opened piece by piece instead).
    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        let file = self.node(rel).filter(|n| !n.dir && n.size <= MAX_FILE)?;
        let mut data = crate::mem::try_vec(file.size as usize)?;
        let got = self.fs.read(&mut self.part(), &file, 0, &mut data).ok()?;
        (got == data.len()).then_some(data)
    }
}
