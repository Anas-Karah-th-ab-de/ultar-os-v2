//! The bus side of the print service.

use crate::address::{self, Target};
use crate::http::{self, HttpError};
use crate::ipp::{self, JobTicket, Response};
use crate::store::Book;
use std::fs::File;
use std::io::Read;
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::print::{
    AddOutcome, AddPrinter, AddPrinterReply, AskPrint, Discover, DiscoverReply, Format, PrintJob,
    PrintJobReply, PrintOutcome, Printer, Printers, PrintersReply, RemovePrinter, MAX_ADDRESS,
    MAX_COPIES, MAX_DOCUMENT_NAME, SERVICE,
};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest, RawEvent};
use ultar_service::log::{Level, Record};
use ultar_svckit::serve::Done;
use ultar_svckit::{Bus, Service};

/// Most pages of one job.
pub const MAX_PAGES: u32 = 10_000;
/// Most bytes of one job's data.
pub const MAX_DATA: u64 = 1 << 30;
/// Longest printer name kept.
const MAX_NAME: usize = 64;

/// What the work beside the loop needs.
#[derive(Clone)]
struct Shared {
    dir: Arc<PathBuf>,
    book: Arc<Mutex<Book>>,
    busy: Arc<AtomicBool>,
    next_request: Arc<AtomicU32>,
    allow_loopback: bool,
}

/// The print service.
pub struct PrintService {
    shared: Shared,
}

/// Text from outside (a document's or printer's name) as the question shows it: no control
/// characters, no direction overrides, cut to `most` characters.
pub fn shown(text: &str, most: usize) -> String {
    let clean: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean.trim().chars().take(most).collect()
}

/// The printer as its answer to `Get-Printer-Attributes` describes it; `None` when it takes
/// neither PDF nor PWG raster.
pub fn describe(target: &Target, answer: &Response) -> Option<Printer> {
    let strings = |name: &str| -> Vec<String> {
        answer
            .get(name)
            .map(|a| a.strings().map(str::to_owned).collect())
            .unwrap_or_default()
    };
    let offered = strings("document-format-supported");
    let mut formats = Vec::new();
    if offered
        .iter()
        .any(|f| f.eq_ignore_ascii_case("application/pdf"))
    {
        formats.push(Format::Pdf);
    }
    if offered
        .iter()
        .any(|f| f.eq_ignore_ascii_case("image/pwg-raster"))
    {
        formats.push(Format::PwgRaster);
    }
    if formats.is_empty() {
        return None;
    }
    let name = ["printer-info", "printer-make-and-model", "printer-name"]
        .iter()
        .flat_map(|n| strings(n))
        .map(|n| shown(&n, MAX_NAME))
        .find(|n| !n.is_empty())
        .unwrap_or_else(|| target.host.clone());
    let mut resolutions: Vec<u32> = answer
        .get("pwg-raster-document-resolution-supported")
        .map(|a| a.resolutions())
        .unwrap_or_default()
        .into_iter()
        .filter(|r| (72..=1200).contains(r))
        .collect();
    resolutions.sort_unstable();
    resolutions.dedup();
    resolutions.truncate(8);
    Some(Printer {
        id: 0,
        name,
        address: target.uri(),
        formats,
        color: answer.get("color-supported").and_then(|a| a.boolean()) == Some(true),
        duplex: strings("sides-supported")
            .iter()
            .any(|s| s == "two-sided-long-edge"),
        resolutions,
    })
}

impl Shared {
    /// The local addresses of `target`, or why there are none.
    fn addresses(&self, target: &Target) -> Result<Vec<SocketAddr>, AddOutcome> {
        let local = target.resolve(self.allow_loopback);
        if !local.is_empty() {
            return Ok(local);
        }
        let any = (target.host.as_str(), target.port)
            .to_socket_addrs()
            .is_ok_and(|mut all| all.next().is_some());
        Err(if any {
            AddOutcome::NotLocal
        } else {
            AddOutcome::Unreachable
        })
    }

    /// Sends `head` (and `document`) to the first address of `target` that answers.
    fn ask_printer(
        &self,
        addrs: &[SocketAddr],
        target: &Target,
        head: &[u8],
        mut document: Option<&mut dyn Read>,
    ) -> Result<Response, HttpError> {
        let host = target.authority();
        let mut last = HttpError::Connect;
        for addr in addrs {
            let doc = document.as_mut().map(|d| &mut **d as &mut dyn Read);
            match http::post(*addr, &host, &target.path, head, doc, MAX_DATA) {
                Ok(body) => return ipp::parse(&body).ok_or(HttpError::Answer(200)),
                // once the document was being sent, it cannot be sent again
                Err(e) if document.is_some() && !matches!(e, HttpError::Connect) => return Err(e),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn request_id(&self) -> u32 {
        self.next_request.fetch_add(1, Ordering::Relaxed).max(1)
    }

    /// The person's answer in the system dialog (no answer: no).
    fn person_says_yes(client: &Client, question: &AskPrint) -> bool {
        let wait = Duration::from_millis(CALL_TIMEOUT_MS);
        client.call(question, wait).is_ok_and(|r| r.accept)
    }

    /// Adding: local address, the person's yes, an IPP printer that answers.
    fn add(&self, client: &Client, app: String, target: &Target) -> AddOutcome {
        let addrs = match self.addresses(target) {
            Ok(addrs) => addrs,
            Err(outcome) => return outcome,
        };
        let question = AskPrint {
            app_name: app,
            printer: String::new(),
            address: target.authority(),
            document: None,
            pages: 0,
            copies: 0,
        };
        if !Self::person_says_yes(client, &question) {
            return AddOutcome::Declined;
        }
        let head = ipp::printer_attributes(self.request_id(), &target.uri());
        let answer = match self.ask_printer(&addrs, target, &head, None) {
            Ok(answer) if answer.ok() => answer,
            Ok(_) | Err(HttpError::Answer(_)) => return AddOutcome::NotAPrinter,
            Err(_) => return AddOutcome::Unreachable,
        };
        let Some(printer) = describe(target, &answer) else {
            return AddOutcome::NotAPrinter;
        };
        let Ok(mut book) = self.book.lock() else {
            return AddOutcome::Busy;
        };
        let mut changed = book.clone();
        match changed.add(printer) {
            Some(added) if changed.save(&self.dir) => {
                *book = changed;
                AddOutcome::Added(added)
            }
            Some(_) => AddOutcome::Busy,
            None => AddOutcome::Full,
        }
    }

    /// Printing: the person's yes, a local address, the job taken by the printer.
    fn print(
        &self,
        client: &Client,
        ask: AskPrint,
        job: &PrintJob,
        printer: &Printer,
        data: File,
    ) -> PrintOutcome {
        if !Self::person_says_yes(client, &ask) {
            return PrintOutcome::Declined;
        }
        let Some(target) = address::parse(&printer.address) else {
            return PrintOutcome::NoPrinter;
        };
        let Ok(addrs) = self.addresses(&target) else {
            return PrintOutcome::Unreachable;
        };
        let ticket = JobTicket {
            name: &ask.document.clone().unwrap_or_default(),
            mime: match job.format {
                Format::Pdf => "application/pdf",
                Format::PwgRaster => "image/pwg-raster",
            },
            copies: job.copies,
            color: job.color && printer.color,
            duplex: job.duplex && printer.duplex,
        };
        let Some(mut data) = begun(data) else {
            return PrintOutcome::BadJob;
        };
        let head = ipp::print_job(self.request_id(), &target.uri(), &ticket);
        match self.ask_printer(&addrs, &target, &head, Some(&mut data)) {
            Ok(answer) if answer.ok() => PrintOutcome::Sent {
                job: answer
                    .get("job-id")
                    .and_then(|a| a.int())
                    .and_then(|j| u32::try_from(j).ok())
                    .unwrap_or(0),
            },
            Ok(_) | Err(HttpError::Answer(_)) => PrintOutcome::Refused,
            Err(HttpError::Document) => PrintOutcome::BadJob,
            Err(_) => PrintOutcome::Unreachable,
        }
    }
}

/// The job's data, once its first bytes are there: an app that could not draw the document
/// (wrong password, damaged file) sends nothing, and the printer is never called for an
/// empty job.
fn begun(mut data: File) -> Option<impl Read> {
    let mut first = vec![0u8; 64 * 1024];
    let n = loop {
        match data.read(&mut first) {
            Ok(0) => return None,
            Ok(n) => break n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    };
    first.truncate(n);
    Some(std::io::Cursor::new(first).chain(data))
}

/// Runs `work` beside the loop and answers `request` with its result; answers `busy` when
/// no helper is free. The busy flag is cleared either way.
fn beside<T, R>(
    bus: &Bus<'_, PrintService>,
    shared: &Shared,
    request: IncomingRequest,
    work: impl FnOnce(&Client) -> T + Send + 'static,
    reply: impl Fn(T) -> R + Send + Sync + 'static,
    busy: T,
    log: &'static str,
) where
    T: Send + 'static,
    R: ultar_bus::Message + serde::Serialize,
{
    let slot = Arc::new(Mutex::new(Some(request)));
    let answer = slot.clone();
    let flag = shared.busy.clone();
    let reply = Arc::new(reply);
    let reply_later = reply.clone();
    let started = bus.later(move |client| {
        let outcome = work(client);
        if let Some(request) = answer.lock().ok().and_then(|mut s| s.take()) {
            let _ = request.reply(&reply_later(outcome));
        }
        flag.store(false, Ordering::SeqCst);
        Box::new(move |_: &mut PrintService, bus: &Bus<'_, PrintService>| {
            bus.log(Record::new(Level::Info, log));
        }) as Done<PrintService>
    });
    if !started {
        shared.busy.store(false, Ordering::SeqCst);
        if let Some(request) = slot.lock().ok().and_then(|mut s| s.take()) {
            let _ = request.reply(&reply(busy));
        }
    }
}

impl PrintService {
    /// The printers are kept in `dir`; `allow_loopback` lets tests use a printer on this
    /// device (never in the shipped service file).
    pub fn new(dir: PathBuf, allow_loopback: bool) -> Self {
        let book = Book::load(&dir);
        Self {
            shared: Shared {
                dir: Arc::new(dir),
                book: Arc::new(Mutex::new(book)),
                busy: Arc::new(AtomicBool::new(false)),
                next_request: Arc::new(AtomicU32::new(1)),
                allow_loopback,
            },
        }
    }

    fn dir(&self) -> &Path {
        &self.shared.dir
    }

    fn list(&self) -> PrintersReply {
        let printers = self
            .shared
            .book
            .lock()
            .map(|b| b.printers.clone())
            .unwrap_or_default();
        PrintersReply { printers }
    }

    fn add(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let Ok(call) = request.decode::<AddPrinter>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        let target = (call.address.len() <= MAX_ADDRESS)
            .then(|| address::parse(&call.address))
            .flatten();
        let Some(target) = target else {
            let outcome = AddOutcome::BadAddress;
            let _ = request.reply(&AddPrinterReply { outcome });
            return;
        };
        if self.shared.busy.swap(true, Ordering::SeqCst) {
            let outcome = AddOutcome::Busy;
            let _ = request.reply(&AddPrinterReply { outcome });
            return;
        }
        let app = request.caller().to_owned();
        let shared = self.shared.clone();
        let work = move |client: &Client| shared.add(client, app, &target);
        let reply = |outcome| AddPrinterReply { outcome };
        beside(
            bus,
            &self.shared,
            request,
            work,
            reply,
            AddOutcome::Busy,
            "printd.add",
        );
    }

    /// Asks the home network for printers beside the loop (a few seconds); one question at a
    /// time, like adding and printing.
    fn discover(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        if self.shared.busy.swap(true, Ordering::SeqCst) {
            let _ = request.reply(&DiscoverReply::default());
            return;
        }
        let loopback = self.shared.allow_loopback;
        let work = move |_: &Client| {
            crate::discover::find(crate::discover::WAIT, |ip| address::is_local(ip, loopback))
        };
        let reply = |found| DiscoverReply { found };
        beside(
            bus,
            &self.shared,
            request,
            work,
            reply,
            Vec::new(),
            "printd.discover",
        );
    }

    fn remove(&mut self, request: IncomingRequest) {
        let Ok(call) = request.decode::<RemovePrinter>() else {
            let _ = request.fail(ErrorCode::BadPayload);
            return;
        };
        if let Ok(mut book) = self.shared.book.lock() {
            let mut changed = book.clone();
            if changed.remove(call.id) && changed.save(self.dir()) {
                *book = changed;
            }
        }
        let _ = request.reply(&self.list());
    }

    /// The job as asked, checked; `Err` is the answer when it cannot be printed.
    fn checked(
        &self,
        request: &mut IncomingRequest,
    ) -> Result<(PrintJob, Printer, File), PrintOutcome> {
        let job = request
            .decode::<PrintJob>()
            .map_err(|_| PrintOutcome::BadJob)?;
        let mut fds = request.take_fds();
        let fd = fds
            .pop()
            .filter(|_| fds.is_empty())
            .ok_or(PrintOutcome::BadJob)?;
        if !(1..=MAX_COPIES).contains(&job.copies) || !(1..=MAX_PAGES).contains(&job.pages) {
            return Err(PrintOutcome::BadJob);
        }
        let printer = self
            .shared
            .book
            .lock()
            .ok()
            .and_then(|b| b.get(job.printer).cloned())
            .filter(|p| p.formats.contains(&job.format))
            .ok_or(PrintOutcome::NoPrinter)?;
        Ok((job, printer, File::from(fd)))
    }

    fn print(&mut self, mut request: IncomingRequest, bus: &Bus<'_, Self>) {
        let (job, printer, data) = match self.checked(&mut request) {
            Ok(go) => go,
            Err(outcome) => {
                let _ = request.reply(&PrintJobReply { outcome });
                return;
            }
        };
        if self.shared.busy.swap(true, Ordering::SeqCst) {
            let outcome = PrintOutcome::Busy;
            let _ = request.reply(&PrintJobReply { outcome });
            return;
        }
        let ask = AskPrint {
            app_name: request.caller().to_owned(),
            printer: printer.name.clone(),
            address: address::parse(&printer.address)
                .map(|t| t.authority())
                .unwrap_or_default(),
            document: Some(shown(&job.document, MAX_DOCUMENT_NAME)),
            pages: job.pages,
            copies: job.copies,
        };
        let shared = self.shared.clone();
        let work = move |client: &Client| shared.print(client, ask, &job, &printer, data);
        let reply = |outcome| PrintJobReply { outcome };
        beside(
            bus,
            &self.shared,
            request,
            work,
            reply,
            PrintOutcome::Busy,
            "printd.print",
        );
    }
}

impl Service for PrintService {
    fn name(&self) -> &'static str {
        SERVICE
    }

    fn subscriptions(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn start(&mut self, _bus: &Bus<'_, Self>) {}

    fn request(&mut self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        match request.method() {
            m if m == Printers::METHOD => {
                let _ = request.reply(&self.list());
            }
            m if m == AddPrinter::METHOD => self.add(request, bus),
            m if m == RemovePrinter::METHOD => self.remove(request),
            m if m == Discover::METHOD => self.discover(request, bus),
            m if m == PrintJob::METHOD => self.print(request, bus),
            _ => {
                let _ = request.fail(ErrorCode::UnknownMethod);
            }
        }
    }

    fn event(&mut self, _event: RawEvent, _bus: &Bus<'_, Self>) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipp::{tag, Attr};

    fn attr(name: &str, t: u8, values: &[&[u8]]) -> Attr {
        Attr {
            group: 4,
            name: name.into(),
            values: values.iter().map(|v| (t, v.to_vec())).collect(),
        }
    }

    #[test]
    fn a_printer_is_described_by_what_it_answers() {
        let target = address::parse("192.168.1.20").unwrap();
        let answer = Response {
            status: 0,
            id: 1,
            attrs: vec![
                attr("printer-info", tag::NAME, &[b" B\xc3\xbcro\n\xe2\x80\xae "]),
                attr(
                    "document-format-supported",
                    tag::MIME,
                    &[b"image/urf", b"image/pwg-raster", b"application/PDF"],
                ),
                attr("color-supported", tag::BOOLEAN, &[&[1]]),
                attr(
                    "sides-supported",
                    tag::KEYWORD,
                    &[b"one-sided", b"two-sided-long-edge"],
                ),
                attr(
                    "pwg-raster-document-resolution-supported",
                    tag::RESOLUTION,
                    &[
                        &[0, 0, 2, 88, 0, 0, 2, 88, 3],
                        &[0, 0, 1, 44, 0, 0, 1, 44, 3],
                        &[0, 0, 0, 1, 0, 0, 0, 1, 3],
                    ],
                ),
            ],
        };
        let p = describe(&target, &answer).unwrap();
        assert_eq!(p.name, "Büro");
        assert_eq!(p.address, "ipp://192.168.1.20:631/ipp/print");
        assert_eq!(p.formats, [Format::Pdf, Format::PwgRaster]);
        assert!(p.color && p.duplex);
        assert_eq!(p.resolutions, [300, 600]);
        let only_urf = Response {
            attrs: vec![attr(
                "document-format-supported",
                tag::MIME,
                &[b"image/urf"],
            )],
            ..answer
        };
        assert!(describe(&target, &only_urf).is_none());
    }
}
