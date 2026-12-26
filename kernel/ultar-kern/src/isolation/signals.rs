//! Who may signal whom: pid namespace visibility, the pid 1 rule, the `KILL_ANY` right and the cells whose programs
//! may signal each other.

use super::rights::Rights;
use crate::proc::{Proc, State};
use alloc::boxed::Box;
use alloc::vec::Vec;

const SIGKILL: u64 = 9;
const SIGSTOP: u64 = 19;
const ESRCH: i64 = 3;
const EPERM: i64 = 1;
const EINVAL: i64 = 22;

/// `prctl` option: in the caller's cell programs of one user may signal each other, as on Linux. For programs of other
/// systems: Wine's server ends and wakes the threads of Windows processes it did not start; without this a Windows
/// program could end no other, and the server itself broke off (OFFEN-PLAN 2.19). All that runs in such a cell is one
/// program of one user. The cell's first process asks for it before it makes another one and while it still holds
/// `KILL_ANY`, of which it is a small part – the programs get no right. Nothing turns it off, and a namespace made
/// inside begins without it.
pub const PR_ULTAR_CELL_SIGNALS: u64 = 0x554c_5213;

/// `prctl(PR_ULTAR_CELL_SIGNALS)`: whoever builds a cell, before anything runs in it; `EPERM` for everybody else.
pub fn allow_in_cell() -> i64 {
    let builds = |p: &mut Proc| p.g.iso.rights.has(Rights::KILL_ANY) && p.link.ns().allow_peers(p.pid);
    if crate::syscall::with(builds) == Some(true) {
        0
    } else {
        -EPERM
    }
}

/// Whether the two run in one cell that lets its programs signal each other, as one and the same user in every
/// respect (real, effective, saved). Never the cell's first process: it is the launcher's, not the program's.
fn peers(s: &Proc, t: &Proc) -> bool {
    let (ns, user) = (s.link.ns(), s.g.iso.cred.uid);
    let same_user = user == t.g.iso.cred.uid && user.iter().all(|u| *u == user[0]);
    ns.peers() && ns.id() == t.link.ns().id() && ns.init_global() != t.tgid && same_user
}

/// What happens to one signal from a sender to a target group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// Deliver it.
    Deliver,
    /// Report success but drop it (pid 1 of a namespace is shielded from its own namespace, the machine's from everybody).
    Ignore,
    /// The sender lacks the right: `EPERM`.
    Denied,
    /// The sender cannot see the target: `ESRCH`.
    Invisible,
}

fn leader(ps: &[Box<Proc>], tgid: u64) -> Option<&Proc> {
    ps.iter().find(|p| p.pid == tgid).map(|b| &**b)
}

/// Whether group `tgid` descends from group `ancestor` (parent chain, bounded).
pub fn is_descendant(ps: &[Box<Proc>], ancestor: u64, tgid: u64) -> bool {
    let mut cur = tgid;
    for _ in 0..64 {
        let Some(p) = leader(ps, cur) else { return false };
        if p.ppid == 0 {
            return false;
        }
        if p.ppid == ancestor {
            return true;
        }
        cur = p.ppid;
    }
    false
}

/// Decide a signal `sig` from the thread at index `sender` to the group `target` (global number).
pub fn verdict(ps: &[Box<Proc>], sender: usize, target: u64, sig: u64) -> Verdict {
    let s = &ps[sender];
    let Some(t) = leader(ps, target) else { return Verdict::Invisible };
    if s.link.ns().local(target).is_none() {
        return Verdict::Invisible;
    }
    // KILL_ANY reaches only the users inside the sender's id window (crate::cred::IdWindow)
    let any = s.g.iso.rights.has(Rights::KILL_ANY) && crate::cred::users_ok(s.g.iso.ids.as_ref(), &t.g.iso.cred.uid, false);
    if target != s.tgid && !any && !peers(s, t) && !is_descendant(ps, s.tgid, target) {
        return Verdict::Denied;
    }
    // pid 1 of a namespace, signalled from inside – of the machine's own by anybody at all: only signals it handles reach
    // it, SIGKILL and SIGSTOP never, as on Linux. (Until 26.12.2026 a `kill -9 1` with the right to it ended the session.)
    let tns = t.link.ns();
    let first = if tns.is_initial() { 1 } else { tns.init_global() };
    if first == target && tns.contains(s.link.ns()) {
        let handled = sig != 0 && sig <= 64 && t.g.sigact[sig as usize].handler > 1;
        if sig == SIGKILL || sig == SIGSTOP || !handled {
            return Verdict::Ignore;
        }
    }
    Verdict::Deliver
}

/// `setpgid(pid, pgid)` of the thread at index `caller` (numbers in its pid namespace, 0 = itself):
/// a process may move only itself or a child of its own, into a new group named after it or into a
/// group of its session that already has a living member the caller sees (as on Linux). All threads of the target move.
/// Returns 0 or the negative error number. Joining a group gives no power over its members: `kill(-group)`
/// still asks [`verdict`] for every one of them.
pub fn set_group(ps: &mut [Box<Proc>], caller: usize, pid: i64, pgid: i64) -> i64 {
    if pid < 0 || pgid < 0 {
        return -EINVAL;
    }
    let me = ps[caller].tgid;
    let ns = ps[caller].link.ns().clone();
    let target = if pid == 0 {
        me
    } else {
        match ns.global(pid as u64) {
            Some(t) => t,
            None => return -ESRCH,
        }
    };
    let alive = |p: &Proc| !matches!(p.state, State::Zombie(_) | State::Dead);
    let Some(t) = leader(ps, target).filter(|p| alive(p)) else { return -ESRCH };
    if target != me && t.ppid != me {
        return -ESRCH;
    }
    let group = if pgid == 0 {
        target
    } else {
        match ns.global(pgid as u64) {
            Some(g) => g,
            None => return -EPERM,
        }
    };
    let sid = t.g.sid;
    let exists = ps.iter().any(|p| p.pid == p.tgid && p.pgid == group && p.g.sid == sid && alive(p) && ns.local(p.tgid).is_some());
    if group != target && !exists {
        return -EPERM;
    }
    for p in ps.iter_mut().filter(|p| p.tgid == target) {
        p.pgid = group;
    }
    0
}

/// `getpgid(pid)` of the thread at index `caller`: the group of a process it sees (0 = itself), as
/// a number in the caller's namespace (0 when the group's leader is not visible there).
pub fn group_of(ps: &[Box<Proc>], caller: usize, pid: i64) -> i64 {
    let s = &ps[caller];
    let ns = s.link.ns();
    let target = match pid {
        0 => s.tgid,
        p if p > 0 => match ns.global(p as u64) {
            Some(t) => t,
            None => return -ESRCH,
        },
        _ => return -EINVAL,
    };
    match leader(ps, target) {
        Some(t) if !matches!(t.state, State::Dead) => ns.local(t.pgid).unwrap_or(0) as i64,
        _ => -ESRCH,
    }
}

/// Groups (global numbers) a `kill(pid, ..)` of the thread at index `sender` addresses, before the
/// permission check. `Err` carries the negative error number.
pub fn kill_targets(ps: &[Box<Proc>], sender: usize, pid: i64) -> Result<Vec<u64>, i64> {
    let s = &ps[sender];
    let ns = s.link.ns();
    let visible = |p: &Proc| p.pid == p.tgid && ns.local(p.tgid).is_some();
    let alive = |t: &u64| ps.iter().any(|p| p.tgid == *t && !matches!(p.state, State::Zombie(_) | State::Dead));
    let all: Vec<u64> = match pid {
        p if p > 0 => ns.global(p as u64).into_iter().collect(),
        0 => ps.iter().filter(|p| visible(p)).filter(|p| p.pgid == s.pgid).map(|p| p.tgid).collect(),
        // never the sender itself and never pid 1 of the sender's own (or an enclosing) namespace
        -1 => ps.iter().filter(|p| visible(p)).filter(|p| p.tgid != s.tgid && !(p.link.ns().init_global() == p.tgid && p.link.ns().contains(ns))).map(|p| p.tgid).collect(),
        p => {
            let Some(pg) = ns.global(p.unsigned_abs()) else { return Err(-ESRCH) };
            ps.iter().filter(|p| visible(p)).filter(|x| x.pgid == pg).map(|x| x.tgid).collect()
        }
    };
    let live: Vec<u64> = all.into_iter().filter(alive).collect();
    if live.is_empty() {
        return Err(-ESRCH);
    }
    Ok(live)
}

/// Apply the verdicts to a target list: the groups to really signal, or the error for the caller.
/// A broadcast (`single == false`) skips targets the sender may not signal and fails only if none is left.
pub fn permitted(ps: &[Box<Proc>], sender: usize, targets: &[u64], sig: u64, single: bool) -> Result<Vec<u64>, i64> {
    let mut out = Vec::new();
    let mut allowed = 0;
    for &t in targets {
        match verdict(ps, sender, t, sig) {
            Verdict::Deliver => {
                allowed += 1;
                out.push(t);
            }
            Verdict::Ignore => allowed += 1,
            Verdict::Denied if single => return Err(-EPERM),
            Verdict::Invisible if single => return Err(-ESRCH),
            Verdict::Denied | Verdict::Invisible => {}
        }
    }
    if allowed == 0 {
        return Err(-EPERM);
    }
    Ok(out)
}
