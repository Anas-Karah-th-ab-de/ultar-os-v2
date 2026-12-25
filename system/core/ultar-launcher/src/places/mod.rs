//! The file broker ("Dateivermittler", `docs/archiv/DATEIEN-EXPLORER-PLAN.md` D3/D4, OFFEN-PLAN 9.5,
//! decision B34): the separated areas of the apps and the person's shares, for the Files
//! window and the device mesh (`ultar_bus::messages::launcher`, `launcher_places.rs`).
//!
//! The launcher is the one service that holds rights over the apps' user ids (`id_window`),
//! so the broker lives here instead of in a second service with the same rights:
//!
//! * **Areas** – the data directory of every Store app and app from another system. Files
//!   gets one folder listed ([`Launcher::place_list`]) or one regular file opened for reading
//!   ([`Launcher::place_open`], the descriptor is the answer) – never a path, never a folder
//!   handed over, nothing bound into a running cell. Every item on the way must belong to
//!   the app's own user id and is opened without following a link ([`walk`]).
//! * **Files of the app / all data** – without "all" no hidden name is listed or walked
//!   through. "All" needs an administrator in the system dialog ([`Launcher::place_unlock`],
//!   `launcher.confirm.places_all`) and stays open for `ALL_SECONDS` for that caller.
//! * **Shares** ([`shares`]) – one item of the person's areas for an app (a read-only copy
//!   in `Freigegeben/` of its data, removed when the share ends) or for a paired device
//!   (read through the mesh: `peer_list`, `peer_ticket`).
//!
//! Every access is logged (`launcher.place.*`, the caller, the app – never a name of a file).

mod answer;
mod copy;
mod shares;
pub(crate) mod walk;

pub(crate) use answer::answer;
/// The file of a person's shares.
pub(crate) use shares::FILE as SHARES_FILE;

use crate::appid::AppId;
use crate::handover::Refusal;
use crate::launcher::{lock, Launcher};
use rustix::fs::{open, openat, Mode, OFlags};
use std::fs::File;
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{
    Area, AreaKind, Listed, Opened, PlaceAreasReply, PlaceList, PlaceOpen, ALL_SECONDS, MAX_FOLDERS,
};
use ultar_service::log::{Level, Record};
use walk::Rule;

/// The broker's state: where the apps' data and the person's areas lie, who may see all
/// data until when, and the shares.
pub struct Places {
    data_root: PathBuf,
    areas_root: Option<PathBuf>,
    unlocked: Mutex<Vec<(String, Instant)>>,
    all_for: Duration,
    shares: Mutex<shares::Table>,
}

impl Places {
    /// The broker for the apps' data below `data_root` and the person's areas below
    /// `areas_root`; the shares are kept in `file` (`None`: in memory).
    pub fn new(data_root: PathBuf, areas_root: Option<PathBuf>, file: Option<PathBuf>) -> Self {
        Self {
            data_root,
            areas_root,
            unlocked: Mutex::default(),
            all_for: Duration::from_secs(ALL_SECONDS),
            shares: Mutex::new(shares::Table::load(file)),
        }
    }

    /// The broker of the launcher configured by `config`, with the shares kept in `file`.
    pub fn of(config: &crate::config::Config, file: PathBuf) -> Self {
        let paths = &config.paths;
        Self::new(
            paths.data_root.clone(),
            paths.areas_root.clone(),
            Some(file),
        )
    }

    /// The person in front left: "show all data" is over for everybody.
    pub(crate) fn person_left(&self) {
        lock(&self.unlocked).clear();
    }

    /// Another person's things lie in place: from now on their shares, kept in `file`, count.
    pub(crate) fn follow(&self, file: PathBuf) {
        *lock(&self.shares) = shares::Table::load(Some(file));
    }

    /// The same with "show all data" open for `life` instead of `ALL_SECONDS` (tests).
    #[must_use]
    pub fn with_all_for(mut self, life: Duration) -> Self {
        self.all_for = life;
        self
    }

    /// Seconds "show all data" stays open for `caller` (0: closed).
    pub fn all_seconds(&self, caller: &str) -> u64 {
        let now = Instant::now();
        let mut open = lock(&self.unlocked);
        open.retain(|(_, until)| *until > now);
        open.iter()
            .find(|(c, _)| c == caller)
            .map_or(0, |(_, until)| until.duration_since(now).as_secs().max(1))
    }

    /// Opens "show all data" for `caller`.
    pub fn open_all(&self, caller: &str) -> u64 {
        let mut open = lock(&self.unlocked);
        open.retain(|(c, _)| c != caller);
        open.push((caller.to_owned(), Instant::now() + self.all_for));
        self.all_for.as_secs()
    }

    /// Ends "show all data" for `caller`.
    pub fn close_all(&self, caller: &str) {
        lock(&self.unlocked).retain(|(c, _)| c != caller);
    }
}

fn folders_ok(folders: &[String]) -> bool {
    folders.len() <= MAX_FOLDERS
}

impl Launcher {
    /// The separated areas: every installed Store app and app from another system.
    pub fn place_areas(&self, caller: &str) -> PlaceAreasReply {
        let core = lock(&self.core);
        let areas = core
            .store
            .state
            .apps()
            .filter(|(_, e)| e.installed)
            .filter_map(|(id, e)| {
                let kind = AreaKind::of(id.as_str(), e.profile.word())?;
                Some(Area {
                    app: id.to_string(),
                    kind,
                })
            })
            .collect();
        drop(core);
        PlaceAreasReply {
            areas,
            all_seconds: self.places.all_seconds(caller),
        }
    }

    /// The data directory of the separated area `app`, open, and who must own its items.
    pub(crate) fn area_root(&self, app: &str) -> Result<(OwnedFd, u32), Refusal> {
        let id = AppId::new(app).map_err(|_| Refusal::Invalid)?;
        let core = lock(&self.core);
        let entry = core.installed(&id).map_err(|_| Refusal::Invalid)?;
        AreaKind::of(id.as_str(), entry.profile.word()).ok_or(Refusal::Invalid)?;
        let owner = core
            .owner(entry.uid)
            .map_err(|_| Refusal::Storage)?
            .map_or_else(ultar_sys::euid, |o| o.uid);
        drop(core);
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let root =
            open(&self.places.data_root, flags, Mode::empty()).map_err(|_| Refusal::Storage)?;
        let dir = openat(&root, id.as_str(), walk::dir_flags(), Mode::empty())
            .map_err(|_| Refusal::Invalid)?;
        Ok((dir, owner))
    }

    /// The rule for `caller` reading `app`'s area (`all`: hidden items too, only while
    /// "show all data" is open for the caller).
    fn area_rule(&self, caller: &str, all: bool, owner: u32) -> Result<Rule, Refusal> {
        if all && self.places.all_seconds(caller) == 0 {
            return Err(Refusal::Invalid);
        }
        Ok(Rule {
            owner: Some(owner),
            hidden: all,
        })
    }

    /// Opens "show all data" for `caller` – only after an administrator confirmed it in the
    /// system dialog (`place_unlock` does both); the seconds it stays open.
    pub fn places_all_confirmed(&self, caller: &str) -> u64 {
        self.places.open_all(caller)
    }

    /// Ends "show all data" for `caller` (`place_lock`).
    pub fn places_all_end(&self, caller: &str) {
        self.places.close_all(caller);
    }

    /// One folder of a separated area.
    pub fn place_list(&self, caller: &str, call: &PlaceList) -> Result<Vec<Listed>, Refusal> {
        let result = self.place_list_inner(caller, call);
        self.place_note(
            "launcher.place.list",
            caller,
            &call.app,
            call.all,
            result.is_ok(),
        );
        result
    }

    fn place_list_inner(&self, caller: &str, call: &PlaceList) -> Result<Vec<Listed>, Refusal> {
        if !folders_ok(&call.folders) {
            return Err(Refusal::Invalid);
        }
        let (root, owner) = self.area_root(&call.app)?;
        let rule = self.area_rule(caller, call.all, owner)?;
        walk::owned(&root, rule)?;
        let dir = walk::descend(root, &call.folders, rule)?;
        walk::listing(&dir, rule)
    }

    /// One regular file of a separated area, open for reading only.
    pub fn place_open(&self, caller: &str, call: &PlaceOpen) -> Result<(File, Opened), Refusal> {
        let result = self.place_open_inner(caller, call);
        self.place_note(
            "launcher.place.open",
            caller,
            &call.app,
            call.all,
            result.is_ok(),
        );
        result
    }

    fn place_open_inner(&self, caller: &str, call: &PlaceOpen) -> Result<(File, Opened), Refusal> {
        if !folders_ok(&call.folders) {
            return Err(Refusal::Invalid);
        }
        let (root, owner) = self.area_root(&call.app)?;
        let rule = self.area_rule(caller, call.all, owner)?;
        walk::owned(&root, rule)?;
        let dir = walk::descend(root, &call.folders, rule)?;
        let (file, size) = walk::open_file(&dir, &call.name, rule)?;
        let name = call.name.clone();
        Ok((file, Opened { name, size }))
    }

    /// Logs one access of the broker: who, which area, whether all data, whether it was given.
    pub(crate) fn place_note(
        &self,
        key: &'static str,
        caller: &str,
        app: &str,
        all: bool,
        ok: bool,
    ) {
        self.logger.emit(
            Record::new(if ok { Level::Info } else { Level::Warn }, key)
                .id_or_invalid("caller", caller)
                .id_or_invalid("app", app)
                .flag("all", all)
                .flag("given", ok),
        );
    }
}
