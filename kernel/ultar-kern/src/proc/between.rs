//! What a core owes the rest of the system while a system call on it takes long.
//!
//! A system call runs to its end with interrupts off. One that moves a large file to or from the disk takes up to
//! seconds, and on core 0 nobody read the keyboard and the pointer or turned the kernel's network meanwhile (that is
//! the work of its tick, `on_timer`); handlers of device interrupts that came during a wait for the disk
//! waited for the end, too. The G1 lost its network while a language model was loaded (24.12.2026). So such a call
//! does this work itself between two pieces, where it holds no lock that the work needs.

use core::sync::atomic::{AtomicU64, Ordering};

/// The work of core 0's tick is done at most this often.
const TICK_MS: u64 = 10;
/// When it was last done here.
static DONE: AtomicU64 = AtomicU64::new(0);

/// This core stands still, its interrupts off, until a sibling of the thread that just came into the kernel here is
/// done there (`paging/mark.rs`): it may be storing a large file for half a minute. Called in a loop; `next`: when the
/// work is due (ms since the start, 0 at first).
///
/// The work needs nothing of the address space that is waited for: core 0 does the same between two programs, where
/// it has none (`run_all`). Devices are not set up here: that may wait for a disk, too.
pub fn standing(next: &mut u64) {
    let now = crate::arch::uptime_ms();
    if now >= *next && core::mem::replace(next, now + TICK_MS) != 0 {
        work(crate::socket::poll_running);
    }
}

/// Between two pieces of a long system call. The caller holds no lock of a device, of the file systems or of the heap
/// (the content or the name of a file is none of these: nothing here looks at files). While the table of processes
/// is taken – perhaps by the caller – nothing is done.
pub fn pieces() {
    work(crate::socket::poll);
}

/// What this core owes the rest, with this look at the network.
fn work(network: fn()) {
    if super::PROCS.try_lock().is_none() {
        return;
    }
    // (what is made for others here is not the caller's memory)
    crate::heap::kernel(crate::irqwait::replay);
    if crate::percpu::id() == 0 {
        let now = crate::arch::uptime_ms();
        if now.saturating_sub(DONE.load(Ordering::Relaxed)) >= TICK_MS {
            DONE.store(now, Ordering::Relaxed);
            crate::heap::kernel(|| {
                crate::drivers::gen_xhci::irq::timer_pump();
                crate::eingabe::pumpen();
                network();
                crate::syscall::poll_input();
            });
        }
    }
    // events reported here meanwhile are looked at by a core that sleeps, not only after this call
    crate::apic::without_interrupts(super::nap::to_user);
}
