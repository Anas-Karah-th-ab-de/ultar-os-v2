//! Calls programs of other systems need (dpkg, apt, perl – docs/archiv/integration/ultar-foreign.md):
//! `close_range` (436), `sync_file_range` (277), `msync` (26), `fchdir` (81) and `fallocate` (285).

use crate::fs::piece;
use crate::isolation::path::View;
use crate::proc::FdKind;
use crate::syscall::{max_file_bytes, sys_close, sys_ftruncate, with};

const EIO: i64 = 5;
const EBADF: i64 = 9;
const EACCES: i64 = 13;
const ENOTDIR: i64 = 20;
const EINVAL: i64 = 22;
const ESPIPE: i64 = 29;
const EXDEV: i64 = 18;
const ENODEV: i64 = 19;
const ENOSPC: i64 = 28;
const EOPNOTSUPP: i64 = 95;

/// `close_range` flag: only mark the descriptors close-on-exec.
const CLOSE_RANGE_CLOEXEC: u64 = 1 << 2;
/// `close_range` flag: unshare the table first – each process already has its own (clone never shares it).
const CLOSE_RANGE_UNSHARE: u64 = 1 << 1;

/// `close_range(first, last, flags)`: close (or mark close-on-exec) every open descriptor in
/// `first..=last`; `last` may be `~0` ("all above").
pub fn close_range(first: u64, last: u64, flags: u64) -> i64 {
    let (first, last) = (first as u32 as usize, last as u32 as usize);
    if flags & !(CLOSE_RANGE_CLOEXEC | CLOSE_RANGE_UNSHARE) != 0 || first > last {
        return -EINVAL;
    }
    let Some(open) = with(|p| p.g.fds.len()) else { return -EBADF };
    let end = last.min(open.saturating_sub(1));
    if first > end {
        return 0;
    }
    if flags & CLOSE_RANGE_CLOEXEC != 0 {
        with(|p| p.g.fds[first..=end].iter_mut().flatten().for_each(|d| d.cloexec = true));
        return 0;
    }
    for fd in first..=end {
        // a write-back error of one file does not stop the rest (Linux ignores them here)
        let _ = sys_close(fd as u64);
    }
    0
}

/// `sync_file_range(fd, offset, nbytes, flags)`: a file's dirty data is stored at its `fsync`/`close`
/// (whole-file writes, fs.rs), so starting a write-back early has nothing to do; the descriptor and the
/// flags are checked as Linux does.
pub fn sync_file_range(fd: u64, flags: u64) -> i64 {
    if flags & !7 != 0 {
        return -EINVAL;
    }
    with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::File { .. }) | Some(FdKind::Mem(..)) => 0,
        Some(FdKind::Dir(_)) => -EINVAL,
        Some(_) => -ESPIPE,
        None => -EBADF,
    })
    .unwrap_or(-EBADF)
}

/// `msync(addr, len, flags)`: shared file mappings in the range are written to their files
/// (filemap.rs); shared memory objects are the same pages for everyone. Checked like Linux:
/// page-aligned start, exactly one of `MS_ASYNC`/`MS_SYNC`, no unknown flag.
pub fn msync(addr: u64, len: u64, flags: u64) -> i64 {
    const MS_ASYNC: u64 = 1;
    const MS_INVALIDATE: u64 = 2;
    const MS_SYNC: u64 = 4;
    let both = flags & MS_ASYNC != 0 && flags & MS_SYNC != 0;
    if addr & 0xfff != 0 || flags & !(MS_ASYNC | MS_INVALIDATE | MS_SYNC) != 0 || both || len > 1 << 36 {
        return -EINVAL;
    }
    // shared file mappings in the range are written to their files (filemap.rs)
    if crate::filemap::sync_range(addr, (len + 4095) & !4095) { 0 } else { -EIO }
}

/// `fchdir(fd)`: the working directory becomes the directory the descriptor was opened as – only if it
/// was opened in the caller's current view (like a relative lookup through it, syscall::locate) and the
/// caller may search it.
pub fn fchdir(fd: u64) -> i64 {
    let target = with(|p| {
        let view = View::of(&p.g.iso);
        match p.fd(fd).map(|d| &d.kind) {
            Some(FdKind::Dir(d)) if d.tag == view.tag() => d.place(&view).map(|at| (at, d.node.last())),
            Some(FdKind::Dir(_)) => Err(-EXDEV),
            Some(_) => Err(-ENOTDIR),
            None => Err(-EBADF),
        }
    })
    .unwrap_or(Err(-EBADF));
    let (view, host) = match target {
        Ok(t) => t,
        Err(e) => return e,
    };
    if crate::perm::check(&host, crate::perm::X).is_err() {
        return -EACCES;
    }
    with(|p| p.g.cwd = view);
    0
}

/// `fallocate(fd, mode, offset, len)`: the file has at least `offset + len` bytes, and they have their place on the disk:
/// who writes them does not find it full half way. Large files get their blocks without writing them (`ofile/large.rs`).
/// Only mode 0, which is what `posix_fallocate` asks for; with `EOPNOTSUPP` for the others libc and programs do
/// without. Before 26.12.2026 only memory objects had it, and files answered `ENOSYS`, which libc hands on as an error.
/// Holes inside the file stay holes; once the file was stored (`fsync`, `close`), the next change gives back what was
/// still not written (`ultar_ext4::sparse`); and a file held in memory gets its place when it is stored, here only the
/// free room is looked at.
pub fn fallocate(fd: u64, mode: u64, offset: u64, len: u64) -> i64 {
    if let Some(done) = crate::memfd::fallocate(fd, mode, offset, len) {
        return done;
    }
    let file = with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::File { of, write: true, .. }) => Ok(of.clone()),
        Some(FdKind::File { .. } | FdKind::Dir(_)) | None => Err(-EBADF),
        Some(FdKind::PipeR(_) | FdKind::PipeW(_) | FdKind::Fifo(_)) => Err(-ESPIPE),
        Some(_) => Err(-ENODEV),
    })
    .unwrap_or(Err(-EBADF));
    let of = match file {
        Ok(of) => of,
        Err(e) => return e,
    };
    let Some(end) = offset.checked_add(len).filter(|&end| len > 0 && end <= i64::MAX as u64) else { return -EINVAL };
    if mode != 0 {
        return -EOPNOTSUPP;
    }
    let now = of.len();
    if end <= now {
        return 0;
    }
    if let Err(e) = crate::rlimit::fsize_laenge(now, end) {
        return e;
    }
    let one = of.node().hold_bytes();
    match of.extend(end, max_file_bytes()) {
        Some(Ok(())) => {
            crate::filemap::truncated(of.node(), false, end);
            crate::notify::written(of.node());
            0
        }
        Some(Err(e)) => e,
        // held in memory until it is stored
        None => {
            let room = piece::target(&of.node().last()).and_then(|(mount, _)| piece::room(mount));
            if room.is_some_and(|room| room < end - now) {
                return -ENOSPC;
            }
            drop(one);
            sys_ftruncate(fd, end)
        }
    }
}
