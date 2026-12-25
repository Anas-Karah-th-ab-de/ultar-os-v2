//! The real `ultar-docsignd` and `ultar-stampd` behind the real broker, with a time stamp
//! provider of the tests: the signature gets a stamp that was checked, or says that it has
//! none; without a provider nobody is asked.

mod common;
mod partner;

use common::*;
use partner::{authority, now, Fault, Partner};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;
use ultar_bus::messages::docsign::{SignOutcome, SignPdfReply, TimeStamp, MAX_SIGNATURE};
use ultar_bus::messages::timestamp::Stamp;
use ultar_bus::{BusError, ErrorCode};
use ultar_docsign::der;

/// The provider's file and its authority's certificate in a folder of their own.
fn entered(tag: &str, partner: &Partner, authority: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-stamp-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ca = dir.join("stelle.der");
    std::fs::write(&ca, authority).unwrap();
    let file = dir.join("timestamp.toml");
    let text = format!(
        "url = \"{}\"\nauthority = \"{}\"\n",
        partner.url,
        ca.display()
    );
    std::fs::write(&file, text).unwrap();
    file
}

fn cms(reply: &SignPdfReply) -> &[u8] {
    match &reply.outcome {
        SignOutcome::Signed(cms) => cms,
        other => panic!("{other:?}"),
    }
}

/// The signer's part of a CMS: its elements.
fn signer(cms: &[u8]) -> Vec<&[u8]> {
    let data = inside(inside(inside(cms)[1])[0]);
    inside(inside(data[4])[0])
}

#[test]
fn a_signature_gets_a_time_stamp_that_was_checked() {
    let partner = Partner::start();
    let file = entered("good", &partner, &authority(now()));
    let r = rig_with("docsignd-stamp", Duration::ZERO, Some(&file));
    r.accept.store(true, Ordering::SeqCst);
    let pdf = r.world.client("app.pdf");
    front(&r.world, Some("anas"));
    someone_in_front(&pdf);
    let reply = sign_reply(&pdf, &[0x42; 32]);
    assert_eq!(reply.time_stamp, TimeStamp::Made);
    let made = cms(&reply);
    assert!(made.len() <= MAX_SIGNATURE);
    verified(made, &[0x42; 32]);
    let parts = signer(made);
    assert_eq!(
        (parts.len(), parts[6][0]),
        (7, 0xa1),
        "beside the signature"
    );
    // the provider saw the digest of the signature and nothing else of it
    let asked = partner.asked.lock().unwrap().clone();
    let imprint = Sha256::digest(der::read(parts[5]).unwrap().1);
    assert_eq!(asked.len(), 1);
    assert!(asked[0].windows(32).any(|w| w == &imprint[..]));
    assert!(
        !asked[0].windows(32).any(|w| w == [0x42; 32]),
        "not the document's"
    );
    // the next one follows at once and asks with another number
    let again = sign_reply(&pdf, &[0x42; 32]);
    assert_eq!(again.time_stamp, TimeStamp::Made);
    assert_ne!(partner.asked.lock().unwrap()[1], asked[0]);
    // both stay inside the memory.max of their service files (16 MiB)
    for daemon in &r.daemons {
        let peak = daemon.peak_kib().unwrap();
        println!("{peak} KiB at most");
        assert!(peak < 15 * 1024, "{peak} KiB");
    }
}

#[test]
fn a_wrong_answer_leaves_the_signature_without_a_time_stamp() {
    let partner = Partner::start();
    let file = entered("bad", &partner, &authority(now()));
    let r = rig_with("docsignd-nostamp", Duration::ZERO, Some(&file));
    r.accept.store(true, Ordering::SeqCst);
    let pdf = r.world.client("app.pdf");
    front(&r.world, Some("anas"));
    someone_in_front(&pdf);
    for fault in [
        Fault::OtherNumber,
        Fault::OtherAuthority,
        Fault::Forged,
        Fault::Refuses,
        Fault::Page,
        Fault::ServerError,
    ] {
        *partner.fault.lock().unwrap() = fault;
        let reply = sign_reply(&pdf, &[0x43; 32]);
        assert_eq!(reply.time_stamp, TimeStamp::Missing, "{fault:?}");
        verified(cms(&reply), &[0x43; 32]);
        assert_eq!(signer(cms(&reply)).len(), 6, "{fault:?}");
    }
    assert_eq!(partner.asked.lock().unwrap().len(), 6);
    // only a time stamp request leaves the device, and only the signing service may send one
    let docsignd = r.world.client("system.docsignd");
    let question = b"GET / HTTP/1.1".to_vec();
    let refused = docsignd.call(&Stamp { question }, Duration::from_secs(5));
    let bad = matches!(refused, Err(BusError::Remote(ErrorCode::BadPayload)));
    assert!(bad, "{refused:?}");
    let question = partner.asked.lock().unwrap()[0].clone();
    let refused = pdf.call(&Stamp { question }, Duration::from_secs(5));
    let denied = matches!(refused, Err(BusError::Remote(ErrorCode::PermissionDenied)));
    assert!(denied, "{refused:?}");
    assert_eq!(partner.asked.lock().unwrap().len(), 6);
}

#[test]
fn without_a_provider_or_its_authority_nobody_is_asked() {
    let partner = Partner::start();
    let delivered = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../rootfs/etc/ultar/timestamp.toml"
    ));
    let damaged = entered("damaged", &partner, b"no certificate");
    for (tag, file, state) in [
        ("docsignd-none", &delivered, TimeStamp::None),
        ("docsignd-damaged", &damaged, TimeStamp::Missing),
    ] {
        let r = rig_with(tag, Duration::ZERO, Some(file));
        r.accept.store(true, Ordering::SeqCst);
        let pdf = r.world.client("app.pdf");
        front(&r.world, Some("anas"));
        someone_in_front(&pdf);
        let reply = sign_reply(&pdf, &[0x44; 32]);
        assert_eq!(reply.time_stamp, state, "{tag}");
        verified(cms(&reply), &[0x44; 32]);
    }
    assert!(partner.asked.lock().unwrap().is_empty());
}

#[test]
fn one_signature_follows_the_other_without_a_pause() {
    let r = rig("docsignd-row", Duration::ZERO);
    r.accept.store(true, Ordering::SeqCst);
    let pdf = r.world.client("app.pdf");
    front(&r.world, Some("anas"));
    someone_in_front(&pdf);
    for i in 0..40 {
        let outcome = sign(&pdf, &[i; 32]);
        assert!(
            matches!(outcome, SignOutcome::Signed(_)),
            "{i}: {outcome:?}"
        );
    }
}
