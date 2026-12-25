//! KPTI – getrennte Benutzer-Seitentabellen gegen Meltdown (OFFEN-PLAN 7.14).
//!
//! Nur an, wenn `ultar_cpu_schutz::entscheiden` es nötig nennt (CPU ohne `RDCL_NO`, nicht AMD) oder
//! der Startschalter es erzwingt (Datei `\ultar\kpti` auf der Startpartition mit `an` bzw.
//! `an-ohne-pcid`, oder Ladeoption `ultar.kpti=an`). Auf Arrow Lake (`RDCL_NO`) bleibt alles wie
//! ohne KPTI: jede Prüfung im Einsprung ist ein Sprung über einen Merker.
//!
//! **Eine eigene Sicht für einzelne Programme** gibt es auch dann ([`bereit`]): Windows-Programme verlangen feste
//! Adressen, an denen sonst die 1:1-Abbildung des Speichers liegt (`paging/sicht.rs`, OFFEN-PLAN 2.22). Für alle
//! anderen ändert sich nichts.
//!
//! Aufbau:
//! * je Adressraum ein 8-KiB-Block: Kern-Sicht (volle Tabelle) und Benutzer-Sicht direkt dahinter
//!   (`paging.rs` `AddrSpace`). Den oberen Benutzerbereich teilen sich beide Sichten über dieselben Tabellen; was
//!   ein Programm unter 2 GiB hat, hängt allein in seiner Sicht (`paging/sicht.rs`), die Kern-Sicht behält dort den Speicher.
//! * Kern-Anteil der Benutzer-Sicht ([`init`], die *Vorlage*): nur die Seiten des Eintrittscodes
//!   (`trap.rs`, zwischen `ultar_eintritt_anfang` und `_ende`), IDT, GDT, TSS, Doppelfehler-Stapel,
//!   die Daten je Kern (`percpu.rs`), die Eintrittsstapel und [`ULTAR_KPTI`]. Alle liegen auf eigenen
//!   Seiten ([`Eigen`]), ohne Nachbarn aus den übrigen Daten des Kerns.
//! * Eintritt (`trap.rs`): aus dem Benutzermodus steht der Rahmen auf dem Eintrittsstapel des Kerns
//!   (TSS.RSP0); CR3 Bit 12/11 löschen, Rahmen auf den Kernstapel umziehen. `syscall`: CR3 über rsp.
//!   Aus dem Kernmodus (NMI, #MC, #GP am `iretq`) wird CR3 geprüft und, falls es noch die
//!   Benutzer-Sicht ist, umgeschaltet und am Rücksprung wiederhergestellt. Doppelfehler: eigener
//!   Einsprung auf dem IST-Stapel.
//! * PCID (wenn vorhanden): Kern-Sicht Kennung 0, Benutzer-Sicht 0x800; Eintritt mit NOFLUSH.
//!   Die Benutzer-Kennung wird beim nächsten Rücksprung verworfen, wenn [`benutzer_tlb_veraltet`]
//!   es verlangt (Wechsel des Adressraums, Shootdown, `invlpg` ohne INVPCID).

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};
use ultar_cpu_schutz::{kpti as logik, KptiSchalter};

extern "sysv64" {
    fn ultar_doppelfehler_eintritt();
    static ultar_eintritt_anfang: u8;
    static ultar_eintritt_ende: u8;
}

/// Einsprung des Doppelfehlers (`trap.rs`; IDT-Tor 8, IST 1): mit KPTI zuerst die Kern-Sicht.
pub fn doppelfehler_eintritt() -> u64 {
    ultar_doppelfehler_eintritt as *const () as usize as u64
}

/// Die Seiten des Eintrittscodes (`trap.rs`, Kern-Anteil der Benutzer-Sicht, ausführbar).
pub fn eintritt_code() -> (u64, u64) {
    (core::ptr::addr_of!(ultar_eintritt_anfang) as u64, core::ptr::addr_of!(ultar_eintritt_ende) as u64)
}

/// Ein Wert auf eigenen Seiten: Anfang und Größe auf 4 KiB, kein anderer Wert teilt die Seiten.
#[repr(C, align(4096))]
pub struct Eigen<T>(pub T);

/// Anfang und Ende der Seiten eines [`Eigen`].
pub fn bereich<T>(e: &Eigen<T>) -> (u64, u64) {
    let a = e as *const Eigen<T> as u64;
    (a, a + core::mem::size_of::<Eigen<T>>() as u64)
}

/// Merker, die der Eintrittscode liest, solange noch die Benutzer-Sicht geladen ist.
#[repr(C)]
pub struct Daten {
    /// +0: es gibt Benutzer-Sichten, für jeden Prozess ([`an`]) oder nur für einzelne
    pub sichten: AtomicU8,
    /// +1: `verw` vor dem Rücksprung (MDS-Familie, `cpuschutz.rs`)
    pub verw_an: AtomicU8,
    /// +2: Speicheroperand für `verw`: ein gültiger Selektor (Kern-Daten)
    pub verw_sel: u16,
    /// +4: das Bit, das in CR3 eine Benutzer-Sicht verrät ([`init`])
    pub marke: AtomicU32,
    /// +8: NOFLUSH-Bit für CR3 beim Eintritt (mit PCID 1 << 63, sonst 0)
    pub noflush: AtomicU64,
}

const _: () = assert!(
    core::mem::offset_of!(Daten, verw_an) == 1 && core::mem::offset_of!(Daten, verw_sel) == 2 && core::mem::offset_of!(Daten, marke) == 4 && core::mem::offset_of!(Daten, noflush) == 8
);

#[no_mangle]
pub static ULTAR_KPTI: Eigen<Daten> = Eigen(Daten { sichten: AtomicU8::new(0), verw_an: AtomicU8::new(0), verw_sel: 0x10, marke: AtomicU32::new(0), noflush: AtomicU64::new(0) });

/// Größe des Eintrittsstapels je Kern. Darauf liegen kurz der `iretq`-Rahmen eines Ein- oder
/// Rücksprungs, und im seltenen Fall einer Ausnahme im Kernmodus während des Umschaltens deren
/// ganzer Rahmen (1216 Byte) samt Meldung.
const STAPEL: usize = 16384;
static mut STAPEL_SPEICHER: Eigen<[[u8; STAPEL]; crate::arch::MAXCPU]> = Eigen([[0; STAPEL]; crate::arch::MAXCPU]);

/// KPTI ist an: jeder Prozess hat eine eigene Benutzer-Sicht.
static ALLE: AtomicBool = AtomicBool::new(false);
/// Adressräume mit eigener Benutzer-Sicht seit dem Start.
static VERGEBEN: AtomicU64 = AtomicU64::new(0);
/// Fenster unter 2 GiB, in denen eine eigene Sicht nichts vom Kern hat ([`offen`]).
static OFFEN: [AtomicBool; 3] = [const { AtomicBool::new(false) }; 3];
static PCID: AtomicBool = AtomicBool::new(false);
static INVPCID: AtomicBool = AtomicBool::new(false);
/// Tabelle der Vorlage (oberste Ebene): Kern-Anteil jeder Benutzer-Sicht.
static VORLAGE: AtomicU64 = AtomicU64::new(0);
/// Seiten des Kern-Anteils.
static SEITEN: AtomicU64 = AtomicU64::new(0);
/// 0 = Auto, 1 = erzwungen, 2 = erzwungen ohne PCID (Startschalter)
static SCHALTER: AtomicU8 = AtomicU8::new(0);
/// Ladeoption gesehen (gilt vor der Datei)
static OPTION: AtomicU8 = AtomicU8::new(0xff);
/// Grund, falls KPTI nötig war, aber nicht eingerichtet werden konnte
static FEHLER: spin::Once<&'static str> = spin::Once::new();
static BEREICHE: spin::Once<[(u64, u64, bool); 8]> = spin::Once::new();

/// Ob KPTI an ist: jeder Prozess hat eine eigene Benutzer-Sicht.
#[inline]
pub fn an() -> bool {
    ALLE.load(Relaxed)
}

/// Ob ein Prozess eine eigene Benutzer-Sicht bekommen kann.
pub fn bereit() -> bool {
    vorlage() != 0
}

/// Ob einer eigenen Sicht das dritte Fenster, das zweite und alles von 4 GiB bis zum oberen Benutzerbereich offen
/// steht: überall dort, wo keine der Eintrittsseiten liegt, die auch sie abbildet.
pub fn offen() -> [bool; 3] {
    [0, 1, 2].map(|i: usize| OFFEN[i].load(Relaxed))
}

/// Eine eigene Sicht entsteht: ab jetzt sieht der Eintrittscode nach, ob eine geladen ist.
pub fn sicht_entsteht() {
    VERGEBEN.fetch_add(1, Relaxed);
    ULTAR_KPTI.0.sichten.store(1, Relaxed);
}

/// Dieser Kern hat einen Adressraum geladen, mit eigener Benutzer-Sicht (`eigen`) oder ohne: danach richten sich der
/// Rücksprung und der Stapel, auf dem eine Unterbrechung aus dem Programm beginnt – der Kernstapel des Fadens ist
/// in einer eigenen Sicht nicht abgebildet.
pub fn geladen(eigen: bool) {
    let me = crate::percpu::me();
    me.sicht = u64::from(eigen);
    if !an() {
        crate::arch::set_rsp0(me.id as usize, if eigen { me.eintritt_top } else { me.kstack_top });
    }
}

/// Ob eigene Benutzer-Sichten PCID nutzen: umgeschaltet wird dann, ohne dass Übersetzungen verloren gehen.
#[inline]
pub fn pcid() -> bool {
    PCID.load(Relaxed)
}

/// Tabelle der Vorlage (0: keine, es gibt keine eigenen Sichten).
pub fn vorlage() -> u64 {
    VORLAGE.load(Relaxed)
}

/// Grund, warum KPTI trotz Bedarf aus ist.
pub fn fehler() -> Option<&'static str> {
    FEHLER.get().copied()
}

/// Ende des Eintrittsstapels von Kern `cpu`.
pub fn eintritt_top(cpu: usize) -> u64 {
    let a = core::ptr::addr_of!(STAPEL_SPEICHER) as u64;
    a + ((cpu % crate::arch::MAXCPU) as u64 + 1) * STAPEL as u64
}

/// Der Startschalter.
pub fn schalter() -> KptiSchalter {
    let s = match OPTION.load(Relaxed) {
        0xff => SCHALTER.load(Relaxed),
        o => o,
    };
    match s {
        1 => KptiSchalter::Erzwungen,
        2 => KptiSchalter::ErzwungenOhnePcid,
        _ => KptiSchalter::Auto,
    }
}

fn als_zahl(s: KptiSchalter) -> u8 {
    match s {
        KptiSchalter::Auto => 0,
        KptiSchalter::Erzwungen => 1,
        KptiSchalter::ErzwungenOhnePcid => 2,
    }
}

/// Nimmt `ultar.kpti=<wert>` aus den Ladeoptionen (die A/B-Kette lehnt unbekannte `ultar.`-Wörter ab)
/// und liefert die verbleibende Länge.
pub fn take_boot_option(options: &mut [u16], n: usize) -> usize {
    const VOR: &str = "ultar.kpti=";
    let n = n.min(options.len());
    let units = &mut options[..n];
    let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
    let space = u16::from(b' ');
    let (mut read, mut write) = (0, 0);
    while read < end {
        let stop = units[read..end].iter().position(|u| *u == space).map_or(end, |k| read + k);
        let word = read..stop;
        read = stop + 1;
        if word.is_empty() {
            continue;
        }
        let w = &units[word.clone()];
        if w.len() > VOR.len() && VOR.encode_utf16().eq(w[..VOR.len()].iter().copied()) {
            let mut wert = [0u8; 16];
            for (z, &u) in wert.iter_mut().zip(w[VOR.len()..].iter()) {
                *z = if u < 128 { u as u8 } else { b'?' };
            }
            let k = (w.len() - VOR.len()).min(wert.len());
            OPTION.store(als_zahl(logik::schalter(&wert[..k])), Relaxed);
            continue;
        }
        if write > 0 {
            units[write] = space;
            write += 1;
        }
        units.copy_within(word.clone(), write);
        write += word.len();
    }
    units[write..].fill(0);
    write
}

/// Liest `\ultar\kpti` von der Startpartition.
///
/// # Safety
/// Nur in der Firmware-Phase, mit `image`/`st` wie von der Firmware übergeben.
// SAFETY: (for the checker) the caller guarantees the firmware phase.
pub unsafe fn firmware_phase(image: crate::efi::Handle, st: *mut crate::efi::SystemTable) {
    let mut buf = [0u8; 32];
    // SAFETY: firmware phase (caller), buffer valid for the call.
    if let Some(n) = unsafe { crate::efi::datei_lesen(image, st, "\\ultar\\kpti", &mut buf) } {
        SCHALTER.store(als_zahl(logik::schalter(&buf[..n.min(buf.len())])), Relaxed);
    }
}

/// Die Bereiche des Kern-Anteils: (Anfang, Ende, ausführbar).
fn bereiche() -> [(u64, u64, bool); 8] {
    let (ca, ce) = eintritt_code();
    let [tss, gdt, idt, df] = crate::arch::eintritt_bereiche();
    // SAFETY: only the address of the static is taken.
    let stapel = bereich(unsafe { &*core::ptr::addr_of!(STAPEL_SPEICHER) });
    let daten = bereich(&ULTAR_KPTI);
    let cpus = crate::percpu::bereich();
    [(ca, ce, true), (daten.0, daten.1, false), (stapel.0, stapel.1, false), (cpus.0, cpus.1, false), (tss.0, tss.1, false), (gdt.0, gdt.1, false), (idt.0, idt.1, false), (df.0, df.1, false)]
}

/// Eine 4-KiB-Seite (Identität) in die Vorlage eintragen.
fn abbilden(wurzel: u64, va: u64, code: bool) -> bool {
    use crate::paging::{nx, tabelle, ADDR_MASK, P, W};
    let mut t = wurzel;
    for sh in [39u64, 30, 21] {
        let e = &mut tabelle(t)[((va >> sh) & 511) as usize];
        if *e & P == 0 {
            let Some(n) = crate::mem::alloc_page_kernel() else { return false };
            *e = n | P | W;
        }
        t = *e & ADDR_MASK;
    }
    tabelle(t)[((va >> 12) & 511) as usize] = va | P | if code { 0 } else { W | nx() };
    true
}

/// Ob CR3 ohne PCID das Bit 11 behält, an dem der Eintrittscode eine Benutzer-Sicht erkennt (die Bits 5 bis 11
/// übergeht der Prozessor dann; dass er sie zurückgibt, sagt das Handbuch nicht ausdrücklich).
fn bit_11_bleibt() -> bool {
    let kern = crate::paging::kernel_pml4();
    let v: u64;
    // SAFETY: loads the table that is loaded already, once with an ignored bit set; no mapping changes.
    unsafe { core::arch::asm!("mov cr3, {a}", "mov {v}, cr3", "mov cr3, {b}", a = in(reg) kern | 0x800, v = out(reg) v, b = in(reg) kern) };
    v & 0x800 != 0
}

/// Auf dem ersten Kern nach `mem::init`, bevor ein Prozess entsteht: entscheidet, baut die
/// Vorlage und schaltet KPTI ein, wenn der Prozessor es braucht.
///
/// Woran der Eintritt eine Benutzer-Sicht erkennt: mit KPTI an Bit 12 (sie liegt hinter ihrer Kern-Sicht auf der
/// ungeraden Seite, und eine andere Tabelle lädt kein Programm). Sonst an Bit 11 – ein Prozess ohne eigene Sicht hat
/// seine Tabelle auf irgendeiner Seite.
///
/// # Safety
/// Einmal, im Kernmodus, bevor die weiteren Kerne starten.
// SAFETY: (for the checker) runs once on the first core before any process; touches only own tables.
pub unsafe fn init() {
    let e = crate::cpuschutz::entscheidung();
    ULTAR_KPTI.0.verw_an.store(e.verw as u8, Relaxed);
    if !(e.kpti || e.sicht_pcid || bit_11_bleibt()) {
        return;
    }
    // (den Grund erfährt, wer KPTI braucht; sonst gibt es nur keine eigenen Sichten)
    let geht_nicht = |grund: &'static str| {
        if e.kpti {
            FEHLER.call_once(|| grund);
            crate::kprintln!("[schutz] KPTI nicht moeglich: {grund}");
        }
    };
    let b = BEREICHE.call_once(bereiche);
    use crate::paging::*;
    let liegt_in = |fenster: &[(u64, u64)]| b.iter().any(|&(a, e, _)| logik::kollidiert(a, e, fenster));
    if liegt_in(&[(USER_LOW, USER_LOW_END), (USER_HIGH, USER_TOP)]) {
        return geht_nicht("Kern-Anteil liegt in einem Benutzerfenster");
    }
    // die Kern-Tabelle auf gerader Seite: der Eintritt loescht Bit 12
    if e.kpti && !kern_tabelle_ausrichten() {
        return geht_nicht("kein Speicher fuer die Kern-Tabelle");
    }
    let Some(wurzel) = crate::mem::alloc_page_kernel() else {
        return geht_nicht("kein Speicher fuer die Vorlage");
    };
    let mut n = 0;
    for &(a, ende, code) in b.iter() {
        let mut va = a & !0xfff;
        while va < ende {
            if !abbilden(wurzel, va, code) {
                return geht_nicht("kein Speicher fuer die Vorlage");
            }
            n += 1;
            va += 4096;
        }
    }
    SEITEN.store(n, Relaxed);
    VORLAGE.store(wurzel, Relaxed);
    for (o, f) in OFFEN.iter().zip([(BIG_LOW, BIG_END), (WIN_LOW, WIN_END), (HIGH_LOW, USER_HIGH)]) {
        o.store(!liegt_in(&[f]), Relaxed);
    }
    PCID.store(e.sicht_pcid, Relaxed);
    INVPCID.store(e.sicht_invpcid, Relaxed);
    ULTAR_KPTI.0.noflush.store(if e.sicht_pcid { logik::CR3_NOFLUSH } else { 0 }, Relaxed);
    ULTAR_KPTI.0.marke.store(if e.kpti { 0x1000 } else { 0x800 }, Relaxed);
    ALLE.store(e.kpti, Relaxed);
    kern_an(crate::percpu::id());
    if !e.kpti {
        return;
    }
    // die übrigen Fenster sind offen, gleich was dort im Speicher liegt (`paging/sicht.rs`) – außer der Kern selbst
    let [gross, windows, _] = offen();
    set_big_window(gross);
    set_win_window(windows);
    crate::kprintln!(
        "[schutz] KPTI an: Benutzer-Sicht mit {n} Kernseiten (Eintritt, IDT/GDT/TSS, Stapel je Kern), {}",
        if e.sicht_pcid { if e.sicht_invpcid { "PCID + INVPCID" } else { "PCID" } } else { "ohne PCID (voller Flush je Eintritt)" }
    );
}

/// Die Kern-Tabelle auf eine gerade Seite (8-KiB-Grenze) legen.
// SAFETY: only from `init` (first core, no process yet); the copy maps everything the old table maps.
unsafe fn kern_tabelle_ausrichten() -> bool {
    let alt = crate::paging::kernel_pml4();
    if alt & 0x1000 == 0 {
        return true;
    }
    let Some(neu) = crate::mem::alloc_pages(2) else { return false };
    let neu = if neu & 0x1000 != 0 { neu + 0x1000 } else { neu };
    crate::paging::tabelle(neu).copy_from_slice(crate::paging::tabelle(alt));
    crate::paging::kern_tabelle_setzen(neu);
    true
}

/// Auf jedem Kern (der erste aus [`init`], die weiteren in `apic::ap_main`): PCID und TSS.RSP0.
///
/// # Safety
/// Im Kernmodus beim Start des Kerns, CR3 mit Kennung 0.
// SAFETY: (for the checker) CR4.PCIDE only with CPUID PCID and CR3 PCID 0, as the caller guarantees.
pub unsafe fn kern_an(cpu: usize) {
    if pcid() {
        let cr4: u64;
        core::arch::asm!("mov {}, cr4", out(reg) cr4);
        core::arch::asm!("mov cr4, {}", in(reg) cr4 | (1 << 17));
    }
    if an() {
        crate::arch::set_rsp0(cpu, eintritt_top(cpu));
    }
}

/// Die Übersetzungen der Benutzer-Kennung auf diesem Kern sind veraltet: der nächste Rücksprung
/// lädt die Benutzer-Sicht ohne NOFLUSH. Ohne PCID nichts (jeder Rücksprung leert ohnehin).
#[inline]
pub fn benutzer_tlb_veraltet() {
    if pcid() {
        crate::percpu::me().benutzer_flush = 1;
    }
}

/// `invlpg` für eine Benutzeradresse des geladenen Adressraums: in der Kern-Sicht sofort, in einer eigenen
/// Benutzer-Sicht (eigene PCID) gezielt mit INVPCID oder über das Verwerfen der ganzen Kennung beim Rücksprung.
#[inline]
pub fn invlpg_benutzer(va: u64) {
    // SAFETY: invalidates the translation of one address; no memory is touched.
    unsafe { core::arch::asm!("invlpg [{}]", in(reg) va, options(nostack)) };
    if !pcid() || crate::percpu::me().sicht == 0 {
        return;
    }
    if INVPCID.load(Relaxed) {
        let d: [u64; 2] = [logik::PCID_BENUTZER, va];
        // SAFETY: INVPCID type 0 (one address of one PCID); CPUID reports INVPCID, CR4.PCIDE is on.
        unsafe { core::arch::asm!("invpcid {t}, [{d}]", t = in(reg) 0u64, d = in(reg) d.as_ptr(), options(nostack)) };
    } else {
        benutzer_tlb_veraltet();
    }
}

/// Ob `va` in der Tabelle `wurzel` abgebildet ist.
fn abgebildet(wurzel: u64, va: u64) -> bool {
    use crate::paging::{tabelle, ADDR_MASK, HUGE, P};
    let mut t = wurzel;
    for sh in [39u64, 30, 21, 12] {
        let e = tabelle(t)[((va >> sh) & 511) as usize];
        if e & P == 0 {
            return false;
        }
        if sh == 12 || (sh != 39 && e & HUGE != 0) {
            return true;
        }
        t = e & ADDR_MASK;
    }
    false
}

/// Jede abgebildete Seite einer Benutzer-Sicht zählen.
fn auswerten(wurzel: u64, erlaubt: &[(u64, u64)]) -> logik::Bericht {
    use crate::paging::{tabelle, ADDR_MASK, HUGE, P, U};
    fn rec(t: u64, lvl: u32, basis: u64, u_bis: bool, erlaubt: &[(u64, u64)], b: &mut logik::Bericht) {
        for (i, &e) in tabelle(t).iter().enumerate() {
            if e & P == 0 {
                continue;
            }
            let va = basis | ((i as u64) << (12 + 9 * lvl));
            let u = u_bis && e & U != 0;
            if lvl == 0 || e & HUGE != 0 {
                let seiten = 1u64 << (9 * lvl);
                for k in 0..seiten.min(512 * 512) {
                    b.seite(va + k * 4096, u, erlaubt);
                }
            } else {
                rec(e & ADDR_MASK, lvl - 1, va, u, erlaubt, b);
            }
        }
    }
    let mut b = logik::Bericht::default();
    rec(wurzel, 3, 0, true, erlaubt, &mut b);
    b
}

/// `/proc/ultar/kpti`: Zustand und, hat der lesende Prozess eine eigene Benutzer-Sicht, deren Selbstprüfung.
pub fn text() -> alloc::string::String {
    use alloc::format;
    use alloc::string::String;
    let mut s = String::new();
    s += &format!(
        "kpti {}\nnoetig {}\nschalter {:?}\npcid {}\ninvpcid {}\n",
        if an() { "an" } else if let Some(f) = fehler() { f } else { "aus" },
        if ultar_cpu_schutz::meltdown(crate::cpuschutz::faehigkeiten()) { "ja (Meltdown: kein RDCL_NO)" } else { "nein" },
        schalter(),
        if pcid() { "an" } else { "aus" },
        if INVPCID.load(Relaxed) { "an" } else { "aus" },
    );
    s += &format!("eigene-sicht {}\neigene-sichten {} seit dem Start\n", if bereit() { "bereit" } else { "nicht moeglich" }, VERGEBEN.load(Relaxed));
    let b = BEREICHE.get().copied().unwrap_or_default();
    let erlaubt: alloc::vec::Vec<(u64, u64)> = b.iter().map(|&(a, e, _)| (a & !0xfff, (e + 0xfff) & !0xfff)).collect();
    s += &format!("kern-anteil {} seiten\n", SEITEN.load(Relaxed));
    let sicht = crate::syscall::with(|p| p.g.space.clone()).flatten().filter(|sp| sp.benutzer_tabelle() != 0);
    let Some(sp) = sicht else {
        s += "benutzer-sicht (keine)\n";
        return s;
    };
    let u = sp.benutzer_tabelle();
    let r = auswerten(u, &erlaubt);
    s += &format!("benutzer-sicht benutzerseiten {} kernseiten {} fremde-kernseiten {}\n", r.benutzer, r.kern, r.fremd);
    if let Some(f) = r.erste_fremde {
        s += &format!("erste-fremde {f:#x}\n");
    }
    // Stichproben: Kernspeicher, den die Benutzer-Sicht nicht abbilden darf, und was sie braucht
    let halde = alloc::boxed::Box::new(0u64);
    let stapel = crate::percpu::me().kstack_top - 8;
    let proben: [(&str, u64, bool); 7] = [
        ("kern-code", crate::trap::anchor(), false),
        ("kern-tabelle", crate::paging::kernel_pml4(), false),
        ("kern-halde", &*halde as *const u64 as u64, false),
        ("kernstapel", stapel, false),
        ("adressraum-tabelle", sp.pml4, false),
        ("eintritt-code", eintritt_code().0, true),
        ("eintrittsstapel", eintritt_top(crate::percpu::id()) - 8, true),
    ];
    let mut ok = r.fremd == 0;
    for (name, va, soll) in proben {
        let ub = abgebildet(u, va);
        let kb = abgebildet(sp.pml4, va);
        ok &= ub == soll && kb;
        s += &format!(
            "probe {name} {va:#x} benutzer-sicht {} kern-sicht {}\n",
            if ub { "abgebildet" } else { "nicht-abgebildet" },
            if kb { "abgebildet" } else { "nicht-abgebildet" }
        );
    }
    s += &format!("selbstpruefung {}\n", if ok { "ok" } else { "FEHLER" });
    s
}
