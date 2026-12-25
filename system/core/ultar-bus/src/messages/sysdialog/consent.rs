//! `sysdialog.consent` – may the helper do this one thing? For what the person does without a
//! password too (open an app, write into a document, send a message, restart): "allow" or
//! "deny" in the trusted frame. What is an administrator's matter (installing software, the
//! settings of the sensitive panels, a flow that starts by itself) asks for the password
//! ([`super::Authenticate`]).
//!
//! Everything else is as there: the dialog shows the text made from the subject, only a person at
//! the device can answer (no app, no reader and not the helper operates a system dialog; while
//! the session is locked it does not show), nobody's answer is "deny", and "allow" gives a
//! [`Grant`](super::Grant) for exactly this subject, once, for a minute.

use super::{ActionSubject, AuthenticateReply, SERVICE};
use crate::message::{Call, Message, Text};
use serde::{Deserialize, Serialize};

/// The question. The helper alone may ask it (bus policy, and the dialog itself).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AskConsent {
    /// Application id of the requester.
    pub app_id: String,
    /// Name shown in the trusted frame.
    pub app_name: String,
    /// The exact action: what the dialog shows and what the grant is for.
    pub subject: ActionSubject,
    /// Why it is asked, when the action alone does not say it (the helper read words of
    /// others before).
    pub why: Option<Text>,
}

impl Message for AskConsent {
    const VERSION: u16 = 1;
}

impl Call for AskConsent {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "consent";
    type Reply = AuthenticateReply;
}
