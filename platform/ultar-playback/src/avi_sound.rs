//! The sound of an AVI file: a stream of 16-bit PCM (`auds`, format 1), mono or stereo – what the
//! camera app records with the person's yes for the microphone (OFFEN-PLAN 4.1c) and what many
//! cameras write. Its chunks (`01wb`) are found through the index or by walking the `movi` list,
//! like the pictures (`avi`). Other sound formats in an AVI (MP3, ADPCM …) are not played.

use crate::avi::{chunk, chunks_of, parts, read_at, u32_at, walk_for};
use crate::source::{Reader, Source};
use std::time::Duration;

/// Largest chunk of sound read at once.
const MAX_CHUNK: u32 = 4 << 20;

/// The PCM sound of an AVI file.
pub(crate) struct AviSound {
    reader: Reader,
    /// Where each chunk's bytes are and how many.
    chunks: Vec<(u64, u32)>,
    /// Frames before each chunk (for moving in the file).
    starts: Vec<u64>,
    frames: u64,
    rate: u32,
    channels: usize,
    next: usize,
}

/// The sound stream in the stream headers `hdrl`: its chunk tag (`01` of `01wb`), rate and
/// channels; only 16-bit PCM, one or two channels.
fn sound_of(hdrl: &[u8]) -> Option<([u8; 2], u32, usize)> {
    let (mut at, mut stream) = (0usize, 0u8);
    while at + 8 <= hdrl.len() {
        let size = u32_at(hdrl, at + 4) as usize;
        let body = hdrl.get(at + 8..(at + 8).saturating_add(size).min(hdrl.len()))?;
        if &hdrl[at..at + 4] == b"LIST" && body.get(..4) == Some(b"strl") {
            if let Some(found) = pcm(&body[4..], stream) {
                return Some(found);
            }
            stream = stream.saturating_add(1);
        }
        at = at
            .saturating_add(8)
            .saturating_add(size)
            .saturating_add(size & 1);
    }
    None
}

/// One stream list when it is 16-bit PCM sound.
fn pcm(list: &[u8], stream: u8) -> Option<([u8; 2], u32, usize)> {
    let (mut at, mut strh, mut strf) = (0usize, None, None);
    while at + 8 <= list.len() {
        let size = u32_at(list, at + 4) as usize;
        let body = list.get(at + 8..(at + 8).saturating_add(size).min(list.len()))?;
        match &list[at..at + 4] {
            b"strh" => strh = Some(body),
            b"strf" => strf = Some(body),
            _ => {}
        }
        at = at
            .saturating_add(8)
            .saturating_add(size)
            .saturating_add(size & 1);
    }
    strh.filter(|h| h.get(..4) == Some(b"auds"))?;
    let f = strf?;
    let u16_at = |i: usize| f.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let (format, channels, bits) = (u16_at(0)?, u16_at(2)?, u16_at(14)?);
    let rate = u32_at(f, 4);
    let ok = format == 1 && bits == 16 && (1..=2).contains(&channels);
    let rate_ok = (8_000..=192_000).contains(&rate);
    (ok && rate_ok).then_some((
        [b'0' + stream / 10 % 10, b'0' + stream % 10],
        rate,
        usize::from(channels),
    ))
}

impl AviSound {
    /// The PCM sound of the AVI file in `source`; `None` when it has none this player plays.
    pub(crate) fn open(source: &Source) -> Option<AviSound> {
        let len = source.len();
        let mut reader = source.reader();
        let found = parts(&mut reader, len);
        let (tag, rate, channels) = sound_of(found.hdrl.as_deref()?)?;
        let movi = found.movi?;
        let ours = move |id: &[u8; 4]| id[..2] == tag && &id[2..] == b"wb";
        let indexed = found
            .index
            .and_then(|index| chunks_of(&mut reader, index, movi, &ours, len));
        let chunks = match indexed {
            Some(c) if !c.is_empty() => c,
            _ => walk_for(&mut reader, movi + 4, &ours, len),
        };
        if chunks.is_empty() {
            return None;
        }
        let block = 2 * channels as u64;
        let mut starts = Vec::with_capacity(chunks.len());
        let mut frames = 0u64;
        for &(_, bytes) in &chunks {
            starts.push(frames);
            frames += u64::from(bytes) / block;
        }
        // a chunk the index names must really be one: a damaged file plays without sound
        let (first, _) = chunks[0];
        chunk(&mut reader, first - 8).filter(|(id, _)| ours(id))?;
        Some(AviSound {
            reader,
            chunks,
            starts,
            frames,
            rate,
            channels,
            next: 0,
        })
    }

    /// Length of the sound.
    pub(crate) fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.frames as f64 / f64::from(self.rate))
    }

    /// Frames a second.
    pub(crate) fn rate(&self) -> u32 {
        self.rate
    }

    /// Goes on at the chunk that holds `to`; the time that chunk starts at.
    pub(crate) fn seek(&mut self, to: Duration) -> Duration {
        let frame = (to.as_secs_f64() * f64::from(self.rate)) as u64;
        self.next = self
            .starts
            .partition_point(|&s| s <= frame)
            .saturating_sub(1);
        let start = self.starts.get(self.next).copied().unwrap_or(self.frames);
        Duration::from_secs_f64(start as f64 / f64::from(self.rate))
    }

    /// The next chunk as interleaved stereo in -1..1 (mono doubled); `None` at the end. A chunk
    /// that cannot be read is passed over.
    pub(crate) fn next_stereo(&mut self) -> Option<Vec<f32>> {
        while let Some(&(at, bytes)) = self.chunks.get(self.next) {
            self.next += 1;
            if bytes == 0 || bytes > MAX_CHUNK {
                continue;
            }
            let mut raw = vec![0u8; bytes as usize];
            if !read_at(&mut self.reader, at, &mut raw) {
                continue;
            }
            let block = 2 * self.channels;
            let whole = raw.len() / block * block;
            let samples = raw[..whole]
                .chunks_exact(2)
                .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0);
            let out: Vec<f32> = if self.channels == 2 {
                samples.collect()
            } else {
                samples.flat_map(|v| [v, v]).collect()
            };
            if !out.is_empty() {
                return Some(out);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::fixtures::camera_avi_sound;
    use crate::source::Bytes;
    use std::sync::Arc;

    fn source(bytes: Vec<u8>) -> Source {
        Source::Memory(Bytes(Arc::new(bytes)))
    }

    #[test]
    fn the_cameras_sound_is_found_and_read_in_order() {
        // ten pictures and ten chunks of 1600 mono frames at 48 kHz: one third of a second
        let mut s = AviSound::open(&source(camera_avi_sound(10, 32, 24, 1_000_000, true))).unwrap();
        assert_eq!(s.rate(), 48_000);
        assert_eq!(s.duration(), Duration::from_secs_f64(16_000.0 / 48_000.0));
        let mut n = 0;
        while let Some(chunk) = s.next_stereo() {
            assert_eq!(chunk.len(), 3200, "mono doubled");
            assert!(chunk.iter().all(|&v| (v - 1000.0 / 32768.0).abs() < 1e-6));
            n += 1;
        }
        assert_eq!(n, 10);
        // moving: the chunk that holds the time
        let at = s.seek(Duration::from_millis(100));
        assert_eq!(at, Duration::from_secs_f64(4_800.0 / 48_000.0));
        assert_eq!(s.next, 3);
        assert_eq!(
            s.seek(Duration::from_secs(9)),
            Duration::from_secs_f64(14_400.0 / 48_000.0)
        );
    }

    #[test]
    fn a_silent_recording_or_a_cut_file_has_no_sound() {
        assert!(AviSound::open(&source(camera_avi_sound(4, 16, 16, 400_000, false))).is_none());
        let avi = camera_avi_sound(4, 16, 16, 400_000, true);
        // without its index the chunks are found by walking
        let index = avi.windows(4).rposition(|w| w == b"idx1").unwrap();
        let mut s = AviSound::open(&source(avi[..index].to_vec())).unwrap();
        assert_eq!((0..).map_while(|_| s.next_stereo()).count(), 4);
        // only the head: nothing to play
        assert!(AviSound::open(&source(avi[..200].to_vec())).is_none());
    }
}
