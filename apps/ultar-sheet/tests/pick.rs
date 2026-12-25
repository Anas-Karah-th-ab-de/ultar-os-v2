//! The spreadsheet app with a system picker (`docs/archiv/integration/file-picker.md`): "open"
//! and "save as" ask the person in the Files window and work on the open file that is
//! handed over – the app has no path to it and writes nothing into its own areas. The
//! test plays the window: it answers with the files the launcher would hand over.

mod common;

use common::*;
use std::fs::File;
use std::path::Path;
use ultar_i18n::Lang;
use ultar_sheet::app::{Out, SheetApp, State};
use ultar_sheet::ask::Ask;
use ultar_sheet::cmd::Cmd;
use ultar_sheet::file::{self, Format};
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;

fn picking_app(d: &Dirs) -> SheetApp {
    let mut a = app(d, Lang::En, ThemeKind::Dark, (1280.0, 800.0));
    a.set_picker(true);
    outs(&mut a);
    a
}

/// The file the launcher hands over to edit: it exists, open for reading and writing.
fn chosen(path: &Path) -> File {
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .unwrap()
}

/// The new file the launcher makes for "save as": it did not exist, write-only.
fn made(path: &Path) -> File {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .unwrap()
}

fn workbook(path: &Path) {
    let mut wb = ultar_office::sheet::Workbook::new();
    wb.sheets[0].set(0, 0, "7");
    wb.sheets[0].set(1, 0, "=A1*2");
    file::save(path, &wb, Format::Xlsx, 0).unwrap();
}

fn cell(path: &Path, r: u32, c: u32) -> String {
    file::open(path).unwrap().book.sheets[0]
        .get(r, c)
        .to_owned()
}

/// "Continue there" (OFFEN-PLAN 6.4): sheet and cell travel although the app knows no address, and
/// what is not saved goes as a draft of the whole workbook; the file stays as it was.
#[test]
fn a_workbook_goes_to_another_device_with_its_cell_and_what_is_not_saved() {
    let d = dirs("pick-continue");
    let path = d.areas.join("../budget.xlsx");
    workbook(&path);
    let mut a = picking_app(&d);
    a.run(Cmd::Open).unwrap();
    a.picked_open(chosen(&path), "budget.xlsx").unwrap();
    picked(&mut a);
    let sheet = a.core.book.sheet().name.clone();
    let place = |cell: &str| format!("files:///#sheet={sheet}&cell={cell}");
    assert_eq!(a.report().uri, place("A1"));
    let (seen, file) = (a.core.book.version, a.core.book.shared_key());
    put(&mut a, 4, 2, "11");
    assert!(a.core.book.dirty() && a.core.book.version != seen);
    assert_eq!(a.core.book.shared_key(), file, "still that file's workbook");
    let (name, bytes) = a.draft().unwrap();
    assert_eq!(name, "budget.xlsx");
    let there = d.areas.join("../there.xlsx");
    std::fs::write(&there, bytes).unwrap();
    assert_eq!(cell(&there, 4, 2), "11");
    assert_eq!(cell(&there, 0, 0), "7");
    assert_eq!(cell(&path, 4, 2), "", "nothing was saved here");
}

#[test]
fn a_workbook_from_the_picker_is_edited_in_place() {
    let d = dirs("pick-open");
    let outside = d.areas.join("../chosen");
    std::fs::create_dir_all(&outside).unwrap();
    let path = outside.join("budget.xlsx");
    workbook(&path);
    let mut a = picking_app(&d);
    // "open" asks the window, not for a name
    a.run(Cmd::Open).unwrap();
    assert!(a.question().is_none(), "no name question");
    assert!(outs(&mut a).contains(&Out::PickOpen));
    a.picked_open(chosen(&path), "budget.xlsx").unwrap();
    // the window goes on while a thread of its own reads
    assert_eq!(*a.state(), State::Loading("budget.xlsx".into()));
    picked(&mut a);
    assert_eq!(*a.state(), State::Ready);
    assert_eq!(a.core.book.shown(1, 0).text, "14");
    assert!(a.core.book.path.is_none(), "the app has no path to it");
    assert!(a.title().starts_with("budget.xlsx"));
    // Ctrl+S goes into the file the person chose, without a question
    put(&mut a, 0, 0, "8");
    assert!(a.core.book.dirty());
    ctrl(&mut a, 's');
    assert!(a.question().is_none() && !a.core.book.dirty());
    assert_eq!(cell(&path, 0, 0), "8");
    assert_eq!(cell(&path, 1, 0), "=A1*2");
    assert!(outs(&mut a).iter().all(|o| !matches!(o, Out::PickSave(_))));
    // with unsaved changes "open" asks about them first
    put(&mut a, 0, 0, "9");
    a.run(Cmd::Open).unwrap();
    assert!(matches!(a.question(), Some(Ask::Unsaved(_))));
    assert!(!outs(&mut a).contains(&Out::PickOpen));
    // nothing was written into the app's own areas
    let own = std::fs::read_dir(d.areas.join("documents"))
        .unwrap()
        .count();
    assert_eq!(own, 0);
}

#[test]
fn save_as_goes_into_the_file_handed_over_and_later_saves_into_it_again() {
    let d = dirs("pick-save");
    let mut a = picking_app(&d);
    put(&mut a, 0, 0, "42");
    // Ctrl+S on a new workbook asks the window where to save
    ctrl(&mut a, 's');
    assert!(a.question().is_none(), "no name question");
    let asked = outs(&mut a);
    assert!(asked
        .iter()
        .any(|o| matches!(o, Out::PickSave(name) if name.ends_with(".xlsx"))));
    let target = d.areas.join("../totals.xlsx");
    a.picked_save(made(&target), "totals.xlsx").unwrap();
    assert!(!a.core.book.dirty());
    assert!(a.core.book.path.is_none());
    assert!(a.title().starts_with("totals.xlsx"));
    assert_eq!(cell(&target, 0, 0), "42");
    put(&mut a, 0, 0, "43");
    ctrl(&mut a, 's');
    assert!(a.question().is_none() && !a.core.book.dirty());
    assert_eq!(cell(&target, 0, 0), "43");
    // "save as" suggests the name; a name that is no workbook is refused
    a.run(Cmd::SaveAs).unwrap();
    assert!(outs(&mut a).contains(&Out::PickSave("totals.xlsx".into())));
    let wrong = d.areas.join("../totals.docx");
    a.picked_save(made(&wrong), "totals.docx").unwrap();
    assert!(a.title().starts_with("totals.xlsx"));
    assert_eq!(std::fs::read(&wrong).unwrap(), b"");
    // delimited text by its ending
    a.run(Cmd::SaveAs).unwrap();
    let csv = d.areas.join("../totals.csv");
    a.picked_save(made(&csv), "totals.csv").unwrap();
    assert!(String::from_utf8_lossy(&std::fs::read(&csv).unwrap()).contains("43"));
    // an answer nobody asked for changes nothing
    let stray = d.areas.join("../stray.xlsx");
    a.picked_save(made(&stray), "stray.xlsx").unwrap();
    a.picked_open(chosen(&target), "totals.xlsx").unwrap();
    picked(&mut a);
    assert!(a.title().starts_with("totals.csv"));
    assert_eq!(std::fs::read(&stray).unwrap(), b"");
    // the picker could not hand anything over: said, nothing waits any more
    a.run(Cmd::SaveAs).unwrap();
    a.pick_failed().unwrap();
    assert!(a.core.message.is_some());
}

#[test]
fn what_is_no_workbook_is_said_and_without_a_picker_the_name_question_stays() {
    let d = dirs("pick-bad");
    let mut a = picking_app(&d);
    let path = d.areas.join("../broken.xlsx");
    std::fs::write(&path, b"not a workbook").unwrap();
    a.run(Cmd::Open).unwrap();
    a.picked_open(chosen(&path), "broken.xlsx").unwrap();
    picked(&mut a);
    assert!(matches!(a.state(), State::Damaged(_)));
    assert_eq!(std::fs::read(&path).unwrap(), b"not a workbook");
    let mut plain_app = app(&d, Lang::En, ThemeKind::Dark, (1280.0, 800.0));
    plain_app.run(Cmd::Open).unwrap();
    assert!(matches!(plain_app.question(), Some(Ask::Open)));
    plain(&mut plain_app, Key::Escape);
}
