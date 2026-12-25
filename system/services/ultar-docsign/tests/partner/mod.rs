//! A time stamp provider for the tests, with a throwaway authority of its own: it answers
//! requests (RFC 3161 over HTTP) as it should – or, told so, wrongly in one respect.
#![allow(dead_code)]

use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use ultar_docsign::der::{self, seq, tlv, Fields};
use ultar_docsign::{cert, tsp};

const CONTENT_TYPE: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x03];
const MESSAGE_DIGEST: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04];
const SIGNING_CERTIFICATE_V2: [u8; 11] = [
    0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x2f,
];
const SHA256: [u8; 9] = [0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
/// `id-ce-basicConstraints`, `id-ce-extKeyUsage`.
const BASIC_CONSTRAINTS: [u8; 3] = [0x55, 0x1d, 0x13];
const EXT_KEY_USAGE: [u8; 3] = [0x55, 0x1d, 0x25];
/// `id-kp-codeSigning`: another purpose.
const CODE_SIGNING: [u8; 8] = [0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x03];
const YEAR: u64 = 365 * 86_400;

/// What the provider does wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Nothing,
    /// The answer to another question: another number, another digest.
    OtherNumber,
    OtherDigest,
    /// The right names, but keys of somebody else.
    OtherAuthority,
    /// No fault: a new certificate of its own below the same authority; its own certificate
    /// comes alone.
    Renewed,
    Alone,
    /// Its certificate is meant for something else, for nothing in particular, or out of date.
    OtherPurpose,
    NoPurpose,
    OutOfDate,
    /// Signed by another key than its certificate's.
    Forged,
    /// The time was changed after signing.
    Changed,
    /// The signature names another certificate.
    OtherCertificate,
    /// "Rejected" (status 2).
    Refuses,
    /// Bytes after the answer.
    More,
    /// A web page instead of an answer; an error of the server.
    Page,
    ServerError,
}

fn key(of: u8) -> SigningKey {
    SigningKey::from_bytes(&[of; 32].into()).unwrap()
}

fn extension(oid: &[u8], value: Vec<u8>) -> Vec<u8> {
    let critical = tlv(der::BOOLEAN, &[0xff]);
    seq(&[der::oid(oid), critical, tlv(der::OCTET_STRING, &value)])
}

/// A certificate for `key` in the name `subject`, signed by `issuer`.
fn certificate(
    (subject, key): (&str, &VerifyingKey),
    (issuer, signer): (&str, &SigningKey),
    (from, to): (u64, u64),
    extension: Vec<u8>,
) -> Vec<u8> {
    let tbs = seq(&[
        tlv(0xa0, &der::unsigned(&[2])),
        der::unsigned(&[0x51, 7]),
        cert::ecdsa_sha256(),
        cert::name(issuer),
        seq(&[cert::time(from), cert::time(to)]),
        cert::name(subject),
        cert::spki(key),
        tlv(0xa3, &seq(&[extension])),
    ]);
    let signature: Signature = signer.sign(&tbs);
    let signature = der::bits(signature.to_der().as_bytes());
    seq(&[tbs, cert::ecdsa_sha256(), signature])
}

/// The certificate of the partner's authority.
pub fn authority(now: u64) -> Vec<u8> {
    authority_of(&key(3), now)
}

fn authority_of(key: &SigningKey, now: u64) -> Vec<u8> {
    let name = "Prueffpartner Stelle";
    let is_one = extension(&BASIC_CONSTRAINTS, seq(&[tlv(der::BOOLEAN, &[0xff])]));
    let time = (now - YEAR, now + YEAR);
    certificate((name, key.verifying_key()), (name, key), time, is_one)
}

fn attribute(oid: &[u8], value: Vec<u8>) -> Vec<u8> {
    seq(&[der::oid(oid), der::set_of(vec![value])])
}

/// The `TSTInfo` for the question's digest and number.
fn info(question: &[u8], fault: Fault, now: u64) -> Vec<u8> {
    let mut q = Fields::of(question, der::SEQUENCE).unwrap();
    q.next(der::INTEGER).unwrap();
    let mut imprint = q.whole(der::SEQUENCE).unwrap().to_vec();
    let mut number = q.whole(der::INTEGER).unwrap().to_vec();
    assert_eq!(
        q.next(der::BOOLEAN),
        Some(&[0xff][..]),
        "certificates wanted"
    );
    for (wrong, bytes) in [
        (Fault::OtherDigest, &mut imprint),
        (Fault::OtherNumber, &mut number),
    ] {
        if fault == wrong {
            *bytes.last_mut().unwrap() ^= 1;
        }
    }
    let short = cert::time(now);
    let time = [b"20", der::read(&short).unwrap().1].concat();
    seq(&[
        der::unsigned(&[1]),
        der::oid(&[0x2a, 0x03, 0x04, 0x01]),
        imprint,
        der::unsigned(&[0x10, 0x33]),
        tlv(der::GENERALIZED_TIME, &time),
        seq(&[der::unsigned(&[1])]),
        number,
    ])
}

/// The answer to `question` at the time `now`.
pub fn answer(question: &[u8], fault: Fault, now: u64) -> Vec<u8> {
    if fault == Fault::Refuses {
        return seq(&[seq(&[der::unsigned(&[2])])]);
    }
    let root = key(if fault == Fault::OtherAuthority { 5 } else { 3 });
    let own = key(if fault == Fault::Renewed { 8 } else { 4 });
    let purpose = match fault {
        Fault::OtherPurpose => CODE_SIGNING,
        _ => tsp::TIME_STAMPING,
    };
    let to = if fault == Fault::OutOfDate {
        now - 1
    } else {
        now + YEAR
    };
    let meant = match fault {
        Fault::NoPurpose => extension(&BASIC_CONSTRAINTS, seq(&[])),
        _ => extension(&EXT_KEY_USAGE, seq(&[der::oid(&purpose)])),
    };
    let certificate = certificate(
        ("Prueffpartner", own.verifying_key()),
        ("Prueffpartner Stelle", &root),
        (now - YEAR, to),
        meant,
    );
    let info = info(question, fault, now);
    let above = match fault {
        Fault::Alone => Vec::new(),
        _ => authority_of(&root, now),
    };
    let token = token(info, (&certificate, &above), own, fault);
    let mut out = seq(&[seq(&[der::unsigned(&[0])]), token]);
    if fault == Fault::More {
        out.push(0);
    }
    out
}

/// The CMS `ContentInfo` around `info`, signed by `own`, whose certificate is `certificate`;
/// that of the authority `above` comes along.
fn token(
    info: Vec<u8>,
    (certificate, above): (&[u8], &[u8]),
    own: SigningKey,
    fault: Fault,
) -> Vec<u8> {
    let mut named = Sha256::digest(certificate).to_vec();
    named[0] ^= u8::from(fault == Fault::OtherCertificate);
    let ess = seq(&[seq(&[seq(&[tlv(der::OCTET_STRING, &named)])])]);
    let attributes = der::set_of(vec![
        attribute(&CONTENT_TYPE, der::oid(&tsp::TST_INFO)),
        attribute(
            &MESSAGE_DIGEST,
            tlv(der::OCTET_STRING, &Sha256::digest(&info)),
        ),
        attribute(&SIGNING_CERTIFICATE_V2, ess),
    ]);
    let signer = if fault == Fault::Forged { key(6) } else { own };
    let signature: Signature = signer.sign(&attributes);
    let mut implicit = attributes;
    implicit[0] = 0xa0;
    let sha256 = seq(&[der::oid(&SHA256)]);
    let signer = seq(&[
        der::unsigned(&[1]),
        seq(&[
            cert::name("Prueffpartner Stelle"),
            der::unsigned(&[0x51, 7]),
        ]),
        sha256.clone(),
        implicit,
        cert::ecdsa_sha256(),
        tlv(der::OCTET_STRING, signature.to_der().as_bytes()),
    ]);
    let mut shown = info;
    if fault == Fault::Changed {
        // another minute
        let at = shown
            .windows(2)
            .position(|w| w == [der::GENERALIZED_TIME, 15]);
        shown[at.unwrap() + 2 + 11] ^= 1;
    }
    let content = tlv(0xa0, &tlv(der::OCTET_STRING, &shown));
    let data = seq(&[
        der::unsigned(&[3]),
        der::set_of(vec![sha256]),
        seq(&[der::oid(&tsp::TST_INFO), content]),
        tlv(0xa0, &[certificate, above].concat()),
        der::set_of(vec![signer]),
    ]);
    let signed_data = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
    seq(&[der::oid(&signed_data), tlv(0xa0, &data)])
}

/// The provider at an address of this machine.
pub struct Partner {
    pub url: String,
    pub fault: Arc<Mutex<Fault>>,
    /// The questions it got.
    pub asked: Arc<Mutex<Vec<Vec<u8>>>>,
}

pub fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.unwrap().as_secs()
}

impl Partner {
    pub fn start() -> Partner {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/tsr", listener.local_addr().unwrap());
        let fault = Arc::new(Mutex::new(Fault::Nothing));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (how, seen) = (fault.clone(), asked.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let question = body(&stream);
                seen.lock().unwrap().push(question.clone());
                let fault = *how.lock().unwrap();
                reply(stream, &question, fault);
            }
        });
        Partner { url, fault, asked }
    }
}

/// The body of a request of the kind a time stamp request has.
fn body(mut stream: &TcpStream) -> Vec<u8> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        stream.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap().to_ascii_lowercase();
    assert!(head.starts_with("post /tsr http/1.1"), "{head}");
    assert!(
        head.contains("content-type: application/timestamp-query"),
        "{head}"
    );
    let line = head
        .lines()
        .find_map(|l| l.strip_prefix("content-length: "));
    let mut body = vec![0u8; line.unwrap().trim().parse().unwrap()];
    stream.read_exact(&mut body).unwrap();
    body
}

fn reply(mut stream: TcpStream, question: &[u8], fault: Fault) {
    let (status, body) = match fault {
        Fault::ServerError => ("500 Broken", Vec::new()),
        Fault::Page => ("200 OK", b"<!doctype html><p>Hello</p>".to_vec()),
        _ => ("200 OK", answer(question, fault, now())),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/timestamp-reply\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&body);
}
