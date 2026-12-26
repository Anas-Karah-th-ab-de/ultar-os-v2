//! The times in an inode: 32 bits of seconds each, and in an inode of more than 128 bytes an extra word with two more
//! bits of them and the nanoseconds (as Linux). Without that word a time ends in 2038 and has whole seconds.

use super::{le16, le32, put32, Ext4, Inode, WResult, NOT_FOUND};

/// Nanoseconds since 1970 (negative: before); the years 1677 to 2262.
pub type Ns = i64;
/// Nanoseconds of a second.
pub const SECOND: Ns = 1_000_000_000;

/// The times of a file or folder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Times {
    /// Last read, as far as somebody said so (`utimensat`): reading a file does not change it.
    pub accessed: Ns,
    /// Content last changed; a folder: a name in it.
    pub modified: Ns,
    /// Content, owner, mode, names or times last changed. Nobody can set it.
    pub changed: Ns,
}

impl Times {
    /// All three are `at`.
    pub fn all(at: Ns) -> Times {
        Times { accessed: at, modified: at, changed: at }
    }
}

/// Where a time stands in the inode: its seconds, its extra word.
type At = (usize, usize);
const ACCESSED: At = (0x08, 0x8C);
const CHANGED: At = (0x0C, 0x84);
const MODIFIED: At = (0x10, 0x88);
const MADE: At = (0x90, 0x94);

/// Whether the word at `at` belongs to the inode `raw`: behind the first 128 bytes only as many do as it says.
fn there(raw: &[u8], at: usize) -> bool {
    at + 4 <= 128 || at + 4 <= raw.len() && at + 4 <= 128 + le16(raw, 0x80) as usize
}

fn get(raw: &[u8], (at, extra): At) -> Ns {
    let more = if there(raw, extra) { le32(raw, extra) } else { 0 };
    let secs = i64::from(le32(raw, at) as i32) + ((more & 3) << 32) as i64;
    secs.saturating_mul(SECOND).saturating_add(((more >> 2) as i64).min(SECOND - 1))
}

fn put(raw: &mut [u8], (at, extra): At, ns: Ns) {
    if !there(raw, at) {
        return;
    }
    let wide = there(raw, extra);
    let last = if wide { i64::MAX } else { i64::from(i32::MAX) };
    let secs = ns.div_euclid(SECOND);
    // a time the inode cannot hold: the nearest one it can (as Linux)
    let held = secs.clamp(i64::from(i32::MIN), last);
    put32(raw, at, held as u64);
    if wide {
        let nanos = if held == secs { ns.rem_euclid(SECOND) } else { 0 };
        let epoch = (held - i64::from(held as i32)) >> 32;
        put32(raw, extra, (nanos << 2 | epoch & 3) as u64);
    }
}

fn now() -> Ns {
    crate::syscall::wall_ns() as Ns
}

/// The times of the inode `raw`.
pub(super) fn of(raw: &[u8]) -> Times {
    Times { accessed: get(raw, ACCESSED), modified: get(raw, MODIFIED), changed: get(raw, CHANGED) }
}

/// The inode `raw` is made now.
pub(super) fn made(raw: &mut [u8]) {
    let now = now();
    [ACCESSED, CHANGED, MODIFIED, MADE].into_iter().for_each(|at| put(raw, at, now));
}

/// The content of the inode `raw` is another now.
pub(super) fn written(raw: &mut [u8]) {
    let now = now();
    put(raw, MODIFIED, now);
    put(raw, CHANGED, now);
}

/// Something else about the inode `raw` is another now: its mode, its owner, how many names it has.
pub(super) fn touched(raw: &mut [u8]) {
    put(raw, CHANGED, now());
}

impl Ext4 {
    /// The times of the entry at `path`: of a link itself, not of what it leads to.
    pub fn times(&self, path: &str) -> Option<Times> {
        self.entry(path).map(|(_, node)| node.times)
    }

    /// Sets last read and last modified of the entry at `path` (a link itself, never what it leads to). `new` makes
    /// them from the entry as it is at that moment, or refuses; then nothing is written.
    pub fn set_times<E>(&self, path: &str, new: impl FnOnce(&Inode) -> Result<(Ns, Ns), E>) -> WResult<Result<(), E>> {
        self.op(|| {
            let (ino, node) = self.entry(path).ok_or(NOT_FOUND)?;
            let (accessed, modified) = match new(&node) {
                Ok(t) => t,
                Err(e) => return Ok(Err(e)),
            };
            let mut raw = self.get_raw(ino)?;
            put(&mut raw, ACCESSED, accessed);
            put(&mut raw, MODIFIED, modified);
            touched(&mut raw);
            self.put_inode(ino, &mut raw).map(Ok)
        })
    }

    /// A new entry in the folder `dino`: its number, kind and name.
    pub(super) fn dir_add(&self, dino: u64, name: &str, ino: u64, ftype: u8) -> WResult<()> {
        self.name_unknown(dino, name);
        self.put_entry(dino, name, ino, ftype)?;
        self.name_is(dino, name, Some(ino));
        self.names_changed(dino);
        Ok(())
    }

    /// Takes the entry `name` out of the folder `dino`; its inode number.
    pub(super) fn dir_remove(&self, dino: u64, name: &str) -> WResult<u64> {
        self.name_unknown(dino, name);
        let ino = self.take_entry(dino, name)?;
        self.names_changed(dino);
        Ok(ino)
    }

    /// The inode `ino` has another name now: its content is as old as before, it itself changed.
    pub(super) fn renamed(&self, ino: u64) {
        self.note(ino, touched);
    }

    /// The time of the folder `dino` is now.
    fn names_changed(&self, dino: u64) {
        self.note(dino, written);
    }

    /// Notes a time in the inode `ino`. (Not worth failing for: what it is of is on the disk already.)
    fn note(&self, ino: u64, how: fn(&mut [u8])) {
        if let Ok(mut raw) = self.get_raw(ino) {
            how(&mut raw);
            let _ = self.put_inode(ino, &mut raw);
        }
    }
}
