//! A workbook with parts this app cannot keep (charts, comments, merged cells …): that is said
//! when it opens, and no save ever replaces the only original.

mod common;

use common::*;
use std::path::{Path, PathBuf};
use ultar_i18n::Lang;
use ultar_sheet::app::{Out, SheetApp};
use ultar_sheet::ask::Ask;
use ultar_sheet::cmd::Cmd;
use ultar_sheet::file;
use ultar_ui::snapshot::render;
use ultar_ui::tokens::ThemeKind;

const RICH: &[u8] = include_bytes!("../../ultar-office/tests/fixtures/xlsxwriter-rich.xlsx");

fn opened(d: &Dirs, name: &str) -> (SheetApp, PathBuf) {
    opened_in(d, name, Lang::De, (1280.0, 800.0))
}

fn opened_in(d: &Dirs, name: &str, lang: Lang, size: (f32, f32)) -> (SheetApp, PathBuf) {
    let path = d.areas.join("documents").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, RICH).unwrap();
    let mut a = app(d, lang, ThemeKind::Dark, size);
    a.loaded(path.clone(), file::open(&path)).unwrap();
    (a, path)
}

/// What the window says, in its order.
fn said(a: &mut SheetApp) -> Vec<String> {
    a.ui.layout();
    let nodes = a.ui.a11y_tree().into_iter().filter_map(|n| n.name);
    let names: Vec<_> = nodes.collect();
    let tr = a.ui.translator();
    let plain = |n: &ultar_ui::widgets::Label| {
        let text = n.resolve(tr).into_owned();
        text.replace(['\u{2068}', '\u{2069}'], "")
    };
    names.iter().map(plain).collect()
}

/// "OK", the notice's only button.
fn close_notice(a: &mut SheetApp) {
    let [ok, cancel, _, _] = a.dialog_nodes();
    assert!(cancel.is_none());
    click(a, ok.unwrap());
}

/// The view names every part, the content before the look, and says what stays.
#[test]
fn what_gets_lost_has_a_view_of_its_own() {
    let d = dirs("lossy-view");
    let (mut a, _) = opened(&d, "lager.xlsx");
    let told = said(&mut a);
    let at = |text: &str| {
        let found = told.iter().position(|t| t == text);
        found.unwrap_or_else(|| panic!("{text} is not in {told:?}"))
    };
    let content = at("Inhalte");
    let look = at("Aussehen und Ordnung");
    let stays = at("Das bleibt");
    for part in &a.core.book.lossy {
        let key = format!("sheet.lossy.{part}");
        let name = a.ui.translator().t(&key).into_owned();
        let place = at(&name);
        assert!(content < place && place < stays && place != look, "{name}");
    }
    assert!(content < at("Diagramme") && at("Diagramme") < look);
    assert!(look < at("verbundene Zellen"));
    let copy = "Das Original: Vor dem ersten Speichern bleibt es als „lager.original.xlsx“ ";
    assert!(stays < at(&format!("{copy}daneben liegen.")));
}

/// Once closed it comes back from the bar for as long as a save would lose something.
#[test]
fn it_can_be_looked_at_again_until_the_workbook_is_saved() {
    let d = dirs("lossy-again");
    let (mut a, _) = opened(&d, "lager.xlsx");
    close_notice(&mut a);
    button(&mut a, Cmd::Losses);
    assert_eq!(a.question(), Some(&Ask::Lossy));
    escape(&mut a);
    assert_eq!(a.question(), None);
    put(&mut a, 1, 1, "11");
    ctrl(&mut a, 's');
    let told = said(&mut a);
    assert!(!told.contains(&"Was verloren geht".to_owned()), "{told:?}");
}

#[test]
fn it_fits_every_window_and_language() {
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        // (the last one is a phone lying down: the middle scrolls)
        for size in [(1280.0, 800.0), (360.0, 640.0), (640.0, 360.0)] {
            let d = dirs("lossy-fits");
            let (mut a, _) = opened_in(&d, "lager.xlsx", lang, size);
            let [ok, ..] = a.dialog_nodes();
            a.ui.layout();
            let r = a.ui.rect(ok.unwrap()).unwrap();
            let inside = r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= size.0 && r.y + r.h <= size.1;
            assert!(inside, "{lang:?} {size:?}: {r:?}");
            let shot_name = format!("losses-{}-{}x{}", lang.code(), size.0, size.1);
            shot(&mut a, &shot_name);
            let (_, seen) = ultar_ui::audit::record(|| render(&mut a.ui).unwrap());
            let cut: Vec<_> = seen.texts.iter().filter(|t| t.truncated).collect();
            assert!(cut.is_empty(), "{lang:?} {size:?}: {cut:?}");
            close_notice(&mut a);
        }
    }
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
    a.run(Cmd::Open).unwrap();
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
    let _ = a.run(Cmd::Save);
    assert!(a.core.book.dirty(), "not saved, and not said to be");
}
