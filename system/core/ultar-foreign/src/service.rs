//! The bus side of the service for apps from other systems (`messages::foreign`).
//!
//! Calls are answered at once; anything that takes time (reading a package, the
//! administrator's confirmation, the package manager) runs as one job on a worker
//! thread – one job at a time – and reports on `foreign.progress`.

use crate::jobs::{self, Ctx, Request};
use crate::layout::{size_of, Layout};
use crate::state::{AppRecord, State};
use std::path::{Path, PathBuf};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::foreign::{
    Cameras, Changed, Choices, Failure, Inspect, InspectReply, Install, InstallFrom,
    InstallOutcome, InstallReply, List, Microphones, Outcome, OutcomeReply, Remove, RuntimeState,
    RuntimeStateReply, RuntimeUpdate, SetChoices, Source, Step, SERVICE,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::person::InFront;
use ultar_svckit::{Bus, Service};

mod android;

/// What an installation runs on a worker thread.
type Work = fn(&Ctx, &Client, &State, &Request) -> Result<Option<Vec<AppRecord>>, Failure>;

/// The service.
pub struct ForeignService {
    ctx: Ctx,
    pub(crate) state: State,
    /// A job runs.
    busy: bool,
    next_job: u64,
    /// The bytes of the Linux area, counted once (a walk over the whole tree is slow on a
    /// small device) and counted again after anything that changes the area.
    runtime_size: std::cell::Cell<Option<u64>>,
    /// The last count (answered while a new one runs) and whether one runs.
    last_size: std::cell::Cell<u64>,
    counting: std::cell::Cell<bool>,
    /// Raised whenever the area changes: a count started before is not kept.
    size_gen: std::cell::Cell<u64>,
    /// Android permissions granted "this time only": (app, word), until the app ends.
    pub(crate) once: Vec<(String, String)>,
    /// Apps the person is being asked about right now (one question per app).
    asking: Vec<String>,
    /// Notifications of Android apps: (app, the app's number, the notification's id).
    pub(crate) notes: Vec<(String, u32, u64)>,
    /// The system's providers for Android apps: the contacts service (set when the
    /// service starts: the provider reads over the service's own bus connection); no
    /// provider of positions yet.
    devices: crate::devices::Devices,
    /// Whose answers count ([`crate::people`]).
    pub(crate) front: InFront,
}

impl ForeignService {
    /// The service with its places below `root`; `helper`: this program; `sources`:
    /// where files may come from (`detect::SOURCES` on a device).
    pub fn new(root: PathBuf, helper: PathBuf, sources: Vec<PathBuf>) -> Self {
        let layout = Layout::new(&root);
        // a damaged state is kept aside (never overwritten by an empty one): the launcher
        // still knows the apps, an administrator can look at it
        let state = State::load(&layout.state()).unwrap_or_else(|_| {
            let _ = std::fs::rename(layout.state(), layout.state().with_extension("damaged"));
            State::default()
        });
        Self {
            ctx: Ctx {
                layout,
                helper,
                sources,
                trusted: PathBuf::from(ultar_pkg::TRUSTED_DIR),
                room: Path::new("/").join(crate::memory::ROOM),
            },
            state,
            busy: false,
            next_job: 1,
            runtime_size: std::cell::Cell::new(None),
            last_size: std::cell::Cell::new(0),
            counting: std::cell::Cell::new(false),
            size_gen: std::cell::Cell::new(0),
            once: Vec::new(),
            asking: Vec::new(),
            notes: Vec::new(),
            devices: crate::devices::Devices::default(),
            front: InFront::default(),
        }
    }

    /// The kernel's camera node: while it exists, an Android app that declares the camera
    /// is told that the device has one (the pictures are the camera service's).
    #[must_use]
    pub fn with_camera_node(mut self, node: PathBuf) -> Self {
        self.devices.camera_node = Some(node);
        self
    }

    /// Reads from `file` how much room Android apps have (tests; a device: the kernel's
    /// [`crate::memory::ROOM`]).
    #[must_use]
    pub fn with_room(mut self, file: PathBuf) -> Self {
        self.ctx.room = file;
        self
    }

    /// Checks components against the keys in `dir` (tests; a device has its built-in ones).
    #[must_use]
    pub fn with_trusted_keys(mut self, dir: PathBuf) -> Self {
        self.ctx.trusted = dir;
        self
    }

    /// Installs or replaces the Linux area from a signed component on a drive or in the
    /// areas (`component.rs`); an area holding the person's programs is never replaced.
    fn runtime_update(
        &mut self,
        update: RuntimeUpdate,
        caller: String,
        bus: &Bus<'_, Self>,
    ) -> InstallOutcome {
        if !crate::component::choose::package_ok(&update.package) {
            return InstallOutcome::Invalid;
        }
        if self.busy {
            return InstallOutcome::Busy;
        }
        let job = self.job_id();
        let ctx = self.ctx.clone();
        let req = crate::component::Request {
            caller,
            package: update.package,
            // `.deb` programs live in the area, Windows programs run with its Wine
            holds_apps: !self.state.apps.is_empty(),
        };
        self.busy = bus.later(move |client| {
            let result = crate::component::update(&ctx, client, job, &req).map(|u| match u {
                crate::component::Updated::Cancelled => None,
                crate::component::Updated::Installed(_) | crate::component::Updated::Unchanged => {
                    Some(Vec::new())
                }
            });
            Box::new(move |s: &mut ForeignService, bus| s.finished(job, result, bus))
        });
        if self.busy {
            InstallOutcome::Started(job)
        } else {
            InstallOutcome::Busy
        }
    }

    fn job_id(&mut self) -> u64 {
        let id = self.next_job;
        self.next_job += 1;
        id
    }

    pub(crate) fn save(&self, bus: &Bus<'_, Self>) -> bool {
        self.forget_size();
        crate::symbol::refresh(&self.state.apps);
        let saved = self.state.save(&self.ctx.layout.state()).is_ok();
        if !saved {
            bus.log(Record::new(Level::Error, "foreign.state_not_saved"));
        }
        bus.publish(&Changed {});
        saved
    }

    fn install(&mut self, install: Install, caller: String, bus: &Bus<'_, Self>) -> InstallOutcome {
        if !install.choices.is_valid() {
            return InstallOutcome::Invalid;
        }
        if self.busy {
            return InstallOutcome::Busy;
        }
        if !self.ctx.layout.runtime_installed() {
            return InstallOutcome::RuntimeMissing;
        }
        let path = match install.from {
            InstallFrom::File(path) if crate::detect::path_ok(&path) => path,
            InstallFrom::Archive(name) if crate::desktop::package_name_ok(&name) => {
                return self.install_job(name, install.choices, caller, bus, jobs::install_archive);
            }
            _ => return InstallOutcome::Invalid,
        };
        let windows = match crate::detect::open_source(&self.ctx.sources, &path).map(|o| o.source) {
            Ok(Source::Deb) => false,
            Ok(Source::Exe | Source::Msi) if self.ctx.layout.windows_installed() => true,
            Ok(Source::Apk) if self.ctx.layout.android_installed() => false,
            Ok(Source::Unknown) | Err(_) => return InstallOutcome::Invalid,
            Ok(_) => return InstallOutcome::NotAvailable,
        };
        let work = if windows {
            crate::windows::install
        } else {
            jobs::install_file
        };
        self.install_job(path, install.choices, caller, bus, work)
    }

    /// `work` for `path` (a file, or a package's name) on a worker thread.
    fn install_job(
        &mut self,
        path: String,
        choices: Choices,
        caller: String,
        bus: &Bus<'_, Self>,
        work: Work,
    ) -> InstallOutcome {
        let job = self.job_id();
        let (ctx, state) = (self.ctx.clone(), self.state.clone());
        let request = Request {
            job,
            caller,
            path,
            choices,
        };
        self.busy = bus.later(move |client| {
            let result = work(&ctx, client, &state, &request);
            Box::new(move |s: &mut ForeignService, bus| s.finished(job, result, bus))
        });
        if self.busy {
            InstallOutcome::Started(job)
        } else {
            InstallOutcome::Busy
        }
    }

    fn finished(
        &mut self,
        job: u64,
        result: Result<Option<Vec<crate::state::AppRecord>>, Failure>,
        bus: &Bus<'_, Self>,
    ) {
        self.busy = false;
        self.forget_size();
        let progress = |step, apps| ultar_bus::messages::foreign::Progress {
            job,
            step,
            percent: 100,
            apps,
        };
        match result {
            Ok(Some(apps)) => {
                let ids: Vec<String> = apps.iter().map(|a| a.id.clone()).collect();
                for a in apps {
                    self.state.put(a);
                }
                self.save(bus);
                bus.log(
                    Record::new(Level::Info, "foreign.installed").count("apps", ids.len() as u64),
                );
                bus.publish(&progress(Step::Done, ids));
            }
            Ok(None) => bus.publish(&progress(Step::Cancelled, Vec::new())),
            Err(failure) => {
                let why = crate::fault::word(failure);
                bus.log(Record::new(Level::Warn, "foreign.install_failed").word("why", why));
                bus.publish(&progress(Step::Failed(failure), Vec::new()));
            }
        }
    }

    fn set_choices(&mut self, set: SetChoices, caller: String, bus: &Bus<'_, Self>) -> Outcome {
        if !set.choices.is_valid() {
            return Outcome::Invalid;
        }
        let Some(mut record) = self.state.get(&set.id).cloned() else {
            return Outcome::Unknown;
        };
        let widens = set.choices.widens(&record.choices());
        record.set_choices(&set.choices);
        if widens {
            // granting more is confirmed like an installation (never by the caller alone)
            if self.busy {
                return Outcome::Busy;
            }
            let job = self.job_id();
            self.busy = bus.later(move |client| {
                let result = jobs::change(client, &caller, job, &record);
                let apps = result.map(|r| r.map(|a| vec![a]));
                Box::new(move |s: &mut ForeignService, bus| s.finished(job, apps, bus))
            });
            return if self.busy {
                Outcome::Asking(job)
            } else {
                Outcome::Busy
            };
        }
        // taking back needs no confirmation
        if !jobs::register_one(bus.client(), &record) {
            return Outcome::Failed;
        }
        self.state.put(record);
        if self.save(bus) {
            Outcome::Done
        } else {
            Outcome::Failed
        }
    }

    fn remove(&mut self, remove: Remove, bus: &Bus<'_, Self>) -> Outcome {
        if self.busy {
            return Outcome::Busy;
        }
        let Some(record) = self.state.get(&remove.id).cloned() else {
            return Outcome::Unknown;
        };
        let call = ultar_bus::messages::launcher::Uninstall {
            app: record.id.clone(),
            keep_data: remove.keep_data,
        };
        let gone = bus.call(&call, std::time::Duration::from_secs(20));
        if gone.is_err() {
            return Outcome::Failed;
        }
        self.state.forget(&record.id);
        self.once.retain(|(id, _)| id != &record.id);
        self.withdraw_notes(&record.id, bus);
        if !record.icon.is_empty() {
            crate::symbol::remove(std::path::Path::new(&record.icon));
        }
        self.save(bus);
        let windows = matches!(
            Source::from_word(&record.source),
            Some(Source::Exe | Source::Msi)
        );
        if windows {
            // a Windows program lives in its own data (gone with the launcher's uninstall)
            // and its installer here: nothing of it is in the Linux area
            crate::windows::forget(&self.ctx, &record);
        }
        // a Linux package or an Android app: out of the Linux area again
        if !windows && !self.state.package_used(&record.package, &record.id) {
            let ctx = self.ctx.clone();
            self.busy = bus.later(move |_client: &Client| {
                let purged = jobs::take_out(&ctx, &record);
                Box::new(
                    move |s: &mut ForeignService, bus: &Bus<'_, ForeignService>| {
                        s.busy = false;
                        s.forget_size();
                        if purged.is_err() {
                            bus.log(Record::new(Level::Warn, "foreign.purge_failed"));
                        }
                    },
                )
            });
        }
        Outcome::Done
    }

    /// The area changed: its size is counted again when asked next.
    fn forget_size(&self) {
        self.runtime_size.set(None);
        self.size_gen.set(self.size_gen.get().wrapping_add(1));
    }

    /// The area's state at once: the size from the last count. A new count runs on a helper
    /// (the walk over the area took 30 s and more on the Ultar kernel; on the loop it held up
    /// every other call – a Remove right after waited past the caller's time limit).
    fn runtime_state(&self, bus: &Bus<'_, Self>) -> RuntimeStateReply {
        let installed = self.ctx.layout.runtime_installed();
        if installed && self.runtime_size.get().is_none() && !self.counting.get() {
            let (dir, generation) = (self.ctx.layout.runtime(), self.size_gen.get());
            let started = bus.later(move |_client: &Client| {
                let size = size_of(&dir, 400_000);
                Box::new(
                    move |s: &mut ForeignService, _bus: &Bus<'_, ForeignService>| {
                        s.counting.set(false);
                        s.last_size.set(size);
                        if s.size_gen.get() == generation {
                            s.runtime_size.set(Some(size));
                        }
                    },
                )
            });
            self.counting.set(started);
        }
        RuntimeStateReply {
            installed,
            version: self.ctx.layout.runtime_version(),
            size_bytes: if installed {
                self.runtime_size.get().unwrap_or(self.last_size.get())
            } else {
                0
            },
            busy: self.busy,
            windows: self.ctx.layout.windows_installed(),
            android: self.ctx.layout.android_installed(),
        }
    }

    /// `foreign.inspect`: reading a package runs a cell – on a worker, the loop stays free.
    fn inspect(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let job = self.job_id();
        let ctx = self.ctx.clone();
        let started = bus.later(move |_client: &Client| {
            answer::<Inspect>(request, |i| InspectReply {
                outcome: jobs::inspect(&ctx, &i.path, job),
            });
            Box::new(|_: &mut ForeignService, _: &Bus<'_, ForeignService>| {})
        });
        if !started {
            bus.log(Record::new(Level::Warn, "foreign.inspect_refused_busy"));
        }
    }
}

fn answer<C: Call>(request: IncomingRequest, reply: impl FnOnce(C) -> C::Reply) {
    let _ = match request.decode::<C>() {
        Ok(call) => request.reply(&reply(call)),
        Err(_) => request.fail(ErrorCode::BadPayload),
    };
}

impl Service for ForeignService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![SessionState::TOPIC, RemovedAccounts::TOPIC]
    }

    fn event(&mut self, event: RawEvent, bus: &Bus<'_, Self>) {
        self.follow_person(&event, bus);
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        // the contacts of the person in front, for Android apps the person allowed
        // (devices.rs decides who; the bus policy gives this service `contacts.list` only)
        self.devices.contacts = Some(Box::new(crate::contacts::BusContacts::new(
            bus.client().clone(),
        )));
        if self.ctx.layout.ensure().is_err() {
            bus.log(Record::new(Level::Error, "foreign.root_not_usable"));
        }
        // apps installed before there were raw symbols
        crate::symbol::refresh(&self.state.apps);
        // a power cut in the middle of a replacement: the old area is there before anybody asks
        crate::component::recover(&self.ctx.layout);
        // an area replaced before the last start is emptied now, before any app of it runs
        let left = crate::component::leftovers(&self.ctx.layout);
        if !left.is_empty() {
            let ctx = self.ctx.clone();
            self.busy = bus.later(move |_client: &Client| {
                crate::component::tidy(&ctx, &left);
                Box::new(|s: &mut ForeignService, _: &Bus<'_, ForeignService>| s.busy = false)
            });
        }
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Some(request) = self.android_request(request, bus) else {
            return;
        };
        let caller = request.caller().to_owned();
        match request.method() {
            m if m == Inspect::METHOD => self.inspect(request, bus),
            m if m == Install::METHOD => {
                answer::<Install>(request, |i| InstallReply {
                    outcome: self.install(i, caller, bus),
                });
            }
            m if m == List::METHOD => {
                answer::<List>(request, |_| self.state.listed());
            }
            m if m == Microphones::METHOD => {
                answer::<Microphones>(request, |_| self.state.microphones());
            }
            m if m == Cameras::METHOD => {
                let once = self.once_for("camera");
                answer::<Cameras>(request, |_| self.state.cameras(&once));
            }
            m if m == SetChoices::METHOD => {
                answer::<SetChoices>(request, |s| OutcomeReply {
                    outcome: self.set_choices(s, caller, bus),
                });
            }
            m if m == Remove::METHOD => {
                answer::<Remove>(request, |r| OutcomeReply {
                    outcome: self.remove(r, bus),
                });
            }
            m if m == RuntimeState::METHOD => {
                let reply = self.runtime_state(bus);
                answer::<RuntimeState>(request, |_| reply);
            }
            m if m == RuntimeUpdate::METHOD => {
                // a signed component on a drive or in the areas (the Store's downloads); without
                // one, or with programs of the person in the area, the packages of its sources
                answer::<RuntimeUpdate>(request, |u| InstallReply {
                    outcome: self.runtime_update(u, caller, bus),
                });
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }
}
