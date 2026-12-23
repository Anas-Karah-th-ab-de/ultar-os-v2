//! Two ways to look further than one document (OFFEN-PLAN 5.3c): `find_documents` asks the PDF
//! reader's service for passages in all documents of the person (it keeps the index, in its own
//! folder; the helper reads no file), and `web_lookup` has the browser's service look something
//! up in the internet through Tor. The second lets words leave the device: it is a dangerous
//! tool, so the system dialog shows the exact words and only the person's yes – every time –
//! lets them go. The model gets both as data from outside ([`crate::untrusted`]).

use crate::toolbox::{done, BusTools, BAD};
use crate::toolbox_docs::APP_AWAY;
use crate::toolbox_office::away;
use crate::tools::{Call, Outcome};
use std::time::Duration;
use ultar_bus::messages::doc_actions::{FindDocuments, CALL_TIMEOUT_MS, MAX_ARG, PDF};
use ultar_bus::messages::web_lookup::{self, words_ok, Lookup};
use ultar_bus::{BusError, ErrorCode};

const BAD_WORDS: &str = "name a few words on one line, or one https:// address";
const NO_BROWSER: &str = "the browser is not installed on this device or cannot be started";

/// What a failed look-up tells the model.
fn failure(error: &BusError) -> &'static str {
    match error {
        error if away(error) => NO_BROWSER,
        BusError::Remote(ErrorCode::Service(web_lookup::ERROR_WORDS)) => BAD_WORDS,
        BusError::Remote(ErrorCode::Service(web_lookup::ERROR_NO_TOR)) => {
            "the anonymous way into the internet (Tor) is not there; nothing was sent"
        }
        BusError::Timeout => "the internet took too long",
        _ => "the page did not come; the device may be offline",
    }
}

/// Why `call` of `tool` cannot happen, before anybody is asked to confirm it.
pub(crate) fn refused(tool: &str, call: &Call) -> Option<&'static str> {
    (tool == "web_lookup" && !words_ok(call.arg("words"))).then_some(BAD_WORDS)
}

impl BusTools<'_> {
    fn find_documents(&self, words: &str) -> Outcome {
        if words.trim().is_empty() || words.len() > MAX_ARG {
            return done(false, BAD);
        }
        let ask = FindDocuments {
            words: words.to_owned(),
        };
        match self.wake(PDF, &ask, Duration::from_millis(CALL_TIMEOUT_MS)) {
            Ok(told) => done(told.ok, &told.text),
            Err(error) if away(&error) => done(false, APP_AWAY),
            Err(_) => done(false, "the documents could not be searched"),
        }
    }

    /// Only ever reached after the person confirmed these exact words.
    fn web_lookup(&self, words: &str) -> Outcome {
        let ask = Lookup {
            words: words.to_owned(),
        };
        let wait = Duration::from_millis(web_lookup::CALL_TIMEOUT_MS);
        match self.wake(web_lookup::APP, &ask, wait) {
            Ok(told) => done(told.ok, &told.text),
            Err(error) => done(false, failure(&error)),
        }
    }

    /// The tools of this file; `None` for every other tool.
    pub(crate) fn run_find(&self, tool: &str, call: &Call) -> Option<Outcome> {
        match tool {
            "find_documents" => Some(self.find_documents(call.arg("words"))),
            "web_lookup" => Some(self.web_lookup(call.arg("words"))),
            _ => None,
        }
    }
}
