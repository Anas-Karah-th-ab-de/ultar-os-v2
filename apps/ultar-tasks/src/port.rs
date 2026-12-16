//! The task service as the window sees it; over the bus on a device, a fake in tests.

use std::time::Duration;
use ultar_bus::messages::tasks::{
    End, Outcome, ServiceAction, ServiceControl, Services, ServicesReply, Snapshot, SnapshotReply,
};
use ultar_bus::messages::volumes::{Space, Usage};
use ultar_bus::Client;

/// How long a reading may take.
const ASK: Duration = Duration::from_secs(5);
/// How long a service change may take: the administrator types a password in the system
/// dialog first.
const CONFIRM: Duration = Duration::from_secs(70);

/// What the window asks of the task service.
pub trait Tasks {
    /// What runs and how busy the device is (`None`: no answer).
    fn snapshot(&mut self) -> Option<SnapshotReply>;
    /// The services and the apps' background programs (`None`: no answer).
    fn services(&mut self) -> Option<ServicesReply>;
    /// How full the device's storage and the drives are (`None`: no answer).
    fn usage(&mut self) -> Option<Vec<Space>>;
    /// Ends the app process `pid` belongs to.
    fn end(&mut self, pid: u32) -> Outcome;
    /// Starts, stops or restarts a service (`app`: an app's background program). `None`: asked,
    /// the answer comes later through [`Tasks::answered`] (the administrator is asked in the
    /// system dialog meanwhile – the window must not stand still for it).
    fn control(&mut self, action: ServiceAction, name: &str, app: bool) -> Option<Outcome>;
    /// The answer to a control asked earlier, once it is there.
    fn answered(&mut self) -> Option<Outcome>;
}

/// The task service over the bus.
pub struct BusTasks {
    bus: Client,
    /// The answer of a control asked on a helper thread.
    pending: Option<std::sync::mpsc::Receiver<Outcome>>,
}

impl BusTasks {
    /// Asks through `bus`.
    pub fn new(bus: Client) -> BusTasks {
        BusTasks { bus, pending: None }
    }
}

impl Tasks for BusTasks {
    fn snapshot(&mut self) -> Option<SnapshotReply> {
        self.bus.call(&Snapshot {}, ASK).ok()
    }

    fn services(&mut self) -> Option<ServicesReply> {
        self.bus.call(&Services {}, ASK).ok()
    }

    fn usage(&mut self) -> Option<Vec<Space>> {
        self.bus.call(&Usage {}, ASK).ok().map(|r| r.places)
    }

    fn end(&mut self, pid: u32) -> Outcome {
        self.bus
            .call(&End { pid }, ASK)
            .map_or(Outcome::Failed, |r| r.outcome)
    }

    fn control(&mut self, action: ServiceAction, name: &str, app: bool) -> Option<Outcome> {
        if self.pending.is_some() {
            return Some(Outcome::Busy);
        }
        let ask = ServiceControl {
            action,
            name: name.to_owned(),
            app,
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let bus = self.bus.clone();
        let spawned = std::thread::Builder::new()
            .name("tasks-control".into())
            .spawn(move || {
                let outcome = bus
                    .call(&ask, CONFIRM)
                    .map_or(Outcome::Failed, |r| r.outcome);
                let _ = tx.send(outcome);
            });
        if spawned.is_err() {
            return Some(Outcome::Failed);
        }
        self.pending = Some(rx);
        None
    }

    fn answered(&mut self) -> Option<Outcome> {
        let outcome = match self.pending.as_ref()?.try_recv() {
            Ok(outcome) => outcome,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Outcome::Failed,
        };
        self.pending = None;
        Some(outcome)
    }
}

/// A task service for tests and for a window without a bus: answers from its fields and keeps
/// what was asked.
#[derive(Default)]
pub struct Fake {
    /// Answers of `snapshot`, one per call; the last one stays.
    pub snapshots: std::collections::VecDeque<SnapshotReply>,
    /// The answer of `services`.
    pub services: Option<ServicesReply>,
    /// The answer of `usage`.
    pub spaces: Option<Vec<Space>>,
    /// The answer of `end` and `control` (`None`: `Done`).
    pub outcome: Option<Outcome>,
    /// `control` answers later (through `answered`), as over the bus.
    pub later: bool,
    /// The answer `answered` gives once.
    pub pending: Option<Outcome>,
    /// Pids ended.
    pub ended: Vec<u32>,
    /// `(action, name, app)` of every control asked for.
    pub controlled: Vec<(ServiceAction, String, bool)>,
}

impl Tasks for Fake {
    fn snapshot(&mut self) -> Option<SnapshotReply> {
        if self.snapshots.len() > 1 {
            return self.snapshots.pop_front();
        }
        self.snapshots.front().cloned()
    }

    fn services(&mut self) -> Option<ServicesReply> {
        self.services.clone()
    }

    fn usage(&mut self) -> Option<Vec<Space>> {
        self.spaces.clone()
    }

    fn end(&mut self, pid: u32) -> Outcome {
        self.ended.push(pid);
        self.outcome.clone().unwrap_or(Outcome::Done)
    }

    fn control(&mut self, action: ServiceAction, name: &str, app: bool) -> Option<Outcome> {
        self.controlled.push((action, name.to_owned(), app));
        let outcome = self.outcome.clone().unwrap_or(Outcome::Done);
        if self.later {
            self.pending = Some(outcome);
            return None;
        }
        Some(outcome)
    }

    fn answered(&mut self) -> Option<Outcome> {
        self.pending.take()
    }
}
