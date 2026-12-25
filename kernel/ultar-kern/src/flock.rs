//! `flock(2)` – advisory whole-file locks, as on Linux: the system updater keeps a second instance off its
//! state directory with one, programs guard their profile or their package database.
//!
//! A lock belongs to an open file description (every descriptor `dup` or `fork` made of one `open` shares
//! it) and lies on the file or directory behind it ([`Node`]) – not on a path: after a rename it is found
//! under the new name, and a file that took the old name has none. It ends with `LOCK_UN` or when the
//! last descriptor of the description closes. Several may share it (`LOCK_SH`) or one has it alone
//! (`LOCK_EX`); without `LOCK_NB` the caller sleeps until it is free, a signal ends the wait.
//!
//! Before 24.12.2026 a lock was a path and a process: closing the descriptor kept it, a shared one shut
//! everybody else out, nobody waited (`EWOULDBLOCK` at once), and it stayed on the name after a rename.

use crate::memfd::MemObj;
use crate::ofile::{MemFile, Node, OpenDir, OpenFile};
use crate::proc::FdKind;
use crate::syscall::with;
use crate::waitkey::{Key, Seen};
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

const EBADF: i64 = 9;
const EWOULDBLOCK: i64 = 11;
const EINVAL: i64 = 22;
const ENOLCK: i64 = 37;
const LOCK_SH: u64 = 1;
const LOCK_EX: u64 = 2;
const LOCK_NB: u64 = 4;
const LOCK_UN: u64 = 8;
/// Upper bounds: all locks held at once, and those of one user – no app takes the table away from the rest (the
/// updater does not run without its lock).
const MAX_LOCKS: usize = 8192;
const MAX_USER: usize = 1024;

/// What a lock lies on (also a record lock, `reclock.rs`).
#[derive(Clone)]
pub enum On {
    File(Arc<Node>),
    /// An object of `memfd_create`: a file without a name.
    Mem(Arc<MemObj>),
}

impl On {
    pub fn is(&self, other: &On) -> bool {
        match (self, other) {
            (On::File(a), On::File(b)) => Arc::ptr_eq(a, b),
            (On::Mem(a), On::Mem(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// The description that has a lock. The lock is gone with it, whoever closes the last descriptor.
#[derive(Clone)]
pub enum By {
    File(Weak<OpenFile>),
    Dir(Weak<OpenDir>),
    Mem(Weak<MemFile>),
}

impl By {
    pub fn there(&self) -> bool {
        match self {
            By::File(f) => f.strong_count() > 0,
            By::Dir(d) => d.strong_count() > 0,
            By::Mem(m) => m.strong_count() > 0,
        }
    }

    pub fn is(&self, other: &By) -> bool {
        match (self, other) {
            (By::File(a), By::File(b)) => a.ptr_eq(b),
            (By::Dir(a), By::Dir(b)) => a.ptr_eq(b),
            (By::Mem(a), By::Mem(b)) => a.ptr_eq(b),
            _ => false,
        }
    }
}

struct Lock {
    on: On,
    by: By,
    user: u32,
    shared: bool,
}

static LOCKS: Mutex<Vec<Lock>> = Mutex::new(Vec::new());
/// Whether there may be a lock at all (a close asks for nothing else then).
static ANY: AtomicBool = AtomicBool::new(false);

/// What `flock` answers.
pub enum Answer {
    Val(i64),
    /// Somebody else has it: look again when a lock went.
    Wait(Seen),
}

/// The last descriptor of a description closed: its lock goes now (what stands in the table keeps the description's
/// place in memory, and that is its group's), and whoever waits for a lock looks again.
pub fn description_gone() {
    crate::reclock::description_gone();
    if !ANY.load(Ordering::Acquire) {
        return;
    }
    // (one at a time, dropped without the table held; no memory is asked for: a process may end for lack of it)
    while let Some(gone) = take_gone() {
        drop(gone);
    }
    Key::FLOCK.changed(crate::kernspeed::Src::Close);
}

fn take_gone() -> Option<Lock> {
    let mut locks = LOCKS.lock();
    let gone = locks.iter().position(|l| !l.by.there()).map(|i| locks.swap_remove(i));
    ANY.store(!locks.is_empty(), Ordering::Release);
    gone
}

/// The file and the description behind a descriptor; `None`: it is no file.
pub fn target_of(kind: &FdKind) -> Option<(On, By)> {
    match kind {
        FdKind::File { of, .. } => Some((On::File(of.node().clone()), By::File(Arc::downgrade(of)))),
        FdKind::Dir(d) => Some((On::File(d.node.clone()), By::Dir(Arc::downgrade(d)))),
        FdKind::Mem(m, d) => {
            let on = d.file.clone().map_or_else(|| On::Mem(m.clone()), On::File);
            Some((on, By::Mem(Arc::downgrade(d))))
        }
        _ => None,
    }
}

/// The same of a descriptor of the caller, and its user.
fn target(fd: u64) -> Result<(On, By, u32), i64> {
    with(|p| match p.fd(fd) {
        Some(d) => target_of(&d.kind).map(|(on, by)| (on, by, p.g.iso.cred.euid())).ok_or(-EINVAL),
        None => Err(-EBADF),
    })
    .unwrap_or(Err(-EBADF))
}

/// Whether `user` gets no further lock.
fn full(locks: &[Lock], user: u32) -> bool {
    locks.len() >= MAX_LOCKS || user != 0 && locks.iter().filter(|l| l.user == user).count() >= MAX_USER
}

/// The `flock` system call.
pub fn sys_flock(fd: u64, op: u64) -> Answer {
    let (on, by, user) = match target(fd) {
        Ok(t) => t,
        Err(e) => return Answer::Val(e),
    };
    let shared = match op & !LOCK_NB {
        LOCK_UN => None,
        LOCK_SH => Some(true),
        LOCK_EX => Some(false),
        _ => return Answer::Val(-EINVAL),
    };
    // read before the look at the locks: one that goes right after it still ends the wait
    let seen = Key::FLOCK.seen();
    let mut locks = LOCKS.lock();
    // the one this description has goes first, also when it asks for the other kind (as on Linux: from
    // shared to alone is not one step, somebody else may come between)
    if shared.is_some() && locks.iter().any(|l| l.by.is(&by) && Some(l.shared) == shared) {
        return Answer::Val(0);
    }
    let (mut gone, mut i) = (Vec::new(), 0);
    while i < locks.len() {
        if locks[i].by.there() && !locks[i].by.is(&by) {
            i += 1;
        } else {
            gone.push(locks.swap_remove(i));
        }
    }
    let freed = !gone.is_empty();
    let answer = match shared {
        None => Answer::Val(0),
        Some(shared) if locks.iter().any(|l| l.on.is(&on) && !(shared && l.shared)) => {
            if op & LOCK_NB != 0 {
                Answer::Val(-EWOULDBLOCK)
            } else {
                Answer::Wait(seen)
            }
        }
        Some(_) if full(&locks, user) => Answer::Val(-ENOLCK),
        Some(shared) => {
            // the table is shared by all processes: its room belongs to the kernel (GRENZTEST
            // OFFEN-PLAN 3.24: a node grown in a cell stayed charged to the removed cell)
            crate::heap::kernel(|| locks.push(Lock { on, by, user, shared }));
            Answer::Val(0)
        }
    };
    ANY.store(!locks.is_empty(), Ordering::Release);
    drop(locks);
    // (a node or an object may go with its lock: not under the table)
    drop(gone);
    if freed {
        Key::FLOCK.changed(crate::kernspeed::Src::Close);
    }
    answer
}
