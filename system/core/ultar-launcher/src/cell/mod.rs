//! The cell an app runs in, and how it is built.
//!
//! The launcher never confines itself. It executes **itself** as a helper
//! (no `unsafe`, no `pre_exec`) in two stages:
//!
//! 1. `ultar-launcher --cell …` (outside the cell): moves into the app's
//!    memory group, creates the namespaces (the next child is pid 1 of the
//!    new pid namespace), makes its mounts private, starts stage 2, reports
//!    the app's process id, waits for it and reports how it ended.
//! 2. `ultar-launcher --cell-init …` (pid 1 of the cell): builds the view
//!    ([`view`]), switches the root, takes the app's user, forbids new
//!    privileges, drops every kernel right and starts the app as pid 2. It
//!    stays pid 1 (as the app's user, without rights): a pid 1 gets no
//!    default signal actions, an app must (its own `abort`, `SIGTERM`). It
//!    passes `SIGTERM` on, reaps every child and ends with the app – then
//!    the kernel ends everything else in the cell.
//!
//! Each step that fails ends the stage with its own code
//! ([`CellFailure`]) before the app ran: nothing starts half confined. The
//! stages report on a status pipe whose number is in [`STATUS_ENV`]
//! ([`StatusLine`]).

pub mod more;
mod stage;
pub mod view;

pub use stage::{probe, stage_one, stage_two};

use crate::manifest::{normalised_absolute, Program};
use std::path::PathBuf;
use ultar_sys::cell::Namespaces;

/// First argument of stage 1.
pub const CELL_ARG: &str = "--cell";
/// First argument of stage 2.
pub const CELL_INIT_ARG: &str = "--cell-init";
/// First argument of the platform probe.
pub const PROBE_ARG: &str = "--probe";
/// Environment variable with the number of the status descriptor.
pub const STATUS_ENV: &str = "ULTAR_CELL_STATUS_FD";

/// Why a stage stopped before the app ran: its exit code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CellFailure {
    /// The command line is not one the launcher writes.
    Arguments = 110,
    /// The memory group refused the process.
    Group = 111,
    /// The namespaces could not be created.
    Namespaces = 112,
    /// A mount of the view failed.
    Mounts = 113,
    /// The root could not be switched.
    Root = 114,
    /// The ids could not be switched (or did not read back).
    Identity = 115,
    /// New privileges or kernel rights could not be dropped.
    Rights = 116,
    /// Stage 2 could not be started.
    Spawn = 117,
    /// Limits, mask, signals or working directory.
    Setup = 118,
    /// The program could not be executed.
    Exec = 127,
}

impl CellFailure {
    /// Every failure.
    pub const ALL: [CellFailure; 10] = [
        Self::Arguments,
        Self::Group,
        Self::Namespaces,
        Self::Mounts,
        Self::Root,
        Self::Identity,
        Self::Rights,
        Self::Spawn,
        Self::Setup,
        Self::Exec,
    ];

    /// The failure with exit code `code`.
    pub fn from_code(code: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|f| *f as i32 == code)
    }

    /// Stable word for records.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Arguments => "cell_arguments",
            Self::Group => "cell_group",
            Self::Namespaces => "cell_namespaces",
            Self::Mounts => "cell_mounts",
            Self::Root => "cell_root",
            Self::Identity => "cell_identity",
            Self::Rights => "cell_rights",
            Self::Spawn => "cell_spawn",
            Self::Setup => "cell_setup",
            Self::Exec => "cell_exec",
        }
    }
}

/// Where the cell's device nodes come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DevMode {
    /// Only the harmless nodes, each bound into a private `/dev` (Linux).
    Binds,
    /// The kernel's device tree (Ultar kernel: raw devices need a right the
    /// app does not have, the other nodes are gated by their modes).
    DevTmpfs,
    /// No `/dev` (no cell).
    None,
}

impl DevMode {
    const fn word(self) -> &'static str {
        match self {
            Self::Binds => "binds",
            Self::DevTmpfs => "devtmpfs",
            Self::None => "none",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        [Self::Binds, Self::DevTmpfs, Self::None]
            .into_iter()
            .find(|d| d.word() == word)
    }
}

/// The Ultar kernel's network barrier (`docs/archiv/integration/zell-netz.md`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NetGuard {
    /// The internet, nothing of the device or the local network.
    Internet,
    /// The internet and the devices of the local network, nothing of this device.
    Lan,
}

impl NetGuard {
    const fn word(self) -> &'static str {
        match self {
            Self::Internet => "internet",
            Self::Lan => "lan",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        [Self::Internet, Self::Lan]
            .into_iter()
            .find(|g| g.word() == word)
    }
}

/// Everything the two stages do for one start.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CellPlan {
    /// User and group id of the app; `None`: keep the launcher's.
    pub identity: Option<(u32, u32)>,
    /// Memory group to move into.
    pub group_dir: Option<PathBuf>,
    /// Namespaces to create (none: no cell).
    pub namespaces: Namespaces,
    /// Set the Ultar kernel's barrier after the namespaces (a network app outside the system
    /// profile: its own loopback, the internet, nothing of the device; the local network only for
    /// an app from another system the person gave it).
    pub net_guard: Option<NetGuard>,
    /// Mount point of the cell's root (a directory of the launcher).
    pub root: PathBuf,
    /// The app's data directory on the host.
    pub data: PathBuf,
    /// Host directories the cell sees read-only.
    pub view: Vec<PathBuf>,
    /// Host socket directories the cell sees read-only.
    pub shares: Vec<PathBuf>,
    /// The user's file areas the app declares: host directory, name below
    /// [`view::AREAS`], writable (never executable).
    pub areas: Vec<(PathBuf, String, bool)>,
    /// The app's own directories besides its data: its program and what it publishes.
    pub own: OwnDirs,
    /// Supplementary groups of the app (the user's files group, when it has areas).
    pub groups: Vec<u32>,
    /// Device nodes.
    pub dev: DevMode,
    /// The private `/tmp`, the kernel rights and the processes of the app.
    pub limits: CellLimits,
    /// What an app from another system sees besides its own data.
    pub foreign: ForeignBinds,
    /// The program.
    pub program: Program,
}

/// The private `/tmp`, the kernel rights and the processes of the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CellLimits {
    /// Size of the private `/tmp`.
    pub tmp_bytes: u64,
    /// Kernel rights to drop (`None`: the kernel has none).
    pub drop_rights: Option<u64>,
    /// Process limit of the app's user.
    pub nproc: Option<u64>,
    /// System call filter profile of the Ultar kernel (`None`: no filter, or the kernel has none).
    pub syscalls: Option<ultar_sys::sysfilter::Profil>,
    /// The cell's standard input brings further windows of the app ([`more`]).
    pub more_windows: bool,
}

impl CellLimits {
    /// The options of [`CellLimits::push_args`].
    const OPTIONS: [&'static str; 5] = ["--tmp", "--drop", "--nproc", "--syscalls", "--more"];

    fn push_args(&self, args: &mut Vec<String>) {
        args.extend(["--tmp".into(), self.tmp_bytes.to_string()]);
        if let Some(mask) = self.drop_rights {
            args.extend(["--drop".into(), format!("{mask:x}")]);
        }
        if let Some(n) = self.nproc {
            args.extend(["--nproc".into(), n.to_string()]);
        }
        if let Some(profile) = self.syscalls {
            args.extend(["--syscalls".into(), profile.wort().into()]);
        }
        if self.more_windows {
            args.extend(["--more".into(), "windows".into()]);
        }
    }

    /// Takes one of the options of [`CellLimits::push_args`]; `None` for anything else.
    fn set(&mut self, option: &str, value: &str) -> Option<()> {
        match option {
            "--tmp" => self.tmp_bytes = value.parse().ok()?,
            "--drop" => self.drop_rights = Some(u64::from_str_radix(value, 16).ok()?),
            "--nproc" => self.nproc = Some(value.parse().ok()?),
            "--syscalls" => self.syscalls = Some(ultar_sys::sysfilter::Profil::aus_wort(value)?),
            "--more" if value == "windows" => self.more_windows = true,
            _ => return None,
        }
        Some(())
    }
}

/// What of the launcher belongs to one app besides its data directory: its directories and its
/// user database.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct OwnDirs {
    /// The directory the app publishes to for the system (bound writable, never executable,
    /// at [`view::PUBLISH`]; others may read it, see `launcher.toml` `publishers`).
    pub publish: Option<PathBuf>,
    /// The app's program directory on the host (the payload of its package), bound
    /// read-only at [`crate::programs::IN_CELL`].
    pub app: Option<PathBuf>,
    /// Write the cell's own `/etc/passwd` and `/etc/group` (only a native app granted the network:
    /// Tor in the browser asks who it is; jobs and apps from other systems never get an `/etc`).
    pub user_db: bool,
    /// The folder where the network service keeps the device's name servers, for the same apps
    /// ([`crate::config::AppPaths::names`]).
    pub names: Option<PathBuf>,
}

impl OwnDirs {
    fn push_args(&self, args: &mut Vec<String>) {
        if self.user_db {
            args.extend(["--user-db".into(), "app".into()]);
        }
        for (option, dir) in [
            ("--publish", &self.publish),
            ("--app", &self.app),
            ("--names", &self.names),
        ] {
            if let Some(dir) = dir {
                args.extend([option.into(), text(dir)]);
            }
        }
    }

    /// Takes one of the options of [`OwnDirs::push_args`]; `None` for anything else.
    fn set(&mut self, option: &str, dir: PathBuf) -> Option<()> {
        let slot = match option {
            "--publish" => &mut self.publish,
            "--app" => &mut self.app,
            "--names" => &mut self.names,
            _ => return None,
        };
        *slot = Some(dir);
        Some(())
    }
}

/// What an app from another system sees besides its own data (all read-only; none for
/// the system's own apps).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ForeignBinds {
    /// The Linux area's root on the host; its entries (`foreign::RUNTIME_ENTRIES`)
    /// replace [`CellPlan::view`] in the cell, read-only.
    pub runtime: Option<PathBuf>,
    /// The directory of the Wayland bridge, bound read-only at `/.ultar`.
    pub bridge: Option<PathBuf>,
    /// The app's own installer directory (Windows programs), bound read-only at `/.setup`.
    pub setup: Option<PathBuf>,
    /// The directory of the sound server's socket for such apps, bound read-only at
    /// `/.ultar-sound`.
    pub sound: Option<PathBuf>,
    /// The directory of the camera service's socket (Android apps), bound read-only at
    /// `/.ultar-camera`.
    pub camera: Option<PathBuf>,
}

impl ForeignBinds {
    /// The options of [`ForeignBinds::push_args`].
    const OPTIONS: [&'static str; 5] = ["--runtime", "--bridge", "--setup", "--sound", "--camera"];

    fn push_args(&self, args: &mut Vec<String>) {
        for (option, dir) in [
            ("--runtime", &self.runtime),
            ("--bridge", &self.bridge),
            ("--setup", &self.setup),
            ("--sound", &self.sound),
            ("--camera", &self.camera),
        ] {
            if let Some(dir) = dir {
                args.extend([option.into(), text(dir)]);
            }
        }
    }

    /// Takes one of the options of [`ForeignBinds::push_args`]; `None` for anything else.
    fn set(&mut self, option: &str, dir: PathBuf) -> Option<()> {
        let slot = match option {
            "--runtime" => &mut self.runtime,
            "--bridge" => &mut self.bridge,
            "--setup" => &mut self.setup,
            "--sound" => &mut self.sound,
            "--camera" => &mut self.camera,
            _ => return None,
        };
        *slot = Some(dir);
        Some(())
    }
}

fn flags_word(ns: Namespaces) -> String {
    let parts = [
        (ns.mount, "mount"),
        (ns.pid, "pid"),
        (ns.net, "net"),
        (ns.ipc, "ipc"),
    ];
    let words: Vec<&str> = parts
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, w)| *w)
        .collect();
    if words.is_empty() {
        "none".to_owned()
    } else {
        words.join(",")
    }
}

fn parse_flags(word: &str) -> Option<Namespaces> {
    let mut ns = Namespaces::default();
    if word == "none" {
        return Some(ns);
    }
    for part in word.split(',') {
        let slot = match part {
            "mount" => &mut ns.mount,
            "pid" => &mut ns.pid,
            "net" => &mut ns.net,
            "ipc" => &mut ns.ipc,
            _ => return None,
        };
        if std::mem::replace(slot, true) {
            return None;
        }
    }
    Some(ns)
}

/// An area's name: lower-case letters, digits and `-`, 1 to 32 bytes.
pub fn valid_area_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-')
}

/// `NAME:rw|ro:HOST` of `--area`.
fn parse_area(value: &str) -> Option<(PathBuf, String, bool)> {
    let (name, rest) = value.split_once(':')?;
    let (mode, host) = rest.split_once(':')?;
    let rw = match mode {
        "rw" => true,
        "ro" => false,
        _ => return None,
    };
    (valid_area_name(name) && normalised_absolute(host))
        .then(|| (PathBuf::from(host), name.to_owned(), rw))
}

fn text(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

impl CellPlan {
    /// The words after [`CELL_ARG`] / [`CELL_INIT_ARG`].
    pub fn to_args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some((uid, gid)) = self.identity {
            args.extend([
                "--uid".into(),
                uid.to_string(),
                "--gid".into(),
                gid.to_string(),
            ]);
        }
        if let Some(dir) = &self.group_dir {
            args.extend(["--group-dir".into(), text(dir)]);
        }
        args.extend(["--ns".into(), flags_word(self.namespaces)]);
        if let Some(guard) = self.net_guard {
            args.extend(["--net-guard".into(), guard.word().into()]);
        }
        args.extend([
            "--root".into(),
            text(&self.root),
            "--data".into(),
            text(&self.data),
        ]);
        for dir in &self.view {
            args.extend(["--view".into(), text(dir)]);
        }
        for dir in &self.shares {
            args.extend(["--share".into(), text(dir)]);
        }
        for (host, name, rw) in &self.areas {
            let mode = if *rw { "rw" } else { "ro" };
            args.extend(["--area".into(), format!("{name}:{mode}:{}", text(host))]);
        }
        self.own.push_args(&mut args);
        for group in &self.groups {
            args.extend(["--groups".into(), group.to_string()]);
        }
        args.extend(["--dev".into(), self.dev.word().into()]);
        self.limits.push_args(&mut args);
        self.foreign.push_args(&mut args);
        args.push("--".into());
        args.push(self.program.exec.clone());
        args.extend(self.program.args.iter().cloned());
        args
    }

    /// Parses [`CellPlan::to_args`]; `None` for anything else.
    pub fn parse(words: &[String]) -> Option<Self> {
        let mut plan = CellPlan {
            identity: None,
            group_dir: None,
            namespaces: Namespaces::default(),
            net_guard: None,
            root: PathBuf::new(),
            data: PathBuf::new(),
            view: Vec::new(),
            shares: Vec::new(),
            areas: Vec::new(),
            own: OwnDirs::default(),
            groups: Vec::new(),
            dev: DevMode::None,
            limits: CellLimits::default(),
            foreign: ForeignBinds::default(),
            program: Program {
                exec: String::new(),
                args: Vec::new(),
            },
        };
        let (mut uid, mut gid) = (None, None);
        let mut rest = words.iter();
        loop {
            let option = rest.next()?;
            if option == "--" {
                break;
            }
            let value = rest.next()?;
            let path = || normalised_absolute(value).then(|| PathBuf::from(value));
            match option.as_str() {
                "--uid" => uid = Some(value.parse::<u32>().ok()?),
                "--gid" => gid = Some(value.parse::<u32>().ok()?),
                "--group-dir" => plan.group_dir = Some(path()?),
                "--ns" => plan.namespaces = parse_flags(value)?,
                "--net-guard" => plan.net_guard = Some(NetGuard::from_word(value)?),
                "--user-db" if value == "app" => plan.own.user_db = true,
                "--root" => plan.root = path()?,
                "--data" => plan.data = path()?,
                "--view" => plan.view.push(path()?),
                "--share" => plan.shares.push(path()?),
                "--area" => plan.areas.push(parse_area(value)?),
                "--publish" | "--app" | "--names" => plan.own.set(option, path()?)?,
                "--groups" => plan.groups.push(value.parse::<u32>().ok()?),
                "--dev" => plan.dev = DevMode::from_word(value)?,
                o if CellLimits::OPTIONS.contains(&o) => plan.limits.set(option, value)?,
                o if ForeignBinds::OPTIONS.contains(&o) => plan.foreign.set(option, path()?)?,
                _ => return None,
            }
        }
        plan.identity = match (uid, gid) {
            (Some(uid), Some(gid)) => Some((uid, gid)),
            (None, None) => None,
            _ => return None,
        };
        plan.program.exec = rest.next().filter(|e| normalised_absolute(e))?.clone();
        plan.program.args = rest.cloned().collect();
        let paths_set = plan.root.is_absolute() && plan.data.is_absolute();
        paths_set.then_some(plan)
    }
}

/// One line on the status pipe (at most 64 bytes).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StatusLine {
    /// Stage 1 started the app's process (its id as the launcher sees it).
    Cell(u32),
    /// Stage 2 started the app.
    Ready,
    /// A stage failed before the app ran.
    Fail(CellFailure),
    /// The app ended with this code.
    Exit(i32),
    /// A signal ended the app.
    Signal(i32),
}

impl StatusLine {
    /// The line's text (without line feed).
    pub fn render(self) -> String {
        match self {
            Self::Cell(pid) => format!("CELL {pid}"),
            Self::Ready => "READY".to_owned(),
            Self::Fail(failure) => format!("FAIL {}", failure as i32),
            Self::Exit(code) => format!("EXIT {code}"),
            Self::Signal(signal) => format!("SIGNAL {signal}"),
        }
    }

    /// Parses a line; `None` for anything else.
    pub fn parse(line: &str) -> Option<Self> {
        let (word, value) = line.split_once(' ').unwrap_or((line, ""));
        let number = || value.parse::<i32>().ok();
        match word {
            "CELL" => value.parse().ok().filter(|p| *p > 0).map(Self::Cell),
            "READY" if value.is_empty() => Some(Self::Ready),
            "FAIL" => number().and_then(CellFailure::from_code).map(Self::Fail),
            "EXIT" => number().map(Self::Exit),
            "SIGNAL" => number().filter(|s| (1..=64).contains(s)).map(Self::Signal),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
