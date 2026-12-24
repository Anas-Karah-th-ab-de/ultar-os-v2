//! User and group ids of a process, Linux-compatible: real, effective and saved user id and group
//! id, and supplementary groups. Inherited by `fork` and kept across `execve` (set-id bits of files
//! are not honoured). Programs started by the kernel are root (all ids 0), as before.
//!
//! Ids only *name* a process – to the file permission checks (`perm.rs`) and to the peer of a Unix
//! socket (`SO_PEERCRED`). What a process may do beyond its files is decided by its rights
//! (`isolation/rights.rs`): changing ids freely needs the right `SET_ID`; without it a process can
//! only move between the ids it already has, exactly as an unprivileged process on Linux.
//!
//! The ids here are those of the initial user namespace. What a program in another one names and is
//! shown is translated in [`call`] (`isolation/idmaps.rs`).

use crate::isolation::idmaps;
use crate::isolation::rights::Rights;
use crate::isolation::userns::Kind;
use crate::syscall::with;

/// Most supplementary groups of one process (the bus broker is a member of one group per
/// service with a socket: 33 with the camera service, 02.12.2026).
pub const MAX_GROUPS: usize = 48;
/// "Leave unchanged" in `setreuid`/`setresuid` and never a valid id.
const KEEP: u32 = u32::MAX;
const EPERM: i64 = 1;
const EFAULT: i64 = 14;
const EINVAL: i64 = 22;

/// The ids of one thread group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cred {
    /// Real, effective, saved user id.
    pub uid: [u32; 3],
    /// Real, effective, saved group id.
    pub gid: [u32; 3],
    groups: [u32; MAX_GROUPS],
    ngroups: usize,
}

impl Cred {
    /// Root: what every program started by the kernel has.
    pub const ROOT: Cred = Cred { uid: [0; 3], gid: [0; 3], groups: [0; MAX_GROUPS], ngroups: 0 };

    /// Effective user id.
    pub fn euid(&self) -> u32 {
        self.uid[1]
    }

    /// Effective group id.
    pub fn egid(&self) -> u32 {
        self.gid[1]
    }

    /// Supplementary groups.
    pub fn groups(&self) -> &[u32] {
        &self.groups[..self.ngroups]
    }

    /// Whether `gid` is the effective group or one of the supplementary groups.
    pub fn in_group(&self, gid: u32) -> bool {
        self.egid() == gid || self.groups().contains(&gid)
    }
}

/// `set*id` with one argument: privileged sets all three, otherwise only the effective id, to the
/// real or saved one.
fn set_one(ids: &mut [u32; 3], id: u32, privileged: bool) -> i64 {
    if id == KEEP {
        return -EINVAL;
    }
    if privileged {
        *ids = [id; 3];
    } else if id == ids[0] || id == ids[2] {
        ids[1] = id;
    } else {
        return -EPERM;
    }
    0
}

/// `setre*id`: unprivileged, the real id may become the real or effective one, the effective id any
/// of the three. The saved id follows the effective one when the real id is set or the effective id
/// becomes something other than the old real id.
fn set_two(ids: &mut [u32; 3], real: u32, effective: u32, privileged: bool) -> i64 {
    let old = *ids;
    let real_ok = real == KEEP || privileged || real == old[0] || real == old[1];
    let effective_ok = effective == KEEP || privileged || old.contains(&effective);
    if !real_ok || !effective_ok {
        return -EPERM;
    }
    if real != KEEP {
        ids[0] = real;
    }
    if effective != KEEP {
        ids[1] = effective;
    }
    if real != KEEP || effective != KEEP && effective != old[0] {
        ids[2] = ids[1];
    }
    0
}

/// `setres*id`: unprivileged, each new id must be one of the three current ones.
fn set_three(ids: &mut [u32; 3], new: [u32; 3], privileged: bool) -> i64 {
    let old = *ids;
    if !privileged && new.iter().any(|&n| n != KEEP && !old.contains(&n)) {
        return -EPERM;
    }
    for (slot, n) in ids.iter_mut().zip(new) {
        if n != KEEP {
            *slot = n;
        }
    }
    0
}

/// The id window of a process (SECURITY-AUDIT V-06): which ids the right `SET_ID` may still give out.
/// Without a window the right reaches every id, root included; a service that builds cells for apps
/// (the launcher) gets the window of the app ids, so even a taken-over launcher cannot become root or
/// give an app a system id. Ids the process held when the window was set stay allowed (it may go back
/// to them). Set by `prctl(PR_ULTAR_ID_WINDOW)`, inherited by children, kept across `execve`; it only
/// ever narrows. The same window bounds the right `KILL_ANY` (isolation/signals.rs) and the credentials
/// a process may claim on a Unix socket (scm.rs).
///
/// `root_in_cell` (set only together with a new window, `PR_ULTAR_ID_WINDOW_CELL_ROOT`): id 0 is inside
/// the window too, but only while the process sits in a confined view (a cell). For a service that
/// installs packages as root of its cells (`ultar-foreign`, SA-3 N-01): taken over, it can neither
/// become a person or another service nor root of the host tree.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IdWindow {
    pub lo: u32,
    pub hi: u32,
    /// the ids held when the window was first set
    base: Cred,
    /// id 0 inside a confined view (see above)
    pub root_in_cell: bool,
    /// The window bounds the right `FILE_ADMIN` as a whole, not only what it hands out (`perm.rs`
    /// `admin_reaches`): entries of the users in the window, device nodes and the run directory. Set for
    /// the developer access the kernel starts (SECURITY-AUDIT V-15, SA-3b): taken over before the login,
    /// it reads and writes no file of root, a person, an app or another service. It bounds two more
    /// rights (V-06): `MANAGE_GROUPS` reaches only the groups below `apps` and `cells` and the processes of the window's
    /// users ([`reaches`]), and `MOUNT` changes nothing in the initial mount namespace, only in the process's own.
    pub files: bool,
}

impl IdWindow {
    /// The window a user namespace's maps make (`isolation/userns.rs`): `[lo, hi]` from the ids
    /// `base`. Never a root in a cell: id 0 inside is another id here. `FILE_ADMIN` is not bounded
    /// by it.
    pub fn for_userns(lo: u32, hi: u32, base: Cred) -> IdWindow {
        IdWindow { lo, hi, base, root_in_cell: false, files: false }
    }

    /// This window narrowed to `[lo, hi]` (never wider, the other fields as they are).
    pub fn narrowed(self, lo: u32, hi: u32) -> IdWindow {
        IdWindow { lo: self.lo.max(lo), hi: self.hi.min(hi), ..self }
    }

    /// A window for a process the kernel starts with the ids `base` (start.rs: the SSH listener).
    pub fn new(lo: u32, hi: u32, base: Cred) -> IdWindow {
        IdWindow { lo, hi, base, root_in_cell: false, files: true }
    }
}

/// `prctl` option: narrow the id window to `[arg & 0xffff_ffff, arg >> 32]`.
pub const PR_ULTAR_ID_WINDOW: u64 = 0x554c_5208;
/// `prctl` option: the id window as `lo | hi << 32`; `ENODATA` without one.
pub const PR_ULTAR_ID_WINDOW_GET: u64 = 0x554c_5209;
const ENODATA: i64 = 61;

/// The id a cell's root has wherever it is not root: outside the mounts that are the cell's own, on
/// sockets, towards other processes (Linux shows an id without a mapping as this overflow id).
pub const NOBODY: u32 = 65534;

impl Cred {
    /// These ids with user id 0 (`users`) and group id 0 (`groups`) replaced by [`NOBODY`].
    fn without_root(mut self, users: bool, groups: bool) -> Cred {
        if users {
            self.uid.iter_mut().filter(|u| **u == 0).for_each(|u| *u = NOBODY);
        }
        if groups {
            self.gid.iter_mut().filter(|g| **g == 0).for_each(|g| *g = NOBODY);
            self.groups[..self.ngroups].iter_mut().filter(|g| **g == 0).for_each(|g| *g = NOBODY);
        }
        self
    }
}

/// The ids a process with ids `cred` and window `w` has outside its own cells. Id 0 reached through
/// `root_in_cell` is root of the cell's own mounts only (SA-3b N-10): everywhere else – a file of the
/// host tree, the peer credentials of a socket, the limits of another process – it counts as
/// [`NOBODY`]. Ids the process held when the window was set stay what they are.
pub fn outward(cred: Cred, w: Option<&IdWindow>) -> Cred {
    match w {
        Some(w) if w.root_in_cell => cred.without_root(!w.base.uid.contains(&0), !w.base.gid.contains(&0) && !w.base.groups().contains(&0)),
        _ => cred,
    }
}

impl IdWindow {
    fn inside(&self, id: u32) -> bool {
        self.lo <= id && id <= self.hi
    }

    /// Id 0 by `root_in_cell`: only for a process in a confined view (`Isolation::confined`).
    fn cell_root(&self, id: u32, confined: bool) -> bool {
        id == 0 && self.root_in_cell && confined
    }

    /// Whether a user id may be given with `SET_ID`; `confined`: the caller sits in a cell.
    pub fn user_ok(&self, id: u32, confined: bool) -> bool {
        id == KEEP || self.inside(id) || self.base.uid.contains(&id) || self.cell_root(id, confined)
    }

    /// Whether a group id (primary or supplementary) may be given with `SET_ID`.
    pub fn group_ok(&self, id: u32, confined: bool) -> bool {
        id == KEEP || self.inside(id) || self.base.gid.contains(&id) || self.base.groups().contains(&id) || self.cell_root(id, confined)
    }
}

/// Whether `SET_ID` (or `KILL_ANY`) of a process with window `w` reaches the user ids `ids`;
/// `confined`: the process sits in a cell and asks to change its own ids (`set*id`) – only then can
/// `root_in_cell` reach id 0. Signals (`KILL_ANY`), claimed socket credentials and `chown` pass `false`:
/// root in a cell never acts on the host's root processes, never claims root on a socket.
pub fn users_ok(w: Option<&IdWindow>, ids: &[u32], confined: bool) -> bool {
    w.is_none_or(|w| ids.iter().all(|&i| w.user_ok(i, confined)))
}

/// Whether a right over other processes without a window rule of its own (`MANAGE_GROUPS`: their limits,
/// priority and memory group) reaches a process with the user ids `ids`. Bounded only by a window that
/// bounds the rights as a whole (`files`, the launcher; V-06): the others keep what they have.
pub fn reaches(w: Option<&IdWindow>, ids: &[u32]) -> bool {
    users_ok(w.filter(|w| w.files), ids, false)
}

/// Whether the caller's rights are bounded as a whole by its window (see [`IdWindow::files`]).
pub fn bounded() -> bool {
    with(|p| p.g.iso.ids.is_some_and(|w| w.files)).unwrap_or(false)
}

/// Whether `SET_ID` of a process with window `w` reaches the group ids `ids`.
pub fn groups_ok(w: Option<&IdWindow>, ids: &[u32], confined: bool) -> bool {
    w.is_none_or(|w| ids.iter().all(|&i| w.group_ok(i, confined)))
}

/// `prctl` option: like `PR_ULTAR_ID_WINDOW`, and a window made by this call also reaches id 0 inside
/// a cell (`root_in_cell`). On a process that has a window already it only narrows, the flag stays as it
/// was: no call ever widens a window.
pub const PR_ULTAR_ID_WINDOW_CELL_ROOT: u64 = 0x554c_520c;
/// `prctl` option: 1 when the caller's window has `root_in_cell`, 0 when not, `ENODATA` without one.
pub const PR_ULTAR_ID_WINDOW_CELL_ROOT_GET: u64 = 0x554c_520d;

/// `prctl(PR_ULTAR_ID_WINDOW)`: set or narrow the caller's window (`lo > hi`: no id beyond its own).
pub fn set_window(arg: u64) -> i64 {
    window(arg, false)
}

/// `prctl(PR_ULTAR_ID_WINDOW_CELL_ROOT)`.
pub fn set_window_cell_root(arg: u64) -> i64 {
    window(arg, true)
}

fn window(arg: u64, root_in_cell: bool) -> i64 {
    let (lo, hi) = (arg as u32, (arg >> 32) as u32);
    with(|p| {
        let iso = &mut p.g.iso;
        // a process that is root of its cells keeps the mark: without it the same id 0 would count as
        // root of the host tree (SA-3b N-10)
        if !root_in_cell && iso.ids.is_some_and(|old| old.root_in_cell) && outward(iso.cred, iso.ids.as_ref()) != iso.cred {
            return -EPERM;
        }
        iso.ids = Some(match iso.ids {
            // narrowing only: the new window is the overlap with the old one, the held ids stay the first
            // ones, and `root_in_cell` is never added to a window that did not have it
            Some(old) => IdWindow { lo: lo.max(old.lo), hi: hi.min(old.hi), base: old.base, root_in_cell: old.root_in_cell && root_in_cell, files: old.files },
            None => IdWindow { lo, hi, base: iso.cred, root_in_cell, files: false },
        });
        0
    })
    .unwrap_or(-EPERM)
}

/// `prctl` option: from now on the caller's id window bounds its right `FILE_ADMIN` as a whole
/// (`IdWindow::files`); `ENODATA` without a window. Never taken back.
pub const PR_ULTAR_ID_WINDOW_FILES: u64 = 0x554c_520e;

/// `prctl(PR_ULTAR_ID_WINDOW_FILES)`.
pub fn set_window_files() -> i64 {
    with(|p| match p.g.iso.ids.as_mut() {
        Some(w) => {
            w.files = true;
            0
        }
        None => -ENODATA,
    })
    .unwrap_or(-ENODATA)
}

/// `prctl(PR_ULTAR_ID_WINDOW_GET)`.
pub fn get_window() -> i64 {
    with(|p| p.g.iso.ids.map_or(-ENODATA, |w| (w.lo as u64 | (w.hi as u64) << 32) as i64)).unwrap_or(-ENODATA)
}

/// `prctl(PR_ULTAR_ID_WINDOW_CELL_ROOT_GET)`.
pub fn get_window_cell_root() -> i64 {
    with(|p| p.g.iso.ids.map_or(-ENODATA, |w| w.root_in_cell as i64)).unwrap_or(-ENODATA)
}

/// Run `f` on the caller's ids; the flag says whether it holds the right `SET_ID` and its window
/// allows every id in `wanted` (outside the window the call is judged as an unprivileged one).
fn change(kind: Kind, wanted: &[u32], f: impl FnOnce(&mut Cred, bool) -> i64) -> i64 {
    with(|p| {
        let w = p.g.iso.ids.as_ref();
        let confined = p.g.iso.confined();
        let inside = match kind {
            Kind::User => users_ok(w, wanted, confined),
            Kind::Group => groups_ok(w, wanted, confined),
        };
        let privileged = p.g.iso.rights.has(Rights::SET_ID) && inside;
        f(&mut p.g.iso.cred, privileged)
    })
    .unwrap_or(-EPERM)
}

/// Ids of the calling process (root outside a process: the kernel console).
pub fn current() -> Cred {
    with(|p| p.g.iso.cred).unwrap_or(Cred::ROOT)
}

fn put_ids(ptrs: [u64; 3], kind: Kind, mut ids: [u32; 3]) -> i64 {
    idmaps::show_all(kind, &mut ids);
    let ok = with(|p| ptrs.iter().zip(ids).all(|(&ptr, id)| ptr == 0 || crate::proc::write_user(p.space(), ptr, &id.to_le_bytes()))).unwrap_or(false);
    if ok {
        0
    } else {
        -EFAULT
    }
}

fn get_groups(size: u64, ptr: u64) -> i64 {
    let mut c = current();
    let n = c.groups().len();
    if size == 0 {
        return n as i64;
    }
    if (size as usize) < n {
        return -EINVAL;
    }
    idmaps::show_all(Kind::Group, &mut c.groups[..n]);
    let ok = with(|p| c.groups().iter().enumerate().all(|(i, g)| crate::proc::write_user(p.space(), ptr + 4 * i as u64, &g.to_le_bytes()))).unwrap_or(false);
    if ok {
        n as i64
    } else {
        -EFAULT
    }
}

fn set_groups(size: u64, ptr: u64) -> i64 {
    let n = size as usize;
    if size > MAX_GROUPS as u64 {
        return -EINVAL;
    }
    let Some(raw) = with(|p| crate::proc::read_user(p.space(), ptr, n * 4)).flatten() else { return -EFAULT };
    let mut wanted: alloc::vec::Vec<u32> = raw.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    if idmaps::setgroups_denied() {
        return -EPERM;
    }
    if !idmaps::name_all(Kind::Group, &mut wanted) {
        return -EINVAL;
    }
    change(Kind::Group, &wanted, |c, privileged| {
        if !privileged {
            return -EPERM;
        }
        for (slot, &g) in c.groups.iter_mut().zip(&wanted) {
            *slot = g;
        }
        c.ngroups = n;
        0
    })
}

/// The id system calls. `None`: `nr` is not one of them.
pub fn call(nr: u64, a: [u64; 6]) -> Option<i64> {
    let c = current();
    // the ids given to `set*id`, as this process names them (only the arguments the call has)
    let mut ids = [a[0] as u32, a[1] as u32, a[2] as u32];
    let given = match nr {
        105 | 106 => 1,
        113 | 114 => 2,
        117 | 119 => 3,
        _ => 0,
    };
    let kind = if matches!(nr, 105 | 113 | 117) { Kind::User } else { Kind::Group };
    if !idmaps::name_all(kind, &mut ids[..given]) {
        return Some(-EINVAL);
    }
    let [x, y, z] = ids;
    let user = |id: u32| idmaps::shown(id, KEEP).0 as i64;
    let group = |id: u32| idmaps::shown(KEEP, id).1 as i64;
    Some(match nr {
        102 => user(c.uid[0]),
        107 => user(c.uid[1]),
        104 => group(c.gid[0]),
        108 => group(c.gid[1]),
        105 => change(Kind::User, &[x], |c, p| set_one(&mut c.uid, x, p)),
        106 => change(Kind::Group, &[x], |c, p| set_one(&mut c.gid, x, p)),
        113 => change(Kind::User, &[x, y], |c, p| set_two(&mut c.uid, x, y, p)),
        114 => change(Kind::Group, &[x, y], |c, p| set_two(&mut c.gid, x, y, p)),
        117 => change(Kind::User, &[x, y, z], |c, p| set_three(&mut c.uid, [x, y, z], p)),
        119 => change(Kind::Group, &[x, y, z], |c, p| set_three(&mut c.gid, [x, y, z], p)),
        118 => put_ids([a[0], a[1], a[2]], Kind::User, c.uid),
        120 => put_ids([a[0], a[1], a[2]], Kind::Group, c.gid),
        115 => get_groups(a[0] & 0xffff_ffff, a[1]),
        116 => set_groups(a[0], a[1]),
        // setfsuid / setfsgid: there is no separate file-system id; the call reports the effective
        // id (what Linux returns as "previous value") and changes nothing
        122 => user(c.uid[1]),
        123 => group(c.gid[1]),
        _ => return None,
    })
}
