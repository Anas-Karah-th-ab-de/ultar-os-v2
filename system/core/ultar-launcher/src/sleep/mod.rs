//! Light sleep for apps (docs/archiv/architecture/adr-wecken-und-ruhe.md, section 5): the launcher
//! holds the cell of a program that shows no window and holds nothing, and lets it go on when
//! it is needed again – a window, a request to the app, data on one of its connections.
//!
//! * [`decide`] – the decision alone (grace time, holds, throttle); no files, no clock.
//! * [`group`] – the kernel's files of the cell's group (`cgroup.freeze`, `cgroup.events`,
//!   `ultar.wake`).
//! * [`Nap`] – both together for one instance; [`listen`] – the launcher's side: who reports
//!   what, the kernel's wake event, the timer's turn; [`reports`] – the reports from the bus.
//!
//! **Who sleeps:** only the window (role `ui`) of an app from another system (profile
//! `app.foreign`) – the program the decision record names. System apps, apps of the store and
//! every background service stay awake. **Off as shipped** (`[sleep] enabled = false`). With
//! the switch on, a cell sleeps only while the shell says which apps show a window and the
//! sound server which hold a stream ([`Seen`], taken from the bus in [`reports`]): nothing
//! sleeps on a guess, and while either is not heard nothing sleeps at all.
//!
//! On a kernel without the files, or when holding fails, the cell simply stays awake – the
//! app never sees an error from here.

pub(crate) mod decide;
pub(crate) mod group;
mod listen;
mod reports;
#[cfg(test)]
mod reports_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod wired_tests;

use crate::config::ConfigError;
use crate::instances::Key;
use crate::launcher::Core;
pub use decide::{Hold, Rules};
use decide::{Mind, Signal, Step};
pub(crate) use reports::Reports;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Rest, Role};

/// `grace_s` when the file names none.
const DEFAULT_GRACE_S: u64 = 30;
/// `max_wakes_per_minute` when the file names none.
const DEFAULT_MAX_WAKES: u32 = 6;

/// `[sleep]` of the configuration file as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawSleep {
    enabled: Option<bool>,
    grace_s: Option<u64>,
    max_wakes_per_minute: Option<u32>,
}

impl Rules {
    /// No cell sleeps (also what a file without `[sleep]` means).
    pub const OFF: Self = Self {
        enabled: false,
        grace: Duration::from_secs(DEFAULT_GRACE_S),
        max_wakes: DEFAULT_MAX_WAKES,
    };

    /// Checks `[sleep]`: the grace time is 5 s to 1 h, the wake-ups 1 to 60 a minute.
    pub(crate) fn check(raw: Option<RawSleep>) -> Result<Self, ConfigError> {
        let Some(raw) = raw else {
            return Ok(Self::OFF);
        };
        let grace = raw.grace_s.unwrap_or(DEFAULT_GRACE_S);
        let max_wakes = raw.max_wakes_per_minute.unwrap_or(DEFAULT_MAX_WAKES);
        if !(5..=3600).contains(&grace) {
            return Err(ConfigError::Bound("grace_s"));
        }
        if !(1..=60).contains(&max_wakes) {
            return Err(ConfigError::Bound("max_wakes_per_minute"));
        }
        Ok(Self {
            enabled: raw.enabled.unwrap_or(false),
            grace: Duration::from_secs(grace),
            max_wakes,
        })
    }
}

/// What a report names ([`crate::Launcher::sleep_report`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seen {
    /// The apps that show at least one window that is not minimised.
    Windows,
    /// The apps with an open sound stream (playing or recording).
    Sound,
    /// The apps with a transfer the network service lets finish.
    Transfer,
}

/// What became of a cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Outcome {
    /// Nothing changed.
    Kept,
    /// It is held now.
    Slept,
    /// It goes on.
    Woke,
    /// It goes on and stays awake: it woke too often.
    Throttled,
    /// Holding failed: this cell is not put to sleep any more.
    Off,
    /// Letting it go on failed; tried again at every later signal.
    Stuck,
}

/// The light sleep of one instance: its decision and its group.
#[derive(Debug)]
pub(crate) struct Nap {
    mind: Mind,
    /// The instance's own group, kept only where the cell may sleep and the kernel offers
    /// the files; `None`: this cell never sleeps.
    group: Option<PathBuf>,
    /// The last try to let it go on failed.
    stuck: bool,
}

impl Nap {
    /// An instance that never sleeps.
    pub(crate) fn off() -> Self {
        Self {
            mind: Mind::new(Instant::now()),
            group: None,
            stuck: false,
        }
    }

    /// The light sleep of a cell that starts into the group at `dir`. A group a run before
    /// left held is let go first, for every start; the cell itself sleeps only when it
    /// `may` and the kernel offers the files.
    pub(crate) fn for_cell(dir: Option<&Path>, may: bool, now: Instant) -> Self {
        if let Some(dir) = dir {
            group::release_stale(dir);
        }
        Self {
            mind: Mind::new(now),
            group: dir
                .filter(|dir| may && group::usable(dir))
                .map(Path::to_path_buf),
            stuck: false,
        }
    }

    pub(crate) fn asleep(&self) -> bool {
        self.mind.asleep()
    }

    /// How the cell rests and how often data woke it; `None`: it is never put to sleep.
    pub(crate) fn rest(&self) -> Option<(Rest, u32)> {
        self.group.as_ref().map(|_| self.mind.rest())
    }

    fn thaw(&mut self, dir: &Path, done: Outcome) -> Outcome {
        self.stuck = group::thaw(dir).is_err();
        if self.stuck {
            Outcome::Stuck
        } else {
            done
        }
    }

    /// Takes `signal` and does to the group what the decision says.
    pub(crate) fn feed(
        &mut self,
        signal: Signal,
        now: Instant,
        rules: &Rules,
        gate: bool,
    ) -> Outcome {
        let Some(dir) = self.group.clone() else {
            return Outcome::Kept;
        };
        // the safety net for a missed wake event: the kernel's file says the same
        let missed = signal == Signal::Tick && self.mind.asleep() && group::waits(&dir);
        let signal = if missed { Signal::Data } else { signal };
        match self.mind.feed(signal, now, rules, gate) {
            Step::Keep if self.stuck => self.thaw(&dir, Outcome::Woke),
            Step::Keep => Outcome::Kept,
            Step::Thaw => self.thaw(&dir, Outcome::Woke),
            Step::Throttled => self.thaw(&dir, Outcome::Throttled),
            Step::Freeze if group::freeze(&dir).is_ok() => Outcome::Slept,
            Step::Freeze => {
                // whatever the failed write left behind: the cell must run
                let _ = group::thaw(&dir);
                self.mind.failed();
                self.group = None;
                Outcome::Off
            }
        }
    }

    /// A request goes to the app (start, open, stop, the hard end): it runs before the
    /// request is passed on, so a sleeping app never swallows one.
    pub(crate) fn rouse(&mut self, now: Instant) {
        let _ = self.feed(Signal::Request, now, &Rules::OFF, false);
    }

    /// The instance ended: its group is not left held for the next start.
    pub(crate) fn ended(&mut self) {
        if let Some(dir) = self.group.take() {
            if self.mind.asleep() || self.stuck {
                let _ = group::thaw(&dir);
            }
        }
        *self = Self::off();
    }

    fn due(&self, rules: &Rules) -> Option<Instant> {
        self.group.as_ref().and_then(|_| self.mind.due(rules))
    }
}

/// Which reports arrived at least once ([`Seen::Windows`], [`Seen::Sound`]): both are needed
/// before any cell sleeps.
const HEARD_WINDOWS: u8 = 1;
const HEARD_SOUND: u8 = 2;

/// The launcher's part of the light sleep, behind its lock.
#[derive(Debug)]
pub(crate) struct SleepState {
    pub(crate) rules: Rules,
    heard: u8,
    /// The kernel's wake events are being read (else the timer looks at `ultar.wake`).
    listening: bool,
    /// What the shell said of the windows of each app, whether or not cells sleep.
    pub(crate) windows: crate::windows::Windows,
}

impl SleepState {
    pub(crate) fn new(rules: Rules) -> Self {
        Self {
            rules,
            heard: 0,
            listening: false,
            windows: crate::windows::Windows::default(),
        }
    }

    fn open(&self) -> bool {
        self.rules.enabled
            && self.heard & (HEARD_WINDOWS | HEARD_SOUND) == (HEARD_WINDOWS | HEARD_SOUND)
    }
}

/// A change worth a line in the log.
pub(crate) type Note = (Key, Outcome);

impl Core {
    /// Whether the cell of `key` may be put to sleep at all: the switch is on, it is the
    /// window of an app from another system.
    pub(crate) fn may_sleep(&self, key: &Key) -> bool {
        self.sleep.rules.enabled
            && key.1 == Role::Ui
            && self
                .store
                .state
                .get(&key.0)
                .is_some_and(|e| e.profile == crate::profile::ProfileName::Foreign)
    }

    /// Feeds every instance the signal `pick` names for it. Returns what changed and when a
    /// tick is due next for the light sleep.
    pub(crate) fn sleep_feed(
        &mut self,
        now: Instant,
        pick: impl Fn(&Key, &Nap) -> Option<Signal>,
    ) -> (Vec<Note>, Option<Instant>) {
        let Self {
            instances,
            sleep,
            removing,
            stopping,
            ..
        } = self;
        let open = sleep.open() && !*stopping;
        let (mut notes, mut next) = (Vec::new(), None::<Instant>);
        for (key, i) in instances.iter_mut() {
            let running = i.state == ultar_bus::messages::launcher::InstanceState::Running;
            let gate = open && running && !removing.contains(&key.0);
            if let Some(signal) = pick(key, &i.nap) {
                let outcome = i.nap.feed(signal, now, &sleep.rules, gate);
                if outcome != Outcome::Kept {
                    notes.push((key.clone(), outcome));
                }
            }
            let look = if i.nap.asleep() && !sleep.listening {
                Some(now + listen::WAKE_LOOK)
            } else {
                i.nap.due(&sleep.rules).filter(|_| gate)
            };
            next = match (next, look) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            };
        }
        (notes, next)
    }
}
