//! KPTI: die Benutzer-Sicht eines Adressraums (`kpti.rs`, OFFEN-PLAN 7.14).
//!
//! Mit KPTI liegen Kern- und Benutzer-Sicht in einem 8-KiB-Block (der Eintritt schaltet über Bit 12
//! von CR3 um). Beide Sichten teilen sich die Tabellen der Benutzerseiten. Eine Tabelle, die Kern-
//! und Benutzereinträge mischt (die Kopie einer Kern-Tabelle über den niedrigen Fenstern), hat in der
//! Benutzer-Sicht einen *Schatten*: an Stelle der Kerneinträge steht dort nur der Kern-Anteil der
//! Vorlage (`kpti::vorlage`). [`Weg`] zieht die Benutzer-Sicht in `AddrSpace::leaf` nach.

use super::{tab, AddrSpace, ADDR, HUGE, KPML4, OWN, P};
use core::sync::atomic::Ordering;

/// Gemischte Tabellen je Adressraum höchstens: die Kopie der Kern-Tabelle über den niedrigen
/// Fenstern (PML4[0]) und ihre Verzeichnisse für die ersten 2 GiB brauchen drei.
const SCHATTEN: usize = 8;

/// Adressbits eines Tabelleneintrags.
pub const ADDR_MASK: u64 = ADDR;

/// Eine Tabelle über ihre physische Adresse (Identität).
pub fn tabelle(pa: u64) -> &'static mut [u64; 512] {
    tab(pa)
}

/// Die Kern-Tabelle durch eine Kopie ersetzen und laden (KPTI: auf gerader Seite, `kpti.rs`).
///
/// # Safety
/// Nur auf dem ersten Kern, bevor ein Prozess oder ein weiterer Kern existiert; `neu` bildet alles ab
/// wie die alte Kern-Tabelle.
// SAFETY: (for the checker) the caller guarantees the conditions above.
pub unsafe fn kern_tabelle_setzen(neu: u64) {
    KPML4.store(neu, Ordering::Relaxed);
    // SAFETY: `neu` is a copy of the loaded kernel table (caller), so every mapping stays.
    unsafe { core::arch::asm!("mov cr3, {}", in(reg) neu) };
}

/// Die Benutzer-Sicht eines Adressraums.
pub(super) struct Sicht {
    /// oberste Tabelle der Benutzer-Sicht (`pml4 + 4096`); 0 ohne KPTI
    pub(super) upml4: u64,
    /// (Tabelle der Kern-Sicht, ihr Schatten); 0 = frei
    schatten: spin::Mutex<[(u64, u64); SCHATTEN]>,
}

impl Sicht {
    /// Oberste Tabelle eines neuen Adressraums: ohne KPTI eine Seite, mit KPTI ein 8-KiB-Block
    /// (Kern-Sicht, dahinter die Benutzer-Sicht als Kopie der Vorlage). Die Kern-Sicht füllt der Aufrufer.
    pub(super) fn neu() -> Option<(u64, Sicht)> {
        let sicht = |u| Sicht {
            upml4: u,
            schatten: spin::Mutex::new([(0, 0); SCHATTEN]),
        };
        if !crate::kpti::an() {
            return Some((crate::mem::alloc_page()?, sicht(0)));
        }
        let p = match crate::mem::alloc_run(2, crate::heap::context(), true) {
            Ok(p) => p,
            Err(d) => {
                crate::heap::note_denial(d);
                return None;
            }
        };
        if p & 0x1fff != 0 {
            crate::mem::free_run(p, 2);
            return None;
        }
        tab(p + 4096).copy_from_slice(tab(crate::kpti::vorlage()));
        Some((p, sicht(p + 4096)))
    }

    /// Aus `Drop`: die Schatten und die oberste(n) Tabelle(n) freigeben.
    pub(super) fn freigeben(&mut self, pml4: u64) {
        for &(k, s) in self.schatten.get_mut().iter() {
            if k != 0 {
                crate::mem::free_page(s);
            }
        }
        if self.upml4 != 0 {
            crate::mem::free_run(pml4, 2);
        } else {
            crate::mem::free_page(pml4);
        }
    }
}

/// Der Weg durch die Benutzer-Sicht, Ebene für Ebene neben dem der Kern-Sicht.
pub(super) struct Weg {
    /// Tabelle der Benutzer-Sicht an dieser Stelle, wenn sie eine eigene hat (oberste oder Schatten);
    /// 0: ab hier gehört die Tabelle beiden Sichten, oder kein KPTI
    s: u64,
    /// Tabelle der Vorlage an derselben Stelle (Kern-Anteil der Benutzer-Sicht), 0 = keine
    m: u64,
}

impl Weg {
    pub(super) fn neu(sp: &AddrSpace) -> Weg {
        let s = sp.sicht.upml4;
        Weg {
            s,
            m: if s != 0 { crate::kpti::vorlage() } else { 0 },
        }
    }

    /// Vor `AddrSpace::next` auf Ebene `lvl` (0 = PML4) mit dem Eintrag `old`: wird gleich eine
    /// Kern-Tabelle für den Prozess kopiert, mischt die Kopie Kern- und Benutzereinträge – die Seite
    /// ihres Schattens entsteht vorher. `Err`: kein Speicher, kein freier Platz, oder eine Kern-Tabelle
    /// aus 4-KiB-Seiten unter einem Benutzerfenster (gibt es nicht: die Kern-Abbildung hat 2-MiB-Seiten,
    /// `guard::copy_pd` macht Wächter wieder groß).
    pub(super) fn vorher(&self, sp: &AddrSpace, lvl: usize, old: u64) -> Result<Option<u64>, ()> {
        if self.s == 0 || old & P == 0 || old & OWN != 0 || old & HUGE != 0 {
            return Ok(None);
        }
        if lvl == 2 || sp.sicht.schatten.lock().iter().all(|x| x.0 != 0) {
            return Err(());
        }
        crate::mem::alloc_page().map(Some).ok_or(())
    }

    /// Nach `next`: Eintrag `i` der Benutzer-Sicht nachziehen. `e`: der Eintrag der Kern-Sicht jetzt,
    /// `child` seine Tabelle, `neu` die Seite aus [`Weg::vorher`].
    pub(super) fn nachher(
        &mut self,
        sp: &AddrSpace,
        i: usize,
        e: u64,
        child: u64,
        neu: Option<u64>,
    ) {
        let x = if self.m != 0 { tab(self.m)[i] } else { 0 };
        let mc = if x & P != 0 && x & HUGE == 0 {
            x & ADDR
        } else {
            0
        };
        if self.s != 0 {
            let sc = match neu {
                Some(n) => {
                    if mc != 0 {
                        tab(n).copy_from_slice(tab(mc));
                    }
                    if let Some(f) = sp.sicht.schatten.lock().iter_mut().find(|x| x.0 == 0) {
                        *f = (child, n);
                    }
                    n
                }
                None => sp
                    .sicht
                    .schatten
                    .lock()
                    .iter()
                    .find(|x| x.0 == child)
                    .map_or(0, |x| x.1),
            };
            let want = if sc != 0 { sc | (e & !ADDR) } else { e };
            let se = &mut tab(self.s)[i];
            if *se != want {
                if *se & P != 0 {
                    // ein Eintrag der Benutzer-Sicht wurde ersetzt (Vorlage → eigener Schatten)
                    crate::kpti::benutzer_tlb_veraltet();
                }
                *se = want;
            }
            self.s = sc;
        }
        self.m = mc;
    }
}
