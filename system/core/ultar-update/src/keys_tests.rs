use super::*;
use crate::sign::public_of;
use std::fs;

const K1: [u8; 32] = [1; 32];
const K2: [u8; 32] = [2; 32];
const K3: [u8; 32] = [3; 32];

fn set(serial: u64, secrets: &[[u8; 32]]) -> KeySet {
    let mut keys: Vec<PublicKey> = secrets.iter().map(public_of).collect();
    keys.sort_unstable();
    KeySet { serial, keys }
}

fn rotation(serial: u64, secrets: &[[u8; 32]], signer: &[u8; 32]) -> Vec<u8> {
    Rotation {
        set: set(serial, secrets),
        created: 1_795_000_000 + serial,
    }
    .sign(signer)
    .unwrap()
}

fn device(secrets: &[[u8; 32]]) -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let burned = dir.path().join("update-keys");
    let state = dir.path().join("state-dir");
    fs::create_dir_all(&burned).unwrap();
    for (i, secret) in secrets.iter().enumerate() {
        let text = format!("# release key {i}\n{}\n\n", hex::encode(public_of(secret)));
        fs::write(burned.join(format!("k{i}{KEY_FILE_SUFFIX}")), text).unwrap();
    }
    (dir, burned, state)
}

#[test]
fn rotation_text_round_trip_and_canonical_form() {
    let r = Rotation {
        set: set(4, &[K1, K2]),
        created: 9,
    };
    let bytes = r.encode().unwrap();
    assert_eq!(Rotation::parse(&bytes).unwrap(), r);
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.starts_with("ultar-update-keys 1\nserial=4\ncreated=9\nkey="));
    let k = hex::encode(r.set.keys[0]);
    for bad in [
        text.replace("serial=4", "serial=04"),
        text.replace("serial=4\n", ""),
        text.replace(&k, &k.to_uppercase()),
        format!("{text}key={k}\n"),
        format!("{text}\n"),
        text.replace("keys 1", "keys 2"),
        "ultar-update-keys 1\nserial=1\ncreated=1\n".to_string(),
    ] {
        assert!(Rotation::parse(bad.as_bytes()).is_err(), "{bad}");
    }
    let mut unsorted = r.clone();
    unsorted.set.keys.reverse();
    assert!(unsorted.encode().is_err());
    let mut many = r;
    many.set.keys = (0..=MAX_KEYS as u8).map(|i| [i; 32]).collect();
    assert!(many.encode().is_err());
}

#[test]
fn burned_keys_are_loaded_sorted_with_serial() {
    let (_dir, burned, state) = device(&[K2, K1]);
    fs::write(burned.join("notes.txt"), "not a key").unwrap();
    let trust = TrustStore::open(&burned, &state).unwrap();
    assert_eq!(trust.keys(), set(0, &[K1, K2]).keys.as_slice());
    assert_eq!(trust.serial(), 0);
    fs::write(burned.join("serial"), "5\n").unwrap();
    assert_eq!(TrustStore::open(&burned, &state).unwrap().serial(), 5);
    fs::write(burned.join("serial"), "five").unwrap();
    assert!(TrustStore::open(&burned, &state).is_err());
}

#[test]
fn missing_directory_gives_an_empty_set_and_damaged_key_file_fails() {
    let dir = tempfile::tempdir().unwrap();
    let trust = TrustStore::open(&dir.path().join("none"), dir.path()).unwrap();
    assert!(trust.keys().is_empty());
    let (_d, burned, state) = device(&[K1]);
    fs::write(burned.join("bad.ed25519"), "zz\n").unwrap();
    assert!(TrustStore::open(&burned, &state).is_err());
}

#[test]
fn rotation_replaces_the_set_and_survives_restart() {
    let (_dir, burned, state) = device(&[K1]);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    assert!(trust.accept(&rotation(1, &[K1, K2], &K1)).unwrap());
    assert!(trust.accept(&rotation(2, &[K2], &K2)).unwrap());
    assert_eq!(trust.keys(), set(2, &[K2]).keys.as_slice());
    let again = TrustStore::open(&burned, &state).unwrap();
    assert_eq!(again.serial(), 2);
    assert_eq!(again.keys(), set(2, &[K2]).keys.as_slice());
}

#[test]
fn rotation_must_be_signed_by_the_set_in_force() {
    let (_dir, burned, state) = device(&[K1]);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    // Signed by the new key itself: not trusted yet.
    assert!(matches!(
        trust.accept(&rotation(1, &[K3], &K3)),
        Err(UpdateError::UnknownKey)
    ));
    trust.accept(&rotation(1, &[K2], &K1)).unwrap();
    // The retired key can no longer rotate.
    assert!(matches!(
        trust.accept(&rotation(2, &[K1], &K1)),
        Err(UpdateError::UnknownKey)
    ));
    let mut tampered = rotation(2, &[K3], &K2);
    let at = tampered.len() - 70;
    tampered[at] ^= 1;
    assert!(trust.accept(&tampered).is_err());
    assert_eq!(trust.serial(), 1);
}

#[test]
fn old_rotations_are_ignored_not_replayed() {
    let (_dir, burned, state) = device(&[K1]);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    let first = rotation(1, &[K1, K2], &K1);
    trust.accept(&first).unwrap();
    trust.accept(&rotation(2, &[K2], &K1)).unwrap();
    assert!(!trust.accept(&first).unwrap(), "replay brings K1 back?");
    assert_eq!(trust.keys(), set(2, &[K2]).keys.as_slice());
}

#[test]
fn deleting_or_truncating_the_chain_fails_closed() {
    let (_dir, burned, state) = device(&[K1]);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    trust.accept(&rotation(1, &[K2], &K1)).unwrap();
    let chain = state.join("trust/chain");
    let saved = fs::read(&chain).unwrap();
    fs::remove_file(&chain).unwrap();
    assert!(matches!(
        TrustStore::open(&burned, &state),
        Err(UpdateError::StateCorrupt)
    ));
    fs::write(&chain, &saved[..saved.len() - 1]).unwrap();
    assert!(matches!(
        TrustStore::open(&burned, &state),
        Err(UpdateError::StateCorrupt)
    ));
    let mut forged = saved.clone();
    forged[30] ^= 1;
    fs::write(&chain, forged).unwrap();
    assert!(matches!(
        TrustStore::open(&burned, &state),
        Err(UpdateError::StateCorrupt)
    ));
    fs::write(&chain, saved).unwrap();
    assert_eq!(TrustStore::open(&burned, &state).unwrap().serial(), 1);
}

#[test]
fn newer_burned_set_supersedes_the_chain() {
    let (_dir, burned, state) = device(&[K1]);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    trust.accept(&rotation(1, &[K2], &K1)).unwrap();
    // A new system image burns in the rotated key and its serial.
    fs::remove_file(burned.join(format!("k0{KEY_FILE_SUFFIX}"))).unwrap();
    fs::write(burned.join("new.ed25519"), hex::encode(public_of(&K3))).unwrap();
    fs::write(burned.join("serial"), "3").unwrap();
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    assert_eq!(trust.serial(), 3);
    assert_eq!(trust.keys(), set(3, &[K3]).keys.as_slice());
    assert!(trust.accept(&rotation(4, &[K1], &K3)).unwrap());
}

#[test]
fn chain_length_is_bounded() {
    let (_dir, burned, state) = device(&[K1]);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    for serial in 1..=MAX_CHAIN as u64 {
        assert!(trust.accept(&rotation(serial, &[K1], &K1)).unwrap());
    }
    assert!(matches!(
        trust.accept(&rotation(1000, &[K1], &K1)),
        Err(UpdateError::RotationRefused)
    ));
    assert_eq!(
        TrustStore::open(&burned, &state).unwrap().serial(),
        MAX_CHAIN as u64
    );
}

#[test]
fn secret_file_reading() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("secret");
    fs::write(&path, format!("{}\n", hex::encode(K1))).unwrap();
    assert_eq!(read_secret_file(&path).unwrap(), K1);
    fs::write(&path, "").unwrap();
    assert!(read_secret_file(&path).is_err());
    assert!(read_secret_file(&dir.path().join("none")).is_err());
}

const ROOT: [u8; 32] = [77; 32];

/// `burned` names the offline root; `only`: nobody else rotates.
fn with_root(burned: &Path, only: bool) {
    let dir = burned.join(ROOT_DIR);
    fs::create_dir_all(&dir).unwrap();
    let text = format!("{}\n", hex::encode(public_of(&ROOT)));
    fs::write(dir.join("ultar.ed25519"), text).unwrap();
    if only {
        fs::write(dir.join(ROOT_ONLY), "").unwrap();
    }
}

fn root_rotation(serial: u64, secrets: &[[u8; 32]], signer: &[u8; 32]) -> Vec<u8> {
    let r = Rotation {
        set: set(serial, secrets),
        created: 1_795_000_000 + serial,
    };
    sign::seal(&KEYS_MAGIC, KEYS_ROOT_DOMAIN, &r.encode().unwrap(), signer).unwrap()
}

/// The update key is lost: the offline root puts a new one in force; a restart and further rotations
/// of both kinds work on.
#[test]
fn the_offline_root_replaces_a_lost_update_key() {
    let (_dir, burned, state) = device(&[K1]);
    with_root(&burned, false);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    assert_eq!(
        trust.keys(),
        set(0, &[K1]).keys.as_slice(),
        "the root is no update key"
    );
    assert!(trust.accept(&rotation(1, &[K1, K2], &K1)).unwrap());
    assert!(trust.accept(&root_rotation(2, &[K3], &ROOT)).unwrap());
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    assert_eq!(trust.keys(), set(2, &[K3]).keys.as_slice());
    // the retired key changes nothing any more
    assert!(matches!(
        trust.accept(&rotation(3, &[K1], &K1)),
        Err(UpdateError::UnknownKey)
    ));
    assert!(trust.accept(&rotation(3, &[K2], &K3)).unwrap());
    assert!(trust.accept(&root_rotation(4, &[K1], &ROOT)).unwrap());
    let trust = TrustStore::open(&burned, &state).unwrap();
    assert_eq!((trust.serial(), trust.keys()), (4, &set(4, &[K1]).keys[..]));
}

/// Only the root's own signature for this purpose counts, and only where the image names the root.
#[test]
fn a_root_link_is_refused_without_the_root_or_in_another_domain() {
    let (_dir, burned, state) = device(&[K1]);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    assert!(trust.accept(&root_rotation(1, &[K2], &ROOT)).is_err());
    with_root(&burned, false);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    // the root's key in the ordinary domain, an update key in the root's domain, a stranger
    assert!(trust.accept(&rotation(1, &[K2], &ROOT)).is_err());
    assert!(trust.accept(&root_rotation(1, &[K2], &K1)).is_err());
    assert!(trust.accept(&root_rotation(1, &[K2], &K3)).is_err());
    let good = root_rotation(1, &[K2], &ROOT);
    for at in 0..good.len() {
        let mut bad = good.clone();
        bad[at] ^= 1;
        // (a serial turned into 0 is merely "not newer")
        assert!(!matches!(trust.accept(&bad), Ok(true)), "byte {at}");
    }
    assert_eq!(trust.serial(), 0);
    assert!(trust.accept(&good).unwrap());
}

/// `wurzel/pflicht`: a thief of the update key can no longer replace the set. A bundle for old and new devices
/// carries both links; each kind of device ends with the same set.
#[test]
fn one_bundle_for_old_devices_and_for_those_that_ask_for_the_root() {
    let links = [rotation(1, &[K2], &K1), root_rotation(1, &[K2], &ROOT)];
    let (_a, old, old_state) = device(&[K1]);
    let (_b, new, new_state) = device(&[K1]);
    let (_c, only, only_state) = device(&[K1]);
    with_root(&new, false);
    with_root(&only, true);
    for (burned, state, first) in [
        (&old, &old_state, true),
        (&new, &new_state, true),
        (&only, &only_state, false),
    ] {
        let mut trust = TrustStore::open(burned, state).unwrap();
        assert_eq!(trust.accept(&links[0]).unwrap(), first);
        assert_eq!(trust.accept(&links[1]).unwrap(), !first);
        assert_eq!(trust.keys(), set(1, &[K2]).keys.as_slice());
        let again = TrustStore::open(burned, state).unwrap();
        assert_eq!(again.keys(), set(1, &[K2]).keys.as_slice());
    }
    // a stolen update key alone moves nothing on the strict device
    let mut trust = TrustStore::open(&only, &only_state).unwrap();
    assert!(!trust.accept(&rotation(2, &[K3], &K2)).unwrap());
    assert_eq!(trust.keys(), set(1, &[K2]).keys.as_slice());
}

/// After a rotation by the root the slot falls back to an image that names no root (0.9.9): its updater opens
/// the state and works with the set it knew; forward again the root's set is in force.
#[test]
fn a_fall_back_to_an_image_without_the_root_finds_its_state_whole() {
    let (_dir, burned, state) = device(&[K1]);
    let (_old, older, _) = device(&[K1]);
    with_root(&burned, false);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    assert!(trust.accept(&rotation(1, &[K1, K2], &K1)).unwrap());
    assert!(trust.accept(&root_rotation(2, &[K3], &ROOT)).unwrap());
    assert!(trust.accept(&rotation(3, &[K3, K2], &K3)).unwrap());
    let back = TrustStore::open(&older, &state).unwrap();
    assert_eq!(back.keys(), set(1, &[K1, K2]).keys.as_slice());
    // the file the old updater reads holds nothing it cannot check
    let old_chain = fs::read(state.join("trust/chain")).unwrap();
    assert_eq!(old_chain, rotation(1, &[K1, K2], &K1));
    // in the old image a thief of the lost key rotates with higher serials: the root's set stays in force
    let mut back = back;
    assert!(back.accept(&rotation(7, &[K1], &K1)).unwrap());
    let forward = TrustStore::open(&burned, &state).unwrap();
    assert_eq!(forward.keys(), set(3, &[K2, K3]).keys.as_slice());
}

#[test]
fn a_shortened_root_chain_and_a_policy_without_root_are_refused() {
    let (_dir, burned, state) = device(&[K1]);
    with_root(&burned, false);
    let mut trust = TrustStore::open(&burned, &state).unwrap();
    assert!(trust.accept(&root_rotation(1, &[K2], &ROOT)).unwrap());
    fs::write(state.join("trust/chain-wurzel"), b"").unwrap();
    assert!(matches!(
        TrustStore::open(&burned, &state),
        Err(UpdateError::StateCorrupt)
    ));
    let (_d, burned, state) = device(&[K1]);
    fs::create_dir_all(burned.join(ROOT_DIR)).unwrap();
    fs::write(burned.join(ROOT_DIR).join(ROOT_ONLY), "").unwrap();
    assert!(TrustStore::open(&burned, &state).is_err());
}
