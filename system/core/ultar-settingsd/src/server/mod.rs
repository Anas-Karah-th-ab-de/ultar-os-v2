//! The bus service: connects the core to `ultar-bus`.
//!
//! One thread owns the [`Core`] and handles everything in arrival order:
//! requests to the `settings` service, capability reports of the device
//! service and deadlines (write delay, confirm-or-revert). Without work the
//! thread blocks; there is no polling.

use crate::access::{Access, Caller};
use crate::clock::Clock;
use crate::core::{Core, Event};
use crate::error::SettingsError;
use crate::store::Notice;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use ultar_bus::messages::devices;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{
    Accessibility, Changed, Confirm, Get, GetReply, ListReply, ListRequest, PendingConfirmation,
    PendingReply, PendingResolved, Reset, ResetReply, Revert, Set, SetAccessibility, SetDisplays,
    SetReply, Shutdown, StoreReport, WriteState,
};
use ultar_bus::messages::settings_history::{History as HistoryCall, HistoryReply, Record, Undo};
use ultar_bus::{BusError, Call, Client, ErrorCode, IncomingRequest, ServiceEndpoint};

mod accessibility;
mod confirm;
mod convert;
mod history;
mod stats;
mod whose;

use history::{remember, undo, Saver};

pub use convert::{capabilities_from_bus, store_notice};
pub use stats::ServerStats;

/// Requests and reports that may wait for the service thread.
const QUEUE: usize = 256;

/// Called with failures nobody is waiting for (a write that failed after
/// the request was answered, an applier that failed on a timed-out revert).
pub type ErrorSink = Box<dyn Fn(&SettingsError) + Send>;

enum Input {
    Request(Box<IncomingRequest>),
    /// A request to `history.record` (never one to `settings`).
    Record(Box<IncomingRequest>),
    Capabilities(devices::Capabilities),
    /// The person in front changed (`session.state`), and who else is signed in.
    Session(SessionState),
    /// Whose apps run in the background (`launcher.owners`).
    Owners(ultar_bus::messages::launcher::Owners),
    Tick(SyncSender<()>),
    /// A request that waited for an administrator's password (`confirm.rs`).
    Confirmed(Box<confirm::Answer>),
    Stop,
}

/// What a server is started with.
pub struct ServerParts {
    /// Connection to the bus; the identity must be allowed to register
    /// `settings` and to publish `settings.*`.
    pub bus: Client,
    /// The opened core.
    pub core: Core,
    /// Who counts as administrator.
    pub access: Box<dyn Access>,
    /// The clock the core was opened with.
    pub clock: Arc<dyn Clock>,
    /// What the store reported while loading; published as retained
    /// `settings.store_report`.
    pub notices: Vec<Notice>,
    /// Receiver of failures nobody waits for.
    pub on_error: ErrorSink,
    /// How long to keep trying when the name `settings` is still held by a
    /// previous instance whose connection the broker has not cleaned up
    /// yet (restart right after a crash). Zero: one attempt.
    pub register_wait: Duration,
}

/// Pause between attempts to register the service name.
const REGISTER_RETRY: Duration = Duration::from_millis(20);

fn register(bus: &Client, wait: Duration) -> Result<ServiceEndpoint, BusError> {
    let started = Instant::now();
    loop {
        match bus.register(crate::access::SERVICE) {
            Err(BusError::Remote(ErrorCode::NameTaken)) if started.elapsed() < wait => {
                thread::sleep(REGISTER_RETRY);
            }
            other => return other,
        }
    }
}

/// Stops a running [`Server`] from another thread (a signal handler's
/// stop hook). The service writes everything to disk before it ends, and
/// [`Server::wait`] returns.
#[derive(Clone)]
pub struct Stopper {
    input: SyncSender<Input>,
}

impl Stopper {
    /// Asks the service to end. Does nothing if it has ended already.
    pub fn stop(&self) {
        let _ = self.input.send(Input::Stop);
    }
}

/// A running settings service.
pub struct Server {
    input: SyncSender<Input>,
    thread: Option<JoinHandle<()>>,
    stats: Arc<ServerStats>,
    bus: Client,
}

fn decode<C: Call>(request: &IncomingRequest) -> Result<C, ErrorCode> {
    request.decode::<C>().map_err(|error| match error {
        BusError::Malformed => ErrorCode::BadPayload,
        other => other.code(),
    })
}

struct Worker {
    bus: Client,
    core: Core,
    history: crate::history::History,
    saver: Saver,
    access: Box<dyn Access>,
    clock: Arc<dyn Clock>,
    on_error: ErrorSink,
    stats: Arc<ServerStats>,
    /// The service thread's own queue (answers of the system dialog come back here).
    inputs: SyncSender<Input>,
    /// Grants of the system dialog already used.
    ledger: ultar_bus::messages::sysdialog::grant::Ledger,
    /// The request being served was confirmed by an administrator's password.
    confirmed: bool,
    /// The last write failed (`settings.write_state` says so until a write works again).
    write_failed: bool,
    /// Whose values a caller reads and changes.
    whose: whose::Whose,
}

impl Worker {
    fn publish_events(&mut self) {
        for event in self.core.take_events() {
            let sent = match event {
                Event::Changed { key, value } => self.bus.publish(&Changed {
                    key,
                    value: value.into(),
                }),
                Event::Pending {
                    key,
                    value,
                    previous,
                    seconds,
                } => self.bus.publish(&PendingConfirmation {
                    key,
                    value: value.into(),
                    previous: previous.into(),
                    seconds,
                }),
                Event::Resolved {
                    key,
                    outcome,
                    value,
                } => self.bus.publish(&PendingResolved {
                    key,
                    outcome,
                    value: value.into(),
                }),
            };
            if sent.is_err() {
                self.stats.lost_events.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Decodes the call, runs it, announces what changed and only then
    /// answers: a caller that has its answer can rely on the events being
    /// on their way to every subscriber.
    fn serve<C: Call>(
        &mut self,
        request: IncomingRequest,
        run: impl FnOnce(&mut Core, &Caller, C) -> Result<C::Reply, SettingsError>,
    ) {
        let mut caller = Caller::new(request.caller(), self.access.as_ref());
        // confirmed in the system dialog for exactly this change (confirm.rs)
        caller.admin |= self.confirmed;
        let behind = self.whose.behind(request.caller()).map(str::to_owned);
        let outcome = decode::<C>(&request).and_then(|call| {
            let answer = match &behind {
                None => run(&mut self.core, &caller, call),
                Some(person) => self
                    .core
                    .as_person(person, |core| run(core, &caller, call))
                    .and_then(|(answer, notices)| {
                        self.report(&notices);
                        answer
                    }),
            };
            answer.map_err(|error| error.code())
        });
        self.publish_events();
        let _ = match outcome {
            Ok(reply) => request.reply(&reply),
            Err(code) => request.fail(code),
        };
    }

    /// `set`, `reset`, `undo` (each kept in the history) and `history`.
    fn change(&mut self, request: IncomingRequest) {
        if !self.confirmed {
            if let Some(subject) = confirm::subject_for(&self.core, self.access.as_ref(), &request)
            {
                confirm::ask(&self.bus, &self.inputs, request, subject);
                return;
            }
        }
        let mut history = std::mem::take(&mut self.history);
        match request.method() {
            "set" => self.serve::<Set>(request, |core, caller, call| {
                let old = core.get(&call.key).ok();
                let changed = core.set(caller, &call.key, call.value.into())?;
                remember(
                    &mut history,
                    core,
                    caller,
                    &call.key,
                    old.filter(|_| changed),
                );
                Ok(SetReply { changed })
            }),
            "reset" => self.serve::<Reset>(request, |core, caller, call| {
                let old = core.get(&call.key).ok();
                let changed = core.reset(caller, &call.key)?;
                remember(
                    &mut history,
                    core,
                    caller,
                    &call.key,
                    old.filter(|_| changed),
                );
                Ok(ResetReply { changed })
            }),
            "undo" => self.serve::<Undo>(request, |core, caller, call| {
                undo(&mut history, core, caller, call.id)
            }),
            _ => {
                let person = self.whose.behind(request.caller());
                let entries = history.entries_for(person.or(self.core.person()));
                self.serve::<HistoryCall>(request, |_, _, _| Ok(HistoryReply { entries }));
            }
        }
        self.history = history;
    }

    /// Handles one request; returns `false` when the service has to end.
    fn handle(&mut self, request: IncomingRequest) -> bool {
        self.stats.requests.fetch_add(1, Ordering::Relaxed);
        match request.method() {
            "get" => self.serve::<Get>(request, |core, _, call| {
                let value = core.get(&call.key)?;
                Ok(GetReply {
                    value: Some(value.into()),
                })
            }),
            "set" | "history" | "undo" | "reset" => self.change(request),
            // login.access: only `accessibility.*` (server/accessibility.rs).
            "set_accessibility" => {
                self.serve::<SetAccessibility>(request, accessibility::set);
            }
            "accessibility" => {
                self.serve::<Accessibility>(request, |core, _, _| Ok(accessibility::values(core)));
            }
            "list" => self.serve::<ListRequest>(request, |core, caller, call| {
                let panels = core.list(caller, call.panel.as_deref())?;
                Ok(ListReply { panels })
            }),
            "confirm" => self.serve::<Confirm>(request, |core, _, call| {
                let resolved = core.confirm(call.key.as_deref())?;
                Ok(PendingReply { resolved })
            }),
            "revert" => self.serve::<Revert>(request, |core, _, call| {
                let resolved = core.revert(call.key.as_deref())?;
                Ok(PendingReply { resolved })
            }),
            "set_displays" => self.serve::<SetDisplays>(request, |core, caller, call| {
                core.set_displays(caller, &call.displays)
            }),
            "shutdown" => {
                let mut stop = false;
                self.serve::<Shutdown>(request, |core, caller, _| {
                    if !caller.admin {
                        return Err(SettingsError::NotPermitted);
                    }
                    stop = true;
                    core.flush().map(|_| ())
                });
                return !stop;
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
        true
    }

    /// Another person came in front: their own values take effect; what loading their file
    /// found is published like the report at the start.
    fn person(&mut self, person: Option<&str>) {
        match self.core.set_person(person) {
            Ok(notices) => self.report(&notices),
            Err(error) => (self.on_error)(&error),
        }
    }

    /// Publishes what loading a file found, if anything.
    fn report(&self, notices: &[Notice]) {
        if notices.is_empty() {
            return;
        }
        let report = StoreReport {
            notices: notices.iter().map(store_notice).collect(),
        };
        if self.bus.publish(&report).is_err() {
            self.stats.lost_events.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn tick(&mut self) {
        let result = self.core.tick();
        self.after_write(result);
        self.publish_events();
        self.saver
            .save_due(&mut self.history, self.core.dir(), Instant::now());
    }

    /// Reports a failure nobody waits for (log) and tells subscribers on the retained
    /// `settings.write_state` when writing fails and when it works again.
    fn after_write(&mut self, result: Result<(), SettingsError>) {
        match result {
            Err(error) => {
                (self.on_error)(&error);
                if matches!(error, SettingsError::Store(_)) && !self.write_failed {
                    let code = match error.code() {
                        ErrorCode::Service(code) => code,
                        _ => 0,
                    };
                    let state = WriteState {
                        failed: true,
                        code,
                        text: Some(ultar_bus::Text::key(error.message_key())),
                    };
                    self.write_failed = self.bus.publish(&state).is_ok();
                }
            }
            Ok(()) if self.write_failed && !self.core.is_dirty() => {
                if self.bus.publish(&WriteState::default()).is_ok() {
                    self.write_failed = false;
                }
            }
            Ok(()) => {}
        }
    }

    fn next_input(&mut self, inputs: &Receiver<Input>) -> Option<Input> {
        loop {
            let wait = self
                .core
                .next_deadline()
                .and_then(|deadline| self.clock.real_wait(deadline));
            let wait = Saver::sooner(wait, self.saver.due_in(&self.history, Instant::now()));
            let Some(wait) = wait else {
                return inputs.recv().ok();
            };
            match inputs.recv_timeout(wait) {
                Ok(input) => return Some(input),
                Err(RecvTimeoutError::Timeout) => self.tick(),
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    fn run(mut self, inputs: &Receiver<Input>) {
        self.publish_events();
        while let Some(input) = self.next_input(inputs) {
            match input {
                Input::Request(request) => {
                    if !self.handle(*request) {
                        break;
                    }
                }
                Input::Record(request) => {
                    let mut history = std::mem::take(&mut self.history);
                    self.serve::<Record>(*request, |_, caller, call| {
                        history::record(&mut history, caller, call)
                    });
                    self.history = history;
                }
                Input::Capabilities(report) => {
                    let updated = capabilities_from_bus(&self.core.capabilities(), &report);
                    self.core.set_capabilities(updated);
                    self.stats.capability_report_taken();
                }
                Input::Session(state) => {
                    self.person(state.user.as_deref());
                    self.whose.session = state;
                }
                Input::Owners(owners) => self.whose.owners = owners,
                Input::Tick(done) => {
                    self.tick();
                    let _ = done.send(());
                    continue;
                }
                Input::Confirmed(answer) => {
                    let confirm::Answer {
                        request,
                        subject,
                        grant,
                        asked_ms,
                    } = *answer;
                    let now = ultar_bus::messages::sysdialog::grant::now_ms();
                    if self
                        .ledger
                        .spend(grant.as_ref(), &subject, asked_ms, now)
                        .is_ok()
                    {
                        self.confirmed = true;
                        self.change(*request);
                        self.confirmed = false;
                    } else {
                        let _ = request.fail(SettingsError::NotPermitted.code());
                    }
                }
                Input::Stop => break,
            }
            self.tick();
        }
        let result = self.core.flush().map(|_| ());
        self.after_write(result);
        self.saver.save_now(&mut self.history, self.core.dir());
        self.publish_events();
    }
}

fn spawn(name: &str, body: impl FnOnce() + Send + 'static) -> Result<JoinHandle<()>, BusError> {
    thread::Builder::new()
        .name(name.to_owned())
        .spawn(body)
        .map_err(BusError::Io)
}

/// Hands the requests to `history.record` to the service thread (only `record` is served
/// under that name).
fn serve_records(recorder: ServiceEndpoint, records: SyncSender<Input>) -> Result<(), BusError> {
    spawn("settingsd-history", move || {
        recorder.run(|request| {
            if request.method() == Record::METHOD {
                let _ = records.send(Input::Record(Box::new(request)));
            } else {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        });
    })
    .map(|_| ())
}

/// Hands the reports the service follows to its thread ([`whose::follow`]):
/// - the device's capabilities – the device service may start later: the ones given at start hold
///   until then;
/// - the person in front (`session.state`, retained; only the session service may publish it):
///   the values of the person's scope follow that person (OFFEN-PLAN 1.6). Without the right to
///   follow it (an older policy) the default file stays in use for everybody, as before;
/// - whose apps run in the background ([`whose`]).
fn follow_reports(bus: &Client, forward: &SyncSender<Input>) -> Result<(), BusError> {
    whose::follow(bus, "settingsd-caps", forward.clone(), Input::Capabilities)?;
    whose::follow(bus, "settingsd-person", forward.clone(), Input::Session)?;
    whose::follow(bus, "settingsd-owners", forward.clone(), Input::Owners)
}

impl Server {
    /// Registers the `settings` service and starts serving.
    pub fn start(parts: ServerParts) -> Result<Server, BusError> {
        let ServerParts {
            bus,
            core,
            access,
            clock,
            notices,
            on_error,
            register_wait,
        } = parts;
        let endpoint = register(&bus, register_wait)?;
        // `history.record`: the same thread, a name of its own (the bus policy opens it to
        // the system services that report rights and installations). A policy without the
        // name leaves the history to the settings alone.
        let recorder = bus.register(history::SERVICE).ok();
        if !notices.is_empty() {
            let report = StoreReport {
                notices: notices.iter().map(store_notice).collect(),
            };
            bus.publish(&report)?;
        }
        let (input, inputs) = sync_channel(QUEUE);
        let stats = Arc::new(ServerStats::default());
        let requests = input.clone();
        spawn("settingsd-inbox", move || {
            endpoint.run(|request| {
                let _ = requests.send(Input::Request(Box::new(request)));
            });
        })?;
        if let Some(recorder) = recorder {
            serve_records(recorder, input.clone())?;
        }
        follow_reports(&bus, &input)?;
        let worker = Worker {
            bus: bus.clone(),
            history: crate::history_store::load(core.dir()),
            saver: Saver::default(),
            core,
            access,
            clock,
            on_error,
            stats: Arc::clone(&stats),
            inputs: input.clone(),
            ledger: ultar_bus::messages::sysdialog::grant::Ledger::new(),
            confirmed: false,
            write_failed: false,
            whose: whose::Whose::default(),
        };
        let thread = spawn("settingsd", move || worker.run(&inputs))?;
        Ok(Server {
            input,
            thread: Some(thread),
            stats,
            bus,
        })
    }

    /// Lets the service do what is due at the current time and returns
    /// when it is done. With a real clock the service wakes by itself;
    /// owners of a manual clock call this after moving the time.
    /// Returns `false` when the service has ended.
    pub fn tick(&self) -> bool {
        let (done, wait) = sync_channel(1);
        self.input.send(Input::Tick(done)).is_ok() && wait.recv().is_ok()
    }

    /// A handle that ends the service from another thread.
    pub fn stopper(&self) -> Stopper {
        Stopper {
            input: self.input.clone(),
        }
    }

    /// Counters of the server.
    pub fn stats(&self) -> &ServerStats {
        &self.stats
    }

    /// Blocks until the service ends (a `settings.shutdown` call or a
    /// [`Stopper`]), then leaves the bus.
    pub fn wait(mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.bus.close();
    }

    /// Ends the service: everything is written to disk first.
    pub fn stop(mut self) {
        self.end();
    }

    fn end(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = self.input.send(Input::Stop);
            let _ = thread.join();
        }
        // Ends the inbox and capability threads.
        self.bus.close();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.end();
    }
}
