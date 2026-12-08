//! Start-image signature: good, changed, wrong key, wrong role, missing, truncated, malformed; the
//! certificate chain (`kerncert`): role, version range, unknown root, changed certificate, revoked.

use super::*;
use crate::kerncert::{Revoked, CERT_DOMAIN};

const SECRET: [u8; 32] = [7; 32];
const OTHER: [u8; 32] = [9; 32];

fn keys_of(secret: &[u8; 32]) -> Keys {
    let mut k = Keys::empty();
    assert!(k.add(SigningKey::from_bytes(secret).verifying_key().to_bytes()));
    k
}

/// A PE32+ image of `len` bytes for this processor (one section up to the end).
fn image(len: usize) -> Vec<u8> {
    let mut b = vec![0u8; len];
    b[..2].copy_from_slice(b"MZ");
    b[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    b[0x80..0x84].copy_from_slice(b"PE\0\0");
    let coff = 0x84;
    b[coff..coff + 2].copy_from_slice(&pe::MACHINE.to_le_bytes());
    b[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes());
    b[coff + 16..coff + 18].copy_from_slice(&240u16.to_le_bytes());
    let opt = coff + 20;
    b[opt..opt + 2].copy_from_slice(&0x20Bu16.to_le_bytes());
    b[opt + 60..opt + 64].copy_from_slice(&0x400u32.to_le_bytes());
    b[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes());
    let s = opt + 240;
    b[s + 16..s + 20].copy_from_slice(&((len - 0x400) as u32).to_le_bytes());
    b[s + 20..s + 24].copy_from_slice(&0x400u32.to_le_bytes());
    for (i, x) in b[0x400..].iter_mut().enumerate() {
        *x = (i * 31 % 251) as u8;
    }
    b
}

/// Image + trailer + `pad` zero bytes (the rest of a partition).
fn signed(len: usize, role: Role, secret: &[u8; 32], pad: usize) -> Vec<u8> {
    let mut b = image(len);
    let t = trailer(&b, role, 1_002_003, secret);
    b.extend_from_slice(&t);
    b.extend(core::iter::repeat_n(0u8, pad));
    b
}

#[test]
fn a_signed_image_passes_with_its_length_version_and_key() {
    let keys = keys_of(&SECRET);
    for pad in [0, 1, 4096] {
        let region = signed(0x3000, Role::Kernel, &SECRET, pad);
        let s = check(&region, Role::Kernel, keys.as_slice()).unwrap();
        assert_eq!(s.len, 0x3000);
        assert_eq!(s.version, 1_002_003);
        assert_eq!(
            s.key_id,
            key_id(&SigningKey::from_bytes(&SECRET).verifying_key().to_bytes())
        );
    }
    let region = signed(0x2000, Role::Rescue, &SECRET, 0);
    assert!(check(&region, Role::Rescue, keys.as_slice()).is_ok());
}

#[test]
fn every_changed_image_byte_is_refused() {
    let keys = keys_of(&SECRET);
    let good = signed(0x1000, Role::Kernel, &SECRET, 0);
    // headers too: a changed header byte either breaks the PE length or the digest
    for at in (0..0x1000).step_by(7) {
        let mut bad = good.clone();
        bad[at] ^= 0x01;
        let r = check(&bad, Role::Kernel, keys.as_slice());
        assert!(r.is_err(), "byte {at}");
    }
    let mut bad = good.clone();
    bad[0x800] ^= 0x80;
    assert_eq!(
        check(&bad, Role::Kernel, keys.as_slice()),
        Err(KernSigError::ImageChanged)
    );
}

#[test]
fn every_changed_trailer_byte_is_refused() {
    let keys = keys_of(&SECRET);
    let good = signed(0x1000, Role::Kernel, &SECRET, 0);
    for at in 0x1000..0x1000 + TRAILER_LEN {
        for bit in [0x01u8, 0x80] {
            let mut bad = good.clone();
            bad[at] ^= bit;
            assert!(
                check(&bad, Role::Kernel, keys.as_slice()).is_err(),
                "byte {at} bit {bit:#x}"
            );
        }
    }
}

#[test]
fn a_foreign_key_or_no_key_is_refused() {
    let region = signed(0x1000, Role::Kernel, &OTHER, 0);
    assert_eq!(
        check(&region, Role::Kernel, keys_of(&SECRET).as_slice()),
        Err(KernSigError::UnknownRoot)
    );
    assert_eq!(
        check(&region, Role::Kernel, &[]),
        Err(KernSigError::NoTrustedKeys)
    );
    // a certificate whose root id names a trusted root but whose signature another key made
    let mut forged = signed(0x1000, Role::Kernel, &OTHER, 0);
    let id = key_id(&SigningKey::from_bytes(&SECRET).verifying_key().to_bytes());
    forged[0x1000 + 56 + 56..0x1000 + 56 + 64].copy_from_slice(&id);
    assert_eq!(
        check(&forged, Role::Kernel, keys_of(&SECRET).as_slice()),
        Err(KernSigError::BadCertSignature)
    );
}

#[test]
fn the_role_is_part_of_the_signature() {
    let keys = keys_of(&SECRET);
    let kernel = signed(0x1000, Role::Kernel, &SECRET, 0);
    assert_eq!(
        check(&kernel, Role::Rescue, keys.as_slice()),
        Err(KernSigError::WrongRole)
    );
    // the role byte changed to fit: the certificate (kernel only) refuses it
    let mut swapped = kernel.clone();
    swapped[0x1000 + 4] = 2;
    assert_eq!(
        check(&swapped, Role::Rescue, keys.as_slice()),
        Err(KernSigError::CertRole)
    );
    // under a certificate for both roles the subkey's signature breaks
    let mut both = image(0x1000);
    let cert = kerncert::certificate(&SECRET, &public_key(&SECRET), 3, 0, u64::MAX);
    let t = trailer_with(&both, Role::Kernel, 1, &SECRET, &cert);
    both.extend_from_slice(&t);
    both[0x1000 + 4] = 2;
    assert_eq!(
        check(&both, Role::Rescue, keys.as_slice()),
        Err(KernSigError::BadSignature)
    );
}

#[test]
fn a_missing_or_truncated_signature_is_refused() {
    let keys = keys_of(&SECRET);
    // unsigned image, the partition rest zero (what an old build leaves)
    let mut unsigned = image(0x1000);
    unsigned.extend(core::iter::repeat_n(0u8, 4096));
    assert_eq!(
        check(&unsigned, Role::Kernel, keys.as_slice()),
        Err(KernSigError::Missing)
    );
    // unsigned image that fills its file exactly
    assert_eq!(
        check(&image(0x1000), Role::Kernel, keys.as_slice()),
        Err(KernSigError::Truncated)
    );
    let good = signed(0x1000, Role::Kernel, &SECRET, 0);
    for cut in [1, 64, TRAILER_LEN - 1, TRAILER_LEN, TRAILER_LEN + 0x800] {
        assert_eq!(
            check(&good[..good.len() - cut], Role::Kernel, keys.as_slice()),
            Err(KernSigError::Truncated),
            "cut {cut}"
        );
    }
    assert_eq!(
        verify(
            &good[..0x1000],
            &good[0x1000..0x1000 + TRAILER_LEN - 1],
            Role::Kernel,
            keys.as_slice()
        ),
        Err(KernSigError::Truncated)
    );
    assert_eq!(
        check(b"MZ", Role::Kernel, keys.as_slice()),
        Err(KernSigError::Image)
    );
    assert_eq!(
        check(&[], Role::Kernel, keys.as_slice()),
        Err(KernSigError::Image)
    );
}

#[test]
fn malformed_trailers_and_lengths_are_refused() {
    let keys = keys_of(&SECRET);
    let good = signed(0x1000, Role::Kernel, &SECRET, 0);
    let mut bad = good.clone();
    bad[0x1000 + 4] = 3;
    assert_eq!(
        check(&bad, Role::Kernel, keys.as_slice()),
        Err(KernSigError::Malformed)
    );
    let mut bad = good.clone();
    bad[0x1000 + 6] = 1;
    assert_eq!(
        check(&bad, Role::Kernel, keys.as_slice()),
        Err(KernSigError::Malformed)
    );
    // the image a trailer names must be exactly the image the firmware gets
    assert_eq!(
        verify(
            &good[..0xFFF],
            &good[0x1000..0x1000 + TRAILER_LEN],
            Role::Kernel,
            keys.as_slice()
        ),
        Err(KernSigError::Length)
    );
}

#[test]
fn the_built_in_keys() {
    let release = Keys::builtin(false);
    let lab = Keys::builtin(true);
    assert_eq!(release.as_slice().len(), 1);
    assert_eq!(lab.as_slice().len(), 2);
    assert_eq!(lab.as_slice()[0], release.as_slice()[0]);
    // the open development key: a lab image is refused by a release loader
    let dev = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../ultar-secure/keys/verity-dev.secret"
    ))
    .unwrap();
    let line = dev
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap();
    let mut secret = [0u8; 32];
    assert!(crate::hex::decode_into(line, &mut secret));
    let region = signed(0x1000, Role::Kernel, &secret, 0);
    assert!(check(&region, Role::Kernel, lab.as_slice()).is_ok());
    assert_eq!(
        check(&region, Role::Kernel, release.as_slice()),
        Err(KernSigError::UnknownRoot)
    );
    // the built-in revocation list is usable (empty at first)
    assert!(Revoked::builtin().is_some());
    // key text: a bad line adds nothing, more than MAX_KEYS fails
    let mut k = Keys::empty();
    assert!(!k.add_text("00\n"));
    assert_eq!(k.as_slice().len(), 0);
    let many = "11".repeat(32) + "\n";
    assert!(!k.add_text(&many.repeat(MAX_KEYS + 1)));
    assert!(k.add_text(&format!("# comment\n\n{}", many.repeat(MAX_KEYS))));
    assert_eq!(k.as_slice().len(), MAX_KEYS);
}

#[test]
fn the_domain_differs_from_the_verity_signature() {
    for other in [
        crate::sign::DOMAIN,
        CERT_DOMAIN,
        b"ultar-startbild-v1\n".as_slice(),
        b"ultar-update-v1\n".as_slice(),
        b"ultar-update-keys-v1\n".as_slice(),
    ] {
        assert_ne!(DOMAIN, other);
        assert_ne!(CERT_DOMAIN, crate::sign::DOMAIN);
    }
    assert!(Role::from_name("kernel") == Some(Role::Kernel) && Role::from_name("x").is_none());
    for e in [
        KernSigError::Missing,
        KernSigError::ImageChanged,
        KernSigError::UnknownRoot,
        KernSigError::CertRange,
        KernSigError::BadCertSignature,
        KernSigError::RevocationList,
    ] {
        assert!(e.text().is_ascii() && !e.text().contains(' '));
    }
}

#[path = "kerncert_tests.rs"]
mod chain;
