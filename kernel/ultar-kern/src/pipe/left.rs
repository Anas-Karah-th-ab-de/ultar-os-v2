//! Descriptors that were sent (`SCM_RIGHTS`) and that nobody takes any more: the receiver closed its end or
//! the connection ended, a plain `read` took the bytes they travelled with, or the receiver had no room for
//! them. They are closed here, one after the other and without a lock – never where they are dropped:
//!
//! * A socket on its way can carry another one, that one the next, as deep as the program that made the
//!   chain likes (`scm.rs` refuses rings, not chains). Closed one inside the other they ran over the
//!   kernel stack: any program could stop the machine (25.12.2026, `fdtest` part 10).
//! * The last close of a written file stores it and may wait for a disk behind a driver process, a wait that
//!   needs the process lock – under which most of them are dropped.
//!
//! The system call that left them closes them before it returns (`proc::on_syscall`), so a program finds
//! the other ends closed when its `close` is done, as on Linux. What a process leaves that ends goes with it
//! (`proc/grave.rs`). Each processor has a list of its own: with one for all, another one helped, and `close`
//! returned while that one was still at it.

use crate::proc::Fd;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

struct Left {
    list: Mutex<Vec<Vec<Fd>>>,
    /// Whether the list holds something (changed under its lock).
    any: AtomicBool,
}

static LEFT: [Left; crate::arch::MAXCPU] = [const { Left { list: Mutex::new(Vec::new()), any: AtomicBool::new(false) } }; crate::arch::MAXCPU];
/// Messages closed in one go at most: a longer chain goes on with the next call or pass of the scheduler here.
const AT_ONCE: usize = 8192;

fn own() -> &'static Left {
    &LEFT[crate::percpu::id()]
}

/// `fds` are closed when this system call ends, or by the scheduler.
pub fn later(fds: Vec<Fd>) {
    if fds.is_empty() {
        return;
    }
    let l = own();
    let mut list = l.list.lock();
    crate::heap::kernel(|| list.push(fds));
    l.any.store(true, Ordering::Release);
}

/// Whether something is still to be closed here.
pub fn any() -> bool {
    own().any.load(Ordering::Acquire)
}

/// All of it: it goes with a group that ends on this processor.
pub fn take() -> Vec<Vec<Fd>> {
    let l = own();
    let mut list = l.list.lock();
    l.any.store(false, Ordering::Release);
    core::mem::take(&mut *list)
}

/// The next message to close; `None`: nothing is left.
fn next() -> Option<Vec<Fd>> {
    let l = own();
    let mut list = l.list.lock();
    let fds = list.pop();
    if fds.is_none() {
        l.any.store(false, Ordering::Release);
        // (many at once made the list long: it gives the room back)
        crate::heap::kernel(|| list.shrink_to(16));
    }
    fds
}

/// Closes what was left here. The caller holds no lock and is not on loan (`proc::lend`).
pub fn settle() {
    if !any() {
        return;
    }
    // (what travels in a socket closed here comes back to the list: `Drop for Pipe`)
    (0..AT_ONCE).map_while(|_| next()).for_each(drop);
}
