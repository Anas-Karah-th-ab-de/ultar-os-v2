//! "A call wakes the service" on the service manager's side (see [`crate::wake`]).

use super::Supervisor;
use crate::unit::UnitState;
use crate::wake::Trigger;
use std::time::Instant;
use ultar_bus::messages::init::WakeOutcome;

impl Supervisor {
    /// A call of the bus service `service` arrived and nobody offers it (asked by the
    /// broker for `caller`): starts the service that is woken by it.
    ///
    /// Nothing is given back that the supervisor withheld: a service given up after
    /// crashes stays down. A service that is just leaving (quiet) is started again as soon
    /// as it has ended.
    pub fn wake(&mut self, service: &str, caller: &str, now: Instant) -> WakeOutcome {
        if self.shutdown.is_some() {
            return WakeOutcome::Unable;
        }
        let wanted = Trigger::Call(service.to_owned());
        let found = self
            .units
            .iter_mut()
            .find(|(_, unit)| unit.spec.life.wake.contains(&wanted));
        let Some((name, unit)) = found else {
            return WakeOutcome::Nobody;
        };
        let name = name.clone();
        match unit.state {
            UnitState::Failed => {
                self.note(&format!(
                    "wake refused {name} reason=failed service={service}"
                ));
                return WakeOutcome::Unable;
            }
            UnitState::Stopped | UnitState::Done { .. } => unit.state = UnitState::Waiting,
            // it runs and does not offer the name: it is leaving, or about to register
            UnitState::Running | UnitState::Stopping { .. } => unit.wake_again = true,
            UnitState::Waiting | UnitState::Starting { .. } | UnitState::Backoff { .. } => {}
        }
        self.note(&format!("wake {name} by={caller} service={service}"));
        self.tick(now);
        WakeOutcome::Coming
    }
}
