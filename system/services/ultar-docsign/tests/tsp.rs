//! The judgement of a time stamp provider's answer: only the right answer to the very question
//! counts – against a partner of the tests that errs in one respect at a time, and against an
//! answer made by OpenSSL (RSA, with an intermediate certificate).

mod partner;

use partner::{answer, authority, now, Fault};
use ultar_docsign::{cert, der};
use ultar_docsign::tsp::{judge, question, NoStamp, Trust};

const IMPRINT: [u8; 32] = [0x42; 32];
const NONCE: [u8; 16] = [0x81, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

#[test]
fn only_the_right_answer_to_this_question_is_a_time_stamp() {
    let now = now();
    let trust = Trust::new(authority(now)).expect("a certificate");
    let q = question(&IMPRINT, &NONCE);
    let judged = |fault| {
        let answer = answer(&q, fault, now);
        let judged = judge(&answer, (&IMPRINT, &NONCE), Some(&trust), now);
        judged.map(|stamp| stamp.token.to_vec())
    };
    let token = judged(Fault::Nothing).expect("a time stamp");
    assert_eq!(der::read(&token).map(|t| t.0), Some(der::SEQUENCE));
    for (fault, why) in [
        (Fault::OtherNumber, NoStamp::OtherQuestion),
        (Fault::OtherDigest, NoStamp::OtherQuestion),
        (Fault::OtherAuthority, NoStamp::NotTrusted),
        (Fault::OtherPurpose, NoStamp::NotTrusted),
        (Fault::NoPurpose, NoStamp::NotTrusted),
        (Fault::OutOfDate, NoStamp::NotTrusted),
        (Fault::Forged, NoStamp::NotSigned),
        (Fault::Changed, NoStamp::NotSigned),
        (Fault::OtherCertificate, NoStamp::NotSigned),
        (Fault::Refuses, NoStamp::Refused),
        (Fault::More, NoStamp::Unreadable),
    ] {
        assert_eq!(judged(fault), Err(why), "{fault:?}");
    }
}

#[test]
fn a_cut_or_changed_answer_never_counts_and_never_panics() {
    let now = now();
    let trust = Trust::new(authority(now)).expect("a certificate");
    let good = answer(&question(&IMPRINT, &NONCE), Fault::Alone, now);
    let counts = |a: &[u8]| judge(a, (&IMPRINT, &NONCE), Some(&trust), now).is_ok();
    assert!(counts(&good));
    for cut in 0..good.len() {
        assert!(!counts(&good[..cut]), "cut at {cut}");
    }
    // a changed byte: either it is noticed, or it lies where nothing depends on it (the
    // version numbers, who signed, the names of algorithms that were not needed)
    let changed = (0..good.len()).filter(|&i| {
        let mut bad = good.clone();
        bad[i] ^= 0x01;
        counts(&bad)
    });
    let free = changed.count();
    assert!(
        free * 8 < good.len(),
        "{free} of {} bytes are free",
        good.len()
    );
    assert!(Trust::new(Vec::new()).is_none() && Trust::new(vec![0x30, 0]).is_none());
}

/// Of a provider nobody knows yet the first answer says which authority vouches for it: the
/// highest it sent along, or its own certificate. Everything else has to be in order as ever.
#[test]
fn the_first_answer_names_the_authority_that_counts_from_then_on() {
    let now = now();
    let q = question(&IMPRINT, &NONCE);
    let judged = |fault, trust: Option<&Trust>| {
        let answer = answer(&q, fault, now);
        let judged = judge(&answer, (&IMPRINT, &NONCE), trust, now);
        judged.map(|stamp| (stamp.by, stamp.authority))
    };
    let (by, first) = judged(Fault::Nothing, None).ok().expect("a time stamp");
    assert_eq!(by, "Prueffpartner");
    assert!(
        first.certificate() == authority(now),
        "not the provider's own"
    );
    // a new certificate below the same authority is no other provider
    assert!(judged(Fault::Renewed, Some(&first)).is_ok());
    assert!(judged(Fault::Alone, Some(&first)).is_ok());
    let other = judged(Fault::OtherAuthority, Some(&first));
    assert_eq!(other.err(), Some(NoStamp::NotTrusted));
    // a provider that sends nothing but its own certificate is known by that
    let (_, own) = judged(Fault::Alone, None).ok().expect("a time stamp");
    assert!(own.certificate() != authority(now));
    assert!(judged(Fault::Nothing, Some(&own)).is_ok());
    let renewed = judged(Fault::Renewed, Some(&own));
    assert_eq!(renewed.err(), Some(NoStamp::NotTrusted));
    for (fault, why) in [
        (Fault::OtherNumber, NoStamp::OtherQuestion),
        (Fault::OtherPurpose, NoStamp::NotTrusted),
        (Fault::NoPurpose, NoStamp::NotTrusted),
        (Fault::OutOfDate, NoStamp::NotTrusted),
        (Fault::Forged, NoStamp::NotSigned),
        (Fault::Refuses, NoStamp::Refused),
    ] {
        assert_eq!(judged(fault, None).err(), Some(why), "{fault:?}");
    }
}

/// Made on 25.12.2026 with OpenSSL 3.0.13 (`openssl ts -reply`), all keys thrown away: a root
/// (RSA 3072), an authority below it, a time stamp certificate (RSA 2048).
#[test]
fn an_answer_of_openssl_is_understood() {
    let root = include_bytes!("fixtures/openssl-root.der").to_vec();
    let answer = include_bytes!("fixtures/openssl-answer.der");
    let at = 1_798_160_400;
    let trust = Trust::new(root).expect("a certificate");
    let stamp = judge(answer, (&IMPRINT, &NONCE), Some(&trust), at);
    let by = stamp.map(|stamp| stamp.by);
    assert_eq!(by.as_deref(), Ok("Wegwerf Zeitstempel"));
    // it sends the authority below the root: that one is known from then on
    let first = judge(answer, (&IMPRINT, &NONCE), None, at).ok().unwrap();
    let below = cert::holder(first.authority.certificate());
    assert_eq!(below.as_deref(), Some("Wegwerf Stelle"));
    let mut other = IMPRINT;
    other[0] ^= 1;
    let no = judge(answer, (&other, &NONCE), Some(&trust), at);
    assert_eq!(no.err(), Some(NoStamp::OtherQuestion));
    // twenty years later its certificate is out of date
    let late = at + 20 * 365 * 86_400;
    let late = judge(answer, (&IMPRINT, &NONCE), Some(&trust), late);
    assert_eq!(late.err(), Some(NoStamp::NotTrusted));
}
