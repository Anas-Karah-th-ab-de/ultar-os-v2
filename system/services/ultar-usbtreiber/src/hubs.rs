//! Hubs behind the controller: a hub's ports get power, what is plugged in is reset and attached,
//! and the hub's status endpoint says when a port changed. The rules (places, descriptor, port
//! words) are in the library's `hub` module; the tree is at most `MAX_DEPTH` hubs deep.

use crate::arena::Ring;
use crate::geraete::{Endpoint, Kind, Usb, UsbDevice};
use std::io;
use std::time::Duration;
use ultar_usbtreiber::hub::{self, HubInfo, Place};
use ultar_usbtreiber::{interval, Interface};

/// Looks at hubs in one call of [`Usb::hubs`] before the events get their turn again.
const LOOKS_MAX: usize = 32;

/// What is needed of a hub while its ports are worked on (the device list changes meanwhile).
#[derive(Clone, Copy)]
struct View {
    slot: u32,
    place: Place,
    speed: u32,
    ports: u32,
}

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

impl Usb<'_> {
    /// If the device is a hub that can be served: tells the controller, powers its ports and
    /// listens on its status endpoint. Returns the number of ports.
    pub(crate) fn hub_start(
        &mut self,
        d: &mut UsbDevice,
        ifs: &[Interface],
    ) -> io::Result<Option<u32>> {
        let Some((addr, packet, b_interval)) = hub::interface(ifs) else {
            return Ok(None);
        };
        if d.place.depth >= hub::MAX_DEPTH {
            ultar_hal_pci::meldung!(
                "usbtreiber: anschluss {}: hub zu tief geschachtelt",
                d.place.name()
            );
            return Ok(None);
        }
        let info = self.hub_info(d)?;
        let dci = (addr as u32 & 0xf) * 2 + 1;
        let (ring, buf) = (Ring::new(&mut self.c.a)?, self.c.a.page()?);
        let mp = packet as u32;
        self.endpoint_context(
            d,
            (dci, ring.page, interval(d.speed, b_interval), mp, 7),
            Some(info),
        );
        let input = self.c.a.addr(d.inp);
        if self
            .command(input, ultar_usbtreiber::trb::CONFIG_EP << 10 | d.slot << 24)
            .is_none()
        {
            self.c.a.release(ring.page);
            self.c.a.release(buf);
            return Err(io::Error::other("hub einrichten fehlgeschlagen"));
        }
        if d.speed >= 4 {
            self.control(
                d,
                (hub::TO_HUB, hub::SET_HUB_DEPTH, d.place.depth as u16, 0, 0),
            );
        }
        for p in 1..=info.ports {
            self.control(
                d,
                (hub::TO_PORT, hub::SET_FEATURE, hub::PORT_POWER, p as u16, 0),
            );
        }
        sleep(info.power_ms.max(20) + 100);
        let ep = Endpoint {
            dci,
            ring,
            buf,
            len: mp.min(8),
            kind: Kind::Hub,
            last: [0; 8],
            errors: 0,
        };
        self.add_endpoint(d, ep);
        d.hub = Some(info);
        Ok(Some(info.ports))
    }

    /// Asks the hub for its descriptor.
    fn hub_info(&mut self, d: &mut UsbDevice) -> io::Result<HubInfo> {
        let ss = d.speed >= 4;
        let kind = if ss { 0x2a00 } else { 0x2900 };
        let mut raw = [0u8; 12];
        let got = self.control(d, (hub::FROM_HUB, hub::GET_DESCRIPTOR, kind, 0, 12));
        let n = got.unwrap_or(0).min(raw.len());
        self.c.a.read(d.buf, &mut raw[..n]);
        hub::descriptor(&raw[..n], ss).ok_or_else(|| io::Error::other("hub-beschreibung fehlt"))
    }

    fn hub_view(&self, slot: u32) -> Option<View> {
        let d = self.devs.iter().find(|d| d.slot == slot)?;
        let HubInfo { ports, .. } = d.hub?;
        Some(View {
            slot,
            place: d.place,
            speed: d.speed,
            ports,
        })
    }

    /// A class request to the hub in `slot`; the bytes it answered.
    fn hub_request(&mut self, slot: u32, req: (u8, u8, u16, u16, u16)) -> Option<usize> {
        let i = self.devs.iter().position(|d| d.slot == slot)?;
        let known: Vec<(u32, u32)> = self
            .devs
            .iter()
            .flat_map(|d| d.eps.iter().map(|e| (d.slot, e.dci)))
            .collect();
        let d = &mut self.devs[i];
        self.c.control(
            &|s, e| known.contains(&(s, e)),
            slot,
            &mut d.ep0,
            req,
            d.buf,
        )
    }

    /// Status and change words of port `p`.
    fn hub_port(&mut self, slot: u32, p: u32) -> Option<(u32, u32)> {
        let n = self.hub_request(slot, (hub::FROM_PORT, hub::GET_STATUS, 0, p as u16, 4))?;
        let buf = self.devs.iter().find(|d| d.slot == slot)?.buf;
        let mut b = [0u8; 4];
        (n >= 4 && self.c.a.read(buf, &mut b)).then(|| hub::port_status(b))
    }

    fn hub_acknowledge(&mut self, h: View, p: u32) {
        let change = self.hub_port(h.slot, p).map_or(0, |x| x.1);
        for feature in hub::acknowledge(change, h.speed >= 4) {
            self.hub_request(
                h.slot,
                (hub::TO_PORT, hub::CLEAR_FEATURE, feature, p as u16, 0),
            );
        }
    }

    /// Resets the device at port `p` and attaches it.
    fn hub_bring_up(&mut self, h: View, p: u32, mut place: Place) {
        self.hub_request(
            h.slot,
            (hub::TO_PORT, hub::SET_FEATURE, hub::PORT_RESET, p as u16, 0),
        );
        let mut enabled = false;
        for _ in 0..50 {
            sleep(10);
            let Some((s, c)) = self.hub_port(h.slot, p) else {
                continue;
            };
            if s & hub::IN_RESET == 0 && (c & hub::IN_RESET != 0 || s & hub::ENABLED != 0) {
                enabled = s & hub::ENABLED != 0;
                break;
            }
        }
        self.hub_acknowledge(h, p);
        let status = self.hub_port(h.slot, p).map_or(0, |x| x.0);
        if !enabled || status & hub::CONNECTED == 0 {
            return ultar_hal_pci::meldung!(
                "usbtreiber: anschluss {}: ruecksetzen am hub fehlgeschlagen",
                place.name()
            );
        }
        let speed = hub::port_speed(status, h.speed >= 4);
        // a low- or full-speed device behind a high-speed hub talks through that hub's translator
        if speed <= 2 && h.speed == 3 {
            (place.tt_slot, place.tt_port) = (h.slot, p);
        }
        sleep(10);
        self.attach(place, speed);
    }

    /// The hubs that asked for a look: a port whose device came or left gets what is there now.
    pub fn hubs(&mut self) {
        for _ in 0..LOOKS_MAX {
            let Some(slot) = self.hub_todo.pop() else {
                return;
            };
            let Some(h) = self.hub_view(slot) else {
                continue;
            };
            for p in 1..=h.ports {
                let (Some((s, c)), Some(place)) = (self.hub_port(slot, p), h.place.child(p)) else {
                    continue;
                };
                let has = self.devs.iter().any(|d| d.place.same_spot(&place));
                let connected = s & hub::CONNECTED != 0;
                if c & hub::C_CONNECTION == 0 && has == connected {
                    continue;
                }
                self.hub_acknowledge(h, p);
                if has {
                    self.detach_under(&place);
                }
                if connected {
                    sleep(100);
                    if self
                        .hub_port(slot, p)
                        .is_some_and(|(s, _)| s & hub::CONNECTED != 0)
                    {
                        self.hub_bring_up(h, p, place);
                    }
                }
            }
        }
    }
}
