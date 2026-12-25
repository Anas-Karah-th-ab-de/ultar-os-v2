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
