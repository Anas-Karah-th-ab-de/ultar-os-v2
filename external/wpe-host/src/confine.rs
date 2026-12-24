//! What the host gives up before WebKit starts its first thread and its processes. The kernel
//! of the TV box (Android's Linux 3.10) gives a process without privileges no cell – it has no
//! user namespaces –, so the host confines itself with what such a kernel has:
//!
//! * it does not run as root: the browser starts it under the user id of the browser app;
//! * no new privileges (`PR_SET_NO_NEW_PRIVS`): no program started from here gains any;
//! * the system call filter of `ultar_sys::seccomp`, where the kernel has seccomp filters;
//! * when memory runs out, the kernel ends it first ([`OOM_SCORE`]): the box has 1 GB and no
//!   memory cgroups, so a page must never take a service of the box with it.
//!
//! All of it holds for WebKit's own processes too: they are started from here. What stays
//! open is named in `docs/archiv/integration/wpe-engine.md`.

use std::fmt;

/// How far the host confined itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confined {
    /// No new privileges, and the kernel filters the system calls.
    Filtered,
    /// No new privileges; this kernel has no seccomp filters.
    Unfiltered,
}

impl fmt::Display for Confined {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Filtered => "confined: no new privileges, system calls filtered",
            Self::Unfiltered => {
                "confined: no new privileges; this kernel has no seccomp filters, \
                 system calls are not filtered"
            }
        })
    }
}

/// Why root is refused.
const ROOT: &str = "the web engine does not run as root (the browser starts it under the user id \
                    of the browser app)";

/// How readily the kernel ends the host and WebKit's processes when memory runs out (`1000` is
/// first of all): above every service and the browser itself, which stay at their own value
/// and show the pages with the reader engine once the full engine is gone. Android's
/// low-memory killer on the box reads the same value and ends such processes already while a
/// little memory is left.
pub const OOM_SCORE: i16 = 900;

/// Marks the host to be ended first when memory runs out; WebKit's processes inherit it. A
/// failure is reported, not fatal: the host still runs, only without the mark.
pub fn end_first() -> Result<(), String> {
    ultar_sys::raise_oom_score(OOM_SCORE)
        .map(|_| ())
        .map_err(|e| format!("not marked to be ended first: {e}"))
}

/// Pages are never rendered as root, whoever asks.
pub fn refuse_root(euid: u32) -> Result<(), String> {
    if euid == 0 {
        return Err(ROOT.into());
    }
    Ok(())
}

/// Confines this thread and everything it starts from now on; called before the first thread
/// and the first process exist. An error leaves the host as it was, and it must not go on.
pub fn confine() -> Result<Confined, String> {
    refuse_root(ultar_sys::euid())?;
    ultar_sys::set_no_new_privileges().map_err(|e| format!("no new privileges: {e}"))?;
    match ultar_sys::seccomp::refuse_dangerous_calls() {
        Ok(true) => Ok(Confined::Filtered),
        Ok(false) => Ok(Confined::Unfiltered),
        Err(e) => Err(format!("system call filter: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_is_refused_and_every_other_user_goes_on() {
        assert!(refuse_root(0).is_err());
        assert_eq!(refuse_root(1), Ok(()));
        assert_eq!(refuse_root(10_123), Ok(()));
    }

    #[test]
    fn the_host_is_marked_to_be_ended_first() {
        assert_eq!(end_first(), Ok(()));
        assert!(ultar_sys::raise_oom_score(0).unwrap() >= OOM_SCORE);
    }

    #[test]
    fn the_host_is_confined_or_does_not_run() {
        // the filter stays on the thread that installs it: a thread of its own
        let answer = std::thread::spawn(confine).join().unwrap();
        if ultar_sys::euid() == 0 {
            assert!(answer.unwrap_err().contains("root"));
            return;
        }
        let wanted = if ultar_sys::seccomp::available() {
            Confined::Filtered
        } else {
            Confined::Unfiltered
        };
        assert_eq!(answer, Ok(wanted));
    }
}
