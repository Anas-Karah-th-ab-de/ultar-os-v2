//! Netzkarten mit herstellereigenem Protokoll: welcher Baustein hinter einer Kennung steckt und
//! wo seine Endpunkte in einer Konfiguration liegen (eine Schnittstelle der Klasse 0xff mit
//! Bulk-IN, Bulk-OUT und meist einem Interrupt-IN).

use crate::{ax88179, rtl8153};

/// Ein Baustein mit eigenem Treiber.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Baustein {
    /// ASIX AX88179/AX88178A
    Ax88179,
    /// Realtek RTL8153
    Rtl8153,
}

/// Der Baustein hinter Hersteller- und Gerätekennung.
pub fn baustein(hersteller: u16, geraet: u16) -> Option<Baustein> {
    let k = (hersteller, geraet);
    if ax88179::KENNUNGEN.contains(&k) {
        Some(Baustein::Ax88179)
    } else if rtl8153::KENNUNGEN.contains(&k) {
        Some(Baustein::Rtl8153)
    } else {
        None
    }
}

/// Endpunkt: (Adresse, größtes Paket).
pub type Ende = (u8, u16);

/// Was beim Lesen einer Schnittstelle gesammelt ist: Nummer, Bulk-IN, Bulk-OUT, Interrupt-IN.
type Gesammelt = (u8, Option<Ende>, Option<Ende>, Option<(u8, u16, u8)>);

/// Die herstellereigene Schnittstelle einer Konfiguration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schnittstelle {
    /// `bInterfaceNumber`
    pub nummer: u8,
    /// Bulk-IN
    pub ein: Ende,
    /// Bulk-OUT
    pub aus: Ende,
    /// Interrupt-IN: (Adresse, Paket, `bInterval`)
    pub meldung: Option<(u8, u16, u8)>,
}

/// Die erste Schnittstelle der Klasse 0xff (Einstellung 0) mit Bulk-IN und Bulk-OUT.
pub fn schnittstelle(cd: &[u8]) -> Option<Schnittstelle> {
    let mut i = 0usize;
    let mut aktuell: Option<Gesammelt> = None;
    let mut fertig = None;
    while i + 2 <= cd.len() {
        let len = cd[i] as usize;
        if len < 2 || i + len > cd.len() {
            break;
        }
        let d = &cd[i..i + len];
        match d[1] {
            4 if len >= 9 => {
                if let Some(s) = aktuell.take().and_then(passt) {
                    fertig.get_or_insert(s);
                }
                aktuell = (d[3] == 0 && d[5] == 0xff).then_some((d[2], None, None, None));
            }
            5 if len >= 7 => {
                if let Some(a) = aktuell.as_mut() {
                    let paket = u16::from_le_bytes([d[4], d[5]]) & 0x7ff;
                    match (d[3] & 3, d[2] & 0x80 != 0) {
                        (2, true) => a.1 = a.1.or(Some((d[2], paket))),
                        (2, false) => a.2 = a.2.or(Some((d[2], paket))),
                        (3, true) => a.3 = a.3.or(Some((d[2], paket, d[6]))),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        i += len;
    }
    if let Some(s) = aktuell.and_then(passt) {
        fertig.get_or_insert(s);
    }
    fertig
}

fn passt(a: Gesammelt) -> Option<Schnittstelle> {
    let (nummer, ein, aus, meldung) = a;
    let (ein, aus) = (ein?, aus?);
    (ein.1 != 0 && aus.1 != 0).then_some(Schnittstelle {
        nummer,
        ein,
        aus,
        meldung,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    /// Wie `lsusb -v` eines AX88179 sie zeigt: Konfiguration, Schnittstelle 0 Klasse ff,
    /// Interrupt 0x81 (8 Byte, Intervall 11), Bulk 0x82 IN und 0x03 OUT zu 1024 Byte (USB 3).
    pub(crate) fn ax88179_konfiguration() -> Vec<u8> {
        let mut c = alloc::vec![9, 2, 39, 0, 1, 1, 0, 0xa0, 124];
        c.extend_from_slice(&[9, 4, 0, 0, 3, 0xff, 0xff, 0, 0]);
        c.extend_from_slice(&[7, 5, 0x81, 3, 8, 0, 11]);
        c.extend_from_slice(&[7, 5, 0x82, 2, 0, 4, 0]);
        c.extend_from_slice(&[7, 5, 0x03, 2, 0, 4, 0]);
        c
    }

    #[test]
    fn kennungen_und_schnittstelle_eines_ax88179() {
        assert_eq!(baustein(0x0b95, 0x1790), Some(Baustein::Ax88179));
        assert_eq!(baustein(0x0bda, 0x8153), Some(Baustein::Rtl8153));
        assert_eq!(baustein(0x0bda, 0x8152), None);
        let s = schnittstelle(&ax88179_konfiguration()).unwrap();
        assert_eq!(s.nummer, 0);
        assert_eq!(
            (s.ein, s.aus, s.meldung),
            ((0x82, 1024), (0x03, 1024), Some((0x81, 8, 11)))
        );
    }

    #[test]
    fn ohne_bulk_paar_oder_klasse_ff_keine_schnittstelle_und_kein_absturz() {
        let c = ax88179_konfiguration();
        assert!(schnittstelle(&c[..c.len() - 7]).is_none(), "ohne Bulk-OUT");
        let mut k = c.clone();
        k[9 + 5] = 0x02;
        assert!(schnittstelle(&k).is_none(), "CDC statt Herstellerklasse");
        for n in 0..c.len() {
            let _ = schnittstelle(&c[..n]);
        }
        let mut s = 5u32;
        for _ in 0..20_000 {
            let mut x = c.clone();
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let at = s as usize % x.len();
            x[at] = (s >> 8) as u8;
            let _ = schnittstelle(&x);
        }
    }
}
