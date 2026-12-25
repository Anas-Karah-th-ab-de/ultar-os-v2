//! The lock of all file systems, and who goes first. The lock of the disks (`driver::BLOCK`) is one of these too: a drive
//! that is written as a whole (`rawpart.rs`) gives way between two pieces.
//!
//! One lock covers the mounted file systems (`MOUNTS`): whoever opens, reads or stores a file has it while the disk
//! works. A spin lock is not fair: a core that gives it back and takes it again at once wins against those that
//! wait. A long access – a large file is copied, a language model is loaded – that took it for one piece after the
//! other kept everybody else out: on the G1 (24.12.2026) an app that opens in 0.2 s needed 3.5 to 12 s meanwhile.
//!
//! So a long access holds the lock for one piece at a time (at most [`PIECE`] bytes) and gives way in between
//! ([`Turns::give_way`]): to those that wait, and to those that come right after them – a program that starts asks
//! for hundreds of small pieces one after the other. It stays away as long as they keep coming, at most
//! [`PAUSE_NS`] per piece, so it goes on at a tenth of its speed at worst and loses nothing while nobody else
//! wants a file.

use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use spin::{Mutex, MutexGuard};

/// Bytes read or written under one hold of the lock.
pub const PIECE: usize = 1 << 20;
/// Others count as still coming until this long after the last of them.
const QUIET_NS: u64 = 300_000;
/// Longest pause between two pieces.
const PAUSE_NS: u64 = 5_000_000;

/// How long each core has waited for such a lock since the start (ns).
static WAITED: [AtomicU64; crate::arch::MAXCPU] = [const { AtomicU64::new(0) }; crate::arch::MAXCPU];

fn waited_here() -> &'static AtomicU64 {
    &WAITED[crate::percpu::id() % WAITED.len()]
}

/// How long this core has waited for such a lock since the start (ns).
pub(super) fn waited() -> u64 {
    waited_here().load(Ordering::Relaxed)
}

/// A spin lock whose long holders give way.
pub struct Turns<T> {
    inner: Mutex<T>,
    /// The core that has it, or had it last.
    holder: AtomicUsize,
    /// Cores that wait for it now.
    waiting: AtomicU32,
    /// Long accesses that pause now.
    pausing: AtomicU32,
    /// When somebody last got it after a wait, or during a pause of a long access (ns since the start).
    last: AtomicU64,
}

impl<T> Turns<T> {
    /// A free lock around `t`.
    pub const fn new(t: T) -> Turns<T> {
        Turns { inner: Mutex::new(t), holder: AtomicUsize::new(0), waiting: AtomicU32::new(0), pausing: AtomicU32::new(0), last: AtomicU64::new(0) }
    }

    /// Takes the lock; waits for it.
    pub fn lock(&self) -> MutexGuard<'_, T> {
        if let Some(g) = self.try_lock() {
            if self.pausing.load(Ordering::Relaxed) != 0 {
                self.last.store(crate::arch::uptime_ns(), Ordering::Relaxed);
            }
            return g;
        }
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let start = crate::arch::uptime_ns();
        let g = loop {
            if let Some(g) = self.try_lock() {
                break g;
            }
            while self.inner.is_locked() {
                crate::wachhund::waits(self.holder.load(Ordering::Relaxed));
                crate::arch::pause();
            }
        };
        let now = crate::arch::uptime_ns();
        self.last.store(now, Ordering::Relaxed);
        waited_here().fetch_add(now.saturating_sub(start), Ordering::Relaxed);
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        g
    }

    /// Whether nobody has it, and no long access is between two of its pieces: whoever got in there would wait for the
    /// next one of them.
    pub fn at_rest(&self) -> bool {
        self.pausing.load(Ordering::Relaxed) == 0 && self.try_lock().is_some()
    }

    /// Takes the lock if it is free.
    pub fn try_lock(&self) -> Option<MutexGuard<'_, T>> {
        self.inner.try_lock().inspect(|_| self.holder.store(crate::percpu::id(), Ordering::Relaxed))
    }

    /// Between two pieces of a long access: lets the others in (module text), and does what this core owes the
    /// rest of the system during a long call (`proc::between`). Call it without this lock and without one of a
    /// device, of the heap or of the processes.
    pub fn give_way(&self) {
        crate::proc::between::pieces();
        let start = crate::arch::uptime_ns();
        self.pausing.fetch_add(1, Ordering::SeqCst);
        loop {
            let now = crate::arch::uptime_ns();
            let coming = now.saturating_sub(self.last.load(Ordering::Relaxed)) < QUIET_NS;
            if self.waiting.load(Ordering::SeqCst) == 0 && !coming || now.saturating_sub(start) > PAUSE_NS {
                break;
            }
            crate::arch::pause();
        }
        self.pausing.fetch_sub(1, Ordering::SeqCst);
    }
}
