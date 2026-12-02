//! The bus side of the service for apps from other systems (`messages::foreign`).
//!
//! Calls are answered at once; anything that takes time (reading a package, the
//! administrator's confirmation, the package manager) runs as one job on a worker
//! thread – one job at a time – and reports on `foreign.progress`.

use crate::android::{self, Line, Verdict};
use crate::jobs::{self, Ctx, Request};
use crate::layout::{size_of, Layout};
use crate::state::State;
use std::path::PathBuf;
use ultar_bus::messages::foreign::{
    AndroidLine, AndroidLineReply, Changed, Failure, Inspect, InspectReply, Install, InstallFrom,
    InstallOutcome, InstallReply, List, ListReply, Outcome, OutcomeReply, Remove, RuntimeState,
    RuntimeStateReply, RuntimeUpdate, SetAndroid, SetChoices, Source, Step, ANDROID_DENIED,
    ANDROID_ERROR, ANDROID_GRANTED, ANDROID_OK, ANDROID_UNAVAILABLE, ANDROID_WORDS, MAX_APPS,
    SERVICE,
};
use ultar_bus::messages::notify::{Body, Category, Dismiss, Post, Urgency};
use ultar_bus::messages::sysdialog::{AskPermission, Decision, CALL_TIMEOUT_MS, MAX_APP_NAME};
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest};
use ultar_bus::{Text, TextArg};
use ultar_service::log::{Level, Record};
use ultar_svckit::{Bus, Service};

/// Longest wait for the notification service.
const NOTE_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
/// Most notifications of Android apps remembered for withdrawing.
const MAX_NOTES: usize = 256;
/// The Android permission for notifications.
const NOTES: &str = "android.permission.POST_NOTIFICATIONS";

/// The service.
pub struct ForeignService {
    ctx: Ctx,
    state: State,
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
    once: Vec<(String, String)>,
    /// Apps the person is being asked about right now (one question per app).
    asking: Vec<String>,
    /// Notifications of Android apps: (app, the app's number, the notification's id).
    notes: Vec<(String, u32, u64)>,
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
        }
    }

    /// Checks components against the keys in `dir` (tests; a device has its built-in ones).
    #[must_use]
    pub fn with_trusted_keys(mut self, dir: PathBuf) -> Self {
        self.ctx.trusted = dir;
        self
    }

    /// Installs or replaces the Linux area from a signed component on a drive or in the
    /// areas (`component.rs`); an area holding the person's programs is never replaced.
    fn runtime_update(&mut self, caller: String, bus: &Bus<'_, Self>) -> InstallOutcome {
        if self.busy {
            return InstallOutcome::Busy;
        }
        let job = self.job_id();
        let ctx = self.ctx.clone();
        // `.deb` programs live in the area, Windows programs run with its Wine
        let holds_apps = !self.state.apps.is_empty();
        self.busy = bus.later(move |client| {
            let result =
                crate::component::update(&ctx, client, job, &caller, holds_apps).map(|u| match u {
                    crate::component::Updated::Cancelled => None,
                    crate::component::Updated::Installed(_)
                    | crate::component::Updated::Unchanged => Some(Vec::new()),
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

    fn save(&self, bus: &Bus<'_, Self>) -> bool {
        self.forget_size();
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
            InstallFrom::File(_) => return InstallOutcome::Invalid,
            // packages of the sources need the network, which the installation cell gets
            // only with the kernel's barrier (stage P0, docs/FREMD-APPS.md)
            InstallFrom::Archive(name) => {
                return self.fail_now(&name, Failure::Network, bus);
            }
        };
        let windows = match crate::detect::open_source(&self.ctx.sources, &path).map(|o| o.source) {
            Ok(Source::Deb) => false,
            Ok(Source::Exe | Source::Msi) if self.ctx.layout.windows_installed() => true,
            Ok(Source::Apk) if self.ctx.layout.android_installed() => false,
            Ok(Source::Unknown) | Err(_) => return InstallOutcome::Invalid,
            Ok(_) => return InstallOutcome::NotAvailable,
        };
        let job = self.job_id();
        let (ctx, state) = (self.ctx.clone(), self.state.clone());
        let request = Request {
            job,
            caller,
            path,
            choices: install.choices,
        };
        self.busy = bus.later(move |client| {
            let result = if windows {
                crate::windows::install(&ctx, client, &state, &request)
            } else {
                jobs::install_file(&ctx, client, &state, &request)
            };
            Box::new(move |s: &mut ForeignService, bus| s.finished(job, result, bus))
        });
        if self.busy {
            InstallOutcome::Started(job)
        } else {
            InstallOutcome::Busy
        }
    }

    /// A job that cannot start: its end is published at once.
    fn fail_now(&mut self, name: &str, failure: Failure, bus: &Bus<'_, Self>) -> InstallOutcome {
        if !crate::desktop::package_name_ok(name) {
            return InstallOutcome::Invalid;
        }
        let job = self.job_id();
        bus.publish(&ultar_bus::messages::foreign::Progress {
            job,
            step: Step::Failed(failure),
            percent: 100,
            apps: Vec::new(),
        });
        InstallOutcome::Started(job)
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
                bus.log(Record::new(Level::Warn, "foreign.install_failed"));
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

    /// `foreign.set_android`: the person's decision about one Android permission.
    fn set_android(&mut self, set: SetAndroid, bus: &Bus<'_, Self>) -> Outcome {
        if !ANDROID_WORDS.contains(&set.word.as_str()) {
            return Outcome::Invalid;
        }
        let Some(mut record) = self.state.get(&set.id).cloned() else {
            return Outcome::Unknown;
        };
        if !record.android.set(&set.word, set.allow) {
            return Outcome::Invalid;
        }
        self.once
            .retain(|(id, word)| !(id == &set.id && word == &set.word));
        if !set.allow && set.word == "notifications" {
            self.withdraw_notes(&set.id, bus);
        }
        self.state.put(record);
        if self.save(bus) {
            Outcome::Done
        } else {
            Outcome::Failed
        }
    }

    /// Withdraws every notification of the app `id`.
    fn withdraw_notes(&mut self, id: &str, bus: &Bus<'_, Self>) {
        for (_, _, note) in self.notes.iter().filter(|(app, _, _)| app == id) {
            let _ = bus.call(&Dismiss { id: *note }, NOTE_WAIT);
        }
        self.notes.retain(|(app, _, _)| app != id);
    }

    /// `foreign.android_line`: a line of a running Android app (see [`crate::android`]).
    fn android_line(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let answer = |request: IncomingRequest, word: &str| {
            let _ = request.reply(&AndroidLineReply {
                answer: word.to_owned(),
            });
        };
        let Ok(call) = request.decode::<AndroidLine>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let record = self
            .state
            .get(&call.id)
            .filter(|a| a.source == Source::Apk.word())
            .cloned();
        let (Some(record), Some(line)) = (record, android::parse(&call.line)) else {
            return answer(request, ANDROID_ERROR);
        };
        let once = |s: &Self, permission: &str| {
            ultar_bus::messages::foreign::android_word(permission).is_some_and(|w| {
                s.once
                    .iter()
                    .any(|(id, word)| id == &record.id && word == w)
            })
        };
        match line {
            Line::Ended => {
                self.once.retain(|(id, _)| id != &record.id);
                self.withdraw_notes(&record.id, bus);
                answer(request, ANDROID_OK);
            }
            Line::Query(permission) => {
                let granted =
                    android::verdict(&record, once(self, &permission), &permission, false)
                        == Verdict::Granted;
                answer(
                    request,
                    if granted {
                        ANDROID_GRANTED
                    } else {
                        ANDROID_DENIED
                    },
                );
            }
            Line::Ask(permission) => {
                match android::verdict(&record, once(self, &permission), &permission, true) {
                    Verdict::Granted => answer(request, ANDROID_GRANTED),
                    Verdict::Denied => answer(request, ANDROID_DENIED),
                    Verdict::Unavailable => answer(request, ANDROID_UNAVAILABLE),
                    Verdict::AskPerson(word) => self.ask_person(request, &record, word, bus),
                }
            }
            Line::Notify {
                number,
                title,
                text,
            } => {
                let allowed =
                    android::verdict(&record, once(self, NOTES), NOTES, false) == Verdict::Granted;
                if !allowed {
                    return answer(request, ANDROID_DENIED);
                }
                self.withdraw_note(&record.id, number, bus);
                let title = if title.is_empty() {
                    record.name.clone()
                } else {
                    title
                };
                let post = Post {
                    urgency: Urgency::Normal,
                    category: Category::App,
                    app_id: record.id.clone(),
                    title: Text::key("foreign.android.note").with(TextArg::Verbatim(title)),
                    body: if text.is_empty() {
                        Body::Empty
                    } else {
                        Body::Verbatim(text)
                    },
                    actions: Vec::new(),
                };
                match bus.call(&post, NOTE_WAIT) {
                    Ok(reply) => {
                        if self.notes.len() >= MAX_NOTES {
                            self.notes.remove(0);
                        }
                        self.notes.push((record.id.clone(), number, reply.id));
                        answer(request, ANDROID_OK);
                    }
                    Err(_) => answer(request, ANDROID_ERROR),
                }
            }
            Line::Cancel(number) => {
                self.withdraw_note(&record.id, number, bus);
                answer(request, ANDROID_OK);
            }
        }
    }

    fn withdraw_note(&mut self, id: &str, number: u32, bus: &Bus<'_, Self>) {
        let same = |(app, n, _): &(String, u32, u64)| app == id && *n == number;
        if let Some((_, _, note)) = self.notes.iter().find(|n| same(n)) {
            let _ = bus.call(&Dismiss { id: *note }, NOTE_WAIT);
        }
        self.notes.retain(|n| !same(n));
    }

    /// Asks the person in the system dialog (on a worker; the loop stays free) and
    /// answers the app with the decision. One question per app at a time; with no dialog
    /// or no answer in time the app is refused and nothing is recorded.
    fn ask_person(
        &mut self,
        request: IncomingRequest,
        record: &crate::state::AppRecord,
        word: &'static str,
        bus: &Bus<'_, Self>,
    ) {
        let refuse = |request: IncomingRequest| {
            let _ = request.reply(&AndroidLineReply {
                answer: ANDROID_DENIED.to_owned(),
            });
        };
        let Some(permission) = android::dialog_permission(word) else {
            return refuse(request);
        };
        if self.asking.contains(&record.id) {
            return refuse(request);
        }
        let ask = AskPermission {
            app_id: record.id.clone(),
            app_name: record.name.chars().take(MAX_APP_NAME).collect(),
            permission,
            reason: None,
        };
        let id = record.id.clone();
        self.asking.push(id.clone());
        // the request moves to the worker; a refused start drops it and the launcher's
        // call fails, which the app's runtime reads as a refusal
        let started = bus.later(move |client: &Client| {
            let decision = client
                .call(&ask, std::time::Duration::from_millis(CALL_TIMEOUT_MS))
                .ok()
                .map(|r| r.decision);
            Box::new(
                move |s: &mut ForeignService, bus: &Bus<'_, ForeignService>| {
                    s.asking.retain(|a| a != &id);
                    let granted = s.decided(&id, word, decision, bus);
                    let _ = request.reply(&AndroidLineReply {
                        answer: if granted {
                            ANDROID_GRANTED
                        } else {
                            ANDROID_DENIED
                        }
                        .to_owned(),
                    });
                },
            )
        });
        if !started {
            self.asking.retain(|a| a != &record.id);
            bus.log(Record::new(Level::Warn, "foreign.android_ask_refused_busy"));
        }
    }

    /// Records the person's decision; `true`: the app may use it now.
    fn decided(
        &mut self,
        id: &str,
        word: &'static str,
        decision: Option<Decision>,
        bus: &Bus<'_, Self>,
    ) -> bool {
        let Some(mut record) = self.state.get(id).cloned() else {
            return false;
        };
        match decision {
            Some(Decision::AllowOnce) => {
                self.once.push((id.to_owned(), word.to_owned()));
                true
            }
            Some(Decision::AllowAlways) => {
                let stored = record.android.set(word, true);
                self.state.put(record);
                stored && self.save(bus)
            }
            Some(Decision::Deny) => {
                // a refusal is remembered: the app does not ask again until the person
                // changes it in the settings
                record.android.set(word, false);
                self.state.put(record);
                self.save(bus);
                false
            }
            // no dialog, no answer in time: refused for now, nothing recorded
            None => false,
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
        self.state.apps.retain(|a| a.id != record.id);
        self.once.retain(|(id, _)| id != &record.id);
        self.withdraw_notes(&record.id, bus);
        if !record.icon.is_empty() {
            let _ = std::fs::remove_file(&record.icon);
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

    fn start(&mut self, bus: &Bus<'_, Self>) {
        if self.ctx.layout.ensure().is_err() {
            bus.log(Record::new(Level::Error, "foreign.root_not_usable"));
        }
        // an area replaced before the last start is emptied now, before any app of it runs
        let root = &self.ctx.layout.root;
        if ["linux.old", "linux.new"]
            .iter()
            .any(|n| root.join(n).exists())
        {
            let ctx = self.ctx.clone();
            self.busy = bus.later(move |_client: &Client| {
                crate::component::tidy(&ctx);
                Box::new(|s: &mut ForeignService, _: &Bus<'_, ForeignService>| s.busy = false)
            });
        }
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let caller = request.caller().to_owned();
        match request.method() {
            m if m == Inspect::METHOD => {
                // reading a package runs a cell: on a worker, the loop stays free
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
            m if m == Install::METHOD => {
                answer::<Install>(request, |i| InstallReply {
                    outcome: self.install(i, caller, bus),
                });
            }
            m if m == List::METHOD => {
                let apps = self
                    .state
                    .apps
                    .iter()
                    .take(MAX_APPS)
                    .map(|a| a.listed())
                    .collect();
                answer::<List>(request, |_| ListReply { apps });
            }
            m if m == SetChoices::METHOD => {
                answer::<SetChoices>(request, |s| OutcomeReply {
                    outcome: self.set_choices(s, caller, bus),
                });
            }
            m if m == SetAndroid::METHOD => {
                answer::<SetAndroid>(request, |a| OutcomeReply {
                    outcome: self.set_android(a, bus),
                });
            }
            m if m == AndroidLine::METHOD => self.android_line(request, bus),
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
                // a signed component on a drive or in the areas (the Store's downloads);
                // without one, the area's sources would need the network (see `install`)
                let outcome = self.runtime_update(caller, bus);
                answer::<RuntimeUpdate>(request, |_| InstallReply { outcome });
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }
}
