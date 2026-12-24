use super::*;
use crate::DeviceCode;

fn key(n: u8) -> TpmKey {
    TpmKey(Secret::from_bytes([n; SECRET_BYTES]))
}

fn code(found: &Identity) -> String {
    DeviceCode::of(&found.secret).to_string()
}

/// The files of the folder, in order, with the names of the TPMs shortened to `A` and `B`.
fn files(state: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(state)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .map(|n| n.replace(&key(1).name(), "A").replace(&key(2).name(), "B"))
        .collect();
    names.sort();
    names
}

fn folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("ident");
    (dir, state)
}

#[test]
fn a_new_installation_never_has_the_secret_in_plain() {
    let (_dir, state) = folder();
    let first = obtain(&state, Some(&key(1))).unwrap();
    assert_eq!(first.origin, Origin::New);
    assert_eq!(files(&state), ["secret.A.tpm"]);
    let sealed = fs::read(state.join(format!("secret.{}.tpm", key(1).name()))).unwrap();
    assert!(!sealed
        .windows(SECRET_BYTES)
        .any(|w| w == first.secret.bytes()));
    let again = obtain(&state, Some(&key(1))).unwrap();
    assert_eq!((again.origin, code(&again)), (Origin::Sealed, code(&first)));
}

#[test]
fn an_older_installation_keeps_its_code_and_loses_the_plain_file_one_start_later() {
    let (_dir, state) = folder();
    let before = obtain(&state, None).unwrap();
    fs::write(state.join("anchors"), "mac 00\n").unwrap();
    let first = obtain(&state, Some(&key(1))).unwrap();
    assert_eq!((first.origin, code(&first)), (Origin::New, code(&before)));
    assert_eq!(fs::read_to_string(&first.anchors).unwrap(), "mac 00\n");
    // the older system in the other slot can still start with it
    assert!(state.join("secret").exists());
    let second = obtain(&state, Some(&key(1))).unwrap();
    assert_eq!(second.origin, Origin::Sealed);
    assert_eq!(code(&second), code(&before));
    assert_eq!(files(&state), ["anchors.A", "secret.A.tpm"]);
}

#[test]
fn a_copied_disk_gets_its_own_identity_and_the_first_machine_keeps_hers() {
    let (_dir, state) = folder();
    let one = obtain(&state, Some(&key(1))).unwrap();
    let two = obtain(&state, Some(&key(2))).unwrap();
    assert_eq!(two.origin, Origin::Moved);
    assert_ne!(code(&two), code(&one));
    assert_ne!(two.anchors, one.anchors);
    for (n, want) in [(1, &one), (2, &two)] {
        let back = obtain(&state, Some(&key(n))).unwrap();
        assert_eq!((back.origin, code(&back)), (Origin::Sealed, code(want)));
    }
}

/// A copy taken between the first and the second start still holds the plain file: it is not used
/// on the other machine and goes at its second start.
#[test]
fn a_plain_file_beside_a_foreign_seal_is_not_taken_over() {
    let (_dir, state) = folder();
    let before = obtain(&state, None).unwrap();
    obtain(&state, Some(&key(1))).unwrap();
    let two = obtain(&state, Some(&key(2))).unwrap();
    assert_eq!(two.origin, Origin::Moved);
    assert_ne!(code(&two), code(&before));
    obtain(&state, Some(&key(2))).unwrap();
    assert_eq!(files(&state), ["secret.A.tpm", "secret.B.tpm"]);
}

#[test]
fn without_the_tpm_a_sealed_identity_is_not_replaced() {
    let (_dir, state) = folder();
    let one = obtain(&state, Some(&key(1))).unwrap();
    let e = obtain(&state, None).err().unwrap();
    assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(files(&state), ["secret.A.tpm"]);
    assert_eq!(code(&obtain(&state, Some(&key(1))).unwrap()), code(&one));
}

#[test]
fn a_damaged_seal_is_an_error_and_stays() {
    let (_dir, state) = folder();
    obtain(&state, Some(&key(1))).unwrap();
    let path = state.join(format!("secret.{}.tpm", key(1).name()));
    let good = fs::read(&path).unwrap();
    for at in [0, HEAD.len(), HEAD.len() + NONCE_BYTES, good.len() - 1] {
        let mut bad = good.clone();
        bad[at] ^= 1;
        fs::write(&path, &bad).unwrap();
        let e = obtain(&state, Some(&key(1))).err().unwrap();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData, "byte {at}");
        assert_eq!(fs::read(&path).unwrap(), bad);
    }
    for short in [0, HEAD.len(), HEAD.len() + NONCE_BYTES - 1] {
        assert!(key(1).open(&good[..short]).is_none());
    }
    assert!(key(2).open(&good).is_none());
}

#[test]
fn a_machine_without_a_tpm_keeps_a_private_plain_file() {
    let (_dir, state) = folder();
    let one = obtain(&state, None).unwrap();
    assert_eq!(one.origin, Origin::Plain);
    // as versions before 24.12.2026 left it: readable by the launcher's group
    fs::set_permissions(&state, fs::Permissions::from_mode(0o750)).unwrap();
    fs::set_permissions(state.join("secret"), fs::Permissions::from_mode(0o640)).unwrap();
    assert_eq!(code(&obtain(&state, None).unwrap()), code(&one));
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o7777;
    assert_eq!((mode(&state), mode(&state.join("secret"))), (0o700, 0o600));
}

#[test]
fn the_kernels_text() {
    let text = format!("{}\n", "0a".repeat(32));
    assert_eq!(TpmKey::parse(&text).unwrap().name(), key(10).name());
    for bad in ["", "\n", "00", &"zz".repeat(32)] {
        assert!(TpmKey::parse(bad).is_none(), "{bad:?}");
    }
    assert_ne!(key(1).name(), key(2).name());
}
