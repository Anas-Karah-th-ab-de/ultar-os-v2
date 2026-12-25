//! Reading a model-specific register that this processor may not have.
//!
//! `rdmsr` of a register that is not there raises #GP, and in the kernel that stops the machine. CPUID does not name
//! the energy counters, and under a hypervisor the processor's model says nothing about them: KVM shows the model
//! of the host and refuses the read (`rechtetest`, 2026-12-25: reading `/proc/ultar/energie` stopped the kernel in
//! QEMU). So such a read happens at one known instruction, and the trap handler lets it answer "not there".

use crate::trap::TrapFrame;

core::arch::global_asm!(
    r#"
.global ultar_rdmsr
.global ultar_rdmsr_at
.global ultar_rdmsr_none
ultar_rdmsr:
    mov ecx, edi
ultar_rdmsr_at:
    rdmsr
    shl rdx, 32
    or rax, rdx
    mov [rsi], rax
    mov eax, 1
    ret
ultar_rdmsr_none:
    xor eax, eax
    ret
"#
);

extern "sysv64" {
    fn ultar_rdmsr(m: u32, to: *mut u64) -> u32;
    static ultar_rdmsr_at: u8;
    static ultar_rdmsr_none: u8;
}

/// The model-specific register `m` of this core; `None`: it has none of that number. Only for registers whose
/// reading has no effect.
pub fn try_rdmsr(m: u32) -> Option<u64> {
    let mut v = 0;
    // SAFETY: the routine only reads the register and writes the value to `v`; a #GP at its one `rdmsr` makes it
    // return 0 (`no_msr`).
    (unsafe { ultar_rdmsr(m, &mut v) } != 0).then_some(v)
}

/// A #GP in kernel mode: whether it was [`try_rdmsr`] asking for a register that is not there – that goes on then.
pub fn no_msr(f: &mut TrapFrame) -> bool {
    if f.rip != core::ptr::addr_of!(ultar_rdmsr_at) as u64 {
        return false;
    }
    f.rip = core::ptr::addr_of!(ultar_rdmsr_none) as u64;
    true
}
