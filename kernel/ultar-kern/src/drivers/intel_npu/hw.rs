//! Register and memory access of the NPU driver: MMIO over BAR0 (IP block) and BAR4 (buttress)
//! with bounds checks, and kernel pages for the NPU with explicit cache maintenance (the NPU's
//! accesses do not snoop the processor caches).

use crate::pci::PciDev;
use ultar_intel_npu::mem::{Mem, PAGE};
use ultar_intel_npu::{Hw, Reg, Space};

/// The two register blocks of one NPU.
pub struct Mmio {
    ip: (u64, u64),
    buttress: (u64, u64),
}

impl Mmio {
    /// A second handle on the same registers (for the interrupt handler).
    pub fn alias(&self) -> Mmio {
        Mmio { ip: self.ip, buttress: self.buttress }
    }

    /// Address of a register, if it is a 4-byte aligned offset inside its block.
    fn addr(&self, reg: Reg, width: u64) -> Option<u64> {
        let (base, size) = match reg.0 {
            Space::Ip => self.ip,
            Space::Buttress => self.buttress,
        };
        ((reg.1 as u64).is_multiple_of(width) && reg.1 as u64 + width <= size).then_some(base + reg.1 as u64)
    }

    /// The blocks of `d` (BAR0 and BAR4, page aligned memory BARs).
    pub fn of(d: &PciDev) -> Result<Mmio, &'static str> {
        let bar = |i: usize, what| {
            d.bars[i]
                .filter(|b| !b.io && b.addr != 0 && b.addr % 4096 == 0 && b.size >= 4096)
                .ok_or(what)
        };
        let ip = bar(0, "BAR0 (IP block) missing")?;
        let buttress = bar(4, "BAR4 (buttress) missing")?;
        Ok(Mmio {
            ip: (ip.addr, ip.size),
            buttress: (buttress.addr, buttress.size),
        })
    }
}

impl Hw for Mmio {
    fn read(&mut self, reg: Reg) -> u32 {
        let Some(a) = self.addr(reg, 4) else {
            return u32::MAX;
        };
        // SAFETY: `a` is a 4-byte aligned address inside a memory BAR of the NPU, which the PCI
        // scan identity-mapped as device memory; a volatile 32-bit load is the access the
        // hardware expects and has no effect on memory the kernel owns.
        unsafe { core::ptr::read_volatile(a as *const u32) }
    }

    fn write(&mut self, reg: Reg, val: u32) {
        let Some(a) = self.addr(reg, 4) else {
            crate::kprintln!("[intel-npu] write to {reg} refused (outside the block)");
            return;
        };
        // SAFETY: as in `read`; a volatile 32-bit store into the device's own register block.
        unsafe { core::ptr::write_volatile(a as *mut u32, val) }
    }

    fn write64(&mut self, reg: Reg, val: u64) {
        let Some(a) = self.addr(reg, 8) else {
            crate::kprintln!("[intel-npu] 64-bit write to {reg} refused (outside the block)");
            return;
        };
        // SAFETY: as in `read`; an 8-byte aligned volatile 64-bit store into the device's block
        // (the MMU's base registers are 64 bits wide).
        unsafe { core::ptr::write_volatile(a as *mut u64, val) }
    }

    fn delay_us(&mut self, us: u32) {
        crate::arch::sleep_us(us as u64);
    }

    fn now_us(&mut self) -> u64 {
        crate::arch::uptime_ns() / 1000
    }
}

/// Kernel pages for the NPU. Every page the logic touches came from [`KMem::alloc`].
pub struct KMem;

/// Writes back (and drops) the cache lines of `[start, start + len)`.
fn flush(start: u64, len: u64) {
    let mut a = start & !63;
    while a < start + len {
        // SAFETY: `a` lies in identity-mapped kernel pages this driver allocated; clflush only
        // writes the line back and invalidates it.
        unsafe { core::arch::x86_64::_mm_clflush(a as *const u8) };
        a += 64;
    }
    // SAFETY: a fence without memory operands.
    unsafe { core::arch::x86_64::_mm_mfence() };
}

impl Mem for KMem {
    fn alloc(&mut self, pages: usize) -> Option<u64> {
        let a = crate::mem::alloc_pages(pages)?;
        // the allocator zeroed through the cache; the NPU reads memory directly
        flush(a, pages as u64 * PAGE);
        Some(a)
    }

    fn free(&mut self, phys: u64, pages: usize) {
        crate::mem::free_run(phys, pages as u64);
    }

    fn write(&mut self, phys: u64, data: &[u8]) {
        // SAFETY: `phys..phys+len` lies in pages from `alloc` (the logic only addresses its own
        // buffers); the kernel maps RAM 1:1, so the physical address is the pointer.
        unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), phys as *mut u8, data.len()) };
        flush(phys, data.len() as u64);
    }

    fn read(&mut self, phys: u64, out: &mut [u8]) {
        flush(phys, out.len() as u64);
        // SAFETY: as in `write`; the lines were dropped, so the load sees what the NPU wrote.
        unsafe { core::ptr::copy_nonoverlapping(phys as *const u8, out.as_mut_ptr(), out.len()) };
    }
}
