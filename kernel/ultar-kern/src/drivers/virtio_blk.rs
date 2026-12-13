//! virtio-blk: Festplatten in VMs und Cloud-Servern.

use super::virtio::{device_type, Buf, Queue, Transport};
use crate::driver::{BlockDev, Driver, Result, BLOCK};
use crate::iommu::dma_alloc;
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;

pub struct Drv;
pub static DRV: Drv = Drv;

struct Disk {
    name: String,
    q: Queue,
    sectors: u64,
    /// DMA-Seite: Kopf (16 B) + Status (1 B); Daten in eigener Seite
    req: u64,
    data: u64,
    /// Head of a request whose wait ran out: the device still owns `req` and `data` until it
    /// completes, so no new request is placed before that (`settle`).
    late: Option<u16>,
}

/// How long one request may take. A busy host can hold a request for seconds; the limit only
/// bounds a device that hangs.
const REQUEST_MS: u64 = 10_000;

impl Disk {
    /// Waits for a request that ran out earlier; until it has completed the buffers stay the device's.
    fn settle(&mut self) -> Result<()> {
        if let Some(head) = self.late {
            self.q
                .wait_for(head, REQUEST_MS)
                .ok_or("Gerät antwortet nicht (frühere Anfrage offen)")?;
            self.late = None;
        }
        Ok(())
    }
    /// Waits for request `head`; on a timeout it stays marked as outstanding.
    fn complete(&mut self, head: u16) -> Result<()> {
        if self.q.wait_for(head, REQUEST_MS).is_none() {
            self.late = Some(head);
            return Err("Zeitüberschreitung".into());
        }
        Ok(())
    }
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "virtio-blk"
    }
    fn matches(&self, d: &PciDev) -> bool {
        device_type(d) == Some(2)
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let t = Transport::new(d)?;
        t.negotiate(0)?;
        let q = t.queue(0, 64)?;
        t.ready();
        let sectors = t.dev_r32(0) as u64 | (t.dev_r32(4) as u64) << 32;
        let req = dma_alloc(t.dma, 1).ok_or("kein Speicher")?;
        let data = dma_alloc(t.dma, 16).ok_or("kein Speicher")?;
        let mut bl = BLOCK.lock();
        let name = format!("vd{}", (b'a' + bl.len() as u8) as char);
        crate::kprintln!("[virtio-blk] {name}: {} MB", sectors / 2048);
        bl.push(Box::new(Disk {
            name,
            q,
            sectors,
            req,
            data,
            late: None,
        }));
        Ok(())
    }
}

impl BlockDev for Disk {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn sectors(&self) -> u64 {
        self.sectors
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<()> {
        for (i, chunk) in buf.chunks_mut(64 * 1024).enumerate() {
            let n = chunk.len() as u32;
            let sector = lba + i as u64 * 128;
            // SAFETY: `req` is this disk's own DMA page (`probe`); the header (16 bytes) and the status
            // byte at 16 lie in it, and no request is in flight (`complete`/`settle` waited for it).
            unsafe {
                core::ptr::write_volatile(self.req as *mut u32, 0); // VIRTIO_BLK_T_IN
                core::ptr::write_volatile((self.req + 4) as *mut u32, 0);
                core::ptr::write_volatile((self.req + 8) as *mut u64, sector);
                core::ptr::write_volatile((self.req + 16) as *mut u8, 0xff);
            }
            self.settle()?;
            let head = self.q.submit(&[
                Buf {
                    addr: self.req,
                    len: 16,
                    write: false,
                },
                Buf {
                    addr: self.data,
                    len: n,
                    write: true,
                },
                Buf {
                    addr: self.req + 16,
                    len: 1,
                    write: true,
                },
            ]);
            self.q.kick();
            self.complete(head)?;
            // SAFETY: the status byte in the request page, written by the device for the completed request.
            let st = unsafe { core::ptr::read_volatile((self.req + 16) as *const u8) };
            if st != 0 {
                return Err(format!("Lesefehler (Status {st})"));
            }
            // SAFETY: a chunk is at most 64 KiB = the 16 DMA pages of `data`; the request completed.
            unsafe {
                core::ptr::copy_nonoverlapping(
                    self.data as *const u8,
                    chunk.as_mut_ptr(),
                    chunk.len(),
                )
            };
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<()> {
        for (i, chunk) in buf.chunks(64 * 1024).enumerate() {
            let n = chunk.len() as u32;
            let sector = lba + i as u64 * 128;
            self.settle()?;
            // SAFETY: as in `read`: at most 64 KiB into the 16 pages of `data`, header and status in
            // `req`; no request is in flight after `settle`.
            unsafe {
                core::ptr::copy_nonoverlapping(chunk.as_ptr(), self.data as *mut u8, chunk.len());
                core::ptr::write_volatile(self.req as *mut u32, 1); // VIRTIO_BLK_T_OUT
                core::ptr::write_volatile((self.req + 4) as *mut u32, 0);
                core::ptr::write_volatile((self.req + 8) as *mut u64, sector);
                core::ptr::write_volatile((self.req + 16) as *mut u8, 0xff);
            }
            let head = self.q.submit(&[
                Buf {
                    addr: self.req,
                    len: 16,
                    write: false,
                },
                Buf {
                    addr: self.data,
                    len: n,
                    write: false,
                },
                Buf {
                    addr: self.req + 16,
                    len: 1,
                    write: true,
                },
            ]);
            self.q.kick();
            self.complete(head)?;
            // SAFETY: as in `read`.
            let st = unsafe { core::ptr::read_volatile((self.req + 16) as *const u8) };
            if st != 0 {
                return Err(format!("Schreibfehler (Status {st})"));
            }
        }
        Ok(())
    }
    /// No feature is negotiated, VIRTIO_BLK_F_FLUSH included: without it the device works
    /// write-through (virtio block device, write cache rules), so a completed write is
    /// already durable.
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}
