//! Senden mit CDC-NCM: mehrere Rahmen in einem NTB16 (§3.3, „Bündeln“). Das Gerät nennt in
//! `GET_NTB_PARAMETERS` für die Senderichtung die größte Bündellänge, Teiler und Rest, auf die
//! jeder Rahmen beginnen soll (`wNdpOutDivisor`, `wNdpOutPayloadRemainder`), die Ausrichtung der
//! Tabelle (`wNdpOutAlignment`) und wie viele Rahmen ein Bündel höchstens trägt
//! (`wNtbOutMaxDatagrams`, 0 = ohne Grenze). [`Buendler`] sammelt Rahmen danach und gibt das
//! fertige Bündel heraus, sobald der nächste nicht mehr passt oder der Treiber es abschickt.

use crate::{RAHMEN_MAX, RAHMEN_MIN};
use alloc::vec::Vec;

const NTH16_LAENGE: usize = 12;
/// Höchstens so viele Rahmen in einem gesendeten Bündel (auch wenn das Gerät mehr erlaubt).
pub const SENDE_RAHMEN_MAX: usize = 32;

/// Die Senderichtung aus `GET_NTB_PARAMETERS` (28 Byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ausgabe {
    /// `dwNtbOutMaxSize`
    pub max: usize,
    /// `wNdpOutDivisor` (mindestens 1)
    pub teiler: usize,
    /// `wNdpOutPayloadRemainder` (kleiner als der Teiler)
    pub rest: usize,
    /// `wNdpOutAlignment` (Zweierpotenz, mindestens 4)
    pub ausrichtung: usize,
    /// `wNtbOutMaxDatagrams` begrenzt auf [`SENDE_RAHMEN_MAX`]
    pub rahmen_max: usize,
}

/// Liest die Senderichtung; unsinnige Werte werden auf sichere ersetzt (Teiler 0 → 4, Rest ≥ Teiler
/// → 0, Ausrichtung keine Zweierpotenz oder unter 4 → 4). `None` bei zu kurzer Antwort oder einer
/// größten Bündellänge, in die kein voller Rahmen passt.
pub fn ausgabe(antwort: &[u8]) -> Option<Ausgabe> {
    if antwort.len() < 28 || (le16(antwort, 0) as usize) < 28 {
        return None;
    }
    let max = le32(antwort, 16) as usize;
    let teiler = match le16(antwort, 20) as usize {
        0 => 4,
        t => t,
    };
    let rest = le16(antwort, 22) as usize;
    let rest = if rest >= teiler { 0 } else { rest };
    let a = le16(antwort, 24) as usize;
    let ausrichtung = if a.is_power_of_two() && a >= 4 {
        a.min(64)
    } else {
        4
    };
    let rahmen_max = match le16(antwort, 26) as usize {
        0 => SENDE_RAHMEN_MAX,
        n => n.min(SENDE_RAHMEN_MAX),
    };
    let p = Ausgabe {
        max: max.min(65535),
        teiler: teiler.min(4096),
        rest,
        ausrichtung,
        rahmen_max,
    };
    (Buendler::platz(&p, &[RAHMEN_MAX]) <= p.max).then_some(p)
}

/// Ein Rahmen ohne Ethernet-Länge (kürzer als der Kopf oder länger als 1518 Byte).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeinRahmen;

/// Sammelt Rahmen für ein NTB16.
pub struct Buendler {
    p: Ausgabe,
    folge: u16,
    /// Kopf und Rahmen (die Tabelle kommt beim Abschließen dahinter).
    daten: Vec<u8>,
    eintraege: Vec<(u16, u16)>,
}

impl Buendler {
    /// Ein leerer Sammler für die Parameter `p` des Geräts.
    pub fn neu(p: Ausgabe) -> Buendler {
        Buendler {
            p,
            folge: 0,
            daten: Vec::new(),
            eintraege: Vec::new(),
        }
    }

    /// Wo ein Rahmen beginnt, der nach `ende` angehängt wird: das nächste `n·teiler + rest`.
    fn beginn(p: &Ausgabe, ende: usize) -> usize {
        let ende = ende.max(NTH16_LAENGE);
        ende + (p.rest + p.teiler - ende % p.teiler) % p.teiler
    }

    /// Länge eines Bündels mit Rahmen der Längen `laengen`.
    fn platz(p: &Ausgabe, laengen: &[usize]) -> usize {
        let mut ende = NTH16_LAENGE;
        for &l in laengen {
            ende = Self::beginn(p, ende) + l;
        }
        ende.next_multiple_of(p.ausrichtung) + 8 + 4 * (laengen.len() + 1)
    }

    /// Rahmen, die schon gesammelt sind.
    pub fn anzahl(&self) -> usize {
        self.eintraege.len()
    }

    /// Hängt `rahmen` an. Passt er nicht mehr, wird zuerst das bisherige Bündel abgeschlossen und
    /// zurückgegeben (der Rahmen beginnt dann das nächste). Ein Rahmen ohne Ethernet-Länge wird
    /// nicht genommen (`Err`).
    pub fn dazu(&mut self, rahmen: &[u8]) -> Result<Option<Vec<u8>>, KeinRahmen> {
        if !(RAHMEN_MIN..=RAHMEN_MAX).contains(&rahmen.len()) {
            return Err(KeinRahmen);
        }
        let mut fertig = None;
        if !self.eintraege.is_empty() {
            let mut laengen: Vec<usize> = self.eintraege.iter().map(|e| e.1 as usize).collect();
            laengen.push(rahmen.len());
            if laengen.len() > self.p.rahmen_max || Self::platz(&self.p, &laengen) > self.p.max {
                fertig = self.ab();
            }
        }
        if self.daten.is_empty() {
            self.daten.resize(NTH16_LAENGE, 0);
        }
        let at = Self::beginn(&self.p, self.daten.len());
        self.daten.resize(at, 0);
        self.daten.extend_from_slice(rahmen);
        self.eintraege.push((at as u16, rahmen.len() as u16));
        Ok(fertig)
    }

    /// Schließt das Bündel ab (Tabelle, Kopf) und gibt es heraus; `None`, wenn nichts gesammelt ist.
    pub fn ab(&mut self) -> Option<Vec<u8>> {
        if self.eintraege.is_empty() {
            return None;
        }
        let mut b = core::mem::take(&mut self.daten);
        let tabelle = b.len().next_multiple_of(self.p.ausrichtung);
        b.resize(tabelle, 0);
        let laenge = 8 + 4 * (self.eintraege.len() + 1);
        b.extend_from_slice(b"NCM0");
        b.extend_from_slice(&(laenge as u16).to_le_bytes());
        b.extend_from_slice(&[0, 0]);
        for (at, len) in self.eintraege.drain(..).chain([(0, 0)]) {
            b.extend_from_slice(&at.to_le_bytes());
            b.extend_from_slice(&len.to_le_bytes());
        }
        self.folge = self.folge.wrapping_add(1);
        let ende = b.len() as u16;
        b[0..4].copy_from_slice(b"NCMH");
        b[4..6].copy_from_slice(&(NTH16_LAENGE as u16).to_le_bytes());
        b[6..8].copy_from_slice(&self.folge.to_le_bytes());
        b[8..10].copy_from_slice(&ende.to_le_bytes());
        b[10..12].copy_from_slice(&(tabelle as u16).to_le_bytes());
        Some(b)
    }
}

/// Ob ein Bündel der Länge `n` mit einem Nullpaket abzuschließen ist: es endet genau auf einer
/// Paketgrenze und ist kürzer als die größte Bündellänge (§3.8.2).
pub fn nullpaket(n: usize, paket: usize, max: usize) -> bool {
    paket != 0 && n.is_multiple_of(paket) && n < max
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
    use crate::ncm;
    use alloc::vec;

    fn antwort(max: u32, teiler: u16, rest: u16, ausr: u16, n: u16) -> Vec<u8> {
        let mut a = vec![0u8; 28];
        a[0..2].copy_from_slice(&28u16.to_le_bytes());
        a[2..4].copy_from_slice(&1u16.to_le_bytes());
        a[16..20].copy_from_slice(&max.to_le_bytes());
        a[20..22].copy_from_slice(&teiler.to_le_bytes());
        a[22..24].copy_from_slice(&rest.to_le_bytes());
        a[24..26].copy_from_slice(&ausr.to_le_bytes());
        a[26..28].copy_from_slice(&n.to_le_bytes());
        a
    }

    #[test]
    fn rahmen_beginnen_auf_teiler_und_rest_und_werden_zurueckgelesen() {
        // wie ein Gerät mit Teiler 4, Rest 2 (IP-Kopf auf 4 ausgerichtet), Tabelle auf 8
        let p = ausgabe(&antwort(16384, 4, 2, 8, 0)).unwrap();
        let mut b = Buendler::neu(p);
        let rahmen: Vec<Vec<u8>> = (0..5).map(|i| vec![i as u8; 60 + i * 333]).collect();
        for r in &rahmen {
            assert_eq!(b.dazu(r), Ok(None));
        }
        let ntb = b.ab().unwrap();
        let gelesen = ncm::rahmen(&ntb).unwrap();
        assert_eq!(gelesen.len(), 5);
        for ((at, len), r) in gelesen.iter().zip(&rahmen) {
            assert_eq!(at % 4, 2, "Beginn auf n·Teiler + Rest");
            assert_eq!(&ntb[*at..at + len], &r[..]);
        }
        assert_eq!(le16(&ntb, 10) % 8, 0, "Tabelle ausgerichtet");
        assert_eq!(le16(&ntb, 8) as usize, ntb.len());
        assert!(b.ab().is_none(), "danach leer");
    }

    #[test]
    fn ein_volles_buendel_wird_herausgegeben_und_die_folge_zaehlt() {
        let p = ausgabe(&antwort(4096, 4, 0, 4, 2)).unwrap();
        let mut b = Buendler::neu(p);
        assert_eq!(b.dazu(&[1; 100]), Ok(None));
        assert_eq!(b.dazu(&[2; 100]), Ok(None));
        // ein dritter Rahmen überschreitet wNtbOutMaxDatagrams = 2
        let erstes = b.dazu(&[3; 100]).unwrap().unwrap();
        assert_eq!(ncm::rahmen(&erstes).unwrap().len(), 2);
        assert_eq!(b.dazu(&[4; 1514]), Ok(None));
        let zweites = b.dazu(&[5; 1514]).unwrap().unwrap();
        assert_eq!(ncm::rahmen(&zweites).unwrap().len(), 2);
        assert_eq!(le16(&erstes, 6) + 1, le16(&zweites, 6), "Folgenummer zählt");
        assert_eq!(b.anzahl(), 1);
        // ohne Höchstzahl: der dritte große Rahmen passt nicht mehr in 4096 Byte
        let mut g = Buendler::neu(ausgabe(&antwort(4096, 4, 0, 4, 0)).unwrap());
        assert_eq!(g.dazu(&[7; 1514]), Ok(None));
        assert_eq!(g.dazu(&[8; 1514]), Ok(None));
        let voll = g.dazu(&[9; 1514]).unwrap().unwrap();
        assert!(voll.len() <= 4096 && ncm::rahmen(&voll).unwrap().len() == 2);
        assert_eq!(b.dazu(&[0; 13]), Err(KeinRahmen));
        assert_eq!(b.dazu(&[0; 1519]), Err(KeinRahmen));
    }

    #[test]
    fn unsinnige_parameter_werden_ersetzt_oder_abgelehnt() {
        let p = ausgabe(&antwort(8192, 0, 9, 3, 0)).unwrap();
        assert_eq!(
            (p.teiler, p.rest, p.ausrichtung, p.rahmen_max),
            (4, 0, 4, SENDE_RAHMEN_MAX)
        );
        assert!(
            ausgabe(&antwort(1000, 4, 0, 4, 0)).is_none(),
            "kein voller Rahmen"
        );
        assert!(ausgabe(&antwort(8192, 4, 0, 4, 0)[..27]).is_none());
        // jede Kombination ergibt Bündel, die das Gerät liest und die in max passen
        let mut s = 7u32;
        for _ in 0..3000 {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let a = antwort(
                s % 40000,
                (s >> 8) as u16 % 600,
                (s >> 4) as u16 % 700,
                1 << (s % 9),
                (s >> 20) as u16 % 40,
            );
            let Some(p) = ausgabe(&a) else { continue };
            let mut b = Buendler::neu(p);
            for i in 0..40usize {
                let r = vec![i as u8; 14 + (i * 97) % 1500];
                if let Ok(Some(ntb)) = b.dazu(&r) {
                    assert!(ntb.len() <= p.max);
                    assert!(!ncm::rahmen(&ntb).unwrap().is_empty());
                }
            }
        }
    }

    #[test]
    fn nullpaket_nur_auf_einer_paketgrenze_unter_der_hoechstlaenge() {
        assert!(nullpaket(1024, 512, 16384));
        assert!(!nullpaket(1000, 512, 16384));
        assert!(!nullpaket(16384, 512, 16384));
        assert!(!nullpaket(1024, 0, 16384));
    }
}
