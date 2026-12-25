//! Unterbrechungen, Ausnahmen und Systemaufrufe über einen gemeinsamen Einstieg.
//!
//! Jeder Einstieg legt einen vollständigen `TrapFrame` (alle Register + Gleitkomma-/Vektorzustand) auf den
//! Kernstapel. Aus Benutzerprogrammen mit `xsave64` (x87, SSE, AVX – soweit `arch::xsave_an` sie eingeschaltet
//! hat; der Bereich liegt auf 64 Byte ausgerichtet, weil der Kernstapel auf 64 Byte endet und der Rahmen ein
//! Vielfaches von 64 Byte ist), aus dem Kern selbst mit `fxsave64` (der Kern nutzt keine Vektorbefehle).
//! Aus Benutzerprogrammen: Systemaufruf (`syscall`), Zeitgeber, Ausnahmen → proc.rs entscheidet, ob das
//! Programm weiterläuft, wartet oder ein anderes drankommt.

use crate::arch;
use core::arch::global_asm;

mod tore;
pub use tore::{init, init_msrs, ultar_back, ultar_resume};

/// Größe des Sicherungsbereichs: XSAVE-Standardformat für x87 + SSE + AVX (832 Byte) mit Reserve.
pub const FX_SIZE: usize = 1024;

/// Ob Programmrahmen mit `xsave64`/`xrstor64` gesichert werden (sonst `fxsave64`); gesetzt einmal beim Start.
#[no_mangle]
pub static ULTAR_XSAVE_ON: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

#[repr(C, align(64))]
#[derive(Clone)]
pub struct TrapFrame {
    /// FXSAVE- bzw. XSAVE-Bereich (Standardformat)
    pub fx: [u8; FX_SIZE],
    /// hält den Rahmen auf 64 Byte: 176 Byte Register + 1040 = 1216 = 19 × 64
    pub _pad: [u8; 16],
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub r11: u64,
    pub r10: u64,
    pub r9: u64,
    pub r8: u64,
    pub rbp: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rdx: u64,
    pub rcx: u64,
    pub rbx: u64,
    pub rax: u64,
    pub vector: u64,
    pub err: u64,
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

const _: () = assert!(core::mem::size_of::<TrapFrame>().is_multiple_of(64) && core::mem::offset_of!(TrapFrame, cs) == 1184);

impl TrapFrame {
    pub fn zeroed() -> TrapFrame {
        // SAFETY: every field is a `u64` or an array of `u8`/`u64` – all-zero bytes are a valid value.
        unsafe { core::mem::zeroed() }
    }
    #[allow(clippy::wrong_self_convention)] // no constructor: whether the trap came from a program
    pub fn from_user(&self) -> bool {
        self.cs & 3 == 3
    }
}

pub const VEC_TIMER: u64 = 32;
pub const VEC_SYSCALL: u64 = 0x80;
/// Interrupts on vectors nobody owns (acknowledged, counted; `iommu` shows them).
pub static STRAY: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Message signalled interrupt of the GPU (`drivers::intel_display::gt_irq`).
pub const VEC_GPU: u64 = 0x41;
/// Sent between cores: an idle core looks for threads that became ready.
pub const VEC_WAKE: u64 = 0x42;
/// Sent between cores: drop the cached translations of user pages (TLB shootdown, see
/// `apic::flush_tlb_others`).
pub const VEC_TLB: u64 = 0x43;
pub const VEC_SPURIOUS: u64 = 0xff;


global_asm!(
    r#"
.macro TRAP_NOERR n
.global ultar_trap\n
ultar_trap\n:
    push 0
    push \n
    jmp ultar_trap_common
.endm
.macro TRAP_ERR n
.global ultar_trap\n
ultar_trap\n:
    push \n
    jmp ultar_trap_common
.endm

# Alles von hier bis ultar_eintritt_ende liegt auf eigenen Seiten: mit KPTI ist das der Code, den
# die Benutzer-Sicht abbildet (Einspruenge, Umschalten von CR3, Ruecksprung). kpti.rs bildet
# [ultar_eintritt_anfang, ultar_eintritt_ende) ab.
.p2align 12
.global ultar_eintritt_anfang
ultar_eintritt_anfang:
TRAP_NOERR 0
TRAP_NOERR 1
TRAP_NOERR 2
TRAP_NOERR 3
TRAP_NOERR 4
TRAP_NOERR 5
TRAP_NOERR 6
TRAP_NOERR 7
TRAP_ERR 10
TRAP_ERR 11
TRAP_ERR 12
TRAP_ERR 13
TRAP_ERR 14
TRAP_NOERR 16
TRAP_ERR 17
TRAP_NOERR 18
TRAP_NOERR 19
TRAP_NOERR 32
TRAP_NOERR 65
TRAP_NOERR 66
TRAP_NOERR 67
TRAP_NOERR 255

# Jeder Vektor 32..255 (224 Stueck, darin die MSI/MSI-X-Vektoren 0x90..0xEF): je ein kleiner Einsprung,
# der 0 als Fehlercode und seinen Vektor legt und in den gemeinsamen Pfad springt. Ein Vektor ohne
# eigene Aufgabe (eine verirrte oder von einem Geraet erzwungene Nachricht) wird so nur quittiert und
# gezaehlt, statt als Schutzverletzung den Kern anzuhalten. Vektor 0x80 legt 0x180: der Systemaufruf
# kommt nur ueber `syscall`, eine Unterbrechung mit 0x80 ist verirrt. Eine Adresstabelle ULTAR_VEC_STUBS in
# .rodata (in derselben Reihenfolge gefuellt) gibt dem Kern alle Einspruenge, um die IDT-Tore zu
# setzen. Ohne .altmacro (vom eingebauten Assembler nicht getragen): jede Runde legt erst die Adresse
# ihres Einsprungs in die Tabelle, dann folgt der Einsprung selbst (lokales Label 7).
.pushsection .rodata
.balign 8
.global ULTAR_VEC_STUBS
ULTAR_VEC_STUBS:
.popsection
.set msi_i, 32
.rept 224
    .pushsection .rodata
    .quad 7f
    .popsection
7:
    push 0
.if msi_i == 128
    push 0x180
.else
    push msi_i
.endif
    jmp ultar_trap_common
    .set msi_i, msi_i + 1
.endr

# Aus dem Benutzermodus: swapgs, dann AC loeschen (ein Programm kann AC gesetzt haben; Unterbrechungen
# loeschen es nicht, und mit AC=1 waere SMAP im Kern aus). lfence nach dem bedingten swapgs: kein
# spekulativer Zugriff ueber das falsche GS (Spectre v1 swapgs, cpuschutz.rs).
#
# KPTI (ULTAR_KPTI+0 != 0): aus dem Benutzermodus steht der Rahmen auf dem Eintrittsstapel des Kerns
# (TSS.RSP0, auch in der Benutzer-Sicht abgebildet). Zuerst auf die Kern-Sicht umschalten (CR3 Bit 12
# und 11 loeschen, mit PCID NOFLUSH aus ULTAR_KPTI+8), dann den Rahmen auf den Kernstapel des Fadens
# (gs:[8]) umziehen - danach ist alles wie ohne KPTI.
#
# Ohne KPTI fuer alle haben nur einzelne Programme eine eigene Sicht (paging/sicht.rs). Der Merker ist an, sobald
# es eine gab; ob eine geladen ist, sagt CR3 selbst, an dem Bit in ULTAR_KPTI+4 (kpti.rs, init). (Nicht gs:[120]: vor
# dem lfence waere das ein Zugriff, den ein Programm auf eine Adresse seiner Wahl lenken kann.)
ultar_trap_common:
    test byte ptr [rsp + 24], 3
    jz 1f
    swapgs
    cmp byte ptr [rip + ULTAR_KPTI], 0
    je 8f
    push rax
    mov rax, cr3
    test eax, dword ptr [rip + ULTAR_KPTI + 4]
    jz 7f
    and rax, -0x1801
    or rax, qword ptr [rip + ULTAR_KPTI + 8]
    mov cr3, rax
    push rdi
    mov rdi, rsp
    mov rsp, qword ptr gs:[8]
    push qword ptr [rdi + 64]
    push qword ptr [rdi + 56]
    push qword ptr [rdi + 48]
    push qword ptr [rdi + 40]
    push qword ptr [rdi + 32]
    push qword ptr [rdi + 24]
    push qword ptr [rdi + 16]
    mov rax, qword ptr [rdi + 8]
    mov rdi, qword ptr [rdi]
    jmp 8f
7:
    pop rax
8:
    cmp byte ptr [rip + ULTAR_SMAP_ON], 0
    je 1f
    clac
1:
    lfence
ultar_trap_common_noswap:
    push rax
    push rbx
    push rcx
    push rdx
    push rsi
    push rdi
    push rbp
    push r8
    push r9
    push r10
    push r11
    push r12
    push r13
    push r14
    push r15
    sub rsp, 1040
    test byte ptr [rsp + 1184], 3
    jz 6f
    # altes IBRS (CPU ohne eIBRS): vor dem ersten indirekten Sprung im Kern einschalten
    cmp byte ptr [rip + ULTAR_IBRS_EIN], 0
    je 5f
    mov ecx, 0x48
    mov eax, dword ptr [rip + ULTAR_SPEC_KERN]
    xor edx, edx
    wrmsr
5:
    # AMD Retbleed/SRSO ohne SRSO_NO: IBPB verwirft die Vorhersagen des Programms (cpuschutz.rs)
    cmp byte ptr [rip + ULTAR_IBPB_EIN], 0
    je 7f
    mov ecx, 0x49
    mov eax, 1
    xor edx, edx
    wrmsr
7:
    # BHI bei eIBRS ohne BHI_DIS_S: Sprungverlauf ueberschreiben (cpuschutz.rs, ultar_bhb_loeschen)
    cmp byte ptr [rip + ULTAR_BHI_SCHLEIFE], 0
    je 2f
    call ultar_bhb_loeschen
2:
    cmp byte ptr [rip + ULTAR_XSAVE_ON], 0
    je 3f
    mov eax, -1
    mov edx, -1
    xsave64 [rsp]
    jmp 4f
# Aus dem Kernmodus: mit KPTI kann CR3 noch die Benutzer-Sicht sein (NMI, #MC oder #GP am iretq im
# kurzen Fenster des Ruecksprungs). Dann auf die Kern-Sicht umschalten und den alten Wert im Rahmen
# (_pad, rsp+1024) merken; der Ruecksprung in den Kernmodus stellt ihn wieder her.
6:
    mov qword ptr [rsp + 1024], 0
    cmp byte ptr [rip + ULTAR_KPTI], 0
    je 3f
    mov rax, cr3
    test eax, dword ptr [rip + ULTAR_KPTI + 4]
    jz 3f
    mov qword ptr [rsp + 1024], rax
    and rax, -0x1801
    or rax, qword ptr [rip + ULTAR_KPTI + 8]
    mov cr3, rax
3:
    fxsave64 [rsp]
4:
    mov rdi, rsp
    cld
    call ultar_trap_rust
.global ultar_trap_restore
ultar_trap_restore:
    test byte ptr [rsp + 1184], 3
    jz 3f
    call ultar_to_user
    # altes IBRS: nach dem letzten indirekten Sprung im Kern wieder auf den Benutzerwert
    cmp byte ptr [rip + ULTAR_IBRS_EIN], 0
    je 5f
    mov ecx, 0x48
    mov eax, dword ptr [rip + ULTAR_SPEC_USER]
    xor edx, edx
    wrmsr
5:
    cmp byte ptr [rip + ULTAR_XSAVE_ON], 0
    je 3f
    mov eax, -1
    mov edx, -1
    xrstor64 [rsp]
    jmp 4f
3:
    fxrstor64 [rsp]
4:
    test byte ptr [rsp + 1184], 3
    jnz 9f
    # Kernmodus: die beim Eintritt gemerkte Benutzer-Sicht wiederherstellen (nur KPTI setzt sie)
    cmp qword ptr [rsp + 1024], 0
    je 10f
    mov rax, qword ptr [rsp + 1024]
    or rax, qword ptr [rip + ULTAR_KPTI + 8]
    mov cr3, rax
    jmp 10f
9:
    cmp qword ptr gs:[120], 0
    jne ultar_kpti_aus
10:
    add rsp, 1040
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rbp
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rbx
    pop rax
    add rsp, 16
    test byte ptr [rsp + 8], 3
    jz 2f
    swapgs
    # MDS-Familie: Puffer leeren als letzter Schritt vor dem Benutzermodus (iretq stellt die Flags her)
    cmp byte ptr [rip + ULTAR_KPTI + 1], 0
    je 2f
    verw word ptr [rip + ULTAR_KPTI + 2]
2:
    iretq

# KPTI-Ruecksprung in den Benutzermodus. rsp zeigt auf den Rahmen nach dem Vektorbereich (r15).
# Register wiederherstellen, den iretq-Rahmen samt rax/rdi auf den Eintrittsstapel (gs:[88]) legen,
# auf die Benutzer-Sicht umschalten (Bit 12 und 11; mit PCID NOFLUSH, ausser gs:[96] verlangt das
# Verwerfen der Benutzer-Kennung), dann swapgs, verw, iretq - nur noch abgebildeter Speicher.
ultar_kpti_aus:
    add rsp, 1040
    pop r15
    pop r14
    pop r13
    pop r12
    pop r11
    pop r10
    pop r9
    pop r8
    pop rbp
    mov rsi, qword ptr [rsp + 8]
    mov rdx, qword ptr [rsp + 16]
    mov rcx, qword ptr [rsp + 24]
    mov rbx, qword ptr [rsp + 32]
    mov rdi, qword ptr gs:[88]
    mov rax, qword ptr [rsp + 96]
    mov qword ptr [rdi - 8], rax
    mov rax, qword ptr [rsp + 88]
    mov qword ptr [rdi - 16], rax
    mov rax, qword ptr [rsp + 80]
    mov qword ptr [rdi - 24], rax
    mov rax, qword ptr [rsp + 72]
    mov qword ptr [rdi - 32], rax
    mov rax, qword ptr [rsp + 64]
    mov qword ptr [rdi - 40], rax
    mov rax, qword ptr [rsp + 40]
    mov qword ptr [rdi - 48], rax
    mov rax, qword ptr [rsp]
    mov qword ptr [rdi - 56], rax
    lea rsp, [rdi - 56]
    mov rax, cr3
    or rax, 0x1800
    cmp qword ptr gs:[96], 0
    jne 11f
    or rax, qword ptr [rip + ULTAR_KPTI + 8]
    jmp 12f
11:
    mov qword ptr gs:[96], 0
12:
    mov cr3, rax
    pop rdi
    pop rax
    swapgs
    cmp byte ptr [rip + ULTAR_KPTI + 1], 0
    je 13f
    verw word ptr [rip + ULTAR_KPTI + 2]
13:
    iretq

# Doppelfehler (IST 1, Stapel auf eigenen Seiten): mit KPTI zuerst die Kern-Sicht, dann der
# Rust-Behandler (gleicher Stapelaufbau, kehrt nicht zurueck).
.global ultar_doppelfehler_eintritt
ultar_doppelfehler_eintritt:
    push rax
    cmp byte ptr [rip + ULTAR_KPTI], 0
    je 14f
    mov rax, cr3
    test eax, dword ptr [rip + ULTAR_KPTI + 4]
    jz 14f
    and rax, -0x1801
    mov cr3, rax
14:
    pop rax
    jmp ultar_doppelfehler

.global ultar_syscall
ultar_syscall:
    swapgs
    mov gs:[0], rsp
    # KPTI: die Daten je Kern (gs) sind auch in der Benutzer-Sicht abgebildet; rsp dient als Zwischenregister
    cmp byte ptr [rip + ULTAR_KPTI], 0
    je 1f
    mov rsp, cr3
    test esp, dword ptr [rip + ULTAR_KPTI + 4]
    jz 1f
    and rsp, -0x1801
    or rsp, qword ptr [rip + ULTAR_KPTI + 8]
    mov cr3, rsp
1:
    mov rsp, gs:[8]
    push 0x2b
    push qword ptr gs:[0]
    push r11
    push 0x33
    push rcx
    push 0
    push 0x80
    jmp ultar_trap_common_noswap

# `syscall` aus dem Kompatibilitaetsmodus (32-Bit-Code, Selektor 0x23; nur AMD springt hierher, Intel
# meldet #UD selbst): kein Systemaufruf, sondern ein #UD des Programms (SIGILL) - wie ultar_syscall
# bis zum Rahmen, dann Vektor 6 mit dem 32-Bit-Code-Selektor.
.global ultar_syscall32
ultar_syscall32:
    swapgs
    mov gs:[0], rsp
    cmp byte ptr [rip + ULTAR_KPTI], 0
    je 1f
    mov rsp, cr3
    test esp, dword ptr [rip + ULTAR_KPTI + 4]
    jz 1f
    and rsp, -0x1801
    or rsp, qword ptr [rip + ULTAR_KPTI + 8]
    mov cr3, rsp
1:
    mov rsp, gs:[8]
    push 0x2b
    push qword ptr gs:[0]
    push r11
    push 0x23
    push rcx
    push 0
    push 6
    jmp ultar_trap_common_noswap

.global ultar_resume
ultar_resume:
    push rbx
    push rbp
    push r12
    push r13
    push r14
    push r15
    mov [rsi], rsp
    mov rsp, rdi
    jmp ultar_trap_restore

.global ultar_back
ultar_back:
    mov rsp, [rdi]
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbp
    pop rbx
    mov rax, rsi
    ret
.p2align 12
.global ultar_eintritt_ende
ultar_eintritt_ende:
"#
);

/// After the stop message of a kernel exception: where the kernel image lies (run-time address of
/// [`ultar_trap_rust`], to turn addresses into those of the built file) and the values on the stack
/// that point into the kernel's code (the callers). Reads only mapped kernel stack: 64 words, never
/// across a page end beyond the first.
/// Run-time address of [`ultar_trap_rust`]: with it an address of the running kernel is turned into
/// one of the built file.
pub fn anchor() -> u64 {
    ultar_trap_rust as *const () as usize as u64
}

pub fn stop_details(rip: u64, rsp: u64) {
    let anchor = anchor();
    crate::kprintln!("[stop] rip {rip:#x} anchor ultar_trap_rust {anchor:#x}");
    let near = |a: u64| a.abs_diff(anchor) < (16 << 20);
    if rsp < 0x1000 || rsp & 7 != 0 {
        return;
    }
    // written piece by piece, without the heap: a panic before the heap is set up (or with the heap damaged)
    // must still reach `bootslot::start_failed`; an allocation here panicked again until the stack ran over
    crate::kprint!("[stop] callers:");
    let end = ((rsp | 0xfff) + 1).min(rsp + 160 * 8);
    let mut a = rsp;
    while a < end {
        // SAFETY: `a` lies in the page of the stack pointer the faulting kernel code ran on.
        let v = unsafe { core::ptr::read_volatile(a as *const u64) };
        if near(v) {
            crate::kprint!(" {v:#x}");
        }
        a += 8;
    }
    crate::kprintln!("");
}

pub fn name(v: u64) -> &'static str {
    crate::sprache::ausnahme_name(v)
}

/// Called by the return path right before user code runs again (see `apic::to_user`).
#[no_mangle]
extern "sysv64" fn ultar_to_user() {
    crate::paging::mark::leave();
    crate::acct::leave();
    crate::apic::to_user();
    // an event this core reported and no wake pass since: a sleeping core runs one (proc/nap.rs)
    crate::proc::nap::to_user();
}

/// An exception in kernel mode that nothing catches: the kernel stop (`panik.rs`) with the exception line.
fn kernel_fault(f: &TrapFrame, v: u64) -> ! {
    let cr2 = arch::cr2();
    crate::power::firmware_fehler();
    crate::panik::eintritt();
    crate::sprache::ausnahme_zeile(v, f.rip, f.rsp, Some(f.err), cr2);
    stop_details(f.rip, f.rsp);
    crate::panik::ende()
}

/// Entry from ring 3: the core and the accounting switch to the kernel, and the thread takes its
/// address space's turn (one thread of an address space works in the kernel at a time,
/// paging/mark.rs). Returns whether the thread was told to end meanwhile.
///
/// While a sibling is at work in the kernel, a system call and a missing page wait on the processor for a moment only: the
/// thread then gives it up and comes back to the same instruction. An interrupt goes on without the address space. The
/// other exceptions are not raised a second time by every instruction (a breakpoint, a single step): they wait here.
#[inline(always)]
fn enter_from_user(f: &mut TrapFrame) -> bool {
    use crate::paging::mark::{enter, SPIN_NS};
    const PAGE_FAULT: u64 = 14;
    crate::apic::enter_kernel();
    crate::acct::enter();
    let call = f.vector == VEC_SYSCALL || f.vector == 0x180 && !crate::apic::in_service(0x80);
    match f.vector {
        v if call || v == PAGE_FAULT => enter(SPIN_NS).unwrap_or_else(|| crate::proc::step_aside(f, call)),
        0..32 => enter(u64::MAX).unwrap_or(false),
        _ => enter(0).unwrap_or(false),
    }
}

#[no_mangle]
extern "sysv64" fn ultar_trap_rust(f: &mut TrapFrame) {
    crate::panik::bei_nmi(f.vector); // the halt NMI of a kernel stop: park before touching any lock
    let gone = f.from_user() && enter_from_user(f);
    // a thread told to end (a sibling's `execve`) does so before it acts for its group; if an
    // interrupt brought it here, only after that interrupt was acknowledged (below)
    if gone && (f.vector < 32 || f.vector == VEC_SYSCALL) {
        crate::proc::quit_if_asked();
    }
    if f.vector != VEC_SYSCALL {
        crate::kernspeed::count(f.vector);
    }
    let vector = f.vector; // (some guards change `f`)
    match vector {
        // a core that waits for a disk inside the kernel only acknowledges the tick (irqwait.rs)
        VEC_TIMER if crate::irqwait::in_wait() => crate::proc::lend::tick(f),
        VEC_TIMER => {
            crate::apic::tick();
            crate::apic::eoi();
            crate::syscall::trace_tick();
            if f.from_user() {
                crate::irqwait::replay();
                crate::proc::on_timer(f);
            }
        }
        VEC_GPU => {
            crate::drivers::intel_display::gt_irq::on_interrupt();
            crate::apic::eoi();
        }
        VEC_WAKE => crate::apic::eoi(),
        VEC_TLB => {
            crate::apic::on_flush_tlb();
            crate::apic::eoi();
        }
        VEC_SPURIOUS => {}
        VEC_SYSCALL => crate::proc::on_syscall(f),
        v if crate::msi::in_pool(v as u8) => {
            if !crate::irqwait::in_wait() || crate::irqwait::admit(v as u8) {
                crate::msi::dispatch(v as u8);
            }
            crate::apic::eoi();
        }
        // `int 0x80` of a program (DPL-3 gate): the 32-bit system call (`set_thread_area` for Wine's
        // 32-bit code, kern-wine.md); a delivered interrupt on 0x80 sets the ISR bit and stays stray
        0x180 if f.from_user() && !crate::apic::in_service(0x80) => crate::syscall::int80(f),
        // a vector nobody owns (32..255, and 0x80 as 0x180): a stray message, perhaps forced by a
        // device where no interrupt remapping stands in between – acknowledged and counted
        v if (32..0x200).contains(&v) => {
            STRAY.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            crate::apic::eoi();
        }
        v if f.from_user() => crate::proc::on_fault(f, v),
        13 if crate::arch::no_msr(f) => {}
        14 if crate::schutzprobe::catch(f) => {}
        v => kernel_fault(f, v),
    }
    if gone {
        crate::proc::quit_if_asked();
    }
}
