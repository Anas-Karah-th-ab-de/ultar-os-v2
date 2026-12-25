//! Printing from the editor (OFFEN-PLAN 11.20), against a stand-in for the print service: the
//! text as it is in the window goes out with its name, the text keeps its keys, and a window
//! that is closed waits until the job is handed over.

mod common;

use common::*;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ultar_bus::messages::print::{AddOutcome, Format, PrintJob, PrintOutcome, Printer};
use ultar_editor::app::{Editor, Out};
use ultar_office::pdf::PdfDoc;
use ultar_printing::{Feed, PrintPort};
use ultar_ui::event::{Key, Modifiers};
use ultar_ui::widgets::Label;

/// A service with one printer; it takes a job when the test lets it.
struct Service {
    go: Mutex<Receiver<()>>,
    jobs: Mutex<Vec<(PrintJob, Vec<u8>)>>,
}

impl PrintPort for Service {
    fn printers(&self) -> Vec<Printer> {
        vec![Printer {
            id: 1,
            name: "Office".into(),
            formats: vec![Format::Pdf],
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
        let _ = self.go.lock().unwrap().recv();
        let mut data = Vec::new();
        feed(&mut data).unwrap();
        self.jobs.lock().unwrap().push((job.clone(), data));
        PrintOutcome::Sent { job: 1 }
    }
}

fn service() -> (Arc<Service>, Sender<()>) {
    let (tx, rx) = channel();
    let service = Service {
        go: Mutex::new(rx),
        jobs: Mutex::new(Vec::new()),
    };
    (Arc::new(service), tx)
}

fn until(e: &mut Editor, what: &str, done: impl Fn(&Editor) -> bool) {
    let start = Instant::now();
    loop {
        e.poll_print().unwrap();
        if done(e) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn shows(e: &mut Editor, key: &str) -> bool {
    let name = Some(Label::key(key));
    e.ui.a11y_tree().into_iter().any(|n| n.name == name)
}

const CTRL: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::NONE
};

#[test]
fn the_text_as_it_stands_goes_to_the_printer() {
    let a = areas("print");
    std::fs::write(a.join("documents/list.txt"), "milk\n").unwrap();
    let mut e = editor(Some("files://documents/list.txt"), &a);
    assert!(!shows(&mut e, "print.open"), "no print service, no Print");
    let (s, go) = service();
    e.set_printer(Some(s.clone())).unwrap();
    type_text(&mut e, "bread ");
    click(&mut e, "print.open");
    until(&mut e, "the printers", |e| !e.printing().1);
    assert!(e.printing().0 && !e.text_focused());
    click(&mut e, "print.print");
    go.send(()).unwrap();
    until(&mut e, "the job", |e| !e.printing().1);
    assert!(!e.printing().0, "the dialog closes after the job");
    let (job, data) = s.jobs.lock().unwrap().remove(0);
    assert_eq!((job.document.as_str(), job.pages), ("list.txt", 1));
    let doc = PdfDoc::open(data).unwrap();
    let text: String = doc.page_text(0).split_whitespace().collect();
    assert!(
        text.contains("breadmilk"),
        "what is not saved yet too: {text}"
    );
    // the keyboard is back in the text
    assert!(e.text_focused());
    type_text(&mut e, "x");
    assert!(e.doc.buffer.text.contains("bread x"));
}

#[test]
fn ctrl_p_opens_it_and_a_closed_window_waits_for_the_job() {
    let a = areas("print-close");
    let mut e = editor(None, &a);
    let (s, go) = service();
    e.set_printer(Some(s.clone())).unwrap();
    key_with(&mut e, Key::Char('p'), CTRL);
    assert!(e.printing().0);
    // keys belong to the dialog now
    key_with(&mut e, Key::Char('q'), Modifiers::NONE);
    assert_eq!(e.doc.buffer.text.to_string(), "");
    until(&mut e, "the printers", |e| !e.printing().1);
    click(&mut e, "print.print");
    e.take_out();
    e.close_requested().unwrap();
    assert!(!e.take_out().contains(&Out::Close), "the job is on its way");
    go.send(()).unwrap();
    until(&mut e, "the job", |e| !e.printing().1);
    e.close_requested().unwrap();
    assert!(e.take_out().contains(&Out::Close));
    assert_eq!(s.jobs.lock().unwrap().len(), 1);
}
