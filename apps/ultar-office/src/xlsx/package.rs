//! The parts of an `.xlsx`, read and written piece by piece: the sheets and the texts of a large
//! list are hundreds of megabytes, and none of them is held whole beside the workbook itself.

use super::{MAX_PART_BYTES, TOO_LARGE};
use std::io::{BufReader, Cursor, Read, Take, Write};
use zip::read::ZipFile;
use zip::result::ZipError;

/// So much is gathered before it goes into the zip file.
const PIECE: usize = 1 << 16;

type Archive<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

/// The zip file in `bytes`.
pub(super) fn archive(bytes: &[u8]) -> Result<Archive<'_>, String> {
    zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("not a zip/office file: {e}"))
}

/// A part while it is read. One that goes on behind [`MAX_PART_BYTES`], whatever the file says
/// about its size, ends in an error.
pub(super) struct Bounded<R>(Take<R>);

impl<R: Read> Read for Bounded<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(buf)?;
        if n == 0 && self.0.limit() == 0 && !buf.is_empty() {
            return Err(std::io::Error::other(TOO_LARGE));
        }
        Ok(n)
    }
}

/// A part of a file in memory, unpacked piece by piece.
pub(super) type Unpacked<'a, 'b> = BufReader<Bounded<ZipFile<'a, Cursor<&'b [u8]>>>>;

/// Opens the part `name`; `None`: there is none.
pub(super) fn open<'a, 'b>(
    archive: &'a mut Archive<'b>,
    name: &str,
) -> Result<Option<Unpacked<'a, 'b>>, String> {
    match archive.by_name(name) {
        Ok(file) if file.size() > MAX_PART_BYTES => Err(TOO_LARGE.into()),
        Ok(file) => Ok(Some(BufReader::new(Bounded(file.take(MAX_PART_BYTES + 1))))),
        Err(ZipError::FileNotFound) => Ok(None),
        Err(e) => Err(format!("{name}: {e}")),
    }
}

/// Why the part `name` could not be read to its end.
pub(super) fn broken(name: &str, e: &quick_xml::Error) -> String {
    match e {
        quick_xml::Error::Io(io) if io.to_string() == TOO_LARGE => TOO_LARGE.into(),
        e => format!("{name}: {e}"),
    }
}

/// A workbook file while it is written, part after part. No part gets larger than it may be to be
/// read again: what is saved here can be opened here.
pub(super) struct Package {
    zip: zip::ZipWriter<Cursor<Vec<u8>>>,
    piece: String,
    written: u64,
}

impl Package {
    pub(super) fn new() -> Package {
        Package {
            zip: zip::ZipWriter::new(Cursor::new(Vec::new())),
            piece: String::new(),
            written: 0,
        }
    }

    /// Begins the part `name`; what is [`text`](Self::text) from now on belongs to it.
    pub(super) fn part(&mut self, name: &str) -> Result<(), String> {
        self.flush()?;
        self.written = 0;
        let packed = zip::CompressionMethod::Deflated;
        let options = zip::write::SimpleFileOptions::default().compression_method(packed);
        let begun = self.zip.start_file(name, options);
        begun.map_err(|e| e.to_string())
    }

    /// The part `name` with all it holds.
    pub(super) fn whole(&mut self, name: &str, text: &str) -> Result<(), String> {
        self.part(name)?;
        self.text(text)
    }

    /// More text of the part.
    pub(super) fn text(&mut self, text: &str) -> Result<(), String> {
        self.written += text.len() as u64;
        if self.written > MAX_PART_BYTES {
            return Err(TOO_LARGE.into());
        }
        self.piece.push_str(text);
        if self.piece.len() < PIECE {
            return Ok(());
        }
        self.flush()
    }

    fn flush(&mut self) -> Result<(), String> {
        let written = self.zip.write_all(self.piece.as_bytes());
        self.piece.clear();
        written.map_err(|e| e.to_string())
    }

    /// The finished file.
    pub(super) fn finish(mut self) -> Result<Vec<u8>, String> {
        self.flush()?;
        let file = self.zip.finish().map_err(|e| e.to_string())?;
        Ok(file.into_inner())
    }
}
