//! Realtek RTL8168/8111 and RTL8169/8101 (and their clones) driven by this process through the
//! device handle: the register sequence of the kernel driver `gen-rtl8168` (reset, MAC, one receive
//! and one transmit ring of 128 descriptors with 2 KiB buffers, auto-negotiation), woken by the
//! card's MSI (the PCI-only RTL8169 by its line interrupt). The card's DMA reaches only the rings
//! and buffers below (its own IOMMU domain); every receive descriptor is checked by
//! `ultar_ringe::rtl8169::einordnen` (one buffer, no error, length inside) before a byte goes on.
//! QEMU has no model of this card: proven by host tests of the rules only, not on a card.

use std::io;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Device, DmaBuffer, Registers, NET_PENDING};
use ultar_netztreiber::sendable;
use ultar_netztreiber::sendewache::{finished, RingWatch};
use ultar_ringe::e1000::Empfang;
use ultar_ringe::rtl8169::{einordnen, EOR, FS, LS, OWN};

/// The cards of the kernel driver `gen-rtl8168`.
pub const DEVICES: &[(u16, u16)] = &[
    (0x10ec, 0x8136),
    (0x10ec, 0x8161),
    (0x10ec, 0x8167),
    (0x10ec, 0x8168),
    (0x10ec, 0x8169),
    (0x1186, 0x4300),
    (0x1186, 0x4302),
    (0x1259, 0xc107),
    (0x1737, 0x1032),
    (0x16ec, 0x0116),
];
/// Classic PCI cards (C+ mode needs PCI multiple read/write and, for buffers above 4 GiB, DAC).
const PCI_ONLY: &[u16] = &[0x8167, 0x8169, 0x4300, 0x4302, 0xc107, 0x1032, 0x0116];

const IDR0: usize = 0x00;
const MAR0: usize = 0x08;
const TNPDS: usize = 0x20;
const THPDS: usize = 0x28;
const CHIPCMD: usize = 0x37;
const TPPOLL: usize = 0x38;
const IMR: usize = 0x3c;
const ISR: usize = 0x3e;
const TCR: usize = 0x40;
const RCR: usize = 0x44;
const CR9346: usize = 0x50;
const PHYAR: usize = 0x60;
const PHYSTATUS: usize = 0x6c;
const RMS: usize = 0xda;
const CPCR: usize = 0xe0;
const RDSAR: usize = 0xe4;
const MTPS: usize = 0xec;
const CMD_RST: u8 = 1 << 4;
const CMD_RE: u8 = 1 << 3;
const CMD_TE: u8 = 1 << 2;
const NPQ: u8 = 1 << 6;
const CP_MULRW: u16 = 1 << 3;
const CP_DAC: u16 = 1 << 4;
const CP_RXCHK: u16 = 1 << 5;
const CP_RXVLAN: u16 = 1 << 6;
const PS_LINK: u8 = 1 << 1;
/// ROK, RER, TOK, TER, receive descriptors used up, link change, FIFO overflow.
const CAUSES: u16 = 0x007f;
/// Descriptors per ring, bytes per buffer.
const N: usize = 128;
const BUF: usize = 2048;
const MAX_TX: usize = 1518;
const MIN_FRAME: usize = 60;

/// Speed in Mbit/s from the PHY status register.
pub fn speed(ps: u8) -> u32 {
    if ps & 1 << 4 != 0 {
        1000
    } else if ps & 1 << 3 != 0 {
        100
    } else {
        10
    }
}

/// `opts1` of receive descriptor `i` handed (back) to the card.
pub fn rx_opts(i: usize) -> u32 {
    OWN | if i == N - 1 { EOR } else { 0 } | BUF as u32
}

/// `opts1` of transmit descriptor `i` for a frame of `len` bytes.
pub fn tx_opts(i: usize, len: usize) -> u32 {
    OWN | if i == N - 1 { EOR } else { 0 } | FS | LS | len.max(MIN_FRAME) as u32
}

pub struct Card<'a> {
    dev: &'a Device,
    m: Registers,
    pub mac: [u8; 6],
    /// One page: 128 receive descriptors; one page: 128 transmit descriptors (+ the empty
    /// high-priority ring after them); the buffers.
    rx_ring: DmaBuffer<'a>,
    tx_ring: DmaBuffer<'a>,
    rx_bufs: DmaBuffer<'a>,
    tx_bufs: DmaBuffer<'a>,
    rx_next: usize,
    tx_next: usize,
    link: (bool, u32),
    pub frames_in: u64,
    pub frames_out: u64,
    watch: SendWatch,
    pub dropped: u64,
}

/// What tells that the card stopped sending.
struct SendWatch {
    sending: RingWatch,
    full: RingWatch,
    /// The last look at the send ring found the next descriptor in the card's hands.
    blocked: bool,
}

/// The card's register window: the first memory BAR of at least 256 bytes.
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
    fn w64(&self, o: usize, v: u64) {
        self.w32(o, v as u32);
        self.w32(o + 4, (v >> 32) as u32);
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

    /// Reset, MAC, rings, receive and transmit settings, interrupt – as `gen-rtl8168` in `probe`.
    pub fn open(dev: &'a Device, device: u16) -> io::Result<Card<'a>> {
        dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b110)?;
        let m = registers(dev)?;
        let mut card = Card {
            dev,
            m,
            mac: [0; 6],
            rx_ring: dev.dma(1)?,
            tx_ring: dev.dma(1)?,
            rx_bufs: dev.dma(N * BUF / 4096)?,
            tx_bufs: dev.dma(N * BUF / 4096)?,
            rx_next: 0,
            tx_next: 0,
            link: (false, 0),
            frames_in: 0,
            frames_out: 0,
            watch: SendWatch {
                sending: RingWatch::sending(),
                full: RingWatch::full(),
                blocked: false,
            },
            dropped: 0,
        };
        if card.r32(IDR0) == u32::MAX && card.r32(TCR) == u32::MAX {
            return Err(io::Error::other(
                "geraet antwortet nicht (register lesen 0xff)",
            ));
        }
        let high = [&card.rx_ring, &card.tx_ring, &card.rx_bufs, &card.tx_bufs]
            .iter()
            .any(|b| b.device_address(0) + b.len() as u64 > 1 << 32);
        if high && device == 0x8136 {
            return Err(io::Error::other(
                "puffer ueber 4 GiB, die RTL8101-reihe adressiert nur 32 bit",
            ));
        }
        card.reset()?;
        card.rings();
        card.program(PCI_ONLY.contains(&device), high);
        // MSI where the card has it (PCIe), else its line
        dev.interrupt_msi().or_else(|_| dev.interrupt_line())?;
        card.w16(ISR, 0xffff);
        card.w16(IMR, CAUSES);
        if card.r8(PHYSTATUS) & PS_LINK == 0 {
            card.w32(PHYAR, 0x8000_0000 | 1 << 12 | 1 << 9);
        }
        Ok(card)
    }

    /// Reset, then the MAC address the card holds (refused when it is a group or zero address).
    fn reset(&mut self) -> io::Result<()> {
        self.w16(IMR, 0);
        self.w16(ISR, 0xffff);
        self.w8(CHIPCMD, CMD_RST);
        if !self.until(1000, |c| c.r8(CHIPCMD) & CMD_RST == 0) {
            return Err(io::Error::other("ruecksetzen haengt"));
        }
        let (lo, hi) = (self.r32(IDR0), self.r32(IDR0 + 4));
        self.mac = [
            lo as u8,
            (lo >> 8) as u8,
            (lo >> 16) as u8,
            (lo >> 24) as u8,
            hi as u8,
            (hi >> 8) as u8,
        ];
        if self.mac[0] & 1 != 0 || self.mac == [0; 6] {
            return Err(io::Error::other(format!(
                "keine brauchbare MAC-Adresse ({:02x?})",
                self.mac
            )));
        }
        Ok(())
    }

    fn rings(&self) {
        for i in 0..N {
            let buf = self.rx_bufs.device_address(i * BUF);
            self.rx_ring.write32(i * 16 + 4, 0);
            self.rx_ring.write64(i * 16 + 8, buf);
            self.rx_ring.write32(i * 16, rx_opts(i));
            self.tx_ring
                .write32(i * 16, if i == N - 1 { EOR } else { 0 });
            self.tx_ring.write32(i * 16 + 4, 0);
            self.tx_ring.write64(i * 16 + 8, 0);
        }
        // the high-priority ring: one empty descriptor that ends it
        self.tx_ring.write32(N * 16, EOR);
    }

    fn program(&self, pci: bool, high: bool) {
        self.w8(CR9346, 0xc0);
        let mut cp = self.r16(CPCR) & !(CP_RXCHK | CP_RXVLAN);
        if pci {
            cp |= CP_MULRW | if high { CP_DAC } else { 0 };
        }
        self.w16(CPCR, cp);
        let _ = self.r16(CPCR);
        self.w8(CHIPCMD, CMD_RE | CMD_TE);
        self.w16(RMS, BUF as u16);
        self.w8(MTPS, 0x3b);
        self.w64(TNPDS, self.tx_ring.device_address(0));
        self.w64(THPDS, self.tx_ring.device_address(N * 16));
        self.w64(RDSAR, self.rx_ring.device_address(0));
        // standard gap, unlimited DMA burst; own address, broadcast, groups
        self.w32(TCR, 3 << 24 | 7 << 8);
        self.w32(RCR, 1 << 1 | 1 << 2 | 1 << 3 | 7 << 8 | 7 << 13);
        self.w32(MAR0, u32::MAX);
        self.w32(MAR0 + 4, u32::MAX);
        self.w8(CR9346, 0);
    }

    /// Frames the card finished go to the kernel; their descriptors back to the card.
    fn receive(&mut self) -> io::Result<()> {
        let mut frames: Vec<Vec<u8>> = Vec::new();
        while frames.len() < 64 {
            let i = self.rx_next;
            let n = match einordnen(self.rx_ring.read32(i * 16).unwrap_or(OWN), BUF) {
                Empfang::Leer => break,
                Empfang::Rahmen(len) => len,
                Empfang::Verwerfen => {
                    self.dropped += 1;
                    0
                }
            };
            if n > 0 {
                let mut f = vec![0u8; n];
                if self.rx_bufs.read_bytes(i * BUF, &mut f) {
                    frames.push(f);
                }
            }
            self.rx_ring.write32(i * 16 + 4, 0);
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            self.rx_ring.write32(i * 16, rx_opts(i));
            self.rx_next = (i + 1) % N;
        }
        let count = frames.len();
        for (k, f) in frames.iter().enumerate() {
            self.dev.net_deliver(f, k + 1 != count)?;
        }
        self.frames_in += count as u64;
        Ok(())
    }

    /// Frames the kernel wants sent, while the next descriptor is free.
    fn send(&mut self) -> io::Result<()> {
        let mut frame = [0u8; BUF];
        let mut sent = false;
        self.watch.blocked = false;
        loop {
            let i = self.tx_next;
            if self.tx_ring.read32(i * 16).unwrap_or(OWN) & OWN != 0 {
                self.watch.blocked = true;
                break; // the card still owns it
            }
            let Some(n) = self.dev.net_fetch(&mut frame)? else {
                break;
            };
            if !sendable(n) || n > MAX_TX {
                continue;
            }
            // a short frame is padded with zeros, never with what the buffer held before
            let len = n.max(MIN_FRAME);
            frame[n..len].fill(0);
            self.tx_bufs.write_bytes(i * BUF, &frame[..len]);
            self.tx_ring.write32(i * 16 + 4, 0);
            self.tx_ring
                .write64(i * 16 + 8, self.tx_bufs.device_address(i * BUF));
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            self.tx_ring.write32(i * 16, tx_opts(i, len));
            self.tx_next = (i + 1) % N;
            self.frames_out += 1;
            sent = true;
        }
        if sent {
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            self.w8(TPPOLL, NPQ);
        }
        Ok(())
    }

    fn check_link(&mut self) -> io::Result<()> {
        let ps = self.r8(PHYSTATUS);
        let now = (
            ps & PS_LINK != 0,
            if ps & PS_LINK != 0 { speed(ps) } else { 0 },
        );
        if now != self.link {
            self.link = now;
            self.dev.net_link(now.0, now.1)?;
            ultar_hal_pci::meldung!(
                "netztreiber: rtl8168 verbindung {}",
                if now.0 {
                    format!("da ({} Mbit/s)", now.1)
                } else {
                    "weg".into()
                }
            );
        }
        Ok(())
    }

    /// The driver's loop: wake on the card's interrupt or on frames to send.
    pub fn run(&mut self) -> io::Result<()> {
        self.check_link()?;
        loop {
            let mask = self.dev.wait()?;
            if mask & 1 != 0 {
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
                let slot = |i: usize| self.tx_ring.read32(i * 16).unwrap_or(OWN) & OWN == 0;
                let done = |n| finished(n, sent, N, slot);
                let up = self.link.0;
                self.watch.sending.look(up, sent, done, Instant::now())?;
                let blocked = up && self.watch.blocked;
                self.watch.full.blocked(blocked, sent, Instant::now())?;
            }
        }
    }

    /// The card stops: no receive, no send, no interrupts (the kernel resets it when the handle goes).
    pub fn stop(&self) {
        self.w16(IMR, 0);
        self.w8(CHIPCMD, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptors_and_speed_are_as_the_kernel_driver_writes_them() {
        assert_eq!(rx_opts(0), OWN | 2048);
        assert_eq!(rx_opts(N - 1), OWN | EOR | 2048);
        assert_eq!(tx_opts(3, 42), OWN | FS | LS | 60);
        assert_eq!(tx_opts(N - 1, 1514), OWN | EOR | FS | LS | 1514);
        assert_eq!(
            (speed(1 << 4 | 2), speed(1 << 3 | 2), speed(2)),
            (1000, 100, 10)
        );
        assert!(PCI_ONLY.iter().all(|p| DEVICES.iter().any(|d| d.1 == *p)));
    }
}
