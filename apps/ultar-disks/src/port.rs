//! The drive service as the window sees it; over the bus on a device, a fake in tests.

use std::time::Duration;
use ultar_bus::messages::volumes::{
    Eject, EjectOutcome, FileSystem, Format, FormatOutcome, Mount, MountOutcome, Space, Usage,
    VolumesState,
};
use ultar_bus::{Client, TypedSubscription};

/// How long a call may take (unmounting a drive can take a moment).
const TIMEOUT: Duration = Duration::from_secs(10);

/// What the window asks of the drive service.
pub trait Drives {
    /// The mounted and the ejected drives when they changed since the last call.
    fn changed(&mut self) -> Option<VolumesState>;
    /// How full the device's own storage and the drives are (`None`: no answer).
    fn usage(&mut self) -> Option<Vec<Space>>;
    /// Ejects a drive: `Some(true)` done, `Some(false)` busy, `None` refused.
    fn eject(&mut self, id: &str) -> Option<bool>;
    /// Mounts an ejected drive again; `true`: done.
    fn mount(&mut self, id: &str) -> bool;
    /// Erases a removable drive and gives it the file system `fs` named `name`; `true`:
    /// started.
    fn format(&mut self, id: &str, name: &str, wipe: bool, fs: FileSystem) -> bool;
}

/// The drive service over the bus.
pub struct BusDrives {
    bus: Client,
    state: Option<TypedSubscription<VolumesState>>,
}

impl BusDrives {
    /// Follows `volumes.state`.
    pub fn new(bus: Client) -> BusDrives {
        let state = bus.subscribe().ok();
        BusDrives { bus, state }
    }
}

impl Drives for BusDrives {
    fn changed(&mut self) -> Option<VolumesState> {
        let sub = self.state.as_ref()?;
        let mut last = None;
        while let Ok(Some(state)) = sub.try_recv() {
            last = Some(state);
        }
        last
    }

    fn usage(&mut self) -> Option<Vec<Space>> {
        self.bus.call(&Usage {}, TIMEOUT).ok().map(|r| r.places)
    }

    fn eject(&mut self, id: &str) -> Option<bool> {
        let reply = self.bus.call(&Eject { id: id.to_owned() }, TIMEOUT).ok()?;
        match reply.outcome {
            EjectOutcome::Done => Some(true),
            EjectOutcome::Busy => Some(false),
            EjectOutcome::Unknown | EjectOutcome::Failed => None,
        }
    }

    fn mount(&mut self, id: &str) -> bool {
        let reply = self.bus.call(&Mount { id: id.to_owned() }, TIMEOUT);
        reply.is_ok_and(|r| r.outcome == MountOutcome::Done)
    }

    fn format(&mut self, id: &str, name: &str, wipe: bool, fs: FileSystem) -> bool {
        let ask = Format {
            id: id.to_owned(),
            label: name.to_owned(),
            wipe,
            fs,
        };
        let reply = self.bus.call(&ask, TIMEOUT);
        reply.is_ok_and(|r| r.outcome == FormatOutcome::Started)
    }
}

/// A drive service for tests and for a window without a bus: answers from its fields and
/// keeps what was asked.
#[derive(Default)]
pub struct Fake {
    /// Drive lists handed out by `changed`, one per call.
    pub states: std::collections::VecDeque<VolumesState>,
    /// The answer of `usage`.
    pub spaces: Option<Vec<Space>>,
    /// Drives that answer "busy".
    pub busy: Vec<String>,
    /// Ids ejected.
    pub ejected: Vec<String>,
    /// Drives the kernel refuses to mount.
    pub unmountable: Vec<String>,
    /// Ids mounted again.
    pub mounted: Vec<String>,
    /// `(id, name, wipe, file system)` of every format asked for.
    pub formatted: Vec<(String, String, bool, FileSystem)>,
}

impl Drives for Fake {
    fn changed(&mut self) -> Option<VolumesState> {
        self.states.pop_front()
    }

    fn usage(&mut self) -> Option<Vec<Space>> {
        self.spaces.clone()
    }

    fn eject(&mut self, id: &str) -> Option<bool> {
        if self.busy.iter().any(|b| b == id) {
            return Some(false);
        }
        self.ejected.push(id.to_owned());
        Some(true)
    }

    fn mount(&mut self, id: &str) -> bool {
        if self.unmountable.iter().any(|b| b == id) {
            return false;
        }
        self.mounted.push(id.to_owned());
        true
    }

    fn format(&mut self, id: &str, name: &str, wipe: bool, fs: FileSystem) -> bool {
        if self.busy.iter().any(|b| b == id) {
            return false;
        }
        self.formatted
            .push((id.to_owned(), name.to_owned(), wipe, fs));
        true
    }
}
