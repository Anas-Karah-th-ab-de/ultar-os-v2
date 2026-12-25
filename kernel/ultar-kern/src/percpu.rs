//! Daten je Prozessorkern, erreichbar über GS (im Kern: GS_BASE = eigener Eintrag; im Benutzermodus per
//! `swapgs` getauscht). Feste Versätze werden vom Einsprung für `syscall` benutzt.

use crate::arch::MAXCPU;
use crate::paging::wrmsr;

/// Der Weg zurück in die Benutzer-Sicht (KPTI, trap.rs).
#[repr(C)]
pub struct Umschalten {
    /// 88: Ende des Eintrittsstapels dieses Kerns (TSS.RSP0; der Rücksprung legt den
    /// `iretq`-Rahmen dorthin, bevor er auf die Benutzer-Sicht umschaltet)
    pub eintritt_top: u64,
    /// 96: mit PCID: die Übersetzungen der Benutzer-Kennung sind veraltet – der nächste
    /// Rücksprung lädt CR3 ohne NOFLUSH (nach Wechsel des Adressraums, Shootdown, `invlpg`)
    pub benutzer_flush: u64,
}

#[repr(C)]
pub struct PerCpu {
    /// 0: Benutzerstapel beim `syscall`
    pub user_rsp: u64,
    /// 8: Kernstapel des laufenden Fadens
    pub kstack_top: u64,
    /// 16: laufender Faden (0 = keiner)
    pub current: u64,
    /// 24: gesicherter Stapel des Planers
    pub sched_ctx: u64,
    /// 32: Kernnummer
    pub id: u64,
    /// 40: Selbstverweis
    pub this: u64,
    /// 48: Rücksprungadresse des laufenden Systemaufrufs (Fristen von poll & Co.)
    pub sys_rip: u64,
    /// 56: resource group that allocations on this processor are charged to (see heap.rs)
    pub charge: u64,
    /// 64: nesting depth of `heap::fallible` (requests may be refused by policy)
    pub fallible: u64,
    /// 72: reason of the last refused request + 1 (0 = none) since the system call began
    pub denied: u64,
    /// 80: error number a lower layer wants the running system call to report (0 = none)
    pub errno: u64,
    /// 88 und 96
    pub kpti: Umschalten,
    /// 104: a system call of a process marked for allocation failure injection is running
    /// (`zuteilfehler.rs`, only from the kernel console); 0 = never inject
    pub zuteilfehler: u64,
    /// 112: nesting depth of `heap::undo` (an undo of a half-made change: nothing is refused)
    pub undo: u64,
    /// 120: der geladene Adressraum hat eine eigene Benutzer-Sicht (`kpti::geladen`): der Rücksprung schaltet um
    pub sicht: u64,
}

// Liegt auf eigenen Seiten: mit KPTI liest `ultar_syscall` hier (über GS), noch bevor die
// Kern-Sicht geladen ist. Nichts hier ist geheim (Zeiger auf Kernstapel, Nummern).
pub static mut CPUS: crate::kpti::Eigen<[PerCpu; MAXCPU]> = crate::kpti::Eigen([const { PerCpu { user_rsp: 0, kstack_top: 0, current: 0, sched_ctx: 0, id: 0, this: 0, sys_rip: 0, charge: 0, fallible: 0, denied: 0, errno: 0, kpti: Umschalten { eintritt_top: 0, benutzer_flush: 0 }, zuteilfehler: 0, undo: 0, sicht: 0 } }; MAXCPU]);

const _: () = assert!(core::mem::offset_of!(PerCpu, kstack_top) == 8 && core::mem::offset_of!(PerCpu, kpti.eintritt_top) == 88 && core::mem::offset_of!(PerCpu, kpti.benutzer_flush) == 96 && core::mem::offset_of!(PerCpu, sicht) == 120);

/// Die Seiten der Daten je Kern (Kern-Anteil der Benutzer-Sicht).
pub fn bereich() -> (u64, u64) {
    // SAFETY: only the address of the static is taken.
    crate::kpti::bereich(unsafe { &*core::ptr::addr_of!(CPUS) })
}
static READY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// GS_BASE auf den Eintrag des Kerns setzen
///
/// # Safety
/// Once per core, by that core at its start (interrupts off), with `cpu < MAXCPU` a slot no other
/// core uses; before anything on this core calls [`me`] through GS.
// SAFETY: (contract) see `# Safety`; the slot is reached by raw pointer, no reference outlives it.
pub unsafe fn init(cpu: usize) {
    let p = core::ptr::addr_of_mut!(CPUS.0[cpu]);
    (*p).id = cpu as u64;
    (*p).this = p as u64;
    (*p).kpti.eintritt_top = crate::kpti::eintritt_top(cpu);
    wrmsr(0xC000_0101, p as u64); // GS_BASE
    wrmsr(0xC000_0102, 0); // KERNEL_GS_BASE (Benutzerwert)
    READY.store(true, core::sync::atomic::Ordering::Relaxed);
}

#[inline]
pub fn me() -> &'static mut PerCpu {
    // SAFETY: GS_BASE points at this core's own slot (`init`; before it only the boot core runs and
    // takes slot 0), which only this core uses. By convention (not checked by the compiler) callers
    // use the reference for one access and do not keep it across a call that calls `me` again.
    unsafe {
        if !READY.load(core::sync::atomic::Ordering::Relaxed) {
            return &mut *core::ptr::addr_of_mut!(CPUS.0[0]);
        }
        let p: u64;
        core::arch::asm!("mov {}, gs:[40]", out(reg) p, options(nostack, readonly, preserves_flags));
        &mut *(p as *mut PerCpu)
    }
}

#[inline]
pub fn id() -> usize {
    me().id as usize
}
