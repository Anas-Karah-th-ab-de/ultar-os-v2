//! What the kernel keeps for an entry that stores nothing on a disk (files, directories, links and sockets in
//! memory): mode and owner, and its number (`st_ino`).
//!
//! The number comes from the name the entry was made under and stays its own: a rename takes it along, and
//! whoever comes to the old name gets another one. Before 25.12.2026 it was made from the name the entry had
//! at the moment of the `stat`: a program that compares numbers took the file it held open for another one
//! after a rename (fdtest `datei`, "openat goes on in the renamed directory").

use super::Attr;
use crate::isolation::mount::below;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

const FNV: u64 = 1099511628211;

/// The table is shared by everybody: what it holds belongs to the kernel, not to the group of the process
/// that made the entry.
static TABLE: Mutex<Table> = Mutex::new(Table { entries: BTreeMap::new(), taken: BTreeSet::new() });

#[derive(Clone, Copy)]
struct Kept {
    attr: Attr,
    number: u64,
}

struct Table {
    /// Host path → what is kept.
    entries: BTreeMap<String, Kept>,
    /// The numbers in use that are not the ones of their entry's name.
    taken: BTreeSet<u64>,
}

/// The number of the name itself. Odd: the numbers of files without a name are even (`ofile/gone.rs`).
fn of_name(path: &str) -> u64 {
    path.bytes().fold(1469598103934665603u64, |h, c| (h ^ c as u64).wrapping_mul(FNV)) | 1
}

impl Table {
    /// The number of a new entry at `path`: its name's, or the next one while an entry that was renamed
    /// still has that.
    fn free(&self, path: &str) -> u64 {
        let mut n = of_name(path);
        while self.taken.contains(&n) {
            n = n.wrapping_mul(FNV);
        }
        n
    }

    fn insert(&mut self, path: String, kept: Kept) {
        if kept.number != of_name(&path) {
            self.taken.insert(kept.number);
        }
        self.entries.insert(path, kept);
    }

    fn take(&mut self, path: &str) -> Option<Kept> {
        let kept = self.entries.remove(path)?;
        self.taken.remove(&kept.number);
        Some(kept)
    }
}

pub(super) fn get(path: &str) -> Option<Attr> {
    TABLE.lock().entries.get(path).map(|k| k.attr)
}

pub(super) fn put(path: &str, attr: Attr) {
    crate::heap::kernel(|| {
        let mut t = TABLE.lock();
        if let Some(k) = t.entries.get_mut(path) {
            k.attr = attr;
            return;
        }
        let number = t.free(path);
        t.insert(String::from(path), Kept { attr, number });
    });
}

/// The number (`st_ino`) of the entry at host path `path`.
pub fn number(path: &str) -> u64 {
    let t = TABLE.lock();
    t.entries.get(path).map_or_else(|| t.free(path), |k| k.number)
}

pub(super) fn forget(path: &str) {
    TABLE.lock().take(path);
}

pub(super) fn forget_tree(root: &str) {
    let mut t = TABLE.lock();
    let gone: Vec<String> = t.entries.keys().filter(|k| below(k, root).is_some()).cloned().collect();
    for k in gone {
        t.take(&k);
    }
}

/// The entry at `from` has the name `to` now, in the place of what stood there, with `attr` and its number.
pub(super) fn moved(from: &str, to: &str, attr: Attr) {
    crate::heap::kernel(|| {
        let mut t = TABLE.lock();
        let number = t.take(from).map_or_else(|| t.free(from), |k| k.number);
        t.take(to);
        t.insert(String::from(to), Kept { attr, number });
    });
}

/// The directory at `from` has the name `to` now: it and what is kept of its contents move along.
pub(super) fn moved_tree(from: &str, to: &str) {
    crate::heap::kernel(|| {
        let mut t = TABLE.lock();
        let below = alloc::format!("{from}/");
        let own: Vec<String> = t.entries.keys().filter(|k| k.as_str() == from || k.starts_with(&below)).cloned().collect();
        for k in own {
            if let Some(kept) = t.take(&k) {
                t.insert(alloc::format!("{to}{}", &k[from.len()..]), kept);
            }
        }
    });
}
