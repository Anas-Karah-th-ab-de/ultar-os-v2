//! The state of the print dialog: what is printed, on which printer and how. The steps that
//! ask the print service are in `steps.rs`, the widgets in `view.rs`.
//!
//! An app keeps one [`Printing`], opens it with what it prints ([`Printing::open`]), hands
//! it the window's actions ([`Printing::action`]) and asks it every turn of its loop
//! ([`Printing::poll`]). An app that builds its tree anew calls [`Printing::rebuilt`] at the
//! end.

use crate::pages;
use crate::paper::Paper;
use crate::port::PrintPort;
use crate::raster::Drawing;
use crate::steps::{Done, Made};
use crate::view::Nodes;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use ultar_bus::messages::print::{Format, Found, PrintJob, Printer};
use ultar_office::pwg::Sides;
use ultar_ui::event::Action;
use ultar_ui::ui::{Ui, UiError};

/// Which pages are printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Which {
    /// All of them.
    #[default]
    All,
    /// The one the window shows.
    This,
    /// The ones typed ([`pages::parse`]).
    Typed,
}

/// What the person chose for the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    pub copies: u32,
    pub which: Which,
    /// What stands in the field for the pages.
    pub typed: String,
    pub sides: Sides,
    /// Without colour, although the printer has it.
    pub gray: bool,
}

impl Default for Choice {
    fn default() -> Choice {
        Choice {
            copies: 1,
            which: Which::All,
            typed: String::new(),
            sides: Sides::One,
            gray: false,
        }
    }
}

/// The printers of the dialog.
#[derive(Default)]
pub(crate) struct Printers {
    pub all: Vec<Printer>,
    pub chosen: Option<u32>,
    /// The address field is shown, with what stands in it.
    pub adding: bool,
    pub address: String,
    /// What the last search in the home network found (offered beside the field).
    pub found: Vec<Found>,
}

/// The print dialog of an app.
#[derive(Default)]
pub struct Printing {
    pub(crate) port: Option<Arc<dyn PrintPort>>,
    /// What the open dialog prints (`None`: closed).
    pub(crate) paper: Option<Paper>,
    /// The document's pages, once they are known.
    pub(crate) pages: Option<u32>,
    /// The document as it was laid out for this dialog.
    pub(crate) made: Option<Arc<Vec<u8>>>,
    pub(crate) choice: Choice,
    pub(crate) printers: Printers,
    /// A message for the dialog (a key).
    pub(crate) status: Option<&'static str>,
    /// The typed pages are none of the document's.
    pub(crate) wrong: bool,
    /// The document cannot be laid out: the message about it stays.
    pub(crate) unprintable: bool,
    pub(crate) job: Option<Receiver<Done>>,
    pub(crate) making: Option<Receiver<Made>>,
    /// The job's data is still on its way out of this process.
    pub(crate) feeding: Arc<AtomicBool>,
    pub(crate) nodes: Nodes,
}

/// What `printer` can do with a document's pages and sides.
pub(crate) struct Can {
    /// A part of the pages.
    pub parts: bool,
    pub long_edge: bool,
    pub short_edge: bool,
    pub color: bool,
}

impl Can {
    pub fn of(printer: &Printer) -> Can {
        Can {
            parts: printer.page_ranges || printer.formats.contains(&Format::PwgRaster),
            long_edge: printer.duplex,
            short_edge: printer.short_edge,
            color: printer.color,
        }
    }

    /// The sides printed when the person wants `sides`.
    pub fn sides(&self, sides: Sides) -> Sides {
        match sides {
            Sides::LongEdge if self.long_edge => sides,
            Sides::ShortEdge if self.short_edge => sides,
            _ => Sides::One,
        }
    }
}

/// The chosen parts of `total` pages (empty: all of them); `None`: what is typed is none.
fn parts(choice: &Choice, current: Option<u32>, total: u32) -> Option<Vec<(u32, u32)>> {
    let parts = match choice.which {
        Which::All => Vec::new(),
        Which::This => {
            let n = current.unwrap_or(1).clamp(1, total.max(1));
            vec![(n, n)]
        }
        Which::Typed => pages::parse(&choice.typed, total)?,
    };
    Some(if pages::count(&parts) == total {
        Vec::new()
    } else {
        parts
    })
}

/// The job for `printer`, and what is drawn for it (`None`: it gets the PDF itself). A
/// document with a password goes as pictures of its pages wherever the printer takes them;
/// so does a part of the pages when the printer does not print parts of a PDF itself.
pub(crate) fn ticket(
    paper: &Paper,
    total: u32,
    printer: &Printer,
    choice: &Choice,
) -> Option<(PrintJob, Option<Drawing>)> {
    let can = Can::of(printer);
    let parts = parts(choice, paper.current, total)?;
    if !parts.is_empty() && !can.parts {
        return None;
    }
    let raster = printer.formats.contains(&Format::PwgRaster);
    let as_file = printer.formats.contains(&Format::Pdf)
        && (paper.password.is_none() || !raster)
        && (parts.is_empty() || printer.page_ranges || !raster);
    let sides = can.sides(choice.sides);
    let color = can.color && !choice.gray;
    let job = PrintJob {
        printer: printer.id,
        document: paper.name.clone(),
        format: if as_file {
            Format::Pdf
        } else {
            Format::PwgRaster
        },
        pages: if parts.is_empty() {
            total.max(1)
        } else {
            pages::count(&parts)
        },
        copies: choice.copies,
        color,
        duplex: sides != Sides::One,
        short_edge: sides == Sides::ShortEdge,
        ranges: if as_file { parts.clone() } else { Vec::new() },
    };
    let drawing = (!as_file).then_some(Drawing {
        parts,
        color,
        sides,
    });
    Some((job, drawing))
}

impl Printing {
    /// The print service (`None`: no bus; the app offers no "Print").
    pub fn set_port(&mut self, port: Option<Arc<dyn PrintPort>>) {
        self.port = port;
    }

    /// The app can print.
    pub fn offered(&self) -> bool {
        self.port.is_some()
    }

    /// The dialog is open.
    pub fn is_open(&self) -> bool {
        self.paper.is_some()
    }

    /// Something is under way (the printers, laying out the document, adding, printing).
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.making.is_some()
    }

    /// The printer would get only a part of the document if the app ended now: its window
    /// stays open (and says so, `print.wait`) until the data is handed over.
    pub fn holds(&self) -> bool {
        self.feeding.load(Ordering::SeqCst)
    }

    /// The dialog's message (a key).
    pub fn status(&self) -> Option<&'static str> {
        self.status
    }

    /// The chosen printer.
    pub(crate) fn printer(&self) -> Option<&Printer> {
        let p = &self.printers;
        p.all.iter().find(|x| Some(x.id) == p.chosen)
    }

    /// Opens the dialog for `paper` with the printers the person added. While a job is still
    /// under way the dialog comes back as it was, with what it waits for.
    pub fn open(&mut self, ui: &mut Ui, paper: Paper) -> Result<(), UiError> {
        if self.port.is_none() || self.is_open() {
            return Ok(());
        }
        let waits = self.busy();
        (self.pages, self.made) = (paper.pages, None);
        self.paper = Some(paper);
        (self.wrong, self.unprintable) = (false, false);
        // sides and colour stay as chosen before; the pages are another document's
        (self.choice.copies, self.choice.which) = (1, Which::All);
        self.choice.typed.clear();
        self.printers.adding = false;
        self.make();
        if !waits {
            self.status = Some("print.loading");
            self.list();
        }
        self.nodes.before = ui.focused();
        self.build(ui)
    }

    /// Closes the dialog; a job the person already started goes on.
    pub fn close(&mut self, ui: &mut Ui) -> Result<(), UiError> {
        self.paper = None;
        (self.made, self.making) = (None, None);
        self.build(ui)
    }

    /// The app built its tree anew (`Ui::clear`): the dialog, if it is open, comes back into
    /// the new tree.
    pub fn rebuilt(&mut self, ui: &mut Ui) -> Result<(), UiError> {
        // the old nodes are gone with the old tree; their names may be other nodes by now
        self.nodes = Nodes {
            last: self.nodes.last,
            ..Nodes::default()
        };
        self.build(ui)
    }

    /// An action of the window; `false`: not one of the dialog.
    pub fn action(&mut self, ui: &mut Ui, action: &Action) -> Result<bool, UiError> {
        self.act(ui, action)
    }

    /// Takes what a thread finished; `true`: the printer has the job (the dialog is closed). It
    /// builds the dialog anew, so it waits for the person's hand.
    pub fn poll(&mut self, ui: &mut Ui) -> Result<bool, UiError> {
        if ui.is_busy() {
            return Ok(false);
        }
        self.take(ui)
    }
}

#[cfg(test)]
#[path = "ticket_tests.rs"]
mod tests;
