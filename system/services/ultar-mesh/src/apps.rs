//! What the paired devices know about the apps installed here: "continue there" offers a device
//! the same app only when that app is in its list.
//!
//! The list was read once, at the start of the service – which starts with the bus, before the
//! launcher and before the image's own apps are registered with it. On a device the list was
//! therefore empty: a document always arrived as a plain file, and a page of the browser had
//! nowhere to go (found by `tests/real_launcher`, 2026-12-24). Now it is read again while the mesh
//! is on, and the linked devices hear of a change at once.

use crate::node::{Effect, Node};
use crate::service::MeshService;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::List;
use ultar_svckit::Bus;

/// How often the launcher is asked while the mesh is on.
const EVERY: Duration = Duration::from_secs(60);
/// How soon again while it does not answer or has no app yet (the start of the system).
const SOON: Duration = Duration::from_secs(3);
const CALL_TIME: Duration = Duration::from_secs(10);

/// What this service gets from the launcher.
#[derive(Default)]
pub(crate) struct FromLauncher {
    /// The person's files go through it ([`MeshService::with_launcher_files`]).
    pub(crate) files: bool,
    /// When it is asked for its apps next (`None`: with the next tick).
    apps_at: Option<Instant>,
    /// When it hears next which pairings ended (`None`: as soon as one does; [`crate::parting`]).
    pub(crate) partings_at: Option<Instant>,
}

impl FromLauncher {
    /// The apps are asked for with the next tick.
    pub(crate) fn apps_soon(&mut self) {
        self.apps_at = None;
    }
}

impl Node {
    /// Sets the ids of the installed apps; when they changed, the linked devices are told.
    pub fn set_apps(&mut self, mut apps: Vec<String>) -> Vec<Effect> {
        apps.sort_unstable();
        apps.dedup();
        if self.config.apps == apps {
            return Vec::new();
        }
        self.config.apps = apps;
        self.greet_all()
    }
}

impl MeshService {
    /// Sends and receives files through the launcher (`--files launcher`): the launcher
    /// opens the one file in the person's areas and hands the open descriptor over the
    /// bus; this service needs no folder of the person ([`crate::file_gate`]).
    #[must_use]
    pub fn with_launcher_files(mut self) -> Self {
        self.launcher.files = true;
        self
    }

    /// Asks the launcher for its apps when it is time; the answer comes back to the loop.
    pub(crate) fn look_for_apps(&mut self, now: Instant, bus: &Bus<'_, Self>) {
        let due = self.launcher.apps_at.is_none_or(|at| now >= at);
        if !due || !self.runtime.node.enabled() {
            return;
        }
        self.launcher.apps_at = Some(now + EVERY);
        let _ = bus.later(move |client| {
            let list = client.call(&List {}, CALL_TIME).ok();
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                let apps = list.map_or_else(Vec::new, |list| list.apps);
                if apps.is_empty() {
                    // not there yet; what was known stays
                    service.launcher.apps_at = Some(Instant::now() + SOON);
                    return;
                }
                let apps = apps.into_iter().map(|a| a.app).collect();
                let effects = service.runtime.node.set_apps(apps);
                service.act(effects, bus);
            })
        });
    }
}
