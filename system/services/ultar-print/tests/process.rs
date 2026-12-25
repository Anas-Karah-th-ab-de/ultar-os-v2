//! The real `ultar-printd` behind the real broker and an IPP printer on this device (allowed
//! for the test only): a printer is added only after the person's yes and only in the local
//! network, a job goes to the printer only after the next yes, with its data as the app
//! handed it over, and only the PDF reader may ask.

mod common;

use common::*;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;
use ultar_bus::messages::print::{
    AddOutcome, AddPrinter, Format, PrintDefaults, PrintJob, PrintOutcome, Printer, Printers,
    RemovePrinter,
};
use ultar_bus::messages::settings::{Get, GetReply, SettingValue};
use ultar_bus::{BusError, Client, ErrorCode};
use ultar_print::ipp;
use ultar_svckit::testkit::WAIT;

/// A printer that only takes jobs in the clear.
fn printer() -> (String, mpsc::Receiver<Got>) {
    let partner = Partner::start(Reach::Open);
    (partner.address, partner.got)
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

/// What the person set for printing (`printers.*`): the dialog starts with it, the printer hears
/// the paper and the quality, and without a name the printer used last comes first.
#[test]
fn the_persons_wishes_reach_the_dialog_and_the_printer() {
    let r = rig("printd-wishes");
    r.world.serve("system.settingsd", "settings", |q| {
        let _ = q.respond::<Get>(|get| {
            let text = |t: &str| Some(SettingValue::Text(t.into()));
            let value = match get.key.as_str() {
                "printers.default" => text(""),
                "printers.duplex" => text("long_edge"),
                "printers.greyscale" => Some(SettingValue::Flag(true)),
                "printers.paper" => text("letter"),
                "printers.quality" => text("high"),
                _ => None,
            };
            Ok(GetReply { value })
        });
    });
    let (address, got) = printer();
    let pdf = r.world.client("app.pdf");
    let added = added_after_yes(&r, &pdf, &address, &got);
    let wanted = PrintDefaults {
        printer: None,
        duplex: true,
        short_edge: false,
        greyscale: true,
    };
    assert_eq!(call(&pdf, &Printers).unwrap().defaults, wanted);
    let sent = print(&pdf, &job(added.id), b"%PDF-1.7\n%%EOF\n");
    assert_eq!(sent, PrintOutcome::Sent { job: 7 });
    let (_, request, _) = got.recv_timeout(WAIT).unwrap();
    let media = request.get("media").unwrap();
    assert_eq!(media.strings().next(), Some("na_letter_8.5x11in"));
    assert_eq!(
        request.get("print-quality").unwrap().values[0].1,
        [0, 0, 0, 5]
    );
    let now = call(&pdf, &Printers).unwrap().defaults;
    assert_eq!(now.printer, Some(added.id), "the one used last");
}
