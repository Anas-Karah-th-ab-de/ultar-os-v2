//! Host tests of the HTree hash (values from `debugfs dx_hash`, e2fsprogs 1.47.0) and the index
//! block helpers.

use super::htree::*;

/// `-s 11111111-2222-3333-4444-555555555555` as the superblock stores it (little-endian words).
const SEED: [u32; 4] = [0x1111_1111, 0x3333_2222, 0x5555_4444, 0x5555_5555];

#[test]
fn the_hash_is_the_one_debugfs_computes() {
    let long = "a_rather_long_filename_with_more_than_32_bytes_in_it.txt";
    let umlaut = "ÄÖü-ümlaute";
    for (name, legacy, md4, tea) in [
        ("hello.txt", 0x65a0_5776, 0x8d4f_0414, 0xf97f_49a0),
        (long, 0x7b25_d1d6, 0xb067_5ce4, 0x0e52_fa7e),
        (umlaut, 0xfdd4_34ca, 0xe404_84be, 0xd080_bca0),
        ("x", 0xb26f_0bdc, 0x2e6e_2b62, 0x6414_2626),
    ] {
        let h = |v| name_hash(v, false, SEED, name.as_bytes()).unwrap();
        assert_eq!((h(LEGACY), h(HALF_MD4), h(TEA)), (legacy, md4, tea), "{name}");
    }
    // an all-zero seed means Linux's default seed
    assert_eq!(name_hash(HALF_MD4, false, [0; 4], b"hello.txt"), Some(0xa26e_1d86));
    // unsigned differs only for bytes above 0x7f
    assert_eq!(name_hash(TEA, true, SEED, b"x"), name_hash(TEA, false, SEED, b"x"));
    assert_ne!(name_hash(TEA, true, SEED, umlaut.as_bytes()), name_hash(TEA, false, SEED, umlaut.as_bytes()));
    assert_eq!(name_hash(9, false, SEED, b"x"), None);
}

fn root_block(bs: usize, entries: &[(u32, u32)], limit: usize) -> Vec<u8> {
    let mut b = vec![0u8; bs];
    b[0..4].copy_from_slice(&2u32.to_le_bytes());
    b[4..6].copy_from_slice(&12u16.to_le_bytes());
    b[6] = 1;
    b[7] = 2;
    b[8] = b'.';
    b[12..16].copy_from_slice(&2u32.to_le_bytes());
    b[16..18].copy_from_slice(&((bs - 12) as u16).to_le_bytes());
    b[18] = 2;
    b[19] = 2;
    b[20..22].copy_from_slice(b"..");
    b[28] = HALF_MD4;
    b[29] = 8;
    b[32..34].copy_from_slice(&(limit as u16).to_le_bytes());
    b[34..36].copy_from_slice(&(entries.len() as u16).to_le_bytes());
    for (i, &(h, blk)) in entries.iter().enumerate() {
        if i > 0 {
            b[32 + i * 8..36 + i * 8].copy_from_slice(&h.to_le_bytes());
        }
        b[36 + i * 8..40 + i * 8].copy_from_slice(&blk.to_le_bytes());
    }
    b
}

#[test]
fn a_root_is_read_searched_and_takes_an_entry() {
    let mut b = root_block(1024, &[(0, 1), (0x4000_0000, 2), (0x8000_0000, 3)], 123);
    assert_eq!(root(&b), Some((HALF_MD4, 0, 32)));
    assert_eq!(counts(&b, 32, 8), Some((123, 3)));
    assert_eq!(find(&b, 32, 3, 0x1234), Some(0));
    assert_eq!(find(&b, 32, 3, 0x4000_0000), Some(1));
    assert_eq!(find(&b, 32, 3, 0x7fff_fffe), Some(1));
    assert_eq!(find(&b, 32, 3, 0xffff_fffc), Some(2));
    insert(&mut b, 32, 1, 0x6000_0000, 4).unwrap();
    assert_eq!(counts(&b, 32, 8), Some((123, 4)));
    let all: Vec<_> = (0..4).map(|i| entry(&b, 32, i).unwrap()).collect();
    assert_eq!(all, vec![(0, 1), (0x4000_0000, 2), (0x6000_0000, 4), (0x8000_0000, 3)]);
    assert_eq!(find(&b, 32, 4, 0x6000_0002), Some(2));
}

#[test]
fn broken_index_blocks_are_refused() {
    // a limit that reaches past the block, a count above the limit, a full one
    let b = root_block(1024, &[(0, 1)], 200);
    assert_eq!(counts(&b, 32, 8), None);
    let mut b = root_block(1024, &[(0, 1), (5, 2)], 1);
    assert_eq!(counts(&b, 32, 8), None);
    let mut full = root_block(1024, &[(0, 1), (5, 2)], 2);
    assert_eq!(insert(&mut full, 32, 1, 9, 3), None);
    // not a root: wrong "." record, three levels, other info length
    b[4] = 16;
    assert_eq!(root(&b), None);
    let mut b = root_block(1024, &[(0, 1)], 10);
    b[30] = 3;
    assert_eq!(root(&b), None);
    let mut b = root_block(1024, &[(0, 1)], 10);
    b[29] = 12;
    assert_eq!(root(&b), None);
    // a node: an empty record over the whole block
    let mut n = vec![0u8; 1024];
    n[4..6].copy_from_slice(&1024u16.to_le_bytes());
    assert!(is_node(&n));
    n[0] = 1;
    assert!(!is_node(&n));
}

#[test]
fn leaves_are_read_packed_and_split_on_a_hash_boundary() {
    let names: [&[u8]; 3] = [b"alpha", b"beta", b"gamma-longer-name"];
    let entries: Vec<(u32, u8, &[u8])> = names.iter().enumerate().map(|(i, n)| (10 + i as u32, 1, *n)).collect();
    let blk = pack(&entries, 1012, 1024).unwrap();
    let back = live(&blk, 1012).unwrap();
    assert_eq!(back.len(), 3);
    assert_eq!((back[2].0, back[2].2.as_slice()), (12, &b"gamma-longer-name"[..]));
    assert_eq!(super::dirent::slot(&blk, 1012, 16).map(|s| s.at), Some(entry_offset_of_last(&names)));
    // empty block: one free record to the end; too much does not fit
    assert_eq!(live(&pack(&[], 1012, 1024).unwrap(), 1012).unwrap().len(), 0);
    let many: Vec<(u32, u8, &[u8])> = (0..100).map(|i| (i + 1, 1, &b"twelve-bytes"[..])).collect();
    assert_eq!(pack(&many, 1012, 1024), None);
    // split near half the bytes, never inside equal hashes
    assert_eq!(split_at(&[(1, 10), (2, 10), (3, 10), (4, 10)]), Some(2));
    assert_eq!(split_at(&[(1, 10), (2, 10), (2, 10), (4, 10)]), Some(1));
    assert_eq!(split_at(&[(7, 10), (7, 10), (7, 10)]), None);
    assert_eq!(split_at(&[(1, 100), (2, 4), (3, 4)]), Some(1));
}

fn entry_offset_of_last(names: &[&[u8]]) -> usize {
    names[..names.len() - 1].iter().map(|n| super::dirent::entry_len(n.len())).sum()
}

#[test]
fn index_blocks_are_made_and_rewritten() {
    let list = [(0, 1), (0x10, 2), (0x20, 3)];
    let n = node(1024, 8, &list).unwrap();
    assert!(is_node(&n));
    assert_eq!(counts(&n, 8, 8), Some((126, 3)));
    assert_eq!(entries(&n, 8, 8).unwrap(), list.to_vec());
    let mut r = root_block(1024, &[(0, 1), (5, 2), (9, 3)], 10);
    set_entries(&mut r, 32, &[(0, 7)]).unwrap();
    assert_eq!(entries(&r, 32, 8).unwrap(), vec![(0, 7)]);
    assert_eq!(&r[40..48], &[0u8; 8], "the entries past the count are cleared");
    assert_eq!(set_entries(&mut r, 32, &[(0, 1); 11]), None);
    assert_eq!(set_entries(&mut r, 32, &[]), None);
}
