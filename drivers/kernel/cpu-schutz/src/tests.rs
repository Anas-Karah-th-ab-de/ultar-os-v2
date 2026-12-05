//! Entscheidungen für bekannte Prozessoren (Skylake, Arrow Lake, QEMU, AMD Zen 4, unbekannt).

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
        msr: Msr {
            arch_cap: Some(RDCL_NO | IBRS_ALL | SSB_NO | MDS_NO | TAA_NO | SBDR_SSDP_NO | FBSDP_NO | PSDP_NO | GDS_NO | RFDS_NO),
            ..Default::default()
        },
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
    f.msr.arch_cap = Some(f.msr.arch_cap.unwrap() | BHI_NO);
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
    f.msr.arch_cap = Some((f.msr.arch_cap.unwrap() & !RFDS_NO) | RFDS_CLEAR);
    assert!(entscheiden(&f, false).verw);
    let mut f = arrow_lake();
    f.msr.arch_cap = Some((f.msr.arch_cap.unwrap() & !FBSDP_NO) | FB_CLEAR);
    assert!(entscheiden(&f, false).verw);
}

#[test]
fn tsx_ohne_taa_no() {
    let mut f = arrow_lake();
    f.rtm = true;
    f.msr.arch_cap = Some(f.msr.arch_cap.unwrap() & !TAA_NO);
    assert!(entscheiden(&f, false).verw);
}

#[test]
fn gds_nach_mikrocode() {
    let mut f = arrow_lake();
    f.msr.arch_cap = Some((f.msr.arch_cap.unwrap() & !GDS_NO) | GDS_CTRL);
    f.msr.mcu_opt_ctrl = Some(0);
    assert_eq!(entscheiden(&f, false).zustand("gds"), Some(Zustand::An("Mikrocode")));
    f.msr.mcu_opt_ctrl = Some(GDS_MITG_DIS);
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
        amd_meldet: AmdMeldungen {
        auto_ibrs: true,
        ..Default::default()
    },
        ..Default::default()
    };
    let e = entscheiden(&f, false);
    assert_eq!(e.v2, V2Modus::AutoIbrs);
    assert_eq!(e.spec_ctrl_kern, 0);
    assert!(!e.spec_ctrl_schreiben, "AutoIBRS über EFER, nicht SPEC_CTRL");
    assert!(!e.verw);
    assert!(e.zustand("amd-retbleed-srso").unwrap().luecke());
    let e = entscheiden(&Faehigkeiten { amd_meldet: AmdMeldungen { srso_no: true, ..f.amd_meldet }, ..f }, false);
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
