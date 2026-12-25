//! Contract of the office suite's helper service (`ultar-office-agent`, in the cell of the
//! app `office-suite`): the local helper reads and – after the person confirmed – changes
//! the person's documents through the office suite itself.
//!
//! A call names one tool of the office program (`docx_get_text`, `xlsx_set_cells`, …), its
//! arguments as the text of a JSON object, and the document as a `files://<area>/<path>`
//! address. The service runs the office program once per call, limited to the person's
//! file areas, and answers with the tool's result as JSON text. `office.read` runs the
//! program so that only reading tools exist; only `office.change` can change a file.
//!
//! Who may call is the bus policy's matter (the helper only); what is confirmed by the
//! person is the helper's matter (`office_change` is one of its dangerous tools).

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

mod describe;

pub use describe::{Describe, Described, Description, MAX_ABOUT, MAX_DESCRIBED, MAX_SCHEMA};

/// Name of the service on the bus.
pub const SERVICE: &str = "office";
/// The app whose cell offers the service (the launcher's id).
pub const APP: &str = "office-suite";
/// Longest tool name.
pub const MAX_TOOL_NAME: usize = 64;
/// Largest arguments text in bytes.
pub const MAX_ARGS: usize = 64 * 1024;
/// Largest result text in bytes.
pub const MAX_RESULT: usize = 256 * 1024;
/// Longest document address in bytes.
pub const MAX_PLACE: usize = 4096;
/// Longest error line of the office program that is passed on, in bytes.
pub const MAX_ERROR: usize = 512;
/// How long one call may take in the office program before it is ended.
pub const TIME_LIMIT_MS: u64 = 60_000;
/// How long a caller waits for the answer (the time limit plus the way there and back).
pub const CALL_TIMEOUT_MS: u64 = TIME_LIMIT_MS + 5_000;
/// Deepest nesting of the arguments.
pub const MAX_DEPTH: usize = 32;
/// The families of tools: every tool name starts with one of these.
pub const PREFIXES: [&str; 4] = ["app_", "docx_", "xlsx_", "pptx_"];

/// `Service(code)`: the tool name is not one the office program can have.
pub const ERROR_TOOL: u32 = 1;
/// `Service(code)`: the arguments are too large or not a JSON object.
pub const ERROR_ARGS: u32 = 2;
/// `Service(code)`: the address is not a `files://` address below the person's areas.
pub const ERROR_PLACE: u32 = 3;
/// `Service(code)`: the office program took longer than [`TIME_LIMIT_MS`] and was ended.
pub const ERROR_TIME: u32 = 4;
/// `Service(code)`: the result is larger than [`MAX_RESULT`].
pub const ERROR_SIZE: u32 = 5;
/// `Service(code)`: the office program is missing, did not start or did not keep to its form.
pub const ERROR_PROGRAM: u32 = 6;

/// Whether `name` can be a tool of the office program: `[a-z0-9_]`, at most
/// [`MAX_TOOL_NAME`] bytes, starting with one of [`PREFIXES`] and more than the prefix.
pub fn tool_name_ok(name: &str) -> bool {
    name.len() <= MAX_TOOL_NAME
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && PREFIXES
            .iter()
            .any(|p| name.len() > p.len() && name.starts_with(p))
}

/// Whether `args` is the text of one JSON object of at most [`MAX_ARGS`] bytes, nested at
/// most [`MAX_DEPTH`] deep. The empty text is not an object; callers send `{}`.
pub fn args_ok(args: &str) -> bool {
    if args.len() > MAX_ARGS {
        return false;
    }
    let mut json = Json {
        bytes: args.as_bytes(),
        at: 0,
    };
    json.space();
    json.bytes.get(json.at) == Some(&b'{') && json.value(0) && {
        json.space();
        json.at == json.bytes.len()
    }
}

/// Whether `place` is empty (no document) or has the form of a `files://<area>/<path>`
/// address: at most [`MAX_PLACE`] bytes, no control character, an area and at least one
/// more part, and no part that is `.` or `..` or hides a `/` (also not written as `%XX`).
/// Whether the area exists is known to the service only, which checks the address again.
pub fn place_ok(place: &str) -> bool {
    if place.is_empty() {
        return true;
    }
    let Some(rest) = place.strip_prefix("files://") else {
        return false;
    };
    if place.len() > MAX_PLACE || place.chars().any(char::is_control) {
        return false;
    }
    let mut parts = 0;
    for part in rest.split('/').filter(|p| !p.is_empty()) {
        let Some(part) = unescaped(part) else {
            return false;
        };
        if part == b"." || part == b".." || part.iter().any(|b| *b == b'/' || *b < 0x20) {
            return false;
        }
        parts += 1;
    }
    parts >= 2
}

/// The bytes of one part of an address with `%XX` resolved; `None` for a cut escape.
fn unescaped(part: &str) -> Option<Vec<u8>> {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = part.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(out)
}

/// A strict reader of JSON text that only says whether the text is valid (the bus crate
/// carries no JSON library; the service parses the text again with a real one).
struct Json<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Json<'_> {
    fn space(&mut self) {
        while matches!(self.bytes.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        let found = self.bytes.get(self.at) == Some(&byte);
        if found {
            self.at += 1;
        }
        found
    }

    fn word(&mut self, word: &[u8]) -> bool {
        let found = self.bytes[self.at..].starts_with(word);
        if found {
            self.at += word.len();
        }
        found
    }

    fn digits(&mut self) -> bool {
        let start = self.at;
        while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) {
            self.at += 1;
        }
        self.at > start
    }

    fn number(&mut self) -> bool {
        self.eat(b'-');
        let whole = if self.eat(b'0') { true } else { self.digits() };
        if !whole {
            return false;
        }
        if self.eat(b'.') && !self.digits() {
            return false;
        }
        if self.eat(b'e') || self.eat(b'E') {
            if !self.eat(b'+') {
                self.eat(b'-');
            }
            return self.digits();
        }
        true
    }

    fn string(&mut self) -> bool {
        if !self.eat(b'"') {
            return false;
        }
        loop {
            let Some(&byte) = self.bytes.get(self.at) else {
                return false;
            };
            self.at += 1;
            match byte {
                b'"' => return true,
                b'\\' => {
                    let Some(&escape) = self.bytes.get(self.at) else {
                        return false;
                    };
                    self.at += 1;
                    match escape {
                        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {}
                        b'u' => {
                            let hex = self.bytes.get(self.at..self.at + 4);
                            if !hex.is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit)) {
                                return false;
                            }
                            self.at += 4;
                        }
                        _ => return false,
                    }
                }
                0..=0x1f => return false,
                _ => {}
            }
        }
    }

    /// A list of `item`s between the bracket already read and `close`.
    fn list(&mut self, close: u8, depth: usize, pair: bool) -> bool {
        self.space();
        if self.eat(close) {
            return true;
        }
        loop {
            self.space();
            if pair {
                if !self.string() {
                    return false;
                }
                self.space();
                if !self.eat(b':') {
                    return false;
                }
            }
            if !self.value(depth) {
                return false;
            }
            self.space();
            if self.eat(close) {
                return true;
            }
            if !self.eat(b',') {
                return false;
            }
        }
    }

    fn value(&mut self, depth: usize) -> bool {
        self.space();
        match self.bytes.get(self.at) {
            Some(b'{') if depth < MAX_DEPTH => {
                self.at += 1;
                self.list(b'}', depth + 1, true)
            }
            Some(b'[') if depth < MAX_DEPTH => {
                self.at += 1;
                self.list(b']', depth + 1, false)
            }
            Some(b'"') => self.string(),
            Some(b't') => self.word(b"true"),
            Some(b'f') => self.word(b"false"),
            Some(b'n') => self.word(b"null"),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => false,
        }
    }
}

/// `office.read` – run one reading tool. The office program is started so that only tools
/// that read exist; a tool that changes something is answered with an error in the reply.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Read {
    /// The tool ([`tool_name_ok`]).
    pub tool: String,
    /// Its arguments: the text of a JSON object ([`args_ok`]; `{}` for none).
    pub args: String,
    /// The document as `files://<area>/<path>`, or empty for a tool that needs none.
    pub place: String,
}

/// `office.change` – run one tool that may change the document at `place`; a change is
/// saved to that file. The helper calls this only after the person confirmed.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Change {
    /// The tool ([`tool_name_ok`]).
    pub tool: String,
    /// Its arguments: the text of a JSON object ([`args_ok`]; `{}` for none).
    pub args: String,
    /// The document as `files://<area>/<path>`, or empty for a tool that needs none.
    pub place: String,
}

/// Answer to [`Read`] and [`Change`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Reply {
    /// The tool's result as JSON text (at most [`MAX_RESULT`] bytes); empty when `error` is set.
    pub result: String,
    /// Empty when the tool ran; otherwise what the office program said against it, as
    /// `code: message` (data, at most [`MAX_ERROR`] bytes). What the service itself refuses
    /// is a `Service(code)` error instead (`ERROR_*`).
    pub error: String,
}

/// A family of tools.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Text documents (`docx_*`).
    Docx,
    /// Workbooks (`xlsx_*`).
    Xlsx,
    /// Presentations (`pptx_*`).
    Pptx,
    /// The program and whole documents (`app_*`).
    App,
}

impl Kind {
    /// Every family.
    pub const ALL: [Self; 4] = [Self::Docx, Self::Xlsx, Self::Pptx, Self::App];

    /// Stable word (`docx`, `xlsx`, `pptx`, `app`).
    pub const fn id(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::App => "app",
        }
    }

    /// The family called `id`.
    pub fn of(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }
}

/// `office.tools` – the most useful tools of one family.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tools {
    /// The family.
    pub kind: Kind,
}

/// One tool of the selection.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct ToolEntry {
    /// Its name.
    pub name: String,
    /// It changes the document (`office.change`); otherwise it only reads (`office.read`).
    pub changes: bool,
    /// The i18n key of one line that says what it does (`app.office-suite.tool.<name>`).
    pub summary_key: String,
}

/// Answer to [`Tools`]: the reading tools first, then the changing ones.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct ToolList {
    /// The tools.
    pub tools: Vec<ToolEntry>,
}

/// Start of the i18n keys of the tool summaries.
pub const SUMMARY_PREFIX: &str = "app.office-suite.tool.";

/// The selected `docx_*` tools that read.
const DOCX_READS: [&str; 10] = [
    "docx_get_text",
    "docx_get_outline",
    "docx_find_text",
    "docx_list_paragraphs",
    "docx_get_paragraph",
    "docx_list_tables",
    "docx_get_table",
    "docx_list_comments",
    "docx_list_styles",
    "docx_get_page_setup",
];
/// The selected `docx_*` tools that change.
const DOCX_CHANGES: [&str; 11] = [
    "docx_replace_text",
    "docx_insert_text",
    "docx_delete_text",
    "docx_insert_paragraph",
    "docx_set_paragraph_style",
    "docx_set_run_format",
    "docx_insert_table",
    "docx_set_table_cell",
    "docx_add_comment",
    "docx_set_header",
    "docx_set_footer",
];
/// The selected `xlsx_*` tools that read.
const XLSX_READS: [&str; 8] = [
    "xlsx_list_sheets",
    "xlsx_get_cells",
    "xlsx_get_used_range",
    "xlsx_find_text",
    "xlsx_list_names",
    "xlsx_list_tables",
    "xlsx_list_charts",
    "xlsx_list_comments",
];
/// The selected `xlsx_*` tools that change.
const XLSX_CHANGES: [&str; 11] = [
    "xlsx_set_cells",
    "xlsx_replace_text",
    "xlsx_clear_cells",
    "xlsx_add_sheet",
    "xlsx_rename_sheet",
    "xlsx_insert_rows",
    "xlsx_insert_columns",
    "xlsx_delete_rows",
    "xlsx_sort_range",
    "xlsx_set_format",
    "xlsx_calculate_workbook",
];
/// The selected `pptx_*` tools that read.
const PPTX_READS: [&str; 8] = [
    "pptx_list_slides",
    "pptx_get_slide",
    "pptx_get_shape_text",
    "pptx_get_notes",
    "pptx_get_table",
    "pptx_list_layouts",
    "pptx_list_comments",
    "pptx_get_theme",
];
/// The selected `pptx_*` tools that change.
const PPTX_CHANGES: [&str; 11] = [
    "pptx_replace_text",
    "pptx_set_shape_text",
    "pptx_add_slide",
    "pptx_copy_slide",
    "pptx_move_slide",
    "pptx_delete_slide",
    "pptx_set_notes",
    "pptx_insert_shape",
    "pptx_insert_picture",
    "pptx_set_table_cell",
    "pptx_add_comment",
];
/// The selected `app_*` tools that read.
const APP_READS: [&str; 3] = [
    "app_get_version",
    "app_open_document",
    "app_get_document_info",
];
/// The selected `app_*` tools that change.
const APP_CHANGES: [&str; 2] = ["app_save_document", "app_export_document"];

/// The selection of one family: `(reading tools, changing tools)`. Kept by hand against the
/// office program's catalogue (ibisOffice 0.8.10); the program has many more tools, and any
/// of them can be called by name. The `app_*` family is small: a call runs the program once,
/// so its tools for documents kept open between calls have no use here.
pub const fn selection(kind: Kind) -> (&'static [&'static str], &'static [&'static str]) {
    match kind {
        Kind::Docx => (&DOCX_READS, &DOCX_CHANGES),
        Kind::Xlsx => (&XLSX_READS, &XLSX_CHANGES),
        Kind::Pptx => (&PPTX_READS, &PPTX_CHANGES),
        Kind::App => (&APP_READS, &APP_CHANGES),
    }
}

/// The selection of `kind` as the answer to [`Tools`].
pub fn tool_list(kind: Kind) -> ToolList {
    let (reads, changes) = selection(kind);
    let entry = |changes: bool| {
        move |name: &&str| ToolEntry {
            name: (*name).to_owned(),
            changes,
            summary_key: format!("{SUMMARY_PREFIX}{name}"),
        }
    };
    ToolList {
        tools: reads
            .iter()
            .map(entry(false))
            .chain(changes.iter().map(entry(true)))
            .collect(),
    }
}

macro_rules! version_one {
    ($($t:ty),*) => { $( impl Message for $t { const VERSION: u16 = 1; } )* };
}
version_one!(Read, Change, Reply, Tools, ToolList);

impl Call for Read {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "read";
    type Reply = Reply;
}

impl Call for Change {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "change";
    type Reply = Reply;
}

impl Call for Tools {
    const SERVICE: &'static str = SERVICE;
    const METHOD: &'static str = "tools";
    type Reply = ToolList;
}

#[cfg(test)]
#[path = "office_tests.rs"]
mod tests;
