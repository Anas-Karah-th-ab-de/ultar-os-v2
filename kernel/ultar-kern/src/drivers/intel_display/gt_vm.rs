//! Address spaces of programs and the GPU's IOMMU domain (`docs/archiv/integration/iommu.md` V2b).
//! Binding program memory (`VM_BIND`) enters it into the domain of the GPU before the GPU's own
//! tables point at it; unbinding, the end of an address space and the end of the GT take it out
//! again after the GPU's TLB invalidation. Every path that ends a binding – the failing ones, too
//! – takes its memory out of the domain: the GPU never reaches memory that went back to its owner.
//! An IOMMU invalidation that is not confirmed turns the GPU's bus mastering off
//! (`iommu::dma_unmap`); the request then fails with `Busy`.

use super::device::Device;
use super::gt_exec::{invalidate, quiesce, HUGE_ENTRIES, PAT_ASKED};
use super::gt_run::Runtime;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;
use ultar_intel_gt::ppgtt::{Ppgtt, Tables, DEVICE_MEMORY};
use ultar_intel_gt::uapi::Errno;

/// `VM_BIND` map: `pages` at `va` in address space `vm` with cache attribute `pat`. Fails:
/// nothing of the range stays bound, neither in the GPU's tables nor in its IOMMU domain (the
/// logic records no binding then, and the memory goes back to the program).
pub(super) fn map(
    dev: &mut Device,
    rt: &mut Runtime,
    (vm, va): (u32, u64),
    pages: &[u64],
    pat: u8,
) -> Result<(), Errno> {
    let space = rt.programs.vms.get_mut(&vm).ok_or(Errno::NoEnt)?;
    if let Some(n) = PAT_ASKED.get(pat as usize) {
        n.fetch_add(pages.len() as u64, Ordering::Relaxed);
    }
    // into the GPU's domain first (merged into runs, one IOMMU invalidation); the chip's own memory is not
    // reached through the IOMMU
    let runs = if pages.iter().any(|p| p & DEVICE_MEMORY != 0) {
        let ram: Vec<u64> = pages.iter().copied().filter(|p| p & DEVICE_MEMORY == 0).collect();
        ultar_iommu::space::runs_of(&ram)
    } else {
        ultar_iommu::space::runs_of(pages)
    };
    if !crate::iommu::dma_map(dev.dma_dev(), &runs) {
        return Err(Errno::NoMem);
    }
    // then what the program asked for (the logic refused attributes that do not fit how the CPU
    // maps the buffer)
    let huge = match space.map_cached(&mut rt.mem.tables, va, pages, pat) {
        Ok(huge) => huge,
        Err(_) => {
            undo(dev, space, &mut rt.mem.tables, va, &runs, pages.len());
            return Err(Errno::NoMem);
        }
    };
    HUGE_ENTRIES.fetch_add(huge as u64, Ordering::Relaxed);
    // in a scratch space the engines may hold the translation to nothing that was there before
    // (Linux invalidates after every bind of such a space); not confirmed: taken back
    if space.is_scratch() {
        if let Err(e) = invalidate(dev, rt) {
            if let Some(space) = rt.programs.vms.get_mut(&vm) {
                undo(dev, space, &mut rt.mem.tables, va, &runs, pages.len());
            }
            return Err(e);
        }
    }
    Ok(())
}

/// Takes a binding of `n` pages at `va` back that the logic will not record: out of the GPU's
/// tables and out of its domain (the IOMMU invalidation also drops what the GPU's caches may
/// still translate to the memory).
fn undo(
    dev: &Device,
    space: &mut Ppgtt,
    tables: &mut impl Tables,
    va: u64,
    runs: &[(u64, u64)],
    n: usize,
) {
    let _ = space.unmap(tables, va, n as u64);
    let _ = leave(dev, runs);
}

/// `VM_BIND` unmap of `pages` pages at `va`. Not confirmed (GPU TLB or IOMMU): an error – the
/// logic keeps the binding and with it the memory; the memory has left the domain all the same,
/// or the GPU's bus mastering is off.
pub(super) fn unmap(
    dev: &mut Device,
    rt: &mut Runtime,
    vm: u32,
    va: u64,
    pages: u64,
) -> Result<(), Errno> {
    quiesce(rt);
    let space = rt.programs.vms.get_mut(&vm).ok_or(Errno::NoEnt)?;
    // the memory behind the range: what `map` entered into the domain for it
    let runs = behind(space, &mut rt.mem.tables, va, pages)?;
    space
        .unmap(&mut rt.mem.tables, va, pages)
        .map_err(|_| Errno::Inval)?;
    // out of the domain even when the GPU does not confirm its own TLB invalidation
    let gpu = invalidate(dev, rt);
    let iommu = leave(dev, &runs);
    gpu.and(iommu)
}

/// Ends address space `vm` (`VM_DESTROY`, file closed).
pub(super) fn free(dev: &mut Device, rt: &mut Runtime, vm: u32) {
    if let Some(space) = rt.programs.vms.remove(&vm) {
        end(dev, rt, space);
    }
}

/// Ends every address space of programs: the GT goes out of operation, and afterwards no
/// request reaches [`free`] any more (`gt_run::stop`).
pub(super) fn free_all(dev: &mut Device, rt: &mut Runtime) {
    for (_, space) in core::mem::take(&mut rt.programs.vms) {
        end(dev, rt, space);
    }
}

/// The memory `space` still maps leaves the domain, then its tables are freed: nothing may
/// translate through them or to the memory behind them any more.
fn end(dev: &mut Device, rt: &mut Runtime, space: Ppgtt) {
    let runs = space.mapped(&mut rt.mem.tables);
    let _ = invalidate(dev, rt);
    let _ = leave(dev, &runs);
    rt.mem.tables.free(space.table_pages());
}

/// The memory behind `pages` pages from `va` in `space`, as runs of page numbers – read before
/// the entries go.
fn behind(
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
    Ok(runs)
}

/// Takes `runs` out of the GPU's domain. Not done completely: the GPU's bus mastering is off
/// (`iommu::dma_unmap`) and the request fails with `Busy`.
fn leave(dev: &Device, runs: &[(u64, u64)]) -> Result<(), Errno> {
    crate::iommu::dma_unmap(dev.dma_dev(), runs).map_err(|_| Errno::Busy)
}
