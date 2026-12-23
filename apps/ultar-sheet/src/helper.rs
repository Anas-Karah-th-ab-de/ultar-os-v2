//! What the helper may do with a workbook file (manifest `[agent]`, contract
//! `ultar_bus::messages::doc_actions`): the same code as the window's assistant actions
//! ([`crate::agent`]), on a workbook opened for this one request. Reading never writes; a change
//! – confirmed by the person before the helper calls – is saved whole or not at all, and not
//! over a file another program wrote meanwhile. An open window notices the new file by itself
//! and asks before it overwrites ([`crate::saving`]).

use crate::agent::{Reply, Request as Ask};
use crate::book::Book;
use crate::core::Core;
use crate::file::{self, DocError, Format};
use std::path::Path;
use ultar_bus::doc_service::Actions;
use ultar_bus::messages::doc_actions::{
    Request, Told, ERROR_ACTION, ERROR_BUSY, ERROR_PLACE, ERROR_READ, ERROR_SIZE, ERROR_WRITE,
    SHEET,
};

/// The spreadsheet's side of the helper.
pub const ACTIONS: Actions = Actions {
    app: SHEET,
    look,
    change: Some(change),
    find: None,
};

/// Parts of an `.xlsx` the workbook model does not keep: with one of them in the file, the
/// original is kept beside it before the first change.
const NOT_KEPT: [&[u8]; 5] = [
    b"xl/charts/",
    b"xl/drawings/",
    b"xl/pivotTables/",
    b"xl/media/",
    b"xl/vbaProject.bin",
];

fn code(error: DocError) -> u32 {
    match error {
        DocError::TooBig => ERROR_SIZE,
        DocError::Damaged => ERROR_READ,
        _ => ERROR_PLACE,
    }
}

fn open(path: &Path) -> Result<Core, u32> {
    let opened = file::open(path).map_err(code)?;
    let mut book = Book::of(opened.book, Some(path.to_path_buf()), opened.format);
    book.stamp = opened.stamp;
    Ok(Core::new(book))
}

fn told(reply: Reply) -> Told {
    match reply {
        Reply::Done(text) => Told::done(&text),
        Reply::Refused(why) => Told::no(&why),
        Reply::Confirm | Reply::Open(_) => Told::no("not an action on a file"),
    }
}

fn look(request: &Request, path: &Path) -> Result<Told, u32> {
    if request.action != "read_range" {
        return Err(ERROR_ACTION);
    }
    let mut core = open(path)?;
    let range = request.arg("range").trim();
    if range.is_empty() {
        let sheets = core.book.wb.sheets.iter();
        let names: Vec<&str> = sheets.map(|s| s.name.as_str()).collect();
        return Ok(Told::done(&format!("sheets: {}", names.join(", "))));
    }
    Ok(told(core.read_range(range)))
}

/// The change `request` asks for (`Err`: why there is none).
fn wanted(request: &Request) -> Result<Ask, Told> {
    match request.action.as_str() {
        "write_range" => Ok(Ask::WriteRange {
            range: request.arg("range").trim().to_owned(),
            values: rows(request.arg("values")),
        }),
        "add_sheet" => Ok(Ask::AddSheet {
            name: request.arg("name").trim().to_owned(),
        }),
        _ => Err(Told::no("no such change")),
    }
}

/// The rows of `text`: one line each, cells separated by tabs.
fn rows(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

fn change(request: &Request, path: &Path) -> Result<Told, u32> {
    let ask = match wanted(request) {
        Ok(ask) => ask,
        Err(told) => return Ok(told),
    };
    let mut core = open(path)?;
    if core.book.format.is_text() && matches!(ask, Ask::AddSheet { .. }) {
        return Ok(Told::no("a text table (.csv) holds one sheet only"));
    }
    // checked as in the window; the person said yes in the system dialog already
    let reply = match core.agent(ask) {
        Reply::Confirm => core.agent_answer(true),
        refused => refused,
    };
    if let Reply::Done(_) = reply {
        save(&core, path)?;
    }
    Ok(told(reply))
}

fn save(core: &Core, path: &Path) -> Result<(), u32> {
    if core.book.changed_outside() {
        return Err(ERROR_BUSY);
    }
    if core.book.format == Format::Xlsx {
        keep_original(path)?;
    }
    file::save(path, &core.book.wb, core.book.format, core.book.active)
        .map(|_| ())
        .map_err(|_| ERROR_WRITE)
}

/// Copies a workbook with parts the model does not keep to `<name>.original.xlsx` (once).
fn keep_original(path: &Path) -> Result<(), u32> {
    let bytes = std::fs::read(path).map_err(|_| ERROR_PLACE)?;
    let holds = |part: &&[u8]| bytes.windows(part.len()).any(|w| w == *part);
    if !NOT_KEPT.iter().any(holds) {
        return Ok(());
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let copy = path.with_file_name(format!("{stem}.original.xlsx"));
    if std::fs::symlink_metadata(&copy).is_ok() {
        return Ok(());
    }
    file::write_atomic(&copy, &bytes).map_err(|_| ERROR_WRITE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn ask(action: &str, args: &[(&str, &str)]) -> Request {
        Request {
            action: action.to_owned(),
            place: String::new(),
            args: args
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect(),
        }
    }

    fn csv(tag: &str) -> PathBuf {
        let name = format!("sheet-helper-{tag}-{}.csv", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, "article,count\nscrews,10\n").unwrap();
        path
    }

    #[test]
    fn a_range_is_read_and_written_in_the_file() {
        let path = csv("write");
        let before = std::fs::read(&path).unwrap();
        let read = look(&ask("read_range", &[("range", "A1:B2")]), &path).unwrap();
        assert!(read.ok && read.text.contains("screws\t10"), "{}", read.text);
        assert_eq!(
            std::fs::read(&path).unwrap(),
            before,
            "reading writes nothing"
        );
        let args = [("range", "A3"), ("values", "nails\t20\nbolts\t30")];
        let wrote = change(&ask("write_range", &args), &path).unwrap();
        assert_eq!(wrote, Told::done("4 cells written"));
        let now = std::fs::read_to_string(&path).unwrap();
        assert!(
            now.contains("nails,20") && now.contains("bolts,30"),
            "{now}"
        );
        // refused: nothing is written
        for args in [
            [("range", "nonsense"), ("values", "x")],
            [("range", "A1"), ("values", "")],
        ] {
            assert!(!change(&ask("write_range", &args), &path).unwrap().ok);
        }
        assert!(
            !change(&ask("add_sheet", &[("name", "B")]), &path)
                .unwrap()
                .ok
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), now);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_file_written_meanwhile_is_left_alone() {
        let path = csv("busy");
        let mut core = open(&path).unwrap();
        core.book.set(0, 0, "changed");
        std::fs::write(&path, "somebody else wrote this,1\n").unwrap();
        assert_eq!(save(&core, &path), Err(ERROR_BUSY));
        let now = std::fs::read_to_string(&path).unwrap();
        assert!(now.starts_with("somebody else"));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(open(&path).err(), Some(ERROR_PLACE));
    }

    #[test]
    fn the_manifest_names_the_actions_of_the_contract() {
        use ultar_bus::messages::doc_actions::{Way, ACTIONS};
        let manifest = include_str!("../ultar-app.toml");
        let names = |change: bool| {
            let list: Vec<String> = ACTIONS
                .iter()
                .filter(|a| a.app == SHEET && (a.way == Way::Change) == change)
                .map(|a| format!("\"{}\"", a.name))
                .collect();
            format!("= [{}]", list.join(", "))
        };
        assert!(manifest.contains(&format!("actions     {}", names(false))));
        assert!(manifest.contains(&format!("confirm     {}", names(true))));
    }
}
