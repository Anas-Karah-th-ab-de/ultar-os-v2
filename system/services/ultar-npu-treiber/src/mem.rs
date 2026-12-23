//! The NPU's registers and memory as the logic of `ultar_intel_npu` needs them, over the device
//! handle: [`Regs`] maps BAR 0 (IP) and BAR 4 (buttress) – a register the kernel does not map goes
//! through `reg_read32`/`reg_write32` – and [`Card`] hands out DMA buffers of the NPU's own IOMMU
//! domain by device address. The NPU does not snoop the processor's caches: every write is
//! flushed, every read sees memory after the lines were dropped (as the kernel driver does).

use std::collections::BTreeMap;
use std::io;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Device, DmaBuffer, Info, Registers};
use ultar_intel_npu::mem::Mem;
use ultar_intel_npu::{Hw, Reg, Space};

/// BAR of the NPU's own subsystems.
const BAR_IP: usize = 0;
/// BAR of power, clock and reset.
const BAR_BUTTRESS: usize = 4;

/// The two register blocks.
pub struct Regs {
    dev: &'static Device,
    ip: Option<Registers>,
    buttress: Option<Registers>,
    start: Instant,
}

fn map(dev: &Device, info: &Info, bar: usize) -> io::Result<Option<Registers>> {
    let b = info.bars[bar];
    if b.io || b.size < 0x1000 {
        return Err(io::Error::other(format!(
            "BAR {bar} fehlt ({} bytes)",
            b.size
        )));
    }
    if !b.mappable {
        return Ok(None);
    }
    match dev.map_bar(bar, 0, b.size as usize) {
        Ok(r) => Ok(Some(r)),
        // pages the kernel keeps (MSI-X structures): every register through the kernel then
        Err(e) if e.raw_os_error() == Some(13) => Ok(None),
        Err(e) => Err(e),
    }
}

impl Regs {
    /// Maps both blocks of the bound NPU.
    pub fn map(dev: &'static Device, info: &Info) -> io::Result<Regs> {
        Ok(Regs {
            dev,
            ip: map(dev, info, BAR_IP)?,
            buttress: map(dev, info, BAR_BUTTRESS)?,
            start: Instant::now(),
        })
    }

    fn block(&self, s: Space) -> (Option<&Registers>, usize) {
        match s {
            Space::Ip => (self.ip.as_ref(), BAR_IP),
            Space::Buttress => (self.buttress.as_ref(), BAR_BUTTRESS),
        }
    }
}

impl Hw for Regs {
    fn read(&mut self, reg: Reg) -> u32 {
        let off = reg.1 as usize;
        match self.block(reg.0) {
            (Some(r), _) => r.read32(off).unwrap_or(u32::MAX),
            (None, bar) => self.dev.reg_read32(bar, off as u64).unwrap_or(u32::MAX),
        }
    }

    fn write(&mut self, reg: Reg, val: u32) {
        let off = reg.1 as usize;
        let ok = match self.block(reg.0) {
            (Some(r), _) => r.write32(off, val),
            (None, bar) => self.dev.reg_write32(bar, off as u64, val).is_ok(),
        };
        if !ok {
            ultar_hal_pci::meldung!("ultar-npu-treiber: schreiben auf {reg} abgelehnt");
        }
    }

    fn delay_us(&mut self, us: u32) {
        let end = Instant::now() + Duration::from_micros(u64::from(us));
        if us >= 200 {
            std::thread::sleep(Duration::from_micros(u64::from(us)));
        }
        while Instant::now() < end {
            std::hint::spin_loop();
        }
    }

    fn now_us(&mut self) -> u64 {
        self.start.elapsed().as_micros() as u64
    }
}

/// DMA buffers of the NPU, by device address.
pub struct Card {
    dev: &'static Device,
    bufs: BTreeMap<u64, DmaBuffer<'static>>,
}

impl Card {
    /// No buffers yet.
    pub fn new(dev: &'static Device) -> Card {
        Card {
            dev,
            bufs: BTreeMap::new(),
        }
    }

    /// The buffer that holds `addr..addr + n`, and the offset in it.
    fn find(&self, addr: u64, n: usize) -> Option<(&DmaBuffer<'static>, usize)> {
        let (base, b) = self.bufs.range(..=addr).next_back()?;
        let off = usize::try_from(addr - base).ok()?;
        (off.checked_add(n)? <= b.len()).then_some((b, off))
    }
}

impl Mem for Card {
    fn alloc(&mut self, pages: usize) -> Option<u64> {
        let b = self
            .dev
            .dma(pages)
            .map_err(|e| ultar_hal_pci::meldung!("ultar-npu-treiber: dma {pages} seiten: {e}"))
            .ok()?;
        // zeroed through the cache; the NPU reads memory directly
        b.flush(0, b.len());
        let addr = b.device_address(0);
        self.bufs.insert(addr, b);
        Some(addr)
    }

    fn free(&mut self, phys: u64, _pages: usize) {
        // dropping the buffer gives it back (out of the NPU's domain first: the kernel)
        self.bufs.remove(&phys);
    }

    fn write(&mut self, phys: u64, data: &[u8]) {
        match self.find(phys, data.len()) {
            Some((b, off)) => {
                b.write_bytes(off, data);
                b.flush(off, data.len());
            }
            None => ultar_hal_pci::meldung!(
                "ultar-npu-treiber: schreiben ausserhalb der puffer ({} bytes)",
                data.len()
            ),
        }
    }

    fn read(&mut self, phys: u64, out: &mut [u8]) {
        match self.find(phys, out.len()) {
            Some((b, off)) => {
                b.flush(off, out.len());
                b.read_bytes(off, out);
            }
            None => out.fill(0),
        }
    }
}
