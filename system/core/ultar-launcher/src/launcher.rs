//! The launcher: installed apps, their grants and their running instances,
//! behind one lock. Starting and watching cells is in [`crate::instances`],
//! the cell itself in [`crate::cell`].

use crate::appid::AppId;
use crate::config::Config;
use crate::datadir::{self, Owner};
use crate::error::{LaunchError, PackageError};
use crate::instances::Instance;
use crate::manifest::Manifest;
use crate::names::Named;
use crate::perm::{Permission, PermissionSet};
use crate::platform::{Feature, Platform};
use crate::rightsfile;
use crate::store::{Entry, StateError, Store};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use ultar_bus::messages::launcher::{PermissionReply, PermissionState, PermissionsReply, Role};
use ultar_init::output::Forwarder;
use ultar_init::spec::Slice;
use ultar_service::log::{Level, Logger, Record};

/// State behind the lock.
pub(crate) struct Core {
    pub(crate) config: Config,
    pub(crate) platform: Platform,
    pub(crate) store: Store,
    pub(crate) instances: BTreeMap<(AppId, Role), Instance>,
    pub(crate) generation: u64,
    pub(crate) stopping: bool,
    /// Apps being uninstalled (no start meanwhile).
    pub(crate) removing: std::collections::BTreeSet<AppId>,
    /// Default apps (`apps.default.*`), read at start and on `settings.changed`.
    pub(crate) defaults: crate::defaults::Defaults,
    /// The autostart list and what was started this session.
    pub(crate) autostart: crate::defaults::Autostart,
    /// The daily clean-ups: downloads, trash, caches (`crate::clean`, `crate::autoclean`).
    pub(crate) clean: crate::clean::Clean,
    /// The person's look, handed to every app it starts (`crate::look`).
    pub(crate) look: crate::look::Look,
    /// The sizes of the apps measured so far (`crate::size`).
    pub(crate) sizes: crate::size::Sizes,
    /// Light sleep for apps: its bounds and which reports were heard (`crate::sleep`).
    pub(crate) sleep: crate::sleep::SleepState,
    /// The installation secret the per-app ids come from (`crate::ident`); `None`: apps
    /// start without one.
    pub(crate) ident: Option<ultar_ident::Secret>,
    /// Whose files and app data lie in place, and whether apps may start (`crate::people`).
    pub(crate) people: crate::people::People,
}

/// The app launcher.
pub struct Launcher {
    pub(crate) core: Mutex<Core>,
    pub(crate) wake: Condvar,
    pub(crate) helper: PathBuf,
    pub(crate) logger: Logger,
    pub(crate) output: Mutex<Forwarder>,
    /// The launcher's bus connection while it has one: lines of Android apps are passed
    /// on over it (`foreign.android_line`).
    pub(crate) bus: Mutex<Option<ultar_bus::Client>>,
    /// Held while the program tree changes as a whole: by an installation from its first
    /// unpacked byte to its record, and by `launcher.free_items` / `launcher.free`
    /// ([`crate::free`]) – so nothing an installation is working on is listed or freed.
    pub(crate) programs: Mutex<()>,
    /// The cells of the device mesh's computing jobs ([`crate::jobs`]).
    pub(crate) jobs: Mutex<crate::jobs::Table>,
    /// The open files handed to the device mesh and to apps that ask the person for a
    /// file ([`crate::handover`]).
    pub(crate) handover: crate::handover::Handover,
    /// Addresses for apps that run already ([`crate::openings`]).
    pub(crate) openings: crate::openings::Waiting,
    /// The installations that run, for `launcher.install_cancel` ([`crate::cancel`]).
    pub(crate) running: crate::cancel::Running,
    /// The Files windows the compositor shows as choices of a file ([`crate::picker_frame`]).
    pub(crate) frames: crate::picker_frame::Frames,
    /// Starts the Files window for apps in cells without a bus ([`crate::cellfiles`]).
    pub(crate) starter: crate::cellfiles::Starter,
    /// The file broker: the apps' separated areas and the person's shares ([`crate::places`]).
    pub(crate) places: crate::places::Places,
    /// One exchange of persons at a time, and no file opened during it ([`crate::people`]).
    pub(crate) turns: crate::people::Turns,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The app id in a request.
pub(crate) fn app_id(text: &str) -> Result<AppId, LaunchError> {
    AppId::new(text).map_err(|_| LaunchError::Invalid)
}

pub(crate) fn states(declared: PermissionSet, granted: PermissionSet) -> Vec<PermissionState> {
    declared
        .iter()
        .map(|p| PermissionState {
            name: p.name().to_owned(),
            granted: granted.has(p),
        })
        .collect()
}

/// The stored manifest of the known app `id`, parsed by the rules of its profile.
pub(crate) fn manifest_of(store: &Store, id: &AppId) -> Result<Manifest, LaunchError> {
    let bytes = store.load_manifest(id)?;
    let foreign = store
        .state
        .get(id)
        .is_some_and(|e| e.profile == crate::profile::ProfileName::Foreign);
    let parsed = if foreign {
        crate::foreign::parse(&bytes)
    } else {
        Manifest::parse(&bytes)
    };
    parsed.map_err(|e| LaunchError::Package(PackageError::Manifest(e)))
}

impl Core {
    pub(crate) fn installed(&self, id: &AppId) -> Result<&Entry, LaunchError> {
        self.store
            .state
            .get(id)
            .filter(|e| e.installed)
            .ok_or(LaunchError::UnknownApp)
    }

    pub(crate) fn manifest(&self, id: &AppId) -> Result<Manifest, LaunchError> {
        manifest_of(&self.store, id)
    }

    /// Owner of the app's files, if ids can be switched (else `None`, only
    /// where the operator accepted that).
    pub(crate) fn owner(&self, uid: u32) -> Result<Option<Owner>, LaunchError> {
        let ids = self
            .platform
            .require(Feature::Ids, &self.config.accept_missing);
        Ok(ids
            .map_err(LaunchError::Platform)?
            .then_some(Owner { uid, gid: uid }))
    }

    pub(crate) fn set_granted(&mut self, id: &AppId, granted: PermissionSet) {
        if let Some(e) = self.store.state.get_mut(id) {
            e.granted = granted;
        }
    }

    /// Writes the compositor's app rights file; if that fails, removes it
    /// (the compositor then gives no app a right) and reports the error.
    pub(crate) fn write_rights_or_withdraw(&self) -> Result<(), LaunchError> {
        let written = self.write_rights();
        if written.is_err() {
            if let Some(path) = &self.config.paths.compositor_rights {
                rightsfile::withdraw(path);
                rightsfile::withdraw(&path.with_file_name(rightsfile::ORIGINS_FILE));
                rightsfile::withdraw(&path.with_file_name(rightsfile::IDS_FILE));
            }
            if let Some(path) = &self.config.paths.bus_apps {
                rightsfile::withdraw(path);
            }
        }
        written
    }

    /// Writes the compositor's app rights file, the lists beside it and the broker's app map.
    pub(crate) fn write_rights(&self) -> Result<(), LaunchError> {
        self.write_bus_map()?;
        let Some(path) = &self.config.paths.compositor_rights else {
            return Ok(());
        };
        let apps: Vec<(u32, PermissionSet)> = self
            .store
            .state
            .apps()
            .filter(|(_, e)| e.installed)
            .map(|(_, e)| (e.uid, e.granted))
            .collect();
        rightsfile::write_origins(path, &self.origins())
            .and_then(|()| rightsfile::write_ids(path, &self.ids()))
            .and_then(|()| rightsfile::write(path, &apps))
            .map_err(|e| LaunchError::Storage(e.into()))
    }

    /// Which user every installed app is (the network service's rules per app).
    fn ids(&self) -> Vec<(u32, String)> {
        let installed = self.store.state.apps().filter(|(_, e)| e.installed);
        installed.map(|(id, e)| (e.uid, id.to_string())).collect()
    }

    /// Where the installed apps of other systems come from, by uid (the compositor's
    /// origin badges): from their checked manifest, never from the app.
    fn origins(&self) -> Vec<(u32, &'static str)> {
        self.store
            .state
            .apps()
            .filter(|(_, e)| e.installed && e.profile == crate::profile::ProfileName::Foreign)
            .filter_map(|(id, e)| {
                let bytes = self.store.load_manifest(id).ok()?;
                Some((e.uid, crate::foreign::origin(&bytes)?))
            })
            .collect()
    }
}

impl Core {
    /// The installed apps with a background service they may run: a `[service]` in the
    /// signed manifest and the permission `background` granted.
    pub(crate) fn background_services(&self) -> Vec<String> {
        self.store
            .state
            .apps()
            .filter(|(_, e)| e.installed && e.granted.has(crate::perm::Permission::Background))
            // a service that is only started when asked for does not start with the session
            .filter(|(id, _)| {
                self.manifest(id)
                    .is_ok_and(|m| m.service.as_ref().is_some_and(|(_, _, on_call)| !on_call))
            })
            .map(|(id, _)| id.to_string())
            .collect()
    }

    /// Whether the installed app `id` reaches the bus: its signed manifest
    /// declares bus calls and the apps' socket is configured.
    pub(crate) fn declares_bus(&self, manifest: &Manifest) -> bool {
        self.config.paths.app_bus.is_some() && !manifest.bus.is_empty()
    }

    /// Writes the broker's map of app user ids: one line per installed app
    /// whose signed manifest declares bus access (an app without
    /// declarations has no bus identity: the broker refuses it).
    fn write_bus_map(&self) -> Result<(), LaunchError> {
        let Some(path) = &self.config.paths.bus_apps else {
            return Ok(());
        };
        let apps: Vec<(u32, String)> = self
            .store
            .state
            .apps()
            .filter(|(_, e)| e.installed)
            .filter_map(|(id, e)| {
                let manifest = self.manifest(id).ok()?;
                self.declares_bus(&manifest)
                    .then(|| (e.uid, id.to_string()))
            })
            .collect();
        rightsfile::write_bus(path, &apps).map_err(|e| LaunchError::Storage(e.into()))
    }
}

/// The person's file areas and the launcher's own trees that other users read: where apps publish and where the
/// programs of packages live. One that cannot be made only switches its feature off (no app
/// gets a publish directory; a package with a program of its own is refused).
fn public_roots(config: &Config, whole: bool) {
    // the person's file areas (2770, the files group) first – unless an exchange of persons is
    // still half done there
    let areas = config.paths.areas_root.as_ref().filter(|_| whole);
    if let (Some(root), Some(group)) = (areas, config.areas_group) {
        crate::areas::ensure(root, group);
        // beside the start: a full home folder takes a while
        let root = root.clone();
        let _ = std::thread::Builder::new()
            .name("areas-share".into())
            .spawn(move || crate::areas::share(&root, group));
    }
    if let Some(root) = &config.paths.apps.publish_root {
        let _ = datadir::ensure_public_dir(root);
    }
    if let Some(root) = &config.paths.apps.programs_root {
        if datadir::ensure_public_dir(root).is_ok() {
            crate::programs::recover(root);
        }
    }
}

/// Ends the cells a previous run of the launcher left, found by their memory groups: no
/// second copy of an app, no job of the device mesh that nobody waits for.
fn end_old_cells(config: &Config, platform: &Platform, store: &Store, logger: &Logger) {
    if let (Some(root), true) = (&config.paths.group_root, platform.groups) {
        for id in crate::cleanup::end_leftovers(root, store.state.apps().map(|(id, _)| id)) {
            logger.emit(
                Record::new(Level::Error, "launcher.leftover_not_ended")
                    .id_or_invalid("app", id.as_str()),
            );
        }
    }
    crate::jobs::end_leftovers(config, platform);
}

impl Launcher {
    /// Opens the launcher: checks its directories, reads its state (a
    /// damaged state is an error, never reset), writes the compositor's
    /// app rights. `helper` is this program (the cell stages).
    pub fn open(
        config: Config,
        platform: Platform,
        helper: PathBuf,
        logger: Logger,
    ) -> Result<std::sync::Arc<Self>, LaunchError> {
        let dir_error =
            |_| LaunchError::Storage(StateError::Io(std::io::ErrorKind::PermissionDenied));
        datadir::ensure_private_dir(&config.paths.data_root).map_err(dir_error)?;
        datadir::ensure_private_dir(&config.paths.cell_root).map_err(dir_error)?;
        let mut store = Store::open(&config.paths.state_dir, config.uids)?;
        end_old_cells(&config, &platform, &store, &logger);
        // no old cell runs any more: first of all one person's things lie in place, whole
        let people = crate::people::People::open(&config, &mut store, &logger);
        public_roots(&config, people.whole());
        let handover =
            crate::handover::Handover::new(config.paths.areas_root.clone(), config.areas_group)
                .with_drives(config.paths.apps.drives_root.clone());
        let output = Forwarder::new(config.paths.output_socket.clone());
        let ident = crate::ident::load(&config.paths.apps.ident_secret, &logger);
        let shares = people.shares_file(&config.paths.state_dir);
        let core = Core {
            ident,
            people,
            sleep: crate::sleep::SleepState::new(config.sleep),
            config,
            platform,
            store,
            instances: BTreeMap::new(),
            generation: 0,
            stopping: false,
            removing: std::collections::BTreeSet::new(),
            defaults: crate::defaults::Defaults::default(),
            autostart: crate::defaults::Autostart::default(),
            clean: crate::clean::Clean::default(),
            look: crate::look::Look::default(),
            sizes: crate::size::Sizes::default(),
        };
        core.write_rights_or_withdraw()?;
        let places = crate::places::Places::of(&core.config, shares);
        logger.emit(platform_record(&platform));
        Ok(std::sync::Arc::new(Self {
            core: Mutex::new(core),
            wake: Condvar::new(),
            helper,
            logger,
            output: Mutex::new(output),
            bus: Mutex::new(None),
            programs: Mutex::new(()),
            jobs: Mutex::default(),
            handover,
            openings: crate::openings::Waiting::default(),
            running: crate::cancel::Running::default(),
            frames: crate::picker_frame::Frames::default(),
            starter: Default::default(),
            places,
            turns: Default::default(),
        }))
    }

    /// What the kernel offers (as detected at start).
    pub fn platform(&self) -> Platform {
        lock(&self.core).platform
    }

    pub(crate) fn refused(&self, caller: &str) {
        self.logger
            .emit(Record::new(Level::Warn, "launcher.refused").id_or_invalid("caller", caller));
    }

    /// Notes a question before a change of the Store and its answer (no password, no text).
    pub(crate) fn asked(&self, caller: &str, change: &crate::confirm::Change, confirmed: bool) {
        use crate::confirm::Change;
        let (kind, app) = match change {
            Change::Install { app, .. } => ("install", app.id.as_str()),
            Change::Made { app, .. } => ("install_made", app.id.as_str()),
            Change::Widen { app, .. } => ("update", app.id.as_str()),
            Change::Rollback { app, .. } => ("rollback", app.id.as_str()),
            Change::Remove { app, .. } => ("uninstall", app.id.as_str()),
            Change::ShowAll => ("places_all", caller),
            Change::ShareFolder { app, .. } => ("share_folder", app.id.as_str()),
        };
        let key = if confirmed {
            "launcher.confirmed"
        } else {
            "launcher.declined"
        };
        self.logger.emit(
            Record::new(Level::Info, key)
                .id_or_invalid("caller", caller)
                .id_or_invalid("app", app)
                .word("change", kind),
        );
    }

    /// The installed app or language pack `app` as the questions name it ([`crate::names`]).
    pub(crate) fn named(&self, app: &str) -> Named {
        let core = lock(&self.core);
        if let Some(pack) = crate::locale::named(&core.config, app) {
            return pack;
        }
        let manifest = app_id(app).and_then(|id| core.manifest(&id));
        let names = manifest.map(|m| m.names).unwrap_or_default();
        names.named(core.look.lang(), app)
    }

    pub(crate) fn note(&self, key: &'static str, app: &AppId) {
        self.logger
            .emit(Record::new(Level::Info, key).id_or_invalid("app", app.as_str()));
    }

    /// What `app` declared and was granted.
    pub fn permissions(&self, app: &str) -> Result<PermissionsReply, LaunchError> {
        let id = app_id(app)?;
        let core = lock(&self.core);
        let entry = core.installed(&id)?;
        let manifest = core.manifest(&id)?;
        Ok(PermissionsReply {
            declared: states(manifest.declared, entry.granted),
            bus: manifest.bus,
            files: manifest.files,
        })
    }

    /// Grants (`grant`) or takes back a declared permission of `app`.
    /// Taking one back first stops the app's running instances (a cell and
    /// a compositor connection keep what they were started with), then
    /// stores the change; if the compositor's file cannot be written it is
    /// withdrawn (no app has a `ui.*` right until the next good write) and
    /// the error is reported – fail closed. A grant that cannot reach the
    /// compositor is taken back.
    pub fn set_permission(
        &self,
        app: &str,
        name: &str,
        grant: bool,
    ) -> Result<PermissionReply, LaunchError> {
        let id = app_id(app)?;
        let permission = Permission::from_name(name).ok_or(LaunchError::NotDeclared)?;
        let mut core = lock(&self.core);
        let entry = core.installed(&id)?.clone();
        let manifest = core.manifest(&id)?;
        if !manifest.declared.has(permission) {
            return Err(LaunchError::NotDeclared);
        }
        if !entry.profile.profile().grantable.has(permission) {
            return Err(LaunchError::NotGrantable);
        }
        let revoking = entry.granted.has(permission) && !grant;
        let stopped = if revoking {
            self.stop_all_locked(&mut core, &id, false)
        } else {
            0
        };
        let granted = if grant {
            entry.granted.with(permission)
        } else {
            entry.granted.without(permission)
        };
        core.set_granted(&id, granted);
        // the compositor's file follows the state in memory even when the
        // state cannot be saved (review round 2: a revoke whose save failed
        // left the right on file for the app's next start)
        let saved = core.store.save().map_err(LaunchError::from);
        let written = core.write_rights_or_withdraw();
        if let Err(error) = saved.and(written) {
            if grant {
                core.set_granted(&id, entry.granted);
                let _ = core.store.save();
                let _ = core.write_rights_or_withdraw();
            }
            self.note("launcher.permission_not_stored", &id);
            return Err(error);
        }
        self.note(
            if grant {
                "launcher.granted"
            } else {
                "launcher.revoked"
            },
            &id,
        );
        Ok(PermissionReply {
            granted: grant,
            stopped,
        })
    }

    /// Like [`Self::uninstall`], but an app or language pack that would be removed is only
    /// removed when `ask` says yes (the Store's call, [`crate::confirm`]). What would not be
    /// removed anyway (unknown, a base app) is answered without a question.
    pub fn uninstall_asking(
        &self,
        app: &str,
        keep_data: bool,
        ask: &dyn Fn(&crate::confirm::Change) -> bool,
    ) -> Result<u32, LaunchError> {
        let removable = {
            let core = lock(&self.core);
            crate::locale::has_locale(&core.config, app)
                || app_id(app).is_ok_and(|id| {
                    core.installed(&id).is_ok() && !ultar_brand::base_apps::is_base_app(id.as_str())
                })
        };
        let change = crate::confirm::Change::Remove {
            app: self.named(app),
            keep_data,
        };
        if removable && !ask(&change) {
            return Err(LaunchError::Declined);
        }
        self.uninstall(app, keep_data)
    }

    /// Removes `app`: ends it and waits (bounded) until its cells are gone,
    /// then removes its data (unless `keep_data`); its user id stays
    /// reserved for it and its signer. Returns the instances ended.
    pub fn uninstall(&self, app: &str, keep_data: bool) -> Result<u32, LaunchError> {
        let config = lock(&self.core).config.clone();
        if let Some(ended) = self.uninstall_locale(&config, app) {
            return Ok(ended);
        }
        let id = app_id(app)?;
        let mut core = lock(&self.core);
        core.installed(&id)?;
        if ultar_brand::base_apps::is_base_app(id.as_str()) {
            return Err(LaunchError::Protected);
        }
        if !core.removing.insert(id.clone()) {
            return Err(LaunchError::Busy);
        }
        let stopped = self.stop_all_locked(&mut core, &id, true);
        let wait = core.config.stop_grace + std::time::Duration::from_secs(5);
        let (mut core, ended) = self.wait_ended(core, &id, wait);
        let result = if ended {
            self.remove_locked(&mut core, &id, keep_data)
        } else {
            Err(LaunchError::Busy)
        };
        core.removing.remove(&id);
        result.map(|()| stopped)
    }

    fn remove_locked(
        &self,
        core: &mut Core,
        id: &AppId,
        keep_data: bool,
    ) -> Result<(), LaunchError> {
        if !keep_data {
            // before the entry changes: a failure leaves the app installed
            datadir::remove_app_dir(&core.config.paths.data_root, id.as_str())
                .map_err(|_| LaunchError::Storage(StateError::Io(std::io::ErrorKind::Other)))?;
        }
        // an app is removed for everybody: its data and rights in the others' folders too
        core.people
            .forget_app(id, !keep_data)
            .map_err(|_| LaunchError::Storage(StateError::Io(std::io::ErrorKind::Other)))?;
        // what it published goes with it (a cache: the readers fall back to nothing)
        if let Some(root) = &core.config.paths.apps.publish_root {
            let _ = datadir::remove_app_dir(root, id.as_str());
        }
        core.sizes.forget(id);
        let version = core.store.state.get(id).map(|e| e.version.clone());
        core.store.remove_manifest(id)?;
        if let Some(root) = &core.config.paths.apps.programs_root {
            crate::programs::remove(root, id);
        }
        if let Some(e) = core.store.state.get_mut(id) {
            e.installed = false;
            e.granted = PermissionSet::EMPTY;
        }
        core.store.save()?;
        core.write_rights_or_withdraw()?;
        if let Some(root) = &core.config.paths.group_root {
            crate::cleanup::remove_group(&root.join(Slice::Apps.dir()).join(id.as_str()));
        }
        if let Some(version) = version {
            crate::previous::note(
                &core.config.paths.state_dir,
                id,
                ultar_bus::messages::launcher::HistoryKind::Removed,
                &version,
            );
        }
        self.note("launcher.uninstalled", id);
        Ok(())
    }
}

/// What this system offers the launcher, for the log.
fn platform_record(platform: &Platform) -> Record {
    Record::new(Level::Info, "launcher.platform")
        .flag("ultar", platform.ultar)
        .flag("ids", platform.ids)
        .flag("cell", platform.cell)
        .flag("groups", platform.groups)
        .flag("net", platform.net)
        .flag("net_guard", platform.net_guard)
        .flag("file_binds", platform.file_binds)
}
