//! A start that meets a program which closed its last window but has not ended: the launcher
//! answers „running already“ and nothing would open. That is a program that is still ending
//! or hangs while it ends – not one that is still starting, as only apps whose last window
//! went away count ([`crate::shell::Shell::closed_apps`]). The shell looks again after
//! [`LOOK_AGAIN_MS`]; with still no window it asks the launcher to end that program (after its
//! grace time by force) and starts the app anew, at most [`MAX_TRIES`] times.
//!
//! Every start that opens nothing is written to standard error (`ultar-desktop: launch …`;
//! init hands the line to the log service), so a gate that sees no window can tell why.

use super::DesktopApp;
use crate::ports::LauncherPort;
use crate::shell::Opening;

/// How long a program that closed its window may take to end before the shell steps in.
pub const LOOK_AGAIN_MS: u64 = 1_000;
/// Starts tried while the old program still runs, one a second. The launcher ends a program
/// in steps after `launcher.stop`: a request, after its grace time (`stop_grace_ms`, 3 s as
/// shipped) a harder one, after another grace time the kill – 6 s after the stop, the program
/// is reaped later still on a slow machine. One that still brings a file back into the person's
/// gets a minute before the first of these steps (`ultar-launcher`, `instances/stop.rs`). The
/// tries cover that with room to spare (8 ended right at the kill: the start was given up just
/// before it could work).
pub const MAX_TRIES: u8 = 76;

/// The starts the desktop has not finished.
#[derive(Default)]
pub struct Starts {
    /// The app start that waits for its time: app, how it opens, when.
    pub pending: Option<(String, Opening, u64)>,
    /// A start that waits for the app's old program to end.
    pub stale: Option<Stale>,
}

/// A start that waits for the old program to end.
pub struct Stale {
    app: String,
    open: Opening,
    due: u64,
    tries: u8,
    stopped: bool,
}

/// What the launcher's answer to a start means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// A program was started.
    Started,
    /// The app runs and has not closed a window: nothing to do (it shows one, or starts).
    Running,
    /// The app's old program still ends: looked at again in [`LOOK_AGAIN_MS`].
    LookAgain,
    /// The old program did not end within [`MAX_TRIES`]: nothing opens.
    GaveUp,
}

impl Starts {
    /// The launcher answered a start of `app` at `now`: `already` when nothing was started,
    /// `closed` when the app's last window went away and it shows none since.
    pub fn answered(
        &mut self,
        (app, open): (&str, &Opening),
        already: bool,
        closed: bool,
        now: u64,
    ) -> Answer {
        // only this app's waiting start is used up; another app's goes on waiting
        let tries = match self.stale.take() {
            Some(s) if s.app == app => Some((s.tries, s.stopped)),
            other => {
                self.stale = other;
                None
            }
        };
        if !already {
            return Answer::Started;
        }
        if !closed {
            return Answer::Running;
        }
        let (tries, stopped) = tries.unwrap_or((0, false));
        if tries >= MAX_TRIES {
            return Answer::GaveUp;
        }
        self.stale = Some(Stale {
            app: app.to_owned(),
            open: open.clone(),
            due: now + LOOK_AGAIN_MS,
            tries: tries + 1,
            stopped,
        });
        Answer::LookAgain
    }

    /// The waiting start whose time came at `now`, made the pending one: its app, and whether
    /// its old program is to be asked to end first. `None` while it is not due, while a click's
    /// start waits (it goes first and is never replaced), and when the app shows a window
    /// after all (`closed` says no more).
    pub fn due(&mut self, now: u64, closed: impl Fn(&str) -> bool) -> Option<(String, bool)> {
        if self.pending.is_some() || !self.stale.as_ref().is_some_and(|s| now >= s.due) {
            return None;
        }
        let mut stale = self.stale.take()?;
        if !closed(&stale.app) {
            // it showed a window after all
            return None;
        }
        let stop = !stale.stopped;
        stale.stopped = true;
        self.pending = Some((stale.app.clone(), stale.open.clone(), now));
        let app = stale.app.clone();
        self.stale = Some(stale);
        Some((app, stop))
    }
}

impl DesktopApp {
    /// The launcher answered a start of `app`: `already` when nothing was started.
    pub(super) fn started(&mut self, app: &str, open: &Opening, already: bool) {
        self.shell.d.presence.launcher = true;
        let closed = self.shell.closed_apps.iter().any(|a| a == app);
        match self
            .starts
            .answered((app, open), already, closed, self.now_ms())
        {
            Answer::Started => self.shell.closed_apps.retain(|a| a != app),
            Answer::Running => eprintln!("ultar-desktop: launch {app}: running already"),
            Answer::LookAgain => {}
            Answer::GaveUp => eprintln!(
                "ultar-desktop: launch {app}: the old program did not end after {MAX_TRIES} tries, given up"
            ),
        }
    }

    /// Time passed: a program that still shows no window is ended once, and the start is
    /// asked again.
    pub(super) fn relaunch_due(&mut self) -> Result<(), super::AppError> {
        let now = self.now_ms();
        let closed = &self.shell.closed_apps;
        let Some((app, stop)) = self.starts.due(now, |a| closed.iter().any(|c| c == a)) else {
            return Ok(());
        };
        if stop {
            if let Some(link) = &self.link {
                if let Err(e) = link.ports.stop(&app) {
                    eprintln!("ultar-desktop: launch {app}: stopping the old program: {e}");
                }
            }
        }
        self.launch_due(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The launcher's steps after `launcher.stop` (shipped grace 3 s): request, harder request
    /// after 3 s, kill after another 3 s; reaped a moment later on a slow machine.
    const KILLED_AFTER_STOP_MS: u64 = 2 * 3_000 + 1_500;
    /// The same for a program that saved a large file until the launcher's patience ended.
    const SAVED_FOR_A_MINUTE_MS: u64 = 60_000 + 3_000 + 1_500;

    fn open() -> Opening {
        Opening::start()
    }

    #[test]
    fn a_program_that_needs_the_launchers_hard_stop_is_still_started_anew() {
        started_anew(KILLED_AFTER_STOP_MS);
    }

    #[test]
    fn a_program_that_still_saves_is_started_anew_when_it_is_done() {
        started_anew(SAVED_FOR_A_MINUTE_MS);
    }

    /// The old program ends `after` the launcher was asked to end it.
    fn started_anew(after: u64) {
        let mut starts = Starts::default();
        let mut now = 0;
        let mut stopped_at = None;
        let mut answer = starts.answered(("settings", &open()), true, true, now);
        while answer == Answer::LookAgain {
            now += LOOK_AGAIN_MS + 20; // one turn of the loop late
            let (app, stop) = starts.due(now, |_| true).expect("due");
            assert_eq!(app, "settings");
            if stop {
                stopped_at = Some(now);
            }
            starts.pending = None; // launch_due took it
            let ended = stopped_at.is_some_and(|at| now >= at + after);
            answer = starts.answered(("settings", &open()), !ended, true, now);
        }
        assert_eq!(answer, Answer::Started, "given up at {now} ms");
    }

    #[test]
    fn a_start_made_again_keeps_the_sign_of_its_click() {
        let mut starts = Starts::default();
        let signed = Opening {
            token: Some(7),
            ..open()
        };
        starts.answered(("settings", &signed), true, true, 0);
        assert!(starts.due(LOOK_AGAIN_MS, |_| true).is_some());
        assert_eq!(starts.pending.map(|p| p.1.token), Some(Some(7)));
    }

    #[test]
    fn a_program_that_never_ends_is_given_up() {
        let mut starts = Starts::default();
        let mut now = 0;
        let mut answer = starts.answered(("a", &open()), true, true, now);
        let mut stops = 0;
        while answer == Answer::LookAgain {
            now += LOOK_AGAIN_MS;
            let (_, stop) = starts.due(now, |_| true).expect("due");
            stops += usize::from(stop);
            starts.pending = None;
            answer = starts.answered(("a", &open()), true, true, now);
        }
        assert_eq!(answer, Answer::GaveUp);
        assert_eq!(stops, 1, "one stop, then only starts");
        assert!(starts.stale.is_none());
    }

    #[test]
    fn a_click_that_waits_for_its_token_is_not_replaced_by_a_relaunch() {
        let mut starts = Starts::default();
        assert_eq!(
            starts.answered(("settings", &open()), true, true, 0),
            Answer::LookAgain
        );
        // the person clicks the browser just before the settings' look again
        starts.pending = Some(("browser".into(), open(), LOOK_AGAIN_MS + 300));
        assert!(starts.due(LOOK_AGAIN_MS, |_| true).is_none());
        assert_eq!(
            starts.pending.as_ref().map(|p| p.0.as_str()),
            Some("browser")
        );
        // once the click's start went out, the relaunch follows
        starts.pending = None;
        assert_eq!(
            starts.due(LOOK_AGAIN_MS + 400, |_| true).map(|d| d.0),
            Some("settings".into())
        );
    }

    #[test]
    fn another_apps_start_leaves_the_waiting_relaunch_alone() {
        let mut starts = Starts::default();
        starts.answered(("settings", &open()), true, true, 0);
        assert_eq!(
            starts.answered(("files", &open()), false, false, 10),
            Answer::Started
        );
        assert_eq!(
            starts.due(LOOK_AGAIN_MS, |_| true).map(|d| d.0),
            Some("settings".into())
        );
    }

    #[test]
    fn an_app_that_shows_a_window_again_needs_no_relaunch() {
        let mut starts = Starts::default();
        starts.answered(("a", &open()), true, true, 0);
        assert!(starts.due(LOOK_AGAIN_MS, |_| false).is_none());
        assert!(starts.stale.is_none());
        // a running app without a closed window: nothing waits
        assert_eq!(
            starts.answered(("b", &open()), true, false, 0),
            Answer::Running
        );
        assert!(starts.stale.is_none());
    }
}
