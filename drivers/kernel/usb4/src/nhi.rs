//! The host interface (NHI): DMA rings that carry frames between memory and the host router.
//!
//! Ring `n` uses hop id `n`; ring 0 carries the control packets. Each ring has a block of
//! registers (address of the descriptor array, producer and consumer index, size) and options
//! (enable, raw mode, packet type masks). Descriptors are 16 bytes: buffer address, then a dword
//! with length (11:0), end-of-frame type (15:12), start-of-frame type (19:16) and flags (31:20),
//! then a time stamp.
//!
//! The manager owns the producer index of a transmit ring and the consumer index of a receive
//! ring; the hardware marks finished descriptors with [`DESC_COMPLETED`]. This driver polls the
//! descriptors (no interrupts). Both indices live in one dword (consumer 15:0, producer 31:16) and
//! take only 32-bit writes; the half the manager does not own is read-only, so it is written as 0
//! (16-bit writes were ignored by the Beelink's host interface, 30.11.2026). Ring 0 runs in raw
//! mode ([`RING_RAW`]); without it the host router never answered.

use crate::ctl::{Frame, Pdf};
use crate::error::{Error, Result};
use alloc::vec;

/// Transmit ring registers: 16 bytes per ring.
pub const TX_RING_BASE: u32 = 0x0_0000;
/// Receive ring registers: 16 bytes per ring.
pub const RX_RING_BASE: u32 = 0x0_8000;
/// Transmit ring options: 32 bytes per ring.
pub const TX_OPTIONS_BASE: u32 = 0x1_9800;
/// Receive ring options: 32 bytes per ring.
pub const RX_OPTIONS_BASE: u32 = 0x2_9800;
/// Ring interrupt enable bits (left off: this driver polls).
pub const INT_ENABLE: u32 = 0x3_8200;
/// Capabilities: number of rings (10:0).
pub const CAPS: u32 = 0x3_9640;

/// Option flag: ring on.
pub const RING_ENABLE: u32 = 1 << 31;
/// Option flag: raw mode (no frame types).
pub const RING_RAW: u32 = 1 << 30;

/// Descriptor flag: the hardware is done with it.
pub const DESC_COMPLETED: u32 = 0x2;
/// Descriptor flag: handed to the hardware.
pub const DESC_POSTED: u32 = 0x4;
/// Descriptor flag: raise an interrupt when done.
pub const DESC_INTERRUPT: u32 = 0x8;
/// Receive descriptor flag after completion: CRC error.
pub const DESC_CRC_ERROR: u32 = 0x1;

/// Bytes per receive buffer (control packets are at most 4 + 4 + 4 + 240 + 4 bytes).
pub const FRAME_SIZE: usize = 256;
/// Bytes per descriptor.
pub const DESC_SIZE: usize = 16;

/// Register access of one host interface (offsets into BAR 0).
pub trait Regs {
    /// 32-bit read.
    fn read32(&mut self, off: u32) -> u32;
    /// 32-bit write.
    fn write32(&mut self, off: u32, v: u32);
}

/// DMA memory of one ring: descriptors, then one [`FRAME_SIZE`] buffer per descriptor.
pub trait Dma {
    /// Bus address of byte 0.
    fn phys(&self) -> u64;
    /// Bytes available.
    fn size(&self) -> usize;
    /// Copy out.
    fn read(&mut self, off: usize, out: &mut [u8]);
    /// Copy in.
    fn write(&mut self, off: usize, data: &[u8]);
}

/// Bytes of DMA memory a ring of `size` descriptors needs.
pub fn ring_bytes(size: u16) -> usize {
    size as usize * (DESC_SIZE + FRAME_SIZE)
}

/// Number of rings from [`CAPS`].
pub fn ring_count(caps: u32) -> u16 {
    (caps & 0x7ff) as u16
}

/// One descriptor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Desc {
    /// Buffer address.
    pub phys: u64,
    /// Length in bytes (0 = 4096).
    pub len: u16,
    /// End-of-frame type.
    pub eof: u8,
    /// Start-of-frame type.
    pub sof: u8,
    /// Flags (12 bits).
    pub flags: u32,
}

impl Desc {
    /// The 16 bytes (little endian).
    pub fn to_bytes(self) -> [u8; DESC_SIZE] {
        let mut b = [0u8; DESC_SIZE];
        b[..8].copy_from_slice(&self.phys.to_le_bytes());
        let d = (self.len as u32 & 0xfff)
            | (self.eof as u32 & 0xf) << 12
            | (self.sof as u32 & 0xf) << 16
            | (self.flags & 0xfff) << 20;
        b[8..12].copy_from_slice(&d.to_le_bytes());
        b
    }

    /// From 16 bytes.
    pub fn from_bytes(b: &[u8; DESC_SIZE]) -> Desc {
        let phys = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
        let d = u32::from_le_bytes([b[8], b[9], b[10], b[11]]);
        Desc {
            phys,
            len: (d & 0xfff) as u16,
            eof: ((d >> 12) & 0xf) as u8,
            sof: ((d >> 16) & 0xf) as u8,
            flags: d >> 20,
        }
    }
}

/// One ring.
pub struct Ring<M: Dma> {
    /// Receive: the last finished descriptor (diagnosis).
    pub last: Desc,
    hop: u16,
    tx: bool,
    size: u16,
    head: u16,
    tail: u16,
    mem: M,
}

impl<M: Dma> Ring<M> {
    /// A ring on hop `hop` with `size` descriptors (2..=4096) in `mem`.
    pub fn new(hop: u16, tx: bool, size: u16, mem: M) -> Result<Ring<M>> {
        if !(2..=4096).contains(&size) || mem.size() < ring_bytes(size) {
            return Err(Error::Unsupported);
        }
        Ok(Ring {
            last: Desc::default(),
            hop,
            tx,
            size,
            head: 0,
            tail: 0,
            mem,
        })
    }

    fn regs(&self) -> u32 {
        (if self.tx { TX_RING_BASE } else { RX_RING_BASE }) + self.hop as u32 * 16
    }

    fn options(&self) -> u32 {
        (if self.tx {
            TX_OPTIONS_BASE
        } else {
            RX_OPTIONS_BASE
        }) + self.hop as u32 * 32
    }

    fn buf_phys(&self, i: u16) -> u64 {
        self.mem.phys() + (self.size as usize * DESC_SIZE + i as usize * FRAME_SIZE) as u64
    }

    fn desc(&mut self, i: u16) -> Desc {
        let mut b = [0u8; DESC_SIZE];
        self.mem.read(i as usize * DESC_SIZE, &mut b);
        Desc::from_bytes(&b)
    }

    fn set_desc(&mut self, i: u16, d: Desc) {
        self.mem.write(i as usize * DESC_SIZE, &d.to_bytes());
    }

    fn next(&self, i: u16) -> u16 {
        (i + 1) % self.size
    }

    /// Turns the ring off and clears its registers. `false`: it is still on – then its addresses stay, or it would fetch
    /// its descriptors from address 0.
    pub fn stop(&mut self, r: &mut impl Regs) -> bool {
        r.write32(self.options(), 0);
        if r.read32(self.options()) & RING_ENABLE != 0 {
            return false;
        }
        r.write32(self.regs(), 0);
        r.write32(self.regs() + 4, 0);
        r.write32(self.regs() + 8, 0);
        r.write32(self.regs() + 12, 0);
        self.head = 0;
        self.tail = 0;
        true
    }

    /// Programs and enables the ring; a receive ring gets all its buffers posted.
    pub fn start(&mut self, r: &mut impl Regs) {
        self.stop(r);
        let zero = vec![0u8; self.size as usize * DESC_SIZE];
        self.mem.write(0, &zero);
        let p = self.mem.phys();
        r.write32(self.regs(), p as u32);
        r.write32(self.regs() + 4, (p >> 32) as u32);
        if self.tx {
            r.write32(self.regs() + 12, self.size as u32);
            r.write32(self.options() + 4, 0);
        } else {
            r.write32(
                self.regs() + 12,
                self.size as u32 | (FRAME_SIZE as u32) << 16,
            );
            // every packet type starts and ends a frame
            r.write32(self.options() + 4, 0xffff_ffff);
        }
        // raw mode: frames pass as they are, the type travels in the descriptor (Linux runs ring 0
        // the same way: options 0xc0000000 on the Beelink, read 30.11.2026)
        r.write32(self.options(), RING_ENABLE | RING_RAW);
        if !self.tx {
            for _ in 0..self.size - 1 {
                self.post_rx();
            }
            r.write32(self.regs() + 8, self.head as u32);
        }
    }

    fn post_rx(&mut self) {
        let i = self.head;
        let d = Desc {
            phys: self.buf_phys(i),
            flags: DESC_POSTED | DESC_INTERRUPT,
            ..Desc::default()
        };
        self.set_desc(i, d);
        self.head = self.next(i);
    }

    /// Transmit: queues `f`. Fails with [`Error::Busy`] when the ring is full.
    pub fn send(&mut self, r: &mut impl Regs, f: &Frame) -> Result<()> {
        if !self.tx || f.bytes.len() > FRAME_SIZE {
            return Err(Error::Unsupported);
        }
        while self.tail != self.head && self.desc(self.tail).flags & DESC_COMPLETED != 0 {
            self.tail = self.next(self.tail);
        }
        if self.next(self.head) == self.tail {
            return Err(Error::Busy);
        }
        let i = self.head;
        let off = self.size as usize * DESC_SIZE + i as usize * FRAME_SIZE;
        self.mem.write(off, &f.bytes);
        let pdf = f.pdf as u8;
        let d = Desc {
            phys: self.buf_phys(i),
            len: f.bytes.len() as u16,
            eof: pdf,
            sof: pdf,
            flags: DESC_POSTED | DESC_INTERRUPT,
        };
        self.set_desc(i, d);
        self.head = self.next(i);
        // the descriptor must be in memory before the hardware sees the new index
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        r.write32(self.regs() + 8, (self.head as u32) << 16);
        Ok(())
    }

    /// Transmit: number of frames the hardware has not finished.
    pub fn pending(&mut self) -> u16 {
        let mut n = 0;
        let mut i = self.tail;
        while i != self.head {
            if self.desc(i).flags & DESC_COMPLETED == 0 {
                n += 1;
            }
            i = self.next(i);
        }
        n
    }

    /// Receive: the next finished frame, if any; its buffer goes back to the hardware.
    pub fn recv(&mut self, r: &mut impl Regs) -> Option<Result<Frame>> {
        if self.tx {
            return None;
        }
        let i = self.tail;
        let d = self.desc(i);
        if d.flags & DESC_COMPLETED == 0 {
            return None;
        }
        self.last = d;
        let len = if d.len == 0 { 4096 } else { d.len as usize };
        let got = if d.flags & DESC_CRC_ERROR != 0 || len > FRAME_SIZE {
            Err(Error::BadFrame)
        } else {
            let mut bytes = vec![0u8; len];
            let off = self.size as usize * DESC_SIZE + i as usize * FRAME_SIZE;
            self.mem.read(off, &mut bytes);
            Pdf::from_bits(d.eof)
                .map(|pdf| Frame { pdf, bytes })
                .ok_or(Error::BadFrame)
        };
        self.tail = self.next(i);
        self.post_rx();
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        r.write32(self.regs() + 8, self.head as u32);
        Some(got)
    }
}

/// A transport over ring 0: one transmit and one receive ring.
pub struct Link<R: Regs, M: Dma> {
    /// Register access.
    pub regs: R,
    tx: Ring<M>,
    rx: Ring<M>,
}

impl<R: Regs, M: Dma> Link<R, M> {
    /// Ring 0 in `tx_mem` and `rx_mem` (each [`ring_bytes`] of `size`).
    pub fn new(regs: R, size: u16, tx_mem: M, rx_mem: M) -> Result<Link<R, M>> {
        Ok(Link {
            regs,
            tx: Ring::new(0, true, size, tx_mem)?,
            rx: Ring::new(0, false, size, rx_mem)?,
        })
    }

    /// Starts both rings.
    pub fn start(&mut self) {
        self.regs.write32(INT_ENABLE, 0);
        self.tx.start(&mut self.regs);
        self.rx.start(&mut self.regs);
    }

    /// Stops both rings. `true`: the interface shows them off, or it is gone – only then may their memory go back.
    pub fn stop(&mut self) -> bool {
        let tx = self.tx.stop(&mut self.regs);
        let rx = self.rx.stop(&mut self.regs);
        tx && rx || self.away()
    }

    /// Whether nobody answers at the interface any more: its capabilities never read all ones.
    pub fn away(&mut self) -> bool {
        self.regs.read32(CAPS) == u32::MAX
    }

    /// Transmit frames the hardware has not finished.
    pub fn pending(&mut self) -> u16 {
        self.tx.pending()
    }

    /// The last finished receive descriptor (diagnosis).
    pub fn last_rx(&self) -> Desc {
        self.rx.last
    }
}

impl<R: Regs, M: Dma> crate::chan::Transport for Link<R, M> {
    fn send(&mut self, f: &Frame) -> Result<()> {
        self.tx.send(&mut self.regs, f)
    }

    fn recv(&mut self) -> Option<Result<Frame>> {
        self.rx.recv(&mut self.regs)
    }

    fn gone(&mut self) -> bool {
        self.away()
    }
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn descriptor_round_trip() {
        let d = Desc {
            phys: 0x1_2345_6780,
            len: 20,
            eof: 1,
            sof: 1,
            flags: DESC_POSTED | DESC_INTERRUPT,
        };
        let b = d.to_bytes();
        assert_eq!(Desc::from_bytes(&b), d);
        assert_eq!(u32::from_le_bytes([b[8], b[9], b[10], b[11]]), 0x00c1_1014);
    }

    #[test]
    fn ring_sizes() {
        assert_eq!(ring_bytes(16), 16 * 272);
        assert_eq!(ring_count(0x0000_000c), 12);
    }
}
