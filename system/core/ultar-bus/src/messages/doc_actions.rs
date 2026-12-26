//! What the helper may do with the document apps of the system – the actions their manifests
//! name under `[agent]` (docs/referenz/APP-REGELN.md §9, OFFEN-PLAN 5.11): the PDF reader (`pdf`), the
//! spreadsheet (`sheet`) and the word processor (`doc`).
//!
//! Two ways, one list ([`ACTIONS`]; each app's test holds it against its manifest):
//!
//! * [`Way::Window`] – `open`, `go_to_page`: the launcher opens the app's window with the
//!   document's address (`launcher.start` with `files://…#page=N`); no service is asked.
//! * [`Way::Look`], [`Way::Change`] – the app's own program, started with `--helper` in the
//!   app's cell, offers one bus service per app ([`PDF`], [`SHEET`], [`DOC`]) with the methods
//!   `look` (never writes) and `change` (writes the file; the PDF reader has none). Two methods,
//!   so the bus policy itself keeps a caller to looking.
//!
//! A document is always named as `files://<area>/<path>`; the service opens it itself, below the
//! areas its cell binds, and never through a link. Who may call is the bus policy's matter (the
//! helper only). A change is confirmed by the person in the system dialog **before** it is
//! called – that is the helper's part; the service does not ask again.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// The PDF reader: launcher id and bus service.
pub const PDF: &str = "pdf";
/// The spreadsheet: launcher id and bus service.
pub const SHEET: &str = "sheet";
/// The word processor: launcher id and bus service.
pub const DOC: &str = "doc";

/// How long a caller waits for an answer (a large document is read whole).
pub const CALL_TIMEOUT_MS: u64 = 60_000;
/// Longest text of an answer, in bytes; what is longer is cut at a character.
pub const MAX_TEXT: usize = 48 * 1024;
/// Longest single argument, in bytes.
pub const MAX_ARG: usize = 32 * 1024;
/// Most arguments of one request.
pub const MAX_ARGS: usize = 8;

/// `Service(code)`: the address names no document the app may open (not there, not a file of
/// the person's areas, or a link on the way).
pub const ERROR_PLACE: u32 = 1;
/// `Service(code)`: the app has no such action for this method.
pub const ERROR_ACTION: u32 = 2;
/// `Service(code)`: an argument is missing, unknown or too long.
pub const ERROR_ARGS: u32 = 3;
/// `Service(code)`: the file is damaged or of another kind.
pub const ERROR_READ: u32 = 4;
/// `Service(code)`: the document is locked with a password (the helper never asks for one).
pub const ERROR_LOCKED: u32 = 5;
/// `Service(code)`: the document is too large.
pub const ERROR_SIZE: u32 = 6;
/// `Service(code)`: the file could not be written; it is as it was.
pub const ERROR_WRITE: u32 = 7;
/// `Service(code)`: another program wrote the file meanwhile; nothing was written.
pub const ERROR_BUSY: u32 = 8;

/// How [`FindFiles`] tells that there is none: the helper knows by it that the file is not there.
pub const NO_FILE: &str = "no file is called like this";

/// How an action is reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// The launcher opens the app's window.
    Window,
    /// The service's `look`: it never writes.
    Look,
    /// The service's `change`: confirmed by the person first.
    Change,
    /// The service's `find`: words across all documents, none is named; it never writes one.
    Find,
    /// The service's `files`: a file by its name, in every place and on every drive; it opens
    /// none.
    Files,
}

/// One action of a document app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Action {
    /// The app ([`PDF`], [`SHEET`], [`DOC`]).
    pub app: &'static str,
    /// Its name in the manifest.
    pub name: &'static str,
    /// How it is reached.
    pub way: Way,
    /// Its arguments beside the document.
    pub args: &'static [&'static str],
}

const fn action(
    app: &'static str,
    name: &'static str,
    way: Way,
    args: &'static [&'static str],
) -> Action {
    Action {
        app,
        name,
        way,
        args,
    }
}

/// Every action, as the manifests name them.
pub const ACTIONS: [Action; 14] = [
    action(PDF, "open", Way::Window, &[]),
    action(PDF, "go_to_page", Way::Window, &["page"]),
    // the pages the words stand on, with the line around them
    action(PDF, "search", Way::Look, &["words"]),
    // `page`: a page number, a span like 2-4, or empty for the document from its start
    action(PDF, "copy_text", Way::Look, &["page"]),
    // the passages about the words in all documents of the person, each with where it stands
    action(PDF, "find_documents", Way::Find, &["words"]),
    // the addresses of the files called like this
    action(PDF, "find_files", Way::Files, &["name"]),
    action(SHEET, "open", Way::Window, &[]),
    // `range`: A1:C5 or Sheet2!A1:C5; empty: the names of the sheets
    action(SHEET, "read_range", Way::Look, &["range"]),
    // `values`: one line per row, cells separated by tabs
    action(SHEET, "write_range", Way::Change, &["range", "values"]),
    action(SHEET, "add_sheet", Way::Change, &["name"]),
    action(DOC, "open", Way::Window, &[]),
    action(DOC, "read_text", Way::Look, &[]),
    // the text becomes new paragraphs at the end
    action(DOC, "insert_text", Way::Change, &["text"]),
    action(DOC, "replace", Way::Change, &["find", "with"]),
];

/// The action `name` of `app`.
pub fn action_of(app: &str, name: &str) -> Option<&'static Action> {
    ACTIONS.iter().find(|a| a.app == app && a.name == name)
}

/// The app that opens the document `place` names (by the ending of its name).
pub fn app_of(place: &str) -> Option<&'static str> {
    let path = place.split(['#', '?']).next()?;
    let (stem, ending) = path.rsplit('/').next()?.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    match ending.to_ascii_lowercase().as_str() {
        "pdf" => Some(PDF),
        "xlsx" | "csv" | "tsv" => Some(SHEET),
        "docx" | "txt" | "md" => Some(DOC),
        _ => None,
    }
}

/// What the services are asked: one action on one document.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Request {
    /// The action's name.
    pub action: String,
    /// The document, `files://<area>/<path>` (no fragment).
    pub place: String,
    /// The arguments by name.
    pub args: Vec<(String, String)>,
}

impl Request {
    /// The argument `name` (empty when it was not given).
    pub fn arg(&self, name: &str) -> &str {
        self.args
            .iter()
            .find(|(n, _)| n == name)
            .map_or("", |(_, v)| v)
    }

    /// Why `app` does not take this request over `way` (`None`: its form is right): the action
    /// is one of the app's for this way, every argument is one it declares, given once, not
    /// too long, and the address has the form of a document.
    pub fn refused(&self, app: &str, way: Way) -> Option<u32> {
        let Some(action) = action_of(app, &self.action).filter(|a| a.way == way) else {
            return Some(ERROR_ACTION);
        };
        let known = |(name, value): &(String, String)| {
            action.args.contains(&name.as_str())
                && value.len() <= MAX_ARG
                && self.args.iter().filter(|(n, _)| n == name).count() == 1
        };
        if self.args.len() > MAX_ARGS || !self.args.iter().all(known) {
            return Some(ERROR_ARGS);
        }
        let named = !self.place.is_empty()
            && !self.place.contains(['#', '?'])
            && super::office::place_ok(&self.place);
        (!named).then_some(ERROR_PLACE)
    }
}

/// The answer of a service.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Told {
    /// The action was done (for a look: the text is there).
    pub ok: bool,
    /// What was read or done; when not `ok`, why the app refused, in a few English words for
    /// the model. At most [`MAX_TEXT`] bytes.
    pub text: String,
}

impl Told {
    /// Done, with what there is to tell (cut to [`MAX_TEXT`] at a character).
    pub fn done(text: &str) -> Self {
        Self::of(true, text)
    }

    /// Refused, with the reason.
    pub fn no(why: &str) -> Self {
        Self::of(false, why)
    }

    fn of(ok: bool, text: &str) -> Self {
        let mut end = text.len().min(MAX_TEXT);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        Self {
            ok,
            text: text[..end].to_owned(),
        }
    }
}

/// `pdf.find` – words across all documents in the person's areas (OFFEN-PLAN 5.3c). The text of
/// the answer names each passage's source on a line of its own, `[1] files://… · <place>` (page,
/// paragraph `¶n` or sheet); every line of a document is indented below it ([`sources`]).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FindDocuments {
    /// What to look for.
    pub words: String,
}

impl Message for FindDocuments {
    const VERSION: u16 = 1;
}

impl Call for FindDocuments {
    const SERVICE: &'static str = PDF;
    const METHOD: &'static str = "find";
    type Reply = Told;
}

/// `pdf.files` – a file by its name (or a part of it) in the person's places and on every drive
/// that is plugged in: one address on each line of the answer, the best fit first. No file is
/// opened for it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct FindFiles {
    /// The name, also with a folder before it (`letters/rent.pdf`).
    pub name: String,
}

impl Message for FindFiles {
    const VERSION: u16 = 1;
}

impl Call for FindFiles {
    const SERVICE: &'static str = PDF;
    const METHOD: &'static str = "files";
    type Reply = Told;
}

/// The sources an answer of [`FindDocuments`] (or [`super::web_lookup::Lookup`]) names: number,
/// address and place (of a web page: its title).
pub fn sources(told: &str) -> Vec<(u32, &str, &str)> {
    let source = |line| {
        let (number, rest) = str::strip_prefix(line, "[")?.split_once("] ")?;
        let (address, place) = rest.split_once(" · ")?;
        let web = address.starts_with("https://") && !address.contains(char::is_whitespace);
        let named = web || (!address.is_empty() && super::office::place_ok(address));
        named.then_some((number.parse().ok()?, address, place))
    };
    told.lines().filter_map(source).collect()
}

impl Message for Told {
    const VERSION: u16 = 1;
}

macro_rules! call {
    ($($(#[$doc:meta])* $name:ident = $service:expr, $method:literal;)*) => {$(
        $(#[$doc])*
        #[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
        pub struct $name(pub Request);

        impl Message for $name {
            const VERSION: u16 = 1;
        }

        impl Call for $name {
            const SERVICE: &'static str = $service;
            const METHOD: &'static str = $method;
            type Reply = Told;
        }
    )*};
}

call! {
    /// `pdf.look` – reads from a PDF (`search`, `copy_text`).
    PdfLook = PDF, "look";
    /// `sheet.look` – reads from a workbook (`read_range`).
    SheetLook = SHEET, "look";
    /// `sheet.change` – changes a workbook and saves it (`write_range`, `add_sheet`).
    SheetChange = SHEET, "change";
    /// `doc.look` – reads from a text document (`read_text`).
    DocLook = DOC, "look";
    /// `doc.change` – changes a text document and saves it (`insert_text`, `replace`).
    DocChange = DOC, "change";
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(action: &str, place: &str, args: &[(&str, &str)]) -> Request {
        Request {
            action: action.to_owned(),
            place: place.to_owned(),
            args: args
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn a_request_is_taken_only_over_the_way_of_its_action() {
        let read = ask("read_range", "files://documents/a.xlsx", &[("range", "A1")]);
        assert_eq!(read.refused(SHEET, Way::Look), None);
        assert_eq!(read.refused(SHEET, Way::Change), Some(ERROR_ACTION));
        assert_eq!(read.refused(PDF, Way::Look), Some(ERROR_ACTION));
        let values = [("range", "A1"), ("values", "1")];
        let write = ask("write_range", "files://documents/a.xlsx", &values);
        assert_eq!(write.refused(SHEET, Way::Change), None);
        // a change never passes as a look: the bus policy can hold a caller to looking
        assert_eq!(write.refused(SHEET, Way::Look), Some(ERROR_ACTION));
        for a in ACTIONS.iter().filter(|a| a.way == Way::Window) {
            let open = ask(a.name, "files://documents/a.pdf", &[]);
            assert_eq!(open.refused(a.app, Way::Look), Some(ERROR_ACTION));
            assert_eq!(open.refused(a.app, Way::Change), Some(ERROR_ACTION));
        }
        // the PDF reader changes nothing
        assert!(!ACTIONS.iter().any(|a| a.app == PDF && a.way == Way::Change));
    }

    #[test]
    fn only_lines_of_the_answer_itself_are_sources() {
        let told = "2 passages:\n[1] files://documents/a%20b.pdf · 3\n    [9] files://documents/x · 1\n\
                    [2] files://downloads/c.xlsx · Tab · 2\n[3] http://a.b/c · 1\n[4] https://a.b/c · A\n[x] files://a/b · 1\n";
        let found = sources(told);
        let first = (1, "files://documents/a%20b.pdf", "3");
        let second = (2, "files://downloads/c.xlsx", "Tab · 2");
        assert_eq!(found, [first, second, (4, "https://a.b/c", "A")]);
    }

    #[test]
    fn unknown_doubled_and_long_arguments_and_odd_places_are_refused() {
        let good = "files://documents/a.pdf";
        let args = |list: &[(&str, &str)]| ask("search", good, list).refused(PDF, Way::Look);
        assert_eq!(args(&[("words", "x")]), None);
        assert_eq!(args(&[("word", "x")]), Some(ERROR_ARGS));
        assert_eq!(args(&[("words", "x"), ("words", "y")]), Some(ERROR_ARGS));
        assert_eq!(
            args(&[("words", &"x".repeat(MAX_ARG + 1))]),
            Some(ERROR_ARGS)
        );
        for bad in [
            "",
            "/areas/documents/a.pdf",
            "files://documents",
            "files://documents/../a.pdf",
            "files://documents/%2e%2e/a.pdf",
            "files://documents/a%2Fb.pdf",
            "files://documents/a.pdf#page=2",
            "https://example.org/a.pdf",
        ] {
            let refused = ask("search", bad, &[]).refused(PDF, Way::Look);
            assert_eq!(refused, Some(ERROR_PLACE), "{bad}");
        }
    }

    #[test]
    fn the_ending_names_the_app() {
        assert_eq!(app_of("files://documents/Rechnung.PDF"), Some(PDF));
        assert_eq!(app_of("files://documents/a/b.xlsx"), Some(SHEET));
        assert_eq!(app_of("files://documents/brief.docx"), Some(DOC));
        for none in [
            "files://documents/.pdf",
            "files://documents/a",
            "files://a.pdf/b",
            "",
        ] {
            assert_eq!(app_of(none), None, "{none}");
        }
    }

    #[test]
    fn a_long_answer_is_cut_at_a_character() {
        let told = Told::done(&"ب".repeat(MAX_TEXT));
        assert!(told.ok && told.text.len() <= MAX_TEXT && told.text.ends_with('ب'));
        assert_eq!(
            Told::no("why"),
            Told {
                ok: false,
                text: "why".into()
            }
        );
    }
}
