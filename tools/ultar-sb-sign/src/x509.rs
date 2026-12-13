//! X.509: the fields Authenticode takes from the db certificate, and the certificates of the key
//! ceremony (PK, KEK, db), signed by the external signer.

use crate::der::{self, Reader};
use crate::rsakey::RsaSigner;
use base64::Engine;

/// sha256WithRSAEncryption.
pub const SHA256_WITH_RSA: &str = "1.2.840.113549.1.1.11";

/// The parts of a certificate the signature needs (raw DER of each).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertInfo {
    /// The whole certificate.
    pub der: Vec<u8>,
    /// `serialNumber` (INTEGER, raw).
    pub serial: Vec<u8>,
    /// `issuer` (Name, raw).
    pub issuer: Vec<u8>,
    /// `subject` (Name, raw).
    pub subject: Vec<u8>,
    /// `subjectPublicKeyInfo` (raw).
    pub spki: Vec<u8>,
}

/// A certificate from DER or PEM.
pub fn parse(input: &[u8]) -> Result<CertInfo, String> {
    let der = if input.starts_with(b"-----BEGIN") {
        pem_body(input, "CERTIFICATE")?
    } else {
        input.to_vec()
    };
    let bad = || "not an X.509 certificate".to_string();
    let mut top = Reader::new(&der);
    let cert = top.take(0x30).ok_or_else(bad)?;
    let mut c = Reader::new(cert.content);
    let tbs = c.take(0x30).ok_or_else(bad)?;
    let mut t = Reader::new(tbs.content);
    let mut field = t.next_tlv().ok_or_else(bad)?;
    if field.tag == 0xa0 {
        field = t.next_tlv().ok_or_else(bad)?; // version
    }
    if field.tag != 0x02 {
        return Err(bad());
    }
    let serial = field.raw.to_vec();
    t.take(0x30).ok_or_else(bad)?; // signature algorithm
    let issuer = t.take(0x30).ok_or_else(bad)?.raw.to_vec();
    t.take(0x30).ok_or_else(bad)?; // validity
    let subject = t.take(0x30).ok_or_else(bad)?.raw.to_vec();
    let spki = t.take(0x30).ok_or_else(bad)?.raw.to_vec();
    Ok(CertInfo {
        der: cert.raw.to_vec(),
        serial,
        issuer,
        subject,
        spki,
    })
}

/// The base64 body of a PEM block `label`.
pub fn pem_body(input: &[u8], label: &str) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(input).map_err(|_| "PEM is not text".to_string())?;
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let start = text.find(&begin).ok_or_else(|| format!("no {begin}"))? + begin.len();
    let stop = text[start..]
        .find(&end)
        .ok_or_else(|| format!("no {end}"))?
        + start;
    let b64: String = text[start..stop].split_whitespace().collect();
    base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|_| "PEM body is not base64".to_string())
}

/// PEM of `der` under `label`.
pub fn pem(der: &[u8], label: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for chunk in b64.as_bytes().chunks(64) {
        out.push_str(&String::from_utf8_lossy(chunk));
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

/// A Name with one common name (and an organization, when given).
pub fn name(common_name: &str, organization: Option<&str>) -> Vec<u8> {
    let rdn = |oid: &str, v: &str| der::set_of(vec![der::seq(&[&der::oid(oid), &der::utf8(v)])]);
    let mut parts = Vec::new();
    if let Some(o) = organization {
        parts.push(rdn("2.5.4.10", o));
    }
    parts.push(rdn("2.5.4.3", common_name));
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    der::seq(&refs)
}

/// GeneralizedTime `YYYYMMDDHHMMSSZ` of a Unix time (proleptic Gregorian, UTC).
pub fn generalized_time(unix: u64) -> Vec<u8> {
    let days = unix / 86_400;
    let secs = unix % 86_400;
    // civil from days (Howard Hinnant)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let s = format!(
        "{y:04}{m:02}{d:02}{:02}{:02}{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    );
    der::tlv(0x18, s.as_bytes())
}

/// What a ceremony certificate is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    /// PK or KEK: signs certificates and variable updates.
    Authority,
    /// db: signs images only.
    Signing,
}

/// The request for one certificate.
#[derive(Debug, Clone)]
pub struct Request<'a> {
    /// The subject's common name.
    pub common_name: &'a str,
    /// The subject's organization.
    pub organization: Option<&'a str>,
    /// The subject key (DER SubjectPublicKeyInfo).
    pub spki: &'a [u8],
    /// Serial number (positive, big endian).
    pub serial: &'a [u8],
    /// Validity (Unix seconds).
    pub not_before: u64,
    /// Validity end (Unix seconds).
    pub not_after: u64,
    /// Authority or signing key.
    pub usage: Usage,
}

fn key_id(spki: &[u8]) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    // method of RFC 7093 §2 (1): leftmost 160 bits of the SHA-256 of the subjectPublicKey BIT STRING value
    let bits = Reader::new(spki)
        .take(0x30)
        .and_then(|s| {
            let mut r = Reader::new(s.content);
            r.next_tlv();
            r.take(0x03)
        })
        .map(|b| b.content.get(1..).unwrap_or(&[]).to_vec())
        .unwrap_or_default();
    Sha256::digest(&bits)[..20].to_vec()
}

/// The v3 extensions: basicConstraints and keyUsage (critical), key identifiers, and
/// extendedKeyUsage codeSigning for signing certificates.
fn extensions(req: &Request<'_>, issuer_spki: &[u8]) -> Vec<Vec<u8>> {
    let basic = match req.usage {
        Usage::Authority => der::seq(&[&[0x01, 0x01, 0xff]]), // cA TRUE
        Usage::Signing => der::seq(&[]),
    };
    // keyUsage: digitalSignature (bit 0), keyCertSign (5) for authorities
    let ku_bits: &[u8] = match req.usage {
        Usage::Authority => &[0x02, 0x84],
        Usage::Signing => &[0x07, 0x80],
    };
    let ext = |oid: &str, critical: bool, value: &[u8]| {
        if critical {
            der::seq(&[&der::oid(oid), &[0x01, 0x01, 0xff], &der::octets(value)])
        } else {
            der::seq(&[&der::oid(oid), &der::octets(value)])
        }
    };
    let mut exts = vec![
        ext("2.5.29.19", true, &basic),
        ext("2.5.29.15", true, &der::tlv(0x03, ku_bits)),
        ext("2.5.29.14", false, &der::octets(&key_id(req.spki))),
        ext(
            "2.5.29.35",
            false,
            &der::seq(&[&der::tlv(0x80, &key_id(issuer_spki))]),
        ),
    ];
    if req.usage == Usage::Signing {
        // extendedKeyUsage codeSigning
        exts.push(ext(
            "2.5.29.37",
            false,
            &der::seq(&[&der::oid("1.3.6.1.5.5.7.3.3")]),
        ));
    }
    exts
}

/// Builds and signs a certificate: issuer = (`issuer` certificate, `issuer_key`), or the request
/// itself when `issuer` is `None` (self-signed PK). The signature is checked against the issuer
/// key before the certificate is returned.
pub fn build(
    req: &Request<'_>,
    issuer: Option<&CertInfo>,
    issuer_key: &RsaSigner,
) -> Result<Vec<u8>, String> {
    let subject = name(req.common_name, req.organization);
    let (issuer_name, issuer_spki) = match issuer {
        Some(c) => (c.subject.clone(), c.spki.clone()),
        None => (subject.clone(), req.spki.to_vec()),
    };
    if !issuer_key.same_key(&issuer_spki) {
        return Err("the issuer key does not belong to the issuer certificate".into());
    }
    let exts = extensions(req, &issuer_spki);
    let ext_refs: Vec<&[u8]> = exts.iter().map(Vec::as_slice).collect();
    let tbs = der::seq(&[
        &der::ctx(0, &der::small(2)),
        &der::uint(req.serial),
        &der::alg(SHA256_WITH_RSA),
        &issuer_name,
        &der::seq(&[
            &generalized_time(req.not_before),
            &generalized_time(req.not_after),
        ]),
        &subject,
        req.spki,
        &der::ctx(3, &der::seq(&ext_refs)),
    ]);
    let sig = issuer_key.sign(&tbs)?;
    Ok(der::seq(&[
        &tbs,
        &der::alg(SHA256_WITH_RSA),
        &der::bits(&sig),
    ]))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(generalized_time(0), der::tlv(0x18, b"19700101000000Z"));
        assert_eq!(
            generalized_time(1_765_540_800),
            der::tlv(0x18, b"20251212120000Z")
        );
        assert_eq!(
            generalized_time(4_102_444_799),
            der::tlv(0x18, b"20991231235959Z")
        );
    }

    #[test]
    fn pem_round_trip_and_name() {
        let p = pem(&[1, 2, 3, 250], "CERTIFICATE");
        assert_eq!(
            pem_body(p.as_bytes(), "CERTIFICATE").unwrap(),
            vec![1, 2, 3, 250]
        );
        assert!(pem_body(b"junk", "CERTIFICATE").is_err());
        let n = name("Ultar db", Some("KM Code Craft"));
        assert_eq!(n[0], 0x30);
    }
}
