//! Room for an installation: asked before a package is unpacked, and what a write that
//! found the device full means (`launcher.install`, error `ERROR_NO_SPACE`).
//!
//! * Before unpacking, the free bytes of the file system that holds the programs are
//!   compared with what the payload says it unpacks to plus a reserve
//!   ([`crate::config::Config::install_reserve`]). The package file itself already lies on
//!   the device; the launcher makes no copy of it.
//! * The figure of the payload is a hint ([`ultar_pkg::StreamedPackage::unpacked_hint`]),
//!   and other writers use the device meanwhile: a device that runs full while the payload
//!   is unpacked or the installation is recorded gives the same answer, and the staging
//!   directory goes ([`crate::programs::stage_with`]).
//! * A file system that does not say how much is free does not stop an installation.

use crate::error::{LaunchError, PackageError};
use crate::store::StateError;
use rustix::fs::statvfs;
use rustix::io::Errno;
use std::io::ErrorKind;
use std::path::Path;

/// The bytes this process may still write on the file system of `dir` – or, while `dir`
/// does not exist yet, of the nearest folder above it that does. `None`: not known.
pub fn available(dir: &Path) -> Option<u64> {
    let mut at = Some(dir);
    while let Some(path) = at {
        match statvfs(path) {
            Ok(stat) => return Some(stat.f_bavail.saturating_mul(stat.f_frsize)),
            Err(Errno::NOENT) => at = path.parent(),
            Err(_) => return None,
        }
    }
    None
}

/// Whether the file system of `dir` takes nothing (`/data` when its file system cannot be written).
pub fn only_read(dir: &Path) -> bool {
    use rustix::fs::StatVfsMountFlags;
    statvfs(dir).is_ok_and(|stat| stat.f_flag.contains(StatVfsMountFlags::RDONLY))
}

/// Whether `free` bytes hold a program of `unpacked` bytes and leave `reserve`.
pub const fn fits(free: u64, unpacked: u64, reserve: u64) -> bool {
    free >= unpacked.saturating_add(reserve)
}

/// Refuses a payload of `unpacked` bytes when the file system of `root` has no room for
/// it and the reserve.
pub fn room(root: &Path, unpacked: u64, reserve: u64) -> Result<(), PackageError> {
    match available(root) {
        Some(free) if !fits(free, unpacked, reserve) => Err(PackageError::NoSpace),
        _ => Ok(()),
    }
}

/// Whether a write failed because the device (or the user's quota) is full.
pub fn full(kind: ErrorKind) -> bool {
    matches!(kind, ErrorKind::StorageFull | ErrorKind::QuotaExceeded)
}

/// Why a payload was not staged when a write failed with `kind`.
pub(crate) fn refusal(kind: ErrorKind) -> PackageError {
    if full(kind) {
        PackageError::NoSpace
    } else {
        PackageError::Payload
    }
}

/// An installation that could not be moved in place or recorded because the device is
/// full is "no space", not a damaged state.
pub(crate) fn of_install(error: LaunchError) -> LaunchError {
    match error {
        LaunchError::Storage(StateError::Io(kind)) if full(kind) => {
            LaunchError::Package(PackageError::NoSpace)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_is_the_program_and_the_reserve() {
        assert!(fits(100, 60, 40));
        assert!(!fits(99, 60, 40));
        assert!(!fits(u64::MAX - 1, u64::MAX, 5), "no overflow into room");
        let here = std::env::temp_dir();
        let free = available(&here).expect("a real file system answers");
        // a folder that does not exist yet is asked through its parent
        assert!(available(&here.join("not/yet/there")).is_some());
        assert_eq!(room(&here, 0, 0), Ok(()));
        assert_eq!(
            room(&here, free.saturating_add(1 << 30), 0),
            Err(PackageError::NoSpace)
        );
        assert_eq!(room(&here, 0, u64::MAX), Err(PackageError::NoSpace));
    }

    #[test]
    fn a_full_device_is_no_space_everywhere_in_an_installation() {
        assert_eq!(refusal(ErrorKind::StorageFull), PackageError::NoSpace);
        assert_eq!(refusal(ErrorKind::QuotaExceeded), PackageError::NoSpace);
        assert_eq!(refusal(ErrorKind::PermissionDenied), PackageError::Payload);
        let full = LaunchError::Storage(StateError::Io(ErrorKind::StorageFull));
        assert_eq!(
            of_install(full),
            LaunchError::Package(PackageError::NoSpace)
        );
        let other = LaunchError::Storage(StateError::Io(ErrorKind::PermissionDenied));
        assert_eq!(of_install(other), other);
        assert_eq!(of_install(LaunchError::Busy), LaunchError::Busy);
    }
}
