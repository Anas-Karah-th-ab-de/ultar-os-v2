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
    /// NX (CPUID 0x80000001 EDX 20)
    pub nx: bool,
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
    /// AMD meldet: nicht anfällig für Speculative Store Bypass (0x80000008 EBX 26)
    pub amd_ssb_no: bool,
    /// AMD Automatic IBRS (0x80000021 EAX 8; Zen 4 und neuer)
    pub amd_auto_ibrs: bool,
    /// AMD meldet: nicht anfällig für SRSO (0x80000021 EAX 29)
    pub amd_srso_no: bool,
    /// BHI_DIS_S vorhanden (CPUID 7.2 EDX 4)
    pub bhi_ctrl: bool,
    /// Wert von `IA32_ARCH_CAPABILITIES`, wenn CPUID 7 EDX 29 es meldet
    pub arch_cap: Option<u64>,
    /// Wert von `IA32_MCU_OPT_CTRL`, wenn `GDS_CTRL` es meldet
    pub mcu_opt_ctrl: Option<u64>,
}

impl Faehigkeiten {
    fn cap(&self, bit: u64) -> bool {
        self.arch_cap.unwrap_or(0) & bit != 0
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
    /// IBPB beim Wechsel zu einem Prozess mit anderer uid oder anderen Rechten
    pub ibpb_wechsel: bool,
    /// Rücksprungpuffer (RSB) beim Wechsel des Adressraums füllen
    pub rsb_fuellen: bool,
    /// `verw` unmittelbar vor dem Rücksprung in den Benutzermodus
    pub verw: bool,
    /// Zeilen der Übersicht: Name, Zustand
    pub zeilen: [(&'static str, Zustand); ZEILEN],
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

/// Die Entscheidung aus den gemessenen Fähigkeiten. `wp` sagt, ob CR0.WP gesetzt werden kann
/// (auf x86-64 immer); `kpti_gebaut` bleibt `false`, solange der Kern keine getrennten
/// Benutzer-Seitentabellen hat (dann meldet eine betroffene CPU „UNGESCHUETZT (Meltdown …)“).
pub fn entscheiden(f: &Faehigkeiten, kpti_gebaut: bool) -> Entscheidung {
    use arch_cap::*;
    use Zustand::*;
    let amd = f.amd();
    let intel = f.hersteller == Hersteller::Intel;
    let eibrs = !amd && f.cap(IBRS_ALL);

    let ja = |b: bool, an: &'static str, fehlt: &'static str| if b { An(an) } else { Ungeschuetzt(fehlt) };

    // Meltdown/L1TF: AMD nicht anfällig, sonst nur mit RDCL_NO
    let meltdown = !amd && !f.cap(RDCL_NO);
    let kpti = match (meltdown, kpti_gebaut) {
        (false, _) => NichtNoetig(if amd { "AMD" } else { "RDCL_NO" }),
        (true, true) => An("getrennte Benutzer-Seitentabellen"),
        (true, false) => Ungeschuetzt("Meltdown/L1TF: CPU ohne RDCL_NO, KPTI nicht gebaut"),
    };

    // Spectre v2 des Kerns
    let v2 = if amd {
        if f.amd_auto_ibrs {
            V2Modus::AutoIbrs
        } else if f.ibrs {
            V2Modus::IbrsEintritt
        } else {
            V2Modus::Keiner
        }
    } else if eibrs && f.ibrs {
        V2Modus::Eibrs
    } else if f.ibrs {
        V2Modus::IbrsEintritt
    } else {
        V2Modus::Keiner
    };
    let v2_zeile = match v2 {
        V2Modus::Eibrs => An("eIBRS"),
        V2Modus::AutoIbrs => An("AMD AutoIBRS"),
        V2Modus::IbrsEintritt => An("IBRS beim Eintritt (teuer: CPU ohne eIBRS)"),
        V2Modus::Keiner => Ungeschuetzt("Spectre v2: weder eIBRS noch IBRS (Mikrocode)"),
    };

    // BHI: nur Intel (und Unbekannte), nur mit eIBRS eine eigene Lücke
    let bhi_anfaellig = !amd && !f.cap(BHI_NO);
    let bhi_dis_s = bhi_anfaellig && v2 == V2Modus::Eibrs && f.bhi_ctrl;
    let bhi = if amd {
        NichtNoetig("AMD")
    } else if !bhi_anfaellig {
        NichtNoetig("BHI_NO")
    } else {
        match v2 {
            V2Modus::Eibrs if f.bhi_ctrl => An("BHI_DIS_S"),
            V2Modus::Eibrs => Ungeschuetzt("BHI: kein BHI_DIS_S, Loeschschleife nicht gebaut"),
            V2Modus::IbrsEintritt => NichtNoetig("altes IBRS deckt BHI"),
            _ => Ungeschuetzt("BHI: kein IBRS"),
        }
    };

    let mut spec_kern = 0;
    if v2 == V2Modus::Eibrs || v2 == V2Modus::IbrsEintritt {
        spec_kern |= spec_ctrl::IBRS;
    }
    if bhi_dis_s {
        spec_kern |= spec_ctrl::BHI_DIS_S;
    }
    let spec_benutzer = if v2 == V2Modus::IbrsEintritt { spec_kern & !spec_ctrl::IBRS } else { spec_kern };

    // zwischen Programmen: IBPB beim Wechsel der Rechte, RSB füllen bei jedem Wechsel des Adressraums
    let ibpb = ja(f.ibpb, "bei Wechsel zu anderer uid oder anderen Rechten", "Spectre v2 zwischen Programmen: kein IBPB (Mikrocode)");
    // (reine Befehlsfolge, braucht keinen Mikrocode; billig, deshalb wie bei Linux immer)
    let rsb_fuellen = true;
    let rsb = An("bei Wechsel des Adressraums");

    // STIBP: mit Intel-eIBRS eingeschlossen; sonst wie Linux nur auf Anforderung (nicht gebaut)
    let stibp = if eibrs {
        NichtNoetig("eIBRS schliesst STIBP ein")
    } else if f.stibp {
        Aus("wie Linux-Voreinstellung; nur Programme auf Geschwister-Threads betroffen")
    } else {
        Aus("nicht vorhanden; nur Programme auf Geschwister-Threads betroffen")
    };

    // MDS-Familie: VERW vor dem Rücksprung
    let mds = !amd && !f.cap(MDS_NO);
    let taa = !amd && f.rtm && !f.cap(TAA_NO);
    let mmio = intel && f.cap(FB_CLEAR) && !(f.cap(SBDR_SSDP_NO) && f.cap(FBSDP_NO) && f.cap(PSDP_NO));
    let rfds = !amd && f.cap(RFDS_CLEAR) && !f.cap(RFDS_NO);
    let verw_noetig = mds || taa || mmio || rfds;
    let verw_wirkt = f.md_clear || f.cap(FB_CLEAR) || f.cap(RFDS_CLEAR);
    let verw = if !verw_noetig {
        NichtNoetig(if amd { "AMD" } else { "MDS_NO, TAA_NO/kein TSX, kein MMIO/RFDS" })
    } else if verw_wirkt {
        An("VERW vor dem Ruecksprung")
    } else {
        Ungeschuetzt("MDS: Mikrocode ohne MD_CLEAR")
    };

    // SSBD: Linux schaltet es nur auf Anforderung ein (kostet Leistung)
    let ssbd = if (amd && f.amd_ssb_no) || (!amd && f.cap(SSB_NO)) {
        NichtNoetig("SSB_NO")
    } else {
        Aus("wie Linux-Voreinstellung (Leistung); Anforderung je Programm nicht gebaut")
    };

    // GDS (Downfall): Schutz im Mikrocode
    let gds = if amd {
        NichtNoetig("AMD")
    } else if f.cap(GDS_NO) {
        NichtNoetig("GDS_NO")
    } else if f.cap(GDS_CTRL) {
        match f.mcu_opt_ctrl {
            Some(v) if v & GDS_MITG_DIS == 0 => An("Mikrocode"),
            Some(_) => Ungeschuetzt("Downfall: Mikrocode-Schutz abgeschaltet"),
            None => Ungeklaert("MCU_OPT_CTRL nicht lesbar"),
        }
    } else {
        Ungeklaert("weder GDS_NO noch GDS_CTRL")
    };

    // AMD-Rücksprungvorhersage (Retbleed, SRSO): nicht gebaut
    let amd_ret = if !amd {
        NichtNoetig("nur AMD")
    } else if f.amd_srso_no {
        NichtNoetig("SRSO_NO")
    } else {
        Ungeklaert("Retbleed/SRSO: kein Ruecksprung-Training gebaut")
    };

    Entscheidung {
        smep: f.smep,
        smap: f.smap,
        umip: f.umip,
        nx: f.nx,
        v2,
        spec_ctrl_kern: spec_kern,
        spec_ctrl_benutzer: spec_benutzer,
        spec_ctrl_schreiben: f.ibrs && spec_kern != 0,
        ibpb_wechsel: f.ibpb,
        rsb_fuellen,
        verw: verw_noetig,
        zeilen: [
            ("smep", ja(f.smep, "CR4.SMEP", "CPU ohne SMEP")),
            ("smap", ja(f.smap, "CR4.SMAP, clac beim Eintritt", "CPU ohne SMAP")),
            ("umip", if f.umip { An("CR4.UMIP") } else { Aus("CPU ohne UMIP; Programme koennen GDT/IDT-Adressen lesen") }),
            ("nx", ja(f.nx, "EFER.NXE", "CPU ohne NX")),
            ("wp", An("CR0.WP")),
            ("kpti", kpti),
            ("spectre-v2-kern", v2_zeile),
            ("bhi", bhi),
            ("ibpb", ibpb),
            ("rsb-fuellen", rsb),
            ("stibp", stibp),
            ("swapgs-lfence", An("lfence nach swapgs (Spectre v1)")),
            ("verw-mds", verw),
            ("ssbd", ssbd),
            ("gds", gds),
            ("amd-retbleed-srso", amd_ret),
        ],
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

#[cfg(test)]
mod tests {
    use super::arch_cap::*;
    use super::*;

    /// Skylake-Client mit Mikrocode: SMEP/SMAP, IBRS/IBPB, MD_CLEAR, kein ARCH_CAPABILITIES
    fn skylake() -> Faehigkeiten {
        Faehigkeiten {
            hersteller: Hersteller::Intel,
            smep: true,
            smap: true,
            nx: true,
            rtm: true,
            md_clear: true,
            ibrs: true,
            ibpb: true,
            stibp: true,
            ssbd: true,
            ..Default::default()
        }
    }

    /// Core Ultra 9 285H (Arrow Lake H): eIBRS, alle *_NO-Bits außer BHI_NO, BHI_DIS_S vorhanden,
    /// kein TSX. (Werte nach Intels Tabelle; am Gerät noch nicht abgelesen.)
    fn arrow_lake() -> Faehigkeiten {
        Faehigkeiten {
            hersteller: Hersteller::Intel,
            smep: true,
            smap: true,
            umip: true,
            nx: true,
            md_clear: true,
            ibrs: true,
            ibpb: true,
            stibp: true,
            ssbd: true,
            bhi_ctrl: true,
            arch_cap: Some(RDCL_NO | IBRS_ALL | SSB_NO | MDS_NO | TAA_NO | SBDR_SSDP_NO | FBSDP_NO | PSDP_NO | GDS_NO | RFDS_NO),
            ..Default::default()
        }
    }

    /// QEMU `-cpu qemu64` unter TCG: Hersteller AMD, nur NX
    fn qemu64() -> Faehigkeiten {
        Faehigkeiten { hersteller: Hersteller::Amd, hypervisor: true, nx: true, ..Default::default() }
    }

    /// QEMU `-cpu max` unter TCG: Hersteller AMD, SMEP/SMAP/UMIP, keine Spekulations-Bits
    fn qemu_max() -> Faehigkeiten {
        Faehigkeiten { hersteller: Hersteller::Amd, hypervisor: true, smep: true, smap: true, umip: true, nx: true, ..Default::default() }
    }

    #[test]
    fn alt_betroffen_meldet_meltdown_laut() {
        let e = entscheiden(&skylake(), false);
        assert!(matches!(e.zustand("kpti"), Some(Zustand::Ungeschuetzt(g)) if g.contains("Meltdown")));
        assert_eq!(e.v2, V2Modus::IbrsEintritt);
        assert_eq!(e.spec_ctrl_kern, spec_ctrl::IBRS);
        assert_eq!(e.spec_ctrl_benutzer, 0);
        assert!(e.spec_ctrl_schreiben);
        assert!(e.verw, "MDS ohne MDS_NO: VERW");
        assert_eq!(e.zustand("verw-mds"), Some(Zustand::An("VERW vor dem Ruecksprung")));
        assert!(e.ibpb_wechsel && e.rsb_fuellen);
        assert_eq!(e.zustand("bhi"), Some(Zustand::NichtNoetig("altes IBRS deckt BHI")));
        assert!(e.zustand("gds").unwrap().luecke());
        assert!(e.luecken() >= 2);
    }

    #[test]
    fn alt_betroffen_mit_kpti_gebaut() {
        let e = entscheiden(&skylake(), true);
        assert!(matches!(e.zustand("kpti"), Some(Zustand::An(_))));
    }

    #[test]
    fn alt_ohne_mikrocode() {
        let f = Faehigkeiten { md_clear: false, ibrs: false, ibpb: false, stibp: false, ssbd: false, ..skylake() };
        let e = entscheiden(&f, false);
        assert_eq!(e.v2, V2Modus::Keiner);
        assert!(!e.spec_ctrl_schreiben);
        assert!(e.zustand("spectre-v2-kern").unwrap().luecke());
        assert!(e.zustand("ibpb").unwrap().luecke());
        assert!(e.rsb_fuellen, "RSB-Füllen braucht keinen Mikrocode");
        assert!(matches!(e.zustand("verw-mds"), Some(Zustand::Ungeschuetzt(g)) if g.contains("MD_CLEAR")));
        assert!(e.verw, "VERW wird trotzdem versucht");
    }

    #[test]
    fn arrow_lake_nur_das_noetige() {
        let e = entscheiden(&arrow_lake(), false);
        assert_eq!(e.zustand("kpti"), Some(Zustand::NichtNoetig("RDCL_NO")));
        assert_eq!(e.v2, V2Modus::Eibrs);
        assert_eq!(e.spec_ctrl_kern, spec_ctrl::IBRS | spec_ctrl::BHI_DIS_S);
        assert_eq!(e.spec_ctrl_benutzer, e.spec_ctrl_kern, "eIBRS: kein Umschalten beim Eintritt");
        assert!(!e.verw, "MDS_NO/TAA_NO/RFDS_NO: kein VERW");
        assert!(e.ibpb_wechsel && e.rsb_fuellen);
        assert_eq!(e.zustand("stibp"), Some(Zustand::NichtNoetig("eIBRS schliesst STIBP ein")));
        assert_eq!(e.zustand("ssbd"), Some(Zustand::NichtNoetig("SSB_NO")));
        assert_eq!(e.zustand("gds"), Some(Zustand::NichtNoetig("GDS_NO")));
        assert_eq!(e.luecken(), 0);
    }

    #[test]
    fn arrow_lake_mit_bhi_no() {
        let mut f = arrow_lake();
        f.arch_cap = Some(f.arch_cap.unwrap() | BHI_NO);
        let e = entscheiden(&f, false);
        assert_eq!(e.spec_ctrl_kern, spec_ctrl::IBRS);
        assert_eq!(e.zustand("bhi"), Some(Zustand::NichtNoetig("BHI_NO")));
    }

    #[test]
    fn eibrs_ohne_bhi_dis_s_ist_luecke() {
        let f = Faehigkeiten { bhi_ctrl: false, ..arrow_lake() };
        let e = entscheiden(&f, false);
        assert!(e.zustand("bhi").unwrap().luecke());
        assert_eq!(e.spec_ctrl_kern, spec_ctrl::IBRS);
    }

    #[test]
    fn mmio_und_rfds_brauchen_verw() {
        let mut f = arrow_lake();
        f.arch_cap = Some((f.arch_cap.unwrap() & !RFDS_NO) | RFDS_CLEAR);
        assert!(entscheiden(&f, false).verw);
        let mut f = arrow_lake();
        f.arch_cap = Some((f.arch_cap.unwrap() & !FBSDP_NO) | FB_CLEAR);
        assert!(entscheiden(&f, false).verw);
    }

    #[test]
    fn tsx_ohne_taa_no() {
        let mut f = arrow_lake();
        f.rtm = true;
        f.arch_cap = Some(f.arch_cap.unwrap() & !TAA_NO);
        assert!(entscheiden(&f, false).verw);
    }

    #[test]
    fn gds_nach_mikrocode() {
        let mut f = arrow_lake();
        f.arch_cap = Some((f.arch_cap.unwrap() & !GDS_NO) | GDS_CTRL);
        f.mcu_opt_ctrl = Some(0);
        assert_eq!(entscheiden(&f, false).zustand("gds"), Some(Zustand::An("Mikrocode")));
        f.mcu_opt_ctrl = Some(GDS_MITG_DIS);
        assert!(entscheiden(&f, false).zustand("gds").unwrap().luecke());
    }

    #[test]
    fn profil_qemu64() {
        let e = entscheiden(&qemu64(), false);
        assert_eq!(e.zustand("kpti"), Some(Zustand::NichtNoetig("AMD")));
        assert!(!e.smep && !e.smap && !e.umip && e.nx);
        assert!(e.zustand("smep").unwrap().luecke());
        assert!(e.zustand("smap").unwrap().luecke());
        assert_eq!(e.v2, V2Modus::Keiner);
        assert!(!e.spec_ctrl_schreiben && !e.ibpb_wechsel && e.rsb_fuellen && !e.verw);
        assert!(e.zustand("amd-retbleed-srso").unwrap().luecke());
    }

    #[test]
    fn profil_qemu_max() {
        let e = entscheiden(&qemu_max(), false);
        assert!(e.smep && e.smap && e.umip && e.nx);
        assert_eq!(e.zustand("smap"), Some(Zustand::An("CR4.SMAP, clac beim Eintritt")));
        assert_eq!(e.v2, V2Modus::Keiner);
    }

    #[test]
    fn amd_zen4_autoibrs() {
        let f = Faehigkeiten {
            hersteller: Hersteller::Amd,
            smep: true,
            smap: true,
            umip: true,
            nx: true,
            ibrs: true,
            ibpb: true,
            stibp: true,
            ssbd: true,
            amd_auto_ibrs: true,
            ..Default::default()
        };
        let e = entscheiden(&f, false);
        assert_eq!(e.v2, V2Modus::AutoIbrs);
        assert_eq!(e.spec_ctrl_kern, 0);
        assert!(!e.spec_ctrl_schreiben, "AutoIBRS über EFER, nicht SPEC_CTRL");
        assert!(!e.verw);
        assert!(e.zustand("amd-retbleed-srso").unwrap().luecke());
        let e = entscheiden(&Faehigkeiten { amd_srso_no: true, ..f }, false);
        assert_eq!(e.luecken(), 0);
    }

    #[test]
    fn unbekannter_hersteller_gilt_als_anfaellig() {
        let f = Faehigkeiten { smep: true, smap: true, nx: true, ..Default::default() };
        let e = entscheiden(&f, false);
        assert!(e.zustand("kpti").unwrap().luecke());
        assert!(e.verw);
    }

    #[test]
    fn uebersicht_nennt_jede_massnahme() {
        let e = entscheiden(&skylake(), false);
        let mut s = String::new();
        uebersicht(&e, "cpu GenuineIntel", &mut s).unwrap();
        assert!(s.starts_with("cpu GenuineIntel\n"));
        for (n, _) in e.zeilen.iter() {
            assert!(s.contains(n), "{n}");
        }
        assert!(s.contains("kpti               UNGESCHUETZT (Meltdown/L1TF"));
        assert!(s.ends_with(&format!("luecken {}\n", e.luecken())));
    }
}
