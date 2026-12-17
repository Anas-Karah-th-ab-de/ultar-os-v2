//! Realtek RTL8139: Kopf eines Rahmens im Empfangs-Ringpuffer.
//!
//! Das Gerät schreibt die Rahmen hintereinander in einen Ringpuffer; vor jedem Rahmen 4 Byte Kopf:
//! Status (`u16`: ROK Bit 0, FAE 1, CRC 2, LONG 3, RUNT 4, ISE 5) und Länge (`u16`, **mit** 4 Byte CRC).
//! Der Treiber findet den nächsten Rahmen nur über diese Länge – ein falscher Kopf verschiebt alles
//! Folgende. Deshalb heißt ein unbrauchbarer Kopf hier nicht „verwerfen“, sondern [`Kopf::Neustart`]:
//! der Empfang wird zurückgesetzt und beginnt wieder am Anfang des Puffers.

/// Rahmen fehlerfrei empfangen.
pub const ROK: u16 = 1 << 0;
/// Fehlerbits: Ausrichtung (FAE), CRC, zu lang, zu kurz (RUNT), ungültiges Symbol (ISE).
pub const FEHLER: u16 = 0x02 | 0x04 | 0x08 | 0x10 | 0x20;
/// Länge, die das Gerät während eines noch laufenden Empfangs einträgt.
pub const UNFERTIG: u16 = 0xfff0;
/// Bytes der CRC am Ende jedes Rahmens.
pub const CRC: usize = 4;
/// Längster Rahmen, den der Treiber annimmt (1518 Byte mit VLAN-Kennung, dazu die CRC).
pub const MAX: usize = 1518 + CRC;

/// Was ein Kopf meldet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kopf {
    /// Das Gerät schreibt den Rahmen noch: später wieder nachsehen.
    Warten,
    /// Rahmen mit dieser Länge **ohne** CRC; der nächste Kopf liegt `schritt` Bytes weiter.
    Rahmen {
        /// Bytes des Rahmens ohne CRC.
        len: usize,
        /// Abstand zum nächsten Kopf (Kopf, Rahmen mit CRC, auf 4 Byte aufgerundet).
        schritt: usize,
    },
    /// Kopf unbrauchbar: Empfang zurücksetzen.
    Neustart,
}

/// Ordnet einen Kopf ein.
pub fn einordnen(status: u16, len: u16) -> Kopf {
    if len == UNFERTIG {
        return Kopf::Warten;
    }
    let n = len as usize;
    if status & ROK == 0 || status & FEHLER != 0 || !(14 + CRC..=MAX).contains(&n) {
        return Kopf::Neustart;
    }
    Kopf::Rahmen {
        len: n - CRC,
        schritt: (4 + n + 3) & !3,
    }
}
