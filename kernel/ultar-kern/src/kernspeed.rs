//! How fast each core runs at its start (boot log): a core with its caches off or a slow memory
//! type shows at once.

use core::sync::atomic::{AtomicU64, Ordering};

/// Speed of each core at its start: (million loop steps/s, MB/s reading a 64-KiB table) packed as
/// `steps << 32 | mbps` – a core with its caches off or a slow memory type shows at once.
static SPEED: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
static PROBE: [u64; 8192] = [1; 8192];

fn speed() -> u64 {
    use crate::arch;
    let t = arch::uptime_ns();
    let mut x = 0u64;
    for i in 0..2_000_000u64 {
        x = core::hint::black_box(x.wrapping_add(i));
    }
    let steps = 2_000_000u64 * 1000 / (arch::uptime_ns() - t).max(1);
    let t = arch::uptime_ns();
    let mut s = 0u64;
    for _ in 0..16 {
        for v in core::hint::black_box(&PROBE).iter() {
            s = s.wrapping_add(*v);
        }
    }
    core::hint::black_box(s);
    let mbps = (16 * 65536u64) * 1000 / (arch::uptime_ns() - t).max(1);
    steps << 32 | mbps
}

/// The speeds of all cores as text (`/proc/ultar/kerne`-like line in the boot log).
pub fn text(online: usize) -> alloc::string::String {
    let mut s = alloc::string::String::new();
    for (i, v) in SPEED.iter().enumerate().take(online) {
        let v = v.load(Ordering::Relaxed);
        s.push_str(&alloc::format!(" {i}:{}/{}", v >> 32, v & 0xffff_ffff));
    }
    s
}

/// Interrupts taken per vector (system calls excluded), for the boot log and `/proc/ultar/gruppen`.
static VECTORS: [AtomicU64; 256] = [const { AtomicU64::new(0) }; 256];

/// Counts one interrupt of `vector`.
pub fn count(vector: u64) {
    if let Some(c) = VECTORS.get(vector as usize) {
        c.fetch_add(1, Ordering::Relaxed);
    }
}

/// The busiest interrupt vectors as `vector:count` (system calls not counted).
pub fn busiest() -> alloc::string::String {
    let mut v: alloc::vec::Vec<(usize, u64)> = VECTORS.iter().enumerate().map(|(i, c)| (i, c.load(Ordering::Relaxed))).filter(|x| x.1 > 0).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    let mut s = alloc::string::String::new();
    for (i, n) in v.iter().take(8) {
        s.push_str(&alloc::format!(" {i:#x}:{n}"));
    }
    s
}

/// Measures this core (index `idx`).
pub fn measure(idx: usize) {
    SPEED[idx % SPEED.len()].store(speed(), Ordering::Relaxed);
}
