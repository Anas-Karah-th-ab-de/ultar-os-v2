//! The bus side of the folder watch.

use crate::watch::{allowed, Added, Kept, Watches};
use std::path::PathBuf;
use std::time::Duration;
use ultar_bus::messages::folder_watch::{
    FolderAdded, Unwatch, Unwatched, Watch, Watching, SERVICE,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_service::log::{Level, Record};
use ultar_svckit::store::{self, StoreError};
use ultar_svckit::{Bus, Service};

/// How often the folders are looked at.
pub const LOOK_EVERY: Duration = Duration::from_secs(5);

/// The folder watch.
pub struct FolderWatch {
    file: PathBuf,
    root: PathBuf,
    watches: Watches,
}

impl FolderWatch {
    /// What is watched is kept in `dir`; only folders below `root` are watched.
    pub fn new(dir: PathBuf, root: PathBuf) -> Self {
        let file = dir.join("watched");
        let kept = match store::load::<Kept>(&file) {
            Ok(kept) => kept,
            Err(StoreError::Missing) | Err(_) => Kept::default(),
        };
        Self {
            file,
            root,
            watches: Watches::from_kept(kept),
        }
    }

    fn save(&self, bus: &Bus<'_, Self>) -> bool {
        let ok = store::save(&self.file, self.watches.kept()).is_ok();
        if !ok {
            bus.log(Record::new(Level::Error, "folderwatch.not_kept"));
        }
        ok
    }

    fn watch(&mut self, w: &Watch, bus: &Bus<'_, Self>) -> Watching {
        let Some(path) = allowed(&w.path, &self.root) else {
            bus.log(Record::new(Level::Notice, "folderwatch.refused"));
            return Watching::NotAllowed;
        };
        match self.watches.watch(path) {
            Added::Id(id) => {
                self.save(bus);
                Watching::Id(id)
            }
            Added::TooMany => Watching::TooMany,
        }
    }
}

impl Service for FolderWatch {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn tick_every(&self) -> Option<Duration> {
        Some(LOOK_EVERY)
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {
        // the first look only notes what is there
        let _ = self.watches.look(&self.root);
    }

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let m = request.method();
        if m == Watch::METHOD {
            match request.decode::<Watch>() {
                Ok(w) => {
                    let reply = self.watch(&w, bus);
                    let _ = request.reply(&reply);
                }
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            }
        } else if m == Unwatch::METHOD {
            match request.decode::<Unwatch>() {
                Ok(u) => {
                    let ok = self.watches.unwatch(&u.id) && self.save(bus);
                    let _ = request.reply(&Unwatched { ok });
                }
                Err(_) => {
                    let _ = request.fail(ErrorCode::BadPayload);
                }
            }
        } else {
            let _ = request.fail(ErrorCode::UnknownMethod);
        }
    }

    fn tick(&mut self, bus: &Bus<'_, Self>) {
        for id in self.watches.look(&self.root) {
            bus.publish(&FolderAdded { id });
        }
    }
}
