//! The tables of an AMD IOMMU: the shared domain with every unity region, one domain per device of
//! the scan with only its own unity regions, the interrupt tables, and the device table that
//! points every requester id at its domain (every id without a device of the scan at the shared
//! domain, its interrupts aborted).

use super::super::domains::{checked_edges, normalized, space_of};
use super::super::tables::{build_slpt, ram_regions};
use super::super::{zero_page, Domain, DOMAINS, LEVELS, SHARED};
use super::{hw, irq, requester, write_dte, ALIAS_LOCKED};
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

/// What [`build`] made.
pub(in super::super) struct Built {
    /// Physical address of the device table.
    pub(in super::super) devtab: u64,
    /// Every domain id in use (shared first): invalidated when a unit switches on.
    pub(in super::super) dids: Vec<u16>,
    /// Requester ids with an entry of their own in the device table: named when a unit switches on.
    pub(in super::super) reqs: Vec<u16>,
    /// Devices with a domain of their own.
    pub(in super::super) own: usize,
    /// Range edges the table check walked.
    pub(in super::super) edges: usize,
    /// RAM and unity regions (for the boot line).
    pub(in super::super) ranges: Vec<(u64, u64)>,
    /// RAM regions of the firmware map.
    pub(in super::super) ram_n: usize,
    /// Unity regions the IVRS names.
    pub(in super::super) unity: usize,
    /// Top of memory in MiB.
    pub(in super::super) top_mib: u64,
}

/// Domain ids an AMD IOMMU offers (16 bits; 0 is not used).
const DOMAIN_IDS: u32 = 0xffff;

/// Builds every table; `None` (with a line) without memory or when a table check fails – the
/// drivers then stay locked.
pub(in super::super) fn build(
    regions: &[hw::Region],
    boot: &crate::efi::Boot,
    devs: &[crate::pci::PciDev],
    remap: bool,
) -> Option<Built> {
    let levels = hw::LEVELS;
    for r in regions {
        crate::kprintln!("[iommu] AMD-Vi unity region {:#x}..={:#x} stays reachable for {}", r.first, r.last, match r.devs {
            None => alloc::string::String::from("every device"),
            Some((f, l)) => alloc::format!("device ids {f:#06x}..={l:#06x}"),
        });
    }
    let all_unity = normalized(regions.iter().map(|r| (r.first, r.last)).collect(), levels);
    let shared = build_slpt(&all_unity, levels);
    let own = device_domains(regions, devs, levels);
    let (Some(shared), Some(own)) = (shared, own) else {
        crate::kprintln!("[iommu] AMD-Vi: no memory for page tables - DMA drivers stay locked");
        return None;
    };
    let mut check: Vec<(u64, &[(u64, u64)])> = alloc::vec![(shared, &all_unity[..])];
    check.extend(own.iter().map(|(d, r)| (d.slpt, &r[..])));
    let edges = checked_edges(&check, levels)?;
    let mut domains: Vec<Domain> = own.into_iter().map(|(d, _)| d).collect();
    lock_shared_aliases(&domains);
    let Some(devtab) = device_table(shared, &mut domains, remap) else {
        crate::kprintln!("[iommu] AMD-Vi: no memory for the device table or an interrupt table - DMA drivers stay locked");
        return None;
    };
    let mut dids = alloc::vec![ultar_iommu::SHARED_DOMAIN];
    dids.extend(domains.iter().map(|d| d.did));
    let reqs = domains.iter().filter(|d| d.ctx != 0).map(|d| requester(hw::devid(d.bus, d.dev, d.func))).collect();
    let n = domains.len();
    *DOMAINS.lock() = domains;
    *SHARED.lock() = (shared, space_of(&all_unity));
    LEVELS.store(levels, Ordering::Relaxed);
    super::super::neu::note(DOMAIN_IDS, 0);
    let ram = ram_regions(boot);
    let ranges = normalized(ram.iter().copied().chain(all_unity.iter().copied()).collect(), levels);
    Some(Built { devtab, dids, reqs, own: n, edges, ranges, ram_n: ram.len(), unity: regions.len(), top_mib: crate::mem::top(boot) >> 20 })
}

/// One domain per device of the scan with the unity regions for it (by its own id or the id its
/// requests carry).
fn device_domains(
    regions: &[hw::Region],
    devs: &[crate::pci::PciDev],
    levels: u32,
) -> Option<Vec<(Domain, Vec<(u64, u64)>)>> {
    let mut out = Vec::new();
    for (i, d) in devs.iter().enumerate() {
        let Some(did) = ultar_iommu::device_domain(i, DOMAIN_IDS) else {
            crate::kprintln!("[iommu] {}: no domain id left - shared domain", d.id());
            continue;
        };
        let id = hw::devid(d.bus, d.dev, d.func);
        let req = requester(id);
        let own = normalized(
            regions.iter().filter(|r| r.for_device(id) || r.for_device(req)).map(|r| (r.first, r.last)).collect(),
            levels,
        );
        let slpt = build_slpt(&own, levels)?;
        let space = space_of(&own);
        out.push((Domain { bus: d.bus, dev: d.dev, func: d.func, did, slpt, ctx: 0, want: [0; 4], space, driver: None }, own));
    }
    Some(out)
}

/// Devices of the scan whose requests carry the same id (behind a PCIe-to-PCI bridge): the unit
/// sees one requester, so none of them can have a domain of its own – all of them are locked.
fn lock_shared_aliases(domains: &[Domain]) {
    let reqs: Vec<(u16, u16)> = domains
        .iter()
        .map(|d| {
            let id = hw::devid(d.bus, d.dev, d.func);
            (id, requester(id))
        })
        .collect();
    let mut locked = ALIAS_LOCKED.lock();
    locked.clear();
    for &(id, req) in &reqs {
        if reqs.iter().filter(|&&(_, r)| r == req).count() > 1 {
            crate::kprintln!("[iommu] AMD-Vi: {:02x}:{:02x}.{} carries the requester id {req:#06x} like another device - locked", id >> 8, (id >> 3) & 0x1f, id & 7);
            locked.push(id);
        }
    }
}

/// The device table: every id at the shared domain (interrupts aborted with remapping, passed
/// without), then each device of the scan that is not locked at its own domain and table.
fn device_table(shared: u64, domains: &mut [Domain], remap: bool) -> Option<u64> {
    let devtab = crate::mem::alloc_pages(hw::DEVTAB_PAGES as usize)?;
    super::DEVTAB.store(devtab, Ordering::Relaxed);
    let default_irq = if remap { hw::Interrupts::Abort } else { hw::Interrupts::Pass };
    let default = hw::dte(Some((shared, hw::LEVELS)), ultar_iommu::SHARED_DOMAIN, default_irq);
    for id in 0..=u16::MAX {
        write_dte(id, default);
    }
    let locked = ALIAS_LOCKED.lock().clone();
    for d in domains.iter_mut() {
        let id = hw::devid(d.bus, d.dev, d.func);
        if locked.contains(&id) {
            continue;
        }
        let req = requester(id);
        let irq = if remap {
            let t = zero_page()?;
            irq::register(req, t);
            hw::Interrupts::Remap(t)
        } else {
            hw::Interrupts::Pass
        };
        d.want = hw::dte(Some((d.slpt, hw::LEVELS)), d.did, irq);
        write_dte(req, d.want);
        d.ctx = devtab + req as u64 * hw::DTE_BYTES;
    }
    Some(devtab)
}
