//! The question whether an app gets a right its signed manifest declares (part of
//! [`super::launcher`], re-exported there; OFFEN-PLAN 3.18): the launcher asks the person in the
//! system dialog and gives the right on "Allow". Nobody gives an app a right with this call but
//! the person.

use super::launcher::SERVICE;
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// `launcher.ask_right` – may the app have this right? An app asks for itself, from its window,
/// when it needs the right for the first time (`docs/referenz/APP-REGELN.md`). Who may take rights back
/// (`launcher.revoke`: Settings) may have the person asked for any app. The answer comes when the
/// person decided: wait `sysdialog::CALL_TIMEOUT_MS`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AskRight {
    /// The app; `None`: the caller itself.
    pub app: Option<String>,
    /// The right, by the name its manifest and `launcher.permissions` give it.
    pub permission: String,
}

/// Answer to [`AskRight`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct AskRightReply {
    /// The app has the right (it had it, or the person allowed it now).
    pub granted: bool,
    /// The app runs without it: it takes effect when the app is started again. What a cell may
    /// reach is fixed when it starts.
    pub next_start: bool,
}

impl Message for AskRight {
    const VERSION: u16 = 1;
}
impl Message for AskRightReply {
    const VERSION: u16 = 1;
}

impl Call for AskRight {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "ask_right";
    type Reply = AskRightReply;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn the_question_and_its_answer_round_trip() {
        for app in [None, Some("acme.game".to_owned())] {
            let ask = AskRight {
                app,
                permission: "network.local".into(),
            };
            assert_eq!(decode::<AskRight>(&encode(&ask).unwrap()).unwrap(), ask);
        }
        let reply = AskRightReply {
            granted: true,
            next_start: true,
        };
        let back = decode::<AskRightReply>(&encode(&reply).unwrap()).unwrap();
        assert_eq!(back, reply);
        assert!(!AskRightReply::default().granted, "no answer is no right");
        assert_eq!(<AskRight as Call>::METHOD, "ask_right");
    }
}
