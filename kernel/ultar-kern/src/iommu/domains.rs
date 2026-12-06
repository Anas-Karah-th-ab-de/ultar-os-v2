//! Building the tables of [`super::init`]: the whole-RAM table (transition), the shared domain 1
//! with the RMRR regions, and one domain per device of the scan with only its own RMRR (its DMA
//! buffers come later with `dma_alloc`); the edge check of every table and the boot lines.

use super::dmar::{reserved_regions, Rmrr};
use super::tables::{build_root, build_slpt, check_edges, ram_regions};
use super::{Domain, DOMAINS, FULL, LEVELS, SHARED};
use core::sync::atomic::Ordering;

/// What [`build`] made: the root table, the number of range edges checked, of device domains, the
/// ranges of the whole-RAM table and the number of RAM regions.
pub(super) struct Built {
    pub(super) root: u64,
    pub(super) edges: usize,
    pub(super) own: usize,
    pub(super) ranges: alloc::vec::Vec<(u64, u64)>,
    pub(super) ram_n: usize,
}

/// Builds and checks every table from the DMAR `t`, the firmware map and the scan, and keeps the
/// domains ([`DOMAINS`], [`SHARED`], [`FULL`], [`LEVELS`]); `None` (with a line): no memory, or a
/// table failed its check – then nothing is switched on.
pub(super) fn build(
    t: u64,
    boot: &crate::efi::Boot,
    devs: &[crate::pci::PciDev],
    did_count: u32,
    (levels, aw): (u32, u64),
) -> Option<Built> {
    let reserved = reserved_regions(t);
    for r in &reserved {
        crate::kprintln!(
            "[iommu] reserved region {:#x}..={:#x} stays reachable (RMRR) for {} scope(s)",
            r.first,
            r.last,
            r.scopes.len()
        );
    }
    let (ranges, ram_n) = dma_ranges(&reserved, boot, levels);
    let all_rmrr = normalized(reserved.iter().map(|r| (r.first, r.last)).collect(), levels);
    let tables = build_slpt(&ranges, levels)
        .zip(build_slpt(&all_rmrr, levels))
        .zip(device_domains(devs, did_count, &reserved, levels));
    let Some(((full, shared), built)) = tables else {
        crate::kprintln!("[iommu] no memory for page tables - DMA drivers stay locked");
        return None;
    };
    let mut check: alloc::vec::Vec<(u64, &[(u64, u64)])> =
        alloc::vec![(full, &ranges[..]), (shared, &all_rmrr[..])];
    check.extend(built.iter().map(|(d, own)| (d.slpt, &own[..])));
    let edges = checked_edges(&check, levels)?;
    let mut domains: alloc::vec::Vec<Domain> = built.into_iter().map(|(d, _)| d).collect();
    let Some(root) = build_root(shared, aw, &mut domains) else {
        crate::kprintln!("[iommu] no memory for the root table - DMA drivers stay locked");
        return None;
    };
    let own = domains.len();
    *DOMAINS.lock() = domains;
    *SHARED.lock() = (shared, space_of(&all_rmrr));
    FULL.store(full, Ordering::Relaxed);
    LEVELS.store(levels, Ordering::Relaxed);
    Some(Built { root, edges, own, ranges, ram_n })
}

/// RAM of the firmware map and every reserved region (RMRR), as whole 4 KiB pages, sorted,
/// merged and cut at the table's limit: what the whole-RAM table ([`FULL`]) maps; with the number
/// of RAM regions.
fn dma_ranges(
    reserved: &[Rmrr],
    boot: &crate::efi::Boot,
    levels: u32,
) -> (alloc::vec::Vec<(u64, u64)>, usize) {
    let ram = ram_regions(boot);
    let ram_n = ram.len();
    let ranges = normalized(
        ram.iter().copied().chain(reserved.iter().map(|r| (r.first, r.last))).collect(),
        levels,
    );
    (ranges, ram_n)
}

/// `r` through [`ultar_iommu::normalize`] for a table of depth `levels`.
fn normalized(mut r: alloc::vec::Vec<(u64, u64)>, levels: u32) -> alloc::vec::Vec<(u64, u64)> {
    let kept = ultar_iommu::normalize(&mut r, 1u64 << (12 + 9 * levels));
    r.truncate(kept);
    r
}

/// The bookkeeping of a table that maps `ranges` (one user per page, never removed).
fn space_of(ranges: &[(u64, u64)]) -> ultar_iommu::space::Space {
    let mut s = ultar_iommu::space::Space::new();
    for &(first, last) in ranges {
        s.add(first >> 12, last >> 12);
    }
    s
}

/// A domain of its own for every device of the scan: own domain id, own second-level table with
/// only the RMRR regions the firmware names for this device; its DMA buffers come with
/// `dma_alloc`. A device beyond the domain ids stays in the shared domain. With each domain the
/// ranges its table maps (for the edge check); `None`: no memory for a table.
fn device_domains(
    devs: &[crate::pci::PciDev],
    did_count: u32,
    reserved: &[Rmrr],
    levels: u32,
) -> Option<alloc::vec::Vec<(Domain, alloc::vec::Vec<(u64, u64)>)>> {
    let mut domains = alloc::vec::Vec::new();
    for (i, d) in devs.iter().enumerate() {
        let Some(did) = ultar_iommu::device_domain(i, did_count) else {
            crate::kprintln!(
                "[iommu] {}: no domain id left (units offer {did_count}) - shared domain",
                d.id()
            );
            continue;
        };
        let own = normalized(
            reserved
                .iter()
                .filter(|r| r.for_device(d.bus, d.dev, d.func))
                .map(|r| (r.first, r.last))
                .collect(),
            levels,
        );
        let slpt = build_slpt(&own, levels)?;
        domains.push((
            Domain {
                bus: d.bus,
                dev: d.dev,
                func: d.func,
                did,
                slpt,
                ctx: 0,
                space: space_of(&own),
                driver: None,
                full: false,
            },
            own,
        ));
    }
    Some(domains)
}

/// The tables must end exactly at the ranges' edges, otherwise nothing is switched on: every
/// `(table, ranges)` pair is walked; the number of edges checked, or `None` (with a line) at the
/// first wrong one.
fn checked_edges(tables: &[(u64, &[(u64, u64)])], levels: u32) -> Option<usize> {
    let mut edges = 0;
    for &(slpt, ranges) in tables {
        match check_edges(slpt, levels, ranges) {
            Ok(e) => edges += e,
            Err(a) => {
                crate::kprintln!("[iommu] table check failed at {a:#x} - DMA drivers stay locked");
                return None;
            }
        }
    }
    Some(edges)
}

/// Boot lines: the devices with a domain of their own and the first ranges the table check saw.
pub(super) fn print_domains(own: usize, edges: usize, ranges: &[(u64, u64)]) {
    let mut line = alloc::string::String::new();
    for d in DOMAINS.lock().iter() {
        line.push_str(&alloc::format!(
            " {:02x}:{:02x}.{}={}",
            d.bus,
            d.dev,
            d.func,
            d.did
        ));
    }
    crate::kprintln!(
        "[iommu] {own} device domain(s), the rest in domain {}:{line}",
        ultar_iommu::SHARED_DOMAIN
    );
    let mut r = alloc::string::String::new();
    for (first, last) in ranges.iter().take(8) {
        r.push_str(&alloc::format!(" {first:#x}..={last:#x}"));
    }
    crate::kprintln!(
        "[iommu] table check: {edges} range edges exact (4 KiB pages at unaligned edges), whole-RAM table:{r}"
    );
    let mut list = alloc::string::String::new();
    for n in super::dma::UEBERGANG {
        list.push_str(" ");
        list.push_str(n);
    }
    if list.is_empty() {
        list.push_str(" none");
    }
    crate::kprintln!(
        "[iommu] device domains map only their DMA buffers (dma_alloc) and their RMRR; transition list (whole RAM until converted):{list}"
    );
}

