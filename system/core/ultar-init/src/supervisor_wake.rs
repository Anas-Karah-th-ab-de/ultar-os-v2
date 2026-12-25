//! What wakes a service on the service manager's side (see [`crate::wake`]): a call or a
//! topic (asked by the broker), a path that appears, a timer.

use super::Supervisor;
use crate::unit::UnitState;
use crate::wake::Trigger;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use ultar_bus::messages::init::{WakeOutcome, WAKE_TOPIC_PREFIX};

/// How often the paths of `path:` triggers are looked at.
const PATH_LOOK: Duration = Duration::from_secs(2);

/// What the `path:` and `timer:` triggers remember between ticks.
#[derive(Default)]
pub struct Triggers {
    /// When the paths were last looked at.
    looked: Option<Instant>,
    /// Paths that were there at the last look.
    present: Vec<PathBuf>,
    /// When each timer (service, interval) fires next.
    next: BTreeMap<(String, Duration), Instant>,
}

impl Supervisor {
    /// A call of the bus service `service` arrived and nobody offers it, or something was
    /// published on the topic `topic:<name>` (asked by the broker for `caller`): starts the
    /// service that is woken by it.
    ///
    /// Nothing is given back that the supervisor withheld: a service given up after
    /// crashes stays down. A service that is just leaving (quiet) is started again as soon
    /// as it has ended.
    pub fn wake(&mut self, service: &str, caller: &str, now: Instant) -> WakeOutcome {
        if self.shutdown.is_some() {
            return WakeOutcome::Unable;
        }
        let wanted = match service.strip_prefix(WAKE_TOPIC_PREFIX) {
            Some(topic) => Trigger::Topic(topic.to_owned()),
            None => Trigger::Call(service.to_owned()),
        };
        let why = format!("by={caller} service={service}");
        let outcome = self.start_for(&wanted, None, &why, now);
        self.tick(now);
        outcome
    }

    /// Starts the services woken by `trigger` (only the one named `only`, if given); `why`
    /// goes into the journal line.
    fn start_for(
        &mut self,
        trigger: &Trigger,
        only: Option<&str>,
        why: &str,
        now: Instant,
    ) -> WakeOutcome {
        let mut outcome = WakeOutcome::Nobody;
        let mut lines = Vec::new();
        for (name, unit) in &mut self.units {
            if !unit.spec.life.wake.contains(trigger) || only.is_some_and(|o| o != name) {
                continue;
            }
            match unit.state {
                UnitState::Failed => {
                    lines.push(format!("wake refused {name} reason=failed {why}"));
                    if outcome == WakeOutcome::Nobody {
                        outcome = WakeOutcome::Unable;
                    }
                    continue;
                }
                UnitState::Stopped | UnitState::Done { .. } => unit.state = UnitState::Waiting,
                // a running service hears a topic, sees a path and has its own clock – unless
                // it is just leaving, which shows when it ends (see `decide`); one that is
                // called and does not offer the name is leaving or about to register
                UnitState::Running if !matches!(trigger, Trigger::Call(_)) => {
                    unit.wanted = Some(now);
                }
                UnitState::Running | UnitState::Stopping { .. } => unit.wake_again = true,
                UnitState::Waiting | UnitState::Starting { .. } | UnitState::Backoff { .. } => {}
            }
            lines.push(format!("wake {name} {why}"));
            outcome = WakeOutcome::Coming;
            // one service answers a call; a topic, a path or a timer may wake several
            if matches!(trigger, Trigger::Call(_)) {
                break;
            }
        }
        for line in lines {
            self.note(&line);
        }
        outcome
    }

    /// The `path:` and `timer:` triggers that are due at `now`.
    pub(crate) fn fire_triggers(&mut self, now: Instant) {
        let mut due: Vec<(Trigger, Option<String>, String)> = Vec::new();
        let look = (self.triggers.looked).is_none_or(|at| now.duration_since(at) >= PATH_LOOK);
        let mut present: Vec<PathBuf> = Vec::new();
        for (name, unit) in &self.units {
            for trigger in &unit.spec.life.wake {
                match trigger {
                    Trigger::Path(path) if look => {
                        let there = crate::wake::there(path);
                        let mut new = there.iter().filter(|p| !self.triggers.present.contains(p));
                        if let Some(new) = new.next() {
                            let why = format!("by=path path={}", new.display());
                            due.push((trigger.clone(), Some(name.clone()), why));
                        }
                        present.extend(there);
                    }
                    Trigger::Timer(every) => {
                        let key = (name.clone(), *every);
                        let next = self.triggers.next.entry(key).or_insert(now + *every);
                        if *next <= now {
                            *next = now + *every;
                            due.push((
                                trigger.clone(),
                                Some(name.clone()),
                                format!("by=timer every={}s", every.as_secs()),
                            ));
                        }
                    }
                    _ => {}
                }
            }
        }
        if look {
            self.triggers.looked = Some(now);
            self.triggers.present = present;
        }
        for (trigger, only, why) in due {
            self.start_for(&trigger, only.as_deref(), &why, now);
        }
    }
}
