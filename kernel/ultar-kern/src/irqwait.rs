//! Waiting for a device inside the kernel without spinning: a disk driver that sent a command
//! halts its core until the device's interrupt (or the next timer tick) instead of reading the
//! completion queue in a tight loop.
//!
//! The kernel's paths are not written to be interrupted - the waiting driver and its callers
//! hold locks. So while a core waits here, only what is safe in that state runs on it: the
//! handlers of the waiting kind of device (they only count), the GPU's and the cross-core
//! vectors; the timer tick is acknowledged without its work, and every other device interrupt
//! is noted and its handler runs later from a place without locks ([`replay`]).

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Per core: it halts inside [`halt`].
static IN_WAIT: [AtomicBool; 64] = [const { AtomicBool::new(false) }; 64];
/// Vectors of the message-interrupt pool whose handler is safe during a wait (bit = vector - 64 … see `bit`).
static SAFE: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// Vectors that fired during a wait and whose handler still has to run.
static DEFERRED: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn bit(vector: u8) -> (usize, u64) {
    ((vector / 64) as usize, 1u64 << (vector % 64))
}

/// Whether this core halts in a kernel wait right now.
pub fn in_wait() -> bool {
    IN_WAIT[crate::percpu::id() % 64].load(Ordering::Relaxed)
}

/// The handler of `vector` only counts: it may run while a core waits.
pub fn mark_safe(vector: u8) {
    let (i, b) = bit(vector);
    SAFE[i].fetch_or(b, Ordering::Relaxed);
}

/// A pool vector fired on a waiting core: `true` if its handler may run now, else it is noted
/// for [`replay`].
pub fn admit(vector: u8) -> bool {
    let (i, b) = bit(vector);
    if SAFE[i].load(Ordering::Relaxed) & b != 0 {
        return true;
    }
    DEFERRED[i].fetch_or(b, Ordering::Relaxed);
    false
}

/// Runs the handlers noted during waits. Called where no lock is held (idle, timer from a
/// program).
pub fn replay() {
    for (i, word) in DEFERRED.iter().enumerate() {
        if word.load(Ordering::Relaxed) == 0 {
            continue;
        }
        let mut pending = word.swap(0, Ordering::Relaxed);
        while pending != 0 {
            let b = pending.trailing_zeros();
            pending &= pending - 1;
            crate::msi::dispatch((i as u32 * 64 + b) as u8);
        }
    }
}

/// Halts this core until the next interrupt unless `done()` holds once the core counts as
/// waiting. Interrupts are off before and after. `true`: it halted.
pub fn halt_unless(done: &mut impl FnMut() -> bool) -> bool {
    let me = &IN_WAIT[crate::percpu::id() % 64];
    me.store(true, Ordering::Relaxed);
    // counted as idle: the device's handler, which runs on the core the interrupt is bound to,
    // wakes idle cores (`apic::wake_waiters`); an interrupt or wake-up that arrives after the
    // look below is pending and ends the halt at once
    crate::apic::set_idle(true);
    let halt = !done();
    if halt {
        // SAFETY: `sti; hlt` lets exactly the interrupts through that the trap handler admits
        // for a waiting core (see the module text); `cli` restores what the kernel path expects.
        unsafe { core::arch::asm!("sti; hlt; cli") };
    }
    crate::apic::set_idle(false);
    me.store(false, Ordering::Relaxed);
    halt
}

/// How a line's interrupt reaches the processor.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    MsiX,
    Msi,
}

impl Kind {
    /// Text for reports.
    pub fn name(self) -> &'static str {
        match self {
            Kind::MsiX => "MSI-X",
            Kind::Msi => "MSI",
        }
    }
}

/// A line's numbers for reports.
pub struct Stats {
    /// Interrupts taken.
    pub count: u64,
    /// Completions found after a wake-up without an interrupt.
    pub missed: u64,
    /// Waits halt the core (the interrupt proved itself and is not given up).
    pub halting: bool,
}

/// A device's interrupt that proves itself: a driver waits with [`halt`] only while the
/// interrupt keeps arriving, and falls back to reading in a loop when it does not.
pub struct Line {
    /// Interrupts taken.
    pub count: AtomicU64,
    /// Completions found after a wake-up without an interrupt of this line.
    pub missed: AtomicU64,
    /// Doubt in the line: grows with every such completion, shrinks with every announced one.
    doubt: AtomicU64,
    /// Set once the vector is programmed.
    pub ready: AtomicBool,
}

/// Doubt at which the line is given up: 16 unannounced completions in a row, or more than one
/// in three over a longer time (the interrupt is bound to one core; while that core works in the
/// kernel with interrupts off, a waiter elsewhere only wakes at its next timer tick).
const DOUBT_MAX: u64 = 32;
/// Doubt an unannounced completion adds; an announced one takes 1 away.
const DOUBT_STEP: u64 = 2;
/// Interrupts that must have arrived before a wait relies on them.
const PROVEN: u64 = 4;
/// How long a wait spins before it halts (a fast device answers within this).
const SPIN_NS: u64 = 30_000;

impl Line {
    /// A line without an interrupt yet.
    pub const fn new() -> Line {
        Line { count: AtomicU64::new(0), missed: AtomicU64::new(0), doubt: AtomicU64::new(0), ready: AtomicBool::new(false) }
    }

    /// Whether waits may halt.
    pub fn usable(&self) -> bool {
        self.ready.load(Ordering::Relaxed)
            && self.count.load(Ordering::Relaxed) >= PROVEN
            && self.doubt.load(Ordering::Relaxed) < DOUBT_MAX
    }

    /// Numbers for reports.
    pub fn stats(&self) -> Stats {
        Stats { count: self.count.load(Ordering::Relaxed), missed: self.missed.load(Ordering::Relaxed), halting: self.usable() }
    }

    /// The device's handler: counts and wakes the cores that wait.
    pub fn fired(&self) {
        self.count.fetch_add(1, Ordering::Relaxed);
        crate::apic::wake_waiters();
    }

    /// Points the device's interrupt (MSI-X entry 0; MSI when the device has no MSI-X or its
    /// table cannot be used) at this core with `handler` (which calls [`Line::fired`]) and marks
    /// it safe during waits.
    pub fn bind(&self, d: &crate::pci::PciDev, handler: fn(u8)) -> Result<(u8, Kind), &'static str> {
        let vector = crate::msi::alloc(handler).ok_or("no free interrupt vector")?;
        let apic = crate::apic::id();
        let msix = crate::msi::has_msix(d)
            && crate::msi::program_msix(d, &[crate::msi::MsixEntry { index: 0, vector }], apic).is_ok();
        let kind = if msix {
            Kind::MsiX
        } else if let Err(e) = crate::msi::program_msi(d, vector, apic) {
            crate::msi::free(vector);
            return Err(e);
        } else {
            Kind::Msi
        };
        mark_safe(vector);
        self.ready.store(true, Ordering::Relaxed);
        Ok((vector, kind))
    }

    /// Waits until `done()` or `deadline_ms` (uptime): spins briefly, then halts between looks
    /// while the line is usable. `false`: the deadline passed.
    pub fn wait(&self, deadline_ms: u64, mut done: impl FnMut() -> bool) -> bool {
        let start = crate::arch::uptime_ns();
        // the last look followed a halt that no interrupt of this line ended
        let (mut unannounced, mut announced) = (false, false);
        loop {
            if done() {
                match (unannounced, announced) {
                    (true, _) => {
                        self.missed.fetch_add(1, Ordering::Relaxed);
                        self.doubt.fetch_add(DOUBT_STEP, Ordering::Relaxed);
                    }
                    (false, true) => {
                        let less = |d: u64| Some(d.saturating_sub(1));
                        let _ = self.doubt.fetch_update(Ordering::Relaxed, Ordering::Relaxed, less);
                    }
                    _ => {}
                }
                return true;
            }
            if crate::arch::uptime_ms() > deadline_ms {
                return false;
            }
            if self.usable() && crate::arch::uptime_ns().saturating_sub(start) > SPIN_NS {
                let seen = self.count.load(Ordering::Relaxed);
                let halted = halt_unless(&mut done);
                let fired = self.count.load(Ordering::Relaxed) != seen;
                (unannounced, announced) = (halted && !fired, halted && fired);
            } else {
                crate::arch::pause();
            }
        }
    }
}
