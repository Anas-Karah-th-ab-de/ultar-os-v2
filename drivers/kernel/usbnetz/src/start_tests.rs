//! Die Einrichtung gegen nachgebaute Bausteine: Register mit Byte-Freigaben, ein Zurücksetzen, das
//! dauert, eine Pufferliste, die erst nach dem OOB-Betrieb bereit wird, eine Adresse, die es erst mit
//! Strom und Takt gibt – und Bausteine, die einen Schritt ablehnen oder nie fertig werden.

use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Falsch {
    /// (Bereich, Byte-Adresse) → Wert; beim AX88179 ist der Bereich die Anfrage.
    reg: BTreeMap<(u16, u16), u8>,
    /// Geschriebene Register in ihrer Reihenfolge.
    folge: Vec<(u16, u16)>,
    ms: u32,
    /// Lesungen, bis Zurücksetzen und Pufferliste fertig sind.
    dauer: u32,
    offen: u32,
    /// Nach so vielen Anfragen lehnt das Gerät alles ab.
    bis: usize,
    zahl: usize,
    ax: bool,
}

const MAC: [u8; 6] = [0x00, 0xe0, 0x4c, 0x68, 0x01, 0x02];

impl Falsch {
    fn rtl() -> Falsch {
        let mut f = Falsch {
            dauer: 3,
            bis: usize::MAX,
            ..Falsch::default()
        };
        for (i, b) in MAC.iter().enumerate() {
            f.reg.insert((PLA, rtl8153::PLA_IDR + i as u16), *b);
        }
        // so kommt er aus dem Schlaf: OOB-Betrieb, fremde Bits, die bleiben müssen
        f.reg.insert((PLA, PLA_OOB), 0x80 | 0x01);
        f.reg.insert((PLA, PLA_SFF_STS_7 + 1), 0x41);
        f.reg.insert((PLA, PLA_MISC_1), 0x20);
        f
    }

    fn ax() -> Falsch {
        Falsch {
            ax: true,
            bis: usize::MAX,
            ..Falsch::default()
        }
    }

    fn wert(&self, bereich: u16, reg: u16, n: u16) -> u32 {
        (0..n).rev().fold(0, |v, i| {
            v << 8 | u32::from(*self.reg.get(&(bereich, reg + i)).unwrap_or(&0))
        })
    }

    fn zaehlt(&mut self) -> bool {
        self.zahl += 1;
        self.zahl <= self.bis
    }
}

impl Weg for Falsch {
    fn senden(&mut self, (rt, req, wert, index): Anfrage, daten: &[u8]) -> bool {
        assert_eq!(rt, 0x40);
        if !self.zaehlt() {
            return false;
        }
        if self.ax {
            for (i, b) in daten.iter().enumerate() {
                let (bereich, reg) = if req == 1 { (1, wert) } else { (2, index) };
                self.reg.insert((bereich, reg * 8 + i as u16), *b);
            }
            self.folge.push((req.into(), wert));
            return true;
        }
        assert_eq!((req, daten.len(), wert % 4), (5, 4, 0));
        let bereich = index & 0xff00;
        assert_eq!(index & 0xf, index >> 4 & 0xf, "Freigaben doppelt");
        for i in (0..4).filter(|i| index >> i & 1 != 0) {
            self.reg.insert((bereich, wert + i), daten[i as usize]);
            self.folge.push((bereich, wert + i));
        }
        if self.wert(PLA, rtl8153::PLA_CR, 1) & CR_RST != 0 {
            self.offen = self.dauer;
        }
        true
    }

    fn lesen(&mut self, (rt, req, wert, index): Anfrage, aus: &mut [u8]) -> bool {
        assert_eq!(rt, 0xc0);
        if !self.zaehlt() {
            return false;
        }
        if self.ax {
            // ohne PHY-Strom (0x26) und Takte (0x33) keine Adresse
            let wach = self.wert(1, 0x26 * 8, 2) == 0x20 && self.wert(1, 0x33 * 8, 1) == 3;
            if (req, wert) == (1, 0x10) && wach {
                aus.copy_from_slice(&MAC);
            } else {
                let (bereich, reg) = if req == 1 { (1, wert) } else { (2, index) };
                (0..aus.len())
                    .for_each(|i| aus[i] = self.wert(bereich, reg * 8 + i as u16, 1) as u8);
            }
            return true;
        }
        if self.offen > 0 {
            self.offen -= 1;
        } else {
            let cr = self.reg.entry((PLA, rtl8153::PLA_CR)).or_default();
            *cr &= !(CR_RST as u8);
            let oob = self.reg.entry((PLA, PLA_OOB)).or_default();
            if *oob & 0x80 == 0 {
                *oob |= LISTE_BEREIT as u8;
            }
        }
        aus.copy_from_slice(&self.wert(index, wert, 4).to_le_bytes());
        true
    }

    fn warten(&mut self, ms: u32) {
        self.ms += ms;
    }
}

#[test]
fn ein_rtl8153_kommt_aus_dem_oob_betrieb_und_empfaengt() {
    let mut f = Falsch::rtl();
    assert_eq!(starten(Baustein::Rtl8153, &mut f, true), Ok(MAC));
    assert_eq!(
        f.wert(PLA, rtl8153::PLA_CR, 1),
        CR_RE_TE,
        "Empfang und Senden an"
    );
    assert_eq!(
        f.wert(PLA, PLA_MISC_1, 2),
        0x20,
        "Sperre auf, fremdes Bit geblieben"
    );
    assert_eq!(f.wert(PLA, PLA_OOB, 1), 0x03, "nicht mehr OOB");
    assert_eq!(
        f.wert(PLA, PLA_SFF_STS_7, 2),
        0x8100,
        "Liste neu, nicht verliehen"
    );
    assert_eq!(f.wert(PLA, rtl8153::PLA_RCR, 4), RCR_AN);
    assert_eq!(f.wert(PLA, PLA_MAR, 4), u32::MAX);
    assert_eq!(f.wert(PLA, PLA_RMS, 2), 1522);
    assert_eq!(f.wert(USB, USB_CTRL, 2), OHNE_BUENDEL);
    assert_eq!(f.wert(USB, USB_BMU_RESET, 1), 3);
    assert_eq!(f.wert(USB, USB_RXDMA_OWN, 1), 0, "nur ab der B-Fassung");
    // die Sperre geht als Letztes auf, nach Empfang/Senden an
    assert_eq!(f.folge.last(), Some(&(PLA, PLA_MISC_1 + 1)));
    let an = f
        .folge
        .iter()
        .rposition(|r| *r == (PLA, rtl8153::PLA_CR))
        .unwrap();
    assert!(an < f.folge.len() - 2);
    // RTL8153B: Ansage der Bündelung
    let mut b = Falsch::rtl();
    b.reg.insert((PLA, PLA_TCR1 + 1), 0x60);
    assert_eq!(starten(Baustein::Rtl8153, &mut b, true), Ok(MAC));
    assert_eq!(b.wert(USB, USB_RXDMA_OWN, 1), 3);
}

#[test]
fn ein_ax88179_gibt_seine_adresse_erst_mit_strom_und_takt() {
    let mut f = Falsch::ax();
    assert_eq!(starten(Baustein::Ax88179, &mut f, true), Ok(MAC));
    let mac: Vec<u8> = (0..6).map(|i| f.reg[&(1, 0x10 * 8 + i)]).collect();
    assert_eq!(mac, MAC, "in den Filter geschrieben");
    assert_eq!(f.wert(2, 0, 2), 0x1200, "Aushandlung neu");
    assert!(f.ms >= 300);
    // Kabel steckt, 1000 voll: Betriebsart dazu
    f.reg.insert((2, 0x11 * 8 + 1), 0xa4);
    assert_eq!(zustand(Baustein::Ax88179, &mut f), Some((true, 1000)));
    assert_eq!(f.wert(1, 0x22 * 8, 2), 0x013b);
}

#[test]
fn abgelehnte_oder_haengende_schritte_enden_mit_fehler() {
    for (b, neu) in [
        (Baustein::Rtl8153, Falsch::rtl as fn() -> Falsch),
        (Baustein::Ax88179, Falsch::ax),
    ] {
        let mut ganz = neu();
        starten(b, &mut ganz, false).unwrap();
        // jede Anfrage einmal die erste, die abgelehnt wird (nur die Aushandlung des AX darf es)
        let pflicht = ganz.zahl - usize::from(b == Baustein::Ax88179);
        for bis in 0..pflicht {
            let mut f = neu();
            f.bis = bis;
            assert!(
                starten(b, &mut f, false).is_err(),
                "{b:?} nach {bis} Anfragen"
            );
        }
    }
    let mut f = Falsch::rtl();
    f.dauer = u32::MAX;
    assert_eq!(
        starten(Baustein::Rtl8153, &mut f, true),
        Err("rtl8153: zuruecksetzen endet nicht")
    );
    assert_eq!(f.ms, VERSUCHE, "begrenzt");
    let mut f = Falsch::rtl();
    f.reg.insert((PLA, rtl8153::PLA_IDR), 0x01);
    assert_eq!(
        starten(Baustein::Rtl8153, &mut f, true),
        Err("rtl8153: keine gueltige adresse")
    );
}

#[test]
fn verbindung_meldung_und_verpackung_beider() {
    let mut f = Falsch::rtl();
    f.reg.insert((PLA, rtl8153::PLA_PHYSTATUS), 0x0b);
    assert_eq!(zustand(Baustein::Rtl8153, &mut f), Some((true, 100)));
    f.bis = 0;
    assert_eq!(zustand(Baustein::Rtl8153, &mut f), None);
    for (b, da, weg) in [
        (Baustein::Ax88179, [0u8, 0, 1, 0, 0, 0, 0, 0], [0u8; 8]),
        (Baustein::Rtl8153, [4, 0, 0, 0, 0, 0, 0, 0], [0; 8]),
    ] {
        assert!(meldung(b, &da, false) && !meldung(b, &da, true));
        assert!(meldung(b, &weg, true) && !meldung(b, &weg, false));
        assert!(!meldung(b, &da[..1], false));
        let (v, null) = verpackt(b, &[7; 60], 1024);
        assert_eq!((v.len(), null), (68, false));
    }
    // endet auf einer Paketgrenze: Füllbyte beim AX, Nullpaket beim RTL
    assert_eq!(verpackt(Baustein::Ax88179, &[7; 504], 512).0.len(), 513);
    assert_eq!(
        verpackt(Baustein::Ax88179, &[7; 504], 512).0[4..8],
        0x8000_8000u32.to_le_bytes()
    );
    let (v, null) = verpackt(Baustein::Rtl8153, &[7; 504], 512);
    assert_eq!((v.len(), null), (512, true));
}
