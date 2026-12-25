//! What the helper proposes by itself (OFFEN-PLAN 5.3b, "Vorschläge"): one thing at a time that
//! the person often asks for at this time of the day, as a card with "Do it" and "Not now".
//!
//! It is off until the person switches it on ([`SUGGEST_KEY`]). It comes from counters on this
//! device alone – which app they had opened, which kept set or routine started, the sound
//! switched off, and when –, never from what somebody wrote, never while incognito, and
//! switching it off deletes the counters. Nothing happens without the person's "Do it".

use crate::message::{Call, Message, Text, Topic};
use serde::{Deserialize, Serialize};

/// The setting that lets the helper propose something (off until the person switches it on).
pub const SUGGEST_KEY: &str = "assistant.suggest";

/// `agent.suggestion` – the card (not retained): shown by the shell until it is answered or
/// taken back.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Suggestion {
    /// Its number; 0: the one shown is taken back (its time is over, the screen was locked).
    pub id: u64,
    /// What is proposed (`agent.suggest.*`).
    pub text: Text,
}

impl Message for Suggestion {
    const VERSION: u16 = 1;
}

impl Topic for Suggestion {
    const TOPIC: &'static str = "agent.suggestion";
    const RETAINED: bool = false;
}

/// `agent.suggestion_answer` – the person's answer on the card (the shell only).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct SuggestionAnswer {
    /// The number of the card.
    pub id: u64,
    /// "Do it"; `false`: "Not now" – the same is not proposed again for a while, and after the
    /// third time never.
    pub yes: bool,
}

/// Answer to [`SuggestionAnswer`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SuggestionTaken {
    /// The card was still open; `false`: it was taken back before, nothing is done.
    pub taken: bool,
}

impl Message for SuggestionAnswer {
    const VERSION: u16 = 1;
}

impl Message for SuggestionTaken {
    const VERSION: u16 = 1;
}

impl Call for SuggestionAnswer {
    const SERVICE: &'static str = super::agent::SERVICE;
    const METHOD: &'static str = "suggestion_answer";
    type Reply = SuggestionTaken;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode, TextArg};

    #[test]
    fn a_suggestion_and_its_answer_round_trip() {
        let card = Suggestion {
            id: 7,
            text: Text::key("agent.suggest.start_usual")
                .with(TextArg::Verbatim("العمل".into())),
        };
        assert_eq!(decode::<Suggestion>(&encode(&card).unwrap()).unwrap(), card);
        let answer = SuggestionAnswer { id: 7, yes: true };
        let sent = encode(&answer).unwrap();
        assert_eq!(decode::<SuggestionAnswer>(&sent).unwrap(), answer);
        assert_eq!(Suggestion::TOPIC, "agent.suggestion");
        assert_eq!(SuggestionAnswer::METHOD, "suggestion_answer");
    }
}
