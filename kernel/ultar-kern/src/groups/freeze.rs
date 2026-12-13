//! Light sleep (docs/architecture/adr-wecken-und-ruhe.md, stage 3): a group stands still as a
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
//!
//! A held group can be ended (`cgroup.kill`) and moved like any other; signals wait until it goes on.

use super::{chain, GroupError, FIXED, MAX_GROUPS};
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};

const HELD: u8 = 1;
const WAITS: u8 = 2;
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
    let old = if on {
        bits(g).fetch_or(HELD, Ordering::Relaxed)
    } else {
        bits(g).swap(0, Ordering::Relaxed)
    };
    match (old & HELD != 0, on) {
        (false, true) => {
            COUNT.fetch_add(1, Ordering::Relaxed);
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

/// Whether data waits on a connection of the held group `g` (`ultar.wake`).
pub fn waits(g: u16) -> bool {
    bits(g).load(Ordering::Relaxed) & WAITS != 0
}

/// Looks whether data arrived for a held group and tells it. Called from the scheduler loop with no
/// lock held; does nothing while no group is held or no event was reported at all (`waitkey::any`).
pub fn look() {
    if COUNT.load(Ordering::Relaxed) == 0 {
        return;
    }
    let (gen, now) = (crate::waitkey::any(), crate::arch::uptime_ms());
    let last = LOOKED.load(Ordering::Relaxed);
    if gen == SEEN.load(Ordering::Relaxed) || now.saturating_sub(last) < LOOK_MS {
        return;
    }
    // one core looks
    if LOOKED
        .compare_exchange(last, now.max(1), Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    SEEN.store(gen, Ordering::Relaxed);
    for g in FIXED..MAX_GROUPS as u16 {
        if bits(g).load(Ordering::Relaxed) != HELD {
            continue;
        }
        let (socks, pipes) = crate::heap::kernel(|| crate::proc::connections_in(g));
        let data = socks.iter().any(|s| crate::socket::readiness(s.0).0)
            || pipes
                .iter()
                .any(|p| !p.buf.lock().is_empty() || p.write_closed());
        crate::heap::kernel(|| drop((socks, pipes)));
        if data && bits(g).fetch_or(WAITS, Ordering::Relaxed) == HELD {
            let path = super::files::path_of(g);
            crate::devices::events::emit(
                "change",
                &alloc::format!("/kernel/ultar/group{path}"),
                "ultar-group",
                &[
                    ("GROUP", path.clone()),
                    ("WAKE", alloc::string::String::from("1")),
                ],
            );
        }
    }
}
