//! Files beyond what memory holds (docs/OFFEN-PLAN.md 3.9): an existing large file of a
//! writable ext4 opened for writing, and reading a file that is on its way to the disk piece
//! by piece.
//!
//! Such a file is never read as a whole. Its content is the blocks on the disk (the existing
//! file, then the pieces written since) and a tail in memory; `read` takes both, a write is
//! at the end (`O_APPEND`, or a position at the end) goes the way of
//! [`OpenFile::spool_write`]. Every open of the path while it is open like this shares the
//! content, so a reader sees what a writer has written so far. A write into the middle changes the
//! blocks in place, one past the end fills the gap with zeros, `ftruncate` cuts the file on its disk
//! or fills it up ([`OpenFile::resize`]); a mapping takes its pages from [`OpenFile::pages`]
//! (`filemap.rs`). Before 23.12.2026 all of these were refused (`ESPIPE`, `EINVAL`, `ENOMEM`).

use super::{node, Content, OpenFile, Spooled, ENOMEM, ENOSPC};
use crate::fs::piece;
use crate::proc::FdKind;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

/// Bytes read from the disk and copied to the caller in one step.
const STEP: usize = 4 << 20;
const EBADF: i64 = 9;
const EIO: i64 = 5;
const EFAULT: i64 = 14;
const EFBIG: i64 = 27;
const EINVAL: i64 = 22;

impl Content {
    /// Up to `n` bytes from `pos` of a spooled file: from the disk below the tail, then from
    /// the tail. `None`: the file is not spooled.
    fn read_at(&self, pos: u64, n: usize) -> Option<Result<Vec<u8>, i64>> {
        let sp = self.spool.as_ref()?;
        let end = self.size().min(pos.saturating_add(n as u64));
        if pos >= end {
            return Some(Ok(Vec::new()));
        }
        let Some(mut out) = crate::mem::try_vec((end - pos) as usize) else { return Some(Err(-ENOMEM)) };
        let on_disk = (sp.base.min(end).saturating_sub(pos)) as usize;
        if on_disk > 0 {
            let Some(disk) = sp.disk.as_ref() else { return Some(Err(-EIO)) };
            if !piece::read(sp.mount, disk, pos, &mut out[..on_disk]) {
                return Some(Err(-EIO));
            }
        }
        let from = (pos.max(sp.base) - sp.base) as usize;
        let rest = out.len() - on_disk;
        match self.data.get(from..from + rest) {
            Some(tail) => out[on_disk..].copy_from_slice(tail),
            None => return Some(Err(-EIO)),
        }
        Some(Ok(out))
    }
}

/// The content `path` is open with: `Some(Some(_))` a spooled one (to be shared), `Some(None)`
/// an ordinary one, `None` the path is not open.
fn open_content(path: &str) -> Option<Option<Arc<Mutex<Content>>>> {
    let found = node::open_at(path)?;
    let spooled = found.lock().spool.is_some();
    Some(spooled.then_some(found))
}

/// The existing file at `path` when it lies on a writable ext4 or a removable drive's FAT, is not covered by the RAM
/// layer and has more than `limit` bytes: opened on its disk (`Err`: it cannot grow piece by
/// piece – `EFBIG` – or could not be read – `EIO`). `None`: not such a file.
fn existing(path: &str, limit: u64) -> Option<Result<(Spooled, Vec<u8>), i64>> {
    if crate::fs::ram_has(path) {
        return None;
    }
    let (mount, rel) = piece::target(path)?;
    let on_ext4 = crate::fs::with_ext4(mount, |x| x.lookup(&rel).filter(|(_, i)| i.mode & 0xF000 == 0x8000).map(|(_, i)| i.size));
    let size = match on_ext4 {
        Some(size) => size?,
        None => crate::fs::foreign_file(path)?.2,
    };
    if size <= limit {
        return None;
    }
    grow(mount, &rel)
}

/// The file `rel` on the mount `mount` opened to grow at its end: its spool and the bytes of
/// its partly filled last block (`Err`: `EIO` unreadable, `EFBIG` it cannot grow piece by piece).
fn grow(mount: usize, rel: &str) -> Option<Result<(Spooled, Vec<u8>), i64>> {
    Some(piece::open(mount, rel)?.map(|o| (Spooled { mount, disk: Some(o.piece), base: o.base, block: o.block }, o.tail)))
}

impl Content {
    /// `fsync` of a file written piece by piece (OFFEN-PLAN 3.9 (b)): what was written so far
    /// becomes the file on its disk now ([`Content::finish`]: the rest of the tail, the extent tree
    /// and the inode), and the file is opened again to grow at its end, so later writes go on where
    /// they stopped. Before, `fsync` stored nothing and the data was durable only at `close`.
    /// `None`: not such a file (or nothing new since); `Some(false)`: storing failed (`EIO`).
    fn sync_spooled(&mut self) -> Option<bool> {
        if self.spool.is_none() || !self.dirty {
            return None;
        }
        let node = self.node.clone();
        node.path()?;
        let mount = self.spool.as_ref()?.mount;
        if !self.finish() {
            return Some(false);
        }
        let _name = node.hold_name();
        let Some((_, rel)) = node.path().and_then(|p| piece::target(&p)) else { return Some(false) };
        match grow(mount, &rel) {
            Some(Ok((spool, tail))) => {
                self.spool = Some(spool);
                self.data = Arc::new(tail);
                Some(true)
            }
            // stored: later writes would start the file anew (the content is in memory no more)
            _ => Some(false),
        }
    }
}

/// Zeros appended at once.
const ZEROS: usize = 1 << 20;

impl Content {
    /// Overwrites the bytes from `pos` on (all of them inside the file): in the blocks on the disk,
    /// then in the tail in memory.
    pub(super) fn overwrite(&mut self, pos: u64, data: &[u8]) -> Result<(), i64> {
        let sp = self.spool.as_mut().ok_or(-EIO)?;
        let on_disk = (sp.base.saturating_sub(pos) as usize).min(data.len());
        if on_disk > 0 {
            let disk = sp.disk.as_mut().ok_or(-EIO)?;
            // a hole gets its blocks now: part of the bytes may be new blocks of the file even when it fails
            self.dirty = true;
            if !piece::overwrite(sp.mount, disk, pos, &data[..on_disk]) {
                let full = piece::room(sp.mount).is_some_and(|r| r < on_disk as u64);
                return Err(if full { -ENOSPC } else { -EIO });
            }
        }
        let base = sp.base;
        let rest = &data[on_disk..];
        if !rest.is_empty() {
            let from = (pos.max(base) - base) as usize;
            let tail = self.tail(0)?;
            tail.get_mut(from..from + rest.len()).ok_or(-EIO)?.copy_from_slice(rest);
        }
        self.dirty = true;
        Ok(())
    }

    /// Appends `n` zeros; `ENOSPC` before the first one when the disk has no room for them.
    pub(super) fn append_zeros(&mut self, n: u64) -> Result<(), i64> {
        self.room_for(n)?;
        self.write_zeros(n)
    }

    fn room_for(&self, n: u64) -> Result<(), i64> {
        let mount = self.spool.as_ref().ok_or(-EIO)?.mount;
        if piece::room(mount).is_none_or(|r| r < n) { Err(-ENOSPC) } else { Ok(()) }
    }

    fn write_zeros(&mut self, n: u64) -> Result<(), i64> {
        let zeros = crate::mem::try_vec(ZEROS.min(n as usize)).ok_or(-ENOMEM)?;
        let mut left = n;
        while left > 0 {
            let k = left.min(zeros.len() as u64);
            self.append(&zeros[..k as usize])?;
            left -= k;
        }
        Ok(())
    }

    /// `fallocate`: like [`Content::append_zeros`], but the whole blocks among them only get their place on the
    /// disk ([`piece::place`]). Where it cannot do that, they are written.
    fn append_places(&mut self, n: u64) -> Result<(), i64> {
        self.room_for(n)?;
        let block = self.spool.as_ref().ok_or(-EIO)?.block;
        let now = self.size();
        // the last block is filled up, and everything in memory goes to the disk before what lies behind it
        let head = (now.next_multiple_of(block) - now).min(n);
        self.write_zeros(head)?;
        let mut left = n - head;
        if self.spool_out(false) && self.data.is_empty() {
            let sp = self.spool.as_mut().ok_or(-EIO)?;
            let placed = piece::place(sp.mount, sp.disk.as_mut().ok_or(-EIO)?, left, block);
            sp.base += placed;
            self.dirty |= placed > 0;
            left -= placed;
        }
        self.write_zeros(left)?;
        // zeros that had to be written: their blocks are taken now, not when more of them come
        if self.spool_out(false) { Ok(()) } else { Err(-ENOSPC) }
    }

    /// Cuts a spooled file to `len` bytes, fewer than it has: what was written becomes the file, that
    /// is cut on its disk and opened again.
    fn cut(&mut self, len: u64) -> Result<(), i64> {
        // a removed file has no name to be stored under
        let node = self.node.clone();
        node.path().ok_or(-EINVAL)?;
        let sp = self.spool.as_mut().ok_or(-EIO)?;
        let mount = sp.mount;
        // on a FAT the pieces are cut as they are
        if let Some(done) = piece::cut(mount, sp.disk.as_ref().ok_or(-EIO)?, len.min(sp.base)) {
            let tail = len.saturating_sub(sp.base) as usize;
            sp.base = sp.base.min(len);
            self.tail(0)?.truncate(tail);
            self.dirty = true;
            return if done { Ok(()) } else { Err(-EIO) };
        }
        if self.dirty && !self.finish() {
            return Err(-EIO);
        }
        self.spool = None;
        let _name = node.hold_name();
        let path = node.path().ok_or(-EINVAL)?;
        let (at, rel) = crate::fs::ext4_target(&path).filter(|t| t.0 == mount).ok_or(-EIO)?;
        let done = crate::fs::with_ext4(at, |x| x.truncate(&rel, len).is_ok() && x.sync()).unwrap_or(false);
        crate::bigfile::forget(&path);
        // opened again also when the cut failed: the file goes on as it is
        match grow(mount, &rel) {
            Some(Ok((spool, tail))) => {
                self.spool = Some(spool);
                self.data = Arc::new(tail);
            }
            _ => return Err(-EIO),
        }
        if done { Ok(()) } else { Err(-EIO) }
    }
}

impl OpenFile {
    /// See [`Content::sync_spooled`].
    pub fn sync_spooled(&self) -> Option<bool> {
        self.content.lock().sync_spooled()
    }

    /// `ftruncate` of a file that is not held in memory, or that is not to be with `len` bytes (more than
    /// `limit`). `None`: an ordinary file, the caller does it.
    pub fn resize(&self, len: u64, limit: u64) -> Option<Result<(), i64>> {
        self.on_disk(len, limit, |c, now| if len < now { c.cut(len) } else { c.append_zeros(len - now) })
    }

    /// `fallocate` up to byte `len`, for the same files: the blocks behind the end get their place without being
    /// written. `None`: an ordinary file.
    pub fn extend(&self, len: u64, limit: u64) -> Option<Result<(), i64>> {
        self.on_disk(len, limit, |c, now| c.append_places(len.saturating_sub(now)))
    }

    /// `change` (with the size of now) for a file that is on its disk, or that is too large for memory with `len` bytes.
    fn on_disk(&self, len: u64, limit: u64, change: impl FnOnce(&mut Content, u64) -> Result<(), i64>) -> Option<Result<(), i64>> {
        let mut c = self.content.lock();
        if c.spool.is_none() {
            if len <= limit {
                return None;
            }
            let Some((mount, disk, block)) = c.node.path().as_deref().and_then(piece::begin) else { return Some(Err(-EFBIG)) };
            c.spool = Some(Spooled { mount, disk: Some(disk), base: 0, block });
        }
        let now = c.size();
        Some(change(&mut c, now))
    }

    /// `n` file pages from page `first` on for a mapping, zeros behind the end (`None`: not read).
    pub fn pages(&self, first: u64, n: usize) -> Option<Vec<u8>> {
        let mut out = crate::mem::try_vec(n * 4096)?;
        let got = self.read_large(first * 4096, n * 4096)?.ok()?;
        out[..got.len()].copy_from_slice(&got);
        Some(out)
    }

    /// Bytes a mapping changed go back into the file (no further than its end). What it has already stays: written
    /// again it would be a change, and the file of now ([`Node::store_mapped`]).
    pub fn put_back(&self, pos: u64, data: &[u8]) -> bool {
        let mut c = self.content.lock();
        let n = (c.size().saturating_sub(pos) as usize).min(data.len());
        let has = matches!(c.read_at(pos, n), Some(Ok(had)) if had[..] == data[..n]);
        c.spool.is_some() && (has || c.overwrite(pos, &data[..n]).is_ok())
    }
}

impl OpenFile {
    /// A description of `path` when the file is not held in memory as a whole: it is being
    /// written piece by piece right now (any access), or it is an existing file beyond `limit`
    /// bytes opened for writing (`write`). `None`: the caller opens it the ordinary way.
    pub fn open_large(path: &str, write: bool, limit: u64) -> Option<Result<Arc<OpenFile>, i64>> {
        match open_content(path) {
            Some(Some(content)) => return Some(Ok(OpenFile::of(content))),
            Some(None) => return None,
            None if !write => return None,
            None => {}
        }
        // the disk is read before the table is locked
        let (spool, tail) = match existing(path, limit)? {
            Ok(found) => found,
            Err(e) => return Some(Err(e)),
        };
        let mut mine = Some((spool, Arc::new(tail)));
        let content = node::content_at(path, |node| {
            let (spool, data) = mine.take().map_or((None, Arc::default()), |(s, d)| (Some(s), d));
            Content { data, dirty: false, node, spool }
        });
        let Some(content) = content else { return Some(Err(-ENOMEM)) };
        // (another open of the path that came first: its content counts)
        let spooled = content.lock().spool.is_some();
        spooled.then(|| Ok(OpenFile::of(content)))
    }

    /// Up to `n` bytes from `pos` of a spooled file (`None`: the file is held in memory).
    pub(super) fn read_large(&self, pos: u64, n: usize) -> Option<Result<Vec<u8>, i64>> {
        self.content.lock().read_at(pos, n)
    }
}

/// The file behind `fd` of the calling process when it is not held in memory: its description,
/// whether it is open for writing and whether it lies on a `noexec` mount.
pub fn spooled_of(fd: u64) -> Option<(Arc<OpenFile>, bool, bool)> {
    crate::syscall::with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::File { of, write, opts, .. }) if of.spooled() => Some((of.clone(), *write, opts.no_exec)),
        _ => None,
    })
    .flatten()
}

/// What a read of a file that is not held in memory takes its bytes from: the file, and while it is
/// mapped shared the object of the mapping (`filemap.rs`).
type Source = (Arc<OpenFile>, Option<Arc<crate::memfd::MemObj>>);

/// The [`Source`] of a read through `fd` of the calling process, or `None` (a file held in memory, or no
/// file at all). File and object are taken in one look: the object is forgotten on another core once its
/// last mapping is stored, and a second look then found neither – `read` right after `munmap` gave 0
/// bytes in the middle of the file (CI 24.12.2026, `grossdatei append`). `EBADF`: a file opened write-only – every
/// read of a file comes through here first, so the access mode is checked in this one place.
fn read_source(fd: u64, at: Option<u64>) -> Result<Option<Source>, i64> {
    // one look at the descriptor (the process table is taken once per read)
    crate::syscall::with(|p| match p.fd(fd) {
        Some(d) if super::write_only(d) => Err(-EBADF),
        Some(crate::proc::Fd { kind: FdKind::File { of, .. }, .. }) if of.starts_over(at) => Ok(Some((of.clone(), None))),
        Some(crate::proc::Fd { kind: FdKind::File { of, .. }, .. }) if of.spooled() => Ok(Some((of.clone(), crate::filemap::live(of.node())))),
        _ => Ok(None),
    })
    .unwrap_or(Ok(None))
}

/// `read`/`pread` of a file that is not held in memory: disk and tail, in steps, without the
/// process table being held while the disk is read. `None`: `fd` is no such file.
pub fn read_fd(fd: u64, buf: u64, n: usize, at: Option<u64>) -> Option<i64> {
    let (of, mapped) = match read_source(fd, at) {
        Ok(source) => source?,
        Err(e) => return Some(e),
    };
    if !of.spooled() && mapped.is_none() {
        // a file the kernel makes, read from the start again (made.rs): held in memory, the caller reads it
        of.make_again();
        return None;
    }
    let start = at.unwrap_or_else(|| of.pos());
    let mut done = 0usize;
    while done < n {
        let (pos, n) = (start + done as u64, (n - done).min(STEP));
        let bytes = match mapped.as_ref().map_or_else(|| of.read_large(pos, n), |obj| Some(obj.read(pos, n))) {
            Some(Ok(b)) if !b.is_empty() => b,
            Some(Err(e)) if done == 0 => return Some(e),
            _ => break,
        };
        let copied = crate::syscall::with(|p| crate::proc::write_user(p.space(), buf + done as u64, &bytes)).unwrap_or(false);
        if !copied {
            return Some(-EFAULT);
        }
        done += bytes.len();
    }
    if at.is_none() {
        of.set_pos(start + done as u64);
    }
    Some(done as i64)
}
