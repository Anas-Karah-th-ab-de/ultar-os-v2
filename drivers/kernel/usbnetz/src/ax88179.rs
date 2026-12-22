//! ASIX AX88179 / AX88178A: USB-3-auf-Gigabit-Ethernet mit herstellereigenem Protokoll (keine
//! CDC-Klasse; Kennung 0b95:1790, auch in vielen Docks). Grundlage: die Registerbedeutungen, die
//! der Linux-Treiber `ax88179_178a` offenlegt (Namen, Adressen, Bits – keine Codeübernahme).
//!
//! * Empfang ([`empfang`]): ein Bulk-IN-Bündel trägt mehrere Rahmen hintereinander, jeder auf 8
//!   Byte aufgefüllt und mit 2 Byte Vorlauf; am Ende stehen eine Kopfliste (je Rahmen 4 Byte:
//!   Länge in Bit 16–28, Fehlerbits 29 und 31) und als letzte 4 Byte Anzahl und Versatz der Liste.
//! * Senden ([`sendekopf`]): 8 Byte Kopf vor dem Rahmen (Länge, dann Segmentgröße 0).
//! * Einrichten ([`einrichten`]): die Folge herstellereigener Steueranfragen (Strom, Takt,
//!   MAC, Empfangsbündel, Pausegrenzen, Empfangsfilter); danach die Betriebsart nach dem
//!   Zustand der PHY ([`betriebsart`]).

use crate::{RAHMEN_MAX, RAHMEN_MIN};
use alloc::vec::Vec;

/// Hersteller- und Gerätekennungen (AX88179, AX88178A).
pub const KENNUNGEN: [(u16, u16); 2] = [(0x0b95, 0x1790), (0x0b95, 0x178a)];
/// Herstellereigene Anfragen: MAC-Register, PHY-Register.
pub const ACCESS_MAC: u8 = 0x01;
/// PHY-Register (Wert = PHY-Adresse, Index = Register).
pub const ACCESS_PHY: u8 = 0x02;
/// Adresse der eingebauten PHY.
pub const PHY_ID: u16 = 0x03;
const PHYPWR_RSTCTL: u16 = 0x26;
const PHYPWR_IPRL: u16 = 0x0020;
const CLK_SELECT: u16 = 0x33;
const CLK_ACS_BCS: u8 = 0x03;
/// Die MAC-Adresse (6 Byte).
pub(crate) const NODE_ID: u16 = 0x10;
const RX_BULKIN_QCTRL: u16 = 0x2e;
const PAUSE_HOCH: u16 = 0x54;
const PAUSE_TIEF: u16 = 0x55;
const RXCOE_CTL: u16 = 0x34;
const TXCOE_CTL: u16 = 0x35;
const RX_CTL: u16 = 0x0b;
/// Empfangsfilter: CRC-Fehler verwerfen, IP-Kopf ausrichten, Start, Rundrufe, alle Gruppen.
const RX_CTL_WERT: u16 = 0x0100 | 0x0200 | 0x0080 | 0x0008 | 0x0002;
/// Betriebsart (Medium Status Mode) und ihre Bits.
pub const MEDIUM: u16 = 0x22;
const M_GIGA: u16 = 0x0001;
const M_VOLL: u16 = 0x0002;
const M_125MHZ: u16 = 0x0008;
const M_RXFLUSS: u16 = 0x0010;
const M_TXFLUSS: u16 = 0x0020;
const M_EMPFANG: u16 = 0x0100;
const M_100: u16 = 0x0200;
/// PHY-Register mit Verbindung, Geschwindigkeit und Duplex.
pub const PHY_STATUS: u16 = 0x11;
const RXHDR_CRC_FEHLER: u32 = 1 << 29;
const RXHDR_VERWORFEN: u32 = 1 << 31;
/// Höchstens so viele Rahmen je Bündel.
pub const RAHMEN_JE_BUENDEL: usize = 64;

/// Eine herstellereigene Steueranfrage (Richtung Gerät, Typ 0x40): Anfrage, Wert, Index, Daten;
/// `warten_ms`: so lange danach warten.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anfrage {
    /// `bRequest`
    pub anfrage: u8,
    /// `wValue` (Register)
    pub wert: u16,
    /// `wIndex` (Länge des Registers in Byte)
    pub index: u16,
    /// Daten
    pub daten: Vec<u8>,
    /// Pause danach (ms)
    pub warten_ms: u32,
}

fn mac_reg(reg: u16, daten: &[u8], warten_ms: u32) -> Anfrage {
    Anfrage {
        anfrage: ACCESS_MAC,
        wert: reg,
        index: daten.len() as u16,
        daten: daten.to_vec(),
        warten_ms,
    }
}

/// Die Einrichtungsfolge bis vor die Betriebsart (die kommt mit der Verbindung): PHY aus dem
/// Ruhezustand, Takte an, MAC setzen, Empfangsbündel (USB 3: bis 18 KiB, Zeitgrenze 0x4f),
/// Pausegrenzen, Prüfsummen-Auslagerung aus (der Netzstapel prüft selbst), Empfangsfilter.
pub fn einrichten(mac: [u8; 6], usb3: bool) -> Vec<Anfrage> {
    let rx = PHYPWR_IPRL.to_le_bytes();
    let buendel: [u8; 5] = if usb3 {
        [7, 0x4f, 0, 0x12, 0xff]
    } else {
        // USB 2: kleinere Bündel (bis 2 KiB je Mikrorahmen-Gruppe)
        [7, 0x20, 3, 0x16, 0xff]
    };
    alloc::vec![
        mac_reg(PHYPWR_RSTCTL, &[0, 0], 10),
        mac_reg(PHYPWR_RSTCTL, &rx, 200),
        mac_reg(CLK_SELECT, &[CLK_ACS_BCS], 100),
        mac_reg(NODE_ID, &mac, 0),
        mac_reg(RX_BULKIN_QCTRL, &buendel, 0),
        mac_reg(PAUSE_HOCH, &[0x34], 0),
        mac_reg(PAUSE_TIEF, &[0x52], 0),
        mac_reg(RXCOE_CTL, &[0], 0),
        mac_reg(TXCOE_CTL, &[0], 0),
        mac_reg(RX_CTL, &RX_CTL_WERT.to_le_bytes(), 0),
    ]
}

/// Was die PHY meldet (Register [`PHY_STATUS`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verbindung {
    /// Kabel steckt, Gegenstelle da.
    pub steht: bool,
    /// Mbit/s (10, 100, 1000).
    pub mbit: u32,
    /// Vollduplex.
    pub voll: bool,
}

/// Liest das PHY-Statusregister.
pub fn verbindung(phy_status: u16) -> Verbindung {
    let mbit = match phy_status & 0xc000 {
        0x8000 => 1000,
        0x4000 => 100,
        _ => 10,
    };
    Verbindung {
        steht: phy_status & 0x0400 != 0,
        mbit,
        voll: phy_status & 0x2000 != 0,
    }
}

/// Der Wert der Betriebsart für eine stehende Verbindung (Register [`MEDIUM`], 2 Byte).
pub fn betriebsart(v: &Verbindung) -> u16 {
    let mut m = M_EMPFANG | M_RXFLUSS | M_TXFLUSS;
    if v.voll {
        m |= M_VOLL;
    }
    match v.mbit {
        1000 => m |= M_GIGA | M_125MHZ,
        100 => m |= M_100,
        _ => {}
    }
    m
}

/// Die Rahmen eines Empfangsbündels als (Versatz, Länge). Rahmen mit Fehlerbit, ohne
/// Ethernet-Länge oder über die Kopfliste hinaus werden ausgelassen; eine Kopfliste außerhalb
/// des Bündels gibt keinen Rahmen.
pub fn empfang(b: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if b.len() < 4 {
        return out;
    }
    let ende = b.len() - 4;
    let kopf = le32(b, ende);
    let (anzahl, liste) = ((kopf & 0xffff) as usize, (kopf >> 16) as usize);
    // die Liste liegt hinter den Rahmen und vor dem letzten Wort, auf 4 ausgerichtet
    if !liste.is_multiple_of(4) || liste > ende || anzahl > (ende - liste) / 4 {
        return out;
    }
    let mut pos = 0usize;
    for i in 0..anzahl.min(RAHMEN_JE_BUENDEL) {
        let k = le32(b, liste + i * 4);
        let laenge = ((k >> 16) & 0x1fff) as usize;
        // jeder Rahmen belegt seine auf 8 aufgefüllte Länge, auch ein fehlerhafter
        let belegt = (laenge + 7) & !7;
        if laenge < 2 || pos + laenge > liste {
            break;
        }
        let rahmen = laenge - 2;
        if k & (RXHDR_CRC_FEHLER | RXHDR_VERWORFEN) == 0
            && (RAHMEN_MIN..=RAHMEN_MAX).contains(&rahmen)
        {
            out.push((pos + 2, rahmen));
        }
        pos += belegt;
    }
    out
}

/// Der Sendekopf vor einem Rahmen der Länge `laenge`; `max_paket`: die Paketgröße des
/// Bulk-OUT-Endpunkts (ist das Ganze ein Vielfaches davon, sagt Bit 15 der zweiten Hälfte dem
/// Gerät, dass kein Nullpaket folgt).
pub fn sendekopf(laenge: usize, max_paket: usize) -> [u8; 8] {
    let mut k = [0u8; 8];
    k[0..4].copy_from_slice(&(laenge as u32).to_le_bytes());
    let mut zwei = 0u32;
    if max_paket != 0 && (laenge + 8).is_multiple_of(max_paket) {
        zwei |= 0x8000_8000;
    }
    k[4..8].copy_from_slice(&zwei.to_le_bytes());
    k
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ein Bündel aus Rahmen (Länge, Fehlerbits) wie das Gerät es schickt.
    fn buendel(rahmen: &[(usize, u32, u8)]) -> Vec<u8> {
        let mut b = Vec::new();
        let mut koepfe = Vec::new();
        for (n, fehler, fuell) in rahmen {
            let laenge = n + 2;
            b.extend_from_slice(&[0, 0]);
            b.extend(core::iter::repeat_n(*fuell, *n));
            while !b.len().is_multiple_of(8) {
                b.push(0);
            }
            koepfe.push(((laenge as u32) << 16) | fehler);
        }
        let liste = b.len();
        for k in &koepfe {
            b.extend_from_slice(&k.to_le_bytes());
        }
        b.extend_from_slice(&((koepfe.len() as u32) | ((liste as u32) << 16)).to_le_bytes());
        b
    }

    #[test]
    fn rahmen_eines_buendels_werden_einzeln_genommen() {
        let b = buendel(&[(60, 0, 0x11), (1514, 0, 0x22), (98, 0, 0x33)]);
        let r = empfang(&b);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0], (2, 60));
        for ((at, n), fill) in r.iter().zip([0x11u8, 0x22, 0x33]) {
            assert!(b[*at..*at + *n].iter().all(|x| *x == fill));
        }
    }

    #[test]
    fn fehlerhafte_rahmen_werden_ausgelassen_die_folgenden_nicht() {
        let b = buendel(&[
            (60, RXHDR_CRC_FEHLER, 0x11),
            (70, RXHDR_VERWORFEN, 0x22),
            (80, 0, 0x33),
        ]);
        let r = empfang(&b);
        assert_eq!(r.len(), 1);
        assert!(b[r[0].0..r[0].0 + 80].iter().all(|x| *x == 0x33));
    }

    #[test]
    fn eine_kopfliste_ausserhalb_gibt_nichts_und_nichts_stuerzt() {
        let good = buendel(&[(60, 0, 1), (1514, 0, 2)]);
        // Gegenprobe
        assert_eq!(empfang(&good).len(), 2);
        let mut bad = good.clone();
        let n = bad.len();
        bad[n - 2..].copy_from_slice(&0xfff0u16.to_le_bytes());
        assert!(empfang(&bad).is_empty());
        for cut in 0..good.len() {
            let _ = empfang(&good[..cut]);
        }
        let mut x = 0x9e37_79b9u32;
        for i in 0..good.len() * 4 {
            let mut b = good.clone();
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            b[i % good.len()] = x as u8;
            let l = b.len();
            b[l - 1 - (x as usize >> 8) % 4] = (x >> 16) as u8;
            for (at, n) in empfang(&b) {
                assert!(at + n <= b.len());
            }
        }
    }

    #[test]
    fn sendekopf_und_betriebsart() {
        assert_eq!(sendekopf(60, 1024), [60, 0, 0, 0, 0, 0, 0, 0]);
        // 1016 + 8 = 1024: Vielfaches der Paketgröße
        assert_eq!(&sendekopf(1016, 1024)[4..], &0x8000_8000u32.to_le_bytes());
        let giga = verbindung(0x0400 | 0x2000 | 0x8000);
        assert_eq!(
            giga,
            Verbindung {
                steht: true,
                mbit: 1000,
                voll: true
            }
        );
        assert_eq!(
            betriebsart(&giga),
            0x0100 | 0x0010 | 0x0020 | 0x0002 | 0x0001 | 0x0008
        );
        let hundert = verbindung(0x0400 | 0x4000);
        assert_eq!(betriebsart(&hundert), 0x0100 | 0x0010 | 0x0020 | 0x0200);
        assert!(!verbindung(0).steht);
    }

    #[test]
    fn die_einrichtung_setzt_mac_und_filter_in_dieser_folge() {
        let f = einrichten([0x02, 1, 2, 3, 4, 5], true);
        let regs: Vec<u16> = f.iter().map(|a| a.wert).collect();
        assert_eq!(
            regs,
            alloc::vec![0x26, 0x26, 0x33, 0x10, 0x2e, 0x54, 0x55, 0x34, 0x35, 0x0b]
        );
        assert!(f
            .iter()
            .all(|a| a.anfrage == ACCESS_MAC && a.index as usize == a.daten.len()));
        assert_eq!(f[3].daten, alloc::vec![0x02, 1, 2, 3, 4, 5]);
        assert_eq!(f[1].warten_ms, 200);
        assert_ne!(einrichten([0; 6], false)[4].daten, f[4].daten);
    }
}
