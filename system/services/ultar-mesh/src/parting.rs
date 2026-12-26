//! With a pairing ends what was shared with that device (OFFEN-PLAN 9.3): unpaired here or there,
//! or paired anew. The launcher keeps the shares and ends them (`launcher.peer_gone`). Until it
//! did, the devices stay written down ([`crate::trust`]): a launcher that does not run just now, a
//! full disk or a new start of this service lose none.

use crate::node::Effect;
use crate::service::MeshService;
use std::time::{Duration, Instant};
use ultar_bus::messages::launcher::PeerGone;
use ultar_bus::messages::mesh::MeshState;
use ultar_svckit::Bus;

/// How long the launcher gets to answer.
const ANSWER: Duration = Duration::from_secs(5);
/// How soon it is asked again when it did not, or could not write it down.
const AGAIN: Duration = Duration::from_secs(3);

impl MeshService {
    /// Whether the launcher still has to hear of a pairing that ended.
    pub(crate) fn has_partings(&self) -> bool {
        self.launcher.files && !self.runtime.node.trust.ended().0.is_empty()
    }

    /// Tells the launcher which pairings ended since it heard of them last (with every event and
    /// every tick of this service).
    pub(crate) fn tell_partings(&mut self, bus: &Bus<'_, Self>) {
        let now = Instant::now();
        if !self.has_partings() || self.launcher.partings_at.is_some_and(|at| now < at) {
            return;
        }
        self.launcher.partings_at = Some(now + ANSWER + AGAIN);
        let (ended, partings) = self.runtime.node.trust.ended();
        let gone = PeerGone {
            devices: ended.iter().cloned().collect(),
        };
        let _ = bus.later(move |client| {
            let heard = client.call(&gone, ANSWER).is_ok();
            Box::new(move |service: &mut Self, bus: &Bus<'_, Self>| {
                service.launcher.partings_at = (!heard).then(|| Instant::now() + AGAIN);
                if heard {
                    service.runtime.node.trust.told(partings);
                    service.host(vec![Effect::Changed], bus);
                }
            })
        });
    }

    /// The mesh as others see it. A device paired anew shows as paired once what it had is over:
    /// nobody can share anything new with it before, which would end with the old.
    pub(crate) fn shown_state(&self) -> MeshState {
        let mut state = self.runtime.node.state();
        if self.has_partings() {
            let (ended, _) = self.runtime.node.trust.ended();
            for peer in &mut state.peers {
                peer.paired &= !ended.contains(&peer.id);
            }
        }
        state
    }
}
