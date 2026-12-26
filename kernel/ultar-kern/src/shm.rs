//! Shared memory for windowing programs: `mmap` of memory objects (`memfd_create`) and of the
//! framebuffer, `mremap`, and the simulated vertical blank of `/dev/fb0`.
//!
//! A shared mapping maps the object's own pages; every process that maps it sees the same bytes, also
//! after `fork`. A private mapping (`MAP_PRIVATE`) gets a copy of the bytes at the time of the call; of a
//! file that is only read it gets the file's pages, and its copy when `mprotect` makes them writable.

use crate::memfd::{Backing, MemObj, SEAL_FUTURE_WRITE, SEAL_WRITE};
use crate::proc::{FdKind, Proc};
use alloc::sync::Arc;

const EPERM: i64 = 1;
const EIO: i64 = 5;
const ENOMEM: i64 = 12;
const EACCES: i64 = 13;
const EINVAL: i64 = 22;
const ENODEV: i64 = 19;

const PROT_WRITE: u64 = 2;
const PROT_EXEC: u64 = 4;
const MAP_SHARED: u64 = 1;
const MAP_TYPE: u64 = 0xf;
const MREMAP_MAYMOVE: u64 = 1;
const MREMAP_FIXED: u64 = 2;
const USER_TOP: u64 = 0x8000_0000_0000;

/// `FBIO_WAITFORVSYNC`
pub const FBIO_WAITFORVSYNC: u64 = 0x4004_4620;
/// Refresh rate of the simulated vertical blank (the firmware framebuffer has no interrupt).
pub const VBLANK_HZ: u64 = 60;

/// What a descriptor maps.
enum Source {
    /// `true`: a file below a `noexec` mount.
    Obj(Arc<MemObj>, bool),
    /// Framebuffer `.1`; `true` when opened for writing.
    Fb(bool, u8),
    /// The GPU render node: `off` names one of the opener's buffers (svcdev/dri.rs).
    Gpu(Arc<crate::svcdev::dri::DriFd>),
    /// The NPU node: `off` names one of the opener's buffers (svcdev/accel.rs).
    Npu(Arc<crate::svcdev::accel::AccelFd>),
    /// A device handle `/dev/ultar/pci` (svcdev/pci.rs): `off` names a BAR or a DMA buffer.
    Pci(Arc<crate::svcdev::pci::PciFd>),
}

/// `mmap` of a memory object or the framebuffer; `None`: the descriptor is neither (or not open).
pub fn mmap(addr: u64, len: u64, prot: u64, flags: u64, fd: i64, off: u64) -> Option<i64> {
    let src = crate::syscall::with(|p| match p.fd(fd as u64).map(|d| (&d.kind, d.flags & 3)) {
        Some((FdKind::Mem(m, d), _)) => Some(Source::Obj(m.clone(), d.no_exec)),
        Some((FdKind::Fb(f), mode)) => Some(Source::Fb(mode != 0, f.1)),
        Some((FdKind::Dri(d), _)) => Some(Source::Gpu(d.clone())),
        Some((FdKind::Accel(d), _)) => Some(Source::Npu(d.clone())),
        Some((FdKind::Pci(d), _)) => Some(Source::Pci(d.clone())),
        _ => None,
    })
    .flatten()?;
    if off & 0xfff != 0 {
        return Some(-EINVAL);
    }
    let shared = flags & MAP_TYPE == MAP_SHARED || flags & MAP_TYPE == 3;
    let write = prot & PROT_WRITE != 0;
    let what = match src {
        Source::Obj(_, true) if prot & PROT_EXEC != 0 => return Some(-EPERM),
        Source::Obj(m, no_exec) => {
            if shared && write && m.seals() & (SEAL_WRITE | SEAL_FUTURE_WRITE) != 0 {
                return Some(-EPERM);
            }
            if !shared {
                // a file of the disk that is only read (a library, a program): no copy, its own pages
                let lent = if write || no_exec || !m.passes() { None } else { lend(addr, len, (prot, flags), m.clone(), off) };
                return Some(lent.unwrap_or_else(|| copy(addr, len, prot, flags, (&m, no_exec), off)));
            }
            Backing::of(m, write, off)
        }
        Source::Gpu(d) => match crate::svcdev::dri::mmap_object(&d, off, len) {
            Some(m) if shared => Backing::of(m, write, 0),
            _ => return Some(-EINVAL),
        },
        Source::Npu(d) => match crate::svcdev::accel::mmap_object(&d, off, len) {
            Some(m) if shared => Backing::of(m, write, 0),
            _ => return Some(-EINVAL),
        },
        Source::Pci(_) if !shared || prot & PROT_EXEC != 0 => return Some(-EINVAL),
        Source::Pci(d) => match crate::svcdev::pci::mmap_region(&d, off, len) {
            Ok(m) => Backing::Pci(Arc::new(m)),
            Err(e) => return Some(e),
        },
        Source::Fb(..) if !shared => return Some(-ENODEV),
        Source::Fb(false, _) if write => return Some(-EACCES),
        // the stand-in for a missing screen gives way to the first real one; a mapping would hold it.
        // Programs write into the descriptor then, as where the GPU cannot copy
        Source::Fb(_, 0) if crate::grafik::ersatz_zeigt() => return Some(-ENODEV),
        Source::Fb(_, i) => Backing::framebuffer(i, off),
    };
    // a read-only, executable mapping of the process's own memory object (a JIT's code heap): the
    // pages are mapped without the right and get it by the rule of `mprotect` – or stay without it
    let own_code = prot & PROT_EXEC != 0 && !write && matches!(what, Backing::Obj(..));
    let at = map(addr, len, flags, what);
    if own_code && at > 0 {
        let _ = crate::syscall::mprotect(at as u64, len, prot & (PROT_EXEC | 1));
    }
    Some(at)
}

/// `mmap(MAP_SHARED | MAP_ANONYMOUS)`: a memory object nobody can name (as the shmem file behind such a
/// mapping on Linux), mapped shared – the process and every child it makes afterwards see the same bytes.
/// Its pages are taken at once (the object's pages are real when mapped); without memory: `ENOMEM`.
pub fn anon_shared(addr: u64, len: u64, prot: u64, flags: u64) -> i64 {
    let obj = MemObj::new(false);
    if let Err(e) = obj.set_size(len) {
        return if e == -27 { -ENOMEM } else { e };
    }
    // the object may be written (a later mprotect may ask for it, as on Linux); the pages get `prot`
    let at = map(addr, len, flags, Backing::of(Arc::new(obj), true, 0));
    if at > 0 && prot & (PROT_WRITE | PROT_EXEC) != PROT_WRITE {
        let _ = crate::syscall::mprotect(at as u64, len, prot);
    }
    at
}

/// Map `what` (shared) at a new or fixed address.
pub(crate) fn map(addr: u64, len: u64, flags: u64, what: Backing) -> i64 {
    let Some(frames) = what.frames(len) else { return -ENOMEM };
    let w = what.writable();
    crate::syscall::with(|p| {
        let va = match crate::syscall::place(p, addr, len, flags) {
            Ok(v) => v,
            Err(e) => return e,
        };
        if !p.space().map_shared(va, &frames, w, what) {
            return -ENOMEM;
        }
        va as i64
    })
    .unwrap_or(-ENOMEM)
}

/// Bytes of a private copy that are read at once.
const COPY_PIECE: u64 = 256 * 1024;

/// `MAP_PRIVATE` of a memory object: own pages holding a copy of its bytes. `no_exec`: of a file below a
/// `noexec` mount, never executable afterwards either (`mprotect`).
///
/// The bytes are read piece by piece: a buffer of the mapping's own size is not to be had once the free memory
/// lies in pieces. Ultar Office (152 MiB) did not start any more after an hour and a half, with 3.9 GiB free
/// (25.12.2026).
pub(crate) fn copy(addr: u64, len: u64, prot: u64, flags: u64, (m, no_exec): (&MemObj, bool), off: u64) -> i64 {
    let want = len.min(m.size().saturating_sub(off));
    let (mut pieces, mut have) = (alloc::vec::Vec::new(), 0);
    if !crate::mem::try_reserve(&mut pieces, want.div_ceil(COPY_PIECE) as usize) {
        return -ENOMEM;
    }
    // the copy is whole or the mapping fails: no zeros in place of what could not be read
    while have < want {
        let n = (want - have).min(COPY_PIECE);
        match m.read(off + have, n as usize) {
            Ok(b) if b.len() as u64 == n => pieces.push(b),
            Ok(_) => return -EIO,
            Err(e) => return e,
        }
        have += n;
    }
    crate::syscall::with(|p| {
        let va = match crate::syscall::place(p, addr, len, flags) {
            Ok(v) => v,
            Err(e) => return e,
        };
        if !p.space().reserve(va, len, true, prot & PROT_EXEC != 0) {
            return -ENOMEM;
        }
        // (each piece goes as soon as it is written)
        let mut at = va;
        for bytes in pieces {
            if !crate::proc::write_user(p.space(), at, &bytes) {
                return -ENOMEM;
            }
            at += bytes.len() as u64;
        }
        if no_exec {
            (va..at).step_by(4096).for_each(|a| p.space().mark_noexec_file(a));
        }
        // the right to write was for the copying alone (until 25.12.2026 the program kept it)
        if prot & PROT_WRITE == 0 {
            if !p.space().relabel(va, len, false, prot & PROT_EXEC != 0) {
                return -ENOMEM;
            }
            (va..at).step_by(4096).for_each(|a| p.space().protect(a, false, prot & PROT_EXEC != 0));
        }
        va as i64
    })
    .unwrap_or(-ENOMEM)
}

/// `MAP_PRIVATE` without `PROT_WRITE` of a file: the pages of its object `obj`, shared with every other such
/// mapping, never writable until `mprotect` copies them (`copy_private_file`); what lies past the file's last page
/// is zeros. `None`: `off` lies past the file, or its pages could not be had – nothing is mapped then.
pub(crate) fn lend(addr: u64, len: u64, (prot, flags): (u64, u64), obj: Arc<MemObj>, off: u64) -> Option<i64> {
    let file_pages = obj.size().div_ceil(4096) * 4096;
    if off >= file_pages {
        return None;
    }
    let exec = prot & PROT_EXEC != 0;
    let what = Backing::of(obj, false, off);
    let frames = what.frames(len.min(file_pages - off))?;
    let mapped = frames.len() as u64 * 4096;
    crate::syscall::with(|p| {
        let va = match crate::syscall::place(p, addr, len, flags) {
            Ok(v) => v,
            Err(e) => return e,
        };
        if !p.space().map_private_file(va, &frames, exec, what) {
            return -ENOMEM;
        }
        // past the file: zeros, read-only like the rest (as the copy had them)
        let rest = (va + mapped, len - mapped);
        if rest.1 > 0 && (!p.space().unreserve(rest.0, rest.1) || !p.space().reserve(rest.0, rest.1, false, exec)) {
            p.space().unmap_shared(va, mapped);
            return -ENOMEM;
        }
        va as i64
    })
    .or(Some(-ENOMEM))
}

/// `mremap(old, old_len, new_len, flags, new_addr)`.
pub fn mremap(old: u64, old_len: u64, new_len: u64, flags: u64, new_addr: u64) -> i64 {
    let (old_len, new_len) = ((old_len + 4095) & !4095, (new_len + 4095) & !4095);
    if old & 0xfff != 0 || flags & !(MREMAP_MAYMOVE | MREMAP_FIXED) != 0 || new_len == 0 || new_len > 1 << 34 || old_len > 1 << 34 {
        return -EINVAL;
    }
    if crate::syscall::below_all(old) || old + old_len > USER_TOP || flags & MREMAP_FIXED != 0 && flags & MREMAP_MAYMOVE == 0 {
        return -EINVAL;
    }
    crate::syscall::with(|p| {
        if !crate::rlimit::as_erlaubt(p, new_len.saturating_sub(old_len)) {
            return -12;
        }
        if p.space().has_shared(old, old_len.max(4096)) {
            return remap_shared(p, old, old_len, new_len, flags, new_addr);
        }
        remap_own(p, old, old_len, new_len, flags, new_addr)
    })
    .unwrap_or(-EINVAL)
}

/// Where a mapping that grows goes when it cannot grow in place.
fn target(p: &mut Proc, old: u64, new_len: u64, flags: u64, new_addr: u64) -> Result<u64, i64> {
    if flags & MREMAP_FIXED != 0 {
        if new_addr < old + new_len && new_addr + new_len > old {
            return Err(-EINVAL);
        }
        return crate::syscall::place(p, new_addr, new_len, 0x10);
    }
    if flags & MREMAP_MAYMOVE == 0 {
        return Err(-ENOMEM);
    }
    crate::syscall::place(p, 0, new_len, 0)
}

/// Resize a shared mapping: it is mapped anew from the same object and offset.
fn remap_shared(p: &mut Proc, old: u64, old_len: u64, new_len: u64, flags: u64, new_addr: u64) -> i64 {
    let va = if new_len <= old_len && flags & MREMAP_FIXED == 0 {
        old
    } else {
        match target(p, old, new_len, flags, new_addr) {
            Ok(v) => v,
            Err(e) => return e,
        }
    };
    let Some(what) = p.space().take_shared(old, old_len) else { return -EINVAL };
    let Some(frames) = what.frames(new_len) else { return -ENOMEM };
    let w = what.writable();
    if !p.space().map_shared(va, &frames, w, what) {
        return -ENOMEM;
    }
    p.space().prune(old, old + old_len, p.g.vm.mmap_next);
    va as i64
}

/// Resize a mapping of own pages: shrink in place, grow by moving the pages (no copy) to a new place
/// whose tail is reserved like the old range.
fn remap_own(p: &mut Proc, old: u64, old_len: u64, new_len: u64, flags: u64, new_addr: u64) -> i64 {
    let s = p.space();
    if new_len <= old_len && flags & MREMAP_FIXED == 0 {
        if !s.unreserve(old + new_len, old_len - new_len) {
            return -ENOMEM;
        }
        let mut a = old + new_len;
        while a < old + old_len {
            s.unmap(a);
            a += 4096;
        }
        s.prune(old + new_len, old + old_len, p.g.vm.mmap_next);
        return old as i64;
    }
    let rights = p.space().reserved_at(old).unwrap_or((true, false));
    // the space behind is free: the mapping grows where it is (glibc's realloc of large blocks)
    if flags & MREMAP_FIXED == 0 && crate::vmplace::usable(p, old + old_len, new_len - old_len) {
        return if p.space().reserve(old + old_len, new_len - old_len, rights.0, rights.1) { old as i64 } else { -ENOMEM };
    }
    let va = match target(p, old, new_len, flags, new_addr) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let s = p.space();
    if !s.reserve(va, new_len, rights.0, rights.1) {
        return -ENOMEM;
    }
    let keep = old_len.min(new_len);
    let mut i = 0;
    while i < keep {
        if !s.move_page(old + i, va + i) {
            return -ENOMEM;
        }
        i += 4096;
    }
    // what is left of the old range (and its reservation) goes away
    let _ = s.unreserve(old, old_len);
    let mut a = old;
    while a < old + old_len {
        s.unmap(a);
        a += 4096;
    }
    s.prune(old, old + old_len, p.g.vm.mmap_next);
    va as i64
}

/// `FBIO_WAITFORVSYNC` on a framebuffer descriptor: the time of the next vertical blank to sleep until.
pub fn vsync_wait(fd: u64, req: u64) -> Option<u64> {
    if req != FBIO_WAITFORVSYNC {
        return None;
    }
    let fb = crate::syscall::with(|p| matches!(p.fd(fd).map(|d| &d.kind), Some(FdKind::Fb(_)))).unwrap_or(false);
    fb.then(next_vblank)
}

/// Uptime in ms of the next simulated vertical blank (a 60 Hz grid).
pub fn next_vblank() -> u64 {
    let now = crate::arch::uptime_ms();
    let n = now * VBLANK_HZ / 1000 + 1;
    (n * 1000).div_ceil(VBLANK_HZ)
}

/// Number of vertical blanks since boot (`FBIOGET_VBLANK`).
pub fn vblank_count() -> u64 {
    crate::arch::uptime_ms() * VBLANK_HZ / 1000
}
