//! NTFS, read-only, for the Ultar kernel.
//!
//! NTFS is the file system of Windows' own partitions. Reading it is the `ntfs` crate's work
//! (Colin Finck; read-only by design, no_std); this crate puts the small interface of
//! `ultar-exfat` in front of it – a [`Disk`] read at byte offsets, paths with `/`, a folder's
//! entries, a file's bytes – so the kernel mounts both the same way, read-only, below `/media`.
//!
//! The volume is hostile input; what the reader cannot make sense of is an [`Error`], and every
//! loop here is bounded ([`MAX_ENTRIES`], [`MAX_DEPTH`]).
//!
//! Compressed files (LZNT1, what Windows' "compress contents" and `compact` write) are
//! unpacked here one compression unit at a time ([`lznt1`]).
//!
//! Not read: encrypted files (EFS: they give [`Error::Unsupported`]; without the user's key
//! they stay unreadable), other data streams than the unnamed one, links (reparse points are
//! listed as what they are, not followed).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use binrw::io::{Read, Seek, SeekFrom};
use ntfs::attribute_value::NtfsAttributeValue;
use ntfs::indexes::NtfsFileNameIndex;
use ntfs::structured_values::NtfsFileNamespace;
use ntfs::{Ntfs, NtfsFile, NtfsReadSeek};

/// Most entries of one folder that are listed.
pub const MAX_ENTRIES: usize = 65_536;
/// Deepest path followed.
pub const MAX_DEPTH: usize = 64;

/// The partition, read at byte offsets.
pub trait Disk {
    /// Fills `buf` from `offset`; `false` when that cannot be read (outside, or an I/O error).
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> bool;
    /// Bytes of the partition.
    fn size(&self) -> u64;
}

/// Why a volume, a folder or a file could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Not an NTFS volume.
    NotNtfs,
    /// The volume contradicts itself, or the disk could not be read.
    Damaged,
    /// No such file or folder.
    NotFound,
    /// A file where a folder is needed, or the other way round.
    WrongKind,
    /// A file this reader does not read (encrypted, or compressed in a form it does not read).
    Unsupported,
}

/// A file or folder as a folder lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its name.
    pub name: String,
    /// A folder.
    pub dir: bool,
    /// Its length in bytes (0 for a folder).
    pub size: u64,
}

/// A [`Disk`] as the stream the reader wants.
struct Stream<'a, D: Disk> {
    disk: &'a mut D,
    at: u64,
}

impl<D: Disk> Read for Stream<'_, D> {
    fn read(&mut self, buf: &mut [u8]) -> binrw::io::Result<usize> {
        let left = self.disk.size().saturating_sub(self.at);
        let n = (buf.len() as u64).min(left) as usize;
        if n > 0 && !self.disk.read(self.at, &mut buf[..n]) {
            return Err(binrw::io::Error::new(binrw::io::ErrorKind::Other, "disk"));
        }
        self.at += n as u64;
        Ok(n)
    }
}

impl<D: Disk> Seek for Stream<'_, D> {
    fn seek(&mut self, to: SeekFrom) -> binrw::io::Result<u64> {
        let target = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => self.disk.size().checked_add_signed(d),
            SeekFrom::Current(d) => self.at.checked_add_signed(d),
        };
        match target {
            Some(at) => {
                self.at = at;
                Ok(at)
            }
            None => Err(binrw::io::Error::new(
                binrw::io::ErrorKind::InvalidInput,
                "seek",
            )),
        }
    }
}

/// An opened NTFS volume.
pub struct Volume {
    ntfs: Ntfs,
}

impl Volume {
    /// Reads the boot sector and the table of upper-case letters (names are found without
    /// regard to case, as Windows does).
    pub fn open(disk: &mut impl Disk) -> Result<Volume, Error> {
        let mut head = [0u8; 16];
        if !disk.read(0, &mut head) || &head[3..11] != b"NTFS    " {
            return Err(Error::NotNtfs);
        }
        let mut stream = Stream { disk, at: 0 };
        let mut ntfs = Ntfs::new(&mut stream).map_err(|_| Error::Damaged)?;
        ntfs.read_upcase_table(&mut stream)
            .map_err(|_| Error::Damaged)?;
        Ok(Volume { ntfs })
    }

    /// The volume's name, when it has one.
    pub fn label(&self, disk: &mut impl Disk) -> Option<String> {
        let mut stream = Stream { disk, at: 0 };
        let name = self.ntfs.volume_name(&mut stream)?.ok()?;
        let name = name.name().to_string_lossy();
        (!name.is_empty()).then_some(name)
    }

    /// The file record at `path` (parts separated by `/`).
    fn file<'n, D: Disk>(
        &'n self,
        stream: &mut Stream<'_, D>,
        path: &str,
    ) -> Result<NtfsFile<'n>, Error> {
        let mut file = self
            .ntfs
            .root_directory(stream)
            .map_err(|_| Error::Damaged)?;
        let parts = path.split('/').filter(|p| !p.is_empty() && *p != ".");
        for (depth, part) in parts.enumerate() {
            if depth >= MAX_DEPTH {
                return Err(Error::NotFound);
            }
            if !file.is_directory() {
                return Err(Error::WrongKind);
            }
            let index = file.directory_index(stream).map_err(|_| Error::Damaged)?;
            let mut finder = index.finder();
            let entry = NtfsFileNameIndex::find(&mut finder, &self.ntfs, stream, part)
                .ok_or(Error::NotFound)?
                .map_err(|_| Error::Damaged)?;
            file = entry
                .to_file(&self.ntfs, stream)
                .map_err(|_| Error::Damaged)?;
        }
        Ok(file)
    }

    /// Whether `path` is a folder, and its size (0 for a folder).
    pub fn stat(&self, disk: &mut impl Disk, path: &str) -> Result<(bool, u64), Error> {
        let mut stream = Stream { disk, at: 0 };
        let file = self.file(&mut stream, path)?;
        if file.is_directory() {
            return Ok((true, 0));
        }
        let size = match file.data(&mut stream, "") {
            Some(item) => {
                let item = item.map_err(|_| Error::Damaged)?;
                item.to_attribute()
                    .map_err(|_| Error::Damaged)?
                    .value_length()
            }
            None => 0,
        };
        Ok((false, size))
    }

    /// The entries of the folder at `path` (at most [`MAX_ENTRIES`]). Each file is listed
    /// once (its short DOS name is left out), and the volume's own files (`$MFT` …) are not.
    pub fn list(&self, disk: &mut impl Disk, path: &str) -> Result<Vec<Entry>, Error> {
        let mut stream = Stream { disk, at: 0 };
        let dir = self.file(&mut stream, path)?;
        if !dir.is_directory() {
            return Err(Error::WrongKind);
        }
        let index = dir
            .directory_index(&mut stream)
            .map_err(|_| Error::Damaged)?;
        let mut entries = index.entries();
        let mut out = Vec::new();
        let mut seen = 0usize;
        while let Some(entry) = entries.next(&mut stream) {
            seen += 1;
            if seen > MAX_ENTRIES * 2 || out.len() >= MAX_ENTRIES {
                break;
            }
            let entry = entry.map_err(|_| Error::Damaged)?;
            let Some(Ok(key)) = entry.key() else {
                continue;
            };
            let name = key.name().to_string_lossy();
            let hidden = key.namespace() == NtfsFileNamespace::Dos
                || name.starts_with('$')
                || name == "."
                || name.chars().any(|c| c == '/' || c.is_control());
            if hidden {
                continue;
            }
            let dir = key.is_directory();
            let size = if dir { 0 } else { key.data_size() };
            out.push(Entry { name, dir, size });
        }
        Ok(out)
    }

    /// Reads from the file at `path` from `offset`; gives the bytes read (0 at the end). For a file
    /// read in many pieces: [`Volume::layout`] once, then [`Layout::read`].
    pub fn read(
        &self,
        disk: &mut impl Disk,
        path: &str,
        offset: u64,
        buf: &mut [u8],
    ) -> Result<usize, Error> {
        self.layout(disk, path)?.read(disk, offset, buf)
    }

    /// Where the bytes of the file at `path` lie.
    pub fn layout(&self, disk: &mut impl Disk, path: &str) -> Result<Layout, Error> {
        let mut stream = Stream { disk, at: 0 };
        let file = self.file(&mut stream, path)?;
        if file.is_directory() {
            return Err(Error::WrongKind);
        }
        let Some(item) = file.data(&mut stream, "") else {
            return Ok(Layout {
                size: 0,
                valid: 0,
                data: Data::Small(Vec::new()),
            });
        };
        let item = item.map_err(|_| Error::Damaged)?;
        let attribute = item.to_attribute().map_err(|_| Error::Damaged)?;
        let flags = attribute.flags().bits();
        // an encrypted stream (or a compression other than LZNT1) would be read as its raw
        // bytes: refuse it instead
        if flags & FLAG_ENCRYPTED != 0 || flags & 0x00FF > FLAG_LZNT1 {
            return Err(Error::Unsupported);
        }
        let mut value = attribute.value(&mut stream).map_err(|_| Error::Damaged)?;
        let size = value.len();
        // a small file stays in its record: kept as it is, whatever the flag says
        if attribute.is_resident() {
            let mut small = alloc::vec![0u8; size as usize];
            let n = value
                .read(&mut stream, &mut small)
                .map_err(|_| Error::Damaged)?;
            small.truncate(n);
            return Ok(Layout {
                size,
                valid: size,
                data: Data::Small(small),
            });
        }
        let runs = Runs::of(&value, &mut stream)?;
        let data = if flags & 0x00FF == FLAG_LZNT1 {
            // the exponent is a byte of the disk: bits shifted out of the number left a unit of no
            // bytes, and reading divided by it
            let unit = 1u64
                .checked_shl(u32::from(attribute.compression_unit_exponent()))
                .and_then(|clusters| clusters.checked_mul(u64::from(self.ntfs.cluster_size())))
                .filter(|u| attribute.compression_unit_exponent() > 0 && *u <= MAX_UNIT)
                .ok_or(Error::Unsupported)?;
            Data::Packed(runs, unit)
        } else {
            Data::Plain(runs)
        };
        // what was never written behind this mark is zeros, whatever its clusters hold
        let valid = attribute.initialized_size().min(size);
        Ok(Layout { size, valid, data })
    }
}

/// Where the bytes of a file lie ([`Volume::layout`]); right as long as nobody writes the volume.
pub struct Layout {
    size: u64,
    valid: u64,
    data: Data,
}

enum Data {
    /// In its file record.
    Small(Vec<u8>),
    Plain(Runs),
    /// LZNT1 in compression units of this many bytes.
    Packed(Runs, u64),
}

/// The data runs in the order of the file: offset in the file, place on the disk (`None`: a
/// hole), length.
#[derive(Default)]
struct Runs(Vec<(u64, Option<u64>, u64)>);

impl Runs {
    /// All runs of `value`, also when they lie in several file records.
    fn of<D: Disk>(value: &NtfsAttributeValue, stream: &mut Stream<'_, D>) -> Result<Runs, Error> {
        let mut runs = Runs::default();
        let mut add = |run: ntfs::attribute_value::NtfsDataRun| {
            let at = run.data_position().value().map(|p| p.get());
            runs.push(at, run.allocated_size())
        };
        match value {
            NtfsAttributeValue::NonResident(v) => {
                for run in v.data_runs() {
                    if !add(run.map_err(|_| Error::Damaged)?) {
                        return Err(Error::Unsupported);
                    }
                }
            }
            // a strongly fragmented file: its runs lie in several file records
            NtfsAttributeValue::AttributeListNonResident(v) => {
                if !v
                    .each_data_run(stream, &mut add)
                    .map_err(|_| Error::Damaged)?
                {
                    return Err(Error::Unsupported);
                }
            }
            NtfsAttributeValue::Resident(_) => return Err(Error::Damaged),
        }
        Ok(runs)
    }

    /// Adds a run; `false`: too many.
    fn push(&mut self, disk: Option<u64>, length: u64) -> bool {
        let at = self.0.last().map_or(0, |r| r.0.saturating_add(r.2));
        self.0.push((at, disk, length));
        self.0.len() <= MAX_RUNS
    }

    /// The runs from the one that holds byte `at` on.
    fn from(&self, at: u64) -> &[(u64, Option<u64>, u64)] {
        &self.0[self.0.partition_point(|r| r.0.saturating_add(r.2) <= at)..]
    }
}

impl Layout {
    /// Bytes of the file.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Reads from byte `offset` on; gives the bytes read (0 at the end).
    pub fn read(
        &self,
        disk: &mut impl Disk,
        offset: u64,
        buf: &mut [u8],
    ) -> Result<usize, Error> {
        let want = self.size.saturating_sub(offset).min(buf.len() as u64) as usize;
        let buf = &mut buf[..want];
        if want == 0 {
            return Ok(0);
        }
        match &self.data {
            Data::Small(bytes) => {
                let from = bytes.get(offset as usize..).ok_or(Error::Damaged)?;
                buf.copy_from_slice(from.get(..want).ok_or(Error::Damaged)?);
            }
            Data::Plain(runs) => {
                buf.fill(0);
                let end = offset + want as u64;
                for &(at, place, length) in runs.from(offset) {
                    let (lo, hi) = (at.max(offset), at.saturating_add(length).min(end));
                    if lo >= hi {
                        break;
                    }
                    let part = &mut buf[(lo - offset) as usize..(hi - offset) as usize];
                    let read = match place {
                        Some(place) => disk.read(place.saturating_add(lo - at), part),
                        None => true,
                    };
                    if !read {
                        return Err(Error::Damaged);
                    }
                }
            }
            Data::Packed(runs, unit) => {
                let mut whole = alloc::vec![0u8; *unit as usize];
                let mut done = 0;
                while done < want {
                    let at = offset + done as u64;
                    let first = at - at % unit;
                    unit_bytes(disk, runs, first, &mut whole)?;
                    let from = (at - first) as usize;
                    let n = (want - done).min(whole.len() - from);
                    buf[done..done + n].copy_from_slice(&whole[from..from + n]);
                    done += n;
                }
            }
        }
        let written = self.valid.saturating_sub(offset).min(want as u64) as usize;
        buf[written..].fill(0);
        Ok(want)
    }
}

/// Attribute flag: the value is compressed with LZNT1.
const FLAG_LZNT1: u16 = 0x0001;
/// Attribute flag: the value is encrypted (EFS).
const FLAG_ENCRYPTED: u16 = 0x4000;
/// Largest compression unit unpacked (Windows writes 16 clusters of at most 4 KiB: 64 KiB).
pub const MAX_UNIT: u64 = 1 << 20;
/// Most data runs of a file followed (a file of 1 TiB in pieces of 1 MiB).
pub const MAX_RUNS: usize = 1 << 20;

/// The `whole.len()` bytes of the compression unit that starts at `first` in the file. A unit whose
/// clusters are all on the disk is stored as it is, one without any is zeros, and one whose
/// clusters run out inside it holds the packed form of the unit in its first clusters.
fn unit_bytes(
    disk: &mut impl Disk,
    runs: &Runs,
    first: u64,
    whole: &mut [u8],
) -> Result<(), Error> {
    let unit = whole.len() as u64;
    // the pieces of the unit on the disk, in order, and whether a hole is inside it
    let mut stored: Vec<(u64, u64)> = Vec::new();
    let mut hole = false;
    for &(start, place, length) in runs.from(first) {
        let end = start.saturating_add(length);
        let (lo, hi) = (start.max(first), end.min(first + unit));
        if lo < hi {
            match place {
                Some(place) => stored.push((place.saturating_add(lo - start), hi - lo)),
                None => hole = true,
            }
        }
        if end >= first + unit {
            break;
        }
    }
    let on_disk: u64 = stored.iter().map(|p| p.1).sum();
    if !hole && on_disk == unit {
        // stored as it is
        let mut at = 0usize;
        for (place, length) in stored {
            let piece = &mut whole[at..at + length as usize];
            if !disk.read(place, piece) {
                return Err(Error::Damaged);
            }
            at += length as usize;
        }
        return Ok(());
    }
    whole.fill(0);
    if on_disk == 0 {
        // a unit of zeros (or behind the runs: the file's end that was never written)
        return Ok(());
    }
    let mut packed = alloc::vec![0u8; on_disk as usize];
    let mut at = 0usize;
    for (place, length) in stored {
        if !disk.read(place, &mut packed[at..at + length as usize]) {
            return Err(Error::Damaged);
        }
        at += length as usize;
    }
    lznt1(&packed, whole).map(|_| ()).ok_or(Error::Damaged)
}

/// Unpacks LZNT1 (MS-XCA 2.5) from `packed` into `out`: chunks of up to 4096 bytes, each a
/// 16-bit header (length − 3, bit 15: packed), stored as they are or as groups of a flag byte
/// and eight items – a literal byte, or a 16-bit back reference whose split between distance
/// and length depends on how much of the chunk is unpacked already. A chunk that unpacks to
/// less than 4096 bytes is followed by zeros (`out` is zero beforehand). Gives the bytes
/// unpacked, `None` for a reference before the chunk's start or a chunk that runs past
/// `packed`. Never writes beyond `out`.
pub fn lznt1(packed: &[u8], out: &mut [u8]) -> Option<usize> {
    let (mut s, mut o) = (0usize, 0usize);
    while s + 2 <= packed.len() && o < out.len() {
        let header = u16::from_le_bytes([packed[s], packed[s + 1]]);
        s += 2;
        if header == 0 {
            break;
        }
        let size = usize::from(header & 0x0FFF) + 1;
        let end = s.checked_add(size).filter(|e| *e <= packed.len())?;
        let limit = (o + LZNT1_CHUNK).min(out.len());
        if header & 0x8000 == 0 {
            let n = size.min(limit - o);
            out[o..o + n].copy_from_slice(&packed[s..s + n]);
        } else {
            lznt1_chunk(&packed[s..end], &mut out[o..limit])?;
        }
        s = end;
        // the next chunk stands for the next 4096 bytes
        o = limit;
    }
    Some(o)
}

/// Bytes one LZNT1 chunk stands for.
const LZNT1_CHUNK: usize = 4096;

/// Unpacks the items of one packed chunk into `out` (the chunk's 4096 bytes, or fewer at the
/// end); `None` for a reference before the chunk's start or a token cut off.
fn lznt1_chunk(packed: &[u8], out: &mut [u8]) -> Option<()> {
    let (mut s, mut o) = (0usize, 0usize);
    while s < packed.len() && o < out.len() {
        let flags = packed[s];
        s += 1;
        for bit in 0..8 {
            if s >= packed.len() || o >= out.len() {
                break;
            }
            if flags & (1 << bit) == 0 {
                out[o] = packed[s];
                (o, s) = (o + 1, s + 1);
                continue;
            }
            let token = u16::from_le_bytes([packed[s], *packed.get(s + 1)?]);
            s += 2;
            // the more of the chunk is unpacked, the more bits name the distance
            let mut length_bits = 12u32;
            let mut p = o.checked_sub(1)?;
            while p >= 16 {
                length_bits -= 1;
                p >>= 1;
            }
            let distance = usize::from(token >> length_bits) + 1;
            let length = usize::from(token & ((1 << length_bits) - 1)) + 3;
            if distance > o {
                return None;
            }
            for _ in 0..length.min(out.len() - o) {
                out[o] = out[o - distance];
                o += 1;
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests;
