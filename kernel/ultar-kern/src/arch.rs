//! x86_64: Ein-/Ausgabe-Ports, eigene GDT/IDT, Ausnahmebehandlung, Zeitmessung (TSC, an PIT geeicht).

use core::arch::asm;
use core::sync::atomic::{AtomicU64, Ordering};

mod cpu;
pub use cpu::{cli, inb, inl, kernel_cr3, outb, outl, rdmsr, stack_pointer, sti, wrmsr};

/// CR2: the address of the last page fault on this core.
pub fn cr2() -> u64 {
    let v: u64;
    // SAFETY: reading CR2 in ring 0 has no side effect.
    unsafe { core::arch::asm!("mov {}, cr2", out(reg) v, options(nomem, nostack)) };
    v
}

pub fn halt_forever() -> ! {
    loop {
        // SAFETY: masks interrupts and stops this core for good (only an NMI or INIT wakes it, and
        // the loop halts again); no memory is touched.
        unsafe { asm!("cli; hlt") };
    }
}

pub fn pause() {
    core::hint::spin_loop();
}

// ------------------------------------------------------------------ GDT

#[repr(C, packed)]
struct Dtr {
    limit: u16,
    base: u64,
}

#[repr(C, packed)]
struct Tss {
    _r0: u32,
    rsp: [u64; 3],
    _r1: u64,
    ist: [u64; 7],
    _r2: u64,
    _r3: u16,
    iomap: u16,
}

pub const MAXCPU: usize = 32;
// TSS, GDT, IDT und die Doppelfehler-Stapel liegen auf eigenen Seiten (`kpti::Eigen`): mit KPTI
// bildet die Benutzer-Sicht genau diese Seiten ab, ohne Nachbarn aus den Daten des Kerns.
static mut TSS: crate::kpti::Eigen<[Tss; MAXCPU]> = crate::kpti::Eigen([const { Tss { _r0: 0, rsp: [0; 3], _r1: 0, ist: [0; 7], _r2: 0, _r3: 0, iomap: 104 } }; MAXCPU]);
/// One GDT per core, laid out as Linux's (the selectors are what 32-bit Windows programs under Wine
/// expect, kern-wine.md): 0x08 kernel code, 0x10 kernel data, 0x23 user code 32 bit, 0x2b user data,
/// 0x33 user code 64 bit, 0x40 this core's TSS (16 bytes), 0x63/0x6b/0x73 the running thread's three
/// TLS entries (`set_thread_area`, written by [`set_tls`] at every switch).
static mut GDT: crate::kpti::Eigen<[[u64; GDT_LEN]; MAXCPU]> = crate::kpti::Eigen([[0; GDT_LEN]; MAXCPU]);
const GDT_LEN: usize = 16;
const GDT_TSS: usize = 8;
/// First GDT index of the TLS entries (as Linux: 12, 13, 14).
pub const TLS_FIRST: usize = 12;
pub const TLS_COUNT: usize = 3;
/// eigener Stapel für Doppelfehler (IST 1) je Kern, damit auch ein übergelaufener Stapel noch gemeldet wird
static mut DF_STACK: crate::kpti::Eigen<[[u8; 8192]; MAXCPU]> = crate::kpti::Eigen([[0; 8192]; MAXCPU]);

/// Die Seiten von TSS, GDT, IDT und Doppelfehler-Stapeln (Kern-Anteil der Benutzer-Sicht, `kpti.rs`).
pub fn eintritt_bereiche() -> [(u64, u64); 4] {
    // SAFETY: only the addresses of the statics are taken.
    unsafe {
        [
            crate::kpti::bereich(&*core::ptr::addr_of!(TSS)),
            crate::kpti::bereich(&*core::ptr::addr_of!(GDT)),
            crate::kpti::bereich(&*core::ptr::addr_of!(IDT)),
            crate::kpti::bereich(&*core::ptr::addr_of!(DF_STACK)),
        ]
    }
}

/// Stapel, den die CPU beim Wechsel aus Ring 3 lädt (TSS.RSP0) – mit KPTI der Eintrittsstapel des
/// Kerns `cpu`, sonst der Kernstapel des laufenden Fadens ([`set_kernel_stack`]).
pub fn set_rsp0(cpu: usize, top: u64) {
    // SAFETY: the TSS of `cpu` is written only by that core (or before it starts).
    unsafe { core::ptr::addr_of_mut!(TSS.0[cpu].rsp).write_unaligned([top, 0, 0]) };
}

/// TSS-Deskriptor für Kern `cpu` eintragen
///
/// # Safety
/// `cpu < MAXCPU`, called by core `cpu` itself (or by the boot core before `cpu` starts) – no other
/// core writes this TSS or these two GDT slots at the same time.
// SAFETY: (contract) the slots belong to `cpu` alone – see `# Safety`; only `addr_of!` reaches the statics.
unsafe fn set_tss(cpu: usize) {
    let tss_base = core::ptr::addr_of!(TSS.0[cpu]) as u64;
    let mut ist = [0u64; 7];
    ist[0] = (core::ptr::addr_of!(DF_STACK.0[cpu]) as u64 + 8192) & !63; // 64: XSAVE area of a frame from ring 3
    core::ptr::addr_of_mut!(TSS.0[cpu].ist).write_unaligned(ist);
    let lim = (core::mem::size_of::<Tss>() - 1) as u64;
    GDT.0[cpu][GDT_TSS] = (lim & 0xffff) | ((tss_base & 0xffffff) << 16) | (0x89u64 << 40) | (((lim >> 16) & 0xf) << 48) | (((tss_base >> 24) & 0xff) << 56);
    GDT.0[cpu][GDT_TSS + 1] = tss_base >> 32;
}

/// TSS des Kerns `cpu` laden (Selektor 0x40 in seiner eigenen GDT)
///
/// # Safety
/// As for `set_tss`, on core `cpu` itself after `load_gdt_ap` (`ltr` needs the GDT that holds it).
// SAFETY: (contract) see `# Safety`; `ltr` marks the descriptor busy, so it is loaded once per core.
pub unsafe fn load_tss(cpu: usize) {
    set_tss(cpu);
    let sel = (GDT_TSS * 8) as u16;
    asm!("ltr ax", in("ax") sel);
}

pub const KCODE: u16 = 0x08;
/// User code in compatibility mode (32 bit) – the selector Wine hard-codes for 32-bit Windows code.
pub const UCODE32: u64 = 0x20 | 3;
pub const UDATA: u64 = 0x28 | 3;
pub const UCODE: u64 = 0x30 | 3;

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

/// Kernstapel für Unterbrechungen aus Benutzerprogrammen (Ring 3 → 0)
pub fn set_kernel_stack(top: u64) {
    // mit KPTI bleibt TSS.RSP0 auf dem Eintrittsstapel; der Einsprung zieht auf `percpu.kstack_top` um
    if crate::kpti::an() {
        return;
    }
    set_rsp0(crate::percpu::id(), top);
}

/// GDT (ohne TSS) erneut laden – für weitere Prozessorkerne
///
/// # Safety
/// Ring 0 with interrupts off, after `init_gdt` filled entries 1–6 of every core: the far return
/// reloads CS with 0x08 and the data segments with 0x10, which must be the kernel's flat code and
/// data segments. `cpu` is the calling core (its own GDT).
// SAFETY: (contract) see `# Safety`; `dtr` lives on the stack across `lgdt`, the GDT is a static.
pub unsafe fn load_gdt_ap(cpu: usize) {
    let dtr = Dtr { limit: (GDT_LEN * 8 - 1) as u16, base: core::ptr::addr_of!(GDT.0[cpu]) as u64 };
    asm!(
        "lgdt [{d}]",
        "push 0x08",
        "lea {t}, [rip + 2f]",
        "push {t}",
        "retfq",
        "2:",
        "mov ax, 0x10",
        "mov ds, ax", "mov es, ax", "mov ss, ax", "mov fs, ax",
        d = in(reg) &dtr, t = out(reg) _, out("ax") _,
    );
}

/// Loads the kernel's IDT on this core.
///
/// # Safety
/// Ring 0, after `init_idt` filled the gates on the boot core (an empty gate would triple-fault).
// SAFETY: (contract) see `# Safety`; the IDT is a static, `dtr` lives across `lidt`.
pub unsafe fn load_idt_ap() {
    let dtr = Dtr { limit: (core::mem::size_of::<[Gate; 256]>() - 1) as u16, base: core::ptr::addr_of!(IDT) as u64 };
    asm!("lidt [{}]", in(reg) &dtr);
}

/// Fills the GDT and loads it and the boot core's TSS.
///
/// # Safety
/// Once, on the boot core, with interrupts off and before any other core starts (no one else
/// reads or writes `GDT` then).
// SAFETY: (contract) sole user of `GDT` – see `# Safety`.
pub unsafe fn init_gdt() {
    for g in (*core::ptr::addr_of_mut!(GDT)).0.iter_mut() {
        g[0] = 0;
        g[1] = 0x00af9a000000ffff; // Kern-Code 64 Bit
        g[2] = 0x00cf92000000ffff; // Kern-Daten
        g[3] = 0;
        g[4] = 0x00cffa000000ffff; // Benutzer-Code 32 Bit (0x23, Kompatibilitätsmodus)
        g[5] = 0x00cff2000000ffff; // Benutzer-Daten (0x2b)
        g[6] = 0x00affa000000ffff; // Benutzer-Code 64 Bit (0x33)
        // 8/9: TSS dieses Kerns, 12–14: TLS des laufenden Fadens
    }
    load_gdt_ap(0);
    load_tss(0);
}

// ------------------------------------------------------------------ IDT

#[repr(C)]
#[derive(Clone, Copy)]
struct Gate {
    off0: u16,
    sel: u16,
    ist: u8,
    attr: u8,
    off1: u16,
    off2: u32,
    zero: u32,
}

static mut IDT: crate::kpti::Eigen<[Gate; 256]> = crate::kpti::Eigen([Gate { off0: 0, sel: 0, ist: 0, attr: 0, off1: 0, off2: 0, zero: 0 }; 256]);

#[repr(C)]
pub struct Frame {
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub rsp: u64,
    pub ss: u64,
}

pub fn set_gate(i: usize, h: u64) {
    set(i, h, 0)
}

/// A gate ring 3 may raise with `int` (DPL 3): only `int 0x80`.
pub fn set_user_gate(i: usize, h: u64) {
    set(i, h, 0);
    // SAFETY: as in `set` – start-up on the boot core; only the attribute byte changes (DPL 3).
    unsafe { IDT.0[i].attr = 0xee };
}

fn set(i: usize, h: u64, ist: u8) {
    // SAFETY: `i` indexes the 256 gates (bounds-checked); gates are only written at start-up on the
    // boot core (`init_idt`, `trap::init`) before other cores load the IDT, and no reference to
    // `IDT` outlives the store.
    unsafe {
        IDT.0[i] = Gate { off0: h as u16, sel: KCODE, ist, attr: 0x8e, off1: (h >> 16) as u16, off2: (h >> 32) as u32, zero: 0 };
    }
}

fn fault(v: u64, f: &Frame, code: Option<u64>) -> ! {
    let cr2 = cr2();
    crate::power::firmware_fehler();
    crate::panik::eintritt();
    crate::sprache::ausnahme_zeile(v, f.rip, f.rsp, code, cr2);
    if crate::paging::is_guard(cr2) || crate::paging::is_guard(f.rsp.wrapping_sub(8)) {
        crate::kprintln!("{}", crate::msg::KSTACK_OVERRUN);
    }
    crate::trap::stop_details(f.rip, f.rsp);
    crate::panik::ende()
}

macro_rules! handler {
    ($n:ident, $txt:expr) => {
        extern "x86-interrupt" fn $n(f: Frame) {
            fault($txt, &f, None)
        }
    };
    ($n:ident, $txt:expr, code) => {
        extern "x86-interrupt" fn $n(f: Frame, c: u64) {
            fault($txt, &f, Some(c))
        }
    };
}
handler!(e_de, 0);
handler!(e_ud, 6);
handler!(e_nm, 7);

/// Doppelfehler: der Einsprung `ultar_doppelfehler_eintritt` (trap.rs/kpti.rs, auf dem IST-Stapel) hat mit
/// KPTI schon auf die Kern-Sicht umgeschaltet.
#[no_mangle]
extern "x86-interrupt" fn ultar_doppelfehler(f: Frame, c: u64) {
    fault(8, &f, Some(c))
}
handler!(e_ts, 10, code);
handler!(e_np, 11, code);
handler!(e_ss, 12, code);
handler!(e_gp, 13, code);
handler!(e_pf, 14, code);
handler!(e_mf, 16);
handler!(e_ac, 17, code);
handler!(e_xm, 19);

extern "x86-interrupt" fn e_bp(_f: Frame) {
    crate::kprintln!("[kern] Haltepunkt");
}

/// Fills the exception gates, loads the IDT and masks the 8259.
///
/// # Safety
/// Once, on the boot core, with interrupts off, after `init_gdt` (the gates name selector 0x08 and
/// IST 1 of the boot core's TSS).
// SAFETY: (contract) see `# Safety`; the handlers are `extern "x86-interrupt"` functions.
pub unsafe fn init_idt() {
    set(0, e_de as *const () as u64, 0);
    set(3, e_bp as *const () as u64, 0);
    set(6, e_ud as *const () as u64, 0);
    set(7, e_nm as *const () as u64, 0);
    set(8, crate::kpti::doppelfehler_eintritt(), 1);
    set(10, e_ts as *const () as u64, 0);
    set(11, e_np as *const () as u64, 0);
    set(12, e_ss as *const () as u64, 0);
    set(13, e_gp as *const () as u64, 0);
    set(14, e_pf as *const () as u64, 0);
    set(16, e_mf as *const () as u64, 0);
    set(17, e_ac as *const () as u64, 0);
    set(19, e_xm as *const () as u64, 0);
    let dtr = Dtr { limit: (core::mem::size_of::<[Gate; 256]>() - 1) as u16, base: core::ptr::addr_of!(IDT) as u64 };
    asm!("lidt [{}]", in(reg) &dtr);
    // alten 8259-Interruptcontroller stumm schalten (wir arbeiten mit Abfrage; APIC folgt)
    outb(0x21, 0xff);
    outb(0xa1, 0xff);
}

// ------------------------------------------------------------------ Zeit

static TSC_KHZ: AtomicU64 = AtomicU64::new(0);
static TSC_START: AtomicU64 = AtomicU64::new(0);

#[inline]
pub fn rdtsc() -> u64 {
    // SAFETY: `rdtsc` only reads the time stamp counter (CR4.TSD is never set by this kernel).
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// TSC-Takt in kHz, wie ihn der Prozessor selbst nennt (CPUID 0x15 TSC/Quarz-Verhältnis, sonst 0x16 Grundtakt).
/// Moderne Intel-Rechner (z. B. Core Ultra / Arrow Lake) schalten den alten PIT oft ab – dann wäre die PIT-Eichung falsch.
fn tsc_khz_cpuid() -> u64 {
    use core::arch::x86_64::__cpuid;
    let max = __cpuid(0).eax;
    if max < 0x15 {
        return 0;
    }
    let r = __cpuid(0x15);
    if r.eax == 0 || r.ebx == 0 {
        return 0;
    }
    let quarz = r.ecx as u64;
    if quarz == 0 && max >= 0x16 {
        // Quarz unbekannt: aus dem Grundtakt zurückrechnen
        let basis_mhz = __cpuid(0x16).eax as u64 & 0xffff;
        if basis_mhz != 0 {
            return basis_mhz * 1000;
        }
    }
    quarz * r.ebx as u64 / r.eax as u64 / 1000
}

/// TSC eichen: zuerst laut Prozessor (CPUID), sonst an PIT-Kanal 2 (10 ms Fenster), zuletzt Grundtakt
///
/// # Safety
/// As for `calibrate_tsc_pit`.
// SAFETY: (contract) see `# Safety`.
pub unsafe fn calibrate_tsc() {
    let khz = tsc_khz_cpuid();
    if (100_000..20_000_000).contains(&khz) {
        TSC_KHZ.store(khz, Ordering::Relaxed);
        TSC_START.store(rdtsc(), Ordering::Relaxed);
        TSC_QUELLE.store(1, Ordering::Relaxed);
        return;
    }
    calibrate_tsc_pit();
}

/// 0 = PIT, 1 = CPUID, 2 = Grundtakt (PIT lief nicht)
pub static TSC_QUELLE: AtomicU64 = AtomicU64::new(0);

/// # Safety
/// Once at start-up on the boot core, before anything else drives the PIT or port 0x61 (speaker gate).
// SAFETY: (contract) the PIT ports 0x42/0x43 and 0x61 are the kernel's alone then – see `# Safety`.
unsafe fn calibrate_tsc_pit() {
    // Kanal 2, Modus 0, 1193182 Hz / 100 = 11932 Takte = 10 ms
    let gate = inb(0x61);
    outb(0x61, (gate & !0x02) | 0x01);
    outb(0x43, 0b1011_0000);
    let count: u16 = 11932;
    outb(0x42, count as u8);
    outb(0x42, (count >> 8) as u8);
    let t0 = rdtsc();
    let mut guard = 0u64;
    while inb(0x61) & 0x20 == 0 {
        guard += 1;
        if guard > 50_000_000 {
            break;
        }
    }
    let t1 = rdtsc();
    let mut khz = ((t1 - t0) / 10).max(1000);
    if guard > 50_000_000 {
        // PIT zählt nicht (abgeschaltet): Grundtakt des Prozessors nehmen, sonst 2 GHz annehmen
        let max = core::arch::x86_64::__cpuid(0).eax;
        let basis = if max >= 0x16 { core::arch::x86_64::__cpuid(0x16).eax as u64 & 0xffff } else { 0 };
        khz = if basis != 0 { basis * 1000 } else { 2_000_000 };
        TSC_QUELLE.store(2, Ordering::Relaxed);
    }
    TSC_KHZ.store(khz, Ordering::Relaxed);
    TSC_START.store(rdtsc(), Ordering::Relaxed);
}

pub fn tsc_khz() -> u64 {
    TSC_KHZ.load(Ordering::Relaxed).max(1)
}

/// Millisekunden seit Kernstart
pub fn uptime_ms() -> u64 {
    (rdtsc() - TSC_START.load(Ordering::Relaxed)) / tsc_khz()
}

/// Nanosekunden seit Kernstart
pub fn uptime_ns() -> u64 {
    let t = rdtsc() - TSC_START.load(Ordering::Relaxed);
    (t as u128 * 1_000_000 / tsc_khz() as u128) as u64
}

pub fn sleep_us(us: u64) {
    let end = rdtsc() + us * tsc_khz() / 1000;
    while rdtsc() < end {
        pause();
    }
}

/// CPU-Name über CPUID
pub fn cpu_name(out: &mut [u8; 48]) -> &str {
    for (i, leaf) in [0x8000_0002u32, 0x8000_0003, 0x8000_0004].iter().enumerate() {
        let r = core::arch::x86_64::__cpuid(*leaf);
        for (j, v) in [r.eax, r.ebx, r.ecx, r.edx].iter().enumerate() {
            out[i * 16 + j * 4..i * 16 + j * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    let n = out.iter().position(|&b| b == 0).unwrap_or(48);
    core::str::from_utf8(&out[..n]).unwrap_or("?").trim()
}

/// Neustart über den Reset-Port des Chipsatzes (Rückfall, wenn die Firmware nicht mag)
#[allow(dead_code)] // nothing uses it yet; kept, see docs/OFFEN-WARNUNGEN.md
pub fn reboot_hw() -> ! {
    // SAFETY: 0xCF9 (chipset reset control) and 0x64 command 0xFE (8042 pulse reset) restart the
    // machine; that is the purpose of this function and nothing after it needs memory.
    unsafe {
        outb(0xcf9, 0x02);
        outb(0xcf9, 0x06);
        outb(0x64, 0xfe);
    }
    halt_forever()
}

// ------------------------------------------------------------------ Härtung und Zufall

/// XSAVE-Zustände für Programme einschalten (jeder Kern): CR4.OSXSAVE und XCR0 = x87 | SSE | AVX, soweit der
/// Prozessor sie kann und der Bereich in `trap::FX_SIZE` passt. Danach melden CPUID und `xgetbv` den Programmen
/// AVX als nutzbar (glibc, Graviola, llama.cpp), und die Einstiege in `trap.rs` sichern die YMM-Register mit.
/// Der erste Kern entscheidet; weitere Kerne folgen derselben Wahl.
// SAFETY: only at the start of a core (ring 0, before programs run on it): CR4.OSXSAVE and XCR0 are set
// only to bits CPUID reports, and the trap entries switch to xsave64 only after XCR0 holds x87|SSE.
pub unsafe fn xsave_an() {
    use core::sync::atomic::Ordering::SeqCst;
    let l1 = core::arch::x86_64::__cpuid(1);
    let (xsave, avx) = (l1.ecx & (1 << 26) != 0, l1.ecx & (1 << 28) != 0);
    // 0 = noch nicht entschieden, 1 = aus (fxsave), 2 = an
    static WAHL: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
    static MASKE: AtomicU64 = AtomicU64::new(0);
    if !xsave || WAHL.load(SeqCst) == 1 {
        WAHL.store(1, SeqCst);
        return;
    }
    let mut cr4: u64;
    core::arch::asm!("mov {}, cr4", out(reg) cr4);
    core::arch::asm!("mov cr4, {}", in(reg) cr4 | (1 << 18));
    let mask = match MASKE.load(SeqCst) {
        0 => {
            let want = if avx { 0x7 } else { 0x3 };
            let can = core::arch::x86_64::__cpuid_count(0xd, 0).eax as u64;
            want & can
        }
        m => m,
    };
    core::arch::asm!("xsetbv", in("ecx") 0u32, in("eax") mask as u32, in("edx") (mask >> 32) as u32);
    // Größe des Standardformats für die eingeschalteten Zustände
    let size = core::arch::x86_64::__cpuid_count(0xd, 0).ebx as usize;
    if WAHL.load(SeqCst) == 0 {
        if mask & 3 != 3 || size > crate::trap::FX_SIZE {
            core::arch::asm!("xsetbv", in("ecx") 0u32, in("eax") 3u32, in("edx") 0u32);
            core::arch::asm!("mov cr4, {}", in(reg) cr4 & !(1 << 18));
            WAHL.store(1, SeqCst);
            return;
        }
        MASKE.store(mask, SeqCst);
        WAHL.store(2, SeqCst);
        crate::trap::ULTAR_XSAVE_ON.store(1, SeqCst);
    }
}

/// Bits von XCR0, die Programme sichern lassen (0 = XSAVE aus).
pub fn xcr0() -> u64 {
    if crate::trap::ULTAR_XSAVE_ON.load(core::sync::atomic::Ordering::Relaxed) == 0 {
        return 0;
    }
    let (lo, hi): (u32, u32);
    // SAFETY: xgetbv(0) only reads XCR0; CR4.OSXSAVE is on (ULTAR_XSAVE_ON is set only after that).
    unsafe { core::arch::asm!("xgetbv", in("ecx") 0u32, out("eax") lo, out("edx") hi) };
    (lo as u64) | ((hi as u64) << 32)
}

/// Schutzbits des Prozessors setzen (falls vorhanden): SMEP (Kern führt nie Benutzercode aus),
/// SMAP (Kern liest/schreibt Benutzerspeicher nie direkt – nur über die Seitentabelle des Prozesses),
/// UMIP (Programme lesen keine Deskriptortabellen aus). Liefert die gesetzten Namen.
/// Dazu die Gegenmaßnahmen gegen Seitenkanäle, die dieser Prozessor braucht (`cpuschutz.rs`).
///
/// # Safety
/// As for [`xsave_an`]: at the start of a core in ring 0, before programs run on it.
// SAFETY: (contract) see `# Safety`; the CR4/MSR bits set are only those CPUID reports.
pub unsafe fn haerten() -> &'static str {
    let e = crate::cpuschutz::anwenden();
    let (smep, smap, umip) = (e.smep, e.smap, e.umip);
    xsave_an();
    let name = match (smep, smap, umip) {
        (true, true, true) => "SMEP SMAP UMIP",
        (true, true, false) => "SMEP SMAP",
        (true, false, _) => "SMEP",
        _ => "–",
    };
    *SCHUTZ.lock() = name;
    name
}

/// Belegt die Speichertyp-Tabelle des Prozessors (IA32_PAT) wie Linux: Eintrag 1 (nur PWT gesetzt)
/// wird write-combining, die übrigen behalten ihre Bedeutung (0 und 4 write-back, 3 und 7 uncached,
/// PCD|PWT bleibt also uncached). Für Grafikpuffer, die an den Caches vorbei geschrieben werden.
/// Auf jedem Kern einmal beim Start, vor der ersten solchen Abbildung.
///
/// # Safety
/// Ring 0 on a core with PAT (every x86_64 processor has it), before the first write-combining
/// mapping; entries 0, 3, 4, 7 keep their power-on meaning, so existing mappings keep their type.
// SAFETY: (contract) see `# Safety`; `wbinvd` and the CR3 reload only flush caches and the TLB.
pub unsafe fn pat_setzen() {
    const IA32_PAT: u32 = 0x277;
    const LINUX_PAT: u64 = 0x0007_0506_0007_0106;
    crate::paging::wrmsr(IA32_PAT, LINUX_PAT);
    // neue Typen gelten erst nach Leeren der Caches und der Übersetzungen
    core::arch::asm!("wbinvd");
    let cr3: u64;
    core::arch::asm!("mov {}, cr3", out(reg) cr3);
    core::arch::asm!("mov cr3, {}", in(reg) cr3);
}

/// Highest performance this core asked for through HWP (0 = the processor has no HWP).
pub static HWP_MAX: AtomicU64 = AtomicU64::new(0);

/// Lets the core choose its own speed up to its highest (Intel HWP, "Speed Shift"), on each core once
/// at its start: without it a core stays at the speed the firmware left it at – on server3 far below
/// what it can do. Only when CPUID reports HWP (a virtual machine does not): IA32_PM_ENABLE, then
/// IA32_HWP_REQUEST with the range from IA32_HWP_CAPABILITIES and the preference "performance".
// SAFETY: only at the start of a core in ring 0; the three MSRs exist when CPUID.06H:EAX bit 7 is set.
pub unsafe fn hwp_an() {
    if core::arch::x86_64::__cpuid(0).eax < 6 {
        return;
    }
    let l6 = core::arch::x86_64::__cpuid(6).eax;
    if l6 & (1 << 7) == 0 {
        return;
    }
    const IA32_PM_ENABLE: u32 = 0x770;
    const IA32_HWP_CAPABILITIES: u32 = 0x771;
    const IA32_HWP_REQUEST: u32 = 0x774;
    crate::paging::wrmsr(IA32_PM_ENABLE, 1);
    let caps = crate::paging::rdmsr(IA32_HWP_CAPABILITIES);
    let (highest, lowest) = (caps & 0xff, (caps >> 24) & 0xff);
    // minimum = lowest, maximum = highest, desired = 0 (the processor decides), energy preference 0
    // = performance (only where CPUID reports that field: bit 10)
    crate::paging::wrmsr(IA32_HWP_REQUEST, lowest | (highest << 8));
    HWP_MAX.fetch_max(highest, Ordering::Relaxed);
}

/// gesetzte Prozessor-Schutzbits (für Anzeige und /proc/ultar/sicherheit)
pub static SCHUTZ: spin::Mutex<&'static str> = spin::Mutex::new("–");

/// Zufallszahl aus dem Kern-Zufallsdienst (`zufall.rs`: ChaCha20-DRBG, gesät aus RDSEED/RDRAND,
/// Jitter und virtio-rng). Für TCP-Folgenummern, Ports, Schlüssel und Tokens – kein schwacher
/// Ersatz mehr, wenn RDRAND fehlt.
pub fn zufall() -> u64 {
    crate::zufall::u64()
}

/// Zufall von außen (virtio-rng, Hardware-Quellen) in den Vorrat mischen; `v` zählt mit 64 Bit
/// Entropie (die Quelle bürgt dafür, s. `zufall::mischen` für eine eigene Gewichtung).
pub fn zufall_mischen(v: u64) {
    crate::zufall::mischen(&v.to_le_bytes(), 64, true);
}
