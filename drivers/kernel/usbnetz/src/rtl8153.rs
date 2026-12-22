//! Realtek RTL8153 (USB 3 auf Gigabit-Ethernet, herstellereigenes Protokoll; in vielen Docks und
//! Adaptern, auch unter fremden Kennungen). Grundlage: die Registerbedeutungen, die der
//! Linux-Treiber `r8152` offenlegt (Namen, Adressen, Bits – keine Codeübernahme).
//!
//! * Register lesen und schreiben mit der herstellereigenen Anfrage 0x05: `wValue` = Adresse
//!   (auf 4 ausgerichtet), `wIndex` = Bereich (PLA 0x0100, USB 0x0000) und beim Schreiben die
//!   Byte-Freigaben der vier Byte ([`schreiben`]).
//! * Empfang ([`empfang`]): ein Bulk-IN-Bündel trägt Rahmen hintereinander, jeder mit 24 Byte
//!   Beschreibung davor (Länge mit CRC in Bit 0–14 des ersten Worts) und auf 8 Byte aufgefüllt.
//! * Senden ([`sendekopf`]): 8 Byte Beschreibung (Länge, erstes und letztes Stück).
//! * Einrichten ([`einrichten`]): Empfangsfilter, Empfang und Senden an – **mindestens**: die
//!   Energiespar-, Firmware- und Abgleichschritte des Linux-Treibers fehlen.
//! * Verbindung ([`verbindung`]): Register `PLA_PHYSTATUS`; die Meldung am Interrupt-Endpunkt
//!   ([`meldung_verbindung`]) sagt nur, dass es nachzulesen ist.

use crate::{RAHMEN_MAX, RAHMEN_MIN};
use alloc::vec::Vec;

/// Bekannte Kennungen: Realtek selbst und Adapter mit RTL8153 unter eigener Kennung (Samsung,
/// Lenovo, TP-Link).
pub const KENNUNGEN: [(u16, u16); 4] = [
    (0x0bda, 0x8153),
    (0x04e8, 0xa101),
    (0x17ef, 0x7205),
    (0x2357, 0x0601),
];
/// Herstellereigene Anfrage für Register (Lesen 0xc0, Schreiben 0x40).
pub const ANFRAGE: u8 = 0x05;
/// Bereich der Register: PLA (MAC) und USB.
pub const PLA: u16 = 0x0100;
/// Bereich USB.
pub const USB: u16 = 0x0000;
/// MAC-Adresse (6 Byte, als 8 gelesen).
pub const PLA_IDR: u16 = 0xc000;
const PLA_RCR: u16 = 0xc010;
/// Empfangsfilter: eigene Adresse, Gruppen, Rundrufe.
const RCR_WERT: u32 = 0x02 | 0x04 | 0x08;
const PLA_CR: u16 = 0xe813;
const CR_RE: u8 = 0x08;
const CR_TE: u8 = 0x04;
/// Zustand der PHY (1 Byte).
pub const PLA_PHYSTATUS: u16 = 0xe908;
const FULL_DUP: u8 = 0x01;
const LINK_STATUS: u8 = 0x02;
const S100: u8 = 0x08;
const S1000: u8 = 0x10;
/// Beschreibung vor einem empfangenen Rahmen.
pub const RX_BESCHREIBUNG: usize = 24;
/// Beschreibung vor einem gesendeten Rahmen.
pub const TX_BESCHREIBUNG: usize = 8;
const TX_FS: u32 = 1 << 31;
const TX_LS: u32 = 1 << 30;
const RX_LAENGE: u32 = 0x7fff;
const INTR_LINK: u16 = 0x0004;
/// Höchstens so viele Rahmen je Empfangsbündel.
pub const RAHMEN_JE_BUENDEL: usize = 64;

/// Ein Registerschreiben: Adresse (ausgerichtet), `wIndex` mit Bereich und Byte-Freigaben, vier
/// Byte Daten (die freigegebenen gelten).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schreiben {
    /// `wValue`
    pub adresse: u16,
    /// `wIndex`
    pub index: u16,
    /// Daten
    pub daten: [u8; 4],
}

/// Schreibt `wert` (`breite` 1, 2 oder 4 Byte) an `adresse` im Bereich `bereich`: das Wort wird
/// auf die ausgerichtete Adresse gelegt und nur die betroffenen Byte freigegeben. `None` für eine
/// Breite, die über das Wort hinausreicht.
pub fn schreiben(bereich: u16, adresse: u16, wert: u32, breite: u8) -> Option<Schreiben> {
    let versatz = (adresse & 3) as u32;
    if !matches!(breite, 1 | 2 | 4) || versatz + breite as u32 > 4 {
        return None;
    }
    let maske = ((1u32 << breite) - 1) << versatz;
    // die Freigabe steht doppelt (Bit 0–3 und 4–7), wie der Baustein es erwartet
    let freigabe = (maske | maske << 4) as u16;
    let daten = (wert << (8 * versatz)).to_le_bytes();
    Some(Schreiben {
        adresse: adresse & !3,
        index: bereich | freigabe,
        daten,
    })
}

/// Die Einrichtungsfolge: Empfangsfilter setzen, dann Empfang und Senden an.
pub fn einrichten() -> Vec<Schreiben> {
    [
        schreiben(PLA, PLA_RCR, RCR_WERT, 4),
        schreiben(PLA, PLA_CR, (CR_RE | CR_TE) as u32, 1),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Die MAC-Adresse aus dem gelesenen `PLA_IDR` (8 Byte); `None` für Gruppen- oder Nulladressen.
pub fn mac(idr: &[u8]) -> Option<[u8; 6]> {
    let m: [u8; 6] = idr.get(..6)?.try_into().ok()?;
    (m != [0; 6] && m[0] & 1 == 0).then_some(m)
}

/// Was die PHY meldet: steht die Verbindung, Mbit/s, Vollduplex.
pub fn verbindung(phystatus: u8) -> (bool, u32, bool) {
    let mbit = if phystatus & S1000 != 0 {
        1000
    } else if phystatus & S100 != 0 {
        100
    } else {
        10
    };
    (
        phystatus & LINK_STATUS != 0,
        mbit,
        phystatus & FULL_DUP != 0,
    )
}

/// Ob ein Paket des Interrupt-Endpunkts eine Änderung der Verbindung meldet.
pub fn meldung_verbindung(b: &[u8]) -> bool {
    b.len() >= 2 && u16::from_le_bytes([b[0], b[1]]) & INTR_LINK != 0
}

/// Die Rahmen eines Empfangsbündels als (Versatz, Länge ohne CRC). Eine Beschreibung, deren Rahmen
/// über das Bündel reicht, beendet das Lesen; Rahmen ohne Ethernet-Länge werden ausgelassen.
pub fn empfang(b: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + RX_BESCHREIBUNG <= b.len() && out.len() < RAHMEN_JE_BUENDEL {
        let opts1 = u32::from_le_bytes([b[pos], b[pos + 1], b[pos + 2], b[pos + 3]]);
        let mit_crc = (opts1 & RX_LAENGE) as usize;
        let at = pos + RX_BESCHREIBUNG;
        if mit_crc < 4 || at + mit_crc > b.len() {
            break;
        }
        let laenge = mit_crc - 4;
        if (RAHMEN_MIN..=RAHMEN_MAX).contains(&laenge) {
            out.push((at, laenge));
        }
        pos = (at + mit_crc).next_multiple_of(8);
    }
    out
}

/// Die Beschreibung vor einem gesendeten Rahmen der Länge `laenge` (ein Stück: erstes und letztes).
pub fn sendekopf(laenge: usize) -> [u8; TX_BESCHREIBUNG] {
    let mut k = [0u8; TX_BESCHREIBUNG];
    let opts1 = (laenge as u32 & 0x3ffff) | TX_FS | TX_LS;
    k[0..4].copy_from_slice(&opts1.to_le_bytes());
    k
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn rx(rahmen: &[Vec<u8>]) -> Vec<u8> {
        let mut b = Vec::new();
        for r in rahmen {
            let opts1 = (r.len() + 4) as u32;
            b.extend_from_slice(&opts1.to_le_bytes());
            b.extend_from_slice(&[0; RX_BESCHREIBUNG - 4]);
            b.extend_from_slice(r);
            b.extend_from_slice(&[0xde, 0xad, 0xbe, 0xef]);
            while !b.len().is_multiple_of(8) {
                b.push(0);
            }
        }
        b
    }

    #[test]
    fn schreiben_legt_wort_und_byte_freigaben_wie_der_baustein() {
        // PLA_CR liegt bei 0xe813: Byte 3 des Wortes 0xe810
        let w = schreiben(PLA, PLA_CR, 0x0c, 1).unwrap();
        assert_eq!(w.adresse, 0xe810);
        assert_eq!(w.index, 0x0100 | 0x88);
        assert_eq!(w.daten, [0, 0, 0, 0x0c]);
        let w = schreiben(USB, 0xd40a, 0xbeef, 2).unwrap();
        assert_eq!(
            (w.adresse, w.index, w.daten),
            (0xd408, 0x00cc, [0, 0, 0xef, 0xbe])
        );
        assert_eq!(schreiben(PLA, PLA_RCR, 0x0e, 4).unwrap().index, 0x01ff);
        assert!(
            schreiben(PLA, 0xe813, 0, 2).is_none(),
            "über das Wort hinaus"
        );
        assert!(schreiben(PLA, 0xe810, 0, 3).is_none());
        assert_eq!(einrichten().len(), 2);
    }

    #[test]
    fn empfang_liest_beschreibungen_bis_zum_ende_und_laesst_unsinn_aus() {
        let (a, b) = (vec![0xaa; 60], vec![0xbb; 1514]);
        let bund = rx(&[a.clone(), vec![1; 5], b.clone()]);
        let r = empfang(&bund);
        assert_eq!(r.len(), 2, "zu kurzer Rahmen ausgelassen");
        assert_eq!(&bund[r[0].0..r[0].0 + r[0].1], &a[..]);
        assert_eq!(&bund[r[1].0..r[1].0 + r[1].1], &b[..]);
        // abgeschnitten: der letzte Rahmen fehlt, die übrigen gelten
        assert_eq!(empfang(&bund[..bund.len() - 10]).len(), 1);
        assert!(empfang(&[0xff; 23]).is_empty());
        let mut s = 0x1234_5678u32;
        for _ in 0..50_000 {
            let mut x = bund.clone();
            for _ in 0..3 {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let at = s as usize % x.len();
                x[at] = (s >> 8) as u8;
            }
            let r = empfang(&x);
            assert!(r.len() <= RAHMEN_JE_BUENDEL && r.iter().all(|&(at, l)| at + l <= x.len()));
        }
    }

    #[test]
    fn verbindung_mac_meldung_und_sendekopf() {
        assert_eq!(verbindung(0x13), (true, 1000, true));
        assert_eq!(verbindung(0x0a), (true, 100, false));
        assert_eq!(verbindung(0x00), (false, 10, false));
        assert_eq!(
            mac(&[0x00, 0xe0, 0x4c, 1, 2, 3, 0, 0]),
            Some([0, 0xe0, 0x4c, 1, 2, 3])
        );
        assert_eq!(mac(&[1, 0, 0, 0, 0, 0]), None, "Gruppenadresse");
        assert_eq!(mac(&[0; 8]), None);
        assert_eq!(mac(&[0; 4]), None);
        assert!(meldung_verbindung(&[0x04, 0]) && !meldung_verbindung(&[0x01, 0]));
        assert!(!meldung_verbindung(&[0x04]));
        let k = sendekopf(1514);
        assert_eq!(
            u32::from_le_bytes([k[0], k[1], k[2], k[3]]),
            1514 | 0xc000_0000
        );
        assert_eq!(&k[4..], &[0; 4]);
    }
}
