//! Reine Teile von KPTI (getrennte Benutzer-Seitentabellen gegen Meltdown), die der Kern
//! (`kernel/ultar-kern/src/kpti.rs`) benutzt: Werte von CR3 für beide Sichten, der Startschalter,
//! die Prüfung, ob der Kern-Anteil der Benutzer-Sicht mit einem Benutzerfenster kollidiert, und die
//! Auswertung der Benutzer-Sicht für `/proc/ultar/kpti`.
//!
//! Aufbau: je Adressraum zwei oberste Tabellen in einem 8-KiB-Block – die Kern-Sicht (volle
//! Abbildung) auf der geraden Seite, die Benutzer-Sicht (Benutzerhälfte + Eintritts-Trampolin,
//! IDT/GDT/TSS, Daten und Stapel je CPU) direkt dahinter. Umschalten heißt Bit 12 von CR3 setzen
//! oder löschen; Bit 11 kommt dazu (mit PCID Kennung 0 = Kern-Sicht, 0x800 = Benutzer-Sicht) und
//! mit PCID beim Eintritt das NOFLUSH-Bit 63. So braucht der Eintritt kein Register außer dem, das er
//! umschreibt, und keinen Speicherzugriff vor dem Umschalten.

use crate::KptiSchalter;

/// Bits von CR3, in denen sich die beiden Sichten unterscheiden: Bit 12 (zweite Seite des
/// 8-KiB-Blocks) und Bit 11 (PCID 0x800 der Benutzer-Sicht; ohne PCID von der CPU übergangen, es
/// kennzeichnet die Sicht trotzdem).
pub const CR3_BENUTZER: u64 = 0x1800;
/// NOFLUSH (Bit 63 beim Schreiben von CR3 mit PCID): die Übersetzungen der Kennung bleiben.
pub const CR3_NOFLUSH: u64 = 1 << 63;
/// PCID der Benutzer-Sicht.
pub const PCID_BENUTZER: u64 = 0x800;
/// Größe einer Seite eines Benutzerfensters im Kern (die Kern-Abbildung hat 2-MiB-Seiten).
pub const GROSSSEITE: u64 = 0x20_0000;

/// CR3 der Benutzer-Sicht zu einem CR3 der Kern-Sicht. `noflush`: mit PCID die Übersetzungen
/// der Benutzer-Kennung behalten (nicht nach einem Wechsel des Adressraums oder einem Shootdown).
pub fn cr3_benutzer(kern: u64, pcid: bool, noflush: bool) -> u64 {
    let v = (kern & !CR3_NOFLUSH) | CR3_BENUTZER;
    if pcid && noflush {
        v | CR3_NOFLUSH
    } else {
        v
    }
}

/// CR3 der Kern-Sicht beim Eintritt (mit PCID immer NOFLUSH: Kern-Übersetzungen bleiben gültig).
pub fn cr3_kern(benutzer: u64, pcid: bool) -> u64 {
    let v = benutzer & !CR3_BENUTZER & !CR3_NOFLUSH;
    if pcid {
        v | CR3_NOFLUSH
    } else {
        v
    }
}

/// Ob ein gelesener CR3-Wert eine Benutzer-Sicht ist: am Eintritt aus dem Programm und im Kernmodus während des
/// kurzen Fensters am Rücksprung (NMI, #GP am `iretq`). Bit 12 sagt es nicht: Ohne KPTI für alle haben nur
/// einzelne Programme zwei Sichten, und die Tabelle der übrigen kann auf einer ungeraden Seite liegen.
pub fn ist_benutzer_sicht(cr3: u64) -> bool {
    cr3 & PCID_BENUTZER != 0
}

/// Schalter aus dem Inhalt der Datei `\ultar\kpti` oder dem Wert von `ultar.kpti=`: das erste
/// Wort `an`/`on` erzwingt KPTI, `an-ohne-pcid`/`nopcid` erzwingt es ohne PCID; alles andere
/// (auch `auto` oder eine leere Datei) überlässt es der CPU. Ein Abschalten gibt es nicht: eine
/// betroffene CPU bekommt KPTI immer.
pub fn schalter(text: &[u8]) -> KptiSchalter {
    let wort = text.split(|b| b.is_ascii_whitespace()).find(|w| !w.is_empty()).unwrap_or(&[]);
    match wort {
        b"an" | b"on" | b"1" => KptiSchalter::Erzwungen,
        b"an-ohne-pcid" | b"nopcid" => KptiSchalter::ErzwungenOhnePcid,
        _ => KptiSchalter::Auto,
    }
}

/// Ob ein Bereich `[anfang, ende)` des Kern-Anteils der Benutzer-Sicht eine 2-MiB-Seite mit einem
/// Benutzerfenster teilt. Dann ginge die Abbildung verloren, sobald das Programm dort Speicher
/// bekommt – KPTI wird in dem Fall nicht eingeschaltet und laut gemeldet.
pub fn kollidiert(anfang: u64, ende: u64, fenster: &[(u64, u64)]) -> bool {
    if ende <= anfang {
        return false;
    }
    let a = anfang & !(GROSSSEITE - 1);
    let e = (ende + GROSSSEITE - 1) & !(GROSSSEITE - 1);
    fenster.iter().any(|&(fa, fe)| a < fe && fa < e)
}

/// Auswertung einer Benutzer-Sicht: jede abgebildete Seite ohne Benutzer-Bit muss in einem der
/// erlaubten Bereiche (Kern-Anteil) liegen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bericht {
    /// Seiten mit Benutzer-Bit
    pub benutzer: u64,
    /// Kernseiten im erlaubten Kern-Anteil
    pub kern: u64,
    /// Kernseiten außerhalb (müssen 0 sein)
    pub fremd: u64,
    /// erste fremde Seite (für die Meldung)
    pub erste_fremde: Option<u64>,
}

impl Bericht {
    /// Eine abgebildete Seite (4 KiB, bei großen Seiten je 4-KiB-Teil) zählen.
    pub fn seite(&mut self, va: u64, benutzer_bit: bool, erlaubt: &[(u64, u64)]) {
        if benutzer_bit {
            self.benutzer += 1;
        } else if erlaubt.iter().any(|&(a, e)| va >= a && va < e) {
            self.kern += 1;
        } else {
            self.fremd += 1;
            self.erste_fremde.get_or_insert(va);
        }
    }
}
