//! The only place the Store talks to the rest of the system (APP-RULES §2
//! `service.rs`): catalogue sources on disk and the `launcher.*` calls over
//! the bus. Everything is behind traits so tests never touch files or
//! sockets; this crate contains no network code at all (offline first).

use crate::action::{Command, StoreEvent};
use crate::error::{BackendError, SourceError, StoreError};
use crate::source::LoadedCatalog;
#[cfg(feature = "bus")]
use crate::source::{trusted_dir_from_env, CatalogSource, FileCatalogSource};
#[cfg(feature = "bus")]
use crate::state::{About, InstalledApp};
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
    /// The compositor's activation token for the click that opens another app (0: none); the
    /// window leaves it here with the command.
    token: Arc<std::sync::atomic::AtomicU64>,
    /// The Store's own folder of loaded package files ([`crate::pkgcache`]); `None`
    /// without a data area.
    package_cache: Option<PathBuf>,
    /// The package of the installation that stopped for lack of space: it stays while
    /// the Store frees its folder for exactly that installation.
    blocked: Mutex<Option<PathBuf>>,
    /// How long `launcher.install` may take ([`crate::space::InstallLimits`]).
    install_limits: crate::space::InstallLimits,
}

#[cfg(feature = "bus")]
mod drives;
#[cfg(feature = "bus")]
mod free;
#[cfg(feature = "bus")]
mod install;
#[cfg(feature = "bus")]
pub mod versions;

/// The person's area `name` as the Store's cell sees it (`ULTAR_AREAS`, default `/areas`):
/// `downloads` (manifest permission `downloads:rw`), `removable` (the drives, read-only).
#[cfg(feature = "bus")]
fn area_dir(name: &str) -> PathBuf {
    let areas = std::env::var("ULTAR_AREAS").unwrap_or_else(|_| "/areas".to_string());
    PathBuf::from(areas).join(name)
}

/// Where sticks are looked for: `ULTAR_MEDIA_DIR`, else the drives as the cell shows them
/// (the host's `/media` is not in it: until 23.12.2026 no stick was ever found there).
#[cfg(feature = "bus")]
pub fn media_dir() -> PathBuf {
    std::env::var_os("ULTAR_MEDIA_DIR").map_or_else(|| area_dir("removable"), PathBuf::from)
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
/// How long `launcher.uninstall` may take: the launcher first asks an administrator in the
/// system dialog (up to `sysdialog::CALL_TIMEOUT_MS`), then ends the app.
#[cfg(feature = "bus")]
const UNINSTALL_TIMEOUT: std::time::Duration =
    std::time::Duration::from_millis(ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS + 30_000);

#[cfg(feature = "bus")]
impl SystemBackend {
    /// A backend reading the built-in `source`; operations go over the bus
    /// socket when one is given. `None` socket: browsing works, operations
    /// honestly answer [`BackendError::NoLauncher`].
    pub fn new(
        source: Arc<dyn CatalogSource>,
        socket: Option<PathBuf>,
    ) -> Result<SystemBackend, BusError> {
        let mut backend = Self::offline(source);
        if let Some(path) = &socket {
            backend.bus = Some(ultar_bus::Client::connect(
                path.as_path(),
                ultar_bus::ClientOptions::named("app.store"),
            )?);
        }
        Ok(backend)
    }

    /// A backend without any bus connection: catalogue browsing only.
    pub fn offline(source: Arc<dyn CatalogSource>) -> SystemBackend {
        SystemBackend {
            default_source: source,
            location: Mutex::new(CatalogLocation::BuiltIn),
            bus: None,
            media_dir: media_dir(),
            log_dir: crate::data_dir(),
            trusted_dir: trusted_dir_from_env(),
            downloads: area_dir("downloads"),
            cancel: Arc::default(),
            token: Arc::default(),
            package_cache: crate::pkgcache::dir(),
            blocked: Mutex::new(None),
            install_limits: crate::space::InstallLimits::default(),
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

    /// Where the window leaves the activation token of a click before it sends
    /// [`Command::Launch`] or [`Command::OpenStorage`]: the app opened comes up with the keyboard.
    pub fn token_slot(&self) -> Arc<std::sync::atomic::AtomicU64> {
        Arc::clone(&self.token)
    }

    /// The token left there, once.
    fn bought(&self) -> Option<u64> {
        let token = self.token.swap(0, std::sync::atomic::Ordering::Relaxed);
        Some(token).filter(|t| *t != 0)
    }

    /// Uses this stop flag (tests: a source double "cancels" through it).
    pub fn with_cancel_flag(mut self, cancel: Arc<std::sync::atomic::AtomicBool>) -> Self {
        self.cancel = cancel;
        self
    }

    /// The folder of loaded package files this backend tidies (tests).
    pub fn with_package_cache(mut self, dir: impl Into<PathBuf>) -> Self {
        self.package_cache = Some(dir.into());
        self
    }

    /// How long `launcher.install` may take (tests: short times).
    pub fn with_install_limits(mut self, limits: crate::space::InstallLimits) -> Self {
        self.install_limits = limits;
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
            Command::ReloadCatalog => self.load_catalog(send),
            Command::UseSource(dir) => {
                if let Ok(mut loc) = self.location.lock() {
                    *loc = CatalogLocation::Dir(PathBuf::from(&dir));
                }
                self.load_catalog(send);
            }
            Command::ReloadInstalled => self.reload_installed(send),
            _ => {}
        }
    }

    /// The catalogue of the source in use, and before it whether that source answered itself.
    fn load_catalog(&self, send: &mut dyn FnMut(StoreEvent)) {
        let source = self.source_now();
        let loaded = source.load();
        send(StoreEvent::Reached(source.reached()));
        send(event_catalog(loaded));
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
            Ok(reply) => {
                send(StoreEvent::Held(self.held_back(&reply.apps)));
                let mut about = self.about();
                let app = |a: launcher::AppStatus| InstalledApp {
                    about: about.remove(&a.app),
                    id: a.app,
                    version: a.version,
                    // Measured by the launcher (program and own data), or
                    // nothing: the rows then show the catalogue's figure or
                    // the dash, never a guess.
                    size: a.size_bytes,
                };
                send(StoreEvent::Installed(
                    reply.apps.into_iter().map(app).collect(),
                ));
            }
            Err(_) => {
                // Without the launcher nothing can be claimed as installed.
                send(StoreEvent::Installed(Vec::new()));
            }
        }
    }

    /// How a person knows the installed apps, by id. A launcher of an earlier version has no
    /// such call: nothing is known then, and the list shows what it showed before.
    fn about(&self) -> std::collections::BTreeMap<String, About> {
        let ask = launcher::About {
            lang: ultar_i18n::Lang::from_env().code().to_owned(),
        };
        let told = self.call(&ask).map(|reply| reply.apps).unwrap_or_default();
        let one = |a: launcher::AppAbout| {
            let about = About {
                name: a.name,
                in_system: a.in_system,
                data: a.data_bytes,
            };
            (a.app, about)
        };
        told.into_iter().map(one).collect()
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

    /// Opens Settings on its storage page (`settings://storage`, a scheme Settings
    /// declares) through the launcher; a failure is reported, not swallowed.
    fn open_storage(&self, send: &mut dyn FnMut(StoreEvent)) {
        let start = launcher::Start {
            app: SETTINGS_APP.to_string(),
            role: launcher::Role::Ui,
            activation_token: self.bought(),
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
                        activation_token: self.bought(),
                        uri: None,
                        new_window: false,
                    })
                    .map(|_| ())
                    .map_err(StoreError::Backend);
                send(StoreEvent::OperationDone { app, result });
            }
            Command::Install {
                app,
                path,
                catalog_permissions,
                needs,
            } => self.run_install(app, path, catalog_permissions, needs, send),
            Command::OpenStorage => self.open_storage(send),
            Command::Uninstall { app, keep_data } => {
                let remove = launcher::Uninstall {
                    app: app.clone(),
                    keep_data,
                };
                let answer = match self.bus.as_ref() {
                    Some(bus) => bus.call(&remove, UNINSTALL_TIMEOUT).map_err(bus_error),
                    None => Err(BackendError::NoLauncher),
                };
                match answer {
                    Ok(_) => send(StoreEvent::Removed(app)),
                    Err(e) => send(StoreEvent::OperationDone {
                        app,
                        result: Err(StoreError::Backend(e)),
                    }),
                }
            }
            Command::InstallComponent { app, files } => self.run_component(app, files, send),
            Command::History(app) => self.run_history(app, send),
            Command::Rollback(app) => self.run_rollback(app, send),
            cmd @ (Command::Free { .. } | Command::FreeItems { .. }) => {
                self.run_free_space(cmd, send)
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
                send(StoreEvent::Sources(self.sources()));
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
            | Command::History(_)
            | Command::Rollback(_)
            | Command::FreeItems { .. } => self.run_launcher(cmd, send),
            // the person gave up the installation that waits for room: its loaded package goes
            // now, not a day later (OFFEN-PLAN 2.14)
            Command::CancelOp { .. } => self.drop_blocked_package(),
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
            launcher::ERROR_DECLINED => BackendError::Declined,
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
