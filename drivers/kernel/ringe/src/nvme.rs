//! NVMe: der Abschlusseintrag (Completion Queue Entry, 16 Byte).
//!
//! Dword 2: SQ-Kopf (15:0), SQ-Kennung (31:16); Dword 3: Befehlskennung CID (15:0), Phase (16),
//! Status (31:17). Die Phase prüft der Treiber selbst (sie sagt nur, *dass* ein Eintrag da ist).
//! Hier wird geprüft, *wessen* Eintrag es ist: ein später Abschluss eines Befehls, dessen Wartezeit
//! ablief, darf nie für die Antwort auf einen neueren Befehl gehalten werden.

/// Angenommener Abschluss.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Abschluss {
    /// Ergebnis-Dword 0 (befehlsabhängig).
    pub dw0: u32,
    /// Statusfeld (Bits 31:17 von Dword 3, ohne Phase); 0 = Erfolg.
    pub status: u16,
}

/// Einordnung eines Eintrags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eintrag {
    /// Antwort auf den erwarteten Befehl.
    Meiner(Abschluss),
    /// Gültiger Eintrag, aber für einen anderen (früheren) Befehl: abholen und weiter warten.
    Veraltet,
    /// Unmöglicher Eintrag (falsche Warteschlange, SQ-Kopf außerhalb): Gerät fehlerhaft.
    Falsch,
}

/// Befehlskennung aus Dword 0 eines Befehls (Bits 31:16).
pub fn cid_of(cmd_dw0: u32) -> u16 {
    (cmd_dw0 >> 16) as u16
}

/// Eintrag `(dw0, dw2, dw3)` für den Befehl `cid` auf Warteschlange `sqid` (Tiefe `sq_size`) einordnen.
pub fn einordnen(dw0: u32, dw2: u32, dw3: u32, cid: u16, sqid: u16, sq_size: u16) -> Eintrag {
    let sq_head = dw2 as u16;
    let sq = (dw2 >> 16) as u16;
    if sq != sqid || sq_head >= sq_size {
        return Eintrag::Falsch;
    }
    if dw3 as u16 != cid {
        return Eintrag::Veraltet;
    }
    Eintrag::Meiner(Abschluss {
        dw0,
        status: (dw3 >> 17) as u16,
    })
}
