//! `agent.undo` – the person takes back what the helper changed for one request (SECURITY-AUDIT
//! S-13, plan 5.5).
//!
//! For every change of the kind "changes" ([`super::agent::ToolRisk::Changes`]) whose opposite
//! it knows – a setting back to its old value, Wi-Fi, Bluetooth, airplane mode and mute back as
//! they were, the volume back, an app it opened closed again, play/pause pressed again – the
//! helper keeps the way back, per request, for a while and in memory only. What it cannot take
//! back (a screenshot, a note, a message to another device, a drive it unmounted) is named
//! [`UndoOutcome::Irreversible`]; what changed again since (by the person or anyone else) is
//! left as it is ([`UndoOutcome::ChangedSince`]). Each way back is a step of the helper like any
//! other: written to the audit log first, confirmed by the person where the step asks for it
//! (closing an app), closed where the person closed the area or the session is locked. A way
//! back is used once.
//!
//! Only the person's own surfaces ask (the shell, Settings) – never a paired device.

use crate::message::{Call, Message, Text};
use serde::{Deserialize, Serialize};

/// `agent.undo` – take back (or, with `look`, only list) the changes of one request.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Undo {
    /// The request (the number of its card, [`super::agent::Card::id`]); 0: the newest request
    /// with something to take back.
    pub request: u64,
    /// Only say what would be taken back; change nothing (for the surface's "Undo" button).
    pub look: bool,
}

/// What became of one change.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum UndoOutcome {
    /// It can be taken back ([`Undo::look`]).
    Undoable,
    /// It was taken back.
    Undone,
    /// The helper knows no way back for it.
    Irreversible,
    /// It changed again since; it is left as it is.
    ChangedSince,
    /// The way back failed or the system refused it.
    Failed,
    /// The person did not confirm the way back.
    NotConfirmed,
    /// The helper may not take it back now (area switched off, acting off, session locked).
    NotAllowed,
}

/// One change of the request and what became of it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct UndoStep {
    /// The tool of the change (stable name, e.g. `wifi`).
    pub tool: String,
    /// What became of it.
    pub outcome: UndoOutcome,
}

/// Answer to [`Undo`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Undone {
    /// The request whose changes these are (0: there is nothing to take back).
    pub request: u64,
    /// Its changes, newest first (the order they are taken back in).
    pub steps: Vec<UndoStep>,
    /// What the surface says: `agent.undo.done` (taken back, of all) or `agent.undo.nothing`.
    pub text: Text,
}

impl Message for Undo {
    const VERSION: u16 = 1;
}

impl Message for Undone {
    const VERSION: u16 = 1;
}

impl Call for Undo {
    const SERVICE: &'static str = super::agent::SERVICE;
    const METHOD: &'static str = "undo";
    type Reply = Undone;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn undo_round_trips() {
        let ask = Undo {
            request: 7,
            look: true,
        };
        assert_eq!(decode::<Undo>(&encode(&ask).unwrap()).unwrap(), ask);
        let reply = Undone {
            request: 7,
            steps: vec![UndoStep {
                tool: "wifi".into(),
                outcome: UndoOutcome::ChangedSince,
            }],
            text: Text::key("agent.undo.nothing"),
        };
        assert_eq!(decode::<Undone>(&encode(&reply).unwrap()).unwrap(), reply);
        assert_eq!((Undo::SERVICE, Undo::METHOD), ("agent", "undo"));
    }
}
