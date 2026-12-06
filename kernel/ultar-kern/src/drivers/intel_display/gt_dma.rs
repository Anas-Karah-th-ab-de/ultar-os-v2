//! The GPU's IOMMU domain and the memory of programs (`docs/integration/iommu.md` V2b): what a
//! binding (`VM_BIND`, `gt_exec.rs`) enters into the domain of the GPU before its own tables point
//! at it, and what unbinding takes out again after the GPU's TLB invalidation. The binding keeps
//! its memory alive until then, so the runs taken out are the ones entered for it.

use super::device::Device;
use alloc::vec::Vec;
use ultar_intel_gt::ppgtt::{Ppgtt, Tables};
use ultar_intel_gt::uapi::Errno;

/// Binds `pages` at `va` in `space` with cache attribute `pat`: into the GPU's domain first
/// (merged into runs, one invalidation), then into the GPU's tables; the number of huge entries.
/// Refused by the tables: nothing of the range stays, neither in the tables nor in the domain.
pub(super) fn bind(
    dev: &Device,
    space: &mut Ppgtt,
    tables: &mut impl Tables,
    va: u64,
    pages: &[u64],
    pat: u8,
) -> Result<usize, Errno> {
    let runs = ultar_iommu::space::runs_of(pages);
    if !crate::iommu::dma_map(dev.dma_dev(), &runs) {
        return Err(Errno::NoMem);
    }
    space.map_cached(tables, va, pages, pat).map_err(|_| {
        let _ = space.unmap(tables, va, pages.len() as u64);
        let _ = leave(dev, &runs);
        Errno::NoMem
    })
}

/// Unbinds `pages` pages from `va` in `space`; the memory that was behind them, as runs of page
/// numbers – what `bind` entered into the domain, to take out with `leave` after the GPU's TLB
/// invalidation. The tables refuse: `Inval`, nothing changed.
pub(super) fn unbind(
    space: &mut Ppgtt,
    tables: &mut impl Tables,
    va: u64,
    pages: u64,
) -> Result<Vec<(u64, u64)>, Errno> {
    let mut runs: Vec<(u64, u64)> = Vec::new();
    for i in 0..pages {
        let Some(p) = space.lookup(tables, va + i * 4096) else {
            continue;
        };
        match runs.last_mut() {
            Some(r) if r.1 + 1 == p >> 12 => r.1 = p >> 12,
            _ => {
                if !crate::mem::try_reserve(&mut runs, 1) {
                    return Err(Errno::NoMem);
                }
                runs.push((p >> 12, p >> 12));
            }
        }
    }
    space.unmap(tables, va, pages).map_err(|_| Errno::Inval)?;
    Ok(runs)
}

/// Takes `runs` out of the GPU's domain. Not confirmed by the VT-d unit: the GPU's bus mastering
/// is off (`iommu::stop_device`) and the request fails with `Busy`.
pub(super) fn leave(dev: &Device, runs: &[(u64, u64)]) -> Result<(), Errno> {
    crate::iommu::dma_unmap(dev.dma_dev(), runs).map_err(|_| Errno::Busy)
}
