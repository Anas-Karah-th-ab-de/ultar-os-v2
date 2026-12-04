//! A file of a system service the compositor follows (the launcher's app rights and app
//! origins): opened once without following a link, trusted only when it is a regular file
//! of the configured owner that nobody else may write and at most [`MAX_BYTES`] long; the
//! owner, mode, size and stamp come from the open descriptor and the text is read from it
//! (review L-8: no check of one file and read of another).

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Largest file read.
pub const MAX_BYTES: u64 = 256 * 1024;
/// `O_NOFOLLOW` (the generic Linux value on x86_64; aarch64 has its own).
#[cfg(target_arch = "aarch64")]
const O_NOFOLLOW: i32 = 0o100_000;
#[cfg(not(target_arch = "aarch64"))]
const O_NOFOLLOW: i32 = 0o400_000;
/// `O_NONBLOCK`: a FIFO in place of the file must not hold the compositor.
const O_NONBLOCK: i32 = 0o4000;

/// Identity of the file's content as the kernel reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    dev: u64,
    ino: u64,
    len: u64,
    mtime: i64,
    mtime_nsec: i64,
}

/// What a look at the file found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    /// Same content as at the last look.
    Unchanged,
    /// There is no file.
    Absent,
    /// Not trusted (owner, mode, size, a link, unreadable).
    Refused,
    /// New trusted text.
    Text(String),
}

/// One followed file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedFile {
    path: PathBuf,
    owner: u32,
    stamp: Option<Stamp>,
}

impl TrustedFile {
    /// The file at `path`, written by `owner`.
    pub fn new(path: PathBuf, owner: u32) -> Self {
        Self {
            path,
            owner,
            stamp: None,
        }
    }

    /// Its path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Looks at the file again; reads it only when it changed since the last look.
    pub fn look(&mut self) -> Look {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        let opened = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(O_NOFOLLOW | O_NONBLOCK)
            .open(&self.path);
        let Ok(file) = opened else {
            self.stamp = None;
            return if self.path.exists() || self.path.is_symlink() {
                Look::Refused
            } else {
                Look::Absent
            };
        };
        let Ok(meta) = file.metadata() else {
            self.stamp = None;
            return Look::Refused;
        };
        let stamp = Stamp {
            dev: meta.dev(),
            ino: meta.ino(),
            len: meta.len(),
            mtime: meta.mtime(),
            mtime_nsec: meta.mtime_nsec(),
        };
        if self.stamp == Some(stamp) {
            return Look::Unchanged;
        }
        self.stamp = Some(stamp);
        let trusted = meta.file_type().is_file()
            && meta.uid() == self.owner
            && meta.mode() & 0o022 == 0
            && meta.len() <= MAX_BYTES;
        let mut text = String::new();
        if trusted && file.take(MAX_BYTES + 1).read_to_string(&mut text).is_ok() {
            Look::Text(text)
        } else {
            Look::Refused
        }
    }
}
