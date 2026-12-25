//! Faults on purpose, for the emulator tests of the kernel stop and its protections
//! (`tools/kern-test/panik-test.sh`, SECURITY-AUDIT K-08/K-09). Only a test kernel has them: built
//! with `ULTAR_TEST_FEHLER=1` (then it carries the mark [`KENNUNG`], which
//! `tools/release/check-kern-ferntest.sh` refuses for the system tree and the release). A shipped kernel
//! has no such command; its console answers "unknown". The console itself needs developer access on
//! an installed system (`konsole-zu.sh`), and no process can reach these functions.
//!
//! `testfehler panik`    – a kernel panic (the other cores halted, record, restart: `panik.rs`)
//! `testfehler kstapel`  – a fresh kernel stack run over its bottom: the guard page catches it (double
//!                         fault, "Kernel-Stapel übergelaufen"), nothing below is written
//! `testfehler kstapel-aufruf` – the next system call of a program does the same with the stack it runs on, in the
//!                         address space of the program (`paging/guard.rs`, `show`)
//! `testfehler planer`   – the stack the first core's scheduler loop stays on does the same: the console's commands
//!                         run on it
//! `testfehler planer-tief` – another core uses 40 KiB of its scheduler stack for two seconds and says whether they stayed
//!                         what they were
//! `testfehler wachhund` – this core hangs with interrupts off: the TCO hardware watchdog restarts the
//!                         machine (`wachhund.rs`)
//! `testfehler warten`   – this core waits, its interrupts off, for another one that hangs with the file systems in
//!                         its hands, while a third one's disk goes on finishing requests: the watchdog restarts the machine
//! `testfehler schleife` – this core turns in the kernel for ever, its interrupts on (`ferntest.rs`, heartbeat)
//! `testfehler geraet <vvvv:dddd|bb:dd.f> <kind>` – a fault of a device held by a driver process, or of that
//!                         process (`svcdev/pci/einspeisen.rs`)
//! `testfehler xhci`     – the first USB controller is told to read memory outside its domain: it gives up
//!                         (`devices/recover.rs` sets it up again)
//! `testfehler stumm <vvvv:dddd|bb:dd.f>` – the device forgets what its kernel driver told it, as after a reset nobody
//!                         ordered (`devices/recover.rs`, the restart of the disk drivers)
//! `testfehler steckplatz <n>` – slot `n` loses its power behind the kernel's back: QEMU takes the device out at once,
//!                         as if it had been pulled without a word (`pcie/steck.rs`)
//! `testfehler schirm`   – a monitor made of memory answers DDC/CI behind screen 0 (`intel_display/helligkeit.rs`)
//! `testfehler in <ms> …` – one of the faults of a device above, after that time: while a program runs
//! `testfehler stand`    – what driver processes may leak, on one line (memory, vectors, handles, processes)

use core::sync::atomic::Ordering::{Relaxed, SeqCst};

/// Whether this kernel is a test kernel with the commands above.
pub const AN: bool = option_env!("ULTAR_TEST_FEHLER").is_some();

/// Mark of a test kernel in the kernel file (only kept when [`AN`]).
pub static KENNUNG: [u8; 27] = *b"ULTAR-KENNUNG:TESTFEHLER=AN";

/// The console command; `false` when this kernel has none of them (or the kind is unknown).
pub fn ausloesen(art: &str) -> bool {
    if !AN {
        return false;
    }
    core::hint::black_box(&KENNUNG);
    match art {
        // what the panic handler does (`main.rs`: its only step), with the message of a panic
        "panik" => crate::stop(format_args!("panicked at testfehler: Kernel-Panik auf Bestellung")),
        "kstapel" => kstapel(),
        "kstapel-aufruf" => !IM_AUFRUF.swap(true, Relaxed),
        "planer" => planer(),
        "planer-tief" => !TIEF.swap(true, Relaxed),
        "wachhund" => wachhund(),
        "warten" => warten(),
        "schleife" => schleife(),
        _ => false,
    }
}

/// A fault ordered for later: when (ms since start) and its words.
static LATER: spin::Mutex<Option<(u64, alloc::vec::Vec<alloc::string::String>)>> = spin::Mutex::new(None);

/// From the kernel's polling path: the fault ordered with `testfehler in`.
pub fn poll() {
    if !AN {
        return;
    }
    let due = {
        let mut l = LATER.lock();
        if l.as_ref().is_some_and(|(at, _)| crate::arch::uptime_ms() >= *at) { l.take() } else { None }
    };
    let Some((_, words)) = due else { return };
    let args: alloc::vec::Vec<&str> = words.iter().map(|w| w.as_str()).collect();
    let done = geraet(&args);
    crate::kprintln!("[testfehler] {}: {}", args.join(" "), if done { "ausgeloest" } else { "nicht moeglich" });
}

/// `testfehler geraet …` and `testfehler stand`; `false` as for [`ausloesen`].
pub fn geraet(args: &[&str]) -> bool {
    match args {
        _ if !AN => false,
        ["stand"] => {
            crate::kprintln!(
                "[testfehler] stand: frei {} KiB, vektoren {}, griffe {}, prozesse {}, fehlfreigaben {}",
                crate::mem::free_bytes() >> 10,
                crate::msi::in_use(),
                crate::svcdev::pci::held(),
                crate::proc::PROCS.lock().len(),
                crate::mem::bad_frees()
            );
            true
        }
        ["xhci"] => crate::drivers::gen_xhci::give_up(),
        ["schirm"] => {
            crate::drivers::intel_display::helligkeit::test_monitor();
            true
        }
        ["stumm", id] => crate::start::geraet_adresse(id).is_some_and(crate::devices::recover::mute),
        ["in", ms, rest @ ..] if !rest.is_empty() => {
            let Ok(ms) = ms.parse::<u64>() else { return false };
            *LATER.lock() = Some((crate::arch::uptime_ms() + ms, rest.iter().map(|w| alloc::string::String::from(*w)).collect()));
            true
        }
        ["steckplatz", n] => n.parse().is_ok_and(crate::pcie::pull),
        ["geraet", id, art] => crate::start::geraet_adresse(id).is_some_and(|bdf| crate::svcdev::pci::einspeisen::ausloesen(bdf, art)),
        _ => false,
    }
}

/// Runs a fresh kernel stack over its bottom into its guard page.
pub fn kstapel() -> ! {
    let Some(s) = crate::kstack::KStack::new(8192).map(|s| s.leak()) else { crate::arch::halt_forever() };
    let unten = s.as_ptr() as u64;
    crate::kprintln!("[test] Kernel-Stapel {unten:#x}..{:#x}: laeuft ueber sein unteres Ende", unten + s.len() as u64);
    ueberlaufen(unten + 256)
}

/// Runs the stack this command came on over its bottom: the one of this core's scheduler loop.
pub fn planer() -> ! {
    crate::kprintln!("[test] Stapel des Planers auf Kern {}: laeuft ueber sein unteres Ende", crate::percpu::id());
    ueberlaufen(crate::arch::stack_pointer())
}

/// Fills the stack downwards from `ab` until something stops it.
fn ueberlaufen(ab: u64) -> ! {
    // SAFETY: deliberately runs a stack into its guard page; the double fault stops the machine.
    unsafe { core::arch::asm!("mov rsp, {0}", "2:", "push rax", "jmp 2b", in(reg) ab, options(noreturn)) }
}

/// Whether the next system call runs over its stack.
static IM_AUFRUF: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// `proc::on_syscall`: the fault ordered with `testfehler kstapel-aufruf`.
#[inline(always)]
pub fn im_aufruf() {
    if AN && IM_AUFRUF.swap(false, Relaxed) {
        crate::kprintln!("[test] Kernel-Stapel im Aufruf von Prozess {}: laeuft ueber sein unteres Ende", crate::proc::current());
        ueberlaufen(crate::arch::stack_pointer())
    }
}

/// Whether the next core that comes by its scheduler loop goes deep.
static TIEF: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// `proc::ap_loop`: what was ordered with `testfehler planer-tief` or `testfehler warten`.
#[inline(always)]
pub fn reihum() {
    if AN && TIEF.swap(false, Relaxed) {
        let heil = steigen(40);
        crate::kprintln!("[test] Stapel des Planers auf Kern {}, 40 KiB tief: {}", crate::percpu::id(), if heil { "heil" } else { "VERAENDERT" });
    }
    if AN && GESUCHT.load(Relaxed) != NIEMAND {
        rolle();
    }
}

/// Whom `testfehler warten` looks for: a core that hangs, then one with a disk at work; [`NIEMAND`]: nobody (any more).
static GESUCHT: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(NIEMAND);
const NIEMAND: u8 = 0;
const HAENGER: u8 = 1;
const PLATTE: u8 = 2;

/// Another core takes the part that is looked for and never comes back from it.
fn rolle() {
    let nimmt = |was| GESUCHT.compare_exchange(was, u8::MAX, SeqCst, Relaxed).is_ok();
    if nimmt(HAENGER) {
        crate::fs::hold();
        GESUCHT.store(PLATTE, SeqCst);
        crate::arch::halt_forever()
    } else if nimmt(PLATTE) {
        GESUCHT.store(NIEMAND, SeqCst);
        loop {
            crate::wachhund::works();
            crate::arch::pause();
        }
    }
}

fn warten() -> ! {
    GESUCHT.store(HAENGER, SeqCst);
    crate::apic::wake_waiters();
    while GESUCHT.load(SeqCst) != NIEMAND {
        crate::arch::pause();
    }
    crate::kprintln!("[test] Kern {} wartet auf einen, der haengt (Wachhund {})", crate::percpu::id(), if crate::wachhund::armed() { "aktiv" } else { "nicht vorhanden" });
    crate::apic::without_interrupts(crate::fs::hold);
    crate::arch::halt_forever()
}

/// Uses `kib` KiB of the stack, stays there for two seconds, and looks on the way up whether they are as they were.
#[inline(never)]
fn steigen(kib: usize) -> bool {
    let platz = core::hint::black_box([0xa5u8; 1024]);
    let unten = if kib == 0 {
        let end = crate::arch::uptime_ms() + 2000;
        while crate::arch::uptime_ms() < end {
            crate::arch::pause();
        }
        true
    } else {
        steigen(kib - 1)
    };
    core::hint::black_box(&platz).iter().all(|b| *b == 0xa5) && unten
}

/// This core hangs with interrupts off (core 0 reloads the watchdog from its timer interrupt).
pub fn wachhund() -> ! {
    crate::kprintln!("[test] Kern {} haengt mit gesperrten Unterbrechungen (Wachhund {})", crate::percpu::id(), if crate::wachhund::armed() { "aktiv" } else { "nicht vorhanden" });
    crate::arch::halt_forever()
}

/// This core never leaves the kernel again; its timer interrupt still comes.
pub fn schleife() -> ! {
    crate::kprintln!("[test] Kern {} dreht sich im Kern", crate::percpu::id());
    loop {
        crate::arch::pause();
    }
}
