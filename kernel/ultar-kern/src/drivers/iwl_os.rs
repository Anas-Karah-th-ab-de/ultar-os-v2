//! Intel-WLAN im Kern: die [`ultar_iwl_pcie::Platform`] des Kerntreibers `gen-iwl` – Register der
//! Karte über ihre identisch abgebildete BAR 0, DMA-Seiten in ihrer IOMMU-Domäne
//! (`iommu::dma_alloc`, Geräteadresse = Kernadresse), Zeit und Protokoll des Kerns. Läuft der
//! Treiber als Prozess (`ultar-wlantreiber`), stellt der Prozess dasselbe über das Geräte-Handle.

use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;
use ultar_iwl_pcie::Platform;

/// Die eine Karte im Betrieb: wo ihre Register liegen, ihre Domäne und was sie an Speicher bekommen hat.
pub struct Kern {
    bar: AtomicU64,
    dma: Mutex<Option<crate::iommu::DmaDev>>,
    bufs: Mutex<Vec<(u64, usize)>>,
}

static KERN: Kern = Kern { bar: AtomicU64::new(0), dma: Mutex::new(None), bufs: Mutex::new(Vec::new()) };

/// Die Karte an `bar` als Plattform des Treibers einsetzen (eine Karte je Kern; eine, die neu gesteckt wurde, darf an
/// anderer Stelle liegen).
pub fn install(bar: u64, dma: crate::iommu::DmaDev) {
    KERN.bar.store(bar, Ordering::Release);
    *KERN.dma.lock() = Some(dma);
    ultar_iwl_pcie::set_platform(&KERN);
}

impl Kern {
    /// Adresse des Registers; `None`, solange keine Karte eingesetzt ist.
    fn at(&self, off: u64) -> Option<u64> {
        Some(self.bar.load(Ordering::Relaxed)).filter(|b| *b != 0).map(|b| b + off)
    }
}

impl Platform for Kern {
    fn now_ms(&self) -> u64 {
        crate::arch::uptime_ms()
    }
    fn pause(&self) {
        crate::arch::pause()
    }
    fn sleep_us(&self, us: u64) {
        crate::arch::sleep_us(us)
    }
    fn log(&self, line: &str) {
        crate::kprintln!("[wlan] {line}");
    }
    fn read32(&self, off: u64) -> u32 {
        // SAFETY: BAR0 is identity-mapped uncached by the PCI scan; every offset the driver uses
        // lies in the CSR/HBUS window or the MSI-X cause registers of the 16-KiB BAR.
        self.at(off).map_or(u32::MAX, |a| unsafe { core::ptr::read_volatile(a as *const u32) })
    }
    fn write32(&self, off: u64, v: u32) {
        if let Some(a) = self.at(off) {
            // SAFETY: as in `read32`; writes go to documented CSR/HBUS registers only.
            unsafe { core::ptr::write_volatile(a as *mut u32, v) }
        }
    }
    fn dma(&self, pages: usize) -> Option<u64> {
        let dev = (*self.dma.lock())?;
        let a = crate::iommu::dma_alloc(dev, pages)?;
        crate::heap::kernel(|| self.bufs.lock().push((a, pages)));
        Some(a)
    }
    fn dma_reset(&self) {
        let bufs = core::mem::take(&mut *self.bufs.lock());
        bufs.into_iter().for_each(|(a, pages)| crate::iommu::dma_free(a, pages));
    }
    fn dma_write(&self, addr: u64, bytes: &[u8]) {
        // SAFETY: `addr` lies in a buffer from `dma` (identity-mapped kernel pages) large enough for
        // every offset the driver writes.
        unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), addr as *mut u8, bytes.len()) }
    }
    fn dma_read(&self, addr: u64, out: &mut [u8]) {
        if let [lo, hi] = out {
            // SAFETY: `addr` lies in a buffer from `dma` (identity-mapped kernel pages); the card
            // updates these 16-bit indices, so read them volatile in one access.
            let v = unsafe { core::ptr::read_volatile(addr as *const u16) };
            [*lo, *hi] = v.to_le_bytes();
            return;
        }
        if out.len() == 4 {
            // SAFETY: as above, a 32-bit field the card writes.
            let v = unsafe { core::ptr::read_volatile(addr as *const u32) };
            out.copy_from_slice(&v.to_le_bytes());
            return;
        }
        // SAFETY: `addr` lies in a buffer from `dma` and the driver keeps `addr + out.len()` within
        // it; the card has finished writing it (a received frame is read after its slot closed).
        unsafe { core::ptr::copy_nonoverlapping(addr as *const u8, out.as_mut_ptr(), out.len()) }
    }
    fn restart(&self) {
        super::gen_iwl::restart()
    }
    fn wide(&self) -> bool {
        super::gen_iwl::WIDE.load(core::sync::atomic::Ordering::Relaxed)
    }
}
