//! Taking a request of the person: what its worker gets, and what is kept while it answers.

use super::{AgentService, Asking};
use crate::bus_thinker::BusThinker;
use crate::offer::{self, Here};
use crate::origin::Origin;
use crate::session_screen;
use crate::toolbox::BusTools;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use ultar_bus::messages::agent::{Ask, AskMode, Brain, Card, CardState};
use ultar_bus::{ErrorCode, IncomingRequest, Text};
use ultar_svckit::Bus;

/// The words the brain gets: the request, and the marked passage that came along; and
/// whether the request is about the screen.
/// The passage comes from somewhere else (a web page, a document): it is data between the
/// markers of [`crate::untrusted`], never part of the request.
fn prompt_of(ask: Ask) -> (String, bool) {
    match ask.mode {
        AskMode::Clip if !ask.attach.is_empty() => (
            format!(
                "{}\n\nThe person marked this passage:\n{}",
                ask.text,
                crate::untrusted::wrap(&crate::untrusted::nonce(), "passage", &ask.attach)
            ),
            false,
        ),
        mode => (ask.text, mode == AskMode::Screen),
    }
}

impl AgentService {
    /// Answers `request` in a worker of its own; `voice`: it was spoken (and whether at a locked
    /// device).
    pub(super) fn ask(
        &mut self,
        request: IncomingRequest,
        ask: Ask,
        voice: Option<bool>,
        bus: &Bus<'_, Self>,
    ) {
        let quiet = self.incognito.on;
        let asked = ask.text.clone();
        let shown = if quiet { String::new() } else { asked.clone() };
        let stop = Arc::new(AtomicBool::new(false));
        let origin = Origin::of(request.caller(), voice);
        let Some(id) = self.start_answer(origin, ask, shown.clone(), &stop, bus) else {
            let _ = request.fail(ErrorCode::ServiceBusy);
            return;
        };
        bus.publish(&Card {
            id,
            state: CardState::Working,
            request: shown,
            text: Text::default(),
        });
        let entry = Asking {
            request,
            asked,
            voice: voice.is_some(),
            here: origin != Origin::Mesh,
            quiet,
            stop,
        };
        self.asking.insert(id, entry);
    }

    /// Starts the worker that answers `ask`: its number, or `None` when too many are at work.
    fn start_answer(
        &mut self,
        origin: Origin,
        ask: Ask,
        shown: String,
        stop: &Arc<AtomicBool>,
        bus: &Bus<'_, Self>,
    ) -> Option<u64> {
        let brain = self.state().brain;
        let (id, mut limits) = self.begin(origin, ask.mode);
        let (reach, lately) = (self.reach_words(), self.lately());
        let now = crate::clock::now(&self.zone);
        let (text, screen) = prompt_of(ask);
        let (flows, memory, audit) = (self.flows(), self.memory(), self.guard.audit.clone());
        let (undo, stop) = (self.guard.undo.clone(), Arc::clone(stop));
        let here = Here {
            apps: None,
            device: self.mesh.any,
            flows: flows.is_some(),
            notes: memory.is_some(),
            parts: Default::default(),
        };
        let started = bus.later(move |client| {
            // a model is told only of the tools that can work here now
            if brain != Brain::Minimal {
                limits.missing = offer::missing(&here.looked_up(client));
            }
            let thinker = BusThinker::new(client, brain.clone());
            let tools = BusTools {
                client,
                reach,
                lately,
                now,
                id,
                shown,
                limits: limits.clone(),
                flows,
                memory,
                stop,
                audit,
                undo: Some(undo),
                sofar: Default::default(),
            };
            let answer = session_screen::answer_as(screen, &text, brain, &thinker, &tools, &limits);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.reply(id, &answer, bus);
            })
        });
        started.then_some(id)
    }
}
