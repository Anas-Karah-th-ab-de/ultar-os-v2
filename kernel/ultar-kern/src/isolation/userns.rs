//! User namespaces (OFFEN-PLAN 3.18, P1.2; `docs/archiv/integration/kernel-isolation.md`, "User
//! namespaces"): the names a process and its children give to ids, not a privilege path.
//!
//! * **One id space.** Everything in the kernel – credentials, owners of files, peers of sockets –
//!   is an id of the initial namespace. A namespace is a translation at the door
//!   ([`super::idmaps`]): what a program names is looked up in its map, what it is shown goes the
//!   other way. An id its namespace has no name for is shown as [`NOBODY`] and cannot be named
//!   (`EINVAL`). So id 0 inside is an ordinary id outside, everywhere and by construction.
//! * `unshare(CLONE_NEWUSER)`, `clone(CLONE_NEWUSER)`: only with the right `SET_ID`, only
//!   single-threaded, and at the first level only where the id window allows a root inside (no
//!   window, or one with `root_in_cell`). **Nested** up to [`MAX_LEVEL`] deep, once the outer
//!   namespace has both maps: the maps of the inner one name ids of the outer one.
//! * `/proc/<pid>/uid_map` and `gid_map`: written once, at most [`MAX_LINES`] lines `inside outside
//!   count`, by a process of the namespace itself or by the process that made it from outside.
//!   Every outside id must lie in what the writer may reach already: its own ids, or its id window.
//!   From then on the window of every process in the namespace is no wider than the map.
//! * `/proc/<pid>/setgroups`: `deny` is kept (`setgroups` is `EPERM` from then on), `allow` after
//!   `deny` is refused.
//! * `setns` on `/proc/<pid>/ns/user`: into a namespace below the caller's own, by who made it.
//! * no capabilities inside: kernel rights stay per process and only shrink.
//!
//! Until a map is written the ids are shown as the outer namespace shows them (Linux: `nobody`).
//! The parsing and the rules are pure and tested on the host (`tools/fuzz/kern`).

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// Lines a map may have (Linux allows 340; a container needs two or three).
pub const MAX_LINES: usize = 5;
/// Namespaces within each other (as Linux).
pub const MAX_LEVEL: u32 = 32;
/// The id of one who has no name in a namespace (Linux: the overflow id).
pub const NOBODY: u32 = 65534;
const EINVAL: i64 = 22;
const EPERM: i64 = 1;

/// One line of a map: `inside outside count`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub inside: u32,
    pub outside: u32,
    pub count: u32,
}

/// The two kinds of ids; each has its own map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    User,
    Group,
}

/// What was written to a namespace; the outside ids are those of the initial namespace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Maps {
    uid: Option<Vec<Line>>,
    gid: Option<Vec<Line>>,
    setgroups_deny: bool,
}

impl Maps {
    fn of(&self, kind: Kind) -> Option<&[Line]> {
        match kind {
            Kind::User => self.uid.as_deref(),
            Kind::Group => self.gid.as_deref(),
        }
    }
}

/// A user namespace, shared by the processes in it (`None` in `Isolation::userns`: the initial
/// one).
#[derive(Debug)]
pub struct UserNs {
    maps: Mutex<Maps>,
    parent: Option<Arc<UserNs>>,
    level: u32,
    /// Effective user id (of the initial namespace) of who made it.
    pub owner: u32,
    /// Its number (`/proc/<pid>/ns/user`).
    pub id: u64,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

impl UserNs {
    /// A new namespace inside `parent`, made by user `owner`. `EPERM`: the outer one has no maps
    /// yet, `ENOSPC` (28): too deep.
    pub fn child(parent: Option<&Arc<UserNs>>, owner: u32) -> Result<Arc<UserNs>, i64> {
        let level = parent.map_or(0, |p| p.level) + 1;
        if parent.is_some_and(|p| !p.ready()) {
            return Err(-EPERM);
        }
        if level > MAX_LEVEL {
            return Err(-28);
        }
        Ok(Arc::new(UserNs { maps: Mutex::new(Maps::default()), parent: parent.cloned(), level, owner, id: NEXT_ID.fetch_add(1, Ordering::Relaxed) }))
    }

    /// Whether both maps are written.
    fn ready(&self) -> bool {
        let m = self.maps.lock();
        m.uid.is_some() && m.gid.is_some()
    }

    /// The namespace around this one.
    pub fn parent(&self) -> Option<&Arc<UserNs>> {
        self.parent.as_ref()
    }

    /// Who made the outermost namespace around this one.
    pub fn outermost_owner(&self) -> u32 {
        let mut n = self;
        while let Some(p) = &n.parent {
            n = p;
        }
        n.owner
    }

    /// Whether it lies (at any depth) inside `outer`; every one lies inside the initial one.
    pub fn below(&self, outer: Option<&Arc<UserNs>>) -> bool {
        let Some(outer) = outer else { return true };
        let mut n = self.parent.as_ref();
        while let Some(p) = n {
            if Arc::ptr_eq(p, outer) {
                return true;
            }
            n = p.parent.as_ref();
        }
        false
    }

    /// The name of id `id` here ([`NOBODY`]: it has none).
    pub fn shown(&self, kind: Kind, id: u32) -> u32 {
        match (self.maps.lock().of(kind), &self.parent) {
            (Some(m), _) => up(m, id).unwrap_or(NOBODY),
            (None, Some(p)) => p.shown(kind, id),
            (None, None) => id,
        }
    }

    /// The id a program here names `name`; `None`: there is none.
    pub fn named(&self, kind: Kind, name: u32) -> Option<u32> {
        match (self.maps.lock().of(kind), &self.parent) {
            (Some(m), _) => down(m, name, 1),
            (None, Some(p)) => p.named(kind, name),
            (None, None) => Some(name),
        }
    }

    /// The lowest and the highest outside id of the maps written so far.
    pub fn range(&self) -> Option<(u32, u32)> {
        let m = self.maps.lock();
        let lines = || [Kind::User, Kind::Group].into_iter().filter_map(|k| m.of(k)).flatten();
        let lo = lines().map(|l| l.outside).min()?;
        Some((lo, lines().map(|l| l.outside + (l.count - 1)).max()?))
    }

    /// Whether `setgroups` is refused here.
    pub fn setgroups_denied(&self) -> bool {
        self.maps.lock().setgroups_deny
    }

    /// A write to `setgroups`.
    pub fn write_setgroups(&self, text: &str) -> Result<(), i64> {
        let mut m = self.maps.lock();
        match text.trim() {
            "deny" => m.setgroups_deny = true,
            "allow" if !m.setgroups_deny => {}
            _ => return Err(-EPERM),
        }
        Ok(())
    }

    /// The text `text` becomes the map of `kind`: once. The outside ids, read as names of the outer
    /// namespace, must be among the writer's `own` or in its `window`. Returns the lowest and the
    /// highest one.
    pub fn write(&self, kind: Kind, text: &str, own: &[u32], window: Option<(u32, u32)>) -> Result<(u32, u32), i64> {
        if self.maps.lock().of(kind).is_some() {
            return Err(-EPERM);
        }
        let lines = parse(text)?;
        let map = match &self.parent {
            Some(p) => translate(&lines, p.maps.lock().of(kind).unwrap_or_default())?,
            None => lines,
        };
        let range = check(&map, own, window)?;
        let mut m = self.maps.lock();
        let slot = match kind {
            Kind::User => &mut m.uid,
            Kind::Group => &mut m.gid,
        };
        if slot.is_some() {
            return Err(-EPERM); // another process of the namespace was faster
        }
        *slot = Some(map);
        Ok(range)
    }

    /// The text of the map of `kind` for a reader in namespace `reader`: outside ids as the
    /// namespace around this one names them, for a reader further out as its own does (as Linux).
    /// The identity map until it is written.
    pub fn text(self: &Arc<UserNs>, kind: Kind, reader: Option<&Arc<UserNs>>) -> String {
        let map = self.maps.lock().of(kind).map(Vec::from);
        let inside = reader.is_some_and(|r| Arc::ptr_eq(r, self) || r.below(Some(self)));
        let names = if inside { self.parent.as_ref() } else { reader };
        // (Linux writes an outside id without a name as -1)
        let name = |id: u32| match names.and_then(|n| Some((n, n.maps.lock().of(kind).map(Vec::from)?))) {
            Some((_, m)) => up(&m, id).unwrap_or(u32::MAX),
            None => id,
        };
        map.map_or_else(identity, |m| m.iter().map(|l| line(l.inside, name(l.outside), l.count)).collect())
    }
}

fn line(inside: u32, outside: u32, count: u32) -> String {
    alloc::format!("{inside:>10} {outside:>10} {count:>10}\n")
}

/// The map of the initial namespace.
pub fn identity() -> String {
    line(0, 0, u32::MAX)
}

/// The outside id of `count` inside ids from `inside` on, when one line holds them all.
fn down(map: &[Line], inside: u32, count: u32) -> Option<u32> {
    let last = inside.checked_add(count - 1)?;
    let l = map.iter().find(|l| l.inside <= inside && last <= l.inside + (l.count - 1))?;
    Some(l.outside + (inside - l.inside))
}

/// The inside id of an outside one.
fn up(map: &[Line], outside: u32) -> Option<u32> {
    let l = map.iter().find(|l| l.outside <= outside && outside <= l.outside + (l.count - 1))?;
    Some(l.inside + (outside - l.outside))
}

/// `lines` with their outside ids read through the map of the namespace around: `EPERM` for a range
/// that does not lie in one of its lines.
fn translate(lines: &[Line], outer: &[Line]) -> Result<Vec<Line>, i64> {
    lines.iter().map(|l| Ok(Line { outside: down(outer, l.outside, l.count).ok_or(-EPERM)?, ..*l })).collect()
}

/// Parses the text written to a map file.
fn parse(text: &str) -> Result<Vec<Line>, i64> {
    let mut out = Vec::new();
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut w = l.split_ascii_whitespace().map(|x| x.parse::<u32>());
        let (Some(Ok(inside)), Some(Ok(outside)), Some(Ok(count)), None) = (w.next(), w.next(), w.next(), w.next()) else { return Err(-EINVAL) };
        // (the last id is "leave unchanged" in the calls and names nobody)
        let fits = |first: u32| first.checked_add(count.wrapping_sub(1)).is_some_and(|last| last != u32::MAX);
        if count == 0 || !fits(inside) || !fits(outside) || out.len() == MAX_LINES {
            return Err(-EINVAL);
        }
        out.push(Line { inside, outside, count });
    }
    if out.is_empty() {
        return Err(-EINVAL);
    }
    // inside ranges must not overlap (outside ones neither)
    for (i, a) in out.iter().enumerate() {
        for b in &out[i + 1..] {
            let over = |x: u32, n: u32, y: u32, m: u32| x <= y + (m - 1) && y <= x + (n - 1);
            if over(a.inside, a.count, b.inside, b.count) || over(a.outside, a.count, b.outside, b.count) {
                return Err(-EINVAL);
            }
        }
    }
    Ok(out)
}

/// The lowest and the highest outside id of `map`, if every line keeps to the rule: its outside ids
/// are the writer's own (`own`, one id a line) or lie as a whole in its window (`window`, `None`:
/// none).
fn check(map: &[Line], own: &[u32], window: Option<(u32, u32)>) -> Result<(u32, u32), i64> {
    let (mut lo, mut hi) = (u32::MAX, 0u32);
    for l in map {
        let last = l.outside + (l.count - 1);
        let whole = window.is_some_and(|(a, b)| a <= l.outside && last <= b);
        if !(whole || l.count == 1 && own.contains(&l.outside)) {
            return Err(-EPERM);
        }
        lo = lo.min(l.outside);
        hi = hi.max(last);
    }
    Ok((lo, hi))
}

/// Which file of `/proc/<pid>/` a path names: `uid_map`, `gid_map`, `setgroups`, with the pid part.
pub fn map_file(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/proc/")?;
    let (pid, file) = rest.split_once('/')?;
    matches!(file, "uid_map" | "gid_map" | "setgroups").then_some((pid, file))
}
