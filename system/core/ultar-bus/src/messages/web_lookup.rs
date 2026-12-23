//! Contract of looking something up in the internet for the helper (`web`, OFFEN-PLAN 5.3c). The
//! browser's own program, started with `--helper` in the browser's cell, offers it: the helper
//! itself has no way out. Only the helper calls it (bus policy), and only after the person saw
//! the exact words in the system dialog and said yes – every single time.
//!
//! The words go to a search engine through the browser's anonymity layer (Tor), never straight;
//! an `https://` address is opened the same way. Addresses of this device and the local network
//! are refused. The answer's text names each source on a line of its own, `[1] https://… ·
//! <title>`, with every line of the page indented below it
//! ([`crate::messages::doc_actions::sources`]).

use crate::message::{Call, Message};
use crate::messages::doc_actions::Told;
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "web";
/// The app whose program offers it (launcher id).
pub const APP: &str = "browser";
/// Longest words or address, in bytes.
pub const MAX_WORDS: usize = 400;
/// How long a caller waits: Tor may have to find its way first.
pub const CALL_TIMEOUT_MS: u64 = 150_000;

/// `Service(code)`: no words, too long, control characters, or an address that is refused.
pub const ERROR_WORDS: u32 = 1;
/// `Service(code)`: the anonymity layer did not start; nothing went out.
pub const ERROR_NO_TOR: u32 = 2;
/// `Service(code)`: the page did not come.
pub const ERROR_AWAY: u32 = 3;

/// Whether `words` may be asked for: some, not too long, on one line.
pub fn words_ok(words: &str) -> bool {
    !words.trim().is_empty() && words.len() <= MAX_WORDS && !words.chars().any(char::is_control)
}

/// `web.lookup` – look `words` up, or read the page at an `https://` address.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Lookup {
    /// The words or the address, exactly as the person confirmed them.
    pub words: String,
}

impl Message for Lookup {
    const VERSION: u16 = 1;
}

impl Call for Lookup {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "lookup";
    type Reply = Told;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_some_words_on_one_line_go_out() {
        assert!(words_ok("سعر الذهب اليوم") && words_ok("https://example.org/a?b=c"));
        for bad in ["", "  ", "a\nb", "a\u{7}", &"x".repeat(MAX_WORDS + 1)] {
            assert!(!words_ok(bad), "{bad:?}");
        }
    }
}
