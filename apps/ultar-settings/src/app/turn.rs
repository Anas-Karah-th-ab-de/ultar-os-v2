//! How often the open window asks the services. A page that asked at every picture it drew kept
//! the sound service so busy that music broke up in a USB headset (N-166).

use super::places::Places;
use super::App;
use crate::areas::{PageKind, StatusKind};
use crate::error::AppError;
use crate::update::{self, Ctl};
use std::time::{Duration, Instant};

/// How often the services are asked what changed, however often the window turns.
const ASK: Duration = Duration::from_millis(500);
/// How often the microphone's level is looked at while its page is open.
const LEVEL: Duration = Duration::from_millis(100);

/// What the turns of the window leave behind.
#[derive(Default)]
pub(super) struct Turns {
    /// When the services were asked last.
    asked: Option<Instant>,
    /// When the services last changed the Wi-Fi page, and where its controls stood before.
    pub(super) stood: Option<(Instant, Places)>,
}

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
        if self.turns.asked.is_none_or(|at| since(at) >= ASK) {
            self.turns.asked = Some(now);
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

    /// Follows the services: settings changed elsewhere (a revert after 15 s, quick settings), new
    /// displays, update progress. Rebuilds only when what is shown changed.
    pub fn poll(&mut self) -> Result<(), AppError> {
        // the person clicks on the page they see: it stays until the control is let go and the
        // open list or menu is closed
        if self.ui.is_busy() {
            return Ok(());
        }
        let stood = self.places();
        self.view.room = stood.as_ref().map_or(0.0, |p| p.room());
        self.follow_services()?;
        if let Some(stood) = stood {
            self.keep_places(stood, Instant::now());
        }
        Ok(())
    }
}
