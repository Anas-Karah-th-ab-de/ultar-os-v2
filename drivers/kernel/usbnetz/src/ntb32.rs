//! CDC-NCM 1.0 mit 32-Bit-Bündeln (NTB32, §3.2.2/§3.3.2): Kopf NTH32 („ncmh“, Länge 16) mit
//! 32-Bit-Blocklänge und -Tabellenversatz, Tabellen NDP32 („ncm0“ ohne, „ncm1“ mit CRC-32) mit Einträgen zu je
//! 8 Byte (Versatz, Länge). Ein Gerät spricht NTB32 nur, wenn der Treiber es mit `SET_NTB_FORMAT`
//! verlangt; [`rahmen_alle`] liest beide Formate nach der Kennung des Kopfes, damit ein Gerät, das
//! von sich aus NTB32 schickt, nicht still verworfen wird.

use crate::ncm::{self, Fehler, RAHMEN_JE_BUENDEL};
use alloc::vec::Vec;

/// Format der Bündel setzen (§6.2.6; Wert 0 = NTB16, 1 = NTB32).
pub const SET_NTB_FORMAT: u8 = 0x84;
const NTH32: &[u8; 4] = b"ncmh";
const NDP32_OHNE_CRC: &[u8; 4] = b"ncm0";
const NDP32_MIT_CRC: &[u8; 4] = b"ncm1";
const NTH32_LAENGE: usize = 16;
const TABELLEN_MAX: usize = 8;

/// Die Rahmen eines Bündels, gleich ob NTB16 oder NTB32 (nach der Kennung des Kopfes).
pub fn rahmen_alle(ntb: &[u8]) -> Result<Vec<(usize, usize)>, Fehler> {
    if ntb.len() >= 4 && &ntb[0..4] == NTH32 {
        rahmen(ntb)
    } else {
        ncm::rahmen(ntb)
    }
}

/// Die Rahmen eines empfangenen NTB32 als (Versatz, Länge); Regeln wie bei [`ncm::rahmen`].
pub fn rahmen(ntb: &[u8]) -> Result<Vec<(usize, usize)>, Fehler> {
    if ntb.len() < NTH32_LAENGE || &ntb[0..4] != NTH32 || le16(ntb, 4) as usize != NTH32_LAENGE {
        return Err(Fehler::Kopf);
    }
    let block = le32(ntb, 8) as usize;
    let block = if block == 0 { ntb.len() } else { block };
    if block > ntb.len() || block < NTH32_LAENGE {
        return Err(Fehler::Laenge);
    }
    let ntb = &ntb[..block];
    let mut out = Vec::new();
    let mut tabelle = le32(ntb, 12) as usize;
    let mut gesehen: Vec<usize> = Vec::new();
    for _ in 0..TABELLEN_MAX {
        if tabelle == 0 {
            break;
        }
        // NDP32: Kennung, wLength, wReserved6, dwNextNdpIndex, dwReserved12, Einträge zu je 8 Byte
        let kopf_passt = tabelle.checked_add(16).is_some_and(|e| e <= ntb.len());
        if !tabelle.is_multiple_of(4) || !kopf_passt || gesehen.contains(&tabelle) {
            return Err(Fehler::Tabelle);
        }
        gesehen.push(tabelle);
        let crc = match &ntb[tabelle..tabelle + 4] {
            k if k == NDP32_OHNE_CRC => false,
            k if k == NDP32_MIT_CRC => true,
            _ => return Err(Fehler::Tabelle),
        };
        let laenge = le16(ntb, tabelle + 4) as usize;
        if laenge < 32 || !laenge.is_multiple_of(8) || tabelle + laenge > ntb.len() {
            return Err(Fehler::Tabelle);
        }
        let naechste = le32(ntb, tabelle + 8) as usize;
        for e in (tabelle + 16..tabelle + laenge).step_by(8) {
            let (at, len) = (le32(ntb, e) as usize, le32(ntb, e + 4) as usize);
            if at == 0 || len == 0 {
                break;
            }
            if at < NTH32_LAENGE || out.len() >= RAHMEN_JE_BUENDEL {
                continue;
            }
            out.extend(ncm::eintrag(ntb, at, len, crc));
        }
        tabelle = naechste;
    }
    Ok(out)
}

/// Baut ein NTB32 aus `rahmen` (für Tests und Fuzzing der Gegenrichtung; gesendet wird NTB16).
pub fn buendel(folge: u16, rahmen: &[&[u8]], aus: &mut Vec<u8>) {
    aus.clear();
    aus.resize(NTH32_LAENGE, 0);
    let mut eintraege = Vec::new();
    for r in rahmen {
        while !aus.len().is_multiple_of(4) {
            aus.push(0);
        }
        eintraege.push((aus.len() as u32, r.len() as u32));
        aus.extend_from_slice(r);
    }
    while !aus.len().is_multiple_of(4) {
        aus.push(0);
    }
    let tabelle = aus.len();
    let laenge = 16 + 8 * (eintraege.len() + 1);
    aus.extend_from_slice(NDP32_OHNE_CRC);
    aus.extend_from_slice(&(laenge as u16).to_le_bytes());
    aus.extend_from_slice(&[0; 10]);
    for (at, len) in eintraege.into_iter().chain([(0, 0)]) {
        aus.extend_from_slice(&at.to_le_bytes());
        aus.extend_from_slice(&len.to_le_bytes());
    }
    let ende = aus.len() as u32;
    aus[0..4].copy_from_slice(NTH32);
    aus[4..6].copy_from_slice(&(NTH32_LAENGE as u16).to_le_bytes());
    aus[6..8].copy_from_slice(&folge.to_le_bytes());
    aus[8..12].copy_from_slice(&ende.to_le_bytes());
    aus[12..16].copy_from_slice(&(tabelle as u32).to_le_bytes());
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn ein_ntb32_mit_zwei_rahmen_wird_gelesen_auch_ueber_rahmen_alle() {
        let (a, b) = (vec![0xaa; 60], vec![0xbb; 1514]);
        let mut ntb = Vec::new();
        buendel(3, &[&a, &b], &mut ntb);
        let r = rahmen(&ntb).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(&ntb[r[0].0..r[0].0 + r[0].1], &a[..]);
        assert_eq!(&ntb[r[1].0..r[1].0 + r[1].1], &b[..]);
        assert_eq!(rahmen_alle(&ntb).unwrap(), r);
        // NTB16 geht über rahmen_alle weiter den alten Weg
        let mut n16 = [0u8; 2048];
        let n = ncm::buendel(1, &a, &mut n16).unwrap();
        assert_eq!(rahmen_alle(&n16[..n]).unwrap(), vec![(12, 60)]);
    }

    #[test]
    fn eine_tabelle_mit_pruefsummen_prueft_jeden_rahmen_fuer_sich() {
        let mit = |fuell: u8| {
            let mut r = vec![fuell; 100];
            r.extend_from_slice(&ncm::crc32(&r).to_le_bytes());
            r
        };
        let (a, b) = (mit(1), mit(2));
        let mut ntb = Vec::new();
        buendel(1, &[&a, &b], &mut ntb);
        let tab = le32(&ntb, 12) as usize;
        ntb[tab..tab + 4].copy_from_slice(b"ncm1");
        let r = rahmen_alle(&ntb).unwrap();
        assert_eq!(r.iter().map(|r| r.1).collect::<Vec<_>>(), vec![100, 100]);
        // ein Bit im ersten Rahmen: er fällt weg, der zweite gilt
        ntb[r[0].0 + 5] ^= 0x10;
        assert_eq!(rahmen_alle(&ntb).unwrap(), vec![r[1]]);
    }

    #[test]
    fn kaputte_ntb32_werden_verworfen_oder_ausgelassen() {
        let a = vec![0x11; 100];
        let mut ntb = Vec::new();
        buendel(1, &[&a], &mut ntb);
        let tab = le32(&ntb, 12) as usize;
        // Tabelle außerhalb, unausgerichtet, falsche Kennung, Schleife auf sich selbst
        for (at, wert) in [(12usize, 0xffff_fff0u32), (12, tab as u32 + 1)] {
            let mut b = ntb.clone();
            b[at..at + 4].copy_from_slice(&wert.to_le_bytes());
            assert_eq!(rahmen(&b), Err(Fehler::Tabelle));
        }
        let mut b = ntb.clone();
        b[tab] = b'X';
        assert_eq!(rahmen(&b), Err(Fehler::Tabelle));
        let mut b = ntb.clone();
        b[tab + 8..tab + 12].copy_from_slice(&(tab as u32).to_le_bytes());
        assert_eq!(
            rahmen(&b),
            Err(Fehler::Tabelle),
            "eine Tabelle, die auf sich zeigt"
        );
        // Länge eines Rahmens über das Bündel hinaus, riesig (Überlauf): ausgelassen
        for len in [ntb.len() as u32, u32::MAX] {
            let mut b = ntb.clone();
            b[tab + 20..tab + 24].copy_from_slice(&len.to_le_bytes());
            assert!(rahmen(&b).unwrap().is_empty());
        }
        // Blocklänge größer als empfangen, Kopf zu kurz
        let mut b = ntb.clone();
        b[8..12].copy_from_slice(&(ntb.len() as u32 + 1).to_le_bytes());
        assert_eq!(rahmen(&b), Err(Fehler::Laenge));
        assert_eq!(rahmen(&ntb[..10]), Err(Fehler::Kopf));
    }

    #[test]
    fn zufaellig_veraenderte_ntb32_bringen_nie_einen_absturz() {
        let a = vec![0x22; 200];
        let mut ntb = Vec::new();
        buendel(9, &[&a, &a, &a], &mut ntb);
        let mut s = 0x9e37_79b9u32;
        for _ in 0..40_000 {
            let mut b = ntb.clone();
            for _ in 0..4 {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                let at = s as usize % b.len();
                b[at] = (s >> 8) as u8;
            }
            if let Ok(r) = rahmen_alle(&b) {
                assert!(r.len() <= RAHMEN_JE_BUENDEL);
                assert!(r.iter().all(|&(at, len)| at + len <= b.len()));
            }
        }
    }
}
