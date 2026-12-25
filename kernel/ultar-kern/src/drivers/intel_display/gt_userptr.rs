//! User-pointer bindings (`DRM_XE_VM_BIND_OP_MAP_USERPTR`): the pages behind a range of the calling
//! program, for the GPU. Only shared mappings qualify – memory objects (`memfd`, buffers of other
//! devices) and the framebuffers: their pages never move and the mapping entry keeps them alive, so a
//! clone of it is the pin. Private pages are refused (`EFAULT`): the kernel may free or move them.
//!
//! Framebuffer mappings hold CPU addresses in the GPU's aperture; the GPU needs the memory page behind
//! each, which the GGTT entry of that aperture page names: a page of RAM, or – the firmware's picture on
//! bare metal – an offset into the chip's stolen memory.

use super::device::Device;
use crate::memfd::Backing;
use alloc::sync::Arc;
use alloc::vec::Vec;
use ultar_intel_display::ggtt;
use ultar_intel_gt::ppgtt::DEVICE_MEMORY;
use ultar_intel_gt::uapi::file::UserPages;
use ultar_intel_gt::uapi::Errno;

/// What keeps the memory of one user-pointer binding alive.
pub type Pin = Arc<Vec<Backing>>;

const PAGE: u64 = 4096;
/// Largest user-pointer binding (bytes): a 8K framebuffer fits.
const MAX_BYTES: u64 = 256 << 20;

/// Pages of `[addr, addr + len)` of the calling program.
pub fn user_pages(dev: &mut Device, addr: u64, len: u64) -> Result<UserPages<Pin>, Errno> {
    if len == 0 || len > MAX_BYTES || !(addr | len).is_multiple_of(PAGE) {
        return Err(Errno::Inval);
    }
    let end = addr.checked_add(len).ok_or(Errno::Inval)?;
    let parts = crate::syscall::with(|p| covering(&p.space().shared.lock(), addr, end))
        .flatten()
        .ok_or(Errno::Fault)?;
    let mut pages = Vec::new();
    if !crate::mem::try_reserve(&mut pages, (len / PAGE) as usize) {
        return Err(Errno::NoMem);
    }
    let mut keep = Vec::new();
    let mut uncached = true;
    for (from, to, what) in parts {
        let skip = (from - what.0) / PAGE;
        let frames = what.2.frames(to - what.0).ok_or(Errno::NoMem)?;
        if (frames.len() as u64) < (to - what.0) / PAGE {
            // the mapping reaches past its object or screen
            return Err(Errno::Fault);
        }
        let frames = &frames[skip as usize..];
        match &what.2 {
            Backing::Framebuffer(..) => {
                for &a in frames {
                    pages.push(aperture_page(dev, a).ok_or(Errno::Fault)?);
                }
            }
            Backing::Obj(o, ..) => {
                uncached &= o.write_combining();
                pages.extend_from_slice(frames);
            }
            // another device's registers or DMA buffers: never handed to the GPU
            Backing::Pci(_) => return Err(Errno::Fault),
        }
        if !crate::mem::try_reserve(&mut keep, 1) {
            return Err(Errno::NoMem);
        }
        keep.push(what.2);
    }
    Ok(UserPages {
        pin: Arc::new(keep),
        pages,
        uncached,
    })
}

/// One shared mapping entry: start, end, what it maps (a clone: counts as a mapping of its own).
type Entry = (u64, u64, Backing);

/// The shared mappings that cover `[addr, end)` without a gap, in order, each with the part of the
/// range it covers; `None` if a page of the range is not in one.
fn covering(list: &[(u64, u64, Backing)], addr: u64, end: u64) -> Option<Vec<(u64, u64, Entry)>> {
    let mut out = Vec::new();
    let mut at = addr;
    while at < end {
        let (s, e, b) = list.iter().find(|r| r.0 <= at && at < r.1)?;
        let to = (*e).min(end);
        if !crate::mem::try_reserve(&mut out, 1) {
            return None;
        }
        out.push((at, to, (*s, *e, b.clone())));
        at = to;
    }
    Some(out)
}

/// "Device memory" in a GGTT entry (graphics 12 and later, Linux `GEN12_GGTT_PTE_LM`): the
/// address is an offset into the chip's stolen memory, not a page of RAM.
const PTE_DEVICE_MEMORY: u64 = 1 << 1;

/// The memory page behind aperture address `a` (through its GGTT entry). A page of stolen memory
/// (the firmware's picture on bare metal) carries the mark [`DEVICE_MEMORY`]: its entry holds an offset, not a page of
/// RAM – taken as one, the GPU would reach (and the IOMMU domain would let it reach) whatever RAM
/// lies at that address. Before 25.12.2026 it was refused, and with it every GPU copy to the screen.
fn aperture_page(dev: &mut Device, a: u64) -> Option<u64> {
    let (base, size) = dev.aperture?;
    let off = a.checked_sub(base).filter(|o| *o < size)?;
    let pte = ggtt::read_pte(&mut dev.mmio, off as u32);
    let mark = if pte & PTE_DEVICE_MEMORY != 0 { DEVICE_MEMORY } else { 0 };
    ggtt::pte_page(pte).map(|p| p | mark)
}
