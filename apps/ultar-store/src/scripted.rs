//! A scripted backend for tests and screen shots: answers from data, every
//! command recorded. No file, no socket, no network — the tests never touch
//! the system, and no success is ever reported that the script did not say.

use crate::action::{Command, StoreEvent};
use crate::backend::{event_catalog, io_error, Backend};
use crate::component::RuntimeArea;
use crate::error::{BackendError, SourceError, StoreError};
use crate::source::{FoundSource, LoadedCatalog};
use crate::state::{FreeEntry, InstalledApp};
use std::sync::Mutex;

/// The scripted answers behind one mutex (the shell may call from its worker).
#[derive(Default)]
struct Scripted {
    catalog: Option<Result<LoadedCatalog, SourceError>>,
    installed: Vec<InstalledApp>,
    sources: Vec<FoundSource>,
    install_results: std::collections::BTreeMap<String, Result<(), StoreError>>,
    free_items: Vec<FreeEntry>,
    required: Option<u64>,
    available: Option<u64>,
    freed: u64,
    install_done_after_free: bool,
    seen: Vec<Command>,
    launch_error: Option<BackendError>,
    log_error: bool,
    /// What the service `foreign` says about the Linux area (`None`: no answer scripted, so
    /// no `Runtime` event is sent).
    runtime: Option<Option<RuntimeArea>>,
    /// The area after a component was installed successfully.
    runtime_after: Option<RuntimeArea>,
    /// What `launcher.history` says per app; going back changes it as the launcher would.
    histories: std::collections::BTreeMap<String, crate::versions::AppHistory>,
}

/// A scripted backend for tests and screen shots.
pub struct ScriptedBackend {
    state: Mutex<Scripted>,
}

impl ScriptedBackend {
    /// Answers `ReloadCatalog` with this catalogue (or failure).
    pub fn with_catalog(catalog: Result<LoadedCatalog, SourceError>) -> ScriptedBackend {
        ScriptedBackend {
            state: Mutex::new(Scripted {
                catalog: Some(catalog),
                ..Scripted::default()
            }),
        }
    }

    /// A backend with nothing loaded (every load answers `Unreadable`).
    pub fn empty() -> ScriptedBackend {
        ScriptedBackend {
            state: Mutex::new(Scripted::default()),
        }
    }

    fn edit<R>(&self, f: impl FnOnce(&mut Scripted) -> R) -> R {
        match self.state.lock() {
            Ok(mut g) => f(&mut g),
            Err(poison) => {
                let mut inner = poison.into_inner();
                f(&mut inner)
            }
        }
    }

    /// The install of `app` answers `result`.
    pub fn installs(&self, app: &str, result: Result<(), StoreError>) {
        self.edit(|s| {
            s.install_results.insert(app.to_string(), result);
        });
    }

    /// The installed list.
    pub fn set_installed(&self, list: Vec<InstalledApp>) {
        self.edit(|s| s.installed = list);
    }

    /// The free-space list with required/available.
    pub fn set_free(&self, items: Vec<FreeEntry>, required: Option<u64>, available: Option<u64>) {
        self.edit(|s| {
            s.free_items = items;
            s.required = required;
            s.available = available;
        });
    }

    /// `Free` reports this many bytes freed; `install_done` continues the install.
    pub fn set_freed(&self, bytes: u64, install_done: bool) {
        self.edit(|s| {
            s.freed = bytes;
            s.install_done_after_free = install_done;
        });
    }

    /// The service `foreign` answers with this area (`None`: it is not reachable).
    pub fn set_runtime(&self, area: Option<RuntimeArea>) {
        self.edit(|s| s.runtime = Some(area));
    }

    /// A successful installation of a runtime component leaves this area.
    pub fn set_runtime_after_install(&self, area: RuntimeArea) {
        self.edit(|s| s.runtime_after = Some(area));
    }

    /// `launcher.history` of `history.app` answers this.
    pub fn set_history(&self, history: crate::versions::AppHistory) {
        self.edit(|s| {
            s.histories.insert(history.app.clone(), history);
        });
    }

    /// Fail every `Launch` with this error.
    pub fn set_launch_error(&self, error: BackendError) {
        self.edit(|s| s.launch_error = Some(error));
    }

    /// The found offline sources.
    pub fn set_sources(&self, sources: Vec<FoundSource>) {
        self.edit(|s| s.sources = sources);
    }

    /// Make `SaveLog` fail.
    pub fn set_log_error(&self) {
        self.edit(|s| s.log_error = true);
    }

    /// Every command seen, in order.
    pub fn seen(&self) -> Vec<Command> {
        self.edit(|s| s.seen.clone())
    }

    /// The last command seen.
    pub fn last_command(&self) -> Option<Command> {
        self.edit(|s| s.seen.last().cloned())
    }
}

impl ScriptedBackend {
    /// The scripted end of a component's installation; a success leaves the scripted area.
    fn component_installed(
        &self,
        app: String,
        result: Result<(), StoreError>,
        send: &mut dyn FnMut(StoreEvent),
    ) {
        if result.is_ok() {
            self.edit(|s| {
                if let Some(area) = s.runtime_after.take() {
                    s.runtime = Some(Some(area));
                }
            });
        }
        send(StoreEvent::OperationDone { app, result });
    }
}

impl ScriptedBackend {
    /// `launcher.history` and `launcher.rollback` as the launcher answers them: going back
    /// installs the kept version, notes it in the history and keeps nothing any more; a
    /// result scripted with [`ScriptedBackend::installs`] for the app wins (a refusal).
    /// `true` when `cmd` was one of them (it is recorded as seen).
    fn versions(&self, cmd: &Command, send: &mut dyn FnMut(StoreEvent)) -> bool {
        if !matches!(cmd, Command::History(_) | Command::Rollback(_)) {
            return false;
        }
        self.edit(|s| s.seen.push(cmd.clone()));
        self.version_answer(cmd, send);
        true
    }

    fn version_answer(&self, cmd: &Command, send: &mut dyn FnMut(StoreEvent)) {
        use crate::versions::{AppHistory, HistoryLine, VersionEvent};
        match cmd {
            Command::History(app) => {
                let history = self.edit(|s| s.histories.get(app).cloned());
                let history = history.unwrap_or_else(|| AppHistory {
                    app: app.clone(),
                    ..AppHistory::default()
                });
                send(StoreEvent::History(history));
            }
            Command::Rollback(app) => {
                let result = self.edit(|s| {
                    if let Some(r) = s.install_results.get(app) {
                        return r.clone();
                    }
                    let h = s.histories.get_mut(app);
                    let Some((h, version)) = h.and_then(|h| h.rollback.take().map(|v| (h, v)))
                    else {
                        return Err(StoreError::Backend(BackendError::Invalid));
                    };
                    let at = h.lines.last().map_or(0, |l| l.at + 1);
                    h.lines.push(HistoryLine {
                        at,
                        event: VersionEvent::RolledBack,
                        version: version.clone(),
                    });
                    if let Some(a) = s.installed.iter_mut().find(|a| a.id == *app) {
                        a.version = version;
                    }
                    Ok(())
                });
                send(StoreEvent::OperationDone {
                    app: app.clone(),
                    result,
                });
            }
            _ => {}
        }
    }
}

impl Backend for ScriptedBackend {
    fn run(&self, cmd: Command, send: &mut dyn FnMut(StoreEvent)) {
        if self.versions(&cmd, send) {
            return;
        }
        let snap = self.edit(|s| {
            s.seen.push(cmd.clone());
            Snapshot::of(s, &cmd)
        });
        match cmd {
            Command::ReloadCatalog | Command::UseSource(_) => match snap.catalog {
                Some(loaded) => send(event_catalog(loaded)),
                None => send(event_catalog(Err(SourceError::Unreadable))),
            },
            Command::ReloadInstalled => {
                if let Some(area) = snap.runtime {
                    send(StoreEvent::Runtime(area));
                }
                send(StoreEvent::Held(self.edit(|s| {
                    let left = |(app, h): (&String, &crate::versions::AppHistory)| {
                        Some((app.clone(), h.held()?.to_owned()))
                    };
                    s.histories.iter().filter_map(left).collect()
                })));
                send(StoreEvent::Installed(snap.installed));
            }
            Command::InstallComponent { app, .. } => {
                self.component_installed(app, snap.install.unwrap_or(Ok(())), send)
            }
            Command::DiscoverSources => send(StoreEvent::Sources(snap.sources)),
            Command::Launch(app) => {
                let result = match snap.launch_error {
                    Some(e) => Err(StoreError::Backend(e)),
                    None => Ok(()),
                };
                send(StoreEvent::OperationDone { app, result });
            }
            Command::Install { app, .. } => {
                let result = snap.install.unwrap_or(Ok(()));
                send(StoreEvent::OperationDone { app, result });
            }
            Command::Uninstall { app, .. } => send(StoreEvent::Removed(app)),
            Command::Free { resume, .. } => send(StoreEvent::Freed {
                freed: snap.freed,
                resumed: if snap.install_done_after_free {
                    resume
                } else {
                    None
                },
            }),
            Command::FreeItems { .. } => send(StoreEvent::FreeItems(
                snap.free_items,
                snap.required,
                snap.available,
            )),
            Command::SaveLog { .. } => log_saved(snap.log_error, send),
            // the question, cancel, a missing package, the storage page: nothing to answer
            _ => {}
        }
    }
}

/// `store.log` as scripted: saved, or the failure.
fn log_saved(fail: bool, send: &mut dyn FnMut(StoreEvent)) {
    if fail {
        io_error(send);
    } else {
        send(StoreEvent::LogSaved {
            path: "/data/ultar/apps/store/log/store-error-report.txt".into(),
        });
    }
}

/// The scripted answers needed for one command (cloned out of the lock).
struct Snapshot {
    catalog: Option<Result<LoadedCatalog, SourceError>>,
    installed: Vec<InstalledApp>,
    sources: Vec<FoundSource>,
    install: Option<Result<(), StoreError>>,
    free_items: Vec<FreeEntry>,
    required: Option<u64>,
    available: Option<u64>,
    freed: u64,
    install_done_after_free: bool,
    launch_error: Option<BackendError>,
    log_error: bool,
    runtime: Option<Option<RuntimeArea>>,
}

impl Snapshot {
    fn of(s: &Scripted, cmd: &Command) -> Snapshot {
        Snapshot {
            catalog: s.catalog.clone(),
            installed: s.installed.clone(),
            sources: s.sources.clone(),
            install: match cmd {
                Command::Install { app, .. } | Command::InstallComponent { app, .. } => {
                    s.install_results.get(app).cloned()
                }
                _ => None,
            },
            free_items: s.free_items.clone(),
            required: s.required,
            available: s.available,
            freed: s.freed,
            install_done_after_free: s.install_done_after_free,
            launch_error: s.launch_error.clone(),
            log_error: s.log_error,
            runtime: s.runtime.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Catalog, CatalogApp, Loc, Source};

    fn loc(s: &str) -> Loc {
        Loc {
            ar: s.into(),
            en: s.into(),
            de: None,
        }
    }

    fn sample_catalog() -> Catalog {
        Catalog {
            format_version: crate::catalog::FORMAT_VERSION,
            generated: Some("2026-11-24".into()),
            news: None,
            components: Vec::new(),
            apps: vec![CatalogApp {
                id: "km-office".into(),
                name: loc("الأدوات المكتبية"),
                summary: loc("مستندات وجداول"),
                description: loc("وصف"),
                publisher: "KM Code Craft".into(),
                category: "office".into(),
                icon: "office".into(),
                source: Source::Ultar,
                version: Some("1.4.0".into()),
                size_download: None,
                size_installed: None,
                file_types: vec![".docx".into(), ".xlsx".into()],
                permissions: Vec::new(),
                requires: Vec::new(),
                pin: crate::catalog::PackagePin {
                    package: Some("km-office.uap".into()),
                    sha256: None,
                },
            }],
        }
    }

    fn loaded() -> LoadedCatalog {
        LoadedCatalog {
            catalog: sample_catalog(),
            verified: true,
            signer: Some("k".into()),
            dir: Some("/stick".into()),
        }
    }

    #[test]
    fn scripted_backend_answers_and_records() {
        let be = ScriptedBackend::with_catalog(Ok(loaded()));
        let mut events = Vec::new();
        be.run(Command::ReloadCatalog, &mut |e| events.push(e));
        assert_eq!(events.len(), 1);
        match &events[0] {
            StoreEvent::CatalogLoaded(Ok(l)) => {
                assert_eq!(l.catalog.apps.len(), 1);
                assert_eq!(l.dir.as_deref(), Some("/stick"));
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(be.seen(), vec![Command::ReloadCatalog]);
    }

    #[test]
    fn scripted_backend_reports_failures_honestly() {
        let be = ScriptedBackend::empty();
        be.installs(
            "media",
            Err(StoreError::Backend(BackendError::PackageRefused)),
        );
        be.set_launch_error(BackendError::StartFailed);
        be.set_log_error();
        let mut events = Vec::new();
        be.run(
            Command::Install {
                app: "media".into(),
                path: "/x/media.uap".into(),
                catalog_permissions: None,
                needs: None,
            },
            &mut |e| events.push(e),
        );
        be.run(Command::Launch("media".into()), &mut |e| events.push(e));
        be.run(Command::SaveLog { report: "r".into() }, &mut |e| {
            events.push(e)
        });
        assert!(matches!(
            events[0],
            StoreEvent::OperationDone {
                result: Err(StoreError::Backend(BackendError::PackageRefused)),
                ..
            }
        ));
        assert!(matches!(
            events[1],
            StoreEvent::OperationDone {
                result: Err(StoreError::Backend(BackendError::StartFailed)),
                ..
            }
        ));
        assert!(matches!(
            events[2],
            StoreEvent::OperationDone {
                result: Err(StoreError::Backend(BackendError::Io)),
                ..
            }
        ));
    }

    #[test]
    fn catalog_only_backend_without_source_answers_offline() {
        let be = ScriptedBackend::empty();
        let mut events = Vec::new();
        be.run(Command::ReloadCatalog, &mut |e| events.push(e));
        assert!(matches!(
            events[0],
            StoreEvent::CatalogLoaded(Err(StoreError::Source(SourceError::Unreadable)))
        ));
    }
}
