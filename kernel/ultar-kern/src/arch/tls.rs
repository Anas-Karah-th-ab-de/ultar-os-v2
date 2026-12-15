//! The running thread's TLS entries in this core's GDT and its user data segment registers
//! (`set_thread_area`, 32-bit code under Wine: kern-wine.md).

use super::{GDT, TLS_COUNT, TLS_FIRST, UCODE32, UDATA};
use core::arch::asm;

/// Writes the running thread's TLS entries into this core's GDT (at every switch, before the thread's
/// segment registers are loaded). An entry is 0 or a descriptor [`tls_descriptor`] built.
pub fn set_tls(tls: &[u64; TLS_COUNT]) {
    let cpu = crate::percpu::id();
    // SAFETY: core `cpu` alone writes the TLS slots of its own GDT, with interrupts off (the
    // scheduler's switch); the slots are plain data to the processor until a selector is loaded.
    unsafe {
        let g = core::ptr::addr_of_mut!(GDT.0[cpu]);
        for (i, d) in tls.iter().enumerate() {
            core::ptr::addr_of_mut!((*g)[TLS_FIRST + i]).write_volatile(*d);
        }
    }
}

/// The `struct user_desc` of `set_thread_area` as Linux reads it: (entry, base, limit, flags).
/// Returns the descriptor (0 = an empty entry) or `None` for one Linux refuses too: 16-bit, a
/// conforming code segment, the 64-bit flag. Always DPL 3, never a system segment.
pub fn tls_descriptor(base: u32, limit: u32, flags: u32) -> Option<u64> {
    let seg_32bit = flags & 1;
    let contents = (flags >> 1) & 3;
    let read_exec_only = (flags >> 3) & 1;
    let limit_in_pages = (flags >> 4) & 1;
    let not_present = (flags >> 5) & 1;
    let useable = (flags >> 6) & 1;
    let lm = (flags >> 7) & 1;
    // LDT_empty / LDT_zero of Linux: the entry is cleared
    let empty = base == 0 && limit == 0 && contents == 0 && read_exec_only == 1 && seg_32bit == 0 && limit_in_pages == 0 && not_present == 1 && useable == 0;
    if empty || (base == 0 && limit == 0 && flags == 0) {
        return Some(0);
    }
    if seg_32bit == 0 || lm == 1 || (contents == 3 && not_present == 0) {
        return None;
    }
    let (base, limit) = (base as u64, limit as u64);
    let typ = ((read_exec_only ^ 1) << 1) | (contents << 2) | 1;
    let access = typ as u64 | 0x10 | (3 << 5) | (((not_present ^ 1) as u64) << 7);
    let gran = (useable as u64) | ((seg_32bit as u64) << 2) | ((limit_in_pages as u64) << 3);
    Some((limit & 0xffff) | ((base & 0xff_ffff) << 16) | (access << 40) | (((limit >> 16) & 0xf) << 48) | (gran << 52) | (((base >> 24) & 0xff) << 56))
}

/// The user's %ds, %es, %fs selectors (the kernel never loads them while it runs for a thread).
pub fn user_segs() -> [u16; 3] {
    let (ds, es, fs): (u16, u16, u16);
    // SAFETY: reading segment registers has no side effect.
    unsafe { asm!("mov {0:x}, ds", "mov {1:x}, es", "mov {2:x}, fs", out(reg) ds, out(reg) es, out(reg) fs, options(nomem, nostack, preserves_flags)) };
    [ds, es, fs]
}

/// Loads a thread's %ds, %es, %fs; a selector it may not have (see [`user_selector_ok`]) becomes 0.
///
/// # Safety
/// Ring 0, interrupts off, after [`set_tls`] wrote `tls` into this core's GDT (a TLS selector loads
/// that descriptor). The kernel itself addresses nothing through these registers.
// SAFETY: (contract) see `# Safety`; every selector loaded is null or names a present DPL-3 data or
// readable code segment of this core's GDT, so none of the loads can fault.
pub unsafe fn load_user_segs(segs: &[u16; 3], tls: &[u64; TLS_COUNT]) {
    let ok = |s: u16| if user_selector_ok(s, tls) { s } else { 0 };
    let (ds, es, fs) = (ok(segs[0]), ok(segs[1]), ok(segs[2]));
    asm!("mov ds, {0:x}", "mov es, {1:x}", "mov fs, {2:x}", in(reg) ds, in(reg) es, in(reg) fs, options(nostack, preserves_flags));
}

/// The selector a TLS entry has (`entry` 12..=14).
pub fn tls_selector(entry: usize) -> u16 {
    (entry * 8 + 3) as u16
}

/// Whether `sel` may stay in a user data segment register when the thread runs again: null, the user
/// data segment, the 32-bit code segment (readable) or one of the thread's present TLS entries.
pub fn user_selector_ok(sel: u16, tls: &[u64; TLS_COUNT]) -> bool {
    let idx = (sel >> 3) as usize;
    match sel {
        0 => true,
        s if s as u64 == UDATA || s as u64 == UCODE32 => true,
        s if s & 7 == 3 && (TLS_FIRST..TLS_FIRST + TLS_COUNT).contains(&idx) => tls[idx - TLS_FIRST] & (1 << 47) != 0,
        _ => false,
    }
}
