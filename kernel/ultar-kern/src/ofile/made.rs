//! Files the kernel makes when somebody asks: `/proc`, `/sys` and the tree of the groups.
//!
//! Every open has bytes of its own, and a read from the start makes them anew, as on Linux: a program that keeps
//! `/proc/stat` open and reads it from the start every second (`top`, `vmstat`, `free`) sees what holds at that
//! moment. Until 2026-12-25 all opens of such a file shared the bytes of whoever had it open first, and those never
//! changed: two programs that read `/proc/self/status` at the same time both got the first one's, also across cells.
//!
//! The kernel's log can be waited for: `poll` with `POLLPRI` on [`LOG`] ends when a line was written since the file was
//! opened or last read from its start. The log service had to look on a timer or, as it did, when somebody asked.

use super::{Content, OpenFile};
use crate::fs::Node as Found;
use crate::klog;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;

/// The kernel's log, the one file that tells of a change.
const LOG: &str = "/proc/ultar/protokoll";

/// What an open description of such a file remembers.
pub(super) struct Made {
    /// Where the kernel makes it: `/proc/self` is whoever opened it, not whoever reads.
    path: String,
    /// Its bytes are those of the open, and nobody read them yet.
    unread: AtomicBool,
    /// Where the log stood when its bytes were made (only for [`LOG`]).
    log: Option<AtomicU64>,
}

impl Made {
    fn new(path: &str, unread: bool) -> Made {
        let own = path.strip_prefix("/proc/self/").and_then(|rest| {
            let pid = crate::syscall::with(|p| p.link.ns().local(p.tgid)).flatten()?;
            Some(alloc::format!("/proc/{pid}/{rest}"))
        });
        // (what the open read of the log ends nobody knows where: the first read makes it again)
        let log = (path == LOG).then(|| AtomicU64::new(klog::stand()));
        Made {
            path: own.unwrap_or_else(|| String::from(path)),
            unread: AtomicBool::new(unread && log.is_none()),
            log,
        }
    }
}

/// A description of the file at `path` with the bytes the kernel made for this open; `None`: no memory.
pub(super) fn open(path: &str, bytes: Arc<Vec<u8>>, unread: bool) -> Option<Arc<OpenFile>> {
    let node = super::node_at(path)?;
    let content = Arc::new(Mutex::new(Content {
        data: bytes,
        dirty: false,
        node: node.clone(),
        spool: None,
    }));
    Some(Arc::new(OpenFile {
        node,
        content,
        pos: AtomicU64::new(0),
        made: Some(Made::new(path, unread)),
    }))
}

impl OpenFile {
    /// Whether a read at `at` (`None`: the position) starts anew in a file whose bytes were read before.
    pub(super) fn starts_over(&self, at: Option<u64>) -> bool {
        self.made.as_ref().is_some_and(|m| {
            at.unwrap_or_else(|| self.pos()) == 0 && !m.unread.swap(false, Ordering::SeqCst)
        })
    }

    /// Makes the bytes anew. Not under the lock of the processes: some files ask for it.
    pub(super) fn make_again(&self) {
        let Some(made) = &self.made else { return };
        if let Some(log) = &made.log {
            // (first where it stands: a line that comes in between is in the bytes and told once more)
            log.store(klog::stand(), Ordering::SeqCst);
        }
        // (a process that is gone: what was read of it last)
        if let Some(Found::File(bytes)) = crate::fs::open(&made.path) {
            self.content.lock().data = bytes;
        }
    }

    /// Whether this is the kernel's log: its descriptor can be waited for.
    pub fn is_log(&self) -> bool {
        self.made.as_ref().is_some_and(|m| m.log.is_some())
    }

    /// Whether the kernel wrote a line since these bytes of its log were made.
    pub fn log_grew(&self) -> bool {
        self.made
            .as_ref()
            .and_then(|m| m.log.as_ref())
            .is_some_and(|at| klog::stand() > at.load(Ordering::SeqCst))
    }
}
