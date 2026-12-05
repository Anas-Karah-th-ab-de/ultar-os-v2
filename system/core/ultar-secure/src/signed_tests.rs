use super::*;

const SECRET: [u8; 32] = [7; 32];
const OTHER: [u8; 32] = [9; 32];
const CONF: &[u8] = b"data_dev=/dev/block/mmcblk0p25\nhash_dev=/dev/block/mmcblk0p26\n\
roothash=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff\n\
rollback_index=9004\nstate_dev=/dev/block/mmcblk0p27\n";

fn keys() -> Vec<PublicKey> {
    vec![public_of(&SECRET)]
}

fn sealed() -> Vec<u8> {
    seal(CONF, &SECRET).unwrap()
}

#[test]
fn valid_signature_gives_the_signed_config() {
    let signed = verify(CONF, Some(&sealed()), &keys()).unwrap();
    assert_eq!(signed.rollback_index, 9004);
    assert_eq!(signed.cfg.data_dev, "/dev/block/mmcblk0p25");
    assert_eq!(
        signed.cfg.state_dev.as_deref(),
        Some("/dev/block/mmcblk0p27")
    );
    assert_eq!(sealed().len(), CONF.len() + OVERHEAD);
}

#[test]
fn wrong_signature_is_refused() {
    let good = sealed();
    // Jedes Bit der Signatur zählt.
    for at in [good.len() - 64, good.len() - 33, good.len() - 1] {
        let mut sig = good.clone();
        sig[at] ^= 1;
        assert_eq!(
            verify(CONF, Some(&sig), &keys()),
            Err(VerifyError::BadSignature)
        );
    }
}

#[test]
fn changed_conf_is_refused() {
    // verity.conf verändert, verity.sig unberührt.
    let mut conf = CONF.to_vec();
    let at = conf.iter().position(|b| *b == b'0').unwrap();
    conf[at] = b'1';
    assert_eq!(
        verify(&conf, Some(&sealed()), &keys()),
        Err(VerifyError::ConfChanged)
    );
    assert_eq!(
        verify(&CONF[..CONF.len() - 1], Some(&sealed()), &keys()),
        Err(VerifyError::ConfChanged)
    );
    // Beide verändert: die Signatur deckt die neue Fassung nicht.
    let mut sig = sealed();
    sig[6 + at] = b'1';
    assert_eq!(
        verify(&conf, Some(&sig), &keys()),
        Err(VerifyError::BadSignature)
    );
}

#[test]
fn wrong_key_is_refused() {
    let foreign = seal(CONF, &OTHER).unwrap();
    assert_eq!(
        verify(CONF, Some(&foreign), &keys()),
        Err(VerifyError::UnknownKey)
    );
    // Fremde Signatur unter der Kennung des vertrauten Schlüssels.
    let mut forged = foreign.clone();
    let id_at = forged.len() - 72;
    forged[id_at..id_at + 8].copy_from_slice(&key_id(&public_of(&SECRET)));
    assert_eq!(
        verify(CONF, Some(&forged), &keys()),
        Err(VerifyError::BadSignature)
    );
    assert_eq!(
        verify(CONF, Some(&sealed()), &[]),
        Err(VerifyError::NoTrustedKeys)
    );
}

#[test]
fn missing_short_or_misshapen_file_is_refused() {
    let good = sealed();
    assert_eq!(verify(CONF, None, &keys()), Err(VerifyError::SigMissing));
    for len in [0, 1, 5, OVERHEAD - 1, OVERHEAD, good.len() - 1] {
        assert_eq!(
            verify(CONF, Some(&good[..len]), &keys()),
            Err(VerifyError::SigMalformed),
            "length {len}"
        );
    }
    let mut longer = good.clone();
    longer.push(0);
    assert_eq!(
        verify(CONF, Some(&longer), &keys()),
        Err(VerifyError::SigMalformed)
    );
    let mut magic = good.clone();
    magic[0] = b'X';
    assert_eq!(
        verify(CONF, Some(&magic), &keys()),
        Err(VerifyError::SigMalformed)
    );
    // Eine nackte 64-Byte-Signatur ohne Umschlag genügt nicht.
    assert_eq!(
        verify(CONF, Some(&good[good.len() - 64..]), &keys()),
        Err(VerifyError::SigMalformed)
    );
}

#[test]
fn signature_of_another_domain_is_refused() {
    // Dieselben Bytes, mit demselben Schlüssel für ein Update-Manifest signiert.
    let key = SigningKey::from_bytes(&SECRET);
    let foreign = key.sign(&[b"ultar-update-v1\n".as_slice(), CONF].concat());
    let mut sig = sealed();
    let at = sig.len() - 64;
    sig[at..].copy_from_slice(&foreign.to_bytes());
    assert_eq!(
        verify(CONF, Some(&sig), &keys()),
        Err(VerifyError::BadSignature)
    );
}

#[test]
fn signed_conf_must_be_complete_and_carry_a_version() {
    let no_index = b"data_dev=a\nhash_dev=b\nroothash=c\n";
    let sig = seal(no_index, &SECRET).unwrap();
    assert_eq!(
        verify(no_index, Some(&sig), &keys()),
        Err(VerifyError::RollbackMissing)
    );
    for bad in [
        b"data_dev=a\nhash_dev=b\nrollback_index=1\n".as_slice(),
        b"data_dev=a\nhash_dev=b\nroothash=c\nrollback_index=x\n",
        b"data_dev=a\nhash_dev=b\nroothash=c\nrollback_index=-1\n",
        b"\xff\xfe",
    ] {
        let sig = seal(bad, &SECRET).unwrap();
        assert_eq!(
            verify(bad, Some(&sig), &keys()),
            Err(VerifyError::ConfInvalid)
        );
    }
    assert_eq!(seal(b"", &SECRET), None);
    assert_eq!(seal(&vec![b'#'; MAX_CONF + 1], &SECRET), None);
    assert!(seal(&vec![b'#'; MAX_CONF], &SECRET).is_some());
}

#[test]
fn older_version_is_refused() {
    let signed = verify(CONF, Some(&sealed()), &keys()).unwrap();
    assert_eq!(check_rollback(signed.rollback_index, 0), Ok(()));
    assert_eq!(check_rollback(signed.rollback_index, 9004), Ok(()));
    assert_eq!(
        check_rollback(signed.rollback_index, 9005),
        Err(VerifyError::RollbackRefused {
            signed: 9004,
            floor: 9005
        })
    );
}

#[test]
fn key_files_are_parsed_strictly() {
    let hex = "0b".repeat(32);
    assert_eq!(
        parse_keys(&format!("# note\n\n  {hex}  \n")),
        Some(vec![[0x0b; 32]])
    );
    assert_eq!(parse_keys(""), Some(vec![]));
    assert_eq!(parse_keys(&hex[..62]), None);
    assert_eq!(parse_keys("not a key"), None);
}

#[test]
fn built_in_keys_are_valid_and_the_dev_key_is_lab_only() {
    let release = trusted_keys(false);
    assert!(!release.is_empty(), "release key file must hold a key");
    for key in &release {
        assert!(VerifyingKey::from_bytes(key).is_ok());
    }
    // Der Entwicklungsschlüssel gehört zum offenen geheimen Teil im Repo …
    let dev_secret = parse_keys(include_str!("../keys/verity-dev.secret")).unwrap();
    let dev = public_of(&dev_secret[0]);
    assert_eq!(parse_keys(LAB_KEYS), Some(vec![dev]));
    // … und ist nur im Laborbau vertraut.
    assert!(!release.contains(&dev));
    assert!(trusted_keys(true).contains(&dev));
    let lab_sig = seal(CONF, &dev_secret[0]).unwrap();
    assert_eq!(
        verify(CONF, Some(&lab_sig), &release),
        Err(VerifyError::UnknownKey)
    );
    assert!(verify(CONF, Some(&lab_sig), &trusted_keys(true)).is_ok());
}
