//! The book as it was kept before events had a place, a repetition and a time zone
//! (`<name>.cal`). It is still read; what is changed goes into the new file beside it.

use serde::{Deserialize, Serialize};
use ultar_bus::messages::calendar::{Date, Entry, MAX_EVENTS};

/// One stored event.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Event {
    /// Id.
    pub id: u64,
    /// Day.
    pub date: Date,
    /// Start minute.
    pub start_minute: u16,
    /// Length in minutes.
    pub duration_minutes: u16,
    /// Title.
    pub title: String,
}

/// One person's events.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Book {
    /// The largest id given so far.
    pub next_id: u64,
    /// The events.
    pub events: Vec<Event>,
}

impl Book {
    /// The events as they are kept now: at the same wall time wherever the person is.
    /// `None`: the file is not in order.
    pub fn entries(self) -> Option<(u64, Vec<(u64, Entry)>)> {
        let last = self.next_id;
        if self.events.len() > MAX_EVENTS || self.events.iter().any(|e| e.id > last) {
            return None;
        }
        let events = self.events.into_iter().map(|e| {
            let entry = Entry {
                title: e.title,
                date: e.date,
                start_minute: e.start_minute,
                duration_minutes: e.duration_minutes.into(),
                ..Entry::default()
            };
            (e.id, entry)
        });
        Some((last, events.collect()))
    }
}
