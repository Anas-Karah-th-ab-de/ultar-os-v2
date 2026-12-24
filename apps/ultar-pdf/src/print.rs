//! Printing (OFFEN-PLAN 11.20, `docs/archiv/integration/ultar-print.md`): the reader asks the print
//! service for the printers the person added, adds one by its address, and prints the
//! document as it is shown (changes included). A printer that takes PDF gets the document's
//! bytes; any other gets PWG raster, which the reader draws here page by page
//! (`ultar_office::pwg`) – the print service never reads a document. The data goes through a
//! pipe, written on a thread of its own while the service sends it on.
//!
//! The system dialog asks the person before a printer is added and before each job; the
//! reader only learns the outcome.

use crate::app::App;
use crate::worker::{self, Source};
use std::io::{self, Write};
use std::os::fd::AsFd;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;
use ultar_bus::messages::print::{
    AddOutcome, AddPrinter, Discover, Format, Found, PrintJob, PrintOutcome, Printer, Printers,
    RemovePrinter, MAX_COPIES,
};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::Client;
use ultar_office::pdf::PdfDoc;
use ultar_office::pwg;
use ultar_ui::ui::UiError;

/// What writes a job's data.
pub type Feed = Box<dyn FnOnce(&mut dyn Write) -> io::Result<()> + Send>;

/// The print service: on the bus, a stand-in in tests.
pub trait PrintPort: Send + Sync {
    /// The printers the person added.
    fn printers(&self) -> Vec<Printer>;
    /// Adds the printer at `address` (the system dialog asks the person).
    fn add(&self, address: &str) -> AddOutcome;
    /// Forgets a printer; the printers left.
    fn remove(&self, id: u32) -> Vec<Printer>;
    /// Prints: `feed` writes the data while the service sends it (the dialog asks first).
    fn print(&self, job: &PrintJob, feed: Feed) -> PrintOutcome;
    /// The printers that answer in the home network now (a few seconds); only offered.
    fn discover(&self) -> Vec<Found> {
        Vec::new()
    }
}

/// The print service on the bus.
pub struct BusPrinter(pub Client);

/// How long a job may take: the person's answer, then the data to the printer.
const JOB_WAIT: Duration = Duration::from_secs(15 * 60);

impl PrintPort for BusPrinter {
    fn printers(&self) -> Vec<Printer> {
        let wait = Duration::from_secs(5);
        self.0
            .call(&Printers, wait)
            .map(|r| r.printers)
            .unwrap_or_default()
    }

    fn add(&self, address: &str) -> AddOutcome {
        let call = AddPrinter {
            address: address.to_owned(),
        };
        // the service asks the person and then the printer
        let wait = Duration::from_millis(CALL_TIMEOUT_MS + 20_000);
        self.0
            .call(&call, wait)
            .map_or(AddOutcome::Unreachable, |r| r.outcome)
    }

    fn remove(&self, id: u32) -> Vec<Printer> {
        let wait = Duration::from_secs(5);
        let call = RemovePrinter { id };
        self.0
            .call(&call, wait)
            .map(|r| r.printers)
            .unwrap_or_default()
    }

    fn print(&self, job: &PrintJob, feed: Feed) -> PrintOutcome {
        let Ok((reader, mut writer)) = io::pipe() else {
            return PrintOutcome::BadJob;
        };
        let writing = std::thread::Builder::new()
            .name("pdf-print-data".into())
            .spawn(move || {
                // a closed pipe (the person said no) ends the writing
                let _ = feed(&mut writer);
            });
        let reply = self.0.call_with_fds(job, &[reader.as_fd()], JOB_WAIT);
        drop(reader);
        if let Ok(handle) = writing {
            let _ = handle.join();
        }
        reply.map_or(PrintOutcome::Unreachable, |(r, _)| r.outcome)
    }

    fn discover(&self) -> Vec<Found> {
        // the service asks the network for three seconds
        let wait = Duration::from_secs(10);
        self.0
            .call(&Discover, wait)
            .map(|r| r.found)
            .unwrap_or_default()
    }
}

/// What a print thread hands back.
enum Done {
    Printers(Vec<Printer>),
    Added(AddOutcome),
    Printed(PrintOutcome),
    Found(Vec<Found>),
}

/// The print dialog's state.
#[derive(Default)]
pub(crate) struct Print {
    pub port: Option<Arc<dyn PrintPort>>,
    /// The dialog is open.
    pub open: bool,
    pub printers: Vec<Printer>,
    pub chosen: Option<u32>,
    pub copies: u32,
    /// The address field is shown.
    pub adding: bool,
    /// The printers the last search in the home network found (offered beside the field).
    pub found: Vec<Found>,
    /// A message for the dialog (a key).
    pub status: Option<&'static str>,
    /// The password the document was opened with: such a document is printed as pictures
    /// of its pages, never as the file.
    pub password: Option<String>,
    job: Option<Receiver<Done>>,
}

impl Print {
    /// Something is under way (the list, adding, printing).
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// The chosen printer.
    pub fn printer(&self) -> Option<&Printer> {
        self.printers.iter().find(|p| Some(p.id) == self.chosen)
    }
}

/// The resolution a page is drawn at for `printer`: 300 dpi when it takes it, else the
/// lowest it takes above that, else its highest.
pub fn raster_dpi(printer: &Printer) -> u32 {
    let r = &printer.resolutions;
    if r.is_empty() || r.contains(&300) {
        return 300;
    }
    r.iter()
        .copied()
        .find(|d| *d > 300)
        .or_else(|| r.last().copied())
        .unwrap_or(300)
}

/// Writes the document (opened with `password`) as PWG raster for `printer`.
pub fn write_raster(
    bytes: Vec<u8>,
    password: Option<&str>,
    printer: &Printer,
    out: &mut dyn Write,
) -> io::Result<()> {
    let doc = PdfDoc::open_with_password_kind(bytes, password.unwrap_or(""))
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    let dpi = raster_dpi(printer);
    let total = doc.pages() as u32;
    out.write_all(pwg::SYNC)?;
    for i in 0..doc.pages() {
        let (pw, ph) = doc.page_size(i);
        let (w, h, pixels) = doc
            .render_print(i, dpi, printer.color)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
        let page = pwg::Page {
            dpi: (w as f32 * 72.0 / pw.max(1.0)).round() as u32,
            pixels: (w, h),
            size_pt: (pw.round() as u32, ph.round() as u32),
            color: printer.color,
            total,
        };
        pwg::write_page(out, &page, &pixels)?;
    }
    Ok(())
}

/// The message key of a printer that was not added.
pub fn add_key(outcome: &AddOutcome) -> Option<&'static str> {
    match outcome {
        AddOutcome::Added(_) => None,
        AddOutcome::Declined => Some("pdf.print.add_declined"),
        AddOutcome::BadAddress => Some("pdf.print.bad_address"),
        AddOutcome::NotLocal => Some("pdf.print.not_local"),
        AddOutcome::Unreachable => Some("pdf.print.unreachable"),
        AddOutcome::NotAPrinter => Some("pdf.print.not_a_printer"),
        AddOutcome::Full => Some("pdf.print.full"),
        AddOutcome::Busy => Some("pdf.print.busy"),
    }
}

/// The message key of a job.
pub fn print_key(outcome: &PrintOutcome) -> &'static str {
    match outcome {
        PrintOutcome::Sent { .. } => "pdf.print.sent",
        PrintOutcome::Declined => "pdf.print.declined",
        PrintOutcome::NoPrinter | PrintOutcome::BadJob => "pdf.print.failed",
        PrintOutcome::Unreachable => "pdf.print.unreachable",
        PrintOutcome::Refused => "pdf.print.refused",
        PrintOutcome::Busy => "pdf.print.busy",
    }
}

impl App {
    /// The print service (`None`: no bus; "Print" is not offered).
    pub fn set_printer(&mut self, port: Option<Arc<dyn PrintPort>>) -> Result<(), UiError> {
        self.system.print.port = port;
        self.rebuild()
    }

    fn print_run(&mut self, work: impl FnOnce(&dyn PrintPort) -> Done + Send + 'static) {
        let Some(port) = self.system.print.port.clone() else {
            return;
        };
        let (tx, rx) = channel();
        let thread = move || {
            let _ = tx.send(work(&*port));
        };
        if std::thread::Builder::new()
            .name("pdf-print".into())
            .spawn(thread)
            .is_ok()
        {
            self.system.print.job = Some(rx);
        }
    }

    /// "Print" (Ctrl+P): the dialog, with the printers the person added.
    pub(crate) fn print_open(&mut self) -> Result<(), UiError> {
        let can = self.can_edit();
        let p = &mut self.system.print;
        if p.port.is_none() || p.busy() || !can {
            return Ok(());
        }
        p.open = true;
        p.copies = 1;
        p.adding = false;
        p.status = Some("pdf.print.loading");
        self.print_run(|port| Done::Printers(port.printers()));
        self.rebuild()
    }

    /// Adds the printer at the typed address.
    pub(crate) fn print_add(&mut self, address: &str) -> Result<(), UiError> {
        let address = address.trim().to_owned();
        if address.is_empty() || self.system.print.busy() {
            return Ok(());
        }
        self.system.print.status = Some("pdf.print.adding");
        self.print_run(move |port| Done::Added(port.add(&address)));
        self.rebuild()
    }

    /// The address field, and a search for printers in the home network beside it.
    pub(crate) fn print_search(&mut self) -> Result<(), UiError> {
        let p = &mut self.system.print;
        p.adding = true;
        if p.busy() {
            return self.rebuild();
        }
        p.found.clear();
        p.status = Some("pdf.print.searching");
        self.print_run(|port| Done::Found(port.discover()));
        self.rebuild()
    }

    /// Forgets the chosen printer.
    pub(crate) fn print_remove(&mut self) -> Result<(), UiError> {
        let Some(id) = self
            .system
            .print
            .chosen
            .filter(|_| !self.system.print.busy())
        else {
            return Ok(());
        };
        self.print_run(move |port| Done::Printers(port.remove(id)));
        self.rebuild()
    }

    /// One copy more or fewer.
    pub(crate) fn print_copies(&mut self, more: bool) -> Result<(), UiError> {
        let c = &mut self.system.print.copies;
        *c = if more {
            (*c + 1).min(MAX_COPIES)
        } else {
            c.saturating_sub(1).max(1)
        };
        self.rebuild()
    }

    /// "Print": the document as shown (changes included) to the chosen printer.
    pub(crate) fn print_now(&mut self) -> Result<(), UiError> {
        let Some(printer) = self.system.print.printer().cloned() else {
            return Ok(());
        };
        if self.system.print.busy() {
            return Ok(());
        }
        let password = self.system.print.password.clone();
        let format = if printer.formats.contains(&Format::Pdf)
            && (password.is_none() || !printer.formats.contains(&Format::PwgRaster))
        {
            Format::Pdf
        } else {
            Format::PwgRaster
        };
        let job = PrintJob {
            printer: printer.id,
            document: self.title_name().unwrap_or_default(),
            format,
            pages: u32::try_from(self.doc.sizes.len()).unwrap_or(1).max(1),
            copies: self.system.print.copies,
            color: printer.color,
            duplex: false,
        };
        let have = self.edit.bytes.clone();
        let source = match self.edit.origin.as_ref() {
            Some(origin) => origin.source(),
            None => self.doc.source().cloned(),
        };
        let feed: Feed = Box::new(move |out: &mut dyn Write| {
            let bytes = match (have, source) {
                (Some(b), _) => b.to_vec(),
                (None, Some(s)) => load(s)?,
                (None, None) => return Err(io::Error::from(io::ErrorKind::NotFound)),
            };
            match format {
                Format::Pdf => out.write_all(&bytes),
                Format::PwgRaster => write_raster(bytes, password.as_deref(), &printer, out),
            }
        });
        self.system.print.status = Some("pdf.print.printing");
        self.print_run(move |port| Done::Printed(port.print(&job, feed)));
        self.rebuild()
    }

    /// Takes what a print thread finished; call it every turn of the loop.
    pub(crate) fn print_poll(&mut self) -> Result<(), UiError> {
        let p = &mut self.system.print;
        let Some(done) = p.job.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return Ok(());
        };
        p.job = None;
        match done {
            Done::Printers(list) => {
                p.status = list.is_empty().then_some("pdf.print.none");
                p.adding = list.is_empty();
                let search = list.is_empty() && p.found.is_empty();
                if !list.iter().any(|x| Some(x.id) == p.chosen) {
                    p.chosen = list.first().map(|x| x.id);
                }
                p.printers = list;
                if search {
                    return self.print_search();
                }
            }
            Done::Found(list) => {
                let none = if p.printers.is_empty() {
                    "pdf.print.none"
                } else {
                    "pdf.print.found_none"
                };
                p.status = list.is_empty().then_some(none);
                p.found = list;
            }
            Done::Added(AddOutcome::Added(printer)) => {
                p.printers.retain(|x| x.id != printer.id);
                p.chosen = Some(printer.id);
                p.printers.push(printer);
                (p.status, p.adding) = (None, false);
            }
            Done::Added(other) => p.status = add_key(&other),
            Done::Printed(outcome) => {
                p.status = Some(print_key(&outcome));
                if matches!(outcome, PrintOutcome::Sent { .. }) {
                    p.open = false;
                    self.edit.status = Some("pdf.print.sent");
                }
            }
        }
        self.rebuild()
    }
}

fn load(source: Source) -> io::Result<Vec<u8>> {
    worker::load(source).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_raster_resolution_is_300_dpi_where_possible() {
        let with = |r: &[u32]| Printer {
            resolutions: r.to_vec(),
            ..Printer::default()
        };
        assert_eq!(raster_dpi(&with(&[])), 300);
        assert_eq!(raster_dpi(&with(&[150, 300, 600])), 300);
        assert_eq!(raster_dpi(&with(&[600, 1200])), 600);
        assert_eq!(raster_dpi(&with(&[150, 200])), 200);
    }
}
