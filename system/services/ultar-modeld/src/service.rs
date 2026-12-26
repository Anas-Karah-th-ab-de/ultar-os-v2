//! The bus side: `model.state` (retained), `model.install`, `model.remove` and `model.scan`.
//!
//! An installation is a question first: an administrator confirms pack, size, licence and
//! drive in the system dialog (`sysdialog.authenticate` with the subject of exactly that
//! installation). Only then does the job's thread copy and check. A removal is asked the same
//! way (pack, size) before a file goes.

use crate::job::{self, Progress, Shared};
use crate::packs::{self, installable, Look};
use std::path::PathBuf;
use std::time::Duration;
use ultar_bus::messages::model::{
    Failure, Install, ModelState, Phase, Refusal, Remove, Scan, Started, CONFIRM_INSTALL,
    CONFIRM_REMOVE, SERVICE,
};
use ultar_bus::messages::sysdialog::{ActionSubject, AuthResult, Authenticate};
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_modelpack::net::Server;
use ultar_modelpack::source::Found;
use ultar_modelpack::store::Store;
use ultar_svckit::{Bus, Service};

/// How often the progress of a job is published.
pub const TICK: Duration = Duration::from_secs(2);
/// Every this many ticks without a job the drives are looked at again.
pub const LOOK_EVERY: u32 = 3;
/// Every this many ticks the server is asked again for its packs (an hour), and after an
/// attempt that failed (a minute).
pub const ASK_EVERY: u32 = 1800;
/// See [`ASK_EVERY`].
pub const ASK_AGAIN: u32 = 30;
/// How long the administrator has to answer.
pub const CONFIRM_TIME: Duration = Duration::from_secs(180);
/// The identity the system dialog names.
pub const APP_ID: &str = "system.modeld";

/// Where the service looks and writes.
#[derive(Debug, Clone)]
pub struct Paths {
    /// Mount points of the drives (`/media`).
    pub media: PathBuf,
    /// Trusted keys (`/etc/ultar/trusted-keys`).
    pub trusted: PathBuf,
    /// The model folder (`/data/ultar/models`).
    pub models: PathBuf,
    /// The installer's record (`/data/ultar/install/selection.toml`; `None`: no choice to take).
    pub selection: Option<PathBuf>,
    /// Who must own that record (root; tests: the test's user).
    pub selection_owner: u32,
    /// The store server's address (`None`: packs only from drives; the service then needs no
    /// network and the shipped file gives it none).
    pub server: Option<String>,
}

/// The model packs on the bus.
pub struct ModelD {
    paths: Paths,
    found: Vec<Found>,
    state: ModelState,
    published: Option<ModelState>,
    progress: Shared,
    ticks: u32,
    /// The server's packs, as it last listed them.
    online: Vec<Found>,
    /// Tick at which the server is asked next; `None`: it is being asked.
    ask_at: Option<u32>,
    /// The running job is the installer's choice, which is not marked as taken yet.
    following: bool,
}

/// The size for the question, in gigabytes with one decimal.
pub fn size_text(bytes: u64) -> String {
    let tenths = bytes / 100_000_000;
    format!("{}.{} GB", tenths / 10, tenths % 10)
}

/// Where a pack comes from: the server by its name, or the drive by its folder below the mount
/// points. That one has the kernel's name (`usb0-2048`); the dialog says what the drive is called.
pub fn origin(found: &Found) -> (&'static str, String) {
    if let Some(server) = found.server.as_deref().and_then(Server::new) {
        return ("server", server.host().to_owned());
    }
    let folder = found.dir.parent().and_then(|d| d.file_name());
    let folder = folder.map(|name| name.to_string_lossy().into_owned());
    ("drive", folder.unwrap_or_default())
}

/// What the administrator confirms: pack (by its name in `lang`), size, licence, drive – shown
/// and bound to the grant.
pub fn subject(found: &Found, lang: &str) -> ActionSubject {
    let m = &found.manifest;
    let pack = packs::pack_of(m, ultar_modelpack::Fit::Addition, false);
    let (whence, name) = origin(found);
    ActionSubject::new(
        CONFIRM_INSTALL,
        &[
            ("name", pack.name_in(lang)),
            ("size", &size_text(pack.size)),
            ("licence", &pack.licence),
            (whence, &name),
        ],
    )
}

/// What the administrator confirms before a removal: the pack and its size on the device.
pub fn removal_subject(name: &str, bytes: u64) -> ActionSubject {
    ActionSubject::new(
        CONFIRM_REMOVE,
        &[("name", name), ("size", &size_text(bytes))],
    )
}

impl ModelD {
    /// The service over `paths`.
    pub fn new(paths: Paths) -> Self {
        Self {
            paths,
            found: Vec::new(),
            state: ModelState::default(),
            published: None,
            progress: Shared::default(),
            ticks: 0,
            online: Vec::new(),
            ask_at: Some(0),
            following: false,
        }
    }

    fn store(&self) -> Store {
        Store::new(&self.paths.models)
    }

    fn progress(&self) -> Progress {
        self.progress.lock().map(|p| *p).unwrap_or_default()
    }

    fn set_progress(&self, phase: Phase, failure: Failure) {
        if let Ok(mut p) = self.progress.lock() {
            p.phase = phase;
            p.failure = failure;
        }
    }

    /// Looks at the drives and the device (the files of a few manifests and two numbers).
    fn look(&mut self) {
        let device = crate::device::now(&self.paths.models);
        let Look {
            found,
            packs,
            refused,
        } = packs::look(
            &self.paths.media,
            &self.paths.trusted,
            &self.store(),
            &device,
            &self.online,
        );
        self.found = found;
        self.state.packs = packs;
        self.state.refused = refused;
        self.state.ram_mb = device.ram_mb;
        self.state.vulkan = device.gpu == ultar_modelpack::Gpu::Vulkan;
        self.state.free = device.free;
    }

    fn publish(&mut self, bus: &Bus<'_, Self>) {
        let p = self.progress();
        self.state.phase = p.phase;
        self.state.done = p.done;
        self.state.total = p.total;
        self.state.failure = p.failure;
        if self.state.phase == Phase::Idle {
            self.state.job.clear();
        }
        if self.published.as_ref() != Some(&self.state) {
            bus.retain(&self.state);
            self.published = Some(self.state.clone());
        }
    }

    fn busy(&self) -> bool {
        let p = self.progress();
        p.running() || p.phase == Phase::Confirming
    }

    /// Checks the request; on success the question goes to the system dialog.
    fn install(&mut self, ask: &Install, bus: &Bus<'_, Self>) -> Started {
        let refused = |refusal| Started { ok: false, refusal };
        if self.busy() {
            return refused(Refusal::Busy);
        }
        self.look();
        let Some(at) = self.found.iter().position(|f| f.manifest.id == ask.id) else {
            return refused(Refusal::Unknown);
        };
        let found = self.found[at].clone();
        let shown = self.state.packs.iter().find(|p| p.id == ask.id);
        if !shown.is_some_and(|p| installable(p.fit) && !p.installed) {
            return refused(Refusal::DoesNotFit);
        }
        self.set_progress(Phase::Confirming, Failure::None);
        self.state.job = found.manifest.id.clone();
        let subject = subject(&found, &ask.lang);
        let question = Authenticate {
            app_id: APP_ID.to_owned(),
            app_name: found.manifest.name_in(&ask.lang).to_owned(),
            action: subject.text(),
            subject: Some(subject),
        };
        let asked = bus.later(move |client| {
            let yes = client
                .call(&question, CONFIRM_TIME)
                .is_ok_and(|r| r.result == AuthResult::Authorized);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.confirmed(yes, found, bus)
            })
        });
        if !asked {
            self.set_progress(Phase::Idle, Failure::None);
            return refused(Refusal::Busy);
        }
        self.publish(bus);
        Started {
            ok: true,
            refusal: Refusal::None,
        }
    }

    /// Checks the request; on success the question goes to the system dialog, and only a yes
    /// removes the pack's files.
    fn remove(&mut self, ask: &Remove, bus: &Bus<'_, Self>) -> Started {
        let refused = |refusal| Started { ok: false, refusal };
        if self.busy() {
            return refused(Refusal::Busy);
        }
        self.look();
        let Some(pack) = self
            .state
            .packs
            .iter()
            .find(|p| p.id == ask.id && p.installed)
            .cloned()
        else {
            return refused(Refusal::Unknown);
        };
        let name = pack.name_in(&ask.lang).to_owned();
        let subject = removal_subject(&name, self.store().installed_bytes(&pack.id));
        self.set_progress(Phase::Confirming, Failure::None);
        self.state.job = pack.id.clone();
        let question = Authenticate {
            app_id: APP_ID.to_owned(),
            app_name: name,
            action: subject.text(),
            subject: Some(subject),
        };
        let (store, id) = (self.store(), pack.id);
        let asked = bus.later(move |client| {
            let yes = client
                .call(&question, CONFIRM_TIME)
                .is_ok_and(|r| r.result == AuthResult::Authorized);
            // a few unlinks: done here, before the service hears of it
            let removed = yes.then(|| store.remove(&id).is_ok_and(|gone| gone));
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                match removed {
                    None => service.set_progress(Phase::Failed, Failure::Declined),
                    Some(true) => service.set_progress(Phase::Idle, Failure::None),
                    Some(false) => service.set_progress(Phase::Failed, Failure::Io),
                }
                service.look();
                service.publish(bus);
            })
        });
        if !asked {
            self.set_progress(Phase::Idle, Failure::None);
            return refused(Refusal::Busy);
        }
        self.publish(bus);
        Started {
            ok: true,
            refusal: Refusal::None,
        }
    }

    /// Asks the server for its packs when it is time, in the background.
    fn ask_server(&mut self, bus: &Bus<'_, Self>) {
        let due = self.ask_at.is_some_and(|at| self.ticks >= at);
        let Some(server) = self.paths.server.as_deref().and_then(Server::new) else {
            return;
        };
        if !due || self.busy() {
            return;
        }
        let trusted = self.paths.trusted.clone();
        let asked = bus.later(move |_| {
            let packs = server.packs(&trusted);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                let wait = if packs.is_ok() { ASK_EVERY } else { ASK_AGAIN };
                service.ask_at = Some(service.ticks.saturating_add(wait));
                // without an answer the last list stays: its packs are signed all the same
                if let Ok((found, _)) = packs {
                    service.online = found;
                }
                if !service.busy() {
                    service.look();
                    service.follow_choice();
                }
                service.publish(bus);
            })
        });
        if asked {
            self.ask_at = None;
        }
    }

    /// The installer's choice, once: the pack from the installation stick is installed when the
    /// stick is there ([`crate::choice`]). It counts as taken when that has ended, so a device that
    /// was switched off in the middle goes on at its next start.
    fn follow_choice(&mut self) {
        let Some(path) = self.paths.selection.clone() else {
            return;
        };
        let models = &self.paths.models;
        let waits = self.paths.server.is_some() && crate::choice::waits_for_server(models);
        if self.busy() || (crate::choice::taken(models) && !waits) {
            return;
        }
        // (what failed is said in the state; it is not tried again every few seconds)
        if std::mem::take(&mut self.following) && self.progress().phase == Phase::Failed {
            crate::choice::mark(models, crate::choice::FAILED);
            return;
        }
        let Some(choice) = ultar_modelpack::selection::read(&path, self.paths.selection_owner)
        else {
            return;
        };
        let offered = |f: &Found| f.server.is_some() && f.manifest.id == choice.pack;
        let net = choice.source == ultar_modelpack::selection::Source::Net;
        if net && self.paths.server.is_some() && !self.found.iter().any(offered) {
            return; // not asked yet, no network, or not there yet
        }
        let how = match crate::choice::next(&choice, &self.found, &self.state.packs) {
            crate::choice::Step::Wait => return,
            crate::choice::Step::Done(how) => how,
            crate::choice::Step::Install(found) => {
                self.state.job = found.manifest.id.clone();
                // (busy from here on, not only once the job's thread runs)
                self.set_progress(Phase::Copying, Failure::None);
                if job::start(*found, self.store(), self.progress.clone()).is_ok() {
                    self.following = true;
                    return;
                }
                self.set_progress(Phase::Failed, Failure::Io);
                crate::choice::FAILED
            }
        };
        crate::choice::mark(&self.paths.models, how);
    }

    fn confirmed(&mut self, yes: bool, found: Found, bus: &Bus<'_, Self>) {
        if !yes {
            self.set_progress(Phase::Failed, Failure::Declined);
        } else if job::start(found, self.store(), self.progress.clone()).is_err() {
            self.set_progress(Phase::Failed, Failure::Io);
        }
        self.publish(bus);
    }
}

impl Service for ModelD {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(TICK)
    }

    fn start(&mut self, bus: &Bus<'_, Self>) {
        self.look();
        self.follow_choice();
        self.ask_server(bus);
        self.publish(bus);
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let reply = match request.method() {
            m if m == Install::METHOD => match request.decode::<Install>() {
                Ok(ask) => self.install(&ask, bus),
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                    return;
                }
            },
            m if m == Remove::METHOD => match request.decode::<Remove>() {
                Ok(ask) => self.remove(&ask, bus),
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                    return;
                }
            },
            m if m == Scan::METHOD => {
                if !self.busy() {
                    self.look();
                }
                // the person looks: the server is asked now, not in an hour
                self.ask_at = self.ask_at.map(|_| 0);
                self.ask_server(bus);
                self.publish(bus);
                Started {
                    ok: true,
                    refusal: Refusal::None,
                }
            }
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
                return;
            }
        };
        let _ = request.reply(&reply);
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        self.ticks = self.ticks.wrapping_add(1);
        let was_done = self.state.phase == Phase::Done;
        let p = self.progress();
        // a finished job changes what is installed; otherwise the drives every few ticks
        if (p.phase == Phase::Done && !was_done)
            || (!self.busy() && self.ticks.is_multiple_of(LOOK_EVERY))
        {
            self.look();
            self.follow_choice();
        }
        self.ask_server(bus);
        self.publish(bus);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_shown_in_gigabytes_with_one_decimal() {
        assert_eq!(size_text(36_239_741_332), "36.2 GB");
        assert_eq!(size_text(0), "0.0 GB");
        assert_eq!(size_text(1_100_000_000), "1.1 GB");
    }

    #[test]
    fn a_new_service_publishes_an_idle_state() {
        let d = ModelD::new(Paths {
            selection: None,
            selection_owner: 0,
            server: None,
            media: "/nowhere".into(),
            trusted: "/nowhere".into(),
            models: "/nowhere".into(),
        });
        assert_eq!(d.progress(), Progress::default());
        assert!(!d.busy());
    }
}
