//! Intel e1000e family (82571–82574, 82583, I217–I219) and the older 8254x driven by this process
//! through the device handle: the register sequence of the kernel driver `gen-intel-eth` (reset,
//! receive address 0, legacy descriptor rings), but woken by the card's MSI instead of polled – one
//! interrupt scheme for the e1000e family (the PCH cards have no MSI-X). An 8254x has no MSI: it is
//! woken by its line interrupt, which the kernel watches for it (`Device::interrupt_line`); its NVM
//! read has the older layout. The igb family (82576, I350, I210/I211; `--igb`) has the same registers
//! for queue 0, but its receive buffer size is set in `SRRCTL` and both queues must be enabled
//! (`RXDCTL`/`TXDCTL`) before the tail moves. The card's DMA reaches only the four buffers
//! below (its own IOMMU domain); what it reports in a receive descriptor is checked by
//! `e610::RxCheck` (the rules of the kernel's `ultar_ringe::e1000::Rx`) before a byte goes on.

use std::io;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Device, DmaBuffer, Registers, NET_PENDING};
use ultar_netztreiber::e1000::{self, CAUSES, LSC};
use ultar_netztreiber::e610::{Rx, RxCheck, BUF, RING};
use ultar_netztreiber::sendable;
use ultar_netztreiber::sendewache::{finished, RingWatch};

const CTRL: usize = 0x0000;
const STATUS: usize = 0x0008;
const EERD: usize = 0x0014;
const MDIC: usize = 0x0020;
const ICR: usize = 0x00c0;
const ITR: usize = 0x00c4;
const IMS: usize = 0x00d0;
const IMC: usize = 0x00d8;
const RCTL: usize = 0x0100;
const TCTL: usize = 0x0400;
const TIPG: usize = 0x0410;
const RDBAL: usize = 0x2800;
const RDBAH: usize = 0x2804;
const RDLEN: usize = 0x2808;
const RDH: usize = 0x2810;
const RDT: usize = 0x2818;
const SRRCTL: usize = 0x280c;
const RXDCTL: usize = 0x2828;
const TDBAL: usize = 0x3800;
const TDBAH: usize = 0x3804;
const TDLEN: usize = 0x3808;
const TDH: usize = 0x3810;
const TDT: usize = 0x3818;
const TXDCTL: usize = 0x3828;
const MTA: usize = 0x5200;
const RAL: usize = 0x5400;
const RAH: usize = 0x5404;
/// Bytes of BAR 0 this driver maps (the receive address ends at 0x5408).
const MAP: usize = 0x6000;
/// Shortest frame on the wire without its checksum.
const MIN_FRAME: usize = 60;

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
    /// An 8254x (line interrupt, older NVM read).
    old: bool,
    /// The igb family (queues to enable, buffer size in `SRRCTL`).
    igb: bool,
    rx_next: usize,
    rx_check: RxCheck,
    tx_next: usize,
    link: (bool, u32),
    pub frames_in: u64,
    pub frames_out: u64,
    watch: RingWatch,
    rx_watch: RingWatch,
    full_watch: RingWatch,
    /// The last look at the send ring found the next descriptor in the card's hands.
    blocked: bool,
    /// Receive descriptors taken so far.
    rx_taken: u64,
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

    /// Reset, address, rings, interrupt – as the kernel driver did it in `probe`.
    pub fn open(dev: &'a Device) -> io::Result<Card<'a>> {
        // memory decoding and bus mastering (the only command bits a process may set) on top of
        // what the firmware left (I/O decoding, error reporting)
        dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b110)?;
        let m = dev.map_bar(0, 0, MAP)?;
        let device = dev.info()?.device;
        let old = e1000::is_8254x(device);
        let page = |n| dev.dma(n);
        let mut card = Card {
            dev,
            m,
            mac: [0; 6],
            rx_ring: page(1)?,
            rx_bufs: page(RING * BUF / 4096)?,
            tx_ring: page(1)?,
            tx_bufs: page(RING * BUF / 4096)?,
            old,
            igb: e1000::is_igb(device),
            rx_next: 0,
            rx_check: RxCheck::default(),
            tx_next: 0,
            link: (false, 0),
            frames_in: 0,
            frames_out: 0,
            watch: RingWatch::sending(),
            rx_watch: RingWatch::receiving(),
            full_watch: RingWatch::full(),
            blocked: false,
            rx_taken: 0,
        };
        if card.r(STATUS) == u32::MAX {
            return Err(io::Error::other(
                "geraet antwortet nicht (BAR0 liest 0xffffffff)",
            ));
        }
        card.reset()?;
        card.mac = card.address()?;
        for i in 0..128 {
            card.w(MTA + i * 4, 0);
        }
        card.rings()?;
        // one MSI for everything (an 8254x: its line); at most one per ~200 µs (ITR counts 256 ns)
        if old {
            dev.interrupt_line()?;
        } else {
            dev.interrupt_msi()?;
        }
        card.w(ITR, 800);
        let _ = card.r(ICR);
        card.w(IMS, CAUSES);
        card.link = e1000::link(card.r(STATUS));
        Ok(card)
    }

    fn reset(&self) -> io::Result<()> {
        self.w(IMC, u32::MAX);
        self.w(RCTL, 0);
        self.w(TCTL, 0);
        self.w(CTRL, self.r(CTRL) | 1 << 26);
        std::thread::sleep(Duration::from_millis(10));
        if !self.until(500, |c| c.r(CTRL) & 1 << 26 == 0) {
            return Err(io::Error::other("ruecksetzen haengt"));
        }
        self.w(IMC, u32::MAX);
        let _ = self.r(ICR);
        // set link up, auto speed detection; no link reset, no PHY reset, no forced speed
        self.w(
            CTRL,
            (self.r(CTRL) | 1 << 6 | 1 << 5) & !(1 << 3) & !(1 << 31) & !(1 << 7),
        );
        if self.igb {
            self.restart_autoneg()?;
        }
        Ok(())
    }

    /// igb: the internal PHY negotiates the link anew (its control register over `MDIC`); the card
    /// reports the link with a link-change interrupt when it is done.
    fn restart_autoneg(&self) -> io::Result<()> {
        self.w(MDIC, e1000::mdic_write(0, e1000::BMCR_AUTONEG));
        self.until(10, |c| e1000::mdic_done(c.r(MDIC)).is_some());
        match e1000::mdic_done(self.r(MDIC)) {
            Some(true) => Ok(()),
            Some(false) => Err(io::Error::other("PHY lehnt den Zugriff ab")),
            None => Err(io::Error::other("PHY antwortet nicht")),
        }
    }

    /// The address the card loaded into receive address 0, else NVM words 0–2 (then written there).
    fn address(&self) -> io::Result<[u8; 6]> {
        if let Some(mac) = ultar_netztreiber::e610::mac(self.r(RAL), self.r(RAH)) {
            self.w(RAH, self.r(RAH) & 0xffff | 1 << 31);
            return Ok(mac);
        }
        let mut words = [0u16; 3];
        type Start = fn(u32) -> u32;
        type Done = fn(u32) -> Option<u16>;
        let (start, done): (Start, Done) = if self.old {
            (e1000::eerd_start_8254x, e1000::eerd_word_8254x)
        } else {
            (e1000::eerd_start, e1000::eerd_word)
        };
        for (i, word) in words.iter_mut().enumerate() {
            self.w(EERD, start(i as u32));
            self.until(20, |c| done(c.r(EERD)).is_some());
            *word = done(self.r(EERD)).ok_or_else(|| io::Error::other("NVM antwortet nicht"))?;
        }
        let mac = e1000::mac_of_words(words)
            .ok_or_else(|| io::Error::other("keine MAC-Adresse im NVM"))?;
        self.w(RAL, u32::from_le_bytes([mac[0], mac[1], mac[2], mac[3]]));
        self.w(RAH, u16::from_le_bytes([mac[4], mac[5]]) as u32 | 1 << 31);
        Ok(mac)
    }

    fn rings(&self) -> io::Result<()> {
        for i in 0..RING {
            self.rx_ring
                .write64(i * 16, self.rx_bufs.device_address(i * BUF));
            self.rx_ring.write64(i * 16 + 8, 0);
            self.tx_ring.write64(i * 16, 0);
            self.tx_ring.write64(i * 16 + 8, 0);
        }
        let (lo, hi) = split(self.rx_ring.device_address(0));
        self.w(RDBAL, lo);
        self.w(RDBAH, hi);
        self.w(RDLEN, (RING * 16) as u32);
        self.w(RDH, 0);
        self.w(RDT, 0);
        if self.igb {
            self.w(SRRCTL, e1000::SRRCTL_ADV_2K);
            self.enable_queue(RXDCTL)?;
        }
        self.w(RDT, (RING - 1) as u32);
        // EN, BAM (broadcast), SECRC (strip the checksum), 2-KB buffers
        self.w(RCTL, 1 << 1 | 1 << 15 | 1 << 26);
        let (lo, hi) = split(self.tx_ring.device_address(0));
        self.w(TDBAL, lo);
        self.w(TDBAH, hi);
        self.w(TDLEN, (RING * 16) as u32);
        self.w(TDH, 0);
        self.w(TDT, 0);
        if self.igb {
            self.enable_queue(TXDCTL)?;
        }
        // EN, PSP (pad short frames), collision threshold 15, collision distance 0x40
        self.w(TCTL, 1 << 1 | 1 << 3 | 15 << 4 | 0x40 << 12);
        self.w(TIPG, 0x0060_200a);
        Ok(())
    }

    /// igb: queue 0 on (`RXDCTL`/`TXDCTL` at `reg`), waited for until the card reports it on.
    fn enable_queue(&self, reg: usize) -> io::Result<()> {
        self.w(reg, self.r(reg) | e1000::QUEUE_ENABLE);
        if self.until(10, |c| c.r(reg) & e1000::QUEUE_ENABLE != 0) {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "warteschlange {reg:#x} geht nicht an"
            )))
        }
    }

    /// Frames the card received go to the kernel; their descriptors go back to the card.
    fn receive(&mut self) -> io::Result<()> {
        let mut frames: Vec<Vec<u8>> = Vec::new();
        let mut last = None;
        for _ in 0..RING {
            let d = self.rx_next * 16;
            // legacy: status 12, errors 13, length 8; igb (advanced write-back): 8, 11, 12
            let (st, er, ln) = if self.igb { e1000::ADV_RX } else { (12, 13, 8) };
            let status = self.rx_ring.read8(d + st).unwrap_or(0);
            let errors = self.rx_ring.read8(d + er).unwrap_or(0xff);
            let len = self.rx_ring.read16(d + ln).unwrap_or(0);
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
            // a short frame is padded with zeros, never with what the buffer held before
            let len = n.max(MIN_FRAME);
            frame[n..len].fill(0);
            self.tx_bufs.write_bytes(self.tx_next * BUF, &frame[..len]);
            self.tx_ring
                .write64(d, self.tx_bufs.device_address(self.tx_next * BUF));
            // legacy: length, CMD = EOP | IFCS | RS (status cleared with it); igb: advanced
            let word = if self.igb {
                e1000::adv_tx(len)
            } else {
                len as u64 | (1u64 | 2 | 8) << 24
            };
            self.tx_ring.write64(d + 8, word);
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

    /// The driver's loop: wake on the card's message or on frames to send.
    pub fn run(&mut self) -> io::Result<()> {
        self.dev.net_link(self.link.0, self.link.1)?;
        loop {
            let mask = self.dev.wait()?;
            let status = self.r(STATUS);
            if status == u32::MAX {
                return Err(untrusted("register lesen 0xffffffff (karte weg?)"));
            }
            let mut causes = 0;
            if mask & 1 != 0 {
                // what fired; written back so that it is cleared whatever the card clears on a read
                causes = self.r(ICR);
                self.w(ICR, causes);
            }
            let now = e1000::link(status);
            if causes & LSC != 0 || now != self.link {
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
            if mask & 1 != 0 {
                self.receive()?;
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

    /// The card stops: no receive, no send, no messages (the kernel resets it when the handle goes).
    pub fn stop(&self) {
        self.w(IMC, u32::MAX);
        self.w(RCTL, 0);
        self.w(TCTL, 0);
    }
}

fn split(a: u64) -> (u32, u32) {
    (a as u32, (a >> 32) as u32)
}
