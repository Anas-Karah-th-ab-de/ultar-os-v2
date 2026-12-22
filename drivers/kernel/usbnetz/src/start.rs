//! Die Bausteine mit eigenem Protokoll in Betrieb nehmen, für Kern und USB-Treiberprozess gleich:
//! beide geben nur ihren Weg zum Endpunkt 0 ([`Weg`]) und bewegen danach die Übertragungen.
//!
//! * [`starten`]: Einrichtungsfolge und MAC-Adresse. AX88179: erst Strom und Takte, dann die Adresse
//!   lesen (`NODE_ID`), dann der Rest aus [`ax88179::einrichten`] und die Aushandlung am Kabel neu.
//!   RTL8153: Empfang gesperrt halten, Zurücksetzen, aus dem Betrieb ohne Rechner („OOB“) holen,
//!   Puffer und Schwellen, ein Rahmen je Übertragung, Empfang und Senden an, Sperre auf.
//! * [`zustand`]: Verbindung und Geschwindigkeit aus der PHY; beim AX88179 dazu die Betriebsart.
//! * [`meldung`], [`rahmen`], [`verpackt`]: Interrupt-Paket, Empfangsbündel, ein Rahmen zum Senden.
//!
//! Reihenfolge und Register nach den öffentlichen Linux-Treibern (Verhalten, kein Code). Beim RTL8153
//! fehlen Stromsparen (U1/U2, ALDPS, EEE), Prüfsummen-Auslagerung und die PHY-Nachbesserungen.

use crate::hersteller::Baustein;
use crate::rtl8153::{ANFRAGE, PLA, USB};
use crate::{ax88179, rtl8153};
use alloc::vec::Vec;

/// Steueranfrage ohne Länge: `bmRequestType`, `bRequest`, `wValue`, `wIndex`.
pub type Anfrage = (u8, u8, u16, u16);

/// Endpunkt 0 des Geräts.
pub trait Weg {
    /// Schickt `daten` (die Länge der Anfrage); ob das Gerät sie nahm.
    fn senden(&mut self, a: Anfrage, daten: &[u8]) -> bool;
    /// Liest `aus` ganz; `false` bei Ablehnung oder zu kurzer Antwort.
    fn lesen(&mut self, a: Anfrage, aus: &mut [u8]) -> bool;
    /// Wartet.
    fn warten(&mut self, ms: u32);
}

/// Größtes Empfangsbündel (AX88179: `RX_BULKIN_QCTRL` höchstens 22 + 2 KiB).
pub const EMPFANG_MAX: usize = 24 * 1024;

const LESEN: u8 = 0xc0;
const SCHREIBEN: u8 = 0x40;
/// So oft wird ein Zustandsbit abgefragt (je 1 ms).
const VERSUCHE: u32 = 1000;

// RTL8153, Bereich PLA
const PLA_RMS: u16 = 0xc016;
const PLA_RXFIFO: [(u16, u32, u8); 3] = [
    (0xc0a0, 0x0008_0002, 4),
    (0xc0a4, 0x00a0, 2),
    (0xc0a8, 0x0110, 2),
];
const PLA_MAR: u16 = 0xcd00;
const PLA_TCR0: u16 = 0xe610;
/// Fassung des Bausteins (Bits 4–7 und 10–14).
const PLA_TCR1: u16 = 0xe612;
const PLA_MTPS: u16 = 0xe615;
const PLA_TXFIFO: u16 = 0xe618;
const PLA_OOB: u16 = 0xe84f;
const PLA_MISC_1: u16 = 0xe85a;
const PLA_SFF_STS_7: u16 = 0xe8de;
// Bereich USB
const USB_CTRL: u16 = 0xd406;
const USB_RXDMA_OWN: u16 = 0xd437;
const USB_BMU_RESET: u16 = 0xd4b0;

const CR_RST: u32 = 0x10;
const CR_RE_TE: u32 = 0x08 | 0x04;
const RCR_FILTER: u32 = 0x0f;
const RCR_AN: u32 = 0x02 | 0x04 | 0x08;
const SPERRE: u32 = 0x0008;
const OOB_AN: u32 = 0x80;
const LISTE_BEREIT: u32 = 0x02;
const LISTE_NEU: u32 = 0x8000;
const MCU_LEIHT: u32 = 0x4000;
const TCR0_FIFO: u32 = 0x0080;
const OHNE_BUENDEL: u32 = 0x0010;
/// VLAN-Rahmen mit Prüfsumme.
const RMS_WERT: u32 = 1522;
/// Größtes Sendepaket in Einheiten von 64 Byte (12 KiB).
const MTPS_WERT: u32 = 192;

/// Register des RTL8153 mit 1, 2 oder 4 Byte über Worte mit Byte-Freigaben.
struct Rtl<'a>(&'a mut dyn Weg);

impl Rtl<'_> {
    fn lesen(&mut self, bereich: u16, reg: u16, breite: u8) -> Result<u32, &'static str> {
        let mut w = [0u8; 4];
        if !self.0.lesen((LESEN, ANFRAGE, reg & !3, bereich), &mut w) {
            return Err("rtl8153: register nicht gelesen");
        }
        let v = u32::from_le_bytes(w) >> (8 * u32::from(reg & 3));
        Ok(if breite == 4 {
            v
        } else {
            v & ((1 << (8 * u32::from(breite))) - 1)
        })
    }

    fn setzen(
        &mut self,
        bereich: u16,
        reg: u16,
        wert: u32,
        breite: u8,
    ) -> Result<(), &'static str> {
        let s = rtl8153::schreiben(bereich, reg, wert, breite).ok_or("rtl8153: breite")?;
        let ok = self
            .0
            .senden((SCHREIBEN, ANFRAGE, s.adresse, s.index), &s.daten);
        ok.then_some(()).ok_or("rtl8153: register abgelehnt")
    }

    /// Bits `weg` löschen, Bits `an` setzen, der Rest bleibt.
    fn aendern(
        &mut self,
        bereich: u16,
        reg: u16,
        breite: u8,
        weg: u32,
        an: u32,
    ) -> Result<(), &'static str> {
        let v = self.lesen(bereich, reg, breite)?;
        self.setzen(bereich, reg, v & !weg | an, breite)
    }

    /// Wartet, bis `maske` in einem Byte des Bereichs PLA gleich `soll` ist.
    fn bis(
        &mut self,
        reg: u16,
        maske: u32,
        soll: u32,
        sonst: &'static str,
    ) -> Result<(), &'static str> {
        for _ in 0..VERSUCHE {
            if self.lesen(PLA, reg, 1)? & maske == soll {
                return Ok(());
            }
            self.0.warten(1);
        }
        Err(sonst)
    }

    fn zuruecksetzen(&mut self) -> Result<(), &'static str> {
        self.setzen(PLA, rtl8153::PLA_CR, CR_RST, 1)?;
        self.bis(
            rtl8153::PLA_CR,
            CR_RST,
            0,
            "rtl8153: zuruecksetzen endet nicht",
        )
    }

    fn starten(&mut self) -> Result<[u8; 6], &'static str> {
        let mut idr = [0u8; 8];
        for (i, teil) in idr.chunks_exact_mut(4).enumerate() {
            let v = self.lesen(PLA, rtl8153::PLA_IDR + 4 * i as u16, 4)?;
            teil.copy_from_slice(&v.to_le_bytes());
        }
        let mac = rtl8153::mac(&idr).ok_or("rtl8153: keine gueltige adresse")?;
        // still: Empfang gesperrt, kein Filter, Baustein und Puffersteuerung zurückgesetzt
        self.aendern(PLA, PLA_MISC_1, 2, 0, SPERRE)?;
        self.aendern(PLA, rtl8153::PLA_RCR, 4, RCR_FILTER, 0)?;
        self.zuruecksetzen()?;
        self.aendern(USB, USB_BMU_RESET, 1, 3, 0)?;
        self.aendern(USB, USB_BMU_RESET, 1, 0, 3)?;
        // aus dem Betrieb ohne Rechner: die Pufferliste gehört wieder der USB-Seite
        self.aendern(PLA, PLA_OOB, 1, OOB_AN, 0)?;
        self.aendern(PLA, PLA_SFF_STS_7, 2, MCU_LEIHT, 0)?;
        self.bis(
            PLA_OOB,
            LISTE_BEREIT,
            LISTE_BEREIT,
            "rtl8153: pufferliste nicht bereit",
        )?;
        self.aendern(PLA, PLA_SFF_STS_7, 2, 0, LISTE_NEU)?;
        self.bis(
            PLA_OOB,
            LISTE_BEREIT,
            LISTE_BEREIT,
            "rtl8153: pufferliste nicht bereit",
        )?;
        // Größen und Schwellen
        self.setzen(PLA, PLA_RMS, RMS_WERT, 2)?;
        self.setzen(PLA, PLA_MTPS, MTPS_WERT, 1)?;
        self.aendern(PLA, PLA_TCR0, 2, 0, TCR0_FIFO)?;
        self.zuruecksetzen()?;
        for (reg, wert, breite) in PLA_RXFIFO {
            self.setzen(PLA, reg, wert, breite)?;
        }
        self.setzen(PLA, PLA_TXFIFO, 0x0100_0008, 4)?;
        // ein Rahmen je Übertragung; alle Gruppen, Rundrufe, eigene Adresse
        self.aendern(USB, USB_CTRL, 2, 0, OHNE_BUENDEL)?;
        self.setzen(PLA, PLA_MAR, u32::MAX, 4)?;
        self.setzen(PLA, PLA_MAR + 4, u32::MAX, 4)?;
        self.aendern(PLA, rtl8153::PLA_RCR, 4, RCR_FILTER, RCR_AN)?;
        self.aendern(PLA, rtl8153::PLA_CR, 1, 0, CR_RE_TE)?;
        // ab RTL8153B (Fassung 0x60xx) übernimmt der Baustein die Bündelung erst auf Ansage
        if self.lesen(PLA, PLA_TCR1, 2)? & 0x7cf0 >= 0x6000 {
            self.setzen(USB, USB_RXDMA_OWN, 3, 1)?;
        }
        self.aendern(PLA, PLA_MISC_1, 2, SPERRE, 0)?;
        Ok(mac)
    }
}

fn ax_starten(w: &mut dyn Weg, usb3: bool) -> Result<[u8; 6], &'static str> {
    let schritt = |w: &mut dyn Weg, a: &ax88179::Anfrage| {
        let ok = w.senden((SCHREIBEN, a.anfrage, a.wert, a.index), &a.daten);
        if a.warten_ms > 0 {
            w.warten(a.warten_ms);
        }
        ok.then_some(()).ok_or("ax88179: register abgelehnt")
    };
    // die Adresse gibt es erst mit Strom und Takt
    let vorher = |a: &&ax88179::Anfrage| a.wert != ax88179::NODE_ID;
    for a in ax88179::einrichten([0; 6], usb3).iter().take_while(vorher) {
        schritt(w, a)?;
    }
    let mut mac = [0u8; 6];
    if !w.lesen((LESEN, ax88179::ACCESS_MAC, ax88179::NODE_ID, 6), &mut mac) {
        return Err("ax88179: adresse nicht gelesen");
    }
    if mac == [0; 6] || mac[0] & 1 != 0 {
        return Err("ax88179: keine gueltige adresse");
    }
    for a in ax88179::einrichten(mac, usb3).iter().skip_while(vorher) {
        schritt(w, a)?;
    }
    // BMCR: Aushandlung an und neu (lehnt die PHY ab, bleibt die vom Einschalten)
    w.senden(
        (SCHREIBEN, ax88179::ACCESS_PHY, ax88179::PHY_ID, 0),
        &0x1200u16.to_le_bytes(),
    );
    Ok(mac)
}

/// Nimmt den Baustein in Betrieb; seine MAC-Adresse. `usb3`: SuperSpeed.
pub fn starten(b: Baustein, w: &mut dyn Weg, usb3: bool) -> Result<[u8; 6], &'static str> {
    match b {
        Baustein::Ax88179 => ax_starten(w, usb3),
        Baustein::Rtl8153 => Rtl(w).starten(),
    }
}

/// Verbindung und Mbit/s aus der PHY (AX88179: stellt die Betriebsart dazu ein); `None`: keine
/// Antwort, der bisherige Zustand gilt weiter.
pub fn zustand(b: Baustein, w: &mut dyn Weg) -> Option<(bool, u32)> {
    match b {
        Baustein::Ax88179 => {
            let mut s = [0u8; 2];
            let a = (
                LESEN,
                ax88179::ACCESS_PHY,
                ax88179::PHY_ID,
                ax88179::PHY_STATUS,
            );
            if !w.lesen(a, &mut s) {
                return None;
            }
            let v = ax88179::verbindung(u16::from_le_bytes(s));
            if v.steht {
                let art = ax88179::betriebsart(&v).to_le_bytes();
                w.senden((SCHREIBEN, ax88179::ACCESS_MAC, ax88179::MEDIUM, 2), &art);
            }
            Some((v.steht, v.mbit))
        }
        Baustein::Rtl8153 => {
            let v = Rtl(w).lesen(PLA, rtl8153::PLA_PHYSTATUS, 1).ok()?;
            let (steht, mbit, _) = rtl8153::verbindung(v as u8);
            Some((steht, mbit))
        }
    }
}

/// Ob ein Interrupt-Paket verlangt, die Verbindung neu zu lesen (`steht`: wie zuletzt gelesen).
pub fn meldung(b: Baustein, paket: &[u8], steht: bool) -> bool {
    match b {
        // drittes Byte, Bit 0: Verbindung der PHY
        Baustein::Ax88179 => paket.len() >= 4 && (paket[2] & 1 != 0) != steht,
        Baustein::Rtl8153 => paket.len() >= 2 && rtl8153::meldung_verbindung(paket) != steht,
    }
}

/// Die Rahmen eines Empfangsbündels als (Versatz, Länge).
pub fn rahmen(b: Baustein, bund: &[u8]) -> Vec<(usize, usize)> {
    match b {
        Baustein::Ax88179 => ax88179::empfang(bund),
        Baustein::Rtl8153 => rtl8153::empfang(bund),
    }
}

/// Ein Rahmen mit dem Kopf des Bausteins; ob ein Nullpaket ihn abschließt.
pub fn verpackt(b: Baustein, rahmen: &[u8], paket: u16) -> (Vec<u8>, bool) {
    let mut v = match b {
        Baustein::Ax88179 => ax88179::sendekopf(rahmen.len(), paket.into()).to_vec(),
        Baustein::Rtl8153 => rtl8153::sendekopf(rahmen.len()).to_vec(),
    };
    v.extend_from_slice(rahmen);
    let voll = paket != 0 && v.len().is_multiple_of(paket.into());
    if voll && b == Baustein::Ax88179 {
        // der Kopf sagt es an (Bit 15/31): ein Füllbyte statt eines Nullpakets
        v.push(0);
        return (v, false);
    }
    (v, voll)
}

#[cfg(test)]
#[path = "start_tests.rs"]
mod tests;
