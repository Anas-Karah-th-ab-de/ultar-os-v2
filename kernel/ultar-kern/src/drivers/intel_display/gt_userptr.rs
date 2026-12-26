//! User-pointer bindings (`DRM_XE_VM_BIND_OP_MAP_USERPTR`): the pages behind a range of the calling
//! program, for the GPU. Only shared mappings qualify – memory objects (`memfd`, buffers of other
//! devices) and the framebuffers: their pages never move and the mapping entry keeps them alive, so a
//! clone of it is the pin. Private pages are refused (`EFAULT`): the kernel may free or move them.
//!
//! Framebuffer mappings hold CPU addresses in BAR2; the GPU needs the memory page behind each. The display
//! engine reads the picture through the GGTT, and the entry there names it: a page of RAM, or – the firmware's
//! picture on bare metal – an offset into the chip's stolen memory.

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
            Backing::Framebuffer(idx, _) => {
                let shown = shown(dev, *idx).ok_or(Errno::Fault)?;
                for &a in frames {
                    pages.push(screen_page(dev, shown, a).ok_or(Errno::Fault)?);
                }
                tell(*idx, shown, dev.aperture, &pages);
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

/// Where the picture of screen `idx` begins: its CPU address and the GGTT address its plane shows it from.
///
/// BAR2 says the second only up to graphics 12.6, where it is a window onto the GGTT. Since 12.70 it is one onto
/// the chip's own memory: at the G1 the firmware's picture is 8 MiB into BAR2 and at 0xff80_0000 in the GGTT. Until
/// 26.12.2026 the entry 8 MiB into the GGTT was asked instead, and with it every GPU copy to the screen was refused.
fn shown(dev: &Device, idx: u8) -> Option<(u64, u64)> {
    let fb = crate::grafik::fb(idx)?;
    let pipe = match idx {
        0 => super::sleep::first_pipe(dev)?,
        1 => dev.second.as_ref()?.pipe,
        _ => return None,
    };
    // (a screen that is off keeps its picture)
    let plane = super::sleep::kept(idx).or(dev.pipes.get(usize::from(pipe))?.plane)?;
    Some((fb.base, u64::from(plane.surf)))
}

/// The memory page behind CPU address `a` of a screen (through its GGTT entry). A page of stolen memory
/// (the firmware's picture on bare metal) carries the mark [`DEVICE_MEMORY`]: its entry holds an offset, not a page of
/// RAM – taken as one, the GPU would reach (and the IOMMU domain would let it reach) whatever RAM
/// lies at that address.
fn screen_page(dev: &mut Device, (base, surf): (u64, u64), a: u64) -> Option<u64> {
    let gtt = u32::try_from(surf + a.checked_sub(base)?).ok()?;
    let pte = ggtt::read_pte(&mut dev.mmio, gtt);
    let mark = if pte & PTE_DEVICE_MEMORY != 0 { DEVICE_MEMORY } else { 0 };
    ggtt::pte_page(pte).map(|p| p | mark)
}

/// For the log, once: where the GPU finds the screen, and how far into BAR2 the CPU does.
fn tell(idx: u8, (base, surf): (u64, u64), bar2: Option<(u64, u64)>, pages: &[u64]) {
    static TOLD: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    if TOLD.swap(true, core::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let first = pages.first().copied().unwrap_or(0);
    let what = if first & DEVICE_MEMORY != 0 { "chip memory" } else { "RAM" };
    let (at, bar2) = (first & !DEVICE_MEMORY, bar2.map_or(0, |b| b.0));
    let into = base.wrapping_sub(bar2);
    crate::kprintln!("[intel-gt] screen {idx} for the GPU: CPU {bar2:#x}+{into:#x}, GGTT {surf:#x}, {what} {at:#x}");
}
