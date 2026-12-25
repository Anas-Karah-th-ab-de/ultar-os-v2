//! The change history (UI plan L6a, "What changed?"): every change of a setting made through
//! `settings.set`, `settings.reset` or `settings.undo`, with its time, the caller's bus
//! identity and the value before; every right granted or taken back and every app installed
//! or removed (`history.record`, from the launcher). At most [`MAX_HISTORY`] entries, the
//! oldest go first; kept on disk ([`crate::history_store`]) so it survives a restart. The
//! value of a secret never enters it ([`is_secret`]).

use crate::value::Value;
use std::collections::VecDeque;
use ultar_bus::messages::settings_history::{HistoryEntry, Recorded, Subject, MAX_HISTORY};

/// Words of a key that name a secret: a text under such a key is never kept.
pub const SECRET_WORDS: [&str; 7] = [
    "password",
    "passphrase",
    "secret",
    "token",
    "psk",
    "private_key",
    "pin_code",
];

/// Whether `value` of `key` is a secret: a text or list under a key with a word of
/// [`SECRET_WORDS`] (a switch such as `sharing.files.password` – "ask for a password" – is
/// not one).
pub fn is_secret(key: &str, value: &Value) -> bool {
    matches!(value, Value::Str(_) | Value::List(_))
        && key
            .split('.')
            .any(|word| SECRET_WORDS.iter().any(|s| word.contains(s)))
}

/// One kept change.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Number of the change.
    pub id: u64,
    /// Seconds since 1970.
    pub at: u64,
    /// The setting, the right or the app.
    pub key: String,
    /// The value before.
    pub old: Value,
    /// The value after.
    pub new: Value,
    /// The caller's bus identity.
    pub by: String,
    /// What it is about.
    pub subject: Subject,
    /// The person whose own value changed (OFFEN-PLAN 1.6): only that person sees the change
    /// and may take it back. `None`: a device-wide value, a right, an app, or a change while
    /// nobody was signed in (and every change kept before values were kept per person).
    pub person: Option<String>,
}

/// The kept changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    changes: VecDeque<Change>,
    next: u64,
    /// Changed since it was last written to disk.
    dirty: bool,
}

impl History {
    fn keep(&mut self, mut change: Change) -> u64 {
        self.next += 1;
        change.id = self.next;
        if self.changes.len() >= MAX_HISTORY {
            self.changes.pop_front();
        }
        self.changes.push_back(change);
        self.dirty = true;
        self.next
    }

    /// Keeps a change of a setting (the oldest goes when [`MAX_HISTORY`] are kept); a
    /// secret is not kept at all (`None`).
    pub fn record(&mut self, at: u64, key: &str, old: Value, new: Value, by: &str) -> Option<u64> {
        self.record_for(at, key, old, new, by, None)
    }

    /// Like [`History::record`], for a value of `person` (`None`: shared).
    pub fn record_for(
        &mut self,
        at: u64,
        key: &str,
        old: Value,
        new: Value,
        by: &str,
        person: Option<String>,
    ) -> Option<u64> {
        if is_secret(key, &old) || is_secret(key, &new) {
            return None;
        }
        Some(self.keep(Change {
            id: 0,
            at,
            key: key.to_owned(),
            old,
            new,
            by: by.to_owned(),
            subject: Subject::Setting,
            person,
        }))
    }

    /// Keeps what a system service reported.
    pub fn record_event(&mut self, at: u64, what: Recorded, by: &str) -> u64 {
        let (key, now, subject) = match what {
            Recorded::Permission {
                app,
                permission,
                granted,
            } => (permission, granted, Subject::Permission { app }),
            Recorded::App { app, installed } => (app, installed, Subject::App),
        };
        self.keep(Change {
            id: 0,
            at,
            key,
            old: Value::Bool(!now),
            new: Value::Bool(now),
            by: by.to_owned(),
            subject,
            person: None,
        })
    }

    /// The change `id`, if still kept.
    pub fn get(&self, id: u64) -> Option<&Change> {
        self.changes.iter().find(|c| c.id == id)
    }

    /// The change `id` if `person` may see it: a shared one, or one of `person`'s own values.
    pub fn get_for(&self, id: u64, person: Option<&str>) -> Option<&Change> {
        self.get(id).filter(|c| visible(c, person))
    }

    /// The changes `person` may see (`None`: nobody signed in), newest first: another
    /// person's own values never show.
    pub fn entries_for(&self, person: Option<&str>) -> Vec<HistoryEntry> {
        self.changes
            .iter()
            .rev()
            .filter(|c| visible(c, person))
            .map(entry)
            .collect()
    }

    /// Whose own value each change was (for the file; only changes with a person).
    pub fn persons(&self) -> Vec<(u64, String)> {
        self.changes
            .iter()
            .filter_map(|c| c.person.clone().map(|p| (c.id, p)))
            .collect()
    }

    /// Notes again whose value the kept changes were (read from the file).
    pub fn set_persons(&mut self, persons: Vec<(u64, String)>) {
        for (id, person) in persons {
            if let Some(change) = self.changes.iter_mut().find(|c| c.id == id) {
                change.person = Some(person);
            }
        }
    }

    /// The accounts `names` were removed: the changes of their own values go.
    pub fn forget_persons(&mut self, names: &[String]) {
        let before = self.changes.len();
        self.changes
            .retain(|c| c.person.as_ref().is_none_or(|p| !names.contains(p)));
        self.dirty |= self.changes.len() != before;
    }

    /// Number of kept changes.
    pub fn len(&self) -> usize {
        self.changes.len()
    }

    /// Whether nothing is kept.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Whether it changed since [`History::saved`].
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// It was written to disk.
    pub fn saved(&mut self) {
        self.dirty = false;
    }

    /// The changes as the bus carries them, newest first.
    /// Every change, whoever it belongs to (for the file).
    pub fn entries(&self) -> Vec<HistoryEntry> {
        self.changes.iter().rev().map(entry).collect()
    }

    /// The history of `entries` (newest first, as [`History::entries`] gives them); numbers
    /// go on after the highest one. Secrets that an older file may hold are dropped.
    pub fn from_entries(entries: Vec<HistoryEntry>) -> History {
        let mut changes: VecDeque<Change> = entries
            .into_iter()
            .rev()
            .map(|e| Change {
                id: e.id,
                at: e.at,
                key: e.key,
                old: e.old.into(),
                new: e.new.into(),
                by: e.by,
                subject: e.subject,
                person: None,
            })
            .filter(|c| !(is_secret(&c.key, &c.old) || is_secret(&c.key, &c.new)))
            .collect();
        while changes.len() > MAX_HISTORY {
            changes.pop_front();
        }
        let next = changes.iter().map(|c| c.id).max().unwrap_or(0);
        History {
            changes,
            next,
            dirty: false,
        }
    }
}

fn visible(change: &Change, person: Option<&str>) -> bool {
    change.person.is_none() || change.person.as_deref() == person
}

fn entry(c: &Change) -> HistoryEntry {
    HistoryEntry {
        id: c.id,
        at: c.at,
        key: c.key.clone(),
        old: (&c.old).into(),
        new: (&c.new).into(),
        by: c.by.clone(),
        subject: c.subject.clone(),
    }
}

/// Seconds since 1970 now (0 when the clock is before it).
pub fn wall_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_history_is_bounded_and_newest_first() {
        let mut h = History::default();
        assert!(h.is_empty());
        for i in 0..(MAX_HISTORY as i64 + 5) {
            h.record(10, "k", Value::Int(i), Value::Int(i + 1), "app.settings");
        }
        assert_eq!(h.len(), MAX_HISTORY);
        assert!(h.get(1).is_none(), "the oldest went first");
        let entries = h.entries();
        assert_eq!(entries.len(), MAX_HISTORY);
        assert!(entries[0].id > entries[1].id);
        assert_eq!(
            h.get(entries[0].id).map(|c| c.by.as_str()),
            Some("app.settings")
        );
        assert!(wall_seconds() > 1_700_000_000);
        let again = History::from_entries(entries.clone());
        assert_eq!(again.entries(), entries, "the same after a restart");
    }

    #[test]
    fn a_secret_never_enters_the_history() {
        let mut h = History::default();
        let typed = Value::text("hunter2");
        assert_eq!(
            h.record(
                1,
                "vpn.office.password",
                Value::text(""),
                typed,
                "app.settings"
            ),
            None
        );
        assert_eq!(
            h.record(
                1,
                "cloud.api_token",
                Value::text("a"),
                Value::text("b"),
                "system.x"
            ),
            None
        );
        let ask = h.record(
            1,
            "sharing.files.password",
            Value::Bool(false),
            Value::Bool(true),
            "app.settings",
        );
        assert!(ask.is_some(), "a switch is no secret");
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn a_persons_own_change_is_seen_only_by_that_person() {
        let mut h = History::default();
        let shared = h
            .record(
                1,
                "power.mode",
                Value::text("a"),
                Value::text("b"),
                "app.settings",
            )
            .unwrap();
        let anna = h
            .record_for(
                2,
                "appearance.theme",
                Value::text("dark"),
                Value::text("light"),
                "app.settings",
                Some("anna".into()),
            )
            .unwrap();
        let ids = |p: Option<&str>| h.entries_for(p).iter().map(|e| e.id).collect::<Vec<_>>();
        assert_eq!(ids(Some("anna")), [anna, shared]);
        // counter-check: another person and the sign-in screen see only the shared change
        assert_eq!(ids(Some("bert")), [shared]);
        assert_eq!(ids(None), [shared]);
        assert!(h.get_for(anna, Some("bert")).is_none());
        assert!(h.get_for(anna, Some("anna")).is_some());
        assert_eq!(h.persons(), [(anna, "anna".to_owned())]);
        let mut again = History::from_entries(h.entries());
        assert_eq!(
            ids(Some("bert")).len() + 1,
            again.entries_for(Some("bert")).len()
        );
        again.set_persons(h.persons());
        assert_eq!(again.entries_for(Some("bert")).len(), 1);
        // her account is removed: her own change goes, the shared ones stay
        again.saved();
        again.forget_persons(&["nobody".into()]);
        assert!(!again.is_dirty());
        again.forget_persons(&["anna".into()]);
        assert!(again.is_dirty() && again.persons().is_empty());
        assert_eq!(again.entries_for(Some("anna")).len(), 1);
    }

    #[test]
    fn rights_and_apps_are_kept_with_what_they_are_about() {
        let mut h = History::default();
        let grant = Recorded::Permission {
            app: "camera".into(),
            permission: "network".into(),
            granted: true,
        };
        let id = h.record_event(5, grant, "system.shell");
        let change = h.get(id).unwrap();
        assert_eq!(
            change.subject,
            Subject::Permission {
                app: "camera".into()
            }
        );
        assert_eq!(
            (change.old.clone(), change.new.clone()),
            (Value::Bool(false), Value::Bool(true))
        );
        let app = Recorded::App {
            app: "notes".into(),
            installed: true,
        };
        let id = h.record_event(6, app, "app.store");
        assert_eq!(h.get(id).unwrap().key, "notes");
        assert!(h.is_dirty());
    }
}
