//! An AC'97 sound controller (Intel ICH bus master, PCI class 04/01; QEMU `AC97`, VirtualBox): both
//! ways at 48 kHz / 16 bit / stereo, the fixed rate of every AC'97 codec – as the kernel driver
//! `gen-ac97`. Norm: Intel "AC '97 Component Specification" 2.3 (codec registers) and "I/O Controller
//! Hub AC '97 Programmer's Reference Manual" (NAMBAR/NABMBAR, buffer list).
//!
//! Both windows are I/O ports: every access is a call the kernel checks against the controller's
//! I/O BARs (`Device::inb` …). The bus master moves the rings between DMA buffers in the controller's
//! own domain; it addresses 32 bits only, so buffers above 4 GiB are refused. Each finished entry
//! of a buffer list reports (IOC) through the line interrupt the kernel watches for this process;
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
/// What is recorded: 0 the microphone on both channels; and how loud: 0 is 0 dB, not muted.
const NAM_RECORD_SELECT: u16 = 0x1a;
const NAM_RECORD_GAIN: u16 = 0x1c;
const NAM_VENDOR1: u16 = 0x7c;
const NAM_VENDOR2: u16 = 0x7e;
// bus master (NABMBAR): a block of registers per direction, then the global ones
const PCM_IN: u16 = 0x00;
const PCM_OUT: u16 = 0x10;
const BDBAR: u16 = 0x00;
const CIV: u16 = 0x04;
const LVI: u16 = 0x05;
const SR: u16 = 0x06;
const PICB: u16 = 0x08;
const CR: u16 = 0x0b;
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

/// One direction of the bus master: its registers, its buffer list, its ring and the place in it.
struct Engine<'a> {
    dev: &'a Device,
    /// Port of its first register.
    port: u16,
    list: DmaBuffer<'a>,
    ring: DmaBuffer<'a>,
    pos: Pos,
}

impl<'a> Engine<'a> {
    fn new(dev: &'a Device, port: u16) -> io::Result<Engine<'a>> {
        let (list, ring) = (dev.dma(1)?, dev.dma(RING_PAGES)?);
        if list.device_address(4096) > 1 << 32 || ring.device_address(RING) > 1 << 32 {
            return Err(untrusted(
                "ac97: nur 32-bit-adressen, puffer liegen darueber",
            ));
        }
        for i in 0..AC97_ENTRIES {
            // address, number of 16-bit values, interrupt when done
            let addr = ring.device_address(i * AC97_PART) as u32;
            list.write32(i * 8, addr);
            list.write32(i * 8 + 4, (AC97_PART / 2) as u32 | BD_IOC);
        }
        dev.outb(port + CR, 0)?;
        Ok(Engine {
            dev,
            port,
            list,
            ring,
            pos: Pos::default(),
        })
    }

    fn r8(&self, r: u16) -> u8 {
        self.dev.inb(self.port + r).unwrap_or(0xff)
    }

    fn w8(&self, r: u16, v: u8) {
        let _ = self.dev.outb(self.port + r, v);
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

    /// Bus master reset, ring silent, list from entry 0, running; the places count on from `pos`.
    fn run(&mut self, pos: Pos) {
        self.w8(CR, 0);
        self.w8(CR, CR_RESET);
        wait(20, || self.r8(CR) & CR_RESET == 0);
        self.zero(0, RING);
        let list = self.list.device_address(0) as u32;
        let _ = self.dev.outl(self.port + BDBAR, list);
        self.w8(LVI, (AC97_ENTRIES - 1) as u8);
        self.acknowledge();
        self.w8(CR, CR_RUN | CR_IOCE);
        self.pos = pos;
    }

    fn turn(&mut self, on: bool) {
        if on {
            self.run(Pos::default());
        } else {
            self.w8(CR, 0);
        }
    }

    fn acknowledge(&self) {
        let _ = self.dev.outw(self.port + SR, SR_CLEAR);
    }

    /// Follows the bus master and keeps the end of its list behind it; the part of the ring it passed since the
    /// last look. One that ran out of entries (nobody looked for a whole ring) starts afresh.
    fn follow(&mut self) -> (usize, usize) {
        let halted = self.dev.inw(self.port + SR).unwrap_or(0) & SR_DCH != 0;
        if halted && self.r8(CR) & CR_RUN != 0 {
            self.run(self.pos.again());
        }
        let picb = || self.dev.inw(self.port + PICB).unwrap_or(0);
        let at = ac97_look(|| self.r8(CIV), picb);
        let passed = self.pos.advance(at);
        self.w8(LVI, ac97_last(self.r8(CIV)));
        passed
    }
}

pub struct Ac97<'a> {
    dev: &'a Device,
    nabm: u16,
    out: Engine<'a>,
    inn: Engine<'a>,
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
    /// Ports and bus master on, the AC link out of cold reset, the codec at 0 dB, the buffer lists.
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
        for (r, v) in [
            (NAM_MASTER, 0),
            (NAM_HEADPHONE, 0),
            (NAM_PCM_OUT, 0x0808),
            (NAM_RECORD_SELECT, 0),
            (NAM_RECORD_GAIN, 0),
        ] {
            dev.outw(nam + r, v)?;
        }
        let codec = (dev.inw(nam + NAM_VENDOR1)? as u32) << 16 | dev.inw(nam + NAM_VENDOR2)? as u32;
        Ok(Ac97 {
            dev,
            nabm,
            out: Engine::new(dev, nabm + PCM_OUT)?,
            inn: Engine::new(dev, nabm + PCM_IN)?,
            codec,
        })
    }
}

impl Card for Ac97<'_> {
    fn alive(&self) -> bool {
        self.dev
            .inl(self.nabm + GLOB_CNT)
            .is_ok_and(|g| g != u32::MAX)
    }

    fn acknowledge(&self) {
        self.out.acknowledge();
        self.inn.acknowledge();
    }

    fn play(&mut self, on: bool) {
        self.out.turn(on);
    }

    fn record(&mut self, on: bool) {
        self.inn.turn(on);
    }

    fn out_room(&mut self) -> usize {
        let (from, passed) = self.out.follow();
        self.out.zero(from, passed);
        if let Some(at) = self.out.pos.behind() {
            self.out.zero(at, LEAD as usize);
        }
        self.out.pos.room()
    }

    fn out_write(&mut self, data: &[u8]) {
        let mut done = 0;
        for (at, n) in pieces(self.out.pos.at(), data.len()) {
            self.out.ring.write_bytes(at, &data[done..done + n]);
            done += n;
        }
        self.out.pos.sw += data.len() as u64;
    }

    fn played(&self) -> u64 {
        self.out.pos.hw
    }

    fn place(&self) -> [u64; 4] {
        ultar_tontreiber::place(self.out.pos, self.inn.pos)
    }

    fn in_read(&mut self, out: &mut [u8]) -> usize {
        self.inn.follow();
        let n = self.inn.pos.ready().min(out.len()) & !3;
        let mut done = 0;
        for (at, k) in pieces(self.inn.pos.at(), n) {
            self.inn.ring.read_bytes(at, &mut out[done..done + k]);
            done += k;
        }
        self.inn.pos.sw += n as u64;
        n
    }
}
