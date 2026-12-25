//! Lokaler APIC (Zeitgeber, Interrupt-Quittung) und Start weiterer Kerne (SMP); die Prozessorkerne laut
//! ACPI-MADT liefert `acpi.rs`.

use crate::arch;
use crate::paging::{rdmsr, wrmsr};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

mod start;
use start::write_start_code;

pub const HZ: u64 = 100;
static BASE: AtomicU64 = AtomicU64::new(0);
static X2: AtomicBool = AtomicBool::new(false);
static TICKS: AtomicU64 = AtomicU64::new(0);
pub static ONLINE: AtomicU32 = AtomicU32::new(1);
static NEXT_CPU: AtomicU32 = AtomicU32::new(1);
static TIMER_COUNT: AtomicU32 = AtomicU32::new(100_000);
static CPUS: spin::Mutex<alloc::vec::Vec<u32>> = spin::Mutex::new(alloc::vec::Vec::new());

/// Register `reg` (xAPIC offset, 16-aligned, below 0x400) of this core's local APIC. Only after
/// `init`: it decides the mode (`X2`) and maps the register page (`BASE`).
fn rd(reg: u32) -> u32 {
    // SAFETY: x2APIC (IA32_APIC_BASE.EXTD, read in `init`): MSR 0x800 + reg/16 is that register;
    // xAPIC: `BASE` is the 4-KiB register page, identity-mapped uncached in `init`, `reg` inside it.
    unsafe {
        if X2.load(Ordering::Relaxed) {
            rdmsr(0x800 + (reg >> 4)) as u32
        } else {
            core::ptr::read_volatile((BASE.load(Ordering::Relaxed) + reg as u64) as *const u32)
        }
    }
}
fn wr(reg: u32, v: u32) {
    // SAFETY: as for `rd`; the callers write only documented APIC registers (TPR, SVR, LVT, ICR, EOI).
    unsafe {
        if X2.load(Ordering::Relaxed) {
            wrmsr(0x800 + (reg >> 4), v as u64)
        } else {
            core::ptr::write_volatile((BASE.load(Ordering::Relaxed) + reg as u64) as *mut u32, v)
        }
    }
}

pub fn id() -> u32 {
    if X2.load(Ordering::Relaxed) {
        rd(0x20)
    } else {
        rd(0x20) >> 24
    }
}

pub fn eoi() {
    wr(0xB0, 0);
}

/// Whether the local APIC holds `vector` in service (ISR bit set): a delivered interrupt, not an
/// `int` instruction of a program (which never sets it).
pub fn in_service(vector: u8) -> bool {
    rd(0x100 + 0x10 * (vector as u32 / 32)) & (1 << (vector % 32)) != 0
}

/// Whether an interrupt with `vector` waits in the local APIC until this core takes interrupts again (IRR bit set).
pub fn requested(vector: u8) -> bool {
    rd(0x200 + 0x10 * (vector as u32 / 32)) & (1 << (vector % 32)) != 0
}

/// Timer interrupts on all cores, fast or slow: a thread waiting for the GPU looks again after each.
static EPOCH: AtomicU64 = AtomicU64::new(0);
/// Cores whose timer runs fast (one bit per core).
static FAST: AtomicU64 = AtomicU64::new(0);
/// The fast timer: `FAST_DIV` interrupts per normal tick (100 Hz × 40 = every 250 µs).
const FAST_DIV: u64 = 40;
/// Fast interrupts of core 0 since its last counted tick.
static FAST_SUB: AtomicU64 = AtomicU64::new(0);

/// Cores sleeping in `idle` or in a kernel wait (one bit per core): only for the time counts of
/// [`tick`] (`/proc/stat`); who is woken is decided elsewhere (`proc::nap`, `irqwait`).
static IDLE: AtomicU64 = AtomicU64::new(0);

/// This core sleeps (`true`) or works again (time counts, see [`IDLE`]).
pub fn set_idle(on: bool) {
    let bit = 1u64 << (crate::percpu::id() % 64);
    if on {
        IDLE.fetch_or(bit, Ordering::Relaxed);
    } else {
        IDLE.fetch_and(!bit, Ordering::Relaxed);
    }
}

/// Something that threads blocked in the scheduler wait for happened (the GPU finished a job,
/// input arrived, a group was thawed): their waits end at the next look, and **one** core that
/// sleeps in the scheduler is woken to look now (`proc::nap::device`). That core's wake pass moves
/// every thread whose wait ended; a further ready thread of another address space gets a core of
/// its own from there (`nap::picked`). A core that waits for a disk inside the kernel
/// (`irqwait::halt_unless`) is not woken – it waits for its device, which wakes it
/// (`irqwait::Line::fired`).
///
/// Before (to 05.12.) this sent the wake-up to *all* other cores as soon as any one slept, and
/// every disk interrupt came through here: 12–16 thousand wake-ups a second on an idle machine
/// with 16 cores (`OFFEN-PLAN.md` 3.11).
pub fn wake_waiters() {
    // (a locked add, a full barrier on x86; the waiters' conditions written before are visible
    // to the core that is woken – see `nap::device` for the wake-up itself)
    EPOCH.fetch_add(1, Ordering::SeqCst);
    without_interrupts(crate::proc::nap::device);
}

/// Wake-ups (vector [`crate::trap::VEC_WAKE`]) sent to single cores since the start
/// (`/proc/ultar/zeitplan`, `weck_ipi`).
static WAKE_IPIS: AtomicU64 = AtomicU64::new(0);

/// Sends the wake-up to the core with local APIC number `apic` and counts it. Interrupts must be
/// off: in xAPIC mode the wake-up is two register writes that another one must not split.
pub fn send_wake(apic: u32) {
    WAKE_IPIS.fetch_add(1, Ordering::Relaxed);
    icr(apic, crate::trap::VEC_WAKE as u32 | 1 << 14);
}

/// Wake-ups sent since the start ([`send_wake`]).
pub fn wake_ipis() -> u64 {
    WAKE_IPIS.load(Ordering::Relaxed)
}

/// Runs `f` with interrupts off and restores the interrupt flag afterwards.
pub fn without_interrupts<R>(f: impl FnOnce() -> R) -> R {
    let flags: u64;
    // SAFETY: saves the flags and masks interrupts on this core; no memory is touched.
    unsafe { core::arch::asm!("pushfq", "pop {}", "cli", out(reg) flags) };
    let r = f();
    if flags & (1 << 9) != 0 {
        // SAFETY: interrupts were on before; turning them on again is what the caller had.
        unsafe { core::arch::asm!("sti") };
    }
    r
}

/// TLB shootdown: the generation asked for, and the one each core has flushed.
static TLB_GEN: AtomicU64 = AtomicU64::new(0);
static TLB_SEEN: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
/// Which cores run user code right now. A core in the kernel – system calls run with interrupts
/// off, so it cannot answer the flush interrupt – is not waited for: it drops its translations
/// itself before it returns to user code ([`to_user`]). Before, two cores flushing at once each
/// waited [`TLB_WAIT`] for the other, on 16 cores so often that services took minutes to start.
static IN_USER: [core::sync::atomic::AtomicBool; 64] = [const { core::sync::atomic::AtomicBool::new(false) }; 64];

/// Entry into the kernel from user code (every trap and system call).
pub fn enter_kernel() {
    IN_USER[crate::percpu::id() % 64].store(false, Ordering::SeqCst);
}

/// Right before the return to user code: from now on this core is waited for, and a flush asked
/// for while it was in the kernel is done now.
pub fn to_user() {
    let me = crate::percpu::id() % 64;
    IN_USER[me].store(true, Ordering::SeqCst);
    let gen = TLB_GEN.load(Ordering::SeqCst);
    if TLB_SEEN[me].load(Ordering::Acquire) < gen {
        crate::paging::flush_all();
        TLB_SEEN[me].fetch_max(gen, Ordering::Release);
    }
}
/// Most rounds a core waits for another core's flush (a few milliseconds): a core that cannot
/// take interrupts now does not stop this one for ever.
const TLB_WAIT: u32 = 200_000;
/// Waits that ran out ([`TLB_WAIT`]) and flush interrupts taken (`/proc/ultar/gruppen`).
static TLB_TIMEOUTS: AtomicU64 = AtomicU64::new(0);
static TLB_TAKEN: AtomicU64 = AtomicU64::new(0);

/// (waits for another core's flush that ran out, flush interrupts taken) since the start.
pub fn tlb_stats() -> (u64, u64) {
    (TLB_TIMEOUTS.load(Ordering::Relaxed), TLB_TAKEN.load(Ordering::Relaxed))
}

/// The flush generation and what each online core has seen of it (`/proc/ultar/gruppen`).
pub fn tlb_text() -> alloc::string::String {
    let mut s = alloc::format!("{}", TLB_GEN.load(Ordering::Relaxed));
    for c in TLB_SEEN.iter().take((ONLINE.load(Ordering::Relaxed) as usize).min(64)) {
        s.push_str(&alloc::format!(" {}", c.load(Ordering::Relaxed)));
    }
    s
}

/// Rights to user pages were taken away (`mprotect`, `munmap`): every other core drops its cached
/// translations and this core waits until each one did (bounded, [`TLB_WAIT`]). Before, a thread
/// on another core could go on writing or running a page for as long as its TLB held it.
/// `false`: a wait ran out – some core may still hold old translations.
pub fn flush_tlb_others() -> bool {
    let (online, before) = (ONLINE.load(Ordering::Relaxed) as usize, TLB_TIMEOUTS.load(Ordering::Relaxed));
    if online <= 1 {
        return true;
    }
    let gen = TLB_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    icr(0, crate::trap::VEC_TLB as u32 | 1 << 14 | 0b11 << 18);
    for core in (0..online.min(64)).filter(|&c| c != crate::percpu::id()) {
        let mut rounds = 0;
        while TLB_SEEN[core].load(Ordering::Acquire) < gen && IN_USER[core].load(Ordering::SeqCst) && rounds < TLB_WAIT {
            arch::pause();
            rounds += 1;
        }
        if rounds >= TLB_WAIT {
            TLB_TIMEOUTS.fetch_add(1, Ordering::Relaxed);
        }
    }
    TLB_TIMEOUTS.load(Ordering::Relaxed) == before
}

/// Drops this core's cached translations and asks every other core to do the same, without
/// waiting; the generation to compare with [`tlb_flushed_since`] (a page table may be freed once
/// every core flushed after it went away).
pub fn ask_tlb_flush() -> u64 {
    let gen = TLB_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    crate::paging::flush_all();
    TLB_SEEN[crate::percpu::id() % 64].fetch_max(gen, Ordering::Release);
    if ONLINE.load(Ordering::Relaxed) > 1 {
        icr(0, crate::trap::VEC_TLB as u32 | 1 << 14 | 0b11 << 18);
    }
    gen
}

/// Whether every online core flushed its translations at generation `gen` or later.
pub fn tlb_flushed_since(gen: u64) -> bool {
    (0..(ONLINE.load(Ordering::Relaxed) as usize).min(64)).all(|c| TLB_SEEN[c].load(Ordering::Acquire) >= gen)
}

/// The interrupt of [`flush_tlb_others`] on this core.
pub fn on_flush_tlb() {
    TLB_TAKEN.fetch_add(1, Ordering::Relaxed);
    let gen = TLB_GEN.load(Ordering::SeqCst);
    crate::paging::flush_all();
    TLB_SEEN[crate::percpu::id() % 64].fetch_max(gen, Ordering::Release);
}

/// Number of timer interrupts so far on any core (see [`fast_timer`]).
pub fn epoch() -> u64 {
    EPOCH.load(Ordering::Relaxed)
}

/// This core's timer every 250 µs (`on`) or at [`HZ`] again. An idle core uses it while threads
/// wait for the GPU: it sleeps in `hlt` and looks again soon, instead of polling with full power
/// (that took power from the GPU) or sleeping a whole tick (that made each wait 10 ms long).
pub fn fast_timer(on: bool) {
    let bit = 1u64 << (crate::percpu::id() % 64);
    let was = FAST.load(Ordering::Relaxed) & bit != 0;
    if was == on {
        return;
    }
    let count = TIMER_COUNT.load(Ordering::Relaxed);
    if on {
        FAST.fetch_or(bit, Ordering::Relaxed);
        wr(0x380, (count as u64 / FAST_DIV).max(1) as u32);
    } else {
        FAST.fetch_and(!bit, Ordering::Relaxed);
        wr(0x380, count);
    }
}

/// Time of each core in timer steps of the fast rate ([`FAST_DIV`] per normal tick): idle (it sat in
/// `hlt` when its timer came) and busy – `/proc/stat`'s `cpu` lines.
static CORE_TIME: [[AtomicU64; 2]; crate::arch::MAXCPU] = [const { [const { AtomicU64::new(0) }; 2] }; crate::arch::MAXCPU];

/// Busy and idle time of core `core` in ticks of [`HZ`].
pub fn core_times(core: usize) -> (u64, u64) {
    let of = |busy: usize| CORE_TIME.get(core).map_or(0, |t| t[busy].load(Ordering::Relaxed) / FAST_DIV);
    (of(1), of(0))
}

/// Busy and idle time of all cores in ticks of [`HZ`] (`/proc/stat`): the sum of [`core_times`].
pub fn cpu_times() -> (u64, u64) {
    (0..CORE_TIME.len()).map(core_times).fold((0, 0), |all, core| (all.0 + core.0, all.1 + core.1))
}

pub fn tick() {
    EPOCH.fetch_add(1, Ordering::Relaxed);
    crate::takt::tick();
    let bit = 1u64 << (crate::percpu::id() % 64);
    let fast = FAST.load(Ordering::Relaxed) & bit != 0;
    // a fast step is 1/FAST_DIV of a normal tick
    let weight = if fast { 1 } else { FAST_DIV };
    let busy = IDLE.load(Ordering::Relaxed) & bit == 0;
    CORE_TIME[crate::percpu::id() % CORE_TIME.len()][usize::from(busy)].fetch_add(weight, Ordering::Relaxed);
    if crate::percpu::id() == 0 && crate::input::hot() { // core 0 reads the input devices: fast while in use
        fast_timer(true);
    } else if fast && !crate::svcdev::dri::waiting() && !crate::svcdev::accel::waiting() && !crate::drivers::gen_xhci::dl3::pictures_move() {
        fast_timer(false);
    }
    // core 0 counts ticks of the normal rate also while its timer runs fast
    if crate::percpu::id() == 0 && (!fast || FAST_SUB.fetch_add(1, Ordering::Relaxed) % FAST_DIV == FAST_DIV - 1) {
        if TICKS.fetch_add(1, Ordering::Relaxed).is_multiple_of(HZ) {
            crate::wachhund::kick();
        }
        let deadline = DEADLINE_MS.load(Ordering::Relaxed);
        if deadline != 0 && crate::arch::uptime_ms() > deadline {
            crate::ferntest::ende();
        }
    }
    crate::ferntest::uhr();
    // the picture of a virtio-gpu reaches the host only when the driver sends it
    crate::drivers::virtio_gpu::tick();
}

/// Uptime in ms after which the timer interrupt restarts the computer (0 = off).
static DEADLINE_MS: AtomicU64 = AtomicU64::new(0);

/// Arms the restart deadline: used by the remote hardware test so that a hanging kernel
/// gives the machine back instead of staying down until someone presses the power button.
#[cfg(any(feature = "remote-test", feature = "ferntest"))]
pub fn arm_deadline(ms_from_now: u64) {
    DEADLINE_MS.store(crate::arch::uptime_ms() + ms_from_now, Ordering::Relaxed);
}

pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

fn enable_local() {
    wr(0x80, 0); // Priorität
    wr(0xF0, 0x100 | 0xFF); // an, Störvektor 0xFF
}

/// APIC einschalten und Zeitgeber mit `HZ` starten (Vektor 32). Danach laufen Unterbrechungen.
///
/// # Safety
/// Once, on the boot core, after the IDT and `trap::init` (vector 32 must have its gate before the
/// `sti` at the end) and after `paging::init` (the register page is mapped into the kernel table).
// SAFETY: (contract) see `# Safety`; IA32_APIC_BASE (0x1B) exists on every x86_64 processor.
pub unsafe fn init() {
    let b = rdmsr(0x1B);
    X2.store(b & (1 << 10) != 0, Ordering::Relaxed);
    let base = b & 0xf_ffff_f000;
    BASE.store(base, Ordering::Relaxed);
    if !X2.load(Ordering::Relaxed) {
        crate::paging::map_identity(base, base + 0x1000, true);
        wrmsr(0x1B, b | (1 << 11));
    }
    enable_local();
    // Zeitgeber am TSC eichen (10 ms, Teiler 16)
    wr(0x3E0, 0x3);
    wr(0x320, 1 << 16);
    wr(0x380, u32::MAX);
    arch::sleep_us(10_000);
    let per_10ms = u32::MAX - rd(0x390);
    let count = (per_10ms as u64 * 100 / HZ).max(1000) as u32;
    wr(0x320, 32 | (1 << 17));
    wr(0x380, count);
    TIMER_COUNT.store(count, Ordering::Relaxed);
    arch::sti();
    crate::kprintln!("[apic] {} · Zeitgeber {} Hz{}", if X2.load(Ordering::Relaxed) { "x2APIC" } else { "xAPIC" }, HZ, "");
}

// ------------------------------------------------------------------ SMP

/// Stack of each core: its scheduler loop runs on it, with everything the loop does for a
/// process (ending a group: closing its files, freeing its address space; delivering signals) and
/// the interrupts that arrive meanwhile, each with a saved frame of more than 1 KiB. The 32 KiB it
/// had were not enough: the stack ran into the page in front of it (free pages and blocks damaged
/// at the end of a page, on machines with many cores when a session's processes were ended).
const SCHED_STACK: usize = 256 * 1024;
/// Depth (from the top) beyond which [`sched_stack_deep`] reports a stack: the size it had before.
const SCHED_DEEP: usize = 32 * 1024;
/// Lowest address of each core's stack (0 = unused slot).
static SCHED_STACKS: [AtomicU64; arch::MAXCPU] = [const { AtomicU64::new(0) }; arch::MAXCPU];

/// A scheduler stack with a guard page below it, for ever; its upper end. `None`: no memory for it.
pub fn sched_stack() -> Option<u64> {
    let stack = crate::kstack::KStack::new(SCHED_STACK)?.leak();
    if let Some(slot) = SCHED_STACKS.iter().find(|s| s.load(Ordering::Relaxed) == 0) {
        slot.store(stack.as_ptr() as u64, Ordering::Relaxed);
    }
    Some((stack.as_ptr() as u64 + stack.len() as u64) & !15)
}

/// Whether the scheduler stack this core runs on got deeper than the old size since the last call (its
/// mark is cleared); then, whether it ran over its whole size. Every core asks for its own alone: what
/// stands at the mark of another one may be in use there right now (until 25.12.2026 the first core
/// cleared all of them, and one that was deep in its stack at that moment went on with zeroes).
pub fn sched_stack_deep() -> Option<bool> {
    let here = arch::stack_pointer();
    let deep = |base: u64| base + (SCHED_STACK - SCHED_DEEP) as u64;
    let mine = |base: &u64| *base != 0 && (deep(*base)..*base + SCHED_STACK as u64).contains(&here);
    let base = SCHED_STACKS.iter().map(|s| s.load(Ordering::Relaxed)).find(mine)?;
    // SAFETY: the stack was leaked in `sched_stack` and lives for ever; the mark and the lowest bytes
    // lie inside it, below `here`: this core does not use them now, and nobody else does.
    unsafe {
        let mark = core::slice::from_raw_parts_mut((deep(base) - 256) as *mut u8, 256);
        if mark.iter().all(|b| *b == 0) {
            return None;
        }
        mark.fill(0);
        Some(core::slice::from_raw_parts(base as *const u8, 64).iter().any(|b| *b != 0))
    }
}

extern "sysv64" fn ap_main() -> ! {
    let idx = NEXT_CPU.fetch_add(1, Ordering::SeqCst) as usize;
    if idx >= arch::MAXCPU {
        ONLINE.fetch_add(1, Ordering::SeqCst);
        arch::halt_forever();
    }
    // auf die eigentliche Kern-Seitentabelle wechseln
    arch::kernel_cr3();
    // SAFETY: this core's own start, once, interrupts off (the start code left IF clear), `idx` a slot
    // no other core has (`NEXT_CPU`); order as on the boot core: per-core data, GDT, TSS, IDT, MSRs.
    unsafe {
        crate::percpu::init(idx);
        arch::load_gdt_ap(idx);
        arch::load_tss(idx);
        // KPTI: PCID und TSS.RSP0 auf den Eintrittsstapel dieses Kerns (CR3 noch mit Kennung 0)
        crate::kpti::kern_an(idx);
        arch::load_idt_ap();
        crate::trap::init_msrs();
        // Schutzbits und Speichertypen wie auf dem ersten Kern
        arch::haerten();
        arch::pat_setzen();
        arch::hwp_an();
    }
    enable_local();
    wr(0x3E0, 0x3);
    wr(0x320, 32 | (1 << 17));
    wr(0x380, TIMER_COUNT.load(Ordering::Relaxed));
    crate::kernspeed::measure(idx);
    ONLINE.fetch_add(1, Ordering::SeqCst);
    // Planer: dieser Kern nimmt bereite Prozesse auf
    crate::proc::ap_loop()
}

pub fn icr(dest: u32, low: u32) {
    if X2.load(Ordering::Relaxed) {
        // SAFETY: x2APIC ICR (MSR 0x830) exists in x2APIC mode; one 64-bit write sends the IPI.
        unsafe { wrmsr(0x830, ((dest as u64) << 32) | low as u64) };
    } else {
        wr(0x310, dest << 24);
        wr(0x300, low);
        let mut n = 0;
        while rd(0x300) & (1 << 12) != 0 && n < 1_000_000 {
            n += 1;
            arch::pause();
        }
    }
}

/// Weitere Prozessorkerne starten (INIT-SIPI-SIPI). `tramp`: freie Seite unter 1 MB für den Startcode (0 = keine).
///
/// # Safety
/// Once, on the boot core after `init`; `tramp` (if not 0) and the page after it are free memory
/// below 1 MiB that nothing else uses (see `write_start_code`).
// SAFETY: (contract) see `# Safety`; `rsdp` is 0 or the firmware's RSDP (`acpi::madt_cpus`).
pub unsafe fn start_aps(rsdp: u64, tramp: u64) {
    use crate::paging::wx::Kind;
    let tramp_ok = tramp != 0;
    let cpus = crate::acpi::madt_cpus(rsdp);
    *CPUS.lock() = cpus.clone();
    let me = id();
    if cpus.len() <= 1 {
        return crate::kprintln!("[smp] 1 Prozessorkern");
    }
    if !tramp_ok {
        return crate::kprintln!("[smp] {} Kerne gemeldet – Start nicht möglich (keine freie Seite unter 1 MB)", cpus.len());
    }
    // SAFETY: `tramp` and the page after it are free memory below 1 MiB (the caller's duty).
    let vars = unsafe { write_start_code(tramp) };
    for &c in cpus.iter().filter(|&&c| c != me) {
        let before = ONLINE.load(Ordering::SeqCst);
        let Some(top) = sched_stack() else {
            crate::kprintln!("[smp] {}", crate::msg::NO_SCHED_STACK);
            break;
        };
        // W^X: the start code is written while it is not executable, runs while it is read-only
        crate::paging::wx::set_kind(tramp, Kind::Writable);
        *((vars + 16) as *mut u64) = top;
        crate::paging::wx::set_kind(tramp, Kind::Code);
        icr(c, 0x4500);
        arch::sleep_us(10_000);
        for _ in 0..2 {
            icr(c, 0x4600 | (tramp >> 12) as u32);
            arch::sleep_us(200);
        }
        let t = arch::uptime_ms();
        while ONLINE.load(Ordering::SeqCst) == before && arch::uptime_ms() - t < 200 {
            arch::pause();
        }
    }
    // the cores run: the start code is data again, never executable (W^X without exceptions)
    crate::paging::wx::set_kind(tramp, Kind::Writable);
    crate::kprintln!("[smp] {} von {} Prozessorkernen aktiv", ONLINE.load(Ordering::SeqCst), cpus.len());
    // how fast the first core really runs (a fixed loop against the clock) and whether HWP is on
    let t = arch::uptime_ns();
    let mut x = 0u64;
    for i in 0..2_000_000u64 {
        x = core::hint::black_box(x.wrapping_add(i));
    }
    let ns = (arch::uptime_ns() - t).max(1);
    let sleep = crate::proc::nap::deep_hint().map_or(alloc::string::String::from("hlt"), |h| alloc::format!("MWAIT {h:#04x}"));
    crate::kprintln!("[cpu] {} Mio. Schritte/s, HWP {}, Ruhe {sleep}", 2_000_000u64 * 1000 / ns, arch::HWP_MAX.load(Ordering::Relaxed));
    crate::kprintln!("[tsc] {} kHz, geeicht: {}", arch::tsc_khz(), arch::tsc_bericht());
    crate::kernspeed::report(ONLINE.load(Ordering::Relaxed) as usize);
}

pub fn cpu_count() -> (u32, usize) {
    (ONLINE.load(Ordering::Relaxed), CPUS.lock().len().max(1))
}
