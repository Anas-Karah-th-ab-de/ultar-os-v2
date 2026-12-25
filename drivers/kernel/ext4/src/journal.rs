//! The journal of ext4 (JBD2, `Documentation/filesystems/ext4/journal.rst` of Linux): how a
//! transaction of whole metadata blocks lies in it, and how one is read back after a power cut
//! (docs/OFFEN-PLAN.md 7.35 (a)). Linux and e2fsck replay what [`Format::transaction`] wrote.
//!
//! A transaction is one or more descriptor blocks, each followed by the blocks it names, and a
//! commit block. It counts only with its commit block, so either all of its blocks reach their
//! places or none. Everything in the journal is big-endian.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

const MAGIC: u32 = 0xC03B_3998;
const DESCRIPTOR: u32 = 1;
const COMMIT: u32 = 2;
const SUPER_V2: u32 = 4;
const REVOKE: u32 = 5;

/// `s_feature_incompat` of the journal: revoke records, 64-bit block numbers, checksums (v3).
const INCOMPAT_REVOKE: u32 = 1;
const INCOMPAT_64BIT: u32 = 2;
const INCOMPAT_CSUM_V2: u32 = 8;
const INCOMPAT_CSUM_V3: u32 = 0x10;

/// Tag flags: the block's first word was the magic (stored as 0), no UUID follows, last tag.
const ESCAPED: u32 = 1;
const SAME_UUID: u32 = 2;
const LAST: u32 = 8;

/// Bytes of the journal's superblock.
pub const SUPER_BYTES: usize = 1024;

fn be32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn put(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_be_bytes());
}

/// CRC-32C of `data`, started with `crc` (the caller brings its table: the kernel has one).
pub type Crc = fn(u32, &[u8]) -> u32;

/// The journal's superblock, as far as it is needed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Super {
    /// Bytes of a journal block (the file system's).
    pub block_size: u32,
    /// Blocks of the journal and its first one for transactions.
    pub maxlen: u32,
    /// The first block for transactions.
    pub first: u32,
    /// Number of the first transaction to replay (or of the next one, when empty).
    pub sequence: u32,
    /// Journal block where replay starts; 0: the journal is empty.
    pub start: u32,
    /// Incompatible features.
    pub incompat: u32,
    /// UUID (seed of the checksums).
    pub uuid: [u8; 16],
}

impl Super {
    /// The superblock in `b` (journal block 0) of a file system with blocks of `bs` bytes and a
    /// journal inode of `blocks` blocks; `None`: not one this code understands.
    pub fn parse(b: &[u8], bs: u64, blocks: u64) -> Option<Super> {
        if b.len() < SUPER_BYTES || be32(b, 0)? != MAGIC || be32(b, 4)? != SUPER_V2 {
            return None;
        }
        let s = Super {
            block_size: be32(b, 12)?,
            maxlen: be32(b, 16)?,
            first: be32(b, 20)?,
            sequence: be32(b, 24)?,
            start: be32(b, 28)?,
            incompat: be32(b, 40)?,
            uuid: b[48..64].try_into().ok()?,
        };
        let known = INCOMPAT_REVOKE | INCOMPAT_64BIT | INCOMPAT_CSUM_V2 | INCOMPAT_CSUM_V3;
        let fits = u64::from(s.block_size) == bs
            && u64::from(s.maxlen) <= blocks
            && s.first >= 1
            && s.maxlen > s.first
            && (s.start == 0 || (s.first..s.maxlen).contains(&s.start));
        (fits && s.incompat & !known == 0).then_some(s)
    }

    /// Puts start, sequence and features into the raw superblock `b` (the rest stays) with its
    /// checksum. All of it lies in the first 512 bytes: one sector, never half written.
    pub fn store(&self, b: &mut [u8], crc: Crc) {
        put(b, 24, self.sequence);
        put(b, 28, self.start);
        put(b, 40, self.incompat);
        // a journal without checksums of another writer had them as "compatible" feature 1
        put(b, 36, 0);
        let sums = self.incompat & (INCOMPAT_CSUM_V2 | INCOMPAT_CSUM_V3) != 0;
        b[0x50] = if sums { 4 } else { 0 };
        put(b, 0xFC, 0);
        if sums {
            let c = crc(!0, &b[..SUPER_BYTES]);
            put(b, 0xFC, c);
        }
    }

    /// Whether the checksum of the raw superblock `b` holds (true without checksums).
    pub fn checksum_ok(&self, b: &[u8], crc: Crc) -> bool {
        if self.incompat & (INCOMPAT_CSUM_V2 | INCOMPAT_CSUM_V3) == 0 {
            return true;
        }
        let Some(raw) = b.get(..SUPER_BYTES) else { return false };
        let mut one = raw.to_vec();
        put(&mut one, 0xFC, 0);
        be32(raw, 0xFC) == Some(crc(!0, &one))
    }

    /// The features this writer uses: checksums where the file system has them, 64-bit numbers
    /// where it counts its blocks so.
    pub fn features(csum: bool, wide: bool) -> u32 {
        (if csum { INCOMPAT_CSUM_V3 } else { 0 }) | (if wide { INCOMPAT_64BIT } else { 0 })
    }

    /// How transactions of this journal are laid out.
    pub fn format(&self, crc: Crc) -> Format {
        Format {
            bs: self.block_size as usize,
            v3: self.incompat & INCOMPAT_CSUM_V3 != 0,
            v2: self.incompat & INCOMPAT_CSUM_V2 != 0,
            wide: self.incompat & INCOMPAT_64BIT != 0,
            uuid: self.uuid,
            seed: crc(!0, &self.uuid),
            crc,
        }
    }

    /// The journal block after `at`, `n` further on, round the end.
    pub fn after(&self, at: u32, n: u32) -> u32 {
        let room = self.maxlen - self.first;
        self.first + ((u64::from(at - self.first) + u64::from(n)) % u64::from(room)) as u32
    }
}

/// The layout of a journal's transactions.
#[derive(Clone)]
pub struct Format {
    bs: usize,
    v3: bool,
    v2: bool,
    wide: bool,
    uuid: [u8; 16],
    seed: u32,
    crc: Crc,
}

/// One tag of a descriptor block.
struct Tag {
    block: u64,
    flags: u32,
    sum: u32,
}

/// What stands at one place of the journal.
enum Record {
    Descriptor(Vec<Tag>),
    Revoke(Vec<u64>),
    Commit,
}

impl Format {
    fn sums(&self) -> bool {
        self.v2 || self.v3
    }

    fn tag_bytes(&self) -> usize {
        if self.v3 {
            return 16;
        }
        8 + if self.v2 { 2 } else { 0 } + if self.wide { 4 } else { 0 }
    }

    /// Most blocks one descriptor block names.
    fn tags_max(&self) -> usize {
        let tail = if self.sums() { 4 } else { 0 };
        (self.bs - 12 - 16 - tail) / self.tag_bytes()
    }

    /// Journal blocks a transaction of `n` blocks takes (descriptors and commit block included).
    pub fn blocks_for(&self, n: usize) -> u32 {
        (n + n.div_ceil(self.tags_max()) + 1) as u32
    }

    fn head(&self, kind: u32, sequence: u32) -> Vec<u8> {
        let mut b = alloc::vec![0u8; self.bs];
        put(&mut b, 0, MAGIC);
        put(&mut b, 4, kind);
        put(&mut b, 8, sequence);
        b
    }

    fn data_sum(&self, sequence: u32, data: &[u8]) -> u32 {
        (self.crc)((self.crc)(self.seed, &sequence.to_be_bytes()), data)
    }

    /// Transaction `sequence` with `blocks` (block of the file system, its content): the journal
    /// blocks in order without the commit block, one buffer.
    pub fn body(&self, sequence: u32, blocks: &[(u64, &[u8])]) -> Vec<u8> {
        let mut out = Vec::with_capacity((blocks.len() + 1) * self.bs);
        for part in blocks.chunks(self.tags_max()) {
            let mut desc = self.head(DESCRIPTOR, sequence);
            let mut data = Vec::with_capacity(part.len() * self.bs);
            let mut o = 12;
            for (k, (block, bytes)) in part.iter().enumerate() {
                let from = data.len();
                data.extend_from_slice(bytes);
                let mut flags = if k == 0 { 0 } else { SAME_UUID };
                if be32(bytes, 0) == Some(MAGIC) {
                    data[from..from + 4].fill(0);
                    flags |= ESCAPED;
                }
                if k + 1 == part.len() {
                    flags |= LAST;
                }
                put(&mut desc, o, *block as u32);
                if self.v3 {
                    put(&mut desc, o + 4, flags);
                    put(&mut desc, o + 8, (*block >> 32) as u32);
                    let sum = self.data_sum(sequence, &data[from..]);
                    put(&mut desc, o + 12, sum);
                } else {
                    let sum = self.data_sum(sequence, &data[from..]) & 0xffff;
                    let sum = if self.v2 { sum } else { 0 };
                    put(&mut desc, o + 4, sum << 16 | flags);
                    if self.wide {
                        put(&mut desc, o + 8, (*block >> 32) as u32);
                    }
                }
                o += self.tag_bytes();
                if k == 0 {
                    desc[o..o + 16].copy_from_slice(&self.uuid);
                    o += 16;
                }
            }
            self.tail(&mut desc);
            out.extend_from_slice(&desc);
            out.extend_from_slice(&data);
        }
        out
    }

    /// The checksum at the end of a descriptor block.
    fn tail(&self, b: &mut [u8]) {
        if self.sums() {
            let c = (self.crc)(self.seed, b);
            put(b, self.bs - 4, c);
        }
    }

    /// The commit block of transaction `sequence`, at `now` (seconds).
    pub fn commit(&self, sequence: u32, now: u64) -> Vec<u8> {
        let mut b = self.head(COMMIT, sequence);
        b[48..56].copy_from_slice(&now.to_be_bytes());
        if self.sums() {
            let c = (self.crc)(self.seed, &b);
            put(&mut b, 16, c);
        }
        b
    }

    /// Whether the checksum at `at` of the block `b` holds.
    fn holds(&self, b: &[u8], at: usize) -> bool {
        if !self.sums() {
            return true;
        }
        let mut one = b.to_vec();
        put(&mut one, at, 0);
        be32(b, at) == Some((self.crc)(self.seed, &one))
    }

    fn tags(&self, b: &[u8]) -> Option<Vec<Tag>> {
        let end = self.bs - if self.sums() { 4 } else { 0 };
        let mut out = Vec::new();
        let mut o = 12;
        loop {
            if o + self.tag_bytes() > end {
                return None;
            }
            let low = u64::from(be32(b, o)?);
            let word = be32(b, o + 4)?;
            let (flags, sum) = if self.v3 {
                (word, be32(b, o + 12)?)
            } else {
                (word & 0xffff, word >> 16)
            };
            let high = if self.v3 || self.wide { u64::from(be32(b, o + 8)?) } else { 0 };
            out.push(Tag { block: high << 32 | low, flags, sum });
            o += self.tag_bytes();
            if flags & SAME_UUID == 0 {
                o += 16;
            }
            if flags & LAST != 0 {
                return Some(out);
            }
        }
    }

    /// The record in block `b` when it belongs to transaction `sequence`.
    fn record(&self, b: &[u8], sequence: u32) -> Option<Record> {
        if be32(b, 0)? != MAGIC || be32(b, 8)? != sequence {
            return None;
        }
        match be32(b, 4)? {
            DESCRIPTOR if self.holds(b, self.bs - 4) => Some(Record::Descriptor(self.tags(b)?)),
            COMMIT if self.holds(b, 16) => Some(Record::Commit),
            REVOKE if self.holds(b, self.bs - 4) => {
                let size = if self.wide { 8 } else { 4 };
                let used = be32(b, 12)? as usize;
                let list = b.get(16..used.min(self.bs))?;
                let number = |c: &[u8]| c.iter().fold(0u64, |v, x| v << 8 | u64::from(*x));
                Some(Record::Revoke(list.chunks_exact(size).map(number).collect()))
            }
            _ => None,
        }
    }
}

/// What was read at one place of the journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// Its bytes.
    Read(Vec<u8>),
    /// Something was being written there when the power went: a partition that keeps a checksum for
    /// every sector has none that matches (the journal's blocks go to it without an order of their
    /// own, `driver::write_new` of the kernel).
    Torn,
    /// The disk refused.
    Failed,
}

impl Block {
    /// The bytes of a block that must be there.
    fn whole(self) -> Result<Vec<u8>, Refused> {
        match self {
            Block::Read(b) => Ok(b),
            Block::Torn => Err(Refused::Damaged),
            Block::Failed => Err(Refused::Device),
        }
    }
}

/// How far a walk that met a torn block looks for a commit block that must not be there.
const LOOK: u32 = 4096;

/// Why a journal was not replayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A journal block could not be read, or a home block not written.
    Device,
    /// A committed transaction holds a block whose checksum does not match, or that is torn.
    Damaged,
}

/// What the walk through a journal found.
#[derive(Default)]
struct Walk {
    /// Of all committed transactions: sequence, journal block of the data, tag.
    found: Vec<(u32, u32, Tag)>,
    /// The last transaction that revoked each block.
    revoked: BTreeMap<u64, u32>,
    /// The number of the next transaction.
    sequence: u32,
}

/// Whether transaction `sequence` or a later one has its commit block in one of the `rest` places from
/// `at` on. It is written when all of its transaction is on the disk: a torn block before it is damage.
fn committed(
    s: &Super,
    f: &Format,
    read: &mut dyn FnMut(u32) -> Block,
    at: u32,
    rest: u32,
    sequence: u32,
) -> Result<bool, Refused> {
    for k in 0..rest.min(LOOK) {
        let b = match read(s.after(at, k)) {
            Block::Read(b) => b,
            Block::Torn => continue,
            Block::Failed => return Err(Refused::Device),
        };
        let own = be32(&b, 8).unwrap_or(0);
        if own.wrapping_sub(sequence) as i32 >= 0 && matches!(f.record(&b, own), Some(Record::Commit)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Follows the transactions of the journal `s` from its start to the last committed one. A torn block
/// where the next record would stand ends it like one that holds something else: that transaction was
/// being written.
fn walk(s: &Super, f: &Format, read: &mut dyn FnMut(u32) -> Block) -> Result<Walk, Refused> {
    let mut out = Walk {
        sequence: s.sequence,
        ..Walk::default()
    };
    let (mut at, mut walked) = (s.start, 0u32);
    let (mut open, mut open_revoked) = (Vec::new(), Vec::new());
    while walked < s.maxlen - s.first {
        let block = match read(at) {
            Block::Torn => {
                let rest = s.maxlen - s.first - walked;
                match committed(s, f, read, at, rest, out.sequence)? {
                    true => return Err(Refused::Damaged),
                    false => break,
                }
            }
            other => other.whole()?,
        };
        let Some(record) = f.record(&block, out.sequence) else {
            break;
        };
        let mut step = 1;
        match record {
            Record::Descriptor(tags) => {
                for tag in tags {
                    open.push((out.sequence, s.after(at, step), tag));
                    step += 1;
                }
            }
            Record::Revoke(list) => open_revoked.extend(list),
            Record::Commit => {
                out.found.append(&mut open);
                for b in open_revoked.drain(..) {
                    out.revoked.insert(b, out.sequence);
                }
                out.sequence = out.sequence.wrapping_add(1);
            }
        }
        walked = walked.saturating_add(step);
        at = s.after(at, step);
    }
    Ok(out)
}

/// Brings every committed transaction of the journal `s` to its place. `read` gives a journal
/// block, `write` puts one block of the file system: each block once, in its last version, in rising
/// order. The number of the next transaction and how many blocks were written. Running it twice (a
/// power cut in the middle) ends in the same state.
///
/// Every checksum is looked at before the first block is written.
pub fn replay(
    s: &Super,
    crc: Crc,
    read: &mut dyn FnMut(u32) -> Block,
    write: &mut dyn FnMut(u64, &[u8]) -> Option<()>,
) -> Result<(u32, u64), Refused> {
    let f = s.format(crc);
    if s.start == 0 {
        return Ok((s.sequence, 0));
    }
    let Walk {
        found,
        revoked,
        sequence,
    } = walk(s, &f, read)?;
    let mut last = BTreeMap::new();
    for (seq, place, tag) in found {
        // a block revoked by the same or a later transaction holds something else by now
        let gone = |r: &u32| r.wrapping_sub(seq) as i32 >= 0;
        if revoked.get(&tag.block).is_some_and(gone) {
            continue;
        }
        let sum = f.data_sum(seq, &read(place).whole()?);
        if f.v3 && sum != tag.sum || !f.v3 && f.v2 && sum & 0xffff != tag.sum {
            return Err(Refused::Damaged);
        }
        last.insert(tag.block, (place, tag.flags));
    }
    for (block, (place, flags)) in &last {
        let mut data = read(*place).whole()?;
        if flags & ESCAPED != 0 {
            put(&mut data, 0, MAGIC);
        }
        write(*block, &data).ok_or(Refused::Device)?;
    }
    Ok((sequence, last.len() as u64))
}

/// The four bytes that, put at `at` of `data`, make the CRC-32C over all of `data` (started with
/// `!0`) equal `want`. ext4 keeps the checksum of its superblock in the second of its two
/// sectors: with four unused bytes of the first one chosen like this the checksum stays, and a
/// change is one sector – a power cut leaves the old or the new superblock, never half of each.
pub fn keep_crc(data: &[u8], at: usize, want: u32, crc: Crc) -> [u8; 4] {
    // the table entry whose top byte is `b` undoes one step
    let step = |b: u8| crc(0, &[b]);
    let mut back = [0u8; 256];
    for b in 0..=255u8 {
        back[(step(b) >> 24) as usize] = b;
    }
    let undo = |state: u32, byte: u8| {
        let i = back[(state >> 24) as usize];
        (state ^ step(i)) << 8 | u32::from(i ^ byte)
    };
    let before = crc(!0, &data[..at]);
    let mut state = data[at + 4..].iter().rev().fold(want, |s, b| undo(s, *b));
    for _ in 0..4 {
        state = undo(state, 0);
    }
    (state ^ before).to_le_bytes()
}
