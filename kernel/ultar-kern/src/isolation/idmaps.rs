//! User namespaces at the kernel's door ([`super::userns`]): the ids a program names and is shown,
//! who may make a namespace, enter one and write its maps (`/proc/<pid>/uid_map`, `gid_map`,
//! `setgroups`).

use super::rights::Rights;
use super::userns::{self, Kind, UserNs, NOBODY};
use super::Isolation;
use crate::cred::IdWindow;
use crate::proc::{self, Proc, PROCS};
use crate::syscall::with;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

const EPERM: i64 = 1;
const ESRCH: i64 = 3;
const EINVAL: i64 = 22;
/// "Leave unchanged" in the calls that change ids and owners: no id, in every namespace.
const KEEP: u32 = u32::MAX;

/// The caller's namespace (`None`: the initial one).
fn mine() -> Option<Arc<UserNs>> {
    with(|p| p.g.iso.userns.clone()).flatten()
}

/// The user and group id the caller is shown for `uid` and `gid` (`stat`, `/proc`).
pub fn shown(uid: u32, gid: u32) -> (u32, u32) {
    shown_in(mine().as_ref(), uid, gid)
}

/// The same for a process in namespace `ns`.
pub fn shown_in(ns: Option<&Arc<UserNs>>, uid: u32, gid: u32) -> (u32, u32) {
    ns.map_or((uid, gid), |n| (n.shown(Kind::User, uid), n.shown(Kind::Group, gid)))
}

/// The ids the caller means by `uid` and `gid`; `None`: its namespace has no such id (`EINVAL`).
pub fn named(uid: u32, gid: u32) -> Option<(u32, u32)> {
    named_in(mine().as_ref(), uid, gid)
}

/// The same for a process in namespace `ns`.
pub fn named_in(ns: Option<&Arc<UserNs>>, uid: u32, gid: u32) -> Option<(u32, u32)> {
    let id = |kind, id| if id == KEEP { Some(id) } else { ns.map_or(Some(id), |n| n.named(kind, id)) };
    Some((id(Kind::User, uid)?, id(Kind::Group, gid)?))
}

/// Each of `ids` as the caller is shown it.
pub fn show_all(kind: Kind, ids: &mut [u32]) {
    if let Some(n) = mine() {
        ids.iter_mut().for_each(|i| *i = n.shown(kind, *i));
    }
}

/// Each of `ids` as the caller means it; `false`: one of them does not exist for it.
pub fn name_all(kind: Kind, ids: &mut [u32]) -> bool {
    let Some(n) = mine() else { return true };
    ids.iter_mut().filter(|i| **i != KEEP).all(|i| n.named(kind, *i).map(|k| *i = k).is_some())
}

/// How the caller is shown user ids, for a table that is read under another lock.
pub fn user_names() -> impl Fn(u32) -> u32 {
    let ns = mine();
    move |uid| ns.as_ref().map_or(uid, |n| n.shown(Kind::User, uid))
}

/// Whether the caller's namespace forbids `setgroups`.
pub fn setgroups_denied() -> bool {
    mine().is_some_and(|n| n.setgroups_denied())
}

/// A namespace inside the one of `iso` for a process that may make one: with the right `SET_ID`,
/// under an id the outer namespace has a name for, and at the first level only where the id window
/// allows a root inside.
pub fn make(iso: &Isolation) -> Result<Arc<UserNs>, i64> {
    let me = iso.outward_cred();
    let outer = iso.userns.as_ref();
    let nobody = outer.is_some_and(|n| n.shown(Kind::User, me.euid()) == NOBODY || n.shown(Kind::Group, me.egid()) == NOBODY);
    let window = outer.is_none() && iso.ids.is_some_and(|w| !w.root_in_cell);
    if !iso.rights.has(Rights::SET_ID) || nobody || window {
        return Err(-EPERM);
    }
    // (shared by processes of several groups: it belongs to the kernel)
    crate::heap::kernel(|| UserNs::child(outer, me.euid()))
}

/// `setns` into `ns`: only further inside, only into one its own user made, with the right
/// `SET_ID`. The caller's reach shrinks to the namespace's maps.
pub fn enter(iso: &mut Isolation, ns: Option<Arc<UserNs>>) -> i64 {
    let Some(ns) = ns.filter(|n| n.below(iso.userns.as_ref())) else { return -EINVAL };
    if !iso.rights.has(Rights::SET_ID) || ns.owner != iso.outward_cred().euid() {
        return -EPERM;
    }
    if let Some((lo, hi)) = ns.range() {
        narrow(iso, lo, hi);
    }
    iso.userns = Some(ns);
    0
}

/// The id window of a process in a namespace whose map reaches `lo..=hi`: never wider than before.
fn narrow(iso: &mut Isolation, lo: u32, hi: u32) {
    iso.ids = Some(match iso.ids {
        Some(w) => w.narrowed(lo, hi),
        None => IdWindow::for_userns(lo, hi, iso.cred),
    });
}

/// The process the caller calls `pid` (`self`, or a number of its pid namespace).
fn find<'a>(ps: &'a [Box<Proc>], me: &'a Proc, pid: &str) -> Option<&'a Proc> {
    if pid == "self" {
        return Some(me);
    }
    let n = pid.parse::<u64>().ok()?;
    ps.iter().find(|p| p.pid == p.tgid && me.link.ns().local(p.pid) == Some(n)).map(|p| &**p)
}

/// The namespace the caller may write to through `/proc/<pid>/…`: its own, or the one it made for
/// process `pid` and stands right outside of.
fn writable(ps: &[Box<Proc>], pid: &str) -> Option<Arc<UserNs>> {
    let id = proc::current();
    let me = ps.iter().find(|p| p.pid == id)?;
    let ns = find(ps, me, pid)?.g.iso.userns.as_ref()?;
    let iso = &me.g.iso;
    let outside = match (iso.userns.as_ref(), ns.parent()) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    };
    let inside = iso.userns.as_ref().is_some_and(|m| Arc::ptr_eq(m, ns));
    let made = outside && iso.outward_cred().euid() == ns.owner && iso.rights.has(Rights::SET_ID);
    (inside || made).then(|| ns.clone())
}

/// Whether the caller may open `/proc/<pid>/uid_map|gid_map|setgroups` for writing.
pub fn may_write_map(pid: &str) -> bool {
    writable(&PROCS.lock(), pid).is_some()
}

/// A write to `/proc/<pid>/uid_map`, `gid_map` or `setgroups`.
pub fn write_map(pid: &str, file: &str, text: &str) -> Result<(), i64> {
    let mut ps = PROCS.lock();
    let ns = writable(&ps, pid).ok_or(-EPERM)?;
    if file == "setgroups" {
        return ns.write_setgroups(text);
    }
    let id = proc::current();
    let me = ps.iter().find(|p| p.pid == id).ok_or(-ESRCH)?;
    let cred = me.g.iso.cred;
    let (kind, own): (Kind, Vec<u32>) = match file {
        "uid_map" => (Kind::User, cred.uid.to_vec()),
        _ => (Kind::Group, cred.gid.iter().chain(cred.groups()).copied().collect()),
    };
    let window = me.g.iso.ids.map(|w| (w.lo, w.hi));
    let (lo, hi) = crate::heap::kernel(|| ns.write(kind, text, &own, window))?;
    for p in ps.iter_mut() {
        if p.g.iso.userns.as_ref().is_some_and(|n| Arc::ptr_eq(n, &ns)) {
            narrow(&mut p.g.iso, lo, hi);
        }
    }
    Ok(())
}

/// The text of `/proc/<pid>/uid_map|gid_map|setgroups` of the group `global`, as the caller reads
/// it.
pub fn map_text(global: u64, file: &str) -> Option<String> {
    let ps = PROCS.lock();
    let id = proc::current();
    let reader = ps.iter().find(|p| p.pid == id).and_then(|p| p.g.iso.userns.clone());
    let ns = ps.iter().find(|p| p.pid == global)?.g.iso.userns.clone();
    let map = |kind| ns.as_ref().map_or_else(userns::identity, |n| n.text(kind, reader.as_ref()));
    Some(match file {
        "uid_map" => map(Kind::User),
        "gid_map" => map(Kind::Group),
        _ => String::from(if ns.as_ref().is_some_and(|n| n.setgroups_denied()) { "deny\n" } else { "allow\n" }),
    })
}
