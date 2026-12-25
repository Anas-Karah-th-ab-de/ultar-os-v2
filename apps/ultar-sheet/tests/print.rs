//! Printing from the spreadsheet (OFFEN-PLAN 11.20), against a stand-in for the print service:
//! the shown sheet with what is being typed, the grid keeps its keys, a phone prints from its
//! tools.

mod common;

use common::*;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::print::{AddOutcome, Format, PrintJob, PrintOutcome, Printer};
use ultar_i18n::Lang;
use ultar_office::pdf::PdfDoc;
use ultar_printing::{Feed, PrintPort};
use ultar_sheet::app::{Cmd, SheetApp};
use ultar_ui::event::Key;
use ultar_ui::tokens::{InputMode, ThemeKind};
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

fn until(app: &mut SheetApp, what: &str, done: impl Fn(&SheetApp) -> bool) {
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

fn shows(app: &mut SheetApp, key: &str) -> bool {
    let name = Some(Label::key(key));
    app.ui.a11y_tree().into_iter().any(|n| n.name == name)
}

/// The button `key` of the dialog.
fn dialog_button(app: &mut SheetApp, key: &str) -> NodeId {
    let name = Some(Label::key(key));
    let tree = app.ui.a11y_tree();
    let found = tree
        .iter()
        .find(|n| n.role == Role::Button && n.name == name);
    found.unwrap_or_else(|| panic!("no button {key}")).id
}

#[test]
fn the_shown_sheet_goes_to_the_printer_with_what_is_being_typed() {
    let d = dirs("print");
    let mut app = app(&d, Lang::En, ThemeKind::Light, (1200.0, 800.0));
    assert!(
        app.node_of(Cmd::Print).is_none(),
        "no print service, no Print"
    );
    let s = Arc::new(Service::default());
    app.set_printer(Some(s.clone())).unwrap();
    put(&mut app, 0, 0, "Apples");
    app.core.sel.select(0, 1);
    type_text(&mut app, "=6*7");
    ctrl(&mut app, 'p');
    until(&mut app, "the printers", |a| !a.printing().1);
    assert!(app.printing().0 && !app.grid_focused());
    plain(&mut app, Key::Char('9'));
    let print = dialog_button(&mut app, "print.print");
    click(&mut app, print);
    until(&mut app, "the job", |a| !a.printing().1);
    assert!(!app.printing().0 && app.grid_focused() && app.printed());
    let (job, data) = s.jobs.lock().unwrap().remove(0);
    assert_eq!(job.pages, 1);
    let text = PdfDoc::open(data).unwrap().page_text(0);
    assert!(text.contains("Apples") && text.contains("42"), "{text}");
    assert_eq!(app.core.book.sheet().get(0, 1), "=6*7");
}

#[test]
fn ctrl_p_opens_the_dialog_and_a_phone_finds_print_among_the_tools() {
    let d = dirs("print-phone");
    let mut wide = app(&d, Lang::De, ThemeKind::Dark, (1200.0, 800.0));
    wide.set_printer(Some(Arc::new(Service::default())))
        .unwrap();
    ctrl(&mut wide, 'p');
    assert!(wide.printing().0);
    let size = (390.0, 780.0);
    let book = sample(true);
    let mut phone = app_with(&d, book, Lang::Ar, ThemeKind::Light, InputMode::Touch, size);
    phone
        .set_printer(Some(Arc::new(Service::default())))
        .unwrap();
    button(&mut phone, Cmd::Tools);
    button(&mut phone, Cmd::Print);
    until(&mut phone, "the printers", |a| !a.printing().1);
    assert!(phone.printing().0);
    assert!(!shows(&mut phone, "sheet.close"), "the tools are closed");
    let cancel = dialog_button(&mut phone, "print.cancel");
    click(&mut phone, cancel);
    assert!(!phone.printing().0);
}
