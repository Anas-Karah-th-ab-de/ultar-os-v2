//! The real `ultar-docsignd` behind the real broker: nothing is signed without the person's
//! yes in the system dialog, the key is made at the first yes and kept, the signature is a
//! valid CMS over the digest in the person's name, and only the PDF reader may ask.

mod common;

use common::*;
use std::sync::atomic::Ordering;
use std::time::Duration;
use ultar_bus::messages::docsign::{SignOutcome, SignPdf};
use ultar_bus::{BusError, ErrorCode};
use ultar_svckit::testkit::{wait_until, WAIT};

#[test]
fn nothing_is_signed_without_the_yes_and_the_yes_signs_in_the_persons_name() {
    let r = rig("docsignd-yes", Duration::ZERO);
    let pdf = r.world.client("app.pdf");
    assert_eq!(
        sign(&pdf, &[1; 32]),
        SignOutcome::NoPerson,
        "nobody in front"
    );
    front(&r.world, Some("anas"));
    someone_in_front(&pdf);

    // The person says no: nothing signed, no key made.
    assert_eq!(sign(&pdf, &[1; 32]), SignOutcome::Declined);
    let question = r.asked.recv_timeout(WAIT).unwrap();
    assert_eq!(
        question.app_name, "app.pdf",
        "the app as the broker knows it"
    );
    assert_eq!(question.document, "Vertrag.pdf");
    assert_eq!(question.signer, "Anas Kara");
    assert!(files(&r.keys).is_empty());

    // Yes: a signature over the digest, by a key whose certificate carries the name.
    r.accept.store(true, Ordering::SeqCst);
    let digest = [0x42; 32];
    let SignOutcome::Signed(first) = sign(&pdf, &digest) else {
        panic!("signed");
    };
    let cert_first = verified(&first, &digest);
    assert!(cert_first.windows(9).any(|w| w == b"Anas Kara"));
    assert_eq!(files(&r.keys), ["anas.sign"]);

    // The next signature uses the same key and asks again; other apps get nothing.
    let SignOutcome::Signed(second) = sign(&pdf, &[0x43; 32]) else {
        panic!("signed again");
    };
    assert_eq!(verified(&second, &[0x43; 32]), cert_first);
    assert_eq!(r.asked.try_iter().count(), 2, "one question per signature");
    let other = r.world.client("app.other");
    let refused = other.call(
        &SignPdf {
            digest: vec![0; 32],
            document: String::new(),
        },
        Duration::from_secs(5),
    );
    assert!(matches!(
        refused,
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    ));
}

#[test]
fn one_signature_at_a_time_and_a_yes_after_a_switch_signs_nothing() {
    let r = rig("docsignd-switch", Duration::from_millis(1500));
    r.accept.store(true, Ordering::SeqCst);
    front(&r.world, Some("anas"));
    someone_in_front(&r.world.client("app.pdf"));

    let first = std::thread::spawn({
        let pdf = r.world.client("app.pdf");
        move || sign(&pdf, &[7; 32])
    });
    let _ = r.asked.recv_timeout(WAIT).unwrap();
    // While the dialog is open: a second request waits for nothing, and the person changes.
    let pdf = r.world.client("app.pdf");
    assert_eq!(sign(&pdf, &[8; 32]), SignOutcome::Busy);
    front(&r.world, Some("lina"));
    assert_eq!(first.join().unwrap(), SignOutcome::Declined);
    assert!(files(&r.keys).is_empty(), "no key made for anybody");
}

/// Nobody can sign in the name of a removed account: its key is deleted, and what was known of
/// its provider of time stamps (OFFEN-PLAN 1.6).
#[test]
fn the_key_of_a_removed_account_is_deleted() {
    let rig = rig("docsign-removed", Duration::ZERO);
    for name in ["anas.sign", "anas.stamp", "leila.sign", "leila.stamp"] {
        std::fs::write(rig.keys.join(name), "x").unwrap();
    }
    rig.world.accounts_removed(&["leila"]);
    let left = ["anas.sign", "anas.stamp"];
    assert!(wait_until(WAIT, || files(&rig.keys) == left));
}
