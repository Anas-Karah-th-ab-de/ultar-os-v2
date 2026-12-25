//! The bus side of lending the language model: this device's model answers a paired
//! device (`llm.complete`), and `mesh.think` lets a paired device's model answer here.

use crate::node::{Effect, Node};
use crate::service::MeshService;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use ultar_bus::messages::llm::{self, Complete, LlmState};
use ultar_bus::messages::mesh_model::{self, ModelList, Models, Think, Thought};
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_svckit::Bus;

/// Calls of this device's apps waiting for another device.
#[derive(Default)]
pub struct Waiting {
    /// `mesh.think`: the answer of a paired device's model.
    pub(crate) think: BTreeMap<u64, Awaited>,
    /// `mesh.peer_list`: what a paired device shares ([`crate::browse_service`]).
    pub(crate) browse: BTreeMap<u64, (IncomingRequest, Instant)>,
}

/// How long a device may be unreachable while it is waited for: a gap in the network ends
/// nothing, a device that was switched off does.
pub const GONE_TIME: Duration = Duration::from_secs(15);

/// A call of this device's apps that waits for what another device answers.
pub(crate) struct Awaited {
    pub(crate) request: IncomingRequest,
    /// The device that was asked, and when it was reachable last.
    device: String,
    there: Instant,
    until: Instant,
}

impl Awaited {
    /// `device` was asked just now and may take `wait`.
    pub(crate) fn new(request: IncomingRequest, device: String, wait: Duration) -> Self {
        let now = Instant::now();
        Self {
            request,
            device,
            there: now,
            until: now + wait,
        }
    }

    /// Nothing comes any more: the time is over, or the device is gone.
    pub(crate) fn over(&mut self, node: &Node, now: Instant) -> bool {
        if node.paired(&self.device) {
            self.there = now;
        }
        now >= self.until || now.saturating_duration_since(self.there) >= GONE_TIME
    }
}

impl MeshService {
    /// The model of this device changed (`llm.state`).
    pub(crate) fn model_changed(&mut self, state: &LlmState, bus: &Bus<'_, Self>) {
        let class = state.ready.then_some(state.class);
        let effects = self.runtime.node.set_model(class);
        self.act(effects, bus);
    }

    /// A paired device asks this device's model.
    pub(crate) fn lend(&mut self, peer: String, id: u64, ask: Complete, bus: &Bus<'_, Self>) {
        let to = peer.clone();
        let started = bus.later(move |client| {
            // The model may have to load first: that is not thinking (OFFEN-PLAN 11.24 a).
            let wait = llm::answer_time(ask.max_tokens);
            let answer = client.call(&ask, wait).ok().filter(|a| a.ok);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                let (ok, text) = answer.map_or((false, String::new()), |a| (true, a.text));
                let effects = service.runtime.node.thought(&to, id, ok, text);
                service.act(effects, bus);
            })
        });
        if !started {
            let effects = self.runtime.node.thought(&peer, id, false, String::new());
            self.act(effects, bus);
        }
    }

    /// A paired device's model answered request `id`.
    pub(crate) fn answered(&mut self, id: u64, peer: String, ok: bool, text: String) {
        if let Some(asked) = self.waiting.think.remove(&id) {
            let _ = asked.request.reply(&Thought { ok, text, by: peer });
        }
    }

    /// Requests no device answered in time, or whose device is gone, get "no".
    pub(crate) fn expire_thinking(&mut self, now: Instant) {
        let node = &self.runtime.node;
        let asked = self.waiting.think.iter_mut();
        let late = asked.filter_map(|(id, a)| a.over(node, now).then_some(*id));
        let late: Vec<u64> = late.collect();
        for id in late {
            self.answered(id, String::new(), false, String::new());
        }
    }

    /// `mesh.think` and `mesh.models`; gives the request back when it is neither.
    pub(crate) fn lending(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<IncomingRequest> {
        if request.method() == Models::METHOD {
            let lenders = self.runtime.node.lenders();
            let _ = request.reply(&ModelList { lenders });
            return None;
        }
        if request.method() != Think::METHOD {
            return Some(request);
        }
        let Ok(think) = request.decode::<Think>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return None;
        };
        let node = &mut self.runtime.node;
        let sent = node.think(
            think.device.as_deref(),
            &think.system,
            &think.prompt,
            think.max_tokens,
        );
        match sent {
            Some((id, device, effects)) => {
                let wait = mesh_model::answer_time(think.max_tokens);
                let asked = Awaited::new(request, device, wait);
                self.waiting.think.insert(id, asked);
                self.act(effects, bus);
            }
            None => {
                let _ = request.reply(&Thought::default());
            }
        }
        None
    }

    /// What is left of the model effects for the host.
    pub(crate) fn model_effect(&mut self, effect: Effect, bus: &Bus<'_, Self>) {
        match effect {
            Effect::Think {
                peer,
                id,
                system,
                prompt,
                max_tokens,
            } => {
                let ask = Complete {
                    system,
                    prompt,
                    max_tokens,
                };
                self.lend(peer, id, ask, bus);
            }
            Effect::Thought { id, peer, ok, text } => self.answered(id, peer, ok, text),
            other => self.remote_effect(other, bus),
        }
    }
}
