//! What makes changes on the mounted ext4 file systems durable: `sync`, the `fsync` of a directory,
//! and emptying their journals (`ext4/journal.rs`) – after a quiet moment and before the machine goes
//! down.

use super::{ext4_target, with_ext4, Mnt, MOUNTS};
use core::sync::atomic::{AtomicU64, Ordering};

/// Next look for a journal to empty (milliseconds since the start).
static NEXT: AtomicU64 = AtomicU64::new(0);

/// `sync`: every change made so far on a writable ext4 is on its medium.
pub fn sync_all() {
    for (_, m) in MOUNTS.lock().iter() {
        if let Mnt::Ext4(x, true) = m {
            x.sync();
        }
    }
}

/// `fsync` of something that holds no data of its own (a directory): the changes on the file system
/// of `path` are on the medium. `false`: the device refused.
pub fn sync_path(path: &str) -> bool {
    ext4_target(path).and_then(|(i, _)| with_ext4(i, |x| x.sync())).unwrap_or(true)
}

/// Every journal empty, every file system marked clean: before the machine goes down. Never waits: a
/// table held by a thread that will not run again is left as it is – the journal is replayed at the
/// next start.
pub fn settle_all() {
    let Some(m) = MOUNTS.try_lock() else { return };
    for (_, m) in m.iter() {
        if let Mnt::Ext4(x, true) = m {
            x.settle();
        }
    }
}

/// Nobody has a file or a disk at this moment: a look from the kernel's polling path would not wait for one. (Until
/// 25.12.2026 it got in between two pieces of a large file, and a processor that was free for the keyboard and the
/// network stood there for as long as a slow stick took for the next one.)
pub fn at_rest() -> bool {
    MOUNTS.at_rest() && crate::driver::BLOCK.at_rest()
}

/// From the kernel's polling path (at most twice a second): file systems without a change for a moment
/// are settled.
pub fn journal_poll() {
    let now = crate::arch::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + 500, Ordering::Relaxed);
    // a device in use elsewhere: later
    if !at_rest() {
        return;
    }
    let Some(m) = MOUNTS.try_lock() else { return };
    for (_, m) in m.iter() {
        if let Mnt::Ext4(x, true) = m {
            x.idle(now);
        }
    }
}
