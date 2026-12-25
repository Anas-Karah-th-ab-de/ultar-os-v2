//! The cluster table (FAT) in memory while a volume is mounted: read once, every change noted by
//! its sector and written to all copies on the disk together.

use crate::common::{read_bytes, room, write_bytes, Dev, Error, R};
use alloc::collections::BTreeSet;
use alloc::vec::Vec;

pub(crate) struct Table {
    raw: Vec<u32>,
    /// Bytes of one entry (2: FAT16, 4: FAT32 and exFAT).
    width: u64,
    /// The bits of an entry that count (FAT32: the high four are kept as they are).
    mask: u32,
    /// Clusters of the volume (numbers `2..clusters + 2`).
    pub(crate) clusters: u32,
    /// Sectors (of 512 bytes, from the table's start) changed since the last [`Table::store`].
    changed: BTreeSet<u64>,
}

/// Entries read at once.
const PIECE: u64 = 1 << 16;

impl Table {
    /// Reads `entries` entries of `width` bytes at byte `at`.
    pub(crate) fn load(
        dev: &mut impl Dev,
        at: u64,
        (width, mask): (u64, u32),
        clusters: u32,
    ) -> R<Table> {
        let entries = u64::from(clusters) + 2;
        let mut raw = Vec::new();
        room(&mut raw, entries as usize)?;
        for from in (0..entries).step_by(PIECE as usize) {
            let n = PIECE.min(entries - from);
            let bytes = read_bytes(dev, at + from * width, (n * width) as usize)?;
            raw.extend(bytes.chunks_exact(width as usize).map(|c| {
                if width == 2 {
                    u32::from(u16::from_le_bytes([c[0], c[1]]))
                } else {
                    u32::from_le_bytes([c[0], c[1], c[2], c[3]])
                }
            }));
        }
        Ok(Table {
            raw,
            width,
            mask,
            clusters,
            changed: BTreeSet::new(),
        })
    }

    pub(crate) fn valid(&self, c: u32) -> bool {
        c >= 2 && c - 2 < self.clusters
    }

    pub(crate) fn get(&self, c: u32) -> u32 {
        self.raw.get(c as usize).map_or(0, |v| v & self.mask)
    }

    pub(crate) fn set(&mut self, c: u32, v: u32) {
        let Some(slot) = self.raw.get_mut(c as usize) else {
            return;
        };
        let new = (*slot & !self.mask) | (v & self.mask);
        if new != *slot {
            *slot = new;
            self.changed.insert(u64::from(c) * self.width / 512);
        }
    }

    /// The value that ends a chain.
    pub(crate) fn eoc(&self) -> u32 {
        self.mask
    }

    pub(crate) fn is_end(&self, v: u32) -> bool {
        v >= self.mask - 7
    }

    /// The value of a cluster marked bad.
    pub(crate) fn bad(&self) -> u32 {
        self.mask - 8
    }

    /// The chain from `first`; `Damaged` when it leaves the volume, meets a free or bad
    /// cluster or runs in a circle.
    pub(crate) fn chain(&self, first: u32) -> R<Vec<u32>> {
        let mut out = Vec::new();
        let mut c = first;
        loop {
            if !self.valid(c) || out.len() as u32 >= self.clusters {
                return Err(Error::Damaged);
            }
            out.try_reserve(1).map_err(|_| Error::NoMemory)?;
            out.push(c);
            let next = self.get(c);
            if self.is_end(next) {
                return Ok(out);
            }
            if next == 0 || next == self.bad() {
                return Err(Error::Damaged);
            }
            c = next;
        }
    }

    /// Links `clusters` into one chain (in their order).
    pub(crate) fn link(&mut self, clusters: &[u32]) {
        for w in clusters.windows(2) {
            self.set(w[0], w[1]);
        }
        if let Some(last) = clusters.last() {
            let end = self.eoc();
            self.set(*last, end);
        }
    }

    /// The raw value of entry `c` (FAT\[1\] holds the clean bit).
    pub(crate) fn raw(&self, c: usize) -> u32 {
        self.raw.get(c).copied().unwrap_or(0)
    }

    pub(crate) fn set_raw(&mut self, c: usize, v: u32) {
        if let Some(slot) = self.raw.get_mut(c) {
            if *slot != v {
                *slot = v;
                self.changed.insert(c as u64 * self.width / 512);
            }
        }
    }

    /// Marks every sector changed (the repair writes the whole table to every copy).
    pub(crate) fn touch_all(&mut self) {
        let sectors = (self.raw.len() as u64 * self.width).div_ceil(512);
        self.changed.extend(0..sectors);
    }

    /// Writes the changed sectors to the copies that start at the byte offsets `copies`.
    pub(crate) fn store(&mut self, dev: &mut impl Dev, copies: &[u64]) -> R<()> {
        let per = (512 / self.width) as usize;
        let mut runs: Vec<(u64, u64)> = Vec::new();
        for s in &self.changed {
            match runs.last_mut() {
                Some((start, n)) if *start + *n == *s && *n < 128 => *n += 1,
                _ => runs.push((*s, 1)),
            }
        }
        for (start, n) in runs {
            let mut bytes = Vec::with_capacity((n * 512) as usize);
            for i in start as usize * per..(start + n) as usize * per {
                let v = self.raw.get(i).copied().unwrap_or(0);
                if self.width == 2 {
                    bytes.extend_from_slice(&(v as u16).to_le_bytes());
                } else {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
            for base in copies {
                // the end of the last sector may lie past the entries: keep what the disk has there
                let have = read_bytes(dev, base + start * 512, bytes.len())?;
                let used = ((self.raw.len() - (start as usize * per).min(self.raw.len()))
                    * self.width as usize)
                    .min(bytes.len());
                let mut out = have;
                out[..used].copy_from_slice(&bytes[..used]);
                write_bytes(dev, base + start * 512, &out)?;
            }
        }
        self.changed.clear();
        Ok(())
    }

    /// Clusters whose entry is 0, from `from` on, wrapping; at most `n`.
    pub(crate) fn free_from(&self, from: u32, n: usize, taken: impl Fn(u32) -> bool) -> Vec<u32> {
        let mut out = Vec::new();
        let count = self.clusters;
        let start = if self.valid(from) { from - 2 } else { 0 };
        for k in 0..count {
            if out.len() == n {
                break;
            }
            let c = 2 + (start + k) % count;
            if !taken(c) {
                out.push(c);
            }
        }
        out
    }
}
