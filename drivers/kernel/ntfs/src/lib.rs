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
//! Not read: compressed and encrypted files (they give [`Error::Unsupported`]), other data
//! streams than the unnamed one, links (reparse points are listed as what they are, not
//! followed).
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use binrw::io::{Read, Seek, SeekFrom};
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
    /// A file this reader does not read (compressed or encrypted).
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

    /// Reads from the file at `path` from `offset`; gives the bytes read (0 at the end).
    pub fn read(
        &self,
        disk: &mut impl Disk,
        path: &str,
        offset: u64,
        buf: &mut [u8],
    ) -> Result<usize, Error> {
        let mut stream = Stream { disk, at: 0 };
        let file = self.file(&mut stream, path)?;
        if file.is_directory() {
            return Err(Error::WrongKind);
        }
        let Some(item) = file.data(&mut stream, "") else {
            return Ok(0);
        };
        let item = item.map_err(|_| Error::Damaged)?;
        let attribute = item.to_attribute().map_err(|_| Error::Damaged)?;
        // a compressed or encrypted stream would be read as its raw bytes: refuse it instead
        if attribute.flags().bits() & 0x40FF != 0 {
            return Err(Error::Unsupported);
        }
        let mut value = attribute.value(&mut stream).map_err(|_| Error::Damaged)?;
        if offset >= value.len() {
            return Ok(0);
        }
        value
            .seek(&mut stream, SeekFrom::Start(offset))
            .map_err(|_| Error::Damaged)?;
        let mut done = 0;
        while done < buf.len() {
            let n = value
                .read(&mut stream, &mut buf[done..])
                .map_err(|_| Error::Damaged)?;
            if n == 0 {
                break;
            }
            done += n;
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests;
