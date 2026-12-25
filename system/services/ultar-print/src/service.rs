//! The bus side of the print service.

use crate::address;
use crate::describe::shown;
use crate::store::{Book, Entry};
use crate::wishes::Wishes;
use crate::work::Shared;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use ultar_bus::messages::print::{
    AddOutcome, AddPrinter, AddPrinterReply, AskPrint, Connection, Discover, DiscoverReply, Format,
    PrintDefaults, PrintJob, PrintJobReply, PrintOutcome, Printers, PrintersReply, RemovePrinter,
    MAX_ADDRESS, MAX_COPIES, MAX_DOCUMENT_NAME, MAX_RANGES, SERVICE,
};
use ultar_bus::{Call, Client, ErrorCode, IncomingRequest, RawEvent};
use ultar_service::log::{Level, Record};
use ultar_svckit::serve::Done;
use ultar_svckit::{Bus, Service};

/// Most pages of one job.
pub const MAX_PAGES: u32 = 10_000;
/// Most bytes of one job's data.
pub const MAX_DATA: u64 = 1 << 30;
/// The print service.
pub struct PrintService {
    shared: Shared,
}

/// Whether page ranges are what `page-ranges` may be: few, each from its first to its last
/// page, one after the other (RFC 8011 §5.2.7).
fn in_order(ranges: &[(u32, u32)]) -> bool {
    let mut before = 0;
    ranges.len() <= MAX_RANGES
        && ranges.iter().all(|(first, last)| {
            let ok = *first > before && first <= last && *last <= MAX_PAGES;
            before = *last;
            ok
        })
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
        // free before the answer goes out: whoever gets it may ask the next thing at once
        flag.store(false, Ordering::SeqCst);
        if let Some(request) = answer.lock().ok().and_then(|mut s| s.take()) {
            let _ = request.reply(&reply_later(outcome));
        }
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
            .map(|b| b.printers())
            .unwrap_or_default();
        let defaults = PrintDefaults::default();
        PrintersReply { printers, defaults }
    }

    /// `print.printers`: the printers and what a dialog starts with. The settings are asked
    /// beside the loop; without a free helper the dialog starts as it does by itself.
    fn printers(&self, request: IncomingRequest, bus: &Bus<'_, Self>) {
        let mut reply = self.list();
        let slot = Arc::new(Mutex::new(Some(request)));
        let (answer, dir, plain) = (slot.clone(), self.shared.dir.clone(), reply.clone());
        let started = bus.later(move |client| {
            reply.defaults = Wishes::read(client).defaults(&reply.printers, &dir);
            if let Some(request) = answer.lock().ok().and_then(|mut s| s.take()) {
                let _ = request.reply(&reply);
            }
            Box::new(|_: &mut PrintService, _: &Bus<'_, PrintService>| {}) as Done<PrintService>
        });
        if !started {
            if let Some(request) = slot.lock().ok().and_then(|mut s| s.take()) {
                let _ = request.reply(&plain);
            }
        }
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
    ) -> Result<(PrintJob, Entry, File), PrintOutcome> {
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
        let entry = self
            .shared
            .book
            .lock()
            .ok()
            .and_then(|b| b.get(job.printer).cloned())
            .filter(|e| e.printer.formats.contains(&job.format))
            .ok_or(PrintOutcome::NoPrinter)?;
        let can = entry.printer.page_ranges && job.format == Format::Pdf;
        if !job.ranges.is_empty() && !(can && in_order(&job.ranges)) {
            return Err(PrintOutcome::BadJob);
        }
        Ok((job, entry, File::from(fd)))
    }

    fn print(&mut self, mut request: IncomingRequest, bus: &Bus<'_, Self>) {
        let (job, entry, data) = match self.checked(&mut request) {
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
            printer: entry.printer.name.clone(),
            address: address::parse(&entry.printer.address)
                .map(|t| t.authority())
                .unwrap_or_default(),
            document: Some(shown(&job.document, MAX_DOCUMENT_NAME)),
            pages: job.pages,
            copies: job.copies,
            connection: if entry.printer.secure {
                Connection::Encrypted
            } else {
                Connection::Open
            },
        };
        let shared = self.shared.clone();
        let work = move |client: &Client| shared.print(client, ask, &job, &entry, data);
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
            m if m == Printers::METHOD => self.printers(request, bus),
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

    #[test]
    fn page_ranges_go_from_the_front_to_the_back() {
        assert!(in_order(&[(1, 1), (2, 5), (9, 9)]));
        for wrong in [
            &[(0, 2)][..],
            &[(3, 2)],
            &[(1, 4), (4, 6)],
            &[(5, 6), (1, 2)],
            &[(1, MAX_PAGES + 1)],
        ] {
            assert!(!in_order(wrong), "{wrong:?}");
        }
        let many: Vec<_> = (1..=MAX_RANGES as u32 + 1)
            .map(|n| (2 * n, 2 * n))
            .collect();
        assert!(!in_order(&many));
    }
}
