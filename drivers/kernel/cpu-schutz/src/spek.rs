//! Spekulation je Programm abschalten: `prctl(PR_GET_SPECULATION_CTRL / PR_SET_SPECULATION_CTRL)`
//! wie Linux (`Documentation/userspace-api/spec_ctrl.rst`), als reine Logik.
//!
//! Ein Faden kann für sich (und alle Kinder, die er danach erzeugt) zwei Arten der Spekulation
//! abschalten lassen:
//!
//! * **Speculative Store Bypass** (`PR_SPEC_STORE_BYPASS`, Spectre v4): `SPEC_CTRL.SSBD`;
//! * **indirekte Sprünge über Geschwister-Threads** (`PR_SPEC_INDIRECT_BRANCH`): `SPEC_CTRL.STIBP`.
//!
//! Der Kern schreibt das Bit beim Fortsetzen des Fadens in `IA32_SPEC_CTRL` ([`spec_ctrl_wert`]).
//! Das geht nur, wo der Kern `SPEC_CTRL` nicht schon beim Eintritt umschaltet (altes IBRS,
//! [`crate::V2Modus::IbrsEintritt`]: dort schriebe der Rücksprung einen Wert für alle) – dort und ohne
//! das CPUID-Bit heißt die Antwort wie bei Linux „nicht steuerbar“ (`ENXIO` beim Setzen), nie still
//! „geschützt“. `PR_SPEC_L1D_FLUSH` ist nicht gebaut (`ENODEV`, wie Linux für Unbekanntes).
//!
//! Regeln wie Linux: `PR_SPEC_FORCE_DISABLE` lässt sich nicht zurücknehmen (`EPERM`);
//! `PR_SPEC_DISABLE_NOEXEC` (nur Store Bypass) gilt bis zum nächsten `execve` ([`Wahl::nach_exec`]);
//! ein Kind erbt die Wahl des Erzeugers; ein unbekannter Wert ist `ERANGE`, Argumente 4 und 5 ungleich
//! null sind `EINVAL`.

use crate::{arch_cap, Entscheidung, Faehigkeiten, V2Modus};

/// `prctl`-Option: Zustand lesen.
pub const PR_GET_SPECULATION_CTRL: u64 = 52;
/// `prctl`-Option: Zustand setzen.
pub const PR_SET_SPECULATION_CTRL: u64 = 53;
/// Art: Speculative Store Bypass.
pub const PR_SPEC_STORE_BYPASS: u64 = 0;
/// Art: indirekte Sprünge (STIBP).
pub const PR_SPEC_INDIRECT_BRANCH: u64 = 1;
/// Art: L1D leeren beim Wechsel (nicht gebaut).
pub const PR_SPEC_L1D_FLUSH: u64 = 2;
/// Antwort: der Prozessor ist nicht betroffen.
pub const PR_SPEC_NOT_AFFECTED: i64 = 0;
/// Antwortbit: je Faden steuerbar.
pub const PR_SPEC_PRCTL: i64 = 1 << 0;
/// Wert/Antwortbit: Spekulation an.
pub const PR_SPEC_ENABLE: i64 = 1 << 1;
/// Wert/Antwortbit: Spekulation aus.
pub const PR_SPEC_DISABLE: i64 = 1 << 2;
/// Wert/Antwortbit: Spekulation aus, nicht zurücknehmbar.
pub const PR_SPEC_FORCE_DISABLE: i64 = 1 << 3;
/// Wert/Antwortbit: Spekulation aus bis zum nächsten `execve` (nur Store Bypass).
pub const PR_SPEC_DISABLE_NOEXEC: i64 = 1 << 4;

/// `SPEC_CTRL.STIBP`.
pub const STIBP: u64 = 1 << 1;
/// `SPEC_CTRL.SSBD`.
pub const SSBD: u64 = 1 << 2;

const EPERM: i64 = 1;
const ENXIO: i64 = 6;
const ENODEV: i64 = 19;
const EINVAL: i64 = 22;
const ERANGE: i64 = 34;

/// Stand einer Art für einen Faden.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stand {
    /// Spekulation an (Voreinstellung)
    #[default]
    Frei,
    /// aus, zurücknehmbar
    Aus,
    /// aus, nicht zurücknehmbar
    AusErzwungen,
    /// aus bis zum nächsten `execve`
    AusBisExec,
}

impl Stand {
    fn aus(self) -> bool {
        self != Stand::Frei
    }
    fn antwort(self) -> i64 {
        match self {
            Stand::Frei => PR_SPEC_ENABLE,
            Stand::Aus => PR_SPEC_DISABLE,
            Stand::AusErzwungen => PR_SPEC_FORCE_DISABLE,
            Stand::AusBisExec => PR_SPEC_DISABLE_NOEXEC,
        }
    }
}

/// Die Wahl eines Fadens; ein Kind bekommt eine Kopie.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wahl {
    /// Speculative Store Bypass
    pub ssb: Stand,
    /// indirekte Sprünge (STIBP)
    pub ib: Stand,
}

impl Wahl {
    /// Was nach `execve` bleibt: `PR_SPEC_DISABLE_NOEXEC` fällt weg, alles andere bleibt.
    pub fn nach_exec(self) -> Wahl {
        Wahl {
            ssb: if self.ssb == Stand::AusBisExec { Stand::Frei } else { self.ssb },
            ib: self.ib,
        }
    }
}

/// Wie eine Art auf diesem Prozessor steht.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lage {
    /// der Prozessor meldet sich als nicht betroffen
    NichtBetroffen,
    /// betroffen, der Kern kann sie je Faden abschalten
    Steuerbar,
    /// betroffen, aber nicht abschaltbar (CPUID-Bit fehlt oder altes IBRS schaltet `SPEC_CTRL`)
    NichtSteuerbar,
}

/// `SPEC_CTRL` je Faden schreiben geht nur, wo der Kern es nicht beim Eintritt umschaltet.
fn je_faden_schreibbar(e: &Entscheidung) -> bool {
    e.v2 != V2Modus::IbrsEintritt
}

/// Die Lage der Art `art` (eine der `PR_SPEC_*`-Arten); `None`: unbekannte oder nicht gebaute Art.
pub fn lage(f: &Faehigkeiten, e: &Entscheidung, art: u64) -> Option<Lage> {
    let amd = f.hersteller == crate::Hersteller::Amd;
    match art {
        PR_SPEC_STORE_BYPASS => {
            let nicht = (amd && f.amd_meldet.ssb_no) || (!amd && f.cap(arch_cap::SSB_NO));
            Some(if nicht {
                Lage::NichtBetroffen
            } else if f.ssbd && je_faden_schreibbar(e) {
                Lage::Steuerbar
            } else {
                Lage::NichtSteuerbar
            })
        }
        PR_SPEC_INDIRECT_BRANCH => {
            // Intel-eIBRS schließt STIBP ein (wie `stibp_zeile`)
            let nicht = !amd && f.cap(arch_cap::IBRS_ALL);
            Some(if nicht {
                Lage::NichtBetroffen
            } else if f.stibp && je_faden_schreibbar(e) {
                Lage::Steuerbar
            } else {
                Lage::NichtSteuerbar
            })
        }
        _ => None,
    }
}

fn stand(w: &Wahl, art: u64) -> Stand {
    if art == PR_SPEC_STORE_BYPASS {
        w.ssb
    } else {
        w.ib
    }
}

/// `PR_GET_SPECULATION_CTRL`: die Antwort (≥ 0) oder `-errno`.
pub fn lesen(f: &Faehigkeiten, e: &Entscheidung, w: &Wahl, art: u64) -> i64 {
    match lage(f, e, art) {
        None => -ENODEV,
        Some(Lage::NichtBetroffen) => PR_SPEC_NOT_AFFECTED,
        // betroffen, Spekulation an, nicht je Faden steuerbar (Linux: ohne PR_SPEC_PRCTL)
        Some(Lage::NichtSteuerbar) => PR_SPEC_ENABLE,
        Some(Lage::Steuerbar) => PR_SPEC_PRCTL | stand(w, art).antwort(),
    }
}

/// `PR_SET_SPECULATION_CTRL(art, wert, a4, a5)`: die neue Wahl oder `-errno`.
pub fn setzen(f: &Faehigkeiten, e: &Entscheidung, w: &Wahl, art: u64, wert: u64, a4: u64, a5: u64) -> Result<Wahl, i64> {
    if a4 != 0 || a5 != 0 {
        return Err(-EINVAL);
    }
    match lage(f, e, art) {
        None => return Err(-ENODEV),
        Some(Lage::NichtBetroffen | Lage::NichtSteuerbar) => return Err(-ENXIO),
        Some(Lage::Steuerbar) => {}
    }
    let alt = stand(w, art);
    let neu = match wert as i64 {
        PR_SPEC_ENABLE if alt == Stand::AusErzwungen => return Err(-EPERM),
        PR_SPEC_ENABLE => Stand::Frei,
        // ein erzwungenes Aus bleibt erzwungen
        PR_SPEC_DISABLE if alt == Stand::AusErzwungen => alt,
        PR_SPEC_DISABLE => Stand::Aus,
        PR_SPEC_FORCE_DISABLE => Stand::AusErzwungen,
        PR_SPEC_DISABLE_NOEXEC if art != PR_SPEC_STORE_BYPASS => return Err(-ERANGE),
        PR_SPEC_DISABLE_NOEXEC if alt == Stand::AusErzwungen => return Err(-EPERM),
        PR_SPEC_DISABLE_NOEXEC => Stand::AusBisExec,
        _ => return Err(-ERANGE),
    };
    let mut w = *w;
    if art == PR_SPEC_STORE_BYPASS {
        w.ssb = neu;
    } else {
        w.ib = neu;
    }
    Ok(w)
}

/// Wert für `IA32_SPEC_CTRL`, während der Faden mit der Wahl `w` läuft: der Wert des Kerns, dazu
/// SSBD/STIBP, wo die Art steuerbar und abgeschaltet ist. `None`: der Kern schreibt `SPEC_CTRL` je
/// Faden nicht (altes IBRS) – dann bleibt das MSR, wie es ist.
pub fn spec_ctrl_wert(f: &Faehigkeiten, e: &Entscheidung, w: &Wahl) -> Option<u64> {
    if !je_faden_schreibbar(e) {
        return None;
    }
    let mut v = e.spec_ctrl_kern;
    if w.ssb.aus() && lage(f, e, PR_SPEC_STORE_BYPASS) == Some(Lage::Steuerbar) {
        v |= SSBD;
    }
    if w.ib.aus() && lage(f, e, PR_SPEC_INDIRECT_BRANCH) == Some(Lage::Steuerbar) {
        v |= STIBP;
    }
    Some(v)
}

/// Ob der Kern `SPEC_CTRL` je Faden überhaupt anfassen muss: nur, wenn eine Art steuerbar ist.
pub fn je_faden_noetig(f: &Faehigkeiten, e: &Entscheidung) -> bool {
    [PR_SPEC_STORE_BYPASS, PR_SPEC_INDIRECT_BRANCH]
        .iter()
        .any(|a| lage(f, e, *a) == Some(Lage::Steuerbar))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{entscheiden, AmdMeldungen, Hersteller, KptiSchalter, Msr};

    /// Intel mit eIBRS, aber ohne SSB_NO (Ice Lake-ähnlich): SPEC_CTRL einmal je Kern, SSBD steuerbar,
    /// STIBP durch eIBRS gedeckt.
    fn eibrs_ohne_ssb_no() -> Faehigkeiten {
        Faehigkeiten {
            hersteller: Hersteller::Intel,
            ibrs: true,
            ibpb: true,
            stibp: true,
            ssbd: true,
            msr: Msr { arch_cap: Some(arch_cap::IBRS_ALL | arch_cap::RDCL_NO), ..Default::default() },
            ..Default::default()
        }
    }

    /// AMD Zen 4 ohne SSB_NO: AutoIBRS, SSBD und STIBP steuerbar.
    fn zen4() -> Faehigkeiten {
        Faehigkeiten {
            hersteller: Hersteller::Amd,
            ibrs: true,
            ibpb: true,
            stibp: true,
            ssbd: true,
            amd_meldet: AmdMeldungen { auto_ibrs: true, ..Default::default() },
            ..Default::default()
        }
    }

    fn e(f: &Faehigkeiten) -> Entscheidung {
        entscheiden(f, KptiSchalter::Auto)
    }

    #[test]
    fn lage_nach_prozessor() {
        let f = eibrs_ohne_ssb_no();
        assert_eq!(lage(&f, &e(&f), PR_SPEC_STORE_BYPASS), Some(Lage::Steuerbar));
        assert_eq!(lage(&f, &e(&f), PR_SPEC_INDIRECT_BRANCH), Some(Lage::NichtBetroffen));
        let z = zen4();
        assert_eq!(lage(&z, &e(&z), PR_SPEC_STORE_BYPASS), Some(Lage::Steuerbar));
        assert_eq!(lage(&z, &e(&z), PR_SPEC_INDIRECT_BRANCH), Some(Lage::Steuerbar));
        // SSB_NO: nicht betroffen
        let mut n = f;
        n.msr.arch_cap = Some(arch_cap::IBRS_ALL | arch_cap::SSB_NO);
        assert_eq!(lage(&n, &e(&n), PR_SPEC_STORE_BYPASS), Some(Lage::NichtBetroffen));
        let mut zn = z;
        zn.amd_meldet.ssb_no = true;
        assert_eq!(lage(&zn, &e(&zn), PR_SPEC_STORE_BYPASS), Some(Lage::NichtBetroffen));
        // ohne SSBD-Bit: betroffen, nicht steuerbar
        let mut o = f;
        o.ssbd = false;
        assert_eq!(lage(&o, &e(&o), PR_SPEC_STORE_BYPASS), Some(Lage::NichtSteuerbar));
        // altes IBRS beim Eintritt (ohne eIBRS): SPEC_CTRL wird beim Rücksprung für alle geschrieben
        let mut alt = f;
        alt.msr.arch_cap = None;
        assert_eq!(e(&alt).v2, V2Modus::IbrsEintritt);
        assert_eq!(lage(&alt, &e(&alt), PR_SPEC_STORE_BYPASS), Some(Lage::NichtSteuerbar));
        assert_eq!(spec_ctrl_wert(&alt, &e(&alt), &Wahl { ssb: Stand::Aus, ib: Stand::Aus }), None);
        // unbekannte und nicht gebaute Arten
        assert_eq!(lage(&f, &e(&f), PR_SPEC_L1D_FLUSH), None);
        assert_eq!(lage(&f, &e(&f), 7), None);
    }

    #[test]
    fn lesen_wie_linux() {
        let f = eibrs_ohne_ssb_no();
        let e = e(&f);
        let w = Wahl::default();
        assert_eq!(lesen(&f, &e, &w, PR_SPEC_STORE_BYPASS), PR_SPEC_PRCTL | PR_SPEC_ENABLE);
        assert_eq!(lesen(&f, &e, &w, PR_SPEC_INDIRECT_BRANCH), PR_SPEC_NOT_AFFECTED);
        assert_eq!(lesen(&f, &e, &w, PR_SPEC_L1D_FLUSH), -ENODEV);
        let mut o = f;
        o.ssbd = false;
        // betroffen und nicht steuerbar heißt nie „nicht betroffen“ (die frühere Antwort 0 log)
        assert_eq!(lesen(&o, &entscheiden(&o, KptiSchalter::Auto), &w, PR_SPEC_STORE_BYPASS), PR_SPEC_ENABLE);
    }

    #[test]
    fn setzen_und_zuruecknehmen() {
        let f = zen4();
        let e = e(&f);
        let w0 = Wahl::default();
        let w1 = setzen(&f, &e, &w0, PR_SPEC_STORE_BYPASS, PR_SPEC_DISABLE as u64, 0, 0).unwrap();
        assert_eq!(lesen(&f, &e, &w1, PR_SPEC_STORE_BYPASS), PR_SPEC_PRCTL | PR_SPEC_DISABLE);
        let w2 = setzen(&f, &e, &w1, PR_SPEC_STORE_BYPASS, PR_SPEC_ENABLE as u64, 0, 0).unwrap();
        assert_eq!(w2, w0);
        // erzwungen: nicht zurücknehmbar, auch nicht über NOEXEC; DISABLE lässt es erzwungen
        let w3 = setzen(&f, &e, &w0, PR_SPEC_STORE_BYPASS, PR_SPEC_FORCE_DISABLE as u64, 0, 0).unwrap();
        assert_eq!(setzen(&f, &e, &w3, PR_SPEC_STORE_BYPASS, PR_SPEC_ENABLE as u64, 0, 0), Err(-EPERM));
        assert_eq!(setzen(&f, &e, &w3, PR_SPEC_STORE_BYPASS, PR_SPEC_DISABLE_NOEXEC as u64, 0, 0), Err(-EPERM));
        assert_eq!(setzen(&f, &e, &w3, PR_SPEC_STORE_BYPASS, PR_SPEC_DISABLE as u64, 0, 0), Ok(w3));
        // NOEXEC nur für Store Bypass; unbekannte Werte ERANGE; Argumente 4/5 EINVAL
        assert_eq!(setzen(&f, &e, &w0, PR_SPEC_INDIRECT_BRANCH, PR_SPEC_DISABLE_NOEXEC as u64, 0, 0), Err(-ERANGE));
        assert_eq!(setzen(&f, &e, &w0, PR_SPEC_STORE_BYPASS, 0, 0, 0), Err(-ERANGE));
        assert_eq!(setzen(&f, &e, &w0, PR_SPEC_STORE_BYPASS, 3, 0, 0), Err(-ERANGE));
        assert_eq!(setzen(&f, &e, &w0, PR_SPEC_STORE_BYPASS, PR_SPEC_DISABLE as u64, 1, 0), Err(-EINVAL));
        assert_eq!(setzen(&f, &e, &w0, PR_SPEC_L1D_FLUSH, PR_SPEC_DISABLE as u64, 0, 0), Err(-ENODEV));
        // nicht betroffen oder nicht steuerbar: ENXIO
        let i = eibrs_ohne_ssb_no();
        let ie = entscheiden(&i, KptiSchalter::Auto);
        assert_eq!(setzen(&i, &ie, &w0, PR_SPEC_INDIRECT_BRANCH, PR_SPEC_DISABLE as u64, 0, 0), Err(-ENXIO));
    }

    #[test]
    fn exec_nimmt_nur_noexec_zurueck() {
        let f = zen4();
        let e = e(&f);
        let w = setzen(&f, &e, &Wahl::default(), PR_SPEC_STORE_BYPASS, PR_SPEC_DISABLE_NOEXEC as u64, 0, 0).unwrap();
        let w = setzen(&f, &e, &w, PR_SPEC_INDIRECT_BRANCH, PR_SPEC_DISABLE as u64, 0, 0).unwrap();
        assert_eq!(lesen(&f, &e, &w, PR_SPEC_STORE_BYPASS), PR_SPEC_PRCTL | PR_SPEC_DISABLE_NOEXEC);
        let nach = w.nach_exec();
        assert_eq!(nach.ssb, Stand::Frei);
        assert_eq!(nach.ib, Stand::Aus);
        let erzw = Wahl { ssb: Stand::AusErzwungen, ib: Stand::Frei };
        assert_eq!(erzw.nach_exec(), erzw);
    }

    #[test]
    fn spec_ctrl_bits() {
        let f = zen4();
        let e = e(&f);
        assert!(je_faden_noetig(&f, &e));
        assert_eq!(spec_ctrl_wert(&f, &e, &Wahl::default()), Some(e.spec_ctrl_kern));
        assert_eq!(spec_ctrl_wert(&f, &e, &Wahl { ssb: Stand::AusBisExec, ib: Stand::Frei }), Some(e.spec_ctrl_kern | SSBD));
        assert_eq!(spec_ctrl_wert(&f, &e, &Wahl { ssb: Stand::Frei, ib: Stand::AusErzwungen }), Some(e.spec_ctrl_kern | STIBP));
        // eIBRS: STIBP nicht steuerbar (gedeckt) – das Bit wird nicht gesetzt, IBRS bleibt
        let i = eibrs_ohne_ssb_no();
        let ie = entscheiden(&i, KptiSchalter::Auto);
        let v = spec_ctrl_wert(&i, &ie, &Wahl { ssb: Stand::Aus, ib: Stand::Aus }).unwrap();
        assert_eq!(v, ie.spec_ctrl_kern | SSBD);
        assert!(v & crate::spec_ctrl::IBRS != 0);
        // nichts steuerbar: der Kern fasst SPEC_CTRL je Faden nicht an
        let mut n = i;
        n.msr.arch_cap = Some(arch_cap::IBRS_ALL | arch_cap::SSB_NO);
        assert!(!je_faden_noetig(&n, &entscheiden(&n, KptiSchalter::Auto)));
    }
}
