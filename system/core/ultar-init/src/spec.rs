//! Service files: `/etc/ultar/services/*.toml` (and the services of
//! installed apps below `/data/ultar/services`).
//!
//! Every key is checked (`deny_unknown_fields`); a file that does not
//! parse, names an unknown right or an impossible identity is refused as a
//! whole and the service does not exist – a typo never widens what a
//! service may do.
//!
//! What a service runs as:
//!
//! | Key | Meaning | Default |
//! |---|---|---|
//! | `user`, `group` | user and group id | init's own (root); `group` defaults to `user` |
//! | `groups` | supplementary group ids (≤ 16) | none |
//! | `rights` | kernel rights the service keeps (names, see [`RIGHT_NAMES`]; `all` only with the administrator's override in `init.toml`) | none |
//! | `id_window` | `"lo-hi"`: the only ids the right `set_id` (and `kill_any`) still reaches besides the service's own (Ultar kernel, `kernel/ultar-kern/src/cred.rs` `IdWindow`) | all ids |
//! | `id_window_cell_root` | `true`: the window also reaches id 0, but only while the process sits in a cell (a confined view) – for a service that is root of its cells, never of the host tree (`ultar-foreign`, SA-3 N-01); only beside `id_window` | `false` |
//! | `id_window_files` | `true`: the window bounds the right `file_admin` as a whole – entries of the users in the window (and of the service itself), device nodes and `/run/ultar`; no file of root, a person or another service (kernel `cred.rs` `IdWindow::files`, SECURITY-AUDIT V-06/V-15). Only beside `id_window` |
//! | `geraete` | `["vvvv:dddd", …]` (hex, ≤ 2): the only PCI devices the right `device_handle` binds (Ultar kernel, `kernel/ultar-kern/src/svcdev/pci.rs`); only beside that right | none |
//! | `slice` | memory group parent: `system`, `session`, `apps` | `system` |
//! | `[cgroup]` | limits written into its group (`memory.max`, `pids.max`, …) | none |
//! | `dirs` | directories created for it, owned by it, mode `0700` | none |
//! | `public_dirs` | the same with mode `0755` (others may pass through to its sockets) | none |
//! | `owners_kept` | folders below its own whose entries keep their owners: at every start what lies below `dirs` and `public_dirs` is handed to the service, but not these (the Linux area of `foreign`: its files belong to root and the packages' users) | none |
//! | `root_on_linux` | on a kernel without rights (Linux) the service stays root instead of `user` – its rights would not survive the change of user there | `false` |
//! | `syscalls` | system call filter profile of the Ultar kernel (`app`; `time`/`mount` add the one call of the right `set_time`/`mount`, `cell` the four calls that build cells under the right `mount`, see `ultar-sysfilter`): every call outside it is `EPERM`; set last before the program runs, inherited by its children, never widened | none |
//! | `netz` | `"aus"`: no internet socket for it and its children on the Ultar kernel (`EACCES`, loopback included; Unix sockets stay), never taken back; `"an"`: it needs the network. Every shipped file says one of the two (`tests/shipped_services.rs`) | the network, named in the start record (`netz=ohne-angabe`) |
//! | `notify` | started only when it reports `READY` | `false` |
//! | `start_timeout_ms`, `stop_timeout_ms` | deadlines for readiness and for a stop | 10 s, `shutdown_grace_ms` |

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Names of the kernel rights a service file may keep, in bit order
/// (`kernel/ultar-kern/src/isolation/rights.rs`).
pub const RIGHT_NAMES: [&str; 20] = [
    "mount",
    "net_admin",
    "load_driver",
    "kill_any",
    "set_time",
    "raw_device",
    "reboot",
    "manage_groups",
    "set_id",
    "file_admin",
    "bluetooth",
    "input_inject",
    "sound",
    "camera",
    "cell_chown",
    "compute",
    "device_nodes",
    "device_handle",
    "device_consent",
    "late_files",
];
/// The services that may keep the internal right `compute` (the GPU's and the NPU's nodes: model,
/// speech, text recognition): fixed here, at the factory – any other name asking for it is refused.
pub const COMPUTE_SERVICES: [&str; 3] = ["llm", "voiced", "ocrd"];
/// The services that may keep the internal right `device_nodes` (group and mode of device nodes
/// below `/dev`): fixed here like [`COMPUTE_SERVICES`].
pub const DEVICE_NODE_SERVICES: [&str; 1] = ["seat"];
/// The services that may keep the internal right `device_consent` (which devices on a USB4 port may have
/// PCIe): fixed here like [`COMPUTE_SERVICES`].
pub const DEVICE_CONSENT_SERVICES: [&str; 1] = ["devd"];
/// The services that may keep the internal right `late_files` (`close` does not wait for the medium
/// for new files in an unfinished folder): the one that unpacks Linux areas, fixed here like
/// [`COMPUTE_SERVICES`].
pub const LATE_FILE_SERVICES: [&str; 1] = ["foreign"];
/// Mask of every right the kernel knows.
pub const ALL_RIGHTS: u64 = 0xfffff;
/// The services that may keep the right `device_handle` (drive a PCI device from user mode, ADR
/// `adr-treiber-benutzermodus`): the driver processes, fixed here like [`COMPUTE_SERVICES`].
pub const DEVICE_HANDLE_SERVICES: [&str; 17] = [
    "zufallsquelle",
    "netztreiber",
    "netztreiber-e610",
    "netztreiber-e610-b",
    "netztreiber-e1000",
    "usbtreiber",
    "netztreiber-rtl8139",
    "tontreiber",
    "netztreiber-vmxnet3",
    "netztreiber-igb",
    "anzeigetreiber",
    "netztreiber-rtl8168",
    "netztreiber-ixgbe",
    "usb4treiber",
    "wlantreiber",
    "usbtreiber-b",
    "npu-treiber",
];
/// Most devices in a service's device window (`geraete`).
pub const MAX_DEVICES: usize = 2;
/// Default deadline for `READY`.
pub const DEFAULT_START_TIMEOUT_MS: u64 = 10_000;
/// Longest accepted deadline (start or stop).
pub const MAX_TIMEOUT_MS: u64 = 600_000;
/// Most dependencies, directories or environment entries of one service.
pub const MAX_LIST: usize = 32;

/// When a service is started again after it ended.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Restart {
    /// Always (with back-off).
    #[default]
    Always,
    /// Only after a failure (exit code ≠ 0 or a signal).
    OnFailure,
    /// Never.
    Never,
    /// Always, and never given up: a crash loop only stretches the pause to the longest
    /// back-off (the lock screen: a session must never stay locked without one, see
    /// docs/archiv/COMPOSITOR.md §8a).
    Essential,
    /// Only after a failure, and never given up for good: after a crash loop the device rests
    /// [`crate::unit::DRIVER_REST`], then its driver gets one more try each time (a driver process:
    /// what crashed it – a peer, a stick, the device itself – may be gone by then).
    Driver,
}

/// Parent of the service's memory group.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Slice {
    /// System services (the kernel never refuses or ends them first).
    #[default]
    System,
    /// The user's session (the surface).
    Session,
    /// Apps.
    Apps,
    /// Short-lived cells the launcher builds for foreign work (computing jobs of the
    /// device mesh). No service file can name it.
    #[serde(skip_deserializing)]
    Cells,
}

impl Slice {
    /// Directory name in the group tree.
    pub const fn dir(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Session => "session",
            Self::Apps => "apps",
            Self::Cells => "cells",
        }
    }
}

#[path = "spec_keys.rs"]
mod keys;
pub use keys::KEYS;
#[path = "spec_confine.rs"]
mod confine;
#[path = "spec_error.rs"]
mod error;
pub use error::SpecError;
#[path = "spec_checks.rs"]
mod checks;
use checks::{check_lists, check_rights, check_switch, description, profile_table, timeout};

/// A service file as written.
#[derive(Debug, Deserialize, Clone)]
struct ServiceFile {
    #[serde(default)]
    name: String,
    #[serde(flatten)]
    program: Program,
    #[serde(flatten)]
    life: LifeFile,
    #[serde(flatten)]
    confine: ConfineFile,
}

/// What runs.
#[derive(Debug, Deserialize, Clone, PartialEq, Eq)]
pub struct Program {
    /// Program.
    pub exec: String,
    /// Arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// Extra environment.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Working directory.
    #[serde(default)]
    pub workdir: Option<String>,
    /// Standard streams on `/dev/console` instead of the log service.
    #[serde(default)]
    pub console: bool,
    /// Run in the Ubuntu compatibility area.
    #[serde(default)]
    pub compat: bool,
}

#[derive(Debug, Deserialize, Clone)]
struct LifeFile {
    #[serde(default)]
    restart: Restart,
    #[serde(default)]
    after: Vec<String>,
    #[serde(default)]
    oneshot: bool,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    manual: bool,
    #[serde(default)]
    switch: Option<String>,
    #[serde(default)]
    wake: Vec<String>,
    #[serde(default)]
    idle_stop: Option<u32>,
    #[serde(default)]
    editions: Vec<String>,
    #[serde(default)]
    profiles: Option<BTreeMap<String, ProfileStart>>,
    #[serde(default)]
    notify: bool,
    #[serde(default)]
    start_timeout_ms: Option<u64>,
    #[serde(default)]
    stop_timeout_ms: Option<u64>,
}

#[derive(Debug, Deserialize, Clone)]
struct ConfineFile {
    #[serde(default)]
    user: Option<u32>,
    #[serde(default)]
    group: Option<u32>,
    #[serde(default)]
    groups: Vec<u32>,
    #[serde(default)]
    rights: Vec<String>,
    #[serde(default)]
    id_window: Option<String>,
    #[serde(default)]
    id_window_cell_root: bool,
    #[serde(default)]
    id_window_files: bool,
    #[serde(default)]
    geraete: Vec<String>,
    #[serde(default)]
    slice: Slice,
    #[serde(default)]
    cgroup: BTreeMap<String, String>,
    #[serde(flatten)]
    folders: FolderKeys,
    #[serde(default)]
    root_on_linux: bool,
    #[serde(default)]
    syscalls: Option<String>,
    #[serde(default)]
    netz: Option<Netz>,
}

/// The folders of a service.
#[derive(Debug, Deserialize, Clone)]
struct FolderKeys {
    #[serde(default)]
    dirs: Vec<String>,
    #[serde(default)]
    public_dirs: Vec<String>,
    #[serde(default)]
    owners_kept: Vec<String>,
}

impl FolderKeys {
    /// Those the service gets as its own.
    fn own(&self) -> impl Iterator<Item = &String> {
        self.dirs.iter().chain(&self.public_dirs)
    }
}

/// Whether a service may open internet sockets (`netz`).
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Netz {
    /// It needs the network.
    An,
    /// No internet sockets, for it and every child (Ultar kernel).
    Aus,
}

/// How a service starts in a boot profile (`[profiles]` of a service file).
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProfileStart {
    /// Started with the system.
    Start,
    /// Started only on request.
    Manual,
}

/// Longest `description` in bytes.
pub const MAX_DESCRIPTION: usize = 120;

/// The boot profile of an ordinary start.
pub const SYSTEM_PROFILE: &str = "system";
/// Most profiles one service file names.
pub const MAX_PROFILES: usize = 8;

/// When a service runs and how it is started and stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Life {
    /// Restart policy.
    pub restart: Restart,
    /// Services that must be running (or, one-shot, done) first.
    pub after: Vec<String>,
    /// Runs once; dependants start after it ended successfully.
    pub oneshot: bool,
    /// What the service does, for the log (`description`, at most
    /// [`MAX_DESCRIPTION`] bytes, no control characters): a one-shot step's
    /// start and end lines say it, so a short run reads as the step it is.
    pub description: Option<String>,
    /// Started only on request.
    pub manual: bool,
    /// The one system service that may switch it on and off for the person
    /// (`init.switch`, without administrator rights); `None`: nobody may.
    pub switch: Option<String>,
    /// What wakes it (see [`crate::wake`]); empty: only a request starts it.
    pub wake: Vec<crate::wake::Trigger>,
    /// Seconds of quiet after which it stops by itself (`idle_stop`); `None`: it stays.
    pub idle_stop: Option<u32>,
    /// Editions the service exists in (empty: all).
    pub editions: Vec<String>,
    /// Boot profiles the service exists in and whether it starts there by
    /// itself (`[profiles]`; without that table: only the profile
    /// [`SYSTEM_PROFILE`], started unless `manual`).
    pub profiles: BTreeMap<String, ProfileStart>,
    /// Readiness reported through the ready pipe.
    pub notify: bool,
    /// Deadline for readiness.
    pub start_timeout_ms: u64,
    /// Deadline between the stop signal and the hard end; `None`: the
    /// default of `init.toml`.
    pub stop_timeout_ms: Option<u64>,
}

/// The id window of a service (`id_window` and the two keys that go only beside it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdWindow {
    /// First and last id.
    pub ids: (u32, u32),
    /// The window also reaches id 0 inside a cell (`id_window_cell_root`).
    pub cell_root: bool,
    /// The window bounds `file_admin` as a whole (`id_window_files`).
    pub files: bool,
}

/// Who a service runs as and what it may do.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Confinement {
    /// User id; `None`: init's own.
    pub uid: Option<u32>,
    /// Group id; `None`: the user id if one is given, else init's own.
    pub gid: Option<u32>,
    /// Supplementary groups.
    pub groups: Vec<u32>,
    /// Kernel rights kept (bit mask); all others are dropped.
    pub rights: u64,
    /// The file asks for `all` rights: refused at start unless the
    /// administrator named the service in `all_rights_allowed`.
    pub all_rights: bool,
    /// The ids `set_id`/`kill_any` still reach (`id_window`); `None`: all.
    pub id_window: Option<IdWindow>,
    /// The PCI devices (`vendor << 16 | device`) the right `device_handle` binds (`geraete`);
    /// `None`: none.
    pub devices: Option<[u32; 2]>,
    /// Parent of its memory group.
    pub slice: Slice,
    /// Limits for its memory group.
    pub limits: BTreeMap<String, String>,
    /// Directories created for the service, private to it.
    pub dirs: Vec<PathBuf>,
    /// Directories created for the service that others may pass through.
    pub public_dirs: Vec<PathBuf>,
    /// Folders below them whose entries keep their owners.
    pub owners_kept: Vec<PathBuf>,
    /// On a kernel without rights (Linux, the Galaxy A30 tree) the service stays root: its
    /// declared rights do not survive the change of user there. Only with a user of its own.
    pub root_on_linux: bool,
    /// System call filter profile (`syscalls`); `None`: no filter.
    pub syscalls: Option<ultar_sys::sysfilter::Profil>,
    /// The network (`netz`); `None`: the file does not say, the service has it.
    pub netz: Option<Netz>,
}

/// A checked service definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSpec {
    /// Name (file stem unless given).
    pub name: String,
    /// What runs.
    pub program: Program,
    /// When it runs.
    pub life: Life,
    /// Identity, rights, group, directories.
    pub confinement: Confinement,
}

/// Whether `name` is a service name (also the name its output is stored
/// under in the log service).
pub fn valid_name(name: &str) -> bool {
    ultar_service::log::output::valid_name(name)
}

/// The rights mask of `names`.
pub fn rights_mask(names: &[String]) -> Result<u64, SpecError> {
    let mut mask = 0;
    for name in names {
        if name == "all" {
            mask |= ALL_RIGHTS;
            continue;
        }
        let bit = RIGHT_NAMES
            .iter()
            .position(|known| known == name)
            .ok_or_else(|| SpecError::Right(name.clone()))?;
        mask |= 1 << bit;
    }
    Ok(mask)
}

fn paths(list: Vec<String>) -> Vec<PathBuf> {
    list.into_iter().map(PathBuf::from).collect()
}

impl ServiceSpec {
    /// The spec as it runs in boot profile `profile` (`manual` set from the
    /// profile table); `None` when the service does not exist there.
    pub fn in_profile(mut self, profile: &str) -> Option<Self> {
        let start = *self.life.profiles.get(profile)?;
        self.life.manual = start == ProfileStart::Manual;
        Some(self)
    }

    /// Checks a parsed file; `stem` names the service when the file does not.
    fn from_file(file: ServiceFile, stem: &str) -> Result<Self, SpecError> {
        let name = if file.name.is_empty() {
            stem.to_owned()
        } else {
            file.name.clone()
        };
        if !valid_name(&name) {
            return Err(SpecError::Name);
        }
        check_lists(&file)?;
        check_switch(&file)?;
        check_rights(&file.confine, &name)?;
        let wake = crate::wake::check(
            &file.life.wake,
            file.life.idle_stop,
            file.life.manual,
            file.life.restart,
        )?;
        let (life, confine) = (file.life, file.confine);
        let profiles = profile_table(life.profiles, life.manual)?;
        let confinement = confine::confinement(confine)?;
        let life = Life {
            restart: life.restart,
            after: life.after,
            oneshot: life.oneshot,
            description: description(life.description)?,
            manual: profiles.get(SYSTEM_PROFILE) == Some(&ProfileStart::Manual),
            switch: life.switch,
            wake,
            idle_stop: life.idle_stop,
            editions: life.editions,
            profiles,
            notify: life.notify,
            start_timeout_ms: timeout(life.start_timeout_ms, "start_timeout_ms")?
                .unwrap_or(DEFAULT_START_TIMEOUT_MS),
            stop_timeout_ms: timeout(life.stop_timeout_ms, "stop_timeout_ms")?,
        };
        Ok(Self {
            name,
            program: file.program,
            life,
            confinement,
        })
    }

    /// Parses service file text: unknown keys are refused first.
    pub fn parse(text: &str, stem: &str) -> Result<Self, SpecError> {
        let syntax = |error: toml::de::Error| SpecError::Syntax(error.message().to_owned());
        let table: toml::Table = text.parse().map_err(syntax)?;
        if let Some(key) = table.keys().find(|key| !KEYS.contains(&key.as_str())) {
            return Err(SpecError::Syntax(format!("unknown key {key}")));
        }
        let file: ServiceFile = table.try_into().map_err(syntax)?;
        Self::from_file(file, stem)
    }

    /// Reads and parses the service file at `path`.
    pub fn load(path: &Path) -> Result<Self, SpecError> {
        let text =
            std::fs::read_to_string(path).map_err(|error| SpecError::Read(error.to_string()))?;
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self::parse(&text, &stem)
    }
}

/// Reads every `*.toml` of `dirs` (in name order). Refused files are
/// returned with their error; a later file with the same name is refused.
pub fn load_dir(dirs: &[PathBuf]) -> (Vec<ServiceSpec>, Vec<(PathBuf, SpecError)>) {
    let mut paths: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    paths.sort();
    let (mut specs, mut refused) = (Vec::<ServiceSpec>::new(), Vec::new());
    for path in paths {
        match ServiceSpec::load(&path) {
            Ok(spec) if specs.iter().any(|known| known.name == spec.name) => {
                refused.push((path, SpecError::Name));
            }
            Ok(spec) => specs.push(spec),
            Err(error) => refused.push((path, error)),
        }
    }
    (specs, refused)
}

#[cfg(test)]
#[path = "spec_tests.rs"]
mod tests;
