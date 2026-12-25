//! Die eigene Benutzer-Sicht eines Adressraums (`kpti.rs`, OFFEN-PLAN 7.14, 3.16, 2.22): mit KPTI hat jeder eine,
//! ohne KPTI nur ein Programm, das auf einer Adresse besteht, die es nur dort gibt – beim Start (`proc.rs`, `load_elf`)
//! oder von dem Augenblick an, in dem es sie verlangt (`vmplace.rs`, `own_view_first`).
//!
//! Kern- und Benutzer-Sicht liegen in einem 8-KiB-Block (der Eintritt schaltet über Bit 12
//! von CR3 um). Im oberen Benutzerbereich (ab `USER_HIGH`) teilen sich beide Sichten die Tabellen; nur der
//! Eintrag der obersten Ebene wird mitgezogen ([`Sicht::mitziehen`]).
//!
//! **Darunter hat das Programm seine Seiten allein in der Benutzer-Sicht** ([`Sicht::top`]): die Kern-Sicht behält
//! dort die 1:1-Abbildung des Speichers. Der Kern greift nie über eine Benutzeradresse zu, immer über den Rahmen
//! (`translate`, `writable_page`), deshalb fehlt ihm dort nichts – und das Programm bekommt seine festen Adressen
//! unter 2 GiB (Wine, Android-Laufzeit) und von 4 GiB an (ein Windows-Programm ohne Umzugsdaten, meist
//! `0x140000000`), gleich wie viel Speicher die Maschine hat und was die Firmware dort abgelegt hat. Zwischen den
//! Seiten des Programms stehen in dieser Sicht nur die Eintrittsseiten (`kpti::vorlage`): `AddrSpace::next` legt
//! eine eigene Kopie ihrer Tabellen an, wo das Programm daneben etwas bekommt.

use super::{tab, ADDR, KPML4, USER_HIGH};
use core::sync::atomic::Ordering;

/// Einträge der obersten Tabelle unter dem oberen Benutzerbereich.
const UNTERE: usize = (USER_HIGH >> 39) as usize;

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
    /// oberste Tabelle der Benutzer-Sicht (`pml4 + 4096`); 0: keine eigene
    pub(super) upml4: u64,
}

impl Sicht {
    /// Oberste Tabelle eines neuen Adressraums: eine Seite, oder mit einer Benutzer-Sicht (KPTI; `eigen`, wo es geht)
    /// ein 8-KiB-Block (Kern-Sicht, dahinter die Benutzer-Sicht als Kopie der Vorlage). Die Kern-Sicht füllt der Aufrufer.
    pub(super) fn neu(eigen: bool) -> Option<(u64, Sicht)> {
        if !(crate::kpti::an() || eigen && crate::kpti::bereit()) {
            return Some((crate::mem::alloc_page()?, Sicht { upml4: 0 }));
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
        crate::kpti::sicht_entsteht();
        Some((p, Sicht { upml4: p + 4096 }))
    }

    /// Die oberste Tabelle, die nur das Programm sieht, wenn `va` dort hängt; `None`: ohne eigene Sicht, oder im
    /// oberen Benutzerbereich, dessen Tabellen beide Sichten teilen.
    pub(super) fn top(&self, va: u64) -> Option<u64> {
        (self.upml4 != 0 && va < USER_HIGH).then_some(self.upml4)
    }

    /// Die Einträge der obersten Tabelle, unter denen Seiten des Programms allein in der Benutzer-Sicht hängen
    /// (leer ohne eigene Sicht).
    pub(super) fn untere(&self) -> &'static mut [u64] {
        if self.upml4 != 0 {
            &mut tab(self.upml4)[..UNTERE]
        } else {
            &mut []
        }
    }

    /// Eintrag `i` der obersten Tabelle `t` ist jetzt `e`: die Benutzer-Sicht bekommt denselben.
    pub(super) fn mitziehen(&self, t: u64, i: usize, e: u64) {
        if self.upml4 != 0 && t != self.upml4 {
            tab(self.upml4)[i] = e;
        }
    }

    /// Aus `Drop`: die oberste(n) Tabelle(n) freigeben.
    pub(super) fn freigeben(&self, pml4: u64) {
        if self.upml4 != 0 {
            crate::mem::free_run(pml4, 2);
        } else {
            crate::mem::free_page(pml4);
        }
    }
}
