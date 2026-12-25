//! Contract of the Store's background service (`store`, OFFEN-PLAN 5.5a): looking for apps in
//! the signed catalogue it has loaded. Only looking – there is no call that installs, updates
//! or removes: those stay steps of the person in the Store's window. Only the helper asks (bus
//! policy).

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "store";
/// Longest words of a search, in bytes.
pub const MAX_WORDS: usize = 200;
/// Most apps of one answer.
pub const MAX_FOUND: usize = 8;
/// Longest name or summary in an answer, in characters.
pub const MAX_TEXT: usize = 200;

/// `Service(code)`: no words, too long, or control characters in them.
pub const ERROR_WORDS: u32 = 1;
/// `Service(code)`: the service has no catalogue yet (it loads it a while after the sign-in).
pub const ERROR_NO_CATALOG: u32 = 2;

/// Whether `words` may be looked for: some, not too long, on one line.
pub fn words_ok(words: &str) -> bool {
    !words.trim().is_empty() && words.len() <= MAX_WORDS && !words.chars().any(char::is_control)
}

/// `store.search` – the apps of the catalogue that fit `words`, best first.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Search {
    /// A name, a file type (`.xlsx`) or a word of the description, in any catalogue language.
    pub words: String,
}

/// One app of the catalogue.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Found {
    /// Its id (what `store://app/<id>` opens).
    pub id: String,
    /// Its name in the person's language (data of the publisher).
    pub name: String,
    /// What it does, in one sentence (data of the publisher).
    pub summary: String,
    /// Who publishes it.
    pub publisher: String,
}

/// Answer to [`Search`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct SearchReply {
    /// At most [`MAX_FOUND`] apps.
    pub apps: Vec<Found>,
}

impl Message for Search {
    const VERSION: u16 = 1;
}
impl Message for SearchReply {
    const VERSION: u16 = 1;
}
impl Call for Search {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "search";
    type Reply = SearchReply;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_some_words_on_one_line_are_looked_for() {
        assert!(words_ok("جدول") && words_ok(".xlsx"));
        for bad in ["", "  ", "a\nb", &"x".repeat(MAX_WORDS + 1)] {
            assert!(!words_ok(bad), "{bad:?}");
        }
    }
}
