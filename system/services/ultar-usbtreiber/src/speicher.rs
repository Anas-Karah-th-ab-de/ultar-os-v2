//! A USB stick or disk as a disk of the kernel's block layer: SCSI over bulk-only transport
//! (rules in `ultar_usbtreiber::bot`), announced over the block bridge of the device handle.
//!
//! One medium per controller, logical unit 0, one command of at most a page at a time. While a
//! request of the kernel is in hand this code touches the device handle and its own memory
//! only: the kernel runs it on the processor that waits (docs/archiv/integration/block-bruecke.md).

use crate::arena::Ring;
use crate::geraete::{known, Usb, UsbDevice};
use crate::xhci::Controller;
use std::io;
use ultar_hal_pci::BlockRequest;
use ultar_usbtreiber::bot::{self, Function, Op, BLOCK, CBW_LEN, CSW_LEN, SENSE_LEN};
use ultar_usbtreiber::{trb, Interface};

fn err(what: &str) -> io::Error {
    io::Error::other(what.to_string())
}

/// Where the status wrapper is read to, in the page of the wrappers.
const CSW_AT: usize = 64;
/// How long one phase of a command may take.
const PHASE_MS: u64 = 5000;

pub(crate) struct Store {
    in_dci: u32,
    out_dci: u32,
    in_ring: Ring,
    out_ring: Ring,
    /// Page of the wrappers, page of the data.
    msg: usize,
    data: usize,
    tag: u32,
    /// Blocks of 512 bytes.
    blocks: u64,
    /// The transport fell out of step: nothing more is asked of the device.
    dead: bool,
}

/// Direction and length of a command's data.
#[derive(Clone, Copy)]
enum Data {
    None,
    In(usize),
    Out(usize),
}

impl Store {
    /// Every page of the arena the medium holds.
    pub(crate) fn pages(&self) -> [usize; 4] {
        [self.in_ring.page, self.out_ring.page, self.msg, self.data]
    }

    /// One transfer on a bulk endpoint; the bytes moved.
    fn bulk(
        &mut self,
        c: &mut Controller,
        devs: &[UsbDevice],
        slot: u32,
        (out, at, len): (bool, usize, usize),
    ) -> Option<usize> {
        let (ring, dci) = match out {
            true => (&mut self.out_ring, self.out_dci),
            false => (&mut self.in_ring, self.in_dci),
        };
        let block = ring.push(&c.a, trb::normal(c.a.addr(at), len as u32));
        c.doorbell(slot, dci);
        let mine = |e: &ultar_usbtreiber::Event| {
            e.typ() == trb::EV_TRANSFER && e.slot() == slot && e.ep() == dci && e.param == block
        };
        let e = c.wait_for(&|s, d| known(devs, s, d), mine, PHASE_MS)?;
        e.ok().then(|| len.saturating_sub(e.left() as usize))
    }

    /// One SCSI command: wrapper, data, status. `Some(passed)`; `None`: the transport failed.
    fn scsi(
        &mut self,
        c: &mut Controller,
        devs: &[UsbDevice],
        slot: u32,
        cdb: &[u8],
        data: Data,
    ) -> Option<bool> {
        let (len, input) = match data {
            Data::None => (0, false),
            Data::In(n) => (n, true),
            Data::Out(n) => (n, false),
        };
        self.tag = self.tag.wrapping_add(1);
        c.a.write(self.msg, &bot::cbw(self.tag, len as u32, input, cdb));
        if self.bulk(c, devs, slot, (true, self.msg, CBW_LEN))? != CBW_LEN {
            return None;
        }
        if len != 0 {
            self.bulk(c, devs, slot, (!input, self.data, len))?;
        }
        let got = self.bulk(c, devs, slot, (false, self.msg + CSW_AT, CSW_LEN))?;
        let mut raw = [0u8; CSW_LEN];
        c.a.read(self.msg + CSW_AT, &mut raw);
        let (passed, residue) = bot::csw(&raw[..got.min(CSW_LEN)], self.tag, len as u32)?;
        Some(passed && residue == 0)
    }

    /// The sense key after a command that did not pass (asking for it clears the condition).
    fn sense(&mut self, c: &mut Controller, devs: &[UsbDevice], slot: u32) -> Option<u8> {
        self.scsi(c, devs, slot, &bot::request_sense(), Data::In(SENSE_LEN))?;
        let mut raw = [0u8; SENSE_LEN];
        c.a.read(self.data, &mut raw);
        Some(bot::sense_key(&raw).unwrap_or(0))
    }

    /// Serves one request of the kernel; a write's data is in `buf`, a read's data goes there.
    fn serve(
        &mut self,
        c: &mut Controller,
        devs: &[UsbDevice],
        slot: u32,
        r: &BlockRequest,
        buf: &mut [u8],
    ) -> Option<bool> {
        let Some(op) = bot::request(r.op, r.lba, r.sectors, self.blocks) else {
            return Some(false);
        };
        if op == Op::Flush {
            if self.scsi(c, devs, slot, &bot::synchronize_cache(), Data::None)? {
                return Some(true);
            }
            // a medium that does not know the command has no cache to flush
            return Some(self.sense(c, devs, slot)? == bot::SENSE_ILLEGAL);
        }
        for (lba, skip, n) in bot::chunks(r.lba, r.sectors) {
            let blocks = (n / BLOCK) as u16;
            let passed = if op == Op::Write {
                c.a.write(self.data, &buf[skip..skip + n]);
                self.scsi(c, devs, slot, &bot::write10(lba, blocks), Data::Out(n))?
            } else {
                self.scsi(c, devs, slot, &bot::read10(lba, blocks), Data::In(n))?
            };
            if !passed {
                self.sense(c, devs, slot)?;
                return Some(false);
            }
            if op == Op::Read {
                c.a.read(self.data, &mut buf[skip..skip + n]);
            }
        }
        Some(true)
    }
}

impl Usb<'_> {
    /// Starts the storage function among `ifs`, if there is one: what to say in the log.
    pub(crate) fn store_start(
        &mut self,
        d: &mut UsbDevice,
        ifs: &[Interface],
    ) -> io::Result<Option<String>> {
        let Some(f) = bot::function(ifs) else {
            return Ok(None);
        };
        if self.devs.iter().any(|o| o.store.is_some()) {
            return Ok(Some("speicher (ein zweiter wird nicht bedient)".into()));
        }
        let store = self.store_endpoints(d, &f)?;
        // from here on the device holds the pages: a failure gives them back with the device
        let st = d.store.insert(store);
        let (c, devs, slot) = (&mut self.c, &self.devs, d.slot);
        // a medium that was just plugged in answers the first commands with "unit attention"
        let mut ready = false;
        for _ in 0..8 {
            if st
                .scsi(c, devs, slot, &bot::test_unit_ready(), Data::None)
                .ok_or_else(|| err("speicher antwortet nicht"))?
            {
                ready = true;
                break;
            }
            st.sense(c, devs, slot)
                .ok_or_else(|| err("speicher antwortet nicht"))?;
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let known_size = ready
            && st
                .scsi(c, devs, slot, &bot::read_capacity(), Data::In(8))
                .unwrap_or(false);
        let mut raw = [0u8; 8];
        c.a.read(st.data, &mut raw);
        let Some(blocks) = known_size.then(|| bot::capacity(&raw)).flatten() else {
            return Err(err("speicher ohne medium oder ohne 512-byte-bloecke"));
        };
        st.blocks = blocks;
        // the kernel's block layer may be busy with another disk of a driver process: try again
        let nr = loop {
            match c.dev.blk_attach(blocks) {
                Err(e) if e.raw_os_error() == Some(11) => {
                    std::thread::sleep(std::time::Duration::from_millis(20))
                }
                r => break r.map_err(|e| err(&format!("datentraeger anmelden: {e}")))?,
            }
        };
        self.store_attached = true;
        Ok(Some(format!("speicher platte {nr}, {} MB", blocks >> 11)))
    }

    /// The two bulk endpoints and the pages of a storage function.
    fn store_endpoints(&mut self, d: &mut UsbDevice, f: &Function) -> io::Result<Store> {
        let mut pages = [0usize; 2];
        let in_ring = Ring::new(&mut self.c.a)?;
        let out_ring = Ring::new(&mut self.c.a).inspect_err(|_| self.c.a.release(in_ring.page))?;
        let mut got = Ok(());
        for p in &mut pages {
            match self.c.a.page() {
                Ok(at) => *p = at,
                Err(e) => got = Err(e),
            }
        }
        let st = Store {
            in_dci: (f.bulk_in.0 as u32 & 0xf) * 2 + 1,
            out_dci: (f.bulk_out.0 as u32 & 0xf) * 2,
            in_ring,
            out_ring,
            msg: pages[0],
            data: pages[1],
            tag: 0,
            blocks: 0,
            dead: false,
        };
        let ends = [
            (st.in_dci, st.in_ring.page, f.bulk_in.1, 6),
            (st.out_dci, st.out_ring.page, f.bulk_out.1, 2),
        ];
        let mut done = got.is_ok();
        for (dci, ring, packet, kind) in ends {
            if done {
                self.endpoint_context(d, (dci, ring, 0, packet as u32, kind), None);
                done = self
                    .command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24)
                    .is_some();
            }
        }
        if !done {
            for page in st.pages() {
                self.c.a.release(page);
            }
            return Err(got
                .err()
                .unwrap_or_else(|| err("endpunkt einrichten fehlgeschlagen")));
        }
        Ok(st)
    }

    /// Serves every request of the kernel's block layer that waits. When the medium's transport failed a
    /// request fails and the disk stays; a pulled medium takes its disk along (`discard`).
    pub fn store_serve(&mut self, buf: &mut [u8]) {
        while self.store_attached {
            let Ok(Some(r)) = self.c.dev.blk_next(buf) else {
                return;
            };
            let at = self
                .devs
                .iter()
                .position(|d| d.store.as_ref().is_some_and(|s| !s.dead));
            let mut held = at.and_then(|i| self.devs[i].store.take().map(|s| (i, s)));
            let ok = match &mut held {
                Some((i, st)) => {
                    let slot = self.devs[*i].slot;
                    let ok = st.serve(&mut self.c, &self.devs, slot, &r, buf);
                    st.dead = ok.is_none();
                    ok.unwrap_or(false)
                }
                None => false,
            };
            // (a request the kernel gave up meanwhile: its answer is refused, nothing to do)
            let _ = self.c.dev.blk_done(r.id, ok, buf);
            self.store_served.0 += ok as u64;
            self.store_served.1 += !ok as u64;
            if let Some((i, st)) = held {
                if st.dead {
                    ultar_hal_pci::meldung!("usbtreiber: speicher: transport gestoert, das medium ruht bis zum neuen einstecken");
                    let devs = &self.devs;
                    self.c.probe(&|s, d| known(devs, s, d));
                }
                self.devs[i].store = Some(st);
            }
        }
    }
}
