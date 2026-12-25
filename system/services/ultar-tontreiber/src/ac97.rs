//! An AC'97 sound controller (Intel ICH bus master, PCI class 04/01; QEMU `AC97`, VirtualBox): output
//! only, 48 kHz / 16 bit / stereo, the fixed rate of every AC'97 codec – as the kernel driver
//! `gen-ac97`. Norm: Intel "AC '97 Component Specification" 2.3 (codec registers) and "I/O Controller
//! Hub AC '97 Programmer's Reference Manual" (NAMBAR/NABMBAR, buffer list).
//!
//! Both windows are I/O ports: every access is a call the kernel checks against the controller's
//! I/O BARs (`Device::inb` …). The bus master reads the ring from DMA buffers in the controller's
//! own domain; it addresses 32 bits only, so buffers above 4 GiB are refused. Each finished entry
//! of the buffer list reports (IOC) through the line interrupt the kernel watches for this process;
//! where the controller cannot give one the process looks every few milliseconds instead.

use crate::hda::untrusted;
use crate::Card;
use std::io;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Device, DmaBuffer};
use ultar_tontreiber::{
    ac97_last, ac97_look, pieces, Pos, AC97_ENTRIES, AC97_PART, LEAD, RING, RING_PAGES,
};

// codec registers (NAMBAR)
const NAM_RESET: u16 = 0x00;
const NAM_MASTER: u16 = 0x02;
const NAM_HEADPHONE: u16 = 0x04;
const NAM_PCM_OUT: u16 = 0x18;
const NAM_VENDOR1: u16 = 0x7c;
const NAM_VENDOR2: u16 = 0x7e;
// bus master (NABMBAR): PCM out from 0x10, global registers
const PO_BDBAR: u16 = 0x10;
const PO_CIV: u16 = 0x14;
const PO_LVI: u16 = 0x15;
const PO_SR: u16 = 0x16;
const PO_PICB: u16 = 0x18;
const PO_CR: u16 = 0x1b;
const GLOB_CNT: u16 = 0x2c;
const GLOB_STA: u16 = 0x30;
const CR_RUN: u8 = 1 << 0;
const CR_RESET: u8 = 1 << 1;
/// Interrupt when an entry with IOC is done.
const CR_IOCE: u8 = 1 << 4;
/// DMA controller halted.
const SR_DCH: u16 = 1 << 0;
/// Status bits cleared by writing 1 (LVBCI, BCIS, FIFOE).
const SR_CLEAR: u16 = 0x1c;
/// Buffer list entry: interrupt on completion.
const BD_IOC: u32 = 1 << 31;

fn wait(ms: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_micros(50));
    }
    f()
}

pub struct Ac97<'a> {
    dev: &'a Device,
    nabm: u16,
    bdl: DmaBuffer<'a>,
    ring: DmaBuffer<'a>,
    pos: Pos,
    /// The codec's vendor id (registers 0x7c/0x7e).
    pub codec: u32,
}

/// The port base of I/O BAR `i` from configuration space (the kernel checks every port anyway).
fn io_bar(dev: &Device, i: u16) -> io::Result<u16> {
    let raw = dev.config_read(0x10 + 4 * i, 4)?;
    let base = raw & !3;
    if raw & 1 != 1 || base == 0 || base >= 0x1_0000 {
        return Err(untrusted("ac97: kein i/o-bereich"));
    }
    Ok(base as u16)
}

impl<'a> Ac97<'a> {
    /// Ports and bus master on, the AC link out of cold reset, the codec at 0 dB, the buffer list.
    pub fn open(dev: &'a Device) -> io::Result<Ac97<'a>> {
        let (nam, nabm) = (io_bar(dev, 0)?, io_bar(dev, 1)?);
        dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b101)?;
        let g = dev.inl(nabm + GLOB_CNT)?;
        dev.outl(nabm + GLOB_CNT, if g & 2 == 0 { 2 } else { g & !1 })?;
        if !wait(1000, || {
            dev.inl(nabm + GLOB_STA).is_ok_and(|s| s & 1 << 8 != 0)
        }) {
            return Err(untrusted("ac97: kein codec bereit"));
        }
        dev.outw(nam + NAM_RESET, 0)?;
        std::thread::sleep(Duration::from_millis(10));
        dev.outw(nam + NAM_MASTER, 0)?;
        dev.outw(nam + NAM_HEADPHONE, 0)?;
        dev.outw(nam + NAM_PCM_OUT, 0x0808)?;
        let codec = (dev.inw(nam + NAM_VENDOR1)? as u32) << 16 | dev.inw(nam + NAM_VENDOR2)? as u32;
        let bdl = dev.dma(1)?;
        let ring = dev.dma(RING_PAGES)?;
        if bdl.device_address(4096) > 1 << 32 || ring.device_address(RING) > 1 << 32 {
            return Err(untrusted(
                "ac97: nur 32-bit-adressen, puffer liegen darueber",
            ));
        }
        for i in 0..AC97_ENTRIES {
            // address, number of 16-bit values, interrupt when done
            let addr = ring.device_address(i * AC97_PART) as u32;
            bdl.write32(i * 8, addr);
            bdl.write32(i * 8 + 4, (AC97_PART / 2) as u32 | BD_IOC);
        }
        dev.outb(nabm + PO_CR, 0)?;
        Ok(Ac97 {
            dev,
            nabm,
            bdl,
            ring,
            pos: Pos::default(),
            codec,
        })
    }

    fn r8(&self, r: u16) -> u8 {
        self.dev.inb(self.nabm + r).unwrap_or(0xff)
    }

    fn w8(&self, r: u16, v: u8) {
        let _ = self.dev.outb(self.nabm + r, v);
    }

    fn zero(&self, at: usize, n: usize) {
        const ZERO: [u8; 4096] = [0; 4096];
        for (at, k) in pieces(at, n.min(RING)) {
            for off in (0..k).step_by(4096) {
                self.ring
                    .write_bytes(at + off, &ZERO[..(k - off).min(4096)]);
            }
        }
    }

    /// Bus master reset, ring silent, list from entry 0, running.
    fn run(&mut self) {
        self.w8(PO_CR, 0);
        self.w8(PO_CR, CR_RESET);
        wait(20, || self.r8(PO_CR) & CR_RESET == 0);
        self.zero(0, RING);
        let _ = self
            .dev
            .outl(self.nabm + PO_BDBAR, self.bdl.device_address(0) as u32);
        self.w8(PO_LVI, (AC97_ENTRIES - 1) as u8);
        let _ = self.dev.outw(self.nabm + PO_SR, SR_CLEAR);
        self.w8(PO_CR, CR_RUN | CR_IOCE);
        self.pos = Pos::default();
    }

    /// Where the bus master is in the ring.
    fn position(&self) -> u32 {
        ac97_look(
            || self.r8(PO_CIV),
            || self.dev.inw(self.nabm + PO_PICB).unwrap_or(0),
        )
    }
}

impl Card for Ac97<'_> {
    fn alive(&self) -> bool {
        self.dev
            .inl(self.nabm + GLOB_CNT)
            .is_ok_and(|g| g != u32::MAX)
    }

    fn acknowledge(&self) {
        let _ = self.dev.outw(self.nabm + PO_SR, SR_CLEAR);
    }

    fn play(&mut self, on: bool) {
        if on {
            self.run();
        } else {
            self.w8(PO_CR, 0);
        }
    }

    fn record(&mut self, _on: bool) {}

    fn out_room(&mut self) -> usize {
        // a bus master that ran out of entries (nobody looked for a whole ring) starts afresh
        if self.dev.inw(self.nabm + PO_SR).unwrap_or(0) & SR_DCH != 0
            && self.r8(PO_CR) & CR_RUN != 0
        {
            self.run();
        }
        let (from, passed) = self.pos.advance(self.position());
        self.zero(from, passed);
        self.w8(PO_LVI, ac97_last(self.r8(PO_CIV)));
        if let Some(at) = self.pos.behind() {
            self.zero(at, LEAD as usize);
        }
        self.pos.room()
    }

    fn out_write(&mut self, data: &[u8]) {
        let mut done = 0;
        for (at, n) in pieces(self.pos.at(), data.len()) {
            self.ring.write_bytes(at, &data[done..done + n]);
            done += n;
        }
        self.pos.sw += data.len() as u64;
    }

    fn played(&self) -> u64 {
        self.pos.hw
    }

    fn place(&self) -> [u64; 4] {
        ultar_tontreiber::place(self.pos, Pos::default())
    }

    fn in_read(&mut self, _out: &mut [u8]) -> usize {
        0
    }
}
