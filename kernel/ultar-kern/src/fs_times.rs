//! The times of what lies on a disk (`ftime.rs`): read from its inode (ext4) or its entry (FAT, exFAT on a removable
//! drive) and set there.

use super::{
    attr_of, ext4_at, ext4_errno, ext4_target, ram_has, rw_target, tmpfs, with_ext4, with_rw,
    FILES_GROUP,
};
use crate::ext4::{Ns, Times};
use crate::perm::{Attr, S_IFREG};

/// The times the disk has for the entry at `path`. `None`: none has any for it – it lies in memory, on a disk that is
/// only read and no ext4, or is the root folder of a FAT.
pub fn of(path: &str) -> Option<Times> {
    if tmpfs::is_private(path) || ram_has(path) {
        return None;
    }
    if let Some((i, rel)) = ext4_at(path) {
        return with_ext4(i, |x| x.times(&rel))?;
    }
    let (i, rel) = rw_target(path)?;
    let t = with_rw(i, |x| x.times(&rel))??;
    // (such an entry does not say when it was changed itself)
    Some(Times {
        accessed: t.accessed,
        modified: t.modified,
        changed: t.modified,
    })
}

/// Whether the disk notes the time of what is at `path` itself, with every change: an ext4 of files and folders, a FAT
/// of files only.
pub fn noted(path: &str, folder: bool) -> bool {
    !tmpfs::is_private(path)
        && !ram_has(path)
        && (ext4_target(path).is_some() || !folder && rw_target(path).is_some())
}

/// Sets last read and last modified of the entry at `path` on its disk (a link itself, never what it leads to). `new`
/// makes them from its attributes and times as they are at that moment, or refuses; it is asked while the file
/// systems are held. `None`: no disk keeps them.
pub fn set(
    path: &str,
    new: impl FnOnce(Attr, Times) -> Result<(Ns, Ns), i64>,
) -> Option<Result<(), i64>> {
    if tmpfs::is_private(path) || ram_has(path) {
        return None;
    }
    if let Some((i, rel)) = ext4_target(path) {
        let drive = path.starts_with("/media/");
        let done = with_ext4(i, |x| {
            x.set_times(&rel, |n| {
                let (mode, uid, gid) = attr_of(n, drive);
                new(Attr { mode, uid, gid }, n.times)
            })
        })?;
        return Some(done.unwrap_or_else(|e| Err(ext4_errno(e))));
    }
    let (i, rel) = rw_target(path).filter(|(_, rel)| !rel.trim_matches('/').is_empty())?;
    // whose a file is such a drive does not say (`persons_drive`)
    let attr = Attr {
        mode: S_IFREG | 0o775,
        uid: 0,
        gid: FILES_GROUP,
    };
    with_rw(i, |x| {
        let t = x.times(&rel).ok_or(-2)?;
        let (accessed, modified) = new(
            attr,
            Times {
                accessed: t.accessed,
                modified: t.modified,
                changed: t.modified,
            },
        )?;
        // (one that stays is not written again in other steps)
        x.set_times(
            &rel,
            (accessed != t.accessed).then_some(accessed),
            (modified != t.modified).then_some(modified),
        )
    })
}
