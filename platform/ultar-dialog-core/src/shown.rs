//! The words the dialog shows for one action of the helper.
//!
//! The grant is bound to the action's subject (the tool and every argument, by its digest); the
//! words are made from the same subject and from nothing else, but for one thing: a drive. The
//! subject has its folder or its id, which the kernel named (`usb0-2048`); the person knows it by
//! its label, and that only the drive service tells. For the usual changes of a
//! document its arguments – JSON a model wrote – become words a person reads: `D5 = 42`, one
//! text for another, a text put in. That is done only when every one of them is understood:
//! anything else is shown as it is, so that nothing is agreed to unseen. An address is shown as
//! the way to the file, and what is very long is cut, with its length named.

use crate::named::{named, steps_of};
use serde_json::{Map, Value};
use ultar_bus::doc_service::decoded;
use ultar_bus::messages::sysdialog::{ActionSubject, Authenticate, ACTION_KEY_PREFIX};
use ultar_bus::messages::volumes::{Mounted, VolumesState};
use ultar_bus::{Text, TextArg};
use ultar_i18n::unseen::is_plain_name;
use ultar_i18n::Translator;

/// Most characters of one argument that are shown.
pub const MOST: usize = 900;
/// Most cells named one by one.
const CELLS: usize = 8;
/// Most characters of one cell.
const CELL: usize = 80;
/// The arguments that hold the address of a file or a folder (`files://…`), where it is one.
const PLACES: [&str; 4] = ["place", "project", "package", "file"];
/// The area whose folders are the drives.
const DRIVES: &str = "removable";
/// The areas whose names are in the catalogue (`agent.place.<area>`).
const AREAS: [&str; 8] = [
    "documents",
    "downloads",
    "desktop",
    "home",
    DRIVES,
    "media-pictures",
    "media-music",
    "media-videos",
];

/// Says a text of the catalogue in the person's language.
pub type Say<'a> = &'a dyn Fn(&Text) -> String;

/// What the drives are called in the person's language, by what the drive service told last. The
/// dialog never waits for that service: a drive it has not told of is just a drive of its kind
/// ("USB drive").
#[derive(Clone, Copy)]
pub struct Drives<'a> {
    /// What it told.
    pub told: &'a VolumesState,
    /// The language.
    pub tr: &'a Translator,
}

impl Drives<'_> {
    /// The drive with the folder or the id `which`.
    fn called(self, which: &str) -> String {
        self.told.called(which, self.tr)
    }
}

/// The drives the words for `subject` name, as `told` knows them; for a flow those of its steps.
pub(crate) fn on_drives<'a>(
    subject: &ActionSubject,
    told: &'a VolumesState,
) -> Vec<Option<&'a Mounted>> {
    if let Some(steps) = steps_of(subject) {
        return steps.iter().flat_map(|s| on_drives(s, told)).collect();
    }
    let one = |(name, value): &(String, String)| match name.as_str() {
        "drive" => Some(told.meant(value)),
        name if PLACES.contains(&name) => {
            let mut parts = value.strip_prefix("files://")?.split('/');
            let on_a_drive = parts.next() == Some(DRIVES);
            let folder = parts.find(|part| on_a_drive && !part.is_empty())?;
            Some(told.meant(&decoded(folder)?))
        }
        _ => None,
    };
    subject.args.iter().filter_map(one).collect()
}

/// The words of an administrator's question: made from its subject when it has one.
pub fn asked(ask: &Authenticate, drives: Drives<'_>, say: Say<'_>) -> Text {
    match &ask.subject {
        Some(subject) => shown(subject, drives, say),
        None => ask.action.clone(),
    }
}

/// The words for `subject`.
pub fn shown(subject: &ActionSubject, drives: Drives<'_>, say: Say<'_>) -> Text {
    let words = readable(subject, drives, say);
    if let Some(text) = words.or_else(|| named(subject, drives, say)) {
        return text;
    }
    let mut text = subject.text();
    for ((name, _), arg) in subject.args.iter().zip(&mut text.args) {
        if let TextArg::Verbatim(value) = arg {
            let known = match name.as_str() {
                "drive" => Some(drives.called(value)),
                name if PLACES.contains(&name) => way(value, drives, say),
                _ => None,
            };
            *value = known.unwrap_or_else(|| cut(value, say));
        }
    }
    text
}

pub(crate) fn words(key: &str, args: Vec<String>) -> Text {
    let args = args.into_iter().map(TextArg::Verbatim).collect();
    Text {
        key: key.to_owned(),
        args,
    }
}

/// `text` as far as it is shown; a longer one says how long it is.
pub(crate) fn cut(text: &str, say: Say<'_>) -> String {
    let all = text.chars().count();
    if all <= MOST {
        return text.to_owned();
    }
    let start = text.chars().take(MOST).collect();
    let all = i64::try_from(all).unwrap_or(i64::MAX);
    say(&words("agent.change.cut", vec![start]).with(TextArg::Number(all)))
}

/// The way to the file at `address`: the area by its name, then the folders (`Documents ›
/// Letters › rent.docx`), a drive as the person knows it; `None`: no address of an area, a name
/// with a character nobody sees (the address shows it as `%XX`), or a part that is no name.
fn way(address: &str, drives: Drives<'_>, say: Say<'_>) -> Option<String> {
    let mut parts = address.strip_prefix("files://")?.split('/');
    let area = parts.next().filter(|area| AREAS.contains(area))?;
    let mut out = say(&Text::key(&format!("agent.place.{area}")));
    let parts = parts.filter(|part| !part.is_empty());
    for (depth, part) in parts.enumerate() {
        let mut name = decoded(part).filter(|name| is_plain_name(name))?;
        if name == "." || name == ".." || name.contains('/') {
            return None;
        }
        if area == DRIVES && depth == 0 {
            name = drives.called(&name);
        }
        out.push_str(" › ");
        out.push_str(&name);
    }
    Some(out)
}

/// The arguments of a change, each taken once; what is left at the end was not understood.
struct Args(Map<String, Value>);

impl Args {
    fn text(&mut self, name: &str) -> Option<String> {
        match self.0.remove(name)? {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    /// Takes what changes nothing about the words: who wrote it, which state it is made on, and
    /// whether capitals count when a text is looked for.
    fn all_taken(mut self) -> bool {
        for quiet in ["author", "expected_revision", "match_case"] {
            self.0.remove(quiet);
        }
        self.0.is_empty()
    }
}

/// The words of a usual change of a document; `None`: another action, or not all of it is
/// understood.
fn readable(subject: &ActionSubject, drives: Drives<'_>, say: Say<'_>) -> Option<Text> {
    let arg = |name: &str| {
        let found = subject.args.iter().find(|(n, _)| n == name);
        found.map(|(_, value)| value.as_str())
    };
    let place = || way(arg("place")?, drives, say);
    if subject.tool == "sheet_write" {
        let (sheet, range) = split(arg("range")?);
        return cells(place()?, sheet, &range, &rows_of(arg("values")?), say);
    }
    if subject.tool != "office_change" {
        return None;
    }
    let args: Value = serde_json::from_str(arg("args")?).ok()?;
    let mut args = Args(args.as_object()?.clone());
    match arg("tool")? {
        "xlsx_set_cells" => {
            let (sheet, range) = (args.text("sheet")?, args.text("range")?);
            let values = args.0.remove("values")?;
            args.all_taken()
                .then(|| cells(place()?, Some(sheet), &range, &values, say))?
        }
        "docx_replace_text" | "pptx_replace_text" | "xlsx_replace_text" => {
            let (find, with) = (args.text("find")?, args.text("replace")?);
            let first = args.0.remove("all") == Some(Value::Bool(false));
            let key = if first {
                "agent.change.replace_first".to_owned()
            } else {
                format!("{ACTION_KEY_PREFIX}doc_replace")
            };
            let place = place()?;
            args.all_taken()
                .then(|| words(&key, vec![place, cut(&find, say), cut(&with, say)]))
        }
        "docx_insert_text" => {
            let mut at = Args(args.0.remove("at")?.as_object()?.clone());
            let paragraph = at.0.remove("paragraph")?;
            let _ = at.0.remove("offset");
            let text = args.text("text")?;
            (at.all_taken() && args.all_taken())
                .then(|| inserted(place()?, &paragraph, &text, say))?
        }
        "docx_insert_paragraph" => {
            let paragraph = args.0.remove("paragraph")?;
            let text = args.text("text")?;
            let _ = args.text("position");
            args.all_taken()
                .then(|| inserted(place()?, &paragraph, &text, say))?
        }
        _ => None,
    }
}

/// A text put in at `paragraph` (counted from 0 by the program, from 1 by people).
fn inserted(place: String, paragraph: &Value, text: &str, say: Say<'_>) -> Option<Text> {
    let paragraph = i64::try_from(paragraph.as_u64()?).ok()?.checked_add(1)?;
    let text = TextArg::Verbatim(cut(text, say));
    let insert = Text::key("agent.change.insert").with(TextArg::Verbatim(place));
    Some(insert.with(TextArg::Number(paragraph)).with(text))
}

/// `Sheet2!B2` as the sheet and the range on it.
fn split(range: &str) -> (Option<String>, String) {
    match range.rsplit_once('!') {
        Some((sheet, range)) => (
            Some(sheet.trim_matches('\'').to_owned()),
            range.trim().to_owned(),
        ),
        None => (None, range.trim().to_owned()),
    }
}

/// The values of `sheet_write` as rows: a JSON list of them, one row, one value, or lines with
/// tabs between the cells.
fn rows_of(values: &str) -> Value {
    if let Ok(value) = serde_json::from_str::<Value>(values.trim()) {
        return match value {
            Value::Array(rows) if rows.iter().any(Value::is_array) => Value::Array(rows),
            row @ Value::Array(_) => Value::Array(vec![row]),
            one => Value::Array(vec![Value::Array(vec![one])]),
        };
    }
    let row = |line: &str| line.split('\t').map(Value::from).collect::<Vec<_>>();
    values.lines().map(row).collect()
}

/// Column and row (from 1) of a cell like `D5` or `$D$5`.
fn cell_of(name: &str) -> Option<(u32, u32)> {
    let name = name.replace('$', "").to_ascii_uppercase();
    let split = name.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = name.split_at(split);
    let column = letters.bytes().try_fold(0u32, |sum, b| {
        let digit = b.is_ascii_uppercase().then(|| u32::from(b - b'A') + 1)?;
        sum.checked_mul(26)?.checked_add(digit)
    })?;
    let row: u32 = digits.parse().ok()?;
    (column >= 1 && row >= 1).then_some((column, row))
}

fn name_of(mut column: u32, row: u32) -> String {
    let mut letters = Vec::new();
    while column > 0 {
        let digit = u8::try_from((column - 1) % 26).unwrap_or(0);
        letters.push(char::from(b'A' + digit));
        column = (column - 1) / 26;
    }
    letters.iter().rev().collect::<String>() + &row.to_string()
}

/// What a cell gets, on one line; `None`: something that is no value of a cell.
fn value_of(value: &Value, say: Say<'_>) -> Option<String> {
    let text = match value {
        Value::Null => return Some(say(&Text::key("agent.change.empty"))),
        Value::String(text) if text.is_empty() => {
            return Some(say(&Text::key("agent.change.empty")))
        }
        Value::String(text) => text.replace(['\n', '\r', '\t'], " "),
        Value::Number(_) | Value::Bool(_) => value.to_string(),
        Value::Array(_) | Value::Object(_) => return None,
    };
    let short: String = text.chars().take(CELL).collect();
    Some(if short.len() < text.len() {
        format!("{short} …")
    } else {
        short
    })
}

/// The change of cells: `D5 = 42`, the first ones of many, and how many more there are.
fn cells(
    place: String,
    sheet: Option<String>,
    range: &str,
    values: &Value,
    say: Say<'_>,
) -> Option<Text> {
    let mut named = Vec::new();
    let mut all = 0usize;
    match values {
        Value::Array(rows) => {
            let (column, row) = cell_of(range.split(':').next()?)?;
            for (down, cells) in rows.iter().enumerate() {
                for (beside, value) in cells.as_array()?.iter().enumerate() {
                    all += 1;
                    let value = value_of(value, say)?;
                    if named.len() < CELLS {
                        let column = column.checked_add(u32::try_from(beside).ok()?)?;
                        let row = row.checked_add(u32::try_from(down).ok()?)?;
                        named.push(format!("{} = {value}", name_of(column, row)));
                    }
                }
            }
        }
        // one value for the whole range
        one => {
            let cells: Vec<_> = range.split(':').map(cell_of).collect();
            cells.iter().all(Option::is_some).then_some(())?;
            all = 1;
            named.push(format!("{range} = {}", value_of(one, say)?));
        }
    }
    let rest = all - named.len();
    let mut list = named.join(", ");
    if rest > 0 {
        let more = words("agent.change.more", vec![list]);
        list = say(&more.with(TextArg::Number(i64::try_from(rest).ok()?)));
    }
    (all > 0).then(|| match sheet {
        Some(sheet) => words("agent.change.cells", vec![place, sheet, list]),
        None => words("agent.change.cells_here", vec![place, list]),
    })
}

#[cfg(test)]
#[path = "shown_tests.rs"]
mod tests;
