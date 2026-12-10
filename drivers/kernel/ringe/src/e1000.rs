//! Intel e1000/e1000e: Empfangsdeskriptor im Altformat (16 Byte).
//!
//! Länge (Byte 8–9), Status (Byte 12: DD Bit 0, EOP Bit 1), Fehler (Byte 13). Ein Rahmen ist nur
//! gültig, wenn er in **einem** Puffer endet (EOP), keine Empfangsfehler trägt und eine Länge
//! 1..=Puffer hat. Ein Rahmen über mehrere Deskriptoren (das Gerät meldet ihn ohne EOP) wird ganz
//! verworfen – auch sein Rest mit EOP im nächsten Deskriptor, sonst käme ein halber Rahmen durch.

/// Deskriptor fertig.
pub const DD: u8 = 1 << 0;
/// Ende des Rahmens.
pub const EOP: u8 = 1 << 1;
/// Fehlerbits, die einen Rahmen unbrauchbar machen: CRC (CE), Symbol (SE), Folge (SEQ),
/// Trägererweiterung (CXE), Empfangsfehler (RXE). Prüfsummenfehler (TCPE/IPE) zählen nur mit
/// eingeschalteter Prüfsummen-Abnahme, die der Treiber nicht nutzt.
pub const FEHLER: u8 = 0x01 | 0x02 | 0x04 | 0x10 | 0x80;

/// Ergebnis für einen Deskriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Empfang {
    /// Noch nichts da (DD nicht gesetzt): Deskriptor nicht abholen.
    Leer,
    /// Rahmen mit dieser Länge annehmen.
    Rahmen(usize),
    /// Deskriptor abholen, Inhalt verwerfen.
    Verwerfen,
}

/// Empfangszustand eines Rings (merkt sich, ob gerade der Rest eines verworfenen Rahmens kommt).
#[derive(Default)]
pub struct Rx {
    rest_verwerfen: bool,
}

impl Rx {
    /// Deskriptor mit `status`, `fehler`, `len` einordnen; `puffer` = Größe eines Empfangspuffers.
    pub fn einordnen(&mut self, status: u8, fehler: u8, len: u16, puffer: usize) -> Empfang {
        if status & DD == 0 {
            return Empfang::Leer;
        }
        if status & EOP == 0 {
            self.rest_verwerfen = true;
            return Empfang::Verwerfen;
        }
        if core::mem::take(&mut self.rest_verwerfen) {
            return Empfang::Verwerfen;
        }
        let len = len as usize;
        if fehler & FEHLER != 0 || len == 0 || len > puffer {
            return Empfang::Verwerfen;
        }
        Empfang::Rahmen(len)
    }
}
