//! What a question of the dialog service is answered with on the bus.

use super::DialogApp;
use crate::dialog::{Answer, Question};
use ultar_bus::messages::agent_memory::ForgetReply;
use ultar_bus::messages::bluetooth::PairConfirmReply;
use ultar_bus::messages::docsign::DocSignReply;
use ultar_bus::messages::print::PrintAnswer;
use ultar_bus::messages::sysdialog::{Decision, PermissionReply};
use ultar_bus::messages::volumes_crypt::DrivePassword;

impl DialogApp {
    /// Answers the caller of question `id`.
    pub(super) fn reply(&mut self, id: u64, answer: Answer) {
        let Some(call) = self.calls.remove(&id) else {
            return;
        };
        let _ = match answer {
            Answer::Permission(decision) => call.reply(&PermissionReply { decision }),
            Answer::Authenticate(reply) => call.reply(&reply),
            Answer::Keep(_) | Answer::Consent(_) => call.reply(&PermissionReply {
                decision: Decision::Deny,
            }),
            Answer::BtPair(accept) => call.reply(&PairConfirmReply {
                accept,
                passkey: None,
            }),
            Answer::BtPasskey(n) => call.reply(&PairConfirmReply {
                accept: true,
                passkey: Some(n),
            }),
            Answer::Handoff(decision) => call.reply(&decision),
            Answer::DocSign(accept) => call.reply(&DocSignReply { accept }),
            Answer::Print(accept) => call.reply(&PrintAnswer { accept }),
            Answer::Forget(forget) => call.reply(&ForgetReply { forget }),
            Answer::DrivePassword(password) => call.reply(&DrivePassword { password }),
        };
    }
}

/// The answer "Allow" / "Pair" / "Sign" / "Print" / "Forget" gives for `question` (an offer
/// of another device: `Dialogs::accept_offer`).
pub(super) fn accept(question: Option<&Question>) -> Answer {
    match question {
        Some(Question::BtPair(_)) => Answer::BtPair(true),
        Some(Question::DocSign(_)) => Answer::DocSign(true),
        Some(Question::Print(_)) => Answer::Print(true),
        Some(Question::Forget(_)) => Answer::Forget(true),
        Some(Question::Consent(_)) => Answer::Consent(true),
        _ => Answer::Permission(Decision::AllowOnce),
    }
}
