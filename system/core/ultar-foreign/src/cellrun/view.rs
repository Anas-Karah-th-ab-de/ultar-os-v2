//! What a cell sees ([`super`]): its mounts, and the switch to its root.

use super::{CellJob, Mode, SetupStep, INBOX_IN_CELL};
use std::path::{Path, PathBuf};
use ultar_sys::cell::{self as sys_cell, BindMode};

/// Where the area lies in the cell that empties it.
pub(super) const AREA: &str = "/area";
/// Where the old root lies until it is detached: in an area, and in a root in memory.
pub(crate) const OLD_IN_AREA: &str = "/run/.old";
const OLD: &str = "/.old";

pub(super) fn mount_point(root: &Path, inside: &str) -> Result<PathBuf, ()> {
    use std::os::unix::fs::PermissionsExt;
    let at = root.join(inside.trim_start_matches('/'));
    // each directory made here is 0755 whatever the umask: the service runs with 077, and the
    // cell's root (not the service's user) could not pass a 0700 `/run` to the inbox – the
    // unpacking cell failed with „permission denied“ (G1, 17.12.2026). Existing ones stay.
    let mut dir = root.to_path_buf();
    for part in Path::new(inside.trim_start_matches('/')).components() {
        dir.push(part);
        if std::fs::symlink_metadata(&dir).is_err() {
            std::fs::create_dir(&dir).map_err(|_| ())?;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
                .map_err(|_| ())?;
        }
    }
    Ok(at)
}

/// The area writable and executable at `at`: bind, then remount without set-id programs and
/// devices.
fn bind_writable(area: &Path, at: &Path) -> Result<(), ()> {
    use rustix::mount::{mount_bind, mount_remount, MountFlags};
    mount_bind(area, at).map_err(|_| ())?;
    let flags = MountFlags::BIND | MountFlags::NOSUID | MountFlags::NODEV;
    mount_remount(at, flags, "").map_err(|_| ())
}

/// Only the harmless device nodes, each bound on its own (never the kernel's device tree;
/// a kernel that cannot bind a single node builds no cell). Nodes the kernel lacks (the
/// Ultar kernel has no `full`) are left out.
fn devices(root: &Path) -> Result<(), ()> {
    let dev = mount_point(root, "/dev")?;
    sys_cell::mount_tmpfs(&dev, &shared("65536")).map_err(|_| ())?;
    for node in sys_cell::DEV_NODES {
        let source = Path::new(sys_cell::DEV).join(node);
        if std::fs::symlink_metadata(&source).is_err() {
            continue;
        }
        let at = dev.join(node);
        std::fs::File::create(&at).map_err(|_| ())?;
        sys_cell::bind(&source, &at, BindMode::Device).map_err(|_| ())?;
    }
    // apt logs dpkg through a terminal; without one it only warns
    let _ = sys_cell::mount_ptys(&dev);
    Ok(())
}

/// Kernel switches under `/proc` that belong to root by owner alone: the installation
/// cell's root keeps no capability that matters, but on Linux a write there is checked
/// by owner only, so they are bound read-only (as container runtimes do).
const PROC_READ_ONLY: [&str; 5] = ["sys", "sysrq-trigger", "irq", "bus", "fs"];

fn protect_proc(proc: &Path) -> Result<(), ()> {
    for name in PROC_READ_ONLY {
        let at = proc.join(name);
        if std::fs::symlink_metadata(&at).is_err() {
            continue;
        }
        if sys_cell::bind(&at, &at, BindMode::ReadOnly).is_err() {
            // the Ultar kernel: root without rights passes no permission check there;
            // Linux: a cell that cannot protect them does not start
            if ultar_sys::ultar_rights().is_err() {
                return Err(());
            }
        }
    }
    Ok(())
}

/// The options of a tmpfs of `size` bytes that belongs to the cell's root and in which the service,
/// too, may make entries, through its group: until it is confined ([`super`]) it is the service's
/// own user that puts the nodes, the inbox and the old root there. A tmpfs that names no owner
/// belongs to who mounts it, on the Ultar kernel until 25.12.2026 to root alone – no file of the
/// person could be read or installed where the service runs as itself (a device; every test had it
/// run as root).
fn shared(size: &str) -> String {
    format!("size={size},mode=0775,uid=0,gid={}", ultar_sys::gid())
}

/// Makes `root` the root of the cell; the old one, put at `old` in it, goes.
fn switch(root: &Path, old: &str) -> Result<(), SetupStep> {
    use SetupStep as S;
    let at = mount_point(root, old).map_err(|()| S::Root)?;
    sys_cell::pivot_root(root, &at).map_err(|_| S::Root)?;
    std::env::set_current_dir("/").map_err(|_| S::Root)?;
    sys_cell::detach(Path::new(old)).map_err(|_| S::Root)?;
    let _ = std::fs::remove_dir(old);
    Ok(())
}

/// The view of the cell that empties an area: a root in memory over a directory of the service
/// ([`CellJob::inbox`]), the area at [`AREA`]. It needs nothing of the disk. Until 25.12.2026 the
/// area was the root and the old root got a directory in it: a disk that was full, or took no new
/// entry any more (G1), kept for good what an aborted unpacking had left.
fn beside(job: &CellJob) -> Result<(), SetupStep> {
    use SetupStep as S;
    let root = job.inbox.as_deref().ok_or(S::Inbox)?;
    sys_cell::mount_tmpfs(root, &shared("65536")).map_err(|_| S::Tmpfs)?;
    let at = mount_point(root, AREA).map_err(|()| S::Area)?;
    bind_writable(&job.runtime, &at).map_err(|()| S::Area)?;
    switch(root, OLD)
}

/// Builds the view (stage 2, pid 1, own mount namespace) and switches into it.
pub(super) fn build_view(job: &CellJob) -> Result<(), SetupStep> {
    use SetupStep as S;
    let root = &job.runtime;
    sys_cell::make_mounts_private().map_err(|_| S::Private)?;
    match job.mode {
        Mode::Clear => return beside(job),
        Mode::Install | Mode::Unpack => bind_writable(root, root).map_err(|()| S::Area)?,
        Mode::Inspect => sys_cell::bind(root, root, BindMode::ReadOnly).map_err(|_| S::Area)?,
    }
    // the cell that unpacks an area runs nothing of it: the area alone and the archive, nothing
    // of the kernel's
    if matches!(job.mode, Mode::Install | Mode::Inspect) {
        let run = mount_point(root, "/run").map_err(|()| S::Tmpfs)?;
        sys_cell::mount_tmpfs(&run, &shared("8388608")).map_err(|_| S::Tmpfs)?;
        let tmp = mount_point(root, "/tmp").map_err(|()| S::Tmpfs)?;
        sys_cell::mount_tmpfs(&tmp, "size=268435456,mode=1777").map_err(|_| S::Tmpfs)?;
        let proc = mount_point(root, "/proc").map_err(|()| S::Proc)?;
        sys_cell::mount_proc(&proc).map_err(|_| S::Proc)?;
        protect_proc(&proc).map_err(|()| S::ProcReadOnly)?;
        devices(root).map_err(|()| S::Devices)?;
    }
    if let Some(inbox) = &job.inbox {
        let at = mount_point(root, INBOX_IN_CELL).map_err(|()| S::Inbox)?;
        sys_cell::bind(inbox, &at, BindMode::ReadOnly).map_err(|_| S::Inbox)?;
    }
    switch(root, OLD_IN_AREA)
}
