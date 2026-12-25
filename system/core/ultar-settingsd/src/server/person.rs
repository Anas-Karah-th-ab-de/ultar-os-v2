//! The person in front (OFFEN-PLAN 1.6): whose own values are in effect, and saying so.

use super::{spawn, store_notice, Input, Worker};
use std::sync::atomic::Ordering;
use std::sync::mpsc::SyncSender;
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::{PersonValues, StoreReport};
use ultar_bus::{BusError, Client};

impl Worker {
    /// Another person came in front: their own values take effect; what loading their file
    /// found is published like the report at the start, and after the last change whose values
    /// these are now (`settings.person`).
    pub(super) fn person(&mut self, person: Option<&str>) {
        match self.core.set_person(person) {
            Ok(notices) if !notices.is_empty() => {
                let report = StoreReport {
                    notices: notices.iter().map(store_notice).collect(),
                };
                if self.bus.publish(&report).is_err() {
                    self.stats.lost_events.fetch_add(1, Ordering::Relaxed);
                }
            }
            Ok(_) => {}
            Err(error) => (self.on_error)(&error),
        }
        // the changes first, then that these are all of them
        self.tick();
        // (a name that cannot be a file has the defaults: these are the values for it)
        let theirs = person.filter(|p| crate::schema::is_valid_segment(p));
        if self.core.person() != theirs {
            return;
        }
        let values = PersonValues {
            user: person.map(str::to_owned),
        };
        if self.bus.publish(&values).is_err() {
            self.stats.lost_events.fetch_add(1, Ordering::Relaxed);
        }
    }
}

impl Worker {
    /// Nothing of the own values of removed accounts stays: not their files, not what the
    /// history says about them.
    pub(super) fn removed(&mut self, names: &[String]) {
        for name in names {
            self.core.forget_person(name);
        }
        self.history.forget_persons(names);
    }
}

/// Hands the person in front (`session.state`, retained; only the session service may
/// publish it) to the service thread: the values of the person's scope follow that person
/// (OFFEN-PLAN 1.6). Without the right to follow it (an older policy) the default file stays in
/// use for everybody, as before.
pub(super) fn follow_person(bus: &Client, forward: SyncSender<Input>) -> Result<(), BusError> {
    let Ok(states) = bus.subscribe::<SessionState>() else {
        return Ok(());
    };
    if let Ok(removed) = bus.subscribe::<RemovedAccounts>() {
        let forward = forward.clone();
        spawn("settingsd-removed", move || loop {
            match removed.recv() {
                Ok(accounts) => {
                    if forward.send(Input::Removed(accounts.names)).is_err() {
                        break;
                    }
                }
                Err(
                    BusError::Lagged(_) | BusError::Malformed | BusError::MessageVersion { .. },
                ) => {}
                Err(_) => break,
            }
        })?;
    }
    spawn("settingsd-person", move || loop {
        match states.recv() {
            Ok(state) => {
                if forward.send(Input::Person(state.user)).is_err() {
                    break;
                }
            }
            Err(BusError::Lagged(_) | BusError::Malformed | BusError::MessageVersion { .. }) => {}
            Err(_) => break,
        }
    })
    .map(|_| ())
}
