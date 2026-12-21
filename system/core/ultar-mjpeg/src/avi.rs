//! A video as a camera delivers it: its JPEG pictures one after another in an AVI file
//! ("Motion JPEG"). Nothing is encoded again, so recording costs almost no computing; the
//! files are large (about 1 MB per second at 720p) and play in every common player – and in
//! the media app (`platform/ultar-playback` reads them). The picture rate is written at the
//! end, from the time the recording really took. With [`Recorder::with_sound`] the sound of the
//! microphone goes in as a second stream (16-bit PCM, chunks `01wb` between the pictures).
//!
//! The camera app records with it (`apps/ultar-camera`, `video`); it lives here so that the
//! player's tests read files written by the very same code.

use std::io::{self, Seek, SeekFrom, Write};

/// Length of everything before the first picture.
const HEADER: u32 = 224;
/// Where the list of pictures (`movi`) starts; the index counts from here.
const MOVI: u32 = HEADER - 4;
/// The same with a sound stream (its stream list of 102 bytes comes after the video's).
const HEADER_SOUND: u32 = HEADER + SOUND_LIST;
/// The stream list of the sound: `LIST` + size + `strl` + `strh` (56) + `strf` (18).
const SOUND_LIST: u32 = 8 + 4 + 8 + 56 + 8 + 18;
/// A recording ends by itself before the file format's limit (4 GiB) is near.
pub const MAX_BYTES: u64 = 3 << 30;

fn le(out: &mut Vec<u8>, values: &[u32]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// The sound of a recording: 16-bit PCM, `rate` frames a second of `channels` samples, and
/// how many frames were written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound {
    /// Frames a second.
    pub rate: u32,
    /// Samples a frame (1 or 2).
    pub channels: u16,
    /// Frames written.
    pub frames: u32,
}

impl Sound {
    fn block(&self) -> u32 {
        u32::from(self.channels) * 2
    }

    /// The stream list of the sound (`strl` with `strh` `auds` and a PCM `WAVEFORMATEX`).
    fn list(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(SOUND_LIST as usize);
        o.extend_from_slice(b"LIST");
        le(&mut o, &[SOUND_LIST - 8]);
        o.extend_from_slice(b"strlstrh");
        le(&mut o, &[56]);
        o.extend_from_slice(b"auds");
        // handler, flags, priority and language, initial frames, scale (one block), rate (bytes a
        // second), start, length (blocks), buffer size, quality (-1), sample size (one block)
        let block = self.block();
        le(
            &mut o,
            &[
                0,
                0,
                0,
                0,
                block,
                self.rate * block,
                0,
                self.frames,
                0,
                u32::MAX,
                block,
            ],
        );
        o.extend_from_slice(&[0; 8]);
        o.extend_from_slice(b"strf");
        le(&mut o, &[18]);
        // PCM (1), channels, rate, bytes a second, block, 16 bits, no extra bytes
        o.extend_from_slice(&1u16.to_le_bytes());
        o.extend_from_slice(&self.channels.to_le_bytes());
        le(&mut o, &[self.rate, self.rate * block]);
        o.extend_from_slice(&(block as u16).to_le_bytes());
        o.extend_from_slice(&16u16.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        debug_assert_eq!(o.len(), SOUND_LIST as usize);
        o
    }
}

/// The file's head for `frames` pictures of `w` x `h`, each shown `micros` long, with
/// `movi` bytes of chunks, and the sound if there is one.
fn header(
    w: u32,
    h: u32,
    (frames, micros): (u32, u32),
    (movi, index): (u32, u32),
    sound: Option<Sound>,
) -> Vec<u8> {
    let micros = micros.max(1);
    let (head, streams) = match sound {
        Some(_) => (HEADER_SOUND, 2),
        None => (HEADER, 1),
    };
    let mut o = Vec::with_capacity(head as usize);
    o.extend_from_slice(b"RIFF");
    le(&mut o, &[head - 8 + movi + index]);
    o.extend_from_slice(b"AVI LIST");
    le(&mut o, &[head - 32]);
    o.extend_from_slice(b"hdrlavih");
    // has an index (0x10); one or two streams
    le(
        &mut o,
        &[
            56, micros, 0, 0, 0x10, frames, 0, streams, 0, w, h, 0, 0, 0, 0,
        ],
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
    if let Some(sound) = sound {
        o.extend_from_slice(&sound.list());
    }
    o.extend_from_slice(b"LIST");
    le(&mut o, &[movi + 4]);
    o.extend_from_slice(b"movi");
    debug_assert_eq!(o.len(), head as usize);
    o
}

/// A running recording into `out`.
pub struct Recorder<W: Write + Seek> {
    out: W,
    size: (u32, u32),
    /// Name, place (from `movi`) and length of every chunk.
    index: Vec<([u8; 4], u32, u32)>,
    bytes: u32,
    frames: u32,
    sound: Option<Sound>,
}

impl<W: Write + Seek> Recorder<W> {
    /// Starts a recording of `w` x `h` pictures without sound.
    pub fn new(out: W, w: u32, h: u32) -> io::Result<Recorder<W>> {
        Self::start(out, w, h, None)
    }

    /// Starts a recording of `w` x `h` pictures with 16-bit PCM sound of `rate` frames a second
    /// and `channels` (1 or 2) samples a frame.
    pub fn with_sound(out: W, w: u32, h: u32, rate: u32, channels: u16) -> io::Result<Recorder<W>> {
        if !(1..=2).contains(&channels) || !(8_000..=192_000).contains(&rate) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let sound = Sound {
            rate,
            channels,
            frames: 0,
        };
        Self::start(out, w, h, Some(sound))
    }

    fn start(mut out: W, w: u32, h: u32, sound: Option<Sound>) -> io::Result<Recorder<W>> {
        out.write_all(&header(w, h, (0, 0), (0, 0), sound))?;
        Ok(Recorder {
            out,
            size: (w, h),
            index: Vec::new(),
            bytes: 0,
            frames: 0,
            sound,
        })
    }

    /// Pictures recorded so far.
    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Whether the recording has a sound stream.
    pub fn has_sound(&self) -> bool {
        self.sound.is_some()
    }

    /// Frames of sound recorded so far.
    pub fn sound_frames(&self) -> u32 {
        self.sound.map_or(0, |s| s.frames)
    }

    /// Whether the file has reached the size at which a recording ends.
    pub fn full(&self) -> bool {
        u64::from(self.bytes) >= MAX_BYTES
    }

    fn chunk(&mut self, name: [u8; 4], data: &[u8]) -> io::Result<()> {
        let len = u32::try_from(data.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
        self.out.write_all(&name)?;
        self.out.write_all(&len.to_le_bytes())?;
        self.out.write_all(data)?;
        if len % 2 == 1 {
            self.out.write_all(&[0])?;
        }
        self.index.push((name, 4 + self.bytes, len));
        self.bytes += 8 + len + len % 2;
        Ok(())
    }

    /// Adds one picture (a complete JPEG).
    pub fn frame(&mut self, jpeg: &[u8]) -> io::Result<()> {
        self.chunk(*b"00dc", jpeg)?;
        self.frames += 1;
        Ok(())
    }

    /// Adds sound (interleaved samples, whole frames; a rest is left out). A recording without
    /// sound refuses it.
    pub fn sound(&mut self, samples: &[i16]) -> io::Result<()> {
        let Some(mut sound) = self.sound else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let channels = usize::from(sound.channels);
        let whole = samples.len() / channels * channels;
        if whole == 0 {
            return Ok(());
        }
        let bytes: Vec<u8> = samples[..whole]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        self.chunk(*b"01wb", &bytes)?;
        sound.frames += (whole / channels) as u32;
        self.sound = Some(sound);
        Ok(())
    }

    /// Ends the recording that took `micros` microseconds: writes the index and the head.
    pub fn finish(mut self, micros: u64) -> io::Result<W> {
        let frames = self.frames;
        let mut idx = Vec::with_capacity(8 + self.index.len() * 16);
        idx.extend_from_slice(b"idx1");
        le(&mut idx, &[self.index.len() as u32 * 16]);
        for (name, at, len) in &self.index {
            idx.extend_from_slice(name);
            // every picture is a key picture (0x10), and so is every block of sound
            le(&mut idx, &[0x10, *at, *len]);
        }
        self.out.write_all(&idx)?;
        let each = (micros / u64::from(frames.max(1))).clamp(1, 10_000_000) as u32;
        let (w, h) = self.size;
        self.out.seek(SeekFrom::Start(0))?;
        let head = header(
            w,
            h,
            (frames, each),
            (self.bytes, idx.len() as u32),
            self.sound,
        );
        self.out.write_all(&head)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// `MOVI` is where the index counts from (used by the tests).
pub const fn movi_start() -> u32 {
    MOVI
}

/// Where `movi` starts in a recording with sound.
pub const fn movi_start_with_sound() -> u32 {
    HEADER_SOUND - 4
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
        assert_eq!(header(1, 1, (0, 0), (0, 0), None).len(), HEADER as usize);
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

    #[test]
    fn sound_is_a_second_stream_between_the_pictures() {
        let mut rec = Recorder::with_sound(Cursor::new(Vec::new()), 640, 480, 48_000, 1).unwrap();
        assert!(rec.has_sound());
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xD9];
        rec.frame(&jpeg).unwrap();
        rec.sound(&[1, -2, 3]).unwrap();
        rec.frame(&jpeg).unwrap();
        rec.sound(&[4; 480]).unwrap();
        assert_eq!((rec.frames(), rec.sound_frames()), (2, 483));
        let file = rec.finish(66_666).unwrap().into_inner();
        assert_eq!(u32_at(&file, 4) as usize, file.len() - 8, "the whole file");
        assert_eq!(
            u32_at(&file, 16) as usize,
            HEADER_SOUND as usize - 32,
            "hdrl"
        );
        assert_eq!(u32_at(&file, 56), 2, "two streams");
        assert_eq!(u32_at(&file, 48), 2, "pictures");
        // the sound's stream list after the video's
        let s = 224 - 12;
        assert_eq!(&file[s..s + 4], b"LIST");
        assert_eq!(&file[s + 8..s + 16], b"strlstrh");
        assert_eq!(&file[s + 20..s + 24], b"auds");
        let strh = s + 20;
        assert_eq!(
            (u32_at(&file, strh + 20), u32_at(&file, strh + 24)),
            (2, 96_000)
        );
        assert_eq!(u32_at(&file, strh + 32), 483, "frames of sound");
        let strf = s + 8 + 4 + 8 + 56;
        assert_eq!(&file[strf..strf + 4], b"strf");
        assert_eq!(
            u16::from_le_bytes([file[strf + 8], file[strf + 9]]),
            1,
            "PCM"
        );
        assert_eq!(u32_at(&file, strf + 12), 48_000);
        let movi = movi_start_with_sound() as usize;
        assert_eq!(&file[movi..movi + 4], b"movi");
        assert_eq!(&file[movi + 4..movi + 8], b"00dc");
        // the index names all four chunks in order, each where it is
        let idx = file.len() - 8 - 4 * 16;
        assert_eq!(&file[idx..idx + 4], b"idx1");
        let names: Vec<&[u8]> = (0..4)
            .map(|n| &file[idx + 8 + n * 16..idx + 12 + n * 16])
            .collect();
        assert_eq!(names, [b"00dc", b"01wb", b"00dc", b"01wb"]);
        let entry = idx + 8 + 16;
        let at = movi + u32_at(&file, entry + 8) as usize;
        assert_eq!(&file[at..at + 4], b"01wb");
        assert_eq!(u32_at(&file, at + 4), 6, "three samples, two bytes each");
        assert_eq!(&file[at + 8..at + 14], &[1, 0, 0xFE, 0xFF, 3, 0]);
        // a recording without sound refuses it; nonsense formats are refused
        let mut silent = Recorder::new(Cursor::new(Vec::new()), 1, 1).unwrap();
        assert!(silent.sound(&[1]).is_err());
        assert!(Recorder::with_sound(Cursor::new(Vec::new()), 1, 1, 48_000, 3).is_err());
        assert!(Recorder::with_sound(Cursor::new(Vec::new()), 1, 1, 10, 1).is_err());
    }
}
