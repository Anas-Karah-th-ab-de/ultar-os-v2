//! The real `ultar-docsignd` and `ultar-stampd` behind the real broker, with a time stamp
//! provider of the tests: the signature gets a stamp that was checked, or says that it has
//! none; without a provider nobody is asked, and one that leads to another authority than
//! before is not taken until the person enters it anew.

mod common;
mod partner;

use common::*;
use partner::{Fault, Partner};
use sha2::{Digest, Sha256};
use std::sync::atomic::Ordering;
use std::time::Duration;
use ultar_bus::messages::docsign::{
    ForgetProvider, SignOutcome, SignPdfReply, TimeStamp, MAX_SIGNATURE,
};
use ultar_bus::messages::timestamp::Stamp;
use ultar_bus::{BusError, Client, ErrorCode};
use ultar_docsign::der;

/// The rig with `address` entered and Anas in front, who says yes; the PDF reader.
fn signing(tag: &str, address: &str) -> (Rig, Client) {
    let r = rig_with(tag, Duration::ZERO, address);
    r.accept.store(true, Ordering::SeqCst);
    let pdf = r.world.client("app.pdf");
    front(&r.world, Some("anas"));
    someone_in_front(&pdf);
    (r, pdf)
}

fn made() -> TimeStamp {
    let by = "Prueffpartner".to_owned();
    TimeStamp::Made { by }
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
    let (r, pdf) = signing("docsignd-stamp", &partner.url);
    let reply = sign_reply(&pdf, &[0x42; 32]);
    assert_eq!(reply.time_stamp, made());
    assert_eq!(files(&r.keys), ["anas.sign", "anas.stamp"]);
    let signed = cms(&reply);
    assert!(signed.len() <= MAX_SIGNATURE);
    verified(signed, &[0x42; 32]);
    let parts = signer(signed);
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
    assert_eq!(again.time_stamp, made());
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
    let (r, pdf) = signing("docsignd-nostamp", &partner.url);
    for fault in [
        Fault::OtherNumber,
        Fault::OutOfDate,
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
    assert_eq!(files(&r.keys), ["anas.sign"], "nothing of it is kept");
    // only a time stamp request leaves the device, only to a web address, and only the signing
    // service may send one
    let docsignd = r.world.client("system.docsignd");
    let question = partner.asked.lock().unwrap()[0].clone();
    for (question, address) in [
        (b"GET / HTTP/1.1".to_vec(), partner.url.clone()),
        (question.clone(), partner.url.replace("http://", "file://")),
    ] {
        let refused = docsignd.call(&Stamp { question, address }, Duration::from_secs(5));
        let bad = matches!(refused, Err(BusError::Remote(ErrorCode::BadPayload)));
        assert!(bad, "{refused:?}");
    }
    let address = partner.url.clone();
    let refused = pdf.call(&Stamp { question, address }, Duration::from_secs(5));
    let denied = matches!(refused, Err(BusError::Remote(ErrorCode::PermissionDenied)));
    assert!(denied, "{refused:?}");
    assert_eq!(partner.asked.lock().unwrap().len(), 6);
}

#[test]
fn without_a_provider_nobody_is_asked_and_unreadable_settings_are_said() {
    let partner = Partner::start();
    let (r, pdf) = signing("docsignd-none", "");
    let sign = |address: Option<&str>| {
        *r.provider.lock().unwrap() = address.map(str::to_owned);
        let reply = sign_reply(&pdf, &[0x44; 32]);
        verified(cms(&reply), &[0x44; 32]);
        reply.time_stamp
    };
    assert_eq!(sign(Some("")), TimeStamp::None);
    assert_eq!(sign(Some("  ")), TimeStamp::None);
    // the settings do not answer: a provider may be entered, so this is said
    assert_eq!(sign(None), TimeStamp::Missing);
    assert_eq!(sign(Some("no address")), TimeStamp::Missing);
    assert!(partner.asked.lock().unwrap().is_empty());
    // what is known of the provider cannot be read: nobody is trusted instead
    std::fs::write(r.keys.join("anas.stamp"), "damaged").unwrap();
    assert_eq!(sign(Some(&partner.url)), TimeStamp::Missing);
    assert!(partner.asked.lock().unwrap().is_empty());
}

/// The authority of the first answer counts from then on: behind the same address nobody else
/// can take its place unseen. Entered anew, the provider is taken as it is now.
#[test]
fn another_authority_is_told_of_and_not_taken_until_the_provider_is_entered_anew() {
    let (partner, second) = (Partner::start(), Partner::start());
    let (r, pdf) = signing("docsignd-changed", &partner.url);
    let sign = |fault| {
        *partner.fault.lock().unwrap() = fault;
        let reply = sign_reply(&pdf, &[0x45; 32]);
        let stamped = signer(cms(&reply)).len() == 7;
        assert_eq!(stamped, reply.time_stamp == made(), "{fault:?}");
        reply.time_stamp
    };
    assert_eq!(sign(Fault::Nothing), made());
    assert_eq!(sign(Fault::Renewed), made(), "the same authority");
    for _ in 0..2 {
        assert_eq!(sign(Fault::OtherAuthority), TimeStamp::Changed);
    }
    assert_eq!(sign(Fault::Nothing), made(), "the one before still counts");
    // the Settings app says that the address was entered anew; the reader may not
    let settings = r.world.client("app.settings");
    let forget = |client: &Client| client.call(&ForgetProvider {}, Duration::from_secs(5));
    let denied = matches!(
        forget(&pdf),
        Err(BusError::Remote(ErrorCode::PermissionDenied))
    );
    assert!(denied && forget(&settings).unwrap().known);
    assert!(!forget(&settings).unwrap().known, "nothing is left");
    assert_eq!(sign(Fault::OtherAuthority), made());
    assert_eq!(sign(Fault::Nothing), TimeStamp::Changed);
    // another address is another provider
    *second.fault.lock().unwrap() = Fault::Nothing;
    *r.provider.lock().unwrap() = Some(second.url.clone());
    assert_eq!(sign(Fault::Nothing), made());
    // taken out and entered again: a new beginning as well
    *r.provider.lock().unwrap() = Some(String::new());
    assert_eq!(sign(Fault::Nothing), TimeStamp::None);
    assert_eq!(files(&r.keys), ["anas.sign"]);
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
