//! Contract of the change history of `settingsd` (UI plan L6a, §3.3 "What changed?"): every
//! change of a setting with its time, who made it (the caller's bus identity) and the value
//! before, at most [`MAX_HISTORY`] entries; [`Undo`] sets the value from before again.

use super::settings::SettingValue;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Most entries kept (the oldest go first).
pub const MAX_HISTORY: usize = 500;

/// Who made a change, as the history page names it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Cause {
    /// The person (Settings, the shell's quick settings).
    Person,
    /// The helper.
    Helper,
    /// An app.
    App,
    /// A service of the system.
    System,
}

impl Cause {
    /// The cause behind a bus identity.
    pub fn of(identity: &str) -> Cause {
        match identity {
            "app.settings" | "system.shell" | "system.lock" => Cause::Person,
            "system.agentd" => Cause::Helper,
            id if id.starts_with("app.") => Cause::App,
            _ => Cause::System,
        }
    }
}

/// One change.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct HistoryEntry {
    /// Number of the change (grows, never reused while the service runs).
    pub id: u64,
    /// When, seconds since 1970 (UTC).
    pub at: u64,
    /// The setting.
    pub key: String,
    /// The value before.
    pub old: SettingValue,
    /// The value after.
    pub new: SettingValue,
    /// Who: the caller's bus identity ([`Cause::of`]).
    pub by: String,
}

/// `settings.history` – the changes, newest first.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct History {}

/// Answer to [`History`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct HistoryReply {
    /// Newest first, at most [`MAX_HISTORY`].
    pub entries: Vec<HistoryEntry>,
}

/// `settings.undo` – set the value from before change `id` again (with the caller's rights;
/// it becomes a change of its own).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Undo {
    /// The change.
    pub id: u64,
}

/// How an [`Undo`] ended.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum UndoOutcome {
    /// The value from before is in effect again.
    Done,
    /// The setting was changed again since: nothing done (the newer change is in the list).
    Stale,
    /// No such change (any more).
    Unknown,
}

/// Answer to [`Undo`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct UndoReply {
    /// The outcome.
    pub outcome: UndoOutcome,
}

impl Message for History {
    const VERSION: u16 = 1;
}
impl Message for HistoryReply {
    const VERSION: u16 = 1;
}
impl Message for Undo {
    const VERSION: u16 = 1;
}
impl Message for UndoReply {
    const VERSION: u16 = 1;
}

impl Call for History {
    const SERVICE: &'static str = "settings";
    const METHOD: &'static str = "history";
    type Reply = HistoryReply;
}

impl Call for Undo {
    const SERVICE: &'static str = "settings";
    const METHOD: &'static str = "undo";
    type Reply = UndoReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn history_round_trips_and_causes_are_named() {
        let reply = HistoryReply {
            entries: vec![HistoryEntry {
                id: 3,
                at: 1_796_000_000,
                key: "appearance.theme".into(),
                old: SettingValue::Text("dark".into()),
                new: SettingValue::Text("light".into()),
                by: "system.agentd".into(),
            }],
        };
        assert_eq!(
            decode::<HistoryReply>(&encode(&reply).unwrap()).unwrap(),
            reply
        );
        let undo = UndoReply {
            outcome: UndoOutcome::Stale,
        };
        assert_eq!(decode::<UndoReply>(&encode(&undo).unwrap()).unwrap(), undo);
        assert_eq!(Cause::of("app.settings"), Cause::Person);
        assert_eq!(Cause::of("system.agentd"), Cause::Helper);
        assert_eq!(Cause::of("app.files"), Cause::App);
        assert_eq!(Cause::of("system.displayd"), Cause::System);
        assert_eq!(<Undo as Call>::METHOD, "undo");
    }
}
