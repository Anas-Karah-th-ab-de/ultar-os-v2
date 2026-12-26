//! `waitid(idtype, id, infop, options)` (247): which child to wait for (`P_ALL`, `P_PID`, `P_PGID`),
//! what to wait for (`WEXITED`, `WSTOPPED`, `WCONTINUED`: `signal/stop.rs`), `WNOHANG`, and `WNOWAIT` (the child
//! stays a zombie, what it has to tell can be asked for again). Wine and Python wait this way.

use crate::isolation::pid::PidNs;
use crate::proc::{Proc, PROCS};
use crate::signal::stop::{self, Kid, News, WCONTINUED, WEXITED, WSTOPPED};
use crate::syscall::{put, ready_for, with};

const ECHILD: i64 = 10;
const EFAULT: i64 = 14;
const EINVAL: i64 = 22;

const P_ALL: u64 = 0;
const P_PID: u64 = 1;
const P_PGID: u64 = 2;

const WNOHANG: u64 = 1;
/// What of a child is asked for.
const WHAT: u64 = (WSTOPPED | WEXITED | WCONTINUED) as u64;
const WNOWAIT: u64 = 0x0100_0000;
/// `__WNOTHREAD`, `__WALL`, `__WCLONE`: accepted (every child is a thread group of its own here).
const WTHREAD_BITS: u64 = 0xe000_0000;

/// What the call does.
pub enum Outcome {
    /// Finished with this value.
    Val(i64),
    /// Wait until a child changes (the arguments as `Wait::Child` takes them), then run the call again.
    Block(i64, u8),
}

/// Which children a call names: one (kernel-wide pid), a process group (kernel-wide pgid) or all.
#[derive(Clone, Copy)]
pub enum Target {
    All,
    Pid(u64),
    Group(u64),
}

impl Target {
    /// What `wait4` of a process in the group `pgid` names with `pid`, a number of the namespace `ns`.
    pub fn of(pid: i64, pgid: u64, ns: &PidNs) -> Option<Target> {
        match pid {
            -1 => Some(Target::All),
            0 => Some(Target::Group(pgid)),
            p => ns.global(p.unsigned_abs()).map(if p > 0 { Target::Pid } else { Target::Group }),
        }
    }

    pub fn matches(self, c: &Proc) -> bool {
        match self {
            Target::All => true,
            Target::Pid(p) => c.pid == p,
            Target::Group(g) => c.pgid == g,
        }
    }

    /// The argument of `Wait::Child`: a child, minus the number of a group, or 0.
    pub fn wait_arg(self) -> i64 {
        match self {
            Target::Pid(p) => p as i64,
            Target::Group(g) => -(g as i64),
            Target::All => 0,
        }
    }
}

pub fn waitid(idtype: u64, id: u64, info: u64, options: u64) -> Outcome {
    let (what, keep) = ((options & WHAT) as u8, options & WNOWAIT != 0);
    if options & !(WNOHANG | WHAT | WNOWAIT | WTHREAD_BITS) != 0 || what == 0 {
        return Outcome::Val(-EINVAL);
    }
    let Some((me, my_pgid, ns)) = with(|p| (p.tgid, p.pgid, p.link.ns().clone())) else { return Outcome::Val(-ECHILD) };
    // the caller names children and groups by the numbers of its own pid namespace
    let target = match idtype {
        P_ALL => Target::All,
        P_PID => match ns.global(id) {
            Some(g) if id != 0 => Target::Pid(g),
            _ => return Outcome::Val(-ECHILD),
        },
        P_PGID if id == 0 => Target::Group(my_pgid),
        P_PGID => match ns.global(id) {
            Some(g) => Target::Group(g),
            None => return Outcome::Val(-ECHILD),
        },
        _ => return Outcome::Val(-EINVAL),
    };
    if info != 0 && !ready_for(&[(info, 128)], 128) {
        return Outcome::Val(-EFAULT);
    }
    let mut ps = PROCS.lock();
    let mine = |c: &Proc| c.pid == c.tgid && c.ppid == me && target.matches(c);
    if !ps.iter().any(|c| mine(c)) {
        return Outcome::Val(-ECHILD);
    }
    let ended = ps.iter().enumerate().filter(|(_, c)| mine(c)).find_map(|(i, c)| Some((i, c.ended()?)));
    if let (Some((i, st)), true) = (ended, what & WEXITED != 0) {
        let Some(p) = ps.iter().find(|p| p.pid == me) else { return Outcome::Val(-ECHILD) };
        let kid = Kid::of(&ps[i], p, News::Ended(st));
        if !keep {
            let c = ps.remove(i);
            crate::proc::took_child(&mut ps, &c);
        }
        drop(ps);
        if !keep {
            crate::proc::trim_table();
        }
        return Outcome::Val(report(info, kid));
    }
    let told = stop::ask(&mut ps, me, mine, what, keep);
    drop(ps);
    if let Some(kid) = told {
        return Outcome::Val(report(info, kid));
    }
    if options & WNOHANG != 0 {
        // nothing to report: si_signo and si_pid stay 0 (glibc and Python test si_pid)
        return Outcome::Val(if info == 0 || put(info, &[0u8; 32]) { 0 } else { -EFAULT });
    }
    Outcome::Block(target.wait_arg(), what)
}

/// Fill the siginfo of the child `kid`.
fn report(info: u64, kid: Kid) -> i64 {
    if info == 0 {
        return 0;
    }
    let mut b = [0u8; 128];
    kid.siginfo(&mut b);
    if put(info, &b) {
        0
    } else {
        -EFAULT
    }
}
