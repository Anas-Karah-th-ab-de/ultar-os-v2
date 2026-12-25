//! An archive in parts of a fixed size, as 7-Zip names them (`Reise.7z.001`, `.002`, …;
//! OFFEN-PLAN 9.8b): writing one ([`Volumes`]) and reading the parts as the one file they are
//! ([`Source`]). Whoever joins them by hand (`cat Reise.7z.*`) has the archive.

use super::{Fs, FsError, Loc};
use rustix::fd::OwnedFd;
use rustix::fs::{Mode, OFlags};
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result as IoResult, Seek, SeekFrom, Write};
use std::os::unix::fs::FileExt;

/// Most parts: their numbers have three digits.
const MAX_PARTS: usize = 999;
/// The ending of the first part.
pub(super) const FIRST: &str = ".001";

/// The name of part `n` (from 0) of the archive `name`.
fn part_name(name: &str, n: usize) -> String {
    format!("{name}.{:03}", n + 1)
}

/// The name a file has until everything is whole.
fn hidden(name: &str) -> String {
    format!(".{name}.part")
}

/// Whether the folder `dir` has something called `name`.
fn there(dir: &OwnedFd, name: &str) -> bool {
    Fs::stat_in(dir, name).is_ok()
}

/// `name`, or the first free one with a number before the archive's `ending`.
fn free(name: &str, ending: &str, taken: impl Fn(&str) -> bool) -> Result<String, FsError> {
    if !taken(name) {
        return Ok(name.to_owned());
    }
    let stem = name.strip_suffix(ending).unwrap_or(name);
    super::name::numbered(stem, ending, taken).ok_or(FsError::Exists)
}

/// An archive on its way to the disk: one file, or parts. Nothing of it can be seen under its
/// name before [`Volumes::finish`]; dropped before that, nothing is left.
pub(super) struct Volumes {
    dir: OwnedFd,
    /// What it was to be called, and its ending.
    asked: (String, &'static str),
    /// What it is called until it is whole.
    name: String,
    /// Bytes of a part; `None`: one file.
    part: Option<u64>,
    /// The part that is open, and its number.
    open: Option<(usize, File)>,
    /// How many were begun.
    count: usize,
    at: u64,
    end: u64,
}

impl Volumes {
    /// The archive `name`, which ends in `ending`, in the folder `dir`, in parts of `part` bytes.
    pub(super) fn new(
        dir: OwnedFd,
        (name, ending): (&str, &'static str),
        part: Option<u64>,
    ) -> Result<Volumes, FsError> {
        super::check_name(name)?;
        // (what another one on its way has, or one that a power cut ended)
        let begun = |n: &str| there(&dir, &hidden(n));
        let own = free(name, ending, |n| begun(n) || begun(&part_name(n, 0)))?;
        Ok(Volumes {
            dir,
            asked: (name.to_owned(), ending),
            name: own,
            part: part.filter(|p| *p > 0),
            open: None,
            count: 0,
            at: 0,
            end: 0,
        })
    }

    fn hidden_name(&self, n: usize) -> String {
        match self.part {
            Some(_) => hidden(&part_name(&self.name, n)),
            None => hidden(&self.name),
        }
    }

    /// Part `n`, open for writing.
    fn file(&mut self, n: usize) -> IoResult<&File> {
        if self.open.as_ref().is_none_or(|(k, _)| *k != n) {
            if let Some((_, file)) = self.open.take() {
                file.sync_all()?;
            }
            let name = self.hidden_name(n);
            // (a part that was begun is opened again: the head of an archive is written last)
            let new = OFlags::CREATE | OFlags::EXCL;
            let how = OFlags::WRONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            let how = if n < self.count { how } else { how | new };
            if n >= MAX_PARTS {
                return Err(ErrorKind::FileTooLarge.into());
            }
            let mode = Mode::from_raw_mode(0o664);
            let fd = rustix::fs::openat(&self.dir, name.as_str(), how, mode);
            let file = File::from(fd.map_err(Error::from)?);
            self.count = self.count.max(n + 1);
            self.open = Some((n, file));
        }
        match &self.open {
            Some((_, file)) => Ok(file),
            None => Err(ErrorKind::Other.into()),
        }
    }

    /// The names of the files when the archive is called `name`.
    fn names(&self, name: &str) -> Vec<String> {
        // (what fits into one part is one plain file)
        match self.part.is_none() || self.count == 1 {
            true => vec![name.to_owned()],
            false => (0..self.count).map(|n| part_name(name, n)).collect(),
        }
    }

    /// Everything is written: the archive gets its name, or its parts theirs. The names. What was
    /// saved under it meanwhile stays (packing takes minutes): then the archive gets a number.
    pub(super) fn finish(mut self) -> Result<Vec<String>, FsError> {
        if let Some((_, file)) = self.open.take() {
            file.sync_all().map_err(|e| FsError::from_io(&e))?;
        }
        let taken = |n: &str| {
            let mut all = self.names(n);
            all.extend([n.to_owned(), part_name(n, 0)]);
            all.iter().any(|n| there(&self.dir, n))
        };
        let names = self.names(&free(&self.asked.0, self.asked.1, taken)?);
        for (n, name) in names.iter().enumerate() {
            if let Err(e) = Fs::rename_in(&self.dir, &self.hidden_name(n), name, false) {
                names[..n].iter().for_each(|name| self.remove(name));
                return Err(e);
            }
        }
        self.count = 0;
        Ok(names)
    }

    fn remove(&self, name: &str) {
        let none = rustix::fs::AtFlags::empty();
        let _ = rustix::fs::unlinkat(&self.dir, name, none);
    }
}

impl Drop for Volumes {
    fn drop(&mut self) {
        (0..self.count).for_each(|n| self.remove(&self.hidden_name(n)));
    }
}

impl Write for Volumes {
    fn write(&mut self, data: &[u8]) -> IoResult<usize> {
        let size = self.part.unwrap_or(u64::MAX);
        let (n, within) = ((self.at / size) as usize, self.at % size);
        let room = usize::try_from(size - within).unwrap_or(usize::MAX);
        let len = data.len().min(room);
        self.file(n)?.write_all_at(&data[..len], within)?;
        self.at += len as u64;
        self.end = self.end.max(self.at);
        Ok(len)
    }

    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

fn moved(to: SeekFrom, at: u64, end: u64) -> IoResult<u64> {
    let place = match to {
        SeekFrom::Start(place) => Some(place),
        SeekFrom::Current(by) => at.checked_add_signed(by),
        SeekFrom::End(by) => end.checked_add_signed(by),
    };
    place.ok_or_else(|| ErrorKind::InvalidInput.into())
}

impl Seek for Volumes {
    fn seek(&mut self, to: SeekFrom) -> IoResult<u64> {
        self.at = moved(to, self.at, self.end)?;
        Ok(self.at)
    }
}

/// An archive as it is read: a file, or its parts in a row.
pub(super) struct Source {
    /// The files with the place each begins at.
    parts: Vec<(u64, File)>,
    at: u64,
    len: u64,
}

impl Source {
    /// Opens `archive`; the first part of a set opens all of it.
    pub(super) fn open(fs: &Fs, archive: &Loc) -> Result<Source, FsError> {
        let first = fs.open_read(archive)?;
        let mut source = Source {
            parts: Vec::new(),
            at: 0,
            len: 0,
        };
        source.add(first)?;
        let folder = archive.parent();
        let set = archive.name().and_then(|n| n.strip_suffix(FIRST));
        if let (Some(folder), Some(set)) = (folder, set) {
            for n in 1..MAX_PARTS {
                match fs.open_read(&folder.child(&part_name(set, n))?) {
                    Ok(next) => source.add(next)?,
                    Err(FsError::NotFound) => break,
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(source)
    }

    fn add(&mut self, file: File) -> Result<(), FsError> {
        let size = file.metadata().map_err(|e| FsError::from_io(&e))?.len();
        self.parts.push((self.len, file));
        self.len = self.len.saturating_add(size);
        Ok(())
    }

    /// Bytes in all.
    pub(super) fn len(&self) -> u64 {
        self.len
    }

    /// The one file it is; `None`: parts.
    pub(super) fn into_file(mut self) -> Option<File> {
        match self.parts.len() {
            1 => self.parts.pop().map(|(_, file)| file),
            _ => None,
        }
    }
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        // the last part that begins at or before the place
        let n = self.parts.partition_point(|(from, _)| *from <= self.at);
        for (from, file) in &self.parts[n.saturating_sub(1)..] {
            let read = file.read_at(buf, self.at.saturating_sub(*from))?;
            if read > 0 || buf.is_empty() {
                self.at += read as u64;
                return Ok(read);
            }
        }
        Ok(0)
    }
}

impl Seek for Source {
    fn seek(&mut self, to: SeekFrom) -> IoResult<u64> {
        self.at = moved(to, self.at, self.len)?;
        Ok(self.at)
    }
}
