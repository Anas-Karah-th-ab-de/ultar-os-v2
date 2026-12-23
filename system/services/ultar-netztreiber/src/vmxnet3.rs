//! VMware vmxnet3 (`15ad:07b0`) driven by this process through the device handle: the register
//! sequence of the kernel driver `drivers/vmxnet3.rs` (revision 1, one transmit and one receive
//! queue), but woken by MSI-X entry 0 instead of polled – it carries the queues and the events
//! (link change, queue error). The card's DMA reaches only the buffers below (its own IOMMU
//! domain); what it reports in a completion is checked by `ultar_netztreiber::vmxnet3` before a
//! buffer is touched with it.

use std::io;
use std::time::Instant;
use ultar_hal_pci::{Device, DmaBuffer, Registers, NET_PENDING};
use ultar_netztreiber::sendable;
use ultar_netztreiber::sendewache::RingWatch;
use ultar_netztreiber::vmxnet3::*;

// BAR0 (pass-through registers)
const PT_IMR: usize = 0x000;
const PT_TXPROD: usize = 0x600;
const PT_RXPROD: [usize; 2] = [0x800, 0xA00];
// BAR1 (virtual-device registers)
const VD_VRRS: usize = 0x00;
const VD_UVRS: usize = 0x08;
const VD_DSAL: usize = 0x10;
const VD_DSAH: usize = 0x18;
const VD_CMD: usize = 0x20;
const VD_MACL: usize = 0x28;
const VD_MACH: usize = 0x30;
const VD_ECR: usize = 0x40;

fn untrusted(what: &str) -> io::Error {
    io::Error::other(format!("geraet nicht vertrauenswuerdig: {what}"))
}

/// Position and generation bit of a ring.
#[derive(Clone, Copy)]
struct Pos {
    next: usize,
    gen: u32,
    size: usize,
}

impl Pos {
    fn new(size: usize) -> Pos {
        Pos {
            next: 0,
            gen: 1,
            size,
        }
    }
    fn advance(&mut self) {
        self.next += 1;
        if self.next == self.size {
            self.next = 0;
            self.gen ^= 1;
        }
    }
}

/// The card, bound and activated.
pub struct Card<'a> {
    dev: &'a Device,
    pt: Registers,
    vd: Registers,
    pub mac: [u8; 6],
    /// Shared area, queue descriptors and rings ([`CONTROL`] bytes).
    control: DmaBuffer<'a>,
    /// The transmit data ring (the device wants one; this driver puts no data there).
    tx_data: DmaBuffer<'a>,
    tx_bufs: DmaBuffer<'a>,
    rx_bufs: [DmaBuffer<'a>; 2],
    tx: Pos,
    tx_comp: Pos,
    tx_busy: usize,
    rx: [Pos; 2],
    rx_comp: Pos,
    link: (bool, u32),
    pub frames: Frames,
}

/// Frames received and sent, and the watch over those sent.
pub struct Frames {
    pub received: u64,
    pub sent: u64,
    watch: RingWatch,
}

impl<'a> Card<'a> {
    fn cmd(&self, c: u32) -> u32 {
        let _ = self.vd.write32(VD_CMD, c);
        self.vd.read32(VD_CMD).unwrap_or(u32::MAX)
    }

    /// Revision, reset, rings, shared area, activation – as the kernel driver did it in `probe`.
    pub fn open(dev: &'a Device) -> io::Result<Card<'a>> {
        dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b110)?;
        let pt = dev.map_bar(0, 0, 0x1000)?;
        let vd = dev.map_bar(1, 0, 0x1000)?;
        // revision 1 of the device and of UPT
        if vd.read32(VD_VRRS).unwrap_or(0) & 1 == 0 || vd.read32(VD_VRRS) == Some(u32::MAX) {
            return Err(io::Error::other("geraet bietet revision 1 nicht an"));
        }
        vd.write32(VD_VRRS, 1);
        if vd.read32(VD_UVRS).unwrap_or(0) & 1 == 0 {
            return Err(io::Error::other("geraet bietet UPT-revision 1 nicht an"));
        }
        vd.write32(VD_UVRS, 1);
        vd.write32(VD_CMD, CMD_RESET);
        let mac = mac(
            vd.read32(VD_MACL).unwrap_or(0),
            vd.read32(VD_MACH).unwrap_or(0),
        );
        if !ultar_netztreiber::own_address(mac) {
            return Err(io::Error::other(format!(
                "geraet ohne brauchbare adresse ({mac:02x?})"
            )));
        }
        let page = |n| dev.dma(n);
        let mut card = Card {
            dev,
            pt,
            vd,
            mac,
            control: page(CONTROL_PAGES)?,
            tx_data: page((TXN * DATA_DESC).div_ceil(4096))?,
            tx_bufs: page(TXN * BUF / 4096)?,
            rx_bufs: [page(RXN * BUF / 4096)?, page(RXN * BUF / 4096)?],
            tx: Pos::new(TXN),
            tx_comp: Pos::new(TXN),
            tx_busy: 0,
            rx: [Pos::new(RXN), Pos::new(RXN)],
            rx_comp: Pos::new(RX_COMP),
            link: (false, 0),
            frames: Frames {
                received: 0,
                sent: 0,
                watch: RingWatch::sending(),
            },
        };
        card.describe();
        card.activate()?;
        Ok(card)
    }

    /// Receive buffers posted, interrupt set up, shared area handed over, device activated.
    fn activate(&mut self) -> io::Result<()> {
        let card = self;
        // receive rings: all slots but one posted (an empty slot tells full from empty)
        for k in 0..2 {
            for slot in 0..RXN - 1 {
                card.post_rx(k, slot);
                card.rx[k].advance();
            }
        }
        // one MSI-X entry for the queues and the events
        card.dev.interrupts(1)?;
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        let shared = card.control.device_address(SHARED);
        card.vd.write32(VD_DSAL, shared as u32);
        card.vd.write32(VD_DSAH, (shared >> 32) as u32);
        let res = card.cmd(CMD_ACTIVATE);
        if res != 0 {
            return Err(io::Error::other(format!(
                "aktivierung abgelehnt ({res:#x})"
            )));
        }
        card.vd.write32(VD_CMD, CMD_UPDATE_RX_MODE);
        for (prod, ring) in PT_RXPROD.iter().zip(card.rx) {
            card.pt.write32(*prod, ring.next as u32);
        }
        card.pt.write32(PT_IMR, 0); // entry 0 unmasked
        card.link = link(card.cmd(CMD_GET_LINK));
        Ok(())
    }

    /// Queue descriptors and the driver-shared area (`Vmxnet3_DriverShared`).
    fn describe(&self) {
        let c = &self.control;
        let at = |o: usize| c.device_address(o);
        // transmit queue descriptor: ctrl (16; threshold 0: every packet goes at once), conf (64)
        let q = QUEUE_DESC + 16;
        c.write64(q, at(TX_RING));
        c.write64(q + 8, self.tx_data.device_address(0));
        c.write64(q + 16, at(TX_COMP));
        c.write32(q + 40, TXN as u32);
        c.write32(q + 44, TXN as u32);
        c.write32(q + 48, TXN as u32);
        c.write16(q + 58, DATA_DESC as u16);
        // receive queue descriptor (interrupt index 0 in both)
        let q = QUEUE_DESC + 256 + 16;
        c.write64(q, at(RX_RING[0]));
        c.write64(q + 8, at(RX_RING[1]));
        c.write64(q + 16, at(RX_COMP_RING));
        c.write32(q + 40, RXN as u32);
        c.write32(q + 44, RXN as u32);
        c.write32(q + 48, RX_COMP as u32);
        c.write32(SHARED + DS_MAGIC, MAGIC);
        c.write32(SHARED + DS_SIZE, DS_LEN);
        let m = SHARED + DS_MISC;
        c.write32(m, 1); // driverInfo.version
        c.write32(m + 4, 2 | 1 << 2); // gos: 64 bit, type "Linux-like"
        c.write32(m + 8, 1); // vmxnet3RevSpt
        c.write32(m + 12, 1); // uptVerSpt
        c.write64(m + 16, 0); // uptFeatures: none (no checksum offload, no VLAN, no LRO)
        c.write64(m + 32, at(QUEUE_DESC)); // queueDescPA
        c.write32(m + 44, 512); // queueDescLen
        c.write32(m + 48, 1500); // mtu
        c.write16(m + 52, 1); // maxNumRxSG
        c.write8(m + 54, 1); // numTxQueues
        c.write8(m + 55, 1); // numRxQueues
        let i = SHARED + DS_INTR;
        c.write8(i, 0); // autoMask off: the entry stays unmasked
        c.write8(i + 1, 1); // numIntrs; eventIntrIdx 0
        c.write32(i + 28, 0); // intrCtrl: interrupts on
        c.write32(SHARED + DS_RXF, RX_MODE);
    }

    /// Posts the buffer of `slot` in receive ring `k`; word 2 (with the generation bit) last.
    fn post_rx(&self, k: usize, slot: usize) {
        let d = RX_RING[k] + slot * DESC;
        self.control
            .write64(d, self.rx_bufs[k].device_address(slot * BUF));
        self.control.write32(d + 12, 0);
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        self.control.write32(d + 8, rx_desc_word(k, self.rx[k].gen));
    }

    /// Frames the card received go to the kernel; a buffer goes back for every completion.
    fn receive(&mut self) -> io::Result<()> {
        let mut frames: Vec<Vec<u8>> = Vec::new();
        let mut posted = [false; 2];
        for _ in 0..RX_COMP {
            let c = RX_COMP_RING + self.rx_comp.next * DESC;
            if !owned(self.control.read32(c + 12).unwrap_or(0), self.rx_comp.gen) {
                break;
            }
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            let w0 = self.control.read32(c).unwrap_or(u32::MAX);
            let w2 = self.control.read32(c + 8).unwrap_or(0);
            let done = rx_done(w0, w2).map_err(|e| untrusted(&e))?;
            self.rx_comp.advance();
            if let Some(n) = done.frame {
                let mut f = vec![0u8; n];
                if self.rx_bufs[done.ring].read_bytes(done.slot * BUF, &mut f) {
                    frames.push(f);
                }
            }
            // the free slot of the ring takes its own buffer back
            let k = done.ring;
            self.post_rx(k, self.rx[k].next);
            self.rx[k].advance();
            posted[k] = true;
        }
        for ((prod, ring), posted) in PT_RXPROD.iter().zip(self.rx).zip(posted) {
            if posted {
                self.pt.write32(*prod, ring.next as u32);
            }
        }
        let count = frames.len();
        for (i, f) in frames.iter().enumerate() {
            self.dev.net_deliver(f, i + 1 != count)?;
        }
        self.frames.received += count as u64;
        Ok(())
    }

    /// Transmit completions: every one frees the slots up to its descriptor.
    fn reap_tx(&mut self) -> io::Result<()> {
        loop {
            let c = TX_COMP + self.tx_comp.next * DESC;
            if !owned(self.control.read32(c + 12).unwrap_or(0), self.tx_comp.gen) {
                return Ok(());
            }
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            let oldest = (self.tx.next + TXN - self.tx_busy) % TXN;
            let idx = self.control.read32(c).unwrap_or(u32::MAX);
            self.tx_busy -= tx_done(idx, oldest, self.tx_busy).map_err(|e| untrusted(&e))?;
            self.tx_comp.advance();
        }
    }

    /// Frames the kernel wants sent, while a slot is free.
    fn send(&mut self) -> io::Result<()> {
        let mut frame = [0u8; BUF];
        let mut sent = false;
        while self.tx_busy < TXN - 1 {
            let Some(n) = self.dev.net_fetch(&mut frame)? else {
                break;
            };
            if !sendable(n) {
                continue;
            }
            let i = self.tx.next;
            self.tx_bufs.write_bytes(i * BUF, &frame[..n]);
            let d = TX_RING + i * DESC;
            let (w2, w3) = tx_desc_words(n, self.tx.gen);
            self.control
                .write64(d, self.tx_bufs.device_address(i * BUF));
            self.control.write32(d + 12, w3);
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            // word 2 with the generation bit hands the descriptor to the card
            self.control.write32(d + 8, w2);
            self.tx.advance();
            self.tx_busy += 1;
            self.frames.sent += 1;
            sent = true;
        }
        if sent {
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            self.pt.write32(PT_TXPROD, self.tx.next as u32);
        }
        Ok(())
    }

    /// Events the card set: acknowledged; a queue error ends the driver (the kernel resets the
    /// card, init starts the driver again), a link change goes to the kernel.
    fn events(&mut self) -> io::Result<()> {
        let ecr = self.control.read32(SHARED + DS_ECR).unwrap_or(0);
        if ecr == 0 {
            return Ok(());
        }
        self.vd.write32(VD_ECR, ecr);
        if ecr & (ECR_RQERR | ECR_TQERR) != 0 {
            return Err(io::Error::other(format!(
                "warteschlange gestoppt (ereignis {ecr:#x})"
            )));
        }
        let now = link(self.cmd(CMD_GET_LINK));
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

    /// The driver's loop: wake on the card's message or on frames to send.
    pub fn run(&mut self) -> io::Result<()> {
        self.dev.net_link(self.link.0, self.link.1)?;
        loop {
            let mask = self.dev.wait()?;
            if self.vd.read32(VD_VRRS) == Some(u32::MAX) {
                return Err(untrusted("register lesen 0xffffffff (karte weg?)"));
            }
            if mask & 1 != 0 {
                self.events()?;
                self.receive()?;
                self.reap_tx()?;
            }
            if mask & (NET_PENDING | 1) != 0 {
                self.send()?;
                // completions come in the order of the frames
                let (sent, busy) = (self.frames.sent, self.tx_busy as u64);
                self.frames
                    .watch
                    .look(self.link.0, sent, |n| n < sent - busy, Instant::now())?;
            }
        }
    }

    /// The card stops using the rings (the kernel resets it when the handle goes).
    pub fn stop(&self) {
        self.pt.write32(PT_IMR, 1);
        self.vd.write32(VD_CMD, CMD_QUIESCE);
        self.vd.write32(VD_CMD, CMD_RESET);
    }
}
