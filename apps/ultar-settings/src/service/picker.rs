//! Choosing a file or a folder for a setting, as a port: Files is started as a picker and
//! says what the person chose (`ultar_bus::messages::filepick`,
//! `docs/integration/file-picker.md`). No page asks for a typed path.

use super::bus::call;
use super::fake::Shared;
use super::{PortError, PortResult};
use std::time::Duration;
use ultar_bus::messages::filepick::{request_uri, Picked, Purpose};
use ultar_bus::messages::launcher::{Role, Start};
use ultar_bus::{Client, TypedSubscription};

const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// Where a picker opens.
pub const START: &str = "files://home/";
/// The Files app as the launcher knows it.
pub const FILES: &str = "files";

/// The picker.
pub trait PickerPort {
    /// Opens Files as a picker for `purpose`; its answer carries `ticket`.
    fn open(&mut self, purpose: Purpose, ticket: &str) -> PortResult<()>;
    /// The answers that arrived since the last call (of any requester: the caller keeps
    /// only its ticket).
    fn picked(&mut self) -> Vec<Picked>;
}

/// The picker over the bus: `launcher.start` and the topic `files.picked`.
pub struct BusPicker {
    client: Client,
    answers: Option<TypedSubscription<Picked>>,
}

impl BusPicker {
    /// A picker on `client`.
    pub fn new(client: &Client) -> BusPicker {
        BusPicker {
            client: client.clone(),
            answers: None,
        }
    }
}

impl PickerPort for BusPicker {
    fn open(&mut self, purpose: Purpose, ticket: &str) -> PortResult<()> {
        // listen before the window exists, so its answer cannot be missed
        if self.answers.is_none() {
            self.answers = self.client.subscribe::<Picked>().ok();
        }
        if self.answers.is_none() {
            return Err(PortError::Unavailable);
        }
        let uri = request_uri(START, purpose, ticket).ok_or(PortError::Failed)?;
        let start = Start {
            app: FILES.to_owned(),
            role: Role::Ui,
            activation_token: None,
            uri: Some(uri),
            new_window: true,
        };
        call(&self.client, &start, CALL_TIMEOUT).map(|_| ())
    }

    fn picked(&mut self) -> Vec<Picked> {
        let mut out = Vec::new();
        if let Some(answers) = &self.answers {
            while let Ok(Some(picked)) = answers.try_recv() {
                out.push(picked);
            }
        }
        out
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
}

impl Default for PickerWorld {
    fn default() -> Self {
        PickerWorld {
            available: true,
            asked: Vec::new(),
            answers: Vec::new(),
        }
    }
}
