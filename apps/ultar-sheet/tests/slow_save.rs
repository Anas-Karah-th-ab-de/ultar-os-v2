//! Saving through a launcher that takes its time (OFFEN-PLAN 9.15): the window goes on, what is
//! entered meanwhile stays unsaved, closing waits for the save, and giving the changes up for
//! another workbook does so only when that workbook comes. The same for a workbook that is large.

mod common;
#[path = "../../../platform/ultar-pick/tests/slow/mod.rs"]
mod slow;

use common::*;
use slow::{World, SLOW};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_office::sheet::Workbook;
use ultar_office::sheet_refs::MAX_ROWS;
use ultar_sheet::app::{Out, SheetApp};
use ultar_sheet::ask::Ask;
use ultar_sheet::cmd::Cmd;
use ultar_sheet::file::{self, Format};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;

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

/// Waits until the file is written: under load that takes longer.
fn written(there: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !there() {
        assert!(Instant::now() < end, "nothing was saved");
        std::thread::sleep(SLOW);
    }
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

/// The text of `key` about the workbook in the window's language.
fn line(a: &SheetApp, key: &str) -> String {
    let label = Label::key_with(key, &[("name", "doc.xlsx")]);
    label.resolve(a.ui.translator()).into_owned()
}

/// Whether the screen reader finds `wanted` in the window.
fn shows(a: &mut SheetApp, wanted: &str) -> bool {
    let nodes = a.ui.a11y_tree().into_iter().filter_map(|n| n.name);
    let mut texts = nodes.map(|l| l.resolve(a.ui.translator()).into_owned());
    texts.any(|t| t.contains(wanted))
}

/// The turns of the window until its status line says `wanted`.
fn says(a: &mut SheetApp, wanted: &str) {
    let end = Instant::now() + Duration::from_secs(20);
    while !shows(a, wanted) {
        assert!(Instant::now() < end, "never said {wanted}");
        std::thread::sleep(Duration::from_millis(5));
        a.poll_save().unwrap();
    }
}

/// A save that takes its time is told of in the status line; when the window waits for it, the
/// line says so, and what became of it takes its place.
#[test]
fn a_save_that_takes_its_time_is_told_of() {
    let (w, mut a) = opened("sheet-tell");
    let (saving, closing) = (line(&a, "sheet.saving"), line(&a, "sheet.saving.close"));
    w.hold.store(true, Ordering::Relaxed);
    ctrl(&mut a, 's');
    says(&mut a, &saving);
    shot(&mut a, "sheet-saving");
    a.close_requested().unwrap();
    says(&mut a, &closing);
    w.hold.store(false, Ordering::Relaxed);
    ended(&mut a);
    let saved = line(&a, "sheet.saved");
    assert!(shows(&mut a, &saved) && !shows(&mut a, &closing));
    assert!(outs(&mut a).contains(&Out::Close));
}

/// The save ends between the press and the release: the button does what it says.
#[test]
fn a_button_that_is_held_outlives_the_end_of_the_save() {
    let (w, mut a) = opened("sheet-held");
    ctrl(&mut a, 's');
    let undo = a.node_of(Cmd::Undo).unwrap();
    a.ui.layout();
    let pos = a.ui.rect(undo).unwrap().center();
    a.ui.handle(ev_down(pos));
    written(|| {
        let bytes = std::fs::read(w.file()).unwrap();
        let read = file::read_bytes(std::path::Path::new("doc.xlsx"), &bytes);
        read.is_ok_and(|r| r.book.sheets[0].get(0, 0) == "1")
    });
    a.poll_save().unwrap();
    assert!(a.saving(), "it ended, and that waits");
    let actions = a.ui.handle(ev_up(pos)).actions;
    a.actions(actions).unwrap();
    assert_eq!(a.core.book.wb.sheets[0].get(0, 0), "");
    ended(&mut a);
    assert!(a.core.book.dirty(), "the file has what was there before");
}

/// A list of many cells at a place here: saving it takes its time, and the window goes on.
#[test]
fn a_large_workbook_is_saved_beside_the_window() {
    let d = dirs("sheet-large");
    let path = d.areas.join("documents/large.xlsx");
    let mut wb = Workbook::new();
    (0..60_000).for_each(|n| wb.sheets[0].set(n / 6, n % 6, "text"));
    file::save(&path, &wb, Format::Xlsx, 0).unwrap();
    let a1 = || {
        file::open(&path).unwrap().book.sheets[0]
            .get(0, 0)
            .to_owned()
    };
    let mut a = app(&d, Lang::En, ThemeKind::Dark, WIDE);
    a.loaded(path.clone(), file::open(&path)).unwrap();
    put(&mut a, 0, 0, "1");
    let started = Instant::now();
    ctrl(&mut a, 's');
    let held = started.elapsed();
    assert!(a.saving() && a.core.book.dirty());
    put(&mut a, 0, 0, "2");
    ended(&mut a);
    let took = started.elapsed();
    assert!(held * 5 < took, "{held:?} of {took:?}");
    assert!(a1() == "1" && a.core.book.dirty());
    // closing waits for a save
    ctrl(&mut a, 's');
    a.close_requested().unwrap();
    assert!(a.question().is_none() && !outs(&mut a).contains(&Out::Close));
    ended(&mut a);
    assert!(outs(&mut a).contains(&Out::Close) && a1() == "2");
    // what does not fit into the file is said, and the file is as it was
    a.core.book.set(MAX_ROWS, 0, "one row too many");
    ctrl(&mut a, 's');
    ended(&mut a);
    let why = a.ui.translator().t("sheet.reason.too_big").into_owned();
    assert!(shows(&mut a, &why));
    assert!(a1() == "2" && a.core.book.dirty() && a.question().is_none());
}
