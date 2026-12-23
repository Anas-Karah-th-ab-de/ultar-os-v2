//! The NVMe disk behind the bridge: the admin queue and one I/O queue pair, one command at a
//! time, namespace 1. The rules are in `ultar_blocktreiber::nvme`.

use crate::{fail, untrusted, Answer, Backend};
use std::io;
use std::time::{Duration, Instant};
use ultar_blocktreiber::nvme::{
    self, Caps, Command, Verdict, ADMIN_CQ, ADMIN_SQ, CQE, DATA, IDENT, IO_CQ, IO_SQ, LIST, PAGES,
    QUEUE, SQE,
};
use ultar_blocktreiber::{Job, Op, PAGE};
use ultar_hal_pci::{Device, DmaBuffer, Registers};

/// One queue pair: where its two rings lie in the DMA memory, and where the driver is in them.
struct Ring {
    qid: u16,
    sq: usize,
    cq: usize,
    tail: u16,
    head: u16,
    phase: bool,
}

impl Ring {
    fn new(qid: u16, sq: usize, cq: usize) -> Ring {
        Ring {
            qid,
            sq,
            cq,
            tail: 0,
            head: 0,
            phase: true,
        }
    }
}

pub struct Disk<'a> {
    dev: &'a Device,
    reg: Registers,
    /// The rings, the page list, the identify page and the data (`nvme::PAGES`).
    mem: DmaBuffer<'a>,
    caps: Caps,
    admin: Ring,
    io: Ring,
    cid: u16,
    /// Most bytes one command moves.
    max: usize,
    capacity: u64,
    model: String,
}

fn write64(reg: &Registers, at: usize, v: u64) {
    reg.write32(at, v as u32);
    reg.write32(at + 4, (v >> 32) as u32);
}

/// Waits until `CSTS.RDY` is `ready`; the controller's own limit ends the wait.
fn settle(reg: &Registers, caps: &Caps, ready: bool) -> io::Result<()> {
    let end = Instant::now() + Duration::from_millis(caps.timeout_ms);
    loop {
        let csts = reg.read32(nvme::REG_CSTS).unwrap_or(nvme::CSTS_FATAL);
        if ready && csts & nvme::CSTS_FATAL != 0 {
            return Err(untrusted("meldet einen schweren fehler"));
        }
        if (csts & nvme::CSTS_READY != 0) == ready {
            return Ok(());
        }
        if Instant::now() > end {
            return Err(io::Error::other(if ready {
                "controller wird nicht bereit"
            } else {
                "controller laesst sich nicht abschalten"
            }));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

impl<'a> Disk<'a> {
    pub fn open(dev: &'a Device) -> io::Result<Disk<'a>> {
        // memory decoding and bus mastering on top of what the firmware left; no line interrupt
        dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b110 | 1 << 10)?;
        let reg = dev
            .map_bar(0, 0, nvme::REG_SPAN)
            .map_err(|e| fail("register", e))?;
        let cap = match (reg.read32(nvme::REG_CAP), reg.read32(nvme::REG_CAP + 4)) {
            (Some(lo), Some(hi)) => (hi as u64) << 32 | lo as u64,
            _ => 0,
        };
        let caps = nvme::caps(cap).ok_or_else(|| untrusted("faehigkeiten passen nicht"))?;
        if caps.max_queue < QUEUE as u32 {
            return Err(untrusted("warteschlangen zu klein"));
        }
        let mem = dev.dma(PAGES).map_err(|e| fail("dma", e))?;
        // the controller's message 0 (MSI-X entry 0, or its one MSI) for both completion queues
        dev.interrupts(1)
            .or_else(|_| dev.interrupt_msi())
            .map_err(|e| fail("unterbrechungen", e))?;
        let cc = reg.read32(nvme::REG_CC).unwrap_or(0);
        reg.write32(nvme::REG_CC, cc & !1);
        settle(&reg, &caps, false)?;
        let n = QUEUE as u32 - 1;
        reg.write32(nvme::REG_AQA, n << 16 | n);
        write64(&reg, nvme::REG_ASQ, mem.device_address(ADMIN_SQ));
        write64(&reg, nvme::REG_ACQ, mem.device_address(ADMIN_CQ));
        reg.write32(nvme::REG_CC, nvme::CC_ENABLE);
        settle(&reg, &caps, true)?;
        let mut d = Disk {
            dev,
            reg,
            mem,
            caps,
            admin: Ring::new(0, ADMIN_SQ, ADMIN_CQ),
            io: Ring::new(1, IO_SQ, IO_CQ),
            cid: 0,
            max: PAGE,
            capacity: 0,
            model: String::new(),
        };
        d.identify()?;
        let (cq, sq) = (d.mem.device_address(IO_CQ), d.mem.device_address(IO_SQ));
        if !d.admin(|cid| nvme::create_cq(cid, cq))? || !d.admin(|cid| nvme::create_sq(cid, sq))? {
            return Err(io::Error::other("e/a-warteschlange abgelehnt"));
        }
        Ok(d)
    }

    /// Reads the controller's and namespace 1's identify pages.
    fn identify(&mut self) -> io::Result<()> {
        let at = self.mem.device_address(IDENT);
        let mut page = vec![0u8; PAGE];
        for namespace in [0, 1] {
            if !self.admin(|cid| nvme::identify(cid, namespace, at))? {
                return Err(io::Error::other("identify abgelehnt"));
            }
            self.mem.read_bytes(IDENT, &mut page);
            if namespace == 0 {
                let c = nvme::controller(&page).ok_or_else(|| untrusted("identify"))?;
                self.max = nvme::max_transfer(&self.caps, c.mdts);
                self.model = c.model;
            } else {
                self.capacity = nvme::namespace(&page).ok_or_else(|| {
                    io::Error::other("namensraum 1 fehlt oder hat keine 512-byte-bloecke")
                })?;
            }
        }
        Ok(())
    }

    fn admin(&mut self, build: impl FnOnce(u16) -> Command) -> io::Result<bool> {
        self.cid = self.cid.wrapping_add(1);
        let cmd = build(self.cid);
        self.command(true, &cmd)
    }

    /// Puts `cmd` into a submission ring, rings its doorbell and waits for the completion.
    /// `Ok(false)`: the controller answered with an error status.
    fn command(&mut self, admin: bool, cmd: &Command) -> io::Result<bool> {
        let (mem, reg, caps, cid) = (&self.mem, &self.reg, &self.caps, self.cid);
        let ring = if admin { &mut self.admin } else { &mut self.io };
        let slot = ring.sq + ring.tail as usize * SQE;
        for (i, w) in cmd.iter().enumerate() {
            mem.write32(slot + i * 4, *w);
        }
        ring.tail = (ring.tail + 1) % QUEUE;
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        reg.write32(nvme::doorbell(caps, ring.qid, false), ring.tail as u32);
        let answer = Answer::expected();
        let entry = loop {
            let at = ring.cq + ring.head as usize * CQE;
            let word = |i: usize| mem.read32(at + i * 4).unwrap_or(0);
            if let Some(e) = nvme::take(word, ring.phase) {
                break e;
            }
            answer.wait(self.dev)?;
            if reg.read32(nvme::REG_CSTS).unwrap_or(nvme::CSTS_FATAL) & nvme::CSTS_FATAL != 0 {
                return Err(untrusted("meldet einen schweren fehler"));
            }
        };
        ring.head = (ring.head + 1) % QUEUE;
        if ring.head == 0 {
            ring.phase = !ring.phase;
        }
        reg.write32(nvme::doorbell(caps, ring.qid, true), ring.head as u32);
        match nvme::verdict(&entry, cid, ring.qid) {
            Verdict::Mine { ok } => Ok(ok),
            Verdict::Wrong => Err(untrusted("meldet einen befehl, der nicht unterwegs war")),
        }
    }
}

impl Backend for Disk<'_> {
    fn capacity(&self) -> u64 {
        self.capacity
    }

    fn describe(&self) -> String {
        format!(
            "nvme \"{}\", hoechstens {} KiB je befehl",
            self.model,
            self.max >> 10
        )
    }

    fn start(&mut self) {}

    fn transfer(&mut self, job: &Job, buf: &mut [u8]) -> io::Result<bool> {
        let (data, list) = (self.mem.device_address(DATA), self.mem.device_address(LIST));
        for piece in nvme::pieces(job, self.max) {
            let part = piece.skip..piece.skip + piece.len;
            if job.op == Op::Write {
                self.mem.write_bytes(DATA, &buf[part.clone()]);
            }
            for (i, page) in nvme::page_list(piece.len, data).enumerate() {
                self.mem.write64(LIST + i * 8, page);
            }
            self.cid = self.cid.wrapping_add(1);
            let cmd = nvme::io(job, piece, self.cid, data, list);
            if !self.command(false, &cmd)? {
                return Ok(false);
            }
            if job.op == Op::Read {
                self.mem.read_bytes(DATA, &mut buf[part]);
            }
        }
        Ok(true)
    }

    fn healthy(&mut self) -> io::Result<()> {
        match self.reg.read32(nvme::REG_CSTS) {
            Some(csts) if csts & nvme::CSTS_FATAL == 0 => Ok(()),
            _ => Err(untrusted("meldet einen schweren fehler")),
        }
    }

    /// Normal shutdown (its caches reach the medium), then off.
    fn stop(&mut self) {
        let cc = self.reg.read32(nvme::REG_CC).unwrap_or(nvme::CC_ENABLE);
        self.reg.write32(nvme::REG_CC, cc | nvme::CC_SHUTDOWN);
        let end = Instant::now() + Duration::from_millis(self.caps.timeout_ms);
        while self.reg.read32(nvme::REG_CSTS).unwrap_or(nvme::CSTS_SHUT) & nvme::CSTS_SHUT == 0
            && Instant::now() < end
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.reg.write32(nvme::REG_CC, 0);
    }
}
