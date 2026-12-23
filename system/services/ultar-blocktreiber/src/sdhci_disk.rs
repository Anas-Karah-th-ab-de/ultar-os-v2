//! The SD card behind the bridge: the card in the slot of an SD host controller, one command at
//! a time, the data word by word through the controller's buffer register (no DMA: the
//! controller is given no memory). The rules are in `ultar_blocktreiber::sdhci`.

use crate::{fail, untrusted, Answer, Backend};
use std::io;
use std::time::{Duration, Instant};
use ultar_blocktreiber::sdhci::{self as sd, Answer, Piece, State};
use ultar_blocktreiber::{Job, Op, SECTOR};
use ultar_hal_pci::{Device, Registers};

/// Wake-ups without the awaited event after which the controller is not trusted any more.
const WAKEUPS: u32 = 10_000;
/// Looks at a register that changes without an interrupt (line free, card done programming).
const LOOKS: u32 = 2_000_000;

pub struct Disk<'a> {
    dev: &'a Device,
    reg: Registers,
    /// The card's relative address.
    rca: u32,
    /// Addressed in blocks (SDHC, SDXC).
    blocks: bool,
    capacity: u64,
    version: u8,
}

/// Waits until `there` holds, at most `ms` (only before the disk is announced).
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
    /// `Ok(None)`: the controller works, its slot is empty.
    pub fn open(dev: &'a Device) -> io::Result<Option<Disk<'a>>> {
        // memory decoding only: the controller never masters the bus for this driver
        dev.set_command(dev.config_read(0x04, 2)? as u16 & !0b100 | 0b010)?;
        let size = dev.info()?.bars[0].size as usize;
        let reg = dev
            .map_bar(0, 0, size.min(sd::REG_SPAN))
            .map_err(|e| fail("register", e))?;
        reg.write8(sd::RESET, sd::RESET_ALL);
        if !until(100, || {
            reg.read8(sd::RESET).unwrap_or(1) & sd::RESET_ALL == 0
        }) {
            return Err(io::Error::other("controller-reset haengt"));
        }
        let version = reg.read16(sd::VERSION).unwrap_or(0) as u8;
        let base_mhz = reg.read32(sd::CAPABILITIES).unwrap_or(0) >> 8 & 0xff;
        reg.write8(sd::TIMEOUT, 0x0e);
        reg.write16(sd::STATUS_ENABLE, u16::MAX);
        reg.write16(sd::ERROR_ENABLE, u16::MAX);
        // its one message, or its line where it has none
        dev.interrupts(1)
            .or_else(|_| dev.interrupt_line())
            .map_err(|e| fail("unterbrechungen", e))?;
        let mut d = Disk {
            dev,
            reg,
            rca: 0,
            blocks: false,
            capacity: 0,
            version,
        };
        if d.present() & sd::CARD_INSERTED == 0 {
            return Ok(None);
        }
        d.clock(base_mhz, 400)?;
        // 3.3 V, on
        d.reg.write8(sd::POWER, 7 << 1 | 1);
        std::thread::sleep(Duration::from_millis(2));
        d.reg.write16(sd::SIGNAL_ENABLE, sd::SIGNALS);
        d.reg.write16(sd::ERROR_SIGNAL, u16::MAX);
        d.card(base_mhz)?;
        Ok(Some(d))
    }

    fn present(&self) -> u32 {
        self.reg.read32(sd::PRESENT).unwrap_or(0)
    }

    fn status(&self) -> (u16, u16) {
        (
            self.reg.read16(sd::STATUS).unwrap_or(sd::ERROR),
            self.reg.read16(sd::ERROR_STATUS).unwrap_or(u16::MAX),
        )
    }

    /// The card clock off, the internal one at most `want_khz`, the card clock on.
    fn clock(&self, base_mhz: u32, want_khz: u32) -> io::Result<()> {
        self.reg.write16(sd::CLOCK, 0);
        let value = sd::clock(self.version, base_mhz, want_khz);
        self.reg.write16(sd::CLOCK, value);
        if !until(100, || self.reg.read16(sd::CLOCK).unwrap_or(0) & 2 != 0) {
            return Err(io::Error::other("takt wird nicht stabil"));
        }
        self.reg.write16(sd::CLOCK, value | 4);
        Ok(())
    }

    /// Looks at the present state until `mask` reads `want`.
    fn settled(&self, mask: u32, want: u32) -> bool {
        for _ in 0..LOOKS {
            if self.present() & mask == want {
                return true;
            }
            std::hint::spin_loop();
        }
        false
    }

    /// Waits for one of the events `want` and takes it from the status register. `Ok(false)`:
    /// the controller reports an error instead.
    fn event(&self, want: u16) -> io::Result<bool> {
        let answer = Answer::expected();
        for _ in 0..WAKEUPS {
            let (status, errors) = self.status();
            match sd::state(status, errors, want) {
                State::Ready => {
                    self.reg.write16(sd::STATUS, status & want);
                    return Ok(true);
                }
                State::Failed => return Ok(false),
                State::Wait => {
                    answer.wait(self.dev)?;
                }
            }
        }
        Err(untrusted("controller meldet das erwartete ereignis nie"))
    }

    /// After an error: both lines afresh, the status cleared.
    fn recover(&self) {
        self.reg.write8(sd::RESET, sd::RESET_LINES);
        for _ in 0..LOOKS {
            if self.reg.read8(sd::RESET).unwrap_or(0) & sd::RESET_LINES == 0 {
                break;
            }
            std::hint::spin_loop();
        }
        self.reg.write16(sd::STATUS, u16::MAX);
        self.reg.write16(sd::ERROR_STATUS, u16::MAX);
    }

    /// Issues a command and waits for its answer. `Ok(None)`: the card or the controller
    /// refused it.
    fn command(
        &self,
        index: u8,
        argument: u32,
        answer: Answer,
        data: bool,
    ) -> io::Result<Option<u32>> {
        let busy = sd::CMD_INHIBIT | if data { sd::DAT_INHIBIT } else { 0 };
        if !self.settled(busy, 0) {
            return Err(untrusted("leitung bleibt belegt"));
        }
        self.reg.write16(sd::STATUS, u16::MAX);
        self.reg.write16(sd::ERROR_STATUS, u16::MAX);
        self.reg.write32(sd::ARGUMENT, argument);
        self.reg
            .write16(sd::COMMAND, sd::command(index, answer, data));
        if !self.event(sd::CMD_DONE)? {
            self.recover();
            return Ok(None);
        }
        Ok(self.reg.read32(sd::RESPONSE))
    }

    /// A command without data whose refusal ends the start.
    fn must(&self, index: u8, argument: u32, answer: Answer) -> io::Result<u32> {
        self.command(index, argument, answer, false)?
            .ok_or_else(|| io::Error::other(format!("karte lehnt CMD{index} ab")))
    }

    /// Registers the card: idle, voltage check, operating conditions, address, size, selection.
    fn card(&mut self, base_mhz: u32) -> io::Result<()> {
        self.must(0, 0, Answer::None)?;
        // CMD8 with the check pattern; a card before version 2 does not answer it
        let v2 = self.command(8, 0x1aa, Answer::Short, false)? == Some(0x1aa);
        let mut ocr = 0;
        for _ in 0..200 {
            self.must(55, 0, Answer::Short)?;
            ocr = self.must(41, (v2 as u32) << 30 | 0x00ff_8000, Answer::Bare)?;
            if sd::powered(ocr) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        if !sd::powered(ocr) {
            return Err(io::Error::other("karte wird nicht bereit"));
        }
        self.blocks = sd::in_blocks(ocr);
        self.must(2, 0, Answer::Long)?;
        self.rca = self.must(3, 0, Answer::Short)? & 0xffff_0000;
        self.must(9, self.rca, Answer::Long)?;
        let word = |i: usize| self.reg.read32(sd::RESPONSE + i * 4).unwrap_or(0);
        self.capacity = sd::sectors([word(0), word(1), word(2), word(3)])
            .ok_or_else(|| io::Error::other("groesse der karte nicht lesbar"))?;
        self.clock(base_mhz, 25_000)?;
        self.must(7, self.rca, Answer::Busy)?;
        if !self.blocks {
            self.must(16, SECTOR as u32, Answer::Short)?;
        }
        Ok(())
    }

    /// One read or write command with its data. `Ok(false)`: refused.
    fn piece(&self, p: &Piece, read: bool, buf: &mut [u8]) -> io::Result<bool> {
        self.reg.write16(sd::BLOCK_SIZE, SECTOR as u16);
        self.reg.write16(sd::BLOCK_COUNT, p.blocks);
        self.reg.write16(sd::TRANSFER_MODE, p.mode);
        match self.command(p.index, p.argument, Answer::Short, true)? {
            Some(r1) if sd::accepted(r1) => {}
            Some(_) => {
                self.recover();
                return Ok(false);
            }
            None => return Ok(false),
        }
        let ready = if read {
            sd::BUFFER_READ
        } else {
            sd::BUFFER_WRITE
        };
        for block in buf.chunks_exact_mut(SECTOR) {
            if !self.event(ready)? {
                self.recover();
                return Ok(false);
            }
            for w in block.chunks_exact_mut(4) {
                if read {
                    let v = self.reg.read32(sd::BUFFER).unwrap_or(0);
                    w.copy_from_slice(&v.to_le_bytes());
                } else {
                    self.reg
                        .write32(sd::BUFFER, u32::from_le_bytes([w[0], w[1], w[2], w[3]]));
                }
            }
        }
        // a write ends when the card stopped programming: data line 0 high again
        if !self.event(sd::TRANSFER_DONE)? || !self.settled(sd::DAT0 | sd::DAT_INHIBIT, sd::DAT0) {
            self.recover();
            return Ok(false);
        }
        Ok(true)
    }
}

impl Backend for Disk<'_> {
    fn capacity(&self) -> u64 {
        self.capacity
    }

    fn describe(&self) -> String {
        format!(
            "sd-karte ({}), controller v{}, ohne dma",
            if self.blocks { "sdhc/sdxc" } else { "sdsc" },
            self.version + 1
        )
    }

    fn start(&mut self) {}

    fn transfer(&mut self, job: &Job, buf: &mut [u8]) -> io::Result<bool> {
        if job.op == Op::Flush {
            // the card keeps nothing volatile: written is what it stopped being busy with
            return Ok(self.settled(sd::DAT0 | sd::DAT_INHIBIT, sd::DAT0));
        }
        let read = job.op == Op::Read;
        if !read && self.present() & sd::WRITE_ENABLED == 0 {
            return Ok(false);
        }
        let Some(all) = sd::pieces(job, self.blocks) else {
            return Ok(false);
        };
        for p in &all {
            let end = p.at + p.blocks as usize * SECTOR;
            if !self.piece(p, read, &mut buf[p.at..end])? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn healthy(&mut self) -> io::Result<()> {
        if self.present() & sd::CARD_INSERTED == 0 {
            return Err(io::Error::other("karte entnommen"));
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.reg.write16(sd::SIGNAL_ENABLE, 0);
        self.reg.write16(sd::ERROR_SIGNAL, 0);
        self.reg.write16(sd::CLOCK, 0);
    }
}
