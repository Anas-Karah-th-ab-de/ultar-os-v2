//! A start that meets a program which closed its last window but has not ended: the launcher
//! answers „running already“ and nothing would open. That is a program that is still ending
//! or hangs while it ends – not one that is still starting, as only apps whose last window
//! went away count ([`crate::shell::Shell::closed_apps`]). The shell looks again after
//! [`LOOK_AGAIN_MS`]; with still no window it asks the launcher to end that program (after its
//! grace time by force) and starts the app anew, at most [`MAX_TRIES`] times.

use super::DesktopApp;
use crate::ports::LauncherPort;
use crate::shell::Opening;

/// How long a program that closed its window may take to end before the shell steps in.
pub const LOOK_AGAIN_MS: u64 = 1_000;
/// Starts tried while the old program still runs (one stop, then one start a second).
pub const MAX_TRIES: u8 = 8;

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

impl DesktopApp {
    /// The launcher answered a start of `app`: `already` when nothing was started.
    pub(super) fn started(&mut self, app: &str, open: &Opening, already: bool) {
        let tries = match self.starts.stale.take() {
            Some(s) if s.app == app => Some((s.tries, s.stopped)),
            _ => None,
        };
        if !already || !self.shell.closed_apps.iter().any(|a| a == app) {
            // started, or a program that shows a window or is still starting: as asked
            self.shell.closed_apps.retain(|a| a != app);
            return;
        }
        let (tries, stopped) = tries.unwrap_or((0, false));
        if tries >= MAX_TRIES {
            return;
        }
        self.starts.stale = Some(Stale {
            app: app.to_owned(),
            open: open.clone(),
            due: self.now_ms() + LOOK_AGAIN_MS,
            tries: tries + 1,
            stopped,
        });
    }

    /// Time passed: a program that still shows no window is ended once, and the start is
    /// asked again.
    pub(super) fn relaunch_due(&mut self) -> Result<(), super::AppError> {
        let now = self.now_ms();
        if !self.starts.stale.as_ref().is_some_and(|s| now >= s.due) {
            return Ok(());
        }
        let Some(mut stale) = self.starts.stale.take() else {
            return Ok(());
        };
        if !self.shell.closed_apps.contains(&stale.app) {
            // it showed a window after all
            return Ok(());
        }
        if !stale.stopped {
            if let Some(link) = &self.link {
                let _ = link.ports.stop(&stale.app);
            }
            stale.stopped = true;
        }
        self.starts.pending = Some((stale.app.clone(), stale.open.clone(), now));
        self.starts.stale = Some(stale);
        self.launch_due(None)
    }
}
