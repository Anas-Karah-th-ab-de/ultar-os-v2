//! FAT directories: the 32-byte entries, long names spread over several of them, and the
//! entries a new name needs.

use crate::common::{le16, le32, put16, put32};
use crate::name;
use alloc::string::String;
use alloc::vec::Vec;

/// Attribute of a long-name entry.
pub(crate) const LONG: u8 = 0x0F;
/// Attribute of a folder.
pub(crate) const DIR: u8 = 0x10;
/// Attribute of the volume label.
pub(crate) const LABEL: u8 = 0x08;
/// First byte of a slot that is free.
pub(crate) const FREE: u8 = 0xE5;
/// Most slots of one folder (the format's own bound: 65 536 entries).
pub(crate) const MAX_SLOTS: usize = 65_536;

/// One file or folder of a directory.
#[derive(Clone, Debug)]
pub(crate) struct Ent {
    pub(crate) name: String,
    pub(crate) attr: u8,
    pub(crate) first: u32,
    pub(crate) size: u32,
    /// The slot of the short entry, and of its long-name entries.
    pub(crate) slot: usize,
    pub(crate) lfn: Vec<usize>,
}

impl Ent {
    pub(crate) fn dir(&self) -> bool {
        self.attr & DIR != 0
    }

    pub(crate) fn dot(&self) -> bool {
        self.name == "." || self.name == ".."
    }
}

/// A directory as read: its raw slots, where each lies on the disk, what they hold.
pub(crate) struct Listing {
    pub(crate) raw: Vec<u8>,
    pub(crate) at: Vec<u64>,
    pub(crate) ents: Vec<Ent>,
    /// Long-name slots that belong to no short entry (a write stopped half way).
    pub(crate) orphans: Vec<usize>,
    /// Short names in use (for aliases).
    pub(crate) shorts: Vec<[u8; 11]>,
}

/// The 13 places of name characters in a long-name entry.
const LFN_AT: [usize; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

struct Pending {
    slots: Vec<usize>,
    parts: Vec<Vec<u16>>,
    next: u8,
    sum: u8,
}

impl Listing {
    pub(crate) fn parse(raw: Vec<u8>, at: Vec<u64>) -> Listing {
        let mut l = Listing {
            raw,
            at,
            ents: Vec::new(),
            orphans: Vec::new(),
            shorts: Vec::new(),
        };
        let mut pending: Option<Pending> = None;
        for i in 0..l.at.len() {
            let e = &l.raw[i * 32..i * 32 + 32];
            if e[0] == 0 {
                break;
            }
            if e[0] == FREE {
                l.drop_pending(&mut pending);
                continue;
            }
            if e[11] & 0x3F == LONG {
                l.long_slot(&mut pending, i);
                continue;
            }
            l.short_slot(&mut pending, i);
        }
        l.drop_pending(&mut pending);
        l
    }

    fn drop_pending(&mut self, pending: &mut Option<Pending>) {
        if let Some(p) = pending.take() {
            self.orphans.extend(p.slots);
        }
    }

    fn long_slot(&mut self, pending: &mut Option<Pending>, i: usize) {
        let e = &self.raw[i * 32..i * 32 + 32];
        let (ord, sum) = (e[0], e[13]);
        let chars: Vec<u16> = LFN_AT.iter().map(|o| le16(e, *o)).collect();
        if ord & 0x40 != 0 {
            self.drop_pending(pending);
            let n = ord & 0x1F;
            if n == 0 || n > 20 {
                self.orphans.push(i);
                return;
            }
            *pending = Some(Pending {
                slots: alloc::vec![i],
                parts: alloc::vec![chars],
                next: n - 1,
                sum,
            });
            return;
        }
        match pending {
            Some(p) if p.next > 0 && ord == p.next && sum == p.sum => {
                p.slots.push(i);
                p.parts.push(chars);
                p.next -= 1;
            }
            _ => {
                self.drop_pending(pending);
                self.orphans.push(i);
            }
        }
    }

    fn short_slot(&mut self, pending: &mut Option<Pending>, i: usize) {
        let e = &self.raw[i * 32..i * 32 + 32];
        let mut short = [0u8; 11];
        short.copy_from_slice(&e[..11]);
        let attr = e[11];
        let first = u32::from(le16(e, 20)) << 16 | u32::from(le16(e, 26));
        let size = le32(e, 28);
        self.shorts.push(short);
        let long = match pending.take() {
            Some(p) if p.next == 0 && p.sum == name::checksum(&short) => Some(p),
            other => {
                if let Some(p) = other {
                    self.orphans.extend(p.slots);
                }
                None
            }
        };
        if attr & LABEL != 0 && attr & DIR == 0 {
            if let Some(p) = long {
                self.orphans.extend(p.slots);
            }
            return;
        }
        let (text, lfn) = match long {
            Some(p) => {
                let units: Vec<u16> = p
                    .parts
                    .iter()
                    .rev()
                    .flatten()
                    .copied()
                    .take_while(|u| *u != 0)
                    .collect();
                (String::from_utf16_lossy(&units), p.slots)
            }
            None => (name::short_text(&short, e[12]), Vec::new()),
        };
        self.ents.push(Ent {
            name: text,
            attr,
            first,
            size,
            slot: i,
            lfn,
        });
    }

    /// The entry named `n` (not `.` or `..`).
    pub(crate) fn find(&self, n: &str) -> Option<&Ent> {
        self.ents
            .iter()
            .find(|e| !e.dot() && name::same(&e.name, n))
    }

    /// The first run of `n` free slots (`None`: the folder must grow).
    pub(crate) fn free_run(&self, n: usize) -> Option<usize> {
        let mut run = 0;
        let mut ended = false;
        for i in 0..self.at.len() {
            let b = self.raw[i * 32];
            ended |= b == 0;
            if ended || b == FREE {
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

    /// Whether slot `i` lies behind the end marker (or is it).
    pub(crate) fn past_end(&self, i: usize) -> bool {
        (0..=i.min(self.at.len().saturating_sub(1))).any(|k| self.raw[k * 32] == 0)
    }
}

/// The short entry of a file or folder.
pub(crate) fn short_entry(
    short: &[u8; 11],
    attr: u8,
    (first, size): (u32, u32),
    (date, time): (u16, u16),
) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(short);
    e[11] = attr;
    put16(&mut e, 14, time);
    put16(&mut e, 16, date);
    put16(&mut e, 18, date);
    put16(&mut e, 22, time);
    put16(&mut e, 24, date);
    set_first(&mut e, first);
    put32(&mut e, 28, size);
    e
}

pub(crate) fn set_first(e: &mut [u8], first: u32) {
    put16(e, 20, (first >> 16) as u16);
    put16(e, 26, first as u16);
}

/// The long-name entries of `units` for the short name `short`, in the order they lie on the
/// disk (the last part first).
pub(crate) fn long_entries(units: &[u16], short: &[u8; 11]) -> Vec<[u8; 32]> {
    let n = units.len().div_ceil(13);
    let sum = name::checksum(short);
    (1..=n)
        .rev()
        .map(|k| {
            let mut e = [0u8; 32];
            e[0] = k as u8 | if k == n { 0x40 } else { 0 };
            e[11] = LONG;
            e[13] = sum;
            for (j, o) in LFN_AT.iter().enumerate() {
                let idx = (k - 1) * 13 + j;
                let u = match idx.cmp(&units.len()) {
                    core::cmp::Ordering::Less => units[idx],
                    core::cmp::Ordering::Equal => 0,
                    core::cmp::Ordering::Greater => 0xFFFF,
                };
                put16(&mut e, *o, u);
            }
            e
        })
        .collect()
}
