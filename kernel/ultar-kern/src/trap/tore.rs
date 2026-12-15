//! The entry points of the assembly (`trap.rs`) and how they are installed: IDT gates and syscall MSRs.

use super::TrapFrame;
use crate::arch;
use crate::paging::{rdmsr, wrmsr};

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
    fn ultar_syscall32();
    /// Adresstabelle der 224 Einsprünge der Vektoren 32..255 (darin MSI/MSI-X 0x90..0xEF), in .rodata erzeugt.
    static ULTAR_VEC_STUBS: [u64; 224];
    /// Prozess fortsetzen: `frame` liegt auf seinem Kernstapel; kehrt mit dem Grund aus `back` zurück
    pub fn ultar_resume(frame: *mut TrapFrame, ctx: *mut u64) -> u64;
    /// zurück in den Planer (verlässt den Kernstapel des Prozesses)
    pub fn ultar_back(ctx: *mut u64, reason: u64) -> !;
}

/// syscall-Register eines Kerns einrichten (jeder Kern hat eigene MSRs)
///
/// # Safety
/// On each core once at its start, ring 0, interrupts off, after its GDT (the selectors 0x08/0x18
/// in STAR must be the kernel's and the user's segments) and per-core data (`ultar_syscall` uses GS).
// SAFETY: (contract) see `# Safety`; EFER/STAR/LSTAR/FMASK exist on every x86_64 processor.
pub unsafe fn init_msrs() {
    wrmsr(0xC000_0080, rdmsr(0xC000_0080) | 1);
    // sysret: CS = 0x20+16 = 0x33, SS = 0x20+8 = 0x2b (Linux's layout, arch.rs); syscall: 0x08/0x10
    wrmsr(0xC000_0081, (0x20u64 << 48) | (0x08u64 << 32));
    wrmsr(0xC000_0082, ultar_syscall as *const () as usize as u64);
    // `syscall` in compatibility mode (AMD) becomes the program's #UD; `sysenter` faults (#GP: CS 0)
    wrmsr(0xC000_0083, ultar_syscall32 as *const () as usize as u64);
    wrmsr(0x174, 0);
    wrmsr(0xC000_0084, 0x4_7700);
}

/// Installs the gates of the exceptions, timer, IPIs and MSI vectors, then the syscall MSRs.
///
/// # Safety
/// Once, on the boot core, interrupts off, after `arch::init_gdt`/`init_idt` (the gates name 0x08)
/// and `percpu::init(0)`. `ULTAR_VEC_STUBS` holds 224 entry addresses (built in the assembly above).
// SAFETY: (contract) see `# Safety`; the entry points are the assembly stubs declared above.
pub unsafe fn init() {
    // SAFETY: only the addresses of the stubs are taken (as gate offsets); none is called from Rust.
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
    // jedes Tor 32..255 aus der Adresstabelle (MSI/MSI-X, verirrte Vektoren), danach die eigenen
    let stubs = core::ptr::addr_of!(ULTAR_VEC_STUBS) as *const u64;
    for i in 0..224usize {
        arch::set_gate(32 + i, *stubs.add(i));
    }
    for (i, h) in v {
        arch::set_gate(i, h as usize as u64);
    }
    // `int 0x80` from ring 3: the 32-bit system call Wine uses for `set_thread_area` (trap.rs, 0x180)
    arch::set_user_gate(0x80, *stubs.add(0x80 - 32));
    // syscall/sysret: EFER.SCE, Einsprung, Kern-Segmente, beim Eintritt IF/DF/TF/AC löschen
    init_msrs();
}
