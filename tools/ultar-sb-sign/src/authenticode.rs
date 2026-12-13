//! Authenticode of a UEFI image: `SpcIndirectDataContent` with the image digest, a PKCS#7
//! `SignedData` with the db certificate and one signer (RSA PKCS#1 v1.5, SHA-256) – the layout
//! `sbsign` writes, so `sbverify`, `osslsigncode` and the firmware read it alike.

use crate::der;
use crate::pe;
use crate::rsakey::RsaSigner;
use crate::x509::CertInfo;
use sha2::{Digest, Sha256};

const SHA256: &str = "2.16.840.1.101.3.4.2.1";
const RSA: &str = "1.2.840.113549.1.1.1";
const SIGNED_DATA: &str = "1.2.840.113549.1.7.2";
const CONTENT_TYPE: &str = "1.2.840.113549.1.9.3";
const MESSAGE_DIGEST: &str = "1.2.840.113549.1.9.4";
const SPC_INDIRECT_DATA: &str = "1.3.6.1.4.1.311.2.1.4";
const SPC_SP_OPUS_INFO: &str = "1.3.6.1.4.1.311.2.1.12";
const SPC_PE_IMAGE_DATA: &str = "1.3.6.1.4.1.311.2.1.15";

/// `SpcIndirectDataContent` for an image digest (the "<<<Obsolete>>>" link every signer writes).
pub fn indirect_data(image_digest: &[u8; 32]) -> Vec<u8> {
    let obsolete: Vec<u8> = "<<<Obsolete>>>"
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect();
    let link = der::ctx(0, &der::ctx(2, &der::tlv(0x80, &obsolete)));
    let pe_image_data = der::seq(&[&[0x03, 0x01, 0x00], &link]);
    der::seq(&[
        &der::seq(&[&der::oid(SPC_PE_IMAGE_DATA), &pe_image_data]),
        &der::seq(&[&der::alg(SHA256), &der::octets(image_digest)]),
    ])
}

/// The authenticated attributes (DER SET, tag 0x31 – the bytes that are signed).
pub fn signed_attributes(indirect: &[u8]) -> Result<Vec<u8>, String> {
    // messageDigest covers the content octets of SpcIndirectDataContent (without its tag and length)
    let content = der::Reader::new(indirect)
        .take(0x30)
        .ok_or("SpcIndirectDataContent")?
        .content;
    let digest = Sha256::digest(content);
    Ok(der::set_of(vec![
        der::seq(&[
            &der::oid(CONTENT_TYPE),
            &der::set_of(vec![der::oid(SPC_INDIRECT_DATA)]),
        ]),
        der::seq(&[
            &der::oid(SPC_SP_OPUS_INFO),
            &der::set_of(vec![der::seq(&[])]),
        ]),
        der::seq(&[
            &der::oid(MESSAGE_DIGEST),
            &der::set_of(vec![der::octets(&digest)]),
        ]),
    ]))
}

/// The PKCS#7 `ContentInfo` (SignedData) for an image digest, signed by `key` under `cert`.
pub fn signed_data(
    image_digest: &[u8; 32],
    cert: &CertInfo,
    key: &RsaSigner,
) -> Result<Vec<u8>, String> {
    if !key.same_key(&cert.spki) {
        return Err("the signing key does not belong to the db certificate".into());
    }
    let indirect = indirect_data(image_digest);
    let attrs = signed_attributes(&indirect)?;
    let signature = key.sign(&attrs)?;
    let mut implicit_attrs = attrs.clone();
    implicit_attrs[0] = 0xa0; // [0] IMPLICIT SET OF Attribute
    let signer_info = der::seq(&[
        &der::small(1),
        &der::seq(&[&cert.issuer, &cert.serial]),
        &der::alg(SHA256),
        &implicit_attrs,
        &der::alg(RSA),
        &der::octets(&signature),
    ]);
    let signed = der::seq(&[
        &der::small(1),
        &der::set_of(vec![der::alg(SHA256)]),
        &der::seq(&[&der::oid(SPC_INDIRECT_DATA), &der::ctx(0, &indirect)]),
        &der::ctx(0, &cert.der),
        &der::set_of(vec![signer_info]),
    ]);
    Ok(der::seq(&[&der::oid(SIGNED_DATA), &der::ctx(0, &signed)]))
}

/// Signs `image` (unsigned, no data behind the sections) for UEFI Secure Boot.
pub fn sign_image(image: &[u8], cert: &CertInfo, key: &RsaSigner) -> Result<Vec<u8>, String> {
    let img = pe::prepare(image).map_err(|e| e.to_string())?;
    let digest = pe::digest(&img).map_err(|e| e.to_string())?;
    let pkcs7 = signed_data(&digest, cert, key)?;
    pe::attach(&img, &pkcs7).map_err(|e| e.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn indirect_data_matches_the_known_prefix() {
        let d = indirect_data(&[0xab; 32]);
        // SpcAttributeTypeAndOptionalValue with SPC_PE_IMAGE_DATAOBJ, flags empty, file link <<<Obsolete>>>
        let want_head = [
            0x30, 0x68, 0x30, 0x33, 0x06, 0x0a, 0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x02,
            0x01, 0x0f, 0x30, 0x25, 0x03, 0x01, 0x00, 0xa0, 0x20, 0xa2, 0x1e, 0x80, 0x1c, 0x00,
            0x3c,
        ];
        assert_eq!(&d[..want_head.len()], &want_head);
        assert_eq!(&d[d.len() - 32..], &[0xab; 32]);
    }

    #[test]
    fn attributes_are_a_sorted_set() {
        let a = signed_attributes(&indirect_data(&[1; 32])).unwrap();
        assert_eq!(a[0], 0x31);
        let mut r = der::Reader::new(&a);
        let set = r.take(0x31).unwrap();
        let mut inner = der::Reader::new(set.content);
        let mut prev: Vec<u8> = vec![];
        let mut n = 0;
        while let Some(t) = inner.next_tlv() {
            assert!(t.raw.to_vec() > prev);
            prev = t.raw.to_vec();
            n += 1;
        }
        assert_eq!(n, 3);
    }
}
