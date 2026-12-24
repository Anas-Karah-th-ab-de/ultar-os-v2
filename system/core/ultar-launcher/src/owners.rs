//! Whose apps run (OFFEN-PLAN 1.6). Several people can be signed in, one of them is in front
//! (`session.state`). An app runs for the person who was in front when it was started, or who
//! opened it again since; a restart after a crash changes nothing.
//!
//! * The settings service hears whom the apps in the background run for (`launcher.owners`) and
//!   answers such an app with the values of its own person, not with those of the person in
//!   front. An app with a window on the screen (`shell.windows`) is used by the person in front.
//! * When a person signs out, their windows are asked to end like any stop: the next person
//!   never finds the windows of the one before. (The shell closes the windows first and asks
//!   when an app keeps one open for unsaved work, so nothing is lost here.) A background service
//!   goes on for somebody else who is signed in, and ends with the last one.

use crate::instances::Key;
use crate::launcher::{lock, Core, Launcher};
use std::collections::BTreeMap;
use std::time::Instant;
use ultar_bus::messages::launcher::{AppOwner, Owners, Role};
use ultar_bus::messages::session::SessionState;
use ultar_bus::messages::shell::ShellWindows;
use ultar_service::log::{Level, Record};

/// Who is in front, and whom each instance runs for.
#[derive(Debug, Default)]
pub(crate) struct People {
    front: Option<String>,
    of: BTreeMap<Key, String>,
    /// The apps with a window on the screen, as the shell told.
    shown: ShellWindows,
}

impl People {
    /// The instance `key` starts, or was opened again, for the person in front.
    pub(crate) fn opened(&mut self, key: &Key) {
        match &self.front {
            Some(person) => self.of.insert(key.clone(), person.clone()),
            None => self.of.remove(key),
        };
    }

    /// The instances to end after a sign-out: those of everybody who is not signed in any
    /// more. Their background services pass to somebody who is.
    fn left(&mut self, state: &SessionState) -> Vec<Key> {
        let here = |p: &String| state.signed_in.contains(p) || state.user.as_ref() == Some(p);
        let heir = state.user.as_ref().or(state.signed_in.first());
        let mut left = Vec::new();
        for (key, person) in self.of.iter_mut().filter(|(_, person)| !here(person)) {
            match heir {
                Some(heir) if key.1 == Role::Service => person.clone_from(heir),
                _ => left.push(key.clone()),
            }
        }
        self.of.retain(|key, _| !left.contains(key));
        left
    }
}

impl Core {
    /// Whom the apps without a window on the screen run for: the person of the (hidden) window
    /// counts, else the background service's.
    fn owners(&self) -> Owners {
        let hidden = |app: &str| !self.people.shown.apps.iter().any(|shown| shown == app);
        let mut apps: BTreeMap<&str, &str> = BTreeMap::new();
        for role in [Role::Service, Role::Ui] {
            for (key, person) in self.people.of.iter().filter(|((_, r), _)| *r == role) {
                let runs = self.instances.get(key).is_some_and(|i| i.state.is_active());
                if runs && hidden(key.0.as_str()) {
                    apps.insert(key.0.as_str(), person);
                }
            }
        }
        let own = |(app, person): (&str, &str)| AppOwner {
            app: app.to_owned(),
            person: person.to_owned(),
        };
        Owners {
            apps: apps.into_iter().map(own).collect(),
        }
    }
}

impl Launcher {
    /// Whom the apps in the background run for now (`launcher.owners`).
    pub fn owners(&self) -> Owners {
        lock(&self.core).owners()
    }

    /// Takes which apps show a window (`shell.windows`; only what a shell makes).
    pub fn on_shown(&self, shown: ShellWindows) {
        if shown.is_valid() {
            lock(&self.core).people.shown = shown;
        }
    }

    /// Takes who is signed in: apps started from now on run for the person in front, and the
    /// apps of a person who signed out are asked to end. Answers how many were.
    pub fn on_people(&self, state: &SessionState) -> usize {
        let mut core = lock(&self.core);
        core.people.front.clone_from(&state.user);
        let left = core.people.left(state);
        let grace = core.config.stop_grace;
        let mut ended = 0;
        for key in left {
            let instance = core.instances.get_mut(&key);
            if let Some(i) = instance.filter(|i| i.state.is_active()) {
                i.stop(false, grace, Instant::now());
                ended += 1;
            }
        }
        drop(core);
        if ended > 0 {
            self.wake.notify_all();
            let count = u64::try_from(ended).unwrap_or(u64::MAX);
            self.logger
                .emit(Record::new(Level::Info, "launcher.signed_out").count("apps", count));
        }
        ended
    }
}
