//! Saving through a launcher that takes its time (OFFEN-PLAN 9.15): the window goes on, what is
//! entered meanwhile stays unsaved, closing waits for the save, and giving the changes up for
//! another workbook does so only when that workbook comes.

mod common;
#[path = "../../../platform/ultar-pick/tests/slow/mod.rs"]
mod slow;

use common::*;
use slow::{World, SLOW};
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_office::sheet::Workbook;
use ultar_sheet::app::{Out, SheetApp};
use ultar_sheet::ask::Ask;
use ultar_sheet::cmd::Cmd;
use ultar_sheet::file::{self, Format};
use ultar_ui::tokens::ThemeKind;

fn opened(tag: &str) -> (World, SheetApp) {
    let w = World::new(tag);
    let (bytes, _) = file::write_bytes(&Workbook::new(), Format::Xlsx, 0).unwrap();
    std::fs::write(w.file(), bytes).unwrap();
    let mut a = app(&dirs(tag), Lang::En, ThemeKind::Dark, (1280.0, 800.0));
    a.set_picker(true);
    a.run(Cmd::Open).unwrap();
    a.picked_open(w.kept(), "doc.xlsx").unwrap();
    picked(&mut a);
    put(&mut a, 0, 0, "1");
    outs(&mut a);
    (w, a)
}

fn a1(w: &World) -> String {
    let bytes = std::fs::read(w.file()).unwrap();
    let read = file::read_bytes(std::path::Path::new("doc.xlsx"), &bytes);
    read.unwrap().book.sheets[0].get(0, 0).to_owned()
}

fn ended(a: &mut SheetApp) {
    let end = Instant::now() + Duration::from_secs(20);
    while a.saving() {
        assert!(Instant::now() < end, "the save did not end");
        std::thread::sleep(Duration::from_millis(5));
        a.poll_save().unwrap();
    }
}

#[test]
fn what_is_entered_while_a_save_runs_stays_unsaved() {
    let (w, mut a) = opened("sheet-type");
    let started = Instant::now();
    ctrl(&mut a, 's');
    assert!(
        started.elapsed() < SLOW,
        "the window waited for the launcher"
    );
    put(&mut a, 0, 0, "2");
    ended(&mut a);
    assert_eq!(a1(&w), "1");
    assert!(a.core.book.dirty());
    ctrl(&mut a, 's');
    put(&mut a, 0, 0, "3");
    ctrl(&mut a, 's');
    ended(&mut a);
    assert_eq!(a1(&w), "3");
    assert!(!a.core.book.dirty() && a.question().is_none());
}

#[test]
fn closing_waits_for_the_save() {
    let (w, mut a) = opened("sheet-close");
    ctrl(&mut a, 's');
    a.close_requested().unwrap();
    assert!(a.question().is_none() && !outs(&mut a).contains(&Out::Close));
    ended(&mut a);
    assert!(outs(&mut a).contains(&Out::Close));
    assert_eq!(a1(&w), "1");
}

#[test]
fn changes_given_up_for_another_workbook_stay_when_none_is_chosen() {
    let (_w, mut a) = opened("sheet-cancel");
    a.run(Cmd::Open).unwrap();
    assert!(matches!(a.question(), Some(Ask::Unsaved(_))));
    let [_, _, discard, _] = a.dialog_nodes();
    click(&mut a, discard.unwrap());
    assert!(outs(&mut a).contains(&Out::PickOpen));
    // the person closed the picker without a choice: no answer comes
    assert!(a.core.book.dirty(), "still unsaved");
    a.close_requested().unwrap();
    assert!(matches!(a.question(), Some(Ask::Unsaved(_))), "asked about");
}
