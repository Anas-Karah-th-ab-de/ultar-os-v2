//! Scheduling class and niceness of a thread, and the calls that read the processor time
//! (`getrusage`, `times`). The scheduler (`proc::run_one`) picks real-time threads first and
//! background threads (nice 10 and above) last, within a class by the shares of the groups and then in turn
//! ([`ahead`]); every 16th pick takes who had no processor for the longest time, so nothing waits for ever.

use crate::proc::{Proc, PROCS};

/// What the scheduler knows about one thread beyond its state.
#[derive(Clone, Copy, Default)]
pub struct Tune {
    /// time stamp ticks this thread was on a processor
    pub run: u64,
    /// SCHED_OTHER 0, SCHED_FIFO 1, SCHED_RR 2, SCHED_BATCH 3, SCHED_IDLE 5
    pub policy: u8,
    /// real-time priority 1–99 (SCHED_FIFO/SCHED_RR), else 0
    pub rt: u8,
    /// niceness −20…19
    pub nice: i8,
    /// When it got a processor last, or came into being ([`turn`]).
    pub turn: u64,
}

/// Counts the picks of the scheduler and the new threads.
static TURNS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);

/// A thread gets a processor, or a new one comes into being: from now on it stands behind all others.
pub fn turn() -> u64 {
    TURNS.fetch_add(1, core::sync::atomic::Ordering::Relaxed)
}

/// Whether the ready thread `a` goes before `b`, both of class `class`, at look `look` of the scheduler: the one
/// whose group is further behind its share (`groups/share.rs`; not asked among real-time threads); within a
/// group, and between groups that stand alike, the one that had a processor longer ago.
pub fn ahead(a: &Proc, b: &Proc, class: usize, look: u64) -> bool {
    crate::groups::share::order(a.g.res, b.g.res, class as u8, look).then(a.tune.turn.cmp(&b.tune.turn)).is_lt()
}

impl Tune {
    /// What a new thread or child starts with.
    pub fn inherit(&self) -> Tune {
        Tune { run: 0, turn: turn(), ..*self }
    }
    /// 0 real time, 1 normal, 2 background.
    pub fn class(&self) -> u8 {
        match (self.policy, self.nice) {
            (1 | 2, _) => 0,
            (3 | 5, _) | (_, 10..) => 2,
            _ => 1,
        }
    }
}

const EINVAL: i64 = 22;
const EPERM: i64 = 1;
const EACCES: i64 = 13;
const ESRCH: i64 = 3;
const EFAULT: i64 = 14;

/// The thread a call names (0: the caller), by the number of the caller's pid namespace.
fn target<R>(ps: &mut [alloc::boxed::Box<Proc>], id: u64, f: impl FnOnce(&mut Proc) -> R) -> Option<R> {
    let me = crate::proc::current();
    let global = if id == 0 { me } else { ps.iter().find(|p| p.pid == me)?.link.ns().global(id)? };
    ps.iter_mut().find(|p| p.pid == global && !matches!(p.state, crate::proc::State::Dead | crate::proc::State::Zombie(_))).map(|p| f(p))
}

fn timeval(ns: u64) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&(ns / 1_000_000_000).to_le_bytes());
    b[8..].copy_from_slice(&(ns % 1_000_000_000 / 1000).to_le_bytes());
    b
}

/// `getrusage(who, usage)`: RUSAGE_SELF 0, RUSAGE_CHILDREN −1, RUSAGE_THREAD 1.
fn rusage(who: i64, out: u64) -> i64 {
    let got = crate::syscall::with(|p| {
        let rss = p.g.space.as_ref().map(|s| s.resident.load(core::sync::atomic::Ordering::Relaxed) * 4).unwrap_or(0);
        match who {
            0 => {
                let mut a = p.g.acct.0;
                a.run += crate::acct::so_far();
                Some((a, rss))
            }
            -1 => Some((p.g.acct.1, 0)),
            1 => Some((crate::acct::Acct { run: p.tune.run + crate::acct::so_far(), ..Default::default() }, rss)),
            _ => None,
        }
    });
    let Some(Some((a, rss))) = got else { return -EINVAL };
    if crate::syscall::put(out, &usage(&a, rss)) { 0 } else { -EFAULT }
}

/// `struct rusage` (144 bytes) of the counters `a`; `rss`: memory in use now (KiB), counted if it
/// is more than the largest `a` saw. Also what `wait4` gives for a child it took.
pub fn usage(a: &crate::acct::Acct, rss: u64) -> [u8; 144] {
    let (user, sys) = a.times();
    let mut b = [0u8; 144];
    b[..16].copy_from_slice(&timeval(user));
    b[16..32].copy_from_slice(&timeval(sys));
    // ru_maxrss in KiB
    b[32..40].copy_from_slice(&rss.max(a.maxrss).to_le_bytes());
    // ru_inblock, ru_oublock: what the disks moved for it, in 512 bytes
    b[88..96].copy_from_slice(&(a.io[0] / 512).to_le_bytes());
    b[96..104].copy_from_slice(&(a.io[1] / 512).to_le_bytes());
    // ru_nvcsw, ru_nivcsw: gave the processor up to wait / was taken off it
    b[128..136].copy_from_slice(&a.waits.to_le_bytes());
    b[136..144].copy_from_slice(&a.runs.saturating_sub(a.waits).to_le_bytes());
    b
}

/// `times(buf)`: user/kernel time of the process and of its waited-for children, in 1/100 s.
fn times(out: u64) -> i64 {
    let Some((own, kids)) = crate::syscall::with(|p| p.g.acct) else { return -EINVAL };
    let mut b = [0u8; 32];
    for (i, ns) in [own.times().0, own.times().1, kids.times().0, kids.times().1].into_iter().enumerate() {
        b[i * 8..i * 8 + 8].copy_from_slice(&(ns / 10_000_000).to_le_bytes());
    }
    if out != 0 && !crate::syscall::put(out, &b) {
        return -EFAULT;
    }
    (crate::arch::uptime_ms() / 10) as i64
}

/// What the caller brings to a change of another thread's class or niceness: its group, its
/// outward effective uid, the right that stands in for `CAP_SYS_NICE` (`MANAGE_GROUPS`, as for
/// `prlimit`) and its soft `RLIMIT_NICE`/`RLIMIT_RTPRIO`.
#[derive(Clone, Copy)]
struct Caller {
    tgid: u64,
    euid: u32,
    darf: bool,
    fenster: Option<crate::cred::IdWindow>,
    nice: u64,
    rtprio: u64,
}

fn caller() -> Option<Caller> {
    crate::syscall::with(|p| Caller {
        tgid: p.tgid,
        euid: p.g.iso.outward_cred().euid(),
        darf: p.g.iso.rights.has(crate::isolation::rights::Rights::MANAGE_GROUPS),
        fenster: p.g.iso.ids,
        nice: p.g.rlim.weich(crate::rlimit::NICE),
        rtprio: p.g.rlim.weich(crate::rlimit::RTPRIO),
    })
}

/// May `c` change thread `p` at all (`rlimit::regel::fremd_erlaubt`)?
fn owner_ok(c: &Caller, p: &Proc) -> bool {
    let t = p.g.iso.outward_cred();
    let darf = c.darf && crate::cred::reaches(c.fenster.as_ref(), &t.uid);
    crate::rlimit::regel::fremd_erlaubt(p.tgid == c.tgid, c.euid, t.uid[0], t.euid(), darf)
}

/// `setpriority(PRIO_PROCESS, id, nice)`: another owner's thread is `EPERM`; lower than `RLIMIT_NICE`
/// allows without the right is `EACCES` (`rlimit::regel`).
fn set_nice(id: u64, nice: i8) -> i64 {
    let Some(c) = caller() else { return -ESRCH };
    target(&mut PROCS.lock(), id, |p| {
        if !owner_ok(&c, p) {
            -EPERM
        } else if !crate::rlimit::regel::nice_erlaubt(c.nice, p.tune.nice, nice, c.darf) {
            -EACCES
        } else {
            p.tune.nice = nice;
            0
        }
    })
    .unwrap_or(-ESRCH)
}

fn set_policy(id: u64, policy: u64, rt: u64) -> i64 {
    // SCHED_RESET_ON_FORK (0x4000_0000) is accepted and not modelled
    let policy = policy & !0x4000_0000;
    let ok = match policy {
        1 | 2 => (1..=99).contains(&rt),
        0 | 3 | 5 => rt == 0,
        _ => false,
    };
    if !ok {
        return -EINVAL;
    }
    let Some(c) = caller() else { return -ESRCH };
    // another owner's thread: EPERM; a real-time class beyond RLIMIT_RTPRIO without the right: EPERM
    target(&mut PROCS.lock(), id, |p| {
        if !owner_ok(&c, p) || !crate::rlimit::regel::echtzeit_erlaubt(c.rtprio, p.tune.policy, p.tune.rt, policy as u8, rt as u8, c.darf) {
            return -EPERM;
        }
        (p.tune.policy, p.tune.rt) = (policy as u8, rt as u8);
        0
    })
    .unwrap_or(-ESRCH)
}

/// The scheduling calls 140–148, `getrusage` (98) and `times` (100); `None`: not one of them.
pub fn call(nr: u64, a: [u64; 6]) -> Option<i64> {
    let param = |va: u64| crate::syscall::get(va, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64);
    Some(match nr {
        // (`who` is an int: glibc leaves the upper half of the register as it is, −1 comes as 0xffff_ffff)
        98 => rusage(a[0] as i32 as i64, a[1]),
        100 => times(a[0]),
        // getpriority/setpriority(PRIO_PROCESS, id): the raw call returns 20 − nice
        140 | 141 if a[0] != 0 => -EINVAL,
        140 => target(&mut PROCS.lock(), a[1], |p| 20 - p.tune.nice as i64).unwrap_or(-ESRCH),
        141 => set_nice(a[1], (a[2] as i32).clamp(-20, 19) as i8),
        // sched_setparam / sched_setscheduler: the priority comes in a `struct sched_param`
        // (the process table is let go before the next step takes it again: a lock taken in the
        // head of a `match` is held through its arms)
        142 => {
            let policy = target(&mut PROCS.lock(), a[0], |p| p.tune.policy);
            match (param(a[1]), policy) {
                (None, _) => -EFAULT,
                (_, None) => -ESRCH,
                (Some(rt), Some(policy)) => set_policy(a[0], policy as u64, rt),
            }
        }
        144 => match param(a[2]) {
            Some(rt) => set_policy(a[0], a[1], rt),
            None => -EFAULT,
        },
        143 => {
            let rt = target(&mut PROCS.lock(), a[0], |p| p.tune.rt);
            match rt {
                Some(rt) if crate::syscall::put(a[1], &(rt as u32).to_le_bytes()) => 0,
                Some(_) => -EFAULT,
                None => -ESRCH,
            }
        }
        145 => target(&mut PROCS.lock(), a[0], |p| p.tune.policy as i64).unwrap_or(-ESRCH),
        146 | 147 => match a[0] {
            1 | 2 => if nr == 146 { 99 } else { 1 },
            0 | 3 | 5 => 0,
            _ => -EINVAL,
        },
        // sched_rr_get_interval: the time slice is 20 ms for every class
        148 => {
            let mut b = [0u8; 16];
            b[8..].copy_from_slice(&20_000_000u64.to_le_bytes());
            if crate::syscall::put(a[1], &b) { 0 } else { -EFAULT }
        }
        _ => return None,
    })
}
