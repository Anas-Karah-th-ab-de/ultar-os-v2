//! Time stamps (RFC 3161): the question for a stamp of a signature, and the judgement of the
//! answer. The provider signs the digest it was asked about together with its time; from then
//! on anyone can see that the signature existed at that moment, even after the person's key or
//! certificate has lost its worth.
//!
//! The question goes over a way nobody vouches for (another service, a foreign network), so
//! only the answer itself counts ([`judge`]): it has to be about this very question (digest
//! and random number), signed by a certificate that is meant for time stamps. The person enters
//! only the provider's address; the authority its first answer leads to is kept, and every later
//! answer has to lead there as well ([`Trust`]). Anything else is no time stamp. The
//! verification is done by webpki with the algorithms of Graviola (RSA, ECDSA P-256 and
//! P-384, Ed25519; SHA-256 to SHA-512), pure Rust.

use crate::cert;
use crate::cms::{CONTENT_TYPE, MESSAGE_DIGEST, SHA256, SIGNED_DATA, SIGNING_CERTIFICATE_V2};
use crate::der::{self, seq, tlv, Fields};
use rustls_graviola::default_provider;
use rustls_pki_types::{CertificateDer, SignatureVerificationAlgorithm, UnixTime};
use sha2::{Digest, Sha256, Sha384, Sha512};
use webpki::{anchor_from_trusted_cert, EndEntityCert, KeyUsage};

/// `id-ct-TSTInfo` (1.2.840.113549.1.9.16.1.4).
pub const TST_INFO: [u8; 11] = [
    0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x01, 0x04,
];
/// `id-aa-signingCertificate` (1.2.840.113549.1.9.16.2.12).
const SIGNING_CERTIFICATE: [u8; 11] = [
    0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x0c,
];
/// `id-sha384`, `id-sha512` (2.16.840.1.101.3.4.2.2 and .3).
const SHA384: [u8; 9] = [0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02];
const SHA512: [u8; 9] = [0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03];
/// `id-kp-timeStamping` (1.3.6.1.5.5.7.3.8).
pub const TIME_STAMPING: [u8; 8] = [0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x08];
/// `id-ce-extKeyUsage` (2.5.29.37).
const EXT_KEY_USAGE: [u8; 3] = [0x55, 0x1d, 0x25];
/// Length of the random number of a question.
pub const NONCE_LEN: usize = 16;
/// Most certificates an answer may bring along.
const MAX_CERTIFICATES: usize = 8;

/// Why an answer is no time stamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoStamp {
    /// The provider refused.
    Refused,
    /// The answer is not built as RFC 3161 says.
    Unreadable,
    /// It is about another question.
    OtherQuestion,
    /// Its signature does not fit.
    NotSigned,
    /// Its certificate does not lead to the authority known, is out of date or is not meant
    /// for time stamps.
    NotTrusted,
}

/// A time stamp that counts.
pub struct Stamped<'a> {
    /// The time stamp token (a CMS `ContentInfo`).
    pub token: &'a [u8],
    /// Who made it, as its certificate says.
    pub by: String,
    /// The authority that vouches for it.
    pub authority: Trust,
}

/// The authority the provider's certificates have to lead to: one certificate (DER) – the
/// provider's own when it sends no other.
#[derive(Clone, PartialEq, Eq)]
pub struct Trust(Vec<u8>);

impl Trust {
    /// `None` when `certificate` is none.
    pub fn new(certificate: Vec<u8>) -> Option<Trust> {
        let usable = anchor_from_trusted_cert(&CertificateDer::from(&certificate[..])).is_ok();
        usable.then_some(Trust(certificate))
    }

    /// The certificate (DER).
    pub fn certificate(&self) -> &[u8] {
        &self.0
    }
}

/// The `TimeStampReq` (DER) for `imprint` (SHA-256) with the random number `nonce`; the
/// provider is to send its certificates along.
pub fn question(imprint: &[u8; 32], nonce: &[u8; NONCE_LEN]) -> Vec<u8> {
    // with parameters NULL, as the common programs write it and every provider reads it
    let sha256 = seq(&[der::oid(&SHA256), tlv(der::NULL, &[])]);
    seq(&[
        der::unsigned(&[1]),
        seq(&[sha256, tlv(der::OCTET_STRING, imprint)]),
        der::unsigned(nonce),
        tlv(der::BOOLEAN, &[0xff]),
    ])
}

/// Judges the `TimeStampResp` `answer` to the question about `imprint` and `nonce` at the time
/// `now` (Unix seconds): the time stamp, or why it is none. `trust` is `None` for the first
/// answer of a provider: the highest authority among its certificates then vouches for it.
pub fn judge<'a>(
    answer: &'a [u8],
    (imprint, nonce): (&[u8; 32], &[u8; NONCE_LEN]),
    trust: Option<&Trust>,
    now: u64,
) -> Result<Stamped<'a>, NoStamp> {
    let token = granted(answer)?;
    let parts = Parts::of(token).ok_or(NoStamp::Unreadable)?;
    if !about(parts.info, imprint, nonce).ok_or(NoStamp::Unreadable)? {
        return Err(NoStamp::OtherQuestion);
    }
    let signer = parts.signer().ok_or(NoStamp::NotSigned)?;
    let authority = match trust {
        Some(known) => known.clone(),
        None => parts.highest(signer, now),
    };
    vouched(&parts, signer, &authority, now).ok_or(NoStamp::NotTrusted)?;
    if for_time_stamps(signer) != Some(true) || cert::valid_at(signer, now) != Some(true) {
        return Err(NoStamp::NotTrusted);
    }
    let by = cert::holder(signer).unwrap_or_default();
    Ok(Stamped {
        token,
        by,
        authority,
    })
}

/// The token of an answer that grants the stamp (status 0, or 1: with changes, which show in
/// the token).
fn granted(answer: &[u8]) -> Result<&[u8], NoStamp> {
    let parsed = || {
        let mut answer = Fields::of(answer, der::SEQUENCE)?;
        let status = answer.inside(der::SEQUENCE)?.next(der::INTEGER)?;
        Some((status, answer))
    };
    let (status, mut answer) = parsed().ok_or(NoStamp::Unreadable)?;
    if !matches!(status, [0 | 1]) {
        return Err(NoStamp::Refused);
    }
    let token = answer.whole(der::SEQUENCE).filter(|_| answer.end());
    token.ok_or(NoStamp::Unreadable)
}

/// What a token is made of.
struct Parts<'a> {
    /// The `TSTInfo`, whole: what is signed.
    info: &'a [u8],
    certificates: Vec<CertificateDer<'a>>,
    digest: &'a [u8],
    /// The signed attributes as they stand there ([0] IMPLICIT).
    attributes: &'a [u8],
    signature: &'a [u8],
}

impl<'a> Parts<'a> {
    fn of(token: &'a [u8]) -> Option<Self> {
        let mut outer = Fields::of(token, der::SEQUENCE)?;
        if outer.next(der::OID)? != SIGNED_DATA {
            return None;
        }
        let mut data = outer.inside(0xa0)?.inside(der::SEQUENCE)?;
        data.next(der::INTEGER)?;
        data.next(der::SET)?;
        let mut content = data.inside(der::SEQUENCE)?;
        if content.next(der::OID)? != TST_INFO {
            return None;
        }
        let info = content.inside(0xa0)?.next(der::OCTET_STRING)?;
        let mut certificates = Vec::new();
        let mut list = data.inside(0xa0)?;
        while !list.end() {
            certificates.push(CertificateDer::from(list.whole(der::SEQUENCE)?));
            if certificates.len() > MAX_CERTIFICATES {
                return None;
            }
        }
        data.next(0xa1); // revocation lists, if any
        let mut signers = data.inside(der::SET)?;
        let mut signer = signers.inside(der::SEQUENCE)?;
        signer.next(der::INTEGER)?;
        signer.skip()?; // who signed: the certificate that fits the signature
        let digest = signer.inside(der::SEQUENCE)?.next(der::OID)?;
        let attributes = signer.whole(0xa0)?;
        signer.next(der::SEQUENCE)?;
        let signature = signer.next(der::OCTET_STRING)?;
        // a time stamp has exactly one signature (RFC 3161 §2.4.2)
        signers.end().then_some(Parts {
            info,
            certificates,
            digest,
            attributes,
            signature,
        })
    }

    /// The certificate whose key made the signature over the attributes, which name the
    /// content (its kind and digest) and that very certificate.
    fn signer(&self) -> Option<&CertificateDer<'a>> {
        let mut signed = self.attributes.to_vec();
        *signed.first_mut()? = der::SET;
        let algorithms = algorithms();
        let fits = |cert: &&CertificateDer<'a>| {
            EndEntityCert::try_from(*cert).is_ok_and(|c| {
                let mut all = algorithms.iter();
                all.any(|a| c.verify_signature(*a, &signed, self.signature).is_ok())
            })
        };
        let cert = self.certificates.iter().find(fits)?;
        let kind = der::oid(&TST_INFO);
        let digest = tlv(der::OCTET_STRING, &hash(self.digest, self.info)?);
        let named = self.attribute(&CONTENT_TYPE)? == kind
            && self.attribute(&MESSAGE_DIGEST)? == digest
            && self.names(cert)?;
        named.then_some(cert)
    }

    /// The authority furthest up that vouches for `signer` among the certificates that came
    /// along; `signer` itself when there is none.
    fn highest(&self, signer: &CertificateDer<'_>, now: u64) -> Trust {
        let others = self.certificates.iter().filter(|c| *c != signer);
        let known = others.filter_map(|c| {
            let trust = Trust::new(c.to_vec())?;
            Some((vouched(self, signer, &trust, now)?, trust))
        });
        let highest = known.max_by_key(|(steps, _)| *steps);
        highest.map_or_else(|| Trust(signer.to_vec()), |(_, trust)| trust)
    }

    /// The value of a signed attribute that stands there once with one value, whole.
    fn attribute(&self, oid: &[u8]) -> Option<&'a [u8]> {
        let mut list = Fields::of(self.attributes, 0xa0)?;
        let mut found = None;
        while !list.end() {
            let mut attribute = list.inside(der::SEQUENCE)?;
            if attribute.next(der::OID)? != oid {
                continue;
            }
            let mut values = attribute.next(der::SET)?;
            let (value, rest) = der::whole(values)?;
            values = rest;
            if found.is_some() || !values.is_empty() {
                return None;
            }
            found = Some(value);
        }
        found
    }

    /// Whether the signed attributes name `cert` as the one that signed. (The older form of
    /// the attribute has a SHA-1 digest; it is taken as given, the certificate is found by
    /// its key and has to be trusted either way.)
    fn names(&self, cert: &CertificateDer<'_>) -> Option<bool> {
        let Some(value) = self.attribute(&SIGNING_CERTIFICATE_V2) else {
            return Some(self.attribute(&SIGNING_CERTIFICATE).is_some());
        };
        let mut first = Fields::of(value, der::SEQUENCE)?
            .inside(der::SEQUENCE)?
            .inside(der::SEQUENCE)?;
        // SHA-256 unless it says otherwise
        let algorithm = match first.inside(der::SEQUENCE) {
            Some(mut named) => named.next(der::OID)?,
            None => &SHA256,
        };
        Some(first.next(der::OCTET_STRING)? == hash(algorithm, cert.as_ref())?)
    }
}

/// Whether the `TSTInfo` `info` is about this digest and this number.
fn about(info: &[u8], imprint: &[u8; 32], nonce: &[u8; NONCE_LEN]) -> Option<bool> {
    let mut info = Fields::of(info, der::SEQUENCE)?;
    info.next(der::INTEGER)?;
    info.next(der::OID)?; // the provider's policy
    let mut print = info.inside(der::SEQUENCE)?;
    let algorithm = print.inside(der::SEQUENCE)?.next(der::OID)?;
    let digest = print.next(der::OCTET_STRING)?;
    info.next(der::INTEGER)?; // its serial number
    info.next(der::GENERALIZED_TIME)?;
    info.next(der::SEQUENCE); // how exact its clock is
    info.next(der::BOOLEAN);
    let number = info.whole(der::INTEGER);
    let asked = der::unsigned(nonce);
    Some(algorithm == SHA256 && digest == imprint && number == Some(&asked[..]))
}

/// Whether the certificate of `signer` leads to the authority `trust` at the time `now`: over how
/// many others (0 for the authority's own).
fn vouched(
    parts: &Parts<'_>,
    signer: &CertificateDer<'_>,
    trust: &Trust,
    now: u64,
) -> Option<usize> {
    if signer.as_ref() == trust.0 {
        return Some(0);
    }
    let root = CertificateDer::from(&trust.0[..]);
    let anchors = [anchor_from_trusted_cert(&root).ok()?];
    let cert = EndEntityCert::try_from(signer).ok()?;
    let at = UnixTime::since_unix_epoch(std::time::Duration::from_secs(now));
    // the authorities on the way may leave their purpose open, the signer may not
    let usage = KeyUsage::required_if_present(&TIME_STAMPING);
    let way = &parts.certificates[..];
    let led = cert.verify_for_usage(algorithms(), &anchors, way, at, usage, None, None);
    Some(led.ok()?.intermediate_certificates().count())
}

/// Whether a certificate is meant for time stamps and nothing else (RFC 3161 §2.3).
fn for_time_stamps(cert: &[u8]) -> Option<bool> {
    let mut fields = Fields::of(cert, der::SEQUENCE)?.inside(der::SEQUENCE)?;
    let mut extensions = loop {
        // the last of the fields, the only one with this tag
        match fields.inside(0xa3) {
            Some(mut list) => break list.inside(der::SEQUENCE)?,
            None => fields.skip()?,
        }
    };
    while !extensions.end() {
        let mut one = extensions.inside(der::SEQUENCE)?;
        let oid = one.next(der::OID)?;
        one.next(der::BOOLEAN);
        let value = one.next(der::OCTET_STRING)?;
        if oid == EXT_KEY_USAGE {
            let mut purposes = Fields::of(value, der::SEQUENCE)?;
            return Some(purposes.next(der::OID)? == TIME_STAMPING && purposes.end());
        }
    }
    Some(false)
}

fn algorithms() -> &'static [&'static dyn SignatureVerificationAlgorithm] {
    default_provider().signature_verification_algorithms.all
}

fn hash(algorithm: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    match algorithm {
        a if a == SHA256 => Some(Sha256::digest(data).to_vec()),
        a if a == SHA384 => Some(Sha384::digest(data).to_vec()),
        a if a == SHA512 => Some(Sha512::digest(data).to_vec()),
        _ => None,
    }
}
