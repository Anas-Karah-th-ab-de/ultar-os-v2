//! A request in another voice than the one the person trained: nothing of it goes on, the
//! refusal is spoken, and – on an open screen – the system dialog asks the person in front
//! whether it was them (`sysdialog.owner`: their PIN; OFFEN-PLAN 5.6). With the right PIN their
//! next request passes once without the speaker check, for two minutes at most. The PIN itself
//! never comes here.

use super::VoiceService;
use crate::job::Work;
use crate::parts::{Errors, Trial};
use std::time::{Duration, Instant};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::sysdialog::{AskOwner, AuthResult, Doubt, CALL_TIMEOUT_MS};
use ultar_svckit::Bus;

/// How long the dialog may stay open (it answers by itself before that).
const ANSWER: Duration = Duration::from_millis(CALL_TIMEOUT_MS);

impl VoiceService {
    /// Another person is in front, or nobody: their choice and their trained words count from
    /// now on, nothing of the person before – no word, no take under way, no confirmation.
    pub(super) fn follow_person(&mut self, state: SessionState, bus: &Bus<'_, Self>) {
        if !self.owner.front.follow(state) {
            return;
        }
        self.store.turn_to(self.owner.front.user());
        (self.settings, self.enrol) = self.store.load();
        self.pending = Default::default();
        self.test = Trial::default();
        self.errors = Errors::default();
        self.owner.locked();
        self.pipe.accept_next_speaker(false);
        self.pipe.cancel();
        self.apply(bus);
    }

    pub(super) fn refuse(&mut self, bus: &Bus<'_, Self>) {
        let mut said = vec!["voice.say.not_standard_user"];
        if self.owner.may_ask(self.locked, Instant::now()) && self.ask_owner(bus) {
            said.push("voice.say.confirm_owner");
        }
        self.pipe.thinking();
        self.start_job(Work::Say(said), bus);
    }

    fn ask_owner(&mut self, bus: &Bus<'_, Self>) -> bool {
        self.owner.asking = bus.later(|client| {
            let ask = AskOwner {
                doubt: Doubt::Voice,
            };
            let reply = client.call(&ask, ANSWER);
            let yes = reply.is_ok_and(|reply| reply.result == AuthResult::Authorized);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| service.owner_said(yes, bus))
        });
        self.owner.asking
    }

    fn owner_said(&mut self, yes: bool, bus: &Bus<'_, Self>) {
        let yes = yes && !self.locked;
        self.owner.answered(yes, Instant::now());
        self.pipe.accept_next_speaker(yes);
        self.thank(bus);
        self.publish(bus);
    }

    /// Says that the person may speak again, as soon as nothing else is said.
    pub(super) fn thank(&mut self, bus: &Bus<'_, Self>) {
        if self.quiet() && std::mem::take(&mut self.owner.thanks) {
            self.pipe.thinking();
            self.start_job(Work::Say(vec!["voice.say.owner_ok"]), bus);
        }
    }
}
