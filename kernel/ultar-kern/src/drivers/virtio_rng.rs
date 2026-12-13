//! virtio-rng (virtio 1.2, Abschnitt 5.4): Zufall vom Wirt. Eine Warteschlange, der Wirt füllt angebotene Puffer.
//! Der Kern mischt den Zufall beim Start in seinen Vorrat (`arch::zufall_mischen`) und holt bei Bedarf nach.

use super::virtio::{device_type, Buf, Queue, Transport};
use crate::driver::{Driver, Result};
use crate::iommu::dma_alloc;
use crate::pci::PciDev;
use spin::Mutex;

pub struct Drv;
pub static DRV: Drv = Drv;

struct Rng {
    q: Queue,
    buf: u64,
    /// PCI address (bus, device, function).
    pci: (u8, u8, u8),
}

static RNG: Mutex<Option<Rng>> = Mutex::new(None);

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "virtio-rng"
    }
    fn matches(&self, d: &PciDev) -> bool {
        device_type(d) == Some(4)
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        let t = Transport::new(d)?;
        t.negotiate(0)?;
        let q = t.queue(0, 8)?;
        t.ready();
        let buf = dma_alloc(t.dma, 1).ok_or("kein Speicher")?;
        *RNG.lock() = Some(Rng {
            q,
            buf,
            pci: (d.bus, d.dev, d.func),
        });
        let mut z = [0u8; 32];
        let n = fuelle(&mut z);
        if n == 0 {
            *RNG.lock() = None;
            return Err("Wirt liefert keinen Zufall".into());
        }
        for c in z.chunks(8) {
            crate::arch::zufall_mischen(u64::from_le_bytes([
                c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7],
            ]));
        }
        crate::kprintln!("[virtio-rng] rng0: {n} Byte Zufall vom Wirt in den Vorrat gemischt");
        Ok(())
    }
}

/// Puffer mit Zufall vom Wirt füllen; liefert die Zahl der gefüllten Bytes (0 = kein Gerät/keine Antwort)
pub fn fuelle(aus: &mut [u8]) -> usize {
    let mut g = RNG.lock();
    let Some(r) = g.as_mut() else { return 0 };
    let mut fertig = 0;
    while fertig < aus.len() {
        let want = (aus.len() - fertig).min(4096) as u32;
        r.q.submit(&[Buf {
            addr: r.buf,
            len: want,
            write: true,
        }]);
        r.q.kick();
        let Some((_, n)) = r.q.wait(200) else { break };
        let n = (n.min(want)) as usize;
        if n == 0 {
            break;
        }
        // SAFETY: `r.buf` is the device's DMA page; `n <= want <= 4096` bytes the device filled, and
        // `aus[fertig..]` holds at least `want` bytes.
        unsafe {
            core::ptr::copy_nonoverlapping(r.buf as *const u8, aus[fertig..].as_mut_ptr(), n)
        };
        fertig += n;
    }
    fertig
}

/// The PCI address of the bound virtio-rng.
pub fn pci() -> Option<(u8, u8, u8)> {
    RNG.lock().as_ref().map(|r| r.pci)
}

/// For the interrupt remapping check (`iommu umleitung`, [`crate::iommu::ir::check`]): the device
/// writes `len` random bytes to the device address `addr` – an address in the interrupt window
/// (0xFEEx_xxxx) makes that write an interrupt message, as a malicious device would send one. The
/// Whether the request completed. `None`: no virtio-rng.
pub fn write_to(addr: u64, len: u32) -> Option<bool> {
    let mut g = RNG.lock();
    let r = g.as_mut()?;
    r.q.submit(&[Buf {
        addr,
        len,
        write: true,
    }]);
    r.q.kick();
    let done = r.q.wait(300).is_some();
    Some(done)
}

/// Prüfung der DMA-Trennung (Konsole `iommu probe`, OFFEN-PLAN 7.12): bietet dem Gerät eine Seite an,
/// die nicht in seiner Domäne liegt (gewöhnlicher Kernspeicher, `mem::alloc_pages`). Mit wirksamer
/// Trennung schreibt es nicht hinein, die Einheit zeichnet einen Fehler auf (`iommu::report`).
/// `Some(true)`: die Seite blieb unberührt. Das Gerät wird danach abgemeldet (der Wirt hält es nach
/// dem Fehler für defekt). `None`: kein virtio-rng.
pub fn dma_probe() -> Option<bool> {
    let mut g = RNG.lock();
    let r = g.as_mut()?;
    // NOT-DMA: on purpose outside the device's domain - the check proves the device cannot reach it
    let page = crate::mem::alloc_pages(1)?;
    // SAFETY: a page just allocated for this check, identity-mapped, 4096 bytes.
    unsafe { core::ptr::write_bytes(page as *mut u8, 0xa5, 4096) };
    r.q.submit(&[Buf {
        addr: page,
        len: 64,
        write: true,
    }]);
    r.q.kick();
    let _ = r.q.wait(500);
    // SAFETY: as above; the device may have written into it, so volatile.
    let kept =
        (0..64u64).all(|i| unsafe { core::ptr::read_volatile((page + i) as *const u8) } == 0xa5);
    // the page is not given back: a device that is not isolated could still write into it
    *g = None;
    Some(kept)
}
