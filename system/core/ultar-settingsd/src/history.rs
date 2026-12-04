//! The change history (UI plan L6a, "What changed?"): every change of a setting made through
//! `settings.set`, `settings.reset` or `settings.undo`, with its time, the caller's bus
//! identity and the value before; at most [`MAX_HISTORY`] entries, the oldest go first.
//! Kept in memory while the service runs.

use crate::value::Value;
use std::collections::VecDeque;
use ultar_bus::messages::settings_history::{HistoryEntry, MAX_HISTORY};

/// One kept change.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Number of the change.
    pub id: u64,
    /// Seconds since 1970.
    pub at: u64,
    /// The setting.
    pub key: String,
    /// The value before.
    pub old: Value,
    /// The value after.
    pub new: Value,
    /// The caller's bus identity.
    pub by: String,
}

/// The kept changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    changes: VecDeque<Change>,
    next: u64,
}

impl History {
    /// Keeps a change (the oldest goes when [`MAX_HISTORY`] are kept).
    pub fn record(&mut self, at: u64, key: &str, old: Value, new: Value, by: &str) -> u64 {
        self.next += 1;
        if self.changes.len() >= MAX_HISTORY {
            self.changes.pop_front();
        }
        self.changes.push_back(Change {
            id: self.next,
            at,
            key: key.to_owned(),
            old,
            new,
            by: by.to_owned(),
        });
        self.next
    }

    /// The change `id`, if still kept.
    pub fn get(&self, id: u64) -> Option<&Change> {
        self.changes.iter().find(|c| c.id == id)
    }

    /// Number of kept changes.
    pub fn len(&self) -> usize {
        self.changes.len()
    }

    /// Whether nothing is kept.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// The changes as the bus carries them, newest first.
    pub fn entries(&self) -> Vec<HistoryEntry> {
        self.changes
            .iter()
            .rev()
            .map(|c| HistoryEntry {
                id: c.id,
                at: c.at,
                key: c.key.clone(),
                old: (&c.old).into(),
                new: (&c.new).into(),
                by: c.by.clone(),
            })
            .collect()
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
    }
}
