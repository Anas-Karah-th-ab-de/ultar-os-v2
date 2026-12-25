//! Host tests of content in the inode: found, taken out, other attributes kept, broken inodes refused.

use super::inline::*;

/// An inode of `size` bytes with the attributes `(prefix, name, value)`.
fn inode(size: usize, attrs: &[(u8, &[u8], &[u8])]) -> Vec<u8> {
    let mut raw = vec![0u8; size];
    raw[128..130].copy_from_slice(&32u16.to_le_bytes());
    raw[160..164].copy_from_slice(&0xEA02_0000u32.to_le_bytes());
    raw[HEAD_AT..HEAD_AT + HEAD].fill(b'h');
    let (first, mut at, mut end) = (164, 164, size);
    for &(kind, name, value) in attrs {
        raw[at] = name.len() as u8;
        raw[at + 1] = kind;
        if !value.is_empty() {
            end -= (value.len() + 3) & !3;
            raw[at + 2..at + 4].copy_from_slice(&((end - first) as u16).to_le_bytes());
            raw[at + 8..at + 12].copy_from_slice(&(value.len() as u32).to_le_bytes());
            raw[end..end + value.len()].copy_from_slice(value);
        }
        raw[at + 12..at + 16].copy_from_slice(&7u32.to_le_bytes());
        raw[at + 16..at + 16 + name.len()].copy_from_slice(name);
        at += (16 + name.len() + 3) & !3;
    }
    raw
}

#[test]
fn the_second_part_is_the_value_of_system_data() {
    let raw = inode(256, &[(1, b"note", b"mine"), (7, b"data", b"and the rest")]);
    assert_eq!(&raw[rest(&raw).unwrap()], b"and the rest");
    // an attribute of the same name with another prefix is not it
    let raw = inode(256, &[(1, b"data", b"mine")]);
    assert!(rest(&raw).unwrap().is_empty());
    // up to 60 bytes: the attribute is there, without a value
    let raw = inode(256, &[(7, b"data", b"")]);
    assert!(rest(&raw).unwrap().is_empty());
}

#[test]
fn taking_it_out_keeps_the_other_attributes() {
    for order in [[0, 1, 2], [2, 0, 1], [1, 2, 0]] {
        let all: [(u8, &[u8], &[u8]); 3] =
            [(1, b"note", b"mine"), (7, b"data", b"and the rest"), (6, b"selinux", b"label")];
        let list: Vec<_> = order.iter().map(|&k| all[k]).collect();
        let mut raw = inode(256, &list);
        take_out(&mut raw).unwrap();
        let kept: Vec<_> = list.iter().copied().filter(|a| a.0 != 7).collect();
        let mut want = inode(256, &kept);
        want[HEAD_AT..HEAD_AT + HEAD].fill(0);
        assert_eq!(raw, want);
        assert!(rest(&raw).unwrap().is_empty());
    }
}

#[test]
fn an_area_full_to_its_end_is_read() {
    // entry (20 bytes), the four zeros behind it and the value take all 92 bytes behind the header
    let raw = inode(256, &[(7, b"data", &[b'x'; 68])]);
    assert_eq!(&raw[rest(&raw).unwrap()], &[b'x'; 68]);
    // without the zeros the list has no end
    let raw = inode(256, &[(7, b"data", &[b'x'; 72])]);
    assert_eq!(rest(&raw), None);
}

#[test]
fn values_over_each_other_are_refused() {
    let mut raw = inode(256, &[(1, b"a", &[b'v'; 28]), (1, b"b", b""), (7, b"data", b"")]);
    // the second names the bytes of the first
    let first = raw[166..176].to_vec();
    raw[186..196].copy_from_slice(&first);
    assert!(rest(&raw).is_some());
    let before = raw.clone();
    assert_eq!(take_out(&mut raw), None);
    assert_eq!(raw, before);
}

#[test]
fn a_change_in_place_takes_the_check_value() {
    let mut raw = inode(256, &[(1, b"note", b"mine"), (7, b"data", b"and the rest")]);
    changed(&mut raw);
    // the entry before it keeps its own
    assert_eq!((raw[176], raw[164 + 20 + 12]), (7, 0));
}

#[test]
fn broken_inodes_are_refused() {
    let good = inode(256, &[(7, b"data", b"and the rest")]);
    // no attributes at all, a value past the inode, a value in another inode, a name past the inode
    for (at, bytes) in [(160, [0u8, 0, 0, 0]), (166, [250, 0, 0, 0]), (168, [9, 0, 0, 0]), (172, [0xFF; 4])] {
        let mut raw = good.clone();
        raw[at..at + 4].copy_from_slice(&bytes);
        assert_eq!(rest(&raw), None, "byte {at}");
        let before = raw.clone();
        assert_eq!(take_out(&mut raw), None);
        assert_eq!(raw, before);
    }
    let mut raw = good.clone();
    raw[164] = 255;
    assert_eq!(rest(&raw), None);
    // fields that reach past the inode, and an inode without any
    let mut raw = good;
    raw[128..130].copy_from_slice(&u16::MAX.to_le_bytes());
    assert_eq!(rest(&raw), None);
    assert_eq!(rest(&[0; 128]), None);
}
