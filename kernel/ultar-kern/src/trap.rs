//! Unterbrechungen, Ausnahmen und Systemaufrufe über einen gemeinsamen Einstieg.
//!
//! Jeder Einstieg legt einen vollständigen `TrapFrame` (alle Register + Gleitkomma-/Vektorzustand) auf den
//! Kernstapel. Aus Benutzerprogrammen mit `xsave64` (x87, SSE, AVX – soweit `arch::xsave_an` sie eingeschaltet
//! hat; der Bereich liegt auf 64 Byte ausgerichtet, weil der Kernstapel auf 64 Byte endet und der Rahmen ein
//! Vielfaches von 64 Byte ist), aus dem Kern selbst mit `fxsave64` (der Kern nutzt keine Vektorbefehle).
//! Aus Benutzerprogrammen: Systemaufruf (`syscall`), Zeitgeber, Ausnahmen → proc.rs entscheidet, ob das
//! Programm weiterläuft, wartet oder ein anderes drankommt.

use crate::arch;
use crate::paging::{rdmsr, wrmsr};
use core::arch::global_asm;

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

const _: () = assert!(core::mem::size_of::<TrapFrame>() % 64 == 0 && core::mem::offset_of!(TrapFrame, cs) == 1184);

impl TrapFrame {
    pub fn zeroed() -> TrapFrame {
        unsafe { core::mem::zeroed() }
    }
    pub fn from_user(&self) -> bool {
        self.cs & 3 == 3
    }
}

pub const VEC_TIMER: u64 = 32;
pub const VEC_SYSCALL: u64 = 0x80;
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

# MSI/MSI-X-Vektoren 0x90..0xEF (dezimal 144..239): je ein kleiner Einsprung, der 0 als Fehlercode
# und seinen Vektor legt und in den gemeinsamen Pfad springt. Eine Adresstabelle ULTAR_MSI_STUBS in
# .rodata (in derselben Reihenfolge gefuellt) gibt dem Kern alle Einspruenge, um die IDT-Tore zu
# setzen. Ohne .altmacro (vom eingebauten Assembler nicht getragen): jede Runde legt erst die Adresse
# ihres Einsprungs in die Tabelle, dann folgt der Einsprung selbst (lokales Label 7).
.pushsection .rodata
.balign 8
.global ULTAR_MSI_STUBS
ULTAR_MSI_STUBS:
.popsection
.set msi_i, 144
.rept 96
    .pushsection .rodata
    .quad 7f
    .popsection
7:
    push 0
    push msi_i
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
ultar_trap_common:
    test byte ptr [rsp + 24], 3
    jz 1f
    swapgs
    cmp byte ptr [rip + ULTAR_KPTI], 0
    je 8f
    push rax
    mov rax, cr3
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
    test eax, 0x1000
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
    cmp byte ptr [rip + ULTAR_KPTI], 0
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
    and rsp, -0x1801
    or rsp, qword ptr [rip + ULTAR_KPTI + 8]
    mov cr3, rsp
1:
    mov rsp, gs:[8]
    push 0x23
    push qword ptr gs:[0]
    push r11
    push 0x2b
    push rcx
    push 0
    push 0x80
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

extern "sysv64" {
    fn ultar_trap0();
    fn ultar_trap1();
    fn ultar_trap2();
    fn ultar_trap3();
    fn ultar_trap4();
    fn ultar_trap5();
    fn ultar_trap6();
    fn ultar_trap7();
    fn ultar_trap10();
    fn ultar_trap11();
    fn ultar_trap12();
    fn ultar_trap13();
    fn ultar_trap14();
    fn ultar_trap16();
    fn ultar_trap17();
    fn ultar_trap18();
    fn ultar_trap19();
    fn ultar_trap32();
    fn ultar_trap65();
    fn ultar_trap66();
    fn ultar_trap67();
    fn ultar_trap255();
    fn ultar_syscall();
    /// Adresstabelle der 96 MSI/MSI-X-Einsprünge (Vektor 0x90..0xEF), in .rodata erzeugt.
    static ULTAR_MSI_STUBS: [u64; 96];
    /// Prozess fortsetzen: `frame` liegt auf seinem Kernstapel; kehrt mit dem Grund aus `back` zurück
    pub fn ultar_resume(frame: *mut TrapFrame, ctx: *mut u64) -> u64;
    /// zurück in den Planer (verlässt den Kernstapel des Prozesses)
    pub fn ultar_back(ctx: *mut u64, reason: u64) -> !;
}

/// syscall-Register eines Kerns einrichten (jeder Kern hat eigene MSRs)
pub unsafe fn init_msrs() {
    wrmsr(0xC000_0080, rdmsr(0xC000_0080) | 1);
    wrmsr(0xC000_0081, (0x18u64 << 48) | (0x08u64 << 32));
    wrmsr(0xC000_0082, ultar_syscall as *const () as usize as u64);
    wrmsr(0xC000_0084, 0x4_7700);
}

pub unsafe fn init() {
    let v: [(usize, unsafe extern "sysv64" fn()); 22] = [
        (0, ultar_trap0),
        (1, ultar_trap1),
        (2, ultar_trap2),
        (3, ultar_trap3),
        (4, ultar_trap4),
        (5, ultar_trap5),
        (6, ultar_trap6),
        (7, ultar_trap7),
        (10, ultar_trap10),
        (11, ultar_trap11),
        (12, ultar_trap12),
        (13, ultar_trap13),
        (14, ultar_trap14),
        (16, ultar_trap16),
        (17, ultar_trap17),
        (18, ultar_trap18),
        (19, ultar_trap19),
        (32, ultar_trap32),
        (65, ultar_trap65),
        (66, ultar_trap66),
        (67, ultar_trap67),
        (255, ultar_trap255),
    ];
    for (i, h) in v {
        arch::set_gate(i, h as usize as u64);
    }
    // MSI/MSI-X-Tore 0x90..0xEF aus der Adresstabelle der Einsprünge setzen.
    let stubs = core::ptr::addr_of!(ULTAR_MSI_STUBS) as *const u64;
    for i in 0..96usize {
        arch::set_gate(0x90 + i, *stubs.add(i));
    }
    // syscall/sysret: EFER.SCE, Einsprung, Kern-Segmente, beim Eintritt IF/DF/TF/AC löschen
    init_msrs();
}

/// After the stop message of a kernel exception: where the kernel image lies (run-time address of
/// [`ultar_trap_rust`], to turn addresses into those of the built file) and the values on the stack
/// that point into the kernel's code (the callers). Reads only mapped kernel stack: 64 words, never
/// across a page end beyond the first.
/// Run-time address of [`ultar_trap_rust`]: with it an address of the running kernel is turned into
/// one of the built file.
pub fn anchor() -> u64 {
    ultar_trap_rust as usize as u64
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

#[no_mangle]
extern "sysv64" fn ultar_trap_rust(f: &mut TrapFrame) {
    crate::panik::bei_nmi(f.vector); // the halt NMI of a kernel stop: park before touching any lock
    let mut gone = false;
    if f.from_user() {
        crate::apic::enter_kernel();
        crate::acct::enter();
        // one thread of an address space works in the kernel at a time (paging/mark.rs)
        gone = crate::paging::mark::enter();
    }
    // a thread told to end (a sibling's `execve`) does so before it acts for its group; if an
    // interrupt brought it here, only after that interrupt was acknowledged (below)
    if gone && (f.vector < 32 || f.vector == VEC_SYSCALL) {
        crate::proc::quit_if_asked();
    }
    if f.vector != VEC_SYSCALL {
        crate::kernspeed::count(f.vector);
    }
    match { f.vector } {
        // a core that waits for a disk inside the kernel only acknowledges the tick (irqwait.rs)
        VEC_TIMER if crate::irqwait::in_wait() => crate::apic::eoi(),
        VEC_TIMER => {
            crate::apic::tick();
            crate::apic::eoi();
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
        v if f.from_user() => crate::proc::on_fault(f, v),
        14 if crate::schutzprobe::catch(f) => {}
        v => kernel_fault(f, v),
    }
    if gone {
        crate::proc::quit_if_asked();
    }
}
