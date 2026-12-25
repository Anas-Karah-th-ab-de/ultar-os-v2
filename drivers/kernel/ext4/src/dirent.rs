//! Entries of one ext4 directory block (linear directories, no HTree): where a new entry fits and
//! where a name lies. The block comes from the disk and is not trusted: a record length or a name
//! length that reaches past the block ends the walk or does not match – never an index past the
//! block (SECURITY-AUDIT K-07).
//!
//! An entry: inode (4 bytes), record length (2), name length (1), file type (1), name. Records
//! are 4-byte aligned; with `metadata_csum` the last 12 bytes of the block are the checksum tail.

/// Bytes an entry with a name of `name_len` bytes takes (header and name, 4-byte aligned).
pub fn entry_len(name_len: usize) -> usize {
    (8 + name_len + 3) & !3
}

/// Where a new entry fits (see [`slot`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// Offset of the entry whose record takes the new one.
    pub at: usize,
    /// Bytes of that record the entry itself keeps (0: the entry is free and is replaced).
    pub used: usize,
    /// Record length of that entry; `at + rec` lies inside the block.
    pub rec: usize,
}

impl Slot {
    /// Offset and record length of the new entry.
    pub fn new_entry(&self) -> (usize, usize) {
        (self.at + self.used, self.rec - self.used)
    }
}

fn u16_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_le_bytes([*b.get(o)?, *b.get(o + 1)?]) as usize)
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}

/// The first entry of `blk` whose record has room for a new entry of `need` bytes
/// ([`entry_len`]). Entries start below `end` (the block size, or the start of the checksum
/// tail); a record may reach up to 12 bytes past `end` but never past the block. `None`: no room
/// (or a broken record ends the walk).
pub fn slot(blk: &[u8], end: usize, need: usize) -> Option<Slot> {
    let limit = end.saturating_add(12).min(blk.len());
    let mut o = 0usize;
    while o + 8 <= end.min(blk.len()) {
        let ino = u32_at(blk, o)?;
        let rec = u16_at(blk, o + 4)?;
        if rec < 8 || o + rec > limit {
            return None;
        }
        let used = if ino == 0 { 0 } else { entry_len(*blk.get(o + 6)? as usize) };
        if rec.saturating_sub(used) >= need {
            return Some(Slot { at: o, used, rec });
        }
        o += rec;
    }
    None
}

/// An entry found by [`find`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    /// Offset of the entry.
    pub at: usize,
    /// Offset of the entry before it in the same block, if any.
    pub prev: Option<usize>,
    /// Its inode number.
    pub ino: u32,
    /// Its record length.
    pub rec: usize,
}

/// The entry (in use) named `name` in `blk`, entries starting below `end`. A name that reaches
/// past the block does not match.
pub fn find(blk: &[u8], end: usize, name: &[u8]) -> Option<Found> {
    find_by(blk, end, |n| n == name)
}

/// The first entry (in use) of `blk` whose name `is` the one looked for ([`find`]).
pub fn find_by(blk: &[u8], end: usize, is: impl Fn(&[u8]) -> bool) -> Option<Found> {
    let mut o = 0usize;
    let mut prev = None;
    while o + 8 <= end.min(blk.len()) {
        let ino = u32_at(blk, o)?;
        let rec = u16_at(blk, o + 4)?;
        if rec < 8 {
            return None;
        }
        let nl = *blk.get(o + 6)? as usize;
        if ino != 0 && blk.get(o + 8..o + 8 + nl).is_some_and(&is) {
            return Some(Found { at: o, prev, ino, rec });
        }
        prev = Some(o);
        o += rec;
    }
    None
}
