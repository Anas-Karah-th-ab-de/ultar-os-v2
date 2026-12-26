//! Three ways to look further than one document (OFFEN-PLAN 5.3c): `find_documents` asks the PDF
//! reader's service for passages in all documents of the person (it keeps the index, in its own
//! folder; the helper reads no file), `find_files` asks it for files by their name, also on the
//! drives that are plugged in, and `web_lookup` has the browser's service look something up in
//! the internet through Tor. The last lets words leave the device: it is a dangerous tool, so
//! the system dialog shows the exact words and only the person's yes – every time – lets them
//! go. The model gets all three as data from outside ([`crate::untrusted`]).

use crate::toolbox::{done, BusTools, BAD};
use crate::toolbox_docs::APP_AWAY;
use crate::toolbox_office::away;
use crate::tools::{Call, Outcome};
use std::time::Duration;
use ultar_bus::messages::doc_actions::{
    FindDocuments, FindFiles, Told, CALL_TIMEOUT_MS, ERROR_ARGS, MAX_ARG, PDF,
};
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

    /// The files called `name`, in the person's places and on the drives.
    pub(crate) fn files_called(&self, name: &str) -> Result<Told, BusError> {
        let ask = FindFiles {
            name: name.to_owned(),
        };
        self.wake(PDF, &ask, Duration::from_millis(CALL_TIMEOUT_MS))
    }

    fn find_files(&self, name: &str) -> Outcome {
        if name.trim().is_empty() || name.len() > MAX_ARG {
            return done(false, BAD);
        }
        match self.files_called(name) {
            Ok(told) => done(told.ok, &told.text),
            Err(error) if away(&error) => done(false, APP_AWAY),
            Err(BusError::Remote(ErrorCode::Service(ERROR_ARGS))) => done(false, BAD),
            Err(_) => done(false, "the files could not be looked through"),
        }
    }

    /// `told` about a file that is not at `place`, with the addresses of the files that have
    /// its name: the model's next step then hits instead of guessing on.
    pub(crate) fn elsewhere(&self, place: &str, told: &str) -> String {
        let name = place.rsplit('/').next().unwrap_or_default();
        let name = ultar_bus::doc_service::decoded(name).unwrap_or_default();
        match self.files_called(&name) {
            Ok(found) if found.ok => format!("{told}. Files of that name:\n{}", found.text),
            Ok(none) if !none.text.is_empty() => format!("{told}; {}", none.text),
            _ => told.to_owned(),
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
            "find_files" => Some(self.find_files(call.arg("name"))),
            "web_lookup" => Some(self.web_lookup(call.arg("words"))),
            _ => None,
        }
    }
}
