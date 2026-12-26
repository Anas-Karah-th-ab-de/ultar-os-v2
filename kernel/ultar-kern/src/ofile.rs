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

mod again;
mod dir;
mod durable;
mod gone;
mod large;
mod late;
mod made;
mod node;
pub use again::reopen;
pub use dir::{getdents, OpenDir};
pub use durable::{close, fsync, settle, syncfs};
pub use gone::{gone, Gone};
pub use large::{read_fd, spooled_of};
pub use late::description;
pub use node::{is_open, leaving, open_below, removed, renamed, renamed_tree, still, stored_mappings, Node};

/// The file at `path`: the node of whoever has it open or mapped, or a new one. `None`: no memory.
pub fn node_at(path: &str) -> Option<Arc<Node>> {
    node::at(path, false)
}


use crate::fs::piece;
use crate::isolation::mount::Opts;
use crate::notify::Opener;
use crate::proc::{Fd, FdKind};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// The bytes of an open file, shared by all its descriptions.
pub struct Content {
    /// The file's bytes as the descriptors see them.
    pub data: Arc<Vec<u8>>,
    /// Written since the last store.
    pub dirty: bool,
    /// Which file it is: stored under the name that has now, nowhere once it was removed (as on Linux).
    node: Arc<Node>,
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

/// Bytes kept in memory before whole blocks of a spooled file go to the disk: the `write` that fills them takes as
/// long as their way there (32 MiB until 24.12.2026: half a second on the G1).
const SPOOL_CHUNK: usize = 4 << 20;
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

    /// The file was stored with `bytes` from a shared mapping: every description sees them, nothing is left to
    /// store. Who wrote or emptied it since wrote into the mapping, too, in one go under the lock held here
    /// (`filemap::wrote`): was that after `bytes` were taken out of it, the file is what it holds now (`news`), and that
    /// is to be stored – the same bytes, too: they may have been written after the stored file was emptied.
    fn stored(&mut self, bytes: Arc<Vec<u8>>, news: impl FnOnce() -> Option<Arc<Vec<u8>>>) {
        let news = news();
        if news.is_none() && !self.dirty && self.spool.is_none() && *self.data == *bytes {
            return;
        }
        self.spool = None;
        self.dirty = news.is_some();
        self.data = news.unwrap_or(bytes);
    }

    /// Moves the whole blocks of the tail (`all`: every byte) to the disk.
    fn spool_out(&mut self, all: bool) -> bool {
        let Some((block, open)) = self.spool.as_ref().map(|s| (s.block as usize, s.disk.is_some())) else { return true };
        let n = if all { self.data.len() } else { self.data.len() / block * block };
        if !open || n == 0 {
            return open;
        }
        // (a copy when a reader still holds the bytes: what the disk refuses in the middle stays here)
        if self.tail(0).is_err() {
            return false;
        }
        let Some((sp, disk)) = self.spool.as_mut().and_then(|s| Some((s.mount, s.disk.as_mut()?))) else { return false };
        let done = piece::append(sp, disk, &self.data[..n]);
        if let Some(s) = self.spool.as_mut() {
            s.base += done as u64;
        }
        if done == n {
            self.data = Arc::new(self.data[n..].to_vec());
        } else if let Some(tail) = Arc::get_mut(&mut self.data) {
            tail.drain(..done);
        }
        done == n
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
        let node = self.node.clone();
        let _name = node.hold_name();
        let Some(path) = node.path().filter(|_| self.spool.is_some() && self.dirty) else {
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
            crate::ftime::touch(&path);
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

/// The file or folder (`dir`) at `path`, held so that it can be told apart from what gets its name next.
pub fn held(path: &str, dir: bool) -> Option<Arc<Node>> {
    node::at(path, dir)
}

/// One open file description: the file, the content it shares, and its own position.
pub struct OpenFile {
    node: Arc<Node>,
    content: Arc<Mutex<Content>>,
    pos: AtomicU64,
    /// Whose descriptor it is, for those who watch the file (notify.rs).
    pub opener: Opener,
    /// A file the kernel makes (made.rs); `None`: one that is stored.
    made: Option<made::Made>,
    /// Its maker need not wait for the medium (late.rs).
    late: bool,
}

/// An open description of a memory object: its position, shared by `dup` and `fork`, and the file whose
/// pages the object shows (bigfile.rs; `None`: `memfd_create`).
pub struct MemFile {
    pub pos: AtomicU64,
    pub file: Option<Arc<Node>>,
    /// What the mount forbids through which the file was opened (`noexec`: its pages are never executable).
    pub opts: Opts,
    pub opener: Opener,
}

impl MemFile {
    pub fn new(file: Option<Arc<Node>>, opts: Opts) -> Arc<MemFile> {
        Arc::new(MemFile { pos: AtomicU64::new(0), file, opts, opener: Opener::default() })
    }
}

impl Drop for OpenFile {
    fn drop(&mut self) {
        crate::flock::description_gone();
        crate::notify::closed(&self.node, &self.opener, false);
    }
}

impl Drop for MemFile {
    fn drop(&mut self) {
        crate::flock::description_gone();
        if let Some(node) = &self.file {
            crate::notify::closed(node, &self.opener, false);
        }
    }
}

impl OpenFile {
    fn of(content: Arc<Mutex<Content>>) -> Arc<OpenFile> {
        let node = content.lock().node.clone();
        Arc::new(OpenFile { node, content, pos: AtomicU64::new(0), opener: Opener::default(), made: None, late: false })
    }

    /// A description of `path` at position 0: the content of an open of the same file if there is
    /// one, else `stored` (the bytes on the file system). A file the kernel makes has the bytes of this
    /// open. `None`: no memory for the table.
    pub fn open(path: &str, stored: Arc<Vec<u8>>) -> Option<Arc<OpenFile>> {
        if crate::fs::is_made(path) {
            return made::open(path, stored, true);
        }
        node::content_at(path, |node| Content { data: stored, dirty: false, node, spool: None }).map(OpenFile::of)
    }

    /// A mapping was stored while this file was read for its open ([`stored_mappings`]): what came may be the bytes
    /// of before, it is read again. (From now on a store finds the open file and gives it the bytes.)
    pub fn read_again(&self) {
        let mut c = self.content.lock();
        if c.dirty || c.spool.is_some() {
            return;
        }
        if let Some(crate::fs::Node::File(data)) = self.node.path().and_then(|p| crate::fs::open(&p)) {
            c.data = data;
        }
    }

    /// Which file it is.
    pub fn node(&self) -> &Arc<Node> {
        &self.node
    }

    /// A description of `path` that empties the file (`O_TRUNC`, `O_CREAT` of a new file): the
    /// shared content becomes empty for every description of the path, and for who has it mapped.
    pub fn open_empty(path: &str) -> Option<Arc<OpenFile>> {
        let f = OpenFile::open(path, Arc::new(Vec::new()))?;
        {
            let _one = f.node.hold_bytes();
            let mut c = f.content.lock();
            crate::filemap::truncated(&f.node, true, 0);
            // pieces of a spooled file are given back; an existing large file keeps its blocks
            // until the caller's store of the empty file frees them
            c.spool = None;
            c.data = Arc::new(Vec::new());
            c.dirty = false;
            drop(c);
            if crate::filemap::of_disk(&f.node) {
                crate::filemap::truncated(&f.node, false, 0);
            }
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

    /// `f` on the bytes now, while nobody changes them ([`OpenFile::data`]).
    pub fn look<R>(&self, f: impl FnOnce(&[u8]) -> R) -> R {
        let c = self.content.lock();
        f(if c.spool.is_some() { &[] } else { &c.data })
    }

    /// Up to `n` bytes from `pos` on as they are now: in a mapping, on the disk or in memory.
    pub fn bytes(&self, pos: u64, n: usize) -> Result<Vec<u8>, i64> {
        if let Some(obj) = crate::filemap::live(&self.node) {
            return obj.read(pos, n);
        }
        if let Some(read) = self.read_large(pos, n) {
            return read;
        }
        let piece = self.look(|all| {
            let from = usize::try_from(pos).unwrap_or(usize::MAX).min(all.len());
            crate::mem::try_copy(&all[from..][..n.min(all.len() - from)])
        });
        piece.ok_or(-ENOMEM)
    }

    /// Its bytes where they are held in memory and no mapping has newer ones.
    pub fn held(&self) -> Option<Arc<Vec<u8>>> {
        (!self.spooled() && crate::filemap::live(&self.node).is_none()).then(|| self.data())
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
            let (mount, disk, block) = piece::begin(&c.node.path()?)?;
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

    /// Stores what was written since the last store under the name the file has now: `Some(result)`, or
    /// `None` when there is nothing to store. A removed file is stored nowhere; what could not be stored
    /// counts as written still. A spooled file is stored by `finish_spool`, not as a whole. While mappings may change
    /// the file, or what they changed is not stored yet, it is stored from their object, which holds what was written
    /// here, too: the bytes here are older, and stored beside it they were what stayed (25.12.2026).
    pub fn store(&self) -> Option<Result<(), i64>> {
        let mut c = self.content.lock();
        while c.dirty && c.spool.is_none() && crate::filemap::changing(&self.node) {
            drop(c);
            if let Some(r) = crate::filemap::sync_node(&self.node) {
                return Some(r);
            }
            // (it was stored and forgotten meanwhile: what is left here is new)
            c = self.content.lock();
        }
        if !c.dirty || c.spool.is_some() {
            return None;
        }
        // (the content is free for others while the disk is written, the name is not)
        let _name = self.node.hold_name();
        c.dirty = false;
        let (path, data) = (self.node.path()?, c.data.clone());
        drop(c);
        let store = if self.may_wait(&path) { crate::fs::store_file_late } else { crate::fs::store_file_res };
        let stored = store(&path, data);
        if stored.is_err() {
            self.content.lock().dirty = true;
        }
        Some(stored)
    }

    /// Where the file is now (`None`: it was removed).
    pub fn path(&self) -> Option<alloc::string::String> {
        self.node.path()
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
    let content = node::open_at(path)?;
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
