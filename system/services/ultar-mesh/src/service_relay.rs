//! What the mesh says about the relay: in the log when it changes (`note_relay`) and on the
//! bus as `mesh.relay` with the paired devices reached over the relay and those refused with the
//! reason (`docs/OFFEN-PLAN.md` 6.3c).

use crate::net::Net;
use crate::service::MeshService;
use ultar_bus::messages::mesh::{RelayState, RelayStatus};
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

impl MeshService {
    /// Says in the log when the relay connection changes, and why it is not up (no token,
    /// no binding, refused): a device that is not at the relay does not fail silently.
    pub(crate) fn note_relay(&mut self, bus: &Bus<'_, Self>) {
        let now = self.net.as_ref().and_then(Net::relay_state);
        if now == self.relay_seen {
            return;
        }
        self.relay_seen = now;
        if let Some(state) = now {
            let level = match state {
                crate::relay::State::Online | crate::relay::State::Offline => Level::Info,
                _ => Level::Warn,
            };
            bus.log(Record::new(level, state.log_key()));
        }
    }

    /// The relay and the refused devices as `mesh.relay` says them.
    pub fn relay_status(&self) -> RelayStatus {
        let relay = self.net.as_ref().and_then(Net::relay_state);
        RelayStatus {
            relay: relay.map_or(RelayState::None, crate::relay::State::on_bus),
            refused: self.runtime.node.refused_peers(),
            relayed: self.runtime.node.relayed_peers(),
        }
    }

    /// Retains `mesh.relay` when it changed.
    pub(crate) fn publish_relay(&mut self, bus: &Bus<'_, Self>) {
        let relay = self.relay_status();
        if self.last_relay.as_ref() != Some(&relay) {
            bus.retain(&relay);
            self.last_relay = Some(relay);
        }
    }
}
