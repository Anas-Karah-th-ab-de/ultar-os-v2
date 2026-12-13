//! exFAT partitions (a Windows-formatted stick, card or data partition), read-only, below
//! `/media`. The file system logic is the `ultar-exfat` crate (pure, tested on the development
//! machine); this file gives it the disk and turns its answers into the kernel's nodes.
//!
//! A file is read whole when it is opened, as the FAT and ext4 readers do; one that does not
//! fit into the memory that may be asked for is refused, never cut short.

use alloc::string::String;
use alloc::vec::Vec;
use ultar_exfat::{Disk, ExFat, Node};

/// Largest file opened (the same bound as for ext4).
const MAX_FILE: u64 = 1 << 31;
/// Sectors read at once.
const RUN: u64 = 128;

/// A partition of a disk, read at byte offsets.
pub(super) struct Part {
    pub(super) disk: usize,
    pub(super) start: u64,
}

impl Disk for Part {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool {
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
    disk: usize,
    start: u64,
    /// The volume's name (for the boot log).
    pub label: String,
}

impl Exfat {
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

    /// The whole file at `rel`.
    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        let file = self.node(rel).filter(|n| !n.dir && n.size <= MAX_FILE)?;
        let mut data = crate::mem::try_vec(file.size as usize)?;
        let got = self.fs.read(&mut self.part(), &file, 0, &mut data).ok()?;
        (got == data.len()).then_some(data)
    }
}
