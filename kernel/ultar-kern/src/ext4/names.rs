//! Names in folders, kept from one look to the next: the inode a name stands for, or that there is none. Every
//! change makes what paths name unknown (`paths.rs`), and for a single new file each folder above it was searched
//! again some 40 times – half of what the kernel computed while it unpacked a Linux area (25.12.2026).
//!
//! What stands in a folder changes in two places, [`Ext4::dir_add`] and [`Ext4::dir_remove`]; both say so here, and
//! [`Ext4::free_inode`] when a folder is gone. Everything is dropped with what paths name at other times: a change
//! that is taken back, a journal that is lost or replayed, a write past the file systems, a machine short of memory.

use super::{paths::ANSWERS, Ext4};
use alloc::collections::BTreeMap;
use alloc::string::String;

/// Most names kept for one file system; one more, and they start anew.
const MOST: usize = 4096;
/// Bytes of the longest name an ext4 can have. Who asks for a longer one gets no room for it here.
const LONGEST: usize = 255;

struct Known {
    folder: u64,
    name: String,
    /// `None`: there is no such name.
    ino: Option<u64>,
}

/// The names of one file system, by [`place`].
#[derive(Default)]
pub(super) struct Names(BTreeMap<u64, Known>);

/// Where `name` in `folder` is kept. Two that share a place push each other out; [`Names::get`] compares them whole.
fn place(folder: u64, name: &str) -> u64 {
    const PRIME: u64 = 0x0100_0000_01b3;
    let start = (folder ^ 0xcbf2_9ce4_8422_2325).wrapping_mul(PRIME);
    name.bytes().fold(start, |h, b| (h ^ u64::from(b)).wrapping_mul(PRIME))
}

impl Names {
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    fn get(&self, folder: u64, name: &str) -> Option<Option<u64>> {
        self.0.get(&place(folder, name)).filter(|k| k.folder == folder && k.name == name).map(|k| k.ino)
    }

    fn keep(&mut self, folder: u64, name: &str, ino: Option<u64>) {
        if self.0.len() >= MOST {
            self.0.clear();
        }
        self.0.insert(place(folder, name), Known { folder, name: String::from(name), ino });
    }
}

impl Ext4 {
    /// What `name` in the folder `folder` stands for, if that is known.
    pub(super) fn name_known(&self, folder: u64, name: &str) -> Option<Option<u64>> {
        ANSWERS.lock().get(&self.id)?.names.get(folder, name)
    }

    /// `name` in `folder` stands for `ino` now, or for nothing.
    pub(super) fn name_is(&self, folder: u64, name: &str, ino: Option<u64>) {
        // (a name that is no UTF-8 is asked for as it is shown, and two of them can look alike)
        if name.len() <= LONGEST && !name.contains(char::REPLACEMENT_CHARACTER) {
            self.names(|n| n.keep(folder, name, ino));
        }
    }

    /// `name` in `folder` is about to change.
    pub(super) fn name_unknown(&self, folder: u64, name: &str) {
        self.names(|n| n.0.remove(&place(folder, name)));
    }

    /// The folder is gone: another one may get its number.
    pub(super) fn folder_gone(&self, folder: u64) {
        self.names(|n| n.0.retain(|_, k| k.folder != folder));
    }

    /// (The kernel's memory, not that of the group whose program happened to ask first.)
    fn names<R>(&self, f: impl FnOnce(&mut Names) -> R) -> R {
        crate::heap::kernel(|| f(&mut ANSWERS.lock().entry(self.id).or_default().names))
    }
}
