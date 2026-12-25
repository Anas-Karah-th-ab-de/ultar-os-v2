//! USB mass storage of the xHCI driver (Bulk-Only transport, SCSI) as a block device of the kernel.

use super::bulk::Way;
use super::unmap::{INQUIRY, UNMAP};
use super::{r32, w32, Hc};
use crate::driver::{BlockDev, Result, BLOCK};
use crate::iommu::dma_alloc;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

/// Mass storage figures since the last line (commands, bytes, milliseconds, slowest command, failures):
/// a line every 10 s while the disk is used, so a slow stick shows where its time goes.
static MSC: Mutex<(u64, u64, u64, u64, u64, u64)> = Mutex::new((0, 0, 0, 0, 0, 0));

fn msc_stat(len: usize, ms: u64, failed: bool) {
    let mut m = MSC.lock();
    m.0 += 1;
    m.1 += len as u64;
    m.2 += ms;
    m.3 = m.3.max(ms);
    m.4 += failed as u64;
    let now = crate::arch::uptime_ms();
    if m.5 == 0 {
        m.5 = now;
    }
    if now - m.5 >= 10_000 {
        crate::kprintln!("[usb-disk] in {} ms: {} commands, {} KiB, {} ms in them, slowest {} ms, {} failed", now - m.5, m.0, m.1 >> 10, m.2, m.3, m.4);
        *m = (0, 0, 0, 0, 0, now);
    }
}

pub(super) struct UsbDisk {
    /// Interface number of the mass storage interface (Bulk-Only Mass Storage Reset goes to it)
    iface: u16,
    name: String,
    hc: usize,
    slot: u32,
    din: u32,
    dout: u32,
    sectors: u64,
    bsize: usize,
    buf: u64,
    tag: u32,
    /// Read cache of whole 32-KiB windows (at most [`FENSTER_ZAHL`], most recent last). Without it the
    /// file systems read a stick in 4-KiB pieces, one SCSI command (~3.6 ms on G1) each: ~0.5 MB/s,
    /// the installer session from the stick took minutes to start (G1, 14.12.2026).
    fenster: Vec<(u64, Vec<u8>)>,
    /// Set when the device left its port ([`left`]); its slot may belong to another device then.
    left: alloc::sync::Arc<core::sync::atomic::AtomicBool>,
    /// The device refused SYNCHRONIZE CACHE: it has no cache of its own, nothing to flush.
    no_flush: bool,
    /// Most blocks one UNMAP names, 0: it has no such command; `None`: not asked yet (`unmap.rs`).
    pub(super) unmap: Option<u64>,
}

/// Pages of a disk's buffer: 64 KiB of data, then the page of the command and status blocks.
const BUF_PAGES: usize = 17;

/// A command the device ended with status 1 (CSW), the transport in order.
const REFUSED: &str = "SCSI-Status 1";
/// SYNCHRONIZE CACHE (10).
const SYNC_CACHE: u8 = 0x35;

/// The attached USB disks: controller, slot, their `left`, their name.
type Attached = (usize, u32, alloc::sync::Arc<core::sync::atomic::AtomicBool>, String);
static USB_DISKS: Mutex<Vec<Attached>> = Mutex::new(Vec::new());

/// Disks that were set up and are not in the list of all disks yet ([`enter`]).
static NEW: Mutex<Vec<UsbDisk>> = Mutex::new(Vec::new());

/// Notes a new disk. It gets its place later: the caller has the controllers, and whoever reads another stick has the
/// list of the disks and waits for the controllers – a stick that was put in while one was at work stopped the
/// machine until 25.12.2026.
pub(super) fn keep(disk: UsbDisk) {
    NEW.lock().push(disk);
}

/// The disks noted since the last call get their names and their places. The caller has no controller.
pub(super) fn enter() {
    let new = core::mem::take(&mut *NEW.lock());
    for mut disk in new {
        let n = BLOCK.lock().len();
        disk.name = crate::driver::disk_name(format!("usb{n}"));
        crate::kprintln!("[usb-disk] {}: {}", disk.name, disk.describe());
        USB_DISKS.lock().push((disk.hc, disk.slot, disk.left.clone(), disk.name.clone()));
        BLOCK.lock().push(Box::new(disk));
    }
}

/// The device in `slot` of controller `hc` left: its disk, if it was one, answers nothing any more.
pub(super) fn left(hc: usize, slot: u32) {
    NEW.lock().retain(|d| (d.hc, d.slot) != (hc, slot));
    USB_DISKS.lock().retain(|(h, s, left, _)| {
        let it = (*h, *s) == (hc, slot);
        if it {
            left.store(true, core::sync::atomic::Ordering::Release);
            crate::driver::LEFT.fetch_add(1, core::sync::atomic::Ordering::AcqRel);
        }
        !it
    });
}

/// Whether something holds a disk behind controller `hc` (a mounted file system, a mapping, the running system).
pub(super) fn held(hc: usize) -> bool {
    let names: Vec<String> = USB_DISKS.lock().iter().filter(|d| d.0 == hc).map(|d| d.3.clone()).collect();
    names.iter().any(|name| {
        let at = BLOCK.lock().iter().position(|b| b.name() == *name && !b.gone());
        at.is_some_and(|k| crate::driver::block_holder(k).is_some())
    })
}

/// Sectors of one read-ahead window (32 KiB, one Bulk-Only data phase as before).
const FENSTER: u64 = 64;
/// Windows kept (2 MiB).
const FENSTER_ZAHL: usize = 64;

impl UsbDisk {
    pub(super) fn new(hc: &mut Hc, slot: u32, din: u32, dout: u32, iface: u16) -> core::result::Result<UsbDisk, String> {
        let buf = dma_alloc(hc.dma, BUF_PAGES).ok_or("kein Speicher")?;
        let mut d = UsbDisk { iface, name: String::new(), hc: hc.index, slot, din, dout, sectors: 0, bsize: 512, buf, tag: 1, fenster: Vec::new(), left: Default::default(), no_flush: false, unmap: None };
        let mut way = Way::Held(hc);
        // Gerät bereit? (TEST UNIT READY, ggf. mehrfach)
        for _ in 0..10 {
            if d.scsi_once(&mut way, &[0u8; 6], 0, false).is_ok() {
                break;
            }
            crate::arch::sleep_us(100_000);
        }
        let mut cap = [0u8; 16];
        cap[0] = 0x25;
        d.scsi(&mut way, &cap[..10], 8, true).map_err(|e| format!("READ CAPACITY: {e}"))?;
        // SAFETY: `d.buf` is the disk's 17-page DMA buffer; READ CAPACITY put its 8 bytes there and
        // completed; the slice is dropped before the next transfer.
        let b = unsafe { core::slice::from_raw_parts(d.buf as *const u8, 8) };
        let last = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64;
        d.bsize = u32::from_be_bytes([b[4], b[5], b[6], b[7]]) as usize;
        d.sectors = last + 1;
        // (the kernel counts in sectors of 512 bytes: a block is a whole number of them, `read` divides by it)
        if !matches!(d.bsize, 512 | 1024 | 2048 | 4096) {
            return Err(format!("Sektoren zu {} Byte", d.bsize));
        }
        Ok(d)
    }

    /// Its size, for the log.
    pub(super) fn describe(&self) -> String {
        format!("{} MB", (self.sectors * self.bsize as u64) >> 20)
    }

    /// SCSI-Befehl über Bulk-Only, with the reset recovery of the Bulk-Only spec (5.3.4) and up to three
    /// attempts: a failed phase leaves the device waiting for a CBW it will never get, so it is reset
    /// (Bulk-Only Mass Storage Reset, both endpoints cleared) before the next try.
    fn scsi(&mut self, way: &mut Way, cb: &[u8], len: usize, input: bool) -> core::result::Result<usize, String> {
        let mut last = String::new();
        for _ in 0..3 {
            // a stick that was pulled out fails at once: each try cost its time-outs (10 s) under the
            // controller's lock, and the installer never got to say that its medium is gone
            if self.gone() || way.step(|hc| hc.gone(self.slot)).unwrap_or(true) {
                return Err("Geraet abgezogen".into());
            }
            let t0 = crate::arch::uptime_ms();
            let r = self.scsi_once(way, cb, len, input);
            msc_stat(len, crate::arch::uptime_ms() - t0, r.is_err());
            match r {
                Ok(n) => return Ok(n),
                Err(e) => last = e,
            }
            // the command came to its end and the device refused it: the transport is in order, so no reset
            // (Bulk-Only 5.3.3), only the reason is fetched, which also ends the condition. SYNCHRONIZE CACHE is
            // not asked again: the stick of G1 has no such command and was reset three times per write (23.12.2026)
            if last == REFUSED {
                let sense = self.sense(way);
                if cb[0] == SYNC_CACHE {
                    if !self.no_flush {
                        crate::kprintln!("[usb-disk] {}: no cache to flush (sense {:02x}/{:02x})", self.name, sense.0, sense.1);
                    }
                    self.no_flush = true;
                    return Err(last);
                }
                // a question or a hint it does not know: not asked again either
                if matches!(cb[0], INQUIRY | UNMAP) {
                    return Err(last);
                }
                last = format!("{REFUSED}, sense {:02x}/{:02x}", sense.0, sense.1);
                continue;
            }
            if way.step(|hc| hc.gone(self.slot)).unwrap_or(true) {
                return Err("Geraet abgezogen".into());
            }
            way.step(|hc| {
                let _ = hc.control(self.slot, 0x21, 0xFF, 0, self.iface, 0, 0);
                hc.recover(self.slot, self.din);
                hc.recover(self.slot, self.dout);
            });
        }
        Err(last)
    }

    /// REQUEST SENSE: (sense key, additional sense code); (0xff, 0xff) when the device gives none. The data
    /// part of the buffer is as before afterwards: a refused write is tried again from it.
    fn sense(&mut self, way: &mut Way) -> (u8, u8) {
        let mut kept = [0u8; 18];
        // SAFETY: the first 18 bytes of the disk's own 68-KiB DMA buffer; no transfer is under way.
        unsafe { core::ptr::copy_nonoverlapping(self.buf as *const u8, kept.as_mut_ptr(), kept.len()) };
        let r = self.scsi_once(way, &[3, 0, 0, 0, 18, 0], 18, true);
        let mut reply = [0u8; 18];
        // SAFETY: as above; the transfer has ended.
        unsafe {
            core::ptr::copy_nonoverlapping(self.buf as *const u8, reply.as_mut_ptr(), reply.len());
            core::ptr::copy_nonoverlapping(kept.as_ptr(), self.buf as *mut u8, kept.len());
        }
        if r.is_ok_and(|n| n >= 14) { (reply[2] & 15, reply[12]) } else { (0xff, 0xff) }
    }

    /// One SCSI command: CBW → Daten (im Puffer) → CSW
    fn scsi_once(&mut self, way: &mut Way, cb: &[u8], len: usize, input: bool) -> core::result::Result<usize, String> {
        let cbw = self.buf + 64 * 1024;
        // SAFETY: the CBW lies in page 17 of the disk's own DMA buffer (64 KiB + 64 < 68 KiB).
        unsafe { core::ptr::write_bytes(cbw as *mut u8, 0, 64) };
        self.tag = self.tag.wrapping_add(1);
        w32(cbw, 0x4342_5355);
        w32(cbw + 4, self.tag);
        w32(cbw + 8, len as u32);
        // SAFETY: bytes 12..15 + cb.len() (a CDB is at most 16 bytes) inside the 64-byte CBW above.
        unsafe {
            *((cbw + 12) as *mut u8) = if input { 0x80 } else { 0 };
            *((cbw + 14) as *mut u8) = cb.len() as u8;
            core::ptr::copy_nonoverlapping(cb.as_ptr(), (cbw + 15) as *mut u8, cb.len());
        }
        way.transfer((self.slot, self.dout), (cbw, 31), 2000).ok_or("CBW")?;
        let mut got = 0;
        if len > 0 {
            match way.transfer((self.slot, if input { self.din } else { self.dout }), (self.buf, len), 5000) {
                Some(n) => got = n,
                // a device that does not know the question stops the pipe (cleared by now) and says so in the CSW
                // (Bulk-Only 6.7.2)
                None if matches!(cb[0], INQUIRY | UNMAP) => {}
                None => return Err("Daten".into()),
            }
        }
        let csw = cbw + 512;
        // (a stick may take its time to let go of many blocks)
        let patience = if cb[0] == UNMAP { 10_000 } else { 2000 };
        way.transfer((self.slot, self.din), (csw, 13), patience).ok_or("CSW")?;
        if r32(csw) != 0x5342_5355 {
            return Err("CSW falsch".into());
        }
        // SAFETY: the 13-byte CSW at `cbw + 512` (same DMA page) was received; byte 12 is bStatus.
        let status = unsafe { *((csw + 12) as *const u8) };
        match status {
            0 => Ok(got),
            1 => Err(REFUSED.into()),
            _ => Err(format!("CSW: phase error ({status})")),
        }
    }

    fn rw(&mut self, write: bool, lba: u64, n: usize) -> core::result::Result<(), String> {
        let mut cb = [0u8; 10];
        cb[0] = if write { 0x2A } else { 0x28 };
        cb[2..6].copy_from_slice(&(lba as u32).to_be_bytes());
        cb[7..9].copy_from_slice(&(n as u16).to_be_bytes());
        self.command(&cb, n * self.bsize, !write).map(|_| ())
    }

    /// One command with `len` bytes of data in the buffer, on the disk's controller.
    fn command(&mut self, cb: &[u8], len: usize, input: bool) -> core::result::Result<usize, String> {
        let mut way = Way::Listed(self.hc, self.left.clone());
        self.scsi(&mut way, cb, len, input)
    }

    /// A command that sends the few bytes `data`.
    pub(super) fn send(&mut self, cb: &[u8], data: &[u8]) -> core::result::Result<(), String> {
        // (the buffer of a disk that left may be back with the allocator: `release`)
        if self.gone() || data.len() > 512 {
            return Err("Geraet abgezogen".into());
        }
        // SAFETY: at most 512 bytes into the 64-KiB data part of the disk's own DMA buffer; no transfer is under way.
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), self.buf as *mut u8, data.len()) };
        self.command(cb, data.len(), false).map(|_| ())
    }

    /// A command that answers with at most `N` bytes; what it left out is zero.
    pub(super) fn ask<const N: usize>(&mut self, cb: &[u8]) -> core::result::Result<[u8; N], String> {
        let got = self.command(cb, N, true)?.min(N);
        let mut answer = [0u8; N];
        // SAFETY: `got <= N` bytes (a page of data at most, `unmap.rs`) of the 64-KiB data part of the disk's own
        // DMA buffer; the transfer has ended.
        unsafe { core::ptr::copy_nonoverlapping(self.buf as *const u8, answer.as_mut_ptr(), got) };
        Ok(answer)
    }

    /// Forgets what was read of the sectors `lba..end`: they are read again from the device.
    pub(super) fn forget(&mut self, lba: u64, end: u64) {
        self.fenster.retain(|(b, _)| *b + FENSTER <= lba || *b >= end);
    }

    /// 512-byte sectors in one block of the device.
    pub(super) fn per_block(&self) -> u64 {
        (self.bsize / 512).max(1) as u64
    }
}

impl UsbDisk {
    /// Reads through the window cache (512-byte sectors): every window is one 32-KiB READ(10), the
    /// last window of the device is shorter.
    fn read_fenster(&mut self, lba: u64, buf: &mut [u8]) -> Result<()> {
        let mut done = 0usize;
        while done < buf.len() {
            let s = lba + (done / 512) as u64;
            let base = s - s % FENSTER;
            let at = match self.fenster.iter().position(|(b, _)| *b == base) {
                Some(i) => {
                    let w = self.fenster.remove(i);
                    self.fenster.push(w);
                    self.fenster.len() - 1
                }
                None => {
                    let n = FENSTER.min(self.sectors.saturating_sub(base)) as usize;
                    if n == 0 {
                        return Err("Lesen hinter dem Ende".into());
                    }
                    self.rw(false, base, n)?;
                    let mut w = alloc::vec![0u8; n * 512];
                    // SAFETY: READ(10) of `n <= 64` sectors put `n * 512 <= 32 KiB` bytes into the
                    // 64-KiB data part of the disk's own DMA buffer.
                    unsafe { core::ptr::copy_nonoverlapping(self.buf as *const u8, w.as_mut_ptr(), w.len()) };
                    if self.fenster.len() >= FENSTER_ZAHL {
                        self.fenster.remove(0);
                    }
                    self.fenster.push((base, w));
                    self.fenster.len() - 1
                }
            };
            let w = &self.fenster[at].1;
            let off = ((s - base) * 512) as usize;
            if off >= w.len() {
                return Err("Lesen hinter dem Ende".into());
            }
            let n = (w.len() - off).min(buf.len() - done);
            buf[done..done + n].copy_from_slice(&w[off..off + n]);
            done += n;
        }
        Ok(())
    }
}

impl BlockDev for UsbDisk {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn sectors(&self) -> u64 {
        self.sectors * self.bsize as u64 / 512
    }
    fn sector_size(&self) -> usize {
        512
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<()> {
        if self.bsize == 512 {
            return self.read_fenster(lba, buf);
        }
        // Kern rechnet in 512-Byte-Sektoren; Gerät evtl. größer
        let per = self.bsize / 512;
        for (i, chunk) in buf.chunks_mut(32 * 1024).enumerate() {
            let s = lba + (i * 64) as u64;
            let first = s / per as u64;
            let last = (s + (chunk.len() / 512) as u64).div_ceil(per as u64);
            self.rw(false, first, (last - first) as usize)?;
            let off = ((s % per as u64) * 512) as usize;
            // SAFETY: `off < bsize <= 4096` and the chunk is at most 32 KiB: inside the 64-KiB data part.
            unsafe { core::ptr::copy_nonoverlapping((self.buf + off as u64) as *const u8, chunk.as_mut_ptr(), chunk.len()) };
        }
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<()> {
        // (the buffer of a disk that left may be back with the allocator: `release`)
        if self.gone() {
            return Err("Geraet abgezogen".into());
        }
        if self.bsize != 512 {
            return Err("Schreiben nur bei 512-Byte-Sektoren".into());
        }
        for (i, chunk) in buf.chunks(32 * 1024).enumerate() {
            // SAFETY: at most 32 KiB into the 64-KiB data part of the disk's own DMA buffer.
            unsafe { core::ptr::copy_nonoverlapping(chunk.as_ptr(), self.buf as *mut u8, chunk.len()) };
            self.rw(true, lba + (i * 64) as u64, chunk.len() / 512)?;
        }
        // written windows are read again from the device
        self.forget(lba, lba + (buf.len() / 512) as u64);
        Ok(())
    }
    /// The device left: its buffer and its read cache go back. Every access fails before it touches them
    /// (`write` above, `scsi` for the rest), and the caller holds the list of disks, so none is under way.
    fn release(&mut self) {
        if self.gone() && self.buf != 0 {
            crate::iommu::dma_free(core::mem::take(&mut self.buf), BUF_PAGES);
            self.fenster = Vec::new();
        }
    }
    fn gone(&self) -> bool {
        self.left.load(core::sync::atomic::Ordering::Acquire)
    }
    /// SYNCHRONIZE CACHE (10): what the stick holds in its cache goes to its memory (a writable
    /// FAT/exFAT/ext4 of a removable drive, `fs_rw.rs`). A stick that refuses the command (SCSI
    /// status, no cache of its own) has nothing to flush; a failed transfer is an error.
    fn flush(&mut self) -> Result<()> {
        if self.no_flush {
            return Ok(());
        }
        match self.command(&[SYNC_CACHE, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0, false) {
            Ok(_) => Ok(()),
            Err(e) if e == REFUSED => Ok(()),
            Err(e) => Err(e),
        }
    }
    fn discards(&mut self) -> u64 {
        self.unmap_most()
    }
    fn discard(&mut self, lba: u64, count: u64) -> Result<()> {
        self.unmap_blocks(lba, count)
    }
}

impl Drop for UsbDisk {
    fn drop(&mut self) {
        if self.buf != 0 {
            crate::iommu::dma_free(self.buf, BUF_PAGES);
        }
    }
}
