//! Contract of the task service `ultar-taskd`: what runs on the machine and how busy it is,
//! for the task manager app (`apps/ultar-tasks`, `docs/archiv/integration/ultar-tasks.md`).
//!
//! The service reads the kernel's process and load files (it runs in the machine's own
//! process view; an app in its cell sees only its own processes) and joins them with the
//! launcher's apps and the service manager's services. It never sends a signal itself:
//!
//! - [`End`] ends an app through the launcher (`launcher.stop`) – what closing its window does;
//! - [`ServiceControl`] stops, starts or restarts a service through the service manager
//!   (`init.control`, under the narrow pseudo method `init.tasks`) after an administrator
//!   confirmed it in the system dialog; the services the system cannot run without are refused
//!   by the service manager whoever asks ([`PROTECTED_SERVICES`]);
//! - any other process (a service's or an app's helper, the kernel's) is never ended alone:
//!   the answer names who owns it.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "tasks";
/// Most processes one [`SnapshotReply`] lists (the busiest first).
pub const MAX_PROCESSES: usize = 2048;
/// Most network interfaces one [`SnapshotReply`] lists.
pub const MAX_INTERFACES: usize = 16;
/// Most processors whose own load one [`SnapshotReply`] lists.
pub const MAX_CORES: usize = 256;
/// Most disks one [`SnapshotReply`] lists.
pub const MAX_DISKS: usize = 16;
/// Most services one [`ServicesReply`] lists.
pub const MAX_SERVICES: usize = 256;
/// Longest process or service name carried (bytes; longer ones are cut on a char boundary).
pub const MAX_NAME: usize = 64;

/// Services the service manager never lets the task manager stop or restart: without them
/// nobody could sign in, see the screen or confirm anything (the bus, the log, the launcher,
/// the screen, the lock, the dialogs, authentication, accounts, sessions, devices, settings,
/// updates). An administrator's own tools (`init.admin`) are not bound by this list.
pub const PROTECTED_SERVICES: &[&str] = &[
    "bus",
    "logd",
    "launcher",
    "compositor",
    "desktop",
    "mobile",
    "lock",
    "mobile-lock",
    "sysdialog",
    "mobile-dialog",
    "authd",
    "accountd",
    "sessiond",
    "devd",
    "seat",
    "settingsd",
    "updated",
    "firstboot",
    "installer",
    "tasks",
    "taskd",
];

/// The questions before a service is started, stopped or restarted (`tasks.confirm.*`, one
/// argument: the service's name) for the system dialog: Arabic and English built in, others
/// from the language pack's part.
pub const PART: ultar_i18n::Part = ultar_i18n::part!("ultar-bus-tasks", "locales/tasks");

/// Whether `service` is one of [`PROTECTED_SERVICES`].
pub fn is_protected(service: &str) -> bool {
    PROTECTED_SERVICES.contains(&service)
}

/// Cuts `name` to [`MAX_NAME`] bytes on a char boundary.
pub fn short_name(name: &str) -> String {
    let mut end = name.len().min(MAX_NAME);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_owned()
}

/// Who a process belongs to.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum Owner {
    /// An installed app (launcher id); its main process or one of its own.
    App(String),
    /// A service of the service manager (its name); its main process or a child of it.
    Service(String),
    /// The system itself: the service manager, the kernel's own work, anything else.
    System,
}

/// One process in a [`SnapshotReply`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Process {
    /// Process id in the machine's view.
    pub pid: u32,
    /// Parent process id.
    pub ppid: u32,
    /// Program name (the last part of its path, at most [`MAX_NAME`] bytes).
    pub name: String,
    /// Effective user id.
    pub uid: u32,
    /// Who it belongs to.
    pub owner: Owner,
    /// Share of one processor since the last snapshot, in tenths of a percent (1000 = one
    /// whole processor; several threads can use more).
    pub cpu_permille: u32,
    /// Memory it holds (resident pages), bytes.
    pub memory_bytes: u64,
    /// Threads.
    pub threads: u32,
    /// Bytes per second the disks read for it since the last snapshot.
    pub read_per_s: u64,
    /// Bytes per second the disks wrote for it.
    pub written_per_s: u64,
    /// `true` when this is the process the owner's [`End`] or [`ServiceControl`] acts on
    /// (an app's first process, a service's main process).
    pub main: bool,
}

/// Traffic of one network interface.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Interface {
    /// Interface name (`eth0`, `wlan0`).
    pub name: String,
    /// Bytes per second received since the last snapshot.
    pub rx_per_s: u64,
    /// Bytes per second sent since the last snapshot.
    pub tx_per_s: u64,
    /// Bytes received since the start.
    pub rx_total: u64,
    /// Bytes sent since the start.
    pub tx_total: u64,
}

/// What one disk does.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Disk {
    /// Name the kernel gives it (`nvme0n1`, `usb0`): never shown, see
    /// [`disks_called`](super::volumes_names::disks_called).
    pub name: String,
    /// Bytes per second read since the last snapshot.
    pub read_per_s: u64,
    /// Bytes per second written.
    pub written_per_s: u64,
    /// Bytes read since the start.
    pub read_total: u64,
    /// Bytes written since the start.
    pub written_total: u64,
    /// Share of the time it worked, tenths of a percent.
    pub busy_permille: u32,
}

/// `tasks.snapshot` – how busy the machine is and what runs on it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Snapshot {}

/// Answer to [`Snapshot`]. Shares are measured between two snapshots (of any caller); the
/// first one after the service started has none (`None`, 0).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SnapshotReply {
    /// Milliseconds since the kernel started.
    pub uptime_ms: u64,
    /// Processors the kernel runs on.
    pub processors: u32,
    /// Load of all processors together in tenths of a percent (`None`: not measured yet).
    pub cpu_permille: Option<u32>,
    /// Load of each processor in tenths of a percent, in their order (at most [`MAX_CORES`];
    /// empty: not measured yet).
    pub cores: Vec<u32>,
    /// Memory of the machine, bytes.
    pub memory_total: u64,
    /// Memory still to be had, bytes.
    pub memory_available: u64,
    /// Share of time the graphics unit worked, tenths of a percent (`None`: the kernel
    /// measures none, or not measured yet).
    pub gpu_permille: Option<u32>,
    /// Memory the programs' graphics buffers hold, bytes (`None`: no graphics unit computes
    /// here). It is part of the machine's memory: the unit has none of its own.
    pub gpu_memory_bytes: Option<u64>,
    /// Network interfaces (at most [`MAX_INTERFACES`]; the loopback left out).
    pub interfaces: Vec<Interface>,
    /// Disks (at most [`MAX_DISKS`]).
    pub disks: Vec<Disk>,
    /// Processes, the busiest first (at most [`MAX_PROCESSES`]).
    pub processes: Vec<Process>,
}

/// How a service is started.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    /// With the system.
    Boot,
    /// When something needs it (a call or a topic wakes it), or by hand.
    OnDemand,
    /// Not known (its file is not readable).
    Unknown,
}

/// One service in a [`ServicesReply`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Service {
    /// Name in the service files.
    pub name: String,
    /// State word of the service manager (`running`, `resting`, `stopped`, …;
    /// `crate::messages::init::ServiceState::word`).
    pub state: String,
    /// Main process while it runs (0 otherwise).
    pub pid: u32,
    /// User id it runs as.
    pub uid: u32,
    /// Starts after the first one that were not a wake from its rest.
    pub restarts: u32,
    /// How it is started.
    pub start: Start,
    /// The task manager may not stop or restart it ([`PROTECTED_SERVICES`], or it runs as root).
    pub protected: bool,
}

/// One app's background program in a [`ServicesReply`] (`[service]` of its manifest).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AppService {
    /// Launcher id of the app.
    pub app: String,
    /// State word of the launcher (`running`, `stopped`, …).
    pub state: String,
    /// Its process while it runs (0 otherwise).
    pub pid: u32,
}

/// `tasks.services` – the services and the apps' background programs.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Services {}

/// Answer to [`Services`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ServicesReply {
    /// The services of the service manager, by name (at most [`MAX_SERVICES`]); empty when it
    /// did not answer.
    pub services: Vec<Service>,
    /// Background programs of apps, by app.
    pub app_services: Vec<AppService>,
}

/// `tasks.end` – end the app process `pid` belongs to. Only an app is ended (through the
/// launcher, as closing it does); for anything else the answer says who owns it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct End {
    /// The process the person chose.
    pub pid: u32,
}

/// What became of an [`End`] or a [`ServiceControl`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Done (the app or service is ending, starting or restarting).
    Done,
    /// No such process or service (any more).
    Gone,
    /// The process belongs to a service: stop or restart that one (its name).
    IsService(String),
    /// The process belongs to the system and is never ended.
    IsSystem,
    /// The service is protected ([`PROTECTED_SERVICES`] or runs as root).
    Protected,
    /// The administrator's confirmation was cancelled.
    Cancelled,
    /// The launcher or the service manager refused or did not answer.
    Failed,
    /// Another confirmation is open.
    Busy,
}

/// Answer to [`End`] and [`ServiceControl`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct OutcomeReply {
    /// What happened.
    pub outcome: Outcome,
}

/// What [`ServiceControl`] asks for.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ServiceAction {
    /// Start a stopped service.
    Start,
    /// Stop it (it stays stopped until started again or the next system start).
    Stop,
    /// Stop and start again.
    Restart,
}

impl ServiceAction {
    /// The action subject's tool of the question in the system dialog (a key of [`PART`]).
    pub const fn confirm_key(self) -> &'static str {
        match self {
            Self::Start => "tasks.confirm.start",
            Self::Stop => "tasks.confirm.stop",
            Self::Restart => "tasks.confirm.restart",
        }
    }

    /// The exact action the administrator confirms: the tool and the service's name.
    pub fn subject(self, service: &str) -> crate::messages::sysdialog::ActionSubject {
        crate::messages::sysdialog::ActionSubject::new(self.confirm_key(), &[("service", service)])
    }

    /// Stable lower-case word.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

/// `tasks.service` – start, stop or restart a service, after an administrator confirmed it
/// in the system dialog; an app's background program is stopped or started through the
/// launcher (`app` set) without a question, as its app is.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ServiceControl {
    /// What to do.
    pub action: ServiceAction,
    /// The service's name, or the app's launcher id with `app`.
    pub name: String,
    /// `true`: `name` is an app and its background program is meant.
    pub app: bool,
}

/// 2: load of each processor, disks, graphics memory (2026-12-25).
impl Message for SnapshotReply {
    const VERSION: u16 = 2;
}

macro_rules! messages {
    ($($t:ty),*) => {$(impl Message for $t { const VERSION: u16 = 1; })*};
}
messages!(
    Snapshot,
    Services,
    ServicesReply,
    End,
    ServiceControl,
    OutcomeReply
);

impl Call for Snapshot {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "snapshot";
    type Reply = SnapshotReply;
}

impl Call for Services {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "services";
    type Reply = ServicesReply;
}

impl Call for End {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "end";
    type Reply = OutcomeReply;
}

impl Call for ServiceControl {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "service";
    type Reply = OutcomeReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode_versioned, encode};

    #[test]
    fn a_full_snapshot_fits_one_frame() {
        let process = Process {
            pid: u32::MAX,
            ppid: u32::MAX,
            name: "x".repeat(MAX_NAME),
            uid: u32::MAX,
            owner: Owner::App("km-code-craft.".repeat(4)),
            cpu_permille: u32::MAX,
            memory_bytes: u64::MAX,
            threads: u32::MAX,
            read_per_s: u64::MAX,
            written_per_s: u64::MAX,
            main: true,
        };
        let disk = Disk {
            name: "x".repeat(MAX_NAME),
            read_per_s: u64::MAX,
            written_per_s: u64::MAX,
            read_total: u64::MAX,
            written_total: u64::MAX,
            busy_permille: u32::MAX,
        };
        let iface = Interface {
            name: "x".repeat(MAX_NAME),
            rx_per_s: u64::MAX,
            tx_per_s: u64::MAX,
            rx_total: u64::MAX,
            tx_total: u64::MAX,
        };
        let reply = SnapshotReply {
            processes: vec![process; MAX_PROCESSES],
            interfaces: vec![iface; MAX_INTERFACES],
            cores: vec![u32::MAX; MAX_CORES],
            disks: vec![disk; MAX_DISKS],
            ..SnapshotReply::default()
        };
        let bytes = encode(&reply).unwrap();
        assert!(bytes.len() < crate::wire::DEFAULT_MAX_FRAME as usize / 2);
        let back: SnapshotReply = decode_versioned(SnapshotReply::VERSION, &bytes).unwrap();
        assert_eq!(back, reply);
    }

    #[test]
    fn names_are_cut_on_char_boundaries_and_core_services_are_protected() {
        let arabic = "ع".repeat(MAX_NAME);
        let cut = short_name(&arabic);
        assert!(cut.len() <= MAX_NAME && arabic.starts_with(&cut));
        assert_eq!(short_name("logd"), "logd");
        assert!(is_protected("bus") && is_protected("launcher") && is_protected("tasks"));
        assert!(!is_protected("calendard") && !is_protected("printd"));
        let control = ServiceControl {
            action: ServiceAction::Restart,
            name: "printd".into(),
            app: false,
        };
        let back: ServiceControl =
            decode_versioned(ServiceControl::VERSION, &encode(&control).unwrap()).unwrap();
        assert_eq!(back, control);
        assert_ne!(ServiceAction::Stop.word(), ServiceAction::Restart.word());
    }

    #[test]
    fn every_question_has_its_text_in_every_language() {
        for (lang, file) in [
            ("ar", include_str!("../../locales/tasks/ar.ftl")),
            ("en", include_str!("../../locales/tasks/en.ftl")),
            ("de", include_str!("../../locales/tasks/de.ftl")),
        ] {
            for action in [
                ServiceAction::Start,
                ServiceAction::Stop,
                ServiceAction::Restart,
            ] {
                let key = action.confirm_key();
                let line = file
                    .lines()
                    .find(|l| l.starts_with(&format!("{key} =")))
                    .unwrap_or_else(|| panic!("{lang}: {key}"));
                assert!(line.contains("{arg0}"), "{lang}: {key}");
            }
        }
        // the dialog shows the subject's text: the key with the name verbatim
        let shown = ServiceAction::Stop.subject("printd").text();
        assert_eq!(shown.key, "tasks.confirm.stop");
    }
}
