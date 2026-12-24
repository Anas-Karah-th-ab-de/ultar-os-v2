//! Revoked keys (`revoked.list`, B-06 of docs/archiv/SECURITY-AUDIT.md): a package of a revoked key is
//! refused; a signed list only replaces the list in force when it verifies and is newer.

use ed25519_dalek::SigningKey;
use std::path::{Path, PathBuf};
use ultar_pkg::revoke::{self, Adopted, RevocationList};

/// A device: store keys in `trusted/`, the system key in `trusted/system/`, a root.
struct Device {
    dir: tempfile::TempDir,
    store_private: String,
    store_public: [u8; 32],
    system: SigningKey,
}

fn device() -> Device {
    let dir = tempfile::tempdir().unwrap();
    let (store_private, store_public) = ultar_pkg::keygen();
    let system = SigningKey::from_bytes(&[7u8; 32]);
    std::fs::create_dir_all(dir.path().join("trusted/system")).unwrap();
    std::fs::write(dir.path().join("trusted/acme.ed25519"), &store_public).unwrap();
    std::fs::write(
        dir.path().join("trusted/system/km.ed25519"),
        hex::encode(system.verifying_key().as_bytes()),
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("root/data/ultar/launcher")).unwrap();
    let mut key = [0u8; 32];
    hex::decode_to_slice(&store_public, &mut key).unwrap();
    Device {
        dir,
        store_private,
        store_public: key,
        system,
    }
}

impl Device {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }
    fn trusted(&self) -> PathBuf {
        self.path("trusted")
    }
    fn root(&self) -> PathBuf {
        self.path("root")
    }
    fn base(&self) -> PathBuf {
        self.trusted().join(revoke::BASE_FILE)
    }
    fn stored(&self) -> PathBuf {
        self.root().join(revoke::STORED_FILE)
    }
    fn signers(&self) -> PathBuf {
        self.trusted().join("system")
    }
    fn package(&self, id: &str, key: &str) -> PathBuf {
        let src = self.path("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("hello.txt"), b"hello").unwrap();
        let manifest = self.path("manifest.toml");
        let text = format!("id = \"{id}\"\nname = \"T\"\nversion = \"1.0.0\"\nkind = \"data\"\n");
        std::fs::write(&manifest, text).unwrap();
        let out = self.path(&format!("{id}.uap"));
        ultar_pkg::pack_and_sign(&manifest, &src, &out, key).unwrap();
        out
    }
    fn adopt(&self, body: &[u8], blob: &str) -> Result<Adopted, String> {
        revoke::adopt(body, blob, &self.base(), &self.stored(), &self.signers())
    }
    fn load(&self) -> Result<ultar_pkg::Revocations, String> {
        revoke::load(&self.base(), &self.stored(), &self.signers())
    }
}

fn list(serial: u64, keys: &[[u8; 32]]) -> Vec<u8> {
    let mut keys = keys.to_vec();
    keys.sort();
    RevocationList { serial, keys }.encode().unwrap()
}

fn other_key() -> [u8; 32] {
    *SigningKey::from_bytes(&[9u8; 32])
        .verifying_key()
        .as_bytes()
}

#[test]
fn without_any_list_nothing_is_revoked_and_the_package_installs() {
    let d = device();
    let r = d.load().unwrap();
    assert_eq!((r.serial(), r.len()), (0, 0));
    let uap = d.package("acme.app", &d.store_private);
    ultar_pkg::install_at(&uap, &d.trusted(), &d.root()).unwrap();
}

#[test]
fn a_key_on_the_images_list_is_refused_at_installation() {
    let d = device();
    std::fs::write(
        d.base(),
        format!("# revoked\n\nrevoke {}\n", hex::encode(d.store_public)),
    )
    .unwrap();
    let uap = d.package("acme.app", &d.store_private);
    let err = ultar_pkg::install_at(&uap, &d.trusted(), &d.root()).unwrap_err();
    assert_eq!(err, revoke::REVOKED);
    assert!(!d.root().join("data/ultar/apps/acme.app").exists());
    // verify alone honours the line in the key directory too
    assert_eq!(
        ultar_pkg::verify(&uap, &d.trusted()).unwrap_err(),
        revoke::REVOKED
    );
}

#[test]
fn a_key_on_the_signed_list_is_refused_and_another_key_still_installs() {
    let d = device();
    let body = list(1, &[d.store_public]);
    let blob = revoke::sign_list(&body, &d.system);
    assert_eq!(d.adopt(&body, &blob), Ok(Adopted::Newer(1)));
    assert_eq!(d.load().unwrap().serial(), 1);
    let uap = d.package("acme.app", &d.store_private);
    assert_eq!(
        ultar_pkg::install_at(&uap, &d.trusted(), &d.root()).unwrap_err(),
        revoke::REVOKED
    );
    // a key that is not on the list goes on working
    let (second_private, second_public) = ultar_pkg::keygen();
    std::fs::write(d.trusted().join("beta.ed25519"), second_public).unwrap();
    let ok = d.package("beta.app", &second_private);
    ultar_pkg::install_at(&ok, &d.trusted(), &d.root()).unwrap();
    // the stream reader (the launcher's) refuses it with the same reason
    let r = d.load().unwrap();
    let dirs = [d.signers(), d.trusted()];
    let dirs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
    let refused = ultar_pkg::open_stream_revoked(
        &uap,
        &dirs,
        ultar_pkg::StreamLimits::up_to(1 << 20),
        &mut |_, _| {},
        &r,
    )
    .unwrap_err();
    assert_eq!(refused, revoke::REVOKED);
}

#[test]
fn an_older_or_equal_list_is_not_taken_over() {
    let d = device();
    let newer = list(5, &[d.store_public, other_key()]);
    assert_eq!(
        d.adopt(&newer, &revoke::sign_list(&newer, &d.system)),
        Ok(Adopted::Newer(5))
    );
    let older = list(4, &[]);
    assert!(d
        .adopt(&older, &revoke::sign_list(&older, &d.system))
        .is_err());
    assert_eq!(
        d.adopt(&newer, &revoke::sign_list(&newer, &d.system)),
        Ok(Adopted::Unchanged)
    );
    let same_serial = list(5, &[d.store_public]);
    assert!(d
        .adopt(&same_serial, &revoke::sign_list(&same_serial, &d.system))
        .is_err());
    // a newer list that takes a revocation back is refused as well
    let takes_back = list(6, &[other_key()]);
    assert!(d
        .adopt(&takes_back, &revoke::sign_list(&takes_back, &d.system))
        .is_err());
    let r = d.load().unwrap();
    assert_eq!((r.serial(), r.len()), (5, 2));
}

#[test]
fn a_tampered_or_foreign_signed_list_is_refused_and_the_old_one_stays() {
    let d = device();
    let first = list(1, &[other_key()]);
    d.adopt(&first, &revoke::sign_list(&first, &d.system))
        .unwrap();
    let before = std::fs::read(d.stored()).unwrap();
    // changed after signing
    let body = list(2, &[other_key(), d.store_public]);
    let blob = revoke::sign_list(&body, &d.system);
    let mut tampered = body.clone();
    tampered.extend_from_slice(b"revoke 00\n");
    assert!(d.adopt(&tampered, &blob).is_err());
    let swapped = list(2, &[other_key()]);
    assert!(d.adopt(&swapped, &blob).is_err());
    // signed by a store key (not a system key)
    let store = SigningKey::from_bytes(&{
        let mut k = [0u8; 32];
        hex::decode_to_slice(&d.store_private, &mut k).unwrap();
        k
    });
    assert!(d.adopt(&body, &revoke::sign_list(&body, &store)).is_err());
    // garbage signature
    assert!(d.adopt(&body, "abc\nnot base64").is_err());
    // a list that revokes its own signer cannot be signed by it
    let own = list(3, &[other_key(), *d.system.verifying_key().as_bytes()]);
    assert!(d.adopt(&own, &revoke::sign_list(&own, &d.system)).is_err());
    assert_eq!(std::fs::read(d.stored()).unwrap(), before);
    assert_eq!(d.load().unwrap().serial(), 1);
}

#[test]
fn a_damaged_list_in_force_fails_closed() {
    let d = device();
    let body = list(1, &[other_key()]);
    d.adopt(&body, &revoke::sign_list(&body, &d.system))
        .unwrap();
    let mut bytes = std::fs::read(d.stored()).unwrap();
    let last = bytes.len() - 2;
    bytes[last] ^= 1;
    std::fs::write(d.stored(), &bytes).unwrap();
    assert_eq!(d.load().unwrap_err(), revoke::DAMAGED);
    let uap = d.package("acme.app", &d.store_private);
    assert_eq!(
        ultar_pkg::install_at(&uap, &d.trusted(), &d.root()).unwrap_err(),
        revoke::DAMAGED
    );
    // a valid list replaces it
    let next = list(2, &[other_key()]);
    assert_eq!(
        d.adopt(&next, &revoke::sign_list(&next, &d.system)),
        Ok(Adopted::Newer(2))
    );
    ultar_pkg::install_at(&uap, &d.trusted(), &d.root()).unwrap();
}

#[test]
fn a_damaged_image_list_fails_closed() {
    let d = device();
    std::fs::write(d.base(), "revoke not-a-key\n").unwrap();
    assert_eq!(d.load().unwrap_err(), revoke::DAMAGED);
}

#[test]
fn only_the_canonical_form_is_a_list() {
    let body = list(3, &[other_key()]);
    assert!(RevocationList::parse(&body).is_some());
    let text = String::from_utf8(body).unwrap();
    for bad in [
        text.replace("serial=3", "serial=03"),
        text.replace("serial=3", "serial=0"),
        text.replace("ultar-revoked 1", "ultar-revoked 2"),
        format!("{text}\n"),
        text.trim_end().to_string(),
    ] {
        assert!(RevocationList::parse(bad.as_bytes()).is_none(), "{bad:?}");
    }
    let unsorted = RevocationList {
        serial: 1,
        keys: vec![[2u8; 32], [1u8; 32]],
    };
    assert!(unsorted.encode().is_none());
}

#[test]
fn fingerprints_and_short_ids_of_revoked_keys_are_found() {
    let d = device();
    let body = list(1, &[d.store_public]);
    d.adopt(&body, &revoke::sign_list(&body, &d.system))
        .unwrap();
    let r = d.load().unwrap();
    let key = ed25519_dalek::VerifyingKey::from_bytes(&d.store_public).unwrap();
    let full = ultar_pkg::key_fingerprint(&key);
    assert!(r.revokes_fingerprint(&full));
    assert!(r.revokes_fingerprint(&full[..16]));
    assert!(!r.revokes_fingerprint(&"0".repeat(64)));
    assert!(!r.revokes_fingerprint(""));
}

#[test]
fn a_published_list_is_taken_over_from_its_directory() {
    let d = device();
    let publish = d.path("publish");
    assert_eq!(
        revoke::adopt_from_dir(&publish, &d.base(), &d.stored(), &d.signers()),
        Ok(None)
    );
    std::fs::create_dir_all(&publish).unwrap();
    let body = list(7, &[other_key()]);
    std::fs::write(publish.join(revoke::CANDIDATE_FILE), &body).unwrap();
    std::fs::write(
        publish.join(format!("{}{}", revoke::CANDIDATE_FILE, revoke::SIG_SUFFIX)),
        revoke::sign_list(&body, &d.system),
    )
    .unwrap();
    assert_eq!(
        revoke::adopt_from_dir(&publish, &d.base(), &d.stored(), &d.signers()),
        Ok(Some(Adopted::Newer(7)))
    );
    assert_eq!(d.load().unwrap().serial(), 7);
}

#[test]
fn a_list_is_made_from_hex_keys_and_signed_with_a_hex_key() {
    let d = device();
    let a = hex::encode(d.store_public);
    let b = hex::encode(other_key());
    let body = revoke::list_body(2, &[&b, &a, &a]).unwrap();
    assert_eq!(body, list(2, &[d.store_public, other_key()]));
    assert!(revoke::list_body(0, &[&a]).is_none());
    assert!(revoke::list_body(1, &["zz"]).is_none());
    let blob = revoke::sign_list_hex(&body, &hex::encode(d.system.to_bytes())).unwrap();
    assert_eq!(d.adopt(&body, &blob), Ok(Adopted::Newer(2)));
    assert!(revoke::sign_list_hex(&body, "nothex").is_err());
}
