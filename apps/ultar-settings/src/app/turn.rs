//! How often the open window asks the services. A page that asked at every picture it drew kept
//! the sound service so busy that music broke up in a USB headset (N-166).

use super::App;
use crate::areas::{PageKind, StatusKind};
use crate::error::AppError;
use crate::update::{self, Ctl};
use std::time::{Duration, Instant};

/// How often the services are asked what changed, however often the window turns.
const ASK: Duration = Duration::from_millis(500);
/// How often the microphone's level is looked at while its page is open.
const LEVEL: Duration = Duration::from_millis(100);

impl App {
    /// How long the window may wait for the person before its next [`App::turn`].
    pub fn patience(&self) -> Duration {
        match self.state.page() {
            PageKind::Status(StatusKind::Sound) => LEVEL,
            _ => ASK,
        }
    }

    /// One turn of the window at `now`: the level of an open microphone, and twice a second
    /// what else the services tell.
    pub fn turn(&mut self, now: Instant) -> Result<(), AppError> {
        let since = |at: Instant| now.saturating_duration_since(at);
        if self.asked.is_none_or(|at| since(at) >= ASK) {
            self.asked = Some(now);
            return self.poll();
        }
        update::poll_level(&mut Ctl {
            state: &mut self.state,
            ports: &mut self.ports,
            ui: &mut self.ui,
            view: &self.view,
        });
        Ok(())
    }
}
