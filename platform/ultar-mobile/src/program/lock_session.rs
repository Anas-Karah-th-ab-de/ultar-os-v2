//! Whose session this is, as on the desktop (`docs/archiv/architecture/adr-personen.md`): after the
//! right password the session service lets the person in – it answers once their files are in
//! place –, then the lock waits for the shell to show that person's home screen
//! (`shell.person`): nobody sees the one before.

use super::lock::LockProgram;
use super::lock_bus::LockLink;
use super::{now_ms, ProgramError};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};
use ultar_bus::messages::auth::Outcome;
use ultar_bus::messages::session::SessionOutcome;
use ultar_lock_core::{LockEffect, Stage};

/// Longest wait for a shell that does not come (`LockState::may_lift`).
const SHELL_WAIT: Duration = Duration::from_secs(3);

/// What is on its way while somebody comes in.
#[derive(Debug, Default)]
pub(super) struct Entry {
    /// The authentication service checks the secret.
    pub verify: Option<Receiver<Option<Outcome>>>,
    /// The session service puts the person's files in place.
    pub session: Option<Receiver<Option<SessionOutcome>>>,
    /// The person is let in: how long the lock waits for their home screen.
    lift: Option<Instant>,
    /// Whose home screen the shell shows.
    shown: Option<String>,
}

/// What a worker thread answered; one that ended without an answer said nothing.
fn answered<T>(rx: &mut Option<Receiver<Option<T>>>) -> Option<Option<T>> {
    let answer = match rx.as_ref()?.try_recv() {
        Ok(answer) => answer,
        Err(TryRecvError::Disconnected) => None,
        Err(TryRecvError::Empty) => return None,
    };
    *rx = None;
    Some(answer)
}

impl LockProgram {
    /// The answers of the authentication and of the session service, and the shell's word.
    pub(super) fn follow_answers(&mut self) -> Result<(), ProgramError> {
        if let Some(outcome) = answered(&mut self.entry.verify) {
            let effect = self.state.verified(outcome, now_ms());
            self.effect(effect)?;
            self.show()?;
        }
        if let Some(outcome) = answered(&mut self.entry.session) {
            if self.state.came(outcome).is_some() {
                self.entry.lift = Some(Instant::now() + SHELL_WAIT);
            }
            self.show()?;
        }
        self.lift_when_shown()
    }

    /// The person is let in: the lock lifts as soon as the shell shows their home screen.
    fn lift_when_shown(&mut self) -> Result<(), ProgramError> {
        while let Some(shown) = self.link.as_ref().and_then(LockLink::poll_shell) {
            self.entry.shown = shown;
        }
        let Some(until) = self.entry.lift else {
            return Ok(());
        };
        let late = Instant::now() >= until;
        if !self.state.may_lift(self.entry.shown.as_deref(), late) {
            return Ok(());
        }
        self.entry.lift = None;
        self.effect(Some(LockEffect::Unlock))?;
        self.show()
    }

    /// `session.state`: whose session this is. When one ended, nothing of that person stays on
    /// this screen, and whoever comes next signs in.
    pub(super) fn follow_session(&mut self) -> Result<(), ProgramError> {
        while let Some(front) = self.link.as_ref().and_then(LockLink::poll_session) {
            let Some(before) = self.state.in_front(front.as_deref()) else {
                continue;
            };
            if let Some(link) = self.link.as_mut() {
                link.forget_notes();
            }
            // (somebody may have chosen their name while the apps of the person before ended)
            let at_work = self.state.stage != Stage::Cover;
            let chosen = self
                .state
                .user
                .take()
                .filter(|u| at_work && u.name != before);
            self.refresh_user();
            if chosen.is_some() {
                self.state.user = chosen;
            }
            self.state.next_person(&before);
            self.show()?;
        }
        Ok(())
    }
}
