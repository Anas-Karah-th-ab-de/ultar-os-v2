//! What a kernel stop (`panik.rs`) says about where it happened.

use super::{ultar_trap_rust, TrapFrame};
use crate::arch;

/// Run-time address of [`ultar_trap_rust`]: with it an address of the running kernel is turned into
/// one of the built file.
pub fn anchor() -> u64 {
    ultar_trap_rust as *const () as usize as u64
}

/// After the stop message of a kernel exception: where the kernel image lies ([`anchor`]) and the values on the stack
/// that point into the kernel's code (the callers). Reads only mapped kernel stack: 64 words, never
/// across a page end beyond the first.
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

/// An exception in kernel mode that nothing catches: the kernel stop (`panik.rs`) with the exception line.
pub(super) fn kernel_fault(f: &TrapFrame, v: u64) -> ! {
    let cr2 = arch::cr2();
    crate::power::firmware_fehler();
    crate::panik::eintritt();
    crate::sprache::ausnahme_zeile(v, f.rip, f.rsp, Some(f.err), cr2);
    stop_details(f.rip, f.rsp);
    crate::panik::ende()
}
