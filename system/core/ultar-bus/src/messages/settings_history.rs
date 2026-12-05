//! Contract of the change history of `settingsd` (UI plan L6a, §3.3 "What changed?"): every
//! change of a setting with its time, who made it (the caller's bus identity) and the value
//! before, every right granted or taken back and every app installed or removed, at most
//! [`MAX_HISTORY`] entries (kept on disk, the oldest go first); [`Undo`] sets the value of a
//! setting from before again. A right is taken back where it is managed (`launcher.revoke`);
//! an installation is never undone without the person's confirmation.
//!
//! | Name | Kind | Owner |
//! |---|---|---|
//! | `settings.history` / `settings.undo` | calls | `settingsd` |
//! | `history.record` | call (system services only: the launcher) | `settingsd` |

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

/// What an entry is about.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum Subject {
    /// A setting: `key` is its key.
    Setting,
    /// A permission of an app: `key` is its name, `old`/`new` whether it was granted.
    Permission {
        /// The app's launcher id.
        app: String,
    },
    /// An app: `key` is its launcher id, `old`/`new` whether it was installed.
    App,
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
    /// What it is about.
    pub subject: Subject,
}

/// What a system service reports to the history.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum Recorded {
    /// A permission of an app was granted (`granted`) or taken back.
    Permission {
        /// The app's launcher id.
        app: String,
        /// The permission's name.
        permission: String,
        /// Granted now.
        granted: bool,
    },
    /// An app was installed (`installed`) or removed.
    App {
        /// The app's launcher id.
        app: String,
        /// Installed now.
        installed: bool,
    },
}

/// `history.record` – a system service reports a change it made (only system services may
/// call it: bus policy, and settingsd refuses any other identity).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Record {
    /// What changed.
    pub what: Recorded,
    /// Who asked the service for it (the bus identity of its caller).
    pub by: String,
}

/// Answer to [`Record`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct RecordReply {
    /// Number of the entry.
    pub id: u64,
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
/// Version 2: every entry names its [`Subject`].
impl Message for HistoryReply {
    const VERSION: u16 = 2;
}
impl Message for Record {
    const VERSION: u16 = 1;
}
impl Message for RecordReply {
    const VERSION: u16 = 1;
}

impl Call for Record {
    const SERVICE: &'static str = "history";
    const METHOD: &'static str = "record";
    type Reply = RecordReply;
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
                subject: Subject::Setting,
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
        let record = Record {
            what: Recorded::Permission {
                app: "camera".into(),
                permission: "network".into(),
                granted: true,
            },
            by: "system.shell".into(),
        };
        assert_eq!(decode::<Record>(&encode(&record).unwrap()).unwrap(), record);
        assert_eq!(
            (<Record as Call>::SERVICE, <Record as Call>::METHOD),
            ("history", "record")
        );
    }
}
