//! The bus side of the task service: `tasks.snapshot`, `tasks.services`, `tasks.end`,
//! `tasks.service`. Every answer is worked out on a helper thread (it asks the launcher, the
//! service manager and perhaps the system dialog), never on the loop.

use crate::disks::disks;
use crate::owners::{table, AppPids, Known};
use crate::procfs::{interfaces, shares, Raw, Reading, Shares, Tree};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use ultar_bus::messages::init::{
    self, Control, ServiceStatus, Status, ERROR_ALREADY, ERROR_PROTECTED, ERROR_UNKNOWN_SERVICE,
};
use ultar_bus::messages::launcher::{AppStatus, List, Role, Stop};
use ultar_bus::messages::sysdialog::{self, ActionSubject, AuthResult, Authenticate, Grant};
use ultar_bus::messages::tasks::{
    is_protected, AppService, End, Outcome, OutcomeReply, Owner, Process, Service, ServiceAction,
    ServiceControl, Services, ServicesReply, Snapshot, SnapshotReply, Start, MAX_SERVICES, SERVICE,
};
use ultar_bus::{BusError, Call, Client, ErrorCode, IncomingRequest, Text};
use ultar_service::log::{Level, Record};
use ultar_svckit::serve::Done;
use ultar_svckit::{Bus, Service as BusService};

/// How long the launcher and the service manager may take to answer.
const ASK: Duration = Duration::from_secs(3);
/// How long the system dialog may take (the person types a password).
/// A reading younger than this is kept as the base of the next measurement.
const MIN_INTERVAL: Duration = Duration::from_millis(500);
const DIALOG: Duration = Duration::from_millis(sysdialog::CALL_TIMEOUT_MS);

/// The task service.
pub struct TaskService {
    tree: Tree,
    files: PathBuf,
    /// The previous reading and when it was taken (shares are measured against it).
    last: Arc<Mutex<Option<(Instant, Reading)>>>,
    /// A question in the system dialog is open.
    asking: Arc<AtomicBool>,
}

impl TaskService {
    /// Reads the process tree at `proc` and the service files in `files`.
    pub fn new(proc: PathBuf, files: PathBuf) -> TaskService {
        TaskService {
            tree: Tree::new(proc),
            files,
            last: Arc::new(Mutex::new(None)),
            asking: Arc::new(AtomicBool::new(false)),
        }
    }
}

fn nothing() -> Done<TaskService> {
    Box::new(|_: &mut TaskService, _: &Bus<'_, TaskService>| {})
}

/// The apps of the launcher (empty when it does not answer).
fn apps(client: &Client) -> Vec<AppStatus> {
    client
        .call(&List {}, ASK)
        .map(|r| r.apps)
        .unwrap_or_default()
}

/// The services of the service manager (empty when it does not answer).
fn services(client: &Client) -> Vec<ServiceStatus> {
    client
        .call(&Status {}, ASK)
        .map(|r| r.services)
        .unwrap_or_default()
}

/// What the launcher and the service manager know about their processes.
fn known(apps: &[AppStatus], services: &[ServiceStatus]) -> Known {
    let apps: Vec<AppPids> = apps
        .iter()
        .map(|a| {
            let live = a.instances.iter().filter(|i| i.state.is_active());
            (
                a.app.clone(),
                a.uid,
                live.map(|i| (i.role, i.pid)).collect(),
            )
        })
        .collect();
    let services: Vec<(String, u32, u32)> = services
        .iter()
        .map(|s| (s.name.clone(), s.pid, s.uid))
        .collect();
    Known::new(&apps, &services)
}

/// The processes of a reading with their shares and owners, the busiest first.
fn processes(now: &Reading, s: &Shares, known: &Known) -> Vec<Process> {
    let t = table(&now.processes);
    let one = |p: &Raw| {
        let (owner, main) = known.owner(p.pid, &t);
        let disk = s.disk.get(&p.pid).copied().unwrap_or_default();
        Process {
            pid: p.pid,
            ppid: p.ppid,
            name: p.name.clone(),
            uid: p.uid,
            owner,
            cpu_permille: s.per_process.get(&p.pid).copied().unwrap_or(0),
            memory_bytes: p.memory_bytes,
            threads: p.threads,
            read_per_s: disk.read,
            written_per_s: disk.written,
            main,
        }
    };
    let mut processes: Vec<Process> = now.processes.iter().map(one).collect();
    processes.sort_by(|a, b| {
        (b.cpu_permille, b.memory_bytes, a.pid).cmp(&(a.cpu_permille, a.memory_bytes, b.pid))
    });
    processes
}

/// One snapshot: reads the tree, measures against the previous reading, names the owners.
pub fn snapshot(
    tree: &Tree,
    last: &Mutex<Option<(Instant, Reading)>>,
    known: &Known,
) -> SnapshotReply {
    let now = tree.read();
    let at = Instant::now();
    let previous = {
        let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
        match last.as_ref() {
            // two windows asking at once: both measure against the older reading
            Some((then, before)) if at.duration_since(*then) < MIN_INTERVAL => {
                Some((*then, before.clone()))
            }
            _ => last.replace((at, now.clone())),
        }
    };
    let (wall, before) = match &previous {
        Some((then, before)) => (at.duration_since(*then), Some(before)),
        None => (Duration::ZERO, None),
    };
    let s = before.map_or_else(Shares::default, |before| shares(before, &now, wall));
    let ms = u64::try_from(wall.as_millis()).unwrap_or(u64::MAX);
    SnapshotReply {
        uptime_ms: now.uptime_ms,
        processors: now.processors,
        cpu_permille: s.cpu,
        cores: s.cores.clone(),
        memory_total: now.memory.0,
        memory_available: now.memory.1,
        gpu_permille: s.gpu,
        gpu_memory_bytes: now.gpu_bytes,
        interfaces: interfaces(&now, &s),
        disks: disks(&now.disks, before.map(|b| &b.disks), ms),
        processes: processes(&now, &s, known),
    }
}

/// The services with how they are started and whether the task manager may act on them.
pub fn service_list(
    status: &[ServiceStatus],
    starts: &BTreeMap<String, Start>,
    apps: &[AppStatus],
) -> ServicesReply {
    let services = status
        .iter()
        .take(MAX_SERVICES)
        .map(|s| Service {
            name: s.name.clone(),
            state: s.state.word().to_owned(),
            pid: s.pid,
            uid: s.uid,
            restarts: s.restarts,
            start: starts.get(&s.name).copied().unwrap_or(Start::Unknown),
            protected: is_protected(&s.name) || s.uid == 0,
        })
        .collect();
    let app_services = apps
        .iter()
        .filter_map(|a| {
            let i = a.instances.iter().find(|i| i.role == Role::Service)?;
            Some(AppService {
                app: a.app.clone(),
                state: i.state.word().to_owned(),
                pid: i.pid,
            })
        })
        .collect();
    ServicesReply {
        services,
        app_services,
    }
}

/// `tasks.end`: the app `pid` belongs to is ended through the launcher.
pub fn end(client: &Client, tree: &Tree, pid: u32) -> Outcome {
    let (apps, services) = (apps(client), services(client));
    let k = known(&apps, &services);
    let procs = tree.processes();
    let t = table(&procs);
    if !t.contains_key(&pid) {
        return Outcome::Gone;
    }
    let app = match k.owner(pid, &t).0 {
        Owner::App(app) => app,
        Owner::Service(name) => return Outcome::IsService(name),
        Owner::System => return Outcome::IsSystem,
    };
    // the program it belongs to; one of the app's own user elsewhere ends its window
    let role = k.app_role(pid, &t).unwrap_or(Role::Ui);
    match client.call(&Stop { app, role }, ASK) {
        Ok(_) => Outcome::Done,
        Err(_) => Outcome::Failed,
    }
}

/// What the service manager's answer to a control means.
fn control_outcome(result: Result<init::ControlReply, BusError>) -> Outcome {
    match result {
        Ok(_) => Outcome::Done,
        Err(BusError::Remote(ErrorCode::Service(ERROR_ALREADY))) => Outcome::Done,
        Err(BusError::Remote(ErrorCode::Service(ERROR_PROTECTED))) => Outcome::Protected,
        Err(BusError::Remote(ErrorCode::Service(ERROR_UNKNOWN_SERVICE))) => Outcome::Gone,
        Err(_) => Outcome::Failed,
    }
}

/// Milliseconds since the Unix epoch.
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Asks an administrator in the system dialog to confirm exactly `action` on `name`.
fn confirmed(client: &Client, caller: &str, action: ServiceAction, name: &str) -> Outcome {
    let subject = action.subject(name);
    let ask = Authenticate {
        app_id: caller.to_owned(),
        app_name: caller.to_owned(),
        action: Text::key(action.confirm_key()),
        subject: Some(subject.clone()),
    };
    let reply = match client.call(&ask, DIALOG) {
        Ok(r) => r,
        Err(_) => return Outcome::Failed,
    };
    match (reply.result, reply.grant) {
        // the grant must be for exactly this action, and fresh
        (AuthResult::Authorized, Some(g)) if grant_fits(&g, &subject, now_ms()) => Outcome::Done,
        (AuthResult::Cancelled, _) => Outcome::Cancelled,
        _ => Outcome::Failed,
    }
}

/// The grant is for exactly this action (`subject`) and at most `GRANT_LIFETIME_MS` old.
pub(crate) fn grant_fits(grant: &Grant, subject: &ActionSubject, now_ms: u64) -> bool {
    grant.digest == subject.digest()
        && grant.issued_ms <= now_ms
        && now_ms - grant.issued_ms <= sysdialog::GRANT_LIFETIME_MS
}

/// `tasks.service` for a service of the service manager.
pub fn control(client: &Client, caller: &str, c: &ServiceControl) -> Outcome {
    if is_protected(&c.name) {
        return Outcome::Protected;
    }
    let status = services(client);
    let Some(s) = status.iter().find(|s| s.name == c.name) else {
        return Outcome::Gone;
    };
    if s.uid == 0 {
        return Outcome::Protected;
    }
    let done = confirmed(client, caller, c.action, &c.name);
    if done != Outcome::Done {
        return done;
    }
    let action = match c.action {
        ServiceAction::Start => init::Action::Start,
        ServiceAction::Stop => init::Action::Stop,
        ServiceAction::Restart => init::Action::Restart,
    };
    let ask = Control {
        action,
        service: c.name.clone(),
    };
    control_outcome(client.call(&ask, ASK))
}

/// `tasks.service` for an app's background program: through the launcher, as its app.
pub fn control_app(client: &Client, c: &ServiceControl) -> Outcome {
    use ultar_bus::messages::launcher::Start as LaunchStart;
    let stop = Stop {
        app: c.name.clone(),
        role: Role::Service,
    };
    let start = LaunchStart {
        app: c.name.clone(),
        role: Role::Service,
        activation_token: None,
        uri: None,
        new_window: false,
    };
    let ok = match c.action {
        ServiceAction::Stop => client.call(&stop, ASK).is_ok(),
        ServiceAction::Start => client.call(&start, ASK).is_ok(),
        ServiceAction::Restart => {
            client.call(&stop, ASK).is_ok() && client.call(&start, ASK).is_ok()
        }
    };
    if ok {
        Outcome::Done
    } else {
        Outcome::Failed
    }
}

fn answer(request: IncomingRequest, outcome: Outcome) {
    let _ = request.reply(&OutcomeReply { outcome });
}

impl TaskService {
    fn ask_snapshot(&self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.decode::<Snapshot>().is_err() {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        }
        let (tree, last) = (self.tree.clone(), self.last.clone());
        let started = bus.later(move |client| {
            let k = known(&apps(client), &services(client));
            let _ = request.reply(&snapshot(&tree, &last, &k));
            nothing()
        });
        if !started {
            bus.log(Record::new(Level::Warn, "taskd.busy"));
        }
    }

    fn ask_services(&self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if request.decode::<Services>().is_err() {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        }
        let files = self.files.clone();
        let _ = bus.later(move |client| {
            let starts = crate::startup::read_dir(&files);
            let reply = service_list(&services(client), &starts, &apps(client));
            let _ = request.reply(&reply);
            nothing()
        });
    }

    fn ask_end(&self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(e) = request.decode::<End>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let tree = self.tree.clone();
        let _ = bus.later(move |client| {
            let outcome = end(client, &tree, e.pid);
            let note = matches!(outcome, Outcome::Done);
            answer(request, outcome);
            Box::new(move |_: &mut TaskService, bus: &Bus<'_, TaskService>| {
                if note {
                    bus.log(Record::new(Level::Info, "taskd.app_ended"));
                }
            })
        });
    }

    fn ask_control(&self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(c) = request.decode::<ServiceControl>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        if c.app {
            let _ = bus.later(move |client| {
                answer(request, control_app(client, &c));
                nothing()
            });
            return;
        }
        // one question in the system dialog at a time
        if self.asking.swap(true, Ordering::SeqCst) {
            return answer(request, Outcome::Busy);
        }
        let (asking, caller) = (self.asking.clone(), request.caller().to_owned());
        let started = bus.later(move |client| {
            let outcome = control(client, &caller, &c);
            asking.store(false, Ordering::SeqCst);
            let word = c.action.word();
            let done = outcome == Outcome::Done;
            answer(request, outcome);
            Box::new(move |_: &mut TaskService, bus: &Bus<'_, TaskService>| {
                let key = if done {
                    "taskd.service_controlled"
                } else {
                    "taskd.service_not_controlled"
                };
                bus.log(Record::new(Level::Info, key).word("action", word));
            })
        });
        if !started {
            self.asking.store(false, Ordering::SeqCst);
        }
    }
}

impl BusService for TaskService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        match request.method() {
            m if m == Snapshot::METHOD => self.ask_snapshot(request, bus),
            m if m == Services::METHOD => self.ask_services(request, bus),
            m if m == End::METHOD => self.ask_end(request, bus),
            m if m == ServiceControl::METHOD => self.ask_control(request, bus),
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
