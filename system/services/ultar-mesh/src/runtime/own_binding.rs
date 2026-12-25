//! This device's own binding while it runs: the account service writes it to a file, and what
//! the paired devices are shown is what that file holds now (`docs/OFFEN-PLAN.md` 6.3b).

use super::Runtime;
use crate::binding::Binding;
use crate::node::Effect;
use std::time::{Duration, Instant};

/// How often the binding file is looked at for a withdrawn or replaced binding.
pub const BINDING_LOOK: Duration = Duration::from_secs(2);

impl Runtime {
    /// Reads the binding file; `true` when it holds something else than when it was last read.
    fn take_binding(&mut self, now: Instant) -> bool {
        let Some(file) = &self.binding else {
            return false;
        };
        let binding = Binding::read(file, &self.node.key, (self.clock)());
        self.node.set_binding(binding.clone());
        let seen = self.binding_seen.replace((binding.clone(), now));
        seen.is_some_and(|(seen, _)| seen != binding)
    }

    /// Reads the binding before it is presented to `peer`: on a new channel and when a pairing
    /// ends, so a device paired right after the sign-in keeps this device's key from the start.
    /// Where the file changed, every other channel ends, as when [`Runtime::follow_binding`]
    /// had seen it.
    pub(super) fn read_binding(&mut self, peer: &str) -> Vec<Effect> {
        // only the time is set here; ended links are closed by the next check
        let _ = self.node.set_time((self.clock)());
        if self.take_binding(Instant::now()) {
            self.drop_links(Some(peer))
        } else {
            Vec::new()
        }
    }

    /// Looks at the binding file every [`BINDING_LOOK`]: when the account service withdrew
    /// or replaced this device's binding (signed out, removed from the account), every
    /// standing channel ends, so the paired devices check again on the next link instead
    /// of trusting the old one until it breaks.
    pub(super) fn follow_binding(&mut self, now: Instant) -> Vec<Effect> {
        let due = self
            .binding_seen
            .as_ref()
            .is_none_or(|(_, at)| now.saturating_duration_since(*at) >= BINDING_LOOK);
        if due && self.take_binding(now) {
            let effects = self.drop_links(None);
            return self.apply(effects);
        }
        Vec::new()
    }

    /// Ends every channel but the one to `keep`.
    fn drop_links(&mut self, keep: Option<&str>) -> Vec<Effect> {
        let peers: Vec<String> = self.senders.keys().cloned().collect();
        let others = peers.iter().filter(|p| Some(p.as_str()) != keep);
        others.flat_map(|peer| self.drop_link(peer)).collect()
    }

    /// Checks the bindings at `now` (Unix seconds): the channels of paired devices whose
    /// binding ended (or did not hold) are closed; this device's own binding is read again –
    /// withdrawn or ended, every channel is closed (the others see this device anew, and one
    /// that kept its device key no longer takes it as paired); renewed, it goes to every
    /// paired device linked now. Returns what is left for the host.
    pub fn check_bindings(&mut self, now: u64) -> Vec<Effect> {
        let mut effects = Vec::new();
        for peer in self.node.set_time(now) {
            effects.extend(self.drop_link(&peer));
        }
        let before = self.node.binding().cloned();
        let fresh = match &self.binding {
            Some(file) => Binding::read(file, &self.node.key, now),
            None => before.clone(),
        };
        self.node.set_binding(fresh);
        let after = self.node.binding().cloned();
        if before.is_some() && after.is_none() {
            effects.extend(self.drop_links(None));
            effects.push(Effect::Changed);
        } else if after.is_some() && after != before {
            effects.extend(self.node.rebind());
        }
        self.apply(effects)
    }
}
