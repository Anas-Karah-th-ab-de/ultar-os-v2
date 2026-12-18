//! Intel-WLAN im Kern: die [`ultar_iwl_pcie::Platform`] des Kerntreibers `gen-iwl` – Register der
//! Karte über ihre identisch abgebildete BAR 0, DMA-Seiten in ihrer IOMMU-Domäne
//! (`iommu::dma_alloc`, Geräteadresse = Kernadresse), Zeit und Protokoll des Kerns. Läuft der
//! Treiber als Prozess (`ultar-wlantreiber`), stellt der Prozess dasselbe über das Geräte-Handle.

use ultar_iwl_pcie::Platform;

/// Die eine Karte im Betrieb.
pub struct Kern {
    pub bar: u64,
    pub dma: crate::iommu::DmaDev,
}

static KERN: spin::Once<Kern> = spin::Once::new();

/// Die Karte an `bar` als Plattform des Treibers einsetzen (nur der erste Aufruf zählt: eine Karte).
pub fn install(bar: u64, dma: crate::iommu::DmaDev) {
    ultar_iwl_pcie::set_platform(KERN.call_once(|| Kern { bar, dma }));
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
        unsafe { core::ptr::read_volatile((self.bar + off) as *const u32) }
    }
    fn write32(&self, off: u64, v: u32) {
        // SAFETY: as in `read32`; writes go to documented CSR/HBUS registers only.
        unsafe { core::ptr::write_volatile((self.bar + off) as *mut u32, v) }
    }
    fn dma(&self, pages: usize) -> Option<u64> {
        crate::iommu::dma_alloc(self.dma, pages)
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
