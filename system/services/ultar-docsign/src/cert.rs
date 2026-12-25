//! The person's signing certificate: self-signed X.509 v3 (RFC 5280) for their ECDSA P-256
//! key, the common name is the name the signature carries. Nobody but the person vouches for
//! it: a reader sees "signed by this key, the document unchanged since", and trusts the key
//! where it knows it (a certificate authority is a later step, OFFEN-PLAN 11.3).

use crate::der::{self, seq, tlv, Fields};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};

/// `ecdsa-with-SHA256` (1.2.840.10045.4.3.2).
pub const ECDSA_SHA256: [u8; 8] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
/// `id-ecPublicKey` (1.2.840.10045.2.1).
const EC_PUBLIC_KEY: [u8; 7] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
/// `prime256v1` (1.2.840.10045.3.1.7).
const PRIME256V1: [u8; 8] = [0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
/// `id-at-commonName` (2.5.4.3).
const COMMON_NAME: [u8; 3] = [0x55, 0x04, 0x03];
/// `id-at-organizationName` (2.5.4.10).
const ORGANISATION: [u8; 3] = [0x55, 0x04, 0x0a];
/// `id-ce-keyUsage` (2.5.29.15).
const KEY_USAGE: [u8; 3] = [0x55, 0x1d, 0x0f];
/// Longest common name (RFC 5280 `ub-common-name`), in characters.
pub const MAX_COMMON_NAME: usize = 64;
/// Length of the random serial number.
pub const SERIAL_LEN: usize = 16;

/// The algorithm `ecdsa-with-SHA256` (no parameters, RFC 5758 §3.2).
pub fn ecdsa_sha256() -> Vec<u8> {
    seq(&[der::oid(&ECDSA_SHA256)])
}

/// `Name` with one common name.
pub fn name(cn: &str) -> Vec<u8> {
    let pair = seq(&[der::oid(&COMMON_NAME), tlv(der::UTF8, cn.as_bytes())]);
    seq(&[der::set_of(vec![pair])])
}

/// The public key as `SubjectPublicKeyInfo`.
pub fn spki(key: &VerifyingKey) -> Vec<u8> {
    let algorithm = seq(&[der::oid(&EC_PUBLIC_KEY), der::oid(&PRIME256V1)]);
    let point = key.to_sec1_point(false);
    seq(&[algorithm, der::bits(point.as_bytes())])
}

/// The days since 1970-01-01 as (year, month, day) – proleptic Gregorian calendar.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// A point in time as `Time`: `UTCTime` from 1950 to 2049, `GeneralizedTime` beyond.
pub fn time(unix_secs: u64) -> Vec<u8> {
    let secs = unix_secs as i64;
    let (year, month, day) = civil(secs.div_euclid(86_400));
    let s = secs.rem_euclid(86_400);
    let clock = format!(
        "{month:02}{day:02}{:02}{:02}{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    );
    if (1950..2050).contains(&year) {
        tlv(
            der::UTC_TIME,
            format!("{:02}{clock}", year % 100).as_bytes(),
        )
    } else {
        tlv(
            der::GENERALIZED_TIME,
            format!("{year:04}{clock}").as_bytes(),
        )
    }
}

/// The name cut to what a certificate may carry, control characters left out.
pub fn common_name(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).collect();
    let cut: String = clean.trim().chars().take(MAX_COMMON_NAME).collect();
    if cut.is_empty() {
        "?".to_owned()
    } else {
        cut
    }
}

/// A self-signed certificate for `key` in the name `cn`, valid from `now` without end
/// (`99991231235959Z`, RFC 5280 §4.1.2.5), for signatures only (key usage
/// `digitalSignature` and `nonRepudiation`, critical).
pub fn make(key: &SigningKey, cn: &str, serial: &[u8; SERIAL_LEN], now: u64) -> Vec<u8> {
    let subject = name(&common_name(cn));
    let validity = seq(&[time(now), tlv(der::GENERALIZED_TIME, b"99991231235959Z")]);
    let usage = seq(&[
        der::oid(&KEY_USAGE),
        tlv(der::BOOLEAN, &[0xff]),
        tlv(der::OCTET_STRING, &tlv(der::BIT_STRING, &[6, 0xc0])),
    ]);
    let mut positive = *serial;
    positive[0] = (positive[0] & 0x7f) | 0x40;
    let tbs = seq(&[
        tlv(0xa0, &der::unsigned(&[2])),
        der::unsigned(&positive),
        ecdsa_sha256(),
        subject.clone(),
        validity,
        subject,
        spki(key.verifying_key()),
        tlv(0xa3, &seq(&[usage])),
    ]);
    let signature: Signature = key.sign(&tbs);
    seq(&[
        tbs,
        ecdsa_sha256(),
        der::bits(signature.to_der().as_bytes()),
    ])
}

/// The parts of a certificate the signature refers to.
pub struct Parts<'a> {
    /// The signed part (`tbsCertificate`), whole.
    pub tbs: &'a [u8],
    /// The serial number (`INTEGER`, whole).
    pub serial: &'a [u8],
    /// The issuer (`Name`, whole).
    pub issuer: &'a [u8],
    /// The public key's point (SEC1, uncompressed).
    pub point: &'a [u8],
}

/// Reads back the parts of a certificate made by [`make`].
pub fn parts(cert: &[u8]) -> Option<Parts<'_>> {
    let (_, body, _) = der::read(cert)?;
    let (tbs, _) = der::whole(body)?;
    let (_, fields, _) = der::read(tbs)?;
    let (_, rest) = der::whole(fields)?; // version
    let (serial, rest) = der::whole(rest)?;
    let (_, rest) = der::whole(rest)?; // signature algorithm
    let (issuer, rest) = der::whole(rest)?;
    let (_, rest) = der::whole(rest)?; // validity
    let (_, rest) = der::whole(rest)?; // subject
    let (_, spki, _) = der::read(rest)?;
    let (_, rest) = der::whole(spki)?; // algorithm
    let (tag, point, _) = der::read(rest)?;
    let point = point.strip_prefix(&[0])?;
    (tag == der::BIT_STRING).then_some(Parts {
        tbs,
        serial,
        issuer,
        point,
    })
}

/// The validity and the subject of any certificate, their content.
fn time_and_subject(cert: &[u8]) -> Option<(Fields<'_>, Fields<'_>)> {
    let mut fields = Fields::of(cert, der::SEQUENCE)?.inside(der::SEQUENCE)?;
    let _ = fields.next(0xa0); // version
    fields.next(der::INTEGER)?;
    fields.next(der::SEQUENCE)?; // signature algorithm
    fields.next(der::SEQUENCE)?; // issuer
    let validity = fields.inside(der::SEQUENCE)?;
    let subject = fields.inside(der::SEQUENCE)?;
    Some((validity, subject))
}

/// A `Time` as digits that can be compared: year (four), month, day, hour, minute, second.
fn comparable(tag: u8, content: &[u8]) -> Option<String> {
    let digits = std::str::from_utf8(content).ok()?.strip_suffix('Z')?;
    let century = match (tag, digits.len()) {
        (der::GENERALIZED_TIME, 14) => "",
        (der::UTC_TIME, 12) if digits < "50" => "20",
        (der::UTC_TIME, 12) => "19",
        _ => return None,
    };
    let plain = digits.bytes().all(|b| b.is_ascii_digit());
    plain.then(|| format!("{century}{digits}"))
}

/// Whether `cert` is in its time at `now` (seconds since 1970).
pub fn valid_at(cert: &[u8], now: u64) -> Option<bool> {
    let read = |time: &[u8]| der::read(time).and_then(|(tag, t, _)| comparable(tag, t));
    let (mut validity, _) = time_and_subject(cert)?;
    let mut next = || read(validity.any()?);
    let (from, to) = (next()?, next()?);
    let now = read(&time(now))?;
    Some(from <= now && now <= to)
}

/// Whose certificate this is, to be read by a person: the organisation, else the common name.
pub fn holder(cert: &[u8]) -> Option<String> {
    let (_, subject) = time_and_subject(cert)?;
    let named = |oid: &[u8]| {
        let mut names = subject;
        while !names.end() {
            let mut one = names.inside(der::SET)?.inside(der::SEQUENCE)?;
            if one.next(der::OID)? == oid {
                return text(one.any()?);
            }
        }
        None
    };
    named(&ORGANISATION).or_else(|| named(&COMMON_NAME))
}

/// A `DirectoryString` as text, without what steers its direction.
fn text(value: &[u8]) -> Option<String> {
    let (tag, content, _) = der::read(value)?;
    let text = match tag {
        // BMPString: two bytes for each character
        0x1e => {
            let units = content.chunks_exact(2);
            let units: Vec<u16> = units.map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(content).into_owned(),
    };
    let clean = common_name(&crate::service::shown_document(&text));
    (clean != "?").then_some(clean)
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;

    #[test]
    fn times_are_utc_until_2049_then_generalized() {
        assert_eq!(time(0), tlv(der::UTC_TIME, b"700101000000Z"));
        assert_eq!(time(1_796_947_199), tlv(der::UTC_TIME, b"261210235959Z"));
        assert_eq!(
            time(2_524_608_000),
            tlv(der::GENERALIZED_TIME, b"20500101000000Z")
        );
        assert_eq!(common_name("  \u{7}Anas\n "), "Anas");
        assert_eq!(
            common_name(&"x".repeat(80)).chars().count(),
            MAX_COMMON_NAME
        );
        assert_eq!(common_name(""), "?");
    }

    #[test]
    fn the_certificate_carries_the_key_and_is_signed_by_it() {
        let key = SigningKey::from_bytes(&[7u8; 32].into()).unwrap();
        let cert = make(&key, "Anas Kara", &[0xff; SERIAL_LEN], 1_796_947_199);
        let p = parts(&cert).unwrap();
        assert_eq!(p.point, key.verifying_key().to_sec1_point(false).as_bytes());
        assert_eq!(p.serial[..3], [2, 16, 0x7f], "positive, 16 bytes");
        assert!(cert.windows(9).any(|w| w == b"Anas Kara"));
        let (_, body, _) = der::read(&cert).unwrap();
        let (_, _, rest) = der::read(body).unwrap();
        let (_, _, rest) = der::read(rest).unwrap();
        let (_, sig, _) = der::read(rest).unwrap();
        let sig = Signature::from_der(&sig[1..]).unwrap();
        assert!(key.verifying_key().verify(p.tbs, &sig).is_ok());
    }
}
