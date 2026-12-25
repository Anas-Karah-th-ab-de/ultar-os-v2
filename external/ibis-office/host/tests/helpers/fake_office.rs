//! Test helper, not shipped: a stand-in for `ibisOffice --mcp` – the office program's server
//! on standard input and output, one JSON message a line – as far as the helper's door needs
//! it. A "document" is a text file; it keeps to the real program's rules that matter here:
//! files only below `--allow-dir`, no changing tool with `--read-only`, a document must be
//! opened in the same run, nothing is written before `app_save_document`; `tools/list` names
//! the tools with the arguments the real program gives them (0.8.10). A "workbook" (`.xlsx`) is
//! a text file too: a line `[Name]` for each sheet, and a line `Name!A1=value` for each change.
//!
//! For the tests: `FAKE_OFFICE_LOG` (file) gets one line with the arguments of each run;
//! `FAKE_OFFICE_MODE` = `silent` (never answers), `garbage` (answers with no JSON) or `exit`
//! (ends at once); the tool arguments `fake_sleep_ms` (wait, then write `<document>.late`)
//! and `fake_big` (a result of that many bytes); a document whose name starts with `slow`
//! (every tool waits 4 s, then writes `<document>.late`); the text `fake_refuse` to replace
//! (the program says no although the arguments fit).

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

const READS: [&str; 6] = [
    "app_get_version",
    "app_open_document",
    "app_get_document_info",
    "docx_get_text",
    "docx_find_text",
    "xlsx_list_sheets",
];
const CHANGES: [&str; 4] = [
    "docx_replace_text",
    "docx_insert_paragraph",
    "xlsx_set_cells",
    "app_save_document",
];

struct Fake {
    read_only: bool,
    dirs: Vec<PathBuf>,
    open: HashMap<String, (PathBuf, String)>,
}

type Outcome = Result<Value, (&'static str, String)>;

/// The arguments of `tool` as the real program describes them: the handle of the document, then
/// the tool's own; the names in the second list are required.
fn schema(tool: &str) -> Value {
    let text = json!({ "type": "string" });
    let flag = json!({ "type": "boolean" });
    let (mut properties, mut required) = match tool {
        "app_get_version" => return json!({ "type": "object", "additionalProperties": false }),
        "app_open_document" => (json!({ "path": text }), vec!["path"]),
        "docx_get_text" => {
            let format = json!({ "type": "string", "enum": ["markdown", "plain"] });
            (json!({ "format": format }), vec![])
        }
        "docx_find_text" => (json!({ "query": text }), vec!["query"]),
        "docx_replace_text" => (
            json!({ "find": text, "replace": text, "match_case": flag }),
            vec!["find", "replace"],
        ),
        "docx_insert_paragraph" => {
            let position = json!({ "enum": ["before", "after"] });
            let number = json!({ "type": "integer", "minimum": 0 });
            (
                json!({ "paragraph": number, "position": position, "text": text }),
                vec!["paragraph"],
            )
        }
        "xlsx_set_cells" => {
            let one = json!({ "type": ["string", "number", "boolean", "null"] });
            let rows = json!({ "type": "array", "items": { "type": "array" } });
            let values = json!({ "oneOf": [rows, one] });
            (
                json!({ "sheet": text, "range": text, "values": values }),
                vec!["sheet", "range", "values"],
            )
        }
        "app_save_document" => (json!({ "path": text, "overwrite": flag }), vec!["path"]),
        _ => (json!({}), vec![]),
    };
    if tool != "app_open_document" {
        properties["document_id"] = text;
        required.insert(0, "document_id");
    }
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn text<'a>(args: &'a Value, name: &str) -> Result<&'a str, (&'static str, String)> {
    args.get(name)
        .and_then(Value::as_str)
        .ok_or(("invalid_argument", format!("{name} is required")))
}

/// The names of a workbook's sheets.
fn sheets(content: &str) -> Vec<String> {
    let name = |line: &str| Some(line.strip_prefix('[')?.strip_suffix(']')?.to_owned());
    content.lines().filter_map(name).collect()
}

impl Fake {
    fn allowed(&self, path: &Path) -> bool {
        let real = path
            .canonicalize()
            .ok()
            .or_else(|| Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?)));
        real.is_some_and(|real| {
            self.dirs
                .iter()
                .any(|dir| dir.canonicalize().is_ok_and(|dir| real.starts_with(dir)))
        })
    }

    fn document(&mut self, args: &Value) -> Result<&mut (PathBuf, String), (&'static str, String)> {
        let id = text(args, "document_id")?;
        self.open
            .get_mut(id)
            .ok_or(("no_such_document", format!("no open document {id}")))
    }

    fn tool(&mut self, name: &str, args: &Value) -> Outcome {
        self.dawdle(args);
        if let Some(bytes) = args.get("fake_big").and_then(Value::as_u64) {
            return Ok(json!({ "text": "x".repeat(bytes as usize) }));
        }
        match name {
            "app_get_version" => Ok(json!({ "name": "fake", "version": "0" })),
            "app_open_document" => {
                let path = PathBuf::from(text(args, "path")?);
                if !self.allowed(&path) {
                    return Err(("not_allowed_path", path.display().to_string()));
                }
                let content = std::fs::read_to_string(&path)
                    .map_err(|e| ("file_not_found", e.to_string()))?;
                let id = format!("d{}", self.open.len() + 1);
                self.open.insert(id.clone(), (path.clone(), content));
                Ok(json!({ "document_id": id, "kind": "docx", "path": path }))
            }
            "docx_get_text" => Ok(json!({ "text": self.document(args)?.1 })),
            "app_get_document_info" => {
                let paragraphs = self.document(args)?.1.lines().count();
                let id = &args["document_id"];
                Ok(json!({ "document_id": id, "dirty": false, "paragraphs": paragraphs }))
            }
            "docx_insert_paragraph" => self.paragraph(args),
            "xlsx_list_sheets" | "xlsx_set_cells" => self.workbook(name, args),
            "docx_find_text" => {
                let find = text(args, "query")?.to_owned();
                Ok(json!({ "found": self.document(args)?.1.matches(&find).count() }))
            }
            "docx_replace_text" => {
                let (find, replace) = (
                    text(args, "find")?.to_owned(),
                    text(args, "replace")?.to_owned(),
                );
                if find == "fake_refuse" {
                    return Err(("not_possible", "the document is protected".to_owned()));
                }
                let document = self.document(args)?;
                let count = document.1.matches(&find).count();
                document.1 = document.1.replace(&find, &replace);
                Ok(json!({ "replaced": count }))
            }
            _ => self.save(args),
        }
    }

    /// A new line of the text file, next to the one with the number `paragraph`.
    fn paragraph(&mut self, args: &Value) -> Outcome {
        let words = text(args, "text").unwrap_or_default().to_owned();
        let after = args.get("position") != Some(&json!("before"));
        let next_to = args.get("paragraph").and_then(Value::as_u64);
        let document = self.document(args)?;
        let mut lines: Vec<&str> = document.1.lines().collect();
        let at = next_to.map(|n| n as usize).filter(|n| *n < lines.len());
        let at = at.ok_or(("out_of_range", format!("{} paragraphs", lines.len())))?;
        lines.insert(at + usize::from(after), &words);
        document.1 = lines.join("\n");
        Ok(json!({ "paragraph": at + usize::from(after) }))
    }

    fn workbook(&mut self, name: &str, args: &Value) -> Outcome {
        let document = self.document(args)?;
        let names = sheets(&document.1);
        if name == "xlsx_list_sheets" {
            let sheet = |name: &String| json!({ "name": name, "state": "visible" });
            return Ok(json!({ "sheets": names.iter().map(sheet).collect::<Vec<_>>() }));
        }
        let sheet = text(args, "sheet")?.to_owned();
        let range = text(args, "range")?;
        if !names.contains(&sheet) {
            return Err(("no_such_sheet", format!("no sheet named {sheet}")));
        }
        let change = format!("{sheet}!{range}={}\n", args["values"]);
        document.1.push_str(&change);
        Ok(json!({ "cells": 1 }))
    }

    fn save(&mut self, args: &Value) -> Outcome {
        let path = PathBuf::from(text(args, "path")?);
        if !self.allowed(&path) {
            return Err(("not_allowed_path", path.display().to_string()));
        }
        if path.exists() && args.get("overwrite") != Some(&Value::Bool(true)) {
            return Err((
                "not_allowed_path",
                "exists: pass overwrite: true".to_owned(),
            ));
        }
        let content = self.document(args)?.1.clone();
        std::fs::write(&path, &content).map_err(|e| ("internal", e.to_string()))?;
        Ok(json!({ "saved": true, "bytes": content.len() }))
    }

    /// Waits as long as the test wants; a program that is not ended meanwhile leaves a trace.
    fn dawdle(&mut self, args: &Value) {
        let slow = self.document(args).is_ok_and(|(path, _)| {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            name.is_some_and(|n| n.starts_with("slow"))
        });
        let wait = args.get("fake_sleep_ms").and_then(Value::as_u64);
        if let Some(ms) = wait.or(slow.then_some(4000)) {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            if let Ok((path, _)) = self.document(args) {
                let _ = std::fs::write(path.with_extension("late"), "still here");
            }
        }
    }

    /// The tools with their arguments, the changing ones on a second page.
    fn list(&self, cursor: Option<&str>) -> Value {
        let reads = cursor.is_none();
        let names: &[&str] = if reads { &READS } else { &CHANGES };
        let tool = |name: &&str| {
            json!({
                "name": name,
                "description": format!("The stand-in of {name}."),
                "inputSchema": schema(name),
                "annotations": { "readOnlyHint": reads },
            })
        };
        let mut page = json!({ "tools": names.iter().map(tool).collect::<Vec<_>>() });
        if reads && !self.read_only {
            page["nextCursor"] = json!("changes");
        }
        page
    }

    fn handle(&mut self, line: &str) -> Value {
        let message: Value = serde_json::from_str(line).unwrap_or(Value::Null);
        let id = message.get("id").cloned().unwrap_or(Value::Null);
        let failure = |text: String| json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": text } });
        match message.get("method").and_then(Value::as_str) {
            Some("tools/call") => {}
            Some("tools/list") => {
                let cursor = message["params"]["cursor"].as_str();
                return json!({ "jsonrpc": "2.0", "id": id, "result": self.list(cursor) });
            }
            _ => return failure("no method".to_owned()),
        }
        let name = message["params"]["name"].as_str().unwrap_or("").to_owned();
        let offered =
            READS.contains(&name.as_str()) || (!self.read_only && CHANGES.contains(&name.as_str()));
        if !offered {
            return failure(format!("unknown tool {name}"));
        }
        let args = message["params"]
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let result = match self.tool(&name, &args) {
            Ok(value) => {
                json!({ "content": [{ "type": "text", "text": value.to_string() }], "structuredContent": value, "isError": false })
            }
            Err((code, text)) => {
                let body = json!({ "code": code, "message": text });
                json!({ "content": [{ "type": "text", "text": body.to_string() }], "structuredContent": { "error": body }, "isError": true })
            }
        };
        json!({ "jsonrpc": "2.0", "id": id, "result": result })
    }
}

/// Notes the arguments in the file `FAKE_OFFICE_LOG` names.
fn note(args: &[String]) {
    if let Some(log) = std::env::var_os("FAKE_OFFICE_LOG") {
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
        {
            let _ = writeln!(file, "{}", args.join("\t"));
        }
    }
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    note(&args);
    let mut fake = Fake {
        read_only: false,
        dirs: Vec::new(),
        open: HashMap::new(),
    };
    let mut rest = args.iter().peekable();
    // in the place of the package's loader (`--library-path DIR PROGRAM`): the program is itself
    if rest.next_if(|a| *a == "--library-path").is_some() {
        rest.nth(1);
    }
    if rest.next().map(String::as_str) != Some("--mcp") {
        eprintln!("fake office: --mcp first");
        return 2.into();
    }
    while let Some(arg) = rest.next() {
        match (arg.as_str(), rest.clone().next()) {
            ("--read-only", _) => fake.read_only = true,
            ("--allow-dir", Some(dir)) if Path::new(dir).is_dir() => {
                fake.dirs.push(PathBuf::from(dir));
                rest.next();
            }
            // --http, --call and anything else: this stand-in is the server on its input only
            _ => {
                eprintln!("fake office: {arg}");
                return 2.into();
            }
        }
    }
    let mode = std::env::var("FAKE_OFFICE_MODE").unwrap_or_default();
    if mode == "exit" {
        return 0.into();
    }
    let stdout = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let answer = match mode.as_str() {
            "silent" => continue,
            "garbage" => "this is no JSON".to_owned(),
            _ => fake.handle(&line).to_string(),
        };
        let mut out = stdout.lock();
        if writeln!(out, "{answer}")
            .and_then(|()| out.flush())
            .is_err()
        {
            break;
        }
    }
    0.into()
}
