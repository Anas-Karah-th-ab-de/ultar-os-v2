//! The cache folder of an app (OFFEN-PLAN 2.6a (1)): `.cache` in its data directory, named to the
//! app as `XDG_CACHE_HOME`. What lies there the app can make again, so the launcher may empty it
//! when the device has no room (`launcher.cache_items`, `launcher.cache_free`); everything beside
//! it is the app's data and never touched.
//!
//! The app makes the folder itself, in a directory only it can write to. The launcher never
//! creates anything there and trusts nothing: a `.cache` that is a link, a file or lies on another
//! file system is no cache, folders are opened one by one without following a link
//! ([`crate::free`]), and nothing is removed while a window or the service of the app runs.

use crate::appid::AppId;
use crate::error::LaunchError;
use crate::free::{Removal, Root, MAX_REMOVED};
use crate::launcher::{app_id, lock, Launcher};
use crate::size::{measure, Limits, Roots, LIST_TIME};
use std::path::Path;
use std::time::Instant;
use ultar_bus::messages::launcher::{
    CacheFree, CacheItem, CacheItems, CacheItemsReply, FreeReply, MAX_FREE_ITEMS,
};
use ultar_bus::{BusError, ErrorCode, IncomingRequest};
use ultar_service::log::{Level, Record};

/// The folder, below the app's data directory.
pub const FOLDER: &str = ".cache";
/// The variable that names it to the app (the convention programs from other systems follow too).
pub const CACHE_ENV: &str = "XDG_CACHE_HOME";

/// The variable for an app whose data directory is `home`.
pub(crate) fn variable(home: &str) -> (String, String) {
    (CACHE_ENV.to_owned(), format!("{home}/{FOLDER}"))
}

/// The bytes in the cache of the app below `data_root`; `None`: it has none.
fn held(data_root: &Path, id: &AppId, deadline: Instant) -> Option<Option<u64>> {
    let root = Root::open(&data_root.join(id.as_str()))?;
    if !root.holds_dir(FOLDER) {
        return None;
    }
    let roots = Roots {
        program: data_root.join(id.as_str()).join(FOLDER),
        data: Vec::new(),
    };
    let in_time = Instant::now() < deadline;
    Some(in_time.then(|| measure(&roots, Limits::APP)).flatten())
}

impl Launcher {
    /// The caches of the apps this launcher knows that do not run now, with their bytes; empty ones are
    /// left out.
    pub fn cache_items(&self) -> CacheItemsReply {
        let (data_root, resting) = {
            let core = lock(&self.core);
            let resting: Vec<AppId> = core
                .store
                .state
                .apps()
                .map(|(id, _)| id.clone())
                .filter(|id| !core.live(id))
                .collect();
            (core.config.paths.data_root.clone(), resting)
        };
        let deadline = Instant::now() + LIST_TIME;
        let items = resting.into_iter().filter_map(|id| {
            let bytes = held(&data_root, &id, deadline)?;
            (bytes != Some(0)).then(|| CacheItem {
                app: id.to_string(),
                bytes,
            })
        });
        CacheItemsReply {
            items: items.take(MAX_FREE_ITEMS).collect(),
        }
    }

    /// The data directory of `app` when it is installed, does not run now and has a cache.
    pub(crate) fn resting_data(&self, app: &str) -> Option<Root> {
        let id = app_id(app).ok()?;
        let data_root = {
            let core = lock(&self.core);
            let rests = core.store.state.get(&id).is_some() && !core.live(&id);
            rests.then(|| core.config.paths.data_root.clone())?
        };
        Root::open(&data_root.join(id.as_str())).filter(|root| root.holds_dir(FOLDER))
    }

    /// Empties the caches of `apps`; an app that runs, is not installed or has none is passed
    /// over. Too many or an invalid app id frees nothing.
    pub fn cache_free(&self, apps: &[String]) -> Result<FreeReply, LaunchError> {
        if apps.len() > MAX_FREE_ITEMS {
            return Err(LaunchError::Invalid);
        }
        let apps: Vec<AppId> = apps
            .iter()
            .map(|app| app_id(app))
            .collect::<Result<_, _>>()?;
        let mut reply = FreeReply::default();
        for id in &apps {
            let Some(root) = self.resting_data(id.as_str()) else {
                continue;
            };
            let mut removal = Removal::within(&root, MAX_REMOVED);
            reply.removed += u32::from(removal.named(&root, FOLDER));
            reply.freed = reply.freed.saturating_add(removal.bytes());
        }
        self.logger.emit(
            Record::new(Level::Info, "launcher.caches_freed")
                .count("items", u64::from(reply.removed))
                .count("bytes", reply.freed),
        );
        Ok(reply)
    }
}

/// Answers `cache_items` and `cache_free`.
pub(crate) fn answer(request: IncomingRequest, launcher: &Launcher) -> Result<(), BusError> {
    match request.method() {
        "cache_items" => request.respond::<CacheItems>(|_| Ok(launcher.cache_items())),
        "cache_free" => request.respond::<CacheFree>(|free| {
            let freed = launcher.cache_free(&free.apps);
            freed.map_err(|e| ErrorCode::Service(e.code()))
        }),
        _ => request.fail(ErrorCode::UnknownMethod),
    }
}
