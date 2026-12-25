//! Files and folders whose bytes lie in their inode (the feature `inline_data`, OFFEN-PLAN 3.9): the first
//! [`HEAD`] of them where other inodes have their map of blocks, the rest as the value of the attribute
//! `system.data` behind the inode's fields. In a folder both parts hold entries of their own, the first
//! one after the number of the folder above ([`PARENT`] bytes).
//!
//! The inode comes from the disk and is not trusted: whatever reaches past its end ends the walk.

use alloc::vec::Vec;
use core::ops::Range;

/// Where the first part lies in an inode, and how many bytes it has.
pub const HEAD_AT: usize = 40;
/// See [`HEAD_AT`].
pub const HEAD: usize = 60;
/// Bytes of the number of the folder above, in front of a folder's first entries.
pub const PARENT: usize = 4;
/// The fields every inode has end here; `i_extra_isize`, the length of those behind, comes first there.
const FIELDS: usize = 128;
const MAGIC: u32 = 0xEA02_0000;
/// An attribute without its name.
const ENTRY: usize = 16;
/// `system.data`: the number of the prefix `system.` and what follows it.
const DATA: (u8, &[u8]) = (7, b"data");

/// One attribute: its bytes (without the value) and where its value lies, both from the inode's start.
struct Attr {
    at: Range<usize>,
    value: Range<usize>,
    data: bool,
}

fn num(b: &[u8], at: usize, n: usize) -> Option<usize> {
    let bytes = b.get(at..at.checked_add(n)?)?;
    Some(bytes.iter().rev().fold(0, |v, &x| v << 8 | usize::from(x)))
}

/// Where the attributes of the inode `raw` begin, and all of them.
fn attrs(raw: &[u8]) -> Option<(usize, Vec<Attr>)> {
    let first = FIELDS + num(raw, FIELDS, 2)? + 4;
    if num(raw, first - 4, 4)? != MAGIC as usize {
        return None;
    }
    let (mut out, mut at) = (Vec::new(), first);
    // (four zeros end the list, always)
    while num(raw, at, 4)? != 0 {
        let (name, kind) = (num(raw, at, 1)?, num(raw, at + 1, 1)? as u8);
        let (offset, elsewhere, len) = (num(raw, at + 2, 2)?, num(raw, at + 4, 4)?, num(raw, at + 8, 4)?);
        let end = at + ((ENTRY + name + 3) & !3);
        let value = if len == 0 { first..first } else { first + offset..(first + offset).checked_add(len)? };
        let data = (kind, raw.get(at + ENTRY..at + ENTRY + name)?) == DATA;
        // (a value in an inode of its own: `ea_inode`, never the content of a file)
        if elsewhere != 0 || end > raw.len() || value.end > raw.len() {
            return None;
        }
        out.push(Attr { at: at..end, value, data });
        at = end;
    }
    Some((first, out))
}

/// Where the second part lies in the inode `raw` (empty: there is none). `None`: the inode is broken.
pub fn rest(raw: &[u8]) -> Option<Range<usize>> {
    let (first, all) = attrs(raw)?;
    Some(all.into_iter().find(|a| a.data).map_or(first..first, |a| a.value))
}

/// The second part of `raw` was changed where it lies: its attribute has no check value any more (Linux writes
/// none for an attribute in an inode; one that is there must fit).
pub fn changed(raw: &mut [u8]) {
    let at = attrs(raw).and_then(|(_, all)| all.into_iter().find(|a| a.data).map(|a| a.at.start));
    if let Some(hash) = at.and_then(|at| raw.get_mut(at + 12..at + 16)) {
        hash.fill(0);
    }
}

/// Takes the content out of the inode `raw`; its other attributes stay. `None`: the inode is broken (it
/// is as it was).
pub fn take_out(raw: &mut [u8]) -> Option<()> {
    let (first, all) = attrs(raw)?;
    let kept: Vec<(Vec<u8>, Vec<u8>)> =
        all.into_iter().filter(|a| !a.data).map(|a| (raw[a.at].to_vec(), raw[a.value].to_vec())).collect();
    // (values that lie over each other take more room one after the other)
    let need = kept.iter().map(|(entry, value)| entry.len() + ((value.len() + 3) & !3)).sum::<usize>();
    if need + 4 > raw.len() - first {
        return None;
    }
    raw[HEAD_AT..HEAD_AT + HEAD].fill(0);
    raw[first..].fill(0);
    // entries from the front, values from the end, each at a multiple of four
    let (mut at, mut end) = (first, first + ((raw.len() - first) & !3));
    for (entry, value) in kept {
        raw[at..at + entry.len()].copy_from_slice(&entry);
        if !value.is_empty() {
            end -= (value.len() + 3) & !3;
            raw[end..end + value.len()].copy_from_slice(&value);
            raw[at + 2..at + 4].copy_from_slice(&((end - first) as u16).to_le_bytes());
        }
        at += entry.len();
    }
    Some(())
}
