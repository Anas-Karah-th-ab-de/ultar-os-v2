//! Open directories, and `getdents64`.
//!
//! A description knows its directory by its [`Node`]: after a rename `fstat`, `openat`, `fsync` and
//! `getdents64` go on in the directory that was opened, not at the name it had. The position is shared by
//! `dup` and `fork`; `rewinddir` reads the directory again (it gave the list of the `open` before, so a
//! program that removes what it finds and starts over found it all again).

use super::Node;
use crate::fs::{DirEnt, Kind};
use crate::isolation::mount::Opts;
use crate::isolation::path::{Loc, View};
use crate::isolation::ViewTag;
use crate::notify::Opener;
use crate::proc::FdKind;
use crate::syscall::{put, with};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use spin::Mutex;

const ENOENT: i64 = 2;
const EBADF: i64 = 9;
const ENOMEM: i64 = 12;
const EFAULT: i64 = 14;
const ENOTDIR: i64 = 20;
const EINVAL: i64 = 22;
/// One call fills at most this much (the caller asks again for the rest).
const MOST: usize = 65536;

/// An open file description of a directory.
pub struct OpenDir {
    pub node: Arc<Node>,
    /// The view it was opened in, where it was there and in the kernel's tree then.
    pub tag: ViewTag,
    view: String,
    host: String,
    /// What the mount forbids through which it was opened.
    pub opts: Opts,
    /// What is in it, as read when it was opened or rewound.
    list: Mutex<Arc<Vec<DirEnt>>>,
    /// Entries given out so far (`.` and `..` first).
    pos: AtomicUsize,
    /// Rewound: read again before the next entry.
    rewound: AtomicBool,
    pub opener: Opener,
}

impl OpenDir {
    /// `None`: no memory for the table of nodes.
    pub fn open(at: &Loc, list: Vec<DirEnt>) -> Option<Arc<OpenDir>> {
        let node = super::node::at(&at.host, true)?;
        let (view, host, opts) = (at.view.clone(), at.host.clone(), at.opts());
        Some(Arc::new(OpenDir { node, tag: at.tag, view, host, opts, list: Mutex::new(Arc::new(list)), pos: AtomicUsize::new(0), rewound: AtomicBool::new(false), opener: Opener::default() }))
    }

    /// Another description of the same directory, at its start (opened through `/proc/self/fd`).
    pub fn again(&self) -> Arc<OpenDir> {
        let list = Mutex::new(self.list.lock().clone());
        Arc::new(OpenDir { node: self.node.clone(), tag: self.tag, view: self.view.clone(), host: self.host.clone(), opts: self.opts, list, pos: AtomicUsize::new(0), rewound: AtomicBool::new(true), opener: Opener::default() })
    }

    /// Where the directory is now in `view`, the view it was opened in: `ENOENT` when it was removed or moved
    /// to where that view does not reach.
    pub fn place(&self, view: &View) -> Result<String, i64> {
        match self.node.path() {
            Some(p) if p == self.host => Ok(self.view.clone()),
            Some(p) => view.view_of(&p).ok_or(-ENOENT),
            None => Err(-ENOENT),
        }
    }

    /// The name `/proc/self/fd` shows.
    pub fn shown(&self, view: &View) -> String {
        self.place(view).unwrap_or_else(|_| alloc::format!("{} (deleted)", self.view))
    }

    /// `lseek`: to an entry, or from where it stands. Back at the start it reads the directory again.
    pub fn seek(&self, off: i64, whence: u64) -> i64 {
        let to = match whence {
            0 => off,
            1 => self.pos.load(Ordering::SeqCst) as i64 + off,
            _ => return -EINVAL,
        };
        if to < 0 {
            return -EINVAL;
        }
        if to == 0 {
            self.rewound.store(true, Ordering::SeqCst);
        }
        self.pos.store(to as usize, Ordering::SeqCst);
        to
    }

    /// The entries, read again after a rewind (what was read before when the directory is gone).
    fn entries(&self) -> Arc<Vec<DirEnt>> {
        if self.rewound.swap(false, Ordering::SeqCst) {
            if let Some(crate::fs::Node::Dir(now)) = self.node.path().and_then(|p| crate::fs::open(&p)) {
                *self.list.lock() = Arc::new(now);
            }
        }
        self.list.lock().clone()
    }
}

impl Drop for OpenDir {
    fn drop(&mut self) {
        crate::flock::description_gone();
        crate::notify::closed(&self.node, &self.opener, true);
    }
}

/// The number (`d_ino`) of the entry `name` in the directory at `at`: what `stat` says of it. `listed`: what
/// the listing brought along (0: nothing).
fn number(at: &str, name: &str, listed: u64) -> u64 {
    match name {
        "." => crate::fs::number(at),
        ".." => crate::fs::number(&crate::isolation::path::parent(at)),
        _ if listed != 0 => listed,
        _ => crate::perm::number(&alloc::format!("{}/{name}", at.trim_end_matches('/'))),
    }
}

/// `getdents64`.
pub fn getdents(fd: u64, buf: u64, count: u64) -> i64 {
    let dir = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::Dir(d)) => Ok(d.clone()),
        Some(_) => Err(-ENOTDIR),
        None => Err(-EBADF),
    })
    .unwrap_or(Err(-EBADF));
    let dir = match dir {
        Ok(d) => d,
        Err(e) => return e,
    };
    let count = (count as usize).min(MOST);
    let Some(mut out) = crate::mem::try_with_capacity::<u8>(count) else { return -ENOMEM };
    let list = dir.entries();
    let at = dir.node.last();
    let total = list.len() + 2;
    let mut pos = dir.pos.load(Ordering::SeqCst);
    while pos < total {
        let (name, kind, ino) = match pos {
            0 => (".", Kind::Dir, 0),
            1 => ("..", Kind::Dir, 0),
            i => (list[i - 2].name.as_str(), list[i - 2].kind, list[i - 2].ino),
        };
        let len = (19 + name.len() + 1 + 7) & !7;
        if out.len() + len > count {
            break;
        }
        let from = out.len();
        out.resize(from + len, 0);
        let r = &mut out[from..];
        r[0..8].copy_from_slice(&number(&at, name, ino).to_le_bytes());
        r[8..16].copy_from_slice(&((pos + 1) as u64).to_le_bytes());
        r[16..18].copy_from_slice(&(len as u16).to_le_bytes());
        r[18] = kind as u8;
        r[19..19 + name.len()].copy_from_slice(name.as_bytes());
        pos += 1;
    }
    if out.is_empty() && pos < total {
        return -EINVAL;
    }
    if !out.is_empty() && !put(buf, &out) {
        return -EFAULT;
    }
    dir.pos.store(pos, Ordering::SeqCst);
    out.len() as i64
}
