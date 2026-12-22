//! A video as a camera delivers it: its JPEG pictures one after another in an AVI file
//! ("Motion JPEG"). Nothing is encoded again, so recording costs almost no computing; the
//! files are large (about 1 MB per second at 720p) and play in every common player – and in
//! the media app (`platform/ultar-playback` reads them). The picture rate is written at the
//! end, from the time the recording really took. With [`Recorder::with_sound`] a second stream
//! carries the sound as it was recorded (PCM, 16 bit, chunks `01wb` between the pictures); the
//! file then has two stream lists in its head.
//!
//! The camera app records with it (`apps/ultar-camera`, `video`); it lives here so that the
//! player's tests read files written by the very same code.

use std::io::{self, Seek, SeekFrom, Write};

/// Length of everything before the first picture.
const HEADER: u32 = 224;
/// Where the list of pictures (`movi`) starts; the index counts from here.
const MOVI: u32 = HEADER - 4;
/// What the sound stream's list adds to the head (`LIST` + `strl` + `strh` + `strf`).
const SOUND_LIST: u32 = 8 + 4 + 8 + 56 + 8 + 18;

/// The sound of a recording: PCM, 16 bit, interleaved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound {
    /// Samples per second.
    pub rate: u32,
    /// Channels (1 or 2).
    pub channels: u16,
}

impl Sound {
    fn block(self) -> u32 {
        u32::from(self.channels) * 2
    }
}
/// A recording ends by itself before the file format's limit (4 GiB) is near.
pub const MAX_BYTES: u64 = 3 << 30;

fn le(out: &mut Vec<u8>, values: &[u32]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// The file's head for `frames` pictures of `w` x `h`, each shown `micros` long, with
/// `movi` bytes of pictures (and sound), and `sound` with the bytes of sound recorded.
fn header(
    w: u32,
    h: u32,
    frames: u32,
    micros: u32,
    movi: u32,
    index: u32,
    sound: Option<(Sound, u32)>,
) -> Vec<u8> {
    let micros = micros.max(1);
    let extra = if sound.is_some() { SOUND_LIST } else { 0 };
    let mut o = Vec::with_capacity((HEADER + extra) as usize);
    o.extend_from_slice(b"RIFF");
    le(&mut o, &[HEADER + extra - 8 + movi + index]);
    o.extend_from_slice(b"AVI LIST");
    le(&mut o, &[192 + extra]);
    o.extend_from_slice(b"hdrlavih");
    // has an index (0x10); one or two streams
    let streams = 1 + u32::from(sound.is_some());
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
    if let Some((s, bytes)) = sound {
        sound_list(&mut o, s, bytes);
    }
    o.extend_from_slice(b"LIST");
    le(&mut o, &[movi + 4]);
    o.extend_from_slice(b"movi");
    o
}

/// The sound stream's list in the head: `strh` (`auds`) and `strf` (WAVEFORMATEX), `bytes` of
/// sound recorded.
fn sound_list(o: &mut Vec<u8>, s: Sound, bytes: u32) {
    let block = s.block();
    o.extend_from_slice(b"LIST");
    le(o, &[SOUND_LIST - 8]);
    o.extend_from_slice(b"strlstrh");
    le(o, &[56]);
    o.extend_from_slice(b"auds");
    // handler, flags, priority+language, initial frames; scale = one block, rate = bytes a
    // second (so rate / scale = samples a second), start, length in samples, buffer,
    // quality, sample size = one block, frame rectangle
    le(
        o,
        &[
            0,
            0,
            0,
            0,
            block,
            s.rate * block,
            0,
            bytes / block,
            0,
            u32::MAX,
            block,
            0,
            0,
        ],
    );
    o.extend_from_slice(b"strf");
    le(o, &[18]);
    // WAVEFORMATEX: PCM, channels, rate, bytes a second, block, 16 bit, no extra
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&s.channels.to_le_bytes());
    le(o, &[s.rate, s.rate * block]);
    o.extend_from_slice(&(block as u16).to_le_bytes());
    o.extend_from_slice(&16u16.to_le_bytes());
    o.extend_from_slice(&0u16.to_le_bytes());
}

/// A running recording into `out`.
pub struct Recorder<W: Write + Seek> {
    out: W,
    size: (u32, u32),
    /// Chunk, place (from `movi`) and length of every picture and piece of sound.
    index: Vec<([u8; 4], u32, u32)>,
    bytes: u32,
    /// The sound stream and the bytes of sound recorded.
    sound: Option<(Sound, u32)>,
    frames: u32,
}

impl<W: Write + Seek> Recorder<W> {
    /// Starts a recording of `w` x `h` pictures.
    pub fn new(out: W, w: u32, h: u32) -> io::Result<Recorder<W>> {
        Self::start(out, w, h, None)
    }

    /// Starts a recording of `w` x `h` pictures with sound in `sound`'s format
    /// ([`Recorder::sound`] adds it as it comes).
    pub fn with_sound(out: W, w: u32, h: u32, sound: Sound) -> io::Result<Recorder<W>> {
        if !(1..=2).contains(&sound.channels) || !(8_000..=192_000).contains(&sound.rate) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Self::start(out, w, h, Some((sound, 0)))
    }

    fn start(mut out: W, w: u32, h: u32, sound: Option<(Sound, u32)>) -> io::Result<Recorder<W>> {
        out.write_all(&header(w, h, 0, 0, 0, 0, sound))?;
        Ok(Recorder {
            out,
            size: (w, h),
            index: Vec::new(),
            bytes: 0,
            sound,
            frames: 0,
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

    /// Frames of sound recorded so far (one sample per channel each; 0 without sound).
    pub fn sound_frames(&self) -> u32 {
        self.sound
            .map_or(0, |(format, bytes)| bytes / format.block())
    }

    /// Bytes of sound recorded so far (0 without sound).
    pub fn sound_bytes(&self) -> u32 {
        self.sound.map_or(0, |s| s.1)
    }

    fn chunk(&mut self, id: [u8; 4], data: &[u8]) -> io::Result<u32> {
        let len = u32::try_from(data.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
        self.out.write_all(&id)?;
        self.out.write_all(&len.to_le_bytes())?;
        self.out.write_all(data)?;
        if len % 2 == 1 {
            self.out.write_all(&[0])?;
        }
        self.index.push((id, 4 + self.bytes, len));
        self.bytes += 8 + len + len % 2;
        Ok(len)
    }

    /// Adds sound recorded since the last call (interleaved samples in the format given to
    /// [`Recorder::with_sound`]; whole blocks only, a rest is refused). Without sound: an error.
    pub fn sound(&mut self, samples: &[i16]) -> io::Result<()> {
        let Some((format, _)) = self.sound else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        if samples.is_empty() {
            return Ok(());
        }
        if !samples.len().is_multiple_of(usize::from(format.channels)) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let len = self.chunk(*b"01wb", &bytes)?;
        if let Some(s) = self.sound.as_mut() {
            s.1 += len;
        }
        Ok(())
    }

    /// Whether the file has reached the size at which a recording ends.
    pub fn full(&self) -> bool {
        u64::from(self.bytes) >= MAX_BYTES
    }

    /// Adds one picture (a complete JPEG).
    pub fn frame(&mut self, jpeg: &[u8]) -> io::Result<()> {
        self.chunk(*b"00dc", jpeg)?;
        self.frames += 1;
        Ok(())
    }

    /// Ends the recording that took `micros` microseconds: writes the index and the head.
    pub fn finish(mut self, micros: u64) -> io::Result<W> {
        let frames = self.frames();
        let mut idx = Vec::with_capacity(8 + self.index.len() * 16);
        idx.extend_from_slice(b"idx1");
        le(&mut idx, &[self.index.len() as u32 * 16]);
        for (id, at, len) in &self.index {
            idx.extend_from_slice(id);
            // every picture is a key picture, and so is every piece of sound (0x10)
            le(&mut idx, &[0x10, *at, *len]);
        }
        self.out.write_all(&idx)?;
        let each = (micros / u64::from(frames.max(1))).clamp(1, 10_000_000) as u32;
        let (w, h) = self.size;
        self.out.seek(SeekFrom::Start(0))?;
        self.out.write_all(&header(
            w,
            h,
            frames,
            each,
            self.bytes,
            idx.len() as u32,
            self.sound,
        ))?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// `MOVI` is where the index counts from (used by the tests).
pub const fn movi_start() -> u32 {
    MOVI
}

/// Where the index counts from in a file with sound (used by the tests).
pub const fn movi_start_with_sound() -> u32 {
    MOVI + SOUND_LIST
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
        assert_eq!(header(1, 1, 0, 0, 0, 0, None).len(), HEADER as usize);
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
    fn sound_goes_between_the_pictures_and_the_head_names_it() {
        let format = Sound {
            rate: 48_000,
            channels: 2,
        };
        let mut rec = Recorder::with_sound(Cursor::new(Vec::new()), 640, 480, format).unwrap();
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xD9];
        let tone: Vec<i16> = (0..960).map(|i| (i * 7) as i16).collect();
        rec.frame(&jpeg).unwrap();
        rec.sound(&tone).unwrap();
        rec.frame(&jpeg).unwrap();
        rec.sound(&tone[..480]).unwrap();
        // a half block is refused
        assert!(rec.sound(&tone[..3]).is_err());
        assert_eq!((rec.frames(), rec.sound_bytes()), (2, 2880));
        let file = rec.finish(1_000_000).unwrap().into_inner();
        assert_eq!(
            header(1, 1, 0, 0, 0, 0, Some((format, 0))).len(),
            (HEADER + SOUND_LIST) as usize
        );
        assert_eq!(u32_at(&file, 4) as usize, file.len() - 8, "the whole file");
        assert_eq!(u32_at(&file, 56), 2, "two streams");
        assert_eq!(u32_at(&file, 48), 2, "pictures, not pieces of sound");
        // the sound stream's head: 48 kHz stereo, 720 samples
        let strh = HEADER as usize - 12 + 12 + 8;
        assert_eq!(&file[strh - 20..strh - 16], b"LIST");
        assert_eq!(&file[strh..strh + 4], b"auds");
        assert_eq!(u32_at(&file, strh + 20), 4, "scale: one block");
        assert_eq!(u32_at(&file, strh + 24), 192_000, "bytes a second");
        assert_eq!(u32_at(&file, strh + 32), 720, "samples");
        let wave = strh + 56 + 8;
        assert_eq!(&file[wave - 8..wave - 4], b"strf");
        assert_eq!(u16::from_le_bytes([file[wave], file[wave + 1]]), 1, "PCM");
        assert_eq!(u32_at(&file, wave + 4), 48_000);
        let movi = movi_start_with_sound() as usize;
        assert_eq!(&file[movi..movi + 4], b"movi");
        assert_eq!(rec_index(&file), 4);
    }

    /// Entries of the index of `file`.
    fn rec_index(file: &[u8]) -> usize {
        let start = (movi_start_with_sound() + 4) as usize;
        let movi_len = u32_at(file, start - 8) as usize - 4;
        u32_at(file, start + movi_len + 4) as usize / 16
    }

    #[test]
    fn the_index_leads_to_pictures_and_sound() {
        let format = Sound {
            rate: 48_000,
            channels: 2,
        };
        let mut rec = Recorder::with_sound(Cursor::new(Vec::new()), 640, 480, format).unwrap();
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xD9];
        let tone: Vec<i16> = (0..960).map(|i| (i * 7) as i16).collect();
        rec.frame(&jpeg).unwrap();
        rec.sound(&tone).unwrap();
        rec.frame(&jpeg).unwrap();
        rec.sound(&tone[..480]).unwrap();
        let file = rec.finish(1_000_000).unwrap().into_inner();
        let movi = movi_start_with_sound() as usize;
        // the index leads to every chunk, sound included
        let idx = file.len() - 8 - 4 * 16;
        assert_eq!(&file[idx..idx + 4], b"idx1");
        let ids: Vec<&[u8]> = (0..4)
            .map(|n| &file[idx + 8 + n * 16..idx + 12 + n * 16])
            .collect();
        assert_eq!(ids, [&b"00dc"[..], b"01wb", b"00dc", b"01wb"]);
        let entry = idx + 8 + 16;
        let at = movi + u32_at(&file, entry + 8) as usize;
        assert_eq!(&file[at..at + 4], b"01wb");
        assert_eq!(i16::from_le_bytes([file[at + 8 + 2], file[at + 9 + 2]]), 7);
        // without sound the sound call is refused (gegenprobe: nothing changed for old files)
        let mut plain = Recorder::new(Cursor::new(Vec::new()), 1, 1).unwrap();
        assert!(plain.sound(&tone).is_err());
        assert!(Recorder::with_sound(
            Cursor::new(Vec::new()),
            1,
            1,
            Sound {
                rate: 0,
                channels: 2
            }
        )
        .is_err());
    }

    #[test]
    fn sound_is_a_second_stream_between_the_pictures() {
        let mono = Sound {
            rate: 48_000,
            channels: 1,
        };
        let mut rec = Recorder::with_sound(Cursor::new(Vec::new()), 640, 480, mono).unwrap();
        assert!(rec.has_sound());
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xD9];
        rec.frame(&jpeg).unwrap();
        rec.sound(&[1, -2, 3]).unwrap();
        rec.frame(&jpeg).unwrap();
        rec.sound(&[4; 480]).unwrap();
        assert_eq!((rec.frames(), rec.sound_frames()), (2, 483));
        let file = rec.finish(66_666).unwrap().into_inner();
        assert_eq!(u32_at(&file, 4) as usize, file.len() - 8, "the whole file");
        let head = (HEADER + SOUND_LIST) as usize;
        assert_eq!(u32_at(&file, 16) as usize, head - 32, "hdrl");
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
        assert!(!silent.has_sound() && silent.sound_frames() == 0);
        assert!(silent.sound(&[1]).is_err());
        for (rate, channels) in [(48_000, 3), (10, 1)] {
            let odd = Sound { rate, channels };
            assert!(Recorder::with_sound(Cursor::new(Vec::new()), 1, 1, odd).is_err());
        }
    }
}
