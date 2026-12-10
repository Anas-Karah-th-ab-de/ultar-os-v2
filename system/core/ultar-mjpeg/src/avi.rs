//! A video as a camera delivers it: its JPEG pictures one after another in an AVI file
//! ("Motion JPEG"). Nothing is encoded again, so recording costs almost no computing; the
//! files are large (about 1 MB per second at 720p) and play in every common player – and in
//! the media app (`platform/ultar-playback` reads them). The picture rate is written at the
//! end, from the time the recording really took. Sound is not recorded yet.
//!
//! The camera app records with it (`apps/ultar-camera`, `video`); it lives here so that the
//! player's tests read files written by the very same code.

use std::io::{self, Seek, SeekFrom, Write};

/// Length of everything before the first picture.
const HEADER: u32 = 224;
/// Where the list of pictures (`movi`) starts; the index counts from here.
const MOVI: u32 = HEADER - 4;
/// A recording ends by itself before the file format's limit (4 GiB) is near.
pub const MAX_BYTES: u64 = 3 << 30;

fn le(out: &mut Vec<u8>, values: &[u32]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// The file's head for `frames` pictures of `w` x `h`, each shown `micros` long, with
/// `movi` bytes of pictures.
fn header(w: u32, h: u32, frames: u32, micros: u32, movi: u32, index: u32) -> Vec<u8> {
    let micros = micros.max(1);
    let mut o = Vec::with_capacity(HEADER as usize);
    o.extend_from_slice(b"RIFF");
    le(&mut o, &[HEADER - 8 + movi + index]);
    o.extend_from_slice(b"AVI LIST");
    le(&mut o, &[192]);
    o.extend_from_slice(b"hdrlavih");
    // has an index (0x10); one stream
    le(
        &mut o,
        &[56, micros, 0, 0, 0x10, frames, 0, 1, 0, w, h, 0, 0, 0, 0],
    );
    o.extend_from_slice(b"LIST");
    le(&mut o, &[116]);
    o.extend_from_slice(b"strlstrh");
    le(&mut o, &[56]);
    o.extend_from_slice(b"vidsMJPG");
    // rate / scale = pictures per second
    le(
        &mut o,
        &[0, 0, 0, micros, 1_000_000, 0, frames, 0, u32::MAX, 0],
    );
    for side in [0, 0, w, h] {
        o.extend_from_slice(&(side.min(u32::from(u16::MAX)) as u16).to_le_bytes());
    }
    o.extend_from_slice(b"strf");
    le(&mut o, &[40, 40, w, h]);
    o.extend_from_slice(&[1, 0, 24, 0]);
    o.extend_from_slice(b"MJPG");
    le(&mut o, &[w * h * 3, 0, 0, 0, 0]);
    o.extend_from_slice(b"LIST");
    le(&mut o, &[movi + 4]);
    o.extend_from_slice(b"movi");
    o
}

/// A running recording into `out`.
pub struct Recorder<W: Write + Seek> {
    out: W,
    size: (u32, u32),
    /// Place (from `movi`) and length of every picture.
    index: Vec<(u32, u32)>,
    bytes: u32,
}

impl<W: Write + Seek> Recorder<W> {
    /// Starts a recording of `w` x `h` pictures.
    pub fn new(mut out: W, w: u32, h: u32) -> io::Result<Recorder<W>> {
        out.write_all(&header(w, h, 0, 0, 0, 0))?;
        Ok(Recorder {
            out,
            size: (w, h),
            index: Vec::new(),
            bytes: 0,
        })
    }

    /// Pictures recorded so far.
    pub fn frames(&self) -> u32 {
        self.index.len() as u32
    }

    /// Whether the file has reached the size at which a recording ends.
    pub fn full(&self) -> bool {
        u64::from(self.bytes) >= MAX_BYTES
    }

    /// Adds one picture (a complete JPEG).
    pub fn frame(&mut self, jpeg: &[u8]) -> io::Result<()> {
        let len = u32::try_from(jpeg.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
        self.out.write_all(b"00dc")?;
        self.out.write_all(&len.to_le_bytes())?;
        self.out.write_all(jpeg)?;
        if len % 2 == 1 {
            self.out.write_all(&[0])?;
        }
        self.index.push((4 + self.bytes, len));
        self.bytes += 8 + len + len % 2;
        Ok(())
    }

    /// Ends the recording that took `micros` microseconds: writes the index and the head.
    pub fn finish(mut self, micros: u64) -> io::Result<W> {
        let frames = self.frames();
        let mut idx = Vec::with_capacity(8 + self.index.len() * 16);
        idx.extend_from_slice(b"idx1");
        le(&mut idx, &[frames * 16]);
        for (at, len) in &self.index {
            idx.extend_from_slice(b"00dc");
            // every picture is a key picture (0x10)
            le(&mut idx, &[0x10, *at, *len]);
        }
        self.out.write_all(&idx)?;
        let each = (micros / u64::from(frames.max(1))).clamp(1, 10_000_000) as u32;
        let (w, h) = self.size;
        self.out.seek(SeekFrom::Start(0))?;
        self.out
            .write_all(&header(w, h, frames, each, self.bytes, idx.len() as u32))?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// `MOVI` is where the index counts from (used by the tests).
pub const fn movi_start() -> u32 {
    MOVI
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn u32_at(data: &[u8], at: usize) -> u32 {
        u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
    }

    #[test]
    fn the_file_names_its_pictures_their_places_and_their_rate() {
        let mut rec = Recorder::new(Cursor::new(Vec::new()), 1280, 720).unwrap();
        let (a, b) = (
            vec![0xFF, 0xD8, 1, 2, 0xFF, 0xD9, 7],
            vec![0xFF, 0xD8, 0xFF, 0xD9],
        );
        rec.frame(&a).unwrap();
        rec.frame(&b).unwrap();
        assert_eq!(rec.frames(), 2);
        assert!(!rec.full());
        // two pictures in a fifth of a second: 10 a second
        let file = rec.finish(200_000).unwrap().into_inner();
        assert_eq!(header(1, 1, 0, 0, 0, 0).len(), HEADER as usize);
        assert_eq!(&file[..4], b"RIFF");
        assert_eq!(u32_at(&file, 4) as usize, file.len() - 8, "the whole file");
        assert_eq!(u32_at(&file, 32), 100_000, "microseconds per picture");
        assert_eq!(u32_at(&file, 48), 2, "pictures");
        assert_eq!((u32_at(&file, 64), u32_at(&file, 68)), (1280, 720));
        assert_eq!(&file[108..116], b"vidsMJPG");
        let movi = movi_start() as usize;
        assert_eq!(&file[movi..movi + 4], b"movi");
        // the index leads to each picture
        let idx = file.len() - 8 - 32;
        assert_eq!(&file[idx..idx + 4], b"idx1");
        for (n, jpeg) in [a, b].iter().enumerate() {
            let entry = idx + 8 + n * 16;
            let at = movi + u32_at(&file, entry + 8) as usize;
            let len = u32_at(&file, entry + 12) as usize;
            assert_eq!(&file[at..at + 4], b"00dc");
            assert_eq!(&file[at + 8..at + 8 + len], &jpeg[..]);
        }
    }
}
