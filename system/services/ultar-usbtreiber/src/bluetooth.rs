//! A USB Bluetooth controller behind the controller. Its node stays in the kernel
//! (`/dev/ultar/hciN`) behind the Bluetooth bridge of the device handle (`UPCI_HCI_*`): the kernel
//! keeps the right, the single opener and the ban on vendor commands; this process only moves the
//! HCI packets (`ultar_usbtreiber::hci` puts them together). One controller per host controller is
//! served (the bridge has one place).
//!
//! * Events: [`EV_TDS`] transfers of one packet each on the interrupt endpoint.
//! * ACL data in: [`ACL_TDS`] transfers of 1 KiB on bulk IN.
//! * Commands: one class request on endpoint 0 each, sent when the kernel passes it on.
//! * ACL data out: [`TX_BUFFERS`] buffers on bulk OUT; while all are on their way the kernel keeps
//!   the records (the program's write gets `EAGAIN` once that queue is full too).
//!
//! The endpoints run while the controller is there, also while no program holds the node (the
//! kernel drops what nobody reads): a controller that has to wait for the host loses events.

use crate::arena::{Ring, PAGE};
use crate::geraete::{Usb, UsbDevice};
use crate::xhci::Controller;
use std::collections::VecDeque;
use std::io;
use ultar_usbtreiber::hci::{self, Layout, Out, Stream};
use ultar_usbtreiber::{interfaces, interval, trb, Event};

/// Event transfers queued (each takes one packet of the interrupt endpoint).
const EV_TDS: usize = 16;
/// ACL transfers queued and their size.
const ACL_TDS: usize = 4;
const ACL_TD: usize = 1024;
/// Buffers for outgoing ACL data (one page each).
const TX_BUFFERS: usize = 4;
/// Failed transfers in a row after which an endpoint rests.
const ERRORS_MAX: u32 = 8;
/// Records taken from the kernel in one turn of the loop.
const BATCH: usize = 16;

/// An IN endpoint read through several queued transfers, each into its own part of one page.
struct Inbound {
    dci: u32,
    ring: Ring,
    page: usize,
    td: usize,
    tds: usize,
    inflight: VecDeque<(u64, usize)>,
    stream: Stream,
    errors: u32,
}

impl Inbound {
    fn arm(&mut self, c: &Controller, i: usize) {
        let at = c.a.addr(self.page + i * self.td);
        let t = self.ring.push(&c.a, trb::normal(at, self.td as u32));
        self.inflight.push_back((t, i));
    }

    fn arm_all(&mut self, c: &Controller, slot: u32) {
        self.inflight.clear();
        for i in 0..self.tds {
            self.arm(c, i);
        }
        c.doorbell(slot, self.dci);
    }
}

pub(crate) struct Bluetooth {
    events: Inbound,
    acl: Inbound,
    out_dci: u32,
    tx_ring: Ring,
    tx_busy: VecDeque<(u64, usize)>,
    tx_free: Vec<usize>,
    /// Records passed up and down, records the kernel did not take.
    moved: (u64, u64),
    refused: u64,
}

impl Bluetooth {
    pub(crate) fn has(&self, dci: u32) -> bool {
        dci == self.events.dci || dci == self.acl.dci || dci == self.out_dci
    }

    pub(crate) fn pages(&self) -> Vec<usize> {
        let ins = [&self.events, &self.acl].map(|i| [i.ring.page, i.page]);
        ins.into_iter()
            .flatten()
            .chain([self.tx_ring.page])
            .chain(self.tx_busy.iter().map(|t| t.1))
            .chain(self.tx_free.iter().copied())
            .collect()
    }

    /// A transfer of one of its endpoints ended.
    pub(crate) fn done(&mut self, c: &mut Controller, slot: u32, e: &Event) {
        if e.ep() == self.out_dci {
            if !e.ok() {
                c.reset_endpoint(&|_, _| true, slot, self.out_dci, &self.tx_ring);
                self.tx_free.extend(self.tx_busy.drain(..).map(|t| t.1));
                return;
            }
            let at = self.tx_busy.iter().position(|t| t.0 == e.param);
            if let Some((_, buf)) = at.and_then(|i| self.tx_busy.remove(i)) {
                self.tx_free.push(buf);
            }
            return;
        }
        let acl = e.ep() == self.acl.dci;
        let ep = if acl { &mut self.acl } else { &mut self.events };
        if !e.ok() {
            ep.errors += 1;
            if ep.errors <= ERRORS_MAX {
                c.reset_endpoint(&|_, _| true, slot, ep.dci, &ep.ring);
                ep.stream.reset();
                ep.arm_all(c, slot);
            } else if ep.errors == ERRORS_MAX + 1 {
                ultar_hal_pci::meldung!(
                    "usbtreiber: bluetooth endpunkt {}: {ERRORS_MAX} fehler in folge, ruht",
                    ep.dci
                );
            }
            return;
        }
        ep.errors = 0;
        let Some(k) = ep.inflight.iter().position(|t| t.0 == e.param) else {
            return;
        };
        let Some((_, i)) = ep.inflight.remove(k) else {
            return;
        };
        let n = ep.td.saturating_sub(e.left() as usize);
        let mut data = vec![0u8; n];
        let records = if c.a.read(ep.page + i * ep.td, &mut data) {
            ep.stream.put(acl, &data)
        } else {
            Vec::new()
        };
        ep.arm(c, i);
        c.doorbell(slot, ep.dci);
        for r in records {
            match c.dev.hci_deliver(&r) {
                Ok(()) => self.moved.0 += 1,
                Err(_) => self.refused += 1,
            }
        }
    }
}

impl Usb<'_> {
    /// Starts the Bluetooth controller of the configuration `cd`, if it has one: what to say in
    /// the log.
    pub(crate) fn bt_start(&mut self, d: &mut UsbDevice, cd: &[u8]) -> io::Result<Option<String>> {
        let Some(l) = hci::layout(&interfaces(cd)) else {
            return Ok(None);
        };
        if self.devs.iter().any(|o| o.bt.is_some()) {
            return Ok(Some("bluetooth (ein zweiter wird nicht bedient)".into()));
        }
        let bt = d.bt.insert(self.bt_new(&l)?);
        let ends = [
            (
                bt.events.dci,
                bt.events.ring.page,
                interval(d.speed, l.events.2),
                l.events.1,
                7,
            ),
            (bt.acl.dci, bt.acl.ring.page, 0, l.acl_in.1, 6),
            (bt.out_dci, bt.tx_ring.page, 0, l.acl_out.1, 2),
        ];
        for (dci, ring, iv, packet, kind) in ends {
            self.endpoint_context(d, (dci, ring, iv, packet as u32, kind), None);
            self.command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24)
                .ok_or_else(|| io::Error::other("bluetooth: endpunkt einrichten fehlgeschlagen"))?;
        }
        let node = self.c.dev.hci_attach();
        let node = node.map_err(|e| io::Error::other(format!("bluetooth anmelden: {e}")))?;
        if let Some(bt) = d.bt.as_mut() {
            bt.events.arm_all(&self.c, d.slot);
            bt.acl.arm_all(&self.c, d.slot);
        }
        Ok(Some(format!(
            "bluetooth hci{node} (ereignisse {} byte, acl {} byte)",
            l.events.1, l.acl_in.1
        )))
    }

    /// The controller's rings and pages; what is taken is given back with the device on failure.
    fn bt_new(&mut self, l: &Layout) -> io::Result<Bluetooth> {
        let a = &mut self.c.a;
        let ev_td = usize::from(l.events.1);
        let mut inbound = |ep: u8, td: usize, tds: usize| -> io::Result<Inbound> {
            Ok(Inbound {
                dci: (u32::from(ep) & 0xf) * 2 + 1,
                ring: Ring::new(a)?,
                page: a.page()?,
                td,
                tds,
                inflight: VecDeque::new(),
                stream: Stream::default(),
                errors: 0,
            })
        };
        let events = inbound(l.events.0, ev_td, EV_TDS.min(PAGE / ev_td))?;
        let acl = inbound(l.acl_in.0, ACL_TD, ACL_TDS)?;
        let mut bt = Bluetooth {
            events,
            acl,
            out_dci: (u32::from(l.acl_out.0) & 0xf) * 2,
            tx_ring: Ring::new(&mut self.c.a)?,
            tx_busy: VecDeque::new(),
            tx_free: Vec::new(),
            moved: (0, 0),
            refused: 0,
        };
        for _ in 0..TX_BUFFERS {
            bt.tx_free.push(self.c.a.page()?);
        }
        Ok(bt)
    }

    /// Passes the commands and ACL data the program wrote on to the controller.
    pub fn bluetooth(&mut self) {
        let Some(i) = self.devs.iter().position(|d| d.bt.is_some()) else {
            return;
        };
        let mut d = self.devs.swap_remove(i);
        for _ in 0..BATCH {
            if d.bt.as_ref().is_none_or(|b| b.tx_free.is_empty()) {
                break;
            }
            let Ok(Some(rec)) = self.c.dev.hci_fetch() else {
                break;
            };
            self.bt_send(&mut d, &rec);
        }
        self.devs.push(d);
    }

    fn bt_send(&mut self, d: &mut UsbDevice, rec: &[u8]) {
        match hci::out(rec) {
            Some(Out::Command(p)) => {
                self.c.a.write(d.buf, p);
                if self.control(d, (0x20, 0, 0, 0, p.len() as u16)).is_none() {
                    ultar_hal_pci::meldung!(
                        "usbtreiber: bluetooth: befehl {:02x}{:02x} nicht angenommen",
                        p[1],
                        p[0]
                    );
                }
            }
            Some(Out::Acl(p)) => {
                let (slot, c) = (d.slot, &self.c);
                let Some(bt) = d.bt.as_mut() else { return };
                let Some(buf) = bt.tx_free.pop() else { return };
                c.a.write(buf, p);
                let at = bt
                    .tx_ring
                    .push(&c.a, trb::normal(c.a.addr(buf), p.len() as u32));
                bt.tx_busy.push_back((at, buf));
                c.doorbell(slot, bt.out_dci);
            }
            None => return,
        }
        if let Some(bt) = d.bt.as_mut() {
            bt.moved.1 += 1;
        }
    }

    /// The controller went: its node goes; what it passed each way, for the log.
    pub(crate) fn bt_gone(&self, d: &UsbDevice) {
        if let Some(bt) = d.bt.as_ref() {
            let _ = self.c.dev.hci_detach();
            ultar_hal_pci::meldung!(
                "usbtreiber: bluetooth weg: {} hoch, {} runter, {} abgelehnt, {} zerbrochen",
                bt.moved.0,
                bt.moved.1,
                bt.refused,
                bt.events.stream.broken + bt.acl.stream.broken
            );
        }
    }
}
