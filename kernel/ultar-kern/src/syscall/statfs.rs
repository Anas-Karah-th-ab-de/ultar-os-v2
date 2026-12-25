//! `statfs` and `fstatfs`: how large the file system of a path or a descriptor is, what of it is free, and what may
//! not be done there.
//!
//! A path in a RAM tree (tmpfs, the host's RAM layer) reports that tree's quota and use, a disk its own numbers – a
//! program that checks for room before it writes (an installer, ART) must not see the machine's memory instead –, and
//! what is on no file system the machine's memory. A descriptor stands for its file: where that lies now, not where
//! it was opened.
//!
//! The flags are Linux': `ST_VALID` always; `ST_RDONLY` where nothing can be stored – a drive that is only read, an
//! ext4 that stopped because its journal could not be written (`fs_late::only_read`), a place the cell sees through a
//! read-only mount –; `ST_NOEXEC` below a `noexec` mount. `ST_NOSUID` and `ST_NODEV` are not claimed: no mount here
//! keeps such a flag. `/proc/mounts` says the same (`procfs.rs`). Until 25.12.2026 the field was always 0, and the backup
//! offered the disks of the system beside it, which are only read, as places to write to (G1).

use super::*;

const ST_RDONLY: u64 = 1;
const ST_NOEXEC: u64 = 8;
/// The kernel fills the flags in.
const ST_VALID: u64 = 0x20;

/// What is asked about.
struct Place {
    /// The entry's host path; `None`: a pipe, a socket, a memory object – on no file system.
    host: Option<String>,
    read_only: bool,
    no_exec: bool,
}

/// `statfs(path, buf)`, or `fstatfs(fd, buf)` when `by_fd`.
pub(super) fn sys_statfs(by_fd: bool, what: u64, buf: u64) -> i64 {
    let place = if by_fd { behind(what) } else { at_path(what) };
    let place = match place {
        Ok(place) => place,
        Err(e) => return e,
    };
    let [kind, bs, blocks, free, avail, files, ffree] = numbers(place.host.as_deref());
    let flag = |on: bool, bit: u64| if on { bit } else { 0 };
    let flags = ST_VALID | flag(place.read_only, ST_RDONLY) | flag(place.no_exec, ST_NOEXEC);
    // (f_fsid at 56 stays 0; 255: the longest name)
    let fields = [(0, kind), (8, bs), (16, blocks), (24, free), (32, avail), (40, files), (48, ffree), (64, 255), (72, bs), (80, flags)];
    let mut b = [0u8; 120];
    for (at, v) in fields {
        b[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
    if put(buf, &b) {
        0
    } else {
        -EFAULT
    }
}

fn at_path(path: u64) -> Result<Place, i64> {
    let loc = locate(-100, &ustr(path).ok_or(-EFAULT)?, true)?;
    if fs::stat(&loc.host).is_none() {
        return Err(-ENOENT);
    }
    Ok(Place { read_only: loc.read_only, no_exec: loc.no_exec, host: Some(loc.host) })
}

/// The entry behind descriptor `fd`. It does not know the mount it was opened through: what all those forbid through
/// which the caller sees the entry counts – and one that was opened to write is written.
fn behind(fd: u64) -> Result<Place, i64> {
    let found = with(|p| {
        let (host, written, no_exec) = match &p.fd(fd)?.kind {
            FdKind::File { of, write, no_exec, .. } => (Some(of.node().last()), *write, *no_exec),
            FdKind::Dir(d) => (Some(d.node.last()), false, false),
            FdKind::Mem(_, d) => (d.file.as_ref().map(|n| n.last()), false, d.no_exec),
            _ => (None, false, false),
        };
        Some((host, written, no_exec, p.g.iso.mnt.clone(), p.g.iso.root.clone()))
    });
    let (host, written, no_exec, mnt, root) = found.flatten().ok_or(-EBADF)?;
    let Some(host) = host else { return Ok(Place { host: None, read_only: false, no_exec }) };
    let all = mnt.agreed(&host, &root);
    let read_only = all.read_only && !written || fs::fs_late::only_read(&host);
    Ok(Place { host: Some(host), read_only, no_exec: no_exec || all.no_exec })
}

/// Type, block size, blocks, free blocks, those free for everyone, files, free files.
fn numbers(host: Option<&str>) -> [u64; 7] {
    const EXT4: u64 = 0xEF53;
    const TMPFS: u64 = 0x0102_1994;
    const MSDOS: u64 = 0x4d44;
    const FILES: [u64; 2] = [1 << 20, 1 << 19];
    if let Some((used, quota)) = host.and_then(fs::ram_usage) {
        let free = quota.saturating_sub(used) / 4096;
        return [TMPFS, 4096, quota / 4096, free, free, FILES[0], FILES[1]];
    }
    let of_disk = |kind: u64, (bs, blocks, free, avail, files, ffree)| [kind, bs, blocks, free, avail, files, ffree];
    if let Some(space) = host.and_then(fs::ext4_space) {
        return of_disk(EXT4, space);
    }
    // a FAT/exFAT/NTFS volume beside "/": its size, not the machine's memory
    if let Some(space) = host.and_then(fs::mount_space) {
        return of_disk(MSDOS, space);
    }
    let (total, free) = (crate::mem::total_bytes() / 4096, crate::mem::free_bytes() / 4096);
    [EXT4, 4096, total, free, free, FILES[0], FILES[1]]
}
