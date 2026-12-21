//! An app's updates and the way back (part of the launcher's contract, see
//! [`super::launcher`]; OFFEN-PLAN 2.13): which versions the launcher installed, and the
//! version before the last update that it keeps so the person can go back to it.
//!
//! `history` is a query (the policy decides who may call it). `rollback` changes what is
//! installed: like `install` it needs [`super::launcher::ADMIN_METHOD`] or
//! [`super::launcher::STORE_METHOD`]; for the Store the launcher asks an administrator first,
//! every time (going back is never an update "without new rights").

use super::launcher::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Most entries one [`HistoryReply`] holds (the launcher keeps no more per app).
pub const MAX_HISTORY: usize = 32;

/// What happened to the app.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum HistoryKind {
    /// Installed (also again after a removal).
    Installed,
    /// Updated to a higher version (or the same version installed again).
    Updated,
    /// Went back to the version before ([`Rollback`]).
    RolledBack,
    /// Removed.
    Removed,
}

impl HistoryKind {
    /// Stable lower-case word (also the word in the launcher's history file).
    pub const fn word(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Updated => "updated",
            Self::RolledBack => "rolled-back",
            Self::Removed => "removed",
        }
    }

    /// The kind of `word`.
    pub fn from_word(word: &str) -> Option<Self> {
        [
            Self::Installed,
            Self::Updated,
            Self::RolledBack,
            Self::Removed,
        ]
        .into_iter()
        .find(|k| k.word() == word)
    }
}

/// One line of an app's history.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct HistoryEntry {
    /// When (seconds since 1970, UTC, the launcher's clock).
    pub at: u64,
    /// What happened.
    pub kind: HistoryKind,
    /// The version the app had afterwards (for [`HistoryKind::Removed`]: the one removed).
    pub version: String,
}

/// `launcher.history` – what the launcher installed of `app`, oldest first, and whether it
/// can go back.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct History {
    /// App id.
    pub app: String,
}

/// Answer to [`History`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct HistoryReply {
    /// At most [`MAX_HISTORY`] entries, oldest first (older ones were dropped).
    pub entries: Vec<HistoryEntry>,
    /// The version [`Rollback`] would go back to now; `None`: there is none (never
    /// updated, the version before was freed, the app is not installed, or its signer is
    /// not the installed version's).
    pub rollback: Option<String>,
}

/// `launcher.rollback` – the installed app goes back to the version before its last update,
/// which the launcher kept: its program directory and its verified manifest. The app must
/// not run; its data, user id and – as far as the version before declares them – its grants
/// stay. The version that is replaced is not kept (it comes back as an update).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Rollback {
    /// App id.
    pub app: String,
}

/// Answer to [`Rollback`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct RollbackReply {
    /// App id.
    pub app: String,
    /// The version installed now.
    pub version: String,
}

impl Message for History {
    const VERSION: u16 = 1;
}
impl Message for HistoryReply {
    const VERSION: u16 = 1;
}
impl Message for Rollback {
    const VERSION: u16 = 1;
}
impl Message for RollbackReply {
    const VERSION: u16 = 1;
}

impl Call for History {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "history";
    type Reply = HistoryReply;
}

impl Call for Rollback {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "rollback";
    type Reply = RollbackReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode_versioned, encode};

    fn round<T>(value: &T)
    where
        T: Message + Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let back: T = decode_versioned(T::VERSION, &encode(value).unwrap()).unwrap();
        assert_eq!(&back, value);
    }

    #[test]
    fn the_history_messages_round_trip_and_name_their_methods() {
        round(&History {
            app: "acme.game".into(),
        });
        round(&HistoryReply {
            entries: vec![HistoryEntry {
                at: 1_800_000_000,
                kind: HistoryKind::RolledBack,
                version: "1.0.0".into(),
            }],
            rollback: Some("0.9".into()),
        });
        round(&HistoryReply::default());
        round(&Rollback {
            app: "camera".into(),
        });
        round(&RollbackReply {
            app: "camera".into(),
            version: "1.4.0".into(),
        });
        assert_eq!(<History as Call>::METHOD, "history");
        assert_eq!(<Rollback as Call>::METHOD, "rollback");
        assert_eq!(<Rollback as Call>::SERVICE, "launcher");
        for kind in [
            HistoryKind::Installed,
            HistoryKind::Updated,
            HistoryKind::RolledBack,
            HistoryKind::Removed,
        ] {
            assert_eq!(HistoryKind::from_word(kind.word()), Some(kind));
        }
        assert_eq!(HistoryKind::from_word("Installed"), None);
    }
}
