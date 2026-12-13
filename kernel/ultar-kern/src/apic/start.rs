//! The start code of further cores (real mode → long mode) and its copy below 1 MiB.

use crate::paging::rdmsr;
use core::arch::global_asm;

// After INIT a core's CR0 has CD and NW set (caches off). The start code below clears both and sets
// WP, NE and MP as the first core has them from the firmware: with the caches left off every core
// but the first ran its programs many times slower on real hardware (a virtual machine ignores CD).

global_asm!(
    r#"
.global ultar_ap_start
.global ultar_ap_end
.global ultar_ap_fix_gdt
.global ultar_ap_fix_j32
.global ultar_ap_fix_j64
.code16
ultar_ap_start:
    cli
    cld
    movw %cs, %ax
    movw %ax, %ds
    xorl %ebx, %ebx
    movw %cs, %bx
    shll $4, %ebx
    lgdtl (ap_gdtr - ultar_ap_start)
    movl %cr0, %eax
    orl $1, %eax
    movl %eax, %cr0
    .byte 0x66, 0xEA
ultar_ap_fix_j32:
    .long 0
    .word 0x08
.code32
ap32:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movl %cr4, %eax
    orl $0x620, %eax
    movl %eax, %cr4
    movl (ap_cr3 - ultar_ap_start)(%ebx), %eax
    movl %eax, %cr3
    movl $0xC0000080, %ecx
    movl (ap_efer - ultar_ap_start)(%ebx), %eax
    xorl %edx, %edx
    wrmsr
    movl %cr0, %eax
    andl $0x9FFFFFFF, %eax
    orl $0x80010023, %eax
    movl %eax, %cr0
    .byte 0xEA
ultar_ap_fix_j64:
    .long 0
    .word 0x18
.code64
ap64:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %ss
    movq (ap_stack - ultar_ap_start)(%rbx), %rsp
    movq (ap_entry - ultar_ap_start)(%rbx), %rax
    callq *%rax
2:
    cli
    hlt
    jmp 2b
.balign 8
# Accessed bit preset (0x9b/0x93): else loading a segment writes it into this page, read-only while the code
# runs (W^X) - #PF without IDT, triple fault, reset on real CPUs and KVM (QEMU TCG does not fault there)
ap_gdt:
    .quad 0
    .quad 0x00cf9b000000ffff
    .quad 0x00cf93000000ffff
    .quad 0x00af9b000000ffff
ap_gdtr:
    .word 31
ultar_ap_fix_gdt:
    .long 0
.balign 8
.global ultar_ap_cr3
ultar_ap_cr3:
ap_cr3:
    .quad 0
ap_efer:
    .quad 0
ap_stack:
    .quad 0
ap_entry:
    .quad 0
.global ultar_ap_ap32
ultar_ap_ap32 = ap32
.global ultar_ap_ap64
ultar_ap_ap64 = ap64
.global ultar_ap_gdt
ultar_ap_gdt = ap_gdt
ultar_ap_end:
"#,
    options(att_syntax)
);

extern "C" {
    static ultar_ap_start: u8;
    static ultar_ap_end: u8;
    static ultar_ap_cr3: u8;
    static ultar_ap_fix_gdt: u8;
    static ultar_ap_fix_j32: u8;
    static ultar_ap_fix_j64: u8;
    static ultar_ap_ap32: u8;
    static ultar_ap_ap64: u8;
    static ultar_ap_gdt: u8;
}

/// Copies the start code to `tramp`, fits its fixed addresses to that page and puts a copy of the
/// top page table on the page after it; the address of the start code's variables.
///
/// # Safety
/// `tramp` and the page after it are free memory below 1 MiB that nothing else uses.
// SAFETY: the caller's duty above; writes stay within the two pages.
pub(super) unsafe fn write_start_code(tramp: u64) -> u64 {
    let pml4 = crate::paging::kernel_pml4();
    let start = core::ptr::addr_of!(ultar_ap_start) as u64;
    let len = core::ptr::addr_of!(ultar_ap_end) as u64 - start;
    core::ptr::copy_nonoverlapping(start as *const u8, tramp as *mut u8, len as usize);
    // feste Adressen im Startcode auf die gewählte Seite umrechnen
    let off = |p: *const u8| p as u64 - start;
    *((tramp + off(core::ptr::addr_of!(ultar_ap_fix_gdt))) as *mut u32) =
        (tramp + off(core::ptr::addr_of!(ultar_ap_gdt))) as u32;
    *((tramp + off(core::ptr::addr_of!(ultar_ap_fix_j32))) as *mut u32) =
        (tramp + off(core::ptr::addr_of!(ultar_ap_ap32))) as u32;
    *((tramp + off(core::ptr::addr_of!(ultar_ap_fix_j64))) as *mut u32) =
        (tramp + off(core::ptr::addr_of!(ultar_ap_ap64))) as u32;
    let vars = tramp + (core::ptr::addr_of!(ultar_ap_cr3) as u64 - start);
    // oberste Seitentabelle für den Start nach unten kopieren (CR3 wird im 32-Bit-Modus geladen)
    let low = tramp + 0x1000;
    core::ptr::copy_nonoverlapping(pml4 as *const u8, low as *mut u8, 4096);
    *(vars as *mut u64) = low;
    *((vars + 8) as *mut u64) = rdmsr(0xC000_0080) & !(1 << 10);
    *((vars + 24) as *mut u64) = super::ap_main as *const () as usize as u64;
    vars
}
