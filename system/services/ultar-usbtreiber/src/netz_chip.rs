//! Network chips with their own protocol (`ultar_usbnetz`): ASIX AX88179 and Realtek RTL8153.
//! Bound when a configuration has no CDC or RNDIS function but a vendor interface (class 0xff)
//! and the device's ids name one of the chips. Setup over endpoint 0 with the chips' vendor
//! requests; the link is read from the PHY when the chip says on its interrupt endpoint that
//! something changed (and once after the start), never assumed.

use super::{err, Net, Wire};
use crate::geraete::{Usb, UsbDevice};
use std::io;
use ultar_usbnetz::hersteller::{baustein, Baustein, Schnittstelle};
use ultar_usbnetz::{ax88179, rtl8153};

/// Receive buffer of a chip: AX88179 gathers up to about 20 KiB of frames per transfer
/// (`RX_BULKIN_QCTRL`), RTL8153 up to 16 KiB; one buffer holds a whole transfer.
const CHIP_RX: u32 = 24 * 1024;

/// A chip this process drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    /// ASIX AX88179 (`usb3`: SuperSpeed, its larger receive gathering).
    Ax { usb3: bool },
    /// Realtek RTL8153.
    Rtl,
}

impl Chip {
    /// The frames of one receive transfer as (offset, length).
    pub(super) fn frames(&self, raw: &[u8]) -> Vec<(usize, usize)> {
        match self {
            Chip::Ax { .. } => ax88179::empfang(raw),
            Chip::Rtl => rtl8153::empfang(raw),
        }
    }

    /// One frame with the chip's header in front; whether an empty packet closes it.
    pub(super) fn framed(&self, frame: &[u8], packet: u16) -> (Vec<u8>, bool) {
        let mut b = match self {
            Chip::Ax { .. } => ax88179::sendekopf(frame.len(), packet.into()).to_vec(),
            Chip::Rtl => rtl8153::sendekopf(frame.len()).to_vec(),
        };
        b.extend_from_slice(frame);
        // the AX88179 header says itself that no empty packet follows (bit 15)
        let zlp = matches!(self, Chip::Rtl) && packet != 0 && b.len().is_multiple_of(packet.into());
        (b, zlp)
    }

    /// Whether a packet of the interrupt endpoint asks for the link to be read again (`up`: the
    /// link as last told).
    pub(super) fn link_changed(&self, b: &[u8], up: bool) -> bool {
        match self {
            // intdata1 bit 16: the PHY's link
            Chip::Ax { .. } => {
                b.len() >= 4 && (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) & 1 << 16 != 0) != up
            }
            Chip::Rtl => rtl8153::meldung_verbindung(b),
        }
    }
}

impl Usb<'_> {
    /// AX88179 or RTL8153 behind the vendor interface `v`, if the device's ids name one.
    pub(super) fn chip_start(
        &mut self,
        d: &mut UsbDevice,
        v: &Schnittstelle,
    ) -> io::Result<Option<String>> {
        let mut head = [0u8; 18];
        self.control(d, (0x80, 6, 0x0100, 0, 18))
            .filter(|n| *n >= 12)
            .ok_or_else(|| err("geraetebeschreibung fehlt"))?;
        self.c.a.read(d.buf, &mut head);
        let id = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
        let Some(b) = baustein(id(8), id(10)) else {
            return Ok(None);
        };
        let (chip, mac, name) = match b {
            Baustein::Ax88179 => {
                let usb3 = d.speed >= 4;
                (Chip::Ax { usb3 }, self.ax_start(d, usb3)?, "ax88179")
            }
            Baustein::Rtl8153 => (Chip::Rtl, self.rtl_start(d)?, "rtl8153"),
        };
        let net = Net::new(
            &mut self.c.a,
            (v.nummer, Wire::Chip(chip)),
            (v.ein, v.aus),
            d.speed,
            CHIP_RX,
        )?;
        let nic = self.net_open(d, net, (mac, (v.ein.1, v.aus.1)))?;
        // the link comes from the PHY: read at the next turn, then whenever the chip says so
        if let Some(net) = d.net.as_mut() {
            net.link.1 = true;
        }
        self.net_notify(d, v.meldung);
        let m = mac.map(|b| format!("{b:02x}")).join(":");
        Ok(Some(format!("netzadapter eth{nic} {m} ({name})")))
    }

    /// Reads `n` bytes of a vendor register: `(request, value, index)`.
    fn vendor_read(
        &mut self,
        d: &mut UsbDevice,
        (req, value, index): (u8, u16, u16),
        out: &mut [u8],
    ) -> bool {
        let got = self.control(d, (0xc0, req, value, index, out.len() as u16));
        got.is_some_and(|n| n >= out.len()) && self.c.a.read(d.buf, out)
    }

    fn vendor_write(
        &mut self,
        d: &mut UsbDevice,
        (req, value, index): (u8, u16, u16),
        data: &[u8],
    ) -> bool {
        self.c.a.write(d.buf, data);
        self.control(d, (0x40, req, value, index, data.len() as u16))
            .is_some()
    }

    /// AX88179: its address from `NODE_ID`, then the setup sequence.
    fn ax_start(&mut self, d: &mut UsbDevice, usb3: bool) -> io::Result<[u8; 6]> {
        let mut mac = [0u8; 6];
        if !self.vendor_read(d, (ax88179::ACCESS_MAC, 0x10, 6), &mut mac)
            || mac == [0; 6]
            || mac[0] & 1 != 0
        {
            return Err(err("ax88179: keine gueltige adresse"));
        }
        for a in ax88179::einrichten(mac, usb3) {
            if !self.vendor_write(d, (a.anfrage, a.wert, a.index), &a.daten) {
                return Err(err(&format!(
                    "ax88179: register {:#04x} nicht gesetzt",
                    a.wert
                )));
            }
            if a.warten_ms > 0 {
                std::thread::sleep(std::time::Duration::from_millis(a.warten_ms.into()));
            }
        }
        Ok(mac)
    }

    /// RTL8153: its address from `PLA_IDR`, then receive filter and receive/send on.
    fn rtl_start(&mut self, d: &mut UsbDevice) -> io::Result<[u8; 6]> {
        let mut idr = [0u8; 8];
        let read = (rtl8153::ANFRAGE, rtl8153::PLA_IDR, rtl8153::PLA);
        let mac = self
            .vendor_read(d, read, &mut idr)
            .then(|| rtl8153::mac(&idr))
            .flatten();
        let mac = mac.ok_or_else(|| err("rtl8153: keine gueltige adresse"))?;
        for w in rtl8153::einrichten() {
            if !self.vendor_write(d, (rtl8153::ANFRAGE, w.adresse, w.index), &w.daten) {
                return Err(err(&format!(
                    "rtl8153: register {:#06x} nicht gesetzt",
                    w.adresse
                )));
            }
        }
        Ok(mac)
    }

    /// Reads the chip's PHY and tells the kernel the link; AX88179 gets its medium mode for it.
    pub(super) fn chip_link(&mut self, d: &mut UsbDevice) {
        let Some(Wire::Chip(chip)) = d.net.as_ref().map(|n| &n.wire) else {
            return;
        };
        let chip = *chip;
        let (up, mbit) = match chip {
            Chip::Ax { .. } => {
                let mut st = [0u8; 2];
                let read = (ax88179::ACCESS_PHY, ax88179::PHY_ID, ax88179::PHY_STATUS);
                if !self.vendor_read(d, read, &mut st) {
                    return;
                }
                let v = ax88179::verbindung(u16::from_le_bytes(st));
                if v.steht {
                    let mode = ax88179::betriebsart(&v).to_le_bytes();
                    self.vendor_write(d, (ax88179::ACCESS_MAC, ax88179::MEDIUM, 2), &mode);
                }
                (v.steht, v.mbit)
            }
            Chip::Rtl => {
                let mut w = [0u8; 4];
                let at = rtl8153::PLA_PHYSTATUS;
                if !self.vendor_read(d, (rtl8153::ANFRAGE, at & !3, rtl8153::PLA), &mut w) {
                    return;
                }
                let (up, mbit, _) = rtl8153::verbindung(w[(at & 3) as usize]);
                (up, mbit)
            }
        };
        if let Some(net) = d.net.as_mut() {
            net.link = (up, false);
            net.mbit = mbit;
            eprintln!(
                "usbtreiber: netzadapter: verbindung {}",
                if up { "da" } else { "weg" }
            );
            let _ = self.c.dev.net_link(up, if up { mbit } else { 0 });
        }
    }
}
