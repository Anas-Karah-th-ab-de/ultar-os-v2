//! Tests of the whole chain on a synthetic partition: build, sign, decide, verify; manipulated
//! data blocks, hash blocks, root, signature, configuration, record and floor.

use crate::area::{self, HEADER};
use crate::conf::{self, Conf};
use crate::floor;
use crate::policy::{decide, Decision, Facts, Refusal};
use crate::sign::{self, SignError};
use crate::tree::{self, Geometry, Verifier, VerifyError, BLOCK};

const SALT: [u8; 8] = *b"ultarsal";
/// The open development key (keys/verity-dev.secret of ultar-secure).
fn dev_secret() -> [u8; 32] {
    let text = include_str!("../../ultar-secure/keys/verity-dev.secret");
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap();
    let mut k = [0u8; 32];
    assert!(crate::hex::decode_into(line, &mut k));
    k
}

/// A partition: a fake ext4 superblock telling `blocks` 4 KiB blocks, data, header, tree, spare.
struct Part {
    bytes: Vec<u8>,
    d: u64,
    conf: Vec<u8>,
}

fn data_block(b: u64) -> Vec<u8> {
    (0..BLOCK)
        .map(|i| (b as usize * 31 + i * 7) as u8)
        .collect()
}

fn make(blocks: u64, index: u64, sign_with: Option<[u8; 32]>) -> Part {
    let d = blocks * BLOCK as u64;
    let geo = Geometry::new(blocks).unwrap();
    let mut bytes = Vec::new();
    for b in 0..blocks {
        bytes.extend(data_block(b));
    }
    // ext4 superblock at 1024: magic, log block size 2 (4 KiB), blocks count
    let sb = &mut bytes[1024..2048];
    sb.fill(0);
    sb[0x38..0x3a].copy_from_slice(&0xEF53u16.to_le_bytes());
    sb[0x18..0x1c].copy_from_slice(&2u32.to_le_bytes());
    sb[0x04..0x08].copy_from_slice(&(blocks as u32).to_le_bytes());
    let copy = bytes.clone();
    let (t, root) = tree::build(&geo, &SALT, |b, buf| {
        buf.copy_from_slice(&copy[b as usize * BLOCK..][..BLOCK]);
        Ok::<(), ()>(())
    })
    .unwrap();
    let c = Conf {
        root,
        salt: SALT.to_vec(),
        data_blocks: blocks,
        hash_offset: d + HEADER,
        rollback_index: index,
    };
    let text = conf::render(&c).into_bytes();
    let sig = sign_with.map(|k| sign::seal(&text, &k).unwrap());
    bytes.extend(area::encode(&text, sig.as_deref()).unwrap());
    bytes.extend(t);
    bytes.extend(vec![0u8; 3 * BLOCK]);
    Part {
        bytes,
        d,
        conf: text,
    }
}

fn facts<'a>(p: &'a Part, lab: bool, keys: &'a [[u8; 32]]) -> Facts<'a> {
    Facts {
        lab,
        data_bytes: area::data_bytes(&p.bytes[1024..2048]),
        part_bytes: p.bytes.len() as u64,
        header: area::parse(&p.bytes[p.d as usize..(p.d + HEADER) as usize]),
        record_root: None,
        floor: Ok(0),
        keys,
        roots: &[],
    }
}

/// Every block of `p` through a verifier with a cache of `cache` hash blocks.
fn verify_all(p: &Part, c: &Conf, cache: usize) -> Result<Verifier, (u64, VerifyError)> {
    let geo = Geometry::new(c.data_blocks).unwrap();
    let mut v = Verifier::new(geo, &c.salt, c.root, cache);
    for b in 0..c.data_blocks {
        let data = &p.bytes[b as usize * BLOCK..][..BLOCK];
        let mut read = |pos: u64, out: &mut [u8]| {
            let at = (c.hash_offset + pos * BLOCK as u64) as usize;
            out.copy_from_slice(&p.bytes[at..at + BLOCK]);
            true
        };
        v.verify(b, data, &mut read).map_err(|e| (b, e))?;
    }
    Ok(v)
}

fn verified(p: &Part, lab: bool) -> Conf {
    let keys = sign::trusted_keys(lab);
    match decide(&facts(p, lab, &keys)) {
        Decision::Verified(c) => c,
        other => panic!("{other:?}"),
    }
}

#[test]
fn geometry_matches_dm_verity() {
    assert!(Geometry::new(1).is_none());
    let g = Geometry::new(2).unwrap();
    assert_eq!((g.levels(), g.hash_blocks()), (1, 1));
    let g = Geometry::new(128).unwrap();
    assert_eq!((g.levels(), g.hash_blocks()), (1, 1));
    let g = Geometry::new(129).unwrap();
    assert_eq!((g.levels(), g.hash_blocks()), (2, 3));
    // top level first: level 1 (1 block) at 0, level 0 (2 blocks) at 1
    assert_eq!(
        (g.position(1, 0), g.position(0, 0), g.position(0, 1)),
        (0, 1, 2)
    );
    let g = Geometry::new(128 * 128 + 1).unwrap();
    assert_eq!(g.levels(), 3);
    assert_eq!(g.hash_blocks(), 129 + 2 + 1);
}

#[test]
fn a_signed_image_is_verified_block_by_block_small_and_deep_trees() {
    for blocks in [2u64, 127, 128, 129, 300, 128 * 128 + 3] {
        let p = make(blocks, 7, Some(dev_secret()));
        let c = verified(&p, true);
        let v = verify_all(&p, &c, 64).unwrap();
        assert_eq!(v.stats().blocks, blocks);
        assert_eq!(v.stats().failures, 0);
        // each hash block is read once; an upper block that aged out of the cache meanwhile once more
        let g = Geometry::new(blocks).unwrap();
        assert!(
            v.stats().hash_reads >= g.hash_blocks()
                && v.stats().hash_reads <= g.hash_blocks() + g.levels() as u64,
            "{blocks}: {:?}",
            v.stats()
        );
    }
}

#[test]
fn a_tiny_cache_still_verifies_and_rereads() {
    let p = make(128 * 3 + 5, 1, Some(dev_secret()));
    let c = verified(&p, true);
    let v = verify_all(&p, &c, 1).unwrap();
    assert!(v.stats().hash_reads >= Geometry::new(128 * 3 + 5).unwrap().hash_blocks());
}

#[test]
fn every_manipulated_data_byte_position_is_refused() {
    let p = make(300, 1, Some(dev_secret()));
    let c = verified(&p, true);
    for (b, byte) in [(0u64, 0usize), (0, 1500), (2, 4095), (128, 17), (299, 0)] {
        let mut q = Part {
            bytes: p.bytes.clone(),
            d: p.d,
            conf: p.conf.clone(),
        };
        q.bytes[b as usize * BLOCK + byte] ^= 0x01;
        let err = verify_all(&q, &c, 64).unwrap_err();
        // the superblock is block 0: its change is found there, like any data block
        assert_eq!(err, (b, VerifyError::Data), "block {b} byte {byte}");
    }
}

#[test]
fn a_manipulated_hash_block_is_refused_at_its_level() {
    let p = make(300, 1, Some(dev_secret()));
    let c = verified(&p, true);
    let geo = Geometry::new(300).unwrap();
    for (level, index) in [(1usize, 0u64), (0, 0), (0, 2)] {
        let mut q = Part {
            bytes: p.bytes.clone(),
            d: p.d,
            conf: p.conf.clone(),
        };
        let at = (c.hash_offset + geo.position(level, index) * BLOCK as u64) as usize + 5;
        q.bytes[at] ^= 0x80;
        let (_, e) = verify_all(&q, &c, 64).unwrap_err();
        assert!(
            matches!(e, VerifyError::HashBlock(_)),
            "{level}/{index}: {e:?}"
        );
    }
    // unused padding at the end of a hash block is not hashed apart, but part of the block's hash
    let mut q = Part {
        bytes: p.bytes.clone(),
        d: p.d,
        conf: p.conf.clone(),
    };
    let at = (c.hash_offset + geo.position(0, 2) * BLOCK as u64) as usize + BLOCK - 1;
    q.bytes[at] = 1;
    assert!(verify_all(&q, &c, 64).is_err());
}

#[test]
fn a_wrong_root_refuses_the_first_block() {
    let p = make(130, 1, Some(dev_secret()));
    let mut c = verified(&p, true);
    c.root[0] ^= 1;
    assert_eq!(
        verify_all(&p, &c, 64).unwrap_err(),
        (0, VerifyError::HashBlock(1))
    );
}

#[test]
fn out_of_range_and_unreadable_hash_blocks() {
    let p = make(10, 1, Some(dev_secret()));
    let c = verified(&p, true);
    let mut v = Verifier::new(Geometry::new(10).unwrap(), &c.salt, c.root, 8);
    let mut never = |_: u64, _: &mut [u8]| false;
    assert_eq!(
        v.verify(10, &[0u8; BLOCK], &mut never),
        Err(VerifyError::OutOfRange)
    );
    assert_eq!(
        v.verify(0, &[0u8; 100], &mut never),
        Err(VerifyError::OutOfRange)
    );
    assert_eq!(
        v.verify(0, &p.bytes[..BLOCK], &mut never),
        Err(VerifyError::HashRead)
    );
    assert_eq!(v.stats().failures, 3);
}

#[test]
fn signature_rules() {
    let p = make(20, 5, Some(dev_secret()));
    // release build: the development key is not trusted
    let keys = sign::trusted_keys(false);
    let none = if cfg!(feature = "nur-wurzel") {
        SignError::NoTrustedKeys
    } else {
        SignError::UnknownKey
    };
    assert_eq!(
        decide(&facts(&p, false, &keys)),
        Decision::Refused(Refusal::Sign(none))
    );
    // a changed configuration under the old signature
    let mut q = Part {
        bytes: p.bytes.clone(),
        d: p.d,
        conf: p.conf.clone(),
    };
    let at = p.d as usize + 64 + p.conf.iter().position(|b| *b == b'r').unwrap() + 9;
    q.bytes[at] ^= 1;
    let keys = sign::trusted_keys(true);
    assert_eq!(
        decide(&facts(&q, true, &keys)),
        Decision::Refused(Refusal::Sign(SignError::ConfChanged))
    );
    // a flipped signature bit
    let mut q = Part {
        bytes: p.bytes.clone(),
        d: p.d,
        conf: p.conf.clone(),
    };
    let end = p.d as usize + 64 + p.conf.len() + sign::OVERHEAD + p.conf.len() - 1;
    q.bytes[end] ^= 1;
    assert_eq!(
        decide(&facts(&q, true, &keys)),
        Decision::Refused(Refusal::Sign(SignError::BadSignature))
    );
    // a key nobody trusts
    let mut other = make(20, 5, Some([9u8; 32]));
    assert_eq!(
        decide(&facts(&other, true, &keys)),
        Decision::Refused(Refusal::Sign(SignError::UnknownKey))
    );
    // no key built in
    assert_eq!(
        decide(&facts(&p, true, &[])),
        Decision::Refused(Refusal::Sign(SignError::NoTrustedKeys))
    );
    // a damaged header (reserved byte)
    other.bytes[other.d as usize + 20] = 1;
    assert!(matches!(
        decide(&facts(&other, true, &keys)),
        Decision::Refused(Refusal::Header(_))
    ));
}

#[test]
fn missing_or_unsigned_verity_release_refuses_lab_starts_unverified() {
    let unsigned = make(20, 5, None);
    let keys = sign::trusted_keys(false);
    assert_eq!(
        decide(&facts(&unsigned, false, &keys)),
        Decision::Refused(Refusal::Unsigned)
    );
    let lab = sign::trusted_keys(true);
    assert!(matches!(
        decide(&facts(&unsigned, true, &lab)),
        Decision::Unverified(_)
    ));
    let mut none = make(20, 5, None);
    let d = none.d as usize;
    none.bytes[d..d + 4].fill(0);
    assert_eq!(
        decide(&facts(&none, false, &keys)),
        Decision::Refused(Refusal::Missing)
    );
    assert!(matches!(
        decide(&facts(&none, true, &lab)),
        Decision::Unverified(_)
    ));
    // a slot record with a root demands the signed area even in the laboratory
    let mut f = facts(&none, true, &lab);
    f.record_root = Some([1; 32]);
    assert_eq!(decide(&f), Decision::Refused(Refusal::RecordWithoutVerity));
    let mut f = facts(&unsigned, true, &lab);
    f.record_root = Some([1; 32]);
    assert_eq!(decide(&f), Decision::Refused(Refusal::RecordWithoutVerity));
}

#[test]
fn record_root_geometry_and_floor() {
    let p = make(40, 5, Some(dev_secret()));
    let keys = sign::trusted_keys(true);
    let c = verified(&p, true);
    let mut f = facts(&p, true, &keys);
    f.record_root = Some(c.root);
    assert!(matches!(decide(&f), Decision::Verified(_)));
    let mut wrong = c.root;
    wrong[31] ^= 1;
    f.record_root = Some(wrong);
    assert_eq!(decide(&f), Decision::Refused(Refusal::RecordMismatch));
    // partition smaller than the tree; file system size that disagrees with verity.conf
    let mut f = facts(&p, true, &keys);
    f.part_bytes = c.hash_offset + 10;
    assert_eq!(decide(&f), Decision::Refused(Refusal::Geometry));
    let mut f = facts(&p, true, &keys);
    f.data_bytes = Some(39 * BLOCK as u64);
    assert_eq!(decide(&f), Decision::Refused(Refusal::Geometry));
    f.data_bytes = None;
    assert_eq!(decide(&f), Decision::Refused(Refusal::Geometry));
    // floor: equal starts, larger refuses, unreadable refuses
    for (fl, ok) in [(0u64, true), (5, true), (6, false)] {
        let mut f = facts(&p, true, &keys);
        f.floor = Ok(fl);
        assert_eq!(
            matches!(decide(&f), Decision::Verified(_)),
            ok,
            "floor {fl}"
        );
    }
    let mut f = facts(&p, true, &keys);
    f.floor = Err(floor::Corrupt);
    assert_eq!(decide(&f), Decision::Refused(Refusal::Floor));
    let mut f = facts(&p, true, &keys);
    f.floor = Ok(9);
    assert_eq!(
        decide(&f),
        Decision::Refused(Refusal::Rollback {
            signed: 5,
            floor: 9
        })
    );
}

#[test]
fn floor_files_in_the_updaters_format() {
    // sha256("5") – the line the updater writes for 5 (ultar-update monotonic.rs)
    let five = b"5 ef2d127de37b942baad06145e54b0c619a1f22327b2ebbcfbec78f5564afe39d\n";
    assert_eq!(floor::decode(five), Some(5));
    assert_eq!(
        floor::decode(b"05 ef2d127de37b942baad06145e54b0c619a1f22327b2ebbcfbec78f5564afe39d\n"),
        None
    );
    assert_eq!(floor::decode(&five[..five.len() - 1]), None);
    assert_eq!(
        floor::decode(b"6 ef2d127de37b942baad06145e54b0c619a1f22327b2ebbcfbec78f5564afe39d\n"),
        None
    );
    assert_eq!(floor::read(None, None), Ok(0));
    assert_eq!(floor::read(Some(five), None), Ok(5));
    assert_eq!(floor::read(Some(b"junk"), Some(five)), Ok(5));
    assert_eq!(floor::read(Some(b"junk"), None), Err(floor::Corrupt));
    assert_eq!(floor::read(Some(b"junk"), Some(b"")), Err(floor::Corrupt));
}

#[test]
fn loader_floor_is_a_lower_bound_of_the_system_floor() {
    let five = b"5 ef2d127de37b942baad06145e54b0c619a1f22327b2ebbcfbec78f5564afe39d\n";
    // both copies deleted: the loader's floor counts (B-04), without one it stays 0 (first start)
    assert_eq!(floor::effective(floor::read(None, None), Some(7)), Ok(7));
    assert_eq!(floor::effective(floor::read(None, None), None), Ok(0));
    assert_eq!(floor::effective(floor::read(None, None), Some(0)), Ok(0));
    // the larger of the two
    assert_eq!(
        floor::effective(floor::read(Some(five), None), Some(3)),
        Ok(5)
    );
    assert_eq!(
        floor::effective(floor::read(Some(five), None), Some(9)),
        Ok(9)
    );
    // damaged copies are refused whatever the loader says
    assert_eq!(
        floor::effective(floor::read(Some(b"junk"), None), Some(9)),
        Err(floor::Corrupt)
    );
    // through the policy: a system of rollback_index 5 with the copies gone and a loader floor of 6
    let p = make(40, 5, Some(dev_secret()));
    let keys = sign::trusted_keys(true);
    let mut f = facts(&p, true, &keys);
    f.floor = floor::effective(floor::read(None, None), Some(6));
    assert_eq!(
        decide(&f),
        Decision::Refused(Refusal::Rollback {
            signed: 5,
            floor: 6
        })
    );
    f.floor = floor::effective(floor::read(None, None), Some(5));
    assert!(matches!(decide(&f), Decision::Verified(_)));
}

#[test]
fn conf_parsing_is_strict() {
    let c = Conf {
        root: [0xab; 32],
        salt: vec![1, 2, 3],
        data_blocks: 10,
        hash_offset: 40960 + HEADER,
        rollback_index: 9001002,
    };
    let text = conf::render(&c);
    assert_eq!(conf::parse(text.as_bytes()), Some(c.clone()));
    for (from, to) in [
        ("hash_alg=sha256", "hash_alg=sha1"),
        ("data_block_size=4096", "data_block_size=1024"),
        ("rollback_index=9001002", "rollback_index=+9"),
        ("rollback_index=9001002", "rollback_index=09"),
        ("salt=010203", "salt=0102030"),
        ("roothash=ab", "roothash=zz"),
    ] {
        assert_eq!(
            conf::parse(text.replacen(from, to, 1).as_bytes()),
            None,
            "{to}"
        );
    }
    assert_eq!(
        conf::parse(format!("{text}data_blocks=11\n").as_bytes()),
        None,
        "repeated line"
    );
    assert_eq!(
        conf::parse(text.replace("hash_offset=", "x_hash_offset=").as_bytes()),
        None,
        "missing line"
    );
    // an empty salt is allowed (veritysetup --salt -)
    let empty = Conf { salt: vec![], ..c };
    assert_eq!(conf::parse(conf::render(&empty).as_bytes()), Some(empty));
}

#[test]
fn header_round_trip_and_limits() {
    let h = area::encode(b"x=1\n", Some(b"sig")).unwrap();
    assert_eq!(h.len(), HEADER as usize);
    let p = area::parse(&h).unwrap().unwrap();
    assert_eq!((p.conf, p.sig), (&b"x=1\n"[..], Some(&b"sig"[..])));
    assert_eq!(area::parse(&vec![0u8; HEADER as usize]), Ok(None));
    let mut bad = h.clone();
    bad[HEADER as usize - 1] = 1;
    assert!(area::parse(&bad).is_err());
    assert!(area::encode(&[], None).is_none());
    assert!(area::encode(&vec![b'a'; sign::MAX_CONF + 1], None).is_none());
}

#[test]
fn ext4_superblock_locator() {
    let mut sb = vec![0u8; 1024];
    assert_eq!(area::data_bytes(&sb), None);
    sb[0x38..0x3a].copy_from_slice(&0xEF53u16.to_le_bytes());
    sb[0x04..0x08].copy_from_slice(&1001u32.to_le_bytes()); // 1 KiB blocks
    assert_eq!(area::data_bytes(&sb), Some(1004 * 1024)); // rounded up to 4 KiB
    sb[0x60] = 0x80; // 64 bit
    sb[0x150] = 1;
    assert_eq!(
        area::data_bytes(&sb),
        Some(((1u64 << 32) + 1001) * 1024 + 3 * 1024)
    );
    // 2^54 - 4 blocks of 1 KiB end 4 KiB below 2^64: no header fits behind them (found while
    // writing the fuzz target `verity`, tools/fuzz – `d + HEADER` overflowed in the callers)
    sb[0x04..0x08].copy_from_slice(&0xFFFF_FFFCu32.to_le_bytes());
    sb[0x150..0x154].copy_from_slice(&0x003F_FFFFu32.to_le_bytes());
    assert_eq!(area::data_bytes(&sb), None);
    sb[0x150..0x154].copy_from_slice(&0x003F_FFFEu32.to_le_bytes());
    assert_eq!(
        area::data_bytes(&sb),
        Some(u64::MAX - (1 << 32) * 1024 - 4095)
    );
}

#[test]
fn built_in_keys() {
    let release = sign::trusted_keys(false);
    let lab = sign::trusted_keys(true);
    assert_eq!(release.is_empty(), cfg!(feature = "nur-wurzel"));
    assert_eq!(lab.len(), release.len() + 1);
    assert!(lab.contains(&sign::public_of(&dev_secret())));
    assert!(!release.contains(&sign::public_of(&dev_secret())));
}

/// Known answer of `veritysetup format --no-superblock --data-block-size 4096 --hash-block-size 4096
/// --salt 756c74617273616c --data-blocks 300` (cryptsetup 2.7.0) over the blocks of `data_block`:
/// the tree is dm-verity's, byte for byte.
#[test]
fn same_tree_and_root_as_veritysetup() {
    use sha2::{Digest, Sha256};
    let geo = Geometry::new(300).unwrap();
    let (t, root) = tree::build(&geo, &SALT, |b, buf| {
        buf.copy_from_slice(&data_block(b));
        Ok::<(), ()>(())
    })
    .unwrap();
    assert_eq!(
        crate::hex::encode(&root),
        "cfe39502610ff2e9d7dac607976bd0602c6beef48965c9f3ca287a8da9beeb2b"
    );
    assert_eq!(
        crate::hex::encode(&Sha256::digest(&t)),
        "15f63b10d90f15a87eb33959f11ff251e85255596b8687481b79ad006d755a17"
    );
}

/// The second form (OFFEN-PLAN 7.34 b): a subkey the root certified for the role `system`.
mod unter_der_wurzel {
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
}
