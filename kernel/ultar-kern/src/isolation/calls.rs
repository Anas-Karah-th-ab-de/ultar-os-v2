//! System calls of the isolation layer: `mount`, `umount2`, `pivot_root`, `chroot`, `unshare`, `setns`,
//! `symlink`, the rights part of `prctl`, and the right checks of calls that only need a gate.

use super::mount::{join, repath, MountNs, Opts, Source};
use super::path::{link_at, parent};
use super::net;
use super::pid::PidNs;
use super::rights::Rights;
use super::tmpfs::{self, Tmpfs};
use super::userns::Kind;
use super::{Isolation, NsRef};
use crate::fs;
use crate::proc::{self, FdKind, Proc, Shared, State, PROCS};
use crate::syscall::{locate, ustr, with};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use ultar_sysfilter::prctl::Linux;

const EPERM: i64 = 1;
const ENOENT: i64 = 2;
const ESRCH: i64 = 3;
const EBADF: i64 = 9;
const EFAULT: i64 = 14;
const EEXIST: i64 = 17;
const ENODEV: i64 = 19;
const ENOTDIR: i64 = 20;
const EINVAL: i64 = 22;
const ENOSPC: i64 = 28;
const EROFS: i64 = 30;
const ENAMETOOLONG: i64 = 36;

/// `clone`/`unshare` flag: new mount namespace.
pub const CLONE_NEWNS: u64 = 0x0002_0000;
/// `clone`/`unshare` flag: new pid namespace.
pub const CLONE_NEWPID: u64 = 0x2000_0000;
/// `clone`/`unshare` flag: new network namespace (own loopback, see [`super::net`]).
pub use super::net::CLONE_NEWNET;
/// Namespace kinds the kernel does not have: cgroup, uts, ipc, user.
pub const CLONE_NEW_UNSUPPORTED: u64 = 0x0200_0000 | 0x0400_0000 | 0x0800_0000;

const MS_RDONLY: u64 = 1;
const MS_NOEXEC: u64 = 8;
const MS_REMOUNT: u64 = 0x20;
const MS_BIND: u64 = 0x1000;
const MS_MOVE: u64 = 0x2000;
const MS_UNBINDABLE: u64 = 1 << 17;
const MS_PRIVATE: u64 = 1 << 18;
const MS_SLAVE: u64 = 1 << 19;
const MS_SHARED: u64 = 1 << 20;
const MNT_DETACH: u64 = 2;
const UMOUNT_NOFOLLOW: u64 = 8;

/// `prctl` option: return the rights of the caller as a bit mask.
pub const PR_ULTAR_RIGHTS_GET: u64 = 0x554c_5200;
/// `prctl` option: drop the rights named by the bit mask in the second argument.
pub const PR_ULTAR_RIGHTS_DROP: u64 = 0x554c_5201;

/// Isolation state of the calling group (snapshot).
fn snapshot() -> Option<Isolation> {
    with(|p| p.g.iso.clone())
}

/// Whether the calling group holds `right`.
pub fn holds(right: Rights) -> bool {
    with(|p| p.g.iso.rights.has(right)).unwrap_or(false)
}

/// Run `f` on the calling thread with the number of live threads of its group.
fn with_threads<R>(f: impl FnOnce(&mut Proc, usize) -> R) -> Option<R> {
    let mut ps = PROCS.lock();
    let me = proc::current();
    let tgid = ps.iter().find(|p| p.pid == me)?.tgid;
    let threads = ps.iter().filter(|p| p.tgid == tgid && !matches!(p.state, State::Dead | State::Zombie(_) | State::Exiting)).count();
    ps.iter_mut().find(|p| p.pid == me).map(|p| f(p, threads))
}

/// Calls that need a right but no further work in this stage: `Some(-EPERM)` if the caller lacks it.
/// With the right they behave as before (the operations themselves do not exist yet).
pub fn gate(nr: u64) -> Option<i64> {
    let right = match nr {
        175 | 176 | 313 => Rights::LOAD_DRIVER,   // init_module, delete_module, finit_module
        159 | 164 | 227 | 305 => Rights::SET_TIME, // adjtimex, settimeofday, clock_settime, clock_adjtime
        _ => return None,
    };
    (!holds(right)).then_some(-EPERM)
}

/// `prctl`: the options of the Ultar kernel, then those of Linux it knows (`ultar_sysfilter::prctl`);
/// everything else is `EINVAL`. `a`: the arguments after the option.
pub fn sys_prctl(option: u64, a: [u64; 4]) -> i64 {
    let arg = a[0];
    if let Some(r) = super::sysfilter::prctl(option, arg).or_else(|| crate::schutzprobe::prctl(option, arg)) {
        return r;
    }
    match option {
        net::PR_ULTAR_NET_GUARD => {
            // a one-way switch: nothing turns it off, every later child inherits it
            net::set_guard(net::Guard::Internet)
        }
        net::PR_ULTAR_NET_GUARD_LAN => net::set_guard(net::Guard::Lan),
        net::PR_ULTAR_NET_OFF => {
            // a one-way switch like the barrier
            with(|p| p.g.iso.netz_aus = true).map_or(-EPERM, |_| 0)
        }
        net::PR_ULTAR_NET_OFF_GET => with(|p| p.g.iso.netz_aus as i64).unwrap_or(0),
        crate::cred::PR_ULTAR_ID_WINDOW => crate::cred::set_window(arg),
        crate::cred::PR_ULTAR_ID_WINDOW_GET => crate::cred::get_window(),
        crate::cred::PR_ULTAR_ID_WINDOW_CELL_ROOT => crate::cred::set_window_cell_root(arg),
        crate::cred::PR_ULTAR_ID_WINDOW_CELL_ROOT_GET => crate::cred::get_window_cell_root(),
        crate::cred::PR_ULTAR_ID_WINDOW_FILES => crate::cred::set_window_files(),
        crate::svcdev::pci::PR_ULTAR_DEVICE_WINDOW => crate::svcdev::pci::set_window(arg),
        crate::svcdev::pci::PR_ULTAR_DEVICE_WINDOW_GET => crate::svcdev::pci::get_window(),
        net::PR_ULTAR_NET_GUARD_GET => with(|p| p.g.iso.net.guard.number()).unwrap_or(0),
        net::PR_ULTAR_NET_NS_GET => with(|p| p.g.iso.net.ns as i64).unwrap_or(0),
        super::signals::PR_ULTAR_CELL_SIGNALS => super::signals::allow_in_cell(),
        PR_ULTAR_RIGHTS_GET => with(|p| p.g.iso.rights.bits() as i64).unwrap_or(0),
        PR_ULTAR_RIGHTS_DROP => {
            with(|p| p.g.iso.rights.drop_mask(arg));
            0
        }
        _ => match ultar_sysfilter::prctl::lesen(option, a) {
            Ok(known) => linux_prctl(known),
            Err(e) => {
                if !ultar_sysfilter::prctl::bekannt(option) {
                    unknown_option(option);
                }
                e
            }
        },
    }
}

/// The options of Linux.
fn linux_prctl(option: Linux) -> i64 {
    let set = |f: &dyn Fn(&mut ultar_sysfilter::prctl::Gemerkt)| {
        with(|p| f(&mut p.prctl));
        0
    };
    let kept = || with(|p| p.prctl).unwrap_or_default();
    match option {
        Linux::CapRead(cap) => Rights::from_linux_cap(cap).map(|r| holds(r) as i64).unwrap_or(0),
        Linux::CapDrop(cap) => {
            if let Some(r) = Rights::from_linux_cap(cap) {
                // giving up CAP_CHOWN gives up the narrow chown of a cell and of device nodes as well
                let extra = if cap == 0 { Rights::CELL_CHOWN.bits() | Rights::DEVICE_NODES.bits() } else { 0 };
                with(|p| p.g.iso.rights.drop_mask(r.bits() | extra));
            }
            0
        }
        Linux::SetPdeathsig(sig) => {
            with(|p| p.pdeathsig = sig);
            0
        }
        Linux::GetPdeathsig(at) => get_parent_death_signal(at),
        Linux::SetDumpable(on) => set(&|k| k.abzug = on),
        Linux::GetDumpable => kept().abzug as i64,
        Linux::SetKeepcaps(on) => set(&|k| k.rechte_behalten = on),
        Linux::GetKeepcaps => kept().rechte_behalten as i64,
        Linux::SetNoNewPrivs => set(&|k| k.keine_neuen_rechte = true),
        Linux::GetNoNewPrivs => kept().keine_neuen_rechte as i64,
        Linux::SetName(at) => match thread_name_at(at) {
            Some(name) => set(&|k| k.benennen(&name)),
            None => -EFAULT,
        },
        Linux::GetName(at) => {
            let name = with(|p| p.prctl.genannt(p.name.rsplit('/').next().unwrap_or(""))).unwrap_or_default();
            if crate::syscall::put(at, &name) {
                0
            } else {
                -EFAULT
            }
        }
    }
}

/// The name a program passes to `PR_SET_NAME`: byte by byte up to its end – it may lie at the very end
/// of a mapping, nothing behind the zero is read.
fn thread_name_at(at: u64) -> Option<[u8; ultar_sysfilter::prctl::NAME]> {
    let mut name = [0; ultar_sysfilter::prctl::NAME];
    for (i, b) in name.iter_mut().take(ultar_sysfilter::prctl::NAME - 1).enumerate() {
        *b = *crate::syscall::get(at.checked_add(i as u64)?, 1)?.first()?;
        if *b == 0 {
            break;
        }
    }
    Some(name)
}

/// Says once per option that a program asked for one this kernel does not have (at most as many as fit):
/// what a runtime misses stands in the log instead of being guessed.
fn unknown_option(option: u64) {
    static SEEN: spin::Mutex<([u64; 16], usize)> = spin::Mutex::new(([0; 16], 0));
    let fresh = {
        let mut seen = SEEN.lock();
        let n = seen.1;
        let fresh = n < seen.0.len() && !seen.0[..n].contains(&option);
        if fresh {
            seen.0[n] = option;
            seen.1 += 1;
        }
        fresh
    };
    if fresh {
        let name = with(|p| p.name.clone()).unwrap_or_default();
        crate::kprintln!("[prctl] option {option:#x} is not provided: EINVAL (first asked by {name})");
    }
}

/// `PR_GET_PDEATHSIG`: write the signal as an `int` to the caller's pointer.
fn get_parent_death_signal(at: u64) -> i64 {
    let sig = with(|p| p.pdeathsig as i32).unwrap_or(0);
    if crate::syscall::put(at, &sig.to_le_bytes()) {
        0
    } else {
        -EFAULT
    }
}

/// Namespace path of an existing entry named by the caller and whether it is a directory, or the
/// error number. Any entry will do: a directory, a file, a device node, the node of a Unix socket.
fn node_in_ns(iso: &Isolation, path: u64, follow: bool) -> Result<(String, bool), i64> {
    let p = ustr(path).ok_or(-EFAULT)?;
    let loc = locate(-100, &p, follow)?;
    match fs::stat(&loc.host) {
        Some((kind, _)) => Ok((join(&iso.root, &loc.view), kind == 1)),
        None => Err(-ENOENT),
    }
}

/// Namespace path of a directory named by the caller, or the error number.
fn dir_in_ns(iso: &Isolation, path: u64, follow: bool) -> Result<String, i64> {
    match node_in_ns(iso, path, follow)? {
        (at, true) => Ok(at),
        (_, false) => Err(-ENOTDIR),
    }
}

/// What a mount shows. `onto_dir`: the mount point is a directory – a bind needs a source of the same
/// kind (a file onto a file, a directory onto a directory, else `ENOTDIR` as on Linux), every other
/// file system a directory.
/// The last value: the mount is the cell's own (`mount::Mount`) – a new tmpfs, a bind out of such a
/// mount, or a bind of an entry that belongs to the caller (its own, or one in a directory of its
/// own). A cell's root is never an owner by being id 0 (`cred::outward`), so a bind of another
/// user's or the system's tree gives neither `CELL_CHOWN` nor root there (SA-3b N-10).
fn mount_source(iso: &Isolation, source: u64, fstype: u64, flags: u64, data: u64, onto_dir: bool) -> Result<(Source, Opts, &'static str, bool), i64> {
    if flags & MS_BIND != 0 {
        let p = ustr(source).ok_or(-EFAULT)?;
        let host = locate(-100, &p, true)?.host;
        let (from, from_dir) = node_in_ns(iso, source, true)?;
        if from_dir != onto_dir {
            return Err(-ENOTDIR);
        }
        let (src, opts, covered) = iso.mnt.source_of(&from);
        let me = iso.outward_cred().euid();
        let mine = |path: &str| crate::perm::of(path).is_some_and(|a| a.uid == me);
        let owned = covered || mine(&host) || mine(&crate::isolation::path::parent(&host));
        return Ok((src, opts, "none", owned));
    }
    if !onto_dir {
        return Err(-ENOTDIR);
    }
    let kind = if fstype == 0 { String::new() } else { ustr(fstype).ok_or(-EFAULT)? };
    match kind.as_str() {
        "tmpfs" | "ramfs" => {
            // `size=` in the mount options sets the quota of the tree (default: see isolation::tmpfs)
            let options = if data == 0 { String::new() } else { ustr(data).ok_or(-EFAULT)? };
            let quota = crate::isolation::tmpfs::parse_size(&options).map_err(|_| -EINVAL)?;
            let (mode, uid, gid) = crate::isolation::tmpfs::parse_root_attr(&options).map_err(|_| -EINVAL)?;
            // Whose it is: an id in the options is one of the caller's namespace; without one it belongs to who mounts it
            // (Linux). Until 25.12.2026 it was root's then, and who had mounted it could make nothing in it.
            let ns = iso.userns.as_ref();
            let whose = |kind: Kind, said: Option<u32>, own: u32| said.map_or(Some(own), |id| ns.map_or(Some(id), |n| n.named(kind, id))).ok_or(-EINVAL);
            let (uid, gid) = (whose(Kind::User, uid, iso.cred.euid())?, whose(Kind::Group, gid, iso.cred.egid())?);
            let tree = Tmpfs::create(quota);
            crate::perm::store(&tree.host_root(), crate::perm::Attr { mode: crate::perm::S_IFDIR | mode, uid, gid });
            Ok((Source::Tmpfs(tree, String::new()), Opts::default(), "tmpfs", true))
        }
        // the group tree, for a cell whose manager wants it visible inside
        "cgroup2" => Ok((Source::Tree(String::from(crate::groups::files::ROOT_PATH)), Opts::default(), "cgroup2", false)),
        "proc" => Ok((Source::Tree(String::from("/proc")), Opts::default(), "proc", false)),
        "devtmpfs" => Ok((Source::Tree(String::from("/dev")), Opts::default(), "devtmpfs", false)),
        _ => Err(-ENODEV),
    }
}

/// `mount(source, target, fstype, flags, data)`.
pub fn sys_mount(source: u64, target: u64, fstype: u64, flags: u64, data: u64) -> i64 {
    let Some(iso) = snapshot() else { return -ESRCH };
    if !iso.rights.has(Rights::MOUNT) {
        return -EPERM;
    }
    // The initial namespace is the kernel's base tree: unchanged behaviour (accepted, no effect) – but
    // proc mounted on a directory there shows the kernel's /proc for every process, as on Linux (ART in
    // the Android area: chroot, then `mount -t proc proc /proc`, then dalvikvm reads /proc/self/…)
    if iso.mnt.is_initial() {
        if iso.ids.is_some_and(|w| w.files) {
            return -EPERM;
        }
        let proc_fs = ustr(fstype).is_some_and(|t| t == "proc") && flags & (MS_BIND | MS_REMOUNT) == 0;
        if proc_fs {
            match dir_in_ns(&iso, target, true) {
                Ok(at) => crate::isolation::mount::initial_proc(&at, true),
                Err(e) => return e,
            }
        }
        // a drive that was ejected and is still put in (fs_late.rs): `mount none /media/<name>`
        if flags & (MS_BIND | MS_REMOUNT) == 0 {
            if let Some(at) = ustr(target).filter(|t| t.starts_with("/media/") && !t.contains("..")) {
                return crate::fs::mount_again(&at).map_or_else(|e| e, |()| 0);
            }
        }
        return 0;
    }
    // a single file may be a mount point too (a bind of a device node, a socket, a file)
    let (at, at_dir) = match node_in_ns(&iso, target, true) {
        Ok(a) => a,
        Err(e) => return e,
    };
    if flags & MS_SHARED != 0 || flags & MS_MOVE != 0 {
        return -EINVAL;
    }
    // every namespace is private already
    if flags & (MS_PRIVATE | MS_SLAVE | MS_UNBINDABLE) != 0 {
        return 0;
    }
    let opts = Opts { read_only: flags & MS_RDONLY != 0, no_exec: flags & MS_NOEXEC != 0 };
    let done = if flags & MS_REMOUNT != 0 {
        iso.mnt.remount(&at, opts)
    } else {
        match mount_source(&iso, source, fstype, flags, data, at_dir) {
            // a bind keeps what its source forbids
            Ok((src, src_opts, kind, owned)) => iso.mnt.add(&at, src, opts.union(src_opts), kind, owned),
            Err(e) => return e,
        }
    };
    done.map(|_| 0).unwrap_or_else(|e| e.errno())
}

/// `umount2(target, flags)`.
pub fn sys_umount(target: u64, flags: u64) -> i64 {
    let Some(iso) = snapshot() else { return -ESRCH };
    if !iso.rights.has(Rights::MOUNT) {
        return -EPERM;
    }
    if iso.mnt.is_initial() {
        if iso.ids.is_some_and(|w| w.files) {
            return -EPERM;
        }
        let named = dir_in_ns(&iso, target, flags & UMOUNT_NOFOLLOW == 0);
        // (never "done" for a drive the caller does not reach: its stick would be pulled out mounted)
        if let (Err(e), Some(true)) = (&named, ustr(target).map(|t| t.starts_with("/media/"))) {
            return *e;
        }
        if let Ok(at) = named {
            crate::isolation::mount::initial_proc(&at, false);
            // a drive below /media: ejected (fs_late.rs)
            if at.starts_with("/media/") {
                return crate::fs::unmount(&at).map_or_else(|e| e, |()| 0);
            }
        }
        return 0;
    }
    let at = match node_in_ns(&iso, target, flags & UMOUNT_NOFOLLOW == 0) {
        Ok((a, _)) => a,
        Err(e) => return e,
    };
    iso.mnt.remove(&at, flags & MNT_DETACH != 0).map(|_| 0).unwrap_or_else(|e| e.errno())
}

/// `pivot_root(new_root, put_old)`: `new_root` must be a mount point, `put_old` a directory below it.
pub fn sys_pivot_root(new_root: u64, put_old: u64) -> i64 {
    let Some(iso) = snapshot() else { return -ESRCH };
    if !iso.rights.has(Rights::MOUNT) {
        return -EPERM;
    }
    if iso.mnt.is_initial() || iso.root != "/" {
        return -EINVAL;
    }
    let (new_root, put_old) = match (dir_in_ns(&iso, new_root, true), dir_in_ns(&iso, put_old, true)) {
        (Ok(n), Ok(p)) => (n, p),
        (Err(e), _) | (_, Err(e)) => return e,
    };
    let put_rel = match super::mount::below(&put_old, &new_root) {
        Some(r) if !r.is_empty() => String::from(r),
        _ => return -EINVAL,
    };
    // table and the roots/working directories of every group in the namespace change together
    let mut ps = PROCS.lock();
    if let Err(e) = iso.mnt.pivot(&new_root, &put_old) {
        return e.errno();
    }
    let mut seen: Vec<Shared<proc::Group>> = Vec::new();
    for p in ps.iter_mut().filter(|p| Arc::ptr_eq(&p.g.iso.mnt, &iso.mnt)) {
        if seen.iter().any(|g| g.same(&p.g)) {
            continue;
        }
        seen.push(p.g.clone());
        if p.g.iso.root == "/" {
            if p.g.cwd != "/" {
                p.g.cwd = repath(&p.g.cwd, &new_root, &put_rel);
            }
        } else {
            p.g.iso.root = repath(&p.g.iso.root, &new_root, &put_rel);
        }
    }
    0
}

/// `chroot(path)`: the directory becomes the root of the calling group; the working directory becomes `/`.
pub fn sys_chroot(path: u64) -> i64 {
    let Some(iso) = snapshot() else { return -ESRCH };
    if !iso.rights.has(Rights::MOUNT) {
        return -EPERM;
    }
    let root = match dir_in_ns(&iso, path, true) {
        Ok(r) => r,
        Err(e) => return e,
    };
    with(|p| {
        p.g.iso.set_root(root);
        p.g.cwd = String::from("/");
    });
    0
}

/// `unshare(flags)`: `CLONE_NEWNS`, `CLONE_NEWPID` and `CLONE_NEWNET`; `CLONE_FS`/`CLONE_FILES`/`CLONE_SYSVSEM` are
/// accepted.
pub fn sys_unshare(flags: u64) -> i64 {
    const ACCEPTED: u64 = CLONE_NEWNS | CLONE_NEWPID | CLONE_NEWNET | CLONE_NEWUSER | 0x200 | 0x400 | 0x4_0000;
    if flags & !ACCEPTED != 0 {
        return -EINVAL;
    }
    with_threads(|p, threads| {
        // a user namespace (userns.rs): one thread, and what `idmaps::make` asks for – checked
        // before anything else changes
        let mut user_ns = None;
        if flags & CLONE_NEWUSER != 0 {
            match super::idmaps::make(&p.g.iso) {
                Err(e) => return e,
                Ok(_) if threads > 1 => return -EINVAL,
                Ok(ns) => user_ns = Some(ns),
            }
        }
        if flags & (CLONE_NEWNS | CLONE_NEWPID | CLONE_NEWNET) != 0 && !p.g.iso.rights.has(Rights::MOUNT) {
            return -EPERM;
        }
        // file tree view, network and descriptors are shared by the threads of a group and cannot be split off
        if flags & (CLONE_NEWNS | CLONE_NEWNET | 0x200 | 0x400) != 0 && threads > 1 {
            return -EINVAL;
        }
        let mut child_ns = None;
        if flags & CLONE_NEWPID != 0 {
            if !Arc::ptr_eq(p.link.ns(), &p.g.iso.pid_ns_children) {
                return -EINVAL;
            }
            match PidNs::child(p.link.ns()) {
                Some(ns) => child_ns = Some(ns),
                None => return -ENOSPC,
            }
        }
        if flags & CLONE_NEWNS != 0 {
            let copy: Arc<MountNs> = p.g.iso.mnt.copy();
            p.g.iso.mnt = copy;
        }
        if flags & CLONE_NEWNET != 0 {
            p.g.iso.net.ns = net::new_namespace();
        }
        if let Some(ns) = child_ns {
            p.g.iso.pid_ns_children = ns;
        }
        if user_ns.is_some() {
            p.g.iso.userns = user_ns;
        }
        0
    })
    .unwrap_or(-ESRCH)
}

/// `CLONE_NEWUSER`.
pub const CLONE_NEWUSER: u64 = 0x1000_0000;

/// `setns(fd, nstype)` with a descriptor of `/proc/<pid>/ns/mnt`, `…/pid` or `…/user`.
pub fn sys_setns(fd: u64, nstype: u64) -> i64 {
    with_threads(|p, threads| {
        let target = match p.fd(fd).map(|d| &d.kind) {
            Some(FdKind::Ns(r)) => r.clone(),
            Some(_) => return -EINVAL,
            None => return -EBADF,
        };
        if !matches!(target, NsRef::User(_)) && !p.g.iso.rights.has(Rights::MOUNT) {
            return -EPERM;
        }
        match target {
            NsRef::User(ns) => {
                if nstype != 0 && nstype != CLONE_NEWUSER || threads > 1 {
                    return -EINVAL;
                }
                return super::idmaps::enter(&mut p.g.iso, ns);
            }
            NsRef::Mnt(ns) => {
                if nstype != 0 && nstype != CLONE_NEWNS || threads > 1 {
                    return -EINVAL;
                }
                // a narrowed root must not be widened by entering another namespace
                if p.g.iso.root != "/" {
                    return -EPERM;
                }
                p.g.iso.mnt = ns;
                p.g.iso.set_root(String::from("/"));
                p.g.cwd = String::from("/");
            }
            NsRef::Pid(ns) => {
                if nstype != 0 && nstype != CLONE_NEWPID || !p.link.ns().contains(&ns) || ns.is_dead() {
                    return -EINVAL;
                }
                p.g.iso.pid_ns_children = ns;
            }
        }
        0
    })
    .unwrap_or(-ESRCH)
}

/// `symlinkat(target, dirfd, linkpath)`: symbolic links exist on tmpfs mounts, and on a disk where a cell may make
/// them ([`super::links`]); elsewhere `EPERM`.
pub fn sys_symlink(target: u64, dirfd: i64, linkpath: u64) -> i64 {
    let (Some(target), Some(link)) = (ustr(target), ustr(linkpath)) else { return -EFAULT };
    if target.is_empty() {
        return -ENOENT;
    }
    if target.len() > 4095 {
        return -ENAMETOOLONG;
    }
    let loc = match locate(dirfd, &link, false) {
        Ok(l) => l,
        Err(e) => return e,
    };
    let disk = !tmpfs::is_private(&loc.host);
    let owner = if disk { super::links::maker(&loc) } else { Some((0, 0)) };
    let Some(owner) = owner else { return -EPERM };
    if loc.read_only {
        return -EROFS;
    }
    if link_at(&loc).is_some() || fs::stat(&loc.host).is_some() {
        return -EEXIST;
    }
    if !matches!(fs::stat(&parent(&loc.host)), Some((1, _))) {
        return -ENOENT;
    }
    if let Err(e) = crate::perm::may_create(&loc.host) {
        return e;
    }
    if disk {
        // (its owner stands in its inode)
        if let Err(e) = fs::disk_symlink(&loc.host, &target, owner) {
            return e;
        }
    } else if tmpfs::symlink(&loc.host, &target) {
        crate::perm::created(&loc.host, crate::perm::S_IFLNK, 0o777);
    } else {
        return -EEXIST;
    }
    crate::notify::made(&loc.host, false);
    0
}
