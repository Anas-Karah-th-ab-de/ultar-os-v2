//! Plain slips of a small model in a call for a document, set right before anybody is asked: the
//! sheet of a workbook that has only one, the file's name as the person wrote it, the address of
//! the one file of a name, and the end of a letter. (It copies the words of an example, "the name
//! xlsx_list_sheets gives", or writes Ausgaben.xlsx for ausgaben.xlsx: four steps, no cell
//! written. For "add a sentence to the letter" it never found the number of the last paragraph
//! and made up names of tools instead – test VM, 25.12.2026.) What the person said stays as it
//! is, also when it is not there: then they are told, and nothing is written elsewhere. The
//! system dialog names the document, the place in it and the content in any case.

use crate::sources::file_name;
use crate::toolbox::BusTools;
use crate::toolbox_office::args_of;
use crate::tools::{self, Call};
use serde_json::{json, Value};

/// The argument of the office tools that names a sheet.
pub(crate) const SHEET: &str = "sheet";

/// Whether the person said `name` of a sheet in `asked` – the name of the document at `place`
/// aside: "ausgaben.xlsx" says nothing about its sheet "Ausgaben".
pub(crate) fn said(name: &str, asked: &str, place: &str) -> bool {
    let document = file_name(place).to_lowercase();
    let asked = asked.to_lowercase();
    let rest = match document.is_empty() {
        true => asked,
        false => asked.replace(&document, " "),
    };
    !name.trim().is_empty() && rest.contains(&name.trim().to_lowercase())
}

/// `place` with the file's name as the person wrote it in `asked`, when only the size of the
/// letters differs. (Names with other signs than letters of a computer's alphabet are left.)
fn spelled(place: &str, asked: &str) -> Option<String> {
    let (folder, name) = place.rsplit_once('/')?;
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if name.is_empty() || !name.chars().all(plain) || asked.contains(name) {
        return None;
    }
    let at = asked
        .to_ascii_lowercase()
        .find(&name.to_ascii_lowercase())?;
    Some(format!("{folder}/{}", asked.get(at..at + name.len())?))
}

/// The tool of the office program that adds a paragraph.
const PARAGRAPH: &str = "docx_insert_paragraph";

/// Whether `tool` is for adding words to a letter: one of the office program's two
/// (`docx_insert_text`, `docx_insert_paragraph`), or a made-up name that says so
/// (`docx_append_text`). What adds something else (`docx_insert_text_box`) is not.
fn adds_words(tool: &str) -> bool {
    const DOES: [&str; 4] = ["insert", "append", "add", "write"];
    const WHAT: [&str; 8] = [
        "text",
        "paragraph",
        "sentence",
        "line",
        "content",
        "at",
        "to",
        "end",
    ];
    let Some(name) = tool.strip_prefix("docx_") else {
        return false;
    };
    let mut words = name.split('_');
    words.next().is_some_and(|does| DOES.contains(&does)) && words.all(|w| WHAT.contains(&w))
}

/// Whether `value` says nothing about a place in a letter, or that it is the end.
fn at_the_end(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(word) => {
            let word = word.trim().to_lowercase();
            word.is_empty() || crate::msg::AT_THE_END.contains(&word.as_str())
        }
        Value::Number(n) => n.as_i64() == Some(-1),
        _ => false,
    }
}

/// The words that arguments want at the end of a letter: the only thing they say besides the
/// end. (A line break needs a paragraph of its own: that is left to the model.)
fn for_the_end(args: &Value) -> Option<&str> {
    let mut said = args.as_object()?.values().filter(|v| !at_the_end(v));
    let words = said.next()?.as_str()?;
    let one = said.next().is_none() && !words.contains(['\n', '\r']);
    one.then_some(words)
}

/// The one address in `found` (one on each line) of a file called exactly `name`.
fn the_one<'a>(name: &str, found: &'a str) -> Option<&'a str> {
    let mut called = found.lines().filter(|place| file_name(place) == name);
    let one = called.next()?;
    called.next().is_none().then_some(one)
}

impl BusTools<'_> {
    /// `call` with its slips set right, as far as that is certain.
    pub(crate) fn mended(&self, mut call: Call) -> Call {
        if let Some(place) = self.whole(&call) {
            call.args.insert("place".to_owned(), place);
        }
        if let Some(place) = spelled(call.arg("place"), &self.shown) {
            call.args.insert("place".to_owned(), place);
        }
        let office = matches!(call.tool.as_str(), "office_read" | "office_change");
        if !office || !self.may("office_read") {
            return call;
        }
        if call.arg("tool").starts_with("xlsx_") {
            if let Some(args) = self.with_the_only_sheet(&call) {
                call.args.insert("args".to_owned(), args);
            }
        } else if let Some(end) = self.at_its_end(&call) {
            return end;
        }
        call
    }

    /// Whether the person left `tool` open: nothing is looked up for a call that is closed.
    fn may(&self, tool: &str) -> bool {
        tools::find(tool).is_some_and(|t| self.limits.closes(t).is_none())
    }

    /// The address of the document a model gave only the name of, when there is one of that
    /// name.
    fn whole(&self, call: &Call) -> Option<String> {
        let place = call.arg("place");
        let takes = tools::find(&call.tool)?.args.contains(&"place");
        if !takes || place.is_empty() || place.contains("://") || !self.may("find_files") {
            return None;
        }
        let name = file_name(place);
        let told = self.files_called(&name).ok().filter(|told| told.ok)?;
        the_one(&name, &told.text).map(str::to_owned)
    }

    /// The call that adds its words as the last paragraph of the letter, when they are to go to
    /// its end or no place is named.
    pub(crate) fn at_its_end(&self, call: &Call) -> Option<Call> {
        if call.tool != "office_change" || !adds_words(call.arg("tool")) {
            return None;
        }
        let args: Value = serde_json::from_str(&args_of(call)).ok()?;
        let words = for_the_end(&args)?;
        let last = self.looked_at(call).ok()?.get("paragraphs")?.as_u64()?;
        let args = json!({ "paragraph": last.checked_sub(1)?, "position": "after", "text": words });
        let mut end = call.clone();
        end.args.insert("tool".to_owned(), PARAGRAPH.to_owned());
        end.args.insert("args".to_owned(), args.to_string());
        Some(end)
    }

    /// The arguments of `call` with the only sheet of its workbook, when they need a sheet and
    /// name none, or one that neither the workbook nor the person knows.
    fn with_the_only_sheet(&self, call: &Call) -> Option<String> {
        let mut args: Value = serde_json::from_str(&args_of(call)).ok()?;
        let fields = args.as_object_mut()?;
        let named = fields
            .get(SHEET)
            .and_then(Value::as_str)
            .unwrap_or_default();
        // (while incognito nobody keeps what was asked: a name that is there stays)
        let sure = named.is_empty() || !self.shown.is_empty();
        if !sure || said(named, &self.shown, call.arg("place")) {
            return None;
        }
        let tool = self.office_describes(call.arg("tool")).ok()??;
        let schema: Value = serde_json::from_str(&tool.schema).ok()?;
        let needs = schema.get("required")?.as_array()?;
        if !needs.iter().any(|name| name == SHEET) {
            return None;
        }
        let sheets = self.opened(call).ok()?;
        let [only] = &sheets[..] else {
            return None;
        };
        fields.insert(SHEET.to_owned(), Value::String(only.clone()));
        Some(args.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_said_by_the_person_only_outside_the_documents_name() {
        let place = "files://documents/ausgaben.xlsx";
        let asked = "Schreib in ausgaben.xlsx im Blatt Januar in die Zelle B2 die Zahl 7.";
        assert!(said("Januar", asked, place) && said("januar", asked, place));
        assert!(!said("Ausgaben", asked, place) && !said("", asked, place));
        assert!(said(
            "Ausgaben",
            "D5 im Blatt Ausgaben von ausgaben.xlsx",
            place
        ));
    }

    #[test]
    fn words_go_to_the_end_when_no_other_place_is_named() {
        for tool in [
            "docx_insert_text",
            PARAGRAPH,
            "docx_append_text",
            "docx_append",
        ] {
            assert!(adds_words(tool), "{tool}");
        }
        for other in [
            "docx_insert_text_box",
            "docx_add_comment",
            "docx_replace_text",
            "docx_insert_page_break",
            "xlsx_insert_rows",
            "docx_",
        ] {
            assert!(!adds_words(other), "{other}");
        }
        for args in [
            json!({ "text": "Best wishes" }),
            json!({ "at": "end", "text": "Best wishes" }),
            json!({ "position": "End", "content": "Best wishes" }),
            json!({ "paragraph": -1, "position": "after", "text": "Best wishes" }),
            json!({ "at": null, "text": "Best wishes" }),
        ] {
            assert_eq!(for_the_end(&args), Some("Best wishes"), "{args}");
        }
        for elsewhere in [
            json!({ "at": { "paragraph": 1, "offset": 0 }, "text": "Best wishes" }),
            json!({ "paragraph": 0, "position": "before", "text": "Best wishes" }),
            json!({ "at": "start", "text": "Best wishes" }),
            json!({ "paragraph": 2, "text": "Best wishes" }),
            json!({ "text": "Best wishes\nAmal" }),
            json!({ "position": "end" }),
            json!("Best wishes"),
        ] {
            assert_eq!(for_the_end(&elsewhere), None, "{elsewhere}");
        }
    }

    #[test]
    fn a_name_means_the_one_file_that_is_called_so() {
        let one = "files://documents/letter.docx";
        let found = format!("{one}\nfiles://documents/old%20letter.docx");
        assert_eq!(the_one("letter.docx", &found), Some(one));
        let two = format!("{one}\nfiles://downloads/letter.docx");
        assert_eq!(the_one("letter.docx", &two), None);
        assert_eq!(the_one("letter.docx", ""), None);
    }

    #[test]
    fn a_files_name_is_written_as_the_person_wrote_it() {
        let asked = "Schreib in ausgaben.xlsx in die Zelle D5 die Zahl 42.";
        let right = |place: &str| spelled(place, asked);
        assert_eq!(
            right("files://documents/2026/Ausgaben.XLSX").as_deref(),
            Some("files://documents/2026/ausgaben.xlsx")
        );
        for as_it_is in [
            "files://documents/ausgaben.xlsx",
            "files://documents/other.xlsx",
            "files://documents/%C3%84.xlsx",
            "files://documents/",
            "",
        ] {
            assert_eq!(right(as_it_is), None, "{as_it_is}");
        }
    }
}
