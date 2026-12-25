//! File modes and owners, and the permission checks of the file system calls (Linux semantics).
//!
//! Every entry of the file tree has a mode (type + permission bits) and an owner and group:
//!
//! * entries of the RAM layer and of a tmpfs – files, directories, symbolic links and the nodes of
//!   bound Unix sockets – keep them in a table here, set when a process creates the entry
//!   (`mode & ~umask`, effective ids of the creator) and changed by `chmod`/`chown`;
//! * ext4 stores them in the inode: read from there, and written there on a writable ext4;
//! * what has neither (FAT, entries the kernel itself wrote, read-only disks after `chmod`) reads as
//!   root-owned `0755` (directories and files) – the values every entry reported before – with a
//!   `chmod`/`chown` kept in the table until restart.
//!
//! A process is checked by owner / group / other bits with its effective ids and supplementary
//! groups (`cred.rs`). The right `FILE_ADMIN` passes every check, like root with full capabilities
//! on Linux – except executing a file without any execute bit. Being uid 0 *without* that right
//! gives nothing beyond owning root's files. The kernel's own trees (`/proc`, `/dev`, `/sys`) are
//! not subject to modes; their gates are rights – except `/proc/ultar/ident` (root `0400`, the raw
//! hardware serials), `/proc/ultar/absturz` (root `0400`, the last kernel stop),
//! `/proc/ultar/energie` (root `0400`, the energy counters) and the device nodes below `/dev`: they
//! have owner, group and mode like on Linux (devtmpfs; `fb0` and input nodes start as root `0600`, the
//! others `0666`), changed with `FILE_ADMIN`, or within narrow bounds with the right `DEVICE_NODES`
//! (`perm/dev.rs`: group and mode only, never to the holder's own gain). Root owning a node gives no
//! access by itself
//! (raw devices need the right `RAW_DEVICE`, `FILE_ADMIN`, or group / other bits that grant it).
//!
//! In a cell (a confined view) without `FILE_ADMIN` no entry gets set-id bits (cleared silently), a
//! change through a descriptor needs a writable mount of the view like the path calls, and the right
//! `CELL_CHOWN` allows `chown` to any ids on the cell's own writable mounts only
//! (`docs/integration/zell-chown.md`).

use crate::cred::Cred;
use crate::fs;
use crate::isolation::path::{parent, Loc, View};
use crate::isolation::rights::Rights;
use crate::isolation::tmpfs;
use crate::syscall::{locate, ustr, with};
use alloc::collections::BTreeMap;
use alloc::string::String;
use spin::Mutex;

/// File type bits of `st_mode`.
pub const S_IFMT: u32 = 0o170000;
/// Unix socket node.
pub const S_IFSOCK: u32 = 0o140000;
/// Symbolic link.
pub const S_IFLNK: u32 = 0o120000;
/// Regular file.
pub const S_IFREG: u32 = 0o100000;
/// Directory.
pub const S_IFDIR: u32 = 0o040000;
const S_IFCHR: u32 = 0o020000;
const S_IFBLK: u32 = 0o060000;
const STICKY: u32 = 0o1000;
const SET_GID: u32 = 0o2000;
/// Read permission.
pub const R: u32 = 4;
/// Write permission.
pub const W: u32 = 2;
/// Execute / search permission.
pub const X: u32 = 1;
const EPERM: i64 = 1;
const ENOENT: i64 = 2;
const EACCES: i64 = 13;
const EFAULT: i64 = 14;
const EINVAL: i64 = 22;
const EROFS: i64 = 30;
const AT_SYMLINK_NOFOLLOW: u64 = 0x100;
const AT_EACCESS: u64 = 0x200;
/// "Leave unchanged" in `chown`.
const KEEP: u32 = u32::MAX;

/// Mode (type and permission bits), owner and group of one entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Attr {
    /// `st_mode`.
    pub mode: u32,
    /// Owner.
    pub uid: u32,
    /// Group.
    pub gid: u32,
}

mod dev;
use dev::{dev_gate, node_admin, node_change, raw_device};
pub use dev::{dev_node, rdev};

/// Host path → attributes, for entries that do not store them on disk.
static ATTRS: Mutex<BTreeMap<String, Attr>> = Mutex::new(BTreeMap::new());

/// Who asks: ids, whether every check passes (`FILE_ADMIN`; the kernel console counts as that), umask.
fn subject() -> (Cred, bool, u32) {
    with(|p| (p.g.iso.cred, p.g.iso.rights.has(Rights::FILE_ADMIN), p.g.umask)).unwrap_or((Cred::ROOT, true, 0o22))
}

/// Where services keep their sockets and switches: the one tree a bounded `FILE_ADMIN` reaches whoever
/// owns the entry (the developer access steers the surface and the services through it).
const RUN_DIR: &str = "/run/ultar";
/// The developer access's files of the image (`/etc/ultar/entwickler`, `.keys`, `.host`: switch, key
/// list and host key of a developer image, root `0600` on the read-only system tree).
const DEVELOPER_IMAGE: &str = "/etc/ultar/entwickler";
/// What the remote control of the developer access reads (never writes): the surface's screenshot, the
/// keyboard layout it remembered and the settings with the switch `sharing.remote_control`
/// (`system/services/ultar-sshd/src/steuern.rs`).
const REMOTE_CONTROL_READS: [&str; 5] = ["/data/ultar/screen.png", "/data/ultar/tastatur", "/data/ultar/settings.toml", "/data/ultar/settings", "/data/ultar/settings/system.toml"];

/// Whether the caller's right `FILE_ADMIN` reaches the entry at host path `path`. Without an id window
/// that bounds files (`IdWindow::files`) it reaches every entry. With one (the developer access,
/// SECURITY-AUDIT V-15): entries owned by a user of the window, the run directory and the developer
/// access's own files of the image, and what lies on a mount the caller made itself (`Mount::owned`:
/// the tmpfs a launcher builds a cell's view in) – not a file of
/// root, a person, an app or another service; an entry that does not exist yet is judged by its
/// directory like for a process without the right. `write`: the caller wants to change the entry.
fn admin_reaches(path: &str, write: bool) -> bool {
    let Some(w) = with(|p| p.g.iso.ids).flatten().filter(|w| w.files) else {
        return true;
    };
    if crate::isolation::mount::below(path, RUN_DIR).is_some() || !write && (path.starts_with(DEVELOPER_IMAGE) || REMOTE_CONTROL_READS.contains(&path)) || of(path).is_some_and(|a| w.user_ok(a.uid, false)) {
        return true;
    }
    // what the caller mounted itself (a tmpfs of its namespace, a bind of its own tree: `Mount::owned`) – the
    // launcher builds a cell's view in such a tmpfs, whose root belongs to root
    with(|p| p.g.iso.mnt.in_own_mount(path, &p.g.iso.root)).unwrap_or(false)
}

/// The calling process's ids `cred` as they count for the entry at host path `path`: a cell's root is
/// root on the cell's own mounts only (`Isolation::cred_at`, SA-3b N-10).
pub(crate) fn at(path: &str, cred: &Cred) -> Cred {
    with(|p| {
        let iso = &p.g.iso;
        let out = crate::cred::outward(*cred, iso.ids.as_ref());
        if out == *cred || iso.mnt.in_own_mount(path, &iso.root) {
            *cred
        } else {
            out
        }
    })
    .unwrap_or(*cred)
}

/// Whether the caller may give an entry set-id bits: with `FILE_ADMIN`, or outside a cell. A cell
/// never makes a set-user-id or set-group-id file (the Ultar kernel ignores the bits at `execve`
/// anyway; this keeps such files from leaving the cell for a system that would honour them). The
/// bits are cleared without an error, as Linux clears `S_ISGID` for a caller outside the group.
fn may_set_ids() -> bool {
    with(|p| p.g.iso.rights.has(Rights::FILE_ADMIN) || !p.g.iso.confined()).unwrap_or(true)
}

/// The right `CELL_CHOWN` covers the entry at host path `path`: the caller sits in a cell, holds the
/// right, and the entry lies on one of the cell's own writable mounts (never the whole host tree).
/// The same right lets such a cell make symbolic links there (a Linux area's packages carry links).
pub(crate) fn cell_owns(path: &str) -> bool {
    let Some((mnt, root, held)) = with(|p| (p.g.iso.mnt.clone(), p.g.iso.root.clone(), p.g.iso.rights.has(Rights::CELL_CHOWN) && p.g.iso.confined())) else {
        return false;
    };
    held && !exempt(path) && mnt.owned_by_cell(path, &root)
}

/// A descriptor names its entry by host path; in a cell a change through it (`fchmod`, `fchown`)
/// needs the entry to be writable in the cell's view, as the path calls check `read_only` – else a
/// file opened read-only from a read-only mount (or handed in from outside) could be changed.
pub(crate) fn fd_writable(path: &str) -> Result<(), i64> {
    let Some((mnt, root, confined)) = with(|p| (p.g.iso.mnt.clone(), p.g.iso.root.clone(), p.g.iso.confined())) else {
        return Ok(());
    };
    if !confined || mnt.writable_in_view(path, &root, true) {
        Ok(())
    } else {
        Err(-EROFS)
    }
}

/// The kernel's own trees: no modes, their gates are rights.
fn exempt(path: &str) -> bool {
    ["/proc", "/dev", "/sys"].iter().any(|d| crate::isolation::mount::below(path, d).is_some())
}

/// Files of the kernel's trees whose gate is a fixed mode, as on Linux: the raw hardware serials
/// (`ident.rs`) are root's `0400`, like Linux' `/sys/class/dmi/id/product_serial`, and so is the record
/// of the last kernel stop (`panik.rs`).
fn kernel_file(path: &str) -> Option<Attr> {
    [crate::ident::PFAD, crate::panik::PFAD, crate::kernspeed::ENERGY_PATH].contains(&path).then_some(Attr { mode: S_IFREG | 0o400, uid: 0, gid: 0 })
}

/// No mode is checked at `path`: the kernel's trees, except their files with a fixed mode.
fn mode_free(path: &str) -> bool {
    exempt(path) && kernel_file(path).is_none()
}

/// Attributes of the entry at host path `path`; `None` if nothing is there.
pub fn of(path: &str) -> Option<Attr> {
    if let Some(a) = kernel_file(path) {
        return Some(a);
    }
    if let Some(a) = ATTRS.lock().get(path).copied() {
        return Some(a);
    }
    if dev_node(path) {
        // the installer's whole-disk nodes (rawpart.rs): root:installer, the medium read only
        if path.starts_with("/dev/ultar/disk/") || path == "/dev/ultar/medium" {
            let mode = if path == "/dev/ultar/medium" { 0o440 } else { 0o660 };
            return Some(Attr { mode: S_IFBLK | mode, uid: 0, gid: crate::rawpart::INSTALLER_ID });
        }
        // an ejected drive (rawpart/wechsel.rs): the drive service's alone
        if path.starts_with("/dev/ultar/wechsel/") {
            return Some(Attr { mode: S_IFBLK | 0o600, uid: crate::rawpart::wechsel::VOLUMED_ID, gid: 0 });
        }
        // a terminal's slave: its owner's, group tty, like devpts' mode=0620
        if let Some(owner) = path.strip_prefix("/dev/pts/").and_then(|n| n.parse().ok()).and_then(crate::pty::owner) {
            return Some(Attr { mode: S_IFCHR | 0o620, uid: owner, gid: 5 });
        }
        return Some(Attr { mode: S_IFCHR | if raw_device(path) { 0o600 } else { 0o666 }, uid: 0, gid: 0 });
    }
    // a link itself (only reached without following it): the disk lookup below would follow it
    if tmpfs::readlink(path).is_some() || fs::disk_link(path).is_some() {
        return Some(Attr { mode: S_IFLNK | 0o777, uid: 0, gid: 0 });
    }
    if let Some((mode, uid, gid)) = fs::disk_attr(path) {
        return Some(Attr { mode, uid, gid });
    }
    let mode = match fs::stat(path)? {
        (0, _) => S_IFREG | 0o755,
        (1, _) => S_IFDIR | 0o755,
        _ => S_IFCHR | 0o666,
    };
    // a process's entries belong to its effective ids (only shown: `/proc` is mode-free, `exempt`)
    let (uid, gid) = crate::procfs::owner(path).unwrap_or((0, 0));
    if fs::persons_drive(path) {
        return Some(Attr { mode: mode | 0o020, uid, gid: fs::FILES_GROUP });
    }
    Some(Attr { mode, uid, gid })
}

/// The attributes the table here keeps for `path` (an entry in memory that a process made).
pub fn in_memory(path: &str) -> Option<Attr> {
    ATTRS.lock().get(path).copied()
}

/// Store the attributes of `path`: in the inode on a writable ext4, else in the table.
pub fn store(path: &str, attr: Attr) {
    if fs::set_disk_attr(path, attr.mode & 0o7777, attr.uid, attr.gid) {
        return;
    }
    let key = String::from(path);
    // the table is shared by everybody: it belongs to the kernel
    crate::heap::kernel(|| ATTRS.lock().insert(key, attr));
}

/// The directories every program expects: `/tmp` (anyone may add entries, the sticky bit protects
/// them from others) and `/run` (root only). Their entries always live in memory (`fs::ext4_target`
/// never writes below them), so their mode is the kernel's even where the disk has the directory:
/// a disk's `mkdir`-made `0755` `/tmp` closed it to every user but root (SSH sessions as 851: scp
/// to `/tmp` refused).
pub fn standard_dirs() {
    for (dir, mode) in [("/tmp", 0o1777), ("/run", 0o755)] {
        if fs::stat(dir).is_some() || tmpfs::store(&alloc::format!("{dir}/"), alloc::sync::Arc::new(alloc::vec::Vec::new())) {
            store(dir, Attr { mode: S_IFDIR | mode, uid: 0, gid: 0 });
        }
    }
}

/// A process created the entry at `path`: type `kind`, permission bits `mode & ~umask` (links:
/// `0777`), owned by the creator's effective ids – below a folder with the set-group-id bit by that
/// folder's group, and a new folder there carries the bit on (Linux; the person's file areas, whose
/// files every app with the area reads and writes: `docs/integration/ultar-launcher.md`). The bit on a
/// folder gives nobody an identity, so a cell inherits it although it can set none itself.
pub fn created(path: &str, kind: u32, mode: u32) {
    if exempt(path) {
        return;
    }
    let (cred, _, umask) = subject();
    let cred = at(path, &cred);
    let ids = if may_set_ids() { 0o7777 } else { 0o1777 };
    let perm = if kind == S_IFLNK { 0o777 } else { mode & ids & !umask };
    let (gid, carried) = match of(&parent(path)) {
        Some(dir) if dir.mode & SET_GID != 0 => (dir.gid, if kind == S_IFDIR { SET_GID } else { 0 }),
        _ => (cred.egid(), 0),
    };
    store(path, Attr { mode: kind | perm | carried, uid: cred.euid(), gid });
}

/// The entry at `path` is gone.
pub fn forget(path: &str) {
    ATTRS.lock().remove(path);
}

/// A whole tree (a tmpfs) is gone.
pub fn forget_tree(root: &str) {
    ATTRS.lock().retain(|k, _| crate::isolation::mount::below(k, root).is_none());
}

/// The entry moved (`rename`; called while the old name is still there). Mode and owner go with it
/// wherever they are kept: in the table, or in the old name's inode on a writable ext4 (the new name
/// is a new inode there, root's and `0644` – a private file, written as `.name.new` with `0600` and
/// renamed, came out readable for everybody, and its owner was refused `chmod` on it).
pub fn moved(from: &str, to: &str) {
    let kept = ATTRS.lock().remove(from);
    let old = kept.or_else(|| fs::disk_attr(from).map(|(mode, uid, gid)| Attr { mode, uid, gid }));
    match old {
        Some(a) => store(to, a),
        None => forget(to),
    }
}

/// A directory moved with its contents: the entries kept in the table below it move along (on disk
/// they are in the inodes, which stay).
pub fn moved_tree(from: &str, to: &str) {
    let mut t = ATTRS.lock();
    let below = alloc::format!("{from}/");
    let keys: alloc::vec::Vec<String> = t.keys().filter(|k| k.as_str() == from || k.starts_with(&below)).cloned().collect();
    for k in keys {
        if let Some(a) = t.remove(&k) {
            let renamed = alloc::format!("{to}{}", &k[from.len()..]);
            crate::heap::kernel(|| t.insert(renamed, a));
        }
    }
}

/// Whether ids `cred` have all of `want` (`R`/`W`/`X`) on an entry with `attr`.
pub fn allows(attr: &Attr, cred: &Cred, want: u32) -> bool {
    let bits = if cred.euid() == attr.uid {
        attr.mode >> 6
    } else if cred.in_group(attr.gid) {
        attr.mode >> 3
    } else {
        attr.mode
    };
    bits & 7 & want == want
}

fn check_as(path: &str, cred: &Cred, admin: bool, want: u32) -> Result<(), i64> {
    if admin && admin_reaches(path, want & W != 0) || mode_free(path) {
        return Ok(());
    }
    match of(path) {
        Some(a) if !allows(&a, &at(path, cred), want) => Err(-EACCES),
        _ => Ok(()),
    }
}

/// The calling process needs `want` on the entry at host path `path` (`EACCES`). An entry that does
/// not exist passes: the caller reports that itself.
pub fn check(path: &str, want: u32) -> Result<(), i64> {
    let (cred, admin, _) = subject();
    check_as(path, &cred, admin, want)
}

/// Search permission on every directory that leads to `loc` in the view it was resolved in. `admin`:
/// the caller holds `FILE_ADMIN` – it passes every directory, or with a window that bounds files
/// (`admin_reaches`) only the directories that right reaches.
pub fn search(view: &View, loc: &Loc, cred: &Cred, admin: bool) -> Result<(), i64> {
    if admin && !with(|p| p.g.iso.ids).flatten().is_some_and(|w| w.files) {
        return Ok(());
    }
    let mut end = 0;
    loop {
        // "/" first, then every longer prefix that ends before a "/"
        let dir = if end == 0 { "/" } else { &loc.view[..end] };
        check_as(&view.host_of(dir), cred, admin, X)?;
        match loc.view[end + 1..].find('/') {
            Some(i) => end += 1 + i,
            None => return Ok(()),
        }
    }
}

/// May the caller add an entry at `path`? (write and search on the directory)
pub fn may_create(path: &str) -> Result<(), i64> {
    check(&parent(path), W | X)
}

/// May the caller remove or replace the entry at `path`? Write and search on the directory; in a
/// sticky directory only the owner of the entry or of the directory.
pub fn may_remove(path: &str) -> Result<(), i64> {
    let (cred, admin, _) = subject();
    let dir = parent(path);
    check_as(&dir, &cred, admin, W | X)?;
    if admin && admin_reaches(path, true) || exempt(path) {
        return Ok(());
    }
    let cred = at(path, &cred);
    match (of(&dir), of(path)) {
        (Some(d), Some(e)) if d.mode & STICKY != 0 && cred.euid() != e.uid && cred.euid() != d.uid => Err(-EPERM),
        _ => Ok(()),
    }
}

/// May the caller open again (`acc`, `truncate` as in [`may_open`]) a file without a name that has the
/// attributes `a` and was last at `path`?
pub fn may_reopen(a: &Attr, path: &str, acc: u64, truncate: bool) -> bool {
    let (cred, admin, _) = subject();
    let want = [R, W, R | W, R | W][(acc & 3) as usize] | if truncate { W } else { 0 };
    admin && admin_reaches(path, want & W != 0) || allows(a, &at(path, &cred), want)
}

/// May the caller execute the file at `path`? Even `FILE_ADMIN` needs one execute bit to be set.
pub fn may_exec(path: &str) -> Result<(), i64> {
    let (cred, admin, _) = subject();
    let cred = at(path, &cred);
    let admin = admin && admin_reaches(path, false);
    match of(path) {
        Some(a) if admin && a.mode & 0o111 == 0 => Err(-EACCES),
        Some(a) if !admin && !allows(&a, &cred, X) => Err(-EACCES),
        _ => Ok(()),
    }
}

/// May the caller open the existing entry at `path` with access mode `acc` (0 read, 1 write, 2 both)?
pub fn may_open(path: &str, acc: u64, truncate: bool) -> Result<(), i64> {
    let want = match acc {
        0 => R,
        1 => W,
        _ => R | W,
    } | if truncate { W } else { 0 };
    check(path, want)
}

/// Gate of `open` at host path `path`: a socket node cannot be opened (`ENXIO`); an existing entry
/// needs the permissions of the access mode, a new one write and search on its directory.
pub fn open_gate(path: &str, acc: u64, truncate: bool, create: bool) -> Result<(), i64> {
    let known = ATTRS.lock().get(path).copied();
    if matches!(known, Some(a) if a.mode & S_IFMT == S_IFSOCK) {
        return Err(-6);
    }
    if dev_node(path) {
        return dev_gate(path, if acc == 0 { R } else if acc == 1 { W } else { R | W });
    }
    let (_, admin, _) = subject();
    if admin && admin_reaches(path, acc != 0 || truncate) || mode_free(path) {
        return Ok(());
    }
    match of(path) {
        Some(_) => may_open(path, acc, truncate),
        None if create => may_create(path),
        None => Ok(()),
    }
}

/// Resolve a path argument for `chmod`/`chown`: the entry must exist, outside the kernel's trees,
/// on a writable mount.
fn target(dirfd: i64, path: u64, follow: bool) -> Result<String, i64> {
    let p = ustr(path).ok_or(-EFAULT)?;
    let loc = locate(dirfd, &p, follow)?;
    if of(&loc.host).is_none() {
        return Err(-ENOENT);
    }
    // device nodes have modes; changing them is file administration, or the narrow right for it
    if exempt(&loc.host) && !(dev_node(&loc.host) && (subject().1 || node_admin(&loc.host))) {
        return Err(-EPERM);
    }
    if loc.read_only {
        return Err(-EROFS);
    }
    Ok(loc.host)
}

/// Host path behind a descriptor of a file or directory.
fn fd_path(fd: u64) -> Result<String, i64> {
    use crate::proc::FdKind;
    with(|p| match p.fd(fd).map(|d| &d.kind) {
        // the file it is now, after a rename too; one without a name never means what stands at its old
        // name now (ofile/gone.rs)
        Some(FdKind::File { of, .. }) => of.path().ok_or(-2),
        Some(FdKind::Dir(d)) => d.node.path().ok_or(-2),
        Some(FdKind::Mem(_, d)) if d.file.is_some() => d.file.as_ref().and_then(|n| n.path()).ok_or(-2),
        Some(_) => Err(-EINVAL),
        None => Err(-9),
    })
    .unwrap_or(Err(-9))
}

fn chmod_host(path: &str, mode: u64) -> i64 {
    let (cred, admin, _) = subject();
    let cred = at(path, &cred);
    let admin = admin && admin_reaches(path, true);
    let Some(a) = of(path) else { return -ENOENT };
    if !admin && node_admin(path) {
        let new = Attr { mode: a.mode & S_IFMT | mode as u32 & 0o777, ..a };
        return set_node(path, &a, new, &cred);
    }
    // a cell holding `CELL_CHOWN` may also change the mode of what it handed to another owner on its
    // own writable mounts (as `chown`): unpacking an archive sets the owner first, then the mode –
    // the Linux component's installation failed at its first file owned by someone else
    if !admin && cred.euid() != a.uid && !cell_owns(path) {
        return -EPERM;
    }
    let ids = if may_set_ids() { 0o7777 } else { 0o1777 };
    store(path, Attr { mode: a.mode & S_IFMT | mode as u32 & ids, ..a });
    0
}

/// A holder of `DEVICE_NODES` changes a device node from `old` to `new` – only within what
/// [`node_change`] allows (`EPERM` otherwise).
fn set_node(path: &str, old: &Attr, new: Attr, cred: &Cred) -> i64 {
    if !node_change(old, &new, cred) {
        return -EPERM;
    }
    store(path, new);
    0
}

/// [`chown_host`] with the ids as the caller's user namespace names them.
fn chown_as_named(path: &str, uid: u32, gid: u32) -> i64 {
    crate::isolation::idmaps::named(uid, gid).map_or(-EINVAL, |(uid, gid)| chown_host(path, uid, gid))
}

/// Owner changes need `FILE_ADMIN`; the owner itself may hand the entry to a group it belongs to.
/// A cell holding `CELL_CHOWN` may change both on its own writable mounts ([`cell_owns`]).
/// Without `FILE_ADMIN` the set-id bits are cleared, as on Linux.
fn chown_host(path: &str, uid: u32, gid: u32) -> i64 {
    let (cred, admin, _) = subject();
    let cred = at(path, &cred);
    let admin = admin && admin_reaches(path, true);
    let Some(a) = of(path) else { return -ENOENT };
    let (new_uid, new_gid) = (if uid == KEEP { a.uid } else { uid }, if gid == KEEP { a.gid } else { gid });
    if !admin && node_admin(path) {
        return set_node(path, &a, Attr { uid: new_uid, gid: new_gid, ..a }, &cred);
    }
    // the id window of the caller bounds what FILE_ADMIN hands out as well: no entry goes to an id
    // outside it (crate::cred::IdWindow, SECURITY-AUDIT V-06)
    let w = with(|p| p.g.iso.ids).flatten();
    let outside = new_uid != a.uid && !crate::cred::users_ok(w.as_ref(), &[new_uid], false) || new_gid != a.gid && !crate::cred::groups_ok(w.as_ref(), &[new_gid], false);
    if admin && outside {
        return -EPERM;
    }
    let own_group_only = cred.euid() == a.uid && new_uid == a.uid && (new_gid == a.gid || cred.in_group(new_gid));
    if !admin && !own_group_only && !cell_owns(path) {
        return -EPERM;
    }
    let mode = if admin { a.mode } else { a.mode & !0o6000 };
    store(path, Attr { mode, uid: new_uid, gid: new_gid });
    0
}

/// `chmod`, `fchmodat`.
pub fn sys_chmod(dirfd: i64, path: u64, mode: u64, flags: u64) -> i64 {
    match target(dirfd, path, flags & AT_SYMLINK_NOFOLLOW == 0) {
        Ok(host) => chmod_host(&host, mode),
        Err(e) => e,
    }
}

/// `fchmod`.
pub fn sys_fchmod(fd: u64, mode: u64) -> i64 {
    match fd_path(fd) {
        Ok(host) if exempt(&host) => -EPERM,
        Ok(host) => fd_writable(&host).map_or_else(|e| e, |()| chmod_host(&host, mode)),
        Err(e) => e,
    }
}

/// `chown`, `lchown`, `fchownat`.
pub fn sys_chown(dirfd: i64, path: u64, uid: u64, gid: u64, flags: u64) -> i64 {
    match target(dirfd, path, flags & AT_SYMLINK_NOFOLLOW == 0) {
        Ok(host) => chown_as_named(&host, uid as u32, gid as u32),
        Err(e) => e,
    }
}

/// `fchown`.
pub fn sys_fchown(fd: u64, uid: u64, gid: u64) -> i64 {
    match fd_path(fd) {
        Ok(host) if exempt(&host) => -EPERM,
        Ok(host) => fd_writable(&host).map_or_else(|e| e, |()| chown_as_named(&host, uid as u32, gid as u32)),
        Err(e) => e,
    }
}

/// `access`, `faccessat`, `faccessat2`: checked with the real ids unless `AT_EACCESS`.
pub fn sys_access(dirfd: i64, path: u64, mode: u64, flags: u64) -> i64 {
    let Some(p) = ustr(path) else { return -EFAULT };
    let loc = match locate(dirfd, &p, flags & AT_SYMLINK_NOFOLLOW == 0) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let Some(a) = of(&loc.host) else { return -ENOENT };
    let (mut cred, admin, _) = subject();
    let admin = admin && admin_reaches(&loc.host, mode as u32 & W != 0);
    if flags & AT_EACCESS == 0 {
        (cred.uid[1], cred.gid[1]) = (cred.uid[0], cred.gid[0]);
    }
    let want = mode as u32 & 7;
    let refused = if dev_node(&loc.host) {
        dev_gate(&loc.host, want).is_err()
    } else if admin {
        want & X != 0 && a.mode & S_IFMT == S_IFREG && a.mode & 0o111 == 0
    } else {
        !mode_free(&loc.host) && !allows(&a, &at(&loc.host, &cred), want)
    };
    if refused {
        return -EACCES;
    }
    if want & W != 0 && loc.read_only {
        return -EROFS;
    }
    0
}
