//! Entscheidungen für bekannte Prozessoren (Skylake, Arrow Lake, QEMU, AMD Zen 4, unbekannt).

use super::arch_cap::*;
use super::*;

/// Skylake-Client mit Mikrocode: SMEP/SMAP, IBRS/IBPB, MD_CLEAR, kein ARCH_CAPABILITIES
fn skylake() -> Faehigkeiten {
    Faehigkeiten {
        hersteller: Hersteller::Intel,
        smep: true,
        smap: true,
        seiten: Seitentabellen { nx: true, ..Default::default() },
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
        seiten: Seitentabellen { nx: true, ..Default::default() },
        md_clear: true,
        ibrs: true,
        ibpb: true,
        stibp: true,
        ssbd: true,
        bhi_ctrl: true,
        msr: Msr {
            arch_cap: Some(RDCL_NO | IBRS_ALL | SSB_NO | MDS_NO | TAA_NO | SBDR_SSDP_NO | FBSDP_NO | PSDP_NO | GDS_NO | RFDS_NO),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// QEMU `-cpu qemu64` unter TCG: Hersteller AMD, nur NX
fn qemu64() -> Faehigkeiten {
    Faehigkeiten { hersteller: Hersteller::Amd, hypervisor: true, seiten: Seitentabellen { nx: true, ..Default::default() }, ..Default::default() }
}

/// QEMU `-cpu max` unter TCG: Hersteller AMD, SMEP/SMAP/UMIP, keine Spekulations-Bits
fn qemu_max() -> Faehigkeiten {
    Faehigkeiten { hersteller: Hersteller::Amd, hypervisor: true, smep: true, smap: true, umip: true, seiten: Seitentabellen { nx: true, ..Default::default() }, ..Default::default() }
}

#[test]
fn alt_betroffen_bekommt_kpti() {
    let e = entscheiden(&skylake(), KptiSchalter::Auto);
    assert!(e.kpti, "Skylake ohne RDCL_NO: KPTI an");
    assert!(!e.sicht_pcid, "Profil ohne PCID: voller Flush");
    assert!(matches!(e.zustand("kpti"), Some(Zustand::An(g)) if g.contains("ohne PCID")));
    assert_eq!(e.v2, V2Modus::IbrsEintritt);
    assert_eq!(e.spec_ctrl_kern, spec_ctrl::IBRS);
    assert_eq!(e.spec_ctrl_benutzer, 0);
    assert!(e.spec_ctrl_schreiben);
    assert!(e.verw, "MDS ohne MDS_NO: VERW");
    assert_eq!(e.zustand("verw-mds"), Some(Zustand::An("VERW vor dem Ruecksprung")));
    assert!(e.wechsel.ibpb && e.wechsel.rsb_fuellen);
    assert_eq!(e.zustand("bhi"), Some(Zustand::NichtNoetig("altes IBRS deckt BHI")));
    assert!(e.zustand("gds").unwrap().luecke());
    assert!(e.luecken() >= 1, "gds bleibt Lücke; kpti ist keine mehr");
}

#[test]
fn alt_betroffen_mit_pcid() {
    let f = Faehigkeiten { seiten: Seitentabellen { nx: true, pcid: true, invpcid: true }, ..skylake() };
    let e = entscheiden(&f, KptiSchalter::Auto);
    assert!(e.kpti && e.sicht_pcid && e.sicht_invpcid);
    assert_eq!(e.zustand("kpti"), Some(Zustand::An("getrennte Benutzer-Seitentabellen, PCID")));
    let e = entscheiden(&f, KptiSchalter::ErzwungenOhnePcid);
    assert!(e.kpti && !e.sicht_pcid && !e.sicht_invpcid);
    let e = entscheiden(&Faehigkeiten { seiten: Seitentabellen { invpcid: false, ..f.seiten }, ..f }, KptiSchalter::Auto);
    assert!(e.sicht_pcid && !e.sicht_invpcid);
}

#[test]
fn kpti_nur_wenn_noetig_oder_erzwungen() {
    let a = Faehigkeiten { seiten: Seitentabellen { nx: true, pcid: true, invpcid: true }, ..arrow_lake() };
    let e = entscheiden(&a, KptiSchalter::Auto);
    assert!(!e.kpti && e.sicht_pcid && e.sicht_invpcid, "ohne KPTI: PCID für einzelne eigene Sichten");
    assert!(!entscheiden(&a, KptiSchalter::Auto).kpti, "Arrow Lake (RDCL_NO): kein KPTI, kein Leistungsverlust");
    let e = entscheiden(&a, KptiSchalter::Erzwungen);
    assert!(e.kpti && e.sicht_pcid);
    assert!(matches!(e.zustand("kpti"), Some(Zustand::An(g)) if g.contains("erzwungen")));
    assert!(!entscheiden(&qemu_max(), KptiSchalter::Auto).kpti, "AMD: nicht anfällig");
    let e = entscheiden(&qemu_max(), KptiSchalter::Erzwungen);
    assert!(e.kpti && !e.sicht_pcid, "QEMU max ohne PCID-Bit: ohne PCID");
    assert!(meltdown(&skylake()) && !meltdown(&arrow_lake()) && !meltdown(&qemu64()));
}

#[test]
fn kpti_cr3_werte() {
    use crate::kpti::*;
    let k = 0x1234_6000;
    assert_eq!(cr3_benutzer(k, false, true), 0x1234_7800);
    assert_eq!(cr3_benutzer(k, true, true), 0x1234_7800 | CR3_NOFLUSH);
    assert_eq!(cr3_benutzer(k, true, false), 0x1234_7800);
    assert_eq!(cr3_kern(0x1234_7800, true), k | CR3_NOFLUSH);
    assert_eq!(cr3_kern(0x1234_7800 | CR3_NOFLUSH, false), k);
    assert!(ist_benutzer_sicht(0x1234_7800) && !ist_benutzer_sicht(k));
    // die eine Tabelle eines Programms ohne eigene Sicht, auf einer ungeraden Seite
    assert!(!ist_benutzer_sicht(0x1234_5000));
}

#[test]
fn kpti_schalter_lesen() {
    use crate::kpti::schalter;
    assert_eq!(schalter(b"an\n"), KptiSchalter::Erzwungen);
    assert_eq!(schalter(b"  on"), KptiSchalter::Erzwungen);
    assert_eq!(schalter(b"an-ohne-pcid"), KptiSchalter::ErzwungenOhnePcid);
    assert_eq!(schalter(b"nopcid\n"), KptiSchalter::ErzwungenOhnePcid);
    assert_eq!(schalter(b"aus"), KptiSchalter::Auto, "abschalten gibt es nicht");
    assert_eq!(schalter(b""), KptiSchalter::Auto);
    assert_eq!(schalter(b"anders"), KptiSchalter::Auto);
}

#[test]
fn kpti_kollision_mit_benutzerfenster() {
    use crate::kpti::kollidiert;
    let fenster = [(0x40_0000, 0x1000_0000), (0x7c00_0000, 0x8000_0000)];
    assert!(!kollidiert(0x1000_0000, 0x1000_3000, &fenster), "direkt hinter dem Fenster");
    assert!(kollidiert(0xfff_f000, 0x1000_1000, &fenster), "reicht ins Fenster");
    assert!(!kollidiert(0x20_1000, 0x20_2000, &fenster[..1]));
    assert!(!kollidiert(0x3f_f000, 0x40_0000, &fenster), "endet am Fensteranfang");
    assert!(!kollidiert(0x5000_0000, 0x5000_0000, &fenster), "leer");
    assert!(kollidiert(0x7bff_0000, 0x7c00_1000, &fenster));
    // innerhalb derselben 2-MiB-Seite wie das Fenster: zählt als Kollision
    assert!(kollidiert(0x8000_0000 - 0x1000, 0x8000_0000, &fenster));
}

#[test]
fn kpti_bericht_zaehlt_fremde_seiten() {
    use crate::kpti::Bericht;
    let erlaubt = [(0x10_0000, 0x10_2000)];
    let mut b = Bericht::default();
    b.seite(0x40_0000, true, &erlaubt);
    b.seite(0x10_0000, false, &erlaubt);
    b.seite(0x10_1000, false, &erlaubt);
    assert_eq!((b.benutzer, b.kern, b.fremd), (1, 2, 0));
    b.seite(0x10_2000, false, &erlaubt);
    b.seite(0x20_0000, false, &erlaubt);
    assert_eq!(b.fremd, 2);
    assert_eq!(b.erste_fremde, Some(0x10_2000));
}

#[test]
fn alt_ohne_mikrocode() {
    let f = Faehigkeiten { md_clear: false, ibrs: false, ibpb: false, stibp: false, ssbd: false, ..skylake() };
    let e = entscheiden(&f, KptiSchalter::Auto);
    assert_eq!(e.v2, V2Modus::Keiner);
    assert!(!e.spec_ctrl_schreiben);
    assert!(e.zustand("spectre-v2-kern").unwrap().luecke());
    assert!(e.zustand("ibpb").unwrap().luecke());
    assert!(e.wechsel.rsb_fuellen, "RSB-Füllen braucht keinen Mikrocode");
    assert!(matches!(e.zustand("verw-mds"), Some(Zustand::Ungeschuetzt(g)) if g.contains("MD_CLEAR")));
    assert!(e.verw, "VERW wird trotzdem versucht");
}

#[test]
fn arrow_lake_nur_das_noetige() {
    let e = entscheiden(&arrow_lake(), KptiSchalter::Auto);
    assert_eq!(e.zustand("kpti"), Some(Zustand::NichtNoetig("RDCL_NO")));
    assert_eq!(e.v2, V2Modus::Eibrs);
    assert_eq!(e.spec_ctrl_kern, spec_ctrl::IBRS | spec_ctrl::BHI_DIS_S);
    assert_eq!(e.spec_ctrl_benutzer, e.spec_ctrl_kern, "eIBRS: kein Umschalten beim Eintritt");
    assert!(!e.verw, "MDS_NO/TAA_NO/RFDS_NO: kein VERW");
    assert!(e.wechsel.ibpb && e.wechsel.rsb_fuellen);
    assert_eq!(e.zustand("stibp"), Some(Zustand::NichtNoetig("eIBRS schliesst STIBP ein")));
    assert_eq!(e.zustand("ssbd"), Some(Zustand::NichtNoetig("SSB_NO")));
    assert_eq!(e.zustand("gds"), Some(Zustand::NichtNoetig("GDS_NO")));
    assert_eq!(e.luecken(), 0);
}

#[test]
fn arrow_lake_mit_bhi_no() {
    let mut f = arrow_lake();
    f.msr.arch_cap = Some(f.msr.arch_cap.unwrap() | BHI_NO);
    let e = entscheiden(&f, KptiSchalter::Auto);
    assert_eq!(e.spec_ctrl_kern, spec_ctrl::IBRS);
    assert_eq!(e.zustand("bhi"), Some(Zustand::NichtNoetig("BHI_NO")));
}

#[test]
fn eibrs_ohne_bhi_dis_s_ist_luecke() {
    let f = Faehigkeiten { bhi_ctrl: false, ..arrow_lake() };
    let e = entscheiden(&f, KptiSchalter::Auto);
    // seit 21.12.2026: Löschschleife beim Eintritt statt Lücke; SPEC_CTRL bleibt ohne BHI_DIS_S
    assert_eq!(e.zustand("bhi"), Some(Zustand::An("Loeschschleife beim Eintritt (kein BHI_DIS_S)")));
    assert!(e.eintritt.bhi_schleife && !e.eintritt.ibpb);
    assert_eq!(e.spec_ctrl_kern, spec_ctrl::IBRS);
    // mit BHI_DIS_S oder BHI_NO keine Schleife; altes IBRS deckt BHI
    assert!(!entscheiden(&arrow_lake(), KptiSchalter::Auto).eintritt.bhi_schleife);
    let mut n = f;
    n.msr.arch_cap = Some(n.msr.arch_cap.unwrap() | BHI_NO);
    assert!(!entscheiden(&n, KptiSchalter::Auto).eintritt.bhi_schleife);
    assert!(!entscheiden(&skylake(), KptiSchalter::Auto).eintritt.bhi_schleife);
}

#[test]
fn mmio_und_rfds_brauchen_verw() {
    let mut f = arrow_lake();
    f.msr.arch_cap = Some((f.msr.arch_cap.unwrap() & !RFDS_NO) | RFDS_CLEAR);
    assert!(entscheiden(&f, KptiSchalter::Auto).verw);
    let mut f = arrow_lake();
    f.msr.arch_cap = Some((f.msr.arch_cap.unwrap() & !FBSDP_NO) | FB_CLEAR);
    assert!(entscheiden(&f, KptiSchalter::Auto).verw);
}

#[test]
fn tsx_ohne_taa_no() {
    let mut f = arrow_lake();
    f.rtm = true;
    f.msr.arch_cap = Some(f.msr.arch_cap.unwrap() & !TAA_NO);
    assert!(entscheiden(&f, KptiSchalter::Auto).verw);
}

#[test]
fn gds_nach_mikrocode() {
    let mut f = arrow_lake();
    f.msr.arch_cap = Some((f.msr.arch_cap.unwrap() & !GDS_NO) | GDS_CTRL);
    f.msr.mcu_opt_ctrl = Some(0);
    assert_eq!(entscheiden(&f, KptiSchalter::Auto).zustand("gds"), Some(Zustand::An("Mikrocode")));
    f.msr.mcu_opt_ctrl = Some(GDS_MITG_DIS);
    assert!(entscheiden(&f, KptiSchalter::Auto).zustand("gds").unwrap().luecke());
}

#[test]
fn profil_qemu64() {
    let e = entscheiden(&qemu64(), KptiSchalter::Auto);
    assert_eq!(e.zustand("kpti"), Some(Zustand::NichtNoetig("AMD")));
    assert!(!e.smep && !e.smap && !e.umip && e.nx);
    assert!(e.zustand("smep").unwrap().luecke());
    assert!(e.zustand("smap").unwrap().luecke());
    assert_eq!(e.v2, V2Modus::Keiner);
    assert!(!e.spec_ctrl_schreiben && !e.wechsel.ibpb && e.wechsel.rsb_fuellen && !e.verw);
    // AMD ohne IBPB: kein Schutz möglich, laut gemeldet
    assert!(e.zustand("amd-retbleed-srso").unwrap().luecke());
    assert!(!e.eintritt.ibpb);
}

#[test]
fn profil_qemu_max() {
    let e = entscheiden(&qemu_max(), KptiSchalter::Auto);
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
        seiten: Seitentabellen { nx: true, ..Default::default() },
        ibrs: true,
        ibpb: true,
        stibp: true,
        ssbd: true,
        amd_meldet: AmdMeldungen {
        auto_ibrs: true,
        ..Default::default()
    },
        ..Default::default()
    };
    let e = entscheiden(&f, KptiSchalter::Auto);
    assert_eq!(e.v2, V2Modus::AutoIbrs);
    assert_eq!(e.spec_ctrl_kern, 0);
    assert!(!e.spec_ctrl_schreiben, "AutoIBRS über EFER, nicht SPEC_CTRL");
    assert!(!e.verw);
    // Zen 4 ohne SRSO_NO, mit IBPB: IBPB bei jedem Eintritt, keine Lücke mehr
    assert_eq!(e.zustand("amd-retbleed-srso"), Some(Zustand::An("IBPB bei jedem Eintritt (teuer)")));
    assert!(e.eintritt.ibpb && !e.eintritt.bhi_schleife);
    assert_eq!(e.luecken(), 0);
    let e = entscheiden(&Faehigkeiten { amd_meldet: AmdMeldungen { srso_no: true, ..f.amd_meldet }, ..f }, KptiSchalter::Auto);
    assert_eq!(e.luecken(), 0);
    assert!(!e.eintritt.ibpb);
}

#[test]
fn unbekannter_hersteller_gilt_als_anfaellig() {
    let f = Faehigkeiten { smep: true, smap: true, seiten: Seitentabellen { nx: true, ..Default::default() }, ..Default::default() };
    let e = entscheiden(&f, KptiSchalter::Auto);
    assert!(e.kpti && !e.zustand("kpti").unwrap().luecke(), "unbekannter Hersteller: KPTI an");
    assert!(e.verw);
}

#[test]
fn uebersicht_nennt_jede_massnahme() {
    let e = entscheiden(&skylake(), KptiSchalter::Auto);
    let mut s = String::new();
    uebersicht(&e, "cpu GenuineIntel", &mut s).unwrap();
    assert!(s.starts_with("cpu GenuineIntel\n"));
    for (n, _) in e.zeilen.iter() {
        assert!(s.contains(n), "{n}");
    }
    assert!(s.contains("kpti               an (getrennte Benutzer-Seitentabellen"));
    assert!(s.ends_with(&format!("luecken {}\n", e.luecken())));
}
