//! Printing from the picture viewer (OFFEN-PLAN 11.20), against a stand-in for the print
//! service: the picture as it is turned, from the menu and with Ctrl+P; without a print service
//! there is nothing to choose.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::print::{AddOutcome, Format, PrintJob, PrintOutcome, Printer};
use ultar_i18n::Lang;
use ultar_images::app::{Command, ImagesApp};
use ultar_office::pdf::PdfDoc;
use ultar_printing::{Feed, PrintPort};
use ultar_ui::event::{Event, Key, Modifiers, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Role, Ui};
use ultar_ui::widgets::Label;
use ultar_ui::{Point, Size};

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

fn until(app: &mut ImagesApp, what: &str, done: impl Fn(&ImagesApp) -> bool) {
    let start = Instant::now();
    loop {
        app.poll().unwrap();
        if done(app) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn shows(app: &mut ImagesApp, key: &str) -> bool {
    let name = Some(Label::key(key));
    app.ui.a11y_tree().into_iter().any(|n| n.name == name)
}

/// The button `key` of the dialog.
fn button(app: &mut ImagesApp, key: &str) -> NodeId {
    let name = Some(Label::key(key));
    let tree = app.ui.a11y_tree();
    let found = tree
        .iter()
        .find(|n| n.role == Role::Button && n.name == name);
    found.unwrap_or_else(|| panic!("no button {key}")).id
}

fn root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-images-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("documents")).unwrap();
    image::RgbImage::from_pixel(600, 300, image::Rgb([200, 20, 20]))
        .save(dir.join("documents/red.png"))
        .unwrap();
    dir
}

fn open(root: PathBuf, size: Size) -> ImagesApp {
    let env = PaintEnv::new(Lang::En, ThemeKind::Dark);
    let tr = ultar_images::i18n::translator(Lang::En);
    let ui = Ui::new(env, InputMode::Pointer, size, tr).unwrap();
    let mut app = ImagesApp::with(ui, root, Some("files://documents/red.png"), true).unwrap();
    app.ui.layout();
    app
}

fn send(app: &mut ImagesApp, event: Event) {
    let response = app.ui.handle(event);
    app.actions(response.actions).unwrap();
    if let (false, Event::Key { .. }) = (response.consumed, event) {
        app.key(event).unwrap();
    }
}

fn click(app: &mut ImagesApp, node: NodeId) {
    app.ui.layout();
    let r = app.ui.rect(node).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let button = PointerButton::Primary;
    send(app, Event::PointerMove { pos });
    send(app, Event::PointerDown { pos, button });
    send(app, Event::PointerUp { pos, button });
}

fn press(app: &mut ImagesApp, key: Key, ctrl: bool) {
    let modifiers = Modifiers {
        ctrl,
        ..Modifiers::NONE
    };
    send(app, Event::Key { key, modifiers });
}

#[test]
fn the_picture_is_printed_as_it_is_turned() {
    for size in [Size::new(1000.0, 700.0), Size::new(390.0, 780.0)] {
        let mut app = open(root("print"), size);
        assert!(!app.enabled(Command::Print), "no print service");
        press(&mut app, Key::Char('p'), true);
        assert!(!app.printing().0);
        let s = Arc::new(Service::default());
        app.set_printer(Some(s.clone())).unwrap();
        press(&mut app, Key::Char('r'), false);
        let more = app.button(Command::More).unwrap();
        click(&mut app, more);
        // the last one of the menu
        press(&mut app, Key::End, false);
        press(&mut app, Key::Enter, false);
        assert!(app.printing().0, "from the menu");
        until(&mut app, "the printers", |a| !a.printing().1);
        // the keys of the picture sleep below the dialog
        press(&mut app, Key::Char('r'), false);
        assert_eq!(app.view().turn, 1);
        let print = button(&mut app, "print.print");
        click(&mut app, print);
        until(&mut app, "the job", |a| !a.printing().1);
        assert!(!app.printing().0 && shows(&mut app, "print.sent"));
        let (job, data) = s.jobs.lock().unwrap().remove(0);
        assert_eq!((job.document.as_str(), job.pages), ("red.png", 1));
        let doc = PdfDoc::open(data).unwrap();
        let (w, h) = doc.page_size(0);
        assert!(h > w, "turned: the page stands");
    }
}

#[test]
fn ctrl_p_opens_the_dialog() {
    let mut app = open(root("print-key"), Size::new(1000.0, 700.0));
    app.set_printer(Some(Arc::new(Service::default()))).unwrap();
    press(&mut app, Key::Char('p'), true);
    assert!(app.printing().0);
    press(&mut app, Key::Escape, false);
    assert!(!app.printing().0);
    assert!(app.may_close().unwrap());
}
