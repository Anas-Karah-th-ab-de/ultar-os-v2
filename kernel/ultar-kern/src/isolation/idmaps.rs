//! `/proc/<pid>/uid_map`, `gid_map` and `setgroups` of a user namespace: who may write them, the write
//! and the text. The rule itself is pure and stands in [`super::userns`].

use super::userns;
use crate::proc::{self, PROCS};
use crate::syscall::with;
use alloc::string::String;
use alloc::vec::Vec;

const EPERM: i64 = 1;
const ESRCH: i64 = 3;

/// Whether the caller may open `/proc/<pid>/uid_map|gid_map|setgroups` for writing: its own process
/// (`pid` as its pid namespace counts, or `self`) in a user namespace of its own.
pub fn may_write_map(pid: &str) -> bool {
    let own = proc::current_group();
    let mine = pid == "self" || proc::infos().into_iter().any(|i| i.global == own && pid.parse() == Ok(i.pid));
    mine && with(|p| p.g.iso.userns.is_some()).unwrap_or(false)
}

/// A write to the caller's `uid_map`, `gid_map` or `setgroups` (`userns.rs`).
pub fn write_map(pid: &str, file: &str, text: &str) -> Result<(), i64> {
    if !may_write_map(pid) {
        return Err(-EPERM);
    }
    with(|p| {
        let iso = &mut p.g.iso;
        let Some(ns) = iso.userns.as_mut() else { return Err(-EPERM) };
        if file == "setgroups" {
            return match text.trim() {
                "deny" => {
                    ns.setgroups_deny = true;
                    Ok(())
                }
                "allow" if !ns.setgroups_deny => Ok(()),
                _ => Err(-EPERM),
            };
        }
        let users = file == "uid_map";
        if (users && ns.uid.is_some()) || (!users && ns.gid.is_some()) {
            return Err(-EPERM);
        }
        let map = userns::parse(text)?;
        let cred = iso.cred;
        let own: Vec<u32> = if users { cred.uid.to_vec() } else { cred.gid.iter().copied().chain(cred.groups().iter().copied()).collect() };
        let (lo, hi, root) = userns::check(&map, &own, iso.ids.map(|w| (w.lo, w.hi)))?;
        iso.ids = Some(match iso.ids {
            // only narrower; root_in_cell only where the window had it already (unshare checked it)
            Some(w) => w.narrowed(lo, hi),
            None => crate::cred::IdWindow::for_userns(lo, hi, cred, root),
        });
        if users {
            ns.uid = Some(map);
        } else {
            ns.gid = Some(map);
        }
        Ok(())
    })
    .unwrap_or(Err(-ESRCH))
}

/// The text of `/proc/<pid>/uid_map|gid_map|setgroups` of the group `global`.
pub fn map_text(global: u64, file: &str) -> Option<String> {
    let ps = PROCS.lock();
    let p = ps.iter().find(|p| p.pid == global)?;
    let ns = p.g.iso.userns.as_ref();
    Some(match file {
        "uid_map" => userns::text(ns.and_then(|n| n.uid.as_deref())),
        "gid_map" => userns::text(ns.and_then(|n| n.gid.as_deref())),
        _ => String::from(if ns.is_some_and(|n| n.setgroups_deny) { "deny\n" } else { "allow\n" }),
    })
}
