//! The times of files and folders: last read, last modified, last changed (`stat`), noted with every change and set by
//! `utimensat` and its kin (`perm/times.rs` says who may).
//!
//! A disk that is written has the last word: an ext4 keeps all three to the nanosecond in the inode (`ext4/times.rs`),
//! a FAT or exFAT on a removable drive the first two in the steps of its entries (`fs_times.rs`). For what lives in
//! memory they are in the table here – and for the folders of a FAT, which nobody notes there when a name comes or
//! goes. What nobody wrote since the start has the time its disk says, or the start of the system.
//!
//! A service that watches its policy file (logd, busd, settingsd, devd) compares device, inode, size and time: before
//! 16.12.2026 every `stat` said "now" and it read the file every 2 s. A folder has the time an entry of it was last
//! made, removed or renamed ([`entry`]): by it "Files", `make` and fontconfig see that somebody else changed what it
//! holds. Until 25.12.2026 a time that was set was dropped, and an ext4 had whole seconds: unpacked and restored files
//! were all of today, and nothing could be cleaned up by its age.

pub use crate::ext4::{Ns, Times};
use crate::ext4::SECOND;
use crate::fs::times as disk;
use crate::perm::Attr;
use alloc::collections::BTreeMap;
use alloc::string::String;
use spin::Mutex;

/// Times of what no disk notes, by host path.
static TIMES: Mutex<BTreeMap<String, Times>> = Mutex::new(BTreeMap::new());
/// Most paths remembered; when full the table starts again (every file in memory then shows the start of the system
/// once more – one extra reload for a watcher, nothing lost).
const MAX: usize = 65536;

/// What somebody wants with a time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    /// It stays (`UTIME_OMIT`).
    Keep,
    /// Now (`UTIME_NOW`).
    Now,
    /// This one.
    At(Ns),
}

impl Wish {
    fn over(self, had: Ns, now: Ns) -> Ns {
        match self {
            Wish::Keep => had,
            Wish::Now => now,
            Wish::At(t) => t,
        }
    }
}

fn now() -> Ns {
    crate::syscall::wall_ns() as Ns
}

/// The start of the system: the time of what has none.
pub fn started() -> Times {
    Times::all(crate::syscall::start_ns() as Ns)
}

fn keep(path: &str, t: Times) {
    // a kernel table that outlives the writer: charged to the kernel, never to the writer's group
    // (a cell's files would otherwise stay on its account after the cell is gone, GRENZTEST)
    crate::heap::kernel(|| {
        let mut all = TIMES.lock();
        if all.len() >= MAX && !all.contains_key(path) {
            all.clear();
        }
        all.insert(String::from(path), t);
    });
}

/// `path` was stored or made now.
pub fn touch(path: &str) {
    if disk::noted(path, false) {
        return forget(path);
    }
    fresh(path);
}

/// The content of `path` is of now, says the table.
fn fresh(path: &str) {
    let now = now();
    let had = TIMES.lock().get(path).copied();
    keep(path, Times { accessed: had.map_or(now, |t| t.accessed), modified: now, changed: now });
}

/// Mode or owner of `path`, which no disk keeps, changed now.
pub fn changed(path: &str) {
    keep(path, Times { changed: now(), ..of(path) });
}

fn folder_of(path: &str) -> Option<&str> {
    match path.trim_end_matches('/').rsplit_once('/')? {
        ("", _) => Some("/"),
        (folder, _) => Some(folder),
    }
}

/// The entry at `path` was just made, removed or renamed: its folder holds something else now (an ext4 noted that with
/// the entry).
pub fn entry(path: &str) {
    match folder_of(path) {
        Some(folder) if disk::noted(folder, true) => forget(folder),
        Some(folder) => fresh(folder),
        None => {}
    }
}

/// [`entry`] of one that lives in memory (a socket) in a folder that may lie on a disk, which knows nothing of it.
pub fn beside(path: &str) {
    if let Some(folder) = folder_of(path) {
        if set(folder, [Wish::Keep, Wish::Now], |_| Ok(())).is_err() {
            fresh(folder);
        }
    }
}

/// `path` is gone.
pub fn forget(path: &str) {
    TIMES.lock().remove(path);
}

/// Everything at and below `root` is gone (a tmpfs, a drive that was taken out).
pub fn forget_tree(root: &str) {
    TIMES.lock().retain(|k, _| crate::isolation::mount::below(k, root).is_none());
}

/// The entry at `to` was made as a copy of the one at `from`, which goes now (`rename`): it has its times.
pub fn moved(from: &str, to: &str) {
    let t = of(from);
    let _ = set(to, [Wish::At(t.accessed), Wish::At(t.modified)], |_| Ok(()));
}

/// The directory at `from` has the name `to` now: what is in it keeps its times.
pub fn renamed_tree(from: &str, to: &str) {
    let below = alloc::format!("{from}/");
    let mut all = TIMES.lock();
    all.remove(to);
    let own: alloc::vec::Vec<String> = all.keys().filter(|k| k.as_str() == from || k.starts_with(&below)).cloned().collect();
    for k in own {
        if let Some(t) = all.remove(&k) {
            crate::heap::kernel(|| all.insert(alloc::format!("{to}{}", &k[from.len()..]), t));
        }
    }
}

/// Sets last read and last modified of the entry at host path `path` (a link itself); last changed is now. `may` is
/// asked with its mode, owner and group as they are at that moment.
pub fn set(path: &str, [accessed, modified]: [Wish; 2], may: impl Fn(&Attr) -> Result<(), i64>) -> Result<(), i64> {
    let now = now();
    let new = |a: &Attr, t: Times| {
        may(a)?;
        Ok((accessed.over(t.accessed, now), modified.over(t.modified, now)))
    };
    if let Some(done) = disk::set(path, |a, t| new(&a, t)) {
        forget(path);
        return done;
    }
    let attr = crate::perm::of(path).ok_or(-2)?;
    let (accessed, modified) = new(&attr, of(path))?;
    keep(path, Times { accessed, modified, changed: now });
    Ok(())
}

/// The times of `path`.
pub fn of(path: &str) -> Times {
    let kept = TIMES.lock().get(path).copied();
    kept.or_else(|| disk::of(path)).unwrap_or_else(started)
}

/// Puts `t` into a `struct stat` (x86_64: seconds at 72, 88, 104, nanoseconds after each).
pub fn put(stat: &mut [u8], t: Times) {
    for (o, ns) in [(72usize, t.accessed), (88, t.modified), (104, t.changed)] {
        stat[o..o + 8].copy_from_slice(&ns.div_euclid(SECOND).to_le_bytes());
        stat[o + 8..o + 16].copy_from_slice(&ns.rem_euclid(SECOND).to_le_bytes());
    }
}
