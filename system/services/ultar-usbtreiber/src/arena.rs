//! The controller's DMA memory: one buffer of the device handle, handed out page by page. The
//! controller reaches these pages and nothing else (its own IOMMU domain).

use std::io;
use ultar_hal_pci::{Device, DmaBuffer};
use ultar_usbtreiber::{trb, RingPos};

pub const PAGE: usize = 4096;
/// Pages of the arena (1 MiB, the most one buffer of the device handle holds): contexts, rings and
/// buffers of the controller and its devices; a streaming camera takes up to 65 of them.
const PAGES: usize = 256;

pub struct Arena<'a> {
    buf: DmaBuffer<'a>,
    free: Vec<usize>,
}

impl<'a> Arena<'a> {
    pub fn new(dev: &'a Device) -> io::Result<Arena<'a>> {
        Ok(Arena {
            buf: dev.dma(PAGES)?,
            free: (0..PAGES).rev().map(|p| p * PAGE).collect(),
        })
    }

    /// A zeroed page (its offset in the arena).
    pub fn page(&mut self) -> io::Result<usize> {
        let at = self
            .free
            .pop()
            .ok_or_else(|| io::Error::other("kein DMA-Speicher mehr"))?;
        self.buf.write_bytes(at, &[0u8; PAGE]);
        Ok(at)
    }

    /// `n` zeroed pages in a row that do not cross a 64 KiB boundary (one transfer buffer of a
    /// TRB); the offset of the first. Given back page by page with [`Arena::release`].
    pub fn block(&mut self, n: usize) -> io::Result<usize> {
        let fits = |i: usize| {
            (i..i + n).all(|p| self.free.contains(&(p * PAGE)))
                && (i * PAGE) >> 16 == ((i + n) * PAGE - 1) >> 16
        };
        let first = (0..=PAGES.saturating_sub(n))
            .find(|&i| n > 0 && fits(i))
            .ok_or_else(|| io::Error::other("kein DMA-Speicher mehr am Stück"))?;
        self.free
            .retain(|&p| !(first * PAGE..(first + n) * PAGE).contains(&p));
        for p in first..first + n {
            self.buf.write_bytes(p * PAGE, &[0u8; PAGE]);
        }
        Ok(first * PAGE)
    }

    pub fn release(&mut self, at: usize) {
        if at.is_multiple_of(PAGE) && at < PAGES * PAGE && !self.free.contains(&at) {
            self.free.push(at);
        }
    }

    pub fn zero(&self, at: usize) {
        self.buf.write_bytes(at, &[0u8; PAGE]);
    }

    /// The address the controller uses for offset `at`.
    pub fn addr(&self, at: usize) -> u64 {
        self.buf.device_address(at)
    }

    pub fn r32(&self, at: usize) -> u32 {
        self.buf.read32(at).unwrap_or(0)
    }
    pub fn w32(&self, at: usize, v: u32) {
        self.buf.write32(at, v);
    }
    pub fn w64(&self, at: usize, v: u64) {
        self.buf.write64(at, v);
    }
    pub fn write(&self, at: usize, data: &[u8]) -> bool {
        self.buf.write_bytes(at, data)
    }
    pub fn read(&self, at: usize, out: &mut [u8]) -> bool {
        self.buf.read_bytes(at, out)
    }
}

/// A command or transfer ring in one page of the arena.
pub struct Ring {
    pub page: usize,
    pos: RingPos,
}

impl Ring {
    pub fn new(a: &mut Arena) -> io::Result<Ring> {
        Ok(Ring {
            page: a.page()?,
            pos: RingPos::default(),
        })
    }

    /// Queues a block; returns the address the controller reports for it.
    pub fn push(&mut self, a: &Arena, (param, status, control): (u64, u32, u32)) -> u64 {
        let (idx, cycle, link) = self.pos.take();
        let at = self.page + idx * 16;
        a.w64(at, param);
        a.w32(at + 8, status);
        std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
        a.w32(at + 12, control | cycle);
        if link {
            let l = self.page + (trb::RING - 1) * 16;
            a.w64(l, a.addr(self.page));
            a.w32(l + 8, 0);
            std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
            a.w32(l + 12, trb::LINK << 10 | 2 | cycle);
        }
        a.addr(at)
    }

    /// Where the controller should continue after the blocks queued so far (dequeue pointer with cycle).
    pub fn dequeue(&self, a: &Arena) -> u64 {
        a.addr(self.page + self.pos.idx * 16) | self.pos.cycle as u64
    }
}
