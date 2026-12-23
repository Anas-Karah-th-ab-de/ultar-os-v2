//! A workbook another program wrote while it was open here (OFFEN-PLAN 11.1): saving asks
//! "overwrite, save a copy, or cancel" instead of overwriting silently; each answer does what
//! it says; without a change from outside nothing is asked. Through the window's own path.

mod common;

use common::*;
use std::path::{Path, PathBuf};
use ultar_i18n::Lang;
use ultar_office::sheet::Workbook;
use ultar_sheet::app::{Out, SheetApp, State};
use ultar_sheet::ask::{Ask, Then};
use ultar_sheet::cmd::Cmd;
use ultar_sheet::file::{self, Format};
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;

/// A workbook with `value` in A1.
fn book(value: &str) -> Workbook {
    let mut wb = Workbook::new();
    wb.sheets[0].set(0, 0, value);
    wb
}

/// Another program writes a workbook with `value` in A1 into `path` (in place, the same file).
fn write_from_outside(path: &Path, value: &str) {
    let (bytes, _) = file::write_bytes(&book(value), Format::Xlsx, 0).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn a1(path: &Path) -> String {
    file::open(path).unwrap().book.sheets[0]
        .get(0, 0)
        .to_owned()
}

/// A window on `documents/a.xlsx` (A1 = 1) read the way the window reads it, with A1 = 2
/// typed.
fn changed_here(tag: &str) -> (Dirs, PathBuf, SheetApp) {
    let d = dirs(tag);
    let path = d.areas.join("documents/a.xlsx");
    file::save(&path, &book("1"), Format::Xlsx, 0).unwrap();
    let mut a = app(&d, Lang::Ar, ThemeKind::Dark, WIDE);
    a.open_uri("files://documents/a.xlsx").unwrap();
    let load = outs(&mut a)
        .into_iter()
        .find_map(|o| if let Out::Load(p) = o { Some(p) } else { None })
        .unwrap();
    a.loaded(load.clone(), file::open(&load)).unwrap();
    assert_eq!(a.state(), &State::Ready);
    put(&mut a, 0, 0, "2");
    (d, path, a)
}

#[test]
fn without_a_change_from_outside_saving_asks_nothing() {
    let (_d, path, mut a) = changed_here("none");
    let _ = std::fs::read(&path).unwrap();
    ctrl(&mut a, 's');
    assert!(a.question().is_none());
    assert_eq!(a1(&path), "2");
    put(&mut a, 0, 0, "3");
    ctrl(&mut a, 's');
    assert!(a.question().is_none(), "the app's own save is remembered");
    assert!(!a.core.book.dirty());
    assert_eq!(a1(&path), "3");
}

#[test]
fn overwrite_writes_over_the_changed_file() {
    let (_d, path, mut a) = changed_here("over");
    write_from_outside(&path, "von außen");
    ctrl(&mut a, 's');
    assert_eq!(a.question(), Some(&Ask::Outside(Then::Nothing)));
    assert_eq!(a1(&path), "von außen", "nothing written yet");
    let [_, _, overwrite, _] = a.dialog_nodes();
    click(&mut a, overwrite.unwrap());
    assert!(a.question().is_none());
    assert!(!a.core.book.dirty());
    assert_eq!(a1(&path), "2");
    put(&mut a, 0, 0, "4");
    ctrl(&mut a, 's');
    assert!(a.question().is_none());
    assert_eq!(a1(&path), "4");
}

#[test]
fn a_copy_keeps_the_changed_file_and_the_app_goes_on_in_the_copy() {
    let (d, path, mut a) = changed_here("copy");
    write_from_outside(&path, "von außen");
    ctrl(&mut a, 's');
    let [copy_button, _, _, _] = a.dialog_nodes();
    click(&mut a, copy_button.unwrap());
    assert!(a.question().is_none());
    let copy = d.areas.join("documents/a (2).xlsx");
    assert_eq!(a1(&copy), "2");
    assert_eq!(a1(&path), "von außen");
    assert_eq!(a.core.book.name().as_deref(), Some("a (2).xlsx"));
    assert!(!a.core.book.dirty());
    let said = Label::key_with("sheet.outside.copied", &[("name", "a (2).xlsx")]);
    assert_eq!(a.core.message, Some(said));
    put(&mut a, 0, 0, "5");
    ctrl(&mut a, 's');
    assert!(a.question().is_none());
    assert_eq!(a1(&copy), "5");
    assert_eq!(a1(&path), "von außen");
}

/// Escape the way the window delivers it: to the widgets first, to the app if unused.
fn escape(a: &mut SheetApp) {
    let ev = Event::Key {
        key: Key::Escape,
        modifiers: Modifiers::NONE,
    };
    let r = a.ui.handle(ev);
    let mut actions = r.actions;
    actions.extend(a.ui.take_actions());
    a.actions(actions).unwrap();
    if !r.consumed {
        a.key(ev).unwrap();
    }
}

#[test]
fn cancel_and_escape_save_nothing_and_keep_the_changes() {
    let (d, path, mut a) = changed_here("cancel");
    write_from_outside(&path, "von außen");
    ctrl(&mut a, 's');
    let [_, cancel, _, _] = a.dialog_nodes();
    click(&mut a, cancel.unwrap());
    assert!(a.question().is_none());
    assert!(a.core.book.dirty());
    assert_eq!(a1(&path), "von außen");
    assert!(!d.areas.join("documents/a (2).xlsx").exists());
    ctrl(&mut a, 's');
    assert!(matches!(a.question(), Some(Ask::Outside(_))), "asked again");
    // Escape is "cancel" too
    escape(&mut a);
    assert!(a.question().is_none());
    assert!(a.core.book.dirty());
    assert_eq!(a1(&path), "von außen");
    assert!(!d.areas.join("documents/a (2).xlsx").exists());
}

#[test]
fn closing_after_a_change_from_outside_asks_twice_and_then_closes() {
    let (_d, path, mut a) = changed_here("close");
    write_from_outside(&path, "von außen");
    a.close_requested().unwrap();
    let [ok, _, _, _] = a.dialog_nodes();
    click(&mut a, ok.unwrap());
    assert_eq!(a.question(), Some(&Ask::Outside(Then::Close)));
    assert!(!outs(&mut a).contains(&Out::Close));
    let [_, _, overwrite, _] = a.dialog_nodes();
    click(&mut a, overwrite.unwrap());
    assert!(outs(&mut a).contains(&Out::Close));
    assert_eq!(a1(&path), "2");
}

#[test]
fn a_workbook_from_the_picker_is_checked_and_its_copy_goes_through_the_picker() {
    let d = dirs("picked");
    let outside = d.areas.join("../chosen");
    std::fs::create_dir_all(&outside).unwrap();
    let path = outside.join("budget.xlsx");
    file::save(&path, &book("1"), Format::Xlsx, 0).unwrap();
    let mut a = app(&d, Lang::En, ThemeKind::Dark, WIDE);
    a.set_picker(true);
    a.run(Cmd::Open).unwrap();
    assert!(outs(&mut a).contains(&Out::PickOpen));
    let file = |p: &Path, new: bool| {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(new)
            .open(p)
            .unwrap()
    };
    a.picked_open(file(&path, false), "budget.xlsx").unwrap();
    picked(&mut a);
    put(&mut a, 0, 0, "2");
    ctrl(&mut a, 's');
    assert!(a.question().is_none(), "nothing changed outside");
    assert_eq!(a1(&path), "2");
    put(&mut a, 0, 0, "3");
    write_from_outside(&path, "theirs");
    ctrl(&mut a, 's');
    assert!(matches!(a.question(), Some(Ask::Outside(_))));
    let [copy_button, _, _, _] = a.dialog_nodes();
    click(&mut a, copy_button.unwrap());
    assert!(outs(&mut a).contains(&Out::PickSave("budget (2).xlsx".into())));
    let second = outside.join("budget (2).xlsx");
    a.picked_save(file(&second, true), "budget (2).xlsx")
        .unwrap();
    assert_eq!(a1(&second), "3");
    assert_eq!(a1(&path), "theirs");
    assert!(!a.core.book.dirty());
}

/// A click on an answer of the question lying over the grid, as the window delivers it
/// (`SheetApp::turn`): it answers and selects no cell below.
#[test]
fn a_click_on_an_answer_selects_no_cell_below_it() {
    let (_d, path, mut a) = changed_here("click-through");
    write_from_outside(&path, "von außen");
    ctrl(&mut a, 's');
    let before = a.core.sel.rect();
    let [_, _, overwrite, _] = a.dialog_nodes();
    a.ui.layout();
    let r = a.ui.rect(overwrite.unwrap()).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let grid = a.ui.rect(a.grid_node().unwrap()).unwrap();
    assert!(grid.contains(pos), "the answer lies over the grid");
    let button = PointerButton::Primary;
    let events = vec![
        Event::PointerMove { pos },
        Event::PointerDown { pos, button },
        Event::PointerUp { pos, button },
    ];
    let mut actions = Vec::new();
    for event in &events {
        actions.extend(a.ui.handle(*event).actions);
    }
    actions.extend(a.ui.take_actions());
    a.turn(actions, events).unwrap();
    assert!(a.question().is_none());
    assert_eq!(a1(&path), "2");
    assert_eq!(
        a.core.sel.rect(),
        before,
        "the click answered and selected nothing"
    );
}

#[test]
fn a_write_protected_file_is_not_overwritten_and_the_reason_is_said() {
    use std::os::unix::fs::PermissionsExt;
    let (_d, path, mut a) = changed_here("protected");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o440)).unwrap();
    ctrl(&mut a, 's');
    let tr = a.ui.translator();
    let said = a.core.message.as_ref().map(|m| m.resolve(tr).into_owned());
    let why = tr.t("sheet.reason.denied").into_owned();
    assert!(said.is_some_and(|s| s.contains(&why)));
    assert!(a.core.book.dirty(), "nothing is lost");
    assert_eq!(a1(&path), "1");
}
