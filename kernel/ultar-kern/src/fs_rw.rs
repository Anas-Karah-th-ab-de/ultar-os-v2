//! Writable FAT16/FAT32 and exFAT on removable drives (USB sticks, memory cards; OFFEN-PLAN
//! 9.10c): mounted below `/media` like the read-only ones, but files, folders, removing and
//! renaming go to the drive. The file system logic is the `ultar-fatw` crate (pure, tested on
//! the development machine against `fsck.fat`/`fsck.exfat`, also with a hard stop after every
//! sector written); this file gives it the disk.
//!
//! Every change is on the medium when the call returns (the device's write cache flushed), and
//! the volume is marked clean again; a volume found dirty at the mount (a hard stop, a stick
//! pulled out elsewhere) is repaired first. A file larger than the memory it may take is written
//! piece by piece (`fs_piece.rs`), a large one read page by page (`bigfile.rs`).

use super::{rd, Node};
use crate::driver::BLOCK;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;
use ultar_fatw::{Dev, Error, ExFat, Fat, Item, Ns, Reading, Times};

/// Sectors read or written at once.
const RUN: u64 = 1024;
/// Largest file read whole (the same bound as for ext4).
const MAX_FILE: u64 = 1 << 31;

/// A partition, read and written in whole sectors.
pub(super) struct Part {
    disk: usize,
    start: u64,
}

impl Dev for Part {
    fn read(&mut self, at: u64, buf: &mut [u8]) -> bool {
        let mut done = 0usize;
        while done < buf.len() {
            let n = ((buf.len() - done) as u64 / 512).min(RUN);
            let Some(lba) = self.start.checked_add(at / 512 + done as u64 / 512) else {
                return false;
            };
            let Some(b) = rd(self.disk, lba, n as usize) else {
                return false;
            };
            buf[done..done + b.len()].copy_from_slice(&b);
            done += b.len();
        }
        true
    }

    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        let mut done = 0usize;
        while done < data.len() {
            let n = ((data.len() - done) / 512).min(RUN as usize);
            let Some(lba) = self.start.checked_add(at / 512 + done as u64 / 512) else {
                return false;
            };
            if crate::driver::write_dev(
                &mut BLOCK.lock(),
                self.disk,
                lba,
                &data[done..done + n * 512],
            )
            .is_err()
            {
                return false;
            }
            done += n * 512;
        }
        true
    }

    fn flush(&mut self) -> bool {
        crate::driver::flush_dev(&mut BLOCK.lock(), self.disk).is_ok()
    }
}

enum Vol {
    Fat(Fat),
    Exfat(ExFat),
}

/// A writable FAT or exFAT partition.
pub struct Rw {
    vol: Vol,
    disk: usize,
    start: u64,
    /// The folder looked into last, until something changes: who asks for the size, the kind and the times of
    /// everything in it (`ls -l`, "Files") had it read from the drive several times for every name before.
    seen: Mutex<Option<(String, Arc<Vec<Item>>)>>,
}

/// Most entries of a folder that is remembered.
const SEEN_MAX: usize = 10_000;

/// Whether the disk `disk` is a removable one (a USB drive, a memory card, a drive put into a hot-plug slot or a
/// dock): by the names the kernel gives them (`usb<n>`, `sd<n>`, `ext<n>`; as `ultar-hal-linux`
/// `Medium::of_kernel_mount`), or a driver process's disk behind a USB or SD host controller.
pub fn removable(disk: usize) -> bool {
    let (name, view) = BLOCK
        .lock()
        .get(disk)
        .map(|d| (d.name(), d.laufwerk()))
        .unwrap_or_default();
    // an opened encrypted drive: as the disk it lies on
    if let Some(v) = view {
        return v.writable();
    }
    let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    ["usb", "sd", "ext"]
        .iter()
        .any(|k| name.strip_prefix(k).is_some_and(numeric))
        || crate::svcdev::pci::block::removable(disk)
}

/// Whether the file system at sector `start` of `disk` is written: on a removable disk, or in a partition this system
/// made on a built-in one (`fs_late::own`). What other systems made there is only read.
pub fn writable(disk: usize, start: u64) -> bool {
    removable(disk) || super::fs_late::own(disk, start)
}

impl Rw {
    fn new(vol: Vol, disk: usize, start: u64) -> Rw {
        Rw {
            vol,
            disk,
            start,
            seen: Mutex::new(None),
        }
    }

    /// The block device this one lies on.
    pub fn disk(&self) -> usize {
        self.disk
    }
    /// The writable FAT or exFAT volume at sector `start` of `disk` ([`writable`]; repaired first
    /// when it is marked dirty); the line for the log.
    pub fn probe(disk: usize, start: u64) -> Option<(Rw, &'static str, bool)> {
        if !writable(disk, start) {
            return None;
        }
        let mut part = Part { disk, start };
        if let Ok((f, repaired)) = Fat::mount(&mut part) {
            return Some((Rw::new(Vol::Fat(f), disk, start), "FAT", repaired));
        }
        let (x, repaired) = ExFat::mount(&mut part).ok()?;
        Some((Rw::new(Vol::Exfat(x), disk, start), "exFAT", repaired))
    }

    fn part(&self) -> Part {
        Part {
            disk: self.disk,
            start: self.start,
        }
    }

    /// The file system type for the mount table.
    pub fn kind(&self) -> &'static str {
        match self.vol {
            Vol::Fat(_) => "vfat",
            Vol::Exfat(_) => "exfat",
        }
    }

    /// Block size, blocks and free blocks (for `statfs`).
    pub fn space(&self) -> (u64, u64, u64) {
        let (size, count, free) = match &self.vol {
            Vol::Fat(f) => (f.cluster_size(), f.cluster_count(), f.free_bytes()),
            Vol::Exfat(x) => (x.cluster_size(), x.cluster_count(), x.free_bytes()),
        };
        (size, count, free / size.max(1))
    }

    /// What the folder `rel` holds.
    fn list(&self, rel: &str) -> Option<Arc<Vec<Item>>> {
        let mut seen = self.seen.lock();
        if let Some((_, items)) = seen.as_ref().filter(|(at, _)| at == rel) {
            return Some(items.clone());
        }
        // (it stays when who asked is gone: the kernel's)
        crate::heap::kernel(|| {
            let mut p = self.part();
            let items = Arc::new(match &self.vol {
                Vol::Fat(f) => f.list(&mut p, rel).ok()?,
                Vol::Exfat(x) => x.list(&mut p, rel).ok()?,
            });
            *seen = (items.len() <= SEEN_MAX).then(|| (String::from(rel), items.clone()));
            Some(items)
        })
    }

    /// `of` the entry at `rel` (`None`: nothing there, or the root folder).
    fn entry<R>(&self, rel: &str, of: impl FnOnce(&Item) -> R) -> Option<R> {
        let rel = rel.trim_matches('/');
        let (parent, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        let entries = self.list(parent)?;
        let e = entries
            .iter()
            .find(|e| e.name == name)
            .or_else(|| entries.iter().find(|e| e.name.eq_ignore_ascii_case(name)))?;
        Some(of(e))
    }

    /// Folder or file at `rel`: whether it is a folder, and its size.
    pub fn lookup(&self, rel: &str) -> Option<(bool, u64)> {
        if rel.trim_matches('/').is_empty() {
            return Some((true, 0));
        }
        self.entry(rel, |e| (e.dir, e.size))
    }

    /// The times of the folder or file at `rel`.
    pub fn times(&self, rel: &str) -> Option<Times> {
        self.entry(rel, |e| e.times)
    }

    /// Sets those times of the folder or file at `rel` that are given.
    pub fn set_times(
        &mut self,
        rel: &str,
        accessed: Option<Ns>,
        modified: Option<Ns>,
    ) -> Result<(), i64> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.set_times(p, rel, accessed, modified),
            Vol::Exfat(x) => x.set_times(p, rel, accessed, modified),
        })
    }

    /// The node at `rel` (a folder's entries, or a file read whole); `Err`: the size of a file that is read piece by
    /// piece (`fs_long.rs`).
    pub fn open(&self, rel: &str) -> Option<Result<Node, u64>> {
        let (dir, size) = self.lookup(rel)?;
        if dir {
            let list = self.list(rel.trim_matches('/'))?;
            return Some(Ok(super::folder(
                list.iter().map(|e| (e.name.clone(), e.dir, e.size)),
            )));
        }
        if size > MAX_FILE {
            return Some(Ok(Node::Dev(super::EIO_NODE)));
        }
        if super::fs_long::long(size, super::fs_long::SLOW_PIECE) {
            return Some(Err(size));
        }
        let mut p = self.part();
        let data = match &self.vol {
            Vol::Fat(f) => f.read_file(&mut p, rel),
            Vol::Exfat(x) => x.read_file(&mut p, rel),
        };
        Some(Ok(data.map_or(Node::Dev(super::EIO_NODE), |d| {
            Node::File(Arc::new(d))
        })))
    }

    /// Reads the file at `rel` from byte `at` on; the bytes read.
    pub fn read_at(&self, rel: &str, at: u64, buf: &mut [u8]) -> Option<usize> {
        let mut p = self.part();
        match &self.vol {
            Vol::Fat(f) => f.read_at(&mut p, rel, at, buf).ok(),
            Vol::Exfat(x) => x.read_at(&mut p, rel, at, buf).ok(),
        }
    }

    /// Opens the file at `rel` to be read as it is now, whatever happens to it (`bigfile.rs`).
    pub fn read_open(&mut self, rel: &str) -> Option<Reading> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.read_open(p, rel),
            Vol::Exfat(x) => x.read_open(p, rel),
        })
        .ok()
    }

    /// Reads it from byte `at` on; the bytes read.
    pub fn read_held(&self, r: &Reading, at: u64, buf: &mut [u8]) -> Option<usize> {
        let mut p = self.part();
        match &self.vol {
            Vol::Fat(f) => f.read_held(&mut p, r, at, buf).ok(),
            Vol::Exfat(x) => x.read_held(&mut p, r, at, buf).ok(),
        }
    }

    fn run<T>(
        &mut self,
        f: impl FnOnce(&mut Vol, &mut Part) -> Result<T, Error>,
    ) -> Result<T, i64> {
        *self.seen.get_mut() = None;
        let mut p = self.part();
        f(&mut self.vol, &mut p).map_err(errno)
    }

    /// Stores the whole file at `rel`.
    pub fn write_file(&mut self, rel: &str, data: &[u8]) -> Result<(), i64> {
        let now = crate::syscall::epoch_secs();
        self.run(|v, p| match v {
            Vol::Fat(f) => f.write_file(p, rel, data, now),
            Vol::Exfat(x) => x.write_file(p, rel, data, now),
        })
    }

    /// Starts a file written piece by piece (`fs_piece.rs`); its number.
    pub fn grow_begin(&mut self) -> Result<u32, i64> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.grow_begin(p),
            Vol::Exfat(x) => x.grow_begin(p),
        })
    }

    /// Opens the existing file at `rel` to grow; its number and size.
    pub fn grow_open(&mut self, rel: &str) -> Result<(u32, u64), i64> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.grow_open(p, rel),
            Vol::Exfat(x) => x.grow_open(p, rel),
        })
    }

    /// Appends to file number `id`.
    pub fn grow(&mut self, id: u32, data: &[u8]) -> Result<(), i64> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.grow_add(p, id, data),
            Vol::Exfat(x) => x.grow_add(p, id, data),
        })
    }

    /// Reads it from `at` on; the bytes read.
    pub fn grow_read(&mut self, id: u32, at: u64, buf: &mut [u8]) -> Option<usize> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.grow_read(p, id, at, buf),
            Vol::Exfat(x) => x.grow_read(p, id, at, buf),
        })
        .ok()
    }

    /// Overwrites it from `at` on.
    pub fn grow_over(&mut self, id: u32, at: u64, data: &[u8]) -> Result<(), i64> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.grow_over(p, id, at, data),
            Vol::Exfat(x) => x.grow_over(p, id, at, data),
        })
    }

    /// Cuts it to `len` bytes.
    pub fn grow_cut(&mut self, id: u32, len: u64) -> Result<(), i64> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.grow_cut(p, id, len),
            Vol::Exfat(x) => x.grow_cut(p, id, len),
        })
    }

    /// It is complete: the content of `rel`.
    pub fn grow_end(&mut self, id: u32, rel: &str) -> Result<(), i64> {
        let now = crate::syscall::epoch_secs();
        self.run(|v, p| match v {
            Vol::Fat(f) => f.grow_end(p, id, rel, now),
            Vol::Exfat(x) => x.grow_end(p, id, rel, now),
        })
    }

    /// It is given up.
    pub fn grow_drop(&mut self, id: u32) -> Result<(), i64> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.grow_drop(p, id),
            Vol::Exfat(x) => x.grow_drop(p, id),
        })
    }

    /// Makes the folder `rel`.
    pub fn mkdir(&mut self, rel: &str) -> Result<(), i64> {
        let now = crate::syscall::epoch_secs();
        self.run(|v, p| match v {
            Vol::Fat(f) => f.mkdir(p, rel, now),
            Vol::Exfat(x) => x.mkdir(p, rel, now),
        })
    }

    /// Removes the file or empty folder `rel`.
    pub fn remove(&mut self, rel: &str) -> Result<(), i64> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.remove(p, rel),
            Vol::Exfat(x) => x.remove(p, rel),
        })
    }

    /// Moves `from` to the free name `to` (folders with their contents).
    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), i64> {
        self.run(|v, p| match v {
            Vol::Fat(f) => f.rename(p, from, to),
            Vol::Exfat(x) => x.rename(p, from, to),
        })
    }
}

/// The error number of a refusal.
fn errno(e: Error) -> i64 {
    -match e {
        Error::NotFound => 2,
        Error::Exists => 17,
        Error::NotEmpty => 39,
        Error::NoSpace => 28,
        Error::NoMemory => 12,
        Error::BadName => 22,
        Error::WrongKind => 21,
        Error::TooLarge => 27,
        Error::NotFat | Error::Damaged | Error::Io => 5,
    }
}
