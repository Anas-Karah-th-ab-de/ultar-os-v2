//! The second form of the signature: under a certificate of the offline root.

use super::*;
use crate::kerncert::{certificate, Revoked, CERT_LEN, ROLE_KERNEL, ROLE_RESCUE, ROLE_SYSTEM};
use crate::kernsig::{key_id, KernSigError};

const ROOT: [u8; 32] = [21; 32];
const SUB: [u8; 32] = [22; 32];

fn cert(roles: u8, from: u64, until: u64) -> [u8; CERT_LEN] {
    certificate(&ROOT, &sign::public_of(&SUB), roles, from, until)
}

fn sealed(conf: &[u8], cert: &[u8; CERT_LEN], by: &[u8; 32]) -> Vec<u8> {
    use ed25519_dalek::{Signer, SigningKey};
    let key = SigningKey::from_bytes(by);
    let r: Result<_, core::convert::Infallible> =
        sign::seal_cert_with(conf, cert, |m| Ok(key.sign(m).to_bytes()));
    r.unwrap().unwrap()
}

/// The image `make(20, 5, …)` (version 5) with this signature in its header.
fn image(cert: &[u8; CERT_LEN], by: &[u8; 32]) -> Part {
    let mut p = make(20, 5, None);
    let head = area::encode(&p.conf, Some(&sealed(&p.conf, cert, by))).unwrap();
    p.bytes[p.d as usize..][..head.len()].copy_from_slice(&head);
    p
}

fn start(p: &Part, roots: &[[u8; 32]]) -> Decision {
    let keys = sign::trusted_keys(false);
    let mut f = facts(p, false, &keys);
    f.roots = roots;
    decide(&f)
}

fn refused(e: KernSigError) -> Decision {
    Decision::Refused(Refusal::Sign(SignError::Cert(e)))
}

#[test]
fn a_certified_subkey_signs_a_system_image() {
    let root = [sign::public_of(&ROOT)];
    let p = image(&cert(ROLE_SYSTEM, 5, 9), &SUB);
    let Decision::Verified(c) = start(&p, &root) else {
        panic!("{:?}", start(&p, &root))
    };
    assert_eq!(c.rollback_index, 5);
    verify_all(&p, &c, 8).unwrap();
    // the floor counts as for the first form
    let keys = sign::trusted_keys(false);
    let mut f = facts(&p, false, &keys);
    (f.roots, f.floor) = (&root, Ok(6));
    assert!(matches!(
        decide(&f),
        Decision::Refused(Refusal::Rollback { .. })
    ));
}

#[test]
fn role_versions_root_key_and_revocation_are_checked() {
    let root = [sign::public_of(&ROOT)];
    let good = cert(ROLE_SYSTEM, 5, 9);
    // a kernel subkey signs no system partition
    for roles in [ROLE_KERNEL, ROLE_RESCUE, ROLE_KERNEL | ROLE_RESCUE] {
        let p = image(&cert(roles, 5, 9), &SUB);
        assert_eq!(start(&p, &root), refused(KernSigError::CertRole));
    }
    // … and no certificate holds both
    let p = image(&cert(ROLE_SYSTEM | ROLE_KERNEL, 5, 9), &SUB);
    assert_eq!(start(&p, &root), refused(KernSigError::CertMalformed));
    for (from, until) in [(6, 9), (0, 4)] {
        let p = image(&cert(ROLE_SYSTEM, from, until), &SUB);
        assert_eq!(start(&p, &root), refused(KernSigError::CertRange));
    }
    let p = image(&good, &SUB);
    assert_eq!(start(&p, &[]), refused(KernSigError::NoTrustedKeys));
    let other = [sign::public_of(&SUB)];
    assert_eq!(start(&p, &other), refused(KernSigError::UnknownRoot));
    // the certificate copied beside another key's signature
    let p = image(&good, &[23; 32]);
    assert_eq!(
        start(&p, &root),
        Decision::Refused(Refusal::Sign(SignError::BadSignature))
    );
    let p = make(20, 5, None);
    let sig = sealed(&p.conf, &good, &SUB);
    for id in [sign::public_of(&SUB), sign::public_of(&ROOT)] {
        let mut revoked = Revoked::empty();
        assert!(revoked.add_text(&crate::hex::encode(&key_id(&id))));
        assert_eq!(
            sign::verify_cert(&p.conf, &sig, &root, &revoked),
            Err(SignError::Cert(KernSigError::Revoked))
        );
    }
    // another image's configuration under this signature
    let q = make(24, 5, None);
    assert_eq!(
        sign::verify_cert(&q.conf, &sig, &root, &Revoked::empty()),
        Err(SignError::ConfChanged)
    );
}

#[test]
fn every_changed_bit_of_the_envelope_refuses() {
    let root = [sign::public_of(&ROOT)];
    let p = make(20, 5, None);
    let sig = sealed(&p.conf, &cert(ROLE_SYSTEM, 0, 9), &SUB);
    sign::verify_cert(&p.conf, &sig, &root, &Revoked::empty()).unwrap();
    for at in 0..sig.len() {
        let mut bad = sig.clone();
        bad[at] ^= 1 << (at % 8);
        assert!(
            sign::verify_any(&p.conf, &bad, &[], &root).is_err(),
            "byte {at}"
        );
    }
    assert!(sign::verify_any(&p.conf, &sig[..sig.len() - 1], &[], &root).is_err());
}

/// The change-over: a kernel of today takes both forms, one before 23.12.2026 only the first (it
/// refuses the second as damaged – it never meets it, a slot's kernel and system come together), and
/// with `nur-wurzel` the update key's own signature no longer counts.
#[test]
fn both_forms_until_the_switch() {
    let root = [sign::public_of(&ROOT)];
    let update = [24; 32];
    let keys = [sign::public_of(&update)];
    let p = make(20, 5, None);
    let direct = sign::seal(&p.conf, &update).unwrap();
    let chained = sealed(&p.conf, &cert(ROLE_SYSTEM, 5, 5), &SUB);
    for sig in [&direct, &chained] {
        sign::verify_any(&p.conf, sig, &keys, &root).unwrap();
    }
    assert_eq!(
        sign::verify(&p.conf, &chained, &keys),
        Err(SignError::Malformed)
    );
    assert_eq!(
        sign::trusted_keys(false).is_empty(),
        cfg!(feature = "nur-wurzel")
    );
    assert_eq!(
        sign::verify_any(&p.conf, &direct, &[], &root),
        Err(SignError::NoTrustedKeys)
    );
    sign::verify_any(&p.conf, &chained, &[], &root).unwrap();
    // the update key as its own root, as the start chain is until the ceremony: no weaker than today
    assert!(area::encode(&p.conf, Some(&chained)).is_some());
}

/// The longest configuration and its signature still fit the header.
#[test]
fn the_longest_envelope_fits_the_header() {
    assert!(64 + sign::MAX_CONF + sign::MAX_SIG <= HEADER as usize);
}
