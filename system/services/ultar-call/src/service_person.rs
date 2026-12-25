//! Whose calls these are (`docs/archiv/architecture/adr-personen.md`, OFFEN-PLAN 1.6). The lines are the
//! device's and ring for whoever is there. The list of calls, the blocked numbers and how calls
//! ring belong to the person in front: they lie in a folder of their own below the service's
//! (`people/<account>`), and the first person in front keeps what the device had before. While
//! nobody is in front the list stays in memory – what came meanwhile is in the list of whoever
//! signs in next – and a number that anybody here blocked does not ring. A person who leaves
//! ends their calls, so that nobody hears the one who comes next; an emergency call goes on.

use super::Service;
use crate::{logstore, ring};
use std::path::{Path, PathBuf};
use ultar_bus::messages::account_local::RemovedAccounts;
use ultar_bus::messages::session::SessionState;
use ultar_bus::TypedSubscription;
use ultar_svckit::person::{self, InFront};

/// The list of calls and the blocked numbers of a person.
const LOG: &str = "calls.log";
/// How calls ring for them.
const PREFS: &str = "call-prefs";

/// The service's folder, and whose part of it counts now.
pub(super) struct Whose {
    state: PathBuf,
    front: InFront,
    said: Option<TypedSubscription<SessionState>>,
    removed: Option<TypedSubscription<RemovedAccounts>>,
}

/// The numbers that anybody here blocked.
fn blocked_by_anybody(state: &Path) -> Vec<String> {
    let people = std::fs::read_dir(state.join(person::PEOPLE));
    let logs = people
        .into_iter()
        .flatten()
        .flatten()
        .map(|p| p.path().join(LOG));
    let stored = logs.filter_map(|log| logstore::load(&log).ok());
    stored.flat_map(|s| s.blocked).collect()
}

impl Service {
    /// Keeps the list of calls, the blocked numbers and how calls ring below `state`, for each
    /// person apart; returns how many lines of the list there could not be read.
    pub fn keep_below(&mut self, state: &Path) -> usize {
        self.whose = Some(Whose {
            state: state.to_owned(),
            front: InFront::default(),
            said: self.bus.subscribe().ok(),
            removed: self.bus.subscribe().ok(),
        });
        self.turn()
    }

    /// `session.state` and `account.removed`.
    pub(super) fn follow_person(&mut self) {
        let Some(whose) = &mut self.whose else {
            return;
        };
        let (mut changed, mut left) = (false, false);
        while let Some(Ok(Some(state))) = whose.said.as_ref().map(|s| s.try_recv()) {
            let somebody = whose.front.user().is_some();
            if whose.front.follow(state) {
                changed = true;
                left |= somebody;
            }
        }
        while let Some(Ok(Some(accounts))) = whose.removed.as_ref().map(|s| s.try_recv()) {
            person::forget(&whose.state, &accounts.names);
        }
        if left {
            self.session.person_leaves(&self.emergency_number);
        }
        if changed {
            self.turn();
        }
    }

    /// From now on what the person in front has counts.
    fn turn(&mut self) -> usize {
        let Some(whose) = &self.whose else {
            return 0;
        };
        let own = person::own_folder(&whose.state, whose.front.user(), &[LOG, PREFS]);
        let refused = match own {
            Some(_) => Vec::new(),
            None => blocked_by_anybody(&whose.state),
        };
        let log = own.as_ref().map(|own| own.join(LOG));
        let bad = self.session.log.turn_to(log.as_deref(), refused);
        self.ring.path = own.map(|own| own.join(PREFS));
        if let Some(prefs) = &self.ring.path {
            self.ring.prefs = ring::load(prefs);
        }
        bad
    }
}
