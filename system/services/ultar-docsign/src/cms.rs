//! The signature itself: CMS `SignedData` (RFC 5652), detached, as PAdES baseline B-B asks
//! (ETSI EN 319 142-1 §6.3, sub-filter `ETSI.CAdES.detached`): one signer, the certificate
//! inside, and three signed attributes – `contentType` (id-data), `messageDigest` (the
//! SHA-256 of the covered bytes) and `signingCertificateV2` (the SHA-256 of the
//! certificate, so the signature cannot be moved to another certificate with the same key).
//! No `signingTime`: PAdES puts the time in the signature dictionary (`/M`). With a time stamp
//! ([`crate::tsp`]) as an unsigned attribute the signature reaches baseline B-T.

use crate::cert;
use crate::der::{self, seq, tlv};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use sha2::{Digest, Sha256};

/// `id-signedData` (1.2.840.113549.1.7.2).
pub const SIGNED_DATA: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
/// `id-data` (1.2.840.113549.1.7.1).
const DATA: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01];
/// `id-sha256` (2.16.840.1.101.3.4.2.1).
pub(crate) const SHA256: [u8; 9] = [0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
/// `id-contentType` (1.2.840.113549.1.9.3).
pub(crate) const CONTENT_TYPE: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x03];
/// `id-messageDigest` (1.2.840.113549.1.9.4).
pub(crate) const MESSAGE_DIGEST: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04];
/// `id-aa-signingCertificateV2` (1.2.840.113549.1.9.16.2.47).
pub(crate) const SIGNING_CERTIFICATE_V2: [u8; 11] = [
    0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x2f,
];
/// `id-aa-signatureTimeStampToken` (1.2.840.113549.1.9.16.2.14).
const TIME_STAMP_TOKEN: [u8; 11] = [
    0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x0e,
];

/// The algorithm SHA-256 (parameters absent, RFC 5754 §2).
fn sha256() -> Vec<u8> {
    seq(&[der::oid(&SHA256)])
}

/// One `Attribute` with one value.
fn attribute(oid: &[u8], value: Vec<u8>) -> Vec<u8> {
    seq(&[der::oid(oid), der::set_of(vec![value])])
}

/// The signed attributes as the signature covers them (`SET OF`, tag 0x31).
pub fn signed_attributes(digest: &[u8; 32], certificate: &[u8]) -> Vec<u8> {
    let cert_hash = Sha256::digest(certificate);
    // ESSCertIDv2 without hashAlgorithm: SHA-256 is its default (RFC 5035 §4)
    let ess = seq(&[seq(&[seq(&[tlv(der::OCTET_STRING, &cert_hash)])])]);
    der::set_of(vec![
        attribute(&CONTENT_TYPE, der::oid(&DATA)),
        attribute(&MESSAGE_DIGEST, tlv(der::OCTET_STRING, digest)),
        attribute(&SIGNING_CERTIFICATE_V2, ess),
    ])
}

/// A signature that is made and may still get its time stamp.
pub struct Signed {
    certificate: Vec<u8>,
    /// The `SignerInfo` up to and with its signature.
    signer: Vec<Vec<u8>>,
    /// SHA-256 of the signature: what a time stamp stands for.
    imprint: [u8; 32],
}

/// Signs `digest` with `key`, whose certificate is `certificate`; `None` when the
/// certificate cannot be read.
pub fn sign(key: &SigningKey, certificate: &[u8], digest: &[u8; 32]) -> Option<Signed> {
    let parts = cert::parts(certificate)?;
    let signed = signed_attributes(digest, certificate);
    let signature: Signature = key.sign(&signed);
    let signature = signature.to_der();
    // in the SignerInfo the same set is [0] IMPLICIT (RFC 5652 §5.3, §5.4)
    let mut implicit = signed;
    implicit[0] = 0xa0;
    let signer = vec![
        der::unsigned(&[1]),
        seq(&[parts.issuer.to_vec(), parts.serial.to_vec()]),
        sha256(),
        implicit,
        cert::ecdsa_sha256(),
        tlv(der::OCTET_STRING, signature.as_bytes()),
    ];
    Some(Signed {
        certificate: certificate.to_vec(),
        signer,
        imprint: Sha256::digest(signature.as_bytes()).into(),
    })
}

impl Signed {
    /// What a time stamp of this signature stands for.
    pub fn imprint(&self) -> &[u8; 32] {
        &self.imprint
    }

    /// The CMS `ContentInfo` (DER), with the time stamp `token` (a `ContentInfo` of its own,
    /// RFC 3161 appendix A) beside the signature when there is one.
    pub fn build(&self, token: Option<&[u8]>) -> Vec<u8> {
        let mut signer = self.signer.clone();
        if let Some(token) = token {
            let stamp = attribute(&TIME_STAMP_TOKEN, token.to_vec());
            signer.push(tlv(0xa1, &stamp));
        }
        let signed_data = seq(&[
            der::unsigned(&[1]),
            der::set_of(vec![sha256()]),
            seq(&[der::oid(&DATA)]),
            tlv(0xa0, &self.certificate),
            der::set_of(vec![seq(&signer)]),
        ]);
        seq(&[der::oid(&SIGNED_DATA), tlv(0xa0, &signed_data)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::VerifyingKey;

    /// The elements inside a constructed element, whole.
    fn inside(element: &[u8]) -> Vec<&[u8]> {
        let (_, mut rest, _) = der::read(element).unwrap();
        let mut out = Vec::new();
        while !rest.is_empty() {
            let (one, next) = der::whole(rest).unwrap();
            out.push(one);
            rest = next;
        }
        out
    }

    #[test]
    fn the_signature_covers_the_digest_and_names_its_certificate() {
        let key = SigningKey::from_bytes(&[9u8; 32].into()).unwrap();
        let cert = cert::make(&key, "Anas", &[1; cert::SERIAL_LEN], 1_796_947_199);
        let digest = [0x5a; 32];
        let made = sign(&key, &cert, &digest).unwrap();
        let cms = made.build(None);

        let info = inside(&cms);
        assert_eq!(info[0], der::oid(&SIGNED_DATA));
        let signed_data = inside(info[1])[0];
        let fields = inside(signed_data);
        assert_eq!(fields.len(), 5);
        assert_eq!(fields[2], seq(&[der::oid(&DATA)]), "detached: no content");
        assert_eq!(&fields[3][fields[3].len() - cert.len()..], &cert[..]);
        let signer = inside(inside(fields[4])[0]);
        let parts = cert::parts(&cert).unwrap();
        assert_eq!(
            signer[1],
            seq(&[parts.issuer.to_vec(), parts.serial.to_vec()])
        );

        let mut attrs = signer[3].to_vec();
        assert_eq!(attrs[0], 0xa0);
        attrs[0] = der::SET;
        assert_eq!(attrs, signed_attributes(&digest, &cert));
        assert!(attrs
            .windows(34)
            .any(|w| w[..2] == [4, 32] && w[2..] == digest));

        let (_, sig, _) = der::read(signer[5]).unwrap();
        let sig = Signature::from_der(sig).unwrap();
        let public = VerifyingKey::from_sec1_bytes(parts.point).unwrap();
        assert!(public.verify(&attrs, &sig).is_ok());
        let other = signed_attributes(&[0x5b; 32], &cert);
        assert!(public.verify(&other, &sig).is_err(), "another document");

        // a time stamp stands beside the signature and changes nothing of it
        let token = seq(&[der::oid(&SIGNED_DATA)]);
        let stamped = made.build(Some(&token));
        let with = inside(inside(inside(inside(&stamped)[1])[0])[4])[0];
        let with = inside(with);
        assert_eq!((&with[..6], with.len()), (&signer[..], 7));
        assert_eq!((with[6][0], signer.len()), (0xa1, 6));
        assert_eq!(inside(inside(inside(with[6])[0])[1]), [&token[..]]);
        let (_, value, _) = der::read(signer[5]).unwrap();
        assert_eq!(made.imprint()[..], Sha256::digest(value)[..]);
    }
}
