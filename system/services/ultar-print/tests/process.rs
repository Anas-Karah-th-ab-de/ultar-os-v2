//! The real `ultar-printd` behind the real broker and an IPP printer on this device (allowed
//! for the test only): a printer is added only after the person's yes and only in the local
//! network, a job goes to the printer only after the next yes, with its data as the app
//! handed it over, and only the PDF reader may ask.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::fd::AsFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;
use ultar_bus::messages::print::{
    AddOutcome, AddPrinter, AskPrint, Format, PrintAnswer, PrintJob, PrintJobReply, PrintOutcome,
    Printer, Printers, RemovePrinter,
};
use ultar_bus::{BusError, Call, Client, ErrorCode};
use ultar_print::ipp::{self, tag};
use ultar_svckit::testkit::{wait_until, Daemon, World, WAIT};

const POLICY: &str = r#"
[[rule]]
identity = "system.printd"
register = ["print"]
call = ["sysdialog.print"]

[[rule]]
identity = "system.sysdialog"
register = ["sysdialog"]

[[rule]]
identity = "app.pdf"
call = ["print.printers", "print.add", "print.remove", "print.print"]
pass_fd = ["print.print"]

[[rule]]
identity = "app.other"
call = []
"#;

const IDS: [&str; 4] = ["system.printd", "system.sysdialog", "app.pdf", "app.other"];

/// What the printer got: the operation, the request's attributes and the document.
type Got = (u16, ipp::Response, Vec<u8>);

/// A request's body, chunked or with a length.
fn body(r: &mut impl BufRead) -> Vec<u8> {
    let mut length = None;
    let mut chunked = false;
    loop {
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = Some(v.trim().parse::<usize>().unwrap());
        }
        chunked |= lower == "transfer-encoding: chunked";
    }
    let mut out = Vec::new();
    if !chunked {
        out.resize(length.unwrap_or(0), 0);
        r.read_exact(&mut out).unwrap();
        return out;
    }
    loop {
        let mut size = String::new();
        r.read_line(&mut size).unwrap();
        let n = usize::from_str_radix(size.trim(), 16).unwrap();
        let mut piece = vec![0; n + 2];
        r.read_exact(&mut piece).unwrap();
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&piece[..n]);
    }
}

fn answer(id: u32, attrs: &[(u8, &str, &[u8])]) -> Vec<u8> {
    let mut a = vec![1, 1, 0, 0];
    a.extend_from_slice(&id.to_be_bytes());
    a.push(tag::OPERATION);
    for (t, name, value) in [(tag::CHARSET, "attributes-charset", &b"utf-8"[..])]
        .iter()
        .chain(attrs)
    {
        a.push(*t);
        a.extend_from_slice(&(name.len() as u16).to_be_bytes());
        a.extend_from_slice(name.as_bytes());
        a.extend_from_slice(&(value.len() as u16).to_be_bytes());
        a.extend_from_slice(value);
    }
    a.push(tag::END);
    a
}

/// An IPP Everywhere printer on 127.0.0.1: answers what it takes and takes every job (job 7).
fn printer() -> (String, mpsc::Receiver<Got>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("ipp://{}/ipp/print", listener.local_addr().unwrap());
    let (tx, got) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut r = BufReader::new(&stream);
            let mut request_line = String::new();
            r.read_line(&mut request_line).unwrap();
            assert!(request_line.starts_with("POST /ipp/print HTTP/1.1"));
            let bytes = body(&mut r);
            let (request, data) = ipp::parse_with_rest(&bytes).unwrap();
            let op = request.status;
            let reply = if op == ipp::GET_PRINTER_ATTRIBUTES {
                answer(
                    request.id,
                    &[
                        (tag::NAME, "printer-info", b"Test Drucker"),
                        (tag::MIME, "document-format-supported", b"application/pdf"),
                        (tag::MIME, "", b"image/pwg-raster"),
                        (tag::BOOLEAN, "color-supported", &[0]),
                        (tag::KEYWORD, "sides-supported", b"two-sided-long-edge"),
                        (
                            tag::RESOLUTION,
                            "pwg-raster-document-resolution-supported",
                            &[0, 0, 1, 44, 0, 0, 1, 44, 3],
                        ),
                    ],
                )
            } else {
                answer(request.id, &[(tag::INTEGER, "job-id", &[0, 0, 0, 7])])
            };
            let _ = tx.send((op, request, data.to_vec()));
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\n\r\n",
                reply.len()
            );
            let mut w = &stream;
            let _ = w.write_all(head.as_bytes());
            let _ = w.write_all(&reply);
        }
    });
    (address, got)
}

struct Rig {
    world: World,
    _daemon: Daemon,
    asked: mpsc::Receiver<AskPrint>,
    accept: Arc<AtomicBool>,
}

fn rig(tag: &str) -> Rig {
    let world = World::new(tag, POLICY, &IDS);
    let accept = Arc::new(AtomicBool::new(false));
    let (tx, asked) = mpsc::channel();
    let answer = accept.clone();
    world.serve("system.sysdialog", "sysdialog", move |request| {
        if let Ok(question) = request.decode::<AskPrint>() {
            let _ = tx.send(question);
            let accept = answer.load(Ordering::SeqCst);
            let _ = request.reply(&PrintAnswer { accept });
        }
    });
    let dir = world.subdir("print");
    let daemon = world.spawn(
        env!("CARGO_BIN_EXE_ultar-printd"),
        "system.printd",
        &["--dir", dir.to_str().unwrap(), "--allow-loopback", "yes"],
    );
    Rig {
        world,
        _daemon: daemon,
        asked,
        accept,
    }
}

fn call<C: Call>(client: &Client, c: &C) -> Result<C::Reply, BusError> {
    let mut last = Err(BusError::Timeout);
    wait_until(WAIT, || {
        last = client.call(c, Duration::from_secs(70));
        !matches!(last, Err(BusError::Remote(ErrorCode::UnknownService)))
    });
    last
}

fn add(client: &Client, address: &str) -> AddOutcome {
    let add = AddPrinter {
        address: address.into(),
    };
    call(client, &add).unwrap().outcome
}

/// Prints `data` through a pipe, as the reader does.
fn print(client: &Client, job: &PrintJob, data: &'static [u8]) -> PrintOutcome {
    let (reader, mut writer) = std::io::pipe().unwrap();
    let feed = std::thread::spawn(move || {
        let _ = writer.write_all(data);
    });
    let reply: Result<(PrintJobReply, _), _> =
        client.call_with_fds(job, &[reader.as_fd()], Duration::from_secs(70));
    drop(reader);
    feed.join().unwrap();
    reply.unwrap().0.outcome
}

fn job(printer: u32) -> PrintJob {
    PrintJob {
        printer,
        document: "Brief.pdf".into(),
        format: Format::Pdf,
        pages: 2,
        copies: 2,
        color: true,
        duplex: true,
    }
}

/// Adding: refused addresses ask nobody; a "no" never reaches the printer; a "yes" asks the
/// printer what it takes and keeps it.
fn added_after_yes(r: &Rig, pdf: &Client, address: &str, got: &mpsc::Receiver<Got>) -> Printer {
    assert_eq!(add(pdf, "a b"), AddOutcome::BadAddress);
    assert_eq!(add(pdf, "8.8.8.8"), AddOutcome::NotLocal);
    assert!(r.asked.try_recv().is_err(), "nothing asked for those");
    assert_eq!(add(pdf, address), AddOutcome::Declined);
    let question = r.asked.recv_timeout(WAIT).unwrap();
    assert_eq!(
        (question.app_name.as_str(), question.document),
        ("app.pdf", None)
    );
    assert!(address.contains(&question.address));
    assert!(got.recv_timeout(Duration::from_millis(300)).is_err());
    r.accept.store(true, Ordering::SeqCst);
    let AddOutcome::Added(printer) = add(pdf, address) else {
        panic!("added");
    };
    let (op, _, _) = got.recv_timeout(WAIT).unwrap();
    assert_eq!(op, ipp::GET_PRINTER_ATTRIBUTES);
    assert_eq!(printer.name, "Test Drucker");
    assert_eq!(printer.formats, [Format::Pdf, Format::PwgRaster]);
    assert_eq!(
        (printer.color, printer.duplex, printer.resolutions.clone()),
        (false, true, vec![300])
    );
    assert_eq!(
        call(pdf, &Printers).unwrap().printers,
        std::slice::from_ref(&printer)
    );
    let _ = r.asked.recv_timeout(WAIT).unwrap();
    printer
}

/// A job: asked with everything the dialog shows, then sent as handed over, with its ticket.
fn printed_after_yes(r: &Rig, pdf: &Client, printer: &Printer, got: &mpsc::Receiver<Got>) {
    let data: &'static [u8] = b"%PDF-1.7\n... the document ...\n%%EOF\n";
    assert_eq!(
        print(pdf, &job(printer.id), data),
        PrintOutcome::Sent { job: 7 }
    );
    let question = r.asked.recv_timeout(WAIT).unwrap();
    assert_eq!(question.document.as_deref(), Some("Brief.pdf"));
    assert_eq!(
        (question.printer.as_str(), question.pages, question.copies),
        ("Test Drucker", 2, 2)
    );
    let (op, request, sent) = got.recv_timeout(WAIT).unwrap();
    assert_eq!(op, ipp::PRINT_JOB);
    assert_eq!(sent, data);
    let one = |name: &str| {
        request
            .get(name)
            .unwrap()
            .strings()
            .next()
            .unwrap()
            .to_owned()
    };
    assert_eq!(one("document-format"), "application/pdf");
    assert_eq!(one("job-name"), "Brief.pdf");
    assert_eq!(one("sides"), "two-sided-long-edge");
    assert_eq!(
        one("print-color-mode"),
        "monochrome",
        "the printer has no colour"
    );
    assert_eq!(one("requesting-user-name"), "ultar");
    assert_eq!(request.get("copies").unwrap().int(), Some(2));
}

#[test]
fn a_printer_is_added_and_used_only_after_the_persons_yes() {
    let r = rig("printd-yes");
    let (address, got) = printer();
    let pdf = r.world.client("app.pdf");
    let printer = added_after_yes(&r, &pdf, &address, &got);
    printed_after_yes(&r, &pdf, &printer, &got);
    let data: &'static [u8] = b"%PDF-1.7\n%%EOF\n";

    // No to the next job: nothing reaches the printer.
    r.accept.store(false, Ordering::SeqCst);
    assert_eq!(print(&pdf, &job(printer.id), data), PrintOutcome::Declined);
    assert!(got.recv_timeout(Duration::from_millis(300)).is_err());

    // Without data, with empty data, with too many copies, or to an unknown printer:
    // refused, and the printer is never called.
    r.accept.store(true, Ordering::SeqCst);
    let no_data = call(&pdf, &job(printer.id)).unwrap().outcome;
    assert_eq!(no_data, PrintOutcome::BadJob);
    assert_eq!(print(&pdf, &job(printer.id), b""), PrintOutcome::BadJob);
    let _ = r.asked.recv_timeout(WAIT).unwrap();
    assert!(got.recv_timeout(Duration::from_millis(300)).is_err());
    let many = PrintJob {
        copies: 500,
        ..job(printer.id)
    };
    assert_eq!(print(&pdf, &many, data), PrintOutcome::BadJob);
    assert_eq!(print(&pdf, &job(99), data), PrintOutcome::NoPrinter);

    let rest = call(&pdf, &RemovePrinter { id: printer.id }).unwrap();
    assert!(rest.printers.is_empty());
}

#[test]
fn other_apps_may_not_print_or_add_printers() {
    let r = rig("printd-others");
    let other = r.world.client("app.other");
    let pdf = r.world.client("app.pdf");
    assert!(call(&pdf, &Printers).unwrap().printers.is_empty());
    let refused = other.call(&Printers, Duration::from_secs(5));
    assert!(matches!(
        refused,
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
    let add = AddPrinter {
        address: "192.168.1.20".into(),
    };
    let refused = other.call(&add, Duration::from_secs(5));
    assert!(matches!(
        refused,
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
}
