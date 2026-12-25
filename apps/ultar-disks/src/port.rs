//! The drive service as the window sees it; over the bus on a device, a fake in tests.

use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;
use ultar_bus::messages::volumes::{
    Eject, EjectOutcome, Format, FormatOutcome, Mount, MountOutcome, Space, Usage, VolumesState,
};
use ultar_bus::messages::volumes_crypt::{Unlock, UnlockOutcome};
use ultar_bus::messages::volumes_disks::{ChangeDisk, ChangeOutcome, Disk, Disks};
use ultar_bus::{Client, TypedSubscription};

/// How long a call may take (unmounting a drive can take a moment).
const TIMEOUT: Duration = Duration::from_secs(10);
/// How long the disks may take to answer: one that sleeps has to turn first.
const DISKS_TIMEOUT: Duration = Duration::from_secs(30);

/// What the window asks of the drive service.
pub trait Drives {
    /// The mounted and the ejected drives when they changed since the last call.
    fn changed(&mut self) -> Option<VolumesState>;
    /// Asks how full the device's own storage and the drives are; it comes with
    /// [`Drives::usage`].
    fn ask_usage(&mut self);
    /// How full they are, once the service answered; `Some(None)`: it did not.
    fn usage(&mut self) -> Option<Option<Vec<Space>>>;
    /// Ejects a drive: `Some(true)` done, `Some(false)` busy, `None` refused.
    fn eject(&mut self, id: &str) -> Option<bool>;
    /// Mounts an ejected drive again.
    fn mount(&mut self, id: &str) -> MountOutcome;
    /// Opens an encrypted drive: the service asks for its password in the system dialog.
    fn unlock(&mut self, id: &str) -> UnlockOutcome;
    /// Erases a removable drive and gives it a new file system; `true`: started (with a
    /// password: the service asks for it in the system dialog first).
    fn format(&mut self, request: &Format) -> bool;
    /// Asks for the disks as a whole; they come with [`Drives::disks`].
    fn ask_disks(&mut self);
    /// The disks, once the service answered; `Some(None)`: it did not.
    fn disks(&mut self) -> Option<Option<Vec<Disk>>>;
    /// Asks for a change of a disk: the service asks an administrator in the system dialog.
    fn change(&mut self, wish: &ChangeDisk) -> ChangeOutcome;
}

/// An answer that is waited for on a thread of its own: a drive that is slow holds up the
/// service, never the window.
struct Awaited<T>(Option<Receiver<Option<T>>>);

impl<T: Send + 'static> Awaited<T> {
    /// Has `work` ask, unless an answer is still waited for.
    fn ask(&mut self, name: &str, work: impl FnOnce() -> Option<T> + Send + 'static) {
        if self.0.is_some() {
            return;
        }
        let (answer, answered) = channel();
        let thread = std::thread::Builder::new().name(name.into());
        let asked = thread.spawn(move || {
            let _ = answer.send(work());
        });
        self.0 = asked.ok().map(|_| answered);
    }

    /// The answer, once it is there.
    fn take(&mut self) -> Option<Option<T>> {
        let answer = match self.0.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        self.0 = None;
        Some(answer)
    }
}

/// The drive service over the bus.
pub struct BusDrives {
    bus: Client,
    state: Option<TypedSubscription<VolumesState>>,
    spaces: Awaited<Vec<Space>>,
    disks: Awaited<Vec<Disk>>,
}

impl BusDrives {
    /// Follows `volumes.state`.
    pub fn new(bus: Client) -> BusDrives {
        let state = bus.subscribe().ok();
        BusDrives {
            bus,
            state,
            spaces: Awaited(None),
            disks: Awaited(None),
        }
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

    fn ask_usage(&mut self) {
        let bus = self.bus.clone();
        self.spaces.ask("usage", move || {
            let reply = bus.call(&Usage {}, TIMEOUT);
            let told = reply.map_err(|e| eprintln!("ultar-disks: volumes.usage: {e}"));
            told.ok().map(|r| r.places)
        });
    }

    fn usage(&mut self) -> Option<Option<Vec<Space>>> {
        self.spaces.take()
    }

    fn eject(&mut self, id: &str) -> Option<bool> {
        let reply = self.bus.call(&Eject { id: id.to_owned() }, TIMEOUT).ok()?;
        match reply.outcome {
            EjectOutcome::Done => Some(true),
            EjectOutcome::Busy => Some(false),
            EjectOutcome::Unknown | EjectOutcome::Failed => None,
        }
    }

    fn mount(&mut self, id: &str) -> MountOutcome {
        let reply = self.bus.call(&Mount { id: id.to_owned() }, TIMEOUT);
        reply.map_or(MountOutcome::Failed, |r| r.outcome)
    }

    fn unlock(&mut self, id: &str) -> UnlockOutcome {
        let reply = self.bus.call(&Unlock { id: id.to_owned() }, TIMEOUT);
        reply.map_or(UnlockOutcome::Unknown, |r| r.outcome)
    }

    fn format(&mut self, request: &Format) -> bool {
        let reply = self.bus.call(request, TIMEOUT);
        reply.is_ok_and(|r| r.outcome == FormatOutcome::Started)
    }

    fn ask_disks(&mut self) {
        let bus = self.bus.clone();
        self.disks.ask("disks", move || {
            let reply = bus.call(&Disks {}, DISKS_TIMEOUT);
            reply.ok().map(|r| r.disks)
        });
    }

    fn disks(&mut self) -> Option<Option<Vec<Disk>>> {
        self.disks.take()
    }

    fn change(&mut self, wish: &ChangeDisk) -> ChangeOutcome {
        let reply = self.bus.call(wish, TIMEOUT);
        reply.map_or(ChangeOutcome::Unknown, |r| r.outcome)
    }
}

/// The disks of the stand-in service.
#[derive(Default)]
pub struct FakeDisks {
    /// The answer of `disks` from the next `ask_disks` on (`None`: it does not answer).
    pub list: Option<Vec<Disk>>,
    /// They were asked for and not handed out yet.
    waiting: bool,
    /// The answer to `change`; `None`: an administrator is asked.
    pub refuses: Option<ChangeOutcome>,
    /// Every change asked for.
    pub wishes: Vec<ChangeDisk>,
}

/// A drive service for tests and for a window without a bus: answers from its fields and
/// keeps what was asked.
#[derive(Default)]
pub struct Fake {
    /// Drive lists handed out by `changed`, one per call.
    pub states: std::collections::VecDeque<VolumesState>,
    /// The answer of `usage`.
    pub spaces: Option<Vec<Space>>,
    /// It takes its time with that answer.
    pub slow: bool,
    /// How often it was asked for it, and whether it owes one.
    pub measured: (u32, bool),
    /// Drives that answer "busy".
    pub busy: Vec<String>,
    /// Ids ejected.
    pub ejected: Vec<String>,
    /// Drives the kernel refuses to mount.
    pub unmountable: Vec<String>,
    /// Ids mounted again.
    pub mounted: Vec<String>,
    /// Encrypted drives whose password was asked for.
    pub unlocked: Vec<String>,
    /// Every format asked for.
    pub formatted: Vec<Format>,
    /// The disks as a whole.
    pub whole: FakeDisks,
}

impl Drives for Fake {
    fn changed(&mut self) -> Option<VolumesState> {
        self.states.pop_front()
    }

    fn ask_usage(&mut self) {
        self.measured = (self.measured.0 + 1, true);
    }

    fn usage(&mut self) -> Option<Option<Vec<Space>>> {
        let due = !self.slow && std::mem::take(&mut self.measured.1);
        due.then(|| self.spaces.clone())
    }

    fn eject(&mut self, id: &str) -> Option<bool> {
        if self.busy.iter().any(|b| b == id) {
            return Some(false);
        }
        self.ejected.push(id.to_owned());
        Some(true)
    }

    fn mount(&mut self, id: &str) -> MountOutcome {
        if self.unmountable.iter().any(|b| b == id) {
            return MountOutcome::Failed;
        }
        self.mounted.push(id.to_owned());
        MountOutcome::Done
    }

    fn unlock(&mut self, id: &str) -> UnlockOutcome {
        if self.busy.iter().any(|b| b == id) {
            return UnlockOutcome::Busy;
        }
        self.unlocked.push(id.to_owned());
        UnlockOutcome::Asked
    }

    fn format(&mut self, request: &Format) -> bool {
        if self.busy.contains(&request.id) {
            return false;
        }
        self.formatted.push(request.clone());
        true
    }

    fn ask_disks(&mut self) {
        self.whole.waiting = true;
    }

    fn disks(&mut self) -> Option<Option<Vec<Disk>>> {
        let asked = std::mem::take(&mut self.whole.waiting);
        asked.then(|| self.whole.list.clone())
    }

    fn change(&mut self, wish: &ChangeDisk) -> ChangeOutcome {
        self.whole.wishes.push(wish.clone());
        self.whole.refuses.unwrap_or(ChangeOutcome::Asked)
    }
}
