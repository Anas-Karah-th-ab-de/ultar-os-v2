//! Another person is in front ([`crate::person`], OFFEN-PLAN 5.3a): the helper turns to what it
//! keeps for them and to what they allow it.

use super::{AgentService, Front, Kept, Limits};
use crate::activity::Log;
use crate::flows::Store;
use crate::habits::Habits;
use crate::memory::Book;
use crate::person;
use std::sync::atomic::Ordering;
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::settings::PersonValues;
use ultar_bus::RawEvent;
use ultar_svckit::Bus;

impl Front {
    /// Whether the settings in effect are those of the person in front: the settings service
    /// says whose they are after the last change of a change of persons.
    pub(super) fn has_own_values(&self) -> bool {
        self.values
            .as_ref()
            .is_none_or(|whose| *whose == self.person)
    }
}

impl AgentService {
    /// `settings.person`: whose values the settings are now. Those of the person in front are
    /// read now and no earlier – until then they were those of the person before, who may have
    /// allowed more.
    pub(super) fn follow_values(&mut self, event: &RawEvent, bus: &Bus<'_, Self>) {
        if let Ok(values) = event.decode::<PersonValues>() {
            self.front.values = Some(values.user);
            self.read_settings(bus);
        }
    }

    /// `session.state`: who is in front. What the person before had running is stopped (its
    /// answer would come to somebody else), then nothing of theirs is left: notes, tasks,
    /// flows, the list, the ways back, flows that wait – and what they allowed. Until the
    /// settings of the new person are read the helper only looks and writes nothing down.
    pub(super) fn follow_person(&mut self, event: &RawEvent, bus: &Bus<'_, Self>) {
        let Ok(state) = event.decode::<SessionState>() else {
            return;
        };
        if state.user == self.front.person {
            return;
        }
        self.cancel(bus);
        std::mem::take(&mut self.front.gone).store(true, Ordering::SeqCst);
        self.take_suggestion_back(bus);
        self.suggest = Default::default();
        self.front.person = state.user;
        let person = self.front.person.as_deref();
        let home = person.and_then(|name| person::home(self.front.dir.as_deref()?, name));
        self.log = Log::open(home.as_deref());
        self.kept = home.map(|dir| Kept {
            flows: Store::open(&dir),
            memory: Book::open(&dir),
            habits: Habits::open(&dir),
        });
        self.guard.undo = Default::default();
        self.triggers.forget_flows();
        self.front.era += 1;
        self.front.settings_known = false;
        // (the first person after the start: incognito is switched off, `reset_incognito`)
        self.incognito.on = self.incognito.reset;
        self.limits = Limits {
            read_only: true,
            ..Limits::default()
        };
        self.publish_reach(bus);
        bus.retain(self.log.list());
        self.read_settings(bus);
    }
}
