//! # ultar-cpu-schutz – welche Prozessor-Gegenmaßnahmen der Kern einschaltet
//!
//! **Bereich:** Treiber, Kernteil (reine Logik). Der Kern liest beim Start, was der Prozessor kann und
//! wofür er sich selbst als nicht anfällig meldet (CPUID, `IA32_ARCH_CAPABILITIES`), und schaltet je
//! Kern **nur die nötigen** Gegenmaßnahmen ein: was die CPU schon in Hardware abdeckt, kostet keine
//! Leistung; was fehlt und nicht gebaut ist, wird laut als „UNGESCHÜTZT“ gemeldet – nie still als sicher.
//!
//! * [`Faehigkeiten`]: was der Kern gemessen hat (Eingabe, ohne Hardwarezugriff herstellbar);
//! * [`entscheiden`]: die reine Entscheidung ([`Entscheidung`]): was der Kern schreibt (SPEC_CTRL,
//!   EFER.AutoIBRS, VERW beim Rücksprung, IBPB beim Wechsel, RSB-Füllen) und je Maßnahme ein
//!   [`Zustand`] für die Übersicht `/proc/ultar/cpu-schutz` ([`uebersicht`]).
//!
//! Grundlage: Intel „Affected Processors: Transient Execution Attacks“ und die Bitbelegung von
//! `IA32_ARCH_CAPABILITIES` (MSR 0x10A), AMD „Software Techniques for Managing Speculation“; die
//! Voreinstellungen folgen Linux (`arch/x86/kernel/cpu/bugs.c`), wo nichts anderes steht. Prozessoren
//! eines unbekannten Herstellers gelten wie bei Linux als anfällig, solange sie nichts anderes melden.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// Bits von `IA32_ARCH_CAPABILITIES` (MSR 0x10A).
pub mod arch_cap {
    /// nicht anfällig für Meltdown (Rogue Data Cache Load)
    pub const RDCL_NO: u64 = 1 << 0;
    /// eIBRS: IBRS einmal setzen genügt
    pub const IBRS_ALL: u64 = 1 << 1;
    /// nicht anfällig für Speculative Store Bypass
    pub const SSB_NO: u64 = 1 << 4;
    /// nicht anfällig für MDS
    pub const MDS_NO: u64 = 1 << 5;
    /// TSX lässt sich über `TSX_CTRL` abschalten
    pub const TSX_CTRL: u64 = 1 << 7;
    /// nicht anfällig für TAA
    pub const TAA_NO: u64 = 1 << 8;
    /// MMIO: kein Shared Buffers Data Read / Sideband Stale Data Propagator
    pub const SBDR_SSDP_NO: u64 = 1 << 13;
    /// MMIO: kein Fill Buffer Stale Data Propagator
    pub const FBSDP_NO: u64 = 1 << 14;
    /// MMIO: kein Primary Stale Data Propagator
    pub const PSDP_NO: u64 = 1 << 15;
    /// VERW leert die Füllpuffer (Mikrocode für MMIO Stale Data)
    pub const FB_CLEAR: u64 = 1 << 17;
    /// nicht anfällig für Branch History Injection
    pub const BHI_NO: u64 = 1 << 20;
    /// `IA32_MCU_OPT_CTRL` hat den GDS-Schalter
    pub const GDS_CTRL: u64 = 1 << 25;
    /// nicht anfällig für Gather Data Sampling (Downfall)
    pub const GDS_NO: u64 = 1 << 26;
    /// nicht anfällig für Register File Data Sampling
    pub const RFDS_NO: u64 = 1 << 27;
    /// VERW leert die Registerdatei (Mikrocode für RFDS)
    pub const RFDS_CLEAR: u64 = 1 << 28;
}

/// Bits von `IA32_SPEC_CTRL` (MSR 0x48).
pub mod spec_ctrl {
    /// Indirect Branch Restricted Speculation
    pub const IBRS: u64 = 1 << 0;
    /// Branch History Injection: Verlauf aus niedrigeren Stufen nicht nutzen
    pub const BHI_DIS_S: u64 = 1 << 10;
}

/// `IA32_MCU_OPT_CTRL` (MSR 0x123): Bit 4 schaltet den GDS-Schutz des Mikrocodes ab.
pub const GDS_MITG_DIS: u64 = 1 << 4;

/// Hersteller laut CPUID 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Hersteller {
    /// GenuineIntel
    Intel,
    /// AuthenticAMD oder HygonGenuine
    Amd,
    /// alles andere: gilt wie bei Linux als anfällig, solange nichts anderes gemeldet ist
    #[default]
    Andere,
}

/// Was der Kern über den Prozessor gemessen hat. Jede Angabe ist ein CPUID-Bit oder ein MSR-Wert;
/// `None` heißt: das MSR gibt es nicht (CPUID meldet es nicht).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Faehigkeiten {
    /// Hersteller (CPUID 0)
    pub hersteller: Hersteller,
    /// läuft unter einem Hypervisor (CPUID 1 ECX 31): die Angaben stammen von ihm
    pub hypervisor: bool,
    /// SMEP (CPUID 7 EBX 7)
    pub smep: bool,
    /// SMAP (CPUID 7 EBX 20)
    pub smap: bool,
    /// UMIP (CPUID 7 ECX 2)
    pub umip: bool,
    /// Seitentabellen: NX, PCID, INVPCID
    pub seiten: Seitentabellen,
    /// TSX/RTM (CPUID 7 EBX 11)
    pub rtm: bool,
    /// VERW leert die Puffer (MD_CLEAR, CPUID 7 EDX 10)
    pub md_clear: bool,
    /// IBRS schreibbar (Intel: CPUID 7 EDX 26; AMD: 0x80000008 EBX 14)
    pub ibrs: bool,
    /// IBPB vorhanden (Intel: CPUID 7 EDX 26; AMD: 0x80000008 EBX 12)
    pub ibpb: bool,
    /// STIBP vorhanden (Intel: CPUID 7 EDX 27; AMD: 0x80000008 EBX 15)
    pub stibp: bool,
    /// SSBD über SPEC_CTRL (Intel: CPUID 7 EDX 31; AMD: 0x80000008 EBX 24)
    pub ssbd: bool,
    /// was nur AMD meldet (CPUID 0x80000008 und 0x80000021)
    pub amd_meldet: AmdMeldungen,
    /// BHI_DIS_S vorhanden (CPUID 7.2 EDX 4)
    pub bhi_ctrl: bool,
    /// die gelesenen MSR-Werte
    pub msr: Msr,
}

/// Was die Seitentabellen können.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seitentabellen {
    /// NX (CPUID 0x80000001 EDX 20)
    pub nx: bool,
    /// PCID (CPUID 1 ECX 17): Übersetzungen je Adressraum-Kennung, KPTI ohne vollen Flush je Eintritt
    pub pcid: bool,
    /// INVPCID (CPUID 7 EBX 10): eine Übersetzung einer anderen Kennung gezielt verwerfen
    pub invpcid: bool,
}

/// Was nur AMD-Prozessoren melden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AmdMeldungen {
    /// nicht anfällig für Speculative Store Bypass (0x80000008 EBX 26)
    pub ssb_no: bool,
    /// Automatic IBRS (0x80000021 EAX 8; Zen 4 und neuer)
    pub auto_ibrs: bool,
    /// nicht anfällig für SRSO (0x80000021 EAX 29)
    pub srso_no: bool,
}

/// Die MSR-Werte, die der Kern liest (`None`: das MSR gibt es nicht).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Msr {
    /// `IA32_ARCH_CAPABILITIES`, wenn CPUID 7 EDX 29 es meldet
    pub arch_cap: Option<u64>,
    /// `IA32_MCU_OPT_CTRL`, wenn `GDS_CTRL` es meldet
    pub mcu_opt_ctrl: Option<u64>,
}

impl Faehigkeiten {
    fn cap(&self, bit: u64) -> bool {
        self.msr.arch_cap.unwrap_or(0) & bit != 0
    }
    fn amd(&self) -> bool {
        self.hersteller == Hersteller::Amd
    }
}

/// Zustand einer Maßnahme in der Übersicht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zustand {
    /// eingeschaltet (wie)
    An(&'static str),
    /// nicht nötig (warum: der Prozessor meldet sich als nicht anfällig, oder eine andere Maßnahme deckt es)
    NichtNoetig(&'static str),
    /// bewusst aus (Abwägung wie bei Linux); kein Schutz, aber auch kein Versprechen
    Aus(&'static str),
    /// anfällig und nicht geschützt
    Ungeschuetzt(&'static str),
    /// nicht zu klären (Mikrocode oder Hersteller sagen nichts)
    Ungeklaert(&'static str),
}

impl Zustand {
    /// Wort für die Übersicht.
    pub fn wort(&self) -> &'static str {
        match self {
            Zustand::An(_) => "an",
            Zustand::NichtNoetig(_) => "nicht noetig",
            Zustand::Aus(_) => "aus",
            Zustand::Ungeschuetzt(_) => "UNGESCHUETZT",
            Zustand::Ungeklaert(_) => "UNGEKLAERT",
        }
    }
    /// Begründung in Klammern.
    pub fn grund(&self) -> &'static str {
        match *self {
            Zustand::An(g) | Zustand::NichtNoetig(g) | Zustand::Aus(g) | Zustand::Ungeschuetzt(g) | Zustand::Ungeklaert(g) => g,
        }
    }
    /// Zählt als Lücke (laut melden).
    pub fn luecke(&self) -> bool {
        matches!(self, Zustand::Ungeschuetzt(_) | Zustand::Ungeklaert(_))
    }
}

/// Schutz des Kerns gegen Spectre v2 (Sprungziel-Einschleusung aus dem Benutzermodus).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum V2Modus {
    /// Intel eIBRS: `SPEC_CTRL.IBRS` einmal je Kern setzen
    Eibrs,
    /// AMD Automatic IBRS: `EFER.AIBRSE` einmal je Kern setzen
    AutoIbrs,
    /// altes IBRS: beim Eintritt in den Kern setzen, beim Rücksprung löschen (teuer, nur ohne eIBRS)
    IbrsEintritt,
    /// kein Schutz möglich (Mikrocode ohne IBRS)
    Keiner,
}

/// Zahl der Zeilen der Übersicht.
pub const ZEILEN: usize = 16;

/// Was der Kern einschaltet und wie es in der Übersicht steht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entscheidung {
    /// CR4.SMEP setzen
    pub smep: bool,
    /// CR4.SMAP setzen (und `clac` beim Eintritt)
    pub smap: bool,
    /// CR4.UMIP setzen
    pub umip: bool,
    /// EFER.NXE setzen
    pub nx: bool,
    /// Spectre-v2-Schutz des Kerns
    pub v2: V2Modus,
    /// Wert für `IA32_SPEC_CTRL`, solange der Kern läuft (bei `IbrsEintritt`: nach dem Eintritt)
    pub spec_ctrl_kern: u64,
    /// Wert für `IA32_SPEC_CTRL` im Benutzermodus (nur bei `IbrsEintritt` wird umgeschaltet)
    pub spec_ctrl_benutzer: u64,
    /// SPEC_CTRL überhaupt schreiben (das MSR gibt es)
    pub spec_ctrl_schreiben: bool,
    /// beim Wechsel des Adressraums: IBPB bei anderer uid oder anderen Rechten, RSB füllen
    pub wechsel: Wechsel,
    /// `verw` unmittelbar vor dem Rücksprung in den Benutzermodus
    pub verw: bool,
    /// KPTI: getrennte Benutzer-Seitentabellen (Meltdown) – nötig oder per Startschalter erzwungen
    pub kpti: bool,
    /// bei jedem Eintritt aus dem Benutzermodus: BHI-Löschschleife, IBPB
    pub eintritt: Eintritt,
    /// eigene Benutzer-Sichten – mit KPTI jeder Prozess, sonst einzelne – mit PCID (zwei Kennungen: Kern 0,
    /// Benutzer 0x800; `mov cr3` mit NOFLUSH)
    pub sicht_pcid: bool,
    /// dazu INVPCID (eine Benutzer-Übersetzung gezielt verwerfen statt der ganzen Kennung)
    pub sicht_invpcid: bool,
    /// Zeilen der Übersicht: Name, Zustand
    pub zeilen: [(&'static str, Zustand); ZEILEN],
}

/// Was der Kern beim Wechsel des Adressraums tut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wechsel {
    /// IBPB beim Wechsel zu einem Prozess mit anderer uid oder anderen Rechten
    pub ibpb: bool,
    /// Rücksprungpuffer (RSB) füllen
    pub rsb_fuellen: bool,
}

/// Was der Kern bei jedem Eintritt aus dem Benutzermodus zusätzlich tut (`trap.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eintritt {
    /// BHI-Löschschleife (eIBRS ohne `BHI_DIS_S`)
    pub bhi_schleife: bool,
    /// IBPB (AMD Retbleed/SRSO ohne `SRSO_NO`)
    pub ibpb: bool,
}

impl Entscheidung {
    /// Zahl der Lücken (UNGESCHUETZT oder UNGEKLAERT).
    pub fn luecken(&self) -> usize {
        self.zeilen.iter().filter(|z| z.1.luecke()).count()
    }
    /// Zustand der Zeile `name` (für Tests und Protokoll).
    pub fn zustand(&self, name: &str) -> Option<Zustand> {
        self.zeilen.iter().find(|z| z.0 == name).map(|z| z.1)
    }
}

/// `An(an)` wenn `b`, sonst `Ungeschuetzt(fehlt)`.
fn ja(b: bool, an: &'static str, fehlt: &'static str) -> Zustand {
    if b {
        Zustand::An(an)
    } else {
        Zustand::Ungeschuetzt(fehlt)
    }
}

/// Startschalter für KPTI (Datei `\ultar\kpti` auf der Startpartition oder Ladeoption
/// `ultar.kpti=…`): ohne Schalter entscheidet die CPU allein.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KptiSchalter {
    /// nur wenn die CPU es braucht (Meltdown: kein `RDCL_NO`, nicht AMD)
    #[default]
    Auto,
    /// immer an (Prüfung in QEMU mit einer nicht betroffenen CPU)
    Erzwungen,
    /// immer an und ohne PCID (prüft den Weg mit vollem Flush je Eintritt)
    ErzwungenOhnePcid,
}

/// Meltdown (Rogue Data Cache Load): AMD nicht anfällig, sonst nur mit `RDCL_NO`.
pub fn meltdown(f: &Faehigkeiten) -> bool {
    !f.amd() && !f.cap(arch_cap::RDCL_NO)
}

/// Meltdown/L1TF: AMD nicht anfällig, sonst nur mit RDCL_NO.
fn kpti_zeile(f: &Faehigkeiten, an: bool, pcid: bool) -> Zustand {
    use Zustand::*;
    match (meltdown(f), an, pcid) {
        (false, false, _) => NichtNoetig(if f.amd() { "AMD" } else { "RDCL_NO" }),
        (false, true, _) => An("erzwungen per Startschalter; diese CPU braucht es nicht"),
        (true, true, true) => An("getrennte Benutzer-Seitentabellen, PCID"),
        (true, true, false) => An("getrennte Benutzer-Seitentabellen, ohne PCID: voller TLB-Flush je Eintritt"),
        (true, false, _) => Ungeschuetzt("Meltdown/L1TF: CPU ohne RDCL_NO, KPTI aus"),
    }
}

/// Wie der Kern sich gegen Spectre v2 schützt.
fn v2_modus(f: &Faehigkeiten) -> V2Modus {
    let eibrs = !f.amd() && f.cap(arch_cap::IBRS_ALL);
    if f.amd() && f.amd_meldet.auto_ibrs {
        V2Modus::AutoIbrs
    } else if eibrs && f.ibrs {
        V2Modus::Eibrs
    } else if f.ibrs {
        V2Modus::IbrsEintritt
    } else {
        V2Modus::Keiner
    }
}

fn v2_zeile(v2: V2Modus) -> Zustand {
    match v2 {
        V2Modus::Eibrs => Zustand::An("eIBRS"),
        V2Modus::AutoIbrs => Zustand::An("AMD AutoIBRS"),
        V2Modus::IbrsEintritt => Zustand::An("IBRS beim Eintritt (teuer: CPU ohne eIBRS)"),
        V2Modus::Keiner => Zustand::Ungeschuetzt("Spectre v2: weder eIBRS noch IBRS (Mikrocode)"),
    }
}

/// BHI: nur Intel (und Unbekannte), nur mit eIBRS eine eigene Lücke.
fn bhi_zeile(f: &Faehigkeiten, v2: V2Modus) -> Zustand {
    use Zustand::*;
    if f.amd() {
        NichtNoetig("AMD")
    } else if f.cap(arch_cap::BHI_NO) {
        NichtNoetig("BHI_NO")
    } else {
        match v2 {
            V2Modus::Eibrs if f.bhi_ctrl => An("BHI_DIS_S"),
            V2Modus::Eibrs => An("Loeschschleife beim Eintritt (kein BHI_DIS_S)"),
            V2Modus::IbrsEintritt => NichtNoetig("altes IBRS deckt BHI"),
            _ => Ungeschuetzt("BHI: kein IBRS"),
        }
    }
}

/// `IA32_SPEC_CTRL` im Kern und im Benutzermodus (nur bei `IbrsEintritt` verschieden).
fn spec_ctrl_werte(f: &Faehigkeiten, v2: V2Modus) -> (u64, u64) {
    let bhi_dis_s = !f.amd() && !f.cap(arch_cap::BHI_NO) && v2 == V2Modus::Eibrs && f.bhi_ctrl;
    let mut kern = 0;
    if v2 == V2Modus::Eibrs || v2 == V2Modus::IbrsEintritt {
        kern |= spec_ctrl::IBRS;
    }
    if bhi_dis_s {
        kern |= spec_ctrl::BHI_DIS_S;
    }
    let benutzer = if v2 == V2Modus::IbrsEintritt { kern & !spec_ctrl::IBRS } else { kern };
    (kern, benutzer)
}

/// STIBP: mit Intel-eIBRS eingeschlossen; sonst wie Linux nur auf Anforderung je Programm ([`spek`]).
fn stibp_zeile(f: &Faehigkeiten) -> Zustand {
    if !f.amd() && f.cap(arch_cap::IBRS_ALL) {
        Zustand::NichtNoetig("eIBRS schliesst STIBP ein")
    } else if f.stibp {
        Zustand::Aus("wie Linux-Voreinstellung; je Programm ueber prctl, ausser bei IBRS beim Eintritt")
    } else {
        Zustand::Aus("nicht vorhanden; nur Programme auf Geschwister-Threads betroffen")
    }
}

/// MDS-Familie (MDS, TAA, MMIO, RFDS): braucht VERW vor dem Rücksprung.
fn verw_noetig(f: &Faehigkeiten) -> bool {
    use arch_cap::*;
    let amd = f.amd();
    let intel = f.hersteller == Hersteller::Intel;
    let mds = !amd && !f.cap(MDS_NO);
    let taa = !amd && f.rtm && !f.cap(TAA_NO);
    let mmio = intel && f.cap(FB_CLEAR) && !(f.cap(SBDR_SSDP_NO) && f.cap(FBSDP_NO) && f.cap(PSDP_NO));
    let rfds = !amd && f.cap(RFDS_CLEAR) && !f.cap(RFDS_NO);
    mds || taa || mmio || rfds
}

fn verw_zeile(f: &Faehigkeiten, noetig: bool) -> Zustand {
    let wirkt = f.md_clear || f.cap(arch_cap::FB_CLEAR) || f.cap(arch_cap::RFDS_CLEAR);
    if !noetig {
        Zustand::NichtNoetig(if f.amd() { "AMD" } else { "MDS_NO, TAA_NO/kein TSX, kein MMIO/RFDS" })
    } else if wirkt {
        Zustand::An("VERW vor dem Ruecksprung")
    } else {
        Zustand::Ungeschuetzt("MDS: Mikrocode ohne MD_CLEAR")
    }
}

/// SSBD: Linux schaltet es nur auf Anforderung ein (kostet Leistung).
fn ssbd_zeile(f: &Faehigkeiten) -> Zustand {
    if (f.amd() && f.amd_meldet.ssb_no) || (!f.amd() && f.cap(arch_cap::SSB_NO)) {
        Zustand::NichtNoetig("SSB_NO")
    } else {
        Zustand::Aus("wie Linux-Voreinstellung (Leistung); je Programm ueber prctl, ausser bei IBRS beim Eintritt")
    }
}

/// GDS (Downfall): Schutz im Mikrocode.
fn gds_zeile(f: &Faehigkeiten) -> Zustand {
    use Zustand::*;
    if f.amd() {
        NichtNoetig("AMD")
    } else if f.cap(arch_cap::GDS_NO) {
        NichtNoetig("GDS_NO")
    } else if f.cap(arch_cap::GDS_CTRL) {
        match f.msr.mcu_opt_ctrl {
            Some(v) if v & GDS_MITG_DIS == 0 => An("Mikrocode"),
            Some(_) => Ungeschuetzt("Downfall: Mikrocode-Schutz abgeschaltet"),
            None => Ungeklaert("MCU_OPT_CTRL nicht lesbar"),
        }
    } else {
        Ungeklaert("weder GDS_NO noch GDS_CTRL")
    }
}

/// AMD-Rücksprungvorhersage (Retbleed, SRSO): ohne `SRSO_NO` IBPB bei jedem Eintritt aus dem Benutzermodus
/// (wie Linux `spec_rstack_overflow=ibpb` bzw. `retbleed=ibpb`; teuer, aber ohne Rücksprung-Training im
/// Kern vollständig): die Vorhersagen des Programms sind verworfen, bevor der Kern einen Rücksprung macht.
fn amd_ret_zeile(f: &Faehigkeiten) -> Zustand {
    if !f.amd() {
        Zustand::NichtNoetig("nur AMD")
    } else if f.amd_meldet.srso_no {
        Zustand::NichtNoetig("SRSO_NO")
    } else if f.ibpb {
        Zustand::An("IBPB bei jedem Eintritt (teuer)")
    } else {
        Zustand::Ungeschuetzt("Retbleed/SRSO: kein IBPB (Mikrocode)")
    }
}

/// IBPB bei jedem Eintritt aus dem Benutzermodus (AMD ohne `SRSO_NO`, mit IBPB).
fn ibpb_eintritt(f: &Faehigkeiten) -> bool {
    f.amd() && !f.amd_meldet.srso_no && f.ibpb
}

/// BHI-Löschschleife beim Eintritt: Intel (und Unbekannte) mit eIBRS, ohne `BHI_NO` und ohne `BHI_DIS_S`.
fn bhi_schleife(f: &Faehigkeiten, v2: V2Modus) -> bool {
    !f.amd() && !f.cap(arch_cap::BHI_NO) && v2 == V2Modus::Eibrs && !f.bhi_ctrl
}

/// Die Zeilen der Übersicht.
fn zeilen(f: &Faehigkeiten, kpti: (bool, bool), v2: V2Modus, verw: bool) -> [(&'static str, Zustand); ZEILEN] {
    use Zustand::*;
    // IBPB beim Wechsel der Rechte; RSB füllen ist eine reine Befehlsfolge (kein Mikrocode,
    // billig), deshalb wie bei Linux immer
    let ibpb = ja(f.ibpb, "bei Wechsel zu anderer uid oder anderen Rechten", "Spectre v2 zwischen Programmen: kein IBPB (Mikrocode)");
    [
        ("smep", ja(f.smep, "CR4.SMEP", "CPU ohne SMEP")),
        ("smap", ja(f.smap, "CR4.SMAP, clac beim Eintritt", "CPU ohne SMAP")),
        ("umip", if f.umip { An("CR4.UMIP") } else { Aus("CPU ohne UMIP; Programme koennen GDT/IDT-Adressen lesen") }),
        ("nx", ja(f.seiten.nx, "EFER.NXE", "CPU ohne NX")),
        ("wp", An("CR0.WP")),
        ("kpti", kpti_zeile(f, kpti.0, kpti.1)),
        ("spectre-v2-kern", v2_zeile(v2)),
        ("bhi", bhi_zeile(f, v2)),
        ("ibpb", ibpb),
        ("rsb-fuellen", An("bei Wechsel des Adressraums")),
        ("stibp", stibp_zeile(f)),
        ("swapgs-lfence", An("lfence nach swapgs (Spectre v1)")),
        ("verw-mds", verw_zeile(f, verw)),
        ("ssbd", ssbd_zeile(f)),
        ("gds", gds_zeile(f)),
        ("amd-retbleed-srso", amd_ret_zeile(f)),
    ]
}

/// Die Entscheidung aus den gemessenen Fähigkeiten. KPTI nur, wenn die CPU es braucht
/// ([`meltdown`]) oder der Startschalter es erzwingt – auf einer CPU mit `RDCL_NO` (Arrow Lake) bleibt
/// es aus und kostet nichts.
pub fn entscheiden(f: &Faehigkeiten, schalter: KptiSchalter) -> Entscheidung {
    let v2 = v2_modus(f);
    let (spec_kern, spec_benutzer) = spec_ctrl_werte(f, v2);
    let verw = verw_noetig(f);
    let kpti = meltdown(f) || schalter != KptiSchalter::Auto;
    let sicht_pcid = f.seiten.pcid && schalter != KptiSchalter::ErzwungenOhnePcid;
    Entscheidung {
        smep: f.smep,
        smap: f.smap,
        umip: f.umip,
        nx: f.seiten.nx,
        v2,
        spec_ctrl_kern: spec_kern,
        spec_ctrl_benutzer: spec_benutzer,
        spec_ctrl_schreiben: f.ibrs && spec_kern != 0,
        wechsel: Wechsel { ibpb: f.ibpb, rsb_fuellen: true },
        verw,
        kpti,
        eintritt: Eintritt { bhi_schleife: bhi_schleife(f, v2), ibpb: ibpb_eintritt(f) },
        sicht_pcid,
        sicht_invpcid: sicht_pcid && f.seiten.invpcid,
        zeilen: zeilen(f, (kpti, sicht_pcid), v2, verw),
    }
}

/// Ein Schreiber für die Übersicht (der Kern nimmt einen `String`, die Tests auch).
pub fn uebersicht(e: &Entscheidung, kopf: &str, out: &mut dyn core::fmt::Write) -> core::fmt::Result {
    writeln!(out, "{kopf}")?;
    for (name, z) in e.zeilen.iter() {
        writeln!(out, "{name:<18} {} ({})", z.wort(), z.grund())?;
    }
    writeln!(out, "luecken {}", e.luecken())
}

pub mod kpti;
pub mod spek;

#[cfg(test)]
mod tests;
