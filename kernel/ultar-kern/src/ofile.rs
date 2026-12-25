//! Open files (POSIX open file descriptions). Every `open` of a path shares the file's content with
//! every other open of the same path while one is open: a write through one descriptor is read
//! through another at once, `O_APPEND` writers of two processes add up instead of overwriting each
//! other, and no descriptor puts back an older copy when it closes. `dup` and `fork` share the whole
//! description (content and position), as on Linux.
//!
//! The file systems store whole files (`fs::store_file`): a written content is stored when a
//! writing descriptor closes, with `fsync`, and when the last description of the path goes away.
//! Before, each descriptor held its own copy and the last close won (`ps > file` over an existing
//! file came out empty: the shell's empty copy replaced what its child had written).

mod gone;
mod large;
pub use gone::{gone, host_of, leaving, Gone};
pub use large::{read_fd, spooled_of};

use crate::fs::piece;
use crate::proc::{Fd, FdKind};
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// The bytes of an open file, shared by all its descriptions.
pub struct Content {
    /// The file's bytes as the descriptors see them.
    pub data: Arc<Vec<u8>>,
    /// Written since the last store.
    pub dirty: bool,
    /// Where the content is stored: the path it was opened at, the new one after a rename, `None`
    /// after the file was removed (what is written then is not stored, as on Linux).
    pub path: Option<String>,
    /// Mode and owner the file had when its name went away (gone.rs), for `fstat`.
    left: Option<crate::perm::Attr>,
    /// The file is written to its disk piece by piece (it grew beyond what is held in memory):
    /// `data` is then only the part after the pieces.
    spool: Option<Spooled>,
}

/// A file too large to be held in memory: whole blocks go to the disk as they fill, and what
/// is there already is read from the disk (large.rs). Only writing at the end is possible. An
/// existing large file opened for writing starts like this, with its bytes as the base.
struct Spooled {
    mount: usize,
    disk: Option<piece::Piece>,
    /// Bytes on the disk already.
    base: u64,
    block: u64,
}

impl Drop for Spooled {
    fn drop(&mut self) {
        if let Some(sp) = self.disk.take() {
            piece::drop_piece(self.mount, sp);
        }
    }
}

/// Bytes kept in memory before whole blocks of a spooled file go to the disk.
const SPOOL_CHUNK: usize = 32 << 20;
/// The smallest piece, whatever room the writer's group has left.
const SPOOL_CHUNK_MIN: usize = 1 << 20;

/// Bytes of a spooled file kept in memory before whole blocks go to the disk: [`SPOOL_CHUNK`],
/// at most a quarter of what the writer's resource group may still use (the tail's vector can
/// double its room while it grows).
fn spool_chunk() -> usize {
    let room = crate::groups::room(crate::heap::context()) / 4;
    SPOOL_CHUNK.min(usize::try_from(room).unwrap_or(usize::MAX)).max(SPOOL_CHUNK_MIN)
}
const ENOSPC: i64 = 28;
const ENOMEM: i64 = 12;

impl Content {
    fn size(&self) -> u64 {
        self.spool.as_ref().map_or(0, |s| s.base) + self.data.len() as u64
    }

    /// Moves the whole blocks of the tail (`all`: every byte) to the disk.
    fn spool_out(&mut self, all: bool) -> bool {
        let Some(sp) = self.spool.as_mut() else { return true };
        let n = if all { self.data.len() } else { self.data.len() / sp.block as usize * sp.block as usize };
        let Some(disk) = sp.disk.as_mut() else { return false };
        if n == 0 {
            return true;
        }
        if !piece::append(sp.mount, disk, &self.data[..n]) {
            return false;
        }
        sp.base += n as u64;
        let rest = self.data[n..].to_vec();
        self.data = Arc::new(rest);
        true
    }

    /// Appends `data` to a spooled file.
    fn append(&mut self, data: &[u8]) -> Result<(), i64> {
        // whole blocks of the tail go to the disk *before* it grows past the chunk: at the switch the
        // tail is the whole in-memory file (up to `limit`, 256 MiB on large machines), and growing a
        // vector that size doubles its room – more than the largest piece the page allocator hands
        // out, so every file stopped at 256 MiB with ENOMEM (OFFEN-PLAN 3.23, Beelink 10.12.2026)
        // in a resource group with little room left the pieces are smaller (`spool_chunk`)
        let chunk = spool_chunk();
        if self.data.len().saturating_add(data.len()) > chunk && !self.spool_out(false) {
            return Err(-ENOSPC);
        }
        let tail = self.tail(data.len())?;
        tail.extend_from_slice(data);
        self.dirty = true;
        if self.data.len() >= chunk && !self.spool_out(false) {
            return Err(-ENOSPC);
        }
        Ok(())
    }

    /// The part in memory, to be changed, with room for `more` bytes: a copy only when a reader still
    /// holds the old bytes.
    fn tail(&mut self, more: usize) -> Result<&mut Vec<u8>, i64> {
        if Arc::get_mut(&mut self.data).is_none() {
            let mut own = crate::mem::try_with_capacity::<u8>(self.data.len() + more).ok_or(-ENOMEM)?;
            own.extend_from_slice(&self.data);
            self.data = Arc::new(own);
        }
        let tail = Arc::get_mut(&mut self.data).ok_or(-ENOMEM)?;
        if crate::mem::try_reserve(tail, more) { Ok(tail) } else { Err(-ENOMEM) }
    }

    /// Ends a spooled file: the rest goes to the disk and the pieces become the file. `false`:
    /// that failed (the file keeps its old content). Nothing written, or the file was removed:
    /// nothing is stored.
    fn finish(&mut self) -> bool {
        let Some(path) = self.path.clone().filter(|_| self.spool.is_some() && self.dirty) else {
            self.spool = None;
            return true;
        };
        let flushed = self.spool_out(true);
        let Some(mut sp) = self.spool.take() else { return true };
        self.dirty = false;
        // not flushed (no room): the pieces stay in `sp`, whose drop gives their blocks back. Taken out here
        // they were dropped without that – after one large write that did not fit, the room it had taken
        // was gone until the next start (23.12.2026: 510 of 512 MiB)
        let done = flushed && sp.disk.take().is_some_and(|disk| piece::finish(sp.mount, disk, &path, sp.base));
        if done {
            crate::bigfile::forget(&path);
        }
        done
    }
}

impl Drop for Content {
    /// The descriptions went without the last close finishing the file (one was in use by
    /// another thread at that moment): what was written is not thrown away.
    fn drop(&mut self) {
        if self.spool.is_some() && !self.finish() {
            crate::kprintln!("[fs] a large file could not be finished on its disk (no room, or the file system refused)");
        }
    }
}

/// One open file description: the shared content and this description's position.
pub struct OpenFile {
    content: Arc<Mutex<Content>>,
    pos: AtomicU64,
}

/// The contents of the paths that are open now (weak: a content goes with its last description).
static OPEN: Mutex<Vec<(String, Weak<Mutex<Content>>)>> = Mutex::new(Vec::new());

impl OpenFile {
    /// A description of `path` at position 0: the content of an open of the same path if there is
    /// one, else `stored` (the bytes on the file system). `None`: no memory for the table.
    pub fn open(path: &str, stored: Arc<Vec<u8>>) -> Option<Arc<OpenFile>> {
        let content = shared(path, stored)?;
        Some(Arc::new(OpenFile { content, pos: AtomicU64::new(0) }))
    }

    /// A description of `path` that empties the file (`O_TRUNC`, `O_CREAT` of a new file): the
    /// shared content becomes empty for every description of the path.
    pub fn open_empty(path: &str) -> Option<Arc<OpenFile>> {
        let f = OpenFile::open(path, Arc::new(Vec::new()))?;
        {
            let mut c = f.content.lock();
            // pieces of a spooled file are given back; an existing large file keeps its blocks
            // until the caller's store of the empty file frees them
            c.spool = None;
            c.data = Arc::new(Vec::new());
            c.dirty = false;
        }
        Some(f)
    }

    /// The bytes now (a cheap handle; a later write makes its own copy). Nothing while the file
    /// is spooled to its disk: such a file is read with [`read_fd`].
    pub fn data(&self) -> Arc<Vec<u8>> {
        let c = self.content.lock();
        match c.spool {
            Some(_) => Arc::new(Vec::new()),
            None => c.data.clone(),
        }
    }

    /// Whether the file is written to its disk piece by piece right now.
    pub fn spooled(&self) -> bool {
        self.content.lock().spool.is_some()
    }

    /// The size now.
    pub fn len(&self) -> u64 {
        self.content.lock().size()
    }

    /// A write of `data` (`append`: at the end, else at this description's position) that the
    /// memory limit `limit` does not allow, or into a file that is spooled already: the bytes
    /// go to the disk piece by piece. `None`: an ordinary write (the caller does it).
    /// `Some(Ok((at, end)))`: written from `at` to `end`.
    pub fn spool_write(&self, append: bool, data: &[u8], limit: u64) -> Option<Result<(u64, u64), i64>> {
        let mut c = self.content.lock();
        let total = c.size();
        let pos = if append { total } else { self.pos() };
        let end = pos.checked_add(data.len() as u64)?;
        if c.spool.is_none() {
            if end <= limit {
                return None;
            }
            let (mount, disk, block) = piece::begin(c.path.as_deref()?)?;
            c.spool = Some(Spooled { mount, disk: Some(disk), base: 0, block });
        }
        // a position past the end: zeros up to it
        if pos > total {
            if let Err(e) = c.append_zeros(pos - total) {
                return Some(Err(e));
            }
        }
        // the part inside the file goes over what is there, the rest to its end
        let inside = (total.saturating_sub(pos) as usize).min(data.len());
        if inside > 0 {
            if let Err(e) = c.overwrite(pos, &data[..inside]) {
                return Some(Err(e));
            }
        }
        Some(c.append(&data[inside..]).map(|()| (pos, end)))
    }

    /// The last description of a spooled file closes: the rest goes to the disk and the pieces
    /// become the file. `false`: that failed (the file keeps its old content).
    pub fn finish_spool(&self) -> bool {
        self.content.lock().finish()
    }

    /// The position of this description.
    pub fn pos(&self) -> u64 {
        self.pos.load(Ordering::SeqCst)
    }

    /// Sets the position of this description.
    pub fn set_pos(&self, pos: u64) {
        self.pos.store(pos, Ordering::SeqCst);
    }

    /// Changes the bytes under the content's lock; a successful change marks them written.
    pub fn change<R, E>(&self, f: impl FnOnce(&mut Arc<Vec<u8>>) -> Result<R, E>) -> Result<R, E> {
        let mut c = self.content.lock();
        let r = f(&mut c.data)?;
        c.dirty = true;
        Ok(r)
    }

    /// Where to store and the bytes, when they were written since the last store (they count as
    /// stored now). Nothing for a removed file.
    pub fn take_written(&self) -> Option<(String, Arc<Vec<u8>>)> {
        let mut c = self.content.lock();
        // a spooled file is stored by `finish_spool`, not as a whole
        if !c.dirty || c.spool.is_some() {
            return None;
        }
        c.dirty = false;
        Some((c.path.clone()?, c.data.clone()))
    }

    /// Where the file is now (`None`: it was removed).
    pub fn path(&self) -> Option<String> {
        self.content.lock().path.clone()
    }

    /// Whether something was written that is not stored yet.
    pub fn written(&self) -> bool {
        self.content.lock().dirty
    }

    /// Storing what [`OpenFile::take_written`] gave failed: it counts as written again.
    pub fn unstored(&self) {
        self.content.lock().dirty = true;
    }

    /// The file was stored with `bytes` from elsewhere (a shared mapping): every description sees
    /// them, nothing is left to store.
    pub fn stored(&self, bytes: Arc<Vec<u8>>) {
        let mut c = self.content.lock();
        c.data = bytes;
        c.dirty = false;
    }

    /// Whether this description is the last one holding the content.
    pub fn last(self: &Arc<Self>) -> bool {
        Arc::strong_count(self) == 1 && Arc::strong_count(&self.content) == 1
    }
}

/// The size of the file at `path` as its open descriptions see it – bytes that are written but not
/// stored yet count – or `None` when no description of it is open. `stat` by name answers with
/// it, so it agrees with `fstat` and with what a reader gets, as on Linux.
pub fn open_size(path: &str) -> Option<u64> {
    let content = OPEN.lock().iter().find(|(p, _)| p == path).and_then(|(_, w)| w.upgrade())?;
    let size = content.lock().size();
    Some(size)
}

/// The access mode bits of the flags of `open` (`O_ACCMODE`) and the write-only mode among them.
const O_ACCMODE: u32 = 3;
const O_WRONLY: u32 = 1;

/// Whether `fd` is a file opened write-only. Nothing is read through such a descriptor, as on
/// Linux: `read`, `pread`, `readv` and `sendfile` as the source answer `EBADF`, `mmap` `EACCES`.
/// The flags of `open` hold the mode; `dup`, `fork`, a descriptor passed over a socket and
/// `fcntl(F_SETFL)` keep these bits. Other kinds (pipes, sockets, device nodes) carry their
/// direction themselves.
pub fn write_only(fd: &Fd) -> bool {
    matches!(fd.kind, FdKind::File { .. }) && fd.flags & O_ACCMODE == O_WRONLY
}

/// The content of `path` shared with its open descriptions, or a new one with `stored`.
fn shared(path: &str, stored: Arc<Vec<u8>>) -> Option<Arc<Mutex<Content>>> {
    let mut open = OPEN.lock();
    open.retain(|(_, w)| w.strong_count() > 0);
    if let Some(c) = open.iter().find(|(p, _)| p == path).and_then(|(_, w)| w.upgrade()) {
        return Some(c);
    }
    let content = crate::heap::kernel(|| Arc::new(Mutex::new(Content { data: stored, dirty: false, path: Some(String::from(path)), left: None, spool: None })));
    // the list is shared: its growth belongs to the kernel, not to the caller's group (a 256-byte
    // list grown in a cell stayed charged to the removed cell, GRENZTEST OFFEN-PLAN 3.24)
    if !crate::heap::kernel(|| crate::mem::try_reserve(&mut open, 1)) {
        return None;
    }
    crate::heap::kernel(|| open.push((String::from(path), Arc::downgrade(&content))));
    Some(content)
}

/// The file at `old` was renamed to `new`: open descriptions store at the new name from now on (as
/// on Linux, where they keep writing into the renamed file), and a later open of `new` joins them.
/// What was open at `new` before is no longer that file (it was replaced).
pub fn renamed(old: &str, new: &str) {
    let mut open = OPEN.lock();
    // the file that was at `new` is gone: its descriptions store nothing over the renamed one
    for (p, w) in open.iter() {
        if p == new {
            if let Some(c) = w.upgrade() {
                c.lock().path = None;
            }
        }
    }
    open.retain(|(p, w)| p != new && w.strong_count() > 0);
    for (p, w) in open.iter_mut() {
        if p == old {
            crate::heap::kernel(|| {
                if let Some(c) = w.upgrade() {
                    c.lock().path = Some(String::from(new));
                }
                *p = String::from(new);
            });
        }
    }
}

/// Whether a file below the directory `at` is open.
pub fn open_below(at: &str) -> bool {
    let below = alloc::format!("{at}/");
    OPEN.lock().iter().any(|(p, w)| w.strong_count() > 0 && p.starts_with(&below))
}

/// The directory `old` was moved to `new` with its contents: open files below it store at their
/// new place.
pub fn renamed_tree(old: &str, new: &str) {
    let below = alloc::format!("{old}/");
    let mut open = OPEN.lock();
    for (p, w) in open.iter_mut() {
        if let Some(rest) = p.strip_prefix(&below) {
            let moved = crate::heap::kernel(|| alloc::format!("{new}/{rest}"));
            crate::heap::kernel(|| {
                if let Some(c) = w.upgrade() {
                    c.lock().path = Some(moved.clone());
                }
            });
            *p = moved;
        }
    }
}

/// The file at `path` was removed: what open descriptions write from now on is not stored (it
/// would bring the file back), and a later open of the name is a new file.
pub fn removed(path: &str) {
    let mut open = OPEN.lock();
    for (p, w) in open.iter() {
        if p == path {
            if let Some(c) = w.upgrade() {
                c.lock().path = None;
            }
        }
    }
    open.retain(|(p, w)| p != path && w.strong_count() > 0);
}
