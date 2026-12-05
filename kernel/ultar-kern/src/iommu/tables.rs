//! The second-level page tables and the root/context tables of VT-d: identity pages for exactly
//! the given ranges, the walk that checks them, and the tables that point every requester at its
//! domain. Moved out of `iommu.rs`; the arithmetic itself is `ultar_iommu` (host-tested).

use super::{zero_page, Domain};
use ultar_iommu::{Page, PageSize};

/// Writes one identity page (4 KiB on level 1 or 2 MiB on level 2), read and write, into the
/// table at `root`; intermediate tables are made as needed. A 4 KiB page inside a 2 MiB page that
/// is already there is covered and left alone ([`ultar_iommu::normalize`] keeps the ranges apart,
/// so this does not happen with the tables [`build_slpt`] builds).
fn map(root: u64, levels: u32, page: Page) -> Option<()> {
    // Index einer Adresse auf Ebene `lvl` (1 = unterste 4-KiB-Ebene). 2-MiB-Seiten sitzen auf Ebene 2.
    let idx = |gpa: u64, lvl: u32| (gpa >> (12 + 9 * (lvl - 1))) & 0x1ff;
    let leaf = match page.size {
        PageSize::Large => 2,
        PageSize::Small => 1,
    };
    // Von der Wurzel (Ebene = levels) bis über die Blattebene hinabsteigen, Tabellen bei Bedarf anlegen.
    let mut tbl = root;
    let mut lvl = levels;
    while lvl > leaf {
        let e = tbl + idx(page.addr, lvl) * 8;
        // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
        let mut ent = unsafe { core::ptr::read_volatile(e as *const u64) };
        if ent & 1 != 0 && ent & (1 << 7) != 0 {
            // a 2 MiB page already covers this 4 KiB page
            return Some(());
        }
        if ent & 1 == 0 {
            let next = zero_page()?;
            ent = next | 0b11; // Lesen+Schreiben, zeigt auf nächste Tabelle
                               // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
            unsafe { core::ptr::write_volatile(e as *mut u64, ent) };
        }
        tbl = ent & 0x000f_ffff_ffff_f000;
        lvl -= 1;
    }
    // Blatt: Ebene 2 mit PS (Bit 7) für 2 MiB, Ebene 1 für 4 KiB; Lesen+Schreiben, 1:1
    let ps = if leaf == 2 { 1 << 7 } else { 0 };
    let e = tbl + idx(page.addr, leaf) * 8;
    // SAFETY: the table pages come from `zero_page` (fresh, identity-mapped kernel pages); the index stays inside the 4 KiB page.
    unsafe { core::ptr::write_volatile(e as *mut u64, page.addr | ps | 0b11) };
    Some(())
}

/// Builds one second-level table that maps exactly `ranges` 1:1, read and write: inclusive byte
/// ranges already passed through [`ultar_iommu::normalize`] (whole 4 KiB pages, sorted, apart,
/// below the table's limit). 2 MiB pages only for 2 MiB blocks wholly inside a range, 4 KiB pages
/// at unaligned edges ([`ultar_iommu::Pages`]): holes, MMIO and memory the firmware marks unusable
/// stay unmapped even where they share a 2 MiB block with RAM – a device that reaches for them
/// faults. `levels` = depth of the table (3 at 39 bits, 4 at 48 bits). Returns the root (phys).
pub(super) fn build_slpt(ranges: &[(u64, u64)], levels: u32) -> Option<u64> {
    let root = zero_page()?;
    for &(first, last) in ranges {
        for page in ultar_iommu::Pages::new(first, last) {
            map(root, levels, page)?;
        }
    }
    Some(root)
}

/// Whether the table at `root` translates the device address `gpa` (walks it like the unit does).
fn translates(root: u64, levels: u32, gpa: u64) -> bool {
    let mut tbl = root;
    let mut lvl = levels;
    loop {
        let e = tbl + ((gpa >> (12 + 9 * (lvl - 1))) & 0x1ff) * 8;
        // SAFETY: the table pages come from `zero_page` (identity-mapped kernel pages); the index stays inside the 4 KiB page.
        let ent = unsafe { core::ptr::read_volatile(e as *const u64) };
        if ent & 0b11 == 0 {
            return false;
        }
        if lvl == 1 || (lvl == 2 && ent & (1 << 7) != 0) {
            return true;
        }
        tbl = ent & 0x000f_ffff_ffff_f000;
        lvl -= 1;
    }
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
                if translates(root, levels, a) != want {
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
/// Busse ohne eigenes Gerät teilen eine Kontexttabelle. `aw` = Adressbreiten-Feld (001=39, 010=48 Bit).
pub(super) fn build_root(shared: u64, aw: u64, domains: &[Domain]) -> Option<u64> {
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
        let mine = domains.iter().filter(|d| d.bus as u64 == b);
        let ctx = if mine.clone().next().is_some() {
            let ctx = zero_page()?;
            fill(ctx);
            for d in mine {
                let (lo, hi) = ultar_iommu::context_entry(d.slpt, d.did, aw as u8);
                let i = (d.dev as u64 & 0x1f) << 3 | (d.func as u64 & 7);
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
