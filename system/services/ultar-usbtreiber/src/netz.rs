//! A USB network adapter (CDC-ECM, CDC-NCM, RNDIS, or an ASIX AX88179 / Realtek RTL8153 with
//! their own protocol, `netz_chip.rs`) behind the controller: its two bulk endpoints carry
//! Ethernet frames between the adapter and the kernel's network stack over the frame bridge of
//! the device handle (`UPCI_NET_*`). The stack stays in the kernel; this process only moves
//! frames. One adapter per controller is served (the bridge knows one interface per handle).

use crate::arena::{Arena, Ring, PAGE};
use crate::geraete::{known, Endpoint, Kind, Usb, UsbDevice};
use crate::xhci::Controller;
use std::collections::VecDeque;
use std::io;
use ultar_hal_pci::MAX_FRAME;
use ultar_usbnetz::buendler::{self, Buendler};
use ultar_usbnetz::hersteller::Baustein;
use ultar_usbnetz::start;
use ultar_usbtreiber::ecm::{self, Function, Notice, FRAME_MAX, FRAME_MIN, RX_LEN};
use ultar_usbtreiber::{interval, rndis, trb, Event};

#[path = "netz_chip.rs"]
mod chip;

/// Buffers queued for receiving and kept for sending (one page each).
const BUFFERS: usize = 8;
/// Failed transfers in a row after which the adapter is left alone.
const ERRORS_MAX: u32 = 8;
/// Frames fetched from the kernel in one turn of the loop.
const BATCH: usize = 32;
/// Frames taken from one RNDIS transfer.
const PACKETS_MAX: usize = 8;
/// Times the answer to an RNDIS request is asked for (10 ms apart).
const ANSWER_TRIES: usize = 20;

pub(crate) fn err(what: &str) -> io::Error {
    io::Error::other(what.to_owned())
}

/// The blocks of a CDC-NCM adapter: sequence number of the next one sent (one frame per block),
/// received ones dropped because their header or table was broken; with the device's out
/// parameters the frames sent are gathered, several to a block.
#[derive(Default)]
pub(crate) struct NcmBlocks {
    seq: u16,
    pub(crate) bad: u64,
    gather: Option<Buendler>,
}

/// How frames travel over the bulk endpoints.
pub(crate) enum Wire {
    /// CDC-ECM: one frame per transfer.
    Ecm,
    /// RNDIS: a message header before each frame.
    Rndis,
    /// CDC-NCM: frames in transfer blocks (NTB16 sent, NTB16/NTB32 read).
    Ncm(Box<NcmBlocks>),
    /// A chip with its own protocol.
    Chip(Baustein),
}

pub(crate) struct Net {
    control: u8,
    wire: Wire,
    in_dci: u32,
    out_dci: u32,
    rx_ring: Ring,
    tx_ring: Ring,
    /// Receive buffers at the controller: `(address of the block, page)`, oldest first.
    rx: VecDeque<(u64, usize)>,
    tx_busy: VecDeque<(u64, usize)>,
    tx_free: Vec<usize>,
    packet_out: u16,
    /// Length of one receive buffer (whole pages).
    rx_len: u32,
    mbit: u32,
    /// The link as last told to the kernel; a chip's link to be read again (`net_send`).
    link: (bool, bool),
    errors: u32,
    /// Frames received and sent.
    pub(crate) frames: (u64, u64),
}

impl Net {
    /// An adapter on interface `control` with bulk endpoints `ends` (address, packet size);
    /// `rx_len`: bytes of one receive buffer, a multiple of a page.
    fn new(
        a: &mut Arena,
        (control, wire): (u8, Wire),
        ends: (ecm::End, ecm::End),
        speed: u32,
        rx_len: u32,
    ) -> io::Result<Net> {
        let rx_ring = Ring::new(a)?;
        let tx_ring = Ring::new(a).inspect_err(|_| a.release(rx_ring.page))?;
        Ok(Net {
            control,
            wire,
            in_dci: (ends.0 .0 as u32 & 0xf) * 2 + 1,
            out_dci: (ends.1 .0 as u32 & 0xf) * 2,
            rx_ring,
            tx_ring,
            rx: VecDeque::new(),
            tx_busy: VecDeque::new(),
            tx_free: Vec::new(),
            packet_out: ends.1 .1,
            rx_len,
            mbit: ecm::port_mbit(speed),
            link: (false, false),
            errors: 0,
            frames: (0, 0),
        })
    }

    fn rx_pages(&self) -> usize {
        (self.rx_len as usize).div_ceil(PAGE)
    }

    pub(crate) fn has(&self, dci: u32) -> bool {
        dci == self.in_dci || dci == self.out_dci
    }

    /// Every page of the arena the adapter holds.
    pub(crate) fn pages(&self) -> Vec<usize> {
        let n = self.rx_pages();
        let rx = self
            .rx
            .iter()
            .flat_map(|b| (0..n).map(move |p| b.1 + p * PAGE));
        let tx = self.tx_busy.iter().map(|b| b.1);
        rx.chain(tx)
            .chain(self.tx_free.iter().copied())
            .chain([self.rx_ring.page, self.tx_ring.page])
            .collect()
    }

    /// Queues every receive buffer (again).
    fn arm(&mut self, c: &Controller, slot: u32) {
        let bufs: Vec<usize> = self.rx.drain(..).map(|b| b.1).collect();
        for buf in bufs {
            let at = self
                .rx_ring
                .push(&c.a, trb::normal(c.a.addr(buf), self.rx_len));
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
        let n = self.rx_len.saturating_sub(e.left()) as usize;
        let mut raw = vec![0u8; n];
        if c.a.read(buf, &mut raw) {
            self.received(c, &raw);
        }
        let at = self
            .rx_ring
            .push(&c.a, trb::normal(c.a.addr(buf), self.rx_len));
        self.rx.push_back((at, buf));
        c.doorbell(slot, self.in_dci);
    }

    /// Hands the kernel the frames of one transfer. What the kernel refuses (queue full, no
    /// interface) is dropped, as a card would drop it.
    fn received(&mut self, c: &Controller, mut raw: &[u8]) {
        let frames = match &mut self.wire {
            Wire::Ncm(ncm) => match ultar_usbnetz::ntb32::rahmen_alle(raw) {
                Ok(f) => f,
                Err(_) => {
                    ncm.bad += 1;
                    return;
                }
            },
            Wire::Chip(chip) => start::rahmen(*chip, raw),
            Wire::Ecm if (FRAME_MIN..=FRAME_MAX).contains(&raw.len()) => vec![(0, raw.len())],
            Wire::Ecm => vec![],
            Wire::Rndis => {
                for _ in 0..PACKETS_MAX {
                    let Some((frame, total)) = rndis::frame(raw) else {
                        return;
                    };
                    if c.dev.net_deliver(frame, false).is_ok() {
                        self.frames.0 += 1;
                    }
                    raw = raw.get(total..).unwrap_or(&[]);
                }
                return;
            }
        };
        for (at, len) in frames {
            if c.dev.net_deliver(&raw[at..at + len], false).is_ok() {
                self.frames.0 += 1;
            }
        }
    }

    /// The endpoint stopped on an error: reset it and start over with its buffers.
    fn failed(&mut self, c: &mut Controller, slot: u32, dci: u32) {
        self.errors += 1;
        if self.errors > ERRORS_MAX {
            if self.errors == ERRORS_MAX + 1 {
                ultar_hal_pci::meldung!(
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

    /// Queues one frame for sending; `false` while every buffer is on its way. CDC-NCM with
    /// gathering keeps the frame until its block is full or [`Net::flush`] comes.
    fn send(&mut self, c: &Controller, slot: u32, frame: &[u8]) -> bool {
        if self.tx_free.is_empty() {
            return false;
        }
        let packet = self.packet_out;
        let (bytes, zlp) = match &mut self.wire {
            Wire::Ncm(ncm) => match ncm.gather.as_mut() {
                Some(g) => match g.dazu(frame) {
                    Ok(Some(block)) => {
                        let z = buendler::nullpaket(block.len(), packet.into(), PAGE);
                        (block, z)
                    }
                    // gathered (or not an Ethernet length: dropped)
                    _ => return true,
                },
                None => {
                    let mut block = vec![0u8; RX_LEN as usize];
                    ncm.seq = ncm.seq.wrapping_add(1);
                    let Some(n) = ultar_usbnetz::ncm::buendel(ncm.seq, frame, &mut block) else {
                        return true;
                    };
                    block.truncate(n);
                    let z = ecm::sent_len(n, packet) != n;
                    (block, z)
                }
            },
            Wire::Rndis => {
                let mut b = rndis::header(frame.len()).to_vec();
                b.extend_from_slice(frame);
                let z = ecm::sent_len(b.len(), packet) != b.len();
                (b, z)
            }
            Wire::Chip(chip) => start::verpackt(*chip, frame, packet),
            Wire::Ecm => {
                // a frame that ends on a packet boundary gets one more byte (ECM 1.2 §3.3.1)
                let n = ecm::sent_len(frame.len(), packet);
                let mut b = frame.to_vec();
                b.resize(n, 0);
                (b, false)
            }
        };
        self.transmit(c, slot, &bytes, zlp);
        true
    }

    /// Sends what CDC-NCM gathered so far (end of a turn of the loop).
    fn flush(&mut self, c: &Controller, slot: u32) {
        if self.tx_free.is_empty() {
            return;
        }
        let Wire::Ncm(ncm) = &mut self.wire else {
            return;
        };
        if let Some(block) = ncm.gather.as_mut().and_then(|g| g.ab()) {
            let z = buendler::nullpaket(block.len(), self.packet_out.into(), PAGE);
            self.transmit(c, slot, &block, z);
        }
    }

    /// One transfer of `bytes` (at most a page) from a free buffer; `zlp`: closed by an empty
    /// packet (a message that ends on a packet boundary).
    fn transmit(&mut self, c: &Controller, slot: u32, bytes: &[u8], zlp: bool) {
        let Some(buf) = self.tx_free.pop() else {
            return;
        };
        let bytes = &bytes[..bytes.len().min(PAGE)];
        c.a.write(buf, bytes);
        let at = self
            .tx_ring
            .push(&c.a, trb::normal(c.a.addr(buf), bytes.len() as u32));
        self.tx_busy.push_back((at, buf));
        if zlp {
            self.tx_ring.push(&c.a, trb::normal(c.a.addr(buf), 0));
        }
        c.doorbell(slot, self.out_dci);
    }

    /// What the adapter said on its interrupt endpoint.
    pub(crate) fn notice(&mut self, c: &Controller, b: &[u8]) {
        if let Wire::Chip(chip) = &self.wire {
            // the chip says something changed: read it at the next turn (`net_send`)
            self.link.1 |= start::meldung(*chip, b, self.link.0);
            return;
        }
        match ecm::notice(self.control, b) {
            Some(Notice::Link(up)) => {
                ultar_hal_pci::meldung!(
                    "usbtreiber: netzadapter: verbindung {}",
                    if up { "da" } else { "weg" }
                );
                self.link.0 = up;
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
        let e = ecm::function(cd, self.rndis_first);
        let vendor = e
            .is_none()
            .then(|| ultar_usbnetz::hersteller::schnittstelle(cd))
            .flatten();
        if e.is_none() && vendor.is_none() {
            return Ok(None);
        }
        if self.devs.iter().any(|o| o.net.is_some()) {
            return Ok(Some("netzadapter (ein zweiter wird nicht bedient)".into()));
        }
        match (e, vendor) {
            (Some(e), _) => self.class_start(d, &e).map(Some),
            (None, Some(v)) => self.chip_start(d, &v),
            (None, None) => Ok(None),
        }
    }

    /// CDC-ECM, CDC-NCM or RNDIS.
    fn class_start(&mut self, d: &mut UsbDevice, e: &Function) -> io::Result<String> {
        let mac = if e.rndis {
            self.rndis_start(d, e.control as u16)?
        } else {
            self.net_mac(d, e.mac_string)
                .ok_or_else(|| err("netzadapter ohne gueltige adresse"))?
        };
        let wire = match (e.rndis, e.ncm) {
            (true, _) => Wire::Rndis,
            (false, true) => Wire::Ncm(Box::new(self.ncm_setup(d, e.control as u16)?)),
            (false, false) => Wire::Ecm,
        };
        if e.alt != 0 || !e.rndis {
            self.control(d, (0x01, 11, e.alt as u16, e.data as u16, 0))
                .ok_or_else(|| err("datenschnittstelle waehlen fehlgeschlagen"))?;
        }
        let kind = match &wire {
            Wire::Rndis => "rndis",
            Wire::Ncm(_) => "cdc-ncm",
            _ => "cdc-ecm",
        };
        let net = Net::new(
            &mut self.c.a,
            (e.control, wire),
            (e.bulk_in, e.bulk_out),
            d.speed,
            RX_LEN,
        )?;
        let nic = self.net_open(d, net, (mac, (e.bulk_in.1, e.bulk_out.1)))?;
        if e.rndis {
            let set = rndis::set(3, rndis::OID_FILTER, rndis::FILTER);
            self.rndis_request(d, e.control as u16, &set, (rndis::SET, 3))
                .ok_or_else(|| err("rndis: paketfilter setzen fehlgeschlagen"))?;
        } else {
            // optional for the adapter: without it the filter it starts with stays
            self.control(d, (0x21, 0x43, ecm::FILTER, e.control as u16, 0));
        }
        if let Some(net) = d.net.as_mut() {
            net.link.0 = true;
            let _ = self.c.dev.net_link(true, net.mbit);
        }
        if !e.rndis {
            self.net_notify(d, e.notify);
        }
        let m = mac.map(|b| format!("{b:02x}")).join(":");
        Ok(format!("netzadapter eth{nic} {m} ({kind})"))
    }

    /// Takes the buffers, configures the two bulk endpoints, announces the interface to the
    /// kernel and arms the receive buffers: the kernel's interface number. `packets`: largest
    /// packet of bulk IN and bulk OUT.
    fn net_open(
        &mut self,
        d: &mut UsbDevice,
        net: Net,
        (mac, packets): ([u8; 6], (u16, u16)),
    ) -> io::Result<u64> {
        // from here on the device holds the pages: a failure gives them back with the device
        let net = d.net.insert(net);
        let rx_pages = net.rx_pages();
        for _ in 0..BUFFERS {
            net.rx.push_back((0, self.c.a.block(rx_pages)?));
            net.tx_free.push(self.c.a.page()?);
        }
        let ends = [
            (net.in_dci, net.rx_ring.page, packets.0, 6),
            (net.out_dci, net.tx_ring.page, packets.1, 2),
        ];
        for (dci, ring, packet, kind) in ends {
            self.endpoint_context(d, (dci, ring, 0, packet as u32, kind), None);
            self.command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24)
                .ok_or_else(|| err("endpunkt einrichten fehlgeschlagen"))?;
        }
        let nic = self.c.dev.net_attach(mac);
        let nic = nic.map_err(|e| err(&format!("schnittstelle anmelden: {e}")))?;
        if let Some(net) = d.net.as_mut() {
            net.arm(&self.c, d.slot);
        }
        Ok(nic)
    }

    /// One RNDIS request over endpoint 0 and its successful completion `(kind, id)`.
    /// CDC-NCM: the device's block sizes, then its receive blocks set to one transfer
    /// (`RX_LEN`), while the data interface still has no bulk endpoints (NCM 1.0 §7.2).
    fn ncm_setup(&mut self, d: &mut UsbDevice, control: u16) -> io::Result<NcmBlocks> {
        use ultar_usbnetz::ncm;
        let got = self
            .control(d, (0xa1, ncm::GET_NTB_PARAMETERS, 0, control, 28))
            .ok_or_else(|| err("ncm: ntb-parameter nicht gelesen"))?;
        let mut answer = [0u8; 28];
        let got = got.min(answer.len());
        self.c.a.read(d.buf, &mut answer[..got]);
        let p = ncm::parameter(&answer[..got]).ok_or_else(|| err("ncm: ntb-parameter zu kurz"))?;
        let size = ncm::set_input_size(&p, RX_LEN).ok_or_else(|| {
            err(&format!(
                "ncm: buendel {} byte, ntb16 {}",
                p.ein_max, p.ntb16
            ))
        })?;
        self.c.a.write(d.buf, &size.to_le_bytes());
        self.control(d, (0x21, ncm::SET_NTB_INPUT_SIZE, 0, control, 4))
            .ok_or_else(|| err("ncm: buendelgroesse nicht gesetzt"))?;
        // frames sent are gathered, if the device's out parameters make sense (a block fits a
        // page of this process)
        let gather = buendler::ausgabe(&answer[..got]).map(|p| {
            Buendler::neu(buendler::Ausgabe {
                max: p.max.min(PAGE),
                ..p
            })
        });
        Ok(NcmBlocks {
            gather,
            ..NcmBlocks::default()
        })
    }

    fn rndis_request(
        &mut self,
        d: &mut UsbDevice,
        iface: u16,
        msg: &[u8],
        (kind, id): (u32, u32),
    ) -> Option<Vec<u8>> {
        self.c.a.write(d.buf, msg);
        self.control(d, (0x21, 0, 0, iface, msg.len() as u16))?;
        for _ in 0..ANSWER_TRIES {
            let got = self.control(d, (0xa1, 1, 0, iface, 1024));
            if let Some(n) = got.filter(|n| *n >= 16) {
                let mut b = vec![0u8; n.min(1024)];
                self.c.a.read(d.buf, &mut b);
                // anything else (a status the device volunteers) is skipped
                if rndis::completed(&b, kind, id) {
                    return Some(b);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        None
    }

    /// Starts the RNDIS protocol and asks the adapter for its address.
    fn rndis_start(&mut self, d: &mut UsbDevice, iface: u16) -> io::Result<[u8; 6]> {
        self.rndis_request(d, iface, &rndis::init(1), (rndis::INIT, 1))
            .ok_or_else(|| err("rndis: geraet antwortet nicht"))?;
        let query = rndis::query(2, rndis::OID_ADDRESS);
        let answer = self.rndis_request(d, iface, &query, (rndis::QUERY, 2));
        answer
            .and_then(|b| rndis::address(&b, 2))
            .ok_or_else(|| err("netzadapter ohne gueltige adresse"))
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
    fn net_notify(&mut self, d: &mut UsbDevice, notify: Option<(u8, u16, u8)>) {
        let Some((addr, packet, b_interval)) = notify else {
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

    /// Hands the adapter the frames the kernel's stack wants sent, as far as buffers are free;
    /// reads a chip's link first, if it said it changed.
    pub fn net_send(&mut self) {
        let Some(i) = self.devs.iter().position(|d| d.net.is_some()) else {
            return;
        };
        if self.devs[i].net.as_ref().is_some_and(|n| n.link.1) {
            let mut d = self.devs.swap_remove(i);
            self.chip_link(&mut d);
            self.devs.push(d);
            // what came for its endpoints meanwhile goes where it belongs
            let devs = &self.devs;
            self.c.reclaim(&|s, e| known(devs, s, e));
        }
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
        net.flush(&self.c, slot);
    }

    /// Frames received and sent by the adapter, if one is there.
    pub fn net_frames(&self) -> (u64, u64) {
        let net = self.devs.iter().find_map(|d| d.net.as_ref());
        net.map_or((0, 0), |n| n.frames)
    }
}
