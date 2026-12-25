//! Symbolic links that apps keep on the disk (`docs/archiv/integration/zell-chown.md`, "Links of an app").
//!
//! Programs of other systems count on links in their home: Wine reaches its drive C: and its own libraries through
//! them, a browser locks its profile with one. Until 25.12.2026 no app could make one on a disk, so that no service of
//! the system met a link an app had planted. That stays true through who *follows* a link: one that belongs to an app
//! is followed only by a process with that app's id. For everybody else – a service, another app, the cell that
//! installs packages – the path ends there with `EACCES`, as with Linux' `fs.protected_symlinks`, but in every folder.
//! Looking at such a link, removing it and handing it to somebody else stay possible. Links of the system, of a
//! package and on a person's drive belong to no app and are followed as before.

use super::mount::join;
use super::path::{parent, Loc};

/// The user ids of apps begin here (`rootfs/etc/ultar/ids.toml`, `[ranges]`); below are the system and persons.
const APPS: u32 = 20000;

/// Whether what belongs to the user `owner` belongs to an app.
pub fn of_an_app(owner: u32) -> bool {
    owner >= APPS
}

/// Whether a process with the effective user id `caller` follows a link on a disk that belongs to `owner`.
pub fn followed(owner: u32, caller: u32) -> bool {
    !of_an_app(owner) || owner == caller
}

/// Whose link on a disk (user, group) the calling process makes at `loc`; `None`: it may not make one there.
///
/// Only a cell makes links on a disk. One that holds `CELL_CHOWN` makes root's, on its own writable mounts: the
/// packages of the Linux area carry them. An app makes its own, in its own data only: below a mount whose top folder
/// belongs to it – not in a folder of the person that it was given.
pub fn maker(loc: &Loc) -> Option<(u32, u32)> {
    if !loc.confined {
        return None;
    }
    if crate::perm::cell_owns(&parent(&loc.host)) {
        return Some((0, 0));
    }
    let (mnt, root, cred) = crate::syscall::with(|p| (p.g.iso.mnt.clone(), p.g.iso.root.clone(), p.g.iso.cred))?;
    let me = cred.euid();
    let top = mnt.top_of(&join(&root, &loc.view))?;
    let own = of_an_app(me) && crate::perm::of(&top).is_some_and(|a| a.uid == me);
    own.then(|| (me, cred.egid()))
}
