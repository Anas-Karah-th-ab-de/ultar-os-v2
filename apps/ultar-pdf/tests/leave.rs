//! Leaving a changed PDF (OFFEN-PLAN 9.15, 11.3): no change is lost silently – not by opening
//! another document, not by closing while a change or a save is under way, and not because two
//! changes happen to be of the same length.

mod common;
#[path = "../../../platform/ultar-pick/tests/slow/mod.rs"]
mod slow;

use common::*;
use slow::{World, SLOW};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_i18n::Lang;
use ultar_pdf::app::{App, Out};
use ultar_ui::event::{Event, Key, PointerButton};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Role};
use ultar_ui::widgets::Label;
use ultar_ui::Point;

const LIMIT: Duration = Duration::from_secs(60);

fn opened(tag: &str) -> App {
    let a = areas(tag, &["plain3.pdf"]);
    let uri = "files://documents/plain3.pdf";
    let mut app = reader(Some(uri), &a, Lang::En, ThemeKind::Light, WIDE);
    app.set_picker(true);
    open_and_show(&mut app);
    click(&mut app, "pdf.edit");
    app.take_out();
    app
}

fn button(app: &mut App, key: &str) -> NodeId {
    app.ui
        .a11y_tree()
        .into_iter()
        .find(|n| n.role == Role::Button && n.name.as_ref() == Some(&Label::key(key)))
        .map(|n| n.id)
        .unwrap_or_else(|| panic!("no button {key}"))
}

fn down(app: &mut App, pos: Point) {
    send(app, Event::PointerMove { pos });
    send(
        app,
        Event::PointerDown {
            pos,
            button: PointerButton::Primary,
        },
    );
}

fn up(app: &mut App, pos: Point) {
    send(
        app,
        Event::PointerUp {
            pos,
            button: PointerButton::Primary,
        },
    );
}

fn click_at(app: &mut App, pos: Point) {
    down(app, pos);
    up(app, pos);
}

fn click(app: &mut App, key: &str) {
    let id = button(app, key);
    app.ui.layout();
    let r = app.ui.rect(id).expect("on screen");
    click_at(app, Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0));
}

fn note(app: &mut App, text: &str) {
    click(app, "pdf.edit.note");
    let area = app.page_area().expect("page area");
    click_at(app, Point::new(area.x + area.w / 2.0, area.y + 80.0));
    type_text(app, text);
    press(app, Key::Enter);
}

fn written(app: &mut App) {
    assert!(pump_until(app, LIMIT, |a| !a.editing_busy()));
}

#[test]
fn another_note_of_the_same_length_is_unsaved_too() {
    let mut app = opened("leave-length");
    note(&mut app, "abc");
    written(&mut app);
    ctrl(&mut app, 's');
    assert!(!app.unsaved());
    ctrl(&mut app, 'z');
    assert!(app.unsaved(), "the file still holds the note");
    note(&mut app, "xyz");
    written(&mut app);
    assert!(app.unsaved(), "another note, not the saved one");
    ctrl(&mut app, 'z');
    ctrl(&mut app, 's');
    assert!(!app.unsaved());
}

#[test]
fn opening_another_document_asks_about_the_changes() {
    let mut app = opened("leave-open");
    note(&mut app, "abc");
    written(&mut app);
    ctrl(&mut app, 'o');
    assert!(!app.take_out().contains(&Out::PickOpen));
    // "don't save": the picker – and without a choice there the changes are still here
    click(&mut app, "pdf.edit.drop");
    assert!(app.take_out().contains(&Out::PickOpen));
    assert!(app.unsaved());
    app.open_entry("documents/plain3.pdf").expect("open");
    assert!(app.unsaved(), "asked first");
    click(&mut app, "pdf.edit.save");
    assert!(!app.unsaved());
}

#[test]
fn closing_while_a_change_is_written_asks_about_it() {
    let mut app = opened("leave-busy");
    note(&mut app, "abc");
    assert!(app.editing_busy());
    app.close_requested().expect("close");
    assert!(!app.take_out().contains(&Out::Close));
    written(&mut app);
    assert!(app.unsaved() && !app.take_out().contains(&Out::Close));
    click(&mut app, "pdf.edit.save");
    assert!(app.take_out().contains(&Out::Close));
}

#[test]
fn a_slow_launcher_does_not_hold_the_window_and_closing_waits_for_it() {
    let w = World::new("leave-slow");
    let mut app = opened("leave-slow");
    note(&mut app, "abc");
    written(&mut app);
    let started = Instant::now();
    app.picked_save(w.kept(), "neu.pdf").expect("save");
    assert!(
        started.elapsed() < SLOW,
        "the window waited for the launcher"
    );
    app.close_requested().expect("close");
    assert!(!app.take_out().contains(&Out::Close));
    assert!(pump_until(&mut app, LIMIT, |a| !a.unsaved()));
    assert!(app.take_out().contains(&Out::Close));
    assert!(std::fs::read(w.file()).expect("file").starts_with(b"%PDF"));
}

/// A save that takes its time is told of in the edit bar; when the window waits for it, the bar
/// says so.
#[test]
fn a_save_that_takes_its_time_is_told_of() {
    let w = World::new("leave-tell");
    let mut app = opened("leave-tell");
    note(&mut app, "abc");
    written(&mut app);
    w.hold.store(true, Ordering::Relaxed);
    app.picked_save(w.kept(), "neu.pdf").expect("save");
    let shows = |app: &mut App, key: &str| {
        let wanted = Some(Label::key(key));
        app.ui.a11y_tree().into_iter().any(|n| n.name == wanted)
    };
    let saving = |a: &App| a.edit_status() == Some("pdf.edit.saving");
    assert!(pump_until(&mut app, LIMIT, saving));
    app.poll().expect("poll");
    assert!(shows(&mut app, "pdf.edit.saving"));
    app.close_requested().expect("close");
    assert!(shows(&mut app, "pdf.edit.saving.close"));
    assert!(!app.take_out().contains(&Out::Close));
    w.hold.store(false, Ordering::Relaxed);
    assert!(pump_until(&mut app, LIMIT, |a| !a.unsaved()));
    assert!(shows(&mut app, "pdf.edit.saved") && !shows(&mut app, "pdf.edit.saving.close"));
    assert!(app.take_out().contains(&Out::Close));
}
