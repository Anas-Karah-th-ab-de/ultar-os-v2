//! What an app sees: a small in-memory root that holds only mount points,
//! read-only system directories, its own data directory (the only
//! writable place that outlives it), a private `/tmp`, its own `/proc` and
//! a few harmless device nodes. After the root switch the old root is
//! detached: no table entry is left through which a host path could be
//! named. Then the root itself becomes read-only.

use super::{CellFailure, CellPlan, DevMode};
use std::path::{Path, PathBuf};
use ultar_sys::cell::{self as sys_cell, BindMode};

/// Where the app's data directory appears (also its home and working
/// directory).
pub const DATA: &str = "/data";
/// Where the user's file areas appear (`/areas/<name>`).
pub const AREAS: &str = "/areas";
/// Where the app's publish directory appears (`ULTAR_PUBLISH`), if it has one.
pub const PUBLISH: &str = "/publish";
/// The private temporary directory.
pub const TMP: &str = "/tmp";
/// The same private temporary directory under the name some libraries hard-code: WebKit buffers a
/// page's video in `/var/tmp/WebKit-Media-XXXXXX` (no `TMPDIR`); without it no video played
/// (G1 16.12.2026: "Could not create temp file", `MEDIA_ERR_SRC_NOT_SUPPORTED`).
pub const VAR_TMP: &str = "/var/tmp";
/// Name of the old root during the switch.
const OLD: &str = ".old";
/// The cell's root tree (only directories for mount points): root's, as everywhere – without a name
/// it would belong to the launcher, which mounts it.
const ROOT_OPTIONS: &str = "size=1048576,mode=0755,uid=0,gid=0";
/// The cell's `/dev`: only the nodes bound there, root's too.
const DEV_OPTIONS: &str = "size=65536,mode=0755,uid=0,gid=0";

/// `root` + host path `path` (absolute).
fn inside(root: &Path, path: &Path) -> PathBuf {
    root.join(path.strip_prefix("/").unwrap_or(path))
}

fn mount_point(root: &Path, path: &Path) -> Result<PathBuf, CellFailure> {
    use std::os::unix::fs::PermissionsExt;
    let target = inside(root, path);
    // Each directory made here gets 0755 whatever the umask: the launcher runs with 077 (service
    // hardening), and a 0700 `/etc` kept the app from everything below it – its own passwd and the
    // bound `/etc/ultar/locale` (CI `APPS` 10.12.2026: "/etc/passwd: Permission denied").
    let mut dir = root.to_path_buf();
    for part in target
        .strip_prefix(root)
        .map_err(|_| CellFailure::Mounts)?
        .components()
    {
        dir.push(part);
        if std::fs::symlink_metadata(&dir).is_err() {
            std::fs::create_dir(&dir).map_err(|_| CellFailure::Mounts)?;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755))
                .map_err(|_| CellFailure::Mounts)?;
        }
    }
    Ok(target)
}

/// A top-level link of the Linux area (merged `/usr`: `bin -> usr/bin`): only a
/// relative target that stays inside the area is made again; anything else is left out.
fn safe_link_target(target: &Path) -> bool {
    target.is_relative()
        && target.components().next().is_some()
        && target
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        && target.as_os_str().len() <= 64
}

/// An app from another system: the entries of the Linux area at `runtime` become the
/// cell's `/usr`, `/etc` … – directories bound read-only (`nosuid`, `nodev`), top-level
/// links made again as links. Nothing of the host's own system is bound.
fn bind_runtime(root: &Path, runtime: &Path) -> Result<(), CellFailure> {
    for entry in crate::foreign::RUNTIME_ENTRIES {
        let host = runtime.join(entry);
        let Ok(meta) = std::fs::symlink_metadata(&host) else {
            continue; // not in this area (e.g. lib32)
        };
        let at = root.join(entry);
        if meta.file_type().is_symlink() {
            let target = std::fs::read_link(&host).map_err(|_| CellFailure::Mounts)?;
            if safe_link_target(&target) {
                std::os::unix::fs::symlink(&target, &at).map_err(|_| CellFailure::Mounts)?;
            }
        } else if meta.is_dir() {
            std::fs::create_dir_all(&at).map_err(|_| CellFailure::Mounts)?;
            sys_cell::bind(&host, &at, BindMode::ReadOnly).map_err(|_| CellFailure::Mounts)?;
        }
    }
    Ok(())
}

/// Binds each existing host directory of `dirs` read-only.
fn bind_dirs(root: &Path, dirs: &[PathBuf]) -> Result<(), CellFailure> {
    for (n, dir) in dirs.iter().enumerate() {
        if !dir.is_dir() || dirs[..n].contains(dir) {
            continue; // not on this system (e.g. /lib64), or named twice: left out
        }
        let target = mount_point(root, dir)?;
        sys_cell::bind(dir, &target, BindMode::ReadOnly).map_err(|_| CellFailure::Mounts)?;
    }
    Ok(())
}

fn tmp_options(plan: &CellPlan) -> String {
    let owner = plan
        .identity
        .map(|(uid, gid)| format!(",uid={uid},gid={gid}"))
        .unwrap_or_default();
    format!("size={},mode=0700{owner}", plan.limits.tmp_bytes.max(65536))
}

/// One device node of the kernel at the same name below the cell's `/dev` tmpfs `target`
/// (skipped where the kernel has no such node).
fn bind_node(dev: &Path, target: &Path, node: &str) -> Result<(), CellFailure> {
    let source = dev.join(node);
    if !source.exists() {
        return Ok(());
    }
    let at = target.join(node);
    if let Some(dir) = at.parent() {
        std::fs::create_dir_all(dir).map_err(|_| CellFailure::Mounts)?;
    }
    std::fs::File::create(&at).map_err(|_| CellFailure::Mounts)?;
    sys_cell::bind(&source, &at, BindMode::Device).map_err(|_| CellFailure::Mounts)
}

/// The device nodes of the cell. `kept`: the kernel rights the cell keeps - with `sound` the node
/// of the sound card's streams is bound as well. The camera's nodes never: only the camera
/// service opens them (an app declaring the camera gets the service's socket, `plan.rs`).
fn devices(root: &Path, mode: DevMode, kept: u64) -> Result<(), CellFailure> {
    let dev = Path::new(sys_cell::DEV);
    match mode {
        DevMode::None => Ok(()),
        DevMode::DevTmpfs => {
            let target = mount_point(root, dev)?;
            sys_cell::mount_devtmpfs(&target).map_err(|_| CellFailure::Mounts)
        }
        DevMode::Binds => {
            let target = mount_point(root, dev)?;
            sys_cell::mount_tmpfs(&target, DEV_OPTIONS).map_err(|_| CellFailure::Mounts)?;
            for node in sys_cell::DEV_NODES {
                bind_node(dev, &target, node)?;
            }
            if kept & crate::perm::KERNEL_SOUND != 0 {
                bind_node(dev, &target, sys_cell::SOUND_NODE)?;
            }
            // terminals (a terminal app, apt's log): the cell's own only, see mount_ptys
            let _ = sys_cell::mount_ptys(&target);
            Ok(())
        }
    }
}

/// What Linux programs look for in `/dev` beside the nodes, in the cell's own (`dev`, before the
/// switch): their streams by name, and a place for shared memory (`shm_open`, named semaphores) –
/// the cell's private `/tmp`, with its limit and gone with it.
fn dev_links(dev: &Path) -> Result<(), CellFailure> {
    let shared = [("shm", TMP)];
    let links = sys_cell::STREAM_LINKS.iter().chain(&shared);
    links
        .into_iter()
        .try_for_each(|(name, to)| std::os::unix::fs::symlink(to, dev.join(name)))
        .map_err(|_| CellFailure::Mounts)
}

/// The directories an app from another system sees besides the Linux area, each read-only:
/// the bridge, the sockets of the sound server and (Android apps, and the system's own apps
/// that declare the camera) of the camera service, and a Windows program's own installer.
fn bind_foreign(root: &Path, plan: &CellPlan) -> Result<(), CellFailure> {
    let f = &plan.foreign;
    let binds = [
        (&f.bridge, crate::foreign::BRIDGE_IN_CELL),
        (&f.sound, crate::foreign::SOUND_IN_CELL),
        (&f.camera, crate::foreign::CAMERA_IN_CELL),
        (&f.setup, crate::foreign::SETUP_IN_CELL),
    ];
    for (dir, at) in binds {
        if let Some(dir) = dir.as_ref().filter(|d| d.is_dir()) {
            let target = mount_point(root, Path::new(at))?;
            sys_cell::bind(dir, &target, BindMode::ReadOnly).map_err(|_| CellFailure::Mounts)?;
        }
    }
    Ok(())
}

/// The cell's own user and group database (`/etc/passwd`, `/etc/group` in the cell's root tree,
/// never the host's): `root`, `nobody` and the app as `app` with its ids, home `/data`. Without
/// one, programs that ask who they are fail (Tor in the browser: "Error accessing passwd/group
/// databases", OFFEN-PLAN 7.20, Beelink 10.12.2026). The name is the same in every cell, so it
/// tells nothing about the app or the person. Left alone where the view already has the files.
fn user_db(root: &Path, identity: (u32, u32)) -> Result<(), CellFailure> {
    let (uid, gid) = identity;
    let files = [
        (
            "passwd",
            format!(
                "root:x:0:0:root:/:/nonexistent\nnobody:x:65534:65534:nobody:/:/nonexistent\n\
                 app:x:{uid}:{gid}:app:{DATA}:/nonexistent\n"
            ),
        ),
        (
            "group",
            format!("root:x:0:\nnogroup:x:65534:\napp:x:{gid}:\n"),
        ),
    ];
    let etc = mount_point(root, Path::new("/etc"))?;
    for (name, text) in files {
        let at = etc.join(name);
        if std::fs::symlink_metadata(&at).is_ok() {
            continue;
        }
        write_readable(&at, text.as_bytes()).map_err(|_| CellFailure::Mounts)?;
    }
    Ok(())
}

/// The device's name servers, for the same apps: they resolve names themselves (Rust std, libc),
/// and a cell sees neither `/run` nor the host's `/etc` (G1 14.12.2026: no names in apps).
/// With `live`, the folder the network service keeps them in, the app sees this folder at its place
/// and `/etc/resolv.conf` leads into it: an app that runs on while the device goes to another
/// network asks that one's servers (N-164). Not the file alone: the service puts a new one in the
/// place of the old, and a bind of the old one would stay with it. Without the folder: a copy.
fn name_servers(root: &Path, live: Option<&PathBuf>) -> Result<(), CellFailure> {
    let at = mount_point(root, Path::new("/etc"))?.join("resolv.conf");
    if std::fs::symlink_metadata(&at).is_ok() {
        return Ok(()); // the view brings its own
    }
    let done = if let Some(live) = live.filter(|dir| dir.is_dir()) {
        bind_dirs(root, std::slice::from_ref(live))?;
        std::os::unix::fs::symlink(live.join("resolv.conf"), &at)
    } else if let Some(text) = HOST_RESOLV.iter().find_map(|p| std::fs::read(p).ok()) {
        write_readable(&at, &text[..text.len().min(4096)])
    } else {
        Ok(())
    };
    done.map_err(|_| CellFailure::Mounts)
}

/// Largest database of an area the app is added to.
const MAX_DB: usize = 64 * 1024;

/// `text`, a database of the Linux area, with `line` after it; `None` where it names `id` already
/// (the Android area does) or is no small file of lines.
fn with_app(mut text: Vec<u8>, id: u32, line: &str) -> Option<Vec<u8>> {
    let id = id.to_string();
    let its = |l: &[u8]| l.split(|b| *b == b':').nth(2) == Some(id.as_bytes());
    if text.len() > MAX_DB || !text.ends_with(b"\n") || text.split(|b| *b == b'\n').any(its) {
        return None;
    }
    text.extend_from_slice(line.as_bytes());
    Some(text)
}

/// The database `name` of the area as it lies in the cell's `etc`. The scripts of an installed
/// package write this area: a link in the place of the file (or of the folder) names a file of the
/// device, which this process, before the switch and with the launcher's rights, would read for the
/// app – another app's data, another person's. Nothing behind a link is read.
fn area_db(root: &Path, name: &str) -> Option<Vec<u8>> {
    use rustix::fs::{open, openat, Mode, OFlags};
    use std::io::Read;
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let etc = open(root.join("etc"), flags | OFlags::DIRECTORY, Mode::empty()).ok()?;
    let file = std::fs::File::from(openat(&etc, name, flags, Mode::empty()).ok()?);
    let whole = file.metadata().ok()?;
    if !whole.is_file() || whole.len() > MAX_DB as u64 {
        return None;
    }
    let mut text = Vec::new();
    file.take(MAX_DB as u64 + 1).read_to_end(&mut text).ok()?;
    Some(text)
}

/// The Linux area knows no app: its databases with the app after them, laid over them in this cell
/// alone. Without a name programs that ask who they are fail (`ssh`: "No user exists for uid"), and
/// the X server of the cell, which lets its own user in by name, lets nobody in (OFFEN-PLAN 3.21).
/// The app starts without it too: it is no part of what confines the app.
fn area_user_db(root: &Path, (uid, gid): (u32, u32)) {
    let lines = [
        ("passwd", format!("app:x:{uid}:{gid}:app:{DATA}:/bin/sh\n")),
        ("group", format!("app:x:{gid}:\n")),
    ];
    for ((name, line), id) in lines.into_iter().zip([uid, gid]) {
        let text = area_db(root, name);
        let Some(text) = text.and_then(|text| with_app(text, id, &line)) else {
            continue;
        };
        let own = root.join(format!(".{name}"));
        if write_readable(&own, &text).is_ok() {
            let at = root.join("etc").join(name);
            let _ = sys_cell::bind(&own, &at, BindMode::ReadOnly);
        }
    }
}

/// Where the host keeps its name servers (ultar-netd, then the kernel's own DHCP).
const HOST_RESOLV: [&str; 2] = ["/run/ultar/net/resolv.conf", "/etc/resolv.conf"];

/// A new file with mode 0644 whatever the umask: the launcher runs with 077 (service hardening);
/// a database only its writer can read is the same as none for the app.
fn write_readable(at: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(at)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o644))?;
    file.write_all(bytes)
}

/// The places of the person the app may use.
fn bind_areas(root: &Path, plan: &CellPlan) -> Result<(), CellFailure> {
    for (host, name, rw) in &plan.areas {
        if !host.is_dir() || !super::valid_area_name(name) {
            continue; // not made on this system: the app shows the area as missing
        }
        let target = mount_point(root, &Path::new(AREAS).join(name))?;
        let mode = if *rw {
            BindMode::WritableNoExec
        } else {
            BindMode::ReadOnly
        };
        sys_cell::bind(host, &target, mode).map_err(|_| CellFailure::Mounts)?;
    }
    Ok(())
}

/// Builds the view at `plan.root` and switches to it (stage 2, pid 1 of
/// the cell, in its own mount namespace).
pub fn build(plan: &CellPlan) -> Result<(), CellFailure> {
    let root = &plan.root;
    sys_cell::mount_tmpfs(root, ROOT_OPTIONS).map_err(|_| CellFailure::Mounts)?;
    // the private /tmp first: a view directory below /tmp stays visible
    let tmp = mount_point(root, Path::new(TMP))?;
    sys_cell::mount_tmpfs(&tmp, &tmp_options(plan)).map_err(|_| CellFailure::Mounts)?;
    match &plan.foreign.runtime {
        Some(runtime) => {
            bind_runtime(root, runtime)?;
            plan.identity
                .iter()
                .for_each(|ids| area_user_db(root, *ids));
        }
        None => {
            let var_tmp = mount_point(root, Path::new(VAR_TMP))?;
            sys_cell::bind(&tmp, &var_tmp, BindMode::WritableNoExec)
                .map_err(|_| CellFailure::Mounts)?;
            bind_dirs(root, &plan.view)?;
            if let (true, Some(identity)) = (plan.own.user_db, plan.identity) {
                user_db(root, identity)?;
                name_servers(root, plan.own.names.as_ref())?;
            }
        }
    }
    bind_foreign(root, plan)?;
    let data = mount_point(root, Path::new(DATA))?;
    sys_cell::bind(&plan.data, &data, BindMode::WritableNoExec).map_err(|_| CellFailure::Mounts)?;
    if plan.namespaces.pid {
        let proc = mount_point(root, Path::new(sys_cell::PROC))?;
        sys_cell::mount_proc(&proc).map_err(|_| CellFailure::Mounts)?;
    }
    let kept = plan.limits.drop_rights.map_or(0, |drop| !drop);
    devices(root, plan.dev, kept)?;
    if plan.foreign.runtime.is_some() && plan.dev == DevMode::Binds {
        dev_links(&inside(root, Path::new(sys_cell::DEV)))?;
    }
    bind_dirs(root, &plan.shares)?;
    bind_areas(root, plan)?;
    if let Some(host) = plan.own.publish.as_ref().filter(|h| h.is_dir()) {
        let target = mount_point(root, Path::new(PUBLISH))?;
        sys_cell::bind(host, &target, BindMode::WritableNoExec).map_err(|_| CellFailure::Mounts)?;
    }
    if let Some(host) = plan.own.app.as_ref().filter(|h| h.is_dir()) {
        let target = mount_point(root, Path::new(crate::programs::IN_CELL))?;
        sys_cell::bind(host, &target, BindMode::ReadOnly).map_err(|_| CellFailure::Mounts)?;
    }
    let old = root.join(OLD);
    std::fs::create_dir(&old).map_err(|_| CellFailure::Root)?;
    sys_cell::pivot_root(root, &old).map_err(|_| CellFailure::Root)?;
    std::env::set_current_dir("/").map_err(|_| CellFailure::Root)?;
    let old = Path::new("/").join(OLD);
    sys_cell::detach(&old).map_err(|_| CellFailure::Root)?;
    std::fs::remove_dir(&old).map_err(|_| CellFailure::Root)?;
    sys_cell::remount_read_only(Path::new("/")).map_err(|_| CellFailure::Root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell::{CellLimits, ForeignBinds};
    use crate::manifest::Program;
    use ultar_sys::cell::Namespaces;

    #[test]
    fn the_cell_names_its_app_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("ulaunch-userdb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        user_db(&root, (20000, 20000)).unwrap();
        let passwd = std::fs::read_to_string(root.join("etc/passwd")).unwrap();
        assert!(
            passwd.contains("app:x:20000:20000:app:/data:/nonexistent\n"),
            "{passwd}"
        );
        assert_eq!(passwd.lines().count(), 3);
        let group = std::fs::read_to_string(root.join("etc/group")).unwrap();
        assert!(group.contains("app:x:20000:\n"), "{group}");
        // a view that brings its own files keeps them
        std::fs::write(root.join("etc/passwd"), "own\n").unwrap();
        user_db(&root, (20001, 20001)).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("etc/passwd")).unwrap(),
            "own\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_area_gets_the_app_after_its_own_users() {
        let area = b"root:x:0:0:root:/root:/bin/bash\n".to_vec();
        let line = "app:x:20000:20000:app:/data:/bin/sh\n";
        let text = with_app(area.clone(), 20000, line).unwrap();
        assert_eq!(text, [&area[..], line.as_bytes()].concat());
        // it is there already, as in the Android area; a file that is none
        assert_eq!(with_app(text, 20000, line), None);
        assert_eq!(with_app(b"root:x:0:0".to_vec(), 20000, line), None);
        assert_eq!(with_app(vec![b'\n'; MAX_DB + 1], 20000, line), None);
    }

    /// The script of a package may put a link in the place of the area's database (or of its
    /// folder): the file of the device it names – another app's – never comes into the cell.
    #[test]
    fn a_link_in_the_area_brings_no_file_of_the_device_into_the_cell() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!("ulaunch-areadb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (root, other) = (dir.join("cell"), dir.join("other-app"));
        std::fs::create_dir_all(root.join("etc")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("passwd"), "of another app\n").unwrap();
        symlink(other.join("passwd"), root.join("etc/passwd")).unwrap();
        std::fs::write(root.join("etc/group"), "root:x:0:\n").unwrap();
        assert_eq!(area_db(&root, "passwd"), None);
        assert_eq!(area_db(&root, "group"), Some(b"root:x:0:\n".to_vec()));
        std::fs::remove_dir_all(root.join("etc")).unwrap();
        symlink(&other, root.join("etc")).unwrap();
        assert_eq!(area_db(&root, "passwd"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn paths_inside_the_root_and_tmp_options() {
        assert_eq!(
            inside(Path::new("/c"), Path::new("/usr/lib")),
            PathBuf::from("/c/usr/lib")
        );
        let mut plan = CellPlan {
            identity: Some((20001, 20001)),
            group_dir: None,
            namespaces: Namespaces::default(),
            net_guard: None,
            root: "/c".into(),
            data: "/d".into(),
            view: Vec::new(),
            shares: Vec::new(),
            areas: Vec::new(),
            own: Default::default(),
            groups: Vec::new(),
            dev: DevMode::None,
            limits: CellLimits {
                tmp_bytes: 64 << 20,
                drop_rights: None,
                nproc: None,
                syscalls: None,
                more_windows: false,
            },
            foreign: ForeignBinds::default(),
            program: Program {
                exec: "/bin/x".into(),
                args: Vec::new(),
            },
        };
        assert_eq!(
            tmp_options(&plan),
            "size=67108864,mode=0700,uid=20001,gid=20001"
        );
        plan.identity = None;
        plan.limits.tmp_bytes = 1;
        assert_eq!(tmp_options(&plan), "size=65536,mode=0700");
        // nothing to do without a /dev
        assert_eq!(
            devices(Path::new("/nonexistent"), DevMode::None, u64::MAX),
            Ok(())
        );
    }

    #[test]
    fn only_inner_links_of_the_linux_area_are_made() {
        assert!(safe_link_target(Path::new("usr/bin")));
        for bad in ["/usr/bin", "../usr", "usr/../../etc", "./usr", ""] {
            assert!(!safe_link_target(Path::new(bad)), "{bad}");
        }
    }
}
