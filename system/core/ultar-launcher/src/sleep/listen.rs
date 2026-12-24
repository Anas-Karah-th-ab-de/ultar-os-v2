//! The launcher's side of the light sleep: the reports about windows and holds, the kernel's
//! wake event, and the lines in the log.
//!
//! Nothing here waits in a short loop: the wake event is read from the kernel's event socket
//! (a thread that sleeps until one arrives), the grace time ends on the launcher's timer. Only
//! where the event socket cannot be opened the timer looks at `ultar.wake` of the cells that
//! sleep, every [`WAKE_LOOK`].

use super::decide::Signal;
use super::{group, Hold, Note, Outcome, Seen, HEARD_SOUND, HEARD_WINDOWS};
use crate::launcher::{lock, Launcher};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{AppRest, RestsReply, Role};
use ultar_service::log::{Level, Record};
use ultar_sys::uevent::{Uevent, UeventSocket};

/// How often the timer looks at `ultar.wake` of sleeping cells while nobody reads the events.
pub(crate) const WAKE_LOOK: Duration = Duration::from_secs(1);
/// The kernel's event for a held group with data: `change` of this subsystem, `GROUP=<path>`.
const WAKE_SUBSYSTEM: &str = "ultar-group";

/// The mark of a report that was heard.
fn bit(seen: Seen) -> u8 {
    match seen {
        Seen::Windows => HEARD_WINDOWS,
        Seen::Sound => HEARD_SOUND,
        Seen::Transfer => 0,
    }
}

/// The group path of a wake event, if `event` is one.
fn woken_group(event: &Uevent) -> Option<&str> {
    (event.action == "change" && event.subsystem == WAKE_SUBSYSTEM)
        .then(|| event.var("GROUP"))
        .flatten()
}

impl Launcher {
    /// Logs what changed (never with the launcher's lock held).
    pub(crate) fn sleep_notes(&self, notes: Vec<Note>) {
        for (key, outcome) in notes {
            let (level, word) = match outcome {
                Outcome::Kept => continue,
                Outcome::Slept => (Level::Info, "launcher.sleep.asleep"),
                Outcome::Woke => (Level::Info, "launcher.sleep.awake"),
                Outcome::Throttled => (Level::Warn, "launcher.sleep.throttled"),
                Outcome::Off => (Level::Warn, "launcher.sleep.off"),
                Outcome::Stuck => (Level::Error, "launcher.sleep.stuck"),
            };
            self.logger
                .emit(Record::new(level, word).id_or_invalid("app", key.0.as_str()));
        }
    }

    /// Whether cells are put to sleep at all (`[sleep] enabled`).
    pub fn sleep_enabled(&self) -> bool {
        lock(&self.core).sleep.rules.enabled
    }

    /// `launcher.rests`: the running apps that may sleep, and what they do.
    pub fn rests(&self) -> RestsReply {
        let core = lock(&self.core);
        let one = |(key, i): (&crate::instances::Key, &crate::instances::Instance)| {
            let (rest, wakes) = i.nap.rest().filter(|_| i.state.is_active())?;
            let app = key.0.to_string();
            Some(AppRest { app, rest, wakes })
        };
        RestsReply {
            enabled: core.sleep.rules.enabled,
            apps: core.instances.iter().filter_map(one).collect(),
        }
    }

    /// A report: `apps` are **all** apps that `seen` holds for right now – every other app
    /// does not. Reports are whole lists, so a lost one is healed by the next.
    ///
    /// The shell says which apps show a window (`shell.windows`), the sound server which
    /// hold a stream (`audio.streams`); both come in through [`super::reports`]. Until both
    /// were heard, no cell sleeps.
    pub fn sleep_report(&self, seen: Seen, apps: &[String]) {
        let now = Instant::now();
        let mut core = lock(&self.core);
        core.sleep.heard |= bit(seen);
        let (notes, _) = core.sleep_feed(now, |key, _| {
            let named = apps.iter().any(|app| app == key.0.as_str());
            (key.1 == Role::Ui).then_some(match seen {
                Seen::Windows => Signal::Windows(named),
                Seen::Sound => Signal::Hold(Hold::Sound, named),
                Seen::Transfer => Signal::Hold(Hold::Transfer, named),
            })
        });
        drop(core);
        self.sleep_notes(notes);
        // the timer learns the new grace time
        self.wake.notify_all();
    }

    /// The one who reports `seen` ended (the shell, the sound server), and what it said holds
    /// no more: every cell wakes, and none sleeps until the next one reports. What the other
    /// one said stays; it says it again only when it changes.
    pub fn sleep_lost(&self, seen: Seen) {
        let mut core = lock(&self.core);
        core.sleep.heard &= !bit(seen);
        // with a report missing nothing may sleep: a turn of the timer wakes what does
        let (notes, _) = core.sleep_feed(Instant::now(), |_, _| Some(Signal::Tick));
        drop(core);
        self.sleep_notes(notes);
    }

    /// Nothing that was reported counts any more (the bus was lost): every cell wakes and
    /// none sleeps until both reports arrived again.
    pub fn sleep_forget(&self) {
        let mut core = lock(&self.core);
        core.sleep.heard = 0;
        let (notes, _) = core.sleep_feed(Instant::now(), |_, _| Some(Signal::Unknown));
        drop(core);
        self.sleep_notes(notes);
    }

    /// The kernel said that data waits for the held group `group` (its path below the group
    /// root, as in the event). The path only **finds** the instance among the launcher's own;
    /// what is read and written is that instance's group, and only if its `ultar.wake` agrees.
    pub fn sleep_data(&self, group: &str) {
        let wanted = Path::new(group.trim_start_matches('/'));
        let mut core = lock(&self.core);
        let Some(root) = core.config.paths.group_root.clone() else {
            return;
        };
        let (notes, _) = core.sleep_feed(Instant::now(), |_, nap| {
            let dir = nap.group.as_deref().filter(|_| nap.asleep())?;
            (dir.strip_prefix(&root).ok() == Some(wanted) && group::waits(dir))
                .then_some(Signal::Data)
        });
        drop(core);
        self.sleep_notes(notes);
        self.wake.notify_all();
    }

    /// The timer's turn for the light sleep (called with the launcher's lock held): cells
    /// whose grace time passed sleep, a missed wake event is caught. Returns what to log once
    /// the lock is free and when to look again.
    pub(crate) fn sleep_tick(
        core: &mut crate::launcher::Core,
        now: Instant,
    ) -> (Vec<Note>, Option<Instant>) {
        if !core.sleep.rules.enabled {
            return (Vec::new(), None);
        }
        core.sleep_feed(now, |_, _| Some(Signal::Tick))
    }

    /// Reads the kernel's wake events for as long as the process lives (a thread of its own,
    /// asleep until an event arrives). Returns at once where cells are not put to sleep or
    /// the event socket cannot be opened – the timer then looks at the cells that sleep.
    pub fn run_wake_listener(self: &Arc<Self>) {
        if !self.sleep_enabled() {
            return;
        }
        let Ok(socket) = UeventSocket::open() else {
            return;
        };
        lock(&self.core).sleep.listening = true;
        while let Ok(event) = socket.next(None) {
            if let Some(group) = event.as_ref().and_then(woken_group) {
                self.sleep_data(group);
            }
        }
        lock(&self.core).sleep.listening = false;
        self.wake.notify_all();
    }

    /// Starts [`Launcher::run_wake_listener`] on a thread of its own where cells are put to
    /// sleep. Without the thread the timer looks at the sleeping cells instead.
    pub fn listen_for_wakes(self: &Arc<Self>) {
        if self.sleep_enabled() {
            let launcher = Arc::clone(self);
            let _ = std::thread::Builder::new()
                .name("ultar-launcher-wake".into())
                .spawn(move || launcher.run_wake_listener());
        }
    }
}

#[cfg(test)]
pub(crate) fn is_wake_event(message: &[u8]) -> Option<String> {
    Uevent::parse(message)
        .as_ref()
        .and_then(woken_group)
        .map(str::to_owned)
}
