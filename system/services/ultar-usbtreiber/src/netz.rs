//! A USB network adapter (CDC-ECM) behind the controller: its two bulk endpoints carry Ethernet
//! frames between the adapter and the kernel's network stack over the frame bridge of the device
//! handle (`UPCI_NET_*`). The stack stays in the kernel; this process only moves frames. One
//! adapter per controller is served (the bridge knows one interface per handle).

use crate::arena::{Arena, Ring};
use crate::geraete::{Endpoint, Kind, Usb, UsbDevice};
use crate::xhci::Controller;
use std::collections::VecDeque;
use std::io;
use ultar_hal_pci::MAX_FRAME;
use ultar_usbtreiber::ecm::{self, Ecm, Notice, FRAME_MAX, FRAME_MIN, RX_LEN};
use ultar_usbtreiber::{interval, trb, Event};

/// Buffers queued for receiving and kept for sending (one page each).
const BUFFERS: usize = 8;
/// Failed transfers in a row after which the adapter is left alone.
const ERRORS_MAX: u32 = 8;
/// Frames fetched from the kernel in one turn of the loop.
const BATCH: usize = 32;

fn err(what: &str) -> io::Error {
    io::Error::other(what.to_owned())
}

pub(crate) struct Net {
    control: u8,
    in_dci: u32,
    out_dci: u32,
    rx_ring: Ring,
    tx_ring: Ring,
    /// Receive buffers at the controller: `(address of the block, page)`, oldest first.
    rx: VecDeque<(u64, usize)>,
    tx_busy: VecDeque<(u64, usize)>,
    tx_free: Vec<usize>,
    packet_out: u16,
    mbit: u32,
    errors: u32,
    /// Frames received and sent.
    pub(crate) frames: (u64, u64),
}

impl Net {
    fn new(a: &mut Arena, e: &Ecm, speed: u32) -> io::Result<Net> {
        let rx_ring = Ring::new(a)?;
        let tx_ring = Ring::new(a).inspect_err(|_| a.release(rx_ring.page))?;
        Ok(Net {
            control: e.control,
            in_dci: (e.bulk_in.0 as u32 & 0xf) * 2 + 1,
            out_dci: (e.bulk_out.0 as u32 & 0xf) * 2,
            rx_ring,
            tx_ring,
            rx: VecDeque::new(),
            tx_busy: VecDeque::new(),
            tx_free: Vec::new(),
            packet_out: e.bulk_out.1,
            mbit: ecm::port_mbit(speed),
            errors: 0,
            frames: (0, 0),
        })
    }

    pub(crate) fn has(&self, dci: u32) -> bool {
        dci == self.in_dci || dci == self.out_dci
    }

    /// Every page of the arena the adapter holds.
    pub(crate) fn pages(&self) -> Vec<usize> {
        let lists = self.rx.iter().chain(&self.tx_busy).map(|b| b.1);
        lists
            .chain(self.tx_free.iter().copied())
            .chain([self.rx_ring.page, self.tx_ring.page])
            .collect()
    }

    /// Queues every receive buffer (again).
    fn arm(&mut self, c: &Controller, slot: u32) {
        let bufs: Vec<usize> = self.rx.drain(..).map(|b| b.1).collect();
        for buf in bufs {
            let at = self.rx_ring.push(&c.a, trb::normal(c.a.addr(buf), RX_LEN));
            self.rx.push_back((at, buf));
        }
        c.doorbell(slot, self.in_dci);
    }

    /// A transfer of one of the two endpoints ended.
    pub(crate) fn done(&mut self, c: &mut Controller, slot: u32, e: &Event) {
        if !e.ok() {
            return self.failed(c, slot, e.ep());
        }
        self.errors = 0;
        if e.ep() == self.out_dci {
            let at = self.tx_busy.iter().position(|t| t.0 == e.param);
            if let Some((_, buf)) = at.and_then(|i| self.tx_busy.remove(i)) {
                self.tx_free.push(buf);
                self.frames.1 += 1;
            }
            return;
        }
        let at = self.rx.iter().position(|r| r.0 == e.param);
        let Some((_, buf)) = at.and_then(|i| self.rx.remove(i)) else {
            return;
        };
        let n = RX_LEN.saturating_sub(e.left()) as usize;
        let mut frame = [0u8; FRAME_MAX];
        // what the kernel refuses (queue full, no interface) is dropped, as a card would drop it
        if (FRAME_MIN..=FRAME_MAX).contains(&n)
            && c.a.read(buf, &mut frame[..n])
            && c.dev.net_deliver(&frame[..n], false).is_ok()
        {
            self.frames.0 += 1;
        }
        let at = self.rx_ring.push(&c.a, trb::normal(c.a.addr(buf), RX_LEN));
        self.rx.push_back((at, buf));
        c.doorbell(slot, self.in_dci);
    }

    /// The endpoint stopped on an error: reset it and start over with its buffers.
    fn failed(&mut self, c: &mut Controller, slot: u32, dci: u32) {
        self.errors += 1;
        if self.errors > ERRORS_MAX {
            if self.errors == ERRORS_MAX + 1 {
                eprintln!(
                    "usbtreiber: netzadapter slot {slot}: {ERRORS_MAX} fehler in folge, ruht"
                );
                let _ = c.dev.net_link(false, 0);
            }
            return;
        }
        if dci == self.out_dci {
            c.reset_endpoint(&|_, _| true, slot, dci, &self.tx_ring);
            self.tx_free.extend(self.tx_busy.drain(..).map(|t| t.1));
        } else {
            c.reset_endpoint(&|_, _| true, slot, dci, &self.rx_ring);
            self.arm(c, slot);
        }
    }

    /// Queues one frame for sending; `false` while every buffer is on its way.
    fn send(&mut self, c: &Controller, slot: u32, frame: &[u8]) -> bool {
        let Some(buf) = self.tx_free.pop() else {
            return false;
        };
        let n = ecm::sent_len(frame.len(), self.packet_out);
        c.a.write(buf, frame);
        if n > frame.len() {
            c.a.write(buf + frame.len(), &[0]);
        }
        let at = self
            .tx_ring
            .push(&c.a, trb::normal(c.a.addr(buf), n as u32));
        self.tx_busy.push_back((at, buf));
        c.doorbell(slot, self.out_dci);
        true
    }

    /// What the adapter said on its interrupt endpoint.
    pub(crate) fn notice(&mut self, c: &Controller, b: &[u8]) {
        match ecm::notice(self.control, b) {
            Some(Notice::Link(up)) => {
                eprintln!(
                    "usbtreiber: netzadapter: verbindung {}",
                    if up { "da" } else { "weg" }
                );
                let _ = c.dev.net_link(up, self.mbit);
            }
            Some(Notice::Speed(mbit)) => self.mbit = mbit,
            None => {}
        }
    }
}

impl Usb<'_> {
    /// Starts the network function of the configuration `cd`, if it has one: what to say in the log.
    pub(crate) fn net_start(&mut self, d: &mut UsbDevice, cd: &[u8]) -> io::Result<Option<String>> {
        let Some(e) = ecm::find(cd) else {
            return Ok(None);
        };
        if self.devs.iter().any(|o| o.net.is_some()) {
            return Ok(Some("netzadapter (ein zweiter wird nicht bedient)".into()));
        }
        let mac = self
            .net_mac(d, e.mac_string)
            .ok_or_else(|| err("netzadapter ohne gueltige adresse"))?;
        self.control(d, (0x01, 11, e.alt as u16, e.data as u16, 0))
            .ok_or_else(|| err("datenschnittstelle waehlen fehlgeschlagen"))?;
        // from here on the device holds the pages: a failure gives them back with the device
        let net = d.net.insert(Net::new(&mut self.c.a, &e, d.speed)?);
        for _ in 0..BUFFERS {
            net.rx.push_back((0, self.c.a.page()?));
            net.tx_free.push(self.c.a.page()?);
        }
        let ends = [
            (net.in_dci, net.rx_ring.page, e.bulk_in.1, 6),
            (net.out_dci, net.tx_ring.page, e.bulk_out.1, 2),
        ];
        for (dci, ring, packet, kind) in ends {
            self.endpoint_context(d, (dci, ring, 0, packet as u32, kind), None);
            self.command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24)
                .ok_or_else(|| err("endpunkt einrichten fehlgeschlagen"))?;
        }
        // optional for the adapter: without it the filter it starts with stays
        self.control(d, (0x21, 0x43, ecm::FILTER, e.control as u16, 0));
        let nic = self.c.dev.net_attach(mac);
        let nic = nic.map_err(|e| err(&format!("schnittstelle anmelden: {e}")))?;
        if let Some(net) = d.net.as_mut() {
            net.arm(&self.c, d.slot);
            let _ = self.c.dev.net_link(true, net.mbit);
        }
        self.net_notify(d, &e);
        let m = mac.map(|b| format!("{b:02x}")).join(":");
        Ok(Some(format!("netzadapter eth{nic} {m}")))
    }

    /// The adapter's address from its string descriptor.
    fn net_mac(&mut self, d: &mut UsbDevice, index: u8) -> Option<[u8; 6]> {
        let n = self.control(d, (0x80, 6, 0x0300 | index as u16, 0x0409, 64))?;
        let mut s = [0u8; 64];
        self.c.a.read(d.buf, &mut s);
        ecm::mac(&s[..n.min(64)])
    }

    /// Adds the interrupt endpoint that says when the link comes and goes; without it the link
    /// counts as there.
    fn net_notify(&mut self, d: &mut UsbDevice, e: &Ecm) {
        let Some((addr, packet, b_interval)) = e.notify else {
            return;
        };
        let dci = (addr as u32 & 0xf) * 2 + 1;
        let Ok(ring) = Ring::new(&mut self.c.a) else {
            return;
        };
        let Ok(buf) = self.c.a.page() else {
            return self.c.a.release(ring.page);
        };
        let spec = (
            dci,
            ring.page,
            interval(d.speed, b_interval),
            packet as u32,
            7,
        );
        self.endpoint_context(d, spec, None);
        let done = self.command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24);
        if done.is_none() {
            self.c.a.release(ring.page);
            return self.c.a.release(buf);
        }
        let ep = Endpoint {
            dci,
            ring,
            buf,
            len: (packet as u32).min(16),
            kind: Kind::Notify,
            last: [0; 8],
            errors: 0,
        };
        self.add_endpoint(d, ep);
    }

    /// Hands the adapter the frames the kernel's stack wants sent, as far as buffers are free.
    pub fn net_send(&mut self) {
        let Some(d) = self.devs.iter_mut().find(|d| d.net.is_some()) else {
            return;
        };
        let (slot, Some(net)) = (d.slot, d.net.as_mut()) else {
            return;
        };
        let mut frame = [0u8; MAX_FRAME];
        for _ in 0..BATCH {
            if net.tx_free.is_empty() || net.errors > ERRORS_MAX {
                break;
            }
            match self.c.dev.net_fetch(&mut frame) {
                Ok(Some(n)) if (FRAME_MIN..=FRAME_MAX).contains(&n) => {
                    net.send(&self.c, slot, &frame[..n]);
                }
                Ok(Some(_)) => {}
                _ => break,
            }
        }
    }

    /// Frames received and sent by the adapter, if one is there.
    pub fn net_frames(&self) -> (u64, u64) {
        let net = self.devs.iter().find_map(|d| d.net.as_ref());
        net.map_or((0, 0), |n| n.frames)
    }
}
