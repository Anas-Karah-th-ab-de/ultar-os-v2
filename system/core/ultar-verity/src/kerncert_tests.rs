//! The certificate chain of a start-image signature: root → subkey, role mask, version range,
//! unknown root, changed certificate, revocation, reserved bytes, a root certifying itself.

use super::*;
use crate::kerncert::{self, certificate, Cert, ROLE_KERNEL, ROLE_RESCUE};

const ROOT: [u8; 32] = [11; 32];
const SUB: [u8; 32] = [12; 32];
const VERSION: u64 = 1_002_003;

/// Image + trailer of `SUB` under a certificate of `root` for `roles`, `from..=until`.
fn chained(role: Role, root: &[u8; 32], roles: u8, from: u64, until: u64) -> Vec<u8> {
    let mut b = image(0x1000);
    let cert = certificate(root, &public_key(&SUB), roles, from, until);
    let t = trailer_with(&b, role, VERSION, &SUB, &cert);
    b.extend_from_slice(&t);
    b
}

fn roots() -> Keys {
    keys_of(&ROOT)
}

#[test]
fn a_subkey_certified_by_a_trusted_root_passes() {
    let region = chained(Role::Kernel, &ROOT, ROLE_KERNEL, VERSION - 5, VERSION + 5);
    let s = check(&region, Role::Kernel, roots().as_slice()).unwrap();
    assert_eq!(s.version, VERSION);
    assert_eq!(s.key_id, key_id(&public_key(&SUB)));
    assert_eq!(s.root_id, key_id(&public_key(&ROOT)));
    assert_eq!(
        (s.roles, s.valid_from, s.valid_until),
        (1, VERSION - 5, VERSION + 5)
    );
    // the bounds of the range are inside it; both roles in one certificate
    for (from, until) in [(VERSION, VERSION), (0, u64::MAX)] {
        let region = chained(Role::Rescue, &ROOT, ROLE_KERNEL | ROLE_RESCUE, from, until);
        assert!(check(&region, Role::Rescue, roots().as_slice()).is_ok());
    }
    // the subkey alone is no root
    assert_eq!(
        check(&region, Role::Kernel, keys_of(&SUB).as_slice()),
        Err(KernSigError::UnknownRoot)
    );
}

#[test]
fn a_root_certifying_itself_is_valid() {
    let region = signed(0x1000, Role::Rescue, &ROOT, 0);
    let s = check(&region, Role::Rescue, roots().as_slice()).unwrap();
    assert_eq!(s.key_id, s.root_id);
    assert_eq!(
        (s.roles, s.valid_from, s.valid_until),
        (ROLE_RESCUE, 0, u64::MAX)
    );
}

#[test]
fn a_certificate_for_another_role_is_refused() {
    let region = chained(Role::Kernel, &ROOT, ROLE_RESCUE, 0, u64::MAX);
    assert_eq!(
        check(&region, Role::Kernel, roots().as_slice()),
        Err(KernSigError::CertRole)
    );
    // the subkey of the system partition's signature (role `system`, `sign`) signs no kernel either
    let region = chained(
        Role::Kernel,
        &ROOT,
        crate::kerncert::ROLE_SYSTEM,
        0,
        u64::MAX,
    );
    assert_eq!(
        check(&region, Role::Kernel, roots().as_slice()),
        Err(KernSigError::CertRole)
    );
    // a role mask with an unknown bit, no bit, or `system` beside another role is no certificate
    for roles in [0, 5, 6, 7, 8, 0x83] {
        let region = chained(Role::Kernel, &ROOT, roles, 0, u64::MAX);
        assert_eq!(
            check(&region, Role::Kernel, roots().as_slice()),
            Err(KernSigError::CertMalformed),
            "roles {roles:#x}"
        );
    }
}

#[test]
fn a_version_outside_the_certificate_is_refused() {
    for (from, until) in [
        (0, VERSION - 1),
        (VERSION + 1, u64::MAX),
        (VERSION + 1, VERSION + 9),
    ] {
        let region = chained(Role::Kernel, &ROOT, ROLE_KERNEL, from, until);
        assert_eq!(
            check(&region, Role::Kernel, roots().as_slice()),
            Err(KernSigError::CertRange),
            "{from}..={until}"
        );
    }
    // an empty range is no certificate
    let region = chained(Role::Kernel, &ROOT, ROLE_KERNEL, VERSION + 1, VERSION - 1);
    assert_eq!(
        check(&region, Role::Kernel, roots().as_slice()),
        Err(KernSigError::CertMalformed)
    );
    // the version changed into the range: the subkey's signature breaks
    let mut region = chained(Role::Kernel, &ROOT, ROLE_KERNEL, 0, VERSION + 9);
    region[0x1000 + 16] ^= 1;
    assert_eq!(
        check(&region, Role::Kernel, roots().as_slice()),
        Err(KernSigError::BadSignature)
    );
}

#[test]
fn a_certificate_of_a_foreign_root_is_refused() {
    let region = chained(Role::Kernel, &OTHER, ROLE_KERNEL, 0, u64::MAX);
    assert_eq!(
        check(&region, Role::Kernel, roots().as_slice()),
        Err(KernSigError::UnknownRoot)
    );
    assert_eq!(
        check(&region, Role::Kernel, &[]),
        Err(KernSigError::NoTrustedKeys)
    );
}

#[test]
fn every_changed_certificate_bit_is_refused() {
    let good = chained(Role::Kernel, &ROOT, ROLE_KERNEL, 0, VERSION + 9);
    for at in 0x1000 + 56..0x1000 + 56 + kerncert::CERT_LEN {
        for bit in [0x01u8, 0x40] {
            let mut bad = good.clone();
            bad[at] ^= bit;
            assert!(
                check(&bad, Role::Kernel, roots().as_slice()).is_err(),
                "byte {at} bit {bit:#x}"
            );
        }
    }
    // a certificate with a wider range or another subkey, signed again by a foreign root but
    // claiming the trusted root's id
    let mut cert = certificate(&OTHER, &public_key(&SUB), ROLE_KERNEL, 0, u64::MAX);
    cert[56..64].copy_from_slice(&key_id(&public_key(&ROOT)));
    let mut b = image(0x1000);
    let t = trailer_with(&b, Role::Kernel, VERSION, &SUB, &cert);
    b.extend_from_slice(&t);
    assert_eq!(
        check(&b, Role::Kernel, roots().as_slice()),
        Err(KernSigError::BadCertSignature)
    );
    // the trusted certificate of another subkey: the trailer's signature is not that subkey's
    let mut b = image(0x1000);
    let cert = certificate(&ROOT, &public_key(&OTHER), ROLE_KERNEL, 0, u64::MAX);
    let t = trailer_with(&b, Role::Kernel, VERSION, &SUB, &cert);
    b.extend_from_slice(&t);
    assert_eq!(
        check(&b, Role::Kernel, roots().as_slice()),
        Err(KernSigError::BadSignature)
    );
    assert_eq!(
        Cert::parse(&[0; kerncert::CERT_LEN]),
        Err(KernSigError::CertMalformed)
    );
}

#[test]
fn a_revoked_subkey_or_root_is_refused() {
    let region = chained(Role::Kernel, &ROOT, ROLE_KERNEL, 0, u64::MAX);
    let (image, trailer) = region.split_at(0x1000);
    let sub_id = key_id(&public_key(&SUB));
    let root_id = key_id(&public_key(&ROOT));
    let other_id = key_id(&public_key(&OTHER));
    let r = roots();
    assert!(verify_with(image, trailer, Role::Kernel, r.as_slice(), &[other_id]).is_ok());
    for revoked in [sub_id, root_id] {
        assert_eq!(
            verify_with(
                image,
                trailer,
                Role::Kernel,
                r.as_slice(),
                &[other_id, revoked]
            ),
            Err(KernSigError::Revoked)
        );
    }
    // the list as text: ids, comments; a bad line or too many ids add nothing
    let mut list = Revoked::empty();
    let line = crate::hex::encode(&sub_id);
    assert!(list.add_text(&format!("# revoked\n\n{line}\n")));
    assert_eq!(list.as_slice(), &[sub_id]);
    assert!(!list.add_text("123\n"));
    let many = format!("{line}\n").repeat(kerncert::MAX_REVOKED);
    assert!(!list.add_text(&many));
    assert_eq!(list.as_slice().len(), 1);
}

#[test]
fn reserved_bytes_and_the_old_format_are_refused() {
    let good = chained(Role::Kernel, &ROOT, ROLE_KERNEL, 0, u64::MAX);
    for at in 248..TRAILER_LEN {
        let mut bad = good.clone();
        bad[0x1000 + at] = 0x20;
        assert_eq!(
            check(&bad, Role::Kernel, roots().as_slice()),
            Err(KernSigError::Malformed),
            "reserved byte {at}"
        );
    }
    // the certificate's zero bytes
    let mut bad = good.clone();
    bad[0x1000 + 56 + 6] = 1;
    assert_eq!(
        check(&bad, Role::Kernel, roots().as_slice()),
        Err(KernSigError::CertMalformed)
    );
    // a UKS1 trailer (one key, 128 bytes) is no signature any more
    let mut old = good.clone();
    old[0x1000..0x1004].copy_from_slice(b"UKS1");
    assert_eq!(
        check(&old, Role::Kernel, roots().as_slice()),
        Err(KernSigError::Missing)
    );
}

#[test]
fn role_names_make_a_mask() {
    assert_eq!(kerncert::roles_from_names("kernel"), Some(ROLE_KERNEL));
    assert_eq!(kerncert::roles_from_names("rescue, kernel"), Some(3));
    assert_eq!(kerncert::roles_from_names(""), None);
    assert_eq!(kerncert::roles_from_names("kernel,boot"), None);
}
