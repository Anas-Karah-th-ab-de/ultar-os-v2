//! Modification times of files for `stat` (`st_mtime`, `st_ctime`, `st_atime`).
//!
//! Before 16.12.2026 every `stat` gave the current time: a service that watches its policy file for
//! a change (logd, busd, settingsd, devd compare device, inode, size and change time) saw a "new"
//! file at every look and reloaded it – `log.policy_reloaded` every 2 s on G1. Now a file keeps
//! the time it was last stored (`fs::store_file_res`, which also covers `rename` and `truncate`);
//! a file not written since the start has the time its ext4 inode records, everything else the
//! start of the system. A folder has the time an entry of it was last made, removed or renamed
//! ([`entry`]; not kept over a restart): by it "Files", `make` and fontconfig see that somebody
//! else changed what it holds.

use alloc::collections::BTreeMap;
use alloc::string::String;
use spin::Mutex;

/// Times of files stored since the start, in ns of the wall clock.
static TIMES: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
/// Most paths remembered; when full the table starts again (every file then shows its ext4 or start
/// time once more – one extra reload for a watcher, nothing lost).
const MAX: usize = 65536;

/// `path` was stored now.
pub fn touch(path: &str) {
    let now = crate::syscall::wall_ns();
    // a kernel table that outlives the writer: charged to the kernel, never to the writer's group
    // (a cell's files would otherwise stay on its account after the cell is gone, GRENZTEST)
    crate::heap::kernel(|| {
        let mut t = TIMES.lock();
        if t.len() >= MAX && !t.contains_key(path) {
            t.clear();
        }
        t.insert(String::from(path), now);
    });
}

/// The entry at `path` was just made, removed or renamed: its folder holds something else now.
pub fn entry(path: &str) {
    match path.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) => touch("/"),
        Some((folder, _)) => touch(folder),
        None => {}
    }
}

/// `path` is gone.
pub fn forget(path: &str) {
    TIMES.lock().remove(path);
}

/// The file at `from` has the name `to` now: it keeps its time (the remembered one, else its inode's).
pub fn renamed(from: &str, to: &str) {
    let mut t = TIMES.lock();
    match t.remove(from) {
        Some(ns) => {
            crate::heap::kernel(|| t.insert(String::from(to), ns));
        }
        None => {
            t.remove(to);
        }
    }
}

/// The directory at `from` has the name `to` now: what is in it keeps its times.
pub fn renamed_tree(from: &str, to: &str) {
    let below = alloc::format!("{from}/");
    let mut t = TIMES.lock();
    t.remove(to);
    let own: alloc::vec::Vec<String> = t.keys().filter(|k| k.as_str() == from || k.starts_with(&below)).cloned().collect();
    for k in own {
        if let Some(ns) = t.remove(&k) {
            crate::heap::kernel(|| t.insert(alloc::format!("{to}{}", &k[from.len()..]), ns));
        }
    }
}

/// The modification time of `path` in ns of the wall clock.
pub fn of(path: &str) -> u64 {
    if let Some(t) = TIMES.lock().get(path) {
        return *t;
    }
    match crate::fs::disk_mtime(path) {
        Some(s) if s > 0 => s * 1_000_000_000,
        _ => crate::syscall::start_ns(),
    }
}

/// The three time fields of a `struct stat` (x86_64: seconds at 72, 88, 104, ns after each) set to `ns`.
pub fn put(stat: &mut [u8], ns: u64) {
    let (s, n) = (ns / 1_000_000_000, ns % 1_000_000_000);
    for o in [72usize, 88, 104] {
        stat[o..o + 8].copy_from_slice(&s.to_le_bytes());
        stat[o + 8..o + 16].copy_from_slice(&n.to_le_bytes());
    }
}
