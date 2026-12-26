//! `memfd_create` and `fallocate` on a memory object.

use super::{MemObj, EINVAL, ENOMEM, MFD_ALLOW_SEALING, MFD_CLOEXEC};
use alloc::sync::Arc;
use core::sync::atomic::Ordering;

/// `fallocate(fd, mode, off, len)` on a memory object (`None`: `fd` is none). Mode 0 grows the object
/// to `off + len` (seals permitting) and gives the range its memory; `FALLOC_FL_KEEP_SIZE` does the
/// same without growing; other modes are not supported.
pub fn fallocate(fd: u64, mode: u64, off: u64, len: u64) -> Option<i64> {
    let obj = crate::syscall::with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(crate::proc::FdKind::Mem(m, _)) => Some(m.clone()),
        _ => None,
    })
    .flatten()?;
    const KEEP_SIZE: u64 = 1;
    let Some(end) = off.checked_add(len).filter(|_| len > 0 && (off as i64) >= 0) else { return Some(-EINVAL) };
    if mode & !KEEP_SIZE != 0 {
        return Some(-95);
    }
    if mode == 0 && end > obj.size() {
        // RLIMIT_FSIZE as for ftruncate (rlimit::regel)
        if let Err(e) = crate::rlimit::fsize_laenge(obj.size(), end) {
            return Some(e);
        }
        if let Err(e) = obj.set_size(end) {
            return Some(e);
        }
    }
    let first = off / 4096 * 4096;
    Some(if obj.frames(first, end.div_ceil(4096) * 4096 - first).is_some() { 0 } else { -ENOMEM })
}

/// `memfd_create(name, flags)`: the descriptor of a new object.
pub fn create(flags: u64) -> i64 {
    if flags & !(MFD_CLOEXEC | MFD_ALLOW_SEALING) != 0 {
        return -EINVAL;
    }
    let obj = Arc::new(MemObj::new(flags & MFD_ALLOW_SEALING != 0));
    obj.maker.store(crate::syscall::with(|p| p.tgid).unwrap_or(0), Ordering::Relaxed);
    let fd = crate::proc::Fd { kind: crate::proc::FdKind::Mem(obj, crate::ofile::MemFile::new(None, Default::default())), cloexec: flags & MFD_CLOEXEC != 0, flags: 2 };
    crate::syscall::with(|p| p.add_fd(fd, 0)).unwrap_or(-9)
}
