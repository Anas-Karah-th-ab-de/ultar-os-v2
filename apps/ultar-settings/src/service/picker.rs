//! Choosing a file or a folder for a setting, as a port: Files is started as a picker and
//! says what the person chose (`ultar_bus::messages::filepick`,
//! `docs/archiv/integration/file-picker.md`). No page asks for a typed path.

use super::fake::Shared;
use super::{PortError, PortResult};
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use ultar_bus::messages::filepick::{Picked, Purpose};
use ultar_bus::messages::launcher::{PickPlace, PICK_CALL_SECONDS};
use ultar_bus::{Client, Text};

/// Where a picker opens.
pub const START: &str = "files://home/";

/// The picker.
pub trait PickerPort {
    /// Opens Files as a picker for `purpose`; its answer carries `ticket`.
    fn open(&mut self, purpose: Purpose, ticket: &str) -> PortResult<()>;
    /// The answers that arrived since the last call (of any requester: the caller keeps
    /// only its ticket).
    fn picked(&mut self) -> Vec<Picked>;
    /// Whether Files could not be opened since the last call (the launcher says so only after
    /// [`PickerPort::open`] came back).
    fn failed(&mut self) -> bool {
        false
    }
    /// The bytes of the chosen file `uri` (`files://<area>/…`), at most `max` (a larger file
    /// is refused). Only below the areas the app was granted, never through a link.
    fn read(&mut self, uri: &str, max: u64) -> PortResult<Vec<u8>>;
}

/// The file could not be opened or read (missing, not granted, not a plain file).
pub const UNREADABLE: &str = "app.settings.users.picture.unreadable";
/// The file is larger than asked.
pub const TOO_LARGE: &str = "app.settings.users.picture.too_large";

/// The picker over the bus: `launcher.pick_place` on a thread of its own (the person may take
/// minutes); only this caller gets the answer.
pub struct BusPicker {
    client: Client,
    answers: (Sender<Option<Picked>>, Receiver<Option<Picked>>),
    failed: bool,
    /// Where the cell binds the granted areas (`ULTAR_AREAS`, `/areas`).
    areas: PathBuf,
}

impl BusPicker {
    /// A picker on `client`.
    pub fn new(client: &Client) -> BusPicker {
        let areas = std::env::var_os("ULTAR_AREAS").map_or_else(|| "/areas".into(), PathBuf::from);
        BusPicker {
            client: client.clone(),
            answers: channel(),
            failed: false,
            areas,
        }
    }
}

impl PickerPort for BusPicker {
    fn open(&mut self, purpose: Purpose, ticket: &str) -> PortResult<()> {
        let call = PickPlace {
            purpose,
            start: START.to_owned(),
        };
        let (client, answers) = (self.client.clone(), self.answers.0.clone());
        let ticket = ticket.to_owned();
        let asking = move || {
            let reply = client.call(&call, Duration::from_secs(PICK_CALL_SECONDS));
            let answer = reply.ok().map(|reply| Picked {
                ticket,
                choice: reply.choice,
                replace: false,
            });
            let _ = answers.send(answer);
        };
        let started = std::thread::Builder::new().name("ultar-pick-place".into());
        started
            .spawn(asking)
            .map(|_| ())
            .map_err(|_| PortError::Unavailable)
    }

    fn picked(&mut self) -> Vec<Picked> {
        let mut out = Vec::new();
        while let Ok(answer) = self.answers.1.try_recv() {
            match answer {
                Some(picked) => out.push(picked),
                None => self.failed = true,
            }
        }
        out
    }

    fn failed(&mut self) -> bool {
        std::mem::take(&mut self.failed)
    }

    fn read(&mut self, uri: &str, max: u64) -> PortResult<Vec<u8>> {
        let unreadable = || PortError::Refused(Text::key(UNREADABLE));
        let place = ultar_place::place_of(uri).ok_or_else(unreadable)?;
        let folder =
            ultar_place::open_folder(&self.areas, &place.folder).map_err(|_| unreadable())?;
        let file = ultar_place::open_file(&folder, &place.name).map_err(|_| unreadable())?;
        let mut bytes = Vec::new();
        file.take(max + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| unreadable())?;
        if bytes.len() as u64 > max {
            return Err(PortError::Refused(Text::key(TOO_LARGE)));
        }
        Ok(bytes)
    }
}

/// The picker of the tests: records what was asked, answers what the test queued.
pub struct FakePicker(pub Shared);

impl PickerPort for FakePicker {
    fn open(&mut self, purpose: Purpose, ticket: &str) -> PortResult<()> {
        let mut world = self.0.borrow_mut();
        if !world.system.picker.available {
            return Err(PortError::Unavailable);
        }
        world.system.picker.asked.push((purpose, ticket.to_owned()));
        Ok(())
    }

    fn picked(&mut self) -> Vec<Picked> {
        std::mem::take(&mut self.0.borrow_mut().system.picker.answers)
    }

    fn read(&mut self, uri: &str, max: u64) -> PortResult<Vec<u8>> {
        let world = self.0.borrow();
        let file = world.system.picker.files.iter().find(|(u, _)| u == uri);
        match file {
            Some((_, bytes)) if bytes.len() as u64 > max => {
                Err(PortError::Refused(Text::key(TOO_LARGE)))
            }
            Some((_, bytes)) => Ok(bytes.clone()),
            None => Err(PortError::Refused(Text::key(UNREADABLE))),
        }
    }
}

/// What the tests' picker knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerWorld {
    /// Files can be started.
    pub available: bool,
    /// Every request: purpose and ticket.
    pub asked: Vec<(Purpose, String)>,
    /// Answers still to deliver.
    pub answers: Vec<Picked>,
    /// The files that can be read: (URI, bytes).
    pub files: Vec<(String, Vec<u8>)>,
}

impl Default for PickerWorld {
    fn default() -> Self {
        PickerWorld {
            available: true,
            asked: Vec::new(),
            answers: Vec::new(),
            files: Vec::new(),
        }
    }
}
