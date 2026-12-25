//! Counters of a group as the file views and the log read them.

use super::{chain, slot, DYING, FIXED, MAX_GROUPS};
use core::sync::atomic::{AtomicU64, Ordering};

/// Snapshot of a group's counters for the file views.
pub struct Usage {
    /// Bytes charged now / highest value seen.
    pub mem: (u64, u64),
    /// Threads now / highest value seen.
    pub pids: (u64, u64),
    /// Refusals by `memory.max`, kills for lack of memory, refusals by `pids.max`.
    pub events: [u64; 3],
}

/// Counters of `g`.
pub fn usage(g: u16) -> Usage {
    let s = slot(g);
    let l = |a: &AtomicU64| a.load(Ordering::Relaxed);
    Usage { mem: (l(&s.mem), l(&s.mem_peak)), pids: (l(&s.pids), l(&s.pids_peak)), events: [l(&s.events[0]), l(&s.events[1]), l(&s.events[2])] }
}

/// Memory as a process of group `g` may count on it (`/proc/meminfo` inside a cell): the tightest
/// `memory.max` on the way up bounds the total, what that group may still take bounds what is free.
pub fn view(g: u16, total: u64, free: u64) -> (u64, u64) {
    let mut out = (total, free);
    for x in chain(g) {
        let (max, used) = (slot(x).mem_max.load(Ordering::Relaxed), slot(x).mem.load(Ordering::Relaxed));
        if max != super::NO_LIMIT {
            out = (out.0.min(max), out.1.min(max.saturating_sub(used)));
        }
    }
    out
}

/// Note that the kernel ended processes of `g` for lack of memory.
pub fn count_kill(g: u16) {
    for x in chain(g) {
        slot(x).events[1].fetch_add(1, Ordering::Relaxed);
    }
}

/// Removed groups that still have memory charged (objects that outlived their processes), with the
/// sum of those bytes. Both are 0 when nothing leaked.
pub fn lingering() -> (u64, u64) {
    let mut out = (0, 0);
    for g in FIXED..MAX_GROUPS as u16 {
        let s = slot(g);
        // a slot that holds nothing any more is given back here at the latest
        super::release_if_done(g);
        if s.state.load(Ordering::SeqCst) == DYING {
            out.0 += 1;
            out.1 += s.mem.load(Ordering::Relaxed);
        }
    }
    out
}

/// The removed groups that still hold something, at most four, each as ` g<slot> <name> eltern
/// <parent> speicher <bytes> threads <all> eigene <own>` (one line of `/proc/ultar/gruppen`): which
/// count keeps a group from being given back (GRENZTEST on the Beelink, OFFEN-PLAN 3.24).
pub fn lingering_text() -> alloc::string::String {
    use core::fmt::Write;
    let mut out = alloc::string::String::new();
    let mut shown = 0;
    for g in FIXED..MAX_GROUPS as u16 {
        let s = slot(g);
        if s.state.load(Ordering::SeqCst) != DYING {
            continue;
        }
        if shown == 4 {
            out.push_str(" ...");
            break;
        }
        shown += 1;
        let mut name = [0u8; super::MAX_NAME];
        let n = super::tree::name(g, &mut name);
        let _ = write!(
            out,
            " g{g} {} eltern {} speicher {} threads {} eigene {}",
            core::str::from_utf8(&name[..n]).unwrap_or("?"),
            s.parent.load(Ordering::Relaxed),
            s.mem.load(Ordering::SeqCst),
            s.pids.load(Ordering::SeqCst),
            s.own.load(Ordering::SeqCst)
        );
        // what it still holds: size and the first words of each object (`k` = a kernel address)
        let (objects, found) = crate::heap::objects_of(g);
        for (size, words) in &objects[..found] {
            let _ = write!(out, " objekt {size}:");
            for w in words {
                if *w == u64::MAX {
                    out.push_str(" k");
                } else {
                    let _ = write!(out, " {w:x}");
                }
            }
        }
    }
    out
}

/// A thread of group `g` had a processor for `ran` time stamp ticks, `sys` of them inside the
/// kernel: counted in the group and every ancestor. Called by the scheduler under the process
/// table's lock; takes no lock itself.
pub fn cpu_ran(g: u16, ran: u64, sys: u64) {
    for x in chain(g) {
        slot(x).cpu[0].fetch_add(ran, Ordering::Relaxed);
        slot(x).cpu[1].fetch_add(sys, Ordering::Relaxed);
    }
}

/// Processor time of `g` with its descendants since the group exists, in microseconds: all of
/// it, and the part inside the kernel (never more than all of it). A process counts from the
/// moment it is in the group, as under Linux; what it used before stays with its old group.
pub fn cpu(g: u16) -> (u64, u64) {
    let s = slot(g);
    let all = crate::acct::ns(s.cpu[0].load(Ordering::Relaxed)) / 1000;
    (all, (crate::acct::ns(s.cpu[1].load(Ordering::Relaxed)) / 1000).min(all))
}

/// The disks read `io[0]` and wrote `io[1]` bytes for a thread of group `g`: counted in the group and
/// every ancestor, as [`cpu_ran`].
pub fn disk_moved(g: u16, io: [u64; 2]) {
    for x in chain(g) {
        slot(x).disk[0].fetch_add(io[0], Ordering::Relaxed);
        slot(x).disk[1].fetch_add(io[1], Ordering::Relaxed);
    }
}

/// Bytes the disks read and wrote for `g` with its descendants since the group exists.
pub fn disk(g: u16) -> [u64; 2] {
    [&slot(g).disk[0], &slot(g).disk[1]].map(|bytes| bytes.load(Ordering::Relaxed))
}
