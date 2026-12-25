//! The work beside the loop: the person's yes, the way to a printer, adding it, a job.
//!
//! The way is encrypted wherever the printer can ([`Shared::meet`]). A printer that was added
//! encrypted is only ever reached with the key it had then: another key ends the attempt
//! before anything is sent, and the person decides whether it is still that printer
//! ([`Connection::NewKey`]); it is never used in the clear again.

use crate::address::{self, Target, HTTPS_PORT};
use crate::describe::{describe, encrypted_ways};
use crate::http::{self, HttpError, To, Way};
use crate::ipp::{self, JobTicket, Response};
use crate::service::MAX_DATA;
use crate::store::{Book, Entry};
use crate::tls::{Expect, Key};
use crate::wishes::Wishes;
use std::fs::File;
use std::io::Read;
use std::net::{SocketAddr, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_bus::messages::print::{
    AddOutcome, AskPrint, Connection, Format, PrintJob, PrintOutcome, Printer,
};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::Client;

/// What the work beside the loop needs.
#[derive(Clone)]
pub(crate) struct Shared {
    pub(crate) dir: Arc<PathBuf>,
    pub(crate) book: Arc<Mutex<Book>>,
    pub(crate) busy: Arc<AtomicBool>,
    pub(crate) next_request: Arc<AtomicU32>,
    pub(crate) allow_loopback: bool,
}

/// A printer that answered: where, what it said, its key when the way is encrypted.
struct Met {
    target: Target,
    answer: Response,
    key: Option<Key>,
}

/// The person's answer in the system dialog (no answer: no).
fn person_says_yes(client: &Client, question: &AskPrint) -> bool {
    let wait = Duration::from_millis(CALL_TIMEOUT_MS);
    client.call(question, wait).is_ok_and(|r| r.accept)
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

    /// Sends `head` (and `document`) to the first address of `target` that answers; encrypted
    /// only to a printer with the key `expect` says.
    fn ask_printer(
        &self,
        target: &Target,
        expect: Expect,
        head: &[u8],
        mut document: Option<&mut dyn Read>,
    ) -> Result<(Response, Option<Key>), HttpError> {
        let host = target.authority();
        let way = match target.secure {
            true => Way::Secure(expect),
            false => Way::Open,
        };
        let mut last = HttpError::Connect;
        for addr in self.addresses(target).map_err(|_| HttpError::Connect)? {
            let doc = document.as_mut().map(|d| &mut **d as &mut dyn Read);
            let to = To {
                addr,
                host: &host,
                path: &target.path,
            };
            match http::post_over(way, &to, head, doc, MAX_DATA) {
                Ok((body, key)) => {
                    let answer = ipp::parse(&body).ok_or(HttpError::Answer(200))?;
                    return Ok((answer, key));
                }
                Err(HttpError::Key(key)) => return Err(HttpError::Key(key)),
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

    /// What the printer at `target` says it takes.
    fn attributes(&self, target: &Target, expect: Expect) -> Result<Met, HttpError> {
        let head = ipp::printer_attributes(self.request_id(), &target.uri());
        let (answer, key) = self.ask_printer(target, expect, &head, None)?;
        let target = target.clone();
        Ok(Met {
            target,
            answer,
            key,
        })
    }

    /// The first contact with the printer at `target`, over the best way it has: encrypted
    /// where it says so, or where it does not answer in the clear; in the clear only when it
    /// cannot do anything else. An address that starts with `ipps://` is only used encrypted.
    fn meet(&self, target: &Target, expect: Expect) -> Result<Met, HttpError> {
        let open = self.attributes(target, expect);
        if target.secure {
            return open;
        }
        let ways = match &open {
            Ok(met) => encrypted_ways(target, &met.answer),
            Err(_) => vec![
                target.secured(target.port, &target.path),
                target.secured(HTTPS_PORT, &target.path),
            ],
        };
        for way in ways {
            match self.attributes(&way, expect) {
                Ok(met) if met.answer.ok() => return Ok(met),
                Err(HttpError::Key(key)) => return Err(HttpError::Key(key)),
                _ => {}
            }
        }
        open
    }

    /// Adding: local address, the person's yes, an IPP printer that answers.
    pub(crate) fn add(&self, client: &Client, app: String, target: &Target) -> AddOutcome {
        if let Err(outcome) = self.addresses(target) {
            return outcome;
        }
        let mut question = AskPrint {
            app_name: app,
            address: target.authority(),
            ..AskPrint::default()
        };
        if !person_says_yes(client, &question) {
            return AddOutcome::Declined;
        }
        let known = self.book.lock().ok().and_then(|b| b.known(target).cloned());
        let key = known.as_ref().and_then(|e| e.key);
        let mut met = self.meet(target, key.map_or(Expect::Any, Expect::Key));
        if let (Err(HttpError::Key(new)), Some(entry)) = (&met, &known) {
            // added before with another key: the person says whether it is still that printer
            question.printer = entry.printer.name.clone();
            question.connection = Connection::NewKey;
            if !person_says_yes(client, &question) {
                return AddOutcome::Declined;
            }
            met = self.meet(target, Expect::Key(*new));
        }
        let met = match met {
            Ok(met) if met.answer.ok() => met,
            Ok(_) | Err(HttpError::Answer(_)) => return AddOutcome::NotAPrinter,
            Err(_) => return AddOutcome::Unreachable,
        };
        if key.is_some() && met.key.is_none() {
            // it did encrypt: whoever answers in the clear now is not taken for it
            return AddOutcome::Unreachable;
        }
        let Some(printer) = describe(&met.target, &met.answer) else {
            return AddOutcome::NotAPrinter;
        };
        self.keep(printer, met.key)
    }

    fn keep(&self, printer: Printer, key: Option<Key>) -> AddOutcome {
        let Ok(mut book) = self.book.lock() else {
            return AddOutcome::Busy;
        };
        let mut changed = book.clone();
        match changed.add(printer, key) {
            Some(added) if changed.save(&self.dir) => {
                *book = changed;
                AddOutcome::Added(added)
            }
            Some(_) => AddOutcome::Busy,
            None => AddOutcome::Full,
        }
    }

    /// The person accepted `key` as the printer's: kept from now on.
    fn trust(&self, id: u32, key: Key) {
        if let Ok(mut book) = self.book.lock() {
            let mut changed = book.clone();
            if changed.trust(id, key) && changed.save(&self.dir) {
                *book = changed;
            }
        }
    }

    /// Printing: the person's yes, a local address, the job taken by the printer.
    pub(crate) fn print(
        &self,
        client: &Client,
        mut ask: AskPrint,
        job: &PrintJob,
        entry: &Entry,
        data: File,
    ) -> PrintOutcome {
        if !person_says_yes(client, &ask) {
            return PrintOutcome::Declined;
        }
        let Some(target) = address::parse(&entry.printer.address) else {
            return PrintOutcome::NoPrinter;
        };
        if self.addresses(&target).is_err() {
            return PrintOutcome::Unreachable;
        }
        let name = ask.document.clone().unwrap_or_default();
        let ticket = ticket(job, &entry.printer, &name, &Wishes::read(client));
        let Some(mut data) = begun(data) else {
            return PrintOutcome::BadJob;
        };
        let head = ipp::print_job(self.request_id(), &target.uri(), &ticket);
        let expect = entry.key.map_or(Expect::Any, Expect::Key);
        let mut sent = self.ask_printer(&target, expect, &head, Some(&mut data));
        if let Err(HttpError::Key(new)) = sent {
            // nothing was sent: the person says whether it is still that printer
            ask.connection = Connection::NewKey;
            if !person_says_yes(client, &ask) {
                return PrintOutcome::KeyChanged;
            }
            sent = self.ask_printer(&target, Expect::Key(new), &head, Some(&mut data));
            if !matches!(sent, Err(HttpError::Key(_))) {
                self.trust(entry.printer.id, new);
            }
        }
        let outcome = outcome(sent.map(|(answer, _)| answer));
        if matches!(outcome, PrintOutcome::Sent { .. }) {
            crate::store::used(&self.dir, entry.printer.id);
        }
        outcome
    }
}

/// What the job asks of `printer`: only what it can.
fn ticket<'a>(
    job: &'a PrintJob,
    printer: &Printer,
    name: &'a str,
    wishes: &Wishes,
) -> JobTicket<'a> {
    JobTicket {
        name,
        mime: match job.format {
            Format::Pdf => "application/pdf",
            Format::PwgRaster => "image/pwg-raster",
        },
        copies: job.copies,
        color: job.color && printer.color,
        duplex: job.duplex && printer.duplex && (printer.short_edge || !job.short_edge),
        short_edge: job.short_edge,
        ranges: &job.ranges,
        media: wishes.media,
        quality: wishes.quality,
    }
}

/// What came of a job.
fn outcome(sent: Result<Response, HttpError>) -> PrintOutcome {
    match sent {
        Ok(answer) if answer.ok() => PrintOutcome::Sent {
            job: answer
                .get("job-id")
                .and_then(|a| a.int())
                .and_then(|j| u32::try_from(j).ok())
                .unwrap_or(0),
        },
        Ok(_) | Err(HttpError::Answer(_)) => PrintOutcome::Refused,
        Err(HttpError::Document) => PrintOutcome::BadJob,
        Err(HttpError::Key(_)) => PrintOutcome::KeyChanged,
        Err(_) => PrintOutcome::Unreachable,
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
