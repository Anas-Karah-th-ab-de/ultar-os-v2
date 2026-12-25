//! What a process leaves when it ends and what has to be over before its parent hears of the end: files it wrote,
//! descriptors it had on their way to somebody, files it changed through mappings. All of it is closed and stored by
//! the scheduler, without the process lock ([`bury`]): the file system may wait for a disk behind a driver process, a
//! wait that needs that lock (`lend.rs`).
//!
//! Until 25.12.2026 the parent heard before: `waitpid` returned, and the lock of the dead process still held, or the
//! file it had written was not there yet.

use super::{tell_parent, Fd, PROCS};
use crate::memfd::MemObj;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

/// A group that ended (`end_group`), its parent not told yet (`Proc::closing`).
struct Ended {
    tgid: u64,
    /// Its open files: the last close of a written one stores it.
    files: Vec<Option<Fd>>,
    /// Descriptors on their way that nobody takes any more (`pipe/left.rs`).
    left: Vec<Vec<Fd>>,
    /// Files it could change through mappings (`filemap.rs`).
    mapped: Vec<Arc<MemObj>>,
}

static GRAVE: Mutex<Vec<Ended>> = Mutex::new(Vec::new());
/// Whether [`GRAVE`] holds something.
static SET: AtomicBool = AtomicBool::new(false);
/// How long the end of the machine waits for what other processors are storing.
const LAST_MS: u64 = 10_000;

/// The group `tgid` ends (under the process lock) and leaves this. `true`: its parent hears of it from [`bury`].
pub(super) fn lay(tgid: u64, files: Vec<Option<Fd>>, mapped: Vec<Arc<MemObj>>) -> bool {
    let left = crate::pipe::take_left();
    if files.is_empty() && left.is_empty() && mapped.is_empty() {
        return false;
    }
    push(Ended { tgid, files, left, mapped });
    true
}

fn push(e: Ended) {
    crate::heap::kernel(|| GRAVE.lock().push(e));
    SET.store(true, Ordering::Release);
}

/// Closes and stores what ended groups left behind. Called by the scheduler of every core before it picks a thread,
/// and before the machine is switched off – never under the process lock and never on a processor on loan (its owner
/// holds locks of the file system).
pub fn bury() {
    // file objects whose last mapping went (filemap.rs): first, an ended group below may wait for one of them
    crate::filemap::settle();
    if SET.swap(false, Ordering::AcqRel) {
        let ended = core::mem::take(&mut *GRAVE.lock());
        ended.into_iter().for_each(finish);
    }
    // descriptors on their way to nobody (pipe/left.rs), and what removed groups left (groups/tree.rs)
    crate::pipe::settle();
    crate::groups::settle();
}

fn finish(mut e: Ended) {
    drop(core::mem::take(&mut e.files));
    core::mem::take(&mut e.left).into_iter().for_each(drop);
    // (and what travelled in those)
    while crate::pipe::any_left() {
        crate::pipe::settle();
    }
    // The thread that ended the group may stand in its address space yet, on another processor, and the mappings are
    // there as long: what they changed is stored when it has left. That processor comes here after it (`run_one`
    // says so under the process lock, too)
    if !e.mapped.is_empty() {
        let ps = PROCS.lock();
        if ps.iter().any(|p| p.tgid == e.tgid && p.on_cpu) {
            push(e);
            return;
        }
    }
    crate::filemap::settle();
    if e.mapped.iter().any(crate::filemap::pending) {
        // another processor stores one of them: looked at again in the next pass
        push(e);
        return;
    }
    let mut ps = PROCS.lock();
    if let Some(p) = ps.iter_mut().find(|p| p.pid == e.tgid) {
        p.closing = false;
    }
    tell_parent(&mut ps, e.tgid);
}

/// [`bury`] before the machine goes: also what other processors are storing right now.
pub fn bury_all() {
    let end = crate::arch::uptime_ms() + LAST_MS;
    loop {
        bury();
        let open = SET.load(Ordering::Acquire) || crate::filemap::unstored();
        if !open || crate::arch::uptime_ms() > end {
            return;
        }
        core::hint::spin_loop();
    }
}
