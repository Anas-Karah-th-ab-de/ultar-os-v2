//! Sealed memory mapped for reading (`mmap`), for [`crate::memory`].

use rustix::fs::{fcntl_add_seals, fcntl_get_seals, fstat, SealFlags};
use rustix::io::Errno;
use rustix::mm::{mmap, munmap, MapFlags, ProtFlags};
use std::io;
use std::os::fd::BorrowedFd;
use std::ptr::{null_mut, NonNull};

/// The first bytes of a memory file that nobody can write to any more.
#[derive(Debug)]
pub struct Mapped {
    at: NonNull<u8>,
    long: usize,
}

// SAFETY: the mapping belongs to this value alone and is only read; what it shows cannot change
// (see `Mapped::seal`). So it may go to another thread like a `Box<[u8]>`.
unsafe impl Send for Mapped {}
// SAFETY: as above; several threads read what none of them, and no other program, can write.
unsafe impl Sync for Mapped {}

impl Mapped {
    /// Closes the memory file `fd` for writing, for good and for everybody, and maps its first
    /// `long` bytes (at least one).
    pub fn seal(fd: BorrowedFd<'_>, long: usize) -> io::Result<Mapped> {
        let closed = SealFlags::SHRINK | SealFlags::GROW | SealFlags::WRITE;
        // (fails where the seals are complete already: what counts is asked next)
        let _ = fcntl_add_seals(fd, closed | SealFlags::SEAL);
        if !fcntl_get_seals(fd)?.contains(closed) {
            return Err(Errno::PERM.into());
        }
        let size = u64::try_from(fstat(fd)?.st_size).unwrap_or(0);
        if long == 0 || size < long as u64 {
            return Err(Errno::INVAL.into());
        }
        let map = |how| {
            // SAFETY: a fresh mapping (null hint: the kernel chooses the place) for reading. The
            // file has at least `long` bytes and can neither shrink nor be written to (checked
            // seals): every byte stays there, and none ever changes behind a reference.
            unsafe { mmap(null_mut(), long, ProtFlags::READ, how, fd, 0) }
        };
        // Linux before 6.7 refuses to share what is closed for writing even for reading; its
        // private mapping shows the same pages (the Ultar kernel would copy them for one).
        let at = map(MapFlags::SHARED).or_else(|_| map(MapFlags::PRIVATE))?;
        let at = NonNull::new(at.cast()).ok_or(Errno::NOMEM)?;
        Ok(Mapped { at, long })
    }

    /// The bytes.
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: `at` maps `long` readable bytes for the lifetime of `self`, and nobody writes
        // to them (see `seal`).
        unsafe { std::slice::from_raw_parts(self.at.as_ptr(), self.long) }
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: exactly the mapping made in `seal`; no borrow of it outlives `self`.
        let _ = unsafe { munmap(self.at.as_ptr().cast(), self.long) };
    }
}
