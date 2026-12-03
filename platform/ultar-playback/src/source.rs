//! Where a file's bytes come from: the memory (a page's file, fetched whole) or an open file
//! (read as it plays, so a long film does not have to fit into the memory).
//!
//! The sound and the picture threads each read at their own position: an open file is read
//! with `pread` (`read_at`), never through the shared file position.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::FileExt;
use std::sync::Arc;

/// The file's bytes in the memory, shared by the sound and the picture threads.
#[derive(Clone)]
pub struct Bytes(pub Arc<Vec<u8>>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// A file to play.
#[derive(Clone)]
pub enum Source {
    /// Its bytes, in the memory.
    Memory(Bytes),
    /// An open regular file and its length when it was opened.
    File(Arc<File>, u64),
}

impl Source {
    /// An open file. Its length is read once: a file that grows later is played to this end,
    /// one that shrinks ends early (a short read is the end, never an error to crash on).
    pub fn file(file: File) -> io::Result<Source> {
        let len = file.metadata()?.len();
        Ok(Source::File(Arc::new(file), len))
    }

    /// Length in bytes.
    pub fn len(&self) -> u64 {
        match self {
            Source::Memory(bytes) => bytes.0.len() as u64,
            Source::File(_, len) => *len,
        }
    }

    /// `true` for an empty file.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A reader of its own, at the start.
    pub fn reader(&self) -> Reader {
        Reader {
            source: self.clone(),
            at: 0,
        }
    }
}

impl From<Bytes> for Source {
    fn from(bytes: Bytes) -> Source {
        Source::Memory(bytes)
    }
}

/// One reader of a [`Source`] with its own position.
pub struct Reader {
    source: Source,
    at: u64,
}

impl Read for Reader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = self.source.len();
        if self.at >= len || buf.is_empty() {
            return Ok(0);
        }
        let want = buf
            .len()
            .min(usize::try_from(len - self.at).unwrap_or(usize::MAX));
        let got = match &self.source {
            Source::Memory(bytes) => {
                let from = self.at as usize;
                buf[..want].copy_from_slice(&bytes.0[from..from + want]);
                want
            }
            Source::File(file, _) => file.read_at(&mut buf[..want], self.at)?,
        };
        self.at += got as u64;
        Ok(got)
    }
}

impl Seek for Reader {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let len = self.source.len();
        let target = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(d) => len.checked_add_signed(d),
            SeekFrom::Current(d) => self.at.checked_add_signed(d),
        };
        let target = target.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        self.at = target;
        Ok(target)
    }
}

impl symphonia::core::io::MediaSource for Reader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.source.len())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use std::io::Write;

    #[test]
    fn two_readers_of_one_file_do_not_disturb_each_other() {
        let path = std::env::temp_dir().join(format!("ultar-playback-{}", std::process::id()));
        File::create(&path)
            .unwrap()
            .write_all(b"0123456789")
            .unwrap();
        let source = Source::file(File::open(&path).unwrap()).unwrap();
        std::fs::remove_file(&path).unwrap();
        let (mut a, mut b) = (source.reader(), source.reader());
        let mut buf = [0u8; 4];
        a.read_exact(&mut buf).unwrap();
        b.seek(SeekFrom::End(-2)).unwrap();
        let mut end = Vec::new();
        b.read_to_end(&mut end).unwrap();
        assert_eq!((&buf, end.as_slice()), (b"0123", &b"89"[..]));
        a.read_exact(&mut buf).unwrap();
        assert_eq!(&buf, b"4567");
        assert!(a.seek(SeekFrom::Current(-100)).is_err());
    }

    #[test]
    fn the_memory_reads_the_same_way() {
        let source = Source::from(Bytes(Arc::new(b"abcdef".to_vec())));
        let mut r = source.reader();
        r.seek(SeekFrom::Start(4)).unwrap();
        let mut rest = Vec::new();
        r.read_to_end(&mut rest).unwrap();
        assert_eq!(rest, b"ef");
        assert_eq!(r.read(&mut [0u8; 4]).unwrap(), 0);
    }
}
