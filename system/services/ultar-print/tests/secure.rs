//! The encrypted way to a printer (IPPS): taken wherever the printer has it; the key it showed
//! when it was added is the only one taken afterwards; another key ends the attempt before
//! anything is sent and is asked about; a printer that did encrypt is never used in the clear.

mod common;

use common::*;
use std::sync::atomic::Ordering;
use std::time::Duration;
use ultar_bus::messages::print::{
    AddOutcome, Connection, PrintJob, PrintOutcome, Printer, Printers, SheetBack,
};
use ultar_bus::Client;
use ultar_svckit::testkit::WAIT;

const DATA: &[u8] = b"%PDF-1.7\n... only for the printer ...\n%%EOF\n";

/// A rig whose person says yes, and the printer added there.
fn added(tag: &str, partner: &Partner) -> (Rig, Client, Printer) {
    let r = rig(tag);
    r.accept.store(true, Ordering::SeqCst);
    let pdf = r.world.client("app.pdf");
    let AddOutcome::Added(printer) = add(&pdf, &partner.address) else {
        panic!("added");
    };
    let question = r.asked.recv_timeout(WAIT).unwrap();
    assert_eq!(question.connection, Connection::Unknown);
    while partner.got.try_recv().is_ok() {}
    partner.ways.lock().unwrap().clear();
    (r, pdf, printer)
}

fn nothing_arrived(partner: &Partner) {
    let quiet = partner.got.recv_timeout(Duration::from_millis(300));
    assert!(quiet.is_err(), "the printer got something");
}

#[test]
fn a_printer_that_can_encrypt_is_only_used_encrypted() {
    let partner = Partner::start(Reach::Both);
    let (r, pdf, printer) = added("printd-ipps", &partner);
    assert!(printer.secure && printer.address.starts_with("ipps://127.0.0.1:"));
    assert!(printer.page_ranges && printer.sheet_back == SheetBack::Rotated);
    let part = PrintJob {
        ranges: vec![(1, 1), (3, 4)],
        ..job(printer.id)
    };
    assert_eq!(print(&pdf, &part, DATA), PrintOutcome::Sent { job: 7 });
    assert_eq!(
        r.asked.recv_timeout(WAIT).unwrap().connection,
        Connection::Encrypted
    );
    let (_, request, sent) = partner.got.recv_timeout(WAIT).unwrap();
    assert_eq!(sent, DATA);
    // encryption included it stays inside the service file's memory.max (16 MiB)
    let peak = r.daemon.peak_kib().unwrap();
    println!("ultar-printd: {peak} KiB at most");
    assert!(peak < 15 * 1024, "{peak} KiB");
    assert_eq!(request.get("page-ranges").unwrap().values.len(), 2);
    assert_eq!(*partner.ways.lock().unwrap(), [true], "encrypted");
    // ranges that are none reach nobody
    let wrong = PrintJob {
        ranges: vec![(3, 1)],
        ..job(printer.id)
    };
    assert_eq!(print(&pdf, &wrong, DATA), PrintOutcome::BadJob);
    nothing_arrived(&partner);
}

#[test]
fn a_printer_that_takes_nothing_in_the_clear_is_found_encrypted() {
    let partner = Partner::start(Reach::Encrypted);
    // as older printers: an RSA key
    *partner.shows.lock().unwrap() = certified("rsa", "rsa");
    let (_r, pdf, printer) = added("printd-tls-only", &partner);
    assert!(printer.secure);
    assert_eq!(
        print(&pdf, &job(printer.id), DATA),
        PrintOutcome::Sent { job: 7 }
    );
}

#[test]
fn a_printer_that_cannot_encrypt_is_named_as_such_in_every_question() {
    let partner = Partner::start(Reach::Open);
    let (r, pdf, printer) = added("printd-open", &partner);
    assert!(!printer.secure && printer.address.starts_with("ipp://"));
    print(&pdf, &job(printer.id), DATA);
    assert_eq!(
        r.asked.recv_timeout(WAIT).unwrap().connection,
        Connection::Open
    );
    // an address that says ipps:// is never used in the clear
    let secure = partner.address.replace("ipp://", "ipps://");
    assert_eq!(add(&pdf, &secure), AddOutcome::Unreachable);
}

#[test]
fn another_key_is_asked_about_and_nothing_is_sent_before_the_yes() {
    let partner = Partner::start(Reach::Both);
    let (r, pdf, printer) = added("printd-key", &partner);
    *partner.shows.lock().unwrap() = certified("other", "other");
    assert_eq!(
        print(&pdf, &job(printer.id), DATA),
        PrintOutcome::KeyChanged
    );
    let asked = [r.asked.recv_timeout(WAIT), r.asked.recv_timeout(WAIT)];
    let asked = asked.map(|q| q.unwrap());
    assert_eq!(asked[0].connection, Connection::Encrypted);
    assert_eq!(asked[1].connection, Connection::NewKey);
    assert_eq!(asked[1].printer, "Test Drucker");
    nothing_arrived(&partner);
    // the person says it is still that printer: the job goes, and the key is known now
    r.trust.store(true, Ordering::SeqCst);
    assert_eq!(
        print(&pdf, &job(printer.id), DATA),
        PrintOutcome::Sent { job: 7 }
    );
    assert_eq!(partner.got.recv_timeout(WAIT).unwrap().2, DATA);
    r.trust.store(false, Ordering::SeqCst);
    assert_eq!(
        print(&pdf, &job(printer.id), DATA),
        PrintOutcome::Sent { job: 7 }
    );
    // back to the first key: another one again
    *partner.shows.lock().unwrap() = certified("printer", "printer");
    assert_eq!(
        print(&pdf, &job(printer.id), DATA),
        PrintOutcome::KeyChanged
    );
}

#[test]
fn a_copied_certificate_without_its_key_is_no_printer() {
    let partner = Partner::start(Reach::Both);
    let (r, pdf, printer) = added("printd-copy", &partner);
    r.trust.store(true, Ordering::SeqCst);
    // the certificate is public; whoever shows it has to prove that the key is theirs
    *partner.shows.lock().unwrap() = certified("printer", "other");
    assert_eq!(
        print(&pdf, &job(printer.id), DATA),
        PrintOutcome::Unreachable
    );
    nothing_arrived(&partner);
}

#[test]
fn a_printer_that_did_encrypt_is_not_taken_in_the_clear() {
    let partner = Partner::start(Reach::Both);
    let (r, pdf, printer) = added("printd-down", &partner);
    *partner.reach.lock().unwrap() = Reach::Open;
    assert_eq!(
        print(&pdf, &job(printer.id), DATA),
        PrintOutcome::Unreachable
    );
    nothing_arrived(&partner);
    // adding it again does not get round that either
    assert_eq!(add(&pdf, &partner.address), AddOutcome::Unreachable);
    let kept = call(&pdf, &Printers).unwrap().printers;
    assert_eq!(kept, std::slice::from_ref(&printer));
    // with another key, adding it again asks as printing does
    *partner.reach.lock().unwrap() = Reach::Both;
    *partner.shows.lock().unwrap() = certified("other", "other");
    assert_eq!(add(&pdf, &partner.address), AddOutcome::Declined);
    while r
        .asked
        .try_recv()
        .is_ok_and(|q| q.connection != Connection::NewKey)
    {}
    r.trust.store(true, Ordering::SeqCst);
    assert_eq!(
        add(&pdf, &partner.address),
        AddOutcome::Added(printer.clone())
    );
    assert_eq!(
        print(&pdf, &job(printer.id), DATA),
        PrintOutcome::Sent { job: 7 }
    );
}
