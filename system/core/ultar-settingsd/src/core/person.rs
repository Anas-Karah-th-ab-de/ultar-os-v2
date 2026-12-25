//! Values per person (OFFEN-PLAN 1.6, decision of the owner 21.12.2026): the settings of the
//! scope [`Scope::User`] are kept for each person on their own, the device-wide ones
//! ([`Scope::System`]: network, updates, power, the device's privacy switches, …) and the
//! display arrangements stay shared. Which person's values are in effect follows the person
//! in front (`session.state`, published only by the session service): every app runs in that
//! person's session, so a caller always reads and changes the values of the person in front
//! and has no way to name another one.

use super::{Core, Event};
use crate::error::SettingsError;
use crate::schema::{InstanceKind, Scope};
use crate::store::{Notice, Slot};
use crate::value::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use ultar_bus::messages::settings::PendingOutcome;

impl Core {
    /// Every concrete key of the person's scope that may differ between two people: the
    /// declared keys without an instance and the stored ones.
    fn person_keys(&self) -> BTreeSet<String> {
        let mut keys: BTreeSet<String> = self
            .registry
            .defs()
            .iter()
            .filter(|def| def.scope == Scope::User && def.instance == InstanceKind::None)
            .map(|def| def.key.to_owned())
            .collect();
        keys.extend(self.store.keys(Slot::User).map(str::to_owned));
        keys.extend(
            self.pending
                .keys()
                .filter(|key| {
                    self.registry
                        .resolve(key)
                        .is_ok_and(|found| found.def.scope == Scope::User)
                })
                .cloned(),
        );
        keys
    }

    fn person_values(&self, keys: &BTreeSet<String>) -> BTreeMap<String, Value> {
        keys.iter()
            .filter_map(|key| {
                let found = self.registry.resolve(key).ok()?;
                Some((key.clone(), self.effective(&found)))
            })
            .collect()
    }

    /// The person whose own values are in effect (`None`: nobody signed in).
    pub fn person(&self) -> Option<&str> {
        self.store.person()
    }

    /// The person a change of `key` belongs to: the person in front for a value of the
    /// person's scope, `None` for a device-wide value or while nobody is signed in.
    pub fn owner_of(&self, key: &str) -> Option<String> {
        let found = self.registry.resolve(key).ok()?;
        (found.def.scope == Scope::User)
            .then(|| self.store.person().map(str::to_owned))
            .flatten()
    }

    /// Keeps the value of `key` in effect also for the time while nobody is signed in: what
    /// was switched on the sign-in screen is there again after a restart, before anybody
    /// signed in. Only values of the person's scope; the device-wide ones are shared anyway.
    pub fn keep_for_sign_in(&mut self, key: &str) -> Result<(), SettingsError> {
        let registry = Arc::clone(&self.registry);
        let found = registry.resolve(key)?;
        if found.def.scope == Scope::User {
            let value = self.effective(&found);
            self.store.set_default(&found.key, value, &registry);
        }
        Ok(())
    }

    /// The account `person` was removed: nothing of their own values stays.
    pub fn forget_person(&mut self, person: &str) {
        self.store.forget_person(person);
    }

    /// Puts the own values of `person` into effect (`None`: nobody signed in; a name that
    /// cannot be a file name counts as nobody). Provisional changes of the person before are
    /// taken back without being kept; every value that differs is applied and announced
    /// (`settings.changed`), the derived theme included. Returns what loading found.
    pub fn set_person(&mut self, person: Option<&str>) -> Result<Vec<Notice>, SettingsError> {
        let person = person.filter(|p| crate::schema::is_valid_segment(p));
        if self.store.person() == person {
            return Ok(Vec::new());
        }
        let mut keys = self.person_keys();
        let before = self.person_values(&keys);
        let registry = Arc::clone(&self.registry);
        let provisional: Vec<String> = self
            .pending
            .keys()
            .filter(|key| {
                registry
                    .resolve(key)
                    .is_ok_and(|found| found.def.scope == Scope::User)
            })
            .cloned()
            .collect();
        for key in &provisional {
            self.pending.remove(key);
        }
        let notices = self.store.switch_person(person, &registry)?;
        keys.extend(self.person_keys());
        for key in &keys {
            let Ok(found) = registry.resolve(key) else {
                continue;
            };
            let value = self.effective(&found);
            // a key only the new person stored had its default before
            let old = before
                .get(key)
                .cloned()
                .unwrap_or_else(|| self.default_value(found.def, found.instance.as_deref()));
            if old == value {
                continue;
            }
            if self.apply(&found, &value, false).is_err() {
                self.stats.apply_failures += 1;
            }
            self.events.push(Event::Changed {
                key: key.clone(),
                value,
            });
        }
        for key in &provisional {
            let Ok(found) = registry.resolve(key) else {
                continue;
            };
            let value = self.effective(&found);
            self.events.push(Event::Resolved {
                key: key.clone(),
                outcome: PendingOutcome::Reverted,
                value,
            });
        }
        self.store.journal_remove(&provisional)?;
        self.refresh_derived();
        Ok(notices)
    }
}
