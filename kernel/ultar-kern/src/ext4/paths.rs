//! What a path names, kept from one look to the next. A single `stat` of a program looks the same path up a dozen
//! times – is it there, a link, whose is it, its number, its times – and, for a program in a cell, every folder above
//! it too; each time the walk began at the root: 305 blocks for `/etc/ultar/services/bus.toml`, and 3 to 4 ms for every
//! `open` of a service, which was most of what the system computed at rest (VM on the G1, 25.12.2026).
//!
//! An answer is kept until this file system changes. [`Ext4::op`], the bracket around every change, drops all of them
//! before and after, and nothing is kept while it is open; so does a journal that is lost or replayed. A write past the
//! file systems ([`super::cache_clear`]) drops those of all.
//!
//! Nothing is allowed here: which link is followed in whose view and who may go where, the path walk above this one
//! asks for each part of a path, as before (`isolation/path.rs`, `perm.rs`). Mode and owner in an answer are the
//! inode's own, and giving them other ones is a change like any other.

use super::{names::Names, Ext4, Inode};
use alloc::collections::BTreeMap;
use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Most answers of one kind kept for one file system; one more, and they start anew.
const MOST: usize = 1024;
/// A longer path is looked up every time.
const LONGEST: usize = 256;

/// The inode a path names; `None`: there surely is nothing.
pub(super) type Found = Option<(u64, Inode)>;

/// The answers for one file system.
#[derive(Default)]
pub(super) struct Answers {
    /// Of [`Ext4::lookup`], which follows links.
    followed: BTreeMap<String, Found>,
    /// Of [`Ext4::entry`], where a link in the last part is itself.
    itself: BTreeMap<String, Found>,
    /// Changes under way; they nest.
    changing: u32,
    /// Of [`Ext4::find`]: they outlive a change.
    pub names: Names,
}

impl Answers {
    fn drop_paths(&mut self) {
        self.followed.clear();
        self.itself.clear();
    }

    fn drop_all(&mut self) {
        self.drop_paths();
        self.names = Names::default();
    }
}

/// By [`Ext4::id`]. Taken for a moment and with no other lock wanted inside; one file system's are only asked for with
/// the lock of the mounts held (`fs.rs`), as everything else in it.
pub(super) static ANSWERS: spin::Mutex<BTreeMap<u64, Answers>> = spin::Mutex::new(BTreeMap::new());
/// Answers given from memory, and looked for on the disk.
static COUNT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

impl Ext4 {
    /// What `path` names: the answer from the last look, else `find`'s, which is kept. `find` says `None` when part of
    /// the way could not be read: no answer, the next one looks again.
    pub(super) fn known(&self, follow: bool, path: &str, find: impl FnOnce() -> Option<Found>) -> Found {
        if let Some(found) = self.answer(follow, path) {
            COUNT[0].fetch_add(1, Relaxed);
            return found;
        }
        COUNT[1].fetch_add(1, Relaxed);
        let found = find()?;
        self.keep(follow, path, &found);
        found
    }

    fn answer(&self, follow: bool, path: &str) -> Option<Found> {
        let all = ANSWERS.lock();
        let mine = all.get(&self.id)?;
        if follow { &mine.followed } else { &mine.itself }.get(path).cloned()
    }

    fn keep(&self, follow: bool, path: &str, found: &Found) {
        if path.len() > LONGEST {
            return;
        }
        // the kernel's memory, not that of the group whose program happened to ask first
        crate::heap::kernel(|| {
            let mut all = ANSWERS.lock();
            let mine = all.entry(self.id).or_default();
            if mine.changing > 0 {
                return;
            }
            let kept = if follow { &mut mine.followed } else { &mut mine.itself };
            if kept.len() >= MOST {
                kept.clear();
            }
            kept.insert(String::from(path), found.clone());
        });
    }

    /// The last step of the way to `path` alone, when the folder above it is known: what is there, if it is no link.
    /// `None`: the whole way has to be walked.
    pub(super) fn last_step(&self, path: &str) -> Found {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        if matches!(name, "" | "." | "..") {
            return None;
        }
        let dir = if folder.is_empty() { self.inode(2)? } else { self.answer(true, folder)??.1 };
        if !dir.is_dir() {
            return None;
        }
        let ino = self.find(&dir, name).ok()??;
        let node = self.inode(ino)?;
        (!node.is_link()).then_some((ino, node))
    }

    /// A change of this file system begins, or is over (`false`): what was known counts no longer.
    pub(super) fn changes(&self, begins: bool) {
        crate::heap::kernel(|| {
            let mut all = ANSWERS.lock();
            let mine = all.entry(self.id).or_default();
            mine.drop_paths();
            mine.changing = if begins { mine.changing + 1 } else { mine.changing.saturating_sub(1) };
        });
    }

    /// The content is not what it was, without a change (one that was taken back; the journal: lost, or replayed).
    pub(super) fn forget_paths(&self) {
        if let Some(mine) = ANSWERS.lock().get_mut(&self.id) {
            mine.drop_all();
        }
    }
}

/// The file system `id` is gone.
pub(super) fn gone(id: u64) {
    ANSWERS.lock().remove(&id);
}

/// Everything is looked up again, on every file system.
pub(super) fn forget_all() {
    ANSWERS.lock().values_mut().for_each(Answers::drop_all);
}

/// A line of `/proc/ultar/ext4`: answers kept now, given from memory and looked for since the start; names kept now.
pub(super) fn text() -> String {
    let kept = |of: fn(&Answers) -> usize| -> usize { ANSWERS.lock().values().map(of).sum() };
    let (paths, names) = (kept(|a| a.followed.len() + a.itself.len()), kept(|a| a.names.len()));
    let [given, looked] = [0, 1].map(|i| COUNT[i].load(Relaxed));
    alloc::format!("pfade bekannt {paths} aus_dem_speicher {given} gesucht {looked} namen {names}\n")
}
