//! The file broker and a paired device as places (OFFEN-PLAN 9.5, 9.6c, B34): the port, its
//! fake for tests and its bus side.
//!
//! Files never reaches the data of another app itself: the launcher lists one folder of a
//! separated area or hands over one of its files open (`launcher.place_*`), keeps the person's
//! shares (`launcher.share_*`), and the mesh reads what a paired device shares
//! (`mesh.peer_list`, `mesh.peer_fetch`). "Show all data" and a folder shared with an app from
//! another system wait for an administrator in the system dialog: those two run in the
//! background and their answers come back through [`PlacesPort::poll`].

use super::PortError;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
pub use ultar_bus::messages::launcher::{Area, AreaKind, ItemKind, Listed, Share};
use ultar_bus::Client;

/// An answer that came in the background.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacesEvent {
    /// "Show all data": seconds it stays open (0: refused or cancelled).
    Unlocked(u64),
    /// A share was made (its id) or refused.
    Shared(Result<String, PortError>),
}

/// The file broker and the mesh's read contract.
pub trait PlacesPort {
    /// The separated areas.
    fn areas(&mut self) -> Vec<Area>;
    /// One folder of the area of `app`.
    fn list(&mut self, app: &str, folders: &[String], all: bool) -> Result<Vec<Listed>, PortError>;
    /// One file of the area of `app`, open for reading.
    fn open(
        &mut self,
        app: &str,
        folders: &[String],
        name: &str,
        all: bool,
    ) -> Result<std::fs::File, PortError>;
    /// Asks for "show all data" (answer: [`PlacesEvent::Unlocked`]).
    fn unlock(&mut self);
    /// Ends "show all data".
    fn lock(&mut self);
    /// Shares `place` (`files://` URI) with `target` (answer: [`PlacesEvent::Shared`]).
    fn share(&mut self, place: &str, target: &str);
    /// Every share.
    fn shares(&mut self) -> Vec<Share>;
    /// Ends a share.
    fn unshare(&mut self, id: &str) -> bool;
    /// What the paired `device` shares at `path`.
    fn peer_list(&mut self, device: &str, path: &[String]) -> Result<Vec<Listed>, PortError>;
    /// Fetches one shared file of `device` (it arrives in the folder for received files).
    fn peer_fetch(&mut self, device: &str, path: &[String]) -> bool;
    /// The answers that came since the last call.
    fn poll(&mut self) -> Vec<PlacesEvent>;
}

/// A broker and a mesh of a test: the areas are folders below `root` (`<root>/<app>/…`), what
/// a device shares is listed in `peers`.
#[derive(Debug, Default)]
pub struct FakePlaces {
    /// Where the apps' data lie.
    pub root: PathBuf,
    /// The separated areas.
    pub areas: Vec<Area>,
    /// "Show all data" is open.
    pub all_open: bool,
    /// What [`PlacesPort::unlock`] answers (seconds).
    pub unlock_answer: u64,
    /// The shares.
    pub shares: Vec<Share>,
    /// When a share is made (seconds since 1970).
    pub now: i64,
    /// `(device, path, items)` a device shares.
    pub peers: Vec<(String, Vec<String>, Vec<Listed>)>,
    /// `(device, path)` of every fetch.
    pub fetched: Vec<(String, Vec<String>)>,
    /// Answers still to deliver.
    pub events: Vec<PlacesEvent>,
}

fn listed_of(path: &std::path::Path, all: bool) -> Result<Vec<Listed>, PortError> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(path).map_err(|_| PortError::Refused)? {
        let entry = entry.map_err(|_| PortError::Refused)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') && !all {
            continue;
        }
        let meta = entry.metadata().map_err(|_| PortError::Refused)?;
        let kind = if meta.is_dir() {
            ItemKind::Folder
        } else {
            ItemKind::File
        };
        out.push(Listed {
            name,
            kind,
            size: meta.len(),
            modified: 0,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

impl FakePlaces {
    fn path(&self, app: &str, folders: &[String], all: bool) -> Result<PathBuf, PortError> {
        let hidden = folders.iter().any(|f| f.starts_with('.'));
        if (all && !self.all_open) || (hidden && !all) || !self.areas.iter().any(|a| a.app == app) {
            return Err(PortError::Refused);
        }
        Ok(folders.iter().fold(self.root.join(app), |p, f| p.join(f)))
    }
}

impl PlacesPort for FakePlaces {
    fn areas(&mut self) -> Vec<Area> {
        self.areas.clone()
    }

    fn list(&mut self, app: &str, folders: &[String], all: bool) -> Result<Vec<Listed>, PortError> {
        listed_of(&self.path(app, folders, all)?, all)
    }

    fn open(
        &mut self,
        app: &str,
        folders: &[String],
        name: &str,
        all: bool,
    ) -> Result<std::fs::File, PortError> {
        if name.starts_with('.') && !all {
            return Err(PortError::Refused);
        }
        std::fs::File::open(self.path(app, folders, all)?.join(name))
            .map_err(|_| PortError::Refused)
    }

    fn unlock(&mut self) {
        self.all_open = self.unlock_answer > 0;
        self.events.push(PlacesEvent::Unlocked(self.unlock_answer));
    }

    fn lock(&mut self) {
        self.all_open = false;
    }

    fn share(&mut self, place: &str, target: &str) {
        let id = format!("{:016x}", self.shares.len() + 1);
        let now = self.now;
        let same = |s: &&mut Share| s.place == place && s.target == target;
        // the same once more: the copy is made anew, the share stays one (as the launcher does)
        let id = match self.shares.iter_mut().find(same) {
            Some(known) => {
                known.since = now;
                known.id.clone()
            }
            None => {
                self.shares.push(Share {
                    id: id.clone(),
                    place: place.to_owned(),
                    folder: !place.contains('.'),
                    target: target.to_owned(),
                    since: now,
                });
                id
            }
        };
        self.events.push(PlacesEvent::Shared(Ok(id)));
    }

    fn shares(&mut self) -> Vec<Share> {
        self.shares.clone()
    }

    fn unshare(&mut self, id: &str) -> bool {
        let before = self.shares.len();
        self.shares.retain(|s| s.id != id);
        before != self.shares.len()
    }

    fn peer_list(&mut self, device: &str, path: &[String]) -> Result<Vec<Listed>, PortError> {
        self.peers
            .iter()
            .find(|(d, p, _)| d == device && p.as_slice() == path)
            .map(|(_, _, items)| items.clone())
            .ok_or(PortError::Unavailable)
    }

    fn peer_fetch(&mut self, device: &str, path: &[String]) -> bool {
        self.fetched.push((device.to_owned(), path.to_vec()));
        true
    }

    fn poll(&mut self) -> Vec<PlacesEvent> {
        std::mem::take(&mut self.events)
    }
}

/// The broker and the mesh over the bus.
pub struct BusPlaces {
    bus: Client,
    /// Asks the window for a token for the person's double click.
    buy: Box<dyn FnMut() -> Option<u64>>,
    tx: Sender<PlacesEvent>,
    rx: Receiver<PlacesEvent>,
}

impl BusPlaces {
    /// Over `bus`; what a fetched file opens in comes up with the token `buy` gives (`None`:
    /// refused, it opens inactive).
    pub fn new(bus: Client, buy: impl FnMut() -> Option<u64> + 'static) -> Self {
        let (tx, rx) = channel();
        let buy = Box::new(buy);
        Self { bus, buy, tx, rx }
    }
}

/// How long the system dialog may take (the launcher waits 58 s for it).
const ASK_TIME: Duration = Duration::from_secs(65);

fn port_error(e: &ultar_bus::BusError) -> PortError {
    match e {
        ultar_bus::BusError::Remote(_) => PortError::Refused,
        _ => PortError::Unavailable,
    }
}

impl PlacesPort for BusPlaces {
    fn areas(&mut self) -> Vec<Area> {
        use ultar_bus::messages::launcher::PlaceAreas;
        self.bus
            .call(&PlaceAreas, super::bus::TIMEOUT)
            .map(|r| r.areas)
            .unwrap_or_default()
    }

    fn list(&mut self, app: &str, folders: &[String], all: bool) -> Result<Vec<Listed>, PortError> {
        let call = ultar_bus::messages::launcher::PlaceList {
            app: app.to_owned(),
            folders: folders.to_vec(),
            all,
        };
        let reply = self.bus.call(&call, super::bus::TIMEOUT);
        reply.map(|l| l.items).map_err(|e| port_error(&e))
    }

    fn open(
        &mut self,
        app: &str,
        folders: &[String],
        name: &str,
        all: bool,
    ) -> Result<std::fs::File, PortError> {
        let call = ultar_bus::messages::launcher::PlaceOpen {
            app: app.to_owned(),
            folders: folders.to_vec(),
            name: name.to_owned(),
            all,
        };
        let (_, mut fds) = self
            .bus
            .call_with_fds(&call, &[], super::bus::TIMEOUT)
            .map_err(|e| port_error(&e))?;
        let fd = fds
            .pop()
            .filter(|_| fds.is_empty())
            .ok_or(PortError::Refused)?;
        let file = std::fs::File::from(fd);
        let plain = file.metadata().is_ok_and(|m| m.is_file());
        plain.then_some(file).ok_or(PortError::Refused)
    }

    fn unlock(&mut self) {
        let (bus, tx) = (self.bus.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let call = ultar_bus::messages::launcher::PlaceUnlock;
            let seconds = bus.call(&call, ASK_TIME).map_or(0, |r| r.seconds);
            let _ = tx.send(PlacesEvent::Unlocked(seconds));
        });
    }

    fn lock(&mut self) {
        let call = ultar_bus::messages::launcher::PlaceLock;
        let _ = self.bus.call(&call, super::bus::TIMEOUT);
    }

    fn share(&mut self, place: &str, target: &str) {
        let (bus, tx) = (self.bus.clone(), self.tx.clone());
        let call = ultar_bus::messages::launcher::ShareAdd {
            place: place.to_owned(),
            target: target.to_owned(),
        };
        std::thread::spawn(move || {
            let made = bus.call(&call, ASK_TIME).map(|r| r.id);
            let _ = tx.send(PlacesEvent::Shared(made.map_err(|e| port_error(&e))));
        });
    }

    fn shares(&mut self) -> Vec<Share> {
        let call = ultar_bus::messages::launcher::ShareList;
        self.bus
            .call(&call, super::bus::TIMEOUT)
            .map(|r| r.shares)
            .unwrap_or_default()
    }

    fn unshare(&mut self, id: &str) -> bool {
        let call = ultar_bus::messages::launcher::ShareRemove { id: id.to_owned() };
        self.bus
            .call(&call, super::bus::TIMEOUT)
            .is_ok_and(|r| r.removed)
    }

    fn peer_list(&mut self, device: &str, path: &[String]) -> Result<Vec<Listed>, PortError> {
        use ultar_bus::messages::mesh_browse::{PeerBrowse, BROWSE_WAIT_MS};
        let call = PeerBrowse {
            device: device.to_owned(),
            path: path.to_vec(),
        };
        let reply = self
            .bus
            .call(&call, Duration::from_millis(BROWSE_WAIT_MS))
            .map_err(|e| port_error(&e))?;
        reply
            .ok
            .then_some(reply.listing.items)
            .ok_or(PortError::Unavailable)
    }

    fn peer_fetch(&mut self, device: &str, path: &[String]) -> bool {
        let call = ultar_bus::messages::mesh_browse::PeerFetch {
            device: device.to_owned(),
            path: path.to_vec(),
            activation_token: (self.buy)(),
        };
        self.bus
            .call(&call, super::bus::TIMEOUT)
            .is_ok_and(|r| r.asked)
    }

    fn poll(&mut self) -> Vec<PlacesEvent> {
        self.rx.try_iter().collect()
    }
}
