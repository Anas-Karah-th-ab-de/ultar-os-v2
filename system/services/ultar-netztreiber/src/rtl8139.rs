//! Realtek RTL8139 (and its clones) driven by this process through the device handle: the register
//! sequence of the kernel driver `gen-rtl8139` (reset, receive ring of 8 KiB, the four transmit
//! slots), woken by the card's line interrupt (it has no MSI; `Device::interrupt_line`). Its
//! registers are a 256-byte memory BAR: the kernel maps that page only where no other device's
//! registers share it. The card's DMA reaches only the two buffers below (its own IOMMU domain) and
//! addresses 32 bits: buffers above 4 GiB end the driver. Every head in the receive ring is checked
//! by `rtl8139::head` before a byte goes on.

use std::io;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Device, DmaBuffer, Registers, NET_PENDING};
use ultar_netztreiber::rtl8139::{self, Head, RX_PAGES, TX_BUF, TX_SLOTS};
use ultar_netztreiber::sendable;
use ultar_netztreiber::sendewache::{finished, RingWatch};

const IDR0: usize = 0x00;
const MAR0: usize = 0x08;
const TSD0: usize = 0x10;
const TSAD0: usize = 0x20;
const RBSTART: usize = 0x30;
const CR: usize = 0x37;
const CAPR: usize = 0x38;
const IMR: usize = 0x3c;
const ISR: usize = 0x3e;
const TCR: usize = 0x40;
const RCR: usize = 0x44;
const MPC: usize = 0x4c;
const CR9346: usize = 0x50;
const CONFIG1: usize = 0x52;
const MSR: usize = 0x58;
const BMCR: usize = 0x62;
const BMSR: usize = 0x64;
const CR_RST: u8 = 1 << 4;
const CR_RE: u8 = 1 << 3;
const CR_TE: u8 = 1 << 2;
const CR_BUFE: u8 = 1;
/// ROK, RER, TOK, TER, RX overflow, link change / packet underrun, FIFO overflow.
const CAUSES: u16 = 0x007f;
/// Shortest frame on the wire without its checksum.
const MIN_FRAME: usize = 60;

/// The card, bound and set up.
pub struct Card<'a> {
    dev: &'a Device,
    m: Registers,
    pub mac: [u8; 6],
    rx: DmaBuffer<'a>,
    tx: DmaBuffer<'a>,
    /// Read position in the ring (head of the next frame).
    cur: usize,
    tx_next: usize,
    tx_busy: [bool; TX_SLOTS],
    link: (bool, u32),
    pub restarts: u64,
    pub frames_in: u64,
    pub frames_out: u64,
    watch: RingWatch,
}

/// The card's memory BAR: 256 bytes (a page of its own), or a larger one where a clone has it.
fn registers(dev: &Device) -> io::Result<Registers> {
    let info = dev.info()?;
    let (i, bar) = info
        .bars
        .iter()
        .enumerate()
        .find(|(_, b)| !b.io && b.size >= 0x100)
        .ok_or_else(|| io::Error::other("kein speicher-BAR"))?;
    if bar.size < 4096 {
        dev.map_small_bar(i)
    } else {
        dev.map_bar(i, 0, 0x100)
    }
}

impl<'a> Card<'a> {
    fn r8(&self, o: usize) -> u8 {
        self.m.read8(o).unwrap_or(u8::MAX)
    }
    fn r16(&self, o: usize) -> u16 {
        self.m.read16(o).unwrap_or(u16::MAX)
    }
    fn r32(&self, o: usize) -> u32 {
        self.m.read32(o).unwrap_or(u32::MAX)
    }
    fn w8(&self, o: usize, v: u8) {
        let _ = self.m.write8(o, v);
    }
    fn w16(&self, o: usize, v: u16) {
        let _ = self.m.write16(o, v);
    }
    fn w32(&self, o: usize, v: u32) {
        let _ = self.m.write32(o, v);
    }

    fn until(&self, ms: u64, mut f: impl FnMut(&Self) -> bool) -> bool {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            if f(self) {
                return true;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        f(self)
    }

    /// Reset, address, ring, slots, line interrupt – as the kernel driver did it in `probe`.
    pub fn open(dev: &'a Device) -> io::Result<Card<'a>> {
        dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b110)?;
        let m = registers(dev)?;
        let rx = dev.dma(RX_PAGES)?;
        let tx = dev.dma(TX_SLOTS * TX_BUF / 4096)?;
        if !rtl8139::below_4g(rx.device_address(0), rx.len())
            || !rtl8139::below_4g(tx.device_address(0), tx.len())
        {
            return Err(io::Error::other(
                "puffer ueber 4 GiB, die karte adressiert nur 32 bit",
            ));
        }
        let mut card = Card {
            dev,
            m,
            mac: [0; 6],
            rx,
            tx,
            cur: 0,
            tx_next: 0,
            tx_busy: [false; TX_SLOTS],
            link: (false, 0),
            restarts: 0,
            frames_in: 0,
            frames_out: 0,
            watch: RingWatch::sending(),
        };
        if card.r32(IDR0) == u32::MAX && card.r32(TCR) == u32::MAX {
            return Err(io::Error::other(
                "geraet antwortet nicht (register lesen 0xff)",
            ));
        }
        card.reset()?;
        card.mac = rtl8139::mac(card.r32(IDR0), card.r32(IDR0 + 4))
            .ok_or_else(|| io::Error::other("keine brauchbare MAC-Adresse"))?;
        card.start();
        dev.interrupt_line()?;
        let _ = card.r16(ISR);
        card.w16(ISR, u16::MAX);
        card.w16(IMR, CAUSES);
        card.link = rtl8139::link(card.r16(BMSR), card.r8(MSR));
        Ok(card)
    }

    fn reset(&self) -> io::Result<()> {
        // out of power saving (LWAKE/LWPTN off)
        self.w8(CONFIG1, 0);
        self.w8(CR, CR_RST);
        if !self.until(500, |c| c.r8(CR) & CR_RST == 0) {
            return Err(io::Error::other("ruecksetzen haengt"));
        }
        Ok(())
    }

    /// Slots, ring and transmit settings (configuration registers unlocked meanwhile), then
    /// auto-negotiation again.
    fn start(&self) {
        self.w8(CR9346, 0xc0);
        self.w16(IMR, 0);
        self.w16(ISR, u16::MAX);
        self.w32(MAR0, u32::MAX);
        self.w32(MAR0 + 4, u32::MAX);
        for i in 0..TX_SLOTS {
            self.w32(TSAD0 + i * 4, self.tx.device_address(i * TX_BUF) as u32);
        }
        self.w8(CR, CR_RE | CR_TE);
        self.rx_on();
        // standard gap (IFG 96 bit), DMA burst 1024 bytes, checksum appended
        self.w32(TCR, 3 << 24 | 6 << 8);
        self.w8(CR9346, 0);
        self.w16(BMCR, 1 << 12 | 1 << 9);
    }

    /// The receiver on: ring, own address + broadcast + groups (MAR), WRAP, unlimited DMA burst.
    fn rx_on(&self) {
        self.w32(RBSTART, self.rx.device_address(0) as u32);
        self.w32(RCR, 1 << 1 | 1 << 2 | 1 << 3 | 1 << 7 | 7 << 8 | 7 << 13);
        self.w16(CAPR, rtl8139::capr(0));
        self.w32(MPC, 0);
    }

    /// After an unusable head the next frame's place is unknown: start the ring again.
    fn rx_restart(&mut self) {
        self.w8(CR, CR_TE);
        self.w8(CR, CR_RE | CR_TE);
        self.rx_on();
        self.cur = 0;
        self.restarts += 1;
        if self.restarts.is_power_of_two() {
            ultar_hal_pci::meldung!(
                "netztreiber: rtl8139 empfang neu gestartet ({}x, unbrauchbarer kopf)",
                self.restarts
            );
        }
    }

    /// Frames of the ring go to the kernel; CAPR tells the card what is free again.
    fn receive(&mut self) -> io::Result<()> {
        let mut frames: Vec<Vec<u8>> = Vec::new();
        while self.r8(CR) & CR_BUFE == 0 && frames.len() < 64 {
            let status = self.rx.read16(self.cur).unwrap_or(0);
            let len = self.rx.read16(self.cur + 2).unwrap_or(0);
            match rtl8139::head(status, len) {
                Head::Wait => break,
                Head::Restart => {
                    self.rx_restart();
                    break;
                }
                Head::Frame { len, step } => {
                    let mut f = vec![0u8; len];
                    // with WRAP the frame runs on past the ring's end into the overhang
                    if self.rx.read_bytes(self.cur + 4, &mut f) {
                        frames.push(f);
                    }
                    self.cur = rtl8139::advance(self.cur, step);
                    self.w16(CAPR, rtl8139::capr(self.cur));
                }
            }
        }
        let count = frames.len();
        for (i, f) in frames.iter().enumerate() {
            self.dev.net_deliver(f, i + 1 != count)?;
        }
        self.frames_in += count as u64;
        Ok(())
    }

    /// Frames the kernel wants sent, while a slot is free (the card is done with it).
    fn send(&mut self) -> io::Result<()> {
        let mut frame = [0u8; TX_BUF];
        loop {
            let i = self.tx_next;
            let tsd = TSD0 + i * 4;
            if self.tx_busy[i] && !rtl8139::tx_done(self.r32(tsd)) {
                break; // the card still owns it
            }
            let Some(n) = self.dev.net_fetch(&mut frame)? else {
                break;
            };
            if !sendable(n) {
                continue;
            }
            // a short frame is padded with zeros, never with what the buffer held before
            let len = n.max(MIN_FRAME);
            frame[n..len].fill(0);
            self.tx.write_bytes(i * TX_BUF, &frame[..len]);
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            // length, early-transmit threshold 0 (whole frame); the write clears OWN and starts
            self.w32(tsd, len as u32);
            self.tx_busy[i] = true;
            self.tx_next = (i + 1) % TX_SLOTS;
            self.frames_out += 1;
        }
        Ok(())
    }

    /// The driver's loop: wake on the card's line or on frames to send.
    pub fn run(&mut self) -> io::Result<()> {
        self.dev.net_link(self.link.0, self.link.1)?;
        loop {
            let mask = self.dev.wait()?;
            if mask & 1 != 0 {
                // what is pending, cleared before the work (write 1 to clear): what comes during
                // the work raises the line again
                let isr = self.r16(ISR);
                if isr == u16::MAX && self.r32(TCR) == u32::MAX {
                    return Err(io::Error::other(
                        "geraet nicht vertrauenswuerdig: register lesen 0xff (karte weg?)",
                    ));
                }
                self.w16(ISR, isr);
                self.check_link()?;
                self.receive()?;
            }
            if mask & (NET_PENDING | 1) != 0 {
                self.send()?;
                let sent = self.frames_out;
                let free: [bool; TX_SLOTS] =
                    std::array::from_fn(|i| rtl8139::tx_done(self.r32(TSD0 + i * 4)));
                let done = |n| finished(n, sent, TX_SLOTS, |i| free[i]);
                self.watch.look(self.link.0, sent, done, Instant::now())?;
            }
        }
    }

    fn check_link(&mut self) -> io::Result<()> {
        let now = rtl8139::link(self.r16(BMSR), self.r8(MSR));
        if now != self.link {
            self.link = now;
            self.dev.net_link(now.0, now.1)?;
            ultar_hal_pci::meldung!(
                "netztreiber: verbindung {}",
                if now.0 {
                    format!("da ({} Mbit/s)", now.1)
                } else {
                    "weg".into()
                }
            );
        }
        Ok(())
    }

    /// The card stops: no receive, no send, no interrupts (the kernel resets it when the handle goes).
    pub fn stop(&self) {
        self.w16(IMR, 0);
        self.w8(CR, 0);
    }
}
