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
//! the other ends closed when its `close` is done, as on Linux. The scheduler closes what a process left
//! that ended (`proc::bury`).

use crate::proc::Fd;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

static LEFT: Mutex<Vec<Vec<Fd>>> = Mutex::new(Vec::new());
/// Whether [`LEFT`] holds something (changed under its lock).
static ANY: AtomicBool = AtomicBool::new(false);
/// Messages closed in one go at most: a longer chain goes on with the next call or pass of a scheduler.
const AT_ONCE: usize = 8192;

/// `fds` are closed when this system call ends, or by the scheduler.
pub fn later(fds: Vec<Fd>) {
    if fds.is_empty() {
        return;
    }
    let mut left = LEFT.lock();
    crate::heap::kernel(|| left.push(fds));
    ANY.store(true, Ordering::Release);
}

/// Whether something is still to be closed.
pub fn any() -> bool {
    ANY.load(Ordering::Acquire)
}

/// The next message to close; `None`: nothing is left.
fn next() -> Option<Vec<Fd>> {
    let mut left = LEFT.lock();
    let fds = left.pop();
    if fds.is_none() {
        ANY.store(false, Ordering::Release);
        // (many at once made the list long: it gives the room back)
        crate::heap::kernel(|| left.shrink_to(16));
    }
    fds
}

/// Closes what was left. The caller holds no lock and is not on loan (`proc::lend`).
pub fn settle() {
    if !any() {
        return;
    }
    // (what travels in a socket closed here comes back to the list: `Drop for Pipe`)
    (0..AT_ONCE).map_while(|_| next()).for_each(drop);
}
