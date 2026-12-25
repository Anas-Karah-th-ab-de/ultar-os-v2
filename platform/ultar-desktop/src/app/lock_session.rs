//! Whose session this is (`docs/archiv/architecture/adr-personen.md`): the lock screen follows
//! `session.state` and asks the session service before it lifts the lock. The service answers
//! only when the person's files are in place – after a change of persons that is when the last
//! app of the person before has ended –, so it is asked on a worker thread. Then the lock waits
//! for the shell to show that person's desktop (`shell.person`): nobody sees the one before.

use super::lock::LockApp;
use super::AppError;
use crate::lock::{LockEffect, Stage};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// Longest wait for a shell that does not come (`LockState::may_lift`).
const SHELL_WAIT_MS: u64 = 3000;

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

impl LockApp {
    /// The answers of the authentication and of the session service, and who is in front.
    pub(super) fn follow_answers(&mut self) -> Result<(), AppError> {
        if let Some(outcome) = answered(&mut self.pending.verify) {
            let now = self.clock.now_ms();
            let effect = self.state.verified(outcome, now);
            self.run_effect(effect)?;
            self.show()?;
        }
        self.follow_session()?;
        if let Some(outcome) = answered(&mut self.pending.session) {
            if self.state.came(outcome).is_some() {
                self.pending.lift = Some(self.clock.now_ms().saturating_add(SHELL_WAIT_MS));
            }
            self.show()?;
        }
        self.lift_when_shown()
    }

    /// The person is let in: the lock lifts as soon as the shell shows their desktop.
    fn lift_when_shown(&mut self) -> Result<(), AppError> {
        while let Some(Ok(Some(p))) = self.feeds.shell.as_ref().map(|s| s.try_recv()) {
            self.pending.shown = p.user;
        }
        let Some(until) = self.pending.lift else {
            return Ok(());
        };
        let late = self.clock.now_ms() >= until;
        if !self.state.may_lift(self.pending.shown.as_deref(), late) {
            return Ok(());
        }
        self.pending.lift = None;
        self.run_effect(Some(LockEffect::Unlock))?;
        self.show()
    }

    /// Asks the session service to let `user` in.
    pub(super) fn ask_session(&mut self, user: String) {
        let (tx, rx) = channel();
        let ports = self.ports.clone();
        std::thread::spawn(move || {
            let _ = tx.send(ports.and_then(|p| p.signed_in(&user)));
        });
        self.pending.session = Some(rx);
    }

    /// `session.state`: whose session this is. When one ended, nothing of that person stays on
    /// this screen, and whoever comes next signs in.
    fn follow_session(&mut self) -> Result<(), AppError> {
        while let Some(Ok(Some(s))) = self.feeds.session.as_ref().map(|s| s.try_recv()) {
            if s.user.is_some() {
                // somebody signed in: the automatic sign-in of a fresh start is over
                self.pending.auto_decided = true;
            }
            self.user.clone_from(&s.user);
            let Some(before) = self.state.in_front(s.user.as_deref()) else {
                continue;
            };
            self.notes.clear();
            // (somebody may have chosen their card while the apps of the person before ended)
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
            self.user = self.state.user.as_ref().map(|u| u.name.clone());
            self.show()?;
        }
        Ok(())
    }
}
