//! A part of a disk as a drive of its own: a file system is made in it as on a stick, and nothing
//! outside it is read or written.

use std::fs::File;
use std::io::{ErrorKind, Read, Result as IoResult, Seek, SeekFrom, Write};
use std::os::unix::fs::FileExt;

/// `size` bytes of `disk` from byte `start`.
pub struct Window<'a> {
    disk: &'a File,
    start: u64,
    size: u64,
    at: u64,
}

impl<'a> Window<'a> {
    /// The part of `disk` that begins at `start`.
    pub fn new(disk: &'a File, start: u64, size: u64) -> Window<'a> {
        Window {
            disk,
            start,
            size,
            at: 0,
        }
    }

    /// How many of `wanted` bytes lie between the current place and the end.
    fn left(&self, wanted: usize) -> usize {
        let left = self.size.saturating_sub(self.at);
        left.min(wanted as u64) as usize
    }
}

impl Read for Window<'_> {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        let n = self.left(buf.len());
        let n = self.disk.read_at(&mut buf[..n], self.start + self.at)?;
        self.at += n as u64;
        Ok(n)
    }
}

impl Write for Window<'_> {
    fn write(&mut self, data: &[u8]) -> IoResult<usize> {
        let n = self.left(data.len());
        if n == 0 && !data.is_empty() {
            return Err(ErrorKind::StorageFull.into());
        }
        let n = self.disk.write_at(&data[..n], self.start + self.at)?;
        self.at += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> IoResult<()> {
        self.disk.sync_data()
    }
}

impl Seek for Window<'_> {
    fn seek(&mut self, to: SeekFrom) -> IoResult<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(d) => self.size.checked_add_signed(d),
            SeekFrom::Current(d) => self.at.checked_add_signed(d),
        };
        self.at = at.ok_or(ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_outside_is_touched() {
        let path = std::env::temp_dir().join(format!("volumed-window-{}", std::process::id()));
        std::fs::write(&path, vec![7u8; 4096]).unwrap();
        let file = File::options().read(true).write(true).open(&path).unwrap();
        let mut w = Window::new(&file, 1000, 100);
        w.write_all(&[1; 60]).unwrap();
        assert!(w.write_all(&[2; 60]).is_err(), "it ends after 40 of them");
        assert_eq!(w.seek(SeekFrom::End(0)).unwrap(), 100);
        assert!(w.seek(SeekFrom::Current(-101)).is_err());
        w.seek(SeekFrom::Start(50)).unwrap();
        let mut all = Vec::new();
        w.read_to_end(&mut all).unwrap();
        assert_eq!(all, [[1; 10].as_slice(), [2; 40].as_slice()].concat());
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes[..1000].iter().chain(&bytes[1100..]).all(|b| *b == 7));
        std::fs::remove_file(&path).unwrap();
    }
}
