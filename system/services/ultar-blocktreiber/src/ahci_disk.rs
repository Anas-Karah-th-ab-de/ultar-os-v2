//! The SATA disk behind the bridge: the first ATA drive of an AHCI controller, command slot 0,
//! one command at a time. The rules are in `ultar_blocktreiber::ahci`.

use crate::{fail, untrusted, Answer, Backend};
use std::io;
use std::time::{Duration, Instant};
use ultar_blocktreiber::ahci::{self, Ata, State, DATA, LIST, PAGES, RECEIVED, TABLE};
use ultar_blocktreiber::{Job, Op, SECTOR};
use ultar_hal_pci::{Device, DmaBuffer, Registers};

pub struct Disk<'a> {
    dev: &'a Device,
    reg: Registers,
    /// Command list, received FISes, command table, data (`ahci::PAGES`).
    mem: DmaBuffer<'a>,
    /// Number of the port and the offset of its registers.
    nr: usize,
    port: usize,
    capacity: u64,
    model: String,
}

/// Waits until `there` holds, at most `ms`.
fn until(ms: u64, there: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    while !there() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

impl<'a> Disk<'a> {
    pub fn open(dev: &'a Device) -> io::Result<Disk<'a>> {
        // memory decoding and bus mastering on top of what the firmware left
        dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b110)?;
        let size = dev.info()?.bars[5].size as usize;
        let mut reg = dev
            .map_bar(5, 0, size.min(ahci::REG_SPAN))
            .map_err(|e| fail("register", e))?;
        let r = |at: usize| reg.read32(at).unwrap_or(0);
        // the controller afresh: whatever the firmware or an earlier driver left is gone
        reg.write32(ahci::HBA_GHC, ahci::GHC_AE);
        reg.write32(ahci::HBA_GHC, ahci::GHC_AE | ahci::GHC_HR);
        if !until(1000, || r(ahci::HBA_GHC) & ahci::GHC_HR == 0) {
            return Err(io::Error::other("controller-reset haengt"));
        }
        reg.write32(ahci::HBA_GHC, ahci::GHC_AE);
        let mut mem = dev.dma(PAGES).map_err(|e| fail("dma", e))?;
        if r(ahci::HBA_CAP) & ahci::CAP_S64A == 0 && mem.device_address(mem.len()) >> 32 != 0 {
            return Err(io::Error::other("controller ohne 64-bit-adressen"));
        }
        // its one message, or its line where it has none
        dev.interrupts(1)
            .or_else(|_| dev.interrupt_line())
            .map_err(|e| fail("unterbrechungen", e))?;
        let implemented = r(ahci::HBA_PI);
        let ports = (0..ahci::PORTS).filter(|i| implemented >> i & 1 == 1);
        for nr in ports {
            let port = ahci::port(nr);
            let mut d = Disk {
                dev,
                reg,
                mem,
                nr,
                port,
                capacity: 0,
                model: String::new(),
            };
            if d.drive()? {
                d.w(ahci::P_IE, ahci::PORT_IE);
                d.reg.write32(ahci::HBA_GHC, ahci::GHC_AE | ahci::GHC_IE);
                let mut page = [0u8; SECTOR];
                let known = d.command(&Ata::Identify)? && d.mem.read_bytes(DATA, &mut page);
                if let Some(id) = known.then(|| ahci::identity(&page)).flatten() {
                    d.capacity = id.sectors;
                    d.model = id.model;
                    return Ok(d);
                }
                d.halt();
            }
            (reg, mem) = (d.reg, d.mem);
        }
        Err(io::Error::other(
            "kein sata-laufwerk mit 48-bit-adressen und 512-byte-sektoren",
        ))
    }

    fn r(&self, at: usize) -> u32 {
        self.reg.read32(self.port + at).unwrap_or(u32::MAX)
    }

    fn w(&self, at: usize, v: u32) {
        self.reg.write32(self.port + at, v);
    }

    /// Stops the port: no command list, no FIS reception, no interrupts.
    fn halt(&self) -> bool {
        self.w(ahci::P_IE, 0);
        self.w(ahci::P_CMD, self.r(ahci::P_CMD) & !ahci::CMD_ST);
        let stopped = until(500, || self.r(ahci::P_CMD) & ahci::CMD_CR == 0);
        self.w(ahci::P_CMD, self.r(ahci::P_CMD) & !ahci::CMD_FRE);
        stopped && until(500, || self.r(ahci::P_CMD) & ahci::CMD_FR == 0)
    }

    /// Points the port at the driver's memory and starts it.
    fn run(&self) {
        let (list, received) = (
            self.mem.device_address(LIST),
            self.mem.device_address(RECEIVED),
        );
        self.w(ahci::P_CLB, list as u32);
        self.w(ahci::P_CLB + 4, (list >> 32) as u32);
        self.w(ahci::P_FB, received as u32);
        self.w(ahci::P_FB + 4, (received >> 32) as u32);
        self.w(ahci::P_SERR, u32::MAX);
        self.w(ahci::P_IS, u32::MAX);
        self.w(ahci::P_CMD, self.r(ahci::P_CMD) | ahci::CMD_FRE);
        until(1000, || self.r(ahci::P_TFD) & ahci::TFD_BUSY == 0);
        self.w(ahci::P_CMD, self.r(ahci::P_CMD) | ahci::CMD_ST);
    }

    /// Brings the port up; whether an ATA drive answers on it.
    fn drive(&self) -> io::Result<bool> {
        self.w(
            ahci::P_CMD,
            self.r(ahci::P_CMD) | ahci::CMD_SUD | ahci::CMD_POD,
        );
        // device detected and the link up (a port without drive stays at 0)
        if !until(50, || self.r(ahci::P_SSTS) & 0xf != 0)
            || !until(500, || self.r(ahci::P_SSTS) & 0xf == 3)
        {
            return Ok(false);
        }
        if !self.halt() {
            return Err(io::Error::other("anschluss laesst sich nicht anhalten"));
        }
        self.run();
        until(500, || self.r(ahci::P_SIG) != u32::MAX);
        Ok(self.r(ahci::P_SIG) == ahci::SIG_ATA)
    }

    /// Issues `ata` in slot 0 and waits for its end. `Ok(false)`: the drive refused it.
    fn command(&mut self, ata: &Ata) -> io::Result<bool> {
        if self.r(ahci::P_TFD) & ahci::TFD_BUSY != 0 {
            return Err(untrusted("laufwerk bleibt beschaeftigt"));
        }
        let (table, data) = (
            self.mem.device_address(TABLE),
            self.mem.device_address(DATA),
        );
        self.mem.write_bytes(TABLE, &ahci::table(ata, data));
        for (i, w) in ahci::header(ata, table).iter().enumerate() {
            self.mem.write32(LIST + i * 4, *w);
        }
        self.w(ahci::P_IS, u32::MAX);
        self.reg.write32(ahci::HBA_IS, 1 << self.nr);
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        self.w(ahci::P_CI, 1);
        let answer = Answer::expected();
        let ok = loop {
            let (ci, is, tfd) = (self.r(ahci::P_CI), self.r(ahci::P_IS), self.r(ahci::P_TFD));
            let moved = self.mem.read32(LIST + 4).unwrap_or(0);
            if let State::Done { ok } = ahci::state(ci, is, tfd, moved, ata.len()) {
                break ok;
            }
            answer.wait(self.dev)?;
        };
        self.w(ahci::P_IS, self.r(ahci::P_IS));
        self.reg.write32(ahci::HBA_IS, 1 << self.nr);
        if !ok {
            // after an error the port takes nothing until its command list ran afresh (§6.2.2.1)
            if !self.halt() {
                return Err(untrusted(
                    "anschluss laesst sich nach fehler nicht anhalten",
                ));
            }
            self.run();
            self.w(ahci::P_IE, ahci::PORT_IE);
        }
        Ok(ok)
    }
}

impl Backend for Disk<'_> {
    fn capacity(&self) -> u64 {
        self.capacity
    }

    fn describe(&self) -> String {
        format!("sata \"{}\", anschluss {}", self.model, self.nr)
    }

    fn start(&mut self) {}

    fn transfer(&mut self, job: &Job, buf: &mut [u8]) -> io::Result<bool> {
        if job.op == Op::Write {
            self.mem.write_bytes(DATA, &buf[..job.len]);
        }
        let ok = self.command(&Ata::Job(*job))?;
        if ok && job.op == Op::Read {
            self.mem.read_bytes(DATA, &mut buf[..job.len]);
        }
        Ok(ok)
    }

    fn healthy(&mut self) -> io::Result<()> {
        // the link is still up
        if self.r(ahci::P_SSTS) & 0xf != 3 {
            return Err(io::Error::other("laufwerk nicht mehr verbunden"));
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.halt();
        self.reg.write32(ahci::HBA_GHC, ahci::GHC_AE);
    }
}
