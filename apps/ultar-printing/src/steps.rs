//! The steps of the print dialog that take time: the printers, a search in the home network,
//! adding one, laying out the document, the job. Each runs on a thread of its own; the window
//! asks for its end with [`Printing::poll`].

use crate::dialog::{ticket, Printing};
use crate::port::{Feed, PrintPort};
use crate::raster;
use crate::view::Spot;
use std::io::{ErrorKind, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use ultar_bus::messages::print::{
    AddOutcome, Found, PrintDefaults, PrintOutcome, PrintersReply, MAX_COPIES,
};
use ultar_office::pdf::PdfDoc;
use ultar_office::pwg::Sides;
use ultar_ui::ui::{Ui, UiError};

/// What a step hands back.
pub(crate) enum Done {
    Printers(PrintersReply),
    Added(AddOutcome),
    Printed(PrintOutcome),
    Found(Vec<Found>),
}

/// The document laid out: the PDF and its pages, or the message why it cannot be printed.
pub(crate) type Made = Result<(Arc<Vec<u8>>, u32), &'static str>;

/// The message of a document that cannot be laid out.
const NO_PAGES: &str = "print.no_pages";

/// The message of a printer that was not added.
pub fn add_key(outcome: &AddOutcome) -> Option<&'static str> {
    match outcome {
        AddOutcome::Added(_) => None,
        AddOutcome::Declined => Some("print.add_declined"),
        AddOutcome::BadAddress => Some("print.bad_address"),
        AddOutcome::NotLocal => Some("print.not_local"),
        AddOutcome::Unreachable => Some("print.unreachable"),
        AddOutcome::NotAPrinter => Some("print.not_a_printer"),
        AddOutcome::Full => Some("print.full"),
        AddOutcome::Busy => Some("print.busy"),
    }
}

/// The message of a job.
pub fn job_key(outcome: &PrintOutcome) -> &'static str {
    match outcome {
        PrintOutcome::Sent { .. } => "print.sent",
        PrintOutcome::Declined => "print.declined",
        PrintOutcome::NoPrinter | PrintOutcome::BadJob => "print.failed",
        PrintOutcome::Unreachable => "print.unreachable",
        PrintOutcome::Refused => "print.refused",
        PrintOutcome::Busy => "print.busy",
        PrintOutcome::KeyChanged => "print.key_changed",
    }
}

/// The job's data is being handed over as long as this lives (also when it is never asked for).
struct Feeding(Arc<AtomicBool>);

impl Drop for Feeding {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Starts `work` on a thread; its result comes through the receiver.
fn beside<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<Receiver<T>> {
    let (tx, rx) = channel();
    let thread = move || {
        let _ = tx.send(work());
    };
    let started = std::thread::Builder::new().name(name.into()).spawn(thread);
    started.is_ok().then_some(rx)
}

impl Printing {
    fn run(&mut self, work: impl FnOnce(&dyn PrintPort) -> Done + Send + 'static) {
        if let Some(port) = self.port.clone() {
            self.job = beside("print", move || work(&*port));
        }
    }

    /// Asks for the printers the person added.
    pub(crate) fn list(&mut self) {
        self.run(|port| Done::Printers(port.listed()));
    }

    /// Lays out a document whose pages are not known yet.
    pub(crate) fn make(&mut self) {
        let Some(paper) = self.paper.as_ref().filter(|p| p.pages.is_none()) else {
            return;
        };
        let pdf = paper.pdf.clone();
        let work = move || -> Made {
            // a document that cannot be laid out must not take the window with it
            let made = catch_unwind(AssertUnwindSafe(|| pdf())).map_err(|_| NO_PAGES)?;
            let bytes = made.map_err(|e| match e.kind() {
                ErrorKind::FileTooLarge => "print.too_long",
                _ => NO_PAGES,
            })?;
            let doc = PdfDoc::open_kind(bytes.clone()).map_err(|_| NO_PAGES)?;
            let pages = u32::try_from(doc.pages()).ok().filter(|n| *n > 0);
            Ok((Arc::new(bytes), pages.ok_or(NO_PAGES)?))
        };
        self.making = beside("print-pages", work);
        if self.making.is_none() {
            self.status = Some("print.failed");
        }
    }

    /// Adds the printer at `address`.
    pub(crate) fn add(&mut self, address: &str) {
        let address = address.trim().to_owned();
        if address.is_empty() || self.job.is_some() {
            return;
        }
        self.status = Some("print.adding");
        self.run(move |port| Done::Added(port.add(&address)));
    }

    /// The address field, and a search for printers in the home network beside it.
    pub(crate) fn search(&mut self) {
        self.printers.adding = true;
        self.nodes.next = Some(Spot::Address);
        if self.job.is_some() {
            return;
        }
        self.printers.found.clear();
        self.status = Some("print.searching");
        self.run(|port| Done::Found(port.discover()));
    }

    /// Forgets the chosen printer.
    pub(crate) fn forget(&mut self) {
        let Some(id) = self.printers.chosen.filter(|_| self.job.is_none()) else {
            return;
        };
        self.run(move |port| {
            Done::Printers(PrintersReply {
                printers: port.remove(id),
                ..PrintersReply::default()
            })
        });
    }

    /// One copy more or fewer.
    pub(crate) fn copies(&mut self, more: bool) {
        let c = &mut self.choice.copies;
        *c = if more {
            (*c + 1).min(MAX_COPIES)
        } else {
            c.saturating_sub(1).max(1)
        };
    }

    /// "Print": the chosen pages to the chosen printer.
    pub(crate) fn print(&mut self) {
        let (Some(paper), Some(total)) = (self.paper.clone(), self.pages) else {
            return;
        };
        let Some(printer) = self.printer().cloned().filter(|_| !self.busy()) else {
            return;
        };
        let Some((job, drawing)) = ticket(&paper, total, &printer, &self.choice) else {
            self.wrong = true;
            self.nodes.next = Some(Spot::Range);
            return;
        };
        let made = self.made.clone();
        self.feeding.store(true, Ordering::SeqCst);
        let feeding = Feeding(self.feeding.clone());
        let feed: Feed = Box::new(move |out: &mut dyn Write| {
            let _until_written = feeding;
            if let (Some(drawing), Some(open)) = (&drawing, &paper.open) {
                return raster::write(&mut *open()?, &printer, drawing, out);
            }
            let bytes = match made {
                Some(bytes) => bytes,
                None => Arc::new((paper.pdf)()?),
            };
            let Some(drawing) = drawing else {
                return out.write_all(&bytes);
            };
            let doc = PdfDoc::open_whole(bytes, paper.password.as_deref().unwrap_or(""));
            let mut doc = doc.map_err(|_| std::io::Error::from(ErrorKind::InvalidData))?;
            raster::write(&mut doc, &printer, &drawing, out)
        });
        self.wrong = false;
        self.status = Some("print.printing");
        self.run(move |port| Done::Printed(port.print(&job, feed)));
    }

    /// Takes what the threads finished; `true`: the printer has the job.
    pub(crate) fn take(&mut self, ui: &mut Ui) -> Result<bool, UiError> {
        let made = self.making.as_ref().map(Receiver::try_recv);
        let mut changed = false;
        if let Some(made) = made.filter(|m| !matches!(m, Err(TryRecvError::Empty))) {
            self.making = None;
            match made.unwrap_or(Err(NO_PAGES)) {
                Ok((bytes, pages)) => (self.made, self.pages) = (Some(bytes), Some(pages)),
                Err(why) => (self.status, self.unprintable) = (Some(why), true),
            }
            changed = true;
        }
        let mut sent = false;
        match self.job.as_ref().map(Receiver::try_recv) {
            Some(Ok(done)) => {
                self.job = None;
                sent = self.finished(done);
                changed = true;
            }
            // the thread ended without a word: the dialog must not wait for ever
            Some(Err(TryRecvError::Disconnected)) => {
                self.job = None;
                self.status = Some("print.failed");
                changed = true;
            }
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        if sent {
            self.close(ui)?;
        } else if changed {
            self.build(ui)?;
        }
        Ok(sent)
    }

    /// The dialog opens for the first time: it starts as the person set it (`printers.*`).
    /// Later it keeps what they chose in it.
    fn start_with(&mut self, defaults: &PrintDefaults) {
        if self.printers.chosen.is_some() {
            return;
        }
        self.printers.chosen = defaults.printer;
        self.choice.gray = defaults.greyscale;
        self.choice.sides = match (defaults.duplex, defaults.short_edge) {
            (true, false) => Sides::LongEdge,
            (true, true) => Sides::ShortEdge,
            _ => Sides::One,
        };
    }

    /// What a step brought; `true`: the printer has the job.
    fn finished(&mut self, done: Done) -> bool {
        let p = &mut self.printers;
        match done {
            Done::Printers(reply) => {
                self.start_with(&reply.defaults);
                let (p, list) = (&mut self.printers, reply.printers);
                p.adding = list.is_empty();
                if !list.iter().any(|x| Some(x.id) == p.chosen) {
                    p.chosen = list.first().map(|x| x.id);
                }
                p.all = list;
                let none = p.all.is_empty();
                self.settle(none.then_some("print.none"));
                if none && self.printers.found.is_empty() && self.is_open() {
                    self.search();
                }
            }
            Done::Found(list) => {
                let none = if p.all.is_empty() {
                    "print.none"
                } else {
                    "print.found_none"
                };
                let status = list.is_empty().then_some(none);
                p.found = list;
                self.settle(status);
            }
            Done::Added(AddOutcome::Added(printer)) => {
                p.all.retain(|x| x.id != printer.id);
                p.chosen = Some(printer.id);
                p.all.push(printer);
                p.adding = false;
                p.address.clear();
                self.settle(None);
            }
            Done::Added(other) => self.settle(add_key(&other)),
            Done::Printed(outcome) => {
                self.status = Some(job_key(&outcome));
                return matches!(outcome, PrintOutcome::Sent { .. });
            }
        }
        false
    }

    /// A message of the printers; that the document cannot be laid out stays.
    fn settle(&mut self, status: Option<&'static str>) {
        if !self.unprintable {
            self.status = status;
        }
    }
}
