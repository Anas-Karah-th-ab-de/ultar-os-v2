//! CPU instructions and I/O ports behind small hulls: each `unsafe` here is justified once, the
//! callers use the safe functions or carry the duty named in `# Safety`.

use core::arch::asm;

/// Writes the byte `v` to the I/O port `port`.
///
/// # Safety
/// `port` must belong to a device the caller drives (or to a legacy port whose effect the caller
/// wants, e.g. the 8259 masks); a write to a foreign port can reset the machine or start DMA.
// SAFETY: (contract) the port is the caller's – see `# Safety`; `out` touches no memory.
#[inline]
pub unsafe fn outb(port: u16, v: u8) {
    asm!("out dx, al", in("dx") port, in("al") v, options(nomem, nostack, preserves_flags));
}

/// Reads a byte from the I/O port `port`.
///
/// # Safety
/// As for [`outb`]: reading a port can have side effects on its device (e.g. pop a FIFO).
// SAFETY: (contract) the port is the caller's – see `# Safety`; `in` touches no memory.
#[inline]
pub unsafe fn inb(port: u16) -> u8 {
    let v: u8;
    asm!("in al, dx", out("al") v, in("dx") port, options(nomem, nostack, preserves_flags));
    v
}

/// Writes the word `v` to the I/O port `port`.
///
/// # Safety
/// As for [`outb`].
// SAFETY: (contract) the port is the caller's – see `# Safety`; `out` touches no memory.
#[inline]
pub unsafe fn outw(port: u16, v: u16) {
    asm!("out dx, ax", in("dx") port, in("ax") v, options(nomem, nostack, preserves_flags));
}

/// Reads a word from the I/O port `port`.
///
/// # Safety
/// As for [`inb`].
// SAFETY: (contract) the port is the caller's – see `# Safety`; `in` touches no memory.
#[inline]
pub unsafe fn inw(port: u16) -> u16 {
    let v: u16;
    asm!("in ax, dx", out("ax") v, in("dx") port, options(nomem, nostack, preserves_flags));
    v
}

/// Reads words from the I/O port `port` until `to` is full (a last odd byte stays as it is): one instruction, which a
/// virtual machine answers at once instead of leaving for every word.
///
/// # Safety
/// As for [`inb`].
// SAFETY: (contract) the port is the caller's – see `# Safety`; only `to` is written.
pub unsafe fn inw_all(port: u16, to: &mut [u8]) {
    asm!("rep insw", in("dx") port, inout("rdi") to.as_mut_ptr() => _, inout("rcx") to.len() / 2 => _, options(nostack, preserves_flags));
}

/// Writes the words of `from` to the I/O port `port` (as [`inw_all`]).
///
/// # Safety
/// As for [`outb`].
// SAFETY: (contract) the port is the caller's – see `# Safety`; `from` is only read.
pub unsafe fn outw_all(port: u16, from: &[u8]) {
    asm!("rep outsw", in("dx") port, inout("rsi") from.as_ptr() => _, inout("rcx") from.len() / 2 => _, options(nostack, preserves_flags, readonly));
}

/// Writes the double word `v` to the I/O port `port`.
///
/// # Safety
/// As for [`outb`].
// SAFETY: (contract) the port is the caller's – see `# Safety`; `out` touches no memory.
#[inline]
pub unsafe fn outl(port: u16, v: u32) {
    asm!("out dx, eax", in("dx") port, in("eax") v, options(nomem, nostack, preserves_flags));
}

/// Reads a double word from the I/O port `port`.
///
/// # Safety
/// As for [`inb`].
// SAFETY: (contract) the port is the caller's – see `# Safety`; `in` touches no memory.
#[inline]
pub unsafe fn inl(port: u16) -> u32 {
    let v: u32;
    asm!("in eax, dx", out("eax") v, in("dx") port, options(nomem, nostack, preserves_flags));
    v
}

/// Reads the model-specific register `m` of this core.
///
/// # Safety
/// `m` must exist on this processor (CPUID tells), else `rdmsr` raises #GP in ring 0, which stops
/// the kernel. Reading an MSR has no other effect.
// SAFETY: (contract) the MSR exists – see `# Safety`.
pub unsafe fn rdmsr(m: u32) -> u64 {
    let (lo, hi): (u32, u32);
    asm!("rdmsr", in("ecx") m, out("eax") lo, out("edx") hi);
    ((hi as u64) << 32) | lo as u64
}

/// Writes `v` to the model-specific register `m` of this core.
///
/// # Safety
/// `m` must exist and accept `v` (else #GP), and the new value must keep the kernel's assumptions:
/// EFER, STAR/LSTAR, FS/GS base, PAT and the like change how every following instruction behaves.
// SAFETY: (contract) the MSR and its value are the caller's – see `# Safety`.
pub unsafe fn wrmsr(m: u32, v: u64) {
    asm!("wrmsr", in("ecx") m, in("eax") v as u32, in("edx") (v >> 32) as u32);
}

/// Masks interrupts on this core (`cli`).
#[inline(always)]
pub fn cli() {
    // SAFETY: `cli` only clears RFLAGS.IF of this core in ring 0; no memory, stack or register the
    // compiler uses changes. At worst an interrupt waits until the next `sti`/`hlt` loop.
    unsafe { asm!("cli") };
}

/// Whether interrupts are let in on this core (RFLAGS.IF).
#[inline(always)]
pub fn interrupts_on() -> bool {
    let flags: u64;
    // SAFETY: reads RFLAGS through the stack of this function; nothing else is touched.
    unsafe { asm!("pushfq", "pop {}", out(reg) flags) };
    flags & (1 << 9) != 0
}

/// Lets interrupts in again on this core (`sti`).
#[inline(always)]
pub fn sti() {
    // SAFETY: `sti` only sets RFLAGS.IF; the callers run after `arch::init_idt`/`trap::init`, so
    // every vector that can come finds its gate, and a handler saves what it uses (`trap.rs`).
    unsafe { asm!("sti") };
}

/// The stack pointer at the call (inlined, so it is the caller's own).
#[inline(always)]
pub fn stack_pointer() -> u64 {
    let rsp: u64;
    // SAFETY: copies RSP into a register; nothing is written.
    unsafe { asm!("mov {}, rsp", out(reg) rsp) };
    rsp
}

/// Goes on in `f(arg)` on the stack that ends at `top`; what stood on the old one is left for good.
///
/// # Safety
/// `top` is the upper end, divisible by 16, of a writable stack nobody else uses, which lives for ever;
/// `arg` does not lie on the old stack.
// SAFETY: (contract) see `# Safety`.
pub unsafe fn continue_on<T>(top: u64, f: extern "sysv64" fn(&'static T) -> !, arg: &'static T) -> ! {
    // SAFETY: the caller's duty; an interrupt finds either the old or the new stack, `call` aligns as the ABI wants.
    unsafe { asm!("mov rsp, {}", "xor ebp, ebp", "call {}", "ud2", in(reg) top, in(reg) f, in("rdi") arg, options(noreturn)) }
}

/// Switches this core to the kernel's own page table (`paging::kernel_pml4`): user pages vanish,
/// everything the kernel itself uses stays where it was.
#[inline(always)]
pub fn kernel_cr3() {
    // Every process table starts as a copy of the kernel table's upper entries and keeps them
    // (`AddrSpace::new`; process pages lie only in the user windows); `paging::init` stores the
    // table before the first process, interrupt or second core exists.
    // SAFETY: code, stacks, heap and device windows in use stay mapped at the same addresses; the
    // kernel reaches user memory only through `translate` (identity map), never a user address.
    unsafe { asm!("mov cr3, {}", in(reg) crate::paging::kernel_pml4()) };
}
