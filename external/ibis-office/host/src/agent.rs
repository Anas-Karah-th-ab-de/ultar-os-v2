//! The helper's door to Ultar Office: what `ultar-office-agent` does with one call of the
//! bus service `office` (`ultar_bus::messages::office`), without the process and the bus –
//! checking the call, building the command line, writing the requests and reading the
//! answers of the office program.
//!
//! One call is one run of `ibisOffice --mcp [--read-only] --allow-dir <area>…`: the
//! program's own server on its standard input and output, one JSON message a line. A tool
//! for a document needs the document opened in the same run (the program keeps nothing
//! between runs, so its one-shot `--call` cannot read or change a document), so a call for
//! the document at `place` is a short fixed conversation: open it, run the tool, and – for
//! a change – save it over the same file. The program is never started with `--http`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use ultar_bus::messages::office;

use crate::path_of;

/// The office program in the app's cell.
pub const DEFAULT_PROGRAM: &str = "/app/assets/libexec/ibisOffice";
/// Environment variable that names another program (tests, development).
pub const PROGRAM_ENV: &str = "ULTAR_OFFICE_PROGRAM";
/// Most areas handed to the program.
pub const MAX_DIRS: usize = 32;
/// The tool that opens a document.
pub const OPEN: &str = "app_open_document";
/// The tool that saves a document.
pub const SAVE: &str = "app_save_document";
/// The tool that writes a copy in another format.
pub const EXPORT: &str = "app_export_document";

/// Why the service does not run a call at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The tool name is none the program can have.
    Tool,
    /// The arguments are too large or not a JSON object.
    Args,
    /// An address is not a `files://` address below the areas.
    Place,
}

impl Refusal {
    /// The `Service(code)` of the contract.
    pub const fn code(self) -> u32 {
        match self {
            Self::Tool => office::ERROR_TOOL,
            Self::Args => office::ERROR_ARGS,
            Self::Place => office::ERROR_PLACE,
        }
    }
}

/// Why a call that was run has no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The program said no: `code: message` (data).
    Tool(String),
    /// The program took too long and was ended.
    Time,
    /// The result is larger than the contract allows.
    Size,
    /// The program is missing, did not start or did not keep to its form.
    Program,
}

/// One checked call.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    /// The tool.
    pub tool: String,
    /// Its arguments (an address in `path` already is a path below the areas).
    pub args: Map<String, Value>,
    /// The document to open first, as a path below the areas.
    pub document: Option<PathBuf>,
    /// The call may change files (`office.change`); otherwise the program runs read-only.
    pub change: bool,
}

impl Job {
    /// Whether the document is saved over its file after the tool ran: a change of an
    /// opened document by a tool that does not write a file itself.
    pub fn saves(&self) -> bool {
        self.change && self.document.is_some() && self.tool != SAVE && self.tool != EXPORT
    }

    /// The file a tool that writes one itself may write over (its `path`, when the call allows
    /// it): another document of the person, perhaps.
    pub fn writes_over(&self) -> Option<PathBuf> {
        let writes = self.change && (self.tool == SAVE || self.tool == EXPORT);
        let over = self.args.get("overwrite").filter(|o| **o != false);
        let path = self.args.get("path").and_then(Value::as_str);
        path.filter(|_| writes && over.is_some()).map(PathBuf::from)
    }
}

/// Checks one call. `place` and the argument `path` (a file a tool reads or writes: where
/// to save, a picture to insert) are `files://` addresses and become paths below `areas`;
/// any other `path` is refused, so a caller never names a path of the cell itself.
pub fn job(
    change: bool,
    tool: &str,
    args: &str,
    place: &str,
    areas: &Path,
) -> Result<Job, Refusal> {
    if !office::tool_name_ok(tool) {
        return Err(Refusal::Tool);
    }
    if !office::args_ok(args) {
        return Err(Refusal::Args);
    }
    let Ok(Value::Object(mut args)) = serde_json::from_str::<Value>(args) else {
        return Err(Refusal::Args);
    };
    let below = |address: &str| {
        let ok = !address.is_empty() && office::place_ok(address);
        ok.then(|| path_of(address, areas))
            .flatten()
            .ok_or(Refusal::Place)
    };
    let text = |path: &Path| Value::String(path.to_string_lossy().into_owned());
    match args.get("path") {
        None => {}
        Some(Value::String(address)) => {
            let path = below(address)?;
            args.insert("path".to_owned(), text(&path));
        }
        Some(_) => return Err(Refusal::Place),
    }
    let mut document = if place.is_empty() {
        None
    } else {
        Some(below(place)?)
    };
    // Opening is the tool itself: the address is its `path`, nothing is opened before it.
    if tool == OPEN {
        if let Some(path) = document.take() {
            args.insert("path".to_owned(), text(&path));
        }
    }
    Ok(Job {
        tool: tool.to_owned(),
        args,
        document,
        change,
    })
}

/// The folders the program may open and save files in: every real sub-folder of `areas`
/// (the areas the launcher bound into the cell), sorted; a link is not followed.
pub fn dirs(areas: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(areas) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs.truncate(MAX_DIRS);
    dirs
}

/// The program's arguments: its server on standard input and output, read-only unless the
/// call may change, limited to `dirs`. A list, never a shell line; never `--http`.
pub fn arguments(change: bool, dirs: &[PathBuf]) -> Vec<OsString> {
    let mut args = vec![OsString::from("--mcp")];
    if !change {
        args.push("--read-only".into());
    }
    for dir in dirs {
        args.push("--allow-dir".into());
        args.push(dir.clone().into_os_string());
    }
    args
}

/// One request of the conversation: run `tool` with `args`. One line without a line break.
pub fn request(id: u64, tool: &str, args: &Map<String, Value>) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": tool, "arguments": args } }).to_string()
}

/// The arguments that open the document at `path`.
pub fn open_args(path: &Path) -> Map<String, Value> {
    let mut args = Map::new();
    args.insert(
        "path".to_owned(),
        Value::String(path.to_string_lossy().into_owned()),
    );
    args
}

/// The arguments that save the open document `id` over the file at `path`.
pub fn save_args(id: &str, path: &Path) -> Map<String, Value> {
    let mut args = open_args(path);
    args.insert("document_id".to_owned(), Value::String(id.to_owned()));
    args.insert("overwrite".to_owned(), Value::Bool(true));
    args
}

/// `text` as one line of data of at most `most` bytes.
pub fn clean(text: &str, most: usize) -> String {
    let mut line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if line.len() > most {
        let cut = (0..=most).rev().find(|i| line.is_char_boundary(*i));
        line.truncate(cut.unwrap_or(0));
    }
    line
}

/// `code: message` as one bounded line of data.
pub fn error_line(code: &str, message: &str) -> String {
    clean(&format!("{code}: {message}"), office::MAX_ERROR)
}

/// What the program's server says against a request itself: an unknown tool (in read-only mode
/// every changing one), an unknown method.
pub fn refused(error: &Value) -> Failure {
    let words = error.get("message").and_then(Value::as_str);
    Failure::Tool(error_line("request_refused", words.unwrap_or_default()))
}

/// What the program answered to request `id`: the tool's result, or why there is none.
pub fn answer(line: &str, id: u64) -> Result<Value, Failure> {
    let message: Value = serde_json::from_str(line).map_err(|_| Failure::Program)?;
    if message.get("id").and_then(Value::as_u64) != Some(id) {
        return Err(Failure::Program);
    }
    let words = |value: Option<&Value>| value.and_then(Value::as_str).unwrap_or("").to_owned();
    if let Some(error) = message.get("error") {
        return Err(refused(error));
    }
    let result = message.get("result").ok_or(Failure::Program)?;
    let structured = result.get("structuredContent");
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
        let error = structured.and_then(|s| s.get("error"));
        let code = words(error.and_then(|e| e.get("code")));
        let code = if code.is_empty() {
            "failed".to_owned()
        } else {
            code
        };
        return Err(Failure::Tool(error_line(
            &code,
            &words(error.and_then(|e| e.get("message"))),
        )));
    }
    structured.cloned().ok_or(Failure::Program)
}

/// The id the program gave the document it opened.
pub fn document_id(opened: &Value) -> Result<String, Failure> {
    let id = opened
        .get("document_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty());
    id.map(str::to_owned).ok_or(Failure::Program)
}

/// The result as the text of the reply, if it fits.
pub fn result_text(result: &Value) -> Result<String, Failure> {
    let text = result.to_string();
    if text.len() > office::MAX_RESULT {
        return Err(Failure::Size);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn areas() -> &'static Path {
        Path::new("/areas")
    }

    #[test]
    fn a_call_is_checked_before_anything_runs() {
        let good = job(
            false,
            "docx_get_text",
            "{\"format\":\"plain\"}",
            "files://documents/a.docx",
            areas(),
        )
        .unwrap();
        assert_eq!(
            good.document,
            Some(PathBuf::from("/areas/documents/a.docx"))
        );
        assert_eq!(
            good.args.get("format"),
            Some(&Value::String("plain".into()))
        );
        assert!(!good.change && !good.saves());
        for tool in ["", "rm_rf", "docx_", "docx_Get", "--http", "docx_get text"] {
            assert_eq!(
                job(false, tool, "{}", "", areas()),
                Err(Refusal::Tool),
                "{tool}"
            );
        }
        for args in ["", "[]", "{", "{\"a\":}", "null"] {
            assert_eq!(
                job(false, "docx_get_text", args, "", areas()),
                Err(Refusal::Args),
                "{args}"
            );
        }
        for place in [
            "/etc/passwd",
            "files://documents/../../etc/passwd",
            "files://documents",
            "file:///etc/passwd",
            "files://documents/a\n.docx",
            "--allow-dir",
        ] {
            assert_eq!(
                job(false, "docx_get_text", "{}", place, areas()),
                Err(Refusal::Place),
                "{place}"
            );
        }
        assert_eq!(
            (
                Refusal::Tool.code(),
                Refusal::Args.code(),
                Refusal::Place.code()
            ),
            (1, 2, 3)
        );
    }

    #[test]
    fn a_path_argument_is_an_address_below_the_areas_or_refused() {
        let save = job(
            true,
            "app_save_document",
            "{\"path\":\"files://documents/b.docx\"}",
            "files://documents/a.docx",
            areas(),
        )
        .unwrap();
        assert_eq!(
            save.args.get("path"),
            Some(&Value::String("/areas/documents/b.docx".into()))
        );
        assert!(!save.saves(), "the tool writes the file itself");
        for path in [
            "\"/etc/shadow\"",
            "\"b.docx\"",
            "\"files://documents/../x\"",
            "\"\"",
            "7",
            "null",
        ] {
            let args = format!("{{\"path\":{path}}}");
            assert_eq!(
                job(
                    true,
                    "app_save_document",
                    &args,
                    "files://documents/a.docx",
                    areas()
                ),
                Err(Refusal::Place),
                "{path}"
            );
        }
    }

    #[test]
    fn opening_takes_the_address_as_its_path_and_only_changes_are_saved() {
        // opening is the tool itself: the address becomes its path
        let open = job(false, OPEN, "{}", "files://documents/a.docx", areas()).unwrap();
        assert_eq!(open.document, None);
        assert_eq!(
            open.args.get("path"),
            Some(&Value::String("/areas/documents/a.docx".into()))
        );
        // a change of an opened document is saved; a reading call never is
        assert!(job(
            true,
            "docx_replace_text",
            "{}",
            "files://documents/a.docx",
            areas()
        )
        .unwrap()
        .saves());
        assert!(!job(true, "docx_replace_text", "{}", "", areas())
            .unwrap()
            .saves());
        assert!(
            !job(true, EXPORT, "{}", "files://documents/a.docx", areas())
                .unwrap()
                .saves()
        );
    }

    #[test]
    fn the_program_is_limited_to_the_areas_and_reads_only_unless_it_may_change() {
        let dirs = [
            PathBuf::from("/areas/documents"),
            PathBuf::from("/areas/home"),
        ];
        let text = |change: bool| -> Vec<String> {
            arguments(change, &dirs)
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            text(false),
            [
                "--mcp",
                "--read-only",
                "--allow-dir",
                "/areas/documents",
                "--allow-dir",
                "/areas/home"
            ]
        );
        assert_eq!(
            text(true),
            [
                "--mcp",
                "--allow-dir",
                "/areas/documents",
                "--allow-dir",
                "/areas/home"
            ]
        );
        for change in [false, true] {
            assert!(!text(change).iter().any(|a| a == "--http" || a == "--call"));
        }
        assert_eq!(
            arguments(false, &[]).len(),
            2,
            "no area: no file is reachable"
        );
    }

    #[test]
    fn requests_are_single_lines_and_answers_are_read_strictly() {
        let mut args = Map::new();
        args.insert("find".into(), Value::String("a\nb".into()));
        let line = request(2, "docx_replace_text", &args);
        assert!(!line.contains('\n'));
        let sent: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(sent["method"], "tools/call");
        assert_eq!(sent["params"]["name"], "docx_replace_text");
        assert_eq!(sent["params"]["arguments"]["find"], "a\nb");

        let ok = r#"{"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"{}"}],"structuredContent":{"replaced":1},"isError":false}}"#;
        assert_eq!(answer(ok, 2).unwrap(), json!({ "replaced": 1 }));
        assert_eq!(
            answer(ok, 3),
            Err(Failure::Program),
            "an answer to another request"
        );
        let failed = r#"{"jsonrpc":"2.0","id":2,"result":{"content":[],"structuredContent":{"error":{"code":"file_not_found","message":"a.docx"}},"isError":true}}"#;
        assert_eq!(
            answer(failed, 2),
            Err(Failure::Tool("file_not_found: a.docx".into()))
        );
        let refused = r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32602,"message":"unknown tool docx_replace_text"}}"#;
        assert_eq!(
            answer(refused, 2),
            Err(Failure::Tool(
                "request_refused: unknown tool docx_replace_text".into()
            ))
        );
        for bad in [
            "",
            "not json",
            "{}",
            r#"{"id":2}"#,
            r#"{"id":2,"result":{}}"#,
        ] {
            assert_eq!(answer(bad, 2), Err(Failure::Program), "{bad}");
        }
        assert_eq!(document_id(&json!({ "document_id": "d1" })).unwrap(), "d1");
        assert_eq!(
            document_id(&json!({ "document_id": 1 })),
            Err(Failure::Program)
        );
        let saved = save_args("d1", Path::new("/areas/documents/a.docx"));
        assert_eq!(
            Value::Object(saved),
            json!({ "document_id": "d1", "path": "/areas/documents/a.docx", "overwrite": true })
        );
    }

    #[test]
    fn results_and_error_lines_are_bounded() {
        assert_eq!(result_text(&json!({ "a": 1 })).unwrap(), "{\"a\":1}");
        let big = json!({ "text": "x".repeat(office::MAX_RESULT) });
        assert_eq!(result_text(&big), Err(Failure::Size));
        let line = error_line("internal", &"م".repeat(office::MAX_ERROR));
        assert!(line.len() <= office::MAX_ERROR && line.starts_with("internal: م"));
        assert_eq!(error_line("a", "b\nc\u{1b}[0m"), "a: b c [0m");
    }
}
