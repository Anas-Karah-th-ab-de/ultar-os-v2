//! Stopping a process and letting it go on (job control, N-168): `SIGSTOP`, and `SIGTSTP`, `SIGTTIN` and `SIGTTOU` where the
//! program neither handles nor ignores them, stop all of its threads; `SIGCONT` lets them go on, whatever the program does
//! with that signal, and `SIGKILL` ends it as it stands. Until 26.12.2026 the kernel took these signals and nothing happened.
//!
//! A stopped process gets no processor (`Proc::held`, as in a group put to sleep, `groups/freeze.rs`). It takes nothing of
//! the kernel's with it: a thread stands still where it waits, or on the way back to its program – a call that runs on
//! another core is finished first. A wait goes on underneath: a sleep that is over, a pipe that got data make the thread
//! ready, and it goes on with the process. Calls that Linux ends with `EINTR` after a stop end so here ([`ENDED_BY_STOP`]).
//! Signals wait until then, too, those that would end the process as well (but for `SIGKILL`).
//!
//! Once the last thread has left its processor, the parent hears of it: `SIGCHLD` (not with `SA_NOCLDSTOP`), `wait4` with
//! `WUNTRACED`, `waitid` with `WSTOPPED`; and with `WCONTINUED` that it goes on.
//!
//! Nobody is stopped whom nobody would let go on: PID 1 never, and a group whose members have no parent outside of it in
//! their session (POSIX: orphaned – what a terminal starts directly) only by `SIGSTOP`. When a shell ends and leaves such a
//! group with somebody stopped in it, the group goes on, and what the shell started there gets `SIGHUP` first.
//!
//! A terminal hangs up when its other side closes (the window, the connection): who leads the session there gets `SIGHUP`
//! ([`terminals`]). When the leader ends, for that or any other reason, who stands in the foreground gets it (`leader_ended`).
//!
//! Stricter than Linux, as `kill` is here (`isolation/signals.rs`): what a terminal or the end of a shell does to a group
//! reaches only what that shell started, not everybody who is in the group.

use super::{bit, interrupt, send_locked, SIGCHLD};
use crate::isolation::signals::is_descendant;
use crate::proc::{Proc, Procs, State};
use alloc::boxed::Box;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub const SIGHUP: u64 = 1;
pub const SIGCONT: u64 = 18;
pub const SIGSTOP: u64 = 19;
pub const SIGTTIN: u64 = 21;
pub const SIGTTOU: u64 = 22;
/// `SIGSTOP`, `SIGTSTP`, `SIGTTIN`, `SIGTTOU`.
const STOPS: u64 = 0b1111 << 18;

/// What a parent may ask for, in the bits of `waitid` (`wait4` has the same for a stop and its end).
pub const WSTOPPED: u8 = 2;
pub const WEXITED: u8 = 4;
pub const WCONTINUED: u8 = 8;

/// rt_sigtimedwait, epoll_wait, epoll_pwait, epoll_pwait2: `EINTR` after a stop, also without a handler (signal(7)).
const ENDED_BY_STOP: [u64; 4] = [128, 232, 281, 441];

/// How many processes are stopped: with none, nobody looks for them ([`parent_ended`]).
static STOPPED: AtomicU32 = AtomicU32::new(0);

/// Whether a process is stopped, and what its parent has not asked for yet.
#[derive(Clone, Copy, Default)]
pub struct Stop {
    /// The signal that stopped it; 0: it runs.
    by: u8,
    /// No thread of it is on a processor any more, and the parent was told.
    stands: bool,
    /// [`WSTOPPED`], [`WCONTINUED`] or 0.
    news: u8,
}

impl Stop {
    /// Its threads get no processor.
    pub fn on(self) -> bool {
        self.by != 0
    }

    /// It stands still (`T` in `/proc`).
    pub fn stands(self) -> bool {
        self.stands
    }

    /// What there is to tell the parent.
    pub fn news(self) -> u8 {
        self.news
    }

    /// The process is to stop by `sig`; [`settle`] looks whether it does, and when.
    pub fn wish(&mut self, sig: u64) {
        if !self.on() {
            STOPPED.fetch_add(1, Relaxed);
            *self = Stop { by: sig as u8, stands: false, news: 0 };
        }
    }

    /// It runs again, or ended; `news`: what there is to tell.
    pub fn over(&mut self, news: u8) {
        if self.on() {
            STOPPED.fetch_sub(1, Relaxed);
        }
        *self = Stop { news, ..Stop::default() };
    }
}

/// Whether `sig` stops a process that does not handle it.
pub fn stops(sig: u64) -> bool {
    STOPS & bit(sig) != 0
}

fn lives(p: &Proc) -> bool {
    !matches!(p.state, State::Zombie(_) | State::Dead)
}

/// Before `sig` goes to the process `tgid`: a stop takes a `SIGCONT` away that still waits there, and the other way round.
pub(super) fn before(ps: &mut Procs, tgid: u64, sig: u64) {
    let gone = match sig {
        SIGCONT => STOPS,
        s if stops(s) => bit(SIGCONT),
        _ => return,
    };
    ps.iter_mut().filter(|p| p.tgid == tgid).for_each(|p| p.pending &= !gone);
    if sig == SIGCONT {
        go_on(ps, tgid);
    }
}

fn go_on(ps: &mut Procs, tgid: u64) {
    let Some(p) = ps.iter_mut().find(|p| p.tgid == tgid && lives(p)).filter(|p| p.g.stop.on()) else { return };
    p.g.stop.over(WCONTINUED);
    // (who was ready all the time waits for a processor from now on)
    ps.iter_mut().filter(|p| p.tgid == tgid && p.state == State::Ready).for_each(|p| p.make_ready());
    crate::apic::wake_waiters();
    tell(ps, tgid, News::GoesOn);
}

/// The process `tgid` is to stop ([`Stop::wish`]), or a thread of such a process has left its processor: with the last one
/// it stands still, and its parent hears of it.
pub fn settle(ps: &mut Procs, tgid: u64) {
    let Some(i) = ps.iter().position(|p| p.tgid == tgid && lives(p)) else { return };
    let stop = ps[i].g.stop;
    if !stop.on() || stop.stands {
        return;
    }
    if tgid == 1 || u64::from(stop.by) != SIGSTOP && orphaned(ps, ps[i].pgid) {
        ps[i].g.stop.over(0);
        return;
    }
    if ps.iter().any(|t| t.tgid == tgid && (t.on_cpu || matches!(t.state, State::Running(_)))) {
        return;
    }
    ps[i].g.stop = Stop { stands: true, news: WSTOPPED, ..stop };
    for t in ps.iter_mut().filter(|t| t.tgid == tgid) {
        if matches!(t.state, State::Blocked(w) if w.again()) && ENDED_BY_STOP.contains(&t.frame.rax) {
            interrupt(t, false);
        }
    }
    tell(ps, tgid, News::Stands(stop.by));
}

/// Whether nobody would let the group `pgid` go on: no member has a living parent in another group of its session.
fn orphaned(ps: &[Box<Proc>], pgid: u64) -> bool {
    let leads = |p: &Proc| p.pid == p.tgid && lives(p);
    let outside = |m: &Proc| ps.iter().any(|q| q.pid == m.ppid && leads(q) && q.pgid != pgid && q.g.sid == m.g.sid);
    !ps.iter().any(|m| leads(m) && m.pgid == pgid && m.ppid > 1 && outside(m))
}

/// Terminals that hung up (`pty.rs`): who leads the session there gets `SIGHUP`, and `SIGCONT`, so that it hears of it when it
/// is stopped, too. A shell passes it on to its jobs and ends.
pub fn terminals(ps: &mut Procs) {
    while let Some(sid) = crate::pty::hung_up() {
        if sid > 1 && ps.iter().any(|p| p.pid == sid && p.g.sid == sid && lives(p)) {
            send_locked(ps, sid, 0, SIGHUP);
            send_locked(ps, sid, 0, SIGCONT);
        } else {
            crate::pty::left(sid);
        }
    }
}

/// The process `tgid` ended. If it led a session, the terminal there is nobody's from now on, and who stands in its
/// foreground gets `SIGHUP` (and `SIGCONT` when it hung up before) – of that group only who descends from the leader, as
/// everywhere here.
fn leader_ended(ps: &mut Procs, tgid: u64) {
    if !ps.iter().any(|p| p.pid == tgid && p.g.sid == tgid) {
        return;
    }
    let Some((group, hung)) = crate::pty::left(tgid) else { return };
    for k in 0..ps.len() {
        let to = ps[k].tgid;
        if to == tgid || !member(&ps[k], group, tgid) || !is_descendant(ps, tgid, to) {
            continue;
        }
        send_locked(ps, to, 0, SIGHUP);
        if hung {
            send_locked(ps, to, 0, SIGCONT);
        }
    }
}

/// The process `tgid` ended (its place in the table still names its parent, group and session). A child of it, or a member
/// of its own group, that stands still would do so for ever if it was the last one to let that group go on.
///
/// Everybody in that group goes on. `SIGHUP`, which ends a program, gets only who descends from the process that ended: it
/// could have sent the signal itself (`isolation/signals.rs`), and nobody ends others by joining their group.
pub fn parent_ended(ps: &mut Procs, tgid: u64) {
    leader_ended(ps, tgid);
    if STOPPED.load(Relaxed) == 0 {
        return;
    }
    let Some((pgid, sid, parent)) = ps.iter().find(|p| p.pid == tgid).map(|p| (p.pgid, p.g.sid, p.ppid)) else { return };
    let outside = ps.iter().any(|q| q.pid == parent && lives(q) && q.pgid != pgid && q.g.sid == sid);
    for i in 0..ps.len() {
        let c = &ps[i];
        let child = c.ppid == tgid && c.pgid != pgid && c.g.sid == sid;
        if !c.g.stop.on() || !(child || outside && c.pgid == pgid) || !orphaned(ps, c.pgid) {
            continue;
        }
        let group = c.pgid;
        for k in 0..ps.len() {
            let to = ps[k].tgid;
            if !member(&ps[k], group, sid) {
                continue;
            }
            if is_descendant(ps, tgid, to) {
                send_locked(ps, to, 0, SIGHUP);
            }
            send_locked(ps, to, 0, SIGCONT);
        }
    }
}

/// Whether `m` stands for a living process of the group `pgid` in the session `sid`.
fn member(m: &Proc, pgid: u64, sid: u64) -> bool {
    m.pid == m.tgid && m.pgid == pgid && m.g.sid == sid && lives(m)
}

/// Who lets the process of the thread at index `i` go on: its first ancestor outside of its group, in the same session (the
/// shell that started it as a job).
fn shell_of(ps: &[Box<Proc>], i: usize) -> Option<u64> {
    let (pgid, sid, mut parent) = (ps[i].pgid, ps[i].g.sid, ps[i].ppid);
    for _ in 0..64 {
        let q = ps.iter().find(|q| q.pid == parent && parent > 1 && lives(q) && q.g.sid == sid)?;
        if q.pgid != pgid {
            return Some(parent);
        }
        parent = q.ppid;
    }
    None
}

// ------------------------------------------------------------------ what the parent hears

/// What became of a child.
#[derive(Clone, Copy)]
pub enum News {
    /// It ended, with this status of `wait4`.
    Ended(i32),
    /// It stands still, by this signal.
    Stands(u8),
    GoesOn,
}

impl News {
    /// The status as `wait4` reports it.
    pub fn status(self) -> i32 {
        match self {
            News::Ended(st) => st,
            News::Stands(sig) => i32::from(sig) << 8 | 0x7f,
            News::GoesOn => 0xffff,
        }
    }

    /// `si_code` (`CLD_…`) and `si_status`.
    fn told(self) -> (i32, i32) {
        match self {
            News::Ended(st) if st & 0x7f == 0 => (1, st >> 8 & 0xff),
            News::Ended(st) if st & 0x80 != 0 => (3, st & 0x7f),
            News::Ended(st) => (2, st & 0x7f),
            News::Stands(sig) => (5, sig.into()),
            News::GoesOn => (6, SIGCONT as i32),
        }
    }
}

/// A child and what became of it: what `SIGCHLD`, `wait4` and `waitid` say.
#[derive(Clone, Copy)]
pub struct Kid {
    /// Its number and its user as the parent sees them.
    pub pid: u32,
    uid: u32,
    pub news: News,
}

impl Kid {
    pub fn of(child: &Proc, parent: &Proc, news: News) -> Kid {
        let uid = crate::isolation::idmaps::shown_in(parent.g.iso.userns.as_ref(), child.g.iso.cred.uid[0], 0).0;
        Kid { pid: parent.link.ns().local(child.pid).unwrap_or(0) as u32, uid, news }
    }

    /// Fills a `siginfo_t`.
    pub fn siginfo(&self, b: &mut [u8]) {
        let (code, status) = self.news.told();
        put(b, [(0, SIGCHLD as u32), (8, code as u32), (16, self.pid), (20, self.uid), (24, status as u32)]);
    }

    /// Fills a `struct signalfd_siginfo`.
    pub fn signalfd(&self, b: &mut [u8]) {
        let (code, status) = self.news.told();
        put(b, [(0, SIGCHLD as u32), (8, code as u32), (12, self.pid), (16, self.uid), (40, status as u32)]);
    }
}

fn put(b: &mut [u8], words: [(usize, u32); 5]) {
    for (at, v) in words {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
}

fn tell(ps: &mut Procs, tgid: u64, news: News) {
    if let Some(parent) = ps.iter().find(|p| p.pid == tgid).map(|p| p.ppid).filter(|p| *p != 0) {
        super::child_changed(ps, parent, tgid, news);
    }
}

/// What a child of the process `me` that `mine` accepts has to say of a stop or its end, if `what` asks for it; said once,
/// unless `keep`.
pub fn ask(ps: &mut Procs, me: u64, mine: impl Fn(&Proc) -> bool, what: u8, keep: bool) -> Option<Kid> {
    let i = ps.iter().position(|p| mine(p) && lives(p) && p.g.stop.news & what != 0)?;
    let stop = ps[i].g.stop;
    if !keep {
        ps[i].g.stop.news = 0;
    }
    let news = if stop.news == WCONTINUED { News::GoesOn } else { News::Stands(stop.by) };
    Some(Kid::of(&ps[i], ps.iter().find(|p| p.pid == me)?, news))
}

// ------------------------------------------------------------------ the terminal

/// What a program in the background may do at its terminal.
pub enum Background {
    /// Go ahead: it takes no notice of `SIGTTOU`.
    Ahead,
    /// Its group got the signal: the call is made again when it goes on (`false`: it ends with `EINTR`).
    Told(bool),
    /// `EIO`.
    Refused,
}

/// The calling thread wants to read from its terminal (`SIGTTIN`) or to change it (`SIGTTOU`), and another group is in the
/// foreground there: its job gets `sig` – what its shell started in its group, not others who are in that group.
pub fn background(ps: &mut Procs, sig: u64) -> Background {
    let Some(i) = crate::proc::my_index(ps) else { return Background::Refused };
    let (pgid, sid, act) = (ps[i].pgid, ps[i].g.sid, ps[i].g.sigact[sig as usize]);
    if act.handler == 1 || ps[i].sigmask & bit(sig) != 0 {
        return if sig == SIGTTIN { Background::Refused } else { Background::Ahead };
    }
    let Some(shell) = shell_of(ps, i) else { return Background::Refused };
    for k in 0..ps.len() {
        let to = ps[k].tgid;
        if member(&ps[k], pgid, sid) && is_descendant(ps, shell, to) {
            send_locked(ps, to, 0, sig);
        }
    }
    Background::Told(act.handler == 0 || act.flags & super::SA_RESTART != 0)
}
