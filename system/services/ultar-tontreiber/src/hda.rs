//! The HDA controller through the device handle: reset, command rings (CORB/RIRB, section 4.4),
//! one output and one input stream as rings the controller walks round and round (section
//! 3.3.35–3.3.42), the interrupts of the streams and of what a codec says without being asked. What a
//! codec answers is checked in `ultar_hda::ways`.

use std::io;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Device, DmaBuffer, Registers};
use ultar_tontreiber::{command, pieces, ring_size, Pos, ENTRIES, FORMAT, LEAD, RING, RING_PAGES};

const GCAP: usize = 0x00;
const GCTL: usize = 0x08;
const STATESTS: usize = 0x0e;
const INTCTL: usize = 0x20;
const INTSTS: usize = 0x24;
const CORBLBASE: usize = 0x40;
const CORBUBASE: usize = 0x44;
const CORBWP: usize = 0x48;
const CORBRP: usize = 0x4a;
const CORBCTL: usize = 0x4c;
const CORBSIZE: usize = 0x4e;
const RIRBLBASE: usize = 0x50;
const RIRBUBASE: usize = 0x54;
const RIRBWP: usize = 0x58;
const RINTCNT: usize = 0x5a;
const RIRBCTL: usize = 0x5c;
const RIRBSTS: usize = 0x5d;
const RIRBSIZE: usize = 0x5e;
/// Bit of an answer's upper word: the codec sent it without being asked (section 4.4.2.1).
const UNASKED: u32 = 1 << 4;
/// GCTL: such answers are let in (section 3.3.7). INTCTL and INTSTS: the answers' interrupt.
const UNSOL: u32 = 1 << 8;
const CIE: u32 = 1 << 30;
/// DMA position buffer base (bit 0: on).
const DPLBASE: usize = 0x70;
/// Stream control bit: interrupt when a part of the buffer list ends; status bit: one ended.
const IOCE: u8 = 1 << 2;
const BCIS: u8 = 1 << 2;
/// Stream tags (output and input count separately).
pub const TAG_OUT: u8 = 1;
pub const TAG_IN: u8 = 2;

pub fn untrusted(what: &str) -> io::Error {
    io::Error::other(format!("geraet nicht vertrauenswuerdig: {what}"))
}

/// Waits up to `ms` for `f`.
fn wait(ms: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_micros(20));
    }
    f()
}

/// One stream: its registers, buffer list and ring, and where card and program are in it.
pub struct Stream<'a> {
    /// Offset of the stream descriptor in the controller's registers.
    sd: usize,
    index: usize,
    bdl: DmaBuffer<'a>,
    ring: DmaBuffer<'a>,
    pub pos: Pos,
}

/// The controller with its command rings.
pub struct Controller<'a> {
    regs: Registers,
    rings: DmaBuffer<'a>,
    n_corb: u16,
    n_rirb: u16,
    rp: u16,
    /// A codec said something without being asked.
    said: bool,
    /// The last command got no answer.
    pub deaf: bool,
    /// The codec this process talks to.
    pub codec: u8,
    /// Codecs that answered the reset (bit per address).
    pub codecs: u16,
    pub out: Stream<'a>,
    pub inn: Option<Stream<'a>>,
    /// Streams the controller has: input, output.
    pub streams: (u16, u16),
}

impl<'a> Controller<'a> {
    /// Maps BAR 0, resets the controller, starts the command rings and sets up the streams.
    pub fn open(dev: &'a Device) -> io::Result<Controller<'a>> {
        let info = dev.info()?;
        let bar = info.bars[0];
        if bar.io || !bar.mappable || bar.size < 0x100 {
            return Err(untrusted("BAR 0 fehlt oder ist nicht abbildbar"));
        }
        // memory decode on, bus mastering still off: a controller left running by an ended driver
        // process (HDA has no FLR, the kernel's teardown cannot reset it) would go on with its DMA to
        // the old, now unmapped buffers the moment bus mastering comes on (G1, 19.12.2026: IOMMU
        // fault and no driver after the restart). So: engines stopped, controller reset, then bus master.
        let command = dev.config_read(4, 2)? as u16;
        dev.set_command((command | 0b010) & !0b100)?;
        let regs = dev.map_bar(0, 0, bar.size.min(0x4000) as usize)?;
        quiesce(&regs);
        reset(&regs)?;
        dev.set_command(command | 0b110)?;
        let gcap = regs.read16(GCAP).unwrap_or(0);
        let streams = ((gcap >> 8) & 0xf, (gcap >> 12) & 0xf);
        if streams.1 == 0 {
            return Err(untrusted("kein ausgabestrom"));
        }
        let rings = dev.dma(1)?;
        let wide = gcap & 1 != 0;
        let out = Stream::new(
            dev,
            0x80 + streams.0 as usize * 0x20,
            streams.0 as usize,
            wide,
        )?;
        let inn = if streams.0 > 0 {
            Some(Stream::new(dev, 0x80, 0, wide)?)
        } else {
            None
        };
        if !wide && rings.device_address(4096) > 1 << 32 {
            return Err(untrusted("nur 32-bit-adressen, puffer liegt darueber"));
        }
        let mut c = Controller {
            regs,
            rings,
            n_corb: 2,
            n_rirb: 2,
            rp: 0,
            said: false,
            deaf: false,
            codec: 0,
            codecs: 0,
            out,
            inn,
            streams,
        };
        c.command_rings();
        c.codecs = c.regs.read16(STATESTS).unwrap_or(0) & 0x7fff;
        if c.codecs == 0 {
            return Err(io::Error::other("kein codec angeschlossen"));
        }
        Ok(c)
    }

    fn command_rings(&mut self) {
        let r = &self.regs;
        r.write8(CORBCTL, 0);
        r.write8(RIRBCTL, 0);
        wait(20, || r.read8(CORBCTL).unwrap_or(0) & 2 == 0);
        let size = |reg: usize| {
            let (sel, n) = ring_size(r.read8(reg).unwrap_or(0));
            r.write8(reg, (r.read8(reg).unwrap_or(0) & !3) | sel);
            n
        };
        self.n_corb = size(CORBSIZE);
        self.n_rirb = size(RIRBSIZE);
        let (corb, rirb) = (
            self.rings.device_address(0),
            self.rings.device_address(2048),
        );
        r.write32(CORBLBASE, corb as u32);
        r.write32(CORBUBASE, (corb >> 32) as u32);
        r.write16(CORBWP, 0);
        r.write16(CORBRP, 0x8000);
        wait(10, || r.read16(CORBRP).unwrap_or(0) & 0x8000 != 0);
        r.write16(CORBRP, 0);
        wait(10, || r.read16(CORBRP).unwrap_or(0x8000) & 0x8000 == 0);
        r.write32(RIRBLBASE, rirb as u32);
        r.write32(RIRBUBASE, (rirb >> 32) as u32);
        r.write16(RIRBWP, 0x8000);
        r.write16(RINTCNT, 1);
        r.write8(RIRBSTS, 0x05);
        // DMA of both rings on; the response counter reports in RIRBSTS
        r.write8(RIRBCTL, 3);
        r.write8(CORBCTL, 2);
        self.rp = 0;
    }

    /// The next answer that came, and whether the codec sent it unasked. Acknowledged first: one that
    /// comes from now on reports again.
    fn answer(&mut self) -> Option<(u32, bool)> {
        self.regs.write8(RIRBSTS, 0x05);
        if self.regs.read16(RIRBWP).unwrap_or(self.rp) & 0xff == self.rp {
            return None;
        }
        self.rp = (self.rp + 1) % self.n_rirb;
        let at = 2048 + self.rp as usize * 8;
        let word = |at| self.rings.read32(at).unwrap_or(0);
        Some((word(at), word(at + 4) & UNASKED != 0))
    }

    /// Whether a codec said something without being asked since the last look: something was plugged in
    /// or pulled out. Answers that came too late go as well (at most one ring of them).
    pub fn said(&mut self) -> bool {
        let mut said = std::mem::take(&mut self.said);
        for _ in 0..self.n_rirb {
            let Some((_, unasked)) = self.answer() else {
                break;
            };
            said |= unasked;
        }
        said
    }

    /// Sends a verb to node `nid` of the current codec and waits for its answer.
    pub fn cmd(&mut self, nid: u8, verb: u32) -> io::Result<u32> {
        self.said = self.said();
        let r = &self.regs;
        let wp = ((r.read16(CORBWP).unwrap_or(0) & 0xff) + 1) % self.n_corb;
        self.rings
            .write32(wp as usize * 4, command(self.codec, nid, verb));
        r.write16(CORBWP, wp);
        let mut answer = None;
        wait(100, || {
            match self.answer() {
                Some((_, true)) => self.said = true,
                Some((v, false)) => answer = Some(v),
                None => {}
            }
            answer.is_some()
        });
        self.deaf = answer.is_none();
        answer.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "codec {} antwortet nicht (knoten {nid}, verb {verb:#x})",
                    self.codec
                ),
            )
        })
    }

    /// Whether the controller still answers (a removed or broken one reads all ones).
    pub fn alive(&self) -> bool {
        self.regs
            .read32(GCTL)
            .is_some_and(|g| g != u32::MAX && g & 1 != 0)
    }

    /// Lets every stream that may ask for interrupts do so, and the codecs' answers (MSI only, no line).
    pub fn interrupts_on(&self) {
        let mut bits = 1u32 << 31 | CIE | 1 << self.out.index;
        if let Some(s) = &self.inn {
            bits |= 1 << s.index;
        }
        self.regs.write32(INTCTL, bits);
    }

    /// Acknowledges the streams that reported.
    pub fn acknowledge(&self) {
        let fired = self.regs.read32(INTSTS).unwrap_or(0) & 0x3fff_ffff;
        if fired == 0x3fff_ffff {
            return;
        }
        for n in (0..30).filter(|n| fired & 1 << n != 0) {
            self.regs.write8(0x80 + n * 0x20 + 3, BCIS);
        }
    }

    /// Starts or stops the output stream.
    pub fn play(&mut self, on: bool) {
        if on {
            self.out.start(&self.regs, TAG_OUT);
        } else {
            self.out.stop(&self.regs);
        }
    }

    /// Starts or stops the input stream, if the codec has a way in.
    pub fn record(&mut self, on: bool) {
        match self.inn.as_mut() {
            Some(s) if on => s.start(&self.regs, TAG_IN),
            Some(s) => s.stop(&self.regs),
            None => {}
        }
    }

    /// Output: clears what the card played and says how much may be queued now.
    pub fn out_room(&mut self) -> usize {
        let lpib = self.regs.read32(self.out.sd + 4).unwrap_or(0);
        let (from, passed) = self.out.pos.advance(lpib);
        self.out.zero(from, passed);
        if let Some(at) = self.out.pos.behind() {
            self.out.zero(at, LEAD as usize);
        }
        self.out.pos.room()
    }

    /// Output: queues `data` (whole frames, at most [`Controller::out_room`]).
    pub fn out_write(&mut self, data: &[u8]) {
        let s = &mut self.out;
        let mut done = 0;
        for (at, n) in pieces(s.pos.at(), data.len()) {
            s.ring.write_bytes(at, &data[done..done + n]);
            done += n;
        }
        s.pos.sw += data.len() as u64;
    }

    /// Input: reads what the card recorded into `out` (whole frames); the bytes read.
    pub fn in_read(&mut self, out: &mut [u8]) -> usize {
        let Some(s) = self.inn.as_mut() else { return 0 };
        let lpib = self.regs.read32(s.sd + 4).unwrap_or(0);
        s.pos.advance(lpib);
        let n = s.pos.ready().min(out.len()) & !3;
        let mut done = 0;
        for (at, k) in pieces(s.pos.at(), n) {
            s.ring.read_bytes(at, &mut out[done..done + k]);
            done += k;
        }
        s.pos.sw += n as u64;
        n
    }
}

/// Stops what a previous driver process may have left running before the reset (section 4.2.2:
/// the DMA engines are stopped before CRST is cleared): every stream's RUN bit, the command rings
/// and the DMA position buffer.
fn quiesce(r: &Registers) {
    let gcap = r.read16(GCAP).unwrap_or(0);
    let streams = ((gcap >> 8) & 0xf) + ((gcap >> 12) & 0xf) + ((gcap >> 3) & 0x1f);
    for n in 0..streams as usize {
        let ctl = 0x80 + n * 0x20;
        r.write8(ctl, r.read8(ctl).unwrap_or(0) & !0b10);
    }
    r.write8(CORBCTL, 0);
    r.write8(RIRBCTL, 0);
    r.write32(DPLBASE, 0);
    for n in 0..streams as usize {
        let ctl = 0x80 + n * 0x20;
        wait(10, || r.read8(ctl).unwrap_or(0) & 0b10 == 0);
    }
    wait(20, || {
        r.read8(CORBCTL).unwrap_or(0) & 2 == 0 && r.read8(RIRBCTL).unwrap_or(0) & 2 == 0
    });
}

/// Controller reset (section 4.2.2): CRST 0, then 1; codecs need 521 µs after it.
fn reset(r: &Registers) -> io::Result<()> {
    r.write32(INTCTL, 0);
    r.write32(GCTL, r.read32(GCTL).unwrap_or(0) & !1);
    if !wait(100, || r.read32(GCTL).unwrap_or(1) & 1 == 0) {
        return Err(untrusted("ruecksetzen haengt"));
    }
    std::thread::sleep(Duration::from_micros(200));
    r.write32(GCTL, r.read32(GCTL).unwrap_or(0) | 1);
    if !wait(100, || r.read32(GCTL).unwrap_or(0) & 1 != 0) {
        return Err(untrusted("controller kommt nicht aus dem ruecksetzen"));
    }
    std::thread::sleep(Duration::from_millis(2));
    r.write32(GCTL, r.read32(GCTL).unwrap_or(1) | UNSOL);
    Ok(())
}

impl<'a> Stream<'a> {
    fn new(dev: &'a Device, sd: usize, index: usize, wide: bool) -> io::Result<Stream<'a>> {
        let bdl = dev.dma(1)?;
        let ring = dev.dma(RING_PAGES)?;
        if !wide && ring.device_address(RING) > 1 << 32 {
            return Err(untrusted("nur 32-bit-adressen, ring liegt darueber"));
        }
        Ok(Stream {
            sd,
            index,
            bdl,
            ring,
            pos: Pos::default(),
        })
    }

    /// Stops the stream, sets it up as a ring with an interrupt per part and lets it run.
    fn start(&mut self, r: &Registers, tag: u8) {
        let sd = self.sd;
        self.stop(r);
        r.write8(sd, 1);
        wait(20, || r.read8(sd).unwrap_or(0) & 1 != 0);
        r.write8(sd, 0);
        wait(20, || r.read8(sd).unwrap_or(1) & 1 == 0);
        let part = RING / ENTRIES;
        for i in 0..ENTRIES {
            self.bdl.write64(i * 16, self.ring.device_address(i * part));
            self.bdl.write64(i * 16 + 8, part as u64 | 1 << 32);
        }
        self.zero(0, RING);
        let list = self.bdl.device_address(0);
        r.write32(sd + 0x18, list as u32);
        r.write32(sd + 0x1c, (list >> 32) as u32);
        r.write32(sd + 0x08, RING as u32);
        r.write16(sd + 0x0c, (ENTRIES - 1) as u16);
        r.write16(sd + 0x12, FORMAT);
        r.write8(sd + 2, tag << 4);
        r.write8(sd + 3, 0x1c);
        r.write8(sd, 2 | IOCE);
        self.pos = Pos::default();
    }

    fn stop(&self, r: &Registers) {
        r.write8(self.sd, r.read8(self.sd).unwrap_or(0) & !2);
        wait(20, || r.read8(self.sd).unwrap_or(0) & 2 == 0);
    }

    fn zero(&self, at: usize, n: usize) {
        const ZERO: [u8; 4096] = [0; 4096];
        for (at, k) in pieces(at, n.min(RING)) {
            for off in (0..k).step_by(4096) {
                let len = (k - off).min(4096);
                self.ring.write_bytes(at + off, &ZERO[..len]);
            }
        }
    }
}
