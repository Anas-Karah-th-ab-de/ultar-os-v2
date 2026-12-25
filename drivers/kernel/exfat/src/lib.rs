//! exFAT, read-only, as pure logic for the Ultar kernel.
//!
//! exFAT is what Windows (and cameras, phones) put on sticks and cards larger than 32 GiB and
//! on shared data partitions. This crate reads such a volume: its name, its folders, its files.
//! It never writes. The kernel hands it a [`Disk`] (reads at byte offsets of the partition) and
//! mounts the result read-only below `/media`.
//!
//! Every byte of the volume is hostile input (a prepared stick): all sizes are checked against
//! the volume, every cluster number against the cluster count, every chain and every folder is
//! bounded, and nothing here can panic on what a disk says.
//!
//! Not read: the transactional variant (TexFAT), the allocation bitmap (not needed to read),
//! the up-case table (names are compared without regard to case by Unicode rules instead).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

mod dir;

use alloc::string::String;
use alloc::vec::Vec;

pub use dir::Node;

/// Most entries of one folder that are read (a folder larger than this is cut off).
pub const MAX_ENTRIES: usize = 65_536;

/// The partition, read at byte offsets.
pub trait Disk {
    /// Fills `buf` from `offset`; `false` when that cannot be read (outside, or an I/O error).
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool;
}

/// Why a volume, a folder or a file could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Not an exFAT volume.
    NotExfat,
    /// The volume contradicts itself (sizes, cluster numbers, a chain that runs in a circle).
    Damaged,
    /// The disk could not be read.
    Io,
    /// No such file or folder.
    NotFound,
    /// A file where a folder is needed, or the other way round.
    WrongKind,
}

/// An opened exFAT volume: where its parts lie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExFat {
    sector: u64,
    cluster: u64,
    fat_at: u64,
    fat_entries: u64,
    heap_at: u64,
    clusters: u32,
    root: u32,
    /// PercentInUse of the boot sector (0..=100; 0xff: not known).
    in_use: u8,
}

fn le32(b: &[u8], at: usize) -> u32 {
    let mut v = [0u8; 4];
    v.copy_from_slice(&b[at..at + 4]);
    u32::from_le_bytes(v)
}

fn le64(b: &[u8], at: usize) -> u64 {
    let mut v = [0u8; 8];
    v.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(v)
}

impl ExFat {
    /// Reads the boot sector and checks that everything it names lies inside the volume.
    pub fn open(disk: &mut impl Disk) -> Result<ExFat, Error> {
        let mut boot = [0u8; 512];
        if !disk.read(0, &mut boot) {
            return Err(Error::Io);
        }
        let zeros = boot[11..64].iter().all(|b| *b == 0);
        if &boot[3..11] != b"EXFAT   " || boot[510..512] != [0x55, 0xAA] || !zeros {
            return Err(Error::NotExfat);
        }
        let (sector_shift, cluster_shift) = (u32::from(boot[108]), u32::from(boot[109]));
        if !(9..=12).contains(&sector_shift) || cluster_shift > 25 - sector_shift {
            return Err(Error::Damaged);
        }
        let sector = 1u64 << sector_shift;
        let volume = le64(&boot, 72).checked_mul(sector).ok_or(Error::Damaged)?;
        let fat_at = u64::from(le32(&boot, 80)) * sector;
        let fat_bytes = u64::from(le32(&boot, 84)) * sector;
        let heap_at = u64::from(le32(&boot, 88)) * sector;
        let (clusters, root) = (le32(&boot, 92), le32(&boot, 96));
        let cluster = sector << cluster_shift;
        let heap_end = heap_at.checked_add(u64::from(clusters) * cluster);
        let inside = fat_at >= sector
            && fat_at
                .checked_add(fat_bytes)
                .is_some_and(|end| end <= heap_at)
            && heap_end.is_some_and(|end| end <= volume)
            && fat_bytes / 4 >= u64::from(clusters) + 2;
        let fs = ExFat {
            sector,
            cluster,
            fat_at,
            fat_entries: fat_bytes / 4,
            heap_at,
            clusters,
            root,
            in_use: boot[112],
        };
        if !inside || clusters == 0 || !fs.valid(root) {
            return Err(Error::Damaged);
        }
        Ok(fs)
    }

    /// `(cluster bytes, clusters, free clusters)`: the free count from the boot sector's
    /// PercentInUse (whole percent; 0 when it is not known).
    pub fn space(&self) -> (u64, u64, u64) {
        let clusters = u64::from(self.clusters);
        let free = match self.in_use {
            p @ 0..=100 => clusters * u64::from(100 - p) / 100,
            _ => 0,
        };
        (self.cluster, clusters, free)
    }

    /// Bytes of one cluster.
    pub fn cluster_size(&self) -> u64 {
        self.cluster
    }

    /// Bytes of one sector.
    pub fn sector_size(&self) -> u64 {
        self.sector
    }

    fn valid(&self, cluster: u32) -> bool {
        cluster >= 2 && cluster - 2 < self.clusters
    }

    fn offset(&self, cluster: u32) -> Result<u64, Error> {
        if !self.valid(cluster) {
            return Err(Error::Damaged);
        }
        Ok(self.heap_at + u64::from(cluster - 2) * self.cluster)
    }

    /// The cluster after `cluster` in its chain (`None`: it was the last one).
    fn next(&self, disk: &mut impl Disk, cluster: u32) -> Result<Option<u32>, Error> {
        if u64::from(cluster) >= self.fat_entries {
            return Err(Error::Damaged);
        }
        let mut entry = [0u8; 4];
        if !disk.read(self.fat_at + u64::from(cluster) * 4, &mut entry) {
            return Err(Error::Io);
        }
        match u32::from_le_bytes(entry) {
            0xFFFF_FFF8..=0xFFFF_FFFF => Ok(None),
            next if self.valid(next) => Ok(Some(next)),
            _ => Err(Error::Damaged),
        }
    }

    /// Reads up to `buf.len()` bytes at `offset` of the data that starts at cluster `first`
    /// and is `size` bytes long; `contiguous`: its clusters follow each other without the
    /// table. Gives the bytes read (0 at or behind the end).
    fn read_data(
        &self,
        disk: &mut impl Disk,
        (first, size, contiguous): (u32, u64, bool),
        offset: u64,
        buf: &mut [u8],
    ) -> Result<usize, Error> {
        if offset >= size || buf.is_empty() {
            return Ok(0);
        }
        let want = (size - offset).min(buf.len() as u64) as usize;
        let mut skip = offset / self.cluster;
        let mut cluster = first;
        if contiguous {
            let ahead = u32::try_from(skip).map_err(|_| Error::Damaged)?;
            cluster = first.checked_add(ahead).ok_or(Error::Damaged)?;
            skip = 0;
        }
        // a chain cannot be longer than the volume has clusters: a circle ends here
        let mut steps = u64::from(self.clusters);
        while skip > 0 {
            cluster = self.next(disk, cluster)?.ok_or(Error::Damaged)?;
            skip -= 1;
            steps = steps.checked_sub(1).ok_or(Error::Damaged)?;
        }
        let (mut done, mut within) = (0usize, (offset % self.cluster) as usize);
        while done < want {
            let n = (want - done).min(self.cluster as usize - within);
            let at = self.offset(cluster)? + within as u64;
            if !disk.read(at, &mut buf[done..done + n]) {
                return Err(Error::Io);
            }
            done += n;
            within = 0;
            if done < want {
                cluster = if contiguous {
                    cluster.checked_add(1).ok_or(Error::Damaged)?
                } else {
                    self.next(disk, cluster)?.ok_or(Error::Damaged)?
                };
                steps = steps.checked_sub(1).ok_or(Error::Damaged)?;
            }
        }
        Ok(want)
    }

    /// The root folder.
    pub fn root(&self) -> Node {
        Node::folder(self.root)
    }

    /// Reads from the file `file` at `offset`; gives the bytes read (0 at the end). Bytes
    /// behind what was really written (the valid length) read as zeros.
    pub fn read(
        &self,
        disk: &mut impl Disk,
        file: &Node,
        offset: u64,
        buf: &mut [u8],
    ) -> Result<usize, Error> {
        if file.dir {
            return Err(Error::WrongKind);
        }
        if offset >= file.size {
            return Ok(0);
        }
        let want = (file.size - offset).min(buf.len() as u64) as usize;
        let data = (file.first, file.valid.min(file.size), file.contiguous);
        let got = self.read_data(disk, data, offset, &mut buf[..want])?;
        buf[got..want].fill(0);
        Ok(want)
    }

    /// The entries of the folder `dir` (at most [`MAX_ENTRIES`]) and the volume's name when
    /// `dir` is the root and has one.
    pub fn list(
        &self,
        disk: &mut impl Disk,
        dir: &Node,
    ) -> Result<(Vec<Node>, Option<String>), Error> {
        if !dir.dir {
            return Err(Error::WrongKind);
        }
        let mut raw = Vec::new();
        let mut cluster = Some(dir.first);
        let mut left = u64::from(self.clusters);
        let limit = MAX_ENTRIES * 3 * 32;
        while let Some(c) = cluster {
            if raw.len() >= limit {
                break;
            }
            let at = raw.len();
            // (a cluster has up to 32 MiB: no memory for it is an error, not the end of the kernel)
            raw.try_reserve_exact(self.cluster as usize)
                .map_err(|_| Error::Io)?;
            raw.resize(at + self.cluster as usize, 0);
            if !disk.read(self.offset(c)?, &mut raw[at..]) {
                return Err(Error::Io);
            }
            cluster = if dir.contiguous {
                let more = (raw.len() as u64) < dir.size;
                more.then(|| c.wrapping_add(1))
            } else {
                self.next(disk, c)?
            };
            left = left.checked_sub(1).ok_or(Error::Damaged)?;
        }
        Ok(dir::parse(&raw, |c| self.valid(c)))
    }

    /// The file or folder at `path` (parts separated by `/`; names compared without regard
    /// to case). The empty path is the root.
    pub fn lookup(&self, disk: &mut impl Disk, path: &str) -> Result<Node, Error> {
        let mut node = self.root();
        for part in path.split('/').filter(|p| !p.is_empty() && *p != ".") {
            let (entries, _) = self.list(disk, &node)?;
            node = entries
                .into_iter()
                .find(|e| dir::same_name(&e.name, part))
                .ok_or(Error::NotFound)?;
        }
        Ok(node)
    }
}

#[cfg(test)]
mod tests;
