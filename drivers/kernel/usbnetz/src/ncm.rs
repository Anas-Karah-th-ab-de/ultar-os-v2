//! CDC-NCM 1.0: Ethernet-Rahmen in Bündeln (NTB, „NCM Transfer Block“) über die
//! Bulk-Endpunkte. Ein NTB16 beginnt mit dem Kopf NTH16 („NCMH“, Länge 12) und nennt den Versatz
//! der ersten Rahmentabelle NDP16 („NCM0“ ohne CRC, „NCM1“ mit CRC-32 hinter jedem Rahmen, die
//! geprüft wird); jede NDP16 listet (Versatz, Länge) je Rahmen,
//! endet mit (0, 0) und kann auf eine weitere NDP zeigen (§3.2, §3.3).
//!
//! Nach dem Zurücksetzen spricht jede NCM-Funktion NTB16 (§6.2.5 „SetNtbFormat“ ist nur für
//! NTB32 nötig). Die Größe der Empfangsbündel setzt der Treiber mit `SET_NTB_INPUT_SIZE` auf seine
//! Übertragungsgröße ([`set_input_size`]), damit nie ein Bündel über zwei Übertragungen reicht.

use crate::{RAHMEN_MAX, RAHMEN_MIN};
use alloc::vec::Vec;

/// Unterklasse „Network Control Model“ der CDC-Steuer-Schnittstelle.
pub const UNTERKLASSE: u8 = 0x0d;
/// Klassen-Anfragen (§6.2).
pub const GET_NTB_PARAMETERS: u8 = 0x80;
/// Größe der Empfangsbündel setzen.
pub const SET_NTB_INPUT_SIZE: u8 = 0x86;
const NTH16: &[u8; 4] = b"NCMH";
const NDP16_OHNE_CRC: &[u8; 4] = b"NCM0";
const NDP16_MIT_CRC: &[u8; 4] = b"NCM1";
const NTH16_LAENGE: usize = 12;
/// Kleinste erlaubte Bündelgröße (§6.2.1 `dwNtbInMaxSize`).
pub const BUENDEL_MIN: u32 = 2048;
/// Höchstens so viele Rahmen je Bündel und Tabellen je Bündel (ein feindliches Gerät kann die
/// Listen nicht wachsen lassen).
pub const RAHMEN_JE_BUENDEL: usize = 64;
const TABELLEN_MAX: usize = 8;

/// Warum ein Bündel nicht gelesen wurde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fehler {
    /// Kein NTH16 (falsche Kennung oder zu kurz).
    Kopf,
    /// Die Blocklänge im Kopf passt nicht zur Übertragung.
    Laenge,
    /// Eine Rahmentabelle liegt außerhalb, ist zu kurz oder hat die falsche Kennung.
    Tabelle,
}

/// Die Rahmen eines empfangenen NTB16 als (Versatz, Länge) im Bündel. Rahmen, die über das
/// Bündel hinausreichen oder keine Ethernet-Länge haben, werden ausgelassen (die übrigen gelten);
/// ein kaputter Kopf oder eine kaputte Tabelle verwirft das ganze Bündel.
pub fn rahmen(ntb: &[u8]) -> Result<Vec<(usize, usize)>, Fehler> {
    if ntb.len() < NTH16_LAENGE || &ntb[0..4] != NTH16 || le16(ntb, 4) as usize != NTH16_LAENGE {
        return Err(Fehler::Kopf);
    }
    let block = le16(ntb, 8) as usize;
    // 0: die Länge der Übertragung gilt (§3.2.1 erlaubt das nicht, Geräte tun es dennoch nicht);
    // länger als empfangen: abgeschnitten
    let block = if block == 0 { ntb.len() } else { block };
    if block > ntb.len() || block < NTH16_LAENGE {
        return Err(Fehler::Laenge);
    }
    let ntb = &ntb[..block];
    let mut out = Vec::new();
    let mut tabelle = le16(ntb, 10) as usize;
    let mut gesehen: Vec<usize> = Vec::new();
    for _ in 0..TABELLEN_MAX {
        if tabelle == 0 {
            break;
        }
        // NDP16: Kennung, wLength, wNextNdpIndex, dann Einträge zu je 4 Byte; Versatz durch 4 teilbar
        if !tabelle.is_multiple_of(4) || tabelle + 8 > ntb.len() || gesehen.contains(&tabelle) {
            return Err(Fehler::Tabelle);
        }
        gesehen.push(tabelle);
        let crc = match &ntb[tabelle..tabelle + 4] {
            k if k == NDP16_OHNE_CRC => false,
            k if k == NDP16_MIT_CRC => true,
            _ => return Err(Fehler::Tabelle),
        };
        let laenge = le16(ntb, tabelle + 4) as usize;
        if laenge < 16 || !laenge.is_multiple_of(4) || tabelle + laenge > ntb.len() {
            return Err(Fehler::Tabelle);
        }
        let naechste = le16(ntb, tabelle + 6) as usize;
        for e in (tabelle + 8..tabelle + laenge).step_by(4) {
            let (at, len) = (le16(ntb, e) as usize, le16(ntb, e + 2) as usize);
            if at == 0 || len == 0 {
                break;
            }
            if at < NTH16_LAENGE || out.len() >= RAHMEN_JE_BUENDEL {
                continue;
            }
            out.extend(eintrag(ntb, at, len, crc));
        }
        tabelle = naechste;
    }
    Ok(out)
}

/// Ein Tabelleneintrag als Rahmen (Versatz, Länge ohne Prüfsumme): innerhalb des Bündels, von
/// Ethernet-Länge und – in einer Tabelle `NCM1`/`ncm1` (`crc`) – mit stimmender Prüfsumme. Dort
/// stehen hinter jedem Rahmen vier Byte CRC-32 (IEEE 802.3, kleinstes Byte zuerst), die die Länge
/// des Eintrags mitzählt (§3.3.1).
pub(crate) fn eintrag(ntb: &[u8], at: usize, len: usize, crc: bool) -> Option<(usize, usize)> {
    let ganz = ntb.get(at..at.checked_add(len)?)?;
    let rahmen = if crc { len.checked_sub(4)? } else { len };
    if !(RAHMEN_MIN..=RAHMEN_MAX).contains(&rahmen) {
        return None;
    }
    let stimmt = !crc || crc32(&ganz[..rahmen]) == le32(ganz, rahmen);
    stimmt.then_some((at, rahmen))
}

/// CRC-32 nach IEEE 802.3 (gespiegeltes Polynom 0xEDB88320, Anfang und Ende invertiert).
pub(crate) fn crc32(b: &[u8]) -> u32 {
    const TABELLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut bit = 0;
            while bit < 8 {
                c = if c & 1 != 0 {
                    c >> 1 ^ 0xEDB8_8320
                } else {
                    c >> 1
                };
                bit += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    !b.iter().fold(!0u32, |c, &x| {
        TABELLE[((c ^ u32::from(x)) & 0xff) as usize] ^ (c >> 8)
    })
}

/// Baut ein NTB16 mit einem Rahmen nach `aus` (Folgenummer `folge`): Kopf, Rahmen ab Versatz 12,
/// Tabelle danach (auf 4 ausgerichtet). Länge des Bündels; `None`, wenn der Rahmen keine
/// Ethernet-Länge hat oder `aus` zu klein ist.
pub fn buendel(folge: u16, rahmen: &[u8], aus: &mut [u8]) -> Option<usize> {
    if !(RAHMEN_MIN..=RAHMEN_MAX).contains(&rahmen.len()) {
        return None;
    }
    let tabelle = (NTH16_LAENGE + rahmen.len()).next_multiple_of(4);
    let ende = tabelle + 16;
    if aus.len() < ende {
        return None;
    }
    aus[..ende].fill(0);
    aus[0..4].copy_from_slice(NTH16);
    put16(aus, 4, NTH16_LAENGE as u16);
    put16(aus, 6, folge);
    put16(aus, 8, ende as u16);
    put16(aus, 10, tabelle as u16);
    aus[NTH16_LAENGE..NTH16_LAENGE + rahmen.len()].copy_from_slice(rahmen);
    aus[tabelle..tabelle + 4].copy_from_slice(NDP16_OHNE_CRC);
    put16(aus, tabelle + 4, 16);
    put16(aus, tabelle + 6, 0);
    put16(aus, tabelle + 8, NTH16_LAENGE as u16);
    put16(aus, tabelle + 10, rahmen.len() as u16);
    // (0, 0) schließt die Tabelle ab: schon durch `fill(0)`
    Some(ende)
}

/// Was `GET_NTB_PARAMETERS` meldet (§6.2.1, 28 Byte): die größten Bündel in beide Richtungen und
/// ob NTB16 geht (Bit 0 von `bmNtbFormatsSupported`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameter {
    /// `dwNtbInMaxSize`
    pub ein_max: u32,
    /// `dwNtbOutMaxSize`
    pub aus_max: u32,
    /// NTB16 wird verstanden.
    pub ntb16: bool,
}

/// Liest die Antwort auf `GET_NTB_PARAMETERS`; `None` bei zu kurzer Antwort.
pub fn parameter(antwort: &[u8]) -> Option<Parameter> {
    if antwort.len() < 28 || (le16(antwort, 0) as usize) < 28 {
        return None;
    }
    Some(Parameter {
        ein_max: le32(antwort, 4),
        aus_max: le32(antwort, 16),
        ntb16: le16(antwort, 2) & 1 != 0,
    })
}

/// Die Bündelgröße, die der Treiber mit `SET_NTB_INPUT_SIZE` (4 Byte Daten) verlangt: seine
/// Übertragungsgröße `td`, nicht mehr, als das Gerät kann, nicht weniger als [`BUENDEL_MIN`].
/// `None`: das Gerät kann nur Bündel unter dem Minimum (dann wird es nicht gebunden).
pub fn set_input_size(p: &Parameter, td: u32) -> Option<u32> {
    let groesse = td.min(p.ein_max);
    (groesse >= BUENDEL_MIN && p.ntb16).then_some(groesse)
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn put16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eine_tabelle_mit_pruefsummen_gibt_nur_rahmen_mit_stimmender_crc() {
        assert_eq!(
            crc32(b"123456789"),
            0xCBF4_3926,
            "Prüfwert von CRC-32/ISO-HDLC"
        );
        let rahmen = frame(60, 0x5a);
        let mut mit = rahmen.clone();
        mit.extend_from_slice(&crc32(&rahmen).to_le_bytes());
        let mut b = alloc::vec![0u8; 256];
        let n = buendel(1, &mit, &mut b).unwrap();
        let tab = le16(&b, 10) as usize;
        b[tab..tab + 4].copy_from_slice(b"NCM1");
        // die Prüfsumme gehört nicht zum Rahmen
        assert_eq!(super::rahmen(&b[..n]), Ok(alloc::vec![(12, 60)]));
        // Gegenproben: ein Bit im Rahmen, ein Bit in der Prüfsumme, zu kurz für beides
        for at in [12 + 30, 12 + 62] {
            let mut k = b.clone();
            k[at] ^= 1;
            assert_eq!(super::rahmen(&k[..n]), Ok(alloc::vec![]));
        }
        for len in [0u16, 3, 17] {
            let mut k = b.clone();
            put16(&mut k, tab + 10, len);
            assert_eq!(super::rahmen(&k[..n]), Ok(alloc::vec![]));
        }
        // der längste Rahmen samt Prüfsumme
        let mut gross = frame(RAHMEN_MAX, 1);
        let c = crc32(&gross);
        gross.extend_from_slice(&c.to_le_bytes());
        assert_eq!(
            eintrag(&gross, 0, RAHMEN_MAX + 4, true),
            Some((0, RAHMEN_MAX))
        );
        assert_eq!(eintrag(&gross, 0, RAHMEN_MAX + 4, false), None);
    }

    fn frame(n: usize, fill: u8) -> Vec<u8> {
        alloc::vec![fill; n]
    }

    /// Ein Bündel, wie ein Gerät es schickt: Kopf, zwei Rahmen, Tabelle am Ende.
    fn zwei() -> Vec<u8> {
        let (a, b) = (frame(60, 0xaa), frame(1514, 0xbb));
        let mut ntb = alloc::vec![0u8; 12];
        ntb.extend_from_slice(&a);
        while !ntb.len().is_multiple_of(4) {
            ntb.push(0);
        }
        let at_b = ntb.len();
        ntb.extend_from_slice(&b);
        while !ntb.len().is_multiple_of(4) {
            ntb.push(0);
        }
        let tab = ntb.len();
        ntb.extend_from_slice(b"NCM0");
        ntb.extend_from_slice(&20u16.to_le_bytes());
        ntb.extend_from_slice(&0u16.to_le_bytes());
        for (at, len) in [(12usize, 60usize), (at_b, 1514), (0, 0)] {
            ntb.extend_from_slice(&(at as u16).to_le_bytes());
            ntb.extend_from_slice(&(len as u16).to_le_bytes());
        }
        let total = ntb.len();
        ntb[0..4].copy_from_slice(b"NCMH");
        put16(&mut ntb, 4, 12);
        put16(&mut ntb, 6, 7);
        put16(&mut ntb, 8, total as u16);
        put16(&mut ntb, 10, tab as u16);
        ntb
    }

    #[test]
    fn ein_buendel_mit_zwei_rahmen_wird_gelesen() {
        let ntb = zwei();
        let r = rahmen(&ntb).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0], (12, 60));
        assert!(ntb[r[0].0..r[0].0 + r[0].1].iter().all(|b| *b == 0xaa));
        assert!(ntb[r[1].0..r[1].0 + r[1].1].iter().all(|b| *b == 0xbb));
    }

    #[test]
    fn gebaut_und_gelesen_ergibt_denselben_rahmen() {
        let f: Vec<u8> = (0..99u8).collect();
        let mut out = [0u8; 4096];
        let n = buendel(3, &f, &mut out).unwrap();
        assert_eq!(n % 4, 0);
        let r = rahmen(&out[..n]).unwrap();
        assert_eq!(r, alloc::vec![(12, 99)]);
        assert_eq!(&out[12..12 + 99], &f[..]);
        assert_eq!(le16(&out, 6), 3);
        // zu kurz, zu lang, zu kleiner Puffer
        assert!(buendel(0, &[0; 10], &mut out).is_none());
        assert!(buendel(0, &[0; 1600], &mut out).is_none());
        assert!(buendel(0, &f, &mut [0u8; 64]).is_none());
    }

    #[test]
    fn rahmen_ausserhalb_werden_ausgelassen_kaputte_koepfe_verworfen() {
        let mut ntb = zwei();
        // Gegenprobe zuerst: unverändert zwei Rahmen
        assert_eq!(rahmen(&ntb).unwrap().len(), 2);
        // der zweite Rahmen reicht über das Bündel hinaus
        let tab = le16(&ntb, 10) as usize;
        put16(&mut ntb, tab + 14, 4000);
        assert_eq!(rahmen(&ntb).unwrap(), alloc::vec![(12, 60)]);
        // falsche Kennungen, Tabelle außerhalb, falsch ausgerichtet, Schleife
        let good = zwei();
        let mut k = good.clone();
        k[0] = b'X';
        assert_eq!(rahmen(&k), Err(Fehler::Kopf));
        let mut t = good.clone();
        put16(&mut t, 10, 0xfff0);
        assert_eq!(rahmen(&t), Err(Fehler::Tabelle));
        let mut a = good.clone();
        put16(&mut a, 10, (tab + 2) as u16);
        assert_eq!(rahmen(&a), Err(Fehler::Tabelle));
        let mut s = good.clone();
        put16(&mut s, tab + 6, tab as u16);
        assert_eq!(rahmen(&s), Err(Fehler::Tabelle));
        let mut l = good.clone();
        put16(&mut l, 8, (good.len() + 1) as u16);
        assert_eq!(rahmen(&l), Err(Fehler::Laenge));
    }

    #[test]
    fn kaputte_buendel_bringen_nie_einen_absturz() {
        let good = zwei();
        for cut in 0..good.len() {
            let _ = rahmen(&good[..cut]);
        }
        let mut x = 0x1234_5678u32;
        for i in 0..good.len() * 4 {
            let mut bad = good.clone();
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            bad[i % good.len()] = x as u8;
            bad[(x as usize >> 8) % good.len()] = (x >> 16) as u8;
            if let Ok(r) = rahmen(&bad) {
                assert!(r.iter().all(|(a, n)| a + n <= bad.len()));
                assert!(r.len() <= RAHMEN_JE_BUENDEL);
            }
        }
    }

    #[test]
    fn die_buendelgroesse_folgt_dem_geraet_und_der_uebertragung() {
        let mut a = alloc::vec![0u8; 28];
        put16(&mut a, 0, 28);
        put16(&mut a, 2, 1);
        a[4..8].copy_from_slice(&16384u32.to_le_bytes());
        a[16..20].copy_from_slice(&8192u32.to_le_bytes());
        let p = parameter(&a).unwrap();
        assert_eq!(
            p,
            Parameter {
                ein_max: 16384,
                aus_max: 8192,
                ntb16: true
            }
        );
        assert_eq!(set_input_size(&p, 4096), Some(4096));
        assert_eq!(
            set_input_size(&Parameter { ein_max: 3000, ..p }, 4096),
            Some(3000)
        );
        assert_eq!(
            set_input_size(&Parameter { ein_max: 1024, ..p }, 4096),
            None
        );
        assert_eq!(set_input_size(&Parameter { ntb16: false, ..p }, 4096), None);
        assert!(parameter(&a[..20]).is_none());
    }
}
