//! Which file a descriptor stands for after its name changed (docs/OFFEN-PLAN.md 6.1a).
//!
//! A descriptor keeps the path it was opened at. After a rename that path names nothing, or another
//! file: `fstat` answered with a made-up entry for a renamed file (another inode number than `stat` of the
//! new name) and with the *new* file for a replaced one. The launcher compares the two to know whether
//! an app shows the file the person chose: the second save of a file was refused (Beelink 05.12.2026),
//! and a descriptor of the file that had been replaced counted as the new one.

use super::{OpenFile, OPEN};
use crate::perm::Attr;
use crate::proc::FdKind;
use alloc::string::String;
use alloc::sync::Arc;
use core::sync::atomic::AtomicU64;

/// An open file without a name: removed, or replaced by a rename.
pub struct Gone {
    /// Mode and owner it had last.
    pub attr: Attr,
    /// Its size now.
    pub size: u64,
    /// A number no named file has: the bit [`MARK`] and the place of its content in memory, which stays
    /// the same, and nobody else's, as long as it is open.
    pub ino: u64,
    /// Where it was opened (for the device number).
    pub path: String,
}

/// Neither the inode numbers of the disks (`fs::disk_ino_links`) reach this bit, nor are they even in
/// the memory trees (`syscall::ino` sets bit 0).
const MARK: u64 = 1 << 62;

/// Before the file at `path` is removed or replaced: its mode and owner are kept for the
/// descriptors that are open on it.
pub fn leaving(path: &str) {
    let open = OPEN.lock().iter().find(|(p, _)| p == path).and_then(|(_, w)| w.upgrade());
    if let Some(content) = open {
        let attr = crate::perm::of(path);
        content.lock().left = attr;
    }
}

/// Where the file of a description opened at `opened` is now; without a name: `opened`.
pub fn host_of(of: &OpenFile, opened: &str) -> String {
    of.path().unwrap_or_else(|| String::from(opened))
}

impl OpenFile {
    /// A new description of the same file at position 0 (opened again through `/proc/self/fd`): this
    /// file, also when it was renamed, replaced or removed meanwhile.
    pub fn again(&self) -> Arc<OpenFile> {
        Arc::new(OpenFile { content: self.content.clone(), pos: AtomicU64::new(0) })
    }
}

/// The file behind `fd` of the calling process when it has no name any more; `None` for every
/// other descriptor.
pub fn gone(fd: u64) -> Option<Gone> {
    let (of, path) = crate::syscall::with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::File { of, path, .. }) => Some((of.clone(), path.clone())),
        _ => None,
    })
    .flatten()?;
    let c = of.content.lock();
    if c.path.is_some() {
        return None;
    }
    let attr = c.left.unwrap_or(Attr { mode: 0o100755, uid: 0, gid: 0 });
    let ino = MARK | (Arc::as_ptr(&of.content) as *const () as u64 & (MARK - 1) & !1);
    Some(Gone { attr, size: c.size(), ino, path })
}
