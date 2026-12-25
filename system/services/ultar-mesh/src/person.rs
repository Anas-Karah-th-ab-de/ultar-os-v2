//! Whose device this is right now (`docs/archiv/architecture/adr-personen.md`, OFFEN-PLAN 1.6): the
//! mesh and the paired devices belong to the device, not to one person. What came into the mesh
//! from somebody's session does not stay for the next one: what was open in their apps ("continue
//! on another device"), and what another device copied for them. The folder for received files
//! is each person's own ([`crate::inbox`]).

use crate::node::Node;
use crate::service::MeshService;
use ultar_bus::messages::session::SessionState;
use ultar_bus::{RawEvent, Topic};

impl Node {
    /// `user` is in front; `true` when somebody else was. What was said is kept for the next run
    /// of the service with the name of the person whose apps said it, so a change that this
    /// service slept through is noticed as well.
    pub fn person(&mut self, user: Option<&str>) -> bool {
        let changed = self.activities.whose(user);
        if changed {
            self.clip.image = None;
            self.clip.remote = None;
            self.clip.assembly = None;
        }
        changed
    }
}

impl MeshService {
    /// `session.state` and `account.removed`; `false`: another topic.
    pub(crate) fn person_event(&mut self, event: &RawEvent) -> bool {
        if event.topic != SessionState::TOPIC {
            return self.received_into.forget_removed(event);
        }
        if let Ok(state) = event.decode::<SessionState>() {
            self.received_into.turn_to(state.user.as_deref());
            if self.runtime.node.person(state.user.as_deref()) {
                self.clip.pressable = None;
                self.ignore_remote_entry();
            }
        }
        true
    }
}
