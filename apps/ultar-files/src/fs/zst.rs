//! Zstandard as a row of frames (OFFEN-PLAN 9.8b): what Files packs is one frame for every
//! [`PIECE`], and what others pack in parallel is many frames too – all of them are read, with the
//! frames between them that hold no data left out.

use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};
use ruzstd::encoding::{compress_to_vec, CompressionLevel};
use std::io::{BufRead, BufReader, Error, Read, Result as IoResult, Write};

/// Bytes packed into one frame.
const PIECE: usize = 8 << 20;
/// Most memory a frame may ask for to look back.
const WINDOW: u64 = 128 << 20;

/// Packs what is written to it into frames on `to`.
pub(super) struct Packed<W: Write> {
    to: W,
    held: Vec<u8>,
}

impl<W: Write> Packed<W> {
    pub(super) fn new(to: W) -> Packed<W> {
        let held = Vec::new();
        Packed { to, held }
    }

    fn put(&mut self) -> IoResult<()> {
        if !self.held.is_empty() {
            let frame = compress_to_vec(&self.held[..], CompressionLevel::Fastest);
            self.to.write_all(&frame)?;
            self.held.clear();
        }
        Ok(())
    }

    /// Everything is packed.
    pub(super) fn finish(mut self) -> IoResult<W> {
        self.put()?;
        Ok(self.to)
    }
}

impl<W: Write> Write for Packed<W> {
    fn write(&mut self, data: &[u8]) -> IoResult<usize> {
        let n = data.len().min(PIECE - self.held.len());
        self.held.extend_from_slice(&data[..n]);
        if self.held.len() == PIECE {
            self.put()?;
        }
        Ok(n)
    }

    fn flush(&mut self) -> IoResult<()> {
        Ok(())
    }
}

/// Reads every frame of `input` in a row.
pub(super) struct Unpacked<R: Read> {
    input: BufReader<R>,
    decoder: FrameDecoder,
    /// A frame is open.
    open: bool,
}

impl<R: Read> Unpacked<R> {
    pub(super) fn new(input: R) -> Unpacked<R> {
        let mut decoder = FrameDecoder::new();
        decoder.set_max_window_size(WINDOW);
        Unpacked {
            input: BufReader::new(input),
            decoder,
            open: false,
        }
    }

    /// Opens the next frame; `false`: there is none.
    fn next(&mut self) -> IoResult<bool> {
        while !self.input.fill_buf()?.is_empty() {
            match self.decoder.reset(&mut self.input) {
                Ok(()) => return Ok(true),
                Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame {
                    length,
                    ..
                })) => {
                    let skipped = (&mut self.input).take(u64::from(length));
                    std::io::copy(&mut { skipped }, &mut std::io::sink())?;
                }
                Err(e) => return Err(Error::other(e)),
            }
        }
        Ok(false)
    }
}

impl<R: Read> Read for Unpacked<R> {
    fn read(&mut self, buf: &mut [u8]) -> IoResult<usize> {
        loop {
            if !self.open {
                self.open = self.next()?;
                if !self.open {
                    return Ok(0);
                }
            }
            while self.decoder.can_collect() == 0 && !self.decoder.is_finished() {
                let one = BlockDecodingStrategy::UptoBlocks(1);
                let decoded = self.decoder.decode_blocks(&mut self.input, one);
                decoded.map_err(Error::other)?;
            }
            let n = self.decoder.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            self.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_frame_is_read_and_empty_ones_are_left_out() {
        let text: Vec<u8> = (0..PIECE + 70_000).map(|i| (i / 7 % 251) as u8).collect();
        let mut packed = Packed::new(Vec::new());
        packed.write_all(&text).unwrap();
        let mut file = packed.finish().unwrap();
        assert!(file.len() < text.len());
        // a frame of somebody's own between them holds nothing of the file
        let mut skipped = 0x184D_2A53u32.to_le_bytes().to_vec();
        skipped.extend(5u32.to_le_bytes());
        skipped.extend(b"notes");
        file.extend(&skipped);
        file.extend(compress_to_vec(&b"end"[..], CompressionLevel::Fastest));
        let mut all = Vec::new();
        Unpacked::new(&file[..]).read_to_end(&mut all).unwrap();
        assert!(all[..text.len()] == text && &all[text.len()..] == b"end");
        // a torn file is an error, not a shorter one; nothing at all is no file
        let torn = &file[..file.len() - 3];
        assert!(Unpacked::new(torn).read_to_end(&mut Vec::new()).is_err());
        assert!(Unpacked::new(&b"no frame"[..]).read(&mut [0; 9]).is_err());
        assert_eq!(Unpacked::new(&b""[..]).read(&mut [0; 9]).unwrap(), 0);
    }
}
