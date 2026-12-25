//! Printing from the word processor (OFFEN-PLAN 11.20), against a stand-in for the print
//! service: the document as it is in the window, one page of it, from the menu of a phone,
//! and nothing where there is no print service.

mod common;

use common::*;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::print::{AddOutcome, Format, PrintJob, PrintOutcome, Printer};
use ultar_doc::commands::Cmd;
use ultar_doc::state::Doc;
use ultar_doc::App;
use ultar_i18n::Lang;
use ultar_office::pdf::PdfDoc;
use ultar_printing::{Feed, PrintPort};
use ultar_ui::event::Key;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::{NodeId, Role};
use ultar_ui::widgets::Label;

/// A print service with one printer that takes every job.
#[derive(Default)]
struct Service {
    jobs: Mutex<Vec<(PrintJob, Vec<u8>)>>,
}

impl PrintPort for Service {
    fn printers(&self) -> Vec<Printer> {
        vec![Printer {
            id: 1,
            name: "Office".into(),
            formats: vec![Format::Pdf],
            page_ranges: true,
            secure: true,
            ..Printer::default()
        }]
    }

    fn add(&self, _address: &str) -> AddOutcome {
        AddOutcome::Declined
    }

    fn remove(&self, _id: u32) -> Vec<Printer> {
        Vec::new()
    }

    fn print(&self, job: &PrintJob, feed: Feed) -> PrintOutcome {
        let mut data = Vec::new();
        if feed(&mut data).is_err() {
            return PrintOutcome::BadJob;
        }
        self.jobs.lock().unwrap().push((job.clone(), data));
        PrintOutcome::Sent { job: 1 }
    }
}

fn until(app: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    let start = Instant::now();
    loop {
        app.poll_print().unwrap();
        if done(app) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn shows(app: &mut App, key: &str) -> bool {
    let name = Some(Label::key(key));
    app.ui.a11y_tree().into_iter().any(|n| n.name == name)
}

/// The button `key` of the dialog.
fn button(app: &mut App, key: &str) -> NodeId {
    let name = Some(Label::key(key));
    let tree = app.ui.a11y_tree();
    let found = tree
        .iter()
        .find(|n| n.role == Role::Button && n.name == name);
    found.unwrap_or_else(|| panic!("no button {key}")).id
}

#[test]
fn the_document_as_it_stands_goes_to_the_printer() {
    let a = areas("print");
    let mut app = app_text(&a, "Dear neighbour");
    assert!(
        app.command_node(Cmd::Print).is_none(),
        "no print service, no Print"
    );
    chord(&mut app, 'p');
    assert!(!app.printing().0);
    let s = Arc::new(Service::default());
    app.set_printer(Some(s.clone())).unwrap();
    type_text(&mut app, "My ");
    press_cmd(&mut app, Cmd::Print);
    until(&mut app, "the printers", |a| !a.printing().1);
    // keys belong to the dialog, not to the text below it
    assert!(app.printing().0 && !app.text_focused());
    press(&mut app, Key::Char('q'));
    assert_eq!(text(&app, 0), "My Dear neighbour");
    let print = button(&mut app, "print.print");
    click(&mut app, print);
    until(&mut app, "the job", |a| !a.printing().1);
    assert!(!app.printing().0 && app.text_focused(), "back in the text");
    let (job, data) = s.jobs.lock().unwrap().remove(0);
    assert_eq!((job.pages, job.ranges.len()), (1, 0));
    let doc = PdfDoc::open(data).unwrap();
    assert!(doc.page_text(0).contains("My Dear neighbour"));
}

#[test]
fn this_page_is_the_one_the_caret_is_on() {
    let a = areas("print-page");
    let long: String = (0..150).map(|n| format!("line {n}\n")).collect();
    let mut app = app_text(&a, &long);
    let s = Arc::new(Service::default());
    app.set_printer(Some(s.clone())).unwrap();
    app.doc.cursor.block = 80;
    app.show_caret().unwrap();
    chord(&mut app, 'p');
    until(&mut app, "the printers", |a| !a.printing().1);
    let name = Some(Label::key("print.pages"));
    let tree = app.ui.a11y_tree();
    let list = tree
        .iter()
        .find(|n| n.role == Role::Select && n.name == name);
    let list = list.expect("the pages").id;
    click(&mut app, list);
    press(&mut app, Key::ArrowDown);
    press(&mut app, Key::Enter);
    let print = button(&mut app, "print.print");
    click(&mut app, print);
    until(&mut app, "the job", |a| !a.printing().1);
    let (job, data) = s.jobs.lock().unwrap().remove(0);
    let doc = PdfDoc::open(data).unwrap();
    assert_eq!(job.pages, 1);
    let (first, last) = job.ranges[0];
    assert_eq!(first, last);
    let page = doc.page_text(first as usize - 1);
    assert!(page.contains("line 80"), "page {first}: {page}");
}

/// The other commands may be taller than the window: then they scroll, and "Close" stays inside.
#[test]
fn the_other_commands_can_be_closed_in_every_window() {
    let a = areas("print-more");
    for size in [(390.0, 780.0), (360.0, 640.0), (640.0, 360.0)] {
        for lang in [Lang::Ar, Lang::De, Lang::En] {
            let mut app = app_with(&a, Doc::new(), lang, ThemeKind::Light, size);
            press_cmd(&mut app, Cmd::More);
            let close = button(&mut app, "doc.close");
            app.ui.layout();
            let r = app.ui.rect(close).unwrap();
            let inside = r.y > 0.0 && r.y + r.h < size.1 - 24.0;
            assert!(inside, "{size:?} {lang:?}: {r:?}");
        }
    }
}

#[test]
fn a_phone_prints_from_the_menu_of_the_other_commands() {
    let a = areas("print-phone");
    let size = (390.0, 780.0);
    let mut app = app_with(&a, Doc::new(), Lang::De, ThemeKind::Light, size);
    let s = Arc::new(Service::default());
    app.set_printer(Some(s.clone())).unwrap();
    press_cmd(&mut app, Cmd::More);
    let print = button(&mut app, "print.open");
    app.ui.focus(print).unwrap();
    press(&mut app, Key::Enter);
    until(&mut app, "the printers", |a| !a.printing().1);
    assert!(app.printing().0 && app.ask.is_none());
    let cancel = button(&mut app, "print.cancel");
    click(&mut app, cancel);
    assert!(!app.printing().0 && !shows(&mut app, "print.title"));
    assert!(s.jobs.lock().unwrap().is_empty());
}
