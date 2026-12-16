//! Realtek RTL8169/8168/8111/8101: Empfangsdeskriptor (16 Byte, erstes Wort `opts1`).
//!
//! `opts1`: OWN (Bit 31, gesetzt = gehört dem Gerät), EOR (30), FS (29, erster Teil), LS (28, letzter
//! Teil), RES (21, Empfangsfehler-Summe), Länge in Bit 0–13 **mit** der 4 Byte langen CRC am Ende.
//! Ein Rahmen zählt nur, wenn er in **einem** Puffer steht (FS und LS zugleich), ohne Fehler und mit
//! einer Länge, die in den Puffer passt und nach Abzug der CRC mindestens einen Ethernet-Kopf hat. Ein
//! Teil eines geteilten Rahmens fehlt FS oder LS und wird deshalb ohne Zustand verworfen.

use crate::e1000::Empfang;

/// Deskriptor gehört dem Gerät.
pub const OWN: u32 = 1 << 31;
/// Letzter Deskriptor des Rings.
pub const EOR: u32 = 1 << 30;
/// Erster Teil eines Rahmens.
pub const FS: u32 = 1 << 29;
/// Letzter Teil eines Rahmens.
pub const LS: u32 = 1 << 28;
/// Empfangsfehler-Summe (CRC, Runt, Überlauf, Watchdog).
pub const RES: u32 = 1 << 21;
/// Längenfeld.
pub const LEN: u32 = 0x3fff;
/// Bytes der CRC, die das Gerät mitliefert.
pub const CRC: usize = 4;

/// Ordnet `opts1` eines Empfangsdeskriptors ein; `puffer` = Größe eines Empfangspuffers. Die Länge
/// eines Rahmens kommt **ohne** CRC zurück.
pub fn einordnen(opts1: u32, puffer: usize) -> Empfang {
    if opts1 & OWN != 0 {
        return Empfang::Leer;
    }
    if opts1 & (FS | LS) != FS | LS || opts1 & RES != 0 {
        return Empfang::Verwerfen;
    }
    let len = (opts1 & LEN) as usize;
    if !(14 + CRC..=puffer).contains(&len) {
        return Empfang::Verwerfen;
    }
    Empfang::Rahmen(len - CRC)
}
