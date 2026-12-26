//! The process table as lists: `/proc`, the members of a group, who waits for a child. Such a list has an entry per
//! process – tens of thousands after a flood –, so its memory is asked for before the table is locked and may be
//! refused (`None`; the call then ends with `ENOMEM`): no list insists on memory (OFFEN-PLAN 7.7).

use super::{current, FdKind, Pipe, Proc, Procs, State, Wait, PROCS};
use crate::isolation::pid::PidNs;
use crate::signal::stop::WEXITED;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

/// A list with at most one entry per thread of the machine; `f` fills it while the table is locked.
fn gather<T>(mut f: impl FnMut(&[Box<Proc>], &mut Vec<T>)) -> Option<Vec<T>> {
    loop {
        let room = PROCS.lock().len() + 16;
        let mut out = crate::mem::try_with_capacity(room)?;
        let ps = PROCS.lock();
        if ps.len() <= out.capacity() {
            f(&ps, &mut out);
            return Some(out);
        }
    }
}

/// The last part of a program's path, as lists name the program (its first 63 bytes).
#[derive(Clone, Copy)]
pub struct Name([u8; 63], u8);

impl Name {
    fn of(path: &str) -> Name {
        let s = path.rsplit('/').next().unwrap_or("");
        let mut n = s.len().min(63);
        while !s.is_char_boundary(n) {
            n -= 1;
        }
        let mut b = [0u8; 63];
        b[..n].copy_from_slice(&s.as_bytes()[..n]);
        Name(b, n as u8)
    }
}

impl core::ops::Deref for Name {
    type Target = str;
    fn deref(&self) -> &str {
        core::str::from_utf8(&self.0[..self.1 as usize]).unwrap_or("")
    }
}

/// A process as its reader sees it.
#[derive(Clone, Copy)]
pub struct Info {
    /// Kernel-wide number of the group (`pid`, `ppid`, `pgid`, `sid` are the numbers the reader sees)
    pub global: u64,
    pub pid: u64,
    pub ppid: u64,
    pub pgid: u64,
    /// Its session
    pub sid: u64,
    pub name: Name,
    pub state: State,
    /// It stands still after a signal (`signal/stop.rs`)
    pub stopped: bool,
    pub pages: u64,
    /// Most own pages at once; bytes of address space now, and at most (`paging/peak.rs`)
    pub most: u64,
    pub size: (u64, u64),
    /// Resource group of the process
    pub res: u16,
    /// Processor time and wake-ups: the group's own, and its waited-for children's
    pub acct: (crate::acct::Acct, crate::acct::Acct),
    /// Threads alive
    pub threads: usize,
}

/// The pid namespace of the reading process; the kernel console (no current process) sees everything.
fn reader(ps: &[Box<Proc>]) -> Arc<PidNs> {
    let me = current();
    ps.iter().find(|p| p.pid == me).map(|p| p.link.ns().clone()).unwrap_or_else(PidNs::initial)
}

fn leads(p: &Proc) -> bool {
    p.pid == p.tgid
}

fn counts(t: &Proc) -> bool {
    !matches!(t.state, State::Dead | State::Exiting | State::Zombie(_))
}

/// `p`, a group's first thread, in the view of `ns`; `None`: not visible there. (The threads are not counted.)
fn seen(p: &Proc, ns: &PidNs) -> Option<Info> {
    let local = |n: u64| ns.local(n).unwrap_or(0);
    let space = p.g.space.as_ref();
    let pages = space.map_or(0, |s| s.resident.load(core::sync::atomic::Ordering::Relaxed));
    let (most, size) = space.map_or((0, (0, 0)), |s| (s.most_pages(), s.size()));
    let (ppid, pgid, sid) = (local(p.ppid), local(p.pgid), local(p.g.sid));
    Some(Info { global: p.pid, pid: ns.local(p.pid)?, ppid, pgid, sid, name: Name::of(&p.name), state: p.state, stopped: p.g.stop.stands(), pages, most, size, res: p.g.res, acct: p.g.acct, threads: 0 })
}

/// Every process the reader sees. `None`: no memory for the list.
pub fn all() -> Option<Vec<Info>> {
    gather(|ps, out| {
        let ns = reader(ps);
        out.extend(ps.iter().filter(|p| leads(p)).filter_map(|p| seen(p, &ns)));
        out.sort_unstable_by_key(|i| i.global);
        for t in ps.iter().filter(|t| counts(t)) {
            if let Ok(i) = out.binary_search_by_key(&t.tgid, |i| i.global) {
                out[i].threads += 1;
            }
        }
        out.iter_mut().for_each(|i| i.threads = i.threads.max(1));
    })
}

/// Which process is meant.
#[derive(Clone, Copy)]
pub enum Which {
    /// The reader's own.
    Own,
    /// The one with this number in the reader's pid namespace.
    Seen(u64),
}

/// One process, if the reader sees it.
pub fn one(which: Which) -> Option<Info> {
    let own = super::current_group();
    let ps = PROCS.lock();
    let ns = reader(&ps);
    let global = match which {
        Which::Own => own,
        Which::Seen(n) => ps.iter().find(|p| leads(p) && ns.local(p.pid) == Some(n))?.pid,
    };
    let mut info = seen(ps.iter().find(|p| leads(p) && p.pid == global)?, &ns)?;
    info.threads = ps.iter().filter(|t| t.tgid == global && counts(t)).count().max(1);
    Some(info)
}

/// The numbers of the processes the reader sees. `None`: no memory for the list.
pub fn pids() -> Option<Vec<u64>> {
    gather(|ps, out| {
        let ns = reader(ps);
        out.extend(ps.iter().filter(|p| leads(p)).filter_map(|p| ns.local(p.pid)));
    })
}

/// Of the threads the reader sees: how many run or could, and how many there are; and the number given last where it counts.
pub fn threads() -> (usize, usize, u64) {
    let ps = PROCS.lock();
    let ns = reader(&ps);
    let last = if ns.is_initial() { super::NEXT_PID.load(core::sync::atomic::Ordering::Relaxed) - 1 } else { ns.given() };
    let seen = || ps.iter().filter(|p| p.state != State::Dead && ns.local(p.pid).is_some());
    (seen().filter(|p| super::load::runs(p)).count(), seen().count(), last)
}

/// How many processes the reader sees.
pub fn count() -> usize {
    let ps = PROCS.lock();
    let ns = reader(&ps);
    ps.iter().filter(|p| leads(p) && ns.local(p.pid).is_some()).count()
}

/// What `f` finds at the first thread of the process with the kernel-wide number `global`.
fn at<R>(global: u64, f: impl FnOnce(&Proc) -> R) -> Option<R> {
    PROCS.lock().iter().find(|p| p.pid == global).map(|p| f(p))
}

/// The arguments of the process, each with the zero byte that ends it (`/proc/<pid>/cmdline`).
pub fn cmdline(global: u64) -> Option<Vec<u8>> {
    let bytes = |p: &Proc| p.g.prog.cmdline.iter().map(|a| a.len() + 1).sum::<usize>();
    loop {
        let mut out = crate::mem::try_with_capacity(at(global, bytes)?)?;
        // (an `execve` in between may have made them more)
        let whole = at(global, |p| {
            let fits = bytes(p) <= out.capacity();
            for a in p.g.prog.cmdline.iter().filter(|_| fits) {
                out.extend_from_slice(a.as_bytes());
                out.push(0);
            }
            fits
        })?;
        if whole {
            return Some(out);
        }
    }
}

/// `/proc/<pid>/auxv` (some hundred bytes).
pub fn auxv(global: u64) -> Option<Vec<u8>> {
    at(global, |p| p.g.prog.auxv.clone())
}

/// The host path of the program the process runs.
pub fn exe(global: u64) -> Option<String> {
    at(global, |p| p.g.prog.exe_host.clone())
}

/// Process ids of the thread groups that belong to resource group `g` (not its descendants), as the
/// reader's pid namespace numbers them. `None`: no memory for the list.
pub fn members(g: u16) -> Option<Vec<u64>> {
    gather(|ps, out| {
        let ns = reader(ps);
        out.extend(ps.iter().filter(|p| leads(p) && p.g.res == g && p.state != State::Dead).filter_map(|p| ns.local(p.pid)));
    })
}

type Connections = (Vec<Arc<crate::socket::Handle>>, Vec<Arc<Pipe>>);

/// The network sockets and the reading ends of the connected Unix sockets that processes in resource group `g`
/// or below hold (for `groups::freeze`, which asks them outside the lock). `None`: no memory for the lists.
pub fn connections_in(g: u16) -> Option<Connections> {
    fn add<T>(to: &mut Vec<Arc<T>>, x: &Arc<T>) -> Option<()> {
        crate::mem::try_reserve(to, 1).then(|| to.push(x.clone()))
    }
    let (mut socks, mut pipes) = (Vec::new(), Vec::new());
    let ps = PROCS.lock();
    for p in ps.iter().filter(|p| leads(p) && crate::groups::within(p.g.res, g)) {
        for fd in p.g.fds.iter().flatten() {
            match &fd.kind {
                FdKind::Sock(s) => add(&mut socks, s)?,
                FdKind::UnixConn(rx, _) => add(&mut pipes, rx)?,
                _ => {}
            }
        }
    }
    Some((socks, pipes))
}

/// What the process `p` has to tell its parent: that it ended, stopped or goes on (`signal::stop::WEXITED` …).
fn news(p: &Proc) -> u8 {
    match p.state {
        State::Zombie(_) | State::Dead => if p.ended().is_some() { WEXITED } else { 0 },
        _ => p.g.stop.news(),
    }
}

/// The processes by parent – (parent, process, its group, what it has to tell), sorted –, made for one wake pass if a
/// thread waits for a child: that pass runs on every core under the table's lock, and with many parents that wait each
/// of them would look through the whole table.
pub(super) struct Kids(Option<Vec<(u64, u64, u64, u8)>>);

impl Kids {
    pub(super) fn of(ps: &[Box<Proc>]) -> Kids {
        if !ps.iter().any(|p| matches!(p.state, State::Blocked(Wait::Child(..)))) {
            return Kids(None);
        }
        let list = crate::heap::kernel(|| crate::mem::try_with_capacity(ps.len()));
        Kids(list.map(|mut v| {
            v.extend(ps.iter().filter(|p| leads(p) && p.ppid != 0).map(|p| (p.ppid, p.pid, p.pgid, news(p))));
            v.sort_unstable();
            v
        }))
    }

    /// Whether the wait of a thread of process `me` for `whom` (as `Wait::Child` names it) is over: one of them has
    /// something to tell that `what` asks for, or there is none.
    pub(super) fn over(&self, ps: &[Box<Proc>], me: u64, whom: i64, what: u8) -> bool {
        let mut none = true;
        let mut tells = |child: u64, group: u64, news: u8| {
            let number = if whom > 0 { child } else { group };
            let meant = whom == 0 || number == whom.unsigned_abs();
            none &= !meant;
            meant && news & what != 0
        };
        let found = match &self.0 {
            Some(v) => v[v.partition_point(|x| x.0 < me)..].iter().take_while(|x| x.0 == me).any(|x| tells(x.1, x.2, x.3)),
            // (no memory for the list: the table itself)
            None => ps.iter().filter(|p| leads(p) && p.ppid == me).any(|p| tells(p.pid, p.pgid, news(p))),
        };
        found || none
    }
}

/// Takes the ended processes nobody will ask for out of the table: threads that ended, and processes whose
/// parent is gone.
pub(super) fn reap_orphans() {
    reap(&mut PROCS.lock());
    super::trim_table();
}

fn reap(ps: &mut Procs) {
    ps.retain(|p| p.on_cpu || p.state != State::Dead);
    let left = |p: &Proc| !p.on_cpu && matches!(p.state, State::Zombie(_));
    if !ps.iter().any(|p| left(p)) {
        return;
    }
    if let Some(mut pids) = crate::heap::kernel(|| crate::mem::try_with_capacity::<u64>(ps.len())) {
        pids.extend(ps.iter().map(|p| p.pid));
        pids.sort_unstable();
        ps.retain(|p| !left(p) || p.ppid != 0 && pids.binary_search(&p.ppid).is_ok());
        return;
    }
    // no memory for the numbers: a few at a time, each found by a look through the table (their kernel
    // stacks are what the machine is short of)
    for _ in 0..64 {
        let Some(i) = ps.iter().position(|p| left(p) && !ps.iter().any(|q| q.pid == p.ppid)) else { return };
        ps.remove(i);
    }
}
