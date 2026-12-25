//! Hardware watchdog: the TCO timer of the Intel chipset. Once armed it restarts the computer unless the
//! kernel reloads it in time; core 0 reloads it from its timer interrupt about once a second, and while a
//! system call works on a disk there without one, or on another core and core 0 waits for it ([`works`], [`waits`]). A kernel
//! that hangs with interrupts off, deadlocks core 0 or stops after a fault gives the machine back
//! instead of staying down until someone presses the power button.
//!
//! Supported (Intel datasheets, TCO registers as in Linux `iTCO_wdt`):
//! - ICH6 … ICH10 (TCO v2, also QEMU q35): TCO base = ACPI base + 0x60, NO_REBOOT in GCS (RCBA + 0x3410, bit 5)
//! - PCH from Cannon Lake on, Core Ultra included (TCO v6): TCO base in the SMBus function (0x50/0x54),
//!   NO_REBOOT is bit 0 of TCO1_CNT
//!
//! The timer counts 0.6-s ticks; after the first run-out it reloads itself and restarts the machine on
//! the second, so the restart comes between [`TIMEOUT_S`] and twice that after the last reload. Every
//! orderly power-off or restart halts it first (`power.rs`).

use crate::msg;
use crate::pci::PciDev;
use core::sync::atomic::{AtomicU16, AtomicU64, AtomicU8, Ordering};

/// Seconds without a reload until the first run-out.
pub const TIMEOUT_S: u64 = 60;

const RLD: u16 = 0x00;
const STS1: u16 = 0x04;
const STS2: u16 = 0x06;
const CNT1: u16 = 0x08;
const TMR2: u16 = 0x12;
const HALT: u16 = 0x0800;
const TIMEOUT_STS: u16 = 0x0008;
const SECOND_TO_STS: u16 = 0x0002;
const BOOT_STS: u16 = 0x0004;
const GCS_NO_REBOOT: u32 = 0x20;

/// I/O base of the armed timer (0 = none).
static BASE: AtomicU16 = AtomicU16::new(0);
static VERSION: AtomicU8 = AtomicU8::new(0);
/// v2: address of GCS.
static GCS: AtomicU64 = AtomicU64::new(0);

/// SMBus functions of the PCHs with TCO v6 (Cannon Lake … Panther Lake, as in Linux `i2c-i801`).
const V6_SMBUS: &[u16] = &[
    0xa323, 0x9da3, 0x02a3, 0x06a3, 0xa3a3, 0x34a3, 0x38a3, 0xa0a3, 0x43a3, 0x4da3, 0x4b23, 0x7aa3, 0x51a3, 0x54a3, 0x7a23, 0x7e22, 0x7f23, 0xae22, 0x7722, 0xa822, 0x5796, 0xe322,
    0xe422,
];

/// LPC bridges of ICH6 … ICH10 (TCO v2).
fn v2_lpc(id: u16) -> bool {
    matches!(id, 0x2640..=0x2642 | 0x27b8 | 0x27b9 | 0x27bc | 0x27bd | 0x2810..=0x2815 | 0x2912..=0x2919 | 0x3a14 | 0x3a16 | 0x3a18 | 0x3a1a)
}

// SAFETY: (contract) `port` is a TCO register of the armed chipset timer.
unsafe fn outw(port: u16, v: u16) {
    core::arch::asm!("out dx, ax", in("dx") port, in("ax") v, options(nomem, nostack, preserves_flags));
}
// SAFETY: (contract) as for `outw`.
unsafe fn inw(port: u16) -> u16 {
    let v: u16;
    core::arch::asm!("in ax, dx", in("dx") port, out("ax") v, options(nomem, nostack, preserves_flags));
    v
}

/// Sets or clears NO_REBOOT; `false` if the bit did not take the value (strapped or locked).
// SAFETY: (contract) `base`/`gcs` name the TCO block and GCS register found by `init`.
unsafe fn no_reboot(ver: u8, base: u16, gcs: u64, on: bool) -> bool {
    if ver >= 6 {
        let v = inw(base + CNT1);
        outw(base + CNT1, if on { v | 1 } else { v & !1 });
        return (inw(base + CNT1) & 1 != 0) == on;
    }
    // SAFETY (caller): GCS lies in the chipset's register block, identity-mapped below 4 GiB.
    let p = gcs as *mut u32;
    let v = p.read_volatile();
    p.write_volatile(if on { v | GCS_NO_REBOOT } else { v & !GCS_NO_REBOOT });
    (p.read_volatile() & GCS_NO_REBOOT != 0) == on
}

/// Finds the TCO timer among the PCI functions and arms it.
pub fn init(devs: &[PciDev]) {
    let found = devs.iter().filter(|d| d.vendor == 0x8086 && d.bus == 0 && d.dev == 0x1f).find_map(|d| {
        if d.func == 0 && d.class == 6 && d.subclass == 1 && v2_lpc(d.device) {
            let pm = d.r32(0x40) & 0xff80;
            let rcba = d.r32(0xf0);
            (d.r8(0x44) & 0x80 != 0 && pm != 0 && rcba & 1 != 0).then(|| (2u8, pm as u16 + 0x60, (rcba & !0x3fff) as u64 + 0x3410))
        } else if d.class == 0x0c && d.subclass == 5 && V6_SMBUS.contains(&d.device) {
            let tco = d.r32(0x50) & 0xffe0;
            (d.r32(0x54) & 0x100 != 0 && tco != 0).then_some((6u8, tco as u16, 0))
        } else {
            None
        }
    });
    let Some((ver, base, gcs)) = found else {
        crate::kprintln!("{}", msg::WATCHDOG_NONE);
        return;
    };
    // SAFETY: the ports and GCS belong to the chipset's TCO block found above; nothing else uses them.
    unsafe {
        let last = inw(base + STS2) & SECOND_TO_STS != 0;
        outw(base + STS1, TIMEOUT_STS);
        outw(base + STS2, SECOND_TO_STS | if ver == 2 { BOOT_STS } else { 0 });
        if last {
            crate::kprintln!("{}", msg::WATCHDOG_LAST);
        }
        if !no_reboot(ver, base, gcs, false) {
            crate::kprintln!("{}", msg::WATCHDOG_LOCKED);
            return;
        }
        let ticks = (secs() * 10 / 6).clamp(4, 0x3ff) as u16;
        outw(base + TMR2, (inw(base + TMR2) & 0xfc00) | ticks);
        outw(base + RLD, 1);
        outw(base + CNT1, inw(base + CNT1) & !HALT);
        if inw(base + TMR2) & 0x3ff != ticks || inw(base + CNT1) & HALT != 0 {
            no_reboot(ver, base, gcs, true);
            crate::kprintln!("{}", msg::WATCHDOG_REFUSED);
            return;
        }
    }
    GCS.store(gcs, Ordering::Relaxed);
    VERSION.store(ver, Ordering::Relaxed);
    BASE.store(base, Ordering::Relaxed);
    crate::kprintln!("{} (TCO v{ver}, {base:#x}): {}s", msg::WATCHDOG_ARMED, secs());
}

/// The time-out in use: [`TIMEOUT_S`], shorter in emulator tests (`ULTAR_WDT_S` at build time).
fn secs() -> u64 {
    option_env!("ULTAR_WDT_S").and_then(|s| s.parse().ok()).unwrap_or(TIMEOUT_S)
}

/// Reloads the timer (core 0, timer interrupt, once a second). A trial start that was not
/// confirmed in time (`bootslot::probe_expired`, OFFEN-PLAN 7.5) is not reloaded any more: the
/// TCO restarts the machine and the loader spends the attempt. Without a TCO the kernel restarts
/// itself from here (it then cannot catch a kernel that hangs with interrupts off).
pub fn kick() {
    let base = BASE.load(Ordering::Relaxed);
    if crate::bootslot::probe_expired() {
        if base == 0 {
            crate::power::neustart();
        }
        return;
    }
    if base != 0 {
        // SAFETY: the reload register of the armed timer; writing it has no other effect.
        unsafe { outw(base + RLD, 1) };
    }
}

/// A disk finished a request: the kernel works. A system call keeps the interrupts of its core off, and one that
/// stores a large file on a slow disk takes minutes; on core 0 the timer interrupt that reloads the watchdog waited
/// all that time, and the watchdog restarted the machine in the middle of the file (until 25.12.2026). This hides
/// no kernel that hangs: a disk that does not answer fails its requests after seconds.
pub fn works() {
    let me = crate::percpu::id() % DONE.len();
    DONE[me].store(crate::arch::uptime_ms(), Ordering::Relaxed);
    alive(me);
}

/// When a disk finished a request last for each core (ms since the start), or for the one it waits for ([`waits`]).
static DONE: [AtomicU64; crate::arch::MAXCPU] = [const { AtomicU64::new(0) }; crate::arch::MAXCPU];
/// A request that works on is over before this.
const REQUEST_MS: u64 = 30_000;

/// This core stands still, its interrupts off, until core `other` gives something back (an address space, the file
/// systems) that it has for the whole of such a system call. It is as alive as that one, which may wait for a third:
/// until 25.12.2026 a program that stored a large file in one thread and went on in another one restarted the
/// machine, when the other one was on core 0. Whoever waits for a core that hangs hangs too, whatever the disks do for
/// the rest of the system.
pub fn waits(other: usize) {
    let me = crate::percpu::id() % DONE.len();
    let done = DONE[other % DONE.len()].load(Ordering::Relaxed);
    if done > DONE[me].load(Ordering::Relaxed) {
        DONE[me].store(done, Ordering::Relaxed);
    }
    alive(me);
}

/// Core 0 reloads the timer about once a second while its last sign of life is fresh.
fn alive(me: usize) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if me != 0 {
        return;
    }
    let now = crate::arch::uptime_ms();
    if now >= NEXT.load(Ordering::Relaxed) && now.saturating_sub(DONE[me].load(Ordering::Relaxed)) < REQUEST_MS {
        NEXT.store(now + 1000, Ordering::Relaxed);
        kick();
    }
}

/// Whether the timer is armed (`/proc/ultar/…`, self test).
pub fn armed() -> bool {
    BASE.load(Ordering::Relaxed) != 0
}

/// Halts the timer before an orderly power-off or restart (no lock: also from the timer interrupt).
pub fn stop() {
    let base = BASE.swap(0, Ordering::Relaxed);
    if base == 0 {
        return;
    }
    // SAFETY: the registers of the timer armed in `init`.
    unsafe {
        outw(base + CNT1, inw(base + CNT1) | HALT);
        no_reboot(VERSION.load(Ordering::Relaxed), base, GCS.load(Ordering::Relaxed), true);
    }
}
