//! Intel E610 (10GBASE-T) and the older ixgbe cards (82599, X540, X550, X552, X553) driven by this
//! process through the device handle: the register sequence of the kernel driver `gen-ixgbe` (reset,
//! receive address 0, legacy descriptor rings, MSI-X entry 0 for receive queue 0). The E610 reports
//! its link through the firmware's Admin Command Interface, the older cards in the LINKS register. The card's DMA reaches only
//! the four buffers below (its own IOMMU domain); what it reports in a receive descriptor is checked by
//! `e610::RxCheck` (the rules of the kernel's `ultar_ringe::e1000::Rx`) before a byte goes to the kernel.

use std::io;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Device, DmaBuffer, Registers, NET_PENDING};
use ultar_netztreiber::e610::{self, Rx, RxCheck, BUF, LINK_LEN, RING};
use ultar_netztreiber::sendable;
use ultar_netztreiber::sendewache::{finished, RingWatch};

const CTRL: usize = 0x00000;
const STATUS: usize = 0x00008;
const CTRL_EXT: usize = 0x00018;
const EICR: usize = 0x00800;
const EIAC: usize = 0x00810;
const EITR0: usize = 0x00820;
const EIMS: usize = 0x00880;
const EIMC: usize = 0x00888;
const EIAM: usize = 0x00890;
const GPIE: usize = 0x00898;
const IVAR0: usize = 0x00900;
const EIMC_EX0: usize = 0x00ab0;
const EIMC_EX1: usize = 0x00ab4;
const RDBAL: usize = 0x01000;
const RDBAH: usize = 0x01004;
const RDLEN: usize = 0x01008;
const RDH: usize = 0x01010;
const RDT: usize = 0x01018;
const RXDCTL: usize = 0x01028;
const SRRCTL: usize = 0x02100;
const RDRXCTL: usize = 0x02f00;
const RXCTRL: usize = 0x03000;
const HLREG0: usize = 0x04240;
const LINKS: usize = 0x042a4;
const DMATXCTL: usize = 0x04a80;
const FCTRL: usize = 0x05080;
const MTA: usize = 0x05200;
const TDBAL: usize = 0x06000;
const TDBAH: usize = 0x06004;
const TDLEN: usize = 0x06008;
const TDH: usize = 0x06010;
const TDT: usize = 0x06018;
const TXDCTL: usize = 0x06028;
const EEC: usize = 0x10010;
const RAL0: usize = 0x0a200;
const RAH0: usize = 0x0a204;
const PF_HICR: usize = 0x82048;
const HICR_EN: u32 = 1;
const HICR_C: u32 = 1 << 1;
const HICR_SV: u32 = 1 << 2;
const HICR_EV: u32 = 1 << 3;
/// Bytes of BAR 0 this driver maps (the ACI registers end at 0x85020 + 32).
const MAP: usize = 0x86000;

fn hida(i: usize) -> usize {
    0x85000 + i * 4
}
fn hida2(i: usize) -> usize {
    0x85020 + i * 4
}
fn hiba(i: usize) -> usize {
    0x84000 + i * 4
}

/// How the card reports its link.
pub enum Kind {
    /// E610: the firmware answers over ACI; its version (or why it did not answer).
    Aci(String),
    /// 82599, X540, X550, X552, X553: the LINKS register.
    Links,
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Kind::Aci(firmware) => f.write_str(firmware),
            Kind::Links => f.write_str("verbindung ueber LINKS"),
        }
    }
}

fn untrusted(what: &str) -> io::Error {
    io::Error::other(format!("geraet nicht vertrauenswuerdig: {what}"))
}

/// The card, bound and set up.
pub struct Card<'a> {
    dev: &'a Device,
    m: Registers,
    pub mac: [u8; 6],
    rx_ring: DmaBuffer<'a>,
    rx_bufs: DmaBuffer<'a>,
    tx_ring: DmaBuffer<'a>,
    tx_bufs: DmaBuffer<'a>,
    rx_next: usize,
    rx_check: RxCheck,
    tx_next: usize,
    link: (bool, u32),
    link_asked: Instant,
    pub frames_in: u64,
    pub frames_out: u64,
    watch: RingWatch,
    full_watch: RingWatch,
    /// The last look at the send ring found the next descriptor in the card's hands.
    blocked: bool,
    rx_watch: RingWatch,
    /// Receive descriptors taken so far.
    rx_taken: u64,
    pub kind: Kind,
}

impl<'a> Card<'a> {
    fn r(&self, o: usize) -> u32 {
        self.m.read32(o).unwrap_or(u32::MAX)
    }
    fn w(&self, o: usize, v: u32) {
        let _ = self.m.write32(o, v);
    }

    fn until(&self, ms: u64, mut f: impl FnMut(&Self) -> bool) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            if f(self) {
                return true;
            }
            std::hint::spin_loop();
        }
        f(self)
    }

    /// Reset, rings, interrupts, link – as the kernel driver did it in `probe`. `device`: the device
    /// id (an E610 is asked over ACI, every other card reads LINKS).
    pub fn open(dev: &'a Device, device: u16) -> io::Result<Card<'a>> {
        // memory decoding and bus mastering (the only command bits a process may set)
        dev.set_command(0b110)?;
        let m = dev.map_bar(0, 0, MAP)?;
        let page = |n| dev.dma(n);
        let mut card = Card {
            dev,
            m,
            mac: [0; 6],
            rx_ring: page(1)?,
            rx_bufs: page(RING * BUF / 4096)?,
            tx_ring: page(1)?,
            tx_bufs: page(RING * BUF / 4096)?,
            rx_next: 0,
            rx_check: RxCheck::default(),
            tx_next: 0,
            link: (false, 0),
            link_asked: Instant::now(),
            frames_in: 0,
            frames_out: 0,
            watch: RingWatch::sending(),
            full_watch: RingWatch::full(),
            blocked: false,
            rx_watch: RingWatch::receiving(),
            rx_taken: 0,
            kind: Kind::Links,
        };
        if card.r(STATUS) == u32::MAX {
            return Err(io::Error::other(
                "geraet antwortet nicht (BAR0 liest 0xffffffff)",
            ));
        }
        card.reset()?;
        card.mac = e610::mac(card.r(RAL0), card.r(RAH0))
            .ok_or_else(|| io::Error::other("keine MAC-Adresse im NVM"))?;
        card.w(RAH0, card.r(RAH0) & 0xffff | 1 << 31);
        for i in 0..128 {
            card.w(MTA + i * 4, 0);
        }
        // receive: strip CRC (HLREG0 and RDRXCTL alike), send CRC and padding, no loopback, broadcast
        card.w(RXCTRL, 0);
        card.w(HLREG0, (card.r(HLREG0) | 1 | 2 | 1 << 10) & !(1 << 15));
        card.w(RDRXCTL, card.r(RDRXCTL) | 2);
        card.w(FCTRL, (card.r(FCTRL) | 1 << 10) & !(1 << 8 | 1 << 9));
        card.rings()?;
        card.interrupts()?;
        if !e610::DEVICES.contains(&device) {
            // the older cards negotiate by themselves; the kernel driver waited up to 3 s as well
            card.until(3000, |c| c.ask_link_now().0);
            card.ask_link();
            return Ok(card);
        }
        card.start_aci();
        Ok(card)
    }

    /// E610: the firmware's version, and the link it may have set up already is kept (a restart would
    /// cut it for seconds); without one, negotiation is restarted.
    fn start_aci(&mut self) {
        self.kind = Kind::Aci(match self.aci(e610::GET_VER, [0; 4], None) {
            Ok(a) => {
                let (fw, api) = (a[6].to_le_bytes(), a[7].to_le_bytes());
                format!(
                    "firmware {}.{}.{} api {}.{}",
                    fw[1], fw[2], fw[3], api[1], api[2]
                )
            }
            Err(e) => e,
        });
        // the link the firmware may have set up already is kept (a restart would cut it for seconds)
        self.link = self.ask_link();
        if !self.link.0 {
            let _ = self.aci(e610::RESTART_AN, [0x06 << 16, 0, 0, 0], None);
            self.until(300, |c| c.ask_link_now().0);
        }
    }

    fn reset(&self) -> io::Result<()> {
        self.w(EIMC, 0x7fff_ffff);
        self.w(EIMC_EX0, u32::MAX);
        self.w(EIMC_EX1, u32::MAX);
        // stop DMA (GIO master disable), then reset (CTRL.RST)
        self.w(CTRL, self.r(CTRL) | 1 << 2);
        self.until(100, |c| c.r(STATUS) & 1 << 19 == 0);
        self.w(CTRL, self.r(CTRL) | 1 << 26);
        std::thread::sleep(Duration::from_millis(1));
        if !self.until(1000, |c| c.r(CTRL) & 1 << 26 == 0) {
            return Err(io::Error::other("ruecksetzen haengt"));
        }
        std::thread::sleep(Duration::from_millis(100));
        self.until(500, |c| c.r(EEC) & 1 << 9 != 0);
        self.w(EIMC, 0x7fff_ffff);
        self.w(EIMC_EX0, u32::MAX);
        self.w(EIMC_EX1, u32::MAX);
        let _ = self.r(EICR);
        // driver loaded (DRV_LOAD), snooping allowed (NS_DIS)
        self.w(CTRL_EXT, self.r(CTRL_EXT) | 1 << 28 | 1 << 16);
        Ok(())
    }

    fn rings(&self) -> io::Result<()> {
        for i in 0..RING {
            self.rx_ring
                .write64(i * 16, self.rx_bufs.device_address(i * BUF));
            self.rx_ring.write64(i * 16 + 8, 0);
        }
        let (lo, hi) = split(self.rx_ring.device_address(0));
        self.w(SRRCTL, (BUF / 1024) as u32 | 1 << 28);
        self.w(RDBAL, lo);
        self.w(RDBAH, hi);
        self.w(RDLEN, (RING * 16) as u32);
        self.w(RDH, 0);
        self.w(RDT, 0);
        self.w(RXDCTL, self.r(RXDCTL) | 1 << 25);
        if !self.until(50, |c| c.r(RXDCTL) & 1 << 25 != 0) {
            return Err(io::Error::other("empfangsring startet nicht"));
        }
        self.w(RDT, (RING - 1) as u32);
        self.w(RXCTRL, self.r(RXCTRL) | 1);
        let (lo, hi) = split(self.tx_ring.device_address(0));
        self.w(DMATXCTL, self.r(DMATXCTL) | 1);
        self.w(TDBAL, lo);
        self.w(TDBAH, hi);
        self.w(TDLEN, (RING * 16) as u32);
        self.w(TDH, 0);
        self.w(TDT, 0);
        self.w(TXDCTL, self.r(TXDCTL) | 1 << 25);
        if !self.until(50, |c| c.r(TXDCTL) & 1 << 25 != 0) {
            return Err(io::Error::other("sendering startet nicht"));
        }
        Ok(())
    }

    /// MSI-X entry 0 for receive queue 0: the kernel programs the entry (remapped, source checked);
    /// the card maps queue 0 to it, masks it itself when it fires (re-armed after each wake) and
    /// throttles it to about one per 200 µs.
    fn interrupts(&self) -> io::Result<()> {
        self.dev.interrupts(1)?;
        self.w(GPIE, 1 << 4 | 1 << 5 | 1 << 30 | 1 << 31);
        self.w(IVAR0, self.r(IVAR0) & !0xff | 0x80);
        self.w(EITR0, 100 << 3);
        self.w(EIAC, 1);
        self.w(EIAM, 1);
        self.w(EIMS, 1);
        Ok(())
    }

    /// One ACI command; `buf`: the answer buffer (filled by the firmware).
    fn aci(&self, op: u16, params: [u32; 4], buf: Option<&mut [u8]>) -> Result<[u32; 8], String> {
        let h = self.r(PF_HICR);
        if h & HICR_EN == 0 {
            return Err("ACI ausgeschaltet".into());
        }
        if h & HICR_C != 0 {
            return Err("ACI belegt".into());
        }
        let len = buf.as_ref().map_or(0, |b| b.len()).min(4096);
        for (i, v) in e610::descriptor(op, len, false, params).iter().enumerate() {
            self.w(hida(i), *v);
        }
        self.w(PF_HICR, (self.r(PF_HICR) | HICR_C) & !(HICR_SV | HICR_EV));
        self.until(1000, |c| {
            c.r(PF_HICR) & HICR_SV != 0 || c.r(PF_HICR) & HICR_C == 0
        });
        let mut h = self.r(PF_HICR);
        if h & HICR_SV != 0 && h & HICR_C != 0 {
            self.until(3000, |c| {
                c.r(PF_HICR) & HICR_EV != 0 || c.r(PF_HICR) & HICR_C == 0
            });
            h = self.r(PF_HICR);
        }
        if h & HICR_C != 0 {
            return Err(format!("ACI {op:#06x}: keine Antwort"));
        }
        let mut a = [0u32; 8];
        let at: fn(usize) -> usize = if h & HICR_SV != 0 {
            hida
        } else if h & HICR_EV != 0 {
            hida2
        } else {
            return Err(format!("ACI {op:#06x}: Antwort fehlt"));
        };
        for (i, v) in a.iter_mut().enumerate() {
            *v = self.r(at(i));
        }
        e610::answer_ok(op, &a)?;
        if let Some(b) = buf {
            if a[0] & 0x1000 != 0 {
                for (i, chunk) in b.chunks_mut(4).enumerate().take(len.div_ceil(4)) {
                    let v = self.r(hiba(i)).to_le_bytes();
                    chunk.copy_from_slice(&v[..chunk.len()]);
                }
            }
        }
        Ok(a)
    }

    fn ask_link_now(&self) -> (bool, u32) {
        if let Kind::Links = self.kind {
            return e610::links(self.r(LINKS));
        }
        let mut b = [0u8; LINK_LEN];
        match self.aci(e610::GET_LINK, [0; 4], Some(&mut b)) {
            Ok(_) => e610::link(&b),
            // no answer (busy, late) is no pulled cable: the last answer stays
            Err(_) => self.link,
        }
    }

    fn ask_link(&mut self) -> (bool, u32) {
        self.link = self.ask_link_now();
        self.link_asked = Instant::now();
        self.link
    }

    /// Frames the card received go to the kernel; their descriptors go back to the card.
    fn receive(&mut self) -> io::Result<()> {
        let mut frames: Vec<Vec<u8>> = Vec::new();
        let mut last = None;
        for _ in 0..RING {
            let d = self.rx_next * 16;
            let status = self.rx_ring.read8(d + 12).unwrap_or(0);
            let errors = self.rx_ring.read8(d + 13).unwrap_or(0xff);
            let len = self.rx_ring.read16(d + 8).unwrap_or(0);
            let n = match self.rx_check.classify(status, errors, len) {
                Rx::Empty => break,
                Rx::Frame(n) => n,
                Rx::Drop => 0,
            };
            if n >= 14 {
                let mut f = vec![0u8; n];
                if self.rx_bufs.read_bytes(self.rx_next * BUF, &mut f) {
                    frames.push(f);
                }
            }
            self.rx_ring
                .write64(d, self.rx_bufs.device_address(self.rx_next * BUF));
            self.rx_ring.write64(d + 8, 0);
            last = Some(self.rx_next);
            self.rx_next = (self.rx_next + 1) % RING;
            self.rx_taken += 1;
        }
        if let Some(i) = last {
            self.w(RDT, i as u32);
        }
        let count = frames.len();
        for (i, f) in frames.iter().enumerate() {
            self.dev.net_deliver(f, i + 1 != count)?;
        }
        self.frames_in += count as u64;
        Ok(())
    }

    /// Frames the kernel wants sent, while a descriptor is free (its last use done: DD).
    fn send(&mut self) -> io::Result<()> {
        let mut frame = [0u8; BUF];
        let mut sent = false;
        self.blocked = false;
        loop {
            let d = self.tx_next * 16;
            let used = self.tx_ring.read64(d + 8).unwrap_or(0) != 0;
            if used && self.tx_ring.read8(d + 12).unwrap_or(0) & 1 == 0 {
                self.blocked = true;
                break; // the card still owns it
            }
            let Some(n) = self.dev.net_fetch(&mut frame)? else {
                break;
            };
            if !sendable(n) {
                continue;
            }
            self.tx_bufs.write_bytes(self.tx_next * BUF, &frame[..n]);
            self.tx_ring
                .write64(d, self.tx_bufs.device_address(self.tx_next * BUF));
            self.tx_ring.write8(d + 12, 0);
            // legacy: length, CMD = EOP | IFCS | RS
            self.tx_ring
                .write64(d + 8, n.max(60) as u64 | (1u64 | 2 | 8) << 24);
            self.tx_next = (self.tx_next + 1) % RING;
            self.frames_out += 1;
            sent = true;
        }
        if sent {
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            self.w(TDT, self.tx_next as u32);
        }
        Ok(())
    }

    /// The driver's loop: wake on the card's message or on frames to send, the link every 2 s.
    pub fn run(&mut self) -> io::Result<()> {
        self.dev.net_link(self.link.0, self.link.1)?;
        loop {
            let mask = self.dev.wait()?;
            if self.r(STATUS) == u32::MAX {
                return Err(untrusted("register lesen 0xffffffff (karte weg?)"));
            }
            if self.link_asked.elapsed() >= Duration::from_secs(2) {
                let before = self.link;
                if self.ask_link() != before {
                    self.dev.net_link(self.link.0, self.link.1)?;
                    ultar_hal_pci::meldung!(
                        "netztreiber: verbindung {}",
                        if self.link.0 {
                            format!("da ({} Mbit/s)", self.link.1)
                        } else {
                            "weg".into()
                        }
                    );
                }
            }
            if mask & 1 != 0 {
                self.receive()?;
                self.w(EIMS, 1);
            }
            if mask & (NET_PENDING | 1) != 0 {
                self.send()?;
                let sent = self.frames_out;
                let slot = |i: usize| self.tx_ring.read8(i * 16 + 12).unwrap_or(0) & 1 != 0;
                let done = |n| finished(n, sent, RING, slot);
                self.watch.look(self.link.0, sent, done, Instant::now())?;
                self.full_watch
                    .blocked(self.link.0 && self.blocked, sent, Instant::now())?;
                // (also woken by a frame to send: a card out of step may raise no message any more)
                let ahead = self.r(RDH) as usize % RING != self.rx_next;
                self.rx_watch
                    .received(ahead, self.rx_taken, Instant::now())?;
            }
        }
    }

    /// The card stops: no DMA, no messages, driver unloaded (the kernel resets it when the handle goes).
    pub fn stop(&self) {
        self.w(EIMC, 0x7fff_ffff);
        self.w(RXCTRL, 0);
        self.w(CTRL_EXT, self.r(CTRL_EXT) & !(1 << 28));
        self.w(CTRL, self.r(CTRL) | 1 << 2);
    }
}

fn split(a: u64) -> (u32, u32) {
    (a as u32, (a >> 32) as u32)
}
