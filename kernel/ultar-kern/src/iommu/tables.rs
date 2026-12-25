//! The second-level page tables and the root/context tables of VT-d: identity pages for exactly
//! the given ranges, the walk that checks them, and the tables that point every requester at its
//! domain. Moved out of `iommu.rs`; the arithmetic itself is `ultar_iommu` (host-tested).

use super::{zero_page, Domain};

/// The kernel's table memory for [`ultar_iommu::table`]: identity-mapped physical pages. With
/// `flush`, every entry written is also written back from the caches (a unit without coherent page
/// walks, ECAP.C = 0, reads the tables from memory).
pub(super) struct Phys {
    pub(super) flush: bool,
    /// VT-d second-level or AMD-Vi I/O page table entries (whichever IOMMU the kernel drives).
    pub(super) format: ultar_iommu::table::Format,
}

impl Phys {
    /// Table memory in the format of the IOMMU the kernel drives; `flush` writes entries back to
    /// memory (units that do not snoop the caches).
    pub(super) fn new(flush: bool) -> Self {
        let format = if super::amd::on() { ultar_iommu::table::Format::AmdVi } else { ultar_iommu::table::Format::VtD };
        Phys { flush, format }
    }
}

impl ultar_iommu::table::Memory for Phys {
    fn read(&mut self, addr: u64) -> u64 {
        // SAFETY: table pages come from `zero_page` (identity-mapped kernel pages); the walk keeps
        // every index inside its 4 KiB page.
        unsafe { core::ptr::read_volatile(addr as *const u64) }
    }
    fn write(&mut self, addr: u64, v: u64) {
        // SAFETY: as in `read`.
        unsafe { core::ptr::write_volatile(addr as *mut u64, v) };
        if self.flush {
            // SAFETY: writes the cache line of a mapped kernel page back; no other effect.
            unsafe { core::arch::asm!("clflush [{0}]", "mfence", in(reg) addr) };
        }
    }
    fn zeroed_page(&mut self) -> Option<u64> {
        let p = zero_page()?;
        let empty = self.format.empty();
        if empty != 0 {
            for i in 0..512u64 {
                // SAFETY: the fresh, identity-mapped table page from `zero_page`; i < 512.
                unsafe { core::ptr::write_volatile((p + i * 8) as *mut u64, empty) };
            }
            super::flush_range(p, 4096);
        }
        Some(p)
    }
    fn format(&self) -> ultar_iommu::table::Format {
        self.format
    }
}

/// Builds one second-level table that maps exactly `ranges` 1:1, read and write: inclusive byte
/// ranges already passed through [`ultar_iommu::normalize`] (whole 4 KiB pages, sorted, apart,
/// below the table's limit). 2 MiB pages only for 2 MiB blocks wholly inside a range, 4 KiB pages
/// at unaligned edges ([`ultar_iommu::Pages`]): holes, MMIO and memory the firmware marks unusable
/// stay unmapped even where they share a 2 MiB block with RAM – a device that reaches for them
/// faults. `levels` = depth of the table (3 at 39 bits, 4 at 48 bits). Returns the root (phys).
pub(super) fn build_slpt(ranges: &[(u64, u64)], levels: u32) -> Option<u64> {
    let root = ultar_iommu::table::Memory::zeroed_page(&mut Phys::new(false))?;
    for &(first, last) in ranges {
        for page in ultar_iommu::Pages::new(first, last) {
            ultar_iommu::table::map(&mut Phys::new(false), root, levels, page)?;
        }
    }
    Some(root)
}

/// Self-check of a built table against its ranges: the first and last byte of every range are
/// translated, the byte before and after it are not. The number of edges checked, or the first
/// address that is wrong.
pub(super) fn check_edges(root: u64, levels: u32, ranges: &[(u64, u64)]) -> Result<usize, u64> {
    let limit = 1u64 << (12 + 9 * levels);
    let mut n = 0;
    for &(first, last) in ranges {
        for (a, want) in [
            (Some(first), true),
            (Some(last), true),
            (first.checked_sub(1), false),
            (last.checked_add(1).filter(|&a| a < limit), false),
        ] {
            if let Some(a) = a {
                if ultar_iommu::table::translates(&mut Phys::new(false), root, levels, a) != want {
                    return Err(a);
                }
                n += 1;
            }
        }
    }
    Ok(n)
}

/// The working memory of the firmware map as inclusive `(first, last)` byte ranges: the kinds
/// [`crate::mem::top`] counts (loader, boot services, conventional, runtime services, ACPI), i.e.
/// every page a driver's DMA buffer can lie in – not reserved memory, not the unusable kind, not
/// MMIO, not the holes between them.
pub(super) fn ram_regions(boot: &crate::efi::Boot) -> alloc::vec::Vec<(u64, u64)> {
    boot.regions()
        .filter(|d| matches!(d.typ, 1..=7 | 9 | 10) && d.pages != 0)
        .map(|d| (d.phys, d.phys + d.pages * crate::mem::PAGE - 1))
        .collect()
}

/// Baut Wurzel- und Kontexttabellen. Jedes Gerät in `domains` zeigt mit seiner eigenen Domain-ID auf
/// seine eigene zweite Ebene; **jede andere** Bus/Gerät/Funktion (Hotplug, DMA-Aliasse, leere
/// Steckplätze) auf die gemeinsame zweite Ebene `shared` (Domäne [`ultar_iommu::SHARED_DOMAIN`]).
/// Busse ohne eigenes Gerät teilen eine Kontexttabelle. Die Adresse jedes eigenen Kontexteintrags
/// kommt nach `Domain::ctx` (der Übergang auf den ganzen RAM schreibt ihn um). `aw` = Adressbreiten-Feld (001=39, 010=48 Bit).
pub(super) fn build_root(shared: u64, aw: u64, domains: &mut [Domain]) -> Option<u64> {
    let fill = |ctx: u64| {
        let (lo, hi) = ultar_iommu::context_entry(shared, ultar_iommu::SHARED_DOMAIN, aw as u8);
        for d in 0..256u64 {
            // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
            unsafe {
                core::ptr::write_volatile((ctx + d * 16) as *mut u64, lo);
                core::ptr::write_volatile((ctx + d * 16 + 8) as *mut u64, hi);
            }
        }
    };
    let common = zero_page()?;
    fill(common);
    let root = zero_page()?;
    for b in 0..256u64 {
        let ctx = if domains.iter().any(|d| d.bus as u64 == b) {
            let ctx = zero_page()?;
            fill(ctx);
            for d in domains.iter_mut().filter(|d| d.bus as u64 == b) {
                let (lo, hi) = ultar_iommu::context_entry(d.slpt, d.did, aw as u8);
                let i = (d.dev as u64 & 0x1f) << 3 | (d.func as u64 & 7);
                d.ctx = ctx + i * 16;
                d.want = [lo, hi, 0, 0];
                // SAFETY: as above; i < 256.
                unsafe {
                    core::ptr::write_volatile((ctx + i * 16) as *mut u64, lo);
                    core::ptr::write_volatile((ctx + i * 16 + 8) as *mut u64, hi);
                }
            }
            ctx
        } else {
            common
        };
        // Wurzeleintrag je Bus: present | Zeiger auf die Kontexttabelle
        // SAFETY: as above.
        unsafe { core::ptr::write_volatile((root + b * 16) as *mut u64, ctx | 1) };
    }
    Some(root)
}
