//! virtio-blk: Festplatten in VMs und Cloud-Servern.

use super::virtio::{device_type, Buf, Queue, Transport};
use crate::driver::{BlockDev, Driver, Result, BLOCK};
use crate::iommu::{dma_alloc, dma_free};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use ultar_ringe::neustart::Versuche;

pub struct Drv;
pub static DRV: Drv = Drv;

struct Disk {
    name: String,
    /// The device, to set it up again.
    dev: PciDev,
    q: Queue,
    sectors: u64,
    /// DMA-Seite: Kopf (16 B) + Status (1 B); Daten in eigener Seite
    req: u64,
    data: u64,
    /// A request ran out: the device still owns `req` and `data`, and nothing is sent before it was reset.
    haengt: bool,
    versuche: Versuche,
}

/// How long one request may take. A busy host can hold a request for seconds; the limit only
/// bounds a device that hangs.
const REQUEST_MS: u64 = 10_000;
const T_IN: u32 = 0;
const T_OUT: u32 = 1;

impl Disk {
    /// The device does not answer: reset it – confirmed, it uses no buffer any more (virtio 1.2 §2.1) – and set it
    /// up again with an empty queue; at most three times in ten minutes. Without a confirmed reset every access
    /// fails and touches no buffer (as `nvme/start.rs`, OFFEN-PLAN 7.18).
    fn neustart(&mut self) -> Result<()> {
        if !self.versuche.noch_einmal(crate::arch::uptime_ms()) {
            return Err("virtio-blk: keine Antwort".into());
        }
        let t = Transport::new(&self.dev)?;
        if !t.reset() {
            return Err("Gerät bestätigt das Rücksetzen nicht".into());
        }
        t.negotiate(0)?;
        t.again(&mut self.q)?;
        t.ready();
        self.haengt = false;
        crate::kprintln!("[virtio-blk] {}: keine Antwort, neu gestartet", self.name);
        Ok(())
    }

    /// One request of `n` bytes (at most the 16 pages of `data`) from `sector` on; for a write (`put`) its data are
    /// placed first. A device that does not answer is restarted, and the request given once more.
    fn anfrage(&mut self, typ: u32, sector: u64, n: u32, put: Option<&[u8]>) -> Result<()> {
        for versuch in 0..2 {
            if self.haengt {
                self.neustart()?;
            }
            // SAFETY: `req` is this disk's own DMA page (`probe`), `data` its 16 pages, and a chunk is at most 64 KiB; the
            // header (16 bytes) and the status byte at 16 lie in `req`. No request is in flight: the last one completed,
            // or the device was reset since.
            unsafe {
                if let Some(p) = put {
                    core::ptr::copy_nonoverlapping(p.as_ptr(), self.data as *mut u8, p.len());
                }
                core::ptr::write_volatile(self.req as *mut u32, typ);
                core::ptr::write_volatile((self.req + 4) as *mut u32, 0);
                core::ptr::write_volatile((self.req + 8) as *mut u64, sector);
                core::ptr::write_volatile((self.req + 16) as *mut u8, 0xff);
            }
            let head = self.q.submit(&[Buf { addr: self.req, len: 16, write: false }, Buf { addr: self.data, len: n, write: typ == T_IN }, Buf { addr: self.req + 16, len: 1, write: true }]);
            self.q.kick();
            if self.q.wait_for(head, REQUEST_MS).is_some() {
                // SAFETY: the status byte in the request page, written by the device for the completed request.
                return match unsafe { core::ptr::read_volatile((self.req + 16) as *const u8) } {
                    0 => Ok(()),
                    st => Err(format!("{} (Status {st})", if typ == T_IN { "Lesefehler" } else { "Schreibfehler" })),
                };
            }
            self.haengt = true;
            if versuch == 1 {
                break;
            }
        }
        Err("Zeitüberschreitung".into())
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
        let sectors = t.dev_r64(0);
        let req = dma_alloc(t.dma, 1).ok_or("kein Speicher")?;
        let data = dma_alloc(t.dma, 16).ok_or("kein Speicher")?;
        let mut bl = BLOCK.lock();
        let name = crate::driver::disk_name(format!("vd{}", (b'a' + bl.len() as u8) as char));
        crate::kprintln!("[virtio-blk] {name}: {} MB", sectors / 2048);
        bl.push(Box::new(Disk { name, dev: d.clone(), q, sectors, req, data, haengt: false, versuche: Versuche::default() }));
        Ok(())
    }
    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }
    /// Teardown: device reset (virtio 1.2 §2.1: the device stops using the queue).
    fn remove(&self, d: &PciDev) -> Result<()> {
        if Transport::new(d)?.reset() {
            Ok(())
        } else {
            Err(String::from("reset not confirmed"))
        }
    }
}

/// Queue and buffers go back (only after `remove` reset the device).
impl Drop for Disk {
    fn drop(&mut self) {
        self.q.free();
        dma_free(self.req, 1);
        dma_free(self.data, 16);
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
            self.anfrage(T_IN, lba + i as u64 * 128, chunk.len() as u32, None)?;
            // SAFETY: a chunk is at most 64 KiB = the 16 DMA pages of `data`; the request completed.
            unsafe { core::ptr::copy_nonoverlapping(self.data as *const u8, chunk.as_mut_ptr(), chunk.len()) };
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<()> {
        buf.chunks(64 * 1024).enumerate().try_for_each(|(i, chunk)| self.anfrage(T_OUT, lba + i as u64 * 128, chunk.len() as u32, Some(chunk)))
    }
    /// No feature is negotiated, VIRTIO_BLK_F_FLUSH included: without it the device works
    /// write-through (virtio block device, write cache rules), so a completed write is
    /// already durable.
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}
