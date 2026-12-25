//! The attributes and numbers (`st_ino`) of entries that no disk keeps them for: files, folders, links and sockets in
//! memory, and what lies on file systems without owners.

use super::Attr;
use crate::fs;
use alloc::collections::BTreeMap;
use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// Host path → attributes and number (`st_ino`), for entries that do not store them on disk.
static ATTRS: Mutex<BTreeMap<String, Kept>> = Mutex::new(BTreeMap::new());

#[derive(Clone, Copy)]
struct Kept {
    attr: Attr,
    /// Stays with the entry when it is renamed; one that is made anew at the same name has another.
    no: u64,
}

/// The next number for an entry in memory: even ones (those made from a path are odd, [`number`]).
static NEXT_NO: AtomicU64 = AtomicU64::new(1000);

/// The attributes the table here keeps for `path` (an entry in memory that a process made).
pub fn in_memory(path: &str) -> Option<Attr> {
    ATTRS.lock().get(path).map(|k| k.attr)
}

/// The number of the entry at host path `path` (`st_ino` where no disk has one): its own if it lives in memory,
/// else one made from the path.
pub fn number(path: &str) -> u64 {
    let kept = ATTRS.lock().get(path).map(|k| k.no);
    kept.unwrap_or_else(|| path.bytes().fold(1469598103934665603u64, |h, c| (h ^ c as u64).wrapping_mul(1099511628211)) | 1)
}

/// Store the attributes of `path`: in the inode on a writable ext4, else in the table.
pub fn store(path: &str, attr: Attr) {
    put(path, attr, None);
}

/// [`store`] of an entry that was made just now: it has a number of its own.
pub(super) fn made(path: &str, attr: Attr) {
    put(path, attr, Some(NEXT_NO.fetch_add(2, Ordering::Relaxed)));
}

/// [`store`] with the number the entry has from now on; `None`: it keeps its own. A link on a disk keeps its owner in
/// its own inode (before 25.12.2026 `lchown` on one gave the file it leads to the new owner and the mode 0777: dpkg
/// does that with every link of a package).
fn put(path: &str, attr: Attr, no: Option<u64>) {
    let stored = match attr.mode & super::S_IFMT {
        super::S_IFLNK => fs::set_link_owner(path, attr.uid, attr.gid),
        _ => fs::set_disk_attr(path, attr.mode & 0o7777, attr.uid, attr.gid),
    };
    if stored {
        return;
    }
    let no = no.unwrap_or_else(|| number(path));
    let key = String::from(path);
    // the table is shared by everybody: it belongs to the kernel
    crate::heap::kernel(|| ATTRS.lock().insert(key, Kept { attr, no }));
    crate::ftime::changed(path);
}

/// The names of entries that a removed group made belong to its parent group from now on (`groups::settle`).
pub fn inherit() {
    ATTRS.lock().keys().for_each(crate::heap::inherit::name);
}

/// The entry at `path` is gone.
pub fn forget(path: &str) {
    ATTRS.lock().remove(path);
}

/// A whole tree (a tmpfs) is gone.
pub fn forget_tree(root: &str) {
    ATTRS.lock().retain(|k, _| crate::isolation::mount::below(k, root).is_none());
}

/// The entry moved (`rename`; called while the old name is still there). Mode and owner go with it
/// wherever they are kept: in the table, or in the old name's inode on a writable ext4 (the new name
/// is a new inode there, root's and `0644` – a private file, written as `.name.new` with `0600` and
/// renamed, came out readable for everybody, and its owner was refused `chmod` on it).
pub fn moved(from: &str, to: &str) {
    let kept = ATTRS.lock().remove(from);
    match kept {
        Some(k) => put(to, k.attr, Some(k.no)),
        None => match fs::disk_attr(from) {
            Some((mode, uid, gid)) => store(to, Attr { mode, uid, gid }),
            None => forget(to),
        },
    }
}

/// A directory moved with its contents: the entries kept in the table below it move along (on disk
/// they are in the inodes, which stay).
pub fn moved_tree(from: &str, to: &str) {
    let mut t = ATTRS.lock();
    let below = alloc::format!("{from}/");
    let keys: alloc::vec::Vec<String> = t.keys().filter(|k| k.as_str() == from || k.starts_with(&below)).cloned().collect();
    for k in keys {
        if let Some(a) = t.remove(&k) {
            let renamed = alloc::format!("{to}{}", &k[from.len()..]);
            crate::heap::kernel(|| t.insert(renamed, a));
        }
    }
}
