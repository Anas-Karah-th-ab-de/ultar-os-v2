//! When a cell sleeps and when it wakes: the decision alone, without files, clocks or locks.
//!
//! One [`Mind`] per running instance. It is fed what happened ([`Signal`]) and answers what to
//! do with the cell ([`Step`]). The rules, in the order they win:
//!
//! 1. A cell sleeps only when it is **armed**: it showed a window and that window went away.
//!    A cell that never showed one (still starting up, or started for the background) stays
//!    awake – nothing is assumed about a program nobody has seen yet.
//! 2. A request to the app (start, open, stop), a window that is shown, something it holds
//!    (sound, a transfer) wake it at once. A request also disarms it: it sleeps again only after
//!    its window was shown and went away once more.
//! 3. Data on one of its connections wakes it and the grace time starts again. More than
//!    [`Rules::max_wakes`] such wake-ups within [`WAKE_WINDOW`] **throttle** it: it then stays
//!    *awake* until the person uses it again. Staying awake costs power; staying asleep would
//!    lose the call or the message the data announces – so the limit ends the back and forth,
//!    never the program's work.
//! 4. Without the caller's `gate` (the feature is off, a signal source was never heard, the
//!    instance is not simply running) nothing sleeps and whatever sleeps wakes.

use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::Rest;

/// Wake-ups by data are counted over this time.
pub(crate) const WAKE_WINDOW: Duration = Duration::from_secs(60);

/// The bounds of the light sleep (`[sleep]` in the launcher's configuration).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rules {
    /// Whether cells are put to sleep at all (shipped: no).
    pub enabled: bool,
    /// How long a cell stays awake after its last window went away, after something it held
    /// ended and after a wake-up by data.
    pub grace: Duration,
    /// Wake-ups by data within [`WAKE_WINDOW`] a cell may cause before it is throttled.
    pub max_wakes: u32,
}

/// What a cell can hold besides a window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hold {
    /// An open sound stream: playing or recording.
    Sound = 1,
    /// A transfer the network service promised to let finish.
    Transfer = 2,
}

/// What happened to a cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Signal {
    /// The app shows a window (`true`) or none (`false`).
    Windows(bool),
    /// The app began (`true`) or stopped holding something.
    Hold(Hold, bool),
    /// A request goes to the app: start, open, stop.
    Request,
    /// Data waits on a connection of the sleeping cell (the kernel said so).
    Data,
    /// The sources of the signals are gone: nothing is known about the app any more.
    Unknown,
    /// Time passed.
    Tick,
}

/// What to do with the cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    /// Nothing.
    Keep,
    /// Hold the cell.
    Freeze,
    /// Let the cell go on.
    Thaw,
    /// Let the cell go on; it woke too often and stays awake until it is used again.
    Throttled,
}

/// The sleep state of one instance.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Mind {
    /// Whether the app shows a window; `None`: nobody said.
    windows: Option<bool>,
    /// It showed a window and the window went away (rule 1).
    armed: bool,
    /// The [`Hold`]s it has, as bits.
    holds: u8,
    asleep: bool,
    /// Since when nothing keeps it awake.
    since: Instant,
    /// The wake-ups by data within the last [`WAKE_WINDOW`].
    wakes: Vec<Instant>,
    /// All wake-ups by data since it began.
    woken: u32,
    /// It was throttled and its window was not shown since.
    throttled: bool,
}

impl Mind {
    /// A cell that began at `now`: awake, nothing known.
    pub(crate) fn new(now: Instant) -> Self {
        Self {
            windows: None,
            armed: false,
            holds: 0,
            asleep: false,
            since: now,
            wakes: Vec::new(),
            woken: 0,
            throttled: false,
        }
    }

    /// How it rests, and how often data woke it (`launcher.rests`).
    pub(crate) fn rest(&self) -> (Rest, u32) {
        let rest = match (self.asleep, self.throttled) {
            (true, _) => Rest::Asleep,
            (false, true) => Rest::Throttled,
            (false, false) => Rest::Awake,
        };
        (rest, self.woken)
    }

    /// Whether the cell is held right now.
    pub(crate) fn asleep(&self) -> bool {
        self.asleep
    }

    /// The cell could not be held: it is awake and stays so.
    pub(crate) fn failed(&mut self) {
        self.asleep = false;
        self.armed = false;
    }

    fn wake(&mut self, now: Instant) -> Step {
        if !self.asleep {
            return Step::Keep;
        }
        self.asleep = false;
        self.since = now;
        Step::Thaw
    }

    fn data(&mut self, now: Instant, rules: &Rules) -> Step {
        if !self.asleep {
            return Step::Keep;
        }
        self.wake(now);
        self.woken = self.woken.saturating_add(1);
        self.wakes
            .retain(|at| now.saturating_duration_since(*at) < WAKE_WINDOW);
        self.wakes.push(now);
        if self.wakes.len() > rules.max_wakes as usize {
            self.armed = false;
            self.throttled = true;
            self.wakes.clear();
            return Step::Throttled;
        }
        Step::Thaw
    }

    fn windows(&mut self, shown: bool, now: Instant) -> Step {
        let before = self.windows.replace(shown);
        if shown {
            // the person uses it: whatever it did before is forgiven
            self.armed = false;
            self.throttled = false;
            self.wakes.clear();
            return self.wake(now);
        }
        if before == Some(true) {
            self.armed = true;
            self.since = now;
        }
        Step::Keep
    }

    fn hold(&mut self, hold: Hold, on: bool, now: Instant) -> Step {
        let bit = hold as u8;
        if on {
            self.holds |= bit;
            return self.wake(now);
        }
        if self.holds & bit != 0 {
            self.holds &= !bit;
            self.since = now;
        }
        Step::Keep
    }

    /// Whether only time is missing for the cell to sleep.
    fn waits_for_time(&self) -> bool {
        !self.asleep && self.armed && self.windows == Some(false) && self.holds == 0
    }

    /// When a [`Signal::Tick`] may put the cell to sleep; `None`: no tick will.
    pub(crate) fn due(&self, rules: &Rules) -> Option<Instant> {
        self.waits_for_time().then(|| self.since + rules.grace)
    }

    /// Takes `signal` at `now`. `gate`: whether this cell may sleep at all right now (rule 4).
    pub(crate) fn feed(&mut self, signal: Signal, now: Instant, rules: &Rules, gate: bool) -> Step {
        let step = match signal {
            Signal::Windows(shown) => self.windows(shown, now),
            Signal::Hold(hold, on) => self.hold(hold, on, now),
            Signal::Request => {
                self.armed = false;
                self.wake(now)
            }
            Signal::Data => self.data(now, rules),
            Signal::Unknown => {
                self.windows = None;
                self.armed = false;
                self.holds = 0;
                self.wake(now)
            }
            Signal::Tick => Step::Keep,
        };
        if step != Step::Keep {
            return step;
        }
        if !gate {
            return self.wake(now);
        }
        if self.due(rules).is_some_and(|at| at <= now) {
            self.asleep = true;
            return Step::Freeze;
        }
        Step::Keep
    }
}
