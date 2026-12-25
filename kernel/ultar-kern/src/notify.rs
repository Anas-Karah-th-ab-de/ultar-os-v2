//! `inotify`: a program hears what happens to the files and folders it watches (`inotify_init1`, `inotify_add_watch`,
//! `inotify_rm_watch`, then `read`, `poll` or `epoll`), as on Linux. File managers, editors and the toolkits of other
//! systems count on it: GLib, Qt, Wine's server, Android's `FileObserver`. Until 25.12.2026 the kernel did not know the
//! calls, and those programs kept showing what a folder held when they had opened it.
//!
//! What is watched and in which words it is told: `notify/watch.rs`. Here: who may watch, who hears what, and what the
//! rest of the kernel calls when something happened ([`made`], [`written`], [`removed`], [`moving`] …).
//!
//! * A watch needs the permission to read what it lies on: it names nothing that a listing would not. An instance
//!   belongs to the view it was made in; from another one nothing can be added to it (`EXDEV`, as with a folder's
//!   descriptor).
//! * What is moved to where that view does not reach is watched no longer (`IN_IGNORED`). On Linux the watch goes on,
//!   and a container hears of files it cannot see.
//! * Opening, reading and closing without a write is told only in the view it happens in, and to the host. The
//!   folders of the Linux component are the same ones for all its programs: none learns what the others read.
//! * The kernel's own trees (`/proc`, `/sys`, `/dev`), the same ones for all, tell nothing.
//!
//! Everything an instance holds – paths, events that wait – counts for the group that made it, not for whoever changes
//! the files. Who does not read gets `IN_Q_OVERFLOW` in place of the next events.
//!
//! Unlike Linux: a file with several names (`link`) is watched under the one the watch was set on, and to run a program
//! is not told as `IN_OPEN`.
//!
//! Locks: [`ALL`], then the watches of an instance. Both may be asked for under the lock of the processes, the mounts,
//! the open files; nothing here asks for one of those meanwhile.

use crate::isolation::path::{link_at, Loc, View};
use crate::kernspeed::Src;
use crate::ofile::Node;
use crate::perm::{exempt, S_IFDIR, S_IFMT};
use crate::proc::{Fd, FdKind};
use crate::syscall::{locate, ustr, with};
use crate::waitkey::Key;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;
use watch::{Watches, ACCESS, ATTRIB, CLOSE_NOWRITE, CLOSE_WRITE, CREATE, IGNORED, ISDIR, OPEN};
pub use watch::{MODIFY, MOST_EVENTS};

mod watch;

const ENOENT: i64 = 2;
const EBADF: i64 = 9;
const ENOMEM: i64 = 12;
const EFAULT: i64 = 14;
const EXDEV: i64 = 18;
const ENOTDIR: i64 = 20;
const EINVAL: i64 = 22;
const EMFILE: i64 = 24;
const ENOSPC: i64 = 28;
const NONBLOCK: u64 = 0x800;
const CLOEXEC: u64 = 0x80000;

/// Upper bounds for what one process made, what one user made (root: only the other two), and for all.
pub struct Most {
    process: usize,
    pub user: usize,
    all: usize,
}
pub const INSTANCES: Most = Most { process: 64, user: 128, all: 4096 };
pub const WATCHES: Most = Most { process: 32768, user: 65536, all: 1 << 20 };

/// One instance, whatever number of descriptors it has.
struct Instance {
    watches: Mutex<Watches>,
    /// [`Watches::wanted`] and [`Watches::count`], for a look without the lock.
    wanted: AtomicU32,
    count: AtomicUsize,
    /// Group, user and process that made it.
    group: u16,
    user: u32,
    process: u64,
    view: View,
}

static ALL: Mutex<Vec<Arc<Instance>>> = Mutex::new(Vec::new());
/// What all of them ask for, and maybe more; [`IGNORED`] while anything is watched. Changed under [`ALL`]. As long as
/// nobody asks, whoever changes a file looks here and nowhere else.
static WANTED: AtomicU32 = AtomicU32::new(0);

/// Adds up [`WANTED`] anew.
fn count_wishes(all: &[Arc<Instance>]) {
    let wanted = all.iter().fold(0, |w, i| w | i.wanted.load(Ordering::Relaxed));
    WANTED.store(wanted, Ordering::Release);
}

fn asked(events: u32) -> bool {
    WANTED.load(Ordering::Acquire) & events != 0
}

impl Instance {
    /// Changes what it holds, on the account of who made it. `f` says whether there is something new to read.
    fn change(&self, f: impl FnOnce(&mut Watches) -> bool) {
        let mut w = self.watches.lock();
        let news = crate::heap::scope(self.group, || f(&mut w));
        self.wanted.store(w.wanted(), Ordering::Relaxed);
        self.count.store(w.count(), Ordering::Relaxed);
        if news {
            Key::at(self).changed(Src::Notify);
        }
    }

    /// Whether it hears of what somebody in the mount namespace `ns` read (`None`: of a change).
    fn hears(&self, ns: Option<u64>) -> bool {
        ns.is_none_or(|ns| !self.view.confined() || self.view.ns() == ns)
    }

    fn reaches(&self, host: &str) -> bool {
        !self.view.confined() || self.view.view_of(host).is_some()
    }
}

/// What the descriptors of an instance share: it goes with the last of them.
pub struct Inotify(Arc<Instance>);

impl Drop for Inotify {
    fn drop(&mut self) {
        let mut all = ALL.lock();
        let gone = all.iter().position(|i| Arc::ptr_eq(i, &self.0)).map(|i| all.swap_remove(i));
        count_wishes(&all);
        drop(all);
        drop(gone);
    }
}

impl Inotify {
    /// What a thread that waits for an event watches.
    pub fn key(&self) -> Key {
        Key::at(&*self.0)
    }

    /// Bytes that wait to be read.
    pub fn waiting(&self) -> usize {
        self.0.watches.lock().waiting()
    }

    /// The events that fit into `n` bytes; `Ok(None)`: none waits. `ready` says whether the caller's memory can take
    /// that many bytes – what was taken here and could not be handed over would be lost.
    pub fn read(&self, n: usize, ready: impl Fn(usize) -> bool) -> Result<Option<Vec<u8>>, i64> {
        let mut w = self.0.watches.lock();
        let n = w.front(n)?;
        if n == 0 {
            return Ok(None);
        }
        if !ready(n) {
            return Err(-EFAULT);
        }
        let mut out = crate::mem::try_with_capacity(n).ok_or(-ENOMEM)?;
        w.take(n, &mut out);
        Ok(Some(out))
    }
}

/// Whether one more is too many for whoever made `me`, or for all; `has`: how many an instance has.
fn full(all: &[Arc<Instance>], me: &Instance, most: &Most, has: fn(&Instance) -> usize) -> bool {
    let sum = |whose: &dyn Fn(&Instance) -> bool| all.iter().filter(|i| whose(i)).map(|i| has(i)).sum::<usize>();
    let own = sum(&|i| i.process == me.process) >= most.process;
    own || me.user != 0 && sum(&|i| i.user == me.user) >= most.user || sum(&|_| true) >= most.all
}

/// `inotify_init1`.
pub fn init(flags: u64) -> i64 {
    if flags & !(NONBLOCK | CLOEXEC) != 0 {
        return -EINVAL;
    }
    let Ok(watches) = crate::heap::fallible(|| Watches::new().ok_or(-ENOMEM)) else { return -ENOMEM };
    let group = crate::heap::context();
    let made = with(|p| (p.g.iso.cred.euid(), p.tgid, View::of(&p.g.iso)));
    let Some((user, process, view)) = made else { return -EBADF };
    let (wanted, count) = (AtomicU32::new(0), AtomicUsize::new(0));
    let new = Arc::new(Instance { watches: Mutex::new(watches), wanted, count, group, user, process, view });
    let mut all = ALL.lock();
    if full(&all, &new, &INSTANCES, |_| 1) {
        return -EMFILE;
    }
    if !crate::heap::kernel(|| crate::mem::try_reserve(&mut all, 1)) {
        return -ENOMEM;
    }
    all.push(new.clone());
    drop(all);
    let kind = FdKind::Inotify(Arc::new(Inotify(new)));
    let fd = Fd { kind, cloexec: flags & CLOEXEC != 0, flags: (flags & NONBLOCK) as u32 };
    with(|p| p.add_fd(fd, 0)).unwrap_or(-EBADF)
}

fn instance(fd: u64) -> Result<Arc<Instance>, i64> {
    with(|p| match p.fd(fd).map(|d| &d.kind) {
        Some(FdKind::Inotify(i)) => Ok(i.0.clone()),
        Some(_) => Err(-EINVAL),
        None => Err(-EBADF),
    })
    .unwrap_or(Err(-EBADF))
}

/// `inotify_add_watch`: the number of the watch.
pub fn add_watch(fd: u64, path: u64, mask: u64) -> i64 {
    set(fd, path, mask as u32).map_or_else(|e| e, i64::from)
}

fn set(fd: u64, path: u64, mask: u32) -> Result<i32, i64> {
    if mask & watch::KNOWN == 0 {
        return Err(-EINVAL);
    }
    let i = instance(fd)?;
    if mask & watch::MASK_ADD != 0 && mask & watch::MASK_CREATE != 0 {
        return Err(-EINVAL);
    }
    let path = ustr(path).ok_or(-EFAULT)?;
    if path.is_empty() {
        return Err(-ENOENT);
    }
    let follow = mask & watch::DONT_FOLLOW == 0;
    let mut loc = locate(-100, &path, follow)?;
    if follow {
        loc = crate::perm::behind_link(loc)?;
    }
    if loc.tag != i.view.tag() {
        return Err(-EXDEV);
    }
    let there = crate::perm::of(&loc.host).ok_or(-ENOENT)?;
    if mask & watch::ONLYDIR != 0 && there.mode & S_IFMT != S_IFDIR {
        return Err(-ENOTDIR);
    }
    crate::perm::check(&loc.host, crate::perm::R)?;
    let wd = put(&i, &loc.host, mask)?;
    // renamed or removed while the watch was being set: whoever did that found none here
    if crate::perm::of(&loc.host).is_none() {
        i.change(|w| {
            w.forget(wd);
            false
        });
        return Err(-ENOENT);
    }
    Ok(wd)
}

fn put(i: &Instance, host: &str, mask: u32) -> Result<i32, i64> {
    /// About what a watch needs besides its path.
    const MORE: usize = 256;
    let all = ALL.lock();
    if !i.watches.lock().has(host) {
        if full(&all, i, &WATCHES, |i| i.count.load(Ordering::Relaxed)) {
            return Err(-ENOSPC);
        }
        // (the tables cannot be refused memory: asked for here, and given back at once)
        crate::mem::try_with_capacity::<u8>(host.len() + MORE).ok_or(-ENOMEM)?;
    }
    let mut set = Err(-ENOMEM);
    i.change(|w| {
        set = w.add(host, mask);
        false
    });
    count_wishes(&all);
    set
}

/// `inotify_rm_watch`.
pub fn rm_watch(fd: u64, wd: u64) -> i64 {
    let i = match instance(fd) {
        Ok(i) => i,
        Err(e) => return e,
    };
    let mut there = false;
    let all = ALL.lock();
    i.change(|w| {
        there = losing(|| w.end(wd as i32));
        there
    });
    count_wishes(&all);
    if there { 0 } else { -EINVAL }
}

/// Runs `f`, which asks for memory only for events: a refused one is lost, and the program reads that some were.
fn losing(f: impl FnOnce() -> bool) -> bool {
    crate::heap::fallible(|| Ok::<bool, ()>(f())).unwrap_or(false)
}

/// `f` on the watches of every instance that asks for one of `events` and [`hears`](Instance::hears) of it.
fn each(events: u32, ns: Option<u64>, f: impl Fn(&Instance, &mut Watches) -> bool) {
    let all = ALL.lock();
    for i in all.iter().filter(|i| i.wanted.load(Ordering::Relaxed) & events != 0 && i.hears(ns)) {
        i.change(|w| f(i, w));
    }
    count_wishes(&all);
}

fn dir_bit(dir: bool) -> u32 {
    if dir { ISDIR } else { 0 }
}

fn is_dir(host: &str) -> bool {
    crate::perm::of(host).is_some_and(|a| a.mode & S_IFMT == S_IFDIR)
}

/// The content of the file at `host` ([`MODIFY`]) or something else about it changed.
pub fn changed(host: &str, event: u32) {
    if asked(event) && !exempt(host) {
        let event = event | dir_bit(is_dir(host));
        each(event, None, |_, w| losing(|| w.tell(host, event)));
    }
}

/// Mode, owner or times of what is at `host` changed.
pub fn attributes(host: &str) {
    changed(host, ATTRIB);
}

/// Only its last reading time was set.
pub fn read_time(host: &str) {
    changed(host, ACCESS);
}

/// Something new has the name `host`.
pub fn made(host: &str, dir: bool) {
    if asked(CREATE) && !exempt(host) {
        each(CREATE, None, |_, w| losing(|| w.made(host, CREATE | dir_bit(dir))));
    }
}

/// `new` is another name of the file at `old`.
pub fn linked(old: &str, new: &str) {
    if asked(ATTRIB) {
        each(ATTRIB, None, |_, w| losing(|| w.linked(old)));
    }
    made(new, false);
}

/// Before what is at `host` is removed or replaced: if somebody watches it, that is held.
pub fn holds(host: &str, dir: bool) -> Option<Arc<Node>> {
    let watched = asked(IGNORED) && ALL.lock().iter().any(|i| i.watches.lock().has(host));
    if watched { crate::ofile::held(host, dir) } else { None }
}

/// What lost its name and was held ([`holds`]): the key under which its watch goes on until the last one that has it
/// open closes it, as on Linux. `None`: nobody has, and nobody can open it any more.
fn goes_on(held: &Option<Arc<Node>>) -> Option<String> {
    held.as_ref().filter(|n| Arc::strong_count(n) > 1).map(|n| key_of(n))
}

/// What was at `host` is removed; `held`: [`holds`] before that.
pub fn removed(host: &str, dir: bool, held: Option<Arc<Node>>) {
    if asked(IGNORED) {
        let key = goes_on(&held);
        each(IGNORED, None, |_, w| {
            let news = losing(|| w.removed(host, dir, key.is_some()));
            news | key.as_deref().is_some_and(|k| w.moved(host, k, |_| true))
        });
    }
    // (closed meanwhile by the last of the others: [`node_gone`] tells the rest)
    drop(held);
}

/// A rename that is about to happen.
pub struct Moving {
    old: String,
    new: String,
    dir: bool,
    replaced: Option<Arc<Node>>,
}

/// Before what is at `old` gets the name `new`; [`Moving::done`] after it. `None`: nobody watches anything, or both are
/// names of one file already, and nothing will happen.
pub fn moving(old: &Loc, new: &Loc) -> Option<Moving> {
    if !asked(IGNORED) {
        return None;
    }
    let number = |l: &Loc| link_at(l).is_none().then(|| crate::fs::disk_ino_links(&l.host)).flatten().map(|n| n.0);
    if old.host == new.host || number(old).is_some_and(|n| number(new) == Some(n)) {
        return None;
    }
    let dir = is_dir(&old.host);
    Some(Moving { old: old.host.clone(), new: new.host.clone(), dir, replaced: holds(&new.host, dir) })
}

impl Moving {
    /// It happened.
    pub fn done(self) {
        let key = goes_on(&self.replaced);
        each(IGNORED, None, |i, w| {
            let news = losing(|| w.renamed(&self.old, &self.new, self.dir));
            let before = match &key {
                Some(k) => w.moved(&self.new, k, |_| true),
                None => losing(|| w.over(&self.new)),
            };
            news | before | w.moved(&self.old, &self.new, |at| i.reaches(at))
        });
    }
}

/// The file system at `at` is gone: a drive was taken out, or nobody has a tmpfs any more.
pub fn unmounted(at: &str) {
    if asked(IGNORED) {
        each(IGNORED, None, |_, w| w.unmounted(at));
    }
}

/// What stands in place of a path for a file that has lost its name.
fn key_of(node: &Node) -> String {
    alloc::format!("\0{:x}", core::ptr::from_ref(node) as usize)
}

/// `event` happened to an open file, whether it still has a name or not. `ns`: [`Instance::hears`].
fn by_node(node: &Node, event: u32, ns: Option<u64>) {
    let (name, last) = (node.path(), node.last());
    if exempt(&last) {
        return;
    }
    match name {
        Some(host) => each(event, ns, |_, w| losing(|| w.tell(&host, event))),
        None => {
            let key = key_of(node);
            each(event, ns, |_, w| losing(|| w.tell_gone(&last, &key, event)));
        }
    }
}

/// Something was written into `node`, or its length was set.
pub fn written(node: &Node) {
    if asked(MODIFY) {
        by_node(node, MODIFY, None);
    }
}

/// Nobody has `node` open or mapped any more.
pub fn node_gone(node: &Node) {
    if asked(IGNORED) && node.path().is_none() {
        let key = key_of(node);
        each(IGNORED, None, |_, w| losing(|| w.over(&key)));
    }
}

/// A system call is done: was a file opened or read, that is told.
pub fn finished(nr: u64, a: &[u64; 6], result: i64) {
    let (fd, event) = match nr {
        _ if !asked(OPEN | ACCESS) || result < 0 => return,
        2 | 85 | 257 => (result as u64, OPEN),
        // read, pread64, readv, splice; getdents64 says so at the end of the list, too
        0 | 17 | 19 | 275 if result > 0 => (a[0], ACCESS),
        217 => (a[0], ACCESS),
        40 if result > 0 => (a[1], ACCESS),
        _ => return,
    };
    let found = with(|p| {
        let ns = p.g.iso.mnt.id();
        let (node, dir) = match &p.fd(fd)?.kind {
            FdKind::File { of, .. } => (of.node().clone(), false),
            FdKind::Dir(d) => (d.node.clone(), true),
            FdKind::Mem(_, d) => (d.file.clone()?, false),
            _ => return None,
        };
        Some((node, dir, ns))
    });
    if let Some((node, dir, ns)) = found.flatten().filter(|_| asked(event)) {
        by_node(&node, event | dir_bit(dir), Some(ns));
    }
}

/// Who got the first descriptor of an open file, and whether it writes: its last close is told with that. 0: nobody yet
/// (the kernel opens files for itself, too).
#[derive(Default)]
pub struct Opener(AtomicU64);

/// `fd` goes to a process in the mount namespace `ns`.
pub fn given(fd: &Fd, ns: u64) {
    let (opener, writes) = match &fd.kind {
        FdKind::File { of, write, .. } => (&of.opener, *write),
        FdKind::Mem(_, d) => (&d.opener, false),
        FdKind::Dir(d) => (&d.opener, false),
        _ => return,
    };
    let _ = opener.0.compare_exchange(0, (ns + 1) << 1 | u64::from(writes), Ordering::Relaxed, Ordering::Relaxed);
}

/// The last descriptor of an open file or folder is gone, what was written is stored.
pub fn closed(node: &Node, opener: &Opener, dir: bool) {
    match opener.0.load(Ordering::Relaxed) {
        0 => {}
        by if by & 1 != 0 && asked(CLOSE_WRITE) => by_node(node, CLOSE_WRITE, None),
        by if by & 1 == 0 && asked(CLOSE_NOWRITE) => by_node(node, CLOSE_NOWRITE | dir_bit(dir), Some((by >> 1) - 1)),
        _ => {}
    }
}
