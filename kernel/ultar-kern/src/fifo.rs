//! Named pipes (`mkfifo`, `mknod` with `S_IFIFO`; fifo(7)): an entry without content in the layer in memory, as a Unix
//! socket's – below a folder on a disk, too, and gone after a restart –, and, while somebody has it open, one pipe behind it.
//! Who opens it to read waits until somebody opens it to write, and the other way round; `O_NONBLOCK` does not wait, and
//! finds nobody to write for (`ENXIO`); with `O_RDWR` nobody waits. What nobody read is gone with the last who had it open.

use crate::isolation::path::{parent, Loc};
use crate::kernspeed::Src;
use crate::ofile::Node;
use crate::perm::{self, Attr};
use crate::pipe::Pipe;
use crate::proc::{Fd, FdKind};
use crate::syscall::with;
use crate::waitkey::Seen;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering::SeqCst};
use spin::Mutex;

const EPERM: i64 = 1;
const ENOENT: i64 = 2;
const EINTR: i64 = 4;
const ENXIO: i64 = 6;
const EBADF: i64 = 9;
const ENOMEM: i64 = 12;
const EFAULT: i64 = 14;
const EEXIST: i64 = 17;
const EINVAL: i64 = 22;
const ENOSPC: i64 = 28;
const EROFS: i64 = 30;
const O_NONBLOCK: u64 = 0x800;
const O_CLOEXEC: u64 = 0x80000;
const O_PATH: u64 = 0x200000;
/// The sides, as indexes.
const READ: usize = 0;
const WRITE: usize = 1;

/// Answer of an open that waits (no error number a program sees): `Proc::opening` says for what.
pub const WAITS: i64 = -512;

/// A named pipe while somebody has it open.
struct Named {
    /// The entry, whatever its name is by now.
    node: Arc<Node>,
    pipe: Arc<Pipe>,
    /// How often it was opened to read, and to write.
    came: [AtomicU64; 2],
}

static NAMED: Mutex<Vec<Weak<Named>>> = Mutex::new(Vec::new());

impl Named {
    /// The one at `host`, opened by others or new. `None`: no memory.
    fn at(host: &str) -> Option<Arc<Named>> {
        let node = crate::ofile::node_at(host)?;
        // (both outlive the process that opened it first: the kernel's, not its group's)
        crate::heap::kernel(|| {
            let mut all = NAMED.lock();
            all.retain(|n| n.strong_count() > 0);
            if let Some(n) = all.iter().filter_map(Weak::upgrade).find(|n| Arc::ptr_eq(&n.node, &node)) {
                return Some(n);
            }
            if !crate::mem::try_reserve(&mut all, 1) {
                return None;
            }
            let new = Arc::new(Named { node, pipe: Pipe::new(), came: [AtomicU64::new(0), AtomicU64::new(0)] });
            all.push(Arc::downgrade(&new));
            Some(new)
        })
    }
}

/// An open description of a named pipe: the ends it holds, until the last descriptor of it is closed.
pub struct End {
    named: Arc<Named>,
    holds: [bool; 2],
    /// The other side it waits for, and how often that had come before.
    alone: Option<(usize, u64)>,
    /// It was opened to read without waiting while nobody wrote: how often a writer had come then. Until the next one
    /// comes `poll` does not say that the writers are gone.
    unwritten: Option<u64>,
}

impl End {
    fn new(named: Arc<Named>, flags: u64) -> Result<End, i64> {
        let (acc, wait) = (flags & 3, flags & O_NONBLOCK == 0);
        // (`O_PATH`: who only has the place of it opens neither)
        let holds = [acc != 1, acc != 0].map(|h| h && flags & O_PATH == 0);
        let open = [&named.pipe.readers, &named.pipe.writers];
        let nobody = |side: usize| (open[side].load(SeqCst) == 0).then(|| (side, named.came[side].load(SeqCst)));
        let other = match holds {
            [true, false] => nobody(WRITE),
            [false, true] => nobody(READ),
            _ => None,
        };
        if !wait && holds == [false, true] && other.is_some() {
            return Err(-ENXIO);
        }
        for side in [READ, WRITE].into_iter().filter(|s| holds[*s]) {
            named.came[side].fetch_add(1, SeqCst);
            open[side].fetch_add(1, SeqCst);
        }
        let unwritten = other.filter(|_| !wait).map(|(_, came)| came);
        named.pipe.changed(Src::PipeEnd);
        Ok(End { named, holds, alone: other.filter(|_| wait), unwritten })
    }

    /// Whether it still waits: the other side did not come since. (One that came and went again counts, as in Linux.)
    fn waits(&self) -> bool {
        self.alone.is_some_and(|(side, came)| self.named.came[side].load(SeqCst) == came)
    }

    /// The pipe, for a descriptor that may read it.
    pub fn reads(&self) -> Option<&Arc<Pipe>> {
        self.holds[READ].then_some(&self.named.pipe)
    }

    /// The pipe, for a descriptor that may write it.
    pub fn writes(&self) -> Option<&Arc<Pipe>> {
        self.holds[WRITE].then_some(&self.named.pipe)
    }

    /// The pipe.
    pub fn pipe(&self) -> &Arc<Pipe> {
        &self.named.pipe
    }

    /// The entry.
    pub fn node(&self) -> &Arc<Node> {
        &self.named.node
    }

    /// What `poll` says of it, of `ev` (POLLIN 1, POLLOUT 4; POLLERR 8 and POLLHUP 0x10 are said unasked). At its end a pipe
    /// says POLLHUP alone; for `select` that counts as readable.
    pub fn events(&self, ev: u32) -> u32 {
        let p = &self.named.pipe;
        let gone = self.holds[READ] && p.writers.load(SeqCst) == 0 && self.unwritten != Some(self.named.came[WRITE].load(SeqCst));
        let readable = self.holds[READ] && !p.buf.lock().is_empty();
        let writable = self.holds[WRITE] && p.writable();
        let unread = self.holds[WRITE] && p.read_closed();
        ev & readable as u32 | ev & (writable as u32) << 2 | (unread as u32) << 3 | (gone as u32) << 4
    }
}

impl Drop for End {
    fn drop(&mut self) {
        if self.holds[READ] {
            self.named.pipe.reader_gone();
        }
        if self.holds[WRITE] {
            self.named.pipe.writers.fetch_sub(1, SeqCst);
        }
        self.named.pipe.changed(Src::Close);
    }
}

/// Whether the entry with `attr` is a named pipe.
pub fn is(attr: &Attr) -> bool {
    attr.mode & perm::S_IFMT == perm::S_IFIFO
}

/// mknod, mknodat: a named pipe, a socket nobody listens at, or an empty file. The nodes of devices are the kernel's alone
/// (`EPERM`, as Linux says to who has no `CAP_MKNOD`).
pub fn sys_mknod(dirfd: i64, path: u64, mode: u32) -> i64 {
    match mode & perm::S_IFMT {
        kind @ (perm::S_IFIFO | perm::S_IFSOCK) => {
            let loc = crate::syscall::ustr(path).ok_or(-EFAULT).and_then(|p| crate::syscall::locate(dirfd, &p, false));
            loc.and_then(|loc| make(&loc, kind, mode)).err().unwrap_or(0)
        }
        // O_CREAT | O_EXCL | O_WRONLY
        0 | perm::S_IFREG => match crate::syscall::sys_open(dirfd, path, 0o301, mode as u64 & 0o7777) {
            fd if fd >= 0 => crate::syscall::sys_close(fd as u64),
            e => e,
        },
        perm::S_IFCHR | perm::S_IFBLK | perm::S_IFDIR => -EPERM,
        _ => -EINVAL,
    }
}

/// The entry `kind` without content at `loc`, with the mode `mode`.
fn make(loc: &Loc, kind: u32, mode: u32) -> Result<(), i64> {
    if perm::of(&loc.host).is_some() {
        return Err(-EEXIST);
    }
    if loc.read_only {
        return Err(-EROFS);
    }
    // a cell must not add entries to the kernel's own trees (they are shared by every view)
    if ["/proc", "/dev", "/sys"].iter().any(|d| crate::isolation::mount::below(&loc.host, d).is_some()) {
        return Err(-EPERM);
    }
    if !matches!(crate::fs::stat(&parent(&loc.host)), Some((1, _))) {
        return Err(-ENOENT);
    }
    perm::may_create(&loc.host)?;
    if !crate::isolation::tmpfs::store(&loc.host, Arc::new(Vec::new())) {
        return Err(-ENOSPC);
    }
    perm::created(&loc.host, kind, mode & 0o7777);
    crate::ftime::touch(&loc.host);
    crate::ftime::beside(&loc.host);
    crate::notify::made(&loc.host, false);
    Ok(())
}

/// `open` with `flags` of the named pipe at `host`, whose rights the caller has: the descriptor, an error or [`WAITS`].
pub fn open(host: &str, flags: u64) -> i64 {
    let Some(named) = Named::at(host) else { return -ENOMEM };
    match End::new(named, flags) {
        Ok(end) => arrive(Arc::new(end), flags),
        Err(e) => e,
    }
}

/// The calling thread's `open` that waited looks again; `None`: this is another call.
pub fn goes_on(flags: u64) -> Option<i64> {
    let (end, _) = with(|p| p.opening.take()).flatten()?;
    Some(arrive(end, flags))
}

fn arrive(end: Arc<End>, flags: u64) -> i64 {
    // (seen before the look: who comes right after it ends the wait)
    let seen = end.pipe().key().seen();
    if end.waits() {
        with(|p| p.opening = Some((end, seen)));
        return WAITS;
    }
    with(|p| p.add_fd(Fd { kind: FdKind::Fifo(end), cloexec: flags & O_CLOEXEC != 0, flags: flags as u32 & !(O_CLOEXEC as u32) }, 0)).unwrap_or(-EBADF)
}

/// What the calling thread's `open` waits for.
pub fn waited() -> Result<Seen, i64> {
    with(|p| p.opening.as_ref().map(|o| o.1)).flatten().ok_or(-EINTR)
}
