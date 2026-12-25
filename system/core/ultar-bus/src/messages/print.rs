//! Contract of the print service (`ultar-printd`, OFFEN-PLAN 11.20): printers in the local
//! network that speak IPP Everywhere (driverless, PWG 5100.14), added only after the person
//! said yes in the system dialog, and print jobs, each again after the person's yes.
//!
//! * `print.printers` – the printers the person added;
//! * `print.add` – adds a printer by its address (`192.168.1.20`, `drucker.fritz.box`,
//!   `ipp://host:631/ipp/print`): only an address in the local network, only after the
//!   person's yes (`sysdialog.print`, without a document), and only when an IPP printer
//!   answers there;
//! * `print.remove` – forgets a printer;
//! * `print.print` – a job with **one descriptor**: the document's data in the format the
//!   printer takes (PDF or PWG raster), read to its end. The service asks the person first
//!   (`sysdialog.print`: app, document, printer, pages, copies).
//!
//! The way to the printer is encrypted (IPPS) wherever the printer can: the service keeps the
//! key the printer had when it was added and refuses any other one until the person said yes
//! to it ([`Connection::NewKey`]). A printer that cannot encrypt is named as such in every
//! question ([`Connection::Open`]).
//!
//! The service never reads the document: the app (which already parsed it, in its cell)
//! hands over PDF or the raster it drew; the service wraps it in IPP and sends it to the
//! printer. The question of the system dialog, `sysdialog.print` ([`AskPrint`]), is defined
//! here, in one place.

use crate::message::{Call, Message};
use serde::{Deserialize, Serialize};

/// Name of the service on the bus.
pub const SERVICE: &str = "print";
/// Longest address of a printer.
pub const MAX_ADDRESS: usize = 256;
/// Most printers kept.
pub const MAX_PRINTERS: usize = 16;
/// Most copies of one job.
pub const MAX_COPIES: u32 = 99;
/// Longest document name shown in the question.
pub const MAX_DOCUMENT_NAME: usize = 128;
/// Most parts of [`PrintJob::ranges`].
pub const MAX_RANGES: usize = 64;

/// What a printer takes.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// `application/pdf`.
    Pdf,
    /// `image/pwg-raster` (PWG 5102.4), which every IPP Everywhere printer takes.
    PwgRaster,
}

/// How a printer wants the back of a sheet drawn in PWG raster
/// (`pwg-raster-document-sheet-back`, PWG 5102.4).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SheetBack {
    /// As the front.
    #[default]
    Normal,
    /// Mirrored along the way of the paper (across it when turned over the short edge).
    Flipped,
    /// Upside down when turned over the long edge.
    Rotated,
    /// Upside down when turned over the short edge.
    ManualTumble,
}

/// A printer the person added.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Printer {
    /// Its number here (stays the same while it is kept).
    pub id: u32,
    /// Its name as it says (`printer-info` or make and model; data, not interface text).
    pub name: String,
    /// Its address as the person gave it, normalised (`ipp://host:port/path`).
    pub address: String,
    /// The formats it takes, best first.
    pub formats: Vec<Format>,
    /// It prints in colour.
    pub color: bool,
    /// It prints on both sides, turned over the long edge (as a book).
    pub duplex: bool,
    /// The resolutions it takes for PWG raster (dots per inch), lowest first.
    pub resolutions: Vec<u32>,
    /// It prints on both sides turned over the short edge too (as a pad).
    pub short_edge: bool,
    /// How it wants the backs drawn.
    pub sheet_back: SheetBack,
    /// It prints a chosen part of a PDF's pages itself (`page-ranges`).
    pub page_ranges: bool,
    /// What goes to it is encrypted (IPPS), with the key it had when it was added.
    pub secure: bool,
}

/// `print.printers` – the printers the person added.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Printers;

/// Answer to [`Printers`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct PrintersReply {
    /// In the order they were added.
    pub printers: Vec<Printer>,
    /// What a dialog starts with.
    pub defaults: PrintDefaults,
}

/// What a print dialog starts with, as the person set it (`printers.*`); they may change it for
/// every job.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PrintDefaults {
    /// The printer: the person's, else the one used last (`None`: neither is there).
    pub printer: Option<u32>,
    /// Both sides, where the printer can …
    pub duplex: bool,
    /// … turned over the short edge.
    pub short_edge: bool,
    /// Without colour.
    pub greyscale: bool,
}

/// `print.add` – add a printer by its address.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AddPrinter {
    /// What the person typed.
    pub address: String,
}

/// What came of [`AddPrinter`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum AddOutcome {
    /// Added (or it was already there).
    Added(Printer),
    /// The person said no (or did not answer).
    Declined,
    /// No address, or not one the service understands.
    BadAddress,
    /// The address is not in the local network (the internet, or this device by loopback).
    NotLocal,
    /// Nothing answers there.
    Unreachable,
    /// Something answers, but no IPP printer that takes PDF or PWG raster.
    NotAPrinter,
    /// [`MAX_PRINTERS`] are kept already.
    Full,
    /// Another question is open; one at a time.
    Busy,
}

/// Answer to [`AddPrinter`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct AddPrinterReply {
    /// What happened.
    pub outcome: AddOutcome,
}

/// Most printers [`Discover`] returns.
pub const MAX_FOUND: usize = 16;

/// `print.discover` – the printers that answer in the home network now (mDNS/DNS-SD, a few
/// seconds). Nothing is added: the person picks one, and that goes through [`AddPrinter`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Discover;

/// A printer [`Discover`] found.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Found {
    /// Its name as it announces it (make and model; data, not interface text).
    pub name: String,
    /// Its address for [`AddPrinter`] (`ipp://host:port/path`, always in the home network).
    pub address: String,
}

/// Answer to [`Discover`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct DiscoverReply {
    /// At most [`MAX_FOUND`]; empty when none answered (or another question is open).
    pub found: Vec<Found>,
}

/// `print.remove` – forget a printer.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RemovePrinter {
    /// Its number.
    pub id: u32,
}

/// `print.print` – print the data of the one descriptor handed over.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PrintJob {
    /// The printer's number.
    pub printer: u32,
    /// The document's name (the job's name, shown in the question).
    pub document: String,
    /// The format of the data.
    pub format: Format,
    /// Pages that are printed (shown in the question).
    pub pages: u32,
    /// Copies (1 to [`MAX_COPIES`]).
    pub copies: u32,
    /// In colour (where the printer can).
    pub color: bool,
    /// On both sides (where the printer can).
    pub duplex: bool,
    /// Turned over the short edge (only with `duplex`, where the printer can).
    pub short_edge: bool,
    /// The pages of the PDF the printer is to print, counted from 1, first and last of each
    /// part in their order (empty: all; only for a printer with [`Printer::page_ranges`]).
    pub ranges: Vec<(u32, u32)>,
}

/// What came of [`PrintJob`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub enum PrintOutcome {
    /// The printer took the job.
    Sent {
        /// The job's number at the printer.
        job: u32,
    },
    /// The person said no (or did not answer).
    Declined,
    /// No such printer, or it does not take this format.
    NoPrinter,
    /// No descriptor came, or a wrong number of copies or pages.
    BadJob,
    /// The printer cannot be reached.
    Unreachable,
    /// The printer refused the job (out of paper, busy, a format it did not take).
    Refused,
    /// Another question is open; one at a time.
    Busy,
    /// The printer showed another key than the one it was added with, and the person did not
    /// accept it: nothing was sent.
    KeyChanged,
}

/// Answer to [`PrintJob`].
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct PrintJobReply {
    /// What happened.
    pub outcome: PrintOutcome,
}

/// How the way to a printer is protected, as the question says it.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Connection {
    /// Not known yet: the printer is being added.
    #[default]
    Unknown,
    /// Encrypted, with the key the printer had when it was added.
    Encrypted,
    /// The printer cannot encrypt: the home network could read along.
    Open,
    /// The printer shows another key than before: the question is whether to trust it. Nothing
    /// was sent yet.
    NewKey,
}

/// `sysdialog.print` – the print service asks the person in front (system dialog, trusted
/// frame) whether `app_name` may add the printer at `address` (`document` is `None`), print
/// `document` there, or go on with a printer that shows another key ([`Connection::NewKey`]).
/// No answer in time counts as no.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct AskPrint {
    /// The app that asks (its identity on the bus, `app.pdf`).
    pub app_name: String,
    /// The printer's name (data; empty while it is being added).
    pub printer: String,
    /// The printer's address (host and port).
    pub address: String,
    /// The document's name (data), `None` when the printer is being added.
    pub document: Option<String>,
    /// Pages of the document.
    pub pages: u32,
    /// Copies.
    pub copies: u32,
    /// How the way to the printer is protected.
    pub connection: Connection,
}

/// Answer to [`AskPrint`].
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PrintAnswer {
    /// The person said yes.
    pub accept: bool,
}

macro_rules! versions {
    ($($n:literal: $($t:ty),*;)*) => { $( $( impl Message for $t { const VERSION: u16 = $n; } )* )* };
}
versions! {
    1: Printers, AddPrinter, RemovePrinter, PrintAnswer, Discover, DiscoverReply;
    // 2 (24.12.2026): both sides over either edge, page ranges, the encrypted way
    2: AddPrinterReply, PrintJob, PrintJobReply, AskPrint;
    // 3 (25.12.2026): what the dialog starts with
    3: PrintersReply;
}

macro_rules! call {
    ($t:ty, $service:expr, $method:literal, $reply:ty) => {
        impl Call for $t {
            const SERVICE: &'static str = $service;
            const METHOD: &'static str = $method;
            type Reply = $reply;
        }
    };
}
call!(Printers, SERVICE, "printers", PrintersReply);
call!(AddPrinter, SERVICE, "add", AddPrinterReply);
call!(RemovePrinter, SERVICE, "remove", PrintersReply);
call!(Discover, SERVICE, "discover", DiscoverReply);
call!(PrintJob, SERVICE, "print", PrintJobReply);
call!(AskPrint, super::sysdialog::SERVICE, "print", PrintAnswer);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{decode, encode};

    #[test]
    fn requests_and_answers_round_trip() {
        let job = PrintJob {
            printer: 2,
            document: "Brief.pdf".into(),
            format: Format::PwgRaster,
            pages: 3,
            copies: 2,
            color: false,
            duplex: true,
            short_edge: true,
            ranges: vec![(1, 2), (5, 5)],
        };
        assert_eq!(decode::<PrintJob>(&encode(&job).unwrap()).unwrap(), job);
        let printer = Printer {
            id: 1,
            name: "Büro".into(),
            address: "ipp://192.168.1.20:631/ipp/print".into(),
            formats: vec![Format::Pdf, Format::PwgRaster],
            color: true,
            duplex: true,
            resolutions: vec![300, 600],
            short_edge: false,
            sheet_back: SheetBack::Rotated,
            page_ranges: true,
            secure: true,
        };
        let reply = AddPrinterReply {
            outcome: AddOutcome::Added(printer),
        };
        assert_eq!(
            decode::<AddPrinterReply>(&encode(&reply).unwrap()).unwrap(),
            reply
        );
        let ask = AskPrint {
            document: None,
            ..AskPrint::default()
        };
        assert_eq!(decode::<AskPrint>(&encode(&ask).unwrap()).unwrap(), ask);
        assert_eq!(
            (<AskPrint as Call>::SERVICE, <AskPrint as Call>::METHOD),
            ("sysdialog", "print")
        );
        assert_eq!(<PrintJob as Call>::METHOD, "print");
    }
}
