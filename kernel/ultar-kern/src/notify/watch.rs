//! What one `inotify` instance watches and what it has to tell: paths, masks and the queue, without the kernel around
//! it (host tests: `tools/fuzz/kern/src/notify_tests.rs`). The answers are those of Linux 6.18, order included.
//!
//! A watch lies on a path and follows it through renames ([`Watches::moved`]). What was removed while somebody has it
//! open keeps its watch under a key of its own – no path – until it is closed ([`Watches::over`]).

use alloc::collections::{BTreeMap, VecDeque};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ops::Bound;

pub const ACCESS: u32 = 0x1;
pub const MODIFY: u32 = 0x2;
pub const ATTRIB: u32 = 0x4;
pub const CLOSE_WRITE: u32 = 0x8;
pub const CLOSE_NOWRITE: u32 = 0x10;
pub const OPEN: u32 = 0x20;
pub const MOVED_FROM: u32 = 0x40;
pub const MOVED_TO: u32 = 0x80;
pub const CREATE: u32 = 0x100;
pub const DELETE: u32 = 0x200;
pub const DELETE_SELF: u32 = 0x400;
pub const MOVE_SELF: u32 = 0x800;
/// What a program can ask for.
pub const EVENTS: u32 = 0xfff;
/// Told without being asked for: the file system went, events were lost, the watch is over.
pub const UNMOUNT: u32 = 0x2000;
pub const Q_OVERFLOW: u32 = 0x4000;
pub const IGNORED: u32 = 0x8000;
/// It happened to a folder.
pub const ISDIR: u32 = 0x4000_0000;

pub const ONLYDIR: u32 = 0x0100_0000;
pub const DONT_FOLLOW: u32 = 0x0200_0000;
const EXCL_UNLINK: u32 = 0x0400_0000;
pub const MASK_CREATE: u32 = 0x1000_0000;
pub const MASK_ADD: u32 = 0x2000_0000;
const ONESHOT: u32 = 0x8000_0000;
/// Everything that has a meaning in the mask of `inotify_add_watch`; one of these must be in it.
pub const KNOWN: u32 = EVENTS | UNMOUNT | Q_OVERFLOW | IGNORED | HOW;
const HOW: u32 = ONLYDIR | DONT_FOLLOW | EXCL_UNLINK | MASK_CREATE | MASK_ADD | ISDIR | ONESHOT;

/// Most events that wait to be read; the next one becomes "some were lost" (Linux: `max_queued_events`).
pub const MOST_EVENTS: usize = 16384;
/// Size of `struct inotify_event` without the name: watch, mask, cookie, length of the name.
const HEAD: usize = 16;
/// Room an empty queue keeps.
const KEEP: usize = 4096;

const EEXIST: i64 = 17;
const EINVAL: i64 = 22;

/// The folder a path lies in, and its name there.
fn split(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some(("", name)) => ("/", name),
        Some(parts) => parts,
        None => ("", ""),
    }
}

/// A name as it stands in an event: zeros behind it fill `room`.
fn padded(name: &str, room: u32) -> impl Iterator<Item = u8> + '_ {
    name.bytes().chain(core::iter::repeat(0)).take(room as usize)
}

/// Events as the program reads them.
#[derive(Default)]
struct Queue {
    bytes: VecDeque<u8>,
    events: usize,
    /// Length of the event at the end.
    last: usize,
    /// It says already that some were lost.
    lost: bool,
}

impl Queue {
    fn number(&self, at: usize) -> u32 {
        (0..4).fold(0, |v, i| v | u32::from(self.bytes.get(at + i).copied().unwrap_or(0)) << (8 * i))
    }

    /// Mask and length of the event at `at`.
    fn event(&self, at: usize) -> Option<(u32, usize)> {
        (at + HEAD <= self.bytes.len()).then(|| (self.number(at + 4), HEAD + self.number(at + 12) as usize))
    }

    fn put(&mut self, head: [u32; 4], name: &str) {
        self.bytes.extend(head.iter().flat_map(|v| v.to_le_bytes()));
        self.bytes.extend(padded(name, head[3]));
        self.events += 1;
        self.last = HEAD + head[3] as usize;
    }

    /// Whether the event at the end says the same (then it is told once).
    fn repeats(&self, head: &[u32; 4], name: &str) -> bool {
        let len = HEAD + head[3] as usize;
        let Some(at) = self.bytes.len().checked_sub(self.last).filter(|_| self.last == len) else { return false };
        let same = head.iter().enumerate().all(|(i, v)| self.number(at + 4 * i) == *v);
        same && self.bytes.range(at + HEAD..).copied().eq(padded(name, head[3]))
    }

    /// `true`: the reader has something new.
    fn push(&mut self, wd: i32, mask: u32, cookie: u32, name: &str) -> bool {
        let named = if name.is_empty() { 0 } else { (name.len() + 1).next_multiple_of(HEAD) };
        let head = [wd as u32, mask, cookie, named as u32];
        if self.repeats(&head, name) {
            return false;
        }
        // (behind every event there is room for the one that says that some were lost)
        if self.events >= MOST_EVENTS || self.bytes.try_reserve(2 * HEAD + named).is_err() {
            if !core::mem::replace(&mut self.lost, true) {
                self.put([-1i32 as u32, Q_OVERFLOW, 0, 0], "");
                return true;
            }
            return false;
        }
        self.put(head, name);
        true
    }
}

struct Watch {
    at: Arc<str>,
    mask: u32,
}

#[derive(Default)]
pub struct Watches {
    by: BTreeMap<i32, Watch>,
    at: BTreeMap<Arc<str>, i32>,
    /// The number given last.
    number: i32,
    /// Joins the two halves of a rename.
    cookie: u32,
    /// Everything its watches asked for since the first of them; [`IGNORED`] while there is one.
    wanted: u32,
    queue: Queue,
}

impl Watches {
    /// `None`: no memory.
    pub fn new() -> Option<Watches> {
        let mut w = Watches::default();
        w.queue.bytes.try_reserve(HEAD).ok().map(|()| w)
    }

    pub fn count(&self) -> usize {
        self.by.len()
    }

    /// Everything its watches ask for, and maybe more ([`IGNORED`]: there is one); 0 without a watch.
    pub fn wanted(&self) -> u32 {
        self.wanted
    }

    /// Whether what is at `path` is watched itself.
    pub fn has(&self, path: &str) -> bool {
        self.at.contains_key(path)
    }

    /// Watches what is at `path`, or changes what is asked of it. `mask`: checked by the caller.
    pub fn add(&mut self, path: &str, mask: u32) -> Result<i32, i64> {
        let asked = mask & (EVENTS | EXCL_UNLINK | ONESHOT);
        let known = self.at.get(path).copied();
        if known.is_some() && mask & MASK_CREATE != 0 {
            return Err(-EEXIST);
        }
        self.wanted |= asked & EVENTS | IGNORED;
        if let Some(wd) = known {
            if let Some(w) = self.by.get_mut(&wd) {
                w.mask = asked | if mask & MASK_ADD != 0 { w.mask } else { 0 };
            }
            return Ok(wd);
        }
        // (a number is not given again soon: a program may still have events of the watch it had)
        loop {
            self.number = self.number.checked_add(1).unwrap_or(1);
            if !self.by.contains_key(&self.number) {
                break;
            }
        }
        let at: Arc<str> = Arc::from(path);
        self.at.insert(at.clone(), self.number);
        self.by.insert(self.number, Watch { at, mask: asked });
        Ok(self.number)
    }

    /// Takes the watch `wd` away without a word (what it was set on is gone); `false`: there is none.
    pub fn forget(&mut self, wd: i32) -> bool {
        let there = self.by.remove(&wd).is_some_and(|w| self.at.remove(&w.at).is_some());
        if self.by.is_empty() {
            self.wanted = 0;
        }
        there
    }

    /// `inotify_rm_watch`: the program hears of the end, too.
    pub fn end(&mut self, wd: i32) -> bool {
        let there = self.forget(wd);
        if there {
            self.queue.push(wd, IGNORED, 0, "");
        }
        there
    }

    fn told(&mut self, wd: i32, event: u32, cookie: u32, name: &str) -> bool {
        let Some(mask) = self.by.get(&wd).map(|w| w.mask).filter(|m| m & event & EVENTS != 0) else { return false };
        let news = self.queue.push(wd, event, cookie, name);
        if mask & ONESHOT != 0 { self.end(wd) } else { news }
    }

    /// The watch on the folder of `path` hears the name.
    fn folder(&mut self, path: &str, event: u32, cookie: u32) -> bool {
        let (folder, name) = split(path);
        match self.at.get(folder).copied() {
            Some(wd) if !name.is_empty() => self.told(wd, event, cookie, name),
            _ => false,
        }
    }

    fn itself(&mut self, path: &str, event: u32) -> bool {
        self.at.get(path).copied().is_some_and(|wd| self.told(wd, event, 0, ""))
    }

    /// `event` happened to what is at `path`: its folder hears it, then its own watch. `true`: there is news.
    pub fn tell(&mut self, path: &str, event: u32) -> bool {
        self.folder(path, event, 0) | self.itself(path, event)
    }

    /// The same for what was removed while it is open: its last path, and the key its watch has since.
    pub fn tell_gone(&mut self, last: &str, key: &str, event: u32) -> bool {
        let folder = self.at.get(split(last).0).and_then(|wd| self.by.get(wd));
        let named = folder.is_some_and(|w| w.mask & EXCL_UNLINK == 0);
        let news = named && self.folder(last, event, 0);
        self.itself(key, event) | news
    }

    /// Only the folder hears it: `path` was made there.
    pub fn made(&mut self, path: &str, event: u32) -> bool {
        self.folder(path, event, 0)
    }

    /// Only its own watch hears it: another name was made for what is at `path`.
    pub fn linked(&mut self, path: &str) -> bool {
        self.itself(path, ATTRIB)
    }

    /// What was at `path` lost its name (`open`: somebody has it open; its watch goes on under a key, [`Self::moved`]).
    pub fn removed(&mut self, path: &str, dir: bool, open: bool) -> bool {
        let mut news = !dir && self.itself(path, ATTRIB);
        if !open {
            news |= self.over(path);
        }
        self.folder(path, DELETE | if dir { ISDIR } else { 0 }, 0) | news
    }

    /// What is watched at `path` (a key, too) is no more.
    pub fn over(&mut self, path: &str) -> bool {
        let Some(wd) = self.at.get(path).copied() else { return false };
        self.itself(path, DELETE_SELF);
        self.end(wd);
        true
    }

    /// `old` is called `new` now, in place of what stood there. The watches follow with [`Self::moved`].
    pub fn renamed(&mut self, old: &str, new: &str, dir: bool) -> bool {
        let folder = if dir { ISDIR } else { 0 };
        if [old, new].iter().any(|p| self.has(split(p).0)) {
            self.cookie = self.cookie.checked_add(1).unwrap_or(1);
        }
        let from = self.folder(old, MOVED_FROM | folder, self.cookie);
        let to = self.folder(new, MOVED_TO | folder, self.cookie);
        from | to | self.itself(new, ATTRIB | folder) | self.itself(old, MOVE_SELF)
    }

    /// The watches at `old` and below it are at `new` from now on; one on what `reaches` refuses is over. Asks for
    /// memory that must be there (a path per watch).
    pub fn moved(&mut self, old: &str, new: &str, reaches: impl Fn(&str) -> bool) -> bool {
        let mut news = false;
        for wd in self.at_and_below(old) {
            let Some(w) = self.by.get_mut(&wd) else { continue };
            let now: Arc<str> = Arc::from(alloc::format!("{new}{}", w.at.get(old.len()..).unwrap_or("")));
            self.at.remove(&w.at);
            w.at = now.clone();
            let seen = reaches(&now);
            self.at.insert(now, wd);
            news |= !seen && self.end(wd);
        }
        news
    }

    /// The file system at `path` went, with everything on it.
    pub fn unmounted(&mut self, path: &str) -> bool {
        let all = self.at_and_below(path);
        for wd in &all {
            self.queue.push(*wd, UNMOUNT, 0, "");
            self.end(*wd);
        }
        !all.is_empty()
    }

    fn at_and_below(&self, path: &str) -> Vec<i32> {
        let below = |k: &str| k.strip_prefix(path).is_some_and(|r| r.starts_with('/') || path == "/");
        let from = (Bound::Excluded(path), Bound::Unbounded);
        let rest = self.at.range::<str, _>(from).take_while(|(k, _)| k.starts_with(path)).filter(|(k, _)| below(k));
        self.at.get(path).into_iter().chain(rest.map(|(_, wd)| wd)).copied().collect()
    }

    /// Bytes that wait to be read.
    pub fn waiting(&self) -> usize {
        self.queue.bytes.len()
    }

    /// Bytes of the whole events that fit into `room`: 0 when nothing waits, `EINVAL` when the first does not fit.
    pub fn front(&self, room: usize) -> Result<usize, i64> {
        let mut n = 0;
        while let Some((_, len)) = self.queue.event(n).filter(|e| n + e.1 <= room) {
            n += len;
        }
        if n == 0 && self.waiting() != 0 { Err(-EINVAL) } else { Ok(n) }
    }

    /// Takes the first `n` bytes ([`Self::front`]) into `out`, which has room for them.
    pub fn take(&mut self, n: usize, out: &mut Vec<u8>) {
        let q = &mut self.queue;
        let mut at = 0;
        while let Some((mask, len)) = q.event(at).filter(|_| at < n) {
            q.lost &= mask != Q_OVERFLOW;
            q.events -= 1;
            at += len;
        }
        out.extend(q.bytes.drain(..n));
        if q.bytes.is_empty() {
            q.last = 0;
            // (a burst made it long: it gives the room back)
            q.bytes.shrink_to(KEEP);
        }
    }
}
