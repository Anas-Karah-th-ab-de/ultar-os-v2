//! The bus side of a paired device as a place in Files (OFFEN-PLAN 9.6c): `mesh.peer_list`
//! and `mesh.peer_fetch` for Files here, and the launcher's answer for a device that asks
//! what is shared with it (`launcher.peer_list`, `launcher.peer_ticket` – only with the
//! launcher's file gate; without it nothing is shared).

use crate::node::Effect;
use crate::service::MeshService;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::{Listed, Listing, PeerList, PeerTicket};
use ultar_bus::messages::mesh_browse::{
    FetchStarted, PeerBrowse, PeerFetch, PeerListing, BROWSE_WAIT_MS,
};
use ultar_bus::{Call, ErrorCode, IncomingRequest};
use ultar_svckit::Bus;

/// How long the launcher gets for a listing or a ticket.
const LAUNCHER_TIME: Duration = Duration::from_secs(5);

impl MeshService {
    /// `mesh.peer_list` and `mesh.peer_fetch`; gives the request back when it is neither.
    pub(crate) fn browse_call(
        &mut self,
        request: IncomingRequest,
        bus: &Bus<'_, Self>,
    ) -> Option<IncomingRequest> {
        let method = request.method();
        if method == PeerBrowse::METHOD {
            let Ok(call) = request.decode::<PeerBrowse>() else {
                let _ = request.fail(ErrorCode::BadPayload);
                return None;
            };
            match self.runtime.node.browse(&call.device, &call.path) {
                Some((id, effects)) => {
                    // a little less than the caller waits: it gets "no answer", not a time-out
                    let wait = Duration::from_millis(BROWSE_WAIT_MS.saturating_sub(1000));
                    self.waiting
                        .browse
                        .insert(id, (request, Instant::now() + wait));
                    self.act(effects, bus);
                }
                None => {
                    let _ = request.reply(&PeerListing::default());
                }
            }
            return None;
        }
        if method == PeerFetch::METHOD {
            let Ok(call) = request.decode::<PeerFetch>() else {
                let _ = request.fail(ErrorCode::BadPayload);
                return None;
            };
            let (node, now) = (&mut self.runtime.node, Instant::now());
            let effects = node.fetch(&call.device, &call.path, call.activation_token, now);
            let asked = effects.is_some();
            self.act(effects.unwrap_or_default(), bus);
            let _ = request.reply(&FetchStarted { asked });
            return None;
        }
        Some(request)
    }

    /// The answer of a device to request `id`.
    fn browsed(&mut self, id: u64, ok: bool, items: Vec<Listed>) {
        if let Some((request, _)) = self.waiting.browse.remove(&id) {
            let listing = Listing { items };
            let _ = request.reply(&PeerListing { ok, listing });
        }
    }

    /// Listings no device answered in time get "no answer".
    pub(crate) fn expire_browsing(&mut self, now: Instant) {
        let late: Vec<u64> = self
            .waiting
            .browse
            .iter()
            .filter(|(_, (_, until))| now >= *until)
            .map(|(id, _)| *id)
            .collect();
        for id in late {
            self.browsed(id, false, Vec::new());
        }
    }

    /// A paired device asks what is shared with it at `path`: the launcher decides.
    fn serve_browse(&mut self, peer: String, id: u64, path: Vec<String>, bus: &Bus<'_, Self>) {
        let call = PeerList {
            device: peer.clone(),
            path,
        };
        let to = peer.clone();
        let started = self.launcher.files
            && bus.later(move |client| {
                let items = client.call(&call, LAUNCHER_TIME).ok().map(|l| l.items);
                Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                    let effects = service.runtime.node.browse_reply(&to, id, items);
                    service.act(effects, bus);
                })
            });
        if !started {
            let effects = self.runtime.node.browse_reply(&peer, id, None);
            self.act(effects, bus);
        }
    }

    /// A paired device asks for a shared file: the launcher makes a ticket for it.
    fn serve_fetch(&mut self, peer: String, id: u64, path: Vec<String>, bus: &Bus<'_, Self>) {
        if !self.launcher.files {
            return;
        }
        let call = PeerTicket {
            device: peer.clone(),
            path,
        };
        let _ = bus.later(move |client| {
            let ticket = client.call(&call, LAUNCHER_TIME).ok().map(|t| t.ticket);
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                let now = Instant::now();
                let effects = service
                    .runtime
                    .node
                    .fetch_ready(&peer, id, ticket.as_deref(), now);
                service.act(effects, bus);
            })
        });
    }

    /// The browse effects; gives every other effect back.
    pub(crate) fn browse_effect(&mut self, effect: Effect, bus: &Bus<'_, Self>) -> Option<Effect> {
        match effect {
            Effect::BrowseServe { peer, id, path } => self.serve_browse(peer, id, path, bus),
            Effect::Browsed { id, ok, items } => self.browsed(id, ok, items),
            Effect::FetchServe { peer, id, path } => self.serve_fetch(peer, id, path, bus),
            other => return Some(other),
        }
        None
    }
}
