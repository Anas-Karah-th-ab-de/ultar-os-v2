//! Prozessor-Schutz gegen Seitenkanäle und Kernzugriffe aus dem Benutzermodus: misst beim Start, was
//! der Prozessor kann und wofür er sich als nicht anfällig meldet (CPUID, `IA32_ARCH_CAPABILITIES`),
//! lässt die reine Entscheidung (`ultar_cpu_schutz::entscheiden`, auf dem Host getestet) wählen und
//! schaltet je Kern nur das Nötige ein:
//!
//! * CR4.SMEP/SMAP/UMIP, CR0.WP (NX setzt `paging::init`);
//! * `IA32_SPEC_CTRL`: eIBRS (+ BHI_DIS_S) einmal je Kern, oder altes IBRS beim Eintritt (Merker
//!   `ULTAR_IBRS_EIN` für `trap.rs`); AMD AutoIBRS über EFER;
//! * `clac` beim Eintritt aus dem Benutzermodus (`ULTAR_SMAP_ON`), `verw` vor dem Rücksprung
//!   (`kpti::ULTAR_KPTI`, Merker auf eigener Seite), `lfence` nach `swapgs` (immer);
//! * KPTI (getrennte Benutzer-Seitentabellen, `kpti.rs`), wenn die CPU es braucht oder der
//!   Startschalter es erzwingt;
//! * beim Wechsel des Adressraums [`wechsel`]: RSB füllen, IBPB bei anderer uid oder anderen Rechten;
//! * je Faden SSBD/STIBP auf Anforderung (`prctl` `PR_SET_SPECULATION_CTRL`, Logik in
//!   `ultar_cpu_schutz::spek`): beim Fortsetzen [`spek_anwenden`], gesetzt über [`spek_prctl`].
//!
//! Was die CPU braucht und der Kern nicht hat, steht laut als „UNGESCHUETZT“ in
//! `/proc/ultar/cpu-schutz` ([`text`]) und im Startprotokoll.

use core::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use ultar_cpu_schutz::{Entscheidung, Faehigkeiten, Hersteller, V2Modus};

/// `clac` beim Eintritt aus dem Benutzermodus (SMAP ist an; ohne SMAP wäre `clac` ein #UD).
#[no_mangle]
pub static ULTAR_SMAP_ON: AtomicU8 = AtomicU8::new(0);
/// Altes IBRS: `SPEC_CTRL` beim Eintritt auf [`ULTAR_SPEC_KERN`], beim Rücksprung auf [`ULTAR_SPEC_USER`].
#[no_mangle]
pub static ULTAR_IBRS_EIN: AtomicU8 = AtomicU8::new(0);
#[no_mangle]
pub static ULTAR_SPEC_KERN: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
pub static ULTAR_SPEC_USER: AtomicU32 = AtomicU32::new(0);
/// IBPB bei jedem Eintritt aus dem Benutzermodus (`trap.rs`; AMD Retbleed/SRSO ohne `SRSO_NO`).
#[no_mangle]
pub static ULTAR_IBPB_EIN: AtomicU8 = AtomicU8::new(0);
/// BHI-Löschschleife bei jedem Eintritt aus dem Benutzermodus (`trap.rs` ruft [`ultar_bhb_loeschen`];
/// eIBRS ohne `BHI_DIS_S`).
#[no_mangle]
pub static ULTAR_BHI_SCHLEIFE: AtomicU8 = AtomicU8::new(0);

// Überschreibt den Sprungverlauf (Branch History Buffer) mit einer festen Folge von Aufrufen und
// Sprüngen, bevor der Kern einen indirekten Sprung macht – Intels Software-Folge gegen BHI für CPUs mit
// eIBRS ohne BHI_DIS_S (Linux `clear_bhb_loop`, „lange“ Folge 12 × 7 für Alder Lake und neuer, deckt die
// kurze 5 × 5 ein). Ändert nur eax, ecx und die Flags; der Eintritt in trap.rs hat sie gesichert.
core::arch::global_asm!(
    ".global ultar_bhb_loeschen",
    ".balign 64",
    "ultar_bhb_loeschen:",
    "push rbp",
    "mov rbp, rsp",
    "mov ecx, 12",
    "call 81f",
    "jmp 85f",
    ".balign 64, 0xcc",
    "81: call 82f",
    "ret",
    ".balign 64, 0xcc",
    "82: mov eax, 7",
    "83: jmp 84f",
    "nop",
    "84: sub eax, 1",
    "jnz 83b",
    "sub ecx, 1",
    "jnz 81b",
    "ret",
    "85: lfence",
    "pop rbp",
    "ret",
);

const IA32_SPEC_CTRL: u32 = 0x48;
const IA32_PRED_CMD: u32 = 0x49;
const IA32_ARCH_CAPABILITIES: u32 = 0x10a;
const IA32_MCU_OPT_CTRL: u32 = 0x123;
const EFER: u32 = 0xC000_0080;
const EFER_AUTOIBRS: u64 = 1 << 21;

static WAHL: spin::Once<(Faehigkeiten, Entscheidung, [u8; 12])> = spin::Once::new();
/// je Kern: Gruppe (tgid) und Rechte-Schlüssel des zuletzt fortgesetzten Prozesses
static LETZTE_GRUPPE: [AtomicU64; crate::arch::MAXCPU] = [const { AtomicU64::new(0) }; crate::arch::MAXCPU];
static LETZTER_SCHLUESSEL: [AtomicU64; crate::arch::MAXCPU] = [const { AtomicU64::new(u64::MAX) }; crate::arch::MAXCPU];
static IBPB_ZAHL: AtomicU64 = AtomicU64::new(0);
/// je Kern: der zuletzt geschriebene `SPEC_CTRL`-Wert für Fäden (`u64::MAX`: noch keiner)
static LETZTER_SPEC: [AtomicU64; crate::arch::MAXCPU] = [const { AtomicU64::new(u64::MAX) }; crate::arch::MAXCPU];
/// 1: der Kern schreibt `SPEC_CTRL` je Faden (eine Art ist steuerbar, das MSR gibt es); gesetzt in [`anwenden`]
static SPEK_JE_FADEN: AtomicU8 = AtomicU8::new(0);

/// Fähigkeiten dieses Kerns messen (CPUID, MSRs nur, wenn CPUID sie meldet).
fn messen() -> (Faehigkeiten, [u8; 12]) {
    use core::arch::x86_64::{__cpuid, __cpuid_count};
    let l0 = __cpuid(0);
    let mut name = [0u8; 12];
    name[0..4].copy_from_slice(&l0.ebx.to_le_bytes());
    name[4..8].copy_from_slice(&l0.edx.to_le_bytes());
    name[8..12].copy_from_slice(&l0.ecx.to_le_bytes());
    let hersteller = match &name {
        b"GenuineIntel" => Hersteller::Intel,
        b"AuthenticAMD" | b"HygonGenuine" => Hersteller::Amd,
        _ => Hersteller::Andere,
    };
    let l1 = __cpuid(1);
    let (l7, l7_2) = if l0.eax >= 7 {
        let l7 = __cpuid_count(7, 0);
        let l7_2 = if l7.eax >= 2 { __cpuid_count(7, 2).edx } else { 0 };
        (l7, l7_2)
    } else {
        (core::arch::x86_64::CpuidResult { eax: 0, ebx: 0, ecx: 0, edx: 0 }, 0)
    };
    let ext = __cpuid(0x8000_0000).eax;
    let e1 = if ext >= 0x8000_0001 { __cpuid(0x8000_0001).edx } else { 0 };
    let e8 = if ext >= 0x8000_0008 { __cpuid(0x8000_0008).ebx } else { 0 };
    let e21 = if ext >= 0x8000_0021 { __cpuid(0x8000_0021).eax } else { 0 };
    let amd = hersteller == Hersteller::Amd;
    let b = |r: u32, n: u32| r & (1 << n) != 0;
    // SAFETY: MSR 0x10A exists when CPUID.7.0:EDX[29] says so; ring 0.
    let arch_cap = if b(l7.edx, 29) { Some(unsafe { crate::paging::rdmsr(IA32_ARCH_CAPABILITIES) }) } else { None };
    let gds_ctrl = arch_cap.unwrap_or(0) & ultar_cpu_schutz::arch_cap::GDS_CTRL != 0;
    // SAFETY: MSR 0x123 exists when ARCH_CAPABILITIES.GDS_CTRL says so.
    let mcu_opt_ctrl = if gds_ctrl { Some(unsafe { crate::paging::rdmsr(IA32_MCU_OPT_CTRL) }) } else { None };
    let f = Faehigkeiten {
        hersteller,
        hypervisor: b(l1.ecx, 31),
        smep: b(l7.ebx, 7),
        smap: b(l7.ebx, 20),
        umip: b(l7.ecx, 2),
        seiten: ultar_cpu_schutz::Seitentabellen { nx: b(e1, 20), pcid: b(l1.ecx, 17), invpcid: b(l7.ebx, 10) },
        rtm: b(l7.ebx, 11),
        md_clear: b(l7.edx, 10),
        ibrs: b(l7.edx, 26) || (amd && b(e8, 14)),
        ibpb: b(l7.edx, 26) || (amd && b(e8, 12)),
        stibp: b(l7.edx, 27) || (amd && b(e8, 15)),
        ssbd: b(l7.edx, 31) || (amd && b(e8, 24)),
        amd_meldet: ultar_cpu_schutz::AmdMeldungen {
            ssb_no: amd && b(e8, 26),
            auto_ibrs: amd && b(e21, 8),
            srso_no: amd && b(e21, 29),
        },
        bhi_ctrl: b(l7_2, 4),
        msr: ultar_cpu_schutz::Msr { arch_cap, mcu_opt_ctrl },
    };
    (f, name)
}

fn wahl() -> &'static (Faehigkeiten, Entscheidung, [u8; 12]) {
    WAHL.call_once(|| {
        let (f, name) = messen();
        (f, ultar_cpu_schutz::entscheiden(&f, crate::kpti::schalter()), name)
    })
}

/// Die Entscheidung (beim ersten Aufruf gemessen).
pub fn entscheidung() -> &'static Entscheidung {
    &wahl().1
}

/// Die gemessenen Fähigkeiten.
pub fn faehigkeiten() -> &'static Faehigkeiten {
    &wahl().0
}

/// Auf jedem Kern beim Start (ring 0, bevor Programme laufen): der erste Kern entscheidet, alle
/// schalten dasselbe ein. Liefert die Entscheidung.
// SAFETY: writes CR4/CR0 bits and MSRs only where CPUID reports them (see `messen`).
pub unsafe fn anwenden() -> &'static Entscheidung {
    let (_, e, _) = wahl();
    let mut cr4: u64;
    core::arch::asm!("mov {}, cr4", out(reg) cr4);
    if e.smep {
        cr4 |= 1 << 20;
    }
    if e.smap {
        cr4 |= 1 << 21;
    }
    if e.umip {
        cr4 |= 1 << 11;
    }
    core::arch::asm!("mov cr4, {}", in(reg) cr4);
    ULTAR_SMAP_ON.store(e.smap as u8, Relaxed);
    if e.spec_ctrl_schreiben {
        crate::paging::wrmsr(IA32_SPEC_CTRL, e.spec_ctrl_kern);
    }
    if e.v2 == V2Modus::AutoIbrs {
        crate::paging::wrmsr(EFER, crate::paging::rdmsr(EFER) | EFER_AUTOIBRS);
    }
    ULTAR_SPEC_KERN.store(e.spec_ctrl_kern as u32, Relaxed);
    ULTAR_SPEC_USER.store(e.spec_ctrl_benutzer as u32, Relaxed);
    ULTAR_IBRS_EIN.store((e.v2 == V2Modus::IbrsEintritt) as u8, Relaxed);
    ULTAR_IBPB_EIN.store(e.eintritt.ibpb as u8, Relaxed);
    ULTAR_BHI_SCHLEIFE.store(e.eintritt.bhi_schleife as u8, Relaxed);
    crate::kpti::ULTAR_KPTI.0.verw_an.store(e.verw as u8, Relaxed);
    let (f, _, _) = wahl();
    SPEK_JE_FADEN.store(ultar_cpu_schutz::spek::je_faden_noetig(f, e) as u8, Relaxed);
    e
}

/// Vor dem Fortsetzen eines Fadens mit der Wahl `w` (`PR_SET_SPECULATION_CTRL`): `SPEC_CTRL` mit
/// SSBD/STIBP, wenn der Wert auf diesem Kern ein anderer ist als zuletzt. Nur wo eine Art steuerbar
/// ist (dann gibt es das MSR, und der Kern schaltet es nicht beim Eintritt um); sonst nichts.
pub fn spek_anwenden(w: &ultar_cpu_schutz::spek::Wahl) {
    if SPEK_JE_FADEN.load(Relaxed) == 0 {
        return;
    }
    let (f, e, _) = wahl();
    let Some(wert) = ultar_cpu_schutz::spek::spec_ctrl_wert(f, e, w) else { return };
    let cpu = crate::percpu::id() % crate::arch::MAXCPU;
    if LETZTER_SPEC[cpu].swap(wert, Relaxed) != wert {
        // SAFETY: SPEK_JE_FADEN is set only when CPUID reports SSBD or STIBP, i.e. IA32_SPEC_CTRL exists.
        unsafe { crate::paging::wrmsr(IA32_SPEC_CTRL, wert) };
    }
}

/// `prctl(PR_GET_SPECULATION_CTRL / PR_SET_SPECULATION_CTRL, art, wert, a4, a5)` für den aufrufenden
/// Faden; eine gesetzte Wahl gilt sofort auf diesem Kern und bei jedem weiteren Fortsetzen.
pub fn spek_prctl(option: u64, art: u64, wert: u64, a4: u64, a5: u64) -> i64 {
    use ultar_cpu_schutz::spek;
    let (f, e, _) = wahl();
    let Some(w) = crate::syscall::with(|p| p.spek) else { return -3 };
    if option == spek::PR_GET_SPECULATION_CTRL {
        return spek::lesen(f, e, &w, art);
    }
    match spek::setzen(f, e, &w, art, wert, a4, a5) {
        Ok(neu) => {
            // Kern und Wert gehören zusammen: ohne Unterbrechung, sonst stimmte LETZTER_SPEC nicht
            crate::apic::without_interrupts(|| {
                crate::syscall::with(|p| p.spek = neu);
                spek_anwenden(&neu);
            });
            0
        }
        Err(e) => e,
    }
}

/// CR0.WP: der Kern schreibt auch selbst nicht auf schreibgeschützte Seiten. Nach `paging::init`
/// (die Tabellen der Firmware können eigene Seiten schreibgeschützt halten); die weiteren Kerne
/// setzen es schon im Startcode.
// SAFETY: the kernel's own tables map all kernel memory writable.
pub unsafe fn wp_an() {
    let cr0: u64;
    core::arch::asm!("mov {}, cr0", out(reg) cr0);
    core::arch::asm!("mov cr0, {}", in(reg) cr0 | (1 << 16));
}

/// Vor dem Fortsetzen eines Prozesses der Gruppe `gruppe` auf diesem Kern: wechselt der Adressraum,
/// wird der Rücksprungpuffer gefüllt; wechseln dabei uid oder Rechte, kommt IBPB dazu (Spectre v2
/// zwischen Programmen; teuer, deshalb nicht bei jedem Wechsel).
pub fn wechsel(gruppe: u64, uid: u32, rechte: u64) {
    let (_, e, _) = wahl();
    let cpu = crate::percpu::id() % crate::arch::MAXCPU;
    if LETZTE_GRUPPE[cpu].swap(gruppe, Relaxed) == gruppe {
        return;
    }
    let schluessel = uid as u64 | (rechte << 32);
    if e.wechsel.ibpb && LETZTER_SCHLUESSEL[cpu].swap(schluessel, Relaxed) != schluessel {
        // SAFETY: IA32_PRED_CMD exists when CPUID reports IBPB.
        unsafe { crate::paging::wrmsr(IA32_PRED_CMD, 1) };
        IBPB_ZAHL.fetch_add(1, Relaxed);
    }
    if e.wechsel.rsb_fuellen {
        rsb_fuellen();
    }
}

/// 32 Aufrufe, deren Rücksprungziele Fallen sind, überschreiben den Rücksprungpuffer (wie Linux
/// `__FILL_RETURN_BUFFER`); danach wird der Stapel zurückgesetzt.
fn rsb_fuellen() {
    // SAFETY: pushes 32 return addresses on the current stack and removes them again; the
    // speculation traps after each call are never reached architecturally.
    unsafe {
        core::arch::asm!(
            "mov {n:e}, 16",
            "2:",
            "call 3f",
            "4: pause",
            "lfence",
            "jmp 4b",
            "3:",
            "call 5f",
            "6: pause",
            "lfence",
            "jmp 6b",
            "5:",
            "dec {n:e}",
            "jnz 2b",
            "add rsp, 256",
            "lfence",
            n = out(reg) _,
        );
    }
}

fn cr(n: u8) -> u64 {
    let v: u64;
    // SAFETY: reads a control register only.
    unsafe {
        match n {
            0 => core::arch::asm!("mov {}, cr0", out(reg) v),
            _ => core::arch::asm!("mov {}, cr4", out(reg) v),
        }
    }
    v
}

/// Die Entscheidung, nachgeprüft am laufenden Kern: ein Steuerbit, das nicht gesetzt ist, wird als
/// Lücke gemeldet, auch wenn es entschieden war.
fn geprueft() -> (Entscheidung, &'static Faehigkeiten, &'static [u8; 12]) {
    use ultar_cpu_schutz::Zustand;
    let (f, e, name) = wahl();
    let mut e = *e;
    let (cr0, cr4) = (cr(0), cr(4));
    // SAFETY: EFER exists on every x86-64 processor.
    let efer = unsafe { crate::paging::rdmsr(EFER) };
    for z in e.zeilen.iter_mut() {
        let ok = match z.0 {
            "smep" => !e.smep || cr4 & (1 << 20) != 0,
            "smap" => !e.smap || cr4 & (1 << 21) != 0,
            "umip" => !e.umip || cr4 & (1 << 11) != 0,
            "nx" => !e.nx || efer & (1 << 11) != 0,
            "wp" => cr0 & (1 << 16) != 0,
            "kpti" => !e.kpti || crate::kpti::an(),
            _ => true,
        };
        if !ok && z.0 == "kpti" {
            z.1 = Zustand::Ungeschuetzt(crate::kpti::fehler().unwrap_or("KPTI noch nicht eingerichtet"));
        } else if !ok {
            z.1 = Zustand::Ungeschuetzt("Steuerbit auf diesem Kern nicht gesetzt");
        }
    }
    (e, f, name)
}

/// Übersicht für `/proc/ultar/cpu-schutz`: je Maßnahme an / nicht noetig / aus / UNGESCHUETZT.
pub fn text() -> alloc::string::String {
    let (e, f, name) = geprueft();
    let mut s = alloc::string::String::new();
    let kopf = alloc::format!(
        "cpu {}{}\narch_capabilities {}\nibpb-ausgefuehrt {}\nretpoline {}",
        core::str::from_utf8(name).unwrap_or("?"),
        if f.hypervisor { " (virtuell: Angaben des Hypervisors)" } else { "" },
        match f.msr.arch_cap {
            Some(v) => alloc::format!("{v:#x}"),
            None => alloc::string::String::from("nicht vorhanden"),
        },
        IBPB_ZAHL.load(Relaxed),
        if cfg!(feature = "retpoline") { "an (Bau)" } else { "aus (Bau ohne Retpoline)" }
    );
    let _ = ultar_cpu_schutz::uebersicht(&e, &kopf, &mut s);
    s
}

/// Eine Zeile für das Startprotokoll und `sicherheit`: was an ist, und jede Lücke mit Namen.
pub fn kurz() -> alloc::string::String {
    let (e, _, _) = geprueft();
    let mut s = alloc::string::String::new();
    let an: alloc::vec::Vec<&str> = e.zeilen.iter().filter(|z| matches!(z.1, ultar_cpu_schutz::Zustand::An(_))).map(|z| z.0).collect();
    s.push_str(&an.join(" "));
    for z in e.zeilen.iter().filter(|z| z.1.luecke()) {
        s.push_str(&alloc::format!("; {} {} ({})", z.0, z.1.wort(), z.1.grund()));
    }
    s
}

/// Ob NX an ist (für `sicherheit`).
pub fn nx_an() -> bool {
    // SAFETY: EFER exists on every x86-64 processor.
    unsafe { crate::paging::rdmsr(EFER) & (1 << 11) != 0 }
}
