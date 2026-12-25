//! Light sleep (docs/archiv/architecture/adr-wecken-und-ruhe.md, stage 3): a group stands still as a
//! whole – its threads keep their memory, their files and their connections, but get no processor –
//! and the kernel tells when data arrived on one of its connections, so that whoever put it to
//! sleep (the launcher) can let it go on.
//!
//! * `cgroup.freeze`: `1` holds the group and everything below it, `0` lets it go on. A thread that
//!   runs right now stops at its next timer tick; one inside a call finishes the call first.
//! * `ultar.wake`: `1` once a network socket or a connected Unix socket of a held process has
//!   something to read (looked at when the network or a socket reported anything, at most every
//!   100 ms). The same moment a `change` event of the subsystem `ultar-group` goes out to the
//!   listeners of device events, with `GROUP=<path>`. It is said once per sleep.
//!   The same when a connection that took nothing more from the program (its send queue was full, or it was
//!   still being set up) takes data again: an upload goes on instead of standing still until something
//!   arrives. And when an alarm of a held process is due: a sleep, a wait with a time limit or a timer
//!   (`timerfd`) that still had at least [`ALARM_MS`] to run when the group was put to sleep. Shorter
//!   waits are a program's housekeeping (a blinking cursor, a look every second): they end when the
//!   group goes on, else nothing would ever stay asleep.
//!
//! A held group can be ended (`cgroup.kill`) and moved like any other; signals wait until it goes on.

use super::{chain, GroupError, FIXED, MAX_GROUPS};
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};

const HELD: u8 = 1;
const WAITS: u8 = 2;
/// A wait that has at least this long to go when its group is put to sleep is an alarm (ms).
pub const ALARM_MS: u64 = 60_000;
/// Most connections of each held group that took no data to send at once, since it is held.
static FULL: [AtomicU32; MAX_GROUPS] = [const { AtomicU32::new(0) }; MAX_GROUPS];
/// When the first alarm of each held group is due (ms since start, 0: none), and the earliest of all.
static ALARM: [AtomicU64; MAX_GROUPS] = [const { AtomicU64::new(0) }; MAX_GROUPS];
static NEXT_ALARM: AtomicU64 = AtomicU64::new(u64::MAX);
/// The connections of held groups are looked at this often at most (ms).
const LOOK_MS: u64 = 100;

static BITS: [AtomicU8; MAX_GROUPS] = [const { AtomicU8::new(0) }; MAX_GROUPS];
/// Groups held right now (the scheduler asks nothing while this is 0).
static COUNT: AtomicU32 = AtomicU32::new(0);
static SEEN: AtomicU64 = AtomicU64::new(0);
static LOOKED: AtomicU64 = AtomicU64::new(0);

fn bits(g: u16) -> &'static AtomicU8 {
    &BITS[g as usize % MAX_GROUPS]
}

/// Holds group `g` or lets it go on. The fixed groups (the system itself) are never held.
pub fn set(g: u16, on: bool) -> Result<(), GroupError> {
    if g < FIXED {
        return Err(GroupError::Invalid);
    }
    let old = if on { bits(g).fetch_or(HELD, Ordering::Relaxed) } else { bits(g).swap(0, Ordering::Relaxed) };
    match (old & HELD != 0, on) {
        (false, true) => {
            COUNT.fetch_add(1, Ordering::Relaxed);
            ALARM[g as usize % MAX_GROUPS].store(0, Ordering::Relaxed);
            note_alarm(g);
            let socks = crate::heap::kernel(|| crate::proc::list::connections_in(g)).unwrap_or_default().0;
            FULL[g as usize % MAX_GROUPS].store(full(&socks), Ordering::Relaxed);
            // what waits in its connections already is told at the next look
            SEEN.store(u64::MAX, Ordering::Relaxed);
        }
        (true, false) => {
            COUNT.fetch_sub(1, Ordering::Relaxed);
            // its threads may be ready: the cores look now
            crate::apic::wake_waiters();
        }
        _ => {}
    }
    Ok(())
}

/// Whether `g` itself is held (`cgroup.freeze`).
pub fn own(g: u16) -> bool {
    bits(g).load(Ordering::Relaxed) & HELD != 0
}

/// Whether threads of `g` stand still: the group or one above it is held.
pub fn held(g: u16) -> bool {
    COUNT.load(Ordering::Relaxed) != 0 && chain(g).any(own)
}

/// Whether data waits on a connection of the held group `g`, one of them takes data again, or an alarm of it is
/// due (`ultar.wake`).
pub fn waits(g: u16) -> bool {
    bits(g).load(Ordering::Relaxed) & WAITS != 0
}

/// How many of the network sockets `socks` take no data to send now.
fn full(socks: &[alloc::sync::Arc<crate::socket::Handle>]) -> u32 {
    socks.iter().filter(|s| !crate::socket::takes_segment(s.0)).count() as u32
}

/// Notes when the first alarm of the held group `g` is due. At the start of the sleep, and once more at the
/// first look: a thread that was in a call then may have begun its wait since.
fn note_alarm(g: u16) {
    let from = crate::arch::uptime_ms() + ALARM_MS;
    let Some(due) = crate::proc::alarms::first_in(g, from) else { return };
    let slot = &ALARM[g as usize % MAX_GROUPS];
    let old = slot.load(Ordering::Relaxed);
    if old == 0 || due < old {
        slot.store(due, Ordering::Relaxed);
        NEXT_ALARM.fetch_min(due, Ordering::Relaxed);
    }
}

/// Whether the alarm of `g` is due.
fn rings(g: u16, now: u64) -> bool {
    let due = ALARM[g as usize % MAX_GROUPS].load(Ordering::Relaxed);
    due != 0 && now >= due
}

/// Looks whether data arrived for a held group and tells it. Called from the scheduler loop with no
/// lock held; does nothing while no group is held or no event was reported at all (`waitkey::any`).
pub fn look() {
    if COUNT.load(Ordering::Relaxed) == 0 {
        return;
    }
    let (gen, now) = (crate::waitkey::any(), crate::arch::uptime_ms());
    let last = LOOKED.load(Ordering::Relaxed);
    let alarm = now >= NEXT_ALARM.load(Ordering::Relaxed);
    if (gen == SEEN.load(Ordering::Relaxed) && !alarm) || now.saturating_sub(last) < LOOK_MS {
        return;
    }
    // one core looks
    if LOOKED.compare_exchange(last, now.max(1), Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    let first = SEEN.swap(gen, Ordering::Relaxed) == u64::MAX;
    // (found again below: the groups whose alarm is still to come)
    NEXT_ALARM.store(u64::MAX, Ordering::Relaxed);
    for g in FIXED..MAX_GROUPS as u16 {
        if bits(g).load(Ordering::Relaxed) != HELD {
            continue;
        }
        if first {
            note_alarm(g);
        }
        let due = ALARM[g as usize % MAX_GROUPS].load(Ordering::Relaxed);
        if due != 0 && !rings(g, now) {
            NEXT_ALARM.fetch_min(due, Ordering::Relaxed);
        }
        let Some((socks, pipes)) = crate::heap::kernel(|| crate::proc::list::connections_in(g)) else {
            // no memory for the lists: once more at the next look
            SEEN.store(u64::MAX, Ordering::Relaxed);
            continue;
        };
        // a connection that was full takes data again
        let now_full = full(&socks);
        let sends = now_full < FULL[g as usize % MAX_GROUPS].fetch_max(now_full, Ordering::Relaxed);
        let data = sends || rings(g, now) || socks.iter().any(|s| crate::socket::readiness(s.0).0) || pipes.iter().any(|p| !p.buf.lock().is_empty() || p.write_closed());
        crate::heap::kernel(|| drop((socks, pipes)));
        if data && bits(g).fetch_or(WAITS, Ordering::Relaxed) == HELD {
            let path = super::files::path_of(g);
            crate::devices::events::emit("change", &alloc::format!("/kernel/ultar/group{path}"), "ultar-group", &[("GROUP", path.clone()), ("WAKE", alloc::string::String::from("1"))]);
        }
    }
}
