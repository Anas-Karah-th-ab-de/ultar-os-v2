//! What is known against a use of Ultar Office before it is made – and before the person is
//! asked to confirm it.
//!
//! The office program describes its tools itself (`office.describe`): which exist, which only
//! read, and which arguments each takes. A call that does not fit goes back to the model with
//! that description. A change that fits is tried once without its effect: the document is
//! opened for reading, and a sheet the call names is looked up among the sheets of the
//! workbook. So nobody confirms what cannot happen (Gerätelauf 24.12.2026: `office_change` with
//! guessed arguments, four questions, four failures).

use crate::schema;
use crate::sources::file_name;
use crate::toolbox::BusTools;
use crate::toolbox_office::{args_of, failure, refused, LONG};
use crate::toolbox_office_mend::{said, SHEET};
use crate::tools::Call as ToolCall;
use serde_json::Value;
use std::sync::PoisonError;
use ultar_bus::messages::office::{selection, Describe, Described, Kind, Read};
use ultar_bus::{BusError, ErrorCode, Text, TextArg};

/// What the model is told when a tool needs a document and the call names none.
const NO_DOCUMENT: &str = "place is missing: name the document as files://<area>/<path>, \
     e.g. files://documents/report.docx";

/// Told when the person named a sheet that is not there and the model takes another one.
const NOT_ELSEWHERE: &str = "the person named a sheet that this workbook does not have: write \
     nowhere else, tell them which sheets there are";

/// Why the use of the other door is no good: a reading tool is used with `office_read`, a
/// changing one with `office_change`.
fn other_door(tool: &Described) -> String {
    let (does, with) = if tool.changes {
        (
            "changes the document",
            "office_change (the person confirms it)",
        )
    } else {
        ("only reads", "office_read (nobody is asked)")
    };
    format!("{} {does}: use it with {with}", tool.name)
}

/// Names in quotes, one after the other.
fn quoted(names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
    names.join(", ")
}

/// The helper's own tool for the usual case of an office tool, and its arguments, which a small
/// model gets right. (The apps behind them are on the phone; the desktop has Ultar Office.)
fn simpler(tool: &str) -> Option<(&'static str, &'static str)> {
    Some(match tool {
        "xlsx_set_cells" => ("sheet_write", "place, range (D5) and values ([[42]])"),
        "docx_insert_text" | "docx_insert_paragraph" => {
            ("doc_insert", "place and text (at the end)")
        }
        "docx_replace_text" => ("doc_replace", "place, find and with"),
        _ => return None,
    })
}

/// [`simpler`] in words, when that tool is not among the `missing`.
fn own_way(tool: &str, missing: &[&str]) -> Option<String> {
    let (own, takes) = simpler(tool).filter(|(own, _)| !missing.contains(own))?;
    Some(format!("the tool {own} with {takes} does it too"))
}

/// What is told about a tool the office program does not have: those of its family that share a
/// word with the name. (Sent to the whole list, a small model read it three times and made up
/// the next name – test VM, 25.12.2026.)
fn no_tool(name: &str) -> String {
    let mut words = name.split('_');
    let family = words.next().and_then(Kind::of).map(selection);
    let words: Vec<&str> = words.collect();
    let (reads, changes) = family.unwrap_or_default();
    let shares = |tool: &&&str| tool.split('_').skip(1).any(|w| words.contains(&w));
    let near = changes.iter().chain(reads).filter(shares);
    let near: Vec<&str> = near.copied().collect();
    let way = match near.is_empty() {
        true => "use office_tools to see them".to_owned(),
        false => format!("the nearest are {}", near.join(", ")),
    };
    format!("Ultar Office has no tool {name}; {way}")
}

/// The person's sentence for a sheet they named and the workbook at `place` does not have.
fn no_sheet(named: &str, place: &str, sheets: &[String]) -> Text {
    let words = [file_name(place), named.to_owned(), sheets.join(", ")];
    let words = words.map(TextArg::Verbatim).into_iter();
    words.fold(Text::key("agent.tells.no_sheet"), Text::with)
}

/// What stands against a call: `wrong` with its arguments, or a sheet that is none of `sheets`
/// (empty: not a workbook, or not looked at). `None`: nothing.
fn against(tool: &Described, wrong: &[String], args: &Value, sheets: &[String]) -> Option<String> {
    let sheet = args.get("sheet").and_then(Value::as_str);
    let sheet = sheet.filter(|s| !sheets.is_empty() && !sheets.iter().any(|name| name == s));
    if wrong.is_empty() && sheet.is_none() {
        return None;
    }
    let mut lines = Vec::new();
    if !wrong.is_empty() {
        lines.push(format!(
            "the arguments do not fit {}: {}",
            tool.name,
            wrong.join("; ")
        ));
    }
    if let Some(sheet) = sheet {
        lines.push(format!("this workbook has no sheet \"{sheet}\""));
    }
    if !sheets.is_empty() {
        lines.push(format!("its sheets: {}", quoted(sheets)));
    }
    if !wrong.is_empty() {
        let schema: Value = serde_json::from_str(&tool.schema).unwrap_or_default();
        lines.push(format!("{} takes: {}", tool.name, schema::told(&schema)));
    }
    Some(lines.join(". "))
}

impl BusTools<'_> {
    /// The tool as Ultar Office describes it; `Ok(None)`: its package is older and does not
    /// describe its tools; `Err`: what the model is told.
    pub(crate) fn office_describes(&self, tool: &str) -> Result<Option<Described>, String> {
        let ask = Describe {
            tools: vec![tool.to_owned()],
        };
        match self.office(&ask, LONG) {
            Ok(answer) => {
                let tool = answer.tools.into_iter().next().map(Some);
                tool.ok_or_else(|| no_tool(&ask.tools[0]))
            }
            Err(BusError::Remote(ErrorCode::UnknownMethod)) => Ok(None),
            Err(error) => Err(failure(&error).to_owned()),
        }
    }

    /// Why this call cannot work, as far as it is known without changing anything (`None`:
    /// nothing is known against it). `changes`: it came as `office_change`.
    pub(crate) fn office_refuses(&self, call: &ToolCall, changes: bool) -> Option<String> {
        if let Some(why) = refused(call) {
            return Some(why.to_owned());
        }
        let tool = match self.office_describes(call.arg("tool")) {
            Ok(tool) => tool?,
            Err(why) => return Some(why),
        };
        if tool.changes != changes {
            return Some(other_door(&tool));
        }
        if tool.document && call.arg("place").is_empty() {
            return Some(NO_DOCUMENT.to_owned());
        }
        let args: Value = serde_json::from_str(&args_of(call)).unwrap_or_default();
        let schema: Value = serde_json::from_str(&tool.schema).unwrap_or_default();
        let wrong = schema::mistakes(&schema, &args);
        // (a reading call that fits is not tried first: it is the try itself)
        let looked = if tool.document && (changes || !wrong.is_empty()) {
            self.opened(call)
        } else {
            Ok(Vec::new())
        };
        let sheets = match looked {
            Ok(sheets) => sheets,
            Err(why) => return Some(why),
        };
        let named = args.get(SHEET).and_then(Value::as_str).unwrap_or_default();
        if self.is_elsewhere(named, call.arg("place"), &sheets, changes) {
            return Some(format!("{NOT_ELSEWHERE}: {}", quoted(&sheets)));
        }
        let told = against(&tool, &wrong, &args, &sheets)?;
        let own = own_way(&tool.name, &self.limits.missing).filter(|_| !wrong.is_empty());
        Some(own.map_or(told.clone(), |own| format!("{told}. {own}")))
    }

    /// Whether a change goes to another sheet, `named`, than the one the person named and the
    /// workbook with `sheets` does not have. The model is told once; when it goes on elsewhere,
    /// the person's sentence is the answer ([`crate::tools::Toolbox::no_way`]).
    fn is_elsewhere(&self, named: &str, place: &str, sheets: &[String], changes: bool) -> bool {
        let theirs = said(named, &self.shown, place);
        let mut gone = self
            .sofar
            .no_sheet
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if theirs && !sheets.is_empty() && !sheets.iter().any(|name| name == named) {
            *gone = Some((no_sheet(named, place, sheets), 0));
        }
        let elsewhere = changes && !theirs && !named.is_empty();
        let known = gone.as_mut().filter(|_| elsewhere);
        known.map(|(_, tries)| *tries += 1).is_some()
    }

    /// Opens the document of a call for reading: the names of its sheets (none: it is no
    /// workbook), or why it cannot be opened.
    pub(crate) fn opened(&self, call: &ToolCall) -> Result<Vec<String>, String> {
        let told = self.looked_at(call)?;
        let sheets = told.get("sheets").and_then(Value::as_array);
        let name = |sheet: &Value| Some(sheet.get("name")?.as_str()?.to_owned());
        Ok(sheets.into_iter().flatten().filter_map(name).collect())
    }

    /// What the office program says about the document of a call: a workbook's sheets, or how
    /// many paragraphs a letter has.
    pub(crate) fn looked_at(&self, call: &ToolCall) -> Result<Value, String> {
        let book = call.arg("tool").starts_with("xlsx_");
        let look = if book {
            "xlsx_list_sheets"
        } else {
            "app_get_document_info"
        };
        let read = Read {
            tool: look.to_owned(),
            args: "{}".to_owned(),
            place: call.arg("place").to_owned(),
        };
        let reply = self.office(&read, LONG);
        let reply = reply.map_err(|error| failure(&error).to_owned())?;
        if !reply.error.is_empty() {
            return Err(self.office_says_no(&read.place, &reply.error));
        }
        Ok(serde_json::from_str(&reply.result).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set_cells() -> Described {
        let schema = json!({
            "type": "object",
            "properties": { "sheet": { "type": "string" }, "range": { "type": "string" },
                "values": {}, "expected_revision": { "type": "string" } },
            "required": ["sheet", "range", "values"],
            "additionalProperties": false
        });
        Described {
            name: "xlsx_set_cells".into(),
            changes: true,
            document: true,
            about: String::new(),
            schema: schema.to_string(),
        }
    }

    #[test]
    fn a_wrong_call_names_what_is_wrong_and_what_is_right() {
        let tool = set_cells();
        let schema: Value = serde_json::from_str(&tool.schema).unwrap();
        let sheets = ["Daten".to_owned(), "Zweites".to_owned()];
        let told = |args: Value, sheets: &[String]| {
            against(&tool, &schema::mistakes(&schema, &args), &args, sheets)
        };
        let first = told(json!({ "range": "D5", "values": 42 }), &sheets).unwrap();
        for part in [
            "\"sheet\" is missing",
            "\"Daten\", \"Zweites\"",
            "xlsx_set_cells takes: {",
        ] {
            assert!(first.contains(part), "{part}: {first}");
        }
        assert!(!first.contains("expected_revision"), "{first}");
        // the right form with a sheet that is not there: its names are the answer
        let args = json!({ "range": "D5", "sheet": "Sheet1", "values": [[42]] });
        assert_eq!(
            told(args.clone(), &sheets).unwrap(),
            "this workbook has no sheet \"Sheet1\". its sheets: \"Daten\", \"Zweites\""
        );
        assert_eq!(
            told(args, &[]),
            None,
            "the sheets are not known: the program decides"
        );
        let right = json!({ "range": "D5", "sheet": "Daten", "values": [[42]] });
        assert_eq!(told(right, &sheets), None);
    }

    /// The desktop has no small document apps: a tool that is not there is no advice.
    #[test]
    fn a_simpler_tool_is_named_only_where_it_is_there() {
        for (tool, own) in [
            ("xlsx_set_cells", "sheet_write"),
            ("docx_insert_text", "doc_insert"),
            ("docx_insert_paragraph", "doc_insert"),
            ("docx_replace_text", "doc_replace"),
        ] {
            assert!(crate::tools::find(own).is_some(), "{own}");
            assert!(own_way(tool, &[]).unwrap().contains(own), "{tool}");
            assert_eq!(own_way(tool, &[own]), None, "{tool}");
        }
        assert_eq!(own_way("docx_insert_table", &[]), None);
    }

    #[test]
    fn a_made_up_tool_gets_the_nearest_names() {
        let told = no_tool("docx_append_text");
        assert!(told.contains("no tool docx_append_text") && told.contains("docx_insert_text"));
        assert!(
            !told.contains("office_tools") && !told.contains("xlsx_"),
            "{told}"
        );
        for far in ["docx_make_coffee", "brew", "tea_text"] {
            assert!(
                no_tool(far).ends_with("use office_tools to see them"),
                "{far}"
            );
        }
    }

    #[test]
    fn each_tool_has_its_door() {
        let reads = Described {
            changes: false,
            ..set_cells()
        };
        assert!(other_door(&reads).ends_with("office_read (nobody is asked)"));
        assert!(other_door(&set_cells()).contains("office_change"));
    }
}
