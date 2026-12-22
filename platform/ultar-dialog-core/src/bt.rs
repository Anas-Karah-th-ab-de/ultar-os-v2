//! The Bluetooth pairing question (`sysdialog.bt_pair`): a number shown for typing on the device
//! closes when the pairing ends; a number the device shows is typed here (six digits).

use super::{Answer, DialogEffect, Dialogs, Question};
use ultar_bus::messages::bluetooth::{PairConfirm, PairQuestion};

impl Dialogs {
    fn pair_question(&self) -> Option<PairQuestion> {
        match self.current().map(|e| &e.question) {
            Some(Question::BtPair(PairConfirm { question, .. })) => Some(*question),
            _ => None,
        }
    }

    /// The Bluetooth service ended the pairing it asked about (`bluetooth.state.pairing`
    /// is no longer running): a passkey shown for typing closes – the pairing went on
    /// without a click, so the answer is "go on"; a number still to be typed here closes with
    /// "no" (nothing to type for any more).
    pub fn pairing_over(&mut self) -> Vec<DialogEffect> {
        match self.pair_question() {
            Some(PairQuestion::Show(_)) => self.answer(Answer::BtPair(true)),
            Some(PairQuestion::Type) => self.answer(Answer::BtPair(false)),
            _ => Vec::new(),
        }
    }

    /// The shown question wants the number the device shows.
    pub fn passkey_wanted(&self) -> bool {
        self.pair_question() == Some(PairQuestion::Type)
    }

    /// The person entered `text` for the number the device shows: exactly six digits answer
    /// the question; anything else answers nothing (`None`: the view says so, the question
    /// stays).
    pub fn submit_passkey(&mut self, text: &str) -> Option<Vec<DialogEffect>> {
        let digits = text.trim();
        let ok = self.passkey_wanted()
            && digits.len() == 6
            && digits.bytes().all(|b| b.is_ascii_digit());
        let n = digits.parse::<u32>().ok().filter(|_| ok)?;
        Some(self.answer(Answer::BtPasskey(n)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::sysdialog::ANSWER_WITHIN_MS;

    fn pairing(question: PairQuestion) -> Question {
        Question::BtPair(PairConfirm {
            device_name: "Keyboard K380".into(),
            address: "AA:BB:CC:DD:EE:FF".into(),
            kind: ultar_bus::messages::bluetooth::DeviceKind::Keyboard,
            question,
        })
    }

    #[test]
    fn pairing_is_asked_answered_and_safe_when_unanswered() {
        let mut d = Dialogs::default();
        d.ask(1, pairing(PairQuestion::Compare(42)), 0);
        assert_eq!(
            d.pairing_over(),
            Vec::new(),
            "a comparison waits for the person"
        );
        assert_eq!(
            d.answer(Answer::BtPair(true)),
            vec![DialogEffect::Reply(1, Answer::BtPair(true))]
        );
        d.ask(2, pairing(PairQuestion::Consent), 0);
        assert_eq!(
            d.tick(ANSWER_WITHIN_MS),
            vec![DialogEffect::Reply(2, Answer::BtPair(false))],
            "unanswered: no pairing"
        );
        d.ask(3, pairing(PairQuestion::Show(7)), 0);
        assert_eq!(
            d.pairing_over(),
            vec![DialogEffect::Reply(3, Answer::BtPair(true))],
            "the typed number ended it: the dialog closes"
        );
        d.ask(4, pairing(PairQuestion::Show(7)), 0);
        assert_eq!(
            d.dismiss(),
            vec![DialogEffect::Reply(4, Answer::BtPair(false))]
        );
    }

    #[test]
    fn a_number_shown_by_the_device_is_typed_here() {
        let mut d = Dialogs::default();
        d.ask(5, pairing(PairQuestion::Type), 0);
        assert!(d.passkey_wanted());
        for wrong in ["", "12345", "1234567", "12a456", "-12345"] {
            assert_eq!(d.submit_passkey(wrong), None, "{wrong:?} is no answer");
        }
        assert!(d.passkey_wanted(), "the question stays");
        assert_eq!(
            d.submit_passkey(" 004321 "),
            Some(vec![DialogEffect::Reply(5, Answer::BtPasskey(4321))])
        );
        assert!(!d.passkey_wanted());
        // unanswered or over: "no", never a number
        d.ask(6, pairing(PairQuestion::Type), 0);
        assert_eq!(
            d.tick(ANSWER_WITHIN_MS),
            vec![DialogEffect::Reply(6, Answer::BtPair(false))]
        );
        d.ask(7, pairing(PairQuestion::Type), 0);
        assert_eq!(
            d.pairing_over(),
            vec![DialogEffect::Reply(7, Answer::BtPair(false))]
        );
        // a number for another question is no answer
        d.ask(8, pairing(PairQuestion::Compare(1)), 0);
        assert_eq!(d.submit_passkey("123456"), None);
    }
}
