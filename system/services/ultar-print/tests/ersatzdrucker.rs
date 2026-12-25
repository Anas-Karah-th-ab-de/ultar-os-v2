//! `tools/druck/ersatzdrucker.py`, the printer that is only a program (for the check on the
//! device where no printer stands in the house, OFFEN-PLAN 11.20), against the real
//! `ultar-printd`: it is added, gets a PDF and a raster encrypted with the whole ticket, says
//! what it got, and shows another key when it is told to.

mod common;

use common::*;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use ultar_bus::messages::print::{AddOutcome, Connection, Format, PrintJob, PrintOutcome};
use ultar_bus::Client;
use ultar_svckit::testkit::WAIT;

const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n";

/// The program, running; its lines as they come.
struct Printer {
    child: Child,
    lines: mpsc::Receiver<String>,
    address: String,
}

impl Printer {
    fn start(dir: &Path, port: &str, more: &[&str]) -> Printer {
        let script = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../tools/druck/ersatzdrucker.py"
        );
        let mut child = Command::new("python3")
            .arg(script)
            .args(["--adresse", "127.0.0.1", "--nicht-melden", "--port", port])
            .arg("--ordner")
            .arg(dir)
            .args(more)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tell, lines) = mpsc::channel();
        let out = BufReader::new(child.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = tell.send(line);
            }
        });
        let mut printer = Printer {
            child,
            lines,
            address: String::new(),
        };
        let ready = printer.says("bereit, Adresse ");
        let address = ready.split("Adresse ").nth(1).unwrap();
        printer.address = address.split(' ').next().unwrap().to_owned();
        printer
    }

    /// Its next line with `what` in it.
    fn says(&self, what: &str) -> String {
        loop {
            let line = self.lines.recv_timeout(WAIT);
            let line = line.unwrap_or_else(|_| panic!("it never said: {what}"));
            if line.contains(what) {
                return line;
            }
        }
    }
}

impl Drop for Printer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A PWG raster (PWG 5102.4) of `pages` grey pages, 16 by 4 points: one line, four times.
fn raster(pages: usize) -> Vec<u8> {
    let mut page = vec![0; 1796];
    for (at, value) in [(372, 16u32), (376, 4), (384, 8), (388, 8), (392, 16)] {
        page[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }
    // the line comes four times: eight black points, then eight of their own
    page.extend_from_slice(&[3, 7, 0, 249, 1, 2, 3, 4, 5, 6, 7, 8]);
    [b"RaS2".to_vec(), page.repeat(pages)].concat()
}

/// A folder of this test, empty.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Adds the printer, which says what it can; its number.
fn added(pdf: &Client, printer: &Printer) -> u32 {
    let AddOutcome::Added(added) = add(pdf, &printer.address) else {
        panic!("added");
    };
    assert!(added.secure && added.color && added.duplex && added.short_edge);
    assert_eq!(
        (added.name.as_str(), added.resolutions),
        ("Ersatzdrucker Ultar", vec![300])
    );
    assert_eq!(added.formats, [Format::Pdf, Format::PwgRaster]);
    added.id
}

#[test]
fn the_printer_that_is_a_program_takes_jobs_and_says_what_it_got() {
    let dir = folder("ersatzdrucker");
    let printer = Printer::start(&dir, "0", &[]);
    let r = rig("printd-ersatz");
    r.accept.store(true, Ordering::SeqCst);
    let pdf = r.world.client("app.pdf");
    let job = PrintJob {
        ranges: vec![(1, 1)],
        color: false,
        ..job(added(&pdf, &printer))
    };
    assert_eq!(print(&pdf, &job, PDF), PrintOutcome::Sent { job: 1 });
    let got = printer.says("Auftrag 1 ");
    for part in [
        "Auftrag 1 OK – „Brief.pdf“, application/pdf, 35 Byte; verschlüsselt, 2 Exemplare",
        "Seiten 1-1, two-sided-long-edge, monochrome, iso_a4_210x297mm",
    ] {
        assert!(got.contains(part), "{got}");
    }
    assert_eq!(std::fs::read(dir.join("auftrag-1.pdf")).unwrap(), PDF);

    let drawn = PrintJob {
        format: Format::PwgRaster,
        ranges: Vec::new(),
        ..job.clone()
    };
    let data: &'static [u8] = raster(2).leak();
    assert_eq!(print(&pdf, &drawn, data), PrintOutcome::Sent { job: 2 });
    let got = printer.says("Auftrag 2 ");
    assert!(
        got.contains("Auftrag 2 OK") && got.contains("2 Seiten zu 16x4"),
        "{got}"
    );
    let page = std::fs::read(dir.join("auftrag-2-seite-2.png")).unwrap();
    assert!(page.starts_with(b"\x89PNG\r\n\x1a\n"));
    // half a raster is no page
    let half: &'static [u8] = &data[..1900];
    assert_eq!(print(&pdf, &drawn, half), PrintOutcome::Sent { job: 3 });
    printer.says("Auftrag 3 FEHLER");

    // the same address, another key: asked about before anything arrives
    let port = printer.address.rsplit(':').next().unwrap().to_owned();
    drop(printer);
    while r.asked.try_recv().is_ok() {}
    let other = Printer::start(&dir, &port, &["--anderer-schluessel", "--auftraege", "1"]);
    assert_eq!(print(&pdf, &job, PDF), PrintOutcome::KeyChanged);
    let asked = |c: Connection| r.asked.recv_timeout(WAIT).unwrap().connection == c;
    assert!(asked(Connection::Encrypted) && asked(Connection::NewKey));
    r.trust.store(true, Ordering::SeqCst);
    assert_eq!(print(&pdf, &job, PDF), PrintOutcome::Sent { job: 1 });
    other.says("Auftrag 1 OK");
    other.says("ENDE, 1 Aufträge, 0 FEHLER");
    drop(other);
    let _ = std::fs::remove_dir_all(dir);
}
