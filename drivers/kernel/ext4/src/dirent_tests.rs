//! Host tests of the directory block walk: valid blocks as before, broken ones without a panic.

use super::dirent::*;

/// A block of `bs` bytes with the entries `(inode, record length, name)` one after the other.
fn block(bs: usize, entries: &[(u32, u16, &[u8])]) -> Vec<u8> {
    let mut b = vec![0u8; bs];
    let mut o = 0;
    for &(ino, rec, name) in entries {
        b[o..o + 4].copy_from_slice(&ino.to_le_bytes());
        b[o + 4..o + 6].copy_from_slice(&rec.to_le_bytes());
        b[o + 6] = name.len() as u8;
        b[o + 8..o + 8 + name.len()].copy_from_slice(name);
        o += rec as usize;
    }
    b
}

#[test]
fn new_entry_goes_behind_the_last_one() {
    // "." (12) and ".." taking the rest of a 1 KiB block without checksum tail
    let b = block(1024, &[(2, 12, b"."), (2, 1012, b"..")]);
    let s = slot(&b, 1024, entry_len(5)).expect("room");
    assert_eq!(s, Slot { at: 12, used: 12, rec: 1012 });
    assert_eq!(s.new_entry(), (24, 1000));
}

#[test]
fn a_free_entry_is_taken_whole() {
    let b = block(1024, &[(0, 1024, b"")]);
    assert_eq!(slot(&b, 1024, entry_len(3)), Some(Slot { at: 0, used: 0, rec: 1024 }));
}

#[test]
fn record_past_the_block_is_no_room() {
    // without a checksum tail the record of the last entry reaches 12 bytes past the block: the
    // writer would have written the new entry there (a kernel stop)
    let b = block(1024, &[(2, 12, b"."), (2, 1012, b"..")]);
    let mut broken = b.clone();
    broken[16..18].copy_from_slice(&1024u16.to_le_bytes());
    assert_eq!(slot(&broken, 1024, entry_len(5)), None);
    // with a tail (end = bs - 12) a record up to the block's end stays allowed, as before
    assert!(slot(&b, 1012, entry_len(5)).is_some());
}

#[test]
fn broken_records_end_the_walk() {
    let mut b = vec![0u8; 1024];
    b[0..4].copy_from_slice(&5u32.to_le_bytes());
    // record length 0 and 4: shorter than a header
    for rec in [0u16, 4] {
        b[4..6].copy_from_slice(&rec.to_le_bytes());
        assert_eq!(slot(&b, 1024, 12), None);
        assert_eq!(find(&b, 1024, b"x"), None);
    }
    // a block shorter than `end` says
    assert_eq!(slot(&b[..6], 1024, 12), None);
    assert_eq!(find(&b[..6], 1024, b"x"), None);
}

#[test]
fn find_names_entry_and_predecessor() {
    let b = block(1024, &[(2, 12, b"."), (2, 12, b".."), (12, 1000, b"datei")]);
    assert_eq!(find(&b, 1024, b"datei"), Some(Found { at: 24, prev: Some(12), ino: 12, rec: 1000 }));
    assert_eq!(find(&b, 1024, b"."), Some(Found { at: 0, prev: None, ino: 2, rec: 12 }));
    assert_eq!(find(&b, 1024, b"fehlt"), None);
}

#[test]
fn a_name_past_the_block_does_not_match() {
    // the last entry claims a 255-byte name 8 bytes before the end of the block
    let mut b = block(1024, &[(2, 1016, b".")]);
    b[1016..1020].copy_from_slice(&7u32.to_le_bytes());
    b[1020..1022].copy_from_slice(&8u16.to_le_bytes());
    b[1022] = 255;
    b[0..4].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(find(&b, 1024, &[0u8; 255]), None);
    assert_eq!(find(&b, 1024, b""), None);
}

#[test]
fn deleted_entries_are_skipped_by_find() {
    let b = block(1024, &[(0, 12, b"weg"), (9, 1012, b"weg")]);
    assert_eq!(find(&b, 1024, b"weg").map(|f| (f.at, f.prev, f.ino)), Some((12, Some(0), 9)));
}

#[test]
fn find_by_takes_the_first_name_that_fits() {
    let b = block(1024, &[(2, 12, b"."), (0, 16, b"datei"), (11, 16, b"DATEI"), (12, 980, b"Datei")]);
    let is = |n: &[u8]| n.eq_ignore_ascii_case(b"datei");
    assert_eq!(find_by(&b, 1024, is).map(|f| (f.at, f.ino)), Some((28, 11)));
    assert_eq!(find_by(&b, 1024, |n| n.is_empty()), None);
}
