//! virtio 1.x über PCI (moderne Schnittstelle): Fähigkeiten lesen, Gerät aushandeln, geteilte Warteschlangen.
//! Grundlage für virtio-blk, virtio-net, virtio-rng, virtio-gpu (später -input) – Standard in VMs und Servern.

use crate::iommu::{dma_alloc, DmaDev};
use crate::mem::PAGE;
use crate::pci::PciDev;
use core::ptr::{read_volatile, write_volatile};
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{fence, AtomicU64, Ordering};
use ultar_ringe::virtq::{pending, Offen};

/// Used-ring entries rejected since boot (head not out, length past the chain, `used.idx` jump):
/// a broken or hostile device (PRE-PRODUCTION-REMEDIATION-PLAN 4.4).
pub static REJECTED: AtomicU64 = AtomicU64::new(0);

pub const VENDOR: u16 = 0x1af4;

/// virtio-Gerätetyp aus der PCI-Kennung (modern 0x1040+n, Übergang 0x1000..0x103f)
pub fn device_type(d: &PciDev) -> Option<u16> {
    if d.vendor != VENDOR {
        return None;
    }
    match d.device {
        0x1040..=0x107f => Some(d.device - 0x1040),
        0x1000 => Some(1),
        0x1001 => Some(2),
        0x1005 => Some(4),
        0x1009 => Some(9),
        _ => None,
    }
}

pub struct Transport {
    common: u64,
    notify: u64,
    notify_mul: u32,
    pub device: u64,
    /// The device as owner of its DMA buffers (`iommu::dma_alloc`).
    pub dma: DmaDev,
}

const ST_ACK: u8 = 1;
const ST_DRIVER: u8 = 2;
const ST_DRIVER_OK: u8 = 4;
const ST_FEATURES_OK: u8 = 8;
pub const F_VERSION_1: u64 = 1 << 32;
/// VIRTIO_F_ACCESS_PLATFORM (virtio 1.2 §6): the device's DMA goes through the platform's IOMMU.
/// Always taken when offered: the driver hands out device addresses from `iommu::dma_alloc`
/// (identity, address = physical address), which is right with and without translation. A device
/// that offers it refuses FEATURES_OK without it (QEMU `iommu_platform=on`).
const F_ACCESS_PLATFORM: u64 = 1 << 33;

/// Volatile access of width `T` at `a`. Every `a` in this file is built from a capability window
/// of the device (`Transport::new`: BAR address + offset, mapped uncached by the PCI scan) or from
/// a queue page (`dma_alloc` in `queue`, identity-mapped): `Transport` and `Queue` keep those bases
/// private and index the queue pages modulo `size` (every driver asks for at most 64 entries,
/// which fit in one page each: `debug_assert` in `queue`).
fn rd<T: Copy>(a: u64) -> T {
    // SAFETY: see above – a mapped, naturally aligned register or queue field of this device.
    unsafe { read_volatile(a as *const T) }
}
fn wr<T: Copy>(a: u64, v: T) {
    // SAFETY: as for `rd`.
    unsafe { write_volatile(a as *mut T, v) }
}
fn w8(a: u64, v: u8) {
    wr(a, v)
}
fn r8(a: u64) -> u8 {
    rd(a)
}
fn w16(a: u64, v: u16) {
    wr(a, v)
}
fn r16(a: u64) -> u16 {
    rd(a)
}
fn w32(a: u64, v: u32) {
    wr(a, v)
}
fn r32(a: u64) -> u32 {
    rd(a)
}
fn w64(a: u64, v: u64) {
    w32(a, v as u32);
    w32(a + 4, (v >> 32) as u32);
}

impl Transport {
    pub fn new(d: &PciDev) -> crate::driver::Result<Transport> {
        d.enable();
        let (mut common, mut notify, mut mul, mut device) = (0, 0, 0, 0);
        for (p, id) in d.caps() {
            if id != 0x09 {
                continue;
            }
            let typ = d.r8(p + 3);
            let bar = d.r8(p + 4) as usize;
            let off = d.r32(p + 8) as u64;
            let Some(Some(b)) = d.bars.get(bar) else { continue };
            if b.io {
                continue;
            }
            let a = b.addr + off;
            match typ {
                1 => common = a,
                2 => {
                    notify = a;
                    mul = d.r32(p + 16);
                }
                4 => device = a,
                _ => {}
            }
        }
        if common == 0 || notify == 0 {
            return Err("keine moderne virtio-Schnittstelle (nur Altgerät)".into());
        }
        Ok(Transport { common, notify, notify_mul: mul, device, dma: DmaDev::of(d) })
    }

    /// Zurücksetzen, Merkmale aushandeln. Liefert die angenommenen Merkmale.
    pub fn negotiate(&self, wanted: u64) -> crate::driver::Result<u64> {
        let c = self.common;
        w8(c + 20, 0);
        let mut n = 0;
        while r8(c + 20) != 0 && n < 1_000_000 {
            n += 1;
        }
        w8(c + 20, ST_ACK);
        w8(c + 20, ST_ACK | ST_DRIVER);
        w32(c, 0);
        let lo = r32(c + 4) as u64;
        w32(c, 1);
        let hi = r32(c + 4) as u64;
        let dev = lo | hi << 32;
        let take = dev & (wanted | F_VERSION_1 | F_ACCESS_PLATFORM);
        if take & F_VERSION_1 == 0 {
            return Err("Gerät kann virtio 1.0 nicht".into());
        }
        w32(c + 8, 0);
        w32(c + 12, take as u32);
        w32(c + 8, 1);
        w32(c + 12, (take >> 32) as u32);
        w8(c + 20, ST_ACK | ST_DRIVER | ST_FEATURES_OK);
        if r8(c + 20) & ST_FEATURES_OK == 0 {
            return Err("Merkmale abgelehnt".into());
        }
        Ok(take)
    }

    pub fn queue(&self, idx: u16, max: u16) -> crate::driver::Result<Queue> {
        let c = self.common;
        w16(c + 22, idx);
        let size = r16(c + 24).min(max);
        if size == 0 {
            return Err(alloc::format!("Warteschlange {idx} fehlt"));
        }
        w16(c + 24, size);
        let n = size as u64;
        let desc = dma_alloc(self.dma, 1).ok_or("kein Speicher")?;
        let avail = dma_alloc(self.dma, 1).ok_or("kein Speicher")?;
        let used = dma_alloc(self.dma, 1).ok_or("kein Speicher")?;
        debug_assert!(16 * n <= PAGE && 8 * n + 6 <= PAGE);
        w64(c + 32, desc);
        w64(c + 40, avail);
        w64(c + 48, used);
        let noff = r16(c + 30) as u64;
        w16(c + 28, 1);
        Ok(Queue { size, desc, avail, used, notify: self.notify + noff * self.notify_mul as u64, idx, last_used: 0, free_head: 0, writable: vec![0; size as usize], out: vec![None; size as usize] })
    }

    /// The entries of the message-interrupt table for a change of the configuration and for queue `idx` (virtio 1.2
    /// §4.1.5.1.2), before the queue is set up. `false`: the device did not take them.
    pub fn vectors(&self, config: u16, idx: u16, queue: u16) -> bool {
        let c = self.common;
        w16(c + 16, config);
        w16(c + 22, idx);
        w16(c + 26, queue);
        r16(c + 16) == config && r16(c + 26) == queue
    }

    /// Tells the device its queue `q` again after a reset and [`Transport::negotiate`]: empty, in its old pages.
    pub fn again(&self, q: &mut Queue) -> crate::driver::Result<()> {
        let c = self.common;
        w16(c + 22, q.idx);
        if r16(c + 24) < q.size {
            return Err(alloc::format!("Warteschlange {} fehlt", q.idx));
        }
        w16(c + 24, q.size);
        for page in [q.desc, q.avail, q.used] {
            // SAFETY: a ring page of this queue (`dma_alloc`); the device was reset and uses none of them.
            unsafe { core::ptr::write_bytes(page as *mut u8, 0, PAGE as usize) };
        }
        (q.last_used, q.free_head) = (0, 0);
        q.writable.fill(0);
        q.out.fill(None);
        w64(c + 32, q.desc);
        w64(c + 40, q.avail);
        w64(c + 48, q.used);
        w16(c + 28, 1);
        Ok(())
    }

    /// Device reset (status 0): the device stops using every queue. `false`: it did not confirm.
    pub fn reset(&self) -> bool {
        w8(self.common + 20, 0);
        let mut n = 0;
        while r8(self.common + 20) != 0 && n < 1_000_000 {
            n += 1;
        }
        r8(self.common + 20) == 0
    }

    pub fn ready(&self) {
        w8(self.common + 20, ST_ACK | ST_DRIVER | ST_FEATURES_OK | ST_DRIVER_OK)
    }
    pub fn dev_r8(&self, off: u64) -> u8 {
        r8(self.device + off)
    }
    pub fn dev_r32(&self, off: u64) -> u32 {
        r32(self.device + off)
    }
    /// A 64-bit field of the device configuration: two reads that belong together only while the
    /// configuration generation (common + 21) stays the same (virtio 1.2 §2.5.1).
    pub fn dev_r64(&self, off: u64) -> u64 {
        let mut v = 0;
        for _ in 0..100 {
            let vorher = r8(self.common + 21);
            v = self.dev_r32(off) as u64 | (self.dev_r32(off + 4) as u64) << 32;
            if r8(self.common + 21) == vorher {
                break;
            }
        }
        v
    }
}

/// Geteilte Warteschlange (split virtqueue)
pub struct Queue {
    pub size: u16,
    desc: u64,
    avail: u64,
    used: u64,
    notify: u64,
    idx: u16,
    last_used: u16,
    free_head: u16,
    /// Writable bytes of the chain behind each head (set by `submit`, offered again by `resubmit`).
    writable: Vec<u32>,
    /// Heads the device holds now, with their writable bytes (`ultar_ringe::virtq::Offen`).
    out: Vec<Option<u32>>,
}

pub struct Buf {
    pub addr: u64,
    pub len: u32,
    pub write: bool,
}

impl Queue {
    /// Gives the ring pages back. Only after the device was reset (it no longer uses the queue) and when the
    /// queue is not used again: from the `Drop` of the driver's device.
    pub fn free(&self) {
        for page in [self.desc, self.avail, self.used] {
            crate::iommu::dma_free(page, 1);
        }
    }
    /// Head of the next chain [`Queue::submit`] makes.
    pub fn next(&self) -> u16 {
        self.free_head
    }
    /// Kette von Puffern einstellen; liefert den Kopf-Index
    pub fn submit(&mut self, bufs: &[Buf]) -> u16 {
        let head = self.free_head;
        for (i, b) in bufs.iter().enumerate() {
            let di = (head as usize + i) % self.size as usize;
            let d = self.desc + di as u64 * 16;
            w64(d, b.addr);
            w32(d + 8, b.len);
            let mut flags = if b.write { 2 } else { 0 };
            if i + 1 < bufs.len() {
                flags |= 1;
            }
            w16(d + 12, flags);
            w16(d + 14, ((di + 1) % self.size as usize) as u16);
        }
        self.free_head = ((head as usize + bufs.len()) % self.size as usize) as u16;
        let w = bufs.iter().filter(|b| b.write).fold(0u32, |a, b| a.saturating_add(b.len));
        if let Some(slot) = self.writable.get_mut(head as usize) {
            *slot = w;
        }
        Offen::new(&mut self.out).offer(head, w);
        let aidx = r16(self.avail + 2);
        w16(self.avail + 4 + (aidx % self.size) as u64 * 2, head);
        fence(Ordering::SeqCst);
        w16(self.avail + 2, aidx.wrapping_add(1));
        fence(Ordering::SeqCst);
        head
    }
    /// Bereits beschriebenen Deskriptor erneut anbieten (Empfangspuffer nach dem Abholen)
    pub fn resubmit(&mut self, head: u16) {
        let w = self.writable.get(head as usize).copied().unwrap_or(0);
        Offen::new(&mut self.out).offer(head, w);
        let aidx = r16(self.avail + 2);
        w16(self.avail + 4 + (aidx % self.size) as u64 * 2, head);
        fence(Ordering::SeqCst);
        w16(self.avail + 2, aidx.wrapping_add(1));
        fence(Ordering::SeqCst);
    }
    pub fn kick(&self) {
        w16(self.notify, self.idx)
    }
    /// Fertige Anfrage abholen: (Kopf-Index, geschriebene Länge). Only what fits a chain the device
    /// holds is believed (`ultar_ringe::virtq`); a rejected entry is counted in [`REJECTED`] and
    /// passed over. A `used.idx` more than `size` ahead is never read: the queue stays silent.
    pub fn poll(&mut self) -> Option<(u16, u32)> {
        // at most one ring's worth of rejected entries per call (a device that keeps writing bad
        // entries must not hold the core)
        for _ in 0..self.size {
            fence(Ordering::SeqCst);
            let uidx = r16(self.used + 2);
            match pending(uidx, self.last_used, self.size) {
                Ok(0) => return None,
                Ok(_) => {}
                Err(_) => {
                    REJECTED.fetch_add(1, Ordering::Relaxed);
                    return None;
                }
            }
            let e = self.used + 4 + (self.last_used % self.size) as u64 * 8;
            let (id, len) = (r32(e), r32(e + 4));
            self.last_used = self.last_used.wrapping_add(1);
            match Offen::new(&mut self.out).take(id, len) {
                Ok(r) => return Some(r),
                Err(_) => {
                    REJECTED.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        None
    }
    /// Waits (up to `ms`) for the request with head `head`; completions of other heads are stale
    /// (a request whose wait ran out earlier) and are passed over, so a late completion can never
    /// be taken for the answer to a newer request.
    pub fn wait_for(&mut self, head: u16, ms: u64) -> Option<u32> {
        let end = crate::arch::uptime_ms() + ms;
        loop {
            match self.poll() {
                Some((id, len)) if id == head => return Some(len),
                // a stale completion; the time limit still holds (a device that keeps completing
                // other heads must not hold the core)
                Some(_) if crate::arch::uptime_ms() <= end => continue,
                Some(_) => return None,
                None if crate::arch::uptime_ms() > end => return None,
                None => crate::arch::pause(),
            }
        }
    }
    /// warten (mit Zeitgrenze in ms)
    pub fn wait(&mut self, ms: u64) -> Option<(u16, u32)> {
        let end = crate::arch::uptime_ms() + ms;
        loop {
            if let Some(r) = self.poll() {
                return Some(r);
            }
            if crate::arch::uptime_ms() > end {
                return None;
            }
            crate::arch::pause();
        }
    }
}
