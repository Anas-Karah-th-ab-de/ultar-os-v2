//! Allocation failure injection for tests (OFFEN-PLAN P4.5, docs/integration/kernel-memory-groups.md).
//!
//! The kernel console command `zuteilfehler <n> <seed> <program> [args]` starts a program whose system
//! calls – and those of every child it makes – see refused memory: of the requests that may be refused
//! at all (a user page from [`crate::mem::alloc_page`], a heap request of a page or more inside
//! [`crate::heap::fallible`]) about one in `n` fails, chosen by a pseudo-random sequence from `seed`,
//! exactly as if the kernel reserve had been reached (`Denied::Reserve`). Forced requests (small kernel
//! objects) are never touched: the kernel promises them (heap.rs), so a failure there would test a
//! promise the kernel does not make. Page faults are never touched either: only system calls.
//!
//! Who can switch it on: only the kernel console (console.rs/shell.rs), which an installed system
//! offers only with developer access. No system call reads or sets it, the mark of a process
//! ([`crate::proc::Proc::zuteilfehler`]) is set only by the console, and it only ever makes the marked
//! processes' own calls fail – no other process sees a refusal.

use core::sync::atomic::{AtomicU64, Ordering};

/// One request in this many fails (0: off).
static PERIOD: AtomicU64 = AtomicU64::new(0);
/// State of the pseudo-random sequence (xorshift64).
static STATE: AtomicU64 = AtomicU64::new(1);
/// Requests that could have failed / that were made to fail, since [`set`].
static ASKED: AtomicU64 = AtomicU64::new(0);
static INJECTED: AtomicU64 = AtomicU64::new(0);

fn step(mut x: u64) -> u64 {
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

/// Arm the injection: one in `period` requests fails (0 turns it off), sequence from `seed`.
pub fn set(period: u64, seed: u64) {
    STATE.store(step(seed | 1).max(1), Ordering::Relaxed);
    ASKED.store(0, Ordering::Relaxed);
    INJECTED.store(0, Ordering::Relaxed);
    PERIOD.store(period, Ordering::Relaxed);
}

/// (requests that could have failed, requests made to fail) since [`set`].
pub fn stats() -> (u64, u64) {
    (
        ASKED.load(Ordering::Relaxed),
        INJECTED.load(Ordering::Relaxed),
    )
}

/// Whether the request that may be refused now is to fail. Only true inside a system call of a
/// marked process (`percpu.zuteilfehler`, set by `proc::on_syscall`).
#[inline]
pub fn jetzt() -> bool {
    let cpu = crate::percpu::me();
    if cpu.zuteilfehler == 0 || cpu.undo != 0 {
        return false;
    }
    let n = PERIOD.load(Ordering::Relaxed);
    if n == 0 {
        return false;
    }
    ASKED.fetch_add(1, Ordering::Relaxed);
    let x = STATE
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |x| Some(step(x)))
        .unwrap_or(1);
    if step(x) % n != 0 {
        return false;
    }
    INJECTED.fetch_add(1, Ordering::Relaxed);
    crate::heap::note_denial(crate::groups::Denied::Reserve);
    true
}

/// Mark the thread group `tgid` (and, through inheritance, every child it makes from now on).
pub fn mark(tgid: u64) {
    for p in crate::proc::PROCS
        .lock()
        .iter_mut()
        .filter(|p| p.tgid == tgid)
    {
        p.zuteilfehler = true;
    }
}
