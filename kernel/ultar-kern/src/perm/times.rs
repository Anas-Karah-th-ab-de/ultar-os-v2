//! `utimensat`, `futimesat`, `utimes`, `utime`: who may set the times of an entry, and to what – as on Linux.
//!
//! Any time: the owner, `FILE_ADMIN`, and a cell on its own mounts (`cell_owns`, as for `chmod`: unpacking hands the
//! file to its owner first). "Now" for both: also who may write the file. On a person's drive, which says nothing
//! about who owns a file here, writing is enough for any time (as Linux' `allow_utime` for FAT). Everybody else gets
//! `EPERM`, or `EACCES` for "now". A file system that is only read: `EROFS`.

use super::{allows, admin_reaches, at, cell_owns, exempt, fd_path, fd_writable, of, subject, sys_access, target, Attr, Cred};
use super::{AT_EACCESS, AT_SYMLINK_NOFOLLOW, EACCES, EFAULT, EINVAL, ENOENT, EPERM, EROFS, W};
use crate::ext4::{Ns, SECOND};
use crate::fs::fs_late::only_read;
use crate::ftime::Wish;
use crate::ofile::OpenFile;
use alloc::sync::Arc;

/// In the nanoseconds of a time: now, unchanged.
const UTIME_NOW: i64 = 0x3fff_ffff;
const UTIME_OMIT: i64 = 0x3fff_fffe;
const AT_EMPTY_PATH: u64 = 0x1000;
const AT_FDCWD: i64 = -100;

/// Last read, last modified: seconds and a part of a second each, as the caller wrote them.
type Pair = [(i64, i64); 2];

/// The `N` numbers at `at` of the caller.
fn numbers<const N: usize>(at: u64) -> Result<[i64; N], i64> {
    let raw = crate::syscall::get(at, N * 8).filter(|b| b.len() == N * 8).ok_or(-EFAULT)?;
    let mut out = [0i64; N];
    for (n, b) in out.iter_mut().zip(raw.as_chunks::<8>().0) {
        *n = i64::from_le_bytes(*b);
    }
    Ok(out)
}

/// A time in nanoseconds; the nearest one the kernel counts.
fn ns(secs: i64, nanos: i64) -> Ns {
    secs.saturating_mul(SECOND).saturating_add(nanos)
}

fn wish((secs, nanos): (i64, i64)) -> Result<Wish, i64> {
    match nanos {
        UTIME_NOW => Ok(Wish::Now),
        UTIME_OMIT => Ok(Wish::Keep),
        0..SECOND => Ok(Wish::At(ns(secs, nanos))),
        _ => Err(-EINVAL),
    }
}

/// Whether the caller may set the times of an entry.
struct Who {
    cred: Cred,
    /// It passes as the owner of anything there.
    any: bool,
    /// The entry lies on a person's drive.
    drive: bool,
}

impl Who {
    fn asks(host: &str) -> Who {
        let (cred, admin, _) = subject();
        let any = admin && admin_reaches(host, true) || cell_owns(host);
        Who { cred: at(host, &cred), any, drive: host.starts_with("/media/") }
    }

    /// `given`: to anything but "now" for both.
    fn may(&self, a: &Attr, given: bool) -> Result<(), i64> {
        let writes = !given || self.drive;
        match self.any || self.cred.euid() == a.uid || writes && allows(a, &self.cred, W) {
            true => Ok(()),
            false => Err(if given { -EPERM } else { -EACCES }),
        }
    }
}

/// Sets the times of the entry at host path `host`, on a mount the caller may change; `by`: through this description.
fn set(host: &str, by: Option<Arc<OpenFile>>, wishes: [Wish; 2]) -> Result<(), i64> {
    if only_read(host) {
        return Err(-EROFS);
    }
    let given = wishes != [Wish::Now; 2];
    let who = Who::asks(host);
    who.may(&of(host).ok_or(-ENOENT)?, given)?;
    // what was written into it so far is stored first: a store notes a time of its own
    crate::ofile::settle(host, by)?;
    crate::ftime::set(host, wishes, |a| who.may(a, given))?;
    // (who sets one of the two says that it was read, or written)
    match wishes {
        [_, Wish::Keep] => crate::notify::read_time(host),
        [Wish::Keep, _] => crate::notify::changed(host, crate::notify::MODIFY),
        _ => crate::notify::attributes(host),
    }
    Ok(())
}

/// The entry behind the descriptor `fd`. What no file system keeps – a pipe, a socket, a device, a file that was
/// removed – has nowhere to put a time: done.
fn by_fd(fd: u64, wishes: [Wish; 2]) -> Result<(), i64> {
    let host = match fd_path(fd) {
        Ok(host) if exempt(&host) => return if wishes == [Wish::Now; 2] { Ok(()) } else { Err(-EPERM) },
        Ok(host) => host,
        Err(e) if [-EINVAL, -ENOENT].contains(&e) => return Ok(()),
        Err(e) => return Err(e),
    };
    fd_writable(&host)?;
    set(&host, crate::ofile::description(fd), wishes)
}

fn by_path(dirfd: i64, path: u64, wishes: [Wish; 2], flags: u64) -> Result<(), i64> {
    match target(dirfd, path, flags & AT_SYMLINK_NOFOLLOW == 0) {
        Ok(host) => set(&host, None, wishes),
        // the kernel's own trees: "now" is the business of who may write there, and changes nothing
        Err(e) if e == -EPERM && wishes == [Wish::Now; 2] => match sys_access(dirfd, path, W.into(), flags & AT_SYMLINK_NOFOLLOW | AT_EACCESS) {
            0 => Ok(()),
            e => Err(e),
        },
        Err(e) => Err(e),
    }
}

/// `path` 0: the descriptor `dirfd` itself. `times` `None`: both are now.
fn change(dirfd: i64, path: u64, times: Option<Pair>, flags: u64) -> Result<(), i64> {
    // (nothing to do: Linux does not even look at the path)
    if times.is_some_and(|t| t.iter().all(|t| t.1 == UTIME_OMIT)) {
        return Ok(());
    }
    if flags & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH) != 0 {
        return Err(-EINVAL);
    }
    let wishes = match times {
        None => [Wish::Now; 2],
        Some([a, m]) => [wish(a)?, wish(m)?],
    };
    let itself = flags & AT_EMPTY_PATH != 0 && crate::syscall::ustr(path).is_some_and(|p| p.is_empty());
    match path == 0 && dirfd != AT_FDCWD || itself {
        true => by_fd(dirfd as u64, wishes),
        false => by_path(dirfd, path, wishes, flags),
    }
}

fn answer(done: Result<(), i64>) -> i64 {
    done.err().unwrap_or(0)
}

/// `utimensat` (with it `futimens`: no path).
pub fn sys_utimensat(dirfd: i64, path: u64, times: u64, flags: u64) -> i64 {
    let read = || match times {
        0 => Ok(None),
        at => numbers::<4>(at).map(|[a, an, m, mn]| Some([(a, an), (m, mn)])),
    };
    answer(read().and_then(|t| change(dirfd, path, t, flags)))
}

/// `futimesat`, `utimes`: microseconds.
pub fn sys_futimesat(dirfd: i64, path: u64, times: u64) -> i64 {
    let read = || {
        if times == 0 {
            return Ok(None);
        }
        let [a, an, m, mn] = numbers::<4>(times)?;
        let micros = |n: i64| (0..1_000_000).contains(&n).then_some(n * 1000).ok_or(-EINVAL);
        Ok(Some([(a, micros(an)?), (m, micros(mn)?)]))
    };
    answer(read().and_then(|t| change(dirfd, path, t, 0)))
}

/// `utime`: whole seconds.
pub fn sys_utime(path: u64, times: u64) -> i64 {
    let read = || match times {
        0 => Ok(None),
        at => numbers::<2>(at).map(|[a, m]| Some([(a, 0), (m, 0)])),
    };
    answer(read().and_then(|t| change(AT_FDCWD, path, t, 0)))
}
