//! An ext4 file system grows into its enlarged partition (OFFEN-PLAN 9.9c, 9.13), and a power cut
//! costs nothing. `ultar-ext4grow` does it as `resize2fs` does with an unmounted file system; its
//! writes are collected here and then done in this order:
//!
//! 1. what lies behind the old end – nobody looks there yet – and a record of everything that
//!    changes blocks of the old file system;
//! 2. the record's head: from here on the growth is decided;
//! 3. the changes themselves;
//! 4. the head is taken away.
//!
//! Before 2 the old file system is untouched; after a cut between 2 and 4 [`finish`] does 3 again
//! from the record. The record lies in the new room, at the end of the partition, and names the
//! superblock it started from: what an app wrote into a file is never taken for one.

use std::collections::BTreeMap;
use std::io::{Error, ErrorKind, Result as IoResult};
use ultar_ext4grow::{grow as plan, Outcome};
use ultar_slots::crc::crc32;

use crate::table::Disk;

/// The least a file system grows by: the record finds room between the new groups' own parts.
pub const LEAST: u64 = 64 << 20;
const SECTOR: u64 = 512;
/// Bytes of the record's head, the last block of the partition.
const HEAD: u64 = 4096;
/// Where the superblock is, and its length.
const SUPER: usize = 1024;
const MARK: &[u8; 16] = b"ULTAR-GROWTH-1\r\n";

/// The part of a disk a partition takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// Its first byte.
    pub start: u64,
    /// Its bytes.
    pub size: u64,
}

impl Place {
    /// Where the record's head is.
    fn head(self) -> u64 {
        self.start + self.size / HEAD * HEAD - HEAD
    }
}

/// The size in bytes of the ext4 file system whose first 4096 bytes are `head`; `None`: none, or
/// one of a kind that cannot be enlarged here. While it is mounted its marks say "in use": whether
/// it is ready is asked once nothing uses it ([`ready`]).
pub fn size_of(head: &[u8]) -> Option<u64> {
    size(head.get(SUPER..2 * SUPER)?)
}

/// Whether the file system that begins at byte `start` can be enlarged now: of the right kind,
/// cleanly unmounted, nothing left in its journal.
pub fn ready(disk: &dyn Disk, start: u64) -> IoResult<bool> {
    let mut sb = [0; SUPER];
    disk.read(start + SUPER as u64, &mut sb)?;
    let recover = sb[0x60] & 4 != 0;
    Ok(size(&sb).is_some() && sb[0x3A] & 3 == 1 && !recover)
}

/// The same from the superblock.
fn size(sb: &[u8]) -> Option<u64> {
    let word = |at: usize| u32::from_le_bytes([sb[at], sb[at + 1], sb[at + 2], sb[at + 3]]);
    let resizable = word(0x5C) & 0x10 != 0 && word(0x64) & 0x400 != 0;
    if sb[56..58] != [0x53, 0xEF] || word(0x18) > 6 || !resizable {
        return None;
    }
    let high = if word(0x60) & 0x80 != 0 {
        word(0x150)
    } else {
        0
    };
    let blocks = u64::from(word(4)) | u64::from(high) << 32;
    blocks.checked_mul(1024 << word(0x18))
}

/// The file system with everything that is to be written, kept in memory.
struct Planned<'a> {
    disk: &'a dyn Disk,
    start: u64,
    writes: BTreeMap<u64, [u8; SECTOR as usize]>,
}

impl ultar_ext4grow::Disk for Planned<'_> {
    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> IoResult<()> {
        self.disk.read(self.start + at, buf)?;
        for (i, sector) in buf.chunks_mut(SECTOR as usize).enumerate() {
            if let Some(new) = self.writes.get(&(at / SECTOR + i as u64)) {
                sector.copy_from_slice(&new[..sector.len()]);
            }
        }
        Ok(())
    }

    fn write_at(&mut self, at: u64, data: &[u8]) -> IoResult<()> {
        if !at.is_multiple_of(SECTOR) || !(data.len() as u64).is_multiple_of(SECTOR) {
            return Err(ErrorKind::InvalidInput.into());
        }
        for (i, sector) in data.chunks(SECTOR as usize).enumerate() {
            let mut new = [0; SECTOR as usize];
            new.copy_from_slice(sector);
            self.writes.insert(at / SECTOR + i as u64, new);
        }
        Ok(())
    }
}

/// Neighbouring sectors as one write: where (from the start of the partition) and the bytes.
type Run = (u64, Vec<u8>);

fn runs<'a>(sectors: impl Iterator<Item = (&'a u64, &'a [u8; SECTOR as usize])>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for (sector, bytes) in sectors {
        let at = sector * SECTOR;
        match out.last_mut() {
            Some((from, run)) if *from + run.len() as u64 == at => run.extend_from_slice(bytes),
            _ => out.push((at, bytes.to_vec())),
        }
    }
    out
}

/// The record: the superblock as it `was`, then for each run its place, its length, its data.
fn record(was: &[u8], changes: &[Run]) -> Vec<u8> {
    let mut out = was.to_vec();
    for (at, data) in changes {
        out.extend(at.to_le_bytes());
        out.extend((data.len() as u64).to_le_bytes());
        out.extend(data);
    }
    out.resize(out.len().next_multiple_of(HEAD as usize), 0);
    out
}

fn changes_of(record: &[u8]) -> Option<Vec<Run>> {
    let word = |at: usize| Some(u64::from_le_bytes(record.get(at..at + 8)?.try_into().ok()?));
    let (mut out, mut at) = (Vec::new(), SUPER);
    while at + 16 <= record.len() {
        let (place, len) = (word(at)?, word(at + 8)? as usize);
        if len == 0 {
            break;
        }
        let end = (at + 16).checked_add(len)?;
        out.push((place, record.get(at + 16..end)?.to_vec()));
        at = end;
    }
    Some(out)
}

/// Whether the superblock on the disk is still the one the record starts from – or, sector by
/// sector, already the one it writes.
fn belongs(now: &[u8], was: &[u8], changes: &[Run]) -> bool {
    let len = SECTOR as usize;
    let new = |at: usize| {
        let run = changes.iter().find(|(from, data)| {
            let from = *from as usize;
            from <= at && at + len <= from + data.len()
        });
        run.map(|(from, data)| &data[at - *from as usize..][..len])
    };
    [0, len].into_iter().all(|at| {
        let sector = &now[at..at + len];
        sector == &was[at..at + len] || new(SUPER + at) == Some(sector)
    })
}

fn head_of(from: u64, record: &[u8]) -> Vec<u8> {
    let mut head = MARK.to_vec();
    head.extend(from.to_le_bytes());
    head.extend((record.len() as u64).to_le_bytes());
    head.extend(crc32(record).to_le_bytes());
    let own = crc32(&head).to_le_bytes();
    head.extend(own);
    head.resize(HEAD as usize, 0);
    head
}

/// The last free room of `len` bytes before the record's head that none of `outside` touches.
fn room(outside: &[Run], (from, to): (u64, u64), len: u64) -> Option<u64> {
    let mut end = to;
    for (at, data) in outside.iter().rev().filter(|(at, _)| *at < to) {
        let begin = end.checked_sub(len)? / HEAD * HEAD;
        if begin >= at + data.len() as u64 {
            return Some(begin);
        }
        end = *at;
    }
    let begin = end.checked_sub(len)? / HEAD * HEAD;
    (begin >= from).then_some(begin)
}

/// Lets the ext4 file system in `place` (not mounted) take all of it. `Ok(false)`: it is of a kind
/// that cannot grow here, and nothing was written.
pub fn grow(disk: &mut dyn Disk, place: Place) -> IoResult<bool> {
    let mut was = [0; SUPER];
    disk.read(place.start + SUPER as u64, &mut was)?;
    let Some(old_end) = size(&was) else {
        return Ok(false);
    };
    let mut planned = Planned {
        disk: &*disk,
        start: place.start,
        writes: BTreeMap::new(),
    };
    let writes = match plan(&mut planned, place.size).map_err(|e| e.0)? {
        Outcome::Grown { .. } => planned.writes,
        Outcome::Unchanged(_) => return Ok(false),
    };
    let split = old_end.div_ceil(SECTOR);
    let changes = runs(writes.range(..split));
    let outside = runs(writes.range(split..));
    let record = record(&was, &changes);
    let head = place.head();
    let area = (old_end, head - place.start);
    let Some(at) = room(&outside, area, record.len() as u64) else {
        return Ok(false);
    };
    for (to, data) in &outside {
        disk.write(place.start + to, data)?;
    }
    disk.write(place.start + at, &record)?;
    disk.flush()?;
    disk.write(head, &head_of(at, &record))?;
    disk.flush()?;
    settle(disk, place, &changes)?;
    Ok(true)
}

/// Does the changes and takes the record's head away.
fn settle(disk: &mut dyn Disk, place: Place, changes: &[Run]) -> IoResult<()> {
    for (at, data) in changes {
        disk.write(place.start + at, data)?;
    }
    disk.flush()?;
    disk.write(place.head(), &[0; HEAD as usize])?;
    disk.flush()
}

/// The changes a power cut left undone in `place`, when there are any.
fn undone(disk: &dyn Disk, place: Place) -> Option<Vec<Run>> {
    if place.size < LEAST {
        return None;
    }
    let mut head = [0; HEAD as usize];
    disk.read(place.head(), &mut head).ok()?;
    let word = |at: usize| Some(u64::from_le_bytes(head.get(at..at + 8)?.try_into().ok()?));
    let check = |at: usize| Some(u32::from_le_bytes(head.get(at..at + 4)?.try_into().ok()?));
    if &head[..16] != MARK || check(36)? != crc32(&head[..36]) {
        return None;
    }
    let (from, len) = (word(16)?, word(24)?);
    if from.checked_add(len)? > place.size || len > (1 << 30) {
        return None;
    }
    let mut record = vec![0; len as usize];
    disk.read(place.start + from, &mut record).ok()?;
    if check(32)? != crc32(&record) {
        return None;
    }
    let mut now = [0; SUPER];
    disk.read(place.start + SUPER as u64, &mut now).ok()?;
    let was = record.get(..SUPER)?;
    let changes = changes_of(&record)?;
    let ours = size(was)? <= from && belongs(&now, was, &changes);
    ours.then_some(changes)
}

/// Whether a growth in `place` was cut off after it was decided.
pub fn unfinished(disk: &dyn Disk, place: Place) -> bool {
    undone(disk, place).is_some()
}

/// Ends a growth that a power cut interrupted; `false`: there was none.
pub fn finish(disk: &mut dyn Disk, place: Place) -> IoResult<bool> {
    let Some(changes) = undone(disk, place) else {
        return Ok(false);
    };
    let inside = |(at, data): &Run| at.checked_add(data.len() as u64) <= Some(place.size);
    if !changes.iter().all(inside) {
        return Err(Error::from(ErrorKind::InvalidData));
    }
    settle(disk, place, &changes)?;
    Ok(true)
}
