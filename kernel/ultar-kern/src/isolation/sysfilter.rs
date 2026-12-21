//! System call filter per thread (security roadmap S4): an allowlist bitmap over the call numbers,
//! inherited by every child, kept by `execve`, only ever narrowed. The logic (bitmap, profiles,
//! "only narrower") is the host-tested crate `ultar-sysfilter`; here are the `prctl` options and the
//! refusal at the entry of a call.
//!
//! The check runs in `proc::on_syscall` inside the lookup of the calling thread it does anyway: one
//! bit test, no lock of its own. A refused call returns `EPERM` without reaching the dispatcher.
//! The filter belongs to the thread (as Linux seccomp): only the thread itself changes it, so a
//! running sibling never sees its filter change under it. Set-id bits of files are not honoured by
//! this kernel (`cred.rs`), so a filter cannot be used to trip a privileged program; no
//! `no_new_privs` is required.

use crate::syscall::{get, put, with};
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};
use ultar_sysfilter::{einengen, profil_anwenden, Filter, Profil, BYTES};

const EPERM: i64 = 1;
const EFAULT: i64 = 14;
const EINVAL: i64 = 22;

pub use ultar_sysfilter::{PR_ULTAR_SYSCALLS_GET, PR_ULTAR_SYSCALLS_LIMIT, PR_ULTAR_SYSCALLS_PROFILE};

/// Set `f` as the calling thread's filter.
fn install(f: Filter) -> i64 {
    let new = Arc::new(f);
    with(|p| p.sysfilter = Some(new)).map_or(-EPERM, |_| 0)
}

/// The `prctl` options of the filter; `None` for any other option.
pub fn prctl(option: u64, arg: u64) -> Option<i64> {
    Some(match option {
        PR_ULTAR_SYSCALLS_LIMIT => {
            let Some(raw) = get(arg, BYTES) else { return Some(-EFAULT) };
            let mut b = [0u8; BYTES];
            b.copy_from_slice(&raw);
            let old = with(|p| p.sysfilter.as_deref().copied()).flatten();
            match einengen(old.as_ref(), &Filter::aus_bytes(&b)) {
                Ok(f) => install(f),
                // a wider set than the current one: nothing changes
                Err(_) => -EPERM,
            }
        }
        PR_ULTAR_SYSCALLS_PROFILE => {
            let Some(profil) = Profil::aus_nummer(arg) else { return Some(-EINVAL) };
            let old = with(|p| p.sysfilter.as_deref().copied()).flatten();
            install(profil_anwenden(old.as_ref(), profil))
        }
        // the argument rules of `app` (ultar_sysfilter::argumente): 1 switches them on for good, 0 reads
        ultar_sysfilter::PR_ULTAR_SYSCALLS_ARGS => match arg {
            0 => with(|p| p.sysfilter_args as i64).unwrap_or(0),
            1 => with(|p| p.sysfilter_args = true).map_or(-EPERM, |_| 0),
            _ => -EINVAL,
        },
        PR_ULTAR_SYSCALLS_GET => {
            let now = with(|p| p.sysfilter.as_deref().copied()).flatten();
            if arg != 0 && !put(arg, &now.unwrap_or(Filter::ALLE).als_bytes()) {
                return Some(-EFAULT);
            }
            now.is_some() as i64
        }
        _ => return None,
    })
}

/// Whether the argument rules of the profile `app` refuse call `nr` with the arguments `a` for the calling
/// thread (only the few calls in `ultar_sysfilter::argumente::GEPRUEFT` look the thread up). A refusal is
/// counted and logged like a refused number.
pub fn args_refused(nr: u64, a: &[u64; 6]) -> bool {
    if !ultar_sysfilter::argumente::GEPRUEFT.contains(&nr) || ultar_sysfilter::argumente::erlaubt(nr, a) {
        return false;
    }
    let Some((pid, on)) = with(|p| (p.pid, p.sysfilter_args)) else { return false };
    if on {
        refused(pid, nr);
    }
    on
}

/// Whether thread `p` may make call `nr` (unfiltered: always).
#[inline(always)]
pub fn allowed(f: Option<&Arc<Filter>>, nr: u64) -> bool {
    f.is_none_or(|f| f.erlaubt(nr))
}

/// Refused calls since start and the last one: `/proc/ultar/sysfilter` (OFFEN-PLAN 7.13 (4)). Lines:
/// `verweigert <total>` and `letzter <nr>` (`-` before the first).
pub fn text() -> alloc::string::String {
    let last = LAST.load(Ordering::Relaxed);
    let last = if last == u64::MAX { alloc::string::String::from("-") } else { alloc::format!("{last}") };
    alloc::format!("verweigert {}\nletzter {last}\n", REFUSED.load(Ordering::Relaxed))
}

/// Number of the last refused call (`u64::MAX`: none yet).
static LAST: AtomicU64 = AtomicU64::new(u64::MAX);

/// Lines about refused calls: at most [`LOG_PER_SECOND`] per second, the rest only counted.
const LOG_PER_SECOND: u64 = 8;
/// Second of the current window (upper 32 bits) and the lines written in it (lower 32 bits).
static LOG_WINDOW: AtomicU64 = AtomicU64::new(0);
/// Refused calls since start (`/proc/ultar/sysfilter`, [`text`]; the log line names each).
static REFUSED: AtomicU64 = AtomicU64::new(0);

/// Note a refused call of thread `pid`; writes a kernel log line unless the limit of this second
/// is reached (only then is the name looked up).
pub fn refused(pid: u64, nr: u64) {
    let total = REFUSED.fetch_add(1, Ordering::Relaxed) + 1;
    LAST.store(nr, Ordering::Relaxed);
    let sec = crate::arch::uptime_ms() / 1000;
    let w = LOG_WINDOW
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |w| {
            if w >> 32 != sec {
                Some(sec << 32 | 1)
            } else if w & 0xffff_ffff < LOG_PER_SECOND {
                Some(w + 1)
            } else {
                None
            }
        })
        .is_ok();
    if w {
        let name = with(|p| p.name.clone()).unwrap_or_default();
        crate::kprintln!("[filter] {pid} {name}: Aufruf {nr} verweigert (EPERM, {total} insgesamt)");
    }
}
