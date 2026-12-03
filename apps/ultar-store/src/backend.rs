//! The only place the Store talks to the rest of the system (APP-RULES §2
//! `service.rs`): catalogue sources on disk and the `launcher.*` calls over
//! the bus. Everything is behind traits so tests never touch files or
//! sockets; this crate contains no network code at all (offline first).

use crate::action::{Command, StoreEvent};
use crate::error::{BackendError, SourceError, StoreError};
use crate::source::LoadedCatalog;
#[cfg(feature = "bus")]
use crate::source::{
    find_sources, trusted_dir_from_env, CatalogSource, FileCatalogSource, PackageWatch,
};
#[cfg(feature = "bus")]
use crate::state::InstalledApp;
#[cfg(feature = "bus")]
use std::path::PathBuf;
#[cfg(feature = "bus")]
use std::sync::{Arc, Mutex};

/// The test double that answers from a script (no files, no sockets).
pub use crate::scripted::ScriptedBackend;

/// Runs the commands a [`crate::Store`] produces. The answer comes back as a
/// [`StoreEvent`] through the sender, so nothing here may block the UI thread
/// (the binary runs commands on its worker).
pub trait Backend: Send + Sync {
    /// Execute one command. A command whose work could not be done reports
    /// that honestly as an error event; a success is never claimed for work
    /// that did not happen.
    fn run(&self, cmd: Command, send: &mut dyn FnMut(StoreEvent));
}

#[cfg(feature = "bus")]
use ultar_bus::messages::launcher;
#[cfg(feature = "bus")]
use ultar_bus::{BusError, ErrorCode};

/// The real backend: catalogues from disk (built-in, USB stick, folder) and
/// package operations through the `launcher` service on the bus
/// (`system/core/ultar-bus/src/messages/launcher.rs`).
#[cfg(feature = "bus")]
pub struct SystemBackend {
    default_source: Arc<dyn CatalogSource>,
    location: Mutex<CatalogLocation>,
    bus: Option<ultar_bus::Client>,
    media_dir: PathBuf,
    log_dir: Option<PathBuf>,
    trusted_dir: PathBuf,
    /// The person's Downloads area: where the files of a runtime component go (the service
    /// `foreign` looks for them there).
    downloads: PathBuf,
    /// Set by the window when the person cancels a running download (package or component).
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

/// The person's Downloads area as the Store's cell sees it (`ULTAR_AREAS`, default
/// `/areas`; manifest permission `downloads:rw`).
#[cfg(feature = "bus")]
fn downloads_dir() -> PathBuf {
    let areas = std::env::var("ULTAR_AREAS").unwrap_or_else(|_| "/areas".to_string());
    PathBuf::from(areas).join("downloads")
}

#[cfg(feature = "bus")]
#[derive(Clone)]
enum CatalogLocation {
    BuiltIn,
    Dir(PathBuf),
}

/// App id of Settings (its manifest, `apps/ultar-settings/ultar-app.toml`).
pub const SETTINGS_APP: &str = "settings";
/// The storage page of Settings (where space is freed).
pub const STORAGE_URI: &str = "settings://storage";

#[cfg(feature = "bus")]
const CALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

#[cfg(feature = "bus")]
impl SystemBackend {
    /// A backend reading the built-in `source`; operations go over the bus
    /// socket when one is given. `None` socket: browsing works, operations
    /// honestly answer [`BackendError::NoLauncher`].
    pub fn new(
        source: Arc<dyn CatalogSource>,
        socket: Option<PathBuf>,
    ) -> Result<SystemBackend, BusError> {
        let bus = match &socket {
            Some(path) => Some(ultar_bus::Client::connect(
                path.as_path(),
                ultar_bus::ClientOptions::named("app.store"),
            )?),
            None => None,
        };
        Ok(SystemBackend {
            default_source: source,
            location: Mutex::new(CatalogLocation::BuiltIn),
            bus,
            media_dir: PathBuf::from("/media"),
            log_dir: crate::data_dir(),
            trusted_dir: trusted_dir_from_env(),
            downloads: downloads_dir(),
            cancel: Arc::default(),
        })
    }

    /// A backend without any bus connection: catalogue browsing only.
    pub fn offline(source: Arc<dyn CatalogSource>) -> SystemBackend {
        SystemBackend {
            default_source: source,
            location: Mutex::new(CatalogLocation::BuiltIn),
            bus: None,
            media_dir: PathBuf::from("/media"),
            log_dir: crate::data_dir(),
            trusted_dir: trusted_dir_from_env(),
            downloads: downloads_dir(),
            cancel: Arc::default(),
        }
    }

    /// A backend over a bus connection the caller made (tests: a broker that tells its
    /// peers apart by a token).
    pub fn with_client(source: Arc<dyn CatalogSource>, client: ultar_bus::Client) -> Self {
        let mut backend = Self::offline(source);
        backend.bus = Some(client);
        backend
    }

    /// Where the files of a runtime component are put (tests).
    pub fn with_downloads_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.downloads = dir.into();
        self
    }

    /// The flag that stops a running download (an app package or a runtime component): the
    /// window sets it when the person cancels and clears it before the next installation.
    pub fn cancel_flag(&self) -> Arc<std::sync::atomic::AtomicBool> {
        Arc::clone(&self.cancel)
    }

    /// Uses this stop flag (tests: a source double "cancels" through it).
    pub fn with_cancel_flag(mut self, cancel: Arc<std::sync::atomic::AtomicBool>) -> Self {
        self.cancel = cancel;
        self
    }

    /// Where removable media is looked for (`ULTAR_MEDIA_DIR`).
    pub fn with_media_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.media_dir = dir.into();
        self
    }

    /// Where `store.log` writes (the app's named data area).
    pub fn with_log_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.log_dir = Some(dir.into());
        self
    }

    fn source_now(&self) -> Arc<dyn CatalogSource> {
        let location = match self.location.lock() {
            Ok(loc) => loc.clone(),
            Err(poison) => poison.into_inner().clone(),
        };
        match location {
            CatalogLocation::Dir(dir) => {
                Arc::new(FileCatalogSource::new(dir, self.trusted_dir.clone()))
            }
            CatalogLocation::BuiltIn => Arc::clone(&self.default_source),
        }
    }

    fn call<C>(&self, msg: &C) -> Result<C::Reply, BackendError>
    where
        C: ultar_bus::Call,
    {
        let bus = self.bus.as_ref().ok_or(BackendError::NoLauncher)?;
        bus.call(msg, CALL_TIMEOUT).map_err(bus_error)
    }
}

#[cfg(feature = "bus")]
impl SystemBackend {
    fn run_catalog(&self, cmd: Command, send: &mut dyn FnMut(StoreEvent)) {
        match cmd {
            Command::ReloadCatalog => send(event_catalog(self.source_now().load())),
            Command::UseSource(dir) => {
                if let Ok(mut loc) = self.location.lock() {
                    *loc = CatalogLocation::Dir(PathBuf::from(&dir));
                }
                send(event_catalog(self.source_now().load()));
            }
            Command::ReloadInstalled => self.reload_installed(send),
            _ => {}
        }
    }

    /// The Linux area from the service `foreign` (which runtime components are installed)
    /// and the apps from the launcher.
    fn reload_installed(&self, send: &mut dyn FnMut(StoreEvent)) {
        send(StoreEvent::Runtime(
            self.bus
                .as_ref()
                .and_then(crate::component::port::runtime_area),
        ));
        match self.call(&launcher::List {}) {
            Ok(reply) => send(StoreEvent::Installed(
                reply
                    .apps
                    .into_iter()
                    .map(|a| InstalledApp {
                        id: a.app,
                        version: a.version,
                        // Measured by the launcher (program and own data), or
                        // nothing: the rows then show the catalogue's figure or
                        // the dash, never a guess. It reports no last use.
                        size: a.size_bytes,
                        last_used_ms: None,
                    })
                    .collect(),
            )),
            Err(_) => {
                // Without the launcher nothing can be claimed as installed.
                send(StoreEvent::Installed(Vec::new()));
            }
        }
    }

    /// A runtime component: its files go into the Downloads area, checked, and the service
    /// `foreign` takes them from there (it asks the administrator itself). Nothing is
    /// fetched when the service is not there to take it.
    fn run_component(
        &self,
        app: String,
        files: crate::component::ComponentFiles,
        send: &mut dyn FnMut(StoreEvent),
    ) {
        use crate::component::{install, port, ComponentError};
        let Some(bus) = self
            .bus
            .as_ref()
            .filter(|bus| port::runtime_area(bus).is_some())
        else {
            let e = BackendError::Component(ComponentError::NoService);
            return send(StoreEvent::OperationDone {
                app,
                result: Err(StoreError::Backend(e)),
            });
        };
        let source = self.source_now();
        let run = install::Run {
            source: &crate::source::SourceFiles(source.as_ref()),
            foreign: &port::BusForeign::new(bus),
            downloads: &self.downloads,
            trusted: &self.trusted_dir,
            cancel: &self.cancel,
        };
        install::install_component(&run, &app, &files, send);
    }

    /// Installs one package. The online source downloads it first and checks it against the
    /// digest its signed catalogue pins; the loaded share is reported while it comes. The
    /// launcher then verifies the package signature (ultar-pkg): a refused package answers
    /// ERROR_PACKAGE_REFUSED and nothing is written; a device without room for it answers
    /// ERROR_NO_SPACE. The percent of the download is taken back before the launcher's part,
    /// which reports its own (`launcher.progress`: check and unpacking). After a cancel
    /// nothing is installed and nothing is reported (the model already took the operation
    /// away).
    fn run_install(&self, app: String, path: String, send: &mut dyn FnMut(StoreEvent)) {
        use std::sync::atomic::Ordering;
        let mut loaded = false;
        let (fetched, disk_full) = {
            let mut progress = |share: f32| {
                loaded = true;
                send(StoreEvent::Progress {
                    app: app.clone(),
                    percent: Some(share),
                });
            };
            let mut watch = PackageWatch {
                cancel: Some(&self.cancel),
                progress: Some(&mut progress),
                disk_full: false,
            };
            let fetched = self
                .source_now()
                .ensure_package(std::path::Path::new(&path), &mut watch);
            (fetched, watch.disk_full)
        };
        if self.cancel.load(Ordering::Relaxed) {
            return;
        }
        let result = match fetched {
            Ok(()) => {
                if loaded {
                    send(StoreEvent::Progress {
                        app: app.clone(),
                        percent: None,
                    });
                }
                self.install_package(&app, &path, send)
                    .map_err(StoreError::Backend)
            }
            Err(_) if disk_full => Err(StoreError::Backend(BackendError::DiskFull)),
            Err(e) => Err(StoreError::Source(e)),
        };
        send(StoreEvent::OperationDone { app, result });
    }

    /// The launcher's part of an installation, with its share of the work as the percent.
    fn install_package(
        &self,
        app: &str,
        package: &str,
        send: &mut dyn FnMut(StoreEvent),
    ) -> Result<(), BackendError> {
        let bus = self.bus.as_ref().ok_or(BackendError::NoLauncher)?;
        let mut step = |share: f32| {
            send(StoreEvent::Progress {
                app: app.to_owned(),
                percent: Some(share),
            });
        };
        crate::space::install_followed(bus, package, CALL_TIMEOUT, &mut step).map_err(bus_error)
    }

    /// Opens Settings on its storage page (`settings://storage`, a scheme Settings
    /// declares) through the launcher; a failure is reported, not swallowed.
    fn open_storage(&self, send: &mut dyn FnMut(StoreEvent)) {
        let start = launcher::Start {
            app: SETTINGS_APP.to_string(),
            role: launcher::Role::Ui,
            activation_token: None,
            uri: Some(STORAGE_URI.to_string()),
            new_window: false,
        };
        if let Err(e) = self.call(&start) {
            send(StoreEvent::OperationDone {
                app: String::new(),
                result: Err(StoreError::Backend(e)),
            });
        }
    }

    fn run_launcher(&self, cmd: Command, send: &mut dyn FnMut(StoreEvent)) {
        match cmd {
            Command::Launch(app) => {
                let result = self
                    .call(&launcher::Start {
                        app: app.clone(),
                        role: launcher::Role::Ui,
                        activation_token: None,
                        uri: None,
                        new_window: false,
                    })
                    .map(|_| ())
                    .map_err(StoreError::Backend);
                send(StoreEvent::OperationDone { app, result });
            }
            Command::Install { app, path } => self.run_install(app, path, send),
            Command::OpenStorage => self.open_storage(send),
            Command::Uninstall { app, keep_data } => {
                match self.call(&launcher::Uninstall {
                    app: app.clone(),
                    keep_data,
                }) {
                    Ok(_) => send(StoreEvent::Removed(app)),
                    Err(e) => send(StoreEvent::OperationDone {
                        app,
                        result: Err(StoreError::Backend(e)),
                    }),
                }
            }
            Command::InstallComponent { app, files } => self.run_component(app, files, send),
            cmd @ (Command::Free { .. } | Command::FreeItems { .. }) => {
                self.run_free_space(cmd, send)
            }
            _ => {}
        }
    }

    /// "Not enough space": what the launcher can free itself (`launcher.free_items` –
    /// leftovers of installations, one line per kind; an unreachable launcher lists
    /// nothing, so no placeholder stays on the surface), and freeing the chosen kinds
    /// (`launcher.free` with exactly the launcher's items of those kinds). After freeing,
    /// the blocked installation is tried again; a failure is reported as it is and nothing
    /// is claimed as freed.
    fn run_free_space(&self, cmd: Command, send: &mut dyn FnMut(StoreEvent)) {
        use crate::space;
        match cmd {
            Command::FreeItems { needs, .. } => match self.call(&launcher::FreeItems {}) {
                Ok(reply) => send(StoreEvent::FreeItems(
                    space::entries(&reply.items),
                    space::required(needs, reply.reserve),
                    reply.available,
                )),
                Err(_) => send(StoreEvent::FreeItems(Vec::new(), None, None)),
            },
            Command::Free { ids, resume } => {
                let freed = self.call(&launcher::FreeItems {}).and_then(|listed| {
                    let items = space::chosen(listed.items, &ids);
                    self.call(&launcher::Free { items })
                });
                match freed {
                    Ok(reply) => send(StoreEvent::Freed {
                        freed: reply.freed,
                        resumed: resume,
                    }),
                    Err(e) => send(StoreEvent::OperationDone {
                        app: resume.unwrap_or_default(),
                        result: Err(StoreError::Backend(e)),
                    }),
                }
            }
            _ => {}
        }
    }

    fn run_local(&self, cmd: Command, send: &mut dyn FnMut(StoreEvent)) {
        match cmd {
            Command::SaveLog { report } => match &self.log_dir {
                Some(dir) => {
                    let path = dir.join("store-error-report.txt");
                    if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&path, report).is_ok()
                    {
                        send(StoreEvent::LogSaved {
                            path: path.display().to_string(),
                        });
                    } else {
                        io_error(send);
                    }
                }
                None => io_error(send),
            },
            Command::DiscoverSources => {
                let found = find_sources(&self.media_dir);
                send(StoreEvent::Sources(found));
            }
            // The removal question is a dialog; cancel and a missing package
            // file are answered by the model itself.
            _ => {}
        }
    }
}

#[cfg(feature = "bus")]
impl Backend for SystemBackend {
    fn run(&self, cmd: Command, send: &mut dyn FnMut(StoreEvent)) {
        match cmd {
            Command::ReloadCatalog | Command::UseSource(_) | Command::ReloadInstalled => {
                self.run_catalog(cmd, send)
            }
            Command::Launch(_)
            | Command::OpenStorage
            | Command::Install { .. }
            | Command::InstallComponent { .. }
            | Command::Uninstall { .. }
            | Command::Free { .. }
            | Command::FreeItems { .. } => self.run_launcher(cmd, send),
            _ => self.run_local(cmd, send),
        }
    }
}

pub(crate) fn io_error(send: &mut dyn FnMut(StoreEvent)) {
    send(StoreEvent::OperationDone {
        app: String::new(),
        result: Err(StoreError::Backend(BackendError::Io)),
    });
}

pub(crate) fn event_catalog(loaded: Result<LoadedCatalog, SourceError>) -> StoreEvent {
    StoreEvent::CatalogLoaded(loaded.map_err(StoreError::Source))
}

/// Maps a bus error to the app's error using the launcher contract's
/// documented error numbers (`ultar-bus::messages::launcher`).
#[cfg(feature = "bus")]
fn bus_error(e: BusError) -> BackendError {
    match e {
        BusError::Remote(ErrorCode::Service(code)) => match code {
            launcher::ERROR_UNKNOWN_APP => BackendError::UnknownApp,
            launcher::ERROR_PACKAGE_REFUSED => BackendError::PackageRefused,
            launcher::ERROR_START_FAILED => BackendError::StartFailed,
            launcher::ERROR_SHUTTING_DOWN => BackendError::ShuttingDown,
            launcher::ERROR_STORAGE => BackendError::Storage,
            launcher::ERROR_INVALID => BackendError::Invalid,
            launcher::ERROR_PROTECTED => BackendError::Protected,
            launcher::ERROR_BUSY => BackendError::Busy,
            // the launcher names no numbers with it: `launcher.free_items` does
            launcher::ERROR_NO_SPACE => BackendError::NoSpace {
                required: None,
                available: None,
            },
            _ => BackendError::Protocol,
        },
        BusError::Timeout | BusError::NotConnected | BusError::Closed => BackendError::Unreachable,
        BusError::Remote(
            ErrorCode::UnknownService | ErrorCode::UnknownMethod | ErrorCode::ServiceGone,
        ) => BackendError::NoLauncher,
        _ => BackendError::Protocol,
    }
}
