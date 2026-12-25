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
//! `testfehler wachhund` – this core hangs with interrupts off: the TCO hardware watchdog restarts the
//!                         machine (`wachhund.rs`)
//! `testfehler schleife` – this core turns in the kernel for ever, its interrupts on (`ferntest.rs`, heartbeat)
//! `testfehler geraet <vvvv:dddd|bb:dd.f> <kind>` – a fault of a device held by a driver process, or of that
//!                         process (`svcdev/pci/einspeisen.rs`)
//! `testfehler xhci`     – the first USB controller is told to read memory outside its domain: it gives up
//!                         (`devices/recover.rs` sets it up again)
//! `testfehler stand`    – what driver processes may leak, on one line (memory, vectors, handles, processes)

use core::sync::atomic::Ordering::Relaxed;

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
        "wachhund" => wachhund(),
        "schleife" => schleife(),
        _ => false,
    }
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
