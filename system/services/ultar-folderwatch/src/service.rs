//! The bus side of the folder watch.

use crate::watch::{allowed, Added, Kept, Watches};
use std::path::PathBuf;
use std::time::Duration;
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::folder_watch::{
    FolderAdded, Unwatch, Unwatched, Watch, Watching, SERVICE,
};
use ultar_bus::messages::session::SessionState;
use ultar_bus::{Call, ErrorCode, IncomingRequest, RawEvent, Topic};
use ultar_service::log::{Level, Record};
use ultar_svckit::person::{forget_removed, own_file, InFront};
use ultar_svckit::store;
use ultar_svckit::{Bus, Service};

/// How often the folders are looked at.
pub const LOOK_EVERY: Duration = Duration::from_secs(5);

/// The folder watch.
pub struct FolderWatch {
    /// The file of the device as a whole, beside which everybody's own lies.
    device: PathBuf,
    /// Where the watches of the person in front are kept (`None`: nowhere).
    file: Option<PathBuf>,
    root: PathBuf,
    watches: Watches,
    /// Whose folders lie below `root`, and whose watches these are (OFFEN-PLAN 1.6).
    front: InFront,
}

impl FolderWatch {
    /// What is watched is kept in `dir`, for each person; only folders below `root` are watched.
    pub fn new(dir: PathBuf, root: PathBuf) -> Self {
        let mut watch = Self {
            device: dir.join("watched"),
            file: None,
            root,
            watches: Watches::default(),
            front: InFront::default(),
        };
        watch.turn();
        watch
    }

    /// Turns to the watches of the person in front. Other files lie in the folders now: the
    /// first look at them only notes what is there.
    fn turn(&mut self) {
        self.file = own_file(&self.device, self.front.user());
        let kept = self.file.as_deref().map(store::load::<Kept>);
        self.watches = Watches::from_kept(kept.and_then(Result::ok).unwrap_or_default());
        let _ = self.watches.look(&self.root);
    }

    fn save(&self, bus: &Bus<'_, Self>) -> bool {
        let file = self.file.as_deref();
        let ok = file.is_some_and(|f| store::save(f, self.watches.kept()).is_ok());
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

    fn subscriptions(&self) -> Vec<&'static str> {
        vec![SessionState::TOPIC, RemovedAccounts::TOPIC]
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn event(&mut self, event: RawEvent, _bus: &Bus<'_, Self>) {
        if forget_removed(self.device.parent(), &event) {
            return;
        }
        if event.decode().is_ok_and(|state| self.front.follow(state)) {
            self.turn();
        }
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
