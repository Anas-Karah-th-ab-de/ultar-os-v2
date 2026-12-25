//! The way to the print service: its calls, and a job's data through a pipe.

use std::io::{self, Write};
use std::os::fd::AsFd;
use std::time::Duration;
use ultar_bus::messages::print::{
    AddOutcome, AddPrinter, Discover, Found, PrintJob, PrintOutcome, Printer, Printers,
    PrintersReply, RemovePrinter,
};
use ultar_bus::messages::sysdialog::CALL_TIMEOUT_MS;
use ultar_bus::Client;

/// What writes a job's data.
pub type Feed = Box<dyn FnOnce(&mut dyn Write) -> io::Result<()> + Send>;

/// The print service: on the bus, a stand-in in tests.
pub trait PrintPort: Send + Sync {
    /// The printers the person added.
    fn printers(&self) -> Vec<Printer>;
    /// The same with what the dialog starts with (`printers.*` of the settings).
    fn listed(&self) -> PrintersReply {
        PrintersReply {
            printers: self.printers(),
            ..PrintersReply::default()
        }
    }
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

/// What became of a job the service answered with `reply` and whose data was `written` so. The
/// service only sees the data end: a document that could not be read to its end did not go out,
/// whatever it says. (It closes the pipe itself when the person says no.)
fn outcome(reply: PrintOutcome, written: io::Result<()>) -> PrintOutcome {
    let failed = written.is_err_and(|e| e.kind() != io::ErrorKind::BrokenPipe);
    match reply {
        PrintOutcome::Sent { .. } if failed => PrintOutcome::BadJob,
        reply => reply,
    }
}

impl PrintPort for BusPrinter {
    fn printers(&self) -> Vec<Printer> {
        self.listed().printers
    }

    fn listed(&self) -> PrintersReply {
        let wait = Duration::from_secs(5);
        self.0.call(&Printers, wait).unwrap_or_default()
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
            .name("print-data".into())
            .spawn(move || feed(&mut writer));
        let reply = self.0.call_with_fds(job, &[reader.as_fd()], JOB_WAIT);
        drop(reader);
        let written = writing.and_then(|w| w.join().unwrap_or_else(|_| Err(io::Error::other(""))));
        let reply = reply.map_or(PrintOutcome::Unreachable, |(r, _)| r.outcome);
        outcome(reply, written)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_whose_document_could_not_be_read_was_not_sent() {
        let sent = PrintOutcome::Sent { job: 7 };
        let with = |reply: &PrintOutcome, kind: io::ErrorKind| {
            let written: io::Result<()> = Err(kind.into());
            outcome(reply.clone(), written)
        };
        assert_eq!(outcome(sent.clone(), Ok(())), sent);
        // the stick with the file was pulled out; the printer got nothing, or a part
        for gone in [io::ErrorKind::NotFound, io::ErrorKind::InvalidData] {
            assert_eq!(with(&sent, gone), PrintOutcome::BadJob);
        }
        // who closed the pipe says why
        let closed = io::ErrorKind::BrokenPipe;
        assert_eq!(with(&sent, closed), sent);
        let no = PrintOutcome::Declined;
        assert_eq!(with(&no, closed), no);
    }
}
