use super::hash::Hash;
use super::*;

const PASS: &[u8] = b"richtig-langes-passwort";

#[test]
fn format_then_open() {
    let f = format(PASS, &Params::TEST).unwrap();
    assert!(is_luks(&f.metadata));
    assert_eq!(f.metadata.len() as u64, KEYSLOTS_OFFSET + 258_048);
    let o = open_bytes(&f.metadata, PASS).unwrap();
    assert_eq!(&o.key[..], &f.key[..]);
    assert_eq!(o.offset, DATA_OFFSET);
}

#[test]
fn wrong_passphrase_is_refused() {
    let f = format(PASS, &Params::TEST).unwrap();
    assert_eq!(
        open_bytes(&f.metadata, b"falsch").err(),
        Some(Error::Passphrase)
    );
}

#[test]
fn damaged_primary_falls_back_to_secondary() {
    let mut f = format(PASS, &Params::TEST).unwrap();
    f.metadata[5000] ^= 0xff;
    assert!(open_bytes(&f.metadata, PASS).is_ok());
    f.metadata[HDR_SIZE as usize + 5000] ^= 0xff;
    assert!(matches!(
        open_bytes(&f.metadata, PASS),
        Err(Error::Header(_))
    ));
}

#[test]
fn not_luks() {
    assert_eq!(
        open_bytes(&vec![0u8; 1 << 16], PASS).err(),
        Some(Error::NotLuks)
    );
    assert!(!is_luks(&[0u8; 8]));
}

#[test]
fn damaged_keyslot_area_fails_closed() {
    let mut f = format(PASS, &Params::TEST).unwrap();
    f.metadata[KEYSLOTS_OFFSET as usize + 100] ^= 1;
    assert_eq!(open_bytes(&f.metadata, PASS).err(), Some(Error::Passphrase));
}

#[test]
fn xts_round_trip_depends_on_sector() {
    let key = [7u8; KEY_LEN];
    let s = Sectors::new(&key);
    let plain: Vec<u8> = (0..1024u32).map(|i| i as u8).collect();
    let mut a = plain.clone();
    s.encrypt(5, &mut a);
    assert_ne!(a, plain);
    let mut b = plain.clone();
    s.encrypt(6, &mut b);
    assert_ne!(a[..512], b[..512]);
    // sector 6 of the first run is sector 6 of the second
    assert_eq!(a[512..], b[..512]);
    s.decrypt(5, &mut a);
    assert_eq!(a, plain);
}

#[test]
fn start_info_travels_in_a_token() {
    let info = StartInfo {
        lang: "de".into(),
        keyboard: "ar+us".into(),
    };
    let f = format_with(PASS, &Params::TEST, Some(&info)).unwrap();
    let mut read = |at: u64, buf: &mut [u8]| {
        let at = at as usize;
        buf.copy_from_slice(
            f.metadata
                .get(at..at + buf.len())
                .ok_or(Error::Header("short"))?,
        );
        Ok(())
    };
    assert_eq!(start_info(&mut read).unwrap(), Some(info));
    assert!(
        open_bytes(&f.metadata, PASS).is_ok(),
        "the token does not disturb opening"
    );
    let plain = format(PASS, &Params::TEST).unwrap();
    let mut read = |at: u64, buf: &mut [u8]| {
        let at = at as usize;
        buf.copy_from_slice(
            plain
                .metadata
                .get(at..at + buf.len())
                .ok_or(Error::Header("short"))?,
        );
        Ok(())
    };
    assert_eq!(start_info(&mut read).unwrap(), None);
}

#[test]
fn af_split_merge() {
    let key = [3u8; 64];
    for hash in [Hash::Sha1, Hash::Sha256, Hash::Sha512] {
        let s = af::split(hash, &key, 10).unwrap();
        assert_eq!(&af::merge(hash, &s, 64, 10)[..], &key[..], "{hash:?}");
    }
}

#[test]
fn recovery_keys_are_48_digits_in_groups() {
    let a = crate::recovery_key().unwrap();
    let b = crate::recovery_key().unwrap();
    assert_ne!(*a, *b);
    let groups: Vec<&str> = a.split('-').collect();
    assert_eq!(groups.len(), 8);
    assert!(groups
        .iter()
        .all(|g| g.len() == 6 && g.chars().all(|c| c.is_ascii_digit())));
    assert_eq!(crate::recovery_secret(&a).len(), 48);
}

/// Every value in the JSON area of `meta`, as paths.
fn paths(v: &serde_json::Value, at: String, out: &mut Vec<String>) {
    out.push(at.clone());
    match v {
        serde_json::Value::Object(o) => o
            .iter()
            .for_each(|(k, v)| paths(v, format!("{at}/{k}"), out)),
        serde_json::Value::Array(a) => a
            .iter()
            .enumerate()
            .for_each(|(i, v)| paths(v, format!("{at}/{i}"), out)),
        _ => {}
    }
}

/// The header lies unauthenticated on the disk and its checksum has no key: whoever has the disk can
/// write any metadata. Each value replaced by hostile ones ends in an answer, never in a panic (the
/// number of AF stripes once overflowed the area size and ran past the buffer).
#[test]
fn hostile_metadata_is_refused_without_a_panic() {
    use serde_json::{json, Value};
    let f = format(PASS, &Params::TEST).unwrap();
    let area = &f.metadata[4096..HDR_SIZE as usize];
    let end = area.iter().position(|b| *b == 0).unwrap();
    let meta: Value = serde_json::from_slice(&area[..end]).unwrap();
    let mut all = Vec::new();
    paths(&meta, String::new(), &mut all);
    assert!(all.iter().any(|p| p.ends_with("/af/stripes")));
    let hostile = [
        json!(0),
        json!(1),
        json!(1u64 << 58),
        json!((1u64 << 58) + 4000),
        json!(u64::MAX),
        json!(u64::MAX.to_string()),
        json!(-1),
        json!(""),
        json!("AAAA"),
        json!(null),
        json!([]),
        json!({}),
    ];
    for p in &all {
        for h in &hostile {
            let mut m = meta.clone();
            *m.pointer_mut(p).unwrap() = h.clone();
            let mut bytes = f.metadata.clone();
            for (at, magic) in [(0u64, MAGIC), (HDR_SIZE, header::MAGIC2)] {
                let fields = header::Fields {
                    magic,
                    seqid: 1,
                    offset: at,
                    uuid: "0",
                    salt: &[0u8; 64],
                };
                let copy = &mut bytes[at as usize..(at + HDR_SIZE) as usize];
                header::write(copy, &fields, &m.to_string()).unwrap();
            }
            // values without a bearing on the key still open it: with the right one
            if let Ok(o) = open_bytes(&bytes, PASS) {
                assert_eq!(&o.key[..], &f.key[..], "{p} = {h}");
            }
        }
    }
}

/// A LUKS1 volume as `cryptsetup` writes it: the key of `len` bytes in keyslot 2 of 8.
fn first_version(hash: Hash, len: usize) -> (Vec<u8>, Vec<u8>) {
    const STRIPED: usize = 4000;
    let name: &[u8] = match hash {
        Hash::Sha1 => b"sha1",
        Hash::Sha256 => b"sha256",
        Hash::Sha512 => b"sha512",
    };
    let key: Vec<u8> = (0..len as u8).map(|i| i.wrapping_mul(37)).collect();
    let mut v = vec![0u8; 2 << 20];
    v[..6].copy_from_slice(&MAGIC);
    v[7] = 1;
    v[8..11].copy_from_slice(b"aes");
    v[40..51].copy_from_slice(b"xts-plain64");
    v[72..72 + name.len()].copy_from_slice(name);
    let be = |v: &mut Vec<u8>, at: usize, n: u32| v[at..at + 4].copy_from_slice(&n.to_be_bytes());
    be(&mut v, 104, 4096);
    be(&mut v, 108, len as u32);
    v[132..164].fill(9);
    be(&mut v, 164, 1000);
    let mut digest = [0u8; 20];
    hash.pbkdf2(&key, &[9; 32], 1000, &mut digest);
    v[112..132].copy_from_slice(&digest);
    let slot = 208 + 2 * 48;
    be(&mut v, slot, 0x00AC_71F3);
    be(&mut v, slot + 4, 1234);
    v[slot + 8..slot + 40].fill(5);
    be(&mut v, slot + 40, 1024);
    be(&mut v, slot + 44, STRIPED as u32);
    let mut area_key = vec![0u8; len];
    hash.pbkdf2(PASS, &[5; 32], 1234, &mut area_key);
    let mut area = af::split(hash, &key, STRIPED).unwrap().to_vec();
    area.resize(area.len().next_multiple_of(512), 0);
    Sectors::of(&area_key).unwrap().encrypt(0, &mut area);
    v[1024 * 512..1024 * 512 + area.len()].copy_from_slice(&area);
    (v, key)
}

fn drive(bytes: &[u8], pass: &[u8]) -> Result<Volume, Error> {
    let mut read = |at: u64, buf: &mut [u8]| {
        let at = at as usize;
        let from = bytes
            .get(at..at + buf.len())
            .ok_or(Error::Header("short"))?;
        buf.copy_from_slice(from);
        Ok(())
    };
    open_drive(&mut read, pass)
}

/// Partitions of other systems (OFFEN-PLAN 9.6a): both key lengths, every hash, and nothing opens
/// with another passphrase; the data partition's own opening takes none of them.
#[test]
fn a_volume_of_the_first_version_opens() {
    for hash in [Hash::Sha1, Hash::Sha256, Hash::Sha512] {
        for len in [32, 64] {
            let (bytes, key) = first_version(hash, len);
            assert_eq!(version(&bytes), Some(1));
            let v = drive(&bytes, PASS).unwrap();
            assert_eq!((&v.key[..], v.offset, v.block), (&key[..], 2 << 20, 512));
            assert_eq!(drive(&bytes, b"falsch").err(), Some(Error::Passphrase));
            assert!(open_bytes(&bytes, PASS).is_err());
        }
    }
    let (mut bytes, _) = first_version(Hash::Sha256, 64);
    bytes[40..56].copy_from_slice(b"cbc-essiv:sha256");
    assert!(matches!(drive(&bytes, PASS), Err(Error::Unsupported(_))));
}

#[test]
fn a_drive_of_ours_opens_as_a_drive_and_never_again_once_its_keys_are_gone() {
    let f = format(PASS, &Params::TEST).unwrap();
    let v = drive(&f.metadata, PASS).unwrap();
    assert_eq!(
        (&v.key[..], v.offset, v.block),
        (&f.key[..], DATA_OFFSET, 512)
    );
    let path = std::env::temp_dir().join(format!("ultar-luks-keys-{}", std::process::id()));
    let mut whole = f.metadata.clone();
    whole.resize(DATA_OFFSET as usize, 0);
    whole.extend([0xA5; 8192]);
    std::fs::write(&path, &whole).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let size = whole.len() as u64;
    assert_eq!(destroy_keys(&mut file, size), Ok(DATA_OFFSET));
    let after = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(after[..DATA_OFFSET as usize].iter().all(|b| *b == 0));
    assert!(after[DATA_OFFSET as usize..].iter().all(|b| *b == 0xA5));
    assert_eq!(drive(&after, PASS).err(), Some(Error::NotLuks));
    let mut read = |at: u64, buf: &mut [u8]| {
        buf.copy_from_slice(&f.metadata[at as usize..at as usize + buf.len()]);
        Ok(())
    };
    assert_eq!(
        memory_needed(&mut read),
        Ok(1 << 20),
        "Params::TEST: 1024 KiB"
    );
}

/// Blocks of 4096 bytes: the tweak is still the number of the 512-byte sector.
#[test]
fn a_larger_block_is_tweaked_by_its_first_sector() {
    let s = Sectors::of(&[7u8; 64]).unwrap();
    let plain = [1u8; 8192];
    let mut large = plain;
    s.encrypt_blocks(8, 4096, &mut large);
    let mut small = [1u8; 512];
    s.encrypt(8, &mut small);
    assert_eq!(large[..512], small[..], "the first block's start");
    let mut small = [1u8; 512];
    s.encrypt(16, &mut small);
    assert_eq!(large[4096..4096 + 512], small[..], "the second block's");
    s.decrypt_blocks(8, 4096, &mut large);
    assert_eq!(large, plain);
    assert!(Sectors::of(&[0u8; 48]).is_none());
}
