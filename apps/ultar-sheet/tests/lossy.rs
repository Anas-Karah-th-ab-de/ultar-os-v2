//! A workbook with parts this app cannot keep (charts, comments, merged cells …): that is said
//! when it opens, and no save ever replaces the only original.

mod common;

use common::*;
use std::path::{Path, PathBuf};
use ultar_i18n::Lang;
use ultar_sheet::app::{Out, SheetApp};
use ultar_sheet::ask::Ask;
use ultar_sheet::file;
use ultar_ui::tokens::ThemeKind;

const RICH: &[u8] = include_bytes!("../../ultar-office/tests/fixtures/xlsxwriter-rich.xlsx");

fn opened(d: &Dirs, name: &str) -> (SheetApp, PathBuf) {
    let path = d.areas.join("documents").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, RICH).unwrap();
    let mut a = app(d, Lang::De, ThemeKind::Dark, (1280.0, 800.0));
    a.loaded(path.clone(), file::open(&path)).unwrap();
    (a, path)
}

/// "OK", the notice's only button.
fn close_notice(a: &mut SheetApp) {
    let [ok, cancel, _, _] = a.dialog_nodes();
    assert!(cancel.is_none());
    click(a, ok.unwrap());
}

fn beside(path: &Path, name: &str) -> PathBuf {
    path.with_file_name(name)
}

#[test]
fn the_first_save_keeps_the_original_beside_the_file() {
    let d = dirs("lossy-path");
    let (mut a, path) = opened(&d, "lager.xlsx");
    assert_eq!(a.question(), Some(&Ask::Lossy));
    shot(&mut a, "lossy");
    close_notice(&mut a);
    assert_eq!(a.question(), None);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        RICH,
        "opening writes nothing"
    );
    put(&mut a, 1, 1, "11");
    ctrl(&mut a, 's');
    assert!(!a.core.book.dirty());
    let original = beside(&path, "lager.original.xlsx");
    assert_eq!(std::fs::read(&original).unwrap(), RICH);
    let saved = file::open(&path).unwrap();
    assert_eq!(saved.book.sheets[0].get(1, 1), "11");
    assert!(saved.lossy.is_empty());
    // the next save does not touch the original
    put(&mut a, 1, 1, "12");
    ctrl(&mut a, 's');
    assert_eq!(std::fs::read(&original).unwrap(), RICH);
}

#[test]
fn a_file_that_was_handed_over_is_not_written_over() {
    let d = dirs("lossy-kept");
    let path = d.areas.join("chosen.xlsx");
    std::fs::create_dir_all(&d.areas).unwrap();
    std::fs::write(&path, RICH).unwrap();
    let mut a = app(&d, Lang::En, ThemeKind::Dark, (1280.0, 800.0));
    a.set_picker(true);
    a.run(ultar_sheet::cmd::Cmd::Open).unwrap();
    let mut open = std::fs::OpenOptions::new();
    let chosen = open.read(true).write(true).open(&path).unwrap();
    a.picked_open(chosen, "chosen.xlsx").unwrap();
    picked(&mut a);
    assert_eq!(a.question(), Some(&Ask::Lossy));
    close_notice(&mut a);
    outs(&mut a);
    put(&mut a, 1, 1, "11");
    ctrl(&mut a, 's');
    assert!(outs(&mut a).contains(&Out::PickSave("chosen.xlsx".into())));
    assert_eq!(std::fs::read(&path).unwrap(), RICH, "the chosen file stays");
    assert!(a.core.book.dirty());
}

#[test]
fn a_workbook_with_macros_is_saved_under_another_kind() {
    let d = dirs("lossy-macros");
    let (mut a, path) = opened(&d, "lager.xlsm");
    a.set_picker(true);
    close_notice(&mut a);
    outs(&mut a);
    put(&mut a, 1, 1, "11");
    ctrl(&mut a, 's');
    assert!(outs(&mut a).contains(&Out::PickSave("lager.xlsx".into())));
    assert_eq!(std::fs::read(&path).unwrap(), RICH);
}

#[test]
fn an_original_that_cannot_be_kept_stops_the_save() {
    let d = dirs("lossy-stop");
    let (mut a, path) = opened(&d, "lager.xlsx");
    close_notice(&mut a);
    // gone meanwhile and unreadable as a file: there is nothing to keep a copy of
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    put(&mut a, 1, 1, "11");
    let _ = a.run(ultar_sheet::cmd::Cmd::Save);
    assert!(a.core.book.dirty(), "not saved, and not said to be");
}
