//! The kernel's files of a cell's group that hold it and tell when it should go on
//! (`kernel/ultar-kern/src/groups/freeze.rs`): `cgroup.freeze` (`1` holds, `0` lets go on),
//! `cgroup.events` (`frozen 0|1`), `ultar.wake` (`1`: data waits on a connection of the held
//! group).
//!
//! Every path is the group directory the launcher made for the instance plus one of these
//! fixed names – never anything from a request or an event. Files are only opened, never
//! created: a tree without them (Linux without the Ultar kernel's `ultar.wake`) is simply
//! not [`usable`].

use std::io::Write;
use std::path::Path;

const FREEZE: &str = "cgroup.freeze";
const EVENTS: &str = "cgroup.events";
const WAKE: &str = "ultar.wake";
/// Most bytes read from one of the files (they hold a few words).
const MAX_READ: u64 = 256;

fn read(dir: &Path, name: &str) -> Option<String> {
    use std::io::Read;
    let file = std::fs::File::open(dir.join(name)).ok()?;
    let mut text = String::new();
    file.take(MAX_READ).read_to_string(&mut text).ok()?;
    Some(text)
}

fn write(dir: &Path, value: &[u8]) -> std::io::Result<()> {
    // only the kernel's file: never create one
    std::fs::OpenOptions::new()
        .write(true)
        .open(dir.join(FREEZE))?
        .write_all(value)
}

/// Whether the group at `dir` can be held **and** tells when data arrived. Both are needed:
/// a cell that sleeps without the wake-up would miss what it waits for.
pub(crate) fn usable(dir: &Path) -> bool {
    [FREEZE, EVENTS, WAKE]
        .iter()
        .all(|name| dir.join(name).is_file())
}

/// Holds the group at `dir`.
pub(crate) fn freeze(dir: &Path) -> std::io::Result<()> {
    write(dir, b"1")
}

/// Lets the group at `dir` go on.
pub(crate) fn thaw(dir: &Path) -> std::io::Result<()> {
    write(dir, b"0")
}

/// Whether the kernel says the group at `dir` stands still (`cgroup.events`).
pub(crate) fn frozen(dir: &Path) -> bool {
    read(dir, EVENTS).is_some_and(|text| text.lines().any(|line| line.trim() == "frozen 1"))
}

/// Whether data waits on a connection of the held group at `dir` (`ultar.wake`).
pub(crate) fn waits(dir: &Path) -> bool {
    read(dir, WAKE).is_some_and(|text| text.trim() == "1")
}

/// Lets the group at `dir` go on if a run before left it held (a launcher that ended while a
/// cell slept): a start into a held group would stand still at once. Done for every start,
/// whether or not cells are put to sleep now.
pub(crate) fn release_stale(dir: &Path) {
    if frozen(dir) {
        let _ = thaw(dir);
    }
}
