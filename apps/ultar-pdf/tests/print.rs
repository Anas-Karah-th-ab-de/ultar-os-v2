//! Printing from the reader's window (OFFEN-PLAN 11.20), against a stand-in for the print
//! service: the dialog with Ctrl+P, adding a printer by its address, copies, the job as the
//! file itself for a printer that takes PDF, as PWG raster for one that does not, a "no" in
//! the system dialog, and a locked document that only ever leaves as pictures of its pages.

mod common;

use common::*;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::print::{AddOutcome, Format, Found, PrintJob, PrintOutcome, Printer};
use ultar_i18n::Lang;
use ultar_pdf::app::App;
use ultar_pdf::print::{Feed, PrintPort};
use ultar_ui::event::{Event, Key, PointerButton};
use ultar_ui::geom::Point;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::ui::Role;
use ultar_ui::widgets::Label;

const LIMIT: Duration = Duration::from_secs(60);

/// The print service as the reader sees it.
struct Service {
    yes: Mutex<bool>,
    printers: Mutex<Vec<Printer>>,
    added: Mutex<Vec<String>>,
    jobs: Mutex<Vec<(PrintJob, Vec<u8>)>>,
    found: Mutex<Vec<Found>>,
}

impl PrintPort for Service {
    fn printers(&self) -> Vec<Printer> {
        self.printers.lock().unwrap().clone()
    }

    fn add(&self, address: &str) -> AddOutcome {
        self.added.lock().unwrap().push(address.to_owned());
        if !*self.yes.lock().unwrap() {
            return AddOutcome::Declined;
        }
        let printer = Printer {
            id: 1,
            name: "Office printer".into(),
            address: address.to_owned(),
            formats: vec![Format::Pdf, Format::PwgRaster],
            color: true,
            duplex: false,
            resolutions: vec![300],
        };
        self.printers.lock().unwrap().push(printer.clone());
        AddOutcome::Added(printer)
    }

    fn remove(&self, id: u32) -> Vec<Printer> {
        let mut list = self.printers.lock().unwrap();
        list.retain(|p| p.id != id);
        list.clone()
    }

    fn print(&self, job: &PrintJob, feed: Feed) -> PrintOutcome {
        if !*self.yes.lock().unwrap() {
            return PrintOutcome::Declined;
        }
        let mut data = Vec::new();
        if feed(&mut data).is_err() || data.is_empty() {
            return PrintOutcome::BadJob;
        }
        self.jobs.lock().unwrap().push((job.clone(), data));
        PrintOutcome::Sent { job: 7 }
    }

    fn discover(&self) -> Vec<Found> {
        self.found.lock().unwrap().clone()
    }
}

fn service(yes: bool, printers: Vec<Printer>) -> Arc<Service> {
    Arc::new(Service {
        yes: Mutex::new(yes),
        printers: Mutex::new(printers),
        added: Mutex::new(Vec::new()),
        jobs: Mutex::new(Vec::new()),
        found: Mutex::new(Vec::new()),
    })
}

/// A printer that takes only gray PWG raster at 75 dpi (small pictures, quick tests).
fn raster_printer() -> Printer {
    Printer {
        id: 4,
        name: "Raster printer".into(),
        address: "192.168.1.20".into(),
        formats: vec![Format::PwgRaster],
        color: false,
        duplex: false,
        resolutions: vec![75],
    }
}

fn opened(test: &str, file: &str) -> App {
    let a = areas(test, &[file]);
    let uri = format!("files://documents/{file}");
    let mut app = reader(Some(&uri), &a, Lang::En, ThemeKind::Light, WIDE);
    open_and_show(&mut app);
    app
}

fn shows(app: &mut App, key: &str) -> bool {
    let name = Some(Label::key(key));
    app.ui.a11y_tree().into_iter().any(|n| n.name == name)
}

fn click(app: &mut App, key: &str) {
    let id = app
        .ui
        .a11y_tree()
        .into_iter()
        .find(|n| n.role == Role::Button && n.name.as_ref() == Some(&Label::key(key)))
        .map(|n| n.id)
        .unwrap_or_else(|| panic!("no button {key}"));
    app.ui.layout();
    let r = app.ui.rect(id).expect("on screen");
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    send(app, Event::PointerMove { pos });
    let button = PointerButton::Primary;
    send(app, Event::PointerDown { pos, button });
    send(app, Event::PointerUp { pos, button });
}

fn settled(app: &mut App) {
    assert!(
        pump_until(app, LIMIT, |a| !a.printing().1),
        "the print step did not end"
    );
}

/// Pages of PWG raster data: the stream's sync word, then one header per page.
fn raster_pages(data: &[u8]) -> usize {
    assert!(data.starts_with(b"RaS2"), "no PWG raster");
    data.windows(10).filter(|w| w == b"PwgRaster\0").count()
}

#[test]
fn a_printer_is_added_by_its_address_and_gets_the_file_as_it_is() {
    let mut app = opened("print-pdf", "plain3.pdf");
    assert!(!shows(&mut app, "pdf.print"), "no print service, no Print");
    let s = service(true, Vec::new());
    app.set_printer(Some(s.clone())).expect("ui");
    assert!(shows(&mut app, "pdf.print"));
    ctrl(&mut app, 'p');
    settled(&mut app);
    // no printer yet: the address field is open at once
    assert_eq!(app.print_status(), Some("pdf.print.none"));
    type_text(&mut app, "192.168.1.30");
    press(&mut app, Key::Enter);
    settled(&mut app);
    assert_eq!(*s.added.lock().unwrap(), ["192.168.1.30"]);
    assert_eq!(app.print_status(), None);
    click(&mut app, "pdf.print.more");
    click(&mut app, "pdf.print.print");
    settled(&mut app);
    assert_eq!(app.print_status(), Some("pdf.print.sent"));
    assert_eq!(app.edit_status(), Some("pdf.print.sent"));
    assert!(!app.printing().0, "the dialog closes after a sent job");
    let jobs = s.jobs.lock().unwrap();
    let (job, data) = &jobs[0];
    assert_eq!((job.format, job.copies, job.pages), (Format::Pdf, 2, 3));
    assert_eq!(job.document, "plain3.pdf");
    assert_eq!(
        *data,
        std::fs::read(fixture("plain3.pdf")).expect("fixture")
    );
}

#[test]
fn a_printer_found_in_the_home_network_is_added_with_one_tap() {
    let mut app = opened("print-found", "plain3.pdf");
    let s = service(true, Vec::new());
    *s.found.lock().unwrap() = vec![Found {
        name: "HP LaserJet M110".into(),
        address: "ipp://192.168.1.44:631/ipp/print".into(),
    }];
    app.set_printer(Some(s.clone())).expect("ui");
    ctrl(&mut app, 'p');
    settled(&mut app);
    // no printer yet: the search ran by itself and offers what answered
    assert!(shows(&mut app, "pdf.print.found"));
    let id = app
        .ui
        .a11y_tree()
        .into_iter()
        .find(|n| n.role == Role::Button && n.name == Some(Label::data("HP LaserJet M110")))
        .map(|n| n.id)
        .expect("the found printer");
    app.ui.layout();
    let r = app.ui.rect(id).expect("on screen");
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let button = PointerButton::Primary;
    send(&mut app, Event::PointerMove { pos });
    send(&mut app, Event::PointerDown { pos, button });
    send(&mut app, Event::PointerUp { pos, button });
    settled(&mut app);
    assert_eq!(
        *s.added.lock().unwrap(),
        ["ipp://192.168.1.44:631/ipp/print"]
    );
    assert_eq!(app.print_status(), None);
}

#[test]
fn a_printer_without_pdf_gets_pictures_of_the_pages_and_no_is_no() {
    let mut app = opened("print-raster", "plain3.pdf");
    let s = service(false, vec![raster_printer()]);
    app.set_printer(Some(s.clone())).expect("ui");
    click(&mut app, "pdf.print");
    settled(&mut app);
    click(&mut app, "pdf.print.print");
    settled(&mut app);
    assert_eq!(app.print_status(), Some("pdf.print.declined"));
    assert!(app.printing().0 && s.jobs.lock().unwrap().is_empty());
    *s.yes.lock().unwrap() = true;
    click(&mut app, "pdf.print.print");
    settled(&mut app);
    assert_eq!(app.print_status(), Some("pdf.print.sent"));
    let jobs = s.jobs.lock().unwrap();
    let (job, data) = &jobs[0];
    assert_eq!(
        (job.format, job.color, job.copies),
        (Format::PwgRaster, false, 1)
    );
    assert_eq!(raster_pages(data), 3);
}

#[test]
fn a_locked_document_leaves_only_as_pictures_of_its_pages() {
    let a = areas("print-locked", &["locked.pdf"]);
    let uri = Some("files://documents/locked.pdf");
    let mut app = reader(uri, &a, Lang::En, ThemeKind::Light, WIDE);
    assert!(pump_until(&mut app, LIMIT, |a| a.asking()));
    type_text(&mut app, "ultar");
    press(&mut app, Key::Enter);
    open_and_show(&mut app);
    let both = Printer {
        formats: vec![Format::Pdf, Format::PwgRaster],
        ..raster_printer()
    };
    let s = service(true, vec![both]);
    app.set_printer(Some(s.clone())).expect("ui");
    ctrl(&mut app, 'p');
    settled(&mut app);
    click(&mut app, "pdf.print.print");
    settled(&mut app);
    assert_eq!(app.print_status(), Some("pdf.print.sent"));
    let jobs = s.jobs.lock().unwrap();
    let (job, data) = &jobs[0];
    assert_eq!(job.format, Format::PwgRaster);
    assert!(raster_pages(data) >= 1);
}
