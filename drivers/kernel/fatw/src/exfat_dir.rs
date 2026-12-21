//! exFAT directories: entry sets (a file entry, its stream extension, its name entries) with
//! their checksum, and the name hash over the volume's up-case table.

use crate::common::{le16, le32, le64, put16, put32, put64};
use alloc::string::String;
use alloc::vec::Vec;

pub(crate) const FILE: u8 = 0x85;
pub(crate) const STREAM: u8 = 0xC0;
pub(crate) const NAME: u8 = 0xC1;
pub(crate) const BITMAP: u8 = 0x81;
pub(crate) const UPCASE: u8 = 0x82;
/// Attribute of a folder.
pub(crate) const DIR: u16 = 0x10;
/// Most slots of one folder that are read.
pub(crate) const MAX_SLOTS: usize = 1 << 20;

/// One file or folder: where its set lies and what its stream names.
#[derive(Clone, Debug)]
pub(crate) struct XEnt {
    pub(crate) name: String,
    pub(crate) attr: u16,
    pub(crate) first: u32,
    pub(crate) size: u64,
    pub(crate) valid: u64,
    /// The clusters follow each other without the table.
    pub(crate) contiguous: bool,
    pub(crate) slot: usize,
    pub(crate) count: usize,
}

impl XEnt {
    pub(crate) fn dir(&self) -> bool {
        self.attr & DIR != 0
    }
}

/// A folder as read.
pub(crate) struct XListing {
    pub(crate) raw: Vec<u8>,
    pub(crate) at: Vec<u64>,
    pub(crate) ents: Vec<XEnt>,
    /// Slots in use that belong to no whole entry set (a write stopped half way).
    pub(crate) orphans: Vec<usize>,
    /// The allocation bitmap's and up-case table's entries (root only): (type, first, length).
    pub(crate) system: Vec<(u8, u32, u64)>,
    /// Slots behind the end marker that are not empty (a set written from its end that a stop
    /// cut before its first slot, which was the end marker): the repair empties them.
    pub(crate) after_end: Vec<usize>,
}

/// The checksum of an entry set (`set`: its slots one after the other).
pub(crate) fn set_sum(set: &[u8]) -> u16 {
    set.iter()
        .enumerate()
        .filter(|(i, _)| *i != 2 && *i != 3)
        .fold(0u16, |s, (_, b)| {
            s.rotate_right(1).wrapping_add(u16::from(*b))
        })
}

/// The hash of a name over its up-cased units.
pub(crate) fn name_hash(units: &[u16], upcase: &[u16]) -> u16 {
    units.iter().fold(0u16, |mut h, u| {
        let up = upcase.get(*u as usize).copied().unwrap_or(*u);
        for b in up.to_le_bytes() {
            h = h.rotate_right(1).wrapping_add(u16::from(b));
        }
        h
    })
}

impl XListing {
    pub(crate) fn parse(raw: Vec<u8>, at: Vec<u64>) -> XListing {
        let mut l = XListing {
            raw,
            at,
            ents: Vec::new(),
            orphans: Vec::new(),
            system: Vec::new(),
            after_end: Vec::new(),
        };
        let n = l.at.len();
        let mut i = 0;
        while i < n {
            let t = l.raw[i * 32];
            if t == 0 {
                l.after_end = (i + 1..n)
                    .filter(|k| l.raw[k * 32..k * 32 + 32].iter().any(|b| *b != 0))
                    .collect();
                break;
            }
            if t & 0x80 == 0 {
                i += 1;
                continue;
            }
            match t {
                FILE => i += l.file_set(i),
                BITMAP | UPCASE => {
                    let e = &l.raw[i * 32..i * 32 + 32];
                    l.system.push((t, le32(e, 20), le64(e, 24)));
                    i += 1;
                }
                STREAM | NAME => {
                    l.orphans.push(i);
                    i += 1;
                }
                _ => i += 1,
            }
        }
        l
    }

    /// The set at slot `i`: an entry when it is whole, else its slots are orphans. Gives the
    /// slots it took.
    fn file_set(&mut self, i: usize) -> usize {
        let count = usize::from(self.raw[i * 32 + 1]);
        let end = i + 1 + count;
        let ok_shape = (2..=18).contains(&count) && end <= self.at.len();
        let set = if ok_shape {
            &self.raw[i * 32..end * 32]
        } else {
            &self.raw[i * 32..i * 32 + 32]
        };
        let whole = ok_shape
            && set[32] == STREAM
            && (2..=count).all(|k| set[k * 32] == NAME)
            && set_sum(set) == le16(set, 2);
        if !whole {
            // the in-use slots that follow and are no file entry belong to the broken set
            let mut k = i + 1;
            self.orphans.push(i);
            while k < self.at.len() && k <= i + 18 && matches!(self.raw[k * 32], STREAM | NAME) {
                self.orphans.push(k);
                k += 1;
            }
            return k - i;
        }
        let s = &set[32..64];
        let len = usize::from(s[3]);
        let units: Vec<u16> = (0..len)
            .map(|u| le16(set, 64 + (u / 15) * 32 + 2 + (u % 15) * 2))
            .collect();
        self.ents.push(XEnt {
            name: String::from_utf16_lossy(&units),
            attr: le16(set, 4),
            first: le32(s, 20),
            size: le64(s, 24),
            valid: le64(s, 8),
            contiguous: s[1] & 2 != 0,
            slot: i,
            count: count + 1,
        });
        count + 1
    }

    /// The entry named `n`.
    pub(crate) fn find(&self, n: &str) -> Option<&XEnt> {
        self.ents.iter().find(|e| crate::name::same(&e.name, n))
    }

    /// The first run of `n` unused slots.
    pub(crate) fn free_run(&self, n: usize) -> Option<usize> {
        let mut run = 0;
        let mut ended = false;
        for i in 0..self.at.len() {
            let t = self.raw[i * 32];
            ended |= t == 0;
            if ended || t & 0x80 == 0 {
                run += 1;
                if run == n {
                    return Some(i + 1 - n);
                }
            } else {
                run = 0;
            }
        }
        None
    }

    pub(crate) fn past_end(&self, i: usize) -> bool {
        (0..=i.min(self.at.len().saturating_sub(1))).any(|k| self.raw[k * 32] == 0)
    }
}

/// What an entry set says about its data.
pub(crate) struct Stream {
    pub(crate) first: u32,
    pub(crate) size: u64,
    pub(crate) valid: u64,
}

/// The slots of a new entry set (file entry, stream extension, names), checksum set.
pub(crate) fn entry_set(
    units: &[u16],
    attr: u16,
    st: &Stream,
    upcase: &[u16],
    stamp: u32,
) -> Vec<u8> {
    let names = units.len().div_ceil(15);
    let mut set = alloc::vec![0u8; (2 + names) * 32];
    set[0] = FILE;
    set[1] = (1 + names) as u8;
    put16(&mut set, 4, attr);
    for at in [8, 12, 16] {
        put32(&mut set, at, stamp);
    }
    set_stream(&mut set, st);
    set[32 + 3] = units.len() as u8;
    put16(&mut set, 32 + 4, name_hash(units, upcase));
    for (k, u) in units.iter().enumerate() {
        let e = 64 + (k / 15) * 32;
        set[e] = NAME;
        put16(&mut set, e + 2 + (k % 15) * 2, *u);
    }
    for k in 0..names {
        set[64 + k * 32] = NAME;
    }
    let sum = set_sum(&set);
    put16(&mut set, 2, sum);
    set
}

/// Puts first cluster and lengths into the stream extension of `set` (FAT chain, allocation
/// possible) and the checksum anew.
pub(crate) fn set_stream(set: &mut [u8], st: &Stream) {
    set[32] = STREAM;
    set[33] = 0x01;
    put64(set, 32 + 8, st.valid);
    put32(set, 32 + 20, st.first);
    put64(set, 32 + 24, st.size);
    let sum = set_sum(set);
    put16(set, 2, sum);
}
