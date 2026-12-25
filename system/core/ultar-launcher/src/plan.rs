//! From an installed app to the plan of its cell: which namespaces, which
//! view, which limits, which user – each decided by the platform, the
//! profile and the grants, never by the app.

use crate::appid::AppId;
use crate::cell::{view, CellLimits, CellPlan, DevMode, ForeignBinds, NetGuard};
use crate::datadir;
use crate::error::{LaunchError, PackageError};
use crate::launcher::Core;
use crate::manifest::{Manifest, Restart};
use crate::perm::Permission;
use crate::platform::Feature;
use crate::store::Entry;
use std::collections::BTreeMap;
use ultar_bus::messages::launcher::Role;
use ultar_init::groups::GroupTree;
use ultar_init::spec::Slice;
use ultar_sys::cell::Namespaces;

/// Environment of the app (nothing of the launcher's own).
pub const PATH: &str = "/usr/bin:/bin";
/// The apps' variable naming the bus socket (only set for apps that declare bus access).
pub const BUS_ENV: &str = "ULTAR_BUS_SOCKET";
/// The apps' variable naming where the file areas are (only set for apps that have some).
pub const AREAS_ENV: &str = "ULTAR_AREAS";
/// Tells an app that declares the camera where the camera service's socket is.
pub const CAMERA_ENV: &str = "ULTAR_CAMERA";
/// Name of the camera service's socket in its directory.
pub const CAMERA_SOCKET: &str = "camera.sock";
/// The apps' variables naming the compositor's socket (`[paths] compositor_socket`; the
/// second name is the one the Store and App-Builder read).
/// Tells an app that the compositor knows pointer shapes (`ultar_surface::proto::Request::SetCursorShape`).
pub const POINTER_SHAPES_ENV: &str = "ULTAR_POINTER_SHAPES";
const COMPOSITOR_ENVS: [&str; 2] = ["ULTAR_COMPOSITOR", "ULTAR_COMPOSITOR_SOCKET"];
/// The apps' variable naming their publish directory (only set for apps that have one).
pub const PUBLISH_ENV: &str = "ULTAR_PUBLISH";
/// File name of the apps' bus socket inside `app_bus`.
pub const BUS_SOCKET: &str = "bus.sock";
/// The compositor's variable for the activation token.
pub const ACTIVATION_ENV: &str = "ULTAR_ACTIVATION_TOKEN";

/// Share of a busy machine (`cpu.weight`) of an app's background service; its window has the
/// 100 of a group nobody set anything for.
const SERVICE_WEIGHT: &str = "30";

/// What a start needs.
pub(crate) struct Prepared {
    pub(crate) plan: CellPlan,
    pub(crate) env: Vec<(String, String)>,
    pub(crate) restart: Option<Restart>,
    pub(crate) room: Room,
}

/// The memory of an app in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Room {
    /// What the manifest asks for: one window, and its background service.
    pub(crate) each: u64,
    /// The most an app of its profile gets.
    pub(crate) most: u64,
}

impl Room {
    /// `memory.max` of the app's group with `windows` windows: each further one is another process
    /// with as much of its own ([`crate::open::Further`]).
    pub(crate) fn of(self, windows: u64) -> u64 {
        let all = self.each.saturating_mul(windows.max(1));
        all.min(self.most.max(self.each))
    }
}

fn group(
    core: &Core,
    id: &AppId,
    role: Role,
    memory: u64,
    pids: u32,
) -> Result<Option<std::path::PathBuf>, LaunchError> {
    let wanted = core
        .platform
        .require(Feature::Groups, &core.config.accept_missing);
    if !wanted.map_err(LaunchError::Platform)? {
        return Ok(None);
    }
    let Some(root) = &core.config.paths.group_root else {
        return Err(LaunchError::Platform(Feature::Groups));
    };
    let limits = BTreeMap::from([
        ("memory.max".to_owned(), memory.to_string()),
        ("pids.max".to_owned(), pids.to_string()),
    ]);
    // a tree without the limit files (Linux without the controllers) is
    // refused by `prepare`: the app does not start unlimited
    // the limits hold for the app as a whole; each role gets a group of its
    // own below, so the hard end of one role never ends the other (R2-3)
    match GroupTree::detect(root).prepare(Slice::Apps, id.as_str(), &limits) {
        Ok(Some(prepared)) => {
            let dir = prepared.dir.join(role.word());
            match std::fs::create_dir(&dir) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                    Err(LaunchError::Platform(Feature::Groups))
                }
                _ => {
                    // (a kernel without the file lets both run alike)
                    let weight = dir.join("cpu.weight");
                    if role == Role::Service && weight.is_file() {
                        let _ = std::fs::write(weight, SERVICE_WEIGHT);
                    }
                    Ok(Some(dir))
                }
            }
        }
        _ => Err(LaunchError::Platform(Feature::Groups)),
    }
}

fn program(
    manifest: &Manifest,
    role: Role,
    entry: &Entry,
) -> Result<(crate::manifest::Program, Option<Restart>), LaunchError> {
    match role {
        Role::Ui => Ok((manifest.ui.clone(), None)),
        Role::Service => {
            let (program, restart, _) = manifest.service.clone().ok_or(LaunchError::NotDeclared)?;
            if !entry.granted.has(Permission::Background) {
                return Err(LaunchError::NotGranted(Permission::Background));
            }
            Ok((program, Some(restart)))
        }
    }
}

/// The app's environment; `host_data`: its data directory when it runs
/// without a cell (else it sees `/data` and `/tmp`).
fn environment(
    id: &AppId,
    role: Role,
    host_data: Option<&std::path::PathBuf>,
    opening: &crate::open::Opening,
) -> Vec<(String, String)> {
    let (home, tmp) = match host_data {
        Some(data) => (
            data.to_string_lossy().into_owned(),
            std::env::temp_dir().to_string_lossy().into_owned(),
        ),
        None => (view::DATA.to_owned(), view::TMP.to_owned()),
    };
    let mut env = vec![
        ("PATH".to_owned(), PATH.to_owned()),
        crate::caches::variable(&home),
        ("HOME".to_owned(), home),
        ("TMPDIR".to_owned(), tmp),
        ("ULTAR_APP_ID".to_owned(), id.to_string()),
        // this system's compositor takes `SetCursorShape`; an app asks for pointer shapes only where it is told
        // so (an older compositor ends a client that sends a request it does not know)
        (POINTER_SHAPES_ENV.to_owned(), "1".to_owned()),
    ];
    if let Some(token) = opening.token.filter(|t| *t != 0 && role == Role::Ui) {
        env.push((ACTIVATION_ENV.to_owned(), token.to_string()));
    }
    // checked before (`open::check`): data for the app, nothing else
    if let Some(uri) = &opening.uri {
        env.push((crate::open::OPEN_ENV.to_owned(), uri.clone()));
    }
    env
}

/// Where the cell's device nodes come from.
pub(crate) fn dev_mode(cell: bool, platform: &crate::platform::Platform) -> DevMode {
    match (cell, platform.file_binds, platform.ultar) {
        (false, _, _) => DevMode::None,
        (true, true, _) => DevMode::Binds,
        (true, false, true) => DevMode::DevTmpfs,
        (true, false, false) => DevMode::None,
    }
}

/// The directory the app may publish to for the system: only a system app the operator
/// names in `publishers`, only in a cell; `None` when it cannot be made (nothing published).
fn publish_dir(
    core: &Core,
    id: &AppId,
    entry: &Entry,
    owner: Option<datadir::Owner>,
    cell: bool,
) -> Option<std::path::PathBuf> {
    let root = core.config.paths.apps.publish_root.as_ref()?;
    let named = core.config.publishers.iter().any(|p| p == id.as_str());
    let system = entry.profile == crate::profile::ProfileName::System;
    if !(cell && named && system) {
        return None;
    }
    datadir::ensure_publish_dir(root, id.as_str(), owner).ok()
}

/// The network of a start: `(own network namespace, "internet only" barrier)`.
///
/// * Without the `network` permission: a namespace of its own – only its own loopback.
/// * With it, in the system profile (KM Code Craft's own apps, e.g. the browser that must open a router's
///   page): the host's network as before.
/// * With it, in any other profile: a namespace of its own with the barrier – the internet, but no host
///   loopback, no address of the device, no LAN, broadcast or multicast (`docs/archiv/integration/zell-netz.md`);
///   with `network.local` as well the devices of the local network, by the wider form of the barrier.
///   A kernel without the barrier stops the start unless the operator accepted `net-guard`.
fn network(
    platform: &crate::platform::Platform,
    accepted: &[Feature],
    entry: &Entry,
) -> Result<(bool, Option<NetGuard>), LaunchError> {
    if !entry.granted.has(Permission::Network) {
        let own = platform
            .require(Feature::Net, accepted)
            .map_err(LaunchError::Platform)?;
        return Ok((own, None));
    }
    if entry.profile == crate::profile::ProfileName::System {
        return Ok((false, None));
    }
    let own = platform
        .require(Feature::Net, accepted)
        .map_err(LaunchError::Platform)?;
    let guard = platform
        .require(Feature::NetGuard, accepted)
        .map_err(LaunchError::Platform)?;
    let both = own && guard;
    let reach = if entry.granted.has(Permission::LocalNetwork) {
        NetGuard::Lan
    } else {
        NetGuard::Internet
    };
    Ok((both, both.then_some(reach)))
}

/// An app from another system (`foreign.rs`): every isolation feature is required –
/// `accept_missing` never counts. The network is a namespace of its own: empty without the
/// permission, with it behind the kernel's "internet only" barrier (`network` above, but
/// strictly) – in its wider form when the person allowed the local network (`lan`): a kernel that
/// does not know it starts no such cell. Returns `(own network namespace, barrier)`.
fn foreign_isolation(
    platform: &crate::platform::Platform,
    entry: &Entry,
    lan: bool,
) -> Result<(bool, Option<NetGuard>), LaunchError> {
    for feature in [
        Feature::Ids,
        Feature::Cell,
        Feature::Groups,
        Feature::Net,
        Feature::DeviceBinds,
    ] {
        platform
            .require_strictly(feature)
            .map_err(LaunchError::Platform)?;
    }
    if entry.granted.has(Permission::Network) {
        platform
            .require_strictly(Feature::NetGuard)
            .map_err(LaunchError::Platform)?;
        let guard = if lan {
            NetGuard::Lan
        } else {
            NetGuard::Internet
        };
        Ok((true, Some(guard)))
    } else {
        Ok((true, None))
    }
}

/// What differs in the cell of an app from another system: the Linux area instead of
/// the system's view, the bridge, its environment, never the bus.
fn foreign_cell(
    core: &Core,
    id: &AppId,
    plan: &mut CellPlan,
    env: &mut Vec<(String, String)>,
) -> Result<(), LaunchError> {
    let runtime = core
        .config
        .paths
        .foreign
        .runtime
        .clone()
        .filter(|r| r.join("usr").is_dir())
        .ok_or(LaunchError::StartFailed)?;
    let bridge = core
        .config
        .paths
        .foreign
        .bridge
        .clone()
        .filter(|b| b.join(crate::foreign::BRIDGE_PROGRAM).is_file());
    plan.view.clear();
    plan.foreign.runtime = Some(runtime);
    let more = crate::foreign::environment(core.look.lang(), &plan.program.exec);
    plan.program = crate::foreign::bridged(&plan.program, bridge.is_some());
    plan.foreign.bridge = bridge;
    // sound: only with the bridge directory (it holds the program that plays)
    plan.foreign.sound = core
        .config
        .paths
        .foreign
        .sound
        .clone()
        .filter(|s| plan.foreign.bridge.is_some() && s.is_dir());
    plan.foreign.camera = crate::foreign::camera_dir(id, core.config.paths.foreign.camera.as_ref());
    plan.foreign.setup = core
        .config
        .paths
        .foreign
        .setup
        .as_ref()
        .and_then(|root| crate::foreign::setup_dir(root, id));
    plan.own.publish = None;
    // only the compositor's directory of the shared ones; the apps' bus never
    if let Some(app_bus) = &core.config.paths.app_bus {
        plan.shares.retain(|dir| dir != app_bus);
    }
    env.retain(|(k, _)| k != "PATH");
    env.extend(more);
    Ok(())
}

/// The kernel rights an app keeps (`declared` in its manifest, `allowed` by its profile),
/// and whether it gets the camera service's socket (it declares the camera as a device and
/// its profile offers it). The kernel right `camera` is never kept: the camera service
/// alone opens the camera ([`camera_socket`], OFFEN-PLAN 7.10).
pub fn kept_rights(declared: u64, allowed: u64, camera: bool, offered: bool) -> (u64, bool) {
    let rights = declared & allowed & !crate::perm::KERNEL_CAMERA;
    (rights, camera && offered)
}

/// The camera service's directory `dir` as an app sees it: bound into its cell (the bind)
/// or where it is without a cell; and the socket it is told in `ULTAR_CAMERA`.
pub fn camera_socket(
    dir: &std::path::Path,
    cell: bool,
) -> (Option<std::path::PathBuf>, std::path::PathBuf) {
    if cell {
        let seen = std::path::Path::new(crate::foreign::CAMERA_IN_CELL);
        (Some(dir.to_path_buf()), seen.join(CAMERA_SOCKET))
    } else {
        (None, dir.join(CAMERA_SOCKET))
    }
}

/// The plan for `role` of the installed app `id`.
pub(crate) fn prepare(
    core: &Core,
    id: &AppId,
    role: Role,
    opening: &crate::open::Opening,
) -> Result<Prepared, LaunchError> {
    let entry = core.installed(id)?.clone();
    let manifest = core.manifest(id)?;
    let (mut program, restart) = program(&manifest, role, &entry)?;
    // `[open] page_arg`: the page of the URI as the app's own argument (checked words only).
    if let (Role::Ui, Some(arg), Some(page)) = (
        role,
        manifest.open.page_arg.as_ref(),
        opening.uri.as_deref().and_then(crate::open::page),
    ) {
        program.args.push(arg.clone());
        program.args.push(page.to_owned());
    }
    let (platform, accepted) = (&core.platform, &core.config.accept_missing);
    let foreign = entry.profile == crate::profile::ProfileName::Foreign;
    if foreign && role != Role::Ui {
        return Err(LaunchError::NotDeclared);
    }
    let foreign_net = if foreign {
        Some(foreign_isolation(platform, &entry, manifest.lan)?)
    } else {
        None
    };
    let cell = platform
        .require(Feature::Cell, accepted)
        .map_err(LaunchError::Platform)?;
    let (isolate_net, net_guard) = match foreign_net {
        Some(both) => both,
        None => network(platform, accepted, &entry)?,
    };
    let profile = entry.profile.profile().of(id);
    let limits = profile
        .limits(&manifest.limits)
        .map_err(|e| LaunchError::Package(PackageError::Profile(e)))?;
    let owner = core.owner(entry.uid)?;
    let data = datadir::ensure_app_dir(&core.config.paths.data_root, id.as_str(), owner)
        .map_err(|_| LaunchError::StartFailed)?;
    let root = core
        .config
        .paths
        .cell_root
        .join(format!("{id}-{}", role.word()));
    datadir::ensure_private_dir(&root).map_err(|_| LaunchError::StartFailed)?;
    let room = Room {
        each: limits.memory_bytes,
        most: u64::from(profile.memory_max_mb) << 20,
    };
    // the service of an app starts beside its windows: they keep the room they have
    let windows = core.instances.get(&(id.clone(), Role::Ui));
    let windows = windows
        .and_then(|i| i.more.as_ref())
        .map_or(1, |m| m.windows);
    let group_dir = group(core, id, role, room.of(windows), limits.pids)?;
    let dev = dev_mode(cell, platform);
    let (keep, camera) = kept_rights(
        manifest.kernel_rights,
        profile.kernel_rights,
        manifest.camera,
        profile.camera,
    );
    // the apps' bus socket only for an app whose signed manifest declares bus access (the broker
    // knows it by its user id from the launcher's app map; nobody else is let in there)
    let mut shares = core.config.shares.clone();
    let bus = core
        .declares_bus(&manifest)
        .then_some(())
        .and(core.config.paths.app_bus.clone());
    if let Some(dir) = &bus {
        shares.push(dir.clone());
    }
    // the user's file areas: system apps only, each one the manifest declares (areas.rs)
    let (mut areas, mut groups) = (Vec::new(), Vec::new());
    // system apps declare their areas; an app from another system gets the folders the
    // person chose for it in the system dialog (written into its manifest by the service)
    let may_have_areas = matches!(
        entry.profile,
        crate::profile::ProfileName::System | crate::profile::ProfileName::Foreign
    );
    if let (true, Some(root), Some(group)) = (
        may_have_areas && cell,
        &core.config.paths.areas_root,
        core.config.areas_group,
    ) {
        for (name, rw) in crate::areas::declared(&manifest.files) {
            areas.push((crate::areas::host(root, &name), name, rw));
        }
        // the drives: the folder the kernel mounts them below – writable for a system app
        // that declares `removable:rw` (the kernel itself writes only removable drives, the
        // disks of other systems stay read-only whatever the bind says, OFFEN-PLAN 9.9d)
        if let (true, Some(drives)) = (
            crate::areas::wants_drives(&manifest.files),
            &core.config.paths.apps.drives_root,
        ) {
            let rw = crate::areas::drives_writable(&manifest.files);
            areas.push((drives.clone(), crate::areas::DRIVES.to_owned(), rw));
        }
        if !areas.is_empty() {
            groups.push(group);
        }
    }
    let publish = publish_dir(core, id, &entry, owner, cell);
    // the payload of its package: in a cell at /app, without one where it lies on the host
    let app = core
        .config
        .paths
        .apps
        .programs_root
        .as_ref()
        .map(|root| crate::programs::dir(root, id))
        .filter(|dir| !foreign && dir.is_dir());
    if !cell {
        program.exec = crate::programs::on_host(&program.exec, app.as_deref());
    }
    // only a native app granted the network asks names itself, and gets a user database (Tor asks
    // who it is)
    let networked = cell && !foreign && entry.granted.has(Permission::Network);
    let names = core.config.paths.apps.names.clone();
    let mut plan = CellPlan {
        identity: owner.map(|o| (o.uid, o.gid)),
        group_dir,
        namespaces: Namespaces {
            mount: cell,
            pid: cell,
            net: isolate_net,
            ipc: cell && platform.ipc,
        },
        net_guard,
        root,
        data: data.clone(),
        view: core.config.system_view.clone(),
        shares,
        areas: areas.clone(),
        own: crate::cell::OwnDirs {
            publish: publish.clone(),
            app: app.filter(|_| cell),
            user_db: networked,
            names: names.filter(|_| networked),
        },
        groups,
        dev,
        limits: CellLimits {
            tmp_bytes: limits.tmp_bytes,
            drop_rights: platform.ultar.then_some(!keep),
            nproc: Some(u64::from(limits.pids)),
            // every app in a cell on the Ultar kernel: the profile "app" (security roadmap S4)
            syscalls: (platform.ultar && cell).then_some(ultar_sys::sysfilter::Profil::App),
            more_windows: role == Role::Ui && !foreign && manifest.open.extra_process,
        },
        foreign: ForeignBinds::default(),
        program,
    };
    let mut env = environment(id, role, if cell { None } else { Some(&data) }, opening);
    // the person's language, theme, accent and text size
    env.extend(core.look.env());
    // its own per-app id of this installation (never the device code or hardware data)
    env.extend(crate::ident::env(core.ident.as_ref(), id));
    if let Some(dir) = bus {
        env.push((
            BUS_ENV.to_owned(),
            dir.join(BUS_SOCKET).to_string_lossy().into_owned(),
        ));
    }
    if let (false, Some(socket)) = (foreign, &core.config.paths.apps.compositor_socket) {
        for name in COMPOSITOR_ENVS {
            env.push((name.to_owned(), socket.to_string_lossy().into_owned()));
        }
    }
    if !areas.is_empty() {
        env.push((AREAS_ENV.to_owned(), view::AREAS.to_owned()));
    }
    if let Some(dir) = core
        .config
        .paths
        .apps
        .camera
        .as_ref()
        .filter(|_| camera && !foreign)
    {
        let (bind, socket) = camera_socket(dir, cell);
        plan.foreign.camera = bind;
        env.push((CAMERA_ENV.to_owned(), socket.to_string_lossy().into_owned()));
    }
    if publish.is_some() {
        env.push((PUBLISH_ENV.to_owned(), view::PUBLISH.to_owned()));
    }
    if foreign {
        foreign_cell(core, id, &mut plan, &mut env)?;
    }
    Ok(Prepared {
        plan,
        env,
        restart,
        room,
    })
}
