//! What the writers of both formats share: the device, the errors, paths, numbers on disk.

use alloc::string::String;
use alloc::vec::Vec;

/// The partition, in whole sectors of 512 bytes: `at` and the length are multiples of 512.
pub trait Dev {
    /// Fills `buf` from byte `at`; `false` when that cannot be read.
    fn read(&mut self, at: u64, buf: &mut [u8]) -> bool;
    /// Writes `data` at byte `at`; `false` when that failed (the write may be partly done).
    fn write(&mut self, at: u64, data: &[u8]) -> bool;
    /// Puts everything written so far on the medium (the device's write cache).
    fn flush(&mut self) -> bool;
}

/// Why a change was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Not a volume of this format (or FAT12, which is not written).
    NotFat,
    /// The volume contradicts itself.
    Damaged,
    /// The device could not be read or written.
    Io,
    /// No such file or folder (also a missing folder on the way).
    NotFound,
    /// The name is taken.
    Exists,
    /// A folder that is not empty cannot be removed.
    NotEmpty,
    /// No free cluster or directory slot left.
    NoSpace,
    /// Not a name this format can hold.
    BadName,
    /// A file where a folder is needed, or the other way round.
    WrongKind,
    /// A file larger than the format allows (FAT: 4 GiB − 1).
    TooLarge,
    /// No memory for what has to be kept: the table of a large volume is many MiB in one piece.
    NoMemory,
}

/// Result of the writers.
pub type R<T> = Result<T, Error>;

pub(crate) fn le16(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

pub(crate) fn le32(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub(crate) fn le64(b: &[u8], at: usize) -> u64 {
    u64::from(le32(b, at)) | u64::from(le32(b, at + 4)) << 32
}

pub(crate) fn put16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn put64(b: &mut [u8], at: usize, v: u64) {
    b[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

/// Room for `more` values behind those in `v`. How much there is of them is up to the volume, and after a while the
/// kernel's memory has no large pieces left: that is an error here, `vec!` and `extend` would stop the kernel.
pub(crate) fn room<T>(v: &mut Vec<T>, more: usize) -> R<()> {
    v.try_reserve_exact(more).map_err(|_| Error::NoMemory)
}

/// `n` times `value` ([`room`]).
pub(crate) fn filled<T: Clone>(value: T, n: usize) -> R<Vec<T>> {
    let mut v = Vec::new();
    room(&mut v, n)?;
    v.resize(n, value);
    Ok(v)
}

/// What the repair of a volume knows of a cluster.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    /// No entry names it so far.
    Free,
    /// A file or folder starts with it. Another one that does is its other name: a hard stop came
    /// between the two halves of a `rename`.
    First,
    /// It belongs to one.
    Taken,
}

/// Reads `len` bytes at `at` (any alignment) through whole sectors.
pub(crate) fn read_bytes(dev: &mut impl Dev, at: u64, len: usize) -> R<Vec<u8>> {
    let start = at / 512 * 512;
    let end = (at + len as u64).div_ceil(512) * 512;
    let mut buf = filled(0u8, (end - start) as usize)?;
    if !dev.read(start, &mut buf) {
        return Err(Error::Io);
    }
    let from = (at - start) as usize;
    buf.copy_within(from..from + len, 0);
    buf.truncate(len);
    Ok(buf)
}

/// Fills `buf` from byte `at` on of the data in the clusters `chain` (of `cluster` bytes, at `place`):
/// neighbours in one request.
pub(crate) fn read_chain(
    dev: &mut impl Dev,
    (chain, cluster): (&[u32], u64),
    place: impl Fn(u32) -> u64,
    at: u64,
    buf: &mut [u8],
) -> R<()> {
    let (mut k, mut within) = ((at / cluster) as usize, at % cluster);
    let mut done = 0;
    while done < buf.len() {
        let first = *chain.get(k).ok_or(Error::Damaged)?;
        let mut n = 1;
        while (n as u64) * cluster - within < (buf.len() - done) as u64
            && chain.get(k + n) == Some(&(first + n as u32))
        {
            n += 1;
        }
        let take = (n as u64 * cluster - within).min((buf.len() - done) as u64) as usize;
        let part = read_bytes(dev, place(first) + within, take)?;
        buf[done..done + take].copy_from_slice(&part);
        done += take;
        k += n;
        within = 0;
    }
    Ok(())
}

/// Most bytes of a folder read with one request.
const FOLDER_PIECE: u64 = 128 << 10;

/// Where the clusters `chain` of a folder (of `cluster` bytes, at `place`) lie: `(byte, length)` to be read one after the other,
/// neighbours together. Every name that is looked up reads its folder; cluster by cluster a folder of a thousand
/// photos on a stick took a request for each, and the kernel lets nobody else at a file meanwhile.
pub(crate) fn pieces(chain: &[u32], cluster: u64, place: impl Fn(u32) -> u64) -> R<Vec<(u64, u64)>> {
    let mut out: Vec<(u64, u64)> = Vec::new();
    for c in chain {
        let at = place(*c);
        match out.last_mut() {
            Some((from, len)) if *from + *len == at && *len + cluster <= FOLDER_PIECE => *len += cluster,
            _ => {
                out.try_reserve(1).map_err(|_| Error::NoMemory)?;
                out.push((at, cluster));
            }
        }
    }
    Ok(out)
}

/// Writes `data` into the clusters `chain` (of `cluster` bytes, at `place`), the tail of the last one zero;
/// neighbours in one request.
pub(crate) fn write_chain(
    dev: &mut impl Dev,
    (chain, cluster): (&[u32], u64),
    place: impl Fn(u32) -> u64,
    data: &[u8],
) -> R<()> {
    let cs = cluster as usize;
    // at most 1 MiB at once (one cluster at least)
    let most = ((1 << 20) / cs).max(1);
    let mut i = 0;
    while i < chain.len() {
        let mut j = i + 1;
        while j < chain.len() && chain[j] == chain[j - 1] + 1 && j - i < most {
            j += 1;
        }
        let from = (i * cs).min(data.len());
        let to = (j * cs).min(data.len());
        let mut buf = filled(0u8, (j - i) * cs)?;
        buf[..to - from].copy_from_slice(&data[from..to]);
        write_bytes(dev, place(chain[i]), &buf)?;
        i = j;
    }
    Ok(())
}

/// Writes `data` at `at` (any alignment): the sectors around it are read and written whole.
pub(crate) fn write_bytes(dev: &mut impl Dev, at: u64, data: &[u8]) -> R<()> {
    let start = at / 512 * 512;
    let end = (at + data.len() as u64).div_ceil(512) * 512;
    let mut buf = filled(0u8, (end - start) as usize)?;
    let whole = start == at && end == at + data.len() as u64;
    if !whole && !dev.read(start, &mut buf) {
        return Err(Error::Io);
    }
    let from = (at - start) as usize;
    buf[from..from + data.len()].copy_from_slice(data);
    if dev.write(start, &buf) {
        Ok(())
    } else {
        Err(Error::Io)
    }
}

pub(crate) fn flush(dev: &mut impl Dev) -> R<()> {
    if dev.flush() {
        Ok(())
    } else {
        Err(Error::Io)
    }
}

/// The names of a path; `/a/b` and `a/b` alike.
fn parts(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').filter(|p| !p.is_empty())
}

/// What follows `root` in `path`, when that lies there (empty) or below.
pub(crate) fn below(path: &str, root: &str) -> Option<String> {
    let mut rest = parts(path);
    for name in parts(root) {
        rest.next().filter(|p| crate::name::same(p, name))?;
    }
    Some(rest.collect::<Vec<_>>().join("/"))
}

/// A path split into its folders and its last name. The root itself, an empty name, `.` and `..`
/// are refused.
pub(crate) fn split(path: &str) -> R<(Vec<&str>, &str)> {
    let mut parts: Vec<&str> = parts(path).collect();
    let name = parts.pop().ok_or(Error::BadName)?;
    if parts.iter().chain([&name]).any(|p| *p == "." || *p == "..") {
        return Err(Error::BadName);
    }
    Ok((parts, name))
}

/// Seconds since 1970 as a DOS date and time (local time is not known: UTC), 1980 at the least.
pub(crate) fn dos_time(unix: u64) -> (u16, u16) {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    // civil from days (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    if y < 1980 {
        return (0x21, 0); // 1980-01-01
    }
    let date = (((y - 1980).min(127) as u16) << 9) | ((m as u16) << 5) | d as u16;
    let time =
        ((secs / 3600) as u16) << 11 | (((secs / 60) % 60) as u16) << 5 | ((secs % 60) / 2) as u16;
    (date, time)
}
