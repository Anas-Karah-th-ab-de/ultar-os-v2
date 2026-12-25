//! `sysdialog.owner` – is it really the person in front? Asked when something that is meant for
//! them alone is in doubt; the person types their own PIN (their password when they have none).
//! The secret goes from the dialog to `auth.verify`, never to the caller. While there is no
//! reader for a finger or a face this is the way to say "it is me" (OFFEN-PLAN 5.6).
//!
//! The answer carries no [`Grant`](super::Grant): it says who is there, it allows no action.

use super::{AuthenticateReply, SERVICE};
use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// What is in doubt; the dialog has the words for each.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Doubt {
    /// Voice control heard a request in another voice than the one the person trained.
    Voice,
}

/// The question. Voice control alone may ask it (bus policy, and the dialog itself).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct AskOwner {
    /// Why it is asked.
    pub doubt: Doubt,
}

impl Message for AskOwner {
    const VERSION: u16 = 1;
}

impl Call for AskOwner {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "owner";
    type Reply = AuthenticateReply;
}
