//! The ATA drive behind the bridge: the first ATA drive of an IDE controller, PIO through the
//! kernel's port calls, without interrupts and without bus-master DMA (the controller is given no
//! memory). The rules are in `ultar_blocktreiber::ide`.

use crate::{fail, untrusted, Backend};
use std::io;
use std::time::{Duration, Instant};
use ultar_blocktreiber::ide::{self, Channel, State, Task};
use ultar_blocktreiber::{Job, Op, SECTOR};
use ultar_hal_pci::Device;

/// Time a command may take (a drive that spins up needs seconds; a full cache longer).
const COMMAND_MS: u64 = 10_000;
const FLUSH_MS: u64 = 30_000;

pub struct Disk<'a> {
    dev: &'a Device,
    ch: Channel,
    slave: bool,
    lba48: bool,
    capacity: u64,
    model: String,
}

impl<'a> Disk<'a> {
    /// The first ATA drive of the controller. `Ok(None)`: none answers.
    pub fn open(dev: &'a Device) -> io::Result<Option<Disk<'a>>> {
        // port decoding only: bus mastering stays off, the controller never reaches memory
        dev.set_command(dev.config_read(0x04, 2)? as u16 & !0b110 | 0b001)?;
        let info = dev.info()?;
        // the port base of an I/O BAR from configuration space (the kernel checks every port anyway)
        let mut io = [None; 4];
        for (i, at) in io.iter_mut().enumerate() {
            let raw = dev.config_read(0x10 + 4 * i as u16, 4)?;
            let base = raw & !3;
            *at = (info.bars[i].io && raw & 1 == 1 && base != 0 && base < 0x1_0000)
                .then_some(base as u16);
        }
        let prog_if = dev.config_read(0x09, 1)? as u8;
        for ch in ide::channels(prog_if, io) {
            dev.outb(ch.ctrl, ide::NIEN)
                .map_err(|e| fail("steuerport", e))?;
            for slave in [false, true] {
                let mut d = Disk {
                    dev,
                    ch,
                    slave,
                    lba48: false,
                    capacity: 0,
                    model: String::new(),
                };
                if let Some(drive) = d.identify()?.as_ref().and_then(ide::identity) {
                    (d.capacity, d.lba48, d.model) = (drive.sectors, drive.lba48, drive.model);
                    return Ok(Some(d));
                }
            }
        }
        Ok(None)
    }

    fn status(&self) -> io::Result<u8> {
        self.dev.inb(self.ch.cmd + 7).map_err(|e| fail("status", e))
    }

    /// 400 ns after selecting a drive: the alternate status read four times.
    fn pause(&self) -> io::Result<()> {
        for _ in 0..4 {
            self.dev.inb(self.ch.ctrl)?;
        }
        Ok(())
    }

    /// Looks at the status until the drive is not busy, at most `ms`.
    fn settle(&self, ms: u64) -> io::Result<State> {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            match ide::state(self.status()?) {
                State::Busy if Instant::now() > end => {
                    return Err(untrusted("laufwerk bleibt beschaeftigt"))
                }
                State::Busy => std::hint::spin_loop(),
                s => return Ok(s),
            }
        }
    }

    /// IDENTIFY DEVICE: its 256 words, or `None` where no ATA drive answers.
    fn identify(&self) -> io::Result<Option<[u16; 256]>> {
        self.dev
            .outb(self.ch.cmd + 6, 0xa0 | (self.slave as u8) << 4)?;
        self.pause()?;
        if self.status()? == 0xff {
            return Ok(None);
        }
        for r in 2..=5 {
            self.dev.outb(self.ch.cmd + r, 0)?;
        }
        self.dev.outb(self.ch.cmd + 7, ide::IDENTIFY)?;
        self.pause()?;
        if self.status()? == 0 {
            return Ok(None);
        }
        let Ok(state) = self.settle(COMMAND_MS) else {
            return Ok(None);
        };
        // ATAPI devices and SATA bridges sign in through LBA mid/high and abort IDENTIFY
        if self.dev.inb(self.ch.cmd + 4)? != 0 || self.dev.inb(self.ch.cmd + 5)? != 0 {
            return Ok(None);
        }
        if state != State::Data {
            return Ok(None);
        }
        let mut raw = [0u8; SECTOR];
        self.dev.port_in_words(self.ch.cmd, &mut raw)?;
        let mut id = [0u16; 256];
        for (w, b) in id.iter_mut().zip(raw.chunks_exact(2)) {
            *w = u16::from_le_bytes([b[0], b[1]]);
        }
        Ok(Some(id))
    }

    /// Writes the task file and the command.
    fn issue(&self, t: &Task) -> io::Result<bool> {
        if self.settle(COMMAND_MS)? == State::Gone {
            return Err(io::Error::other("laufwerk antwortet nicht mehr"));
        }
        self.dev.outb(self.ch.cmd + 6, t.head)?;
        self.pause()?;
        for &(r, v) in &t.regs {
            self.dev.outb(self.ch.cmd + r, v)?;
        }
        self.dev.outb(self.ch.cmd + 7, t.command)?;
        self.pause()?;
        Ok(true)
    }

    /// Moves the request's sectors through the data port; `Ok(false)`: the drive refused.
    fn sectors(&self, job: &Job, buf: &mut [u8]) -> io::Result<bool> {
        for sector in buf[..job.len].chunks_exact_mut(SECTOR) {
            match self.settle(COMMAND_MS)? {
                State::Data => {}
                State::Gone => return Err(io::Error::other("laufwerk antwortet nicht mehr")),
                _ => return Ok(false),
            }
            if job.op == Op::Read {
                self.dev.port_in_words(self.ch.cmd, sector)?;
            } else {
                self.dev.port_out_words(self.ch.cmd, sector)?;
            }
        }
        // after the last sector of a write the drive programs: not busy, no error
        Ok(job.op == Op::Read || self.settle(COMMAND_MS)? == State::Idle)
    }
}

impl Backend for Disk<'_> {
    fn capacity(&self) -> u64 {
        self.capacity
    }

    fn describe(&self) -> String {
        format!(
            "ata \"{}\", {} {:#06x}, {}, ohne dma",
            self.model,
            if self.slave { "slave" } else { "master" },
            self.ch.cmd,
            if self.lba48 { "lba48" } else { "lba28" }
        )
    }

    fn start(&mut self) {}

    fn transfer(&mut self, job: &Job, buf: &mut [u8]) -> io::Result<bool> {
        let Some(t) = ide::job_task(job, self.lba48, self.slave) else {
            return Ok(false);
        };
        self.issue(&t)?;
        if job.op == Op::Flush {
            return Ok(self.settle(FLUSH_MS)? == State::Idle);
        }
        self.sectors(job, buf)
    }

    fn healthy(&mut self) -> io::Result<()> {
        if self.status()? == 0xff {
            return Err(io::Error::other("laufwerk nicht mehr verbunden"));
        }
        Ok(())
    }

    fn stop(&mut self) {}
}
