//! The group tree as files, in the layout of Linux' `cgroup2` at `/sys/fs/cgroup`, so that existing
//! tools (container managers, `systemd-cgls`-like viewers, shell scripts) can read and set limits.
//!
//! A directory per group; `mkdir`/`rmdir` create and remove groups. Files of every group:
//!
//! | File | Read | Write |
//! |---|---|---|
//! | `cgroup.procs` | process ids in the group (as the reader's pid namespace numbers them) | a pid (`0` = the writer) moves that process here |
//! | `cgroup.kill` | – | `1` ends every process of the group and of the groups below it at once (not the root or the fixed branches) |
//! | `cgroup.controllers`, `cgroup.events` | `cpu memory pids`, `populated 0/1` | – |
//! | `cpu.weight` | share of a busy machine beside the sibling groups ([`super::share`]), 100 at first | 1 to 10000 |
//! | `cpu.max` | `<quota> <period>` in µs, processor time of all processors together (`max`: no bound) | the same; the period may be left out |
//! | `cpu.stat` | `usage_usec`, `user_usec`, `system_usec`: processor time of the group and the groups below it, ended processes included; `nr_periods`, `nr_throttled`, `throttled_usec`: how often and how long `cpu.max` stopped it | – |
//! | `io.stat` | `0:0 rbytes=… wbytes=…`: what the disks read and wrote for the group and the groups below it, all disks together (`diskstat.rs`); empty while there was nothing | – |
//! | `memory.current`, `memory.peak` | bytes charged now / highest value | – |
//! | `memory.max` | explicit limit or `max` | bytes (suffix `K`/`M`/`G`) or `max` |
//! | `memory.high` | size from which the group is slowed down ([`super::high`]), or `max` | the same |
//! | `memory.min` | protected minimum of the dynamic rules (`system`, `session`) | – |
//! | `memory.events` | `high` (times found above `memory.high`), `max` (refusals by the limit), `oom_kill` | – |
//! | `pids.current`, `pids.peak` | threads now / highest value | – |
//! | `pids.max` | explicit limit or `max` | number or `max` |
//! | `pids.events` | `max` (refused forks) | – |
//! | `ultar.pids.effective` | ceiling in force: explicit or dynamic | – |
//!
//! Every change (write, `mkdir`, `rmdir`) needs the right `MANAGE_GROUPS`. Processes cannot be
//! moved into the root, `apps` or `cells` themselves – only into a group below (the dynamic rules
//! compare those groups). Memory already charged stays with the old group until it is freed, as
//! under Linux; the threads are counted in the new group at once.
//!
//! Errors of `mkdir`/`rmdir` reach the caller through the per-processor error slot (the file
//! layer only knows yes/no).

use super::{high, share, GroupError, APPS, CELLS, MAX_NAME, NO_LIMIT, ROOT, SESSION, SYSTEM};
use crate::fs::{DirEnt, Kind, Node};
use crate::isolation::rights::Rights;
use crate::trybuf::Text;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;

/// Where the tree is found in the host's file tree.
pub const ROOT_PATH: &str = "/sys/fs/cgroup";
const FILES: [&str; 22] = [
    "cgroup.controllers",
    "cgroup.events",
    "cgroup.freeze",
    "cgroup.kill",
    "cgroup.procs",
    "cpu.max",
    "cpu.stat",
    "cpu.weight",
    "io.stat",
    "memory.current",
    "memory.events",
    "memory.high",
    "memory.max",
    "memory.min",
    "memory.peak",
    "pids.current",
    "pids.events",
    "pids.max",
    "pids.peak",
    "ultar.pids.effective",
    "ultar.memory.pressure",
    "ultar.wake",
];
const EPERM: i64 = 1;
const EACCES: i64 = 13;
const EBUSY: i64 = 16;
const EINVAL: i64 = 22;
const ESRCH: i64 = 3;

/// Whether the host path is the tree or one of the directories leading to it (`/sys`, `/sys/fs`).
pub fn is_tree(path: &str) -> bool {
    path == "/sys" || path == "/sys/fs" || is_inside(path)
}

/// Whether the host path is the tree's root or lies below it.
pub fn is_inside(path: &str) -> bool {
    path.strip_prefix(ROOT_PATH).is_some_and(|r| r.is_empty() || r.starts_with('/'))
}

/// Group a tree path names and, if the last component is not a group, that component (a file name).
fn resolve(path: &str) -> Option<(u16, Option<&str>)> {
    let rest = path.strip_prefix(ROOT_PATH)?;
    let mut g = ROOT;
    let mut parts = rest.split('/').filter(|c| !c.is_empty()).peekable();
    while let Some(c) = parts.next() {
        match super::child(g, c) {
            Some(next) => g = next,
            None if parts.peek().is_none() => return Some((g, Some(c))),
            None => return None,
        }
    }
    Some((g, None))
}

/// Path of group `g` below the tree's root, e.g. `/cells/cell-12` (`/` for the root).
pub fn path_of(g: u16) -> String {
    let mut names: Vec<String> = Vec::new();
    let mut cur = g;
    while cur != ROOT && names.len() <= super::MAX_DEPTH {
        let mut buf = [0u8; MAX_NAME];
        let n = super::name(cur, &mut buf);
        names.push(String::from_utf8_lossy(&buf[..n]).into_owned());
        cur = super::parent(cur);
    }
    let mut s = String::new();
    for n in names.iter().rev() {
        s.push('/');
        s.push_str(n);
    }
    if s.is_empty() {
        s.push('/');
    }
    s
}

fn limit_text(v: u64) -> String {
    if v == NO_LIMIT {
        String::from("max\n")
    } else {
        format!("{v}\n")
    }
}

fn file_text(g: u16, file: &str) -> Option<String> {
    let u = super::usage(g);
    Some(match file {
        "cgroup.controllers" => String::from("cpu memory pids\n"),
        "cgroup.events" => format!("populated {}\nfrozen {}\n", (u.pids.0 > 0) as u8, super::freeze::held(g) as u8),
        // light sleep (freeze.rs): the group is held; data waits on a connection of a held process
        "cgroup.freeze" => format!("{}\n", super::freeze::own(g) as u8),
        "ultar.wake" => format!("{}\n", super::freeze::waits(g) as u8),
        // write-only, as Linux (reading it gives nothing)
        "cgroup.kill" => String::new(),
        "cgroup.procs" => {
            let mut s = Text::new();
            for pid in crate::proc::list::members(g)? {
                let _ = writeln!(s, "{pid}");
            }
            s.done()?
        }
        "cpu.stat" => {
            let (all, sys) = super::cpu(g);
            format!("usage_usec {all}\nuser_usec {}\nsystem_usec {sys}\n{}", all - sys, share::stat_text(g))
        }
        "cpu.weight" => format!("{}\n", share::weight(g)),
        "io.stat" => match super::disk(g) {
            [0, 0] => String::new(),
            [read, written] => format!("0:0 rbytes={read} wbytes={written}\n"),
        },
        "cpu.max" => share::max_text(g),
        "memory.current" => format!("{}\n", u.mem.0),
        "memory.peak" => format!("{}\n", u.mem.1),
        "memory.max" => limit_text(super::memory_max(g)),
        "memory.min" => format!("{}\n", super::policy::protected(g)),
        "memory.high" => limit_text(high::get(g)),
        "memory.events" => format!("high {}\nmax {}\noom_kill {}\n", high::met(g), u.events[0], u.events[1]),
        "pids.current" => format!("{}\n", u.pids.0),
        "pids.peak" => format!("{}\n", u.pids.1),
        "pids.max" => limit_text(super::pids_max(g)),
        "pids.events" => format!("max {}\n", u.events[2]),
        "ultar.pids.effective" => format!("{}\n", super::pids_limit(g)),
        "ultar.memory.pressure" => format!(
            "free {}\nreserve {}\ncritical {}\nlow {}\n",
            crate::mem::free_bytes(),
            crate::mem::reserve_bytes(),
            super::policy::critical(),
            super::policy::low()
        ),
        _ => return None,
    })
}

/// Node at a path of the tree (or `/sys`, `/sys/fs`).
pub fn open(path: &str) -> Option<Node> {
    let dir = |name: &str| Node::Dir(alloc::vec![DirEnt::new(name, Kind::Dir)]);
    match path {
        "/sys" => {
            let mut v = alloc::vec![DirEnt::new("fs", Kind::Dir)];
            v.extend(crate::devices::sysfs::TOP.iter().map(|n| DirEnt::new(*n, Kind::Dir)));
            return Some(Node::Dir(v));
        }
        "/sys/fs" => return Some(dir("cgroup")),
        _ => {}
    }
    match resolve(path)? {
        (g, Some(file)) => file_text(g, file).map(|s| Node::File(Arc::new(s.into_bytes()))),
        (g, None) => {
            let mut v: Vec<DirEnt> = FILES.iter().map(|n| DirEnt::new(*n, Kind::File)).collect();
            super::for_children(g, |c| {
                let mut buf = [0u8; MAX_NAME];
                let n = super::name(c, &mut buf);
                v.push(DirEnt::new(String::from_utf8_lossy(&buf[..n]).into_owned(), Kind::Dir));
            });
            Some(Node::Dir(v))
        }
    }
}

fn fail(errno: i64) -> bool {
    crate::percpu::me().errno = errno as u64;
    false
}

fn may_manage() -> bool {
    // the kernel console (no process) may; a process needs the right
    crate::proc::current() == 0 || crate::isolation::calls::holds(Rights::MANAGE_GROUPS)
}

/// Whether a change in or below the group `g` is within the caller's window (V-06): with one that bounds
/// its rights as a whole only below `apps` and `cells`, the cells it builds – never a service's group.
fn in_reach(g: u16) -> bool {
    !(crate::cred::bounded()) || super::within(g, APPS) || super::within(g, CELLS)
}

/// `mkdir` in the tree: create a group. On `false` the error slot holds the reason.
pub fn mkdir(path: &str) -> bool {
    if !may_manage() {
        return fail(EPERM);
    }
    match resolve(path) {
        Some((parent, Some(_))) if !in_reach(parent) => fail(EPERM),
        Some((parent, Some(name))) => match crate::heap::kernel(|| super::create(parent, name, false)) {
            Ok(_) => true,
            Err(e) => fail(-e.errno()),
        },
        Some((_, None)) => fail(17),
        None => fail(2),
    }
}

/// `rmdir`/`unlink` in the tree: remove a group. On `false` the error slot holds the reason.
pub fn rmdir(path: &str) -> bool {
    if !may_manage() {
        return fail(EPERM);
    }
    match resolve(path) {
        Some((g, None)) if !in_reach(g) => fail(EPERM),
        Some((g, None)) => match super::remove(g) {
            Ok(()) => {
                super::tree::settle_now();
                true
            }
            Err(GroupError::Fixed) => fail(EBUSY),
            Err(e) => fail(-e.errno()),
        },
        Some((g, Some(file))) if file_text(g, file).is_some() => fail(EPERM),
        _ => fail(2),
    }
}

fn parse_limit(text: &str, suffixes: bool) -> Option<u64> {
    if text == "max" {
        return Some(NO_LIMIT);
    }
    let (digits, unit) = match text.as_bytes().last().map(|b| b.to_ascii_uppercase()) {
        Some(b'K') if suffixes => (&text[..text.len() - 1], 1u64 << 10),
        Some(b'M') if suffixes => (&text[..text.len() - 1], 1 << 20),
        Some(b'G') if suffixes => (&text[..text.len() - 1], 1 << 30),
        _ => (text, 1),
    };
    digits.parse::<u64>().ok()?.checked_mul(unit).filter(|&v| v != NO_LIMIT)
}

/// A write to a file of the tree. The caller has checked the right `MANAGE_GROUPS`.
/// `pid_of`: global number of a pid named in the writer's pid namespace.
/// `Err`: negative error number.
pub fn write(path: &str, text: &str, pid_of: &dyn Fn(u64) -> Option<u64>) -> Result<(), i64> {
    let (g, file) = match resolve(path) {
        Some((g, Some(f))) => (g, f),
        _ => return Err(-EINVAL),
    };
    let done = |r: Result<(), GroupError>| r.map_err(|e| e.errno());
    // (the slices `apps` and `cells` themselves are the system's: their limits are not the launcher's)
    if !in_reach(g) || g < super::FIXED && crate::cred::bounded() {
        return Err(-EPERM);
    }
    match file {
        "cpu.weight" => done(share::set_weight(g, parse_limit(text, false).ok_or(-EINVAL)?)),
        "cpu.max" => done(share::write_max(g, text)),
        "memory.max" => done(super::set_memory_max(g, parse_limit(text, true).ok_or(-EINVAL)?)),
        "memory.high" => done(high::set(g, parse_limit(text, true).ok_or(-EINVAL)?)),
        "pids.max" => done(super::set_pids_max(g, parse_limit(text, false).ok_or(-EINVAL)?)),
        // nobody puts itself (or a group it lives below) to sleep: it could never wake again
        "cgroup.freeze" if text == "1" && super::within(crate::syscall::with(|p| p.g.res).unwrap_or(ROOT), g) => Err(-EINVAL),
        "cgroup.freeze" => match text {
            "0" | "1" => done(super::freeze::set(g, text == "1")),
            _ => Err(-EINVAL),
        },
        "cgroup.kill" => {
            // the whole machine or a whole branch is never ended through a file
            if g < super::FIXED {
                return Err(-EINVAL);
            }
            match text {
                "1" => {
                    crate::proc::kill_resource_group(g);
                    Ok(())
                }
                _ => Err(-EINVAL),
            }
        }
        "cgroup.procs" => {
            // the units of the dynamic rules are the groups below `apps` and `cells`: no process
            // lives in those two or in the root itself
            if matches!(g, ROOT | APPS | CELLS) {
                return Err(-EBUSY);
            }
            let local: u64 = text.parse().map_err(|_| -EINVAL)?;
            let tgid = if local == 0 { crate::proc::current_group() } else { pid_of(local).ok_or(-ESRCH)? };
            if !crate::proc::group_in_reach(tgid) {
                return Err(-EPERM);
            }
            crate::proc::move_group(tgid, g)
        }
        f if file_text(g, f).is_some() => Err(-EACCES),
        _ => Err(-EINVAL),
    }
}

/// One line of [`table`] for the group `g`, then its children (depth first).
fn table_row(g: u16, s: &mut Text) {
    let u = super::usage(g);
    let max = super::memory_max(g);
    let max = if max == NO_LIMIT { String::from("max") } else { format!("{max}") };
    let _ = writeln!(s, "{} {} {max} {} {} {}", path_of(g), u.mem.0, u.mem.1, u.pids.0, super::pids_limit(g));
    let mut kids = Vec::new();
    super::for_children(g, |c| kids.push(c));
    for c in kids {
        table_row(c, s);
    }
}

/// The whole tree with the dynamic rules as text (`/proc/ultar/gruppen`, console command `gruppen`). `None`: no
/// memory for it.
///
/// Many small texts go into it, and a small object is never refused: in a full group they carried the reader over its
/// limit and ended it (`grenztest listen`). While it is put together they are the kernel's; the finished text is the
/// reader's and can be refused.
pub fn table() -> Option<String> {
    let whole = crate::heap::kernel(whole_table)?;
    let mut s = Text::new();
    let _ = s.write_str(&whole);
    s.done()
}

fn whole_table() -> Option<String> {
    let mib = |v: u64| v >> 10;
    let (lingering, lingering_bytes) = super::lingering();
    let mut s = Text::new();
    let _ = write!(
        s,
        "speicher gesamt {} KiB frei {} KiB\nreserve {} KiB kritisch {} KiB knapp {} KiB\nschutz system {} KiB session {} KiB\nnotvorrat benutzt {} beendet {} fehlfreigaben {}\nfehlfreigaben-orte{}\nreste {} gruppen {} bytes\nreste-liste{}\nstapeltabellen {} ausgelassen {}\ntlb-warten-abgelaufen {} tlb-unterbrechungen {}\ntlb-stand {}\nunterbrechungen{}\nkerne{}\nkern-jetzt {}\nweckungen {}\nereignisse{}\nsystemaufrufe {}\nsystemaufrufe-top{}\nteile{}\npoll-geweckt{}\ndreher{}\nepoll {}\nheap-zeit {}\nprozesstabelle {:?}\nheap {} {} {}\n",
        mib(crate::mem::total_bytes()),
        mib(crate::mem::free_bytes()),
        mib(crate::mem::reserve_bytes()),
        mib(super::policy::critical()),
        mib(super::policy::low()),
        mib(super::policy::protected(SYSTEM)),
        mib(super::policy::protected(SESSION)),
        crate::heap::emergency_uses(),
        crate::oom::kills(),
        crate::mem::bad_frees(),
        crate::mem::bad_free_text(),
        lingering,
        lingering_bytes,
        super::stats::lingering_text(),
        crate::paging::guard_tables().0,
        crate::paging::guard_tables().1,
        crate::apic::tlb_stats().0,
        crate::apic::tlb_stats().1,
        crate::apic::tlb_text(),
        crate::kernspeed::busiest(),
        crate::kernspeed::text(crate::apic::cpu_count().0 as usize),
        crate::kernspeed::now_text(),
        crate::kernspeed::wake_text(),
        crate::kernspeed::events_text(),
        crate::kernspeed::syscall_text(),
        crate::kernspeed::syscall_top(),
        crate::kernspeed::parts_text(),
        crate::kernspeed::wakers_text(),
        crate::kernspeed::spinners_text(),
        crate::kernspeed::epoll_text(),
        crate::kernspeed::alloc_text(),
        crate::proc::table_states(),
        crate::kernspeed::heap_text(),
        crate::kernspeed::heap_text(),
        crate::kernspeed::proc_text(),
    );
    let _ = s.write_str(&crate::mem::pieces_text());
    // pages shared by `fork` (paging/cow.rs): copied at a write, writes that found them alone, copied by `fork`
    let (copied, alone, at_once) = crate::paging::cow_counters();
    let _ = writeln!(s, "fork-seiten kopiert {copied} allein {alone} sofort {at_once}");
    let (back, times) = super::reclaim::counters();
    let _ = writeln!(s, "zurueckgeholt {back} bytes in {times} malen\ngruppe speicher grenze spitze prozesse grenze");
    table_row(ROOT, &mut s);
    s.done()
}
