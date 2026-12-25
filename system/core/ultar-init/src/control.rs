//! The bus service `init` (`ultar_bus::messages::init`): status and
//! control of the services, for administrators.
//!
//! A thread keeps init on the bus (the broker is one of init's own
//! services: it comes, goes and comes back) and hands every request to the
//! main loop through a channel, waking it with a byte on a pipe. The main
//! loop answers: all state lives there, no lock is shared.
//!
//! Access: the broker's policy decides who may call `init.status` and
//! `init.control`; init itself additionally requires the pseudo method
//! `init.admin` in the same policy (read at start and on `SIGHUP`), so a
//! policy that lets an app call `init.status` does not make it an
//! administrator.

use crate::daemon::Halt;
use crate::supervisor::{ControlError, Supervisor};
use std::io::{PipeReader, PipeWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use ultar_bus::messages::init::{
    Control, ControlReply, Energy, EnergyReply, Power, PowerAction, PowerReply, Status,
    StatusReply, Switch,
    ADMIN_METHOD, ERROR_ALREADY, ERROR_PROTECTED, ERROR_SHUTTING_DOWN, ERROR_TOO_SOON,
    ERROR_UNKNOWN_SERVICE, MAX_SERVICES, SERVICE, SHUTDOWN_METHOD, SWITCH_METHOD, TASKS_METHOD,
    WAKE_METHOD,
};
use ultar_bus::messages::power::PowerProfile;
use ultar_bus::{Client, ErrorCode, Identity, IncomingRequest, Policy};
use ultar_service::{BusSession, Lifecycle, SessionOptions, StopCause};

/// Pause before the bus is tried again.
const RETRY: Duration = Duration::from_secs(1);
/// What the cores prefer, speed or saving (Ultar kernel, `takt.rs`).
const ENERGY_FILE: &str = "/sys/kernel/ultar/energy";

/// The bus side of init, owned by the main loop.
pub struct BusLink {
    requests: Receiver<IncomingRequest>,
    wake: PipeReader,
    lifecycle: Lifecycle,
    client: Arc<Mutex<Option<Client>>>,
    thread: Option<thread::JoinHandle<()>>,
}

fn set_client(slot: &Mutex<Option<Client>>, client: Option<Client>) {
    *slot.lock().unwrap_or_else(PoisonError::into_inner) = client;
}

fn serve_bus(
    socket: &Path,
    lifecycle: &Lifecycle,
    slot: &Mutex<Option<Client>>,
    requests: &Sender<IncomingRequest>,
    wake: &Mutex<PipeWriter>,
) {
    while !lifecycle.is_stopping() {
        let mut options = SessionOptions::named("ultar-init");
        options.connect_wait = RETRY;
        options.stop = Some(lifecycle.clone());
        let Ok(session) = BusSession::connect(socket, options) else {
            continue;
        };
        set_client(slot, Some(session.client().clone()));
        if lifecycle.is_stopping() {
            session.close();
        }
        if let Ok(endpoint) = session.register(SERVICE) {
            endpoint.run(|request| {
                if requests.send(request).is_ok() {
                    let mut wake = wake.lock().unwrap_or_else(PoisonError::into_inner);
                    let _ = wake.write_all(b"r");
                }
            });
        } else {
            lifecycle.wait_for_timeout(ultar_service::State::Stopping, RETRY);
        }
        set_client(slot, None);
    }
}

impl BusLink {
    /// Joins the bus at `socket` (and again whenever the connection ends).
    pub fn start(socket: PathBuf) -> std::io::Result<Self> {
        let (wake, waker) = std::io::pipe()?;
        let (sender, requests) = channel();
        let lifecycle = Lifecycle::new();
        let client = Arc::new(Mutex::new(None));
        let (life, slot) = (lifecycle.clone(), client.clone());
        let waker = Mutex::new(waker);
        let thread = thread::Builder::new()
            .name("ultar-init-bus".into())
            .spawn(move || serve_bus(&socket, &life, &slot, &sender, &waker))?;
        Ok(Self {
            requests,
            wake,
            lifecycle,
            client,
            thread: Some(thread),
        })
    }

    /// The descriptor that becomes readable when requests wait.
    pub fn wake_fd(&self) -> &PipeReader {
        &self.wake
    }

    /// Takes the waiting requests (the wake pipe was readable).
    pub fn take(&mut self) -> Vec<IncomingRequest> {
        let mut bytes = [0u8; 64];
        let _ = self.wake.read(&mut bytes);
        self.requests.try_iter().take(MAX_SERVICES).collect()
    }

    /// Leaves the bus and ends the thread.
    pub fn stop(mut self) {
        self.lifecycle.request_stop(StopCause::Request);
        if let Some(client) = self
            .client
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            client.close();
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Who is an administrator of init.
pub struct Admins {
    policy: Option<Policy>,
}

impl Admins {
    /// Administrators by `policy`; `None`: nobody (fail closed).
    pub fn new(policy: Option<Policy>) -> Self {
        Self { policy }
    }

    /// Reads the policy file; a faulty file means nobody.
    pub fn load(path: &Path) -> Self {
        Self::new(Policy::load(path).ok())
    }

    /// Whether `identity` may end the machine (`init.power`): it needs the pseudo method
    /// [`SHUTDOWN_METHOD`] as well (the power service; administrators with `init.*`), so
    /// a rule that only opens the call does not let anyone power off.
    pub fn allows_power(&self, identity: &str) -> bool {
        let Some(policy) = &self.policy else {
            return false;
        };
        Identity::new(identity).is_ok_and(|id| policy.may_call(&id, SERVICE, SHUTDOWN_METHOD))
    }

    /// Whether `identity` has the task service's pseudo method `init.tasks` (status, and
    /// control of services that are not protected).
    pub fn allows_tasks(&self, identity: &str) -> bool {
        let Some(policy) = &self.policy else {
            return false;
        };
        Identity::new(identity).is_ok_and(|id| policy.may_call(&id, SERVICE, TASKS_METHOD))
    }

    /// Whether `identity` has `init.admin`.
    pub fn allows(&self, identity: &str) -> bool {
        let Some(policy) = &self.policy else {
            return false;
        };
        Identity::new(identity).is_ok_and(|id| policy.may_call(&id, SERVICE, ADMIN_METHOD))
    }
}

fn control_code(error: ControlError) -> ErrorCode {
    ErrorCode::Service(match error {
        ControlError::Unknown => ERROR_UNKNOWN_SERVICE,
        ControlError::Already => ERROR_ALREADY,
        ControlError::ShuttingDown => ERROR_SHUTTING_DOWN,
        ControlError::TooSoon => ERROR_TOO_SOON,
    })
}

/// Answers `init.power`: the halt the main loop should begin (`pid1`: power off or
/// `init.wake`: only the broker asks (its own identity, which no connection can have), and
/// it asked the bus policy first whether the caller may call that service at all.
fn answer_wake(
    request: IncomingRequest,
    supervisor: &mut Supervisor,
    now: Instant,
) -> Option<Halt> {
    use ultar_bus::messages::init::{Wake, WakeReply, BROKER_IDENTITY};
    if request.caller() != BROKER_IDENTITY {
        let caller = request.caller().to_owned();
        supervisor.note(&format!("refused wake caller={caller} reason=not_broker"));
        let _ = request.fail(ErrorCode::PermissionDenied);
        return None;
    }
    let _ = request.respond::<Wake>(|wake| {
        let outcome = supervisor.wake(&wake.service, &wake.caller, now);
        Ok(WakeReply { outcome })
    });
    None
}

/// restart the machine; otherwise init only ends).
fn answer_power(
    request: IncomingRequest,
    supervisor: &mut Supervisor,
    admins: &Admins,
    pid1: bool,
) -> Option<Halt> {
    let caller = request.caller().to_owned();
    if !admins.allows_power(&caller) {
        supervisor.note(&format!("refused request caller={caller} reason=not_power"));
        let _ = request.fail(ErrorCode::PermissionDenied);
        return None;
    }
    let mut halt = None;
    let _ = request.respond::<Power>(|power| {
        halt = Some(match (pid1, power.action) {
            (false, _) => Halt::Exit,
            (true, PowerAction::PowerOff) => Halt::PowerOff,
            (true, PowerAction::Reboot) => Halt::Reboot,
        });
        let word = match power.action {
            PowerAction::PowerOff => "poweroff",
            PowerAction::Reboot => "reboot",
        };
        supervisor.note(&format!("power request caller={caller} action={word}"));
        Ok(PowerReply {})
    });
    halt
}

/// Gives the kernel the word of `profile`; `false`: it has no such file, or the processor no
/// choice.
fn give_energy(file: &Path, profile: PowerProfile) -> bool {
    let word = match profile {
        PowerProfile::Performance => "performance",
        PowerProfile::Balanced => "balanced",
        PowerProfile::Saver => "saver",
    };
    let opened = std::fs::OpenOptions::new().write(true).open(file);
    opened.is_ok_and(|mut f| f.write_all(word.as_bytes()).is_ok())
}

/// Answers `init.energy`, for the power service like `init.power`.
fn answer_energy(
    request: IncomingRequest,
    supervisor: &mut Supervisor,
    admins: &Admins,
) -> Option<Halt> {
    let caller = request.caller().to_owned();
    if !admins.allows_power(&caller) {
        supervisor.note(&format!("refused request caller={caller} reason=not_power"));
        let _ = request.fail(ErrorCode::PermissionDenied);
        return None;
    }
    let _ = request.respond::<Energy>(|energy| {
        let taken = give_energy(Path::new(ENERGY_FILE), energy.profile);
        Ok(EnergyReply { taken })
    });
    None
}

/// Answers one request; `Some` when it asked to end the machine.
pub fn answer(
    request: IncomingRequest,
    supervisor: &mut Supervisor,
    admins: &Admins,
    now: Instant,
    pid1: bool,
) -> Option<Halt> {
    match request.method() {
        "power" => return answer_power(request, supervisor, admins, pid1),
        "energy" => return answer_energy(request, supervisor, admins),
        WAKE_METHOD => return answer_wake(request, supervisor, now),
        _ => {}
    }
    if request.method() == SWITCH_METHOD {
        // No administrator right, and none is gained: the service's own file names the
        // one identity that may switch it (checked here against the caller the broker
        // vouches for, on top of the bus policy).
        let caller = request.caller().to_owned();
        let mut refused = None;
        let _ = request.respond::<Switch>(|switch| {
            let done = supervisor.switch(&switch.service, switch.on, &caller, now);
            if done.is_err() {
                refused = Some(switch.service.clone());
            }
            done.map(|state| ControlReply { state })
                .map_err(control_code)
        });
        if let Some(service) = refused {
            // A service the image does not ship (the language model in the VMware image) is no
            // refusal: the caller is told "unknown" all the same, the journal says what it is.
            let note = if supervisor.has_service(&service) {
                "refused switch"
            } else {
                "switch of a service this image does not have:"
            };
            supervisor.note(&format!("{note} caller={caller} service={service}"));
        }
        return None;
    }
    answer_managed(request, supervisor, admins, now);
    None
}

/// `status` and `control`: for administrators, and narrowed (`init.tasks`) for the task
/// service, which may not touch protected or root services.
fn answer_managed(
    request: IncomingRequest,
    supervisor: &mut Supervisor,
    admins: &Admins,
    now: Instant,
) {
    let caller = request.caller().to_owned();
    let admin = admins.allows(&caller);
    if !admin && !admins.allows_tasks(&caller) {
        supervisor.note(&format!("refused request caller={caller} reason=not_admin"));
        let _ = request.fail(ErrorCode::PermissionDenied);
        return;
    }
    if !admin && request.method() == "control" {
        answer_tasks_control(request, supervisor, &caller, now);
        return;
    }
    let _ = match request.method() {
        "status" => request.respond::<Status>(|_| {
            let mut services = supervisor.status();
            services.truncate(MAX_SERVICES);
            Ok(StatusReply { services })
        }),
        "control" => request.respond::<Control>(|control| {
            supervisor
                .control(control.action, &control.service, now)
                .map(|state| ControlReply { state })
                .map_err(control_code)
        }),
        _ => request.fail(ErrorCode::UnknownMethod),
    };
}

/// Whether the task service may act on `service`: not one the system cannot run without, and
/// not one that runs as root (a service the supervisor does not know is left to `control`,
/// which answers "unknown").
pub(crate) fn tasks_may_control(supervisor: &Supervisor, service: &str) -> bool {
    if ultar_bus::messages::tasks::is_protected(service) {
        return false;
    }
    // without a user of its own a service runs as init (root on the system): refused too
    match supervisor.own_user(service) {
        None => true,
        Some(uid) => uid.is_some_and(|uid| uid != 0),
    }
}

/// `init.control` from the task service: a protected service is refused (and noted).
fn answer_tasks_control(
    request: IncomingRequest,
    supervisor: &mut Supervisor,
    caller: &str,
    now: Instant,
) {
    let mut refused = None;
    let _ = request.respond::<Control>(|control| {
        if !tasks_may_control(supervisor, &control.service) {
            refused = Some(control.service.clone());
            return Err(ErrorCode::Service(ERROR_PROTECTED));
        }
        supervisor.note(&format!(
            "tasks control caller={caller} action={} service={}",
            control.action.word(),
            control.service
        ));
        supervisor
            .control(control.action, &control.service, now)
            .map(|state| ControlReply { state })
            .map_err(control_code)
    });
    if let Some(service) = refused {
        supervisor.note(&format!(
            "refused request caller={caller} reason=protected service={service}"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernel_gets_the_word_of_the_profile() {
        let file = std::env::temp_dir().join(format!("init-energy-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        assert!(!give_energy(&file, PowerProfile::Saver), "no such file: none is made");
        assert!(!file.exists());
        for (profile, word) in [
            (PowerProfile::Saver, "saver"),
            (PowerProfile::Balanced, "balanced"),
            (PowerProfile::Performance, "performance"),
        ] {
            std::fs::write(&file, "").unwrap();
            assert!(give_energy(&file, profile));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), word);
        }
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn only_the_admin_pseudo_method_makes_an_administrator() {
        let policy = Policy::from_toml_str(
            r#"
[[rule]]
identity = "system.admin"
call = ["init.status", "init.control", "init.admin"]
[[rule]]
identity = "app.viewer"
call = ["init.status", "init.control"]
[[rule]]
identity = "system.powerd"
call = ["init.power", "init.shutdown"]
[[rule]]
identity = "system.taskd"
call = ["init.status", "init.control", "init.tasks"]
"#,
        )
        .unwrap();
        let admins = Admins::new(Some(policy));
        assert!(admins.allows("system.admin"));
        assert!(admins.allows_power("system.powerd") && !admins.allows("system.powerd"));
        assert!(!admins.allows("app.viewer"));
        assert!(admins.allows_tasks("system.taskd") && !admins.allows("system.taskd"));
        assert!(!admins.allows_power("system.taskd") && !admins.allows_tasks("app.viewer"));
        assert!(!admins.allows("Not A Name"));
        assert!(!Admins::new(None).allows("system.admin"));
        assert!(!admins.allows_power("app.viewer") && !Admins::new(None).allows_power("x.y"));
        assert!(!Admins::load(Path::new("/nonexistent/policy.toml")).allows("system.admin"));
        assert_eq!(control_code(ControlError::Unknown), ErrorCode::Service(1));
    }
}
