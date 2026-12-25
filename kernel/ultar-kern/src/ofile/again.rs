//! `open("/proc/self/fd/N")`: what descriptor N stands for is opened once more, with an access mode of its own.
//!
//! A file, directory or large read-only file gets a new description at position 0 – of the very file that
//! was opened, also when it was renamed, replaced or removed since. Any other descriptor (pipe, socket,
//! eventfd …) is the same object, as Linux follows the link.

use super::{MemFile, Node, OpenFile};
use crate::perm;
use crate::proc::{Fd, FdKind};
use crate::syscall::with;
use alloc::sync::Arc;

const ENOENT: i64 = 2;
const EBADF: i64 = 9;
const EACCES: i64 = 13;
const ENOTDIR: i64 = 20;
const EISDIR: i64 = 21;
const EROFS: i64 = 30;
const O_ACCMODE: u64 = 3;
const O_TRUNC: u64 = 0x200;
const O_APPEND: u64 = 0x400;
const O_DIRECTORY: u64 = 0x10000;
const O_CLOEXEC: u64 = 0x80000;

/// See the module. `n`: the descriptor of the calling process, `flags`: those of `open`.
pub fn reopen(n: u64, flags: u64) -> i64 {
    let Some(mut held) = with(|p| p.fd(n).map(|d| d.dup())).flatten() else {
        return -ENOENT;
    };
    let (acc, trunc) = (flags & O_ACCMODE, flags & O_TRUNC != 0);
    // which file it is, and whether the descriptor itself may write it
    let (file, writes) = match &held.kind {
        FdKind::File { of, write, .. } => (of.node().clone(), *write),
        FdKind::Dir(d) => (d.node.clone(), false),
        FdKind::Mem(_, d) if d.file.is_some() => match &d.file {
            Some(file) => (file.clone(), false),
            None => return -ENOENT,
        },
        _ => {
            held.cloexec = flags & O_CLOEXEC != 0;
            return with(|p| p.add_fd(held, 0)).unwrap_or(-EBADF);
        }
    };
    let dir = matches!(held.kind, FdKind::Dir(_));
    if !dir && flags & O_DIRECTORY != 0 {
        return -ENOTDIR;
    }
    if dir && (acc != 0 || trunc) {
        return -EISDIR;
    }
    if let Err(e) = gate(&file, acc, trunc, writes) {
        return e;
    }
    let kind = match described(&held.kind, &file, flags) {
        Ok(k) => k,
        Err(e) => return e,
    };
    let fd = with(|p| {
        p.add_fd(
            Fd {
                kind,
                cloexec: flags & O_CLOEXEC != 0,
                flags: flags as u32,
            },
            0,
        )
    })
    .unwrap_or(-EBADF);
    if fd >= 0 && trunc && acc != 0 {
        let cut = crate::syscall::sys_ftruncate(fd as u64, 0);
        if cut < 0 {
            crate::syscall::sys_close(fd as u64);
            return cut;
        }
    }
    fd
}

/// Opening a file again asks its permissions for the new access mode, as on Linux: a descriptor received
/// write-only is no way to read a file its holder may not read. And a descriptor opened for reading is no
/// way to write what the holder's view shows read-only (`EROFS`): a cell reached files it had been given
/// for reading only that way, when their mode let its group write (24.12.2026).
fn gate(file: &Node, acc: u64, trunc: bool, writes: bool) -> Result<(), i64> {
    let write = acc != 0 || trunc;
    let at = file.last();
    if file.path().is_some() {
        perm::open_gate(&at, acc, trunc, false)?;
    } else if !file
        .left()
        .is_none_or(|a| perm::may_reopen(&a, &at, acc, trunc))
    {
        return Err(-EACCES);
    }
    if write && !writes && perm::fd_writable(&at).is_err() {
        return Err(-EROFS);
    }
    Ok(())
}

/// The new description.
fn described(held: &FdKind, file: &Arc<Node>, flags: u64) -> Result<FdKind, i64> {
    let (write, append) = (flags & O_ACCMODE != 0, flags & O_APPEND != 0);
    Ok(match held {
        FdKind::File { of, no_exec, .. } => FdKind::File {
            of: of.again(),
            append,
            write,
            no_exec: *no_exec,
        },
        FdKind::Dir(d) => FdKind::Dir(d.again()),
        FdKind::Mem(obj, d) if !write => {
            FdKind::Mem(obj.clone(), MemFile::new(d.file.clone(), d.no_exec))
        }
        // a large file that was only read until now: written on its disk (large.rs)
        FdKind::Mem(_, d) => {
            let path = file.path().ok_or(-ENOENT)?;
            let of = OpenFile::open_large(&path, true, crate::bigfile::MIN_BYTES - 1)
                .unwrap_or(Err(-ENOENT))?;
            FdKind::File {
                of,
                append,
                write,
                no_exec: d.no_exec,
            }
        }
        _ => return Err(-ENOENT),
    })
}
