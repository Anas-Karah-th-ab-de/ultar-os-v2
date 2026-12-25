//! Plain slips of a small model in a call for a document, set right before anybody is asked: the
//! sheet of a workbook that has only one, and the file's name as the person wrote it. (It copies
//! the words of an example, "the name xlsx_list_sheets gives", or writes Ausgaben.xlsx for
//! ausgaben.xlsx: four steps, no cell written – test VM, 25.12.2026.) What the person said stays
//! as it is, also when it is not there: then they are told, and nothing is written elsewhere. The
//! system dialog names the document, the sheet and the content in any case.

use crate::sources::file_name;
use crate::toolbox::BusTools;
use crate::toolbox_office::args_of;
use crate::tools::{self, Call};
use serde_json::Value;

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

impl BusTools<'_> {
    /// `call` with its slips set right, as far as that is certain.
    pub(crate) fn mended(&self, mut call: Call) -> Call {
        if let Some(place) = spelled(call.arg("place"), &self.shown) {
            call.args.insert("place".to_owned(), place);
        }
        let office = matches!(call.tool.as_str(), "office_read" | "office_change");
        let reads = tools::find("office_read").is_some_and(|t| self.limits.closes(t).is_none());
        if office && reads && call.arg("tool").starts_with("xlsx_") {
            if let Some(args) = self.with_the_only_sheet(&call) {
                call.args.insert("args".to_owned(), args);
            }
        }
        call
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
