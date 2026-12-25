//! What `fstat` says about a file or directory that lost its name while it is open (docs/OFFEN-PLAN.md 6.1a).
//!
//! A descriptor stands for the file it opened ([`super::Node`]). For a file that was replaced by a rename
//! `fstat` used to answer with the *new* file: the launcher compares the two to know whether an app shows
//! the file the person chose, and the second save of a file was refused (Beelink 05.12.2026).

use super::{Node, OpenFile};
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
    /// A number no named file has: the bit [`MARK`] and the place of its node in memory, which stays
    /// the same, and nobody else's, as long as it is open.
    pub ino: u64,
    /// Where it was last (for the device number).
    pub path: String,
}

/// Neither the inode numbers of the disks (`fs::disk_ino_links`) reach this bit, nor are they even in
/// the memory trees (`perm::number`: made from a path they are odd, those of entries in memory small).
const MARK: u64 = 1 << 62;

impl OpenFile {
    /// A new description of the same file at position 0 (opened again through `/proc/self/fd`): this
    /// file, also when it was renamed, replaced or removed meanwhile.
    pub fn again(&self) -> Arc<OpenFile> {
        let made = self
            .made
            .as_ref()
            .and_then(|_| super::made::open(&self.node.last(), self.data(), false));
        made.unwrap_or_else(|| {
            Arc::new(OpenFile {
                node: self.node.clone(),
                content: self.content.clone(),
                pos: AtomicU64::new(0),
                made: None,
            })
        })
    }
}

/// The file or directory behind `fd` of the calling process when it has no name any more; `None` for
/// every other descriptor.
pub fn gone(fd: u64) -> Option<Gone> {
    enum Size {
        Known(u64, u32),
        Of(Arc<OpenFile>),
    }
    let (node, size): (Arc<Node>, Size) =
        crate::syscall::with(|p| match p.fd(fd).map(|d| &d.kind) {
            Some(FdKind::File { of, .. }) => Some((of.node().clone(), Size::Of(of.clone()))),
            Some(FdKind::Dir(d)) => Some((d.node.clone(), Size::Known(4096, 0o040755))),
            Some(FdKind::Mem(m, d)) => d.file.clone().map(|n| (n, Size::Known(m.size(), 0o100755))),
            _ => None,
        })
        .flatten()?;
    if node.path().is_some() {
        return None;
    }
    let (size, mode) = match size {
        Size::Known(n, mode) => (n, mode),
        Size::Of(of) => (of.len(), 0o100755),
    };
    let attr = node.left().unwrap_or(Attr {
        mode,
        uid: 0,
        gid: 0,
    });
    let ino = MARK | (Arc::as_ptr(&node) as *const () as u64 & (MARK - 1) & !1);
    Some(Gone {
        attr,
        size,
        ino,
        path: node.last(),
    })
}
