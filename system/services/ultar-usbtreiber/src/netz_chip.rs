//! Network chips with their own protocol: ASIX AX88179 and Realtek RTL8153. Bound when a
//! configuration has no CDC or RNDIS function but a vendor interface (class 0xff) and the
//! device's ids name one of the chips. Setup, link and frames are `ultar_usbnetz::start`, the same
//! code the kernel's driver uses; here is only the way to endpoint 0 and the binding. The link is
//! read from the PHY after the start and whenever the chip says on its interrupt endpoint that it
//! changed, never assumed.

use super::{err, Net, Wire};
use crate::arena::PAGE;
use crate::geraete::{Usb, UsbDevice};
use std::io;
use ultar_usbnetz::hersteller::{baustein, Baustein, Schnittstelle};
use ultar_usbnetz::start::{self, Anfrage, Weg};

/// Endpoint 0 of a device for `ultar_usbnetz::start`.
struct Ep0<'a, 'b> {
    usb: &'a mut Usb<'b>,
    d: &'a mut UsbDevice,
}

impl Weg for Ep0<'_, '_> {
    fn senden(&mut self, (rt, req, value, index): Anfrage, data: &[u8]) -> bool {
        let data = &data[..data.len().min(PAGE)];
        self.usb.c.a.write(self.d.buf, data);
        let request = (rt, req, value, index, data.len() as u16);
        self.usb.control(self.d, request).is_some()
    }

    fn lesen(&mut self, (rt, req, value, index): Anfrage, out: &mut [u8]) -> bool {
        let request = (rt, req, value, index, out.len().min(PAGE) as u16);
        let got = self.usb.control(self.d, request);
        got.is_some_and(|n| n >= out.len()) && self.usb.c.a.read(self.d.buf, out)
    }

    fn warten(&mut self, ms: u32) {
        std::thread::sleep(std::time::Duration::from_millis(ms.into()));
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
        let Some(chip) = baustein(id(8), id(10)) else {
            return Ok(None);
        };
        let usb3 = d.speed >= 4;
        let mac = start::starten(chip, &mut Ep0 { usb: self, d }, usb3).map_err(err)?;
        let ends = (v.ein, v.aus);
        let rx = start::EMPFANG_MAX as u32;
        let net = Net::new(
            &mut self.c.a,
            (v.nummer, Wire::Chip(chip)),
            ends,
            d.speed,
            rx,
        )?;
        let nic = self.net_open(d, net, (mac, (v.ein.1, v.aus.1)))?;
        if let Some(net) = d.net.as_mut() {
            net.link.1 = true;
        }
        self.net_notify(d, v.meldung);
        let m = mac.map(|b| format!("{b:02x}")).join(":");
        let name = match chip {
            Baustein::Ax88179 => "ax88179",
            Baustein::Rtl8153 => "rtl8153",
        };
        Ok(Some(format!("netzadapter eth{nic} {m} ({name})")))
    }

    /// Reads the chip's PHY and tells the kernel the link.
    pub(super) fn chip_link(&mut self, d: &mut UsbDevice) {
        let Some(Wire::Chip(chip)) = d.net.as_ref().map(|n| &n.wire) else {
            return;
        };
        let chip = *chip;
        let now = start::zustand(chip, &mut Ep0 { usb: self, d });
        let Some(net) = d.net.as_mut() else { return };
        net.link.1 = false;
        let Some((up, mbit)) = now else { return };
        if net.link.0 != up {
            ultar_hal_pci::meldung!(
                "usbtreiber: netzadapter: verbindung {}",
                if up { "da" } else { "weg" }
            );
        }
        net.link.0 = up;
        net.mbit = mbit;
        let _ = self.c.dev.net_link(up, if up { mbit } else { 0 });
    }
}
